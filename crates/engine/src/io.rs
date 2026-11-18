//! Decodificación de archivos (symphonia) y remuestreo.
use std::{fs::File, path::Path};
use symphonia::core::{codecs::audio::AudioDecoderOptions, formats::TrackType, io::MediaSourceStream};

/// Decodifica WAV, FLAC, OGG, MP3, AAC/M4A o ALAC a estéreo, remuestreado a `rate`.
/// Lee un archivo de audio (wav, mp3/mp2/mp1, flac, ogg, m4a/aac/alac, aiff, mka…) a estéreo en
/// `rate`. Lo que no se puede leer directamente (video MPEG, wma, opus…) se intenta con `ffmpeg`,
/// si está instalado en el sistema.
pub fn decode(path: &Path, rate: u32) -> anyhow::Result<Vec<[f32; 2]>> {
    decode_info(path, rate).map(|d| d.frames)
}

/// Lo leído de un archivo y cómo era el original.
pub struct Decodificado {
    /// Estéreo, ya en la frecuencia pedida.
    pub frames: Vec<[f32; 2]>,
    /// Frecuencia y canales del archivo (0 si no se sabe).
    pub frecuencia: u32,
    pub canales: usize,
}

/// Como [`decode`], y además la frecuencia y los canales que tenía el archivo.
pub fn decode_info(path: &Path, rate: u32) -> anyhow::Result<Decodificado> {
    match decode_directo(path, rate) {
        Ok(d) if !d.frames.is_empty() => Ok(d),
        r => match decode_ffmpeg(path, rate) {
            Some(frames) => Ok(Decodificado { frames, frecuencia: 0, canales: 0 }),
            None => match r {
                Ok(d) => Ok(d),
                Err(e) => Err(anyhow::anyhow!("{e:#} (para este formato instala ffmpeg)")),
            },
        },
    }
}

/// Con `ffmpeg` del sistema: audio a f32 estéreo intercalado por la salida estándar.
fn decode_ffmpeg(path: &Path, rate: u32) -> Option<Vec<[f32; 2]>> {
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "2", "-ar", &rate.to_string(), "-f", "f32le", "-"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() < 8 {
        return None;
    }
    Some(
        out.stdout
            .chunks_exact(8)
            .map(|c| [f32::from_le_bytes([c[0], c[1], c[2], c[3]]), f32::from_le_bytes([c[4], c[5], c[6], c[7]])])
            .collect(),
    )
}

fn decode_directo(path: &Path, rate: u32) -> anyhow::Result<Decodificado> {
    let mss = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let mut hint = symphonia::core::formats::probe::Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe().probe(&hint, mss, Default::default(), Default::default())?;
    let track = format.default_track(TrackType::Audio).ok_or_else(|| anyhow::anyhow!("sin pista de audio"))?;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| anyhow::anyhow!("códec no soportado"))?;
    let mut decoder = symphonia::default::get_codecs().make_audio_decoder(params, &AudioDecoderOptions::default())?;
    let (id, mut src_rate) = (track.id, params.sample_rate.unwrap_or(rate));
    let (mut frames, mut tmp, mut canales) = (Vec::new(), Vec::<f32>::new(), 0);
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            // Algunos contenedores señalan el final con un EOF en lugar de `None`.
            Ok(None) | Err(symphonia::core::errors::Error::IoError(_)) => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id != id {
            continue;
        }
        let buf = match decoder.decode(&packet) {
            Ok(b) => b,
            Err(symphonia::core::errors::Error::DecodeError(_)) => continue,
            Err(symphonia::core::errors::Error::IoError(_)) => break,
            Err(e) => return Err(e.into()),
        };
        let ch = buf.spec().channels().count().max(1);
        canales = ch;
        src_rate = buf.spec().rate();
        tmp.resize(buf.samples_interleaved(), 0.0);
        buf.copy_to_slice_interleaved(&mut tmp);
        frames.extend(tmp.chunks(ch).map(|c| [c[0], *c.get(1).unwrap_or(&c[0])]));
    }
    Ok(Decodificado { frames: resample(frames, src_rate, rate), frecuencia: src_rate, canales })
}

/// Remuestreo lineal de `from` a `to` Hz (suficiente para esta etapa del proyecto).
pub fn resample(frames: Vec<[f32; 2]>, from: u32, to: u32) -> Vec<[f32; 2]> {
    if from == to || frames.is_empty() {
        return frames;
    }
    resample_by(&frames, from as f64 / to as f64)
}

/// Remuestreo lineal avanzando `step` muestras de entrada por cada muestra de salida.
pub fn resample_by(frames: &[[f32; 2]], step: f64) -> Vec<[f32; 2]> {
    if frames.is_empty() {
        return vec![];
    }
    (0..(frames.len() as f64 / step) as usize)
        .map(|i| {
            let x = i as f64 * step;
            let (a, b, f) = (frames[(x as usize).min(frames.len() - 1)], frames[(x as usize + 1).min(frames.len() - 1)], x.fract() as f32);
            [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
        })
        .collect()
}
