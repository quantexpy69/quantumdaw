//! Dispositivos: en Linux, nodos de audio de PipeWire (vía `pw-dump`); en Windows (WASAPI) y macOS
//! (CoreAudio), los dispositivos del sistema vía cpal. Puertos MIDI con midir en todos los sistemas.
use crate::MidiEvent;
use std::sync::{Arc, Mutex};

#[derive(Clone, PartialEq)]
pub struct DeviceInfo {
    /// Nombre del nodo de PipeWire (se usa para enrutar el audio).
    pub id: String,
    pub name: String,
    /// "USB", "Bluetooth", "Integrado", "HDMI" o "Virtual".
    pub kind: &'static str,
    pub input: bool,
}

/// Salidas y entradas de audio del sistema (Windows y macOS): el id es el de cpal.
#[cfg(not(target_os = "linux"))]
pub fn audio_devices() -> Vec<DeviceInfo> {
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    let lista = |input: bool| -> Vec<DeviceInfo> {
        let devs = if input { host.input_devices().map(|d| d.collect::<Vec<_>>()) } else { host.output_devices().map(|d| d.collect::<Vec<_>>()) };
        devs.unwrap_or_default()
            .into_iter()
            .filter_map(|d| {
                let id = d.id().ok()?.to_string();
                let name = d.description().ok().map_or_else(|| id.clone(), |n| n.name().to_string());
                let low = name.to_lowercase();
                let kind = match () {
                    _ if low.contains("bluetooth") || low.contains("airpods") => "Bluetooth",
                    _ if low.contains("hdmi") || low.contains("displayport") => "HDMI",
                    _ if low.contains("usb") => "USB",
                    _ => "Integrado",
                };
                Some(DeviceInfo { id, name, kind, input })
            })
            .collect()
    };
    let mut devices = lista(false);
    devices.extend(lista(true));
    devices
}

/// Salidas y entradas de audio reales del sistema, USB primero y HDMI al final.
#[cfg(target_os = "linux")]
pub fn audio_devices() -> Vec<DeviceInfo> {
    let Ok(out) = std::process::Command::new("pw-dump").output() else {
        return vec![];
    };
    let Ok(serde_json::Value::Array(objs)) = serde_json::from_slice(&out.stdout) else {
        return vec![];
    };
    let mut devices: Vec<DeviceInfo> = objs
        .iter()
        .filter(|o| o["type"] == "PipeWire:Interface:Node")
        .filter_map(|o| {
            let p = &o["info"]["props"];
            let input = match p["media.class"].as_str()? {
                "Audio/Sink" => false,
                "Audio/Source" => true,
                _ => return None,
            };
            let id = p["node.name"].as_str()?.to_string();
            let name = p["node.description"].as_str().unwrap_or(&id).to_string();
            let bus = p["device.bus"].as_str().unwrap_or("");
            let kind = match () {
                _ if id.starts_with("bluez") || bus == "bluetooth" => "Bluetooth",
                _ if id.contains("hdmi") || name.contains("HDMI") || name.contains("DisplayPort") => "HDMI",
                _ if bus == "usb" || id.contains(".usb-") => "USB",
                _ if bus == "pci" => "Integrado",
                _ => "Virtual",
            };
            Some(DeviceInfo { id, name, kind, input })
        })
        .collect();
    devices.sort_by_key(|d| (["USB", "Bluetooth", "Integrado", "Virtual", "HDMI"].iter().position(|k| *k == d.kind), d.name.clone()));
    devices
}

/// Tamaño de bloque que PipeWire impone a todos los programas (`clock.force-quantum`), si lo hay.
/// Lo fijan herramientas como Ubuntu Studio Audio Configuration; con él, el búfer elegido en QUANTUM
/// no puede ser más chico.
#[cfg(target_os = "linux")]
pub fn bloque_forzado() -> Option<u32> {
    let out = std::process::Command::new("pw-metadata").args(["-n", "settings"]).output().ok()?;
    leer_forzado(&String::from_utf8_lossy(&out.stdout))
}

/// `clock.force-quantum` de la salida de `pw-metadata -n settings` (0 = no forzado).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn leer_forzado(texto: &str) -> Option<u32> {
    let linea = texto.lines().find(|l| l.contains("'clock.force-quantum'"))?;
    let valor: u32 = linea.split("value:'").nth(1)?.split('\'').next()?.parse().ok()?;
    (valor > 0).then_some(valor)
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn bloque_forzado_de_pipewire() {
        let con = "Found \"settings\" metadata 32\nupdate: id:0 key:'clock.quantum' value:'1024' type:''\nupdate: id:0 key:'clock.force-quantum' value:'1024' type:''\n";
        assert_eq!(super::leer_forzado(con), Some(1024));
        assert_eq!(super::leer_forzado("update: id:0 key:'clock.force-quantum' value:'0' type:''"), None);
        assert_eq!(super::leer_forzado("update: id:0 key:'clock.quantum' value:'256' type:''"), None);
    }
}

#[cfg(not(target_os = "linux"))]
pub fn bloque_forzado() -> Option<u32> {
    None
}

pub type MidiConnections = Vec<midir::MidiInputConnection<()>>;

/// Puertos de entrada MIDI (teclados y controladores USB), sin el puerto "Midi Through".
pub fn midi_ports() -> Vec<String> {
    let Ok(m) = midir::MidiInput::new("Quantum DAW") else {
        return vec![];
    };
    m.ports().iter().filter_map(|p| m.port_name(p).ok()).filter(|n| !n.contains("Midi Through") && !es_propio(n)).collect()
}

/// ¿Es un puerto del propio QUANTUM (su salida MIDI)? No se escucha: lo que manda volvería a
/// entrar y se repetiría sin fin.
fn es_propio(nombre: &str) -> bool {
    nombre.starts_with("Quantum DAW")
}

/// Conecta los puertos MIDI (todos si `only` está vacío, ninguno si es "-") y reenvía notas y controles al motor.
/// Notas MIDI con la hora exacta en que llegaron (teclados externos y el teclado del PC), para
/// transcribir sin depender del tamaño del bloque de audio. Guarda las últimas 4096.
static LLEGADAS: std::sync::Mutex<std::collections::VecDeque<(std::time::Instant, MidiEvent)>> = std::sync::Mutex::new(std::collections::VecDeque::new());

pub fn registrar_llegada(e: MidiEvent) {
    if let Ok(mut l) = LLEGADAS.lock() {
        if l.len() >= 4096 {
            l.pop_front();
        }
        l.push_back((std::time::Instant::now(), e));
    }
}

/// Notas llegadas desde `t`: (segundos desde `t`, evento).
pub fn llegadas_desde(t: std::time::Instant) -> Vec<(f64, MidiEvent)> {
    LLEGADAS.lock().map(|l| l.iter().filter(|x| x.0 >= t).map(|x| ((x.0 - t).as_secs_f64(), x.1)).collect()).unwrap_or_default()
}

/// Controles (CC) del teclado: la app los lee para el MIDI Learn y para mover lo que tienen asignado.
static CONTROLES: Mutex<std::collections::VecDeque<MidiEvent>> = Mutex::new(std::collections::VecDeque::new());
/// Números de control asignados en la app (un bit por CC): esos no llegan a los instrumentos.
static TOMADOS: [std::sync::atomic::AtomicU64; 2] = [const { std::sync::atomic::AtomicU64::new(0) }; 2];
/// Avisa a la interfaz que llegó un control (para que se redibuje aunque esté quieta).
static AVISO: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> = std::sync::OnceLock::new();

pub fn al_llegar_control(f: impl Fn() + Send + Sync + 'static) {
    let _ = AVISO.set(Box::new(f));
}

/// Marca qué controles maneja la app; los demás siguen yendo a los instrumentos.
pub fn tomar_controles(ccs: impl IntoIterator<Item = u8>) {
    let mut bits = [0u64; 2];
    ccs.into_iter().for_each(|c| bits[(c as usize >> 6) & 1] |= 1 << (c & 63));
    TOMADOS.iter().zip(bits).for_each(|(t, b)| t.store(b, std::sync::atomic::Ordering::Relaxed));
}

fn tomado(cc: u8) -> bool {
    TOMADOS[(cc as usize >> 6) & 1].load(std::sync::atomic::Ordering::Relaxed) & (1 << (cc & 63)) != 0
}

/// Controles llegados desde la última llamada (los últimos 256 como mucho).
pub fn controles() -> Vec<MidiEvent> {
    CONTROLES.lock().map(|mut c| c.drain(..).collect()).unwrap_or_default()
}

/// Un control del teclado: lo anota para la app y dice si queda en ella (no va a los instrumentos).
fn control(e: MidiEvent) -> bool {
    if let Ok(mut c) = CONTROLES.lock() {
        if c.len() >= 256 {
            c.pop_front();
        }
        c.push_back(e);
    }
    if let Some(f) = AVISO.get() {
        f();
    }
    tomado(e[1])
}

/// Conecta todos los teclados y controladores MIDI (sin «Midi Through») y reenvía lo que tocan al
/// motor con el número de cada uno (su lugar en la lista devuelta), para que cada pista escuche el
/// suyo. Los controles asignados en la app (MIDI Learn) se quedan en ella, como en `connect_midi`.
pub fn conectar_midi_puertos(tx: Arc<Mutex<rtrb::Producer<(MidiEvent, u8)>>>) -> (MidiConnections, Vec<String>) {
    conectar_midi_puertos_menos(tx, &[])
}

/// Curva de fuerza de los teclados: 0 normal, 1 más sensible, 2 muy sensible, 3 fija (100).
/// Algunos teclados (o su curva «pesada») mandan fuerzas de 1 a 20 al tocar normal y casi no suenan.
static CURVA_FUERZA: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn poner_curva_fuerza(c: u8) {
    CURVA_FUERZA.store(c.min(3), std::sync::atomic::Ordering::Relaxed);
}

/// La fuerza de una nota del teclado después de la curva elegida.
pub fn aplicar_curva_fuerza(v: u8) -> u8 {
    if v == 0 {
        return 0;
    }
    let x = v.min(127) as f32 / 127.0;
    let y = match CURVA_FUERZA.load(std::sync::atomic::Ordering::Relaxed) {
        1 => x.powf(0.5),
        2 => x.powf(0.3),
        3 => return 100,
        _ => return v,
    };
    (y * 127.0).round().clamp(1.0, 127.0) as u8
}

/// Cuándo llegó lo último de cada puerto (milisegundos desde que arrancó QUANTUM; 0 = nunca).
static ULTIMA_POR_PUERTO: [std::sync::atomic::AtomicU64; 256] = [const { std::sync::atomic::AtomicU64::new(0) }; 256];
static ARRANQUE: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn ms_desde_arranque() -> u64 {
    ARRANQUE.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

/// Hace cuántos segundos llegó algo del puerto `k` (de la última conexión), o `None` si nunca.
pub fn actividad_midi(k: usize) -> Option<f64> {
    let t = ULTIMA_POR_PUERTO.get(k)?.load(std::sync::atomic::Ordering::Relaxed);
    (t > 0).then(|| (ms_desde_arranque().saturating_sub(t)) as f64 / 1000.0)
}

/// Como [`conectar_midi_puertos`], sin los puertos cuyo nombre está en `apagados`.
pub fn conectar_midi_puertos_menos(tx: Arc<Mutex<rtrb::Producer<(MidiEvent, u8)>>>, apagados: &[String]) -> (MidiConnections, Vec<String>) {
    let Ok(probe) = midir::MidiInput::new("Quantum DAW") else {
        return (vec![], vec![]);
    };
    let _ = ms_desde_arranque();
    for a in ULTIMA_POR_PUERTO.iter() {
        a.store(0, std::sync::atomic::Ordering::Relaxed);
    }
    let mut nombres = Vec::new();
    let mut conexiones = Vec::new();
    for port in probe.ports() {
        let Ok(nombre) = probe.port_name(&port) else { continue };
        if nombre.contains("Midi Through") || es_propio(&nombre) || nombres.len() >= 254 || apagados.iter().any(|a| *a == nombre) {
            continue;
        }
        let k = nombres.len() as u8;
        let tx = tx.clone();
        let reenviar = move |_: u64, msg: &[u8], _: &mut ()| {
            ULTIMA_POR_PUERTO[k as usize].store(ms_desde_arranque(), std::sync::atomic::Ordering::Relaxed);
            if msg.len() == 3 && matches!(msg[0] & 0xF0, 0x80 | 0x90 | 0xB0 | 0xE0) {
                let mut e = [msg[0], msg[1], msg[2]];
                if e[0] & 0xF0 == 0xB0 && control(e) {
                    return;
                }
                if e[0] & 0xF0 == 0x90 {
                    e[2] = aplicar_curva_fuerza(e[2]);
                }
                registrar_llegada(e);
                if let Ok(mut tx) = tx.lock() {
                    let _ = tx.push((e, k));
                }
            }
        };
        if let Some(c) = midir::MidiInput::new("Quantum DAW").ok().and_then(|m| m.connect(&port, "entrada", reenviar, ()).ok()) {
            conexiones.push(c);
            nombres.push(nombre);
        }
    }
    (conexiones, nombres)
}

pub fn connect_midi(only: &str, tx: Arc<Mutex<rtrb::Producer<MidiEvent>>>) -> MidiConnections {
    let Ok(probe) = midir::MidiInput::new("Quantum DAW") else {
        return vec![];
    };
    let ports = probe.ports();
    ports
        .iter()
        .filter_map(|port| {
            let name = probe.port_name(port).ok()?;
            if only == "-" || name.contains("Midi Through") || es_propio(&name) || (!only.is_empty() && name != only) {
                return None;
            }
            let tx = tx.clone();
            let forward = move |_: u64, msg: &[u8], _: &mut ()| {
                // Notas, controles y rueda de tono (pitch bend).
                if msg.len() == 3 && matches!(msg[0] & 0xF0, 0x80 | 0x90 | 0xB0 | 0xE0) {
                    let e = [msg[0], msg[1], msg[2]];
                    if e[0] & 0xF0 == 0xB0 && control(e) {
                        return;
                    }
                    registrar_llegada(e);
                    if let Ok(mut tx) = tx.lock() {
                        let _ = tx.push([msg[0], msg[1], msg[2]]);
                    }
                }
            };
            midir::MidiInput::new("Quantum DAW").ok()?.connect(port, "entrada", forward, ()).ok()
        })
        .collect()
}

/// Nanosegundos desde que arrancó QUANTUM hasta `t` (reloj común del audio y de las salidas MIDI).
pub fn ns_de(t: std::time::Instant) -> u64 {
    let base = *ARRANQUE.get_or_init(std::time::Instant::now);
    t.checked_duration_since(base).map_or(0, |d| d.as_nanos() as u64)
}

/// Una salida MIDI externa abierta: el hilo de audio deja los mensajes en una cola (sin esperar),
/// cada uno con la hora a la que tiene que salir, y un hilo propio los manda a esa hora. Al soltar
/// la última `SalidaAbierta`, el hilo cierra el puerto.
pub struct SalidaMidi {
    cola: Mutex<rtrb::Producer<(MidiEvent, u64)>>,
    /// Si el transporte estaba sonando en el bloque anterior (para soltar todo al parar).
    sonando: std::sync::atomic::AtomicBool,
    cerrar: std::sync::atomic::AtomicBool,
    pub nombre: String,
}

impl SalidaMidi {
    /// Desde el hilo de audio: deja los eventos (con su lugar en el bloque) para mandar a la hora
    /// `base_ns` (la del primer frame del bloque) más su lugar y `retardo_ns`. Cuando el transporte
    /// para, suelta todo (pedal y CC 123 en los 16 canales).
    pub fn mandar(&self, eventos: impl Iterator<Item = (usize, MidiEvent)>, reproduciendo: bool, base_ns: u64, sr: f64, retardo_ns: i64) {
        let Ok(mut cola) = self.cola.try_lock() else { return };
        let hora = |at: usize| (base_ns as i64 + (at as f64 * 1e9 / sr.max(1.0)) as i64 + retardo_ns).max(0) as u64;
        for (at, e) in eventos {
            let _ = cola.push((e, hora(at)));
        }
        let antes = self.sonando.swap(reproduciendo, std::sync::atomic::Ordering::Relaxed);
        if antes && !reproduciendo {
            for c in 0..16u8 {
                let _ = cola.push(([0xB0 | c, 64, 0], hora(0)));
                let _ = cola.push(([0xB0 | c, 123, 0], hora(0)));
            }
        }
    }

    /// Desde el hilo de audio: mensajes de sistema (reloj, inicio, parada, posición) a su hora.
    pub fn mandar_sistema(&self, e: MidiEvent, hora_ns: u64) {
        if let Ok(mut cola) = self.cola.try_lock() {
            let _ = cola.push((e, hora_ns));
        }
    }
}

/// Largo de un mensaje según su byte de estado.
fn largo_mensaje(s: u8) -> usize {
    match s {
        0xF8..=0xFF | 0xF6 => 1,
        0xF1 | 0xF3 => 2,
        0xF2 => 3,
        _ => match s & 0xF0 {
            0xC0 | 0xD0 => 2,
            _ => 3,
        },
    }
}

/// La salida abierta (mientras se tenga, el puerto queda conectado).
pub struct SalidaAbierta(pub Arc<SalidaMidi>);

impl Drop for SalidaAbierta {
    fn drop(&mut self) {
        self.0.cerrar.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Los puertos MIDI de salida del sistema (aparatos, sintetizadores, otros programas).
pub fn midi_salidas() -> Vec<String> {
    let Ok(m) = midir::MidiOutput::new("Quantum DAW") else {
        return vec![];
    };
    m.ports().iter().filter_map(|p| m.port_name(p).ok()).filter(|n| !n.contains("Midi Through") && !n.starts_with("Quantum DAW")).collect()
}

/// Abre la salida MIDI `nombre` (el nombre de `midi_salidas`).
pub fn abrir_salida_midi(nombre: &str) -> Option<SalidaAbierta> {
    let m = midir::MidiOutput::new("Quantum DAW").ok()?;
    let puerto = m.ports().into_iter().find(|p| m.port_name(p).is_ok_and(|n| n == nombre))?;
    let mut con = m.connect(&puerto, "salida").ok()?;
    let (tx, mut rx) = rtrb::RingBuffer::new(8192);
    let s = Arc::new(SalidaMidi { cola: Mutex::new(tx), sonando: false.into(), cerrar: false.into(), nombre: nombre.to_string() });
    let hilo = s.clone();
    std::thread::Builder::new()
        .name("salida MIDI".into())
        .spawn(move || {
            // Lo que espera su hora, en orden de llegada (el orden se respeta entre iguales).
            let mut espera: std::collections::VecDeque<(MidiEvent, u64)> = std::collections::VecDeque::new();
            loop {
                while let Ok(x) = rx.pop() {
                    let i = espera.iter().rposition(|y| y.1 <= x.1).map_or(0, |i| i + 1);
                    espera.insert(i, x);
                }
                let ahora = ns_de(std::time::Instant::now());
                while espera.front().is_some_and(|x| x.1 <= ahora) {
                    let (e, _) = espera.pop_front().unwrap();
                    let _ = con.send(&e[..largo_mensaje(e[0])]);
                }
                if hilo.cerrar.load(std::sync::atomic::Ordering::Relaxed) {
                    for (e, _) in espera.drain(..) {
                        let _ = con.send(&e[..largo_mensaje(e[0])]);
                    }
                    for c in 0..16u8 {
                        let _ = con.send(&[0xB0 | c, 123, 0]);
                    }
                    break;
                }
                // Hasta el próximo evento, de a medio milisegundo como mucho.
                let falta = espera.front().map_or(500_000, |x| x.1.saturating_sub(ahora).min(500_000));
                std::thread::sleep(std::time::Duration::from_nanos(falta.max(100_000)));
            }
        })
        .ok()?;
    Some(SalidaAbierta(s))
}
