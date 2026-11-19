//! Importar audio (wav, mp3 y demás MPEG de audio, flac, ogg, m4a, aiff…): una pista por archivo,
//! todos seguidos en una pista nueva o seguidos en la pista elegida; desde el inicio o el cursor.
use std::path::{Path, PathBuf};

/// Extensiones que se ofrecen en el diálogo de importar.
pub const EXTENSIONES: &[&str] = &[
    "wav", "wave", "bwf", "mp3", "mp2", "mp1", "mpa", "mpga", "mpeg", "mpg", "flac", "ogg", "oga", "opus", "m4a", "mp4", "aac",
    "alac", "aif", "aiff", "aifc", "caf", "mka", "mkv", "webm", "wma",
];

/// Para el filtro del diálogo, en minúsculas y mayúsculas (el filtro distingue «.MPEG» de «.mpeg»).
pub fn extensiones_dialogo() -> Vec<String> {
    EXTENSIONES.iter().flat_map(|e| [e.to_string(), e.to_uppercase()]).collect()
}

/// Cómo se reparten los archivos (0: una pista nueva por archivo).
pub const UNA_PISTA: i32 = 1;
pub const EN_LA_ELEGIDA: i32 = 2;

/// Lo decodificado, listo para colocarlo (llega del hilo que decodifica).
pub struct AudioImportado {
    pub modo: i32,
    pub pista: Option<usize>,
    pub inicio: u64,
    pub archivos: Vec<(String, Result<Vec<[f32; 2]>, String>)>,
}

pub fn nombre(ruta: &Path) -> String {
    ruta.file_stem().unwrap_or_default().to_string_lossy().to_string()
}

/// Decodifica los archivos a la vez (cada uno en su hilo), en el orden elegido.
pub fn decodificar(rutas: &[PathBuf], sr: u32) -> Vec<(String, Result<Vec<[f32; 2]>, String>)> {
    std::thread::scope(|s| {
        let hilos: Vec<_> = rutas
            .iter()
            .map(|r| s.spawn(move || (nombre(r), engine::decode(r, sr).map_err(|e| format!("{e:#}")))))
            .collect();
        hilos.into_iter().map(|h| h.join().unwrap_or_else(|_| (String::new(), Err("falló al leerlo".into())))).collect()
    })
}
