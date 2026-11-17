//! Editor de afinación de voz (pestaña «Afinación» del panel inferior): la región de audio elegida
//! se analiza (`engine::afinacion`), sus notas se corrigen y cada cambio se vuelve a sintetizar
//! enseguida sobre el audio **original** de la región (las correcciones no se acumulan ni degradan
//! el sonido). La región pasa a usar el audio afinado; deshacer vuelve al anterior.
use crate::{Estado, NotaAfinacion, TipoPista, Ventana};
use engine::{
    AudioBuf, Clip, Source,
    afinacion::{self, Analisis, NotaVoz},
};
use slint::{ModelRc, SharedString, VecModel};
use std::sync::Arc;

const NOMBRES: [&str; 12] = ["Do", "Do♯", "Re", "Re♯", "Mi", "Fa", "Fa♯", "Sol", "Sol♯", "La", "La♯", "Si"];

fn nombre_nota(m: f32) -> String {
    let k = m.round() as i32;
    format!("{}{}", NOMBRES[k.rem_euclid(12) as usize], k.div_euclid(12) - 1)
}

/// Una región abierta en el editor.
pub struct Sesion {
    pub pista: usize,
    /// Inicio de la región en la línea de tiempo (para encontrarla aunque cambie su lugar en la lista).
    inicio: u64,
    /// El audio de la región tal como estaba al abrirla (siempre se afina desde aquí).
    original: Vec<[f32; 2]>,
    nombre: String,
    /// El audio afinado que usa ahora la región (si ya se corrigió algo).
    actual: Option<Arc<AudioBuf>>,
    /// El audio que usaba la región al abrir el editor y su recorte.
    buf_original: Arc<AudioBuf>,
    offset_original: u64,
    analisis: Analisis,
    pub notas: Vec<NotaVoz>,
    elegidas: Vec<bool>,
    pub px_seg: f32,
    pub enderezar: f32,
}

impl Sesion {
    /// Notas a las que se aplica una acción: las elegidas o, si no hay, todas.
    fn destino(&self) -> Vec<usize> {
        let e: Vec<usize> = (0..self.notas.len()).filter(|&k| self.elegidas[k]).collect();
        if e.is_empty() { (0..self.notas.len()).collect() } else { e }
    }
}

impl Estado {
    /// La región de la sesión en la pista (por su inicio y su audio).
    fn region_afinada(&self) -> Option<(usize, usize)> {
        let s = self.afinacion.as_ref()?;
        let p = self.pistas.get(s.pista)?;
        let j = p.clips.iter().position(|c| {
            c.start == s.inicio && c.buf().is_some_and(|b| Arc::ptr_eq(b, &s.buf_original) || s.actual.as_ref().is_some_and(|a| Arc::ptr_eq(a, b)))
        })?;
        Some((s.pista, j))
    }

    /// Abre la región elegida en el editor y analiza su voz.
    pub fn abrir_afinacion(&mut self) -> Result<String, String> {
        let (i, j) = self.seleccion.ok_or("Elige primero una región de audio con voz")?;
        let p = self.pistas.get(i).ok_or("Elige primero una región de audio con voz")?;
        if p.tipo == TipoPista::Instrumento {
            return Err("La afinación es para regiones de audio (voz); una región MIDI se edita en el piano roll".into());
        }
        let c = p.clips.get(j).ok_or("Elige primero una región de audio con voz")?;
        // Si ya estaba abierta (por ejemplo, tras afinar), se queda como está.
        if self.afinacion.is_some() && self.region_afinada() == Some((i, j)) {
            return Ok("La región ya está en el editor de afinación".into());
        }
        let buf = c.buf().ok_or("Elige una región de audio")?.clone();
        let (a, b) = ((c.offset as usize).min(buf.frames.len()), ((c.offset + c.len) as usize).min(buf.frames.len()));
        let tramo = buf.frames[a..b].to_vec();
        let sr = self.sr();
        let t0 = std::time::Instant::now();
        let analisis = afinacion::analizar(&tramo, sr);
        let notas = afinacion::notas(&analisis);
        if notas.is_empty() {
            return Err("No se encontraron notas cantadas en esta región (¿es una voz o un instrumento solista?)".into());
        }
        let n = notas.len();
        let nombre = std::path::Path::new(&buf.file).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| buf.file.clone());
        self.afinacion = Some(Sesion { pista: i, inicio: c.start, original: tramo, nombre, actual: None, buf_original: buf, offset_original: c.offset, analisis, elegidas: vec![false; n], notas, px_seg: 120.0, enderezar: 0.0 });
        Ok(format!("{n} notas encontradas en {:.1} s: arrástralas para corregirlas", t0.elapsed().as_secs_f32()))
    }

    /// Vuelve a sintetizar la región con las correcciones actuales.
    pub fn sintetizar_afinacion(&mut self) {
        let sr = self.sr();
        let Some((i, j)) = self.region_afinada() else { return };
        let Some(s) = self.afinacion.as_mut() else { return };
        let sin_cambios = s.notas.iter().all(|n| n.mover.abs() < 1e-4 && n.enderezar < 1e-4);
        let nuevo = if sin_cambios {
            None
        } else {
            let audio = afinacion::aplicar(&s.original, sr, &s.analisis, &s.notas);
            Some(AudioBuf::new(format!("{} afinada", s.nombre), audio))
        };
        let c = &mut self.pistas[i].clips[j];
        *c = match &nuevo {
            // El audio afinado es solo el tramo de la región: empieza en 0.
            Some(b) => Clip { src: Source::Audio(b.clone()), offset: 0, ..c.clone() },
            // Sin correcciones: la región vuelve a su audio y su recorte de antes.
            None => Clip { src: Source::Audio(s.buf_original.clone()), offset: s.offset_original, ..c.clone() },
        };
        let Some(s) = self.afinacion.as_mut() else { return };
        s.actual = nuevo;
        self.ondas_region.push((i, j));
        self.grafo_pendiente = true;
    }

    /// Pone la vista del editor al día.
    pub fn vista_afinacion(&self, w: &Ventana) {
        let Some(s) = &self.afinacion else {
            w.set_afinacion_activa(false);
            return;
        };
        let a = &s.analisis;
        let destino = afinacion::curva_destino(a, &s.notas);
        let tonos: Vec<f32> = a.tono.iter().flatten().copied().collect();
        let (lo, hi) = tonos.iter().fold((f32::MAX, f32::MIN), |(l, h), t| (l.min(*t), h.max(*t)));
        let mover_max = s.notas.iter().map(|n| n.mover.abs()).fold(0.0f32, f32::max);
        let (baja, alta) = ((lo - 3.0 - mover_max).floor() as i32, (hi + 3.0 + mover_max).ceil() as i32);
        let alto = 14.0f32;
        // Curvas en píxeles del contenido (y = centro de la fila del semitono).
        let curva = |v: &[Option<f32>]| {
            let mut c = String::new();
            let mut dentro = false;
            let mut previo: Option<f32> = None;
            for (k, t) in v.iter().enumerate() {
                match t {
                    Some(t) => {
                        let (x, y) = ((k as f32 * a.paso_s + 0.032) * s.px_seg, (alta as f32 + 0.5 - t) * alto);
                        // Un salto grande (de una nota a otra sin pausa) no se dibuja como una raya.
                        let sigue = dentro && previo.is_some_and(|p| (p - t).abs() < 2.5);
                        c += &format!("{} {x:.1} {y:.1} ", if sigue { "L" } else { "M" });
                        dentro = true;
                        previo = Some(*t);
                    }
                    None => dentro = false,
                }
            }
            c
        };
        let notas: Vec<NotaAfinacion> = s
            .notas
            .iter()
            .zip(&s.elegidas)
            .map(|(n, &e)| NotaAfinacion {
                inicio: n.inicio as f32 * a.paso_s + 0.032,
                largo: (n.fin - n.inicio) as f32 * a.paso_s,
                tono: n.destino(),
                original: n.centro,
                nombre: nombre_nota(n.destino()).into(),
                elegida: e,
            })
            .collect();
        w.set_afinacion_notas(ModelRc::new(VecModel::from(notas)));
        w.set_afinacion_curva_original(curva(&a.tono).into());
        w.set_afinacion_curva_nueva(curva(&destino).into());
        w.set_afinacion_largo(s.original.len() as f32 / self.sr());
        w.set_afinacion_baja(baja);
        w.set_afinacion_alta(alta);
        w.set_afinacion_px(s.px_seg);
        w.set_afinacion_enderezar(s.enderezar);
        w.set_afinacion_activa(true);
        let corregidas = s.notas.iter().filter(|n| n.mover.abs() > 1e-3 || n.enderezar > 1e-3).count();
        w.set_afinacion_estado(SharedString::from(format!("«{}» · {} notas · {corregidas} corregidas", s.nombre, s.notas.len())));
    }

    /// Para las pruebas: vuelve a analizar el audio afinado y devuelve, por nota, cuánto quedó lejos
    /// (en semitonos) del tono que se pidió.
    pub fn afinacion_verificar(&self) -> Vec<f32> {
        let Some(s) = &self.afinacion else { return vec![] };
        let Some(b) = &s.actual else { return vec![] };
        let a = afinacion::analizar(&b.frames, self.sr());
        s.notas
            .iter()
            .filter_map(|n| {
                // El medio de la nota (sin los bordes, donde entra y sale la corrección).
                let (i, j) = (n.inicio + (n.fin - n.inicio) / 4, n.fin - (n.fin - n.inicio) / 4);
                let mut v: Vec<f32> = a.tono.get(i..j)?.iter().flatten().copied().collect();
                if v.len() < 3 {
                    return None;
                }
                v.sort_by(f32::total_cmp);
                Some(v[v.len() / 2] - n.destino())
            })
            .collect()
    }

    pub fn afinacion_elegir(&mut self, k: i32, sumar: bool) {
        let Some(s) = self.afinacion.as_mut() else { return };
        if !sumar {
            s.elegidas.iter_mut().for_each(|e| *e = false);
        }
        if let Some(e) = usize::try_from(k).ok().and_then(|k| s.elegidas.get_mut(k)) {
            *e = if sumar { !*e } else { true };
        }
        // El deslizador muestra cuánto están enderezadas las elegidas.
        if let Some(&k) = s.destino().first() {
            s.enderezar = s.notas[k].enderezar;
        }
    }

    /// Mueve la nota `k` (y las demás elegidas, lo mismo) para que su centro quede en `tono`.
    pub fn afinacion_mover(&mut self, k: usize, tono: f32) {
        let Some(s) = self.afinacion.as_mut() else { return };
        let Some(n) = s.notas.get(k) else { return };
        let delta = tono - n.destino();
        let mover: Vec<usize> = if s.elegidas[k] { (0..s.notas.len()).filter(|&i| s.elegidas[i]).collect() } else { vec![k] };
        for i in mover {
            s.notas[i].mover += delta;
        }
    }

    pub fn afinacion_al_semitono(&mut self, k: usize) {
        if let Some(n) = self.afinacion.as_mut().and_then(|s| s.notas.get_mut(k)) {
            n.mover = n.centro.round() - n.centro;
        }
    }

    pub fn afinacion_corregir_todo(&mut self) {
        if let Some(s) = self.afinacion.as_mut() {
            let d = s.destino();
            for k in d {
                let n = &mut s.notas[k];
                n.mover = (n.centro + n.mover).round() - n.centro;
            }
        }
    }

    pub fn afinacion_enderezar(&mut self, v: f32) {
        if let Some(s) = self.afinacion.as_mut() {
            s.enderezar = v;
            for k in s.destino() {
                s.notas[k].enderezar = v;
            }
        }
    }

    pub fn afinacion_restablecer(&mut self) {
        if let Some(s) = self.afinacion.as_mut() {
            for n in &mut s.notas {
                (n.mover, n.enderezar) = (0.0, 0.0);
            }
            s.enderezar = 0.0;
        }
    }
}
