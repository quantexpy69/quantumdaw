//! Guardar y abrir canciones en el formato de `crates/project` (el mismo de la app actual).
//!
//! Al guardar se parte del proyecto original (si la canción se abrió de disco) y se reemplaza solo
//! lo que esta interfaz maneja; así no se pierde lo que todavía no edita (regiones MIDI, partitura,
//! acordes, marcas, envíos…).
use crate::{
    ALTO_PISTA, COLORES, CopiaFx, Estado, METRICA, METRICAS, Pista, TipoPista, bpm, fijar_bpm,
    librerias, metrica, proyecto,
};
use engine::{AudioBuf, Clip, Fx, FxKind, Note, Source};
use project::{ClipState, FxState, Project, TrackKind, TrackState};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed},
};

fn a_rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

fn de_rgb(c: [u8; 3]) -> u32 {
    (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}

/// Nombre de archivo seguro a partir del nombre de una pista o audio.
fn nombre_archivo(base: &str) -> String {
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

fn estado_fx(f: &Fx) -> FxState {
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
fn fx_de(s: &FxState, sr: u32) -> Option<Arc<Fx>> {
    if es_plugin(&s.kind) {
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
enum Instrumento {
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
fn instrumentos_app(id: &str) -> PathBuf {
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

fn instrumento(id: &str) -> Instrumento {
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

impl Estado {
    /// Escribe en `Audio Files/` los audios que todavía no tienen archivo y devuelve la ruta
    /// relativa de cada uno (por su dirección en memoria).
    fn escribir_audios(&mut self, dir: &Path) -> anyhow::Result<()> {
        std::fs::create_dir_all(dir.join(project::AUDIO_DIR))?;
        let sr = self.motor.sample_rate;
        let bufs: Vec<(Arc<AudioBuf>, String)> = self
            .pistas
            .iter()
            .flat_map(|p| {
                p.clips
                    .iter()
                    // Con curva de tono se guarda el original (el procesado se rehace al abrir).
                    .filter_map(move |c| c.original.as_ref().or(c.buf()).map(|b| (b.clone(), p.nombre.clone())))
            })
            .collect();
        for (b, pista) in bufs {
            let clave = Arc::as_ptr(&b) as usize;
            if self
                .archivos
                .get(&clave)
                .is_some_and(|rel| dir.join(rel).exists())
            {
                continue;
            }
            let base = nombre_archivo(if b.file.is_empty() {
                &pista
            } else {
                Path::new(&b.file)
                    .file_stem()
                    .map_or(b.file.as_str(), |s| s.to_str().unwrap_or("audio"))
            });
            let rel = (1..)
                .map(|n| {
                    if n == 1 {
                        format!("{}/{base}.wav", project::AUDIO_DIR)
                    } else {
                        format!("{}/{base} {n}.wav", project::AUDIO_DIR)
                    }
                })
                .find(|r| !dir.join(r).exists())
                .unwrap_or_default();
            let muestras: Vec<f32> = b.frames.iter().flat_map(|f| [f[0], f[1]]).collect();
            project::write_wav(&dir.join(&rel), sr, 2, 24, &muestras)?;
            self.archivos.insert(clave, rel);
        }
        Ok(())
    }

    /// El proyecto tal como está ahora (escribe antes los audios nuevos en la carpeta).
    fn a_proyecto(&mut self, dir: &Path) -> anyhow::Result<Project> {
        self.escribir_audios(dir)?;
        let sr = self.sr() as f64;
        let s = |f: u64| f as f64 / sr;
        let mut p = self.original.clone().unwrap_or_default();
        p.tracks = self
            .pistas
            .iter()
            .map(|t| {
                let kind = match t.tipo {
                    TipoPista::Instrumento => TrackKind::Midi,
                    TipoPista::Video => TrackKind::Video,
                    // Mono o estéreo según su entrada.
                    TipoPista::Audio => match t.entrada {
                        crate::entradas::EntradaAudio::Mono(_) => TrackKind::AudioMono,
                        _ => TrackKind::AudioStereo,
                    },
                };
                let mut ts = t
                    .original
                    .clone()
                    .unwrap_or_else(|| TrackState::new(t.nombre.clone(), kind, a_rgb(t.color)));
                (ts.name, ts.color, ts.kind) = (t.nombre.clone(), a_rgb(t.color), kind);
                ts.gain = t.params.gain.get();
                ts.pan = t.params.pan.get();
                ts.mute = t.params.mute.load(Relaxed);
                ts.solo = t.params.solo.load(Relaxed);
                ts.monitor = t.params.monitor.load(Relaxed);
                ts.in_gain_db = 20.0 * t.params.in_gain.get().max(1e-6).log10();
                ts.fase_invertida = t.params.invert.load(Relaxed);
                ts.retardo_ms = t.params.retardo.load(Relaxed) as f32 / self.motor.sample_rate as f32 * 1000.0;
                ts.transponer = t.params.transponer.load(Relaxed);
                ts.velocidad = t.params.velocidad.get();
                ts.auto_apagada = t.auto_apagada;
                ts.tono_auto = t.tono_auto.iter().map(|&(f, v)| (s(f), v * 24.0 - 12.0)).collect();
                if t.tipo == TipoPista::Audio {
                    ts.input = t.entrada.a_proyecto().0;
                    ts.sends = t.envios.clone();
                    ts.no_master = t.salida.is_some();
                    ts.salida = t.salida;
                    ts.bus = t.bus;
                }
                ts.teclado = t.teclado.clone().unwrap_or_default();
                ts.height = t.alto;
                ts.vol_auto = t.vol_auto.iter().map(|&(f, v)| (s(f), v)).collect();
                ts.pan_auto = t.pan_auto.iter().map(|&(f, v)| (s(f), v)).collect();
                ts.fx = t.fx.iter().map(|f| estado_fx(f)).collect();
                // Regiones de audio (con su archivo) y MIDI (con sus notas, en segundos desde el origen).
                ts.clips = t
                    .clips
                    .iter()
                    .filter_map(|c| {
                        let base = ClipState {
                            start: s(c.start),
                            offset: s(c.offset),
                            len: s(c.len),
                            fade_in: s(c.fade_in),
                            fade_out: s(c.fade_out),
                            gain_db: 20.0 * c.gain.max(1e-6).log10(),
                            ..Default::default()
                        };
                        if let Some(notas) = c.notes() {
                            return Some(ClipState {
                                notes: notas
                                    .iter()
                                    .map(|n| (s(n.start), s(n.len), n.key, n.vel))
                                    .collect(),
                                notes_extra: if notas.iter().all(|n| n.gain == 100 && n.attack == 0)
                                {
                                    vec![]
                                } else {
                                    notas.iter().map(|n| (n.gain, n.attack)).collect()
                                },
                                ..base
                            });
                        }
                        let file = self
                            .archivos
                            .get(&(Arc::as_ptr(c.original.as_ref().or(c.buf())?) as usize))?
                            .clone();
                        Some(ClipState { file, ..base })
                    })
                    .collect();
                if let Some(id) = &t.libreria {
                    ts.instrument = format!("libreria:{id}");
                }
                // Instrumento de plugin: su clave, sus parámetros y su estado interno.
                if let Some(pl) = &t.plugin {
                    ts.instrument = pl.clave();
                    ts.plugin_params = pl.params.iter().map(|p| p.get()).collect();
                    ts.plugin_estado = estado_plugin(pl);
                }
                if let Some(sy) = &t.synth {
                    ts.synth = sy.params.iter().map(|p| p.get()).collect();
                }
                ts
            })
            .collect();
        p.master_fx = self.master_fx.iter().map(|f| estado_fx(f)).collect();
        p.bpm = bpm();
        p.signature = metrica();
        p.tempo_map = self.mapa_tempo_proyecto();
        p.chords = self.acordes.iter().map(|c| (c.inicio, c.fin, c.nombre.clone())).collect();
        p.sections = self.secciones.iter().map(|c| (c.inicio, c.fin, c.nombre.clone())).collect();
        p.controles_midi = self.controles_midi.clone();
        p.sample_rate = self.motor.sample_rate;
        p.metronome = self.motor.metronome.load(Relaxed);
        p.looping = self.motor.looping.load(Relaxed);
        p.loop_secs = (
            s(self.motor.loop_start.load(Relaxed)),
            s(self.motor.loop_end.load(Relaxed)),
        );
        let mut meta = self.meta.clone();
        if meta.title.is_empty() {
            meta.title = dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
        }
        if meta.created_at.is_empty() {
            (meta.created_by, meta.created_at) = (proyecto::autor(), proyecto::ahora());
        }
        meta.saved_at = proyecto::ahora();
        p.meta = meta;
        Ok(p)
    }

    /// Guarda la canción en `dir` (con copia de seguridad de la versión anterior) y la pone en recientes.
    pub fn guardar(&mut self, dir: &Path) -> anyhow::Result<()> {
        let p = self.a_proyecto(dir)?;
        p.save(dir)?;
        self.meta = p.meta.clone();
        self.original = Some(p);
        self.dir = Some(dir.to_path_buf());
        proyecto::agregar_reciente(dir);
        self.guardado = self.cambios;
        Ok(())
    }

    /// Abre la canción de `dir`: reemplaza todo lo abierto. Devuelve las librerías a cargar
    /// (parámetros de su pista, nombre y .sfz) y los avisos de lo que no se pudo abrir.
    pub fn abrir(
        &mut self,
        dir: &Path,
    ) -> anyhow::Result<(Vec<(Arc<engine::Params>, String, Carga)>, Vec<String>)> {
        let p = Project::load(dir)?;
        let sr = self.motor.sample_rate;
        let frames = |secs: f64| (secs.max(0.0) * sr as f64) as u64;
        self.vaciar();
        let mut avisos = Vec::new();
        let mut cargados: HashMap<String, Arc<AudioBuf>> = HashMap::new();
        let mut librerias_a_cargar = Vec::new();
        for (i, ts) in p.tracks.iter().enumerate() {
            let tipo = match ts.kind {
                TrackKind::Midi => TipoPista::Instrumento,
                TrackKind::Video => TipoPista::Video,
                _ => TipoPista::Audio,
            };
            let mut clips = Vec::new();
            // Regiones MIDI: notas en segundos desde el origen de la región.
            for c in ts.clips.iter().filter(|c| {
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
                    ..Clip::new(Source::Midi(Arc::new(notas)), frames(c.start), largo.max(1))
                });
            }
            for c in ts.clips.iter().filter(|c| !c.file.is_empty()) {
                let buf = match cargados.get(&c.file) {
                    Some(b) => b.clone(),
                    None => match engine::decode(&dir.join(&c.file), sr) {
                        Ok(f) => {
                            let b = AudioBuf::new(c.file.clone(), f);
                            self.archivos
                                .insert(Arc::as_ptr(&b) as usize, c.file.clone());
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
                    ..Clip::audio(buf, 0)
                });
            }
            let color = if ts.color == [0, 0, 0] {
                COLORES[i % COLORES.len()]
            } else {
                de_rgb(ts.color)
            };
            let mut pista = Pista::nueva(ts.name.clone(), color, tipo, clips);
            pista.params.gain.set(ts.gain);
            pista.params.pan.set(ts.pan);
            pista.params.mute.store(ts.mute, Relaxed);
            pista.params.solo.store(ts.solo, Relaxed);
            pista.params.monitor.store(ts.monitor, Relaxed);
            pista.params.in_gain.set(10f32.powf(ts.in_gain_db.clamp(-24.0, 24.0) / 20.0));
            pista.params.invert.store(ts.fase_invertida, Relaxed);
            pista.params.retardo.store((ts.retardo_ms / 1000.0 * self.motor.sample_rate as f32) as i64, Relaxed);
            pista.params.transponer.store(ts.transponer.clamp(-48, 48), Relaxed);
            pista.params.velocidad.set(ts.velocidad.clamp(-100.0, 100.0));
            pista.auto_apagada = ts.auto_apagada;
            pista.tono_auto = ts.tono_auto.iter().map(|&(t, st)| ((t * self.motor.sample_rate as f64) as u64, ((st + 12.0) / 24.0).clamp(0.0, 1.0))).collect();
            // Entrada de la interfaz (mono o par estéreo) y teclado MIDI de la pista.
            pista.entrada = crate::entradas::EntradaAudio::de_proyecto(ts.input, ts.kind != TrackKind::AudioMono);
            pista.teclado = (!ts.teclado.is_empty()).then(|| ts.teclado.clone());
            pista.envios = ts.sends.clone();
            pista.salida = ts.salida;
            pista.bus = ts.bus;
            // 76 era el alto por defecto de antes: esas pistas pasan al de ahora.
            pista.alto = if ts.height > 0.0 && (ts.height - 76.0).abs() > 0.5 {
                ts.height.clamp(crate::ALTO_MIN, crate::ALTO_MAX)
            } else {
                ALTO_PISTA
            };
            pista.fx = ts
                .fx
                .iter()
                .filter_map(|f| {
                    let r = fx_de(f, sr);
                    if r.is_none() && es_plugin(&f.kind) {
                        avisos.push(format!("{}: el plugin «{}» no está instalado en esta computadora (se quitó de la cadena)", ts.name, nombre_plugin(&f.kind)));
                    }
                    r
                })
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
                        librerias_a_cargar.push((
                            pista.params.clone(),
                            ts.name.clone(),
                            Carga::Sfz(sfz),
                        ));
                    }
                    Instrumento::Instalar(e) => librerias_a_cargar.push((
                        pista.params.clone(),
                        ts.name.clone(),
                        Carga::Clasico(e),
                    )),
                    Instrumento::Plugin(clave) => match Fx::desde_clave(&clave, sr) {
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
            self.insertar_pista(pista);
        }
        self.master_fx = p
            .master_fx
            .iter()
            .filter_map(|f| {
                let r = fx_de(f, sr);
                if r.is_none() && es_plugin(&f.kind) {
                    avisos.push(format!("Master: el plugin «{}» no está instalado en esta computadora (se quitó de la cadena)", nombre_plugin(&f.kind)));
                }
                r
            })
            .collect();
        // Tempo y métrica de la canción (los que la interfaz no conoce quedan en 4/4).
        fijar_bpm(if p.bpm > 0.0 { p.bpm } else { 120.0 });
        METRICA.store(
            METRICAS.iter().position(|&m| m == p.signature).unwrap_or(2),
            Relaxed,
        );
        self.motor.bpm.set(bpm());
        self.cargar_tempo(&p.tempo_map);
        self.acordes = p.chords.iter().map(|(a, b, n)| crate::globales::Acorde { inicio: *a, fin: *b, nombre: n.clone() }).collect();
        self.secciones = p.sections.iter().map(|(a, b, n)| crate::secciones::Seccion { inicio: *a, fin: *b, nombre: n.clone() }).collect();
        // Controles MIDI: solo los de esta interfaz («vol:», «pan:», «fx:»).
        self.controles_midi = p.controles_midi.iter().filter(|(_, d)| d.starts_with("vol:") || d.starts_with("pan:") || d.starts_with("fx:")).cloned().collect();
        self.tomar_controles();
        self.globales_version += 1;
        self.aplicar_tempo();
        self.motor.beats.store(metrica().0, Relaxed);
        self.motor.unit.store(metrica().1, Relaxed);
        self.motor.metronome.store(p.metronome, Relaxed);
        let (a, b) = p.loop_secs;
        if b > a {
            self.motor.loop_start.store(frames(a), Relaxed);
            self.motor.loop_end.store(frames(b), Relaxed);
        }
        self.motor.looping.store(p.looping && b > a, Relaxed);
        self.meta = p.meta.clone();
        self.original = Some(p);
        self.dir = Some(dir.to_path_buf());
        self.refrescar_canales();
        self.reconstruir_grafo();
        proyecto::agregar_reciente(dir);
        self.guardado = self.cambios;
        Ok((librerias_a_cargar, avisos))
    }

    /// Título para la ventana: el de la canción o el nombre de su carpeta.
    pub fn titulo(&self) -> String {
        if !self.meta.title.is_empty() {
            return self.meta.title.clone();
        }
        self.dir
            .as_ref()
            .and_then(|d| d.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Canción sin guardar".into())
    }
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn nombres_de_archivo_seguros() {
        assert_eq!(super::nombre_archivo("Voz / principal"), "Voz _ principal");
        assert_eq!(super::nombre_archivo("..."), "audio");
        assert_eq!(super::nombre_archivo("Bajo"), "Bajo");
    }
}
