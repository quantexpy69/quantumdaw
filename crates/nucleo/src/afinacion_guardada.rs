//! Las ediciones de afinación de una región, guardadas al lado de su audio
//! (`<archivo>.afinacion.json`), para que sigan editables al volver a abrir la canción.
//!
//! Al aplicar, la región pasa a usar un WAV nuevo (afinado). El archivo de al lado de ese WAV dice
//! de qué audio original salió (y qué tramo) y cómo quedó cada nota: al editar otra vez se parte del
//! original con esas notas, no del audio ya procesado.
use engine::afinacion::{NotaVoz, TiempoNota};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Guardado {
    /// Audio original (ruta dentro de la canción) y el tramo de él que se afinó.
    pub original: String,
    pub offset: u64,
    pub len: u64,
    /// Cada nota: inicio, fin, centro, mover, enderezar, vibrato, transición, ganancia, correr,
    /// alargar y formantes. Los archivos de antes tienen 10 valores (sin formantes).
    pub notas: Vec<Vec<f64>>,
    /// Matizar: la curva de tono dibujada a mano (MIDI por tramo del análisis; `None` sin dibujo).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dibujo: Vec<Option<f32>>,
    /// Matizar: volumen de las sibilancias (dB).
    #[serde(default)]
    pub sibilancias: f32,
}

pub fn ruta(dir: &Path, archivo: &str) -> PathBuf {
    dir.join(format!("{archivo}.afinacion.json"))
}

pub fn guardar(dir: &Path, archivo: &str, g: &Guardado) -> std::io::Result<()> {
    let texto = serde_json::to_string_pretty(g).map_err(std::io::Error::other)?;
    std::fs::write(ruta(dir, archivo), texto)
}

pub fn cargar(dir: &Path, archivo: &str) -> Option<Guardado> {
    serde_json::from_str(&std::fs::read_to_string(ruta(dir, archivo)).ok()?).ok()
}

pub fn de_notas(notas: &[NotaVoz], tiempos: &[TiempoNota]) -> Vec<Vec<f64>> {
    notas
        .iter()
        .zip(tiempos.iter().copied().chain(std::iter::repeat(TiempoNota::default())))
        .map(|(n, t)| vec![n.inicio as f64, n.fin as f64, n.centro as f64, n.mover as f64, n.enderezar as f64, n.vibrato as f64, n.transicion as f64, n.ganancia as f64, t.correr as f64, t.alargar as f64, n.formante as f64])
        .collect()
}

pub fn a_notas(v: &[Vec<f64>]) -> (Vec<NotaVoz>, Vec<TiempoNota>) {
    v.iter()
        .map(|x| {
            // Lo que falte (archivos de antes o recortados) queda sin cambio.
            let x: Vec<f64> = x.iter().copied().chain(std::iter::repeat(0.0)).take(11).collect();
            let x = &x;
            let mut n = NotaVoz::nueva(x[0] as usize, x[1] as usize, x[2] as f32);
            (n.mover, n.enderezar, n.vibrato, n.transicion, n.ganancia, n.formante) = (x[3] as f32, x[4] as f32, x[5] as f32, x[6] as f32, x[7] as f32, x[10] as f32);
            (n, TiempoNota { correr: x[8] as i32, alargar: x[9] as i32 })
        })
        .unzip()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_notas_van_y_vuelven_del_archivo() {
        let dir = std::env::temp_dir().join(format!("quantum-afinacion-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Audio Files")).unwrap();
        let mut n = NotaVoz::nueva(10, 90, 61.3);
        n.mover = 0.7;
        n.vibrato = 0.5;
        n.formante = -2.5;
        let t = TiempoNota { correr: 4, alargar: -6 };
        let g = Guardado { original: "Audio Files/voz.wav".into(), offset: 48_000, len: 96_000, notas: de_notas(&[n.clone()], &[t]), dibujo: vec![None, Some(62.5)], sibilancias: -6.0 };
        guardar(&dir, "Audio Files/voz afinada 120000.wav", &g).unwrap();
        let leido = cargar(&dir, "Audio Files/voz afinada 120000.wav").unwrap();
        assert_eq!(leido, g);
        let (notas, tiempos) = a_notas(&leido.notas);
        assert_eq!((notas[0].inicio, notas[0].fin), (10, 90));
        assert!((notas[0].mover - 0.7).abs() < 1e-6 && (notas[0].vibrato - 0.5).abs() < 1e-6);
        assert_eq!(tiempos[0], t);
        assert!((notas[0].formante + 2.5).abs() < 1e-6);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Los archivos de antes (10 valores por nota, sin formantes) se siguen abriendo.
    #[test]
    fn abre_los_archivos_sin_formantes() {
        let viejo = r#"{"original":"a.wav","offset":0,"len":10,"notas":[[10,90,61.3,0.7,0,0.5,0,-3,4,-6]]}"#;
        let g: Guardado = serde_json::from_str(viejo).unwrap();
        let (notas, tiempos) = a_notas(&g.notas);
        assert!((notas[0].ganancia + 3.0).abs() < 1e-6 && notas[0].formante == 0.0);
        assert_eq!(tiempos[0], TiempoNota { correr: 4, alargar: -6 });
    }
}
