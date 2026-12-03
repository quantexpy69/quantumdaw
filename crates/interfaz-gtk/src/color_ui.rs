//! Elegir el color de una pista: la paleta viva de QUANTUM (`nucleo::pista::COLORES`) en muestras
//! grandes y «Más colores…» con el selector del sistema. Lo usan el inspector y el menú de la pista.
use crate::App;
use gtk::prelude::*;
use gtk::{gdk, glib};
use std::rc::Rc;

/// Pone el color `c` a las pistas `ks` (con un paso para deshacer) y redibuja todo.
pub fn aplicar(e: &Rc<App>, ks: &[usize], c: u32) {
    if ks.is_empty() {
        return;
    }
    e.paso(false);
    for &k in ks {
        if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
            p.color = c;
        }
    }
    e.cambios.set(true);
    let f = e.al_cambiar.borrow().clone();
    if let Some(f) = f {
        f();
    }
}

fn hex(c: u32) -> String {
    format!("#{c:06x}")
}

/// Una muestra de color (botón cuadrado) que llama a `elegir` con su color.
pub fn muestra(c: u32, lado: i32, marcada: bool, elegir: impl Fn(u32) + 'static) -> gtk::Button {
    let b = gtk::Button::new();
    b.set_size_request(lado, lado);
    b.add_css_class("muestra-color");
    b.set_tooltip_text(Some(&hex(c)));
    let prov = gtk::CssProvider::new();
    prov.load_from_string(&format!(
        "button {{ background: {}; min-width: {lado}px; min-height: {lado}px; padding: 0; border-radius: 4px; border: none; {} }} button:hover {{ box-shadow: 0 0 0 2px rgba(255,255,255,0.55); }}",
        hex(c),
        if marcada { "box-shadow: 0 0 0 2px white;" } else { "" }
    ));
    #[allow(deprecated)]
    b.style_context().add_provider(&prov, gtk::STYLE_PROVIDER_PRIORITY_USER);
    b.connect_clicked(move |_| elegir(c));
    b
}

/// Muestra la paleta sobre `sobre` (en `donde`, o apuntando al widget entero) y llama a `listo`
/// con el color elegido.
pub fn elegir(sobre: &impl IsA<gtk::Widget>, donde: Option<(f64, f64)>, actual: u32, listo: impl Fn(u32) + 'static) {
    let listo: Rc<dyn Fn(u32)> = Rc::new(listo);
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    if let Some((x, y)) = donde {
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    }
    pop.add_css_class("menu-quantum");
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 8);
    caja.set_margin_top(6);
    caja.set_margin_bottom(6);
    caja.set_margin_start(6);
    caja.set_margin_end(6);
    let titulo = gtk::Label::new(Some("COLOR DE LA PISTA"));
    titulo.add_css_class("menu-titulo");
    titulo.set_xalign(0.0);
    caja.append(&titulo);
    let rejilla = gtk::Grid::new();
    rejilla.set_row_spacing(6);
    rejilla.set_column_spacing(6);
    for (i, &c) in nucleo::pista::COLORES.iter().enumerate() {
        let (p, l) = (pop.clone(), listo.clone());
        let b = muestra(c, 26, c == actual, move |c| {
            p.popdown();
            l(c);
        });
        rejilla.attach(&b, (i % 6) as i32, (i / 6) as i32, 1, 1);
    }
    caja.append(&rejilla);
    let mas = gtk::Button::with_label("Más colores…");
    mas.add_css_class("chico");
    {
        let (p, l, sobre) = (pop.clone(), listo.clone(), sobre.as_ref().clone());
        mas.connect_clicked(move |_| {
            p.popdown();
            let ventana = sobre.root().and_downcast::<gtk::Window>();
            let dialogo = gtk::ColorDialog::builder().title("Color de la pista").with_alpha(false).build();
            let inicial = gdk::RGBA::new(((actual >> 16) & 255) as f32 / 255.0, ((actual >> 8) & 255) as f32 / 255.0, (actual & 255) as f32 / 255.0, 1.0);
            let l = l.clone();
            dialogo.choose_rgba(ventana.as_ref(), Some(&inicial), gtk::gio::Cancellable::NONE, move |r| {
                if let Ok(c) = r {
                    let a = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
                    l((a(c.red()) << 16) | (a(c.green()) << 8) | a(c.blue()));
                }
            });
        });
    }
    caja.append(&mas);
    pop.set_child(Some(&caja));
    pop.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
}
