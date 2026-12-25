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
    /// Lleva los ataques a la rejilla: el paso de la rejilla (frames), dónde empieza la región en la
    /// canción (frames) y la fuerza (0..1). Cada tramo entre ataques se estira solo.
    Cuantizar { grilla: u64, inicio: u64, fuerza: f32 },
    /// Ajusta la región (con su tempo detectado) al tempo de la canción.
    SeguirTempo(f32),
}

impl Proceso {
    fn sufijo(self) -> String {
        match self {
            Self::Tono(s) => format!("tono {s:+.1}"),
            Self::Velocidad(v) => format!("vel {v:.0}%"),
            Self::Invertir => "invertida".into(),
            Self::Cuantizar { fuerza, .. } => format!("cuantizada {:.0}%", fuerza * 100.0),
            Self::SeguirTempo(b) => format!("a {b:.0} bpm"),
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
        Proceso::Cuantizar { grilla, inicio, fuerza } => {
            let ataques = engine::find_onsets(t, sr as f32, 0.5);
            if ataques.len() < 2 {
                return Err("no se encontraron ataques para cuantizar".into());
            }
            let marcas = engine::marcas_cuantizar(&ataques, inicio, grilla as f64, fuerza, sr as f32);
            engine::estirar_por_tramos(t, &marcas, sr as f32)
        }
        Proceso::SeguirTempo(bpm) => {
            let propio = engine::detect_bpm(t, sr as f32).ok_or("no se pudo detectar el tempo de la región")?;
            // Con el tempo a la mitad o al doble, el más cercano.
            let propio = [propio / 2.0, propio, propio * 2.0].into_iter().min_by(|a, b| (a - bpm).abs().total_cmp(&(b - bpm).abs())).unwrap_or(propio);
            engine::stretch(t, propio as f64 / bpm.max(1.0) as f64)
        }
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
    (r.curva_in, r.curva_out) = if matches!(p, Proceso::Invertir) { (c.curva_out, c.curva_in) } else { (c.curva_in, c.curva_out) };
    r.fade_in = fi.min(largo / 2);
    r.fade_out = fo.min(largo / 2);
    Ok(r)
}

/// Estira la región por tramos con `marcas` (frame dentro de la región → frame donde tiene que
/// quedar; ver `engine::estirar_por_tramos`) y devuelve la región nueva, con el audio escrito en la
/// carpeta de la canción si hay una.
pub fn estirar_marcas(c: &Clip, marcas: &[(usize, usize)], nombre: &str, dir: Option<&Path>, sr: u32) -> Result<Clip, String> {
    let t = tramo(c).ok_or("la región no es de audio")?;
    let nuevo = engine::estirar_por_tramos(t, marcas, sr as f32);
    if nuevo.is_empty() {
        return Err("no quedó audio".into());
    }
    escribir_region(c, nuevo, &format!("{nombre} tiempo"), dir, sr)
}

/// Escribe `audio` como WAV «<base> <hora>» en la canción (si hay carpeta) y devuelve la región con
/// él, en el lugar de `c` y con su ganancia y fundidos (proporcionales al largo nuevo).
/// Guarda `audio` como WAV del proyecto (si hay carpeta) y devuelve una región que empieza en `inicio`.
pub fn region_de_audio(audio: Vec<[f32; 2]>, inicio: u64, base: &str, dir: Option<&Path>, sr: u32) -> Result<Clip, String> {
    let mut molde = Clip::audio(AudioBuf::new(String::new(), vec![[0.0; 2]]), inicio);
    molde.len = audio.len().max(1) as u64;
    molde.gain = 1.0;
    escribir_region(&molde, audio, base, dir, sr)
}

fn escribir_region(c: &Clip, audio: Vec<[f32; 2]>, base: &str, dir: Option<&Path>, sr: u32) -> Result<Clip, String> {
    let marca = chrono::Local::now().format("%H%M%S").to_string();
    let base = format!("{base} {marca}").replace(['/', '\\'], "_");
    let rel = format!("{}/{base}.wav", project::AUDIO_DIR);
    if let Some(dir) = dir {
        let muestras: Vec<f32> = audio.iter().flat_map(|f| [f[0], f[1]]).collect();
        let _ = std::fs::create_dir_all(dir.join(project::AUDIO_DIR));
        project::write_wav(&dir.join(&rel), sr, 2, 24, &muestras).map_err(|e| format!("no se pudo escribir el audio: {e}"))?;
    }
    let largo = audio.len() as u64;
    let escala = largo as f64 / c.len.max(1) as f64;
    let mut r = Clip::audio(AudioBuf::new(rel, audio), c.start);
    r.gain = c.gain;
    (r.curva_in, r.curva_out) = (c.curva_in, c.curva_out);
    r.fade_in = ((c.fade_in as f64 * escala) as u64).min(largo / 2);
    r.fade_out = ((c.fade_out as f64 * escala) as u64).min(largo / 2);
    Ok(r)
}

/// Marcas para que una región de `bpm_propio` siga el mapa de tempo de la canción (`mapa`: frame y BPM
/// de cada cambio): cada tiempo de la región va adonde la canción llega a ese tiempo, contando desde
/// donde empieza la región (`inicio`, frame de la canción). `largo`: frames de la región.
pub fn marcas_mapa(bpm_propio: f32, inicio: u64, largo: u64, mapa: &[(u64, f32)], sr: u32) -> Vec<(usize, usize)> {
    let srf = sr as f64;
    let paso = srf * 60.0 / bpm_propio.max(1.0) as f64;
    let base = engine::beats_at(mapa, srf, 4, inicio as f64);
    let mut v = vec![];
    let mut k = 1u32;
    while (k as f64 * paso) < largo as f64 {
        let destino = engine::frame_at_beat(mapa, srf, 4, base + k as f64) - inicio as f64;
        if destino > 0.0 {
            v.push(((k as f64 * paso).round() as usize, destino.round() as usize));
        }
        k += 1;
    }
    v
}

/// La región sigue el mapa de tempo de la canción: detecta su tempo (o su mitad o doble, el más
/// cercano al de la canción donde empieza) y estira cada tiempo hasta donde cae en el mapa.
pub fn seguir_mapa(c: &Clip, mapa: &[(u64, f32)], nombre: &str, dir: Option<&Path>, sr: u32) -> Result<Clip, String> {
    let t = tramo(c).ok_or("la región no es de audio")?;
    let propio = engine::detect_bpm(t, sr as f32).ok_or("no se pudo detectar el tempo de la región")?;
    let bpm = engine::bpm_at(mapa, c.start as f64);
    let propio = [propio / 2.0, propio, propio * 2.0].into_iter().min_by(|a, b| (a - bpm).abs().total_cmp(&(b - bpm).abs())).unwrap_or(propio);
    let marcas = marcas_mapa(propio, c.start, c.len, mapa, sr);
    let nuevo = engine::estirar_por_tramos(t, &marcas, sr as f32);
    escribir_region(c, nuevo, &format!("{nombre} a tempo"), dir, sr)
}

/// Audio a MIDI: las notas de la región de audio `c` en una región MIDI nueva, en el mismo lugar y
/// del mismo largo (las notas, desde el comienzo de la región). `None` si no es de audio o no se
/// encontró nada.
pub fn a_midi(c: &Clip, sr: u32, modo: engine::a_midi::Modo, sensibilidad: f32) -> Option<Clip> {
    let t = tramo(c)?;
    let notas: Vec<engine::Note> = engine::a_midi::convertir(t, sr as f32, modo, sensibilidad)
        .into_iter()
        .map(|n| engine::Note::new(n.inicio as u64, (n.fin - n.inicio).max(1) as u64, n.nota, n.vel))
        .collect();
    if notas.is_empty() {
        return None;
    }
    Some(Clip::new(engine::Source::Midi(std::sync::Arc::new(notas)), c.start, c.len))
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
        // En MIDI se cuantiza desde el piano roll (Q); seguir el tempo no hace falta.
        Proceso::Invertir | Proceso::Cuantizar { .. } | Proceso::SeguirTempo(_) => return None,
    };
    r.src = Source::Midi(Arc::new(nuevas));
    Some(r)
}

#[cfg(test)]
mod pruebas_a_midi {
    use super::*;

    #[test]
    fn la_region_midi_queda_en_el_mismo_lugar() {
        let sr = 48_000u32;
        // Medio segundo de La 440 con armónicos, desde el frame 1000 del archivo.
        let mut frames = vec![[0.0f32; 2]; 1000];
        frames.extend((0..sr as usize / 2).map(|i| {
            let t = i as f32 / sr as f32;
            let x = 0.5 * (t * 440.0 * std::f32::consts::TAU).sin() + 0.2 * (t * 880.0 * std::f32::consts::TAU).sin();
            [x, x]
        }));
        let mut c = Clip::audio(AudioBuf::new("la".into(), frames), 96_000);
        c.offset = 1000;
        c.len = sr as u64 / 2;
        let m = a_midi(&c, sr, engine::a_midi::Modo::Melodia, 0.5).unwrap();
        assert_eq!((m.start, m.len), (96_000, sr as u64 / 2));
        let n = m.notes().unwrap();
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].key, 69);
        assert!(n[0].start < 2_000, "empieza al principio de la región: {}", n[0].start);
    }

    #[test]
    fn las_marcas_siguen_un_cambio_de_tempo() {
        // La región a 120 BPM (24 000 frames por tiempo); la canción a 120 y desde el frame 48 000 a 60.
        let mapa = [(0u64, 120.0f32), (48_000, 60.0)];
        let m = marcas_mapa(120.0, 0, 120_000, &mapa, 48_000);
        // Los dos primeros tiempos quedan; después cada tiempo dura el doble.
        assert_eq!(&m[..4], &[(24_000, 24_000), (48_000, 48_000), (72_000, 96_000), (96_000, 144_000)]);
    }
}

