//! Grabación de audio y MIDI en las pistas armadas.
//!
//! Mientras se graba, el reloj de la interfaz vacía las colas del motor (`rec_rx`, `midi_rec_rx`).
//! Al terminar, lo grabado se corre hacia atrás la latencia medida (ida y vuelta para el audio,
//! solo la salida para el MIDI) y se coloca: audio en las pistas de audio armadas (reemplazando lo
//! que había en ese tramo) y notas en las de instrumento (sumadas a la región MIDI donde empezó, o
//! en una región nueva).
use crate::{Estado, Region, TipoPista};
use engine::{AudioBuf, Clip, MidiEvent, Note, Source};
use std::{
    collections::HashMap,
    sync::{Arc, atomic::Ordering::Relaxed},
};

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

impl Estado {
    fn armadas(&self, tipo: TipoPista) -> bool {
        self.pistas
            .iter()
            .any(|p| p.tipo == tipo && p.params.arm.load(Relaxed))
    }

    pub fn grabando(&self) -> bool {
        self.motor.recording.load(Relaxed)
    }

    /// Empieza a grabar desde el cursor (sin loop). Devuelve el aviso para la barra de estado.
    pub fn empezar_grabacion(&mut self) -> Result<String, String> {
        let (audio, midi) = (
            self.armadas(TipoPista::Audio),
            self.armadas(TipoPista::Instrumento),
        );
        if !audio && !midi {
            return Err("Arma una pista con ● (o la tecla R) para grabar en ella".into());
        }
        if audio && self.motor.in_channels == 0 {
            return Err(
                "No hay entrada de audio: elígela en la pantalla de bienvenida → Audio y motor"
                    .into(),
            );
        }
        self.vaciar_colas();
        (self.rec_audio, self.rec_midi, self.rec_midi_origen) = (vec![], vec![], vec![]);
        (self.rec_picos, self.rec_contados, self.rec_vista) = (vec![], 0, vec![]);
        self.motor.looping.store(false, Relaxed);
        // Con cuenta previa: suena el clic los compases elegidos y después empieza a grabar.
        let cuenta = self.ajustes.clic_cuenta.unwrap_or(0);
        if cuenta > 0 {
            self.motor.empezar_cuenta(cuenta, true);
            return Ok(format!("Cuenta previa de {cuenta} {}… después graba (Ctrl+R, Espacio o ■ para terminar)", if cuenta == 1 { "compás" } else { "compases" }));
        }
        self.motor.recording.store(true, Relaxed);
        self.motor.playing.store(true, Relaxed);
        Ok("Grabando… (Ctrl+R, Espacio o ■ para terminar)".into())
    }

    /// Mientras se graba: en cada pista de audio armada, una región provisoria con la onda de lo que
    /// va entrando (desde donde empezó la toma hasta ahora).
    pub fn vista_grabacion(&mut self) {
        const BLOQUE: usize = 256;
        let ich = self.motor.in_channels.max(1);
        let (l, r) = if ich >= 2 { (0, 1) } else { (0, 0) };
        let total = self.rec_audio.len() / ich;
        while self.rec_contados + BLOQUE <= total {
            let a = self.rec_contados * ich;
            let (mut mn, mut mx) = (f32::MAX, f32::MIN);
            for f in self.rec_audio[a..a + BLOQUE * ich].chunks_exact(ich) {
                let v = (f[l] + f[r]) * 0.5;
                mn = mn.min(v);
                mx = mx.max(v);
            }
            self.rec_picos.push((mn, mx));
            self.rec_contados += BLOQUE;
        }
        let sr = self.motor.sample_rate as f32;
        let lat = self.motor.rec_latencia.load(Relaxed);
        let inicio = self.motor.rec_start.load(Relaxed).saturating_sub(lat) as f32 / sr;
        let largo = (self.rec_picos.len() * BLOQUE) as f32 / sr;
        if largo <= 0.0 {
            return;
        }
        for i in 0..self.pistas.len() {
            let p = &self.pistas[i];
            if p.tipo != TipoPista::Audio || !p.params.arm.load(Relaxed) {
                continue;
            }
            let (ancho, alto) = ((largo * self.zoom).max(4.0), (p.alto - 26.0).max(4.0));
            let region = Region {
                inicio,
                largo,
                nombre: format!("● Grabando «{}»…", p.nombre).into(),
                imagen: slint::Image::from_rgba8(onda_de_picos(&self.rec_picos, ancho, alto, self.altura_onda * p.params.in_gain.get())),
                elegida: true,
                ..Default::default()
            };
            let Some(modelo) = self.regiones.get(i) else { continue };
            match self.rec_vista.iter().find(|v| v.0 == i) {
                Some(&(_, fila)) if fila < slint::Model::row_count(&**modelo) => slint::Model::set_row_data(&**modelo, fila, region),
                _ => {
                    modelo.push(region);
                    self.rec_vista.push((i, slint::Model::row_count(&**modelo) - 1));
                }
            }
        }
    }

    /// Pasa lo que llegó a las colas del motor a la grabación en curso.
    pub fn vaciar_colas(&mut self) {
        if let Ok(mut rx) = self.motor.rec_rx.lock() {
            while let Ok(s) = rx.pop() {
                self.rec_audio.push(s);
            }
        }
        if let (Ok(mut rx), Ok(mut origen)) = (self.motor.midi_rec_rx.lock(), self.motor.midi_rec_origen_rx.lock()) {
            while let Ok(e) = rx.pop() {
                self.rec_midi.push(e);
                self.rec_midi_origen.push(origen.pop().unwrap_or(255));
            }
        }
    }

    /// Quita lo que haya en `[a, b)` de la pista `p` (las regiones que lo cruzan quedan recortadas).
    fn vaciar_tramo(&mut self, p: usize, a: u64, b: u64) {
        let mut nuevas = Vec::new();
        for c in std::mem::take(&mut self.pistas[p].clips) {
            if c.end() <= a || c.start >= b {
                nuevas.push(c);
                continue;
            }
            if c.start < a {
                nuevas.push(Clip {
                    len: a - c.start,
                    fade_out: 0,
                    ..c.clone()
                });
            }
            if c.end() > b {
                nuevas.push(Clip {
                    start: b,
                    offset: c.offset + (b - c.start),
                    len: c.end() - b,
                    fade_in: 0,
                    ..c
                });
            }
        }
        self.pistas[p].clips = nuevas;
    }

    /// Termina la grabación y coloca lo grabado. Devuelve el aviso para la barra de estado.
    pub fn terminar_grabacion(&mut self) -> String {
        self.motor.cuenta.store(0, Relaxed);
        self.motor.grabar_tras_cuenta.store(false, Relaxed);
        if !self.motor.recording.swap(false, Relaxed) {
            return String::new();
        }
        self.motor.playing.store(false, Relaxed);
        self.vaciar_colas();
        self.paso();
        let (inicio, fin) = (
            self.motor.rec_start.load(Relaxed),
            self.motor.pos.load(Relaxed),
        );
        let (lat, lat_midi) = (
            self.motor.rec_latencia.load(Relaxed),
            self.motor.rec_latencia_midi.load(Relaxed),
        );
        let ich = self.motor.in_channels.max(1);
        let mut audio = std::mem::take(&mut self.rec_audio);
        let mut midi = std::mem::take(&mut self.rec_midi);
        let origen = std::mem::take(&mut self.rec_midi_origen);
        // Lo grabado llega tarde (lo que tarda el sonido en salir y volver): se corre hacia atrás.
        let sobra = lat.saturating_sub(inicio) as usize;
        audio.drain(..(sobra * ich).min(audio.len()));
        midi.iter_mut()
            .for_each(|m| m.0 = m.0.saturating_sub(lat_midi));
        let ini_a = inicio.saturating_sub(lat);
        // Las notas de cada pista: solo las de su teclado (las de QUANTUM, de todas).
        let notas_para = |puerto: Option<u8>| {
            let suyos: Vec<(u64, MidiEvent)> = midi
                .iter()
                .zip(origen.iter().chain(std::iter::repeat(&255)))
                .filter(|(_, o)| **o == 255 || puerto.is_none_or(|p| p == **o))
                .map(|(e, _)| *e)
                .collect();
            notas_de(&suyos, inicio.saturating_sub(lat_midi), fin.saturating_sub(lat_midi))
        };
        let sr = self.motor.sample_rate;
        let marca = chrono::Local::now().format("%H%M%S").to_string();
        let (mut tomas, mut avisos) = (0, Vec::new());
        for i in 0..self.pistas.len() {
            if !self.pistas[i].params.arm.load(Relaxed) {
                continue;
            }
            match self.pistas[i].tipo {
                TipoPista::Instrumento => {
                    let notas = notas_para(self.puerto_de(&self.pistas[i].teclado));
                    if notas.is_empty() {
                        continue;
                    }
                    let ini_m = inicio.saturating_sub(lat_midi);
                    let pista = &mut self.pistas[i];
                    // Si empezó dentro de una región MIDI, las notas se suman a ella.
                    match pista
                        .clips
                        .iter()
                        .position(|c| c.notes().is_some() && c.start <= ini_m && ini_m < c.end())
                    {
                        Some(j) => {
                            let c = &mut pista.clips[j];
                            let corrimiento = (ini_m as i64 - c.origin()).max(0) as u64;
                            let mut juntas = c.notes().map(|n| (**n).clone()).unwrap_or_default();
                            juntas.extend(notas.iter().map(|n| Note {
                                start: n.start + corrimiento,
                                ..*n
                            }));
                            c.len = c
                                .len
                                .max(fin.saturating_sub(lat_midi).saturating_sub(c.start));
                            c.src = Source::Midi(Arc::new(juntas));
                        }
                        None => pista.clips.push(Clip::new(
                            Source::Midi(Arc::new(notas.clone())),
                            ini_m,
                            fin.saturating_sub(lat_midi).saturating_sub(ini_m).max(1),
                        )),
                    }
                    pista.clips.sort_by_key(|c| c.start);
                    tomas += 1;
                }
                TipoPista::Audio => {
                    let g = self.pistas[i].params.in_gain.get();
                    // Los canales de la entrada de la pista (1+2, 3, …).
                    let Some((l, r)) = self.pistas[i].entrada.canales(ich) else {
                        avisos.push(format!("«{}» no tiene entrada elegida", self.pistas[i].nombre));
                        continue;
                    };
                    let frames: Vec<[f32; 2]> = audio
                        .chunks_exact(ich)
                        .map(|c| [c[l] * g, c[r] * g])
                        .collect();
                    if frames.is_empty() {
                        continue;
                    }
                    if frames
                        .iter()
                        .fold(0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()))
                        < 0.001
                    {
                        avisos.push(format!("«{}» grabó casi silencio", self.pistas[i].nombre));
                    }
                    let nombre = format!("{} {marca}", self.pistas[i].nombre);
                    let buf = AudioBuf::new(nombre.clone(), frames);
                    // Con la canción guardada, el audio queda enseguida en su carpeta.
                    if let Some(dir) = &self.dir {
                        let rel = format!(
                            "{}/{}.wav",
                            project::AUDIO_DIR,
                            nombre.replace(['/', '\\'], "_")
                        );
                        let muestras: Vec<f32> =
                            buf.frames.iter().flat_map(|f| [f[0], f[1]]).collect();
                        let _ = std::fs::create_dir_all(dir.join(project::AUDIO_DIR));
                        match project::write_wav(&dir.join(&rel), sr, 2, 24, &muestras) {
                            Ok(()) => {
                                self.archivos.insert(Arc::as_ptr(&buf) as usize, rel);
                            }
                            Err(e) => avisos.push(format!("no se pudo escribir el audio: {e}")),
                        }
                    }
                    let largo = buf.frames.len() as u64;
                    self.vaciar_tramo(i, ini_a, ini_a + largo);
                    self.pistas[i].clips.push(Clip::audio(buf, ini_a));
                    self.pistas[i].clips.sort_by_key(|c| c.start);
                    tomas += 1;
                }
                TipoPista::Video => {}
            }
            self.refrescar_pista(i);
        }
        self.reconstruir_grafo();
        let mut texto = format!(
            "Grabación terminada: {tomas} {} · latencia compensada {:.1} ms",
            if tomas == 1 { "toma" } else { "tomas" },
            lat as f64 * 1000.0 / sr as f64
        );
        if !avisos.is_empty() {
            texto += &format!(" · {}", avisos.join("; "));
        }
        texto
    }
}

/// Imagen de la onda desde picos (mín, máx) ya calculados: una raya por columna.
fn onda_de_picos(picos: &[(f32, f32)], ancho: f32, alto: f32, altura: f32) -> slint::SharedPixelBuffer<slint::Rgba8Pixel> {
    let (w, h) = ((ancho.ceil() as usize).clamp(1, 8192), (alto.ceil() as usize).clamp(1, 2048));
    let mut img = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w as u32, h as u32);
    if picos.is_empty() {
        return img;
    }
    let (medio, amp) = (h as f32 / 2.0, h as f32 / 2.0 * 0.98);
    let px = img.make_mut_slice();
    for x in 0..w {
        let a = x * picos.len() / w;
        let b = ((x + 1) * picos.len() / w).max(a + 1).min(picos.len());
        let (mn, mx) = picos[a..b].iter().fold((f32::MAX, f32::MIN), |(m, n), p| (m.min(p.0), n.max(p.1)));
        let y0 = medio - (mx * altura).clamp(-1.0, 1.0) * amp;
        let y1 = (medio - (mn * altura).clamp(-1.0, 1.0) * amp).max(y0 + 1.0);
        for y in (y0.floor().max(0.0) as usize)..((y1.ceil() as usize).min(h)) {
            px[y * w + x] = slint::Rgba8Pixel { r: 255, g: 255, b: 255, a: 255 };
        }
    }
    img
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn notas_con_pedal() {
        let ev = [
            (100, [0x90, 60, 90]),
            (200, [0xB0, 64, 127]),
            (300, [0x80, 60, 0]),
            (400, [0x90, 64, 80]),
            (500, [0xB0, 64, 0]),
            (600, [0x80, 64, 0]),
        ];
        let n = notas_de(&ev, 100, 1000);
        // Do: de 0 hasta que se levanta el pedal (400); mi: de 300 a 500 (sigue sonando sin pedal).
        assert_eq!(
            n.iter()
                .map(|x| (x.key, x.start, x.len))
                .collect::<Vec<_>>(),
            vec![(60, 0, 400), (64, 300, 200)]
        );
    }

    #[test]
    fn tecla_apretada_hasta_el_final() {
        let n = notas_de(&[(0, [0x90, 72, 100])], 0, 480);
        assert_eq!((n[0].start, n[0].len), (0, 480));
    }
}
