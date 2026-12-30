//! Piano roll de la región MIDI elegida (pestaña del panel de abajo), pintado desde Rust:
//! teclado a la izquierda (suena al tocarlo), regla de compases, rejilla y las notas con su
//! velocidad como color; abajo, el carril de velocidades.
//! - Doble clic en un lugar vacío: nota nueva (pegada a la rejilla). Doble clic en una nota: la
//!   borra (o todas las elegidas).
//! - Arrastrar una nota la mueve (tiempo y tono) con las demás elegidas; desde un borde, la
//!   alarga o acorta por ese lado. Mayús: sin rejilla.
//! - Clic elige; Ctrl+clic o Mayús+clic suma o quita; arrastrar en un lugar vacío elige con un
//!   rectángulo (con Mayús o Ctrl, suma a lo elegido). Clic en el teclado de la izquierda: suena y
//!   elige todas las notas de esa altura; arrastrando por el teclado, las de un rango de alturas.
//! - Teclas (desde QML): flechas transponen o mueven, Supr borra, Ctrl+A, Esc, Ctrl+C/X/V, Ctrl+D,
//!   Q cuantiza (Mayús+Q también los finales).
//! - Rueda: subir y bajar; Mayús+rueda: de lado; Ctrl+rueda: zoom; Alt+rueda: alto de las filas;
//!   sobre una nota, su velocidad.
//! - Carril de velocidades: arrastrar un palito lo cambia (o las elegidas); en un lugar vacío dibuja.
//! - El carril puede mostrar un control (pitch bend, CC, aftertouch): arrastrar dibuja escalones
//!   (pegados a media rejilla), Mayús+arrastrar una línea, Ctrl+Mayús+arrastrar una curva y
//!   Alt+arrastrar borra. «Otro CC…» elige cualquier número de CC; también hay cambio de programa.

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
        type QQuickPaintedItem = crate::arreglo::qobject::QQuickPaintedItem;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QQuickPaintedItem]
        #[qproperty(bool, hay)]
        #[qproperty(QString, titulo)]
        #[qproperty(i32, rejilla)]
        #[qproperty(bool, pasos)]
        #[qproperty(i32, carril)]
        #[qproperty(i32, herramienta)]
        #[qproperty(bool, seguir)]
        #[qproperty(bool, fantasma)]
        #[qproperty(bool, bucle)]
        #[qproperty(QString, info)]
        #[qproperty(i32, cc_libre, cxx_name = "ccLibre")]
        #[qproperty(bool, plegar)]
        #[qproperty(i32, pliegue)]
        #[qproperty(QString, escala)]
        #[qproperty(i32, cursor)]
        type PianoRoll = super::PianoRollRust;

        #[cxx_override]
        unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter);
        #[inherit]
        fn update(self: Pin<&mut Self>, rect: &QRect);
        #[inherit]
        fn width(self: &Self) -> f64;
        #[inherit]
        fn height(self: &Self) -> f64;

        /// El nombre de la pista elegida si es de instrumento («» si no): para ofrecer crear una
        /// región cuando no tiene.
        #[qinvokable]
        #[cxx_name = "pistaInstrumento"]
        fn pista_instrumento(self: &Self) -> QString;
        /// Crea una región MIDI vacía de un compás en el cursor, en la pista elegida.
        #[qinvokable]
        #[cxx_name = "crearRegion"]
        fn crear_region(self: Pin<&mut Self>);

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>, segundos: f64);
        #[qinvokable]
        fn presionar(self: Pin<&mut Self>, x: f64, y: f64, mods: i32);
        #[qinvokable]
        fn arrastrar(self: Pin<&mut Self>, x: f64, y: f64, mods: i32);
        #[qinvokable]
        fn soltar(self: Pin<&mut Self>);
        #[qinvokable]
        fn doble(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn rueda(self: Pin<&mut Self>, x: f64, y: f64, dx: f64, dy: f64, mods: i32);
        #[qinvokable]
        fn mirar(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn tecla(self: Pin<&mut Self>, tecla: &QString, mods: i32) -> bool;
        /// Clic derecho en (x, y): qué menú toca. «nota» (queda elegida si no lo estaba), «vacio»,
        /// «otro» (regla, teclado o carril) o «» si no hay región.
        #[qinvokable]
        #[cxx_name = "menuEn"]
        fn menu_en(self: Pin<&mut Self>, x: f64, y: f64) -> QString;
        /// Lo que se elige en ese menú y depende del lugar: «crear», «cortar», «pegar», «cursor»; o
        /// «fuerza:N», que suma N a la fuerza de las elegidas.
        #[qinvokable]
        #[cxx_name = "accionMenu"]
        fn accion_menu(self: Pin<&mut Self>, accion: &QString);
        /// Cuántas notas hay copiadas.
        #[qinvokable]
        #[cxx_name = "notasCopiadas"]
        fn notas_copiadas(self: &Self) -> i32;
        #[qinvokable]
        #[cxx_name = "ponerRejilla"]
        fn poner_rejilla(self: Pin<&mut Self>, i: i32);
        #[qinvokable]
        fn cuantizar(self: Pin<&mut Self>, finales: bool);
        /// Escala de la canción: tónica 0..11 (-1: ninguna) y tipo (`nucleo::escalas::ESCALAS`).
        #[qinvokable]
        #[cxx_name = "ponerEscala"]
        fn poner_escala(self: Pin<&mut Self>, raiz: i32, tipo: i32);
        /// La escala que mejor explica la pista de acordes.
        #[qinvokable]
        #[cxx_name = "escalaDeAcordes"]
        fn escala_de_acordes(self: Pin<&mut Self>);
        /// Los nombres de los tipos de escala, uno por línea.
        #[qinvokable]
        fn escalas(self: &Self) -> QString;
        /// La escala de la canción como «tónica,tipo» (-1 si no hay).
        #[qinvokable]
        #[cxx_name = "escalaActual"]
        fn escala_actual(self: &Self) -> QString;
        /// Muestra solo las filas de la escala.
        #[qinvokable]
        #[cxx_name = "ponerPlegar"]
        fn poner_plegar(self: Pin<&mut Self>, si: bool);
        /// Qué filas se ven: 0 todas, 1 las de la escala, 2 las que tienen notas.
        #[qinvokable]
        #[cxx_name = "ponerPliegue"]
        fn poner_pliegue(self: Pin<&mut Self>, modo: i32);
        /// Cuantizar con fuerza (%), ventana (% del paso: solo se mueven las que están así de cerca),
        /// swing (50 = parejo, hasta 75) y si también los finales.
        #[qinvokable]
        #[cxx_name = "cuantizarCon"]
        fn cuantizar_con(self: Pin<&mut Self>, fuerza: f64, ventana: f64, swing: f64, finales: bool);
        /// Transformaciones sobre las notas elegidas (o todas): «cuantizar-50», «swing», «humanizar»,
        /// «legato», «largo-rejilla», «estirar», «comprimir», «grado+1», «grado-1», «octava+1»,
        /// «octava-1», «a-escala», «al-reves», «espejo», «limpiar».
        #[qinvokable]
        #[cxx_name = "transformarCon"]
        fn transformar_con(self: Pin<&mut Self>, nombre: &QString);
        /// Herramienta: 0 puntero, 1 lápiz (clic crea, arrastrar alarga), 2 goma (borra lo que toca).
        #[qinvokable]
        #[cxx_name = "ponerHerramienta"]
        fn poner_herramienta(self: Pin<&mut Self>, h: i32);
        /// Muestra (o no) las notas de las otras pistas, en gris de fondo.
        #[qinvokable]
        #[cxx_name = "ponerFantasma"]
        fn poner_fantasma(self: Pin<&mut Self>, si: bool);
        /// Repite la región en bucle (o apaga el bucle si ya la repetía).
        #[qinvokable]
        #[cxx_name = "bucleRegion"]
        fn bucle_region(self: Pin<&mut Self>);
        /// La vista sigue al cursor mientras suena.
        #[qinvokable]
        #[cxx_name = "ponerSeguir"]
        fn poner_seguir(self: Pin<&mut Self>, si: bool);
        /// Ajusta la vista a la región y a sus notas.
        #[qinvokable]
        #[cxx_name = "verTodo"]
        fn ver_todo(self: Pin<&mut Self>);
        /// Lo mismo, pero a lo largo muestra solo los primeros segundos.
        #[qinvokable]
        #[cxx_name = "verComienzo"]
        fn ver_comienzo(self: Pin<&mut Self>);
        /// Barra de la nota: cambia lo elegido (nota más grave a `k` corriendo todas, fuerza, largo
        /// en una de `LARGOS`).
        #[qinvokable]
        #[cxx_name = "ponerNotaElegida"]
        fn poner_nota_elegida(self: Pin<&mut Self>, k: i32);
        #[qinvokable]
        #[cxx_name = "ponerFuerzaElegida"]
        fn poner_fuerza_elegida(self: Pin<&mut Self>, v: i32);
        #[qinvokable]
        #[cxx_name = "ponerLargoElegido"]
        fn poner_largo_elegido(self: Pin<&mut Self>, i: i32);
        /// Los nombres de `LARGOS`, uno por línea.
        #[qinvokable]
        fn largos(self: &Self) -> QString;
        #[qinvokable]
        #[cxx_name = "ponerProbElegida"]
        fn poner_prob_elegida(self: Pin<&mut Self>, v: i32);
        #[qinvokable]
        #[cxx_name = "ponerAzarElegido"]
        fn poner_azar_elegido(self: Pin<&mut Self>, v: i32);
        /// Generadores: escribe notas nuevas en la región según `datos` (JSON: «tipo» = «euclideo»,
        /// «bajo», «progresion» o «relleno», y sus opciones). «variar» cambia las elegidas (o todas).
        #[qinvokable]
        fn generar(self: Pin<&mut Self>, datos: &QString);
        /// Listas para el panel de generar (estilos de bajo, progresiones, ritmos), JSON.
        #[qinvokable]
        #[cxx_name = "listasGenerar"]
        fn listas_generar(self: &Self) -> QString;
        /// Deshace el último cambio (lo usa «Otra» de Variar).
        #[qinvokable]
        fn deshacer(self: Pin<&mut Self>);
        /// Los grooves que hay (los de QUANTUM y el sacado), uno por línea.
        #[qinvokable]
        fn grooves(self: &Self) -> QString;
        /// Saca el groove de las notas de la región (o de las elegidas).
        #[qinvokable]
        #[cxx_name = "sacarGroove"]
        fn sacar_groove(self: Pin<&mut Self>);
        /// Saca el groove de la región de audio elegida en el arreglo (sus golpes y su fuerza).
        #[qinvokable]
        #[cxx_name = "sacarGrooveAudio"]
        fn sacar_groove_audio(self: Pin<&mut Self>);
        /// Aplica el groove `i` (de `grooves`) a lo elegido (o a todas), con `cantidad` %.
        #[qinvokable]
        #[cxx_name = "aplicarGroove"]
        fn aplicar_groove(self: Pin<&mut Self>, i: i32, cantidad: f64);
        /// Elegir por criterio: «todas», «ninguna», «invertir», «misma-altura», «mismo-largo»,
        /// «tiempos», «contratiempos», «suaves», «fuertes», «una-de-dos», «silenciadas».
        #[qinvokable]
        #[cxx_name = "elegirPor"]
        fn elegir_por(self: Pin<&mut Self>, criterio: &QString);
        /// Silencia lo elegido (o lo vuelve a hacer sonar si ya estaba todo silenciado). Tecla 0.
        #[qinvokable]
        #[cxx_name = "silenciarElegidas"]
        fn silenciar_elegidas(self: Pin<&mut Self>);
        /// Qué muestra el carril de abajo (`CARRILES`).
        #[qinvokable]
        #[cxx_name = "ponerCarril"]
        fn poner_carril(self: Pin<&mut Self>, i: i32);
        /// Los nombres de los carriles, uno por línea.
        #[qinvokable]
        fn carriles(self: &Self) -> QString;
        /// El número de CC del carril «Otro CC…».
        #[qinvokable]
        #[cxx_name = "ponerCcLibre"]
        fn poner_cc_libre(self: Pin<&mut Self>, n: i32);
        /// Entrada por pasos con el teclado MIDI (con el transporte parado).
        #[qinvokable]
        #[cxx_name = "porPasos"]
        fn por_pasos(self: Pin<&mut Self>, si: bool);
    }

    impl cxx_qt::Constructor<()> for PianoRoll {}
}

impl cxx_qt::Constructor<()> for qobject::PianoRoll {
    type BaseArguments = ();
    type InitializeArguments = ();
    type NewArguments = ();
    fn route_arguments(_: ()) -> ((), (), ()) {
        ((), (), ())
    }
    fn new(_: ()) -> PianoRollRust {
        PianoRollRust { rejilla: 2, fila: 12.0, arriba: 84.0, zoom: 0.004, seguir: true, ..Default::default() }
    }
}

use crate::estado::{self, Estado};
use crate::pintor::{self as pt, Pintor, con_alfa, mezcla, opaco};
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QPainter, QRect, QString};
use engine::Note;
use std::sync::Arc;

const TECLADO: f64 = 58.0;
const REGLA: f64 = 20.0;
const VELOCIDADES: f64 = 64.0;
const BORDE: f64 = 5.0;
const MAYUS: i32 = 0x0200_0000;
const CTRL: i32 = 0x0400_0000;
const ALT: i32 = 0x0800_0000;
const ACENTO: u32 = 0xFFF0862D;
/// Carriles de abajo: velocidad o un control (tipo de mensaje y número de CC).
/// El último es «Otro CC…»: el número lo elige `cc_libre`.
/// «Probabilidad» (tipo 1) se dibuja como la velocidad, con palitos por nota.
pub const CARRILES: [(&str, u8, u8); 13] = [
    ("Velocidad", 0, 0),
    ("Pitch bend", 0xE0, 0),
    ("Modulación (CC 1)", 0xB0, 1),
    ("Volumen (CC 7)", 0xB0, 7),
    ("Pan (CC 10)", 0xB0, 10),
    ("Expresión (CC 11)", 0xB0, 11),
    ("Sustain (CC 64)", 0xB0, 64),
    ("Resonancia (CC 71)", 0xB0, 71),
    ("Brillo (CC 74)", 0xB0, 74),
    ("Aftertouch", 0xD0, 0),
    ("Programa", 0xC0, 0),
    ("Otro CC…", 0xB0, 255),
    ("Probabilidad", 1, 0),
];

/// Largos de nota de la barra de la nota: nombre y negras.
pub const LARGOS: [(&str, f64); 12] = [
    ("1/1 redonda", 4.0),
    ("1/2 blanca", 2.0),
    ("1/4 negra", 1.0),
    ("1/8 corchea", 0.5),
    ("1/16 semicorchea", 0.25),
    ("1/32", 0.125),
    ("1/2 con punto", 3.0),
    ("1/4 con punto", 1.5),
    ("1/8 con punto", 0.75),
    ("1/4 tresillo", 2.0 / 3.0),
    ("1/8 tresillo", 1.0 / 3.0),
    ("1/16 tresillo", 1.0 / 6.0),
];

/// Rejillas: divisiones de la redonda y si son tresillos (`None`: libre).
pub const REJILLAS: [(&str, Option<(f64, bool)>); 7] = [("1/4", Some((4.0, false))), ("1/8", Some((8.0, false))), ("1/16", Some((16.0, false))), ("1/32", Some((32.0, false))), ("1/8 T", Some((8.0, true))), ("1/16 T", Some((16.0, true))), ("Libre", None)];

#[derive(Clone, Copy, PartialEq)]
enum Zona {
    Mover,
    Inicio,
    Fin,
}

#[derive(Clone)]
enum Arrastre {
    /// Notas elegidas como empezaron, la nota tomada, qué parte, dónde empezó (frames, tecla) y si
    /// se arrastra una copia (Alt).
    Notas { antes: Vec<(Note, bool)>, ancla: usize, zona: Zona, f0: f64, k0: i32, ultima: u8, copia: bool },
    /// Goma: borrando las notas que toca.
    Goma,
    /// Rectángulo de selección (desde, hasta) y lo que ya estaba elegido (con Mayús o Ctrl se suma).
    Rectangulo { x0: f64, y0: f64, x1: f64, y1: f64, base: Vec<usize> },
    /// Velocidades: las notas que se cambian (o `None`: se dibuja sobre todas las que pase).
    Velocidad { cuales: Option<Vec<usize>> },
    /// Tocando el teclado de la izquierda: la tecla que suena, dónde empezó y lo elegido antes.
    /// Elige las notas de esas alturas (arrastrando, un rango de teclas).
    Tecla(u8),
    Teclas { suena: u8, k0: i32, base: Vec<usize> },
    /// Dibujando (o con Alt, borrando) un control: dónde estaba el mouse antes (frame). Con Mayús,
    /// una línea desde donde empezó (`desde`: frame y valor); con Ctrl+Mayús, una curva.
    Control { antes: f64, borrar: bool, desde: Option<(f64, f64)>, curva: bool },
}

#[derive(Default)]
pub struct PianoRollRust {
    hay: bool,
    titulo: QString,
    rejilla: i32,
    pasos: bool,
    carril: i32,
    herramienta: i32,
    seguir: bool,
    fantasma: bool,
    bucle: bool,
    /// Cambio de región por un clic en otra región visible: no se mueve la vista y queda elegida
    /// esa nota (su inicio y altura).
    cambio_suave: Option<(u64, u8)>,
    info: QString,
    /// Largo de la última nota dibujada o alargada (frames; 0 = el de la rejilla).
    largo_ultimo: u64,
    cc_libre: i32,
    plegar: bool,
    pliegue: i32,
    escala: QString,
    /// Filas visibles con la vista plegada a la escala (vacío: todas las notas).
    filas: Vec<i32>,
    /// La escala con la que se armaron `filas`.
    escala_vista: Option<nucleo::escalas::Escala>,
    cursor: i32,
    /// Frames por píxel invertido: píxeles por frame.
    zoom: f64,
    /// Primer frame (de la canción) a la izquierda y la nota más aguda arriba.
    desde: f64,
    arriba: f64,
    fila: f64,
    /// Falta encuadrar el comienzo de la región (ver `ver_comienzo`).
    ver_comienzo: bool,
    elegidas: Vec<usize>,
    arrastre: Option<Arrastre>,
    copiadas: Vec<Note>,
    /// Dónde se abrió el menú del clic derecho.
    menu_xy: (f64, f64),
    region: Option<(usize, usize)>,
    pintada: u64,
    segundos: f64,
}

/// La región MIDI para el piano roll: la elegida en el arreglo, o la primera MIDI de la pista.
pub fn region_de(e: &Estado) -> Option<(usize, usize)> {
    let pistas = e.pistas.borrow();
    if let Some((k, j)) = e.region.get()
        && pistas.get(k).and_then(|p| p.clips.get(j)).is_some_and(|c| c.notes().is_some())
    {
        return Some((k, j));
    }
    let k = e.elegida.get()?;
    let j = pistas.get(k)?.clips.iter().position(|c| c.notes().is_some())?;
    Some((k, j))
}

fn es_negra(k: i32) -> bool {
    matches!(k.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

impl qobject::PianoRoll {
    fn pista_instrumento(&self) -> QString {
        estado::con(|e| {
            let k = e.elegida.get()?;
            let p = e.pistas.borrow();
            let p = p.get(k).filter(|p| p.tipo == nucleo::pista::TipoPista::Instrumento)?;
            Some(QString::from(&p.nombre))
        })
        .unwrap_or_default()
    }

    fn crear_region(self: Pin<&mut Self>) {
        estado::con(|e| {
            if let Some(k) = e.elegida.get() {
                e.crear_region_midi(k, None, 1);
            }
        });
    }

    fn sr(e: &Estado) -> f64 {
        e.sr() as f64
    }

    fn rejilla_frames(&self, e: &Estado) -> Option<f64> {
        let (div, tresillo) = REJILLAS[self.rust().rejilla.clamp(0, 6) as usize].1?;
        let negra = 60.0 / e.bpm.get().max(1.0) as f64 * Self::sr(e);
        Some(negra * 4.0 / div * if tresillo { 2.0 / 3.0 } else { 1.0 })
    }

    fn ajustar(&self, e: &Estado, f: f64, mods: i32) -> f64 {
        match self.rejilla_frames(e) {
            Some(r) if mods & MAYUS == 0 => (f / r).round() * r,
            _ => f,
        }
    }

    fn alto_notas(&self) -> f64 {
        self.height() - REGLA - VELOCIDADES
    }

    fn x_de(&self, f: f64) -> f64 {
        TECLADO + (f - self.rust().desde) * self.rust().zoom
    }

    fn f_de(&self, x: f64) -> f64 {
        self.rust().desde + (x - TECLADO) / self.rust().zoom
    }

    /// La fila de la nota `k` (con la vista plegada, su lugar entre las de la escala; una nota
    /// fuera de la escala queda entre dos filas).
    fn fila_de(&self, k: i32) -> f64 {
        let filas = &self.rust().filas;
        if filas.is_empty() {
            return k as f64;
        }
        match filas.binary_search(&k) {
            Ok(i) => i as f64,
            Err(i) => i as f64 - 0.5,
        }
    }

    /// La nota de la fila `r`.
    fn nota_de_fila(&self, r: i32) -> i32 {
        let filas = &self.rust().filas;
        if filas.is_empty() { r } else { filas[r.clamp(0, filas.len() as i32 - 1) as usize] }
    }

    /// ¿Se dibuja la fila de la nota `k`? (Plegada: solo las de la escala.)
    fn visible(&self, k: i32) -> bool {
        self.rust().filas.is_empty() || self.rust().filas.binary_search(&k).is_ok()
    }

    fn y_de(&self, k: i32) -> f64 {
        REGLA + (self.rust().arriba - self.fila_de(k)) * self.rust().fila
    }

    fn k_de(&self, y: f64) -> i32 {
        self.nota_de_fila((self.rust().arriba - (y - REGLA) / self.rust().fila).ceil() as i32)
    }

    /// Las notas de la región (copia), su origen en la canción y si cada una está elegida.
    fn notas(&self, e: &Estado) -> Option<(Vec<(Note, bool)>, i64, u64, u64)> {
        let (k, j) = self.rust().region?;
        let pistas = e.pistas.borrow();
        let c = pistas.get(k)?.clips.get(j)?;
        let v = c.notes()?.iter().enumerate().map(|(i, n)| (*n, self.rust().elegidas.contains(&i))).collect();
        Some((v, c.origin(), c.start, c.len))
    }

    /// El control del carril elegido (tipo, número), si no es el de velocidad.
    fn control_carril(&self) -> Option<(u8, u8)> {
        let (_, tipo, num) = CARRILES.get(self.rust().carril.max(0) as usize).copied()?;
        let num = if num == 255 { self.rust().cc_libre.clamp(0, 127) as u8 } else { num };
        (tipo >= 0x80).then_some((tipo, num))
    }

    /// Los controles de la región, su origen y su rango en la canción.
    fn controles(&self, e: &Estado) -> Option<(Vec<engine::Control>, i64, u64, u64)> {
        let (k, j) = self.rust().region?;
        let pistas = e.pistas.borrow();
        let c = pistas.get(k)?.clips.get(j)?;
        c.notes()?;
        Some((c.controles.as_deref().cloned().unwrap_or_default(), c.origin(), c.start, c.end()))
    }

    fn poner_controles(&self, e: &Estado, mut v: Vec<engine::Control>) {
        let Some((k, j)) = self.rust().region else { return };
        v.sort_by_key(|c| c.at);
        if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            c.controles = (!v.is_empty()).then(|| Arc::new(v));
        }
        e.cambios.set(true);
        e.tocar();
    }

    /// Máximo del valor del control (pitch bend usa 14 bits).
    fn maximo(tipo: u8) -> f64 {
        if tipo == 0xE0 { 16383.0 } else { 127.0 }
    }

    fn valor_de(&self, y: f64, tipo: u8) -> u16 {
        let vy = REGLA + self.alto_notas();
        let x = ((vy + VELOCIDADES - 4.0 - y) / (VELOCIDADES - 10.0)).clamp(0.0, 1.0);
        (x * Self::maximo(tipo)).round() as u16
    }

    fn cuantizar_con(mut self: Pin<&mut Self>, fuerza: f64, ventana: f64, swing: f64, finales: bool) {
        let Some((mut v, origen, ini, _)) = estado::con(|e| self.notas(e)) else {
            estado::con(|e| e.avisar("Elige una región MIDI"));
            return;
        };
        let Some(paso) = estado::con(|e| self.rejilla_frames(e)) else {
            estado::con(|e| e.avisar("Elige una rejilla (no «Libre») para cuantizar"));
            return;
        };
        let (fuerza, ventana, swing) = ((fuerza / 100.0).clamp(0.0, 1.0), (ventana / 100.0).clamp(0.01, 1.0), (swing.clamp(50.0, 75.0) - 50.0) / 50.0);
        let rel0 = ini as f64 - origen as f64;
        // El lugar de la rejilla más cercano; los pasos impares se corren con el swing.
        let destino = |f: f64, con_swing: bool| {
            let k = ((f - rel0) / paso).round();
            let corrido = if con_swing && (k as i64).rem_euclid(2) == 1 { swing * paso } else { 0.0 };
            rel0 + k * paso + corrido
        };
        let todas = !v.iter().any(|(_, s)| *s);
        let mut movidas = 0;
        for (n, s) in v.iter_mut() {
            if !(todas || *s) {
                continue;
            }
            let (a, b) = (n.start as f64, (n.start + n.len) as f64);
            let da = destino(a, true) - a;
            let nueva_a = if da.abs() <= ventana * paso / 2.0 + 0.5 { a + da * fuerza } else { a };
            let nueva_b = if finales {
                let db = destino(b, false) - b;
                if db.abs() <= ventana * paso / 2.0 + 0.5 { b + db * fuerza } else { b }
            } else {
                nueva_a + (b - a)
            };
            if (nueva_a - a).abs() >= 1.0 || (nueva_b - b).abs() >= 1.0 {
                movidas += 1;
            }
            n.start = nueva_a.max(0.0) as u64;
            n.len = (nueva_b - nueva_a).max(16.0) as u64;
        }
        estado::con(|e| {
            e.paso(false);
            self.as_mut().poner(e, v, true);
            e.avisar(format!("Cuantizadas {movidas} notas (fuerza {:.0} %, ventana {:.0} %, swing {:.0} %)", fuerza * 100.0, ventana * 100.0, 50.0 + swing * 50.0));
        });
    }

    fn transformar_con(mut self: Pin<&mut Self>, nombre: &QString) {
        let nombre = nombre.to_string();
        let Some((mut v, origen, ini, largo_region)) = estado::con(|e| self.notas(e)) else {
            estado::con(|e| e.avisar("Elige una región MIDI"));
            return;
        };
        if v.is_empty() {
            return;
        }
        let todas = !v.iter().any(|(_, s)| *s);
        let elegida = |s: bool| todas || s;
        let (rejilla, sr, escala) = estado::con(|e| (self.rejilla_frames(e).unwrap_or(Self::sr(e) * 60.0 / e.bpm.get().max(1.0) as f64 / 4.0), Self::sr(e), e.escala.get()));
        let rel0 = ini as i64 - origen; // dónde empieza la región, relativo al origen
        let mut azar = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1;
        let mut aleatorio = move || {
            azar ^= azar << 13;
            azar ^= azar >> 7;
            azar ^= azar << 17;
            (azar >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
        };
        let ajustar = |f: f64| ((f - rel0 as f64) / rejilla).round() * rejilla + rel0 as f64;
        let mensaje = match nombre.as_str() {
            "cuantizar-50" => {
                for (n, s) in v.iter_mut().filter(|(_, s)| elegida(*s)) {
                    let _ = s;
                    let a = n.start as f64;
                    n.start = (a + (ajustar(a) - a) * 0.5).max(0.0) as u64;
                }
                "Cuantizado al 50 %"
            }
            "swing" => {
                // Las notas en los pasos pares de la rejilla se corren un 20 % del paso (swing 60 %).
                for (n, _) in v.iter_mut().filter(|(_, s)| elegida(*s)) {
                    let k = ((n.start as f64 - rel0 as f64) / rejilla).round() as i64;
                    if k % 2 != 0 {
                        n.start = (ajustar(n.start as f64) + rejilla * 0.2).max(0.0) as u64;
                    }
                }
                "Swing en la rejilla"
            }
            "humanizar" => {
                let t = sr * 0.012;
                for (n, _) in v.iter_mut().filter(|(_, s)| elegida(*s)) {
                    n.start = (n.start as f64 + aleatorio() * t).max(0.0) as u64;
                    n.len = ((n.len as f64) * (1.0 + aleatorio() * 0.06)).max(16.0) as u64;
                    n.vel = (n.vel as f64 + aleatorio() * 8.0).round().clamp(1.0, 127.0) as u8;
                }
                "Humanizado (tiempo, largo y velocidad)"
            }
            "legato" => {
                let mut inicios: Vec<u64> = v.iter().filter(|(_, s)| elegida(*s)).map(|(n, _)| n.start).collect();
                inicios.sort_unstable();
                inicios.dedup();
                let fin = (rel0 as u64).saturating_add(largo_region);
                for (n, _) in v.iter_mut().filter(|(_, s)| elegida(*s)) {
                    let sig = inicios.iter().copied().find(|&s| s > n.start).unwrap_or(fin.max(n.start + n.len));
                    n.len = (sig - n.start).max(16);
                }
                "Legato: cada nota llega hasta la siguiente"
            }
            "largo-rejilla" => {
                for (n, _) in v.iter_mut().filter(|(_, s)| elegida(*s)) {
                    n.len = rejilla.max(16.0) as u64;
                }
                "Todas del largo de la rejilla"
            }
            "estirar" | "comprimir" => {
                let factor = if nombre == "estirar" { 2.0 } else { 0.5 };
                let base = v.iter().filter(|(_, s)| elegida(*s)).map(|(n, _)| n.start).min().unwrap_or(0) as f64;
                for (n, _) in v.iter_mut().filter(|(_, s)| elegida(*s)) {
                    n.start = (base + (n.start as f64 - base) * factor) as u64;
                    n.len = ((n.len as f64) * factor).max(16.0) as u64;
                }
                if factor > 1.0 { "Al doble de tiempo" } else { "A la mitad de tiempo" }
            }
            "grado+1" | "grado-1" | "a-escala" => {
                let Some(x) = escala else {
                    estado::con(|e| e.avisar("Elige una escala (arriba en el piano roll)"));
                    return;
                };
                let g = match nombre.as_str() { "grado+1" => 1, "grado-1" => -1, _ => 0 };
                for (n, _) in v.iter_mut().filter(|(_, s)| elegida(*s)) {
                    n.key = x.mover(n.key as i32, g).clamp(0, 127) as u8;
                }
                if g == 0 { "Notas llevadas a la escala" } else if g > 0 { "Un grado arriba en la escala" } else { "Un grado abajo en la escala" }
            }
            "octava+1" | "octava-1" => {
                let d = if nombre == "octava+1" { 12 } else { -12 };
                for (n, _) in v.iter_mut().filter(|(_, s)| elegida(*s)) {
                    n.key = (n.key as i32 + d).clamp(0, 127) as u8;
                }
                if d > 0 { "Una octava arriba" } else { "Una octava abajo" }
            }
            "al-reves" => {
                let (a, b) = v.iter().filter(|(_, s)| elegida(*s)).fold((u64::MAX, 0u64), |(a, b), (n, _)| (a.min(n.start), b.max(n.start + n.len)));
                for (n, _) in v.iter_mut().filter(|(_, s)| elegida(*s)) {
                    n.start = a + (b - (n.start + n.len));
                }
                "Al revés en el tiempo"
            }
            "espejo" => {
                let (lo, hi) = v.iter().filter(|(_, s)| elegida(*s)).fold((127u8, 0u8), |(lo, hi), (n, _)| (lo.min(n.key), hi.max(n.key)));
                for (n, _) in v.iter_mut().filter(|(_, s)| elegida(*s)) {
                    n.key = (lo as i32 + hi as i32 - n.key as i32).clamp(0, 127) as u8;
                }
                "Espejo: las alturas dadas vuelta"
            }
            "unir" => {
                // Notas de la misma altura que se tocan (o casi): una sola, del largo de todas.
                let margen = (rejilla / 4.0) as u64;
                v.sort_by_key(|(n, _)| (n.key, n.start));
                let mut juntas: Vec<(Note, bool)> = Vec::with_capacity(v.len());
                let mut unidas = 0;
                for (n, s) in v {
                    if let Some(last) = juntas.last_mut()
                        && (todas || (s && last.1))
                        && last.0.key == n.key
                        && n.start <= last.0.start + last.0.len + margen
                    {
                        last.0.len = (n.start + n.len).max(last.0.start + last.0.len) - last.0.start;
                        unidas += 1;
                        continue;
                    }
                    juntas.push((n, s));
                }
                estado::con(|e| {
                    e.paso(false);
                    self.as_mut().poner(e, juntas, true);
                    e.avisar(format!("{unidas} notas unidas a la anterior"));
                });
                return;
            }
            "partir" => {
                // Cada nota elegida se parte en la rejilla (redoble).
                let paso = rejilla.max(32.0);
                let mut nuevas: Vec<(Note, bool)> = vec![];
                for (n, s) in v.into_iter() {
                    if !(todas || s) || (n.len as f64) <= paso * 1.01 {
                        nuevas.push((n, s));
                        continue;
                    }
                    let mut a = n.start as f64;
                    let fin = (n.start + n.len) as f64;
                    while a < fin - 1.0 {
                        let b = (rel0 as f64 + (((a - rel0 as f64) / paso).floor() + 1.0) * paso).min(fin);
                        nuevas.push((Note { start: a as u64, len: (b - a).max(16.0) as u64, ..n }, s));
                        a = b;
                    }
                }
                estado::con(|e| {
                    e.paso(false);
                    self.as_mut().poner(e, nuevas, true);
                    e.avisar("Notas partidas en la rejilla");
                });
                return;
            }
            "limpiar" => {
                // Quita las repetidas (mismo inicio y nota) y corta las que se pisan en la misma nota.
                v.sort_by_key(|(n, _)| (n.key, n.start));
                let antes = v.len();
                v.dedup_by(|b, a| a.0.key == b.0.key && a.0.start == b.0.start);
                for i in 0..v.len().saturating_sub(1) {
                    let (a, b) = (v[i].0, v[i + 1].0);
                    if a.key == b.key && a.start + a.len > b.start {
                        v[i].0.len = (b.start - a.start).max(16);
                    }
                }
                let quitadas = antes - v.len();
                estado::con(|e| {
                    e.paso(false);
                    self.as_mut().poner(e, v, true);
                    e.avisar(format!("Limpio: {quitadas} repetidas quitadas"));
                });
                return;
            }
            _ => return,
        };
        estado::con(|e| {
            e.paso(false);
            self.as_mut().poner(e, v, true);
            e.avisar(mensaje);
        });
    }

    /// La barra de la nota como JSON: cuántas elegidas, nota más grave, fuerza y largo (o -1 si
    /// varían) y sus textos.
    fn info_de(&self, e: &Estado) -> String {
        let Some((v, ..)) = self.notas(e) else { return String::new() };
        let el: Vec<&Note> = v.iter().filter(|(_, s)| *s).map(|(n, _)| n).collect();
        let negra = Self::sr(e) * 60.0 / e.bpm.get().max(1.0) as f64;
        let mismo = |f: &dyn Fn(&Note) -> i64| el.first().map(|a| f(a)).filter(|x| el.iter().all(|n| f(n) == *x));
        let nota = el.iter().map(|n| n.key).min().map_or(-1, |k| k as i32);
        let fuerza = mismo(&|n| n.vel as i64).map_or(-1, |x| x as i32);
        let largo = mismo(&|n| n.len as i64).and_then(|l| LARGOS.iter().position(|(_, q)| ((q * negra) - l as f64).abs() < negra * 0.02)).map_or(-1, |i| i as i32);
        let (vmin, vmax) = el.iter().fold((127u8, 0u8), |(a, b), n| (a.min(n.vel), b.max(n.vel)));
        serde_json::json!({
            "n": el.len(),
            "total": v.len(),
            "nota": nota,
            "notaTxt": if nota >= 0 { format!("{}{}", nucleo::escalas::NOTAS[nota as usize % 12], nota / 12 - 1) } else { String::new() },
            "fuerza": fuerza,
            "fuerzaTxt": if el.is_empty() { String::new() } else if fuerza >= 0 { fuerza.to_string() } else { format!("{vmin}–{vmax}") },
            "largo": largo,
            "prob": mismo(&|n| n.prob as i64).map_or(-1, |x| x as i32),
            "azar": mismo(&|n| n.azar as i64).map_or(-1, |x| x as i32),
            "silenciadas": el.iter().filter(|n| n.silenciada).count(),
        })
        .to_string()
    }

    /// Aplica `f` a las notas elegidas (un paso de deshacer).
    fn cambiar_elegidas(mut self: Pin<&mut Self>, f: impl Fn(&mut Note)) {
        let Some((mut v, ..)) = estado::con(|e| self.notas(e)) else { return };
        if !v.iter().any(|(_, s)| *s) {
            return;
        }
        v.iter_mut().filter(|(_, s)| *s).for_each(|(n, _)| f(n));
        estado::con(|e| {
            e.paso(true);
            self.as_mut().poner(e, v, true);
        });
        self.as_mut().redibujar();
    }

    fn poner_nota_elegida(self: Pin<&mut Self>, k: i32) {
        let Some((v, ..)) = estado::con(|e| self.notas(e)) else { return };
        let Some(grave) = v.iter().filter(|(_, s)| *s).map(|(n, _)| n.key as i32).min() else { return };
        let d = k.clamp(0, 127) - grave;
        if d != 0 {
            self.cambiar_elegidas(|n| n.key = (n.key as i32 + d).clamp(0, 127) as u8);
        }
    }

    fn poner_fuerza_elegida(self: Pin<&mut Self>, v: i32) {
        let v = v.clamp(1, 127) as u8;
        self.cambiar_elegidas(|n| n.vel = v);
    }

    fn poner_largo_elegido(mut self: Pin<&mut Self>, i: i32) {
        let Some(&(_, negras)) = LARGOS.get(i.max(0) as usize) else { return };
        let largo = estado::con(|e| Self::sr(e) * 60.0 / e.bpm.get().max(1.0) as f64 * negras) as u64;
        self.as_mut().rust_mut().largo_ultimo = largo;
        self.cambiar_elegidas(|n| n.len = largo.max(16));
    }

    /// La nota `k` llevada a la escala de la canción, si hay una (las notas nuevas caen en la escala).
    fn en_escala(&self, k: i32) -> u8 {
        let k = self.rust().escala_vista.map_or(k, |x| x.ajustar(k));
        k.clamp(0, 127) as u8
    }

    fn listas_generar(&self) -> QString {
        use nucleo::generar::{ESTILOS_BAJO, ESTILOS_RELLENO, LARGOS_RELLENO, PROGRESIONES, RITMOS};
        QString::from(&serde_json::json!({ "bajo": ESTILOS_BAJO, "progresiones": PROGRESIONES.iter().map(|p| p.0).collect::<Vec<_>>(), "ritmos": RITMOS, "relleno": ESTILOS_RELLENO, "largosRelleno": LARGOS_RELLENO.iter().map(|l| l.0).collect::<Vec<_>>() }).to_string())
    }

    fn generar(mut self: Pin<&mut Self>, datos: &QString) {
        use nucleo::generar as g;
        let d: serde_json::Value = serde_json::from_str(&datos.to_string()).unwrap_or_default();
        let num = |k: &str, por: i64| d.get(k).and_then(|x| x.as_i64()).unwrap_or(por);
        let si = |k: &str| d.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
        let Some((v, origen, ini, largo)) = estado::con(|e| self.notas(e)) else {
            estado::con(|e| e.avisar("Elige una región MIDI"));
            return;
        };
        let (sr, negra, compas, rejilla, escala) = estado::con(|e| {
            let sr = Self::sr(e);
            let negra = sr * 60.0 / e.bpm.get().max(1.0) as f64;
            let (n, dd) = e.metrica.get();
            (sr, negra, negra * 4.0 * n as f64 / dd.max(1) as f64, self.rejilla_frames(e).unwrap_or(negra / 4.0), e.escala.get())
        });
        // Frames relativos al origen de la región donde empieza la región.
        let rel0 = (ini as i64 - origen).max(0) as u64;
        let tipo = d.get("tipo").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let fuerza = num("fuerza", 100).clamp(1, 127) as u8;
        // Variar cambia las notas elegidas (o todas) en vez de escribir nuevas.
        if tipo == "variar" {
            let todas = !v.iter().any(|(_, s)| *s);
            let (cambian, quedan): (Vec<(Note, bool)>, Vec<(Note, bool)>) = v.into_iter().partition(|(_, s)| todas || *s);
            let antes: Vec<Note> = cambian.into_iter().map(|(n, _)| n).collect();
            let var = g::Variacion { tono: num("tono", 0) as f64, tiempo: num("tiempo", 0) as f64, fuerza: num("fuerzaVar", 0) as f64, quitar: num("quitar", 0) as f64 };
            let semilla = num("semilla", 1).max(0) as u64;
            let despues = g::variar(&antes, var, rejilla, (rel0, rel0 + largo), escala, semilla);
            let cambiadas = antes.len() - despues.iter().filter(|n| antes.contains(n)).count();
            let mut nuevas: Vec<(Note, bool)> = quedan.into_iter().map(|(n, _)| (n, false)).collect();
            nuevas.extend(despues.into_iter().map(|n| (n, !todas)));
            estado::con(|e| {
                e.paso(false);
                self.as_mut().poner(e, nuevas, true);
                e.avisar(format!("Variación {semilla}: {cambiadas} notas cambiaron o se quitaron"));
            });
            self.as_mut().redibujar();
            return;
        }
        let mut acordes_nuevos: Vec<(u64, u64, String)> = vec![];
        let nuevas: Vec<Note> = match tipo.as_str() {
            "euclideo" => {
                let patron = g::euclideo(num("pulsos", 3).max(0) as usize, num("pasos", 8).max(1) as usize, num("rotacion", 0).max(0) as usize);
                g::notas_euclideo(&patron, rejilla, largo, num("nota", 36).clamp(0, 127) as u8, fuerza, si("acento"))
            }
            "bajo" => {
                let acordes: Vec<(u64, u64, String)> = estado::con(|e| {
                    e.acordes
                        .borrow()
                        .iter()
                        .filter_map(|a| {
                            let (a0, a1) = ((a.inicio * sr) as i64 - ini as i64, (a.fin * sr) as i64 - ini as i64);
                            (a1 > 0 && a0 < largo as i64).then(|| (a0.max(0) as u64, (a1 as u64).min(largo), a.nombre.clone()))
                        })
                        .collect()
                });
                if acordes.is_empty() {
                    estado::con(|e| e.avisar("No hay acordes en la pista de acordes donde está la región (prueba «Progresión» con «escribir los acordes»)"));
                    return;
                }
                g::bajo(&acordes, num("estilo", 0).max(0) as usize, negra, fuerza)
            }
            "progresion" => {
                let cual = num("cual", 0).max(0) as usize;
                let menor = g::PROGRESIONES[cual.min(g::PROGRESIONES.len() - 1)].1;
                // Una progresión en menor sobre una escala mayor usa la relativa menor, y al revés.
                let tonica = escala.map_or(if menor { 9 } else { 0 }, |x| match (menor, x.tipo == 1) {
                    (true, false) => (x.raiz + 9) % 12,
                    (false, true) => (x.raiz + 3) % 12,
                    _ => x.raiz,
                });
                let (n, a) = g::progresion(tonica, cual, num("compases", 4).max(1) as usize, compas, negra, num("ritmo", 0).max(0) as usize, fuerza);
                acordes_nuevos = a;
                n
            }
            "relleno" => {
                let tiempos = g::LARGOS_RELLENO[(num("largoRelleno", 0).max(0) as usize).min(g::LARGOS_RELLENO.len() - 1)].1;
                g::relleno(largo, tiempos, negra, num("estiloRelleno", 0).max(0) as usize, fuerza, si("platillo"))
            }
            _ => return,
        };
        let cuantas = nuevas.len();
        // El relleno deja la región como estaba salvo el tramo que ocupa (si se pide limpiarlo).
        let tramo = if tipo == "relleno" && si("limpiar") {
            let tiempos = g::LARGOS_RELLENO[(num("largoRelleno", 0).max(0) as usize).min(g::LARGOS_RELLENO.len() - 1)].1;
            Some(((rel0 + largo) as f64 - tiempos * negra, (rel0 + largo) as f64))
        } else {
            None
        };
        let mut todas: Vec<(Note, bool)> = if si("reemplazar") { vec![] } else { v.into_iter().filter(|(n, _)| tramo.is_none_or(|(a, b)| (n.start as f64) < a || (n.start as f64) >= b)).map(|(n, _)| (n, false)).collect() };
        todas.extend(nuevas.into_iter().map(|n| (Note { start: n.start + rel0, ..n }, true)));
        estado::con(|e| {
            e.paso(false);
            self.as_mut().poner(e, todas, true);
            // La progresión también puede quedar en la pista de acordes.
            if si("acordes") && !acordes_nuevos.is_empty() {
                let (a0, a1) = (ini as f64 / sr, (ini as f64 + acordes_nuevos.last().map_or(0, |x| x.1) as f64) / sr);
                let mut ac = e.acordes.borrow_mut();
                ac.retain(|x| x.fin <= a0 || x.inicio >= a1);
                for (a, b, nombre) in &acordes_nuevos {
                    ac.push(nucleo::acordes::Acorde { inicio: (ini + a) as f64 / sr, fin: (ini + b) as f64 / sr, nombre: nombre.clone() });
                }
                ac.sort_by(|x, y| x.inicio.total_cmp(&y.inicio));
            }
            e.avisar(format!("{cuantas} notas generadas"));
        });
        self.as_mut().redibujar();
    }

    fn deshacer(mut self: Pin<&mut Self>) {
        estado::con(|e| e.deshacer());
        self.as_mut().redibujar();
    }

    fn lista_grooves(e: &Estado) -> Vec<nucleo::generar::Groove> {
        let mut v = nucleo::generar::grooves();
        if let Some(g) = e.groove.borrow().clone() {
            v.push(g);
        }
        v
    }

    fn grooves(&self) -> QString {
        let v = estado::con(Self::lista_grooves);
        QString::from(&v.iter().map(|g| g.nombre.clone()).collect::<Vec<_>>().join("\n"))
    }

    fn sacar_groove(self: Pin<&mut Self>) {
        let Some((v, origen, ..)) = estado::con(|e| self.notas(e)) else { return };
        let todas = !v.iter().any(|(_, s)| *s);
        let notas: Vec<(u64, u8)> = v.iter().filter(|(_, s)| todas || *s).map(|(n, _)| ((origen + n.start as i64).max(0) as u64, n.vel)).collect();
        estado::con(|e| {
            let negra = Self::sr(e) * 60.0 / e.bpm.get().max(1.0) as f64;
            let paso = self.rejilla_frames(e).unwrap_or(negra / 4.0);
            let (n, d) = e.metrica.get();
            let pasos = ((negra * 4.0 * n as f64 / d.max(1) as f64) / paso).round().max(1.0) as usize;
            match nucleo::generar::sacar_groove(&notas, paso, pasos, paso / negra) {
                Some(g) => {
                    *e.groove.borrow_mut() = Some(g);
                    e.avisar(format!("Groove sacado de {} notas: ya se puede aplicar a otras", notas.len()));
                }
                None => e.avisar("Hacen falta al menos dos notas para sacar un groove"),
            }
        });
    }

    fn sacar_groove_audio(self: Pin<&mut Self>) {
        estado::con(|e| {
            let sr = Self::sr(e);
            let negra = sr * 60.0 / e.bpm.get().max(1.0) as f64;
            let paso = self.rejilla_frames(e).unwrap_or(negra / 4.0);
            let (n, d) = e.metrica.get();
            let pasos = ((negra * 4.0 * n as f64 / d.max(1) as f64) / paso).round().max(1.0) as usize;
            let pistas = e.pistas.borrow();
            let Some(c) = pistas.iter().flat_map(|p| p.clips.iter()).find(|c| c.selected && c.buf().is_some()) else {
                drop(pistas);
                e.avisar("Elige una región de audio en el arreglo (con Ctrl+clic, junto a la región MIDI)");
                return;
            };
            let hecho = nucleo::edicion::tramo(c).and_then(|t| nucleo::generar::groove_de_audio(t, c.start, sr as f32, paso, pasos, paso / negra));
            drop(pistas);
            match hecho {
                Some(g) => {
                    let nombre = g.nombre.clone();
                    *e.groove.borrow_mut() = Some(g);
                    e.avisar(format!("{nombre}: ya se puede aplicar"));
                }
                None => e.avisar("No se encontraron al menos dos golpes en el audio"),
            }
        });
    }

    fn aplicar_groove(mut self: Pin<&mut Self>, i: i32, cantidad: f64) {
        let Some((mut v, origen, ..)) = estado::con(|e| self.notas(e)) else { return };
        let Some(g) = estado::con(|e| Self::lista_grooves(e).get(i.max(0) as usize).cloned()) else { return };
        let negra = estado::con(|e| Self::sr(e) * 60.0 / e.bpm.get().max(1.0) as f64);
        let todas = !v.iter().any(|(_, s)| *s);
        let c = (cantidad / 100.0).clamp(0.0, 1.0);
        for (n, s) in v.iter_mut() {
            if todas || *s {
                let abs = (origen + n.start as i64).max(0) as u64;
                let (t, vel) = g.aplicar(abs, n.vel, negra, c);
                n.start = (t as i64 - origen).max(0) as u64;
                n.vel = vel;
            }
        }
        estado::con(|e| {
            e.paso(false);
            self.as_mut().poner(e, v, true);
            e.avisar(format!("Groove «{}» aplicado al {:.0} %", g.nombre, c * 100.0));
        });
        self.as_mut().redibujar();
    }

    fn elegir_por(mut self: Pin<&mut Self>, criterio: &QString) {
        let c = criterio.to_string();
        let Some((v, origen, ..)) = estado::con(|e| self.notas(e)) else { return };
        let negra = estado::con(|e| Self::sr(e) * 60.0 / e.bpm.get().max(1.0) as f64);
        let antes: Vec<usize> = self.rust().elegidas.clone();
        let el_notas: Vec<Note> = antes.iter().filter_map(|&i| v.get(i).map(|x| x.0)).collect();
        // ¿Cae en un tiempo? (con un margen de 1/16 de tiempo)
        let en_tiempo = |n: &Note| {
            let f = (origen + n.start as i64) as f64 / negra;
            (f - f.round()).abs() < 1.0 / 16.0
        };
        let nuevas: Vec<usize> = match c.as_str() {
            "todas" => (0..v.len()).collect(),
            "ninguna" => vec![],
            "invertir" => (0..v.len()).filter(|i| !antes.contains(i)).collect(),
            "misma-altura" => (0..v.len()).filter(|&i| el_notas.iter().any(|n| n.key == v[i].0.key)).collect(),
            "mismo-largo" => (0..v.len()).filter(|&i| el_notas.iter().any(|n| n.len.abs_diff(v[i].0.len) <= (negra / 32.0) as u64)).collect(),
            "tiempos" => (0..v.len()).filter(|&i| en_tiempo(&v[i].0)).collect(),
            "contratiempos" => (0..v.len()).filter(|&i| !en_tiempo(&v[i].0)).collect(),
            "suaves" => (0..v.len()).filter(|&i| v[i].0.vel < 64).collect(),
            "fuertes" => (0..v.len()).filter(|&i| v[i].0.vel >= 64).collect(),
            "silenciadas" => (0..v.len()).filter(|&i| v[i].0.silenciada).collect(),
            "una-de-dos" => {
                // Entre las elegidas (o todas), una sí y una no, por orden de inicio.
                let mut base: Vec<usize> = if antes.is_empty() { (0..v.len()).collect() } else { antes.clone() };
                base.sort_by_key(|&i| (v[i].0.start, v[i].0.key));
                base.into_iter().step_by(2).collect()
            }
            _ => return,
        };
        let n = nuevas.len();
        self.as_mut().rust_mut().elegidas = nuevas;
        estado::con(|e| e.avisar(format!("{n} notas elegidas")));
        self.as_mut().redibujar();
    }

    /// Cuchilla: corta la nota en (x, y) en la rejilla más cercana (o donde se hizo clic).
    fn cortar_en(mut self: Pin<&mut Self>, x: f64, y: f64) {
        let Some((notas, origen, ..)) = estado::con(|e| self.notas(e)) else { return };
        let Some((i, _)) = self.nota_en(&notas, origen, x, y) else { return };
        let n = notas[i].0;
        let dentro = |f: f64| f > n.start as f64 + 1.0 && f < (n.start + n.len) as f64 - 1.0;
        // En la rejilla si cae dentro de la nota; si no, justo donde se hizo clic.
        let en_rejilla = estado::con(|e| self.ajustar(e, self.f_de(x), 0)) - origen as f64;
        let f = if dentro(en_rejilla) { en_rejilla } else { self.f_de(x) - origen as f64 };
        if !dentro(f) {
            return;
        }
        let corte = f as u64;
        if corte <= n.start || corte >= n.start + n.len {
            return;
        }
        let mut v: Vec<(Note, bool)> = notas.into_iter().map(|(n, _)| (n, false)).collect();
        v[i].0.len = corte - n.start;
        v.push((Note { start: corte, len: n.start + n.len - corte, ..n }, false));
        estado::con(|e| {
            e.paso(false);
            self.as_mut().poner(e, v, true);
        });
        self.as_mut().redibujar();
    }

    fn carril_prob(&self) -> bool {
        CARRILES.get(self.rust().carril.max(0) as usize).is_some_and(|c| c.1 == 1)
    }

    fn poner_prob_elegida(self: Pin<&mut Self>, v: i32) {
        let v = v.clamp(0, 100) as u8;
        self.cambiar_elegidas(|n| n.prob = v);
    }

    fn poner_azar_elegido(self: Pin<&mut Self>, v: i32) {
        let v = v.clamp(0, 64) as u8;
        self.cambiar_elegidas(|n| n.azar = v);
    }

    fn silenciar_elegidas(self: Pin<&mut Self>) {
        let Some((v, ..)) = estado::con(|e| self.notas(e)) else { return };
        let todas = v.iter().filter(|(_, s)| *s).all(|(n, _)| n.silenciada);
        self.cambiar_elegidas(|n| n.silenciada = !todas);
    }

    fn largos(&self) -> QString {
        QString::from(&LARGOS.iter().map(|l| l.0).collect::<Vec<_>>().join("\n"))
    }

    fn poner_fantasma(mut self: Pin<&mut Self>, si: bool) {
        self.as_mut().set_fantasma(si);
        self.as_mut().redibujar();
    }

    fn bucle_region(mut self: Pin<&mut Self>) {
        let Some((_, _, ini, largo)) = estado::con(|e| self.notas(e)) else { return };
        let on = estado::con(|e| {
            let m = e.motor.as_ref()?;
            use std::sync::atomic::Ordering::Relaxed;
            let ya = m.looping.load(Relaxed) && m.loop_start.load(Relaxed) == ini && m.loop_end.load(Relaxed) == ini + largo;
            if ya {
                m.looping.store(false, Relaxed);
            } else {
                m.loop_start.store(ini, Relaxed);
                m.loop_end.store(ini + largo, Relaxed);
                m.looping.store(true, Relaxed);
                if !(ini..ini + largo).contains(&m.pos.load(Relaxed)) {
                    m.pos.store(ini, Relaxed);
                }
            }
            e.avisar(if ya { "Bucle apagado" } else { "La región se repite en bucle" });
            e.tocar();
            Some(!ya)
        });
        self.as_mut().set_bucle(on.unwrap_or(false));
    }

    fn poner_seguir(mut self: Pin<&mut Self>, si: bool) {
        self.as_mut().set_seguir(si);
    }

    fn ver_todo(self: Pin<&mut Self>) {
        self.encuadrar(u64::MAX);
    }

    fn ver_comienzo(mut self: Pin<&mut Self>) {
        // Se hace en el próximo `actualizar`, cuando ya tomó la región nueva y su tamaño.
        self.as_mut().rust_mut().ver_comienzo = true;
    }

    /// Ajusta la vista a las notas, con `tope` frames a lo largo como mucho.
    fn encuadrar(mut self: Pin<&mut Self>, tope: u64) {
        let Some((v, _, ini, largo)) = estado::con(|e| self.notas(e)) else { return };
        let ancho = (self.width() - TECLADO).max(100.0);
        let largo = (largo as u64).clamp(1, tope) as f64;
        self.as_mut().rust_mut().zoom = (ancho / (largo * 1.06)).clamp(1e-5, 1.0);
        self.as_mut().rust_mut().desde = ini as f64 - largo * 0.03;
        let (lo, hi) = v.iter().fold((i32::MAX, i32::MIN), |(a, b), (n, _)| (a.min(n.key as i32), b.max(n.key as i32)));
        if lo <= hi {
            let filas = self.fila_de(hi) - self.fila_de(lo) + 4.0;
            let fila = (self.alto_notas() / filas).clamp(6.0, 22.0);
            self.as_mut().rust_mut().fila = fila;
            let a = self.fila_de(hi) + 2.0;
            self.as_mut().rust_mut().arriba = a;
        }
        self.as_mut().redibujar();
    }

    fn poner_herramienta(mut self: Pin<&mut Self>, h: i32) {
        self.as_mut().set_herramienta(h.clamp(0, 3));
        let c = match h { 1 => 2, 2 => 13, 3 => 3, _ => 0 };
        self.as_mut().set_cursor(c);
    }

    /// Goma: borra la nota que está en (x, y), si hay.
    fn borrar_en(mut self: Pin<&mut Self>, x: f64, y: f64) {
        let Some((notas, origen, ..)) = estado::con(|e| self.notas(e)) else { return };
        let Some((i, _)) = self.nota_en(&notas, origen, x, y) else { return };
        let v: Vec<(Note, bool)> = notas.into_iter().enumerate().filter(|(j, _)| *j != i).map(|(_, x)| x).collect();
        estado::con(|e| self.as_mut().poner(e, v, false));
        self.as_mut().redibujar();
    }

    /// Lápiz: una nota nueva en (x, y), pegada a la rejilla y del largo de la última dibujada;
    /// suena y queda tomada por su final para alargarla arrastrando.
    fn dibujar_en(mut self: Pin<&mut Self>, x: f64, y: f64) {
        let Some((notas, origen, ini, _)) = estado::con(|e| self.notas(e)) else { return };
        let (rejilla, f) = estado::con(|e| (self.rejilla_frames(e), self.f_de(x)));
        let rel0 = ini as f64 - origen as f64;
        let rel = match rejilla {
            Some(r) => rel0 + ((f - origen as f64 - rel0) / r).floor() * r,
            None => f - origen as f64,
        }
        .max(0.0) as u64;
        let largo = if self.rust().largo_ultimo > 0 { self.rust().largo_ultimo } else { estado::con(|e| rejilla.unwrap_or(Self::sr(e) * 60.0 / e.bpm.get().max(1.0) as f64 / 4.0)) as u64 };
        let k = self.en_escala(self.k_de(y));
        let nueva = Note::new(rel, largo.max(16), k, 100);
        let mut v: Vec<(Note, bool)> = notas.into_iter().map(|(n, _)| (n, false)).collect();
        v.push((nueva, true));
        v.sort_by_key(|(n, _)| (n.start, n.key));
        let ancla = v.iter().position(|(n, s)| *s && n.start == nueva.start && n.key == k).unwrap_or(0);
        estado::con(|e| {
            e.paso(false);
            e.nota(k, 100);
            self.as_mut().poner(e, v.clone(), false);
        });
        let f0 = self.f_de(x);
        self.as_mut().rust_mut().arrastre = Some(Arrastre::Notas { antes: v, ancla, zona: Zona::Fin, f0, k0: k as i32, ultima: k, copia: false });
        self.as_mut().redibujar();
    }

    /// Las otras regiones MIDI elegidas en el arreglo (pista, región, inicio).
    fn otras_regiones(&self, e: &Estado) -> Vec<(usize, usize, u64)> {
        let actual = self.rust().region;
        let mut v = vec![];
        for (k, p) in e.pistas.borrow().iter().enumerate() {
            for (j, c) in p.clips.iter().enumerate() {
                if c.selected && c.notes().is_some() && Some((k, j)) != actual {
                    v.push((k, j, c.start));
                }
            }
        }
        v
    }

    /// Si en (x, y) hay una nota de otra región elegida, pasa a editar esa región.
    fn cambiar_a_otra_region(mut self: Pin<&mut Self>, x: f64, y: f64) -> bool {
        let tecla = self.k_de(y);
        let f = self.f_de(x);
        let hallada = estado::con(|e| {
            let pistas = e.pistas.borrow();
            self.otras_regiones(e).into_iter().find_map(|(k, j, _)| {
                let c = pistas.get(k)?.clips.get(j)?;
                let o = c.origin();
                c.notes()?.iter().find(|n| n.key as i32 == tecla && f >= (o + n.start as i64) as f64 && f <= (o + (n.start + n.len) as i64) as f64).map(|n| (k, j, n.start, n.key))
            })
        });
        let Some((k, j, inicio, nota)) = hallada else { return false };
        self.as_mut().rust_mut().cambio_suave = Some((inicio, nota));
        estado::con(|e| {
            e.region.set(Some((k, j)));
            e.elegida.set(Some(k));
            e.tocar();
        });
        true
    }

    /// Suma a lo elegido las notas con altura entre `ka` y `kb`.
    fn elegir_teclas(mut self: Pin<&mut Self>, ka: i32, kb: i32) {
        let Some((notas, ..)) = estado::con(|e| self.notas(e)) else { return };
        let mut el = self.rust().elegidas.clone();
        for (i, (n, _)) in notas.iter().enumerate() {
            if (ka..=kb).contains(&(n.key as i32)) && !el.contains(&i) {
                el.push(i);
            }
        }
        self.as_mut().rust_mut().elegidas = el;
    }

    /// Arma las filas de la vista plegada (o ninguna) y mantiene la nota de arriba.
    fn armar_filas(mut self: Pin<&mut Self>) {
        let arriba = self.nota_de_fila(self.rust().arriba.round() as i32);
        let filas: Vec<i32> = match (self.rust().pliegue, self.rust().escala_vista) {
            (1, Some(x)) => (0..128).filter(|&k| x.tiene(k)).collect(),
            (2, _) => {
                let mut v: Vec<i32> = estado::con(|e| self.notas(e)).map(|(n, ..)| n.iter().map(|(n, _)| n.key as i32).collect()).unwrap_or_default();
                v.sort_unstable();
                v.dedup();
                v
            }
            _ => vec![],
        };
        self.as_mut().rust_mut().filas = filas;
        let a = self.fila_de(arriba);
        self.as_mut().rust_mut().arriba = a;
        self.as_mut().redibujar();
    }

    fn poner_escala(mut self: Pin<&mut Self>, raiz: i32, tipo: i32) {
        let x = (raiz >= 0).then(|| nucleo::escalas::Escala { raiz: raiz.clamp(0, 11) as u8, tipo: tipo.clamp(0, nucleo::escalas::ESCALAS.len() as i32 - 1) as u8 });
        estado::con(|e| {
            e.escala.set(x);
            engine::midi_fx::poner_escala_cancion(x.map(|x| (x.raiz, x.tipo)));
            e.cambio();
            e.avisar(x.map_or("Sin escala".into(), |x| format!("Escala: {}", x.nombre())));
        });
        self.as_mut().rust_mut().escala_vista = None;
        let s = self.rust().segundos;
        self.as_mut().actualizar(s);
    }

    fn escala_de_acordes(mut self: Pin<&mut Self>) {
        let acordes: Vec<String> = estado::con(|e| e.acordes.borrow().iter().map(|a| a.nombre.clone()).collect());
        if acordes.is_empty() {
            estado::con(|e| e.avisar("No hay acordes en la pista de acordes"));
            return;
        }
        let (t, menor) = nucleo::asistente::tonalidad(&acordes);
        let (raiz, tipo) = if menor { ((t + 9) % 12, 1) } else { (t, 0) };
        self.as_mut().poner_escala(raiz as i32, tipo);
    }

    fn escalas(&self) -> QString {
        QString::from(&nucleo::escalas::ESCALAS.iter().map(|e| e.0).collect::<Vec<_>>().join("\n"))
    }

    fn escala_actual(&self) -> QString {
        let x = estado::con(|e| e.escala.get());
        QString::from(&x.map_or("-1,0".to_string(), |x| format!("{},{}", x.raiz, x.tipo)))
    }

    fn poner_plegar(self: Pin<&mut Self>, si: bool) {
        self.poner_pliegue(if si { 1 } else { 0 });
    }

    fn poner_pliegue(mut self: Pin<&mut Self>, modo: i32) {
        let modo = modo.clamp(0, 2);
        self.as_mut().set_pliegue(modo);
        self.as_mut().set_plegar(modo != 0);
        if modo == 1 && self.rust().escala_vista.is_none() {
            estado::con(|e| e.avisar("Elige una escala para plegar las filas"));
        }
        self.as_mut().armar_filas();
    }

    fn poner_carril(mut self: Pin<&mut Self>, i: i32) {
        let i = i.clamp(0, CARRILES.len() as i32 - 1);
        self.as_mut().set_carril(i);
        self.as_mut().redibujar();
    }

    fn poner_cc_libre(mut self: Pin<&mut Self>, n: i32) {
        self.as_mut().set_cc_libre(n.clamp(0, 127));
        self.as_mut().redibujar();
    }

    fn carriles(&self) -> QString {
        QString::from(&CARRILES.iter().map(|c| c.0).collect::<Vec<_>>().join("\n"))
    }

    /// Si alguna nota pasa el final de la región, la región crece hasta el compás siguiente (las
    /// notas dibujadas afuera sonarían, si no, nunca).
    fn crecer_region(&self, e: &Estado, v: &[(Note, bool)]) {
        let Some((k, j)) = self.rust().region else { return };
        let (n, d) = e.metrica.get();
        let compas = (Self::sr(e) * 60.0 / e.bpm.get().max(1.0) as f64 * 4.0 * n as f64 / d.max(1) as f64).max(1.0) as u64;
        if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            let fin = v.iter().map(|(x, _)| (c.origin() + (x.start + x.len) as i64).max(0) as u64).max().unwrap_or(0);
            if fin > c.end() {
                let rel = fin - c.start;
                c.len = rel.div_ceil(compas) * compas;
            }
        }
    }

    /// Escribe las notas en la región (en orden) y recuerda cuáles quedan elegidas.
    fn poner(mut self: Pin<&mut Self>, e: &Estado, mut v: Vec<(Note, bool)>, rehacer: bool) {
        let Some((k, j)) = self.rust().region else { return };
        v.sort_by_key(|(n, _)| (n.start, n.key));
        self.as_mut().rust_mut().elegidas = v.iter().enumerate().filter(|(_, (_, s))| *s).map(|(i, _)| i).collect();
        self.crecer_region(e, &v);
        let notas: Vec<Note> = v.into_iter().map(|(n, _)| n).collect();
        if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            c.src = engine::Source::Midi(Arc::new(notas));
        }
        e.cambios.set(true);
        if rehacer {
            e.reconstruir();
        } else {
            e.tocar();
        }
    }

    fn redibujar(mut self: Pin<&mut Self>) {
        let r = QRect::new(0, 0, self.width().ceil() as i32, self.height().ceil() as i32);
        self.as_mut().update(&r);
    }

    fn actualizar(mut self: Pin<&mut Self>, segundos: f64) {

        let _medir = crate::medir::Medir::new("pianoroll");
        let (region, version, titulo) = estado::con(|e| {
            let r = region_de(e);
            let t = r.and_then(|(k, _)| e.pistas.borrow().get(k).map(|p| p.nombre.clone())).unwrap_or_default();
            (r, e.version.get(), t)
        });
        if region != self.rust().region && let Some((inicio, tecla)) = self.as_mut().rust_mut().cambio_suave.take() {
            // Se pasó a otra región con un clic: la vista queda y se elige la nota tocada.
            self.as_mut().rust_mut().region = region;
            let i = estado::con(|e| self.notas(e)).and_then(|(v, ..)| v.iter().position(|(n, _)| n.start == inicio && n.key == tecla));
            self.as_mut().rust_mut().elegidas = i.into_iter().collect();
            self.as_mut().redibujar();
        } else if region != self.rust().region {
            self.as_mut().rust_mut().region = region;
            self.as_mut().rust_mut().elegidas.clear();
            // Al cambiar de región, la vista va a su comienzo y a sus notas.
            if let Some(datos) = estado::con(|e| self.notas(e)) {
                let (v, _, start, _) = datos;
                let sr = estado::con(Self::sr);
                let ancho = (self.width() - TECLADO).max(100.0);
                self.as_mut().rust_mut().desde = start as f64 - sr * 0.1;
                self.as_mut().rust_mut().zoom = ancho / (sr * 8.0);
                if let Some(max) = v.iter().map(|(n, _)| n.key).max() {
                    let a = self.fila_de(max as i32) + 4.0;
                    self.as_mut().rust_mut().arriba = a;
                }
            }
            self.as_mut().redibujar();
        }
        if self.rust().ver_comienzo && self.height() > 0.0 {
            self.as_mut().rust_mut().ver_comienzo = false;
            let sr = estado::con(|e| e.sr()) as u64;
            self.as_mut().encuadrar(12 * sr);
        }
        if *self.hay() != region.is_some() {
            self.as_mut().set_hay(region.is_some());
        }
        // La escala de la canción (puede cambiar desde otro lado).
        let escala = estado::con(|e| e.escala.get());
        if escala != self.rust().escala_vista {
            self.as_mut().rust_mut().escala_vista = escala;
            self.as_mut().set_escala(QString::from(&escala.map(|x| x.nombre()).unwrap_or_default()));
            self.as_mut().armar_filas();
        }
        if self.titulo().to_string() != titulo {
            self.as_mut().set_titulo(QString::from(&titulo));
        }
        // ¿Repite el bucle esta región?
        let en_bucle = estado::con(|e| {
            use std::sync::atomic::Ordering::Relaxed;
            let (k, j) = self.rust().region?;
            let c = e.pistas.borrow().get(k)?.clips.get(j).map(|c| (c.start, c.end()))?;
            let m = e.motor.as_ref()?;
            Some(m.looping.load(Relaxed) && m.loop_start.load(Relaxed) == c.0 && m.loop_end.load(Relaxed) == c.1)
        })
        .unwrap_or(false);
        if *self.bucle() != en_bucle {
            self.as_mut().set_bucle(en_bucle);
        }
        // La barra de la nota: qué hay elegido.
        let info = estado::con(|e| self.info_de(e));
        if self.info().to_string() != info {
            self.as_mut().set_info(QString::from(&info));
        }
        // Seguir el cursor: mientras suena (o se escribe por pasos), la vista pasa de página.
        let (sonando, pasos, sr) = estado::con(|e| (e.motor.as_ref().is_some_and(|m| m.playing.load(std::sync::atomic::Ordering::Relaxed)), e.pasos.get(), Self::sr(e)));
        if (self.rust().seguir && sonando) || pasos.is_some() {
            let f = pasos.map_or(segundos * sr, |p| p as f64);
            let x = self.x_de(f);
            if x > self.width() - 30.0 || x < TECLADO {
                let desde = f - (self.width() - TECLADO) * 0.1 / self.rust().zoom;
                self.as_mut().rust_mut().desde = desde;
                self.as_mut().redibujar();
            }
        }
        // Por pasos: la última nota escrita a la vista (arriba o abajo).
        if pasos.is_some() && version != self.rust().pintada
            && let Some((v, ..)) = estado::con(|e| self.notas(e))
            && let Some(ultima) = v.iter().map(|(n, _)| n).max_by_key(|n| n.start)
        {
            let y = self.y_de(ultima.key as i32);
            if y < REGLA || y > REGLA + self.alto_notas() - self.rust().fila {
                let filas = self.alto_notas() / self.rust().fila;
                let a = self.fila_de(ultima.key as i32) + filas / 2.0;
                self.as_mut().rust_mut().arriba = a;
            }
        }
        // Plegada a las notas usadas: las filas siguen a las notas.
        if self.rust().pliegue == 2 && version != self.rust().pintada {
            self.as_mut().armar_filas();
        }
        let antes = self.rust().segundos;
        if version != self.rust().pintada {
            self.as_mut().rust_mut().pintada = version;
            self.as_mut().rust_mut().segundos = segundos;
            self.as_mut().redibujar();
        } else if (segundos - antes).abs() > 1e-4 {
            // Solo se movió el cursor: se repinta la franja entre donde estaba y donde está.
            self.as_mut().rust_mut().segundos = segundos;
            let (a, b) = (self.x_de(antes * sr), self.x_de(segundos * sr));
            let (a, b) = (a.min(b).max(0.0).floor() - 3.0, a.max(b).min(self.width()).ceil() + 4.0);
            if b > a {
                let r = QRect::new(a as i32, 0, (b - a) as i32, self.height().ceil() as i32);
                self.as_mut().update(&r);
            }
        }
    }

    unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter) {

        let _medir = crate::medir::Medir::new("pianoroll.paint");
        let Some(mut p) = (unsafe { Pintor::de(painter) }) else { return };
        let (w, h) = (self.width(), self.height());
        estado::con(|e| self.pintar(&mut p, e, w, h));
    }

    fn pintar(&self, p: &mut Pintor, e: &Estado, w: f64, h: f64) {
        p.suave(false);
        p.rect(0.0, 0.0, w, h, 0xFF141414);
        let Some((notas, origen, start, len)) = self.notas(e) else {
            p.texto(0.0, 0.0, w, h, "Elige una región MIDI en el arreglo", 0xFF8A8A8A, 13.0, pt::NORMAL, pt::CENTRO);
            return;
        };
        let color = e.pistas.borrow().get(self.rust().region.map_or(0, |r| r.0)).map_or(ACENTO, |p| opaco(p.color));
        let ah = self.alto_notas();
        let fila = self.rust().fila;
        // Filas: las negras más oscuras, línea en cada Do.
        p.guardar();
        p.recortar(TECLADO, REGLA, w - TECLADO, ah);
        let (k_arriba, k_abajo) = (self.k_de(REGLA), self.k_de(REGLA + ah));
        let escala = self.rust().escala_vista;
        for k in ((k_abajo - 1).max(0)..=(k_arriba + 1).min(127)).filter(|&k| self.visible(k)) {
            let y = self.y_de(k);
            // Con escala: las de la escala más claras y la tónica con un tinte del acento.
            let fondo = match escala {
                Some(x) if x.es_raiz(k) => 0xFF2B241D,
                Some(x) if x.tiene(k) => 0xFF222222,
                Some(_) => 0xFF151515,
                None if es_negra(k) => 0xFF181818,
                None => 0xFF1D1D1D,
            };
            p.rect(TECLADO, y, w - TECLADO, fila, fondo);
            if k % 12 == 0 {
                p.rect(TECLADO, y + fila - 1.0, w - TECLADO, 1.0, 0xFF2E2E2E);
            }
        }
        // La región: lo que queda fuera, más oscuro.
        let (x0, x1) = (self.x_de(start as f64), self.x_de((start + len) as f64));
        p.rect(TECLADO, REGLA, (x0 - TECLADO).max(0.0), ah, 0x88000000);
        p.rect(x1, REGLA, (w - x1).max(0.0), ah, 0x88000000);
        // Rejilla: compases, tiempos y el paso.
        let sr = Self::sr(e);
        let (n, d) = e.metrica.get();
        let tiempo = 60.0 / e.bpm.get() as f64 * 4.0 / d as f64 * sr;
        let compas = tiempo * n as f64;
        let paso = self.rejilla_frames(e).unwrap_or(tiempo / 4.0);
        let (f0, f1) = (self.rust().desde, self.f_de(w));
        for (dur, alfa, minimo) in [(paso, 0.04, 6.0), (tiempo, 0.07, 6.0), (compas, 0.14, 3.0)] {
            if dur * self.rust().zoom < minimo {
                continue;
            }
            let mut i = (f0 / dur).floor().max(0.0);
            while i * dur <= f1 {
                p.rect(self.x_de(i * dur).round(), REGLA, 1.0, ah, con_alfa(0xFFFFFFFF, alfa));
                i += 1.0;
            }
        }
        // Notas fantasma: las de las otras pistas, en gris de fondo.
        if self.rust().fantasma {
            let propia = self.rust().region.map(|r| r.0);
            for (k, pista) in e.pistas.borrow().iter().enumerate() {
                if Some(k) == propia {
                    continue;
                }
                for c in pista.clips.iter().filter(|c| c.end() as f64 >= f0 && c.start as f64 <= f1) {
                    let Some(ns) = c.notes() else { continue };
                    let o = c.origin();
                    for n in ns.iter() {
                        let a = o + n.start as i64;
                        if a < c.start as i64 || a >= c.end() as i64 || !self.visible(n.key as i32) {
                            continue;
                        }
                        let (gx0, gx1) = (self.x_de(a as f64), self.x_de((a + n.len as i64).min(c.end() as i64) as f64));
                        if gx1 < TECLADO || gx0 > w {
                            continue;
                        }
                        p.rect(gx0, self.y_de(n.key as i32) + 2.0, (gx1 - gx0).max(2.0), fila - 4.0, 0x30FFFFFF);
                    }
                }
            }
        }
        // Las otras regiones MIDI elegidas en el arreglo: sus notas, con el color de su pista
        // (un clic en una de ellas pasa a editar esa región).
        for (k, j, c) in self.otras_regiones(e) {
            let tinta = e.pistas.borrow().get(k).map_or(ACENTO, |p| opaco(p.color));
            let pistas = e.pistas.borrow();
            let Some(clip) = pistas.get(k).and_then(|p| p.clips.get(j)) else { continue };
            let _ = c;
            let o = clip.origin();
            for n in clip.notes().map(|v| v.as_slice()).unwrap_or(&[]) {
                let a = o + n.start as i64;
                if !self.visible(n.key as i32) {
                    continue;
                }
                let (gx0, gx1) = (self.x_de(a as f64), self.x_de((a + n.len as i64) as f64));
                if gx1 < TECLADO || gx0 > w {
                    continue;
                }
                p.redondo(gx0, self.y_de(n.key as i32) + 1.0, (gx1 - gx0).max(3.0), fila - 2.0, 2.0, con_alfa(tinta, 0.45), con_alfa(tinta, 0.9), 1.0);
            }
        }
        // Notas.
        p.suave(true);
        for (nota, elegida) in &notas {
            let a = origen + nota.start as i64;
            let (nx0, nx1) = (self.x_de(a as f64), self.x_de((a + nota.len as i64) as f64));
            if nx1 < TECLADO || nx0 > w {
                continue;
            }
            let y = self.y_de(nota.key as i32);
            // El color va de oscuro (suave) a claro (fuerte).
            // Silenciada: gris. Con probabilidad: más transparente cuanto menos suena, y el %.
            let tinta = if nota.silenciada {
                0xFF3C3C3C
            } else {
                let t = mezcla(mezcla(0xFF202020, color, 0.55), mezcla(color, 0xFFFFFFFF, 0.35), nota.vel as f64 / 127.0);
                if nota.prob < 100 { mezcla(0xFF1A1A1A, t, 0.35 + 0.65 * nota.prob as f64 / 100.0) } else { t }
            };
            let ancho = (nx1 - nx0).max(3.0);
            p.redondo(nx0, y + 0.5, ancho, fila - 1.0, 2.0, tinta, if *elegida { 0xFFFFFFFF } else { 0xAA000000 }, if *elegida { 1.5 } else { 1.0 });
            if nota.prob < 100 && !nota.silenciada && ancho > 26.0 && fila >= 9.0 {
                p.texto(nx0 + 3.0, y, ancho - 4.0, fila, &format!("{}%", nota.prob), 0xDDFFFFFF, (fila - 3.0).min(9.0), pt::NORMAL, pt::IZQ | pt::CENTRO_V);
            }
        }
        // Cursor.
        let xc = self.x_de(self.rust().segundos * sr);
        p.suave(false);
        if xc >= TECLADO {
            p.rect(xc.round(), REGLA, 1.5, ah, ACENTO);
        }
        // Rectángulo de selección.
        if let Some(Arrastre::Rectangulo { x0, y0, x1, y1, .. }) = &self.rust().arrastre {
            p.rect(x0.min(*x1), y0.min(*y1), (x1 - x0).abs(), (y1 - y0).abs(), 0x30FFFFFF);
        }
        p.restaurar();
        // Regla de compases.
        p.suave(false);
        p.rect(0.0, 0.0, w, REGLA, 0xFF1B1B1B);
        let mut i = (f0 / compas).floor().max(0.0);
        while i * compas <= f1 {
            let x = self.x_de(i * compas);
            if x >= TECLADO {
                p.rect(x.round(), 8.0, 1.0, REGLA - 8.0, 0xFF5A5A5A);
                p.texto(x + 3.0, 0.0, 40.0, REGLA, &format!("{}", i as i64 + 1), 0xFF9A9A9A, 10.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
            }
            i += 1.0;
        }
        // Teclado.
        p.guardar();
        p.recortar(0.0, REGLA, TECLADO, ah);
        for k in ((k_abajo - 1).max(0)..=(k_arriba + 1).min(127)).filter(|&k| self.visible(k)) {
            let y = self.y_de(k);
            let negra = es_negra(k);
            let suena = matches!(self.rust().arrastre, Some(Arrastre::Tecla(t)) if t as i32 == k) || matches!(&self.rust().arrastre, Some(Arrastre::Teclas { suena, .. }) if *suena as i32 == k);
            p.rect(0.0, y, TECLADO, fila, if suena { ACENTO } else if negra { 0xFF1A1A1A } else { 0xFFE6E6E6 });
            p.rect(0.0, y + fila - 1.0, TECLADO, 1.0, 0xFF8A8A8A);
            let plegada = !self.rust().filas.is_empty();
            if (k % 12 == 0 || plegada) && fila >= 9.0 {
                let nombre = if plegada { format!("{}{}", nucleo::escalas::NOTAS[k as usize % 12], k / 12 - 1) } else { format!("C{}", k / 12 - 1) };
                let tinta = if escala.is_some_and(|x| x.es_raiz(k)) { ACENTO } else { 0xFF555555 };
                p.texto(4.0, y, TECLADO - 8.0, fila, &nombre, tinta, (fila - 2.0).min(10.0), pt::NORMAL, pt::DER | pt::CENTRO_V);
            }
        }
        p.restaurar();
        p.rect(TECLADO - 1.0, REGLA, 1.0, ah, 0xFF000000);
        // Carril de velocidades.
        let vy = REGLA + ah;
        p.rect(0.0, vy, w, VELOCIDADES, 0xFF171717);
        p.rect(0.0, vy, w, 1.0, 0xFF000000);
        let nombre_carril = match CARRILES.get(self.rust().carril.max(0) as usize) {
            Some((_, 0xB0, 255)) => format!("CC {}", self.rust().cc_libre),
            Some((n, _, _)) => n.split(" (").next().unwrap_or("").to_string(),
            None => "Velocidad".into(),
        };
        p.texto(6.0, vy + 4.0, TECLADO - 10.0, 14.0, &nombre_carril, 0xFF7A7A7A, 9.5, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        p.suave(true);
        if let Some((tipo, num)) = self.control_carril() {
            // Carril de un control: el valor queda hasta el punto siguiente (escalones).
            let maximo = Self::maximo(tipo);
            let y_de = |v: u16| vy + VELOCIDADES - 4.0 - (VELOCIDADES - 10.0) * v as f64 / maximo;
            if tipo == 0xE0 {
                p.linea(TECLADO, y_de(8192), w, y_de(8192), 0xFF2A2A2A, 1.0);
            }
            if let Some((cs, origen_c, ini, fin)) = estado::con(|e| self.controles(e)) {
                let suyos: Vec<&engine::Control> = cs.iter().filter(|c| c.tipo == tipo && (tipo != 0xB0 || c.num == num)).collect();
                let x_fin = self.x_de(fin as f64).min(w);
                for (i, c) in suyos.iter().enumerate() {
                    let x = self.x_de((origen_c + c.at as i64) as f64).max(self.x_de(ini as f64));
                    let x2 = suyos.get(i + 1).map_or(x_fin, |s| self.x_de((origen_c + s.at as i64) as f64));
                    let y = y_de(c.valor);
                    p.rect(x, y, (x2 - x).max(1.0), vy + VELOCIDADES - 4.0 - y, (color & 0x00FF_FFFF) | 0x3000_0000);
                    p.linea(x, y, x2, y, color, 1.5);
                    if let Some(s) = suyos.get(i + 1) {
                        p.linea(x2, y, x2, y_de(s.valor), color, 1.0);
                    }
                    p.circulo(x, y, 2.5, color, 0, 0.0);
                }
            }
            return;
        }
        for (nota, elegida) in &notas {
            let x = self.x_de((origen + nota.start as i64) as f64);
            if x < TECLADO || x > w {
                continue;
            }
            let valor = if self.carril_prob() { nota.prob as f64 * 127.0 / 100.0 } else { nota.vel as f64 };
            let alto = (VELOCIDADES - 10.0) * valor / 127.0;
            let c = if *elegida { 0xFFFFFFFF } else { color };
            p.linea(x + 1.0, vy + VELOCIDADES - 4.0, x + 1.0, vy + VELOCIDADES - 4.0 - alto, c, 2.0);
            p.circulo(x + 1.0, vy + VELOCIDADES - 4.0 - alto, 2.5, c, 0, 0.0);
        }
    }

    /// La nota bajo (x, y) y qué parte de ella.
    fn nota_en(&self, notas: &[(Note, bool)], origen: i64, x: f64, y: f64) -> Option<(usize, Zona)> {
        let k = self.k_de(y);
        notas.iter().enumerate().rev().find_map(|(i, (n, _))| {
            if n.key as i32 != k {
                return None;
            }
            let a = origen + n.start as i64;
            let (x0, x1) = (self.x_de(a as f64), self.x_de((a + n.len as i64) as f64));
            (x >= x0 - 1.0 && x <= x1 + 1.0).then(|| {
                let b = BORDE.min((x1 - x0) / 3.0);
                (i, if x - x0 <= b { Zona::Inicio } else if x1 - x <= b { Zona::Fin } else { Zona::Mover })
            })
        })
    }

    fn velocidad_de(&self, y: f64) -> u8 {
        let vy = REGLA + self.alto_notas();
        ((vy + VELOCIDADES - 4.0 - y) / (VELOCIDADES - 10.0) * 127.0).round().clamp(1.0, 127.0) as u8
    }

    fn presionar(mut self: Pin<&mut Self>, x: f64, y: f64, mods: i32) {
        let ah = self.alto_notas();
        if y < REGLA {
            // Regla: lleva el cursor.
            let f = self.f_de(x).max(0.0);
            estado::con(|e| {
                if let Some(m) = &e.motor {
                    m.pos.store(f as u64, std::sync::atomic::Ordering::Relaxed);
                }
            });
            return;
        }
        if x < TECLADO && y < REGLA + ah {
            // Teclado: suena y elige todas las notas de esa altura (Mayús o Ctrl: se suman).
            let k = self.k_de(y).clamp(0, 127) as u8;
            estado::con(|e| e.nota(k, 100));
            let base = if mods & (CTRL | MAYUS) != 0 { self.rust().elegidas.clone() } else { vec![] };
            self.as_mut().rust_mut().arrastre = Some(Arrastre::Teclas { suena: k, k0: k as i32, base });
            self.as_mut().elegir_teclas(k as i32, k as i32);
            self.as_mut().redibujar();
            return;
        }
        let Some((notas, origen, _, _)) = estado::con(|e| self.notas(e)) else { return };
        // Carril de un control: dibujar (Alt: borrar).
        if y >= REGLA + ah && self.control_carril().is_some() {
            estado::con(|e| e.paso(false));
            let f = self.f_de(x);
            let tipo = self.control_carril().map_or(0xB0, |c| c.0);
            let linea = (mods & MAYUS != 0).then(|| (f, self.valor_de(y, tipo) as f64));
            self.as_mut().rust_mut().arrastre = Some(Arrastre::Control { antes: f, borrar: mods & ALT != 0, desde: linea, curva: mods & CTRL != 0 });
            self.as_mut().arrastrar(x, y, mods);
            return;
        }
        // Carril de velocidades.
        if y >= REGLA + ah {
            let cuales = {
                let el = &self.rust().elegidas;
                // El palito más cercano (y, si estaba elegido, todas las elegidas).
                let cerca = notas.iter().enumerate().map(|(i, (n, _))| (i, (self.x_de((origen + n.start as i64) as f64) - x).abs())).filter(|(_, dx)| *dx <= 5.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i);
                cerca.map(|i| if el.contains(&i) { el.clone() } else { vec![i] })
            };
            estado::con(|e| e.paso(false));
            self.as_mut().rust_mut().arrastre = Some(Arrastre::Velocidad { cuales });
            self.as_mut().arrastrar(x, y, mods);
            return;
        }
        // Goma: borra lo que toca (arrastrando, todo lo que pasa).
        if self.rust().herramienta == 2 {
            estado::con(|e| e.paso(false));
            self.as_mut().rust_mut().arrastre = Some(Arrastre::Goma);
            self.as_mut().borrar_en(x, y);
            return;
        }
        // Cuchilla: corta la nota en la rejilla.
        if self.rust().herramienta == 3 {
            self.as_mut().cortar_en(x, y);
            return;
        }
        // Lápiz en un lugar vacío: una nota nueva que se alarga arrastrando.
        if self.rust().herramienta == 1 && self.nota_en(&notas, origen, x, y).is_none() {
            self.as_mut().dibujar_en(x, y);
            return;
        }
        // Alt sobre una nota: se arrastra una copia de lo elegido.
        if mods & ALT != 0
            && let Some((i, _)) = self.nota_en(&notas, origen, x, y)
        {
            let mut el = self.rust().elegidas.clone();
            if !el.contains(&i) {
                el = vec![i];
            }
            let mut antes: Vec<(Note, bool)> = notas.iter().map(|(n, _)| (*n, false)).collect();
            let mut ancla = 0;
            for &j in &el {
                if j == i {
                    ancla = antes.len();
                }
                antes.push((notas[j].0, true));
            }
            let k = notas[i].0.key;
            estado::con(|e| {
                e.paso(false);
                e.nota(k, notas[i].0.vel.max(60));
            });
            let f0 = self.f_de(x);
            self.as_mut().rust_mut().arrastre = Some(Arrastre::Notas { antes, ancla, zona: Zona::Mover, f0, k0: self.k_de(y), ultima: k, copia: true });
            return;
        }
        // Una nota de otra región elegida: se pasa a editar esa región.
        if self.nota_en(&notas, origen, x, y).is_none() && self.as_mut().cambiar_a_otra_region(x, y) {
            return;
        }
        match self.nota_en(&notas, origen, x, y) {
            Some((i, zona)) => {
                let mut elegidas = self.rust().elegidas.clone();
                if mods & (CTRL | MAYUS) != 0 {
                    if let Some(p) = elegidas.iter().position(|&j| j == i) {
                        elegidas.remove(p);
                    } else {
                        elegidas.push(i);
                    }
                } else if !elegidas.contains(&i) {
                    elegidas = vec![i];
                }
                self.as_mut().rust_mut().elegidas = elegidas.clone();
                let antes: Vec<(Note, bool)> = notas.iter().enumerate().map(|(j, (n, _))| (*n, elegidas.contains(&j))).collect();
                let k = notas[i].0.key;
                estado::con(|e| {
                    e.paso(false);
                    e.nota(k, notas[i].0.vel.max(60));
                });
                let f0 = self.f_de(x);
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Notas { antes, ancla: i, zona, f0, k0: self.k_de(y), ultima: k, copia: false });
            }
            None => {
                // Lugar vacío: arrastrar elige con un rectángulo (Mayús o Ctrl: suma a lo elegido);
                // un clic suelto quita la selección y lleva el cursor.
                let base = if mods & (CTRL | MAYUS) != 0 { self.rust().elegidas.clone() } else { vec![] };
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Rectangulo { x0: x, y0: y, x1: x, y1: y, base });
                if mods & (CTRL | MAYUS) == 0 {
                    self.as_mut().rust_mut().elegidas.clear();
                    let f = self.f_de(x).max(0.0);
                    estado::con(|e| {
                        if let Some(m) = &e.motor
                            && !m.playing.load(std::sync::atomic::Ordering::Relaxed)
                        {
                            m.pos.store(f as u64, std::sync::atomic::Ordering::Relaxed);
                        }
                    });
                }
            }
        }
        self.as_mut().redibujar();
    }

    fn arrastrar(mut self: Pin<&mut Self>, x: f64, y: f64, mods: i32) {
        let Some(a) = self.rust().arrastre.clone() else { return };
        match a {
            Arrastre::Tecla(_) => {}
            Arrastre::Goma => {
                self.as_mut().borrar_en(x, y);
            }
            Arrastre::Teclas { suena, k0, base } => {
                let k = self.k_de(y).clamp(0, 127);
                if k as u8 != suena {
                    estado::con(|e| {
                        e.nota(suena, 0);
                        e.nota(k as u8, 100);
                    });
                }
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Teclas { suena: k as u8, k0, base: base.clone() });
                self.as_mut().rust_mut().elegidas = base;
                self.as_mut().elegir_teclas(k0.min(k), k0.max(k));
                self.as_mut().redibujar();
            }
            Arrastre::Rectangulo { x0, y0, base, .. } => {
                self.as_mut().rust_mut().arrastre = Some(Arrastre::Rectangulo { x0, y0, x1: x, y1: y, base: base.clone() });
                if let Some((notas, origen, _, _)) = estado::con(|e| self.notas(e)) {
                    let (fa, fb) = (self.f_de(x0.min(x)), self.f_de(x0.max(x)));
                    let (ka, kb) = (self.k_de(y0.max(y)), self.k_de(y0.min(y)));
                    let el: Vec<usize> = notas
                        .iter()
                        .enumerate()
                        .filter(|(_, (n, _))| {
                            let s = (origen + n.start as i64) as f64;
                            s + n.len as f64 >= fa && s <= fb && (ka..=kb).contains(&(n.key as i32))
                        })
                        .map(|(i, _)| i)
                        .collect();
                    let mut todas = base;
                    todas.extend(el.into_iter().filter(|i| !todas.contains(i)).collect::<Vec<_>>());
                    self.as_mut().rust_mut().elegidas = todas;
                }
                self.as_mut().redibujar();
            }
            Arrastre::Control { antes, borrar, desde: Some((f0, v0)), curva } => {
                // Línea (o curva) desde donde empezó hasta el mouse: reemplaza lo que había en el tramo.
                let Some((tipo, num)) = self.control_carril() else { return };
                let Some((mut cs, origen, ini, fin)) = estado::con(|e| self.controles(e)) else { return };
                let _ = (antes, borrar);
                let paso = estado::con(|e| self.rejilla_frames(e).map_or(Self::sr(e) * 0.01, |r| r / 4.0)).max(32.0);
                let f = self.f_de(x).min(fin.saturating_sub(1).max(ini) as f64).max(ini as f64);
                let v1 = self.valor_de(y, tipo) as f64;
                let (a, b) = if f < f0 { (f, f0) } else { (f0, f) };
                let (ra, rb) = (((a - origen as f64) / paso).floor() * paso, ((b - origen as f64) / paso).floor() * paso);
                cs.retain(|c| !(c.tipo == tipo && (tipo != 0xB0 || c.num == num) && (c.at as f64) >= ra && (c.at as f64) <= rb));
                // Un punto por cada cuarto de rejilla, sin repetir valores seguidos.
                let mut r = ra;
                let mut ultimo: Option<u16> = None;
                while r <= rb {
                    let u = if (f - f0).abs() < 1.0 { 1.0 } else { ((r + origen as f64 - f0) / (f - f0)).clamp(0.0, 1.0) };
                    let u = if curva { u * u } else { u };
                    let valor = (v0 + (v1 - v0) * u).round().clamp(0.0, Self::maximo(tipo)) as u16;
                    if ultimo != Some(valor) {
                        cs.push(engine::Control { at: r.max(0.0) as u64, tipo, num, valor });
                        ultimo = Some(valor);
                    }
                    r += paso;
                }
                estado::con(|e| self.poner_controles(e, cs));
                self.as_mut().redibujar();
            }
            Arrastre::Control { antes, borrar, .. } => {
                let Some((tipo, num)) = self.control_carril() else { return };
                let Some((mut cs, origen, ini, fin)) = estado::con(|e| self.controles(e)) else { return };
                let paso = estado::con(|e| self.rejilla_frames(e).map_or(Self::sr(e) * 0.01, |r| r / 2.0)).max(32.0);
                let f = self.f_de(x).min(fin.saturating_sub(1).max(ini) as f64).max(ini as f64);
                let (a, b) = if f < antes { (f, antes) } else { (antes, f) };
                let (a, b) = (((a - origen as f64) / paso).floor() * paso, ((b - origen as f64) / paso).floor() * paso);
                // Lo que había del mismo control en el tramo se reemplaza (o se borra).
                cs.retain(|c| !(c.tipo == tipo && (tipo != 0xB0 || c.num == num) && (c.at as f64) >= a && (c.at as f64) <= b));
                if !borrar {
                    let at = (((f - origen as f64) / paso).floor() * paso).max(0.0) as u64;
                    cs.push(engine::Control { at, tipo, num, valor: self.valor_de(y, tipo) });
                }
                estado::con(|e| self.poner_controles(e, cs));
                if let Some(Arrastre::Control { antes: a, .. }) = &mut self.as_mut().rust_mut().arrastre {
                    *a = f;
                }
                self.as_mut().redibujar();
            }
            Arrastre::Velocidad { cuales } => {
                let v = self.velocidad_de(y);
                let Some((mut notas, origen, _, _)) = estado::con(|e| self.notas(e)) else { return };
                match &cuales {
                    Some(c) => {
                        for &i in c {
                            if let Some(n) = notas.get_mut(i) {
                                if self.carril_prob() { n.0.prob = (v as u32 * 100 / 127) as u8 } else { n.0.vel = v }
                            }
                        }
                    }
                    None => {
                        // Dibujar: las notas que caen bajo el mouse.
                        for (n, _) in notas.iter_mut() {
                            if (self.x_de((origen + n.start as i64) as f64) - x).abs() <= 4.0 {
                                if self.carril_prob() { n.prob = (v as u32 * 100 / 127) as u8 } else { n.vel = v }
                            }
                        }
                    }
                }
                estado::con(|e| self.as_mut().poner(e, notas, false));
            }
            Arrastre::Notas { antes, ancla, zona, f0, k0, ultima, .. } => {
                let df = self.f_de(x) - f0;
                let dk = self.k_de(y) - k0;
                let (nuevas, sonar) = estado::con(|e| {
                    let minimo = self.rejilla_frames(e).unwrap_or(Self::sr(e) * 0.03).max(64.0) as i64;
                    let ancla_n = antes[ancla].0;
                    let (_, origen, _, _) = self.notas(e).unwrap_or_default();
                    let mut v = antes.clone();
                    // El desplazamiento se calcula con el ancla pegada a la rejilla.
                    let a_ini = (origen + ancla_n.start as i64) as f64;
                    let a_fin = a_ini + ancla_n.len as f64;
                    let d_ini = self.ajustar(e, a_ini + df, mods) - a_ini;
                    let d_fin = self.ajustar(e, a_fin + df, mods) - a_fin;
                    for (n, el) in v.iter_mut() {
                        if !*el {
                            continue;
                        }
                        match zona {
                            Zona::Mover => {
                                n.start = (n.start as i64 + d_ini as i64).max(-origen.min(0)).max(0) as u64;
                                n.key = (n.key as i32 + dk).clamp(0, 127) as u8;
                            }
                            Zona::Inicio => {
                                let fin = n.start as i64 + n.len as i64;
                                let s = (n.start as i64 + d_ini as i64).clamp(0, fin - minimo);
                                n.start = s as u64;
                                n.len = (fin - s) as u64;
                            }
                            Zona::Fin => {
                                n.len = (n.len as i64 + d_fin as i64).max(minimo) as u64;
                            }
                        }
                    }
                    let k = v[ancla].0.key;
                    if zona == Zona::Fin {
                        self.as_mut().rust_mut().largo_ultimo = v[ancla].0.len;
                    }
                    (v, (k != ultima && zona == Zona::Mover).then_some(k))
                });
                if let Some(k) = sonar {
                    estado::con(|e| {
                        e.nota(ultima, 0);
                        e.nota(k, 90);
                    });
                    if let Some(Arrastre::Notas { ultima: u, .. }) = &mut self.as_mut().rust_mut().arrastre {
                        *u = k;
                    }
                }
                // Reordenar cambia los índices: el ancla se sigue buscando por las elegidas.
                let elegidas: Vec<bool> = nuevas.iter().map(|(_, s)| *s).collect();
                estado::con(|e| self.as_mut().poner(e, nuevas.clone(), false));
                let _ = elegidas;
                // Los índices de `antes` se conservan: se vuelve a partir de ellos en cada paso.
                if let Some(Arrastre::Notas { antes: a, .. }) = &mut self.as_mut().rust_mut().arrastre {
                    let _ = a;
                }
            }
        }
    }

    fn soltar(mut self: Pin<&mut Self>) {
        let a = self.as_mut().rust_mut().arrastre.take();
        estado::con(|e| match a {
            Some(Arrastre::Tecla(k) | Arrastre::Teclas { suena: k, .. }) => e.nota(k, 0),
            Some(Arrastre::Notas { ultima, copia, .. }) => {
                e.nota(ultima, 0);
                // Una copia que no se movió: quedan dos iguales encima, se saca una.
                if copia && let Some((v, ..)) = self.notas(e) {
                    let mut sin: Vec<(Note, bool)> = Vec::with_capacity(v.len());
                    for x in v {
                        if !sin.iter().any(|y| y.0.start == x.0.start && y.0.key == x.0.key && y.0.len == x.0.len) {
                            sin.push(x);
                        }
                    }
                    self.as_mut().poner(e, sin, false);
                }
                e.reconstruir();
            }
            Some(Arrastre::Goma) => e.reconstruir(),
            Some(Arrastre::Velocidad { .. } | Arrastre::Control { .. }) => e.reconstruir(),
            _ => {}
        });
        self.as_mut().redibujar();
    }

    /// Doble clic: en una nota la borra (o las elegidas); en un lugar vacío, una nota nueva.
    fn doble(mut self: Pin<&mut Self>, x: f64, y: f64) {
        // Doble clic en la regla: ver toda la región.
        if y < REGLA {
            self.as_mut().ver_todo();
            return;
        }
        if x < TECLADO || y < REGLA || y >= REGLA + self.alto_notas() {
            return;
        }
        let Some((notas, origen, _, _)) = estado::con(|e| self.notas(e)) else { return };
        let el = self.rust().elegidas.clone();
        match self.nota_en(&notas, origen, x, y) {
            Some((i, _)) => {
                let v: Vec<(Note, bool)> = notas.into_iter().enumerate().filter(|(j, _)| !(*j == i || (el.contains(&i) && el.contains(j)))).map(|(_, (n, _))| (n, false)).collect();
                estado::con(|e| {
                    e.paso(false);
                    self.as_mut().poner(e, v, true);
                });
            }
            None => {
                estado::con(|e| {
                    let largo = if self.rust().largo_ultimo > 0 { self.rust().largo_ultimo as f64 } else { self.rejilla_frames(e).unwrap_or(Self::sr(e) * 60.0 / e.bpm.get() as f64 / 4.0) };
                    let f = self.ajustar(e, self.f_de(x), 0).max(origen as f64);
                    let k = self.en_escala(self.k_de(y));
                    let mut v: Vec<(Note, bool)> = notas.into_iter().map(|(n, _)| (n, false)).collect();
                    v.push((Note::new((f as i64 - origen).max(0) as u64, largo as u64, k, 100), true));
                    e.paso(false);
                    e.nota(k, 100);
                    self.as_mut().poner(e, v, true);
                    let m = e.motor.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        if let Some(m) = m
                            && let Ok(mut tx) = m.midi_tx.lock()
                        {
                            let _ = tx.push([0x80, k, 0]);
                        }
                    });
                });
            }
        }
        self.as_mut().redibujar();
    }

    fn rueda(mut self: Pin<&mut Self>, x: f64, y: f64, dx: f64, dy: f64, mods: i32) {
        let paso = if dy.abs() >= dx.abs() { dy } else { dx } / 120.0;
        if mods & CTRL != 0 {
            let f = self.f_de(x.max(TECLADO));
            let z = (self.rust().zoom * if paso > 0.0 { 1.2 } else { 1.0 / 1.2 }).clamp(1e-5, 1.0);
            self.as_mut().rust_mut().zoom = z;
            self.as_mut().rust_mut().desde = f - (x.max(TECLADO) - TECLADO) / z;
        } else if mods & ALT != 0 {
            let fila = (self.rust().fila + paso.signum() * 2.0).clamp(6.0, 28.0);
            self.as_mut().rust_mut().fila = fila;
        } else if mods & MAYUS != 0 || dx.abs() > dy.abs() {
            let d = self.rust().desde - paso * 80.0 / self.rust().zoom;
            self.as_mut().rust_mut().desde = d;
        } else if let Some((notas, origen, _, _)) = estado::con(|e| self.notas(e))
            && let Some((i, _)) = self.nota_en(&notas, origen, x, y)
        {
            // Sobre una nota: su velocidad (y la de las elegidas).
            let el = self.rust().elegidas.clone();
            let cuales: Vec<usize> = if el.contains(&i) { el } else { vec![i] };
            let mut v = notas;
            for &c in &cuales {
                v[c].0.vel = (v[c].0.vel as f64 + paso.signum() * 4.0).clamp(1.0, 127.0) as u8;
            }
            estado::con(|e| {
                e.paso(true);
                self.as_mut().poner(e, v, true);
            });
        } else {
            let a = (self.rust().arriba + paso * 3.0).clamp(10.0, if self.rust().filas.is_empty() { 127.0 } else { self.rust().filas.len() as f64 });
            self.as_mut().rust_mut().arriba = a;
        }
        self.as_mut().redibujar();
    }

    fn mirar(mut self: Pin<&mut Self>, x: f64, y: f64) {
        let herramienta = self.rust().herramienta;
        let c = estado::con(|e| {
            let (notas, origen, _, _) = self.notas(e)?;
            Some(match (self.nota_en(&notas, origen, x, y), herramienta) {
                (_, 2) => 13,
                (Some(_), 3) => 3,
                (Some((_, Zona::Inicio | Zona::Fin)), _) => 6,
                (Some(_), _) => 18,
                (None, 1) => 2,
                (None, _) => 0,
            })
        })
        .unwrap_or(0);
        if *self.cursor() != c {
            self.as_mut().set_cursor(c);
        }
    }

    fn transformar(mut self: Pin<&mut Self>, juntar: bool, f: impl Fn(&mut Note)) -> bool {
        let Some((mut v, _, _, _)) = estado::con(|e| self.notas(e)) else { return false };
        if !v.iter().any(|(_, s)| *s) {
            return false;
        }
        for (n, s) in v.iter_mut() {
            if *s {
                f(n);
            }
        }
        estado::con(|e| {
            e.paso(juntar);
            self.as_mut().poner(e, v, true);
        });
        true
    }

    /// Pega las notas copiadas en el frame `donde` de la canción; quedan elegidas.
    fn pegar_en(mut self: Pin<&mut Self>, donde: i64) -> bool {
        let copia = self.rust().copiadas.clone();
        let Some((v, origen, _, _)) = estado::con(|e| self.notas(e)) else { return false };
        if copia.is_empty() {
            return false;
        }
        let base = copia.iter().map(|n| n.start).min().unwrap_or(0) as i64;
        let mut nuevas: Vec<(Note, bool)> = v.into_iter().map(|(n, _)| (n, false)).collect();
        for n in copia {
            let s = (donde - origen + n.start as i64 - base).max(0) as u64;
            nuevas.push((Note { start: s, ..n }, true));
        }
        estado::con(|e| {
            e.paso(false);
            self.as_mut().poner(e, nuevas, true);
        });
        self.as_mut().redibujar();
        true
    }

    fn notas_copiadas(&self) -> i32 {
        self.rust().copiadas.len() as i32
    }

    fn menu_en(mut self: Pin<&mut Self>, x: f64, y: f64) -> QString {
        self.as_mut().rust_mut().menu_xy = (x, y);
        let Some((notas, origen, _, _)) = estado::con(|e| self.notas(e)) else { return QString::default() };
        if x < TECLADO || y < REGLA || y >= REGLA + self.alto_notas() {
            return QString::from("otro");
        }
        let Some((i, _)) = self.nota_en(&notas, origen, x, y) else { return QString::from("vacio") };
        if !self.rust().elegidas.contains(&i) {
            self.as_mut().rust_mut().elegidas = vec![i];
            self.as_mut().redibujar();
        }
        QString::from("nota")
    }

    fn accion_menu(mut self: Pin<&mut Self>, accion: &QString) {
        let (x, y) = self.rust().menu_xy;
        match accion.to_string().as_str() {
            "crear" => self.as_mut().doble(x, y),
            "cortar" => self.as_mut().cortar_en(x, y),
            "pegar" => {
                let f = estado::con(|e| self.ajustar(e, self.f_de(x), 0)).max(0.0) as i64;
                self.as_mut().pegar_en(f);
            }
            "cursor" => estado::con(|e| {
                let f = self.ajustar(e, self.f_de(x), 0).max(0.0) as u64;
                if let Some(m) = &e.motor {
                    m.pos.store(f, std::sync::atomic::Ordering::Relaxed);
                }
            }),
            a => {
                if let Some(d) = a.strip_prefix("fuerza:").and_then(|d| d.parse::<i32>().ok()) {
                    self.as_mut().cambiar_elegidas(|n| n.vel = (n.vel as i32 + d).clamp(1, 127) as u8);
                }
            }
        }
        self.as_mut().redibujar();
    }

    /// Teclas del piano roll (las manda QML). Devuelve si la usó.
    fn tecla(mut self: Pin<&mut Self>, tecla: &QString, mods: i32) -> bool {
        let t = tecla.to_string();
        let ctrl = mods & CTRL != 0;
        let mayus = mods & MAYUS != 0;
        let (semi, compas) = estado::con(|e| {
            let sr = Self::sr(e);
            let (n, d) = e.metrica.get();
            let tiempo = 60.0 / e.bpm.get() as f64 * 4.0 / d as f64 * sr;
            (tiempo / 4.0, tiempo * n as f64)
        });
        let hecho = match (t.as_str(), ctrl) {
            ("Up", _) => self.as_mut().transformar(true, |n| n.key = (n.key as i32 + if mayus { 12 } else { 1 }).clamp(0, 127) as u8),
            ("Down", _) => self.as_mut().transformar(true, |n| n.key = (n.key as i32 - if mayus { 12 } else { 1 }).clamp(0, 127) as u8),
            ("Right", _) => self.as_mut().transformar(true, |n| n.start += if mayus { compas } else { semi } as u64),
            ("Left", _) => self.as_mut().transformar(true, |n| n.start = n.start.saturating_sub(if mayus { compas } else { semi } as u64)),
            ("Delete" | "Backspace", _) => {
                let Some((v, _, _, _)) = estado::con(|e| self.notas(e)) else { return false };
                let quedan: Vec<(Note, bool)> = v.iter().filter(|(_, s)| !*s).map(|(n, _)| (*n, false)).collect();
                if quedan.len() == v.len() {
                    return false;
                }
                estado::con(|e| {
                    e.paso(false);
                    self.as_mut().poner(e, quedan, true);
                });
                true
            }
            ("A", true) => {
                let n = estado::con(|e| self.notas(e).map_or(0, |v| v.0.len()));
                self.as_mut().rust_mut().elegidas = (0..n).collect();
                true
            }
            ("Escape", _) => {
                self.as_mut().rust_mut().elegidas.clear();
                true
            }
            ("C" | "X", true) => {
                let Some((v, _, _, _)) = estado::con(|e| self.notas(e)) else { return false };
                let copia: Vec<Note> = v.iter().filter(|(_, s)| *s).map(|(n, _)| *n).collect();
                if copia.is_empty() {
                    return false;
                }
                self.as_mut().rust_mut().copiadas = copia;
                if t == "X" {
                    let quedan: Vec<(Note, bool)> = v.iter().filter(|(_, s)| !*s).map(|(n, _)| (*n, false)).collect();
                    estado::con(|e| {
                        e.paso(false);
                        self.as_mut().poner(e, quedan, true);
                    });
                }
                true
            }
            ("V", true) => {
                let cursor = estado::con(|e| e.motor.as_ref().map_or(0, |m| m.pos.load(std::sync::atomic::Ordering::Relaxed))) as i64;
                self.as_mut().pegar_en(cursor)
            }
            ("4", false) => {
                self.as_mut().poner_herramienta(3);
                true
            }
            ("0", false) => {
                self.as_mut().silenciar_elegidas();
                true
            }
            ("D", true) => {
                // Duplicar a continuación de lo elegido.
                let Some((v, _, _, _)) = estado::con(|e| self.notas(e)) else { return false };
                let el: Vec<Note> = v.iter().filter(|(_, s)| *s).map(|(n, _)| *n).collect();
                let (Some(a), Some(b)) = (el.iter().map(|n| n.start).min(), el.iter().map(|n| n.start + n.len).max()) else { return false };
                let mut nuevas: Vec<(Note, bool)> = v.into_iter().map(|(n, _)| (n, false)).collect();
                for n in el {
                    nuevas.push((Note { start: n.start + (b - a), ..n }, true));
                }
                estado::con(|e| {
                    e.paso(false);
                    self.as_mut().poner(e, nuevas, true);
                });
                true
            }
            ("Q", false) => {
                self.as_mut().cuantizar(mayus);
                true
            }
            _ => false,
        };
        if hecho {
            self.as_mut().redibujar();
        }
        hecho
    }

    fn por_pasos(mut self: Pin<&mut Self>, si: bool) {
        let region = self.rust().region;
        let largo = estado::con(|e| self.rejilla_frames(e).unwrap_or(Self::sr(e) * 60.0 / e.bpm.get().max(1.0) as f64 / 4.0));
        let ok = estado::con(|e| {
            if !si {
                e.pasos.set(None);
                e.avisar("Entrada por pasos apagada");
                return false;
            }
            let Some((k, j)) = region else {
                e.avisar("Elige una región MIDI para escribir por pasos");
                return false;
            };
            let Some((ini, fin, origen)) = e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).map(|c| (c.start, c.end(), c.origin())) else { return false };
            e.region.set(Some((k, j)));
            let pos = e.motor.as_ref().map_or(ini, |m| m.pos.load(std::sync::atomic::Ordering::Relaxed));
            // Desde el cursor si está en la región (pegado a la rejilla), si no desde el inicio.
            let cursor = if (ini..fin).contains(&pos) { (origen + (((pos as i64 - origen) as f64 / largo).round() * largo) as i64).max(ini as i64) as u64 } else { ini };
            e.pasos_largo.set(largo as u64);
            e.pasos.set(Some(cursor));
            if let Some(m) = &e.motor {
                m.pos.store(cursor, std::sync::atomic::Ordering::Relaxed);
            }
            e.avisar("Por pasos: cada tecla escribe una nota y avanza un paso (un acorde va junto)");
            true
        });
        self.as_mut().set_pasos(ok);
    }

    fn poner_rejilla(mut self: Pin<&mut Self>, i: i32) {
        self.as_mut().set_rejilla(i.clamp(0, 6));
        self.as_mut().rust_mut().rejilla = i.clamp(0, 6);
        if self.rust().pasos {
            let largo = estado::con(|e| self.rejilla_frames(e).unwrap_or(Self::sr(e) * 60.0 / e.bpm.get().max(1.0) as f64 / 4.0));
            estado::con(|e| e.pasos_largo.set(largo as u64));
        }
        self.as_mut().redibujar();
    }

    /// Lleva a la rejilla los inicios de las notas elegidas (o de todas), y con `finales` también los
    /// finales.
    fn cuantizar(mut self: Pin<&mut Self>, finales: bool) {
        let Some((mut v, origen, _, _)) = estado::con(|e| self.notas(e)) else { return };
        let Some(r) = estado::con(|e| self.rejilla_frames(e)) else { return };
        let todas = !v.iter().any(|(_, s)| *s);
        for (n, s) in v.iter_mut() {
            if todas || *s {
                let a = (origen + n.start as i64) as f64;
                let fin = a + n.len as f64;
                let na = (a / r).round() * r;
                n.start = (na as i64 - origen).max(0) as u64;
                if finales {
                    n.len = (((fin / r).round() * r - na).max(r)) as u64;
                }
            }
        }
        estado::con(|e| {
            e.paso(false);
            self.as_mut().poner(e, v, true);
            e.avisar(if finales { "Notas cuantizadas (inicios y finales)" } else { "Notas cuantizadas" });
        });
        self.as_mut().redibujar();
    }
}
