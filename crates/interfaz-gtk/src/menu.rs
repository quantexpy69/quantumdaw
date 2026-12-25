//! Menú contextual de QUANTUM: letra más grande, un ícono por opción y el atajo a la derecha.
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Label, Orientation, gdk, glib};
use std::rc::Rc;

pub enum Item {
    Titulo(String),
    Opcion { icono: &'static str, texto: String, atajo: &'static str, accion: Box<dyn Fn()> },
    Separador,
}

/// Atajo para armar una opción.
pub fn opcion(icono: &'static str, texto: impl Into<String>, atajo: &'static str, accion: impl Fn() + 'static) -> Item {
    Item::Opcion { icono, texto: texto.into(), atajo, accion: Box::new(accion) }
}

/// Muestra el menú sobre `sobre`, en (x, y).
pub fn mostrar(sobre: &impl IsA<gtk::Widget>, x: f64, y: f64, items: Vec<Item>) {
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.set_has_arrow(false);
    pop.set_position(gtk::PositionType::Bottom);
    pop.add_css_class("menu-quantum");
    let caja = Caja::new(Orientation::Vertical, 1);
    for item in items {
        match item {
            Item::Titulo(t) => {
                let l = Label::new(Some(&t));
                l.add_css_class("menu-titulo");
                l.set_xalign(0.0);
                caja.append(&l);
            }
            Item::Separador => {
                let s = gtk::Separator::new(Orientation::Horizontal);
                s.add_css_class("menu-separador");
                caja.append(&s);
            }
            Item::Opcion { icono, texto, atajo, accion } => {
                let fila = Caja::new(Orientation::Horizontal, 10);
                let img = gtk::Image::from_icon_name(icono);
                img.set_pixel_size(16);
                img.add_css_class("menu-icono");
                let l = Label::new(Some(&texto));
                l.set_xalign(0.0);
                l.set_hexpand(true);
                fila.append(&img);
                fila.append(&l);
                if !atajo.is_empty() {
                    let a = Label::new(Some(atajo));
                    a.add_css_class("menu-atajo");
                    a.set_halign(Align::End);
                    fila.append(&a);
                }
                let b = gtk::Button::new();
                b.set_child(Some(&fila));
                b.add_css_class("menu-opcion");
                // Lo que borra, en rojo.
                if icono == "user-trash-symbolic" {
                    b.add_css_class("menu-peligro");
                }
                let p = pop.clone();
                let accion: Rc<dyn Fn()> = Rc::from(accion);
                b.connect_clicked(move |_| {
                    // Primero se cierra el menú y la acción va cuando ya se cerró del todo: si la
                    // acción abre otra ventanita (imagen de la pista, agregar pistas…) mientras
                    // este menú sigue abierto, la ventana queda tomada y no responde.
                    p.popdown();
                    let a = accion.clone();
                    glib::idle_add_local_once(move || a());
                });
                caja.append(&b);
            }
        }
    }
    // Un menú más alto que la ventana no se puede ubicar y se cierra solo apenas se abre (pasaba
    // con el de la pista): se desplaza dentro del alto que hay.
    let alto_ventana = sobre.as_ref().root().map_or(600, |r| r.upcast_ref::<gtk::Widget>().height());
    let desp = gtk::ScrolledWindow::new();
    desp.set_hscrollbar_policy(gtk::PolicyType::Never);
    desp.set_propagate_natural_height(true);
    desp.set_propagate_natural_width(true);
    desp.set_max_content_height((alto_ventana - 60).max(200));
    desp.set_child(Some(&caja));
    pop.set_child(Some(&desp));
    pop.connect_closed(|p| p.unparent());
    pop.popup();
}
