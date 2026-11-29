//! Vista Master: sonoridad EBU R128 de la salida (momentánea, corto plazo, integrada), true peak,
//! rango de sonoridad y correlación, con el historial de corto plazo contra el objetivo de entrega
//! (Spotify, Apple Music, CD…), y la cadena de efectos del Master editable aquí mismo.
use crate::App;
use crate::efectos_ui::{self, Cadena};
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Button, Label, Orientation, cairo};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    sync::atomic::Ordering::Relaxed,
};

/// Puntos del historial (dos por segundo: un minuto y medio).
const HISTORIA: usize = 180;

pub struct Master {
    pub raiz: Caja,
    medidor: gtk::DrawingArea,
    cadena: Caja,
    historia: RefCell<VecDeque<f32>>,
    objetivo: Cell<usize>,
    /// Integrado y LRA (se calculan dos veces por segundo, no en cada cuadro).
    resumen: Cell<(f32, f32)>,
    cuadro: Cell<u32>,
    e: Rc<App>,
}

impl Master {
    pub fn nuevo(e: &Rc<App>) -> Rc<Self> {
        let raiz = Caja::new(Orientation::Horizontal, 0);
        raiz.add_css_class("panel");
        // Izquierda: objetivo, acciones y medidores.
        let izq = Caja::new(Orientation::Vertical, 6);
        izq.set_hexpand(true);
        izq.set_margin_top(10);
        izq.set_margin_start(12);
        izq.set_margin_end(12);
        izq.set_margin_bottom(10);
        let barra = Caja::new(Orientation::Horizontal, 8);
        let t = Label::new(Some("MASTER · SONORIDAD"));
        t.add_css_class("leyenda");
        t.set_hexpand(true);
        t.set_halign(Align::Start);
        barra.append(&t);
        let nombres: Vec<String> = nucleo::masterizacion::OBJETIVOS.iter().map(|(n, l, tp)| format!("{n} · {l:.0} LUFS · {tp:.1} dBTP")).collect();
        let refs: Vec<&str> = nombres.iter().map(String::as_str).collect();
        let objetivo = gtk::DropDown::from_strings(&refs);
        objetivo.set_tooltip_text(Some("Objetivo de entrega: la sonoridad integrada y el techo de true peak a los que apuntar"));
        barra.append(&objetivo);
        let reiniciar = Button::with_label("Reiniciar medición");
        let exportar = Button::with_label("Exportar…");
        exportar.set_action_name(Some("app.exportar"));
        exportar.add_css_class("primario");
        barra.append(&reiniciar);
        barra.append(&exportar);
        izq.append(&barra);
        let medidor = gtk::DrawingArea::new();
        medidor.set_vexpand(true);
        medidor.set_hexpand(true);
        izq.append(&medidor);
        raiz.append(&izq);
        // Derecha: la cadena del Master.
        let lado = gtk::ScrolledWindow::new();
        lado.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        lado.set_min_content_width(480);
        lado.add_css_class("lado-master");
        let cadena = efectos_ui::caja(e, Cadena::Master);
        cadena.set_margin_top(10);
        cadena.set_margin_start(10);
        cadena.set_margin_end(10);
        cadena.set_margin_bottom(10);
        lado.set_child(Some(&cadena));
        raiz.append(&lado);
        let m = Rc::new(Self { raiz, medidor, cadena, historia: RefCell::new(VecDeque::with_capacity(HISTORIA)), objetivo: Cell::new(0), resumen: Cell::new((-120.0, 0.0)), cuadro: Cell::new(0), e: e.clone() });
        {
            let w = Rc::downgrade(&m);
            objetivo.connect_selected_notify(move |d| {
                if let Some(m) = w.upgrade() {
                    m.objetivo.set(d.selected() as usize);
                    m.medidor.queue_draw();
                }
            });
        }
        {
            let w = Rc::downgrade(&m);
            reiniciar.connect_clicked(move |_| {
                if let Some(m) = w.upgrade() {
                    if let Some(mo) = &m.e.motor {
                        mo.motor.medidor.reiniciar.store(true, Relaxed);
                    }
                    m.historia.borrow_mut().clear();
                    m.resumen.set((-120.0, 0.0));
                }
            });
        }
        let w = Rc::downgrade(&m);
        m.medidor.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(m) = w.upgrade() {
                m.dibujar(cr, ancho as f64, alto as f64);
            }
        });
        m
    }

    /// Al mostrar la vista: la cadena como está ahora (puede haber cambiado la canción).
    pub fn mostrar(&self) {
        efectos_ui::rellenar(&self.e, Cadena::Master, &self.cadena);
    }

    /// En el refresco, con la vista a la vista.
    pub fn tick(&self) {
        let k = self.cuadro.get().wrapping_add(1);
        self.cuadro.set(k);
        let Some(mo) = &self.e.motor else { return };
        if k % 15 == 0 {
            self.resumen.set(mo.motor.medidor.resumen());
            if mo.motor.playing.load(Relaxed) {
                let mut h = self.historia.borrow_mut();
                if h.len() == HISTORIA {
                    h.pop_front();
                }
                h.push_back(mo.motor.medidor.corto.get());
            }
        }
        self.medidor.queue_draw();
    }

    fn dibujar(&self, cr: &cairo::Context, w: f64, h: f64) {
        cr.set_source_rgb(0.149, 0.149, 0.149);
        let _ = cr.paint();
        let Some(mo) = &self.e.motor else { return };
        let med = &mo.motor.medidor;
        let (integrado, lra) = self.resumen.get();
        let (_, obj_lufs, obj_tp) = nucleo::masterizacion::OBJETIVOS[self.objetivo.get().min(nucleo::masterizacion::OBJETIVOS.len() - 1)];
        let tp = med.true_peak.get();
        let valor = |v: f32| if v <= -70.0 { "—".to_string() } else { format!("{v:.1}") };
        // Fila de lecturas: una franja continua con separadores.
        let datos = [
            ("MOMENTÁNEO", valor(med.momentaneo.get()), "LUFS", None),
            ("CORTO PLAZO", valor(med.corto.get()), "LUFS", None),
            ("INTEGRADO", valor(integrado), "LUFS", Some(integrado > -70.0 && (integrado - obj_lufs).abs() <= 1.0)),
            ("TRUE PEAK", valor(tp), "dBTP", Some(tp <= obj_tp)),
            ("RANGO (LRA)", if integrado <= -70.0 { "—".to_string() } else { format!("{lra:.1}") }, "LU", None),
            ("CORRELACIÓN", format!("{:+.2}", med.correlacion.get()), "", Some(med.correlacion.get() >= 0.0)),
        ];
        let alto_fila = 64.0;
        let ancho_c = w / datos.len() as f64;
        for (i, (t, v, u, bien)) in datos.iter().enumerate() {
            let x = i as f64 * ancho_c;
            if i > 0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
                cr.rectangle(x, 8.0, 1.0, alto_fila - 16.0);
                let _ = cr.fill();
            }
            cr.set_source_rgba(0.56, 0.56, 0.56, 1.0);
            texto(cr, x + ancho_c / 2.0, 18.0, t, 8.0, true);
            match bien {
                Some(true) => cr.set_source_rgb(0.35, 0.82, 0.55),
                Some(false) if v != "—" => cr.set_source_rgb(0.95, 0.66, 0.3),
                _ => cr.set_source_rgb(0.93, 0.93, 0.93),
            }
            texto(cr, x + ancho_c / 2.0, 44.0, v, 20.0, true);
            cr.set_source_rgba(0.56, 0.56, 0.56, 1.0);
            texto(cr, x + ancho_c / 2.0, 58.0, u, 8.0, true);
        }
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        cr.rectangle(0.0, alto_fila, w, 1.0);
        let _ = cr.fill();
        // Historial de corto plazo (−36..0 LUFS) con la línea del objetivo; barra momentánea a la derecha.
        let (gx, gy, gw, gh) = (40.0, alto_fila + 14.0, w - 40.0 - 44.0, h - alto_fila - 34.0);
        if gh < 30.0 {
            return;
        }
        let y_de = |l: f32| gy + ((-l).clamp(0.0, 36.0) as f64 / 36.0) * gh;
        cr.set_line_width(1.0);
        for l in (0..=36).step_by(6) {
            let y = y_de(-(l as f32)).round() + 0.5;
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            cr.move_to(gx, y);
            cr.line_to(gx + gw, y);
            let _ = cr.stroke();
            cr.set_source_rgba(0.56, 0.56, 0.56, 0.9);
            texto(cr, gx - 6.0 - 14.0, y + 3.0, &format!("-{l}"), 8.0, false);
        }
        let yo = y_de(obj_lufs);
        cr.set_source_rgba(0.35, 0.82, 0.55, 0.12);
        cr.rectangle(gx, y_de(obj_lufs + 1.0), gw, y_de(obj_lufs - 1.0) - y_de(obj_lufs + 1.0));
        let _ = cr.fill();
        cr.set_source_rgba(0.35, 0.82, 0.55, 0.8);
        cr.set_dash(&[4.0, 3.0], 0.0);
        cr.move_to(gx, yo);
        cr.line_to(gx + gw, yo);
        let _ = cr.stroke();
        cr.set_dash(&[], 0.0);
        texto(cr, gx + 6.0, yo - 4.0, &format!("Objetivo {obj_lufs:.0} LUFS"), 8.5, false);
        let historia = self.historia.borrow();
        if historia.len() > 1 {
            cr.set_source_rgb(0.094, 0.467, 0.949);
            cr.set_line_width(1.8);
            for (i, l) in historia.iter().enumerate() {
                let x = gx + gw - (historia.len() - 1 - i) as f64 / (HISTORIA - 1) as f64 * gw;
                let y = y_de(*l);
                if i == 0 { cr.move_to(x, y) } else { cr.line_to(x, y) }
            }
            let _ = cr.stroke();
        } else {
            cr.set_source_rgba(0.56, 0.56, 0.56, 0.9);
            texto(cr, gx + gw / 2.0, gy + gh / 2.0, "Dale play para medir la canción", 11.0, true);
        }
        // Barra momentánea.
        let bx = gx + gw + 16.0;
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.3);
        cr.rectangle(bx, gy, 14.0, gh);
        let _ = cr.fill();
        let m = med.momentaneo.get();
        if m > -36.0 {
            let y = y_de(m);
            cr.set_source_rgb(if m > obj_lufs + 1.0 { 0.95 } else { 0.36 }, if m > obj_lufs + 1.0 { 0.66 } else { 0.55 }, if m > obj_lufs + 1.0 { 0.3 } else { 0.95 });
            cr.rectangle(bx, y, 14.0, gy + gh - y);
            let _ = cr.fill();
        }
        cr.set_source_rgba(0.35, 0.82, 0.55, 0.9);
        cr.rectangle(bx - 3.0, yo, 20.0, 1.5);
        let _ = cr.fill();
    }
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64, centrado: bool) {
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(tam);
    let x = if centrado { cr.text_extents(t).map_or(x, |e| x - e.width() / 2.0) } else { x };
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}
