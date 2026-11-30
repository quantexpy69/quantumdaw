//! Aspecto de equipo analógico, dibujado a mano (sin imágenes): perillas con falda de color, tapa de
//! metal moleteada y escala con números alrededor; teclas rectangulares todas del mismo tamaño
//! (oscuras, la encendida más clara); tornillos y paneles negros de textura fina.
//! - `perilla`: el control para GTK (arrastrar arriba o abajo la gira, Mayús fino, rueda, doble clic
//!   al valor por defecto). `dibujar_perilla`, `tecla`, `tornillo` y `panel` se usan también desde
//!   los lienzos dibujados (mixer, cabeceras).
use gtk::prelude::*;
use gtk::{cairo, glib};
use std::{cell::Cell, f64::consts::PI, rc::Rc};

/// Ángulo de la perilla: de −135° (abajo a la izquierda) a +135°, con 0° arriba.
const GIRO: f64 = 0.75 * PI;

/// Una perilla de `tam` px con el valor `inicial` (0..1). `defecto` es el valor del doble clic;
/// `bipolar`, si el arco sale del centro (panorama). `texto` escribe el valor y `cambio` se llama al
/// moverla. Devuelve la caja con la perilla, su título arriba y el valor abajo.
#[allow(clippy::too_many_arguments)]
pub fn perilla(titulo: &str, inicial: f64, defecto: f64, bipolar: bool, color: (f64, f64, f64), tam: i32, marcas: Vec<(f64, String)>, texto: impl Fn(f64) -> String + 'static, cambio: impl Fn(f64) + 'static) -> gtk::Box {
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 2);
    caja.add_css_class("perilla");
    if !titulo.is_empty() {
        let t = gtk::Label::new(Some(titulo));
        t.add_css_class("insp-control-titulo");
        caja.append(&t);
    }
    let area = gtk::DrawingArea::new();
    area.set_content_width(tam);
    area.set_content_height(tam);
    area.set_halign(gtk::Align::Center);
    caja.append(&area);
    let valor_l = gtk::Label::new(Some(&texto(inicial)));
    valor_l.add_css_class("insp-valor");
    caja.append(&valor_l);
    let valor = Rc::new(Cell::new(inicial.clamp(0.0, 1.0)));
    {
        let valor = valor.clone();
        area.set_draw_func(move |_, cr, w, h| {
            // Con escala, la perilla deja lugar alrededor para los números.
            let radio = (w.min(h) as f64) / 2.0 - if marcas.is_empty() { 3.0 } else { 17.0 };
            dibujar_perilla(cr, w as f64 / 2.0, h as f64 / 2.0 + 2.0, radio, valor.get(), bipolar, color, &marcas);
        });
    }
    let poner: Rc<dyn Fn(f64)> = {
        let (valor, area, valor_l) = (valor.clone(), area.clone(), valor_l.clone());
        Rc::new(move |v: f64| {
            let v = v.clamp(0.0, 1.0);
            if (v - valor.get()).abs() < 1e-6 {
                return;
            }
            valor.set(v);
            valor_l.set_text(&texto(v));
            area.queue_draw();
            cambio(v);
        })
    };
    // Arrastrar: 160 px de recorrido para todo el giro (Mayús: cinco veces más fino).
    let gesto = gtk::GestureDrag::new();
    let inicio = Rc::new(Cell::new(0.0));
    {
        let (inicio, valor) = (inicio.clone(), valor.clone());
        gesto.connect_drag_begin(move |_, _, _| inicio.set(valor.get()));
    }
    {
        let (inicio, poner) = (inicio.clone(), poner.clone());
        gesto.connect_drag_update(move |g, dx, dy| {
            let fino = g.current_event_state().contains(gtk::gdk::ModifierType::SHIFT_MASK);
            poner(inicio.get() + (dx - dy) / 160.0 * if fino { 0.2 } else { 1.0 });
        });
    }
    area.add_controller(gesto);
    let doble = gtk::GestureClick::new();
    {
        let poner = poner.clone();
        doble.connect_pressed(move |_, n, _, _| {
            if n == 2 {
                poner(defecto);
            }
        });
    }
    area.add_controller(doble);
    let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let (valor, poner) = (valor.clone(), poner.clone());
        rueda.connect_scroll(move |c, _, dy| {
            let fino = c.current_event_state().contains(gtk::gdk::ModifierType::SHIFT_MASK);
            poner(valor.get() - dy * if fino { 0.005 } else { 0.025 });
            glib::Propagation::Stop
        });
    }
    area.add_controller(rueda);
    area.set_cursor_from_name(Some("ns-resize"));
    caja
}

/// Colores de falda (como en los equipos): azul pizarra, verde petróleo, rojo, grafito.
pub const PIZARRA: (f64, f64, f64) = (0.22, 0.31, 0.38);
#[allow(dead_code)]
pub const PETROLEO: (f64, f64, f64) = (0.12, 0.30, 0.33);
#[allow(dead_code)]
pub const ROJO: (f64, f64, f64) = (0.50, 0.08, 0.09);
pub const GRAFITO: (f64, f64, f64) = (0.17, 0.17, 0.19);

fn angulo(v: f64) -> f64 {
    -PI / 2.0 - GIRO + v.clamp(0.0, 1.0) * 2.0 * GIRO
}

/// Perilla en (cx, cy) de radio `radio` (la falda): puntos de la escala alrededor (los que llegan
/// al valor, encendidos), los números de `marcas` (posición 0..1, texto), la falda de color con la
/// raya blanca del valor, y encima la tapa de metal moleteada.
#[allow(clippy::too_many_arguments)]
pub fn dibujar_perilla(cr: &cairo::Context, cx: f64, cy: f64, radio: f64, v: f64, bipolar: bool, (r, g, b): (f64, f64, f64), marcas: &[(f64, String)]) {
    let v = v.clamp(0.0, 1.0);
    // Puntos de la escala: 11, los que llegan al valor en blanco cálido.
    for i in 0..=10 {
        let t = i as f64 / 10.0;
        let encendido = if bipolar { (t - 0.5).abs() <= (v - 0.5).abs() + 1e-9 && (t - 0.5) * (v - 0.5) >= -1e-9 } else { t <= v + 1e-9 };
        let a = angulo(t);
        let rr = radio + 4.0;
        if encendido {
            cr.set_source_rgb(0.98, 0.93, 0.82);
        } else {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.28);
        }
        cr.arc(cx + a.cos() * rr, cy + a.sin() * rr, if i % 5 == 0 { 1.6 } else { 1.1 }, 0.0, 2.0 * PI);
        let _ = cr.fill();
    }
    // Números de la escala.
    if !marcas.is_empty() {
        cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        cr.set_font_size((radio * 0.30).clamp(7.0, 9.5));
        cr.set_source_rgba(0.86, 0.87, 0.9, 0.85);
        for (t, txt) in marcas {
            let a = angulo(*t);
            let rr = radio + 11.0;
            let ext = cr.text_extents(txt).ok();
            let (tw, th) = ext.map_or((0.0, 0.0), |e| (e.width(), e.height()));
            cr.move_to(cx + a.cos() * rr - tw / 2.0, cy + a.sin() * rr + th / 2.0);
            let _ = cr.show_text(txt);
        }
    }
    // Sombra sobre el panel.
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
    cr.arc(cx + 1.0, cy + 2.5, radio, 0.0, 2.0 * PI);
    let _ = cr.fill();
    // Falda de color, con luz arriba a la izquierda.
    let falda = cairo::RadialGradient::new(cx - radio * 0.4, cy - radio * 0.5, radio * 0.1, cx, cy, radio);
    falda.add_color_stop_rgb(0.0, (r * 1.7).min(1.0), (g * 1.7).min(1.0), (b * 1.7).min(1.0));
    falda.add_color_stop_rgb(0.75, r, g, b);
    falda.add_color_stop_rgb(1.0, r * 0.55, g * 0.55, b * 0.55);
    let _ = cr.set_source(&falda);
    cr.arc(cx, cy, radio, 0.0, 2.0 * PI);
    let _ = cr.fill();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.6);
    cr.set_line_width(1.0);
    cr.arc(cx, cy, radio - 0.5, 0.0, 2.0 * PI);
    let _ = cr.stroke();
    // Raya blanca del valor, en la falda.
    let a = angulo(v);
    cr.set_source_rgb(0.97, 0.97, 0.95);
    cr.set_line_width((radio * 0.09).max(1.6));
    cr.set_line_cap(cairo::LineCap::Round);
    cr.move_to(cx + a.cos() * radio * 0.74, cy + a.sin() * radio * 0.74);
    cr.line_to(cx + a.cos() * (radio - 2.0), cy + a.sin() * (radio - 2.0));
    let _ = cr.stroke();
    // Tapa de metal moleteada (borde dentado) y centro cóncavo.
    let tapa = radio * 0.66;
    let dientes = 30;
    cr.new_path();
    for i in 0..=dientes * 2 {
        let t = i as f64 / (dientes * 2) as f64 * 2.0 * PI;
        let rr = if i % 2 == 0 { tapa } else { tapa * 0.93 };
        let (x, y) = (cx + t.cos() * rr, cy + t.sin() * rr);
        if i == 0 { cr.move_to(x, y) } else { cr.line_to(x, y) }
    }
    cr.close_path();
    let metal = cairo::LinearGradient::new(cx - tapa, cy - tapa, cx + tapa, cy + tapa);
    metal.add_color_stop_rgb(0.0, 0.62, 0.63, 0.66);
    metal.add_color_stop_rgb(0.45, 0.30, 0.31, 0.34);
    metal.add_color_stop_rgb(1.0, 0.12, 0.12, 0.14);
    let _ = cr.set_source(&metal);
    let _ = cr.fill();
    let centro = cairo::RadialGradient::new(cx + tapa * 0.2, cy + tapa * 0.25, tapa * 0.05, cx, cy, tapa * 0.78);
    centro.add_color_stop_rgb(0.0, 0.50, 0.51, 0.54);
    centro.add_color_stop_rgb(0.6, 0.22, 0.225, 0.25);
    centro.add_color_stop_rgb(1.0, 0.10, 0.10, 0.12);
    let _ = cr.set_source(&centro);
    cr.arc(cx, cy, tapa * 0.78, 0.0, 2.0 * PI);
    let _ = cr.fill();
    // La marca también en la tapa.
    cr.set_source_rgba(0.97, 0.97, 0.95, 0.9);
    cr.set_line_width((radio * 0.06).max(1.2));
    cr.move_to(cx + a.cos() * tapa * 0.2, cy + a.sin() * tapa * 0.2);
    cr.line_to(cx + a.cos() * tapa * 0.72, cy + a.sin() * tapa * 0.72);
    let _ = cr.stroke();
}

/// Tecla rectangular de equipo (todas del mismo tamaño): apagada, oscura con letra gris; encendida,
/// más clara con letra blanca y una línea de luz del color de su función arriba.
#[allow(clippy::too_many_arguments)]
pub fn tecla(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, texto: &str, encendida: bool, (r, g, b): (f64, f64, f64), tam: f64) {
    // Hueco en el panel.
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.7);
    cr.rectangle(x - 1.0, y - 1.0, w + 2.0, h + 2.0);
    let _ = cr.fill();
    let cuerpo = cairo::LinearGradient::new(0.0, y, 0.0, y + h);
    if encendida {
        cuerpo.add_color_stop_rgb(0.0, 0.36, 0.37, 0.40);
        cuerpo.add_color_stop_rgb(1.0, 0.25, 0.26, 0.28);
    } else {
        cuerpo.add_color_stop_rgb(0.0, 0.19, 0.19, 0.21);
        cuerpo.add_color_stop_rgb(1.0, 0.12, 0.12, 0.13);
    }
    let _ = cr.set_source(&cuerpo);
    cr.rectangle(x, y, w, h);
    let _ = cr.fill();
    // Filo de luz arriba.
    cr.set_source_rgba(1.0, 1.0, 1.0, if encendida { 0.22 } else { 0.08 });
    cr.rectangle(x, y, w, 1.0);
    let _ = cr.fill();
    if encendida {
        cr.set_source_rgb(r, g, b);
        cr.rectangle(x + 2.0, y + 1.5, w - 4.0, 2.0);
        let _ = cr.fill();
    }
    cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(tam);
    let ext = cr.text_extents(texto).ok();
    let (tw, th) = ext.map_or((0.0, 0.0), |e| (e.width(), e.height()));
    cr.set_source_rgba(1.0, 1.0, 1.0, if encendida { 0.98 } else { 0.6 });
    cr.move_to(x + (w - tw) / 2.0, y + (h + th) / 2.0 + 0.5);
    let _ = cr.show_text(texto);
}

/// Tornillo de panel: cabeza redonda con ranura.
pub fn tornillo(cr: &cairo::Context, x: f64, y: f64) {
    let g = cairo::RadialGradient::new(x - 1.0, y - 1.0, 0.3, x, y, 3.5);
    g.add_color_stop_rgb(0.0, 0.62, 0.62, 0.64);
    g.add_color_stop_rgb(1.0, 0.22, 0.22, 0.24);
    let _ = cr.set_source(&g);
    cr.arc(x, y, 3.2, 0.0, 2.0 * PI);
    let _ = cr.fill();
    cr.set_source_rgba(0.05, 0.05, 0.06, 0.9);
    cr.set_line_width(0.9);
    cr.move_to(x - 2.2, y + 1.0);
    cr.line_to(x + 2.2, y - 1.0);
    let _ = cr.stroke();
}

/// Panel negro de equipo, con textura fina, borde y tornillos en las esquinas.
#[allow(dead_code)]
pub fn panel(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64) {
    let g = cairo::LinearGradient::new(0.0, y, 0.0, y + h);
    g.add_color_stop_rgb(0.0, 0.135, 0.135, 0.145);
    g.add_color_stop_rgb(1.0, 0.095, 0.095, 0.105);
    let _ = cr.set_source(&g);
    cr.rectangle(x, y, w, h);
    let _ = cr.fill();
    // Textura: líneas muy finas, como metal cepillado.
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.012);
    let mut yy = y + 1.0;
    while yy < y + h {
        cr.rectangle(x, yy, w, 0.5);
        yy += 2.0;
    }
    let _ = cr.fill();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.8);
    cr.set_line_width(1.0);
    cr.rectangle(x + 0.5, y + 0.5, w - 1.0, h - 1.0);
    let _ = cr.stroke();
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
    cr.rectangle(x + 1.5, y + 1.5, w - 3.0, 1.0);
    let _ = cr.fill();
    for (tx, ty) in [(x + 7.0, y + 7.0), (x + w - 7.0, y + 7.0), (x + 7.0, y + h - 7.0), (x + w - 7.0, y + h - 7.0)] {
        tornillo(cr, tx, ty);
    }
}

/// LED redondo (encendido brilla en su color). Para los editores de efectos.
#[allow(dead_code)]
pub fn led(cr: &cairo::Context, x: f64, y: f64, encendido: bool, (r, gg, b): (f64, f64, f64)) {
    if encendido {
        let halo = cairo::RadialGradient::new(x, y, 1.0, x, y, 8.0);
        halo.add_color_stop_rgba(0.0, r, gg, b, 0.55);
        halo.add_color_stop_rgba(1.0, r, gg, b, 0.0);
        let _ = cr.set_source(&halo);
        cr.arc(x, y, 8.0, 0.0, 2.0 * PI);
        let _ = cr.fill();
    }
    cr.set_source_rgb(0.05, 0.05, 0.05);
    cr.arc(x, y, 4.2, 0.0, 2.0 * PI);
    let _ = cr.fill();
    let g = cairo::RadialGradient::new(x - 1.0, y - 1.0, 0.3, x, y, 3.2);
    if encendido {
        g.add_color_stop_rgb(0.0, 1.0, 0.95, 0.85);
        g.add_color_stop_rgb(1.0, r, gg, b);
    } else {
        g.add_color_stop_rgb(0.0, r * 0.5, gg * 0.5, b * 0.5);
        g.add_color_stop_rgb(1.0, r * 0.2, gg * 0.2, b * 0.2);
    }
    let _ = cr.set_source(&g);
    cr.arc(x, y, 3.2, 0.0, 2.0 * PI);
    let _ = cr.fill();
}

/// Ranura hundida de equipo (inserts, envíos, salida): fondo negro con sombra arriba y, si `luz`, un
/// LED chico a la izquierda (encendido o apagado).
pub fn ranura(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, luz: Option<(bool, (f64, f64, f64))>) {
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.62);
    cr.rectangle(x, y, w, h);
    let _ = cr.fill();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.5);
    cr.rectangle(x, y, w, 1.5);
    let _ = cr.fill();
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
    cr.rectangle(x, y + h - 1.0, w, 1.0);
    let _ = cr.fill();
    if let Some((encendido, (r, g, b))) = luz {
        let (lx, ly) = (x + 5.0, y + h / 2.0);
        if encendido {
            cr.set_source_rgba(r, g, b, 0.35);
            cr.arc(lx, ly, 3.6, 0.0, 2.0 * PI);
            let _ = cr.fill();
            cr.set_source_rgb((r * 1.3).min(1.0), (g * 1.3).min(1.0), (b * 1.3).min(1.0));
        } else {
            cr.set_source_rgb(r * 0.25, g * 0.25, b * 0.25);
        }
        cr.arc(lx, ly, 2.0, 0.0, 2.0 * PI);
        let _ = cr.fill();
    }
}

