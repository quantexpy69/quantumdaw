//! Entradas de cada pista: qué canales de la interfaz de audio graba y escucha una pista de audio, y
//! qué teclado o controlador MIDI toca una pista de instrumento.
//!
//! Las entradas de audio salen de la interfaz abierta (cuántos canales tiene); los teclados MIDI se
//! detectan al arrancar y cada 2 s (al enchufar o desenchufar uno por USB se vuelven a conectar).
use crate::{Estado, TipoPista};
use std::time::Instant;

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

/// Nombre corto de un teclado MIDI. Los puertos se llaman «aparato:puerto N:M»: queda el puerto
/// («prueba:Teclado A 128:0» → «Teclado A»), o el aparato si el puerto solo lo repite
/// («A-Series Keyboard:A-Series Keyboard Keyboard 28:0» → «A-Series Keyboard»).
pub fn nombre_corto(puerto: &str) -> String {
    let (aparato, resto) = puerto.split_once(':').unwrap_or((puerto, puerto));
    // Sin el « 28:0» del final.
    let resto = match resto.rsplit_once(' ') {
        Some((a, b)) if b.contains(':') && b.chars().all(|c| c.is_ascii_digit() || c == ':') => a,
        _ => resto,
    };
    let (aparato, resto) = (aparato.trim(), resto.trim());
    if resto.is_empty() || resto.to_lowercase().starts_with(&aparato.to_lowercase()) {
        aparato.to_string()
    } else {
        resto.to_string()
    }
}

impl Estado {
    /// Conecta (o vuelve a conectar) todos los teclados MIDI.
    pub fn conectar_teclados(&mut self) {
        self.midi_conexiones.clear();
        let (c, n) = engine::conectar_midi_puertos(self.motor.midi_ext_tx.clone());
        (self.midi_conexiones, self.midi_teclados) = (c, n);
        self.midi_revisado = Instant::now();
    }

    /// Cada tanto: si cambió la lista de teclados (se enchufó o desenchufó uno), se vuelven a
    /// conectar. Devuelve el aviso para la barra de estado.
    pub fn revisar_teclados(&mut self) -> Option<String> {
        if self.midi_revisado.elapsed().as_secs_f32() < 2.0 {
            return None;
        }
        self.midi_revisado = Instant::now();
        let ahora = engine::midi_ports();
        if ahora == self.midi_teclados {
            return None;
        }
        let nuevos: Vec<String> = ahora.iter().filter(|n| !self.midi_teclados.contains(n)).map(|n| nombre_corto(n)).collect();
        let quitados: Vec<String> = self.midi_teclados.iter().filter(|n| !ahora.contains(n)).map(|n| nombre_corto(n)).collect();
        self.conectar_teclados();
        // Los números de los teclados cambian: el grafo se arma de nuevo con los nombres.
        self.reconstruir_grafo();
        self.refrescar_canales();
        Some(match (nuevos.is_empty(), quitados.is_empty()) {
            (false, _) => format!("Teclado MIDI conectado: {}", nuevos.join(", ")),
            (true, false) => format!("Teclado MIDI desconectado: {}", quitados.join(", ")),
            _ => "Teclados MIDI actualizados".into(),
        })
    }

    /// Número del teclado de la pista para el motor (`None`: escucha todos).
    pub fn puerto_de(&self, teclado: &Option<String>) -> Option<u8> {
        let t = teclado.as_ref()?;
        // Si se desenchufó, escucha todos (no se queda muda).
        self.midi_teclados.iter().position(|n| n == t).map(|k| k as u8)
    }

    /// Lo que se muestra en la pista: su entrada de audio o su teclado.
    pub fn etiqueta_entrada(&self, i: usize) -> String {
        let Some(p) = self.pistas.get(i) else { return String::new() };
        match p.tipo {
            TipoPista::Audio if self.motor.in_channels == 0 => "Sin interfaz de entrada".into(),
            TipoPista::Audio => p.entrada.etiqueta(),
            TipoPista::Instrumento => match &p.teclado {
                Some(t) if self.midi_teclados.contains(t) => nombre_corto(t),
                Some(t) => format!("{} (desconectado)", nombre_corto(t)),
                None if self.midi_teclados.is_empty() => "Sin teclado MIDI".into(),
                None => "Todos los teclados".into(),
            },
            TipoPista::Video => String::new(),
        }
    }

    /// Opciones para elegir la entrada de la pista `i` (textos para el menú).
    pub fn opciones_entrada(&self, i: usize) -> Vec<String> {
        let Some(p) = self.pistas.get(i) else { return vec![] };
        match p.tipo {
            TipoPista::Audio => EntradaAudio::opciones(self.motor.in_channels).into_iter().map(|e| e.etiqueta()).collect(),
            TipoPista::Instrumento => std::iter::once("Todos los teclados".to_string()).chain(self.midi_teclados.iter().map(|n| nombre_corto(n))).collect(),
            TipoPista::Video => vec![],
        }
    }

    /// Elige la opción `k` de `opciones_entrada` para la pista `i`.
    pub fn fijar_entrada(&mut self, i: usize, k: usize) -> Option<String> {
        let canales = self.motor.in_channels;
        let teclados = self.midi_teclados.clone();
        let p = self.pistas.get_mut(i)?;
        match p.tipo {
            TipoPista::Audio => p.entrada = *EntradaAudio::opciones(canales).get(k)?,
            TipoPista::Instrumento => p.teclado = if k == 0 { None } else { Some(teclados.get(k - 1)?.clone()) },
            TipoPista::Video => return None,
        }
        self.reconstruir_grafo();
        self.refrescar_canales();
        Some(format!("«{}» escucha: {}", self.pistas[i].nombre, self.etiqueta_entrada(i)))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn opciones_segun_la_interfaz() {
        let n = |c| EntradaAudio::opciones(c).iter().map(|e| e.etiqueta()).collect::<Vec<_>>();
        assert_eq!(n(1), ["Entrada 1", "Sin entrada"]);
        assert_eq!(n(2), ["Entradas 1+2", "Entrada 1", "Entrada 2", "Sin entrada"]);
        assert_eq!(n(4)[..2], ["Entradas 1+2", "Entradas 3+4"]);
        assert_eq!(n(4).len(), 2 + 4 + 1);
        assert_eq!(EntradaAudio::Estereo(2).canales(4), Some((2, 3)));
        assert_eq!(EntradaAudio::Mono(3).canales(2), None);
        assert_eq!(EntradaAudio::Estereo(0).canales(1), Some((0, 0)));
        let (i, e) = EntradaAudio::Mono(3).a_proyecto();
        assert_eq!(EntradaAudio::de_proyecto(i, e), EntradaAudio::Mono(3));
        assert_eq!(nombre_corto("Arturia KeyStep 32:Arturia KeyStep 32 MIDI 1 20:0"), "Arturia KeyStep 32");
        assert_eq!(nombre_corto("A-Series Keyboard:A-Series Keyboard Keyboard 28:0"), "A-Series Keyboard");
        assert_eq!(nombre_corto("prueba:Teclado A 128:0"), "Teclado A");
    }
}
