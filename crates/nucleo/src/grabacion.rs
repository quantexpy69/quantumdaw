//! Grabación de audio y MIDI en las pistas armadas, sin nada de la interfaz.
//!
//! Mientras se graba, la interfaz llama a `vaciar` en cada cuadro: cada pista de audio armada toma
//! sus canales de la entrada, calcula su onda en vivo y la manda a escribir a su WAV desde otro hilo.
//! Al terminar, lo grabado se corre hacia atrás la latencia medida (ida y vuelta para el audio, solo
//! la salida para el MIDI) y se coloca. Grabando en loop, cada vuelta es una toma; con punch, solo
//! queda lo de adentro del rango. Si se grabó encima de algo, lo de antes queda como toma
//! (`colocar_tomas`). Una sola pasada MIDI sin punch suma sus notas a la región donde empezó.
use crate::pista::{Pista, TipoPista};
use engine::{AudioBuf, Clip, Engine, MidiEvent, Note, Params, Source};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc, mpsc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

/// Frames por cada pico de la vista mientras se graba.
pub const BLOQUE: usize = 256;

/// El tempo (bpm, entre 70 y 160) que mejor explica los inicios de nota `segundos`, si hay
/// suficientes notas y el pulso es claro. Prueba cada tempo y mide qué tan bien caen los inicios en
/// la rejilla de corcheas (coherencia de fase).
pub fn tempo_de(segundos: &[f64]) -> Option<f32> {
    let mut t: Vec<f64> = segundos.to_vec();
    t.sort_by(f64::total_cmp);
    t.dedup_by(|b, a| (*b - *a).abs() < 0.04);
    if t.len() < 4 {
        return None;
    }
    let t0 = t[0];
    let mut mejor = (0.0f64, 0.0f64);
    let mut bpm = 70.0;
    while bpm <= 160.0 {
        let corchea = 30.0 / bpm;
        let (mut c, mut s) = (0.0, 0.0);
        for x in &t {
            let fase = std::f64::consts::TAU * (x - t0) / corchea;
            c += fase.cos();
            s += fase.sin();
        }
        let r = (c * c + s * s).sqrt() / t.len() as f64;
        if r > mejor.1 + 1e-6 {
            mejor = (bpm, r);
        }
        bpm += 0.5;
    }
    (mejor.1 > 0.75).then_some(mejor.0 as f32)
}

/// Controles grabados (CC, pitch bend, aftertouch de canal) relativos a `inicio`. El pedal de
/// sustain no va: ya alarga las notas (`notas_de`).
pub fn controles_de(eventos: &[(u64, MidiEvent)], inicio: u64, fin: u64) -> Vec<engine::Control> {
    eventos
        .iter()
        .filter(|(t, _)| (inicio..fin).contains(t))
        .filter_map(|&(t, e)| {
            let at = t - inicio;
            match e[0] & 0xF0 {
                0xB0 if e[1] != 64 && e[1] != engine::CC_GANANCIA && e[1] != engine::CC_ATAQUE => Some(engine::Control { at, tipo: 0xB0, num: e[1], valor: e[2] as u16 }),
                0xE0 => Some(engine::Control { at, tipo: 0xE0, num: 0, valor: (e[1] as u16 & 0x7F) | ((e[2] as u16 & 0x7F) << 7) }),
                0xD0 => Some(engine::Control { at, tipo: 0xD0, num: 0, valor: e[1] as u16 }),
                0xC0 => Some(engine::Control { at, tipo: 0xC0, num: 0, valor: e[1] as u16 }),
                _ => None,
            }
        })
        .collect()
}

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

/// Una pista de audio que graba: de qué canales de la entrada, lo grabado (estéreo, con su
/// ganancia de entrada), los picos de su onda en vivo y el WAV que se va escribiendo.
pub struct PistaRec {
    params: Arc<Params>,
    canales: (usize, usize),
    frames: Vec<[f32; 2]>,
    /// (mín, máx) por cada `BLOQUE` frames, para dibujar la onda que entra.
    pub picos: Vec<(f32, f32)>,
    contados: usize,
    escritor: Option<Escritor>,
    /// Ruta del WAV dentro de la canción.
    rel: String,
}

/// Escribe un WAV estéreo de 24 bits desde otro hilo mientras se graba: el hilo de la interfaz le
/// pasa las muestras y no espera al disco. Al cerrar, completa los largos de la cabecera.
struct Escritor {
    tx: Option<mpsc::Sender<Vec<f32>>>,
    hilo: Option<std::thread::JoinHandle<std::io::Result<()>>>,
    /// Muestras que esperan ser escritas (si crece, el disco no da abasto).
    pendientes: Arc<AtomicUsize>,
}

impl Escritor {
    fn abrir(ruta: &Path, sr: u32) -> std::io::Result<Self> {
        use std::io::{Seek, SeekFrom, Write};
        if let Some(d) = ruta.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut f = std::io::BufWriter::new(std::fs::File::create(ruta)?);
        let (canales, bits) = (2u16, 24u16);
        let bloque = canales * bits / 8;
        f.write_all(b"RIFF")?;
        f.write_all(&0u32.to_le_bytes())?;
        f.write_all(b"WAVEfmt ")?;
        f.write_all(&16u32.to_le_bytes())?;
        f.write_all(&1u16.to_le_bytes())?;
        f.write_all(&canales.to_le_bytes())?;
        f.write_all(&sr.to_le_bytes())?;
        f.write_all(&(sr * bloque as u32).to_le_bytes())?;
        f.write_all(&bloque.to_le_bytes())?;
        f.write_all(&bits.to_le_bytes())?;
        f.write_all(b"data")?;
        f.write_all(&0u32.to_le_bytes())?;
        let (tx, rx) = mpsc::channel::<Vec<f32>>();
        let pendientes = Arc::new(AtomicUsize::new(0));
        let p2 = pendientes.clone();
        let hilo = std::thread::Builder::new().name("grabar-wav".into()).spawn(move || -> std::io::Result<()> {
            let mut datos: u64 = 0;
            let mut bytes = Vec::new();
            for trozo in rx {
                bytes.clear();
                for s in &trozo {
                    let v = (s.clamp(-1.0, 1.0) * 8_388_607.0) as i32;
                    bytes.extend_from_slice(&v.to_le_bytes()[..3]);
                }
                f.write_all(&bytes)?;
                datos += bytes.len() as u64;
                p2.fetch_sub(trozo.len(), Relaxed);
            }
            f.flush()?;
            let mut f = f.into_inner().map_err(|e| e.into_error())?;
            let datos = datos.min(u32::MAX as u64 - 36) as u32;
            f.seek(SeekFrom::Start(4))?;
            f.write_all(&(36 + datos).to_le_bytes())?;
            f.seek(SeekFrom::Start(40))?;
            f.write_all(&datos.to_le_bytes())?;
            f.sync_all()
        })?;
        Ok(Self { tx: Some(tx), hilo: Some(hilo), pendientes })
    }

    fn enviar(&self, muestras: Vec<f32>) {
        if let Some(tx) = &self.tx {
            self.pendientes.fetch_add(muestras.len(), Relaxed);
            let _ = tx.send(muestras);
        }
    }

    fn cerrar(mut self) -> std::io::Result<()> {
        self.tx.take();
        match self.hilo.take().map(|h| h.join()) {
            Some(Ok(r)) => r,
            Some(Err(_)) => Err(std::io::Error::other("el hilo que escribía el audio se cerró")),
            None => Ok(()),
        }
    }
}

/// Un tramo continuo de la toma: desde qué frame de lo grabado, dónde va en la canción y cuánto
/// dura. Grabando en loop, cada vuelta es un tramo (una toma).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pasada {
    pub desde: u64,
    pub inicio: u64,
    pub largo: u64,
}

/// Reparte `n` frames grabados desde `inicio` (posición del cursor al empezar) en pasadas, ya
/// corrida la latencia `lat`. Con `loop_rango`, el cursor vuelve de `fin` a `ini` en cada vuelta.
/// Con `punch`, cada pasada se recorta a ese rango. Las pasadas de menos de `minimo` frames (el
/// pedacito del final al parar) se descartan si hay otras.
pub fn pasadas(n: u64, inicio: u64, lat: u64, loop_rango: Option<(u64, u64)>, punch: Option<(u64, u64)>, minimo: u64) -> Vec<Pasada> {
    // Frame grabado s → tiempo lineal inicio + s − lat (desde que empezó, sin vueltas).
    let s0 = lat.saturating_sub(inicio);
    if n <= s0 {
        return vec![];
    }
    let (a0, a1) = (inicio + s0 - lat, inicio + n - lat);
    let mut v = vec![];
    match loop_rango.filter(|&(i, f)| i < f && a0 < f) {
        None => v.push(Pasada { desde: s0, inicio: a0, largo: a1 - a0 }),
        Some((li, lf)) => {
            let l = lf - li;
            // Hasta el primer final del loop, y después una vuelta entera cada vez.
            v.push(Pasada { desde: s0, inicio: a0, largo: a1.min(lf) - a0 });
            let mut t = lf;
            while t < a1 {
                let fin = (t + l).min(a1);
                v.push(Pasada { desde: t + lat - inicio, inicio: li, largo: fin - t });
                t += l;
            }
        }
    }
    if let Some((pi, pf)) = punch.filter(|&(a, b)| a < b) {
        v = v
            .into_iter()
            .filter_map(|p| {
                let (a, b) = (p.inicio.max(pi), (p.inicio + p.largo).min(pf));
                (b > a).then(|| Pasada { desde: p.desde + (a - p.inicio), inicio: a, largo: b - a })
            })
            .collect();
    }
    if v.len() > 1 {
        v.retain(|p| p.largo >= minimo);
    }
    v.retain(|p| p.largo > 0);
    v
}

/// Coloca en la pista las regiones grabadas (una por pasada). Si se grabó encima de algo o hubo
/// varias vueltas, cada pasada queda como toma (y lo que había, como la primera toma, si todavía no
/// había tomas); la pista se queda con la última, que reemplaza lo que había en su tramo. Con
/// `fundido` (punch), los bordes del tramo reemplazado llevan fundidos cortos para que no hagan clic.
pub fn colocar_tomas(pista: &mut Pista, nuevas: Vec<Clip>, fundido: u64) {
    let Some(ultima) = nuevas.last().cloned() else { return };
    let (a, b) = (nuevas.iter().map(|c| c.start).min().unwrap_or(0), nuevas.iter().map(|c| c.end()).max().unwrap_or(0));
    let encima: Vec<Clip> = pista.clips.iter().filter(|c| c.end() > a && c.start < b).map(|c| Clip { selected: false, ..c.clone() }).collect();
    if nuevas.len() > 1 || !encima.is_empty() {
        if pista.tomas.is_empty() && !encima.is_empty() {
            pista.tomas.push(encima);
        }
        pista.tomas.extend(nuevas.into_iter().map(|c| vec![c]));
        // Las tomas se ven enseguida, para elegir lo mejor de cada una.
        pista.tomas_visibles = true;
    }
    let (ua, ub) = (ultima.start, ultima.end());
    vaciar_tramo(pista, ua, ub);
    if fundido > 0 {
        for c in pista.clips.iter_mut() {
            if c.end() == ua {
                c.fade_out = c.fade_out.max(fundido.min(c.len / 2));
            }
            if c.start == ub {
                c.fade_in = c.fade_in.max(fundido.min(c.len / 2));
            }
        }
    }
    pista.clips.push(ultima);
    pista.clips.sort_by_key(|c| c.start);
}

/// Arma la toma MIDI en curso: con el loop, el tiempo vuelve atrás en cada vuelta y las notas de
/// todas las vueltas se ven juntas.
fn toma_midi(eventos: impl Iterator<Item = (u64, MidiEvent)>, inicio: u64, ahora: u64, loop_rango: Option<(u64, u64)>) -> (u64, u64, Vec<Note>) {
    let mut vueltas: Vec<Vec<(u64, MidiEvent)>> = vec![vec![]];
    let mut antes = 0u64;
    for e in eventos {
        if loop_rango.is_some() && e.0 + 1 < antes {
            vueltas.push(vec![]);
        }
        antes = e.0;
        vueltas.last_mut().unwrap().push(e);
    }
    // El cursor quedó antes de lo último que se tocó: dio la vuelta y todavía no llegó nada nuevo
    // (con 0,1 s de margen, porque un evento puede venir apenas adelante del cursor).
    let sin_nuevas = loop_rango.is_some() && ahora + 4800 < antes;
    let dio_vuelta = vueltas.len() > 1 || ahora < inicio || sin_nuevas;
    let (a, b) = match loop_rango {
        Some((li, lf)) if dio_vuelta => (inicio.min(li), lf),
        _ => (inicio, ahora.max(inicio)),
    };
    let n = vueltas.len();
    // Las teclas apretadas llegan al cursor en la última vuelta y al final del loop en las de antes.
    let notas = vueltas.iter().enumerate().flat_map(|(i, v)| notas_de(v, a, if i + 1 < n || sin_nuevas { b } else { ahora.max(a) })).collect();
    (a, b, notas)
}

/// La toma en curso: lo que llegó de las colas del motor, cada pista de audio con lo suyo.
#[derive(Default)]
pub struct Grabacion {
    midi: Vec<(u64, MidiEvent)>,
    origen: Vec<u8>,
    pistas: Vec<PistaRec>,
    /// Muestras de la entrada que todavía no completan un frame (todos los canales).
    resto: Vec<f32>,
    loop_rango: Option<(u64, u64)>,
    punch: Option<(u64, u64)>,
    /// El disco no da abasto: el audio espera para escribirse.
    pub disco_lento: bool,
    /// MIDI con el bucle encendido: todas las vueltas en una sola región (como grabar encima), en
    /// vez de una toma por vuelta.
    pub juntar_vueltas: bool,
}

fn armadas(pistas: &[Pista], tipo: TipoPista) -> bool {
    pistas.iter().any(|p| p.tipo == tipo && p.params.arm.load(Relaxed))
}

impl Grabacion {
    /// Empieza a grabar desde el cursor, con `cuenta` compases de cuenta previa. Con el loop
    /// encendido, cada vuelta es una toma. Con el punch del motor encendido, empieza `preroll`
    /// frames antes del rango y solo graba dentro de él. Cada pista de audio armada escribe su WAV
    /// en `dir` mientras graba. Devuelve el aviso para la barra de estado.
    pub fn empezar(&mut self, m: &Engine, pistas: &[Pista], cuenta: u32, dir: Option<&Path>, preroll: u64) -> Result<String, String> {
        let (audio, midi) = (armadas(pistas, TipoPista::Audio), armadas(pistas, TipoPista::Instrumento));
        if !audio && !midi {
            return Err("Arma una pista con ● (botón R de la cabecera) para grabar en ella".into());
        }
        if audio && m.in_channels == 0 {
            return Err("No hay entrada de audio: elígela en Inicio → Audio".into());
        }
        *self = Self::default();
        // Lo que quedó en las colas de antes no es de esta toma.
        if let Ok(mut rx) = m.rec_rx.lock() {
            while rx.pop().is_ok() {}
        }
        if let (Ok(mut rx), Ok(mut o)) = (m.midi_rec_rx.lock(), m.midi_rec_origen_rx.lock()) {
            while rx.pop().is_ok() {}
            while o.pop().is_ok() {}
        }
        let ich = m.in_channels;
        let marca = chrono::Local::now().format("%H%M%S").to_string();
        let mut avisos = vec![];
        for p in pistas.iter().filter(|p| p.tipo == TipoPista::Audio && p.params.arm.load(Relaxed)) {
            let Some(canales) = p.entrada.canales(ich) else {
                avisos.push(format!("«{}» no tiene entrada elegida", p.nombre));
                continue;
            };
            let nombre = format!("{} {marca}", p.nombre).replace(['/', '\\'], "_");
            let rel = format!("{}/{nombre}.wav", project::AUDIO_DIR);
            let escritor = dir.and_then(|d| match Escritor::abrir(&d.join(&rel), m.sample_rate) {
                Ok(w) => Some(w),
                Err(e) => {
                    avisos.push(format!("no se pudo crear el archivo de «{}»: {e}", p.nombre));
                    None
                }
            });
            self.pistas.push(PistaRec { params: p.params.clone(), canales, frames: vec![], picos: vec![], contados: 0, escritor, rel });
        }
        let (ls, le) = (m.loop_start.load(Relaxed), m.loop_end.load(Relaxed));
        if m.looping.load(Relaxed) && ls < le {
            self.loop_rango = Some((ls, le));
        } else {
            m.looping.store(false, Relaxed);
        }
        let (pi, pf) = (m.punch_in.load(Relaxed), m.punch_out.load(Relaxed));
        if m.punch.load(Relaxed) && pi < pf {
            self.punch = Some((pi, pf));
            if self.loop_rango.is_none() {
                m.pos.store(pi.saturating_sub(preroll), Relaxed);
            }
        }
        let extra = if avisos.is_empty() { String::new() } else { format!(" · {}", avisos.join("; ")) };
        let modo = match (self.loop_rango.is_some(), self.punch.is_some()) {
            (true, _) => " en loop: cada vuelta es una toma",
            (false, true) => " con punch: solo dentro del rango",
            _ => "",
        };
        if cuenta > 0 {
            m.empezar_cuenta(cuenta, true);
            return Ok(format!("Cuenta previa de {cuenta} {}… después graba{modo} (Espacio o ■ para terminar){extra}", if cuenta == 1 { "compás" } else { "compases" }));
        }
        m.recording.store(true, Relaxed);
        m.playing.store(true, Relaxed);
        Ok(format!("Grabando{modo}… (Espacio o ■ para terminar){extra}"))
    }

    /// Los picos de la onda en vivo de la pista con estos parámetros (si graba audio).
    pub fn picos_de(&self, params: &Arc<Params>) -> Option<&[(f32, f32)]> {
        self.pistas.iter().find(|p| Arc::ptr_eq(&p.params, params)).map(|p| p.picos.as_slice())
    }

    /// Los tramos de la toma de audio en curso (`n` frames grabados), ya en su lugar de la canción:
    /// con el loop, uno por vuelta, y con punch, solo lo de adentro del rango.
    pub fn pasadas_en_curso(&self, m: &Engine, n: u64) -> Vec<Pasada> {
        pasadas(n, m.rec_start.load(Relaxed), m.rec_latencia.load(Relaxed), self.loop_rango, self.punch, 0)
    }

    /// La toma MIDI en curso como va a quedar: dónde empieza, dónde termina (el cursor o, con el
    /// loop ya dado vuelta, el final del loop) y sus notas desde el comienzo.
    pub fn midi_en_curso(&self, m: &Engine, puerto: Option<u8>) -> (u64, u64, Vec<Note>) {
        let lat = m.rec_latencia_midi.load(Relaxed);
        let (inicio, ahora) = (m.rec_start.load(Relaxed).saturating_sub(lat), m.pos.load(Relaxed).saturating_sub(lat));
        let suyos = self
            .midi
            .iter()
            .zip(self.origen.iter().chain(std::iter::repeat(&255)))
            .filter(|(_, o)| **o == 255 || puerto.is_none_or(|p| p == **o))
            .map(|(e, _)| (e.0.saturating_sub(lat), e.1));
        toma_midi(suyos, inicio, ahora, self.loop_rango)
    }

    /// Pasa lo que llegó a las colas del motor a la toma: cada pista toma sus canales (con su
    /// ganancia de entrada), calcula sus picos nuevos y manda lo suyo a escribir.
    pub fn vaciar(&mut self, m: &Engine) {
        if let Ok(mut rx) = m.rec_rx.lock() {
            while let Ok(s) = rx.pop() {
                self.resto.push(s);
            }
        }
        if let (Ok(mut rx), Ok(mut origen)) = (m.midi_rec_rx.lock(), m.midi_rec_origen_rx.lock()) {
            while let Ok(e) = rx.pop() {
                self.midi.push(e);
                self.origen.push(origen.pop().unwrap_or(255));
            }
        }
        let ich = m.in_channels.max(1);
        let completos = self.resto.len() / ich * ich;
        if completos == 0 {
            return;
        }
        let mut lento = false;
        for p in self.pistas.iter_mut() {
            let g = p.params.in_gain.get();
            let (l, r) = p.canales;
            let nuevos: Vec<[f32; 2]> = self.resto[..completos].chunks_exact(ich).map(|c| [c.get(l).copied().unwrap_or(0.0) * g, c.get(r).copied().unwrap_or(0.0) * g]).collect();
            if let Some(w) = &p.escritor {
                w.enviar(nuevos.iter().flat_map(|f| [f[0], f[1]]).collect());
                lento |= w.pendientes.load(Relaxed) > m.sample_rate as usize * 2 * 4;
            }
            p.frames.extend_from_slice(&nuevos);
            while p.contados + BLOQUE <= p.frames.len() {
                let (mn, mx) = p.frames[p.contados..p.contados + BLOQUE].iter().fold((f32::MAX, f32::MIN), |(a, b), f| {
                    // El canal más fuerte, como la región ya grabada (promediados, un micrófono en un
                    // solo canal se veía a la mitad).
                    (a.min(f[0].min(f[1])), b.max(f[0].max(f[1])))
                });
                p.picos.push((mn, mx));
                p.contados += BLOQUE;
            }
        }
        self.disco_lento |= lento;
        self.resto.drain(..completos);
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
        let sr = m.sample_rate;
        let tomado = std::mem::take(self);
        let (loop_rango, punch) = (tomado.loop_rango, tomado.punch);
        let fundido = if punch.is_some() { (sr as u64 * 3 / 1000).max(1) } else { 0 };
        let minimo = sr as u64 / 4;
        let (mut tomas, mut avisos) = (0, Vec::new());
        if tomado.disco_lento {
            avisos.push("el disco no daba abasto: revisa que la toma esté completa".to_string());
        }
        // Audio: cada pista con lo suyo, en un archivo que ya se escribió mientras grababa.
        for rec in tomado.pistas {
            let escrito = match rec.escritor {
                Some(w) => match w.cerrar() {
                    Ok(()) => true,
                    Err(e) => {
                        avisos.push(format!("no se pudo terminar de escribir el audio: {e}"));
                        false
                    }
                },
                None => false,
            };
            let Some(pista) = pistas.iter_mut().find(|p| Arc::ptr_eq(&p.params, &rec.params)) else { continue };
            if rec.frames.is_empty() {
                continue;
            }
            if rec.frames.iter().fold(0f32, |x, f| x.max(f[0].abs()).max(f[1].abs())) < 0.001 {
                avisos.push(format!("«{}» grabó casi silencio", pista.nombre));
            }
            // Sin carpeta abierta mientras grababa: se escribe ahora, si ya hay una.
            if !escrito && let Some(dir) = dir {
                let muestras: Vec<f32> = rec.frames.iter().flat_map(|f| [f[0], f[1]]).collect();
                let _ = std::fs::create_dir_all(dir.join(project::AUDIO_DIR));
                if let Err(e) = project::write_wav(&dir.join(&rec.rel), sr, 2, 24, &muestras) {
                    avisos.push(format!("no se pudo escribir el audio: {e}"));
                }
            }
            let n = rec.frames.len() as u64;
            let buf = AudioBuf::new(rec.rel, rec.frames);
            let nuevas: Vec<Clip> = pasadas(n, inicio, lat, loop_rango, punch, minimo)
                .into_iter()
                .map(|p| Clip { offset: p.desde, len: p.largo, fade_in: fundido, fade_out: fundido, ..Clip::audio(buf.clone(), p.inicio) })
                .collect();
            if nuevas.is_empty() {
                continue;
            }
            tomas += nuevas.len();
            colocar_tomas(pista, nuevas, fundido);
        }
        // MIDI: con loop, el cursor vuelve atrás en cada vuelta y ahí empieza otra toma.
        let midi: Vec<(u64, MidiEvent)> = tomado.midi.iter().map(|e| (e.0.saturating_sub(lat_midi), e.1)).collect();
        let (ini_m, fin_m) = (inicio.saturating_sub(lat_midi), fin.saturating_sub(lat_midi));
        for pista in pistas.iter_mut().filter(|p| p.tipo == TipoPista::Instrumento && p.params.arm.load(Relaxed)) {
            let puerto = puerto_de(pista);
            let suyos: Vec<(u64, MidiEvent)> = midi
                .iter()
                .zip(tomado.origen.iter().chain(std::iter::repeat(&255)))
                .filter(|(_, o)| **o == 255 || puerto.is_none_or(|p| p == **o))
                .map(|(e, _)| *e)
                .collect();
            let mut vueltas: Vec<Vec<(u64, MidiEvent)>> = vec![vec![]];
            let mut antes = 0u64;
            for e in suyos {
                if loop_rango.is_some() && e.0 + 1 < antes {
                    vueltas.push(vec![]);
                }
                antes = e.0;
                vueltas.last_mut().unwrap().push(e);
            }
            // Las pistas MIDI y de instrumento no usan tomas: las vueltas del loop se juntan en una
            // sola pasada, ordenada en el tiempo.
            if vueltas.len() > 1 {
                let mut todas: Vec<(u64, MidiEvent)> = vueltas.concat();
                todas.sort_by_key(|e| e.0);
                vueltas = vec![todas];
            }
            let juntadas = loop_rango.is_some();
            let n_vueltas = vueltas.len();
            let mut nuevas: Vec<Clip> = vec![];
            for (k, ev) in vueltas.into_iter().enumerate() {
                let desde = match (k, loop_rango) {
                    (0, Some((li, _))) if juntadas => ini_m.min(li),
                    (0, _) | (_, None) => ini_m,
                    (_, Some((li, _))) => li,
                };
                let hasta = match loop_rango {
                    Some((_, lf)) if juntadas => lf.max(desde + 1),
                    Some((_, lf)) if k + 1 < n_vueltas || fin_m < desde => lf,
                    _ => fin_m,
                };
                let mut notas = notas_de(&ev, desde, hasta.max(desde + 1));
                let (mut a, mut b) = (desde, hasta.max(desde + 1));
                if let Some((pi, pf)) = punch {
                    notas.retain(|n| (pi..pf).contains(&(desde + n.start)));
                    notas.iter_mut().for_each(|n| n.start = desde + n.start - pi.max(desde));
                    (a, b) = (pi.max(desde), pf.min(b).max(pi.max(desde) + 1));
                }
                let controles = if punch.is_none() { controles_de(&ev, desde, hasta.max(desde + 1)) } else { vec![] };
                if !notas.is_empty() || !controles.is_empty() {
                    let mut c = Clip::new(Source::Midi(Arc::new(notas)), a, b - a);
                    c.controles = (!controles.is_empty()).then(|| Arc::new(controles));
                    nuevas.push(c);
                }
            }
            if nuevas.is_empty() {
                continue;
            }
            tomas += nuevas.len();
            if punch.is_some() {
                // Punch: lo grabado reemplaza ese tramo, sin guardar tomas.
                for c in nuevas {
                    vaciar_tramo(pista, c.start, c.end());
                    pista.clips.push(c);
                }
                pista.clips.sort_by_key(|c| c.start);
                continue;
            }
            // Una sola pasada sin punch: las notas se suman a la región donde empezó (overdub).
            let c_nueva = nuevas.pop().unwrap();
            let notas = c_nueva.notes().map(|n| (**n).clone()).unwrap_or_default();
            let (a, fin_c) = (c_nueva.start, c_nueva.end());
            match pista.clips.iter().position(|c| c.notes().is_some() && c.start <= a && a < c.end()) {
                Some(j) => {
                    let c = &mut pista.clips[j];
                    let corrimiento = (a as i64 - c.origin()).max(0) as u64;
                    let mut juntas = c.notes().map(|n| (**n).clone()).unwrap_or_default();
                    juntas.extend(notas.iter().map(|n| Note { start: n.start + corrimiento, ..*n }));
                    c.len = c.len.max(fin_c.saturating_sub(c.start));
                    c.src = Source::Midi(Arc::new(juntas));
                    if let Some(nuevos) = &c_nueva.controles {
                        let mut todos = c.controles.as_deref().cloned().unwrap_or_default();
                        todos.extend(nuevos.iter().map(|x| engine::Control { at: x.at + corrimiento, ..*x }));
                        todos.sort_by_key(|x| x.at);
                        c.controles = Some(Arc::new(todos));
                    }
                }
                None => pista.clips.push(c_nueva),
            }
            pista.clips.sort_by_key(|c| c.start);
        }
        let mut texto = format!("Grabación terminada: {tomas} {} · latencia compensada {:.1} ms", if tomas == 1 { "toma" } else { "tomas" }, lat as f64 * 1000.0 / sr as f64);
        if !avisos.is_empty() {
            texto += &format!(" · {}", avisos.join("; "));
        }
        texto
    }
}

/// «Aplicar a la región»: pasa las notas de la región MIDI `j` por la cadena de efectos MIDI de la
/// pista (encendidos, en orden) y las escribe como notas nuevas; después apaga los efectos, para que no
/// se apliquen dos veces. `muestras_negra`: el tempo. Devuelve cuántas notas quedaron (o `None` si no
/// había nada que hacer).
pub fn aplicar_midi_fx(p: &mut Pista, j: usize, muestras_negra: f64, sr: f64) -> Option<usize> {
    let activos: Vec<engine::midi_fx::MidiFx> = p.midi_fx.iter().filter(|f| !f.bypass.load(Relaxed)).map(|f| f.copia()).collect();
    if activos.is_empty() {
        return None;
    }
    let c = p.clips.get(j)?;
    let notas = c.notes()?.clone();
    let (offset, largo) = (c.offset, c.len);
    // Eventos desde el inicio de la región (solo las notas que se ven en ella).
    let mut ev: Vec<(u64, MidiEvent)> = vec![];
    for n in notas.iter().filter(|n| n.start + n.len > offset && n.start < offset + largo) {
        let a = n.start.saturating_sub(offset);
        ev.push((a, [0x90, n.key, n.vel]));
        ev.push(((n.start + n.len).saturating_sub(offset).min(largo), [0x80, n.key, 0]));
    }
    ev.sort_by_key(|e| (e.0, e.1[0] == 0x90));
    let cadena: Vec<&engine::midi_fx::MidiFx> = activos.iter().collect();
    let fuera = engine::midi_fx::procesar_offline(&cadena, &ev, largo, muestras_negra, sr);
    let nuevas: Vec<Note> = notas_de(&fuera, 0, largo).into_iter().filter(|n| n.start < largo).map(|n| Note { start: n.start + offset, ..n }).collect();
    let cuantas = nuevas.len();
    p.clips[j].src = Source::Midi(Arc::new(nuevas));
    for f in &p.midi_fx {
        f.bypass.store(true, Relaxed);
    }
    Some(cuantas)
}

/// Quita lo que haya en `[a, b)` de la pista (las regiones que lo cruzan quedan recortadas).
pub fn vaciar_tramo(p: &mut Pista, a: u64, b: u64) {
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
    fn toma_midi_en_curso_con_y_sin_loop() {
        // Sin loop: una nota terminada y otra apretada, que llega hasta el cursor.
        let ev = [(100, [0x90, 60, 90]), (150, [0x80, 60, 0]), (180, [0x90, 62, 90])];
        let (a, b, n) = toma_midi(ev.into_iter(), 100, 300, None);
        assert_eq!((a, b), (100, 300));
        assert_eq!(n.iter().map(|x| (x.start, x.len, x.key)).collect::<Vec<_>>(), [(0, 50, 60), (80, 120, 62)]);
        // Con loop 0..400, en la segunda vuelta: se ven las dos vueltas y la región llega al final.
        let ev = [(100, [0x90, 60, 90]), (150, [0x80, 60, 0]), (20, [0x90, 64, 90])];
        let (a, b, n) = toma_midi(ev.into_iter(), 100, 60, Some((0, 400)));
        assert_eq!((a, b), (0, 400));
        assert_eq!(n.iter().map(|x| (x.start, x.len, x.key)).collect::<Vec<_>>(), [(100, 50, 60), (20, 40, 64)]);
        // Dio la vuelta y todavía no se tocó nada nuevo: la región ya llega al final.
        let ev = [(100_000, [0x90, 60, 90]), (150_000, [0x80, 60, 0])];
        let (a, b, n) = toma_midi(ev.into_iter(), 100, 200, Some((0, 400_000)));
        assert_eq!((a, b, n.len(), n[0].start), (0, 400_000, 1, 100_000));
    }

    #[test]
    fn tempo_de_negras() {
        // Negras a 100 bpm (0,6 s), con un poco de imprecisión.
        let notas: Vec<f64> = (0..12).map(|k| k as f64 * 0.6 + if k % 3 == 0 { 0.01 } else { -0.008 }).collect();
        let bpm = tempo_de(&notas).unwrap();
        assert!((bpm - 100.0).abs() <= 1.0 || (bpm - 150.0).abs() <= 1.0, "{bpm}");
        assert_eq!(tempo_de(&[0.0, 0.3]), None);
    }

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

#[cfg(test)]
mod pruebas_tomas {
    use super::*;

    #[test]
    fn sin_loop_una_pasada_corrida_la_latencia() {
        let v = pasadas(10_000, 1_000, 200, None, None, 0);
        assert_eq!(v, vec![Pasada { desde: 0, inicio: 800, largo: 10_000 }]);
        // Empezando antes de la latencia: lo de antes del principio no cuenta.
        let v = pasadas(1_000, 100, 300, None, None, 0);
        assert_eq!(v, vec![Pasada { desde: 200, inicio: 0, largo: 800 }]);
    }

    #[test]
    fn en_loop_cada_vuelta_es_una_pasada() {
        // Loop de 1000 a 2000, empieza en 1000, sin latencia: tres vueltas y un pedacito.
        let v = pasadas(3_050, 1_000, 0, Some((1_000, 2_000)), None, 100);
        assert_eq!(v, vec![Pasada { desde: 0, inicio: 1_000, largo: 1_000 }, Pasada { desde: 1_000, inicio: 1_000, largo: 1_000 }, Pasada { desde: 2_000, inicio: 1_000, largo: 1_000 }]);
        // Con latencia, cada vuelta toma lo que llegó un poco después.
        let v = pasadas(2_100, 1_000, 100, Some((1_000, 2_000)), None, 0);
        assert_eq!(v[1], Pasada { desde: 1_100, inicio: 1_000, largo: 1_000 });
    }

    #[test]
    fn el_punch_recorta_al_rango() {
        let v = pasadas(10_000, 0, 0, None, Some((3_000, 5_000)), 0);
        assert_eq!(v, vec![Pasada { desde: 3_000, inicio: 3_000, largo: 2_000 }]);
        // Tres vueltas de loop, cada una recortada al punch.
        let v = pasadas(3_000, 1_000, 0, Some((1_000, 2_000)), Some((1_200, 1_500)), 0);
        assert_eq!(v.len(), 3);
        assert!(v.iter().all(|p| p.inicio == 1_200 && p.largo == 300));
    }

    #[test]
    fn grabar_encima_guarda_lo_de_antes_como_toma() {
        let buf = AudioBuf::new("a".into(), vec![[0.1; 2]; 10_000]);
        let mut p = Pista::nueva("Voz".into(), 0, TipoPista::Audio, vec![Clip::audio(buf.clone(), 0)]);
        let nueva = Clip { len: 2_000, ..Clip::audio(buf.clone(), 3_000) };
        colocar_tomas(&mut p, vec![nueva], 100);
        assert_eq!(p.tomas.len(), 2, "lo de antes y la nueva");
        let tramos: Vec<(u64, u64)> = p.clips.iter().map(|c| (c.start, c.end())).collect();
        assert_eq!(tramos, vec![(0, 3_000), (3_000, 5_000), (5_000, 10_000)]);
        assert_eq!((p.clips[0].fade_out, p.clips[2].fade_in), (100, 100));
        // Grabar en un lugar vacío no guarda tomas.
        let mut q = Pista::nueva("Bajo".into(), 0, TipoPista::Audio, vec![]);
        colocar_tomas(&mut q, vec![Clip::audio(buf, 0)], 0);
        assert!(q.tomas.is_empty());
        assert_eq!(q.clips.len(), 1);
    }

    #[test]
    fn el_wav_se_escribe_mientras_se_graba() {
        let dir = std::env::temp_dir().join(format!("quantum-escritor-{}", std::process::id()));
        let ruta = dir.join("toma.wav");
        let w = Escritor::abrir(&ruta, 48_000).unwrap();
        for _ in 0..10 {
            w.enviar(vec![0.25; 4_800 * 2]);
        }
        w.cerrar().unwrap();
        let leido = engine::decode(&ruta, 48_000).unwrap();
        assert_eq!(leido.len(), 48_000);
        assert!((leido[100][0] - 0.25).abs() < 1e-3);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn aplicar_el_arpegiador_a_la_region() {
        let mut p = Pista::nueva("Teclas".into(), 0, TipoPista::Instrumento, vec![]);
        // Un acorde de dos notas durante 4 negras (1000 muestras por negra).
        p.clips.push(Clip::new(Source::Midi(Arc::new(vec![Note::new(0, 4000, 60, 100), Note::new(0, 4000, 64, 100)])), 0, 4000));
        let arp = engine::midi_fx::MidiFx::new(engine::midi_fx::TipoMidiFx::Arpegiador);
        arp.params[1].set(0.0);
        p.midi_fx.push(Arc::new(arp));
        assert_eq!(aplicar_midi_fx(&mut p, 0, 1000.0, 48_000.0), Some(4));
        let n = p.clips[0].notes().unwrap();
        assert_eq!(n.iter().map(|n| (n.start, n.key)).collect::<Vec<_>>(), vec![(0, 60), (1000, 64), (2000, 60), (3000, 64)]);
        assert!(p.midi_fx[0].bypass.load(Relaxed), "queda apagado para no aplicarse dos veces");
    }
}
