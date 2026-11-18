//! Biblioteca: lista carpetas, archivos de audio y archivos MIDI de una carpeta.
use crate::Entrada;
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
