//! Afinación de voz nota por nota (como un editor de tono): análisis, notas y síntesis.
//!
//! 1. **Análisis** ([`analizar`]): el tono de cada tramo de 5 ms con YIN (diferencia normalizada
//!    acumulada) calculada con FFT, a 16 kHz (la voz no pasa de 1 kHz de fundamental), con
//!    interpolación parabólica del mínimo (precisión de centésimas) y limpieza de saltos de octava.
//! 2. **Notas** ([`notas`]): tramos con voz donde el tono se mantiene; cada una con su tono central
//!    (media ponderada por energía, en semitonos MIDI con decimales).
//! 3. **Síntesis** ([`aplicar`]): TD-PSOLA. Se marcan los períodos del audio original (alineados a
//!    los picos de la onda) y se vuelven a sumar, con ventana de Hann de dos períodos, separados por
//!    el período nuevo. Así cambia el tono sin cambiar el largo ni los formantes (la voz no suena
//!    "a ardilla"). Las partes sin voz (consonantes, respiraciones) quedan como estaban.
use rustfft::{FftPlanner, num_complex::Complex};

/// Frecuencia del análisis.
const SR_ANALISIS: f32 = 16_000.0;
/// Paso del análisis (5 ms a 16 kHz).
pub const PASO: usize = 80;
/// Ventana del análisis (64 ms: dos períodos de 31 Hz… alcanza para voces graves de 60 Hz).
const VENTANA: usize = 1024;
const F_MIN: f32 = 60.0;
const F_MAX: f32 = 1000.0;
/// Umbral de YIN: debajo hay periodicidad (voz); arriba, ruido o silencio.
const UMBRAL: f32 = 0.15;

/// Tono de la voz a lo largo del audio, un valor cada `paso_s` segundos.
#[derive(Clone, Debug, Default)]
pub struct Analisis {
    pub paso_s: f32,
    /// Tono en semitonos MIDI (69 = la 440 Hz) con decimales; `None` donde no hay voz.
    pub tono: Vec<Option<f32>>,
    /// Energía (RMS) de cada tramo.
    pub energia: Vec<f32>,
}

pub fn hz_a_midi(f: f32) -> f32 {
    69.0 + 12.0 * (f / 440.0).log2()
}

pub fn midi_a_hz(m: f32) -> f32 {
    440.0 * 2f32.powf((m - 69.0) / 12.0)
}

/// Mezcla a mono y baja a 16 kHz (promedio con un filtro de media móvil antes de diezmar).
fn a_16k(audio: &[[f32; 2]], sr: f32) -> Vec<f32> {
    let mono: Vec<f32> = audio.iter().map(|f| (f[0] + f[1]) * 0.5).collect();
    let r = sr / SR_ANALISIS;
    if r <= 1.0 {
        return mono;
    }
    let n = (mono.len() as f32 / r) as usize;
    let ancho = r.ceil() as usize;
    (0..n)
        .map(|i| {
            let c = (i as f32 * r) as usize;
            let (a, b) = (c.saturating_sub(ancho / 2), (c + ancho / 2 + 1).min(mono.len()));
            mono[a..b].iter().sum::<f32>() / (b - a).max(1) as f32
        })
        .collect()
}

/// Analiza el tono de la voz de `audio` (estéreo, a `sr`).
pub fn analizar(audio: &[[f32; 2]], sr: f32) -> Analisis {
    let x = a_16k(audio, sr);
    let tramos = x.len().saturating_sub(VENTANA) / PASO + 1;
    let (lag_min, lag_max) = ((SR_ANALISIS / F_MAX) as usize, ((SR_ANALISIS / F_MIN) as usize).min(VENTANA / 2 - 2));
    let n_fft = (VENTANA * 2).next_power_of_two();
    let mut planner = FftPlanner::<f32>::new();
    let (ida, vuelta) = (planner.plan_fft_forward(n_fft), planner.plan_fft_inverse(n_fft));
    let mut buf = vec![Complex::new(0.0, 0.0); n_fft];
    let mut tono = Vec::with_capacity(tramos);
    let mut energia = Vec::with_capacity(tramos);
    // Energía acumulada para los términos de energía de la función diferencia.
    let mut cuadrados = vec![0.0f64; x.len() + 1];
    for (i, v) in x.iter().enumerate() {
        cuadrados[i + 1] = cuadrados[i] + (*v as f64) * (*v as f64);
    }
    let w = VENTANA / 2;
    for t in 0..tramos {
        let ini = t * PASO;
        let seg = &x[ini..(ini + VENTANA).min(x.len())];
        if seg.len() < VENTANA {
            break;
        }
        let e = ((cuadrados[ini + VENTANA] - cuadrados[ini]) / VENTANA as f64).sqrt() as f32;
        energia.push(e);
        if e < 1e-4 {
            tono.push(None);
            continue;
        }
        // Autocorrelación r(τ) = Σ x[j] x[j+τ] (j < w) con FFT: correlación cruzada de la primera
        // mitad con la ventana entera.
        for (k, c) in buf.iter_mut().enumerate() {
            *c = Complex::new(if k < w { seg[k] } else { 0.0 }, 0.0);
        }
        ida.process(&mut buf);
        let mut b2: Vec<Complex<f32>> = (0..n_fft).map(|k| Complex::new(if k < VENTANA { seg[k] } else { 0.0 }, 0.0)).collect();
        ida.process(&mut b2);
        for (a, b) in buf.iter_mut().zip(&b2) {
            *a = a.conj() * b;
        }
        vuelta.process(&mut buf);
        let r: Vec<f32> = buf.iter().map(|c| c.re / n_fft as f32).collect();
        // d(τ) = e(0..w) + e(τ..τ+w) − 2 r(τ); diferencia normalizada acumulada (CMNDF).
        let e0 = (cuadrados[ini + w] - cuadrados[ini]) as f32;
        let mut d = vec![1.0f32; lag_max + 2];
        let mut suma = 0.0f32;
        for tau in 1..=lag_max + 1 {
            let et = (cuadrados[ini + tau + w] - cuadrados[ini + tau]) as f32;
            let dif = (e0 + et - 2.0 * r[tau]).max(0.0);
            suma += dif;
            d[tau] = if suma > 0.0 { dif * tau as f32 / suma } else { 1.0 };
        }
        // Primer mínimo bajo el umbral (o el mínimo global si es claro).
        let mut elegido = None;
        let mut tau = lag_min;
        while tau <= lag_max {
            if d[tau] < UMBRAL {
                while tau < lag_max && d[tau + 1] < d[tau] {
                    tau += 1;
                }
                elegido = Some(tau);
                break;
            }
            tau += 1;
        }
        let Some(tau) = elegido else {
            tono.push(None);
            continue;
        };
        // Interpolación parabólica del mínimo.
        let (a, b, c) = (d[tau - 1], d[tau], d[tau + 1]);
        let den = a - 2.0 * b + c;
        let fino = if den.abs() > 1e-12 { tau as f32 + 0.5 * (a - c) / den } else { tau as f32 };
        tono.push(Some(hz_a_midi(SR_ANALISIS / fino)));
    }
    let mut a = Analisis { paso_s: PASO as f32 / SR_ANALISIS, tono, energia };
    limpiar(&mut a);
    a
}

/// Quita lo que no es voz y los saltos sueltos: tramos muy suaves (respiraciones, ecos), saltos de
/// octava, picos cortos lejos de sus vecinos (consonantes como la «s», que parecen agudísimas) y
/// valores aislados.
fn limpiar(a: &mut Analisis) {
    let n = a.tono.len();
    // Muy suave comparado con lo más fuerte de la toma: no se toma como voz.
    let mut e: Vec<f32> = a.energia.clone();
    e.sort_by(f32::total_cmp);
    let fuerte = e.get(e.len() * 95 / 100).copied().unwrap_or(0.0);
    for (t, en) in a.tono.iter_mut().zip(&a.energia) {
        if *en < fuerte * 0.06 {
            *t = None;
        }
    }
    // Picos de hasta 40 ms a más de 5 semitonos de lo que hay antes y después.
    let corto = 8usize;
    let mut i = 0;
    while i < n {
        if a.tono[i].is_none() {
            i += 1;
            continue;
        }
        let ini = i;
        while i + 1 < n && a.tono[i + 1].zip(a.tono[i]).is_some_and(|(x, y)| (x - y).abs() < 1.5) {
            i += 1;
        }
        let fin = i + 1;
        if fin - ini <= corto {
            let antes = a.tono[..ini].iter().rev().take(20).flatten().next().copied();
            let despues = a.tono[fin..].iter().take(20).flatten().next().copied();
            let medio = a.tono[ini].unwrap_or(0.0);
            let lejos = |v: Option<f32>| v.is_none_or(|v| (v - medio).abs() > 5.0);
            if lejos(antes) && lejos(despues) && (antes.is_some() || despues.is_some()) {
                a.tono[ini..fin].iter_mut().for_each(|t| *t = None);
            }
        }
        i = fin;
    }
    // Mediana de 5 de los vecinos con voz como referencia; un valor a ±12 de ella se corrige.
    let original = a.tono.clone();
    for i in 0..n {
        let Some(v) = original[i] else { continue };
        let mut vec: Vec<f32> = original[i.saturating_sub(2)..(i + 3).min(n)].iter().flatten().copied().collect();
        if vec.len() < 3 {
            continue;
        }
        vec.sort_by(f32::total_cmp);
        let med = vec[vec.len() / 2];
        let k = ((med - v) / 12.0).round();
        if k != 0.0 && ((v + 12.0 * k) - med).abs() < 1.0 {
            a.tono[i] = Some(v + 12.0 * k);
        }
    }
    for i in 0..n {
        let antes = i == 0 || a.tono[i - 1].is_none();
        let despues = i + 1 >= n || a.tono[i + 1].is_none();
        if antes && despues {
            a.tono[i] = None;
        }
    }
}

/// Una nota de la voz: de `inicio` a `fin` (índices del análisis, `fin` excluido).
#[derive(Clone, Debug, PartialEq)]
pub struct NotaVoz {
    pub inicio: usize,
    pub fin: usize,
    /// Tono central (MIDI con decimales), ponderado por la energía.
    pub centro: f32,
    /// Cuánto se mueve (semitonos) y cuánto se endereza hacia el centro (0 = nada, 1 = recta).
    pub mover: f32,
    pub enderezar: f32,
}

impl NotaVoz {
    /// Tono central después de moverla.
    pub fn destino(&self) -> f32 {
        self.centro + self.mover
    }
}

/// Divide la voz en notas: tramos con voz donde el tono no se aleja más de 0,8 semitonos del
/// promedio de la nota (más de 25 ms seguidos lejos = nota nueva). Mínimo 50 ms.
pub fn notas(a: &Analisis) -> Vec<NotaVoz> {
    let n = a.tono.len();
    let minimo = (0.05 / a.paso_s).ceil() as usize;
    let lejos_max = (0.025 / a.paso_s).ceil() as usize;
    let mut v = Vec::new();
    let mut i = 0;
    while i < n {
        if a.tono[i].is_none() {
            i += 1;
            continue;
        }
        let ini = i;
        let (mut suma, mut peso, mut lejos) = (0.0f32, 0.0f32, 0usize);
        let mut fin = i;
        while i < n {
            let Some(t) = a.tono[i] else { break };
            let p = a.energia.get(i).copied().unwrap_or(1.0).max(1e-6);
            let media = if peso > 0.0 { suma / peso } else { t };
            if (t - media).abs() > 0.8 {
                lejos += 1;
                if lejos > lejos_max {
                    // La nota termina donde empezó a alejarse.
                    i -= lejos - 1;
                    break;
                }
            } else {
                lejos = 0;
                suma += t * p;
                peso += p;
                fin = i + 1;
            }
            i += 1;
        }
        let fin = fin.max(ini + 1);
        if fin - ini >= minimo && peso > 0.0 {
            v.push(NotaVoz { inicio: ini, fin, centro: suma / peso, mover: 0.0, enderezar: 0.0 });
        }
        i = i.max(fin);
    }
    v
}

/// Tono deseado en cada tramo del análisis según las correcciones de las notas (`None` = sin
/// cambio). Entre notas y en los bordes la corrección entra y sale suave (15 ms).
pub fn curva_destino(a: &Analisis, notas: &[NotaVoz]) -> Vec<Option<f32>> {
    let n = a.tono.len();
    let mut cambio = vec![0.0f32; n];
    let mut hay = vec![false; n];
    let suave = (0.015 / a.paso_s).ceil().max(1.0) as usize;
    for nota in notas {
        for (k, i) in (nota.inicio..nota.fin.min(n)).enumerate() {
            let Some(t) = a.tono[i] else { continue };
            // Peso de entrada y salida.
            let largo = nota.fin - nota.inicio;
            let borde = (k.min(largo - 1 - k) as f32 / suave as f32).min(1.0);
            let deseado = t + nota.mover - nota.enderezar * (t - nota.centro);
            cambio[i] = (deseado - t) * (0.5 - 0.5 * (std::f32::consts::PI * borde).cos());
            hay[i] = true;
        }
    }
    a.tono.iter().enumerate().map(|(i, t)| t.map(|t| if hay[i] { t + cambio[i] } else { t })).collect()
}

/// Aplica las correcciones: devuelve el audio con la voz afinada (mismo largo). `sr` es la
/// frecuencia del audio.
pub fn aplicar(audio: &[[f32; 2]], sr: f32, a: &Analisis, notas: &[NotaVoz]) -> Vec<[f32; 2]> {
    let destino = curva_destino(a, notas);
    // Razón de tono (nuevo / original) en cada muestra, desde la curva del análisis.
    let paso_muestras = a.paso_s * sr;
    // El análisis está centrado en la mitad de su ventana.
    let centro = VENTANA as f32 / 2.0 / SR_ANALISIS * sr;
    let razon_en = |pos: f32| -> Option<(f32, f32)> {
        let k = ((pos - centro) / paso_muestras).round();
        if k < 0.0 {
            return None;
        }
        let k = k as usize;
        let (t, d) = (*a.tono.get(k)?, *destino.get(k)?);
        let (t, d) = (t?, d?);
        Some((midi_a_hz(t), 2f32.powf((d - t) / 12.0)))
    };
    let n = audio.len();
    let mut salida = vec![[0.0f32; 2]; n];
    let mut pesos = vec![0.0f32; n];
    let mono: Vec<f32> = audio.iter().map(|f| f[0] + f[1]).collect();
    // Marcas de análisis: en las partes con voz, un período tras otro, cada una en el pico más
    // cercano a donde cae (así los granos quedan alineados a los pulsos de la voz).
    let mut marcas: Vec<(usize, f32, f32)> = Vec::new(); // (posición, período, razón)
    let mut pos = 0.0f32;
    while (pos as usize) < n {
        match razon_en(pos) {
            Some((f0, r)) => {
                let periodo = sr / f0;
                let (a0, b0) = ((pos - periodo * 0.25).max(0.0) as usize, ((pos + periodo * 0.25) as usize).min(n - 1));
                let pico = (a0..=b0).max_by(|&i, &j| mono[i].abs().total_cmp(&mono[j].abs())).unwrap_or(pos as usize);
                marcas.push((pico, periodo, r));
                pos = pico as f32 + periodo;
            }
            None => {
                // Sin voz: grano fijo de 5 ms sin cambio de tono.
                let periodo = 0.005 * sr;
                marcas.push((pos as usize, periodo, 1.0));
                pos += periodo;
            }
        }
    }
    if marcas.is_empty() {
        return audio.to_vec();
    }
    // Síntesis: la próxima marca de salida cae un período nuevo (período / razón) después; se toma
    // el grano de la marca de análisis más cercana a esa posición.
    let mut t_salida = marcas[0].0 as f32;
    let mut j = 0usize;
    while (t_salida as usize) < n {
        while j + 1 < marcas.len() && (marcas[j + 1].0 as f32) <= t_salida {
            j += 1;
        }
        let k = if j + 1 < marcas.len() && (marcas[j + 1].0 as f32 - t_salida) < (t_salida - marcas[j].0 as f32) { j + 1 } else { j };
        let (centro_a, periodo, razon) = marcas[k];
        let mitad = periodo.ceil() as isize;
        let ts = t_salida.round() as isize;
        for o in -mitad..=mitad {
            let (src, dst) = (centro_a as isize + o, ts + o);
            if src < 0 || dst < 0 || src as usize >= n || dst as usize >= n {
                continue;
            }
            let w = 0.5 + 0.5 * (std::f32::consts::PI * o as f32 / (mitad as f32 + 1.0)).cos();
            let s = audio[src as usize];
            let d = &mut salida[dst as usize];
            d[0] += s[0] * w;
            d[1] += s[1] * w;
            pesos[dst as usize] += w;
        }
        t_salida += (periodo / razon).max(16.0);
    }
    // Normalización por la suma de las ventanas (sin huecos ni subidas de volumen).
    for (s, p) in salida.iter_mut().zip(&pesos) {
        if *p > 1e-3 {
            s[0] /= p;
            s[1] /= p;
        }
    }
    salida
}

/// Corrige todas las notas al semitono más cercano (`fuerza` 0..1: cuánto se acercan).
pub fn al_semitono(notas: &mut [NotaVoz], fuerza: f32) {
    for n in notas {
        n.mover = (n.centro.round() - n.centro) * fuerza;
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Voz de prueba: pulsos glotales (diente de sierra suavizado) con dos formantes fijos.
    fn voz(f0: impl Fn(f32) -> f32, segundos: f32, sr: f32) -> Vec<[f32; 2]> {
        let n = (segundos * sr) as usize;
        let mut fase = 0.0f32;
        let (mut y1, mut y2) = (0.0f32, 0.0f32);
        (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                fase = (fase + f0(t) / sr).fract();
                let pulso = (1.0 - fase).powi(3) - 0.25;
                // Resonador simple (formante ~700 Hz).
                let (r, w) = (0.97f32, std::f32::consts::TAU * 700.0 / sr);
                let y = pulso + 2.0 * r * w.cos() * y1 - r * r * y2;
                (y2, y1) = (y1, y);
                let v = y * 0.05;
                [v, v]
            })
            .collect()
    }

    fn mediana(a: &Analisis, desde: f32, hasta: f32) -> f32 {
        let (i, j) = ((desde / a.paso_s) as usize, (hasta / a.paso_s) as usize);
        let mut v: Vec<f32> = a.tono[i..j.min(a.tono.len())].iter().flatten().copied().collect();
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    }

    #[test]
    fn detecta_el_tono_con_precision_de_centesimas() {
        let sr = 48_000.0;
        for f in [110.0, 220.0, 261.63, 440.0, 659.25] {
            let a = analizar(&voz(|_| f, 1.0, sr), sr);
            let m = mediana(&a, 0.2, 0.8);
            let error_cents = (m - hz_a_midi(f)) * 100.0;
            eprintln!("detección {f} Hz: error {error_cents:+.2} centésimas");
            assert!(error_cents.abs() < 3.0, "{f} Hz: {error_cents:.2} centésimas");
        }
    }

    #[test]
    fn separa_notas_distintas() {
        let sr = 48_000.0;
        // Do, mi, sol de 0,4 s cada uno.
        let a = analizar(&voz(|t| [261.63, 329.63, 392.0][((t / 0.4) as usize).min(2)], 1.2, sr), sr);
        let n = notas(&a);
        assert_eq!(n.len(), 3, "{n:?}");
        for (nota, esperado) in n.iter().zip([60.0, 64.0, 67.0]) {
            assert!((nota.centro - esperado).abs() < 0.1, "{} ≠ {esperado}", nota.centro);
        }
    }

    #[test]
    fn mueve_una_nota_dos_semitonos_sin_cambiar_el_largo() {
        let sr = 48_000.0;
        let audio = voz(|_| 220.0, 1.0, sr);
        let a = analizar(&audio, sr);
        let mut n = notas(&a);
        assert_eq!(n.len(), 1);
        n[0].mover = 2.0;
        let salida = aplicar(&audio, sr, &a, &n);
        assert_eq!(salida.len(), audio.len());
        let m = mediana(&analizar(&salida, sr), 0.3, 0.7);
        eprintln!("mover +2: esperado {:.3}, quedó {m:.3} ({:+.1} centésimas)", hz_a_midi(220.0) + 2.0, (m - hz_a_midi(220.0) - 2.0) * 100.0);
        assert!((m - (hz_a_midi(220.0) + 2.0)).abs() < 0.1, "quedó en {m:.2}");
    }

    #[test]
    fn enderezar_quita_la_desafinacion_y_el_vibrato() {
        let sr = 48_000.0;
        // 30 centésimas alta, con vibrato de ±40 centésimas a 5 Hz.
        let base = midi_a_hz(57.3);
        let audio = voz(|t| base * 2f32.powf(0.4 * (std::f32::consts::TAU * 5.0 * t).sin() / 12.0), 1.2, sr);
        let a = analizar(&audio, sr);
        let mut n = notas(&a);
        assert_eq!(n.len(), 1, "{n:?}");
        al_semitono(&mut n, 1.0);
        n[0].enderezar = 1.0;
        let b = analizar(&aplicar(&audio, sr, &a, &n), sr);
        let tramo: Vec<f32> = b.tono[(0.3 / b.paso_s) as usize..(0.9 / b.paso_s) as usize].iter().flatten().copied().collect();
        let max_desvio = tramo.iter().map(|t| (t - 57.0).abs()).fold(0.0f32, f32::max);
        eprintln!("enderezar: vibrato ±40 centésimas y +30 de desafinación → desvío máximo {:.1} centésimas", max_desvio * 100.0);
        assert!(max_desvio < 0.15, "queda un desvío de {:.0} centésimas", max_desvio * 100.0);
    }
}
