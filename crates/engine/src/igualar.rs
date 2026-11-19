//! QUANTUM Sync: iguala una voz doblada (dobles, coros, armonías) a una voz guía, en tiempo, en tono
//! y, si se quiere, en volumen.
//!
//! 1. **Rasgos**: cada 5 ms, la energía en 24 bandas logarítmicas (100 Hz–8 kHz, en dB) con la media de
//!    cada banda restada (así no importa que las dos voces tengan distinto timbre o nivel) y su
//!    variación (marca los ataques de las sílabas).
//! 2. **Alineación**: DTW (alineamiento temporal dinámico) dentro de un margen alrededor de la
//!    diagonal (± `margen_ms`), con un pequeño castigo para los pasos que no son diagonales. El camino
//!    dice qué instante del doble corresponde a cada instante del guía; se suaviza (35 ms), se aplica
//!    en la proporción pedida y se fuerza a no ir nunca hacia atrás.
//! 3. **Estiramiento**: WSOLA variable (granos de 40 ms con ventana de Hann al 50 %, y en cada grano
//!    se busca el desplazamiento de ±6 ms que mejor empalma la forma de onda con el anterior), así el
//!    audio se adelanta o se atrasa sin cambiar el tono ni sonar a «cortado».
//! 4. **Tono**: se analizan las dos voces (YIN cada 5 ms). En cada tramo se mira el intervalo que
//!    canta el doble respecto del guía, redondeado al semitono y estable en una ventana de 200 ms (0 si
//!    es un doble al unísono, 3, 4, 7… si es una armonía). El destino es la curva del guía más ese
//!    intervalo: el doble copia la afinación, los deslizamientos y el vibrato del guía pero conserva su
//!    nota. Se aplica con TD-PSOLA (sin cambiar formantes).
//! 5. **Volumen** (opcional): la envolvente de 10 ms del doble se acerca a la del guía (±12 dB).
use crate::afinacion;
use rustfft::{FftPlanner, num_complex::Complex};

const PASO_S: f32 = 0.005;
const BANDAS: usize = 24;

#[derive(Clone, Copy, Debug)]
pub struct Ajustes {
    /// Cuánto se corrige el tiempo, el tono y el volumen (0..1).
    pub tiempo: f32,
    pub tono: f32,
    pub volumen: f32,
    /// Lo más que se puede mover un instante (ms).
    pub margen_ms: f32,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self { tiempo: 1.0, tono: 0.7, volumen: 0.0, margen_ms: 120.0 }
    }
}

pub struct Resultado {
    pub audio: Vec<[f32; 2]>,
    /// Desfase medio con el guía donde canta (ms), antes y después.
    pub desfase_antes_ms: f32,
    pub desfase_despues_ms: f32,
    /// Diferencia media de afinación respecto del intervalo (centésimas), antes y después.
    pub tono_antes: f32,
    pub tono_despues: f32,
    /// Para la gráfica: envolventes cada 10 ms (dB) del guía, del doble antes y después, y el tono
    /// (MIDI) del guía y del doble después, cada 10 ms.
    pub env_guia: Vec<f32>,
    pub env_antes: Vec<f32>,
    pub env_despues: Vec<f32>,
    pub tono_guia: Vec<Option<f32>>,
    pub tono_doble: Vec<Option<f32>>,
}

/// Rasgos por tramo de 5 ms (bandas normalizadas y su variación) y energía (dB).
fn rasgos(x: &[[f32; 2]], sr: f32) -> (Vec<[f32; BANDAS]>, Vec<[f32; BANDAS]>, Vec<f32>) {
    let paso = (sr * PASO_S).round().max(1.0) as usize;
    let nfft = ((sr * 0.02) as usize).next_power_of_two();
    let fft = FftPlanner::<f32>::new().plan_fft_forward(nfft);
    let ventana: Vec<f32> = (0..nfft).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / nfft as f32).cos()).collect();
    let bin = |f: f32| ((f / sr * nfft as f32) as usize).clamp(1, nfft / 2 - 1);
    let bordes: Vec<usize> = (0..=BANDAS).map(|b| bin(100.0 * 80f32.powf(b as f32 / BANDAS as f32))).collect();
    let n = x.len() / paso + 1;
    let mut bandas = Vec::with_capacity(n);
    let mut energia = Vec::with_capacity(n);
    let mut buf = vec![Complex::new(0.0f32, 0.0); nfft];
    for k in 0..n {
        let c = (k * paso) as isize - (nfft / 2) as isize;
        for (i, b) in buf.iter_mut().enumerate() {
            let j = c + i as isize;
            let v = if j >= 0 && (j as usize) < x.len() { let s = x[j as usize]; (s[0] + s[1]) * 0.5 } else { 0.0 };
            *b = Complex::new(v * ventana[i], 0.0);
        }
        fft.process(&mut buf);
        let mut e = [0f32; BANDAS];
        let mut total = 0f32;
        for b in 0..BANDAS {
            let (a, z) = (bordes[b], bordes[b + 1].max(bordes[b] + 1));
            let s: f32 = buf[a..z].iter().map(|c| c.norm_sqr()).sum::<f32>() / (z - a) as f32;
            total += s;
            e[b] = 10.0 * (s + 1e-9).log10();
        }
        bandas.push(e);
        energia.push(10.0 * (total / BANDAS as f32 + 1e-9).log10());
    }
    // Media de cada banda donde hay sonido (hasta 50 dB debajo del máximo).
    let tope = energia.iter().copied().fold(-200.0, f32::max);
    let activos: Vec<usize> = (0..n).filter(|&k| energia[k] > tope - 50.0).collect();
    for b in 0..BANDAS {
        let m = activos.iter().map(|&k| bandas[k][b]).sum::<f32>() / activos.len().max(1) as f32;
        for e in bandas.iter_mut() {
            e[b] -= m;
        }
    }
    let delta: Vec<[f32; BANDAS]> = (0..n).map(|k| std::array::from_fn(|b| bandas[(k + 1).min(n - 1)][b] - bandas[k.saturating_sub(1)][b])).collect();
    (bandas, delta, energia)
}

/// Para cada tramo del guía, el tramo del doble que le corresponde (DTW dentro de ± `w` tramos).
fn alinear(g: &(Vec<[f32; BANDAS]>, Vec<[f32; BANDAS]>, Vec<f32>), d: &(Vec<[f32; BANDAS]>, Vec<[f32; BANDAS]>, Vec<f32>), w: usize) -> Vec<f32> {
    let (n, m) = (g.0.len(), d.0.len());
    if n == 0 || m == 0 {
        return vec![];
    }
    let silencio_g = g.2.iter().copied().fold(-200.0, f32::max) - 45.0;
    let silencio_d = d.2.iter().copied().fold(-200.0, f32::max) - 45.0;
    let costo = |i: usize, j: usize| -> f32 {
        if g.2[i] < silencio_g && d.2[j] < silencio_d {
            return 0.0;
        }
        let mut s = 0f32;
        for b in 0..BANDAS {
            let (a, c) = (g.0[i][b] - d.0[j][b], g.1[i][b] - d.1[j][b]);
            s += a * a + 0.5 * c * c;
        }
        (s / BANDAS as f32).sqrt()
    };
    let ancho = 2 * w + 1;
    let centro = |i: usize| (i as f64 * (m - 1) as f64 / (n - 1).max(1) as f64).round() as isize;
    // Castigo de los pasos no diagonales: una fracción del costo típico sobre la diagonal.
    let mut diag: Vec<f32> = (0..n).step_by(4).map(|i| costo(i, centro(i) as usize)).collect();
    diag.sort_by(|a, b| a.total_cmp(b));
    let castigo = 0.15 * diag.get(diag.len() / 2).copied().unwrap_or(1.0).max(0.1);
    let mut acum = vec![f32::INFINITY; n * ancho];
    let idx = |i: usize, j: isize| -> Option<usize> {
        let o = j - centro(i) + w as isize;
        (o >= 0 && (o as usize) < ancho && j >= 0 && (j as usize) < m).then(|| i * ancho + o as usize)
    };
    for i in 0..n {
        let c0 = centro(i);
        for o in 0..ancho {
            let j = c0 - w as isize + o as isize;
            if j < 0 || j as usize >= m {
                continue;
            }
            let c = costo(i, j as usize);
            let previo = if i == 0 && j == 0 {
                0.0
            } else {
                let mut mejor = f32::INFINITY;
                if i > 0 {
                    if let Some(k) = idx(i - 1, j - 1) {
                        mejor = mejor.min(acum[k]);
                    }
                    if let Some(k) = idx(i - 1, j) {
                        mejor = mejor.min(acum[k] + castigo);
                    }
                }
                if let Some(k) = idx(i, j - 1) {
                    mejor = mejor.min(acum[k] + castigo);
                }
                mejor
            };
            acum[i * ancho + o] = c + previo;
        }
    }
    // Camino de vuelta desde el final.
    let mut suma = vec![0f64; n];
    let mut cuenta = vec![0u32; n];
    let (mut i, mut j) = (n - 1, (m - 1) as isize);
    if idx(i, j).is_none() {
        j = centro(i);
    }
    loop {
        suma[i] += j as f64;
        cuenta[i] += 1;
        if i == 0 && j <= 0 {
            break;
        }
        let opciones = [(i.checked_sub(1), j - 1, 0.0), (i.checked_sub(1), j, castigo), (Some(i), j - 1, castigo)];
        let mut mejor: Option<(usize, isize, f32)> = None;
        for (ii, jj, extra) in opciones {
            let Some(ii) = ii else { continue };
            if ii == i && jj < 0 {
                continue;
            }
            if let Some(k) = idx(ii, jj) {
                let v = acum[k] + extra;
                if v.is_finite() && mejor.is_none_or(|(_, _, b)| v < b) {
                    mejor = Some((ii, jj, v));
                }
            }
        }
        match mejor {
            Some((ii, jj, _)) => (i, j) = (ii, jj),
            None if i > 0 => (i, j) = (i - 1, centro(i - 1)),
            None => break,
        }
    }
    (0..n).map(|i| if cuenta[i] > 0 { (suma[i] / cuenta[i] as f64) as f32 } else { centro(i) as f32 }).collect()
}

/// WSOLA variable: la muestra `o` de la salida sale de la posición `fuente(o)` de `x`.
fn estirar(x: &[[f32; 2]], fuente: &dyn Fn(f32) -> f32, n_out: usize, sr: f32) -> Vec<[f32; 2]> {
    let g = ((0.04 * sr) as usize).max(16) & !1;
    let ho = g / 2;
    let tol = (0.006 * sr) as isize;
    let ventana: Vec<f32> = (0..g).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / g as f32).cos()).collect();
    let mono = |k: isize| -> f32 { if k >= 0 && (k as usize) < x.len() { let s = x[k as usize]; s[0] + s[1] } else { 0.0 } };
    let mut out = vec![[0f32; 2]; n_out + g];
    let mut pesos = vec![0f32; n_out + g];
    let mut previo: Option<isize> = None;
    let mut o = 0usize;
    while o < n_out {
        let nominal = (fuente(o as f32 + ho as f32) - ho as f32).round() as isize;
        let elegido = match previo {
            Some(p) => {
                // Lo que seguiría naturalmente al grano anterior, contra los candidatos.
                let natural = p + ho as isize;
                let mut mejor = (nominal, f32::MIN);
                let mut d = -tol;
                while d <= tol {
                    let c = nominal + d;
                    let mut s = 0f32;
                    let mut k = 0;
                    while k < ho {
                        s += mono(c + k as isize) * mono(natural + k as isize);
                        k += 4;
                    }
                    if s > mejor.1 {
                        mejor = (c, s);
                    }
                    d += 2;
                }
                mejor.0
            }
            None => nominal,
        };
        for k in 0..g {
            let j = elegido + k as isize;
            if j >= 0 && (j as usize) < x.len() {
                let s = x[j as usize];
                out[o + k][0] += s[0] * ventana[k];
                out[o + k][1] += s[1] * ventana[k];
            }
            pesos[o + k] += ventana[k];
        }
        previo = Some(elegido);
        o += ho;
    }
    out.truncate(n_out);
    for (s, p) in out.iter_mut().zip(&pesos) {
        if *p > 1e-3 {
            s[0] /= p;
            s[1] /= p;
        }
    }
    out
}

/// Envolvente cada 10 ms (dB).
fn envolvente(x: &[[f32; 2]], sr: f32) -> Vec<f32> {
    let n = ((sr * 0.01) as usize).max(1);
    x.chunks(n).map(|c| 10.0 * (c.iter().map(|s| (s[0] * s[0] + s[1] * s[1]) * 0.5).sum::<f32>() / c.len() as f32 + 1e-10).log10()).collect()
}

/// Diferencias de tono (semitonos) entre doble y guía por tramo, y el intervalo de referencia de
/// cada tramo (redondeado al semitono, estable en ±200 ms).
fn intervalos(guia: &afinacion::Analisis, doble: &afinacion::Analisis) -> (Vec<Option<f32>>, Vec<Option<f32>>) {
    let n = guia.tono.len().min(doble.tono.len());
    let dif: Vec<Option<f32>> = (0..n).map(|k| Some(doble.tono[k]? - guia.tono[k]?)).collect();
    let r = (0.2 / guia.paso_s.max(1e-4)) as usize;
    let referencia = (0..n)
        .map(|k| {
            let mut v: Vec<f32> = dif[k.saturating_sub(r)..(k + r + 1).min(n)].iter().flatten().copied().collect();
            if v.len() < 5 {
                return None;
            }
            v.sort_by(|a, b| a.total_cmp(b));
            Some(v[v.len() / 2].round())
        })
        .collect();
    (dif, referencia)
}

/// Desvío medio (centésimas) de la afinación respecto del intervalo.
fn desvio_tono(dif: &[Option<f32>], referencia: &[Option<f32>]) -> f32 {
    let v: Vec<f32> = dif.iter().zip(referencia).filter_map(|(d, r)| Some((d.as_ref()? - r.as_ref()?).abs())).filter(|d| *d < 1.0).collect();
    if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() / v.len() as f32 * 100.0 }
}

/// Iguala `doble` a `guia` (los dos del mismo largo y alineados en el timeline).
pub fn igualar(guia: &[[f32; 2]], doble: &[[f32; 2]], sr: f32, aj: &Ajustes) -> Resultado {
    let n_out = doble.len();
    let (rg, rd) = (rasgos(guia, sr), rasgos(doble, sr));
    let w = ((aj.margen_ms.clamp(10.0, 500.0) / 1000.0) / PASO_S).round() as usize;
    let mapa = alinear(&rg, &rd, w);
    let n = mapa.len();
    // Desplazamiento (tramos) suavizado en 35 ms, en la proporción pedida, sin volver atrás.
    let crudo: Vec<f32> = (0..n).map(|i| mapa[i] - i as f32).collect();
    let r = 3usize;
    let mut desplazamiento: Vec<f32> = (0..n).map(|i| {
        let (a, b) = (i.saturating_sub(r), (i + r + 1).min(n));
        crudo[a..b].iter().sum::<f32>() / (b - a) as f32
    }).collect();
    let tope_g = rg.2.iter().copied().fold(-200.0, f32::max) - 40.0;
    let activos: Vec<usize> = (0..n).filter(|&i| rg.2[i] > tope_g).collect();
    let medio = |v: &[f32], k: f32| activos.iter().map(|&i| v[i].abs() * k).sum::<f32>() / activos.len().max(1) as f32 * PASO_S * 1000.0;
    let desfase_antes_ms = medio(&desplazamiento, 1.0);
    let desfase_despues_ms = medio(&desplazamiento, 1.0 - aj.tiempo.clamp(0.0, 1.0));
    let mut posiciones: Vec<f32> = Vec::with_capacity(n);
    for (i, d) in desplazamiento.iter_mut().enumerate() {
        let p = (i as f32 + *d * aj.tiempo.clamp(0.0, 1.0)).max(posiciones.last().copied().unwrap_or(0.0));
        posiciones.push(p);
    }
    let paso = sr * PASO_S;
    let fuente = |o: f32| -> f32 {
        let f = o / paso;
        let k = (f.floor() as usize).min(n.saturating_sub(1));
        let t = f - k as f32;
        let (a, b) = (posiciones.get(k).copied().unwrap_or(f), posiciones.get(k + 1).copied().unwrap_or(posiciones.get(k).copied().unwrap_or(f) + 1.0));
        (a + (b - a) * t) * paso
    };
    let mut audio = if aj.tiempo > 0.001 && n > 1 { estirar(doble, &fuente, n_out, sr) } else { doble.to_vec() };
    // Tono: la curva del guía más el intervalo del doble.
    let ag = afinacion::analizar(guia, sr);
    let ad = afinacion::analizar(&audio, sr);
    let (dif, referencia) = intervalos(&ag, &ad);
    let tono_antes = desvio_tono(&dif, &referencia);
    let mut tono_despues = tono_antes;
    let mut ad_final = ad.clone();
    if aj.tono > 0.001 {
        let destino: Vec<Option<f32>> = (0..ad.tono.len())
            .map(|k| {
                let (t, d, r) = (ad.tono[k]?, dif.get(k).copied().flatten()?, referencia.get(k).copied().flatten()?);
                let g = t - d; // tono del guía
                let meta = g + r;
                // Lejos del intervalo (otra sílaba, un error): no se toca.
                if (meta - t).abs() > 1.5 {
                    return None;
                }
                Some(t + (meta - t) * aj.tono.clamp(0.0, 1.0))
            })
            .collect();
        audio = afinacion::aplicar_destino(&audio, sr, &ad, &destino);
        ad_final = afinacion::analizar(&audio, sr);
        let (d2, r2) = intervalos(&ag, &ad_final);
        tono_despues = desvio_tono(&d2, &r2);
    }
    // Volumen: la envolvente del doble hacia la del guía.
    if aj.volumen > 0.001 {
        let (eg, ea) = (envolvente(guia, sr), envolvente(&audio, sr));
        let n10 = ((sr * 0.01) as usize).max(1);
        let objetivo: Vec<f32> = eg.iter().zip(&ea).map(|(g, a)| if *g > -50.0 && *a > -50.0 { ((g - a) * aj.volumen).clamp(-12.0, 12.0) } else { 0.0 }).collect();
        let coef = 1.0 - (-1.0 / (0.03 * sr)).exp();
        let mut gdb = 0f32;
        for (i, s) in audio.iter_mut().enumerate() {
            gdb += (objetivo.get(i / n10).copied().unwrap_or(0.0) - gdb) * coef;
            let l = 10f32.powf(gdb / 20.0);
            s[0] *= l;
            s[1] *= l;
        }
    }
    let cada_10ms = |a: &afinacion::Analisis| -> Vec<Option<f32>> {
        let k = (0.01 / a.paso_s.max(1e-4)).round().max(1.0) as usize;
        a.tono.iter().step_by(k).copied().collect()
    };
    Resultado {
        env_guia: envolvente(guia, sr),
        env_antes: envolvente(doble, sr),
        env_despues: envolvente(&audio, sr),
        tono_guia: cada_10ms(&ag),
        tono_doble: cada_10ms(&ad_final),
        audio,
        desfase_antes_ms,
        desfase_despues_ms,
        tono_antes,
        tono_despues,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Notas con armónicos (como una vocal), con silencios: (inicio s, fin s, nota MIDI).
    fn voz(notas: &[(f32, f32, f32)], largo: f32, sr: f32) -> Vec<[f32; 2]> {
        let mut x = vec![[0f32; 2]; (largo * sr) as usize];
        for &(a, b, m) in notas {
            let f = afinacion::midi_a_hz(m);
            let (ia, ib) = ((a * sr) as usize, ((b * sr) as usize).min(x.len()));
            let mut fase = 0f32;
            for i in ia..ib {
                let t = (i - ia) as f32 / sr;
                let env = (t / 0.01).min(1.0) * (((ib - i) as f32 / sr) / 0.02).min(1.0);
                fase += f / sr;
                let v: f32 = (1..12).map(|h| (std::f32::consts::TAU * fase * h as f32).sin() / h as f32 * if h == 2 || h == 3 { 1.6 } else { 1.0 }).sum();
                x[i] = [v * env * 0.15; 2];
            }
        }
        x
    }

    fn inicios(x: &[[f32; 2]], sr: f32) -> Vec<f32> {
        let e = envolvente(x, sr);
        let mut v = Vec::new();
        for k in 1..e.len() {
            if e[k] > -30.0 && e[k - 1] <= -30.0 {
                v.push(k as f32 * 0.01);
            }
        }
        v
    }

    #[test]
    fn alinea_el_tiempo_y_el_tono_de_un_doble() {
        let sr = 48_000.0;
        let guia = voz(&[(0.2, 0.6, 60.0), (0.8, 1.3, 64.0), (1.5, 2.0, 67.0)], 2.4, sr);
        // El doble entra 45 ms tarde, 35 ms antes y 25 ms tarde, y canta 30 centésimas alto.
        let doble = voz(&[(0.245, 0.645, 60.3), (0.765, 1.265, 64.3), (1.525, 2.025, 67.3)], 2.4, sr);
        let r = igualar(&guia, &doble, sr, &Ajustes { tiempo: 1.0, tono: 1.0, volumen: 0.0, margen_ms: 120.0 });
        let (ig, ir) = (inicios(&guia, sr), inicios(&r.audio, sr));
        assert_eq!(ig.len(), 3, "{ig:?}");
        assert_eq!(ir.len(), 3, "{ir:?}");
        for (a, b) in ig.iter().zip(&ir) {
            assert!((a - b).abs() <= 0.015, "inicios guía {ig:?}, igualado {ir:?}");
        }
        assert!(r.desfase_antes_ms > 15.0, "desfase antes {}", r.desfase_antes_ms);
        // Afinación: el doble queda al unísono con el guía.
        let ag = afinacion::analizar(&guia, sr);
        let ar = afinacion::analizar(&r.audio, sr);
        for (t, nota) in [(0.4f32, 60.0f32), (1.05, 64.0), (1.75, 67.0)] {
            let k = (t / ag.paso_s) as usize;
            let v = ar.tono[k].expect("hay voz");
            assert!((v - nota).abs() < 0.1, "a {t} s: {v} (esperado {nota}); antes {} c, después {} c", r.tono_antes, r.tono_despues);
        }
        assert!(r.tono_despues < r.tono_antes * 0.5, "afinación {} → {} centésimas", r.tono_antes, r.tono_despues);
    }

    /// Una armonía (una tercera arriba) conserva su intervalo: se corrige a la tercera justa, no al
    /// unísono.
    #[test]
    fn la_armonia_conserva_su_intervalo() {
        let sr = 48_000.0;
        let guia = voz(&[(0.2, 1.2, 60.0)], 1.5, sr);
        let doble = voz(&[(0.2, 1.2, 64.25)], 1.5, sr);
        let r = igualar(&guia, &doble, sr, &Ajustes { tiempo: 0.0, tono: 1.0, volumen: 0.0, margen_ms: 120.0 });
        let a = afinacion::analizar(&r.audio, sr);
        let v = a.tono[(0.7 / a.paso_s) as usize].unwrap();
        assert!((v - 64.0).abs() < 0.1, "armonía: {v}");
    }
}
