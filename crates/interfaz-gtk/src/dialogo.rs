//! Ventanas emergentes con un solo estilo: el cuerpo en secciones (una franja con su título y
//! una grilla con las etiquetas alineadas a la derecha) y un pie con los botones abajo a la derecha
//! (Cancelar y la acción principal en azul).
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Button, Label, Orientation};

/// Una ventana emergente sobre `padre`: devuelve la ventana, el cuerpo (donde van las secciones) y
/// el pie (donde van los botones).
pub fn ventana(padre: Option<&impl IsA<gtk::Window>>, titulo: &str, ancho: i32) -> (gtk::Window, Caja, Caja) {
    let v = gtk::Window::builder().title(titulo).modal(true).resizable(false).default_width(ancho).build();
    if let Some(p) = padre {
        v.set_transient_for(Some(p));
    }
    v.add_css_class("quantum");
    v.add_css_class("dialogo");
    let raiz = Caja::new(Orientation::Vertical, 0);
    let cuerpo = Caja::new(Orientation::Vertical, 0);
    cuerpo.set_vexpand(true);
    let pie = Caja::new(Orientation::Horizontal, 8);
    pie.add_css_class("dialogo-pie");
    pie.set_halign(Align::Fill);
    raiz.append(&cuerpo);
    raiz.append(&pie);
    v.set_child(Some(&raiz));
    // Esc cierra.
    let teclas = gtk::EventControllerKey::new();
    let v2 = v.clone();
    teclas.connect_key_pressed(move |_, k, _, _| {
        if k == gtk::gdk::Key::Escape {
            v2.close();
            return gtk::glib::Propagation::Stop;
        }
        gtk::glib::Propagation::Proceed
    });
    v.add_controller(teclas);
    (v, cuerpo, pie)
}

/// Una sección del cuerpo: su franja con el título y la grilla de filas que devuelve.
pub fn seccion(cuerpo: &Caja, titulo: &str) -> gtk::Grid {
    let t = Label::new(Some(titulo));
    t.add_css_class("dialogo-seccion");
    t.set_xalign(0.0);
    cuerpo.append(&t);
    let g = gtk::Grid::new();
    g.add_css_class("dialogo-grilla");
    g.set_row_spacing(6);
    g.set_column_spacing(10);
    cuerpo.append(&g);
    g
}

fn siguiente(g: &gtk::Grid) -> i32 {
    let mut fila = 0;
    let mut h = g.first_child();
    while let Some(w) = h {
        let (_, f, _, alto) = g.query_child(&w);
        fila = fila.max(f + alto);
        h = w.next_sibling();
    }
    fila
}

/// Una fila: la etiqueta a la derecha de su columna y el control ocupando el resto.
pub fn fila(g: &gtk::Grid, etiqueta: &str, w: &impl IsA<gtk::Widget>) {
    let n = siguiente(g);
    let l = Label::new(Some(etiqueta));
    l.add_css_class("dialogo-etiqueta");
    l.set_xalign(1.0);
    l.set_width_chars(16);
    w.set_hexpand(true);
    g.attach(&l, 0, n, 1, 1);
    g.attach(w, 1, n, 1, 1);
}

/// Un control a todo el ancho de la sección (listas, notas).
pub fn ancha(g: &gtk::Grid, w: &impl IsA<gtk::Widget>) {
    let n = siguiente(g);
    w.set_hexpand(true);
    g.attach(w, 0, n, 2, 1);
}

/// Un texto chico de ayuda a todo el ancho.
pub fn nota(g: &gtk::Grid, t: &str) -> Label {
    let l = Label::new(Some(t));
    l.add_css_class("info");
    l.set_wrap(true);
    l.set_xalign(0.0);
    ancha(g, &l);
    l
}

/// El pie: a la izquierda `extra` (si hay) y a la derecha los botones (el último es el principal).
pub fn botones(pie: &Caja, textos: &[&str]) -> Vec<Button> {
    let hueco = Caja::new(Orientation::Horizontal, 0);
    hueco.set_hexpand(true);
    pie.append(&hueco);
    let n = textos.len();
    textos
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let b = Button::with_label(t);
            b.add_css_class("dialogo-boton");
            if i + 1 == n {
                b.add_css_class("primario");
            }
            pie.append(&b);
            b
        })
        .collect()
}
