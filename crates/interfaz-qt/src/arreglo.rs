//! El arreglo de QUANTUM en Qt Quick, pintado desde Rust en un solo lienzo: la regla de compases
//! (con el bucle y los marcadores), las cabeceras de pista (color, nombre, botones redondos y
//! fader), los carriles con la rejilla y las regiones (ondas de audio y notas MIDI).
//!
//! El cursor de reproducción no se pinta acá: es un rectángulo de QML que solo se mueve (así
//! seguir la reproducción no vuelve a dibujar todo). El lienzo se vuelve a pintar solo cuando
//! cambia la canción, el scroll, el zoom o el tamaño.
//!
//! Edición con el mouse:
//! - Regiones: mover (también a otra pista del mismo tipo), recortar los bordes, fundidos desde
//!   las manijas de arriba, estirar sin cambiar el tono desde la esquina de abajo a la derecha y la
//!   línea de ganancia.
//! - Herramientas: puntero, cuchilla (corta donde se hace clic) y goma (borra).
//! - Regla: clic lleva el cursor, arrastrar marca el bucle; en la fila de marcadores, doble clic
//!   agrega uno, se arrastran y el clic derecho abre su menú.
//! - Cabeceras: arrastrar el nombre reordena, el borde de abajo cambia el alto.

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

    unsafe extern "C++Qt" {
        include!(<QtQuick/QQuickPaintedItem>);
        #[qobject]
        type QQuickPaintedItem;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QQuickPaintedItem]
        #[qproperty(f64, zoom)]
        #[qproperty(f64, desde)]
        #[qproperty(f64, despl)]
        #[qproperty(f64, alto_total, cxx_name = "altoTotal")]
        #[qproperty(f64, duracion)]
        #[qproperty(f64, cabecera)]
        #[qproperty(f64, regla)]
        #[qproperty(bool, seguir)]
        #[qproperty(QString, ayuda)]
        #[qproperty(i32, cursor)]
        #[qproperty(i32, herramienta)]
        #[qproperty(bool, iman)]
        #[qproperty(i32, rejilla)]
        #[qproperty(QString, menu)]
        #[qproperty(QString, menu_texto, cxx_name = "menuTexto")]
        type Arreglo = super::ArregloRust;

        #[cxx_override]
        unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter);

        #[inherit]
        fn update(self: Pin<&mut Self>, rect: &QRect);
        #[inherit]
        fn width(self: &Self) -> f64;
        #[inherit]
        fn height(self: &Self) -> f64;

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>, reproduciendo: bool, segundos: f64);
        #[qinvokable]
        fn repintar(self: Pin<&mut Self>);
        #[qinvokable]
        fn presionar(self: Pin<&mut Self>, x: f64, y: f64, boton: i32, mods: i32, reproduciendo: bool);
        #[qinvokable]
        fn arrastrar(self: Pin<&mut Self>, x: f64, y: f64, mods: i32);
        #[qinvokable]
        fn soltar(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn doble(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn rueda(self: Pin<&mut Self>, x: f64, dx: f64, dy: f64, mods: i32);
        #[qinvokable]
        fn mirar(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn accion(self: Pin<&mut Self>, nombre: &QString, texto: &QString);
        #[qinvokable]
        #[cxx_name = "ponerHerramienta"]
        fn poner_herramienta(self: Pin<&mut Self>, h: i32);
        #[qinvokable]
        #[cxx_name = "ponerIman"]
        fn poner_iman(self: Pin<&mut Self>, si: bool);
        #[qinvokable]
        #[cxx_name = "ponerRejilla"]
        fn poner_rejilla(self: Pin<&mut Self>, paso: i32);
        #[qinvokable]
        #[cxx_name = "xDe"]
        fn x_de(self: &Self, segundos: f64) -> f64;
    }

    // Qt Quick crea el ítem sin padre (QML lo pone después).
    impl cxx_qt::Constructor<()> for Arreglo {}
}

impl cxx_qt::Constructor<()> for qobject::Arreglo {
    type BaseArguments = ();
    type InitializeArguments = ();
    type NewArguments = ();
    fn route_arguments(_: ()) -> ((), (), ()) {
        ((), (), ())
    }
    fn new(_: ()) -> ArregloRust {
        ArregloRust::default()
    }
}

use crate::botones::{self, Funcion};
use crate::estado::{self, Estado};
use crate::pintor::{self as pt, Pintor, con_alfa, mezcla, opaco};
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QPainter, QRect, QString};
use std::sync::atomic::Ordering::Relaxed;

const COMPASES: f64 = 26.0;
const MARCAS: f64 = 20.0;
const R_BOTON: f64 = 10.0;
const PASO_BOTON: f64 = 25.0;
const BOTONES: [Funcion; 5] = [Funcion::Grabar, Funcion::Entrada, Funcion::Mute, Funcion::Solo, Funcion::Automatizacion];
/// El botón de las tomas va después de los redondos (solo si la pista tiene tomas).
const TOMAS_ANCHO: f64 = 34.0;
/// Ancho de los bordes de una región que la recortan.
const BORDE: f64 = 6.0;
/// Alto de la barra del título de una región.
const TITULO: f64 = 15.0;
/// Ganancia de la región: de −48 a +12 dB.
const GAN_MIN: f64 = -48.0;
const GAN_MAX: f64 = 12.0;

const FONDO_CARRIL: u32 = 0xFF161616;
const FONDO_CABECERA: u32 = 0xFF1E1E1E;
const FONDO_REGLA: u32 = 0xFF1B1B1B;
const LINEA: u32 = 0xFF0C0C0C;
const ACENTO: u32 = 0xFFF0862D;
const TEXTO: u32 = 0xFFE4E4E4;
const TEXTO_SUAVE: u32 = 0xFF9A9A9A;

const MAYUS: i32 = 0x0200_0000;
const CTRL: i32 = 0x0400_0000;

/// Formas del puntero de Qt.
const PUNTERO: i32 = 0;
const CRUZ: i32 = 2;
const VERTICAL: i32 = 5;
const HORIZONTAL: i32 = 6;
const DIAGONAL: i32 = 8;
const PARTIR_V: i32 = 11;
const MANO: i32 = 13;
const ARRASTRAR: i32 = 18;

/// Qué parte de una región está bajo el mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modo {
    Mover,
    Inicio,
    Fin,
    FundidoEntrada,
    FundidoSalida,
    Estirar,
    Ganancia,
}

#[derive(Clone)]
enum Arrastre {
    /// En la fila de compases: un clic lleva el cursor, arrastrar marca el bucle.
    Regla { s0: f64, movido: bool },
    Marca { i: usize, agarre: f64 },
    Fader { k: usize, pos0: f32, x0: f64 },
    /// Editando la región `j` de la pista `k` desde `modo`; `original` es como estaba al empezar.
    Region { k: usize, j: usize, modo: Modo, original: engine::Clip, s0: f64, y0: f64, movida: bool },
    Reordenar { k: usize, y0: f64, destino: Option<usize> },
    Alto { k: usize, h0: f32, y0: f64 },
    /// Moviendo el punto `i` de la automatización de la pista `k` (en su fila de alto `h`).
    Auto { k: usize, i: usize, y0: f64, h: f64 },
}

/// Sobre qué se abrió el menú.
#[derive(Clone, Copy, Debug)]
enum Objetivo {
    Nada,
    Region(usize, usize),
    Pista(usize),
    Marca(usize),
    Fondo,
    Grupo(usize, usize),
    Carpeta(usize),
    Toma(usize, usize),
}

pub struct ArregloRust {
    zoom: f64,
    desde: f64,
    despl: f64,
    alto_total: f64,
    duracion: f64,
    cabecera: f64,
    regla: f64,
    seguir: bool,
    ayuda: QString,
    cursor: i32,
    herramienta: i32,
    iman: bool,
    rejilla: i32,
    menu: QString,
    menu_texto: QString,
    pintada: u64,
    arrastre: Option<Arrastre>,
    cuadros: u32,
    /// La región bajo el mouse (se le ven las manijas).
    sobre: Option<(usize, usize)>,
    /// Largo nuevo de la región que se estira (se procesa al soltar).
    estirado: Option<u64>,
    objetivo: Objetivo,
    /// La y donde iría la pista que se reordena (una línea naranja).
    linea_destino: Option<f64>,
}

impl Default for ArregloRust {
    fn default() -> Self {
        Self {
            zoom: 40.0,
            desde: 0.0,
            despl: 0.0,
            alto_total: 0.0,
            duracion: 60.0,
            cabecera: 220.0,
            regla: COMPASES + MARCAS,
            seguir: true,
            ayuda: QString::default(),
            cursor: 0,
            herramienta: 0,
            iman: true,
            rejilla: 4,
            menu: QString::default(),
            menu_texto: QString::default(),
            pintada: u64::MAX,
            arrastre: None,
            cuadros: 0,
            sobre: None,
            estirado: None,
            objetivo: Objetivo::Nada,
            linea_destino: None,
        }
    }
}

struct Cab {
    nombre_y: f64,
    botones_y: f64,
    botones_x0: f64,
    fader_y: Option<f64>,
}

impl Cab {
    fn de(y0: f64, h: f64, ancho: f64) -> Self {
        if h < 52.0 {
            let cy = y0 + h / 2.0;
            Cab { nombre_y: cy, botones_y: cy, botones_x0: ancho - 12.0 - R_BOTON - PASO_BOTON * (BOTONES.len() - 1) as f64, fader_y: None }
        } else {
            Cab { nombre_y: y0 + 15.0, botones_y: y0 + 39.0, botones_x0: 22.0, fader_y: (h >= 66.0).then_some(y0 + 63.0) }
        }
    }
    fn boton_x(&self, i: usize) -> f64 {
        self.botones_x0 + i as f64 * PASO_BOTON
    }
}

fn encendido(p: &nucleo::pista::Pista, f: Funcion) -> bool {
    match f {
        Funcion::Grabar => p.params.arm.load(Relaxed),
        Funcion::Entrada => p.params.monitor.load(Relaxed),
        Funcion::Mute => p.params.mute.load(Relaxed),
        Funcion::Solo => p.params.solo.load(Relaxed),
        Funcion::Efectos => !p.fx.is_empty(),
        Funcion::Automatizacion => p.auto_visible,
    }
}

fn alternar(p: &mut nucleo::pista::Pista, f: Funcion) {
    if f == Funcion::Automatizacion {
        p.auto_visible = !p.auto_visible;
        return;
    }
    let b = match f {
        Funcion::Grabar => &p.params.arm,
        Funcion::Entrada => &p.params.monitor,
        Funcion::Mute => &p.params.mute,
        Funcion::Solo => &p.params.solo,
        _ => return,
    };
    b.fetch_xor(true, Relaxed);
}

fn fin_cancion(e: &Estado) -> f64 {
    let sr = e.sr() as f64;
    e.pistas.borrow().iter().flat_map(|p| p.clips.iter()).map(|c| (c.start + c.len) as f64 / sr).fold(0.0, f64::max)
}

/// La y de la línea de ganancia de una región (arriba +12 dB, abajo −48 dB).
fn y_ganancia(ry: f64, rh: f64, gain: f32) -> f64 {
    let db = if gain <= 0.0 { GAN_MIN } else { (20.0 * (gain as f64).log10()).clamp(GAN_MIN, GAN_MAX) };
    let t = (db - GAN_MIN) / (GAN_MAX - GAN_MIN);
    ry + rh - 5.0 - t * (rh - TITULO - 9.0).max(4.0)
}

/// Automatización: el valor (0..1 volumen, −1..1 paneo) en la y de una fila y al revés.
fn valor_auto(param: u8, y: f64, y0: f64, h: f64) -> f32 {
    let n = (1.0 - (y - y0 - 18.0) / (h - 24.0)).clamp(0.0, 1.0) as f32;
    if param == 1 { n * 2.0 - 1.0 } else { n }
}
fn y_auto(param: u8, v: f32, y0: f64, h: f64) -> f64 {
    let n = if param == 1 { (v + 1.0) / 2.0 } else { v } as f64;
    y0 + 18.0 + (1.0 - n.clamp(0.0, 1.0)) * (h - 24.0)
}

/// Doce colores para los marcadores y las pistas (0xRRGGBB).
pub const COLORES: [u32; 12] = [0xF0862D, 0xE5484D, 0xE54D8C, 0xA06CF0, 0x6E7BF2, 0x3E9BF5, 0x2FB8C9, 0x37B87A, 0x7CC24A, 0xD6C13A, 0xB08A5B, 0x8A8F99];

enum Hecho {
    Nada,
    Arrastre(Arrastre),
    Menu(&'static str, Objetivo),
}

impl qobject::Arreglo {
    fn ancho_tiempo(&self) -> f64 {
        (self.width() - self.cabecera).max(1.0)
    }

    fn x_de(&self, segundos: f64) -> f64 {
        self.cabecera + (segundos - self.desde) * self.zoom
    }

    fn seg_de(&self, x: f64) -> f64 {
        self.desde + (x - self.cabecera) / self.zoom
    }

    fn redibujar(mut self: Pin<&mut Self>) {
        self.as_mut().update(&QRect::default());
    }

    fn repintar(mut self: Pin<&mut Self>) {
        self.as_mut().redibujar();
    }

    fn actualizar(mut self: Pin<&mut Self>, reproduciendo: bool, segundos: f64) {
        let (version, alto, dur, herramienta, iman, rejilla) = estado::con(|e| {
            e.recibir_procesos();
            let alto = nucleo::pista::alto_total(&e.pistas.borrow(), &e.carpetas.borrow());
            (e.version.get(), alto, fin_cancion(e), e.herramienta.get() as i32, e.iman.get(), e.rejilla.get() as i32)
        });
        if *self.herramienta() != herramienta {
            self.as_mut().set_herramienta(herramienta);
        }
        if *self.iman() != iman {
            self.as_mut().set_iman(iman);
        }
        if *self.rejilla() != rejilla {
            self.as_mut().set_rejilla(rejilla);
        }
        if version != self.rust().pintada {
            self.as_mut().rust_mut().pintada = version;
            if (*self.alto_total() - alto).abs() > 0.5 {
                self.as_mut().set_alto_total(alto);
            }
            let dur = (dur + 30.0).max(60.0);
            if (*self.duracion() - dur).abs() > 0.5 {
                self.as_mut().set_duracion(dur);
            }
            self.as_mut().redibujar();
        }
        if reproduciendo {
            let n = self.rust().cuadros + 1;
            self.as_mut().rust_mut().cuadros = n;
            if n % 3 == 0 {
                let r = QRect::new(0, *self.regla() as i32, *self.cabecera() as i32, self.height() as i32);
                self.as_mut().update(&r);
            }
        }
        if reproduciendo && *self.seguir() && self.rust().arrastre.is_none() {
            let visible = self.ancho_tiempo() / self.zoom;
            let desde = *self.desde();
            if segundos > desde + visible * 0.95 || segundos < desde {
                self.as_mut().set_desde((segundos - visible * 0.05).max(0.0));
                self.as_mut().redibujar();
            }
        }
    }

    unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter) {
        let Some(mut p) = (unsafe { Pintor::de(painter) }) else { return };
        let (w, h) = (self.width(), self.height());
        estado::con(|e| self.pintar(&mut p, e, w, h));
    }

    fn pintar(&self, p: &mut Pintor, e: &Estado, w: f64, h: f64) {
        let cab = self.cabecera;
        let regla = self.regla;
        let sr = e.sr() as f64;
        let pistas = e.pistas.borrow();
        let carpetas = e.carpetas.borrow();
        let (filas, filas_carpeta) = nucleo::pista::disposicion(&pistas, &carpetas);
        let elegida = e.elegida.get();
        p.suave(false);
        p.rect(0.0, 0.0, w, h, FONDO_CARRIL);

        p.guardar();
        p.recortar(cab, regla, w - cab, h - regla);
        for (k, (pi, &(y, alto))) in pistas.iter().zip(&filas).enumerate() {
            if alto <= 0.0 {
                continue;
            }
            let y0 = regla + y - self.despl;
            if y0 > h || y0 + alto < regla {
                continue;
            }
            let fondo = if Some(k) == elegida { mezcla(FONDO_CARRIL, opaco(pi.color), 0.06) } else { FONDO_CARRIL };
            p.rect(cab, y0, w - cab, alto, fondo);
            p.rect(cab, y0 + alto - 1.0, w - cab, 1.0, LINEA);
        }
        self.pintar_rejilla(p, e, w, h);
        p.suave(true);
        for (k, (pi, &(y, alto))) in pistas.iter().zip(&filas).enumerate() {
            if alto <= 0.0 {
                continue;
            }
            let y0 = regla + y - self.despl;
            if y0 > h || y0 + alto < regla {
                continue;
            }
            for (j, c) in pi.clips.iter().enumerate() {
                let mut fin = c.start + c.len;
                let estirada = matches!(&self.arrastre, Some(Arrastre::Region { k: kk, j: jj, modo: Modo::Estirar, .. }) if *kk == k && *jj == j);
                if estirada && let Some(l) = self.estirado {
                    fin = c.start + l;
                }
                let (x0, x1) = (self.x_de(c.start as f64 / sr), self.x_de(fin as f64 / sr));
                if x1 < cab || x0 > w {
                    continue;
                }
                let activa = c.selected || self.sobre == Some((k, j));
                self.region(p, c, pi.color, x0, x1, y0 + 2.0, alto - 4.0, sr, Some(k) == elegida, activa, estirada);
            }
            if pi.tomas_visibles {
                self.tomas(p, pi, y0 + alto, w, sr);
            }
            if pi.auto_visible {
                self.automatizacion(p, e, pi, y0, alto, w, sr);
            }
        }
        p.restaurar();

        for &(ci, y) in &filas_carpeta {
            let y0 = regla + y - self.despl;
            let Some(c) = carpetas.get(ci) else { continue };
            let alto = nucleo::pista::ALTO_CARPETA as f64;
            p.suave(false);
            p.rect(0.0, y0, w, alto, mezcla(0xFF1A1A1A, opaco(c.color), 0.18));
            p.rect(0.0, y0 + alto - 1.0, w, 1.0, LINEA);
            p.texto(12.0, y0, cab - 20.0, alto, &format!("{} {}", if c.plegada { "▸" } else { "▾" }, c.nombre), TEXTO, 12.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
        }

        p.guardar();
        p.recortar(0.0, regla, cab, h - regla);
        for (k, (pi, &(y, alto))) in pistas.iter().zip(&filas).enumerate() {
            if alto <= 0.0 {
                continue;
            }
            let y0 = regla + y - self.despl;
            if y0 > h || y0 + alto < regla {
                continue;
            }
            self.cabecera_pista(p, pi, y0, alto, Some(k) == elegida);
            if pi.tomas_visibles {
                let at = pi.alto_toma as f64;
                for t in 0..pi.tomas.len() {
                    let ty = y0 + alto + t as f64 * at;
                    p.suave(false);
                    p.rect(0.0, ty, cab, at, 0xFF191919);
                    p.rect(0.0, ty, 5.0, at, con_alfa(opaco(pi.color), 0.5));
                    p.rect(0.0, ty + at - 1.0, cab, 1.0, LINEA);
                    p.texto(14.0, ty, cab - 30.0, at, &format!("Toma {}", t + 1), TEXTO_SUAVE, 11.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
                }
            }
            // El comienzo de cada grupo: una línea de su color y la etiqueta con su nombre.
            if let Some(g) = pi.grupo
                && (k == 0 || pistas[k - 1].grupo != Some(g))
                && let Some(grupo) = e.grupos.borrow().get(g)
            {
                let color = opaco(grupo.color);
                p.suave(false);
                p.rect(0.0, y0, w, 2.0, color);
                let nombre = format!("▣ {}", grupo.nombre.to_uppercase());
                let ancho = (p.ancho_texto(&nombre, 9.5, pt::MEDIO) + 12.0).min(cab - 100.0);
                p.suave(true);
                p.redondo(cab - ancho - 10.0, y0 + 3.0, ancho, 14.0, 2.0, color, 0, 0.0);
                p.texto(cab - ancho - 4.0, y0 + 3.0, ancho - 8.0, 14.0, &nombre, 0xFF141414, 9.5, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
            }
        }
        p.restaurar();
        p.suave(false);
        p.rect(cab - 1.0, regla, 1.0, h - regla, LINEA);
        if let Some(y) = self.linea_destino {
            p.rect(0.0, y - 1.0, w, 3.0, ACENTO);
        }

        self.regla_compases(p, e, w);

        if pistas.is_empty() {
            p.texto(cab, regla, w - cab, h - regla, "Sin pistas: clic derecho para agregar una", TEXTO_SUAVE, 14.0, pt::NORMAL, pt::CENTRO);
        }
    }

    fn pintar_rejilla(&self, p: &mut Pintor, e: &Estado, w: f64, h: f64) {
        let bpm = e.bpm.get() as f64;
        let (n, d) = e.metrica.get();
        let tiempo = 60.0 / bpm * 4.0 / d as f64;
        let compas = tiempo * n as f64;
        let paso = 60.0 / bpm * 4.0 / e.rejilla.get().max(1) as f64;
        let (t0, t1) = (self.desde, self.seg_de(w));
        for (dur, alfa, minimo) in [(paso, 0.035, 8.0), (tiempo, 0.055, 6.0), (compas, 0.085, 4.0)] {
            if dur * self.zoom < minimo {
                continue;
            }
            let mut i = (t0 / dur).floor().max(0.0);
            while i * dur <= t1 {
                let x = self.x_de(i * dur).round();
                p.rect(x, self.regla, 1.0, h - self.regla, con_alfa(0xFFFFFFFF, alfa));
                i += 1.0;
            }
        }
    }

    fn regla_compases(&self, p: &mut Pintor, e: &Estado, w: f64) {
        let cab = self.cabecera;
        p.suave(false);
        p.rect(0.0, 0.0, w, self.regla, FONDO_REGLA);
        p.rect(0.0, self.regla - 1.0, w, 1.0, LINEA);
        p.rect(cab, COMPASES, w - cab, 1.0, 0xFF262626);
        if let Some(m) = &e.motor {
            let sr = m.sample_rate as f64;
            let (a, b) = (m.loop_start.load(Relaxed) as f64 / sr, m.loop_end.load(Relaxed) as f64 / sr);
            if b > a {
                let (x0, x1) = (self.x_de(a).max(cab), self.x_de(b).min(w));
                if x1 > x0 {
                    let on = m.looping.load(Relaxed);
                    p.rect(x0, 0.0, x1 - x0, COMPASES, con_alfa(ACENTO, if on { 0.28 } else { 0.10 }));
                    p.rect(x0, COMPASES - 2.0, x1 - x0, 2.0, con_alfa(ACENTO, if on { 1.0 } else { 0.4 }));
                }
            }
        }
        let bpm = e.bpm.get() as f64;
        let (n, d) = e.metrica.get();
        let compas = 60.0 / bpm * 4.0 / d as f64 * n as f64;
        let px = compas * self.zoom;
        let cada = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0].into_iter().find(|c| c * px >= 36.0).unwrap_or(128.0);
        let mut i = (self.desde / compas / cada).floor().max(0.0) * cada;
        let fin = self.seg_de(w);
        while i * compas <= fin {
            let x = self.x_de(i * compas);
            if x >= cab - 1.0 {
                p.rect(x.round(), 12.0, 1.0, COMPASES - 12.0, 0xFF5A5A5A);
                p.texto(x + 4.0, 2.0, 40.0, 14.0, &format!("{}", i as i64 + 1), TEXTO_SUAVE, 11.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
            }
            i += cada;
        }
        let colores = e.marcas_color.borrow();
        p.suave(true);
        for (t, nombre) in e.marcadores.borrow().iter() {
            let x = self.x_de(*t);
            if x < cab - 80.0 || x > w {
                continue;
            }
            let color = colores.iter().find(|(m, _)| (m - t).abs() < 1e-6).map_or(ACENTO, |(_, c)| opaco(*c));
            let ancho = p.ancho_texto(nombre, 11.0, pt::MEDIO) + 12.0;
            p.redondo(x, COMPASES + 2.0, ancho, MARCAS - 4.0, 2.0, color, 0, 0.0);
            let claro = ((color >> 16 & 0xFF) * 3 + (color >> 8 & 0xFF) * 6 + (color & 0xFF)) / 10 > 150;
            p.texto(x + 6.0, COMPASES + 2.0, ancho - 8.0, MARCAS - 4.0, nombre, if claro { 0xFF141414 } else { 0xFFFFFFFF }, 11.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
        }
        p.suave(false);
        p.rect(0.0, 0.0, cab, self.regla, FONDO_REGLA);
        p.rect(cab - 1.0, 0.0, 1.0, self.regla, LINEA);
        p.texto(12.0, 0.0, cab - 20.0, COMPASES, "Pistas", TEXTO_SUAVE, 11.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
        p.texto(12.0, COMPASES, cab - 20.0, MARCAS, "Marcadores", 0xFF6A6A6A, 10.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
    }

    fn cabecera_pista(&self, p: &mut Pintor, pi: &nucleo::pista::Pista, y0: f64, h: f64, elegida: bool) {
        let cab = self.cabecera;
        let color = opaco(pi.color);
        p.suave(false);
        let fondo = if elegida { mezcla(FONDO_CABECERA, color, 0.22) } else if pi.marcada { mezcla(FONDO_CABECERA, color, 0.12) } else { FONDO_CABECERA };
        p.rect(0.0, y0, cab, h, fondo);
        p.rect(0.0, y0, 5.0, h, color);
        p.rect(0.0, y0 + h - 1.0, cab, 1.0, LINEA);
        if pi.marcada {
            p.suave(true);
            p.redondo(0.75, y0 + 0.75, cab - 1.5, h - 1.5, 2.0, 0, ACENTO, 1.5);
        }
        let l = Cab::de(y0, h, cab);
        let ancho_nombre = if h < 52.0 { l.botones_x0 - R_BOTON - 22.0 } else { cab - 30.0 };
        p.texto(14.0, l.nombre_y - 9.0, ancho_nombre, 18.0, &pi.nombre, TEXTO, 13.0, if elegida { pt::MEDIO } else { pt::NORMAL }, pt::IZQ | pt::CENTRO_V);
        for (i, f) in BOTONES.iter().enumerate() {
            botones::redondo(p, l.boton_x(i), l.botones_y, R_BOTON, *f, encendido(pi, *f));
        }
        if !pi.tomas.is_empty() && h >= 52.0 {
            let x = l.boton_x(BOTONES.len()) - R_BOTON + 2.0;
            let on = pi.tomas_visibles;
            p.suave(true);
            p.redondo(x, l.botones_y - 9.0, TOMAS_ANCHO, 18.0, 9.0, if on { ACENTO } else { 0xFF2B2B2E }, con_alfa(ACENTO, 0.7), 1.0);
            p.texto(x, l.botones_y - 9.0, TOMAS_ANCHO, 18.0, &format!("{} {}", if on { "▾" } else { "▸" }, pi.tomas.len()), if on { 0xFF141414 } else { ACENTO }, 10.5, pt::MEDIO, pt::CENTRO);
        }
        let nivel = pi.params.meter.take().clamp(0.0, 1.5) as f64;
        let db = if nivel > 0.0 { 20.0 * nivel.log10() } else { -100.0 };
        let f = ((db + 60.0) / 66.0).clamp(0.0, 1.0);
        p.suave(false);
        p.rect(cab - 6.0, y0 + 4.0, 3.0, h - 8.0, 0xFF0E0E0E);
        let alto_m = (h - 8.0) * f;
        p.rect(cab - 6.0, y0 + h - 4.0 - alto_m, 3.0, alto_m, if db > -1.0 { 0xFFED423D } else { 0xFF3FC86A });
        if let Some(fy) = l.fader_y {
            let pos = engine::fader_pos(pi.params.gain.get()) as f64;
            let (fx0, fx1) = (14.0, cab - 62.0);
            p.suave(true);
            p.redondo(fx0, fy - 2.0, fx1 - fx0, 4.0, 2.0, 0xFF0E0E0E, 0, 0.0);
            p.redondo(fx0, fy - 2.0, (fx1 - fx0) * pos, 4.0, 2.0, con_alfa(color, 0.8), 0, 0.0);
            let kx = fx0 + (fx1 - fx0) * pos;
            p.circulo(kx, fy, 6.0, 0xFFE4E4E4, 0xFF000000, 1.0);
            let g = pi.params.gain.get();
            let texto = if g <= 0.0 { "−∞ dB".to_string() } else { format!("{:+.1} dB", 20.0 * g.log10()) };
            p.texto(fx1 + 6.0, fy - 8.0, cab - fx1 - 14.0, 16.0, &texto.replace('-', "−"), TEXTO_SUAVE, 11.0, pt::NORMAL, pt::DER | pt::CENTRO_V);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn region(&self, p: &mut Pintor, c: &engine::Clip, color: u32, x0: f64, x1: f64, y0: f64, h: f64, sr: f64, en_elegida: bool, activa: bool, estirada: bool) {
        let color = opaco(color);
        let ancho = (x1 - x0).max(2.0);
        let fondo = mezcla(0xFF161616, color, if c.selected { 0.55 } else { 0.38 });
        p.redondo(x0, y0, ancho, h, 3.0, fondo, if c.selected { 0xFFFFFFFF } else { mezcla(color, 0xFF000000, 0.25) }, if c.selected { 1.5 } else { 1.0 });
        let barra = if h >= 40.0 { TITULO } else { 0.0 };
        if barra > 0.0 {
            p.redondo(x0, y0, ancho, barra, 3.0, mezcla(color, 0xFF000000, 0.15), 0, 0.0);
            let nombre = match &c.src {
                engine::Source::Audio(b) => std::path::Path::new(&b.file).file_stem().map_or("Audio".into(), |s| s.to_string_lossy().to_string()),
                engine::Source::Midi(_) => "MIDI".to_string(),
            };
            let vis0 = x0.max(self.cabecera);
            p.texto(vis0 + 5.0, y0, (x1.min(self.width()) - vis0 - 8.0).max(0.0), barra, &nombre, 0xFF141414, 10.5, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
        }
        let (cy0, ch) = (y0 + barra + 1.0, h - barra - 2.0);
        if ch < 4.0 {
            return;
        }
        let tinta = mezcla(color, 0xFFFFFFFF, if en_elegida { 0.55 } else { 0.4 });
        if estirada {
            p.texto(x0, cy0, ancho, ch, "Estirar sin cambiar el tono", 0xFFFFFFFF, 11.0, pt::NORMAL, pt::CENTRO);
        } else {
            match &c.src {
                engine::Source::Audio(b) => self.onda(p, b, c, x0, x1, cy0, ch, sr, tinta),
                engine::Source::Midi(notas) => self.notas(p, notas, c, x0, cy0, ch, sr, tinta),
            }
        }
        let fi = c.fade_in as f64 / sr * self.zoom;
        let fo = c.fade_out as f64 / sr * self.zoom;
        if fi > 1.0 {
            p.poligono(&[x0, cy0, x0 + fi, cy0, x0, y0 + h], 0x55000000);
            p.polilinea(&[x0, y0 + h, x0 + fi, cy0], 0xCCFFFFFF, 1.2);
        }
        if fo > 1.0 {
            p.poligono(&[x1 - fo, cy0, x1, cy0, x1, y0 + h], 0x55000000);
            p.polilinea(&[x1 - fo, cy0, x1, y0 + h], 0xCCFFFFFF, 1.2);
        }
        // Manijas: solo en la región elegida o bajo el mouse (o si ya tiene un fundido).
        if barra > 0.0 && (activa || fi > 1.0 || fo > 1.0) {
            let (hi, ho) = ((x0 + fi).clamp(x0 + 4.0, x1 - 4.0), (x1 - fo).clamp(x0 + 4.0, x1 - 4.0));
            for hx in [hi, ho] {
                p.circulo(hx, y0 + TITULO, 4.0, 0xFFFFFFFF, 0xFF000000, 1.0);
            }
        }
        if activa && x1 - x0 > 30.0 && h >= 30.0 {
            p.poligono(&[x1 - 10.0, y0 + h - 1.0, x1 - 1.0, y0 + h - 1.0, x1 - 1.0, y0 + h - 10.0], 0xDDFFFFFF);
            let gy = y_ganancia(y0, h, c.gain);
            p.linea(x0 + 2.0, gy, x1 - 2.0, gy, 0x99FFFFFF, 1.0);
            if (c.gain - 1.0).abs() > 1e-3 {
                let db = if c.gain <= 0.0 { "−∞ dB".to_string() } else { format!("{:+.1} dB", 20.0 * c.gain.log10()).replace('-', "−") };
                p.texto(x0.max(self.cabecera) + 5.0, gy - 15.0, 70.0, 14.0, &db, 0xFFFFFFFF, 10.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
            }
        }
    }

    /// Los carriles de tomas debajo de la pista: cada toma con sus regiones, más apagadas.
    fn tomas(&self, p: &mut Pintor, pi: &nucleo::pista::Pista, y: f64, w: f64, sr: f64) {
        let at = pi.alto_toma as f64;
        for (t, clips) in pi.tomas.iter().enumerate() {
            let ty = y + t as f64 * at;
            p.suave(false);
            p.rect(self.cabecera, ty, w - self.cabecera, at, 0xFF121212);
            p.rect(self.cabecera, ty + at - 1.0, w - self.cabecera, 1.0, LINEA);
            p.suave(true);
            let color = mezcla(opaco(pi.color), 0xFF606060, 0.45);
            for c in clips {
                let (x0, x1) = (self.x_de(c.start as f64 / sr), self.x_de((c.start + c.len) as f64 / sr));
                if x1 < self.cabecera || x0 > w {
                    continue;
                }
                self.region(p, c, color & 0x00FF_FFFF, x0, x1, ty + 2.0, at - 4.0, sr, false, false, false);
            }
        }
    }

    /// La curva de automatización sobre el carril: la etiqueta (volumen o paneo), la línea y los
    /// puntos.
    #[allow(clippy::too_many_arguments)]
    fn automatizacion(&self, p: &mut Pintor, e: &Estado, pi: &nucleo::pista::Pista, y0: f64, h: f64, w: f64, sr: f64) {
        let param = if pi.auto_param == 1 { 1 } else { 0 };
        let puntos = pi.puntos_auto(param);
        let color = 0xFFA87AFF;
        p.suave(false);
        p.rect(self.cabecera, y0, w - self.cabecera, h, 0x33000000);
        // El valor sin puntos: el del fader o el del paneo.
        let actual = if param == 1 { pi.params.pan.get() } else { engine::fader_pos(pi.params.gain.get()) };
        let mut v = Vec::with_capacity(puntos.len() * 2 + 4);
        let primero = puntos.first().map_or(actual, |q| q.1);
        v.extend([self.cabecera, y_auto(param, primero, y0, h)]);
        for &(f, val) in puntos {
            v.extend([self.x_de(f as f64 / sr), y_auto(param, val, y0, h)]);
        }
        let ultimo = puntos.last().map_or(actual, |q| q.1);
        v.extend([w, y_auto(param, ultimo, y0, h)]);
        p.suave(true);
        p.polilinea(&v, color, 1.6);
        for &(f, val) in puntos {
            let x = self.x_de(f as f64 / sr);
            if x >= self.cabecera - 6.0 && x <= w + 6.0 {
                p.circulo(x, y_auto(param, val, y0, h), 4.0, color, 0xFF000000, 1.0);
            }
        }
        let nombre = if param == 1 { "Paneo ▾" } else { "Volumen ▾" };
        p.redondo(self.cabecera + 4.0, y0 + 2.0, 74.0, 14.0, 2.0, color, 0, 0.0);
        p.texto(self.cabecera + 8.0, y0 + 2.0, 68.0, 14.0, nombre, 0xFF141414, 10.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
        let _ = e;
    }

    #[allow(clippy::too_many_arguments)]
    fn onda(&self, p: &mut Pintor, b: &engine::AudioBuf, c: &engine::Clip, x0: f64, x1: f64, y0: f64, h: f64, sr: f64, tinta: u32) {
        if b.peaks.is_empty() {
            return;
        }
        let (a, z) = (x0.max(self.cabecera).floor(), x1.min(self.width()).ceil());
        if z <= a {
            return;
        }
        let cy = y0 + h / 2.0;
        let medio = h / 2.0 - 1.0;
        let bloque = engine::PEAK_BLOCK as f64;
        let por_px = sr / self.zoom;
        let gan = c.gain.max(0.0) as f64;
        let mut arriba = Vec::with_capacity(((z - a) as usize + 2) * 2);
        let mut x = a;
        while x <= z {
            let f0 = c.offset as f64 + (x - x0) * por_px;
            let f1 = f0 + por_px;
            let (i0, i1) = ((f0 / bloque).floor().max(0.0) as usize, ((f1 / bloque).ceil() as usize).max((f0 / bloque) as usize + 1));
            let pico = b.peaks.get(i0.min(b.peaks.len())..i1.min(b.peaks.len())).map_or(0.0, |v| v.iter().fold(0.0f32, |m, &s| m.max(s))) as f64;
            let alto = (pico * gan).min(1.0) * medio;
            arriba.extend([x, cy - alto.max(0.5)]);
            x += 1.0;
        }
        let n = arriba.len() / 2;
        let mut v = arriba.clone();
        for i in (0..n).rev() {
            let (px, py) = (arriba[i * 2], arriba[i * 2 + 1]);
            v.extend([px, 2.0 * cy - py]);
        }
        p.poligono(&v, tinta);
    }

    #[allow(clippy::too_many_arguments)]
    fn notas(&self, p: &mut Pintor, notas: &[engine::Note], c: &engine::Clip, x0: f64, y0: f64, h: f64, sr: f64, tinta: u32) {
        if notas.is_empty() {
            return;
        }
        let (lo, hi) = notas.iter().fold((127u8, 0u8), |(l, s), n| (l.min(n.key), s.max(n.key)));
        let rango = (hi as f64 - lo as f64 + 1.0).max(12.0);
        let alto_nota = (h / rango).clamp(1.5, 8.0);
        let base = lo as f64 - (rango - (hi as f64 - lo as f64 + 1.0)) / 2.0;
        p.suave(false);
        for n in notas {
            if n.start + n.len <= c.offset || n.start >= c.offset + c.len {
                continue;
            }
            let s = n.start.max(c.offset) - c.offset;
            let e = (n.start + n.len).min(c.offset + c.len) - c.offset;
            let nx0 = x0 + s as f64 / sr * self.zoom;
            let nx1 = x0 + e as f64 / sr * self.zoom;
            if nx1 < self.cabecera || nx0 > self.width() {
                continue;
            }
            let y = y0 + h - (n.key as f64 - base + 1.0) / rango * h;
            p.rect(nx0, y, (nx1 - nx0).max(1.5), alto_nota.max(1.5), tinta);
        }
        p.suave(true);
    }

    fn pista_en(&self, e: &Estado, y: f64) -> Option<(usize, f64, f64)> {
        let pistas = e.pistas.borrow();
        let (filas, _) = nucleo::pista::disposicion(&pistas, &e.carpetas.borrow());
        let yy = y - self.regla + self.despl;
        filas.iter().enumerate().find(|(_, (fy, h))| *h > 0.0 && yy >= *fy && yy < fy + h).map(|(k, &(fy, h))| (k, self.regla + fy - self.despl, h))
    }

    /// El carril de toma bajo la y: (pista, toma, su y, su alto).
    fn toma_en(&self, e: &Estado, y: f64) -> Option<(usize, usize, f64, f64)> {
        let pistas = e.pistas.borrow();
        let (filas, _) = nucleo::pista::disposicion(&pistas, &e.carpetas.borrow());
        let yy = y - self.regla + self.despl;
        for (k, (p, &(fy, h))) in pistas.iter().zip(&filas).enumerate() {
            if h <= 0.0 || !p.tomas_visibles {
                continue;
            }
            let at = p.alto_toma as f64;
            let base = fy + h;
            if yy >= base && yy < base + at * p.tomas.len() as f64 {
                let t = ((yy - base) / at) as usize;
                return Some((k, t, self.regla + base + t as f64 * at - self.despl, at));
            }
        }
        None
    }

    /// La fila de carpeta bajo la y.
    fn carpeta_en(&self, e: &Estado, y: f64) -> Option<usize> {
        let (_, cabeceras) = nucleo::pista::disposicion(&e.pistas.borrow(), &e.carpetas.borrow());
        let yy = y - self.regla + self.despl;
        cabeceras.iter().find(|(_, cy)| yy >= *cy && yy < cy + nucleo::pista::ALTO_CARPETA as f64).map(|(c, _)| *c)
    }

    /// La región bajo (x, y) y qué parte de ella.
    fn region_en(&self, e: &Estado, x: f64, y: f64) -> Option<(usize, usize, Modo)> {
        if x < self.cabecera || y < self.regla {
            return None;
        }
        let (k, y0, h) = self.pista_en(e, y)?;
        let (ry, rh) = (y0 + 2.0, h - 4.0);
        if y < ry || y > ry + rh {
            return None;
        }
        let sr = e.sr() as f64;
        let pistas = e.pistas.borrow();
        let pi = pistas.get(k)?;
        pi.clips.iter().enumerate().rev().find_map(|(j, c)| {
            let (x0, x1) = (self.x_de(c.start as f64 / sr), self.x_de((c.start + c.len) as f64 / sr));
            (x >= x0 && x <= x1).then(|| {
                let borde = BORDE.min((x1 - x0) / 4.0);
                let (fi, fo) = (x0 + c.fade_in as f64 / sr * self.zoom, x1 - c.fade_out as f64 / sr * self.zoom);
                let (hi, ho) = (fi.clamp(x0 + 4.0, x1 - 4.0), fo.clamp(x0 + 4.0, x1 - 4.0));
                let sobre = |hx: f64| ((x - hx).abs() <= 7.0 && (y - (ry + TITULO)).abs() <= 7.0) || ((x - hx).abs() <= 5.0 && y - ry <= TITULO);
                let modo = if rh >= 40.0 && sobre(hi) && x - x0 < (x1 - x0) / 2.0 {
                    Modo::FundidoEntrada
                } else if rh >= 40.0 && sobre(ho) && x - x0 >= (x1 - x0) / 2.0 {
                    Modo::FundidoSalida
                } else if x1 - x <= 11.0 && y >= ry + rh - 11.0 && x1 - x0 > 30.0 && matches!(c.src, engine::Source::Audio(_)) {
                    Modo::Estirar
                } else if rh >= 30.0 && (y - y_ganancia(ry, rh, c.gain)).abs() <= 4.0 && x - x0 > borde && x1 - x > borde {
                    Modo::Ganancia
                } else if x - x0 <= borde {
                    Modo::Inicio
                } else if x1 - x <= borde {
                    Modo::Fin
                } else {
                    Modo::Mover
                };
                (k, j, modo)
            })
        })
    }

    fn ajustar(&self, e: &Estado, s: f64, mods: i32) -> f64 {
        if !e.iman.get() || mods & MAYUS != 0 {
            return s;
        }
        let paso = 60.0 / e.bpm.get() as f64 * 4.0 / e.rejilla.get().max(1) as f64;
        (s / paso).round() * paso
    }

    fn marca_en(&self, e: &Estado, x: f64) -> Option<usize> {
        let marcas = e.marcadores.borrow();
        marcas
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (t, nombre))| {
                let x0 = self.x_de(*t);
                x >= x0 - 3.0 && x <= x0 + 12.0 + nombre.chars().count() as f64 * 6.5
            })
            .map(|(i, _)| i)
    }

    fn llevar_cursor(e: &Estado, s: f64) {
        if let Some(m) = &e.motor {
            m.pos.store((s.max(0.0) * m.sample_rate as f64) as u64, Relaxed);
        }
    }

    fn abrir_menu(mut self: Pin<&mut Self>, cual: &str, objetivo: Objetivo, texto: &str) {
        self.as_mut().rust_mut().objetivo = objetivo;
        self.as_mut().set_menu_texto(QString::from(texto));
        // Se pone vacío y después el valor: así QML lo abre aunque sea el mismo menú.
        self.as_mut().set_menu(QString::default());
        self.as_mut().set_menu(QString::from(cual));
    }

    fn presionar(mut self: Pin<&mut Self>, x: f64, y: f64, boton: i32, mods: i32, reproduciendo: bool) {
        let cab = self.cabecera;
        let regla = self.regla;
        let derecho = boton == 2;
        // ── Regla ──
        if y < regla {
            if x < cab {
                return;
            }
            let s = self.seg_de(x).max(0.0);
            if y >= COMPASES {
                let (marca, t, nombre) = estado::con(|e| {
                    let i = self.marca_en(e, x);
                    let m = i.and_then(|i| e.marcadores.borrow().get(i).cloned());
                    (i, m.as_ref().map(|m| m.0), m.map(|m| m.1).unwrap_or_default())
                });
                match (marca, t, derecho) {
                    (Some(i), Some(_), true) => self.as_mut().abrir_menu("marca", Objetivo::Marca(i), &nombre),
                    (Some(i), Some(t), false) => {
                        estado::con(|e| e.paso(false));
                        self.as_mut().rust_mut().arrastre = Some(Arrastre::Marca { i, agarre: s - t });
                    }
                    _ => {}
                }
                return;
            }
            self.as_mut().rust_mut().arrastre = Some(Arrastre::Regla { s0: s, movido: false });
            return;
        }
        let herramienta = estado::con(|e| e.herramienta.get());
        // ── Filas de carpeta: clic pliega o despliega, clic derecho abre su menú ──
        if let Some(c) = estado::con(|e| self.carpeta_en(e, y)) {
            if derecho {
                let nombre = estado::con(|e| e.carpetas.borrow().get(c).map(|c| c.nombre.clone()).unwrap_or_default());
                self.as_mut().abrir_menu("carpeta", Objetivo::Carpeta(c), &nombre);
            } else {
                estado::con(|e| {
                    if let Some(cp) = e.carpetas.borrow_mut().get_mut(c) {
                        cp.plegada = !cp.plegada;
                    }
                    e.cambio();
                });
            }
            return;
        }
        // ── Carriles de tomas: clic en una región la usa; clic derecho, su menú ──
        if let Some((k, t, _, _)) = estado::con(|e| self.toma_en(e, y)) {
            if derecho || x < cab {
                if derecho {
                    self.as_mut().abrir_menu("toma", Objetivo::Toma(k, t), "");
                }
                return;
            }
            let s = self.seg_de(x);
            estado::con(|e| {
                let sr = e.sr() as f64;
                let tramo = e.pistas.borrow().get(k).and_then(|p| p.tomas.get(t)).and_then(|cl| cl.iter().find(|c| s >= c.start as f64 / sr && s < (c.start + c.len) as f64 / sr).map(|c| (c.start, c.start + c.len)));
                if let Some((a, b)) = tramo {
                    e.paso(false);
                    let fundido = (0.005 * sr) as u64;
                    if nucleo::tomas::usar(&mut e.pistas.borrow_mut()[k], t, a, b, fundido) {
                        e.cambios.set(true);
                        e.reconstruir();
                        e.avisar(format!("Usando la toma {} en esa parte", t + 1));
                    }
                }
            });
            return;
        }
        // ── Cabeceras ──
        if x < cab {
            let r = estado::con(|e| -> Option<(Option<Arrastre>, Option<usize>)> {
                let (k, y0, h) = self.pista_en(e, y)?;
                if derecho {
                    e.elegida.set(Some(k));
                    e.tocar();
                    return Some((None, Some(k)));
                }
                let l = Cab::de(y0, h, cab);
                // El botón de las tomas.
                let tx = l.boton_x(BOTONES.len()) - R_BOTON + 2.0;
                if h >= 52.0 && !e.pistas.borrow()[k].tomas.is_empty() && x >= tx && x <= tx + TOMAS_ANCHO && (y - l.botones_y).abs() <= 9.0 {
                    let mut pistas = e.pistas.borrow_mut();
                    pistas[k].tomas_visibles = !pistas[k].tomas_visibles;
                    drop(pistas);
                    e.cambio();
                    return Some((None, None));
                }
                // La etiqueta del grupo (arriba a la derecha, en la primera pista del grupo).
                let g = e.pistas.borrow()[k].grupo;
                if let Some(g) = g
                    && (k == 0 || e.pistas.borrow()[k - 1].grupo != Some(g))
                    && y < y0 + 18.0
                    && x > cab - 110.0
                {
                    return Some((None, Some(usize::MAX - g)));
                }
                for (i, f) in BOTONES.iter().enumerate() {
                    if (x - l.boton_x(i)).hypot(y - l.botones_y) <= R_BOTON + 2.0 {
                        alternar(&mut e.pistas.borrow_mut()[k], *f);
                        if *f == Funcion::Automatizacion {
                            e.reconstruir();
                        }
                        e.tocar();
                        return Some((None, None));
                    }
                }
                if y > y0 + h - 5.0 {
                    let h0 = e.pistas.borrow()[k].alto;
                    e.paso(false);
                    return Some((Some(Arrastre::Alto { k, h0, y0: y }), None));
                }
                if let Some(fy) = l.fader_y
                    && (y - fy).abs() < 8.0
                    && x < cab - 56.0
                {
                    e.paso(false);
                    let pistas = e.pistas.borrow();
                    if mods & CTRL != 0 {
                        pistas[k].params.gain.set(1.0);
                        drop(pistas);
                        e.cambio();
                        return Some((None, None));
                    }
                    let pos0 = engine::fader_pos(pistas[k].params.gain.get());
                    return Some((Some(Arrastre::Fader { k, pos0, x0: x }), None));
                }
                if mods & (CTRL | MAYUS) != 0 {
                    let mut pistas = e.pistas.borrow_mut();
                    pistas[k].marcada = !pistas[k].marcada;
                } else if !e.pistas.borrow()[k].marcada {
                    for p in e.pistas.borrow_mut().iter_mut() {
                        p.marcada = false;
                    }
                }
                e.elegida.set(Some(k));
                e.tocar();
                Some((Some(Arrastre::Reordenar { k, y0: y, destino: None }), None))
            });
            match r {
                Some((arr, menu)) => {
                    self.as_mut().rust_mut().arrastre = arr;
                    if let Some(g) = menu.filter(|m| *m > usize::MAX / 2).map(|m| usize::MAX - m) {
                        let (nombre, k) = estado::con(|e| (e.grupos.borrow().get(g).map(|g| g.nombre.clone()).unwrap_or_default(), e.elegida.get().unwrap_or(0)));
                        self.as_mut().abrir_menu("grupo", Objetivo::Grupo(g, k), &nombre);
                    } else if let Some(k) = menu {
                        let nombre = estado::con(|e| e.pistas.borrow().get(k).map(|p| p.nombre.clone()).unwrap_or_default());
                        self.as_mut().abrir_menu("pista", Objetivo::Pista(k), &nombre);
                    }
                }
                None if derecho => self.as_mut().abrir_menu("fondo", Objetivo::Fondo, ""),
                None => {}
            }
            return;
        }
        // ── Carriles ──
        let s = self.seg_de(x);
        let hecho = estado::con(|e| {
            let sr = e.sr() as f64;
            let Some((k, _, _)) = self.pista_en(e, y) else {
                return if derecho { Hecho::Menu("fondo", Objetivo::Fondo) } else { Hecho::Nada };
            };
            e.elegida.set(Some(k));
            // Automatización visible: la fila edita la curva (no las regiones).
            if e.pistas.borrow()[k].auto_visible
                && let Some((_, y0, h)) = self.pista_en(e, y)
            {
                if y < y0 + 17.0 && x < cab + 80.0 {
                    let mut pistas = e.pistas.borrow_mut();
                    pistas[k].auto_param = if pistas[k].auto_param == 1 { 0 } else { 1 };
                    drop(pistas);
                    e.tocar();
                    return Hecho::Nada;
                }
                let param = if e.pistas.borrow()[k].auto_param == 1 { 1 } else { 0 };
                let t = (s.max(0.0) * sr) as u64;
                let v = valor_auto(param, y, y0, h);
                let cerca = e.pistas.borrow()[k].puntos_auto(param).iter().position(|&(f, val)| (self.x_de(f as f64 / sr) - x).abs() <= 6.0 && (y_auto(param, val, y0, h) - y).abs() <= 6.0);
                e.paso(false);
                let mut pistas = e.pistas.borrow_mut();
                let puntos = pistas[k].puntos_auto_mut(param);
                if derecho || herramienta == 2 {
                    if let Some(i) = cerca {
                        puntos.remove(i);
                    }
                    drop(pistas);
                    e.cambios.set(true);
                    e.reconstruir();
                    return Hecho::Nada;
                }
                let i = cerca.unwrap_or_else(|| {
                    puntos.push((t, v));
                    puntos.sort_by_key(|q| q.0);
                    puntos.iter().position(|&q| q == (t, v)).unwrap_or(0)
                });
                drop(pistas);
                e.cambios.set(true);
                e.tocar();
                return Hecho::Arrastre(Arrastre::Auto { k, i, y0, h });
            }
            let en = self.region_en(e, x, y);
            // Cuchilla: corta donde se hace clic (pegado a la rejilla).
            if herramienta == 1 && !derecho {
                let corte = (self.ajustar(e, s, mods).max(0.0) * sr) as u64;
                e.paso(false);
                if e.cortar(k, corte) {
                    e.cambios.set(true);
                    e.reconstruir();
                    e.avisar("Región cortada");
                }
                return Hecho::Nada;
            }
            // Goma: borra la región.
            if herramienta == 2 && !derecho {
                if let Some((k, j, _)) = en {
                    e.paso(false);
                    e.pistas.borrow_mut()[k].clips.remove(j);
                    e.cambios.set(true);
                    e.reconstruir();
                    e.avisar("Región borrada");
                }
                return Hecho::Nada;
            }
            let mut pistas = e.pistas.borrow_mut();
            let ya_elegida = en.is_some_and(|(k, j, _)| pistas[k].clips[j].selected);
            if mods & (CTRL | MAYUS) == 0 && !(derecho && ya_elegida) {
                for p in pistas.iter_mut() {
                    for c in p.clips.iter_mut() {
                        c.selected = false;
                    }
                }
            }
            let r = match en {
                Some((k, j, modo)) => {
                    let c = &mut pistas[k].clips[j];
                    c.selected = if mods & CTRL != 0 { !c.selected } else { true };
                    if derecho { Hecho::Menu("region", Objetivo::Region(k, j)) } else { Hecho::Arrastre(Arrastre::Region { k, j, modo, original: c.clone(), s0: s, y0: y, movida: false }) }
                }
                None if derecho => Hecho::Menu("fondo", Objetivo::Fondo),
                None => Hecho::Nada,
            };
            drop(pistas);
            // Con la canción parada, el cursor va adonde se hace clic (sonando, no se mueve).
            if !reproduciendo && !derecho && matches!(r, Hecho::Nada | Hecho::Arrastre(Arrastre::Region { modo: Modo::Mover, .. })) {
                Self::llevar_cursor(e, self.ajustar(e, s, mods));
            }
            e.tocar();
            r
        });
        match hecho {
            Hecho::Nada => {}
            Hecho::Arrastre(a @ Arrastre::Auto { .. }) => self.as_mut().rust_mut().arrastre = Some(a),
            Hecho::Arrastre(a) => {
                estado::con(|e| e.paso(false));
                self.as_mut().rust_mut().arrastre = Some(a);
            }
            Hecho::Menu(cual, obj) => self.as_mut().abrir_menu(cual, obj, ""),
        }
    }

    fn arrastrar(mut self: Pin<&mut Self>, x: f64, y: f64, mods: i32) {
        let Some(a) = self.rust().arrastre.clone() else {
            return;
        };
        match a {
            Arrastre::Regla { s0, movido } => {
                let s = self.seg_de(x.max(self.cabecera)).max(0.0);
                if !movido && ((s - s0) * self.zoom).abs() < 4.0 {
                    return;
                }
                estado::con(|e| {
                    let (a, b) = (self.ajustar(e, s0.min(s), mods), self.ajustar(e, s0.max(s), mods));
                    if let Some(m) = &e.motor
                        && b > a
                    {
                        let sr = m.sample_rate as f64;
                        m.loop_start.store((a * sr) as u64, Relaxed);
                        m.loop_end.store((b * sr) as u64, Relaxed);
                        m.looping.store(true, Relaxed);
                    }
                    e.cambio();
                });
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Regla { s0, movido: true });
            }
            Arrastre::Marca { i, agarre } => {
                let s = self.seg_de(x) - agarre;
                estado::con(|e| {
                    let t = self.ajustar(e, s, mods).max(0.0);
                    let viejo = e.marcadores.borrow().get(i).map(|m| m.0);
                    if let Some(m) = e.marcadores.borrow_mut().get_mut(i) {
                        m.0 = t;
                    }
                    if let Some(v) = viejo
                        && let Some(c) = e.marcas_color.borrow_mut().iter_mut().find(|(m, _)| (m - v).abs() < 1e-6)
                    {
                        c.0 = t;
                    }
                    e.cambio();
                });
            }
            Arrastre::Fader { k, pos0, x0 } => {
                let largo = self.cabecera - 62.0 - 14.0;
                let fino = if mods & MAYUS != 0 { 0.2 } else { 1.0 };
                let pos = (pos0 as f64 + (x - x0) / largo * fino).clamp(0.0, 1.0) as f32;
                estado::con(|e| {
                    if let Some(p) = e.pistas.borrow().get(k) {
                        p.params.gain.set(engine::fader_gain(pos));
                    }
                    e.cambio();
                });
            }
            Arrastre::Auto { k, i, y0, h } => {
                let s = self.seg_de(x).max(0.0);
                let i_nuevo = estado::con(|e| {
                    let sr = e.sr() as f64;
                    let mut pistas = e.pistas.borrow_mut();
                    let Some(p) = pistas.get_mut(k) else { return i };
                    let param = if p.auto_param == 1 { 1 } else { 0 };
                    let puntos = p.puntos_auto_mut(param);
                    let Some(q) = puntos.get_mut(i) else { return i };
                    let nuevo = ((self.ajustar(e, s, mods) * sr) as u64, valor_auto(param, y, y0, h));
                    *q = nuevo;
                    puntos.sort_by_key(|q| q.0);
                    let j = puntos.iter().position(|&q| q == nuevo).unwrap_or(i);
                    drop(pistas);
                    e.cambio();
                    j
                });
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Auto { k, i: i_nuevo, y0, h });
            }
            Arrastre::Alto { k, h0, y0 } => {
                estado::con(|e| {
                    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                        p.alto = (h0 + (y - y0) as f32).clamp(nucleo::pista::ALTO_MIN, nucleo::pista::ALTO_MAX);
                    }
                    e.cambio();
                });
            }
            Arrastre::Reordenar { k, y0, .. } => {
                if (y - y0).abs() < 6.0 {
                    return;
                }
                let (destino, linea) = estado::con(|e| {
                    let pistas = e.pistas.borrow();
                    let (filas, _) = nucleo::pista::disposicion(&pistas, &e.carpetas.borrow());
                    let yy = y - self.regla + self.despl;
                    let d = filas.iter().position(|(fy, h)| *h > 0.0 && yy < fy + h / 2.0).unwrap_or(pistas.len());
                    let fin = filas.iter().zip(pistas.iter()).filter(|(f, _)| f.1 > 0.0).map(|(f, p)| f.0 + p.alto_fila() as f64).fold(0.0, f64::max);
                    let ly = filas.get(d).map_or(fin, |f| f.0);
                    (d, self.regla + ly - self.despl)
                });
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Reordenar { k, y0, destino: Some(destino) });
                self.as_mut().rust_mut().linea_destino = Some(linea);
                self.as_mut().redibujar();
            }
            Arrastre::Region { k, j, modo, original: o, s0, y0, .. } => {
                let ds = self.seg_de(x) - s0;
                let destino_k = if modo == Modo::Mover { estado::con(|e| self.pista_en(e, y).map(|v| v.0)) } else { None };
                let (nk, nj, movida, estirado) = estado::con(|e| {
                    let sr = e.sr() as f64;
                    let min = (0.01 * sr) as u64;
                    let mut pistas = e.pistas.borrow_mut();
                    let (mut k, mut j) = (k, j);
                    if let Some(d) = destino_k
                        && d != k
                        && d < pistas.len()
                        && pistas[d].tipo == pistas[k].tipo
                        && j < pistas[k].clips.len()
                    {
                        let c = pistas[k].clips.remove(j);
                        pistas[d].clips.push(c);
                        (k, j) = (d, pistas[d].clips.len() - 1);
                        e.elegida.set(Some(d));
                    }
                    let mut estirado = None;
                    let Some(c) = pistas.get_mut(k).and_then(|p| p.clips.get_mut(j)) else { return (k, j, false, None) };
                    match modo {
                        Modo::Mover => {
                            c.start = (self.ajustar(e, (o.start as f64 / sr + ds).max(0.0), mods) * sr) as u64;
                        }
                        Modo::Inicio => {
                            let fin = o.start + o.len;
                            let nuevo = (self.ajustar(e, o.start as f64 / sr + ds, mods) * sr).round() as i64;
                            let nuevo = nuevo.max(o.start as i64 - o.offset as i64).max(0).min(fin as i64 - min as i64) as u64;
                            c.start = nuevo;
                            c.offset = (o.offset as i64 + nuevo as i64 - o.start as i64) as u64;
                            c.len = fin - nuevo;
                            c.fade_in = c.fade_in.min(c.len);
                        }
                        Modo::Fin => {
                            let tope = match &o.src {
                                engine::Source::Audio(b) => (b.frames.len() as u64).saturating_sub(o.offset),
                                engine::Source::Midi(_) => u64::MAX / 4,
                            };
                            let fin = (self.ajustar(e, (o.start + o.len) as f64 / sr + ds, mods) * sr).round() as i64;
                            c.len = ((fin - o.start as i64).max(min as i64) as u64).min(tope);
                            c.fade_out = c.fade_out.min(c.len);
                        }
                        Modo::FundidoEntrada => {
                            let f = ((o.fade_in as f64 / sr + ds) * sr).round().max(0.0) as u64;
                            c.fade_in = f.min(c.len.saturating_sub(c.fade_out));
                        }
                        Modo::FundidoSalida => {
                            let f = ((o.fade_out as f64 / sr - ds) * sr).round().max(0.0) as u64;
                            c.fade_out = f.min(c.len.saturating_sub(c.fade_in));
                        }
                        Modo::Ganancia => {
                            // 1 dB cada 3 px (Mayús: fino).
                            let db0 = if o.gain <= 0.0 { GAN_MIN } else { 20.0 * (o.gain as f64).log10() };
                            let paso = if mods & MAYUS != 0 { 1.0 / 12.0 } else { 1.0 / 3.0 };
                            let db = (db0 - (y - y0) * paso).clamp(GAN_MIN, GAN_MAX);
                            c.gain = if db <= GAN_MIN + 0.05 { 0.0 } else { 10f64.powf(db / 20.0) as f32 };
                        }
                        Modo::Estirar => {
                            let fin = (self.ajustar(e, (o.start + o.len) as f64 / sr + ds, mods) * sr).round() as i64;
                            estirado = Some((fin - o.start as i64).clamp((o.len / 10).max(min) as i64, (o.len * 4) as i64) as u64);
                        }
                    }
                    let movida = c.start != o.start || c.len != o.len || c.offset != o.offset || c.fade_in != o.fade_in || c.fade_out != o.fade_out || c.gain != o.gain || estirado.is_some();
                    drop(pistas);
                    e.cambio();
                    (k, j, movida, estirado)
                });
                let movida = movida || nk != k;
                self.as_mut().rust_mut().estirado = estirado;
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Region { k: nk, j: nj, modo, original: o, s0, y0, movida });
                if estirado.is_some() {
                    self.as_mut().redibujar();
                }
            }
        }
    }

    fn soltar(mut self: Pin<&mut Self>, _x: f64, _y: f64) {
        let a = self.as_mut().rust_mut().arrastre.take();
        let estirado = self.as_mut().rust_mut().estirado.take();
        self.as_mut().rust_mut().linea_destino = None;
        estado::con(|e| match a {
            Some(Arrastre::Regla { s0, movido: false }) => {
                Self::llevar_cursor(e, s0);
                e.tocar();
            }
            Some(Arrastre::Region { k, j, modo: Modo::Estirar, original, .. }) => {
                if let Some(nuevo) = estirado.filter(|&n| n != original.len) {
                    let velocidad = original.len as f64 / nuevo.max(1) as f64 * 100.0;
                    e.procesar(k, j, nucleo::edicion::Proceso::Velocidad(velocidad as f32), "estirada");
                }
                e.tocar();
            }
            Some(Arrastre::Region { movida: true, .. } | Arrastre::Fader { .. } | Arrastre::Alto { .. } | Arrastre::Auto { .. }) => e.reconstruir(),
            Some(Arrastre::Marca { .. }) => {
                e.marcadores.borrow_mut().sort_by(|a, b| a.0.total_cmp(&b.0));
                e.tocar();
            }
            Some(Arrastre::Reordenar { k, destino: Some(d), .. }) => {
                if e.reordenar(k, d) {
                    e.avisar("Pista movida");
                }
                e.tocar();
            }
            _ => e.tocar(),
        });
    }

    /// Doble clic en la fila de marcadores: agrega uno.
    fn doble(mut self: Pin<&mut Self>, x: f64, y: f64) {
        if y >= COMPASES && y < self.regla && x >= self.cabecera {
            let s = self.seg_de(x);
            estado::con(|e| {
                if self.marca_en(e, x).is_some() {
                    return;
                }
                e.paso(false);
                let t = self.ajustar(e, s, 0).max(0.0);
                let n = e.marcadores.borrow().len() + 1;
                e.marcadores.borrow_mut().push((t, format!("Marca {n}")));
                e.marcadores.borrow_mut().sort_by(|a, b| a.0.total_cmp(&b.0));
                e.cambio();
            });
            self.as_mut().redibujar();
        }
    }

    fn rueda(mut self: Pin<&mut Self>, x: f64, dx: f64, dy: f64, mods: i32) {
        if mods & CTRL != 0 {
            let s = self.seg_de(x.max(self.cabecera));
            let zoom = (*self.zoom() * if dy > 0.0 { 1.2 } else { 1.0 / 1.2 }).clamp(2.0, 2000.0);
            let desde = (s - (x.max(self.cabecera) - self.cabecera) / zoom).max(0.0);
            self.as_mut().set_zoom(zoom);
            self.as_mut().set_desde(desde);
        } else if mods & MAYUS != 0 || dx.abs() > dy.abs() {
            let paso = if dx.abs() > dy.abs() { -dx } else { -dy };
            let desde = (*self.desde() + paso / 120.0 * 80.0 / *self.zoom()).max(0.0);
            self.as_mut().set_desde(desde);
        } else {
            let tope = (*self.alto_total() - (self.height() - self.regla) + 40.0).max(0.0);
            let despl = (*self.despl() - dy / 120.0 * 60.0).clamp(0.0, tope);
            self.as_mut().set_despl(despl);
        }
        self.as_mut().redibujar();
    }

    /// Lo que está bajo el mouse: la ayuda, la forma del puntero y las manijas de la región.
    fn mirar(mut self: Pin<&mut Self>, x: f64, y: f64) {
        let cab = self.cabecera;
        let (texto, cursor, sobre) = estado::con(|e| -> (String, i32, Option<(usize, usize)>) {
            if y < self.regla {
                if x < cab {
                    return (String::new(), PUNTERO, None);
                }
                return if y < COMPASES {
                    ("Clic: llevar el cursor · arrastrar: marcar el bucle".into(), MANO, None)
                } else if self.marca_en(e, x).is_some() {
                    ("Arrastra el marcador · clic derecho: renombrar, color o borrar".into(), ARRASTRAR, None)
                } else {
                    ("Doble clic: agregar un marcador".into(), PUNTERO, None)
                };
            }
            if x < cab {
                let Some((_, y0, h)) = self.pista_en(e, y) else { return (String::new(), PUNTERO, None) };
                let l = Cab::de(y0, h, cab);
                if let Some((_, f)) = BOTONES.iter().enumerate().find(|(i, _)| (x - l.boton_x(*i)).hypot(y - l.botones_y) <= R_BOTON + 2.0) {
                    return (f.ayuda().into(), MANO, None);
                }
                if y > y0 + h - 5.0 {
                    return ("Arrastra para cambiar el alto de la pista".into(), PARTIR_V, None);
                }
                let tx = l.boton_x(BOTONES.len()) - R_BOTON + 2.0;
                if x >= tx && x <= tx + TOMAS_ANCHO && (y - l.botones_y).abs() <= 9.0 {
                    return ("Mostrar u ocultar las tomas".into(), MANO, None);
                }
                return ("Arrastra para reordenar · clic derecho: más opciones".into(), PUNTERO, None);
            }
            match e.herramienta.get() {
                1 => return ("Cuchilla: clic para cortar".into(), CRUZ, None),
                2 => return ("Goma: clic para borrar la región".into(), MANO, self.region_en(e, x, y).map(|r| (r.0, r.1))),
                _ => {}
            }
            match self.region_en(e, x, y) {
                Some((k, j, m)) => {
                    let (t, c) = match m {
                        Modo::Mover => ("Arrastra para mover · Mayús: sin imán · clic derecho: más opciones", ARRASTRAR),
                        Modo::Inicio | Modo::Fin => ("Arrastra para recortar", HORIZONTAL),
                        Modo::FundidoEntrada => ("Fundido de entrada", MANO),
                        Modo::FundidoSalida => ("Fundido de salida", MANO),
                        Modo::Estirar => ("Estirar o encoger sin cambiar el tono", DIAGONAL),
                        Modo::Ganancia => ("Ganancia de la región (Mayús: fino)", VERTICAL),
                    };
                    (t.into(), c, Some((k, j)))
                }
                None => (String::new(), PUNTERO, None),
            }
        });
        if self.ayuda().to_string() != texto {
            self.as_mut().set_ayuda(QString::from(&texto));
        }
        if *self.cursor() != cursor {
            self.as_mut().set_cursor(cursor);
        }
        if self.rust().sobre != sobre {
            self.as_mut().rust_mut().sobre = sobre;
            self.as_mut().redibujar();
        }
    }

    /// Lo que se eligió en un menú (con el texto escrito o el color, si pedía uno).
    fn accion(mut self: Pin<&mut Self>, nombre: &QString, texto: &QString) {
        let (nombre, texto) = (nombre.to_string(), texto.to_string());
        let objetivo = self.rust().objetivo;
        estado::con(|e| {
            let region = |f: &dyn Fn(&mut engine::Clip)| {
                if let Objetivo::Region(k, j) = objetivo {
                    e.paso(false);
                    if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
                        f(c);
                    }
                    e.cambios.set(true);
                    e.reconstruir();
                }
            };
            match (objetivo, nombre.as_str()) {
                (Objetivo::Region(k, _), "cortar-cursor") => {
                    let pos = e.motor.as_ref().map_or(0, |m| m.pos.load(Relaxed));
                    e.paso(false);
                    if e.cortar(k, pos) {
                        e.cambios.set(true);
                        e.reconstruir();
                    } else {
                        e.avisar("El cursor no está dentro de la región");
                    }
                }
                (Objetivo::Region(k, j), "duplicar") => {
                    e.paso(false);
                    let mut pistas = e.pistas.borrow_mut();
                    if let Some(c) = pistas.get(k).and_then(|p| p.clips.get(j)).cloned() {
                        for c in pistas[k].clips.iter_mut() {
                            c.selected = false;
                        }
                        pistas[k].clips.push(engine::Clip { start: c.start + c.len, selected: true, ..c });
                    }
                    drop(pistas);
                    e.cambios.set(true);
                    e.reconstruir();
                }
                (Objetivo::Region(..), "borrar") => {
                    e.paso(false);
                    if e.borrar_elegidas() {
                        e.cambios.set(true);
                        e.reconstruir();
                    }
                }
                (Objetivo::Region(k, j), "invertir") => e.procesar(k, j, nucleo::edicion::Proceso::Invertir, "invertida"),
                (Objetivo::Region(k, j), "normalizar") => {
                    let g = e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).and_then(|c| nucleo::edicion::normalizar_pico(c, -1.0));
                    if let Some(g) = g {
                        region(&|c| c.gain = g);
                        e.avisar("Región normalizada a −1 dB de pico");
                    }
                }
                (Objetivo::Region(..), "ganancia-0") => region(&|c| c.gain = 1.0),
                (Objetivo::Region(..), "sin-fundidos") => region(&|c| {
                    c.fade_in = 0;
                    c.fade_out = 0;
                }),
                (Objetivo::Region(k, j), "bucle") => {
                    if let (Some(c), Some(m)) = (e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)), &e.motor) {
                        m.loop_start.store(c.start, Relaxed);
                        m.loop_end.store(c.start + c.len, Relaxed);
                        m.looping.store(true, Relaxed);
                    }
                    e.cambio();
                }
                (Objetivo::Pista(k), "renombrar") if !texto.trim().is_empty() => {
                    e.paso(false);
                    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                        p.nombre = texto.trim().to_string();
                    }
                    e.cambio();
                }
                (Objetivo::Pista(k), "color") => {
                    if let Ok(i) = texto.parse::<usize>() {
                        e.paso(false);
                        if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                            p.color = COLORES[i % COLORES.len()];
                        }
                        e.cambio();
                    }
                }
                (Objetivo::Pista(k), "alto") => {
                    if let Ok(h) = texto.parse::<f32>() {
                        e.paso(false);
                        if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                            p.alto = h.clamp(nucleo::pista::ALTO_MIN, nucleo::pista::ALTO_MAX);
                        }
                        e.cambio();
                    }
                }
                (Objetivo::Pista(k), "eliminar") => {
                    if let Some(t) = e.eliminar_pista(k) {
                        e.avisar(t);
                    }
                }
                (Objetivo::Marca(i), "renombrar") if !texto.trim().is_empty() => {
                    e.paso(false);
                    if let Some(m) = e.marcadores.borrow_mut().get_mut(i) {
                        m.1 = texto.trim().to_string();
                    }
                    e.cambio();
                }
                (Objetivo::Marca(i), "color") => {
                    let t = e.marcadores.borrow().get(i).map(|m| m.0);
                    if let (Ok(c), Some(t)) = (texto.parse::<usize>(), t) {
                        e.paso(false);
                        let mut cs = e.marcas_color.borrow_mut();
                        cs.retain(|(m, _)| (m - t).abs() > 1e-6);
                        cs.push((t, COLORES[c % COLORES.len()]));
                        drop(cs);
                        e.cambio();
                    }
                }
                (Objetivo::Marca(i), "borrar") => {
                    e.paso(false);
                    if i < e.marcadores.borrow().len() {
                        let (t, _) = e.marcadores.borrow_mut().remove(i);
                        e.marcas_color.borrow_mut().retain(|(m, _)| (m - t).abs() > 1e-6);
                    }
                    e.cambio();
                }
                (Objetivo::Grupo(g, _), "desagrupar") => {
                    let v: Vec<usize> = e.pistas.borrow().iter().enumerate().filter(|(_, p)| p.grupo == Some(g)).map(|(i, _)| i).collect();
                    e.desagrupar(&v);
                    e.avisar("Grupo deshecho");
                }
                (Objetivo::Grupo(g, _), "renombrar") if !texto.trim().is_empty() => {
                    e.paso(false);
                    if let Some(gr) = e.grupos.borrow_mut().get_mut(g) {
                        gr.nombre = texto.trim().to_string();
                    }
                    e.cambio();
                }
                (Objetivo::Carpeta(c), "renombrar") if !texto.trim().is_empty() => {
                    e.paso(false);
                    if let Some(cp) = e.carpetas.borrow_mut().get_mut(c) {
                        cp.nombre = texto.trim().to_string();
                    }
                    e.cambio();
                }
                (Objetivo::Carpeta(c), "quitar") => {
                    e.paso(false);
                    nucleo::pista::quitar_carpeta(&mut e.pistas.borrow_mut(), &mut e.carpetas.borrow_mut(), c);
                    e.cambios.set(true);
                    e.reconstruir();
                }
                (Objetivo::Toma(k, t), "usar") => {
                    e.paso(false);
                    let fundido = (0.005 * e.sr() as f64) as u64;
                    if nucleo::tomas::usar_entera(&mut e.pistas.borrow_mut()[k], t, fundido) {
                        e.cambios.set(true);
                        e.reconstruir();
                    }
                }
                (Objetivo::Toma(k, t), "borrar") => {
                    e.paso(false);
                    if nucleo::tomas::borrar(&mut e.pistas.borrow_mut()[k], t) {
                        e.cambio();
                    }
                }
                (_, "agregar-audio") => {
                    let t = e.agregar_pistas("audio", 1);
                    e.avisar(t);
                }
                (_, "agregar-instrumento") => {
                    let t = e.agregar_pistas("instrumento", 1);
                    e.avisar(t);
                }
                _ => {}
            }
        });
        self.as_mut().redibujar();
    }

    fn poner_herramienta(mut self: Pin<&mut Self>, h: i32) {
        let h = h.clamp(0, 2);
        estado::con(|e| e.herramienta.set(h as u8));
        self.as_mut().set_herramienta(h);
    }

    fn poner_iman(mut self: Pin<&mut Self>, si: bool) {
        estado::con(|e| e.iman.set(si));
        self.as_mut().set_iman(si);
    }

    fn poner_rejilla(mut self: Pin<&mut Self>, paso: i32) {
        let paso = paso.clamp(1, 64);
        estado::con(|e| {
            e.rejilla.set(paso as u32);
            e.tocar();
        });
        self.as_mut().set_rejilla(paso);
        self.as_mut().redibujar();
    }
}
