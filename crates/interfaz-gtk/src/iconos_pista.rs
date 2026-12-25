//! Imágenes de referencia de las pistas (batería, guitarra, voz…), dibujadas a mano para que se
//! vean igual en cualquier sistema y tomen el color de la pista.
use gtk::cairo;
use std::f64::consts::PI;

/// (clave que se guarda, nombre que se ve).
pub const ICONOS: [(&str, &str); 10] = [
    ("bateria", "Batería"),
    ("percusion", "Percusión"),
    ("bajo", "Bajo"),
    ("guitarra", "Guitarra"),
    ("teclado", "Teclado / piano"),
    ("sinte", "Sintetizador"),
    ("voz", "Voz"),
    ("cuerdas", "Cuerdas"),
    ("vientos", "Vientos"),
    ("fx", "Efectos / ambiente"),
];

/// Dibuja la imagen `clave` en un cuadrado de lado `t` con esquina en (x, y).
pub fn dibujar(cr: &cairo::Context, clave: &str, x: f64, y: f64, t: f64, (r, g, b): (f64, f64, f64)) {
    let _ = cr.save();
    // Trazo nuevo: si no, el primer arco se uniría con lo último que se dibujó (el número).
    cr.new_path();
    cr.translate(x, y);
    cr.scale(t / 20.0, t / 20.0);
    cr.set_source_rgb(r, g, b);
    cr.set_line_width(1.6);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
    match clave {
        "bateria" => {
            // Tambor visto de costado y dos palillos.
            cr.save().ok();
            cr.translate(10.0, 12.0);
            cr.scale(1.0, 0.4);
            cr.arc(0.0, 0.0, 7.0, 0.0, 2.0 * PI);
            cr.restore().ok();
            let _ = cr.stroke();
            cr.move_to(3.0, 12.0);
            cr.line_to(3.0, 17.0);
            cr.move_to(17.0, 12.0);
            cr.line_to(17.0, 17.0);
            cr.move_to(3.0, 17.0);
            cr.curve_to(6.0, 19.0, 14.0, 19.0, 17.0, 17.0);
            cr.move_to(6.0, 3.0);
            cr.line_to(10.0, 10.0);
            cr.move_to(15.0, 2.0);
            cr.line_to(11.0, 10.0);
            let _ = cr.stroke();
        }
        "percusion" => {
            // Maraca.
            cr.arc(8.0, 8.0, 5.5, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            cr.move_to(12.0, 12.0);
            cr.line_to(17.0, 17.0);
            let _ = cr.stroke();
            for (a, b2) in [(6.0, 7.0), (9.0, 6.0), (8.0, 10.0)] {
                cr.arc(a, b2, 0.9, 0.0, 2.0 * PI);
                let _ = cr.fill();
            }
        }
        "bajo" | "guitarra" => {
            // Cuerpo de dos óvalos y el mástil (el bajo, con el mástil más largo).
            let largo = if clave == "bajo" { 1.0 } else { 3.5 };
            cr.arc(7.0, 14.0, 4.5, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            cr.arc(10.0, 9.5, 3.2, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            cr.move_to(11.5, 8.0);
            cr.line_to(17.0, largo);
            let _ = cr.stroke();
            cr.arc(7.0, 14.0, 1.2, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
        "teclado" => {
            cr.rectangle(2.0, 5.0, 16.0, 11.0);
            let _ = cr.stroke();
            for k in 1..4 {
                cr.move_to(2.0 + k as f64 * 4.0, 5.0);
                cr.line_to(2.0 + k as f64 * 4.0, 16.0);
            }
            let _ = cr.stroke();
            for k in [1.0, 2.0, 3.0] {
                cr.rectangle(2.0 + k * 4.0 - 1.3, 5.0, 2.6, 6.0);
            }
            let _ = cr.fill();
        }
        "sinte" => {
            // Una onda con perillas.
            cr.move_to(2.0, 13.0);
            cr.curve_to(5.0, 4.0, 7.0, 4.0, 10.0, 13.0);
            cr.curve_to(13.0, 20.0, 15.0, 20.0, 18.0, 13.0);
            let _ = cr.stroke();
            for xx in [5.0, 10.0, 15.0] {
                cr.arc(xx, 4.0, 1.3, 0.0, 2.0 * PI);
                let _ = cr.fill();
            }
        }
        "voz" => {
            // Micrófono.
            cr.new_sub_path();
            cr.arc(10.0, 6.0, 3.5, PI, 2.0 * PI);
            cr.line_to(13.5, 10.0);
            cr.arc(10.0, 10.0, 3.5, 0.0, PI);
            cr.close_path();
            let _ = cr.stroke();
            cr.arc(10.0, 10.0, 6.0, 0.0, PI);
            let _ = cr.stroke();
            cr.move_to(10.0, 16.0);
            cr.line_to(10.0, 19.0);
            cr.move_to(6.5, 19.0);
            cr.line_to(13.5, 19.0);
            let _ = cr.stroke();
        }
        "cuerdas" => {
            // Violín: cuerpo con cintura y el arco cruzado.
            cr.move_to(8.0, 3.0);
            cr.curve_to(4.0, 6.0, 7.0, 10.0, 5.0, 12.0);
            cr.curve_to(3.0, 16.0, 7.0, 19.0, 10.0, 19.0);
            cr.curve_to(13.0, 19.0, 17.0, 16.0, 15.0, 12.0);
            cr.curve_to(13.0, 10.0, 16.0, 6.0, 12.0, 3.0);
            let _ = cr.stroke();
            cr.move_to(2.0, 17.0);
            cr.line_to(18.0, 5.0);
            let _ = cr.stroke();
        }
        "vientos" => {
            // Trompeta: tubo y campana.
            cr.move_to(2.0, 9.0);
            cr.line_to(12.0, 9.0);
            cr.line_to(18.0, 4.0);
            cr.line_to(18.0, 16.0);
            cr.line_to(12.0, 12.0);
            cr.line_to(2.0, 12.0);
            cr.close_path();
            let _ = cr.stroke();
            for xx in [5.0, 7.5, 10.0] {
                cr.move_to(xx, 9.0);
                cr.line_to(xx, 6.0);
            }
            let _ = cr.stroke();
        }
        "audio" => {
            // Onda: barras de distinto alto.
            for (k, alto) in [3.0, 6.0, 9.0, 5.0, 8.0, 4.0].iter().enumerate() {
                let x = 3.0 + k as f64 * 2.8;
                cr.move_to(x, 10.0 - alto);
                cr.line_to(x, 10.0 + alto);
            }
            let _ = cr.stroke();
        }
        "bus" => {
            // Tres líneas que se juntan.
            for y0 in [3.0, 10.0, 17.0] {
                cr.move_to(2.0, y0);
                cr.line_to(10.0, 10.0);
            }
            cr.line_to(18.0, 10.0);
            let _ = cr.stroke();
        }
        "video" => {
            // Película: rectángulo con perforaciones.
            cr.rectangle(2.0, 4.0, 16.0, 12.0);
            let _ = cr.stroke();
            for k in 0..4 {
                let x = 3.5 + k as f64 * 3.8;
                cr.rectangle(x, 5.5, 1.8, 1.8);
                cr.rectangle(x, 12.7, 1.8, 1.8);
            }
            let _ = cr.fill();
        }
        _ => {
            // Efectos: una chispa.
            for k in 0..4 {
                let a = k as f64 * PI / 4.0;
                cr.move_to(10.0 + a.cos() * 8.0, 10.0 + a.sin() * 8.0);
                cr.line_to(10.0 - a.cos() * 8.0, 10.0 - a.sin() * 8.0);
            }
            let _ = cr.stroke();
            cr.arc(10.0, 10.0, 2.2, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
    }
    let _ = cr.restore();
}
