//! Medición de la carga del motor con una canción pesada que se arma sola (sin tarjeta de sonido).
//!
//! 64 pistas de audio y 32 de instrumento, cada una con EQ, compresor y reverb y un envío a uno de
//! 8 buses (reverb y delay), más una cadena de master (EQ, compresor y limitador). Se procesa como
//! en vivo, bloque a bloque, con 1, 2, 4 y 8 núcleos y búferes de 64, 128 y 256, y se informa la
//! carga (tiempo de proceso sobre lo que dura el bloque) promedio, p99 y pico, los bloques que
//! llegaron tarde y el reparto del trabajo entre los hilos.
//!
//! Opciones:
//! - `--realista`: una canción más habitual (48 pistas de audio y 16 de instrumento con EQ y
//!   compresor, 4 buses con reverb y delay, y el mismo master).
//! - `--en-vivo`: cada bloque espera su turno como lo pediría la tarjeta (a ritmo real), así los
//!   hilos se duermen entre bloques y se mide también lo que tardan en despertar. «Cortes» cuenta
//!   los bloques que terminaron después de que la tarjeta ya necesitaba el siguiente (con un solo
//!   búfer de margen, como un xrun). Tarda lo que dura la prueba, por cada combinación.
//!
//! ```text
//! cargo run --release -p engine --example carga -- [opciones] [segundos] [núcleos,…] [búferes,…]
//! cargo run --release -p engine --example carga -- 20 1,2,4,8 64,128,256
//! cargo run --release -p engine --example carga -- --realista --en-vivo 600 8 128
//! ```

use engine::{Fx, FxKind, Synth};
use engine::{AudioBuf, Clip, Engine, Live, MidiEvent, Node, Note, Params, Source};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

const SR: u32 = 48_000;

/// Cómo es la canción de prueba.
#[derive(Clone, Copy)]
struct Tipo {
    audio: usize,
    instr: usize,
    buses: usize,
    /// Reverb en cada pista (además de EQ y compresor).
    reverb_por_pista: bool,
}

/// La pesada: reverb en cada una de 96 pistas (más de lo que se usa en una mezcla real).
const PESADA: Tipo = Tipo { audio: 64, instr: 32, buses: 8, reverb_por_pista: true };
/// La habitual: EQ y compresor por pista, y las reverbs en los buses.
const REALISTA: Tipo = Tipo { audio: 48, instr: 16, buses: 4, reverb_por_pista: false };

/// Un audio de prueba: unos tonos con ruido, para que los efectos trabajen como con música.
fn audio_de_prueba(segundos: usize) -> Arc<AudioBuf> {
    let mut semilla = 0x2545_f491_u32;
    let frames = (0..SR as usize * segundos)
        .map(|i| {
            semilla ^= semilla << 13;
            semilla ^= semilla >> 17;
            semilla ^= semilla << 5;
            let ruido = (semilla as f32 / u32::MAX as f32 - 0.5) * 0.1;
            let t = i as f32 / SR as f32;
            let s = 0.3 * (t * 110.0 * std::f32::consts::TAU).sin() + 0.2 * (t * 331.0 * std::f32::consts::TAU).sin() + ruido;
            [s, s * 0.9]
        })
        .collect();
    AudioBuf::new("prueba".into(), frames)
}

/// Acordes de cuatro notas en cada negra (a 120 BPM), durante `segundos`.
fn notas_de_prueba(segundos: usize) -> Arc<Vec<Note>> {
    let negra = SR as u64 / 2;
    let n = segundos as u64 * 2;
    Arc::new((0..n).flat_map(|k| [48u8, 55, 60, 64].map(|nota| Note::new(k * negra, negra - 2_000, nota + (k % 5) as u8, 96))).collect())
}

fn efectos(tipos: &[FxKind]) -> Vec<Arc<Fx>> {
    tipos.iter().map(|&t| Arc::new(Fx::new(t, SR))).collect()
}

fn nodo(clips: Vec<Clip>, fx: Vec<Arc<Fx>>, synth: Option<Arc<Synth>>, sends: Vec<(usize, f32)>, bus: bool) -> Node {
    Node {
        params: Arc::new(Params::default()),
        clips,
        fx,
        synth,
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
    }
}

/// El grafo de la canción: primero las pistas y al final los buses (los destinos van después).
fn cancion(tipo: Tipo, segundos: usize) -> Vec<Node> {
    let audio = audio_de_prueba(segundos);
    let notas = notas_de_prueba(segundos);
    let largo = SR as u64 * segundos as u64;
    // CARGA_SIN_REVERB=1: sin la reverb de cada pista (para ver si la memoria limita el reparto).
    let reverb = tipo.reverb_por_pista && std::env::var_os("CARGA_SIN_REVERB").is_none();
    let cadena: &[FxKind] = if reverb { &[FxKind::Eq, FxKind::Compressor, FxKind::Reverb] } else { &[FxKind::Eq, FxKind::Compressor] };
    let primer_bus = tipo.audio + tipo.instr;
    let mut g = vec![];
    for k in 0..tipo.audio {
        g.push(nodo(vec![Clip::audio(audio.clone(), 0)], efectos(cadena), None, vec![(primer_bus + k % tipo.buses, 0.3)], false));
    }
    for k in 0..tipo.instr {
        let clip = Clip::new(Source::Midi(notas.clone()), 0, largo);
        g.push(nodo(vec![clip], efectos(cadena), Some(Arc::new(Synth::default())), vec![(primer_bus + k % tipo.buses, 0.3)], false));
    }
    for _ in 0..tipo.buses {
        g.push(nodo(vec![], efectos(&[FxKind::Reverb, FxKind::Delay]), None, vec![], true));
    }
    g
}

struct Resultado {
    promedio: f64,
    p99: f64,
    pico: f64,
    tarde: usize,
    bloques: usize,
    /// Trabajo del hilo que más trabajó sobre el promedio de los hilos (1.0 = parejo).
    desbalance: Option<f64>,
    /// Parte del tiempo de cada bloque fuera del paso en paralelo (mezcla, master, lo que va en un hilo).
    en_serie: f64,
    /// En vivo: bloques entregados después de que la tarjeta ya necesitaba el siguiente.
    cortes: Option<usize>,
}

/// Espera hasta `hasta`: duerme casi todo y gira el último medio milisegundo (dormir sola se pasa).
fn esperar(hasta: Instant) {
    let ahora = Instant::now();
    if hasta > ahora + Duration::from_micros(500) {
        std::thread::sleep(hasta - ahora - Duration::from_micros(500));
    }
    while Instant::now() < hasta {
        std::hint::spin_loop();
    }
}

fn medir(tipo: Tipo, nucleos: usize, bufer: usize, segundos: usize, en_vivo: bool) -> Resultado {
    let motor = Engine::sin_dispositivo(SR, nucleos);
    motor.multinucleo.store(nucleos > 1, Relaxed);
    motor.graph.store(Arc::new(cancion(tipo, segundos)));
    motor.master_fx.store(Arc::new(efectos(&[FxKind::Eq, FxKind::Compressor, FxKind::Limiter])));
    let midi: [MidiEvent; 0] = [];
    let live = || Live { audio: &[], midi: &midi, origen: &[] };
    let mut out = vec![[0f32; 2]; bufer];
    let dura = bufer as f64 / SR as f64;
    let total = SR as usize * segundos / bufer;
    // Calentar: el primer segundo no cuenta (cachés, hilos que despiertan, colas de las reverbs).
    let calentar = (SR as usize / bufer).min(total / 4);
    let mut cargas = Vec::with_capacity(total);
    let mut reloj_total = 0f64;
    let paso = Duration::from_secs_f64(dura);
    let mut cortes = 0;
    // En vivo, la tarjeta pide el bloque b en `t0 + b·paso` y lo necesita listo un bloque después.
    let mut t0 = Instant::now();
    for b in 0..total {
        if b == calentar {
            motor.medir_hilos.store(true, Relaxed);
        }
        if en_vivo {
            let turno = t0 + paso * b as u32;
            esperar(turno);
            // Si un bloque se atrasó, la tarjeta no espera: el reloj sigue y se cuenta el corte.
        }
        let inicio = Instant::now();
        motor.render(&mut out, (b * bufer) as u64, true, false, live(), None);
        let fin = Instant::now();
        if en_vivo && fin > t0 + paso * (b as u32 + 1) {
            if b >= calentar {
                cortes += 1;
            }
            // Tras un corte la tarjeta vuelve a pedir desde ahora (no se acumula el atraso).
            t0 = fin - paso * (b as u32 + 1);
        }
        if b >= calentar {
            reloj_total += (fin - inicio).as_secs_f64();
            cargas.push((fin - inicio).as_secs_f64() / dura);
        }
    }
    let tiempos: Vec<u64> = motor.tiempo_hilos.iter().map(|t| t.load(Relaxed)).filter(|&t| t > 0).collect();
    let desbalance = (tiempos.len() >= 2).then(|| {
        let prom = tiempos.iter().sum::<u64>() as f64 / tiempos.len() as f64;
        *tiempos.iter().max().unwrap() as f64 / prom
    });
    let en_serie = 1.0 - motor.tiempo_paralelo.load(Relaxed) as f64 * 1e-9 / reloj_total;
    let promedio = cargas.iter().sum::<f64>() / cargas.len() as f64;
    let tarde = cargas.iter().filter(|&&c| c >= 1.0).count();
    let pico = cargas.iter().copied().fold(0.0, f64::max);
    cargas.sort_by(|a, b| a.total_cmp(b));
    let p99 = cargas[(cargas.len() * 99 / 100).min(cargas.len() - 1)];
    Resultado { promedio, p99, pico, tarde, bloques: cargas.len(), desbalance, en_serie, cortes: en_vivo.then_some(cortes) }
}

fn lista(arg: Option<String>, defecto: &[usize]) -> Vec<usize> {
    arg.map(|a| a.split(',').filter_map(|x| x.trim().parse().ok()).collect()).filter(|v: &Vec<usize>| !v.is_empty()).unwrap_or_else(|| defecto.to_vec())
}

fn main() {
    let opciones: Vec<String> = std::env::args().skip(1).collect();
    let realista = opciones.iter().any(|a| a == "--realista");
    let en_vivo = opciones.iter().any(|a| a == "--en-vivo");
    let tipo = if realista { REALISTA } else { PESADA };
    // En vivo, este hilo hace de hilo de audio: con prioridad de tiempo real si el sistema la da.
    let prioridad = en_vivo && audio_thread_priority::promote_current_thread_to_real_time(128, SR).map(std::mem::forget).is_ok();
    let mut args = opciones.into_iter().filter(|a| !a.starts_with("--"));
    let segundos: usize = args.next().and_then(|a| a.parse().ok()).unwrap_or(20).max(2);
    let nucleos = lista(args.next(), &[1, 2, 4, 8]);
    let bufers = lista(args.next(), &[64, 128, 256]);
    println!(
        "Canción de prueba ({}): {} pistas de audio + {} de instrumento ({}), {} buses (reverb, delay), master (EQ, compresor, limitador). {segundos} s a {} kHz{}; el procesador tiene {} hilos.",
        if realista { "realista" } else { "pesada" },
        tipo.audio,
        tipo.instr,
        if tipo.reverb_por_pista { "EQ, compresor, reverb" } else { "EQ, compresor" },
        tipo.buses,
        SR / 1000,
        match (en_vivo, prioridad) {
            (true, true) => ", en vivo (a ritmo real, con prioridad de tiempo real)",
            (true, false) => ", en vivo (a ritmo real, sin prioridad de tiempo real: el sistema no la dio)",
            _ => ", bloques seguidos",
        },
        std::thread::available_parallelism().map_or(1, |n| n.get())
    );
    println!("{:>7} {:>7} {:>9} {:>9} {:>9} {:>14} {:>11} {:>9} {:>7} {:>7}", "búfer", "núcleos", "carga", "p99", "pico", "bloques tarde", "desbalance", "en serie", "rinde", "cortes");
    for &b in &bufers {
        let mut base = None;
        for &n in &nucleos {
            let r = medir(tipo, n, b, segundos, en_vivo);
            let base = *base.get_or_insert(r.promedio);
            println!(
                "{:>7} {:>7} {:>8.1}% {:>8.1}% {:>8.1}% {:>8} / {:<5} {:>11} {:>8.1}%   ×{:<5.2} {:>6}",
                b,
                n,
                r.promedio * 100.0,
                r.p99 * 100.0,
                r.pico * 100.0,
                r.tarde,
                r.bloques,
                r.desbalance.map_or("—".into(), |d| format!("{d:.2}")),
                if n > 1 { r.en_serie * 100.0 } else { 100.0 },
                base / r.promedio,
                r.cortes.map_or("—".into(), |c| c.to_string())
            );
        }
    }
}
