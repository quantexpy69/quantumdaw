//! Sampler SFZ: reproduce instrumentos reales (guitarras, bajo, batería, cuerdas…) a partir de
//! muestras. Soporta el subconjunto de SFZ que usan las bibliotecas libres: zonas por nota y
//! velocidad, variaciones aleatorias, loops, afinación, ataque y release. También abre las librerías
//! de Decent Sampler (`.dspreset`), traducidas a regiones SFZ (ver `dspreset.rs`).
use crate::{AtomicF32, MidiEvent, decode};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
};

const VOICES: usize = 96;
/// Capas que puede disparar una misma nota (regiones que coinciden en tecla, fuerza y azar).
const CAPAS: usize = 24;

/// Muestra en 16 bits (la mitad de memoria que f32; las bibliotecas pesan cientos de MB).
type Pcm = Arc<Vec<[i16; 2]>>;

#[derive(Clone)]
struct Zone {
    data: Pcm,
    /// Desde qué muestra empieza (`offset`): así las regiones comparten la grabación sin copiarla.
    inicio: usize,
    lokey: u8,
    hikey: u8,
    root: f32,
    lovel: u8,
    hivel: u8,
    lorand: f32,
    hirand: f32,
    looped: Option<(usize, usize)>,
    release: f32,
    /// Ataque en segundos (0 = inmediato).
    attack: f32,
    gain: f32,
    veltrack: f32,
    /// Panorama (-1 izquierda, 1 derecha).
    pan: f32,
    /// Caída hasta el silencio en segundos (0 = el sonido natural de la muestra).
    decay: f32,
    /// Suena entera aunque la nota termine antes (golpes de batería).
    one_shot: bool,
    /// Grupo de corte: una nota de un grupo apaga las voces cuyo `off_by` es ese grupo (hi-hat).
    group: u32,
    off_by: u32,
    /// Segundos que tarda en apagarse al cortarla otra (`off_time`; 0 = casi al instante).
    apagado: f32,
    /// Golpes de la misma tecla que pueden sonar a la vez (`note_polyphony`; 0 = sin límite).
    golpes: u16,
    /// Semitonos por tecla (`pitch_keytrack` / 100; 0 = suena igual en todas las teclas) y afinación
    /// fija en semitonos.
    keytrack: f32,
    afinacion: f32,
    /// Turno (round robin): suena una de cada `turnos` notas, la número `turno` (desde 0).
    turnos: u16,
    turno: u16,
    /// Segundos antes de empezar, a volumen lleno antes de la caída, y nivel donde la caída se queda.
    espera: f32,
    hold: f32,
    sustain: f32,
    /// Ancho estéreo (1 = tal cual, 0 = mono, -1 = lados cambiados).
    ancho: f32,
    filtros: [Option<Corte>; 2],
    /// Curva de velocidad (amp_velcurve_N): ganancia para cada fuerza de golpe, si la hay.
    curva: Option<Arc<[f32; 128]>>,
}

/// Filtro fijo de una región (`fil_type`, `cutoff`, `resonance`).
#[derive(Clone, Copy)]
struct Corte {
    dos_polos: bool,
    /// 0 pasa bajos, 1 pasa altos, 2 pasa banda.
    modo: u8,
    hz: f32,
    q: f32,
    /// Cents por tecla (desde `centro`) y por fuerza.
    keytrack: f32,
    centro: f32,
    veltrack: f32,
}

/// Un `Corte` andando en una voz.
#[derive(Clone, Copy, Default)]
struct Filtro {
    activo: bool,
    dos_polos: bool,
    modo: u8,
    g: f32,
    k: f32,
    s: [[f32; 2]; 2],
}

impl Filtro {
    fn nuevo(c: &Corte, key: u8, vel: u8, sr: f32) -> Self {
        let cents = (key as f32 - c.centro) * c.keytrack + c.veltrack * vel as f32 / 127.0;
        let hz = c.hz * 2f32.powf(cents / 1200.0);
        // Un pasa bajos por encima de lo audible (o un pasa altos por debajo) no hace nada.
        if (c.modo == 0 && hz >= sr * 0.45) || (c.modo == 1 && hz < 5.0) {
            return Self::default();
        }
        let g = (std::f32::consts::PI * hz.clamp(5.0, sr * 0.45) / sr).tan();
        Self { activo: true, dos_polos: c.dos_polos, modo: c.modo, g, k: 1.0 / c.q, s: [[0.0; 2]; 2] }
    }

    fn pasar(&mut self, x: f32, c: usize) -> f32 {
        let (g, s) = (self.g, &mut self.s[c]);
        if !self.dos_polos {
            let v = (x - s[0]) * g / (1.0 + g);
            let lp = v + s[0];
            s[0] = lp + v;
            return if self.modo == 0 { lp } else { x - lp };
        }
        let banda = (s[0] + g * (x - s[1])) / (1.0 + g * (g + self.k));
        let bajo = s[1] + g * banda;
        s[0] = 2.0 * banda - s[0];
        s[1] = 2.0 * bajo - s[1];
        match self.modo {
            0 => bajo,
            1 => x - self.k * banda - bajo,
            _ => self.k * banda,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Voice {
    zone: usize,
    key: u8,
    active: bool,
    releasing: bool,
    pos: f64,
    step: f64,
    gain: f32,
    env: f32,
    rel: f32,
    age: u32,
    /// Ataque propio de la nota: coeficiente por muestra (1 = inmediato).
    att: f32,
    attacking: bool,
    /// Caída por muestra (1 = sin caída) y ganancias de panorama.
    dec: f32,
    lr: [f32; 2],
    ancho: f32,
    /// Muestras que faltan para empezar, y para que empiece la caída (que termina en `sustain`).
    espera: u32,
    hold: u32,
    sustain: f32,
    filtros: [Filtro; 2],
    /// Ya se soltó la tecla, pero el pedal de sustain la mantiene.
    pedal: bool,
}

#[derive(Default)]
struct State {
    voices: Vec<Voice>,
    clock: u32,
    rng: u32,
    next: u64,
    playing: bool,
    /// Ganancia y ataque pedidos para la próxima nota (controladores 16 y 73).
    cc_gain: Option<u8>,
    cc_attack: Option<u8>,
    expresion: crate::expresion::Expresion,
    /// Cuántas notas le tocaron ya a cada zona (para los turnos).
    cuenta: Vec<u16>,
}

fn estado_para(zonas: &[Zone]) -> Mutex<State> {
    Mutex::new(State { rng: 0x9E37_79B9, voices: vec![Voice::default(); VOICES], cuenta: vec![0; zonas.len()], ..Default::default() })
}

/// Un control que la librería ofrece (`label_ccN`) y que cambia lo que suena.
#[derive(Clone, Debug, PartialEq)]
pub struct Mando {
    pub n: u16,
    pub nombre: String,
    /// Dónde lo deja la librería (0 a 127).
    pub defecto: f32,
    /// Si elige entre opciones (qué tambor suena), cada valor con su nombre; vacío: es una perilla.
    pub opciones: Vec<(f32, String)>,
}

/// Valores de los controles que cambió el usuario, por su número.
pub type Controles = std::collections::BTreeMap<u16, f32>;

pub struct Sampler {
    pub name: String,
    /// Los controles de la librería que tienen efecto.
    pub controles: Vec<Mando>,
    /// Las grabaciones enteras ya leídas (compartidas con las zonas): al mover un control solo se
    /// leen las que faltan.
    muestras: HashMap<String, Pcm>,
    carpeta: std::path::PathBuf,
    rate: u32,
    pub gain: AtomicF32,
    /// Nombres de teclas (p. ej. "Bombo", "Caja" en una batería), para el piano roll.
    pub key_names: Vec<(u8, String)>,
    zones: Vec<Zone>,
    state: Mutex<State>,
}

/// Nota SFZ: número MIDI o nombre ("c4" = 60, "f#3", "bb2").
fn note(v: &str) -> Option<f32> {
    if let Ok(n) = v.parse::<f32>() {
        return Some(n);
    }
    let v = v.to_lowercase();
    let base = [0, 2, 4, 5, 7, 9, 11]["cdefgab".find(v.chars().next()?)?] as f32;
    let (acc, rest) = match &v[1..] {
        r if r.starts_with('#') => (1.0, &r[1..]),
        r if r.starts_with('b') && r.len() > 1 => (-1.0, &r[1..]),
        r => (0.0, r),
    };
    Some((rest.parse::<f32>().ok()? + 1.0) * 12.0 + base + acc)
}

impl Sampler {
    /// Otra instancia con las mismas muestras (compartidas) y voces propias: para duplicar una pista.
    pub fn copia(&self) -> Sampler {
        Sampler { name: self.name.clone(), controles: self.controles.clone(), muestras: self.muestras.clone(), carpeta: self.carpeta.clone(), rate: self.rate, gain: crate::AtomicF32::new(self.gain.get()), key_names: self.key_names.clone(), zones: self.zones.clone(), state: estado_para(&self.zones) }
    }

    /// Carga un instrumento .sfz o .dspreset (Decent Sampler) y decodifica sus muestras a la
    /// frecuencia del motor.
    pub fn load(path: &Path, rate: u32) -> anyhow::Result<Self> {
        Self::load_con(path, rate, &Controles::new(), None)
    }

    /// Como `load`, con los controles que movió el usuario. `previo`: el mismo instrumento como
    /// estaba, para no volver a leer del disco las grabaciones que ya tiene.
    pub fn load_con(path: &Path, rate: u32, controles: &Controles, previo: Option<&Sampler>) -> anyhow::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        let mut ofrece = vec![];
        let (regions, key_names) = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dspreset")) {
            (crate::dspreset::regiones(&text)?, vec![])
        } else {
            let dir = path.parent().unwrap_or(Path::new("."));
            let mut sfz = leer_sfz(&preprocesar(&text, dir, &mut HashMap::new(), 0));
            ofrece = sfz.controles();
            sfz.cc.extend(controles.iter().map(|(&n, &v)| (n as usize, v.clamp(0.0, 127.0))));
            let activas = sfz.activas();
            // Las teclas sin nombre toman el de su grupo («Snare», «Tom1»), si es de una sola tecla.
            for r in &activas {
                let Some(nombre) = r.get("group_label").map(|n| n.replace('_', " ")).filter(|n| !n.trim().is_empty()) else { continue };
                let tecla = r.get("key").or(r.get("lokey").filter(|k| r.get("hikey") == Some(k))).and_then(|k| note(k)).filter(|k| (0.0..128.0).contains(k));
                if let Some(k) = tecla.map(|k| k as u8)
                    && !sfz.key_names.iter().any(|n| n.0 == k)
                {
                    sfz.key_names.push((k, nombre));
                }
            }
            (activas, sfz.key_names)
        };
        let mut s = Self::con_regiones(path, &regions, key_names, rate, previo)?;
        s.controles = ofrece;
        Ok(s)
    }

    fn con_regiones(path: &Path, regions: &[HashMap<String, String>], key_names: Vec<(u8, String)>, rate: u32, previo: Option<&Sampler>) -> anyhow::Result<Self> {
        let dir = path.parent().unwrap_or(Path::new("."));
        let previas = previo.filter(|s| s.carpeta == dir && s.rate == rate).map(|s| &s.muestras);
        let mut cache = decodificar_todas(dir, regions, rate, previas)?;
        let mut recortes: HashMap<(String, usize), Pcm> = HashMap::new();
        let mut zones = vec![];
        for r in regions {
            let Some(file) = archivo_de(r) else { continue };
            let Some(entera) = cache.get(&file).cloned() else { continue };
            let num = |k: &str, d: f32| r.get(k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(d);
            // Inicio y fin de la muestra (offset/end): se usa solo ese tramo.
            let inicio = (num("offset", 0.0).max(0.0) as usize).min(entera.len().saturating_sub(1));
            let fin = r.get("end").and_then(|v| v.parse::<f32>().ok()).map_or(entera.len(), |e| (e.max(0.0) as usize + 1).min(entera.len())).max(inicio + 1);
            let data = if fin == entera.len() {
                entera
            } else {
                recortes.entry((file.clone(), fin)).or_insert_with(|| Arc::new(entera[..fin.min(entera.len())].to_vec())).clone()
            };
            let key = |k: &str| r.get(k).and_then(|v| note(v));
            let (lokey, hikey) = match key("key") {
                Some(k) => (k, k),
                None => (key("lokey").unwrap_or(0.0), key("hikey").unwrap_or(127.0)),
            };
            // `hikey=-1`: la región no es para tocarla con teclas.
            if hikey < 0.0 {
                continue;
            }
            let root = key("pitch_keycenter").or(key("key")).unwrap_or(60.0);
            let looped = matches!(r.get("loop_mode").map(String::as_str), Some("loop_continuous" | "loop_sustain"))
                .then(|| (num("loop_start", 0.0) as usize, num("loop_end", data.len() as f32 - 1.0) as usize))
                .filter(|(a, b)| a < b && *b < data.len());
            zones.push(Zone {
                data,
                inicio,
                lokey: lokey as u8,
                hikey: hikey as u8,
                root,
                lovel: num("lovel", 0.0) as u8,
                hivel: num("hivel", 127.0) as u8,
                lorand: num("lorand", 0.0),
                hirand: num("hirand", 1.0),
                looped,
                release: num("ampeg_release", 0.05).clamp(0.01, 10.0),
                attack: num("ampeg_attack", 0.0).clamp(0.0, 10.0),
                gain: 10f32.powf(num("volume", 0.0) / 20.0) * (num("amplitude", 100.0) / 100.0).max(0.0),
                veltrack: num("amp_veltrack", 100.0) / 100.0,
                pan: (num("pan", 0.0) / 100.0).clamp(-1.0, 1.0),
                decay: num("ampeg_decay", 0.0).max(0.0),
                one_shot: r.get("loop_mode").is_some_and(|m| m == "one_shot"),
                group: num("group", 0.0) as u32,
                off_by: num("off_by", 0.0) as u32,
                apagado: num("off_time", 0.0).clamp(0.0, 10.0),
                golpes: num("note_polyphony", 0.0).clamp(0.0, 1000.0) as u16,
                keytrack: num("pitch_keytrack", 100.0) / 100.0,
                afinacion: num("transpose", 0.0) + num("tune", 0.0) / 100.0,
                turnos: num("seq_length", 1.0).clamp(1.0, 1000.0) as u16,
                turno: (num("seq_position", 1.0).clamp(1.0, 1000.0) - 1.0) as u16,
                espera: num("delay", 0.0).clamp(0.0, 10.0),
                hold: num("ampeg_hold", 0.0).clamp(0.0, 60.0),
                // Sin `ampeg_sustain`, la caída llega al silencio (así son los kits propios).
                sustain: (num("ampeg_sustain", 0.0) / 100.0).clamp(0.0, 1.0),
                ancho: (num("width", 100.0) / 100.0).clamp(-1.0, 1.0),
                filtros: [corte(r, "fil", ""), corte(r, "fil2", "2")],
                curva: curva_velocidad(r),
            });
        }
        anyhow::ensure!(!zones.is_empty(), "el instrumento no tiene muestras");
        // Las que solo se usan recortadas no se guardan enteras.
        cache.retain(|_, pcm| Arc::strong_count(pcm) > 1);
        let state = estado_para(&zones);
        let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        Ok(Self { name, controles: vec![], muestras: cache, carpeta: dir.to_path_buf(), rate, gain: AtomicF32::new(1.0), key_names, zones, state })
    }
}

/// Muestra sin sonido: la usan las teclas que solo apagan otras (agarrar un platillo con la mano).
const SILENCIO: &str = "*silence";

/// El archivo de muestra de una región (con su `default_path`), si es de las que suenan al tocar.
fn archivo_de(r: &HashMap<String, String>) -> Option<String> {
    let sample = r.get("sample")?;
    if r.get("trigger").is_some_and(|t| t != "attack") {
        return None;
    }
    if sample == SILENCIO {
        return Some(SILENCIO.into());
    }
    Some(format!("{}{}", r.get("default_path").map_or("", |s| s.as_str()), sample).replace('\\', "/"))
}

/// Decodifica todas las muestras distintas de las regiones a la vez, en varios hilos (una librería
/// grande tiene cientos de archivos FLAC: de a uno tardaba muchos segundos).
fn decodificar_todas(dir: &Path, regions: &[HashMap<String, String>], rate: u32, previas: Option<&HashMap<String, Pcm>>) -> anyhow::Result<HashMap<String, Pcm>> {
    let mut archivos: Vec<String> = regions.iter().filter_map(archivo_de).collect();
    archivos.sort();
    archivos.dedup();
    let mut cache = HashMap::with_capacity(archivos.len());
    if let Some(previas) = previas {
        archivos.retain(|a| match previas.get(a) {
            Some(pcm) => {
                cache.insert(a.clone(), pcm.clone());
                false
            }
            None => true,
        });
    }
    let hilos = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16).min(archivos.len().max(1));
    let siguiente = std::sync::atomic::AtomicUsize::new(0);
    let resultados: Mutex<Vec<(String, anyhow::Result<Pcm>)>> = Mutex::new(Vec::with_capacity(archivos.len()));
    std::thread::scope(|s| {
        for _ in 0..hilos {
            s.spawn(|| {
                loop {
                    let i = siguiente.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(file) = archivos.get(i) else { break };
                    let leida = if file == SILENCIO { Ok(vec![[0.0; 2]]) } else { decode(&dir.join(file), rate) };
                    let r = leida.map(|frames| -> Pcm { Arc::new(frames.iter().map(|s| [(s[0].clamp(-1.0, 1.0) * 32767.0) as i16, (s[1].clamp(-1.0, 1.0) * 32767.0) as i16]).collect()) });
                    if let Ok(mut v) = resultados.lock() {
                        v.push((file.clone(), r));
                    }
                }
            });
        }
    });
    let mut error = None;
    for (file, r) in resultados.into_inner().unwrap_or_default() {
        // Una muestra que falta o está dañada no impide usar el resto del instrumento.
        match r {
            Ok(pcm) => _ = cache.insert(file, pcm),
            Err(e) => error = Some(e.context(file)),
        }
    }
    match error {
        Some(e) if cache.is_empty() => Err(e),
        _ => Ok(cache),
    }
}

/// Resuelve `#include "archivo"` (relativo a la carpeta del .sfz principal, como hacen las
/// librerías) y `#define $NOMBRE valor` (cambia `$NOMBRE` en lo que sigue). Puede haber varios en un
/// renglón, también después de un encabezado (`<group> #include "a.txt"`).
fn preprocesar(text: &str, dir: &Path, defs: &mut HashMap<String, String>, nivel: usize) -> String {
    let mut out = String::with_capacity(text.len());
    for linea in text.lines() {
        // Los comentarios no se tocan (de ahí salen los nombres de las teclas).
        let (mut resto, comentario) = linea.split_at(linea.find("//").unwrap_or(linea.len()));
        while let Some(i) = [resto.find("#include"), resto.find("#define")].into_iter().flatten().min() {
            expandir(&resto[..i], defs, 0, &mut out);
            if let Some(d) = resto[i..].strip_prefix("#define") {
                let d = d.trim_start();
                let (k, d) = d.split_at(d.find(char::is_whitespace).unwrap_or(d.len()));
                let d = d.trim_start();
                let (v, d) = d.split_at(d.find(char::is_whitespace).unwrap_or(d.len()));
                if k.len() > 1 && !v.is_empty() {
                    defs.insert(k.to_string(), v.to_string());
                }
                resto = d;
            } else {
                let d = resto[i + "#include".len()..].trim_start();
                let (nombre, d) = match d.strip_prefix('"') {
                    Some(d) => d.split_once('"').unwrap_or((d, "")),
                    None => (d.trim_end(), ""),
                };
                if nivel < 16
                    && let Ok(sub) = std::fs::read(dir.join(nombre.replace('\\', "/")))
                {
                    out.push('\n');
                    out.push_str(&preprocesar(&String::from_utf8_lossy(&sub), dir, defs, nivel + 1));
                }
                resto = d;
            }
        }
        expandir(resto, defs, 0, &mut out);
        out.push_str(comentario);
        out.push('\n');
    }
    out
}

/// Escribe `t` en `out` con cada `$NOMBRE` cambiado por su valor: gana el nombre más largo ($VEL10
/// antes que $VEL1), y un valor puede traer otros nombres.
fn expandir(t: &str, defs: &HashMap<String, String>, nivel: usize, out: &mut String) {
    let mut resto = t;
    while let Some(i) = resto.find('$') {
        out.push_str(&resto[..i]);
        resto = &resto[i..];
        let fin = resto[1..].find(|c: char| !c.is_ascii_alphanumeric() && c != '_').map_or(resto.len(), |f| f + 1);
        match (2..=fin).rev().find_map(|n| Some((n, defs.get(&resto[..n])?))) {
            Some((n, v)) if nivel < 8 => {
                expandir(v, defs, nivel + 1, out);
                resto = &resto[n..];
            }
            _ => {
                out.push('$');
                resto = &resto[1..];
            }
        }
    }
    out.push_str(resto);
}

type Opciones = HashMap<String, String>;

/// Un archivo SFZ leído: sus regiones (con lo heredado de `<global>`, `<master>` y `<group>`), los
/// nombres de teclas que trae en comentarios, la posición de sus controles y sus curvas.
#[derive(Default)]
struct Sfz {
    regions: Vec<Opciones>,
    key_names: Vec<(u8, String)>,
    /// Valor inicial (0 a 127) de los controles que fija el archivo (`set_ccN`).
    cc: HashMap<usize, f32>,
    /// Nombre de cada control (`label_ccN`).
    nombres: std::collections::BTreeMap<usize, String>,
    /// Curvas propias (`<curve>`), por su número.
    curvas: HashMap<usize, Vec<(usize, f32)>>,
}

fn leer_sfz(text: &str) -> Sfz {
    let mut sfz = Sfz::default();
    let (mut global, mut master, mut group, mut control) = (Opciones::new(), Opciones::new(), Opciones::new(), Opciones::new());
    let (mut current, mut header, mut comment) = (Opciones::new(), String::new(), String::new());
    let mut cerrar = |header: &str, map: &mut Opciones, sfz: &mut Sfz| {
        let map = std::mem::take(map);
        match header {
            "region" => {
                let mut r = global.clone();
                r.extend(master.clone());
                r.extend(group.clone());
                r.extend(map);
                r.extend(control.iter().filter(|(k, _)| *k == "default_path").map(|(k, v)| (k.clone(), v.clone())));
                sfz.regions.push(r);
            }
            // Cada nivel empieza de cero los que tiene adentro.
            "group" => group = map,
            "master" => {
                master = map;
                group.clear();
            }
            "global" => {
                global = map;
                master.clear();
                group.clear();
            }
            "control" => {
                for (k, v) in &map {
                    if let Some(n) = k.strip_prefix("label_cc").and_then(|n| n.parse().ok()) {
                        sfz.nombres.insert(n, v.clone());
                    }
                    let Ok(v) = v.parse::<f32>() else { continue };
                    if let Some(n) = k.strip_prefix("set_cc").and_then(|n| n.parse().ok()) {
                        sfz.cc.insert(n, v);
                    } else if let Some(n) = k.strip_prefix("set_hdcc").or(k.strip_prefix("set_realcc")).and_then(|n| n.parse().ok()) {
                        sfz.cc.insert(n, v * 127.0);
                    }
                }
                control.extend(map);
            }
            "curve" => {
                let mut puntos: Vec<(usize, f32)> = map.iter().filter_map(|(k, v)| Some((k.strip_prefix('v')?.parse::<usize>().ok()?.min(127), v.parse().ok()?))).collect();
                puntos.sort_by_key(|p| p.0);
                if let Some(n) = map.get("curve_index").and_then(|n| n.parse().ok()) {
                    sfz.curvas.insert(n, puntos);
                }
            }
            _ => {}
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if let Some(c) = line.strip_prefix("//").filter(|c| !c.starts_with('+')) {
            // (Los renglones de adorno, «-----», no nombran nada.)
            comment = c.trim().trim_matches(['-', '=', '*', '/']).trim().to_string();
            continue;
        }
        let line = line.split("//").next().unwrap_or("");
        let mut last: Option<String> = None;
        // `<curve>curve_index=1`: un encabezado puede ir pegado a lo que sigue.
        // Los espacios de más se cuentan: un archivo puede tener dos seguidos en el nombre.
        let mut espacios = 0;
        for tok in line.replace('<', " <").replace('>', "> ").split(char::is_whitespace) {
            espacios += 1;
            if tok.is_empty() {
                continue;
            }
            let espacios = " ".repeat(std::mem::take(&mut espacios));
            if let Some(h) = tok.strip_prefix('<').and_then(|t| t.strip_suffix('>')) {
                cerrar(&header, &mut current, &mut sfz);
                header = h.to_string();
                last = None;
            } else if let Some((k, v)) = tok.split_once('=') {
                current.insert(k.to_string(), v.to_string());
                if k == "key"
                    && !comment.is_empty()
                    && let Some(n) = note(v)
                {
                    sfz.key_names.push((n as u8, std::mem::take(&mut comment)));
                }
                last = Some(k.to_string());
            } else if let Some(k) = &last {
                // Valores con espacios (rutas de muestras).
                current.entry(k.clone()).and_modify(|v| *v = format!("{v}{espacios}{tok}"));
            }
        }
    }
    cerrar(&header, &mut current, &mut sfz);
    sfz.key_names.dedup_by_key(|k| k.0);
    sfz
}

/// Desde este número los controles SFZ no son perillas sino datos de cada nota (fuerza, azar…).
const CC_DE_NOTA: usize = 128;

impl Sfz {
    /// Posición de un control: la del archivo o la normal (volumen, panorama y expresión).
    fn valor_cc(&self, n: usize) -> f32 {
        self.cc.get(&n).copied().unwrap_or(match n {
            7 => 100.0,
            10 => 64.0,
            11 => 127.0,
            _ => 0.0,
        })
    }

    /// Los controles con nombre que cambian algo de lo que este sampler sabe hacer (sin el pedal de
    /// sustain, que es del teclado).
    fn controles(&self) -> Vec<Mando> {
        const OPCIONES: [&str; 19] = ["volume", "pan", "width", "tune", "transpose", "offset", "delay", "ampeg_attack", "ampeg_hold", "ampeg_decay", "ampeg_sustain", "ampeg_release", "resonance", "resonance2", "pitch_keytrack", "amp_veltrack", "amplitude", "cutoff", "cutoff2"];
        let mut con_efecto = std::collections::HashSet::new();
        // Por control: si alguna región pide un tramo y no un valor, y los valores exactos que
        // eligen algo (con una muestra de cada uno).
        let mut elige: HashMap<usize, (bool, Vec<(f32, String)>)> = HashMap::new();
        for r in &self.regions {
            for (k, v) in r {
                if let Some(n) = k.strip_prefix("locc").or(k.strip_prefix("hicc")).and_then(|n| n.parse::<usize>().ok()) {
                    con_efecto.insert(n);
                    let otro = if k.starts_with("lo") { format!("hicc{n}") } else { format!("locc{n}") };
                    let e = elige.entry(n).or_default();
                    match (r.get(&otro) == Some(v), v.parse::<f32>()) {
                        (true, Ok(v)) => {
                            if !e.1.iter().any(|x| x.0 == v) {
                                e.1.push((v, archivo_de(r).unwrap_or_default()));
                            }
                        }
                        _ => e.0 = true,
                    }
                } else if let Some((op, n)) = k.rsplit_once("cc").and_then(|(a, n)| Some((a.trim_end_matches("_on").trim_end_matches('_'), n.parse::<usize>().ok()?)))
                    && OPCIONES.contains(&op)
                {
                    con_efecto.insert(n);
                }
            }
        }
        self.nombres
            .iter()
            .filter(|(n, _)| con_efecto.contains(n) && **n < CC_DE_NOTA && **n != 64)
            .map(|(&n, nombre)| {
                let mut v = elige.remove(&n).filter(|(tramos, v)| v.len() > if *tramos { 2 } else { 1 }).map_or(vec![], |x| x.1);
                v.sort_by(|a, b| a.0.total_cmp(&b.0));
                // El nombre de cada opción: la primera carpeta de su muestra en que difieren.
                let partes: Vec<Vec<&str>> = v.iter().map(|x| x.1.split('/').collect()).collect();
                let i = (0..partes.iter().map(Vec::len).min().unwrap_or(0)).find(|&i| partes.iter().any(|p| p[i] != partes[0][i]));
                let mut opciones: Vec<(f32, String)> = v
                    .iter()
                    .zip(&partes)
                    .map(|(x, p)| {
                        let t = i.and_then(|i| p.get(i)).map_or(String::new(), |t| t.rsplit_once('.').filter(|(_, e)| e.len() <= 4).map_or(*t, |t| t.0).replace('_', " "));
                        (x.0, if t.is_empty() { format!("{}", x.0) } else { t })
                    })
                    .collect();
                let defecto = self.valor_cc(n);
                if !opciones.is_empty() && !opciones.iter().any(|o| o.0 == defecto) {
                    opciones.insert(0, (defecto, "Ninguno".into()));
                }
                Mando { n: n as u16, nombre: nombre.trim().to_string(), defecto, opciones }
            })
            .collect()
    }

    /// Si los controles, como están, dejan sonar la región (`loccN` / `hiccN`).
    fn suena(&self, r: &Opciones) -> bool {
        r.iter().all(|(k, v)| {
            let (resto, piso, escala) = if let Some(x) = k.strip_prefix("locc") {
                (x, true, 1.0)
            } else if let Some(x) = k.strip_prefix("hicc") {
                (x, false, 1.0)
            } else if let Some(x) = k.strip_prefix("lohdcc") {
                (x, true, 127.0)
            } else if let Some(x) = k.strip_prefix("hihdcc") {
                (x, false, 127.0)
            } else {
                return true;
            };
            let (Ok(n), Ok(v)) = (resto.parse::<usize>(), v.parse::<f32>()) else { return true };
            // La presión del teclado (129 y 130) está en cero hasta que se apriete.
            if n >= CC_DE_NOTA && !matches!(n, 129 | 130) && !self.cc.contains_key(&n) {
                return true;
            }
            let cc = self.valor_cc(n);
            if piso { cc >= v * escala - 1e-3 } else { cc <= v * escala + 1e-3 }
        })
    }

    /// Lo que un control en `x` (0 a 1) aporta según la curva `n`.
    fn curva(&self, n: usize, x: f32) -> f32 {
        if let Some(puntos) = self.curvas.get(&n) {
            let v = x * 127.0;
            let (mut a, mut b) = ((0usize, 0.0f32), (127usize, 1.0f32));
            for &p in puntos {
                if p.0 as f32 <= v {
                    a = p;
                } else {
                    b = p;
                    break;
                }
            }
            return if b.0 > a.0 { a.1 + (b.1 - a.1) * ((v - a.0 as f32) / (b.0 - a.0) as f32).clamp(0.0, 1.0) } else { a.1 };
        }
        match n {
            1 => x * 2.0 - 1.0,
            2 => 1.0 - x,
            3 => 1.0 - x * 2.0,
            4 => x * x,
            5 => x.sqrt(),
            6 => (1.0 - x).max(0.0).sqrt(),
            _ => x,
        }
    }

    /// Lo que los controles le suman a la opción `op` (`op_onccN`, `op_ccN` u `opccN`, con su curva).
    fn aportes(&self, r: &Opciones, op: &str) -> Vec<f32> {
        r.iter()
            .filter_map(|(k, v)| {
                let resto = k.strip_prefix(op)?;
                let n: usize = resto.strip_prefix("_oncc").or(resto.strip_prefix("_cc")).or(resto.strip_prefix("cc"))?.parse().ok()?;
                if n >= CC_DE_NOTA && !self.cc.contains_key(&n) {
                    return None;
                }
                let curva = r.get(&format!("{op}_curvecc{n}")).and_then(|c| c.parse().ok()).unwrap_or(0);
                Some(v.parse::<f32>().ok()? * self.curva(curva, self.valor_cc(n) / 127.0))
            })
            .collect()
    }

    /// Las regiones que suenan con los controles en su posición inicial, con lo que esos controles
    /// le hacen a cada opción ya aplicado. Una librería grande trae todos sus instrumentos juntos y
    /// elige uno con un control: sin esto se cargaban todos y sonaban mezclados.
    fn activas(&self) -> Vec<Opciones> {
        let mut v: Vec<Opciones> = self.regions.iter().filter(|r| self.suena(r)).cloned().collect();
        if v.is_empty() {
            v = self.regions.clone();
        }
        const SUMAN: [(&str, f32); 16] = [
            ("volume", 0.0),
            ("pan", 0.0),
            ("width", 100.0),
            ("tune", 0.0),
            ("transpose", 0.0),
            ("offset", 0.0),
            ("delay", 0.0),
            ("ampeg_attack", 0.0),
            ("ampeg_hold", 0.0),
            ("ampeg_decay", 0.0),
            ("ampeg_sustain", 100.0),
            ("ampeg_release", 0.05),
            ("resonance", 0.0),
            ("resonance2", 0.0),
            ("pitch_keytrack", 100.0),
            ("amp_veltrack", 100.0),
        ];
        for r in &mut v {
            for (op, normal) in SUMAN {
                let a = self.aportes(r, op);
                if !a.is_empty() {
                    let base = r.get(op).and_then(|v| v.parse().ok()).unwrap_or(normal);
                    r.insert(op.into(), (base + a.iter().sum::<f32>()).to_string());
                }
            }
            // La amplitud se multiplica; el corte de los filtros se mueve en cents.
            let a = self.aportes(r, "amplitude");
            if !a.is_empty() {
                let base = r.get("amplitude").and_then(|v| v.parse().ok()).unwrap_or(100.0f32);
                r.insert("amplitude".into(), a.iter().fold(base, |t, x| t * x / 100.0).to_string());
            }
            for op in ["cutoff", "cutoff2"] {
                let a = self.aportes(r, op);
                if let Some(base) = r.get(op).and_then(|v| v.parse::<f32>().ok()).filter(|_| !a.is_empty()) {
                    r.insert(op.into(), (base * 2f32.powf(a.iter().sum::<f32>() / 1200.0)).to_string());
                }
            }
        }
        // Lo que quedó sin volumen no se carga.
        let con_sonido = |r: &Opciones| r.get("amplitude").and_then(|v| v.parse::<f32>().ok()).is_none_or(|a| a > 0.0);
        if v.iter().any(con_sonido) {
            v.retain(con_sonido);
        }
        v
    }
}

/// El filtro de una región (`fil_type`/`cutoff` o `fil2_type`/`cutoff2`), si es de los que se
/// manejan. Con una envolvente que lo abre no se aplica: quedaría siempre cerrado.
fn corte(r: &Opciones, fil: &str, n: &str) -> Option<Corte> {
    let num = |k: String, d: f32| r.get(&k).and_then(|v| v.parse::<f32>().ok()).unwrap_or(d);
    let hz = r.get(&format!("cutoff{n}"))?.parse::<f32>().ok()?;
    if n.is_empty() && r.keys().any(|k| k.starts_with("fileg_depth") || k.starts_with("fileg_vel2depth")) {
        return None;
    }
    let (modo, dos_polos) = match r.get(&format!("{fil}_type")).map_or("lpf_2p", String::as_str) {
        "lpf_1p" => (0, false),
        "hpf_1p" => (1, false),
        "lpf_2p" => (0, true),
        "hpf_2p" => (1, true),
        "bpf_2p" => (2, true),
        _ => return None,
    };
    Some(Corte {
        dos_polos,
        modo,
        hz: hz.max(1.0),
        q: 0.707 * 10f32.powf(num(format!("resonance{n}"), 0.0).clamp(0.0, 40.0) / 20.0),
        keytrack: num(format!("{fil}_keytrack"), 0.0),
        centro: r.get(&format!("{fil}_keycenter")).and_then(|v| note(v)).unwrap_or(60.0),
        veltrack: num(format!("{fil}_veltrack"), 0.0),
    })
}

impl Sampler {
    /// Voces sonando ahora (para el contador de la interfaz).
    /// Las teclas que suenan (la más grave y la más aguda de sus zonas).
    pub fn rango(&self) -> Option<(u8, u8)> {
        let lo = self.zones.iter().map(|z| z.lokey).min()?;
        let hi = self.zones.iter().map(|z| z.hikey).max()?;
        Some((lo, hi))
    }

    /// Cuántas zonas (muestras con su rango de teclas y fuerza) tiene.
    pub fn zonas(&self) -> usize {
        self.zones.len()
    }

    pub fn voces_activas(&self) -> usize {
        self.state.try_lock().map_or(0, |st| st.voices.iter().filter(|v| v.active).count())
    }

    pub fn render(&self, out: &mut [[f32; 2]], events: &[(usize, MidiEvent)], sr: f32, offline: bool, pos: u64, playing: bool) {
        self.render_salidas(out, &mut [], &[0; 128], events, sr, offline, pos, playing);
    }

    /// Como `render`, pero cada nota con `ruta[nota] = k > 0` suena en `extra[k - 1]` en vez de en
    /// `out` (multisalida de una batería: cada pieza en su canal del mezclador).
    #[allow(clippy::too_many_arguments)]
    pub fn render_salidas(&self, out: &mut [[f32; 2]], extra: &mut [Vec<[f32; 2]>], ruta: &[u8; 128], events: &[(usize, MidiEvent)], sr: f32, offline: bool, pos: u64, playing: bool) {
        let Some(mut st) = (if offline { self.state.lock().ok() } else { self.state.try_lock().ok() }) else {
            return;
        };
        let st = &mut *st;
        // Stop, loop o salto del cursor: se liberan las notas.
        if (st.playing && !playing) || (playing && pos != st.next) {
            st.voices.iter_mut().filter(|v| v.active).for_each(|v| v.releasing = true);
        }
        (st.playing, st.next) = (playing, pos + out.len() as u64);
        let g = self.gain.get();
        let mut ev = events.iter().peekable();
        for (i, o) in out.iter_mut().enumerate() {
            while let Some(&(_, e)) = ev.next_if(|e| e.0 <= i) {
                self.handle(st, e, sr);
            }
            let tono = st.expresion.factor(sr) as f64;
            let g = g * st.expresion.ganancia();
            for v in st.voices.iter_mut().filter(|v| v.active) {
                if v.espera > 0 {
                    v.espera -= 1;
                    continue;
                }
                let z = &self.zones[v.zone];
                let k = v.pos as usize;
                let (Some(a), Some(b)) = (z.data.get(k), z.data.get(k + 1).or(z.data.get(k))) else {
                    v.active = false;
                    continue;
                };
                let f = (v.pos - k as f64) as f32;
                let s = |c: usize| (a[c] as f32 + (b[c] as f32 - a[c] as f32) * f) / 32768.0;
                if v.attacking && !v.releasing {
                    v.env += (1.0 - v.env) * v.att;
                    if v.env >= 0.999 {
                        (v.env, v.attacking) = (1.0, false);
                    }
                }
                if !v.releasing && !v.attacking && v.hold > 0 {
                    v.hold -= 1;
                } else if v.releasing || (v.dec < 1.0 && !v.attacking) {
                    v.env = if v.releasing { v.env * v.rel } else { v.sustain + (v.env - v.sustain) * v.dec };
                    if v.env < 1e-4 {
                        v.active = false;
                        continue;
                    }
                }
                let gain = v.gain * v.env * g;
                let (mut l, mut r) = (s(0), s(1));
                if v.ancho != 1.0 {
                    let (medio, lado) = ((l + r) * 0.5, (l - r) * 0.5 * v.ancho);
                    (l, r) = (medio + lado, medio - lado);
                }
                for f in v.filtros.iter_mut().filter(|f| f.activo) {
                    (l, r) = (f.pasar(l, 0), f.pasar(r, 1));
                }
                let (l, r) = (l * gain * v.lr[0], r * gain * v.lr[1]);
                match ruta[v.key as usize & 127] {
                    0 => *o = [o[0] + l, o[1] + r],
                    k => {
                        if let Some(d) = extra.get_mut(k as usize - 1).and_then(|b| b.get_mut(i)) {
                            *d = [d[0] + l, d[1] + r];
                        }
                    }
                }
                v.pos += v.step * tono;
                if let Some((ls, le)) = z.looped.filter(|(_, le)| v.pos >= *le as f64) {
                    v.pos -= (le - ls) as f64;
                }
            }
        }
        ev.for_each(|&(_, e)| self.handle(st, e, sr));
    }

    fn handle(&self, st: &mut State, e: MidiEvent, sr: f32) {
        st.clock += 1;
        use crate::expresion::Cambio;
        match st.expresion.evento(e) {
            Cambio::Nada => {}
            Cambio::Hecho => return,
            Cambio::PedalSuelto => {
                st.voices.iter_mut().filter(|v| v.pedal).for_each(|v| (v.pedal, v.releasing) = (false, true));
                return;
            }
        }
        let pedal = st.expresion.pedal;
        match (e[0] & 0xF0, e[2]) {
            (0x90, vel) if vel > 0 => {
                st.rng ^= st.rng << 13;
                st.rng ^= st.rng >> 17;
                st.rng ^= st.rng << 5;
                let r = st.rng as f32 / u32::MAX as f32;
                // Todas las regiones que coinciden suenan juntas (capas, como en SFZ); si ninguna
                // coincide en fuerza o azar, la primera de esa tecla.
                let coincide = |z: &Zone| (z.lokey..=z.hikey).contains(&e[1]) && (z.lovel..=z.hivel).contains(&vel) && r >= z.lorand && r < z.hirand.max(z.lorand + 1e-6);
                let mut capas = [0usize; CAPAS];
                let (mut n, mut hubo) = (0, false);
                for ((k, z), cuenta) in self.zones.iter().enumerate().zip(&mut st.cuenta) {
                    if !coincide(z) {
                        continue;
                    }
                    hubo = true;
                    // Los turnos cuentan aunque no le toque: cada golpe usa otra grabación.
                    let le_toca = *cuenta % z.turnos == z.turno % z.turnos;
                    *cuenta = (*cuenta + 1) % z.turnos;
                    if n < CAPAS && le_toca {
                        (capas[n], n) = (k, n + 1);
                    }
                }
                if n == 0 && !hubo {
                    let Some(k) = self.zones.iter().position(|z| (z.lokey..=z.hikey).contains(&e[1])) else { return };
                    (capas[0], n) = (k, 1);
                }
                let nota_gain = st.cc_gain.take().map_or(1.0, crate::ganancia_nota);
                let ataque_nota = st.cc_attack.take().map_or(0.0, crate::ataque_ms);
                for &zone in &capas[..n] {
                    let z = &self.zones[zone];
                    // Grupo de corte: el hi-hat cerrado apaga al abierto (con un fundido muy corto, o con
                    // el que pide la región). Las capas de este mismo golpe no se apagan entre ellas.
                    let apagar = |v: &mut Voice| {
                        let t = self.zones[v.zone].apagado;
                        (v.releasing, v.rel) = (true, if t > 0.0 { (-6.9 / (t * sr)).exp() } else { (-1.0 / (0.004 * sr)).exp() });
                    };
                    let reloj = st.clock;
                    if z.group > 0 {
                        st.voices.iter_mut().filter(|v| v.active && v.age != reloj && self.zones[v.zone].off_by == z.group).for_each(apagar);
                    }
                    // Límite de golpes por tecla: se apaga el más viejo (con todos sus micrófonos).
                    if z.golpes > 0 {
                        let mia = |v: &Voice| v.active && !v.releasing && v.age != reloj && v.key == e[1] && self.zones[v.zone].group == z.group;
                        let mut limite = reloj;
                        for _ in 0..z.golpes {
                            limite = st.voices.iter().filter(|v| mia(v) && v.age < limite).map(|v| v.age).max().unwrap_or(0);
                            if limite == 0 {
                                break;
                            }
                        }
                        st.voices.iter_mut().filter(|v| mia(v) && v.age <= limite).for_each(apagar);
                    }
                    let slot = (0..VOICES).find(|&i| !st.voices[i].active).unwrap_or_else(|| (0..VOICES).min_by_key(|&i| st.voices[i].age).unwrap_or(0));
                    let vel_gain = z.curva.as_ref().map_or_else(|| (1.0 - z.veltrack) + z.veltrack * (vel as f32 / 127.0).powi(2), |c| c[vel as usize]);
                    // Ataque: el de la nota (controlador 73) o, si no trae, el de la región.
                    let ataque = if ataque_nota > 0.0 { ataque_nota } else { z.attack * 1000.0 };
                    st.voices[slot] = Voice {
                        zone,
                        key: e[1],
                        active: true,
                        releasing: false,
                        pos: z.inicio as f64,
                        step: 2f64.powf(((e[1] as f64 - z.root as f64) * z.keytrack as f64 + z.afinacion as f64) / 12.0),
                        gain: z.gain * vel_gain * nota_gain,
                        env: if ataque > 0.0 { 0.0 } else { 1.0 },
                        att: if ataque > 0.0 { 1.0 - (-1.0 / (ataque * 0.001 * sr)).exp() } else { 1.0 },
                        attacking: ataque > 0.0,
                        // Liberación como en SFZ: `ampeg_release` es lo que tarda en apagarse (-60 dB), no la
                        // constante de tiempo (así la cola era siete veces más larga y sonaba a reverb).
                        rel: (-6.9 / (z.release * sr)).exp(),
                        age: st.clock,
                        // Caída: -40 dB al cabo de `decay` segundos.
                        dec: if z.decay > 0.0 { (-4.6 / (z.decay * sr)).exp() } else { 1.0 },
                        lr: [(1.0 - z.pan).min(1.0), (1.0 + z.pan).min(1.0)],
                        ancho: z.ancho,
                        espera: (z.espera * sr) as u32,
                        hold: (z.hold * sr) as u32,
                        sustain: z.sustain,
                        filtros: z.filtros.map(|c| c.map_or(Filtro::default(), |c| Filtro::nuevo(&c, e[1], vel, sr))),
                        pedal: false,
                    };
                }
            }
            (0x80 | 0x90, _) => st
                .voices
                .iter_mut()
                .filter(|v| v.active && v.key == e[1] && !v.releasing && !v.pedal && !self.zones[v.zone].one_shot)
                .for_each(|v| if pedal { v.pedal = true } else { v.releasing = true }),
            (0xB0, _) if e[1] == crate::CC_GANANCIA => st.cc_gain = Some(e[2]),
            (0xB0, _) if e[1] == crate::CC_ATAQUE => st.cc_attack = Some(e[2]),
            (0xB0, _) if e[1] >= 120 => st.voices.iter_mut().for_each(|v| v.releasing = true),
            _ => {}
        }
    }
}

/// Curva de velocidad SFZ (`amp_velcurve_N=ganancia`, N de 1 a 127): se interpola entre los puntos
/// dados, con 0 en fuerza 0 y 1 en 127 si no se dan.
fn curva_velocidad(r: &HashMap<String, String>) -> Option<Arc<[f32; 128]>> {
    let mut puntos: Vec<(usize, f32)> = r.iter().filter_map(|(k, v)| Some((k.strip_prefix("amp_velcurve_")?.parse::<usize>().ok()?.min(127), v.parse::<f32>().ok()?))).collect();
    if puntos.is_empty() {
        return None;
    }
    if !puntos.iter().any(|p| p.0 == 0) {
        puntos.push((0, 0.0));
    }
    if !puntos.iter().any(|p| p.0 == 127) {
        puntos.push((127, 1.0));
    }
    puntos.sort_by_key(|p| p.0);
    let mut t = [0f32; 128];
    for w in puntos.windows(2) {
        let ((a, ga), (b, gb)) = (w[0], w[1]);
        for (v, g) in t.iter_mut().enumerate().take(b + 1).skip(a) {
            *g = ga + (gb - ga) * (v - a) as f32 / (b - a).max(1) as f32;
        }
    }
    Some(Arc::new(t))
}

#[cfg(test)]
mod pruebas_bateria {
    use super::*;

    /// WAV de 16 bits mono con un tono constante (para probar el sampler sin archivos externos).
    fn wav(ruta: &Path, n: usize) {
        let mut b: Vec<u8> = vec![];
        let datos = (n * 2) as u32;
        b.extend(b"RIFF");
        b.extend((36 + datos).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(48_000u32.to_le_bytes());
        b.extend(96_000u32.to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend(datos.to_le_bytes());
        for i in 0..n {
            b.extend((((i as f32 * 0.05).sin() * 16_000.0) as i16).to_le_bytes());
        }
        std::fs::write(ruta, b).unwrap();
    }

    fn pico(s: &Sampler, ev: &[(usize, MidiEvent)]) -> f32 {
        let mut out = vec![[0f32; 2]; 4800];
        s.render(&mut out, ev, 48_000.0, true, 0, true);
        out.iter().map(|x| x[0].abs().max(x[1].abs())).fold(0.0, f32::max)
    }

    #[test]
    fn golpe_entero_y_corte_del_hihat() {
        let dir = std::env::temp_dir().join(format!("qdaw-sampler-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        wav(&dir.join("a.wav"), 48_000);
        std::fs::write(dir.join("k.sfz"), "<global> loop_mode=one_shot\n<group> key=42 group=2\n<region> sample=a.wav\n<group> key=46 group=1 off_by=2 pan=-100\n<region> sample=a.wav\n").unwrap();
        let s = Sampler::load(&dir.join("k.sfz"), 48_000).unwrap();
        // Hi-hat abierto (todo a la izquierda): soltar la nota no lo corta.
        let mut out = vec![[0f32; 2]; 4800];
        s.render(&mut out, &[(0, [0x90, 46, 120]), (10, [0x80, 46, 0])], 48_000.0, true, 0, true);
        assert!(out[4000][1].abs() < 1e-6, "panorama a la izquierda");
        assert!(pico(&s, &[]) > 0.1, "one shot: sigue sonando");
        // El cerrado corta al abierto.
        s.render(&mut vec![[0f32; 2]; 4800], &[(0, [0x90, 42, 1])], 48_000.0, true, 0, true);
        let mut out = vec![[0f32; 2]; 4800];
        s.render(&mut out, &[], 48_000.0, true, 0, true);
        let izquierda = out.iter().map(|x| x[0].abs() - x[1].abs()).fold(0.0, f32::max);
        assert!(izquierda < 0.01, "el hi-hat abierto se cortó: {izquierda}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Un preset de Decent Sampler con dos grupos que se superponen (capas, uno a cada lado), uno
    /// apagado, ataque lento y la muestra recortada: suenan las dos capas, crece despacio y el grupo
    /// apagado no suena.
    #[test]
    fn preset_de_decent_sampler_con_capas_y_ataque() {
        let dir = std::env::temp_dir().join(format!("qdaw-dspreset-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Samples")).unwrap();
        wav(&dir.join("Samples/a.wav"), 48_000);
        std::fs::write(
            dir.join("p.dspreset"),
            r#"<DecentSampler><groups attack="0.3" release="0.1">
                <group pan="-100"><sample path="Samples/a.wav" rootNote="60" loNote="48" hiNote="72" start="1000"/></group>
                <group pan="100"><sample path="Samples/a.wav" rootNote="60" loNote="48" hiNote="72"/></group>
                <group enabled="false" pan="0"><sample path="Samples/a.wav" rootNote="60" loNote="0" hiNote="127"/></group>
            </groups></DecentSampler>"#,
        )
        .unwrap();
        let s = Sampler::load(&dir.join("p.dspreset"), 48_000).unwrap();
        assert_eq!(s.zones.len(), 2, "sin el grupo apagado");
        assert_eq!((s.zones[0].inicio, s.zones[1].inicio), (1000, 0), "empieza en start");
        let mut out = vec![[0f32; 2]; 24_000];
        s.render(&mut out, &[(0, [0x90, 60, 127])], 48_000.0, true, 0, true);
        let pico = |a: usize, b: usize, c: usize| out[a..b].iter().fold(0f32, |m, x| m.max(x[c].abs()));
        assert!(pico(14_000, 24_000, 0) > 0.1 && pico(14_000, 24_000, 1) > 0.1, "suenan las dos capas");
        assert!(pico(0, 480, 0) < pico(14_000, 24_000, 0) * 0.3, "ataque lento");
        // Fuera de su rango de teclas no suena (el grupo apagado lo cubría todo).
        let mut out = vec![[0f32; 2]; 4800];
        s.render(&mut out, &[(0, [0x90, 100, 127])], 48_000.0, true, 24_000, true);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Una batería repartida en archivos, con varios `#include` y `#define` por renglón, un límite de
    /// golpes por tecla y una tecla muda que apaga el platillo.
    #[test]
    fn bateria_en_partes_con_apagado() {
        let dir = std::env::temp_dir().join(format!("qdaw-partes-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Stereo")).unwrap();
        std::fs::create_dir_all(dir.join("Data")).unwrap();
        wav(&dir.join("a.wav"), 48_000);
        wav(&dir.join("b  1.wav"), 48_000);
        std::fs::write(dir.join("Data/macro.txt"), "#define $tom 45  #define $platillo 49\n#define $ext wav\n#define $dir ..\n<control>\ndefault_path=$dir/\n").unwrap();
        std::fs::write(dir.join("Data/global.txt"), "<global>\nloop_mode=one_shot\n").unwrap();
        std::fs::write(dir.join("Data/tom.txt"), "<group> #include \"../Data/region.txt\"\n").unwrap();
        std::fs::write(dir.join("Data/region.txt"), "//-------\n#define $n Tom\ngroup_label=$n\ngroup=1 note_polyphony=1\nkey=$tom\n<region> sample=a.$ext\n<region> sample=b  1.$ext pan=100").unwrap();
        std::fs::write(
            dir.join("Data/platillo.txt"),
            "<group> key=$platillo group=2 off_by=3 off_time=0.05\n<region> sample=a.$ext\n<group> group=3 sample=*silence\n<region> key=$platillo locc130=127 hicc130=127\n<region> key=62",
        )
        .unwrap();
        std::fs::write(
            dir.join("Stereo/k.sfz"),
            "#include \"../Data/macro.txt\"\n#include \"../Data/global.txt\" #include \"../Data/tom.txt\"\n#include \"../Data/global.txt\" #include \"../Data/platillo.txt\"\n",
        )
        .unwrap();
        let s = Sampler::load(&dir.join("Stereo/k.sfz"), 48_000).unwrap();
        let _ = std::fs::remove_dir_all(dir);
        assert_eq!(s.zones.len(), 4, "dos capas del tom, el platillo y la tecla que lo apaga");
        assert!(s.zones.iter().all(|z| z.one_shot), "todas heredan lo global");
        assert_eq!(s.key_names, [(45, "Tom".to_string())]);
        let toca = |n: u8| {
            s.render(&mut vec![[0f32; 2]; 4800], &[(0, [0x90, n, 120])], 48_000.0, true, 0, false);
            s.voces_activas()
        };
        assert_eq!(toca(45), 2);
        assert_eq!(toca(45), 2, "el segundo golpe apaga al primero, no a su propia capa");
        assert_eq!(toca(49), 3);
        assert_eq!(toca(62), 2, "la tecla muda apaga el platillo y no el tom");
    }

    /// Una librería que trae varios instrumentos y elige uno con un control, con las teclas en
    /// `<master>`, sin seguir la tecla y con turnos: carga solo el elegido, suena solo en sus teclas
    /// y alterna las grabaciones de a una.
    #[test]
    fn controles_master_y_turnos() {
        let dir = std::env::temp_dir().join(format!("qdaw-controles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        wav(&dir.join("a.wav"), 9_600);
        std::fs::write(
            dir.join("k.sfz"),
            "<control>\nlabel_cc100=Main Select\nlabel_cc101=Vol\nlabel_cc33=Nada\nset_cc100=2\nset_cc101=127\nset_cc51=127\n<global>\nloop_mode=one_shot\npitch_keytrack=0\ntune=-1200\ntune_cc51=1200\nseq_length=2\nampeg_decay=0.05\nampeg_sustain_oncc109=-100\n\
             <master>\nlocc100=1\nhicc100=1\nkey=38\n<region>\nsample=no-existe.wav\n\
             <master>\nlocc100=2\nhicc100=2\nlokey=38\nhikey=40\namplitude_cc101=100\namplitude_curvecc101=11\n\
             <group>\nhivel=127\n<region>\nsample=a.wav\npan=-100\n<region>\nsample=a.wav\npan=100\nseq_position=2\n\
             <curve>curve_index=11\nv000=0\nv127=0.5\n",
        )
        .unwrap();
        let s = Sampler::load(&dir.join("k.sfz"), 48_000).unwrap();
        assert_eq!((s.zones.len(), s.rango()), (2, Some((38, 40))));
        assert!((s.zones[0].gain - 0.5).abs() < 1e-3, "curva propia");
        let golpe = |n: u8| {
            s.state.lock().unwrap().voices.iter_mut().for_each(|v| v.active = false);
            let mut out = vec![[0f32; 2]; 4800];
            s.render(&mut out, &[(0, [0x90, n, 127])], 48_000.0, true, 0, true);
            let pico = |c: usize, a: usize| out[a..].iter().fold(0f32, |m, x| m.max(x[c].abs()));
            (pico(0, 0) > 0.1, pico(1, 0) > 0.1, pico(0, 4000).max(pico(1, 4000)) > 0.1, s.voces_activas())
        };
        assert_eq!(golpe(38), (true, false, true, 1), "primer turno; se sostiene");
        assert_eq!(golpe(40), (false, true, true, 1), "segundo turno");
        assert_eq!(golpe(38), (true, false, true, 1), "vuelve al primero");
        assert_eq!(s.state.lock().unwrap().voices.iter().find(|v| v.active).map(|v| v.step), Some(1.0), "sin seguir la tecla y con la afinación del control");
        assert_eq!(golpe(60).3, 0, "fuera de sus teclas no suena");
        // Los controles con nombre: uno elige el tambor (con sus opciones) y otro es una perilla; el
        // que no hace nada no se ofrece.
        let c: Vec<_> = s.controles.iter().map(|c| (c.n, c.nombre.as_str(), c.defecto, c.opciones.iter().map(|o| o.0).collect::<Vec<_>>())).collect();
        assert_eq!(c, vec![(100, "Main Select", 2.0, vec![1.0, 2.0]), (101, "Vol", 127.0, vec![])]);
        let otro = Sampler::load_con(&dir.join("k.sfz"), 48_000, &Controles::from([(101, 64.0)]), Some(&s)).unwrap();
        assert!((otro.zones[0].gain - 0.252).abs() < 1e-2, "el control baja el volumen");
        assert!(Arc::ptr_eq(&otro.zones[0].data, &s.zones[0].data), "sin volver a leer la muestra");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn multisalida_por_pieza() {
        let dir = std::env::temp_dir().join(format!("qdaw-salidas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        wav(&dir.join("a.wav"), 48_000);
        std::fs::write(dir.join("k.sfz"), "<global> loop_mode=one_shot\n<group> key=36\n<region> sample=a.wav\n<group> key=38\n<region> sample=a.wav\n").unwrap();
        let s = Sampler::load(&dir.join("k.sfz"), 48_000).unwrap();
        // La caja va al canal 1; el bombo queda en la salida de la pista.
        let mut ruta = [0u8; 128];
        ruta[38] = 1;
        let (mut out, mut extra) = (vec![[0f32; 2]; 1024], vec![vec![[0f32; 2]; 1024]]);
        s.render_salidas(&mut out, &mut extra, &ruta, &[(0, [0x90, 38, 120])], 48_000.0, true, 0, true);
        let pico = |b: &[[f32; 2]]| b.iter().map(|x| x[0].abs()).fold(0.0, f32::max);
        assert!(pico(&out) < 1e-6 && pico(&extra[0]) > 0.1, "la caja suena solo en su canal");
        let (mut out, mut extra) = (vec![[0f32; 2]; 1024], vec![vec![[0f32; 2]; 1024]]);
        s.render_salidas(&mut out, &mut extra, &ruta, &[(0, [0x90, 36, 120])], 48_000.0, true, 1024, true);
        assert!(pico(&out) > 0.1, "el bombo sigue en la pista");
        let _ = std::fs::remove_dir_all(dir);
    }
}


