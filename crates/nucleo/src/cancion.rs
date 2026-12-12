//! Canción en disco ↔ pistas: colores, efectos y plugins guardados, instrumentos y cómo se arma cada
//! pista al abrir una canción. Sin interfaz.
use crate::pista::{ALTO_PISTA, COLORES, Pista, TipoPista};
use crate::librerias;
use engine::{AudioBuf, Clip, Fx, FxKind, Note, Params, Source};
use project::{FxState, TrackKind, TrackState};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed},
};

pub fn a_rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

pub fn de_rgb(c: [u8; 3]) -> u32 {
    (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}

/// Nombre de archivo seguro a partir del nombre de una pista o audio.
pub fn nombre_archivo(base: &str) -> String {
    let limpio: String = base
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let limpio = limpio.trim().trim_matches('.');
    if limpio.is_empty() {
        "audio".into()
    } else {
        limpio.chars().take(60).collect()
    }
}

/// Estado interno de un plugin VST3 o VST2 (lo que el plugin guarda de sí mismo), en base64; vacío
/// si no es uno de esos.
pub fn estado_plugin(f: &Fx) -> String {
    use base64::Engine as _;
    f.vst3
        .as_ref()
        .and_then(|v| v.estado())
        .or_else(|| f.vst2.as_ref().and_then(|v| v.estado()))
        .map(|b| base64::engine::general_purpose::STANDARD.encode(b))
        .unwrap_or_default()
}

/// Devuelve a un plugin el estado guardado (y, en VST2, sus perillas toman los valores que quedaron).
pub fn restaurar_plugin(f: &Fx, estado: &str) {
    use base64::Engine as _;
    if estado.is_empty() {
        return;
    }
    let Ok(datos) = base64::engine::general_purpose::STANDARD.decode(estado) else { return };
    if let Some(v) = &f.vst3 {
        v.cargar_estado(&datos);
    }
    if let Some(v) = &f.vst2
        && v.cargar_estado(&datos)
    {
        for (p, x) in f.params.iter().zip(v.valores()) {
            p.set(x);
        }
    }
}

/// ¿Es la clave de un plugin de terceros?
pub fn es_plugin(clave: &str) -> bool {
    clave.starts_with("lv2:") || clave.starts_with("vst3:") || clave.starts_with("vst2:")
}

pub fn estado_fx(f: &Fx) -> FxState {
    FxState {
        kind: f.clave(),
        params: f.params.iter().map(|p| p.get()).collect(),
        bypass: f.bypass.load(Relaxed),
        sidechain: None,
        estado: estado_plugin(f),
    }
}

/// Efecto guardado → efecto del motor (None si es un plugin que no está instalado o un efecto que
/// esta interfaz no conoce).
pub fn fx_de(s: &FxState, sr: u32) -> Option<Arc<Fx>> {
    if es_plugin(&s.kind) {
        progreso::avanzar(&format!("Abriendo «{}»…", nombre_plugin(&s.kind)), progreso::PLUGIN);
        return CopiaFx { kind: FxKind::Externo, clave: s.kind.clone(), params: s.params.clone(), activo: !s.bypass, estado: s.estado.clone() }.crear(sr);
    }
    let kind = FxKind::from_name(&s.kind).filter(|k| *k != FxKind::Externo)?;
    CopiaFx { kind, clave: String::new(), params: s.params.clone(), activo: !s.bypass, estado: String::new() }.crear(sr)
}

/// Nombre legible de un plugin guardado («vst3:/ruta/Plugin.vst3#…» → «Plugin»).
pub fn nombre_plugin(clave: &str) -> String {
    let resto = clave.split_once(':').map_or(clave, |(_, r)| r);
    let archivo = resto.split('#').next().unwrap_or(resto);
    let n = archivo.trim_end_matches('/').rsplit(['/', '\\']).next().unwrap_or(archivo);
    n.trim_end_matches(".vst3").trim_end_matches(".so").trim_end_matches(".dll").to_string()
}

/// Qué cargar en el sampler de una pista al abrir: un .sfz, o un instrumento clásico que primero
/// hay que descargar.
pub enum Carga {
    Sfz(PathBuf),
    Clasico(&'static crate::clasicos::Entry),
}

/// Instrumento de una pista según su campo `instrument` en el proyecto.
pub enum Instrumento {
    /// Un .sfz para el sampler (y el id si es una librería de QUANTUM).
    Sfz(PathBuf, Option<String>),
    /// Un plugin (LV2, VST3 o VST2) por su clave.
    Plugin(String),
    /// Del catálogo clásico, sin instalar: se descarga al abrir.
    Instalar(&'static crate::clasicos::Entry),
    /// No se puede cargar aquí: por qué.
    Falta(String),
    Synth,
}

/// Carpeta de los instrumentos del catálogo de la app anterior (~/.local/share/quantum-daw/instruments).
pub fn instrumentos_app(id: &str) -> PathBuf {
    librerias::carpeta("")
        .parent()
        .map_or_else(PathBuf::new, |d| d.join("instruments").join(id))
}

pub fn primer_sfz(dir: &Path) -> Option<PathBuf> {
    let mut pendientes = vec![dir.to_path_buf()];
    let mut hallados = vec![];
    while let Some(d) = pendientes.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                pendientes.push(p);
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sfz")) {
                hallados.push(p);
            }
        }
    }
    hallados.sort_by_key(|p| (p.components().count(), p.clone()));
    hallados.into_iter().next()
}

pub fn instrumento(id: &str) -> Instrumento {
    if id.is_empty() || id.starts_with("synth:") || id.starts_with("keys:") || id == "ninguno" {
        return Instrumento::Synth;
    }
    if let Some(lib) = id.strip_prefix("libreria:") {
        return match librerias::sfz(lib) {
            Some(sfz) => Instrumento::Sfz(sfz, Some(lib.to_string())),
            None => Instrumento::Falta(format!(
                "la librería «{lib}» no está instalada (descárgala en Biblioteca → Librerías)"
            )),
        };
    }
    if let Some(ruta) = id.strip_prefix("sfz:") {
        let p = PathBuf::from(ruta);
        return if p.is_file() {
            Instrumento::Sfz(p, None)
        } else {
            Instrumento::Falta(format!("no se encuentra el instrumento {ruta}"))
        };
    }
    if es_plugin(id) {
        return Instrumento::Plugin(id.to_string());
    }
    if id.contains(':') {
        return Instrumento::Falta(format!(
            "el instrumento «{id}» es de una versión anterior y ya no existe"
        ));
    }
    // Instrumento del catálogo de la app anterior, si está instalado.
    match primer_sfz(&instrumentos_app(id)) {
        Some(sfz) if crate::clasicos::instalado(id) || crate::clasicos::find(id).is_none() => {
            Instrumento::Sfz(sfz, None)
        }
        _ if crate::clasicos::find(id).is_some() => {
            Instrumento::Instalar(crate::clasicos::find(id).unwrap())
        }
        _ => Instrumento::Falta(format!(
            "el instrumento «{id}» de QUANTUM clásico no está instalado en esta computadora"
        )),
    }
}

/// Un efecto copiado: su tipo (o la clave del plugin), sus parámetros, si estaba encendido y el
/// estado interno del plugin.
#[derive(Clone)]
pub struct CopiaFx {
    pub kind: FxKind,
    /// «lv2:…», «vst3:…» o «vst2:…» si es un plugin; vacío si es un efecto de QUANTUM.
    pub clave: String,
    pub params: Vec<f32>,
    pub activo: bool,
    pub estado: String,
}

impl CopiaFx {
    pub fn de(f: &Fx) -> Self {
        Self {
            kind: f.kind,
            clave: if f.kind == FxKind::Externo { f.clave() } else { String::new() },
            params: f.params.iter().map(|p| p.get()).collect(),
            activo: !f.bypass.load(Relaxed),
            estado: estado_plugin(f),
        }
    }

    /// Un efecto nuevo con los mismos valores (None si el plugin ya no se puede abrir).
    pub fn crear(&self, sr: u32) -> Option<Arc<Fx>> {
        let f = if self.clave.is_empty() { Fx::new(self.kind, sr) } else { Fx::desde_clave(&self.clave, sr)? };
        // Primero el estado interno del plugin y después los valores de las perillas (mandan).
        restaurar_plugin(&f, &self.estado);
        for (p, v) in f.params.iter().zip(&self.params) {
            p.set(*v);
        }
        f.bypass.store(!self.activo, Relaxed);
        Some(Arc::new(f))
    }
}

/// Las regiones guardadas `lista` de una pista de tipo `tipo`, a frames de `sr` (decodifica cada
/// archivo una sola vez, con `cargados`). Sirve para la pista, sus tomas y sus playlists.
fn clips_de(lista: &[project::ClipState], tipo: TipoPista, dir: &Path, sr: u32, cargados: &mut HashMap<String, Arc<AudioBuf>>, archivos: &mut HashMap<usize, String>, avisos: &mut Vec<String>) -> Vec<Clip> {
    let frames = |secs: f64| (secs.max(0.0) * sr as f64) as u64;
    let mut clips = Vec::new();
    // Regiones MIDI: notas en segundos desde el origen de la región.
    for c in lista.iter().filter(|c| {
        c.file.is_empty() && (tipo == TipoPista::Instrumento || !c.notes.is_empty())
    }) {
        let notas: Vec<Note> = c
            .notes
            .iter()
            .enumerate()
            .map(|(k, &(ini, dur, tecla, vel))| {
                let (gain, attack) = c.notes_extra.get(k).copied().unwrap_or((100, 0));
                Note {
                    gain,
                    attack,
                    ..Note::new(frames(ini), frames(dur).max(1), tecla, vel)
                }
            })
            .collect();
        let fin = notas.iter().map(|n| n.start + n.len).max().unwrap_or(0);
        let largo = if c.len.is_finite() && c.len > 0.0 && c.len < 1e9 {
            frames(c.len)
        } else {
            fin.saturating_sub(frames(c.offset))
        };
        clips.push(Clip {
            offset: frames(c.offset),
            fade_in: frames(c.fade_in),
            fade_out: frames(c.fade_out),
            gain: 10f32.powf(c.gain_db / 20.0),
            ganancia: (!c.ganancia.is_empty()).then(|| Arc::new(c.ganancia.iter().map(|&(t, db)| (frames(t), db)).collect())),
            ..Clip::new(Source::Midi(Arc::new(notas)), frames(c.start), largo.max(1))
        });
    }
    for c in lista.iter().filter(|c| !c.file.is_empty()) {
        let buf = match cargados.get(&c.file) {
            Some(b) => b.clone(),
            None => match {
                progreso::avanzar(&format!("Leyendo {}…", c.file.rsplit(['/', '\\']).next().unwrap_or(&c.file)), progreso::ARCHIVO);
                engine::decode(&dir.join(&c.file), sr)
            } {
                Ok(f) => {
                    let b = AudioBuf::new(c.file.clone(), f);
                    archivos.insert(Arc::as_ptr(&b) as usize, c.file.clone());
                    cargados.insert(c.file.clone(), b.clone());
                    b
                }
                Err(e) => {
                    avisos.push(format!("{}: {e:#}", c.file));
                    continue;
                }
            },
        };
        let total = buf.frames.len() as u64;
        let offset = frames(c.offset).min(total);
        let largo = if c.len.is_finite() && c.len < 1e9 {
            frames(c.len).min(total - offset)
        } else {
            total - offset
        };
        clips.push(Clip {
            start: frames(c.start),
            offset,
            len: largo,
            fade_in: frames(c.fade_in),
            fade_out: frames(c.fade_out),
            gain: 10f32.powf(c.gain_db / 20.0),
            ganancia: (!c.ganancia.is_empty()).then(|| Arc::new(c.ganancia.iter().map(|&(t, db)| (frames(t), db)).collect())),
            ..Clip::audio(buf, 0)
        });
    }
    clips
}

/// Arma la pista `i` de una canción guardada (`ts`) que está en `dir`: regiones (decodifica cada
/// archivo una sola vez, con `cargados`), mezcla, efectos, automatización e instrumento. Los
/// instrumentos que se cargan aparte quedan en `librerias`; lo que no se pudo, en `avisos`.
#[allow(clippy::too_many_arguments)]
pub fn pista_de(i: usize, ts: &TrackState, dir: &Path, sr: u32, cargados: &mut HashMap<String, Arc<AudioBuf>>, archivos: &mut HashMap<usize, String>, avisos: &mut Vec<String>, librerias: &mut Vec<(Arc<Params>, String, Carga)>) -> Pista {
    let frames = |secs: f64| (secs.max(0.0) * sr as f64) as u64;
        let tipo = match ts.kind {
            TrackKind::Midi => TipoPista::Instrumento,
            TrackKind::Video => TipoPista::Video,
            _ => TipoPista::Audio,
        };
        let clips = clips_de(&ts.clips, tipo, dir, sr, cargados, archivos, avisos);
        let color = if ts.color == [0, 0, 0] {
            COLORES[i % COLORES.len()]
        } else {
            crate::pista::color_vivo(de_rgb(ts.color))
        };
        let mut pista = Pista::nueva(ts.name.clone(), color, tipo, clips);
        // Tomas y playlists.
        pista.tomas = ts.takes.iter().map(|t| clips_de(t, tipo, dir, sr, cargados, archivos, avisos)).filter(|t| !t.is_empty()).collect();
        pista.tomas_visibles = ts.show_takes && !pista.tomas.is_empty();
        if ts.take_height > 0.0 {
            pista.alto_toma = ts.take_height.clamp(crate::pista::ALTO_TOMA_MIN, crate::pista::ALTO_TOMA_MAX);
        }
        if !ts.playlist.is_empty() {
            pista.playlist = ts.playlist.clone();
        }
        pista.playlists = ts.playlists.iter().map(|pl| (pl.name.clone(), clips_de(&pl.clips, tipo, dir, sr, cargados, archivos, avisos))).collect();
        pista.grupo = ts.group;
        pista.carpeta = ts.carpeta;
        pista.vca = ts.vca;
        pista.fijada = ts.fijada;
        pista.icono = ts.icono.clone();
        pista.desactivada = ts.desactivada;
        if ts.desactivada {
            pista.params.mute.store(true, Relaxed);
        }
        pista.params.gain.set(ts.gain);
        pista.params.pan.set(ts.pan);
        pista.params.mute.store(ts.mute, Relaxed);
        pista.params.solo.store(ts.solo, Relaxed);
        pista.params.monitor.store(ts.monitor, Relaxed);
        pista.params.in_gain.set(10f32.powf(ts.in_gain_db.clamp(-24.0, 24.0) / 20.0));
        pista.params.invert.store(ts.fase_invertida, Relaxed);
        pista.params.retardo.store((ts.retardo_ms / 1000.0 * sr as f32) as i64, Relaxed);
        pista.params.transponer.store(ts.transponer.clamp(-48, 48), Relaxed);
        pista.params.velocidad.set(ts.velocidad.clamp(-100.0, 100.0));
        pista.params.cuantizar.store(ts.midi_cuantizar.min(64), Relaxed);
        pista.params.cuantizar_fuerza.set(if ts.midi_fuerza > 0.0 { ts.midi_fuerza.clamp(1.0, 100.0) } else { 100.0 });
        pista.params.duracion.set(if ts.midi_duracion > 0.0 { ts.midi_duracion.clamp(5.0, 400.0) } else { 100.0 });
        pista.auto_apagada = ts.auto_apagada;
        {
            use crate::pista::*;
            // En el archivo: 0 lectura, 1 apagado, 2 toque, 3 retención, 4 escritura, 5 trim.
            let m = match ts.auto_mode {
                1 => AUTO_APAGADA,
                2 => AUTO_TOUCH,
                3 => AUTO_LATCH,
                4 => AUTO_ESCRIBIR,
                5 => AUTO_TRIM,
                _ if ts.auto_apagada => AUTO_APAGADA,
                _ => AUTO_LEER,
            };
            pista.poner_modo_auto(m);
        }
        pista.tono_auto = ts.tono_auto.iter().map(|&(t, st)| ((t * sr as f64) as u64, ((st + 12.0) / 24.0).clamp(0.0, 1.0))).collect();
        // Entrada de la interfaz (mono o par estéreo) y teclado MIDI de la pista.
        pista.entrada = crate::pista::EntradaAudio::de_proyecto(ts.input, ts.kind != TrackKind::AudioMono);
        pista.teclado = (!ts.teclado.is_empty()).then(|| ts.teclado.clone());
        pista.envios = ts.sends.clone();
        pista.envios_modo = ts.sends_modo.clone();
        pista.bus_de = ts.bus_carpeta.filter(|_| ts.bus);
        pista.midi_fx = ts
            .midi_fx
            .iter()
            .filter_map(|m| {
                let f = engine::midi_fx::MidiFx::new(engine::midi_fx::TipoMidiFx::de_clave(&m.kind)?);
                for (p, &v) in f.params.iter().zip(&m.params) {
                    p.set(v);
                }
                f.bypass.store(m.bypass, Relaxed);
                Some(Arc::new(f))
            })
            .collect();
        pista.salida = ts.salida;
        pista.bus = ts.bus;
        // 76 era el alto por defecto de antes: esas pistas pasan al de ahora.
        pista.alto = if ts.height > 0.0 && (ts.height - 76.0).abs() > 0.5 {
            ts.height.clamp(crate::pista::ALTO_MIN, crate::pista::ALTO_MAX)
        } else {
            ALTO_PISTA
        };
        // Cada efecto guardado y en qué lugar quedó (los plugins que faltan se quitan).
        let cargados_fx: Vec<Option<Arc<Fx>>> = ts
            .fx
            .iter()
            .map(|f| {
                let r = fx_de(f, sr);
                if r.is_none() && es_plugin(&f.kind) {
                    avisos.push(format!("{}: el plugin «{}» no está instalado en esta computadora (se quitó de la cadena)", ts.name, nombre_plugin(&f.kind)));
                }
                r
            })
            .collect();
        pista.fx = cargados_fx.iter().flatten().cloned().collect();
        pista.fx_auto = ts
            .fx_auto
            .iter()
            .filter_map(|a| Some(crate::pista::AutoFx { fx: cargados_fx.get(a.fx)?.clone()?, param: a.param, puntos: a.points.iter().map(|&(t, v)| (frames(t), v)).collect() }))
            .collect();
        pista.vol_auto = ts.vol_auto.iter().map(|&(t, v)| (frames(t), v)).collect();
        pista.pan_auto = ts.pan_auto.iter().map(|&(t, v)| (frames(t), v)).collect();
        // Instrumento de la pista (de esta interfaz o de las versiones anteriores de QUANTUM).
        if tipo == TipoPista::Instrumento {
            if let Some(s) = &pista.synth {
                s.params.iter().zip(&ts.synth).for_each(|(a, v)| a.set(*v));
            }
            match instrumento(&ts.instrument) {
                Instrumento::Sfz(sfz, libreria) => {
                    pista.libreria = libreria;
                    librerias.push((
                        pista.params.clone(),
                        ts.name.clone(),
                        Carga::Sfz(sfz),
                    ));
                }
                Instrumento::Instalar(e) => librerias.push((
                    pista.params.clone(),
                    ts.name.clone(),
                    Carga::Clasico(e),
                )),
                Instrumento::Plugin(clave) => match {
                    progreso::avanzar(&format!("Abriendo «{}»…", nombre_plugin(&clave)), progreso::PLUGIN);
                    Fx::desde_clave(&clave, sr)
                } {
                    Some(fx) => {
                        restaurar_plugin(&fx, &ts.plugin_estado);
                        for (p, v) in fx.params.iter().zip(&ts.plugin_params) {
                            p.set(*v);
                        }
                        pista.plugin = Some(Arc::new(fx));
                    }
                    None => avisos.push(format!(
                        "{}: el plugin «{}» no está instalado en esta computadora (suena el QUANTUM Synth)",
                        ts.name,
                        nombre_plugin(&clave)
                    )),
                },
                Instrumento::Falta(texto) => {
                    avisos.push(format!("{}: {texto} (suena el QUANTUM Synth)", ts.name))
                }
                Instrumento::Synth => {}
            }
        }
    pista.original = Some(ts.clone());
    pista
}

/// Una canción leída de disco, lista para el motor (sin interfaz).
pub struct Abierta {
    pub titulo: String,
    pub pistas: Vec<Pista>,
    pub master_fx: Vec<Arc<Fx>>,
    pub bpm: f32,
    pub metrica: (u32, u32),
    pub avisos: Vec<String>,
    /// Metrónomo, loop (encendido y de dónde a dónde, en segundos).
    pub metronomo: bool,
    pub looping: bool,
    pub loop_secs: (f64, f64),
    /// Pista de acordes.
    pub acordes: Vec<crate::acordes::Acorde>,
    /// Grupos de pistas.
    pub grupos: Vec<crate::pista::Grupo>,
    /// Marcadores: (segundos, nombre).
    pub marcadores: Vec<(f64, String)>,
    /// Carpetas de pistas.
    pub carpetas: Vec<crate::pista::Carpeta>,
    /// Faders VCA.
    pub vcas: Vec<crate::pista::Vca>,
    /// Controles MIDI asignados (MIDI Learn): (CC, destino).
    pub controles: Vec<(u8, String)>,
    /// Modo de edición (ver `crate::barajar::ModoEdicion`).
    pub modo_edicion: u8,
}

/// Lee la canción de `dir` y arma sus pistas a la frecuencia `sr` (decodifica el audio: llamarla
/// fuera del hilo de la interfaz si la canción es grande).
/// Avance de `abrir` (corre en otro hilo; la interfaz lo lee para su barra de carga): el peso total
/// de los pasos (archivos de audio distintos y plugins), lo ya hecho y el paso en curso.
pub mod progreso {
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::Relaxed},
    };
    /// Peso de leer un archivo de audio.
    pub(super) const ARCHIVO: usize = 1;
    /// Peso de abrir un plugin: tarda mucho más que un archivo (un plugin de Windows arranca Wine y
    /// puede llevar varios segundos); si no, la barra llegaba a 99 % y se quedaba ahí.
    pub(super) const PLUGIN: usize = 25;
    static HECHOS: AtomicUsize = AtomicUsize::new(0);
    static ACTUAL: AtomicUsize = AtomicUsize::new(0);
    static TOTAL: AtomicUsize = AtomicUsize::new(0);
    static TEXTO: Mutex<String> = Mutex::new(String::new());

    pub(super) fn empezar(total: usize) {
        HECHOS.store(0, Relaxed);
        ACTUAL.store(0, Relaxed);
        TOTAL.store(total, Relaxed);
        if let Ok(mut t) = TEXTO.lock() {
            *t = "Leyendo la canción…".into();
        }
    }

    /// Empieza un paso de `peso` (el anterior queda hecho), con su descripción.
    pub(super) fn avanzar(texto: &str, peso: usize) {
        HECHOS.fetch_add(ACTUAL.swap(peso, Relaxed), Relaxed);
        if let Ok(mut t) = TEXTO.lock() {
            t.clear();
            t.push_str(texto);
        }
    }

    /// (fracción de 0 a 1, lo que se está haciendo). El paso en curso cuenta como medio hecho.
    pub fn leer() -> (f64, String) {
        let (h, a, t) = (HECHOS.load(Relaxed), ACTUAL.load(Relaxed), TOTAL.load(Relaxed));
        let f = if t == 0 { 0.0 } else { (h as f64 + a as f64 * 0.5) / t as f64 };
        (f.clamp(0.0, 1.0), TEXTO.lock().map(|t| t.clone()).unwrap_or_default())
    }
}

/// Peso total de `abrir` para su barra de avance: archivos de audio distintos (de las regiones,
/// tomas y listas) y plugins (efectos e instrumentos), cada uno con su peso.
fn pasos_de(p: &project::Project) -> usize {
    let mut archivos = std::collections::HashSet::new();
    let mut plugins = p.master_fx.iter().filter(|f| es_plugin(&f.kind)).count();
    for t in &p.tracks {
        let listas = std::iter::once(&t.clips).chain(t.takes.iter()).chain(t.playlists.iter().map(|pl| &pl.clips));
        for c in listas.flatten().filter(|c| !c.file.is_empty()) {
            archivos.insert(c.file.as_str());
        }
        plugins += t.fx.iter().filter(|f| es_plugin(&f.kind)).count();
        if matches!(instrumento(&t.instrument), Instrumento::Plugin(_)) {
            plugins += 1;
        }
    }
    archivos.len() * progreso::ARCHIVO + plugins * progreso::PLUGIN
}

pub fn abrir(dir: &Path, sr: u32) -> anyhow::Result<Abierta> {
    progreso::empezar(0);
    let p = project::Project::load(dir)?;
    progreso::empezar(pasos_de(&p));
    let (mut cargados, mut archivos, mut avisos, mut librerias) = (HashMap::new(), HashMap::new(), Vec::new(), Vec::new());
    let mut pistas: Vec<Pista> = p.tracks.iter().enumerate().map(|(i, ts)| pista_de(i, ts, dir, sr, &mut cargados, &mut archivos, &mut avisos, &mut librerias)).collect();
    // Instrumentos sampleados (SFZ): se cargan aquí mismo (abrir ya corre en otro hilo).
    for (params, nombre, carga) in librerias {
        let Some(pista) = pistas.iter_mut().find(|t| Arc::ptr_eq(&t.params, &params)) else { continue };
        match carga {
            Carga::Sfz(ruta) => match engine::Sampler::load(&ruta, sr) {
                Ok(s) => pista.sampler = Some(Arc::new(s)),
                Err(e) => avisos.push(format!("«{nombre}»: no se pudo cargar el instrumento ({e})")),
            },
            Carga::Clasico(_) => avisos.push(format!("«{nombre}»: su instrumento clásico no está instalado (suena el sintetizador)")),
        }
    }
    let master_fx = p.master_fx.iter().filter_map(|f| fx_de(f, sr)).collect();
    let titulo = if p.meta.title.trim().is_empty() { dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() } else { p.meta.title.clone() };
    let (n, d) = p.signature;
    Ok(Abierta { titulo, pistas, master_fx, bpm: if p.bpm > 0.0 { p.bpm } else { 120.0 }, metrica: if n > 0 && d > 0 { (n, d) } else { (4, 4) }, avisos, metronomo: p.metronome, looping: p.looping, loop_secs: p.loop_secs, acordes: p.chords.iter().map(|(a, b, n)| crate::acordes::Acorde { inicio: *a, fin: *b, nombre: n.clone() }).collect(), grupos: p.groups.iter().map(|g| crate::pista::Grupo { nombre: g.name.clone(), color: de_rgb(g.color), edicion: g.edit }).collect(), marcadores: p.markers.clone(), carpetas: p.carpetas.iter().map(|c| crate::pista::Carpeta { nombre: c.name.clone(), color: de_rgb(c.color), plegada: c.plegada }).collect(), vcas: p.vcas.iter().map(|v| crate::pista::Vca { nombre: v.name.clone(), color: de_rgb(v.color), ganancia: v.gain, mute: v.mute }).collect(), controles: p.controles_midi.clone(), modo_edicion: p.modo_edicion })
}

/// Lo que se guarda de una canción sin tocar sus pistas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ajustes {
    pub bpm: f32,
    pub metrica: (u32, u32),
    pub metronomo: bool,
    pub looping: bool,
    /// Rango del loop en segundos.
    pub loop_secs: (f64, f64),
    /// Modo de edición del arreglo (ver `crate::barajar::ModoEdicion`).
    pub modo_edicion: u8,
}

/// Guarda en `dir` el tempo, la métrica, el metrónomo y el loop: lee la canción tal como está en
/// disco, cambia solo eso y la vuelve a escribir (las pistas, regiones y efectos quedan intactos).
pub fn guardar_ajustes(dir: &Path, a: &Ajustes) -> anyhow::Result<()> {
    let mut p = project::Project::load(dir)?;
    p.bpm = a.bpm;
    p.signature = a.metrica;
    if let Some(primero) = p.tempo_map.first_mut().filter(|t| t.0 <= 0.0) {
        primero.1 = a.bpm;
    }
    p.metronome = a.metronomo;
    p.looping = a.looping;
    p.loop_secs = a.loop_secs;
    p.modo_edicion = a.modo_edicion;
    p.save(dir)
}

/// Guarda en `dir` la pista de acordes (lo demás de la canción queda como estaba).
pub fn guardar_acordes(dir: &Path, acordes: &[crate::acordes::Acorde]) -> anyhow::Result<()> {
    let mut p = project::Project::load(dir)?;
    p.chords = acordes.iter().map(|a| (a.inicio, a.fin, a.nombre.clone())).collect();
    p.save(dir)
}

/// Guarda en `dir` las carpetas de pistas (cada pista guarda en cuál está con `guardar`).
pub fn guardar_carpetas(dir: &Path, carpetas: &[crate::pista::Carpeta]) -> anyhow::Result<()> {
    let mut p = project::Project::load(dir)?;
    p.carpetas = carpetas.iter().map(|c| project::FolderState { name: c.nombre.clone(), color: a_rgb(c.color), plegada: c.plegada }).collect();
    p.save(dir)
}

/// Guarda en `dir` los controles MIDI asignados (MIDI Learn).
pub fn guardar_controles(dir: &Path, controles: &[(u8, String)]) -> anyhow::Result<()> {
    let mut p = project::Project::load(dir)?;
    p.controles_midi = controles.to_vec();
    p.save(dir)
}

/// Guarda en `dir` los faders VCA (cada pista guarda cuál la controla con `guardar`).
pub fn guardar_vcas(dir: &Path, vcas: &[crate::pista::Vca]) -> anyhow::Result<()> {
    let mut p = project::Project::load(dir)?;
    p.vcas = vcas.iter().map(|v| project::VcaState { name: v.nombre.clone(), color: a_rgb(v.color), gain: v.ganancia, mute: v.mute }).collect();
    p.save(dir)
}

/// Guarda en `dir` los marcadores (segundos, nombre).
pub fn guardar_marcadores(dir: &Path, marcadores: &[(f64, String)]) -> anyhow::Result<()> {
    let mut p = project::Project::load(dir)?;
    p.markers = marcadores.to_vec();
    p.save(dir)
}

/// Guarda en `dir` los grupos de pistas (cada pista guarda a cuál pertenece con `guardar`).
pub fn guardar_grupos(dir: &Path, grupos: &[crate::pista::Grupo]) -> anyhow::Result<()> {
    let mut p = project::Project::load(dir)?;
    p.groups = grupos.iter().map(|g| project::GroupState { name: g.nombre.clone(), color: a_rgb(g.color), edit: g.edicion }).collect();
    p.save(dir)
}

/// Guarda en `dir` la cadena de efectos del Master (con el estado de los plugins).
pub fn guardar_master(dir: &Path, fx: &[Arc<Fx>]) -> anyhow::Result<()> {
    let mut p = project::Project::load(dir)?;
    p.master_fx = fx.iter().map(|f| estado_fx(f)).collect();
    p.save(dir)
}

/// Guarda en `dir` las pistas actuales y los ajustes. Cada pista parte de cómo estaba en disco
/// (`Pista::original`: regiones, efectos, instrumento, automatización…) y toma de la pista su nombre,
/// color, mezcla, envíos y salida; las pistas nuevas se guardan vacías. Lo demás de la canción queda
/// como estaba.
/// Las regiones de una pista como se guardan: las de audio (el archivo es la ruta dentro de la
/// canción) y las MIDI (con sus notas), con fundidos, ganancia y línea de ganancia.
pub fn regiones_de(t: &Pista, sr: u32) -> Vec<project::ClipState> {
    estados_de(&t.clips, sr)
}

/// Regiones (de la pista, de una toma o de una playlist) como se guardan.
pub fn estados_de(clips: &[Clip], sr: u32) -> Vec<project::ClipState> {
    let s = |f: u64| f as f64 / sr as f64;
    clips
        .iter()
        .map(|c| {
            let mut cs = project::ClipState { start: s(c.start), offset: s(c.offset), len: s(c.len), fade_in: s(c.fade_in), fade_out: s(c.fade_out), gain_db: if c.gain <= 0.0 { -144.0 } else { 20.0 * c.gain.log10() }, ..Default::default() };
            if let Some(b) = c.buf() {
                cs.file = b.file.clone();
            }
            if let Some(notas) = c.notes() {
                cs.notes = notas.iter().map(|n| (s(n.start), s(n.len), n.key, n.vel)).collect();
                cs.notes_extra = notas.iter().map(|n| (n.gain, n.attack)).collect();
            }
            if let Some(g) = &c.ganancia {
                cs.ganancia = g.iter().map(|&(f, db)| (s(f), db)).collect();
            }
            cs
        })
        .collect()
}

pub fn guardar(dir: &Path, a: &Ajustes, pistas: &[Pista], sr: u32) -> anyhow::Result<()> {
    let mut p = project::Project::load(dir)?;
    p.tracks = pistas.iter().map(|t| estado_de(t, sr)).collect();
    p.save(dir)?;
    guardar_ajustes(dir, a)
}

/// Cómo se guarda la pista `t` en el proyecto (regiones, efectos, instrumento, ruteo y ajustes).
pub fn estado_de(t: &Pista, sr: u32) -> TrackState {
    // Las pistas nuevas guardan sus regiones de audio (importadas a la carpeta de la canción).
    let mut ts = t.original.clone().unwrap_or_else(|| {
        let mut n = TrackState::default();
        n.kind = match t.tipo {
            TipoPista::Instrumento => TrackKind::Midi,
            TipoPista::Video => TrackKind::Video,
            TipoPista::Audio => TrackKind::AudioStereo,
        };
        n
    });
    // Las regiones como están ahora (se pueden haber movido, recortado o dividido), la
    // automatización y el alto.
    ts.clips = regiones_de(t, sr);
    ts.takes = t.tomas.iter().map(|c| estados_de(c, sr)).collect();
    ts.show_takes = t.tomas_visibles;
    ts.take_height = if (t.alto_toma - crate::pista::ALTO_TOMA).abs() < 0.5 { 0.0 } else { t.alto_toma };
    ts.comp.clear();
    ts.playlist = if t.playlist == "Principal" { String::new() } else { t.playlist.clone() };
    ts.playlists = t.playlists.iter().map(|(n, c)| project::PlaylistState { name: n.clone(), clips: estados_de(c, sr) }).collect();
    ts.vol_auto = t.vol_auto.iter().map(|&(f, v)| (f as f64 / sr as f64, v)).collect();
    ts.pan_auto = t.pan_auto.iter().map(|&(f, v)| (f as f64 / sr as f64, v)).collect();
    ts.height = t.alto;
    ts.name = t.nombre.clone();
    ts.color = a_rgb(t.color);
    ts.group = t.grupo;
    ts.carpeta = t.carpeta;
    ts.vca = t.vca;
    ts.fijada = t.fijada;
    ts.icono = t.icono.clone();
    ts.desactivada = t.desactivada;
    ts.gain = t.params.gain.get();
    ts.pan = t.params.pan.get();
    ts.mute = t.params.mute.load(Relaxed);
    ts.solo = t.params.solo.load(Relaxed);
    ts.sends = t.envios.clone();
    ts.bus_carpeta = t.bus_de;
    ts.midi_fx = t.midi_fx.iter().map(|m| project::MidiFxState { kind: m.tipo.clave().into(), params: m.params.iter().map(|p| p.get()).collect(), bypass: m.bypass.load(Relaxed) }).collect();
    ts.fx_auto = t
        .fx_auto
        .iter()
        .filter(|a| !a.puntos.is_empty())
        .filter_map(|a| Some(project::FxAutoState { fx: t.fx.iter().position(|f| Arc::ptr_eq(f, &a.fx))?, param: a.param, points: a.puntos.iter().map(|&(f, v)| (f as f64 / sr as f64, v)).collect() }))
        .collect();
    ts.sends_modo = if t.envios_modo.iter().any(|&m| m != 0) { t.envios_modo.clone() } else { vec![] };
    ts.no_master = t.salida.is_some();
    ts.salida = t.salida;
    ts.bus = t.bus;
    ts.monitor = t.params.monitor.load(Relaxed);
    ts.in_gain_db = 20.0 * t.params.in_gain.get().max(1e-6).log10();
    ts.fase_invertida = t.params.invert.load(Relaxed);
    ts.retardo_ms = t.params.retardo.load(Relaxed) as f32 / sr as f32 * 1000.0;
    ts.transponer = t.params.transponer.load(Relaxed);
    ts.velocidad = t.params.velocidad.get();
    ts.midi_cuantizar = t.params.cuantizar.load(Relaxed);
    let (fuerza, duracion) = (t.params.cuantizar_fuerza.get(), t.params.duracion.get());
    ts.midi_fuerza = if (fuerza - 100.0).abs() < 0.01 { 0.0 } else { fuerza };
    ts.midi_duracion = if (duracion - 100.0).abs() < 0.01 { 0.0 } else { duracion };
    ts.teclado = t.teclado.clone().unwrap_or_default();
    ts.auto_apagada = t.auto_apagada;
    ts.auto_mode = match t.modo_auto {
        crate::pista::AUTO_APAGADA => 1,
        crate::pista::AUTO_TOUCH => 2,
        crate::pista::AUTO_LATCH => 3,
        crate::pista::AUTO_ESCRIBIR => 4,
        crate::pista::AUTO_TRIM => 5,
        _ => 0,
    };
    if t.tipo == TipoPista::Audio {
        ts.input = t.entrada.a_proyecto().0;
        if let crate::pista::EntradaAudio::Mono(_) = t.entrada {
            ts.kind = TrackKind::AudioMono;
        } else {
            ts.kind = TrackKind::AudioStereo;
        }
    }
    // La cadena de efectos y el instrumento (librería, plugin con su estado, o sintetizador).
    ts.fx = t.fx.iter().map(|f| estado_fx(f)).collect();
    if let Some(id) = &t.libreria {
        ts.instrument = format!("libreria:{id}");
    }
    if let Some(pl) = &t.plugin {
        ts.instrument = pl.clave();
        ts.plugin_params = pl.params.iter().map(|p| p.get()).collect();
        ts.plugin_estado = estado_plugin(pl);
    }
    if let Some(sy) = &t.synth {
        ts.synth = sy.params.iter().map(|p| p.get()).collect();
    }
    ts
}

/// Quita la pista `i` de los envíos y salidas de las demás y corre los índices (después de borrarla).
pub fn quitar_referencias(pistas: &mut [Pista], i: usize) {
    for t in pistas.iter_mut() {
        let modos: Vec<u8> = (0..t.envios.len()).map(|j| t.modo_envio(j)).collect();
        let quedan: Vec<((usize, f32), u8)> = t.envios.iter().copied().zip(modos).filter(|((k, _), _)| *k != i).collect();
        t.envios = quedan.iter().map(|x| x.0).collect();
        t.envios_modo = quedan.iter().map(|x| x.1).collect();
        for (k, _) in t.envios.iter_mut() {
            if *k > i {
                *k -= 1;
            }
        }
        t.salida = match t.salida {
            Some(k) if k == i => None,
            Some(k) if k > i => Some(k - 1),
            otra => otra,
        };
    }
}

#[cfg(test)]
mod pruebas_guardar {
    use super::*;

    /// Guardar los ajustes cambia el tempo, la métrica, el metrónomo y el loop, y deja las pistas
    /// como estaban.
    #[test]
    fn acordes_se_guardan_y_se_leen() {
        let dir = std::env::temp_dir().join(format!("quantum-prueba-acordes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = project::Project { bpm: 100.0, signature: (4, 4), ..Default::default() };
        p.tracks.push(TrackState::default());
        p.save(&dir).unwrap();
        let v = vec![crate::acordes::Acorde { inicio: 0.0, fin: 2.4, nombre: "Am".into() }, crate::acordes::Acorde { inicio: 2.4, fin: 4.8, nombre: "F".into() }];
        guardar_acordes(&dir, &v).unwrap();
        let a = abrir(&dir, 48_000).unwrap();
        assert_eq!(a.acordes, v);
        assert_eq!(a.pistas.len(), 1);
        // Grupos: dos pistas agrupadas se guardan y se vuelven a leer.
        let mut pistas = a.pistas;
        pistas.push(Pista::nueva("Otra".into(), 0x4C8FA6, TipoPista::Audio, vec![]));
        let mut grupos = vec![];
        crate::pista::agrupar(&mut pistas, &mut grupos, &[0, 1]);
        let ajustes = Ajustes { bpm: 100.0, metrica: (4, 4), metronomo: false, looping: false, loop_secs: (0.0, 0.0), modo_edicion: 0 };
        guardar(&dir, &ajustes, &pistas, 48_000).unwrap();
        guardar_grupos(&dir, &grupos).unwrap();
        let b = abrir(&dir, 48_000).unwrap();
        assert_eq!(b.grupos, grupos);
        let marcas = vec![(0.0, "Intro".to_string()), (9.6, "Coro".to_string())];
        guardar_marcadores(&dir, &marcas).unwrap();
        assert_eq!(abrir(&dir, 48_000).unwrap().marcadores, marcas);
        // Carpetas: las dos pistas en una carpeta plegada.
        let mut pistas = abrir(&dir, 48_000).unwrap().pistas;
        let mut carpetas = vec![];
        crate::pista::crear_carpeta(&mut pistas, &mut carpetas, 0, 1);
        carpetas[0].plegada = true;
        guardar(&dir, &ajustes, &pistas, 48_000).unwrap();
        guardar_carpetas(&dir, &carpetas).unwrap();
        let c = abrir(&dir, 48_000).unwrap();
        assert_eq!(c.carpetas, carpetas);
        assert_eq!((c.pistas[0].carpeta, c.pistas[1].carpeta), (Some(0), Some(0)));
        // VCA y pista fijada.
        let mut pistas = c.pistas;
        let mut vcas = vec![];
        crate::pista::crear_vca(&mut pistas, &mut vcas, &[1]);
        vcas[0].ganancia = 0.25;
        pistas[0].fijada = true;
        guardar(&dir, &ajustes, &pistas, 48_000).unwrap();
        guardar_vcas(&dir, &vcas).unwrap();
        let d = abrir(&dir, 48_000).unwrap();
        assert_eq!(d.vcas, vcas);
        assert_eq!((d.pistas[1].vca, d.pistas[0].fijada), (Some(0), true));
        guardar_controles(&dir, &[(74, "vol:0".into())]).unwrap();
        assert_eq!(abrir(&dir, 48_000).unwrap().controles, vec![(74, "vol:0".to_string())]);
        assert_eq!((b.pistas[0].grupo, b.pistas[1].grupo), (Some(0), Some(0)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn guardar_ajustes_no_toca_las_pistas() {
        let dir = std::env::temp_dir().join(format!("quantum-prueba-guardar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = project::Project {
            bpm: 120.0,
            signature: (4, 4),
            ..Default::default()
        };
        let mut p = p;
        for (nombre, gain, pan) in [("Voz", 0.7, 0.0), ("Guitarra", 1.0, -0.3)] {
            let mut t = TrackState::default();
            (t.name, t.gain, t.pan) = (nombre.into(), gain, pan);
            p.tracks.push(t);
        }
        p.save(&dir).unwrap();
        guardar_ajustes(&dir, &Ajustes { bpm: 92.0, metrica: (6, 8), metronomo: true, looping: false, loop_secs: (0.0, 0.0), modo_edicion: 0 }).unwrap();
        let q = project::Project::load(&dir).unwrap();
        assert_eq!((q.bpm, q.signature, q.metronome), (92.0, (6, 8), true));
        assert_eq!(q.tracks.len(), 2);
        assert_eq!((q.tracks[0].name.as_str(), q.tracks[0].gain), ("Voz", 0.7));
        assert_eq!((q.tracks[1].name.as_str(), q.tracks[1].pan), ("Guitarra", -0.3));
        // Pistas: se renombra la primera, se borra la segunda y se agrega una nueva.
        let mut pistas = abrir(&dir, 48_000).unwrap().pistas;
        pistas[0].nombre = "Voz principal".into();
        pistas[0].params.mute.store(true, Relaxed);
        pistas.remove(1);
        quitar_referencias(&mut pistas, 1);
        pistas.push(Pista::nueva("Bajo".into(), 0x4C8FA6, TipoPista::Instrumento, vec![]));
        let buf = AudioBuf::new(format!("{}/toma.wav", project::AUDIO_DIR), vec![[0.0; 2]; 96_000]);
        pistas.push(Pista::nueva("Toma".into(), 0x6A9C62, TipoPista::Audio, vec![Clip { start: 48_000, ..Clip::audio(buf, 0) }]));
        guardar(&dir, &Ajustes { bpm: 92.0, metrica: (6, 8), metronomo: true, looping: false, loop_secs: (0.0, 0.0), modo_edicion: 0 }, &pistas, 48_000).unwrap();
        let q = project::Project::load(&dir).unwrap();
        let nombres: Vec<&str> = q.tracks.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(nombres, ["Voz principal", "Bajo", "Toma"]);
        let r = &q.tracks[2].clips[0];
        assert_eq!((r.file.as_str(), r.start, r.len), ("Audio Files/toma.wav", 1.0, 2.0));
        assert!(q.tracks[0].mute && (q.tracks[0].gain - 0.7).abs() < 1e-6);
        assert_eq!(q.tracks[1].kind, TrackKind::Midi);
        assert_eq!(q.bpm, 92.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tomas_y_playlists_se_guardan_y_se_abren() {
        let dir = std::env::temp_dir().join(format!("quantum-prueba-tomas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        project::Project::default().save(&dir).unwrap();
        let region = |inicio: u64, tecla: u8| Clip::new(Source::Midi(Arc::new(vec![Note::new(0, 24_000, tecla, 100)])), inicio, 48_000);
        let mut p = Pista::nueva("Teclado".into(), 0, TipoPista::Instrumento, vec![region(0, 60)]);
        p.tomas = vec![vec![region(0, 62)], vec![region(0, 64)]];
        p.tomas_visibles = true;
        p.playlist = "Coro B".into();
        p.playlists = vec![("Principal".into(), vec![region(48_000, 67)])];
        guardar(&dir, &Ajustes { bpm: 120.0, metrica: (4, 4), metronomo: false, looping: false, loop_secs: (0.0, 0.0), modo_edicion: 0 }, &[p], 48_000).unwrap();
        let a = abrir(&dir, 48_000).unwrap();
        let q = &a.pistas[0];
        assert_eq!(q.tomas.len(), 2);
        assert_eq!(q.tomas[1][0].notes().unwrap()[0].key, 64);
        assert!(q.tomas_visibles);
        assert_eq!(q.playlist, "Coro B");
        assert_eq!(q.playlists[0].0, "Principal");
        assert_eq!(q.playlists[0].1[0].start, 48_000);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn automatizacion_de_efectos_y_envios_se_guardan() {
        let dir = std::env::temp_dir().join(format!("quantum-prueba-fxauto-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        project::Project::default().save(&dir).unwrap();
        let mut voz = Pista::nueva("Voz".into(), 0, TipoPista::Audio, vec![]);
        voz.fx = vec![Arc::new(Fx::new(engine::FxKind::Eq, 48_000)), Arc::new(Fx::new(engine::FxKind::Reverb, 48_000))];
        let reverb = voz.fx[1].clone();
        let carril = voz.carril_fx(&reverb, 2);
        voz.puntos_auto_mut(carril).extend([(0, 0.2), (48_000, 0.9)]);
        voz.envios = vec![(1, 0.5), (1, 0.25)];
        voz.envios_modo = vec![crate::pista::ENVIO_PRE, crate::pista::ENVIO_APAGADO];
        let mut bus = Pista::nueva("Bus".into(), 0, TipoPista::Audio, vec![]);
        bus.bus = true;
        guardar(&dir, &Ajustes { bpm: 120.0, metrica: (4, 4), metronomo: false, looping: false, loop_secs: (0.0, 0.0), modo_edicion: 0 }, &[voz, bus], 48_000).unwrap();
        let a = abrir(&dir, 48_000).unwrap();
        let q = &a.pistas[0];
        assert_eq!(q.fx_auto.len(), 1);
        assert!(Arc::ptr_eq(&q.fx_auto[0].fx, &q.fx[1]) && q.fx_auto[0].param == 2);
        assert_eq!(q.fx_auto[0].puntos, vec![(0, 0.2), (48_000, 0.9)]);
        assert_eq!((q.modo_envio(0), q.modo_envio(1)), (crate::pista::ENVIO_PRE, crate::pista::ENVIO_APAGADO));
        // En el motor: el pre va aparte y el apagado no manda nada.
        let n = crate::pista::nodo(q, 0, None);
        assert_eq!((n.sends_pre.len(), n.sends.len(), n.fx_auto.len()), (1, 0, 1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn efectos_midi_se_guardan_y_se_abren() {
        let dir = std::env::temp_dir().join(format!("quantum-prueba-midifx-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        project::Project::default().save(&dir).unwrap();
        let mut p = Pista::nueva("Teclas".into(), 0, TipoPista::Instrumento, vec![]);
        let arp = engine::midi_fx::MidiFx::new(engine::midi_fx::TipoMidiFx::Arpegiador);
        arp.params[2].set(3.0);
        let vel = engine::midi_fx::MidiFx::new(engine::midi_fx::TipoMidiFx::Velocidad);
        vel.bypass.store(true, Relaxed);
        p.midi_fx = vec![Arc::new(arp), Arc::new(vel)];
        guardar(&dir, &Ajustes { bpm: 120.0, metrica: (4, 4), metronomo: false, looping: false, loop_secs: (0.0, 0.0), modo_edicion: 0 }, &[p], 48_000).unwrap();
        let a = abrir(&dir, 48_000).unwrap();
        let q = &a.pistas[0];
        assert_eq!(q.midi_fx.len(), 2);
        assert_eq!(q.midi_fx[0].tipo, engine::midi_fx::TipoMidiFx::Arpegiador);
        assert_eq!(q.midi_fx[0].params[2].get(), 3.0);
        assert!(q.midi_fx[1].bypass.load(Relaxed));
        assert_eq!(crate::pista::nodo(q, 0, None).midi_fx.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
