//! Modos de edición del arreglo y lo que hace el modo shuffle: las regiones de una pista quedan
//! una detrás de otra, y mover, borrar o recortar una corre a las que le siguen.

use engine::Clip;

/// Cómo se editan las regiones en el arreglo (se guarda con la canción como `u8`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ModoEdicion {
    /// Se ajusta a la rejilla (el de siempre).
    #[default]
    Rejilla,
    /// Sin ajustar: donde se suelta.
    Libre,
    /// Mover, borrar o recortar corre a las que siguen en la pista, sin huecos ni encimadas.
    Shuffle,
    /// Al soltar una región se escribe su inicio exacto.
    Spot,
}

impl ModoEdicion {
    pub const TODOS: [ModoEdicion; 4] = [ModoEdicion::Libre, ModoEdicion::Rejilla, ModoEdicion::Shuffle, ModoEdicion::Spot];

    pub fn de_u8(v: u8) -> Self {
        match v {
            1 => Self::Libre,
            2 => Self::Shuffle,
            3 => Self::Spot,
            _ => Self::Rejilla,
        }
    }
    pub fn a_u8(self) -> u8 {
        match self {
            Self::Rejilla => 0,
            Self::Libre => 1,
            Self::Shuffle => 2,
            Self::Spot => 3,
        }
    }
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Libre => "Libre",
            Self::Rejilla => "Rejilla",
            Self::Shuffle => "Shuffle",
            Self::Spot => "Spot",
        }
    }
    pub fn ayuda(self) -> &'static str {
        match self {
            Self::Libre => "Libre: las regiones quedan donde se sueltan",
            Self::Rejilla => "Rejilla: las regiones se ajustan al paso de la rejilla",
            Self::Shuffle => "Shuffle: mover, borrar o recortar corre a las regiones que siguen, sin huecos",
            Self::Spot => "Spot: al soltar una región se escribe su inicio exacto",
        }
    }
}

/// Corre `delta` frames las regiones que empiezan en `desde` o después (menos la `excepto`).
pub fn correr_desde(clips: &mut [Clip], desde: u64, delta: i64, excepto: Option<usize>) {
    for (j, c) in clips.iter_mut().enumerate() {
        if Some(j) != excepto && c.start >= desde {
            c.start = (c.start as i64 + delta).max(0) as u64;
        }
    }
}

/// Saca la región `j` y cierra su hueco: las que empiezan desde ella se corren hacia atrás.
pub fn quitar(clips: &mut Vec<Clip>, j: usize) -> Clip {
    let c = clips.remove(j);
    correr_desde(clips, c.start, -(c.len as i64), None);
    c
}

/// Pone `c` en `inicio` haciéndole lugar: si cae dentro de otra región, va justo antes de ella; lo
/// que empieza desde ahí se corre hacia adelante. Devuelve su índice.
pub fn insertar(clips: &mut Vec<Clip>, mut c: Clip, inicio: u64) -> usize {
    let t = clips.iter().filter(|o| o.start < inicio && o.start + o.len > inicio).map(|o| o.start).min().unwrap_or(inicio);
    correr_desde(clips, t, c.len as i64, None);
    c.start = t;
    clips.push(c);
    clips.len() - 1
}

/// Una región cambió de largo (recortada por el inicio o por el final): vuelve a su inicio de antes
/// y las que la seguían se corren lo mismo que cambió el largo.
pub fn recortada(clips: &mut [Clip], j: usize, original: &Clip) {
    let delta = clips[j].len as i64 - original.len as i64;
    clips[j].start = original.start;
    correr_desde(clips, original.start + original.len, delta, Some(j));
}

/// Borrar un tramo de `largo` frames que empezaba en `desde`: lo que sigue se corre hacia atrás.
pub fn cerrar_hueco(clips: &mut [Clip], desde: u64, largo: u64) {
    correr_desde(clips, desde + largo, -(largo as i64), None);
}

/// Formatos para escribir el inicio exacto de una región (modo spot).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FormatoSpot {
    /// Compás | tiempo | tick (960 ticks por tiempo), siguiendo el mapa de tempo.
    Compases,
    /// Minutos:segundos.milisegundos.
    Tiempo,
    /// Muestras desde el principio.
    Muestras,
}

/// Ticks por tiempo en el formato de compases.
pub const TICKS: f64 = 960.0;

impl FormatoSpot {
    pub const TODOS: [FormatoSpot; 3] = [FormatoSpot::Compases, FormatoSpot::Tiempo, FormatoSpot::Muestras];
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Compases => "Compás | tiempo | tick",
            Self::Tiempo => "Min:seg.ms",
            Self::Muestras => "Muestras",
        }
    }

    /// `frames` escrito en este formato. `mapa`: tempo (frame, BPM); `metrica`: (n, d).
    pub fn texto(self, frames: u64, sr: f64, mapa: &[(u64, f32)], metrica: (u32, u32)) -> String {
        match self {
            Self::Compases => {
                let (n, d) = (metrica.0.max(1) as f64, metrica.1.max(1));
                let tiempos = engine::beats_at(mapa, sr, d, frames as f64);
                // Redondeado al tick, para que el texto vuelva al mismo lugar.
                let total = (tiempos * TICKS).round();
                let tiempos_enteros = (total / TICKS).floor();
                let tick = total - tiempos_enteros * TICKS;
                let compas = (tiempos_enteros / n).floor();
                let tiempo = tiempos_enteros - compas * n;
                format!("{}|{}|{:03}", compas as u64 + 1, tiempo as u64 + 1, tick as u64)
            }
            Self::Tiempo => {
                let ms = (frames as f64 / sr * 1000.0).round() as u64;
                format!("{}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000)
            }
            Self::Muestras => frames.to_string(),
        }
    }

    /// Lee lo escrito en este formato y lo pasa a frames (`None` si no se entiende).
    pub fn leer(self, texto: &str, sr: f64, mapa: &[(u64, f32)], metrica: (u32, u32)) -> Option<u64> {
        let t = texto.trim();
        match self {
            Self::Compases => {
                let partes: Vec<f64> = t.split(['|', '.', ':', ' ']).filter(|x| !x.is_empty()).map(|x| x.parse::<f64>().ok()).collect::<Option<_>>()?;
                let (compas, tiempo, tick) = (*partes.first()?, partes.get(1).copied().unwrap_or(1.0), partes.get(2).copied().unwrap_or(0.0));
                if compas < 1.0 || tiempo < 1.0 || !(0.0..TICKS).contains(&tick) || partes.len() > 3 {
                    return None;
                }
                let (n, d) = (metrica.0.max(1) as f64, metrica.1.max(1));
                let tiempos = (compas - 1.0) * n + (tiempo - 1.0) + tick / TICKS;
                Some(engine::frame_at_beat(mapa, sr, d, tiempos).round().max(0.0) as u64)
            }
            Self::Tiempo => {
                let (min, seg) = match t.split_once(':') {
                    Some((m, s)) => (m.trim().parse::<f64>().ok()?, s.trim().parse::<f64>().ok()?),
                    None => (0.0, t.parse::<f64>().ok()?),
                };
                (min >= 0.0 && seg >= 0.0).then(|| ((min * 60.0 + seg) * sr).round() as u64)
            }
            Self::Muestras => t.parse().ok(),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use engine::{Note, Source};
    use std::sync::Arc;

    fn clip(start: u64, len: u64) -> Clip {
        Clip::new(Source::Midi(Arc::new(vec![Note::new(0, 10, 60, 100)])), start, len)
    }
    fn inicios(c: &[Clip]) -> Vec<(u64, u64)> {
        let mut v: Vec<_> = c.iter().map(|c| (c.start, c.len)).collect();
        v.sort();
        v
    }

    #[test]
    fn borrar_cierra_el_hueco() {
        let mut c = vec![clip(0, 100), clip(100, 50), clip(150, 30)];
        quitar(&mut c, 1);
        assert_eq!(inicios(&c), vec![(0, 100), (100, 30)]);
    }

    #[test]
    fn mover_hace_lugar_delante_de_la_que_pisa() {
        let mut c = vec![clip(0, 100), clip(100, 50), clip(150, 30)];
        // La última, soltada en medio de la primera: va al principio y corre a las otras.
        let x = quitar(&mut c, 2);
        insertar(&mut c, x, 40);
        assert_eq!(inicios(&c), vec![(0, 30), (30, 100), (130, 50)]);
    }

    #[test]
    fn alargar_corre_y_acortar_cierra() {
        let mut c = vec![clip(0, 100), clip(100, 50)];
        let o = c[0].clone();
        c[0].len = 140;
        recortada(&mut c, 0, &o);
        assert_eq!(inicios(&c), vec![(0, 140), (140, 50)]);
        let o = c[0].clone();
        // Recortada por el inicio: queda en su lugar y la siguiente se acerca.
        c[0].start = 40;
        c[0].len = 100;
        recortada(&mut c, 0, &o);
        assert_eq!(inicios(&c), vec![(0, 100), (100, 50)]);
    }

    #[test]
    fn borrar_un_tramo_corre_lo_que_sigue() {
        let mut c = vec![clip(0, 100), clip(200, 50)];
        cerrar_hueco(&mut c, 100, 60);
        assert_eq!(inicios(&c), vec![(0, 100), (140, 50)]);
    }

    #[test]
    fn spot_escribe_y_lee_hasta_la_muestra() {
        let mapa = [(0u64, 120.0f32)];
        // A 120 BPM en 4/4, un tiempo son 24 000 muestras y un compás 96 000.
        let f = FormatoSpot::Compases;
        assert_eq!(f.texto(96_000 + 24_000 + 12_000, 48_000.0, &mapa, (4, 4)), "2|2|480");
        assert_eq!(f.leer("2|2|480", 48_000.0, &mapa, (4, 4)), Some(132_000));
        assert_eq!(f.leer("3", 48_000.0, &mapa, (4, 4)), Some(192_000));
        assert_eq!(f.leer("0|1|0", 48_000.0, &mapa, (4, 4)), None);
        let t = FormatoSpot::Tiempo;
        assert_eq!(t.texto(48_000 * 75 + 24, 48_000.0, &mapa, (4, 4)), "1:15.001");
        assert_eq!(t.leer("1:15.5", 48_000.0, &mapa, (4, 4)), Some(48_000 * 75 + 24_000));
        assert_eq!(t.leer("2.25", 48_000.0, &mapa, (4, 4)), Some(108_000));
        let m = FormatoSpot::Muestras;
        assert_eq!(m.leer(&m.texto(123_457, 48_000.0, &mapa, (4, 4)), 48_000.0, &mapa, (4, 4)), Some(123_457));
    }

    #[test]
    fn el_modo_va_y_vuelve() {
        for m in ModoEdicion::TODOS {
            assert_eq!(ModoEdicion::de_u8(m.a_u8()), m);
        }
        assert_eq!(ModoEdicion::de_u8(0), ModoEdicion::Rejilla);
    }
}
