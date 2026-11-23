//! Ventanita para agregar pistas: el tipo (audio, instrumento / MIDI o bus) con su ícono, cuántas
//! (hasta 128), un nombre opcional y si van dentro de una carpeta nueva.
use crate::App;
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Label, Orientation, cairo, gdk, glib};
use std::{cell::Cell, f64::consts::PI, rc::Rc};

/// Tipos: (clave para `agregar_pistas`, título, explicación, color).
const TIPOS: [(&str, &str, &str, (f64, f64, f64)); 4] = [
    ("audio", "Audio", "Voces, guitarras, micrófonos o archivos de audio", (0.36, 0.62, 0.98)),
    ("instrumento", "Instrumento / MIDI", "Notas MIDI con un sintetizador o un plugin de instrumento", (0.35, 0.82, 0.55)),
    ("bus", "Bus", "Junta pistas o recibe envíos para efectos compartidos", (0.68, 0.52, 0.98)),
    ("video", "Video", "Importa un video completo: su pista de fotogramas y su audio", (0.95, 0.6, 0.35)),
];

/// Ícono dibujado de cada tipo.
fn icono(i: usize, (r, g, b): (f64, f64, f64)) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::new();
    a.set_content_width(34);
    a.set_content_height(34);
    a.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        // Fondo redondeado del color del tipo, translúcido.
        let rad = 8.0;
        cr.new_sub_path();
        cr.arc(w - rad, rad, rad, -PI / 2.0, 0.0);
        cr.arc(w - rad, h - rad, rad, 0.0, PI / 2.0);
        cr.arc(rad, h - rad, rad, PI / 2.0, PI);
        cr.arc(rad, rad, rad, PI, 1.5 * PI);
        cr.close_path();
        cr.set_source_rgba(r, g, b, 0.22);
        let _ = cr.fill();
        cr.set_source_rgb(r, g, b);
        cr.set_line_width(2.0);
        cr.set_line_cap(cairo::LineCap::Round);
        match i {
            // Audio: una onda.
            0 => {
                for (k, alto) in [3.0, 7.0, 11.0, 6.0, 9.0, 4.0, 2.0].iter().enumerate() {
                    let x = 8.0 + k as f64 * 3.0;
                    cr.move_to(x, h / 2.0 - alto);
                    cr.line_to(x, h / 2.0 + alto);
                }
                let _ = cr.stroke();
            }
            // Instrumento: teclas.
            1 => {
                cr.rectangle(7.0, 9.0, w - 14.0, h - 18.0);
                let _ = cr.stroke();
                for k in 1..4 {
                    let x = 7.0 + k as f64 * (w - 14.0) / 4.0;
                    cr.move_to(x, 9.0);
                    cr.line_to(x, h - 9.0);
                }
                let _ = cr.stroke();
                for k in [1.0, 2.0, 3.0] {
                    cr.rectangle(7.0 + k * (w - 14.0) / 4.0 - 2.0, 9.0, 4.0, 9.0);
                }
                let _ = cr.fill();
            }
            // Video: una claqueta (rectángulo con perforaciones).
            3 => {
                cr.rectangle(6.0, 9.0, w - 12.0, h - 18.0);
                let _ = cr.stroke();
                for k in 0..4 {
                    let x = 8.0 + k as f64 * (w - 16.0) / 3.5;
                    cr.rectangle(x, 11.0, 2.5, 2.5);
                    cr.rectangle(x, h - 13.5, 2.5, 2.5);
                }
                let _ = cr.fill();
            }
            // Bus: tres líneas que se juntan en una flecha.
            _ => {
                for y0 in [9.0, h / 2.0, h - 9.0] {
                    cr.move_to(7.0, y0);
                    cr.line_to(w / 2.0, h / 2.0);
                }
                cr.line_to(w - 8.0, h / 2.0);
                let _ = cr.stroke();
                cr.move_to(w - 8.0, h / 2.0);
                cr.line_to(w - 12.0, h / 2.0 - 4.0);
                cr.move_to(w - 8.0, h / 2.0);
                cr.line_to(w - 12.0, h / 2.0 + 4.0);
                let _ = cr.stroke();
            }
        }
    });
    a
}

/// Abre la ventanita sobre `sobre`, apuntando a (x, y).
pub fn abrir(e: &Rc<App>, sobre: &impl IsA<gtk::Widget>, x: f64, y: f64) {
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.add_css_class("agregar-pistas");
    let caja = Caja::new(Orientation::Vertical, 8);
    caja.set_margin_top(10);
    caja.set_margin_bottom(10);
    caja.set_margin_start(10);
    caja.set_margin_end(10);
    let titulo = Label::new(Some("Agregar pistas"));
    titulo.add_css_class("ap-titulo");
    titulo.set_xalign(0.0);
    caja.append(&titulo);
    // Tipos, como fichas que se eligen.
    let elegido = Rc::new(Cell::new(0usize));
    let mut primero: Option<gtk::ToggleButton> = None;
    let mut botones = vec![];
    for (i, (_, nombre, ayuda, color)) in TIPOS.iter().enumerate() {
        let b = gtk::ToggleButton::new();
        b.add_css_class("ap-tipo");
        let fila = Caja::new(Orientation::Horizontal, 10);
        fila.append(&icono(i, *color));
        let textos = Caja::new(Orientation::Vertical, 1);
        textos.set_valign(Align::Center);
        let n = Label::new(Some(nombre));
        n.add_css_class("ap-nombre");
        n.set_xalign(0.0);
        let a = Label::new(Some(ayuda));
        a.add_css_class("info");
        a.set_xalign(0.0);
        a.set_wrap(true);
        a.set_max_width_chars(34);
        textos.append(&n);
        textos.append(&a);
        fila.append(&textos);
        b.set_child(Some(&fila));
        b.set_group(primero.as_ref());
        if primero.is_none() {
            b.set_active(true);
            primero = Some(b.clone());
        }
        let el = elegido.clone();
        b.connect_toggled(move |b| {
            if b.is_active() {
                el.set(i);
            }
        });
        caja.append(&b);
        botones.push(b);
    }
    // Cantidad, nombre y carpeta.
    let opciones = gtk::Grid::new();
    opciones.set_row_spacing(6);
    opciones.set_column_spacing(8);
    let l = Label::new(Some("Cantidad"));
    l.add_css_class("info");
    l.set_xalign(0.0);
    let cantidad = gtk::SpinButton::with_range(1.0, 128.0, 1.0);
    cantidad.set_value(1.0);
    opciones.attach(&l, 0, 0, 1, 1);
    opciones.attach(&cantidad, 1, 0, 1, 1);
    let l2 = Label::new(Some("Nombre"));
    l2.add_css_class("info");
    l2.set_xalign(0.0);
    let nombre = gtk::Entry::new();
    nombre.set_placeholder_text(Some("opcional: Voz, Guitarra, Tom…"));
    nombre.set_hexpand(true);
    opciones.attach(&l2, 0, 1, 1, 1);
    opciones.attach(&nombre, 1, 1, 1, 1);
    let carpeta = gtk::CheckButton::with_label("Ponerlas dentro de una carpeta nueva");
    opciones.attach(&carpeta, 0, 2, 2, 1);
    caja.append(&opciones);
    let agregar = gtk::Button::with_label("Agregar");
    agregar.add_css_class("suggested-action");
    agregar.add_css_class("ap-agregar");
    caja.append(&agregar);
    pop.set_child(Some(&caja));
    let hacer = {
        let (e, pop, elegido, cantidad, nombre, carpeta) = (e.clone(), pop.clone(), elegido.clone(), cantidad.clone(), nombre.clone(), carpeta.clone());
        let sobre_v: gtk::Widget = sobre.clone().upcast();
        Rc::new(move || {
            let (clave, ..) = TIPOS[elegido.get()];
            // Video: se elige el archivo (pista de video y su audio).
            if clave == "video" {
                pop.popdown();
                let s = sobre_v.clone();
                glib::idle_add_local_once(move || {
                    let _ = s.activate_action("app.importar-video", None);
                });
                return;
            }
            let n = cantidad.value() as usize;
            let antes = e.pistas.borrow().len();
            let mut aviso = e.agregar_pistas(clave, n);
            let despues = e.pistas.borrow().len();
            if despues > antes {
                let base = nombre.text().trim().to_string();
                if !base.is_empty() {
                    for (k, p) in e.pistas.borrow_mut().iter_mut().enumerate().skip(antes) {
                        p.nombre = if despues - antes == 1 { base.clone() } else { format!("{base} {}", k - antes + 1) };
                    }
                }
                if carpeta.is_active() {
                    let c = nucleo::pista::crear_carpeta(&mut e.pistas.borrow_mut(), &mut e.carpetas.borrow_mut(), antes, despues - 1);
                    if let (Some(c), false) = (c, base.is_empty()) {
                        if let Some(cp) = e.carpetas.borrow_mut().get_mut(c) {
                            cp.nombre = base.clone();
                        }
                    }
                    aviso.push_str(" en una carpeta");
                }
                let f = e.al_cambiar.borrow().clone();
                if let Some(f) = f {
                    f();
                }
            }
            *e.aviso.borrow_mut() = Some(aviso);
            pop.popdown();
        })
    };
    {
        let h = hacer.clone();
        agregar.connect_clicked(move |_| h());
    }
    {
        let h = hacer.clone();
        nombre.connect_activate(move |_| h());
    }
    pop.connect_closed(|p| p.unparent());
    pop.popup();
    if let Some(b) = botones.first() {
        b.grab_focus();
    }
}
