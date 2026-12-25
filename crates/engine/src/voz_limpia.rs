//! QUANTUM Voz Limpia: deja la voz sola. Quita el ruido de fondo (una red neuronal de reducción de
//! ruido, `nnnoiseless`, BSD-3), el eco y la reverberación de la sala (estimación de la cola tardía,
//! como en `dereverb.rs`) y deja elegir cuánto del fondo se conserva.
//!
//! Por canal: la red limpia la señal en cuadros de 10 ms; luego un análisis espectral (STFT de 1024
//! con salto de 256) compara la señal original (con el mismo retardo) y la limpia, banda por banda:
//! - ganancia de ruido = |limpia| / |original| (lo que la red quitó),
//! - ganancia de sala = 1 − cola estimada / energía (la cola es la energía de hace ~50 ms caída según
//!   el tiempo de reverberación),
//! y la suma de las dos, escalada por la limpieza general y la de cada una de las 6 bandas, se aplica
//! a la señal original, con un piso que es el fondo que se conserva. Escuchar lo quitado invierte la
//! ganancia. Latencia: la de la red (480 muestras) más un cuadro del análisis.
use crate::AtomicF32;
use nnnoiseless::DenoiseState;
use rustfft::{Fft, FftPlanner, num_complex::Complex};
use std::{collections::VecDeque, f32::consts::PI, sync::Arc};

const N: usize = 1024;
const SALTO: usize = 256;
const BINS: usize = N / 2 + 1;
const CUADRO: usize = DenoiseState::FRAME_SIZE;
/// Retardo de la red: devuelve el cuadro anterior.
const RETARDO_RED: usize = CUADRO;
/// Bordes de las 6 bandas de limpieza (Hz).
pub const BORDES: [f32; 5] = [150.0, 400.0, 1000.0, 2500.0, 6000.0];

/// Parámetros (en el orden de `FxKind::VozLimpia.params()`).
pub const P_LIMPIEZA: usize = 0;
pub const P_RUIDO: usize = 1;
pub const P_SALA: usize = 2;
pub const P_RT60: usize = 3;
pub const P_FONDO: usize = 4;
pub const P_BANDA: usize = 5;
pub const P_SALIDA: usize = 11;
pub const P_ESCUCHAR: usize = 12;
pub const N_PARAMS: usize = 13;

pub static PARAMS: [(&str, f32, f32, f32); N_PARAMS] = [
    ("Limpieza", 0.0, 1.0, 0.8),
    ("Ruido", 0.0, 1.0, 1.0),
    ("Reverberación", 0.0, 1.0, 0.7),
    ("Sala s", 0.2, 3.0, 0.8),
    ("Fondo dB", -60.0, 0.0, -60.0),
    ("Graves", 0.0, 1.0, 1.0),
    ("Cuerpo", 0.0, 1.0, 1.0),
    ("Medios", 0.0, 1.0, 1.0),
    ("Presencia", 0.0, 1.0, 1.0),
    ("Brillo", 0.0, 1.0, 1.0),
    ("Aire", 0.0, 1.0, 1.0),
    ("Salida dB", -12.0, 12.0, 0.0),
    ("Escuchar lo quitado", 0.0, 1.0, 0.0),
];

struct Canal {
    red: Box<DenoiseState<'static>>,
    /// Entrada que espera completar un cuadro de la red.
    pendiente: Vec<f32>,
    /// Original con el retardo de la red, y la salida de la red, listos para el análisis.
    cola_x: VecDeque<f32>,
    cola_y: VecDeque<f32>,
    /// Ventanas del análisis (las últimas N muestras de cada una).
    vx: Vec<f32>,
    vy: Vec<f32>,
    /// Suma solapada de la síntesis y la salida lista.
    ola: Vec<f32>,
    salida: VecDeque<f32>,
    /// Energía limpia de los cuadros anteriores (para la cola de la sala) y ganancias anteriores.
    historia: VecDeque<Vec<f32>>,
    g_prev: Vec<f32>,
    /// Energías suavizadas (≈ 20 ms) del original y de la salida de la red.
    px_s: Vec<f32>,
    py_s: Vec<f32>,
    /// Piso de ruido estimado de cada bin (sigue el mínimo: baja enseguida, sube 2 dB/s).
    piso: Vec<f32>,
    /// Energía promediada lento (≈ 0,3 s) para seguir el piso sin que salte.
    px_l: Vec<f32>,
    /// Cuadros analizados (el piso se ajusta rápido al empezar).
    cuadros: usize,
    /// Probabilidad de voz del último cuadro de la red (con voz, el piso no sube).
    voz: f32,
    tmp_in: Vec<f32>,
    tmp_out: Vec<f32>,
}

impl Canal {
    fn new() -> Self {
        let mut cola_x = VecDeque::with_capacity(8192);
        cola_x.extend(std::iter::repeat_n(0.0, RETARDO_RED));
        Self {
            red: DenoiseState::new(),
            pendiente: Vec::with_capacity(CUADRO),
            cola_x,
            cola_y: VecDeque::with_capacity(8192),
            vx: vec![0.0; N],
            vy: vec![0.0; N],
            ola: vec![0.0; N],
            salida: VecDeque::with_capacity(8192),
            historia: VecDeque::with_capacity(64),
            g_prev: vec![1.0; BINS],
            px_s: vec![0.0; BINS],
            py_s: vec![0.0; BINS],
            piso: vec![0.0; BINS],
            px_l: vec![0.0; BINS],
            cuadros: 0,
            voz: 0.0,
            tmp_in: vec![0.0; CUADRO],
            tmp_out: vec![0.0; CUADRO],
        }
    }
}

pub struct VozLimpia {
    sr: f32,
    canales: [Canal; 2],
    fft: Arc<dyn Fft<f32>>,
    ifft: Arc<dyn Fft<f32>>,
    ventana: Vec<f32>,
    bx: Vec<Complex<f32>>,
    by: Vec<Complex<f32>>,
    /// Banda (0..6) de cada bin y banda del visor (0..`BANDAS`, o `BANDAS` si queda fuera).
    banda: Vec<usize>,
    visor: Vec<usize>,
    /// Acumulado del visor de los dos canales: entrada, salida.
    acum: [Vec<f32>; 2],
    cuenta: [Vec<u32>; 2],
}

/// Cuadros del análisis entre el sonido directo y el comienzo de la cola (≈ 50 ms).
fn cuadros_cola(sr: f32) -> usize {
    ((0.05 * sr / SALTO as f32).round() as usize).max(1)
}

impl VozLimpia {
    pub fn new(sr: f32) -> Self {
        let mut plan = FftPlanner::new();
        // Raíz de Hann en el análisis y en la síntesis (con salto de N/4 suman 2: se divide).
        let ventana: Vec<f32> = (0..N).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f32 / N as f32).cos()).sqrt()).collect();
        let hz = |k: usize| k as f32 * sr / N as f32;
        let banda = (0..BINS).map(|k| BORDES.iter().filter(|&&b| hz(k) >= b).count()).collect();
        let n_visor = crate::fx::BANDAS;
        let visor = (0..BINS)
            .map(|k| {
                let f = hz(k);
                if (20.0..20000.0).contains(&f) { (((f / 20.0).log10() / 3.0) * n_visor as f32) as usize } else { n_visor }
            })
            .collect();
        Self {
            sr,
            canales: [Canal::new(), Canal::new()],
            fft: plan.plan_fft_forward(N),
            ifft: plan.plan_fft_inverse(N),
            ventana,
            bx: vec![Complex::default(); N],
            by: vec![Complex::default(); N],
            banda,
            visor,
            acum: [vec![0.0; n_visor], vec![0.0; n_visor]],
            cuenta: [vec![0; n_visor], vec![0; n_visor]],
        }
    }

    pub const LATENCIA: usize = RETARDO_RED + N;

    /// Procesa `buf`. Escribe el visor: `entrada` y `salida` (dB por banda del visor) y `quitado`
    /// (cuánto se bajó cada banda, dB positivos).
    pub fn procesar(&mut self, buf: &mut [[f32; 2]], p: &[f32; N_PARAMS], entrada: &[AtomicF32], salida: &[AtomicF32], quitado: &[AtomicF32]) {
        for ch in 0..2 {
            for s in buf.iter() {
                self.canales[ch].pendiente.push(s[ch]);
                if self.canales[ch].pendiente.len() == CUADRO {
                    self.cuadro_red(ch);
                    while self.canales[ch].cola_y.len() >= SALTO && self.canales[ch].cola_x.len() >= SALTO {
                        self.cuadro_analisis(ch, p);
                    }
                }
            }
        }
        let g = 10f32.powf(p[P_SALIDA] / 20.0);
        for s in buf.iter_mut() {
            for ch in 0..2 {
                s[ch] = self.canales[ch].salida.pop_front().unwrap_or(0.0) * g;
            }
        }
        // Visor: promedio de lo acumulado desde la última vez.
        for (k, ((e, s), q)) in entrada.iter().zip(salida).zip(quitado).enumerate() {
            if self.cuenta[0][k] > 0 {
                let a = 10.0 * (self.acum[0][k] / self.cuenta[0][k] as f32).max(1e-14).log10();
                let b = 10.0 * (self.acum[1][k] / self.cuenta[1][k].max(1) as f32).max(1e-14).log10();
                e.set(a);
                s.set(b);
                q.set((a - b).max(0.0));
                self.acum[0][k] = 0.0;
                self.acum[1][k] = 0.0;
                self.cuenta[0][k] = 0;
                self.cuenta[1][k] = 0;
            }
        }
    }

    /// Pasa un cuadro por la red: la salida y el original retrasado quedan para el análisis.
    fn cuadro_red(&mut self, ch: usize) {
        let c = &mut self.canales[ch];
        for (d, s) in c.tmp_in.iter_mut().zip(&c.pendiente) {
            *d = s * 32768.0;
        }
        c.voz = c.red.process_frame(&mut c.tmp_out, &c.tmp_in);
        c.cola_y.extend(c.tmp_out.iter().map(|v| v / 32768.0));
        c.cola_x.extend(c.pendiente.drain(..));
    }

    fn cuadro_analisis(&mut self, ch: usize, p: &[f32; N_PARAMS]) {
        let sr = self.sr;
        let c = &mut self.canales[ch];
        c.vx.copy_within(SALTO.., 0);
        c.vy.copy_within(SALTO.., 0);
        for i in 0..SALTO {
            c.vx[N - SALTO + i] = c.cola_x.pop_front().unwrap_or(0.0);
            c.vy[N - SALTO + i] = c.cola_y.pop_front().unwrap_or(0.0);
        }
        for i in 0..N {
            self.bx[i] = Complex::new(c.vx[i] * self.ventana[i], 0.0);
            self.by[i] = Complex::new(c.vy[i] * self.ventana[i], 0.0);
        }
        self.fft.process(&mut self.bx);
        self.fft.process(&mut self.by);
        let limpieza = p[P_LIMPIEZA];
        let (a_ruido, a_sala) = (p[P_RUIDO], p[P_SALA]);
        let rt60 = p[P_RT60].max(0.1);
        let fondo = 10f32.powf(p[P_FONDO] / 20.0);
        let escuchar = p[P_ESCUCHAR] >= 0.5;
        // Cola de la sala: energía de hace `nl` cuadros caída según el RT60.
        let nl = cuadros_cola(sr);
        let caida = (-2.0 * 3.0 * std::f32::consts::LN_10 / rt60 * (nl * SALTO) as f32 / sr).exp();
        let vieja = if c.historia.len() >= nl { c.historia.get(c.historia.len() - nl) } else { None };
        let mut potencia = vec![0.0f32; BINS];
        // Las energías se suavizan unos 20 ms (la razón de un solo cuadro salta mucho); la ganancia,
        // otro poco y parejo en las dos direcciones (sin «burbujas» ni bombeo).
        let a_pot = (-(SALTO as f32) / (0.02 * sr)).exp();
        let suelta = (-(SALTO as f32) / (0.015 * sr)).exp();
        for k in 0..BINS {
            let (px, py) = (self.bx[k].norm_sqr(), self.by[k].norm_sqr());
            c.px_s[k] = c.px_s[k] * a_pot + px * (1.0 - a_pot);
            c.py_s[k] = c.py_s[k] * a_pot + py * (1.0 - a_pot);
            // Ruido: lo que quitó la red y lo que queda del piso de ruido estacionario (resta
            // espectral con un poco de sobre-resta), lo que baje más.
            // Sin voz sube 3 dB/s, o 30 dB/s si quedó más de 6 dB debajo de lo que suena.
            let lento = c.piso[k] * 4.0 >= c.px_l[k];
            let sube = 10f32.powf(if lento { 3.0 } else { 30.0 } / 10.0 * SALTO as f32 / sr);
            let a_l = (-(SALTO as f32) / (0.3 * sr)).exp();
            c.px_l[k] = if c.px_l[k] <= 0.0 { px } else { c.px_l[k] * a_l + px * (1.0 - a_l) };
            // El primer segundo el piso es el mínimo que se vio (arranca arriba de todo y baja); después
            // sigue bajando con el mínimo y solo sube cuando no hay voz.
            let arranque = c.cuadros < (1.0 * sr / SALTO as f32) as usize;
            // (Los primeros 100 ms la ventana todavía se está llenando: no se mide.)
            if c.cuadros < (0.1 * sr / SALTO as f32) as usize {
                c.piso[k] = f32::MAX;
            }
            c.piso[k] = if c.px_l[k] < c.piso[k] {
                c.px_l[k]
            } else if !arranque && c.voz < 0.5 {
                c.piso[k] * sube
            } else {
                c.piso[k]
            };
            let g_piso = (1.0 - 2.0 * c.piso[k].min(c.px_l[k]) / c.px_s[k].max(1e-20)).max(0.0).sqrt();
            let g_ruido = (c.py_s[k] / c.px_s[k].max(1e-20)).sqrt().min(1.0).min(g_piso);
            potencia[k] = c.px_s[k] * g_ruido * g_ruido;
            let g_sala = match vieja {
                Some(v) => (1.0 - caida * v[k] / potencia[k].max(1e-20)).clamp(0.0, 1.0),
                None => 1.0,
            };
            // Cuánto se quita: lo que quitaría cada una, escalado por su cantidad, la limpieza y la banda.
            let quita = 1.0 - (1.0 - a_ruido * (1.0 - g_ruido)) * (1.0 - a_sala * (1.0 - g_sala));
            let mut g = 1.0 - limpieza * p[P_BANDA + self.banda[k]] * quita;
            g = g.max(fondo);
            g = c.g_prev[k] * suelta + g * (1.0 - suelta);
            c.g_prev[k] = g;
            let gs = if escuchar { 1.0 - g } else { g };
            // Visor (solo del primer canal y el segundo, sumados).
            let v = self.visor[k];
            if v < self.acum[0].len() {
                self.acum[0][v] += px;
                self.acum[1][v] += px * gs * gs;
                self.cuenta[0][v] += 1;
                self.cuenta[1][v] += 1;
            }
            self.bx[k] *= gs;
            if k > 0 && k < N - k {
                self.bx[N - k] = self.bx[k].conj();
            }
        }
        c.cuadros += 1;

        c.historia.push_back(potencia);
        if c.historia.len() > nl + 1 {
            c.historia.pop_front();
        }
        self.ifft.process(&mut self.bx);
        // Suma solapada: la raíz de Hann dos veces con salto N/4 suma 2; la FFT inversa escala por N.
        let escala = 1.0 / (N as f32 * 2.0);
        for i in 0..N {
            c.ola[i] += self.bx[i].re * self.ventana[i] * escala;
        }
        c.salida.extend(c.ola[..SALTO].iter().copied());
        c.ola.copy_within(SALTO.., 0);
        c.ola[N - SALTO..].iter_mut().for_each(|v| *v = 0.0);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn params() -> [f32; N_PARAMS] {
        std::array::from_fn(|i| PARAMS[i].3)
    }

    fn rms(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
    }

    /// Con la limpieza en 0 la señal pasa igual (con su retardo).
    #[test]
    fn sin_limpieza_pasa_igual() {
        let sr = 48_000.0;
        let mut v = VozLimpia::new(sr);
        let mut p = params();
        p[P_LIMPIEZA] = 0.0;
        let n = 48_000;
        let entrada: Vec<f32> = (0..n).map(|i| 0.3 * (2.0 * PI * 440.0 * i as f32 / sr).sin()).collect();
        let mut buf: Vec<[f32; 2]> = entrada.iter().map(|&x| [x, x]).collect();
        let (a, b, c) = ((0..96).map(|_| AtomicF32::new(0.0)).collect::<Vec<_>>(), (0..96).map(|_| AtomicF32::new(0.0)).collect::<Vec<_>>(), (0..96).map(|_| AtomicF32::new(0.0)).collect::<Vec<_>>());
        for trozo in buf.chunks_mut(256) {
            v.procesar(trozo, &p, &a, &b, &c);
        }
        let l = VozLimpia::LATENCIA - N + N - SALTO;
        // Busca el retardo real y compara.
        let mut mejor = (0usize, f32::MAX);
        for d in l.saturating_sub(600)..l + 600 {
            let err: f32 = (20_000..30_000).map(|i| (buf[i][0] - entrada[i - d]).powi(2)).sum();
            if err < mejor.1 {
                mejor = (d, err);
            }
        }
        let dif: Vec<f32> = (20_000..30_000).map(|i| buf[i][0] - entrada[i - mejor.0]).collect();
        eprintln!("retardo {} (esperado ~{l}), error rms {:.5}", mejor.0, rms(&dif));
        assert!(rms(&dif) < 0.01, "la señal cambia sin limpieza: {}", rms(&dif));
    }

    /// Frases cantadas (notas que cambian, vibrato y pausas) con ruido de fondo: la voz casi no
    /// pierde volumen y en las pausas el ruido baja mucho.
    #[test]
    fn respeta_la_voz_y_quita_el_ruido_de_las_pausas() {
        let sr = 48_000.0;
        let mut v = VozLimpia::new(sr);
        let p = params();
        let notas = [180.0, 202.0, 227.0, 240.0, 202.0, 160.0];
        let canta = |t: f32| (t % 1.4) < 1.0;
        let mut fase = 0.0f32;
        let (mut y1, mut y2) = (0.0f32, 0.0f32);
        let mut semilla = 7u32;
        let mut voz = Vec::new();
        let mut ruido = Vec::new();
        for i in 0..(6.0 * sr) as usize {
            let t = i as f32 / sr;
            let f0 = notas[((t / 0.5) as usize) % notas.len()] * 2f32.powf(0.3 * (2.0 * PI * 5.0 * t).sin() / 12.0);
            fase = (fase + f0 / sr).fract();
            let pulso = if canta(t) { (1.0 - fase).powi(3) - 0.25 } else { 0.0 };
            let (r, w) = (0.97f32, 2.0 * PI * 700.0 / sr);
            let y = pulso + 2.0 * r * w.cos() * y1 - r * r * y2;
            (y2, y1) = (y1, y);
            voz.push(y * 0.03);
            semilla = semilla.wrapping_mul(1_103_515_245).wrapping_add(12345);
            ruido.push(((semilla >> 9) as f32 / (1u32 << 23) as f32 * 2.0 - 1.0) * 0.004);
        }
        let mut buf: Vec<[f32; 2]> = voz.iter().zip(&ruido).map(|(a, b)| [a + b, a + b]).collect();
        let (a, b, c) = ((0..96).map(|_| AtomicF32::new(0.0)).collect::<Vec<_>>(), (0..96).map(|_| AtomicF32::new(0.0)).collect::<Vec<_>>(), (0..96).map(|_| AtomicF32::new(0.0)).collect::<Vec<_>>());
        for trozo in buf.chunks_mut(512) {
            v.procesar(trozo, &p, &a, &b, &c);
        }
        let l = 1760;
        let tramo = |desde: f32, hasta: f32| ((desde * sr) as usize, (hasta * sr) as usize);
        // Voz: 2,9–3,7 s (cantando); pausa: 3,95–4,15 s.
        let (va, vb) = tramo(2.9, 3.7);
        let (pa, pb) = tramo(3.95, 4.15);
        let sal = |a: usize, b: usize| buf[a + l..b + l].iter().map(|s| s[0]).collect::<Vec<_>>();
        let voz_db = 20.0 * (rms(&sal(va, vb)) / rms(&voz[va..vb])).log10();
        let pausa_db = 20.0 * (rms(&ruido[pa..pb]) / rms(&sal(pa, pb)).max(1e-9)).log10();
        eprintln!("voz {voz_db:+.1} dB, ruido en las pausas {pausa_db:.1} dB menos");
        assert!(voz_db > -4.5, "la voz bajó {voz_db:.1} dB");
        assert!(pausa_db > 8.0, "el ruido de las pausas solo bajó {pausa_db:.1} dB");
    }

    /// Ruido blanco solo: la limpieza lo baja mucho.
    #[test]
    fn baja_el_ruido() {
        let sr = 48_000.0;
        let mut v = VozLimpia::new(sr);
        let p = params();
        let mut semilla = 12345u32;
        let mut azar = || {
            semilla = semilla.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (semilla >> 9) as f32 / (1u32 << 23) as f32 * 2.0 - 1.0
        };
        let entrada: Vec<f32> = (0..96_000).map(|_| 0.05 * azar()).collect();
        let mut buf: Vec<[f32; 2]> = entrada.iter().map(|&x| [x, x]).collect();
        let (a, b, c) = ((0..96).map(|_| AtomicF32::new(0.0)).collect::<Vec<_>>(), (0..96).map(|_| AtomicF32::new(0.0)).collect::<Vec<_>>(), (0..96).map(|_| AtomicF32::new(0.0)).collect::<Vec<_>>());
        for trozo in buf.chunks_mut(480) {
            v.procesar(trozo, &p, &a, &b, &c);
        }
        let antes = rms(&entrada[48_000..]);
        let despues = rms(&buf[48_000..].iter().map(|s| s[0]).collect::<Vec<_>>());
        eprintln!("ruido: {:.1} dB menos", 20.0 * (antes / despues.max(1e-9)).log10());
        assert!(despues < antes * 0.5);
    }
}
