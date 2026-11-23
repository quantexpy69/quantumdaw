//! Afinación de voz (pestaña «Afinación» del panel de abajo): la región de audio elegida analizada
//! nota por nota (`engine::afinacion`). Cada nota es una pieza en la rejilla de tonos, con la curva
//! de lo que se cantó; se mueve arriba o abajo (de a semitono; Mayús: libre), doble clic la vuelve a
//! su lugar. «Corregir» lleva todas a la escala elegida con una fuerza; «Enderezar» y «Vibrato»
//! cambian las notas elegidas (o todas). «Aplicar» procesa la región (TD-PSOLA, sin cambiar el
//! largo ni los formantes) y la reemplaza por la versión afinada (Ctrl+Z la devuelve).
use crate::App;
use engine::afinacion::{self as af, Analisis, NotaVoz};
use gtk::prelude::*;
use gtk::{Box as Caja, Label, Orientation, cairo, gdk, glib};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
};

const TECLADO: f64 = 46.0;
const NOMBRES: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];

/// Lo analizado de la región: su audio, el análisis y las notas (con lo que se les cambió).
struct Datos {
    region: (usize, usize),
    audio: Arc<Vec<[f32; 2]>>,
    analisis: Analisis,
    notas: Vec<NotaVoz>,
}

pub struct Afinacion {
    pub raiz: Caja,
    area: gtk::DrawingArea,
    titulo: Label,
    datos: RefCell<Option<Datos>>,
    /// Notas elegidas.
    elegidas: RefCell<Vec<usize>>,
    /// Nota que se arrastra y cuánto se había movido al empezar.
    arrastre: Cell<Option<(usize, f32)>>,
    escala: gtk::DropDown,
    tonica: gtk::DropDown,
    fuerza: gtk::SpinButton,
    analizando: Cell<Option<(usize, usize)>>,
    previa: Cell<Option<(usize, usize)>>,
    e: Rc<App>,
}

impl Afinacion {
    pub fn nueva(e: &Rc<App>) -> Rc<Self> {
        let raiz = Caja::new(Orientation::Vertical, 4);
        let titulo = Label::new(Some("Elige una región de audio con voz para afinarla."));
        titulo.add_css_class("rack-titulo");
        titulo.set_xalign(0.0);
        titulo.set_margin_start(10);
        raiz.append(&titulo);
        let controles = gtk::FlowBox::new();
        controles.set_selection_mode(gtk::SelectionMode::None);
        controles.set_max_children_per_line(12);
        controles.set_column_spacing(4);
        controles.set_margin_start(6);
        let grupo = |t: &str, w: &gtk::Widget| {
            let g = Caja::new(Orientation::Horizontal, 4);
            let l = Label::new(Some(t));
            l.add_css_class("info");
            g.append(&l);
            g.append(w);
            controles.insert(&g, -1);
        };
        let escala = gtk::DropDown::from_strings(&af::ESCALAS.iter().map(|x| x.0).collect::<Vec<_>>());
        grupo("Escala", escala.upcast_ref());
        let tonica = gtk::DropDown::from_strings(&NOMBRES);
        grupo("Tónica", tonica.upcast_ref());
        let fuerza = gtk::SpinButton::with_range(0.0, 100.0, 10.0);
        fuerza.set_value(100.0);
        fuerza.set_width_chars(3);
        grupo("Fuerza %", fuerza.upcast_ref());
        let corregir = gtk::Button::with_label("Corregir a la escala");
        corregir.add_css_class("chico");
        controles.insert(&corregir, -1);
        let enderezar = gtk::SpinButton::with_range(0.0, 100.0, 10.0);
        enderezar.set_width_chars(3);
        enderezar.set_tooltip_text(Some("Corrige la deriva del tono (notas elegidas o todas)"));
        grupo("Enderezar %", enderezar.upcast_ref());
        let vibrato = gtk::SpinButton::with_range(0.0, 200.0, 10.0);
        vibrato.set_value(100.0);
        vibrato.set_width_chars(3);
        vibrato.set_tooltip_text(Some("Vibrato: 100 % como se cantó, 0 % sin vibrato (notas elegidas o todas)"));
        grupo("Vibrato %", vibrato.upcast_ref());
        let restablecer = gtk::Button::with_label("Restablecer");
        restablecer.add_css_class("chico");
        controles.insert(&restablecer, -1);
        let aplicar = gtk::Button::with_label("Aplicar a la región");
        aplicar.add_css_class("suggested-action");
        aplicar.add_css_class("chico");
        controles.insert(&aplicar, -1);
        raiz.append(&controles);
        let area = gtk::DrawingArea::new();
        area.set_vexpand(true);
        area.set_hexpand(true);
        raiz.append(&area);
        let a = Rc::new(Self { raiz, area, titulo, datos: RefCell::new(None), elegidas: RefCell::new(vec![]), arrastre: Cell::new(None), escala, tonica, fuerza, analizando: Cell::new(None), previa: Cell::new(None), e: e.clone() });
        {
            let w = Rc::downgrade(&a);
            corregir.connect_clicked(move |_| {
                let Some(a) = w.upgrade() else { return };
                let (t, esc, f) = (a.tonica.selected() as usize, a.escala.selected() as usize, a.fuerza.value() as f32 / 100.0);
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    for n in d.notas.iter_mut() {
                        n.mover = (af::a_la_escala(n.centro, t, esc) - n.centro) * f;
                    }
                }
                a.area.queue_draw();
            });
        }
        for (spin, enderezar_o_vibrato) in [(enderezar.clone(), true), (vibrato.clone(), false)] {
            let w = Rc::downgrade(&a);
            spin.connect_value_changed(move |s| {
                let Some(a) = w.upgrade() else { return };
                let elegidas = a.elegidas.borrow().clone();
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    for (i, n) in d.notas.iter_mut().enumerate() {
                        if elegidas.is_empty() || elegidas.contains(&i) {
                            if enderezar_o_vibrato { n.enderezar = s.value() as f32 / 100.0 } else { n.vibrato = s.value() as f32 / 100.0 }
                        }
                    }
                }
                a.area.queue_draw();
            });
        }
        {
            let w = Rc::downgrade(&a);
            restablecer.connect_clicked(move |_| {
                let Some(a) = w.upgrade() else { return };
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    d.notas = af::notas(&d.analisis);
                }
                a.area.queue_draw();
            });
        }
        {
            let w = Rc::downgrade(&a);
            aplicar.connect_clicked(move |_| {
                if let Some(a) = w.upgrade() {
                    a.aplicar();
                }
            });
        }
        Self::conectar(&a);
        a
    }

    fn sr(&self) -> f32 {
        self.e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f32)
    }

    /// Rango de tonos a la vista (MIDI) y segundos de la región.
    fn rango(&self) -> Option<(f32, f32, f32)> {
        let d = self.datos.borrow();
        let d = d.as_ref()?;
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for t in d.analisis.tono.iter().flatten() {
            lo = lo.min(*t);
            hi = hi.max(*t);
        }
        for n in &d.notas {
            lo = lo.min(n.destino());
            hi = hi.max(n.destino());
        }
        if lo > hi {
            (lo, hi) = (57.0, 72.0);
        }
        let largo = d.analisis.tono.len() as f32 * d.analisis.paso_s;
        Some(((lo - 3.0).floor(), (hi + 3.0).ceil(), largo.max(0.1)))
    }

    fn x_de(&self, t: f32, largo: f32) -> f64 {
        TECLADO + t as f64 / largo as f64 * (self.area.width() as f64 - TECLADO - 6.0)
    }

    fn y_de(&self, m: f32, lo: f32, hi: f32) -> f64 {
        let alto = self.area.height() as f64 - 8.0;
        4.0 + (hi - m) as f64 / (hi - lo).max(1.0) as f64 * alto
    }

    /// La nota bajo (x, y).
    fn nota_en(&self, x: f64, y: f64) -> Option<usize> {
        let (lo, hi, largo) = self.rango()?;
        let d = self.datos.borrow();
        let d = d.as_ref()?;
        let fila = (self.area.height() as f64 - 8.0) / (hi - lo).max(1.0) as f64;
        d.notas.iter().position(|n| {
            let (x0, x1) = (self.x_de(n.inicio as f32 * d.analisis.paso_s, largo), self.x_de(n.fin as f32 * d.analisis.paso_s, largo));
            let yc = self.y_de(n.destino(), lo, hi);
            x >= x0 && x <= x1 && (y - yc).abs() <= fila.max(8.0) * 0.6
        })
    }

    /// Analiza la región elegida si cambió (en otro hilo).
    pub fn tick(self: &Rc<Self>) {
        let r = self.e.region.get().filter(|&(k, j)| self.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).is_some_and(|c| c.buf().is_some()));
        if r == self.previa.get() {
            if self.e.motor.as_ref().is_some_and(|m| m.motor.playing.load(Relaxed)) {
                self.area.queue_draw();
            }
            return;
        }
        self.previa.set(r);
        let Some((k, j)) = r else {
            *self.datos.borrow_mut() = None;
            self.titulo.set_text("Elige una región de audio con voz para afinarla.");
            self.area.queue_draw();
            return;
        };
        let Some(c) = self.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return };
        let Some(b) = c.buf() else { return };
        let (a0, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
        let audio = Arc::new(b.frames[a0..z].to_vec());
        let sr = self.sr();
        self.titulo.set_text("AFINACIÓN · analizando la voz…");
        self.analizando.set(Some((k, j)));
        let (tx, rx) = mpsc::channel();
        let a2 = audio.clone();
        std::thread::spawn(move || {
            let analisis = af::analizar(&a2, sr);
            let notas = af::notas(&analisis);
            let _ = tx.send((analisis, notas));
        });
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            match rx.try_recv() {
                Ok((analisis, notas)) => {
                    if a.analizando.get() == Some((k, j)) {
                        let n = notas.len();
                        let nombre = a.e.pistas.borrow().get(k).map(|p| p.nombre.clone()).unwrap_or_default();
                        a.titulo.set_text(&format!("AFINACIÓN · {nombre} · {n} notas · arrastra para moverlas (Mayús: libre) · doble clic: a su lugar"));
                        *a.datos.borrow_mut() = Some(Datos { region: (k, j), audio: audio.clone(), analisis, notas });
                        a.elegidas.borrow_mut().clear();
                        a.area.queue_draw();
                    }
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(_) => glib::ControlFlow::Break,
            }
        });
    }

    /// Pruebas: sube todas las notas dos semitonos y aplica (cuando termina el análisis).
    pub fn prueba(self: &Rc<Self>) {
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            let listo = a.datos.borrow_mut().as_mut().map(|d| d.notas.iter_mut().for_each(|n| n.mover = 2.0)).is_some();
            if listo {
                a.aplicar();
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    /// Procesa la región con lo cambiado y la reemplaza (en otro hilo).
    fn aplicar(self: &Rc<Self>) {
        let Some((region, audio, analisis, notas)) = self.datos.borrow().as_ref().map(|d| (d.region, d.audio.clone(), Analisis { paso_s: d.analisis.paso_s, tono: d.analisis.tono.clone(), energia: d.analisis.energia.clone() }, d.notas.clone())) else { return };
        if !notas.iter().any(|n| n.corregida()) {
            *self.e.aviso.borrow_mut() = Some("No hay cambios para aplicar".into());
            return;
        }
        let sr = self.sr();
        self.titulo.set_text("AFINACIÓN · aplicando…");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(af::aplicar(&audio, sr, &analisis, &notas, &af::Ajustes::default()));
        });
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            match rx.try_recv() {
                Ok(nuevo) => {
                    a.reemplazar(region, nuevo);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(_) => glib::ControlFlow::Break,
            }
        });
    }

    /// La región queda con el audio afinado (escrito como WAV en la canción).
    fn reemplazar(&self, (k, j): (usize, usize), audio: Vec<[f32; 2]>) {
        let e = &self.e;
        let Some(c) = e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return };
        let nombre = c.buf().map(|b| std::path::Path::new(&b.file).file_stem().map_or("Voz".into(), |s| s.to_string_lossy().to_string())).unwrap_or_default();
        let marca = glib::DateTime::now_local().ok().and_then(|d| d.format("%H%M%S").ok()).map(|s| s.to_string()).unwrap_or_default();
        let rel = format!("{}/{nombre} afinada {marca}.wav", project::AUDIO_DIR);
        if let Some(d) = e.dir.borrow().as_ref() {
            let _ = std::fs::create_dir_all(d.join(project::AUDIO_DIR));
            let muestras: Vec<f32> = audio.iter().flat_map(|f| [f[0], f[1]]).collect();
            let _ = project::write_wav(&d.join(&rel), self.sr() as u32, 2, 24, &muestras);
        }
        e.paso(false);
        let largo = audio.len() as u64;
        if let Some(r) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            let mut nuevo = engine::Clip::audio(engine::AudioBuf::new(rel, audio), c.start);
            nuevo.gain = c.gain;
            nuevo.fade_in = c.fade_in.min(largo / 2);
            nuevo.fade_out = c.fade_out.min(largo / 2);
            *r = nuevo;
        }
        e.cambios.set(true);
        e.reconstruir();
        let f = e.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        *e.aviso.borrow_mut() = Some("Voz afinada (Ctrl+Z la devuelve)".into());
        // Se vuelve a analizar la versión nueva.
        self.previa.set(None);
    }

    fn conectar(a: &Rc<Self>) {
        let w = Rc::downgrade(a);
        a.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(a) = w.upgrade() {
                a.dibujar(cr, ancho as f64, alto as f64);
            }
        });
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(a);
        gesto.connect_drag_begin(move |g, x, y| {
            let Some(a) = w.upgrade() else { return };
            let mayus = g.current_event_state().contains(gdk::ModifierType::SHIFT_MASK) || g.current_event_state().contains(gdk::ModifierType::CONTROL_MASK);
            match a.nota_en(x, y) {
                Some(i) => {
                    {
                        let mut el = a.elegidas.borrow_mut();
                        if mayus {
                            if !el.contains(&i) {
                                el.push(i);
                            }
                        } else if !el.contains(&i) {
                            *el = vec![i];
                        }
                    }
                    let m = a.datos.borrow().as_ref().map_or(0.0, |d| d.notas[i].mover);
                    a.arrastre.set(Some((i, m)));
                }
                None => a.elegidas.borrow_mut().clear(),
            }
            a.area.queue_draw();
        });
        let w = Rc::downgrade(a);
        gesto.connect_drag_update(move |g, _, dy| {
            let Some(a) = w.upgrade() else { return };
            let Some((i, m0)) = a.arrastre.get() else { return };
            let Some((lo, hi, _)) = a.rango() else { return };
            let fila = (a.area.height() as f64 - 8.0) / (hi - lo).max(1.0) as f64;
            let libre = g.current_event_state().contains(gdk::ModifierType::SHIFT_MASK);
            let delta = -(dy / fila) as f32;
            let elegidas = a.elegidas.borrow().clone();
            if let Some(d) = a.datos.borrow_mut().as_mut() {
                let base = d.notas[i].centro;
                // De a semitono: el destino de la nota tomada cae en un semitono entero.
                let destino = base + m0 + delta;
                let mover = if libre { m0 + delta } else { destino.round() - base };
                let cambio = mover - d.notas[i].mover;
                for &k in &elegidas {
                    if let Some(n) = d.notas.get_mut(k) {
                        n.mover += cambio;
                    }
                }
            }
            a.area.queue_draw();
        });
        let w = Rc::downgrade(a);
        gesto.connect_drag_end(move |_, _, _| {
            if let Some(a) = w.upgrade() {
                a.arrastre.set(None);
            }
        });
        a.area.add_controller(gesto);
        let doble = gtk::GestureClick::new();
        let w = Rc::downgrade(a);
        doble.connect_pressed(move |_, n, x, y| {
            let Some(a) = w.upgrade() else { return };
            if n == 2
                && let Some(i) = a.nota_en(x, y)
                && let Some(d) = a.datos.borrow_mut().as_mut()
            {
                d.notas[i].mover = 0.0;
                a.area.queue_draw();
            }
        });
        a.area.add_controller(doble);
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        cr.set_source_rgb(0.095, 0.1, 0.118);
        let _ = cr.paint();
        let Some((lo, hi, largo)) = self.rango() else {
            cr.set_source_rgba(0.6, 0.64, 0.7, 1.0);
            cr.select_font_face("Noto Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cr.set_font_size(11.0);
            cr.move_to(16.0, 30.0);
            let _ = cr.show_text("Elige una región de audio con voz (clic en el arreglo) para afinarla.");
            return;
        };
        let d = self.datos.borrow();
        let Some(d) = d.as_ref() else { return };
        let (esc, ton) = (self.escala.selected() as usize, self.tonica.selected() as usize);
        let notas_esc = af::ESCALAS[esc.min(af::ESCALAS.len() - 1)].1;
        // Filas: los semitonos (los de la escala más claros) y el teclado.
        cr.select_font_face("Noto Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(9.5);
        let mut m = lo.ceil() as i32;
        while (m as f32) <= hi {
            let y = self.y_de(m as f32, lo, hi);
            let en_escala = notas_esc.contains(&((m - ton as i32).rem_euclid(12) as u8));
            cr.set_source_rgba(1.0, 1.0, 1.0, if en_escala { 0.07 } else { 0.025 });
            cr.rectangle(TECLADO, y - 0.5, ancho - TECLADO, 1.0);
            let _ = cr.fill();
            let negra = matches!(m.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            cr.set_source_rgb(if negra { 0.55 } else { 0.8 }, if negra { 0.58 } else { 0.83 }, if negra { 0.64 } else { 0.88 });
            cr.move_to(6.0, y + 3.5);
            let _ = cr.show_text(&format!("{}{}", NOMBRES[m.rem_euclid(12) as usize], m / 12 - 1));
            m += 1;
        }
        // Curva del tono cantado.
        cr.set_source_rgba(0.6, 0.75, 1.0, 0.55);
        cr.set_line_width(1.3);
        let mut empezado = false;
        for (i, t) in d.analisis.tono.iter().enumerate() {
            match t {
                Some(t) => {
                    let (x, y) = (self.x_de(i as f32 * d.analisis.paso_s, largo), self.y_de(*t, lo, hi));
                    if empezado { cr.line_to(x, y) } else { cr.move_to(x, y) }
                    empezado = true;
                }
                None => {
                    if empezado {
                        let _ = cr.stroke();
                    }
                    empezado = false;
                }
            }
        }
        if empezado {
            let _ = cr.stroke();
        }
        // Notas: donde estaban (punteado, si se movieron) y donde quedan.
        let fila = ((alto - 8.0) / (hi - lo).max(1.0) as f64).clamp(6.0, 26.0);
        let elegidas = self.elegidas.borrow();
        for (i, n) in d.notas.iter().enumerate() {
            let (x0, x1) = (self.x_de(n.inicio as f32 * d.analisis.paso_s, largo), self.x_de(n.fin as f32 * d.analisis.paso_s, largo));
            if n.mover.abs() > 1e-3 {
                let y0 = self.y_de(n.centro, lo, hi);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
                cr.set_dash(&[3.0, 3.0], 0.0);
                cr.set_line_width(1.0);
                cr.rectangle(x0, y0 - fila * 0.4, (x1 - x0).max(3.0), fila * 0.8);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }
            let y = self.y_de(n.destino(), lo, hi);
            let elegida = elegidas.contains(&i);
            let (r, g, b) = if n.corregida() { (0.95, 0.66, 0.32) } else { (0.42, 0.62, 0.95) };
            let ancho_n = (x1 - x0).max(3.0);
            let rr = (fila * 0.4).min(ancho_n / 2.0);
            cr.new_sub_path();
            cr.arc(x0 + ancho_n - rr, y - fila * 0.4 + rr, rr, -std::f64::consts::FRAC_PI_2, 0.0);
            cr.arc(x0 + ancho_n - rr, y + fila * 0.4 - rr, rr, 0.0, std::f64::consts::FRAC_PI_2);
            cr.arc(x0 + rr, y + fila * 0.4 - rr, rr, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
            cr.arc(x0 + rr, y - fila * 0.4 + rr, rr, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
            cr.close_path();
            cr.set_source_rgba(r, g, b, 0.8);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(1.0, 1.0, 1.0, if elegida { 0.95 } else { 0.2 });
            cr.set_line_width(if elegida { 2.0 } else { 1.0 });
            let _ = cr.stroke();
            if elegida && n.mover.abs() > 1e-3 {
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.move_to(x0 + 2.0, y - fila * 0.4 - 3.0);
                let _ = cr.show_text(&format!("{:+.2}", n.mover));
            }
        }
        // Cursor de reproducción.
        if let Some(m) = &self.e.motor
            && let Some(c) = self.e.pistas.borrow().get(d.region.0).and_then(|p| p.clips.get(d.region.1))
        {
            let rel = (m.motor.pos.load(Relaxed) as f64 - c.start as f64) / self.sr() as f64;
            if rel >= 0.0 && rel <= largo as f64 {
                let x = self.x_de(rel as f32, largo);
                cr.set_source_rgb(0.97, 0.98, 1.0);
                cr.rectangle(x, 0.0, 1.5, alto);
                let _ = cr.fill();
            }
        }
    }
}
