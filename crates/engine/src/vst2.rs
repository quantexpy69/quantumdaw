//! Plugins VST 2.4 de terceros (efectos e instrumentos).
//!
//! Se usa la interfaz binaria pública de VST 2 (la estructura `AEffect`, los códigos del
//! "dispatcher" y la llamada de vuelta al anfitrión) con definiciones propias: no hace falta el SDK.
//!
//! - **Catálogo**: un VST2 no trae un archivo con sus datos; para saber su nombre y si es un
//!   instrumento hay que abrirlo. Cada uno se abre en **otro proceso** (el mismo programa con
//!   `--quantum-escanear-vst2 <ruta>`, ver [`atender_escaneo`]): si un plugin roto se cae al abrirse,
//!   se cae ese proceso y no QUANTUM. Lo encontrado se recuerda en un archivo (ruta + fecha), así la
//!   próxima vez no se vuelve a probar.
//! - **Proceso**: el plugin vive detrás de un `Mutex`; el hilo de audio lo toma sin esperar (si la
//!   interfaz lo está usando, ese bloque sale sin el plugin, como con VST3).
//! - **Parámetros**: los del plugin (0..1) se muestran como perillas; al moverlas se le pasan en el
//!   siguiente bloque.
//! - **Estado**: si el plugin guarda su estado en un bloque de datos ("chunk"), va en el proyecto.
use crate::{MidiEvent, lv2::Categoria};
use std::{
    ffi::{CStr, c_char, c_void},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

// ── Interfaz binaria de VST 2.4 ──

type Dispatcher = unsafe extern "C" fn(*mut AEffect, i32, i32, isize, *mut c_void, f32) -> isize;
type Proceso = unsafe extern "C" fn(*mut AEffect, *const *const f32, *mut *mut f32, i32);
type FijarParam = unsafe extern "C" fn(*mut AEffect, i32, f32);
type LeerParam = unsafe extern "C" fn(*mut AEffect, i32) -> f32;
type Anfitrion = unsafe extern "C" fn(*mut AEffect, i32, i32, isize, *mut c_void, f32) -> isize;

#[repr(C)]
struct AEffect {
    magic: i32,
    dispatcher: Dispatcher,
    _process: *const c_void,
    set_parameter: FijarParam,
    get_parameter: LeerParam,
    num_programs: i32,
    num_params: i32,
    num_inputs: i32,
    num_outputs: i32,
    flags: i32,
    _reservado1: isize,
    _reservado2: isize,
    initial_delay: i32,
    _real_qualities: i32,
    _off_qualities: i32,
    _io_ratio: f32,
    _object: *mut c_void,
    user: *mut c_void,
    unique_id: i32,
    version: i32,
    process_replacing: Option<Proceso>,
    _process_double: *const c_void,
    _futuro: [u8; 56],
}

const MAGIA: i32 = i32::from_be_bytes(*b"VstP");

// Pedidos al plugin.
const EFF_OPEN: i32 = 0;
const EFF_CLOSE: i32 = 1;
const EFF_GET_PARAM_LABEL: i32 = 6;
const EFF_GET_PARAM_DISPLAY: i32 = 7;
const EFF_GET_PARAM_NAME: i32 = 8;
const EFF_SET_SAMPLE_RATE: i32 = 10;
const EFF_SET_BLOCK_SIZE: i32 = 11;
const EFF_MAINS_CHANGED: i32 = 12;
const EFF_GET_CHUNK: i32 = 23;
const EFF_SET_CHUNK: i32 = 24;
const EFF_PROCESS_EVENTS: i32 = 25;
const EFF_GET_PLUG_CATEGORY: i32 = 35;
const EFF_GET_EFFECT_NAME: i32 = 45;
const EFF_GET_VENDOR_STRING: i32 = 47;
const EFF_GET_PRODUCT_STRING: i32 = 48;
const EFF_START_PROCESS: i32 = 71;
const EFF_STOP_PROCESS: i32 = 72;

const FLAG_CAN_REPLACING: i32 = 1 << 4;
const FLAG_PROGRAM_CHUNKS: i32 = 1 << 5;
const FLAG_IS_SYNTH: i32 = 1 << 8;

// Pedidos del plugin al anfitrión.
const AM_AUTOMATE: i32 = 0;
const AM_VERSION: i32 = 1;
const AM_CURRENT_ID: i32 = 2;
const AM_IDLE: i32 = 3;
const AM_GET_TIME: i32 = 7;
const AM_IO_CHANGED: i32 = 13;
const AM_GET_SAMPLE_RATE: i32 = 16;
const AM_GET_BLOCK_SIZE: i32 = 17;
const AM_GET_CURRENT_PROCESS_LEVEL: i32 = 23;
const AM_GET_VENDOR_STRING: i32 = 32;
const AM_GET_PRODUCT_STRING: i32 = 33;
const AM_GET_VENDOR_VERSION: i32 = 34;
const AM_CAN_DO: i32 = 37;
const AM_GET_LANGUAGE: i32 = 38;
const AM_UPDATE_DISPLAY: i32 = 42;
const AM_BEGIN_EDIT: i32 = 43;
const AM_END_EDIT: i32 = 44;

/// Evento MIDI de VST 2 (32 bytes).
#[repr(C)]
#[derive(Clone, Copy)]
struct VstMidiEvent {
    tipo: i32,
    tamano: i32,
    delta_frames: i32,
    flags: i32,
    note_length: i32,
    note_offset: i32,
    midi_data: [u8; 4],
    detune: i8,
    note_off_velocity: i8,
    _r1: i8,
    _r2: i8,
}

/// Lista de eventos de un bloque (`VstEvents` con lugar fijo para `MAX_EVENTOS`).
#[repr(C)]
struct VstEvents {
    num_events: i32,
    _reservado: isize,
    events: [*mut VstMidiEvent; MAX_EVENTOS],
}

const MAX_EVENTOS: usize = 256;

/// Datos de tiempo que el plugin puede pedir (`VstTimeInfo`).
#[repr(C)]
#[derive(Default)]
struct VstTimeInfo {
    sample_pos: f64,
    sample_rate: f64,
    nano_seconds: f64,
    ppq_pos: f64,
    tempo: f64,
    bar_start_pos: f64,
    cycle_start_pos: f64,
    cycle_end_pos: f64,
    time_sig_numerator: i32,
    time_sig_denominator: i32,
    smpte_offset: i32,
    smpte_frame_rate: i32,
    samples_to_next_clock: i32,
    flags: i32,
}

/// Lo que el anfitrión sabe de cada plugin abierto (en `AEffect::user`).
struct Contexto {
    sample_rate: f32,
    tiempo: VstTimeInfo,
}

/// Escribe `texto` (terminado en cero) en el búfer del plugin, de como mucho `max` bytes.
unsafe fn escribir_c(ptr: *mut c_void, texto: &str, max: usize) {
    if ptr.is_null() {
        return;
    }
    let b = texto.as_bytes();
    let n = b.len().min(max - 1);
    unsafe {
        std::ptr::copy_nonoverlapping(b.as_ptr(), ptr as *mut u8, n);
        *(ptr as *mut u8).add(n) = 0;
    }
}

/// Llamada de vuelta: lo que el plugin le pregunta o le avisa a QUANTUM.
unsafe extern "C" fn anfitrion(efecto: *mut AEffect, opcode: i32, _index: i32, _value: isize, ptr: *mut c_void, _opt: f32) -> isize {
    let ctx = if efecto.is_null() { std::ptr::null_mut() } else { unsafe { (*efecto).user as *mut Contexto } };
    match opcode {
        AM_VERSION => 2400,
        AM_CURRENT_ID => 0,
        AM_GET_SAMPLE_RATE => {
            if ctx.is_null() {
                48_000
            } else {
                unsafe { (*ctx).sample_rate as isize }
            }
        }
        AM_GET_BLOCK_SIZE => crate::BLOCK as isize,
        AM_GET_TIME => {
            if ctx.is_null() {
                0
            } else {
                unsafe { &mut (*ctx).tiempo as *mut VstTimeInfo as isize }
            }
        }
        // 2 = en tiempo real.
        AM_GET_CURRENT_PROCESS_LEVEL => 2,
        AM_GET_VENDOR_STRING => {
            unsafe { escribir_c(ptr, "QUANTEX", 64) };
            1
        }
        AM_GET_PRODUCT_STRING => {
            unsafe { escribir_c(ptr, "QUANTUM", 64) };
            1
        }
        AM_GET_VENDOR_VERSION => 1000,
        AM_CAN_DO => {
            let pide = if ptr.is_null() { "" } else { unsafe { CStr::from_ptr(ptr as *const c_char) }.to_str().unwrap_or("") };
            matches!(pide, "sendVstEvents" | "sendVstMidiEvent" | "receiveVstEvents" | "receiveVstMidiEvent" | "sendVstTimeInfo" | "sizeWindow" | "startStopProcess") as isize
        }
        // 1 = inglés (los plugins no conocen el español).
        AM_GET_LANGUAGE => 1,
        AM_AUTOMATE | AM_IDLE | AM_IO_CHANGED | AM_UPDATE_DISPLAY | AM_BEGIN_EDIT | AM_END_EDIT => 0,
        _ => 0,
    }
}

// ── Catálogo ──

/// Un plugin VST2 del catálogo.
#[derive(Debug, Clone)]
pub struct Info {
    pub ruta: PathBuf,
    pub nombre: String,
    pub marca: String,
    pub instrumento: bool,
    pub categoria: Categoria,
}

impl Info {
    /// Lo que se guarda en el proyecto: «vst2:<ruta>».
    pub fn clave(&self) -> String {
        format!("vst2:{}", self.ruta.display())
    }
}

static CARPETAS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static CACHE: Mutex<Option<PathBuf>> = Mutex::new(None);
static CATALOGO: Mutex<Option<Arc<Vec<Arc<Info>>>>> = Mutex::new(None);

/// Carpetas propias donde también se buscan plugins VST2.
pub fn carpetas(dirs: &[PathBuf]) {
    if let Ok(mut c) = CARPETAS.lock() {
        *c = dirs.to_vec();
    }
}

/// Archivo donde se recuerda lo encontrado en cada plugin (para no volver a abrirlo).
pub fn archivo_cache(ruta: PathBuf) {
    if let Ok(mut c) = CACHE.lock() {
        *c = Some(ruta);
    }
}

/// Rutas estándar de VST2 en cada sistema (y las de la variable `VST_PATH`).
fn rutas_estandar() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mut v: Vec<PathBuf> = std::env::var_os("VST_PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if cfg!(target_os = "linux") {
        v.extend([home.join(".vst"), home.join(".lxvst"), "/usr/lib/vst".into(), "/usr/lib/lxvst".into(), "/usr/local/lib/vst".into(), "/usr/local/lib/lxvst".into(), "/usr/lib64/vst".into(), "/usr/lib64/lxvst".into()]);
    } else if cfg!(target_os = "macos") {
        v.extend([home.join("Library/Audio/Plug-Ins/VST"), "/Library/Audio/Plug-Ins/VST".into()]);
    } else {
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(|| "C:\\Program Files".into());
        let comunes = std::env::var_os("CommonProgramFiles").map(PathBuf::from).unwrap_or_else(|| "C:\\Program Files\\Common Files".into());
        v.extend([pf.join("VSTPlugins"), pf.join("Steinberg\\VstPlugins"), comunes.join("VST2"), comunes.join("Steinberg\\VST2")]);
    }
    v
}

/// ¿Es un archivo de plugin VST2 de este sistema?
fn es_plugin(p: &Path) -> bool {
    let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if cfg!(target_os = "macos") {
        n.ends_with(".vst")
    } else if cfg!(windows) {
        n.ends_with(".dll")
    } else {
        // Las bibliotecas internas de algunos paquetes (p. ej. «…-core-1.2.so») no son plugins.
        n.ends_with(".so") && !n.contains("-core-") && !n.starts_with("lib")
    }
}

fn archivos(dir: &Path, nivel: usize, v: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut hijos: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    hijos.sort();
    for p in hijos {
        let nombre = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if nombre.starts_with('.') {
            continue;
        }
        if es_plugin(&p) {
            v.push(p);
        } else if p.is_dir() && nivel < 5 {
            archivos(&p, nivel + 1, v);
        }
    }
}

/// Lo recordado de cada archivo: (ruta, fecha de modificación, datos o nada si no era un plugin).
type Recordado = Vec<(String, u64, Option<(String, String, bool, String)>)>;

fn fecha(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

fn categoria_de(texto: &str, instrumento: bool) -> Categoria {
    let s = texto.to_lowercase();
    match () {
        _ if instrumento && s.contains("drum") => Categoria::Bateria,
        _ if instrumento && s.contains("sampl") => Categoria::Sampler,
        _ if instrumento => Categoria::Sintetizador,
        _ if s.contains("reverb") || s.contains("reflections") => Categoria::Reverb,
        _ if s.contains("delay") || s.contains("echo") => Categoria::Delay,
        _ if s.contains("comp") || s.contains("limit") || s.contains("gate") || s.contains("expander") || s.contains("dynamic") => Categoria::Dinamica,
        _ if s.contains("eq") || s.contains("filter") => Categoria::Eq,
        _ if s.contains("distort") || s.contains("saturat") || s.contains("clip") => Categoria::Distorsion,
        _ if s.contains("chorus") || s.contains("flang") || s.contains("phaser") => Categoria::Modulacion,
        _ if s.contains("analy") || s.contains("meter") || s.contains("scope") || s.contains("spectrum") => Categoria::Analisis,
        _ => Categoria::Utilidad,
    }
}

/// Catálogo de plugins VST2 (se busca la primera vez y se recuerda hasta `recargar`). Los que no se
/// conocen se abren uno por uno en otro proceso; los ya vistos salen del archivo de la caché.
pub fn catalogo() -> Arc<Vec<Arc<Info>>> {
    if let Some(c) = CATALOGO.lock().ok().and_then(|c| c.clone()) {
        return c;
    }
    let mut rutas = Vec::new();
    let mut dirs = rutas_estandar();
    dirs.extend(CARPETAS.lock().map(|c| c.clone()).unwrap_or_default());
    for d in dirs {
        archivos(&d, 0, &mut rutas);
    }
    rutas.sort();
    rutas.dedup();
    let cache = CACHE.lock().ok().and_then(|c| c.clone());
    let mut recordado: Recordado = cache.as_ref().and_then(|c| std::fs::read(c).ok()).and_then(|b| serde_json::from_slice(&b).ok()).map(|v: serde_json::Value| leer_cache(&v)).unwrap_or_default();
    let mut lista = Vec::new();
    let mut cambio = false;
    for ruta in rutas {
        let clave = ruta.to_string_lossy().to_string();
        let f = fecha(&ruta);
        let datos = match recordado.iter().find(|r| r.0 == clave && r.1 == f) {
            Some(r) => r.2.clone(),
            None => {
                let d = escanear_aparte(&ruta);
                recordado.retain(|r| r.0 != clave);
                recordado.push((clave, f, d.clone()));
                cambio = true;
                d
            }
        };
        if let Some((nombre, marca, instrumento, cat)) = datos {
            lista.push(Arc::new(Info { categoria: categoria_de(&format!("{cat} {nombre}"), instrumento), ruta, nombre, marca, instrumento }));
        }
    }
    if cambio && let Some(c) = cache {
        let _ = std::fs::create_dir_all(c.parent().unwrap_or(Path::new(".")));
        let _ = std::fs::write(c, escribir_cache(&recordado).to_string());
    }
    lista.sort_by_key(|i| i.nombre.to_lowercase());
    let c = Arc::new(lista);
    if let Ok(mut g) = CATALOGO.lock() {
        *g = Some(c.clone());
    }
    c
}

fn leer_cache(v: &serde_json::Value) -> Recordado {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let ruta = r["ruta"].as_str()?.to_string();
            let f = r["fecha"].as_u64()?;
            let datos = r.get("nombre").and_then(|n| n.as_str()).map(|n| (n.to_string(), r["marca"].as_str().unwrap_or("").to_string(), r["instrumento"].as_bool().unwrap_or(false), r["categoria"].as_str().unwrap_or("").to_string()));
            Some((ruta, f, datos))
        })
        .collect()
}

fn escribir_cache(r: &Recordado) -> serde_json::Value {
    serde_json::Value::Array(
        r.iter()
            .map(|(ruta, f, d)| match d {
                Some((n, m, i, c)) => serde_json::json!({ "ruta": ruta, "fecha": f, "nombre": n, "marca": m, "instrumento": i, "categoria": c }),
                None => serde_json::json!({ "ruta": ruta, "fecha": f }),
            })
            .collect(),
    )
}

/// Vuelve a buscar en la próxima llamada a `catalogo`.
pub fn recargar() {
    if let Ok(mut c) = CATALOGO.lock() {
        *c = None;
    }
}

pub fn info(clave: &str) -> Option<Arc<Info>> {
    let ruta = clave.strip_prefix("vst2:").unwrap_or(clave);
    if let Some(i) = catalogo().iter().find(|i| i.ruta.to_string_lossy() == ruta) {
        return Some(i.clone());
    }
    // Un plugin que no está en las carpetas conocidas pero sí en esa ruta (proyecto de otra máquina).
    let p = PathBuf::from(ruta);
    p.exists().then(|| {
        let (nombre, marca, instrumento, cat) = escanear_aparte(&p).unwrap_or_else(|| (p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), String::new(), false, String::new()));
        Arc::new(Info { categoria: categoria_de(&format!("{cat} {nombre}"), instrumento), ruta: p, nombre, marca, instrumento })
    })
}

const ARG_ESCANEO: &str = "--quantum-escanear-vst2";

/// Abre el plugin en otro proceso y devuelve (nombre, marca, instrumento, categoría), o nada si no
/// es un plugin VST2 (o se cae al abrirse, o tarda más de 10 s).
fn escanear_aparte(ruta: &Path) -> Option<(String, String, bool, String)> {
    let exe = std::env::current_exe().ok()?;
    let mut hijo = std::process::Command::new(exe).arg(ARG_ESCANEO).arg(ruta).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().ok()?;
    let fin = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < fin => std::thread::sleep(std::time::Duration::from_millis(10)),
            _ => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                return None;
            }
        }
    }
    let mut salida = String::new();
    std::io::Read::read_to_string(&mut hijo.stdout.take()?, &mut salida).ok()?;
    let v: serde_json::Value = serde_json::from_str(salida.lines().rev().find(|l| l.starts_with('{'))?).ok()?;
    Some((v["nombre"].as_str()?.to_string(), v["marca"].as_str().unwrap_or("").to_string(), v["instrumento"].as_bool().unwrap_or(false), v["categoria"].as_str().unwrap_or("").to_string()))
}

/// Llamar al principio de `main`: si este proceso se abrió para probar un plugin VST2, lo prueba,
/// escribe lo que encontró y termina.
pub fn atender_escaneo() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args.len() != 3 || args[1] != ARG_ESCANEO {
        return;
    }
    let ruta = PathBuf::from(&args[2]);
    let r = Instancia::abrir(&ruta, 48_000).map(|p| {
        let nombre = p.texto(EFF_GET_EFFECT_NAME, 64).filter(|n| !n.trim().is_empty()).or_else(|| p.texto(EFF_GET_PRODUCT_STRING, 64)).unwrap_or_else(|| ruta.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
        let marca = p.texto(EFF_GET_VENDOR_STRING, 64).unwrap_or_default();
        // Categoría VST2: 2 = instrumento; o la marca de "es sintetizador".
        let cat = p.llamar(EFF_GET_PLUG_CATEGORY, 0, 0, std::ptr::null_mut(), 0.0);
        let instrumento = cat == 2 || p.flags() & FLAG_IS_SYNTH != 0;
        serde_json::json!({ "nombre": nombre.trim(), "marca": marca.trim(), "instrumento": instrumento, "categoria": if cat == 2 { "synth" } else { "" } })
    });
    match r {
        Ok(v) => println!("{v}"),
        Err(e) => eprintln!("{e}"),
    }
    std::process::exit(0);
}

// ── Un plugin abierto ──

/// La biblioteca del plugin y su `AEffect` (se usan detrás de un `Mutex`).
struct Plugin {
    efecto: *mut AEffect,
    _contexto: Box<Contexto>,
    // Va al final: la biblioteca se descarga después de cerrar el plugin.
    _lib: libloading::Library,
}

// El plugin solo se usa de a un hilo por vez (siempre detrás de su `Mutex`).
unsafe impl Send for Plugin {}

impl Plugin {
    fn llamar(&self, op: i32, index: i32, value: isize, ptr: *mut c_void, opt: f32) -> isize {
        unsafe { ((*self.efecto).dispatcher)(self.efecto, op, index, value, ptr, opt) }
    }
    fn flags(&self) -> i32 {
        unsafe { (*self.efecto).flags }
    }
    /// Un texto que el plugin escribe en un búfer.
    fn texto(&self, op: i32, max: usize) -> Option<String> {
        self.texto_de(op, 0, max)
    }
    fn texto_de(&self, op: i32, index: i32, max: usize) -> Option<String> {
        let mut b = vec![0u8; max.max(256)];
        self.llamar(op, index, 0, b.as_mut_ptr() as *mut c_void, 0.0);
        let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        let s = String::from_utf8_lossy(&b[..n]).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}

impl Drop for Plugin {
    fn drop(&mut self) {
        self.llamar(EFF_STOP_PROCESS, 0, 0, std::ptr::null_mut(), 0.0);
        self.llamar(EFF_MAINS_CHANGED, 0, 0, std::ptr::null_mut(), 0.0);
        self.llamar(EFF_CLOSE, 0, 0, std::ptr::null_mut(), 0.0);
    }
}

/// Búferes de trabajo del hilo de audio (sin pedir memoria al procesar).
// Los punteros de la lista de eventos apuntan a `eventos`, de esta misma estructura (siempre detrás
// de su `Mutex`).
unsafe impl Send for Trabajo {}

struct Trabajo {
    entradas: Vec<Vec<f32>>,
    salidas: Vec<Vec<f32>>,
    eventos: Box<[VstMidiEvent; MAX_EVENTOS]>,
    lista: Box<VstEvents>,
    /// Último valor que se le pasó a cada parámetro.
    enviados: Vec<f32>,
}

/// Un plugin VST2 abierto.
pub struct Instancia {
    pub info: Arc<Info>,
    plugin: Mutex<Plugin>,
    trabajo: Mutex<Trabajo>,
    /// Notas que llegaron mientras la ventana del plugin lo tenía ocupado (van en el bloque siguiente).
    pendientes: Mutex<crate::NotasPendientes>,
    /// Nombre de cada parámetro (para las perillas).
    pub parametros: Vec<String>,
    /// Valores al abrir (para el botón de restablecer).
    pub iniciales: Vec<f32>,
    pub entradas: usize,
    pub salidas: usize,
    pub latencia: u32,
}

/// Archivo con el código del plugin (en macOS, dentro del paquete `.vst`).
fn biblioteca(ruta: &Path) -> PathBuf {
    if cfg!(target_os = "macos") && ruta.is_dir() {
        let macos = ruta.join("Contents/MacOS");
        if let Some(p) = std::fs::read_dir(&macos).ok().and_then(|mut d| d.find_map(|e| e.ok().map(|e| e.path()))) {
            return p;
        }
    }
    ruta.to_path_buf()
}

impl Instancia {
    /// Abre la biblioteca y crea el plugin (sin empezar a procesar).
    fn abrir(ruta: &Path, sample_rate: u32) -> anyhow::Result<Plugin> {
        let lib = unsafe { libloading::Library::new(biblioteca(ruta)) }?;
        type Entrada = unsafe extern "C" fn(Anfitrion) -> *mut AEffect;
        let entrada: Entrada = unsafe {
            match lib.get::<Entrada>(b"VSTPluginMain\0") {
                Ok(f) => *f,
                Err(_) => *lib.get::<Entrada>(b"main\0").map_err(|_| anyhow::anyhow!("no es un plugin VST2"))?,
            }
        };
        let efecto = unsafe { entrada(anfitrion) };
        anyhow::ensure!(!efecto.is_null(), "el plugin no se pudo crear");
        anyhow::ensure!(unsafe { (*efecto).magic } == MAGIA, "no es un plugin VST2");
        let mut contexto = Box::new(Contexto { sample_rate: sample_rate as f32, tiempo: VstTimeInfo { sample_rate: sample_rate as f64, tempo: 120.0, time_sig_numerator: 4, time_sig_denominator: 4, ..Default::default() } });
        unsafe { (*efecto).user = &mut *contexto as *mut Contexto as *mut c_void };
        let p = Plugin { efecto, _contexto: contexto, _lib: lib };
        p.llamar(EFF_OPEN, 0, 0, std::ptr::null_mut(), 0.0);
        p.llamar(EFF_SET_SAMPLE_RATE, 0, 0, std::ptr::null_mut(), sample_rate as f32);
        p.llamar(EFF_SET_BLOCK_SIZE, 0, crate::BLOCK as isize, std::ptr::null_mut(), 0.0);
        Ok(p)
    }

    /// Abre el plugin y lo deja procesando a `sample_rate`.
    pub fn nueva(info: &Arc<Info>, sample_rate: u32) -> anyhow::Result<Self> {
        let p = Self::abrir(&info.ruta, sample_rate)?;
        anyhow::ensure!(unsafe { (*p.efecto).process_replacing.is_some() } && p.flags() & FLAG_CAN_REPLACING != 0, "el plugin es demasiado viejo (no procesa en reemplazo)");
        let (entradas, salidas, n_params, latencia) = unsafe { ((*p.efecto).num_inputs.max(0) as usize, (*p.efecto).num_outputs.max(0) as usize, (*p.efecto).num_params.max(0) as usize, (*p.efecto).initial_delay.max(0) as u32) };
        let parametros: Vec<String> = (0..n_params as i32).map(|k| p.texto_de(EFF_GET_PARAM_NAME, k, 64).unwrap_or_else(|| format!("Parámetro {}", k + 1))).collect();
        let iniciales: Vec<f32> = (0..n_params as i32).map(|k| unsafe { ((*p.efecto).get_parameter)(p.efecto, k) }).collect();
        p.llamar(EFF_MAINS_CHANGED, 0, 1, std::ptr::null_mut(), 0.0);
        p.llamar(EFF_START_PROCESS, 0, 0, std::ptr::null_mut(), 0.0);
        let mut lista = Box::new(VstEvents { num_events: 0, _reservado: 0, events: [std::ptr::null_mut(); MAX_EVENTOS] });
        let mut eventos = Box::new([VstMidiEvent { tipo: 1, tamano: 32, delta_frames: 0, flags: 0, note_length: 0, note_offset: 0, midi_data: [0; 4], detune: 0, note_off_velocity: 0, _r1: 0, _r2: 0 }; MAX_EVENTOS]);
        for (k, e) in eventos.iter_mut().enumerate() {
            lista.events[k] = e as *mut VstMidiEvent;
        }
        let trabajo = Trabajo { entradas: vec![vec![0.0; crate::BLOCK]; entradas], salidas: vec![vec![0.0; crate::BLOCK]; salidas.max(1)], eventos, lista, enviados: iniciales.clone() };
        Ok(Self { info: info.clone(), plugin: Mutex::new(p), trabajo: Mutex::new(trabajo), pendientes: Default::default(), parametros, iniciales, entradas, salidas, latencia })
    }

    /// Texto del valor de un parámetro según el plugin (p. ej. «-6.0 dB»).
    pub fn texto_parametro(&self, k: usize) -> Option<String> {
        let p = self.plugin.lock().ok()?;
        let valor = p.texto_de(EFF_GET_PARAM_DISPLAY, k as i32, 64)?;
        let unidad = p.texto_de(EFF_GET_PARAM_LABEL, k as i32, 64).unwrap_or_default();
        Some(if unidad.is_empty() { valor } else { format!("{valor} {unidad}") })
    }

    /// Procesa un bloque con los valores de `params` (0..1): los eventos MIDI en su posición y el
    /// audio de `buf`. Los efectos reemplazan `buf`; los instrumentos le suman su sonido.
    pub fn procesar(&self, buf: &mut [[f32; 2]], params: &[crate::AtomicF32], eventos: &[(usize, MidiEvent)], offline: bool) {
        let n = buf.len().min(crate::BLOCK);
        if n == 0 {
            return;
        }
        let (p, t) = if offline { (self.plugin.lock().ok(), self.trabajo.lock().ok()) } else { (self.plugin.try_lock().ok(), self.trabajo.try_lock().ok()) };
        let (Some(p), Some(mut t)) = (p, t) else {
            // Ocupado (la interfaz le está pidiendo algo): las notas esperan al bloque siguiente; si
            // se perdieran, un «soltar nota» perdido deja la nota sonando para siempre.
            if let Ok(mut q) = self.pendientes.try_lock() {
                q.guardar(eventos);
            }
            return;
        };
        let t = &mut *t;
        // Parámetros que cambiaron desde el bloque anterior.
        for (k, a) in params.iter().enumerate().take(t.enviados.len()) {
            let v = a.get().clamp(0.0, 1.0);
            if v != t.enviados[k] {
                t.enviados[k] = v;
                unsafe { ((*p.efecto).set_parameter)(p.efecto, k as i32, v) };
            }
        }
        // Notas y controles del bloque.
        let mut q = self.pendientes.try_lock().ok();
        let previas = q.as_ref().map_or(0, |q| q.len);
        if !eventos.is_empty() || previas > 0 {
            let todos = q.as_ref().map(|q| q.items[..q.len].iter().map(|&e| (0, e))).into_iter().flatten().chain(eventos.iter().copied());
            let mut m = 0;
            for (pos, e) in todos.take(MAX_EVENTOS) {
                let ev = &mut t.eventos[m];
                ev.delta_frames = pos.min(n - 1) as i32;
                ev.midi_data = [e[0], e[1], e[2], 0];
                m += 1;
            }
            if let Some(q) = q.as_mut() {
                q.len = 0;
            }
            t.lista.num_events = m as i32;
            p.llamar(EFF_PROCESS_EVENTS, 0, 0, &mut *t.lista as *mut VstEvents as *mut c_void, 0.0);
        }
        // Audio: estéreo de QUANTUM ↔ los canales del plugin (mono se duplica).
        for (c, ent) in t.entradas.iter_mut().enumerate() {
            for (i, s) in ent[..n].iter_mut().enumerate() {
                *s = buf[i][c.min(1)];
            }
        }
        for s in t.salidas.iter_mut() {
            s[..n].fill(0.0);
        }
        let ins: Vec<*const f32> = t.entradas.iter().map(|v| v.as_ptr()).collect();
        let mut outs: Vec<*mut f32> = t.salidas.iter_mut().map(|v| v.as_mut_ptr()).collect();
        if let Some(proc_) = unsafe { (*p.efecto).process_replacing } {
            unsafe { proc_(p.efecto, ins.as_ptr(), outs.as_mut_ptr(), n as i32) };
        }
        let instrumento = self.info.instrumento;
        let (l, r) = (0, if t.salidas.len() > 1 { 1 } else { 0 });
        for (i, f) in buf[..n].iter_mut().enumerate() {
            let (a, b) = (t.salidas[l][i], t.salidas[r][i]);
            if instrumento {
                f[0] += a;
                f[1] += b;
            } else {
                *f = [a, b];
            }
        }
    }

    /// Estado del plugin para el proyecto (si lo guarda en un bloque de datos).
    pub fn estado(&self) -> Option<Vec<u8>> {
        let p = self.plugin.lock().ok()?;
        if p.flags() & FLAG_PROGRAM_CHUNKS == 0 {
            return None;
        }
        let mut datos: *mut c_void = std::ptr::null_mut();
        let n = p.llamar(EFF_GET_CHUNK, 0, 0, &mut datos as *mut *mut c_void as *mut c_void, 0.0);
        (n > 0 && !datos.is_null()).then(|| unsafe { std::slice::from_raw_parts(datos as *const u8, n as usize) }.to_vec())
    }

    pub fn cargar_estado(&self, datos: &[u8]) -> bool {
        let Ok(p) = self.plugin.lock() else { return false };
        if p.flags() & FLAG_PROGRAM_CHUNKS == 0 || datos.is_empty() {
            return false;
        }
        let mut copia = datos.to_vec();
        p.llamar(EFF_SET_CHUNK, 0, copia.len() as isize, copia.as_mut_ptr() as *mut c_void, 0.0);
        true
    }

    /// Valor actual de cada parámetro según el plugin (tras cargar su estado).
    pub fn valores(&self) -> Vec<f32> {
        let Ok(p) = self.plugin.lock() else { return vec![] };
        (0..self.parametros.len() as i32).map(|k| unsafe { ((*p.efecto).get_parameter)(p.efecto, k) }).collect()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn tamanos_de_la_interfaz_binaria() {
        // Lo que dicen los encabezados de VST 2.4 en 64 bits.
        assert_eq!(std::mem::size_of::<VstMidiEvent>(), 32);
        assert_eq!(std::mem::offset_of!(AEffect, process_replacing), 120);
        assert_eq!(std::mem::offset_of!(AEffect, user), 104);
        assert_eq!(std::mem::offset_of!(VstEvents, events), 16);
    }

    #[test]
    fn solo_archivos_de_plugin() {
        if cfg!(target_os = "linux") {
            assert!(es_plugin(Path::new("/x/DragonflyHallReverb-vst.so")));
            assert!(!es_plugin(Path::new("/x/lsp-plugins-vst-core-1.2.27.so")));
            assert!(!es_plugin(Path::new("/x/leeme.txt")));
        }
    }
}
