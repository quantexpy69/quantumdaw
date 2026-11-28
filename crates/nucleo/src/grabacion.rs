//! Grabación de audio y MIDI en las pistas armadas, sin nada de la interfaz.
//!
//! Mientras se graba, la interfaz llama a `vaciar` en cada cuadro (vacía las colas del motor) y a
//! `picos` para dibujar la onda que va entrando. Al terminar, lo grabado se corre hacia atrás la
//! latencia medida (ida y vuelta para el audio, solo la salida para el MIDI) y se coloca: audio en
//! las pistas de audio armadas (reemplazando lo que había en ese tramo, y escrito enseguida en la
//! carpeta de la canción) y notas en las de instrumento (sumadas a la región MIDI donde empezó, o
//! en una región nueva).
use crate::pista::{Pista, TipoPista};
use engine::{AudioBuf, Clip, Engine, MidiEvent, Note, Source};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, atomic::Ordering::Relaxed},
};

/// Frames por cada pico de la vista mientras se graba.
pub const BLOQUE: usize = 256;

/// Notas a partir de los eventos MIDI grabados (posición relativa a `inicio`); el pedal de sustain
/// alarga las notas soltadas con él abajo. Las teclas que siguen apretadas terminan en `fin`.
pub fn notas_de(eventos: &[(u64, MidiEvent)], inicio: u64, fin: u64) -> Vec<Note> {
    let mut notas = vec![];
    let mut apretadas: HashMap<u8, (u64, u8)> = HashMap::new();
    let (mut pedal, mut sostenidas) = (false, vec![]);
    for &(t, e) in eventos {
        let rel = t.saturating_sub(inicio);
        let cerrar: Vec<u8> = match (e[0] & 0xF0, e[2]) {
            (0x90, v) if v > 0 => {
                sostenidas.retain(|&k| k != e[1]);
                if let Some((s, v)) = apretadas.insert(e[1], (rel, v)) {
                    notas.push(Note::new(s, (rel - s).max(1), e[1], v));
                }
                vec![]
            }
            (0x80 | 0x90, _) if pedal => {
                sostenidas.push(e[1]);
                vec![]
            }
            (0x80 | 0x90, _) => vec![e[1]],
            (0xB0, v) if e[1] == 64 => {
                pedal = v >= 64;
                if pedal {
                    vec![]
                } else {
                    std::mem::take(&mut sostenidas)
                }
            }
            _ => vec![],
        };
        for tecla in cerrar {
            if let Some((s, v)) = apretadas.remove(&tecla) {
                notas.push(Note::new(s, (rel - s).max(1), tecla, v));
            }
        }
    }
    notas.extend(
        apretadas
            .into_iter()
            .map(|(tecla, (s, v))| Note::new(s, fin.saturating_sub(inicio + s).max(1), tecla, v)),
    );
    notas.sort_by_key(|n| (n.start, n.key));
    notas
}

/// La toma en curso: lo que llegó de las colas del motor y los picos para la vista.
#[derive(Default)]
pub struct Grabacion {
    audio: Vec<f32>,
    midi: Vec<(u64, MidiEvent)>,
    origen: Vec<u8>,
    /// (mín, máx) por cada `BLOQUE` frames de lo grabado (mezcla de los dos primeros canales).
    pub picos: Vec<(f32, f32)>,
    contados: usize,
}

fn armadas(pistas: &[Pista], tipo: TipoPista) -> bool {
    pistas.iter().any(|p| p.tipo == tipo && p.params.arm.load(Relaxed))
}

impl Grabacion {
    /// Empieza a grabar desde el cursor (sin loop), con `cuenta` compases de cuenta previa.
    /// Devuelve el aviso para la barra de estado.
    pub fn empezar(&mut self, m: &Engine, pistas: &[Pista], cuenta: u32) -> Result<String, String> {
        let (audio, midi) = (armadas(pistas, TipoPista::Audio), armadas(pistas, TipoPista::Instrumento));
        if !audio && !midi {
            return Err("Arma una pista con ● (botón R de la cabecera) para grabar en ella".into());
        }
        if audio && m.in_channels == 0 {
            return Err("No hay entrada de audio: elígela en Inicio → Audio".into());
        }
        *self = Self::default();
        self.vaciar(m);
        *self = Self::default();
        m.looping.store(false, Relaxed);
        if cuenta > 0 {
            m.empezar_cuenta(cuenta, true);
            return Ok(format!("Cuenta previa de {cuenta} {}… después graba (Espacio o ■ para terminar)", if cuenta == 1 { "compás" } else { "compases" }));
        }
        m.recording.store(true, Relaxed);
        m.playing.store(true, Relaxed);
        Ok("Grabando… (Espacio o ■ para terminar)".into())
    }

    /// Pasa lo que llegó a las colas del motor a la toma y calcula los picos nuevos.
    pub fn vaciar(&mut self, m: &Engine) {
        if let Ok(mut rx) = m.rec_rx.lock() {
            while let Ok(s) = rx.pop() {
                self.audio.push(s);
            }
        }
        if let (Ok(mut rx), Ok(mut origen)) = (m.midi_rec_rx.lock(), m.midi_rec_origen_rx.lock()) {
            while let Ok(e) = rx.pop() {
                self.midi.push(e);
                self.origen.push(origen.pop().unwrap_or(255));
            }
        }
        let ich = m.in_channels.max(1);
        let (l, r) = if ich >= 2 { (0, 1) } else { (0, 0) };
        let total = self.audio.len() / ich;
        while self.contados + BLOQUE <= total {
            let a = self.contados * ich;
            let (mut mn, mut mx) = (f32::MAX, f32::MIN);
            for f in self.audio[a..a + BLOQUE * ich].chunks_exact(ich) {
                let v = (f[l] + f[r]) * 0.5;
                mn = mn.min(v);
                mx = mx.max(v);
            }
            self.picos.push((mn, mx));
            self.contados += BLOQUE;
        }
    }

    /// Las notas tocadas hasta ahora en la toma (para verlas crecer mientras se graba), de las que
    /// llegan del teclado `puerto` (`None`: de todos), y el frame de la canción desde donde van. Las
    /// teclas que siguen apretadas llegan hasta el cursor.
    pub fn notas_en_curso(&self, m: &Engine, puerto: Option<u8>) -> (u64, Vec<Note>) {
        let lat = m.rec_latencia_midi.load(Relaxed);
        let (inicio, fin) = (m.rec_start.load(Relaxed).saturating_sub(lat), m.pos.load(Relaxed).saturating_sub(lat));
        let suyos: Vec<(u64, MidiEvent)> = self
            .midi
            .iter()
            .zip(self.origen.iter().chain(std::iter::repeat(&255)))
            .filter(|(_, o)| **o == 255 || puerto.is_none_or(|p| p == **o))
            .map(|(e, _)| (e.0.saturating_sub(lat), e.1))
            .collect();
        (inicio, notas_de(&suyos, inicio, fin))
    }

    /// Desde qué frame de la canción va la toma de audio (ya corrida la latencia).
    pub fn inicio(m: &Engine) -> u64 {
        m.rec_start.load(Relaxed).saturating_sub(m.rec_latencia.load(Relaxed))
    }

    /// Termina la grabación y coloca lo grabado en `pistas`. `puerto_de` dice de qué teclado
    /// escucha cada pista de instrumento (`None`: de todos). Devuelve el aviso para la barra de
    /// estado (vacío si no se estaba grabando).
    pub fn terminar(&mut self, m: &Engine, pistas: &mut [Pista], dir: Option<&Path>, puerto_de: impl Fn(&Pista) -> Option<u8>) -> String {
        m.cuenta.store(0, Relaxed);
        m.grabar_tras_cuenta.store(false, Relaxed);
        if !m.recording.swap(false, Relaxed) {
            return String::new();
        }
        m.playing.store(false, Relaxed);
        self.vaciar(m);
        let (inicio, fin) = (m.rec_start.load(Relaxed), m.pos.load(Relaxed));
        let (lat, lat_midi) = (m.rec_latencia.load(Relaxed), m.rec_latencia_midi.load(Relaxed));
        let ich = m.in_channels.max(1);
        let tomado = std::mem::take(self);
        let (mut audio, mut midi, origen) = (tomado.audio, tomado.midi, tomado.origen);
        // Lo grabado llega tarde (lo que tarda el sonido en salir y volver): se corre hacia atrás.
        let sobra = lat.saturating_sub(inicio) as usize;
        audio.drain(..(sobra * ich).min(audio.len()));
        midi.iter_mut().for_each(|e| e.0 = e.0.saturating_sub(lat_midi));
        let ini_a = inicio.saturating_sub(lat);
        let notas_para = |puerto: Option<u8>| {
            let suyos: Vec<(u64, MidiEvent)> = midi
                .iter()
                .zip(origen.iter().chain(std::iter::repeat(&255)))
                .filter(|(_, o)| **o == 255 || puerto.is_none_or(|p| p == **o))
                .map(|(e, _)| *e)
                .collect();
            notas_de(&suyos, inicio.saturating_sub(lat_midi), fin.saturating_sub(lat_midi))
        };
        let sr = m.sample_rate;
        let marca = chrono::Local::now().format("%H%M%S").to_string();
        let (mut tomas, mut avisos) = (0, Vec::new());
        for pista in pistas.iter_mut() {
            if !pista.params.arm.load(Relaxed) {
                continue;
            }
            match pista.tipo {
                TipoPista::Instrumento => {
                    let notas = notas_para(puerto_de(pista));
                    if notas.is_empty() {
                        continue;
                    }
                    let ini_m = inicio.saturating_sub(lat_midi);
                    let fin_m = fin.saturating_sub(lat_midi);
                    match pista.clips.iter().position(|c| c.notes().is_some() && c.start <= ini_m && ini_m < c.end()) {
                        Some(j) => {
                            let c = &mut pista.clips[j];
                            let corrimiento = (ini_m as i64 - c.origin()).max(0) as u64;
                            let mut juntas = c.notes().map(|n| (**n).clone()).unwrap_or_default();
                            juntas.extend(notas.iter().map(|n| Note { start: n.start + corrimiento, ..*n }));
                            c.len = c.len.max(fin_m.saturating_sub(c.start));
                            c.src = Source::Midi(Arc::new(juntas));
                        }
                        None => pista.clips.push(Clip::new(Source::Midi(Arc::new(notas)), ini_m, fin_m.saturating_sub(ini_m).max(1))),
                    }
                    pista.clips.sort_by_key(|c| c.start);
                    tomas += 1;
                }
                TipoPista::Audio => {
                    let g = pista.params.in_gain.get();
                    let Some((l, r)) = pista.entrada.canales(ich) else {
                        avisos.push(format!("«{}» no tiene entrada elegida", pista.nombre));
                        continue;
                    };
                    let frames: Vec<[f32; 2]> = audio.chunks_exact(ich).map(|c| [c[l] * g, c[r] * g]).collect();
                    if frames.is_empty() {
                        continue;
                    }
                    if frames.iter().fold(0f32, |x, f| x.max(f[0].abs()).max(f[1].abs())) < 0.001 {
                        avisos.push(format!("«{}» grabó casi silencio", pista.nombre));
                    }
                    let nombre = format!("{} {marca}", pista.nombre).replace(['/', '\\'], "_");
                    let rel = format!("{}/{nombre}.wav", project::AUDIO_DIR);
                    if let Some(dir) = dir {
                        let muestras: Vec<f32> = frames.iter().flat_map(|f| [f[0], f[1]]).collect();
                        let _ = std::fs::create_dir_all(dir.join(project::AUDIO_DIR));
                        if let Err(e) = project::write_wav(&dir.join(&rel), sr, 2, 24, &muestras) {
                            avisos.push(format!("no se pudo escribir el audio: {e}"));
                        }
                    }
                    let buf = AudioBuf::new(rel, frames);
                    let largo = buf.frames.len() as u64;
                    vaciar_tramo(pista, ini_a, ini_a + largo);
                    pista.clips.push(Clip::audio(buf, ini_a));
                    pista.clips.sort_by_key(|c| c.start);
                    tomas += 1;
                }
                TipoPista::Video => {}
            }
        }
        let mut texto = format!("Grabación terminada: {tomas} {} · latencia compensada {:.1} ms", if tomas == 1 { "toma" } else { "tomas" }, lat as f64 * 1000.0 / sr as f64);
        if !avisos.is_empty() {
            texto += &format!(" · {}", avisos.join("; "));
        }
        texto
    }
}

/// Quita lo que haya en `[a, b)` de la pista (las regiones que lo cruzan quedan recortadas).
fn vaciar_tramo(p: &mut Pista, a: u64, b: u64) {
    let mut nuevas = Vec::new();
    for c in std::mem::take(&mut p.clips) {
        if c.end() <= a || c.start >= b {
            nuevas.push(c);
            continue;
        }
        if c.start < a {
            nuevas.push(Clip { len: a - c.start, fade_out: 0, ..c.clone() });
        }
        if c.end() > b {
            nuevas.push(Clip { start: b, offset: c.offset + (b - c.start), len: c.end() - b, fade_in: 0, ..c });
        }
    }
    p.clips = nuevas;
}

#[cfg(test)]
mod pruebas_en_curso {
    use super::*;

    #[test]
    fn las_notas_se_ven_mientras_se_graba() {
        let m = Engine::sin_dispositivo(48_000, 1);
        m.rec_start.store(48_000, Relaxed);
        m.pos.store(96_000, Relaxed);
        let mut g = Grabacion::default();
        // Una nota terminada y otra todavía apretada (llega hasta el cursor).
        g.midi = vec![(50_000, [0x90, 60, 100]), (60_000, [0x80, 60, 0]), (70_000, [0x90, 64, 90])];
        let (inicio, notas) = g.notas_en_curso(&m, None);
        assert_eq!(inicio, 48_000);
        assert_eq!(notas.len(), 2);
        assert_eq!((notas[0].start, notas[0].len, notas[0].key), (2_000, 10_000, 60));
        assert_eq!((notas[1].start, notas[1].len, notas[1].key), (22_000, 26_000, 64));
    }
}
