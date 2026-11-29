//! Editores propios de los efectos de QUANTUM, dibujados a mano y vivos mientras se ven:
//! - **QUANTUM EQ:** analizador, curva total y de cada banda, nodos de colores. Arrastrar un nodo
//!   mueve frecuencia y ganancia; doble clic en un lugar vacío agrega una banda; clic derecho la
//!   borra; rueda sobre el nodo cambia el Q (o la pendiente en los cortes).
//! - **Compresor y QUANTUM Opto:** curva de transferencia con el punto de la señal, aguja de
//!   barra de reducción con inercia e historial de entrada, salida y reducción.
use engine::eq_pro::{self, BANDAS_EQ, POR_BANDA, Tipo};
use engine::{Fx, FxKind, PUNTOS};
use gtk::prelude::*;
use gtk::{cairo, glib};
use nucleo::efectos::{COLORES_EQ, eq_hz, eq_x, eq_y};
use std::{
    cell::Cell,
    f64::consts::PI,
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
};

/// El editor del efecto, o `None` si no tiene. `al_cambiar` avisa que se tocó un parámetro.
pub fn editor(f: &Arc<Fx>, sr: u32, al_cambiar: Rc<dyn Fn()>) -> Option<gtk::DrawingArea> {
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    area.add_css_class("editor-fx");
    match f.kind {
        FxKind::EqPro => {
            area.set_content_height(190);
            area.set_content_width(420);
            eq(&area, f.clone(), sr as f32, al_cambiar);
        }
        FxKind::Compressor | FxKind::Opto => {
            area.set_content_height(160);
            area.set_content_width(420);
            dinamica(&area, f.clone());
        }
        _ => return None,
    }
    // Vivo mientras se ve: un cuadro de cada dos (≈30 por segundo).
    let cuadro = Cell::new(0u32);
    area.add_tick_callback(move |a, _| {
        cuadro.set(cuadro.get().wrapping_add(1));
        if cuadro.get() % 2 == 0 {
            a.queue_draw();
        }
        glib::ControlFlow::Continue
    });
    Some(area)
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64, centrado: bool) {
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(tam);
    let x = if centrado { cr.text_extents(t).map_or(x, |e| x - e.width() / 2.0) } else { x };
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

fn fondo(cr: &cairo::Context, w: f64, h: f64) {
    cr.set_source_rgb(0.110, 0.110, 0.110);
    let _ = cr.paint();
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
    cr.rectangle(0.5, 0.5, w - 1.0, h - 1.0);
    cr.set_line_width(1.0);
    let _ = cr.stroke();
}

// ───────────────────────────── EQ ─────────────────────────────

fn rgb(c: (u8, u8, u8)) -> (f64, f64, f64) {
    (c.0 as f64 / 255.0, c.1 as f64 / 255.0, c.2 as f64 / 255.0)
}

/// Rango vertical (dB) según la escala elegida (6, 12, 24…).
fn rango(p: &[f32]) -> f32 {
    match p.get(eq_pro::P_ESCALA).map_or(2, |v| v.round() as i32) {
        0 => 6.0,
        1 => 12.0,
        3 => 36.0,
        _ => 24.0,
    }
}

fn eq(area: &gtk::DrawingArea, f: Arc<Fx>, sr: f32, al_cambiar: Rc<dyn Fn()>) {
    let elegida = Rc::new(Cell::new(-1i32));
    let valores = |f: &Fx| nucleo::efectos::valores_eq(f);
    {
        let (f, elegida) = (f.clone(), elegida.clone());
        area.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            fondo(cr, w, h);
            let p = valores(&f);
            let r = rango(&p) as f64;
            let y_db = |db: f64| (r - db) / (2.0 * r) * h;
            let x_f = |hz: f32| eq_x(hz) as f64 * w;
            // Rejilla: frecuencias y dB.
            cr.set_line_width(1.0);
            for hz in [20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0] {
                let x = x_f(hz).round() + 0.5;
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
                cr.move_to(x, 0.0);
                cr.line_to(x, h);
                let _ = cr.stroke();
                cr.set_source_rgba(0.56, 0.56, 0.56, 0.9);
                texto(cr, x + 2.0, h - 4.0, &if hz >= 1000.0 { format!("{}k", hz / 1000.0) } else { format!("{hz}") }, 8.0, false);
            }
            for k in [-2.0, -1.0, 0.0, 1.0, 2.0] {
                let db = r / 2.0 * k;
                let y = y_db(db).round() + 0.5;
                cr.set_source_rgba(1.0, 1.0, 1.0, if k == 0.0 { 0.14 } else { 0.05 });
                cr.move_to(0.0, y);
                cr.line_to(w, y);
                let _ = cr.stroke();
                if k != 0.0 {
                    cr.set_source_rgba(0.56, 0.56, 0.56, 0.9);
                    texto(cr, 3.0, y - 2.0, &format!("{:+.0}", db), 8.0, false);
                }
            }
            // Analizador (después del EQ): relleno tenue, −90..0 dB.
            if p.get(eq_pro::P_ANALIZADOR).is_some_and(|v| *v >= 0.5) && !f.espectro.is_empty() {
                let n = f.espectro.len();
                cr.move_to(0.0, h);
                for (b, a) in f.espectro.iter().enumerate() {
                    let hz = 20.0 * 1000f32.powf((b as f32 + 0.5) / n as f32);
                    let v = (a.get().clamp(-90.0, 0.0) as f64 + 90.0) / 90.0;
                    cr.line_to(x_f(hz), h - v * h * 0.9);
                }
                cr.line_to(w, h);
                cr.close_path();
                cr.set_source_rgba(0.45, 0.6, 0.95, 0.16);
                let _ = cr.fill();
            }
            // Curva de cada banda activa (fina, de su color) y la total (blanca, rellena).
            let pasos = (w as usize / 2).max(60);
            let hz_de = |i: usize| eq_hz(i as f32 / pasos as f32);
            for b in 0..BANDAS_EQ {
                if p[b * POR_BANDA] < 0.5 {
                    continue;
                }
                let (cr_, cg, cb) = rgb(COLORES_EQ[b]);
                cr.set_source_rgba(cr_, cg, cb, if elegida.get() == b as i32 { 0.9 } else { 0.45 });
                cr.set_line_width(1.2);
                for i in 0..=pasos {
                    let hz = hz_de(i);
                    let y = y_db(eq_pro::respuesta_banda(&p, b, hz, sr) as f64);
                    if i == 0 { cr.move_to(x_f(hz), y) } else { cr.line_to(x_f(hz), y) }
                }
                let _ = cr.stroke();
            }
            cr.move_to(0.0, y_db(0.0));
            for i in 0..=pasos {
                let hz = hz_de(i);
                cr.line_to(x_f(hz), y_db(eq_pro::respuesta(&p, hz, sr) as f64));
            }
            cr.line_to(w, y_db(0.0));
            cr.close_path();
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
            let _ = cr.fill_preserve();
            cr.new_path();
            for i in 0..=pasos {
                let hz = hz_de(i);
                let y = y_db(eq_pro::respuesta(&p, hz, sr) as f64);
                if i == 0 { cr.move_to(x_f(hz), y) } else { cr.line_to(x_f(hz), y) }
            }
            cr.set_source_rgb(0.95, 0.95, 0.95);
            cr.set_line_width(1.8);
            let _ = cr.stroke();
            // Nodos.
            for b in 0..BANDAS_EQ {
                if p[b * POR_BANDA] < 0.5 {
                    continue;
                }
                let (x, y) = nodo(&p, b, w, h, r);
                let (cr_, cg, cb) = rgb(COLORES_EQ[b]);
                cr.arc(x, y, if elegida.get() == b as i32 { 7.0 } else { 5.5 }, 0.0, 2.0 * PI);
                cr.set_source_rgb(cr_, cg, cb);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.5);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
                cr.set_source_rgb(0.08, 0.09, 0.1);
                texto(cr, x, y + 3.0, &(b + 1).to_string(), 8.0, true);
            }
            // La banda elegida: tipo, frecuencia, ganancia y Q.
            if let Ok(b) = usize::try_from(elegida.get())
                && b < BANDAS_EQ
                && p[b * POR_BANDA] >= 0.5
            {
                let k = b * POR_BANDA;
                let t = Tipo::desde(p[k + 1]);
                let info = if t.es_corte() {
                    format!("{} · {} · {} dB/oct", t.nombre(), nucleo::efectos::texto_hz(p[k + 2]), (p[k + 5].round() as i32) * 12)
                } else {
                    format!("{} · {} · {:+.1} dB · Q {:.2}", t.nombre(), nucleo::efectos::texto_hz(p[k + 2]), p[k + 3], p[k + 4])
                };
                cr.set_source_rgba(0.93, 0.93, 0.93, 0.95);
                texto(cr, w - 8.0 - cr.text_extents(&info).map_or(0.0, |e| e.width()), 14.0, &info, 9.5, false);
            }
            texto_ayuda(cr, w);
        });
    }
    // Arrastrar nodos.
    let arrastre = Rc::new(Cell::new(None::<(i32, f64, f64)>));
    let gesto = gtk::GestureDrag::new();
    {
        let (f, elegida, arrastre, area2) = (f.clone(), elegida.clone(), arrastre.clone(), area.clone());
        gesto.connect_drag_begin(move |_, x, y| {
            let (w, h) = (area2.width() as f64, area2.height() as f64);
            let p = nucleo::efectos::valores_eq(&f);
            let r = rango(&p) as f64;
            let b = (0..BANDAS_EQ).filter(|&b| p[b * POR_BANDA] >= 0.5).find(|&b| {
                let (nx, ny) = nodo(&p, b, w, h, r);
                (nx - x).hypot(ny - y) < 10.0
            });
            elegida.set(b.map_or(-1, |b| b as i32));
            arrastre.set(b.map(|b| (b as i32, x, y)));
        });
    }
    {
        let (f, arrastre, area2, al) = (f.clone(), arrastre.clone(), area.clone(), al_cambiar.clone());
        gesto.connect_drag_update(move |_, dx, dy| {
            let Some((b, x0, y0)) = arrastre.get() else { return };
            let (w, h) = (area2.width() as f64, area2.height() as f64);
            let r = rango(&nucleo::efectos::valores_eq(&f)) as f64;
            // eq_cambiar trabaja con la escala de ±24 dB: se convierte desde la escala visible.
            let db = (r - (y0 + dy) / h * 2.0 * r).clamp(-r, r) as f32;
            nucleo::efectos::eq_cambiar(&f, b, "mover", ((x0 + dx) / w) as f32, eq_y(db));
            al();
        });
    }
    area.add_controller(gesto);
    // Doble clic: banda nueva; clic derecho: borrar la banda bajo el mouse.
    let clic = gtk::GestureClick::new();
    clic.set_button(0);
    {
        let (f, elegida, area2, al) = (f.clone(), elegida.clone(), area.clone(), al_cambiar.clone());
        clic.connect_pressed(move |g, n, x, y| {
            let (w, h) = (area2.width() as f64, area2.height() as f64);
            let p = nucleo::efectos::valores_eq(&f);
            let r = rango(&p) as f64;
            let bajo = (0..BANDAS_EQ).filter(|&b| p[b * POR_BANDA] >= 0.5).find(|&b| {
                let (nx, ny) = nodo(&p, b, w, h, r);
                (nx - x).hypot(ny - y) < 10.0
            });
            if g.current_button() == 3 {
                if let Some(b) = bajo {
                    nucleo::efectos::eq_cambiar(&f, b as i32, "borrar", 0.0, 0.0);
                    elegida.set(-1);
                    al();
                }
            } else if n == 2 && bajo.is_none() {
                let db = (r - y / h * 2.0 * r) as f32;
                if let Some(b) = nucleo::efectos::eq_cambiar(&f, -1, "agregar", (x / w) as f32, eq_y(db)) {
                    elegida.set(b);
                }
                al();
            }
        });
    }
    area.add_controller(clic);
    // Rueda sobre un nodo: Q (o la pendiente de un corte).
    let pos = Rc::new(Cell::new((0.0, 0.0)));
    let mov = gtk::EventControllerMotion::new();
    {
        let pos = pos.clone();
        mov.connect_motion(move |_, x, y| pos.set((x, y)));
    }
    area.add_controller(mov);
    let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let (f, area2, al) = (f.clone(), area.clone(), al_cambiar);
        rueda.connect_scroll(move |_, _, dy| {
            let (x, y) = pos.get();
            let (w, h) = (area2.width() as f64, area2.height() as f64);
            let p = nucleo::efectos::valores_eq(&f);
            let r = rango(&p) as f64;
            let Some(b) = (0..BANDAS_EQ).filter(|&b| p[b * POR_BANDA] >= 0.5).find(|&b| {
                let (nx, ny) = nodo(&p, b, w, h, r);
                (nx - x).hypot(ny - y) < 14.0
            }) else {
                return glib::Propagation::Proceed;
            };
            nucleo::efectos::eq_cambiar(&f, b as i32, "q", if dy < 0.0 { 1.12 } else { 1.0 / 1.12 }, 0.0);
            al();
            glib::Propagation::Stop
        });
    }
    area.add_controller(rueda);
}

/// Dónde se dibuja el nodo de la banda `b`: en su frecuencia y su ganancia (o sobre la curva si
/// el tipo no tiene ganancia, como los cortes).
fn nodo(p: &[f32], b: usize, w: f64, h: f64, r: f64) -> (f64, f64) {
    let k = b * POR_BANDA;
    let t = Tipo::desde(p[k + 1]);
    let db = if t.usa_ganancia() { p[k + 3] as f64 } else { 0.0 };
    (eq_x(p[k + 2]) as f64 * w, ((r - db.clamp(-r, r)) / (2.0 * r)) * h)
}

fn texto_ayuda(cr: &cairo::Context, w: f64) {
    let _ = w;
    cr.set_source_rgba(0.56, 0.56, 0.56, 0.8);
    texto(cr, 8.0, 14.0, "Doble clic: banda · arrastrar: mover · rueda: Q · clic derecho: borrar", 8.5, false);
}

// ───────────────────────── Compresor y Opto ─────────────────────────

fn dinamica(area: &gtk::DrawingArea, f: Arc<Fx>) {
    // La aguja tiene inercia: se acerca a la reducción real con un poco de retardo.
    let aguja = Rc::new(Cell::new(0.0f64));
    area.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        fondo(cr, w, h);
        let lado = h - 16.0;
        // ── Curva de transferencia (−60..0 dB): entrada → salida, con la diagonal de referencia.
        let (x0, y0) = (8.0, 8.0);
        let a_px = |db: f64| (db + 60.0) / 60.0 * lado;
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
        for k in 1..6 {
            let v = k as f64 * lado / 6.0;
            cr.rectangle(x0 + v, y0, 1.0, lado);
            cr.rectangle(x0, y0 + v, lado, 1.0);
        }
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.15);
        cr.move_to(x0, y0 + lado);
        cr.line_to(x0 + lado, y0);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        cr.set_source_rgb(0.95, 0.72, 0.3);
        cr.set_line_width(2.0);
        for i in 0..=60 {
            let ent = -60.0 + i as f32;
            let sal = nucleo::efectos::din_salida(&f, ent).clamp(-60.0, 6.0) as f64;
            let (x, y) = (x0 + a_px(ent as f64), y0 + lado - a_px(sal));
            if i == 0 { cr.move_to(x, y) } else { cr.line_to(x, y) }
        }
        let _ = cr.stroke();
        // El punto de la señal ahora.
        let ent_db = 20.0 * (f.vivo.nivel[0].get().max(1e-6) as f64).log10();
        if ent_db > -60.0 {
            let sal = nucleo::efectos::din_salida(&f, ent_db as f32) as f64;
            cr.arc(x0 + a_px(ent_db.min(0.0)), y0 + lado - a_px(sal.clamp(-60.0, 0.0)), 4.5, 0.0, 2.0 * PI);
            cr.set_source_rgb(1.0, 1.0, 1.0);
            let _ = cr.fill();
        }
        cr.set_source_rgba(0.56, 0.56, 0.56, 0.9);
        texto(cr, x0 + 3.0, y0 + 11.0, "SALIDA", 7.5, false);
        texto(cr, x0 + lado - 34.0, y0 + lado - 4.0, "ENTRADA", 7.5, false);

        // ── Barra de reducción (0..20 dB, desde arriba) con inercia y su valor.
        let red = nucleo::efectos::reduccion(&f).min(20.0) as f64;
        let actual = aguja.get() + (red - aguja.get()) * 0.25;
        aguja.set(if actual < 0.01 { 0.0 } else { actual });
        let bx = x0 + lado + 12.0;
        let bw = 14.0;
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
        cr.rectangle(bx, y0, bw, lado);
        let _ = cr.fill();
        let largo = aguja.get() / 20.0 * lado;
        let g = cairo::LinearGradient::new(0.0, y0, 0.0, y0 + lado);
        g.add_color_stop_rgb(0.0, 0.98, 0.55, 0.3);
        g.add_color_stop_rgb(1.0, 0.92, 0.25, 0.25);
        cr.rectangle(bx, y0, bw, largo);
        let _ = cr.set_source(&g);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
        for db in [3.0, 6.0, 10.0, 15.0] {
            cr.rectangle(bx - 3.0, y0 + db / 20.0 * lado, 3.0, 1.0);
        }
        let _ = cr.fill();
        cr.set_source_rgba(0.95, 0.95, 0.95, 0.95);
        texto(cr, bx + bw / 2.0, y0 + lado + 7.0, &format!("-{:.1}", aguja.get()), 8.5, true);

        // ── Historial (lo que queda del ancho): entrada (área gris), salida (línea) y reducción
        // (área roja desde arriba).
        let hx = bx + bw + 12.0;
        let hw = (w - hx - 8.0).max(0.0);
        if hw > 40.0 {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.25);
            cr.rectangle(hx, y0, hw, lado);
            let _ = cr.fill();
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            for k in 1..4 {
                cr.rectangle(hx, y0 + lado * k as f64 / 4.0, hw, 1.0);
            }
            let _ = cr.fill();
            let pos = f.vivo.pos.load(Relaxed);
            let a_y = |v: f32| y0 + lado - ((20.0 * (v.max(1e-6) as f64).log10() + 60.0) / 60.0).clamp(0.0, 1.0) * lado;
            let x_de = |i: usize| hx + i as f64 / (PUNTOS - 1) as f64 * hw;
            // Entrada: área.
            cr.move_to(hx, y0 + lado);
            for i in 0..PUNTOS {
                cr.line_to(x_de(i), a_y(f.vivo.entrada[(pos + i) % PUNTOS].get()));
            }
            cr.line_to(hx + hw, y0 + lado);
            cr.close_path();
            cr.set_source_rgba(0.62, 0.66, 0.74, 0.22);
            let _ = cr.fill();
            // Reducción: área roja desde arriba.
            cr.move_to(hx, y0);
            for i in 0..PUNTOS {
                let r = (f.vivo.reduccion[(pos + i) % PUNTOS].get().abs().min(20.0) / 20.0) as f64 * lado;
                cr.line_to(x_de(i), y0 + r);
            }
            cr.line_to(hx + hw, y0);
            cr.close_path();
            cr.set_source_rgba(0.92, 0.3, 0.26, 0.35);
            let _ = cr.fill();
            // Salida: línea.
            cr.set_source_rgb(0.95, 0.72, 0.3);
            cr.set_line_width(1.6);
            for i in 0..PUNTOS {
                let (x, y) = (x_de(i), a_y(f.vivo.salida[(pos + i) % PUNTOS].get()));
                if i == 0 { cr.move_to(x, y) } else { cr.line_to(x, y) }
            }
            let _ = cr.stroke();
            cr.set_source_rgba(0.62, 0.62, 0.62, 0.9);
            texto(cr, hx + 6.0, y0 + 11.0, "ENTRADA · SALIDA · REDUCCIÓN", 7.5, false);
        }
    });
}
