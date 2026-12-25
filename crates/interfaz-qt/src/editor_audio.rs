//! Editor de audio (pestaña «Audio» del panel de abajo), pintado desde Rust: la región de audio
//! elegida sobre su archivo completo, en dos carriles (izquierdo y derecho). Lo que queda fuera de
//! la región se ve apagado y se puede desplazar sin límite.
//! - **Recortar:** los tiradores de inicio y fin se arrastran sobre la onda (el audio no se mueve en
//!   la canción: al correr el inicio, la región empieza antes o después).
//! - **Ganancia:** puntos de la línea de ganancia de la región; clic agrega, arrastrar mueve, clic
//!   derecho o doble clic borra.
//! - **Tiempo:** marcadores en los ataques (se ponen solos). Arrastrar uno estira solo lo que hay
//!   entre sus vecinos, sin cambiar el tono; doble clic agrega uno; clic derecho lo quita. Al
//!   soltar se escribe el audio nuevo (Ctrl+Z vuelve).
//! - Rueda: desplazar; Ctrl+rueda: zoom donde está el mouse.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qpainter.h");
        type QPainter = cxx_qt_lib::QPainter;
        include!("cxx-qt-lib/qrect.h");
        type QRect = cxx_qt_lib::QRect;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    unsafe extern "C++Qt" {
        include!(<QtQuick/QQuickPaintedItem>);
        type QQuickPaintedItem = crate::arreglo::qobject::QQuickPaintedItem;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QQuickPaintedItem]
        #[qproperty(bool, hay)]
        #[qproperty(QString, titulo)]
        #[qproperty(i32, modo)]
        #[qproperty(i32, cursor)]
        type EditorAudio = super::EditorAudioRust;

        #[cxx_override]
        unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter);
        #[inherit]
        fn update(self: Pin<&mut Self>, rect: &QRect);
        #[inherit]
        fn width(self: &Self) -> f64;
        #[inherit]
        fn height(self: &Self) -> f64;

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>, segundos: f64);
        #[qinvokable]
        #[cxx_name = "ponerModo"]
        fn poner_modo(self: Pin<&mut Self>, m: i32);
        #[qinvokable]
        fn encuadrar(self: Pin<&mut Self>, archivo: bool);
        #[qinvokable]
        fn presionar(self: Pin<&mut Self>, x: f64, y: f64, derecho: bool);
        #[qinvokable]
        fn arrastrar(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn soltar(self: Pin<&mut Self>);
        #[qinvokable]
        fn doble(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn rueda(self: Pin<&mut Self>, x: f64, dx: f64, dy: f64, mods: i32);
        #[qinvokable]
        fn mirar(self: Pin<&mut Self>, x: f64, y: f64);
    }

    impl cxx_qt::Constructor<()> for EditorAudio {}
}

impl cxx_qt::Constructor<()> for qobject::EditorAudio {
    type BaseArguments = ();
    type InitializeArguments = ();
    type NewArguments = ();
    fn route_arguments(_: ()) -> ((), (), ()) {
        ((), (), ())
    }
    fn new(_: ()) -> EditorAudioRust {
        EditorAudioRust { zoom: 100.0, ..Default::default() }
    }
}

use crate::estado::{self, Estado};
use crate::pintor::{self as pt, Pintor, mezcla, opaco};
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QPainter, QRect, QString};
use std::sync::Arc;

const REGLA: f64 = 20.0;
const DB_MIN: f32 = -24.0;
const DB_MAX: f32 = 12.0;
const ACENTO: u32 = 0xFFF0862D;

#[derive(Clone, Copy)]
enum Arrastre {
    Inicio,
    Fin,
    Punto(usize),
    Marca(usize),
}

#[derive(Default)]
pub struct EditorAudioRust {
    hay: bool,
    titulo: QString,
    /// 0 recortar, 1 ganancia, 2 tiempo.
    modo: i32,
    cursor: i32,
    /// Píxeles por segundo y el segundo del archivo a la izquierda.
    zoom: f64,
    desde: f64,
    region: Option<(usize, usize)>,
    /// Marcadores de tiempo (frames del archivo).
    marcas: Vec<u64>,
    arrastre: Option<Arrastre>,
    /// Dónde quedó el marcador que se arrastra.
    marca_nueva: Option<u64>,
    pintada: u64,
    segundos: f64,
}

/// La región de audio elegida (o la primera de la pista elegida).
fn region_de(e: &Estado) -> Option<(usize, usize)> {
    let pistas = e.pistas.borrow();
    if let Some((k, j)) = e.region.get()
        && pistas.get(k).and_then(|p| p.clips.get(j)).is_some_and(|c| c.buf().is_some())
    {
        return Some((k, j));
    }
    let k = e.elegida.get()?;
    let j = pistas.get(k)?.clips.iter().position(|c| c.buf().is_some())?;
    Some((k, j))
}

impl qobject::EditorAudio {
    fn clip(&self, e: &Estado) -> Option<engine::Clip> {
        let (k, j) = self.rust().region?;
        e.pistas.borrow().get(k)?.clips.get(j).cloned()
    }

    fn x_de(&self, s: f64) -> f64 {
        (s - self.rust().desde) * self.rust().zoom
    }

    fn s_de(&self, x: f64) -> f64 {
        x / self.rust().zoom + self.rust().desde
    }

    fn y_db(&self, db: f32) -> f64 {
        let t = ((db - DB_MIN) / (DB_MAX - DB_MIN)).clamp(0.0, 1.0) as f64;
        self.height() - 4.0 - t * (self.height() - REGLA - 8.0)
    }

    fn db_y(&self, y: f64) -> f32 {
        let t = ((self.height() - 4.0 - y) / (self.height() - REGLA - 8.0)).clamp(0.0, 1.0) as f32;
        DB_MIN + t * (DB_MAX - DB_MIN)
    }

    fn redibujar(mut self: Pin<&mut Self>) {
        let r = QRect::new(0, 0, self.width().ceil() as i32, self.height().ceil() as i32);
        self.as_mut().update(&r);
    }

    fn detectar_marcas(mut self: Pin<&mut Self>) {
        let v = estado::con(|e| {
            let c = self.clip(e)?;
            let t = nucleo::edicion::tramo(&c)?;
            Some(engine::find_onsets(t, e.sr() as f32, 0.5).into_iter().map(|a| c.offset + a as u64).filter(|&f| f > c.offset).collect::<Vec<_>>())
        });
        self.as_mut().rust_mut().marcas = v.unwrap_or_default();
    }

    fn actualizar(mut self: Pin<&mut Self>, segundos: f64) {
        let (region, version, titulo) = estado::con(|e| {
            let r = region_de(e);
            let t = r.and_then(|(k, j)| e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).and_then(|c| c.buf()).map(|b| std::path::Path::new(&b.file).file_stem().map_or(String::new(), |s| s.to_string_lossy().to_string())));
            (r, e.version.get(), t.unwrap_or_default())
        });
        if region != self.rust().region {
            self.as_mut().rust_mut().region = region;
            self.as_mut().encuadrar(false);
            if *self.modo() == 2 {
                self.as_mut().detectar_marcas();
            }
        }
        if *self.hay() != region.is_some() {
            self.as_mut().set_hay(region.is_some());
        }
        if self.titulo().to_string() != titulo {
            self.as_mut().set_titulo(QString::from(&titulo));
        }
        let antes = self.rust().segundos;
        if version != self.rust().pintada {
            self.as_mut().rust_mut().pintada = version;
            self.as_mut().rust_mut().segundos = segundos;
            self.as_mut().redibujar();
        } else if (segundos - antes).abs() > 1e-4 {
            // Solo se movió el cursor: se repinta la franja entre donde estaba y donde está.
            self.as_mut().rust_mut().segundos = segundos;
            let corrida = estado::con(|e| self.clip(e).map(|c| (c.offset as f64 - c.start as f64) / e.sr() as f64));
            if let Some(d) = corrida {
                let (a, b) = (self.x_de(antes + d), self.x_de(segundos + d));
                let (a, b) = (a.min(b).max(0.0).floor() - 3.0, a.max(b).min(self.width()).ceil() + 4.0);
                if b > a {
                    let r = QRect::new(a as i32, 0, (b - a) as i32, self.height().ceil() as i32);
                    self.as_mut().update(&r);
                }
            }
        }
    }

    fn poner_modo(mut self: Pin<&mut Self>, m: i32) {
        self.as_mut().set_modo(m.clamp(0, 2));
        if m == 2 {
            self.as_mut().detectar_marcas();
        }
        self.as_mut().redibujar();
    }

    /// Encuadra la región (con un margen) o el archivo entero.
    fn encuadrar(mut self: Pin<&mut Self>, archivo: bool) {
        let Some((sr, c)) = estado::con(|e| Some((e.sr() as f64, self.clip(e)?))) else { return };
        let largo = c.buf().map_or(0, |b| b.frames.len()) as f64 / sr;
        let (a, b) = if archivo { (0.0, largo) } else { (c.offset as f64 / sr, (c.offset + c.len) as f64 / sr) };
        let margen = (b - a).max(0.05) * 0.08;
        let ancho = self.width().max(200.0);
        self.as_mut().rust_mut().zoom = ancho / (b - a + 2.0 * margen);
        self.as_mut().rust_mut().desde = a - margen;
        self.as_mut().redibujar();
    }

    unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter) {
        let Some(mut p) = (unsafe { Pintor::de(painter) }) else { return };
        let (w, h) = (self.width(), self.height());
        estado::con(|e| self.pintar(&mut p, e, w, h));
    }

    fn pintar(&self, p: &mut Pintor, e: &Estado, w: f64, h: f64) {
        p.suave(false);
        p.rect(0.0, 0.0, w, h, 0xFF131313);
        let Some(c) = self.clip(e) else {
            p.texto(0.0, 0.0, w, h, "Elige una región de audio en el arreglo", 0xFF8A8A8A, 13.0, pt::NORMAL, pt::CENTRO);
            return;
        };
        let Some(b) = c.buf().cloned() else { return };
        let sr = e.sr() as f64;
        let color = e.pistas.borrow().get(self.rust().region.map_or(0, |r| r.0)).map_or(ACENTO, |p| opaco(p.color));
        let (r0, r1) = (self.x_de(c.offset as f64 / sr), self.x_de((c.offset + c.len) as f64 / sr));
        // Regla en segundos.
        p.rect(0.0, 0.0, w, REGLA, 0xFF1B1B1B);
        let paso = [0.01, 0.05, 0.1, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0].into_iter().find(|d| d * self.rust().zoom >= 70.0).unwrap_or(120.0);
        let mut t = (self.rust().desde / paso).floor() * paso;
        while self.x_de(t) < w {
            let x = self.x_de(t);
            p.rect(x.round(), 10.0, 1.0, REGLA - 10.0, 0xFF5A5A5A);
            p.texto(x + 3.0, 0.0, 60.0, REGLA, &format!("{t:.2} s"), 0xFF8A8A8A, 9.5, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
            t += paso;
        }
        // Dos carriles: izquierdo y derecho.
        let alto = (h - REGLA) / 2.0;
        let n = b.frames.len();
        let por_px = sr / self.rust().zoom;
        for canal in 0..2 {
            let y0 = REGLA + canal as f64 * alto;
            let cy = y0 + alto / 2.0;
            p.rect(0.0, y0 + alto - 1.0, w, 1.0, 0xFF0A0A0A);
            p.texto(6.0, y0 + 2.0, 20.0, 14.0, if canal == 0 { "I" } else { "D" }, 0xFF6A6A6A, 10.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
            let (mut arriba, mut abajo) = (Vec::with_capacity(w as usize * 2 + 4), Vec::with_capacity(w as usize * 2 + 4));
            let mut x = 0.0;
            while x <= w {
                let f0 = (self.s_de(x) * sr).max(0.0) as usize;
                let f1 = ((self.s_de(x + 1.0) * sr).max(0.0) as usize).min(n);
                let (mut mn, mut mx) = (0.0f32, 0.0f32);
                if f0 < n && f1 > f0 {
                    // Con muchas muestras por píxel se miran algunas (rápido y casi igual).
                    let salto = ((f1 - f0) / 512).max(1);
                    for fr in b.frames[f0..f1].iter().step_by(salto) {
                        mn = mn.min(fr[canal]);
                        mx = mx.max(fr[canal]);
                    }
                } else if por_px < 1.0 && f0 < n {
                    mn = b.frames[f0][canal].min(0.0);
                    mx = b.frames[f0][canal].max(0.0);
                }
                let g = c.gain as f64;
                arriba.extend([x, cy - (mx as f64 * g).clamp(-1.0, 1.0) * (alto / 2.0 - 2.0)]);
                abajo.extend([x, cy - (mn as f64 * g).clamp(-1.0, 1.0) * (alto / 2.0 - 2.0)]);
                x += 1.0;
            }
            let m = abajo.len() / 2;
            for i in (0..m).rev() {
                arriba.extend([abajo[i * 2], abajo[i * 2 + 1]]);
            }
            p.suave(true);
            p.guardar();
            p.recortar(0.0, y0, w, alto);
            p.poligono(&arriba, mezcla(color, 0xFFFFFFFF, 0.35));
            p.restaurar();
            p.suave(false);
        }
        // Fuera de la región, apagado.
        p.rect(0.0, REGLA, r0.max(0.0), h - REGLA, 0xA0101010);
        p.rect(r1, REGLA, (w - r1).max(0.0), h - REGLA, 0xA0101010);
        // Tiradores de la región.
        for x in [r0, r1] {
            p.rect(x - 1.0, REGLA, 2.0, h - REGLA, ACENTO);
            p.rect(x - 5.0, REGLA, 10.0, 12.0, ACENTO);
        }
        // Cursor (en el archivo: dónde suena dentro de la región).
        let pos = self.rust().segundos * sr;
        if pos >= c.start as f64 && pos < (c.start + c.len) as f64 {
            let xc = self.x_de((pos - c.start as f64 + c.offset as f64) / sr);
            p.rect(xc.round(), REGLA, 1.5, h - REGLA, 0xFFFFFFFF);
        }
        // Modo ganancia: la línea y sus puntos.
        if *self.modo() == 1 {
            let puntos = c.ganancia.clone().map(|g| (*g).clone()).unwrap_or_default();
            let base = if c.gain > 0.0 { 20.0 * c.gain.log10() } else { DB_MIN };
            let mut v = vec![r0.max(0.0), self.y_db(puntos.first().map_or(base, |q| q.1))];
            for (f, db) in engine::curvas::en_rectas(&puntos, c.ganancia_curvas.as_deref().map_or(&[], |v| v)) {
                v.extend([self.x_de(f as f64 / sr), self.y_db(db)]);
            }
            v.extend([r1.min(w), self.y_db(puntos.last().map_or(base, |q| q.1))]);
            p.suave(true);
            p.polilinea(&v, 0xFFFFDB33, 1.6);
            for &(f, db) in &puntos {
                p.circulo(self.x_de(f as f64 / sr), self.y_db(db), 4.5, 0xFFFFDB33, 0xFF000000, 1.0);
            }
            p.texto(r0.max(0.0) + 6.0, REGLA + 4.0, 200.0, 14.0, "Ganancia (0 dB a la altura del medio)", 0xFFFFDB33, 10.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        }
        // Modo tiempo: los marcadores en los ataques.
        if *self.modo() == 2 {
            for (i, &f) in self.rust().marcas.iter().enumerate() {
                let f = if matches!(self.rust().arrastre, Some(Arrastre::Marca(j)) if j == i) { self.rust().marca_nueva.unwrap_or(f) } else { f };
                let x = self.x_de(f as f64 / sr);
                p.rect(x, REGLA, 1.0, h - REGLA, 0xCC66D9FF);
                p.suave(true);
                p.poligono(&[x - 5.0, REGLA, x + 5.0, REGLA, x, REGLA + 8.0], 0xFF66D9FF);
                p.suave(false);
            }
        }
    }

    fn punto_en(&self, e: &Estado, x: f64, y: f64) -> Option<usize> {
        let c = self.clip(e)?;
        let sr = e.sr() as f64;
        c.ganancia.as_ref()?.iter().position(|&(f, db)| (self.x_de(f as f64 / sr) - x).abs() <= 6.0 && (self.y_db(db) - y).abs() <= 6.0)
    }

    fn con_region(&self, e: &Estado, f: impl FnOnce(&mut engine::Clip)) {
        let Some((k, j)) = self.rust().region else { return };
        if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            f(c);
        }
        e.cambio();
    }

    fn presionar(mut self: Pin<&mut Self>, x: f64, y: f64, derecho: bool) {
        let modo = *self.modo();
        let a = estado::con(|e| -> Option<Arrastre> {
            let c = self.clip(e)?;
            let sr = e.sr() as f64;
            let (r0, r1) = (self.x_de(c.offset as f64 / sr), self.x_de((c.offset + c.len) as f64 / sr));
            if modo == 0 || ((x - r0).abs() <= 6.0 || (x - r1).abs() <= 6.0) && y < REGLA + 14.0 {
                if (x - r0).abs() <= 8.0 {
                    e.paso(false);
                    return Some(Arrastre::Inicio);
                }
                if (x - r1).abs() <= 8.0 {
                    e.paso(false);
                    return Some(Arrastre::Fin);
                }
                return None;
            }
            if modo == 1 {
                let cerca = self.punto_en(e, x, y);
                e.paso(false);
                if derecho {
                    if let Some(i) = cerca {
                        self.con_region(e, |c| {
                            let (mut v, curvas) = nucleo::fundidos::linea(c);
                            v.remove(i);
                            nucleo::fundidos::poner_linea(c, v, curvas);
                        });
                        e.reconstruir();
                    }
                    return None;
                }
                let i = cerca.unwrap_or_else(|| {
                    let f = (self.s_de(x) * sr).max(0.0) as u64;
                    let db = self.db_y(y);
                    let mut nuevo = 0;
                    self.con_region(e, |c| {
                        let mut v = c.ganancia.as_ref().map(|g| (**g).clone()).unwrap_or_default();
                        v.push((f, db));
                        v.sort_by_key(|q| q.0);
                        nuevo = v.iter().position(|q| q.0 == f).unwrap_or(0);
                        c.ganancia = Some(Arc::new(v));
                    });
                    nuevo
                });
                return Some(Arrastre::Punto(i));
            }
            // Tiempo.
            let i = self.rust().marcas.iter().position(|&f| (self.x_de(f as f64 / sr) - x).abs() <= 5.0)?;
            if derecho {
                return Some(Arrastre::Marca(usize::MAX - i));
            }
            Some(Arrastre::Marca(i))
        });
        match a {
            Some(Arrastre::Marca(i)) if i > usize::MAX / 2 => {
                let i = usize::MAX - i;
                self.as_mut().rust_mut().marcas.remove(i);
            }
            a => self.as_mut().rust_mut().arrastre = a,
        }
        self.as_mut().redibujar();
    }

    fn arrastrar(mut self: Pin<&mut Self>, x: f64, y: f64) {
        let Some(a) = self.rust().arrastre else { return };
        let s = self.s_de(x);
        match a {
            Arrastre::Inicio | Arrastre::Fin => estado::con(|e| {
                let sr = e.sr() as f64;
                let min = (0.01 * sr) as u64;
                self.con_region(e, |c| {
                    let total = c.buf().map_or(0, |b| b.frames.len()) as u64;
                    let f = (s * sr).max(0.0) as u64;
                    if matches!(a, Arrastre::Inicio) {
                        let fin = c.offset + c.len;
                        let nuevo = f.min(fin.saturating_sub(min));
                        // El audio queda en su lugar en la canción: la región empieza antes o después.
                        let d = nuevo as i64 - c.offset as i64;
                        c.start = (c.start as i64 + d).max(0) as u64;
                        c.offset = nuevo;
                        c.len = fin - nuevo;
                    } else {
                        c.len = f.clamp(c.offset + min, total.max(c.offset + min)) - c.offset;
                    }
                    c.fade_in = c.fade_in.min(c.len);
                    c.fade_out = c.fade_out.min(c.len);
                });
            }),
            Arrastre::Punto(i) => {
                let db = self.db_y(y);
                let nuevo = estado::con(|e| {
                    let f = (s * e.sr() as f64).max(0.0) as u64;
                    let mut j = i;
                    self.con_region(e, |c| {
                        let mut v = c.ganancia.as_ref().map(|g| (**g).clone()).unwrap_or_default();
                        if let Some(q) = v.get_mut(i) {
                            let (_, mut curvas) = nucleo::fundidos::linea(c);
                            engine::curvas::llevar_curva(&mut curvas, q.0, f);
                            c.ganancia_curvas = (!curvas.is_empty()).then(|| Arc::new(curvas));
                            *q = (f, db);
                        }
                        v.sort_by_key(|q| q.0);
                        j = v.iter().position(|q| *q == (f, db)).unwrap_or(i);
                        c.ganancia = Some(Arc::new(v));
                    });
                    j
                });
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Punto(nuevo));
            }
            Arrastre::Marca(i) => {
                // Entre sus vecinos.
                let marcas = self.rust().marcas.clone();
                let sr = estado::con(|e| e.sr() as f64);
                let ant = if i > 0 { marcas[i - 1] } else { 0 };
                let sig = marcas.get(i + 1).copied().unwrap_or(u64::MAX);
                let f = ((s * sr).max(0.0) as u64).min(sig.saturating_sub(64)).max(ant + 64);
                self.as_mut().rust_mut().marca_nueva = Some(f);
            }
        }
        self.as_mut().redibujar();
    }

    fn soltar(mut self: Pin<&mut Self>) {
        let a = self.as_mut().rust_mut().arrastre.take();
        let nueva = self.as_mut().rust_mut().marca_nueva.take();
        match (a, nueva) {
            (Some(Arrastre::Marca(i)), Some(nuevo)) => {
                let marcas = self.rust().marcas.clone();
                let region = self.rust().region;
                estado::con(|e| {
                    let (Some((k, j)), Some(c)) = (region, self.clip(e)) else { return };
                    let Some(&viejo) = marcas.get(i) else { return };
                    if nuevo == viejo {
                        return;
                    }
                    let rel: Vec<(usize, usize)> = marcas
                        .iter()
                        .enumerate()
                        .map(|(m, &f)| {
                            let o = (f - c.offset) as usize;
                            (o, if m == i { (nuevo - c.offset) as usize } else { o })
                        })
                        .collect();
                    e.procesar_con(k, j, "estirada", move |c, nombre, dir, sr| nucleo::edicion::estirar_marcas(c, &rel, nombre, dir, sr));
                });
                if let Some(m) = self.as_mut().rust_mut().marcas.get_mut(i) {
                    *m = nuevo;
                }
            }
            (Some(_), _) => estado::con(|e| e.reconstruir()),
            _ => {}
        }
        self.as_mut().redibujar();
    }

    /// Doble clic: en ganancia borra el punto; en tiempo agrega un marcador.
    fn doble(mut self: Pin<&mut Self>, x: f64, y: f64) {
        match *self.modo() {
            1 => estado::con(|e| {
                if let Some(i) = self.punto_en(e, x, y) {
                    e.paso(false);
                    self.con_region(e, |c| {
                        let (mut v, curvas) = nucleo::fundidos::linea(c);
                        v.remove(i);
                        nucleo::fundidos::poner_linea(c, v, curvas);
                    });
                    e.reconstruir();
                }
            }),
            2 => {
                let sr = estado::con(|e| e.sr() as f64);
                let f = (self.s_de(x) * sr).max(0.0) as u64;
                let mut m = self.rust().marcas.clone();
                m.push(f);
                m.sort();
                self.as_mut().rust_mut().marcas = m;
            }
            _ => {}
        }
        self.as_mut().redibujar();
    }

    fn rueda(mut self: Pin<&mut Self>, x: f64, dx: f64, dy: f64, mods: i32) {
        let paso = if dy.abs() >= dx.abs() { dy } else { dx } / 120.0;
        if mods & 0x0400_0000 != 0 {
            let s = self.s_de(x);
            let z = (self.rust().zoom * if paso > 0.0 { 1.25 } else { 0.8 }).clamp(0.5, 200_000.0);
            self.as_mut().rust_mut().zoom = z;
            self.as_mut().rust_mut().desde = s - x / z;
        } else {
            let d = self.rust().desde - paso * 80.0 / self.rust().zoom;
            self.as_mut().rust_mut().desde = d;
        }
        self.as_mut().redibujar();
    }

    fn mirar(mut self: Pin<&mut Self>, x: f64, y: f64) {
        let c = estado::con(|e| {
            let c = self.clip(e)?;
            let sr = e.sr() as f64;
            let (r0, r1) = (self.x_de(c.offset as f64 / sr), self.x_de((c.offset + c.len) as f64 / sr));
            Some(if (x - r0).abs() <= 8.0 || (x - r1).abs() <= 8.0 {
                6
            } else if *self.modo() == 1 && self.punto_en(e, x, y).is_some() {
                18
            } else if *self.modo() == 2 && self.rust().marcas.iter().any(|&f| (self.x_de(f as f64 / sr) - x).abs() <= 5.0) {
                6
            } else {
                0
            })
        })
        .unwrap_or(0);
        if *self.cursor() != c {
            self.as_mut().set_cursor(c);
        }
    }
}
