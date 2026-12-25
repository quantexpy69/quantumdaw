//! Editor de afinación de voz (pestaña «Afinación» del panel inferior): la región de audio elegida
//! se analiza (`engine::afinacion`), sus notas se corrigen y cada cambio se vuelve a sintetizar
//! enseguida sobre el audio **original** de la región (las correcciones no se acumulan ni degradan
//! el sonido). La región pasa a usar el audio afinado; deshacer vuelve al anterior.
use crate::{Estado, NotaAfinacion, TipoPista, Ventana};
use engine::{
    AudioBuf, Clip, Source,
    afinacion::{self, Ajustes, Analisis, NotaVoz},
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
    /// Valores que muestran los deslizadores (los de la primera nota elegida, o de todas).
    pub enderezar: f32,
    pub vibrato: f32,
    pub transicion: f32,
    pub ganancia: f32,
    /// Ajustes de toda la región (sibilancias) y dónde hay sibilancias.
    pub ajustes: Ajustes,
    sibilantes: Vec<bool>,
    /// Lo que se está escuchando desde el editor: desde qué segundo de la región.
    escucha_desde: f32,
    /// Desde dónde se escucha con Espacio o «Escuchar» (segundos de la región).
    pub posicion: f32,
    /// Tono dibujado a mano con el lápiz (uno por tramo del análisis) y el último punto dibujado.
    dibujo: Vec<Option<f32>>,
    ultimo_trazo: Option<(usize, f32)>,
    /// Corrección automática: tónica (0 = do), escala (de `afinacion::ESCALAS`) y fuerza (0..1).
    pub tonica: usize,
    pub escala: usize,
    pub fuerza: f32,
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
        let sibilantes = afinacion::sibilantes(&tramo, sr, &analisis);
        let n_tramos = analisis.tono.len();
        let nombre = std::path::Path::new(&buf.file).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| buf.file.clone());
        self.afinacion = Some(Sesion { pista: i, inicio: c.start, original: tramo, nombre, actual: None, buf_original: buf, offset_original: c.offset, analisis, elegidas: vec![false; n], notas, px_seg: 120.0, enderezar: 0.0, vibrato: 1.0, transicion: 0.0, ganancia: 0.0, ajustes: Ajustes::default(), sibilantes, escucha_desde: 0.0, posicion: 0.0, dibujo: vec![None; n_tramos], ultimo_trazo: None, tonica: 0, escala: 0, fuerza: 1.0 });
        Ok(format!("{n} notas encontradas en {:.1} s: arrástralas para corregirlas", t0.elapsed().as_secs_f32()))
    }

    /// Vuelve a sintetizar la región con las correcciones actuales.
    pub fn sintetizar_afinacion(&mut self) {
        let sr = self.sr();
        let Some((i, j)) = self.region_afinada() else { return };
        let Some(s) = self.afinacion.as_mut() else { return };
        let sin_cambios = s.notas.iter().all(|n| !n.corregida()) && s.ajustes.sibilancias.abs() < 0.01 && s.dibujo.iter().all(|d| d.is_none());
        let nuevo = if sin_cambios {
            None
        } else {
            let audio = afinacion::aplicar_dibujo(&s.original, sr, &s.analisis, &s.notas, &s.ajustes, &s.dibujo);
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
        let destino = afinacion::con_dibujo(afinacion::curva_destino(a, &s.notas), &a.tono, &s.dibujo);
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
                transicion: n.transicion,
                ganancia: n.ganancia,
                corregida: n.corregida(),
            })
            .collect();
        // Zonas de sibilancias (rayas en la rejilla), en píxeles del contenido.
        let alto_todo = (alta - baja + 1) as f32 * alto;
        let mut sib = String::new();
        let mut k = 0;
        while k < s.sibilantes.len() {
            if s.sibilantes[k] {
                let ini = k;
                while k < s.sibilantes.len() && s.sibilantes[k] {
                    k += 1;
                }
                let (x0, x1) = ((ini as f32 * a.paso_s + 0.032) * s.px_seg, (k as f32 * a.paso_s + 0.032) * s.px_seg);
                sib += &format!("M {x0:.1} 0 L {x1:.1} 0 L {x1:.1} {alto_todo:.1} L {x0:.1} {alto_todo:.1} Z ");
            }
            k += 1;
        }
        w.set_afinacion_sibilantes(sib.into());
        w.set_afinacion_vibrato(s.vibrato);
        w.set_afinacion_transicion(s.transicion);
        w.set_afinacion_ganancia(s.ganancia);
        w.set_afinacion_sibilancias(s.ajustes.sibilancias);
        w.set_afinacion_posicion(s.posicion);
        w.set_afinacion_tonica(NOMBRES[s.tonica % 12].into());
        w.set_afinacion_escala(afinacion::ESCALAS[s.escala.min(afinacion::ESCALAS.len() - 1)].0.into());
        w.set_afinacion_fuerza(s.fuerza);
        w.set_afinacion_hay_dibujo(s.dibujo.iter().any(|d| d.is_some()));
        w.set_afinacion_notas(ModelRc::new(VecModel::from(notas)));
        w.set_afinacion_curva_original(curva(&a.tono).into());
        w.set_afinacion_curva_nueva(curva(&destino).into());
        w.set_afinacion_largo(s.original.len() as f32 / self.sr());
        w.set_afinacion_baja(baja);
        w.set_afinacion_alta(alta);
        w.set_afinacion_px(s.px_seg);
        w.set_afinacion_enderezar(s.enderezar);
        w.set_afinacion_activa(true);
        let corregidas = s.notas.iter().filter(|n| n.corregida()).count();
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
        // Los deslizadores muestran los valores de las elegidas.
        if let Some(&k) = s.destino().first() {
            let n = &s.notas[k];
            (s.enderezar, s.vibrato, s.transicion, s.ganancia) = (n.enderezar, n.vibrato, n.transicion, n.ganancia);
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

    /// Corrección automática: cada nota (las elegidas o todas) hacia la nota más cercana de la
    /// escala elegida, con la fuerza elegida (100 % = justo en la nota).
    pub fn afinacion_corregir_todo(&mut self) {
        if let Some(s) = self.afinacion.as_mut() {
            let d = s.destino();
            for k in d {
                let n = &mut s.notas[k];
                let meta = afinacion::a_la_escala(n.centro, s.tonica, s.escala);
                n.mover = (meta - n.centro) * s.fuerza;
            }
        }
    }

    /// Ajustes de la corrección automática: «tonica» (0..11), «escala», «fuerza» (0..1).
    pub fn afinacion_auto(&mut self, que: &str, v: f32) {
        if let Some(s) = self.afinacion.as_mut() {
            match que {
                "tonica" => s.tonica = (v.max(0.0) as usize) % 12,
                "escala" => s.escala = (v.max(0.0) as usize) % afinacion::ESCALAS.len(),
                "fuerza" => s.fuerza = v.clamp(0.0, 1.0),
                _ => {}
            }
        }
    }

    /// Lápiz: dibuja el tono `tono` (MIDI con decimales) en el segundo `t` de la región, unido al
    /// punto anterior del mismo trazo.
    pub fn afinacion_dibujar(&mut self, t: f32, tono: f32, primero: bool) {
        let Some(s) = self.afinacion.as_mut() else { return };
        let paso = s.analisis.paso_s;
        let k = ((t - 0.032) / paso).round().max(0.0) as usize;
        if k >= s.dibujo.len() {
            return;
        }
        match s.ultimo_trazo.filter(|_| !primero) {
            Some((k0, t0)) if k0 != k => {
                let (a, b) = (k0.min(k), k0.max(k));
                for i in a..=b {
                    let x = (i as f32 - k0 as f32) / (k as f32 - k0 as f32);
                    s.dibujo[i] = Some(t0 + (tono - t0) * x);
                }
            }
            _ => s.dibujo[k] = Some(tono),
        }
        s.ultimo_trazo = Some((k, tono));
    }

    pub fn afinacion_borrar_dibujo(&mut self) {
        if let Some(s) = self.afinacion.as_mut() {
            s.dibujo.iter_mut().for_each(|d| *d = None);
            s.ultimo_trazo = None;
        }
    }

    /// Elige desde dónde se escucha (segundos de la región).
    pub fn afinacion_posicion(&mut self, t: f32) {
        let sr = self.sr();
        if let Some(s) = self.afinacion.as_mut() {
            s.posicion = t.clamp(0.0, s.original.len() as f32 / sr);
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
                *n = NotaVoz::nueva(n.inicio, n.fin, n.centro);
            }
            (s.enderezar, s.vibrato, s.transicion, s.ganancia) = (0.0, 1.0, 0.0, 0.0);
            s.ajustes = Ajustes::default();
        }
    }

    /// Deslizadores del editor: «deriva» (0..1), «vibrato» (0..2), «transicion» (0..1) y
    /// «ganancia» (dB) van a las notas elegidas (o a todas); «sibilancias» (dB), a toda la región.
    pub fn afinacion_ajuste(&mut self, que: &str, v: f32) {
        let Some(s) = self.afinacion.as_mut() else { return };
        let destino = s.destino();
        match que {
            "sibilancias" => s.ajustes.sibilancias = v.clamp(-30.0, 12.0),
            "deriva" => {
                s.enderezar = v.clamp(0.0, 1.0);
                destino.iter().for_each(|&k| s.notas[k].enderezar = s.enderezar);
            }
            "vibrato" => {
                s.vibrato = v.clamp(0.0, 2.0);
                destino.iter().for_each(|&k| s.notas[k].vibrato = s.vibrato);
            }
            "transicion" => {
                s.transicion = v.clamp(0.0, 1.0);
                destino.iter().for_each(|&k| s.notas[k].transicion = s.transicion);
            }
            "ganancia" => {
                s.ganancia = v.clamp(-24.0, 12.0);
                destino.iter().for_each(|&k| s.notas[k].ganancia = s.ganancia);
            }
            _ => {}
        }
    }

    /// Escucha desde el editor, sola (sin el resto de la canción): la nota `k` como suena ahora, o
    /// toda la región con `k` = -1; -2 la para.
    pub fn afinacion_escuchar(&mut self, k: i32) {
        let sr = self.sr();
        let motor = self.motor.clone();
        let Some(s) = self.afinacion.as_mut() else { return };
        if k == -2 {
            motor.preview.store(None);
            return;
        }
        // Espacio: si suena algo del editor, para; si no, toca la frase desde la posición.
        let sonando = motor.preview.load().as_ref().is_some_and(|p| (motor.preview_pos.load(std::sync::atomic::Ordering::Relaxed) as usize) < p.len());
        if k == -3 && sonando {
            motor.preview.store(None);
            return;
        }
        let audio: &[[f32; 2]] = s.actual.as_ref().map_or(&s.original[..], |b| &b.frames[..]);
        let (desde, hasta) = match usize::try_from(k).ok().and_then(|k| s.notas.get(k)) {
            Some(n) => ((n.inicio as f32 * s.analisis.paso_s + 0.032 - 0.04).max(0.0), n.fin as f32 * s.analisis.paso_s + 0.032 + 0.06),
            None if k == -3 => (s.posicion, audio.len() as f32 / sr),
            None => (0.0, audio.len() as f32 / sr),
        };
        let (a, b) = (((desde * sr) as usize).min(audio.len()), ((hasta * sr) as usize).min(audio.len()));
        if b <= a {
            return;
        }
        let mut v = audio[a..b].to_vec();
        // Fundidos cortos para que no haga clic al empezar y al terminar.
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
        motor.preview_loop.store(false, std::sync::atomic::Ordering::Relaxed);
        motor.preview_pos.store(0, std::sync::atomic::Ordering::Relaxed);
        motor.preview.store(Some(Arc::new(v)));
    }

    /// Dónde va el cursor del editor (segundos de la región): lo que se escucha desde el editor o,
    /// si suena la canción, la reproducción. -1 = en ninguna parte.
    pub fn afinacion_cursor(&self) -> f32 {
        use std::sync::atomic::Ordering::Relaxed;
        let Some(s) = &self.afinacion else { return -1.0 };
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
}
