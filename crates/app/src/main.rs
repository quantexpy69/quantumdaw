// En Windows la app abre sin ventana de consola.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod acordes;
mod actualizar;
mod analyzer;
mod audioedit;
mod barra;
mod chrome;
mod controlador;
mod creativo;
mod ecualizador;
mod generador;
mod edicion;
mod editor_partitura;
mod exportar;
mod escenario;
mod curves;
mod i18n;
mod informes;
mod icons;
mod inspector;
mod instruments;
mod kits;
mod keys;
mod library;
mod lv2ui;
mod licencias;
mod mastering;
mod midi_archivo;
mod mixer;
mod paleta;
mod patron;
mod pie;
// Plugins QUANTUM Pro: código propietario en `pro/` (repositorio privado), solo con `--features pro`.
#[cfg(feature = "pro")]
#[path = "../../../pro/mod.rs"]
mod pro;
mod partitura;
mod pianoroll;
mod plugins;
mod preferencias;
mod proxies;
mod routing;
mod sesiones;
mod timeline;
mod transcripcion;
mod video;
mod web;
mod welcome;
mod ventanas;
mod widgets;

use eframe::egui::{self, Color32, Event, Key};
use engine::{AudioBuf, AudioConfig, Clip, DeviceInfo, Engine, Fx, FxKind, MidiConnections, MidiEvent, Node, Note, Params, Sampler, Source, Synth};
use i18n::tr;
use project::{AUDIO_DIR, ClipState, Format, FxState, GroupState, PALETTE, Project, RENDER_DIR, TrackKind, TrackState};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

// Tokens de color del tema activo (Ver → Tema). Cada tema define todos sus tonos; el acento se puede
// cambiar aparte (Ver → Acento) sin tocar el resto.
/// Un tema de color: tonos de la interfaz, de más hondo a más elevado, y si es claro.
pub struct Tema {
    pub nombre: &'static str,
    /// Fondo de la ventana y de los carriles.
    pub fondo: Color32,
    /// Paneles (biblioteca, inspector, panel inferior).
    pub panel: Color32,
    /// Controles y cajas sobre los paneles.
    pub elevado: Color32,
    /// Bordes y separadores.
    pub borde: Color32,
    pub texto: Color32,
    pub texto_tenue: Color32,
    /// Acento propio del tema (si no se eligió otro).
    pub acento: Color32,
    /// Fondo hundido de los visores (tiempo, medidores, transporte).
    pub hondo: Color32,
    pub claro: bool,
}

const fn hex(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub const TEMAS: [Tema; 5] = [
    // Estudio (predeterminado): azul pizarra muy oscuro, paneles apenas más claros y acento azul cielo.
    Tema { nombre: "Estudio", fondo: hex(0x13161E), panel: hex(0x151A22), elevado: hex(0x212834), borde: hex(0x29333D), texto: hex(0xD5DBE3), texto_tenue: hex(0x7F8A99), acento: hex(0x4197D0), hondo: hex(0x10161B), claro: false },
    Tema { nombre: "Grafito", fondo: hex(0x1A1A1C), panel: hex(0x252528), elevado: hex(0x303034), borde: hex(0x3E3E44), texto: hex(0xEDEDEF), texto_tenue: hex(0xA3A3AB), acento: hex(0x5B8CFF), hondo: hex(0x141416), claro: false },
    // Marino: azul marino profundo con acento cian.
    Tema { nombre: "Marino", fondo: hex(0x030B21), panel: hex(0x071A33), elevado: hex(0x0B2440), borde: hex(0x16365A), texto: hex(0xDCE8F2), texto_tenue: hex(0x7F98B0), acento: hex(0x3FB6D3), hondo: hex(0x02081A), claro: false },
    // Ébano: grises tostados con acento cobre, para sesiones largas con poca luz.
    Tema { nombre: "Ébano", fondo: hex(0x1B1816), panel: hex(0x221E1B), elevado: hex(0x2E2925), borde: hex(0x3D3631), texto: hex(0xEAE3DC), texto_tenue: hex(0xA0958B), acento: hex(0xD98B4E), hondo: hex(0x141210), claro: false },
    // Estudio claro: grises muy claros con el mismo acento azul, un tono más profundo.
    Tema { nombre: "Estudio claro", fondo: hex(0xE9ECF0), panel: hex(0xF4F6F8), elevado: hex(0xFFFFFF), borde: hex(0xC9CFD6), texto: hex(0x1D232B), texto_tenue: hex(0x5E6874), acento: hex(0x2A78B5), hondo: hex(0xDDE2E8), claro: true },
];

/// Acentos elegibles (Ver → Acento). El primero deja el del tema.
pub const ACENTOS: [(&str, Color32); 7] = [
    ("Del tema", Color32::TRANSPARENT),
    ("Azul", hex(0x4197D0)),
    ("Cian", hex(0x3FB6D3)),
    ("Verde", hex(0x4CB782)),
    ("Cobre", hex(0xD98B4E)),
    ("Violeta", hex(0x8C7CF0)),
    ("Rosa", hex(0xE06C9F)),
];
static TEMA: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static ACENTO: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// El tema en uso.
pub fn tema() -> &'static Tema {
    &TEMAS[TEMA.load(Relaxed).min(TEMAS.len() - 1)]
}
#[allow(non_snake_case)]
fn BG() -> Color32 {
    tema().fondo
}
#[allow(non_snake_case)]
fn PANEL() -> Color32 {
    tema().panel
}
#[allow(non_snake_case)]
fn ELEVATED() -> Color32 {
    tema().elevado
}
#[allow(non_snake_case)]
fn BORDER() -> Color32 {
    tema().borde
}
#[allow(non_snake_case)]
fn TEXT() -> Color32 {
    tema().texto
}
#[allow(non_snake_case)]
fn TEXT_DIM() -> Color32 {
    tema().texto_tenue
}
#[allow(non_snake_case)]
fn ACCENT() -> Color32 {
    match ACENTO.load(Relaxed) {
        0 => tema().acento,
        k => ACENTOS.get(k).map_or(tema().acento, |a| a.1),
    }
}
#[allow(non_snake_case)]
fn HONDO() -> Color32 {
    tema().hondo
}
/// Verde de reproducir (botón de play y cifras del transporte sonando).
const VERDE_PLAY: Color32 = Color32::from_rgb(0x99, 0xD0, 0x44);
const METER: [Color32; 3] = [Color32::from_rgb(0x3D, 0xDC, 0x84), Color32::from_rgb(0xFF, 0xB0, 0x20), Color32::from_rgb(0xFF, 0x4D, 0x4F)];
const AUDIO_EXT: [&str; 7] = ["wav", "flac", "ogg", "mp3", "m4a", "aac", "caf"];
const NOTE_NAMES: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];

fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    PathBuf::from(std::env::var(var).unwrap_or_default())
}

/// Carpeta de una variable de entorno (si existe y no está vacía).
fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Configuración: ~/.config/quantum-daw (Linux), ~/Library/Application Support/Quantum DAW (macOS),
/// %APPDATA%\Quantum DAW (Windows).
fn config_dir() -> PathBuf {
    if cfg!(windows) {
        env_dir("APPDATA").unwrap_or_else(home).join("Quantum DAW")
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support/Quantum DAW")
    } else {
        env_dir("XDG_CONFIG_HOME").unwrap_or_else(|| home().join(".config")).join("quantum-daw")
    }
}

/// Datos (instrumentos descargados): ~/.local/share/quantum-daw (Linux), Application Support (macOS),
/// %LOCALAPPDATA%\Quantum DAW (Windows).
/// Parámetros que se guardan de un efecto: los de un plugin Pro sin licencia vuelven a los de fábrica.
/// Estado de un plugin VST3 para el proyecto (base64; vacío si no es VST3).
fn estado_vst3(f: &Fx) -> String {
    use base64::Engine as _;
    f.vst3.as_ref().and_then(|v| v.estado()).map(|b| base64::engine::general_purpose::STANDARD.encode(b)).unwrap_or_default()
}

/// Restaura en un plugin VST3 el estado guardado en el proyecto.
fn restaurar_vst3(f: &Fx, estado: &str) {
    use base64::Engine as _;
    if let (Some(v), Ok(datos)) = (&f.vst3, base64::engine::general_purpose::STANDARD.decode(estado)) {
        v.cargar_estado(&datos);
    }
}

/// Plugins VST3 abiertos que se reutilizan al recargar el proyecto con otro audio: (pista, ranura
/// (None = instrumento), clave, plugin). La pista `usize::MAX` es el master.
type ReusoVst3 = Vec<(usize, Option<usize>, String, Arc<Fx>)>;

/// Toma de `reuso` el plugin de esa pista y ranura si es el mismo y sigue valiendo (misma frecuencia).
fn tomar_reuso(reuso: &mut ReusoVst3, pista: usize, ranura: Option<usize>, clave: &str, sr: u32) -> Option<Arc<Fx>> {
    let k = reuso.iter().position(|r| r.0 == pista && r.1 == ranura && r.2 == clave && r.3.vst3.as_ref().is_some_and(|v| v.frecuencia() == sr))?;
    Some(reuso.swap_remove(k).3)
}

fn params_guardables(f: &Fx) -> Vec<f32> {
    if engine::pro::licenciado(f.kind) { f.params.iter().map(|p| p.get()).collect() } else { f.defs().iter().map(|d| d.3).collect() }
}

fn data_dir() -> PathBuf {
    if cfg!(windows) {
        env_dir("LOCALAPPDATA").unwrap_or_else(home).join("Quantum DAW")
    } else if cfg!(target_os = "macos") {
        home().join("Library/Application Support/Quantum DAW")
    } else {
        env_dir("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local/share")).join("quantum-daw")
    }
}

/// Programa externo (curl, tar, ffmpeg…); en Windows sin abrir una ventana de consola.
fn comando(programa: &str) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(programa);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// Carpeta por defecto de los proyectos: ~/Documentos/Quantum DAW (fuera del código fuente).
/// Fecha y hora local legibles («08/10/2026 19:45»).
fn now_text() -> String {
    chrono::Local::now().format("%d/%m/%Y %H:%M").to_string()
}

/// Nombre del usuario del sistema (en Linux, el nombre completo si está configurado).
fn user_name() -> String {
    let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
    #[cfg(target_os = "linux")]
    if let Some(full) = comando("getent").args(["passwd", &user]).output().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).split(':').nth(4).map(|s| s.split(',').next().unwrap_or("").trim().to_string())).filter(|s| !s.is_empty()) {
        return full;
    }
    user
}

/// Instrumento de una pista MIDI a la que se le quitó también el Synth: no suena nada.
pub const SIN_INSTRUMENTO: &str = "ninguno";

/// Carpeta (todavía sin crear) para una canción nueva sin guardar: «Mi canción», «Mi canción 2»…
fn cancion_sin_guardar() -> PathBuf {
    let raiz = projects_dir();
    let base = tr("Mi canción");
    (1..).map(|n| if n == 1 { raiz.join(base) } else { raiz.join(format!("{base} {n}")) }).find(|d| !d.exists()).unwrap_or_else(|| raiz.join(base))
}

/// Copias de respaldo que dejaban versiones anteriores («Mi canción.antes-194356»): no se listan.
fn es_copia_vieja(d: &Path) -> bool {
    d.file_name().is_some_and(|n| n.to_string_lossy().contains(".antes-"))
}

fn projects_dir() -> PathBuf {
    let docs = ["Documentos", "Documents"].iter().map(|d| home().join(d)).find(|d| d.is_dir()).unwrap_or_else(home);
    docs.join("Quantum DAW")
}

/// Preferencias del usuario en ~/.config/quantum-daw/config.json.
#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct Config {
    recent: Vec<PathBuf>,
    square: bool,
    show_hdmi: bool,
    midi_port: String,
    /// Altura del panel inferior (mixer, piano roll, analizador).
    bottom_h: f32,
    /// Ancho de la biblioteca y del inspector (0 = por defecto).
    lib_w: f32,
    insp_w: f32,
    /// Barra de menús visible (si no, los menús están en el botón ☰ de la barra superior).
    ver_menus: bool,
    /// Atajos personalizados: comando → "Ctrl+Shift+S"; rueda: acción → modificadores.
    keys: HashMap<String, String>,
    wheel: HashMap<String, String>,
    /// Escala de la interfaz (0 = 1.0).
    ui_scale: f32,
    /// Biblioteca: orden de las secciones, secciones/categorías plegadas y previsualización manual.
    lib_order: Vec<String>,
    /// Secciones y categorías desplegadas (todo empieza cerrado).
    lib_open: Vec<String>,
    preview_manual: bool,
    hide_welcome: bool,
    /// Idioma de la interfaz (0 español, 1 inglés, 2 portugués).
    lang: u8,
    /// Ancho de la columna de cabeceras de pista (0 = por defecto).
    header_w: f32,
    /// Nombre de quien crea los proyectos (se recuerda).
    author: String,
    /// Ventanas flotantes que se muestran separadas del programa (ventanas del sistema).
    separadas: Vec<String>,
    /// Tema de color (índice en `TEMAS`) y acento (índice en `ACENTOS`, 0 = el del tema).
    tema: usize,
    acento: usize,
    /// Ya se pasó a los tres temas actuales (antes había ocho y el índice era otro).
    temas_3: bool,
    /// Compensación de latencia de grabación: sin la medida automática (solo el ajuste) y ajuste fino
    /// (ms, se suma a la medida; negativo corre menos).
    latencia_sin_medir: bool,
    latencia_ajuste_ms: f32,
    /// Metrónomo: volumen del clic y acento del primer tiempo (dB).
    clic_nivel: f32,
    clic_acento: f32,
    /// Plugins del sistema ocultados de la biblioteca.
    hidden_plugins: Vec<PathBuf>,
    /// Carpetas propias con plugins (LV2, VST3, CLAP) e instrumentos SFZ, además de las estándar.
    carpetas_usuario: Vec<PathBuf>,
    /// Controles MIDI de la pista elegida, el master y el transporte: (número de control, destino).
    controles_midi: Vec<(u8, String)>,
    /// Favoritos de la biblioteca ("fx:Compressor", "inst:guitarra-nylon").
    lib_favoritos: Vec<String>,
    /// Claves de licencia de los plugins QUANTUM Pro.
    licencias: Vec<String>,
    /// Trabajar con proxys: las pistas con instrumento o efectos suenan desde su render previo.
    proxies: bool,
    /// Ocultar el botón de instrumento y plugins en la cabecera de cada pista.
    ocultar_plugins_pista: bool,
    /// Autoguardado desactivado y cada cuántos minutos se hace (0 = cada minuto).
    autoguardado_off: bool,
    autoguardado_min: u32,
    /// Versión cuyo aviso de actualización se pidió no volver a mostrar («Omitir esta versión»).
    omitir_version: String,
}

impl Config {
    fn path() -> PathBuf {
        config_dir().join("config.json")
    }
    fn load() -> Self {
        fs::read_to_string(Self::path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    fn save(&self) {
        let _ = fs::create_dir_all(Self::path().parent().unwrap());
        let _ = fs::write(Self::path(), serde_json::to_string_pretty(self).unwrap_or_default());
    }
}

fn main() -> eframe::Result {
    match std::env::args().nth(1).as_deref() {
        Some("--version" | "-V") => {
            println!("QUANTUM {}", welcome::VERSION);
            return Ok(());
        }
        Some("--help" | "-h") => {
            println!("Uso: quantum-daw [CARPETA_DEL_PROYECTO]\n  --version  muestra la versión\n  --help     muestra esta ayuda");
            return Ok(());
        }
        _ => {}
    }
    informes::iniciar();
    actualizar::limpiar();
    let config = Config::load();
    let welcome = std::env::args().nth(1).is_none() && !config.hide_welcome;
    // Sin proyecto reciente se empieza con una canción vacía que no existe en disco hasta guardarla
    // (antes se creaba sola la carpeta «Demo»).
    let dir = std::env::args().nth(1).map(|a| project::carpeta_de(Path::new(&a))).or_else(|| config.recent.iter().find(|d| project::existe(d)).cloned()).unwrap_or_else(cancion_sin_guardar);
    widgets::ROUND.store(!config.square, Relaxed);
    i18n::set(config.lang);
    let mut viewport = egui::ViewportBuilder::default().with_inner_size([1500.0, 940.0]).with_app_id("quantum-daw").with_title("QUANTUM");
    if let Some(icon) = logo_icon() {
        viewport = viewport.with_icon(icon);
    }
    // Sin vsync en Wayland: con NVIDIA, eglSwapBuffers espera el «frame callback» de cada ventana y con
    // ventanas separadas (o tapadas) esa espera no termina nunca y el programa se congela. Ahí el ritmo
    // de refresco lo limita la propia app (ver `limitar_fps`). En X11 no pasa: con vsync cada cuadro
    // sale al ritmo de la pantalla, sin cortes en la imagen ni saltos del cursor de reproducción.
    let vsync = cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_none();
    VSYNC.store(vsync, Relaxed);
    let options = eframe::NativeOptions { viewport, glow_options: eframe::egui_glow::GlowConfiguration { vsync, ..Default::default() }, ..Default::default() };
    // glow (OpenGL): con wgpu el redibujado se detenía en Wayland durante la reproducción.
    eframe::run_native(
        "QUANTUM",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            if let Some(gl) = &cc.gl {
                use eframe::glow::HasContext;
                let gpu = unsafe { format!("{} · OpenGL {}", gl.get_parameter_string(eframe::glow::RENDERER), gl.get_parameter_string(eframe::glow::VERSION)) };
                informes::registrar("INFO", &format!("GPU: {gpu}"));
                informes::contexto("GPU", gpu);
            }
            let mut app = App::new(dir, config, &cc.egui_ctx)?;
            app.welcome = welcome.then(Default::default);
            Ok(Box::new(app))
        }),
    )
}

/// Icono de la ventana: el logo SVG de Quantum rasterizado a 256 px.
fn logo_icon() -> Option<egui::IconData> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(include_bytes!("../../../assets/quantumlogo.svg"), &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(256, 256)?;
    let scale = 256.0 / tree.size().width();
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Some(egui::IconData { rgba: pixmap.data().to_vec(), width: 256, height: 256 })
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}
fn rgb3(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}
/// Regiones de una pista que se solapan: la que empieza después va encima (se dibuja y se elige con
/// el ratón antes) y en el solape la de abajo baja mientras la de encima sube (crossfade de igual
/// potencia). Si una región queda entera dentro de otra anterior, la de abajo se parte alrededor
/// para que la de encima suene sola, con fundidos cortos de `xf` frames en los cortes.
fn fundir_solapes(clips: &mut Vec<Clip>, xf: u64) {
    let audio = |c: &Clip| c.buf().is_some();
    clips.sort_by_key(|c| c.start);
    // 1) Región contenida dentro de una anterior: la de abajo se parte.
    let mut vueltas = 0;
    'buscar: while vueltas < 10_000 {
        vueltas += 1;
        for k in 0..clips.len() {
            if !audio(&clips[k]) {
                continue;
            }
            let (s, e) = (clips[k].start, clips[k].end());
            if let Some(a) = (0..k).rev().find(|&a| audio(&clips[a]) && clips[a].start < s && clips[a].end() > e) {
                let abajo = clips.remove(a);
                let x = xf.min((e - s) / 2);
                clips.extend([abajo.trim(0, s + x), abajo.trim(e.saturating_sub(x), u64::MAX)].into_iter().flatten());
                clips.sort_by_key(|c| c.start);
                continue 'buscar;
            }
        }
        break;
    }
    // 2) Crossfade en cada solape: fundido de salida en la de abajo y de entrada en la de encima.
    for k in 1..clips.len() {
        if !audio(&clips[k]) {
            continue;
        }
        let (antes, resto) = clips.split_at_mut(k);
        let encima = &mut resto[0];
        let mut solape = 0;
        for abajo in antes.iter_mut().filter(|a| audio(a) && a.start < encima.start && a.end() > encima.start && a.end() <= encima.end()) {
            let n = abajo.end() - encima.start;
            abajo.fade_out = n.min(abajo.len - abajo.fade_in.min(abajo.len));
            solape = solape.max(n);
        }
        if solape > 0 {
            encima.fade_in = solape.min(encima.len - encima.fade_out.min(encima.len));
        }
    }
}

fn safe(name: &str) -> String {
    name.replace(|c: char| !c.is_alphanumeric() && c != '-', "_")
}
fn stamp() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

/// Identificador estable de pista (los envíos apuntan a ids, no a posiciones).
fn new_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Relaxed)
}

fn clip_state(c: &Clip, sr: f64) -> ClipState {
    ClipState {
        file: c.buf().map(|b| b.file.clone()).unwrap_or_default(),
        start: c.start as f64 / sr,
        offset: c.offset as f64 / sr,
        len: c.len as f64 / sr,
        fade_in: c.fade_in as f64 / sr,
        fade_out: c.fade_out as f64 / sr,
        gain_db: widgets::db(c.gain),
        notes: c.notes().map(|n| n.iter().map(|n| (n.start as f64 / sr, n.len as f64 / sr, n.key, n.vel)).collect()).unwrap_or_default(),
        notes_extra: c.notes().filter(|n| n.iter().any(|n| (n.gain, n.attack) != (100, 0))).map(|n| n.iter().map(|n| (n.gain, n.attack)).collect()).unwrap_or_default(),
        ganancia: c.ganancia.as_deref().map(|l| l.iter().map(|&(f, db)| (f as f64 / sr, db)).collect()).unwrap_or_default(),
    }
}

/// Carga una región guardada (decodificando su audio una sola vez gracias a `cache`).
fn load_clip(dir: &Path, rate: u32, c: &ClipState, midi: bool, cache: &mut HashMap<String, Arc<AudioBuf>>, missing: &mut Vec<String>) -> Option<Clip> {
    let f = |s: f64| (s * rate as f64) as u64;
    let src = if midi {
        Source::Midi(Arc::new(c.notes.iter().enumerate().map(|(k, &(s, l, key, vel))| {
            let (gain, attack) = c.notes_extra.get(k).copied().unwrap_or((100, 0));
            Note { gain, attack, ..Note::new(f(s), f(l), key, vel) }
        }).collect()))
    } else {
        let buf = match cache.get(&c.file) {
            Some(b) => b.clone(),
            None => match engine::decode(&dir.join(&c.file), rate) {
                Ok(frames) => cache.entry(c.file.clone()).or_insert(AudioBuf::new(c.file.clone(), frames)).clone(),
                Err(err) => {
                    missing.push(format!("{} ({err})", c.file));
                    return None;
                }
            },
        };
        Source::Audio(buf)
    };
    let (offset, mut len) = (f(c.offset), f(c.len));
    if let Source::Audio(b) = &src {
        len = len.min((b.frames.len() as u64).saturating_sub(offset));
    }
    let mut clip = Clip::new(src, f(c.start), len);
    (clip.offset, clip.fade_in, clip.fade_out, clip.gain) = (offset, f(c.fade_in), f(c.fade_out), 10f32.powf(c.gain_db / 20.0));
    clip.ganancia = (!c.ganancia.is_empty()).then(|| Arc::new(c.ganancia.iter().map(|&(s, db)| (f(s), db)).collect()));
    Some(clip)
}

/// Reemplaza el tramo `[a, b)` del comp por la toma `k`.
fn set_segment(comp: &[(u64, u64, usize)], a: u64, b: u64, k: usize) -> Vec<(u64, u64, usize)> {
    let mut out: Vec<_> =
        comp.iter().flat_map(|&(s, e, l)| if e <= a || s >= b { vec![(s, e, l)] } else { [(s, a.max(s), l), (b.min(e), e, l)].into_iter().filter(|x| x.0 < x.1).collect() }).collect();
    out.push((a, b, k));
    out.sort_by_key(|x| x.0);
    out
}

/// ¿La región `c` de la pista sale de la grabación `src` de una toma? Mismo audio y mismo origen
/// (un recorte de ella, en su lugar).
fn sale_de(c: &Clip, src: &Clip) -> bool {
    match (c.buf(), src.buf()) {
        (Some(a), Some(b)) => (Arc::ptr_eq(a, b) || a.file == b.file) && c.origin() == src.origin(),
        _ => false,
    }
}

/// Pone en la pista el tramo `[x, y)` de la región `src` de una toma: lo que había ahí se recorta
/// (con fundidos cortos en los cortes) y el resto de la pista queda como estaba, editado o no.
fn poner_tramo(clips: &mut Vec<Clip>, src: &Clip, x: u64, y: u64, xf: u64) {
    let Some(mut nueva) = src.trim(x, y) else { return };
    let corte = |c: &mut Clip, entrada: bool| {
        let f = if entrada { &mut c.fade_in } else { &mut c.fade_out };
        *f = (*f).max(xf).min(c.len / 2);
    };
    let mut out = Vec::with_capacity(clips.len() + 2);
    for c in clips.drain(..) {
        if c.end() <= x || c.start >= y {
            out.push(c);
            continue;
        }
        if let Some(mut izq) = c.trim(0, x) {
            corte(&mut izq, false);
            out.push(izq);
        }
        if let Some(mut der) = c.trim(y, u64::MAX) {
            corte(&mut der, true);
            out.push(der);
        }
    }
    if x > src.start {
        corte(&mut nueva, true);
    }
    if y < src.end() {
        corte(&mut nueva, false);
    }
    nueva.selected = false;
    out.push(nueva);
    out.sort_by_key(|c| c.start);
    *clips = out;
}

/// Usa la toma `k` en el tramo `[a, b)`: solo donde la toma grabó algo; lo demás no se toca.
fn colocar_toma(t: &mut Track, a: u64, b: u64, k: usize, xf: u64) {
    let Some(take) = t.takes.get(k).cloned() else { return };
    for src in take.iter().filter(|c| c.start < b && c.end() > a) {
        poner_tramo(&mut t.clips, src, a.max(src.start), b.min(src.end()), xf);
    }
    t.comp = set_segment(&t.comp, a, b, k);
}

/// Pone en la pista lo que las tomas grabaron donde la pista quedó vacía dentro de `[a, b)` (huecos
/// de al menos `min` frames), empezando por la toma más nueva.
fn completar_tomas(t: &mut Track, xf: u64, min: u64, (a, b): (u64, u64)) {
    for k in (0..t.takes.len()).rev() {
        for src in t.takes[k].clone().into_iter().filter(|c| c.start < b && c.end() > a) {
            let mut huecos = vec![(src.start.max(a), src.end().min(b))];
            for c in &t.clips {
                huecos = huecos.into_iter().flat_map(|(a, b)| [(a, b.min(c.start)), (a.max(c.end()), b)].into_iter().filter(|h| h.1 > h.0)).collect();
            }
            for (a, b) in huecos.into_iter().filter(|h| h.1 - h.0 >= min) {
                poner_tramo(&mut t.clips, &src, a, b, xf);
            }
        }
    }
}

/// Tomas que suenan en la pista (alguna región usa su audio, aunque se haya movido o recortado).
fn tomas_en_uso(t: &Track) -> Vec<usize> {
    let mismo = |c: &Clip, src: &Clip| matches!((c.buf(), src.buf()), (Some(a), Some(b)) if Arc::ptr_eq(a, b) || a.file == b.file);
    (0..t.takes.len()).filter(|&k| t.takes[k].iter().any(|src| t.clips.iter().any(|c| mismo(c, src)))).collect()
}

/// Dónde está una línea de ganancia: pista, toma (None = la región de la pista) y región.
type DestinoGanancia = (usize, Option<usize>, usize);

/// Línea de ganancia: posición 0..1 en el carril a dB (-24 abajo, 0 a dos tercios, +12 arriba).
fn ganancia_db(v: f32) -> f32 {
    -24.0 + 36.0 * v.clamp(0.0, 1.0)
}

/// Tiempo máximo para abrir la interfaz de audio antes de avisar (en vez de colgar la ventana).
const LIMITE_AUDIO: Duration = Duration::from_secs(8);

/// Marca en `Track::input` de una pista estéreo que toma una sola entrada (un micrófono) en los dos lados.
const ENTRADA_MONO: u16 = 0x100;

/// Canales (izquierdo, derecho) de la interfaz que usa una pista de audio. En una estéreo con una
/// entrada sola, la misma en los dos lados: el micrófono suena al centro y no de un solo lado.
fn canales_entrada(t: &Track, ich: usize) -> (usize, usize) {
    let ultimo = ich.saturating_sub(1);
    let c = ((t.input & 0xFF) as usize).min(ultimo);
    if t.kind == TrackKind::AudioStereo && t.input & ENTRADA_MONO == 0 { (c, (c + 1).min(ultimo)) } else { (c, c) }
}

/// Botón del canal por índice: 0 = grabar, 1 = mute, 2 = solo, 3 = monitoreo de entrada.
fn flag(p: &Params, k: usize) -> &AtomicBool {
    [&p.arm, &p.mute, &p.solo, &p.monitor][k]
}

#[derive(Clone)]
struct Track {
    name: String,
    color: Color32,
    kind: TrackKind,
    group: Option<usize>,
    params: Arc<Params>,
    clips: Vec<Clip>,
    fx: Vec<Arc<Fx>>,
    /// Instrumento (solo pistas MIDI): sintetizador y, si se eligió, un instrumento real (sampler).
    synth: Option<Arc<Synth>>,
    sampler: Option<Arc<Sampler>>,
    /// Instrumento LV2 de terceros (reemplaza al sintetizador).
    plugin: Option<Arc<Fx>>,
    /// Id del catálogo de instrumentos, "synth:<preset>" o "lv2:<uri>".
    instrument: String,
    selected: bool,
    /// Primer canal de entrada de la interfaz.
    input: u16,
    vol_auto: Vec<(u64, f32)>,
    /// Línea de ganancia de la pista (frame, valor 0..1 de la línea; ver `ganancia_db`).
    gain_auto: Vec<(u64, f32)>,
    pan_auto: Vec<(u64, f32)>,
    /// Curva visible/editable: 0 = volumen, 1 = panorama.
    auto_param: u8,
    /// Altura del carril en el timeline.
    height: f32,
    id: u64,
    /// Icono elegido ("" = automático según nombre/instrumento).
    icon: String,
    /// Pista de video: fotogramas y posición de inicio (frames).
    video: Option<Arc<video::VideoData>>,
    video_start: u64,
    /// Envíos post-fader (id de la pista destino, ganancia) y salida al master.
    sends: Vec<(u64, f32)>,
    to_master: bool,
    /// Tomas grabadas (comping) y tramos del comp: (inicio, fin, toma).
    takes: Vec<Vec<Clip>>,
    /// Escenario de clips: una región o nada por escena, y la lanzada (escena, inicio en frames).
    escenario: Vec<Option<Clip>>,
    lanzado: Option<(usize, u64)>,
    comp: Vec<(u64, u64, usize)>,
    show_takes: bool,
    /// Automatización: modo (0 Read, 1 Off, 2 Touch, 3 Latch, 4 Write), fader o panorama tocados en
    /// este cuadro, Latch enganchado y última posición escrita.
    auto_mode: u8,
    touching: bool,
    latched: bool,
    write_last: Option<u64>,
    /// Proxy: audio pre-renderizado (instrumento + efectos) y la firma del contenido que representa.
    proxy: Option<(Arc<AudioBuf>, u64)>,
    /// Canal de una batería: la pista MIDI (id) que lo alimenta y las notas (piezas) que recibe.
    bateria: Option<(u64, Vec<u8>)>,
    /// Instrumento congelado: no se calcula (sus canales suenan desde el audio ya generado).
    congelada: bool,
}

pub const TRACK_H: f32 = 80.0;

impl Track {
    fn new(name: String, kind: TrackKind, color: Color32) -> Self {
        let synth = (kind == TrackKind::Midi).then(|| Arc::new(Synth::default()));
        Self {
            name,
            color,
            kind,
            group: None,
            params: Default::default(),
            clips: vec![],
            fx: vec![],
            synth,
            sampler: None,
            plugin: None,
            instrument: String::new(),
            selected: false,
            input: 0,
            vol_auto: vec![],
            gain_auto: vec![],
            pan_auto: vec![],
            auto_param: 0,
            height: TRACK_H,
            id: new_id(),
            icon: String::new(),
            video: None,
            video_start: 0,
            sends: vec![],
            to_master: true,
            takes: vec![],
            escenario: vec![None; escenario::ESCENAS],
            lanzado: None,
            comp: vec![],
            show_takes: false,
            auto_mode: 0,
            touching: false,
            latched: false,
            write_last: None,
            proxy: None,
            bateria: None,
            congelada: false,
        }
    }
    fn auto_mut(&mut self) -> &mut Vec<(u64, f32)> {
        match self.auto_param {
            0 => &mut self.vol_auto,
            2 => &mut self.gain_auto,
            _ => &mut self.pan_auto,
        }
    }
    fn midi(&self) -> bool {
        self.kind == TrackKind::Midi
    }
}

/// Pista, región, muestras en edición y última muestra tocada por el lápiz.
type SampleEdit = (usize, usize, Vec<[f32; 2]>, Option<usize>);
type Automation = Vec<(u64, f32)>;
/// Carga de un instrumento real en segundo plano.
type SamplerLoad = std::sync::mpsc::Receiver<Result<Arc<Sampler>, String>>;

#[derive(Clone)]
struct Group {
    name: String,
    color: Color32,
    /// Edición vinculada: seleccionar regiones selecciona también las del resto del grupo.
    edit: bool,
}

/// Estado editable del proyecto; se clona para deshacer/rehacer.
#[derive(Clone, Default)]
struct Session {
    tracks: Vec<Track>,
    groups: Vec<Group>,
    /// Mapa de tempo (frame, BPM); el primer tramo empieza en 0.
    tempo: Vec<(u64, f32)>,
    /// Marcas de la línea de tiempo (frame, nombre), ordenadas.
    markers: Vec<(u64, String)>,
    /// Acordes y secciones del arreglo: (inicio, fin, nombre), ordenados.
    chords: Vec<(u64, u64, String)>,
    sections: Vec<(u64, u64, String)>,
}

/// Arrastre de un acorde o sección: tipo, índice, modo (0 mover, 1 borde izq., 2 borde der.), agarre y rango original.
type SpanDrag = (NameKind, usize, u8, i64, (u64, u64));

/// Qué se renombra en el diálogo de nombre.
#[derive(Clone, Copy, PartialEq)]
enum NameKind {
    Marker,
    Chord,
    Section,
    Group,
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Select,
    Pencil,
    Blade,
    /// Línea de ganancia de cada región.
    Ganancia,
}

/// Operaciones del menú contextual sobre las regiones seleccionadas.
#[derive(Clone, Copy, PartialEq)]
enum RegionOp {
    Normalize,
    Reverse,
    Stretch(f64),
    Transpose(f32),
    ClearFades,
    Duplicate,
    Quantize,
}

enum Dialog {
    /// Nombre, tipo, cantidad de pistas a crear y color (None = automático).
    NewTrack(String, TrackKind, u32, Option<Color32>),
    /// Configuración, bits de grabación, dispositivos, puertos MIDI y puerto elegido.
    Settings(AudioConfig, u16, Vec<DeviceInfo>, Vec<String>, String),
    /// Mezcla o stems (por pista o por grupo), rango, formato y opciones.
    Export(Box<exportar::Exportacion>),
    Groups,
    /// Editor de atajos (con la captura en curso).
    Keys(Option<keys::Capture>),
    /// Estirar (porcentaje de duración) o transponer (semitonos) las regiones seleccionadas.
    Stretch(f32),
    Transpose(f32),
    /// Tempo de un tramo: inicio, fin, BPM y si se adapta (estira) el audio y el MIDI.
    Tempo(u64, u64, f32, bool),
    /// Nombre de una marca, acorde, sección o grupo (índice y texto en edición).
    Name(NameKind, usize, String),
}

struct App {
    ctx: egui::Context,
    config: Config,
    engine: Arc<Engine>,
    /// El audio abierto (None si no se pudo abrir).
    streams: Option<engine::HiloAudio>,
    midi_in: MidiConnections,
    /// El grafo anterior se libera aquí y no en el hilo de audio.
    old_graph: Option<Arc<Vec<Node>>>,
    dir: PathBuf,
    s: Session,
    undo: Vec<Session>,
    redo: Vec<Session>,
    dirty: bool,
    clipboard: Vec<(usize, Clip)>,
    time_sel: Option<(u64, u64)>,
    tool: Tool,
    snap: bool,
    /// Rejilla del ajuste: índice en `chrome::REJILLAS`.
    rejilla: usize,
    show_auto: bool,
    /// Panel inferior (pestañas: 0 mixer, 1 piano roll, 2 analizador).
    show_mixer: bool,
    /// Vista MIX: el mixer ocupa toda el área central en lugar del panel inferior.
    vista_mix: bool,
    bottom_tab: u8,
    mixer_float: bool,
    show_lib: bool,
    lib_float: bool,
    /// Biblioteca: lugares/discos, árbol de carpetas y previsualización.
    places: Vec<(String, PathBuf)>,
    tree_cache: HashMap<PathBuf, Vec<PathBuf>>,
    tree_open: HashSet<PathBuf>,
    preview_file: Option<PathBuf>,
    preview_rx: Option<std::sync::mpsc::Receiver<Result<Vec<[f32; 2]>, String>>>,
    preview_data: Option<Arc<Vec<[f32; 2]>>>,
    preview_len: usize,
    /// Video: importaciones en curso, fotogramas en caché y visor.
    video_jobs: Vec<std::sync::mpsc::Receiver<Result<video::Imported, String>>>,
    video_cache: HashMap<(u64, u64), egui::TextureHandle>,
    show_video: bool,
    welcome: Option<welcome::Welcome>,
    /// Clic derecho en el carril de tempo: posición y marca cercana.
    tempo_ctx: Option<(u64, Option<usize>)>,
    /// Menú de marcas (frame, marca bajo el puntero) y marca que se arrastra.
    mark_ctx: Option<(u64, Option<usize>)>,
    mark_drag: Option<usize>,
    /// Ancho de cada fila de la barra de control (para centrarlas).
    bar_widths: Vec<f32>,
    /// Editor de audio del panel inferior.
    aedit: Option<audioedit::AudioEdit>,
    /// Mientras se renderizan proxys o MIDI a audio, el motor procesa todo en vivo.
    render_vivo: bool,
    /// Pista de video que muestra el visor.
    video_track: Option<u64>,
    /// Arrastre en los carriles de acordes/arreglo: tipo, índice, modo (0 mover, 1 borde izq., 2 borde der.), agarre y original.
    span_drag: Option<SpanDrag>,
    span_ctx: Option<(NameKind, u64, Option<usize>)>,
    show_chords: bool,
    show_arrange: bool,
    /// Contador de tempo: instantes de los toques y BPM estimado.
    taps: Vec<f64>,
    tempo_guess: Option<f32>,
    /// Pestaña visible de la biblioteca (índice en el orden guardado).
    lib_tab: usize,
    /// Datos de la canción y derechos de autor del proyecto abierto.
    meta: project::SongMeta,
    plugins: Vec<(String, &'static str, PathBuf)>,
    /// Desinstalación pendiente de confirmar: nombre, carpeta o archivo e instrumento (si lo es).
    uninstall: Option<(String, PathBuf, Option<&'static str>)>,
    /// Zoom en píxeles por segundo y desplazamiento del timeline (horizontal en f64 para zoom profundo).
    pps: f32,
    scroll: egui::Vec2,
    sx: f64,
    /// Pistas que abarca la selección de tiempo (razor); `None` = según la selección de pistas.
    razor_lanes: Option<(usize, usize)>,
    /// Edición de muestras con el lápiz: pista, región, muestras en edición y última muestra tocada.
    sample_edit: Option<SampleEdit>,
    route_window: Option<usize>,
    /// Alto de un canal del mixer sin contar el fader (se mide para que el mixer llene el panel).
    strip_extra: f32,
    strip_measured: f32,
    /// Alto del master sin su fader (cuadro anterior), para igualar su altura con la de las pistas.
    master_extra: f32,
    /// Fundido entre tramos de tomas (ms).
    xfade_ms: f32,
    /// Instrumentos reales: cargas en curso (pista, receptor), descargas y asignaciones pendientes.
    loading: Vec<(u64, SamplerLoad)>,
    downloads: HashMap<&'static str, Arc<std::sync::Mutex<String>>>,
    pending_inst: Vec<(u64, &'static str)>,
    /// Ventanas abiertas de plugins VST3 (se atienden en cada cuadro).
    ventanas_plugin: Vec<(Arc<engine::vst3::Instancia>, engine::vst3::PluginWindow)>,
    /// Alcance del estirado manual: 0 región, 1 pista completa, 2 grupo.
    stretch_scope: u8,
    /// Última pista seleccionada (para Shift+clic por rango).
    last_track: Option<usize>,
    /// Alto de la tarjeta más alta en Dispositivos (las demás lo igualan).
    alto_dispositivos: f32,
    /// Últimas opciones de exportación.
    exportacion: Option<exportar::Exportacion>,
    /// Última carpeta elegida al exportar (el diálogo vuelve a abrir ahí).
    carpeta_exportacion: Option<PathBuf>,
    /// Búsqueda de actualizaciones pedida desde el menú: decir también si no hay ninguna.
    avisar_al_dia: bool,
    /// Nombre y artista de la canción cuando se abrió su menú (para guardarlos solos al cerrarlo).
    titulo_al_abrir: Option<(String, String)>,
    /// VST3 abiertos para reutilizar en la próxima recarga (al cambiar solo el audio).
    reusar_vst3: ReusoVst3,
    /// Exportación en curso (en segundo plano, con su ventana de progreso).
    exportando: Option<exportar::EnCurso>,
    drag: Option<timeline::Drag>,
    /// Región bajo el último clic derecho (menú contextual).
    ctx_region: Option<(usize, usize)>,
    /// Pista y posición del último clic derecho en el timeline.
    ctx_lane: Option<(usize, u64)>,
    /// Grabación de un carril de tomas bajo el clic derecho: pista, toma y región.
    ctx_toma: Option<(usize, usize, usize)>,
    /// Punto de la línea de ganancia que se arrastra: (pista, toma o None, región) y punto.
    gain_drag: Option<(DestinoGanancia, usize)>,
    /// Último punto dibujado con el lápiz (pista, frame).
    pencil: Option<(usize, u64)>,
    /// Reordenar pistas arrastrando: (origen, destino).
    track_drag: Option<(usize, usize)>,
    strip_drag: Option<(usize, usize)>,
    strip_rects: Vec<egui::Rect>,
    /// Pistas a eliminar al terminar el cuadro (nunca mientras se dibujan).
    pending_delete: Vec<usize>,
    roll: pianoroll::Roll,
    analyzer: analyzer::Analyzer,
    /// Medidores con caída (pistas + master), picos retenidos y entradas.
    levels: Vec<f32>,
    peaks: Vec<f32>,
    in_levels: Vec<f32>,
    rec_data: Vec<f32>,
    rec_midi: Vec<(u64, MidiEvent)>,
    dialog: Option<Dialog>,
    fx_window: Option<usize>,
    /// Informe de error pendiente de enviar o descartar.
    informe: Option<informes::Pendiente>,
    /// Avisos de la última sesión de otro programa que se abrió (lo que no se trajo tal cual).
    aviso_sesion: Option<String>,
    /// Cambios sin guardar, último autoguardado y autoguardado pendiente de recuperar (su fecha).
    cambios: bool,
    autoguardado: std::time::Instant,
    recuperar: Option<SystemTime>,
    /// Tamaño del espacio del pentagrama en la vista de partitura (píxeles).
    partitura_sp: f32,
    /// Partitura de todas las pistas MIDI (si no, solo de las seleccionadas).
    partitura_todas: bool,
    /// Vista del escenario de clips en lugar del arreglo.
    ver_escenario: bool,
    /// QUANTUM Partitura (editor de partituras).
    partitura_app: editor_partitura::EditorPartitura,
    /// Secuenciador de patrones.
    patron: patron::Patron,
    /// Menú circular abierto y menú clásico de la región («Más opciones»).
    pie: Option<pie::Pie>,
    menu_region: Option<egui::Pos2>,
    /// Inspector de la pista seleccionada (panel izquierdo).
    show_inspector: bool,
    /// Texto buscado en la biblioteca.
    lib_buscar: String,
    /// Filtro (chip) elegido en la pestaña abierta de la biblioteca (0 = todo).
    lib_filtro: usize,
    /// Ventana flotante que hay que traer al frente en el próximo cuadro (por ejemplo «fx»).
    enfocar_ventana: Option<&'static str>,
    /// Ventana separada que se vuelve a crear (cerrada un cuadro) para que aparezca adelante.
    recrear_ventana: Option<&'static str>,
    /// Pistas que la app puso a escuchar el teclado (piano roll, patrón, partitura…), para apagarlas
    /// al pasar a otra; el monitoreo que activa el usuario no se toca.
    monitor_auto: Vec<u64>,
    /// Una ventana (Q Drums) usa la barra espaciadora para su propio transporte.
    espacio_propio: bool,
    /// Momento de la última actualización de los medidores (su caída depende del tiempo).
    ultimo_medidor: Option<std::time::Instant>,
    /// Creador de kits de batería propios (desde una carpeta de muestras).
    kit_editor: Option<kits::KitEditor>,
    /// QUANTUM Drummer Pro (módulo privado): ritmos por estilo que se escriben en una pista.
    #[cfg(feature = "pro")]
    drummer: pro::drummer::Drummer,
    /// Proyecto tal como se abrió o guardó por última vez (para saber si hay algo sin guardar al cerrar).
    foto_guardada: Option<serde_json::Value>,
    /// Aviso al cerrar con cambios: nombre del proyecto en edición y el error del último intento.
    cerrar: Option<(String, String)>,
    /// Ya se decidió (guardar o no): la ventana se puede cerrar.
    cerrar_ok: bool,
    /// Ventana de licencias: abierta, clave que se escribe y resultado de la última activación.
    licencias_abierta: bool,
    licencia_texto: String,
    licencia_estado: String,
    /// Generador de progresiones de acordes por estilo.
    generador: generador::Generador,
    /// Efectos del master y ventana de mastering y loudness.
    master_fx: Vec<Arc<Fx>>,
    mastering: mastering::Mastering,
    /// Paleta de comandos abierta (Ctrl/Cmd+K).
    paleta: Option<paleta::Paleta>,
    audio: AudioConfig,
    /// Dispositivos de audio conocidos (para mostrar nombres legibles).
    devices: Vec<DeviceInfo>,
    rec_bits: u16,
    status: String,
}

impl App {
    fn new(dir: PathBuf, config: Config, ctx: &egui::Context) -> anyhow::Result<Self> {
        // El catálogo de plugins LV2 tarda un momento: se arma en segundo plano.
        engine::lv2::carpetas(&config.carpetas_usuario);
        engine::vst3::carpetas(&config.carpetas_usuario);
        std::thread::spawn(engine::vst3::catalogo);
        instruments::set_carpetas(&config.carpetas_usuario);
        std::thread::spawn(engine::lv2::catalogo);
        let plugins = library::scan_plugins(&config.carpetas_usuario);
        // Los controles del teclado (perillas, botones) despiertan la interfaz aunque esté quieta.
        let despertar = ctx.clone();
        engine::al_llegar_control(move || despertar.request_repaint());
        // Al pasar de ocho temas a tres, todos empiezan con el oscuro de estudio.
        let mut config = config;
        if !config.temas_3 || config.tema >= TEMAS.len() {
            (config.tema, config.temas_3) = (0, true);
            config.save();
        }
        TEMA.store(config.tema, Relaxed);
        ACENTO.store(config.acento.min(ACENTOS.len() - 1), Relaxed);
        // Fuente musical (Bravura, SMuFL) para la partitura.
        let mut fuentes = egui::FontDefinitions::default();
        fuentes.font_data.insert("bravura".into(), Arc::new(egui::FontData::from_static(partitura::FUENTE)));
        fuentes.families.insert(egui::FontFamily::Name("musica".into()), vec!["bravura".into()]);
        ctx.set_fonts(fuentes);
        let clic = (config.clic_nivel, config.clic_acento);
        theme(ctx);
        ctx.set_zoom_factor(if config.ui_scale > 0.0 { config.ui_scale } else { 1.0 });
        let p = if project::existe(&dir) { Project::load(&dir)? } else { Project::default() };
        let autoguardado_inicio = Project::autoguardado_pendiente(&dir);
        // El mixer y la biblioteca que quedaron en otra ventana (por ejemplo en otro monitor) vuelven a abrirse así.
        let separadas_inicio = (config.separadas.iter().any(|s| s == "mixer-win"), config.separadas.iter().any(|s| s == "lib-win"));
        let cfg = audio_config(&p);
        let (engine, streams) = Engine::abrir_en_hilo(&cfg, None, LIMITE_AUDIO).map(|(e, h)| (e, Some(h))).inspect_err(|e| informes::registrar("ERROR", &format!("No se pudo abrir el audio ({}): {e:#}", describir_audio(&cfg))))?;
        informes::registrar("INFO", &format!("Audio: {} · {}", describir_audio(&cfg), engine.sistema));
        informes::contexto("Audio", describir_audio(&cfg));
        engine.clic_nivel.set(clic.0);
        engine.clic_acento.set(clic.1);
        let mut app = Self {
            ctx: ctx.clone(),
            midi_in: engine::connect_midi(&config.midi_port, engine.midi_tx.clone()),
            config,
            engine,
            streams,
            old_graph: None,
            dir,
            s: Session::default(),
            undo: vec![],
            redo: vec![],
            dirty: true,
            clipboard: vec![],
            time_sel: None,
            tool: Tool::Select,
            snap: true,
            rejilla: 2,
            show_auto: false,
            show_mixer: true,
            vista_mix: false,
            bottom_tab: 0,
            mixer_float: separadas_inicio.0,
            show_lib: true,
            lib_float: separadas_inicio.1,
            places: vec![],
            tree_cache: HashMap::new(),
            tree_open: HashSet::new(),
            preview_file: None,
            preview_rx: None,
            preview_data: None,
            preview_len: 0,
            video_jobs: vec![],
            video_cache: HashMap::new(),
            show_video: true,
            welcome: None,
            lib_tab: 0,
            tempo_ctx: None,
            mark_ctx: None,
            mark_drag: None,
            bar_widths: vec![],
            aedit: None,
            render_vivo: false,
            video_track: None,
            span_drag: None,
            span_ctx: None,
            show_chords: true,
            show_arrange: true,
            taps: vec![],
            tempo_guess: None,
            meta: Default::default(),
            plugins,
            uninstall: None,
            pps: 60.0,
            scroll: egui::Vec2::ZERO,
            sx: 0.0,
            razor_lanes: None,
            sample_edit: None,
            route_window: None,
            strip_extra: 330.0,
            strip_measured: 0.0,
            master_extra: 0.0,
            xfade_ms: 10.0,
            loading: vec![],
            downloads: HashMap::new(),
            pending_inst: vec![],
            ventanas_plugin: vec![],
            stretch_scope: 0,
            last_track: None,
            alto_dispositivos: 0.0,
            exportacion: None,
            carpeta_exportacion: None,
            avisar_al_dia: false,
            titulo_al_abrir: None,
            reusar_vst3: Vec::new(),
            exportando: None,
            drag: None,
            ctx_region: None,
            ctx_lane: None,
            ctx_toma: None,
            gain_drag: None,
            pencil: None,
            track_drag: None,
            strip_drag: None,
            strip_rects: vec![],
            pending_delete: vec![],
            roll: Default::default(),
            analyzer: Default::default(),
            levels: vec![],
            peaks: vec![],
            in_levels: vec![],
            rec_data: vec![],
            rec_midi: vec![],
            dialog: None,
            fx_window: None,
            audio: AudioConfig::default(),
            devices: engine::audio_devices(),
            rec_bits: 24,
            cambios: false,
            autoguardado: std::time::Instant::now(),
            recuperar: autoguardado_inicio,
            master_fx: vec![],
            mastering: Default::default(),
            partitura_todas: true,
            partitura_sp: 8.0,
            ver_escenario: false,
            partitura_app: Default::default(),
            patron: Default::default(),
            pie: None,
            menu_region: None,
            // Cerrado al abrir: se muestra con su botón o el atajo cuando se quiere.
            show_inspector: false,
            lib_buscar: String::new(),
            lib_filtro: 0,
            enfocar_ventana: None,
            recrear_ventana: None,
            monitor_auto: vec![],
            espacio_propio: false,
            ultimo_medidor: None,
            kit_editor: None,
            #[cfg(feature = "pro")]
            drummer: Default::default(),
            foto_guardada: None,
            cerrar: None,
            cerrar_ok: false,
            licencias_abierta: false,
            licencia_texto: String::new(),
            licencia_estado: String::new(),
            generador: Default::default(),
            paleta: None,
            informe: informes::pendiente(),
            aviso_sesion: None,
            status: String::new(),
        };
        #[cfg(feature = "pro")]
        pro::registrar();
        app.aplicar_licencias();
        instruments::actualizar_kits();
        app.apply_project(p);
        Ok(app)
    }

    fn sr(&self) -> f64 {
        self.engine.sample_rate as f64
    }
    fn pos(&self) -> u64 {
        self.engine.pos.load(Relaxed)
    }
    fn playing(&self) -> bool {
        self.engine.playing.load(Relaxed)
    }
    fn recording(&self) -> bool {
        self.engine.recording.load(Relaxed)
    }
    fn project_end(&self) -> u64 {
        self.s.tracks.iter().flat_map(|t| &t.clips).map(|c| c.end()).max().unwrap_or(0)
    }
    fn bar_frames(&self) -> u64 {
        (self.engine.beat_frames() * self.engine.beats.load(Relaxed).max(1) as f64) as u64
    }
    /// Tiempos (beats) en el frame `f` según el mapa de tempo, y su inversa.
    fn beats(&self, f: f64) -> f64 {
        engine::beats_at(&self.s.tempo, self.sr(), self.engine.unit.load(Relaxed), f)
    }
    fn frame_of(&self, b: f64) -> f64 {
        engine::frame_at_beat(&self.s.tempo, self.sr(), self.engine.unit.load(Relaxed), b)
    }

    fn report<T>(&mut self, ok: impl Into<String>, r: anyhow::Result<T>) {
        if let Err(e) = &r {
            informes::registrar("ERROR", &format!("{e:#}"));
        }
        self.status = r.map_or_else(|e| format!("Error: {e}"), |_| ok.into());
    }

    // ---------- Proyecto ----------

    fn apply_project(&mut self, p: Project) {
        let (e, sr) = (self.engine.clone(), self.sr());
        // Al cambiar solo el audio (buffer, dispositivo) los VST3 abiertos se reutilizan: Kontakt y
        // otros tardan en abrir y en recargar sus sonidos, y su ventana sigue abierta.
        let mut reuso = std::mem::take(&mut self.reusar_vst3);
        self.partitura_app.doc = p.partitura.clone().unwrap_or_default();
        self.master_fx = p
            .master_fx
            .iter()
            .enumerate()
            .filter_map(|(j, f)| {
                if let Some(fx) = tomar_reuso(&mut reuso, usize::MAX, Some(j), &f.kind, e.sample_rate) {
                    fx.bypass.store(f.bypass, Relaxed);
                    return Some(fx);
                }
                let fx = Fx::desde_clave(&f.kind, e.sample_rate)?;
                fx.params.iter().zip(&f.params).for_each(|(a, v)| a.set(*v));
                fx.bypass.store(f.bypass, Relaxed);
                restaurar_vst3(&fx, &f.estado);
                Some(Arc::new(fx))
            })
            .collect();
        e.master_fx.store(Arc::new(self.master_fx.clone()));
        e.bpm.set(p.bpm);
        e.beats.store(p.signature.0, Relaxed);
        e.unit.store(p.signature.1, Relaxed);
        e.metronome.store(p.metronome, Relaxed);
        e.looping.store(p.looping, Relaxed);
        e.loop_start.store((p.loop_secs.0 * sr) as u64, Relaxed);
        e.loop_end.store((p.loop_secs.1 * sr) as u64, Relaxed);
        (self.audio, self.rec_bits) = (audio_config(&p), p.rec_bits);
        let (mut cache, mut missing) = (HashMap::<String, Arc<AudioBuf>>::new(), vec![]);
        let f = |s: f64| (s * sr) as u64;
        let frames = |v: &[(f64, f32)]| v.iter().map(|&(t, x)| (f(t), x)).collect();
        let mut tracks = vec![];
        for (idx, ts) in p.tracks.iter().enumerate() {
            let mut t = Track::new(ts.name.clone(), ts.kind, rgb(ts.color));
            let pr = &t.params;
            pr.gain.set(ts.gain);
            pr.pan.set(ts.pan);
            pr.mute.store(ts.mute, Relaxed);
            pr.invert.store(ts.invert, Relaxed);
            (t.auto_mode, t.congelada) = (ts.auto_mode.min(4), ts.congelada);
            if !ts.proxy_file.is_empty()
                && let Ok(frames) = engine::decode(&self.dir.join(&ts.proxy_file), e.sample_rate)
            {
                t.proxy = Some((AudioBuf::new(ts.proxy_file.clone(), frames), ts.proxy_firma));
            }
            pr.solo.store(ts.solo, Relaxed);
            pr.monitor.store(ts.monitor, Relaxed);
            pr.in_gain.set(10f32.powf(ts.in_gain_db / 20.0));
            let midi = ts.kind == TrackKind::Midi;
            let mut load = |cs: &[ClipState]| cs.iter().filter_map(|c| load_clip(&self.dir, e.sample_rate, c, midi || c.file.is_empty(), &mut cache, &mut missing)).collect::<Vec<_>>();
            t.clips = load(&ts.clips);
            t.takes = ts.takes.iter().map(|take| load(take)).collect();
            t.escenario = (0..escenario::ESCENAS).map(|k| ts.escenario.get(k).cloned().flatten().and_then(|c| load(&[c]).pop())).collect();
            t.comp = ts.comp.iter().map(|&(a, b, k)| (f(a), if b >= 1e300 { u64::MAX } else { f(b) }, k)).collect();
            (t.to_master, t.show_takes) = (!ts.no_master, ts.show_takes);
            t.fx = ts
                .fx
                .iter()
                .enumerate()
                .filter_map(|(j, f)| {
                    if let Some(fx) = tomar_reuso(&mut reuso, idx, Some(j), &f.kind, e.sample_rate) {
                        fx.bypass.store(f.bypass, Relaxed);
                        return Some(fx);
                    }
                    let Some(fx) = Fx::desde_clave(&f.kind, e.sample_rate) else {
                        missing.push(format!("{} ({})", ts.name, f.kind));
                        return None;
                    };
                    fx.params.iter().zip(&f.params).for_each(|(a, v)| a.set(*v));
                    fx.bypass.store(f.bypass, Relaxed);
                    restaurar_vst3(&fx, &f.estado);
                    Some(Arc::new(fx))
                })
                .collect();
            if let Some(s) = &t.synth {
                s.params.iter().zip(&ts.synth).for_each(|(a, v)| a.set(*v));
            }
            (t.instrument, t.icon) = (ts.instrument.clone(), ts.icon.clone());
            if ts.instrument.starts_with("vst3:") {
                if let Some(fx) = tomar_reuso(&mut reuso, idx, None, &ts.instrument, e.sample_rate) {
                    t.plugin = Some(fx);
                } else {
                    t.plugin = Fx::desde_clave(&ts.instrument, e.sample_rate).map(Arc::new);
                    match &t.plugin {
                        Some(p) => restaurar_vst3(p, &ts.plugin_estado),
                        None => missing.push(format!("{} (plugin VST3 {})", ts.name, ts.instrument.trim_start_matches("vst3:"))),
                    }
                }
            }
            if let Some(uri) = ts.instrument.strip_prefix("lv2:") {
                t.plugin = engine::lv2::info(uri).and_then(|i| Fx::lv2(&i, e.sample_rate)).map(Arc::new);
                match &t.plugin {
                    Some(p) => p.params.iter().zip(&ts.plugin_params).for_each(|(a, v)| a.set(*v)),
                    None => missing.push(format!("{} (plugin LV2 {uri})", ts.name)),
                }
            }
            if let Some(s) = &t.synth {
                // Sin valores guardados (o guardados antes de QUANTUM Keys) se cargan los del preset.
                let sin_valores = ts.synth.is_empty() || (ts.instrument.starts_with("keys:") && ts.synth.len() <= engine::KEYS_BASE);
                pianoroll::preparar_synth(s, &ts.instrument, sin_valores);
            }
            if ts.kind == TrackKind::Video && !ts.video.is_empty() {
                match video::open(&self.dir, &ts.video) {
                    Ok(v) => t.video = Some(Arc::new(v)),
                    Err(err) => missing.push(format!("{} ({err})", ts.video)),
                }
                t.video_start = f(ts.video_start);
                // Proyectos anteriores: el video sin regiones pasa a ser una región en su inicio.
                if t.clips.is_empty()
                    && let Some(v) = &t.video
                {
                    t.clips.push(video::region(None, t.video_start, (v.duration() * sr) as u64));
                }
            }
            (t.group, t.input) = (ts.group.filter(|g| *g < p.groups.len()), ts.input);
            t.height = if ts.height > 0.0 { ts.height.max(timeline::MIN_H) } else { TRACK_H };
            (t.vol_auto, t.pan_auto, t.gain_auto) = (frames(&ts.vol_auto), frames(&ts.pan_auto), frames(&ts.gain_auto));
            tracks.push(t);
        }
        // Los envíos se guardan por posición de pista y en memoria se refieren por id.
        let ids: Vec<u64> = tracks.iter().map(|t| t.id).collect();
        for (t, ts) in tracks.iter_mut().zip(&p.tracks) {
            t.sends = ts.sends.iter().filter_map(|&(j, g)| Some((*ids.get(j)?, g))).collect();
            t.bateria = ts.bateria_de.and_then(|j| Some((*ids.get(j)?, ts.bateria_notas.clone())));
            for (fx, fs) in t.fx.iter().zip(&ts.fx) {
                fx.sidechain.store(fs.sidechain.and_then(|j| ids.get(j).copied()).unwrap_or(0), Relaxed);
            }
        }
        self.xfade_ms = p.comp_xfade_ms;
        // Los instrumentos reales se cargan en segundo plano (o se descargan si faltan).
        self.loading.clear();
        self.pending_inst = tracks.iter().filter_map(|t| Some((t.id, instruments::id_estatico(&t.instrument)?))).collect();
        let groups = p.groups.iter().map(|g| Group { name: g.name.clone(), color: rgb(g.color), edit: g.edit }).collect();
        let tempo = match p.tempo_map.is_empty() {
            true => vec![(0, p.bpm)],
            false => p.tempo_map.iter().map(|&(s, b)| (f(s), b)).collect(),
        };
        let markers = p.markers.iter().map(|(s, n)| (f(*s), n.clone())).collect();
        let spans = |v: &[(f64, f64, String)]| v.iter().map(|(a, b, n)| (f(*a), f(*b), n.clone())).collect();
        let (chords, sections) = (spans(&p.chords), spans(&p.sections));
        self.s = Session { tracks, groups, tempo, markers, chords, sections };
        self.pin_video();
        self.meta = p.meta.clone();
        (self.undo, self.redo, self.dirty, self.time_sel, self.fx_window, self.route_window) = (vec![], vec![], true, None, None, None);
        self.roll.close();
        let name = self.dir.file_name().unwrap_or_default().to_string_lossy().to_string();
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("QUANTUM — {name}")));
        self.config.recent.retain(|d| d != &self.dir);
        self.config.recent.insert(0, self.dir.clone());
        self.config.recent.truncate(10);
        self.config.save();
        self.status = match (missing.is_empty(), &self.engine.input_error) {
            (false, _) => format!("Faltan archivos: {}", missing.join(", ")),
            (_, Some(err)) => format!("Proyecto «{name}» cargado · sin entrada de audio: {err}"),
            _ => format!("Proyecto «{name}» cargado · {}", self.dir.display()),
        };
        self.cargar_controles(&p.controles_midi);
        self.foto_guardada = serde_json::to_value(self.to_project()).ok();
        // Pistas MIDI que quedaron escuchando el teclado (versiones anteriores las dejaban así): al
        // abrir el piano roll de otra se apagan, para que al tocar suene un solo instrumento.
        self.monitor_auto = self.s.tracks.iter().filter(|t| t.midi() && t.params.monitor.load(Relaxed)).map(|t| t.id).collect();
    }

    fn to_project(&self) -> Project {
        let (e, sr) = (&self.engine, self.sr());
        let secs = |v: &[(u64, f32)]| v.iter().map(|&(f, x)| (f as f64 / sr, x)).collect();
        let index = |id: u64| self.s.tracks.iter().position(|t| t.id == id);
        let tracks = self.s.tracks.iter().map(|t| {
            let mut ts = TrackState::new(t.name.clone(), t.kind, rgb3(t.color));
            ts.sends = t.sends.iter().filter_map(|&(id, g)| Some((index(id)?, g))).collect();
            (ts.no_master, ts.show_takes, ts.invert) = (!t.to_master, t.show_takes, t.params.invert.load(Relaxed));
            (ts.auto_mode, ts.congelada) = (t.auto_mode, t.congelada);
            if let Some((de, notas)) = &t.bateria {
                (ts.bateria_de, ts.bateria_notas) = (index(*de), notas.clone());
            }
            if let Some((b, firma)) = &t.proxy {
                (ts.proxy_file, ts.proxy_firma) = (b.file.clone(), *firma);
            }
            ts.takes = t.takes.iter().map(|take| take.iter().map(|c| clip_state(c, sr)).collect()).collect();
            ts.escenario = if t.escenario.iter().all(|c| c.is_none()) { vec![] } else { t.escenario.iter().map(|c| c.as_ref().map(|c| clip_state(c, sr))).collect() };
            ts.comp = t.comp.iter().map(|&(a, b, k)| (a as f64 / sr, if b == u64::MAX { f64::MAX } else { b as f64 / sr }, k)).collect();
            let p = &t.params;
            (ts.group, ts.gain, ts.pan, ts.input) = (t.group, p.gain.get(), p.pan.get(), t.input);
            (ts.mute, ts.solo, ts.monitor) = (p.mute.load(Relaxed), p.solo.load(Relaxed), p.monitor.load(Relaxed));
            ts.in_gain_db = widgets::db(p.in_gain.get());
            ts.clips = t.clips.iter().map(|c| clip_state(c, sr)).collect();
            ts.fx = t
                .fx
                .iter()
                .map(|f| FxState { kind: f.clave(), params: params_guardables(f), bypass: f.bypass.load(Relaxed), sidechain: index(f.sidechain.load(Relaxed)), estado: estado_vst3(f) })
                .collect();
            ts.synth = t.synth.as_ref().map(|s| s.params.iter().map(|p| p.get()).collect()).unwrap_or_default();
            (ts.instrument, ts.icon) = (t.instrument.clone(), t.icon.clone());
            ts.plugin_params = t.plugin.as_ref().map(|p| p.params.iter().map(|a| a.get()).collect()).unwrap_or_default();
            ts.plugin_estado = t.plugin.as_deref().map(estado_vst3).unwrap_or_default();
            if let Some(v) = &t.video {
                (ts.video, ts.video_start) = (v.file.clone(), t.video_start as f64 / sr);
            }
            (ts.vol_auto, ts.pan_auto, ts.gain_auto) = (secs(&t.vol_auto), secs(&t.pan_auto), secs(&t.gain_auto));
            ts.height = t.height;
            ts
        });
        Project {
            output_device: self.audio.output.clone(),
            input_device: self.audio.input.clone(),
            sample_rate: self.audio.rate,
            buffer: self.audio.buffer,
            rec_bits: self.rec_bits,
            bpm: self.s.tempo.first().map_or(e.bpm.get(), |t| t.1),
            tempo_map: self.s.tempo.iter().map(|&(f, b)| (f as f64 / sr, b)).collect(),
            signature: (e.beats.load(Relaxed), e.unit.load(Relaxed)),
            metronome: e.metronome.load(Relaxed),
            looping: e.looping.load(Relaxed),
            loop_secs: (e.loop_start.load(Relaxed) as f64 / sr, e.loop_end.load(Relaxed) as f64 / sr),
            groups: self.s.groups.iter().map(|g| GroupState { name: g.name.clone(), color: rgb3(g.color), edit: g.edit }).collect(),
            tracks: tracks.collect(),
            comp_xfade_ms: self.xfade_ms,
            meta: self.meta.clone(),
            markers: self.s.markers.iter().map(|(f, n)| (*f as f64 / sr, n.clone())).collect(),
            chords: self.s.chords.iter().map(|(a, b, n)| (*a as f64 / sr, *b as f64 / sr, n.clone())).collect(),
            sections: self.s.sections.iter().map(|(a, b, n)| (*a as f64 / sr, *b as f64 / sr, n.clone())).collect(),
            partitura: (self.partitura_app.doc != project::partitura::Partitura::default()).then(|| self.partitura_app.doc.clone()),
            master_fx: self.master_fx.iter().map(|f| FxState { kind: f.clave(), params: params_guardables(f), bypass: f.bypass.load(Relaxed), sidechain: None, estado: estado_vst3(f) }).collect(),
            controles_midi: self.controles_del_proyecto(),
            ..Default::default()
        }
    }

    /// Reinicia el motor (dispositivos, frecuencia, buffer o proyecto nuevo) y carga `p`.
    fn reload(&mut self, dir: PathBuf, p: Project) -> anyhow::Result<()> {
        self.stop();
        let cfg = audio_config(&p);
        // Con el mismo dispositivo y formato, el audio abierto se reutiliza: cerrar y reabrir PipeWire
        // dos veces seguidas (abrir un proyecto con doble clic, o recuperar el autoguardado justo
        // después de abrirlo) dejaba la ventana colgada.
        if self.streams.is_some() && cfg == self.audio {
            let e = &self.engine;
            e.secuencia.store(None);
            e.preview.store(None);
            e.looping.store(false, Relaxed);
            e.pos.store(0, Relaxed);
            self.dir = dir;
            self.apply_project(p);
            return Ok(());
        }
        // Cerrar y reabrir la interfaz (USB por PipeWire) se hace en el hilo del audio, con un límite:
        // si ALSA se queda esperando, la ventana sigue respondiendo.
        let anterior = self.streams.take();
        (self.old_graph, self.midi_in) = (None, vec![]);
        let (engine, streams) = match Engine::abrir_en_hilo(&cfg, anterior, LIMITE_AUDIO) {
            Ok(v) => v,
            Err(e) => {
                // Si el dispositivo o formato nuevo no abre, se vuelve al que funcionaba.
                informes::registrar("ERROR", &format!("No se pudo abrir el audio ({}): {e:#}", describir_audio(&cfg)));
                let (engine, streams) = Engine::abrir_en_hilo(&self.audio, None, LIMITE_AUDIO)?;
                (self.engine, self.streams) = (engine, Some(streams));
                self.dirty = true;
                return Err(e);
            }
        };
        informes::registrar("INFO", &format!("Audio: {} · {}", describir_audio(&cfg), self.engine.sistema));
        informes::contexto("Audio", describir_audio(&cfg));
        engine.clic_nivel.set(self.config.clic_nivel);
        engine.clic_acento.set(self.config.clic_acento);
        self.midi_in = engine::connect_midi(&self.config.midi_port, engine.midi_tx.clone());
        (self.engine, self.streams, self.dir) = (engine, Some(streams), dir);
        self.apply_project(p);
        Ok(())
    }

    fn save(&mut self) {
        self.meta.saved_at = now_text();
        let r = self.to_project().save(&self.dir);
        self.cambios &= r.is_err();
        if r.is_ok() {
            self.foto_guardada = serde_json::to_value(self.to_project()).ok();
            // Recientes = lo último trabajado: guardar la sube al primer lugar.
            self.config.recent.retain(|d| d != &self.dir);
            self.config.recent.insert(0, self.dir.clone());
            self.config.recent.truncate(12);
            self.config.save();
        }
        self.report(format!("Proyecto guardado en {}", self.dir.display()), r);
    }

    fn save_as(&mut self) -> anyhow::Result<()> {
        let dialog = rfd::FileDialog::new().set_title("Guardar proyecto en carpeta").set_directory(projects_dir());
        let Some(dir) = dialog.pick_folder() else {
            return Ok(());
        };
        for b in self.s.tracks.iter().flat_map(|t| &t.clips).filter_map(|c| c.buf()) {
            let to = dir.join(&b.file);
            if !to.exists() {
                fs::create_dir_all(to.parent().unwrap())?;
                fs::copy(self.dir.join(&b.file), to)?;
            }
        }
        self.dir = dir;
        self.to_project().save(&self.dir)?;
        self.apply_project(self.to_project());
        Ok(())
    }

    fn open_dir(&mut self, dir: PathBuf) -> anyhow::Result<()> {
        let p = if project::existe(&dir) { Project::load(&dir)? } else { Project::default() };
        // Si quedaron cambios sin guardar (cierre inesperado), se ofrece recuperarlos.
        self.recuperar = Project::autoguardado_pendiente(&dir);
        if self.recuperar.is_none() {
            p.save(&dir)?;
        }
        self.cambios = false;
        self.reload(dir, p)
    }

    fn open_dialog(&mut self, new: bool) -> anyhow::Result<()> {
        let _ = fs::create_dir_all(projects_dir());
        if new {
            let Some(dir) = rfd::FileDialog::new().set_title(tr("Elige o crea la carpeta de la canción nueva")).set_directory(projects_dir()).pick_folder() else {
                return Ok(());
            };
            return self.open_dir(dir);
        }
        // Abrir: el archivo .qtm (o .qproj de versiones anteriores) o una sesión de otro programa.
        let dialogo = rfd::FileDialog::new()
            .set_title(tr("Abrir canción"))
            .set_directory(projects_dir())
            .add_filter(tr("Canción QUANTUM (.qtm)"), &[project::EXT, "qproj"])
            .add_filter(tr("Sesión de otro programa"), &["dawproject", "song", "cpr", "npr", "ptx", "ptf", "pts"]);
        let Some(f) = dialogo.pick_file() else {
            return Ok(());
        };
        if sesiones::es_sesion(&f) {
            return self.abrir_sesion_externa(&f);
        }
        self.open_dir(project::carpeta_de(&f))
    }

    fn import(&mut self, paths: Vec<PathBuf>) {
        let at = self.pos();
        for src in paths {
            let r = self.import_one(&src, at, None);
            self.report(format!("Importado: {}", src.display()), r);
        }
    }

    /// Copia el archivo a "Audio Files/" (sin sobrescribir) y lo coloca en `into` o en una pista nueva.
    fn import_one(&mut self, src: &Path, at: u64, into: Option<usize>) -> anyhow::Result<()> {
        if src.extension().is_some_and(|e| e.eq_ignore_ascii_case("mid") || e.eq_ignore_ascii_case("midi")) {
            return self.importar_midi(src, at);
        }
        let buf = self.traer_audio(src)?;
        let stem = src.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let i = match into.filter(|&i| self.s.tracks.get(i).is_some_and(|t| !t.midi())) {
            Some(i) => {
                self.edit();
                i
            }
            None => {
                self.add_track(stem, TrackKind::AudioStereo);
                self.s.tracks.len() - 1
            }
        };
        self.s.tracks[i].clips.push(Clip::audio(buf, at));
        Ok(())
    }

    /// Decodifica `src` y lo deja como WAV en «Audio Files» (sin sobrescribir): el audio de la región.
    fn traer_audio(&mut self, src: &Path) -> anyhow::Result<Arc<AudioBuf>> {
        let frames = engine::decode(src, self.engine.sample_rate)?;
        let stem = src.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let audio_dir = self.dir.join(AUDIO_DIR);
        fs::create_dir_all(&audio_dir)?;
        // El proyecto trabaja siempre en WAV: cualquier formato importado (MP3, FLAC, M4A…) se guarda
        // en «Audio Files» como WAV a la frecuencia del proyecto y con la resolución de grabación.
        let ya_dentro = src.parent() == Some(audio_dir.as_path()) && src.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"));
        let name = if ya_dentro {
            src.file_name().unwrap_or_default().to_string_lossy().to_string()
        } else {
            let mut name = format!("{}.wav", safe(&stem));
            let mut n = 1;
            while audio_dir.join(&name).exists() {
                (name, n) = (format!("{}-{n}.wav", safe(&stem)), n + 1);
            }
            let samples: Vec<f32> = frames.iter().flatten().copied().collect();
            project::write_wav(&audio_dir.join(&name), self.engine.sample_rate, 2, self.rec_bits, &samples)?;
            name
        };
        Ok(AudioBuf::new(format!("{AUDIO_DIR}/{name}"), frames))
    }

    /// Guarda audio procesado como archivo nuevo del proyecto (las ediciones nunca tocan el original).
    fn write_audio(&self, base: &str, tag: &str, frames: Vec<[f32; 2]>) -> anyhow::Result<Arc<AudioBuf>> {
        let stem = Path::new(base).file_stem().unwrap_or_default().to_string_lossy().to_string();
        let file = format!("{AUDIO_DIR}/{}-{tag}-{}.wav", safe(&stem), stamp());
        let samples: Vec<f32> = frames.iter().flatten().copied().collect();
        project::write_wav(&self.dir.join(&file), self.engine.sample_rate, 2, 32, &samples)?;
        Ok(AudioBuf::new(file, frames))
    }

    fn add_fx(&mut self, i: usize, kind: FxKind) {
        self.edit();
        self.s.tracks[i].fx.push(Arc::new(Fx::new(kind, self.engine.sample_rate)));
        self.abrir_efectos(i);
    }

    /// Añade un plugin LV2 como efecto de la pista y lo muestra en Dispositivos.
    fn add_fx_lv2(&mut self, i: usize, info: &Arc<engine::lv2::Info>) {
        match Fx::lv2(info, self.engine.sample_rate) {
            Some(fx) => {
                self.edit();
                self.s.tracks[i].fx.push(Arc::new(fx));
                self.abrir_efectos(i);
                self.status = format!("{} {} {}", info.nombre, tr("añadido a"), self.s.tracks[i].name);
            }
            None => self.status = format!("{} {}", tr("No se pudo abrir el plugin"), info.nombre),
        }
    }

    /// Añade un plugin VST3 como efecto de la pista y lo muestra en Dispositivos.
    fn add_fx_vst3(&mut self, i: usize, info: &Arc<engine::vst3::Info>) {
        // Un instrumento (Kontakt, Decent Sampler…) en una pista MIDI va como instrumento: como
        // efecto no recibiría las notas.
        if info.instrumento && self.s.tracks[i].midi() {
            self.set_instrumento_vst3(i, info);
            return;
        }
        match Fx::vst3(info, self.engine.sample_rate) {
            // Al abrirlo resultó ser un instrumento (su categoría real): en una pista MIDI, instrumento.
            Ok(fx) if self.s.tracks[i].midi() && fx.vst3.as_ref().is_some_and(|v| v.info.instrumento) => self.poner_instrumento_vst3(i, Arc::new(fx)),
            Ok(fx) => {
                self.edit();
                self.s.tracks[i].fx.push(Arc::new(fx));
                self.abrir_efectos(i);
                self.status = format!("{} {} {}", info.nombre, tr("añadido a"), self.s.tracks[i].name);
            }
            Err(e) => self.status = format!("{} {}: {e}", tr("No se pudo abrir el plugin"), info.nombre),
        }
    }

    /// Pone un instrumento VST3 en la pista MIDI `i` y abre su ventana (allí se eligen sonidos y
    /// librerías, como en Decent Sampler).
    fn set_instrumento_vst3(&mut self, i: usize, info: &Arc<engine::vst3::Info>) {
        match Fx::vst3(info, self.engine.sample_rate) {
            Ok(fx) => self.poner_instrumento_vst3(i, Arc::new(fx)),
            Err(e) => self.status = format!("{} {}: {e}", tr("No se pudo abrir el plugin"), info.nombre),
        }
    }

    /// Pone un VST3 ya abierto como instrumento de la pista `i` y abre su ventana.
    fn poner_instrumento_vst3(&mut self, i: usize, fx: Arc<Fx>) {
        let Some(v) = fx.vst3.clone() else { return };
        self.edit();
        let t = &mut self.s.tracks[i];
        (t.instrument, t.sampler, t.plugin) = (v.info.clave(), None, Some(fx.clone()));
        let id = t.id;
        self.pending_inst.retain(|p| p.0 != id);
        self.status = format!("{} {} «{}»", v.info.nombre, tr("suena en"), self.s.tracks[i].name);
        self.dirty = true;
        self.abrir_efectos(i);
        self.abrir_ventana_plugin(&fx);
    }

    /// Abre la ventana propia de un plugin VST3. Si ya tenía una (aunque se haya perdido detrás de
    /// otras o el gestor de ventanas la haya cerrado sin avisar), la cierra y abre una nueva al frente.
    pub fn abrir_ventana_plugin(&mut self, fx: &Arc<Fx>) {
        let Some(v) = fx.vst3.clone() else { return };
        self.cerrar_ventana_plugin(fx);
        let mut ventana = engine::vst3::PluginWindow::new(v.plugin.clone());
        match ventana.open() {
            Ok(()) => {
                informes::registrar("INFO", &format!("Ventana del plugin abierta: {}", v.info.nombre));
                self.ventanas_plugin.push((v, ventana));
            }
            Err(e) => {
                informes::registrar("ERROR", &format!("No se pudo abrir la ventana de {}: {e}", v.info.nombre));
                self.status = format!("{} {}: {e}", tr("No se pudo abrir la ventana de"), v.info.nombre);
            }
        }
    }

    /// ¿Tiene abierta su ventana este plugin?
    pub fn ventana_plugin_abierta(&self, fx: &Fx) -> bool {
        fx.vst3.as_ref().is_some_and(|v| self.ventanas_plugin.iter().any(|(i, _)| Arc::ptr_eq(i, v)))
    }

    /// Cierra la ventana de un plugin VST3.
    pub fn cerrar_ventana_plugin(&mut self, fx: &Fx) {
        if let Some(v) = &fx.vst3 {
            self.ventanas_plugin.retain_mut(|(i, w)| {
                let es = Arc::ptr_eq(i, v);
                if es {
                    w.close();
                }
                !es
            });
        }
    }

    /// Atiende las ventanas de plugins abiertas (cada cuadro): sus eventos y temporizadores, y quita
    /// las que el usuario cerró o cuyo plugin ya no está en ninguna pista.
    fn servir_ventanas_plugin(&mut self, ctx: &egui::Context) {
        // Todos los VST3 (con o sin ventana): reinicios pedidos por el plugin y sus temporizadores.
        let mut hay = false;
        for f in self.s.tracks.iter().flat_map(|t| t.plugin.iter().chain(&t.fx)).chain(&self.master_fx) {
            if let Some(v) = &f.vst3 {
                engine::vst3::servir_plugin(v);
                hay = true;
            }
        }
        if hay {
            engine::vst3::atender_temporizadores();
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if self.ventanas_plugin.is_empty() {
            return;
        }
        let en_uso = |v: &Arc<engine::vst3::Instancia>, s: &Self| {
            s.s.tracks.iter().any(|t| t.plugin.iter().chain(&t.fx).any(|f| f.vst3.as_ref().is_some_and(|x| Arc::ptr_eq(x, v)))) || s.master_fx.iter().any(|f| f.vst3.as_ref().is_some_and(|x| Arc::ptr_eq(x, v)))
        };
        let quedan: Vec<bool> = self.ventanas_plugin.iter().map(|(v, w)| en_uso(v, self) && engine::vst3::servir_ventana(w, &v.plugin)).collect();
        let mut k = 0;
        self.ventanas_plugin.retain_mut(|(_, w)| {
            let sigue = quedan[k];
            k += 1;
            if !sigue {
                w.close();
            }
            sigue
        });
        // Los plugins dibujan con sus temporizadores: la interfaz sigue atendiéndolos ~60 veces por segundo.
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
    }

    /// Pone un instrumento LV2 en la pista MIDI `i` (reemplaza al sintetizador o al instrumento real).
    fn set_instrumento_lv2(&mut self, i: usize, info: &Arc<engine::lv2::Info>) {
        let Some(fx) = Fx::lv2(info, self.engine.sample_rate) else {
            self.status = format!("{} {}", tr("No se pudo abrir el plugin"), info.nombre);
            return;
        };
        self.edit();
        let t = &mut self.s.tracks[i];
        (t.instrument, t.sampler, t.plugin) = (format!("lv2:{}", info.uri), None, Some(Arc::new(fx)));
        let id = t.id;
        self.pending_inst.retain(|p| p.0 != id);
        self.status = format!("{} {} «{}»", info.nombre, tr("suena en"), self.s.tracks[i].name);
        self.abrir_efectos(i);
    }

    /// Muestra el instrumento y los efectos de la pista abajo, en la pestaña Dispositivos (también bajo
    /// la consola de la vista MIX). Si la ventana de plugins ya está abierta, se usa esa, al frente.
    fn abrir_efectos(&mut self, i: usize) {
        self.last_track = Some(i);
        if self.fx_window.is_some() {
            self.fx_window = Some(i);
            self.enfocar_ventana = Some("fx");
        } else {
            (self.show_mixer, self.bottom_tab) = (true, 6);
        }
    }

    /// Quita también el QUANTUM Synth: la pista MIDI queda sin instrumento (no suena hasta ponerle
    /// uno). Se guarda en el proyecto con el instrumento `SIN_INSTRUMENTO`.
    fn quitar_synth(&mut self, i: usize) {
        self.quitar_instrumento(i);
        self.s.tracks[i].instrument = SIN_INSTRUMENTO.into();
        self.status = format!("«{}» {}", self.s.tracks[i].name, tr("quedó sin instrumento"));
    }

    /// Un plugin VST3 que está como efecto en una pista MIDI pasa a ser su instrumento (recibe el
    /// MIDI de la pista y deja de sonar el Synth).
    fn efecto_a_instrumento(&mut self, i: usize, j: usize) {
        let Some(fx) = self.s.tracks[i].fx.get(j).cloned() else { return };
        let Some(v) = fx.vst3.clone() else { return };
        self.edit();
        let t = &mut self.s.tracks[i];
        t.fx.remove(j);
        (t.instrument, t.sampler, t.plugin) = (v.info.clave(), None, Some(fx));
        let id = t.id;
        self.pending_inst.retain(|p| p.0 != id);
        self.status = format!("{} {} «{}»", v.info.nombre, tr("suena en"), self.s.tracks[i].name);
        self.dirty = true;
    }

    /// Quita el instrumento propio de una pista MIDI: vuelve a sonar el QUANTUM Synth.
    fn quitar_instrumento(&mut self, i: usize) {
        self.edit();
        let t = &mut self.s.tracks[i];
        let id = t.id;
        (t.instrument, t.sampler, t.plugin) = (String::new(), None, None);
        self.pending_inst.retain(|p| p.0 != id);
        self.loading.retain(|p| p.0 != id);
        self.dirty = true;
    }

    /// ¿Hay algo sin guardar? Ediciones, y también mezcla, panorama, metrónomo o bucle (todo lo que
    /// guarda el proyecto), comparando con cómo estaba al abrirlo o guardarlo.
    fn hay_cambios_sin_guardar(&self) -> bool {
        self.cambios || self.foto_guardada.as_ref().is_none_or(|f| serde_json::to_value(self.to_project()).ok().as_ref() != Some(f))
    }

    /// Guarda con el nombre elegido (si cambió, se renombra la carpeta del proyecto) y cierra.
    fn guardar_y_cerrar(&mut self, nombre: &str) -> anyhow::Result<()> {
        self.renombrar_carpeta(nombre)?;
        self.meta.saved_at = now_text();
        self.to_project().save(&self.dir)?;
        self.cambios = false;
        Ok(())
    }

    /// Renombra la carpeta del proyecto (el nombre de la canción en disco) y la lista de recientes.
    fn renombrar_carpeta(&mut self, nombre: &str) -> anyhow::Result<()> {
        let nombre = safe(nombre.trim());
        anyhow::ensure!(!nombre.is_empty(), "{}", tr("Escribe un nombre para el proyecto"));
        anyhow::ensure!(!self.recording(), "{}", tr("Para la grabación antes de renombrar"));
        if self.dir.file_name().is_none_or(|n| n.to_string_lossy() != nombre) {
            let destino = self.dir.with_file_name(&nombre);
            anyhow::ensure!(!destino.exists(), "{} «{nombre}»", tr("Ya existe un proyecto llamado"));
            fs::rename(&self.dir, &destino)?;
            let anterior = std::mem::replace(&mut self.dir, destino.clone());
            self.config.recent.retain(|d| d != &anterior && d != &destino);
            self.config.recent.insert(0, destino);
            self.config.save();
        }
        Ok(())
    }

    /// Aviso al cerrar con cambios sin guardar: guardar (con su nombre), no guardar o seguir.
    fn dialogo_cerrar(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.cerrar_ok && !self.recording() && self.hay_cambios_sin_guardar() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            if self.cerrar.is_none() {
                self.cerrar = Some((self.dir.file_name().unwrap_or_default().to_string_lossy().to_string(), String::new()));
            }
        }
        let Some((mut nombre, error)) = self.cerrar.clone() else { return };
        let (mut guardar, mut no_guardar, mut cancelar) = (false, false, false);
        let carpeta = self.dir.parent().map(|p| p.display().to_string()).unwrap_or_default();
        egui::Modal::new(egui::Id::new("cerrar")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(egui::RichText::new(tr("¿Deseas guardar este proyecto antes de cerrar?")).size(18.0).strong());
            ui.add_space(4.0);
            ui.label(egui::RichText::new(tr("Tiene cambios que todavía no se guardaron.")).color(TEXT_DIM()));
            ui.add_space(10.0);
            ui.label(egui::RichText::new(tr("Nombre del proyecto")).size(12.0).color(TEXT_DIM()));
            let r = ui.add(egui::TextEdit::singleline(&mut nombre).desired_width(f32::INFINITY).font(egui::TextStyle::Heading));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                guardar = true;
            }
            ui.label(egui::RichText::new(format!("{} {carpeta}", tr("Se guarda en"))).size(11.0).color(TEXT_DIM()));
            if !error.is_empty() {
                ui.label(egui::RichText::new(&error).color(METER[2]));
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let b = egui::Button::new(egui::RichText::new(tr("Sí, guardar y cerrar")).strong().color(BG())).fill(ACCENT()).min_size(egui::vec2(170.0, 34.0));
                guardar |= ui.add(b).clicked();
                no_guardar = ui.add(egui::Button::new(egui::RichText::new(tr("No, cerrar sin guardar")).color(METER[2])).min_size(egui::vec2(0.0, 34.0))).clicked();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    cancelar = ui.add(egui::Button::new(tr("Cancelar")).min_size(egui::vec2(0.0, 34.0))).clicked();
                });
            });
        });
        cancelar |= ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if guardar {
            match self.guardar_y_cerrar(&nombre) {
                Ok(()) => {
                    (self.cerrar, self.cerrar_ok) = (None, true);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(e) => self.cerrar = Some((nombre, e.to_string())),
            }
        } else if no_guardar {
            // Sin guardar: tampoco queda el autoguardado para recuperar.
            Project::borrar_autoguardado(&self.dir);
            (self.cerrar, self.cerrar_ok) = (None, true);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if cancelar {
            self.cerrar = None;
        } else {
            self.cerrar = Some((nombre, error));
        }
    }

    /// ¿Incluye esta compilación QUANTUM Drummer Pro?
    fn drummer_disponible() -> bool {
        cfg!(feature = "pro")
    }

    /// Abre QUANTUM Drummer (con la pista de batería indicada, si hay).
    #[cfg_attr(not(feature = "pro"), allow(unused_variables))]
    fn abrir_drummer(&mut self, pista: Option<usize>) {
        #[cfg(feature = "pro")]
        self.abrir_drummer_en(pista);
    }

    /// QUANTUM Drummer sobre una pista: si es MIDI le pone un kit de batería (el propio si hay, si no la
    /// batería real) cuando no tiene uno, y abre el plugin con ella. Sin pista, crea una.
    fn soltar_drummer(&mut self, pista: Option<usize>) {
        let i = match pista.filter(|&i| self.s.tracks.get(i).is_some_and(|t| t.midi())) {
            Some(i) => i,
            None => {
                self.add_track(tr("Batería").to_string(), TrackKind::Midi);
                self.s.tracks.len() - 1
            }
        };
        let t = &self.s.tracks[i];
        let es_bateria = instruments::es_kit(&t.instrument) || t.instrument == "bateria" || t.instrument == "percusion" || t.instrument.ends_with(pianoroll::CAJA_RITMOS);
        if !es_bateria {
            let kit = instruments::kits().first().map(|k| k.0.clone()).unwrap_or_else(|| "bateria".into());
            if let Some(id) = instruments::id_estatico(&kit) {
                self.set_instrument(i, id);
            }
        }
        self.abrir_drummer(Some(i));
    }

    /// ¿Es una pista de batería? (kit propio, batería o percusión reales, o caja de ritmos)
    fn es_pista_bateria(&self, i: usize) -> bool {
        self.s.tracks.get(i).is_some_and(|t| t.midi() && (instruments::es_kit(&t.instrument) || matches!(t.instrument.as_str(), "bateria" | "percusion") || t.instrument.ends_with(pianoroll::CAJA_RITMOS)))
    }

    /// Abre el instrumento de la pista: en las de batería, Q Drums; en las demás, su ventana de
    /// instrumento y efectos.
    fn abrir_instrumento(&mut self, i: usize) {
        if Self::drummer_disponible() && self.es_pista_bateria(i) {
            self.abrir_drummer(Some(i));
        } else {
            self.abrir_efectos(i);
        }
    }

    /// ¿Admite efectos la pista? (todas menos las de video)
    fn admite_efectos(&self, i: usize) -> bool {
        self.s.tracks.get(i).is_some_and(|t| t.kind != TrackKind::Video)
    }

    // ---------- Edición ----------

    /// Guarda un punto de deshacer antes de un cambio estructural.
    fn edit(&mut self) {
        self.cambios = true;
        self.undo.push(self.s.clone());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        (self.redo, self.dirty) = (vec![], true);
    }

    fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.s, s));
            self.dirty = true;
        }
    }

    fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.s, s));
            self.dirty = true;
        }
    }

    /// Publica el estado actual al hilo de audio.
    /// Publica el estado actual al hilo de audio, en orden de proceso (orígenes antes que sus buses).
    fn sync(&mut self) {
        let ich = self.engine.in_channels;
        let order = self.process_order();
        let slot = |id: u64| order.iter().position(|&i| self.s.tracks[i].id == id);
        let graph = order.iter().map(|&i| {
            let t = &self.s.tracks[i];
            let (l, r) = canales_entrada(t, ich);
            let audio_in = matches!(t.kind, TrackKind::AudioMono | TrackKind::AudioStereo);
            // Con proxys, la pista suena desde su render (sin procesar instrumento ni efectos en vivo),
            // salvo que haya cambiado desde que se generó o se esté tocando en vivo (armada o monitoreando).
            let en_vivo = t.params.arm.load(Relaxed) || t.params.monitor.load(Relaxed);
            // Un clip lanzado desde el escenario reemplaza al arreglo de la pista (en bucle).
            let lanzado = t.lanzado.and_then(|(k, inicio)| Some((t.escenario.get(k)?.clone()?, inicio)));
            let proxy = t.proxy.as_ref().filter(|p| lanzado.is_none() && self.config.proxies && !self.render_vivo && !en_vivo && p.1 == proxies::firma(t, self.engine.sample_rate));
            // Multisalida de una batería: las piezas de cada canal suenan en su pista.
            let canales: Vec<(usize, &Vec<u8>)> = order
                .iter()
                .filter_map(|&j| {
                    let (de, notas) = self.s.tracks[j].bateria.as_ref()?;
                    (*de == t.id).then_some((slot(self.s.tracks[j].id)?, notas))
                })
                .collect();
            let salidas = (!canales.is_empty()).then(|| {
                let mut ruta = [0u8; 128];
                for (k, (_, notas)) in canales.iter().enumerate() {
                    notas.iter().for_each(|&n| ruta[n as usize & 127] = (k + 1).min(255) as u8);
                }
                engine::Salidas::new(ruta, canales.iter().map(|c| c.0).collect())
            });
            let congelada = t.congelada || proxy.is_some();
            Node {
                params: t.params.clone(),
                clips: match (&lanzado, proxy) {
                    (Some((c, inicio)), _) => (0..256u64).map(|n| Clip { start: inicio + n * c.len.max(1), selected: false, ..c.clone() }).collect(),
                    (None, Some(p)) => vec![Clip::audio(p.0.clone(), 0)],
                    (None, None) => t.clips.clone(),
                },
                fx: if proxy.is_some() { vec![] } else { t.fx.clone() },
                // Con un instrumento real (batería, piano…) no suena el sintetizador, ni mientras se carga.
                synth: if congelada || instruments::es_real(&t.instrument) || t.plugin.is_some() || t.instrument == SIN_INSTRUMENTO { None } else { t.synth.clone() },
                sampler: if congelada { None } else { t.sampler.clone() },
                plugin: if congelada { None } else { t.plugin.clone() },
                input: (audio_in && l < ich).then_some((l, r)),
                midi_puerto: None,
                vol_auto: t.vol_auto.clone(),
                gain_auto: t.gain_auto.iter().map(|&(f, v)| (f, ganancia_db(v))).collect(),
                pan_auto: t.pan_auto.clone(),
                sends: t.sends.iter().filter_map(|&(id, g)| Some((slot(id)?, g))).collect(),
                to_master: t.to_master,
                bus: self.s.tracks.iter().any(|o| o.sends.iter().any(|s| s.0 == t.id)),
                click: t.kind == TrackKind::Click,
                recv: Node::recv_buffer(),
                salida: Node::recv_buffer(),
                salidas,
            }
        });
        let graph: Vec<Node> = graph.collect();
        // Sidechain: cada Curves lee la señal de su pista clave por su posición en el grafo.
        for &i in &order {
            for fx in &self.s.tracks[i].fx {
                let id = fx.sidechain.load(Relaxed);
                fx.clave.store(if id == 0 { 0 } else { slot(id).map_or(0, |k| k + 1) }, Relaxed);
            }
        }
        self.old_graph = Some(self.engine.graph.swap(Arc::new(graph)));
        self.engine.tempo.store(Arc::new(self.s.tempo.clone()));
        self.dirty = false;
    }

    /// Asigna un instrumento real del catálogo a una pista MIDI (lo descarga si hace falta).
    fn set_instrument(&mut self, i: usize, id: &'static str) {
        let t = &mut self.s.tracks[i];
        (t.instrument, t.sampler, t.plugin) = (id.to_string(), None, None);
        self.pending_inst.retain(|p| p.0 != t.id);
        self.pending_inst.push((t.id, id));
        self.dirty = true;
    }

    /// Avanza descargas y cargas de instrumentos; cuando un sampler está listo se asigna a su pista.
    fn poll_instruments(&mut self) {
        let rate = self.engine.sample_rate;
        for (track, id) in std::mem::take(&mut self.pending_inst) {
            if instruments::installed(id) {
                self.loading.push((track, instruments::load(id, rate)));
                self.status = format!("Cargando {}…", instruments::nombre(id));
            } else if instruments::find(id).is_none() {
                // Un kit propio que ya no está (se borró su carpeta).
                self.status = format!("{} {id}", tr("No se encontró el kit"));
            } else {
                let status = self.downloads.entry(id).or_insert_with(|| {
                    let s = Arc::new(std::sync::Mutex::new(String::new()));
                    instruments::install(instruments::find(id).unwrap(), s.clone());
                    s
                });
                let st = status.lock().map(|s| s.clone()).unwrap_or_default();
                if st.starts_with("Error") {
                    self.status = format!("{}: {st}", instruments::find(id).map_or(id, |e| e.name));
                    self.downloads.remove(id);
                } else {
                    self.pending_inst.push((track, id));
                }
            }
        }
        let mut done = vec![];
        for (k, (track, rx)) in self.loading.iter().enumerate() {
            if let Ok(r) = rx.try_recv() {
                done.push(k);
                match (r, self.s.tracks.iter_mut().find(|t| t.id == *track)) {
                    (Ok(s), Some(t)) => {
                        self.status = format!("Instrumento listo: {} en «{}»", instruments::find(&t.instrument).map_or("", |e| e.name), t.name);
                        t.sampler = Some(s);
                        self.dirty = true;
                    }
                    (Err(e), _) => self.status = format!("No se pudo cargar el instrumento: {e}"),
                    _ => {}
                }
            }
        }
        done.into_iter().rev().for_each(|k| _ = self.loading.remove(k));
    }

    fn xfade(&self) -> u64 {
        (self.xfade_ms as f64 / 1000.0 * self.sr()) as u64
    }

    /// Elige la toma `k` para el tramo `[a, b)` de la pista `i` y recalcula sus regiones.
    fn comp_take(&mut self, i: usize, a: u64, b: u64, k: usize) {
        let xf = self.xfade();
        let t = &mut self.s.tracks[i];
        colocar_toma(t, a, b, k, xf);
        self.dirty = true;
    }

    fn deselect_clips(&mut self) {
        self.s.tracks.iter_mut().flat_map(|t| &mut t.clips).for_each(|c| c.selected = false);
    }

    fn select_all(&mut self) {
        self.s.tracks.iter_mut().flat_map(|t| &mut t.clips).for_each(|c| c.selected = true);
    }

    /// Extrae la selección: el rango de tiempo (en pistas seleccionadas o todas) o los clips seleccionados.
    fn extract(&mut self, remove: bool) -> Vec<(usize, Clip)> {
        let any_track = self.s.tracks.iter().any(|t| t.selected);
        let razor = self.razor_lanes;
        let mut taken = vec![];
        for (i, t) in self.s.tracks.iter_mut().enumerate() {
            let in_razor = razor.map_or(!any_track || t.selected, |(l0, l1)| (l0..=l1).contains(&i));
            match self.time_sel {
                Some((a, b)) if in_razor => {
                    taken.extend(t.clips.iter().filter_map(|c| c.trim(a, b)).map(|c| (i, c)));
                    if remove {
                        t.clips = t.clips.iter().flat_map(|c| [c.trim(0, a), c.trim(b, u64::MAX)]).flatten().collect();
                        // Razor: también se borran los puntos de automatización del rango.
                        t.vol_auto.retain(|p| p.0 < a || p.0 >= b);
                        t.gain_auto.retain(|p| p.0 < a || p.0 >= b);
                        t.pan_auto.retain(|p| p.0 < a || p.0 >= b);
                    }
                }
                Some(_) => {}
                None => {
                    taken.extend(t.clips.iter().filter(|c| c.selected).map(|c| (i, c.clone())));
                    if remove {
                        t.clips.retain(|c| !c.selected);
                    }
                }
            }
        }
        taken
    }

    fn copy(&mut self, cut: bool) {
        if cut {
            self.edit();
        }
        self.clipboard = self.extract(cut);
        // egui solo emite el evento de pegar si el portapapeles del sistema tiene texto.
        self.ctx.copy_text("quantum-daw:clips".into());
        let n = self.clipboard.len();
        self.status = if n == 0 { "Nada seleccionado: haz clic en una región o arrastra una selección de tiempo".into() } else { format!("{n} región(es) en el portapapeles") };
    }

    fn delete(&mut self) {
        self.edit();
        self.extract(true);
    }

    /// Pega en el cursor, en las pistas de origen, y mueve el cursor al final.
    fn paste(&mut self) {
        let Some(base) = self.clipboard.iter().map(|c| c.1.start).min() else {
            return;
        };
        self.edit();
        self.deselect_clips();
        let (pos, mut end) = (self.pos(), self.pos());
        for (i, c) in self.clipboard.clone() {
            if let Some(t) = self.s.tracks.get_mut(i) {
                let c = Clip { start: pos + c.start - base, selected: true, ..c };
                end = end.max(c.end());
                t.clips.push(c);
            }
        }
        let mut pistas: Vec<usize> = self.clipboard.iter().map(|c| c.0).collect();
        pistas.sort_unstable();
        pistas.dedup();
        self.fundir_solapes(pistas);
        self.engine.pos.store(end, Relaxed);
    }

    /// Razor: mueve el contenido del rango (regiones y automatización) `delta` frames en las mismas pistas.
    fn move_razor(&mut self, delta: i64) {
        let Some((a, b)) = self.time_sel else { return };
        self.edit();
        let lanes = self.razor_lanes;
        let shift = |f: u64| (f as i64 + delta).max(0) as u64;
        let autos: Vec<(usize, Automation, Automation)> = self
            .s
            .tracks
            .iter()
            .enumerate()
            .filter(|(i, t)| lanes.map_or(t.selected || !self.s.tracks.iter().any(|t| t.selected), |(l0, l1)| (l0..=l1).contains(i)))
            .map(|(i, t)| (i, t.vol_auto.iter().filter(|p| p.0 >= a && p.0 < b).copied().collect(), t.pan_auto.iter().filter(|p| p.0 >= a && p.0 < b).copied().collect()))
            .collect();
        let taken = self.extract(true);
        let mut pistas: Vec<usize> = taken.iter().map(|c| c.0).collect();
        for (i, mut c) in taken {
            c.start = shift(c.start);
            self.s.tracks[i].clips.push(c);
        }
        pistas.sort_unstable();
        pistas.dedup();
        self.fundir_solapes(pistas);
        for (i, vol, pan) in autos {
            let t = &mut self.s.tracks[i];
            for (dst, pts) in [(&mut t.vol_auto, vol), (&mut t.pan_auto, pan)] {
                dst.extend(pts.into_iter().map(|(f, v)| (shift(f), v)));
                dst.sort_by_key(|p| p.0);
            }
        }
        self.time_sel = Some((shift(a), shift(b)));
    }

    /// Edición vinculada: al seleccionar una región, se seleccionan las que coinciden en el tiempo en su grupo.
    fn select_linked(&mut self, i: usize, j: usize) {
        let Some(g) = self.s.tracks[i].group.filter(|&g| self.s.groups.get(g).is_some_and(|g| g.edit)) else {
            return;
        };
        let (a, b) = (self.s.tracks[i].clips[j].start, self.s.tracks[i].clips[j].end());
        for t in self.s.tracks.iter_mut().filter(|t| t.group == Some(g)) {
            t.clips.iter_mut().filter(|c| c.start < b && c.end() > a).for_each(|c| c.selected = true);
        }
    }

    /// Divide en `at` los clips seleccionados; si no hay, los de las pistas seleccionadas (o todas).
    fn split(&mut self, at: u64) {
        let any_clip = self.s.tracks.iter().flat_map(|t| &t.clips).any(|c| c.selected);
        let any_track = self.s.tracks.iter().any(|t| t.selected);
        self.edit();
        for t in self.s.tracks.iter_mut() {
            let track_on = !any_track || t.selected;
            let parts = t.clips.iter().flat_map(|c| if (any_clip && c.selected) || (!any_clip && track_on) { [c.trim(0, at), c.trim(at, u64::MAX)] } else { [Some(c.clone()), None] });
            t.clips = parts.flatten().collect();
        }
        // Tras cortar no queda nada seleccionado: así un clic elige solo la parte que se quiere borrar
        // (antes las dos mitades quedaban seleccionadas y Suprimir borraba de más).
        self.deselect_clips();
        self.status = tr("Región dividida: haz clic en la parte que quieras eliminar").into();
    }

    /// Ordena las regiones de las pistas `pistas` por inicio (la que empieza después queda encima) y
    /// aplica un crossfade automático donde dos regiones de audio se solapan.
    fn fundir_solapes(&mut self, pistas: impl IntoIterator<Item = usize>) {
        let xf = self.xfade().max(64);
        for i in pistas {
            if let Some(t) = self.s.tracks.get_mut(i) {
                fundir_solapes(&mut t.clips, xf);
            }
        }
    }

    /// Aplica una operación a las regiones seleccionadas. El audio procesado se guarda como archivo nuevo.
    fn region_op(&mut self, op: RegionOp) -> anyhow::Result<()> {
        self.edit();
        self.region_op_no_undo(op)
    }

    /// Cambia el tempo del tramo `[a, b)`. Si `adapt`, el audio y el MIDI de todas las pistas en
    /// ese tramo se estiran al nuevo tempo y lo que viene después se desplaza; si no, solo cambia
    /// la rejilla (y el metrónomo) en ese tramo.
    fn apply_tempo(&mut self, a: u64, b: u64, bpm: f32, adapt: bool) -> anyhow::Result<()> {
        anyhow::ensure!(b > a, "el tramo de tempo está vacío");
        self.edit();
        let (sr, unit) = (self.sr(), self.engine.unit.load(Relaxed));
        let old = self.s.tempo.clone();
        let beats = engine::beats_at(&old, sr, unit, b as f64) - engine::beats_at(&old, sr, unit, a as f64);
        let after = engine::bpm_at(&old, b as f64);
        let new_len = if adapt { (beats * engine::beat_len(sr, bpm, unit)) as u64 } else { b - a };
        let delta = new_len as i64 - (b - a) as i64;
        let shift = |f: u64| (f as i64 + delta).max(0) as u64;
        let mut map: Vec<(u64, f32)> = old.iter().copied().filter(|s| s.0 < a).collect();
        map.push((a, bpm));
        if !old.iter().any(|s| s.0 == b) {
            map.push((shift(b), after));
        }
        map.extend(old.iter().filter(|s| s.0 >= b).map(|&(f, t)| (shift(f), t)));
        map.dedup_by_key(|s| s.0);
        self.s.tempo = map;
        if adapt && delta != 0 {
            let factor = new_len as f64 / (b - a) as f64;
            let scale = |f: u64| {
                if f < a {
                    f
                } else if f < b {
                    a + ((f - a) as f64 * factor) as u64
                } else {
                    shift(f)
                }
            };
            for t in self.s.tracks.iter_mut() {
                t.clips = t.clips.iter().flat_map(|c| [c.trim(0, a), c.trim(a, b), c.trim(b, u64::MAX)]).flatten().collect();
                t.clips.iter_mut().for_each(|c| c.selected = c.start >= a && c.start < b);
                t.clips.iter_mut().filter(|c| c.start >= b).for_each(|c| c.start = shift(c.start));
                for pts in [&mut t.vol_auto, &mut t.pan_auto] {
                    pts.iter_mut().for_each(|p| p.0 = scale(p.0));
                }
                t.video_start = scale(t.video_start);
            }
            if self.s.tracks.iter().flat_map(|t| &t.clips).any(|c| c.selected) {
                self.region_op_no_undo(RegionOp::Stretch(factor))?;
                for c in self.s.tracks.iter_mut().flat_map(|t| &mut t.clips).filter(|c| c.selected) {
                    c.start = a + ((c.start - a) as f64 * factor) as u64;
                }
            }
            for at in [&self.engine.loop_start, &self.engine.loop_end] {
                at.store(scale(at.load(Relaxed)), Relaxed);
            }
        }
        self.dirty = true;
        Ok(())
    }

    /// Añade una marca en `at` con un nombre numerado y abre el diálogo para nombrarla.
    fn add_marker(&mut self, at: u64) {
        self.edit();
        let name = format!("{} {}", tr("Marca"), self.s.markers.len() + 1);
        self.s.markers.push((at, name.clone()));
        self.s.markers.sort_by_key(|m| m.0);
        let k = self.s.markers.iter().position(|m| m.0 == at && m.1 == name).unwrap_or(0);
        self.dialog = Some(Dialog::Name(NameKind::Marker, k, name));
    }

    /// Añade un acorde o una sección en `[a, b)` y abre el diálogo para nombrarlo.
    fn add_span(&mut self, kind: NameKind, a: u64, b: u64) {
        self.edit();
        let (list, name) = match kind {
            NameKind::Chord => (&mut self.s.chords, "C".to_string()),
            _ => (&mut self.s.sections, tr("Estrofa").to_string()),
        };
        list.push((a, b, name.clone()));
        list.sort_by_key(|s| s.0);
        let k = list.iter().position(|s| s.0 == a).unwrap_or(0);
        self.dialog = Some(Dialog::Name(kind, k, name));
    }

    /// Ancho de la columna de cabeceras (ajustable arrastrando el divisor).
    fn header_w(&self) -> f32 {
        if self.config.header_w > 0.0 { self.config.header_w.clamp(timeline::HEADER_MIN, timeline::HEADER_MAX) } else { timeline::HEADER_W }
    }

    /// Las pistas de video van siempre arriba de todo (en su orden).
    fn pin_video(&mut self) {
        self.s.tracks.sort_by_key(|t| t.kind != TrackKind::Video);
    }

    /// Cambia el BPM del tramo de tempo donde está el cursor (desde el LCD).
    fn set_tempo_here(&mut self, bpm: f32) {
        let pos = self.pos();
        if let Some(seg) = self.s.tempo.iter_mut().rev().find(|s| s.0 <= pos) {
            seg.1 = bpm;
        }
        self.dirty = true;
    }

    fn region_op_no_undo(&mut self, op: RegionOp) -> anyhow::Result<()> {
        let grid = self.engine.beat_frames() / 4.0;
        let targets: Vec<(usize, usize)> = self.s.tracks.iter().enumerate().flat_map(|(i, t)| t.clips.iter().enumerate().filter(|c| c.1.selected).map(move |(j, _)| (i, j))).collect();
        anyhow::ensure!(!targets.is_empty(), "selecciona una o más regiones");
        let mut added = vec![];
        for &(i, j) in &targets {
            let c = self.s.tracks[i].clips[j].clone();
            let new = match (&c.src, op) {
                (_, RegionOp::Duplicate) => {
                    added.push((i, Clip { start: c.end(), selected: false, ..c.clone() }));
                    continue;
                }
                (_, RegionOp::ClearFades) => Clip { fade_in: 0, fade_out: 0, ..c },
                (Source::Audio(b), _) => {
                    let part = &b.frames[c.offset as usize..(c.offset + c.len) as usize];
                    let (tag, frames) = match op {
                        RegionOp::Normalize => {
                            let g = 0.966 / engine::peak(part).max(1e-6);
                            self.s.tracks[i].clips[j].gain = g;
                            continue;
                        }
                        RegionOp::Reverse => ("invertido", part.iter().rev().copied().collect()),
                        RegionOp::Stretch(f) => ("estirado", engine::stretch(part, f)),
                        RegionOp::Transpose(st) => ("transpuesto", engine::pitch_shift(part, st)),
                        _ => continue,
                    };
                    let buf = self.write_audio(&b.file, tag, frames)?;
                    let scale = buf.frames.len() as f64 / c.len.max(1) as f64;
                    let fade = |f: u64| (f as f64 * scale) as u64;
                    Clip { fade_in: fade(c.fade_in), fade_out: fade(c.fade_out), gain: c.gain, selected: true, ..Clip::audio(buf, c.start) }
                }
                (Source::Midi(notes), _) => {
                    let notes: Vec<Note> = notes
                        .iter()
                        .map(|n| match op {
                            RegionOp::Stretch(f) => Note { start: (n.start as f64 * f) as u64, len: (n.len as f64 * f) as u64, ..*n },
                            RegionOp::Transpose(st) => Note { key: (n.key as i32 + st.round() as i32).clamp(0, 127) as u8, ..*n },
                            RegionOp::Quantize => Note { start: ((n.start as f64 / grid).round() * grid) as u64, ..*n },
                            _ => *n,
                        })
                        .collect();
                    let len = if let RegionOp::Stretch(f) = op { (c.len as f64 * f) as u64 } else { c.len };
                    let offset = if let RegionOp::Stretch(f) = op { (c.offset as f64 * f) as u64 } else { c.offset };
                    Clip { src: Source::Midi(Arc::new(notes)), len, offset, ..c }
                }
            };
            self.s.tracks[i].clips[j] = new;
        }
        added.into_iter().for_each(|(i, c)| self.s.tracks[i].clips.push(c));
        Ok(())
    }

    /// Crea una región MIDI vacía de 4 compases y la abre en el piano roll.
    /// Importa un archivo .mid: una pista MIDI nueva por cada pista con notas, desde `at`.
    fn importar_midi(&mut self, src: &Path, at: u64) -> anyhow::Result<()> {
        let (pistas, bpm) = midi_archivo::leer(&fs::read(src)?)?;
        anyhow::ensure!(!pistas.is_empty(), "el archivo MIDI no tiene notas");
        self.edit();
        let sr = self.sr();
        let f = |s: f64| (s * sr) as u64;
        for p in &pistas {
            self.add_track(p.nombre.clone(), TrackKind::Midi);
            let notas: Vec<Note> = p.notas.iter().map(|&(s, l, key, vel)| Note::new(f(s), f(l).max(1), key, vel)).collect();
            let fin = notas.iter().map(|n| n.start + n.len).max().unwrap_or(0);
            let compas = self.bar_frames().max(1);
            let largo = (fin.div_ceil(compas) * compas).max(compas);
            let i = self.s.tracks.len() - 1;
            self.s.tracks[i].clips.push(Clip::new(Source::Midi(Arc::new(notas)), at, largo));
        }
        self.dirty = true;
        self.status = format!("{} {} ({} BPM)", pistas.len(), tr("pista(s) MIDI importada(s)"), bpm.round());
        Ok(())
    }

    /// Exporta a .mid una región MIDI o, sin región, todas las pistas MIDI del proyecto.
    fn exportar_midi(&mut self, region: Option<(usize, usize)>) {
        let sr = self.sr();
        let pista = |t: &Track, clips: &[&Clip]| midi_archivo::PistaMidi {
            nombre: t.name.clone(),
            notas: clips
                .iter()
                .flat_map(|c| {
                    let (o, a, b) = (c.origin(), c.start as i64, c.end() as i64);
                    c.notes().into_iter().flat_map(move |n| n.iter().map(move |n| (o + n.start as i64, n.len as i64, n.key, n.vel)).collect::<Vec<_>>()).filter(move |n| n.0 >= a && n.0 < b).map(move |(s, l, k, v)| (s as f64 / sr, l.min(b - s) as f64 / sr, k, v))
                })
                .collect(),
        };
        let pistas: Vec<_> = match region {
            Some((i, j)) => vec![pista(&self.s.tracks[i], &[&self.s.tracks[i].clips[j]])],
            None => self.s.tracks.iter().filter(|t| t.clips.iter().any(|c| c.notes().is_some())).map(|t| pista(t, &t.clips.iter().filter(|c| c.notes().is_some()).collect::<Vec<_>>())).collect(),
        };
        if pistas.iter().all(|p| p.notas.is_empty()) {
            self.status = tr("No hay notas MIDI para exportar").into();
            return;
        }
        let nombre = region.map_or_else(|| self.meta.title.clone(), |(i, _)| self.s.tracks[i].name.clone());
        let Some(ruta) = rfd::FileDialog::new().add_filter("MIDI", &["mid"]).set_directory(self.dir.join(RENDER_DIR)).set_file_name(format!("{}.mid", safe(&nombre))).save_file() else {
            return;
        };
        let bpm = self.s.tempo.first().map_or(120.0, |t| t.1 as f64);
        let r = fs::write(&ruta, midi_archivo::escribir(&pistas, bpm)).map_err(anyhow::Error::from);
        self.report(format!("MIDI exportado: {}", ruta.display()), r);
    }

    fn new_midi_region(&mut self, i: usize, at: u64) {
        self.edit();
        let clip = Clip::new(Source::Midi(Arc::new(vec![])), at, self.bar_frames() * 4);
        self.s.tracks[i].clips.push(clip);
        self.open_roll(i, self.s.tracks[i].clips.len() - 1);
    }

    fn open_roll(&mut self, i: usize, j: usize) {
        self.roll.open(i, j);
        (self.show_mixer, self.bottom_tab) = (true, 1);
        // El teclado del piano roll y los controladores MIDI suenan en esta pista (solo en esta).
        self.escuchar_en(i);
    }

    /// El teclado y los controladores MIDI pasan a sonar en la pista `i`: se apaga el monitoreo que la
    /// app había encendido en otras pistas (si no, al tocar sonaban también sus instrumentos).
    fn escuchar_en(&mut self, i: usize) {
        let Some(id) = self.s.tracks.get(i).map(|t| t.id) else { return };
        for t in self.s.tracks.iter().filter(|t| t.id != id && self.monitor_auto.contains(&t.id)) {
            t.params.monitor.store(false, Relaxed);
        }
        self.monitor_auto.retain(|&x| x == id);
        let p = &self.s.tracks[i].params;
        if !p.monitor.load(Relaxed) {
            p.monitor.store(true, Relaxed);
            self.monitor_auto.push(id);
        }
        self.dirty = true;
    }

    /// Lápiz: escribe un punto y borra los que quedan entre el trazo anterior y este.
    fn draw_point(&mut self, i: usize, f: u64, v: f32) {
        let (a, b) = match self.pencil {
            Some((li, lf)) if li == i => (lf.min(f), lf.max(f)),
            _ => (f, f),
        };
        let pts = self.s.tracks[i].auto_mut();
        pts.retain(|p| !(p.0 > a && p.0 < b) && p.0 != f);
        let k = pts.partition_point(|p| p.0 < f);
        pts.insert(k, (f, v));
        (self.pencil, self.dirty) = (Some((i, f)), true);
    }

    // ---------- Pistas y grupos ----------

    fn add_track(&mut self, name: String, kind: TrackKind) {
        self.edit();
        self.s.tracks.iter_mut().for_each(|t| t.selected = false);
        let mut t = Track::new(name, kind, rgb(PALETTE[self.s.tracks.len() % PALETTE.len()]));
        t.selected = true;
        self.s.tracks.push(t);
    }

    fn duplicate_track(&mut self, i: usize) {
        self.edit();
        let mut t = self.s.tracks[i].clone();
        let p = Params::default();
        (1..3).for_each(|k| flag(&p, k).store(flag(&t.params, k).load(Relaxed), Relaxed));
        p.gain.set(t.params.gain.get());
        p.pan.set(t.params.pan.get());
        p.in_gain.set(t.params.in_gain.get());
        t.params = Arc::new(p);
        let sr = self.engine.sample_rate;
        // Cada copia abre su propio efecto (los plugins LV2 y VST3 por su clave, con el mismo estado).
        let copiar = |f: &Arc<Fx>| {
            let n = Fx::desde_clave(&f.clave(), sr).unwrap_or_else(|| Fx::new(f.kind, sr));
            n.params.iter().zip(&f.params).for_each(|(a, b)| a.set(b.get()));
            n.bypass.store(f.bypass.load(Relaxed), Relaxed);
            restaurar_vst3(&n, &estado_vst3(f));
            Arc::new(n)
        };
        t.fx = t.fx.iter().map(copiar).collect();
        t.plugin = t.plugin.as_ref().map(copiar);
        t.synth = t.synth.as_ref().map(|s| {
            let n = Synth::default();
            n.params.iter().zip(&s.params).for_each(|(a, b)| a.set(b.get()));
            Arc::new(n)
        });
        (t.id, t.takes, t.comp) = (new_id(), vec![], vec![]);
        t.name += " (copia)";
        self.s.tracks.insert(i + 1, t);
    }

    /// Marca pistas para eliminar; se borran en `apply_deletes`, al final del cuadro.
    fn delete_tracks(&mut self, which: impl Fn(usize, &Track) -> bool) {
        self.pending_delete.extend(self.s.tracks.iter().enumerate().filter(|(i, t)| which(*i, t)).map(|(i, _)| i));
    }

    fn apply_deletes(&mut self) {
        if self.pending_delete.is_empty() {
            return;
        }
        self.edit();
        let del = std::mem::take(&mut self.pending_delete);
        let mut i = 0;
        self.s.tracks.retain(|_| {
            i += 1;
            !del.contains(&(i - 1))
        });
        (self.fx_window, self.ctx_region, self.ctx_lane, self.track_drag, self.strip_drag) = (None, None, None, None, None);
        self.roll.close();
        self.status = format!("{} pista(s) eliminada(s) · Ctrl+Z para deshacer", del.len());
    }

    /// Mueve la pista `from` a la posición `to` (índice de inserción, 0..=n).
    fn move_track(&mut self, from: usize, to: usize) {
        if to == from || to == from + 1 {
            return;
        }
        self.edit();
        let t = self.s.tracks.remove(from);
        self.s.tracks.insert(if to > from { to - 1 } else { to }, t);
        self.pin_video();
        self.fx_window = None;
        self.roll.close();
    }

    fn group_members(&self, i: usize) -> Vec<usize> {
        match self.s.tracks[i].group {
            Some(g) => (0..self.s.tracks.len()).filter(|&j| self.s.tracks[j].group == Some(g)).collect(),
            None => vec![i],
        }
    }

    /// Pistas afectadas por un botón: las seleccionadas si la pista lo está; si no, solo ella
    /// (mute y solo también afectan a su grupo).
    fn flag_targets(&self, i: usize, k: usize) -> Vec<usize> {
        match (self.s.tracks[i].selected, k) {
            (true, _) => (0..self.s.tracks.len()).filter(|&j| self.s.tracks[j].selected).collect(),
            // Mute y solo de una batería con canales separados también los mueven a ellos.
            (false, 1 | 2) => {
                let id = self.s.tracks[i].id;
                let mut v = self.group_members(i);
                let canales: Vec<usize> = (0..self.s.tracks.len()).filter(|&j| self.s.tracks[j].bateria.as_ref().is_some_and(|b| b.0 == id) && !v.contains(&j)).collect();
                v.extend(canales);
                v
            }
            _ => vec![i],
        }
    }

    /// Clic: solo esta pista · Ctrl+clic: añadir/quitar · Shift+clic: rango desde la última seleccionada.
    fn select_track(&mut self, i: usize, m: egui::Modifiers) {
        match (m.shift, self.last_track.filter(|&l| l < self.s.tracks.len())) {
            (true, Some(l)) => (l.min(i)..=l.max(i)).for_each(|k| self.s.tracks[k].selected = true),
            _ if m.command || m.shift => self.s.tracks[i].selected = !self.s.tracks[i].selected,
            _ => {
                self.s.tracks.iter_mut().for_each(|t| t.selected = false);
                self.s.tracks[i].selected = true;
            }
        }
        self.last_track = Some(i);
    }

    /// Estira la región `(i, j)` por `factor` y, según el alcance, también todas las regiones de su
    /// pista o de su grupo (sus posiciones se escalan desde la primera región).
    fn stretch_scoped(&mut self, i: usize, j: usize, factor: f64) -> anyhow::Result<()> {
        let tracks = match self.stretch_scope {
            0 => vec![],
            1 => vec![i],
            _ => self.group_members(i),
        };
        self.deselect_clips();
        if tracks.is_empty() {
            self.s.tracks[i].clips[j].selected = true;
        }
        for &k in &tracks {
            self.s.tracks[k].clips.iter_mut().for_each(|c| c.selected = true);
        }
        let anchor = self.s.tracks.iter().flat_map(|t| &t.clips).filter(|c| c.selected).map(|c| c.start).min().unwrap_or(0);
        self.region_op(RegionOp::Stretch(factor))?;
        for c in self.s.tracks.iter_mut().flat_map(|t| &mut t.clips).filter(|c| c.selected) {
            c.start = anchor + ((c.start - anchor) as f64 * factor) as u64;
        }
        Ok(())
    }

    fn group_selected(&mut self) {
        if !self.s.tracks.iter().any(|t| t.selected) {
            self.status = "Selecciona pistas para agruparlas (Ctrl+clic en las cabeceras)".into();
            return;
        }
        self.edit();
        let g = self.s.groups.len();
        self.s.groups.push(Group { name: format!("Grupo {}", g + 1), color: rgb(PALETTE[(g + 6) % PALETTE.len()]), edit: true });
        self.s.tracks.iter_mut().filter(|t| t.selected).for_each(|t| t.group = Some(g));
    }

    /// Escribe la automatización de volumen y panorama mientras se reproduce: Touch mientras se
    /// mueve el fader o el panorama, Latch desde que se toca hasta parar, Write siempre.
    fn write_automation(&mut self) {
        let (playing, pos, mostrar) = (self.playing(), self.pos(), self.show_auto);
        let writing: Vec<bool> = self
            .s
            .tracks
            .iter_mut()
            .map(|t| {
                let touching = std::mem::take(&mut t.touching);
                // Con la vista de automatización abierta, «Lectura» escribe como «Toque»: mover el fader, la
                // perilla o un control del teclado mientras suena graba la curva sin elegir otro modo.
                let modo = if mostrar && t.auto_mode == 0 { 2 } else { t.auto_mode };
                t.latched = playing && (t.latched || (modo == 3 && touching));
                playing
                    && match modo {
                        2 => touching,
                        3 => t.latched,
                        4 => true,
                        _ => false,
                    }
            })
            .collect();
        if writing.iter().zip(&self.s.tracks).any(|(w, t)| *w && t.write_last.is_none()) {
            self.edit();
        }
        for (t, &w) in self.s.tracks.iter_mut().zip(&writing) {
            t.params.auto_read.store(t.auto_mode != 1 && !w, Relaxed);
            if !w {
                // Al terminar de escribir, el motor recibe la curva nueva.
                self.dirty |= t.write_last.take().is_some();
                continue;
            }
            let from = t.write_last.unwrap_or(pos);
            let (a, b) = (from.min(pos), from.max(pos));
            for (pts, v) in [(&mut t.vol_auto, engine::fader_pos(t.params.gain.get())), (&mut t.pan_auto, t.params.pan.get())] {
                pts.retain(|p| p.0 < a || p.0 > b);
                let k = pts.partition_point(|p| p.0 < pos);
                pts.insert(k, (pos, v));
            }
            t.write_last = Some(pos);
        }
    }

    fn remove_group(&mut self, g: usize) {
        self.edit();
        self.s.groups.remove(g);
        for t in &mut self.s.tracks {
            t.group = t.group.and_then(|x| if x == g { None } else { Some(x - (x > g) as usize) });
        }
    }

    // ---------- Transporte ----------

    fn toggle_play(&mut self) {
        if self.playing() {
            self.stop()
        } else {
            // La escucha de Q Drums se detiene: suena el proyecto.
            #[cfg(feature = "pro")]
            self.detener_drummer();
            self.engine.playing.store(true, Relaxed)
        }
    }

    fn stop(&mut self) {
        self.engine.playing.store(false, Relaxed);
        self.finish_recording();
        // Parar también detiene la escucha de Q Drums.
        #[cfg(feature = "pro")]
        self.detener_drummer();
    }

    fn go(&mut self, frame: u64) {
        self.engine.pos.store(frame, Relaxed)
    }

    fn toggle_loop(&mut self) {
        let e = &self.engine;
        if e.loop_end.load(Relaxed) <= e.loop_start.load(Relaxed) {
            self.loop_all();
        } else {
            e.looping.fetch_xor(true, Relaxed);
        }
    }

    fn loop_all(&mut self) {
        self.set_loop(0, self.project_end())
    }

    fn set_loop(&mut self, a: u64, b: u64) {
        self.engine.loop_start.store(a, Relaxed);
        self.engine.loop_end.store(b, Relaxed);
        self.engine.looping.store(b > a, Relaxed);
    }

    fn drain_recording(&mut self) {
        if let Ok(mut rx) = self.engine.rec_rx.lock() {
            while let Ok(s) = rx.pop() {
                self.rec_data.push(s);
            }
        }
        if let Ok(mut rx) = self.engine.midi_rec_rx.lock() {
            while let Ok(e) = rx.pop() {
                self.rec_midi.push(e);
            }
        }
    }

    fn armed(&self, midi: bool) -> bool {
        self.s.tracks.iter().any(|t| t.params.arm.load(Relaxed) && t.midi() == midi)
    }

    fn toggle_record(&mut self) {
        if self.recording() {
            return self.stop();
        }
        if !self.armed(false) && !self.armed(true) {
            self.status = "Arma una pista con el botón R para grabar".into();
            return;
        }
        if self.armed(false) && self.engine.in_channels == 0 {
            self.status = "No hay entrada de audio: elígela en Herramientas → Configuración de audio".into();
            return;
        }
        self.drain_recording();
        (self.rec_data, self.rec_midi) = (vec![], vec![]);
        self.engine.looping.store(false, Relaxed);
        self.engine.recording.store(true, Relaxed);
        self.engine.playing.store(true, Relaxed);
        self.status = "Grabando…".into();
    }

    /// Crea las tomas: audio (con la ganancia de entrada de cada pista) y notas MIDI en las pistas armadas.
    fn finish_recording(&mut self) {
        if !self.engine.recording.swap(false, Relaxed) {
            return;
        }
        self.drain_recording();
        self.edit();
        let (start, end) = (self.engine.rec_start.load(Relaxed), self.pos());
        let (mut data, mut midi) = (std::mem::take(&mut self.rec_data), std::mem::take(&mut self.rec_midi));
        // Lo grabado llega tarde: lo que tarda el clic en salir por los parlantes y la voz en volver por
        // la entrada. Se corre hacia atrás esa latencia para que quede justo sobre el pulso.
        let (lat, lat_midi) = self.latencia_grabacion();
        let ich = self.engine.in_channels.max(1);
        let sobra = lat.saturating_sub(start) as usize;
        data.drain(..(sobra * ich).min(data.len()));
        midi.iter_mut().for_each(|m| m.0 = m.0.saturating_sub(lat_midi));
        self.colocar_grabacion(start.saturating_sub(lat), end.saturating_sub(lat), data, midi);
        informes::contexto("Latencia de grabación", format!("{:.1} ms", lat as f64 * 1000.0 / self.sr()));
    }

    /// Latencia a compensar al grabar (frames): audio (ida y vuelta) y MIDI (salida), con el ajuste fino.
    fn latencia_grabacion(&self) -> (u64, u64) {
        let ajuste = self.config.latencia_ajuste_ms as f64 / 1000.0 * self.sr();
        let medida = |f: u64| if self.config.latencia_sin_medir { 0.0 } else { f as f64 };
        let total = |f: u64| (medida(f) + ajuste).max(0.0) as u64;
        (total(self.engine.rec_latencia.load(Relaxed)), total(self.engine.rec_latencia_midi.load(Relaxed)))
    }

    /// Coloca una grabación en las pistas armadas: `data` es el audio intercalado de la entrada desde
    /// `start` y `midi` los eventos con su posición en la canción. Lo usan la grabación normal y la
    /// captura retrospectiva.
    fn colocar_grabacion(&mut self, start: u64, end: u64, data: Vec<f32>, midi: Vec<(u64, MidiEvent)>) {
        let (sr, bits, ich) = (self.engine.sample_rate, self.rec_bits, self.engine.in_channels.max(1));
        let mut notes = vec![];
        let mut held: HashMap<u8, (u64, u8)> = HashMap::new();
        // Pedal de sustain: las teclas soltadas con el pedal abajo suenan hasta que se levanta.
        let (mut pedal, mut sostenidas) = (false, vec![]);
        for &(at, e) in &midi {
            let rel = at.saturating_sub(start);
            let cerrar: Vec<u8> = match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => {
                    sostenidas.retain(|&k| k != e[1]);
                    // La misma tecla otra vez (sostenida por el pedal): la nota anterior termina aquí.
                    if let Some((s, v)) = held.insert(e[1], (rel, v)) {
                        notes.push(Note::new(s, (rel - s).max(1), e[1], v));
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
                    if pedal { vec![] } else { std::mem::take(&mut sostenidas) }
                }
                _ => vec![],
            };
            for key in cerrar {
                if let Some((s, v)) = held.remove(&key) {
                    notes.push(Note::new(s, (rel - s).max(1), key, v));
                }
            }
        }
        notes.extend(held.into_iter().map(|(key, (s, vel))| Note::new(s, end.saturating_sub(start + s).max(1), key, vel)));
        let (mut errors, mut silenciosas, mut centradas, xf) = (vec![], vec![], vec![], self.xfade());
        let ts = stamp();
        let mut open_roll = None;
        for (ti, t) in self.s.tracks.iter_mut().enumerate().filter(|(_, t)| t.params.arm.load(Relaxed)) {
            if t.midi() {
                if notes.is_empty() {
                    continue;
                }
                // Si la grabación empieza dentro de una región MIDI, las notas se suman a ella
                // (así aparecen en el piano roll); si no, se crea una región nueva.
                let j = match t.clips.iter().position(|c| c.notes().is_some() && c.start <= start && start < c.end()) {
                    Some(j) => {
                        let c = &mut t.clips[j];
                        let shift = (start as i64 - c.origin()).max(0) as u64;
                        let mut merged = c.notes().map(|n| (**n).clone()).unwrap_or_default();
                        merged.extend(notes.iter().map(|n| Note { start: n.start + shift, ..*n }));
                        c.len = c.len.max(end.saturating_sub(c.start));
                        c.src = Source::Midi(Arc::new(merged));
                        j
                    }
                    None => {
                        t.clips.push(Clip::new(Source::Midi(Arc::new(notes.clone())), start, end.saturating_sub(start).max(1)));
                        t.clips.len() - 1
                    }
                };
                open_roll = Some((ti, j));
                continue;
            }
            let mono = t.kind == TrackKind::AudioMono;
            let ((mut l, mut r), g) = (canales_entrada(t, ich), t.params.in_gain.get());
            // Pista estéreo con el micrófono en una sola entrada (un lado mudo y el otro con sonido): se
            // graba esa entrada en los dos lados y la pista queda en ella, para que no suene de un solo lado.
            if l != r {
                let pico = |c: usize| data.chunks_exact(ich).fold(0f32, |m, f| m.max(f[c].abs()));
                let (pl, pr) = (pico(l), pico(r));
                let unica = if pl < 0.001 && pr > 0.01 { Some(r) } else if pr < 0.001 && pl > 0.01 { Some(l) } else { None };
                if let Some(c) = unica {
                    (l, r) = (c, c);
                    t.input = c as u16 | ENTRADA_MONO;
                    centradas.push(format!("{} → In {}", t.name, c + 1));
                }
            }
            let frames: Vec<[f32; 2]> = data.chunks_exact(ich).map(|c| [c[l] * g, c[r] * g]).collect();
            if frames.is_empty() {
                continue;
            }
            let file = format!("{AUDIO_DIR}/{}-{ts}.wav", safe(&t.name));
            let samples: Vec<f32> = if mono { frames.iter().map(|f| f[0]).collect() } else { frames.iter().flatten().copied().collect() };
            // Toma casi en silencio (bajo -60 dB): no entró sonido por la entrada elegida.
            if samples.iter().fold(0f32, |m, s| m.max(s.abs())) < 0.001 {
                silenciosas.push(t.name.clone());
            }
            match project::write_wav(&self.dir.join(&file), sr, 2 - mono as u16, bits, &samples) {
                Ok(()) => {
                    let nc = Clip::audio(AudioBuf::new(file, frames), start);
                    // Grabar sobre material existente crea una toma nueva (comping), como en REAPER.
                    if t.takes.is_empty() && !t.clips.iter().any(|c| c.start < nc.end() && c.end() > nc.start) {
                        t.clips.push(nc);
                        continue;
                    }
                    if t.takes.is_empty() {
                        (t.takes, t.comp) = (vec![t.clips.clone()], vec![(0, u64::MAX, 0)]);
                    }
                    t.takes.push(vec![nc.clone()]);
                    // La toma nueva suena donde grabó; lo que había alrededor (editado o no) queda igual.
                    colocar_toma(t, nc.start, nc.end(), t.takes.len() - 1, xf);
                    t.show_takes = true;
                }
                Err(e) => errors.push(e.to_string()),
            }
        }
        if let Some((i, j)) = open_roll.filter(|_| self.roll.target.is_none_or(|(ti, _)| ti == open_roll.map_or(0, |o| o.0))) {
            self.roll.open(i, j);
        }
        self.status = if !errors.is_empty() {
            format!("Error al guardar la toma: {}", errors.join(", "))
        } else if !silenciosas.is_empty() {
            format!(
                "{} {}: {}",
                tr("No entró sonido en"),
                silenciosas.join(", "),
                tr("revisa el cable, la perilla de ganancia de la interfaz (y 48V si el micrófono es de condensador) y la entrada de la pista (In 1-2). Con R o I el medidor de la pista muestra lo que entra.")
            )
        } else if !centradas.is_empty() {
            format!("{} {}", tr("Grabación guardada. El micrófono entraba por una sola entrada; ahora suena al centro:"), centradas.join(", "))
        } else {
            "Grabación guardada".into()
        };
    }

    /// Zoom horizontal: desde ver horas de proyecto hasta 60 píxeles por muestra.
    fn zoom(&mut self, factor: f32) {
        self.pps = (self.pps * factor).clamp(2.0, self.engine.sample_rate as f32 * 60.0)
    }

    fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        if tool == Tool::Pencil {
            self.show_auto = true;
        }
    }

    /// Actualiza los medidores con balística de consola: suben en unos 15 ms y caen a 20 dB por
    /// segundo, sin depender de cuántos cuadros por segundo dibuje la interfaz; los picos se retienen.
    fn update_meters(&mut self) {
        let ahora = std::time::Instant::now();
        let dt = self.ultimo_medidor.map_or(0.016, |t| (ahora - t).as_secs_f32()).clamp(0.0, 0.25);
        self.ultimo_medidor = Some(ahora);
        let n = self.s.tracks.len();
        self.levels.resize(n + 1, 0.0);
        self.peaks.resize(n + 1, 0.0);
        self.in_levels.resize(n, 0.0);
        let balistica = |antes: f32, nuevo: f32| {
            let (a, b) = (widgets::db(antes.max(1e-6)), widgets::db(nuevo.max(1e-6)));
            let db = if b > a { a + (b - a) * (dt / 0.015).min(1.0) } else { (a - 20.0 * dt).max(b) };
            if db <= -90.0 { 0.0 } else { 10f32.powf(db / 20.0) }
        };
        let mut moviendo = false;
        for i in 0..=n {
            let p = self.s.tracks.get(i).map_or(&self.engine.master, |t| &t.params);
            self.levels[i] = balistica(self.levels[i], p.meter.take());
            self.peaks[i] = self.peaks[i].max(self.levels[i]);
            if i < n {
                self.in_levels[i] = balistica(self.in_levels[i], p.in_meter.take());
            }
            moviendo |= self.levels[i] > 0.0;
        }
        // Mientras un medidor baja, se sigue dibujando para que la caída sea continua.
        if moviendo {
            self.ctx.request_repaint();
        }
    }

    /// Panel inferior con pestañas: mixer, piano roll y analizador.
    fn bottom_panel(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Pestañas de texto subrayadas, como en las consolas: la cadena de efectos se llama «Efectos».
            for (k, label) in [(0, "Mixer"), (6, "Efectos"), (1, "Piano roll"), (2, "Analizador"), (3, "Editor de audio"), (4, "Partitura"), (5, "Patrón"), (7, "MIDI Remote")] {
                if widgets::pestana(ui, self.bottom_tab == k, tr(label)).clicked() {
                    self.bottom_tab = k;
                    // El mixer se dibuja en un solo lugar: abajo, se sale de la vista MIX.
                    self.vista_mix &= k != 0;
                }
            }
            let pista = self.last_track.filter(|&i| i < self.s.tracks.len());
            if self.bottom_tab == 6
                && let Some(i) = pista
            {
                ui.add_space(8.0);
                ui.label(egui::RichText::new(&self.s.tracks[i].name).strong().color(self.s.tracks[i].color));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("×").on_hover_text(tr("Ocultar panel (X)")).clicked() {
                    self.show_mixer = false;
                }
                if self.bottom_tab == 6
                    && let Some(i) = pista
                    && ui.button(tr("Ventana de plugins")).on_hover_text(tr("Abre el instrumento y los efectos en una ventana aparte")).clicked()
                {
                    self.fx_window = Some(i);
                    self.enfocar_ventana = Some("fx");
                }
                if self.bottom_tab == 0 && ui.button(tr(if self.mixer_float { "Acoplar" } else { "Flotar" })).on_hover_text(tr(if self.mixer_float { "Acoplar mixer" } else { "Mixer flotante" })).clicked() {
                    if self.mixer_float {
                        self.acoplar("mixer-win");
                    } else {
                        self.mixer_float = true;
                    }
                }
                if self.bottom_tab == 0 && !self.mixer_float && ui.button(tr("Separar")).on_hover_text(tr("Abre el mixer fuera del programa (por ejemplo en otro monitor)")).clicked() {
                    self.mixer_float = true;
                    self.alternar_separada("mixer-win");
                }
            });
        });
        match self.bottom_tab {
            0 if self.mixer_float => _ = ui.label(egui::RichText::new(tr("El mixer está en una ventana flotante.")).color(TEXT_DIM())),
            0 if self.vista_mix => _ = ui.label(egui::RichText::new(tr("El mixer está en la vista MIX.")).color(TEXT_DIM())),
            0 => self.mixer(ui),
            1 => self.piano_roll(ui),
            2 => self.analyzer(ui),
            4 => self.vista_partitura(ui),
            5 => self.vista_patron(ui),
            6 => match self.last_track.filter(|&i| i < self.s.tracks.len()) {
                Some(i) => {
                    self.cadena(ui, i, true);
                    // Los visores (reducción de ganancia, nota detectada) se actualizan en vivo.
                    ui.ctx().request_repaint_after(Duration::from_millis(33));
                }
                None => _ = ui.label(egui::RichText::new(tr("Selecciona una pista para ver su instrumento y efectos.")).color(TEXT_DIM())),
            },
            7 => {
                // Teclado o controlador MIDI: sus perillas y botones asignados (MIDI Learn).
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_max_width(preferencias::ANCHO);
                    self.tarjeta_controlador(ui);
                });
            }
            _ => self.audio_editor(ui),
        }
    }
}

fn audio_config(p: &Project) -> AudioConfig {
    AudioConfig { output: p.output_device.clone(), input: p.input_device.clone(), rate: p.sample_rate, buffer: p.buffer, sistema: p.audio_sistema.clone() }
}

/// Configuración de audio legible para el registro y los informes.
fn describir_audio(c: &AudioConfig) -> String {
    let o = |s: &str| if s.is_empty() { "por defecto".to_string() } else { s.to_string() };
    format!("salida {} · entrada {} · {} Hz · buffer {}", o(&c.output), o(&c.input), c.rate, c.buffer)
}

fn theme(ctx: &egui::Context) {
    let claro = tema().claro;
    ctx.set_theme(if claro { egui::Theme::Light } else { egui::Theme::Dark });
    let mut v = if claro { egui::Visuals::light() } else { egui::Visuals::dark() };
    (v.panel_fill, v.window_fill, v.extreme_bg_color, v.faint_bg_color) = (PANEL(), PANEL(), BG(), ELEVATED());
    v.override_text_color = Some(TEXT());
    v.selection.bg_fill = ACCENT();
    v.widgets.inactive.weak_bg_fill = ELEVATED();
    v.widgets.inactive.bg_fill = BORDER();
    v.widgets.hovered.weak_bg_fill = BORDER();
    v.window_stroke.color = BORDER();
    ctx.set_visuals(v);
    // Esquinas chicas en todo (como las consolas de estudio): controles 3 px, menús 4 y ventanas 6.
    let r = widgets::rr(4.0) as u8;
    ctx.all_styles_mut(|s| {
        let w = &mut s.visuals.widgets;
        for st in [&mut w.noninteractive, &mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            st.corner_radius = (r - r / 4).into();
        }
        (s.visuals.window_corner_radius, s.visuals.menu_corner_radius) = ((r + 2).into(), r.into());
        // Todos los controles con la misma altura, relleno y borde fino: botones, menús
        // desplegables, campos y casillas quedan parejos en cualquier pantalla y sistema.
        s.spacing.button_padding = egui::vec2(8.0, 3.0);
        s.spacing.interact_size = egui::vec2(36.0, 24.0);
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.combo_width = 120.0;
        s.spacing.icon_width = 16.0;
        s.spacing.icon_spacing = 6.0;
        let borde = egui::Stroke::new(1.0, BORDER().lerp_to_gamma(TEXT(), 0.12));
        w.inactive.bg_stroke = borde;
        w.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT().gamma_multiply(0.7));
        w.active.bg_stroke = egui::Stroke::new(1.0, ACCENT());
        w.open.bg_stroke = egui::Stroke::new(1.0, ACCENT().gamma_multiply(0.7));
        w.hovered.expansion = 0.0;
        w.active.expansion = 0.0;
        s.visuals.popup_shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(110) };
        s.visuals.window_shadow = egui::Shadow { offset: [0, 10], blur: 28, spread: 0, color: Color32::from_black_alpha(120) };
        // Las etiquetas no se seleccionan como texto: el puntero sigue siendo la flecha.
        s.interaction.selectable_labels = false;
        // Una sola escala de texto para toda la interfaz: cuerpo y botones 12.5, chico 10.5, títulos 16.
        use egui::{FontId, TextStyle};
        for (style, size) in [(TextStyle::Body, 12.5), (TextStyle::Button, 12.5), (TextStyle::Small, 10.5), (TextStyle::Heading, 16.0), (TextStyle::Monospace, 12.0)] {
            let family = if style == TextStyle::Monospace { egui::FontFamily::Monospace } else { egui::FontFamily::Proportional };
            s.text_styles.insert(style, FontId::new(size, family));
        }
    });
}

impl App {
    /// Ofrece recuperar el autoguardado cuando es más nuevo que el proyecto guardado.
    fn ventana_recuperar(&mut self, ctx: &egui::Context) {
        let Some(cuando) = self.recuperar else { return };
        let hora = chrono::DateTime::<chrono::Local>::from(cuando).format("%d/%m/%Y %H:%M").to_string();
        let mut accion = None;
        egui::Window::new(egui::RichText::new(tr("Recuperar cambios sin guardar")).strong()).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            ui.label(format!("{} ({hora}).", tr("Este proyecto tiene cambios que no se guardaron, por ejemplo por un cierre inesperado")));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(egui::RichText::new(tr("Recuperar")).color(BG()).strong()).fill(ACCENT())).clicked() {
                    accion = Some(true);
                }
                if ui.button(tr("Descartar")).clicked() {
                    accion = Some(false);
                }
            });
        });
        match accion {
            Some(true) => {
                self.recuperar = None;
                let r = Project::cargar_autoguardado(&self.dir).and_then(|p| self.reload(self.dir.clone(), p));
                self.cambios = r.is_ok();
                self.report(tr("Cambios recuperados: guarda el proyecto para conservarlos"), r);
            }
            Some(false) => {
                self.recuperar = None;
                Project::borrar_autoguardado(&self.dir);
            }
            None => {}
        }
    }
}

impl App {
    /// Cambia el tema de color (índice en `TEMAS`) y lo recuerda.
    pub fn elegir_tema(&mut self, ctx: &egui::Context, k: usize) {
        self.config.tema = k.min(TEMAS.len() - 1);
        TEMA.store(self.config.tema, Relaxed);
        theme(ctx);
        self.config.save();
    }

    /// Cambia el acento (índice en `ACENTOS`, 0 = el del tema) y lo recuerda.
    pub fn elegir_acento(&mut self, ctx: &egui::Context, k: usize) {
        self.config.acento = k.min(ACENTOS.len() - 1);
        ACENTO.store(self.config.acento, Relaxed);
        theme(ctx);
        self.config.save();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        informes::latido(ctx.input(|i| i.viewport().focused.unwrap_or(true)));
        for aviso in engine::avisos() {
            informes::registrar("AUDIO", &aviso);
            self.status = aviso;
        }
        self.shortcuts(&ctx);
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !dropped.is_empty() {
            self.import(dropped);
        }
        if self.recording() {
            self.drain_recording();
        }
        self.update_meters();
        self.poll_instruments();
        self.poll_video();
        self.servir_ventanas_plugin(&ctx);
        // El resto de la app (rejilla del piano roll, cuantizar…) usa el tempo bajo el cursor.
        self.engine.bpm.set(engine::bpm_at(&self.s.tempo, self.pos() as f64));
        if !self.pending_inst.is_empty() || !self.loading.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        self.engine.scope_on.store(self.show_mixer && self.bottom_tab == 2, Relaxed);
        // Una sola barra arriba: menú, vistas, transporte, tiempo, herramientas y master.
        egui::Panel::top("barra").exact_size(barra::ALTO).frame(egui::Frame::new().fill(ELEVATED()).inner_margin(egui::Margin::symmetric(10, 4)).stroke(egui::Stroke::new(1.0, BORDER()))).show(ui, |ui| self.barra_superior(ui));
        egui::Panel::bottom("status").exact_size(24.0).frame(egui::Frame::new().fill(ELEVATED()).inner_margin(egui::Margin::symmetric(10, 0)).stroke(egui::Stroke::new(1.0, BORDER()))).show(ui, |ui| self.status_bar(ui));
        // Biblioteca a la izquierda e inspector a la derecha, a todo el alto; el panel de abajo va
        // entre los dos. Su ancho se recuerda.
        let soltado = !ctx.input(|i| i.pointer.any_down());
        if self.show_lib && !self.lib_float {
            let ancho = if self.config.lib_w > 0.0 { self.config.lib_w } else { 280.0 };
            let r = egui::Panel::left("library").default_size(ancho).min_size(200.0).max_size(520.0).resizable(true).show(ui, |ui| self.library(ui));
            let w = r.response.rect.width();
            if soltado && (w - self.config.lib_w).abs() > 2.0 {
                self.config.lib_w = w;
                self.config.save();
            }
        }
        if self.show_inspector {
            let ancho = if self.config.insp_w > 0.0 { self.config.insp_w } else { 250.0 };
            let r = egui::Panel::right("inspector").default_size(ancho).min_size(220.0).max_size(420.0).resizable(true).frame(egui::Frame::new().fill(PANEL()).inner_margin(egui::Margin { left: 10, right: 10, top: 6, bottom: 6 })).show(ui, |ui| self.inspector(ui));
            let w = r.response.rect.width();
            if soltado && (w - self.config.insp_w).abs() > 2.0 {
                self.config.insp_w = w;
                self.config.save();
            }
        }
        if self.show_mixer {
            // El panel nunca tapa el arreglo entero: como mucho el 65 % del alto disponible.
            let tope = (ui.available_height() * 0.65).max(200.0);
            let default = if self.config.bottom_h > 0.0 { self.config.bottom_h } else { 440.0 }.min(tope);
            let panel = egui::Panel::bottom("bottom").default_size(default).min_size(140.0).max_size(tope).resizable(true).show(ui, |ui| self.bottom_panel(ui));
            // Recordar la altura elegida (al soltar el ratón) para la próxima vez.
            let h = panel.response.rect.height();
            if (h - self.config.bottom_h).abs() > 2.0 && !ctx.input(|i| i.pointer.any_down()) {
                self.config.bottom_h = h;
                self.config.save();
            }
        }
        let consola = self.vista_mix && !self.mixer_float;
        // Lanzador de clips (escenario) al lado del arreglo, a la derecha.
        if self.ver_escenario && !consola {
            egui::Panel::right("lanzador").default_size(460.0).min_size(320.0).resizable(true).frame(egui::Frame::new().fill(PANEL()).inner_margin(10.0)).show(ui, |ui| self.vista_escenario(ui));
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG()).inner_margin(if consola { 12.0 } else { 0.0 })).show(ui, |ui| {
            if consola {
                self.mixer(ui)
            } else {
                self.timeline(ui)
            }
        });
        self.floating_windows(&ctx);
        self.fx_window(&ctx);
        self.ventana_licencias(&ctx);
        #[cfg(feature = "pro")]
        self.ventana_drummer(&ctx);
        self.ventana_kits(&ctx);
        self.dialogo_cerrar(&ctx);
        self.route_window(&ctx);
        self.dialogs(&ctx);
        self.uninstall_dialog(&ctx);
        self.video_window(&ctx);
        self.welcome_window(&ctx);
        self.ventana_informe(&ctx);
        self.ventana_paleta(&ctx);
        self.ventana_recuperar(&ctx);
        self.ventana_mastering(&ctx);
        self.ventana_generador(&ctx);
        self.ventana_pie(&ctx);
        self.ventana_partitura(&ctx);
        // Autoguardado cada minuto si hay cambios (no mientras se graba).
        let cada = Duration::from_secs(60 * u64::from(self.config.autoguardado_min.max(1)));
        if self.cambios && !self.config.autoguardado_off && !self.recording() && self.recuperar.is_none() && self.autoguardado.elapsed() > cada {
            self.autoguardado = std::time::Instant::now();
            if let Err(e) = self.to_project().autoguardar(&self.dir) {
                informes::registrar("ERROR", &format!("Autoguardado: {e:#}"));
            }
        }
        self.ventana_acordes(&ctx);
        self.ventana_instrumento(&ctx);
        self.apply_deletes();
        self.atender_controles();
        self.write_automation();
        if self.dirty {
            self.sync();
        }
        if self.playing() || self.engine.scope_on.load(Relaxed) { ctx.request_repaint() } else { ctx.request_repaint_after(Duration::from_millis(40)) }
        limitar_fps();
    }
}

/// Si la ventana usa vsync (X11), es la pantalla la que marca el ritmo de los cuadros.
static VSYNC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sin vsync el redibujado continuo (reproducción, analizadores) iría tan rápido como pueda la GPU:
/// se limita a unos 60 cuadros por segundo para no gastar procesador.
fn limitar_fps() {
    if VSYNC.load(Relaxed) {
        return;
    }
    static ULTIMO: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    const CUADRO: Duration = Duration::from_micros(16_667);
    let Ok(mut ultimo) = ULTIMO.lock() else { return };
    if let Some(t) = *ultimo {
        let paso = t.elapsed();
        if paso < CUADRO {
            std::thread::sleep(CUADRO - paso);
        }
    }
    *ultimo = Some(std::time::Instant::now());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(start: u64, len: u64) -> Clip {
        let buf = AudioBuf::new(Default::default(), vec![[0.5; 2]; 100_000]);
        Clip { start, len, ..Clip::audio(buf, start) }
    }

    /// Solape parcial: la que empieza después va encima y el solape lleva crossfade en ambas.
    #[test]
    fn crossfade_en_solape() {
        let mut v = vec![region(1000, 1000), region(0, 1500)];
        fundir_solapes(&mut v, 10);
        assert_eq!(v.iter().map(|c| c.start).collect::<Vec<_>>(), [0, 1000]);
        assert_eq!(v[0].fade_out, 500);
        assert_eq!(v[1].fade_in, 500);
    }

    /// Región dentro de otra: la de abajo se parte y solo queda debajo en los fundidos cortos.
    #[test]
    fn region_contenida_parte_la_de_abajo() {
        let mut v = vec![region(0, 10_000), region(4000, 2000)];
        fundir_solapes(&mut v, 10);
        let tramos: Vec<_> = v.iter().map(|c| (c.start, c.end())).collect();
        assert_eq!(tramos, [(0, 4010), (4000, 6000), (5990, 10_000)]);
        assert_eq!((v[0].fade_out, v[1].fade_in, v[1].fade_out, v[2].fade_in), (10, 10, 10, 10));
    }

    #[test]
    fn extension_del_formato() {
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(exportar::con_extension(p("C:/x/tema"), "mp3"), p("C:/x/tema.mp3"));
        assert_eq!(exportar::con_extension(p("C:/x/tema.wav"), "flac"), p("C:/x/tema.flac"));
        assert_eq!(exportar::con_extension(p("C:/x/v1.2"), "ogg"), p("C:/x/v1.2.ogg"));
        assert_eq!(exportar::con_extension(p("C:/x/tema.MP3"), "mp3"), p("C:/x/tema.MP3"));
    }

    /// Cada formato de exportación debe poder volver a decodificarse con la duración correcta.
    #[test]
    fn export_roundtrip() {
        let dir = std::env::temp_dir().join("quantum-daw-test");
        std::fs::create_dir_all(&dir).unwrap();
        let samples: Vec<f32> = (0..48_000).flat_map(|i| [(i as f32 * 0.05).sin() * 0.5; 2]).collect();
        for f in project::Format::ALL {
            let path = dir.join(format!("{f:?}.{}", f.ext()));
            project::export(&path, f, 48_000, &samples).unwrap();
            let frames = engine::decode(&path, 48_000).unwrap_or_else(|e| panic!("{f:?}: {e}"));
            assert!((frames.len() as i64 - 48_000).abs() < 3000, "{f:?}: {} frames", frames.len());
        }
    }

    /// Automatización: interpolación lineal y valores constantes fuera de los puntos.
    #[test]
    fn automation_interpolates() {
        let pts = [(100, 0.0), (200, 1.0)];
        assert_eq!(engine::automation_at(&pts, 0), Some(0.0));
        assert_eq!(engine::automation_at(&pts, 150), Some(0.5));
        assert_eq!(engine::automation_at(&pts, 900), Some(1.0));
        assert_eq!(engine::automation_at(&[], 5), None);
        assert!((engine::fader_gain(engine::fader_pos(0.5)) - 0.5).abs() < 1e-4);
    }

    /// Time-stretch y transposición conservan la duración esperada.
    #[test]
    fn stretch_and_transpose_lengths() {
        let tone: Vec<[f32; 2]> = (0..48_000).map(|i| [(i as f32 * 0.06).sin(); 2]).collect();
        assert_eq!(engine::stretch(&tone, 1.5).len(), 72_000);
        assert_eq!(engine::pitch_shift(&tone, 3.0).len(), 48_000);
        assert!(engine::peak(&engine::stretch(&tone, 0.75)) > 0.5);
    }

    /// El sintetizador suena con una nota y QUANTUM Tune detecta un La3 (220 Hz) desafinado.
    #[test]
    fn synth_and_tune() {
        let synth = engine::Synth::default();
        let mut buf = [[0f32; 2]; 1024];
        synth.render(&mut buf, &[(0, [0x90, 60, 100])], 48_000.0, true, 0, false);
        assert!(engine::peak(&buf) > 0.01);
        let tune = engine::Fx::new(engine::FxKind::Tune, 48_000);
        let mut tone: Vec<[f32; 2]> = (0..9600).map(|i| [(i as f32 * std::f32::consts::TAU * 226.0 / 48_000.0).sin() * 0.5; 2]).collect();
        tone.chunks_mut(1024).for_each(|c| tune.process(c, 48_000.0, 120.0, true));
        assert!((tune.readout[0].get() - 57.46).abs() < 0.3, "detectado {}", tune.readout[0].get());
        assert_eq!(tune.readout[1].get(), 57.0);
    }

    /// Elegir un tramo de otra toma corta solo ese tramo, con fundidos en los cortes; el resto de la
    /// pista (aunque se haya editado) y lo que otras tomas grabaron en otros lugares queda igual.
    #[test]
    fn tomas_por_tramos() {
        let buf = engine::AudioBuf::new("a".into(), vec![[0.1; 2]; 1000]);
        let otro = engine::AudioBuf::new("b".into(), vec![[0.1; 2]; 1000]);
        let mut t = super::Track::new("a".into(), super::TrackKind::AudioStereo, eframe::egui::Color32::WHITE);
        let tercera = engine::AudioBuf::new("c".into(), vec![[0.1; 2]; 1000]);
        t.takes = vec![vec![engine::Clip::audio(buf.clone(), 0)], vec![engine::Clip::audio(otro.clone(), 0)], vec![engine::Clip::audio(tercera.clone(), 2500)]];
        t.clips = vec![engine::Clip::audio(buf, 0), engine::Clip::audio(tercera, 2500)];
        super::colocar_toma(&mut t, 100, 200, 1, 10);
        let tramos: Vec<_> = t.clips.iter().map(|c| (c.start, c.end(), c.fade_in, c.fade_out)).collect();
        assert_eq!(tramos, vec![(0, 100, 0, 10), (100, 200, 10, 10), (200, 1000, 10, 0), (2500, 3500, 0, 0)]);
        assert_eq!(super::tomas_en_uso(&t), vec![0, 1, 2]);
        // Usar la toma 2 entera reemplaza solo donde grabó (0..1000).
        super::colocar_toma(&mut t, 0, u64::MAX, 1, 10);
        assert_eq!(t.clips.iter().map(|c| (c.start, c.end())).collect::<Vec<_>>(), vec![(0, 1000), (2500, 3500)]);
        assert_eq!(super::tomas_en_uso(&t), vec![1, 2]);
        // Un proyecto de antes con la tercera toma muda: al abrirlo suena donde la pista está vacía.
        t.clips.pop();
        super::completar_tomas(&mut t, 10, 50, (0, u64::MAX));
        assert_eq!(t.clips.iter().map(|c| (c.start, c.end())).collect::<Vec<_>>(), vec![(0, 1000), (2500, 3500)]);
    }

    /// Grabar encima y borrar esa toma devuelve lo de antes en ese tramo.
    #[test]
    fn borrar_toma_devuelve_lo_anterior() {
        let antes = engine::AudioBuf::new("a".into(), vec![[0.1; 2]; 1000]);
        let encima = engine::AudioBuf::new("b".into(), vec![[0.1; 2]; 200]);
        let mut t = super::Track::new("a".into(), super::TrackKind::AudioStereo, eframe::egui::Color32::WHITE);
        t.clips = vec![engine::Clip::audio(antes.clone(), 0)];
        t.takes = vec![t.clips.clone(), vec![engine::Clip::audio(encima, 200)]];
        super::colocar_toma(&mut t, 200, 400, 1, 10);
        assert_eq!(t.clips.len(), 3);
        let nueva = t.takes[1][0].clone();
        t.clips.retain(|c| !super::sale_de(c, &nueva));
        t.takes.remove(1);
        super::completar_tomas(&mut t, 10, 50, (200, 400));
        assert_eq!(t.clips.iter().map(|c| (c.start, c.end())).collect::<Vec<_>>(), vec![(0, 200), (200, 400), (400, 1000)]);
        assert!(t.clips.iter().all(|c| super::sale_de(c, &engine::Clip::audio(antes.clone(), 0))));
    }
}
