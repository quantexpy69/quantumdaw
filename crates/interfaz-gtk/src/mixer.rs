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
    cr.select_font_face("Rubik", cairo::FontSlant::Normal, if negrita { cairo::FontWeight::Bold } else { cairo::FontWeight::Normal });
    cr.set_font_size(tam);
    let x = if centrado { x - cr.text_extents(t).map_or(0.0, |e| e.width() / 2.0) } else { x };
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

fn db_txt(gain: f32) -> String {
    if gain <= 1e-6 { "−∞".into() } else { format!("{:+.1}", 20.0 * gain.log10()) }
}

/// Alto de cada ranura (insert, envío, entrada/salida) y de la franja con el título de cada sección.
const RANURA: f64 = 16.0;
const ETIQ: f64 = 13.0;
/// Alto de la placa con el nombre (abajo) y de la fila de lecturas (volumen y pico).
const PLACA: f64 = 22.0;
const LECTURAS: f64 = 20.0;

/// Texto de la salida de la pista `k` («→ Master», «→ Bus 1»).
pub(crate) fn salida_de(pistas: &[nucleo::pista::Pista], k: usize) -> String {
    let p = &pistas[k];
    let salida = match p.salida.and_then(|s| pistas.get(s)) {
        Some(b) => b.nombre.clone(),
        None => "Master".into(),
    };
    corto(&salida, 12)
}

/// Texto de la entrada de la pista `k`: canales de la interfaz, teclado MIDI o nada.
pub(crate) fn entrada_de(pistas: &[nucleo::pista::Pista], k: usize) -> String {
    use nucleo::pista::{EntradaAudio, TipoPista};
    let p = &pistas[k];
    if p.bus {
        return "Envíos".into();
    }
    match p.tipo {
        TipoPista::Instrumento => corto(p.teclado.as_deref().unwrap_or("MIDI: todos"), 12),
        _ => match p.entrada {
            EntradaAudio::Ninguna => "sin entrada".into(),
            EntradaAudio::Mono(c) => format!("In {}", c + 1),
            EntradaAudio::Estereo(c) => format!("In {}-{}", c + 1, c + 2),
        },
    }
}

/// Envíos de la pista `k`: nombre del destino, nivel y modo (`ENVIO_PRE`, `ENVIO_APAGADO`).
fn envios_de(pistas: &[nucleo::pista::Pista], k: usize) -> Vec<(String, f32, u8)> {
    pistas[k].envios.iter().enumerate().map(|(i, &(d, nivel))| (pistas.get(d).map_or_else(|| "?".into(), |b| b.nombre.clone()), nivel, pistas[k].modo_envio(i))).collect()
}

fn corto(t: &str, n: usize) -> String {
    if t.chars().count() > n { t.chars().take(n - 1).collect::<String>() + "…" } else { t.to_string() }
}

/// Alto máximo del fader: al agrandar el mixer, lo que sobra va a más inserts (F–J).
const FADER_MAX: f64 = 260.0;
/// Alto mínimo del fader con las secciones a la vista.
const FADER_MIN: f64 = 140.0;

/// Dónde va cada sección de una tira de alto `h`, de arriba abajo como en una consola: inserts,
/// envíos, entrada/salida, automatización, panorama, botones, fader con medidor, lecturas y nombre.
/// Con poco alto se dejan afuera secciones (primero la automatización, después los envíos…).
#[derive(Clone, Copy)]
struct Disp {
    ins_y: f64,
    n_ins: usize,
    env_y: f64,
    n_env: usize,
    io_y: Option<f64>,
    auto_y: Option<f64>,
    pan_y: f64,
    botones_y: f64,
    f0: f64,
    f1: f64,
    lect_y: f64,
    placa_y: f64,
}

fn disp(h: f64) -> Disp {
    let placa_y = h - PLACA - 2.0;
    let lect_y = placa_y - LECTURAS;
    let seccion = |n: usize| ETIQ + n as f64 * RANURA + 4.0;
    // Lo que va siempre: panorama (40), botones (24) y el fader.
    let base = 6.0 + 40.0 + 24.0 + 12.0;
    let libre = lect_y - 8.0 - base;
    let compacto = h < 300.0;
    let (mut n_ins, mut n_env, mut io, mut auto) = (0usize, 0usize, false, false);
    if !compacto {
        let mut usado = 0.0;
        for paso in 0..4 {
            let extra = match paso {
                0 => seccion(5),
                1 => seccion(2),
                2 => seccion(5),
                _ => seccion(1),
            };
            if libre - usado - extra < FADER_MIN {
                break;
            }
            usado += extra;
            match paso {
                0 => n_ins = 5,
                1 => io = true,
                2 => n_env = 5,
                _ => auto = true,
            }
        }
        // Con mucho lugar, los inserts F–J.
        if auto && libre - usado - 5.0 * RANURA > FADER_MAX {
            n_ins = 10;
        }
    }
    let mut y = 6.0;
    let ins_y = y;
    if n_ins > 0 {
        y += seccion(n_ins);
    }
    let env_y = y;
    if n_env > 0 {
        y += seccion(n_env);
    }
    let io_y = io.then_some(y);
    if io {
        y += seccion(2);
    }
    let auto_y = auto.then_some(y);
    if auto {
        y += seccion(1);
    }
    let pan_y = y + 18.0;
    let botones_y = y + 40.0;
    let f1 = lect_y - 12.0;
    let f0 = (botones_y + 24.0 + 12.0).max(f1 - FADER_MAX * 1.3);
    Disp { ins_y, n_ins, env_y, n_env, io_y, auto_y, pan_y, botones_y, f0, f1, lect_y, placa_y }
}

impl Disp {
    /// La ranura de inserts bajo la y.
    fn insert_en(&self, y: f64) -> Option<usize> {
        let y0 = self.ins_y + ETIQ;
        (self.n_ins > 0 && y >= y0 && y < y0 + self.n_ins as f64 * RANURA).then(|| ((y - y0) / RANURA) as usize)
    }
    fn envio_en(&self, y: f64) -> Option<usize> {
        let y0 = self.env_y + ETIQ;
        (self.n_env > 0 && y >= y0 && y < y0 + self.n_env as f64 * RANURA).then(|| ((y - y0) / RANURA) as usize)
    }
    fn io_en(&self, y: f64) -> bool {
        self.io_y.is_some_and(|y0| y >= y0 + ETIQ && y < y0 + ETIQ + 2.0 * RANURA)
    }
    fn auto_en(&self, y: f64) -> bool {
        self.auto_y.is_some_and(|y0| y >= y0 + ETIQ && y < y0 + ETIQ + RANURA)
    }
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
        menu_envio(&self.e, &self.area, k, i, x, y);
    }

    fn conectar(m: &Rc<Self>) {
        let w = Rc::downgrade(m);
        m.area.set_draw_func(move |_, cr, a, h| {
            if let Some(m) = w.upgrade() {
                crate::medir::tiempo("mixer", || m.dibujar(cr, a as f64, h as f64));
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
                if y > disp(m.area.height() as f64).f0 - 8.0 {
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
            if zona == Zona::Nombre && tira.is_some() {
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
                    crate::rack::menu_insert(&m.e, &m.area, x, y, cadena, disp(m.area.height() as f64).insert_en(y).unwrap_or(0));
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
        cr.set_source_rgb(0.91, 0.91, 0.91);
        texto(cr, x0 + w / 2.0, 20.0, &nombre, 10.5, true, true);
        cr.set_source_rgba(0.62, 0.62, 0.62, 1.0);
        texto(cr, x0 + w / 2.0, 38.0, &format!("{n} pista{}", if n == 1 { "" } else { "s" }), 8.5, false, true);
        let d = disp(h);
        redondeado(cr, x0 + 10.0, d.botones_y, w - 20.0, 18.0, 3.0);
        if v.mute {
            cr.set_source_rgb(0.85, 0.64, 0.23);
        } else {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
        }
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, if v.mute { 1.0 } else { 0.8 });
        texto(cr, x0 + w / 2.0, d.botones_y + 13.0, "M", 10.0, true, true);
        let (f0, f1) = (d.f0, d.f1);
        let pos_y = |pos: f64| f1 - pos * (f1 - f0);
        let fx = x0 + w / 2.0 - 2.0;
        cr.set_source_rgba(0.56, 0.56, 0.56, 1.0);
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
        cr.set_source_rgb(0.91, 0.91, 0.91);
        texto(cr, x0 + w / 2.0, h - 14.0, &format!("{} dB", db_txt(v.ganancia)), 10.0, true, true);
        cr.set_source_rgba(0.62, 0.62, 0.62, 1.0);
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
        let d = disp(h);
        let zona = if y >= d.placa_y {
            Zona::Nombre
        } else if y >= d.pan_y - 15.0 && y < d.botones_y - 2.0 {
            Zona::Pan
        } else if y >= d.botones_y && y <= d.botones_y + 20.0 && tira.is_some() {
            let cuarto = (w - 12.0) / 4.0;
            match ((x - x0 - 6.0) / cuarto).floor() as i32 {
                i32::MIN..=0 => Zona::Arm,
                1 => Zona::Monitor,
                2 => Zona::Mute,
                _ => Zona::Solo,
            }
        } else if d.insert_en(y).is_some() {
            Zona::Inserts
        } else if let (Some(k), Some(i)) = (tira, d.envio_en(y)) {
            let n = self.e.pistas.borrow().get(k).map_or(0, |p| p.envios.len());
            if i < n { Zona::Envio(i) } else { Zona::Ruteo }
        } else if tira.is_some() && d.io_en(y) {
            Zona::Ruteo
        } else if tira.is_some() && d.auto_en(y) {
            Zona::Auto
        } else if y >= d.f0 - 8.0 && y <= d.f1 + 8.0 {
            Zona::Fader
        } else {
            Zona::Nada
        };
        Some((tira, zona))
    }

    fn presionar(&self, x: f64, y: f64) {
        if let Some(i) = self.vca_en(x) {
            let h = self.area.height() as f64;
            let Disp { f0, f1, botones_y, .. } = disp(h);
            if (botones_y..=botones_y + 20.0).contains(&y) {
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
                // Un efecto: se edita aquí con barritas; un lugar libre: elegir el efecto ahí mismo.
                let cadena = tira.map_or(crate::efectos_ui::Cadena::Master, crate::efectos_ui::Cadena::Pista);
                let n = match tira {
                    Some(k) => self.e.pistas.borrow().get(k).map_or(0, |p| p.fx.len()),
                    None => self.e.motor.as_ref().map_or(0, |m| m.motor.master_fx.load().len()),
                };
                let d = disp(self.area.height() as f64);
                let ranura = d.insert_en(y).unwrap_or(0);
                let r = d.n_ins;
                self.area.queue_draw();
                if ranura < n && !(ranura == r - 1 && n > r) {
                    crate::rack::editor_rapido(&self.e, &self.area, x, y, cadena, ranura);
                } else if ranura == r - 1 && n > r {
                    // «+N más»: los que no entran se ven en la vista de efectos.
                    let _ = self.area.activate_action(if tira.is_some() { "app.abrir-efectos" } else { "app.abrir-efectos-master" }, None);
                } else {
                    // Un lugar libre: el buscador de efectos ahí mismo; el elegido va al final.
                    crate::rack::agregar_efecto_en(&self.e, &self.area, x, y, cadena, None);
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
            Zona::Auto => {
                // Modo de automatización (cicla por los seis).
                if let Some(k) = tira
                    && let Some(p) = self.e.pistas.borrow_mut().get_mut(k)
                {
                    // Leer → Touch → Latch → Escribir → Trim → Apagada → Leer.
                    let m = (p.modo_auto + 1) % nucleo::pista::MODOS_AUTO.len() as u8;
                    p.poner_modo_auto(m);
                    p.params.auto_read.store(!p.auto_apagada && p.tiene_auto(), Relaxed);
                    self.e.cambios.set(true);
                }
            }
            Zona::Arm | Zona::Monitor | Zona::Mute | Zona::Solo => {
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
            Zona::Nada | Zona::Nombre => {}
        }
        self.area.queue_draw();
    }

    fn arrastrar(&self, dx: f64, dy: f64, fino: bool) {
        let ar = self.arrastre.borrow();
        let Some(a) = ar.as_ref() else { return };
        let h = self.area.height() as f64;
        if let Some(i) = a.vca {
            let Disp { f0, f1, .. } = disp(h);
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
        let Disp { f0, f1, .. } = disp(h);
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
            // Perilla: arriba o a la derecha gira a la derecha.
            pan.set((a.inicial as f64 + (dx - dy) / 70.0 * 2.0 * escala).clamp(-1.0, 1.0) as f32);
        }
        self.e.cambios.set(true);
        self.area.queue_draw();
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        cr.set_source_rgb(0.149, 0.149, 0.149);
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
            let auto = nucleo::pista::MODOS_AUTO[(p.modo_auto as usize).min(5)];
            self.tira(cr, x0, ANCHO, alto, &InfoTira { nombre: &p.nombre, numero: Some(k + 1), color: rgb, params: &p.params, nivel: niveles.get(k).copied().unwrap_or(0.0), elegida: elegida == Some(k), con_botones: true, fx: Some(&p.fx), io: Some((entrada_de(&pistas, k), salida_de(&pistas, k))), auto: Some(auto), envios: envios_de(&pistas, k) });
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
            let fx = m.motor.master_fx.load();
            self.tira(cr, ancho - MASTER, MASTER, alto, &InfoTira { nombre: "MASTER", numero: None, color: (0.50, 0.52, 0.56), params: &m.motor.master, nivel: self.e.nivel_master.get(), elegida: false, con_botones: false, fx: Some(&fx), io: None, auto: None, envios: vec![] });
        }
    }

    /// Una tira de canal, de arriba abajo como en una consola: inserts, envíos, entrada/salida,
    /// automatización, panorama, botones R I M S, fader con medidor y escala, lecturas y la placa con
    /// el nombre. El fondo lleva un tinte del color de la pista.
    fn tira(&self, cr: &cairo::Context, x0: f64, w: f64, h: f64, t: &InfoTira) {
        let (r, g, b) = t.color;
        let d = disp(h);
        let p = t.params;
        // Fondo gris oscuro con un tinte del color de la pista; divisorias de 1 px.
        let mezcla = |base: f64, c: f64, k: f64| base * (1.0 - k) + c * k;
        let tinte = if t.elegida { 0.22 } else { 0.13 };
        cr.set_source_rgb(mezcla(0.17, r, tinte), mezcla(0.17, g, tinte), mezcla(0.17, b, tinte));
        cr.rectangle(x0, 0.0, w, h);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
        cr.rectangle(x0, 0.0, 1.0, h);
        let _ = cr.fill();
        cr.set_source_rgb(0.05, 0.05, 0.05);
        cr.rectangle(x0 + w - 1.0, 0.0, 1.0, h);
        let _ = cr.fill();
        cr.set_source_rgb(r, g, b);
        cr.rectangle(x0, 0.0, w - 1.0, 3.0);
        let _ = cr.fill();
        // Inserts.
        if let Some(fx) = t.fx.filter(|_| d.n_ins > 0) {
            seccion(cr, x0, w, d.ins_y, if d.n_ins > 5 { "INSERTS A–J" } else { "INSERTS A–E" });
            for i in 0..d.n_ins {
                let y = d.ins_y + ETIQ + i as f64 * RANURA;
                let f = fx.get(i);
                let mas = i == d.n_ins - 1 && fx.len() > d.n_ins;
                let (texto_r, luz) = match f {
                    _ if mas => (format!("+{} más", fx.len() - (d.n_ins - 1)), None),
                    Some(f) => (corto(f.nombre(), 11), Some(!f.bypass.load(Relaxed))),
                    None => (String::new(), None),
                };
                casilla(cr, x0, w, y, &texto_r, luz, f.is_some() || mas);
            }
        }
        // Envíos: destino y nivel (una línea abajo: post ámbar, pre verde agua, apagado gris).
        if d.n_env > 0 && t.io.is_some() {
            seccion(cr, x0, w, d.env_y, "ENVÍOS A–E");
            for i in 0..d.n_env {
                let y = d.env_y + ETIQ + i as f64 * RANURA;
                match t.envios.get(i) {
                    Some((nombre, nivel, modo)) => {
                        let apagado = modo & nucleo::pista::ENVIO_APAGADO != 0;
                        let pre = modo & nucleo::pista::ENVIO_PRE != 0;
                        let n = if pre { format!("pre {}", corto(nombre, 8)) } else { corto(nombre, 11) };
                        casilla(cr, x0, w, y, &n, None, !apagado);
                        let ancho_n = (w - 14.0) * engine::fader_pos(*nivel).clamp(0.0, 1.0) as f64;
                        cr.rectangle(x0 + 7.0, y + RANURA - 4.5, ancho_n, 1.5);
                        match (apagado, pre) {
                            (true, _) => cr.set_source_rgba(0.5, 0.5, 0.55, 0.4),
                            (false, true) => cr.set_source_rgb(0.25, 0.8, 0.75),
                            _ => cr.set_source_rgb(0.95, 0.68, 0.25),
                        }
                        let _ = cr.fill();
                    }
                    None => casilla(cr, x0, w, y, "", None, false),
                }
            }
        }
        // Entrada y salida.
        if let (Some(y0), Some((ent, sal))) = (d.io_y, &t.io) {
            seccion(cr, x0, w, y0, "E / S");
            casilla(cr, x0, w, y0 + ETIQ, ent, None, true);
            casilla(cr, x0, w, y0 + ETIQ + RANURA, sal, None, true);
        }
        // Automatización.
        if let (Some(y0), Some(modo)) = (d.auto_y, t.auto) {
            seccion(cr, x0, w, y0, "AUTO");
            casilla(cr, x0, w, y0 + ETIQ, modo, None, true);
            if modo != "Leer" && modo != "Apagada" {
                cr.set_source_rgb(0.90, 0.30, 0.25);
                cr.arc(x0 + w - 13.0, y0 + ETIQ + 7.5, 2.5, 0.0, 2.0 * PI);
                let _ = cr.fill();
            }
        }
        // Panorama: perilla a la izquierda y su valor en una caja a la derecha.
        let pan = p.pan.get() as f64;
        crate::perilla::dibujar_perilla(cr, x0 + 20.0, d.pan_y, 10.0, (pan + 1.0) / 2.0, true, crate::perilla::GRAFITO, &[]);
        let pan_txt = if pan.abs() < 0.02 { "C".to_string() } else if pan < 0.0 { format!("<{:.0}", -pan * 100.0) } else { format!("{:.0}>", pan * 100.0) };
        lectura(cr, x0 + 36.0, d.pan_y - 8.0, w - 42.0, &pan_txt, (0.85, 0.87, 0.90));
        // Botones R I M S, los cuatro del mismo tamaño.
        if t.con_botones {
            use crate::botones::Funcion as F;
            let botones = [(F::Grabar, p.arm.load(Relaxed)), (F::Entrada, p.monitor.load(Relaxed)), (F::Mute, p.mute.load(Relaxed)), (F::Solo, p.solo.load(Relaxed))];
            let cuarto = (w - 12.0) / 4.0;
            let r = ((cuarto - 2.0) / 2.0).min(10.0);
            for (i, (f, activo)) in botones.into_iter().enumerate() {
                crate::botones::redondo(cr, x0 + 6.0 + i as f64 * cuarto + cuarto / 2.0, d.botones_y + 9.0, r, f, activo);
            }
        }
        // Fader con escala a la izquierda y el medidor a la derecha.
        let (f0, f1) = (d.f0, d.f1);
        let pos_y = |pos: f64| f1 - pos * (f1 - f0);
        let fx = x0 + w / 2.0 - 10.0;
        cr.set_source_rgba(0.62, 0.62, 0.62, 1.0);
        for db in [6.0f32, 0.0, -6.0, -12.0, -24.0, -48.0] {
            let y = pos_y(engine::fader_pos(10f32.powf(db / 20.0)) as f64);
            cr.rectangle(fx - 9.0, y, 5.0, 1.0);
            let _ = cr.fill();
            texto(cr, x0 + 6.0, y + 3.0, &format!("{}", db as i32), 8.0, false, false);
        }
        redondeado(cr, fx - 2.0, f0 - 2.0, 4.0, f1 - f0 + 4.0, 2.0);
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.75);
        let _ = cr.fill();
        let pos = engine::fader_pos(p.gain.get()) as f64;
        tapa_fader(cr, fx, pos_y(pos));
        // Medidor: dos rieles (izquierdo y derecho) con el nivel en degradé y la marca de 0 dB.
        let mx = fx + 18.0;
        let nivel_pos = engine::fader_pos(t.nivel) as f64;
        for c in 0..2 {
            let xx = mx + c as f64 * 6.0;
            cr.rectangle(xx, f0, 5.0, f1 - f0);
            cr.set_source_rgb(0.04, 0.04, 0.04);
            let _ = cr.fill();
            if nivel_pos > 0.0 {
                let gr = cairo::LinearGradient::new(0.0, f1, 0.0, f0);
                gr.add_color_stop_rgb(0.0, 0.16, 0.70, 0.30);
                gr.add_color_stop_rgb(0.72, 0.30, 0.85, 0.35);
                gr.add_color_stop_rgb(0.86, 0.98, 0.82, 0.25);
                gr.add_color_stop_rgb(1.0, 0.98, 0.25, 0.22);
                let alto_n = (f1 - f0) * nivel_pos;
                cr.rectangle(xx, f1 - alto_n, 5.0, alto_n);
                let _ = cr.set_source(&gr);
                let _ = cr.fill();
            }
        }
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
        cr.rectangle(mx - 2.0, pos_y(engine::fader_pos(1.0) as f64), 15.0, 1.0);
        let _ = cr.fill();
        // Lecturas: volumen y pico.
        let mitad = (w - 12.0) / 2.0;
        lectura(cr, x0 + 5.0, d.lect_y, mitad - 1.0, &db_txt(p.gain.get()), (0.88, 0.90, 0.93));
        let pico_rojo = t.nivel >= 1.0;
        lectura(cr, x0 + 7.0 + mitad, d.lect_y, mitad - 1.0, &db_txt(t.nivel), if pico_rojo { (1.0, 0.35, 0.3) } else { (0.45, 0.85, 0.5) });
        // Placa con el número y el nombre, del color de la pista.
        cr.rectangle(x0 + 2.0, d.placa_y, w - 4.0, PLACA);
        cr.set_source_rgb(r * 0.62, g * 0.62, b * 0.62);
        let _ = cr.fill();
        if t.elegida {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
            cr.set_line_width(1.0);
            cr.rectangle(x0 + 2.5, d.placa_y + 0.5, w - 5.0, PLACA - 1.0);
            let _ = cr.stroke();
        }
        cr.set_source_rgb(1.0, 1.0, 1.0);
        let nombre = match t.numero {
            Some(n) => format!("{n} {}", t.nombre),
            None => t.nombre.to_string(),
        };
        texto(cr, x0 + w / 2.0, d.placa_y + 15.0, &corto(&nombre, 13), 10.0, true, true);
    }
}

/// Lo que se dibuja de una tira.
struct InfoTira<'a> {
    nombre: &'a str,
    numero: Option<usize>,
    color: (f64, f64, f64),
    params: &'a engine::Params,
    nivel: f32,
    elegida: bool,
    con_botones: bool,
    fx: Option<&'a [Arc<engine::Fx>]>,
    io: Option<(String, String)>,
    auto: Option<&'a str>,
    envios: Vec<(String, f32, u8)>,
}

/// La franja con el título de una sección de la tira.
fn seccion(cr: &cairo::Context, x0: f64, w: f64, y: f64, titulo: &str) {
    cr.rectangle(x0 + 1.0, y, w - 2.0, ETIQ - 1.0);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.28);
    let _ = cr.fill();
    cr.set_source_rgba(0.80, 0.80, 0.80, 0.9);
    texto(cr, x0 + w / 2.0, y + 9.0, titulo, 7.5, true, true);
}

/// Una casilla de la tira (insert, envío, entrada…): caja oscura con su texto; `luz` = LED del
/// efecto (encendido o apagado).
fn casilla(cr: &cairo::Context, x0: f64, w: f64, y: f64, t: &str, luz: Option<bool>, activa: bool) {
    let (x, ancho) = (x0 + 5.0, w - 10.0);
    cr.rectangle(x, y + 1.0, ancho, RANURA - 2.0);
    cr.set_source_rgb(0.10, 0.10, 0.10);
    let _ = cr.fill();
    cr.set_line_width(1.0);
    cr.rectangle(x + 0.5, y + 1.5, ancho - 1.0, RANURA - 3.0);
    cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
    let _ = cr.stroke();
    let mut tx = x + 5.0;
    if let Some(on) = luz {
        cr.arc(x + 6.0, y + RANURA / 2.0, 2.2, 0.0, 2.0 * PI);
        if on { cr.set_source_rgb(0.094, 0.467, 0.949) } else { cr.set_source_rgb(0.30, 0.30, 0.30) }
        let _ = cr.fill();
        tx = x + 11.0;
    }
    cr.set_source_rgba(0.90, 0.90, 0.90, if activa { 0.95 } else { 0.4 });
    texto(cr, tx, y + 11.0, t, 8.5, false, false);
}

/// Una caja de lectura (valor numérico): fondo negro y el texto centrado.
fn lectura(cr: &cairo::Context, x: f64, y: f64, w: f64, t: &str, (r, g, b): (f64, f64, f64)) {
    redondeado(cr, x, y, w, 16.0, 2.0);
    cr.set_source_rgb(0.05, 0.05, 0.05);
    let _ = cr.fill();
    cr.set_source_rgb(r, g, b);
    texto(cr, x + w / 2.0, y + 11.5, t, 8.5, true, true);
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
    Arm,
    /// El modo de automatización (leer, escribir, apagada).
    Auto,
    /// La placa con el nombre (abajo).
    Nombre,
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
        Zona::Arm => &p.arm,
        _ => &p.solo,
    }
}

/// Menú de un envío (clic derecho): antes o después del fader, encender o apagar, nivel, quitar.
pub fn menu_envio(e: &Rc<App>, area: &gtk::DrawingArea, k: usize, i: usize, x: f64, y: f64) {
    use crate::menu::{Item, mostrar, opcion};
    use nucleo::pista::{ENVIO_APAGADO, ENVIO_PRE};
    let (nombre, nivel, modo) = {
        let pistas = e.pistas.borrow();
        let Some(p) = pistas.get(k) else { return };
        let Some(&(d, g)) = p.envios.get(i) else { return };
        (pistas.get(d).map_or_else(|| "?".into(), |b| b.nombre.clone()), g, p.modo_envio(i))
    };
    let hacer = |f: Box<dyn Fn(&mut nucleo::pista::Pista)>| {
        let (e, area) = (e.clone(), area.clone());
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
    mostrar(area, x, y, items);
}
