//! Teclado virtual (pestaña del panel de abajo): un piano de tres octavas que se toca con el mouse
//! y, con «Tocar con la computadora» encendido, con las teclas de la computadora:
//! A W S E D F T G Y H U J K O L P Ñ = de Do a Mi de la octava siguiente; Z/X bajan o suben una
//! octava; C/V bajan o suben la velocidad. Las notas van al motor como las de un teclado MIDI
//! (suenan en la pista de instrumento elegida y se graban).
use crate::App;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
};

/// Teclas de la computadora y su distancia en semitonos desde el Do de la octava elegida.
const MAPA: [(char, u8); 17] = [
    ('a', 0), ('w', 1), ('s', 2), ('e', 3), ('d', 4), ('f', 5), ('t', 6), ('g', 7), ('y', 8), ('h', 9), ('u', 10), ('j', 11),
    ('k', 12), ('o', 13), ('l', 14), ('p', 15), ('ñ', 16),
];

const OCTAVAS: u8 = 3;

/// Atajos guardados: acción y sus teclas.
pub type Atajos = Vec<(String, Vec<String>)>;

pub struct Teclado {
    pub raiz: gtk::Box,
    area: gtk::DrawingArea,
    /// Do más grave que se ve (y donde empieza la tecla A).
    base: Cell<u8>,
    velocidad: Cell<u8>,
    sonando: RefCell<BTreeSet<u8>>,
    /// Nota tomada con el mouse.
    mouse: Cell<Option<u8>>,
    pub computadora: gtk::ToggleButton,
    info: gtk::Label,
    e: Rc<App>,
}

fn es_negra(k: u8) -> bool {
    matches!(k % 12, 1 | 3 | 6 | 8 | 10)
}

fn nombre(k: u8) -> String {
    const N: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];
    format!("{}{}", N[k as usize % 12], k as i32 / 12 - 1)
}

impl Teclado {
    pub fn nuevo(e: &Rc<App>) -> Rc<Self> {
        let raiz = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let fila = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        fila.set_margin_start(10);
        let computadora = gtk::ToggleButton::with_label("Tocar con la computadora");
        computadora.set_tooltip_text(Some("A W S E D F T G Y H U J K: notas · Z/X: octava · C/V: velocidad (los atajos de una letra se apagan mientras tanto)"));
        let info = gtk::Label::new(None);
        info.add_css_class("info");
        fila.append(&computadora);
        fila.append(&info);
        raiz.append(&fila);
        let area = gtk::DrawingArea::new();
        area.set_vexpand(true);
        area.set_hexpand(true);
        area.set_content_height(90);
        raiz.append(&area);
        let t = Rc::new(Self { raiz, area, base: Cell::new(48), velocidad: Cell::new(100), sonando: RefCell::new(BTreeSet::new()), mouse: Cell::new(None), computadora, info, e: e.clone() });
        t.actualizar_info();
        let w = Rc::downgrade(&t);
        t.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(t) = w.upgrade() {
                t.dibujar(cr, ancho as f64, alto as f64);
            }
        });
        // Mouse: presionar toca, soltar apaga; arrastrar pasa de tecla en tecla.
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(&t);
        gesto.connect_drag_begin(move |_, x, y| {
            if let Some(t) = w.upgrade()
                && let Some(k) = t.tecla_en(x, y)
            {
                t.mouse.set(Some(k));
                t.prender(k);
            }
        });
        let w = Rc::downgrade(&t);
        gesto.connect_drag_update(move |g, dx, dy| {
            let Some(t) = w.upgrade() else { return };
            let (x0, y0) = g.start_point().unwrap_or((0.0, 0.0));
            let nueva = t.tecla_en(x0 + dx, y0 + dy);
            if nueva != t.mouse.get() {
                if let Some(k) = t.mouse.get() {
                    t.apagar(k);
                }
                if let Some(k) = nueva {
                    t.prender(k);
                }
                t.mouse.set(nueva);
            }
        });
        let w = Rc::downgrade(&t);
        gesto.connect_drag_end(move |_, _, _| {
            if let Some(t) = w.upgrade()
                && let Some(k) = t.mouse.take()
            {
                t.apagar(k);
            }
        });
        t.area.add_controller(gesto);
        t
    }

    fn actualizar_info(&self) {
        self.info.set_text(&format!("Desde {} (Z/X) · velocidad {} (C/V)", nombre(self.base.get()), self.velocidad.get()));
    }

    fn enviar(&self, ev: [u8; 3]) {
        if let Some(m) = &self.e.motor
            && let Ok(mut tx) = m.motor.midi_tx.lock()
        {
            let _ = tx.push(ev);
        }
    }

    fn prender(&self, k: u8) {
        if self.sonando.borrow_mut().insert(k) {
            self.enviar([0x90, k, self.velocidad.get()]);
            self.area.queue_draw();
        }
    }

    fn apagar(&self, k: u8) {
        if self.sonando.borrow_mut().remove(&k) {
            self.enviar([0x80, k, 0]);
            self.area.queue_draw();
        }
    }

    /// Apaga todo lo que suena (al apagar el modo o cambiar de octava).
    pub fn silencio(&self) {
        let notas: Vec<u8> = self.sonando.borrow().iter().copied().collect();
        for k in notas {
            self.apagar(k);
        }
    }

    /// Una tecla de la computadora (presionada o soltada). Devuelve si la usó.
    pub fn tecla(&self, tecla: gdk::Key, presionada: bool) -> bool {
        let Some(c) = tecla.to_unicode().map(|c| c.to_lowercase().next().unwrap_or(c)) else { return false };
        if let Some(&(_, d)) = MAPA.iter().find(|(m, _)| *m == c) {
            let k = (self.base.get() as u16 + d as u16).min(127) as u8;
            if presionada { self.prender(k) } else { self.apagar(k) }
            return true;
        }
        if !presionada {
            return matches!(c, 'z' | 'x' | 'c' | 'v');
        }
        match c {
            'z' | 'x' => {
                self.silencio();
                let b = self.base.get() as i32 + if c == 'z' { -12 } else { 12 };
                self.base.set(b.clamp(0, 108) as u8);
            }
            'c' | 'v' => {
                let v = self.velocidad.get() as i32 + if c == 'c' { -10 } else { 10 };
                self.velocidad.set(v.clamp(10, 127) as u8);
            }
            _ => return false,
        }
        self.actualizar_info();
        self.area.queue_draw();
        true
    }

    /// Teclas blancas visibles y su ancho.
    fn blancas(&self, ancho: f64) -> (Vec<u8>, f64) {
        let b = self.base.get();
        let v: Vec<u8> = (b..(b + 12 * OCTAVAS + 1).min(128)).filter(|&k| !es_negra(k)).collect();
        let w = (ancho - 20.0) / v.len().max(1) as f64;
        (v, w)
    }

    fn tecla_en(&self, x: f64, y: f64) -> Option<u8> {
        let (ancho, alto) = (self.area.width() as f64, self.area.height() as f64);
        let (blancas, w) = self.blancas(ancho);
        let i = ((x - 10.0) / w).floor();
        if i < 0.0 || i as usize >= blancas.len() || y < 0.0 || y > alto {
            return None;
        }
        let k = blancas[i as usize];
        // Arriba (60 % del alto) pueden estar las negras, que tapan a las blancas.
        if y < alto * 0.6 {
            let dentro = (x - 10.0) / w - i;
            if dentro > 0.65 && k < 127 && es_negra(k + 1) {
                return Some(k + 1);
            }
            if dentro < 0.35 && k > 0 && es_negra(k - 1) && k > self.base.get() {
                return Some(k - 1);
            }
        }
        Some(k)
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        cr.set_source_rgb(0.149, 0.149, 0.149);
        let _ = cr.paint();
        let (blancas, w) = self.blancas(ancho);
        let sonando = self.sonando.borrow();
        let base = self.base.get();
        let etiqueta = |k: u8| MAPA.iter().find(|(_, d)| base as u16 + *d as u16 == k as u16).map(|(c, _)| c.to_ascii_uppercase());
        let modo = self.computadora.is_active();
        for (i, &k) in blancas.iter().enumerate() {
            let x = 10.0 + i as f64 * w;
            if sonando.contains(&k) {
                cr.set_source_rgb(0.941, 0.525, 0.176);
            } else {
                cr.set_source_rgb(0.88, 0.9, 0.93);
            }
            cr.rectangle(x + 0.5, 4.0, w - 1.0, alto - 8.0);
            let _ = cr.fill();
            cr.set_source_rgb(0.35, 0.37, 0.42);
            texto(cr, x + 4.0, alto - 10.0, &if k % 12 == 0 { nombre(k) } else { String::new() }, 9.0);
            if modo && let Some(c) = etiqueta(k) {
                cr.set_source_rgb(0.941, 0.525, 0.176);
                texto(cr, x + w / 2.0 - 3.0, alto - 24.0, &c.to_string(), 10.0);
            }
        }
        for (i, &k) in blancas.iter().enumerate() {
            if k >= 127 || !es_negra(k + 1) || i + 1 >= blancas.len() {
                continue;
            }
            let x = 10.0 + (i as f64 + 0.65) * w;
            if sonando.contains(&(k + 1)) {
                cr.set_source_rgb(0.941, 0.525, 0.176);
            } else {
                cr.set_source_rgb(0.120, 0.120, 0.120);
            }
            cr.rectangle(x, 4.0, w * 0.7, (alto - 8.0) * 0.6);
            let _ = cr.fill();
            if modo && let Some(c) = etiqueta(k + 1) {
                cr.set_source_rgb(0.75, 0.82, 1.0);
                texto(cr, x + w * 0.35 - 3.0, (alto - 8.0) * 0.6 - 4.0, &c.to_string(), 9.0);
            }
        }
    }
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64) {
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(tam);
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

/// Los atajos de una sola tecla sin modificadores (que el teclado de la computadora necesita):
/// se apagan mientras se toca y se devuelven después. Espacio, Inicio, Fin y Supr se quedan.
pub fn atajos_simples(app: &gtk::Application) -> Atajos {
    app.list_action_descriptions()
        .iter()
        .filter_map(|a| {
            let teclas: Vec<String> = app.accels_for_action(a).iter().map(|s| s.to_string()).collect();
            let simples = teclas.iter().any(|t| {
                let (k, m) = gtk::accelerator_parse(t).unwrap_or((gdk::Key::VoidSymbol, gdk::ModifierType::empty()));
                m.is_empty() && k.to_unicode().is_some_and(|c| !c.is_whitespace())
            });
            simples.then(|| (a.to_string(), teclas))
        })
        .collect()
}

pub fn apagar_atajos(app: &gtk::Application, guardados: &[(String, Vec<String>)]) {
    for (a, _) in guardados {
        app.set_accels_for_action(a, &[]);
    }
}

pub fn devolver_atajos(app: &gtk::Application, guardados: &[(String, Vec<String>)]) {
    for (a, t) in guardados {
        let t: Vec<&str> = t.iter().map(String::as_str).collect();
        app.set_accels_for_action(a, &t);
    }
}

/// Engancha el teclado a la ventana: con el modo encendido, las teclas van al piano.
pub fn conectar(t: &Rc<Teclado>, app: &gtk::Application, ventana: &gtk::ApplicationWindow) {
    let guardados: Rc<RefCell<Atajos>> = Rc::new(RefCell::new(vec![]));
    {
        let (app, guardados, w) = (app.clone(), guardados.clone(), Rc::downgrade(t));
        t.computadora.connect_toggled(move |b| {
            if b.is_active() {
                let g = atajos_simples(&app);
                apagar_atajos(&app, &g);
                *guardados.borrow_mut() = g;
            } else {
                devolver_atajos(&app, &guardados.borrow());
                guardados.borrow_mut().clear();
                if let Some(t) = w.upgrade() {
                    t.silencio();
                }
            }
            if let Some(t) = w.upgrade() {
                t.area.queue_draw();
            }
        });
    }
    let teclas = gtk::EventControllerKey::new();
    teclas.set_propagation_phase(gtk::PropagationPhase::Capture);
    let w = Rc::downgrade(t);
    teclas.connect_key_pressed(move |_, tecla, _, estado| {
        let Some(t) = w.upgrade() else { return glib::Propagation::Proceed };
        let libre = !estado.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK);
        // No mientras se escribe en un campo de texto.
        let escribiendo = t.e.en_inicio.get() || t.raiz.root().and_then(|r| r.focus()).is_some_and(|f| f.is::<gtk::Text>());
        if t.computadora.is_active() && libre && !escribiendo && t.tecla(tecla, true) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
    });
    let w = Rc::downgrade(t);
    teclas.connect_key_released(move |_, tecla, _, _| {
        if let Some(t) = w.upgrade()
            && t.computadora.is_active()
        {
            t.tecla(tecla, false);
        }
    });
    ventana.add_controller(teclas);
}
