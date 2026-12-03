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
//!    Los formantes de una nota se pueden correr aparte (`NotaVoz::formante`): cada grano se lee
//!    del original más rápido o más lento, así el timbre sube o baja sin cambiar el tono.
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
    /// Cuánto se mueve (semitonos).
    pub mover: f32,
    /// Cuánto se corrige la deriva (el tono que se va lento hacia arriba o abajo): 0 nada, 1 recta.
    pub enderezar: f32,
    /// Modulación (vibrato): 1 como se cantó, 0 sin vibrato, 2 el doble.
    pub vibrato: f32,
    /// Transición de entrada (0..1 del largo de la nota): el tono sube o baja de a poco desde
    /// donde estaba (la nota anterior, si está pegada) hasta el tono nuevo.
    pub transicion: f32,
    /// Volumen de la nota (dB).
    pub ganancia: f32,
    /// Formantes (semitonos): positivo, voz más chica o brillante; negativo, más grande u oscura.
    /// El tono no cambia.
    pub formante: f32,
}

impl NotaVoz {
    pub fn nueva(inicio: usize, fin: usize, centro: f32) -> Self {
        Self { inicio, fin, centro, mover: 0.0, enderezar: 0.0, vibrato: 1.0, transicion: 0.0, ganancia: 0.0, formante: 0.0 }
    }

    /// Tono central después de moverla.
    pub fn destino(&self) -> f32 {
        self.centro + self.mover
    }

    /// Si se le cambió algo.
    pub fn corregida(&self) -> bool {
        self.mover.abs() > 1e-4 || self.enderezar > 1e-4 || (self.vibrato - 1.0).abs() > 1e-4 || self.transicion > 1e-4 || self.ganancia.abs() > 0.01 || self.formante.abs() > 0.01
    }
}

/// Ajustes de toda la región.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ajustes {
    /// Volumen de las sibilancias (eses, efes, ches), en dB: negativo las suaviza.
    pub sibilancias: f32,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self { sibilancias: 0.0 }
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
            v.push(NotaVoz::nueva(ini, fin, suma / peso));
        }
        i = i.max(fin);
    }
    v
}

/// Tono deseado en cada tramo del análisis según las correcciones de las notas (`None` = sin
/// voz). Cada nota separa su tono en deriva (media de ±60 ms) y modulación (lo que queda: el
/// vibrato) y los corrige por separado. La corrección entra con la transición de la nota (de a
/// poco desde la nota anterior si está pegada, o desde el tono cantado) y sale suave en 15 ms
/// (salvo que la siga una nota pegada con transición, que arranca desde aquí).
pub fn curva_destino(a: &Analisis, notas: &[NotaVoz]) -> Vec<Option<f32>> {
    let n = a.tono.len();
    let mut destino = a.tono.clone();
    let suave = (0.015 / a.paso_s).ceil().max(1.0) as usize;
    let hueco_max = (0.15 / a.paso_s).ceil() as usize;
    let radio = (0.06 / a.paso_s).ceil() as usize;
    let paso_suave = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    };
    for (ni, nota) in notas.iter().enumerate() {
        let (ini, fin) = (nota.inicio.min(n), nota.fin.min(n));
        if fin <= ini {
            continue;
        }
        let largo = fin - ini;
        let desvio: Vec<Option<f32>> = (ini..fin).map(|i| a.tono[i].map(|t| t - nota.centro)).collect();
        let deriva: Vec<f32> = (0..largo)
            .map(|k| {
                let v: Vec<f32> = desvio[k.saturating_sub(radio)..(k + radio + 1).min(largo)].iter().flatten().copied().collect();
                if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() / v.len() as f32 }
            })
            .collect();
        let previo = ni.checked_sub(1).map(|p| &notas[p]).filter(|p| ini.saturating_sub(p.fin) <= hueco_max);
        let sigue_pegada = notas.get(ni + 1).is_some_and(|s| s.inicio.saturating_sub(fin) <= hueco_max && s.transicion > 0.0);
        let entrada = ((nota.transicion.clamp(0.0, 1.0) * largo as f32) as usize).max(suave).min(largo);
        for (k, i) in (ini..fin).enumerate() {
            let Some(t) = a.tono[i] else { continue };
            let d = desvio[k].unwrap_or(0.0);
            let deseado = nota.destino() + deriva[k] * (1.0 - nota.enderezar) + (d - deriva[k]) * nota.vibrato;
            let mut valor = deseado;
            if k < entrada {
                let desde = if nota.transicion > 0.0 { previo.map_or(t, |p| p.destino()) } else { t };
                valor = desde + (deseado - desde) * paso_suave(k as f32 / entrada as f32);
            }
            if !sigue_pegada {
                let resto = largo - 1 - k;
                if resto < suave {
                    valor = t + (valor - t) * paso_suave(resto as f32 / suave as f32);
                }
            }
            destino[i] = Some(valor);
        }
    }
    destino
}

/// La curva de destino con el dibujo encima (solo donde hay voz).
pub fn con_dibujo(mut destino: Vec<Option<f32>>, tono: &[Option<f32>], dibujo: &[Option<f32>]) -> Vec<Option<f32>> {
    for (k, d) in dibujo.iter().enumerate() {
        if let (Some(d), Some(Some(_))) = (d, tono.get(k))
            && let Some(x) = destino.get_mut(k)
        {
            *x = Some(*d);
        }
    }
    destino
}

/// Tramos del análisis que son sibilancias: sin tono, con muchos cruces por cero (ruido agudo,
/// más de 3000 por segundo) y con algo de volumen.
pub fn sibilantes(audio: &[[f32; 2]], sr: f32, a: &Analisis) -> Vec<bool> {
    let paso = a.paso_s * sr;
    let centro = VENTANA as f32 / 2.0 / SR_ANALISIS * sr;
    (0..a.tono.len())
        .map(|k| {
            if a.tono[k].is_some() {
                return false;
            }
            let c = k as f32 * paso + centro;
            let (i0, i1) = (((c - paso) as isize).max(0) as usize, ((c + paso) as usize).min(audio.len()));
            if i1 <= i0 + 8 {
                return false;
            }
            let mono: Vec<f32> = audio[i0..i1].iter().map(|f| f[0] + f[1]).collect();
            let cruces = mono.windows(2).filter(|w| (w[0] >= 0.0) != (w[1] >= 0.0)).count();
            let rms = (mono.iter().map(|x| x * x).sum::<f32>() / mono.len() as f32).sqrt();
            cruces as f32 / ((i1 - i0) as f32 / sr) > 3000.0 && rms > 0.004
        })
        .collect()
}

/// Aplica las correcciones: devuelve el audio con la voz afinada (mismo largo). `sr` es la
/// frecuencia del audio.
///
/// Solo se vuelve a sintetizar lo que cambia de tono: el resto es el audio original tal cual (con
/// un fundido de 10 ms entre uno y otro), así las partes sin tocar no ganan ningún ruido.
pub fn aplicar(audio: &[[f32; 2]], sr: f32, a: &Analisis, notas: &[NotaVoz], ajustes: &Ajustes) -> Vec<[f32; 2]> {
    aplicar_dibujo(audio, sr, a, notas, ajustes, &[])
}

/// Como [`aplicar`], con el tono dibujado a mano (`dibujo`, uno por tramo del análisis): donde hay
/// un valor y hay voz, manda sobre las notas.
pub fn aplicar_dibujo(audio: &[[f32; 2]], sr: f32, a: &Analisis, notas: &[NotaVoz], ajustes: &Ajustes, dibujo: &[Option<f32>]) -> Vec<[f32; 2]> {
    let destino = con_dibujo(curva_destino(a, notas), &a.tono, dibujo);
    let n = audio.len();
    if n == 0 {
        return Vec::new();
    }
    // Razón de tono (nuevo / original) en cada muestra, desde la curva del análisis.
    let paso_muestras = a.paso_s * sr;
    // El análisis está centrado en la mitad de su ventana.
    let centro = VENTANA as f32 / 2.0 / SR_ANALISIS * sr;
    let cuadro = |pos: f32| -> Option<usize> {
        let k = ((pos - centro) / paso_muestras).round();
        (k >= 0.0).then_some(k as usize)
    };
    let mut salida = aplicar_destino_formantes(audio, sr, a, &destino, &formantes_por_tramo(a, notas));
    // Volumen: el de cada nota y el de las sibilancias, con bordes suaves (10 ms).
    let sib = if ajustes.sibilancias.abs() > 0.01 { sibilantes(audio, sr, a) } else { vec![] };
    if notas.iter().any(|x| x.ganancia.abs() > 0.01) || !sib.is_empty() {
        let mut g_db = vec![0.0f32; a.tono.len()];
        for x in notas {
            for g in g_db.iter_mut().take(x.fin.min(a.tono.len())).skip(x.inicio) {
                *g += x.ganancia;
            }
        }
        for (g, &s) in g_db.iter_mut().zip(&sib) {
            if s {
                *g += ajustes.sibilancias;
            }
        }
        let objetivo = |i: usize| cuadro(i as f32).and_then(|k| g_db.get(k)).copied().unwrap_or(0.0);
        let coef = 1.0 - (-1.0 / (0.004 * sr)).exp();
        let mut g = objetivo(0);
        for (i, s) in salida.iter_mut().enumerate() {
            g += (objetivo(i) - g) * coef;
            let l = 10f32.powf(g / 20.0);
            s[0] *= l;
            s[1] *= l;
        }
    }
    salida
}

/// Formantes (semitonos) en cada tramo del análisis, según las notas. Vacío si ninguna los cambia.
pub fn formantes_por_tramo(a: &Analisis, notas: &[NotaVoz]) -> Vec<f32> {
    if !notas.iter().any(|x| x.formante.abs() > 0.01) {
        return vec![];
    }
    let mut v = vec![0.0f32; a.tono.len()];
    for x in notas {
        for f in v.iter_mut().take(x.fin.min(a.tono.len())).skip(x.inicio) {
            *f = x.formante;
        }
    }
    v
}

/// Lleva el tono de `audio` (analizado en `a`) a `destino` (semitonos MIDI por tramo; `None` deja
/// el tramo como está), con TD-PSOLA y mezcla suave solo donde cambia.
pub fn aplicar_destino(audio: &[[f32; 2]], sr: f32, a: &Analisis, destino: &[Option<f32>]) -> Vec<[f32; 2]> {
    aplicar_destino_formantes(audio, sr, a, destino, &[])
}

/// Como [`aplicar_destino`], y además corre los formantes `formantes` semitonos en cada tramo
/// (vacío: sin cambio).
pub fn aplicar_destino_formantes(audio: &[[f32; 2]], sr: f32, a: &Analisis, destino: &[Option<f32>], formantes: &[f32]) -> Vec<[f32; 2]> {
    let n = audio.len();
    if n == 0 {
        return Vec::new();
    }
    let paso_muestras = a.paso_s * sr;
    let centro = VENTANA as f32 / 2.0 / SR_ANALISIS * sr;
    let cuadro = |pos: f32| -> Option<usize> {
        let k = ((pos - centro) / paso_muestras).round();
        (k >= 0.0).then_some(k as usize)
    };
    let formante = |k: usize| formantes.get(k).copied().unwrap_or(0.0);
    let razon_en = |pos: f32| -> Option<(f32, f32, f32)> {
        let k = cuadro(pos)?;
        let (t, d) = (*a.tono.get(k)?, *destino.get(k)?);
        let (t, d) = (t?, d?);
        Some((midi_a_hz(t), 2f32.powf((d - t) / 12.0), 2f32.powf(formante(k) / 12.0)))
    };
    // Dónde cambia el tono (más de media centésima) o los formantes, ensanchado 10 ms a cada lado.
    let cambia: Vec<bool> = a
        .tono
        .iter()
        .zip(destino)
        .enumerate()
        .map(|(k, (t, d))| matches!((t, d), (Some(t), Some(d)) if (d - t).abs() > 0.005 || formante(k).abs() > 0.01))
        .collect();
    let mut salida = audio.to_vec();
    if cambia.iter().any(|c| *c) {
        let sintesis = psola(audio, sr, &razon_en);
        // Mezcla: 1 donde cambia el tono, 0 donde no (rampas de 10 ms).
        let rampa = 0.010 * sr;
        let mut m = vec![0.0f32; n];
        for (i, v) in m.iter_mut().enumerate() {
            if cuadro(i as f32).and_then(|k| cambia.get(k)).copied().unwrap_or(false) {
                *v = 1.0;
            }
        }
        let paso = 1.0 / rampa;
        for i in 1..n {
            m[i] = m[i].max(m[i - 1] - paso);
        }
        for i in (0..n - 1).rev() {
            m[i] = m[i].max(m[i + 1] - paso);
        }
        for ((s, p), &w) in salida.iter_mut().zip(&sintesis).zip(&m) {
            if w > 0.0 {
                s[0] = s[0] * (1.0 - w) + p[0] * w;
                s[1] = s[1] * (1.0 - w) + p[1] * w;
            }
        }
    }
    salida
}

/// TD-PSOLA: marca los períodos del audio (en los picos positivos de la onda, siempre con la misma
/// polaridad) y los vuelve a sumar separados por el período nuevo. La ventana dura dos veces el
/// período más largo (el original o el nuevo), así al bajar el tono no quedan huecos entre granos.
/// `razon_en` da, en cada posición con voz, la fundamental, la razón de tono y la de formantes: con
/// esta última, el grano se lee del original más rápido (formantes más arriba) o más lento.
fn psola(audio: &[[f32; 2]], sr: f32, razon_en: &dyn Fn(f32) -> Option<(f32, f32, f32)>) -> Vec<[f32; 2]> {
    let n = audio.len();
    let mut salida = vec![[0.0f32; 2]; n];
    let mut pesos = vec![0.0f32; n];
    let mono: Vec<f32> = audio.iter().map(|f| f[0] + f[1]).collect();
    let mut marcas: Vec<(usize, f32, f32, f32)> = Vec::new(); // (posición, período, razón, formantes)
    let mut pos = 0.0f32;
    while (pos as usize) < n {
        match razon_en(pos) {
            Some((f0, r, fm)) => {
                let periodo = sr / f0;
                let (a0, b0) = ((pos - periodo * 0.3).max(0.0) as usize, ((pos + periodo * 0.3) as usize).min(n - 1));
                let pico = (a0..=b0).max_by(|&i, &j| mono[i].total_cmp(&mono[j])).unwrap_or(pos as usize);
                marcas.push((pico, periodo, r, fm));
                pos = (pico as f32 + periodo).max(pos + 1.0);
            }
            None => {
                // Sin voz: grano fijo de 5 ms sin cambio de tono.
                let periodo = 0.005 * sr;
                marcas.push((pos as usize, periodo, 1.0, 1.0));
                pos += periodo;
            }
        }
    }
    if marcas.is_empty() {
        return audio.to_vec();
    }
    let mut t_salida = marcas[0].0 as f32;
    let mut j = 0usize;
    while (t_salida as usize) < n {
        while j + 1 < marcas.len() && (marcas[j + 1].0 as f32) <= t_salida {
            j += 1;
        }
        let k = if j + 1 < marcas.len() && (marcas[j + 1].0 as f32 - t_salida) < (t_salida - marcas[j].0 as f32) { j + 1 } else { j };
        let (centro_a, periodo, razon, fm) = marcas[k];
        let nuevo = (periodo / razon).max(16.0);
        let mitad = periodo.max(nuevo).ceil() as isize;
        let ts = t_salida.round() as isize;
        for o in -mitad..=mitad {
            let dst = ts + o;
            // Con formantes corridos se lee el grano a otra velocidad (interpolando).
            let src = centro_a as f32 + o as f32 * fm;
            if src < 0.0 || dst < 0 || src as usize + 1 >= n || dst as usize >= n {
                continue;
            }
            let w = 0.5 + 0.5 * (std::f32::consts::PI * o as f32 / (mitad as f32 + 1.0)).cos();
            let (i0, fr) = (src as usize, src.fract());
            let (x0, x1) = (audio[i0], audio[i0 + 1]);
            let s = [x0[0] + (x1[0] - x0[0]) * fr, x0[1] + (x1[1] - x0[1]) * fr];
            let d = &mut salida[dst as usize];
            d[0] += s[0] * w;
            d[1] += s[1] * w;
            pesos[dst as usize] += w;
        }
        t_salida += nuevo;
    }
    // Normalización por la suma de las ventanas (sin huecos ni subidas de volumen). Donde casi no
    // hay granos no se divide por un número chico (eso subía el ruido).
    for (s, p) in salida.iter_mut().zip(&pesos) {
        let p = p.max(0.5);
        s[0] /= p;
        s[1] /= p;
    }
    salida
}

/// Escalas para la corrección automática: notas de la escala desde la tónica (0 = cromática).
pub const ESCALAS: [(&str, &[u8]); 7] = [
    ("Cromática", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
    ("Mayor", &[0, 2, 4, 5, 7, 9, 11]),
    ("Menor", &[0, 2, 3, 5, 7, 8, 10]),
    ("Menor armónica", &[0, 2, 3, 5, 7, 8, 11]),
    ("Pentatónica mayor", &[0, 2, 4, 7, 9]),
    ("Pentatónica menor", &[0, 3, 5, 7, 10]),
    ("Blues", &[0, 3, 5, 6, 7, 10]),
];

/// La nota de la escala (tónica `tonica` 0 = do, escala `escala` de [`ESCALAS`]) más cercana a `m`.
pub fn a_la_escala(m: f32, tonica: usize, escala: usize) -> f32 {
    let clases: Vec<u8> = ESCALAS[escala.min(ESCALAS.len() - 1)].1.iter().map(|&k| ((k as usize + tonica) % 12) as u8).collect();
    a_las_clases(m, &clases)
}

/// La nota más cercana a `m` cuya clase (0 = do … 11 = si) está en `clases`, por ejemplo las notas
/// de un acorde. Sin clases, el semitono más cercano.
pub fn a_las_clases(m: f32, clases: &[u8]) -> f32 {
    let base = m.floor() as i32;
    (base - 7..=base + 7)
        .filter(|k| clases.contains(&(k.rem_euclid(12) as u8)))
        .map(|k| k as f32)
        .min_by(|a, b| (a - m).abs().total_cmp(&(b - m).abs()))
        .unwrap_or(m.round())
}

/// Corrige todas las notas al semitono más cercano (`fuerza` 0..1: cuánto se acercan).
pub fn al_semitono(notas: &mut [NotaVoz], fuerza: f32) {
    for n in notas {
        n.mover = (n.centro.round() - n.centro) * fuerza;
    }
}

/// Tono central de un tramo del análisis (media ponderada por la energía), si tiene voz.
pub fn centro_de(a: &Analisis, inicio: usize, fin: usize) -> Option<f32> {
    let (mut suma, mut peso) = (0.0f32, 0.0f32);
    for i in inicio..fin.min(a.tono.len()) {
        if let Some(t) = a.tono[i] {
            let p = a.energia.get(i).copied().unwrap_or(1.0).max(1e-6);
            suma += t * p;
            peso += p;
        }
    }
    (peso > 0.0).then(|| suma / peso)
}

/// Corta la nota `i` en dos en el tramo `en` del análisis; cada mitad con su tono central y con lo
/// que se le había cambiado. Devuelve si cortó.
pub fn cortar(a: &Analisis, notas: &mut Vec<NotaVoz>, i: usize, en: usize) -> bool {
    let Some(n) = notas.get(i).cloned() else { return false };
    let minimo = (0.02 / a.paso_s).ceil() as usize;
    if en < n.inicio + minimo || en + minimo > n.fin {
        return false;
    }
    let mut primera = NotaVoz { fin: en, ..n.clone() };
    let mut segunda = NotaVoz { inicio: en, ..n };
    primera.centro = centro_de(a, primera.inicio, primera.fin).unwrap_or(primera.centro);
    segunda.centro = centro_de(a, segunda.inicio, segunda.fin).unwrap_or(segunda.centro);
    notas[i] = primera;
    notas.insert(i + 1, segunda);
    true
}

/// Une la nota `i` con la siguiente: una sola nota de punta a punta, con el tono central de las dos y
/// lo cambiado de la primera. Devuelve si unió.
pub fn unir(a: &Analisis, notas: &mut Vec<NotaVoz>, i: usize) -> bool {
    if i + 1 >= notas.len() {
        return false;
    }
    let segunda = notas.remove(i + 1);
    let n = &mut notas[i];
    n.fin = segunda.fin;
    n.centro = centro_de(a, n.inicio, n.fin).unwrap_or(n.centro);
    true
}

/// Lo que se cambió de una nota en el tiempo, en tramos del análisis: cuánto se corre y cuánto se
/// alarga (negativo: se acorta).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TiempoNota {
    pub correr: i32,
    pub alargar: i32,
}

impl TiempoNota {
    pub fn cambiado(&self) -> bool {
        self.correr != 0 || self.alargar != 0
    }
}

/// Marcas (frame del audio → frame donde queda) para correr y alargar notas; las que no cambian
/// quedan en su lugar salvo que una anterior las empuje. Vacío si no se cambió ninguna en el tiempo.
pub fn marcas_tiempo(a: &Analisis, notas: &[NotaVoz], tiempos: &[TiempoNota], sr: f32) -> Vec<(usize, usize)> {
    if !tiempos.iter().any(|t| t.cambiado()) {
        return vec![];
    }
    let f = |tramos: i64| (tramos as f64 * a.paso_s as f64 * sr as f64).round() as i64;
    let separacion = (sr * 0.01) as i64;
    let mut v = vec![];
    let mut ultimo = -separacion;
    for (n, t) in notas.iter().zip(tiempos.iter().chain(std::iter::repeat(&TiempoNota::default()))) {
        let (a0, a1) = (f(n.inicio as i64), f(n.fin as i64));
        let largo = (a1 - a0 + f(t.alargar as i64)).max(separacion);
        let b0 = (a0 + f(t.correr as i64)).max(ultimo + separacion).max(0);
        let b1 = b0 + largo;
        if a0 > 0 {
            v.push((a0 as usize, b0 as usize));
        }
        v.push((a1 as usize, b1 as usize));
        ultimo = b1;
    }
    v
}

/// Afina (tono por nota) y después corre y alarga las notas en el tiempo, sin cambiar el timbre.
pub fn aplicar_con_tiempo(audio: &[[f32; 2]], sr: f32, a: &Analisis, notas: &[NotaVoz], tiempos: &[TiempoNota]) -> Vec<[f32; 2]> {
    let afinado = if notas.iter().any(|n| n.corregida()) { aplicar(audio, sr, a, notas, &Ajustes::default()) } else { audio.to_vec() };
    let marcas = marcas_tiempo(a, notas, tiempos, sr);
    if marcas.is_empty() { afinado } else { crate::estirar_por_tramos(&afinado, &marcas, sr) }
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
        let salida = aplicar(&audio, sr, &a, &n, &Ajustes::default());
        assert_eq!(salida.len(), audio.len());
        let m = mediana(&analizar(&salida, sr), 0.3, 0.7);
        eprintln!("mover +2: esperado {:.3}, quedó {m:.3} ({:+.1} centésimas)", hz_a_midi(220.0) + 2.0, (m - hz_a_midi(220.0) - 2.0) * 100.0);
        assert!((m - (hz_a_midi(220.0) + 2.0)).abs() < 0.1, "quedó en {m:.2}");
    }

    /// Sin correcciones el audio sale idéntico (las partes sin tocar no se resintetizan).
    #[test]
    fn sin_cambios_queda_igual() {
        let sr = 48_000.0;
        let audio = voz(|t| 220.0 * (1.0 + 0.01 * (t * 30.0).sin()), 0.8, sr);
        let a = analizar(&audio, sr);
        let n = notas(&a);
        assert_eq!(aplicar(&audio, sr, &a, &n, &Ajustes::default()), audio);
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
        n[0].vibrato = 0.0;
        let b = analizar(&aplicar(&audio, sr, &a, &n, &Ajustes::default()), sr);
        let tramo: Vec<f32> = b.tono[(0.3 / b.paso_s) as usize..(0.9 / b.paso_s) as usize].iter().flatten().copied().collect();
        let max_desvio = tramo.iter().map(|t| (t - 57.0).abs()).fold(0.0f32, f32::max);
        eprintln!("enderezar: vibrato ±40 centésimas y +30 de desafinación → desvío máximo {:.1} centésimas", max_desvio * 100.0);
        assert!(max_desvio < 0.15, "queda un desvío de {:.0} centésimas", max_desvio * 100.0);
    }

    /// Centro de gravedad del espectro (Hz) entre 150 Hz y 4 kHz, en un tramo del audio.
    fn centroide(audio: &[[f32; 2]], sr: f32, desde: f32) -> f32 {
        let n = 8192;
        let i0 = (desde * sr) as usize;
        let mut buf: Vec<Complex<f32>> = (0..n)
            .map(|k| {
                let w = 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / n as f32).cos();
                Complex::new(audio[i0 + k][0] * w, 0.0)
            })
            .collect();
        FftPlanner::new().plan_fft_forward(n).process(&mut buf);
        let hz = |b: usize| b as f32 * sr / n as f32;
        let (mut suma, mut peso) = (0.0f32, 0.0f32);
        for (b, c) in buf.iter().enumerate().take(n / 2).filter(|(b, _)| (150.0..4000.0).contains(&hz(*b))) {
            suma += hz(b) * c.norm();
            peso += c.norm();
        }
        suma / peso
    }

    #[test]
    fn corre_los_formantes_sin_cambiar_el_tono() {
        let sr = 48_000.0;
        let audio = voz(|_| 220.0, 1.0, sr);
        let a = analizar(&audio, sr);
        let mut n = notas(&a);
        assert_eq!(n.len(), 1);
        let antes = centroide(&audio, sr, 0.3);
        for (semitonos, sube) in [(4.0, true), (-4.0, false)] {
            n[0].formante = semitonos;
            let salida = aplicar(&audio, sr, &a, &n, &Ajustes::default());
            let despues = centroide(&salida, sr, 0.3);
            let m = mediana(&analizar(&salida, sr), 0.3, 0.7);
            eprintln!("formantes {semitonos:+}: centro del espectro {antes:.0} → {despues:.0} Hz, tono {:+.1} centésimas", (m - hz_a_midi(220.0)) * 100.0);
            assert!((m - hz_a_midi(220.0)).abs() < 0.1, "el tono se movió a {m:.2}");
            if sube {
                assert!(despues > antes * 1.1, "{antes} → {despues}");
            } else {
                assert!(despues < antes / 1.1, "{antes} → {despues}");
            }
        }
    }

    #[test]
    fn lleva_a_la_nota_del_acorde_mas_cercana() {
        // La menor (la, do, mi): un re# desafinado (63,4) va a mi (64); un si (71) va a do (72) o la (69)…
        let la_menor = [9u8, 0, 4];
        assert_eq!(a_las_clases(63.4, &la_menor), 64.0);
        assert_eq!(a_las_clases(70.4, &la_menor), 69.0);
        assert_eq!(a_las_clases(71.2, &la_menor), 72.0);
        // Igual que antes con las escalas: do mayor lleva fa# (66,2) a sol.
        assert_eq!(a_la_escala(66.6, 0, 1), 67.0);
        assert_eq!(a_las_clases(61.3, &[]), 61.0);
    }

    #[test]
    fn cortar_y_unir_una_nota() {
        let a = Analisis { paso_s: 0.005, tono: (0..200).map(|i| Some(if i < 100 { 60.0 } else { 62.0 })).collect(), energia: vec![1.0; 200] };
        let mut notas = vec![NotaVoz::nueva(0, 200, 61.0)];
        notas[0].mover = 1.0;
        assert!(cortar(&a, &mut notas, 0, 100));
        assert_eq!(notas.len(), 2);
        assert_eq!((notas[0].fin, notas[1].inicio), (100, 100));
        assert!((notas[0].centro - 60.0).abs() < 1e-4 && (notas[1].centro - 62.0).abs() < 1e-4);
        assert_eq!(notas[1].mover, 1.0, "las dos mitades conservan lo cambiado");
        assert!(unir(&a, &mut notas, 0));
        assert_eq!((notas.len(), notas[0].inicio, notas[0].fin), (1, 0, 200));
        assert!((notas[0].centro - 61.0).abs() < 1e-4);
    }

    #[test]
    fn correr_y_alargar_una_nota_en_el_tiempo() {
        let sr = 16_000.0;
        let a = Analisis { paso_s: 0.005, tono: vec![Some(60.0); 400], energia: vec![1.0; 400] };
        // Dos notas: 0–100 y 200–300 tramos (0–8000 y 16 000–24 000 frames).
        let notas = vec![NotaVoz::nueva(0, 100, 60.0), NotaVoz::nueva(200, 300, 60.0)];
        let sin = vec![TiempoNota::default(); 2];
        assert!(marcas_tiempo(&a, &notas, &sin, sr).is_empty());
        // La segunda se corre 20 tramos (1600 frames) y se alarga 50 (4000 frames).
        let t = vec![TiempoNota::default(), TiempoNota { correr: 20, alargar: 50 }];
        let m = marcas_tiempo(&a, &notas, &t, sr);
        assert_eq!(m, vec![(8_000, 8_000), (16_000, 17_600), (24_000, 29_600)]);
    }
}

