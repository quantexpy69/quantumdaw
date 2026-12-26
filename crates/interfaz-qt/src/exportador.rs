//! `Exportador` para QML: la ventana Exportar. Junta lo que se pidió (mezcla o pistas, formato,
//! rango y carpeta) y lo pasa a `nucleo::exportar`, que trabaja en otro hilo.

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
        type Exportador = super::ExportadorRust;

        /// Lo que se puede exportar, en JSON: {nombre, carpeta, formatos, cancion, bucle, rango
        /// (segundos), solo, pistas: [{k, nombre, color, elegida, callada}]}.
        #[qinvokable]
        fn info(self: &Self) -> QString;
        /// Empieza a exportar. `pedido` (JSON): {nombre, carpeta, formato, rango: «cancion»,
        /// «bucle» o «rango», pistas: [k…] o vacío para la mezcla, master}.
        #[qinvokable]
        fn exportar(self: &Self, pedido: &QString);
        #[qinvokable]
        fn cancelar(self: &Self);
        /// Cómo va, en JSON: {activo, fraccion, texto, ruta (la carpeta, al terminar), alerta}.
        #[qinvokable]
        fn avance(self: &Self) -> QString;
    }
}

use crate::estado::{self, Estado};
use cxx_qt_lib::QString;
use nucleo::exportar::{self as ex, Aviso};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{atomic::Ordering::Relaxed, mpsc};

#[derive(Default)]
pub struct ExportadorRust;

struct EnCurso {
    rx: mpsc::Receiver<Aviso>,
    paso: (usize, usize),
    texto: String,
}

thread_local! {
    static EN_CURSO: RefCell<Option<EnCurso>> = const { RefCell::new(None) };
    /// Cómo terminó la última: texto, carpeta y si hay algo que mirar.
    static ULTIMO: RefCell<(String, String, bool)> = const { RefCell::new((String::new(), String::new(), false)) };
}

fn texto(v: Value) -> QString {
    QString::from(&v.to_string())
}

/// El último frame con algo (0: la canción está vacía).
fn fin(e: &Estado) -> u64 {
    e.pistas.borrow().iter().flat_map(|p| &p.clips).map(|c| c.end()).max().unwrap_or(0)
}

/// Desde y hasta (frames) de «cancion», «bucle» o «rango».
fn tramo(e: &Estado, cual: &str) -> Option<(u64, u64)> {
    let m = e.motor.as_ref()?;
    let sr = m.sample_rate as f64;
    let (a, b) = match cual {
        "bucle" => (m.loop_start.load(Relaxed), m.loop_end.load(Relaxed)),
        "rango" => e.rango.get().map(|r| ((r.0 * sr).round() as u64, (r.1 * sr).round() as u64))?,
        _ => (0, fin(e)),
    };
    (b > a).then_some((a, b))
}

/// Por qué no se puede exportar ahora mismo.
fn impedimento(e: &Estado) -> Option<&'static str> {
    let Some(m) = e.motor.as_ref() else { return Some("No hay audio: revisa Configuración → Audio y MIDI") };
    if m.recording.load(Relaxed) {
        Some("Se está grabando: para la grabación antes de exportar")
    } else if e.instrumentos.borrow().is_some() {
        Some("Todavía se están cargando los instrumentos: espera un momento")
    } else if m.exportando.load(Relaxed) {
        Some("Se está pasando una región a audio: espera a que termine")
    } else {
        None
    }
}

impl qobject::Exportador {
    fn info(&self) -> QString {
        if EN_CURSO.with_borrow(|c| c.is_none()) {
            ULTIMO.take();
        }
        estado::con(|e| {
            let sr = e.sr().max(1) as f64;
            let dir = e.dir.borrow().clone();
            let segundos = |cual: &str| tramo(e, cual).map_or(0.0, |(a, b)| (b - a) as f64 / sr);
            let pistas = e.pistas.borrow();
            let lista: Vec<_> = pistas
                .iter()
                .enumerate()
                .filter(|(k, p)| {
                    // Las que suenan: con regiones o que tocan las de otra pista, y (si son MIDI) con instrumento.
                    let toca = p.sampler.is_some() || p.plugin.is_some() || p.synth.is_some();
                    let algo = !p.clips.is_empty() || pistas.iter().any(|q| q.midi_a == Some(*k) && !q.clips.is_empty());
                    !p.bus && algo && (p.tipo != nucleo::pista::TipoPista::Instrumento || toca)
                })
                .map(|(k, p)| {
                    let callada = p.params.mute.load(Relaxed);
                    json!({"k": k, "nombre": p.nombre, "color": format!("#{:06X}", p.color), "elegida": !callada, "callada": callada})
                })
                .collect();
            texto(json!({
                "nombre": dir.as_ref().map_or("Mezcla".into(), |d| crate::cancion::nombre_de(d).to_string()),
                "carpeta": dir.map_or(String::new(), |d| d.join(project::RENDER_DIR).display().to_string()),
                "formatos": project::Format::ALL.iter().map(|f| f.label()).collect::<Vec<_>>(),
                "cancion": segundos("cancion"),
                "bucle": segundos("bucle"),
                "rango": segundos("rango"),
                "solo": pistas.iter().any(|p| p.params.solo.load(Relaxed)),
                "pistas": lista,
            }))
        })
    }

    fn exportar(&self, pedido: &QString) {
        if EN_CURSO.with_borrow(|c| c.is_some()) {
            return;
        }
        let v: Value = serde_json::from_str(&pedido.to_string()).unwrap_or_default();
        let r = estado::con(|e| -> Result<EnCurso, String> {
            if let Some(t) = impedimento(e) {
                return Err(t.into());
            }
            let motor = e.motor.clone().ok_or("No hay audio")?;
            let cual = v["rango"].as_str().unwrap_or("cancion");
            let (desde, hasta) = tramo(e, cual).ok_or("No hay nada que exportar en ese rango")?;
            let carpeta = v["carpeta"].as_str().unwrap_or("");
            let carpeta = crate::cancion::archivo_de(carpeta);
            if carpeta.as_os_str().is_empty() {
                return Err("Elige una carpeta".into());
            }
            let todas = e.pistas.borrow();
            let pistas: Vec<_> = v["pistas"].as_array().into_iter().flatten().filter_map(|k| todas.get(k.as_u64()? as usize)).map(|p| (p.nombre.clone(), p.params.clone())).collect();
            let p = ex::Pedido {
                nombre: v["nombre"].as_str().unwrap_or("").to_string(),
                carpeta,
                formato: project::Format::ALL[(v["formato"].as_u64().unwrap_or(1) as usize).min(project::Format::ALL.len() - 1)],
                desde,
                hasta,
                cola: cual == "cancion",
                pistas,
                con_master: v["master"].as_bool().unwrap_or(false),
            };
            Ok(EnCurso { rx: ex::lanzar(motor, p), paso: (0, 1), texto: "Preparando…".into() })
        });
        match r {
            Ok(c) => {
                ULTIMO.take();
                EN_CURSO.set(Some(c));
            }
            Err(t) => ULTIMO.set((t, String::new(), true)),
        }
    }

    fn cancelar(&self) {
        if EN_CURSO.with_borrow(|c| c.is_some()) {
            estado::con(|e| {
                if let Some(m) = &e.motor {
                    m.cancelar.store(true, Relaxed);
                }
            });
        }
    }

    fn avance(&self) -> QString {
        let mut fin = None;
        let va = EN_CURSO.with_borrow_mut(|c| {
            let c = c.as_mut()?;
            loop {
                match c.rx.try_recv() {
                    Ok(Aviso::Paso(i, n, t)) => (c.paso, c.texto) = ((i, n), t),
                    Ok(otro) => {
                        fin = Some(otro);
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        fin = Some(Aviso::Error("La exportación se cortó".into()));
                        break;
                    }
                }
            }
            let parte = estado::con(|e| e.motor.as_ref().map_or(0.0, |m| m.progreso.load(Relaxed) as f64 / 1000.0));
            let f = ((c.paso.0 as f64 + if c.paso.0 < c.paso.1 { parte } else { 0.0 }) / c.paso.1.max(1) as f64).clamp(0.0, 1.0);
            Some(json!({"activo": true, "fraccion": f, "texto": c.texto, "ruta": "", "alerta": false}))
        });
        if let Some(a) = fin {
            EN_CURSO.set(None);
            ULTIMO.set(contar(a));
            // La automatización movió los faders mientras se mezclaba.
            estado::con(|e| {
                e.avisar(ULTIMO.with_borrow(|u| u.0.lines().next().unwrap_or("").to_string()));
                e.tocar();
            });
        } else if let Some(v) = va {
            return texto(v);
        }
        ULTIMO.with_borrow(|u| texto(json!({"activo": false, "fraccion": 1.0, "texto": u.0, "ruta": u.1, "alerta": u.2})))
    }
}

/// El resultado en palabras, la carpeta para abrirla y si conviene mirar algo.
fn contar(a: Aviso) -> (String, String, bool) {
    match a {
        Aviso::Listo(h) => {
            let coma = |x: f32| format!("{x:.1}").replace('.', ",").replace('-', "−");
            let db = 20.0 * h.pico.max(1e-6).log10();
            let nombre = h.ruta.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
            let dur = format!("{}:{:02}", h.segundos as u64 / 60, h.segundos as u64 % 60);
            let mut t = if h.lufs.is_some() || h.archivos == 1 { format!("Listo: «{nombre}» · {dur}") } else { format!("Listo: {} archivos en «{nombre}» · {dur}", h.archivos) };
            if h.pico <= 1e-5 {
                t += "\nSalió en silencio: revisa que las pistas no estén apagadas.";
                return (t, carpeta(h.ruta), true);
            }
            t += &format!("\nPico {}{} dB", if db > 0.05 { "+" } else { "" }, coma(db));
            if let Some(l) = h.lufs {
                t += &format!(" · {} LUFS", coma(l));
            }
            let satura = h.pico > 1.0;
            if satura {
                t += "\nPasa de 0 dB y puede distorsionar: baja el volumen o pon un Limitador en el Master.";
            }
            (t, carpeta(h.ruta), satura)
        }
        Aviso::Cancelada => ("Exportación cancelada".into(), String::new(), false),
        Aviso::Error(t) => (t, String::new(), true),
        Aviso::Paso(..) => Default::default(),
    }
}

fn carpeta(r: PathBuf) -> String {
    let d = if r.is_dir() { r } else { r.parent().map(|p| p.to_path_buf()).unwrap_or_default() };
    d.display().to_string()
}
