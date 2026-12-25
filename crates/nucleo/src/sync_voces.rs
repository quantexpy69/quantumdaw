//! QUANTUM Sync: ventana para igualar voces dobladas y coros a una voz guía (ver
//! `engine::igualar`). Se elige la guía y las pistas a igualar; cada región de audio de esas pistas se
//! compara con lo que canta la guía en el mismo lugar y se reemplaza por la versión igualada (se
//! deshace con Ctrl+Z).
use std::sync::mpsc;

/// Una región igualada: pista, inicio y largo (frames), el audio nuevo y las curvas de tono (cada
/// 10 ms) de la guía y del doble igualado.
pub type Region = (usize, u64, u64, Vec<[f32; 2]>, Vec<Option<f32>>, Vec<Option<f32>>);

pub enum Aviso {
    Progreso(String),
    Listo { regiones: Vec<Region>, resumen: String },
    Error(String),
}

/// Lo que se ve en la ventana: la primera región de la pista que se mira, la guía en el mismo lugar
/// y, después de igualar, el resultado (en mono, para dibujar).
pub struct Vista {
    pub pista: usize,
    pub inicio: u64,
    pub guia: Vec<f32>,
    pub antes: Vec<f32>,
    pub despues: Option<Vec<f32>>,
    pub tono_guia: Vec<Option<f32>>,
    pub tono_doble: Vec<Option<f32>>,
}

pub fn mono(a: &[[f32; 2]]) -> Vec<f32> {
    a.iter().map(|s| (s[0] + s[1]) * 0.5).collect()
}

/// Forma de onda de `x` (mínimo y máximo por columna, normalizada a `pico`) en 1000 × 100.
pub fn trazo_onda(x: &[f32], pico: f32) -> String {
    if x.is_empty() {
        return String::new();
    }
    const COLUMNAS: usize = 700;
    let paso = x.len().div_ceil(COLUMNAS).max(1);
    let escala = 46.0 / pico.max(1e-4);
    let columnas: Vec<(f32, f32)> = x.chunks(paso).map(|c| c.iter().fold((0f32, 0f32), |(lo, hi), v| (lo.min(*v), hi.max(*v)))).collect();
    let ancho = 1000.0 / columnas.len() as f32;
    let mut t = String::with_capacity(columnas.len() * 26);
    for (k, (_, hi)) in columnas.iter().enumerate() {
        t.push_str(&format!("{} {:.1} {:.1} ", if k == 0 { "M" } else { "L" }, k as f32 * ancho, 50.0 - (hi * escala).max(0.4)));
    }
    for (k, (lo, _)) in columnas.iter().enumerate().rev() {
        t.push_str(&format!("L {:.1} {:.1} ", k as f32 * ancho, 50.0 - (lo * escala).min(-0.4)));
    }
    t.push('Z');
    t
}

/// Pone `parte` dentro de `completo` desde `desde`, con fundidos cruzados de 10 ms en los bordes
/// (donde la parte no toca el borde de la región), así no se oye el corte.
pub fn empalmar(completo: &[[f32; 2]], desde: usize, parte: &[[f32; 2]], sr: f32) -> Vec<[f32; 2]> {
    let mut out = completo.to_vec();
    let n = parte.len().min(out.len().saturating_sub(desde));
    let f = ((0.01 * sr) as usize).max(1).min(n / 2);
    for k in 0..n {
        let mut w = 1.0f32;
        if desde > 0 && k < f {
            w = k as f32 / f as f32;
        }
        if desde + n < out.len() && k >= n - f {
            w = w.min((n - k) as f32 / f as f32);
        }
        let (o, p) = (&mut out[desde + k], parte[k]);
        o[0] = o[0] * (1.0 - w) + p[0] * w;
        o[1] = o[1] * (1.0 - w) + p[1] * w;
    }
    out
}

pub fn tiempo(s: f32) -> String {
    format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0)
}

/// Curva de tono (MIDI) entre `lo` y `hi`, cortada donde no hay voz, en 1000 × 100.
pub fn trazo_tono(v: &[Option<f32>], lo: f32, hi: f32) -> String {
    let mut t = String::new();
    let mut dentro = false;
    for (k, m) in v.iter().enumerate() {
        match m {
            Some(m) => {
                let (x, y) = (k as f32 * 1000.0 / v.len().max(1) as f32, (hi - m) / (hi - lo).max(1.0) * 100.0);
                t.push_str(&format!("{} {x:.1} {y:.1} ", if dentro { "L" } else { "M" }));
                dentro = true;
            }
            None => dentro = false,
        }
    }
    t
}

pub fn canal() -> (mpsc::Sender<Aviso>, mpsc::Receiver<Aviso>) {
    mpsc::channel()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// La parte entra con fundidos en los bordes y lo de afuera queda igual.
    #[test]
    fn empalme() {
        let completo = vec![[1.0f32; 2]; 4000];
        let parte = vec![[0.0f32; 2]; 2000];
        let r = empalmar(&completo, 1000, &parte, 48_000.0);
        assert_eq!(r[999], [1.0; 2]);
        assert!(r[1000][0] > 0.9 && r[1240][0] < 0.6 && r[1500][0] == 0.0);
        assert!(r[2999][0] > 0.9 && r[3000] == [1.0; 2]);
    }

    #[test]
    fn trazos() {
        let t = trazo_onda(&[0.0, 1.0, -1.0, 0.5], 1.0);
        assert!(t.starts_with("M 0.0 49.6") && t.ends_with('Z'), "{t}");
        assert_eq!(trazo_tono(&[Some(60.0), None, Some(62.0)], 60.0, 62.0), "M 0.0 100.0 M 666.7 0.0 ");
    }
}
