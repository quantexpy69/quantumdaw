//! Biblioteca: lista carpetas, archivos de audio y archivos MIDI de una carpeta.
use crate::tipos::Entrada;
use std::path::{Path, PathBuf};

/// Extensiones que se pueden agregar: el audio que se puede importar (las mismas que «Importar
/// audio», .mpeg incluido) y MIDI.
fn se_puede(ext: &str) -> bool {
    matches!(ext, "mid" | "midi") || crate::importar::EXTENSIONES.contains(&ext)
}

/// Carpeta donde empieza la biblioteca: la de música del usuario si existe, si no la personal.
pub fn carpeta_inicial() -> PathBuf {
    let casa = PathBuf::from(
        std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default(),
    );
    ["Música", "Music", "Musica"]
        .iter()
        .map(|d| casa.join(d))
        .find(|d| d.is_dir())
        .unwrap_or(casa)
}

pub fn es_audio(ruta: &Path) -> bool {
    ruta.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| se_puede(&e.to_lowercase()))
}

fn tamano(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1u64 << 20) as f64),
        b => format!("{} KB", (b / 1024).max(1)),
    }
}

/// Carpetas (sin las ocultas) y luego archivos de audio, cada grupo en orden alfabético.
pub fn listar(carpeta: &Path) -> Vec<Entrada> {
    let Ok(leido) = std::fs::read_dir(carpeta) else {
        return vec![];
    };
    let mut carpetas = Vec::new();
    let mut archivos = Vec::new();
    for e in leido.flatten() {
        let ruta = e.path();
        let nombre = e.file_name().to_string_lossy().to_string();
        if nombre.starts_with('.') {
            continue;
        }
        if ruta.is_dir() {
            carpetas.push(Entrada {
                nombre: nombre.into(),
                detalle: "".into(),
                carpeta: true,
                ruta: ruta.to_string_lossy().to_string().into(),
            });
        } else if es_audio(&ruta) {
            let ext = ruta
                .extension()
                .map(|x| x.to_string_lossy().to_uppercase())
                .unwrap_or_default();
            let detalle = format!(
                "{ext} · {}",
                tamano(e.metadata().map(|m| m.len()).unwrap_or(0))
            );
            archivos.push(Entrada {
                nombre: nombre.into(),
                detalle: detalle.into(),
                carpeta: false,
                ruta: ruta.to_string_lossy().to_string().into(),
            });
        }
    }
    let orden = |a: &Entrada, b: &Entrada| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase());
    carpetas.sort_by(orden);
    archivos.sort_by(orden);
    carpetas.extend(archivos);
    carpetas
}

fn entrada_archivo(ruta: &Path, nombre: String, extra: &str) -> Entrada {
    let ext = ruta.extension().map(|x| x.to_string_lossy().to_uppercase()).unwrap_or_default();
    let peso = tamano(std::fs::metadata(ruta).map(|m| m.len()).unwrap_or(0));
    Entrada {
        nombre: nombre.into(),
        detalle: if extra.is_empty() { format!("{ext} · {peso}") } else { format!("{ext} · {peso} · {extra}") }.into(),
        carpeta: false,
        ruta: ruta.to_string_lossy().to_string().into(),
    }
}

/// Busca archivos (y carpetas) cuyo nombre tenga `texto`, en `carpeta` y sus subcarpetas (sin las
/// ocultas). Hasta 300 resultados; recorre como mucho 40 000 entradas para no trabarse.
pub fn buscar(carpeta: &Path, texto: &str) -> Vec<Entrada> {
    let palabras: Vec<String> = texto.to_lowercase().split_whitespace().map(str::to_string).collect();
    if palabras.is_empty() {
        return listar(carpeta);
    }
    let (mut carpetas, mut archivos) = (Vec::new(), Vec::new());
    let mut pendientes = vec![carpeta.to_path_buf()];
    let mut vistas = 0usize;
    while let Some(dir) = pendientes.pop() {
        let Ok(leido) = std::fs::read_dir(&dir) else { continue };
        let mut hijos: Vec<_> = leido.flatten().collect();
        hijos.sort_by_key(|e| e.file_name());
        for e in hijos {
            vistas += 1;
            if vistas > 40_000 || carpetas.len() + archivos.len() >= 300 {
                break;
            }
            let nombre = e.file_name().to_string_lossy().to_string();
            if nombre.starts_with('.') {
                continue;
            }
            let ruta = e.path();
            let coincide = { let n = nombre.to_lowercase(); palabras.iter().all(|p| n.contains(p.as_str())) };
            let donde = ruta.parent().and_then(|p| p.strip_prefix(carpeta).ok()).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            if ruta.is_dir() {
                if coincide {
                    carpetas.push(Entrada {
                        nombre: nombre.into(),
                        detalle: (if donde.is_empty() { "carpeta".to_string() } else { format!("en {donde}") }).into(),
                        carpeta: true,
                        ruta: ruta.to_string_lossy().to_string().into(),
                    });
                }
                pendientes.insert(0, ruta);
            } else if coincide && es_audio(&ruta) {
                archivos.push(entrada_archivo(&ruta, nombre, &if donde.is_empty() { String::new() } else { format!("en {donde}") }));
            }
        }
    }
    carpetas.extend(archivos);
    carpetas
}

/// Lugares para saltar rápido: la carpeta personal, Música, Descargas, Documentos, Escritorio, los
/// proyectos de QUANTUM y las favoritas (detalle «★»).
pub fn lugares(proyectos: &Path, favoritas: &[PathBuf]) -> Vec<Entrada> {
    let casa = PathBuf::from(std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default());
    let mut v: Vec<(String, PathBuf, &str)> = vec![("Carpeta personal".into(), casa.clone(), "")];
    for (nombre, opciones) in [
        ("Música", &["Música", "Music", "Musica"][..]),
        ("Descargas", &["Descargas", "Downloads"][..]),
        ("Documentos", &["Documentos", "Documents"][..]),
        ("Escritorio", &["Escritorio", "Desktop"][..]),
    ] {
        if let Some(d) = opciones.iter().map(|o| casa.join(o)).find(|d| d.is_dir()) {
            v.push((nombre.into(), d, ""));
        }
    }
    if proyectos.is_dir() {
        v.push(("Proyectos de QUANTUM".into(), proyectos.to_path_buf(), ""));
    }
    for f in favoritas {
        let nombre = f.file_name().map_or(f.to_string_lossy().to_string(), |n| n.to_string_lossy().to_string());
        v.push((nombre, f.clone(), "★"));
    }
    v.into_iter()
        .map(|(n, r, d)| Entrada { nombre: n.into(), detalle: d.into(), carpeta: true, ruta: r.to_string_lossy().to_string().into() })
        .collect()
}

/// «3:27 · 44,1 kHz · estéreo» de un audio leído.
pub fn texto_info(segundos: f32, frecuencia: u32, canales: usize) -> String {
    let mut t = format!("{}:{:02}", (segundos / 60.0) as u32, segundos as u32 % 60);
    if frecuencia > 0 {
        let k = frecuencia as f32 / 1000.0;
        t += &if (k - k.round()).abs() < 0.05 { format!(" · {k:.0} kHz") } else { format!(" · {k:.1} kHz").replace('.', ",") };
    }
    match canales {
        1 => t += " · mono",
        2 => t += " · estéreo",
        n if n > 2 => t += &format!(" · {n} canales"),
        _ => {}
    }
    t
}
