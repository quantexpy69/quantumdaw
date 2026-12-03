//! Afinación de voz (pestaña «Afinación» del panel de abajo): la región de audio elegida analizada
//! nota por nota (`engine::afinacion`). Cada nota es una pieza en la rejilla de tonos, con la curva
//! de lo que se cantó; se mueve arriba o abajo (de a semitono; Mayús: libre), doble clic la vuelve a
//! su lugar. «Corregir» lleva todas a la escala elegida con una fuerza; «Enderezar» y «Vibrato»
//! cambian las notas elegidas (o todas). «Aplicar» procesa la región (TD-PSOLA, sin cambiar el
//! largo ni los formantes) y la reemplaza por la versión afinada (Ctrl+Z la devuelve).
//! - **Tiempo por nota:** arrastrar de lado corre la nota (el primer movimiento decide si es tono o
//!   tiempo); desde su borde derecho, se alarga o se acorta. Clic derecho: cortar la nota ahí, unirla
//!   con la siguiente o volverla a su lugar.
//! - **Escuchar** toca la región con todo lo cambiado, sin aplicar.
//! - **Volumen** (dB) y **Formantes** (semitonos: el timbre sube o baja sin cambiar el tono) para
//!   las notas elegidas, o todas.
//! - **Corregir a:** la escala elegida o los acordes de la canción (cada nota va a la nota más
//!   cercana del acorde que suena en ese momento; sin acorde, a la escala). «Tonalidad de la
//!   canción» pone la escala y la tónica que mejor explican la pista de acordes.
//! - Al aplicar, las notas se guardan al lado del audio nuevo (`nucleo::afinacion_guardada`): al
//!   volver a elegir la región (otro día también) se sigue editando desde el original.
use crate::App;
use engine::afinacion::{self as af, Analisis, NotaVoz, TiempoNota};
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
    /// Lo cambiado de cada nota en el tiempo (mismo orden que `notas`).
    tiempos: Vec<TiempoNota>,
    /// De qué archivo y tramo sale `audio` (el original, aunque la región ya esté afinada).
    original: (String, u64, u64),
}

/// Qué hace el arrastre: todavía no se sabe (hasta que el mouse se mueva), tono, correr o alargar.
#[derive(Clone, Copy, PartialEq)]
enum Eje {
    Nada,
    Tono,
    Correr,
    Alargar,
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
    eje: Cell<Eje>,
    /// Cómo estaban los tiempos al empezar a arrastrar.
    tiempos0: RefCell<Vec<TiempoNota>>,
    escuchar: gtk::ToggleButton,
    escala: gtk::DropDown,
    tonica: gtk::DropDown,
    fuerza: gtk::SpinButton,
    /// Corregir a la escala (0) o a los acordes de la canción (1).
    objetivo: gtk::DropDown,
    analizando: Cell<Option<(usize, usize)>>,
    previa: Cell<Option<(usize, usize)>>,
    /// Preparando el audio de «Escuchar» (todavía no llegó al motor).
    preparando: Cell<bool>,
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
        let de_la_cancion = gtk::Button::with_label("Tonalidad de la canción");
        de_la_cancion.add_css_class("chico");
        de_la_cancion.set_tooltip_text(Some("Pone la escala y la tónica que mejor explican la pista de acordes"));
        controles.insert(&de_la_cancion, -1);
        let objetivo = gtk::DropDown::from_strings(&["Escala", "Acordes de la canción"]);
        objetivo.set_tooltip_text(Some("Acordes: cada nota va a la nota más cercana del acorde que suena en ese momento (sin acorde, a la escala)"));
        grupo("Corregir a", objetivo.upcast_ref());
        let fuerza = gtk::SpinButton::with_range(0.0, 100.0, 10.0);
        fuerza.set_value(100.0);
        fuerza.set_width_chars(3);
        grupo("Fuerza %", fuerza.upcast_ref());
        let corregir = gtk::Button::with_label("Corregir");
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
        let volumen = gtk::SpinButton::with_range(-24.0, 12.0, 1.0);
        volumen.set_digits(1);
        volumen.set_value(0.0);
        volumen.set_width_chars(4);
        volumen.set_tooltip_text(Some("Volumen de las notas elegidas (o todas), en dB"));
        grupo("Volumen dB", volumen.upcast_ref());
        let formantes = gtk::SpinButton::with_range(-12.0, 12.0, 0.5);
        formantes.set_digits(1);
        formantes.set_value(0.0);
        formantes.set_width_chars(4);
        formantes.set_tooltip_text(Some("Formantes de las notas elegidas (o todas), en semitonos: más arriba, voz más chica o brillante; más abajo, más grande u oscura. El tono no cambia"));
        grupo("Formantes", formantes.upcast_ref());
        let restablecer = gtk::Button::with_label("Restablecer");
        restablecer.add_css_class("chico");
        controles.insert(&restablecer, -1);
        let escuchar = gtk::ToggleButton::with_label("▶ Escuchar");
        escuchar.add_css_class("chico");
        escuchar.set_tooltip_text(Some("Toca la región con todo lo cambiado, sin aplicar"));
        controles.insert(&escuchar, -1);
        let aplicar = gtk::Button::with_label("Aplicar a la región");
        aplicar.add_css_class("suggested-action");
        aplicar.add_css_class("chico");
        controles.insert(&aplicar, -1);
        raiz.append(&controles);
        let area = gtk::DrawingArea::new();
        area.set_vexpand(true);
        area.set_hexpand(true);
        raiz.append(&area);
        let a = Rc::new(Self { raiz, area, titulo, datos: RefCell::new(None), elegidas: RefCell::new(vec![]), arrastre: Cell::new(None), eje: Cell::new(Eje::Nada), tiempos0: RefCell::new(vec![]), escuchar: escuchar.clone(), escala, tonica, fuerza, objetivo: objetivo.clone(), analizando: Cell::new(None), previa: Cell::new(None), preparando: Cell::new(false), e: e.clone() });
        {
            let w = Rc::downgrade(&a);
            corregir.connect_clicked(move |_| {
                if let Some(a) = w.upgrade() {
                    a.corregir();
                }
            });
        }
        {
            let w = Rc::downgrade(&a);
            de_la_cancion.connect_clicked(move |_| {
                let Some(a) = w.upgrade() else { return };
                let nombres: Vec<String> = a.e.acordes.borrow().iter().map(|c| c.nombre.clone()).collect();
                if nombres.is_empty() {
                    a.titulo.set_text("AFINACIÓN · la canción no tiene acordes: agrégalos en el carril de acordes para saber su tonalidad");
                    return;
                }
                let (t, menor) = nucleo::asistente::tonalidad(&nombres);
                // En menor, la tónica es la relativa (seis grados arriba de la mayor).
                let (tonica, esc) = if menor { ((t + 9) % 12, 2) } else { (t, 1) };
                a.tonica.set_selected(tonica);
                a.escala.set_selected(esc);
                a.titulo.set_text(&format!("AFINACIÓN · tonalidad de la canción: {}", nucleo::asistente::nombre_tonalidad(t, menor)));
            });
        }
        for (spin, volumen_o_formantes) in [(volumen.clone(), true), (formantes.clone(), false)] {
            let w = Rc::downgrade(&a);
            spin.connect_value_changed(move |s| {
                let Some(a) = w.upgrade() else { return };
                let elegidas = a.elegidas.borrow().clone();
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    for (i, n) in d.notas.iter_mut().enumerate() {
                        if elegidas.is_empty() || elegidas.contains(&i) {
                            if volumen_o_formantes { n.ganancia = s.value() as f32 } else { n.formante = s.value() as f32 }
                        }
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
                    d.tiempos = vec![TiempoNota::default(); d.notas.len()];
                }
                a.area.queue_draw();
            });
        }
        {
            let w = Rc::downgrade(&a);
            escuchar.connect_toggled(move |b| {
                if let Some(a) = w.upgrade() {
                    a.escuchar(b.is_active());
                }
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

    /// Clases (0 = do … 11 = si) del acorde de la pista de acordes que suena en el medio de cada
    /// nota (`None`: sin acorde ahí), según dónde está la región en la canción.
    fn clases_de_acordes(&self) -> Vec<Option<Vec<u8>>> {
        let d = self.datos.borrow();
        let Some(d) = d.as_ref() else { return vec![] };
        let Some(inicio) = self.e.pistas.borrow().get(d.region.0).and_then(|p| p.clips.get(d.region.1)).map(|c| c.start as f64 / self.sr() as f64) else { return vec![] };
        let acordes = self.e.acordes.borrow();
        (0..d.notas.len())
            .map(|i| {
                let (a, b) = Self::tramo_nota(d, i);
                let t = inicio + (a + b) as f64 / 2.0;
                let acorde = acordes.iter().find(|c| t >= c.inicio && t < c.fin)?;
                let mut clases: Vec<u8> = nucleo::acordes::notas(&acorde.nombre)?.iter().map(|n| n % 12).collect();
                clases.dedup();
                Some(clases)
            })
            .collect()
    }

    /// Lleva todas las notas a la escala o a los acordes de la canción, con la fuerza elegida.
    /// Devuelve cuántas notas fueron a un acorde.
    fn corregir(&self) -> usize {
        let (t, esc, f) = (self.tonica.selected() as usize, self.escala.selected() as usize, self.fuerza.value() as f32 / 100.0);
        let con_acordes = self.objetivo.selected() == 1;
        let acordes = self.clases_de_acordes();
        if con_acordes && acordes.iter().all(|c| c.is_none()) {
            self.titulo.set_text("AFINACIÓN · no hay acordes en la pista de acordes debajo de esta región: se corrigió a la escala");
        }
        let mut con_acorde = 0;
        if let Some(d) = self.datos.borrow_mut().as_mut() {
            for (i, n) in d.notas.iter_mut().enumerate() {
                let destino = match acordes.get(i).and_then(|c| c.as_ref()).filter(|_| con_acordes) {
                    Some(clases) => {
                        con_acorde += 1;
                        af::a_las_clases(n.centro, clases)
                    }
                    None => af::a_la_escala(n.centro, t, esc),
                };
                n.mover = (destino - n.centro) * f;
            }
        }
        self.area.queue_draw();
        con_acorde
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

    /// Desde y hasta (segundos) donde queda la nota `i`, con lo corrido y alargado.
    fn tramo_nota(d: &Datos, i: usize) -> (f32, f32) {
        let n = &d.notas[i];
        let t = d.tiempos.get(i).copied().unwrap_or_default();
        let p = d.analisis.paso_s;
        let a = (n.inicio as i64 + t.correr as i64).max(0) as f32 * p;
        let b = a + ((n.fin - n.inicio) as i64 + t.alargar as i64).max(2) as f32 * p;
        (a, b)
    }

    /// La nota bajo (x, y) y si está sobre su borde derecho.
    fn nota_borde(&self, x: f64, y: f64) -> Option<(usize, bool)> {
        let (lo, hi, largo) = self.rango()?;
        let d = self.datos.borrow();
        let d = d.as_ref()?;
        let fila = (self.area.height() as f64 - 8.0) / (hi - lo).max(1.0) as f64;
        (0..d.notas.len()).find_map(|i| {
            let (a, b) = Self::tramo_nota(d, i);
            let (x0, x1) = (self.x_de(a, largo), self.x_de(b, largo));
            let yc = self.y_de(d.notas[i].destino(), lo, hi);
            (x >= x0 && x <= x1 + 3.0 && (y - yc).abs() <= fila.max(8.0) * 0.6).then_some((i, x > x1 - 6.0))
        })
    }

    fn nota_en(&self, x: f64, y: f64) -> Option<usize> {
        self.nota_borde(x, y).map(|n| n.0)
    }

    /// El tramo del análisis bajo la x.
    fn tramo_en(&self, x: f64) -> Option<usize> {
        let (_, _, largo) = self.rango()?;
        let d = self.datos.borrow();
        let p = d.as_ref()?.analisis.paso_s;
        let t = (x - TECLADO) / (self.area.width() as f64 - TECLADO - 6.0) * largo as f64;
        Some((t / p as f64).max(0.0) as usize)
    }

    /// Toca la región con lo cambiado, sin aplicar (por el canal de escucha del motor).
    fn escuchar(self: &Rc<Self>, si: bool) {
        let Some(m) = self.e.motor.as_ref().map(|m| m.motor.clone()) else { return };
        if !si {
            m.preview.store(None);
            return;
        }
        let Some((audio, analisis, notas, tiempos)) = self.datos.borrow().as_ref().map(|d| (d.audio.clone(), Analisis { paso_s: d.analisis.paso_s, tono: d.analisis.tono.clone(), energia: d.analisis.energia.clone() }, d.notas.clone(), d.tiempos.clone())) else {
            self.escuchar.set_active(false);
            return;
        };
        let sr = self.sr();
        self.titulo.set_text("AFINACIÓN · preparando para escuchar…");
        self.preparando.set(true);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(af::aplicar_con_tiempo(&audio, sr, &analisis, &notas, &tiempos));
        });
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(60), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            match rx.try_recv() {
                Ok(audio) => {
                    a.preparando.set(false);
                    if a.escuchar.is_active() {
                        m.preview_pos.store(0, Relaxed);
                        m.preview_loop.store(false, Relaxed);
                        m.preview.store(Some(Arc::new(audio)));
                        a.titulo.set_text("AFINACIÓN · escuchando lo cambiado (sin aplicar)");
                    }
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(_) => {
                    a.preparando.set(false);
                    glib::ControlFlow::Break
                }
            }
        });
    }

    /// Clic derecho en una nota: cortarla ahí, unirla con la siguiente, volverla a su lugar.
    fn menu_nota(self: &Rc<Self>, i: usize, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let en = self.tramo_en(x).unwrap_or(0);
        let hacer = |f: Box<dyn Fn(&mut Datos) -> bool>| {
            let w = Rc::downgrade(self);
            move || {
                let Some(a) = w.upgrade() else { return };
                let hecho = a.datos.borrow_mut().as_mut().is_some_and(|d| f(d));
                if hecho {
                    a.elegidas.borrow_mut().clear();
                }
                a.area.queue_draw();
            }
        };
        let items = vec![
            Item::Titulo("NOTA".into()),
            opcion("edit-cut-symbolic", "Cortar la nota aquí", "", hacer(Box::new(move |d| {
                let t = d.tiempos.get(i).copied().unwrap_or_default();
                // Se corta en el lugar original de la nota (el clic se ve corrido si se movió).
                let en = (en as i64 - t.correr as i64).max(0) as usize;
                let hecho = af::cortar(&d.analisis, &mut d.notas, i, en);
                if hecho {
                    d.tiempos.insert(i + 1, TiempoNota { correr: t.correr, alargar: 0 });
                }
                hecho
            }))),
            opcion("object-merge-symbolic", "Unir con la siguiente", "", hacer(Box::new(move |d| {
                let hecho = af::unir(&d.analisis, &mut d.notas, i);
                if hecho && i + 1 < d.tiempos.len() {
                    d.tiempos.remove(i + 1);
                }
                hecho
            }))),
            opcion("edit-undo-symbolic", "Volver a su lugar (tono, tiempo, volumen y formantes)", "", hacer(Box::new(move |d| {
                if let Some(n) = d.notas.get_mut(i) {
                    n.mover = 0.0;
                    n.ganancia = 0.0;
                    n.formante = 0.0;
                }
                if let Some(t) = d.tiempos.get_mut(i) {
                    *t = TiempoNota::default();
                }
                true
            }))),
        ];
        mostrar(&self.area, x, y, items);
    }

    /// Analiza la región elegida si cambió (en otro hilo).
    pub fn tick(self: &Rc<Self>) {
        let r = self.e.region.get().filter(|&(k, j)| self.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).is_some_and(|c| c.buf().is_some()));
        // «Escuchar» se apaga solo cuando termina o cuando se detuvo con el transporte.
        if self.escuchar.is_active() && !self.preparando.get() {
            let sigue = self.e.motor.as_ref().is_some_and(|m| m.motor.preview.load().as_ref().is_some_and(|p| (m.motor.preview_pos.load(Relaxed) as usize) < p.len()));
            if !sigue {
                self.escuchar.set_active(false);
            }
        }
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
        let mut audio = b.frames[a0..z].to_vec();
        let sr = self.sr();
        // ¿Ya se afinó antes? Entonces se sigue desde el original, con las notas como quedaron.
        let dir = self.e.dir.borrow().clone();
        let guardado = dir.as_deref().and_then(|d| nucleo::afinacion_guardada::cargar(d, &b.file));
        let mut original = (b.file.clone(), c.offset, c.len);
        self.titulo.set_text(if guardado.is_some() { "AFINACIÓN · abriendo la afinación guardada…" } else { "AFINACIÓN · analizando la voz…" });
        self.analizando.set(Some((k, j)));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut previas = None;
            if let (Some(g), Some(d)) = (guardado, dir)
                && let Ok(todo) = engine::decode(&d.join(&g.original), sr as u32)
            {
                let (a, z) = ((g.offset as usize).min(todo.len()), ((g.offset + g.len) as usize).min(todo.len()));
                audio = todo[a..z].to_vec();
                original = (g.original.clone(), g.offset, g.len);
                previas = Some(nucleo::afinacion_guardada::a_notas(&g.notas));
            }
            let analisis = af::analizar(&audio, sr);
            let (notas, tiempos) = previas.unwrap_or_else(|| {
                let n = af::notas(&analisis);
                let t = vec![TiempoNota::default(); n.len()];
                (n, t)
            });
            let _ = tx.send((analisis, notas, tiempos, Arc::new(audio), original));
        });
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            match rx.try_recv() {
                Ok((analisis, notas, tiempos, audio, original)) => {
                    if a.analizando.get() == Some((k, j)) {
                        let n = notas.len();
                        let nombre = a.e.pistas.borrow().get(k).map(|p| p.nombre.clone()).unwrap_or_default();
                        a.titulo.set_text(&format!("AFINACIÓN · {nombre} · {n} notas · arriba o abajo: tono (Mayús: libre) · de lado: tiempo · borde: largo · clic derecho: cortar o unir"));
                        *a.datos.borrow_mut() = Some(Datos { region: (k, j), audio, analisis, notas, tiempos, original });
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
    /// QUANTUM_PRUEBA_AFINAR: `1` sube dos semitonos todas las notas y aplica; `formantes` pone
    /// −6 dB en las notas pares y +4 semitonos de formantes en las impares, y aplica; `acordes`
    /// corrige a los acordes de la canción (sin aplicar, para la captura).
    pub fn prueba(self: &Rc<Self>) {
        let modo = std::env::var("QUANTUM_PRUEBA_AFINAR").unwrap_or_default();
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            if a.datos.borrow().is_none() {
                return glib::ControlFlow::Continue;
            }
            if modo == "acordes" {
                a.objetivo.set_selected(1);
                let n = a.corregir();
                eprintln!("prueba afinar: {n} notas corregidas al acorde que suena");
                return glib::ControlFlow::Break;
            }
            let listo = a
                .datos
                .borrow_mut()
                .as_mut()
                .map(|d| {
                    for (i, n) in d.notas.iter_mut().enumerate() {
                        match modo.as_str() {
                            "formantes" if i % 2 == 0 => n.ganancia = -6.0,
                            "formantes" => n.formante = 4.0,
                            _ => n.mover = 2.0,
                        }
                    }
                })
                .is_some();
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
        let Some((region, audio, analisis, notas, tiempos, original)) = self.datos.borrow().as_ref().map(|d| (d.region, d.audio.clone(), Analisis { paso_s: d.analisis.paso_s, tono: d.analisis.tono.clone(), energia: d.analisis.energia.clone() }, d.notas.clone(), d.tiempos.clone(), d.original.clone())) else { return };
        if !notas.iter().any(|n| n.corregida()) && !tiempos.iter().any(|t| t.cambiado()) {
            *self.e.aviso.borrow_mut() = Some("No hay cambios para aplicar".into());
            return;
        }
        let sr = self.sr();
        self.titulo.set_text("AFINACIÓN · aplicando…");
        let guardado = nucleo::afinacion_guardada::Guardado { original: original.0, offset: original.1, len: original.2, notas: nucleo::afinacion_guardada::de_notas(&notas, &tiempos) };
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(af::aplicar_con_tiempo(&audio, sr, &analisis, &notas, &tiempos));
        });
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            match rx.try_recv() {
                Ok(nuevo) => {
                    a.reemplazar(region, nuevo);
                    // Las notas quedan guardadas al lado del audio nuevo, para seguir editándolas.
                    let (k, j) = region;
                    let archivo = a.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).and_then(|c| c.buf().map(|b| b.file.clone()));
                    if let (Some(dir), Some(archivo)) = (a.e.dir.borrow().clone(), archivo)
                        && let Err(err) = nucleo::afinacion_guardada::guardar(&dir, &archivo, &guardado)
                    {
                        *a.e.aviso.borrow_mut() = Some(format!("Afinada, pero no se pudieron guardar las notas: {err}"));
                    }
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
        e.paso(false);
        if !e.reemplazar_audio(k, j, audio, "afinada") {
            return;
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
                    // Desde el borde derecho, alargar; si no, lo decide el primer movimiento.
                    let borde = a.nota_borde(x, y).is_some_and(|n| n.1);
                    a.eje.set(if borde { Eje::Alargar } else { Eje::Nada });
                    *a.tiempos0.borrow_mut() = a.datos.borrow().as_ref().map_or_else(Vec::new, |d| d.tiempos.clone());
                }
                None => a.elegidas.borrow_mut().clear(),
            }
            a.area.queue_draw();
        });
        let w = Rc::downgrade(a);
        gesto.connect_drag_update(move |g, dx, dy| {
            let Some(a) = w.upgrade() else { return };
            let Some((i, m0)) = a.arrastre.get() else { return };
            let Some((lo, hi, largo)) = a.rango() else { return };
            if a.eje.get() == Eje::Nada {
                if dx.abs().max(dy.abs()) < 4.0 {
                    return;
                }
                a.eje.set(if dx.abs() > dy.abs() { Eje::Correr } else { Eje::Tono });
            }
            // Tiempo: los tramos del análisis que entran en dx.
            if matches!(a.eje.get(), Eje::Correr | Eje::Alargar) {
                let ancho = (a.area.width() as f64 - TECLADO - 6.0).max(1.0);
                let elegidas = a.elegidas.borrow().clone();
                let t0 = a.tiempos0.borrow().clone();
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    let tramos = (dx / ancho * largo as f64 / d.analisis.paso_s as f64).round() as i32;
                    let todas = if elegidas.contains(&i) { elegidas } else { vec![i] };
                    for k in todas {
                        let base = t0.get(k).copied().unwrap_or_default();
                        let largo_n = d.notas.get(k).map_or(0, |n| (n.fin - n.inicio) as i32);
                        if let Some(t) = d.tiempos.get_mut(k) {
                            match a.eje.get() {
                                Eje::Correr => t.correr = base.correr + tramos,
                                _ => t.alargar = (base.alargar + tramos).max(4 - largo_n),
                            }
                        }
                    }
                }
                a.area.queue_draw();
                return;
            }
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
                a.eje.set(Eje::Nada);
            }
        });
        a.area.add_controller(gesto);
        let doble = gtk::GestureClick::new();
        doble.set_button(0);
        let w = Rc::downgrade(a);
        doble.connect_pressed(move |g, n, x, y| {
            let Some(a) = w.upgrade() else { return };
            if g.current_button() == 3 {
                if let Some(i) = a.nota_en(x, y) {
                    a.menu_nota(i, x, y);
                }
                return;
            }
            if n == 2
                && let Some(i) = a.nota_en(x, y)
                && let Some(d) = a.datos.borrow_mut().as_mut()
            {
                d.notas[i].mover = 0.0;
                if let Some(t) = d.tiempos.get_mut(i) {
                    *t = TiempoNota::default();
                }
                a.area.queue_draw();
            }
        });
        a.area.add_controller(doble);
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        cr.set_source_rgb(0.095, 0.1, 0.118);
        let _ = cr.paint();
        let Some((lo, hi, largo)) = self.rango() else {
            cr.set_source_rgba(0.62, 0.62, 0.62, 1.0);
            cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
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
        cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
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
            let (xo0, xo1) = (self.x_de(n.inicio as f32 * d.analisis.paso_s, largo), self.x_de(n.fin as f32 * d.analisis.paso_s, largo));
            let (ta, tb) = Self::tramo_nota(d, i);
            let (x0, x1) = (self.x_de(ta, largo), self.x_de(tb, largo));
            let movida_t = d.tiempos.get(i).is_some_and(|t| t.cambiado());
            if n.mover.abs() > 1e-3 || movida_t {
                let (x0, x1) = (xo0, xo1);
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
            let (r, g, b) = if n.corregida() || movida_t { (0.95, 0.66, 0.32) } else { (0.42, 0.62, 0.95) };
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
            // Lo cambiado, arriba de la nota: tono siempre que esté elegida; volumen y formantes
            // siempre que no estén en cero (así se ve qué notas los tienen).
            let mut partes = vec![];
            if elegida && n.mover.abs() > 1e-3 {
                partes.push(format!("{:+.2}", n.mover));
            }
            if n.ganancia.abs() > 0.05 {
                partes.push(format!("{:+.1} dB", n.ganancia));
            }
            if n.formante.abs() > 0.05 {
                partes.push(format!("F {:+.1}", n.formante));
            }
            if !partes.is_empty() {
                let texto = partes.join(" · ");
                let cabe = cr.text_extents(&texto).is_ok_and(|t| t.width() <= ancho_n + 4.0);
                if cabe || elegida {
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    cr.move_to(x0 + 2.0, y - fila * 0.4 - 3.0);
                    let _ = cr.show_text(&texto);
                } else {
                    // Notas cortas: un punto por lo cambiado (claro: volumen; violeta: formantes).
                    let mut px = x0 + 3.0;
                    for (hay, (r, g, b)) in [(n.ganancia.abs() > 0.05, (0.9, 0.9, 0.9)), (n.formante.abs() > 0.05, (0.72, 0.55, 0.98))] {
                        if hay {
                            cr.set_source_rgb(r, g, b);
                            cr.arc(px, y - fila * 0.4 - 4.0, 2.0, 0.0, std::f64::consts::TAU);
                            let _ = cr.fill();
                            px += 5.0;
                        }
                    }
                }
            }
        }
        // Cursor de reproducción.
        if let Some(m) = &self.e.motor
            && let Some(c) = self.e.pistas.borrow().get(d.region.0).and_then(|p| p.clips.get(d.region.1))
        {
            let rel = (m.motor.pos.load(Relaxed) as f64 - c.start as f64) / self.sr() as f64;
            if rel >= 0.0 && rel <= largo as f64 {
                let x = self.x_de(rel as f32, largo);
                cr.set_source_rgb(0.97, 0.97, 0.97);
                cr.rectangle(x, 0.0, 1.5, alto);
                let _ = cr.fill();
            }
        }
    }
}
