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
//! - Herramientas: puntero (mueve la región desde cualquier parte), cuchilla (corta donde se hace
//!   clic), goma (borra) y rango (arrastrar elige una parte).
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
        /// Mientras se arrastra un recuadro o regiones más allá del borde: desplaza la vista.
        #[qinvokable]
        fn deslizar(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn soltar(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn doble(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn rueda(self: Pin<&mut Self>, x: f64, y: f64, dx: f64, dy: f64, mods: i32);
        #[qinvokable]
        fn mirar(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn accion(self: Pin<&mut Self>, nombre: &QString, texto: &QString);
        /// El instrumento de la pista elegida («Solo MIDI» si no tiene; vacío si es de audio).
        #[qinvokable]
        #[cxx_name = "instrumentoElegida"]
        fn instrumento_elegida(self: &Self) -> QString;
        #[qinvokable]
        #[cxx_name = "ponerHerramienta"]
        fn poner_herramienta(self: Pin<&mut Self>, h: i32);
        #[qinvokable]
        #[cxx_name = "ponerIman"]
        fn poner_iman(self: Pin<&mut Self>, si: bool);
        #[qinvokable]
        #[cxx_name = "ponerRejilla"]
        fn poner_rejilla(self: Pin<&mut Self>, paso: i32);
        /// Suelta algo sobre (x, y): «efecto:N», «instrumento:N», «midifx:N» o rutas de archivos
        /// (una por línea, audio o video).
        #[qinvokable]
        #[cxx_name = "soltarEn"]
        fn soltar_en(self: Pin<&mut Self>, x: f64, y: f64, dato: &QString);
        /// La forma (su número) de lo que se tocó con el clic derecho: «entrada» o «salida» (los
        /// fundidos), «volumen» (el tramo de la línea de la región) o «auto»; −1 si no hay.
        #[qinvokable]
        #[cxx_name = "formaDe"]
        fn forma_de(self: &Self, que: &QString) -> i32;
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

const COMPASES: f64 = 22.0;
const MARCAS: f64 = 17.0;
/// La fila de acordes (debajo de los marcadores).
const ACORDES: f64 = 17.0;
const R_BOTON: f64 = 8.5;
const PASO_BOTON: f64 = 21.0;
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
const LINEA: u32 = 0xFF2E2E33;
const ACENTO: u32 = 0xFFF0862D;
const TEXTO: u32 = 0xFFE4E4E4;
const TEXTO_SUAVE: u32 = 0xFF9A9A9A;

const MAYUS: i32 = 0x0200_0000;
const CTRL: i32 = 0x0400_0000;
const ALT: i32 = 0x0800_0000;

/// Formas del puntero de Qt.
const PUNTERO: i32 = 0;
const CRUZ: i32 = 2;
const TEXTO_I: i32 = 4;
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
    /// Con la herramienta Rango: arrastrar marca un rango (para cortar, copiar o borrar solo esa parte).
    Rango,
    Inicio,
    Fin,
    FundidoEntrada,
    FundidoSalida,
    Estirar,
    Ganancia,
    /// La unión con la región de la derecha: arrastrar hace un fundido cruzado.
    Cruzado,
    /// El tirador del medio de un fundido: arrastrar lo dobla.
    CurvaEntrada,
    CurvaSalida,
    /// Un punto de la línea de volumen de la región, y el tirador del tramo que empieza en él.
    Punto(usize),
    CurvaVolumen(usize),
}

#[derive(Clone)]
enum Arrastre {
    /// En la fila de compases: un clic lleva el cursor, arrastrar marca el bucle.
    Regla { s0: f64, movido: bool },
    Marca { i: usize, agarre: f64 },
    Fader { k: usize, pos0: f32, x0: f64 },
    /// Editando la región `j` de la pista `k` desde `modo`; `original` es como estaba al empezar.
    Region { k: usize, j: usize, modo: Modo, original: engine::Clip, s0: f64, y0: f64, movida: bool },
    /// Moviendo las regiones elegidas. `s0` y `k0`: el segundo y la pista donde se agarraron. `sola`:
    /// si no se mueve, al soltar queda elegida solo la agarrada.
    Mover { grupo: Vec<nucleo::seleccion::Movida>, s0: f64, y0: f64, k0: usize, movida: bool, sola: bool },
    /// El recuadro que elige regiones: desde (s0, y0) hasta (s1, y1), en segundos y en la y del
    /// contenido (sin el desplazamiento). `antes`: las que ya estaban elegidas (Ctrl o Mayús).
    Recuadro { s0: f64, y0: f64, s1: f64, y1: f64, antes: Vec<(usize, usize)>, movido: bool },
    Reordenar { k: usize, y0: f64, destino: Option<usize> },
    Alto { k: usize, h0: f32, y0: f64 },
    /// Cambiando el ancho de la columna de cabeceras.
    Ancho,
    /// Paneo de la pista `k` desde su cabecera ancha.
    Paneo { k: usize, pan0: f32, x0: f64 },
    /// Moviendo el punto `i` de la automatización de la pista `k` (en su fila de alto `h`).
    Auto { k: usize, i: usize, y0: f64, h: f64 },
    /// Doblando el tramo de la automatización que empieza en el punto `i`.
    AutoCurva { k: usize, i: usize, y0: f64, h: f64 },
    /// Marcando un rango de tiempo en la pista `k0` (o en el carril de su toma `toma`).
    Rango { s0: f64, k0: usize, toma: Option<usize>, movido: bool },
    /// Fundido cruzado entre la región `j` y la `jd` (la de su derecha) de la pista `k`.
    Cruzado { k: usize, j: usize, jd: usize, o: engine::Clip, od: engine::Clip, x0: f64 },
    /// Moviendo el acorde `i` (o alargándolo desde su borde derecho).
    Acorde { i: usize, agarre: f64, borde: bool, inicio: f64, fin: f64 },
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
    Acorde(usize),
    Auto(usize),
    /// Un tramo de la automatización de una pista (el índice de su primer punto).
    Tramo(usize, usize),
}

/// Como `clamp`, pero sin cerrar el programa si el mínimo queda por encima del máximo (una región
/// de menos de 8 píxeles con el zoom alejado): entonces vale el mínimo.
/// Los colores de la toma en curso.
const TOMA_FONDO: u32 = 0xFF4A1C1A;
const TOMA_BARRA: u32 = 0xFFD2423B;
const TOMA_ONDA: u32 = 0xFFFFD2CC;

/// Las pistas de instrumento y MIDI no muestran tomas (solo las de audio las usan).
fn es_instrumento(p: &nucleo::pista::Pista) -> bool {
    p.tipo == nucleo::pista::TipoPista::Instrumento
}

fn entre(v: f64, min: f64, max: f64) -> f64 {
    v.min(max).max(min)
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
    /// Alt+arrastrar: las copias que quedan en su lugar (pista, índice), por si no se mueve nada.
    copia_alt: std::cell::RefCell<Vec<(usize, usize)>>,
    /// Las teclas (Mayús, Ctrl…) del último movimiento.
    mods: i32,
    objetivo: Objetivo,
    /// Dónde se hizo el último clic derecho (segundos): para «poner el cursor aquí», el loop del
    /// compás y el marcador.
    menu_s: f64,
    /// La y donde iría la pista que se reordena (una línea naranja).
    linea_destino: Option<f64>,
    /// Grabando: hasta qué segundo se pintó la toma en curso.
    toma_vista: Option<f64>,
}

impl Default for ArregloRust {
    fn default() -> Self {
        Self {
            zoom: 40.0,
            desde: 0.0,
            despl: 0.0,
            alto_total: 0.0,
            duracion: 60.0,
            cabecera: 196.0,
            regla: COMPASES + MARCAS + ACORDES,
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
            copia_alt: Default::default(),
            mods: 0,
            objetivo: Objetivo::Nada,
            menu_s: 0.0,
            linea_destino: None,
            toma_vista: None,
        }
    }
}

/// El instrumento de una pista de instrumento, para mostrarlo en su cabecera.
pub fn instrumento_txt(pi: &nucleo::pista::Pista) -> Option<String> {
    if pi.tipo != nucleo::pista::TipoPista::Instrumento {
        return None;
    }
    Some(if let Some(f) = &pi.plugin {
        nucleo::efectos::nombre_base(&f.nombre())
    } else if let Some(id) = &pi.libreria {
        nucleo::librerias::CATALOGO.iter().find(|p| p.id == id).map_or(id.clone(), |p| p.nombre.to_string())
    } else if pi.sampler.is_some() {
        "Kit propio".into()
    } else if pi.synth.as_ref().is_some_and(|s| s.kit.load(Relaxed)) {
        "Batería QUANTUM".into()
    } else if pi.synth.is_some() {
        "Sintetizador".into()
    } else {
        "Solo MIDI".into()
    })
}

/// Dónde va la etiqueta del instrumento en la cabecera (x, ancho).
fn chip_instrumento(cab: f64) -> (f64, f64) {
    let w = ((cab - 60.0) * 0.45).clamp(70.0, 150.0);
    (cab - 12.0 - w, w)
}

struct Cab {
    nombre_y: f64,
    botones_y: f64,
    botones_x0: f64,
    fader_y: Option<f64>,
}

impl Cab {
    fn de(y0: f64, h: f64, ancho: f64) -> Self {
        if h < 46.0 {
            let cy = y0 + h / 2.0;
            Cab { nombre_y: cy, botones_y: cy, botones_x0: ancho - 12.0 - R_BOTON - PASO_BOTON * (BOTONES.len() - 1) as f64, fader_y: None }
        } else {
            Cab { nombre_y: y0 + 13.0, botones_y: y0 + 33.0, botones_x0: 20.0, fader_y: (h >= 58.0).then_some(y0 + 53.0) }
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
    // La toma en curso también cuenta: la barra de desplazamiento crece mientras se graba.
    let toma = e.motor.as_ref().filter(|m| m.recording.load(Relaxed)).map_or(0.0, |m| m.pos.load(Relaxed) as f64 / sr);
    e.pistas.borrow().iter().flat_map(|p| p.clips.iter()).map(|c| (c.start + c.len) as f64 / sr).fold(toma, f64::max)
}

/// La y de la línea de ganancia de una región (arriba +12 dB, abajo −48 dB).
fn y_ganancia(ry: f64, rh: f64, gain: f32) -> f64 {
    let db = if gain <= 0.0 { GAN_MIN } else { (20.0 * (gain as f64).log10()).clamp(GAN_MIN, GAN_MAX) };
    let t = (db - GAN_MIN) / (GAN_MAX - GAN_MIN);
    ry + rh - 5.0 - t * (rh - TITULO - 9.0).max(4.0)
}

/// La y de un punto de la línea de volumen (`db` sobre la ganancia de la región).
fn y_volumen(ry: f64, rh: f64, gain: f32, db: f32) -> f64 {
    y_ganancia(ry, rh, if gain <= 0.0 { 0.0 } else { gain * 10f32.powf(db / 20.0) })
}

/// Los dB en la y de la línea de ganancia (al revés que `y_ganancia`).
fn db_ganancia(ry: f64, rh: f64, y: f64) -> f64 {
    (GAN_MIN + (ry + rh - 5.0 - y) / (rh - TITULO - 9.0).max(4.0) * (GAN_MAX - GAN_MIN)).clamp(GAN_MIN, GAN_MAX)
}

/// La y de un fundido que va por `g` (0 abajo, 1 debajo de la barra del título).
fn y_fundido(ry: f64, rh: f64, g: f32) -> f64 {
    let (arriba, abajo) = (ry + if rh >= 40.0 { TITULO + 1.0 } else { 1.0 }, ry + rh);
    abajo - g as f64 * (abajo - arriba)
}

/// Desde cuántos píxeles un fundido o un tramo muestra el tirador que lo dobla.
const MIN_TIRADOR: f64 = 26.0;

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
        // El rectángulo entero: uno vacío no se suma a un pedazo ya pedido y se perdía.
        let r = QRect::new(0, 0, self.width().ceil() as i32, self.height().ceil() as i32);
        self.as_mut().update(&r);
    }

    /// Repinta solo una franja de los carriles (de x0 a x1).
    fn repintar_tramo(mut self: Pin<&mut Self>, x0: f64, x1: f64) {
        let (a, b) = (x0.max(0.0).floor(), x1.min(self.width()).ceil());
        if b > a {
            let (y, h) = (self.regla.floor(), self.height());
            self.as_mut().update(&QRect::new(a as i32, y as i32, (b - a) as i32, (h - y).ceil().max(1.0) as i32));
        }
    }

    fn repintar(mut self: Pin<&mut Self>) {
        self.as_mut().redibujar();
    }

    fn actualizar(mut self: Pin<&mut Self>, reproduciendo: bool, segundos: f64) {

        let _medir = crate::medir::Medir::new("arreglo");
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
            self.as_mut().redibujar();
        }
        // De a 5 s, para no mover la barra en cada cuadro al grabar.
        let dur = ((dur / 5.0).ceil() * 5.0 + 30.0).max(60.0);
        if (*self.duracion() - dur).abs() > 0.5 {
            self.as_mut().set_duracion(dur);
        }
        if reproduciendo {
            let n = self.rust().cuadros + 1;
            self.as_mut().rust_mut().cuadros = n;
            // Mientras suena solo cambian las cabeceras (medidores, y faders con automatización).
            if n % 3 == 0 {
                let cab = self.cabecera;
                self.as_mut().repintar_tramo(0.0, cab);
            }
        }
        // La toma en curso: en cada cuadro par crece la punta de la onda.
        let toma = estado::con(|e| e.motor.as_ref().filter(|m| m.recording.load(Relaxed)).map(|m| m.rec_latencia.load(Relaxed) as f64 / m.sample_rate as f64));
        let antes = self.rust().toma_vista;
        match (toma, antes) {
            (Some(lat), Some(t)) if segundos >= t => {
                if self.rust().cuadros % 2 == 0 {
                    // Desde donde llegaba la onda la vez anterior (va detrás del cursor por la latencia
                    // de la entrada). Las notas MIDI cambian de alto con cada una: van desde el comienzo.
                    let midi = estado::con(|e| e.pistas.borrow().iter().any(|p| es_instrumento(p) && p.params.arm.load(Relaxed)));
                    let x0 = if midi { self.cabecera } else { self.x_de(t - lat - 0.15).max(self.cabecera) };
                    // Con el loop, la región MIDI llega hasta el final del loop.
                    let fin = estado::con(|e| e.motor.as_ref().filter(|m| midi && m.looping.load(Relaxed)).map_or(0.0, |m| m.loop_end.load(Relaxed) as f64 / m.sample_rate as f64));
                    let x1 = self.x_de(segundos.max(fin)) + 4.0;
                    self.as_mut().repintar_tramo(x0, x1);
                    self.as_mut().rust_mut().toma_vista = Some(segundos);
                }
            }
            // Empezó, terminó o el loop volvió al comienzo.
            (Some(_), _) => {
                self.as_mut().rust_mut().toma_vista = Some(segundos);
                self.as_mut().redibujar();
            }
            (None, Some(_)) => {
                self.as_mut().rust_mut().toma_vista = None;
                self.as_mut().redibujar();
            }
            (None, None) => {}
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

        let _medir = crate::medir::Medir::new("arreglo.paint");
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
        let [zx0, _, zx1, _] = p.zona();
        let hay_carriles = zx1 > cab;
        for (k, (pi, &(y, alto))) in pistas.iter().zip(&filas).enumerate() {
            if alto <= 0.0 || !hay_carriles {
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
                if x1 < cab.max(zx0) || x0 > w.min(zx1) {
                    continue;
                }
                let activa = c.selected || self.sobre == Some((k, j));
                self.region(p, c, pi.color, x0, x1, y0 + 2.0, alto - 4.0, sr, Some(k) == elegida, activa, estirada);
            }
            if pi.tomas_visibles && !es_instrumento(pi) {
                self.tomas(p, pi, y0 + alto, w, sr);
            }
            if let Some((rel, inicio)) = e.video_de(k) {
                self.video(p, e, &rel, inicio, pi.color, y0, alto, w);
            }
            self.toma_en_curso(p, e, pi, y0 + 2.0, alto - 4.0, sr);
            if pi.auto_visible {
                self.automatizacion(p, e, pi, y0, alto, w, sr);
            }
        }
        // El rango elegido: una franja clara sobre sus pistas.
        if let Some((a, b, k0, k1)) = e.rango.get() {
            let franja = |p: &mut Pintor, a: f64, b: f64, y: f64, h: f64| {
                let (x0, x1) = (self.x_de(a).max(cab), self.x_de(b).min(w));
                if x1 > x0 {
                    p.rect(x0, y, x1 - x0, h, 0x38FFFFFF);
                    p.rect(x0, y, 1.0, h, 0xE0FFFFFF);
                    p.rect(x1, y, 1.0, h, 0xE0FFFFFF);
                }
            };
            p.suave(false);
            for (pi, &(y, alto)) in pistas.iter().zip(&filas).take(k1 + 1).skip(k0).filter(|(_, f)| f.1 > 0.0) {
                let y0 = regla + y - self.despl;
                let at = pi.alto_toma as f64;
                match e.rango_toma.get() {
                    Some(t) => franja(p, a, b, y0 + alto + t as f64 * at, at),
                    None => {
                        franja(p, a, b, y0, alto);
                        // En los carriles, solo la toma que suena ahí: es la que también se corta.
                        if pi.tomas_visibles && !es_instrumento(pi) {
                            for (t, clips) in pi.tomas.iter().enumerate() {
                                for (i, f) in clips.iter().flat_map(|c| nucleo::tomas::en_uso(pi, c)) {
                                    franja(p, a.max(i as f64 / sr), b.min(f as f64 / sr), y0 + alto + t as f64 * at, at);
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(Arrastre::Recuadro { s0, y0, s1, y1, movido: true, .. }) = &self.arrastre {
            let (x0, x1) = (self.x_de(s0.min(*s1)), self.x_de(s0.max(*s1)));
            let (a, b) = (y0.min(*y1) + regla - self.despl, y0.max(*y1) + regla - self.despl);
            p.suave(false);
            p.rect(x0, a, x1 - x0, b - a, con_alfa(ACENTO, 0.12));
            for (x, y, w, h) in [(x0, a, x1 - x0, 1.0), (x0, b, x1 - x0 + 1.0, 1.0), (x0, a, 1.0, b - a), (x1, a, 1.0, b - a)] {
                p.rect(x, y, w, h, ACENTO);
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
        let hay_cabeceras = p.zona()[0] < cab;
        for (k, (pi, &(y, alto))) in pistas.iter().zip(&filas).enumerate() {
            if alto <= 0.0 || !hay_cabeceras {
                continue;
            }
            let y0 = regla + y - self.despl;
            if y0 > h || y0 + alto < regla {
                continue;
            }
            self.cabecera_pista(p, pi, y0, alto, Some(k) == elegida, e.nivel(k));
            if pi.tomas_visibles && !es_instrumento(pi) {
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

        if p.zona()[1] < regla {
            self.regla_compases(p, e, w);
        }

        if pistas.is_empty() {
            p.texto(cab, regla, w - cab, h - regla, "Sin pistas: clic derecho para agregar una", TEXTO_SUAVE, 14.0, pt::NORMAL, pt::CENTRO);
        }
    }

    fn pintar_rejilla(&self, p: &mut Pintor, e: &Estado, w: f64, h: f64) {

        let _medir = crate::medir::Medir::new("arreglo.rejilla");
        let bpm = e.bpm.get() as f64;
        let (n, d) = e.metrica.get();
        let tiempo = 60.0 / bpm * 4.0 / d as f64;
        let compas = tiempo * n as f64;
        let paso = 60.0 / bpm * 4.0 / e.rejilla.get().max(1) as f64;
        let [zx0, _, zx1, _] = p.zona();
        let (t0, t1) = (self.seg_de(zx0.max(self.cabecera)).max(0.0), self.seg_de(w.min(zx1)));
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

        let _medir = crate::medir::Medir::new("arreglo.regla");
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
        // Acordes.
        let ya = COMPASES + MARCAS;
        p.suave(false);
        p.rect(cab, ya, w - cab, 1.0, 0xFF262626);
        p.suave(true);
        for a in e.acordes.borrow().iter() {
            let (x0, x1) = (self.x_de(a.inicio), self.x_de(a.fin));
            if x1 < cab || x0 > w {
                continue;
            }
            p.redondo(x0 + 1.0, ya + 2.0, (x1 - x0 - 2.0).max(4.0), ACORDES - 4.0, 2.0, 0xFF2E3B4F, 0xFF4F6E96, 1.0);
            p.texto(x0 + 6.0, ya + 2.0, (x1 - x0 - 10.0).max(0.0), ACORDES - 4.0, &a.nombre, 0xFFDCE8FF, 11.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
        }
        p.suave(false);
        p.rect(0.0, 0.0, cab, self.regla, FONDO_REGLA);
        p.rect(cab - 1.0, 0.0, 1.0, self.regla, LINEA);
        p.texto(12.0, ya, cab - 20.0, ACORDES, &format!("Acordes · {} bpm", e.bpm.get()), 0xFF6A6A6A, 10.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        p.texto(12.0, 0.0, cab - 20.0, COMPASES, "Pistas", TEXTO_SUAVE, 11.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
        p.texto(12.0, COMPASES, cab - 20.0, MARCAS, "Marcadores", 0xFF6A6A6A, 10.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
    }

    fn cabecera_pista(&self, p: &mut Pintor, pi: &nucleo::pista::Pista, y0: f64, h: f64, elegida: bool, nivel: f32) {

        let _medir = crate::medir::Medir::new("arreglo.cabecera");
        let cab = self.cabecera;
        let color = opaco(pi.color);
        p.suave(false);
        let fondo = mezcla(FONDO_CABECERA, color, if elegida { 0.28 } else if pi.marcada { 0.2 } else { 0.1 });
        p.rect(0.0, y0, cab, h, fondo);
        p.rect(0.0, y0, 6.0, h, color);
        p.rect(0.0, y0 + h - 1.0, cab, 1.0, LINEA);
        // Marcada (Ctrl/Mayús+clic): un borde fino del color de la pista.
        if pi.marcada {
            p.suave(true);
            p.redondo(0.5, y0 + 0.5, cab - 1.0, h - 1.0, 2.0, 0, mezcla(color, 0xFFFFFFFF, 0.3), 1.0);
        }
        let l = Cab::de(y0, h, cab);
        // El ícono de la pista (un clic lo cambia) y el nombre.
        let icono = if pi.icono.is_empty() { crate::iconos::por_defecto(pi) } else { pi.icono.as_str() };
        crate::iconos::dibujar(p, icono, 10.0, l.nombre_y - 10.0, 20.0, mezcla(color, 0xFFFFFFFF, 0.35));
        p.suave(false);
        let ancho_nombre = if h < 46.0 { l.botones_x0 - R_BOTON - 40.0 } else { cab - 80.0 };
        // La entrada de audio (de qué canal graba), a la derecha del nombre.
        if h >= 46.0 && pi.tipo == nucleo::pista::TipoPista::Audio && !pi.bus {
            let ent = match pi.entrada {
                nucleo::pista::EntradaAudio::Ninguna => "—".to_string(),
                nucleo::pista::EntradaAudio::Mono(c) => format!("In {}", c + 1),
                nucleo::pista::EntradaAudio::Estereo(c) => format!("In {}-{}", c + 1, c + 2),
            };
            p.texto(cab - 62.0, l.nombre_y - 8.0, 50.0, 16.0, &ent, TEXTO_SUAVE, 10.0, pt::NORMAL, pt::DER | pt::CENTRO_V);
        }
        // El instrumento (un clic lo abre en una ventana).
        let ancho_nombre = match instrumento_txt(pi).filter(|_| h >= 46.0) {
            Some(t) => {
                let (cx, cw) = chip_instrumento(cab);
                p.suave(true);
                p.redondo(cx, l.nombre_y - 8.0, cw, 16.0, 3.0, 0xFF18181B, mezcla(color, 0xFF000000, 0.2), 1.0);
                p.suave(false);
                p.rect(cx + 4.0, l.nombre_y - 4.0, 2.0, 8.0, color);
                p.texto(cx + 9.0, l.nombre_y - 8.0, cw - 13.0, 16.0, &t, TEXTO_SUAVE, 10.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
                (cx - 40.0).min(ancho_nombre)
            }
            None => ancho_nombre,
        };
        p.texto(35.0, l.nombre_y - 9.0, ancho_nombre, 18.0, &pi.nombre, TEXTO, 12.0, if elegida { pt::MEDIO } else { pt::NORMAL }, pt::IZQ | pt::CENTRO_V);
        for (i, f) in BOTONES.iter().enumerate() {
            botones::redondo(p, l.boton_x(i), l.botones_y, R_BOTON, *f, encendido(pi, *f));
        }
        if !pi.tomas.is_empty() && !es_instrumento(pi) && h >= 52.0 {
            let x = l.boton_x(BOTONES.len()) - R_BOTON + 2.0;
            let on = pi.tomas_visibles;
            p.suave(true);
            p.redondo(x, l.botones_y - 9.0, TOMAS_ANCHO, 18.0, 9.0, if on { ACENTO } else { 0xFF2B2B2E }, con_alfa(ACENTO, 0.7), 1.0);
            p.texto(x, l.botones_y - 9.0, TOMAS_ANCHO, 18.0, &format!("{} {}", if on { "▾" } else { "▸" }, pi.tomas.len()), if on { 0xFF141414 } else { ACENTO }, 10.5, pt::MEDIO, pt::CENTRO);
        }
        let nivel = nivel.clamp(0.0, 1.5) as f64;
        let db = if nivel > 0.0 { 20.0 * nivel.log10() } else { -100.0 };
        let f = ((db + 60.0) / 66.0).clamp(0.0, 1.0);
        p.suave(false);
        p.rect(cab - 6.0, y0 + 4.0, 3.0, h - 8.0, 0xFF0E0E0E);
        let alto_m = (h - 8.0) * f;
        p.rect(cab - 6.0, y0 + h - 4.0 - alto_m, 3.0, alto_m, if db > -1.0 { 0xFFED423D } else { 0xFF3FC86A });
        let ancha = cab >= 270.0;
        if ancha && h >= 46.0 {
            // Paneo (una barra desde el centro) y adónde sale.
            let (px0, pw) = (cab - 118.0, 52.0);
            let py = l.botones_y;
            let pan = pi.params.pan.get() as f64;
            p.suave(false);
            p.rect(px0, py - 2.0, pw, 4.0, 0xFF0E0E0E);
            let (a, b) = if pan >= 0.0 { (px0 + pw / 2.0, px0 + pw / 2.0 + pan * pw / 2.0) } else { (px0 + pw / 2.0 + pan * pw / 2.0, px0 + pw / 2.0) };
            p.rect(a, py - 2.0, (b - a).max(1.0), 4.0, color);
            p.rect(px0 + pw / 2.0 + pan * pw / 2.0 - 1.0, py - 5.0, 2.0, 10.0, 0xFFE4E4E4);
            let pt_ = if pan.abs() < 0.01 { "C".to_string() } else if pan < 0.0 { format!("L{:.0}", -pan * 100.0) } else { format!("R{:.0}", pan * 100.0) };
            p.texto(px0 + pw + 4.0, py - 7.0, 40.0, 14.0, &pt_, TEXTO_SUAVE, 10.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        }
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

    /// Mientras se graba, en las pistas armadas: una región roja que crece con el cursor, con la onda
    /// que va entrando (audio) o las notas que se tocan (MIDI).
    fn toma_en_curso(&self, p: &mut Pintor, e: &Estado, pi: &nucleo::pista::Pista, y0: f64, h: f64, sr: f64) {
        let Some(m) = e.motor.as_ref().filter(|m| m.recording.load(Relaxed) && pi.params.arm.load(Relaxed)) else { return };
        let rec = e.grabacion.borrow();
        let barra = if h >= 40.0 { TITULO } else { 0.0 };
        let caja = |p: &mut Pintor, x0: f64, x1: f64| {
            let (a, b) = (x0.max(self.cabecera - 4.0), x1.min(self.width() + 4.0));
            if b <= a {
                return;
            }
            p.suave(false);
            p.rect(a, y0, b - a, h, TOMA_FONDO);
            p.rect(a, y0, b - a, barra, TOMA_BARRA);
            p.rect(a, y0 + h - 1.0, b - a, 1.0, TOMA_BARRA);
            p.rect(a, y0, 1.0, h, TOMA_BARRA);
            p.suave(true);
        };
        // El rótulo va una sola vez, encima de todas las vueltas.
        let rotulo = |p: &mut Pintor, x0: f64, x1: f64| {
            let (a, b) = (x0.max(self.cabecera), x1.min(self.width()));
            if barra > 0.0 && b - a > 60.0 {
                p.texto(a + 5.0, y0, b - a - 8.0, barra, "Grabando…", 0xFFFFFFFF, 10.5, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
            }
        };
        let (cy0, ch) = (y0 + barra + 1.0, h - barra - 2.0);
        let ahora = m.pos.load(Relaxed) as f64 / sr;
        if es_instrumento(pi) {
            let puerto = pi.teclado.as_ref().and_then(|t| e.midi_nombres.borrow().iter().position(|n| n == t)).map(|k| k as u8);
            let (a, b, notas) = rec.midi_en_curso(m, puerto);
            let x0 = self.x_de(a as f64 / sr);
            let x1 = self.x_de((b as f64 / sr).max(ahora));
            caja(p, x0, x1);
            rotulo(p, x0, x1);
            let c = engine::Clip::new(engine::Source::Midi(std::sync::Arc::new(vec![])), a, b.saturating_sub(a).max(1));
            self.notas(p, &notas, &c, x0, cy0, ch, sr, TOMA_ONDA);
            return;
        }
        // Todavía sin nada de la entrada, `picos` está vacío: la región se ve igual desde el comienzo.
        let Some(picos) = rec.picos_de(&pi.params) else { return };
        let bloque = nucleo::grabacion::BLOQUE as u64;
        let pasadas = rec.pasadas_en_curso(m, picos.len() as u64 * bloque);
        if pasadas.is_empty() {
            let x0 = self.x_de(nucleo::grabacion::Grabacion::inicio(m) as f64 / sr);
            caja(p, x0, self.x_de(ahora));
            rotulo(p, x0, self.x_de(ahora));
        }
        let mut extremos = (f64::MAX, f64::MIN);
        // Con el loop: la vuelta anterior, que queda debajo hasta que la nueva la tapa, y la de ahora.
        for (i, t) in pasadas.iter().enumerate().skip(pasadas.len().saturating_sub(2)) {
            let (ini, fin) = (t.inicio as f64 / sr, (t.inicio + t.largo) as f64 / sr);
            let x0 = self.x_de(ini);
            // La última llega hasta el cursor, aunque la onda venga un poco atrás.
            let x1 = self.x_de(if i + 1 == pasadas.len() && ahora > fin && ahora - fin < 1.0 { ahora } else { fin });
            caja(p, x0, x1);
            extremos = (extremos.0.min(x0), extremos.1.max(x1));
            let [zx0, _, zx1, _] = p.zona();
            let (a, z) = (x0.max(self.cabecera).max(zx0 - 3.0).floor(), self.x_de(fin).min(self.width()).min(zx1 + 3.0).floor());
            if z <= a || ch < 4.0 {
                continue;
            }
            let (cy, medio) = (cy0 + ch / 2.0, ch / 2.0 - 1.0);
            let pico_en = |x: f64| ((t.desde as f64 + (x - x0) / self.zoom * sr) / bloque as f64).max(0.0);
            let columnas = (z - a) as usize + 1;
            let mut arriba = Vec::with_capacity(columnas * 4);
            let mut abajo = Vec::with_capacity(columnas * 2);
            for j in 0..columnas {
                let x = a + j as f64;
                let i0 = (pico_en(x) as usize).min(picos.len());
                let i1 = (pico_en(x + 1.0).ceil() as usize).max(i0 + 1).min(picos.len());
                let (mn, mx) = picos[i0..i1].iter().fold((0f32, 0f32), |(a, b), &(mn, mx)| (a.min(mn), b.max(mx)));
                arriba.extend([x, cy - (mx.min(1.0) as f64 * medio).max(0.5)]);
                abajo.extend([x, cy + (-mn.max(-1.0) as f64 * medio).max(0.5)]);
            }
            for j in (0..columnas).rev() {
                arriba.extend([abajo[j * 2], abajo[j * 2 + 1]]);
            }
            p.poligono(&arriba, TOMA_ONDA);
        }
        rotulo(p, extremos.0, extremos.1);
    }

    #[allow(clippy::too_many_arguments)]
    fn region(&self, p: &mut Pintor, c: &engine::Clip, color: u32, x0: f64, x1: f64, y0: f64, h: f64, sr: f64, en_elegida: bool, activa: bool, estirada: bool) {
        let _medir = crate::medir::Medir::new("arreglo.region");
        let color = opaco(color);
        let ancho = (x1 - x0).max(2.0);
        let fondo = mezcla(0xFF161616, color, if c.selected { 0.62 } else { 0.48 });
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
        for (largo, curva, borde, signo) in [(fi, c.curva_in, x0, 1.0), (fo, c.curva_out, x1, -1.0)] {
            if largo <= 1.0 {
                continue;
            }
            let n = ((largo / 3.0) as usize).clamp(8, 96);
            let mut v: Vec<f64> = (0..=n).flat_map(|i| { let u = i as f64 / n as f64; [borde + signo * largo * u, y_fundido(y0, h, curva.valor(u as f32))] }).collect();
            p.polilinea(&v, 0xCCFFFFFF, 1.2);
            v.extend([borde, cy0]);
            p.poligono(&v, 0x55000000);
            if activa && barra > 0.0 && largo >= MIN_TIRADOR {
                p.circulo(borde + signo * largo / 2.0, y_fundido(y0, h, curva.valor(0.5)), 4.0, ACENTO, 0xFF000000, 1.0);
            }
        }
        if let Some(puntos) = c.ganancia.as_deref().filter(|_| barra > 0.0) {
            self.linea_volumen(p, c, puntos, x0, x1, y0, h, sr, activa);
        }
        // Manijas: solo en la región elegida o bajo el mouse (o si ya tiene un fundido).
        if barra > 0.0 && (activa || fi > 1.0 || fo > 1.0) {
            let (hi, ho) = (entre(x0 + fi, x0 + 4.0, x1 - 4.0), entre(x1 - fo, x0 + 4.0, x1 - 4.0));
            for hx in [hi, ho] {
                p.circulo(hx, y0 + TITULO, 4.0, 0xFFFFFFFF, 0xFF000000, 1.0);
            }
        }
        if activa && x1 - x0 > 30.0 && h >= 30.0 {
            p.poligono(&[x1 - 14.0, y0 + h - 1.0, x1 - 1.0, y0 + h - 1.0, x1 - 1.0, y0 + h - 14.0], 0xEEFFFFFF);
            p.linea(x1 - 9.0, y0 + h - 3.0, x1 - 3.0, y0 + h - 9.0, 0xFF141414, 1.0);
            let gy = y_ganancia(y0, h, c.gain);
            if c.ganancia.is_none() || barra <= 0.0 {
                p.linea(x0 + 2.0, gy, x1 - 2.0, gy, 0x99FFFFFF, 1.0);
            }
            if (c.gain - 1.0).abs() > 1e-3 {
                let db = if c.gain <= 0.0 { "−∞ dB".to_string() } else { format!("{:+.1} dB", 20.0 * c.gain.log10()).replace('-', "−") };
                p.texto(x0.max(self.cabecera) + 5.0, gy - 15.0, 70.0, 14.0, &db, 0xFFFFFFFF, 10.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
            }
        }
    }

    /// La línea de volumen de la región: sus tramos (rectos o doblados), sus puntos y los tiradores.
    #[allow(clippy::too_many_arguments)]
    fn linea_volumen(&self, p: &mut Pintor, c: &engine::Clip, puntos: &[(u64, f32)], x0: f64, x1: f64, y0: f64, h: f64, sr: f64, activa: bool) {
        let x = |f: u64| x0 + (f as f64 - c.offset as f64) / sr * self.zoom;
        let y = |db: f32| y_volumen(y0, h, c.gain, db);
        let curvas = c.ganancia_curvas.as_deref().map_or(&[][..], |v| v);
        let mut v = Vec::with_capacity(puntos.len() * 2 + 4);
        v.extend([x0.min(x(puntos[0].0)), y(puntos[0].1)]);
        for (f, db) in engine::curvas::en_rectas(puntos, curvas) {
            v.extend([x(f), y(db)]);
        }
        let u = puntos[puntos.len() - 1];
        v.extend([x1.max(x(u.0)), y(u.1)]);
        p.guardar();
        p.recortar(x0.max(self.cabecera), y0, x1.min(self.width()) - x0.max(self.cabecera), h);
        p.polilinea(&v, 0xFFFFDB33, 1.5);
        p.restaurar();
        if !activa {
            return;
        }
        for (i, &(f, db)) in puntos.iter().enumerate() {
            if let Some((tx, ty)) = self.tirador_volumen(c, i, x0, y0, h, sr) {
                p.circulo(tx, ty, 3.5, ACENTO, 0xFF000000, 1.0);
            }
            if (c.offset..=c.offset + c.len).contains(&f) {
                p.circulo(entre(x(f), x0 + 3.0, x1 - 3.0), y(db), 4.0, 0xFFFFDB33, 0xFF000000, 1.0);
            }
        }
    }

    /// Dónde está el tirador que dobla el tramo `i` de la línea de volumen (si se ve).
    fn tirador_volumen(&self, c: &engine::Clip, i: usize, x0: f64, y0: f64, h: f64, sr: f64) -> Option<(f64, f64)> {
        let puntos = c.ganancia.as_deref()?;
        let (a, b) = (puntos.get(i)?, puntos.get(i + 1)?);
        let largo = (b.0 - a.0) as f64 / sr * self.zoom;
        let medio = (a.0 + b.0) / 2;
        if largo < MIN_TIRADOR || (y_volumen(y0, h, c.gain, a.1) - y_volumen(y0, h, c.gain, b.1)).abs() < 6.0 || !(c.offset..=c.offset + c.len).contains(&medio) {
            return None;
        }
        let db = a.1 + (b.1 - a.1) * nucleo::fundidos::curva_tramo(c, i).valor(0.5);
        Some((x0 + (medio as f64 - c.offset as f64) / sr * self.zoom, y_volumen(y0, h, c.gain, db)))
    }

    /// Los carriles de tomas debajo de la pista: cada toma con sus regiones, apagadas, y con el color
    /// de la pista la parte que suena.
    fn tomas(&self, p: &mut Pintor, pi: &nucleo::pista::Pista, y: f64, w: f64, sr: f64) {
        let at = pi.alto_toma as f64;
        for (t, clips) in pi.tomas.iter().enumerate() {
            let ty = y + t as f64 * at;
            p.suave(false);
            p.rect(self.cabecera, ty, w - self.cabecera, at, 0xFF121212);
            p.rect(self.cabecera, ty + at - 1.0, w - self.cabecera, 1.0, LINEA);
            p.suave(true);
            let color = mezcla(opaco(pi.color), 0xFF505050, 0.75);
            for c in clips {
                let (x0, x1) = (self.x_de(c.start as f64 / sr), self.x_de((c.start + c.len) as f64 / sr));
                if x1 < self.cabecera || x0 > w {
                    continue;
                }
                self.region(p, c, color & 0x00FF_FFFF, x0, x1, ty + 2.0, at - 4.0, sr, false, false, false);
                for (a, b) in nucleo::tomas::en_uso(pi, c) {
                    let (xa, xb) = (self.x_de(a as f64 / sr).max(self.cabecera), self.x_de(b as f64 / sr).min(w));
                    if xb > xa {
                        p.guardar();
                        p.recortar(xa, ty, xb - xa, at);
                        self.region(p, c, pi.color, x0, x1, ty + 2.0, at - 4.0, sr, true, false, false);
                        p.restaurar();
                    }
                }
            }
        }
    }

    /// La región de una pista de video: la tira de fotogramas (los del momento de cada lugar).
    #[allow(clippy::too_many_arguments)]
    fn video(&self, p: &mut Pintor, e: &Estado, rel: &str, inicio: f64, color: u32, y0: f64, h: f64, w: f64) {
        e.preparar_video(rel);
        let datos = e.videos.borrow().get(rel).cloned();
        let dur = datos.as_ref().map_or(10.0, |d| d.0.duracion);
        let (x0, x1) = (self.x_de(inicio), self.x_de(inicio + dur));
        if x1 < self.cabecera || x0 > w {
            return;
        }
        let (ry, rh) = (y0 + 2.0, h - 4.0);
        let (vx0, vx1) = (x0.max(self.cabecera), x1.min(w));
        p.suave(true);
        p.redondo(vx0, ry, vx1 - vx0, rh, 3.0, 0xFF0F1014, opaco(color), 1.0);
        let alto_c = (rh - TITULO - 2.0).max(10.0);
        let aspecto = datos.as_ref().map_or(16.0 / 9.0, |d| d.0.ancho as f64 / d.0.alto.max(1) as f64);
        let ancho_c = (alto_c * aspecto).max(12.0);
        p.guardar();
        p.recortar(vx0, ry, vx1 - vx0, rh);
        match &datos {
            Some((_, carpeta, true)) => {
                let mut px = x0 + ((vx0 - x0) / ancho_c).floor().max(0.0) * ancho_c;
                while px < vx1 {
                    let t = (px - x0) / self.zoom;
                    let ruta = nucleo::video::cuadro(carpeta, nucleo::video::indice(t));
                    p.imagen_archivo(px, ry + TITULO + 1.0, ancho_c, alto_c, &ruta.to_string_lossy());
                    px += ancho_c;
                }
            }
            _ => p.texto(vx0 + 8.0, ry + TITULO, vx1 - vx0 - 16.0, alto_c, "Preparando los fotogramas…", 0xFFC9C9C9, 10.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V),
        }
        p.rect(vx0, ry, vx1 - vx0, TITULO, con_alfa(opaco(color), 0.9));
        let nombre = std::path::Path::new(rel).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        p.texto(vx0 + 6.0, ry, vx1 - vx0 - 12.0, TITULO, &format!("VIDEO · {nombre}"), 0xFFFFFFFF, 10.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
        p.restaurar();
    }

    /// La curva de automatización sobre el carril: la etiqueta (volumen o paneo), la línea y los
    /// puntos.
    #[allow(clippy::too_many_arguments)]
    fn automatizacion(&self, p: &mut Pintor, e: &Estado, pi: &nucleo::pista::Pista, y0: f64, h: f64, w: f64, sr: f64) {
        let _medir = crate::medir::Medir::new("arreglo.auto");
        let param = pi.auto_param;
        let puntos = pi.puntos_auto(param);
        let color = 0xFFA87AFF;
        p.suave(false);
        p.rect(self.cabecera, y0, w - self.cabecera, h, 0x33000000);
        // El valor sin puntos: el del fader, el del paneo o el medio.
        let actual = match param {
            0 => engine::fader_pos(pi.params.gain.get()),
            1 => pi.params.pan.get(),
            _ => 0.5,
        };
        let mut v = Vec::with_capacity(puntos.len() * 2 + 4);
        let primero = puntos.first().map_or(actual, |q| q.1);
        v.extend([self.cabecera, y_auto(param, primero, y0, h)]);
        for (f, val) in engine::curvas::en_rectas(puntos, pi.curvas_auto(param)) {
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
        // Los tiradores que doblan cada tramo.
        for i in 0..puntos.len() {
            if let Some((x, y)) = self.tirador_auto(pi, i, y0, h, sr).filter(|t| t.0 >= self.cabecera && t.0 <= w) {
                p.circulo(x, y, 3.5, ACENTO, 0xFF000000, 1.0);
            }
        }
        let nombre = format!("{} ▾", pi.nombre_auto(param));
        let ancho = (p.ancho_texto(&nombre, 10.0, pt::MEDIO) + 12.0).min(260.0);
        p.redondo(self.cabecera + 4.0, y0 + 2.0, ancho, 14.0, 2.0, color, 0, 0.0);
        p.texto(self.cabecera + 8.0, y0 + 2.0, ancho - 8.0, 14.0, &nombre, 0xFF141414, 10.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
        let _ = e;
    }

    /// Dónde está el tirador que dobla el tramo `i` de la automatización (si se ve).
    fn tirador_auto(&self, pi: &nucleo::pista::Pista, i: usize, y0: f64, h: f64, sr: f64) -> Option<(f64, f64)> {
        let param = pi.auto_param;
        let puntos = pi.puntos_auto(param);
        let (a, b) = (puntos.get(i)?, puntos.get(i + 1)?);
        let (xa, xb) = (self.x_de(a.0 as f64 / sr), self.x_de(b.0 as f64 / sr));
        if xb - xa < MIN_TIRADOR || (y_auto(param, a.1, y0, h) - y_auto(param, b.1, y0, h)).abs() < 6.0 {
            return None;
        }
        let m = engine::curvas::curva_de(pi.curvas_auto(param), a.0).valor(0.5);
        Some(((xa + xb) / 2.0, y_auto(param, a.1 + (b.1 - a.1) * m, y0, h)))
    }

    #[allow(clippy::too_many_arguments)]
    fn onda(&self, p: &mut Pintor, b: &engine::AudioBuf, c: &engine::Clip, x0: f64, x1: f64, y0: f64, h: f64, sr: f64, tinta: u32) {
        let _medir = crate::medir::Medir::new("arreglo.onda");
        if b.peaks.is_empty() {
            return;
        }
        // Solo las columnas que se repintan (con un poco de margen).
        let [zx0, _, zx1, _] = p.zona();
        let (a, z) = (x0.max(self.cabecera).max(zx0 - 3.0).floor(), x1.min(self.width()).min(zx1 + 3.0).ceil());
        if z <= a {
            return;
        }
        let cy = y0 + h / 2.0;
        let medio = h / 2.0 - 1.0;
        let bloque = engine::PEAK_BLOCK as f64;
        let por_px = sr / self.zoom;
        // El volumen de la región en cada columna: la onda se ve como suena (fundidos y línea).
        let plano = c.fade_in == 0 && c.fade_out == 0 && c.ganancia.is_none();
        let gan = |x: f64| if plano { c.gain.max(0.0) as f64 } else { c.nivel(c.start + (((x - x0) * por_px).max(0.0) as u64).min(c.len.saturating_sub(1))) as f64 };
        let n = b.frames.len();
        // Muy cerca: cada muestra (un punto y la línea que las une, el promedio de los canales).
        if por_px < 1.5 {
            let f_ini = (c.offset as f64 + (a - x0) * por_px).floor().max(0.0) as usize;
            let f_fin = ((c.offset as f64 + (z - x0) * por_px).ceil() as usize + 1).min(n).min((c.offset + c.len) as usize);
            let mut v = Vec::with_capacity((f_fin.saturating_sub(f_ini)) * 2);
            for f in f_ini..f_fin {
                let x = x0 + (f as f64 - c.offset as f64) / por_px;
                let m = (b.frames[f][0] + b.frames[f][1]) as f64 * 0.5 * gan(x);
                v.extend([x, cy - m.clamp(-1.0, 1.0) * medio]);
            }
            p.linea(a, cy, z, cy, 0x55FFFFFF, 1.0);
            p.polilinea(&v, tinta, 1.4);
            if por_px < 0.15 {
                for i in 0..v.len() / 2 {
                    p.circulo(v[i * 2], v[i * 2 + 1], 2.2, tinta, 0, 0.0);
                }
            }
            return;
        }
        // Cerca: el mínimo y el máximo de las muestras de cada columna (la forma real, no simétrica).
        if por_px < bloque {
            let mut arriba = Vec::with_capacity(((z - a) as usize + 2) * 2);
            let mut abajo = Vec::with_capacity(((z - a) as usize + 2) * 2);
            let mut x = a;
            while x <= z {
                let f0 = (c.offset as f64 + (x - x0) * por_px).max(0.0) as usize;
                let f1 = ((c.offset as f64 + (x + 1.0 - x0) * por_px).ceil() as usize).min(n);
                let (mut mn, mut mx) = (0.0f32, 0.0f32);
                for fr in b.frames.get(f0.min(n)..f1.max(f0).min(n)).unwrap_or(&[]) {
                    let m = (fr[0] + fr[1]) * 0.5;
                    mn = mn.min(m);
                    mx = mx.max(m);
                }
                let g = gan(x);
                arriba.extend([x, cy - (mx as f64 * g).clamp(-1.0, 1.0) * medio]);
                abajo.extend([x, cy - (mn as f64 * g).clamp(-1.0, 1.0) * medio]);
                x += 1.0;
            }
            for i in (0..abajo.len() / 2).rev() {
                arriba.extend([abajo[i * 2], abajo[i * 2 + 1]]);
            }
            p.poligono(&arriba, tinta);
            return;
        }
        let mut arriba = Vec::with_capacity(((z - a) as usize + 2) * 2);
        let mut x = a;
        while x <= z {
            let f0 = c.offset as f64 + (x - x0) * por_px;
            let f1 = f0 + por_px;
            let (i0, i1) = ((f0 / bloque).floor().max(0.0) as usize, ((f1 / bloque).ceil() as usize).max((f0 / bloque) as usize + 1));
            let pico = b.peaks.get(i0.min(b.peaks.len())..i1.min(b.peaks.len())).map_or(0.0, |v| v.iter().fold(0.0f32, |m, &s| m.max(s))) as f64;
            let alto = (pico * gan(x)).min(1.0) * medio;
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
            if h <= 0.0 || !p.tomas_visibles || es_instrumento(p) {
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
        // La unión de dos regiones de audio seguidas, en la mitad de abajo: fundido cruzado.
        if e.herramienta.get() == 0 && y > ry + rh * 0.55 {
            let audio = |c: &engine::Clip| matches!(c.src, engine::Source::Audio(_));
            for (j, c) in pi.clips.iter().enumerate().filter(|(_, c)| audio(c)) {
                let xu = self.x_de((c.start + c.len) as f64 / sr);
                if (x - xu).abs() <= 6.0 && pi.clips.iter().any(|o| audio(o) && o.start > c.start && (self.x_de(o.start as f64 / sr) - xu).abs() <= 2.0) {
                    return Some((k, j, Modo::Cruzado));
                }
            }
        }
        pi.clips.iter().enumerate().rev().find_map(|(j, c)| {
            let (x0, x1) = (self.x_de(c.start as f64 / sr), self.x_de((c.start + c.len) as f64 / sr));
            (x >= x0 && x <= x1).then(|| {
                if e.herramienta.get() == 3 {
                    return (k, j, Modo::Rango);
                }
                let borde = BORDE.min((x1 - x0) / 4.0);
                let (fi, fo) = (x0 + c.fade_in as f64 / sr * self.zoom, x1 - c.fade_out as f64 / sr * self.zoom);
                let (hi, ho) = (entre(fi, x0 + 4.0, x1 - 4.0), entre(fo, x0 + 4.0, x1 - 4.0));
                let sobre = |hx: f64| ((x - hx).abs() <= 7.0 && (y - (ry + TITULO)).abs() <= 7.0) || ((x - hx).abs() <= 5.0 && y - ry <= TITULO);
                let toca = |t: (f64, f64)| (x - t.0).abs() <= 7.0 && (y - t.1).abs() <= 7.0;
                let tirador = |largo: f64, cx: f64, k: engine::curvas::Curva| rh >= 40.0 && largo >= MIN_TIRADOR && toca((cx, y_fundido(ry, rh, k.valor(0.5))));
                // La línea de volumen: primero sus puntos, después los tiradores de sus tramos.
                let volumen = c.ganancia.as_deref().filter(|_| rh >= 40.0).and_then(|puntos| {
                    let px = |f: u64| x0 + (f as f64 - c.offset as f64) / sr * self.zoom;
                    let dentro = |f: u64| (c.offset..=c.offset + c.len).contains(&f);
                    let punto = puntos.iter().position(|&(f, db)| dentro(f) && toca((entre(px(f), x0 + 3.0, x1 - 3.0), y_volumen(ry, rh, c.gain, db)))).map(Modo::Punto);
                    punto.or_else(|| (0..puntos.len()).find(|&i| self.tirador_volumen(c, i, x0, ry, rh, sr).is_some_and(toca)).map(Modo::CurvaVolumen))
                });
                // La y de la línea de ganancia bajo el mouse.
                let y_linea = match c.ganancia.as_deref().filter(|_| rh >= 40.0) {
                    Some(puntos) => {
                        let f = c.offset + ((x - x0) / self.zoom * sr).max(0.0) as u64;
                        let db = engine::curvas::valor_en(puntos, c.ganancia_curvas.as_deref().map_or(&[], |v| v), f).unwrap_or(0.0);
                        y_volumen(ry, rh, c.gain, db)
                    }
                    None => y_ganancia(ry, rh, c.gain),
                };
                let modo = if tirador(fi - x0, (x0 + fi) / 2.0, c.curva_in) {
                    Modo::CurvaEntrada
                } else if tirador(x1 - fo, (x1 + fo) / 2.0, c.curva_out) {
                    Modo::CurvaSalida
                } else if let Some(m) = volumen {
                    m
                } else if rh >= 40.0 && sobre(hi) && x - x0 < (x1 - x0) / 2.0 {
                    Modo::FundidoEntrada
                } else if rh >= 40.0 && sobre(ho) && x - x0 >= (x1 - x0) / 2.0 {
                    Modo::FundidoSalida
                } else if x1 - x <= 15.0 && y >= ry + rh - 15.0 && x1 - x0 > 30.0 && matches!(c.src, engine::Source::Audio(_)) {
                    Modo::Estirar
                } else if rh >= 30.0 && (y - y_linea).abs() <= 4.0 && x - x0 > borde && x1 - x > borde {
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

    /// El acorde bajo la x (en su fila) y si está sobre su borde derecho.
    fn acorde_en(&self, e: &Estado, x: f64) -> Option<(usize, bool)> {
        e.acordes.borrow().iter().enumerate().rev().find(|(_, a)| x >= self.x_de(a.inicio) && x <= self.x_de(a.fin)).map(|(i, a)| (i, self.x_de(a.fin) - x <= 6.0))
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
        if derecho {
            let s = self.seg_de(x).max(0.0);
            self.as_mut().rust_mut().menu_s = s;
        }
        // ── Regla ──
        if y < regla {
            if x < cab {
                return;
            }
            let s = self.seg_de(x).max(0.0);
            // Clic derecho en los compases: el menú de la regla (loop, cursor, marcador).
            if derecho && y < COMPASES {
                self.as_mut().abrir_menu("regla", Objetivo::Fondo, "");
                return;
            }
            if y >= COMPASES + MARCAS {
                let en = estado::con(|e| self.acorde_en(e, x));
                // Clic derecho donde no hay acorde: la ventana de acordes, con el cursor ahí (lo que
                // se elija se pone en ese lugar).
                if en.is_none() && derecho {
                    estado::con(|e| {
                        Self::llevar_cursor(e, s);
                        e.tocar();
                    });
                    self.as_mut().abrir_menu("acordes-ventana", Objetivo::Fondo, "");
                    return;
                }
                let Some((i, borde)) = en else { return };
                let (nombre, inicio, fin) = estado::con(|e| e.acordes.borrow().get(i).map(|a| (a.nombre.clone(), a.inicio, a.fin)).unwrap_or_default());
                if derecho {
                    self.as_mut().abrir_menu("acorde", Objetivo::Acorde(i), &nombre);
                } else {
                    estado::con(|e| {
                        e.tocar_acorde(&nombre);
                        e.paso(false);
                    });
                    self.as_mut().rust_mut().arrastre = Some(Arrastre::Acorde { i, agarre: s - inicio, borde, inicio, fin });
                }
                return;
            }
            if y >= COMPASES {
                let (marca, t, nombre) = estado::con(|e| {
                    let i = self.marca_en(e, x);
                    let m = i.and_then(|i| e.marcadores.borrow().get(i).cloned());
                    (i, m.as_ref().map(|m| m.0), m.map(|m| m.1).unwrap_or_default())
                });
                match (marca, t, derecho) {
                    (Some(i), Some(_), true) => self.as_mut().abrir_menu("marca", Objetivo::Marca(i), &nombre),
                    (None, _, true) => self.as_mut().abrir_menu("regla", Objetivo::Fondo, ""),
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
        // ── Carriles de tomas: clic usa esa parte, arrastrar marca un rango, la cuchilla corta, la
        // goma borra; clic derecho, su menú ──
        if let Some((k, t, _, _)) = estado::con(|e| self.toma_en(e, y)) {
            if derecho || x < cab {
                if derecho {
                    self.as_mut().abrir_menu("toma", Objetivo::Toma(k, t), "");
                }
                return;
            }
            let s = self.seg_de(x);
            match herramienta {
                1 => estado::con(|e| self.cortar_toma(e, k, t, self.ajustar(e, s, mods))),
                2 => estado::con(|e| Self::borrar_parte(e, k, t, s)),
                // Al soltar sin mover, la usa (`soltar`).
                _ => self.as_mut().rust_mut().arrastre = Some(Arrastre::Rango { s0: s, k0: k, toma: Some(t), movido: false }),
            }
            return;
        }
        // ── El borde entre las cabeceras y los carriles: arrastrar cambia el ancho ──
        if (x - cab).abs() <= 4.0 {
            self.as_mut().rust_mut().arrastre = Some(Arrastre::Ancho);
            return;
        }
        // ── Cabeceras ──
        if x < cab {
            // Paneo de la cabecera ancha.
            if cab >= 270.0
                && let Some((k, y0, h)) = estado::con(|e| self.pista_en(e, y))
                && h >= 46.0
            {
                let l = Cab::de(y0, h, cab);
                if (y - l.botones_y).abs() <= 7.0 && x >= cab - 122.0 && x <= cab - 62.0 {
                    let pan0 = estado::con(|e| {
                        e.paso(false);
                        e.pistas.borrow().get(k).map_or(0.0, |p| p.params.pan.get())
                    });
                    self.as_mut().rust_mut().arrastre = Some(Arrastre::Paneo { k, pan0, x0: x });
                    return;
                }
            }
            let r = estado::con(|e| -> Option<(Option<Arrastre>, Option<usize>)> {
                let (k, y0, h) = self.pista_en(e, y)?;
                if derecho {
                    e.elegida.set(Some(k));
                    e.tocar();
                    return Some((None, Some(k)));
                }
                let l = Cab::de(y0, h, cab);
                // La etiqueta del instrumento: abrirlo.
                let (cx, cw) = chip_instrumento(cab);
                if mods & (CTRL | MAYUS) == 0 && h >= 46.0 && x >= cx && x <= cx + cw && (y - l.nombre_y).abs() <= 9.0 && instrumento_txt(&e.pistas.borrow()[k]).is_some() {
                    e.elegida.set(Some(k));
                    e.tocar();
                    return Some((None, Some(usize::MAX / 8 + k)));
                }
                // El ícono de la pista: elegir otro.
                if mods & (CTRL | MAYUS) == 0 && x >= 8.0 && x <= 30.0 && (y - l.nombre_y).abs() <= 10.0 {
                    e.elegida.set(Some(k));
                    return Some((None, Some(usize::MAX / 4 + k)));
                }
                // El botón de las tomas.
                let tx = l.boton_x(BOTONES.len()) - R_BOTON + 2.0;
                if h >= 52.0 && !e.pistas.borrow()[k].tomas.is_empty() && !es_instrumento(&e.pistas.borrow()[k]) && x >= tx && x <= tx + TOMAS_ANCHO && (y - l.botones_y).abs() <= 9.0 {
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
                // Al elegir varias pistas quedan elegidas también sus regiones: arrastrar una las
                // mueve todas.
                let con_regiones = |pistas: &mut [nucleo::pista::Pista]| {
                    for p in pistas {
                        for c in p.clips.iter_mut() {
                            c.selected = p.marcada;
                        }
                    }
                };
                if mods & MAYUS != 0 {
                    // Mayús: todas desde la elegida hasta esta.
                    let desde = e.elegida.get().unwrap_or(k);
                    let (a, b) = (desde.min(k), desde.max(k));
                    for (i, p) in e.pistas.borrow_mut().iter_mut().enumerate() {
                        p.marcada = (a..=b).contains(&i);
                    }
                    con_regiones(&mut e.pistas.borrow_mut());
                    if e.elegida.get().is_none() {
                        e.elegida.set(Some(k));
                    }
                    e.tocar();
                    return Some((None, None));
                } else if mods & CTRL != 0 {
                    let mut pistas = e.pistas.borrow_mut();
                    // La primera vez, también la que estaba elegida.
                    if !pistas.iter().any(|p| p.marcada)
                        && let Some(el) = e.elegida.get().filter(|&el| el != k && el < pistas.len())
                    {
                        pistas[el].marcada = true;
                    }
                    pistas[k].marcada = !pistas[k].marcada;
                    con_regiones(&mut pistas);
                } else if !e.pistas.borrow()[k].marcada {
                    let mut pistas = e.pistas.borrow_mut();
                    if pistas.iter().any(|p| p.marcada) {
                        nucleo::seleccion::soltar_todo(&mut pistas);
                    }
                }
                e.elegida.set(Some(k));
                e.tocar();
                Some((Some(Arrastre::Reordenar { k, y0: y, destino: None }), None))
            });
            match r {
                Some((arr, menu)) => {
                    self.as_mut().rust_mut().arrastre = arr;
                    if let Some(k) = menu.filter(|m| *m >= usize::MAX / 8 && *m < usize::MAX / 4).map(|m| m - usize::MAX / 8) {
                        self.as_mut().abrir_menu("instrumento", Objetivo::Pista(k), "");
                    } else if let Some(k) = menu.filter(|m| *m >= usize::MAX / 4 && *m < usize::MAX / 2).map(|m| m - usize::MAX / 4) {
                        self.as_mut().abrir_menu("icono", Objetivo::Pista(k), "");
                    } else if let Some(g) = menu.filter(|m| *m > usize::MAX / 2).map(|m| usize::MAX - m) {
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
                if derecho {
                    return Hecho::Menu("fondo", Objetivo::Fondo);
                }
                e.rango.set(None);
                return if herramienta == 0 { self.recuadro(e, s, y, mods) } else { Hecho::Nada };
            };
            e.elegida.set(Some(k));
            if !derecho {
                e.rango.set(None);
            }
            // Automatización visible: la fila edita la curva (no las regiones).
            if e.pistas.borrow()[k].auto_visible
                && let Some((_, y0, h)) = self.pista_en(e, y)
            {
                if y < y0 + 17.0 && x < cab + 160.0 {
                    return Hecho::Menu("auto", Objetivo::Auto(k));
                }
                // (Con la herramienta Rango, arrastrar elige un rango también acá.)
                if herramienta == 3 && !derecho {
                    return Hecho::Arrastre(Arrastre::Rango { s0: s, k0: k, toma: None, movido: false });
                }
                let param = e.pistas.borrow()[k].auto_param;
                let t = (s.max(0.0) * sr) as u64;
                let v = valor_auto(param, y, y0, h);
                // Los tramos: el tirador del medio los dobla y el clic derecho elige su forma.
                let en_punto = e.pistas.borrow()[k].puntos_auto(param).iter().any(|&(f, val)| (self.x_de(f as f64 / sr) - x).abs() <= 6.0 && (y_auto(param, val, y0, h) - y).abs() <= 6.0);
                if !en_punto && herramienta != 2 {
                    let pistas = e.pistas.borrow();
                    let n = pistas[k].puntos_auto(param).len();
                    if derecho {
                        let i = pistas[k].puntos_auto(param).partition_point(|p| p.0 <= t);
                        drop(pistas);
                        return if i > 0 && i < n { Hecho::Menu("tramo", Objetivo::Tramo(k, i - 1)) } else { Hecho::Nada };
                    }
                    let i = (0..n).find(|&i| self.tirador_auto(&pistas[k], i, y0, h, sr).is_some_and(|q| (x - q.0).hypot(y - q.1) <= 7.0));
                    drop(pistas);
                    if let Some(i) = i {
                        e.paso(false);
                        return Hecho::Arrastre(Arrastre::AutoCurva { k, i, y0, h });
                    }
                }
                let cerca = e.pistas.borrow()[k].puntos_auto(param).iter().position(|&(f, val)| (self.x_de(f as f64 / sr) - x).abs() <= 6.0 && (y_auto(param, val, y0, h) - y).abs() <= 6.0);
                e.paso(false);
                let mut pistas = e.pistas.borrow_mut();
                let puntos = pistas[k].puntos_auto_mut(param);
                if derecho || herramienta == 2 {
                    if let Some(i) = cerca {
                        let f = puntos.remove(i).0;
                        pistas[k].curvas_auto_mut(param).retain(|c| c.0 != f);
                    }
                    drop(pistas);
                    e.cambios.set(true);
                    e.reconstruir();
                    return Hecho::Nada;
                }
                let i = cerca.unwrap_or_else(|| {
                    let mut t = t;
                    while puntos.iter().any(|q| q.0 == t) {
                        t += 1;
                    }
                    puntos.push((t, v));
                    puntos.sort_by_key(|q| q.0);
                    puntos.iter().position(|&q| q == (t, v)).unwrap_or(0)
                });
                drop(pistas);
                e.cambios.set(true);
                e.tocar();
                return Hecho::Arrastre(Arrastre::Auto { k, i, y0, h });
            }
            // Con Alt (copiar) o el clic derecho, la herramienta Rango es como el puntero.
            let en = self.region_en(e, x, y).map(|(k, j, m)| (k, j, if m == Modo::Rango && (derecho || mods & ALT != 0) { Modo::Mover } else { m }));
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
                    nucleo::tomas::borrar_region(&mut e.pistas.borrow_mut()[k], j);
                    e.cambios.set(true);
                    e.reconstruir();
                    e.avisar("Región borrada");
                }
                return Hecho::Nada;
            }
            // Alt+arrastrar copia: el paso para deshacer va antes de poner la copia.
            if mods & ALT != 0 && !derecho && matches!(en, Some((_, _, Modo::Mover))) {
                e.paso(false);
            }
            // En la barra del título (sin contar los tiradores de los fundidos).
            let en_titulo = self.pista_en(e, y).is_some_and(|(_, fy, h)| h - 4.0 >= 40.0 && y < fy + 2.0 + TITULO - 6.0);
            let mut pistas = e.pistas.borrow_mut();
            let ya_elegida = en.is_some_and(|(k, j, _)| pistas[k].clips[j].selected);
            // Con Ctrl, el clic elige aunque caiga sobre un tirador; con Mayús, también sobre la línea
            // de ganancia de una región sin elegir (en una elegida, Mayús la mueve fino).
            let en = en.map(|(k, j, m)| {
                let elige = m != Modo::Rango && !derecho && (mods & CTRL != 0 || (mods & MAYUS != 0 && m == Modo::Ganancia && !ya_elegida));
                (k, j, if elige { Modo::Mover } else { m })
            });
            // Una región ya elegida se puede arrastrar sin perder las otras.
            let conserva = ya_elegida && (derecho || matches!(en, Some((_, _, Modo::Mover))));
            if mods & (CTRL | MAYUS) == 0 && !conserva {
                nucleo::seleccion::soltar_todo(&mut pistas);
            }
            // Mayús+clic: todas las que hay entre la última elegida y esta.
            if let Some((k, j, Modo::Mover)) = en
                && mods & MAYUS != 0
                && mods & CTRL == 0
                && !derecho
                && !ya_elegida
            {
                let desde = e.region.get().filter(|&(a, b)| pistas.get(a).and_then(|p| p.clips.get(b)).is_some_and(|c| c.selected));
                let desde = desde.or_else(|| pistas.iter().enumerate().find_map(|(a, p)| p.clips.iter().position(|c| c.selected).map(|b| (a, b))));
                if let Some((a, b)) = desde {
                    let (de, hasta) = (&pistas[a].clips[b], &pistas[k].clips[j]);
                    let (t0, t1) = (de.start.min(hasta.start), de.end().max(hasta.end()));
                    let (filas, _) = nucleo::pista::disposicion(&pistas, &e.carpetas.borrow());
                    let entre: Vec<usize> = (a.min(k)..=a.max(k)).filter(|&i| filas[i].1 > 0.0).collect();
                    // (Un frame menos de cada lado: las que solo se tocan en el borde no cuentan.)
                    nucleo::seleccion::elegir(&mut pistas, &entre, t0 + 1, t1.saturating_sub(1), &[(a, b), (k, j)]);
                    drop(pistas);
                    e.region.set(Some((a, b)));
                    e.tocar();
                    let grupo = nucleo::seleccion::agarrar(&e.pistas.borrow(), (k, j));
                    return Hecho::Arrastre(Arrastre::Mover { grupo, s0: s, y0: y, k0: k, movida: false, sola: false });
                }
            }
            if let Some((k, j, Modo::Cruzado)) = en
                && !derecho
            {
                let c = pistas[k].clips[j].clone();
                let jd = pistas[k].clips.iter().position(|o| o.start > c.start && (o.start as i64 - (c.start + c.len) as i64).abs() <= (2.0 / self.zoom * sr) as i64 + 1);
                if let Some(jd) = jd {
                    let od = pistas[k].clips[jd].clone();
                    return Hecho::Arrastre(Arrastre::Cruzado { k, j, jd, o: c, od, x0: x });
                }
            }
            // Alt+arrastrar: una copia queda donde estaba y se arrastra la otra (como en Ableton Live).
            let mut copias = vec![];
            if let Some((k, j, Modo::Mover)) = en
                && mods & ALT != 0
                && !derecho
            {
                for m in nucleo::seleccion::agarrar(&pistas, (k, j)) {
                    let c = engine::Clip { selected: false, ..pistas[m.k].clips[m.j].clone() };
                    pistas[m.k].clips.push(c);
                    copias.push((m.k, pistas[m.k].clips.len() - 1));
                }
            }
            let r = match en {
                Some((k, j, modo)) => {
                    let c = &mut pistas[k].clips[j];
                    c.selected = if mods & CTRL != 0 { !c.selected } else { true };
                    e.region.set(Some((k, j)));
                    if derecho {
                        // Sobre un fundido, su menú; en el resto, el de la región.
                        let (fi, fo) = (c.fade_in as f64 / sr * self.zoom, c.fade_out as f64 / sr * self.zoom);
                        let (x0, x1) = (self.x_de(c.start as f64 / sr), self.x_de((c.start + c.len) as f64 / sr));
                        let en_volumen = matches!(modo, Modo::Punto(_) | Modo::CurvaVolumen(_) | Modo::Ganancia);
                        let cual = match modo {
                            Modo::FundidoEntrada | Modo::CurvaEntrada => "fundido-entrada",
                            Modo::FundidoSalida | Modo::CurvaSalida => "fundido-salida",
                            _ if en_volumen => "volumen",
                            _ if en_titulo => "region",
                            _ if fi > 6.0 && x <= x0 + fi => "fundido-entrada",
                            _ if fo > 6.0 && x >= x1 - fo => "fundido-salida",
                            _ => "region",
                        };
                        Hecho::Menu(cual, Objetivo::Region(k, j))
                    } else if modo == Modo::Mover {
                        // (Ctrl+clic en una elegida la saca: no hay nada que arrastrar.)
                        if c.selected {
                            let grupo = nucleo::seleccion::agarrar(&pistas, (k, j));
                            Hecho::Arrastre(Arrastre::Mover { grupo, s0: s, y0: y, k0: k, movida: false, sola: mods & (CTRL | MAYUS) == 0 })
                        } else {
                            Hecho::Nada
                        }
                    } else if modo == Modo::Rango {
                        Hecho::Arrastre(Arrastre::Rango { s0: s, k0: k, toma: None, movido: false })
                    } else { Hecho::Arrastre(Arrastre::Region { k, j, modo, original: c.clone(), s0: s, y0: y, movida: false }) }
                }
                None if derecho => Hecho::Menu("fondo", Objetivo::Fondo),
                None if herramienta == 0 => {
                    drop(pistas);
                    return self.recuadro(e, s, y, mods);
                }
                None if herramienta == 3 => Hecho::Arrastre(Arrastre::Rango { s0: s, k0: k, toma: None, movido: false }),
                None => Hecho::Nada,
            };
            drop(pistas);
            *self.rust().copia_alt.borrow_mut() = copias;
            // Con la canción parada, el cursor va adonde se hace clic (sonando, no se mueve).
            if !reproduciendo && !derecho && matches!(r, Hecho::Nada | Hecho::Arrastre(Arrastre::Mover { sola: true, .. } | Arrastre::Rango { .. })) {
                Self::llevar_cursor(e, self.ajustar(e, s, mods));
            }
            e.tocar();
            r
        });
        match hecho {
            Hecho::Nada => {}
            // (Mover guarda el paso para deshacer recién cuando algo se mueve.)
            Hecho::Arrastre(a @ (Arrastre::Mover { .. } | Arrastre::Recuadro { .. } | Arrastre::Auto { .. } | Arrastre::AutoCurva { .. } | Arrastre::Rango { .. })) => self.as_mut().rust_mut().arrastre = Some(a),
            Hecho::Arrastre(a) => {
                estado::con(|e| e.paso(false));
                self.as_mut().rust_mut().arrastre = Some(a);
            }
            Hecho::Menu("auto", Objetivo::Auto(k)) => {
                let lista = estado::con(|e| Self::lista_auto(e, k));
                self.as_mut().abrir_menu("auto", Objetivo::Auto(k), &lista);
            }
            Hecho::Menu(cual, obj) => {
                // El menú de una región sabe si es MIDI (para «Convertir MIDI a audio»).
                let t = match obj {
                    Objetivo::Region(k, j) => estado::con(|e| e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).map_or("", |c| if c.notes().is_some() { "midi" } else { "audio" })),
                    _ => "",
                };
                self.as_mut().abrir_menu(cual, obj, t)
            }
        }
    }

    /// Qué se puede automatizar en la pista `k`, una opción por línea: «valor\tnombre». Las que
    /// empiezan con «-» son títulos (el nombre de cada efecto).
    fn lista_auto(e: &Estado, k: usize) -> String {
        let pistas = e.pistas.borrow();
        let Some(p) = pistas.get(k) else { return String::new() };
        let mut v = vec!["0\tVolumen".to_string(), "1\tPaneo".to_string()];
        for (i, a) in p.fx_auto.iter().enumerate() {
            v.push(format!("{}\t{} · {} puntos", i + 2, p.nombre_auto((i + 2) as u8), a.puntos.len()));
        }
        for (f, fx) in p.fx.iter().enumerate() {
            v.push(format!("-\t{}", fx.nombre()));
            for (i, d) in fx.defs().iter().enumerate().take(24) {
                v.push(format!("fx:{f}:{i}\t{}", d.0));
            }
        }
        v.join("\n")
    }

    /// Empieza un recuadro en (`s`, `y`): con Ctrl o Mayús suma a lo que ya estaba elegido.
    fn recuadro(&self, e: &Estado, s: f64, y: f64, mods: i32) -> Hecho {
        let mut pistas = e.pistas.borrow_mut();
        let antes = if mods & (CTRL | MAYUS) != 0 {
            pistas.iter().enumerate().flat_map(|(k, p)| p.clips.iter().enumerate().filter(|(_, c)| c.selected).map(move |(j, _)| (k, j))).collect()
        } else {
            nucleo::seleccion::soltar_todo(&mut pistas);
            vec![]
        };
        drop(pistas);
        e.tocar();
        let yc = y - self.regla + self.despl;
        Hecho::Arrastre(Arrastre::Recuadro { s0: s, y0: yc, s1: s, y1: yc, antes, movido: false })
    }

    fn deslizar(mut self: Pin<&mut Self>, x: f64, y: f64) {
        if !matches!(self.rust().arrastre, Some(Arrastre::Mover { movida: true, .. } | Arrastre::Recuadro { movido: true, .. })) {
            return;
        }
        // Más rápido cuanto más afuera.
        let paso = |fuera: f64| if fuera > 0.0 { 4.0 + (fuera / 3.0).min(26.0) } else { 0.0 };
        let (w, h) = (self.width(), self.height());
        let dx = paso(x - (w - 12.0)) - paso(self.cabecera - x);
        let dy = paso(y - (h - 12.0)) - paso(self.regla - y);
        let desde = (*self.desde() + dx / *self.zoom()).max(0.0);
        let tope = (*self.alto_total() - (h - self.regla) + 40.0).max(0.0);
        let despl = (*self.despl() + dy).min(tope.max(*self.despl())).max(0.0);
        if desde == *self.desde() && despl == *self.despl() {
            return;
        }
        self.as_mut().set_desde(desde);
        self.as_mut().set_despl(despl);
        let mods = self.rust().mods;
        self.as_mut().arrastrar(x, y, mods);
        self.as_mut().redibujar();
    }

    fn arrastrar(mut self: Pin<&mut Self>, x: f64, y: f64, mods: i32) {
        self.as_mut().rust_mut().mods = mods;
        let Some(a) = self.rust().arrastre.clone() else {
            return;
        };
        match a {
            Arrastre::Mover { mut grupo, s0, y0, k0, movida, sola } => {
                let ds = self.seg_de(x) - s0;
                // Un clic con el pulso un poco corrido no mueve nada.
                if !movida && (ds * self.zoom).abs() < 3.0 && (y - y0).abs() < 4.0 {
                    return;
                }
                let sobre = estado::con(|e| {
                    // (Con Alt, el paso se guardó antes de poner las copias.)
                    if !movida && self.rust().copia_alt.borrow().is_empty() {
                        e.paso(false);
                    }
                    let k = self.pista_en(e, y).map(|v| v.0);
                    let sr = e.sr() as f64;
                    let mut pistas = e.pistas.borrow_mut();
                    let (filas, _) = nucleo::pista::disposicion(&pistas, &e.carpetas.borrow());
                    let visibles: Vec<usize> = (0..pistas.len()).filter(|&i| filas[i].1 > 0.0).collect();
                    let lugar = |k: usize| visibles.iter().position(|&v| v == k).map(|p| p as i64);
                    let baja = k.and_then(lugar).zip(lugar(k0)).map(|(a, b)| a - b);
                    // La agarrada va a la rejilla; las demás guardan su distancia.
                    let inicio = grupo[0].inicio as f64;
                    // (Solo hacia arriba o abajo: el tiempo no cambia, aunque no esté en la rejilla.)
                    let quieta = (ds * self.zoom).abs() < 6.0;
                    let delta = if quieta { 0 } else { (self.ajustar(e, (inicio / sr + ds).max(0.0), mods) * sr - inicio).round() as i64 };
                    nucleo::seleccion::mover(&mut pistas, &mut grupo, delta, |k| {
                        let d = baja?;
                        if d == 0 { Some(k) } else { visibles.get(usize::try_from(lugar(k)? + d).ok()?).copied() }
                    });
                    drop(pistas);
                    let primera = (grupo[0].k, grupo[0].j);
                    e.elegida.set(Some(primera.0));
                    e.region.set(Some(primera));
                    e.cambio();
                    primera
                });
                self.as_mut().rust_mut().sobre = Some(sobre);
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Mover { grupo, s0, y0, k0, movida: true, sola });
            }
            Arrastre::Recuadro { s0, y0, antes, movido, .. } => {
                let (s1, y1) = (self.seg_de(x.max(self.cabecera)).max(0.0), y.max(self.regla) - self.regla + self.despl);
                if !movido && ((s1 - s0) * self.zoom).abs() < 4.0 && (y1 - y0).abs() < 4.0 {
                    return;
                }
                estado::con(|e| {
                    let sr = e.sr() as f64;
                    let mut pistas = e.pistas.borrow_mut();
                    let (filas, _) = nucleo::pista::disposicion(&pistas, &e.carpetas.borrow());
                    let (ya, yb) = (y0.min(y1), y0.max(y1));
                    let tocadas: Vec<usize> = (0..pistas.len()).filter(|&i| filas[i].1 > 0.0 && filas[i].0 < yb && filas[i].0 + filas[i].1 > ya).collect();
                    nucleo::seleccion::elegir(&mut pistas, &tocadas, (s0.min(s1).max(0.0) * sr) as u64, (s0.max(s1).max(0.0) * sr) as u64, &antes);
                    drop(pistas);
                    e.tocar();
                });
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Recuadro { s0, y0, s1, y1, antes, movido: true });
                self.as_mut().redibujar();
            }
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
                    let param = p.auto_param;
                    let puntos = p.puntos_auto_mut(param);
                    let Some(&(viejo, _)) = puntos.get(i) else { return i };
                    let mut t = (self.ajustar(e, s, mods) * sr) as u64;
                    while puntos.iter().enumerate().any(|(n, q)| n != i && q.0 == t) {
                        t += 1;
                    }
                    let nuevo = (t, valor_auto(param, y, y0, h));
                    puntos[i] = nuevo;
                    puntos.sort_by_key(|q| q.0);
                    let j = puntos.iter().position(|&q| q == nuevo).unwrap_or(i);
                    engine::curvas::llevar_curva(p.curvas_auto_mut(param), viejo, t);
                    drop(pistas);
                    e.cambio();
                    j
                });
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Auto { k, i: i_nuevo, y0, h });
            }
            Arrastre::AutoCurva { k, i, y0, h } => {
                estado::con(|e| {
                    let mut pistas = e.pistas.borrow_mut();
                    let Some(p) = pistas.get_mut(k) else { return };
                    let param = p.auto_param;
                    let puntos = p.puntos_auto(param);
                    let (Some(&a), Some(&b)) = (puntos.get(i), puntos.get(i + 1)) else { return };
                    let (ya, yb) = (y_auto(param, a.1, y0, h), y_auto(param, b.1, y0, h));
                    if (yb - ya).abs() > 1.0 {
                        let k = engine::curvas::curva_de(p.curvas_auto(param), a.0).con_medio(((y - ya) / (yb - ya)) as f32);
                        engine::curvas::poner_curva(p.curvas_auto_mut(param), a.0, k);
                    }
                    drop(pistas);
                    e.cambio();
                });
            }
            Arrastre::Rango { s0, k0, toma, movido } => {
                let s = self.seg_de(x.max(self.cabecera)).max(0.0);
                if !movido && ((s - s0) * self.zoom).abs() < 4.0 {
                    return;
                }
                estado::con(|e| {
                    let k1 = if toma.is_some() { k0 } else { self.pista_en(e, y).map_or(k0, |v| v.0) };
                    e.rango_toma.set(toma);
                    let (a, b) = (self.ajustar(e, s0.min(s), mods), self.ajustar(e, s0.max(s), mods));
                    e.rango.set((b > a).then_some((a, b, k0.min(k1), k0.max(k1))));
                    e.tocar();
                });
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Rango { s0, k0, toma, movido: true });
            }
            Arrastre::Cruzado { k, j, jd, ref o, ref od, x0 } => {
                estado::con(|e| {
                    let sr = e.sr() as f64;
                    let union = o.start + o.len;
                    let mitad = ((x - x0).abs() / self.zoom * sr) as u64;
                    let resto_izq = match &o.src {
                        engine::Source::Audio(b) => (b.frames.len() as u64).saturating_sub(o.offset + o.len),
                        _ => 0,
                    };
                    let (ma, mb) = (mitad.min(resto_izq).min(od.len / 2), mitad.min(od.offset).min(o.len / 2));
                    let mut pistas = e.pistas.borrow_mut();
                    if let Some(c) = pistas.get_mut(k).and_then(|p| p.clips.get_mut(j)) {
                        c.len = o.len + ma;
                        c.fade_out = ma + mb;
                    }
                    if let Some(c) = pistas.get_mut(k).and_then(|p| p.clips.get_mut(jd)) {
                        c.start = union - mb;
                        c.offset = od.offset - mb;
                        c.len = od.len + mb;
                        c.fade_in = ma + mb;
                    }
                    drop(pistas);
                    e.cambio();
                });
            }
            Arrastre::Acorde { i, agarre, borde, inicio, fin } => {
                let s = self.seg_de(x);
                estado::con(|e| {
                    let mut acordes = e.acordes.borrow_mut();
                    let Some(a) = acordes.get_mut(i) else { return };
                    if borde {
                        a.fin = self.ajustar(e, s, mods).max(inicio + 0.05);
                    } else {
                        let nuevo = self.ajustar(e, s - agarre, mods).max(0.0);
                        a.inicio = nuevo;
                        a.fin = nuevo + (fin - inicio);
                    }
                    drop(acordes);
                    e.cambio();
                });
            }
            Arrastre::Ancho => {
                let c = x.clamp(170.0, 460.0);
                self.as_mut().set_cabecera(c);
                self.as_mut().redibujar();
            }
            Arrastre::Paneo { k, pan0, x0 } => {
                let fino = if mods & MAYUS != 0 { 0.2 } else { 1.0 };
                let pan = (pan0 as f64 + (x - x0) / 52.0 * 2.0 * fino).clamp(-1.0, 1.0) as f32;
                estado::con(|e| {
                    if let Some(p) = e.pistas.borrow().get(k) {
                        p.params.pan.set(pan);
                    }
                    e.cambio();
                });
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
            Arrastre::Region { k, j, modo, original: o, s0, y0, movida } => {
                let ds = self.seg_de(x) - s0;
                // La fila donde empezó el arrastre: el lugar de la región en ella (y, alto).
                let (ry, rh) = estado::con(|e| self.pista_en(e, y0)).map_or((0.0, 40.0), |(_, fy, h)| (fy + 2.0, h - 4.0));
                let (cambiada, estirado) = estado::con(|e| {
                    let sr = e.sr() as f64;
                    let min = (0.01 * sr) as u64;
                    let mut pistas = e.pistas.borrow_mut();
                    let mut estirado = None;
                    let Some(c) = pistas.get_mut(k).and_then(|p| p.clips.get_mut(j)) else { return (false, None) };
                    match modo {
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
                        Modo::Mover | Modo::Cruzado | Modo::Rango => {}
                        Modo::CurvaEntrada | Modo::CurvaSalida => {
                            let (arriba, abajo) = (y_fundido(ry, rh, 1.0), y_fundido(ry, rh, 0.0));
                            let v = ((abajo - y) / (abajo - arriba).max(1.0)) as f32;
                            if modo == Modo::CurvaEntrada {
                                c.curva_in = o.curva_in.con_medio(v);
                            } else {
                                c.curva_out = o.curva_out.con_medio(v);
                            }
                        }
                        Modo::Punto(i) => {
                            // Siempre desde como estaba al empezar: el punto sigue al mouse.
                            (c.ganancia, c.ganancia_curvas) = (o.ganancia.clone(), o.ganancia_curvas.clone());
                            let base = if o.gain <= 0.0 { 0.0 } else { 20.0 * (o.gain as f64).log10() };
                            let f = o.offset as f64 + (self.ajustar(e, s0 + ds, mods) * sr - o.start as f64);
                            nucleo::fundidos::mover_punto(c, i, f.max(0.0) as u64, (db_ganancia(ry, rh, y) - base) as f32);
                        }
                        Modo::CurvaVolumen(i) => {
                            if let Some((a, b)) = o.ganancia.as_deref().and_then(|v| Some((v.get(i)?.1, v.get(i + 1)?.1))) {
                                let (ya, yb) = (y_volumen(ry, rh, o.gain, a), y_volumen(ry, rh, o.gain, b));
                                if (yb - ya).abs() > 1.0 {
                                    let k = nucleo::fundidos::curva_tramo(&o, i).con_medio(((y - ya) / (yb - ya)) as f32);
                                    nucleo::fundidos::poner_curva_tramo(c, i, k);
                                }
                            }
                        }
                        Modo::Estirar => {
                            let fin = (self.ajustar(e, (o.start + o.len) as f64 / sr + ds, mods) * sr).round() as i64;
                            let piso = (o.len / 10).max(min) as i64;
                            estirado = Some((fin - o.start as i64).min(((o.len * 4) as i64).max(piso)).max(piso) as u64);
                        }
                    }
                    let movida = c.start != o.start || c.len != o.len || c.offset != o.offset || c.fade_in != o.fade_in || c.fade_out != o.fade_out || c.gain != o.gain || estirado.is_some() || matches!(modo, Modo::CurvaEntrada | Modo::CurvaSalida | Modo::Punto(_) | Modo::CurvaVolumen(_));
                    drop(pistas);
                    e.cambio();
                    (movida, estirado)
                });
                let movida = movida || cambiada;
                self.as_mut().rust_mut().estirado = estirado;
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Region { k, j, modo, original: o, s0, y0, movida });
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
        // Alt+arrastrar sin mover: la copia sobra.
        let copias = self.rust().copia_alt.take();
        if !copias.is_empty() {
            let movida = matches!(a, Some(Arrastre::Mover { movida: true, .. }));
            estado::con(|e| {
                if movida {
                    e.avisar(if copias.len() == 1 { "Región copiada (Alt+arrastrar)".to_string() } else { format!("{} regiones copiadas (Alt+arrastrar)", copias.len()) });
                } else {
                    // (De la última a la primera: están al final de cada pista.)
                    for &(k, j) in copias.iter().rev() {
                        if let Some(p) = e.pistas.borrow_mut().get_mut(k).filter(|p| j < p.clips.len()) {
                            p.clips.remove(j);
                        }
                    }
                }
            });
        }
        estado::con(|e| match a {
            Some(Arrastre::Regla { s0, movido: false }) => {
                Self::llevar_cursor(e, s0);
                e.tocar();
            }
            // Clic en una de varias elegidas, sin arrastrar: queda solo esa.
            Some(Arrastre::Mover { grupo, movida: false, sola: true, .. }) => {
                let mut pistas = e.pistas.borrow_mut();
                nucleo::seleccion::soltar_todo(&mut pistas);
                if let Some(c) = pistas.get_mut(grupo[0].k).and_then(|p| p.clips.get_mut(grupo[0].j)) {
                    c.selected = true;
                }
                drop(pistas);
                e.tocar();
            }
            // Clic en un lugar vacío: el cursor va ahí (sonando, no se mueve).
            Some(Arrastre::Recuadro { s0, movido: false, .. }) => {
                if e.motor.as_ref().is_some_and(|m| !m.playing.load(Relaxed)) {
                    Self::llevar_cursor(e, self.ajustar(e, s0, 0));
                }
                e.tocar();
            }
            Some(Arrastre::Recuadro { .. }) => Self::contar_elegidas(e),
            // Clic en una toma, sin arrastrar: se usa esa parte.
            Some(Arrastre::Rango { s0, k0, toma: Some(t), movido: false }) => Self::usar_parte(e, k0, t, s0),
            Some(Arrastre::Region { k, j, modo: Modo::Estirar, original, .. }) => {
                if let Some(nuevo) = estirado.filter(|&n| n != original.len) {
                    let velocidad = original.len as f64 / nuevo.max(1) as f64 * 100.0;
                    e.procesar(k, j, nucleo::edicion::Proceso::Velocidad(velocidad as f32), "estirada");
                }
                e.tocar();
            }
            Some(Arrastre::Mover { movida: true, .. } | Arrastre::Region { movida: true, .. } | Arrastre::Fader { .. } | Arrastre::Alto { .. } | Arrastre::Auto { .. } | Arrastre::AutoCurva { .. } | Arrastre::Cruzado { .. }) => e.reconstruir(),
            Some(Arrastre::Acorde { .. }) => {
                e.acordes.borrow_mut().sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
                e.tocar();
            }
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

    /// Después de elegir varias: dice cuántas y deja la primera como la del panel de abajo.
    fn contar_elegidas(e: &Estado) {
        let pistas = e.pistas.borrow();
        let n = pistas.iter().flat_map(|p| &p.clips).filter(|c| c.selected).count();
        let primera = pistas.iter().enumerate().find_map(|(k, p)| p.clips.iter().position(|c| c.selected).map(|j| (k, j)));
        drop(pistas);
        if let Some((k, j)) = primera {
            e.elegida.set(Some(k));
            e.region.set(Some((k, j)));
        }
        if n > 1 {
            e.avisar(format!("{n} regiones elegidas: arrastra una para moverlas todas"));
        }
        e.tocar();
    }

    /// La parte de la toma `t` en `s` (segundos): el rango elegido en ella, si `s` cae adentro, o el
    /// pedazo que pasa por ahí. En frames.
    fn parte_toma(e: &Estado, k: usize, t: usize, s: f64) -> Option<(u64, u64)> {
        let sr = e.sr() as f64;
        if let Some((a, b, k0, _)) = e.rango.get()
            && (k0, e.rango_toma.get()) == (k, Some(t))
            && s >= a
            && s < b
        {
            return Some(((a * sr).round() as u64, (b * sr).round() as u64));
        }
        let f = (s.max(0.0) * sr) as u64;
        e.pistas.borrow().get(k)?.tomas.get(t)?.iter().find(|c| f >= c.start && f < c.end()).map(|c| (c.start, c.end()))
    }

    /// Lleva a la pista la parte de la toma en `s`.
    fn usar_parte(e: &Estado, k: usize, t: usize, s: f64) {
        let parte = Self::parte_toma(e, k, t, s);
        if let Some((a, b)) = parte {
            e.paso(false);
            let fundido = (0.005 * e.sr() as f64) as u64;
            if nucleo::tomas::usar(&mut e.pistas.borrow_mut()[k], t, a, b, fundido) {
                e.cambios.set(true);
                e.reconstruir();
                e.avisar(format!("Usando la toma {} en esa parte", t + 1));
            }
        }
        e.rango.set(None);
        e.tocar();
    }

    /// Borra la parte de la toma en `s` (y en la pista, si es la que suena).
    fn borrar_parte(e: &Estado, k: usize, t: usize, s: f64) {
        let Some((a, b)) = Self::parte_toma(e, k, t, s) else { return };
        e.paso(false);
        if nucleo::tomas::borrar_tramo(&mut e.pistas.borrow_mut()[k], a, b, Some(t)) {
            e.cambios.set(true);
            e.reconstruir();
            e.avisar(format!("Parte de la toma {} borrada (Ctrl+Z la devuelve)", t + 1));
        }
        e.rango.set(None);
        e.tocar();
    }

    /// Corta en dos la toma en `s` (y la pista, si es la que suena).
    fn cortar_toma(&self, e: &Estado, k: usize, t: usize, s: f64) {
        e.paso(false);
        if e.cortar_en(k, (s.max(0.0) * e.sr() as f64) as u64, Some(t)) {
            e.cambios.set(true);
            e.reconstruir();
            e.avisar(format!("Toma {} cortada", t + 1));
        }
    }

    /// Doble clic sobre algo de un fundido, de la línea de volumen o de un tramo de automatización.
    fn doble_en_curva(&self, e: &Estado, k: usize, x: f64, y: f64, y0: f64, h: f64) -> bool {
        let sr = e.sr() as f64;
        if e.herramienta.get() != 0 {
            return false;
        }
        if e.pistas.borrow()[k].auto_visible {
            let mut pistas = e.pistas.borrow_mut();
            let param = pistas[k].auto_param;
            let n = pistas[k].puntos_auto(param).len();
            if let Some(i) = (0..n).find(|&i| self.tirador_auto(&pistas[k], i, y0, h, sr).is_some_and(|q| (x - q.0).hypot(y - q.1) <= 7.0)) {
                let f = pistas[k].puntos_auto(param)[i].0;
                engine::curvas::poner_curva(pistas[k].curvas_auto_mut(param), f, engine::curvas::Curva::RECTA);
                drop(pistas);
                e.cambios.set(true);
                e.reconstruir();
            }
            // El primer clic ya puso o tomó el punto: el editor de la región no se abre desde acá.
            return true;
        }
        let Some((k, j, modo)) = self.region_en(e, x, y) else { return false };
        let t = (self.seg_de(x).max(0.0) * sr) as u64;
        {
            let mut pistas = e.pistas.borrow_mut();
            let c = &mut pistas[k].clips[j];
            match modo {
                Modo::CurvaEntrada => c.curva_in.doblez = 0.0,
                Modo::CurvaSalida => c.curva_out.doblez = 0.0,
                Modo::CurvaVolumen(i) => nucleo::fundidos::poner_curva_tramo(c, i, engine::curvas::Curva::RECTA),
                Modo::Punto(i) => nucleo::fundidos::borrar_punto(c, i),
                Modo::Ganancia => {
                    nucleo::fundidos::agregar_punto(c, t);
                }
                _ => return false,
            }
        }
        e.cambios.set(true);
        e.reconstruir();
        true
    }

    /// Doble clic en la fila de marcadores: agrega uno.
    fn doble(mut self: Pin<&mut Self>, x: f64, y: f64) {
        if y >= self.regla {
            let cab = self.cabecera;
            let pista = estado::con(|e| self.pista_en(e, y));
            match pista {
                // Abajo de las pistas: agregar pistas.
                None if estado::con(|e| self.carpeta_en(e, y)).is_none() => {
                    self.as_mut().abrir_menu("agregar", Objetivo::Fondo, "");
                    return;
                }
                Some((k, y0, h)) if x < cab => {
                    let l = Cab::de(y0, h, cab);
                    // En el fader: 0 dB.
                    if l.fader_y.is_some_and(|fy| (y - fy).abs() < 9.0) {
                        estado::con(|e| {
                            e.paso(false);
                            if let Some(p) = e.pistas.borrow().get(k) {
                                p.params.gain.set(1.0);
                            }
                            e.cambio();
                        });
                        return;
                    }
                    // En el nombre: renombrar.
                    if (y - l.nombre_y).abs() < 10.0 {
                        let nombre = estado::con(|e| e.pistas.borrow().get(k).map(|p| p.nombre.clone()).unwrap_or_default());
                        self.as_mut().abrir_menu("pista-nombre", Objetivo::Pista(k), &nombre);
                        return;
                    }
                    // En el resto de la cabecera: su editor (piano roll o audio).
                    let cual = estado::con(|e| {
                        e.elegida.set(Some(k));
                        let p = &e.pistas.borrow()[k];
                        if p.clips.first().is_some() {
                            e.region.set(Some((k, 0)));
                        }
                        e.tocar();
                        if p.tipo == nucleo::pista::TipoPista::Instrumento { "editar-midi" } else { "editar-audio" }
                    });
                    self.as_mut().abrir_menu(cual, Objetivo::Pista(k), "");
                    return;
                }
                // En el tirador de una curva: vuelve a su forma sin doblar. En la línea de ganancia:
                // agrega un punto (y en un punto, lo borra).
                Some((k, y0, h)) if estado::con(|e| self.doble_en_curva(e, k, x, y, y0, h)) => {
                    self.as_mut().rust_mut().arrastre = None;
                    self.as_mut().redibujar();
                    return;
                }
                // Sobre una región: elegirla y abrir su editor.
                Some((k, _, _)) => {
                    let cual = estado::con(|e| {
                        let (rk, j, _) = self.region_en(e, x, y)?;
                        e.elegida.set(Some(rk));
                        e.region.set(Some((rk, j)));
                        e.tocar();
                        let p = &e.pistas.borrow()[rk];
                        Some(if p.tipo == nucleo::pista::TipoPista::Instrumento { "editar-midi" } else { "editar-audio" })
                    });
                    if let Some(cual) = cual {
                        self.as_mut().abrir_menu(cual, Objetivo::Pista(k), "");
                        return;
                    }
                    // En el espacio vacío de una pista de instrumento: una región MIDI nueva de un
                    // compás ahí, y se abre el piano roll.
                    let seg = self.seg_de(x).max(0.0);
                    let hecha = estado::con(|e| e.crear_region_midi(k, Some((seg * e.sr() as f64) as u64), 1).is_some());
                    if hecha {
                        self.as_mut().abrir_menu("editar-midi", Objetivo::Pista(k), "");
                        self.as_mut().redibujar();
                        return;
                    }
                }
                _ => {}
            }
        }
        // Fila de acordes: uno nuevo de un compás (y se pide su nombre).
        if y >= COMPASES + MARCAS && y < self.regla && x >= self.cabecera {
            let s = self.seg_de(x);
            let i = estado::con(|e| {
                if self.acorde_en(e, x).is_some() {
                    return None;
                }
                e.paso(false);
                let (n, d) = e.metrica.get();
                let compas = 60.0 / e.bpm.get() as f64 * 4.0 / d as f64 * n as f64;
                let inicio = ((s / compas).floor() * compas).max(0.0);
                let mut acordes = e.acordes.borrow_mut();
                acordes.push(nucleo::acordes::Acorde { inicio, fin: inicio + compas, nombre: "C".into() });
                acordes.sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
                let i = acordes.iter().position(|a| a.inicio == inicio);
                drop(acordes);
                e.cambio();
                i
            });
            if let Some(i) = i {
                self.as_mut().abrir_menu("acorde-nombre", Objetivo::Acorde(i), "C");
            }
            return;
        }
        if y >= COMPASES && y < COMPASES + MARCAS && x >= self.cabecera {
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

    fn rueda(mut self: Pin<&mut Self>, x: f64, y: f64, dx: f64, dy: f64, mods: i32) {
        // Mayús+rueda sobre una pista: su alto (y el de las marcadas, si es una de ellas).
        // (Algunos sistemas mandan Mayús+rueda como rueda horizontal.)
        let d = if dy != 0.0 { dy } else { dx };
        if mods & MAYUS != 0 && mods & CTRL == 0 && y > self.regla && d != 0.0 {
            let hecho = estado::con(|e| {
                let Some((k, _, _)) = self.pista_en(e, y) else { return false };
                let marcadas = e.marcadas();
                let cuales = if marcadas.contains(&k) { marcadas } else { vec![k] };
                let paso = if d > 0.0 { 8.0 } else { -8.0 };
                for i in cuales {
                    if let Some(p) = e.pistas.borrow_mut().get_mut(i) {
                        p.alto = (p.alto + paso).clamp(nucleo::pista::ALTO_MIN, nucleo::pista::ALTO_MAX);
                    }
                }
                e.cambio();
                true
            });
            if hecho {
                self.as_mut().redibujar();
                return;
            }
        }
        if mods & CTRL != 0 {
            let s = self.seg_de(x.max(self.cabecera));
            let zoom = (*self.zoom() * if dy > 0.0 { 1.2 } else { 1.0 / 1.2 }).clamp(1.0, 400_000.0);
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
                if y >= COMPASES + MARCAS {
                    return match self.acorde_en(e, x) {
                        Some((_, true)) => ("Arrastra para alargar el acorde".into(), HORIZONTAL, None),
                        Some(_) => ("Clic: suena · arrastra para moverlo · clic derecho: renombrar o borrar".into(), ARRASTRAR, None),
                        None => ("Doble clic: agregar un acorde · clic derecho: elegirlo viendo guitarra y piano".into(), PUNTERO, None),
                    };
                }
                return if y < COMPASES {
                    ("Clic: llevar el cursor · arrastrar: marcar el loop · clic derecho: apagar o quitar el loop y más".into(), MANO, None)
                } else if self.marca_en(e, x).is_some() {
                    ("Arrastra el marcador · clic derecho: renombrar, color o borrar".into(), ARRASTRAR, None)
                } else {
                    ("Doble clic: agregar un marcador · clic derecho: loop, cursor y marcador".into(), PUNTERO, None)
                };
            }
            if (x - cab).abs() <= 4.0 {
                return ("Arrastra para agrandar o achicar las cabeceras".into(), HORIZONTAL, None);
            }
            if x < cab {
                let Some((_, y0, h)) = self.pista_en(e, y) else { return (String::new(), PUNTERO, None) };
                let l0 = Cab::de(y0, h, cab);
                if x >= 8.0 && x <= 32.0 && (y - l0.nombre_y).abs() <= 11.0 {
                    return ("Ícono de la pista (clic para cambiarlo)".into(), MANO, None);
                }
                let (cx, cw) = chip_instrumento(cab);
                if h >= 46.0 && x >= cx && x <= cx + cw && (y - l0.nombre_y).abs() <= 9.0 && let Some(t) = instrumento_txt(&e.pistas.borrow()[self.pista_en(e, y).map_or(0, |r| r.0)]) {
                    return (format!("{t}: clic para abrirlo en una ventana"), MANO, None);
                }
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
                return ("Arrastra para reordenar · Ctrl o Mayús+clic: elegir varias pistas · clic derecho: más opciones".into(), PUNTERO, None);
            }
            match e.herramienta.get() {
                h if self.toma_en(e, y).is_some() => {
                    return match h {
                        1 => ("Cuchilla: clic para cortar la toma".into(), CRUZ, None),
                        2 => ("Goma: clic para borrar esa parte de la toma".into(), MANO, None),
                        _ => ("Clic: usar esa parte · arrastra: elegir un rango (Supr lo borra, clic adentro lo usa)".into(), TEXTO_I, None),
                    };
                }
                1 => return ("Cuchilla: clic para cortar · 1: volver al puntero para mover".into(), CRUZ, None),
                3 => return ("Rango: arrastra para elegir una parte (Supr la borra, Ctrl+X la corta, Ctrl+C la copia) · 1: volver al puntero".into(), TEXTO_I, None),
                2 => return ("Goma: clic para borrar la región".into(), MANO, self.region_en(e, x, y).map(|r| (r.0, r.1))),
                _ => {}
            }
            if let Some((k, _, _)) = self.pista_en(e, y).filter(|&(k, _, _)| e.pistas.borrow()[k].auto_visible) {
                let (_, y0, h) = self.pista_en(e, y).unwrap_or((k, 0.0, 40.0));
                let pistas = e.pistas.borrow();
                let n = pistas[k].puntos_auto(pistas[k].auto_param).len();
                let tirador = (0..n).any(|i| self.tirador_auto(&pistas[k], i, y0, h, e.sr() as f64).is_some_and(|q| (x - q.0).hypot(y - q.1) <= 7.0));
                return if tirador { ("Arrastra para doblar el tramo · doble clic: recto".into(), VERTICAL, None) } else { ("Clic: agregar o mover un punto · clic derecho: borrar el punto o elegir la forma del tramo".into(), MANO, None) };
            }
            match self.region_en(e, x, y) {
                Some((k, j, m)) => {
                    let (t, c) = match m {
                        Modo::Mover => ("Arrastra para mover · Alt: copiar · Ctrl+clic: sumar o quitar · Mayús+clic: todas hasta acá · clic derecho: más opciones", ARRASTRAR),
                        Modo::Rango => ("Arrastra: elegir un rango (Supr lo borra, Ctrl+X lo corta)", TEXTO_I),
                        Modo::Inicio | Modo::Fin => ("Arrastra para recortar", HORIZONTAL),
                        Modo::FundidoEntrada => ("Fundido de entrada · clic derecho: forma y largo", MANO),
                        Modo::FundidoSalida => ("Fundido de salida · clic derecho: forma y largo", MANO),
                        Modo::CurvaEntrada | Modo::CurvaSalida => ("Arrastra para doblar el fundido · doble clic: sin doblar · clic derecho: otras formas", VERTICAL),
                        Modo::Punto(_) => ("Punto de volumen: arrástralo · doble clic: borrarlo", MANO),
                        Modo::CurvaVolumen(_) => ("Arrastra para doblar la línea de volumen · doble clic: recta", VERTICAL),
                        Modo::Estirar => ("Estirar o encoger sin cambiar el tono", DIAGONAL),
                        Modo::Ganancia => ("Ganancia de la región (Mayús: fino) · doble clic: agregar un punto de volumen", VERTICAL),
                        Modo::Cruzado => ("Arrastra para un fundido cruzado entre las dos regiones", HORIZONTAL),
                    };
                    (t.into(), c, Some((k, j)))
                }
                None => ("Arrastra un recuadro para elegir regiones (Ctrl o Mayús: sumar) · 4: elegir un rango de tiempo".into(), PUNTERO, None),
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

    fn forma_de(&self, que: &QString) -> i32 {
        let t = |e: &Estado| (self.rust().menu_s * e.sr() as f64) as u64;
        estado::con(|e| {
            let pistas = e.pistas.borrow();
            let forma = match (self.rust().objetivo, que.to_string().as_str()) {
                (Objetivo::Region(k, j), que) => {
                    let c = pistas.get(k)?.clips.get(j)?;
                    match que {
                        "entrada" if c.fade_in > 0 => c.curva_in,
                        "salida" if c.fade_out > 0 => c.curva_out,
                        "volumen" => nucleo::fundidos::curva_tramo(c, nucleo::fundidos::tramo_en(c, t(e))?),
                        _ => return None,
                    }
                }
                (Objetivo::Tramo(k, i), "auto") => {
                    let p = pistas.get(k)?;
                    engine::curvas::curva_de(p.curvas_auto(p.auto_param), p.puntos_auto(p.auto_param).get(i)?.0)
                }
                _ => return None,
            };
            Some(forma.forma.numero() as i32)
        })
        .unwrap_or(-1)
    }

    /// Lo que se eligió en un menú (con el texto escrito o el color, si pedía uno).
    fn instrumento_elegida(&self) -> QString {
        let t = estado::con(|e| e.elegida.get().and_then(|k| e.pistas.borrow().get(k).and_then(instrumento_txt))).unwrap_or_default();
        QString::from(&t)
    }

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
            // Lo mismo en todas las regiones elegidas (la del menú siempre es una de ellas).
            let elegidas = |f: &dyn Fn(&mut engine::Clip)| {
                if let Objetivo::Region(k, j) = objetivo {
                    e.paso(false);
                    for (a, p) in e.pistas.borrow_mut().iter_mut().enumerate() {
                        for (_, c) in p.clips.iter_mut().enumerate().filter(|(b, c)| c.selected || (a, *b) == (k, j)) {
                            f(c);
                        }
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
                (Objetivo::Region(k, j), "elegir-esta") => e.region.set(Some((k, j))),
                // Para los guiones de prueba: «pista región».
                (_, "elegir-region") => {
                    let n: Vec<usize> = texto.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                    if let [k, j] = n[..] {
                        e.region.set(Some((k, j)));
                    }
                }
                (Objetivo::Region(k, j), "a-audio") => e.midi_a_audio(k, j, texto == "efectos"),
                (_, "elegir-todo") => {
                    e.rango.set(None);
                    for c in e.pistas.borrow_mut().iter_mut().flat_map(|p| p.clips.iter_mut()) {
                        c.selected = true;
                    }
                    Self::contar_elegidas(e);
                }
                (Objetivo::Region(..), "duplicar") if e.pistas.borrow().iter().flat_map(|p| &p.clips).filter(|c| c.selected).count() > 1 => {
                    e.duplicar();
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
                // Con un rango marcado bajo el clic, borra solo el rango (igual que Supr).
                (Objetivo::Region(k, _), "borrar") if e.rango.get().is_some_and(|(a, b, k0, k1)| (k0..=k1).contains(&k) && (a..b).contains(&self.rust().menu_s)) => {
                    e.borrar_rango();
                }
                (_, "cortar-rango") => {
                    if e.rango.get().is_none() {
                        e.avisar("No hay un rango: elige la herramienta Rango (4) y arrastra sobre la región");
                    } else {
                        e.avisar(if e.cortar_en_rango() { "Cortado en los bordes del rango" } else { "No hay nada para cortar en los bordes del rango" });
                    }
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
                (Objetivo::Region(..), "sin-fundidos") => elegidas(&|c| {
                    nucleo::fundidos::quitar(c, true);
                    nucleo::fundidos::quitar(c, false);
                }),
                // «forma:N», «tiempos:N» o «quitar», en todas las regiones elegidas.
                (Objetivo::Region(..), "fundido-entrada" | "fundido-salida") => {
                    let entrada = nombre == "fundido-entrada";
                    let tiempo = 60.0 / e.bpm.get().max(1.0) as f64 * e.sr() as f64;
                    match texto.split_once(':') {
                        Some(("forma", n)) => {
                            let forma = engine::curvas::Forma::de_numero(n.parse().unwrap_or(0));
                            elegidas(&|c| nucleo::fundidos::poner_forma(c, entrada, forma, tiempo as u64));
                        }
                        Some(("tiempos", n)) => {
                            let largo = n.parse::<f64>().unwrap_or(1.0) * tiempo;
                            elegidas(&|c| nucleo::fundidos::poner_largo(c, entrada, largo as u64));
                        }
                        _ => elegidas(&|c| nucleo::fundidos::quitar(c, entrada)),
                    }
                }
                (Objetivo::Region(..), "volumen") => {
                    let t = (self.rust().menu_s * e.sr() as f64) as u64;
                    let cerca = (8.0 / self.zoom * e.sr() as f64) as u64;
                    match texto.split_once(':') {
                        Some(("forma", n)) => {
                            let forma = engine::curvas::Forma::de_numero(n.parse().unwrap_or(1));
                            region(&|c| {
                                if let Some(i) = nucleo::fundidos::tramo_en(c, t) {
                                    nucleo::fundidos::poner_curva_tramo(c, i, engine::curvas::Curva::new(forma, 0.0));
                                }
                            });
                        }
                        _ if texto == "punto" => region(&|c| {
                            nucleo::fundidos::agregar_punto(c, t);
                        }),
                        _ if texto == "borrar" => region(&|c| {
                            let f = c.offset + t.saturating_sub(c.start);
                            let i = c.ganancia.as_deref().and_then(|v| v.iter().position(|p| p.0.abs_diff(f) <= cerca));
                            if let Some(i) = i {
                                nucleo::fundidos::borrar_punto(c, i);
                            }
                        }),
                        _ => elegidas(&|c| nucleo::fundidos::poner_linea(c, vec![], vec![])),
                    }
                }
                (Objetivo::Tramo(k, i), "tramo") => {
                    let forma = engine::curvas::Forma::de_numero(texto.parse().unwrap_or(1));
                    e.paso(false);
                    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                        let param = p.auto_param;
                        if let Some(f) = p.puntos_auto(param).get(i).map(|q| q.0) {
                            engine::curvas::poner_curva(p.curvas_auto_mut(param), f, engine::curvas::Curva::new(forma, 0.0));
                        }
                    }
                    e.cambios.set(true);
                    e.reconstruir();
                }
                // Fundido de toda la pista en su línea de volumen: «entrada:compases» o «salida:compases».
                (Objetivo::Pista(k), "fundido-pista") => {
                    let (lado, n) = texto.split_once(':').unwrap_or(("entrada", "1"));
                    let (num, den) = e.metrica.get();
                    let compas = 60.0 / e.bpm.get().max(1.0) as f64 * 4.0 / den.max(1) as f64 * num as f64 * e.sr() as f64;
                    let largo = (n.parse::<f64>().unwrap_or(1.0) * compas) as u64;
                    e.paso(false);
                    let hecho = e.pistas.borrow_mut().get_mut(k).is_some_and(|p| p.fundido_de_pista(lado == "entrada", largo, engine::curvas::Curva::RECTA));
                    if hecho {
                        e.cambios.set(true);
                        e.reconstruir();
                    } else {
                        e.avisar("La pista no tiene regiones: no hay nada para fundir");
                    }
                }
                (_, "loop-alternar") => {
                    if let Some(m) = &e.motor {
                        let hay = m.loop_end.load(Relaxed) > m.loop_start.load(Relaxed);
                        m.looping.store(hay && !m.looping.load(Relaxed), Relaxed);
                        e.avisar(if !hay { "No hay un loop marcado: arrastra en la regla o usa «Loop en este compás»" } else if m.looping.load(Relaxed) { "Loop encendido" } else { "Loop apagado" });
                    }
                    e.cambio();
                }
                (_, "loop-quitar") => {
                    if let Some(m) = &e.motor {
                        m.looping.store(false, Relaxed);
                        m.loop_start.store(0, Relaxed);
                        m.loop_end.store(0, Relaxed);
                    }
                    e.avisar("Loop quitado");
                    e.cambio();
                }
                (_, "loop-compas") => {
                    if let Some(m) = &e.motor {
                        let (n, d) = e.metrica.get();
                        let compas = 60.0 / e.bpm.get().max(1.0) as f64 * 4.0 / d.max(1) as f64 * n as f64;
                        let a = (self.rust().menu_s / compas).floor() * compas;
                        let sr = m.sample_rate as f64;
                        m.loop_start.store((a * sr) as u64, Relaxed);
                        m.loop_end.store(((a + compas) * sr) as u64, Relaxed);
                        m.looping.store(true, Relaxed);
                    }
                    e.cambio();
                }
                (_, "loop-elegidas") => {
                    let rango = e.pistas.borrow().iter().flat_map(|p| p.clips.iter()).filter(|c| c.selected).fold(None, |r: Option<(u64, u64)>, c| Some(r.map_or((c.start, c.start + c.len), |(a, b)| (a.min(c.start), b.max(c.start + c.len)))));
                    match (rango, &e.motor) {
                        (Some((a, b)), Some(m)) => {
                            m.loop_start.store(a, Relaxed);
                            m.loop_end.store(b, Relaxed);
                            m.looping.store(true, Relaxed);
                            e.cambio();
                        }
                        _ => e.avisar("Elige una o más regiones primero"),
                    }
                }
                (_, "cursor-aqui") => {
                    Self::llevar_cursor(e, self.rust().menu_s);
                    e.tocar();
                }
                (_, "marcador-aqui") => {
                    e.paso(false);
                    let t = self.ajustar(e, self.rust().menu_s, 0).max(0.0);
                    let n = e.marcadores.borrow().len() + 1;
                    e.marcadores.borrow_mut().push((t, format!("Marca {n}")));
                    e.marcadores.borrow_mut().sort_by(|a, b| a.0.total_cmp(&b.0));
                    e.cambio();
                }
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
                        e.poner_color(k, COLORES[i % COLORES.len()]);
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
                (Objetivo::Pista(k), "icono") => {
                    e.paso(false);
                    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                        p.icono = texto.clone();
                    }
                    e.cambio();
                }
                (Objetivo::Pista(k), "entrada") => {
                    // «ninguna», «m:N» o «e:N» (canal desde 0).
                    let ent = match texto.split_once(':') {
                        Some(("m", n)) => n.parse().ok().map(nucleo::pista::EntradaAudio::Mono),
                        Some(("e", n)) => n.parse().ok().map(nucleo::pista::EntradaAudio::Estereo),
                        _ => Some(nucleo::pista::EntradaAudio::Ninguna),
                    };
                    if let Some(ent) = ent {
                        e.paso(false);
                        if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                            p.entrada = ent;
                        }
                        e.cambios.set(true);
                        e.reconstruir();
                    }
                }
                (Objetivo::Pista(_), "agrupar") => {
                    let t = e.agrupar();
                    e.avisar(t);
                }
                (Objetivo::Pista(k), "desagrupar") => {
                    let mut v = e.marcadas();
                    if !v.contains(&k) {
                        v = vec![k];
                    }
                    e.desagrupar(&v);
                }
                (Objetivo::Pista(_), "carpeta") => {
                    let t = e.crear_carpeta();
                    e.avisar(t);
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
                (Objetivo::Acorde(i), "renombrar") if !texto.trim().is_empty() => {
                    e.paso(false);
                    if let Some(a) = e.acordes.borrow_mut().get_mut(i) {
                        a.nombre = texto.trim().to_string();
                    }
                    e.tocar_acorde(texto.trim());
                    e.cambio();
                }
                (Objetivo::Acorde(i), "borrar") => {
                    e.paso(false);
                    if i < e.acordes.borrow().len() {
                        e.acordes.borrow_mut().remove(i);
                    }
                    e.cambio();
                }
                (Objetivo::Auto(k), "auto-param") => {
                    let mut pistas = e.pistas.borrow_mut();
                    let Some(p) = pistas.get_mut(k) else { return };
                    if let Some(resto) = texto.strip_prefix("fx:") {
                        let mut it = resto.split(':').filter_map(|v| v.parse::<usize>().ok());
                        if let (Some(f), Some(i)) = (it.next(), it.next())
                            && let Some(fx) = p.fx.get(f).cloned()
                        {
                            let param = p.carril_fx(&fx, i);
                            p.auto_param = param;
                            let puntos = p.puntos_auto_mut(param);
                            if puntos.is_empty()
                                && let (Some(v), Some(&(_, min, max, _))) = (fx.params.get(i), fx.defs().get(i))
                            {
                                puntos.push((0, ((v.get() - min) / (max - min).max(1e-9)).clamp(0.0, 1.0)));
                            }
                        }
                    } else if let Ok(v) = texto.parse::<u8>() {
                        p.auto_param = v;
                    }
                    drop(pistas);
                    e.cambios.set(true);
                    e.reconstruir();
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
                (Objetivo::Toma(k, t), "usar-parte") => Self::usar_parte(e, k, t, self.rust().menu_s),
                (Objetivo::Toma(k, t), "borrar-parte") => Self::borrar_parte(e, k, t, self.rust().menu_s),
                (Objetivo::Toma(k, t), "cortar") => self.cortar_toma(e, k, t, self.rust().menu_s),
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
                (_, "elegir-midi") => {
                    // Marca todas las regiones MIDI (las ve juntas el piano roll).
                    for p in e.pistas.borrow_mut().iter_mut() {
                        for c in p.clips.iter_mut().filter(|c| c.notes().is_some()) {
                            c.selected = true;
                        }
                    }
                    e.tocar();
                }
                (_, "agregar-midi") => {
                    let t = e.agregar_pistas("midi", 1);
                    e.avisar(t);
                }
                (Objetivo::Pista(k), "solo-midi") => {
                    e.quitar_instrumento(k);
                }
                (Objetivo::Pista(k), "sintetizador") => {
                    e.poner_instrumento(k, None, "Sintetizador QUANTUM");
                    e.avisar("Sintetizador QUANTUM en la pista");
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

    fn soltar_en(mut self: Pin<&mut Self>, x: f64, y: f64, dato: &QString) {
        let dato = dato.to_string();
        let s = self.seg_de(x.max(self.cabecera)).max(0.0);
        estado::con(|e| {
            let k = self.pista_en(e, y).map(|v| v.0);
            let n = |t: &str| dato.strip_prefix(t).and_then(|v| v.parse::<usize>().ok());
            if let Some(n) = n("efecto:") {
                match k {
                    Some(k) => {
                        e.elegida.set(Some(k));
                        e.agregar_efecto(Some(k), n, None);
                    }
                    None => e.avisar("Suelta el efecto sobre una pista"),
                }
            } else if let Some(n) = n("instrumento:") {
                // Sobre una pista de instrumento (o MIDI), reemplaza su instrumento; si no, en una
                // pista nueva.
                e.elegida.set(k);
                e.usar_instrumento(n);
            } else if let Some(id) = dato.strip_prefix("libreria:") {
                // Una librería: sobre una pista de instrumento reemplaza el que tenía; en otro lugar,
                // en una pista nueva. Si no está instalada, se descarga y después se pone.
                let es_inst = k.filter(|&k| e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento));
                if es_inst.is_none() {
                    e.elegida.set(None);
                }
                if nucleo::librerias::instalada(id) {
                    e.usar_libreria(es_inst, id);
                } else {
                    let destino = es_inst.unwrap_or_else(|| {
                        e.agregar_pistas("instrumento", 1);
                        e.pistas.borrow().len() - 1
                    });
                    e.descargar_libreria(id, Some(destino));
                }
            } else if let Some(n) = n("midifx:") {
                let es_inst = k.filter(|&k| e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento));
                match (es_inst, engine::midi_fx::TipoMidiFx::TODOS.get(n)) {
                    (Some(k), Some(&t)) => {
                        e.paso(false);
                        if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                            p.midi_fx.push(std::sync::Arc::new(engine::midi_fx::MidiFx::new(t)));
                        }
                        e.cambios.set(true);
                        e.reconstruir();
                        e.avisar("Efecto MIDI agregado");
                    }
                    _ => e.avisar("Los efectos MIDI van en una pista de instrumento"),
                }
            } else {
                // Archivos: audio a esa pista (o nuevas) desde donde se soltó; videos arriba.
                let rutas: Vec<std::path::PathBuf> = dato
                    .lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| {
                        let t = l.trim();
                        let t = t.strip_prefix("file://").unwrap_or(t);
                        std::path::PathBuf::from(t.replace("%20", " "))
                    })
                    .collect();
                if !rutas.is_empty() {
                    let t = e.importar_archivos(rutas, k, s);
                    e.avisar(t);
                }
            }
        });
        self.as_mut().redibujar();
    }

    fn poner_herramienta(mut self: Pin<&mut Self>, h: i32) {
        let h = h.clamp(0, 3);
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
