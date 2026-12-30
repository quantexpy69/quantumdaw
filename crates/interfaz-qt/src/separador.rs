//! `Separador` para QML: separar una región de audio en pistas con IA (voz, batería, bajo, otros
//! y, con el modelo grande, guitarra y piano). Corre dentro de QUANTUM (ONNX Runtime, ver
//! `nucleo::separar`); el modelo se descarga la primera vez. Las pistas nuevas quedan debajo de la
//! región, alineadas con ella, y la región se silencia.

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
        type Separador = super::SeparadorRust;

        /// La región elegida y los modelos, en JSON: {region, segundos, audio, modelos:[{id,
        /// nombre, tamano, instalado, fuentes:[{id, nombre, color}]}]}.
        #[qinvokable]
        fn info(self: &Self) -> QString;
        /// Separa la región elegida con el modelo `modelo` («4» o «6»). `mascara`: bits de las
        /// fuentes elegidas (en el orden de `nucleo::separar::FUENTES`); `resto`: lo demás junto.
        #[qinvokable]
        fn separar(self: &Self, modelo: &QString, mascara: i32, resto: bool);
        #[qinvokable]
        fn cancelar(self: &Self);
        /// Cómo va, en JSON: {activo, fraccion, texto}. Coloca las pistas cuando termina.
        #[qinvokable]
        fn avance(self: &Self) -> QString;
    }
}

use crate::estado;
use cxx_qt_lib::QString;
use nucleo::separar::{self as sep, Separacion};
use serde_json::json;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, mpsc};

#[derive(Default)]
pub struct SeparadorRust;

/// Lo que llega del hilo: el avance, o las pistas ya escritas como WAV.
enum Llegada {
    Progreso(f32, String),
    Error(String),
    Listo { nombre: String, region: (usize, usize), pistas: Vec<(String, u32, engine::Clip)> },
}

struct EnCurso {
    rx: mpsc::Receiver<Llegada>,
    cancelar: Arc<AtomicBool>,
    fraccion: f32,
    texto: String,
}

thread_local! {
    static EN_CURSO: RefCell<Option<EnCurso>> = const { RefCell::new(None) };
    static ULTIMO: RefCell<String> = const { RefCell::new(String::new()) };
}

fn texto(v: serde_json::Value) -> QString {
    QString::from(&v.to_string())
}

/// El nombre de una región: el de su archivo o, si no tiene, el de la pista.
pub fn nombre_de(c: &engine::Clip, pista: &str) -> String {
    match &c.src {
        engine::Source::Audio(b) if !b.file.is_empty() => {
            let n = std::path::Path::new(&b.file).file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
            if n.is_empty() { pista.to_string() } else { n }
        }
        _ => pista.to_string(),
    }
}

/// La región de audio elegida: (pista, región, nombre, audio del tramo).
pub fn region_elegida(e: &estado::Estado) -> Option<(usize, usize, String, Vec<[f32; 2]>, u64)> {
    let (k, j) = e.region.get()?;
    let pistas = e.pistas.borrow();
    let c = pistas.get(k)?.clips.get(j)?;
    let engine::Source::Audio(buf) = &c.src else { return None };
    let ini = (c.offset as usize).min(buf.frames.len());
    let fin = (ini + c.len as usize).min(buf.frames.len());
    Some((k, j, nombre_de(c, &pistas[k].nombre), buf.frames[ini..fin].to_vec(), c.start))
}

impl qobject::Separador {
    fn info(&self) -> QString {
        estado::con(|e| {
            let r = e.region.get().and_then(|(k, j)| {
                let pistas = e.pistas.borrow();
                let c = pistas.get(k)?.clips.get(j)?;
                Some((nombre_de(c, &pistas[k].nombre), c.len as f64 / e.sr() as f64, matches!(c.src, engine::Source::Audio(_))))
            });
            let modelos: Vec<_> = sep::MODELOS
                .iter()
                .map(|m| {
                    let fuentes: Vec<_> = sep::FUENTES
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| m.fuentes.contains(&f.0))
                        .map(|(i, f)| json!({"id": i, "nombre": f.1, "color": format!("#{:06X}", f.2)}))
                        .collect();
                    json!({"id": m.id, "nombre": m.nombre, "tamano": nucleo::librerias::tamano(m.bytes), "instalado": sep::modelo_instalado(m), "fuentes": fuentes})
                })
                .collect();
            texto(json!({
                "region": r.as_ref().map_or(String::new(), |x| x.0.clone()),
                "segundos": r.as_ref().map_or(0.0, |x| x.1),
                "audio": r.as_ref().is_some_and(|x| x.2),
                "modelos": modelos,
            }))
        })
    }

    fn separar(&self, modelo: &QString, mascara: i32, resto: bool) {
        if EN_CURSO.with_borrow(|c| c.is_some()) {
            return;
        }
        estado::con(|e| {
            let Some((k, j, nombre, tramo, inicio)) = region_elegida(e) else {
                e.avisar("Elige una región de audio para separar");
                return;
            };
            if tramo.len() < e.sr() as usize / 2 {
                e.avisar("La región es muy corta para separarla");
                return;
            }
            let (sr, dir) = (e.sr(), e.dir.borrow().clone());
            let (tx_n, rx_n) = mpsc::channel();
            let cancelar = Arc::new(AtomicBool::new(false));
            match sep::lanzar_onnx(&modelo.to_string(), tramo, sr, nombre, inicio, (k, j), mascara.max(0) as u32, resto, &tx_n, cancelar.clone()) {
                Ok(t) => {
                    // Un hilo de paso: escribe los WAV de las partes fuera de la interfaz.
                    let (tx, rx) = mpsc::channel();
                    std::thread::spawn(move || {
                        for m in rx_n {
                            let fin = !matches!(m, Separacion::Progreso(..));
                            let l = match m {
                                Separacion::Progreso(f, t) => Llegada::Progreso(f, t),
                                Separacion::Error(t) => Llegada::Error(t),
                                Separacion::Listo { nombre, inicio, region, pistas } => {
                                    let mut hechas = Vec::new();
                                    let mut error = None;
                                    for (parte, color, audio) in pistas {
                                        match nucleo::edicion::region_de_audio(audio, inicio, &format!("{nombre} - {parte}"), dir.as_deref(), sr) {
                                            Ok(c) => hechas.push((parte, color, c)),
                                            Err(t) => error = Some(t),
                                        }
                                    }
                                    match error {
                                        Some(t) if hechas.is_empty() => Llegada::Error(format!("No se pudo guardar: {t}")),
                                        _ => Llegada::Listo { nombre, region, pistas: hechas },
                                    }
                                }
                                Separacion::Instalando(t) => Llegada::Progreso(0.0, t),
                                Separacion::Instalado(_, t) => Llegada::Progreso(0.0, t),
                            };
                            if tx.send(l).is_err() || fin {
                                break;
                            }
                        }
                    });
                    EN_CURSO.set(Some(EnCurso { rx, cancelar, fraccion: 0.0, texto: t.clone() }));
                    e.avisar(t);
                }
                Err(t) => e.avisar(t),
            }
        });
    }

    fn cancelar(&self) {
        EN_CURSO.with_borrow(|c| {
            if let Some(c) = c {
                c.cancelar.store(true, Relaxed);
            }
        });
    }

    fn avance(&self) -> QString {
        let mut terminado = None;
        let r = EN_CURSO.with_borrow_mut(|c| {
            let Some(c) = c else { return None };
            loop {
                match c.rx.try_recv() {
                    Ok(Llegada::Progreso(f, t)) => {
                        c.fraccion = f;
                        c.texto = t;
                    }
                    Ok(otro) => {
                        terminado = Some(otro);
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        terminado = Some(Llegada::Error("El separador se cortó".into()));
                        break;
                    }
                }
            }
            Some(json!({"activo": true, "fraccion": c.fraccion, "texto": c.texto}))
        });
        if let Some(t) = terminado {
            EN_CURSO.set(None);
            let dicho = estado::con(|e| match t {
                Llegada::Listo { nombre, region, pistas } => colocar(e, &nombre, region, pistas),
                Llegada::Error(t) => {
                    e.avisar(t.clone());
                    t
                }
                Llegada::Progreso(..) => String::new(),
            });
            ULTIMO.set(dicho.clone());
            return texto(json!({"activo": false, "fraccion": 1.0, "texto": dicho}));
        }
        r.map(texto).unwrap_or_else(|| texto(json!({"activo": false, "fraccion": 0.0, "texto": ULTIMO.with_borrow(|u| u.clone())})))
    }
}

/// Pone las partes en pistas nuevas debajo de la región (en el orden de `FUENTES`) y silencia
/// la región original. Se deshace con Ctrl+Z.
fn colocar(e: &estado::Estado, nombre: &str, region: (usize, usize), pistas: Vec<(String, u32, engine::Clip)>) -> String {
    let (k, j) = region;
    let n = pistas.len();
    e.paso(false);
    {
        let mut todas = e.pistas.borrow_mut();
        let alto = todas.get(k).map_or(nucleo::pista::ALTO_PISTA, |p| p.alto);
        let pista = todas.get(k).map_or_else(|| nombre.to_string(), |p| p.nombre.clone());
        if let Some(r) = todas.get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            r.gain = 0.0;
        }
        let mut donde = (k + 1).min(todas.len());
        for (parte, color, clip) in pistas {
            let mut p = nucleo::pista::Pista::nueva(format!("{pista} · {parte}"), color, nucleo::pista::TipoPista::Audio, vec![clip]);
            p.alto = alto;
            p.entrada = nucleo::pista::EntradaAudio::Ninguna;
            donde = nucleo::pista::insertar(&mut todas, donde, p) + 1;
        }
    }
    e.cambio();
    e.reconstruir();
    let t = format!("«{nombre}» separada en {n} pistas; la región original quedó silenciada (Ctrl+Z para deshacer)");
    e.avisar(t.clone());
    t
}
