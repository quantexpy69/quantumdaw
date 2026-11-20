//! Ediciones de regiones, sin interfaz.
//! - Destructivas (crean un audio nuevo en «Audio Files»): cambiar el tono, cambiar la velocidad
//!   conservando el tono, e invertir.
//! - No destructivas (solo la ganancia de la región): normalizar al pico o a una sonoridad LUFS.
//! - Medir: sonoridad integrada (LUFS), pico y largo de lo que suena de la región.
//!   Las regiones MIDI también cambian de tono (transponen) y de velocidad (estiran sus notas).
use engine::{AudioBuf, Clip, Note, Source};
use std::{path::Path, sync::Arc};

/// Lo que suena de una región de audio (su tramo del archivo), sin la ganancia.
pub fn tramo(c: &Clip) -> Option<&[[f32; 2]]> {
    let b = c.buf()?;
    let a = (c.offset as usize).min(b.frames.len());
    let z = (a + c.len as usize).min(b.frames.len());
    Some(&b.frames[a..z])
}

/// Sonoridad integrada (LUFS) y pico (dBFS) de la región, con su ganancia aplicada.
pub fn medir(c: &Clip, sr: u32) -> Option<(f32, f32)> {
    let t = tramo(c)?;
    let (l, p) = crate::masterizacion::medir(t, sr);
    let g = 20.0 * c.gain.max(1e-6).log10();
    Some((l + g, p + g))
}

/// Ganancia lineal que lleva la región al pico `db` (dBFS) o a la sonoridad `lufs`.
pub fn normalizar_pico(c: &Clip, db: f32) -> Option<f32> {
    let pico = engine::peak(tramo(c)?);
    (pico > 1e-6).then(|| 10f32.powf(db / 20.0) / pico)
}

pub fn normalizar_lufs(c: &Clip, lufs: f32, sr: u32) -> Option<f32> {
    let (l, _) = crate::masterizacion::medir(tramo(c)?, sr);
    (l > -70.0).then(|| 10f32.powf((lufs - l) / 20.0))
}

/// Qué proceso destructivo aplicar.
#[derive(Clone, Copy, Debug)]
pub enum Proceso {
    /// Semitonos (con decimales).
    Tono(f32),
    /// Velocidad en %: 200 = el doble de rápido (la mitad de largo), conservando el tono.
    Velocidad(f32),
    Invertir,
}

impl Proceso {
    fn sufijo(self) -> String {
        match self {
            Self::Tono(s) => format!("tono {s:+.1}"),
            Self::Velocidad(v) => format!("vel {v:.0}%"),
            Self::Invertir => "invertida".into(),
        }
    }
}

/// Procesa el audio de una región (en otro hilo conviene: el tono y la velocidad tardan) y devuelve
/// la región nueva, con el audio escrito en la carpeta de la canción si hay una.
pub fn procesar(c: &Clip, p: Proceso, nombre: &str, dir: Option<&Path>, sr: u32) -> Result<Clip, String> {
    let t = tramo(c).ok_or("la región no es de audio")?;
    let nuevo: Vec<[f32; 2]> = match p {
        Proceso::Tono(s) => engine::pitch_shift(t, s),
        Proceso::Velocidad(v) => engine::stretch(t, 100.0 / v.clamp(10.0, 1000.0) as f64),
        Proceso::Invertir => t.iter().rev().copied().collect(),
    };
    if nuevo.is_empty() {
        return Err("no quedó audio".into());
    }
    let marca = chrono::Local::now().format("%H%M%S").to_string();
    let base = format!("{nombre} {} {marca}", p.sufijo()).replace(['/', '\\'], "_");
    let rel = format!("{}/{base}.wav", project::AUDIO_DIR);
    if let Some(dir) = dir {
        let muestras: Vec<f32> = nuevo.iter().flat_map(|f| [f[0], f[1]]).collect();
        let _ = std::fs::create_dir_all(dir.join(project::AUDIO_DIR));
        project::write_wav(&dir.join(&rel), sr, 2, 24, &muestras).map_err(|e| format!("no se pudo escribir el audio: {e}"))?;
    }
    let largo = nuevo.len() as u64;
    let escala = largo as f64 / c.len.max(1) as f64;
    let mut r = Clip::audio(AudioBuf::new(rel, nuevo), c.start);
    r.gain = c.gain;
    // Fundidos proporcionales (al invertir, se cambian de lado).
    let (fi, fo) = match p {
        Proceso::Invertir => (c.fade_out, c.fade_in),
        _ => ((c.fade_in as f64 * escala) as u64, (c.fade_out as f64 * escala) as u64),
    };
    r.fade_in = fi.min(largo / 2);
    r.fade_out = fo.min(largo / 2);
    Ok(r)
}

/// Lo mismo para una región MIDI: transponer o cambiar la velocidad (las notas se estiran desde
/// el comienzo de la región). `None` si no es MIDI o el proceso no aplica.
pub fn procesar_midi(c: &Clip, p: Proceso) -> Option<Clip> {
    let notas = c.notes()?;
    let mut r = c.clone();
    let nuevas: Vec<Note> = match p {
        Proceso::Tono(s) => {
            let d = s.round() as i32;
            notas.iter().map(|n| Note { key: (n.key as i32 + d).clamp(0, 127) as u8, ..*n }).collect()
        }
        Proceso::Velocidad(v) => {
            let f = 100.0 / v.clamp(10.0, 1000.0) as f64;
            let base = c.offset as f64;
            r.len = (c.len as f64 * f).max(1.0) as u64;
            r.offset = (c.offset as f64 * f) as u64;
            notas
                .iter()
                .map(|n| Note { start: ((n.start as f64 - base) * f + base * f).max(0.0) as u64, len: ((n.len as f64) * f).max(1.0) as u64, ..*n })
                .collect()
        }
        Proceso::Invertir => return None,
    };
    r.src = Source::Midi(Arc::new(nuevas));
    Some(r)
}
