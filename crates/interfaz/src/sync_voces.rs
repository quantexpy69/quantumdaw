//! QUANTUM Sync: ventana para igualar voces dobladas y coros a una voz guía (ver
//! `engine::igualar`). Se elige la guía y las pistas a igualar; cada región de audio de esas pistas se
//! compara con lo que canta la guía en el mismo lugar y se reemplaza por la versión igualada (se
//! deshace con Ctrl+Z).
use crate::{Estado, PistaSync, Ventana};
use engine::{AudioBuf, Clip, Source, igualar};
use slint::{ModelRc, SharedString, VecModel};
use std::sync::{atomic::Ordering::Relaxed, mpsc};

pub enum Aviso {
    Progreso(String),
    Listo { regiones: Vec<(usize, u64, u64, Vec<[f32; 2]>)>, grafica: Grafica, resumen: String },
    Error(String),
}

/// Lo que se dibuja de la primera región igualada.
#[derive(Default, Clone)]
pub struct Grafica {
    pub guia: String,
    pub antes: String,
    pub despues: String,
    pub tono_guia: String,
    pub tono_doble: String,
    pub color: (u8, u8, u8),
}

/// Envolvente (dB cada 10 ms, −60..0) como trazo en 1000 × 100.
pub fn trazo_env(v: &[f32], relleno: bool) -> String {
    if v.is_empty() {
        return String::new();
    }
    let x = |k: usize| k as f32 * 1000.0 / v.len().max(1) as f32;
    let y = |d: f32| ((-d.max(-60.0)) / 60.0 * 100.0).clamp(0.0, 100.0);
    let mut t = String::with_capacity(v.len() * 14);
    if relleno {
        t.push_str("M 0 100 ");
    }
    for (k, d) in v.iter().enumerate() {
        t.push_str(&format!("{} {:.1} {:.1} ", if k == 0 && !relleno { "M" } else { "L" }, x(k), y(*d)));
    }
    if relleno {
        t.push_str(&format!("L {:.1} 100 Z", x(v.len())));
    }
    t
}

/// Curva de tono (MIDI) entre `lo` y `hi`, cortada donde no hay voz, en 1000 × 100.
pub fn trazo_tono(v: &[Option<f32>], lo: f32, hi: f32) -> String {
    let mut t = String::new();
    let mut dentro = false;
    for (k, m) in v.iter().enumerate() {
        match m {
            Some(m) => {
                let (x, y) = (k as f32 * 1000.0 / v.len().max(1) as f32, (hi - m) / (hi - lo).max(1.0) * 100.0);
                t.push_str(&format!("{} {x:.1} {y:.1} ", if dentro { "L" } else { "M" }));
                dentro = true;
            }
            None => dentro = false,
        }
    }
    t
}

impl Estado {
    /// Lo que canta la pista `i` entre `desde` y `desde + largo` (frames del timeline).
    fn audio_de_pista(&self, i: usize, desde: u64, largo: u64) -> Vec<[f32; 2]> {
        let mut out = vec![[0f32; 2]; largo as usize];
        let Some(p) = self.pistas.get(i) else { return out };
        for c in &p.clips {
            let Some(b) = c.buf() else { continue };
            let (a, z) = (c.start.max(desde), (c.start + c.len).min(desde + largo));
            for t in a..z {
                let k = (c.offset + (t - c.start)) as usize;
                if let (Some(s), Some(o)) = (b.frames.get(k), out.get_mut((t - desde) as usize)) {
                    o[0] += s[0] * c.gain;
                    o[1] += s[1] * c.gain;
                }
            }
        }
        out
    }

    /// Abre la ventana: la guía es la pista elegida (o la primera con audio).
    pub fn abrir_sync(&mut self, w: &Ventana) {
        let con_audio = |p: &crate::Pista| p.clips.iter().any(|c| c.buf().is_some());
        let elegida = usize::try_from(self.elegido).ok().filter(|&i| self.pistas.get(i).is_some_and(con_audio));
        if self.sync_guia.is_none_or(|g| g >= self.pistas.len()) {
            self.sync_guia = elegida.or_else(|| self.pistas.iter().position(con_audio));
        }
        self.sync_marcadas.resize(self.pistas.len(), false);
        self.vista_sync(w);
        w.invoke_mostrar_sync();
    }

    pub fn vista_sync(&self, w: &Ventana) {
        let filas: Vec<PistaSync> = self
            .pistas
            .iter()
            .enumerate()
            .map(|(k, p)| {
                let regiones = p.clips.iter().filter(|c| c.buf().is_some()).count();
                PistaSync {
                    nombre: p.nombre.clone().into(),
                    color: slint::Color::from_argb_encoded(0xff00_0000 | p.color),
                    guia: self.sync_guia == Some(k),
                    marcada: self.sync_marcadas.get(k).copied().unwrap_or(false) && self.sync_guia != Some(k),
                    detalle: if regiones == 0 { "sin audio".into() } else { format!("{regiones} región(es)") }.into(),
                    audio: regiones > 0,
                }
            })
            .collect();
        w.set_sync_pistas(ModelRc::new(VecModel::from(filas)));
        let a = self.sync_ajustes;
        w.set_sync_tiempo(a.tiempo);
        w.set_sync_tono(a.tono);
        w.set_sync_volumen(a.volumen);
        w.set_sync_margen(a.margen_ms);
    }

    /// Acciones de la ventana: «guia», «marcar» (pista k), «tiempo», «tono», «volumen», «margen»
    /// (valor v), «igualar».
    pub fn sync_accion(&mut self, w: &Ventana, id: &str, k: i32, v: f32) {
        let k = usize::try_from(k).ok();
        match id {
            "guia" => {
                self.sync_guia = k;
                if let Some(m) = k.and_then(|k| self.sync_marcadas.get_mut(k)) {
                    *m = false;
                }
            }
            "marcar" => {
                if let Some(m) = k.and_then(|k| self.sync_marcadas.get_mut(k)) {
                    *m = !*m;
                }
            }
            "tiempo" => self.sync_ajustes.tiempo = v.clamp(0.0, 1.0),
            "tono" => self.sync_ajustes.tono = v.clamp(0.0, 1.0),
            "volumen" => self.sync_ajustes.volumen = v.clamp(0.0, 1.0),
            "margen" => self.sync_ajustes.margen_ms = v.clamp(20.0, 300.0),
            "igualar" => return self.sync_igualar(w),
            _ => return,
        }
        self.vista_sync(w);
    }

    /// Iguala, en otro hilo, cada región de audio de las pistas marcadas con la guía.
    fn sync_igualar(&mut self, w: &Ventana) {
        let Some(g) = self.sync_guia else {
            w.set_sync_estado("Elige la voz guía".into());
            return;
        };
        let mut trabajos = Vec::new();
        for (i, p) in self.pistas.iter().enumerate() {
            if i == g || !self.sync_marcadas.get(i).copied().unwrap_or(false) {
                continue;
            }
            for c in &p.clips {
                // Las regiones con curva de tono se rehacen solas desde su original: se dejan.
                let Some(b) = c.buf() else { continue };
                if c.original.is_some() {
                    continue;
                }
                let (a, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
                trabajos.push((i, c.start, c.len, b.frames[a..z].to_vec(), self.audio_de_pista(g, c.start, c.len), p.color));
            }
        }
        if trabajos.is_empty() {
            w.set_sync_estado("Marca las pistas a igualar (con regiones de audio)".into());
            return;
        }
        let (enviar, sr, aj) = (self.sync_tx.clone(), self.motor.sample_rate as f32, self.sync_ajustes);
        self.motor.playing.store(false, Relaxed);
        w.set_sync_ocupado(true);
        w.set_sync_estado(format!("Igualando {} región(es)…", trabajos.len()).into());
        std::thread::spawn(move || {
            let total = trabajos.len();
            let mut regiones = Vec::new();
            let mut grafica = Grafica::default();
            let (mut antes, mut despues, mut c_antes, mut c_despues) = (0f32, 0f32, 0f32, 0f32);
            for (n, (i, inicio, largo, doble, guia, color)) in trabajos.into_iter().enumerate() {
                let _ = enviar.send(Aviso::Progreso(format!("Igualando región {} de {total}…", n + 1)));
                if guia.iter().all(|s| s[0] == 0.0 && s[1] == 0.0) {
                    continue;
                }
                let r = igualar::igualar(&guia, &doble, sr, &aj);
                (antes, despues) = (antes + r.desfase_antes_ms, despues + r.desfase_despues_ms);
                (c_antes, c_despues) = (c_antes + r.tono_antes, c_despues + r.tono_despues);
                if grafica.guia.is_empty() {
                    let tonos: Vec<f32> = r.tono_guia.iter().chain(&r.tono_doble).flatten().copied().collect();
                    let (lo, hi) = tonos.iter().fold((f32::MAX, f32::MIN), |(l, h), t| (l.min(*t), h.max(*t)));
                    let (lo, hi) = if tonos.is_empty() { (48.0, 72.0) } else { (lo - 1.0, hi + 1.0) };
                    let (r8, g8, b8) = ((color >> 16) as u8, (color >> 8) as u8, color as u8);
                    grafica = Grafica {
                        guia: trazo_env(&r.env_guia, false),
                        antes: trazo_env(&r.env_antes, false),
                        despues: trazo_env(&r.env_despues, true),
                        tono_guia: trazo_tono(&r.tono_guia, lo, hi),
                        tono_doble: trazo_tono(&r.tono_doble, lo, hi),
                        color: (r8, g8, b8),
                    };
                }
                regiones.push((i, inicio, largo, r.audio));
            }
            if regiones.is_empty() {
                let _ = enviar.send(Aviso::Error("La guía no canta donde están las regiones marcadas".into()));
                return;
            }
            let m = regiones.len() as f32;
            let resumen = format!(
                "{} región(es) igualada(s) · tiempo {:.0} → {:.0} ms · afinación {:.0} → {:.0} centésimas",
                regiones.len(),
                antes / m,
                despues / m,
                c_antes / m,
                c_despues / m
            );
            let _ = enviar.send(Aviso::Listo { regiones, grafica, resumen });
        });
    }

    /// Lo que llega del hilo: avance o regiones listas (se reemplazan de una vez, un solo Ctrl+Z).
    pub fn revisar_sync(&mut self, w: &Ventana) {
        while let Ok(a) = self.sync_rx.try_recv() {
            match a {
                Aviso::Progreso(t) => w.set_sync_estado(t.into()),
                Aviso::Error(t) => {
                    w.set_sync_ocupado(false);
                    w.set_sync_estado(t.into());
                }
                Aviso::Listo { regiones, grafica, resumen } => {
                    w.set_sync_ocupado(false);
                    self.paso();
                    for (i, inicio, largo, audio) in regiones {
                        let Some(p) = self.pistas.get_mut(i) else { continue };
                        let Some(j) = p.clips.iter().position(|c| c.start == inicio && c.len == largo && c.buf().is_some()) else { continue };
                        let c = &mut p.clips[j];
                        let nombre = c.buf().map(|b| std::path::Path::new(&b.file).file_stem().map_or(b.file.clone(), |s| s.to_string_lossy().to_string())).unwrap_or_default();
                        *c = Clip { src: Source::Audio(AudioBuf::new(format!("{nombre} igualada"), audio)), offset: 0, ganancia: None, ..c.clone() };
                        self.ondas_region.push((i, j));
                    }
                    self.grafo_pendiente = true;
                    let (r, g, b) = grafica.color;
                    w.set_sync_grafica_guia(grafica.guia.into());
                    w.set_sync_grafica_antes(grafica.antes.into());
                    w.set_sync_grafica_despues(grafica.despues.into());
                    w.set_sync_tono_guia(grafica.tono_guia.into());
                    w.set_sync_tono_doble(grafica.tono_doble.into());
                    w.set_sync_color(slint::Color::from_rgb_u8(r, g, b));
                    w.set_sync_estado(SharedString::from(format!("{resumen} · Ctrl+Z deshace")));
                    w.set_estado(resumen.into());
                }
            }
        }
    }
}

pub fn canal() -> (mpsc::Sender<Aviso>, mpsc::Receiver<Aviso>) {
    mpsc::channel()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn trazos() {
        assert!(trazo_env(&[-60.0, -10.0, 0.0], true).starts_with("M 0 100 L 0.0 100.0"));
        assert_eq!(trazo_tono(&[Some(60.0), None, Some(62.0)], 60.0, 62.0), "M 0.0 100.0 M 666.7 0.0 ");
    }
}
