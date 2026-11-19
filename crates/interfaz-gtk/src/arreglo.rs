//! El arreglo, dibujado a mano en un solo lienzo: cabeceras de pista, regla de compases, carriles,
//! regiones con su onda (de los picos precalculados del motor) y el loop. Se dibuja solo lo visible,
//! con desplazamiento y zoom propios, así no hay límite de tamaño por larga que sea la canción. El
//! cursor de reproducción es una línea aparte que se mueve sin volver a dibujar las ondas.
use crate::App;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};
use std::{cell::Cell, f64::consts::PI, rc::Rc, sync::atomic::Ordering::Relaxed};

/// Ancho de las cabeceras, alto de la regla y de cada pista (px).
pub const CABECERA: f64 = 220.0;
pub const REGLA: f64 = 26.0;
pub const ALTO: f64 = 78.0;

pub struct Arreglo {
    pub raiz: gtk::Overlay,
    area: gtk::DrawingArea,
    cursor: gtk::Box,
    hadj: gtk::Adjustment,
    /// Píxeles por segundo, desplazamiento vertical y última x del mouse (para el zoom).
    pub zoom: Cell<f64>,
    offy: Cell<f64>,
    mouse_x: Cell<f64>,
    e: Rc<App>,
}

fn rgb(c: u32) -> (f64, f64, f64) {
    (((c >> 16) & 255) as f64 / 255.0, ((c >> 8) & 255) as f64 / 255.0, (c & 255) as f64 / 255.0)
}

fn redondeado(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64, negrita: bool) {
    cr.select_font_face("Noto Sans", cairo::FontSlant::Normal, if negrita { cairo::FontWeight::Bold } else { cairo::FontWeight::Normal });
    cr.set_font_size(tam);
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

impl Arreglo {
    pub fn new(e: Rc<App>) -> Rc<Self> {
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_focusable(true);
        let hadj = gtk::Adjustment::new(0.0, 0.0, 1.0, 40.0, 400.0, 1.0);
        let barra = gtk::Scrollbar::new(gtk::Orientation::Horizontal, Some(&hadj));
        barra.set_margin_start(CABECERA as i32);
        let columna = gtk::Box::new(gtk::Orientation::Vertical, 0);
        columna.append(&area);
        columna.append(&barra);
        let raiz = gtk::Overlay::new();
        raiz.set_child(Some(&columna));
        raiz.add_css_class("arreglo");
        let cursor = gtk::Box::new(gtk::Orientation::Vertical, 0);
        cursor.add_css_class("cursor-reproduccion");
        cursor.set_size_request(2, -1);
        cursor.set_halign(gtk::Align::Start);
        cursor.set_valign(gtk::Align::Fill);
        cursor.set_can_target(false);
        cursor.set_margin_bottom(14);
        raiz.add_overlay(&cursor);
        let a = Rc::new(Self { raiz, area, cursor, hadj, zoom: Cell::new(40.0), offy: Cell::new(0.0), mouse_x: Cell::new(0.0), e });
        Self::conectar(&a);
        a
    }

    fn conectar(a: &Rc<Self>) {
        let w = Rc::downgrade(a);
        a.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(a) = w.upgrade() {
                a.dibujar(cr, ancho as f64, alto as f64);
            }
        });
        let w = Rc::downgrade(a);
        a.hadj.connect_value_changed(move |_| {
            if let Some(a) = w.upgrade() {
                a.area.queue_draw();
            }
        });
        let w = Rc::downgrade(a);
        a.area.connect_resize(move |_, _, _| {
            if let Some(a) = w.upgrade() {
                a.actualizar_rango();
            }
        });
        // Mouse: la x para el zoom.
        let mov = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(a);
        mov.connect_motion(move |_, x, _| {
            if let Some(a) = w.upgrade() {
                a.mouse_x.set(x);
            }
        });
        a.area.add_controller(mov);
        // Rueda: vertical; Mayús (o rueda horizontal): de lado; Ctrl: zoom donde está el mouse.
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let w = Rc::downgrade(a);
        rueda.connect_scroll(move |c, dx, dy| {
            let Some(a) = w.upgrade() else { return glib::Propagation::Proceed };
            let m = c.current_event_state();
            if m.contains(gdk::ModifierType::CONTROL_MASK) {
                a.zoom_por(if dy < 0.0 { 1.25 } else { 0.8 }, Some(a.mouse_x.get()));
            } else if m.contains(gdk::ModifierType::SHIFT_MASK) || dx.abs() > dy.abs() {
                let d = if dx.abs() > dy.abs() { dx } else { dy };
                a.hadj.set_value(a.hadj.value() + d * 60.0);
            } else {
                let n = a.e.pistas.borrow().len() as f64;
                let max = (n * ALTO - (a.area.height() as f64 - REGLA) + 40.0).max(0.0);
                a.offy.set((a.offy.get() + dy * 40.0).clamp(0.0, max));
                a.area.queue_draw();
            }
            glib::Propagation::Stop
        });
        a.area.add_controller(rueda);
        // Clic: en la regla lleva el cursor; en una cabecera elige la pista (o M / S); en un
        // carril elige la pista y lleva el cursor.
        let clic = gtk::GestureClick::new();
        let w = Rc::downgrade(a);
        clic.connect_pressed(move |g, _, x, y| {
            let Some(a) = w.upgrade() else { return };
            a.area.grab_focus();
            let tiempo = ((x - CABECERA + a.hadj.value()) / a.zoom.get()).max(0.0);
            let pista = ((y - REGLA + a.offy.get()) / ALTO).floor();
            let n = a.e.pistas.borrow().len();
            if y < REGLA {
                if x > CABECERA {
                    a.llevar_cursor(tiempo);
                }
                return;
            }
            if pista < 0.0 || pista as usize >= n {
                return;
            }
            let k = pista as usize;
            let y0 = REGLA + k as f64 * ALTO - a.offy.get();
            if x < CABECERA {
                // M y S: cajitas a la derecha de la cabecera.
                let (mx, sx, by) = (CABECERA - 62.0, CABECERA - 34.0, y0 + ALTO - 30.0);
                let dentro = |bx: f64| x >= bx && x <= bx + 24.0 && y >= by && y <= by + 20.0;
                let pistas = a.e.pistas.borrow();
                if dentro(mx) {
                    let m = &pistas[k].params.mute;
                    m.store(!m.load(Relaxed), Relaxed);
                    a.e.cambios.set(true);
                } else if dentro(sx) {
                    let s = &pistas[k].params.solo;
                    s.store(!s.load(Relaxed), Relaxed);
                    a.e.cambios.set(true);
                }
            } else if g.current_button() == 1 {
                a.llevar_cursor(tiempo);
            }
            a.e.elegida.set(Some(k));
            a.area.queue_draw();
        });
        a.area.add_controller(clic);
    }

    fn llevar_cursor(&self, segundos: f64) {
        if let Some(m) = &self.e.motor {
            m.motor.pos.store((segundos * m.motor.sample_rate as f64) as u64, Relaxed);
        }
    }

    fn sr(&self) -> f64 {
        self.e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64)
    }

    /// Largo de la canción (s): la región que más tarde termina, más un margen para seguir.
    fn largo(&self) -> f64 {
        let fin = self.e.pistas.borrow().iter().flat_map(|p| &p.clips).map(|c| c.end()).max().unwrap_or(0);
        fin as f64 / self.sr() + 30.0
    }

    /// Rango de la barra de desplazamiento según el largo, el zoom y el ancho visible.
    pub fn actualizar_rango(&self) {
        let vista = (self.area.width() as f64 - CABECERA).max(1.0);
        let total = (self.largo() * self.zoom.get()).max(vista);
        self.hadj.configure(self.hadj.value().min(total - vista), 0.0, total, 40.0, vista * 0.9, vista);
        self.area.queue_draw();
    }

    pub fn redibujar(&self) {
        self.actualizar_rango();
    }

    /// Zoom por un factor, anclado en la x del mouse (o en el cursor si no hay).
    pub fn zoom_por(&self, factor: f64, x: Option<f64>) {
        let ancla = x.map(|x| (x - CABECERA).max(0.0)).unwrap_or_else(|| {
            let pos = self.e.motor.as_ref().map_or(0.0, |m| m.motor.pos.load(Relaxed) as f64 / m.motor.sample_rate as f64);
            (pos * self.zoom.get() - self.hadj.value()).max(0.0)
        });
        let t = (ancla + self.hadj.value()) / self.zoom.get();
        let nuevo = (self.zoom.get() * factor).clamp(2.0, 4000.0);
        self.zoom.set(nuevo);
        self.actualizar_rango();
        self.hadj.set_value((t * nuevo - ancla).max(0.0));
        self.area.queue_draw();
    }

    /// Cursor de reproducción (en el refresco): lo ubica y, si sigue la reproducción y se sale de la
    /// vista, corre la vista para seguirlo.
    pub fn tick(&self, segundos: f64, sonando: bool, seguir: bool) {
        let vista = (self.area.width() as f64 - CABECERA).max(1.0);
        let mut x = segundos * self.zoom.get() - self.hadj.value();
        if sonando && seguir && (x > vista * 0.92 || x < 0.0) {
            self.hadj.set_value((segundos * self.zoom.get() - vista * 0.08).max(0.0));
            x = segundos * self.zoom.get() - self.hadj.value();
        }
        let visible = (0.0..=vista).contains(&x);
        self.cursor.set_visible(visible);
        if visible {
            self.cursor.set_margin_start((CABECERA + x) as i32);
        }
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        let (offx, offy, zoom, sr) = (self.hadj.value(), self.offy.get(), self.zoom.get(), self.sr());
        let pistas = self.e.pistas.borrow();
        let elegida = self.e.elegida.get();
        cr.set_source_rgb(0.047, 0.059, 0.082);
        let _ = cr.paint();
        // ── Carriles y regiones (recortados a la zona de carriles) ──
        let _ = cr.save();
        cr.rectangle(CABECERA, REGLA, ancho - CABECERA, alto - REGLA);
        cr.clip();
        let x_de = |segundos: f64| CABECERA + segundos * zoom - offx;
        for (k, p) in pistas.iter().enumerate() {
            let y = REGLA + k as f64 * ALTO - offy;
            if y + ALTO < REGLA || y > alto {
                continue;
            }
            if elegida == Some(k) {
                cr.set_source_rgba(0.23, 0.43, 0.88, 0.10);
                cr.rectangle(CABECERA, y, ancho - CABECERA, ALTO);
                let _ = cr.fill();
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            cr.rectangle(CABECERA, y + ALTO - 1.0, ancho - CABECERA, 1.0);
            let _ = cr.fill();
            let (r, g, b) = rgb(p.color);
            let apagada = p.params.mute.load(Relaxed);
            for c in &p.clips {
                let (x0, x1) = (x_de(c.start as f64 / sr), x_de((c.start + c.len) as f64 / sr));
                if x1 < CABECERA || x0 > ancho {
                    continue;
                }
                let (ry, rh) = (y + 4.0, ALTO - 9.0);
                // Solo la parte visible del rectángulo (las regiones largas no pesan nada).
                let (vx0, vx1) = (x0.max(CABECERA - 8.0), x1.min(ancho + 8.0));
                let alfa = if apagada { 0.45 } else { 1.0 };
                redondeado(cr, vx0, ry, (vx1 - vx0).max(3.0), rh, 5.0);
                cr.set_source_rgba(r, g, b, 0.26 * alfa);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(r, g, b, 0.75 * alfa);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
                // Barra del título.
                let _ = cr.save();
                redondeado(cr, vx0, ry, (vx1 - vx0).max(3.0), rh, 5.0);
                cr.clip();
                cr.set_source_rgba(r, g, b, 0.80 * alfa);
                cr.rectangle(vx0, ry, vx1 - vx0, 15.0);
                let _ = cr.fill();
                let nombre = c.buf().map(|b| std::path::Path::new(&b.file).file_stem().map_or(b.file.clone(), |s| s.to_string_lossy().to_string())).unwrap_or_else(|| "MIDI".into());
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.95 * alfa);
                texto(cr, x0.max(CABECERA) + 6.0, ry + 11.0, &nombre, 10.0, true);
                // Onda: el pico de cada columna de píxeles, desde los bloques precalculados.
                if let Some(buf) = c.buf() {
                    let (medio, amp) = (ry + 15.0 + (rh - 15.0) / 2.0, (rh - 19.0) / 2.0);
                    let por_px = sr / zoom;
                    cr.set_source_rgba((r * 1.3).min(1.0), (g * 1.3).min(1.0), (b * 1.3).min(1.0), 0.95 * alfa);
                    let (desde, hasta) = (vx0.max(CABECERA).floor() as i64, vx1.min(ancho).ceil() as i64);
                    for px in desde..hasta {
                        let t0 = (px as f64 - x0) * por_px;
                        let (f0, f1) = (c.offset as f64 + t0, c.offset as f64 + t0 + por_px);
                        let (b0, b1) = ((f0 / engine::PEAK_BLOCK as f64) as usize, ((f1 / engine::PEAK_BLOCK as f64).ceil() as usize).max((f0 / engine::PEAK_BLOCK as f64) as usize + 1));
                        let pico = buf.peaks.get(b0..b1.min(buf.peaks.len())).map_or(0.0, |s| s.iter().fold(0f32, |m, v| m.max(*v))) as f64 * c.gain as f64;
                        let h = (pico.min(1.0) * amp).max(0.5);
                        cr.rectangle(px as f64, medio - h, 1.0, h * 2.0);
                    }
                    let _ = cr.fill();
                } else if let Some(notas) = c.notes() {
                    // Región MIDI: sus notas como barritas.
                    let (lo, hi) = notas.iter().fold((127u8, 0u8), |(l, h), n| (l.min(n.key), h.max(n.key)));
                    let rango = (hi.saturating_sub(lo) as f64 + 1.0).max(12.0);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.8 * alfa);
                    for n in notas.iter() {
                        let inicio = (c.start as f64 - c.offset as f64 + n.start as f64) / sr;
                        let nx = x_de(inicio);
                        let ny = ry + 17.0 + (rh - 21.0) * (1.0 - (n.key - lo) as f64 / rango);
                        cr.rectangle(nx, ny, (n.len as f64 / sr * zoom).max(2.0), 2.5);
                    }
                    let _ = cr.fill();
                }
                let _ = cr.restore();
            }
        }
        let _ = cr.restore();
        // ── Regla: compases (con números) y tiempos ──
        cr.set_source_rgb(0.067, 0.082, 0.11);
        cr.rectangle(CABECERA, 0.0, ancho - CABECERA, REGLA);
        let _ = cr.fill();
        if let Some(m) = &self.e.motor
            && m.motor.looping.load(Relaxed)
        {
            let (a, b) = (m.motor.loop_start.load(Relaxed) as f64 / sr, m.motor.loop_end.load(Relaxed) as f64 / sr);
            cr.set_source_rgba(0.23, 0.43, 0.88, 0.55);
            redondeado(cr, x_de(a).max(CABECERA), 3.0, (x_de(b).min(ancho) - x_de(a).max(CABECERA)).max(0.0), 7.0, 3.0);
            let _ = cr.fill();
        }
        let (n, d) = self.e.metrica.get();
        let tiempo = 60.0 / self.e.bpm.get() as f64 * 4.0 / d as f64;
        let compas = tiempo * n as f64;
        // Cada cuántos compases se escribe el número, para que no se encimen (≥ 56 px).
        let paso = [1u64, 2, 4, 8, 16, 32, 64].into_iter().find(|&k| k as f64 * compas * zoom >= 56.0).unwrap_or(128);
        let primero = (offx / zoom / compas).floor().max(0.0) as u64;
        let ultimo = ((offx + ancho) / zoom / compas).ceil() as u64;
        let _ = cr.save();
        cr.rectangle(CABECERA, 0.0, ancho - CABECERA, alto);
        cr.clip();
        for k in primero..=ultimo {
            let x = x_de(k as f64 * compas);
            if k % paso == 0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
                cr.rectangle(x, REGLA, 1.0, alto - REGLA);
                let _ = cr.fill();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.45);
                cr.rectangle(x, 12.0, 1.0, REGLA - 12.0);
                let _ = cr.fill();
                cr.set_source_rgba(0.85, 0.88, 0.92, 0.9);
                texto(cr, x + 4.0, 20.0, &(k + 1).to_string(), 10.0, true);
            } else if compas * zoom >= 10.0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.18);
                cr.rectangle(x, 18.0, 1.0, REGLA - 18.0);
                let _ = cr.fill();
            }
            // Tiempos dentro del compás, si hay lugar.
            if tiempo * zoom >= 14.0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
                for t in 1..n {
                    cr.rectangle(x + t as f64 * tiempo * zoom, 21.0, 1.0, REGLA - 21.0);
                }
                let _ = cr.fill();
            }
        }
        let _ = cr.restore();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        cr.rectangle(0.0, REGLA - 1.0, ancho, 1.0);
        let _ = cr.fill();
        // ── Cabeceras ──
        let _ = cr.save();
        cr.rectangle(0.0, REGLA, CABECERA, alto - REGLA);
        cr.clip();
        cr.set_source_rgb(0.067, 0.082, 0.11);
        cr.rectangle(0.0, REGLA, CABECERA, alto - REGLA);
        let _ = cr.fill();
        for (k, p) in pistas.iter().enumerate() {
            let y = REGLA + k as f64 * ALTO - offy;
            if y + ALTO < REGLA || y > alto {
                continue;
            }
            let (r, g, b) = rgb(p.color);
            redondeado(cr, 6.0, y + 4.0, CABECERA - 12.0, ALTO - 8.0, 8.0);
            cr.set_source_rgba(1.0, 1.0, 1.0, if elegida == Some(k) { 0.08 } else { 0.035 });
            let _ = cr.fill_preserve();
            cr.set_source_rgba(if elegida == Some(k) { 0.36 } else { 1.0 }, if elegida == Some(k) { 0.55 } else { 1.0 }, 1.0, if elegida == Some(k) { 0.8 } else { 0.07 });
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            redondeado(cr, 12.0, y + 12.0, 5.0, ALTO - 24.0, 2.5);
            cr.set_source_rgb(r, g, b);
            let _ = cr.fill();
            cr.set_source_rgba(0.6, 0.64, 0.7, 1.0);
            texto(cr, 26.0, y + 26.0, &(k + 1).to_string(), 11.0, true);
            cr.set_source_rgba(0.92, 0.94, 0.97, 1.0);
            let mut nombre = p.nombre.clone();
            if nombre.chars().count() > 20 {
                nombre = nombre.chars().take(19).collect::<String>() + "…";
            }
            texto(cr, 44.0, y + 26.0, &nombre, 12.0, true);
            let tipo = match p.tipo {
                nucleo::pista::TipoPista::Instrumento => "Instrumento",
                nucleo::pista::TipoPista::Video => "Video",
                nucleo::pista::TipoPista::Audio => "Audio",
            };
            cr.set_source_rgba(0.55, 0.58, 0.64, 1.0);
            texto(cr, 26.0, y + ALTO - 15.0, tipo, 9.5, false);
            for (i, (t, activo, (ar, ag, ab))) in [("M", p.params.mute.load(Relaxed), (0.85, 0.64, 0.23)), ("S", p.params.solo.load(Relaxed), (0.23, 0.43, 0.88))].into_iter().enumerate() {
                let bx = CABECERA - 62.0 + i as f64 * 28.0;
                let by = y + ALTO - 30.0;
                redondeado(cr, bx, by, 24.0, 20.0, 6.0);
                if activo {
                    cr.set_source_rgb(ar, ag, ab);
                } else {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
                }
                let _ = cr.fill();
                cr.set_source_rgba(1.0, 1.0, 1.0, if activo { 1.0 } else { 0.75 });
                texto(cr, bx + 8.0, by + 14.0, t, 10.0, true);
            }
        }
        let _ = cr.restore();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        cr.rectangle(CABECERA - 1.0, 0.0, 1.0, alto);
        let _ = cr.fill();
    }
}
