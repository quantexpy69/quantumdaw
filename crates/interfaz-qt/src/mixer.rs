//! El mixer en Qt Quick, pintado desde Rust. Una tira por pista y el Master a la derecha; de
//! arriba abajo, como en una consola:
//!
//! - color y nombre;
//! - entrada y salida (un clic abre la lista: canales de la interfaz, Master o un bus);
//! - inserts: los efectos como cajitas. Un clic elige uno, Ctrl+clic suma o saca, Mayús+clic elige
//!   un tramo. Arrastrar lo elegido a otra tira copia esos efectos ahí (con sus ajustes), y en la
//!   misma tira los cambia de lugar (con Ctrl, los duplica). Doble clic abre su ventana, clic
//!   derecho da sus opciones y la cajita vacía («+») agrega uno;
//! - envíos a buses: una barra que se arrastra de lado (doble clic: 0 dB), clic derecho para
//!   pre/post, apagar o quitar, y «+» para agregar otro o crear un bus;
//! - paneo, botones cuadrados R, I, M y S, fader de consola con medidor moderno (barra continua
//!   con degradé y pico que cae) y abajo el volumen y el pico en dB.
//!
//! Con poco alto se dejan afuera secciones (primero los envíos, después la entrada y salida).

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qpainter.h");
        type QPainter = cxx_qt_lib::QPainter;
        include!("cxx-qt-lib/qrect.h");
        type QRect = cxx_qt_lib::QRect;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    // La base ya la declara el arreglo (declararla dos veces duplica sus símbolos).
    unsafe extern "C++Qt" {
        include!(<QtQuick/QQuickPaintedItem>);
        type QQuickPaintedItem = crate::arreglo::qobject::QQuickPaintedItem;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QQuickPaintedItem]
        #[qproperty(f64, despl)]
        #[qproperty(f64, ancho_total, cxx_name = "anchoTotal")]
        type Mixer = super::MixerRust;

        #[cxx_override]
        unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter);
        #[inherit]
        fn update(self: Pin<&mut Self>, rect: &QRect);
        #[inherit]
        fn width(self: &Self) -> f64;
        #[inherit]
        fn height(self: &Self) -> f64;

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>, reproduciendo: bool);
        /// Un clic. Si hay que mostrar un menú, devuelve su JSON: {"clave", "opciones": [{t, v}]} o
        /// {"clave", "efectos": true} (el menú de efectos para agregar); si no, «».
        #[qinvokable]
        fn presionar(self: Pin<&mut Self>, x: f64, y: f64, mods: i32, derecho: bool) -> QString;
        #[qinvokable]
        fn arrastrar(self: Pin<&mut Self>, x: f64, y: f64, mods: i32);
        #[qinvokable]
        fn soltar(self: Pin<&mut Self>, x: f64, y: f64, mods: i32);
        /// Doble clic. Si es sobre un insert, devuelve {"master", "indice"} para abrir su ventana.
        #[qinvokable]
        fn doble(self: Pin<&mut Self>, x: f64, y: f64) -> QString;
        #[qinvokable]
        fn rueda(self: Pin<&mut Self>, dx: f64, dy: f64);
        /// Lo elegido en un menú: `clave` es la del JSON de `presionar`. Si hay que abrir la
        /// ventana de un efecto, devuelve {"master", "indice"}.
        #[qinvokable]
        fn elegir(self: Pin<&mut Self>, clave: &QString, valor: &QString) -> QString;
        /// Suelta algo del navegador sobre (x, y): «efecto:N».
        #[qinvokable]
        #[cxx_name = "soltarEn"]
        fn soltar_en(self: Pin<&mut Self>, x: f64, y: f64, dato: &QString);
        /// La ayuda corta de lo que hay bajo el mouse.
        #[qinvokable]
        fn ayuda(self: &Self, x: f64, y: f64) -> QString;
    }

    impl cxx_qt::Constructor<()> for Mixer {}
}

impl cxx_qt::Constructor<()> for qobject::Mixer {
    type BaseArguments = ();
    type InitializeArguments = ();
    type NewArguments = ();
    fn route_arguments(_: ()) -> ((), (), ()) {
        ((), (), ())
    }
    fn new(_: ()) -> MixerRust {
        MixerRust::default()
    }
}

use crate::botones::{self, Funcion};
use crate::estado::{self, Estado};
use crate::pintor::{self as pt, Pintor, con_alfa, mezcla, opaco};
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QPainter, QRect, QString};
use nucleo::pista::{ENVIO_APAGADO, ENVIO_PRE, EntradaAudio, TipoPista};
use serde_json::json;
use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

const TIRA: f64 = 112.0;
const MASTER: f64 = 120.0;
/// Alto de la cabecera (franja de color y nombre).
const NOMBRE: f64 = 24.0;
/// Alto de cada fila (insert, envío, entrada/salida): cajita de 15 px y 2 de aire.
const FILA: f64 = 17.0;
/// Alto del título de una sección («Inserts», «Envíos»).
const ETIQ: f64 = 13.0;
const PAN_H: f64 = 34.0;
const BOTON_H: f64 = 18.0;
const BOTON_SEP: f64 = 3.0;
const BOT_H: f64 = 24.0;
const VALOR: f64 = 26.0;
const FADER_MIN: f64 = 110.0;
const FADER_MAX: f64 = 300.0;
/// La tapa del fader (ancho y alto).
const TAPA_W: f64 = 26.0;
const TAPA_H: f64 = 30.0;
const MAYUS: i32 = 0x0200_0000;
const CTRL: i32 = 0x0400_0000;
const ACENTO: u32 = 0xFFF0862D;
const BOTONES: [Funcion; 4] = [Funcion::Grabar, Funcion::Entrada, Funcion::Mute, Funcion::Solo];

/// Una tira: la pista (`None`: el Master).
type Tira = Option<usize>;

#[derive(Clone, Copy)]
enum Arrastre {
    Fader { k: Tira, pos0: f32, y0: f64 },
    Pan { k: Tira, pan0: f32, y0: f64 },
    Envio { k: usize, i: usize, pos0: f32, x0: f64 },
    /// Los inserts elegidos de la tira `desde`, arrastrados (`movido`: ya se movió el mouse).
    Insert { desde: Tira, x0: f64, y0: f64, movido: bool },
}

/// Qué hay en un punto de una tira.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Zona {
    Nombre,
    Entrada,
    Salida,
    /// La cajita `i` de los inserts (puede estar vacía).
    Insert(usize),
    /// El envío `i` (si es igual a la cantidad, la fila «+»).
    Envio(usize),
    Pan,
    Boton(usize),
    Fader,
    Nada,
}

/// Dónde va cada sección (las mismas para todas las tiras).
#[derive(Clone, Copy, Default)]
struct Disp {
    io_y: Option<f64>,
    ins_y: f64,
    n_ins: usize,
    env_y: Option<f64>,
    n_env: usize,
    pan_y: f64,
    botones_y: f64,
    f0: f64,
    f1: f64,
    valor_y: f64,
}

fn disp(h: f64, envios_max: usize) -> Disp {
    let abajo = PAN_H + BOT_H + VALOR;
    let mut libre = h - NOMBRE - 4.0 - abajo - FADER_MIN;
    let mut d = Disp { n_ins: 2, ..Default::default() };
    libre -= ETIQ + 2.0 * FILA + 4.0;
    let io = libre >= 2.0 * FILA + 6.0;
    if io {
        libre -= 2.0 * FILA + 6.0;
    }
    let env = libre >= ETIQ + FILA + 4.0;
    if env {
        libre -= ETIQ + FILA + 4.0;
        d.n_env = 1;
    }
    // Más inserts (hasta 6), después más envíos (los que haya + 1, hasta 4), y el fader crece.
    while d.n_ins < 6 && libre >= FILA {
        d.n_ins += 1;
        libre -= FILA;
    }
    while env && d.n_env < (envios_max + 1).min(4) && libre >= FILA {
        d.n_env += 1;
        libre -= FILA;
    }
    let fader = FADER_MIN + libre.clamp(0.0, FADER_MAX - FADER_MIN);
    libre -= fader - FADER_MIN;
    while d.n_ins < 10 && libre >= FILA {
        d.n_ins += 1;
        libre -= FILA;
    }
    let mut y = NOMBRE + 4.0;
    if io {
        d.io_y = Some(y);
        y += 2.0 * FILA + 6.0;
    }
    d.ins_y = y;
    y += ETIQ + d.n_ins as f64 * FILA + 4.0;
    if env {
        d.env_y = Some(y);
        y += ETIQ + d.n_env as f64 * FILA + 4.0;
    }
    d.pan_y = y + PAN_H / 2.0;
    d.botones_y = y + PAN_H;
    d.f0 = d.botones_y + BOT_H;
    d.valor_y = h - VALOR;
    d.f1 = d.valor_y - 2.0;
    d
}

#[derive(Default)]
pub struct MixerRust {
    despl: f64,
    ancho_total: f64,
    arrastre: Option<Arrastre>,
    pintada: u64,
    /// El tamaño con que se pintó: al aparecer o agrandarse el panel hay que pintarlo entero.
    medida: (i32, i32),
    cuadros: u32,
    /// Inserts elegidos: la tira y sus índices (en orden).
    elegidos: (Tira, Vec<usize>),
    /// El último insert elegido con un clic (de ahí sale el tramo con Mayús).
    ancla: usize,
    /// Dónde está el mouse mientras se arrastran inserts.
    raton: (f64, f64),
    /// El pico que cae de cada medidor (las pistas y, al final, el Master).
    picos: RefCell<Vec<f32>>,
}

/// Escala del fader: dB → posición 0..1 (la misma curva que el arreglo).
fn pos_db(db: f32) -> f32 {
    engine::fader_pos(10f32.powf(db / 20.0))
}

fn db_txt(g: f32) -> String {
    if g <= 1e-6 { "−∞".into() } else { format!("{:+.1}", 20.0 * g.log10()).replace('-', "−") }
}

fn corto(t: &str, n: usize) -> String {
    if t.chars().count() > n { t.chars().take(n - 1).collect::<String>() + "…" } else { t.to_string() }
}

/// Las tiras: las pistas que se ven en el mixer (no la de video), en orden.
fn visibles(e: &Estado) -> Vec<usize> {
    e.pistas.borrow().iter().enumerate().filter(|(_, p)| !p.fijada).map(|(k, _)| k).collect()
}

fn entrada_txt(p: &nucleo::pista::Pista) -> String {
    if p.bus {
        return "Envíos".into();
    }
    match p.tipo {
        TipoPista::Instrumento => corto(p.teclado.as_deref().unwrap_or("MIDI: todos"), 14),
        _ => match p.entrada {
            EntradaAudio::Ninguna => "Sin entrada".into(),
            EntradaAudio::Mono(c) => format!("In {}", c + 1),
            EntradaAudio::Estereo(c) => format!("In {}-{}", c + 1, c + 2),
        },
    }
}

fn salida_txt(pistas: &[nucleo::pista::Pista], k: usize) -> String {
    match pistas[k].salida.and_then(|s| pistas.get(s)) {
        Some(b) => corto(&b.nombre, 13),
        None => "Master".into(),
    }
}

/// Agrega una pista bus al final y devuelve su índice.
fn nuevo_bus(e: &Estado) -> usize {
    let mut pistas = e.pistas.borrow_mut();
    let n = pistas.iter().filter(|p| p.bus).count() + 1;
    let i = pistas.len();
    let mut p = nucleo::pista::Pista::nueva(format!("Bus {n}"), nucleo::pista::COLORES[(i + 5) % nucleo::pista::COLORES.len()], TipoPista::Audio, vec![]);
    p.bus = true;
    p.entrada = EntradaAudio::Ninguna;
    pistas.push(p);
    i
}

/// Color del medidor a la altura `f` (0 abajo, 1 arriba): verde, amarillo cerca de −6 dB y rojo
/// llegando a 0 dB.
fn color_medidor(f: f64) -> u32 {
    let (am, ro) = (pos_db(-9.0) as f64, pos_db(-1.0) as f64);
    if f < am {
        mezcla(0xFF1FB86A, 0xFF3FD88A, f / am)
    } else if f < ro {
        mezcla(0xFF8ED84A, 0xFFF2C94C, (f - am) / (ro - am))
    } else {
        mezcla(0xFFF29A3C, 0xFFF0473F, ((f - ro) / (1.0 - ro)).min(1.0))
    }
}

impl qobject::Mixer {
    fn envios_max(e: &Estado) -> usize {
        e.pistas.borrow().iter().map(|p| p.envios.len()).max().unwrap_or(0)
    }

    fn disp(&self, e: &Estado) -> Disp {
        disp(self.height(), Self::envios_max(e))
    }

    /// Qué tira hay en la x: la pista (o el Master) y dónde empieza.
    fn tira_en(&self, e: &Estado, x: f64) -> Option<(Tira, f64, f64)> {
        let w = self.width();
        if x >= w - MASTER {
            return Some((None, w - MASTER, MASTER));
        }
        let i = ((x + self.despl) / TIRA).floor();
        if i < 0.0 {
            return None;
        }
        visibles(e).get(i as usize).map(|&k| (Some(k), i * TIRA - self.despl, TIRA))
    }

    /// El botón `i` de la fila de una tira: x y ancho.
    fn boton(x0: f64, ancho: f64, i: usize) -> (f64, f64) {
        let w = (ancho - 16.0 - BOTON_SEP * 3.0) / 4.0;
        (x0 + 8.0 + i as f64 * (w + BOTON_SEP), w)
    }

    /// La x del carril del fader en una tira.
    fn carril(x0: f64, ancho: f64) -> f64 {
        (x0 + ancho * 0.42).round()
    }

    fn rango(d: &Disp) -> (f64, f64) {
        (d.f0 + TAPA_H / 2.0, d.f1 - TAPA_H / 2.0)
    }

    fn zona(&self, e: &Estado, x: f64, y: f64) -> Option<(Tira, f64, f64, Zona)> {
        let (k, x0, ancho) = self.tira_en(e, x)?;
        let d = self.disp(e);
        let z = if y < NOMBRE {
            Zona::Nombre
        } else if let Some(io) = d.io_y.filter(|&io| y >= io && y < io + 2.0 * FILA) {
            if y < io + FILA { Zona::Entrada } else { Zona::Salida }
        } else if y >= d.ins_y + ETIQ && y < d.ins_y + ETIQ + d.n_ins as f64 * FILA {
            Zona::Insert(((y - d.ins_y - ETIQ) / FILA) as usize)
        } else if let Some(ey) = d.env_y.filter(|&ey| k.is_some() && y >= ey + ETIQ && y < ey + ETIQ + d.n_env as f64 * FILA) {
            let i = ((y - ey - ETIQ) / FILA) as usize;
            let n = k.and_then(|k| e.pistas.borrow().get(k).map(|p| p.envios.len())).unwrap_or(0);
            Zona::Envio(i.min(n))
        } else if (x - (x0 + ancho / 2.0)).hypot(y - d.pan_y) <= 16.0 {
            Zona::Pan
        } else if k.is_some() && y >= d.botones_y && y <= d.botones_y + BOTON_H + 2.0 {
            (0..4).find(|&i| {
                let (bx, bw) = Self::boton(x0, ancho, i);
                x >= bx - 1.5 && x <= bx + bw + 1.5
            })
            .map_or(Zona::Nada, Zona::Boton)
        } else if y >= d.f0 && y <= d.f1 {
            Zona::Fader
        } else {
            Zona::Nada
        };
        Some((k, x0, ancho, z))
    }

    /// Repinta todo el mixer (el rectángulo entero: uno vacío no se suma a un pedazo ya pedido).
    fn redibujar(mut self: Pin<&mut Self>) {
        let r = QRect::new(0, 0, self.width().ceil() as i32, self.height().ceil() as i32);
        self.as_mut().update(&r);
    }

    fn actualizar(mut self: Pin<&mut Self>, reproduciendo: bool) {

        let _medir = crate::medir::Medir::new("mixer");
        let (version, n) = estado::con(|e| (e.version.get(), visibles(e).len()));
        let total = n as f64 * TIRA;
        if (*self.ancho_total() - total).abs() > 0.5 {
            self.as_mut().set_ancho_total(total);
        }
        let n = self.rust().cuadros + 1;
        self.as_mut().rust_mut().cuadros = n;
        // Un cambio de la canción se dibuja entero y enseguida; los medidores van a 30 cuadros por
        // segundo y repintan solo su franja (paneo, botones, fader y medidor).
        let medida = (self.width().ceil() as i32, self.height().ceil() as i32);
        if medida.0 > 0 && medida.1 > 0 && (version != self.rust().pintada || medida != self.rust().medida) {
            self.as_mut().rust_mut().pintada = version;
            self.as_mut().rust_mut().medida = medida;
            self.as_mut().redibujar();
        } else if n % 2 == 0 && (reproduciendo || self.rust().picos.borrow().iter().any(|&p| p > 0.001)) {
            let y = (estado::con(|e| self.disp(e)).pan_y - PAN_H / 2.0).floor().max(0.0) as i32;
            let (w, h) = (self.width().ceil() as i32, self.height().ceil() as i32);
            self.as_mut().update(&QRect::new(0, y, w, (h - y).max(1)));
        }
    }

    unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter) {

        let _medir = crate::medir::Medir::new("mixer.paint");
        let Some(mut p) = (unsafe { Pintor::de(painter) }) else { return };
        let (w, h) = (self.width(), self.height());
        estado::con(|e| self.pintar(&mut p, e, w, h));
    }

    fn pintar(&self, p: &mut Pintor, e: &Estado, w: f64, h: f64) {
        p.suave(false);
        p.rect(0.0, 0.0, w, h, 0xFF151515);
        let d = self.disp(e);
        let vis = visibles(e);
        {
            let mut picos = self.rust().picos.borrow_mut();
            let n = e.pistas.borrow().len() + 1;
            if picos.len() != n {
                picos.resize(n, 0.0);
            }
        }
        p.guardar();
        p.recortar(0.0, 0.0, w - MASTER, h);
        for (i, &k) in vis.iter().enumerate() {
            let x0 = i as f64 * TIRA - self.despl;
            if x0 + TIRA < 0.0 || x0 > w - MASTER {
                continue;
            }
            self.tira(p, e, &d, x0, TIRA, Some(k));
        }
        p.restaurar();
        if e.motor.is_some() {
            let x0 = w - MASTER;
            p.suave(false);
            p.rect(x0 - 2.0, 0.0, 2.0, h, 0xFF0A0A0A);
            self.tira(p, e, &d, x0, MASTER, None);
        }
        if vis.is_empty() {
            p.texto(0.0, 0.0, w - MASTER, h, "Sin pistas", 0xFF8A8A8A, 13.0, pt::NORMAL, pt::CENTRO);
        }
        // Lo que se arrastra: una cajita con cuántos efectos van y dónde caen.
        if let Some(Arrastre::Insert { movido: true, desde, .. }) = self.rust().arrastre {
            let (mx, my) = self.rust().raton;
            if let Some((t, x0, ancho)) = self.tira_en(e, mx) {
                let otra = t != desde;
                p.suave(true);
                p.redondo(x0 + 3.0, d.ins_y + ETIQ - 2.0, ancho - 6.0, d.n_ins as f64 * FILA + 3.0, 3.0, 0, ACENTO, 1.5);
                let cadena = e.cadena(t).len();
                let pos = ((my - d.ins_y - ETIQ) / FILA).floor().clamp(0.0, cadena as f64);
                let ly = d.ins_y + ETIQ + pos * FILA - 1.0;
                p.suave(false);
                p.rect(x0 + 6.0, ly, ancho - 12.0, 2.0, ACENTO);
                let n = self.rust().elegidos.1.len();
                let t = if otra { format!("Copiar {n}") } else if n == 1 { "Mover".into() } else { format!("Mover {n}") };
                p.suave(true);
                p.redondo(mx + 10.0, my + 6.0, 70.0, 18.0, 3.0, con_alfa(ACENTO, 0.92), 0, 0.0);
                p.texto(mx + 10.0, my + 6.0, 70.0, 18.0, &t, 0xFF141414, 10.0, pt::MEDIO, pt::CENTRO);
            }
        }
    }

    fn tira(&self, p: &mut Pintor, e: &Estado, d: &Disp, x0: f64, ancho: f64, k: Tira) {
        let pistas = e.pistas.borrow();
        let h = self.height();
        let motor = e.motor.clone();
        let (color, nombre, de_pista) = match k {
            Some(k) => (opaco(pistas[k].color), pistas[k].nombre.clone(), Some(pistas[k].params.clone())),
            None => (ACENTO, "Master".to_string(), None),
        };
        let params: &engine::Params = match (&de_pista, &motor) {
            (Some(p), _) => p,
            (None, Some(m)) => &m.master,
            (None, None) => return,
        };
        let elegida = k.is_some() && k == e.elegida.get();
        let fondo = if elegida { mezcla(0xFF1E1E1E, color, 0.16) } else { 0xFF1C1C1E };
        p.suave(false);
        p.rect(x0 + 1.0, 0.0, ancho - 2.0, h, fondo);
        p.suave(true);
        p.redondo(x0 + 1.5, 0.5, ancho - 3.0, h - 1.0, 3.0, 0, if elegida { 0xFF6A6A70 } else { 0xFF3F3F44 }, 1.0);
        p.suave(false);
        p.rect(x0 + 2.0, 1.0, ancho - 4.0, 4.0, color);
        p.texto(x0 + 6.0, 6.0, ancho - 12.0, NOMBRE - 6.0, &nombre, 0xFFE4E4E4, 11.0, if elegida { pt::MEDIO } else { pt::NORMAL }, pt::CENTRO);
        let (cx0, cw) = (x0 + 6.0, ancho - 12.0);

        // Entrada y salida.
        if let Some(io) = d.io_y {
            // En las pistas de instrumento, arriba va el instrumento (un clic lo abre).
            let instrumento = k.and_then(|k| crate::arreglo::instrumento_txt(&pistas[k]));
            let (ent, sal) = match k {
                Some(k) => (instrumento.clone().unwrap_or_else(|| entrada_txt(&pistas[k])), format!("→ {}", salida_txt(&pistas, k))),
                None => ("Pistas".into(), "→ Salida".into()),
            };
            for (j, t) in [ent, sal].iter().enumerate() {
                let y = io + j as f64 * FILA;
                let es_inst = j == 0 && instrumento.is_some();
                p.suave(true);
                p.redondo(cx0 + 0.5, y + 0.5, cw - 1.0, FILA - 3.0, 2.0, if es_inst { mezcla(0xFF121214, color, 0.25) } else { 0xFF121214 }, if es_inst { mezcla(color, 0xFF000000, 0.2) } else { 0xFF3A3A40 }, 1.0);
                if es_inst {
                    p.suave(false);
                    p.rect(cx0 + 3.0, y + 4.0, 2.0, FILA - 10.0, color);
                }
                p.texto(cx0 + if es_inst { 8.0 } else { 5.0 }, y, cw - 20.0, FILA - 2.0, t, if es_inst { 0xFFF0F0F2 } else { 0xFFB8B8BE }, 10.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
                if k.is_some() {
                    let (ax, ay) = (cx0 + cw - 9.0, y + FILA / 2.0 - 1.0);
                    p.poligono(&[ax - 3.0, ay - 1.5, ax + 3.0, ay - 1.5, ax, ay + 2.0], 0xFF8A8A90);
                }
            }
        }

        // Inserts.
        p.texto(cx0, d.ins_y, cw, ETIQ, "Inserts", 0xFF7A7A80, 9.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        let cadena = e.cadena(k);
        let (tira_el, elegidos) = &self.rust().elegidos;
        let n = cadena.len();
        let caben = d.n_ins;
        for s in 0..caben {
            let y = d.ins_y + ETIQ + s as f64 * FILA;
            let (bx, by, bw, bh) = (cx0, y, cw, FILA - 2.0);
            p.suave(true);
            if s < n && !(s == caben - 1 && n > caben) {
                let f = &cadena[s];
                let apagado = f.bypass.load(Relaxed);
                let el = *tira_el == k && elegidos.contains(&s);
                let (bg, borde) = if el { (mezcla(0xFF26262A, ACENTO, 0.22), ACENTO) } else { (0xFF27272B, 0xFF424248) };
                p.redondo(bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, 2.0, bg, borde, if el { 1.5 } else { 1.0 });
                p.suave(false);
                p.rect(bx + 2.0, by + 3.0, 3.0, bh - 6.0, if apagado { 0xFF55555A } else { color });
                p.texto(bx + 9.0, by, bw - 12.0, bh, &f.nombre(), if apagado { 0xFF6A6A70 } else { 0xFFE0E0E4 }, 10.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
            } else if s == caben - 1 && n > caben {
                p.redondo(bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, 2.0, 0xFF202024, 0xFF3A3A40, 1.0);
                p.texto(bx, by, bw, bh, &format!("+{} más…", n - s), 0xFF9A9AA0, 10.0, pt::NORMAL, pt::CENTRO);
            } else if s == n {
                p.redondo(bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, 2.0, 0xFF19191C, 0xFF38383E, 1.0);
                p.texto(bx, by, bw, bh, "+", 0xFF8A8A90, 12.0, pt::NORMAL, pt::CENTRO);
            } else {
                p.redondo(bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, 2.0, 0xFF18181A, 0, 0.0);
            }
        }

        // Envíos.
        if let (Some(ey), Some(k)) = (d.env_y, k) {
            p.texto(cx0, ey, cw, ETIQ, "Envíos", 0xFF7A7A80, 9.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
            let pi = &pistas[k];
            for s in 0..d.n_env {
                let y = ey + ETIQ + s as f64 * FILA;
                let (bx, by, bw, bh) = (cx0, y, cw, FILA - 2.0);
                p.suave(true);
                if let Some(&(dest, nivel)) = pi.envios.get(s) {
                    let modo = pi.modo_envio(s);
                    let apagado = modo & ENVIO_APAGADO != 0;
                    let c = pistas.get(dest).map_or(0xFF8A8A8A, |b| opaco(b.color));
                    p.redondo(bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, 2.0, 0xFF121214, 0xFF3A3A40, 1.0);
                    let lleno = (bw - 2.0) * engine::fader_pos(nivel) as f64;
                    p.redondo(bx + 1.0, by + 1.0, lleno, bh - 2.0, 1.5, con_alfa(c, if apagado { 0.15 } else { 0.42 }), 0, 0.0);
                    let nombre = pistas.get(dest).map_or("?".to_string(), |b| corto(&b.nombre, 9));
                    p.texto(bx + 5.0, by, bw - 10.0, bh, &nombre, if apagado { 0xFF6A6A70 } else { 0xFFE0E0E4 }, 10.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
                    let der = if modo & ENVIO_PRE != 0 { "PRE".to_string() } else { db_txt(nivel) };
                    p.texto(bx + 5.0, by, bw - 9.0, bh, &der, 0xFF9A9AA0, 9.0, pt::NORMAL, pt::DER | pt::CENTRO_V);
                } else if s == pi.envios.len() {
                    p.redondo(bx + 0.5, by + 0.5, bw - 1.0, bh - 1.0, 2.0, 0xFF19191C, 0xFF38383E, 1.0);
                    p.texto(bx, by, bw, bh, "+ envío", 0xFF8A8A90, 10.0, pt::NORMAL, pt::CENTRO);
                }
            }
        }
        drop(pistas);

        // Paneo: un arco desde arriba hacia el lado.
        let pan = params.pan.get();
        let (cx, cy, r) = (x0 + ancho / 2.0, d.pan_y, 10.0);
        p.suave(true);
        p.circulo(cx, cy, r, 0xFF2A2A2D, 0xFF0E0E0E, 1.0);
        p.arco(cx, cy, r + 3.0, 135.0, 270.0, 0xFF333336, 2.5);
        let ang = -90.0 + pan as f64 * 135.0;
        let (desde, largo): (f64, f64) = if pan >= 0.0 { (-90.0, ang + 90.0) } else { (ang, -90.0 - ang) };
        if largo.abs() > 0.5 {
            p.arco(cx, cy, r + 3.0, desde, largo, ACENTO, 2.5);
        }
        let rad = ang.to_radians();
        p.linea(cx, cy, cx + rad.cos() * (r - 3.0), cy + rad.sin() * (r - 3.0), 0xFFF0F0F0, 2.0);
        let pan_txt = if pan.abs() < 0.01 { "C".to_string() } else if pan < 0.0 { format!("L{:.0}", -pan * 100.0) } else { format!("R{:.0}", pan * 100.0) };
        p.texto(cx + r + 6.0, cy - 6.0, ancho / 2.0 - r - 8.0, 12.0, &pan_txt, 0xFF8A8A8A, 9.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);

        // Botones: cuadrados en fila.
        if k.is_some() {
            let b = [params.arm.load(Relaxed), params.monitor.load(Relaxed), params.mute.load(Relaxed), params.solo.load(Relaxed)];
            for (i, f) in BOTONES.iter().enumerate() {
                let (bx, bw) = Self::boton(x0, ancho, i);
                botones::cuadrado(p, bx, d.botones_y, bw, BOTON_H, *f, b[i]);
            }
        }

        // Escala (solo números), fader de consola y medidor.
        let (fy0, fy1) = Self::rango(d);
        let cx = Self::carril(x0, ancho);
        p.suave(false);
        for db in [6.0f32, 0.0, -6.0, -12.0, -24.0, -48.0] {
            let y = (fy1 - (fy1 - fy0) * pos_db(db) as f64).round();
            p.texto(x0 + 2.0, y - 6.0, cx - TAPA_W / 2.0 - x0 - 6.0, 12.0, &format!("{db:.0}").replace('-', "−"), if db == 0.0 { 0xFFB0B0B6 } else { 0xFF5E5E64 }, 9.0, pt::NORMAL, pt::DER | pt::CENTRO_V);
        }
        p.suave(true);
        p.redondo(cx - 2.5, fy0 - 4.0, 5.0, fy1 - fy0 + 8.0, 2.5, 0xFF060607, 0xFF34343A, 1.0);
        let pos = engine::fader_pos(params.gain.get()) as f64;
        let fy = fy1 - (fy1 - fy0) * pos;
        let (tx, ty) = (cx - TAPA_W / 2.0, fy - TAPA_H / 2.0);
        p.redondo(tx + 1.0, ty + 2.0, TAPA_W, TAPA_H, 3.0, 0x80000000, 0, 0.0);
        p.redondo(tx, ty, TAPA_W, TAPA_H, 3.0, 0xFF4A4A50, 0xFF101012, 1.0);
        p.suave(false);
        p.rect(tx + 2.0, ty + 2.0, TAPA_W - 4.0, TAPA_H / 2.0 - 3.0, 0xFF5E5E65);
        p.rect(tx + 2.0, fy + 1.0, TAPA_W - 4.0, TAPA_H / 2.0 - 3.0, 0xFF3C3C42);
        for i in 1..3 {
            let dd = i as f64 * 4.0;
            p.rect(tx + 4.0, fy - 2.0 - dd, TAPA_W - 8.0, 1.0, 0xFF2A2A2E);
            p.rect(tx + 4.0, fy + 1.0 + dd, TAPA_W - 8.0, 1.0, 0xFF2A2A2E);
        }
        p.rect(tx + 2.0, fy - 1.0, TAPA_W - 4.0, 2.0, 0xFFF2F2F2);

        // Medidor moderno: barra continua con degradé, sin rayitas, y el pico que cae.
        let nivel = match k {
            Some(k) => e.nivel(k),
            None => e.nivel_master.get(),
        };
        let pico = {
            let mut picos = self.rust().picos.borrow_mut();
            let i = k.unwrap_or(picos.len().saturating_sub(1));
            let pk = picos.get(i).copied().unwrap_or(0.0);
            let nuevo = if nivel >= pk { nivel } else { pk * 0.97 };
            if let Some(v) = picos.get_mut(i) {
                *v = nuevo;
            }
            nuevo
        };
        let mx = cx + TAPA_W / 2.0 + 8.0;
        let mw = 8.0;
        let alto = fy1 - fy0;
        p.suave(true);
        p.redondo(mx, fy0, mw, alto, 2.0, 0xFF0C0C0E, 0xFF26262B, 1.0);
        let db = if nivel > 0.0 { 20.0 * nivel.log10() } else { -100.0 };
        let f = pos_db(db.min(6.0)) as f64;
        p.suave(false);
        let mut y = 0.0;
        while y < alto * f {
            let paso = 2.0f64.min(alto * f - y);
            p.rect(mx + 1.5, fy1 - y - paso, mw - 3.0, paso, color_medidor((y + paso / 2.0) / alto));
            y += 2.0;
        }
        let dbp = if pico > 0.0 { 20.0 * pico.log10() } else { -100.0 };
        if dbp > -60.0 {
            let py = (fy1 - alto * pos_db(dbp.min(6.0)) as f64).round();
            p.rect(mx + 1.5, py, mw - 3.0, 1.5, if dbp > 0.0 { 0xFFF0473F } else { 0xFFEDEDED });
        }
        // Volumen y pico.
        p.suave(true);
        let vy = d.valor_y + 4.0;
        let mitad = (ancho - 14.0) / 2.0;
        p.redondo(x0 + 6.0, vy, mitad, 18.0, 2.0, 0xFF101012, 0, 0.0);
        p.texto(x0 + 6.0, vy, mitad, 18.0, &db_txt(params.gain.get()), con_alfa(ACENTO, 0.95), 10.0, pt::MEDIO, pt::CENTRO);
        p.redondo(x0 + 8.0 + mitad, vy, mitad, 18.0, 2.0, 0xFF101012, 0, 0.0);
        let pico_txt = if dbp <= -60.0 { "−∞".into() } else { format!("{dbp:.1}").replace('-', "−") };
        p.texto(x0 + 8.0 + mitad, vy, mitad, 18.0, &pico_txt, if dbp > 0.0 { 0xFFF0473F } else { 0xFF9A9AA0 }, 10.0, pt::NORMAL, pt::CENTRO);
    }

    fn con_params(e: &Estado, k: Tira, f: impl FnOnce(&engine::Params)) {
        match k {
            Some(k) => {
                if let Some(p) = e.pistas.borrow().get(k) {
                    f(&p.params);
                }
            }
            None => {
                if let Some(m) = &e.motor {
                    f(&m.master);
                }
            }
        }
    }

    fn menu(clave: String, opciones: Vec<(String, String)>) -> QString {
        let v: Vec<_> = opciones.into_iter().map(|(t, v)| json!({ "t": t, "v": v })).collect();
        QString::from(&json!({ "clave": clave, "opciones": v }).to_string())
    }

    fn clave(k: Tira) -> i64 {
        k.map_or(-1, |k| k as i64)
    }

    fn presionar(mut self: Pin<&mut Self>, x: f64, y: f64, mods: i32, derecho: bool) -> QString {
        let mut menu = QString::default();
        let mut elegidos = self.rust().elegidos.clone();
        let mut ancla = self.rust().ancla;
        let a = estado::con(|e| -> Option<Arrastre> {
            let (k, _x0, _ancho, z) = self.zona(e, x, y)?;
            if let Some(k) = k
                && e.elegida.get() != Some(k)
            {
                e.elegida.set(Some(k));
                e.tocar();
            }
            let kc = Self::clave(k);
            match z {
                Zona::Entrada => {
                    let k = k?;
                    let p = &e.pistas.borrow()[k];
                    // Pista de instrumento: abrir su instrumento.
                    if p.tipo == TipoPista::Instrumento {
                        menu = QString::from(&json!({ "instrumento": true }).to_string());
                        return None;
                    }
                    if p.bus {
                        return None;
                    }
                    let ich = e.motor.as_ref().map_or(2, |m| m.in_channels);
                    let mut v = vec![("Sin entrada".to_string(), "ninguna".to_string())];
                    v.extend((0..ich).step_by(2).filter(|c| c + 1 < ich).map(|c| (format!("In {}-{} (estéreo)", c + 1, c + 2), format!("e:{c}"))));
                    v.extend((0..ich).map(|c| (format!("In {} (mono)", c + 1), format!("m:{c}"))));
                    menu = Self::menu(format!("entrada:{kc}"), v);
                    None
                }
                Zona::Salida => {
                    let k = k?;
                    let pistas = e.pistas.borrow();
                    let mut v = vec![("Master".to_string(), "master".to_string())];
                    v.extend(pistas.iter().enumerate().filter(|(i, b)| b.bus && *i != k).map(|(i, b)| (b.nombre.clone(), i.to_string())));
                    v.push(("Nuevo bus".into(), "nuevo".into()));
                    menu = Self::menu(format!("salida:{kc}"), v);
                    None
                }
                Zona::Envio(i) => {
                    let k = k?;
                    let pistas = e.pistas.borrow();
                    let p = &pistas[k];
                    if i >= p.envios.len() {
                        let mut v: Vec<(String, String)> = pistas.iter().enumerate().filter(|(j, b)| b.bus && *j != k).map(|(j, b)| (format!("A {}", b.nombre), j.to_string())).collect();
                        v.push(("A un bus nuevo".into(), "nuevo".into()));
                        menu = Self::menu(format!("envio+:{kc}"), v);
                        return None;
                    }
                    if derecho {
                        let modo = p.modo_envio(i);
                        let v = vec![
                            (if modo & ENVIO_PRE != 0 { "Después del fader (post)" } else { "Antes del fader (pre)" }.to_string(), "pre".to_string()),
                            (if modo & ENVIO_APAGADO != 0 { "Encender" } else { "Apagar" }.to_string(), "apagar".to_string()),
                            ("A 0 dB".into(), "0db".into()),
                            ("Quitar".into(), "quitar".into()),
                        ];
                        menu = Self::menu(format!("envio:{kc}:{i}"), v);
                        return None;
                    }
                    e.paso(false);
                    Some(Arrastre::Envio { k, i, pos0: engine::fader_pos(p.envios[i].1), x0: x })
                }
                Zona::Insert(i) => {
                    let n = e.cadena(k).len();
                    if i >= n || (i == self.disp(e).n_ins - 1 && n > i + 1) {
                        if i == n && !derecho {
                            menu = QString::from(&json!({ "clave": format!("insert+:{kc}"), "efectos": true }).to_string());
                        }
                        return None;
                    }
                    // Elegir: clic solo, Ctrl suma o saca, Mayús un tramo desde el último.
                    let misma = elegidos.0 == k;
                    if mods & CTRL != 0 && misma {
                        if let Some(p) = elegidos.1.iter().position(|&j| j == i) {
                            elegidos.1.remove(p);
                        } else {
                            elegidos.1.push(i);
                        }
                        ancla = i;
                    } else if mods & MAYUS != 0 && misma && !elegidos.1.is_empty() {
                        elegidos.1 = (ancla.min(i)..=ancla.max(i)).collect();
                    } else if !(misma && elegidos.1.contains(&i)) {
                        elegidos = (k, vec![i]);
                        ancla = i;
                    }
                    elegidos.1.sort_unstable();
                    elegidos.1.dedup();
                    e.tocar();
                    if derecho {
                        let f = &e.cadena(k)[i];
                        let cuantos = elegidos.1.len();
                        let mut v = vec![
                            ("Abrir su ventana".to_string(), "abrir".to_string()),
                            (if f.bypass.load(Relaxed) { "Encender" } else { "Puentear" }.to_string(), "puentear".to_string()),
                            (if cuantos > 1 { format!("Copiar los {cuantos} a todas las pistas") } else { "Copiar a todas las pistas".into() }, "todas".to_string()),
                        ];
                        v.push((if cuantos > 1 { format!("Quitar los {cuantos}") } else { "Quitar".into() }, "quitar".into()));
                        menu = Self::menu(format!("insert:{kc}:{i}"), v);
                        return None;
                    }
                    (!elegidos.1.is_empty()).then_some(Arrastre::Insert { desde: k, x0: x, y0: y, movido: false })
                }
                Zona::Pan => {
                    e.paso(false);
                    let mut pan0 = 0.0;
                    Self::con_params(e, k, |p| pan0 = p.pan.get());
                    Some(Arrastre::Pan { k, pan0, y0: y })
                }
                Zona::Boton(i) => {
                    let k = k?;
                    let p = &e.pistas.borrow()[k];
                    let b = [&p.params.arm, &p.params.monitor, &p.params.mute, &p.params.solo][i];
                    b.fetch_xor(true, Relaxed);
                    e.tocar();
                    None
                }
                Zona::Fader => {
                    e.paso(false);
                    let mut pos0 = 0.0;
                    Self::con_params(e, k, |p| pos0 = engine::fader_pos(p.gain.get()));
                    Some(Arrastre::Fader { k, pos0, y0: y })
                }
                Zona::Nombre | Zona::Nada => None,
            }
        });
        // Un clic fuera de los inserts los deja de elegir.
        let en_insert = matches!(a, Some(Arrastre::Insert { .. })) || (menu.to_string().contains("\"insert:"));
        if !en_insert && !menu.to_string().contains("insert+") {
            elegidos.1.clear();
        }
        self.as_mut().rust_mut().elegidos = elegidos;
        self.as_mut().rust_mut().ancla = ancla;
        self.as_mut().rust_mut().arrastre = a;
        self.as_mut().redibujar();
        menu
    }

    fn arrastrar(mut self: Pin<&mut Self>, x: f64, y: f64, mods: i32) {
        let Some(a) = self.rust().arrastre else { return };
        let fino = if mods & MAYUS != 0 { 0.2 } else { 1.0 };
        let (fy0, fy1) = estado::con(|e| Self::rango(&self.disp(e)));
        match a {
            Arrastre::Insert { desde, x0, y0, movido } => {
                let movido = movido || (x - x0).hypot(y - y0) > 5.0;
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Insert { desde, x0, y0, movido });
                self.as_mut().rust_mut().raton = (x, y);
            }
            _ => estado::con(|e| {
                match a {
                    Arrastre::Fader { k, pos0, y0 } => {
                        let pos = (pos0 as f64 + (y0 - y) / (fy1 - fy0) * fino).clamp(0.0, 1.0) as f32;
                        Self::con_params(e, k, |p| p.gain.set(engine::fader_gain(pos)));
                    }
                    Arrastre::Pan { k, pan0, y0 } => {
                        let pan = (pan0 as f64 + (y0 - y) / 100.0 * fino).clamp(-1.0, 1.0) as f32;
                        Self::con_params(e, k, |p| p.pan.set(pan));
                    }
                    Arrastre::Envio { k, i, pos0, x0 } => {
                        let pos = (pos0 as f64 + (x - x0) / (TIRA - 12.0) * fino).clamp(0.0, 1.0) as f32;
                        if let Some(p) = e.pistas.borrow_mut().get_mut(k)
                            && let Some(s) = p.envios.get_mut(i)
                        {
                            s.1 = engine::fader_gain(pos);
                        }
                        e.reconstruir();
                    }
                    Arrastre::Insert { .. } => {}
                }
                e.cambio();
            }),
        }
        self.as_mut().redibujar();
    }

    fn soltar(mut self: Pin<&mut Self>, x: f64, y: f64, mods: i32) {
        let a = self.as_mut().rust_mut().arrastre.take();
        if let Some(Arrastre::Insert { desde, movido: true, .. }) = a {
            let sel = self.rust().elegidos.1.clone();
            let nuevos = estado::con(|e| -> Option<(Tira, Vec<usize>)> {
                let (t, _, _) = self.tira_en(e, x)?;
                let d = self.disp(e);
                let n_dest = e.cadena(t).len();
                let pos = ((y - d.ins_y - ETIQ) / FILA).floor();
                let pos = if pos < 0.0 || pos >= d.n_ins as f64 { n_dest } else { (pos as usize).min(n_dest) };
                let origen = e.cadena(desde);
                let fx: Vec<Arc<engine::Fx>> = sel.iter().filter_map(|&i| origen.get(i).cloned()).collect();
                if fx.is_empty() {
                    return None;
                }
                e.paso(false);
                let copiar = t != desde || mods & CTRL != 0;
                if copiar {
                    let sr = e.sr();
                    let copias: Vec<Arc<engine::Fx>> = fx.iter().filter_map(|f| nucleo::cancion::fx_de(&nucleo::cancion::estado_fx(f), sr)).collect();
                    let n = copias.len();
                    e.cambiar_cadena(t, |c| {
                        for (j, f) in copias.into_iter().enumerate() {
                            c.insert((pos + j).min(c.len()), f);
                        }
                    });
                    let nombre = t.and_then(|t| e.pistas.borrow().get(t).map(|p| p.nombre.clone())).unwrap_or_else(|| "Master".into());
                    e.avisar(if n == 1 { format!("Efecto copiado a «{nombre}»") } else { format!("{n} efectos copiados a «{nombre}»") });
                    e.cambio();
                    Some((t, (pos..pos + n).collect()))
                } else {
                    // Mover dentro de la misma tira: se sacan y se ponen donde cayeron.
                    let antes = sel.iter().filter(|&&i| i < pos).count();
                    let n = fx.len();
                    e.cambiar_cadena(t, |c| {
                        for &i in sel.iter().rev() {
                            if i < c.len() {
                                c.remove(i);
                            }
                        }
                        let p = (pos - antes).min(c.len());
                        for (j, f) in fx.into_iter().enumerate() {
                            c.insert(p + j, f);
                        }
                    });
                    e.cambio();
                    let p = pos - antes;
                    Some((t, (p..p + n).collect()))
                }
            });
            if let Some(n) = nuevos {
                self.as_mut().rust_mut().elegidos = n;
            }
        }
        if matches!(a, Some(Arrastre::Envio { .. }) | Some(Arrastre::Fader { .. })) {
            estado::con(|e| e.reconstruir());
        }
        self.as_mut().redibujar();
    }

    /// Doble clic: el fader a 0 dB, el paneo al centro, el envío a 0 dB o abrir el insert.
    fn doble(mut self: Pin<&mut Self>, x: f64, y: f64) -> QString {
        let r = estado::con(|e| -> Option<String> {
            let (k, _, _, z) = self.zona(e, x, y)?;
            match z {
                Zona::Pan => {
                    e.paso(false);
                    Self::con_params(e, k, |p| p.pan.set(0.0));
                }
                Zona::Fader => {
                    e.paso(false);
                    Self::con_params(e, k, |p| p.gain.set(1.0));
                }
                Zona::Envio(i) => {
                    let k = k?;
                    e.paso(false);
                    if let Some(s) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.envios.get_mut(i)) {
                        s.1 = 1.0;
                    }
                    e.reconstruir();
                }
                Zona::Insert(i) if i < e.cadena(k).len() => {
                    return Some(json!({ "master": k.is_none(), "indice": i }).to_string());
                }
                _ => return None,
            }
            e.cambio();
            None
        });
        self.as_mut().redibujar();
        r.map(|t| QString::from(&t)).unwrap_or_default()
    }

    fn elegir(mut self: Pin<&mut Self>, clave: &QString, valor: &QString) -> QString {
        let (clave, valor) = (clave.to_string(), valor.to_string());
        let partes: Vec<&str> = clave.split(':').collect();
        let tira = |s: &str| -> Tira { s.parse::<i64>().ok().filter(|&k| k >= 0).map(|k| k as usize) };
        let mut abrir = None;
        let sel = self.rust().elegidos.1.clone();
        estado::con(|e| {
            match (partes.first().copied().unwrap_or(""), partes.get(1).map(|s| tira(s)), partes.get(2).and_then(|s| s.parse::<usize>().ok())) {
                ("entrada", Some(Some(k)), _) => {
                    let ent = match valor.split_once(':') {
                        Some(("m", n)) => n.parse().ok().map(EntradaAudio::Mono),
                        Some(("e", n)) => n.parse().ok().map(EntradaAudio::Estereo),
                        _ => Some(EntradaAudio::Ninguna),
                    };
                    if let Some(ent) = ent {
                        e.paso(false);
                        if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                            p.entrada = ent;
                        }
                        e.reconstruir();
                    }
                }
                ("salida", Some(Some(k)), _) => {
                    e.paso(false);
                    let destino = match valor.as_str() {
                        "master" => None,
                        "nuevo" => Some(nuevo_bus(e)),
                        v => v.parse().ok(),
                    };
                    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                        p.salida = destino;
                    }
                    e.reconstruir();
                }
                ("envio+", Some(Some(k)), _) => {
                    e.paso(false);
                    let destino = if valor == "nuevo" { Some(nuevo_bus(e)) } else { valor.parse().ok() };
                    if let Some(d) = destino
                        && let Some(p) = e.pistas.borrow_mut().get_mut(k)
                    {
                        p.envios.push((d, engine::fader_gain(pos_db(-6.0))));
                        p.envios_modo.resize(p.envios.len(), 0);
                    }
                    e.reconstruir();
                }
                ("envio", Some(Some(k)), Some(i)) => {
                    e.paso(false);
                    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                        match valor.as_str() {
                            "pre" => p.alternar_envio(i, ENVIO_PRE),
                            "apagar" => p.alternar_envio(i, ENVIO_APAGADO),
                            "0db" => {
                                if let Some(s) = p.envios.get_mut(i) {
                                    s.1 = 1.0;
                                }
                            }
                            "quitar" => p.quitar_envio(i),
                            _ => {}
                        }
                    }
                    e.reconstruir();
                }
                ("insert+", Some(k), _) => {
                    if let Some(n) = valor.parse::<usize>().ok() {
                        e.agregar_efecto(k, n, None);
                    }
                }
                ("insert", Some(k), Some(i)) => {
                    let cadena = e.cadena(k);
                    let sel: Vec<usize> = if sel.contains(&i) { sel.clone() } else { vec![i] };
                    match valor.as_str() {
                        "abrir" => abrir = Some((k, i)),
                        "puentear" => {
                            e.paso(false);
                            if let Some(f) = cadena.get(i) {
                                f.bypass.fetch_xor(true, Relaxed);
                            }
                        }
                        "quitar" => {
                            e.paso(false);
                            e.cambiar_cadena(k, |c| {
                                for &j in sel.iter().rev() {
                                    if j < c.len() {
                                        c.remove(j);
                                    }
                                }
                            });
                        }
                        "todas" => {
                            e.paso(false);
                            let sr = e.sr();
                            let fx: Vec<_> = sel.iter().filter_map(|&j| cadena.get(j)).map(|f| nucleo::cancion::estado_fx(f)).collect();
                            let destinos: Vec<usize> = visibles(e).into_iter().filter(|&j| Some(j) != k).collect();
                            for &j in &destinos {
                                let copias: Vec<Arc<engine::Fx>> = fx.iter().filter_map(|s| nucleo::cancion::fx_de(s, sr)).collect();
                                if let Some(p) = e.pistas.borrow_mut().get_mut(j) {
                                    p.fx.extend(copias);
                                }
                            }
                            e.reconstruir();
                            e.avisar(format!("Copiado a {} pistas", destinos.len()));
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            e.cambio();
        });
        if valor == "quitar" && clave.starts_with("insert:") {
            self.as_mut().rust_mut().elegidos.1.clear();
        }
        self.as_mut().redibujar();
        abrir.map(|(k, i): (Tira, usize)| QString::from(&json!({ "master": k.is_none(), "indice": i }).to_string())).unwrap_or_default()
    }

    fn soltar_en(mut self: Pin<&mut Self>, x: f64, y: f64, dato: &QString) {
        let dato = dato.to_string();
        estado::con(|e| {
            let Some((k, _, _)) = self.tira_en(e, x) else { return };
            if let Some(n) = dato.strip_prefix("efecto:").and_then(|n| n.parse::<usize>().ok()) {
                let d = self.disp(e);
                let n_dest = e.cadena(k).len();
                let pos = ((y - d.ins_y - ETIQ) / FILA).floor();
                let pos = (pos >= 0.0 && pos < d.n_ins as f64).then(|| (pos as usize).min(n_dest));
                e.agregar_efecto(k, n, pos);
            } else {
                e.avisar("En el mixer se pueden soltar efectos");
            }
        });
        self.as_mut().redibujar();
    }

    fn ayuda(&self, x: f64, y: f64) -> QString {
        let t = estado::con(|e| {
            let Some((k, _, _, z)) = self.zona(e, x, y) else { return String::new() };
            match z {
                Zona::Entrada if k.is_some_and(|k| e.pistas.borrow().get(k).is_some_and(|p| p.tipo == TipoPista::Instrumento)) => "Instrumento: clic para abrirlo".into(),
                Zona::Entrada => "Entrada: de dónde graba la pista".into(),
                Zona::Salida => "Salida: al Master o a un bus".into(),
                Zona::Insert(i) if i < e.cadena(k).len() => "Clic: elegir (Ctrl/Mayús: varios) · arrastrar a otra pista: copiar · doble clic: abrir".into(),
                Zona::Insert(i) if i == e.cadena(k).len() => "Agregar un efecto".into(),
                Zona::Envio(i) => {
                    let n = k.and_then(|k| e.pistas.borrow().get(k).map(|p| p.envios.len())).unwrap_or(0);
                    if i >= n { "Mandar a un bus".into() } else { "Arrastrar de lado: nivel · doble clic: 0 dB · clic derecho: opciones".into() }
                }
                Zona::Pan => "Paneo (doble clic: centro)".into(),
                Zona::Boton(i) => BOTONES[i].ayuda().into(),
                Zona::Fader => "Volumen (doble clic: 0 dB · Mayús: fino)".into(),
                _ => String::new(),
            }
        });
        QString::from(&t)
    }

    fn rueda(mut self: Pin<&mut Self>, dx: f64, dy: f64) {
        let paso = if dx.abs() > dy.abs() { -dx } else { -dy };
        let tope = (*self.ancho_total() - (self.width() - MASTER)).max(0.0);
        let d = (*self.despl() + paso / 120.0 * TIRA).clamp(0.0, tope);
        self.as_mut().set_despl(d);
        self.as_mut().redibujar();
    }
}
