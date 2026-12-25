//! Efectos MIDI: van en la pista de instrumento antes del instrumento y transforman las notas por
//! bloque, en vivo y al exportar.
//! - **Arpegiador:** las teclas apretadas suenan de a una, al ritmo del tempo (arriba, abajo, arriba y
//!   abajo, al azar o como se tocaron), con figura, octavas, gate, swing y velocidad.
//! - **Acordes:** cada tecla toca un acorde (tipo, inversión, voicing abierto y bajo una octava abajo).
//! - **Velocidad:** escala, suma, curva, mínimo, máximo y un poco al azar.
//! - **Escala:** lleva cada nota a una escala (la de la canción o una propia).
//! - **Tono:** corre las notas en semitonos y en grados de la escala.
//! - **Azar:** con una probabilidad, cambia la nota por otra cercana.
//! - **Largo:** las notas duran una figura fija o hasta la siguiente (legato).
//! - **Eco MIDI:** repite cada nota con figura, caída de fuerza y cambio de tono.
//! - **Redoble:** mientras se aprieta, la nota se repite en una figura.
//! - **Rasgueo:** las notas de un acorde salen de a una, como al rasguear.
//! - **Modulador:** una onda (LFO) o una envolvente con cada nota que mueve un control (CC), el
//!   pitch bend o un parámetro de un efecto de la pista.
//! - **Divisor:** separa el teclado (por tecla o por fuerza) en dos zonas, cada una con su tono, y
//!   deja pasar una o las dos.
//! - **Mono:** suena una nota a la vez (la última, la más alta o la más baja), con legato.
//! - **Mapa:** cambia unas notas por otras (para baterías).
//! - **Filtro:** deja pasar o quita notas, controles, pitch bend, presión, programa o canales.
//! - **Pedal:** sustain y sostenuto propios (o el pedal del teclado manejado por el efecto).
use crate::{AtomicF32, MidiEvent};
use std::sync::{
    LazyLock, Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};

/// Cuántas teclas se recuerdan a la vez (arpegiador y acordes).
const TECLAS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipoMidiFx {
    Arpegiador,
    Acordes,
    Velocidad,
    Escala,
    Tono,
    Azar,
    Largo,
    Eco,
    Redoble,
    Rasgueo,
    Modulador,
    Divisor,
    Mono,
    Mapa,
    Filtro,
    Pedal,
}

/// Escalas (nombre e intervalos desde la tónica). Las usan el efecto Escala, el piano roll y las
/// transformaciones (`nucleo::escalas`).
pub const ESCALAS: [(&str, &[u8]); 13] = [
    ("Mayor", &[0, 2, 4, 5, 7, 9, 11]),
    ("Menor natural", &[0, 2, 3, 5, 7, 8, 10]),
    ("Menor armónica", &[0, 2, 3, 5, 7, 8, 11]),
    ("Menor melódica", &[0, 2, 3, 5, 7, 9, 11]),
    ("Dórica", &[0, 2, 3, 5, 7, 9, 10]),
    ("Frigia", &[0, 1, 3, 5, 7, 8, 10]),
    ("Lidia", &[0, 2, 4, 6, 7, 9, 11]),
    ("Mixolidia", &[0, 2, 4, 5, 7, 9, 10]),
    ("Locria", &[0, 1, 3, 5, 6, 8, 10]),
    ("Pentatónica mayor", &[0, 2, 4, 7, 9]),
    ("Pentatónica menor", &[0, 3, 5, 7, 10]),
    ("Blues", &[0, 3, 5, 6, 7, 10]),
    ("Cromática", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
];
const NOMBRES_ESCALAS: [&str; 13] = ["Mayor", "Menor natural", "Menor armónica", "Menor melódica", "Dórica", "Frigia", "Lidia", "Mixolidia", "Locria", "Pentatónica mayor", "Pentatónica menor", "Blues", "Cromática"];
const TONICAS: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];
const NO_SI: [&str; 2] = ["No", "Sí"];

/// Escala de la canción para los efectos que la siguen: tónica << 8 | tipo; 0xFFFF = ninguna.
static ESCALA_CANCION: std::sync::atomic::AtomicU16 = std::sync::atomic::AtomicU16::new(0xFFFF);

/// La interfaz avisa la escala de la canción (tónica 0..11, tipo en `ESCALAS`).
pub fn poner_escala_cancion(e: Option<(u8, u8)>) {
    ESCALA_CANCION.store(e.map_or(0xFFFF, |(r, t)| ((r as u16) << 8) | t as u16), Relaxed);
}

fn escala_cancion() -> Option<(u8, u8)> {
    let v = ESCALA_CANCION.load(Relaxed);
    (v != 0xFFFF).then_some(((v >> 8) as u8, (v & 0xFF) as u8))
}

fn en_escala(k: i32, raiz: u8, tipo: u8) -> bool {
    let g = (k - raiz as i32).rem_euclid(12) as u8;
    ESCALAS.get(tipo as usize).map_or(true, |e| e.1.contains(&g))
}

/// La nota de la escala más cercana (si empata, la de abajo).
fn ajustar(k: i32, raiz: u8, tipo: u8) -> i32 {
    (0..12).flat_map(|d| [k - d, k + d]).find(|&n| en_escala(n, raiz, tipo)).unwrap_or(k)
}

/// Mueve `k` (llevada a la escala) `grados` grados.
fn mover_grados(k: i32, grados: i32, raiz: u8, tipo: u8) -> i32 {
    let mut n = ajustar(k, raiz, tipo);
    for _ in 0..grados.abs() {
        n += grados.signum();
        while !en_escala(n, raiz, tipo) {
            n += grados.signum();
        }
    }
    n
}

/// Parámetros de cada tipo: (nombre, mínimo, máximo, por defecto). Los que son una lista se guardan
/// como el número de la opción.
const ARPEGIADOR: [(&str, f32, f32, f32); 6] = [("Modo", 0.0, 4.0, 0.0), ("Figura", 0.0, 5.0, 3.0), ("Octavas", 1.0, 4.0, 1.0), ("Gate %", 10.0, 100.0, 80.0), ("Swing %", 0.0, 75.0, 0.0), ("Velocidad", 0.0, 127.0, 0.0)];
const ACORDES: [(&str, f32, f32, f32); 4] = [("Tipo", 0.0, 9.0, 0.0), ("Inversión", 0.0, 3.0, 0.0), ("Abierto", 0.0, 1.0, 0.0), ("Bajo", 0.0, 1.0, 0.0)];
const VELOCIDAD: [(&str, f32, f32, f32); 6] = [("Escala %", 0.0, 200.0, 100.0), ("Suma", -64.0, 64.0, 0.0), ("Curva", -1.0, 1.0, 0.0), ("Mínimo", 1.0, 127.0, 1.0), ("Máximo", 1.0, 127.0, 127.0), ("Azar", 0.0, 64.0, 0.0)];

const ESCALA_FX: [(&str, f32, f32, f32); 3] = [("Usar la de la canción", 0.0, 1.0, 1.0), ("Tónica", 0.0, 11.0, 0.0), ("Escala", 0.0, 12.0, 0.0)];
const TONO: [(&str, f32, f32, f32); 3] = [("Semitonos", -24.0, 24.0, 0.0), ("Grados", -7.0, 7.0, 0.0), ("Octavas", -3.0, 3.0, 0.0)];
const AZAR: [(&str, f32, f32, f32); 4] = [("Probabilidad %", 0.0, 100.0, 50.0), ("Opciones", 1.0, 8.0, 3.0), ("Intervalo", 1.0, 12.0, 1.0), ("Hacia", 0.0, 2.0, 2.0)];
const LARGO: [(&str, f32, f32, f32); 2] = [("Modo", 0.0, 1.0, 0.0), ("Figura", 0.0, 9.0, 3.0)];
const ECO: [(&str, f32, f32, f32); 5] = [("Figura", 0.0, 9.0, 4.0), ("Repeticiones", 1.0, 16.0, 3.0), ("Caída %", 0.0, 90.0, 25.0), ("Tono", -12.0, 12.0, 0.0), ("Largo %", 10.0, 100.0, 50.0)];
const REDOBLE: [(&str, f32, f32, f32); 3] = [("Figura", 0.0, 9.0, 6.0), ("Gate %", 10.0, 100.0, 50.0), ("Acento", 0.0, 1.0, 0.0)];
const RASGUEO: [(&str, f32, f32, f32); 3] = [("Entre cuerdas ms", 0.0, 120.0, 25.0), ("Dirección", 0.0, 2.0, 0.0), ("Fuerza por cuerda", -20.0, 20.0, -4.0)];
/// Los últimos (efecto, parámetro, envolvente) se agregaron después: las canciones viejas los
/// cargan con su valor por defecto.
const MODULADOR: [(&str, f32, f32, f32); 11] = [
    ("Destino", 0.0, 5.0, 0.0),
    ("Forma", 0.0, 5.0, 0.0),
    ("Ciclo", 0.0, 9.0, 1.0),
    ("Profundidad %", 0.0, 100.0, 50.0),
    ("Centro", 0.0, 127.0, 64.0),
    ("Efecto", 0.0, 32.0, 0.0),
    ("Parámetro", 0.0, 63.0, 0.0),
    ("Ataque ms", 0.0, 2000.0, 10.0),
    ("Caída ms", 0.0, 4000.0, 300.0),
    ("Sostén %", 0.0, 100.0, 50.0),
    ("Soltar ms", 0.0, 4000.0, 300.0),
];
const DIVISOR: [(&str, f32, f32, f32); 6] = [("Separar por", 0.0, 1.0, 0.0), ("Nota de corte", 0.0, 127.0, 60.0), ("Fuerza de corte", 1.0, 127.0, 64.0), ("Deja pasar", 0.0, 2.0, 2.0), ("Tono abajo", -24.0, 24.0, 0.0), ("Tono arriba", -24.0, 24.0, 0.0)];
const MONO: [(&str, f32, f32, f32); 4] = [("Prioridad", 0.0, 2.0, 0.0), ("Volver a la anterior", 0.0, 1.0, 1.0), ("Legato", 0.0, 1.0, 1.0), ("Portamento", 0.0, 127.0, 0.0)];
const MAPA: [(&str, f32, f32, f32); 9] = [
    ("De 1", 0.0, 127.0, 36.0),
    ("A 1", 0.0, 127.0, 36.0),
    ("De 2", 0.0, 127.0, 38.0),
    ("A 2", 0.0, 127.0, 38.0),
    ("De 3", 0.0, 127.0, 42.0),
    ("A 3", 0.0, 127.0, 42.0),
    ("De 4", 0.0, 127.0, 46.0),
    ("A 4", 0.0, 127.0, 46.0),
    ("Las demás", 0.0, 1.0, 0.0),
];
const FILTRO: [(&str, f32, f32, f32); 9] = [
    ("Notas", 0.0, 1.0, 0.0),
    ("Controles (CC)", 0.0, 1.0, 0.0),
    ("Pitch bend", 0.0, 1.0, 0.0),
    ("Presión", 0.0, 1.0, 0.0),
    ("Programa", 0.0, 1.0, 0.0),
    ("Canal", 0.0, 16.0, 0.0),
    ("Nota más baja", 0.0, 127.0, 0.0),
    ("Nota más alta", 0.0, 127.0, 127.0),
    ("Fuerza mínima", 1.0, 127.0, 1.0),
];
const PEDAL: [(&str, f32, f32, f32); 3] = [("Sostener", 0.0, 1.0, 0.0), ("Sostenuto", 0.0, 1.0, 0.0), ("Pedal del teclado (CC 64)", 0.0, 1.0, 1.0)];
const SEPARAR: [&str; 2] = ["Tecla", "Fuerza"];
const DEJA_PASAR: [&str; 3] = ["Solo abajo", "Solo arriba", "Las dos"];
const PRIORIDAD: [&str; 3] = ["La última", "La más alta", "La más baja"];
const LAS_DEMAS: [&str; 2] = ["Pasan igual", "Se quitan"];
const PASAN: [&str; 2] = ["Pasan", "Se quitan"];
const CANALES: [&str; 17] = ["Todos", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16"];
const PEDAL_TECLADO: [&str; 2] = ["Pasa igual", "Lo maneja el efecto"];
/// Nombres de las 128 notas (con el sonido de la batería General MIDI cuando lo hay).
static NOTAS: LazyLock<Vec<&'static str>> = LazyLock::new(|| {
    (0..128u8)
        .map(|k| {
            let nombre = format!("{}{}", TONICAS[k as usize % 12], k as i32 / 12 - 1);
            let s = match bateria_gm(k) {
                Some(b) => format!("{nombre} · {b}"),
                None => nombre,
            };
            &*Box::leak(s.into_boxed_str())
        })
        .collect()
});

/// El sonido General MIDI de la tecla `k` en una batería.
pub fn bateria_gm(k: u8) -> Option<&'static str> {
    const GM: [&str; 47] = [
        "Bombo 2", "Bombo", "Aro", "Caja", "Palmas", "Caja 2", "Tom grave", "Hi-hat cerrado", "Tom de piso", "Hi-hat pedal", "Tom bajo", "Hi-hat abierto", "Tom medio", "Tom alto", "Crash", "Tom agudo", "Ride", "Platillo chino", "Campana del ride", "Pandereta", "Splash", "Cencerro", "Crash 2", "Vibraslap", "Ride 2", "Bongó agudo", "Bongó grave", "Conga apagada", "Conga aguda", "Conga grave", "Timbal agudo", "Timbal grave", "Agogó agudo", "Agogó grave", "Cabasa", "Maracas", "Silbato corto", "Silbato largo", "Güiro corto", "Güiro largo", "Claves", "Bloque agudo", "Bloque grave", "Cuíca apagada", "Cuíca abierta", "Triángulo apagado", "Triángulo abierto",
    ];
    k.checked_sub(35).and_then(|i| GM.get(i as usize)).copied()
}

/// Figuras de los efectos nuevos (Largo, Eco, Redoble, Modulador): nombre y negras.
pub const FIGURAS_LARGAS: [(&str, f64); 10] = [("2 compases", 8.0), ("1/1", 4.0), ("1/2", 2.0), ("1/4", 1.0), ("1/8", 0.5), ("1/8 T", 1.0 / 3.0), ("1/16", 0.25), ("1/16 T", 1.0 / 6.0), ("1/32", 0.125), ("1/4 T", 2.0 / 3.0)];
const NOMBRES_FIGURAS_LARGAS: [&str; 10] = ["2 compases", "1/1", "1/2", "1/4", "1/8", "1/8 T", "1/16", "1/16 T", "1/32", "1/4 T"];
const MODOS_LARGO: [&str; 2] = ["Fijo (la figura)", "Hasta la siguiente"];
const HACIA: [&str; 3] = ["Arriba", "Abajo", "Ambos"];
const DIRECCION: [&str; 3] = ["Grave a agudo", "Agudo a grave", "Alterna"];
const DESTINOS: [&str; 6] = ["Modulación (CC 1)", "Expresión (CC 11)", "Brillo (CC 74)", "Volumen (CC 7)", "Pitch bend", "Un parámetro de un efecto"];
const FORMAS: [&str; 6] = ["Seno", "Triángulo", "Sierra", "Cuadrada", "Al azar", "Envolvente (con cada nota)"];

/// Opciones de los parámetros que son listas.
pub const MODOS_ARP: [&str; 5] = ["Arriba", "Abajo", "Arriba y abajo", "Al azar", "Como se tocó"];
pub const FIGURAS: [&str; 6] = ["1/4", "1/8", "1/8 T", "1/16", "1/16 T", "1/32"];
/// Largo de cada figura en negras.
const FIGURA_NEGRAS: [f64; 6] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];
pub const TIPOS_ACORDE: [&str; 10] = ["Mayor", "Menor", "7", "Maj7", "m7", "Sus2", "Sus4", "Disminuido", "Aumentado", "Quinta"];
const INTERVALOS: [&[i32]; 10] = [&[0, 4, 7], &[0, 3, 7], &[0, 4, 7, 10], &[0, 4, 7, 11], &[0, 3, 7, 10], &[0, 2, 7], &[0, 5, 7], &[0, 3, 6], &[0, 4, 8], &[0, 7, 12]];

impl TipoMidiFx {
    pub const TODOS: [TipoMidiFx; 16] = [
        TipoMidiFx::Arpegiador,
        TipoMidiFx::Acordes,
        TipoMidiFx::Velocidad,
        TipoMidiFx::Escala,
        TipoMidiFx::Tono,
        TipoMidiFx::Azar,
        TipoMidiFx::Largo,
        TipoMidiFx::Eco,
        TipoMidiFx::Redoble,
        TipoMidiFx::Rasgueo,
        TipoMidiFx::Modulador,
        TipoMidiFx::Divisor,
        TipoMidiFx::Mono,
        TipoMidiFx::Mapa,
        TipoMidiFx::Filtro,
        TipoMidiFx::Pedal,
    ];
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Arpegiador => "Arpegiador",
            Self::Acordes => "Acordes",
            Self::Velocidad => "Velocidad",
            Self::Escala => "Escala",
            Self::Tono => "Tono",
            Self::Azar => "Azar",
            Self::Largo => "Largo",
            Self::Eco => "Eco MIDI",
            Self::Redoble => "Redoble",
            Self::Rasgueo => "Rasgueo",
            Self::Modulador => "Modulador",
            Self::Divisor => "Divisor",
            Self::Mono => "Mono",
            Self::Mapa => "Mapa",
            Self::Filtro => "Filtro MIDI",
            Self::Pedal => "Pedal",
        }
    }
    /// Una línea de qué hace (navegador y menú).
    pub fn detalle(self) -> &'static str {
        match self {
            Self::Arpegiador => "Toca las notas del acorde una por una",
            Self::Acordes => "Una nota se vuelve un acorde",
            Self::Velocidad => "Cambia la fuerza de las notas",
            Self::Escala => "Lleva las notas a una escala",
            Self::Tono => "Corre las notas en semitonos o grados",
            Self::Azar => "Cambia algunas notas por otras cercanas",
            Self::Largo => "Todas las notas del mismo largo, o legato",
            Self::Eco => "Repite cada nota, cada vez más suave",
            Self::Redoble => "Repite la nota mientras se aprieta",
            Self::Rasgueo => "Las notas del acorde salen de a una",
            Self::Modulador => "Una onda o envolvente que mueve un control o un efecto",
            Self::Divisor => "Separa el teclado en dos zonas",
            Self::Mono => "Suena una sola nota a la vez",
            Self::Mapa => "Cambia unas notas por otras",
            Self::Filtro => "Deja pasar o quita tipos de mensajes",
            Self::Pedal => "Sustain y sostenuto propios",
        }
    }
    /// Identificador para guardar.
    pub fn clave(self) -> &'static str {
        match self {
            Self::Arpegiador => "arpegiador",
            Self::Acordes => "acordes",
            Self::Velocidad => "velocidad",
            Self::Escala => "escala",
            Self::Tono => "tono",
            Self::Azar => "azar",
            Self::Largo => "largo",
            Self::Eco => "eco",
            Self::Redoble => "redoble",
            Self::Rasgueo => "rasgueo",
            Self::Modulador => "modulador",
            Self::Divisor => "divisor",
            Self::Mono => "mono",
            Self::Mapa => "mapa",
            Self::Filtro => "filtro",
            Self::Pedal => "pedal",
        }
    }
    pub fn de_clave(c: &str) -> Option<Self> {
        Self::TODOS.into_iter().find(|t| t.clave() == c)
    }
    pub fn params(self) -> &'static [(&'static str, f32, f32, f32)] {
        match self {
            Self::Arpegiador => &ARPEGIADOR,
            Self::Acordes => &ACORDES,
            Self::Velocidad => &VELOCIDAD,
            Self::Escala => &ESCALA_FX,
            Self::Tono => &TONO,
            Self::Azar => &AZAR,
            Self::Largo => &LARGO,
            Self::Eco => &ECO,
            Self::Redoble => &REDOBLE,
            Self::Rasgueo => &RASGUEO,
            Self::Modulador => &MODULADOR,
            Self::Divisor => &DIVISOR,
            Self::Mono => &MONO,
            Self::Mapa => &MAPA,
            Self::Filtro => &FILTRO,
            Self::Pedal => &PEDAL,
        }
    }
    /// Las opciones del parámetro `k`, si es una lista.
    pub fn opciones(self, k: usize) -> Option<&'static [&'static str]> {
        match (self, k) {
            (Self::Arpegiador, 0) => Some(&MODOS_ARP),
            (Self::Arpegiador, 1) => Some(&FIGURAS),
            (Self::Acordes, 0) => Some(&TIPOS_ACORDE),
            (Self::Acordes, 2 | 3) | (Self::Escala, 0) | (Self::Redoble, 2) => Some(&NO_SI),
            (Self::Escala, 1) => Some(&TONICAS),
            (Self::Escala, 2) => Some(&NOMBRES_ESCALAS),
            (Self::Azar, 3) => Some(&HACIA),
            (Self::Largo, 0) => Some(&MODOS_LARGO),
            (Self::Largo, 1) | (Self::Eco, 0) | (Self::Redoble, 0) | (Self::Modulador, 2) => Some(&NOMBRES_FIGURAS_LARGAS),
            (Self::Rasgueo, 1) => Some(&DIRECCION),
            (Self::Modulador, 0) => Some(&DESTINOS),
            (Self::Modulador, 1) => Some(&FORMAS),
            (Self::Divisor, 0) => Some(&SEPARAR),
            (Self::Divisor, 1) | (Self::Mapa, 0..=7) | (Self::Filtro, 6 | 7) => Some(&NOTAS),
            (Self::Divisor, 3) => Some(&DEJA_PASAR),
            (Self::Mono, 0) => Some(&PRIORIDAD),
            (Self::Mono, 1 | 2) | (Self::Pedal, 0 | 1) => Some(&NO_SI),
            (Self::Mapa, 8) => Some(&LAS_DEMAS),
            (Self::Filtro, 0..=4) => Some(&PASAN),
            (Self::Filtro, 5) => Some(&CANALES),
            (Self::Pedal, 2) => Some(&PEDAL_TECLADO),
            _ => None,
        }
    }
}

/// Dónde está el bloque: su posición en negras al empezar, cuántas muestras dura una negra y cuántas
/// muestras tiene el bloque. `sonando`: si el transporte corre (si no, el arpegiador lleva su propio
/// reloj, para tocarlo en vivo).
#[derive(Clone, Copy, Debug)]
pub struct Bloque {
    pub negras: f64,
    /// Muestras por segundo (para pasar milisegundos a negras).
    pub sr: f64,
    pub muestras_negra: f64,
    pub largo: usize,
    pub sonando: bool,
}

#[derive(Default)]
struct Estado {
    /// Teclas apretadas en el orden en que se tocaron: (nota, velocidad).
    apretadas: Vec<(u8, u8)>,
    /// Arpegiador: la nota que suena y en qué negra se apaga; el paso y el sentido.
    sonando: Option<(u8, f64)>,
    paso: usize,
    ultimo_paso: i64,
    reloj: f64,
    /// Acordes: qué notas puso cada tecla (también Escala, Tono y Azar: la nota que salió por cada
    /// tecla, para soltar la misma).
    acordes: Vec<(u8, Vec<u8>)>,
    azar: u32,
    /// Eventos programados para más adelante (Eco, Largo, Rasgueo, Redoble): (negra del reloj
    /// propio, evento).
    cola: Vec<(f64, MidiEvent)>,
    /// Reloj propio en negras (avanza siempre, suene o no la canción).
    t: f64,
    /// Largo «hasta la siguiente»: la nota que suena (y su canal).
    legato: Option<(u8, u8)>,
    /// Rasgueo: cuántos acordes van (para alternar) y a qué tecla se le corrió el inicio.
    rasgueos: u32,
    corridas: Vec<(u8, f64)>,
    /// Redoble y Modulador: último paso tocado y último valor mandado.
    ultimo: i64,
    valor: i32,
    /// Mono: la nota que suena (nota, canal). Pedal: notas cuyo «note off» quedó retenido, las que
    /// toma el sostenuto, si el pedal estaba abajo (efecto, sostenuto, teclado) y el portamento.
    mono: Option<(u8, u8)>,
    retenidas: Vec<(u8, u8)>,
    sostenuto: Vec<u8>,
    pedales: [bool; 3],
    portamento: i32,
    /// Modulador con envolvente: teclas abajo, negra del reloj propio en que empezó (o se soltó) y
    /// el nivel al soltar.
    env_teclas: u32,
    env_desde: f64,
    env_nivel: f32,
}

/// Un efecto MIDI de la cadena de una pista.
pub struct MidiFx {
    pub tipo: TipoMidiFx,
    pub params: Vec<AtomicF32>,
    pub bypass: AtomicBool,
    estado: Mutex<Estado>,
    /// Modulador hacia un efecto: el valor (0..1 del rango del parámetro) que le toca en este
    /// bloque; negativo = nada. El motor lo pasa al efecto de audio después de la cadena MIDI.
    pub modulacion: AtomicF32,
}

impl MidiFx {
    pub fn new(tipo: TipoMidiFx) -> Self {
        Self { tipo, params: tipo.params().iter().map(|p| AtomicF32::new(p.3)).collect(), bypass: AtomicBool::new(false), estado: Mutex::new(Estado { azar: 0x9E37_79B9, ultimo_paso: i64::MIN, ultimo: i64::MIN, valor: -1, portamento: -1, env_desde: f64::NEG_INFINITY, cola: Vec::with_capacity(2048), ..Default::default() }), modulacion: AtomicF32::new(-1.0) }
    }
    pub fn nombre(&self) -> &'static str {
        self.tipo.nombre()
    }
    fn p(&self, k: usize) -> f32 {
        self.params.get(k).map_or(0.0, |p| p.get())
    }
    /// Si el parámetro `k` cuenta con lo elegido en los demás (para mostrar solo esos).
    pub fn se_usa(&self, k: usize) -> bool {
        match (self.tipo, k) {
            (TipoMidiFx::Modulador, 2) => self.p(1).round() as u32 != 5,
            (TipoMidiFx::Modulador, 4) => self.p(0).round() as u32 != 4,
            (TipoMidiFx::Modulador, 5 | 6) => self.p(0).round() as u32 == 5,
            (TipoMidiFx::Modulador, 7..=10) => self.p(1).round() as u32 == 5,
            (TipoMidiFx::Divisor, 1) => self.p(0) < 0.5,
            (TipoMidiFx::Divisor, 2) => self.p(0) >= 0.5,
            (TipoMidiFx::Divisor, 4) => self.p(3).round() as u32 != 1,
            (TipoMidiFx::Divisor, 5) => self.p(3).round() as u32 != 0,
            (TipoMidiFx::Escala, 1 | 2) => self.p(0) < 0.5,
            (TipoMidiFx::Largo, 1) => self.p(0) < 0.5,
            _ => true,
        }
    }
    /// El valor del parámetro `k` (0 si no existe).
    pub fn valor(&self, k: usize) -> f32 {
        self.p(k)
    }
    /// Una copia con los mismos valores (y estado propio).
    pub fn copia(&self) -> Self {
        let c = Self::new(self.tipo);
        for (a, b) in c.params.iter().zip(&self.params) {
            a.set(b.get());
        }
        c.bypass.store(self.bypass.load(Relaxed), Relaxed);
        c
    }

    /// Transforma los eventos de un bloque (`entrada`, con su muestra dentro del bloque) y deja el
    /// resultado en `salida`, ordenado.
    pub fn procesar(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, b: Bloque) {
        salida.clear();
        if self.bypass.load(Relaxed) {
            salida.extend_from_slice(entrada);
            self.modulacion.set(-1.0);
            return;
        }
        // En el hilo de audio no se espera: si la interfaz lo tiene tomado, pasa todo igual.
        let Ok(mut st) = self.estado.try_lock() else {
            salida.extend_from_slice(entrada);
            return;
        };
        match self.tipo {
            TipoMidiFx::Velocidad => self.velocidad(entrada, salida, &mut st),
            TipoMidiFx::Acordes => self.acordes(entrada, salida, &mut st),
            TipoMidiFx::Arpegiador => self.arpegiar(entrada, salida, &mut st, b),
            TipoMidiFx::Escala | TipoMidiFx::Tono | TipoMidiFx::Azar => self.cambiar_notas(entrada, salida, &mut st),
            TipoMidiFx::Largo => self.largo(entrada, salida, &mut st, b),
            TipoMidiFx::Eco => self.eco(entrada, salida, &mut st, b),
            TipoMidiFx::Redoble => self.redoble(entrada, salida, &mut st, b),
            TipoMidiFx::Rasgueo => self.rasgueo(entrada, salida, &mut st, b),
            TipoMidiFx::Modulador => self.modulador(entrada, salida, &mut st, b),
            TipoMidiFx::Divisor => self.divisor(entrada, salida, &mut st),
            TipoMidiFx::Mono => self.mono(entrada, salida, &mut st),
            TipoMidiFx::Mapa => self.mapa(entrada, salida, &mut st),
            TipoMidiFx::Filtro => self.filtro(entrada, salida, &mut st),
            TipoMidiFx::Pedal => self.pedal(entrada, salida, &mut st),
        }
        // Lo programado que cae en este bloque (y el reloj propio avanza).
        if !st.cola.is_empty() {
            let mpn = b.muestras_negra.max(1.0);
            let t0 = st.t;
            let largo = b.largo as f64;
            let cola = &mut st.cola;
            cola.sort_by(|a, b| a.0.total_cmp(&b.0));
            // En muestras redondeadas: el reloj en negras acumula error de coma flotante.
            let n = cola.iter().take_while(|x| ((x.0 - t0) * mpn).round() < largo).count();
            for (negra, e) in cola.drain(..n) {
                let at = (((negra - t0) * mpn).round().max(0.0) as usize).min(b.largo.saturating_sub(1));
                salida.push((at, e));
            }
            let sobra = cola.len().saturating_sub(2048);
            cola.drain(..sobra);
        }
        st.t += b.largo as f64 / b.muestras_negra.max(1.0);
        salida.sort_by_key(|e| (e.0, e.1[0] & 0xF0 == 0x90));
    }

    fn velocidad(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado) {
        let (escala, suma, curva, min, max, azar) = (self.p(0), self.p(1), self.p(2), self.p(3), self.p(4), self.p(5));
        for &(t, mut e) in entrada {
            if e[0] & 0xF0 == 0x90 && e[2] > 0 {
                let x = (e[2] as f32 / 127.0).powf(2f32.powf(-curva * 2.0));
                let ruido = if azar > 0.0 { (siguiente(&mut st.azar) * 2.0 - 1.0) * azar } else { 0.0 };
                let v = x * 127.0 * escala / 100.0 + suma + ruido;
                e[2] = v.round().clamp(min.min(max), max.max(min)).clamp(1.0, 127.0) as u8;
            }
            salida.push((t, e));
        }
    }

    fn acordes(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado) {
        let tipo = (self.p(0).round() as usize).min(INTERVALOS.len() - 1);
        let inversion = self.p(1).round() as usize;
        let (abierto, bajo) = (self.p(2) >= 0.5, self.p(3) >= 0.5);
        for &(t, e) in entrada {
            let estado = e[0] & 0xF0;
            match (estado, e[2]) {
                (0x90, v) if v > 0 => {
                    let mut notas: Vec<i32> = INTERVALOS[tipo].iter().map(|i| e[1] as i32 + i).collect();
                    // Inversión: las de abajo suben una octava, una por una.
                    for k in 0..inversion.min(notas.len().saturating_sub(1)) {
                        notas[k] += 12;
                    }
                    // Abierto: la segunda de abajo sube una octava (voicing más abierto).
                    if abierto && notas.len() >= 3 {
                        notas.sort();
                        notas[1] += 12;
                    }
                    if bajo {
                        notas.push(e[1] as i32 - 12);
                    }
                    let notas: Vec<u8> = notas.into_iter().filter(|n| (0..=127).contains(n)).map(|n| n as u8).collect();
                    for &n in &notas {
                        salida.push((t, [e[0], n, v]));
                    }
                    st.acordes.retain(|(k, _)| *k != e[1]);
                    if st.acordes.len() < TECLAS {
                        st.acordes.push((e[1], notas));
                    }
                }
                (0x80 | 0x90, _) => match st.acordes.iter().position(|(k, _)| *k == e[1]) {
                    Some(i) => {
                        let (_, notas) = st.acordes.remove(i);
                        for n in notas {
                            salida.push((t, [0x80 | (e[0] & 0x0F), n, 0]));
                        }
                    }
                    None => salida.push((t, e)),
                },
                _ => salida.push((t, e)),
            }
        }
    }

    /// Escala, Tono y Azar: cada nota sale cambiada; el «note off» suelta la que salió.
    fn cambiar_notas(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado) {
        let escala = match self.tipo {
            TipoMidiFx::Escala if self.p(0) >= 0.5 => escala_cancion(),
            TipoMidiFx::Escala => Some((self.p(1).round() as u8 % 12, self.p(2).round() as u8)),
            _ => escala_cancion(),
        };
        for &(t, e) in entrada {
            match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => {
                    let k = e[1] as i32;
                    let n = match self.tipo {
                        TipoMidiFx::Escala => escala.map_or(k, |(r, ti)| ajustar(k, r, ti)),
                        TipoMidiFx::Tono => {
                            let (r, ti) = escala.unwrap_or((0, 0));
                            let g = self.p(1).round() as i32;
                            let k = if g != 0 { mover_grados(k, g, r, ti) } else { k };
                            k + self.p(0).round() as i32 + 12 * self.p(2).round() as i32
                        }
                        _ => {
                            // Azar: con la probabilidad, otra nota a 1..opciones intervalos.
                            let (prob, opciones, intervalo, hacia) = (self.p(0) / 100.0, self.p(1).round().max(1.0) as i32, self.p(2).round().max(1.0) as i32, self.p(3).round() as i32);
                            if siguiente(&mut st.azar) < prob {
                                let paso = 1 + (siguiente(&mut st.azar) * opciones as f32) as i32 % opciones;
                                let signo = match hacia {
                                    0 => 1,
                                    1 => -1,
                                    _ if siguiente(&mut st.azar) < 0.5 => 1,
                                    _ => -1,
                                };
                                k + signo * paso * intervalo
                            } else {
                                k
                            }
                        }
                    }
                    .clamp(0, 127) as u8;
                    salida.push((t, [e[0], n, v]));
                    st.acordes.retain(|(x, _)| *x != e[1]);
                    if st.acordes.len() < TECLAS {
                        st.acordes.push((e[1], vec![n]));
                    }
                }
                (0x80 | 0x90, _) => match st.acordes.iter().position(|(x, _)| *x == e[1]) {
                    Some(i) => {
                        let (_, ns) = st.acordes.remove(i);
                        for n in ns {
                            salida.push((t, [0x80 | (e[0] & 0x0F), n, 0]));
                        }
                    }
                    None => salida.push((t, e)),
                },
                _ => salida.push((t, e)),
            }
        }
    }

    /// La negra del reloj propio en la muestra `t` del bloque.
    fn negra_de(st: &Estado, t: usize, b: Bloque) -> f64 {
        st.t + t as f64 / b.muestras_negra.max(1.0)
    }

    fn figura(&self, k: usize) -> f64 {
        FIGURAS_LARGAS[(self.p(k).round().max(0.0) as usize).min(FIGURAS_LARGAS.len() - 1)].1
    }

    /// Largo: fijo (se ignora el «note off» y se suelta a la figura) o hasta la siguiente.
    fn largo(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado, b: Bloque) {
        let legato = self.p(0) >= 0.5;
        let figura = self.figura(1);
        for &(t, e) in entrada {
            match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => {
                    if legato {
                        if let Some((n, c)) = st.legato.take() {
                            salida.push((t, [0x80 | c, n, 0]));
                        }
                        st.legato = Some((e[1], e[0] & 0x0F));
                    } else {
                        // Si ya sonaba la misma, se suelta antes de volver a tocarla.
                        st.cola.retain(|(_, x)| !(x[0] & 0xF0 == 0x80 && x[1] == e[1]));
                        salida.push((t, [0x80 | (e[0] & 0x0F), e[1], 0]));
                        st.cola.push((Self::negra_de(st, t, b) + figura, [0x80 | (e[0] & 0x0F), e[1], 0]));
                    }
                    salida.push((t, [e[0], e[1], v]));
                }
                (0x80 | 0x90, _) => {}
                _ => salida.push((t, e)),
            }
        }
    }

    /// Eco: cada nota se repite con la figura, más suave cada vez y corrida en tono.
    fn eco(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado, b: Bloque) {
        let (figura, veces, caida, tono, largo) = (self.figura(0), self.p(1).round().max(1.0) as i32, self.p(2) / 100.0, self.p(3).round() as i32, (self.p(4) / 100.0).clamp(0.05, 1.0) as f64);
        for &(t, e) in entrada {
            salida.push((t, e));
            if e[0] & 0xF0 == 0x90 && e[2] > 0 {
                let base = Self::negra_de(st, t, b);
                let mut v = e[2] as f32;
                for k in 1..=veces {
                    v *= 1.0 - caida;
                    let n = e[1] as i32 + tono * k;
                    if v < 1.0 || !(0..=127).contains(&n) {
                        break;
                    }
                    let a = base + figura * k as f64;
                    st.cola.push((a, [e[0], n as u8, v.round().clamp(1.0, 127.0) as u8]));
                    st.cola.push((a + figura * largo, [0x80 | (e[0] & 0x0F), n as u8, 0]));
                }
            }
        }
    }

    /// Redoble: mientras haya teclas apretadas, suenan en cada paso de la figura.
    fn redoble(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado, b: Bloque) {
        let (figura, gate, acento) = (self.figura(0), (self.p(1) / 100.0).clamp(0.05, 1.0) as f64, self.p(2) >= 0.5);
        let mpn = b.muestras_negra.max(1.0);
        let n0 = if b.sonando { b.negras } else { st.t };
        let n1 = n0 + b.largo as f64 / mpn;
        for &(t, e) in entrada {
            match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => {
                    st.apretadas.retain(|x| x.0 != e[1]);
                    if st.apretadas.len() < TECLAS {
                        st.apretadas.push((e[1], v));
                    }
                    // Suena enseguida; los pasos siguientes van en la rejilla.
                    salida.push((t, [e[0], e[1], v]));
                    st.cola.push((Self::negra_de(st, t, b) + figura * gate, [0x80 | (e[0] & 0x0F), e[1], 0]));
                }
                (0x80 | 0x90, _) => st.apretadas.retain(|x| x.0 != e[1]),
                _ => salida.push((t, e)),
            }
        }
        let mut k = (n0 / figura).ceil() as i64;
        while (k as f64) * figura < n1 {
            if k != st.ultimo && !st.apretadas.is_empty() {
                let at = ((((k as f64) * figura - n0) * mpn).round().max(0.0) as usize).min(b.largo.saturating_sub(1));
                for &(n, v) in &st.apretadas {
                    let v = if acento && k % 4 != 0 { (v as f32 * 0.7).max(1.0) as u8 } else { v };
                    salida.push((at, [0x90, n, v]));
                    st.cola.push((Self::negra_de(st, at, b) + figura * gate, [0x80, n, 0]));
                }
            }
            st.ultimo = k;
            k += 1;
        }
    }

    /// Rasgueo: las notas que llegan juntas salen de a una, separadas por unos milisegundos.
    fn rasgueo(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado, b: Bloque) {
        let (ms, direccion, fuerza) = (self.p(0) as f64, self.p(1).round() as u32, self.p(2));
        // Negras por milisegundo, con la frecuencia real del motor.
        let negras_ms = b.sr.max(1.0) / 1000.0 / b.muestras_negra.max(1.0);
        let mut grupos: Vec<(usize, Vec<MidiEvent>)> = vec![];
        for &(t, e) in entrada {
            match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => match grupos.last_mut() {
                    Some((g, v)) if *g == t => v.push(e),
                    _ => grupos.push((t, vec![e])),
                },
                (0x80 | 0x90, _) => match st.corridas.iter().position(|x| x.0 == e[1]) {
                    Some(i) => {
                        let (_, corrido) = st.corridas.remove(i);
                        st.cola.push((Self::negra_de(st, t, b) + corrido, [0x80 | (e[0] & 0x0F), e[1], 0]));
                    }
                    None => salida.push((t, e)),
                },
                _ => salida.push((t, e)),
            }
        }
        for (t, mut notas) in grupos {
            notas.sort_by_key(|e| e[1]);
            let hacia_abajo = match direccion {
                1 => true,
                2 => st.rasgueos % 2 == 1,
                _ => false,
            };
            if hacia_abajo {
                notas.reverse();
            }
            st.rasgueos += 1;
            let base = Self::negra_de(st, t, b);
            for (k, e) in notas.into_iter().enumerate() {
                let corrido = k as f64 * ms * negras_ms;
                let v = (e[2] as f32 + fuerza * k as f32).round().clamp(1.0, 127.0) as u8;
                if k == 0 {
                    salida.push((t, [e[0], e[1], v]));
                } else {
                    st.cola.push((base + corrido, [e[0], e[1], v]));
                }
                st.corridas.retain(|x| x.0 != e[1]);
                if st.corridas.len() < TECLAS {
                    st.corridas.push((e[1], corrido));
                }
            }
        }
    }

    /// Modulador: una onda al ritmo del tempo (o una envolvente que arranca con cada nota) que manda
    /// un control o el pitch bend (solo si cambia), o deja en `modulacion` el valor para un
    /// parámetro de un efecto de la pista.
    fn modulador(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado, b: Bloque) {
        salida.extend_from_slice(entrada);
        let (destino, forma, ciclo, prof, centro) = (self.p(0).round() as u32, self.p(1).round() as u32, self.figura(2), self.p(3) / 100.0, self.p(4));
        let mpn = b.muestras_negra.max(1.0);
        let envolvente = forma == 5;
        // Milisegundos por negra (la envolvente se mide en ms).
        let ms_negra = mpn / b.sr.max(1.0) * 1000.0;
        let (ataque, caida, sosten, soltar) = (self.p(7) as f64, self.p(8) as f64, (self.p(9) / 100.0).clamp(0.0, 1.0), self.p(10) as f64);
        let nivel = |st: &Estado, negra: f64| -> f32 {
            // Sin notas todavía, `env_desde` es −∞ y queda en 0.
            let ms = ((negra - st.env_desde) * ms_negra).max(0.0);
            if st.env_teclas > 0 {
                if ms < ataque {
                    (ms / ataque.max(1e-3)) as f32
                } else if ms < ataque + caida {
                    1.0 - (1.0 - sosten) * ((ms - ataque) / caida.max(1e-3)) as f32
                } else {
                    sosten
                }
            } else if ms < soltar {
                st.env_nivel * (1.0 - (ms / soltar.max(1e-3)) as f32)
            } else {
                0.0
            }
        };
        if envolvente {
            for &(t, e) in entrada {
                let ahora = Self::negra_de(st, t, b);
                match (e[0] & 0xF0, e[2]) {
                    (0x90, v) if v > 0 => {
                        st.env_teclas += 1;
                        st.env_desde = ahora;
                    }
                    (0x80 | 0x90, _) if st.env_teclas > 0 => {
                        if st.env_teclas == 1 {
                            st.env_nivel = nivel(st, ahora);
                            st.env_desde = ahora;
                        }
                        st.env_teclas -= 1;
                    }
                    _ => {}
                }
            }
        }
        // La envolvente va con el reloj propio y una rejilla más fina (1/128 de negra).
        let n0 = if b.sonando && !envolvente { b.negras } else { st.t };
        let n1 = n0 + b.largo as f64 / mpn;
        let paso = if envolvente { 1.0 / 128.0 } else { 1.0 / 32.0 };
        let mut k = (n0 / paso).ceil() as i64;
        let mut ultimo = None;
        while (k as f64) * paso < n1 {
            let negra = k as f64 * paso;
            let fase = (negra / ciclo).fract() as f32;
            let onda = match forma {
                1 => 1.0 - 4.0 * (fase - 0.5).abs(),
                2 => 2.0 * fase - 1.0,
                3 => if fase < 0.5 { 1.0 } else { -1.0 },
                4 => {
                    // Al azar: un valor nuevo por ciclo.
                    let ciclo_n = (negra / ciclo).floor() as u32;
                    let mut s = ciclo_n.wrapping_mul(2_654_435_761) | 1;
                    siguiente(&mut s) * 2.0 - 1.0
                }
                5 => nivel(st, negra),
                _ => (std::f32::consts::TAU * fase).sin(),
            };
            let at = (((negra - n0) * mpn).round().max(0.0) as usize).min(b.largo.saturating_sub(1));
            match destino {
                4 => {
                    let v = (8192.0 + onda * prof * 8191.0).round().clamp(0.0, 16383.0) as i32;
                    if v != st.valor {
                        salida.push((at, [0xE0, (v & 0x7F) as u8, ((v >> 7) & 0x7F) as u8]));
                        st.valor = v;
                    }
                }
                5 => {
                    // La envolvente va del centro hacia arriba; la onda, alrededor del centro.
                    let base = centro / 127.0;
                    ultimo = Some(if envolvente { base + onda * prof * (1.0 - base) } else { base + onda * prof * 0.5 }.clamp(0.0, 1.0));
                }
                _ => {
                    let cc = [1u8, 11, 74, 7][destino.min(3) as usize];
                    let v = if envolvente { centro + onda * prof * (127.0 - centro) } else { centro + onda * prof * 63.5 };
                    let v = v.round().clamp(0.0, 127.0) as i32;
                    if v != st.valor {
                        salida.push((at, [0xB0, cc, v as u8]));
                        st.valor = v;
                    }
                }
            }
            k += 1;
        }
        if destino == 5 {
            if let Some(v) = ultimo {
                self.modulacion.set(v);
            }
        } else {
            self.modulacion.set(-1.0);
        }
    }

    /// Divisor: cada nota cae en la zona de abajo o de arriba (por tecla o por fuerza); la zona
    /// puede no pasar y cada una tiene su tono.
    fn divisor(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado) {
        let (por_fuerza, corte_nota, corte_fuerza, pasa) = (self.p(0) >= 0.5, self.p(1).round() as u8, self.p(2).round() as u8, self.p(3).round() as usize);
        let tonos = [self.p(4).round() as i32, self.p(5).round() as i32];
        for &(t, e) in entrada {
            match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => {
                    let zona = if por_fuerza { v >= corte_fuerza } else { e[1] >= corte_nota } as usize;
                    if pasa == 2 || pasa == zona {
                        let n = (e[1] as i32 + tonos[zona]).clamp(0, 127) as u8;
                        salida.push((t, [e[0], n, v]));
                        recordar(st, e[1], vec![n]);
                    } else {
                        recordar(st, e[1], vec![]);
                    }
                }
                (0x80 | 0x90, _) => {
                    if !soltar(st, t, e, salida) {
                        salida.push((t, e));
                    }
                }
                _ => salida.push((t, e)),
            }
        }
    }

    /// Mono: de las teclas apretadas suena una (la última, la más alta o la más baja).
    fn mono(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado) {
        let (prioridad, volver, legato) = (self.p(0).round() as u32, self.p(1) >= 0.5, self.p(2) >= 0.5);
        // Portamento: el tiempo (CC 5) y encendido (CC 65), para instrumentos que lo usan.
        let porta = self.p(3).round() as i32;
        if porta != st.portamento {
            salida.push((0, [0xB0, 5, porta.clamp(0, 127) as u8]));
            salida.push((0, [0xB0, 65, if porta > 0 { 127 } else { 0 }]));
            st.portamento = porta;
        }
        for &(t, e) in entrada {
            let on = match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => {
                    st.apretadas.retain(|x| x.0 != e[1]);
                    if st.apretadas.len() < TECLAS {
                        st.apretadas.push((e[1], v));
                    }
                    true
                }
                (0x80 | 0x90, _) => {
                    st.apretadas.retain(|x| x.0 != e[1]);
                    false
                }
                _ => {
                    salida.push((t, e));
                    continue;
                }
            };
            let elegida = match prioridad {
                1 => st.apretadas.iter().max_by_key(|x| x.0),
                2 => st.apretadas.iter().min_by_key(|x| x.0),
                _ => st.apretadas.last(),
            }
            .copied();
            let quiere = if on || volver {
                elegida
            } else if st.mono.is_some_and(|m| m.0 == e[1]) {
                None
            } else {
                st.mono.map(|m| (m.0, 0))
            };
            if quiere.map(|q| q.0) == st.mono.map(|m| m.0) {
                continue;
            }
            let canal = e[0] & 0x0F;
            let viejo = st.mono.take();
            let apagar = |salida: &mut Vec<(usize, MidiEvent)>| {
                if let Some((n, c)) = viejo {
                    salida.push((t, [0x80 | c, n, 0]));
                }
            };
            // Legato: la nueva antes de soltar la anterior (los sintes deslizan sin volver a atacar).
            if !legato {
                apagar(salida);
            }
            if let Some((n, v)) = quiere {
                salida.push((t, [0x90 | canal, n, v.max(1)]));
                st.mono = Some((n, canal));
            }
            if legato {
                apagar(salida);
            }
        }
    }

    /// Mapa: hasta cuatro notas cambian por otras; las demás pasan o se quitan.
    fn mapa(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado) {
        let quitar = self.p(8) >= 0.5;
        let destino = |k: u8| (0..4).find(|&i| self.p(i * 2).round() as u8 == k).map(|i| self.p(i * 2 + 1).round().clamp(0.0, 127.0) as u8);
        for &(t, e) in entrada {
            match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => match destino(e[1]) {
                    Some(n) => {
                        salida.push((t, [e[0], n, v]));
                        recordar(st, e[1], vec![n]);
                    }
                    None if quitar => recordar(st, e[1], vec![]),
                    None => {
                        salida.push((t, e));
                        recordar(st, e[1], vec![e[1]]);
                    }
                },
                (0x80 | 0x90, _) => {
                    if !soltar(st, t, e, salida) && !quitar {
                        salida.push((t, e));
                    }
                }
                (0xA0, _) => match destino(e[1]) {
                    Some(n) => salida.push((t, [e[0], n, e[2]])),
                    None if quitar => {}
                    None => salida.push((t, e)),
                },
                _ => salida.push((t, e)),
            }
        }
    }

    /// Filtro: deja pasar o quita cada tipo de mensaje, un canal, un rango de notas y las notas más
    /// suaves que un mínimo.
    fn filtro(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado) {
        let quita = |k: usize| self.p(k) >= 0.5;
        let canal = self.p(5).round() as u8;
        let (baja, alta, minima) = (self.p(6).round() as u8, self.p(7).round() as u8, self.p(8).round() as u8);
        for &(t, e) in entrada {
            let tipo = e[0] & 0xF0;
            let canal_ok = canal == 0 || tipo >= 0xF0 || e[0] & 0x0F == (canal - 1) & 0x0F;
            match (tipo, e[2]) {
                (0x90, v) if v > 0 => {
                    if canal_ok && !quita(0) && (baja.min(alta)..=alta.max(baja)).contains(&e[1]) && v >= minima {
                        salida.push((t, e));
                        recordar(st, e[1], vec![e[1]]);
                    } else {
                        recordar(st, e[1], vec![]);
                    }
                }
                (0x80 | 0x90, _) => {
                    if !soltar(st, t, e, salida) && canal_ok && !quita(0) {
                        salida.push((t, e));
                    }
                }
                // Los controles internos de cada nota (ganancia y ataque) siempre pasan.
                (0xB0, _) if e[1] == crate::CC_GANANCIA || e[1] == crate::CC_ATAQUE => salida.push((t, e)),
                (0xB0, _) if quita(1) || !canal_ok => {}
                (0xE0, _) if quita(2) || !canal_ok => {}
                (0xA0 | 0xD0, _) if quita(3) || !canal_ok => {}
                (0xC0, _) if quita(4) || !canal_ok => {}
                _ => salida.push((t, e)),
            }
        }
    }

    /// Pedal: con el sustain abajo, las notas soltadas siguen sonando hasta levantarlo; el
    /// sostenuto sostiene solo las que estaban apretadas al bajarlo.
    fn pedal(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado) {
        let (sostener, sostenuto, maneja) = (self.p(0) >= 0.5, self.p(1) >= 0.5, self.p(2) >= 0.5);
        if !maneja {
            st.pedales[2] = false;
        }
        Self::pedales(st, 0, salida, sostener, sostenuto);
        for &(t, e) in entrada {
            match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => {
                    // Si seguía sonando por el pedal, se suelta antes de volver a tocarla.
                    if let Some(i) = st.retenidas.iter().position(|x| x.0 == e[1]) {
                        let (n, c) = st.retenidas.remove(i);
                        salida.push((t, [0x80 | c, n, 0]));
                    }
                    st.apretadas.retain(|x| x.0 != e[1]);
                    if st.apretadas.len() < TECLAS {
                        st.apretadas.push((e[1], v));
                    }
                    salida.push((t, e));
                }
                (0x80 | 0x90, _) => {
                    st.apretadas.retain(|x| x.0 != e[1]);
                    let sost = sostener || st.pedales[2];
                    if sost || (sostenuto && st.sostenuto.contains(&e[1])) {
                        if !st.retenidas.iter().any(|x| x.0 == e[1]) && st.retenidas.len() < 128 {
                            st.retenidas.push((e[1], e[0] & 0x0F));
                        }
                    } else {
                        salida.push((t, e));
                    }
                }
                (0xB0, _) if maneja && e[1] == 64 => {
                    st.pedales[2] = e[2] >= 64;
                    Self::pedales(st, t, salida, sostener, sostenuto);
                }
                _ => salida.push((t, e)),
            }
        }
    }

    /// Lo que pasa cuando un pedal sube o baja: sueltan las notas que ya no sostiene nadie.
    fn pedales(st: &mut Estado, t: usize, salida: &mut Vec<(usize, MidiEvent)>, sostener: bool, sostenuto: bool) {
        let sost = sostener || st.pedales[2];
        if sostenuto && !st.pedales[1] {
            st.sostenuto = st.apretadas.iter().map(|x| x.0).collect();
        }
        if !sostenuto && st.pedales[1] {
            st.sostenuto.clear();
        }
        if !sost {
            let apretadas = &st.apretadas;
            let sostenuto_toma = &st.sostenuto;
            st.retenidas.retain(|&(n, c)| {
                let sigue = sostenuto_toma.contains(&n) || apretadas.iter().any(|x| x.0 == n);
                if !sigue {
                    salida.push((t, [0x80 | c, n, 0]));
                }
                sigue
            });
        }
        st.pedales[0] = sost;
        st.pedales[1] = sostenuto;
    }

    fn arpegiar(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado, b: Bloque) {
        let modo = self.p(0).round() as usize;
        let figura = FIGURA_NEGRAS[(self.p(1).round() as usize).min(FIGURA_NEGRAS.len() - 1)];
        let octavas = (self.p(2).round() as usize).clamp(1, 4);
        let gate = (self.p(3) / 100.0).clamp(0.05, 1.0) as f64;
        let swing = (self.p(4) / 100.0).clamp(0.0, 0.75) as f64;
        let vel_fija = self.p(5).round() as u8;
        let mpn = b.muestras_negra.max(1.0);
        // El reloj: el de la canción si suena; si no, uno propio que arranca con la primera tecla.
        let n0 = if b.sonando { b.negras } else { st.reloj };
        let n1 = n0 + b.largo as f64 / mpn;
        let muestra = |negra: f64| (((negra - n0) * mpn).round().max(0.0) as usize).min(b.largo.saturating_sub(1));
        // Las teclas: se apuntan (no suenan solas); lo demás pasa igual.
        let mut cambios: Vec<(usize, bool, u8, u8)> = vec![];
        for &(t, e) in entrada {
            match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => cambios.push((t, true, e[1], v)),
                (0x80 | 0x90, _) => cambios.push((t, false, e[1], 0)),
                _ => salida.push((t, e)),
            }
        }
        let aplicar = |st: &mut Estado, hasta: usize, cambios: &mut Vec<(usize, bool, u8, u8)>| {
            while let Some(&(t, on, nota, v)) = cambios.first() {
                if t > hasta {
                    break;
                }
                cambios.remove(0);
                st.apretadas.retain(|(n, _)| *n != nota);
                if on && st.apretadas.len() < TECLAS {
                    st.apretadas.push((nota, v));
                }
            }
        };
        // Si la canción saltó (loop, otro lugar), el arpegiador sigue desde ahí.
        if b.sonando && ((n0 - st.reloj).abs() > 1e-6) {
            st.ultimo_paso = (n0 / figura).ceil() as i64 - 1;
            if let Some((n, _)) = st.sonando.take() {
                salida.push((0, [0x80, n, 0]));
            }
        }
        // Pasos que caen en este bloque: en la grilla de la figura, los impares corridos por el swing.
        let primero = ((n0 / figura).floor() as i64).max(st.ultimo_paso + 1).max((n0 / figura).floor() as i64);
        let mut k = primero;
        loop {
            let base = k as f64 * figura;
            let inicio = base + if k % 2 == 1 { swing * figura * 0.5 } else { 0.0 };
            if inicio >= n1 {
                break;
            }
            if inicio < n0 {
                k += 1;
                continue;
            }
            let t = muestra(inicio);
            aplicar(st, t, &mut cambios);
            // Se apaga la anterior.
            if let Some((n, _)) = st.sonando.take() {
                salida.push((t, [0x80, n, 0]));
            }
            if !st.apretadas.is_empty() {
                let mut lista: Vec<(u8, u8)> = st.apretadas.clone();
                if modo != 4 {
                    lista.sort_by_key(|x| x.0);
                }
                let mut todas: Vec<(u8, u8)> = (0..octavas).flat_map(|o| lista.iter().filter_map(move |&(n, v)| (n as usize + o * 12 <= 127).then_some(((n as usize + o * 12) as u8, v)))).collect();
                if modo == 1 {
                    todas.reverse();
                }
                let largo = todas.len();
                let i = match modo {
                    2 if largo > 1 => {
                        // Arriba y abajo, sin repetir las puntas.
                        let ciclo = 2 * largo - 2;
                        let p = st.paso % ciclo;
                        if p < largo { p } else { ciclo - p }
                    }
                    3 => (siguiente(&mut st.azar) * largo as f32) as usize % largo,
                    _ => st.paso % largo,
                };
                let (n, v) = todas[i.min(largo - 1)];
                let v = if vel_fija > 0 { vel_fija } else { v };
                salida.push((t, [0x90, n, v]));
                st.sonando = Some((n, inicio + figura * gate));
                st.paso += 1;
            } else {
                st.paso = 0;
            }
            st.ultimo_paso = k;
            k += 1;
        }
        aplicar(st, usize::MAX, &mut cambios);
        // Gate: la nota que suena se apaga dentro del bloque si le toca.
        if let Some((n, fin)) = st.sonando
            && fin < n1
        {
            salida.push((muestra(fin.max(n0)), [0x80, n, 0]));
            st.sonando = None;
        }
        // Sin teclas, no queda nada sonando.
        if st.apretadas.is_empty()
            && let Some((n, _)) = st.sonando.take()
        {
            salida.push((b.largo.saturating_sub(1), [0x80, n, 0]));
        }
        if b.sonando {
            st.reloj = n1;
        } else if st.apretadas.is_empty() && st.sonando.is_none() {
            // En vivo, el reloj propio vuelve a empezar con la próxima tecla.
            st.reloj = 0.0;
            st.ultimo_paso = -1;
        } else {
            st.reloj = n1;
        }
    }
}

/// Apunta qué notas salieron por la tecla `k` (para soltar las mismas con su «note off»).
fn recordar(st: &mut Estado, k: u8, notas: Vec<u8>) {
    st.acordes.retain(|(x, _)| *x != k);
    if st.acordes.len() < TECLAS {
        st.acordes.push((k, notas));
    }
}

/// El «note off» de una tecla apuntada: suelta lo que salió por ella. `false` si no estaba.
fn soltar(st: &mut Estado, t: usize, e: MidiEvent, salida: &mut Vec<(usize, MidiEvent)>) -> bool {
    let Some(i) = st.acordes.iter().position(|(x, _)| *x == e[1]) else { return false };
    let (_, notas) = st.acordes.remove(i);
    for n in notas {
        salida.push((t, [0x80 | (e[0] & 0x0F), n, 0]));
    }
    true
}

fn siguiente(s: &mut u32) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    *s as f32 / u32::MAX as f32
}

/// Pasa eventos por una cadena de efectos MIDI fuera del tiempo real (para «Aplicar a la región»):
/// `eventos` en muestras absolutas, desde 0 hasta `fin`, al tempo `muestras_negra`. Devuelve los
/// eventos resultantes, en muestras absolutas.
pub fn procesar_offline(cadena: &[&MidiFx], eventos: &[(u64, MidiEvent)], fin: u64, muestras_negra: f64, sr: f64) -> Vec<(u64, MidiEvent)> {
    const BLOQUE: usize = 256;
    let mut fuera = vec![];
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let mut pos = 0u64;
    let mut i = 0;
    while pos < fin + BLOQUE as u64 * 4 {
        a.clear();
        while i < eventos.len() && eventos[i].0 < pos + BLOQUE as u64 {
            a.push(((eventos[i].0.saturating_sub(pos)) as usize, eventos[i].1));
            i += 1;
        }
        let bloque = Bloque { negras: pos as f64 / muestras_negra, sr, muestras_negra, largo: BLOQUE, sonando: true };
        for fx in cadena {
            fx.procesar(&a, &mut b, bloque);
            std::mem::swap(&mut a, &mut b);
        }
        fuera.extend(a.iter().map(|&(t, e)| (pos + t as u64, e)));
        pos += BLOQUE as u64;
    }
    fuera
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn bloque(negras: f64, largo: usize) -> Bloque {
        Bloque { negras, sr: 48_000.0, muestras_negra: 1000.0, largo, sonando: true }
    }

    #[test]
    fn velocidad_escala_suma_y_limita() {
        let fx = MidiFx::new(TipoMidiFx::Velocidad);
        fx.params[0].set(50.0);
        fx.params[1].set(10.0);
        fx.params[4].set(40.0);
        let mut s = vec![];
        fx.procesar(&[(0, [0x90, 60, 100]), (5, [0x90, 62, 20]), (9, [0x80, 60, 0])], &mut s, bloque(0.0, 64));
        assert_eq!(s, vec![(0, [0x90, 60, 40]), (5, [0x90, 62, 20]), (9, [0x80, 60, 0])]);
    }

    #[test]
    fn acordes_tocan_y_sueltan_las_mismas_notas() {
        let fx = MidiFx::new(TipoMidiFx::Acordes);
        fx.params[0].set(1.0);
        fx.params[1].set(1.0);
        let mut s = vec![];
        fx.procesar(&[(0, [0x90, 60, 90])], &mut s, bloque(0.0, 64));
        let mut on: Vec<u8> = s.iter().map(|e| e.1[1]).collect();
        on.sort();
        // Do menor en primera inversión: Mib, Sol, Do arriba.
        assert_eq!(on, vec![63, 67, 72]);
        fx.procesar(&[(3, [0x80, 60, 0])], &mut s, bloque(0.0, 64));
        let mut off: Vec<u8> = s.iter().map(|e| e.1[1]).collect();
        off.sort();
        assert_eq!(off, on);
        assert!(s.iter().all(|e| e.1[0] & 0xF0 == 0x80));
    }

    #[test]
    fn arpegiador_toca_una_por_figura_hacia_arriba() {
        let fx = MidiFx::new(TipoMidiFx::Arpegiador);
        fx.params[1].set(1.0); // corcheas: un paso cada 500 muestras
        let (mut s, mut todo) = (vec![], vec![]);
        // Un acorde apretado y 4 negras.
        fx.procesar(&[(0, [0x90, 64, 100]), (0, [0x90, 60, 100]), (0, [0x90, 67, 100])], &mut s, bloque(0.0, 1000));
        todo.extend(s.iter().map(|e| e.0 as u64).zip(s.iter().map(|e| e.1)));
        for k in 1..4 {
            fx.procesar(&[], &mut s, bloque(k as f64, 1000));
            todo.extend(s.iter().map(|e| (e.0 + k * 1000) as u64).zip(s.iter().map(|e| e.1)));
        }
        let ons: Vec<(u64, u8)> = todo.iter().filter(|e| e.1[0] == 0x90).map(|e| (e.0, e.1[1])).collect();
        assert_eq!(ons[..4], [(0, 60), (500, 64), (1000, 67), (1500, 60)]);
        assert_eq!(ons.len(), 8);
        // Cada nota se apaga antes de la siguiente (gate 80 %).
        let offs = todo.iter().filter(|e| e.1[0] == 0x80).count();
        assert!(offs >= 7);
    }

    #[test]
    fn arpegiador_sigue_tras_un_salto_atras() {
        let fx = MidiFx::new(TipoMidiFx::Arpegiador);
        fx.params[1].set(0.0); // negras
        let mut s = vec![];
        fx.procesar(&[(0, [0x90, 60, 100])], &mut s, bloque(0.0, 1000));
        fx.procesar(&[], &mut s, bloque(1.0, 1000));
        // El loop vuelve al principio: tiene que volver a sonar en la negra 0.
        fx.procesar(&[], &mut s, bloque(0.0, 1000));
        assert!(s.iter().any(|e| e.0 == 0 && e.1[0] == 0x90), "{s:?}");
    }

    #[test]
    fn aplicar_a_notas_fuera_del_tiempo_real() {
        let arp = MidiFx::new(TipoMidiFx::Arpegiador);
        arp.params[1].set(0.0); // negras
        let eventos = vec![(0, [0x90, 60, 100]), (0, [0x90, 64, 100]), (4000, [0x80, 60, 0]), (4000, [0x80, 64, 0])];
        let r = procesar_offline(&[&arp], &eventos, 4000, 1000.0, 48_000.0);
        let ons: Vec<(u64, u8)> = r.iter().filter(|e| e.1[0] == 0x90).map(|e| (e.0, e.1[1])).collect();
        assert_eq!(ons, vec![(0, 60), (1000, 64), (2000, 60), (3000, 64)]);
    }

    /// Pasa eventos por el efecto en bloques de 100 muestras (1 negra = 1000 muestras) durante
    /// `bloques` bloques; devuelve (muestra absoluta, evento).
    fn correr(fx: &MidiFx, eventos: &[(u64, MidiEvent)], bloques: u64) -> Vec<(u64, MidiEvent)> {
        let mut todo = vec![];
        let mut s = vec![];
        for k in 0..bloques {
            let ent: Vec<(usize, MidiEvent)> = eventos.iter().filter(|e| e.0 / 100 == k).map(|e| ((e.0 % 100) as usize, e.1)).collect();
            fx.procesar(&ent, &mut s, Bloque { negras: k as f64 / 10.0, sr: 48_000.0, muestras_negra: 1000.0, largo: 100, sonando: true });
            todo.extend(s.iter().map(|e| (k * 100 + e.0 as u64, e.1)));
        }
        todo
    }

    #[test]
    fn escala_tono_y_suelta_lo_mismo() {
        let fx = MidiFx::new(TipoMidiFx::Escala);
        fx.params[0].set(0.0); // escala propia: Do mayor
        let r = correr(&fx, &[(0, [0x90, 61, 100]), (50, [0x80, 61, 0])], 1);
        assert_eq!(r, vec![(0, [0x90, 60, 100]), (50, [0x80, 60, 0])]);
        let tono = MidiFx::new(TipoMidiFx::Tono);
        tono.params[0].set(7.0);
        let r = correr(&tono, &[(0, [0x90, 60, 100]), (50, [0x80, 60, 0])], 1);
        assert_eq!(r, vec![(0, [0x90, 67, 100]), (50, [0x80, 67, 0])]);
    }

    #[test]
    fn eco_repite_mas_suave() {
        let fx = MidiFx::new(TipoMidiFx::Eco);
        fx.params[0].set(3.0); // 1/4: cada 1000 muestras
        fx.params[1].set(2.0);
        fx.params[2].set(50.0);
        let r = correr(&fx, &[(0, [0x90, 60, 100])], 30);
        let ons: Vec<(u64, u8)> = r.iter().filter(|e| e.1[0] == 0x90).map(|e| (e.0, e.1[2])).collect();
        assert_eq!(ons, vec![(0, 100), (1000, 50), (2000, 25)]);
        // Cada repetición se suelta.
        assert_eq!(r.iter().filter(|e| e.1[0] == 0x80).count(), 2);
    }

    #[test]
    fn largo_fijo_y_rasgueo() {
        let fx = MidiFx::new(TipoMidiFx::Largo);
        fx.params[1].set(4.0); // 1/8: 500 muestras
        let r = correr(&fx, &[(0, [0x90, 60, 100]), (50, [0x80, 60, 0])], 10);
        let off: Vec<u64> = r.iter().filter(|e| e.1[0] == 0x80 && e.0 > 0).map(|e| e.0).collect();
        assert_eq!(off, vec![500]);
        let ras = MidiFx::new(TipoMidiFx::Rasgueo);
        ras.params[0].set(10.0); // 10 ms = 480 muestras a 48 kHz; 1 negra = 1000 → 0,48 negras
        let r = correr(&ras, &[(0, [0x90, 64, 100]), (0, [0x90, 60, 100]), (0, [0x90, 67, 100])], 20);
        let ons: Vec<(u64, u8)> = r.iter().filter(|e| e.1[0] == 0x90).map(|e| (e.0, e.1[1])).collect();
        assert_eq!(ons.iter().map(|e| e.1).collect::<Vec<_>>(), vec![60, 64, 67]);
        assert!(ons[1].0 > ons[0].0 && ons[2].0 > ons[1].0, "{ons:?}");
    }

    #[test]
    fn redoble_y_modulador() {
        let fx = MidiFx::new(TipoMidiFx::Redoble);
        fx.params[0].set(4.0); // 1/8
        let r = correr(&fx, &[(0, [0x90, 60, 100]), (1990, [0x80, 60, 0])], 30);
        let ons = r.iter().filter(|e| e.1[0] == 0x90).count();
        assert!((4..=5).contains(&ons), "{ons}");
        let m = MidiFx::new(TipoMidiFx::Modulador);
        let r = correr(&m, &[], 40);
        let valores: Vec<u8> = r.iter().filter(|e| e.1[0] == 0xB0 && e.1[1] == 1).map(|e| e.1[2]).collect();
        assert!(valores.len() > 20 && valores.iter().max() > valores.iter().min());
    }

    fn notas_de(r: &[(u64, MidiEvent)], estado: u8) -> Vec<(u64, u8)> {
        r.iter().filter(|e| e.1[0] & 0xF0 == estado && (estado != 0x90 || e.1[2] > 0)).map(|e| (e.0, e.1[1])).collect()
    }

    #[test]
    fn divisor_y_mapa() {
        let fx = MidiFx::new(TipoMidiFx::Divisor);
        fx.params[3].set(1.0); // solo arriba de Do4 (60)
        fx.params[5].set(12.0);
        let r = correr(&fx, &[(0, [0x90, 48, 100]), (0, [0x90, 64, 100]), (50, [0x80, 48, 0]), (50, [0x80, 64, 0])], 1);
        assert_eq!(notas_de(&r, 0x90), vec![(0, 76)]);
        assert_eq!(notas_de(&r, 0x80), vec![(50, 76)]);
        let m = MidiFx::new(TipoMidiFx::Mapa);
        m.params[1].set(40.0); // 36 → 40
        m.params[8].set(1.0); // las demás se quitan
        let r = correr(&m, &[(0, [0x90, 36, 100]), (0, [0x90, 50, 100]), (50, [0x80, 36, 0]), (50, [0x80, 50, 0])], 1);
        assert_eq!(notas_de(&r, 0x90), vec![(0, 40)]);
        assert_eq!(notas_de(&r, 0x80), vec![(50, 40)]);
    }

    #[test]
    fn mono_vuelve_a_la_anterior() {
        let fx = MidiFx::new(TipoMidiFx::Mono);
        fx.params[2].set(0.0); // sin legato: suelta antes de tocar
        let r = correr(&fx, &[(0, [0x90, 60, 100]), (10, [0x90, 64, 100]), (20, [0x80, 64, 0]), (30, [0x80, 60, 0])], 1);
        let ons = notas_de(&r, 0x90);
        assert_eq!(ons, vec![(0, 60), (10, 64), (20, 60)]);
        // Nunca suenan dos a la vez: cada nota nueva va después de soltar la anterior.
        let offs = notas_de(&r, 0x80);
        assert_eq!(offs, vec![(10, 60), (20, 64), (30, 60)]);
    }

    #[test]
    fn filtro_quita_controles_y_rango() {
        let fx = MidiFx::new(TipoMidiFx::Filtro);
        fx.params[1].set(1.0); // se quitan los CC
        fx.params[7].set(72.0); // hasta Do5
        let r = correr(&fx, &[(0, [0xB0, 1, 64]), (0, [0xB0, crate::CC_GANANCIA, 100]), (0, [0x90, 60, 100]), (0, [0x90, 80, 100]), (5, [0xE0, 0, 64]), (50, [0x80, 60, 0]), (50, [0x80, 80, 0])], 1);
        assert_eq!(notas_de(&r, 0x90), vec![(0, 60)]);
        assert_eq!(notas_de(&r, 0x80), vec![(50, 60)]);
        let ccs: Vec<u8> = r.iter().filter(|e| e.1[0] == 0xB0).map(|e| e.1[1]).collect();
        assert_eq!(ccs, vec![crate::CC_GANANCIA]);
        assert!(r.iter().any(|e| e.1[0] == 0xE0));
    }

    #[test]
    fn pedal_sostiene_hasta_levantarlo() {
        let fx = MidiFx::new(TipoMidiFx::Pedal);
        // Pedal del teclado manejado por el efecto: el CC 64 no pasa.
        let r = correr(&fx, &[(0, [0xB0, 64, 127]), (10, [0x90, 60, 100]), (20, [0x80, 60, 0]), (80, [0xB0, 64, 0])], 1);
        assert_eq!(notas_de(&r, 0x80), vec![(80, 60)]);
        assert!(!r.iter().any(|e| e.1[0] == 0xB0));
        // Sostenuto: solo las que estaban apretadas al bajarlo.
        let s = MidiFx::new(TipoMidiFx::Pedal);
        let mut o = vec![];
        s.procesar(&[(0, [0x90, 60, 100])], &mut o, bloque(0.0, 100));
        s.params[1].set(1.0);
        s.procesar(&[(0, [0x90, 64, 100]), (10, [0x80, 60, 0]), (10, [0x80, 64, 0])], &mut o, bloque(0.1, 100));
        assert_eq!(o.iter().filter(|e| e.1[0] == 0x80).map(|e| e.1[1]).collect::<Vec<_>>(), vec![64]);
        s.params[1].set(0.0);
        s.procesar(&[], &mut o, bloque(0.2, 100));
        assert_eq!(o, vec![(0, [0x80, 60, 0])]);
    }

    #[test]
    fn modulador_envolvente_y_a_un_efecto() {
        let m = MidiFx::new(TipoMidiFx::Modulador);
        m.params[1].set(5.0); // envolvente
        m.params[4].set(0.0); // desde 0
        m.params[3].set(100.0);
        m.params[7].set(0.0); // sin ataque
        m.params[8].set(0.0);
        m.params[9].set(100.0); // sostén al máximo
        m.params[10].set(10.0); // suelta en 10 ms (480 muestras)
        let r = correr(&m, &[(0, [0x90, 60, 100]), (1000, [0x80, 60, 0])], 30);
        let v: Vec<(u64, u8)> = r.iter().filter(|e| e.1[0] == 0xB0).map(|e| (e.0, e.1[2])).collect();
        assert!(v.iter().any(|x| x.1 == 127), "{v:?}");
        assert_eq!(v.last().map(|x| x.1), Some(0), "{v:?}");
        assert!(v.last().unwrap().0 > 1000 && v.last().unwrap().0 < 1700, "{v:?}");
        // Hacia un efecto: no manda MIDI, deja el valor en `modulacion`.
        m.params[0].set(5.0);
        let r = correr(&m, &[(0, [0x90, 60, 100])], 3);
        assert!(r.iter().all(|e| e.1[0] != 0xB0));
        assert!((m.modulacion.get() - 1.0).abs() < 1e-3, "{}", m.modulacion.get());
    }
}
