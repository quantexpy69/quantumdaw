//! Editor de patrones (pestaña «Patrón» del panel de abajo): las notas de la región MIDI elegida como
//! una rejilla de pasos. Cada carril es una nota (el kit de batería GM o notas seguidas desde una
//! octava) y cada columna un paso. Todo se escribe como notas normales de la región: se guarda, suena
//! y se exporta igual, y se sigue editando en el piano roll.
//! - Clic: prende o apaga el paso; arrastrar: pinta (o borra) varios.
//! - Clic derecho: redobles (1, 2, 3 o 4 golpes dentro del paso).
//! - Abajo, la velocidad de cada paso del carril elegido (arrastrar).
//! - Pasos, figura del paso (con tresillos y puntillo), swing y gate reescriben el patrón.
use crate::App;
use engine::{Note, Source};
use gtk::prelude::*;
use gtk::{Box as Caja, Label, Orientation, cairo, glib};
use std::{
    cell::Cell,
    collections::HashMap,
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
};

const NOMBRES: f64 = 118.0;
const ALTO_CARRIL: f64 = 24.0;
const ALTO_VELOCIDAD: f64 = 64.0;
const CARRILES: usize = 16;

/// Kit de batería General MIDI, con los más usados arriba (se ven sin desplazar).
const BATERIA: [(u8, &str); CARRILES] = [
    (36, "Bombo"), (38, "Caja"), (39, "Palmas"), (37, "Aro"), (42, "Hi-hat cerrado"), (44, "Hi-hat pedal"),
    (46, "Hi-hat abierto"), (40, "Caja 2"), (50, "Tom agudo"), (48, "Tom alto"), (47, "Tom medio"), (45, "Tom bajo"),
    (43, "Tom de piso"), (41, "Tom grave"), (49, "Crash"), (51, "Ride"),
];

/// Figuras del paso: (nombre, negras que dura).
const FIGURAS: [(&str, f64); 8] = [("1/4", 1.0), ("1/8", 0.5), ("1/16", 0.25), ("1/32", 0.125), ("1/64", 0.0625), ("1/8 tresillo", 1.0 / 3.0), ("1/16 tresillo", 1.0 / 6.0), ("1/16 puntillo", 0.375)];

const COLORES: [(f64, f64, f64); 6] = [(0.95, 0.6, 0.25), (0.62, 0.45, 0.95), (0.3, 0.78, 0.6), (0.36, 0.6, 0.98), (0.92, 0.42, 0.62), (0.92, 0.82, 0.32)];

fn nombre_nota(k: u8) -> String {
    const N: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];
    format!("{}{}", N[k as usize % 12], k as i32 / 12 - 1)
}

/// Ajustes del patrón con los que se lee y se escribe la rejilla.
#[derive(Clone, Copy, PartialEq)]
struct Ajustes {
    pasos: usize,
    figura: usize,
    swing: f64,
    gate: f64,
}

/// Lo que hay en cada celda (nota, paso): redobles y velocidad.
type Rejilla = HashMap<(u8, usize), (u8, u8)>;

pub struct Patron {
    pub raiz: Caja,
    area: gtk::DrawingArea,
    titulo: Label,
    ajustes: Cell<Ajustes>,
    /// Batería (true) o notas seguidas desde `base`.
    bateria: Cell<bool>,
    base: Cell<u8>,
    /// Carril elegido (para la fila de velocidad) y si al arrastrar se prende o se apaga.
    carril: Cell<usize>,
    pintar: Cell<Option<bool>>,
    velocidad_arr: Cell<bool>,
    /// Último paso tocado al arrastrar (para no repetir).
    ultimo: Cell<Option<(usize, usize)>>,
    previa: Cell<Option<(usize, usize)>>,
    e: Rc<App>,
}

impl Patron {
    pub fn nuevo(e: &Rc<App>) -> Rc<Self> {
        let raiz = Caja::new(Orientation::Vertical, 4);
        let barra = Caja::new(Orientation::Horizontal, 8);
        barra.set_margin_start(10);
        barra.set_margin_end(10);
        let titulo = Label::new(Some("Elige una región MIDI para editarla como patrón."));
        titulo.add_css_class("rack-titulo");
        barra.append(&titulo);
        raiz.append(&barra);
        // Los controles pasan a otra línea si no entran (no ensanchan la ventana).
        let controles = gtk::FlowBox::new();
        controles.set_selection_mode(gtk::SelectionMode::None);
        controles.set_max_children_per_line(12);
        controles.set_column_spacing(4);
        controles.set_row_spacing(2);
        controles.set_margin_start(6);
        controles.set_margin_end(6);
        raiz.append(&controles);
        let area = gtk::DrawingArea::new();
        area.set_vexpand(true);
        area.set_hexpand(true);
        let desplazar = gtk::ScrolledWindow::new();
        desplazar.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        desplazar.set_vexpand(true);
        desplazar.set_child(Some(&area));
        area.set_content_height((CARRILES as f64 * ALTO_CARRIL + ALTO_VELOCIDAD + 30.0) as i32);
        raiz.append(&desplazar);
        let p = Rc::new(Self {
            raiz,
            area,
            titulo,
            ajustes: Cell::new(Ajustes { pasos: 16, figura: 2, swing: 0.0, gate: 0.8 }),
            bateria: Cell::new(true),
            base: Cell::new(48),
            carril: Cell::new(CARRILES - 1),
            pintar: Cell::new(None),
            velocidad_arr: Cell::new(false),
            ultimo: Cell::new(None),
            previa: Cell::new(None),
            e: e.clone(),
        });
        // Controles de la barra.
        let control = |t: &str, w: &gtk::Widget| {
            let grupo = Caja::new(Orientation::Horizontal, 4);
            let l = Label::new(Some(t));
            l.add_css_class("info");
            grupo.append(&l);
            grupo.append(w);
            if let Some(sb) = w.downcast_ref::<gtk::SpinButton>() {
                sb.set_width_chars(3);
            }
            controles.insert(&grupo, -1);
        };
        let modo = gtk::DropDown::from_strings(&["Batería (GM)", "Notas"]);
        modo.add_css_class("chico");
        control("Carriles", modo.upcast_ref());
        let octava = gtk::SpinButton::with_range(0.0, 8.0, 1.0);
        octava.set_value(3.0);
        octava.set_tooltip_text(Some("Octava del carril más bajo (en modo Notas)"));
        octava.set_sensitive(false);
        control("Octava", octava.upcast_ref());
        let pasos = gtk::SpinButton::with_range(1.0, 128.0, 1.0);
        pasos.set_value(16.0);
        control("Pasos", pasos.upcast_ref());
        let figura = gtk::DropDown::from_strings(&FIGURAS.iter().map(|f| f.0).collect::<Vec<_>>());
        figura.set_selected(2);
        figura.add_css_class("chico");
        control("Paso", figura.upcast_ref());
        let swing = gtk::SpinButton::with_range(0.0, 75.0, 5.0);
        swing.set_tooltip_text(Some("Swing: atrasa los pasos pares (%)"));
        control("Swing %", swing.upcast_ref());
        let gate = gtk::SpinButton::with_range(10.0, 100.0, 5.0);
        gate.set_value(80.0);
        gate.set_tooltip_text(Some("Largo de cada nota, en % del paso"));
        control("Gate %", gate.upcast_ref());
        let repetir = gtk::Button::with_label("Repetir en toda la región");
        repetir.add_css_class("chico");
        repetir.set_tooltip_text(Some("Copia el patrón hasta el final de la región"));
        let limpiar = gtk::Button::with_label("Limpiar");
        limpiar.add_css_class("chico");
        controles.insert(&repetir, -1);
        controles.insert(&limpiar, -1);
        {
            let (w, oct) = (Rc::downgrade(&p), octava.clone());
            modo.connect_selected_notify(move |d| {
                if let Some(p) = w.upgrade() {
                    p.bateria.set(d.selected() == 0);
                    oct.set_sensitive(d.selected() == 1);
                    p.area.queue_draw();
                }
            });
        }
        {
            let w = Rc::downgrade(&p);
            octava.connect_value_changed(move |s| {
                if let Some(p) = w.upgrade() {
                    p.base.set(((s.value() as u8) + 1) * 12);
                    p.area.queue_draw();
                }
            });
        }
        // Pasos, figura, swing y gate: se lee la rejilla con los ajustes viejos y se reescribe.
        let cambiar = |p: &Rc<Self>, f: &dyn Fn(&mut Ajustes)| {
            let viejo = p.ajustes.get();
            let mut nuevo = viejo;
            f(&mut nuevo);
            if nuevo == viejo {
                return;
            }
            let rej = p.leer(viejo);
            p.ajustes.set(nuevo);
            if !rej.is_empty() {
                p.e.paso(true);
                p.escribir(&rej, viejo);
            }
            p.area.queue_draw();
        };
        {
            let w = Rc::downgrade(&p);
            pasos.connect_value_changed(move |s| {
                if let Some(p) = w.upgrade() {
                    cambiar(&p, &|a| a.pasos = s.value() as usize);
                }
            });
        }
        {
            let w = Rc::downgrade(&p);
            figura.connect_selected_notify(move |d| {
                if let Some(p) = w.upgrade() {
                    cambiar(&p, &|a| a.figura = d.selected() as usize);
                }
            });
        }
        {
            let w = Rc::downgrade(&p);
            swing.connect_value_changed(move |s| {
                if let Some(p) = w.upgrade() {
                    cambiar(&p, &|a| a.swing = s.value() / 100.0);
                }
            });
        }
        {
            let w = Rc::downgrade(&p);
            gate.connect_value_changed(move |s| {
                if let Some(p) = w.upgrade() {
                    cambiar(&p, &|a| a.gate = s.value() / 100.0);
                }
            });
        }
        {
            let w = Rc::downgrade(&p);
            repetir.connect_clicked(move |_| {
                if let Some(p) = w.upgrade() {
                    p.repetir();
                }
            });
        }
        {
            let w = Rc::downgrade(&p);
            limpiar.connect_clicked(move |_| {
                let Some(p) = w.upgrade() else { return };
                let a = p.ajustes.get();
                p.e.paso(false);
                p.escribir(&Rejilla::new(), a);
            });
        }
        Self::conectar(&p);
        p
    }

    fn sr(&self) -> f64 {
        self.e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64)
    }

    /// La región MIDI elegida: (pista, región, notas, offset, largo).
    fn region(&self) -> Option<(usize, usize, Vec<Note>, u64, u64)> {
        let (k, j) = self.e.region.get()?;
        let pistas = self.e.pistas.borrow();
        let c = pistas.get(k)?.clips.get(j)?;
        Some((k, j, (**c.notes()?).clone(), c.offset, c.len))
    }

    /// Frames de un paso.
    fn paso_frames(&self, a: Ajustes) -> f64 {
        let negra = 60.0 / self.e.bpm.get() as f64 * self.sr();
        negra * FIGURAS[a.figura.min(FIGURAS.len() - 1)].1
    }

    /// Dónde empieza el paso `s` (con swing en los pares), en frames de la región.
    fn inicio_paso(&self, a: Ajustes, offset: u64, s: usize) -> f64 {
        let paso = self.paso_frames(a);
        offset as f64 + s as f64 * paso + if s % 2 == 1 { a.swing * paso * 0.5 } else { 0.0 }
    }

    /// La nota de cada carril.
    fn teclas(&self) -> Vec<(u8, String)> {
        if self.bateria.get() {
            BATERIA.iter().map(|(k, n)| (*k, n.to_string())).collect()
        } else {
            let b = self.base.get();
            (0..CARRILES).rev().map(|i| ((b as usize + i).min(127) as u8, nombre_nota((b as usize + i).min(127) as u8))).collect()
        }
    }

    /// Lee la rejilla de las notas de la región con unos ajustes.
    fn leer(&self, a: Ajustes) -> Rejilla {
        let mut rej = Rejilla::new();
        let Some((_, _, notas, offset, _)) = self.region() else { return rej };
        let paso = self.paso_frames(a);
        for s in 0..a.pasos {
            let t = self.inicio_paso(a, offset, s);
            // Ventana del paso: un poco antes de su comienzo hasta antes del siguiente (los
            // redobles entran; con swing fuerte no se pisa con el paso que sigue).
            let fin = (t + paso * 0.9).min(self.inicio_paso(a, offset, s + 1) - paso * 0.1);
            for n in notas.iter().filter(|n| (n.start as f64) >= t - paso * 0.25 && (n.start as f64) < fin) {
                let c = rej.entry((n.key, s)).or_insert((0, n.vel));
                c.0 = (c.0 + 1).min(4);
                c.1 = c.1.max(n.vel);
            }
        }
        rej
    }

    /// Escribe la rejilla: quita las notas de los pasos del patrón (leídos con `viejo`) y pone las
    /// de `rej` con los ajustes actuales. Las notas fuera del patrón no se tocan.
    fn escribir(&self, rej: &Rejilla, viejo: Ajustes) {
        let Some((k, j, notas, offset, largo)) = self.region() else { return };
        let a = self.ajustes.get();
        let (pv, pn) = (self.paso_frames(viejo), self.paso_frames(a));
        let fin_viejo = self.inicio_paso(viejo, offset, 0) + viejo.pasos as f64 * pv;
        let ini = offset as f64 - pv * 0.25;
        let mut quedan: Vec<Note> = notas.into_iter().filter(|n| (n.start as f64) < ini || (n.start as f64) >= fin_viejo - pv * 0.25).collect();
        for (&(tecla, s), &(golpes, vel)) in rej {
            if s >= a.pasos {
                continue;
            }
            let t = self.inicio_paso(a, offset, s);
            let golpes = golpes.max(1) as f64;
            for g in 0..golpes as usize {
                let inicio = t + g as f64 * pn / golpes;
                quedan.push(Note::new(inicio.max(0.0) as u64, (pn / golpes * a.gate).max(1.0) as u64, tecla, vel.max(1)));
            }
        }
        quedan.sort_by_key(|n| (n.start, n.key));
        // La región crece si el patrón no entra.
        let necesario = (a.pasos as f64 * pn).ceil() as u64;
        if let Some(c) = self.e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            c.src = Source::Midi(Arc::new(quedan));
            c.len = largo.max(necesario);
        }
        self.e.cambios.set(true);
        self.e.reconstruir();
        let f = self.e.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        self.area.queue_draw();
    }

    /// Copia el patrón hasta el final de la región.
    fn repetir(&self) {
        let Some((k, j, notas, offset, largo)) = self.region() else { return };
        let a = self.ajustes.get();
        let ciclo = a.pasos as f64 * self.paso_frames(a);
        if ciclo < 1.0 {
            return;
        }
        let fin = (offset + largo) as f64;
        let base: Vec<Note> = notas.iter().filter(|n| (n.start as f64) >= offset as f64 && (n.start as f64) < offset as f64 + ciclo).copied().collect();
        let mut v: Vec<Note> = notas.into_iter().filter(|n| (n.start as f64) < offset as f64 + ciclo).collect();
        let mut vez = 1.0;
        while offset as f64 + vez * ciclo < fin {
            for n in &base {
                let s = n.start as f64 + vez * ciclo;
                if s < fin {
                    v.push(Note { start: s as u64, ..*n });
                }
            }
            vez += 1.0;
        }
        v.sort_by_key(|n| (n.start, n.key));
        self.e.paso(false);
        if let Some(c) = self.e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            c.src = Source::Midi(Arc::new(v));
        }
        self.e.cambios.set(true);
        self.e.reconstruir();
        let f = self.e.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        *self.e.aviso.borrow_mut() = Some(format!("Patrón repetido {vez:.0} veces"));
    }

    /// Para capturas (`QUANTUM_PRUEBA_PATRON`): pista de batería con un ritmo de 16 pasos.
    pub fn prueba(&self) {
        let n = self.e.pistas.borrow().len();
        let largo = (self.paso_frames(self.ajustes.get()) * 16.0) as u64;
        let clip = engine::Clip::new(Source::Midi(Arc::new(vec![])), 0, largo);
        let p = nucleo::pista::Pista::nueva("Batería".into(), nucleo::pista::COLORES[n % nucleo::pista::COLORES.len()], nucleo::pista::TipoPista::Instrumento, vec![clip]);
        self.e.pistas.borrow_mut().push(p);
        self.e.elegida.set(Some(n));
        self.e.region.set(Some((n, 0)));
        let mut rej = Rejilla::new();
        for s in [0, 4, 8, 10, 12] {
            rej.insert((36, s), (1, 120));
        }
        for s in [4, 12] {
            rej.insert((38, s), (1, 110));
        }
        for s in (0..16).step_by(2) {
            rej.insert((42, s), (1, if s % 4 == 0 { 100 } else { 70 }));
        }
        rej.insert((42, 15), (3, 80));
        rej.insert((46, 14), (1, 90));
        rej.insert((39, 12), (1, 95));
        rej.insert((49, 0), (1, 100));
        let a = self.ajustes.get();
        self.escribir(&rej, a);
        self.carril.set(4);
    }

    fn tocar(&self, tecla: u8, vel: u8) {
        let Some(m) = self.e.motor.as_ref().map(|m| m.motor.clone()) else { return };
        if let Ok(mut tx) = m.midi_tx.lock() {
            let _ = tx.push([0x90, tecla, vel]);
        }
        glib::timeout_add_local_once(std::time::Duration::from_millis(180), move || {
            if let Ok(mut tx) = m.midi_tx.lock() {
                let _ = tx.push([0x80, tecla, 0]);
            }
        });
    }

    /// Geometría: ancho de cada paso.
    fn ancho_paso(&self) -> f64 {
        ((self.area.width() as f64 - NOMBRES - 8.0) / self.ajustes.get().pasos.max(1) as f64).max(6.0)
    }

    /// La celda bajo (x, y): (carril, paso).
    fn celda_en(&self, x: f64, y: f64) -> Option<(usize, usize)> {
        let a = self.ajustes.get();
        if x < NOMBRES || y < 0.0 {
            return None;
        }
        let (c, s) = ((y / ALTO_CARRIL) as usize, ((x - NOMBRES) / self.ancho_paso()) as usize);
        (c < CARRILES && s < a.pasos).then_some((c, s))
    }

    fn y_velocidad(&self) -> f64 {
        CARRILES as f64 * ALTO_CARRIL + 14.0
    }

    /// Cambia una celda (prender, apagar o redobles) y escribe.
    fn poner(&self, carril: usize, paso: usize, valor: Option<(u8, u8)>) {
        let a = self.ajustes.get();
        let mut rej = self.leer(a);
        let tecla = self.teclas()[carril].0;
        match valor {
            Some(v) => {
                rej.insert((tecla, paso), v);
            }
            None => {
                rej.remove(&(tecla, paso));
            }
        }
        self.escribir(&rej, a);
    }

    fn conectar(p: &Rc<Self>) {
        let w = Rc::downgrade(p);
        p.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(p) = w.upgrade() {
                p.dibujar(cr, ancho as f64, alto as f64);
            }
        });
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(p);
        gesto.connect_drag_begin(move |_, x, y| {
            let Some(p) = w.upgrade() else { return };
            if p.region().is_none() {
                return;
            }
            if y >= p.y_velocidad() {
                p.velocidad_arr.set(true);
                p.e.paso(false);
                p.velocidad(x, y);
                return;
            }
            let Some((c, s)) = p.celda_en(x, y) else { return };
            p.carril.set(c);
            let tecla = p.teclas()[c].0;
            let prendida = p.leer(p.ajustes.get()).contains_key(&(tecla, s));
            p.e.paso(false);
            p.pintar.set(Some(!prendida));
            p.ultimo.set(Some((c, s)));
            p.poner(c, s, (!prendida).then_some((1, 100)));
            if !prendida {
                p.tocar(tecla, 100);
            }
        });
        let w = Rc::downgrade(p);
        gesto.connect_drag_update(move |g, dx, dy| {
            let Some(p) = w.upgrade() else { return };
            let (x0, y0) = g.start_point().unwrap_or((0.0, 0.0));
            let (x, y) = (x0 + dx, y0 + dy);
            if p.velocidad_arr.get() {
                p.velocidad(x, y);
                return;
            }
            let Some(pintar) = p.pintar.get() else { return };
            if let Some((c, s)) = p.celda_en(x, y)
                && p.ultimo.get() != Some((c, s))
            {
                p.ultimo.set(Some((c, s)));
                let tecla = p.teclas()[c].0;
                let prendida = p.leer(p.ajustes.get()).contains_key(&(tecla, s));
                if prendida != pintar {
                    p.poner(c, s, pintar.then_some((1, 100)));
                }
            }
        });
        let w = Rc::downgrade(p);
        gesto.connect_drag_end(move |_, _, _| {
            if let Some(p) = w.upgrade() {
                p.pintar.set(None);
                p.velocidad_arr.set(false);
                p.ultimo.set(None);
            }
        });
        p.area.add_controller(gesto);
        // Clic derecho: redobles (1 → 2 → 3 → 4 → 1) en un paso prendido.
        let derecho = gtk::GestureClick::new();
        derecho.set_button(3);
        let w = Rc::downgrade(p);
        derecho.connect_pressed(move |_, _, x, y| {
            let Some(p) = w.upgrade() else { return };
            let Some((c, s)) = p.celda_en(x, y) else { return };
            let tecla = p.teclas()[c].0;
            let rej = p.leer(p.ajustes.get());
            let (golpes, vel) = rej.get(&(tecla, s)).copied().unwrap_or((0, 100));
            p.e.paso(false);
            p.poner(c, s, Some((golpes % 4 + 1, vel)));
        });
        p.area.add_controller(derecho);
    }

    /// Arrastrar en la fila de velocidad: la del paso bajo el mouse (carril elegido).
    fn velocidad(&self, x: f64, y: f64) {
        let a = self.ajustes.get();
        let s = ((x - NOMBRES) / self.ancho_paso()).floor();
        if s < 0.0 || s as usize >= a.pasos {
            return;
        }
        let s = s as usize;
        let tecla = self.teclas()[self.carril.get()].0;
        let mut rej = self.leer(a);
        if let Some(c) = rej.get_mut(&(tecla, s)) {
            let y0 = self.y_velocidad();
            c.1 = ((1.0 - ((y - y0) / ALTO_VELOCIDAD).clamp(0.0, 1.0)) * 126.0 + 1.0) as u8;
            self.escribir(&rej, a);
        }
    }

    pub fn tick(&self) {
        let r = self.region().map(|(k, j, ..)| (k, j));
        if r != self.previa.get() {
            self.previa.set(r);
            let texto = match r {
                Some((k, _)) => format!("PATRÓN · {}", self.e.pistas.borrow().get(k).map(|p| p.nombre.clone()).unwrap_or_default()),
                None => "Elige una región MIDI (o crea una con doble clic en una pista de instrumento).".into(),
            };
            self.titulo.set_text(&texto);
            self.area.queue_draw();
        }
        if self.e.motor.as_ref().is_some_and(|m| m.motor.playing.load(Relaxed)) {
            self.area.queue_draw();
        }
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, _alto: f64) {
        cr.set_source_rgb(0.149, 0.149, 0.149);
        let _ = cr.paint();
        let Some((k, j, _, offset, _)) = self.region() else {
            cr.set_source_rgba(0.62, 0.62, 0.62, 1.0);
            texto(cr, 16.0, 30.0, "Elige una región MIDI en el arreglo (o doble clic en una pista de instrumento para crear una).", 11.0, false);
            return;
        };
        let a = self.ajustes.get();
        let rej = self.leer(a);
        let teclas = self.teclas();
        let w = self.ancho_paso();
        // Paso que suena ahora.
        let sonando = self.e.motor.as_ref().filter(|m| m.motor.playing.load(Relaxed)).and_then(|m| {
            let origen = self.e.pistas.borrow().get(k)?.clips.get(j)?.origin();
            let rel = m.motor.pos.load(Relaxed) as f64 - origen as f64 - offset as f64;
            let ciclo = a.pasos as f64 * self.paso_frames(a);
            (rel >= 0.0 && ciclo > 0.0).then(|| ((rel % ciclo) / self.paso_frames(a)) as usize)
        });
        for (c, (tecla, nombre)) in teclas.iter().enumerate() {
            let y = c as f64 * ALTO_CARRIL;
            let (r, g, b) = COLORES[c % COLORES.len()];
            // Nombre del carril.
            if c == self.carril.get() {
                cr.set_source_rgba(0.094, 0.467, 0.949, 0.22);
                cr.rectangle(0.0, y, NOMBRES, ALTO_CARRIL);
                let _ = cr.fill();
            }
            redondeado(cr, 8.0, y + 7.0, 10.0, 10.0, 3.0);
            cr.set_source_rgb(r, g, b);
            let _ = cr.fill();
            cr.set_source_rgb(0.86, 0.88, 0.92);
            texto(cr, 24.0, y + 16.0, nombre, 10.0, false);
            // Pasos.
            for s in 0..a.pasos {
                let x = NOMBRES + s as f64 * w;
                let celda = rej.get(&(*tecla, s));
                let compas = (s / 4) % 2 == 0;
                redondeado(cr, x + 1.5, y + 2.0, w - 3.0, ALTO_CARRIL - 4.0, 3.0);
                match celda {
                    Some(&(golpes, vel)) => {
                        let v = 0.45 + 0.55 * vel as f64 / 127.0;
                        cr.set_source_rgba(r, g, b, v);
                        let _ = cr.fill();
                        // Redobles: rayitas dentro del paso.
                        if golpes > 1 {
                            cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
                            for gk in 1..golpes {
                                cr.rectangle(x + 1.5 + (w - 3.0) * gk as f64 / golpes as f64, y + 4.0, 1.5, ALTO_CARRIL - 8.0);
                            }
                            let _ = cr.fill();
                        }
                    }
                    None => {
                        cr.set_source_rgba(1.0, 1.0, 1.0, if compas { 0.075 } else { 0.045 });
                        let _ = cr.fill();
                    }
                }
                if sonando == Some(s) {
                    redondeado(cr, x + 1.5, y + 2.0, w - 3.0, ALTO_CARRIL - 4.0, 3.0);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.25);
                    let _ = cr.fill();
                }
            }
        }
        // Fila de velocidad del carril elegido.
        let yv = self.y_velocidad();
        cr.set_source_rgba(0.62, 0.62, 0.62, 1.0);
        texto(cr, 10.0, yv + 14.0, "Velocidad", 10.0, true);
        texto(cr, 10.0, yv + 30.0, &teclas[self.carril.get()].1, 9.0, false);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.04);
        cr.rectangle(NOMBRES, yv, ancho - NOMBRES - 8.0, ALTO_VELOCIDAD);
        let _ = cr.fill();
        let tecla = teclas[self.carril.get()].0;
        let (r, g, b) = COLORES[self.carril.get() % COLORES.len()];
        for s in 0..a.pasos {
            if let Some(&(_, vel)) = rej.get(&(tecla, s)) {
                let alto_b = ALTO_VELOCIDAD * vel as f64 / 127.0;
                redondeado(cr, NOMBRES + s as f64 * w + 2.0, yv + ALTO_VELOCIDAD - alto_b, w - 4.0, alto_b, 2.0);
                cr.set_source_rgb(r, g, b);
                let _ = cr.fill();
            }
        }
    }
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64, negrita: bool) {
    cr.select_font_face("Rubik", cairo::FontSlant::Normal, if negrita { cairo::FontWeight::Bold } else { cairo::FontWeight::Normal });
    cr.set_font_size(tam);
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

fn redondeado(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
    cr.close_path();
}
