//! Botones redondos de las pistas (grabar, efectos, escucha de la entrada, automatización, mute y
//! solo), cada uno con su ícono dibujado y su color propio.
//!
//! Apagado: círculo oscuro con un anillo y el ícono del color de su función (se distinguen sin
//! leer). Encendido: el círculo lleno de ese color y el ícono oscuro encima, bien visible.
use gtk::cairo;
use std::f64::consts::{PI, TAU};

/// Qué hace el botón: define el ícono y el color.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Funcion {
    Grabar,
    Efectos,
    Entrada,
    Automatizacion,
    Mute,
    Solo,
}

impl Funcion {
    /// El color de la función (vivo, para que se lea sobre el gris de la cabecera).
    pub fn color(self) -> (f64, f64, f64) {
        match self {
            Self::Grabar => (0.93, 0.26, 0.24),
            Self::Efectos => (0.20, 0.78, 0.72),
            Self::Entrada => (0.30, 0.66, 1.00),
            Self::Automatizacion => (0.66, 0.48, 1.00),
            Self::Mute => (1.00, 0.62, 0.13),
            Self::Solo => (1.00, 0.86, 0.20),
        }
    }
}

/// Dibuja el botón redondo centrado en (cx, cy) con radio `r`.
pub fn redondo(cr: &cairo::Context, cx: f64, cy: f64, r: f64, f: Funcion, encendido: bool) {
    let (cr_, cg, cb) = f.color();
    // Sombra corta abajo (despega el botón del fondo).
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
    cr.arc(cx, cy + 1.0, r, 0.0, TAU);
    let _ = cr.fill();
    if encendido {
        let g = cairo::LinearGradient::new(0.0, cy - r, 0.0, cy + r);
        g.add_color_stop_rgb(0.0, (cr_ * 1.12).min(1.0), (cg * 1.12).min(1.0), (cb * 1.12).min(1.0));
        g.add_color_stop_rgb(1.0, cr_ * 0.86, cg * 0.86, cb * 0.86);
        let _ = cr.set_source(&g);
        cr.arc(cx, cy, r, 0.0, TAU);
        let _ = cr.fill();
        // Brillo arriba.
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.28);
        cr.set_line_width(1.0);
        cr.arc(cx, cy, r - 0.5, PI * 1.15, PI * 1.85);
        let _ = cr.stroke();
        cr.set_source_rgba(0.07, 0.07, 0.08, 0.92);
    } else {
        let g = cairo::LinearGradient::new(0.0, cy - r, 0.0, cy + r);
        g.add_color_stop_rgb(0.0, 0.20, 0.20, 0.22);
        g.add_color_stop_rgb(1.0, 0.13, 0.13, 0.14);
        let _ = cr.set_source(&g);
        cr.arc(cx, cy, r, 0.0, TAU);
        let _ = cr.fill();
        cr.set_source_rgba(cr_, cg, cb, 0.55);
        cr.set_line_width(1.2);
        cr.arc(cx, cy, r - 0.6, 0.0, TAU);
        let _ = cr.stroke();
        cr.set_source_rgba(cr_, cg, cb, 0.9);
    }
    icono(cr, cx, cy, r * 0.55, f);
}

/// El ícono de la función, en el color que ya tenga `cr`, dentro de un cuadrado de lado 2·`s`.
fn icono(cr: &cairo::Context, cx: f64, cy: f64, s: f64, f: Funcion) {
    cr.set_line_width((s * 0.22).max(1.1));
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    match f {
        // Grabar: un punto lleno.
        Funcion::Grabar => {
            cr.arc(cx, cy, s * 0.62, 0.0, TAU);
            let _ = cr.fill();
        }
        // Efectos: tres barras de distinto alto (una cadena de procesos).
        Funcion::Efectos => {
            for (i, alto) in [0.55, 1.0, 0.75].iter().enumerate() {
                let x = cx + (i as f64 - 1.0) * s * 0.62;
                cr.move_to(x, cy + s * 0.7);
                cr.line_to(x, cy + s * 0.7 - s * 1.4 * alto);
            }
            let _ = cr.stroke();
        }
        // Escucha de la entrada: una flecha que entra en un semicírculo (oír lo que entra).
        Funcion::Entrada => {
            cr.arc(cx + s * 0.15, cy, s * 0.7, -PI / 2.0, PI / 2.0);
            let _ = cr.stroke();
            cr.move_to(cx - s * 0.95, cy);
            cr.line_to(cx + s * 0.2, cy);
            cr.move_to(cx - s * 0.15, cy - s * 0.38);
            cr.line_to(cx + s * 0.2, cy);
            cr.line_to(cx - s * 0.15, cy + s * 0.38);
            let _ = cr.stroke();
        }
        // Automatización: una curva con dos puntos.
        Funcion::Automatizacion => {
            cr.move_to(cx - s * 0.9, cy + s * 0.5);
            cr.curve_to(cx - s * 0.3, cy + s * 0.5, cx - s * 0.2, cy - s * 0.6, cx + s * 0.9, cy - s * 0.55);
            let _ = cr.stroke();
            for (x, y) in [(-0.9, 0.5), (0.9, -0.55)] {
                cr.arc(cx + s * x, cy + s * y, s * 0.2, 0.0, TAU);
                let _ = cr.fill();
            }
        }
        // Mute: un parlante con una cruz.
        Funcion::Mute => {
            parlante(cr, cx - s * 0.3, cy, s);
            cr.move_to(cx + s * 0.35, cy - s * 0.35);
            cr.line_to(cx + s * 0.95, cy + s * 0.35);
            cr.move_to(cx + s * 0.95, cy - s * 0.35);
            cr.line_to(cx + s * 0.35, cy + s * 0.35);
            let _ = cr.stroke();
        }
        // Solo: auriculares (escuchar solo esta pista).
        Funcion::Solo => {
            cr.arc(cx, cy + s * 0.15, s * 0.78, PI, TAU);
            let _ = cr.stroke();
            for lado in [-1.0, 1.0] {
                let x = cx + lado * s * 0.78;
                redondeado(cr, x - s * 0.28, cy + s * 0.05, s * 0.56, s * 0.72, s * 0.15);
                let _ = cr.fill();
            }
        }
    }
}

/// Parlante: caja y bocina, lleno, centrado en (cx, cy).
fn parlante(cr: &cairo::Context, cx: f64, cy: f64, s: f64) {
    cr.move_to(cx - s * 0.6, cy - s * 0.28);
    cr.line_to(cx - s * 0.3, cy - s * 0.28);
    cr.line_to(cx + s * 0.15, cy - s * 0.7);
    cr.line_to(cx + s * 0.15, cy + s * 0.7);
    cr.line_to(cx - s * 0.3, cy + s * 0.28);
    cr.line_to(cx - s * 0.6, cy + s * 0.28);
    cr.close_path();
    let _ = cr.fill();
}

fn redondeado(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}
