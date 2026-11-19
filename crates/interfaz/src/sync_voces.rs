//! QUANTUM Sync: ventana para igualar voces dobladas y coros a una voz guía (ver
//! `engine::igualar`). Se elige la guía y las pistas a igualar; cada región de audio de esas pistas se
//! compara con lo que canta la guía en el mismo lugar y se reemplaza por la versión igualada (se
//! deshace con Ctrl+Z).
use crate::{Estado, PistaSync, Ventana, VentanaSync};
use slint::ComponentHandle;
use engine::{AudioBuf, Clip, Source, igualar};
use slint::{ModelRc, SharedString, VecModel};
use std::sync::{atomic::Ordering::Relaxed, mpsc};

/// Una región igualada: pista, inicio y largo (frames), el audio nuevo y las curvas de tono (cada
/// 10 ms) de la guía y del doble igualado.
pub type Region = (usize, u64, u64, Vec<[f32; 2]>, Vec<Option<f32>>, Vec<Option<f32>>);

pub enum Aviso {
    Progreso(String),
    Listo { regiones: Vec<Region>, resumen: String },
    Error(String),
}

/// Lo que se ve en la ventana: la primera región de la pista que se mira, la guía en el mismo lugar
/// y, después de igualar, el resultado (en mono, para dibujar).
pub struct Vista {
    pub pista: usize,
    pub inicio: u64,
    pub guia: Vec<f32>,
    pub antes: Vec<f32>,
    pub despues: Option<Vec<f32>>,
    pub tono_guia: Vec<Option<f32>>,
    pub tono_doble: Vec<Option<f32>>,
}

fn mono(a: &[[f32; 2]]) -> Vec<f32> {
    a.iter().map(|s| (s[0] + s[1]) * 0.5).collect()
}

/// Forma de onda de `x` (mínimo y máximo por columna, normalizada a `pico`) en 1000 × 100.
pub fn trazo_onda(x: &[f32], pico: f32) -> String {
    if x.is_empty() {
        return String::new();
    }
    const COLUMNAS: usize = 700;
    let paso = x.len().div_ceil(COLUMNAS).max(1);
    let escala = 46.0 / pico.max(1e-4);
    let columnas: Vec<(f32, f32)> = x.chunks(paso).map(|c| c.iter().fold((0f32, 0f32), |(lo, hi), v| (lo.min(*v), hi.max(*v)))).collect();
    let ancho = 1000.0 / columnas.len() as f32;
    let mut t = String::with_capacity(columnas.len() * 26);
    for (k, (_, hi)) in columnas.iter().enumerate() {
        t.push_str(&format!("{} {:.1} {:.1} ", if k == 0 { "M" } else { "L" }, k as f32 * ancho, 50.0 - (hi * escala).max(0.4)));
    }
    for (k, (lo, _)) in columnas.iter().enumerate().rev() {
        t.push_str(&format!("L {:.1} {:.1} ", k as f32 * ancho, 50.0 - (lo * escala).min(-0.4)));
    }
    t.push('Z');
    t
}

/// Pone `parte` dentro de `completo` desde `desde`, con fundidos cruzados de 10 ms en los bordes
/// (donde la parte no toca el borde de la región), así no se oye el corte.
pub fn empalmar(completo: &[[f32; 2]], desde: usize, parte: &[[f32; 2]], sr: f32) -> Vec<[f32; 2]> {
    let mut out = completo.to_vec();
    let n = parte.len().min(out.len().saturating_sub(desde));
    let f = ((0.01 * sr) as usize).max(1).min(n / 2);
    for k in 0..n {
        let mut w = 1.0f32;
        if desde > 0 && k < f {
            w = k as f32 / f as f32;
        }
        if desde + n < out.len() && k >= n - f {
            w = w.min((n - k) as f32 / f as f32);
        }
        let (o, p) = (&mut out[desde + k], parte[k]);
        o[0] = o[0] * (1.0 - w) + p[0] * w;
        o[1] = o[1] * (1.0 - w) + p[1] * w;
    }
    out
}

fn tiempo(s: f32) -> String {
    format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0)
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

    /// Tramo a igualar (frames del timeline): `None` es toda la pista; si no, la parte marcada en la
    /// onda o el loop del arreglo.
    fn sync_rango(&self) -> Option<(u64, u64)> {
        match self.sync_alcance {
            // La marca guarda dónde se empezó a arrastrar y dónde va: puede ir hacia atrás.
            1 => self.sync_marca.map(|(a, b)| (a.min(b), a.max(b))).filter(|(a, b)| b > a),
            2 => {
                let (a, b) = (self.motor.loop_start.load(Relaxed), self.motor.loop_end.load(Relaxed));
                (b > a).then_some((a, b))
            }
            _ => None,
        }
    }

    /// Frame del timeline en la fracción `f` (0..1) de lo que se ve de la onda.
    fn sync_frame_en(&self, f: f32) -> Option<u64> {
        let v = self.sync_vista.as_ref()?;
        let n = v.guia.len().max(v.antes.len()) as f32;
        let (a, b) = self.sync_zoom;
        Some(v.inicio + ((a + (b - a) * f.clamp(0.0, 1.0)) * n) as u64)
    }

    /// Muestra (índice en las ondas de la vista) en la fracción `f` de lo visible.
    fn sync_indice_en(&self, f: f32) -> usize {
        let Some(v) = &self.sync_vista else { return 0 };
        let n = v.guia.len().max(v.antes.len()) as f32;
        let (a, b) = self.sync_zoom;
        ((a + (b - a) * f.clamp(0.0, 1.0)) * n) as usize
    }

    /// Escucha el carril `k` (1 guía, 2 antes, 3 igualado) desde `desde`, por la previsualización
    /// del motor (no mueve el transporte); con «con la guía», la guía suena de fondo.
    fn sync_escuchar(&mut self, w: &Ventana, k: i32, desde: usize) {
        let Some(v) = &self.sync_vista else { return };
        let carril = match k {
            1 => Some(&v.guia),
            2 => Some(&v.antes),
            3 => v.despues.as_ref(),
            _ => None,
        };
        let Some(carril) = carril.filter(|c| desde < c.len()) else {
            w.set_estado(if k == 3 { "Primero iguala para escuchar el resultado" } else { "No hay audio para escuchar" }.into());
            return;
        };
        let guia = (self.sync_con_guia && k != 1).then_some(&v.guia);
        let audio: Vec<[f32; 2]> = (desde..carril.len())
            .map(|i| {
                let s = carril[i] + guia.and_then(|g| g.get(i)).map_or(0.0, |g| g * 0.6);
                [s, s]
            })
            .collect();
        self.motor.playing.store(false, Relaxed);
        self.motor.master_sonando.store(false, Relaxed);
        self.motor.preview_loop.store(false, Relaxed);
        self.motor.preview_pos.store(0, Relaxed);
        self.motor.preview.store(Some(std::sync::Arc::new(audio)));
        (self.sync_escucha, self.sync_escucha_inicio) = (k, desde);
        if let Some(vs) = &self.sync_win {
            vs.set_sync_escucha(k);
        }
    }

    pub fn sync_parar_escucha(&mut self, _w: &Ventana) {
        if self.sync_escucha > 0 {
            self.motor.preview.store(None);
        }
        self.sync_escucha = 0;
        if let Some(vs) = &self.sync_win {
            vs.set_sync_escucha(0);
            vs.set_sync_cursor(-1.0);
        }
    }

    /// En el temporizador: el cursor de la escucha sobre las ondas; al terminar, se apaga.
    pub fn sync_vivo(&mut self, w: &Ventana) {
        if self.sync_escucha == 0 {
            return;
        }
        let largo = self.motor.preview.load().as_ref().map_or(0, |p| p.len());
        let pos = self.motor.preview_pos.load(Relaxed) as usize;
        if largo == 0 || pos >= largo {
            self.sync_parar_escucha(w);
            return;
        }
        let Some(v) = &self.sync_vista else { return };
        let n = v.guia.len().max(v.antes.len()).max(1) as f32;
        let (a, b) = self.sync_zoom;
        let f = (((self.sync_escucha_inicio + pos) as f32 / n) - a) / (b - a);
        if let Some(vs) = &self.sync_win {
            vs.set_sync_cursor(if (0.0..=1.0).contains(&f) { f } else { -1.0 });
        }
    }

    /// Abre la ventana: la guía es la pista elegida (o la primera con audio).
    pub fn abrir_sync(&mut self, w: &Ventana) {
        let Some(vs) = self.sync_win.as_ref().map(|v| v.clone_strong()) else { return };
        let con_audio = |p: &crate::Pista| p.clips.iter().any(|c| c.buf().is_some());
        let elegida = usize::try_from(self.elegido).ok().filter(|&i| self.pistas.get(i).is_some_and(con_audio));
        if self.sync_guia.is_none_or(|g| g >= self.pistas.len()) {
            self.sync_guia = elegida.or_else(|| self.pistas.iter().position(con_audio));
        }
        self.sync_marcadas.resize(self.pistas.len(), false);
        self.sync_preparar_vista();
        self.vista_sync(w);
        self.sync_dibujar(w);
        let _ = vs.show();
    }

    pub fn vista_sync(&self, _w: &Ventana) {
        let Some(vs) = self.sync_win.as_ref().map(|v| v.clone_strong()) else { return };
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
                    viendo: self.sync_vista.as_ref().is_some_and(|v| v.pista == k),
                }
            })
            .collect();
        vs.set_sync_pistas(ModelRc::new(VecModel::from(filas)));
        let a = self.sync_ajustes;
        vs.set_sync_tiempo(a.tiempo);
        vs.set_sync_tono(a.tono);
        vs.set_sync_volumen(a.volumen);
        vs.set_sync_margen(a.margen_ms);
    }

    /// Acciones de la ventana: «guia», «marcar» (pista k), «tiempo», «tono», «volumen», «margen»
    /// (valor v), «igualar».
    pub fn sync_accion(&mut self, w: &Ventana, id: &str, k: i32, v: f32) {
        let Some(vs) = self.sync_win.as_ref().map(|v| v.clone_strong()) else { return };
        let k = usize::try_from(k).ok();
        match id {
            "guia" | "marcar" | "ver" => {
                let Some(k) = k else { return };
                match id {
                    "guia" => {
                        self.sync_guia = Some(k);
                        if let Some(m) = self.sync_marcadas.get_mut(k) {
                            *m = false;
                        }
                    }
                    "marcar" => {
                        if let Some(m) = self.sync_marcadas.get_mut(k) {
                            *m = !*m;
                            if *m {
                                self.sync_ver = Some(k);
                            }
                        }
                    }
                    _ => self.sync_ver = Some(k),
                }
                self.sync_preparar_vista();
                self.vista_sync(w);
                self.sync_dibujar(w);
                return;
            }
            // Zoom con la rueda (k: 1 acerca, −1 aleja; v: dónde está el mouse, 0..1) y arrastre (v:
            // cuánto se movió, en fracción del ancho visible).
            // Escuchar un carril (k: 1 guía, 2 antes, 3 igualado) desde lo que se ve; otra vez: parar.
            "escuchar" => {
                let k = k.unwrap_or(0) as i32;
                if k == self.sync_escucha || k == 0 {
                    self.sync_parar_escucha(w);
                } else {
                    let desde = self.sync_indice_en(0.0);
                    self.sync_escuchar(w, k, desde);
                }
                return;
            }
            // Doble clic en las ondas: escuchar desde ahí (lo que suena, o el igualado si lo hay).
            "escuchar-desde" => {
                let k = match k.unwrap_or(0) as i32 {
                    0 if self.sync_vista.as_ref().is_some_and(|v| v.despues.is_some()) => 3,
                    0 => 2,
                    k => k,
                };
                let desde = self.sync_indice_en(v);
                self.sync_escuchar(w, k, desde);
                return;
            }
            "con-guia" => {
                self.sync_con_guia = !self.sync_con_guia;
                vs.set_sync_con_guia(self.sync_con_guia);
                if self.sync_escucha > 0 {
                    let (k, desde) = (self.sync_escucha, self.sync_escucha_inicio + self.motor.preview_pos.load(Relaxed) as usize);
                    self.sync_escuchar(w, k, desde);
                }
                return;
            }
            // Alcance: 0 toda la pista, 1 la parte marcada, 2 el loop.
            "alcance" => {
                self.sync_alcance = k.unwrap_or(0).min(2) as i32;
                if self.sync_alcance == 1 && self.sync_marca.is_none() {
                    vs.set_sync_estado("Marca la parte con Mayús + arrastrar sobre la onda".into());
                }
                if self.sync_alcance == 2 && self.sync_rango().is_none() {
                    vs.set_sync_estado("No hay un loop marcado en el arreglo".into());
                }
                self.sync_dibujar(w);
                return;
            }
            // Mayús + arrastrar en la onda: dónde empieza y dónde termina la parte.
            "marca-ini" | "marca-fin" => {
                let Some(f) = self.sync_frame_en(v) else { return };
                self.sync_marca = Some(match (id, self.sync_marca) {
                    ("marca-fin", Some((a, _))) => (a, f),
                    _ => (f, f),
                });
                if id == "marca-fin" {
                    self.sync_alcance = 1;
                }
                self.sync_dibujar(w);
                return;
            }
            "zoom" => {
                let (a, b) = self.sync_zoom;
                let (ancho, centro) = (b - a, a + (b - a) * v.clamp(0.0, 1.0));
                let nuevo = (ancho * if k == Some(1) { 0.7 } else { 1.0 / 0.7 }).clamp(0.01, 1.0);
                let a = (centro - (centro - a) * nuevo / ancho).clamp(0.0, 1.0 - nuevo);
                self.sync_zoom = (a, a + nuevo);
                self.sync_dibujar(w);
                return;
            }
            "mover" => {
                let (a, b) = self.sync_zoom;
                let d = -v * (b - a);
                let a2 = (a + d).clamp(0.0, 1.0 - (b - a));
                self.sync_zoom = (a2, a2 + (b - a));
                self.sync_dibujar(w);
                return;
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

    /// Arma la vista: la pista que se mira (la elegida para ver si sigue marcada, si no la primera
    /// marcada), su primera región y lo que canta la guía en ese lugar.
    pub fn sync_preparar_vista(&mut self) {
        self.sync_zoom = (0.0, 1.0);
        let marcada = |k: usize| self.sync_marcadas.get(k).copied().unwrap_or(false) && self.sync_guia != Some(k);
        let ver = self.sync_ver.filter(|&k| marcada(k)).or_else(|| (0..self.pistas.len()).find(|&k| marcada(k)));
        self.sync_ver = ver;
        let (Some(g), Some(v)) = (self.sync_guia, ver) else {
            // Sin pista a igualar: solo la guía (su primera región).
            self.sync_vista = self.sync_guia.and_then(|g| {
                let c = self.pistas.get(g)?.clips.iter().find(|c| c.buf().is_some())?;
                Some(Vista { pista: g, inicio: c.start, guia: mono(&self.audio_de_pista(g, c.start, c.len)), antes: vec![], despues: None, tono_guia: vec![], tono_doble: vec![] })
            });
            return;
        };
        self.sync_vista = self.pistas[v].clips.iter().find(|c| c.buf().is_some()).map(|c| {
            let b = c.buf().expect("audio");
            let (a, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
            Vista { pista: v, inicio: c.start, guia: mono(&self.audio_de_pista(g, c.start, c.len)), antes: mono(&b.frames[a..z]), despues: None, tono_guia: vec![], tono_doble: vec![] }
        });
    }

    /// Dibuja las ondas (guía, doble antes y después) y el tono en la parte visible.
    pub fn sync_dibujar(&self, _w: &Ventana) {
        let Some(vs) = self.sync_win.as_ref().map(|v| v.clone_strong()) else { return };
        let Some(v) = &self.sync_vista else {
            for f in [VentanaSync::set_sync_onda_guia, VentanaSync::set_sync_onda_antes, VentanaSync::set_sync_onda_despues, VentanaSync::set_sync_tono_guia, VentanaSync::set_sync_tono_doble] {
                f(&vs, SharedString::new());
            }
            vs.set_sync_viendo("Elige la guía y marca una pista para ver sus ondas".into());
            return;
        };
        let (za, zb) = self.sync_zoom;
        let n = v.guia.len().max(v.antes.len()).max(1);
        let (a, b) = ((za * n as f32) as usize, ((zb * n as f32) as usize).max(1));
        let tramo = |x: &[f32]| -> Vec<f32> { x.get(a.min(x.len())..b.min(x.len())).unwrap_or(&[]).to_vec() };
        let pico = |x: &[f32]| x.iter().fold(0f32, |m, s| m.max(s.abs()));
        vs.set_sync_onda_guia(trazo_onda(&tramo(&v.guia), pico(&v.guia)).into());
        vs.set_sync_onda_antes(trazo_onda(&tramo(&v.antes), pico(&v.antes)).into());
        vs.set_sync_onda_despues(v.despues.as_ref().map(|d| trazo_onda(&tramo(d), pico(d))).unwrap_or_default().into());
        // Tono: un valor cada 10 ms.
        let sr = self.motor.sample_rate as f32;
        let corte = |t: &[Option<f32>]| -> Vec<Option<f32>> {
            let (ia, ib) = ((a as f32 / sr * 100.0) as usize, (b as f32 / sr * 100.0) as usize);
            t.get(ia.min(t.len())..ib.min(t.len())).unwrap_or(&[]).to_vec()
        };
        let (tg, td) = (corte(&v.tono_guia), corte(&v.tono_doble));
        let tonos: Vec<f32> = tg.iter().chain(&td).flatten().copied().collect();
        let (lo, hi) = tonos.iter().fold((f32::MAX, f32::MIN), |(l, h), t| (l.min(*t), h.max(*t)));
        vs.set_sync_tono_guia(if tonos.is_empty() { String::new() } else { trazo_tono(&tg, lo - 1.0, hi + 1.0) }.into());
        vs.set_sync_tono_doble(if tonos.is_empty() { String::new() } else { trazo_tono(&td, lo - 1.0, hi + 1.0) }.into());
        let color = self.pistas.get(v.pista).map_or(0x4f9dff, |p| p.color);
        vs.set_sync_color(crate::color(color));
        let t0 = (v.inicio as usize + a) as f32 / sr;
        let t1 = (v.inicio as usize + b) as f32 / sr;
        let nombre = self.pistas.get(v.pista).map_or(String::new(), |p| p.nombre.clone());
        let zoom = if zb - za < 0.999 { format!(" · zoom ×{:.1}", 1.0 / (zb - za)) } else { String::new() };
        vs.set_sync_viendo(format!("{nombre} · {} – {}{zoom}", tiempo(t0), tiempo(t1)).into());
        // El tramo a igualar, en fracciones de lo visible (−1 si es toda la pista).
        vs.set_sync_alcance(self.sync_alcance);
        let rango = if self.sync_alcance == 0 { None } else { self.sync_rango() };
        let a0 = v.inicio as f32 + a as f32;
        let (fa, fb) = rango.map_or((-1.0, -1.0), |(ra, rb)| ((ra as f32 - a0) / (b - a) as f32, (rb as f32 - a0) / (b - a) as f32));
        vs.set_sync_marca_a(fa);
        vs.set_sync_marca_b(fb);
        vs.set_sync_texto_rango(match rango {
            Some((ra, rb)) if rb > ra => format!("{} – {} ({:.1} s)", tiempo(ra as f32 / sr), tiempo(rb as f32 / sr), (rb - ra) as f32 / sr),
            _ if self.sync_alcance == 1 => "Mayús + arrastrar sobre la onda para marcar".into(),
            _ if self.sync_alcance == 2 => "no hay loop en el arreglo".into(),
            _ => "todas las regiones de las pistas marcadas".into(),
        }.into());
    }

    /// Iguala, en otro hilo, cada región de audio de las pistas marcadas con la guía.
    fn sync_igualar(&mut self, _w: &Ventana) {
        let Some(vs) = self.sync_win.as_ref().map(|v| v.clone_strong()) else { return };
        let Some(g) = self.sync_guia else {
            vs.set_sync_estado("Elige la voz guía".into());
            return;
        };
        let rango = self.sync_rango();
        if self.sync_alcance != 0 && rango.is_none() {
            vs.set_sync_estado(if self.sync_alcance == 1 { "Marca la parte con Mayús + arrastrar sobre la onda" } else { "No hay un loop marcado en el arreglo" }.into());
            return;
        }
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
                // Solo lo que cae en el tramo elegido (al menos 200 ms).
                let (ra, rb) = rango.map_or((c.start, c.start + c.len), |(a, z)| (a.max(c.start), z.min(c.start + c.len)));
                if rb <= ra || ((rb - ra) as f32) < 0.2 * self.motor.sample_rate as f32 {
                    continue;
                }
                let (a, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
                trabajos.push((i, c.start, c.len, b.frames[a..z].to_vec(), (ra - c.start) as usize, self.audio_de_pista(g, ra, rb - ra)));
            }
        }
        if trabajos.is_empty() {
            vs.set_sync_estado(if rango.is_some() { "Las pistas marcadas no tienen audio en esa parte" } else { "Marca las pistas a igualar (con regiones de audio)" }.into());
            return;
        }
        let (enviar, sr, aj) = (self.sync_tx.clone(), self.motor.sample_rate as f32, self.sync_ajustes);
        self.motor.playing.store(false, Relaxed);
        vs.set_sync_ocupado(true);
        vs.set_sync_estado(format!("Igualando {} región(es)…", trabajos.len()).into());
        std::thread::spawn(move || {
            let total = trabajos.len();
            let mut regiones = Vec::new();
            let (mut antes, mut despues, mut c_antes, mut c_despues) = (0f32, 0f32, 0f32, 0f32);
            for (n, (i, inicio, largo, completo, desde, guia)) in trabajos.into_iter().enumerate() {
                let _ = enviar.send(Aviso::Progreso(format!("Igualando región {} de {total}…", n + 1)));
                if guia.iter().all(|s| s[0] == 0.0 && s[1] == 0.0) {
                    continue;
                }
                let hasta = (desde + guia.len()).min(completo.len());
                let r = igualar::igualar(&guia[..hasta - desde], &completo[desde..hasta], sr, &aj);
                (antes, despues) = (antes + r.desfase_antes_ms, despues + r.desfase_despues_ms);
                (c_antes, c_despues) = (c_antes + r.tono_antes, c_despues + r.tono_despues);
                let audio = empalmar(&completo, desde, &r.audio, sr);
                // Las curvas de tono empiezan en la parte: se corren al lugar dentro de la región.
                let previo = (desde as f32 / sr * 100.0) as usize;
                let correr = |t: Vec<Option<f32>>| std::iter::repeat_n(None, previo).chain(t).collect::<Vec<_>>();
                regiones.push((i, inicio, largo, audio, correr(r.tono_guia), correr(r.tono_doble)));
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
            let _ = enviar.send(Aviso::Listo { regiones, resumen });
        });
    }

    /// Lo que llega del hilo: avance o regiones listas (se reemplazan de una vez, un solo Ctrl+Z).
    pub fn revisar_sync(&mut self, w: &Ventana) {
        let Some(vs) = self.sync_win.as_ref().map(|v| v.clone_strong()) else { return };
        while let Ok(a) = self.sync_rx.try_recv() {
            match a {
                Aviso::Progreso(t) => vs.set_sync_estado(t.into()),
                Aviso::Error(t) => {
                    vs.set_sync_ocupado(false);
                    vs.set_sync_estado(t.into());
                }
                Aviso::Listo { regiones, resumen } => {
                    vs.set_sync_ocupado(false);
                    self.paso();
                    for (i, inicio, largo, audio, tono_guia, tono_doble) in regiones {
                        // La región que se mira: su resultado y el tono, para comparar.
                        if let Some(v) = self.sync_vista.as_mut().filter(|v| v.pista == i && v.inicio == inicio) {
                            (v.despues, v.tono_guia, v.tono_doble) = (Some(mono(&audio)), tono_guia, tono_doble);
                        }
                        let Some(p) = self.pistas.get_mut(i) else { continue };
                        let Some(j) = p.clips.iter().position(|c| c.start == inicio && c.len == largo && c.buf().is_some()) else { continue };
                        let c = &mut p.clips[j];
                        let nombre = c.buf().map(|b| std::path::Path::new(&b.file).file_stem().map_or(b.file.clone(), |s| s.to_string_lossy().to_string())).unwrap_or_default();
                        *c = Clip { src: Source::Audio(AudioBuf::new(format!("{nombre} igualada"), audio)), offset: 0, ganancia: None, ..c.clone() };
                        self.ondas_region.push((i, j));
                    }
                    self.grafo_pendiente = true;
                    self.sync_dibujar(w);
                    vs.set_sync_estado(SharedString::from(format!("{resumen} · Ctrl+Z deshace")));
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

    /// La parte entra con fundidos en los bordes y lo de afuera queda igual.
    #[test]
    fn empalme() {
        let completo = vec![[1.0f32; 2]; 4000];
        let parte = vec![[0.0f32; 2]; 2000];
        let r = empalmar(&completo, 1000, &parte, 48_000.0);
        assert_eq!(r[999], [1.0; 2]);
        assert!(r[1000][0] > 0.9 && r[1240][0] < 0.6 && r[1500][0] == 0.0);
        assert!(r[2999][0] > 0.9 && r[3000] == [1.0; 2]);
    }

    #[test]
    fn trazos() {
        let t = trazo_onda(&[0.0, 1.0, -1.0, 0.5], 1.0);
        assert!(t.starts_with("M 0.0 49.6") && t.ends_with('Z'), "{t}");
        assert_eq!(trazo_tono(&[Some(60.0), None, Some(62.0)], 60.0, 62.0), "M 0.0 100.0 M 666.7 0.0 ");
    }
}
