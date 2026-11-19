//! Masterización: una ventana aparte donde se juntan las canciones terminadas (la mezcla de la
//! canción abierta o archivos de audio), se ordenan con sus pausas, se igualan en volumen y pasan por
//! una cadena de master común (EQ, compresor, limitador…), con medidores de loudness EBU R128, para
//! exportar el disco entero listo para publicar.
use std::sync::{Arc, mpsc};

/// Una canción del master.
pub struct Cancion {
    pub nombre: String,
    pub audio: Arc<Vec<[f32; 2]>>,
    /// Ganancia de la canción antes de la cadena (dB) y pausa antes de ella (s).
    pub ganancia: f32,
    pub pausa: f32,
    /// Sonoridad integrada (LUFS) y pico (dBFS) del audio original.
    pub lufs: f32,
    pub pico: f32,
    /// Forma de onda para la línea de tiempo (1000 × 100).
    pub onda: String,
}

pub enum Aviso {
    Cancion(String, Result<Vec<[f32; 2]>, String>),
    Exportado(Result<String, String>),
}

/// Objetivos de entrega: nombre, sonoridad integrada (LUFS) y techo de true peak (dBTP).
pub const OBJETIVOS: [(&str, f32, f32); 5] = [("Spotify · YouTube", -14.0, -1.0), ("Apple Music", -16.0, -1.0), ("Amazon · Tidal", -14.0, -2.0), ("CD", -10.0, -0.3), ("Club · radio", -8.0, -0.3)];

pub const COLORES: [(u8, u8, u8); 6] = [(0x4F, 0x9D, 0xFF), (0x9B, 0x7B, 0xFF), (0x3F, 0xD2, 0xC7), (0xF0, 0xB8, 0x5A), (0xF0, 0x6B, 0xD6), (0x5F, 0xD0, 0x7A)];

/// Sonoridad integrada (LUFS) y pico (dBFS) de un audio.
pub fn medir(audio: &[[f32; 2]], sr: u32) -> (f32, f32) {
    let m = engine::loudness::Medidor::new(sr);
    for b in audio.chunks(4096) {
        m.medir(b);
    }
    let pico = audio.iter().fold(0f32, |x, s| x.max(s[0].abs()).max(s[1].abs()));
    (m.resumen().0, 20.0 * pico.max(1e-9).log10())
}

/// Forma de onda (picos por columna) en 1000 × 100, simétrica.
pub fn onda(audio: &[[f32; 2]]) -> String {
    if audio.is_empty() {
        return String::new();
    }
    const N: usize = 400;
    let paso = audio.len().div_ceil(N).max(1);
    let picos: Vec<f32> = audio.chunks(paso).map(|c| c.iter().fold(0f32, |x, s| x.max(s[0].abs()).max(s[1].abs())).min(1.0)).collect();
    let x = |k: usize| k as f32 * 1000.0 / picos.len().max(1) as f32;
    let mut t = String::with_capacity(picos.len() * 24);
    t.push_str("M 0 50 ");
    for (k, p) in picos.iter().enumerate() {
        t.push_str(&format!("L {:.1} {:.1} ", x(k), 50.0 - p * 48.0));
    }
    for (k, p) in picos.iter().enumerate().rev() {
        t.push_str(&format!("L {:.1} {:.1} ", x(k), 50.0 + p * 48.0));
    }
    t.push('Z');
    t
}

pub fn tiempo(s: f32) -> String {
    format!("{}:{:02}", (s / 60.0) as u32, (s % 60.0) as u32)
}

pub fn db(v: f32) -> f32 {
    10f32.powf(v / 20.0)
}

/// Canal para los avisos de los hilos del master.
pub fn canal() -> (mpsc::Sender<Aviso>, mpsc::Receiver<Aviso>) {
    mpsc::channel()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn medir_un_seno() {
        // Seno de 1 kHz a −20 dBFS de pico en estéreo: unos −20 LUFS (−23 + 3 por los dos canales).
        let sr = 48_000;
        let a = 0.1f32;
        let audio: Vec<[f32; 2]> = (0..sr * 5).map(|i| [(i as f32 * std::f32::consts::TAU * 1000.0 / sr as f32).sin() * a; 2]).collect();
        let (lufs, pico) = medir(&audio, sr as u32);
        assert!((lufs + 20.0).abs() < 0.5, "{lufs} LUFS");
        assert!((pico + 20.0).abs() < 0.1, "{pico} dB");
        assert!(onda(&audio).starts_with("M 0 50"));
    }
}
