//! Motor de audio en tiempo real. El hilo de audio solo lee atómicos, un `ArcSwap`
//! con el grafo de pistas y ring buffers sin locks: no bloquea ni reserva memoria.
pub mod bateria;
pub mod curvas;
pub mod opto;
pub mod igualar;
mod caja;
mod devices;
pub mod loudness;
pub mod lv2;
pub mod pro;
mod dsp;
pub mod afinacion;
pub mod antipop;
pub mod dereverb;
pub mod voz_limpia;
pub mod reparacion;
pub mod eq_pro;
mod sobremuestreo;
mod reverb_fdn;
pub mod expresion;
mod fx;
pub mod fx_nuevos;
pub mod midi_fx;
pub mod a_midi;
mod io;
mod sampler;
mod synth;
pub mod keys;
mod dspreset;
pub mod vst2;
pub mod vst3;
mod tempo;

pub use devices::{DeviceInfo, MidiConnections, SalidaAbierta, SalidaMidi, abrir_salida_midi, midi_salidas, ns_de, al_llegar_control, aplicar_curva_fuerza, poner_curva_fuerza, audio_devices, bloque_forzado, actividad_midi, conectar_midi_puertos, conectar_midi_puertos_menos, connect_midi, controles, llegadas_desde, midi_ports, registrar_llegada, tomar_controles};
pub use dsp::{curva_de_tono, detect_bpm, estirar_por_tramos, find_onsets, find_peaks, find_silences, marcas_cuantizar, peak, pitch_shift, stretch, tono_en};
pub use fx::{BANDAS, Fx, FxKind, PUNTOS, Vivo, biquad, curves_banda, curves_response, db, eq_response, frecuencia_banda};
pub use io::{Decodificado as AudioLeido, decode, decode_info, resample};
pub use sampler::{Controles, Mando, Sampler};
pub use keys::{KEYS_PARAMS, VISTA_ORGANO, VISTA_PIANO};
pub use synth::{KEYS_BASE, SYNTH_PARAMS, Synth, param_def};
pub use tempo::{beat_len, beats_at, bpm_at, frame_at_beat};

use arc_swap::{ArcSwap, ArcSwapOption};
use cpal::traits::{DeviceTrait, StreamTrait};
use std::{
    f64::consts::TAU,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI32, AtomicI64, AtomicU32, AtomicU64, Ordering::Relaxed},
    },
};

pub const BLOCK: usize = 1024;
/// Búfer cuando no se eligió uno. En Linux el «del sistema» de ALSA sobre PipeWire es de 512 o más
/// (10 ms o más por bloque y se nota al tocar); 256 muestras son unos 5 ms a 48 kHz.
pub const BUFFER_AUTOMATICO: u32 = if cfg!(target_os = "linux") { 256 } else { 0 };
pub const PEAK_BLOCK: usize = 256;
const FADE: u64 = 64;
const MAX_EVENTS: usize = 256;
pub type MidiEvent = [u8; 3];

#[derive(Default)]
pub struct AtomicF32(AtomicU32);
impl AtomicF32 {
    pub fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn set(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed)
    }
    /// Válido para valores >= 0, cuyo orden de bits coincide con el numérico.
    fn max(&self, v: f32) {
        self.0.fetch_max(v.to_bits(), Relaxed);
    }
    /// Lee el pico acumulado y lo reinicia (usado por los medidores de la UI).
    pub fn take(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Relaxed))
    }
}

/// Posición del fader (0..1, curva cuadrática sobre -60..+6 dB) a ganancia lineal.
pub fn fader_gain(pos: f32) -> f32 {
    if pos <= 1e-4 { 0.0 } else { 10f32.powf((pos.min(1.0).sqrt() * 66.0 - 60.0) / 20.0) }
}
pub fn fader_pos(gain: f32) -> f32 {
    if gain <= 0.0 { 0.0 } else { ((20.0 * gain.log10() + 60.0) / 66.0).clamp(0.0, 1.0).powi(2) }
}

/// Valor interpolado de una curva de automatización en el frame `f`.
pub fn automation_at(points: &[(u64, f32)], f: u64) -> Option<f32> {
    let i = points.partition_point(|p| p.0 <= f);
    match (i.checked_sub(1).map(|j| points[j]), points.get(i).copied()) {
        (Some(a), Some(b)) => Some(a.1 + (b.1 - a.1) * (f - a.0) as f32 / (b.0 - a.0).max(1) as f32),
        (Some(p), None) | (None, Some(p)) => Some(p.1),
        (None, None) => None,
    }
}

/// Audio decodificado de un archivo, compartido entre todos sus clips.
pub struct AudioBuf {
    pub file: String,
    pub frames: Vec<[f32; 2]>,
    /// Pico absoluto por bloque de `PEAK_BLOCK` frames, para dibujar la onda.
    pub peaks: Vec<f32>,
}

impl AudioBuf {
    pub fn new(file: String, frames: Vec<[f32; 2]>) -> Arc<Self> {
        let peaks = frames.chunks(PEAK_BLOCK).map(|c| c.iter().fold(0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()))).collect();
        Arc::new(Self { file, frames, peaks })
    }
}

/// Nota MIDI; `start` es relativo al origen del material (inicio del clip menos `offset`).
#[derive(Clone, Copy, PartialEq)]
pub struct Note {
    pub start: u64,
    pub len: u64,
    pub key: u8,
    pub vel: u8,
    /// Ganancia de la nota: 100 = 0 dB (amplitud (gain/100)²), 127 ≈ +4 dB, 0 = silencio.
    pub gain: u8,
    /// Ataque propio de la nota: 0 = el del instrumento, 1..127 = hasta 2 s.
    pub attack: u8,
    /// Silenciada: queda en la región (gris) pero no suena.
    pub silenciada: bool,
    /// Probabilidad de sonar en cada pasada (0..100 %).
    pub prob: u8,
    /// Azar de la fuerza en cada pasada (± este valor).
    pub azar: u8,
    /// Condición por vuelta del bucle (ver `cumple_condicion`): 0 = siempre.
    pub cond: u8,
}

/// Condiciones de las notas (como en los secuenciadores de pasos): (código, nombre).
pub const CONDICIONES: [(u8, &str); 12] = [
    (0, "Siempre"),
    (1, "Solo la 1.ª vuelta"),
    (2, "Menos la 1.ª vuelta"),
    (0x20, "1.ª de cada 2"),
    (0x21, "2.ª de cada 2"),
    (0x30, "1.ª de cada 3"),
    (0x31, "2.ª de cada 3"),
    (0x32, "3.ª de cada 3"),
    (0x40, "1.ª de cada 4"),
    (0x41, "2.ª de cada 4"),
    (0x42, "3.ª de cada 4"),
    (0x43, "4.ª de cada 4"),
];

/// Si una nota con la condición `c` suena en la vuelta `vuelta` del bucle (0 = la primera desde
/// que arrancó la canción): 0 siempre; 1 solo la primera; 2 todas menos la primera; 16·n + k: la
/// vuelta k+1 de cada n.
pub fn cumple_condicion(c: u8, vuelta: u64) -> bool {
    match c {
        0 => true,
        1 => vuelta == 0,
        2 => vuelta > 0,
        _ => {
            let n = (c >> 4) as u64;
            n < 2 || vuelta % n == (c & 0x0F) as u64
        }
    }
}

/// Un control dentro de una región MIDI: CC, pitch bend o aftertouch de canal, en `at` (frames
/// desde el origen del material, como las notas).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control {
    pub at: u64,
    /// 0xB0 control (CC), 0xE0 pitch bend, 0xD0 aftertouch de canal, 0xC0 cambio de programa.
    pub tipo: u8,
    /// Número de CC (0..127); en pitch bend y aftertouch no se usa.
    pub num: u8,
    /// 0..127 (CC, aftertouch) o 0..16383 (pitch bend; 8192 = centro).
    pub valor: u16,
}

impl Control {
    /// El mensaje MIDI de este control.
    pub fn evento(&self) -> MidiEvent {
        match self.tipo {
            0xE0 => [0xE0, (self.valor & 0x7F) as u8, ((self.valor >> 7) & 0x7F) as u8],
            0xD0 => [0xD0, self.valor.min(127) as u8, 0],
            0xC0 => [0xC0, self.valor.min(127) as u8, 0],
            _ => [0xB0, self.num & 0x7F, self.valor.min(127) as u8],
        }
    }
}

/// Controladores MIDI que preceden a cada nota de una región: ganancia (General Purpose 1) y
/// ataque (Sound Controller 4, «Attack Time»). Solo afectan a la nota que sigue.
pub const CC_GANANCIA: u8 = 16;
pub const CC_ATAQUE: u8 = 73;

impl Note {
    pub fn new(start: u64, len: u64, key: u8, vel: u8) -> Self {
        Self { start, len, key, vel, gain: 100, attack: 0, silenciada: false, prob: 100, azar: 0, cond: 0 }
    }
}

/// Sorteo fijo de una nota en una pasada: el mismo número para la misma nota y la misma `ronda`
/// (así el note off acompaña al note on y exportar da lo mismo que se oyó).
fn sorteo(start: u64, key: u8, ronda: u64, sal: u64) -> u64 {
    let mut z = start ^ ((key as u64) << 56) ^ ronda.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ sal;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Amplitud de la ganancia de una nota.
pub fn ganancia_nota(g: u8) -> f32 {
    (g as f32 / 100.0).powi(2)
}

/// Milisegundos del ataque de una nota (0 = el del instrumento).
pub fn ataque_ms(a: u8) -> f32 {
    (a as f32 / 127.0).powi(2) * 2000.0
}

/// Material de un clip: audio decodificado o notas MIDI (inmutables, compartidos).
#[derive(Clone)]
pub enum Source {
    Audio(Arc<AudioBuf>),
    Midi(Arc<Vec<Note>>),
}

/// Región no destructiva colocada en el timeline (en frames).
#[derive(Clone)]
pub struct Clip {
    pub src: Source,
    pub start: u64,
    pub offset: u64,
    pub len: u64,
    pub fade_in: u64,
    pub fade_out: u64,
    /// La forma de cada fundido.
    pub curva_in: curvas::Curva,
    pub curva_out: curvas::Curva,
    pub gain: f32,
    /// Línea de ganancia de la región: (frame del material, dB). Como está en frames del material (no
    /// del timeline), se mueve con la región y sobrevive a los recortes.
    pub ganancia: Option<Arc<Vec<(u64, f32)>>>,
    /// Las curvas de los tramos de esa línea (los que no están van en línea recta).
    pub ganancia_curvas: Option<Arc<curvas::Curvas>>,
    /// Estado de selección de la UI.
    pub selected: bool,
    /// Curva de tono: el audio sin procesar (la fuente es el procesado) y la clave de lo que se
    /// procesó (para rehacerlo si cambia la curva, la posición o el recorte).
    pub original: Option<Arc<AudioBuf>>,
    pub tono_clave: u64,
    /// Controles de una región MIDI (CC, pitch bend, aftertouch), ordenados por `at`.
    pub controles: Option<Arc<Vec<Control>>>,
}

impl Clip {
    pub fn new(src: Source, start: u64, len: u64) -> Self {
        Self { src, start, offset: 0, len, fade_in: 0, fade_out: 0, curva_in: Default::default(), curva_out: Default::default(), gain: 1.0, ganancia: None, ganancia_curvas: None, selected: false, original: None, tono_clave: 0, controles: None }
    }
    pub fn audio(buf: Arc<AudioBuf>, start: u64) -> Self {
        Self::new(Source::Audio(buf.clone()), start, buf.frames.len() as u64)
    }
    pub fn end(&self) -> u64 {
        self.start + self.len
    }
    pub fn buf(&self) -> Option<&Arc<AudioBuf>> {
        if let Source::Audio(b) = &self.src { Some(b) } else { None }
    }
    pub fn notes(&self) -> Option<&Arc<Vec<Note>>> {
        if let Source::Midi(n) = &self.src { Some(n) } else { None }
    }
    /// Frame absoluto donde estaría el inicio del material.
    pub fn origin(&self) -> i64 {
        self.start as i64 - self.offset as i64
    }

    /// Recorta el clip a `[a, b)`; `None` si no se solapan. Los fades solo se conservan en los bordes originales.
    pub fn trim(&self, a: u64, b: u64) -> Option<Self> {
        let (s, e) = (self.start.max(a), self.end().min(b));
        (s < e).then(|| Self {
            start: s,
            offset: self.offset + s - self.start,
            len: e - s,
            fade_in: if s == self.start { self.fade_in } else { 0 },
            fade_out: if e == self.end() { self.fade_out } else { 0 },
            ..self.clone()
        })
    }

    fn gain_at(&self, t: u64) -> f32 {
        let (rel, to_end) = (t - self.start, self.end() - t);
        // Micro-fundido en los bordes: evita clics al cortar.
        self.nivel(t) * ((rel.min(to_end - 1)) as f32 / FADE as f32).min(1.0)
    }

    /// Volumen de la región en el frame `t` (entre su comienzo y su final): su ganancia, su línea de
    /// volumen y sus fundidos.
    pub fn nivel(&self, t: u64) -> f32 {
        let (rel, to_end) = (t.saturating_sub(self.start), self.end().saturating_sub(t));
        let mut g = self.gain;
        if let Some(db) = self.ganancia.as_deref().and_then(|l| curvas::valor_en(l, self.ganancia_curvas.as_deref().map_or(&[], |c| c), self.offset + rel)) {
            g *= 10f32.powf(db / 20.0);
        }
        if rel < self.fade_in {
            g *= self.curva_in.valor(rel as f32 / self.fade_in as f32);
        }
        if to_end < self.fade_out {
            g *= self.curva_out.valor(to_end as f32 / self.fade_out as f32);
        }
        g
    }

    /// ¿Es una región MIDI con el volumen tocado (ganancia, línea o fundidos)?
    fn midi_con_volumen(&self) -> bool {
        self.notes().is_some() && (self.gain != 1.0 || self.fade_in > 0 || self.fade_out > 0 || self.ganancia.is_some())
    }

    fn read(&self, pos: u64, out: &mut [[f32; 2]]) {
        let Source::Audio(buf) = &self.src else {
            return;
        };
        for t in pos.max(self.start)..(pos + out.len() as u64).min(self.end()) {
            let Some(s) = buf.frames.get((self.offset + t - self.start) as usize) else {
                break;
            };
            let g = self.gain_at(t);
            let o = &mut out[(t - pos) as usize];
            o[0] += s[0] * g;
            o[1] += s[1] * g;
        }
    }

    /// Añade a `ev` los note on/off que caen en `[pos, end)` (offset dentro del bloque), con las
    /// propiedades MIDI en tiempo real de la pista (`prop`).
    fn events(&self, pos: u64, end: u64, ev: &mut Events, prop: PropMidi) {
        let Source::Midi(notes) = &self.src else {
            return;
        };
        let origin = self.origin();
        for n in notes.iter() {
            let original = origin + n.start as i64;
            if original < self.start as i64 || original >= self.end() as i64 {
                continue;
            }
            if n.silenciada || !cumple_condicion(n.cond, prop.vuelta) {
                continue;
            }
            let (on, off) = prop.aplicar(original, n.len as i64);
            let off = off.min(self.end() as i64).max(on + 1);
            if (pos as i64..end as i64).contains(&on) {
                // Probabilidad: en esta pasada suena o no (el note off va igual, no molesta).
                if n.prob < 100 && sorteo(n.start, n.key, prop.ronda, 1) % 100 >= n.prob as u64 {
                    continue;
                }
                let vel = if n.azar > 0 {
                    let d = (sorteo(n.start, n.key, prop.ronda, 2) % (2 * n.azar as u64 + 1)) as i32 - n.azar as i32;
                    (n.vel as i32 + d).clamp(1, 127) as u8
                } else {
                    n.vel.max(1)
                };
                // Un sintetizador externo no pasa por acá: los fundidos van en la fuerza de las notas.
                let vel = if prop.volumen_en_fuerza {
                    let g = self.nivel((on.max(0) as u64).clamp(self.start, self.end()));
                    if g < 1e-3 {
                        continue;
                    }
                    (vel as f32 * g).round().clamp(1.0, 127.0) as u8
                } else {
                    vel
                };
                let at = (on - pos as i64) as usize;
                ev.push(at, [0xB0, CC_GANANCIA, n.gain.min(127)]);
                ev.push(at, [0xB0, CC_ATAQUE, n.attack.min(127)]);
                ev.push(at, [0x90, n.key, vel]);
            }
            if (pos as i64..end as i64).contains(&off) {
                ev.push((off - pos as i64) as usize, [0x80, n.key, 0]);
            }
        }
        // Los controles de la región (CC, pitch bend, aftertouch) en su lugar.
        if let Some(cs) = &self.controles {
            for c in cs.iter() {
                let t = origin + c.at as i64;
                if t >= self.start as i64 && t < self.end() as i64 && (pos as i64..end as i64).contains(&t) {
                    ev.push((t - pos as i64) as usize, c.evento());
                }
            }
        }
    }
}

/// Volumen que le ponen las regiones MIDI al instrumento de su pista en el frame `t`. Con dos
/// regiones encima vale la más fuerte. Pasada una región, con `cola`, su volumen final se mantiene
/// unos segundos (si terminó en silencio, la cola del instrumento no reaparece).
fn volumen_midi(clips: &[Clip], t: u64, sr: u32, cola: bool) -> f32 {
    let (mut dentro, mut antes, mut despues): (Option<f32>, Option<(u64, f32)>, Option<(u64, f32)>) = (None, None, None);
    for c in clips.iter().filter(|c| c.notes().is_some()) {
        if t >= c.end() {
            if cola && t - c.end() < sr as u64 * 8 && antes.is_none_or(|a| c.end() > a.0) {
                antes = Some((c.end(), c.nivel(c.end())));
            }
        } else if t >= c.start {
            let g = c.nivel(t);
            dentro = Some(dentro.map_or(g, |d| d.max(g)));
        } else if c.start - t <= sr as u64 / 50 && despues.is_none_or(|d| c.start < d.0) {
            // Está por empezar: si arranca más bajo, ya se baja (que no se cuele el primer ataque).
            despues = Some((c.start, c.nivel(c.start)));
        }
    }
    dentro.unwrap_or_else(|| antes.map_or(1.0, |a| a.1).min(despues.map_or(1.0, |d| d.1)))
}

/// Propiedades MIDI en tiempo real de una pista para un bloque: rejilla de cuantizar (frames, 0 =
/// no), fuerza (0..1) y factor de duración.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropMidi {
    pub rejilla: f64,
    pub fuerza: f64,
    pub duracion: f64,
    /// Pasada actual (cambia en cada vuelta del bucle y al arrancar): la usa la probabilidad.
    pub ronda: u64,
    /// Vuelta del bucle desde que arrancó la canción (0 = la primera): la usan las condiciones.
    pub vuelta: u64,
    /// El volumen de las regiones va en la fuerza de las notas (instrumentos externos).
    pub volumen_en_fuerza: bool,
}

impl Default for PropMidi {
    fn default() -> Self {
        Self { rejilla: 0.0, fuerza: 1.0, duracion: 1.0, ronda: 0, vuelta: 0, volumen_en_fuerza: false }
    }
}

impl PropMidi {
    /// Las de los parámetros de una pista, al tempo `bpm` y frecuencia `sr`.
    pub fn de(p: &Params, sr: f64, bpm: f32) -> Self {
        let div = p.cuantizar.load(Relaxed);
        Self {
            rejilla: if div == 0 { 0.0 } else { sr * 60.0 / bpm.max(1.0) as f64 * 4.0 / div as f64 },
            fuerza: (p.cuantizar_fuerza.get() as f64 / 100.0).clamp(0.0, 1.0),
            duracion: (p.duracion.get() as f64 / 100.0).clamp(0.05, 4.0),
            ronda: 0,
            vuelta: 0,
            volumen_en_fuerza: false,
        }
    }

    /// Inicio y final de una nota que empieza en `on` y dura `largo` (frames).
    pub fn aplicar(&self, on: i64, largo: i64) -> (i64, i64) {
        let inicio = if self.rejilla > 0.0 {
            let q = (on as f64 / self.rejilla).round() * self.rejilla;
            (on as f64 + (q - on as f64) * self.fuerza).round().max(0.0) as i64
        } else {
            on
        };
        let largo = ((largo as f64 * self.duracion).round() as i64).max(1);
        (inicio, inicio + largo)
    }
}

/// Lista fija de eventos MIDI de un bloque (sin reservas en el hilo de audio).
pub struct Events {
    pub items: [(usize, MidiEvent); MAX_EVENTS],
    pub len: usize,
}

impl Events {
    fn new() -> Self {
        Self { items: [(0, [0; 3]); MAX_EVENTS], len: 0 }
    }
    fn push(&mut self, at: usize, e: MidiEvent) {
        if self.len < MAX_EVENTS {
            self.items[self.len] = (at, e);
            self.len += 1;
        }
    }
    pub fn as_slice(&self) -> &[(usize, MidiEvent)] {
        &self.items[..self.len]
    }
    fn sort(&mut self) {
        self.items[..self.len].sort_unstable_by_key(|e| (e.0, e.1[0] & 0xF0 == 0x90));
    }
}

/// Parámetros de canal compartidos entre la UI y el hilo de audio.
pub struct Params {
    pub gain: AtomicF32,
    pub pan: AtomicF32,
    pub mute: AtomicBool,
    pub solo: AtomicBool,
    pub arm: AtomicBool,
    /// Monitoreo de entrada (botón I).
    pub monitor: AtomicBool,
    pub in_gain: AtomicF32,
    pub in_meter: AtomicF32,
    pub meter: AtomicF32,
    /// Polaridad invertida (botón Ø).
    pub invert: AtomicBool,
    /// La automatización mueve fader y panorama (falso en modo Off o mientras se escribe).
    pub auto_read: AtomicBool,
    /// Retardo de la pista en frames (negativo: adelanto): mueve lo que suena de sus regiones.
    pub retardo: AtomicI64,
    /// Instrumento: semitonos que se suben o bajan las notas y cambio de velocidad (−100..+100 %).
    pub transponer: AtomicI32,
    pub velocidad: AtomicF32,
    /// Propiedades MIDI en tiempo real (no tocan las notas guardadas): cuantizar a 1/n de redonda
    /// (0 = no; 12 y 24 son tresillos de corchea y semicorchea), con qué fuerza (0..100 %), y
    /// duración de las notas (% de su largo; 100 = como están).
    pub cuantizar: AtomicU32,
    pub cuantizar_fuerza: AtomicF32,
    pub duracion: AtomicF32,
    /// Multiplicador del VCA que controla la pista (1 = sin VCA; 0 = VCA en mute).
    pub vca: AtomicF32,
    /// Ganancias efectivas L/R y de monitoreo del bloque anterior (suavizado sin clics).
    cur: [AtomicF32; 3],
    /// Volumen de las regiones MIDI al final del último bloque (al detener vuelve de a poco a 1).
    volumen_midi: AtomicF32,
    /// Se tocó algo en vivo después de la última región: ya no lo calla el final de esa región.
    toco_en_vivo: AtomicBool,
    /// Notas que siguen sonando en el instrumento (para soltarlas al detener o al saltar).
    notas: NotasVivas,
}

/// Lo que el hilo de audio recuerda de las notas de un instrumento: con qué transposición se
/// prendió cada tecla (su apagado sale a la misma altura aunque se cambie el tono mientras suena),
/// qué teclas quedaron prendidas (canal + 1; 0 = apagada) y si estaba sonando.
pub struct NotasVivas {
    tx: [std::sync::atomic::AtomicI8; 128],
    activas: [std::sync::atomic::AtomicU8; 128],
    /// Cuántas veces se prendió cada tecla (da la vuelta en 256): la interfaz ilumina también los
    /// golpes más cortos que un cuadro.
    golpes: [std::sync::atomic::AtomicU8; 128],
    sonaba: AtomicBool,
    siguiente: AtomicU64,
    /// Teclas del teclado (en vivo) que esta pista tiene apretadas (canal + 1) y si escuchaba en el
    /// bloque anterior: si deja de escuchar con una tecla apretada, se la suelta (si no, la nota
    /// quedaba pegada para siempre).
    en_vivo: [std::sync::atomic::AtomicU8; 128],
    escuchaba: AtomicBool,
}

impl Default for NotasVivas {
    fn default() -> Self {
        Self { tx: std::array::from_fn(|_| 0.into()), activas: std::array::from_fn(|_| 0.into()), golpes: std::array::from_fn(|_| 0.into()), sonaba: false.into(), siguiente: 0.into(), en_vivo: std::array::from_fn(|_| 0.into()), escuchaba: false.into() }
    }
}

impl NotasVivas {
    /// Anota lo que se toca en vivo (si la pista escucha) y, si dejó de escuchar, suelta lo que
    /// quedó apretado.
    fn vivo(&self, ev: &mut Events, escucha: bool, vivos: &[MidiEvent]) {
        let escuchaba = self.escuchaba.swap(escucha, Relaxed);
        if escucha {
            for e in vivos {
                let k = (e[1] & 0x7F) as usize;
                match (e[0] & 0xF0, e[2]) {
                    (0x90, v) if v > 0 => self.en_vivo[k].store((e[0] & 0x0F) + 1, Relaxed),
                    (0x80 | 0x90, _) => self.en_vivo[k].store(0, Relaxed),
                    _ => {}
                }
            }
        } else if escuchaba {
            for (k, a) in self.en_vivo.iter().enumerate() {
                let c = a.swap(0, Relaxed);
                if c > 0 {
                    ev.push(0, [0x80 | (c - 1), k as u8, 0]);
                }
            }
        }
    }
}

/// Eventos MIDI que un plugin no pudo recibir en su bloque (estaba ocupado con su ventana): van al
/// principio del siguiente. Sin pedir memoria (se usa en el hilo de audio). Si se llena, los
/// «soltar nota» tienen lugar igual: una nota que no suena es mejor que una pegada.
pub(crate) struct NotasPendientes {
    pub items: [MidiEvent; 256],
    pub len: usize,
}

impl Default for NotasPendientes {
    fn default() -> Self {
        Self { items: [[0; 3]; 256], len: 0 }
    }
}

impl NotasPendientes {
    pub fn guardar(&mut self, eventos: &[(usize, MidiEvent)]) {
        for &(_, e) in eventos {
            let soltar = matches!(e[0] & 0xF0, 0x80) || (e[0] & 0xF0 == 0x90 && e[2] == 0) || (e[0] & 0xF0 == 0xB0 && e[1] >= 120);
            if self.len < self.items.len() {
                self.items[self.len] = e;
                self.len += 1;
            } else if soltar
                && let Some(i) = self.items.iter().rposition(|x| x[0] & 0xF0 == 0x90 && x[2] > 0)
            {
                self.items[i] = e;
            }
        }
    }
}

impl Params {
    /// La tecla `k` del instrumento de la pista: si está apretada (en vivo o por una región) y
    /// cuántas veces se prendió.
    pub fn tecla(&self, k: u8) -> (bool, u8) {
        let k = (k & 0x7F) as usize;
        (self.notas.activas[k].load(Relaxed) > 0, self.notas.golpes[k].load(Relaxed))
    }
}

impl NotasVivas {
    /// Transpone notas prendidas y apagadas: el apagado usa la transposición con que se prendió.
    fn transponer(&self, ev: &mut [(usize, MidiEvent)], st: i32, vel: f32) {
        for (_, e) in ev.iter_mut() {
            let tipo = e[0] & 0xF0;
            let k = (e[1] & 0x7F) as usize;
            let on = tipo == 0x90 && e[2] > 0;
            if on {
                self.tx[k].store(st.clamp(-127, 127) as i8, Relaxed);
            }
            if tipo == 0x90 || tipo == 0x80 || tipo == 0xA0 {
                let d = if on { st } else { self.tx[k].load(Relaxed) as i32 };
                e[1] = (e[1] as i32 + d).clamp(0, 127) as u8;
            }
            if on && vel.abs() > 0.01 {
                e[2] = (e[2] as f32 * (1.0 + vel / 100.0)).round().clamp(1.0, 127.0) as u8;
            }
        }
    }

    /// Al detener o saltar a otro lugar: apaga al principio del bloque todo lo que quedó prendido
    /// (más «todas las notas fuera»). Después anota lo que se prende y se apaga en este bloque.
    fn seguir(&self, ev: &mut Events, playing: bool, pos: u64, largo: usize) {
        let sonaba = self.sonaba.swap(playing, Relaxed);
        let salto = playing && sonaba && pos != self.siguiente.load(Relaxed);
        self.siguiente.store(pos + largo as u64, Relaxed);
        if (sonaba && !playing) || salto {
            let mut sueltas = Events::new();
            let mut canales = 0u16;
            for (k, a) in self.activas.iter().enumerate() {
                let c = a.swap(0, Relaxed);
                if c > 0 {
                    sueltas.push(0, [0x80 | (c - 1), k as u8, 0]);
                    canales |= 1 << (c - 1);
                }
            }
            for c in 0..16u8 {
                if canales & (1 << c) != 0 {
                    sueltas.push(0, [0xB0 | c, 123, 0]);
                }
            }
            if sueltas.len > 0 {
                for &(t, e) in ev.as_slice() {
                    sueltas.push(t, e);
                }
                *ev = sueltas;
            }
        }
        for &(_, e) in ev.as_slice() {
            let k = (e[1] & 0x7F) as usize;
            match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => {
                    self.activas[k].store((e[0] & 0x0F) + 1, Relaxed);
                    self.golpes[k].fetch_add(1, Relaxed);
                }
                (0x80 | 0x90, _) => self.activas[k].store(0, Relaxed),
                (0xB0, _) if e[1] >= 120 => self.activas.iter().for_each(|a| a.store(0, Relaxed)),
                _ => {}
            }
        }
    }
}

impl Default for Params {
    fn default() -> Self {
        let f = || AtomicBool::new(false);
        Self {
            gain: AtomicF32::new(1.0),
            pan: Default::default(),
            mute: f(),
            solo: f(),
            arm: f(),
            monitor: f(),
            in_gain: AtomicF32::new(1.0),
            invert: f(),
            auto_read: AtomicBool::new(true),
            retardo: AtomicI64::new(0),
            transponer: AtomicI32::new(0),
            velocidad: AtomicF32::new(0.0),
            cuantizar: AtomicU32::new(0),
            cuantizar_fuerza: AtomicF32::new(100.0),
            duracion: AtomicF32::new(100.0),
            vca: AtomicF32::new(1.0),
            in_meter: Default::default(),
            meter: Default::default(),
            cur: Default::default(),
            volumen_midi: AtomicF32::new(1.0),
            toco_en_vivo: f(),
            notas: Default::default(),
        }
    }
}

/// Rampa lineal de `from` a `to` a lo largo de `n` muestras.
fn ramp(from: f32, to: f32, n: usize) -> impl Iterator<Item = f32> {
    (0..n).map(move |i| from + (to - from) * (i + 1) as f32 / n as f32)
}

impl Params {
    /// Aplica volumen y panorama con rampa desde el bloque anterior; devuelve false si quedó en silencio.
    fn apply(&self, buf: &mut [[f32; 2]], gain: f32, audible: bool) -> bool {
        let p = self.pan.get();
        let gain = if self.invert.load(Relaxed) { -gain } else { gain };
        let (tl, tr) = if audible { (gain * (1.0 - p).min(1.0), gain * (1.0 + p).min(1.0)) } else { (0.0, 0.0) };
        let (l0, r0) = (self.cur[0].get(), self.cur[1].get());
        self.cur[0].set(tl);
        self.cur[1].set(tr);
        if l0 == 0.0 && r0 == 0.0 && tl == 0.0 && tr == 0.0 {
            return false;
        }
        let (mut peak, n) = (0f32, buf.len());
        for ((s, gl), gr) in buf.iter_mut().zip(ramp(l0, tl, n)).zip(ramp(r0, tr, n)) {
            *s = [s[0] * gl, s[1] * gr];
            peak = peak.max(s[0].abs()).max(s[1].abs());
        }
        if audible {
            self.meter.max(peak);
        }
        true
    }
}

/// Pista tal como la ve el hilo de audio.
pub struct Node {
    pub params: Arc<Params>,
    pub clips: Vec<Clip>,
    pub fx: Vec<Arc<Fx>>,
    /// Instrumento de las pistas MIDI: sampler (instrumento real) si lo hay, si no el sintetizador.
    pub synth: Option<Arc<Synth>>,
    pub sampler: Option<Arc<Sampler>>,
    /// Instrumento LV2 de terceros (tiene prioridad sobre el sampler y el sintetizador).
    pub plugin: Option<Arc<Fx>>,
    /// Canales de la interfaz (izquierdo, derecho) que alimentan la pista.
    pub input: Option<(usize, usize)>,
    /// Teclado MIDI que toca la pista (su número en `Engine::midi_ext_tx`); `None`: todos.
    pub midi_puerto: Option<u8>,
    /// Automatización en (frame, valor): volumen como posición de fader 0..1, panorama -1..1.
    pub vol_auto: Vec<(u64, f32)>,
    pub pan_auto: Vec<(u64, f32)>,
    /// Línea de ganancia de la pista (frame, dB), antes de los efectos.
    pub gain_auto: Vec<(u64, f32)>,
    /// Envíos post-fader: (posición del destino en el grafo, ganancia). El grafo está ordenado
    /// topológicamente, así que el destino siempre se procesa después del origen.
    pub sends: Vec<(usize, f32)>,
    /// Envíos antes del fader (después de los efectos): suenan aunque el fader esté abajo.
    pub sends_pre: Vec<(usize, f32)>,
    /// Automatización de parámetros de efectos: el efecto, cuál parámetro y los puntos (frame,
    /// valor 0..1 sobre el rango del parámetro).
    pub fx_auto: Vec<(Arc<Fx>, usize, Vec<(u64, f32)>)>,
    /// Efectos MIDI (pistas de instrumento): transforman las notas antes del instrumento.
    pub midi_fx: Vec<Arc<midi_fx::MidiFx>>,
    pub to_master: bool,
    /// Recibe envíos de otros canales (bus): sigue sonando aunque haya pistas en solo.
    pub bus: bool,
    /// Pista de clic: genera el metrónomo como audio (exportable como stem).
    pub click: bool,
    /// Señal recibida de otros canales en el bloque actual (solo la toca el hilo de audio).
    pub recv: Mutex<Vec<[f32; 2]>>,
    /// Señal de la pista tras sus efectos (antes del fader), para el sidechain de otras pistas.
    pub salida: Mutex<Vec<[f32; 2]>>,
    /// Multisalida de una batería: piezas que suenan en otros canales (sus pistas) y no en esta.
    pub salidas: Option<Salidas>,
    /// Canal MIDI que escucha del teclado (1..16; 0 = todos).
    pub canal_entrada: u8,
    /// Pistas MIDI que tocan este instrumento: si alguna escucha (I o R), esta también.
    pub escucha_de: Vec<Arc<Params>>,
    /// Salida MIDI externa: lo que toca la pista va a ese puerto, en el canal `canal_salida` (1..16).
    pub salida_midi: Option<Arc<devices::SalidaMidi>>,
    pub canal_salida: u8,
    /// Corrimiento de la salida MIDI (ns; negativo adelanta) sobre la latencia de la salida de audio.
    pub retardo_salida_ns: i64,
}

impl Node {
    pub fn recv_buffer() -> Mutex<Vec<[f32; 2]>> {
        Mutex::new(vec![[0.0; 2]; BLOCK])
    }
}

/// Multisalida del instrumento de una pista: cada nota puede ir a otro canal del grafo.
pub struct Salidas {
    /// Para cada nota: 0 = la propia pista; k = el canal `destinos[k - 1]`.
    pub ruta: [u8; 128],
    /// Posición en el grafo de cada canal (siempre después de la pista que los alimenta).
    pub destinos: Vec<usize>,
    buffers: Mutex<Vec<Vec<[f32; 2]>>>,
}

impl Salidas {
    pub fn new(ruta: [u8; 128], destinos: Vec<usize>) -> Self {
        let buffers = Mutex::new(vec![vec![[0.0; 2]; BLOCK]; destinos.len()]);
        Self { ruta, destinos, buffers }
    }
}

/// Secuencia que el motor toca con precisión de muestra en las pistas que escuchan (la escucha de
/// un ritmo de Q Drums): eventos en frames desde el inicio, largo y si se repite.
pub struct Secuencia {
    pub eventos: Vec<(u64, MidiEvent)>,
    pub largo: u64,
    pub bucle: bool,
}

/// El audio abierto: un hilo que tiene los streams. Al soltarlo, el hilo los cierra por su cuenta (sin
/// bloquear a quien lo suelta).
pub struct HiloAudio {
    cerrar: Option<std::sync::mpsc::Sender<()>>,
    hilo: Option<std::thread::JoinHandle<()>>,
}

impl HiloAudio {
    /// Cierra el audio y espera (hasta 3 s) a que el hilo lo suelte. Devuelve si había audio abierto.
    fn cerrar_y_esperar(mut self) -> bool {
        drop(self.cerrar.take());
        let Some(h) = self.hilo.take() else { return false };
        let limite = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !h.is_finished() && std::time::Instant::now() < limite {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        true
    }
}

impl Drop for HiloAudio {
    fn drop(&mut self) {
        drop(self.cerrar.take());
    }
}

/// Dispositivos y formato de audio. Los dispositivos son nodos de PipeWire ("" = por defecto, entrada "-" = ninguna).
#[derive(Clone, Default, PartialEq)]
pub struct AudioConfig {
    pub output: String,
    pub input: String,
    pub rate: u32,
    pub buffer: u32,
    /// Linux: "" = automático (PipeWire nativo si se compiló con él y está en marcha, si no ALSA);
    /// "alsa" = siempre por ALSA (a través del plugin de PipeWire cuando lo hay).
    pub sistema: String,
}

/// Se compiló con PipeWire nativo (característica `pipewire`).
pub const PIPEWIRE_NATIVO: bool = cfg!(all(target_os = "linux", feature = "pipewire"));

/// Entradas del bloque para el render: audio de la interfaz y eventos MIDI en vivo.
#[derive(Clone, Copy)]
pub struct Live<'a> {
    pub audio: &'a [f32],
    pub midi: &'a [MidiEvent],
    /// Dispositivo de donde vino cada evento de `midi` (ver `Engine::midi_ext_tx`); 255 = de QUANTUM
    /// (llega a todas las pistas). Vacío: todos de QUANTUM.
    pub origen: &'a [u8],
}

/// Núcleos para el audio: todos los del procesador (el hilo del audio espera mientras trabajan),
/// hasta 8.
fn nucleos_audio() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 8)
}

/// Hilos del procesamiento en paralelo, con prioridad de audio (tiempo real) si el sistema la da.
fn crear_hilos(n: usize, sr: u32) -> Option<rayon::ThreadPool> {
    if n < 2 {
        return None;
    }
    rayon::ThreadPoolBuilder::new()
        .num_threads(n)
        .thread_name(|i| format!("audio-{i}"))
        .start_handler(move |_| {
            // Si no se puede (sin permisos), sigue con la prioridad normal.
            if let Ok(h) = audio_thread_priority::promote_current_thread_to_real_time(512, sr) {
                std::mem::forget(h);
            }
        })
        .build()
        .ok()
}

/// Lo que comparten todas las pistas en un bloque.
struct Contexto<'a> {
    pos: u64,
    end: u64,
    playing: bool,
    offline: bool,
    ich: usize,
    sr: f32,
    bpm_now: f32,
    live: &'a Live<'a>,
    secuencia: &'a Events,
}

/// Hilos de audio como máximo (y lugares de `Engine::tiempo_hilos`).
pub const MAX_HILOS: usize = 16;

/// Los extremos de las colas que se queda el motor.
struct Extremos {
    rec_rx: rtrb::Consumer<f32>,
    midi_rec_rx: rtrb::Consumer<(u64, MidiEvent)>,
    midi_tx: rtrb::Producer<MidiEvent>,
    midi_ext_tx: rtrb::Producer<(MidiEvent, u8)>,
    midi_rec_origen_rx: rtrb::Consumer<u8>,
    scope_rx: rtrb::Consumer<f32>,
}

/// Pistas como máximo para procesar en varios núcleos (más, en un solo hilo).
const MAX_PISTAS_PARALELO: usize = 512;

pub struct Engine {
    pub graph: ArcSwap<Vec<Node>>,
    /// Hilos para procesar las pistas en varios núcleos (con prioridad de audio si el sistema lo
    /// permite) y si se usan.
    pool: Option<rayon::ThreadPool>,
    pub multinucleo: AtomicBool,
    /// Medir cuánto trabaja cada hilo en el paso en paralelo (para `tiempo_hilos`; apagado
    /// normalmente).
    pub medir_hilos: AtomicBool,
    /// Nanosegundos de trabajo acumulados por cada hilo de audio (índice del hilo en el grupo).
    pub tiempo_hilos: [AtomicU64; MAX_HILOS],
    /// Nanosegundos (de reloj) que el hilo del audio pasó esperando el paso en paralelo.
    pub tiempo_paralelo: AtomicU64,
    /// Núcleos que usa el procesamiento en paralelo.
    pub nucleos: usize,
    pub master: Params,
    /// Efectos del master (limitador, EQ…), antes del fader del master.
    pub master_fx: ArcSwap<Vec<Arc<Fx>>>,
    /// Medidor de loudness de la salida del master.
    pub medidor: loudness::Medidor,
    /// Últimos 30 s de entrada de audio y MIDI (grabación retrospectiva).
    pub captura: Mutex<Captura>,
    pub playing: AtomicBool,
    pub pos: AtomicU64,
    pub looping: AtomicBool,
    pub loop_start: AtomicU64,
    pub loop_end: AtomicU64,
    pub metronome: AtomicBool,
    /// Volumen del clic y acento del primer tiempo de cada compás (dB).
    pub clic_nivel: AtomicF32,
    pub clic_acento: AtomicF32,
    /// Metrónomo: sonido (0 clásico, 1 madera, 2 campana, 3 electrónico, 4 suave), subdivisión
    /// (1 tiempos, 2 corcheas, 3 tresillos, 4 semicorcheas), acentuar el primer tiempo y sonar solo
    /// al grabar.
    pub clic_sonido: std::sync::atomic::AtomicUsize,
    pub clic_subdivision: std::sync::atomic::AtomicUsize,
    pub clic_acentuar: AtomicBool,
    pub clic_solo_grabando: AtomicBool,
    /// Metrónomo de batería: el ritmo que suena en vez del clic (`None`: el clic de siempre).
    pub clic_bateria: ArcSwapOption<bateria::Ritmo>,
    /// Sonido propio del metrónomo (con `clic_sonido` = 5): la muestra que suena en cada tiempo.
    pub clic_muestra: ArcSwapOption<Vec<[f32; 2]>>,
    /// Dim Solo: con alguna pista en solo, las demás no se callan sino que bajan `dim_db` dB.
    pub dim_solo: AtomicBool,
    pub dim_db: AtomicF32,
    /// Cuenta previa en curso: frames que faltan y los que dura (el transporte espera parado y suena
    /// solo el clic; al terminar arranca, y graba si `grabar_tras_cuenta`).
    pub cuenta: AtomicU64,
    pub cuenta_total: AtomicU64,
    pub grabar_tras_cuenta: AtomicBool,
    pub bpm: AtomicF32,
    /// Compás: `beats` / `unit` (p. ej. 6/8).
    pub beats: AtomicU32,
    pub unit: AtomicU32,
    pub sample_rate: u32,
    /// Sistema de audio en uso ("PipeWire", "ALSA", "WASAPI"…).
    pub sistema: &'static str,
    /// Frames del último bloque que pidió la salida (el sistema puede forzar bloques más grandes).
    pub bloque: AtomicU32,
    /// Carga del procesamiento (0 a 1): tiempo que tardó el último bloque sobre el tiempo que dura,
    /// suavizado. Por encima de 1 el audio se corta.
    pub carga: AtomicF32,
    pub in_channels: usize,
    pub input_error: Option<String>,
    /// Grabación: el hilo de audio copia la entrada a `rec_rx` (y el MIDI a `midi_rec_rx`) desde `rec_start`.
    pub recording: AtomicBool,
    pub rec_start: AtomicU64,
    /// Punch: con `punch` encendido solo se graba entre `punch_in` y `punch_out` (frames); antes y
    /// después la pista armada suena como siempre.
    pub punch: AtomicBool,
    pub punch_in: AtomicU64,
    pub punch_out: AtomicU64,
    /// Latencia de grabación (frames): lo que tarda un sonido en salir por los parlantes, volver por la
    /// entrada y llegar al motor. Se mide en cada bloque; al empezar a grabar queda fija en
    /// `rec_latencia` (audio: ida y vuelta) y `rec_latencia_midi` (MIDI: solo la salida, lo que se oye
    /// tarde al tocar sobre la pista).
    pub latencia_salida: AtomicU64,
    /// Hora (ns desde el arranque, `devices::ns_de`) a la que suena en la salida el primer frame del
    /// bloque que se está calculando: la base de la hora de las salidas MIDI.
    pub momento_bloque: AtomicU64,
    /// Pasada de la canción: sube al arrancar y en cada vuelta del bucle (probabilidad de notas).
    pub ronda: AtomicU64,
    /// Vueltas del bucle desde que arrancó la canción (para las condiciones de las notas).
    pub vuelta: AtomicU64,
    /// Salidas MIDI que reciben el reloj (24 pulsos por negra), inicio, parada y posición.
    pub relojes: ArcSwap<Vec<Arc<devices::SalidaMidi>>>,
    pub latencia_entrada: Arc<AtomicU64>,
    pub latencia_cola: AtomicU64,
    pub rec_latencia: AtomicU64,
    pub rec_latencia_midi: AtomicU64,
    pub rec_rx: Mutex<rtrb::Consumer<f32>>,
    pub midi_rec_rx: Mutex<rtrb::Consumer<(u64, MidiEvent)>>,
    /// MIDI en vivo (teclados USB y teclado del piano roll) hacia el hilo de audio.
    pub midi_tx: Arc<Mutex<rtrb::Producer<MidiEvent>>>,
    /// MIDI de los teclados externos con el número de su dispositivo (cada pista elige cuál escucha).
    pub midi_ext_tx: Arc<Mutex<rtrb::Producer<(MidiEvent, u8)>>>,
    /// De qué dispositivo vino cada evento de `midi_rec_rx` (en el mismo orden).
    pub midi_rec_origen_rx: Mutex<rtrb::Consumer<u8>>,
    /// Salida del master (mono) para el analizador, activa solo si `scope_on`.
    pub scope_on: AtomicBool,
    pub scope_rx: Mutex<rtrb::Consumer<f32>>,
    /// Mapa de tempo (frame, BPM) que sigue el metrónomo.
    pub tempo: ArcSwap<Vec<(u64, f32)>>,
    /// Masterización: la secuencia de canciones (con sus ganancias y pausas ya aplicadas), su cadena
    /// de efectos, posición, si suena y su medidor de loudness. Mientras suena, reemplaza la salida.
    pub master_audio: ArcSwapOption<Vec<[f32; 2]>>,
    pub master_cadena: ArcSwap<Vec<Arc<Fx>>>,
    pub master_pos: AtomicU64,
    pub master_sonando: AtomicBool,
    pub master_medidor: loudness::Medidor,
    /// Previsualización de la biblioteca: audio, posición, loop y volumen (independiente del transporte).
    pub preview: ArcSwapOption<Vec<[f32; 2]>>,
    pub preview_pos: AtomicU64,
    pub preview_loop: AtomicBool,
    pub preview_gain: AtomicF32,
    /// Render offline previo al fader (proxys y MIDI a audio): instrumento + efectos de la pista.
    prefader: AtomicBool,
    /// Render offline antes de los efectos (congelar los canales de una batería).
    prefx: AtomicBool,
    /// Render offline de stems sin los efectos ni el volumen del master.
    sin_master: AtomicBool,
    /// Render offline de una pista como suena en la mezcla: pasa por sus buses y sus envíos.
    aislar: AtomicBool,
    /// Exportando: el hilo de audio queda en silencio y no procesa (si procesara a la vez que el render
    /// offline, los dos usarían los mismos efectos e instrumentos y el archivo saldría con ruido).
    pub exportando: AtomicBool,
    /// Avance del render offline en curso (0 a 1000) y pedido de cancelarlo.
    pub progreso: AtomicU32,
    pub cancelar: AtomicBool,
    /// Secuencia en escucha y su posición (frames).
    pub secuencia: ArcSwapOption<Secuencia>,
    pub secuencia_pos: AtomicU64,
}

/// Windows y macOS: el dispositivo con ese id de cpal, o el predeterminado del sistema.
#[cfg(not(target_os = "linux"))]
fn device(host: &cpal::Host, input: bool, node: &str) -> Option<cpal::Device> {
    use cpal::traits::HostTrait;
    node.parse().ok().and_then(|id| host.device_by_id(&id)).or_else(|| if input { host.default_input_device() } else { host.default_output_device() })
}

/// Linux: con PipeWire nativo, el nodo pedido directamente (o el predeterminado); si no, el
/// dispositivo "pipewire" de ALSA apuntando a ese nodo (o el dispositivo por defecto sin PipeWire).
#[cfg(target_os = "linux")]
fn device(host: &cpal::Host, input: bool, node: &str) -> Option<cpal::Device> {
    use cpal::traits::{DeviceTrait, HostTrait};
    if host.id() != cpal::HostId::Alsa {
        let elegido = (!node.is_empty()).then(|| host.devices().ok()?.find(|d| d.id().is_ok_and(|id| id.to_string().rsplit(':').next() == Some(node)) && if input { d.supports_input() } else { d.supports_output() })).flatten();
        return elegido.or_else(|| if input { host.default_input_device() } else { host.default_output_device() });
    }
    match "alsa:pipewire".parse().ok().and_then(|id| host.device_by_id(&id)) {
        Some(d) => {
            // SAFETY: se llama desde el hilo de la UI al (re)abrir el motor; el plugin ALSA de
            // PipeWire lee PIPEWIRE_NODE al abrir el PCM para elegir el dispositivo destino.
            unsafe {
                match node {
                    "" => std::env::remove_var("PIPEWIRE_NODE"),
                    n => std::env::set_var("PIPEWIRE_NODE", n),
                }
            }
            Some(d)
        }
        None if input => host.default_input_device(),
        None => host.default_output_device(),
    }
}

/// Sistema de audio: PipeWire nativo cuando se compiló con él, está en marcha y no se pidió ALSA.
fn elegir_host(sistema: &str) -> cpal::Host {
    #[cfg(target_os = "linux")]
    if sistema == "alsa"
        && let Ok(h) = cpal::host_from_id(cpal::HostId::Alsa)
    {
        return h;
    }
    let _ = sistema;
    cpal::default_host()
}

/// Si el dispositivo guardado (por ejemplo una interfaz USB) no está conectado, se usa el del sistema
/// (parlantes internos, Bluetooth…). Pedirle a PipeWire un nodo que no existe deja el audio colgado.
fn conectados(cfg: &AudioConfig) -> AudioConfig {
    let lista = audio_devices();
    if lista.is_empty() {
        return cfg.clone();
    }
    let elegir = |id: &str, input: bool| {
        if id.is_empty() || id == "-" || lista.iter().any(|d| d.id == id && d.input == input) {
            id.to_string()
        } else {
            avisar(format!("{} «{id}» no está conectada: se usa la del sistema", if input { "La entrada" } else { "La salida" }));
            String::new()
        }
    };
    AudioConfig { output: elegir(&cfg.output, false), input: elegir(&cfg.input, true), ..cfg.clone() }
}

/// Grabación retrospectiva: los últimos 30 s de la entrada de audio y del MIDI tocado, aunque no se
/// esté grabando, para recuperar lo que se tocó («Capturar lo último tocado»).
pub struct Captura {
    /// Audio intercalado de la entrada (anillo) y frames escritos en total.
    pub audio: Vec<f32>,
    pub canales: usize,
    pub escritos: u64,
    /// MIDI: (reloj en frames, posición de la canción, ¿sonaba el transporte?, evento).
    pub midi: std::collections::VecDeque<(u64, u64, bool, MidiEvent)>,
    pub reloj: u64,
    pub sr: u32,
}

impl Captura {
    fn new(sr: u32, canales: usize) -> Self {
        Self { audio: vec![0.0; sr as usize * 30 * canales], canales, escritos: 0, midi: Default::default(), reloj: 0, sr }
    }

    fn escribir(&mut self, entrada: &[f32], midi: &[MidiEvent], pos: u64, playing: bool, n: usize) {
        if self.canales > 0 && !self.audio.is_empty() {
            let largo = self.audio.len();
            let w = (self.escritos as usize * self.canales) % largo;
            for (k, &x) in entrada.iter().enumerate() {
                self.audio[(w + k) % largo] = x;
            }
            self.escritos += (entrada.len() / self.canales) as u64;
        }
        for &e in midi {
            if self.midi.len() < 4096 {
                self.midi.push_back((self.reloj, pos, playing, e));
            }
        }
        let limite = self.reloj.saturating_sub(self.sr as u64 * 30);
        while self.midi.front().is_some_and(|m| m.0 < limite) {
            self.midi.pop_front();
        }
        self.reloj += n as u64;
    }

    /// Los últimos `frames` de audio de la entrada (intercalado), del más viejo al más nuevo.
    pub fn ultimos(&self, frames: usize) -> Vec<f32> {
        if self.canales == 0 {
            return vec![];
        }
        let largo = self.audio.len() / self.canales;
        let n = frames.min(largo).min(self.escritos as usize);
        let fin = self.escritos as usize % largo;
        (0..n).flat_map(|k| {
            let f = (fin + largo - n + k) % largo;
            self.audio[f * self.canales..(f + 1) * self.canales].iter().copied()
        }).collect()
    }
}

/// Errores que informa el sistema de audio (dispositivo desconectado, xruns…) para el registro de la app.
static AVISOS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn avisar(texto: String) {
    if let Ok(mut a) = AVISOS.lock() {
        a.push(texto);
    }
}

/// Avisos del sistema de audio pendientes de registrar.
pub fn avisos() -> Vec<String> {
    AVISOS.try_lock().map(|mut a| std::mem::take(&mut *a)).unwrap_or_default()
}

impl Engine {
    /// Abre salida y entrada con la misma frecuencia y prioridad de tiempo real.
    /// Abre el audio en un hilo propio que se queda con los streams hasta que se cierre el
    /// `HiloAudio`. Antes cierra el audio `anterior` (en ese mismo hilo) y espera a que PipeWire
    /// suelte la interfaz. Si la interfaz no responde en `limite`, devuelve un error y la ventana
    /// sigue respondiendo: abrir o cerrar ALSA puede quedarse esperando para siempre.
    pub fn abrir_en_hilo(cfg: &AudioConfig, anterior: Option<HiloAudio>, limite: std::time::Duration) -> anyhow::Result<(Arc<Self>, HiloAudio)> {
        let (tx, rx) = std::sync::mpsc::channel();
        let (cerrar, al_cerrar) = std::sync::mpsc::channel::<()>();
        let cfg = cfg.clone();
        let hilo = std::thread::Builder::new().name("audio".into()).spawn(move || {
            if let Some(a) = anterior {
                let habia = a.cerrar_y_esperar();
                if habia {
                    // PipeWire tarda en liberar la interfaz cuando entrada y salida son la misma placa.
                    std::thread::sleep(std::time::Duration::from_millis(400));
                }
            }
            match Self::start(&cfg) {
                Ok((engine, streams)) => {
                    if tx.send(Ok(engine)).is_ok() {
                        // Hasta que se cierre (o se suelte) el HiloAudio.
                        let _ = al_cerrar.recv();
                    }
                    drop(streams);
                }
                Err(e) => _ = tx.send(Err(format!("{e:#}"))),
            }
        })?;
        match rx.recv_timeout(limite) {
            Ok(Ok(engine)) => Ok((engine, HiloAudio { cerrar: Some(cerrar), hilo: Some(hilo) })),
            Ok(Err(e)) => anyhow::bail!("{e}"),
            Err(_) => anyhow::bail!("la interfaz de audio no respondió en {} s (desconéctala y vuelve a conectarla, o elige otra)", limite.as_secs()),
        }
    }

    pub fn start(cfg: &AudioConfig) -> anyhow::Result<(Arc<Self>, Vec<cpal::Stream>)> {
        Self::abrir(cfg, if cfg.buffer > 0 { cfg.buffer } else { BUFFER_AUTOMATICO })
    }

    /// `buffer` 0: el tamaño que elija el sistema.
    fn abrir(cfg: &AudioConfig, buffer: u32) -> anyhow::Result<(Arc<Self>, Vec<cpal::Stream>)> {
        let cfg = &conectados(cfg);
        let host = elegir_host(&cfg.sistema);
        let sistema = host.id().name();
        let out_dev = device(&host, false, &cfg.output).ok_or_else(|| anyhow::anyhow!("sin dispositivo de salida"))?;
        let mut config = out_dev.default_output_config()?.config();
        if cfg.rate > 0 {
            config.sample_rate = cfg.rate;
        }
        if buffer > 0 {
            config.buffer_size = cpal::BufferSize::Fixed(buffer);
        }
        let mut streams = vec![];
        let nucleos = nucleos_audio();
        let in_dev = if cfg.input == "-" { None } else { device(&host, true, &cfg.input) };
        let in_cfg = in_dev.as_ref().and_then(|d| d.default_input_config().ok()).map(|c| cpal::StreamConfig { channels: c.channels(), ..config });
        let mut in_ch = in_cfg.map_or(0, |c| c.channels as usize);
        let sr = config.sample_rate as usize;
        let (mut in_tx, in_rx) = rtrb::RingBuffer::new((sr * in_ch).max(1));
        let (rec_tx, rec_rx) = rtrb::RingBuffer::new((sr * in_ch * 4).max(1));
        let (midi_rec_tx, midi_rec_rx) = rtrb::RingBuffer::new(4096);
        let (midi_tx, midi_rx) = rtrb::RingBuffer::new(1024);
        let (midi_ext_tx, midi_ext_rx) = rtrb::RingBuffer::new(1024);
        let (midi_rec_origen_tx, midi_rec_origen_rx) = rtrb::RingBuffer::new(4096);
        let (scope_tx, scope_rx) = rtrb::RingBuffer::new(sr);
        let mut input_error = None;
        let lat_entrada = Arc::new(AtomicU64::new(0));
        if let (Some(dev), Some(in_cfg)) = (in_dev, in_cfg) {
            let (lat, frames_seg) = (lat_entrada.clone(), sr as f64);
            let cb = move |d: &[f32], info: &cpal::InputCallbackInfo| {
                // Desde que el conversor capturó el sonido hasta este bloque.
                let t = info.timestamp();
                lat.store((t.callback.duration_since(t.capture).as_secs_f64() * frames_seg) as u64, Relaxed);
                d.iter().for_each(|&s| _ = in_tx.push(s));
            };
            match dev.build_input_stream(in_cfg, cb, |err| avisar(format!("error de entrada: {err}")), None).map_err(anyhow::Error::from).and_then(|s| Ok(s.play().map(|_| s)?)) {
                Ok(s) => streams.push(s),
                Err(e) => (input_error, in_ch) = (Some(e.to_string()), 0),
            }
        }
        let engine = Self::construir(config.sample_rate, sistema, nucleos, in_ch, input_error, lat_entrada, Extremos { rec_rx, midi_rec_rx, midi_tx, midi_ext_tx, midi_rec_origen_rx, scope_rx });
        let out_dev = device(&host, false, &cfg.output).unwrap_or(out_dev);
        let cb = callback(engine.clone(), config.channels as usize, Rings { in_rx, rec_tx, midi_rx, midi_ext_rx, midi_rec_tx, midi_rec_origen_tx, scope_tx });
        match out_dev.build_output_stream(config, cb, |err| avisar(format!("error de audio: {err}")), None) {
            Ok(s) => {
                s.play()?;
                streams.push(s);
                Ok((engine, streams))
            }
            // Si el dispositivo no acepta el tamaño de buffer pedido, se usa el del sistema.
            Err(_) if buffer > 0 => Self::abrir(cfg, 0),
            Err(e) => Err(e.into()),
        }
    }

    /// Arma el motor con sus colas ya creadas (lo comparten `abrir` y `sin_dispositivo`).
    #[allow(clippy::too_many_arguments)]
    fn construir(sample_rate: u32, sistema: &'static str, nucleos: usize, in_ch: usize, input_error: Option<String>, latencia_entrada: Arc<AtomicU64>, x: Extremos) -> Arc<Self> {
        Arc::new(Self {
            graph: Default::default(),
            pool: crear_hilos(nucleos, sample_rate),
            multinucleo: AtomicBool::new(true),
            medir_hilos: AtomicBool::new(false),
            tiempo_hilos: Default::default(),
            tiempo_paralelo: AtomicU64::new(0),
            nucleos,
            master: Default::default(),
            master_fx: Default::default(),
            medidor: loudness::Medidor::new(sample_rate),
            captura: Mutex::new(Captura::new(sample_rate, in_ch)),
            playing: false.into(),
            pos: 0.into(),
            looping: false.into(),
            loop_start: 0.into(),
            loop_end: 0.into(),
            metronome: false.into(),
            clic_nivel: AtomicF32::new(0.0),
            clic_acento: AtomicF32::new(3.0),
            clic_sonido: std::sync::atomic::AtomicUsize::new(0),
            clic_subdivision: std::sync::atomic::AtomicUsize::new(1),
            clic_acentuar: AtomicBool::new(true),
            clic_solo_grabando: AtomicBool::new(false),
            clic_bateria: ArcSwapOption::empty(),
            clic_muestra: ArcSwapOption::empty(),
            dim_solo: AtomicBool::new(false),
            dim_db: AtomicF32::new(-20.0),
            cuenta: AtomicU64::new(0),
            cuenta_total: AtomicU64::new(0),
            grabar_tras_cuenta: AtomicBool::new(false),
            bpm: AtomicF32::new(120.0),
            beats: 4.into(),
            unit: 4.into(),
            sample_rate: sample_rate,
            sistema,
            bloque: AtomicU32::new(0),
            carga: AtomicF32::new(0.0),
            in_channels: in_ch,
            input_error,
            recording: false.into(),
            rec_start: 0.into(),
            punch: false.into(),
            punch_in: 0.into(),
            punch_out: 0.into(),
            latencia_salida: 0.into(),
            momento_bloque: 0.into(),
            ronda: 0.into(),
            vuelta: 0.into(),
            relojes: ArcSwap::from_pointee(vec![]),
            latencia_entrada,
            latencia_cola: 0.into(),
            rec_latencia: 0.into(),
            rec_latencia_midi: 0.into(),
            rec_rx: Mutex::new(x.rec_rx),
            midi_rec_rx: Mutex::new(x.midi_rec_rx),
            midi_tx: Arc::new(Mutex::new(x.midi_tx)),
            midi_ext_tx: Arc::new(Mutex::new(x.midi_ext_tx)),
            midi_rec_origen_rx: Mutex::new(x.midi_rec_origen_rx),
            scope_on: false.into(),
            scope_rx: Mutex::new(x.scope_rx),
            tempo: ArcSwap::from_pointee(vec![(0, 120.0)]),
            master_audio: ArcSwapOption::empty(),
            master_cadena: ArcSwap::from_pointee(Vec::new()),
            master_pos: 0.into(),
            master_sonando: false.into(),
            master_medidor: loudness::Medidor::new(sample_rate),
            preview: ArcSwapOption::empty(),
            preview_pos: 0.into(),
            preview_loop: true.into(),
            preview_gain: AtomicF32::new(0.8),
            prefader: AtomicBool::new(false),
            prefx: AtomicBool::new(false),
            sin_master: AtomicBool::new(false),
            aislar: AtomicBool::new(false),
            exportando: AtomicBool::new(false),
            progreso: AtomicU32::new(0),
            cancelar: AtomicBool::new(false),
            secuencia: ArcSwapOption::empty(),
            secuencia_pos: 0.into(),
        })
    }

    /// Un motor sin tarjeta de sonido (no abre ningún dispositivo): para medir la carga y para
    /// pruebas. `nucleos` hilos para el procesamiento en paralelo (1: todo en un hilo).
    pub fn sin_dispositivo(sample_rate: u32, nucleos: usize) -> Arc<Self> {
        let (_, rec_rx) = rtrb::RingBuffer::new(1);
        let (_, midi_rec_rx) = rtrb::RingBuffer::new(1);
        let (midi_tx, _) = rtrb::RingBuffer::new(1);
        let (midi_ext_tx, _) = rtrb::RingBuffer::new(1);
        let (_, midi_rec_origen_rx) = rtrb::RingBuffer::new(1);
        let (_, scope_rx) = rtrb::RingBuffer::new(1);
        Self::construir(sample_rate, "ninguno", nucleos.clamp(1, MAX_HILOS), 0, None, Arc::new(AtomicU64::new(0)), Extremos { rec_rx, midi_rec_rx, midi_tx, midi_ext_tx, midi_rec_origen_rx, scope_rx })
    }

    /// ¿El frame `pos` está donde se graba? Sin punch, siempre; con punch, solo dentro del rango.
    pub fn en_punch(&self, pos: u64) -> bool {
        !self.punch.load(Relaxed) || (self.punch_in.load(Relaxed)..self.punch_out.load(Relaxed)).contains(&pos)
    }

    pub fn beat_frames(&self) -> f64 {
        self.sample_rate as f64 * 60.0 / self.bpm.get() as f64 * 4.0 / self.unit.load(Relaxed) as f64
    }

    /// Envía un evento MIDI en vivo (p. ej. tocar una tecla del piano roll).
    pub fn send_midi(&self, e: MidiEvent) {
        if let Ok(mut tx) = self.midi_tx.lock() {
            let _ = tx.push(e);
        }
    }

    /// Mezcla en `out` desde el frame `pos`. `only`: renderiza solo esas pistas (exportación de stems).
    pub fn render(&self, out: &mut [[f32; 2]], pos: u64, playing: bool, offline: bool, live: Live, only: Option<&[Arc<Params>]>) {
        let elegida = |p: &Arc<Params>| only.is_some_and(|o| o.iter().any(|x| Arc::ptr_eq(x, p)));
        out.fill([0.0; 2]);
        let mut tmp = [[0f32; 2]; BLOCK];
        let tmp = &mut tmp[..out.len()];
        let ich = live.audio.len() / out.len().max(1);
        let end = pos + out.len() as u64;
        let sr = self.sample_rate as f32;
        let graph = self.graph.load();
        let aislar = offline && only.is_some() && self.aislar.load(Relaxed);
        let any_solo = graph.iter().any(|n| n.params.solo.load(Relaxed));
        let bpm_now = bpm_at(&self.tempo.load(), pos as f64);
        // Posición en negras para los efectos que van a tempo (auto pan, puerta rítmica, auto filtro).
        fx_nuevos::POSICION.store(tempo::beats_at(&self.tempo.load(), sr as f64, 4, pos as f64).to_bits(), Relaxed);
        fx_nuevos::SONANDO.store(playing, Relaxed);
        let secuencia = if offline { Events::new() } else { self.eventos_secuencia(out.len() as u64) };
        let ctx = Contexto { pos, end, playing, offline, ich, sr, bpm_now, live: &live, secuencia: &secuencia };
        // Varios núcleos, por niveles: nivel 0 son las pistas que no reciben nada de otras; cada
        // pista que recibe (un bus por envíos, un canal de batería, la que usa otra como sidechain)
        // va un nivel después de las que le llegan. Las de un mismo nivel se procesan a la vez,
        // cada una en su hilo, hasta el final de sus efectos; después se mezclan en orden y sus
        // envíos llegan a las del nivel siguiente. Así los buses también reparten el trabajo.
        let n = graph.len();
        let mut nivel = [0u16; MAX_PISTAS_PARALELO];
        let mut paralelo = [false; MAX_PISTAS_PARALELO];
        let mut max_nivel = 0u16;
        let especial = offline && (self.prefx.load(Relaxed) || self.prefader.load(Relaxed));
        let pool = self.pool.as_ref().filter(|_| self.multinucleo.load(Relaxed) && !especial && n >= 2 && n <= MAX_PISTAS_PARALELO);
        if pool.is_some() {
            for (i, node) in graph.iter().enumerate() {
                // La pista clave de un sidechain tiene que estar lista antes.
                for fx in &node.fx {
                    let k = fx.clave.load(Relaxed);
                    if k > 0 && k - 1 < n && k - 1 != i {
                        nivel[i] = nivel[i].max(nivel[k - 1] + 1);
                    }
                }
                let l = nivel[i];
                // El grafo está en orden: los destinos van después del origen.
                for &(t, _) in node.sends.iter().chain(&node.sends_pre) {
                    if t < n && t > i {
                        nivel[t] = nivel[t].max(l + 1);
                    }
                }
                if let Some(m) = &node.salidas {
                    for &d in &m.destinos {
                        if d < n && d > i {
                            nivel[d] = nivel[d].max(l + 1);
                        }
                    }
                }
                max_nivel = max_nivel.max(l);
                // Las salidas de un sampler escriben en otros canales y el clic usa el estado del
                // metrónomo: van en el hilo del audio.
                paralelo[i] = node.salidas.is_none() && !node.click;
            }
        }
        // Aislando una pista se procesan solo ella, los buses y las que les hacen de clave o les mandan
        // sus canales: exportar cada pista no cuesta lo que toda la canción.
        let falta: Vec<bool> = if aislar {
            let mut v: Vec<bool> = graph.iter().map(|x| x.bus || elegida(&x.params)).collect();
            loop {
                let antes = v.iter().filter(|&&x| x).count();
                for (i, node) in graph.iter().enumerate() {
                    if v[i] {
                        for k in node.fx.iter().map(|f| f.clave.load(Relaxed)).filter(|&k| k > 0 && k - 1 < n) {
                            v[k - 1] = true;
                        }
                    } else if node.salidas.as_ref().is_some_and(|m| m.destinos.iter().any(|&d| v.get(d) == Some(&true))) {
                        v[i] = true;
                    }
                }
                if v.iter().filter(|&&x| x).count() == antes {
                    break v;
                }
            }
        } else {
            Vec::new()
        };
        let sobra = |i: usize| aislar && !falta[i];
        for i in (0..n).filter(|&i| sobra(i)) {
            if let Some(p) = paralelo.get_mut(i) {
                *p = false;
            }
            if let Ok(mut s) = graph[i].salida.try_lock() {
                s.fill([0.0; 2]);
            }
        }
        let medir = self.medir_hilos.load(Relaxed);
        for lv in 0..=max_nivel {
            let cuantos = (0..n).filter(|&i| nivel[i] == lv && paralelo[i]).count();
            let en_paralelo = cuantos >= 2 && pool.is_some();
            if let Some(pool) = pool.filter(|_| en_paralelo) {
                let largo = out.len();
                let (ctx, graph, paralelo, nivel) = (&ctx, &graph[..], &paralelo, &nivel);
                let reloj = medir.then(std::time::Instant::now);
                pool.install(|| {
                    use rayon::prelude::*;
                    graph.par_iter().enumerate().filter(|(i, _)| paralelo[*i] && nivel[*i] == lv).for_each(|(_, node)| {
                        let inicio = medir.then(std::time::Instant::now);
                        let mut t = [[0f32; 2]; BLOCK];
                        self.pista_pre(node, graph, &mut t[..largo], ctx, false);
                        if let (Some(i), Some(h)) = (inicio, rayon::current_thread_index()) {
                            self.tiempo_hilos[h.min(MAX_HILOS - 1)].fetch_add(i.elapsed().as_nanos() as u64, Relaxed);
                        }
                    });
                });
                if let Some(r) = reloj {
                    self.tiempo_paralelo.fetch_add(r.elapsed().as_nanos() as u64, Relaxed);
                }
            }
            for (i, node) in graph.iter().enumerate() {
                if sobra(i) || nivel[i] != lv {
                    continue;
                }
                let p = &node.params;
                if en_paralelo && paralelo[i] {
                    match node.salida.try_lock() {
                        Ok(s) => tmp.copy_from_slice(&s[..tmp.len()]),
                        Err(_) => tmp.fill([0.0; 2]),
                    }
                } else {
                    tmp.fill([0.0; 2]);
                    if !self.pista_pre(node, &graph, tmp, &ctx, elegida(&node.params)) {
                        out.iter_mut().zip(tmp.iter()).for_each(|(o, s)| *o = [o[0] + s[0], o[1] + s[1]]);
                        continue;
                    }
                }
                // Render previo al fader de una pista: sin fader, panorama, automatización ni envíos.
                if offline && self.prefader.load(Relaxed) && elegida(&node.params) {
                    out.iter_mut().zip(tmp.iter()).for_each(|(o, s)| *o = [o[0] + s[0], o[1] + s[1]]);
                    continue;
                }
                // La automatización (modo lectura) mueve el fader y el panorama.
                let read = playing && p.auto_read.load(Relaxed);
                if let Some(v) = automation_at(&node.vol_auto, end).filter(|_| read) {
                    p.gain.set(fader_gain(v));
                }
                if let Some(v) = automation_at(&node.pan_auto, pos).filter(|_| read) {
                    p.pan.set(v);
                }
                // Exportando stems, solo las pistas elegidas van a la salida (los envíos se siguen calculando).
                // (Aislando una pista, llega como en la mezcla: ella o los buses por donde pasa.)
                let suena_sola = elegida(&node.params) || (node.bus && !p.mute.load(Relaxed));
                let to_out = if aislar { node.to_master } else if only.is_some() { elegida(&node.params) } else { node.to_master };
                let mut audible = if aislar { suena_sola } else { !p.mute.load(Relaxed) && (!any_solo || p.solo.load(Relaxed) || node.bus || only.is_some()) };
                // Dim Solo: las que no están en solo se oyen bajitas (las silenciadas siguen calladas).
                let mut ganancia = p.gain.get() * p.vca.get();
                if !audible && !p.mute.load(Relaxed) && any_solo && self.dim_solo.load(Relaxed) && only.is_none() {
                    audible = true;
                    ganancia *= fx::db(self.dim_db.get().clamp(-60.0, 0.0));
                }
                // Envíos antes del fader: lo que sale de los efectos, sin fader ni panorama (la pista
                // en mute no manda nada).
                if if aislar { suena_sola } else { !p.mute.load(Relaxed) } {
                    for &(target, g) in &node.sends_pre {
                        if let Some(mut recv) = graph.get(target).and_then(|t| t.recv.try_lock().ok()) {
                            recv.iter_mut().zip(tmp.iter()).for_each(|(r, s)| *r = [r[0] + s[0] * g, r[1] + s[1] * g]);
                        }
                    }
                }
                if p.apply(tmp, ganancia, audible) {
                    if to_out {
                        out.iter_mut().zip(tmp.iter()).for_each(|(o, s)| *o = [o[0] + s[0], o[1] + s[1]]);
                    }
                    for &(target, g) in &node.sends {
                        if let Some(mut recv) = graph.get(target).and_then(|t| t.recv.try_lock().ok()) {
                            recv.iter_mut().zip(tmp.iter()).for_each(|(r, s)| *r = [r[0] + s[0] * g, r[1] + s[1] * g]);
                        }
                    }
                }
            }
        }
        if !(offline && (self.prefader.load(Relaxed) || self.sin_master.load(Relaxed))) {
            for fx in self.master_fx.load().iter() {
                fx.process(out, sr, bpm_now, offline);
            }
            self.master.apply(out, self.master.gain.get(), true);
            if !offline && only.is_none() {
                self.medidor.medir(out);
            }
        }
        if playing && !offline && self.metronome.load(Relaxed) && (!self.clic_solo_grabando.load(Relaxed) || self.recording.load(Relaxed)) {
            self.click(out, pos);
        }
        if !offline && self.master_sonando.load(Relaxed) {
            self.sonar_masterizacion(out, sr, bpm_now);
        }
        if !offline && let Some(p) = self.preview.load().as_ref().filter(|p| !p.is_empty()) {
            let (mut k, g, looped) = (self.preview_pos.load(Relaxed) as usize, self.preview_gain.get(), self.preview_loop.load(Relaxed));
            for o in out.iter_mut() {
                if k >= p.len() {
                    if !looped {
                        break;
                    }
                    k = 0;
                }
                *o = [o[0] + p[k][0] * g, o[1] + p[k][1] * g];
                k += 1;
            }
            self.preview_pos.store(k as u64, Relaxed);
        }
    }

    /// Masterización: el trozo de la secuencia que toca, por la cadena de master y al medidor.
    fn sonar_masterizacion(&self, out: &mut [[f32; 2]], sr: f32, bpm: f32) {
        let Some(audio) = self.master_audio.load_full() else {
            self.master_sonando.store(false, Relaxed);
            return;
        };
        let mut k = self.master_pos.load(Relaxed) as usize;
        for o in out.iter_mut() {
            *o = audio.get(k).copied().unwrap_or([0.0; 2]);
            k += 1;
        }
        if k >= audio.len() {
            self.master_sonando.store(false, Relaxed);
            k = audio.len();
        }
        self.master_pos.store(k as u64, Relaxed);
        for fx in self.master_cadena.load().iter() {
            fx.process(out, sr, bpm, false);
        }
        self.master_medidor.medir(out);
    }

    /// Masterización offline: `audio` por la cadena de master, en bloques (para exportar). Llamar con
    /// la reproducción del master parada.
    pub fn masterizar(&self, audio: &[[f32; 2]]) -> Vec<[f32; 2]> {
        let sr = self.sample_rate as f32;
        let cadena = self.master_cadena.load_full();
        let mut out = audio.to_vec();
        for (k, b) in out.chunks_mut(BLOCK).enumerate() {
            if self.cancelar.load(Relaxed) {
                break;
            }
            for fx in cadena.iter() {
                fx.process(b, sr, 120.0, true);
            }
            self.progreso.store((k * BLOCK * 1000 / audio.len().max(1)) as u32, Relaxed);
        }
        out
    }

    /// Clic del metrónomo siguiendo el mapa de tempo; acento en el primer tiempo del compás.
    fn click(&self, out: &mut [[f32; 2]], pos: u64) {
        let ritmo = self.clic_bateria.load_full();
        for (i, o) in out.iter_mut().enumerate() {
            let v = self.clic_en(pos + i as u64, ritmo.as_deref());
            *o = [o[0] + v, o[1] + v];
        }
    }

    /// El metrónomo (clic o batería) en el frame `f` de la canción.
    fn clic_en(&self, f: u64, ritmo: Option<&bateria::Ritmo>) -> f32 {
        let (sr, unit) = (self.sample_rate as f64, self.unit.load(Relaxed));
        let map = self.tempo.load();
        let f = f as f64;
        let b = beats_at(&map, sr, unit, f);
        let dur = beat_len(sr, bpm_at(&map, f), unit) / sr;
        match ritmo {
            Some(r) => (bateria::muestra(r, b, self.beats.load(Relaxed).max(1) as u64, dur) * fx::db(self.clic_nivel.get()) as f64) as f32,
            None => self.muestra_clic(b, dur),
        }
    }

    /// El metrónomo (clic o batería) de `desde` a `hasta` (frames), como audio: para «renderizar a
    /// audio» el ritmo de batería en una pista.
    pub fn renderizar_metronomo(&self, desde: u64, hasta: u64) -> Vec<[f32; 2]> {
        let ritmo = self.clic_bateria.load_full();
        (desde..hasta)
            .map(|f| {
                let v = self.clic_en(f, ritmo.as_deref());
                [v, v]
            })
            .collect()
    }

    /// Una muestra del metrónomo en el tiempo `b` (en tiempos desde el compás 1, con decimales);
    /// `dur_tiempo` en segundos. Acento en el primer tiempo del compás y subdivisiones más suaves.
    fn muestra_clic(&self, b: f64, dur_tiempo: f64) -> f32 {
        let beats = self.beats.load(Relaxed).max(1) as u64;
        let sub = self.clic_subdivision.load(Relaxed).clamp(1, 4) as f64;
        let x = b.fract() * sub;
        let (k, t) = (x.floor() as u32, x.fract() * dur_tiempo / sub);
        // Sonido propio: la muestra (hasta donde dure, o hasta el próximo golpe).
        if self.clic_sonido.load(Relaxed) == 5
            && let Some(m) = self.clic_muestra.load().as_ref()
        {
            let i = (t * self.sample_rate as f64) as usize;
            let Some(f) = m.get(i) else { return 0.0 };
            let primero = k == 0 && (b as u64).is_multiple_of(beats) && self.clic_acentuar.load(Relaxed);
            let nivel = fx::db(self.clic_nivel.get()) * if primero { fx::db(self.clic_acento.get()) } else if k > 0 { 0.45 } else { 0.8 };
            return (f[0] + f[1]) * 0.5 * nivel;
        }
        if t >= 0.08 {
            return 0.0;
        }
        let primero = k == 0 && (b as u64).is_multiple_of(beats) && self.clic_acentuar.load(Relaxed);
        let nivel = fx::db(self.clic_nivel.get()) * if primero { fx::db(self.clic_acento.get()) } else if k > 0 { 0.45 } else { 1.0 };
        let alto = if primero { 1.0 } else if k > 0 { 0.8 } else { 0.75 };
        let s = match self.clic_sonido.load(Relaxed) {
            // Madera: ruido filtrado muy corto (pseudoaleatorio estable) con una resonancia.
            1 => {
                let n = ((t * 48_000.0) as u32).wrapping_mul(2_654_435_761).rotate_left(13) as f64 / u32::MAX as f64 * 2.0 - 1.0;
                (n * 0.35 + (TAU * 900.0 * alto * t).sin()) * (-t * 160.0).exp() * 0.6
            }
            // Campana: dos parciales inarmónicos con caída más larga.
            2 => ((TAU * 1250.0 * alto * t).sin() + 0.5 * (TAU * 3170.0 * alto * t).sin()) * (-t * 38.0).exp() * 0.35,
            // Electrónico: onda cuadrada corta.
            3 => (TAU * 1000.0 * alto * t).sin().signum() * (-t * 120.0).exp() * 0.25,
            // Suave: seno grave y redondo.
            4 => (TAU * 660.0 * alto * t).sin() * (-t * 55.0).exp() * 0.5,
            // Clásico.
            _ => (TAU * 1760.0 * alto * t).sin() * (-t * 90.0).exp() * 0.5,
        };
        s as f32 * nivel
    }

    /// Un compás de clics para escuchar cómo suena el metrónomo (a `bpm`, desde el primer tiempo).
    pub fn compas_de_prueba(&self, bpm: f32) -> Vec<[f32; 2]> {
        let sr = self.sample_rate as f64;
        let beats = self.beats.load(Relaxed).max(1) as f64;
        let dur = 60.0 / bpm.max(20.0) as f64 * 4.0 / self.unit.load(Relaxed).max(1) as f64;
        let ritmo = self.clic_bateria.load_full();
        // La batería se escucha dos compases (para oír el ritmo entero y cómo vuelve).
        let compases = if ritmo.is_some() { 2.0 } else { 1.0 };
        (0..(compases * beats * dur * sr) as usize)
            .map(|i| {
                let b = i as f64 / sr / dur;
                let v = match ritmo.as_deref() {
                    Some(r) => (bateria::muestra(r, b, beats as u64, dur) * fx::db(self.clic_nivel.get()) as f64) as f32,
                    None => self.muestra_clic(b, dur),
                };
                [v, v]
            })
            .collect()
    }

    /// Empieza la cuenta previa de `compases` compases (al tempo de la posición actual); si
    /// `grabar`, al terminarla graba.
    pub fn empezar_cuenta(&self, compases: u32, grabar: bool) {
        let sr = self.sample_rate as f64;
        let bpm = bpm_at(&self.tempo.load(), self.pos.load(Relaxed) as f64);
        let unit = self.unit.load(Relaxed);
        let frames = (compases as f64 * self.beats.load(Relaxed).max(1) as f64 * beat_len(sr, bpm, unit)) as u64;
        self.playing.store(false, Relaxed);
        self.grabar_tras_cuenta.store(grabar, Relaxed);
        self.cuenta_total.store(frames, Relaxed);
        self.cuenta.store(frames, Relaxed);
    }

    /// Eventos de la secuencia en escucha que caen en este bloque (y avanza su posición).
    /// Una pista hasta el final de sus efectos (sin el fader): envíos recibidos, regiones,
    /// instrumento o entrada, línea de ganancia y la cadena de efectos; deja el resultado en `tmp` y
    /// en `node.salida`. Devuelve `false` si se exporta su render previo a los efectos (sin efectos).
    fn pista_pre(&self, node: &Node, graph: &[Node], tmp: &mut [[f32; 2]], cx: &Contexto, prefx_elegida: bool) -> bool {
        let p = &node.params;
            // Envíos recibidos de otros canales en este bloque.
            if let Ok(mut recv) = node.recv.try_lock() {
                for (t, r) in tmp.iter_mut().zip(recv.iter_mut()) {
                    *t = [t[0] + r[0], t[1] + r[1]];
                    *r = [0.0; 2];
                }
            }
            if node.click && cx.playing {
                self.click(tmp, cx.pos);
            }
            // Grabando encima de una pista de audio armada, lo que ya tenía no suena (como en todo DAW):
            // se oye solo la entrada nueva (con monitoreo) y el resto de las pistas.
            let grabando_encima = !cx.offline && node.input.is_some() && p.arm.load(Relaxed) && self.recording.load(Relaxed) && self.en_punch(cx.pos);
            // Retardo de la pista: sus regiones suenan como si el cursor estuviera `retardo` antes.
            let pos_clips = cx.pos as i64 - p.retardo.load(Relaxed);
            if cx.playing && !grabando_encima && pos_clips >= 0 {
                node.clips.iter().for_each(|c| c.read(pos_clips as u64, tmp));
            }
            let listening = p.monitor.load(Relaxed) || p.arm.load(Relaxed) || node.escucha_de.iter().any(|q| q.monitor.load(Relaxed) || q.arm.load(Relaxed));
            if node.synth.is_some() || node.sampler.is_some() || node.plugin.is_some() || node.salida_midi.is_some() {
                let mut ev = Events::new();
                if cx.playing && pos_clips >= 0 {
                    let fin = (cx.end as i64 - p.retardo.load(Relaxed)).max(0) as u64;
                    let prop = PropMidi { ronda: self.ronda.load(Relaxed), vuelta: self.vuelta.load(Relaxed), volumen_en_fuerza: node.plugin.is_none() && node.sampler.is_none() && node.synth.is_none(), ..PropMidi::de(p, self.sample_rate as f64, tempo::bpm_at(&self.tempo.load(), pos_clips as f64)) };
                    node.clips.iter().for_each(|c| c.events(pos_clips as u64, fin, &mut ev, prop));
                }
                let desde = ev.len;
                if listening {
                    // Solo lo del teclado que eligió la pista (lo de QUANTUM llega siempre).
                    for (k, &e) in cx.live.midi.iter().enumerate() {
                        let o = cx.live.origen.get(k).copied().unwrap_or(255);
                        let canal_ok = node.canal_entrada == 0 || o == 255 || e[0] & 0x0F == node.canal_entrada.wrapping_sub(1) & 0x0F;
                        if (o == 255 || node.midi_puerto.is_none_or(|p| p == o)) && canal_ok {
                            ev.push(0, e);
                        }
                    }
                }
                if !cx.offline {
                    let mut vivos = [[0u8; 3]; MAX_EVENTS];
                    let n = (ev.len - desde).min(MAX_EVENTS);
                    for (d, &(_, e)) in vivos.iter_mut().zip(&ev.items[desde..desde + n]) {
                        *d = e;
                    }
                    p.notas.vivo(&mut ev, listening, &vivos[..n]);
                }
                if listening {
                    cx.secuencia.as_slice().iter().for_each(|&(at, e)| ev.push(at, e));
                }
                let toca = ev.items[desde..ev.len].iter().any(|(_, e)| e[0] & 0xF0 == 0x90 && e[2] > 0);
                // Transponer y velocidad de la pista (a las notas de las regiones y a lo que se toca).
                let (st, vel) = (p.transponer.load(Relaxed), p.velocidad.get());
                if !cx.offline {
                    let n = ev.len;
                    p.notas.transponer(&mut ev.items[..n], st, vel);
                } else if st != 0 || vel.abs() > 0.01 {
                    for (_, e) in ev.items[..ev.len].iter_mut() {
                        let tipo = e[0] & 0xF0;
                        if tipo == 0x90 || tipo == 0x80 || tipo == 0xA0 {
                            e[1] = (e[1] as i32 + st).clamp(0, 127) as u8;
                        }
                        if tipo == 0x90 && e[2] > 0 {
                            e[2] = (e[2] as f32 * (1.0 + vel / 100.0)).round().clamp(1.0, 127.0) as u8;
                        }
                    }
                }
                ev.sort();
                // Cadena MIDI: cada efecto toma lo del anterior (con búferes del hilo, sin pedir
                // memoria en cada bloque).
                if node.midi_fx.iter().any(|f| !f.bypass.load(Relaxed)) {
                    thread_local! {
                        static CADENA: std::cell::RefCell<(Vec<(usize, MidiEvent)>, Vec<(usize, MidiEvent)>)> = std::cell::RefCell::new((Vec::with_capacity(MAX_EVENTS), Vec::with_capacity(MAX_EVENTS)));
                    }
                    let bloque = midi_fx::Bloque {
                        negras: f64::from_bits(fx_nuevos::POSICION.load(Relaxed)),
                        sr: cx.sr as f64,
                        muestras_negra: cx.sr as f64 * 60.0 / cx.bpm_now.max(1.0) as f64,
                        largo: tmp.len(),
                        sonando: cx.playing,
                    };
                    CADENA.with(|c| {
                        let mut c = c.borrow_mut();
                        let (a, b) = &mut *c;
                        a.clear();
                        a.extend_from_slice(ev.as_slice());
                        for fx in &node.midi_fx {
                            fx.procesar(a, b, bloque);
                            std::mem::swap(a, b);
                        }
                        ev.len = 0;
                        for &(t, e) in a.iter() {
                            ev.push(t.min(tmp.len().saturating_sub(1)), e);
                        }
                    });
                }
                // Modulador hacia un efecto de la pista: el parámetro elegido toma el valor de la onda.
                for m in node.midi_fx.iter().filter(|f| f.tipo == midi_fx::TipoMidiFx::Modulador) {
                    let v = m.modulacion.get();
                    let efecto = m.valor(5).round() as usize;
                    if v >= 0.0
                        && efecto > 0
                        && let Some(fx) = node.fx.get(efecto - 1)
                    {
                        let k = m.valor(6).round().max(0.0) as usize;
                        if let (Some(&(_, min, max, _)), Some(par)) = (fx.defs().get(k), fx.params.get(k)) {
                            par.set(min + v * (max - min));
                        }
                    }
                }
                if !cx.offline {
                    p.notas.seguir(&mut ev, cx.playing, cx.pos, tmp.len());
                }
                // Salida MIDI externa: lo mismo que toca el instrumento, en su canal (sin los
                // controles internos de ganancia y ataque de cada nota).
                if let Some(s) = node.salida_midi.as_ref().filter(|_| !cx.offline) {
                    let canal = node.canal_salida.clamp(1, 16) - 1;
                    let eventos = ev.as_slice().iter().filter(|(_, e)| !(e[0] & 0xF0 == 0xB0 && (e[1] == CC_GANANCIA || e[1] == CC_ATAQUE))).map(|&(at, e)| (at, if e[0] < 0xF0 { [(e[0] & 0xF0) | canal, e[1], e[2]] } else { e }));
                    s.mandar(eventos, cx.playing, self.momento_bloque.load(Relaxed), cx.sr as f64, node.retardo_salida_ns);
                }
                // Volumen de las regiones MIDI (fundidos, ganancia y línea): va sobre lo que suena del
                // instrumento, así también se funden las notas largas. Un valor cada `PASO` frames.
                const PASO: usize = 64;
                let mut volumen = [1f32; BLOCK / PASO + 1];
                let largo = tmp.len();
                let tramos = largo.div_ceil(PASO);
                let con_volumen = if cx.playing && pos_clips >= 0 {
                    let hay = node.clips.iter().any(Clip::midi_con_volumen);
                    if hay {
                        let t = pos_clips as u64;
                        if toca {
                            p.toco_en_vivo.store(true, Relaxed);
                        } else if node.clips.iter().any(|c| c.notes().is_some() && t >= c.start && t < c.end()) {
                            p.toco_en_vivo.store(false, Relaxed);
                        }
                        let cola = !p.toco_en_vivo.load(Relaxed);
                        for (k, v) in volumen[..=tramos].iter_mut().enumerate() {
                            *v = volumen_midi(&node.clips, t + (k * PASO).min(largo) as u64, cx.sr as u32, cola);
                        }
                    }
                    if !cx.offline {
                        p.volumen_midi.set(if hay { volumen[tramos] } else { 1.0 });
                    }
                    hay
                } else if !cx.offline && p.volumen_midi.get() < 0.999 {
                    // Detenido: vuelve de a poco (la cola de lo que sonaba no pega un salto).
                    let (a, r) = (p.volumen_midi.get(), (largo as f32 / (cx.sr as f32 * 0.4)).min(1.0));
                    let b = a + (1.0 - a) * r;
                    for (k, v) in volumen[..=tramos].iter_mut().enumerate() {
                        *v = a + (b - a) * k as f32 / tramos.max(1) as f32;
                    }
                    p.volumen_midi.set(b);
                    true
                } else {
                    false
                };
                let aplicar = |x: &mut [[f32; 2]]| {
                    for (k, tramo) in x.chunks_mut(PASO).enumerate() {
                        let (a, b, n) = (volumen[k], volumen[k + 1], tramo.len() as f32);
                        for (i, s) in tramo.iter_mut().enumerate() {
                            let g = a + (b - a) * i as f32 / n;
                            *s = [s[0] * g, s[1] * g];
                        }
                    }
                };
                // Lo que ya había (envíos recibidos y regiones de audio) no lleva ese volumen.
                let mut previo = [[0f32; 2]; BLOCK];
                if con_volumen {
                    previo[..largo].copy_from_slice(tmp);
                    tmp.fill([0.0; 2]);
                }
                if let Some(plugin) = &node.plugin {
                    plugin.tocar(tmp, ev.as_slice(), cx.offline);
                } else {
                    match (&node.sampler, &node.synth) {
                        (Some(s), _) => match node.salidas.as_ref().and_then(|m| Some((m, m.buffers.try_lock().ok()?))) {
                            Some((m, mut b)) => {
                                b.iter_mut().for_each(|x| x.fill([0.0; 2]));
                                s.render_salidas(tmp, &mut b, &m.ruta, ev.as_slice(), cx.sr, cx.offline, cx.pos, cx.playing);
                                if con_volumen {
                                    b.iter_mut().for_each(|x| aplicar(&mut x[..largo]));
                                }
                                // Cada pieza va a su canal (salvo que la pista esté silenciada).
                                if !p.mute.load(Relaxed) {
                                    for (x, &d) in b.iter().zip(&m.destinos) {
                                        if let Some(mut recv) = graph.get(d).and_then(|t| t.recv.try_lock().ok()) {
                                            recv.iter_mut().zip(&x[..tmp.len()]).for_each(|(r, s)| *r = [r[0] + s[0], r[1] + s[1]]);
                                        }
                                    }
                                }
                            }
                            None => s.render(tmp, ev.as_slice(), cx.sr, cx.offline, cx.pos, cx.playing),
                        },
                        (None, Some(s)) => s.render(tmp, ev.as_slice(), cx.sr, cx.offline, cx.pos, cx.playing),
                        _ => {}
                    }
                }
                if con_volumen {
                    aplicar(tmp);
                    tmp.iter_mut().zip(&previo).for_each(|(t, a)| *t = [t[0] + a[0], t[1] + a[1]]);
                }
            } else if let Some((l, r)) = node.input.filter(|&(l, r)| listening && l.max(r) < cx.ich) {
                // Entrada de la interfaz: medidor si la pista está armada o monitoreando; sonido solo con I.
                let (g, mon0) = (p.in_gain.get(), p.cur[2].get());
                let mon1 = if p.monitor.load(Relaxed) { 1.0 } else { 0.0 };
                p.cur[2].set(mon1);
                let mut peak = 0f32;
                let largo = tmp.len();
                for ((i, s), m) in tmp.iter_mut().enumerate().zip(ramp(mon0, mon1, largo)) {
                    let (a, b) = (cx.live.audio[i * cx.ich + l] * g, cx.live.audio[i * cx.ich + r] * g);
                    peak = peak.max(a.abs()).max(b.abs());
                    *s = [s[0] + a * m, s[1] + b * m];
                }
                p.in_meter.max(peak);
            }
            // Línea de ganancia de la pista: antes de los efectos, punto a punto (sin escalones).
            if cx.playing && !node.gain_auto.is_empty() && pos_clips >= 0 {
                for (k, s) in tmp.iter_mut().enumerate() {
                    let g = automation_at(&node.gain_auto, pos_clips as u64 + k as u64).map_or(1.0, |db| 10f32.powf(db / 20.0));
                    *s = [s[0] * g, s[1] * g];
                }
            }
            // Render previo a los efectos de una pista (congelar los canales de una batería).
            if cx.offline && self.prefx.load(Relaxed) && prefx_elegida {
                return false;
            }
            // Automatización de los efectos (modo lectura): cada parámetro toma su valor en la mitad
            // del bloque.
            if cx.playing && p.auto_read.load(Relaxed) {
                let medio = cx.pos + (cx.end - cx.pos) / 2;
                for (fx, k, puntos) in &node.fx_auto {
                    if let (Some(v), Some(&(_, min, max, _))) = (automation_at(puntos, medio), fx.defs().get(*k))
                        && let Some(par) = fx.params.get(*k)
                    {
                        par.set(min + v.clamp(0.0, 1.0) * (max - min));
                    }
                }
            }
            for fx in &node.fx {
                // Sidechain: la señal de otra pista (ya procesada en este bloque) como clave.
                let slot = fx.clave.load(Relaxed);
                let mut clave = [[0f32; 2]; BLOCK];
                let con_clave = slot > 0
                    && graph.get(slot - 1).and_then(|n| n.salida.try_lock().ok()).is_some_and(|s| {
                        clave[..tmp.len()].copy_from_slice(&s[..tmp.len()]);
                        true
                    });
                fx.process_clave(tmp, cx.sr, cx.bpm_now, cx.offline, con_clave.then_some(&clave[..tmp.len()]));
            }
            if let Ok(mut s) = node.salida.try_lock() {
                s[..tmp.len()].copy_from_slice(tmp);
            }
        true
    }

    fn eventos_secuencia(&self, n: u64) -> Events {
        let mut ev = Events::new();
        let guarda = self.secuencia.load();
        let Some(s) = guarda.as_ref() else { return ev };
        let sp = self.secuencia_pos.load(Relaxed);
        let mut tomar = |desde: u64, hasta: u64, offset: u64| {
            let a = s.eventos.partition_point(|e| e.0 < desde);
            for e in s.eventos[a..].iter().take_while(|e| e.0 < hasta) {
                ev.push((e.0 - desde + offset) as usize, e.1);
            }
        };
        let largo = s.largo.max(1);
        let siguiente = if s.bucle {
            let p = sp % largo;
            if p + n <= largo {
                tomar(p, p + n, 0);
            } else {
                tomar(p, largo, 0);
                tomar(0, (p + n - largo).min(largo), largo - p);
            }
            (p + n) % largo
        } else {
            tomar(sp, sp + n, 0);
            sp + n
        };
        // Si la interfaz cambió la secuencia o su posición mientras tanto, su valor gana.
        let _ = self.secuencia_pos.compare_exchange(sp, siguiente, Relaxed, Relaxed);
        ev.sort();
        ev
    }

    /// Render offline de una pista antes de sus efectos (solo su instrumento o lo que recibe).
    pub fn bounce_prefx(&self, from: u64, to: u64, track: &Arc<Params>) -> Vec<f32> {
        self.prefx.store(true, Relaxed);
        let out = self.bounce(from, to, Some(std::slice::from_ref(track)));
        self.prefx.store(false, Relaxed);
        out
    }

    /// Render offline de una pista antes del fader (instrumento + efectos), estéreo intercalado.
    pub fn bounce_prefader(&self, from: u64, to: u64, track: &Arc<Params>) -> Vec<f32> {
        self.prefader.store(true, Relaxed);
        let out = self.bounce(from, to, Some(std::slice::from_ref(track)));
        self.prefader.store(false, Relaxed);
        out
    }

    /// Stem offline de `[from, to)`: la suma de esas pistas, con o sin el procesamiento del master.
    pub fn bounce_stem(&self, from: u64, to: u64, tracks: &[Arc<Params>], master: bool) -> Vec<f32> {
        self.sin_master.store(!master, Relaxed);
        let out = self.bounce(from, to, Some(tracks));
        self.sin_master.store(false, Relaxed);
        out
    }

    /// Para exportar: `[from, to)` de toda la canción o, con `pista`, de esa pista como suena en la
    /// mezcla (con su parte de los buses y envíos; sumadas dan la mezcla). `master`: con los efectos
    /// y el volumen del Master. Antes deja apagarse lo que venía sonando, para que no se cuele al
    /// principio.
    pub fn exportar(&self, from: u64, to: u64, pista: Option<&Arc<Params>>, master: bool) -> Vec<f32> {
        let antes = self.exportando.swap(true, Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(30));
        self.sin_master.store(!master, Relaxed);
        self.aislar.store(pista.is_some(), Relaxed);
        // Los faders automatizados ya en su lugar: si no, el primer bloque se desliza desde donde
        // habían quedado.
        for n in self.graph.load().iter().filter(|n| n.params.auto_read.load(Relaxed)) {
            if let Some(v) = automation_at(&n.vol_auto, from) {
                n.params.gain.set(fader_gain(v));
            }
            if let Some(v) = automation_at(&n.pan_auto, from) {
                n.params.pan.set(v);
            }
        }
        self.vaciar(from, pista.map(std::slice::from_ref));
        let out = self.bounce(from, to, pista.map(std::slice::from_ref));
        self.aislar.store(false, Relaxed);
        self.sin_master.store(false, Relaxed);
        self.soltar_notas();
        self.exportando.store(antes, Relaxed);
        out
    }

    /// Después de un render que se cortó a la mitad: el motor vuelve a sonar normalmente.
    pub fn terminar_exportacion(&self) {
        for a in [&self.aislar, &self.sin_master, &self.prefx, &self.prefader, &self.cancelar, &self.exportando] {
            a.store(false, Relaxed);
        }
    }

    /// Suelta las notas de los instrumentos de terceros (los propios lo hacen solos al parar).
    fn soltar_notas(&self) {
        let mut ev: Vec<(usize, MidiEvent)> = vec![(0, [0xB0, 64, 0]), (0, [0xB0, 123, 0])];
        ev.extend((0..128).map(|k| (0, [0x80, k, 0])));
        for plugin in self.graph.load().iter().filter_map(|n| n.plugin.as_ref()) {
            for parte in ev.chunks(64) {
                plugin.tocar(&mut [[0f32; 2]; BLOCK], parte, true);
            }
        }
    }

    /// Deja apagarse notas, reverbs y ecos (hasta 12 s de audio, sin guardarlo). Solo offline.
    fn vaciar(&self, pos: u64, only: Option<&[Arc<Params>]>) {
        self.soltar_notas();
        let mut buf = [[0f32; 2]; BLOCK];
        let sr = self.sample_rate as usize;
        let mut callado = 0;
        for _ in 0..12 * sr / BLOCK {
            // (Un eco lento deja huecos de hasta un par de segundos.)
            if callado > sr * 5 / 2 || self.cancelar.load(Relaxed) {
                break;
            }
            self.render(&mut buf, pos, false, true, Live { audio: &[], midi: &[], origen: &[] }, only);
            let pico = |b: &[[f32; 2]]| b.iter().fold(0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
            let suena = pico(&buf) > 1e-5 || self.graph.load().iter().any(|n| n.salida.try_lock().is_ok_and(|s| pico(&s[..]) > 1e-5));
            callado = if suena { 0 } else { callado + BLOCK };
        }
    }

    /// Mezcla offline de `[from, to)` como estéreo intercalado (de unas pistas o de todo el proyecto).
    /// Mientras dura, el hilo de audio no procesa; `progreso` avanza de 0 a 1000 y `cancelar` lo corta
    /// (devuelve lo hecho hasta ahí).
    pub fn bounce(&self, from: u64, to: u64, only: Option<&[Arc<Params>]>) -> Vec<f32> {
        let antes = self.exportando.swap(true, Relaxed);
        // Espera a que el hilo de audio termine el bloque que pudiera estar procesando.
        std::thread::sleep(std::time::Duration::from_millis(30));
        let mut buf = [[0f32; 2]; BLOCK];
        let mut out = Vec::with_capacity((to.saturating_sub(from) * 2) as usize);
        let largo = to.saturating_sub(from).max(1) as f64;
        self.progreso.store(0, Relaxed);
        for pos in (from..to).step_by(BLOCK) {
            if self.cancelar.load(Relaxed) {
                break;
            }
            self.render(&mut buf, pos, true, true, Live { audio: &[], midi: &[], origen: &[] }, only);
            out.extend(buf.iter().take((to - pos) as usize).flatten());
            self.progreso.store(((pos - from) as f64 / largo * 1000.0) as u32, Relaxed);
        }
        self.progreso.store(1000, Relaxed);
        self.exportando.store(antes, Relaxed);
        out
    }
}

struct Rings {
    in_rx: rtrb::Consumer<f32>,
    rec_tx: rtrb::Producer<f32>,
    midi_rx: rtrb::Consumer<MidiEvent>,
    midi_ext_rx: rtrb::Consumer<(MidiEvent, u8)>,
    midi_rec_tx: rtrb::Producer<(u64, MidiEvent)>,
    midi_rec_origen_tx: rtrb::Producer<u8>,
    scope_tx: rtrb::Producer<f32>,
}

fn callback(e: Arc<Engine>, ch: usize, mut r: Rings) -> impl FnMut(&mut [f32], &cpal::OutputCallbackInfo) + Send + 'static {
    let mut buf = [[0f32; 2]; BLOCK];
    let ich = e.in_channels;
    let mut input = vec![0f32; BLOCK * ich];
    let mut midi = [[0u8; 3]; 128];
    let mut origen = [255u8; 128];
    let (mut was_recording, mut primed) = (false, false);
    // Reloj MIDI: si sonaba en el bloque anterior y por qué pulso iba (en pulsos de 1/24 de negra).
    let (mut reloj_sonaba, mut reloj_fase) = (false, 0f64);
    let mut estaba_sonando = false;
    move |data, info: &cpal::OutputCallbackInfo| {
        let inicio = std::time::Instant::now();
        // Desde este bloque hasta que suena en la salida.
        let t = info.timestamp();
        e.latencia_salida.store((t.playback.duration_since(t.callback).as_secs_f64() * e.sample_rate as f64) as u64, Relaxed);
        if e.exportando.load(Relaxed) {
            data.fill(0.0);
            return;
        }
        let frames = data.len() / ch.max(1);
        // Tamaño real de los bloques que pide el sistema (puede ser mayor que el elegido).
        e.bloque.store(frames as u32, Relaxed);
        let mut done = 0;
        while done < frames {
            let playing = e.playing.load(Relaxed);
            let pos = e.pos.load(Relaxed);
            let (ls, le) = (e.loop_start.load(Relaxed), e.loop_end.load(Relaxed));
            let looping = playing && e.looping.load(Relaxed) && ls < le && pos < le;
            let mut n = (frames - done).min(BLOCK);
            if looping {
                n = n.min((le - pos) as usize);
            }
            let contando = e.cuenta.load(Relaxed);
            if contando > 0 {
                n = n.min(contando as usize);
            }
            // Entrada con colchón (jitter buffer): evita cortes cuando entrada y salida no van al mismo ritmo.
            let inp = &mut input[..n * ich];
            let need = inp.len();
            let slots = r.in_rx.slots();
            if slots > need * 8
                && let Ok(c) = r.in_rx.read_chunk((slots - need * 3) / ich.max(1) * ich)
            {
                c.commit_all();
            }
            primed = (primed || r.in_rx.slots() >= need * 3) && r.in_rx.slots() >= need;
            // Lo que espera en el colchón de entrada también llega tarde.
            e.latencia_cola.store((r.in_rx.slots() / ich.max(1)) as u64, Relaxed);
            match r.in_rx.read_chunk(need) {
                Ok(c) if primed && need > 0 => {
                    let (a, b) = c.as_slices();
                    inp[..a.len()].copy_from_slice(a);
                    inp[a.len()..].copy_from_slice(b);
                    c.commit_all();
                }
                _ => inp.fill(0.0),
            }
            let mut nm = 0;
            while nm < midi.len()
                && let Ok(ev) = r.midi_rx.pop()
            {
                (midi[nm], origen[nm], nm) = (ev, 255, nm + 1);
            }
            while nm < midi.len()
                && let Ok((ev, o)) = r.midi_ext_rx.pop()
            {
                (midi[nm], origen[nm], nm) = (ev, o, nm + 1);
            }
            let recording = e.recording.load(Relaxed);
            if recording {
                if !was_recording {
                    e.rec_start.store(pos, Relaxed);
                    let salida = e.latencia_salida.load(Relaxed);
                    e.rec_latencia.store(salida + e.latencia_entrada.load(Relaxed) + e.latencia_cola.load(Relaxed), Relaxed);
                    e.rec_latencia_midi.store(salida, Relaxed);
                }
                inp.iter().for_each(|&s| _ = r.rec_tx.push(s));
                for k in 0..nm {
                    if r.midi_rec_tx.push((pos, midi[k])).is_ok() {
                        _ = r.midi_rec_origen_tx.push(origen[k]);
                    }
                }
            }
            was_recording = recording;
            if let Ok(mut c) = e.captura.try_lock() {
                c.escribir(inp, &midi[..nm], pos, playing, n);
            }
            let sr = e.sample_rate as f64;
            let base_ns = devices::ns_de(inicio) + ((e.latencia_salida.load(Relaxed) + done as u64) as f64 * 1e9 / sr) as u64;
            e.momento_bloque.store(base_ns, Relaxed);
            e.render(&mut buf[..n], pos, playing, false, Live { audio: inp, midi: &midi[..nm], origen: &origen[..nm] }, None);
            // Reloj MIDI: posición e inicio al arrancar, 24 pulsos por negra mientras suena, parada.
            if playing && !estaba_sonando {
                e.ronda.fetch_add(1, Relaxed);
                e.vuelta.store(0, Relaxed);
            }
            estaba_sonando = playing;
            let relojes = e.relojes.load();
            if !relojes.is_empty() {
                let bpm = bpm_at(&e.tempo.load(), pos as f64).max(1.0) as f64;
                let frames_pulso = sr * 60.0 / (bpm * 24.0);
                let mandar = |m: MidiEvent, ns: u64| relojes.iter().for_each(|s| s.mandar_sistema(m, ns));
                if playing && !reloj_sonaba {
                    reloj_fase = pos as f64 / frames_pulso;
                    let semis = (reloj_fase / 6.0).round().clamp(0.0, 16383.0) as u16;
                    mandar([0xF2, (semis & 0x7F) as u8, (semis >> 7) as u8], base_ns);
                    mandar([if pos == 0 { 0xFA } else { 0xFB }, 0, 0], base_ns);
                }
                if playing {
                    let fin = reloj_fase + n as f64 / frames_pulso;
                    let mut k = reloj_fase.ceil();
                    while k < fin {
                        mandar([0xF8, 0, 0], base_ns + ((k - reloj_fase) * frames_pulso * 1e9 / sr) as u64);
                        k += 1.0;
                    }
                    reloj_fase = fin;
                } else if reloj_sonaba {
                    mandar([0xFC, 0, 0], base_ns);
                }
                reloj_sonaba = playing;
            }
            // Cuenta previa: el clic suena aunque el transporte esté parado; al terminar, arranca.
            if contando > 0 {
                let (sr, unit) = (e.sample_rate as f64, e.unit.load(Relaxed));
                let dur = beat_len(sr, bpm_at(&e.tempo.load(), pos as f64), unit);
                let hecho = e.cuenta_total.load(Relaxed) - contando;
                for (k, o) in buf[..n].iter_mut().enumerate() {
                    let v = e.muestra_clic((hecho + k as u64) as f64 / dur, dur / sr);
                    *o = [o[0] + v, o[1] + v];
                }
                if e.cuenta.fetch_sub(n as u64, Relaxed) <= n as u64 {
                    e.cuenta.store(0, Relaxed);
                    if e.grabar_tras_cuenta.swap(false, Relaxed) {
                        e.recording.store(true, Relaxed);
                    }
                    e.playing.store(true, Relaxed);
                }
            }
            // Lo que se toca en el propio plugin (el teclado de la ventana de Kontakt, por ejemplo) sale
            // por su salida MIDI: en una pista armada se graba como lo que llega del teclado externo.
            for node in e.graph.load().iter() {
                if let Some(v) = node.plugin.as_ref().and_then(|p| p.vst3.as_ref()) {
                    let grabar = recording && node.params.arm.load(Relaxed);
                    v.tomar_salida_midi(|ev| {
                        if grabar && r.midi_rec_tx.push((pos, ev)).is_ok() {
                            _ = r.midi_rec_origen_tx.push(255);
                        }
                    });
                }
            }
            if e.scope_on.load(Relaxed) {
                buf[..n].iter().for_each(|s| _ = r.scope_tx.push((s[0] + s[1]) * 0.5));
            }
            if playing {
                let next = if looping && pos + n as u64 >= le { ls } else { pos + n as u64 };
                if next < pos {
                    e.ronda.fetch_add(1, Relaxed);
                    e.vuelta.fetch_add(1, Relaxed);
                }
                // Si la UI movió el cursor mientras tanto, su valor gana.
                let _ = e.pos.compare_exchange(pos, next, Relaxed, Relaxed);
            }
            for (f, s) in data[done * ch..(done + n) * ch].chunks_mut(ch).zip(buf.iter()) {
                f.iter_mut().enumerate().for_each(|(i, v)| *v = s.get(i).copied().unwrap_or(0.0));
            }
            done += n;
        }
        // Carga: tiempo de proceso sobre la duración del bloque; sube rápido y baja despacio.
        let dura = frames as f32 / e.sample_rate.max(1) as f32;
        if dura > 0.0 {
            let ahora = inicio.elapsed().as_secs_f32() / dura;
            let antes = e.carga.get();
            e.carga.set(if ahora > antes { ahora } else { antes + (ahora - antes) * 0.05 });
        }
    }
}

#[cfg(test)]
mod pruebas_prop_midi {
    use super::*;

    #[test]
    fn cuantizar_y_duracion_en_tiempo_real() {
        // 120 BPM a 48 kHz: una negra = 24000 frames; a 1/16, la rejilla es de 6000.
        let p = Params::default();
        assert_eq!(PropMidi::de(&p, 48_000.0, 120.0).aplicar(6100, 1000), (6100, 7100));
        p.cuantizar.store(16, Relaxed);
        let prop = PropMidi::de(&p, 48_000.0, 120.0);
        assert_eq!(prop.rejilla, 6000.0);
        assert_eq!(prop.aplicar(6100, 1000), (6000, 7000));
        assert_eq!(prop.aplicar(8900, 1000), (6000, 7000));
        assert_eq!(prop.aplicar(9100, 1000), (12000, 13000));
        // A mitad de fuerza: la mitad del camino.
        p.cuantizar_fuerza.set(50.0);
        assert_eq!(PropMidi::de(&p, 48_000.0, 120.0).aplicar(6400, 1000), (6200, 7200));
        // Duración al 50 %.
        p.cuantizar.store(0, Relaxed);
        p.duracion.set(50.0);
        assert_eq!(PropMidi::de(&p, 48_000.0, 120.0).aplicar(100, 1000), (100, 600));
        // En la región: la nota corrida suena una sola vez, en su lugar nuevo.
        p.duracion.set(100.0);
        p.cuantizar.store(16, Relaxed);
        p.cuantizar_fuerza.set(100.0);
        let notas = vec![Note::new(6100, 1000, 60, 100)];
        let c = Clip::new(Source::Midi(Arc::new(notas)), 0, 48_000);
        let prop = PropMidi::de(&p, 48_000.0, 120.0);
        let mut ons = vec![];
        for b in (0..48_000u64).step_by(512) {
            let mut ev = Events::new();
            c.events(b, b + 512, &mut ev, prop);
            ons.extend(ev.as_slice().iter().filter(|e| e.1[0] == 0x90).map(|e| b + e.0 as u64));
        }
        assert_eq!(ons, vec![6000]);
    }

    #[test]
    fn silenciadas_y_probabilidad() {
        let ons = |n: Note, ronda: u64| {
            let c = Clip::new(Source::Midi(Arc::new(vec![n])), 0, 48_000);
            let mut ev = Events::new();
            c.events(0, 48_000, &mut ev, PropMidi { ronda, ..PropMidi::default() });
            ev.as_slice().iter().filter(|e| e.1[0] == 0x90).map(|e| e.1[2]).collect::<Vec<_>>()
        };
        let base = Note::new(100, 1000, 60, 100);
        assert_eq!(ons(base, 0), vec![100]);
        assert!(ons(Note { silenciada: true, ..base }, 0).is_empty());
        assert!(ons(Note { prob: 0, ..base }, 3).is_empty());
        // Con 50 %: suena más o menos la mitad de las pasadas, y la misma pasada da lo mismo.
        let medio = Note { prob: 50, ..base };
        let sonaron = (0..400).filter(|&r| !ons(medio, r).is_empty()).count();
        assert!((140..260).contains(&sonaron), "{sonaron}");
        assert_eq!(ons(medio, 7), ons(medio, 7));
        // Azar de fuerza: dentro de ± el valor.
        let azar = Note { azar: 10, ..base };
        assert!((0..50).all(|r| ons(azar, r).iter().all(|&v| (90..=110).contains(&v))));
        assert!((0..50).map(|r| ons(azar, r)[0]).collect::<std::collections::HashSet<_>>().len() > 5);
    }
}

#[cfg(test)]
mod pruebas_paralelo {
    use super::*;

    /// Pistas con envíos a dos buses (uno manda al otro) y un sidechain: en varios núcleos tiene
    /// que sonar igual que en uno solo.
    fn grafo() -> Vec<Node> {
        let audio = AudioBuf::new("p".into(), (0..48_000).map(|i| { let s = ((i as f32) * 0.031).sin() * 0.5; [s, -s] }).collect());
        let nodo = |clips: Vec<Clip>, fx: Vec<FxKind>, sends: Vec<(usize, f32)>, bus: bool| Node {
            params: Arc::new(Params::default()),
            clips,
            fx: fx.into_iter().map(|k| Arc::new(Fx::new(k, 48_000))).collect(),
            synth: None,
            sampler: None,
            plugin: None,
            input: None,
            midi_puerto: None,
            vol_auto: vec![],
            pan_auto: vec![],
            gain_auto: vec![],
            sends,
            sends_pre: vec![],
            fx_auto: vec![],
            midi_fx: vec![],
            to_master: true,
            bus,
            click: false,
            recv: Node::recv_buffer(),
            salida: Node::recv_buffer(),
            salidas: None,
            canal_entrada: 0,
            escucha_de: vec![],
            salida_midi: None,
            canal_salida: 1,
            retardo_salida_ns: 0,
        };
        let mut g: Vec<Node> = (0..6).map(|k| nodo(vec![Clip::audio(audio.clone(), k * 100)], vec![FxKind::Eq, FxKind::Compressor], vec![(6 + k as usize % 2, 0.5)], false)).collect();
        // La pista 5 usa la 0 como clave del compresor.
        g[5].fx[1].clave.store(1, Relaxed);
        g.push(nodo(vec![], vec![FxKind::Delay], vec![(7, 0.4)], true));
        g.push(nodo(vec![], vec![FxKind::Delay], vec![], true));
        g
    }

    fn sonar(nucleos: usize) -> Vec<[f32; 2]> {
        let m = Engine::sin_dispositivo(48_000, nucleos);
        m.graph.store(Arc::new(grafo()));
        let mut todo = vec![];
        let mut out = vec![[0f32; 2]; 128];
        for b in 0..200 {
            m.render(&mut out, b * 128, true, false, Live { audio: &[], midi: &[], origen: &[] }, None);
            todo.extend_from_slice(&out);
        }
        todo
    }

    #[test]
    fn las_pistas_exportadas_suman_la_mezcla() {
        // Dos pistas con envío a un bus con delay, una silenciada y una nota larga sonando de antes.
        let mut g = grafo();
        g.truncate(2);
        let bus = {
            let mut b = grafo().remove(0);
            b.clips.clear();
            b.fx = vec![Arc::new(Fx::new(FxKind::Delay, 48_000))];
            b.sends.clear();
            b.bus = true;
            b
        };
        for n in g.iter_mut() {
            n.fx.clear();
            n.sends = vec![(2, 0.5)];
            n.bus = false;
            n.to_master = true;
        }
        g.push(bus);
        g[1].params.gain.set(0.4);
        let (a, b) = (g[0].params.clone(), g[1].params.clone());
        let m = Engine::sin_dispositivo(48_000, 1);
        m.graph.store(Arc::new(g));
        let mezcla = m.exportar(0, 60_000, None, false);
        // Otra vez: lo que quedó sonando (los ecos) no se cuela al principio.
        let otra = m.exportar(0, 60_000, None, false);
        let dif = |x: &[f32], y: &[f32]| x.iter().zip(y).fold(0f32, |d, (p, q)| d.max((p - q).abs()));
        assert!(mezcla.iter().fold(0f32, |x, v| x.max(v.abs())) > 0.1);
        assert!(dif(&mezcla, &otra) < 1e-3, "{}", dif(&mezcla, &otra));
        let (sa, sb) = (m.exportar(0, 60_000, Some(&a), false), m.exportar(0, 60_000, Some(&b), false));
        let suma: Vec<f32> = sa.iter().zip(&sb).map(|(x, y)| x + y).collect();
        assert!(dif(&mezcla, &suma) < 2e-3, "{}", dif(&mezcla, &suma));
        assert!(!m.exportando.load(Relaxed));
    }

    #[test]
    fn los_fundidos_de_una_region_midi_suenan() {
        // Una nota larga en el sintetizador: sin fundido y con uno de salida en la segunda mitad.
        let sonar = |fade_out: u64, gain: f32, tocar: bool| {
            let mut g = grafo();
            g.truncate(1);
            let notas = Arc::new(vec![Note::new(0, 48_000, 60, 110)]);
            g[0].clips = vec![Clip { fade_out, gain, ..Clip::new(Source::Midi(notas), 0, 48_000) }];
            g[0].fx.clear();
            g[0].sends.clear();
            g[0].synth = Some(Arc::new(Synth::default()));
            // Elegida en el arreglo, la pista escucha el teclado.
            g[0].params.monitor.store(true, Relaxed);
            let m = Engine::sin_dispositivo(48_000, 1);
            m.graph.store(Arc::new(g));
            let mut todo = vec![];
            let mut out = vec![[0f32; 2]; 128];
            for b in 0..500 {
                let nota = [[0x90, 72, 110]];
                let midi: &[MidiEvent] = if tocar && b == 420 { &nota } else { &[] };
                m.render(&mut out, b * 128, true, false, Live { audio: &[], midi, origen: &[] }, None);
                todo.extend_from_slice(&out);
            }
            todo
        };
        let pico = |v: &[[f32; 2]], a: usize, b: usize| v[a..b].iter().fold(0f32, |m, s| m.max(s[0].abs()));
        let (sin, con, mudo) = (sonar(0, 1.0, false), sonar(24_000, 1.0, false), sonar(0, 0.0, false));
        assert!(pico(&sin, 40_000, 47_000) > 0.005, "la prueba no sonó");
        assert!((pico(&con, 10_000, 20_000) - pico(&sin, 10_000, 20_000)).abs() < 1e-4);
        let r = pico(&con, 45_000, 46_000) / pico(&sin, 45_000, 46_000);
        assert!((0.1..0.25).contains(&r), "{r}");
        // Pasada la región, la cola sigue callada; y con la ganancia en cero no suena nada.
        assert!(pico(&con, 48_200, 60_000) < 1e-4);
        assert!(pico(&mudo, 0, 60_000) < 1e-6);
        // Pero lo que se toca en vivo después de la región sí se oye.
        assert!(pico(&sonar(24_000, 1.0, true), 56_000, 62_000) > 0.005);
    }

    #[test]
    fn el_envio_pre_fader_suena_con_el_fader_abajo() {
        let mut g = grafo();
        g.truncate(6);
        // Una sola pista con el fader abajo, que manda antes del fader a un bus.
        let mut pista = g.remove(0);
        pista.sends = vec![];
        pista.sends_pre = vec![(1, 1.0)];
        pista.params.gain.set(0.0);
        let mut bus = g.remove(5 - 1);
        bus.fx.clear();
        bus.clips.clear();
        bus.bus = true;
        bus.sends.clear();
        let m = Engine::sin_dispositivo(48_000, 1);
        m.graph.store(Arc::new(vec![pista, bus]));
        let mut out = vec![[0f32; 2]; 128];
        let mut maximo = 0f32;
        for b in 0..20 {
            m.render(&mut out, b * 128, true, false, Live { audio: &[], midi: &[], origen: &[] }, None);
            maximo = out.iter().fold(maximo, |x, s| x.max(s[0].abs()));
        }
        assert!(maximo > 0.01, "el bus no recibió nada: {maximo}");
    }

    #[test]
    fn la_automatizacion_mueve_el_parametro_del_efecto() {
        let mut g = grafo();
        g.truncate(1);
        let fx = g[0].fx[0].clone();
        let (_, min, max, _) = fx.defs()[0];
        // De 0 a 1 en 48 000 frames: a la mitad, el parámetro está a la mitad de su rango.
        g[0].fx_auto = vec![(fx.clone(), 0, vec![(0, 0.0), (48_000, 1.0)])];
        g[0].params.auto_read.store(true, Relaxed);
        let m = Engine::sin_dispositivo(48_000, 1);
        m.graph.store(Arc::new(g));
        let mut out = vec![[0f32; 2]; 128];
        m.render(&mut out, 24_000 - 64, true, false, Live { audio: &[], midi: &[], origen: &[] }, None);
        let v = fx.params[0].get();
        assert!((v - (min + 0.5 * (max - min))).abs() < (max - min) * 0.01, "quedó en {v}");
    }

    #[test]
    fn en_paralelo_suena_igual_que_en_un_hilo() {
        let (uno, varios) = (sonar(1), sonar(4));
        let dif = uno.iter().zip(&varios).map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs())).fold(0f32, f32::max);
        assert!(uno.iter().any(|s| s[0].abs() > 0.01), "la prueba no sonó");
        assert!(dif < 1e-4, "diferencia {dif}");
    }

    #[test]
    fn el_tono_cambiado_no_deja_notas_colgadas() {
        let n = NotasVivas::default();
        // Se prende Do con +2; se cambia a +5 y llega el apagado: sale a la misma altura (62).
        let mut a = [(0usize, [0x90u8, 60, 100])];
        n.transponer(&mut a, 2, 0.0);
        assert_eq!(a[0].1[1], 62);
        let mut b = [(0usize, [0x80u8, 60, 0])];
        n.transponer(&mut b, 5, 0.0);
        assert_eq!(b[0].1[1], 62);
        // Una nota prendida y luego Detener: el primer bloque detenido la apaga.
        let mut ev = Events::new();
        ev.push(0, [0x90, 64, 90]);
        n.seguir(&mut ev, true, 0, 128);
        let mut ev = Events::new();
        n.seguir(&mut ev, false, 128, 128);
        assert!(ev.as_slice().iter().any(|&(_, e)| e == [0x80, 64, 0]), "{:?}", ev.as_slice());
        assert!(ev.as_slice().iter().any(|&(_, e)| e == [0xB0, 123, 0]));
        // Ya no queda nada para soltar.
        let mut ev = Events::new();
        n.seguir(&mut ev, true, 0, 128);
        n.seguir(&mut ev, false, 128, 128);
        assert_eq!(ev.len, 0);
    }
}

#[cfg(test)]
mod pruebas_notas_pegadas {
    use super::*;

    #[test]
    fn la_cola_llena_igual_guarda_el_soltar() {
        let mut q = NotasPendientes::default();
        let prender: Vec<(usize, MidiEvent)> = (0..256).map(|k| (0, [0x90, (k % 128) as u8, 100])).collect();
        q.guardar(&prender);
        assert_eq!(q.len, 256);
        q.guardar(&[(0, [0x80, 60, 0])]);
        assert!(q.items.contains(&[0x80, 60, 0]), "el «soltar nota» no puede perderse");
    }

    #[test]
    fn dejar_de_escuchar_suelta_lo_apretado() {
        let n = NotasVivas::default();
        let mut ev = Events::new();
        n.vivo(&mut ev, true, &[[0x91, 64, 90]]);
        assert_eq!(ev.len, 0);
        // Siguiente bloque: la pista ya no escucha (se eligió otra) con la tecla apretada.
        let mut ev = Events::new();
        n.vivo(&mut ev, false, &[]);
        assert_eq!(ev.as_slice(), &[(0, [0x81, 64, 0])]);
        // Y no se repite.
        let mut ev = Events::new();
        n.vivo(&mut ev, false, &[]);
        assert_eq!(ev.len, 0);
    }

    #[test]
    fn soltar_en_vivo_no_deja_nada() {
        let n = NotasVivas::default();
        let mut ev = Events::new();
        n.vivo(&mut ev, true, &[[0x90, 60, 90], [0x80, 60, 0]]);
        n.vivo(&mut ev, false, &[]);
        assert_eq!(ev.len, 0);
    }
}
