//! Piano roll de la región MIDI elegida, en el panel inferior: teclado a la izquierda (suena al
//! tocarlo), rejilla de compases y semicorcheas, y las notas con su velocidad como color.
//! - Clic en un lugar vacío: nota nueva (con imán a la rejilla); arrastrar una nota: moverla (tiempo
//!   y tono); desde su borde derecho: alargarla o acortarla.
//! - Doble clic o clic derecho sobre una nota: borrarla. Rueda sobre una nota: velocidad.
//! - Rueda: subir y bajar por el teclado; Mayús+rueda: de lado; Ctrl+rueda: zoom.
//!   Todo se deshace (Ctrl+Z).
use crate::App;
use engine::{Note, Source};
use gtk::prelude::*;
use gtk::{cairo, glib};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
};

const TECLADO: f64 = 52.0;
const REGLA: f64 = 18.0;
const ALTO_NOTA: f64 = 11.0;

/// Qué se está arrastrando: índice de la nota, si es el borde (alargar), la nota como empezó y
/// dónde se presionó (frames, tecla).
struct Arrastre {
    nota: usize,
    borde: bool,
    inicial: Note,
}

pub struct Roll {
    pub raiz: gtk::Box,
    area: gtk::DrawingArea,
    titulo: gtk::Label,
    /// Píxeles por segundo, desplazamiento horizontal (px) y tecla de arriba de la vista.
    zoom: Cell<f64>,
    offx: Cell<f64>,
    arriba: Cell<f64>,
    arrastre: RefCell<Option<Arrastre>>,
    /// La región que se mostró la última vez (para redibujar al cambiar).
    previa: Cell<Option<(usize, usize)>>,
    e: Rc<App>,
}

fn es_negra(k: u8) -> bool {
    matches!(k % 12, 1 | 3 | 6 | 8 | 10)
}

fn nombre_nota(k: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[k as usize % 12], k as i32 / 12 - 1)
}

impl Roll {
    pub fn nuevo(e: &Rc<App>) -> Rc<Self> {
        let raiz = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let titulo = gtk::Label::new(Some("Elige una región MIDI (doble clic) para editar sus notas."));
        titulo.add_css_class("info");
        titulo.set_halign(gtk::Align::Start);
        titulo.set_margin_start(10);
        titulo.set_margin_bottom(4);
        raiz.append(&titulo);
        let area = gtk::DrawingArea::new();
        area.set_vexpand(true);
        area.set_hexpand(true);
        area.set_focusable(true);
        raiz.append(&area);
        let r = Rc::new(Self { raiz, area, titulo, zoom: Cell::new(120.0), offx: Cell::new(0.0), arriba: Cell::new(84.0), arrastre: RefCell::new(None), previa: Cell::new(None), e: e.clone() });
        Self::conectar(&r);
        r
    }

    /// La región MIDI elegida: (pista, región).
    fn region(&self) -> Option<(usize, usize)> {
        let (k, j) = self.e.region.get()?;
        let pistas = self.e.pistas.borrow();
        pistas.get(k)?.clips.get(j)?.notes()?;
        Some((k, j))
    }

    fn sr(&self) -> f64 {
        self.e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64)
    }

    /// Frames de una semicorchea (la rejilla del roll).
    fn paso(&self) -> f64 {
        let (n, d) = self.e.metrica.get();
        let compas = 60.0 / self.e.bpm.get() as f64 * 4.0 / d as f64 * n as f64 * self.sr();
        compas / (n as f64 * 16.0 / d as f64)
    }

    /// Frame relativo al origen de la región bajo x, y tecla bajo y.
    fn tiempo_en(&self, x: f64) -> f64 {
        ((x - TECLADO + self.offx.get()) / self.zoom.get() * self.sr()).max(0.0)
    }

    fn tecla_en(&self, y: f64) -> u8 {
        (self.arriba.get() - ((y - REGLA) / ALTO_NOTA).floor()).clamp(0.0, 127.0) as u8
    }

    fn x_de(&self, frames: f64) -> f64 {
        TECLADO + frames / self.sr() * self.zoom.get() - self.offx.get()
    }

    fn y_de(&self, k: u8) -> f64 {
        REGLA + (self.arriba.get() - k as f64) * ALTO_NOTA
    }

    /// Las notas de la región (copia) y el origen de la región en frames de la canción.
    fn notas(&self) -> Option<(Vec<Note>, i64, u64, u64)> {
        let (k, j) = self.region()?;
        let pistas = self.e.pistas.borrow();
        let c = &pistas[k].clips[j];
        Some(((**c.notes()?).clone(), c.origin(), c.start, c.len))
    }

    /// Cambia las notas de la región (sin rehacer el grafo hasta `confirmar`).
    fn poner(&self, notas: Vec<Note>) {
        let Some((k, j)) = self.region() else { return };
        let mut v = notas;
        v.sort_by_key(|n| (n.start, n.key));
        if let Some(c) = self.e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            c.src = Source::Midi(Arc::new(v));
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
    }

    /// Nota bajo (x, y) y si está sobre su borde derecho.
    fn nota_en(&self, notas: &[Note], origen: i64, x: f64, y: f64) -> Option<(usize, bool)> {
        let _ = origen;
        let tecla = self.tecla_en(y);
        notas.iter().enumerate().rev().find_map(|(i, n)| {
            let (x0, x1) = (self.x_de(n.start as f64), self.x_de((n.start + n.len) as f64));
            (n.key == tecla && x >= x0 && x <= x1.max(x0 + 4.0)).then_some((i, x > x1 - 6.0))
        })
    }

    fn tocar(&self, tecla: u8, vel: u8) {
        let Some(m) = self.e.motor.as_ref().map(|m| m.motor.clone()) else { return };
        if let Ok(mut tx) = m.midi_tx.lock() {
            let _ = tx.push([0x90, tecla, vel]);
        }
        glib::timeout_add_local_once(std::time::Duration::from_millis(260), move || {
            if let Ok(mut tx) = m.midi_tx.lock() {
                let _ = tx.push([0x80, tecla, 0]);
            }
        });
    }

    fn presionar(&self, x: f64, y: f64, n_clics: i32, derecho: bool) {
        self.area.grab_focus();
        if y < REGLA {
            return;
        }
        if x < TECLADO {
            self.tocar(self.tecla_en(y), 100);
            return;
        }
        let Some((mut notas, origen, _, _)) = self.notas() else { return };
        match self.nota_en(&notas, origen, x, y) {
            Some((i, _)) if derecho || n_clics >= 2 => {
                self.e.paso(false);
                notas.remove(i);
                self.poner(notas);
                self.confirmar();
            }
            Some((i, borde)) => {
                self.e.paso(false);
                *self.arrastre.borrow_mut() = Some(Arrastre { nota: i, borde, inicial: notas[i] });
                self.tocar(notas[i].key, notas[i].vel);
            }
            None if !derecho => {
                // Nota nueva en la rejilla, de dos semicorcheas.
                let paso = self.paso();
                let t = (self.tiempo_en(x) / paso).floor() * paso;
                let tecla = self.tecla_en(y);
                self.e.paso(false);
                let n = Note::new(t as u64, (paso * 2.0) as u64, tecla, 100);
                notas.push(n);
                let i = notas.len() - 1;
                self.poner(notas);
                // Queda tomada: se puede arrastrar enseguida para ubicarla o alargarla.
                let notas = self.notas().map(|v| v.0).unwrap_or_default();
                let i = notas.iter().position(|m| m.start == n.start && m.key == n.key).unwrap_or(i);
                *self.arrastre.borrow_mut() = Some(Arrastre { nota: i, borde: true, inicial: n });
                self.tocar(tecla, 100);
            }
            None => {}
        }
    }

    fn arrastrar(&self, dx: f64, dy: f64, fino: bool) {
        let ar = self.arrastre.borrow();
        let Some(a) = ar.as_ref() else { return };
        let Some((mut notas, _, _, _)) = self.notas() else { return };
        let Some(n) = notas.get_mut(a.nota) else { return };
        let paso = self.paso();
        let df = dx / self.zoom.get() * self.sr();
        let ajustar = |v: f64| if fino { v } else { (v / paso).round() * paso };
        if a.borde {
            n.len = ajustar(a.inicial.len as f64 + df).max(paso / 4.0) as u64;
        } else {
            n.start = ajustar(a.inicial.start as f64 + df).max(0.0) as u64;
            let tecla = (a.inicial.key as f64 - (dy / ALTO_NOTA).round()).clamp(0.0, 127.0) as u8;
            if tecla != n.key {
                n.key = tecla;
                self.tocar(tecla, n.vel);
            }
        }
        let nueva = *n;
        drop(ar);
        // La nota sigue siendo la misma aunque se reordene la lista.
        self.poner(notas);
        if let Some(v) = self.notas().map(|v| v.0)
            && let Some(i) = v.iter().position(|m| *m == nueva)
            && let Some(a) = self.arrastre.borrow_mut().as_mut()
        {
            a.nota = i;
        }
    }

    pub fn tick(&self) {
        let r = self.region();
        if r != self.previa.get() {
            self.previa.set(r);
            let texto = match r {
                Some((k, _)) => {
                    let pistas = self.e.pistas.borrow();
                    format!("PIANO ROLL · {} — clic: nota · arrastrar: mover/alargar · doble clic: borrar · rueda sobre la nota: velocidad", pistas[k].nombre)
                }
                None => "Elige una región MIDI (doble clic) para editar sus notas.".into(),
            };
            self.titulo.set_text(&texto);
            // Centrar la vista en las notas de la región.
            if let Some((notas, _, _, _)) = self.notas()
                && !notas.is_empty()
            {
                let (min, max) = notas.iter().fold((127u8, 0u8), |(a, b), n| (a.min(n.key), b.max(n.key)));
                let filas = ((self.area.height() as f64 - REGLA) / ALTO_NOTA).max(12.0);
                self.arriba.set(((min as f64 + max as f64) / 2.0 + filas / 2.0).clamp(filas, 127.0));
            }
            self.offx.set(0.0);
            self.area.queue_draw();
        }
    }

    fn conectar(r: &Rc<Self>) {
        let w = Rc::downgrade(r);
        r.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(r) = w.upgrade() {
                r.dibujar(cr, ancho as f64, alto as f64);
            }
        });
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(r);
        gesto.connect_drag_update(move |g, dx, dy| {
            if let Some(r) = w.upgrade() {
                let fino = g.current_event_state().contains(gtk::gdk::ModifierType::SHIFT_MASK);
                r.arrastrar(dx, dy, fino);
            }
        });
        let w = Rc::downgrade(r);
        gesto.connect_drag_end(move |_, _, _| {
            if let Some(r) = w.upgrade()
                && r.arrastre.borrow_mut().take().is_some()
            {
                r.confirmar();
            }
        });
        r.area.add_controller(gesto);
        // Doble clic y clic derecho: borrar la nota.
        let clic = gtk::GestureClick::new();
        clic.set_button(0);
        let w = Rc::downgrade(r);
        clic.connect_pressed(move |g, n, x, y| {
            let Some(r) = w.upgrade() else { return };
            // Todos los clics pasan por aquí (el arrastre solo mueve lo que se tomó).
            let derecho = g.current_button() == 3;
            r.arrastre.borrow_mut().take();
            r.presionar(x, y, n, derecho);
        });
        r.area.add_controller(clic);
        // Rueda: velocidad sobre una nota; si no, desplazar o zoom.
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let pos = Rc::new(Cell::new((0.0, 0.0)));
        let movimiento = gtk::EventControllerMotion::new();
        {
            let pos = pos.clone();
            movimiento.connect_motion(move |_, x, y| pos.set((x, y)));
        }
        r.area.add_controller(movimiento);
        let w = Rc::downgrade(r);
        rueda.connect_scroll(move |c, dx, dy| {
            let Some(r) = w.upgrade() else { return glib::Propagation::Proceed };
            let estado = c.current_event_state();
            let (x, y) = pos.get();
            if estado.contains(gtk::gdk::ModifierType::CONTROL_MASK) {
                let viejo = r.zoom.get();
                let nuevo = (viejo * if dy < 0.0 { 1.25 } else { 0.8 }).clamp(20.0, 2000.0);
                let t = (x - TECLADO + r.offx.get()) / viejo;
                r.zoom.set(nuevo);
                r.offx.set((t * nuevo - (x - TECLADO)).max(0.0));
            } else if estado.contains(gtk::gdk::ModifierType::SHIFT_MASK) || dx != 0.0 {
                let d = if dx != 0.0 { dx } else { dy };
                r.offx.set((r.offx.get() + d * 40.0).max(0.0));
            } else if let Some((mut notas, origen, _, _)) = r.notas()
                && let Some((i, _)) = r.nota_en(&notas, origen, x, y)
            {
                let n = &mut notas[i];
                n.vel = (n.vel as f64 - dy * 6.0).clamp(1.0, 127.0) as u8;
                r.poner(notas);
                r.confirmar();
            } else {
                r.arriba.set((r.arriba.get() - dy * 3.0).clamp(12.0, 127.0));
            }
            r.area.queue_draw();
            glib::Propagation::Stop
        });
        r.area.add_controller(rueda);
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        cr.set_source_rgb(0.125, 0.133, 0.153);
        let _ = cr.paint();
        let datos = self.notas();
        let primera = self.arriba.get().floor() as i32;
        let filas = ((alto - REGLA) / ALTO_NOTA).ceil() as i32 + 1;
        // Filas: las teclas negras un poco más oscuras; línea en cada Do.
        for f in 0..filas {
            let k = primera - f;
            if !(0..=127).contains(&k) {
                continue;
            }
            let y = self.y_de(k as u8);
            if es_negra(k as u8) {
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.18);
                cr.rectangle(TECLADO, y, ancho - TECLADO, ALTO_NOTA);
                let _ = cr.fill();
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, if k % 12 == 0 { 0.10 } else { 0.035 });
            cr.rectangle(TECLADO, y + ALTO_NOTA - 1.0, ancho - TECLADO, 1.0);
            let _ = cr.fill();
        }
        // Rejilla: semicorcheas, tiempos y compases.
        let paso = self.paso();
        let (n_compas, d) = self.e.metrica.get();
        let por_tiempo = (16 / d.max(1)).max(1) as i64;
        let por_compas = por_tiempo * n_compas as i64;
        let desde = (self.tiempo_en(TECLADO) / paso).floor() as i64;
        let hasta = (self.tiempo_en(ancho) / paso).ceil() as i64;
        let (fuera_ini, fuera_fin) = datos.as_ref().map_or((0.0, 0.0), |(_, origen, inicio, largo)| ((*inicio as i64 - origen) as f64, (*inicio as i64 - origen) as f64 + *largo as f64));
        for s in desde..=hasta {
            let x = self.x_de(s as f64 * paso);
            let a = if s % por_compas == 0 { 0.22 } else if s % por_tiempo == 0 { 0.09 } else { 0.035 };
            cr.set_source_rgba(1.0, 1.0, 1.0, a);
            cr.rectangle(x, REGLA, 1.0, alto - REGLA);
            let _ = cr.fill();
            if s % por_compas == 0 && x > TECLADO {
                cr.set_source_rgba(0.6, 0.64, 0.7, 1.0);
                texto(cr, x + 3.0, 13.0, &(s / por_compas + 1).to_string(), 9.0);
            }
        }
        // Fuera de la región: velo.
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.28);
        if datos.is_some() {
            let x0 = self.x_de(fuera_ini).max(TECLADO);
            cr.rectangle(TECLADO, REGLA, (x0 - TECLADO).max(0.0), alto - REGLA);
            let x1 = self.x_de(fuera_fin).max(TECLADO);
            cr.rectangle(x1, REGLA, (ancho - x1).max(0.0), alto - REGLA);
        } else {
            cr.rectangle(TECLADO, REGLA, ancho - TECLADO, alto - REGLA);
        }
        let _ = cr.fill();
        // Notas: color por velocidad (de azul tenue a naranja).
        if let Some((notas, _, _, _)) = &datos {
            for n in notas {
                let (x0, x1) = (self.x_de(n.start as f64), self.x_de((n.start + n.len) as f64));
                if x1 < TECLADO || x0 > ancho {
                    continue;
                }
                let y = self.y_de(n.key);
                if y + ALTO_NOTA < REGLA || y > alto {
                    continue;
                }
                let v = n.vel as f64 / 127.0;
                let x0c = x0.max(TECLADO);
                redondeado(cr, x0c, y + 1.0, (x1 - x0c).max(3.0), ALTO_NOTA - 2.0, 2.5);
                cr.set_source_rgb(0.30 + 0.62 * v, 0.50 + 0.12 * v, 0.95 - 0.68 * v);
                let _ = cr.fill();
                // Barra de velocidad dentro de la nota.
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.55);
                cr.rectangle(x0c + 2.0, y + ALTO_NOTA - 3.5, ((x1 - x0c - 4.0) * v).max(1.0), 1.5);
                let _ = cr.fill();
            }
        }
        // Teclado.
        for f in 0..filas {
            let k = primera - f;
            if !(0..=127).contains(&k) {
                continue;
            }
            let y = self.y_de(k as u8);
            if es_negra(k as u8) {
                cr.set_source_rgb(0.12, 0.13, 0.15);
            } else {
                cr.set_source_rgb(0.86, 0.88, 0.91);
            }
            cr.rectangle(0.0, y, TECLADO - 1.0, ALTO_NOTA - 1.0);
            let _ = cr.fill();
            if k % 12 == 0 {
                cr.set_source_rgb(0.25, 0.27, 0.32);
                texto(cr, 4.0, y + ALTO_NOTA - 2.0, &nombre_nota(k as u8), 8.0);
            }
        }
        // Regla.
        cr.set_source_rgb(0.15, 0.16, 0.185);
        cr.rectangle(0.0, 0.0, ancho, REGLA);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        cr.rectangle(0.0, REGLA - 1.0, ancho, 1.0);
        let _ = cr.fill();
        // Cursor de reproducción (relativo a la región).
        if let (Some((_, origen, _, _)), Some(m)) = (&datos, &self.e.motor) {
            let pos = m.motor.pos.load(Relaxed) as i64 - origen;
            let x = self.x_de(pos as f64);
            if x > TECLADO && x < ancho {
                cr.set_source_rgb(0.95, 0.96, 0.98);
                cr.rectangle(x, 0.0, 1.5, alto);
                let _ = cr.fill();
            }
        }
    }

    /// Mientras suena, el cursor del roll se mueve.
    pub fn redibujar_si_suena(&self) {
        if self.previa.get().is_some() && self.e.motor.as_ref().is_some_and(|m| m.motor.playing.load(Relaxed)) {
            self.area.queue_draw();
        }
    }
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64) {
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(tam);
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

fn redondeado(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
    cr.close_path();
}
