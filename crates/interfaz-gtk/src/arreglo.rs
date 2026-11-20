//! El arreglo, dibujado a mano en un solo lienzo: cabeceras de pista, regla de compases, carriles,
//! regiones con su onda (de los picos precalculados del motor) y el loop. Se dibuja solo lo visible,
//! con desplazamiento y zoom propios, así no hay límite de tamaño por larga que sea la canción. El
//! cursor de reproducción es una línea aparte que se mueve sin volver a dibujar las ondas.
use crate::App;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};
use std::{
    cell::{Cell, RefCell},
    f64::consts::PI,
    rc::Rc,
    sync::atomic::Ordering::Relaxed,
};

/// Qué hace un arrastre con el puntero sobre una región.
#[derive(Clone, Copy, PartialEq)]
enum Modo {
    Mover,
    Inicio,
    Fin,
    /// Fundidos: desde las esquinas de arriba (la barra del título).
    FundidoEntrada,
    FundidoSalida,
}

/// Arrastre en curso: la región (pista e índice), qué se hace y cómo estaba al empezar.
struct Arrastre {
    pista: usize,
    region: usize,
    modo: Modo,
    original: engine::Clip,
    y0: f64,
}

/// Distancia (px) al borde de una región para recortarla en vez de moverla.
const BORDE: f64 = 7.0;

/// Ancho de las cabeceras y alto de la regla (px); cada pista tiene su alto (`Pista::alto`).
pub const CABECERA: f64 = 220.0;
/// Donde empiezan los botones R · FX · I · A · M · S de la cabecera (deja lugar al vúmetro).
const BOTONES: f64 = CABECERA - 184.0;
pub const REGLA: f64 = 26.0;

/// Automatización que se está editando: pista, punto que se arrastra (si hay) y último tiempo del
/// lápiz.
struct AutoArrastre {
    pista: usize,
    punto: Option<usize>,
    ultimo: Option<u64>,
}

pub struct Arreglo {
    pub raiz: gtk::Overlay,
    area: gtk::DrawingArea,
    cursor: gtk::Box,
    /// Capa de los vúmetros de las pistas (se redibuja sola, sin repintar el arreglo).
    vus: gtk::DrawingArea,
    hadj: gtk::Adjustment,
    /// Píxeles por segundo, desplazamiento vertical y última x del mouse (para el zoom).
    pub zoom: Cell<f64>,
    offy: Cell<f64>,
    mouse_x: Cell<f64>,
    mouse_y: Cell<f64>,
    arrastre: RefCell<Option<Arrastre>>,
    auto: RefCell<Option<AutoArrastre>>,
    /// Arrastre en la regla: desde qué segundo (marca el rango del loop).
    regla: Cell<Option<f64>>,
    e: Rc<App>,
}

fn rgb(c: u32) -> (f64, f64, f64) {
    (((c >> 16) & 255) as f64 / 255.0, ((c >> 8) & 255) as f64 / 255.0, (c & 255) as f64 / 255.0)
}

fn redondeado(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64, negrita: bool) {
    cr.select_font_face("Noto Sans", cairo::FontSlant::Normal, if negrita { cairo::FontWeight::Bold } else { cairo::FontWeight::Normal });
    cr.set_font_size(tam);
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

impl Arreglo {
    pub fn new(e: Rc<App>) -> Rc<Self> {
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_focusable(true);
        let hadj = gtk::Adjustment::new(0.0, 0.0, 1.0, 40.0, 400.0, 1.0);
        let barra = gtk::Scrollbar::new(gtk::Orientation::Horizontal, Some(&hadj));
        barra.set_margin_start(CABECERA as i32);
        let columna = gtk::Box::new(gtk::Orientation::Vertical, 0);
        columna.append(&area);
        columna.append(&barra);
        let raiz = gtk::Overlay::new();
        raiz.set_child(Some(&columna));
        raiz.add_css_class("arreglo");
        let cursor = gtk::Box::new(gtk::Orientation::Vertical, 0);
        cursor.add_css_class("cursor-reproduccion");
        cursor.set_size_request(2, -1);
        cursor.set_halign(gtk::Align::Start);
        cursor.set_valign(gtk::Align::Fill);
        cursor.set_can_target(false);
        cursor.set_margin_bottom(14);
        raiz.add_overlay(&cursor);
        let vus = gtk::DrawingArea::new();
        vus.set_size_request(12, -1);
        vus.set_halign(gtk::Align::Start);
        vus.set_valign(gtk::Align::Fill);
        vus.set_margin_start(CABECERA as i32 - 14);
        vus.set_margin_bottom(14);
        vus.set_can_target(false);
        raiz.add_overlay(&vus);
        let a = Rc::new(Self { raiz, area, cursor, vus, hadj, zoom: Cell::new(40.0), offy: Cell::new(0.0), mouse_x: Cell::new(0.0), mouse_y: Cell::new(0.0), arrastre: RefCell::new(None), auto: RefCell::new(None), regla: Cell::new(None), e });
        Self::conectar(&a);
        a
    }

    fn conectar(a: &Rc<Self>) {
        let w = Rc::downgrade(a);
        a.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(a) = w.upgrade() {
                a.dibujar(cr, ancho as f64, alto as f64);
                a.vus.queue_draw();
            }
        });
        // Clic derecho sobre una región: su menú de ediciones.
        let derecho = gtk::GestureClick::new();
        derecho.set_button(3);
        let w = Rc::downgrade(a);
        derecho.connect_pressed(move |_, _, x, y| {
            let Some(a) = w.upgrade() else { return };
            if x > CABECERA && y > REGLA
                && let Some((k, j, _)) = a.region_en(x, y)
            {
                a.e.elegida.set(Some(k));
                a.e.region.set(Some((k, j)));
                a.area.queue_draw();
                crate::region_ui::menu(&a.e, k, j, &a.area, x, y);
            }
        });
        a.area.add_controller(derecho);
        // Doble clic sobre el nombre de la pista: cambiarle el nombre.
        let doble = gtk::GestureClick::new();
        let w = Rc::downgrade(a);
        doble.connect_pressed(move |_, n, x, y| {
            let Some(a) = w.upgrade() else { return };
            // Doble clic en la regla, dentro del loop: quitarlo.
            if n == 2 && y < REGLA && x > CABECERA
                && let Some(m) = &a.e.motor
            {
                let t = a.tiempo_en(x) * a.sr();
                if (m.motor.loop_start.load(Relaxed) as f64..=m.motor.loop_end.load(Relaxed) as f64).contains(&t) {
                    let _ = a.area.activate_action("app.quitar-loop", None);
                }
                return;
            }
            // Doble clic en una región MIDI: elegirla y abrir el piano roll.
            if n == 2 && x > CABECERA
                && let Some((k, j, _)) = a.region_en(x, y)
                && a.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).is_some_and(|c| c.notes().is_some())
            {
                a.e.region.set(Some((k, j)));
                a.area.queue_draw();
                let _ = a.area.activate_action("app.abrir-editor", None);
                return;
            }
            // Doble clic en un lugar vacío de una pista de instrumento: región MIDI nueva de un compás.
            if n == 2 && x > CABECERA && y > REGLA
                && let Some((k, _, _)) = a.pista_en(y)
                && a.e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento)
            {
                let (nm, d) = a.e.metrica.get();
                let compas = 60.0 / a.e.bpm.get() as f64 * 4.0 / d as f64 * nm as f64 * a.sr();
                let inicio = ((a.tiempo_en(x) * a.sr() / compas).floor() * compas) as u64;
                a.e.paso(false);
                let j = {
                    let mut pistas = a.e.pistas.borrow_mut();
                    let p = &mut pistas[k];
                    p.clips.push(engine::Clip::new(engine::Source::Midi(std::sync::Arc::new(vec![])), inicio, compas as u64));
                    p.clips.sort_by_key(|c| c.start);
                    p.clips.iter().position(|c| c.start == inicio && c.notes().is_some_and(|n| n.is_empty())).unwrap_or(0)
                };
                a.e.region.set(Some((k, j)));
                a.e.cambios.set(true);
                a.e.reconstruir();
                a.area.queue_draw();
                let _ = a.area.activate_action("app.abrir-editor", None);
                return;
            }
            if n == 2 && x < CABECERA && y > REGLA
                && let Some((_, y0, _)) = a.pista_en(y)
                && y < y0 + 34.0
            {
                let _ = a.area.activate_action("app.renombrar", None);
            }
        });
        a.area.add_controller(doble);
        let w = Rc::downgrade(a);
        a.vus.set_draw_func(move |_, cr, _, alto| {
            if let Some(a) = w.upgrade() {
                a.dibujar_vus(cr, alto as f64);
            }
        });
        let w = Rc::downgrade(a);
        a.hadj.connect_value_changed(move |_| {
            if let Some(a) = w.upgrade() {
                a.area.queue_draw();
            }
        });
        let w = Rc::downgrade(a);
        a.area.connect_resize(move |_, _, _| {
            if let Some(a) = w.upgrade() {
                a.actualizar_rango();
            }
        });
        // Mouse: la x para el zoom.
        let mov = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(a);
        mov.connect_motion(move |_, x, y| {
            if let Some(a) = w.upgrade() {
                a.mouse_x.set(x);
                a.mouse_y.set(y);
            }
        });
        a.area.add_controller(mov);
        // Rueda: vertical; Mayús (o rueda horizontal): de lado; Ctrl: zoom donde está el mouse.
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let w = Rc::downgrade(a);
        rueda.connect_scroll(move |c, dx, dy| {
            let Some(a) = w.upgrade() else { return glib::Propagation::Proceed };
            let m = c.current_event_state();
            if m.contains(gdk::ModifierType::CONTROL_MASK) && a.mouse_x.get() < CABECERA {
                // Ctrl+rueda sobre las cabeceras: alto de esa pista (con Mayús, de todas).
                let d = if dy < 0.0 { 12.0 } else { -12.0 };
                let todas = m.contains(gdk::ModifierType::SHIFT_MASK);
                let k = a.pista_en(a.mouse_y.get()).map(|(k, _, _)| k);
                for (i, p) in a.e.pistas.borrow_mut().iter_mut().enumerate() {
                    if todas || Some(i) == k {
                        p.alto = (p.alto + d as f32).clamp(nucleo::pista::ALTO_MIN, nucleo::pista::ALTO_MAX);
                    }
                }
                a.e.cambios.set(true);
                a.area.queue_draw();
            } else if m.contains(gdk::ModifierType::CONTROL_MASK) {
                a.zoom_por(if dy < 0.0 { 1.25 } else { 0.8 }, Some(a.mouse_x.get()));
            } else if m.contains(gdk::ModifierType::SHIFT_MASK) || dx.abs() > dy.abs() {
                let d = if dx.abs() > dy.abs() { dx } else { dy };
                a.hadj.set_value(a.hadj.value() + d * 60.0);
            } else {
                let total: f64 = a.e.pistas.borrow().iter().map(|p| p.alto as f64).sum();
                let max = (total - (a.area.height() as f64 - REGLA) + 40.0).max(0.0);
                a.offy.set((a.offy.get() + dy * 40.0).clamp(0.0, max));
                a.area.queue_draw();
            }
            glib::Propagation::Stop
        });
        a.area.add_controller(rueda);
        // Presionar y arrastrar: en la regla lleva el cursor; en una cabecera elige la pista (o M /
        // S); sobre una región actúa la herramienta (puntero: mover o recortar desde un borde;
        // cuchilla: dividir; goma: borrar; silenciar); en un lugar vacío elige la pista y lleva el
        // cursor.
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(a);
        gesto.connect_drag_begin(move |_, x, y| {
            if let Some(a) = w.upgrade() {
                a.area.grab_focus();
                a.presionar(x, y);
            }
        });
        let w = Rc::downgrade(a);
        gesto.connect_drag_update(move |g, dx, dy| {
            if let Some(a) = w.upgrade() {
                let (x0, y0) = g.start_point().unwrap_or((0.0, 0.0));
                // En la regla: arrastrar marca el rango del loop (con imán a la rejilla).
                if let Some(t0) = a.regla.get() {
                    if dx.abs() > 4.0 {
                        a.marcar_loop(t0, a.tiempo_en(x0 + dx));
                    }
                    return;
                }
                if !a.arrastrar_auto(x0 + dx, y0 + dy) {
                    a.arrastrar(dx, dy);
                }
            }
        });
        let w = Rc::downgrade(a);
        gesto.connect_drag_end(move |_, _, _| {
            let Some(a) = w.upgrade() else { return };
            a.regla.set(None);
            let region = a.arrastre.borrow_mut().take().is_some();
            let auto = a.auto.borrow_mut().take().is_some();
            if region || auto {
                a.e.reconstruir();
                a.actualizar_rango();
            }
        });
        a.area.add_controller(gesto);
        // Al pasar sobre el borde de una región con el puntero: cursor de recortar.
        let mov2 = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(a);
        mov2.connect_motion(move |_, x, y| {
            let Some(a) = w.upgrade() else { return };
            let nombre = match (a.e.herramienta.get(), a.region_en(x, y)) {
                (0, Some((_, _, Modo::FundidoEntrada | Modo::FundidoSalida))) => "e-resize",
                (0, Some((_, _, m))) if m != Modo::Mover => "col-resize",
                (0, Some(_)) => "grab",
                (1, Some(_)) => "crosshair",
                (2 | 3, Some(_)) => "pointer",
                _ => "default",
            };
            a.area.set_cursor_from_name(Some(nombre));
        });
        a.area.add_controller(mov2);
    }

    /// La pista bajo la y: índice, y de arriba y alto (cada pista tiene su alto).
    fn pista_en(&self, y: f64) -> Option<(usize, f64, f64)> {
        if y < REGLA {
            return None;
        }
        let mut y0 = REGLA - self.offy.get();
        for (k, p) in self.e.pistas.borrow().iter().enumerate() {
            let h = p.alto as f64;
            if y >= y0 && y < y0 + h {
                return Some((k, y0, h));
            }
            y0 += h;
        }
        None
    }

    /// Valor de automatización (volumen 0..1 o panorama −1..1) a la altura y del carril, y al revés.
    fn valor_auto(param: u8, y: f64, y0: f64, h: f64) -> f32 {
        let n = (1.0 - (y - y0 - 18.0) / (h - 24.0)).clamp(0.0, 1.0) as f32;
        if param == 1 { n * 2.0 - 1.0 } else { n }
    }
    fn y_auto(param: u8, v: f32, y0: f64, h: f64) -> f64 {
        let n = if param == 1 { (v + 1.0) / 2.0 } else { v } as f64;
        y0 + 18.0 + (1.0 - n.clamp(0.0, 1.0)) * (h - 24.0)
    }

    /// Edita la automatización de la pista `k` en (x, y): lápiz (dibuja), puntero (agrega o mueve un
    /// punto), goma (borra el punto). Devuelve si la tomó.
    fn presionar_auto(&self, k: usize, x: f64, y: f64, y0: f64, h: f64) -> bool {
        let (sr, zoom, offx) = (self.sr(), self.zoom.get(), self.hadj.value());
        let mut pistas = self.e.pistas.borrow_mut();
        let p = &mut pistas[k];
        if !p.auto_visible {
            return false;
        }
        // La etiqueta de arriba a la izquierda cambia entre volumen y panorama.
        if y < y0 + 17.0 && x < CABECERA + 114.0 {
            p.auto_param = if p.auto_param == 1 { 0 } else { 1 };
            drop(pistas);
            self.area.queue_draw();
            return true;
        }
        let param = p.auto_param;
        let t = (self.tiempo_en(x) * sr) as u64;
        let v = Self::valor_auto(param, y, y0, h);
        let puntos = if param == 1 { &mut p.pan_auto } else { &mut p.vol_auto };
        let x_de = |f: u64| CABECERA + f as f64 / sr * zoom - offx;
        let cerca = puntos.iter().position(|&(f, val)| (x_de(f) - x).abs() <= 6.0 && (Self::y_auto(param, val, y0, h) - y).abs() <= 6.0);
        drop(pistas);
        self.e.paso(false);
        let mut pistas = self.e.pistas.borrow_mut();
        let p = &mut pistas[k];
        let puntos = if param == 1 { &mut p.pan_auto } else { &mut p.vol_auto };
        match self.e.herramienta.get() {
            2 => {
                if let Some(i) = cerca {
                    puntos.remove(i);
                }
            }
            4 => {
                puntos.retain(|&(f, _)| f != t);
                puntos.push((t, v));
                puntos.sort_by_key(|q| q.0);
                *self.auto.borrow_mut() = Some(AutoArrastre { pista: k, punto: None, ultimo: Some(t) });
            }
            _ => {
                let i = cerca.unwrap_or_else(|| {
                    puntos.push((t, v));
                    puntos.sort_by_key(|q| q.0);
                    puntos.iter().position(|&q| q == (t, v)).unwrap_or(0)
                });
                *self.auto.borrow_mut() = Some(AutoArrastre { pista: k, punto: Some(i), ultimo: None });
            }
        }
        drop(pistas);
        self.e.cambios.set(true);
        self.area.queue_draw();
        true
    }

    /// Arrastre sobre la automatización: el lápiz dibuja (reemplaza lo que pisa), el puntero mueve el
    /// punto.
    fn arrastrar_auto(&self, x: f64, y: f64) -> bool {
        let mut au = self.auto.borrow_mut();
        let Some(a) = au.as_mut() else { return false };
        let Some((k, y0, h)) = self.pista_en(y.clamp(REGLA, 1e9)).filter(|(k, _, _)| *k == a.pista).or_else(|| {
            // Fuera del carril: se sigue usando el de la pista que se edita.
            let mut y0 = REGLA - self.offy.get();
            for (i, p) in self.e.pistas.borrow().iter().enumerate() {
                if i == a.pista {
                    return Some((i, y0, p.alto as f64));
                }
                y0 += p.alto as f64;
            }
            None
        }) else {
            return true;
        };
        let sr = self.sr();
        let t = (self.tiempo_en(x) * sr) as u64;
        let mut pistas = self.e.pistas.borrow_mut();
        let p = &mut pistas[k];
        let param = p.auto_param;
        let v = Self::valor_auto(param, y, y0, h);
        let puntos = if param == 1 { &mut p.pan_auto } else { &mut p.vol_auto };
        match (a.punto, a.ultimo) {
            (Some(i), _) => {
                if let Some(q) = puntos.get_mut(i) {
                    *q = (t, v);
                }
                puntos.sort_by_key(|q| q.0);
                a.punto = puntos.iter().position(|&q| q == (t, v));
            }
            (None, Some(u)) => {
                let (lo, hi) = (u.min(t), u.max(t));
                puntos.retain(|&(f, _)| f < lo || f > hi || f == u);
                puntos.push((t, v));
                puntos.sort_by_key(|q| q.0);
                a.ultimo = Some(t);
            }
            _ => {}
        }
        drop(pistas);
        self.area.queue_draw();
        true
    }

    /// Segundos de la x (en la zona de carriles).
    fn tiempo_en(&self, x: f64) -> f64 {
        ((x - CABECERA + self.hadj.value()) / self.zoom.get()).max(0.0)
    }

    /// Paso de la rejilla (s): compás o la figura elegida.
    fn rejilla(&self) -> f64 {
        let (n, d) = self.e.metrica.get();
        let negra = 60.0 / self.e.bpm.get() as f64;
        match self.e.rejilla.get() {
            1 => negra * 4.0 / d as f64 * n as f64,
            v => negra * 4.0 / v.max(1) as f64,
        }
    }

    /// Con el imán, el tiempo más cercano de la rejilla.
    /// Marca el loop entre dos tiempos (segundos, en cualquier orden) y lo enciende.
    fn marcar_loop(&self, a: f64, b: f64) {
        let (a, b) = (self.ajustar(a.min(b)), self.ajustar(a.max(b)));
        if b - a < 0.05 {
            return;
        }
        let sr = self.sr();
        if let Some(m) = &self.e.motor {
            m.motor.loop_start.store((a * sr) as u64, Relaxed);
            m.motor.loop_end.store((b * sr) as u64, Relaxed);
            m.motor.looping.store(true, Relaxed);
        }
        self.e.looping.set(true);
        self.e.cambios.set(true);
        self.area.queue_draw();
    }

    fn ajustar(&self, t: f64) -> f64 {
        if self.e.iman.get() {
            let g = self.rejilla();
            (t / g).round() * g
        } else {
            t
        }
    }

    /// La región bajo (x, y): pista, índice y si está sobre un borde.
    fn region_en(&self, x: f64, y: f64) -> Option<(usize, usize, Modo)> {
        if x < CABECERA || y < REGLA {
            return None;
        }
        let (k, y0, _) = self.pista_en(y)?;
        let pistas = self.e.pistas.borrow();
        let p = pistas.get(k)?;
        let (sr, zoom, offx) = (self.sr(), self.zoom.get(), self.hadj.value());
        let x_de = |f: u64| CABECERA + f as f64 / sr * zoom - offx;
        let ry = y0 + 4.0;
        // La de más arriba (la última dibujada) gana.
        p.clips.iter().enumerate().rev().find_map(|(j, c)| {
            let (x0, x1) = (x_de(c.start), x_de(c.start + c.len));
            (x >= x0 && x <= x1).then(|| {
                let borde = BORDE.min((x1 - x0) / 3.0);
                // En la barra del título, cerca del final de cada fundido: se arrastra el fundido.
                let (fi, fo) = (x0 + c.fade_in as f64 / sr * zoom, x1 - c.fade_out as f64 / sr * zoom);
                let arriba = y - ry <= 15.0;
                let modo = if arriba && (x - fi).abs() <= 8.0 && x - x0 < (x1 - x0) / 2.0 {
                    Modo::FundidoEntrada
                } else if arriba && (x - fo).abs() <= 8.0 && x - x0 >= (x1 - x0) / 2.0 {
                    Modo::FundidoSalida
                } else if x - x0 <= borde {
                    Modo::Inicio
                } else if x1 - x <= borde {
                    Modo::Fin
                } else {
                    Modo::Mover
                };
                (k, j, modo)
            })
        })
    }

    fn presionar(&self, x: f64, y: f64) {
        let tiempo = self.tiempo_en(x);
        let n = self.e.pistas.borrow().len();
        if y < REGLA {
            if x > CABECERA {
                self.regla.set(Some(tiempo));
                self.llevar_cursor(tiempo);
            }
            return;
        }
        let _ = n;
        let Some((k, y0, h)) = self.pista_en(y) else { return };
        self.e.elegida.set(Some(k));
        if x < CABECERA {
            let by = y0 + h - 30.0;
            let boton = (0..6).find(|&i| {
                let bx = BOTONES + i as f64 * 28.0;
                x >= bx && x <= bx + 24.0 && y >= by && y <= by + 20.0
            });
            let boton = boton.map(|i| i as i32 - 1);
            match boton {
                // R: armar la pista para grabar.
                Some(-1) => {
                    let pistas = self.e.pistas.borrow();
                    let a = &pistas[k].params.arm;
                    a.store(!a.load(Relaxed), Relaxed);
                    drop(pistas);
                    self.area.queue_draw();
                    return;
                }
                // FX: la cadena de efectos de la pista, para agregar y editar aquí mismo.
                Some(0) => {
                    self.area.queue_draw();
                    crate::efectos_ui::abrir(&self.e, crate::efectos_ui::Cadena::Pista(k), &self.area, x, y);
                    return;
                }
                // I: escuchar la entrada (monitoreo).
                Some(1) => {
                    let pistas = self.e.pistas.borrow();
                    let m = &pistas[k].params.monitor;
                    m.store(!m.load(Relaxed), Relaxed);
                    drop(pistas);
                    self.e.cambios.set(true);
                    self.area.queue_draw();
                    return;
                }
                // A: muestra u oculta la automatización de la pista.
                Some(2) => {
                    let mut pistas = self.e.pistas.borrow_mut();
                    pistas[k].auto_visible = !pistas[k].auto_visible;
                    drop(pistas);
                    self.area.queue_draw();
                    return;
                }
                _ => {}
            }
            let dentro = |i: i32| boton == Some(i);
            let (mx, sx) = (3, 4);
            let pistas = self.e.pistas.borrow();
            if dentro(mx) {
                let m = &pistas[k].params.mute;
                m.store(!m.load(Relaxed), Relaxed);
                self.e.cambios.set(true);
            } else if dentro(sx) {
                let s = &pistas[k].params.solo;
                s.store(!s.load(Relaxed), Relaxed);
                self.e.cambios.set(true);
            }
            drop(pistas);
            self.area.queue_draw();
            return;
        }
        if self.presionar_auto(k, x, y, y0, h) {
            return;
        }
        let Some((k, j, modo)) = self.region_en(x, y) else {
            self.e.region.set(None);
            self.llevar_cursor(tiempo);
            self.area.queue_draw();
            return;
        };
        self.e.region.set(Some((k, j)));
        let sr = self.sr();
        match self.e.herramienta.get() {
            // Cuchilla: divide la región en el tiempo del clic (ajustado a la rejilla).
            1 => {
                let corte = (self.ajustar(tiempo) * sr) as u64;
                let c = self.e.pistas.borrow()[k].clips[j].clone();
                if corte > c.start + (0.01 * sr) as u64 && corte + ((0.01 * sr) as u64) < c.start + c.len {
                    self.e.paso(false);
                    let d = corte - c.start;
                    let izquierda = engine::Clip { len: d, fade_out: 0, ..c.clone() };
                    let derecha = engine::Clip { start: corte, offset: c.offset + d, len: c.len - d, fade_in: 0, ..c };
                    let mut pistas = self.e.pistas.borrow_mut();
                    pistas[k].clips[j] = izquierda;
                    pistas[k].clips.insert(j + 1, derecha);
                    drop(pistas);
                    self.e.reconstruir();
                }
            }
            // Goma: la borra.
            2 => {
                self.e.paso(false);
                self.e.pistas.borrow_mut()[k].clips.remove(j);
                self.e.region.set(None);
                self.e.reconstruir();
            }
            // Silenciar: la apaga o la vuelve a prender.
            3 => {
                self.e.paso(false);
                let mut pistas = self.e.pistas.borrow_mut();
                let c = &mut pistas[k].clips[j];
                c.gain = if c.gain > 0.0 { 0.0 } else { 1.0 };
                drop(pistas);
                self.e.reconstruir();
            }
            // Puntero: empieza a mover o a recortar.
            _ => {
                self.e.paso(false);
                let original = self.e.pistas.borrow()[k].clips[j].clone();
                *self.arrastre.borrow_mut() = Some(Arrastre { pista: k, region: j, modo, original, y0: y });
            }
        }
        self.area.queue_draw();
    }

    fn arrastrar(&self, dx: f64, dy: f64) {
        let mut ar = self.arrastre.borrow_mut();
        let Some(a) = ar.as_mut() else { return };
        let (sr, zoom) = (self.sr(), self.zoom.get());
        let o = &a.original;
        let min = (0.01 * sr) as u64;
        // A otra pista del mismo tipo, si el mouse bajó o subió de carril.
        let destino = self.pista_en(a.y0 + dy).map_or(-1.0, |(k, _, _)| k as f64);
        let mut pistas = self.e.pistas.borrow_mut();
        match a.modo {
            Modo::Mover => {
                let inicio = self.ajustar((o.start as f64 / sr + dx / zoom).max(0.0));
                if destino >= 0.0 && (destino as usize) < pistas.len() && destino as usize != a.pista && pistas[destino as usize].tipo == pistas[a.pista].tipo {
                    let c = pistas[a.pista].clips.remove(a.region);
                    let d = destino as usize;
                    pistas[d].clips.push(c);
                    (a.pista, a.region) = (d, pistas[d].clips.len() - 1);
                    self.e.elegida.set(Some(d));
                    self.e.region.set(Some((a.pista, a.region)));
                }
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.start = (inicio * sr) as u64;
                }
            }
            Modo::Inicio => {
                let nuevo = (self.ajustar(o.start as f64 / sr + dx / zoom) * sr).round() as i64;
                // Ni antes del principio del material ni dejarla en nada.
                let d = (nuevo - o.start as i64).clamp(-(o.offset as i64), o.len as i64 - min as i64);
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.start = (o.start as i64 + d).max(0) as u64;
                    c.offset = (o.offset as i64 + d) as u64;
                    c.len = (o.len as i64 - d) as u64;
                }
            }
            Modo::FundidoEntrada => {
                let f = (o.fade_in as f64 + dx / zoom * sr).max(0.0) as u64;
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.fade_in = f.min(c.len.saturating_sub(c.fade_out));
                }
            }
            Modo::FundidoSalida => {
                let f = (o.fade_out as f64 - dx / zoom * sr).max(0.0) as u64;
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.fade_out = f.min(c.len.saturating_sub(c.fade_in));
                }
            }
            Modo::Fin => {
                let fin = (self.ajustar((o.start + o.len) as f64 / sr + dx / zoom) * sr).round() as i64;
                let tope = o.buf().map_or(u64::MAX / 4, |b| (b.frames.len() as u64).saturating_sub(o.offset));
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.len = ((fin - o.start as i64).max(min as i64) as u64).min(tope);
                }
            }
        }
        drop(pistas);
        self.e.cambios.set(true);
        self.area.queue_draw();
    }

    /// La pista y el tiempo (s) bajo un punto del arreglo (para soltar archivos).
    pub fn lugar_en(&self, x: f64, y: f64) -> (Option<usize>, f64) {
        let pista = self.pista_en(y).map(|(k, _, _)| k);
        (pista, self.ajustar(self.tiempo_en(x.max(CABECERA))))
    }

    /// Copia la región elegida (y la borra si `cortar`).
    pub fn copiar_region(&self, cortar: bool) -> bool {
        let Some((k, j)) = self.e.region.get() else { return false };
        let Some(c) = self.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return false };
        *self.e.portapapeles.borrow_mut() = Some(c);
        if cortar {
            self.borrar_region();
        }
        true
    }

    /// Pega la región copiada en la pista elegida, en el cursor (ajustado a la rejilla).
    pub fn pegar_region(&self) -> Result<(), &'static str> {
        let Some(c) = self.e.portapapeles.borrow().clone() else { return Err("No hay ninguna región copiada") };
        let Some(k) = self.e.elegida.get() else { return Err("Elige una pista") };
        let midi = c.notes().is_some();
        let tipo = self.e.pistas.borrow().get(k).map(|p| p.tipo);
        if tipo.is_none() || (midi != (tipo == Some(nucleo::pista::TipoPista::Instrumento))) {
            return Err("Esa región no va en esta pista (audio en pistas de audio, MIDI en las de instrumento)");
        }
        let sr = self.sr();
        let pos = self.e.motor.as_ref().map_or(0.0, |m| m.motor.pos.load(Relaxed) as f64 / sr);
        self.e.paso(false);
        let mut pistas = self.e.pistas.borrow_mut();
        pistas[k].clips.push(engine::Clip { start: (self.ajustar(pos) * sr) as u64, ..c });
        let j = pistas[k].clips.len() - 1;
        drop(pistas);
        self.e.region.set(Some((k, j)));
        self.e.reconstruir();
        self.actualizar_rango();
        Ok(())
    }

    /// Borra la región elegida (Supr).
    pub fn borrar_region(&self) -> bool {
        let Some((k, j)) = self.e.region.get() else { return false };
        if self.e.pistas.borrow().get(k).is_none_or(|p| j >= p.clips.len()) {
            return false;
        }
        self.e.paso(false);
        self.e.pistas.borrow_mut()[k].clips.remove(j);
        self.e.region.set(None);
        self.e.reconstruir();
        self.area.queue_draw();
        true
    }

    fn llevar_cursor(&self, segundos: f64) {
        if let Some(m) = &self.e.motor {
            m.motor.pos.store((segundos * m.motor.sample_rate as f64) as u64, Relaxed);
        }
    }

    fn sr(&self) -> f64 {
        self.e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64)
    }

    /// Largo de la canción (s): la región que más tarde termina, más un margen para seguir.
    fn largo(&self) -> f64 {
        let fin = self.e.pistas.borrow().iter().flat_map(|p| &p.clips).map(|c| c.end()).max().unwrap_or(0);
        fin as f64 / self.sr() + 30.0
    }

    /// Rango de la barra de desplazamiento según el largo, el zoom y el ancho visible.
    pub fn actualizar_rango(&self) {
        let vista = (self.area.width() as f64 - CABECERA).max(1.0);
        let total = (self.largo() * self.zoom.get()).max(vista);
        self.hadj.configure(self.hadj.value().min(total - vista), 0.0, total, 40.0, vista * 0.9, vista);
        self.area.queue_draw();
    }

    pub fn redibujar(&self) {
        self.actualizar_rango();
    }

    /// Zoom por un factor, anclado en la x del mouse (o en el cursor si no hay).
    pub fn zoom_por(&self, factor: f64, x: Option<f64>) {
        let ancla = x.map(|x| (x - CABECERA).max(0.0)).unwrap_or_else(|| {
            let pos = self.e.motor.as_ref().map_or(0.0, |m| m.motor.pos.load(Relaxed) as f64 / m.motor.sample_rate as f64);
            (pos * self.zoom.get() - self.hadj.value()).max(0.0)
        });
        let t = (ancla + self.hadj.value()) / self.zoom.get();
        let nuevo = (self.zoom.get() * factor).clamp(2.0, 4000.0);
        self.zoom.set(nuevo);
        self.actualizar_rango();
        self.hadj.set_value((t * nuevo - ancla).max(0.0));
        self.area.queue_draw();
    }

    /// Cursor de reproducción (en el refresco): lo ubica y, si sigue la reproducción y se sale de la
    /// vista, corre la vista para seguirlo.
    /// Cambiaron los niveles: solo se repinta la capa de los vúmetros.
    pub fn medidores(&self) {
        self.vus.queue_draw();
    }

    /// Un vúmetro fino por pista al borde derecho de la cabecera (verde, amarillo, rojo arriba).
    fn dibujar_vus(&self, cr: &cairo::Context, alto: f64) {
        let pistas = self.e.pistas.borrow();
        let niveles = self.e.niveles.borrow();
        cr.rectangle(0.0, REGLA, 12.0, alto - REGLA);
        cr.clip();
        let mut y = REGLA - self.offy.get();
        for (k, p) in pistas.iter().enumerate() {
            let h = p.alto as f64;
            let (vy0, vy1) = (y + 6.0, y + h - 7.0);
            y += h;
            if vy1 < REGLA || vy0 > alto {
                continue;
            }
            redondeado(cr, 2.0, vy0, 5.0, vy1 - vy0, 2.0);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.3);
            let _ = cr.fill();
            let nivel = niveles.get(k).copied().unwrap_or(0.0);
            if nivel > 0.0 {
                let db = 20.0 * nivel.max(1e-6).log10();
                let f = ((db + 60.0) / 66.0).clamp(0.0, 1.0) as f64;
                let alto_v = (vy1 - vy0) * f;
                let (r, g, b) = if db > -1.0 { (0.92, 0.3, 0.26) } else if db > -9.0 { (0.92, 0.76, 0.3) } else { (0.3, 0.8, 0.45) };
                cr.set_source_rgb(r, g, b);
                cr.rectangle(2.0, vy1 - alto_v, 5.0, alto_v);
                let _ = cr.fill();
            }
        }
    }

    pub fn tick(&self, segundos: f64, sonando: bool, seguir: bool) {
        let vista = (self.area.width() as f64 - CABECERA).max(1.0);
        let mut x = segundos * self.zoom.get() - self.hadj.value();
        if sonando && seguir && (x > vista * 0.92 || x < 0.0) {
            self.hadj.set_value((segundos * self.zoom.get() - vista * 0.08).max(0.0));
            x = segundos * self.zoom.get() - self.hadj.value();
        }
        let visible = (0.0..=vista).contains(&x);
        self.cursor.set_visible(visible);
        if visible {
            self.cursor.set_margin_start((CABECERA + x) as i32);
        }
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        let (offx, offy, zoom, sr) = (self.hadj.value(), self.offy.get(), self.zoom.get(), self.sr());
        let pistas = self.e.pistas.borrow();
        let elegida = self.e.elegida.get();
        // Gris oscuro (no negro): carriles, cabeceras y regla en tres tonos cercanos.
        cr.set_source_rgb(0.125, 0.133, 0.153);
        let _ = cr.paint();
        // ── Carriles y regiones (recortados a la zona de carriles) ──
        let _ = cr.save();
        cr.rectangle(CABECERA, REGLA, ancho - CABECERA, alto - REGLA);
        cr.clip();
        let x_de = |segundos: f64| CABECERA + segundos * zoom - offx;
        let mut y_sig = REGLA - offy;
        for (k, p) in pistas.iter().enumerate() {
            let (y, h) = (y_sig, p.alto as f64);
            y_sig += h;
            if y + h < REGLA || y > alto {
                continue;
            }
            if elegida == Some(k) {
                cr.set_source_rgba(0.23, 0.43, 0.88, 0.10);
                cr.rectangle(CABECERA, y, ancho - CABECERA, h);
                let _ = cr.fill();
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            cr.rectangle(CABECERA, y + h - 1.0, ancho - CABECERA, 1.0);
            let _ = cr.fill();
            let (r, g, b) = rgb(p.color);
            let apagada = p.params.mute.load(Relaxed);
            for (j_region, c) in p.clips.iter().enumerate() {
                let (x0, x1) = (x_de(c.start as f64 / sr), x_de((c.start + c.len) as f64 / sr));
                if x1 < CABECERA || x0 > ancho {
                    continue;
                }
                let (ry, rh) = (y + 4.0, h - 9.0);
                // Solo la parte visible del rectángulo (las regiones largas no pesan nada).
                let (vx0, vx1) = (x0.max(CABECERA - 8.0), x1.min(ancho + 8.0));
                let silenciada = c.gain <= 0.0;
                let elegida_r = self.e.region.get() == Some((k, j_region));
                let alfa = if apagada || silenciada { 0.45 } else { 1.0 };
                redondeado(cr, vx0, ry, (vx1 - vx0).max(3.0), rh, 5.0);
                cr.set_source_rgba(r, g, b, 0.26 * alfa);
                let _ = cr.fill_preserve();
                if elegida_r {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                    cr.set_line_width(2.0);
                } else {
                    cr.set_source_rgba(r, g, b, 0.75 * alfa);
                    cr.set_line_width(1.0);
                }
                let _ = cr.stroke();
                // Barra del título.
                let _ = cr.save();
                redondeado(cr, vx0, ry, (vx1 - vx0).max(3.0), rh, 5.0);
                cr.clip();
                cr.set_source_rgba(r, g, b, 0.80 * alfa);
                cr.rectangle(vx0, ry, vx1 - vx0, 15.0);
                let _ = cr.fill();
                let nombre = c.buf().map(|b| std::path::Path::new(&b.file).file_stem().map_or(b.file.clone(), |s| s.to_string_lossy().to_string())).unwrap_or_else(|| "MIDI".into());
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.95 * alfa);
                texto(cr, x0.max(CABECERA) + 6.0, ry + 11.0, &if silenciada { format!("{nombre} · silenciada") } else { nombre }, 10.0, true);
                // Onda: el pico de cada columna de píxeles, desde los bloques precalculados.
                if let Some(buf) = c.buf() {
                    let (medio, amp) = (ry + 15.0 + (rh - 15.0) / 2.0, (rh - 19.0) / 2.0);
                    let por_px = sr / zoom;
                    cr.set_source_rgba((r * 1.3).min(1.0), (g * 1.3).min(1.0), (b * 1.3).min(1.0), 0.95 * alfa);
                    let (desde, hasta) = (vx0.max(CABECERA).floor() as i64, vx1.min(ancho).ceil() as i64);
                    for px in desde..hasta {
                        let t0 = (px as f64 - x0) * por_px;
                        let (f0, f1) = (c.offset as f64 + t0, c.offset as f64 + t0 + por_px);
                        let (b0, b1) = ((f0 / engine::PEAK_BLOCK as f64) as usize, ((f1 / engine::PEAK_BLOCK as f64).ceil() as usize).max((f0 / engine::PEAK_BLOCK as f64) as usize + 1));
                        let pico = buf.peaks.get(b0..b1.min(buf.peaks.len())).map_or(0.0, |s| s.iter().fold(0f32, |m, v| m.max(*v))) as f64 * c.gain as f64;
                        let h = (pico.min(1.0) * amp).max(0.5);
                        cr.rectangle(px as f64, medio - h, 1.0, h * 2.0);
                    }
                    let _ = cr.fill();
                } else if let Some(notas) = c.notes() {
                    // Región MIDI: sus notas como barritas.
                    let (lo, hi) = notas.iter().fold((127u8, 0u8), |(l, h), n| (l.min(n.key), h.max(n.key)));
                    let rango = (hi.saturating_sub(lo) as f64 + 1.0).max(12.0);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.8 * alfa);
                    for n in notas.iter() {
                        let inicio = (c.start as f64 - c.offset as f64 + n.start as f64) / sr;
                        let nx = x_de(inicio);
                        let ny = ry + 17.0 + (rh - 21.0) * (1.0 - (n.key - lo) as f64 / rango);
                        cr.rectangle(nx, ny, (n.len as f64 / sr * zoom).max(2.0), 2.5);
                    }
                    let _ = cr.fill();
                }
                // Fundidos: la parte que se apaga, sombreada, con la línea y su tirador.
                let (fi, fo) = (c.fade_in as f64 / sr * zoom, c.fade_out as f64 / sr * zoom);
                let (arriba, abajo) = (ry + 15.0, ry + rh);
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.38);
                if fi > 0.5 {
                    cr.move_to(x0, arriba);
                    cr.line_to(x0 + fi, arriba);
                    cr.line_to(x0, abajo);
                    cr.close_path();
                    let _ = cr.fill();
                }
                if fo > 0.5 {
                    cr.move_to(x1, arriba);
                    cr.line_to(x1 - fo, arriba);
                    cr.line_to(x1, abajo);
                    cr.close_path();
                    let _ = cr.fill();
                }
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.75 * alfa);
                cr.set_line_width(1.0);
                if fi > 0.5 {
                    cr.move_to(x0, abajo);
                    cr.line_to(x0 + fi, arriba);
                    let _ = cr.stroke();
                }
                if fo > 0.5 {
                    cr.move_to(x1, abajo);
                    cr.line_to(x1 - fo, arriba);
                    let _ = cr.stroke();
                }
                if elegida_r {
                    for hx in [x0 + fi, x1 - fo] {
                        cr.arc(hx, arriba, 3.5, 0.0, 2.0 * PI);
                        cr.set_source_rgb(1.0, 1.0, 1.0);
                        let _ = cr.fill();
                    }
                }
                let _ = cr.restore();
            }
            // Toma en curso: región roja con la onda que va entrando, en las pistas de audio armadas.
            if let Some(m) = self.e.motor.as_ref().map(|m| &m.motor)
                && m.recording.load(Relaxed)
                && p.tipo == nucleo::pista::TipoPista::Audio
                && p.params.arm.load(Relaxed)
            {
                let rec = self.e.grabacion.borrow();
                let ini = nucleo::grabacion::Grabacion::inicio(m) as f64 / sr;
                let largo = (rec.picos.len() * nucleo::grabacion::BLOQUE) as f64 / sr;
                let (x0, x1) = (x_de(ini), x_de(ini + largo).max(x_de(ini) + 4.0));
                redondeado(cr, x0, y + 3.0, x1 - x0, h - 7.0, 5.0);
                cr.set_source_rgba(0.85, 0.28, 0.24, 0.28);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(0.92, 0.32, 0.27, 0.9);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
                let medio = y + h / 2.0;
                let escala = (h - 14.0) / 2.0;
                let por_px = (rec.picos.len() as f64 / (x1 - x0).max(1.0)).max(1.0);
                let (a, b) = ((CABECERA - x0).max(0.0), (ancho - x0).min(x1 - x0));
                cr.set_source_rgba(1.0, 0.82, 0.8, 0.95);
                let mut px = a;
                while px < b {
                    let i0 = (px * por_px) as usize;
                    let i1 = (((px + 1.0) * por_px) as usize).min(rec.picos.len());
                    if i0 < i1 {
                        let (mn, mx) = rec.picos[i0..i1].iter().fold((0f32, 0f32), |(a, b), &(mn, mx)| (a.min(mn), b.max(mx)));
                        cr.rectangle(x0 + px, medio - mx as f64 * escala, 1.0, ((mx - mn) as f64 * escala).max(1.0));
                    }
                    px += 1.0;
                }
                let _ = cr.fill();
                cr.set_source_rgb(1.0, 1.0, 1.0);
                texto(cr, x0 + 6.0, y + 16.0, "Grabando…", 10.0, true);
            }
            // Automatización a la vista: velo, curva y puntos (volumen o panorama).
            if p.auto_visible {
                cr.set_source_rgba(0.06, 0.06, 0.09, 0.55);
                cr.rectangle(CABECERA, y, ancho - CABECERA, h - 1.0);
                let _ = cr.fill();
                let param = p.auto_param;
                let puntos = if param == 1 { &p.pan_auto } else { &p.vol_auto };
                if param == 1 {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.15);
                    cr.rectangle(CABECERA, Self::y_auto(1, 0.0, y, h), ancho - CABECERA, 1.0);
                    let _ = cr.fill();
                }
                cr.set_source_rgb(0.69, 0.49, 1.0);
                cr.set_line_width(2.0);
                if puntos.is_empty() {
                    // Sin puntos: la línea del valor de la pista.
                    let v = if param == 1 { p.params.pan.get() } else { engine::fader_pos(p.params.gain.get()) };
                    cr.move_to(CABECERA, Self::y_auto(param, v, y, h));
                    cr.line_to(ancho, Self::y_auto(param, v, y, h));
                    let _ = cr.stroke();
                } else {
                    cr.move_to(CABECERA, Self::y_auto(param, puntos[0].1, y, h));
                    for &(f, v) in puntos {
                        cr.line_to(x_de(f as f64 / sr), Self::y_auto(param, v, y, h));
                    }
                    cr.line_to(ancho, Self::y_auto(param, puntos[puntos.len() - 1].1, y, h));
                    let _ = cr.stroke();
                    for &(f, v) in puntos {
                        let px = x_de(f as f64 / sr);
                        if px >= CABECERA - 6.0 && px <= ancho + 6.0 {
                            cr.arc(px, Self::y_auto(param, v, y, h), 4.0, 0.0, 2.0 * PI);
                            let _ = cr.fill();
                        }
                    }
                }
                redondeado(cr, CABECERA + 4.0, y + 3.0, 110.0, 14.0, 4.0);
                cr.set_source_rgba(0.29, 0.2, 0.5, 0.9);
                let _ = cr.fill();
                cr.set_source_rgb(0.85, 0.78, 1.0);
                texto(cr, CABECERA + 10.0, y + 13.5, if param == 1 { "Panorama · cambiar" } else { "Volumen · cambiar" }, 9.5, true);
            }
        }
        let _ = cr.restore();
        // ── Regla: compases (con números) y tiempos ──
        cr.set_source_rgb(0.157, 0.165, 0.188);
        cr.rectangle(CABECERA, 0.0, ancho - CABECERA, REGLA);
        let _ = cr.fill();
        if let Some(m) = &self.e.motor
            && m.motor.looping.load(Relaxed)
        {
            let (a, b) = (m.motor.loop_start.load(Relaxed) as f64 / sr, m.motor.loop_end.load(Relaxed) as f64 / sr);
            cr.set_source_rgba(0.23, 0.43, 0.88, 0.55);
            redondeado(cr, x_de(a).max(CABECERA), 3.0, (x_de(b).min(ancho) - x_de(a).max(CABECERA)).max(0.0), 7.0, 3.0);
            let _ = cr.fill();
        }
        let (n, d) = self.e.metrica.get();
        let tiempo = 60.0 / self.e.bpm.get() as f64 * 4.0 / d as f64;
        let compas = tiempo * n as f64;
        // Cada cuántos compases se escribe el número, para que no se encimen (≥ 56 px).
        let paso = [1u64, 2, 4, 8, 16, 32, 64].into_iter().find(|&k| k as f64 * compas * zoom >= 56.0).unwrap_or(128);
        let primero = (offx / zoom / compas).floor().max(0.0) as u64;
        let ultimo = ((offx + ancho) / zoom / compas).ceil() as u64;
        let _ = cr.save();
        cr.rectangle(CABECERA, 0.0, ancho - CABECERA, alto);
        cr.clip();
        for k in primero..=ultimo {
            let x = x_de(k as f64 * compas);
            if k % paso == 0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
                cr.rectangle(x, REGLA, 1.0, alto - REGLA);
                let _ = cr.fill();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.45);
                cr.rectangle(x, 12.0, 1.0, REGLA - 12.0);
                let _ = cr.fill();
                cr.set_source_rgba(0.85, 0.88, 0.92, 0.9);
                texto(cr, x + 4.0, 20.0, &(k + 1).to_string(), 10.0, true);
            } else if compas * zoom >= 10.0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.18);
                cr.rectangle(x, 18.0, 1.0, REGLA - 18.0);
                let _ = cr.fill();
            }
            // Tiempos dentro del compás, si hay lugar.
            if tiempo * zoom >= 14.0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
                for t in 1..n {
                    cr.rectangle(x + t as f64 * tiempo * zoom, 21.0, 1.0, REGLA - 21.0);
                }
                let _ = cr.fill();
            }
        }
        let _ = cr.restore();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        cr.rectangle(0.0, REGLA - 1.0, ancho, 1.0);
        let _ = cr.fill();
        // ── Cabeceras ──
        let _ = cr.save();
        cr.rectangle(0.0, REGLA, CABECERA, alto - REGLA);
        cr.clip();
        cr.set_source_rgb(0.149, 0.157, 0.18);
        cr.rectangle(0.0, REGLA, CABECERA, alto - REGLA);
        let _ = cr.fill();
        let mut y_sig = REGLA - offy;
        for (k, p) in pistas.iter().enumerate() {
            let (y, h) = (y_sig, p.alto as f64);
            y_sig += h;
            if y + h < REGLA || y > alto {
                continue;
            }
            let _ = cr.save();
            cr.rectangle(0.0, y, CABECERA, h);
            cr.clip();
            let (r, g, b) = rgb(p.color);
            // Fila continua (como el carril): la elegida, teñida; una línea fina abajo.
            if elegida == Some(k) {
                cr.set_source_rgba(0.23, 0.43, 0.88, 0.16);
                cr.rectangle(0.0, y, CABECERA, h);
                let _ = cr.fill();
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            cr.rectangle(0.0, y + h - 1.0, CABECERA, 1.0);
            let _ = cr.fill();
            // El color de la pista: franja a la izquierda de toda la fila.
            cr.set_source_rgb(r, g, b);
            cr.rectangle(0.0, y, 4.0, h - 1.0);
            let _ = cr.fill();
            cr.set_source_rgba(0.6, 0.64, 0.7, 1.0);
            texto(cr, 14.0, y + 26.0, &(k + 1).to_string(), 11.0, true);
            cr.set_source_rgba(0.92, 0.94, 0.97, 1.0);
            let mut nombre = p.nombre.clone();
            if nombre.chars().count() > 20 {
                nombre = nombre.chars().take(19).collect::<String>() + "…";
            }
            texto(cr, 34.0, y + 26.0, &nombre, 12.0, true);
            let tipo = match p.tipo {
                nucleo::pista::TipoPista::Instrumento => "Instrumento",
                nucleo::pista::TipoPista::Video => "Video",
                nucleo::pista::TipoPista::Audio => "Audio",
            };
            if h >= 64.0 {
                cr.set_source_rgba(0.55, 0.58, 0.64, 1.0);
                texto(cr, 34.0, y + 41.0, tipo, 9.5, false);
            }
            let botones = [
                ("●", p.params.arm.load(Relaxed), (0.85, 0.28, 0.24)),
                ("FX", !p.fx.is_empty(), (0.18, 0.62, 0.6)),
                ("I", p.params.monitor.load(Relaxed), (0.3, 0.72, 0.42)),
                ("A", p.auto_visible, (0.55, 0.38, 0.95)),
                ("M", p.params.mute.load(Relaxed), (0.85, 0.64, 0.23)),
                ("S", p.params.solo.load(Relaxed), (0.23, 0.43, 0.88)),
            ];
            for (i, (t, activo, (ar, ag, ab))) in botones.into_iter().enumerate() {
                let bx = BOTONES + i as f64 * 28.0;
                let by = y + h - 30.0;
                redondeado(cr, bx, by, 24.0, 20.0, 6.0);
                if activo {
                    cr.set_source_rgb(ar, ag, ab);
                } else {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
                }
                let _ = cr.fill();
                cr.set_source_rgba(1.0, 1.0, 1.0, if activo { 1.0 } else { 0.75 });
                if t == "●" {
                    // Armar: un círculo dibujado (la fuente simple no trae el carácter).
                    if !activo {
                        cr.set_source_rgba(0.92, 0.36, 0.3, 0.9);
                    }
                    cr.arc(bx + 12.0, by + 10.0, 4.5, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                    continue;
                }
                texto(cr, bx + if t == "FX" { 5.0 } else if t == "●" { 7.0 } else { 9.0 }, by + 14.0, t, if t == "FX" { 9.0 } else { 10.0 }, true);
            }
            let _ = cr.restore();
        }
        let _ = cr.restore();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        cr.rectangle(CABECERA - 1.0, 0.0, 1.0, alto);
        let _ = cr.fill();
    }
}
