//! Editor de audio (pestaña «Audio» del panel de abajo): la región de audio elegida sobre su archivo
//! completo, en dos carriles (izquierdo y derecho). Lo que queda fuera de la región se ve en gris y
//! se puede desplazar sin límite (antes del comienzo del archivo y después del final) para ver dónde
//! empieza la onda.
//! - **Recortar:** los tiradores de inicio y fin se arrastran sobre la onda (el audio no se mueve en
//!   la canción: al correr el inicio, la región empieza antes o después).
//! - **Ganancia:** puntos de la línea de ganancia de la región; clic agrega, arrastrar mueve, clic
//!   derecho o doble clic borra.
//! - **Tiempo:** marcadores en los ataques de la región (se ponen solos). Arrastrar uno estira solo lo
//!   que hay entre sus vecinos (sin cambiar el tono); doble clic agrega uno a mano; clic derecho lo
//!   quita. Al soltar se escribe el audio nuevo (Ctrl+Z vuelve).
//! - Rueda: desplazar; Ctrl+rueda: zoom donde está el mouse. Todo se deshace.
use crate::App;
use gtk::prelude::*;
use gtk::{Box as Caja, Label, Orientation, cairo, gdk, glib};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
};

const REGLA: f64 = 20.0;
/// Rango de la línea de ganancia (dB): abajo y arriba del carril.
const DB_MIN: f32 = -24.0;
const DB_MAX: f32 = 12.0;

#[derive(Clone, Copy, PartialEq)]
enum Arrastre {
    Inicio,
    Fin,
    Punto(usize),
    /// Un marcador de tiempo (índice).
    Marca(usize),
}

pub struct EditorAudio {
    pub raiz: Caja,
    area: gtk::DrawingArea,
    titulo: Label,
    info: Label,
    /// Píxeles por segundo y segundo del archivo en el borde izquierdo (puede ser negativo).
    zoom: Cell<f64>,
    offx: Cell<f64>,
    ganancia: gtk::ToggleButton,
    tiempo: gtk::ToggleButton,
    /// Marcadores de tiempo (frames del archivo) y, mientras se arrastra uno, dónde va.
    marcas: RefCell<Vec<u64>>,
    marca_nueva: Cell<Option<u64>>,
    arrastre: Cell<Option<Arrastre>>,
    original: RefCell<Option<engine::Clip>>,
    previa: Cell<Option<(usize, usize)>>,
    /// Encuadrar la región en cuanto el editor tenga su ancho.
    encuadrar: Cell<bool>,
    e: Rc<App>,
}

impl EditorAudio {
    pub fn nuevo(e: &Rc<App>) -> Rc<Self> {
        let raiz = Caja::new(Orientation::Vertical, 4);
        let barra = Caja::new(Orientation::Horizontal, 6);
        barra.set_margin_start(10);
        barra.set_margin_end(10);
        let titulo = Label::new(Some("Doble clic en una región de audio para editarla."));
        titulo.add_css_class("rack-titulo");
        barra.append(&titulo);
        let modos = Caja::new(Orientation::Horizontal, 0);
        modos.add_css_class("capsula");
        let recortar = gtk::ToggleButton::with_label("Recortar");
        recortar.set_tooltip_text(Some("Arrastra los tiradores de inicio y fin sobre la onda"));
        recortar.set_active(true);
        let ganancia = gtk::ToggleButton::with_label("Ganancia");
        ganancia.set_tooltip_text(Some("Puntos de la línea de ganancia: clic agrega, arrastrar mueve, clic derecho borra"));
        ganancia.set_group(Some(&recortar));
        let tiempo = gtk::ToggleButton::with_label("Tiempo");
        tiempo.set_tooltip_text(Some("Marcadores en los ataques: arrastrar uno estira solo lo que hay entre sus vecinos; doble clic agrega; clic derecho quita"));
        tiempo.set_group(Some(&recortar));
        modos.append(&recortar);
        modos.append(&ganancia);
        modos.append(&tiempo);
        barra.append(&modos);
        let ajustar = gtk::Button::with_label("Ajustar a la región");
        ajustar.add_css_class("chico");
        let todo = gtk::Button::with_label("Todo el archivo");
        todo.add_css_class("chico");
        let limpiar = gtk::Button::with_label("Quitar puntos");
        limpiar.add_css_class("chico");
        barra.append(&ajustar);
        barra.append(&todo);
        barra.append(&limpiar);
        let info = Label::new(None);
        info.add_css_class("info");
        info.set_hexpand(true);
        info.set_xalign(1.0);
        barra.append(&info);
        raiz.append(&barra);
        let area = gtk::DrawingArea::new();
        area.set_vexpand(true);
        area.set_hexpand(true);
        area.set_focusable(true);
        raiz.append(&area);
        let ed = Rc::new(Self { raiz, area, titulo, info, zoom: Cell::new(100.0), offx: Cell::new(0.0), ganancia, tiempo, marcas: RefCell::new(vec![]), marca_nueva: Cell::new(None), arrastre: Cell::new(None), original: RefCell::new(None), previa: Cell::new(None), encuadrar: Cell::new(false), e: e.clone() });
        let w = Rc::downgrade(&ed);
        ajustar.connect_clicked(move |_| {
            if let Some(ed) = w.upgrade() {
                ed.ajustar(false);
            }
        });
        let w = Rc::downgrade(&ed);
        todo.connect_clicked(move |_| {
            if let Some(ed) = w.upgrade() {
                ed.ajustar(true);
            }
        });
        // Al entrar al modo Tiempo, los marcadores se ponen en los ataques.
        let w = Rc::downgrade(&ed);
        ed.tiempo.connect_toggled(move |b| {
            if let Some(ed) = w.upgrade()
                && b.is_active()
            {
                ed.detectar_marcas();
            }
        });
        let w = Rc::downgrade(&ed);
        limpiar.connect_clicked(move |_| {
            let Some(ed) = w.upgrade() else { return };
            ed.e.paso(false);
            ed.con_region(|c| c.ganancia = None);
            ed.confirmar();
        });
        Self::conectar(&ed);
        ed
    }

    fn region(&self) -> Option<(usize, usize, engine::Clip)> {
        let (k, j) = self.e.region.get()?;
        let c = self.e.pistas.borrow().get(k)?.clips.get(j)?.clone();
        c.buf()?;
        Some((k, j, c))
    }

    /// Marcadores en los ataques de la región (frames del archivo).
    fn detectar_marcas(&self) {
        let Some((_, _, c)) = self.region() else {
            self.marcas.borrow_mut().clear();
            return;
        };
        let v = nucleo::edicion::tramo(&c).map(|t| engine::find_onsets(t, self.sr() as f32, 0.5)).unwrap_or_default();
        *self.marcas.borrow_mut() = v.into_iter().map(|a| c.offset + a as u64).filter(|&f| f > c.offset).collect();
        self.area.queue_draw();
    }

    /// El marcador `i` se soltó en `nuevo`: lo que hay entre sus vecinos se estira (los demás quedan
    /// fijos) y la región se reemplaza por el audio nuevo.
    fn mover_marca(&self, i: usize, nuevo: u64) {
        let Some((k, j, c)) = self.region() else { return };
        let marcas = self.marcas.borrow().clone();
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
        crate::region_ui::procesar_con(&self.e, k, j, "estirar entre marcadores", move |c, nombre, dir, sr| nucleo::edicion::estirar_marcas(c, &rel, nombre, dir, sr));
    }

    fn sr(&self) -> f64 {
        self.e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64)
    }

    fn x_de(&self, s: f64) -> f64 {
        (s - self.offx.get()) * self.zoom.get()
    }

    fn s_de(&self, x: f64) -> f64 {
        x / self.zoom.get() + self.offx.get()
    }

    fn y_db(&self, db: f32, alto: f64) -> f64 {
        let t = ((db - DB_MIN) / (DB_MAX - DB_MIN)).clamp(0.0, 1.0) as f64;
        alto - 4.0 - t * (alto - REGLA - 8.0)
    }

    fn db_y(&self, y: f64, alto: f64) -> f32 {
        let t = ((alto - 4.0 - y) / (alto - REGLA - 8.0)).clamp(0.0, 1.0) as f32;
        DB_MIN + t * (DB_MAX - DB_MIN)
    }

    fn con_region(&self, f: impl FnOnce(&mut engine::Clip)) {
        let Some((k, j)) = self.e.region.get() else { return };
        if let Some(c) = self.e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            f(c);
        }
        self.area.queue_draw();
    }

    fn confirmar(&self) {
        self.e.cambios.set(true);
        self.e.reconstruir();
        let f = self.e.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        self.area.queue_draw();
    }

    /// Encuadra la región (con un margen) o el archivo entero.
    fn ajustar(&self, archivo: bool) {
        let Some((_, _, c)) = self.region() else { return };
        let sr = self.sr();
        let largo_archivo = c.buf().map_or(0, |b| b.frames.len()) as f64 / sr;
        let (a, b) = if archivo { (0.0, largo_archivo) } else { (c.offset as f64 / sr, (c.offset + c.len) as f64 / sr) };
        let margen = (b - a).max(0.05) * 0.08;
        let ancho = self.area.width().max(200) as f64;
        self.zoom.set(ancho / (b - a + 2.0 * margen));
        self.offx.set(a - margen);
        self.area.queue_draw();
    }

    pub fn tick(&self) {
        let r = self.region().map(|(k, j, _)| (k, j));
        if r != self.previa.get() {
            self.previa.set(r);
            match self.region() {
                Some((k, _, c)) => {
                    let nombre = c.buf().map(|b| std::path::Path::new(&b.file).file_stem().map_or(b.file.clone(), |s| s.to_string_lossy().to_string())).unwrap_or_default();
                    let pista = self.e.pistas.borrow().get(k).map(|p| p.nombre.clone()).unwrap_or_default();
                    self.titulo.set_text(&format!("AUDIO · {pista} · {nombre}"));
                    self.encuadrar.set(true);
                    if self.tiempo.is_active() {
                        self.detectar_marcas();
                    } else {
                        self.marcas.borrow_mut().clear();
                    }
                }
                None => self.titulo.set_text("Doble clic en una región de audio para editarla."),
            }
        }
        if self.encuadrar.get() && self.area.width() > 100 {
            self.encuadrar.set(false);
            self.ajustar(false);
        }
        if let Some((_, _, c)) = self.region() {
            let sr = self.sr();
            self.info.set_text(&format!("inicio {:.2} s · largo {:.2} s · archivo {:.2} s · {} puntos", c.offset as f64 / sr, c.len as f64 / sr, c.buf().map_or(0, |b| b.frames.len()) as f64 / sr, c.ganancia.as_ref().map_or(0, |g| g.len())));
            if self.e.motor.as_ref().is_some_and(|m| m.motor.playing.load(Relaxed)) {
                self.area.queue_draw();
            }
        }
    }

    fn conectar(ed: &Rc<Self>) {
        let w = Rc::downgrade(ed);
        ed.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(ed) = w.upgrade() {
                ed.dibujar(cr, ancho as f64, alto as f64);
            }
        });
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(ed);
        gesto.connect_drag_begin(move |_, x, y| {
            if let Some(ed) = w.upgrade() {
                ed.area.grab_focus();
                ed.presionar(x, y);
            }
        });
        let w = Rc::downgrade(ed);
        gesto.connect_drag_update(move |g, dx, dy| {
            if let Some(ed) = w.upgrade() {
                let (x0, y0) = g.start_point().unwrap_or((0.0, 0.0));
                ed.arrastrar(x0 + dx, y0 + dy);
            }
        });
        let w = Rc::downgrade(ed);
        gesto.connect_drag_end(move |_, _, _| {
            if let Some(ed) = w.upgrade()
                && let Some(Arrastre::Marca(i)) = ed.arrastre.get()
            {
                ed.arrastre.set(None);
                if let Some(n) = ed.marca_nueva.take()
                    && let Some((_, _, c)) = ed.region()
                {
                    ed.mover_marca(i, n);
                    // El audio nuevo empieza al principio de su archivo: los marcadores pasan a
                    // contarse desde ahí, con el movido en su lugar nuevo.
                    let nuevas: Vec<u64> = ed.marcas.borrow().iter().enumerate().map(|(m, &f)| if m == i { n } else { f } - c.offset).collect();
                    *ed.marcas.borrow_mut() = nuevas;
                }
                ed.area.queue_draw();
                return;
            }
            if let Some(ed) = w.upgrade()
                && ed.arrastre.take().is_some()
            {
                ed.original.borrow_mut().take();
                ed.confirmar();
            }
        });
        ed.area.add_controller(gesto);
        // Clic derecho o doble clic sobre un punto: borrarlo.
        let clic = gtk::GestureClick::new();
        clic.set_button(0);
        let w = Rc::downgrade(ed);
        clic.connect_pressed(move |g, n, x, y| {
            let Some(ed) = w.upgrade() else { return };
            if ed.tiempo.is_active() {
                let sr = ed.sr();
                if g.current_button() == 3 {
                    if let Some(Arrastre::Marca(i)) = ed.zona(x, y) {
                        ed.marcas.borrow_mut().remove(i);
                        ed.arrastre.set(None);
                        ed.area.queue_draw();
                    }
                } else if n == 2
                    && let Some((_, _, c)) = ed.region()
                {
                    let f = (ed.s_de(x) * sr).round().max(0.0) as u64;
                    if f > c.offset && f < c.offset + c.len {
                        let mut m = ed.marcas.borrow_mut();
                        m.push(f);
                        m.sort();
                        m.dedup();
                    }
                    ed.arrastre.set(None);
                    ed.area.queue_draw();
                }
                return;
            }
            if (g.current_button() == 3 || n == 2) && ed.ganancia.is_active()
                && let Some(i) = ed.punto_en(x, y)
            {
                ed.arrastre.set(None);
                ed.e.paso(false);
                ed.con_region(|c| {
                    let mut v = c.ganancia.as_deref().cloned().unwrap_or_default();
                    if i < v.len() {
                        v.remove(i);
                    }
                    c.ganancia = (!v.is_empty()).then(|| Arc::new(v));
                });
                ed.confirmar();
            }
        });
        ed.area.add_controller(clic);
        // Rueda: desplazar (sin límite); Ctrl: zoom donde está el mouse.
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let pos = Rc::new(Cell::new(0.0));
        let mov = gtk::EventControllerMotion::new();
        {
            let pos = pos.clone();
            let w = Rc::downgrade(ed);
            mov.connect_motion(move |_, x, y| {
                pos.set(x);
                if let Some(ed) = w.upgrade() {
                    let nombre = match ed.zona(x, y) {
                        Some(Arrastre::Inicio | Arrastre::Fin) => "col-resize",
                        Some(Arrastre::Punto(_)) => "move",
                        Some(Arrastre::Marca(_)) => "col-resize",
                        None if ed.ganancia.is_active() => "crosshair",
                        None => "default",
                    };
                    ed.area.set_cursor_from_name(Some(nombre));
                }
            });
        }
        ed.area.add_controller(mov);
        let w = Rc::downgrade(ed);
        rueda.connect_scroll(move |c, dx, dy| {
            let Some(ed) = w.upgrade() else { return glib::Propagation::Proceed };
            if c.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) {
                let x = pos.get();
                let s = ed.s_de(x);
                let z = (ed.zoom.get() * if dy < 0.0 { 1.25 } else { 0.8 }).clamp(2.0, 200_000.0);
                ed.zoom.set(z);
                ed.offx.set(s - x / z);
            } else {
                let d = if dx != 0.0 { dx } else { dy };
                ed.offx.set(ed.offx.get() + d * 60.0 / ed.zoom.get());
            }
            ed.area.queue_draw();
            glib::Propagation::Stop
        });
        ed.area.add_controller(rueda);
    }

    /// Qué hay bajo el mouse: un tirador de la región o un punto de ganancia.
    fn zona(&self, x: f64, y: f64) -> Option<Arrastre> {
        let (_, _, c) = self.region()?;
        let sr = self.sr();
        if self.ganancia.is_active() {
            return self.punto_en(x, y).map(Arrastre::Punto);
        }
        if self.tiempo.is_active() {
            return self.marcas.borrow().iter().position(|&f| (self.x_de(f as f64 / sr) - x).abs() <= 6.0).map(Arrastre::Marca);
        }
        let (xa, xb) = (self.x_de(c.offset as f64 / sr), self.x_de((c.offset + c.len) as f64 / sr));
        if (x - xa).abs() <= 7.0 {
            Some(Arrastre::Inicio)
        } else if (x - xb).abs() <= 7.0 {
            Some(Arrastre::Fin)
        } else {
            None
        }
    }

    fn punto_en(&self, x: f64, y: f64) -> Option<usize> {
        let (_, _, c) = self.region()?;
        let alto = self.area.height() as f64;
        let sr = self.sr();
        c.ganancia.as_deref()?.iter().position(|&(f, db)| (self.x_de(f as f64 / sr) - x).abs() <= 6.0 && (self.y_db(db, alto) - y).abs() <= 6.0)
    }

    fn presionar(&self, x: f64, y: f64) {
        let Some((_, _, c)) = self.region() else { return };
        let sr = self.sr();
        let alto = self.area.height() as f64;
        match self.zona(x, y) {
            Some(Arrastre::Marca(i)) => {
                self.marca_nueva.set(self.marcas.borrow().get(i).copied());
                self.arrastre.set(Some(Arrastre::Marca(i)));
            }
            Some(z) => {
                self.e.paso(false);
                *self.original.borrow_mut() = Some(c);
                self.arrastre.set(Some(z));
            }
            None if self.ganancia.is_active() && y > REGLA => {
                // Punto nuevo en la línea, dentro de la región.
                let f = (self.s_de(x) * sr).round().max(0.0) as u64;
                if f < c.offset || f > c.offset + c.len {
                    return;
                }
                self.e.paso(false);
                let db = self.db_y(y, alto);
                let mut v = c.ganancia.as_deref().cloned().unwrap_or_default();
                v.push((f, db));
                v.sort_by_key(|p| p.0);
                let i = v.iter().position(|p| p.0 == f).unwrap_or(0);
                self.con_region(|c| c.ganancia = Some(Arc::new(v)));
                *self.original.borrow_mut() = self.region().map(|r| r.2);
                self.arrastre.set(Some(Arrastre::Punto(i)));
            }
            None => {}
        }
    }

    fn arrastrar(&self, x: f64, y: f64) {
        let Some(z) = self.arrastre.get() else { return };
        // Marcador: entre sus vecinos (o los bordes de la región), con 10 ms de margen.
        if let Arrastre::Marca(i) = z {
            let Some((_, _, c)) = self.region() else { return };
            let sr = self.sr();
            let margen = (0.01 * sr) as u64;
            let m = self.marcas.borrow();
            let antes = if i == 0 { c.offset } else { m[i - 1] } + margen;
            let despues = m.get(i + 1).copied().unwrap_or(c.offset + c.len).saturating_sub(margen);
            let f = (self.s_de(x) * sr).round().max(0.0) as u64;
            self.marca_nueva.set(Some(f.clamp(antes.min(despues), despues.max(antes))));
            self.area.queue_draw();
            return;
        }
        let Some(o) = self.original.borrow().clone() else { return };
        let sr = self.sr();
        let alto = self.area.height() as f64;
        let total = o.buf().map_or(0, |b| b.frames.len()) as i64;
        let min = (0.01 * sr) as i64;
        let f = (self.s_de(x) * sr).round() as i64;
        match z {
            // El inicio va desde el comienzo del archivo hasta cerca del fin; la región se corre
            // en la canción lo mismo, así el audio queda en su lugar.
            Arrastre::Inicio => {
                let nuevo = f.clamp(0, (o.offset + o.len) as i64 - min);
                let d = (nuevo - o.offset as i64).max(-(o.start as i64));
                self.con_region(|c| {
                    c.offset = (o.offset as i64 + d) as u64;
                    c.start = (o.start as i64 + d) as u64;
                    c.len = (o.len as i64 - d) as u64;
                    c.fade_in = c.fade_in.min(c.len / 2);
                });
            }
            Arrastre::Fin => {
                let fin = f.clamp(o.offset as i64 + min, total);
                self.con_region(|c| {
                    c.len = (fin - o.offset as i64) as u64;
                    c.fade_out = c.fade_out.min(c.len / 2);
                });
            }
            Arrastre::Punto(i) => {
                let fr = f.clamp(o.offset as i64, (o.offset + o.len) as i64) as u64;
                let db = self.db_y(y, alto);
                let mut v = o.ganancia.as_deref().cloned().unwrap_or_default();
                if let Some(p) = v.get_mut(i) {
                    *p = (fr, db);
                }
                v.sort_by_key(|p| p.0);
                if let Some(nuevo) = v.iter().position(|p| *p == (fr, db)) {
                    self.arrastre.set(Some(Arrastre::Punto(nuevo)));
                    if let Some(orig) = self.original.borrow_mut().as_mut() {
                        orig.ganancia = Some(Arc::new(v.clone()));
                    }
                }
                self.con_region(|c| c.ganancia = Some(Arc::new(v)));
            }
            Arrastre::Marca(_) => {}
        }
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        cr.set_source_rgb(0.075, 0.08, 0.095);
        let _ = cr.paint();
        let Some((k, _, c)) = self.region() else {
            cr.set_source_rgba(0.62, 0.62, 0.62, 1.0);
            texto(cr, 16.0, 40.0, "Doble clic en una región de audio del arreglo para verla aquí.", 11.0);
            return;
        };
        let Some(buf) = c.buf() else { return };
        let sr = self.sr();
        let color = self.e.pistas.borrow().get(k).map_or(0x6DB4F2, |p| p.color);
        let (r, g, b) = (((color >> 16) & 255) as f64 / 255.0, ((color >> 8) & 255) as f64 / 255.0, (color & 255) as f64 / 255.0);
        let total = buf.frames.len() as f64;
        let (fa, fb) = (c.offset as f64, (c.offset + c.len) as f64);
        // Fuera del archivo: rayado tenue.
        let (x_ini, x_fin) = (self.x_de(0.0), self.x_de(total / sr));
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.025);
        if x_ini > 0.0 {
            cr.rectangle(0.0, REGLA, x_ini, alto - REGLA);
        }
        if x_fin < ancho {
            cr.rectangle(x_fin, REGLA, ancho - x_fin, alto - REGLA);
        }
        let _ = cr.fill();
        // Regla en segundos del archivo.
        cr.set_source_rgb(0.12, 0.13, 0.155);
        cr.rectangle(0.0, 0.0, ancho, REGLA);
        let _ = cr.fill();
        let paso = [0.001, 0.005, 0.01, 0.05, 0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0].into_iter().find(|p| p * self.zoom.get() >= 70.0).unwrap_or(120.0);
        let mut t = (self.offx.get() / paso).floor() * paso;
        while self.x_de(t) < ancho {
            let x = self.x_de(t);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
            cr.rectangle(x, REGLA, 1.0, alto - REGLA);
            let _ = cr.fill();
            cr.set_source_rgba(0.74, 0.74, 0.74, 1.0);
            texto(cr, x + 3.0, 14.0, &if paso < 1.0 { format!("{t:.3}") } else { format!("{t:.0} s") }, 9.0);
            t += paso;
        }
        // Dos carriles: izquierdo y derecho.
        let carril = (alto - REGLA) / 2.0;
        for canal in 0..2 {
            let medio = REGLA + carril * (canal as f64 + 0.5);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
            cr.rectangle(0.0, medio, ancho, 1.0);
            if canal == 1 {
                cr.rectangle(0.0, REGLA + carril, ancho, 1.0);
            }
            let _ = cr.fill();
            cr.set_source_rgba(0.62, 0.62, 0.62, 0.8);
            texto(cr, 4.0, REGLA + carril * canal as f64 + 12.0, if canal == 0 { "L" } else { "R" }, 9.0);
            let amp = carril / 2.0 - 4.0;
            let por_px = sr / self.zoom.get();
            // Cada columna: su tramo (de pico a pico) y si cae dentro de la región. Se pinta como
            // dos máscaras (dentro y fuera), no columna por columna (ver `crate::onda`).
            let cols: Vec<Option<(f64, f64, bool)>> = (0..(ancho as i64))
                .map(|px| {
                    let f0 = self.s_de(px as f64) * sr;
                    let f1 = f0 + por_px;
                    if f1 < 0.0 || f0 >= total {
                        return None;
                    }
                    let (i0, i1) = (f0.max(0.0) as usize, (f1.min(total) as usize).max(f0.max(0.0) as usize + 1).min(buf.frames.len()));
                    // Hasta 64 lecturas por columna (rápido aunque se vea el archivo entero).
                    let salto = ((i1 - i0) / 64).max(1);
                    let (mut mn, mut mx) = (0f32, 0f32);
                    let mut i = i0;
                    while i < i1 {
                        let s = buf.frames[i][canal];
                        mn = mn.min(s);
                        mx = mx.max(s);
                        i += salto;
                    }
                    let (y0, y1) = (medio - mx as f64 * c.gain as f64 * amp, medio - mn as f64 * c.gain as f64 * amp);
                    Some((y0, y1.max(y0 + 1.0), f0 >= fa && f0 < fb))
                })
                .collect();
            let esc = self.area.scale_factor().max(1) as f64;
            for dentro in [false, true] {
                if dentro {
                    cr.set_source_rgba((r * 1.25).min(1.0), (g * 1.25).min(1.0), (b * 1.25).min(1.0), 0.95);
                } else {
                    cr.set_source_rgba(0.55, 0.57, 0.62, 0.35);
                }
                crate::onda::columnas(cr, esc, 0, cols.len() as i64, REGLA + carril * canal as f64, REGLA + carril * (canal as f64 + 1.0), |x, _| {
                    cols.get(x as usize).copied().flatten().filter(|c| c.2 == dentro).map(|c| (c.0, c.1))
                });
            }
        }
        // La región: tinte, bordes y tiradores.
        let (xa, xb) = (self.x_de(fa / sr), self.x_de(fb / sr));
        cr.set_source_rgba(r, g, b, 0.07);
        cr.rectangle(xa, REGLA, xb - xa, alto - REGLA);
        let _ = cr.fill();
        for (x, nombre) in [(xa, "Inicio"), (xb, "Fin")] {
            cr.set_source_rgb(0.95, 0.95, 0.95);
            cr.rectangle(x - 1.0, REGLA, 2.0, alto - REGLA);
            let _ = cr.fill();
            let tx = if nombre == "Inicio" { x } else { x - 46.0 };
            cr.set_source_rgb(r, g, b);
            cr.rectangle(tx, REGLA, 46.0, 15.0);
            let _ = cr.fill();
            cr.set_source_rgb(1.0, 1.0, 1.0);
            texto(cr, tx + 6.0, REGLA + 11.0, nombre, 9.0);
        }
        // Fundidos.
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.7);
        cr.set_line_width(1.0);
        if c.fade_in > 0 {
            cr.move_to(xa, alto);
            cr.line_to(self.x_de((fa + c.fade_in as f64) / sr), REGLA + 15.0);
            let _ = cr.stroke();
        }
        if c.fade_out > 0 {
            cr.move_to(xb, alto);
            cr.line_to(self.x_de((fb - c.fade_out as f64) / sr), REGLA + 15.0);
            let _ = cr.stroke();
        }
        // Línea de ganancia con sus puntos (siempre visible; se edita en el modo Ganancia).
        let base_db = if c.gain <= 0.0 { DB_MIN } else { 20.0 * c.gain.log10() };
        let puntos: Vec<(u64, f32)> = c.ganancia.as_deref().cloned().unwrap_or_default();
        cr.set_source_rgba(1.0, 0.82, 0.35, if self.ganancia.is_active() { 0.95 } else { 0.45 });
        cr.set_line_width(1.6);
        if puntos.is_empty() {
            cr.move_to(xa, self.y_db(base_db, alto));
            cr.line_to(xb, self.y_db(base_db, alto));
        } else {
            cr.move_to(xa, self.y_db(puntos[0].1, alto));
            for &(f, db) in &puntos {
                cr.line_to(self.x_de(f as f64 / sr), self.y_db(db, alto));
            }
            cr.line_to(xb, self.y_db(puntos[puntos.len() - 1].1, alto));
        }
        let _ = cr.stroke();
        for &(f, db) in &puntos {
            cr.arc(self.x_de(f as f64 / sr), self.y_db(db, alto), 4.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
        // Marcadores de tiempo: líneas con su tirador arriba; el que se arrastra, en su lugar nuevo
        // (el de antes queda tenue).
        if self.tiempo.is_active() {
            let arr = match self.arrastre.get() {
                Some(Arrastre::Marca(i)) => Some(i),
                _ => None,
            };
            for (i, &f) in self.marcas.borrow().iter().enumerate() {
                let x = self.x_de(f as f64 / sr);
                if arr == Some(i) {
                    cr.set_source_rgba(0.95, 0.75, 0.3, 0.3);
                    cr.rectangle(x - 0.5, REGLA, 1.0, alto - REGLA);
                    let _ = cr.fill();
                    if let Some(n) = self.marca_nueva.get() {
                        let xn = self.x_de(n as f64 / sr);
                        cr.set_source_rgb(0.98, 0.78, 0.3);
                        cr.rectangle(xn - 1.0, REGLA, 2.0, alto - REGLA);
                        let _ = cr.fill();
                        cr.move_to(xn - 6.0, REGLA);
                        cr.line_to(xn + 6.0, REGLA);
                        cr.line_to(xn, REGLA + 9.0);
                        cr.close_path();
                        let _ = cr.fill();
                    }
                    continue;
                }
                cr.set_source_rgba(0.95, 0.75, 0.3, 0.85);
                cr.rectangle(x - 0.5, REGLA, 1.0, alto - REGLA);
                let _ = cr.fill();
                cr.move_to(x - 5.0, REGLA);
                cr.line_to(x + 5.0, REGLA);
                cr.line_to(x, REGLA + 8.0);
                cr.close_path();
                let _ = cr.fill();
            }
        }
        // Cursor de reproducción (en tiempo del archivo).
        if let Some(m) = &self.e.motor {
            let pos = m.motor.pos.load(Relaxed) as f64 - c.origin() as f64;
            let x = self.x_de(pos / sr);
            if (0.0..ancho).contains(&x) {
                cr.set_source_rgb(0.95, 0.95, 0.95);
                cr.rectangle(x, 0.0, 1.5, alto);
                let _ = cr.fill();
            }
        }
    }
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64) {
    cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(tam);
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}
