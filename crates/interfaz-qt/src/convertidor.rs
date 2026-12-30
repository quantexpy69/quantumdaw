//! `Convertidor` para QML: pasar una región de audio a notas MIDI (ver `nucleo::a_midi`). Trabaja en
//! otro hilo; las notas quedan en una pista de instrumento nueva, debajo de la región.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type Convertidor = super::ConvertidorRust;

        /// La región elegida, en JSON: {region, segundos, audio, modo (el que parece mejor por el
        /// nombre: «melodia», «acordes» o «bateria»)}.
        #[qinvokable]
        fn info(self: &Self) -> QString;
        /// Convierte la región elegida. `sensibilidad`: 0 a 1.
        #[qinvokable]
        fn convertir(self: &Self, modo: &QString, sensibilidad: f64);
        #[qinvokable]
        fn cancelar(self: &Self);
        /// Para probar con otros ajustes: vuelve a elegir el audio de la última conversión y dice si la
        /// pista que dejó sigue ahí (hay que deshacerla).
        #[qinvokable]
        fn volver(self: &Self) -> bool;
        /// Cómo va, en JSON: {activo, fraccion, texto, listo}. Pone la pista cuando termina.
        #[qinvokable]
        fn avance(self: &Self) -> QString;
    }
}

use crate::estado::{self, Estado};
use crate::separador::{nombre_de, region_elegida};
use cxx_qt_lib::QString;
use nucleo::a_midi::{self, Modo};
use serde_json::json;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, mpsc};

#[derive(Default)]
pub struct ConvertidorRust;

struct EnCurso {
    rx: mpsc::Receiver<Result<Vec<engine::Note>, String>>,
    cancelar: Arc<AtomicBool>,
    /// De 0 a 1000.
    avance: Arc<AtomicU32>,
    modo: Modo,
    k: usize,
    j: usize,
    inicio: u64,
    largo: u64,
}

thread_local! {
    static EN_CURSO: RefCell<Option<EnCurso>> = const { RefCell::new(None) };
    /// Cómo terminó la última y si dejó una pista.
    static ULTIMO: RefCell<(String, bool)> = const { RefCell::new((String::new(), false)) };
    /// La región convertida y cuántas pistas quedaron con la nueva.
    static ORIGEN: std::cell::Cell<Option<((usize, usize), usize)>> = const { std::cell::Cell::new(None) };
}

fn texto(v: serde_json::Value) -> QString {
    QString::from(&v.to_string())
}

/// El modo que conviene según cómo se llama la pista o el archivo.
fn modo_por_nombre(nombre: &str) -> &'static str {
    let n = nombre.to_lowercase();
    let tiene = |v: &[&str]| v.iter().any(|p| n.contains(p));
    if tiene(&["bater", "drum", "ritmo", "perc", "beat"]) {
        "bateria"
    } else if tiene(&["voz", "voc", "vz", "bajo", "bass", "flaut", "flute", "sax", "tromp", "viol", "cello", "chelo", "melod", "lead"]) {
        "melodia"
    } else {
        "acordes"
    }
}

impl qobject::Convertidor {
    fn info(&self) -> QString {
        if EN_CURSO.with_borrow(|c| c.is_none()) {
            ULTIMO.take();
        }
        estado::con(|e| {
            let r = e.region.get().and_then(|(k, j)| {
                let pistas = e.pistas.borrow();
                let p = pistas.get(k)?;
                let c = p.clips.get(j)?;
                let nombre = nombre_de(c, &p.nombre);
                let modo = modo_por_nombre(&format!("{} {nombre}", p.nombre));
                Some(json!({"region": nombre, "segundos": c.len as f64 / e.sr() as f64, "audio": matches!(c.src, engine::Source::Audio(_)), "modo": modo}))
            });
            texto(r.unwrap_or_else(|| json!({"region": "", "segundos": 0, "audio": false, "modo": "acordes"})))
        })
    }

    fn convertir(&self, modo: &QString, sensibilidad: f64) {
        if EN_CURSO.with_borrow(|c| c.is_some()) {
            return;
        }
        let modo = match modo.to_string().as_str() {
            "melodia" => Modo::Melodia,
            "bateria" => Modo::Bateria,
            _ => Modo::Acordes,
        };
        let Some((k, j, _, tramo, inicio)) = estado::con(region_elegida) else {
            ULTIMO.set(("Elige una región de audio para convertir".into(), false));
            return;
        };
        let sr = estado::con(|e| e.sr());
        let (tx, rx) = mpsc::channel();
        let (cancelar, avance) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
        let curso = EnCurso { rx, cancelar: cancelar.clone(), avance: avance.clone(), modo, k, j, inicio, largo: tramo.len() as u64 };
        std::thread::spawn(move || {
            let _ = tx.send(a_midi::convertir(&tramo, sr, modo, sensibilidad as f32, &cancelar, |f| avance.store((f * 1000.0) as u32, Relaxed)));
        });
        EN_CURSO.set(Some(curso));
    }

    fn cancelar(&self) {
        EN_CURSO.with_borrow(|c| {
            if let Some(c) = c {
                c.cancelar.store(true, Relaxed);
            }
        });
    }

    fn volver(&self) -> bool {
        let Some((region, cuantas)) = ORIGEN.take() else { return false };
        estado::con(|e| {
            e.region.set(Some(region));
            e.elegida.set(Some(region.0));
            e.pistas.borrow().len() == cuantas
        })
    }

    fn avance(&self) -> QString {
        let r = EN_CURSO.with_borrow(|c| {
            let c = c.as_ref()?;
            Some(match c.rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => Err(c.avance.load(Relaxed) as f64 / 1000.0),
                Ok(r) => Ok(r),
                Err(_) => Ok(Err("se cortó por un error interno".into())),
            })
        });
        match r {
            Some(Err(f)) => return texto(json!({"activo": true, "fraccion": f, "texto": "Buscando las notas…", "listo": false})),
            Some(Ok(r)) => {
                if let Some(c) = EN_CURSO.take() {
                    ULTIMO.set(match r {
                        Ok(v) if v.is_empty() => ("No se encontraron notas: prueba con más sensibilidad o con otro tipo de sonido".into(), false),
                        Ok(v) => (estado::con(|e| colocar(e, &c, v)), true),
                        Err(t) if t == "cancelada" => ("Conversión cancelada".into(), false),
                        Err(t) => (format!("No se pudo convertir: {t}"), false),
                    });
                }
            }
            None => {}
        }
        ULTIMO.with_borrow(|u| texto(json!({"activo": false, "fraccion": 1.0, "texto": u.0, "listo": u.1})))
    }
}

/// Las notas en una pista de instrumento nueva, debajo de la del audio, y elegidas (para verlas en el
/// piano roll). El audio queda como estaba. Se deshace con Ctrl+Z.
fn colocar(e: &Estado, c: &EnCurso, notas: Vec<engine::Note>) -> String {
    let n = notas.len();
    e.paso(false);
    let donde = {
        let mut pistas = e.pistas.borrow_mut();
        nucleo::seleccion::soltar_todo(&mut pistas);
        let (nombre, color, alto) = pistas.get(c.k).map_or(("Audio".into(), 0x6DB4F2, nucleo::pista::ALTO_PISTA), |p| (p.nombre.clone(), p.color, p.alto));
        let mut clip = engine::Clip::new(engine::Source::Midi(Arc::new(notas)), c.inicio, c.largo);
        clip.selected = true;
        let mut p = nucleo::pista::Pista::nueva(format!("{nombre} · MIDI"), color, nucleo::pista::TipoPista::Instrumento, vec![clip]);
        p.alto = alto;
        if c.modo == Modo::Bateria
            && let Some(s) = &p.synth
        {
            s.kit.store(true, Relaxed);
        }
        nucleo::pista::insertar(&mut pistas, c.k + 1, p)
    };
    ORIGEN.set(Some(((c.k, c.j), e.pistas.borrow().len())));
    e.elegida.set(Some(donde));
    e.region.set(Some((donde, 0)));
    e.cambio();
    e.reconstruir();
    let t = format!("{n} notas en una pista MIDI nueva, debajo del audio (Ctrl+Z la quita)");
    e.avisar(t.clone());
    t
}
