//! Editor espectral (pestaña «Espectro» del panel inferior): la región de audio elegida se ve como
//! espectrograma; se marcan zonas (tiempo × frecuencia) para bajarlas, borrarlas o repararlas
//! (`engine::reparacion`). Cada cambio se vuelve a calcular sobre el audio **original** de la región,
//! que pasa a usar el audio reparado; quitar las zonas lo devuelve como estaba.
use crate::{Estado, TipoPista, Ventana, ZonaEspectro};
use engine::{
    AudioBuf, Clip, Source,
    reparacion::{self, Modo, Zona},
};
use slint::{ModelRc, SharedString, VecModel};
use std::sync::{Arc, atomic::Ordering::Relaxed};

/// Filas del espectrograma (frecuencia logarítmica de 20 Hz a la mitad de la frecuencia de muestreo).
const FILAS: usize = 320;
/// Columnas como máximo (las regiones largas se resumen tomando el máximo de cada grupo).
const COLUMNAS_MAX: usize = 4000;

pub struct Sesion {
    pista: usize,
    inicio: u64,
    original: Vec<[f32; 2]>,
    nombre: String,
    actual: Option<Arc<AudioBuf>>,
    buf_original: Arc<AudioBuf>,
    offset_original: u64,
    pub zonas: Vec<Zona>,
    pub px_seg: f32,
    imagen: slint::Image,
    escucha_desde: f32,
    posicion: f32,
}

/// Paleta del espectrograma: negro → violeta → rojo → naranja → amarillo claro.
fn color(t: f32) -> slint::Rgba8Pixel {
    const PUNTOS: [(f32, [f32; 3]); 6] = [(0.0, [8.0, 8.0, 14.0]), (0.25, [60.0, 15.0, 110.0]), (0.5, [170.0, 30.0, 110.0]), (0.7, [240.0, 90.0, 50.0]), (0.87, [252.0, 180.0, 60.0]), (1.0, [252.0, 250.0, 200.0])];
    let t = t.clamp(0.0, 1.0);
    let k = PUNTOS.iter().position(|p| p.0 >= t).unwrap_or(PUNTOS.len() - 1).max(1);
    let (a, b) = (PUNTOS[k - 1], PUNTOS[k]);
    let x = (t - a.0) / (b.0 - a.0).max(1e-6);
    let c = |i: usize| (a.1[i] + (b.1[i] - a.1[i]) * x) as u8;
    slint::Rgba8Pixel { r: c(0), g: c(1), b: c(2), a: 255 }
}

/// Imagen del espectrograma del audio (-100..0 dB).
fn imagen(audio: &[[f32; 2]], sr: f32) -> slint::Image {
    let e = reparacion::espectrograma(audio, sr);
    // Solo los cuadros que caen dentro del audio.
    let primero = ((-e.desde_s) / e.paso_s).ceil().max(0.0) as usize;
    let ultimo = (((audio.len() as f32 / sr) - e.desde_s) / e.paso_s).floor().max(0.0) as usize;
    let cuadros = ultimo.saturating_sub(primero).max(1).min(e.cuadros.saturating_sub(primero));
    let grupo = cuadros.div_ceil(COLUMNAS_MAX).max(1);
    let ancho = cuadros.div_ceil(grupo).max(1);
    let fmax = sr / 2.0;
    let bin_de = |fila: usize| {
        let f = 20.0 * (fmax / 20.0).powf(1.0 - fila as f32 / (FILAS - 1) as f32);
        ((f * reparacion::N as f32 / sr).round() as usize).min(reparacion::BINS - 1)
    };
    let bins: Vec<usize> = (0..FILAS).map(bin_de).collect();
    let mut img = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(ancho as u32, FILAS as u32);
    let px = img.make_mut_slice();
    for x in 0..ancho {
        for (fila, &b) in bins.iter().enumerate() {
            // Entre esta fila y la siguiente puede haber varios bins: el más fuerte.
            let b2 = bins.get(fila + 1).copied().unwrap_or(b).max(b);
            let b_bajo = bins.get(fila + 1).copied().unwrap_or(b).min(b);
            let mut db = -140.0f32;
            for k in (x * grupo)..((x + 1) * grupo).min(cuadros) {
                for bb in b_bajo..=b2.max(b_bajo) {
                    db = db.max(e.en(primero + k, bb));
                }
            }
            px[fila * ancho + x] = color((db + 100.0) / 100.0);
        }
    }
    slint::Image::from_rgba8(img)
}

impl Estado {
    fn region_espectro(&self) -> Option<(usize, usize)> {
        let s = self.espectro.as_ref()?;
        let p = self.pistas.get(s.pista)?;
        let j = p.clips.iter().position(|c| {
            c.start == s.inicio && c.buf().is_some_and(|b| Arc::ptr_eq(b, &s.buf_original) || s.actual.as_ref().is_some_and(|a| Arc::ptr_eq(a, b)))
        })?;
        Some((s.pista, j))
    }

    /// Abre la región elegida en el editor espectral.
    pub fn abrir_espectro(&mut self) -> Result<String, String> {
        let (i, j) = self.seleccion.ok_or("Elige primero una región de audio")?;
        let p = self.pistas.get(i).ok_or("Elige primero una región de audio")?;
        if p.tipo == TipoPista::Instrumento {
            return Err("El editor espectral es para regiones de audio".into());
        }
        let c = p.clips.get(j).ok_or("Elige primero una región de audio")?;
        if self.espectro.is_some() && self.region_espectro() == Some((i, j)) {
            return Ok("La región ya está en el editor espectral".into());
        }
        let buf = c.buf().ok_or("Elige una región de audio")?.clone();
        let (a, b) = ((c.offset as usize).min(buf.frames.len()), ((c.offset + c.len) as usize).min(buf.frames.len()));
        let tramo = buf.frames[a..b].to_vec();
        let sr = self.sr();
        let t0 = std::time::Instant::now();
        let img = imagen(&tramo, sr);
        let nombre = std::path::Path::new(&buf.file).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| buf.file.clone());
        self.espectro = Some(Sesion { pista: i, inicio: c.start, original: tramo, nombre, actual: None, buf_original: buf, offset_original: c.offset, zonas: Vec::new(), px_seg: 120.0, imagen: img, escucha_desde: 0.0, posicion: 0.0 });
        Ok(format!("Espectrograma listo en {:.1} s: arrastra para marcar una zona y elige qué hacer con ella", t0.elapsed().as_secs_f32()))
    }

    /// Vuelve a calcular la región con todas las zonas (desde el audio original).
    fn aplicar_espectro(&mut self) {
        let sr = self.sr();
        let Some((i, j)) = self.region_espectro() else { return };
        let Some(s) = self.espectro.as_mut() else { return };
        let nuevo = if s.zonas.is_empty() {
            None
        } else {
            Some(AudioBuf::new(format!("{} reparada", s.nombre), reparacion::aplicar(&s.original, sr, &s.zonas)))
        };
        s.imagen = imagen(nuevo.as_ref().map_or(&s.original[..], |b| &b.frames[..]), sr);
        let c = &mut self.pistas[i].clips[j];
        *c = match &nuevo {
            Some(b) => Clip { src: Source::Audio(b.clone()), offset: 0, ..c.clone() },
            None => Clip { src: Source::Audio(s.buf_original.clone()), offset: s.offset_original, ..c.clone() },
        };
        s.actual = nuevo;
        self.ondas_region.push((i, j));
        self.grafo_pendiente = true;
    }

    /// Agrega una zona: de `t0` a `t1` segundos y de `y0` a `y1` (0 arriba = la frecuencia más alta,
    /// 1 abajo = 20 Hz). `modo`: «bajar» (con `db`), «borrar» o «reparar».
    pub fn espectro_zona(&mut self, t0: f32, t1: f32, y0: f32, y1: f32, modo: &str, db: f32) -> Option<String> {
        let fmax = self.sr() / 2.0;
        let s = self.espectro.as_mut()?;
        let f = |y: f32| 20.0 * (fmax / 20.0).powf(1.0 - y.clamp(0.0, 1.0));
        let (t0, t1) = (t0.min(t1).max(0.0), t0.max(t1));
        let (f0, f1) = (f(y0.max(y1)), f(y0.min(y1)));
        if t1 - t0 < 0.005 {
            return None;
        }
        let modo = match modo {
            "borrar" => Modo::Ganancia(-80.0),
            "reparar" => Modo::Reparar,
            _ => Modo::Ganancia(db.clamp(-80.0, 12.0)),
        };
        s.zonas.push(Zona { t0, t1, f0, f1, modo });
        let texto = match modo {
            Modo::Reparar => "reparada".to_string(),
            Modo::Ganancia(g) if g <= -79.0 => "borrada".to_string(),
            Modo::Ganancia(g) => format!("{g:+.0} dB"),
        };
        let hz = |f: f32| if f >= 1000.0 { format!("{:.1} kHz", f / 1000.0) } else { format!("{f:.0} Hz") };
        self.aplicar_espectro();
        Some(format!("Zona {texto}: {:.2}–{:.2} s, {}–{}", t0, t1, hz(f0), hz(f1)))
    }

    pub fn espectro_deshacer(&mut self) {
        if let Some(s) = self.espectro.as_mut() {
            s.zonas.pop();
        }
        self.aplicar_espectro();
    }

    pub fn espectro_restablecer(&mut self) {
        if let Some(s) = self.espectro.as_mut() {
            s.zonas.clear();
        }
        self.aplicar_espectro();
    }

    pub fn espectro_posicion(&mut self, t: f32) {
        let sr = self.sr();
        if let Some(s) = self.espectro.as_mut() {
            s.posicion = t.clamp(0.0, s.original.len() as f32 / sr);
        }
    }

    /// Escucha sola (sin la canción) de `t0` a `t1` segundos de la región (`t1` < 0: hasta el final;
    /// `t0` = -1: desde la posición, o para si ya suena; -2: para).
    pub fn espectro_escuchar(&mut self, t0: f32, t1: f32) {
        let sr = self.sr();
        let motor = self.motor.clone();
        let Some(s) = self.espectro.as_mut() else { return };
        let sonando = motor.preview.load().as_ref().is_some_and(|p| (motor.preview_pos.load(Relaxed) as usize) < p.len());
        if t0 <= -2.0 || (t0 < 0.0 && sonando) {
            motor.preview.store(None);
            return;
        }
        let audio: &[[f32; 2]] = s.actual.as_ref().map_or(&s.original[..], |b| &b.frames[..]);
        let desde = if t0 < 0.0 { s.posicion } else { t0 };
        let hasta = if t1 < 0.0 { audio.len() as f32 / sr } else { t1 };
        let (a, b) = (((desde * sr) as usize).min(audio.len()), ((hasta * sr) as usize).min(audio.len()));
        if b <= a {
            return;
        }
        let mut v = audio[a..b].to_vec();
        let f = ((0.006 * sr) as usize).min(v.len() / 2);
        let n = v.len();
        for i in 0..f {
            let g = i as f32 / f as f32;
            for c in 0..2 {
                v[i][c] *= g;
                v[n - 1 - i][c] *= g;
            }
        }
        s.escucha_desde = desde;
        motor.preview_loop.store(false, Relaxed);
        motor.preview_pos.store(0, Relaxed);
        motor.preview.store(Some(Arc::new(v)));
    }

    /// Cursor del editor (segundos de la región; -1 en ninguna parte).
    pub fn espectro_cursor(&self) -> f32 {
        let Some(s) = &self.espectro else { return -1.0 };
        let sr = self.sr();
        if let Some(p) = self.motor.preview.load().as_ref() {
            let k = self.motor.preview_pos.load(Relaxed) as usize;
            if k < p.len() && !self.motor.preview_loop.load(Relaxed) {
                return s.escucha_desde + k as f32 / sr;
            }
        }
        if self.motor.playing.load(Relaxed) {
            let t = (self.motor.pos.load(Relaxed) as f32 - s.inicio as f32) / sr;
            if t >= 0.0 && t <= s.original.len() as f32 / sr {
                return t;
            }
        }
        -1.0
    }

    pub fn vista_espectro(&self, w: &Ventana) {
        let Some(s) = &self.espectro else {
            w.set_espectro_activo(false);
            return;
        };
        let sr = self.sr();
        let fmax = sr / 2.0;
        let y = |f: f32| 1.0 - (f.max(20.0) / 20.0).ln() / (fmax / 20.0).ln();
        let zonas: Vec<ZonaEspectro> = s
            .zonas
            .iter()
            .map(|z| ZonaEspectro {
                t0: z.t0,
                t1: z.t1,
                y0: y(z.f1),
                y1: y(z.f0),
                tipo: match z.modo {
                    Modo::Reparar => 2,
                    Modo::Ganancia(g) if g <= -79.0 => 1,
                    Modo::Ganancia(_) => 0,
                },
            })
            .collect();
        w.set_espectro_zonas(ModelRc::new(VecModel::from(zonas)));
        w.set_espectro_imagen(s.imagen.clone());
        w.set_espectro_largo(s.original.len() as f32 / sr);
        w.set_espectro_fmax(fmax);
        w.set_espectro_px(s.px_seg);
        w.set_espectro_posicion(s.posicion);
        w.set_espectro_estado(SharedString::from(format!("«{}» · {} {}", s.nombre, s.zonas.len(), if s.zonas.len() == 1 { "zona" } else { "zonas" })));
        w.set_espectro_activo(true);
    }
}
