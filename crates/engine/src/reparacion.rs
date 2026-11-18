//! Reparación espectral de una grabación: se ve como espectrograma y se eligen zonas (un tramo de
//! tiempo y de frecuencias) para bajarlas, borrarlas o repararlas (rellenarlas con lo que suena justo
//! antes y después, como para quitar un golpe, una tos o un chirrido sin dejar un hueco).
//!
//! STFT de 2048 con salto de 512 (raíz de Hann en el análisis y en la síntesis); las zonas tienen
//! bordes suaves (en el tiempo y en la frecuencia) para que el cambio no se note.
use rustfft::{FftPlanner, num_complex::Complex};
use std::f32::consts::PI;

pub const N: usize = 2048;
pub const SALTO: usize = 512;
pub const BINS: usize = N / 2 + 1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Modo {
    /// Bajar tantos dB (negativo) o subir (positivo).
    Ganancia(f32),
    /// Rellenar con lo que suena antes y después (solo baja, nunca sube).
    Reparar,
}

/// Una zona elegida: de `t0` a `t1` segundos y de `f0` a `f1` Hz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zona {
    pub t0: f32,
    pub t1: f32,
    pub f0: f32,
    pub f1: f32,
    pub modo: Modo,
}

/// Espectrograma para mostrar: magnitud en dB (≈ dBFS) de cada cuadro y bin, en mono.
pub struct Espectrograma {
    pub cuadros: usize,
    pub db: Vec<f32>,
    /// Segundos entre cuadros y centro del primero (negativo: empieza antes del audio).
    pub paso_s: f32,
    pub desde_s: f32,
}

impl Espectrograma {
    pub fn en(&self, cuadro: usize, bin: usize) -> f32 {
        self.db.get(cuadro * BINS + bin).copied().unwrap_or(-120.0)
    }
}

fn ventana() -> Vec<f32> {
    (0..N).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f32 / N as f32).cos()).sqrt()).collect()
}

/// Centro del cuadro `k` en segundos (el primero empieza una ventana antes del audio, así cada
/// muestra queda cubierta por las cuatro ventanas que se solapan).
pub fn tiempo_cuadro(k: usize, sr: f32) -> f32 {
    (k as f32 * SALTO as f32 - (N / 2) as f32) / sr
}

fn cuadro_de(t: f32, sr: f32) -> f32 {
    (t * sr + (N / 2) as f32) / SALTO as f32
}

/// STFT de una señal: el cuadro `k` empieza en `k * SALTO − N` (con la señal rellenada de ceros).
fn stft(x: &[f32]) -> Vec<Vec<Complex<f32>>> {
    let fft = FftPlanner::new().plan_fft_forward(N);
    let v = ventana();
    let cuadros = (x.len() + N).div_ceil(SALTO) + 1;
    let mut buf = vec![Complex::default(); N];
    (0..cuadros)
        .map(|k| {
            let inicio = k as isize * SALTO as isize - N as isize;
            for (i, b) in buf.iter_mut().enumerate() {
                let j = inicio + i as isize;
                let s = if j >= 0 && (j as usize) < x.len() { x[j as usize] } else { 0.0 };
                *b = Complex::new(s * v[i], 0.0);
            }
            fft.process(&mut buf);
            buf[..BINS].to_vec()
        })
        .collect()
}

/// Inversa de [`stft`] con suma solapada (la raíz de Hann dos veces con salto N/4 suma 2).
fn istft(cuadros: &[Vec<Complex<f32>>], largo: usize) -> Vec<f32> {
    let ifft = FftPlanner::new().plan_fft_inverse(N);
    let v = ventana();
    let mut y = vec![0.0f32; largo];
    let mut buf = vec![Complex::default(); N];
    let escala = 1.0 / (N as f32 * 2.0);
    for (k, c) in cuadros.iter().enumerate() {
        buf[..BINS].copy_from_slice(c);
        for b in 1..N / 2 {
            buf[N - b] = c[b].conj();
        }
        ifft.process(&mut buf);
        let inicio = k as isize * SALTO as isize - N as isize;
        for (i, b) in buf.iter().enumerate() {
            let j = inicio + i as isize;
            if j >= 0 && (j as usize) < largo {
                y[j as usize] += b.re * v[i] * escala;
            }
        }
    }
    y
}

/// Espectrograma (mono) del audio.
pub fn espectrograma(audio: &[[f32; 2]], sr: f32) -> Espectrograma {
    let mono: Vec<f32> = audio.iter().map(|f| (f[0] + f[1]) * 0.5).collect();
    let s = stft(&mono);
    // Una senoide de amplitud 1 da |X| ≈ N/4 con esta ventana: se lleva a 0 dB.
    let norma = 4.0 / N as f32;
    let db = s.iter().flat_map(|c| c.iter().map(|z| 20.0 * (z.norm() * norma).max(1e-7).log10())).collect();
    Espectrograma { cuadros: s.len(), db, paso_s: SALTO as f32 / sr, desde_s: tiempo_cuadro(0, sr) }
}

/// Ganancia (lineal) de una zona de ganancia en el cuadro `k` y el bin `b`, con bordes suaves: 2
/// cuadros en el tiempo y un cuarto de octava en la frecuencia.
fn peso(z: &Zona, k: usize, b: usize, sr: f32) -> f32 {
    let t = tiempo_cuadro(k, sr);
    let f = b as f32 * sr / N as f32;
    let dt = 2.0 * SALTO as f32 / sr;
    let en_t = ((t - (z.t0 - dt)) / dt).clamp(0.0, 1.0).min(((z.t1 + dt) - t) / dt).clamp(0.0, 1.0);
    let f0 = z.f0.max(1.0);
    let oct = |x: f32| x.max(1.0).log2();
    let en_f = ((oct(f) - (oct(f0) - 0.25)) / 0.25).clamp(0.0, 1.0).min(((oct(z.f1) + 0.25) - oct(f)) / 0.25).clamp(0.0, 1.0);
    let x = en_t * en_f;
    x * x * (3.0 - 2.0 * x)
}

/// Aplica las zonas (en orden) al audio y devuelve el audio reparado (mismo largo).
pub fn aplicar(audio: &[[f32; 2]], sr: f32, zonas: &[Zona]) -> Vec<[f32; 2]> {
    if zonas.is_empty() {
        return audio.to_vec();
    }
    let n = audio.len();
    let mut salida = vec![[0.0f32; 2]; n];
    for ch in 0..2 {
        let x: Vec<f32> = audio.iter().map(|f| f[ch]).collect();
        let mut s = stft(&x);
        let cuadros = s.len();
        let bin = |f: f32| ((f * N as f32 / sr).round().max(0.0) as usize).min(BINS - 1);
        let cuadro = |t: f32| (cuadro_de(t, sr).round().max(0.0) as usize).min(cuadros.saturating_sub(1));
        for z in zonas {
            match z.modo {
                Modo::Ganancia(db) => {
                    let g = 10f32.powf(db / 20.0);
                    // Con el borde suave incluido.
                    let (k0, k1) = (cuadro(z.t0 - 2.0 * SALTO as f32 / sr), cuadro(z.t1 + 2.0 * SALTO as f32 / sr));
                    let (b0, b1) = (bin(z.f0 * 0.84), bin(z.f1 * 1.19));
                    for (k, c) in s.iter_mut().enumerate().take(k1 + 1).skip(k0) {
                        for (b, v) in c.iter_mut().enumerate().take(b1 + 1).skip(b0) {
                            let w = peso(z, k, b, sr);
                            *v *= 1.0 + (g - 1.0) * w;
                        }
                    }
                }
                Modo::Reparar => {
                    // Magnitud de referencia antes y después (3 cuadros a cada lado, fuera del alcance
                    // de la ventana); dentro, la interpolación en dB entre las dos, con la fase original.
                    // Los cuadros cuya ventana toca la zona también se reparan.
                    let media = N / 2 / SALTO;
                    let (k0, k1) = (cuadro(z.t0).saturating_sub(media), (cuadro(z.t1) + media).min(cuadros - 1));
                    let (b0, b1) = (bin(z.f0), bin(z.f1));
                    let lado = |s: &[Vec<Complex<f32>>], desde: usize, hasta: usize, b: usize| {
                        let v: Vec<f32> = (desde..hasta).filter_map(|k| s.get(k)).map(|c| c[b].norm()).collect();
                        if v.is_empty() { None } else { Some(v.iter().sum::<f32>() / v.len() as f32) }
                    };
                    for b in b0..=b1 {
                        let antes = lado(&s, k0.saturating_sub(media + 4), k0.saturating_sub(media + 1), b);
                        let despues = lado(&s, (k1 + media + 1).min(cuadros), (k1 + media + 4).min(cuadros), b);
                        let (a, d) = match (antes, despues) {
                            (Some(a), Some(d)) => (a, d),
                            (Some(a), None) => (a, a),
                            (None, Some(d)) => (d, d),
                            (None, None) => (0.0, 0.0),
                        };
                        let largo = (k1 - k0).max(1) as f32;
                        for k in k0..=k1 {
                            let x = (k - k0) as f32 / largo;
                            let meta = (a.max(1e-9).ln() * (1.0 - x) + d.max(1e-9).ln() * x).exp();
                            let v = &mut s[k][b];
                            let m = v.norm();
                            if m > meta {
                                *v *= meta / m;
                            }
                        }
                    }
                }
            }
        }
        for (o, y) in salida.iter_mut().zip(istft(&s, n)) {
            o[ch] = y;
        }
    }
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn tono(f: f32, segundos: f32, sr: f32) -> Vec<[f32; 2]> {
        (0..(segundos * sr) as usize).map(|i| (2.0 * PI * f * i as f32 / sr).sin() * 0.3).map(|v| [v, v]).collect()
    }

    fn rms(v: &[[f32; 2]]) -> f32 {
        (v.iter().map(|s| s[0] * s[0]).sum::<f32>() / v.len().max(1) as f32).sqrt()
    }

    #[test]
    fn sin_zonas_queda_igual_y_la_ida_y_vuelta_es_exacta() {
        let sr = 48_000.0;
        let a = tono(440.0, 1.0, sr);
        let z = Zona { t0: 0.0, t1: 0.0001, f0: 19_000.0, f1: 19_500.0, modo: Modo::Ganancia(0.0) };
        let b = aplicar(&a, sr, &[z]);
        let error = a.iter().zip(&b).map(|(x, y)| (x[0] - y[0]).abs()).fold(0.0f32, f32::max);
        assert!(error < 1e-4, "error {error}");
    }

    #[test]
    fn baja_solo_la_zona() {
        let sr = 48_000.0;
        // Dos tonos: 300 Hz y 3 kHz; se baja 3 kHz entre 0,4 y 0,8 s.
        let a: Vec<[f32; 2]> = tono(300.0, 1.2, sr).iter().zip(tono(3000.0, 1.2, sr)).map(|(x, y)| [x[0] + y[0], x[1] + y[1]]).collect();
        let z = Zona { t0: 0.4, t1: 0.8, f0: 2000.0, f1: 4500.0, modo: Modo::Ganancia(-40.0) };
        let b = aplicar(&a, sr, &[z]);
        let e = espectrograma(&b, sr);
        let k = ((0.6 - e.desde_s) / e.paso_s) as usize;
        let (b300, b3k) = ((300.0 * N as f32 / sr) as usize, (3000.0 * N as f32 / sr) as usize);
        let (antes, ahora) = (espectrograma(&a, sr).en(k, b3k), e.en(k, b3k));
        eprintln!("3 kHz: {antes:.1} → {ahora:.1} dB; 300 Hz: {:.1} dB", e.en(k, b300));
        assert!(antes - ahora > 30.0);
        assert!((espectrograma(&a, sr).en(k, b300) - e.en(k, b300)).abs() < 1.0);
        // Fuera de la zona, igual.
        let fuera = (0.1 * sr) as usize..(0.25 * sr) as usize;
        assert!((rms(&a[fuera.clone()]) - rms(&b[fuera])).abs() < 1e-3);
    }

    #[test]
    fn reparar_quita_un_golpe() {
        let sr = 48_000.0;
        let mut a = tono(220.0, 1.0, sr);
        // Un golpe de 10 ms en 0,5 s.
        let mut semilla = 3u32;
        for s in a.iter_mut().skip((0.5 * sr) as usize).take((0.01 * sr) as usize) {
            semilla = semilla.wrapping_mul(1_103_515_245).wrapping_add(12345);
            let v = ((semilla >> 9) as f32 / (1u32 << 23) as f32 * 2.0 - 1.0) * 0.9;
            s[0] += v;
            s[1] += v;
        }
        let z = Zona { t0: 0.49, t1: 0.52, f0: 20.0, f1: 20_000.0, modo: Modo::Reparar };
        let b = aplicar(&a, sr, &[z]);
        let golpe = (0.5 * sr) as usize..(0.51 * sr) as usize;
        eprintln!("golpe: {:.3} → {:.3}", rms(&a[golpe.clone()]), rms(&b[golpe.clone()]));
        assert!(rms(&b[golpe]) < 0.35);
    }
}
