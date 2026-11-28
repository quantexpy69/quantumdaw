//! El mixer, dibujado a mano en un solo lienzo como el arreglo: una tira por pista (color y
//! nombre, panorama, M y S, fader con su escala en dB y medidor en vivo) y el Master a la derecha.
//! Arrastrar el fader o el panorama los mueve (Mayús: fino); doble clic los vuelve a 0 dB / centro.
use crate::App;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};
use std::{
    cell::RefCell,
    f64::consts::PI,
    rc::Rc,
    sync::atomic::Ordering::Relaxed,
};

const ANCHO: f64 = 92.0;
const MASTER: f64 = 110.0;
/// Ancho de cada tira VCA (entre las pistas y el Master).
const ANCHO_VCA: f64 = 74.0;

/// Qué se arrastra: la tira (`None` = master), si es el fader o el panorama, y el valor inicial.
struct Arrastre {
    tira: Option<usize>,
    fader: bool,
    inicial: f32,
    /// Si es el fader de un VCA (índice).
    vca: Option<usize>,
    /// Si es el nivel de un envío (índice): se arrastra de lado.
    envio: Option<usize>,
}

pub struct Mixer {
    pub raiz: gtk::Box,
    pub area: gtk::DrawingArea,
    hadj: gtk::Adjustment,
    /// Nivel del medidor de cada tira (lineal, con caída) y del master.
    arrastre: RefCell<Option<Arrastre>>,
    e: Rc<App>,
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

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64, negrita: bool, centrado: bool) {
    cr.select_font_face("Noto Sans", cairo::FontSlant::Normal, if negrita { cairo::FontWeight::Bold } else { cairo::FontWeight::Normal });
    cr.set_font_size(tam);
    let x = if centrado { x - cr.text_extents(t).map_or(0.0, |e| e.width() / 2.0) } else { x };
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

fn db_txt(gain: f32) -> String {
    if gain <= 1e-6 { "−∞".into() } else { format!("{:+.1}", 20.0 * gain.log10()) }
}

/// Las ranuras de efectos (inserts) de cada tira: desde dónde y alto de cada una.
const INSERTS: f64 = 84.0;
const RANURA: f64 = 16.0;

/// Texto de ruteo de la pista `k`: salida y envíos («→ Bus 1 · 2 env.»).
fn ruteo_de(pistas: &[nucleo::pista::Pista], k: usize) -> String {
    let p = &pistas[k];
    let mut salida = match p.salida.and_then(|s| pistas.get(s)) {
        Some(b) => b.nombre.clone(),
        None => "Master".into(),
    };
    if salida.chars().count() > 9 {
        salida = salida.chars().take(8).collect::<String>() + "…";
    }
    let flecha = if p.bus { "BUS ·" } else { "Sale:" };
    if p.envios.is_empty() { format!("{flecha} {salida}") } else { format!("{flecha} {salida} · {}", p.envios.len()) }
}

/// Alto máximo del fader (y su vúmetro): al agrandar el mixer, el lugar que sobra va a más ranuras
/// de inserts y a los envíos, como en una consola, en vez de estirar el fader.
const FADER_MAX: f64 = 230.0;
/// Hasta cuántos inserts y envíos se muestran por tira.
const MAX_INSERTS: usize = 10;
const MAX_ENVIOS: usize = 10;

/// Cuántas ranuras de inserts y de envíos caben en una tira de alto `h`.
fn ranuras(h: f64) -> (usize, usize) {
    if compacto(h) {
        return (0, 0);
    }
    let libre = h - 34.0 - 14.0 - FADER_MAX - INSERTS - RANURA - 4.0;
    let total = (libre / RANURA).floor().max(0.0) as usize;
    let ins = total.clamp(2, MAX_INSERTS);
    // Los envíos llevan su título («Envíos»): una ranura más.
    let env = total.saturating_sub(ins + 1).min(MAX_ENVIOS);
    (ins, env)
}

/// Desde dónde empiezan los envíos (su título) y el ruteo.
fn y_envios(h: f64) -> f64 {
    INSERTS + ranuras(h).0 as f64 * RANURA + 4.0
}
fn y_ruteo(h: f64) -> f64 {
    let (_, env) = ranuras(h);
    y_envios(h) + if env > 0 { (env + 1) as f64 * RANURA } else { 0.0 }
}

/// Envíos de la pista `k`: nombre del destino, nivel y modo (`ENVIO_PRE`, `ENVIO_APAGADO`).
fn envios_de(pistas: &[nucleo::pista::Pista], k: usize) -> Vec<(String, f32, u8)> {
    pistas[k].envios.iter().enumerate().map(|(i, &(d, nivel))| (pistas.get(d).map_or_else(|| "?".into(), |b| b.nombre.clone()), nivel, pistas[k].modo_envio(i))).collect()
}

/// Zona del fader en una tira de alto `h`: desde y hasta.
fn zona_fader(h: f64) -> (f64, f64) {
    // Aunque sobre lugar (con todas las ranuras ya a la vista), el fader no pasa de un 30 % más de
    // su alto máximo: queda abajo, del tamaño de siempre.
    if compacto(h) { (INSERTS + 14.0, h - 34.0) } else { ((y_ruteo(h) + RANURA + 14.0).max(h - 34.0 - FADER_MAX * 1.3), h - 34.0) }
}

/// Con poco alto (el mixer en el panel de abajo, muy bajo) no se muestran inserts ni ruteo: el
/// fader ocupa ese lugar (los inserts se editan igual desde el botón FX de la pista o el inspector).
fn compacto(h: f64) -> bool {
    h < 300.0
}

impl Mixer {
    pub fn new(e: Rc<App>) -> Rc<Self> {
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        let hadj = gtk::Adjustment::new(0.0, 0.0, 1.0, 20.0, 200.0, 1.0);
        let barra = gtk::Scrollbar::new(gtk::Orientation::Horizontal, Some(&hadj));
        let raiz = gtk::Box::new(gtk::Orientation::Vertical, 0);
        raiz.append(&area);
        raiz.append(&barra);
        let m = Rc::new(Self { raiz, area, hadj, arrastre: RefCell::new(None), e });
        Self::conectar(&m);
        m
    }

    /// Clic derecho en un envío: antes o después del fader, encender o apagar, quitar.
    fn menu_envio(&self, k: usize, i: usize, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        use nucleo::pista::{ENVIO_APAGADO, ENVIO_PRE};
        let (nombre, nivel, modo) = {
            let pistas = self.e.pistas.borrow();
            let Some(p) = pistas.get(k) else { return };
            let Some(&(d, g)) = p.envios.get(i) else { return };
            (pistas.get(d).map_or_else(|| "?".into(), |b| b.nombre.clone()), g, p.modo_envio(i))
        };
        let hacer = |f: Box<dyn Fn(&mut nucleo::pista::Pista)>| {
            let (e, area) = (self.e.clone(), self.area.clone());
            move || {
                e.paso(false);
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    f(p);
                }
                e.reconstruir();
                e.cambios.set(true);
                area.queue_draw();
            }
        };
        let items = vec![
            Item::Titulo(format!("Envío a «{nombre}» · {} dB", db_txt(nivel))),
            opcion("go-up-symbolic", if modo & ENVIO_PRE != 0 { "Pasar a después del fader" } else { "Pasar a antes del fader (pre)" }, "", hacer(Box::new(move |p| p.alternar_envio(i, ENVIO_PRE)))),
            opcion(if modo & ENVIO_APAGADO != 0 { "media-playback-start-symbolic" } else { "media-playback-pause-symbolic" }, if modo & ENVIO_APAGADO != 0 { "Encender el envío" } else { "Apagar el envío" }, "", hacer(Box::new(move |p| p.alternar_envio(i, ENVIO_APAGADO)))),
            opcion("view-refresh-symbolic", "Nivel a 0 dB", "", hacer(Box::new(move |p| {
                if let Some(e) = p.envios.get_mut(i) {
                    e.1 = 1.0;
                }
            }))),
            Item::Separador,
            opcion("user-trash-symbolic", "Quitar el envío", "", hacer(Box::new(move |p| p.quitar_envio(i)))),
        ];
        mostrar(&self.area, x, y, items);
    }

    fn conectar(m: &Rc<Self>) {
        let w = Rc::downgrade(m);
        m.area.set_draw_func(move |_, cr, a, h| {
            if let Some(m) = w.upgrade() {
                m.dibujar(cr, a as f64, h as f64);
            }
        });
        let w = Rc::downgrade(m);
        m.hadj.connect_value_changed(move |_| {
            if let Some(m) = w.upgrade() {
                m.area.queue_draw();
            }
        });
        let w = Rc::downgrade(m);
        m.area.connect_resize(move |_, _, _| {
            if let Some(m) = w.upgrade() {
                m.actualizar_rango();
            }
        });
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let w = Rc::downgrade(m);
        rueda.connect_scroll(move |_, dx, dy| {
            if let Some(m) = w.upgrade() {
                m.hadj.set_value(m.hadj.value() + (if dx != 0.0 { dx } else { dy }) * 40.0);
            }
            glib::Propagation::Stop
        });
        m.area.add_controller(rueda);
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(m);
        gesto.connect_drag_begin(move |_, x, y| {
            if let Some(m) = w.upgrade() {
                m.presionar(x, y);
            }
        });
        let w = Rc::downgrade(m);
        gesto.connect_drag_update(move |g, dx, dy| {
            let Some(m) = w.upgrade() else { return };
            let fino = g.current_event_state().contains(gdk::ModifierType::SHIFT_MASK);
            m.arrastrar(dx, dy, fino);
        });
        let w = Rc::downgrade(m);
        gesto.connect_drag_end(move |_, _, _| {
            if let Some(m) = w.upgrade() {
                m.arrastre.borrow_mut().take();
            }
        });
        m.area.add_controller(gesto);
        // Doble clic: fader a 0 dB o panorama al centro.
        let doble = gtk::GestureClick::new();
        let w = Rc::downgrade(m);
        doble.connect_pressed(move |_, n, x, y| {
            let Some(m) = w.upgrade() else { return };
            if n != 2 {
                return;
            }
            // Doble clic en el fader de un VCA: a 0 dB.
            if let Some(i) = m.vca_en(x) {
                if y > zona_fader(m.area.height() as f64).0 - 8.0 {
                    if let Some(v) = m.e.vcas.borrow_mut().get_mut(i) {
                        v.ganancia = 1.0;
                    }
                    m.e.aplicar_vcas();
                    m.area.queue_draw();
                }
                return;
            }
            let Some((tira, zona)) = m.tira_en(x, y) else { return };
            // Doble clic en el nombre: cambiarlo.
            if y < 28.0 && tira.is_some() {
                let _ = m.area.activate_action("app.renombrar", None);
                return;
            }
            let Some(params) = m.params(tira) else { return };
            match zona {
                Zona::Fader => params.gain.set(1.0),
                Zona::Pan => params.pan.set(0.0),
                _ => return,
            }
            m.e.cambios.set(true);
            m.area.queue_draw();
        });
        m.area.add_controller(doble);
        // Clic derecho en el fader o el panorama: asignarle una perilla del teclado MIDI.
        let derecho = gtk::GestureClick::new();
        derecho.set_button(3);
        let w = Rc::downgrade(m);
        derecho.connect_pressed(move |_, _, x, y| {
            let Some(m) = w.upgrade() else { return };
            let Some((tira, zona)) = m.tira_en(x, y) else { return };
            let i = tira.map_or(-1, |k| k as i32);
            let destino = match zona {
                Zona::Fader => format!("vol:{i}"),
                Zona::Pan => format!("pan:{i}"),
                Zona::Inserts => {
                    let cadena = tira.map_or(crate::efectos_ui::Cadena::Master, crate::efectos_ui::Cadena::Pista);
                    crate::rack::menu_insert(&m.e, &m.area, x, y, cadena, ((y - INSERTS) / RANURA) as usize);
                    return;
                }
                Zona::Envio(e_i) => {
                    let Some(k) = tira else { return };
                    m.menu_envio(k, e_i, x, y);
                    return;
                }
                _ => {
                    // Resto de la tira de una pista o bus: su menú (eliminar, duplicar).
                    let Some(k) = tira else { return };
                    let nombre = m.e.pistas.borrow().get(k).map(|p| p.nombre.clone()).unwrap_or_default();
                    m.e.elegida.set(Some(k));
                    let (a1, a2) = (m.area.clone(), m.area.clone());
                    crate::menu::mostrar(&m.area, x, y, vec![
                        crate::menu::Item::Titulo(nombre.to_uppercase()),
                        crate::menu::opcion("edit-copy-symbolic", "Duplicar", "", move || {
                            let _ = a1.activate_action("app.duplicar", None);
                        }),
                        crate::menu::Item::Separador,
                        crate::menu::opcion("user-trash-symbolic", "Eliminar pista", "", move || {
                            let _ = a2.activate_action("app.eliminar", None);
                        }),
                    ]);
                    m.area.queue_draw();
                    return;
                }
            };
            crate::rack::menu_control(&m.e, &m.area, x, y, &destino);
        });
        m.area.add_controller(derecho);
    }

    /// Los parámetros de una tira (`None` = master).
    fn params(&self, tira: Option<usize>) -> Option<Arc<engine::Params>> {
        match tira {
            Some(k) => self.e.pistas.borrow().get(k).map(|p| p.params.clone()),
            None => None,
        }
    }

    fn ancho_vcas(&self) -> f64 {
        self.e.vcas.borrow().len() as f64 * ANCHO_VCA
    }

    /// El VCA bajo la x (sus tiras van a la izquierda del Master).
    fn vca_en(&self, x: f64) -> Option<usize> {
        let ancho = self.area.width() as f64;
        let inicio = ancho - MASTER - self.ancho_vcas();
        (x >= inicio && x < ancho - MASTER).then(|| ((x - inicio) / ANCHO_VCA) as usize)
    }

    /// Tira de un VCA: nombre, cuántas pistas controla, M y el fader (sin medidor: no lleva audio).
    fn tira_vca(&self, cr: &cairo::Context, x0: f64, w: f64, h: f64, v: &nucleo::pista::Vca, n: usize) {
        let (r, g, b) = (((v.color >> 16) & 255) as f64 / 255.0, ((v.color >> 8) & 255) as f64 / 255.0, (v.color & 255) as f64 / 255.0);
        cr.set_source_rgba(r, g, b, 0.07);
        cr.rectangle(x0, 0.0, w, h);
        let _ = cr.fill();
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
        cr.rectangle(x0 + w - 2.0, 0.0, 1.0, h);
        let _ = cr.fill();
        cr.set_source_rgb(r, g, b);
        cr.rectangle(x0, 0.0, w - 1.0, 4.0);
        let _ = cr.fill();
        let mut nombre = v.nombre.clone();
        if nombre.chars().count() > 9 {
            nombre = nombre.chars().take(8).collect::<String>() + "…";
        }
        cr.set_source_rgb(0.9, 0.92, 0.95);
        texto(cr, x0 + w / 2.0, 20.0, &nombre, 10.5, true, true);
        cr.set_source_rgba(0.6, 0.64, 0.7, 1.0);
        texto(cr, x0 + w / 2.0, 38.0, &format!("{n} pista{}", if n == 1 { "" } else { "s" }), 8.5, false, true);
        redondeado(cr, x0 + 10.0, 54.0, w - 20.0, 22.0, 6.0);
        if v.mute {
            cr.set_source_rgb(0.85, 0.64, 0.23);
        } else {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
        }
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, if v.mute { 1.0 } else { 0.8 });
        texto(cr, x0 + w / 2.0, 69.0, "M", 10.0, true, true);
        let (f0, f1) = zona_fader(h);
        let pos_y = |pos: f64| f1 - pos * (f1 - f0);
        let fx = x0 + w / 2.0 - 2.0;
        cr.set_source_rgba(0.55, 0.58, 0.64, 1.0);
        for db in [6.0f32, 0.0, -6.0, -12.0, -24.0, -48.0] {
            let y = pos_y(engine::fader_pos(10f32.powf(db / 20.0)) as f64);
            cr.rectangle(fx - 8.0, y, 5.0, 1.0);
            let _ = cr.fill();
            texto(cr, x0 + 4.0, y + 3.0, &format!("{}", db as i32), 8.5, false, false);
        }
        redondeado(cr, fx, f0 - 2.0, 4.0, f1 - f0 + 4.0, 2.0);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.7);
        let _ = cr.fill();
        tapa_fader(cr, fx + 2.0, pos_y(engine::fader_pos(v.ganancia) as f64));
        cr.set_source_rgb(0.9, 0.92, 0.95);
        texto(cr, x0 + w / 2.0, h - 14.0, &format!("{} dB", db_txt(v.ganancia)), 10.0, true, true);
        cr.set_source_rgba(0.6, 0.64, 0.7, 1.0);
        texto(cr, x0 + w / 2.0, h - 2.0, "VCA", 7.5, true, true);
    }

    pub fn actualizar_rango(&self) {
        let n = self.e.pistas.borrow().len() as f64;
        let vista = (self.area.width() as f64 - MASTER - self.ancho_vcas()).max(1.0);
        let total = (n * ANCHO).max(vista);
        self.hadj.configure(self.hadj.value().min(total - vista), 0.0, total, 20.0, vista * 0.9, vista);
        self.area.queue_draw();
    }

    /// La tira y la zona bajo (x, y).
    pub fn tira_en(&self, x: f64, y: f64) -> Option<(Option<usize>, Zona)> {
        let ancho = self.area.width() as f64;
        let h = self.area.height() as f64;
        if x < ancho - MASTER && x >= ancho - MASTER - self.ancho_vcas() {
            return None;
        }
        let (tira, x0, w) = if x >= ancho - MASTER {
            (None, ancho - MASTER, MASTER)
        } else {
            let k = ((x + self.hadj.value()) / ANCHO).floor() as usize;
            if k >= self.e.pistas.borrow().len() {
                return None;
            }
            (Some(k), k as f64 * ANCHO - self.hadj.value(), ANCHO)
        };
        let (f0, f1) = zona_fader(h);
        let zona = if (28.0..=48.0).contains(&y) {
            Zona::Pan
        } else if (54.0..=76.0).contains(&y) && tira.is_some() {
            let tercio = (w - 20.0) / 3.0;
            if x < x0 + 10.0 + tercio { Zona::Monitor } else if x < x0 + 10.0 + 2.0 * tercio { Zona::Mute } else { Zona::Solo }
        } else if !compacto(h) && y >= INSERTS && y < INSERTS + ranuras(h).0 as f64 * RANURA {
            Zona::Inserts
        } else if let Some(i) = tira.filter(|_| !compacto(h)).and_then(|k| {
            let n = self.e.pistas.borrow().get(k).map_or(0, |p| p.envios.len());
            let fila = ((y - y_envios(h)) / RANURA).floor() as i64 - 1;
            (y >= y_envios(h) && fila >= 0 && (fila as usize) < n.min(ranuras(h).1)).then_some(fila as usize)
        }) {
            Zona::Envio(i)
        } else if !compacto(h) && y >= y_envios(h) && y < y_ruteo(h) + RANURA + 2.0 && tira.is_some() {
            // Envíos y ruteo: se editan en los ajustes de la pista.
            Zona::Ruteo
        } else if y >= f0 - 8.0 && y <= f1 + 8.0 {
            Zona::Fader
        } else {
            Zona::Nada
        };
        Some((tira, zona))
    }

    fn presionar(&self, x: f64, y: f64) {
        if let Some(i) = self.vca_en(x) {
            let h = self.area.height() as f64;
            let (f0, f1) = zona_fader(h);
            if (54.0..=76.0).contains(&y) {
                if let Some(v) = self.e.vcas.borrow_mut().get_mut(i) {
                    v.mute = !v.mute;
                }
                self.e.aplicar_vcas();
                self.e.cambios.set(true);
            } else if y >= f0 - 8.0 && y <= f1 + 8.0 {
                let g = self.e.vcas.borrow().get(i).map_or(1.0, |v| v.ganancia);
                *self.arrastre.borrow_mut() = Some(Arrastre { tira: None, fader: true, inicial: engine::fader_pos(g), vca: Some(i), envio: None });
            }
            self.area.queue_draw();
            return;
        }
        let Some((tira, zona)) = self.tira_en(x, y) else { return };
        if let Some(k) = tira {
            self.e.elegida.set(Some(k));
        }
        let params = match tira {
            Some(_) => self.params(tira),
            None => None,
        };
        let master = self.e.motor.as_ref().map(|m| m.motor.clone());
        let (gain, pan) = match (&params, &master) {
            (Some(p), _) => (p.gain.get(), p.pan.get()),
            (None, Some(m)) => (m.master.gain.get(), m.master.pan.get()),
            _ => return,
        };
        match zona {
            Zona::Fader => *self.arrastre.borrow_mut() = Some(Arrastre { tira, fader: true, inicial: engine::fader_pos(gain), vca: None, envio: None }),
            Zona::Pan => *self.arrastre.borrow_mut() = Some(Arrastre { tira, fader: false, inicial: pan, vca: None, envio: None }),
            Zona::Envio(i) => {
                let nivel = tira.and_then(|k| self.e.pistas.borrow().get(k).and_then(|p| p.envios.get(i).map(|e| e.1))).unwrap_or(0.0);
                self.e.paso(false);
                *self.arrastre.borrow_mut() = Some(Arrastre { tira, fader: false, inicial: engine::fader_pos(nivel), vca: None, envio: Some(i) });
            }
            Zona::Inserts => {
                // Un efecto: se edita aquí con barritas; un lugar libre (o «+N más»): la vista de
                // efectos para agregar.
                let cadena = tira.map_or(crate::efectos_ui::Cadena::Master, crate::efectos_ui::Cadena::Pista);
                let n = match tira {
                    Some(k) => self.e.pistas.borrow().get(k).map_or(0, |p| p.fx.len()),
                    None => self.e.motor.as_ref().map_or(0, |m| m.motor.master_fx.load().len()),
                };
                let ranura = ((y - INSERTS) / RANURA) as usize;
                let r = ranuras(self.area.height() as f64).0;
                self.area.queue_draw();
                if ranura < n && !(ranura == r - 1 && n > r) {
                    crate::rack::editor_rapido(&self.e, &self.area, x, y, cadena, ranura);
                } else {
                    let _ = self.area.activate_action(if tira.is_some() { "app.abrir-efectos" } else { "app.abrir-efectos-master" }, None);
                }
                return;
            }
            Zona::Ruteo => {
                if let Some(k) = tira {
                    self.area.queue_draw();
                    crate::inspector::abrir(&self.e, k, &self.area, x, y);
                    return;
                }
            }
            Zona::Monitor | Zona::Mute | Zona::Solo => {
                if let Some(p) = &params {
                    let de = |p| bandera(p, &zona);
                    let nuevo = !de(p).load(Relaxed);
                    // En un grupo, todas sus pistas.
                    let todas = tira.map_or(vec![], |k| self.e.grupo_de(k));
                    if todas.is_empty() {
                        de(p).store(nuevo, Relaxed);
                    }
                    let pistas = self.e.pistas.borrow();
                    for i in todas {
                        if let Some(q) = pistas.get(i) {
                            de(&q.params).store(nuevo, Relaxed);
                        }
                    }
                    self.e.cambios.set(true);
                }
            }
            Zona::Nada => {}
        }
        self.area.queue_draw();
    }

    fn arrastrar(&self, dx: f64, dy: f64, fino: bool) {
        let ar = self.arrastre.borrow();
        let Some(a) = ar.as_ref() else { return };
        let h = self.area.height() as f64;
        if let Some(i) = a.vca {
            let (f0, f1) = zona_fader(h);
            let pos = (a.inicial as f64 - dy / (f1 - f0) * if fino { 0.2 } else { 1.0 }).clamp(0.0, 1.0) as f32;
            if let Some(v) = self.e.vcas.borrow_mut().get_mut(i) {
                v.ganancia = engine::fader_gain(pos);
            }
            self.e.aplicar_vcas();
            self.e.cambios.set(true);
            self.area.queue_draw();
            return;
        }
        // Nivel de un envío: de lado, en la escala del fader (el motor lo toma al rehacer el grafo).
        if let (Some(i), Some(k)) = (a.envio, a.tira) {
            let pos = (a.inicial as f64 + dx / (ANCHO - 16.0) * if fino { 0.2 } else { 1.0 }).clamp(0.0, 1.0) as f32;
            if let Some(e) = self.e.pistas.borrow_mut().get_mut(k).and_then(|p| p.envios.get_mut(i)) {
                e.1 = engine::fader_gain(pos);
            }
            self.e.reconstruir();
            self.e.cambios.set(true);
            self.area.queue_draw();
            return;
        }
        let (f0, f1) = zona_fader(h);
        let escala = if fino { 0.2 } else { 1.0 };
        let master = self.e.motor.as_ref().map(|m| m.motor.clone());
        let (gain, pan): (&engine::AtomicF32, &engine::AtomicF32);
        let params = self.params(a.tira);
        match (&params, &master) {
            (Some(p), _) => (gain, pan) = (&p.gain, &p.pan),
            (None, Some(m)) => (gain, pan) = (&m.master.gain, &m.master.pan),
            _ => return,
        }
        if a.fader {
            let pos = (a.inicial as f64 - dy / (f1 - f0) * escala).clamp(0.0, 1.0) as f32;
            // En un grupo, las demás pistas se mueven lo mismo (en la escala del fader).
            if let Some(k) = a.tira {
                let delta = pos - engine::fader_pos(gain.get());
                let pistas = self.e.pistas.borrow();
                for i in self.e.grupo_de(k).into_iter().filter(|&i| i != k) {
                    if let Some(q) = pistas.get(i) {
                        q.params.gain.set(engine::fader_gain((engine::fader_pos(q.params.gain.get()) + delta).clamp(0.0, 1.0)));
                    }
                }
            }
            gain.set(engine::fader_gain(pos));
        } else {
            pan.set((a.inicial as f64 + dx / 70.0 * 2.0 * escala).clamp(-1.0, 1.0) as f32);
        }
        self.e.cambios.set(true);
        self.area.queue_draw();
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        cr.set_source_rgb(0.125, 0.133, 0.153);
        let _ = cr.paint();
        let pistas = self.e.pistas.borrow();
        let niveles = self.e.niveles.borrow();
        let elegida = self.e.elegida.get();
        let _ = cr.save();
        let avw = self.ancho_vcas();
        cr.rectangle(0.0, 0.0, ancho - MASTER - avw, alto);
        cr.clip();
        for (k, p) in pistas.iter().enumerate() {
            let x0 = k as f64 * ANCHO - self.hadj.value();
            if x0 + ANCHO < 0.0 || x0 > ancho - MASTER - avw {
                continue;
            }
            let c = p.color;
            let rgb = (((c >> 16) & 255) as f64 / 255.0, ((c >> 8) & 255) as f64 / 255.0, (c & 255) as f64 / 255.0);
            self.tira(cr, x0, ANCHO, alto, &format!("{}  {}", k + 1, p.nombre), rgb, &p.params, niveles.get(k).copied().unwrap_or(0.0), elegida == Some(k), true, Some(&p.fx), Some(&ruteo_de(&pistas, k)), &envios_de(&pistas, k));
            // Grupo: una franja de su color bajo el color de la pista, continua entre sus tiras.
            if let Some(g) = p.grupo.and_then(|g| self.e.grupos.borrow().get(g).map(|g| g.color)) {
                cr.set_source_rgb(((g >> 16) & 255) as f64 / 255.0, ((g >> 8) & 255) as f64 / 255.0, (g & 255) as f64 / 255.0);
                cr.rectangle(x0, 4.0, ANCHO, 4.0);
                let _ = cr.fill();
            }
        }
        let _ = cr.restore();
        // Tiras VCA, juntas a la izquierda del Master.
        {
            let vcas = self.e.vcas.borrow();
            for (i, v) in vcas.iter().enumerate() {
                let n = pistas.iter().filter(|p| p.vca == Some(i)).count();
                self.tira_vca(cr, ancho - MASTER - avw + i as f64 * ANCHO_VCA, ANCHO_VCA, alto, v, n);
            }
            if avw > 0.0 {
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
                cr.rectangle(ancho - MASTER - avw - 2.0, 0.0, 2.0, alto);
                let _ = cr.fill();
            }
        }
        // El Master: fondo propio y una divisoria clara a su izquierda (no queda flotando).
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.035);
        cr.rectangle(ancho - MASTER, 0.0, MASTER, alto);
        let _ = cr.fill();
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
        cr.rectangle(ancho - MASTER - 2.0, 0.0, 2.0, alto);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.16);
        cr.rectangle(ancho - MASTER, 0.0, 1.0, alto);
        let _ = cr.fill();
        if let Some(m) = &self.e.motor {
            self.tira(cr, ancho - MASTER, MASTER, alto, "MASTER", (0.36, 0.55, 0.95), &m.motor.master, self.e.nivel_master.get(), false, false, Some(&m.motor.master_fx.load()), None, &[]);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn tira(&self, cr: &cairo::Context, x0: f64, w: f64, h: f64, nombre: &str, (r, g, b): (f64, f64, f64), p: &engine::Params, nivel: f32, elegida: bool, con_ms: bool, fx: Option<&[Arc<engine::Fx>]>, ruteo: Option<&str>, envios: &[(String, f32, u8)]) {
        // Fondo, separador y el color arriba.
        cr.set_source_rgba(1.0, 1.0, 1.0, if elegida { 0.06 } else { 0.0 });
        cr.rectangle(x0, 0.0, w, h);
        let _ = cr.fill();
        // Separador entre canales: una ranura fina (sombra y luz), visible pero sutil.
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
        cr.rectangle(x0 + w - 2.0, 0.0, 1.0, h);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.13);
        cr.rectangle(x0 + w - 1.0, 0.0, 1.0, h);
        let _ = cr.fill();
        cr.set_source_rgb(r, g, b);
        cr.rectangle(x0, 0.0, w - 1.0, 4.0);
        let _ = cr.fill();
        let mut corto = nombre.to_string();
        if corto.chars().count() > 12 {
            corto = corto.chars().take(11).collect::<String>() + "…";
        }
        cr.set_source_rgb(0.9, 0.92, 0.95);
        texto(cr, x0 + w / 2.0, 20.0, &corto, 11.5, true, true);
        // Panorama.
        let pan = p.pan.get() as f64;
        let (px0, pw, py) = (x0 + 10.0, w - 20.0, 36.0);
        redondeado(cr, px0, py, pw, 5.0, 2.5);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
        let _ = cr.fill();
        let centro = px0 + pw / 2.0;
        let pos = centro + pan * pw / 2.0;
        cr.set_source_rgb(0.36, 0.55, 0.95);
        cr.rectangle(centro.min(pos), py, (pos - centro).abs().max(1.0), 5.0);
        let _ = cr.fill();
        cr.arc(pos, py + 2.5, 5.0, 0.0, 2.0 * PI);
        cr.set_source_rgb(0.92, 0.93, 0.96);
        let _ = cr.fill();
        let pan_txt = if pan.abs() < 0.02 { "C".to_string() } else if pan < 0.0 { format!("L{:.0}", -pan * 100.0) } else { format!("R{:.0}", pan * 100.0) };
        cr.set_source_rgba(0.6, 0.64, 0.7, 1.0);
        texto(cr, x0 + w / 2.0, 54.0, &pan_txt, 8.5, false, true);
        // M y S.
        if con_ms {
            let botones = [("I", p.monitor.load(Relaxed), (0.3, 0.72, 0.42)), ("M", p.mute.load(Relaxed), (0.85, 0.64, 0.23)), ("S", p.solo.load(Relaxed), (0.23, 0.43, 0.88))];
            for (i, (t, activo, (ar, ag, ab))) in botones.into_iter().enumerate() {
                let tercio = (w - 20.0) / 3.0;
                let bx = x0 + 10.0 + i as f64 * tercio + 1.0;
                let bw = tercio - 2.0;
                redondeado(cr, bx, 60.0, bw, 18.0, 5.0);
                if activo { cr.set_source_rgb(ar, ag, ab) } else { cr.set_source_rgba(1.0, 1.0, 1.0, 0.07) }
                let _ = cr.fill();
                cr.set_source_rgba(1.0, 1.0, 1.0, if activo { 1.0 } else { 0.75 });
                texto(cr, bx + bw / 2.0, 73.0, t, 10.0, true, true);
            }
        }
        // Inserts: las ranuras de efectos (clic: agregar o editar en el panel).
        let (n_ins, n_env) = ranuras(h);
        if let Some(fx) = fx.filter(|_| !compacto(h)) {
            for i in 0..n_ins {
                let y = INSERTS + i as f64 * RANURA;
                redondeado(cr, x0 + 8.0, y, w - 16.0, RANURA - 2.0, 3.0);
                let f = fx.get(i);
                let encendido = f.is_some_and(|f| !f.bypass.load(Relaxed));
                if encendido { cr.set_source_rgba(0.18, 0.62, 0.6, 0.55) } else { cr.set_source_rgba(0.0, 0.0, 0.0, 0.28) }
                let _ = cr.fill();
                let t = match f {
                    Some(f) => {
                        let mut n = f.nombre().to_string();
                        if n.chars().count() > 11 {
                            n = n.chars().take(10).collect::<String>() + "…";
                        }
                        n
                    }
                    None if i == fx.len() => "+".into(),
                    None => String::new(),
                };
                if i == n_ins - 1 && fx.len() > n_ins {
                    cr.set_source_rgba(0.9, 0.92, 0.95, 0.9);
                    texto(cr, x0 + w / 2.0, y + 11.0, &format!("+{} más", fx.len() - (n_ins - 1)), 8.5, false, true);
                    continue;
                }
                cr.set_source_rgba(0.9, 0.92, 0.95, if f.is_some() { 0.95 } else { 0.45 });
                texto(cr, x0 + w / 2.0, y + 11.0, &t, 8.5, false, true);
            }
        }
        // Ruteo: a dónde sale y cuántos envíos tiene (clic: salida, envíos y ajustes de la pista).
        // Envíos: destino y nivel de cada uno, con una barrita del nivel.
        if n_env > 0 && ruteo.is_some() {
            let y = y_envios(h);
            cr.set_source_rgba(0.6, 0.64, 0.7, 1.0);
            texto(cr, x0 + 10.0, y + 11.0, "Envíos", 8.5, true, false);
            for i in 0..n_env {
                let y = y + (i + 1) as f64 * RANURA;
                redondeado(cr, x0 + 8.0, y, w - 16.0, RANURA - 2.0, 3.0);
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.28);
                let _ = cr.fill();
                match envios.get(i) {
                    Some((nombre, nivel, modo)) => {
                        let apagado = modo & nucleo::pista::ENVIO_APAGADO != 0;
                        let pre = modo & nucleo::pista::ENVIO_PRE != 0;
                        let ancho_n = (w - 16.0) * engine::fader_pos(*nivel).clamp(0.0, 1.0) as f64;
                        redondeado(cr, x0 + 8.0, y, ancho_n, RANURA - 2.0, 3.0);
                        // Después del fader: violeta; antes (pre): verde agua; apagado: gris.
                        match (apagado, pre) {
                            (true, _) => cr.set_source_rgba(0.5, 0.5, 0.55, 0.25),
                            (false, true) => cr.set_source_rgba(0.18, 0.62, 0.6, 0.55),
                            _ => cr.set_source_rgba(0.55, 0.42, 0.9, 0.45),
                        }
                        let _ = cr.fill();
                        let mut n = nombre.clone();
                        if n.chars().count() > 9 {
                            n = n.chars().take(8).collect::<String>() + "…";
                        }
                        if pre {
                            n = format!("PRE {n}");
                        }
                        cr.set_source_rgba(0.9, 0.92, 0.95, if apagado { 0.4 } else { 0.95 });
                        texto(cr, x0 + w / 2.0, y + 11.0, &n, 8.5, false, true);
                    }
                    None if i == envios.len() => {
                        cr.set_source_rgba(0.9, 0.92, 0.95, 0.45);
                        texto(cr, x0 + w / 2.0, y + 11.0, "+", 8.5, false, true);
                    }
                    None => {}
                }
            }
        }
        if let Some(t) = ruteo.filter(|_| !compacto(h)) {
            let y = y_ruteo(h);
            redondeado(cr, x0 + 8.0, y, w - 16.0, RANURA - 2.0, 3.0);
            cr.set_source_rgba(0.36, 0.55, 0.95, 0.22);
            let _ = cr.fill();
            cr.set_source_rgba(0.85, 0.89, 0.97, 0.95);
            texto(cr, x0 + w / 2.0, y + 11.0, t, 8.5, false, true);
        }
        // Fader con escala y medidor.
        let (f0, f1) = zona_fader(h);
        let pos_y = |pos: f64| f1 - pos * (f1 - f0);
        let fx = x0 + w / 2.0 - 14.0;
        cr.set_source_rgba(0.55, 0.58, 0.64, 1.0);
        for db in [6.0f32, 0.0, -6.0, -12.0, -24.0, -48.0] {
            let y = pos_y(engine::fader_pos(10f32.powf(db / 20.0)) as f64);
            cr.rectangle(fx - 8.0, y, 5.0, 1.0);
            let _ = cr.fill();
            texto(cr, x0 + 4.0, y + 3.0, &format!("{}", db as i32), 8.5, false, false);
        }
        // Ranura del fader: hendidura oscura con un borde de luz abajo.
        redondeado(cr, fx, f0 - 2.0, 4.0, f1 - f0 + 4.0, 2.0);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.7);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        cr.rectangle(fx + 4.0, f0 - 2.0, 1.0, f1 - f0 + 4.0);
        let _ = cr.fill();
        let pos = engine::fader_pos(p.gain.get()) as f64;
        tapa_fader(cr, fx + 2.0, pos_y(pos));
        // Medidor: riel oscuro y el nivel en degradé continuo (verde, amarillo, rojo), con la
        // marca de 0 dB.
        let mx = fx + 22.0;
        let nivel_pos = engine::fader_pos(nivel) as f64;
        redondeado(cr, mx, f0, 6.0, f1 - f0, 3.0);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.5);
        let _ = cr.fill();
        if nivel_pos > 0.0 {
            let g = cairo::LinearGradient::new(0.0, f1, 0.0, f0);
            g.add_color_stop_rgb(0.0, 0.2, 0.75, 0.55);
            g.add_color_stop_rgb(0.7, 0.35, 0.85, 0.45);
            g.add_color_stop_rgb(0.85, 0.98, 0.8, 0.3);
            g.add_color_stop_rgb(1.0, 0.98, 0.3, 0.27);
            let alto_n = (f1 - f0) * nivel_pos;
            redondeado(cr, mx, f1 - alto_n, 6.0, alto_n, 3.0);
            let _ = cr.set_source(&g);
            let _ = cr.fill();
        }
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.3);
        cr.rectangle(mx - 2.0, pos_y(engine::fader_pos(1.0) as f64), 10.0, 1.0);
        let _ = cr.fill();
        cr.set_source_rgb(0.9, 0.92, 0.95);
        texto(cr, x0 + w / 2.0, h - 14.0, &format!("{} dB", db_txt(p.gain.get())), 11.5, true, true);
    }
}

/// Tapa de fader de consola: cuerpo metálico con degradé, estrías horizontales, sombra y la línea
/// blanca del centro que marca el nivel.
fn tapa_fader(cr: &cairo::Context, cx: f64, cy: f64) {
    let (w, h) = (26.0, 38.0);
    let (x, y) = (cx - w / 2.0, cy - h / 2.0);
    // Sombra.
    redondeado(cr, x + 1.0, y + 3.0, w, h, 3.0);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
    let _ = cr.fill();
    // Cuerpo: degradé vertical (luz arriba, más oscuro abajo), con un quiebre en el centro como
    // las tapas de dos caras.
    let g = cairo::LinearGradient::new(0.0, y, 0.0, y + h);
    g.add_color_stop_rgb(0.0, 0.62, 0.64, 0.68);
    g.add_color_stop_rgb(0.47, 0.36, 0.38, 0.42);
    g.add_color_stop_rgb(0.53, 0.30, 0.32, 0.36);
    g.add_color_stop_rgb(1.0, 0.20, 0.21, 0.24);
    redondeado(cr, x, y, w, h, 3.0);
    let _ = cr.set_source(&g);
    let _ = cr.fill();
    // Brillo lateral.
    let l = cairo::LinearGradient::new(x, 0.0, x + w, 0.0);
    l.add_color_stop_rgba(0.0, 1.0, 1.0, 1.0, 0.10);
    l.add_color_stop_rgba(0.5, 1.0, 1.0, 1.0, 0.0);
    l.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 0.18);
    redondeado(cr, x, y, w, h, 3.0);
    let _ = cr.set_source(&l);
    let _ = cr.fill();
    // Estrías: líneas oscuras y claras alternadas, arriba y abajo del centro.
    cr.set_line_width(1.0);
    for k in 0..5 {
        for signo in [-1.0, 1.0] {
            let yy = (cy + signo * (6.0 + k as f64 * 3.0)).round();
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
            cr.move_to(x + 3.0, yy + 0.5);
            cr.line_to(x + w - 3.0, yy + 0.5);
            let _ = cr.stroke();
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
            cr.move_to(x + 3.0, yy + 1.5);
            cr.line_to(x + w - 3.0, yy + 1.5);
            let _ = cr.stroke();
        }
    }
    // Borde y la línea del centro.
    redondeado(cr, x + 0.5, y + 0.5, w - 1.0, h - 1.0, 3.0);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.6);
    let _ = cr.stroke();
    cr.set_source_rgb(0.97, 0.97, 0.98);
    cr.rectangle(x + 2.0, cy - 1.0, w - 4.0, 2.0);
    let _ = cr.fill();
}

#[derive(Clone, Copy, PartialEq)]
pub enum Zona {
    Fader,
    Pan,
    Monitor,
    Mute,
    Solo,
    Inserts,
    Ruteo,
    /// Un envío de la tira (índice en `Pista::envios`).
    Envio(usize),
    Nada,
}

use std::sync::Arc;

/// El botón I, M o S de una tira.
fn bandera<'a>(p: &'a engine::Params, zona: &Zona) -> &'a std::sync::atomic::AtomicBool {
    match zona {
        Zona::Monitor => &p.monitor,
        Zona::Mute => &p.mute,
        _ => &p.solo,
    }
}
