//! Video de referencia: datos del archivo (`ffprobe`) y miniaturas para la pista de video y el visor
//! (`ffmpeg`, a `CUADROS_POR_SEGUNDO` por segundo y 320 px de ancho, en la carpeta de la canción).
//! Sin interfaz.
use std::path::{Path, PathBuf};
use std::process::Command;

/// Miniaturas por segundo (suficiente para ubicarse y para el visor de referencia).
pub const CUADROS_POR_SEGUNDO: f64 = 4.0;

/// Extensiones de video que se ofrecen al importar.
pub const EXTENSIONES: &[&str] = &["mp4", "mov", "mkv", "webm", "avi", "m4v", "mpg", "mpeg", "wmv"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Info {
    pub duracion: f64,
    pub ancho: u32,
    pub alto: u32,
    pub fps: f64,
}

/// Lee la salida JSON de `ffprobe` (stream de video y formato).
pub fn parsear_info(json: &str) -> Option<Info> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let s = v["streams"].as_array()?.iter().find(|s| s["width"].is_number())?;
    let fps = s["r_frame_rate"].as_str().and_then(|r| {
        let (a, b) = r.split_once('/')?;
        let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?);
        (b > 0.0).then(|| a / b)
    });
    let duracion = v["format"]["duration"].as_str().and_then(|d| d.parse().ok()).or_else(|| s["duration"].as_str().and_then(|d| d.parse().ok()))?;
    Some(Info { duracion, ancho: s["width"].as_u64()? as u32, alto: s["height"].as_u64()? as u32, fps: fps.unwrap_or(25.0) })
}

/// Datos del video (necesita `ffprobe`).
pub fn info(ruta: &Path) -> Result<Info, String> {
    let o = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height,r_frame_rate,duration:format=duration", "-of", "json"])
        .arg(ruta)
        .output()
        .map_err(|_| "falta ffprobe (instala ffmpeg)".to_string())?;
    parsear_info(&String::from_utf8_lossy(&o.stdout)).ok_or_else(|| "no es un video que se pueda leer".into())
}

/// Carpeta de las miniaturas de un video de la canción.
pub fn carpeta_cuadros(dir_cancion: &Path, rel_video: &str) -> PathBuf {
    let nombre = Path::new(rel_video).file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "video".into());
    dir_cancion.join(project::VIDEO_DIR).join(format!(".cuadros {nombre}"))
}

/// ¿Ya están las miniaturas? (la marca se escribe al terminar).
pub fn cuadros_listos(carpeta: &Path) -> bool {
    carpeta.join("listo").exists()
}

/// Extrae las miniaturas (puede tardar: llamarla en otro hilo). Devuelve cuántas.
pub fn extraer_cuadros(video: &Path, carpeta: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(carpeta).map_err(|e| e.to_string())?;
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-i"])
        .arg(video)
        .args(["-vf", &format!("fps={CUADROS_POR_SEGUNDO},scale=320:-2"), "-q:v", "5"])
        .arg(carpeta.join("%05d.jpg"))
        .status()
        .map_err(|_| "falta ffmpeg".to_string())?
        .success();
    if !ok {
        return Err("ffmpeg no pudo leer el video".into());
    }
    let n = std::fs::read_dir(carpeta).map(|d| d.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "jpg")).count()).unwrap_or(0);
    let _ = std::fs::write(carpeta.join("listo"), n.to_string());
    Ok(n)
}

/// Número de miniatura (desde 0) para el segundo `t` del video.
pub fn indice(t: f64) -> usize {
    (t.max(0.0) * CUADROS_POR_SEGUNDO).floor() as usize
}

/// Archivo de la miniatura `i`.
pub fn cuadro(carpeta: &Path, i: usize) -> PathBuf {
    carpeta.join(format!("{:05}.jpg", i + 1))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_la_salida_de_ffprobe() {
        let j = r#"{"streams":[{"width":1920,"height":1080,"r_frame_rate":"30000/1001"}],"format":{"duration":"12.5"}}"#;
        let i = parsear_info(j).unwrap();
        assert_eq!((i.ancho, i.alto, i.duracion), (1920, 1080, 12.5));
        assert!((i.fps - 29.97).abs() < 0.01);
        assert_eq!(parsear_info("{}"), None);
        assert_eq!(indice(1.3), 5);
        assert!(cuadro(Path::new("/x"), 0).ends_with("00001.jpg"));
    }
}
