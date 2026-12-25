//! Ondas en columnas, armadas directo como una máscara de píxeles.
//!
//! Dibujarlas como un rectángulo de 1 px por columna es lo que hacía lenta la interfaz maximizada:
//! GTK pinta lo de cairo por software al armar el cuadro, y miles de rectángulos (recortados con
//! bordes redondeados) le costaban ~90 ms en una pantalla de 3440 px. Llenar los píxeles a mano
//! cuesta menos de 1 ms y se ve igual (los bordes de arriba y abajo quedan suavizados).

use gtk::cairo;

/// Pinta con el color que tenga `cr` las columnas de `desde` a `hasta` (en píxeles de la pantalla),
/// dentro de la franja de `y_min` a `y_max`. `columna(x, ancho)` da el tramo (arriba, abajo) de la
/// columna que empieza en `x` y mide `ancho`, o `None` si queda vacía. `esc` es la escala de la
/// pantalla (2 en pantallas HiDPI).
pub fn columnas(cr: &cairo::Context, esc: f64, desde: i64, hasta: i64, y_min: f64, y_max: f64, columna: impl Fn(f64, f64) -> Option<(f64, f64)>) {
    if hasta <= desde || y_max <= y_min {
        return;
    }
    let y0 = y_min.floor();
    let (w, h) = (((hasta - desde) as f64 * esc).round() as i32, ((y_max.ceil() - y0) * esc).ceil() as i32);
    let Ok(mut img) = cairo::ImageSurface::create(cairo::Format::A8, w.max(1), h.max(1)) else { return };
    let stride = img.stride() as usize;
    {
        let Ok(mut d) = img.data() else { return };
        for col in 0..w {
            let Some((a, b)) = columna(desde as f64 + col as f64 / esc, 1.0 / esc) else { continue };
            let (arriba, abajo) = ((a.max(y_min) - y0) * esc, (b.min(y_max) - y0) * esc);
            let (f0, f1) = ((arriba.floor() as i32).max(0), (abajo.ceil() as i32).min(h));
            for fila in f0..f1 {
                let cubre = ((fila + 1) as f64).min(abajo) - (fila as f64).max(arriba);
                d[fila as usize * stride + col as usize] = (cubre.clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    }
    img.mark_dirty();
    img.set_device_scale(esc, esc);
    let _ = cr.mask_surface(&img, desde as f64, y0);
}
