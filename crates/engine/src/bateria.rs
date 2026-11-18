//! Metrónomo de batería: en vez del clic, un ritmo de batería sintetizada (bombo, caja, hi-hat
//! cerrado y abierto, aro y palmas) con 15 estilos × 5 variaciones (75 ritmos) y un ritmo propio
//! editable. Todo se calcula muestra a muestra sin estado (como el clic): para cada instrumento se
//! busca su golpe más reciente en la rejilla y se sintetiza el sonido en ese instante.
use std::f64::consts::TAU;

/// Instrumentos del ritmo, en este orden.
pub const INSTRUMENTOS: [&str; 6] = ["Bombo", "Caja", "Hi-hat", "Hi-hat abierto", "Aro", "Palmas"];

/// Un ritmo de un compás de 4 tiempos: `por_tiempo` pasos por tiempo (4 semicorcheas o 3 tresillos)
/// y la intensidad de cada golpe (0 nada, 1 suave, 2 normal, 3 acento) por paso e instrumento.
#[derive(Clone, Debug, PartialEq)]
pub struct Ritmo {
    pub por_tiempo: u32,
    pub pasos: Vec<[u8; 6]>,
}

impl Ritmo {
    /// Desde cadenas por instrumento («x» normal, «X» acento, «o» suave, «.» nada).
    pub fn de_texto(por_tiempo: u32, lineas: &[&str; 6]) -> Self {
        let n = lineas.iter().map(|l| l.len()).max().unwrap_or(0).max(1);
        let pasos = (0..n)
            .map(|k| {
                let mut p = [0u8; 6];
                for (i, l) in lineas.iter().enumerate() {
                    p[i] = match l.as_bytes().get(k) {
                        Some(b'X') => 3,
                        Some(b'x') => 2,
                        Some(b'o') => 1,
                        _ => 0,
                    };
                }
                p
            })
            .collect();
        Self { por_tiempo, pasos }
    }

    /// Como texto (para guardarlo): una cadena por instrumento.
    pub fn a_texto(&self) -> Vec<String> {
        (0..6)
            .map(|i| self.pasos.iter().map(|p| match p[i] { 3 => 'X', 2 => 'x', 1 => 'o', _ => '.' }).collect())
            .collect()
    }
}

/// Estilos (nombre, pasos por tiempo, bombo, caja, hi-hat, hi-hat abierto, aro, palmas).
const ESTILOS: [(&str, u32, [&str; 6]); 15] = [
    ("Rock", 4, ["x.......x.x.....", "....X.......X...", "x.x.x.x.x.x.x.x.", "................", "................", "................"]),
    ("Pop", 4, ["x.....x...x.....", "....X.......X...", "x.x.x.x.x.x.x.x.", "................", "................", "............x..."]),
    ("Balada", 4, ["x.........x.....", "........X.......", "x...x...x...x...", "................", "....o.......o...", "................"]),
    ("Funk", 4, ["x..x..x...x..x..", "....X..o.o..X...", "xxxxxxxxxxxxxxxx", "................", "................", "................"]),
    ("Disco", 4, ["x...x...x...x...", "....X.......X...", "x...x...x...x...", "..x...x...x...x.", "................", "....x.......x..."]),
    ("Hip-hop", 4, ["x......x..x.....", "....X.......X...", "x.x.x.x.x.x.x.xo", "................", "................", "................"]),
    ("Trap", 4, ["x.........x.....", "........X.......", "x.x.xxx.x.x.xxxx", "................", "................", "........x......."]),
    ("Reggaetón", 4, ["x...x...x...x...", "...x..x....x..x.", "x.x.x.x.x.x.x.x.", "................", "...x..x....x..x.", "................"]),
    ("Cumbia", 4, ["x.......x.......", "................", "..x...x...x...x.", "x...x...x...x...", "....x.......x...", "................"]),
    ("Bossa nova", 4, ["x..x.x..x..x.x..", "................", "x.x.x.x.x.x.x.x.", "................", "x..x..x...x..x..", "................"]),
    ("Reggae", 4, ["........X.......", "........X.......", "..x...x...x...x.", "................", "....x.......x...", "................"]),
    ("Shuffle", 3, ["x.....x.....", "...X.....X..", "x.xx.xx.xx.x", "............", "............", "............"]),
    ("Jazz", 3, ["o.....o.....", "............", "............", "x..x.xx..x.x", "...x.....x..", "............"]),
    ("Metal", 4, ["xxxxxxxxxxxxxxxx", "....X.......X...", "x...x...x...x...", "................", "................", "................"]),
    ("Country", 4, ["x.......x.......", "..o.x.o...o.x.o.", "x.x.x.x.x.x.x.x.", "................", "................", "................"]),
];

/// Nombres de los estilos (para la lista).
pub fn estilos() -> Vec<&'static str> {
    ESTILOS.iter().map(|e| e.0).collect()
}

/// Nombres de las variaciones.
pub const VARIACIONES: [&str; 5] = ["Básico", "Más hi-hat", "Bombo movido", "Abierto", "Ride / suave"];

/// El ritmo `estilo` (0..15) en la variación `variacion` (0..5).
pub fn ritmo(estilo: usize, variacion: usize) -> Ritmo {
    let (_, pt, lineas) = ESTILOS[estilo.min(ESTILOS.len() - 1)];
    let mut r = Ritmo::de_texto(pt, &lineas);
    let n = r.pasos.len();
    match variacion {
        // Hi-hat en cada paso, con los tiempos más fuertes.
        1 => {
            for (k, p) in r.pasos.iter_mut().enumerate() {
                if p[3] == 0 {
                    p[2] = if k as u32 % pt == 0 { 2 } else { 1 };
                }
            }
        }
        // Bombo extra en contratiempos (antes del 3 y al final).
        2 => {
            for k in [n / 2 - 1, n - 2, n * 3 / 8] {
                if r.pasos[k][1] == 0 {
                    r.pasos[k][0] = r.pasos[k][0].max(2);
                }
            }
        }
        // Hi-hat abierto en los contratiempos de cada tiempo.
        3 => {
            let medio = (pt / 2).max(1) as usize;
            for b in 0..(n / pt as usize) {
                let k = b * pt as usize + medio;
                if k < n {
                    r.pasos[k][3] = 2;
                    r.pasos[k][2] = 0;
                }
            }
        }
        // Más suave: menos bombo, aro en vez de caja y el hi-hat solo en los tiempos.
        4 => {
            for (k, p) in r.pasos.iter_mut().enumerate() {
                if p[1] > 0 {
                    p[4] = p[1];
                    p[1] = 0;
                }
                p[2] = if k as u32 % pt == 0 { 1 } else { 0 };
                p[3] = 0;
                if k > 0 && k != n / 2 {
                    p[0] = p[0].min(1);
                }
            }
        }
        _ => {}
    }
    r
}

/// Ruido blanco estable (siempre igual para el mismo índice).
fn ruido(i: u64) -> f64 {
    let x = (i as u32).wrapping_mul(2_654_435_761) ^ ((i >> 32) as u32).wrapping_mul(40_503);
    let x = x ^ (x >> 15);
    let x = x.wrapping_mul(2_246_822_519) ^ (x >> 13);
    x as f64 / u32::MAX as f64 * 2.0 - 1.0
}

/// Ruido con más agudos (diferencia de dos muestras seguidas, a 48 kHz).
fn ruido_agudo(t: f64) -> f64 {
    let i = (t * 48_000.0) as u64;
    (ruido(i) - ruido(i + 1)) * 0.5
}

/// El sonido del instrumento `i` a los `t` segundos del golpe, con intensidad 0..1.
pub fn sonido(i: usize, t: f64, v: f64) -> f64 {
    let s = match i {
        // Bombo: barrido de 150 a 50 Hz con un golpe al principio.
        0 => {
            if t > 0.5 {
                return 0.0;
            }
            let fase = TAU * (48.0 * t + (110.0 / 28.0) * (1.0 - (-28.0 * t).exp()));
            fase.sin() * (-t * 7.5).exp() * 1.1 + ruido_agudo(t) * (-t * 400.0).exp() * 0.25
        }
        // Caja: tono de 190 Hz y ruido.
        1 => {
            if t > 0.35 {
                return 0.0;
            }
            (TAU * 190.0 * t).sin() * (-t * 22.0).exp() * 0.45 + ruido(( t * 48_000.0) as u64) * (-t * 15.0).exp() * 0.55
        }
        // Hi-hat cerrado.
        2 => {
            if t > 0.12 {
                return 0.0;
            }
            ruido_agudo(t) * (-t * 55.0).exp() * 0.5
        }
        // Hi-hat abierto.
        3 => {
            if t > 0.7 {
                return 0.0;
            }
            ruido_agudo(t) * (-t * 6.5).exp() * 0.38
        }
        // Aro (rimshot corto).
        4 => {
            if t > 0.08 {
                return 0.0;
            }
            ((TAU * 1720.0 * t).sin() * 0.6 + ruido_agudo(t) * 0.5) * (-t * 75.0).exp() * 0.55
        }
        // Palmas: tres ráfagas de ruido muy seguidas.
        _ => {
            if t > 0.3 {
                return 0.0;
            }
            let rafagas: f64 = [0.0, 0.011, 0.022].iter().filter(|&&d| t >= d).map(|&d| (-(t - d) * 180.0).exp()).sum();
            ruido_agudo(t) * (rafagas * 0.5 + (-t * 18.0).exp() * 0.4) * 0.8
        }
    };
    s * v
}

/// Una muestra del ritmo en el tiempo `b` (tiempos desde el compás 1, con decimales), con
/// `tiempos` por compás y la duración de un tiempo en segundos.
pub fn muestra(r: &Ritmo, b: f64, tiempos: u64, dur_tiempo: f64) -> f64 {
    let n = r.pasos.len();
    if n == 0 {
        return 0.0;
    }
    let pt = r.por_tiempo.max(1) as f64;
    // Paso dentro del compás (el ritmo es de 4 tiempos; en otras métricas se corta o se repite).
    let en_compas = b.rem_euclid(tiempos.max(1) as f64);
    let x = en_compas * pt;
    let paso = x.floor() as i64;
    let pasos_compas = ((tiempos.max(1) as f64) * pt) as i64;
    let mut s = 0.0;
    for i in 0..6 {
        // El golpe más reciente de este instrumento (hasta 8 pasos atrás, aunque sea del compás anterior).
        for atras in 0..8i64 {
            let k = paso - atras;
            let k_en = k.rem_euclid(pasos_compas.max(1)) as usize % n;
            let golpe = r.pasos[k_en][i];
            if golpe > 0 {
                let t = (x - k as f64) / pt * dur_tiempo;
                let v = [0.0, 0.35, 0.7, 1.0][golpe as usize];
                s += sonido(i, t.max(0.0), v);
                break;
            }
            // El hi-hat cerrado corta al abierto.
            if i == 3 && r.pasos[k_en][2] > 0 {
                break;
            }
        }
    }
    s * 0.6
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn setenta_y_cinco_ritmos_que_suenan() {
        let mut distintos = Vec::new();
        for e in 0..ESTILOS.len() {
            for v in 0..VARIACIONES.len() {
                let r = ritmo(e, v);
                assert!(r.pasos.iter().any(|p| p.iter().any(|&g| g > 0)), "{e}/{v} vacío");
                // Un compás a 120 BPM y 48 kHz: suena, sin NaN y sin pasarse.
                let (dur, sr) = (0.5, 48_000.0);
                let mut pico = 0f64;
                for i in 0..(4.0 * dur * sr) as usize {
                    let s = muestra(&r, i as f64 / sr / dur, 4, dur);
                    assert!(s.is_finite());
                    pico = pico.max(s.abs());
                }
                assert!(pico > 0.05 && pico < 2.0, "{e}/{v}: pico {pico}");
                if !distintos.contains(&r) {
                    distintos.push(r);
                }
            }
        }
        assert!(distintos.len() >= 70, "solo {} ritmos distintos", distintos.len());
    }

    #[test]
    fn texto_ida_y_vuelta() {
        let r = ritmo(3, 0);
        let t = r.a_texto();
        let l: Vec<&str> = t.iter().map(String::as_str).collect();
        assert_eq!(Ritmo::de_texto(r.por_tiempo, &[l[0], l[1], l[2], l[3], l[4], l[5]]), r);
    }
}
