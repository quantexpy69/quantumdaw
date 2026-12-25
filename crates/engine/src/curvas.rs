//! Curvas: la forma con la que algo va de un valor a otro (fundidos de las regiones, tramos de la
//! línea de volumen de una región y tramos de la automatización de una pista).

use std::f32::consts::FRAC_PI_2;

/// Forma básica del recorrido.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Forma {
    /// Igual potencia: la de siempre en los fundidos (dos regiones cruzadas no bajan en el medio).
    #[default]
    Potencia,
    Recta,
    /// Suave al salir y al llegar (en S).
    Ese,
    /// Empieza despacio y termina rápido.
    Lenta,
    /// Empieza rápido y termina despacio.
    Rapida,
}

impl Forma {
    pub const TODAS: [Forma; 5] = [Forma::Potencia, Forma::Recta, Forma::Ese, Forma::Lenta, Forma::Rapida];

    /// Número con el que se guarda en la canción.
    pub fn numero(self) -> u8 {
        Self::TODAS.iter().position(|f| *f == self).unwrap_or(0) as u8
    }
    pub fn de_numero(n: u8) -> Self {
        Self::TODAS.get(n as usize).copied().unwrap_or_default()
    }
    pub fn nombre(self) -> &'static str {
        match self {
            Forma::Potencia => "Natural",
            Forma::Recta => "Recta",
            Forma::Ese => "Suave en S",
            Forma::Lenta => "Lenta al empezar",
            Forma::Rapida => "Rápida al empezar",
        }
    }
}

/// Una forma y cuánto se la dobla (`doblez`, −1..1: positivo llega antes, negativo llega después).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Curva {
    pub forma: Forma,
    pub doblez: f32,
}

impl Curva {
    pub const RECTA: Curva = Curva { forma: Forma::Recta, doblez: 0.0 };

    pub fn new(forma: Forma, doblez: f32) -> Self {
        Self { forma, doblez: if doblez.is_finite() { doblez.clamp(-1.0, 1.0) } else { 0.0 } }
    }

    /// Cuánto del recorrido va hecho (0..1) en la fracción `x` (0..1).
    pub fn valor(self, x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        let x = if self.doblez == 0.0 { x } else { x.powf((-2.5 * self.doblez).exp2()) };
        match self.forma {
            Forma::Potencia => (x * FRAC_PI_2).sin(),
            Forma::Recta => x,
            Forma::Ese => x * x * (3.0 - 2.0 * x),
            Forma::Lenta => x * x * x,
            Forma::Rapida => 1.0 - (1.0 - x).powi(3),
        }
    }

    /// La misma forma, doblada para que en la mitad del recorrido valga `v` (así el tirador de la
    /// curva sigue al mouse).
    pub fn con_medio(self, v: f32) -> Self {
        let (mut a, mut b) = (-1.0f32, 1.0f32);
        for _ in 0..24 {
            let m = (a + b) / 2.0;
            if Curva::new(self.forma, m).valor(0.5) < v { a = m } else { b = m }
        }
        Curva::new(self.forma, (a + b) / 2.0)
    }
}

/// Las curvas de una lista de puntos: el frame del punto donde empieza cada tramo doblado y su
/// curva. Los tramos que no están van en línea recta.
pub type Curvas = Vec<(u64, Curva)>;

/// Valor en el frame `f` de una lista de puntos con sus curvas.
pub fn valor_en(puntos: &[(u64, f32)], curvas: &[(u64, Curva)], f: u64) -> Option<f32> {
    let i = puntos.partition_point(|p| p.0 <= f);
    match (i.checked_sub(1).map(|j| puntos[j]), puntos.get(i).copied()) {
        (Some(a), Some(b)) => {
            let x = (f - a.0) as f32 / (b.0 - a.0).max(1) as f32;
            Some(a.1 + (b.1 - a.1) * curva_de(curvas, a.0).valor(x))
        }
        (Some(p), None) | (None, Some(p)) => Some(p.1),
        (None, None) => None,
    }
}

/// La curva del tramo que empieza en el punto del frame `f`.
pub fn curva_de(curvas: &[(u64, Curva)], f: u64) -> Curva {
    curvas.iter().find(|c| c.0 == f).map_or(Curva::RECTA, |c| c.1)
}

pub fn poner_curva(curvas: &mut Curvas, f: u64, c: Curva) {
    curvas.retain(|x| x.0 != f);
    if c != Curva::RECTA {
        curvas.push((f, c));
    }
}

/// El punto que estaba en `de` pasó a `a`: su curva va con él.
pub fn llevar_curva(curvas: &mut Curvas, de: u64, a: u64) {
    if de != a {
        let c = curva_de(curvas, de);
        curvas.retain(|x| x.0 != de);
        if c != Curva::RECTA {
            poner_curva(curvas, a, c);
        }
    }
}

/// Olvida las curvas de los puntos que ya no están.
pub fn podar(curvas: &mut Curvas, puntos: &[(u64, f32)]) {
    curvas.retain(|c| puntos.iter().any(|p| p.0 == c.0));
}

/// Los puntos con los tramos doblados hechos de tramitos rectos (para quien solo sabe de rectas).
pub fn en_rectas(puntos: &[(u64, f32)], curvas: &[(u64, Curva)]) -> Vec<(u64, f32)> {
    if curvas.is_empty() {
        return puntos.to_vec();
    }
    const N: u64 = 48;
    let mut v = Vec::with_capacity(puntos.len() * 8);
    for (i, a) in puntos.iter().enumerate() {
        v.push(*a);
        let Some(b) = puntos.get(i + 1) else { break };
        let c = curva_de(curvas, a.0);
        let largo = b.0 - a.0;
        if c != Curva::RECTA && a.1 != b.1 && largo > N {
            v.extend((1..N).map(|k| (a.0 + largo * k / N, a.1 + (b.1 - a.1) * c.valor(k as f32 / N as f32))));
        }
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn todas_van_de_cero_a_uno_sin_retroceder() {
        for forma in Forma::TODAS {
            for d in [-1.0, -0.4, 0.0, 0.7, 1.0] {
                let c = Curva::new(forma, d);
                assert!(c.valor(0.0).abs() < 1e-6 && (c.valor(1.0) - 1.0).abs() < 1e-6, "{c:?}");
                let v: Vec<f32> = (0..=100).map(|i| c.valor(i as f32 / 100.0)).collect();
                assert!(v.windows(2).all(|w| w[1] >= w[0] - 1e-6), "{c:?}");
            }
            assert_eq!(Forma::de_numero(forma.numero()), forma);
            // El tirador: la mitad queda donde se pide.
            assert!((Curva::new(forma, 0.0).con_medio(0.4).valor(0.5) - 0.4).abs() < 0.01);
        }
    }

    #[test]
    fn los_tramos_doblados_y_sus_rectas_coinciden() {
        let puntos = vec![(0, 0.0), (48_000, 1.0), (96_000, 0.5)];
        let mut curvas = vec![];
        poner_curva(&mut curvas, 0, Curva::new(Forma::Lenta, 0.0));
        assert!((valor_en(&puntos, &curvas, 24_000).unwrap() - 0.125).abs() < 1e-4);
        assert!((valor_en(&puntos, &curvas, 72_000).unwrap() - 0.75).abs() < 1e-4);
        let r = en_rectas(&puntos, &curvas);
        for f in (0..96_000).step_by(777) {
            assert!((crate::automation_at(&r, f).unwrap() - valor_en(&puntos, &curvas, f).unwrap()).abs() < 0.002);
        }
        // Mover el punto lleva su curva; sin el punto, se olvida.
        llevar_curva(&mut curvas, 0, 100);
        assert_eq!(curva_de(&curvas, 100).forma, Forma::Lenta);
        podar(&mut curvas, &puntos);
        assert!(curvas.is_empty());
    }
}
