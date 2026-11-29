//! Audio a MIDI: convierte una grabación en notas, en tres modos.
//! - **Melodía** (una voz): el análisis de tono de la afinación (YIN), dividido en notas; la
//!   velocidad sale del volumen de cada nota.
//! - **Ritmo**: cada ataque es una nota corta; el bombo, la caja y el hi-hat se separan por cuánto
//!   grave y cuánto agudo tiene el golpe (36, 38 y 42, como en una batería General MIDI).
//! - **Acordes** (varias notas a la vez): espectro por tramos y, para cada nota posible, la suma de
//!   sus armónicos; las que sobresalen en varios tramos seguidos son notas.
use crate::afinacion;
use rustfft::{FftPlanner, num_complex::Complex};

/// Una nota encontrada: desde y hasta (frames del audio), tecla y velocidad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotaMidi {
    pub inicio: usize,
    pub fin: usize,
    pub nota: u8,
    pub vel: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    Melodia,
    Ritmo,
    Acordes,
}

/// Convierte `audio` (estéreo, a `sr`) en notas. `sensibilidad` 0..1: más alta encuentra notas más
/// suaves y más cortas.
pub fn convertir(audio: &[[f32; 2]], sr: f32, modo: Modo, sensibilidad: f32) -> Vec<NotaMidi> {
    let s = sensibilidad.clamp(0.0, 1.0);
    match modo {
        Modo::Melodia => melodia(audio, sr, s),
        Modo::Ritmo => ritmo(audio, sr, s),
        Modo::Acordes => acordes(audio, sr, s),
    }
}

/// Velocidad (1..127) de un nivel RMS: de −50 dB a 0 dB.
fn velocidad(rms: f32) -> u8 {
    let db = 20.0 * rms.max(1e-6).log10();
    (((db + 50.0) / 50.0).clamp(0.0, 1.0) * 110.0 + 17.0).round() as u8
}

fn melodia(audio: &[[f32; 2]], sr: f32, s: f32) -> Vec<NotaMidi> {
    let a = afinacion::analizar(audio, sr);
    let piso = a.energia.iter().copied().fold(0.0f32, f32::max) * (0.08 - 0.07 * s);
    let minimo = ((0.09 - 0.05 * s) / a.paso_s).ceil() as usize;
    afinacion::notas(&a)
        .into_iter()
        .filter(|n| n.fin - n.inicio >= minimo)
        .filter_map(|n| {
            let e = &a.energia[n.inicio..n.fin.min(a.energia.len())];
            let rms = e.iter().sum::<f32>() / e.len().max(1) as f32;
            (rms >= piso).then(|| NotaMidi {
                inicio: (n.inicio as f32 * a.paso_s * sr) as usize,
                fin: (n.fin as f32 * a.paso_s * sr) as usize,
                nota: n.centro.round().clamp(0.0, 127.0) as u8,
                vel: velocidad(rms),
            })
        })
        .collect()
}

fn ritmo(audio: &[[f32; 2]], sr: f32, s: f32) -> Vec<NotaMidi> {
    let ataques = crate::find_onsets(audio, sr, 0.3 + 0.6 * s);
    let ventana = (sr * 0.05) as usize;
    let corta = (sr * 0.1) as usize;
    ataques
        .iter()
        .enumerate()
        .map(|(i, &a)| {
            let golpe = &audio[a.min(audio.len())..(a + ventana).min(audio.len())];
            let mono: Vec<f32> = golpe.iter().map(|f| (f[0] + f[1]) * 0.5).collect();
            let rms = (mono.iter().map(|x| x * x).sum::<f32>() / mono.len().max(1) as f32).sqrt();
            // Cruces por cero: muchos = agudo (platillos); pocos = grave (bombo).
            let cruces = mono.windows(2).filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0)).count() as f32 / mono.len().max(1) as f32 * sr;
            let nota = if cruces < 400.0 {
                36
            } else if cruces > 3500.0 {
                42
            } else {
                38
            };
            let fin = ataques.get(i + 1).copied().unwrap_or(audio.len()).min(a + corta);
            NotaMidi { inicio: a, fin: fin.max(a + 1), nota, vel: velocidad(rms * 1.4) }
        })
        .collect()
}

fn acordes(audio: &[[f32; 2]], sr: f32, s: f32) -> Vec<NotaMidi> {
    const N: usize = 8192;
    let hop = (sr * 0.05) as usize;
    let mono: Vec<f32> = audio.iter().map(|f| (f[0] + f[1]) * 0.5).collect();
    if mono.len() < N {
        return vec![];
    }
    let fft = FftPlanner::<f32>::new().plan_fft_forward(N);
    let ventana: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / N as f32).cos()).collect();
    let (baja, alta) = (36u8, 96u8);
    let bin = |hz: f32| (hz * N as f32 / sr).round() as usize;
    // Por cada tramo, qué notas suenan (fuerza de cada una).
    let mut tramos: Vec<(usize, Vec<(u8, f32)>)> = vec![];
    let mut buf = vec![Complex::new(0.0f32, 0.0); N];
    let mut pos = 0;
    while pos + N <= mono.len() {
        for (b, (x, w)) in buf.iter_mut().zip(mono[pos..pos + N].iter().zip(&ventana)) {
            *b = Complex::new(x * w, 0.0);
        }
        fft.process(&mut buf);
        let mag: Vec<f32> = buf[..N / 2].iter().map(|c| c.norm()).collect();
        let pico = |hz: f32| {
            let b = bin(hz);
            (b.saturating_sub(1)..=(b + 1).min(mag.len() - 1)).map(|i| mag[i]).fold(0.0, f32::max)
        };
        // Fuerza de cada nota: su fundamental y armónicos, castigando si la octava de abajo suena
        // más (para no confundir un armónico con una nota).
        let fuerza: Vec<(u8, f32)> = (baja..=alta)
            .map(|n| {
                let f0 = afinacion::midi_a_hz(n as f32);
                let mut s = 0.0;
                let mut mayor = 0.0f32;
                for h in 1..=4 {
                    if f0 * h as f32 >= sr / 2.0 {
                        break;
                    }
                    let p = pico(f0 * h as f32);
                    mayor = mayor.max(p);
                    s += p / h as f32;
                }
                // La fundamental tiene que sonar de verdad (si no, son los armónicos de otra nota).
                if pico(f0) < mayor * 0.3 {
                    s = 0.0;
                }
                (n, s)
            })
            .collect();
        let maximo = fuerza.iter().map(|x| x.1).fold(0.0, f32::max);
        let umbral = maximo * (0.45 - 0.25 * s);
        let mut activas: Vec<(u8, f32)> = fuerza
            .iter()
            .enumerate()
            .filter(|(i, (_, f))| *f > umbral && *f > 1e-3 && fuerza.get(i.wrapping_sub(1)).is_none_or(|x| x.1 <= *f) && fuerza.get(i + 1).is_none_or(|x| x.1 < *f))
            .map(|(_, &x)| x)
            .collect();
        // Sin las que son la octava (o la quinta de arriba) de otra más fuerte que ya suena.
        activas.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut elegidas: Vec<(u8, f32)> = vec![];
        for (n, f) in activas {
            if elegidas.iter().any(|(m, _)| n > *m && matches!(n - m, 12 | 19 | 24)) {
                continue;
            }
            if elegidas.len() < 6 {
                elegidas.push((n, f));
            }
        }
        tramos.push((pos + N / 2, elegidas));
        pos += hop;
    }
    // Notas: una tecla presente en tramos seguidos (al menos tres).
    let mut notas = vec![];
    for n in baja..=alta {
        let mut desde: Option<(usize, f32, usize)> = None;
        for (k, (centro, act)) in tramos.iter().enumerate() {
            let esta = act.iter().find(|x| x.0 == n).map(|x| x.1);
            match (esta, desde) {
                (Some(f), None) => desde = Some((k, f, 1)),
                (Some(f), Some((a, m, c))) => desde = Some((a, m.max(f), c + 1)),
                (None, Some((a, m, c))) => {
                    if c >= 3 {
                        notas.push((a, k, n, m, *centro));
                    }
                    desde = None;
                }
                _ => {}
            }
        }
        if let Some((a, m, c)) = desde
            && c >= 3
        {
            notas.push((a, tramos.len(), n, m, mono.len()));
        }
    }
    let fuerte = notas.iter().map(|x| x.3).fold(0.0, f32::max).max(1e-6);
    let mut v: Vec<NotaMidi> = notas
        .into_iter()
        .map(|(a, b, n, m, _)| {
            let inicio = tramos[a].0.saturating_sub(N / 2);
            let fin = tramos.get(b).map_or(mono.len(), |t| t.0.saturating_sub(N / 2)).max(inicio + 1);
            NotaMidi { inicio, fin, nota: n, vel: (40.0 + 80.0 * (m / fuerte)).round().min(127.0) as u8 }
        })
        .collect();
    v.sort_by_key(|n| (n.inicio, n.nota));
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Un tono con algunos armónicos (como un instrumento) de `segundos`, a `hz`.
    fn tono(hz: f32, segundos: f32, sr: f32) -> Vec<f32> {
        (0..(segundos * sr) as usize)
            .map(|i| {
                let t = i as f32 / sr;
                let env = (t * 40.0).min(1.0) * ((segundos - t) * 40.0).clamp(0.0, 1.0);
                env * (0.5 * (t * hz * std::f32::consts::TAU).sin() + 0.2 * (t * hz * 2.0 * std::f32::consts::TAU).sin() + 0.1 * (t * hz * 3.0 * std::f32::consts::TAU).sin())
            })
            .collect()
    }

    #[test]
    fn una_melodia_conocida_sale_con_sus_notas() {
        let sr = 44_100.0;
        // Do, Mi, Sol, La, Re (MIDI 60, 64, 67, 69, 62), medio segundo cada una con un silencio corto.
        let teclas = [60u8, 64, 67, 69, 62];
        let mut audio = vec![];
        for &n in &teclas {
            audio.extend(tono(afinacion::midi_a_hz(n as f32), 0.45, sr).into_iter().map(|x| [x, x]));
            audio.extend(std::iter::repeat_n([0.0, 0.0], (0.05 * sr) as usize));
        }
        let notas = convertir(&audio, sr, Modo::Melodia, 0.5);
        let encontradas: Vec<u8> = notas.iter().map(|n| n.nota).collect();
        assert_eq!(encontradas, teclas, "{notas:?}");
        // Cada nota empieza cerca de donde debe (±30 ms).
        for (k, n) in notas.iter().enumerate() {
            let esperado = k as f32 * 0.5 * sr;
            assert!((n.inicio as f32 - esperado).abs() < 0.03 * sr, "nota {k} en {}", n.inicio);
        }
    }

    #[test]
    fn un_ritmo_sale_con_sus_golpes_en_su_lugar() {
        let sr = 44_100.0;
        let mut audio = vec![[0.0f32; 2]; (2.0 * sr) as usize];
        // Bombo (grave) en 0 y 1 s, hi-hat (ruido agudo) en 0,5 y 1,5 s.
        let mut semilla = 1u32;
        for (t, grave) in [(0.0, true), (0.5, false), (1.0, true), (1.5, false)] {
            let a = (t * sr) as usize + 100;
            for i in 0..(0.12 * sr) as usize {
                let x = i as f32 / sr;
                let v = if grave {
                    (x * 60.0 * std::f32::consts::TAU).sin() * (-x * 25.0).exp() * 0.9
                } else {
                    semilla ^= semilla << 13;
                    semilla ^= semilla >> 17;
                    semilla ^= semilla << 5;
                    let r = semilla as f32 / u32::MAX as f32 * 2.0 - 1.0;
                    r * (-x * 60.0).exp() * 0.6
                };
                audio[a + i] = [v, v];
            }
        }
        let golpes = convertir(&audio, sr, Modo::Ritmo, 0.5);
        assert_eq!(golpes.len(), 4, "{golpes:?}");
        assert_eq!(golpes.iter().map(|g| g.nota).collect::<Vec<_>>(), vec![36, 42, 36, 42]);
        for (g, t) in golpes.iter().zip([0.0, 0.5, 1.0, 1.5]) {
            assert!((g.inicio as f32 / sr - t).abs() < 0.03, "golpe en {}", g.inicio as f32 / sr);
        }
    }

    #[test]
    fn un_acorde_sale_con_sus_tres_notas() {
        let sr = 44_100.0;
        // Do mayor (60, 64, 67) durante un segundo y medio.
        let partes: Vec<Vec<f32>> = [60u8, 64, 67].iter().map(|&n| tono(afinacion::midi_a_hz(n as f32), 1.5, sr)).collect();
        let audio: Vec<[f32; 2]> = (0..partes[0].len()).map(|i| {
            let x = partes.iter().map(|p| p[i]).sum::<f32>() * 0.4;
            [x, x]
        }).collect();
        let notas = convertir(&audio, sr, Modo::Acordes, 0.5);
        let mut teclas: Vec<u8> = notas.iter().map(|n| n.nota).collect();
        teclas.sort();
        teclas.dedup();
        assert_eq!(teclas, vec![60, 64, 67], "{notas:?}");
    }
}
