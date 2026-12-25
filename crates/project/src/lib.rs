//! Formato de proyecto `.qtm` (JSON; antes `project.qproj`), proyecto demo y exportación de audio.
mod export;

pub mod partitura;
pub use export::{Format, export, write_wav};

use serde::{Deserialize, Serialize};
use std::{f32::consts::TAU, fs, path::Path};

/// Archivo de proyecto de versiones anteriores (se sigue abriendo; al guardar pasa a `.qtm`).
pub const FILE: &str = "project.qproj";
/// Extensión del proyecto QUANTUM: `<carpeta>/<nombre de la carpeta>.qtm`.
pub const EXT: &str = "qtm";

/// Archivo `.qtm` que corresponde a la carpeta (lleva su nombre).
fn qtm_de(dir: &Path) -> std::path::PathBuf {
    dir.join(format!("{}.{EXT}", dir.file_name().unwrap_or_default().to_string_lossy()))
}

/// Archivo del proyecto de la carpeta: su `.qtm` (o cualquier `.qtm` si la carpeta se renombró) o el
/// `project.qproj` de versiones anteriores. Si no hay ninguno, el `.qtm` que se creará al guardar.
pub fn archivo(dir: &Path) -> std::path::PathBuf {
    let propio = qtm_de(dir);
    if propio.exists() {
        return propio;
    }
    let otro = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e == EXT)).min();
    otro.or_else(|| Some(dir.join(FILE)).filter(|p| p.exists())).unwrap_or(propio)
}

/// ¿La carpeta tiene un proyecto?
pub fn existe(dir: &Path) -> bool {
    archivo(dir).exists()
}

/// Carpeta del proyecto a partir de lo que se abrió: la carpeta misma o su archivo `.qtm`/`.qproj`.
pub fn carpeta_de(p: &Path) -> std::path::PathBuf {
    match p.extension().map(|e| e.to_string_lossy().to_lowercase()) {
        Some(e) if p.is_file() && (e == EXT || e == "qproj") => p.parent().unwrap_or(p).to_path_buf(),
        _ => p.to_path_buf(),
    }
}
pub const AUDIO_DIR: &str = "Audio Files";
pub const RENDER_DIR: &str = "Rendered";
pub const BACKUP_DIR: &str = "Backups";
/// Autoguardado periódico del trabajo sin guardar (dentro de Backups/).
pub const AUTOSAVE: &str = "autoguardado.qproj";
/// Proxys: pistas pre-renderizadas (instrumento + efectos) para aliviar el procesador.
pub const PROXY_DIR: &str = "Proxies";
pub const VIDEO_DIR: &str = "Video";
/// Copias de seguridad que se conservan en Backups/.
const BACKUPS: usize = 20;
pub const VERSION: u32 = 2;
pub const PALETTE: [[u8; 3]; 8] = [[0xF2, 0x6D, 0x6D], [0xF2, 0xB8, 0x5C], [0x6D, 0xD3, 0x9C], [0x6D, 0xB4, 0xF2], [0xB0, 0x8C, 0xF2], [0xF2, 0x8C, 0xD0], [0x5C, 0xD6, 0xD6], [0xC8, 0xD4, 0x5C]];

type Gen<'a> = dyn Fn(usize, f32) -> f32 + 'a;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Project {
    pub version: u32,
    /// Dispositivos de audio por nombre ("" = por defecto, entrada "-" = ninguna).
    pub output_device: String,
    pub input_device: String,
    /// 0 = frecuencia del dispositivo.
    pub sample_rate: u32,
    /// 0 = tamaño de buffer del sistema.
    pub buffer: u32,
    /// Sistema de audio en Linux: "" = automático (PipeWire nativo si está), "alsa" = por ALSA.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub audio_sistema: String,
    pub rec_bits: u16,
    pub bpm: f32,
    pub signature: (u32, u32),
    pub metronome: bool,
    pub looping: bool,
    pub loop_secs: (f64, f64),
    pub groups: Vec<GroupState>,
    pub tracks: Vec<TrackState>,
    /// Fundido entre segmentos del comp de tomas (ms).
    pub comp_xfade_ms: f32,
    /// Mapa de tempo: (inicio en segundos, BPM). Vacío = tempo único `bpm`.
    pub tempo_map: Vec<(f64, f32)>,
    /// Datos de la canción y derechos de autor.
    pub meta: SongMeta,
    /// Marcas de la línea de tiempo: (segundos, nombre).
    pub markers: Vec<(f64, String)>,
    /// Color de cada marca (segundos de la marca, color 0xRRGGBB); las que no figuran, el de siempre.
    pub marker_colors: Vec<(f64, u32)>,
    /// Pista de acordes y pista de arreglo (Intro, Estrofa, Coro…): (inicio, fin en segundos, nombre).
    pub chords: Vec<(f64, f64, String)>,
    pub sections: Vec<(f64, f64, String)>,
    /// Efectos del master (cadena de mastering).
    pub master_fx: Vec<FxState>,
    /// Documento de QUANTUM Partitura (si se creó uno).
    pub partitura: Option<partitura::Partitura>,
    /// Carpetas de pistas (cada pista dice en cuál está con `TrackState::carpeta`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub carpetas: Vec<FolderState>,
    /// Faders VCA (cada pista dice cuál la controla con `TrackState::vca`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vcas: Vec<VcaState>,
    /// Controles MIDI asignados a las pistas (MIDI Learn): (número de control, destino).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub controles_midi: Vec<(u8, String)>,
    /// Modo de edición del arreglo: 0 rejilla (el de siempre), 1 libre, 2 shuffle, 3 spot.
    #[serde(skip_serializing_if = "es_cero_u8")]
    pub modo_edicion: u8,
    /// Escala de la canción: (tónica 0..12, tipo); `None` = sin escala.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escala: Option<(u8, u8)>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct SongMeta {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub composer: String,
    pub producer: String,
    pub year: String,
    pub genre: String,
    pub copyright: String,
    pub publisher: String,
    pub isrc: String,
    pub notes: String,
    /// Quién creó la canción, cuándo (fecha y hora) y cuándo se guardó por última vez.
    pub created_by: String,
    pub created_at: String,
    pub saved_at: String,
}

/// Ficha de un proyecto: carpeta que agrupa varias canciones (`proyecto.json`).
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Collection {
    pub name: String,
    pub author: String,
    pub created_at: String,
    pub description: String,
}

impl Collection {
    pub const FILE: &'static str = "proyecto.json";
    pub fn load(dir: &Path) -> Option<Self> {
        serde_json::from_str(&std::fs::read_to_string(dir.join(Self::FILE)).ok()?).ok()
    }
    pub fn save(&self, dir: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(dir)?;
        Ok(std::fs::write(dir.join(Self::FILE), serde_json::to_string_pretty(self)?)?)
    }
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: VERSION,
            output_device: String::new(),
            input_device: String::new(),
            sample_rate: 0,
            buffer: 0,
            audio_sistema: String::new(),
            rec_bits: 24,
            bpm: 120.0,
            signature: (4, 4),
            metronome: false,
            looping: false,
            loop_secs: (0.0, 0.0),
            groups: vec![],
            tracks: vec![],
            comp_xfade_ms: 10.0,
            tempo_map: vec![],
            meta: SongMeta::default(),
            markers: vec![],
            marker_colors: vec![],
            chords: vec![],
            sections: vec![],
            master_fx: vec![],
            partitura: None,
            controles_midi: vec![],
            carpetas: vec![],
            vcas: vec![],
            modo_edicion: 0,
            escala: None,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Default, Debug)]
pub enum TrackKind {
    AudioMono,
    #[default]
    AudioStereo,
    Midi,
    /// Pista de clic (metrónomo como audio).
    Click,
    /// Video de referencia (cine, publicidad): fotogramas en el timeline y visor sincronizado.
    Video,
}

fn es_cero(x: &f32) -> bool {
    *x == 0.0
}

fn es_cero_u8(x: &u8) -> bool {
    *x == 0
}

fn es_cero_i(x: &i32) -> bool {
    *x == 0
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct TrackState {
    pub name: String,
    pub color: [u8; 3],
    pub kind: TrackKind,
    pub group: Option<usize>,
    /// Carpeta que la contiene (índice en `Project::carpetas`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carpeta: Option<usize>,
    /// VCA que la controla (índice en `Project::vcas`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vca: Option<usize>,
    /// Fijada arriba del arreglo (no se desplaza).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fijada: bool,
    /// Imagen de referencia de la pista («bateria», «guitarra», «voz»…).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icono: String,
    /// Desactivada: no suena y se ve apagada.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub desactivada: bool,
    pub gain: f32,
    pub pan: f32,
    pub mute: bool,
    pub solo: bool,
    pub clips: Vec<ClipState>,
    pub fx: Vec<FxState>,
    /// Primer canal de la interfaz usado como entrada (`u16::MAX`: ninguna).
    pub input: u16,
    /// Teclado MIDI que toca la pista de instrumento (nombre del puerto); vacío: todos.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub teclado: String,
    pub in_gain_db: f32,
    pub monitor: bool,
    /// Automatización en (segundos, valor): volumen como posición de fader 0..1, panorama -1..1.
    pub vol_auto: Vec<(f64, f32)>,
    pub pan_auto: Vec<(f64, f32)>,
    /// Tramos doblados de la automatización: (segundos del punto donde empiezan, forma, doblez).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vol_curvas: Vec<(f64, u8, f32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pan_curvas: Vec<(f64, u8, f32)>,
    /// Línea de ganancia de la pista (segundos, posición 0..1 de la línea: -24 a +12 dB), antes de los efectos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gain_auto: Vec<(f64, f32)>,
    /// Parámetros del QUANTUM Synth (pistas MIDI).
    pub synth: Vec<f32>,
    /// Instrumento de la pista MIDI: id del catálogo (instrumento real), "synth:<preset>" o "lv2:<uri>".
    pub instrument: String,
    /// Parámetros del instrumento LV2 (en el orden de sus controles).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plugin_params: Vec<f32>,
    /// Estado del instrumento VST3 (en base64), p. ej. la librería abierta en Decent Sampler.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub plugin_estado: String,
    /// Icono de la pista ("" = automático).
    pub icon: String,
    /// Pista de video: archivo (relativo al proyecto) y posición de inicio en segundos.
    pub video: String,
    pub video_start: f64,
    /// Altura del carril en píxeles (0 = por defecto).
    pub height: f32,
    /// Ruteo: envíos (índice de pista destino, ganancia) y si la salida NO va al master.
    pub sends: Vec<(usize, f32)>,
    /// Efectos MIDI de la pista de instrumento, en orden.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub midi_fx: Vec<MidiFxState>,
    /// Bus de una carpeta (índice en `Project::carpetas`): no se ve en el arreglo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bus_carpeta: Option<usize>,
    /// Automatización de parámetros de efectos: efecto (índice en `fx`), parámetro y puntos
    /// (segundos, 0..1 sobre el rango del parámetro).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fx_auto: Vec<FxAutoState>,
    /// Cómo es cada envío (mismo orden que `sends`): 1 antes del fader, 2 apagado.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sends_modo: Vec<u8>,
    pub no_master: bool,
    /// Salida a un bus (índice de la pista bus) en vez del master.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub salida: Option<usize>,
    /// Pista bus (recibe envíos de otras pistas; sin regiones ni entrada).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bus: bool,
    /// Inspector: fase invertida, retardo (ms, negativo adelanta), transponer (semitonos) y
    /// velocidad (−100..+100 %) del instrumento, y la automatización apagada.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fase_invertida: bool,
    #[serde(default, skip_serializing_if = "es_cero")]
    pub retardo_ms: f32,
    #[serde(default, skip_serializing_if = "es_cero_i")]
    pub transponer: i32,
    #[serde(default, skip_serializing_if = "es_cero")]
    pub velocidad: f32,
    /// Propiedades MIDI en tiempo real: cuantizar a 1/n de redonda (0 = no), su fuerza (%, 0 = 100)
    /// y la duración de las notas (%, 0 = 100).
    #[serde(default, skip_serializing_if = "es_cero_u32")]
    pub midi_cuantizar: u32,
    #[serde(default, skip_serializing_if = "es_cero")]
    pub midi_fuerza: f32,
    #[serde(default, skip_serializing_if = "es_cero")]
    pub midi_duracion: f32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_apagada: bool,
    /// Curva de tono de la pista (segundos, semitonos): cambia el tono de sus regiones de audio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tono_auto: Vec<(f64, f32)>,
    /// Tomas (una lista de regiones por toma) y comp: (inicio, fin, toma) en segundos.
    pub takes: Vec<Vec<ClipState>>,
    /// Escenario de clips (Clip Stage): una región o nada por escena.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub escenario: Vec<Option<ClipState>>,
    pub comp: Vec<(f64, f64, usize)>,
    pub show_takes: bool,
    /// Alto de los carriles de tomas (0 = el de siempre).
    #[serde(default, skip_serializing_if = "is_cero")]
    pub take_height: f32,
    /// Playlists de la pista: la activa (su nombre; vacío = «Principal») y las demás, cada una con
    /// sus regiones.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub playlist: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub playlists: Vec<PlaylistState>,
    /// Polaridad invertida.
    pub invert: bool,
    /// MIDI: canal que escucha del teclado (0 = todos), pista que toca lo de esta (MIDI a otra
    /// pista), salida MIDI externa (nombre del puerto) y su canal.
    #[serde(default, skip_serializing_if = "is_cero_u8")]
    pub midi_canal_entrada: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_a: Option<usize>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub midi_salida: String,
    #[serde(default, skip_serializing_if = "is_cero_u8")]
    pub midi_canal_salida: u8,
    /// Corrimiento de la salida MIDI (ms; negativo adelanta).
    #[serde(default, skip_serializing_if = "es_cero")]
    pub midi_retardo_ms: f32,
    /// Modo de automatización: 0 Lectura, 1 Apagado, 2 Toque, 3 Retención, 4 Escritura, 5 Trim.
    pub auto_mode: u8,
    /// Proxy (render previo al fader en Proxies/) y la firma del contenido con que se generó.
    pub proxy_file: String,
    pub proxy_firma: u64,
    /// Canal de una batería: pista MIDI (índice) que lo alimenta y las notas (piezas) que recibe.
    pub bateria_de: Option<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bateria_notas: Vec<u8>,
    /// Instrumento congelado: no se calcula (sus canales suenan desde el audio ya generado).
    pub congelada: bool,
    /// Formato v1 (un archivo por pista); se migra a `clips` al cargar.
    #[serde(skip_serializing)]
    file: Option<String>,
    #[serde(skip_serializing)]
    start_secs: f64,
}

/// Tiempos en segundos; `file` es relativo a la carpeta del proyecto (vacío en regiones MIDI).
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct ClipState {
    pub file: String,
    pub start: f64,
    pub offset: f64,
    pub len: f64,
    pub fade_in: f64,
    pub fade_out: f64,
    pub gain_db: f32,
    /// Notas MIDI: (inicio, duración, nota, velocidad), relativas al origen de la región.
    pub notes: Vec<(f64, f64, u8, u8)>,
    /// Ganancia y ataque de cada nota (mismo orden que `notes`); vacío = valores por defecto.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes_extra: Vec<(u8, u8)>,
    /// Silenciada, probabilidad (%) y azar de fuerza de cada nota (mismo orden que `notes`); vacío
    /// = no silenciada, 100 % y sin azar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes_azar: Vec<(bool, u8, u8)>,
    /// Condición por vuelta del bucle de cada nota (mismo orden que `notes`); vacío = siempre.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes_cond: Vec<u8>,
    /// Controles de la región MIDI: (segundos desde el origen, tipo 0xB0/0xE0/0xD0, número, valor).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controles: Vec<(f64, u8, u8, u16)>,
    /// Línea de ganancia de la región: (segundos desde el inicio del material, dB).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ganancia: Vec<(f64, f32)>,
    /// Tramos doblados de esa línea: (segundos del punto donde empiezan, forma, doblez).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ganancia_curvas: Vec<(f64, u8, f32)>,
    /// Forma y doblez de los fundidos de entrada y salida; sin el dato, la forma natural.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curva_in: Option<(u8, f32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curva_out: Option<(u8, f32)>,
}

/// Un efecto MIDI guardado: tipo («arpegiador», «acordes», «velocidad»), parámetros y si está
/// apagado.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct MidiFxState {
    pub kind: String,
    pub params: Vec<f32>,
    pub bypass: bool,
}

/// Automatización de un parámetro de un efecto de la pista.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct FxAutoState {
    pub fx: usize,
    pub param: usize,
    pub points: Vec<(f64, f32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curvas: Vec<(f64, u8, f32)>,
}

/// Una playlist guardada: nombre y regiones.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct PlaylistState {
    pub name: String,
    pub clips: Vec<ClipState>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct FxState {
    pub kind: String,
    pub params: Vec<f32>,
    pub bypass: bool,
    /// Sidechain (Curves): posición de la pista clave.
    #[serde(default)]
    pub sidechain: Option<usize>,
    /// Estado de un plugin VST3 (en base64): lo que el plugin guarda de sí mismo.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub estado: String,
}

/// Fader VCA: multiplica el volumen de sus pistas sin mover sus faders.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct VcaState {
    pub name: String,
    pub color: [u8; 3],
    pub gain: f32,
    pub mute: bool,
}

impl Default for VcaState {
    fn default() -> Self {
        Self { name: String::new(), color: [0x6D, 0xB4, 0xF2], gain: 1.0, mute: false }
    }
}

/// Carpeta de pistas: agrupa pistas seguidas bajo una fila que se pliega.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct FolderState {
    pub name: String,
    pub color: [u8; 3],
    pub plegada: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct GroupState {
    pub name: String,
    pub color: [u8; 3],
    /// Edición vinculada: seleccionar/mover regiones afecta a todas las pistas del grupo.
    pub edit: bool,
}

impl TrackState {
    pub fn new(name: String, kind: TrackKind, color: [u8; 3]) -> Self {
        Self { name, kind, color, gain: 1.0, ..Default::default() }
    }
}

impl Project {
    pub fn load(dir: &Path) -> anyhow::Result<Self> {
        let mut p: Self = serde_json::from_str(&fs::read_to_string(archivo(dir))?)?;
        anyhow::ensure!(p.version <= VERSION, "proyecto de una versión más nueva ({})", p.version);
        for (i, t) in p.tracks.iter_mut().enumerate() {
            if let Some(file) = t.file.take() {
                t.clips.push(ClipState { file, start: t.start_secs, len: f64::MAX, ..Default::default() });
                t.color = PALETTE[i % PALETTE.len()];
            }
        }
        p.version = VERSION;
        Ok(p)
    }

    /// Guarda el proyecto en su carpeta (con todas sus subcarpetas). Antes copia la versión anterior a
    /// Backups/ con fecha y hora (se conservan las 20 últimas) y escribe primero en un archivo temporal,
    /// así un corte a mitad de guardado no deja el proyecto dañado.
    pub fn save(&self, dir: &Path) -> anyhow::Result<()> {
        for d in [AUDIO_DIR, RENDER_DIR, BACKUP_DIR, PROXY_DIR, VIDEO_DIR] {
            fs::create_dir_all(dir.join(d))?;
        }
        let anterior = archivo(dir);
        let actual = qtm_de(dir);
        if anterior.exists() {
            let copia = dir.join(BACKUP_DIR).join(format!("project-{}.{EXT}", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")));
            fs::copy(&anterior, copia)?;
            let mut copias: Vec<_> = fs::read_dir(dir.join(BACKUP_DIR))?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "qproj" || e == EXT) && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("project-"))).collect();
            copias.sort();
            for vieja in copias.iter().take(copias.len().saturating_sub(BACKUPS)) {
                let _ = fs::remove_file(vieja);
            }
        }
        let temporal = dir.join(format!("{}.tmp", actual.file_name().unwrap_or_default().to_string_lossy()));
        fs::write(&temporal, serde_json::to_string_pretty(self)?)?;
        fs::rename(temporal, &actual)?;
        // El archivo viejo (project.qproj, o el .qtm con el nombre anterior de la carpeta) ya quedó
        // copiado en Backups: se quita para que haya un solo proyecto en la carpeta.
        if anterior != actual && anterior.exists() {
            let _ = fs::remove_file(&anterior);
        }
        // Guardado a mano: el autoguardado ya no hace falta.
        let _ = fs::remove_file(dir.join(BACKUP_DIR).join(AUTOSAVE));
        Ok(())
    }

    /// Autoguardado del trabajo sin guardar en Backups/autoguardado.qproj (no toca project.qproj).
    pub fn autoguardar(&self, dir: &Path) -> anyhow::Result<()> {
        let carpeta = dir.join(BACKUP_DIR);
        fs::create_dir_all(&carpeta)?;
        let temporal = carpeta.join(format!("{AUTOSAVE}.tmp"));
        fs::write(&temporal, serde_json::to_string(self)?)?;
        Ok(fs::rename(temporal, carpeta.join(AUTOSAVE))?)
    }

    /// Autoguardado más nuevo que el proyecto guardado (cambios que quedaron sin guardar tras un cierre).
    pub fn autoguardado_pendiente(dir: &Path) -> Option<std::time::SystemTime> {
        let auto = fs::metadata(dir.join(BACKUP_DIR).join(AUTOSAVE)).and_then(|m| m.modified()).ok()?;
        let guardado = fs::metadata(archivo(dir)).and_then(|m| m.modified()).ok();
        guardado.is_none_or(|g| auto > g).then_some(auto)
    }

    pub fn cargar_autoguardado(dir: &Path) -> anyhow::Result<Self> {
        let mut p: Self = serde_json::from_str(&fs::read_to_string(dir.join(BACKUP_DIR).join(AUTOSAVE))?)?;
        p.version = VERSION;
        Ok(p)
    }

    pub fn borrar_autoguardado(dir: &Path) {
        let _ = fs::remove_file(dir.join(BACKUP_DIR).join(AUTOSAVE));
    }

    /// Carga el proyecto o, si no existe, genera uno de demostración.
    pub fn open_or_demo(dir: &Path) -> anyhow::Result<Self> {
        if existe(dir) {
            return Self::load(dir);
        }
        let rate = 44_100;
        let len = 16 * rate; // 8 compases a 120 BPM
        let noise = |i: usize| (i as u32).wrapping_mul(2_654_435_761) as f32 / u32::MAX as f32 * 2.0 - 1.0;
        let sines = |fs: &[f32], t: f32| fs.iter().map(|f| (TAU * f * t).sin()).sum::<f32>() / fs.len() as f32;
        let bar = |t: f32| (t / 2.0) as usize % 4;
        let gens: [(&str, &Gen<'_>); 4] = [
            ("Kick", &|_, t| {
                let p = t % 0.5;
                (TAU * (45.0 * p + 3.5 * (1.0 - (-30.0 * p).exp()))).sin() * (-8.0 * p).exp() * 0.9
            }),
            ("Hats", &|i, t| noise(i) * (-60.0 * ((t + 0.25) % 0.5)).exp() * 0.25),
            ("Bass", &|_, t| {
                let f = [55.0, 43.65, 65.41, 49.0][bar(t)];
                sines(&[f, f * 2.0, f * 3.0], t) * (-10.0 * (t % 0.25)).exp() * 0.6
            }),
            ("Pad", &|_, t| {
                let chords = [[220.0, 261.63, 329.63], [174.61, 220.0, 261.63], [261.63, 329.63, 392.0], [196.0, 246.94, 293.66]];
                sines(&chords[bar(t)], t) * (t % 2.0 * 2.0).min(1.0) * 0.3
            }),
        ];
        fs::create_dir_all(dir.join(AUDIO_DIR))?;
        let mut p = Self::default();
        for (i, (name, g)) in gens.into_iter().enumerate() {
            let file = format!("{AUDIO_DIR}/{name}.wav");
            let samples: Vec<f32> = (0..len).map(|i| g(i as usize, i as f32 / rate as f32)).collect();
            write_wav(&dir.join(&file), rate, 1, 32, &samples)?;
            let mut t = TrackState::new(name.into(), TrackKind::AudioMono, PALETTE[i]);
            t.gain = 0.5;
            t.clips.push(ClipState { file, len: 16.0, ..Default::default() });
            p.tracks.push(t);
        }
        p.groups.push(GroupState { name: "Ritmo".into(), color: PALETTE[6], edit: true });
        (p.tracks[0].group, p.tracks[1].group) = (Some(0), Some(0));
        p.save(dir)?;
        Ok(p)
    }
}

fn is_cero(v: &f32) -> bool {
    *v == 0.0
}

fn es_cero_u32(v: &u32) -> bool {
    *v == 0
}

fn is_cero_u8(v: &u8) -> bool {
    *v == 0
}
