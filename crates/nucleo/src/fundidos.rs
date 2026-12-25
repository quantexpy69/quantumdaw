//! Fundidos y línea de volumen de una región (audio o MIDI), sin interfaz.
//!
//! La línea de volumen guarda sus puntos en frames del material: así se mueve con la región y
//! sobrevive a los recortes.
use engine::Clip;
use engine::curvas::{Curva, Curvas, Forma, curva_de, podar, poner_curva, valor_en};
use std::sync::Arc;

/// Lo más bajo y lo más alto de un punto de la línea (dB sobre la ganancia de la región).
pub const DB_MIN: f32 = -48.0;
pub const DB_MAX: f32 = 12.0;

/// Cambia la forma de un fundido (sin doblarla). Si la región no lo tenía, le pone uno de `largo`.
pub fn poner_forma(c: &mut Clip, entrada: bool, forma: Forma, largo: u64) {
    if (if entrada { c.fade_in } else { c.fade_out }) == 0 {
        poner_largo(c, entrada, largo.min((c.len / 4).max(1)));
    }
    *(if entrada { &mut c.curva_in } else { &mut c.curva_out }) = Curva::new(forma, 0.0);
}

/// Largo de un fundido, sin pisar el del otro lado.
pub fn poner_largo(c: &mut Clip, entrada: bool, largo: u64) {
    if entrada {
        c.fade_in = largo.min(c.len.saturating_sub(c.fade_out));
    } else {
        c.fade_out = largo.min(c.len.saturating_sub(c.fade_in));
    }
}

pub fn quitar(c: &mut Clip, entrada: bool) {
    if entrada {
        (c.fade_in, c.curva_in) = (0, Curva::default());
    } else {
        (c.fade_out, c.curva_out) = (0, Curva::default());
    }
}

/// Los puntos de la línea y sus curvas.
pub fn linea(c: &Clip) -> (Vec<(u64, f32)>, Curvas) {
    (c.ganancia.as_ref().map(|v| (**v).clone()).unwrap_or_default(), c.ganancia_curvas.as_ref().map(|v| (**v).clone()).unwrap_or_default())
}

pub fn poner_linea(c: &mut Clip, puntos: Vec<(u64, f32)>, mut curvas: Curvas) {
    podar(&mut curvas, &puntos);
    c.ganancia = (!puntos.is_empty()).then(|| Arc::new(puntos));
    c.ganancia_curvas = (!curvas.is_empty()).then(|| Arc::new(curvas));
}

/// Agrega un punto en el frame `t` de la canción, a la altura que la línea tenía ahí. El primero trae
/// uno en cada punta: así, al moverlo, el resto de la región queda como estaba.
pub fn agregar_punto(c: &mut Clip, t: u64) -> Option<usize> {
    if t < c.start || t > c.end() {
        return None;
    }
    let f = c.offset + (t - c.start);
    let (mut puntos, curvas) = linea(c);
    if puntos.is_empty() {
        puntos = vec![(c.offset, 0.0), (c.offset + c.len, 0.0)];
    }
    if puntos.iter().any(|p| p.0 == f) {
        return None;
    }
    let db = valor_en(&puntos, &curvas, f).unwrap_or(0.0);
    puntos.push((f, db));
    puntos.sort_by_key(|p| p.0);
    let i = puntos.iter().position(|p| p.0 == f);
    poner_linea(c, puntos, curvas);
    i
}

/// Borra el punto `i`. Si solo quedan las puntas en 0 dB, la línea se va.
pub fn borrar_punto(c: &mut Clip, i: usize) {
    let (mut puntos, curvas) = linea(c);
    if i < puntos.len() {
        puntos.remove(i);
        if puntos.iter().all(|p| p.1 == 0.0) {
            puntos.clear();
        }
        poner_linea(c, puntos, curvas);
    }
}

/// Mueve el punto `i` al frame `f` del material y a `db`, sin pasar a sus vecinos ni salir de la
/// región; su curva va con él.
pub fn mover_punto(c: &mut Clip, i: usize, f: u64, db: f32) {
    let (mut puntos, mut curvas) = linea(c);
    let Some(&(viejo, _)) = puntos.get(i) else { return };
    let min = if i > 0 { puntos[i - 1].0 + 1 } else { 0 }.max(c.offset);
    let max = puntos.get(i + 1).map_or(u64::MAX, |p| p.0 - 1).min(c.offset + c.len);
    // Un punto que un recorte dejó afuera de la región solo cambia de altura.
    let f = if min <= max && (c.offset..=c.offset + c.len).contains(&viejo) { f.clamp(min, max) } else { viejo };
    engine::curvas::llevar_curva(&mut curvas, viejo, f);
    puntos[i] = (f, db.clamp(DB_MIN, DB_MAX));
    poner_linea(c, puntos, curvas);
}

/// El tramo de la línea que pasa por el frame `t` de la canción (el índice de su primer punto).
pub fn tramo_en(c: &Clip, t: u64) -> Option<usize> {
    let f = c.offset + t.checked_sub(c.start)?;
    let puntos = c.ganancia.as_ref()?;
    let i = puntos.partition_point(|p| p.0 <= f).checked_sub(1)?;
    (i + 1 < puntos.len()).then_some(i)
}

pub fn curva_tramo(c: &Clip, i: usize) -> Curva {
    c.ganancia.as_ref().and_then(|p| p.get(i)).map_or(Curva::RECTA, |p| c.ganancia_curvas.as_ref().map_or(Curva::RECTA, |v| curva_de(v, p.0)))
}

pub fn poner_curva_tramo(c: &mut Clip, i: usize, k: Curva) {
    let (puntos, mut curvas) = linea(c);
    if let Some(p) = puntos.get(i) {
        poner_curva(&mut curvas, p.0, k);
        poner_linea(c, puntos, curvas);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn region() -> Clip {
        Clip { offset: 500, ..Clip::new(engine::Source::Midi(Arc::new(vec![])), 1000, 10_000) }
    }

    #[test]
    fn fundidos() {
        let mut c = region();
        poner_forma(&mut c, true, Forma::Ese, 4000);
        assert_eq!((c.fade_in, c.curva_in.forma), (2500, Forma::Ese));
        poner_largo(&mut c, false, 99_999);
        assert_eq!(c.fade_out, 7500);
        poner_forma(&mut c, false, Forma::Lenta, 10);
        assert_eq!(c.fade_out, 7500);
        quitar(&mut c, true);
        assert_eq!((c.fade_in, c.curva_in), (0, Curva::default()));
    }

    #[test]
    fn linea_de_volumen() {
        let mut c = region();
        assert_eq!(agregar_punto(&mut c, 6000), Some(1));
        assert_eq!(linea(&c).0, vec![(500, 0.0), (5500, 0.0), (10_500, 0.0)]);
        // No pasa a sus vecinos y la curva va con el punto.
        poner_curva_tramo(&mut c, 1, Curva::new(Forma::Lenta, 0.0));
        mover_punto(&mut c, 1, 99_999, -6.0);
        assert_eq!(linea(&c).0[1], (10_499, -6.0));
        assert_eq!(curva_tramo(&c, 1).forma, Forma::Lenta);
        mover_punto(&mut c, 1, 3000, -12.0);
        assert_eq!((tramo_en(&c, 1500), tramo_en(&c, 9000), tramo_en(&c, 100)), (Some(0), Some(1), None));
        assert!((c.nivel(3500) - 10f32.powf(-12.0 / 20.0)).abs() < 1e-4);
        borrar_punto(&mut c, 1);
        assert!(c.ganancia.is_none() && c.ganancia_curvas.is_none());
    }
}
