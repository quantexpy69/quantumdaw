//! Una pista de la canción (sin interfaz): sus regiones, efectos, instrumento, envíos, entrada y
//! automatización, y el nodo que le da al motor de audio. La usan la interfaz de Slint y la de GTK.
use engine::{Clip, Fx, Node, Params, Sampler, Synth};
use std::sync::Arc;

/// Entrada de una pista de audio.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntradaAudio {
    Ninguna,
    /// Un canal (desde 0).
    Mono(usize),
    /// Un par: el canal y el siguiente.
    Estereo(usize),
}

impl EntradaAudio {
    /// Canales (izquierdo, derecho) para el motor, si la interfaz los tiene.
    pub fn canales(self, canales: usize) -> Option<(usize, usize)> {
        match self {
            Self::Ninguna => None,
            Self::Mono(k) if k < canales => Some((k, k)),
            Self::Estereo(k) if k + 1 < canales => Some((k, k + 1)),
            // Un par en una interfaz de una sola entrada: esa entrada en los dos lados.
            Self::Estereo(0) if canales == 1 => Some((0, 0)),
            _ => None,
        }
    }

    pub fn etiqueta(self) -> String {
        match self {
            Self::Ninguna => "Sin entrada".into(),
            Self::Mono(k) => format!("Entrada {}", k + 1),
            Self::Estereo(k) => format!("Entradas {}+{}", k + 1, k + 2),
        }
    }

    /// Todas las que permite una interfaz de `canales` entradas: los pares estéreo, cada canal
    /// suelto y ninguna.
    pub fn opciones(canales: usize) -> Vec<Self> {
        let mut v: Vec<Self> = (0..canales.saturating_sub(1)).step_by(2).map(Self::Estereo).collect();
        v.extend((0..canales).map(Self::Mono));
        v.push(Self::Ninguna);
        v
    }

    /// Para el proyecto: primer canal (`input`) y si es estéreo; `u16::MAX` = ninguna.
    pub fn a_proyecto(self) -> (u16, bool) {
        match self {
            Self::Ninguna => (u16::MAX, true),
            Self::Mono(k) => (k as u16, false),
            Self::Estereo(k) => (k as u16, true),
        }
    }

    pub fn de_proyecto(input: u16, estereo: bool) -> Self {
        match (input, estereo) {
            (u16::MAX, _) => Self::Ninguna,
            (k, true) => Self::Estereo(k as usize),
            (k, false) => Self::Mono(k as usize),
        }
    }
}

/// Colores de pista: apagados (como cinta de rotulación de consola) pero bien distintos entre sí.
pub const COLORES: [u32; 10] = [
    0xB4555C, 0xC0883F, 0x6A9C62, 0x4C8FA6, 0x7B70AE, 0xA06A88, 0xB07A50, 0x5B80B4, 0x8C9A52,
    0x4E978C,
];

/// Una pista: sus parámetros (compartidos con el hilo de audio) y sus regiones.
#[derive(Clone)]
pub struct Pista {
    /// Envíos (pista destino, ganancia lineal, después del fader), salida a un bus (o al master)
    /// y si es una pista bus.
    pub envios: Vec<(usize, f32)>,
    pub salida: Option<usize>,
    pub bus: bool,
    pub nombre: String,
    pub color: u32,
    pub params: Arc<Params>,
    pub clips: Vec<Clip>,
    pub fx: Vec<Arc<Fx>>,
    pub tipo: TipoPista,
    /// Alto en el arreglo (píxeles) y si está entre las pistas elegidas.
    pub alto: f32,
    pub marcada: bool,
    /// Instrumento de una pista de instrumento: sintetizador o librería (sampler SFZ).
    pub synth: Option<Arc<Synth>>,
    pub sampler: Option<Arc<Sampler>>,
    /// Instrumento de un plugin LV2 (tiene prioridad sobre el sampler y el sintetizador).
    pub plugin: Option<Arc<Fx>>,
    /// Librería cargada (id del catálogo) y la pista tal como se abrió de disco (para no perder
    /// al guardar lo que esta interfaz todavía no edita).
    pub libreria: Option<String>,
    pub original: Option<project::TrackState>,
    /// Automatización (frame, valor): volumen como posición del fader 0..1 y panorama -1..1; si está
    /// a la vista y cuál se edita (0 volumen, 1 panorama).
    pub vol_auto: Vec<(u64, f32)>,
    pub pan_auto: Vec<(u64, f32)>,
    /// Curva de tono (frames, 0..1 = −12..+12 semitonos): cambia el tono de sus regiones de audio.
    pub tono_auto: Vec<(u64, f32)>,
    pub auto_visible: bool,
    pub auto_param: u8,
    /// Automatización apagada (modo Off): los puntos quedan pero no mueven nada.
    pub auto_apagada: bool,
    /// Automatización en «Escribir»: mientras suena, el volumen (y el panorama) quedan como puntos.
    pub auto_escribir: bool,
    /// Entrada de la interfaz que graba y escucha (pistas de audio) y teclado MIDI que la toca
    /// (pistas de instrumento; `None`: todos).
    pub entrada: EntradaAudio,
    pub teclado: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipoPista {
    Audio,
    Instrumento,
    Video,
}

/// Alto de una pista nueva y límites al cambiarlo con Ctrl+rueda.
pub const ALTO_PISTA: f32 = 92.0;

pub const ALTO_MIN: f32 = 40.0;

pub const ALTO_MAX: f32 = 320.0;

impl Pista {
    pub fn nueva(nombre: String, color: u32, tipo: TipoPista, clips: Vec<Clip>) -> Self {
        let synth = (tipo == TipoPista::Instrumento).then(|| Arc::new(Synth::default()));
        Self {
            envios: vec![],
            salida: None,
            bus: false,
            nombre,
            color,
            params: Arc::new(Params::default()),
            clips,
            fx: vec![],
            tipo,
            alto: ALTO_PISTA,
            marcada: false,
            synth,
            sampler: None,
            plugin: None,
            libreria: None,
            original: None,
            vol_auto: vec![],
            pan_auto: vec![],
            tono_auto: vec![],
            auto_visible: false,
            auto_apagada: false,
            auto_escribir: false,
            auto_param: 0,
            entrada: EntradaAudio::Estereo(0),
            teclado: None,
        }
    }
}

pub fn nodo(p: &Pista, canales_entrada: usize, puerto: Option<u8>) -> Node {
    Node {
        params: p.params.clone(),
        clips: p.clips.clone(),
        fx: p.fx.clone(),
        // Plugin LV2, si no librería (sampler), si no el sintetizador.
        synth: if p.sampler.is_some() || p.plugin.is_some() {
            None
        } else {
            p.synth.clone()
        },
        sampler: if p.plugin.is_some() {
            None
        } else {
            p.sampler.clone()
        },
        plugin: p.plugin.clone(),
        // Las pistas de audio escuchan la entrada de la interfaz (monitoreo y grabación).
        input: if p.tipo == TipoPista::Audio {
            p.entrada.canales(canales_entrada)
        } else {
            None
        },
        midi_puerto: if p.tipo == TipoPista::Instrumento { puerto } else { None },
        vol_auto: p.vol_auto.clone(),
        pan_auto: p.pan_auto.clone(),
        gain_auto: vec![],
        // Envíos y, si sale a un bus, un envío más a 0 dB en lugar del master.
        sends: p.envios.iter().copied().chain(p.salida.map(|b| (b, 1.0))).collect(),
        to_master: p.salida.is_none(),
        bus: p.bus,
        click: false,
        recv: Node::recv_buffer(),
        salida: Node::recv_buffer(),
        salidas: None,
    }
}
