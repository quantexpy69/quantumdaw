//! Cambios de velocidad para las notas elegidas del piano roll (todas entre 1 y 127).

/// Cómo se cambian las velocidades elegidas.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ajuste {
    /// Sumar (o restar) un valor.
    Sumar(i32),
    /// Escalar en por ciento (100 = igual).
    Escalar(f32),
    /// Acercar al promedio de las elegidas: 0 % igual, 100 % todas iguales al promedio.
    Comprimir(f32),
    /// Variar al azar hasta ± el valor (con la semilla, para que sea repetible).
    Azar(u8, u32),
    /// Todas a un valor exacto.
    Fijar(u8),
}

fn limitar(v: f32) -> u8 {
    v.round().clamp(1.0, 127.0) as u8
}

/// Aplica `a` a las velocidades `v`.
pub fn ajustar(v: &mut [u8], a: Ajuste) {
    if v.is_empty() {
        return;
    }
    let promedio = v.iter().map(|&x| x as f32).sum::<f32>() / v.len() as f32;
    let mut semilla = match a {
        Ajuste::Azar(_, s) => s | 1,
        _ => 1,
    };
    for x in v.iter_mut() {
        let f = *x as f32;
        *x = match a {
            Ajuste::Sumar(d) => limitar(f + d as f32),
            Ajuste::Escalar(p) => limitar(f * p / 100.0),
            Ajuste::Comprimir(p) => limitar(f + (promedio - f) * (p / 100.0).clamp(0.0, 1.0)),
            Ajuste::Azar(rango, _) => {
                semilla ^= semilla << 13;
                semilla ^= semilla >> 17;
                semilla ^= semilla << 5;
                let u = semilla as f32 / u32::MAX as f32 * 2.0 - 1.0;
                limitar(f + u * rango as f32)
            }
            Ajuste::Fijar(n) => limitar(n as f32),
        };
    }
}

/// Velocidad en `x` de una línea recta de (x0, v0) a (x1, v1) (rampa dibujada en el carril).
pub fn en_recta(x: f64, (x0, v0): (f64, f64), (x1, v1): (f64, f64)) -> u8 {
    let t = if (x1 - x0).abs() < 1e-9 { 1.0 } else { ((x - x0) / (x1 - x0)).clamp(0.0, 1.0) };
    limitar((v0 + (v1 - v0) * t) as f32)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ajustes() {
        let mut v = vec![40, 80, 120];
        ajustar(&mut v, Ajuste::Sumar(10));
        assert_eq!(v, vec![50, 90, 127]);
        let mut v = vec![40, 80];
        ajustar(&mut v, Ajuste::Escalar(50.0));
        assert_eq!(v, vec![20, 40]);
        let mut v = vec![40, 80, 120];
        ajustar(&mut v, Ajuste::Comprimir(50.0));
        assert_eq!(v, vec![60, 80, 100]);
        let mut v = vec![64; 50];
        ajustar(&mut v, Ajuste::Azar(10, 7));
        assert!(v.iter().all(|&x| (54..=74).contains(&x)) && v.iter().any(|&x| x != 64));
        let mut v = vec![3, 200u8.min(127)];
        ajustar(&mut v, Ajuste::Fijar(0));
        assert_eq!(v, vec![1, 1]);
    }

    #[test]
    fn rampa() {
        assert_eq!(en_recta(0.0, (0.0, 20.0), (100.0, 120.0)), 20);
        assert_eq!(en_recta(50.0, (0.0, 20.0), (100.0, 120.0)), 70);
        assert_eq!(en_recta(200.0, (0.0, 20.0), (100.0, 120.0)), 120);
    }
}
