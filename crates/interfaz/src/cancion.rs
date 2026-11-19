//! Guardar y abrir canciones en el formato de `crates/project` (el mismo de la app actual).
//!
//! Al guardar se parte del proyecto original (si la canción se abrió de disco) y se reemplaza solo
//! lo que esta interfaz maneja; así no se pierde lo que todavía no edita (regiones MIDI, partitura,
//! acordes, marcas, envíos…).
use crate::{
    Estado, METRICA, METRICAS, TipoPista, bpm, fijar_bpm, metrica, proyecto,
};
pub use nucleo::cancion::*;
use engine::AudioBuf;
use project::{ClipState, Project, TrackKind, TrackState};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, atomic::Ordering::Relaxed},
};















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
            let pista = nucleo::cancion::pista_de(i, ts, dir, sr, &mut cargados, &mut self.archivos, &mut avisos, &mut librerias_a_cargar);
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
