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
    corregir_octavas(&mut a.tono);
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
    // Saltos falsos que quedan (subidas o bajadas de golpe que vuelven, sobre todo cuando la voz se
    // apaga al final de una frase): un valor lejos de la mediana de lo de antes y de lo de después
    // (40 ms de cada lado) se repara con lo de alrededor; al principio o al final de una frase, donde
    // hay un solo lado, se quita. Con un tono falso los granos salen del tamaño equivocado y se oye
    // un golpe de ruido.
    for _ in 0..2 {
        let original = a.tono.clone();
        let mediana = |v: &mut Vec<f32>| {
            v.sort_by(f32::total_cmp);
            v[v.len() / 2]
        };
        for i in 0..n {
            let Some(v) = original[i] else { continue };
            let mut izq: Vec<f32> = original[i.saturating_sub(8)..i].iter().flatten().copied().collect();
            let mut der: Vec<f32> = original[(i + 1).min(n)..(i + 9).min(n)].iter().flatten().copied().collect();
            let (l, r) = ((izq.len() >= 3).then(|| mediana(&mut izq)), (der.len() >= 3).then(|| mediana(&mut der)));
            a.tono[i] = match (l, r) {
                (Some(l), Some(r)) if (v - l).abs() > 2.0 && (v - r).abs() > 2.0 => ((l - r).abs() < 2.0).then_some((l + r) / 2.0),
                (Some(l), None) if (v - l).abs() > 3.0 => None,
                (None, Some(r)) if (v - r).abs() > 3.0 => None,
                _ => Some(v),
            };
        }
    }
    for i in 0..n {
        let antes = i == 0 || a.tono[i - 1].is_none();
        let despues = i + 1 >= n || a.tono[i + 1].is_none();
        if antes && despues {
            a.tono[i] = None;
        }
    }
    // Huecos cortos dentro de una nota sostenida (hasta 15 ms, la voz igual de fuerte, el mismo tono
    // a los dos lados): el análisis a veces pierde el tono un instante. Sin tono ahí, la síntesis
    // volvía al tono original por unos milisegundos en medio de la nota editada y se oía un
    // «punto». Se completan uniendo los dos lados. Una consonante o un corte de verdad baja la
    // energía y queda como está.
    let mut i = 1;
    while i < n {
        if a.tono[i].is_some() || a.tono[i - 1].is_none() {
            i += 1;
            continue;
        }
        let ini = i;
        while i < n && a.tono[i].is_none() {
            i += 1;
        }
        if i >= n || i - ini > 3 {
            continue;
        }
        let (Some(l), Some(r)) = (a.tono[ini - 1], a.tono[i]) else { continue };
        let lados = a.energia[ini - 1].min(a.energia[i]);
        let hueco = a.energia[ini..i].iter().cloned().fold(f32::MAX, f32::min);
        if (l - r).abs() < 1.0 && hueco > lados * 0.8 {
            let largo = (i - ini + 1) as f32;
            for (j, t) in a.tono[ini..i].iter_mut().enumerate() {
                *t = Some(l + (r - l) * (j + 1) as f32 / largo);
            }
        }
    }
}

/// Saltos de octava del análisis (lee el segundo armónico y queda una octava arriba, o abajo, por
/// decenas de tramos, muchas veces hasta el final de la frase). Para cada frase se elige, tramo por
/// tramo, la octava (la leída, una arriba o una abajo, u octava y quinta) que hace la línea más continua: cambiar de
/// octava cuesta un poco por tramo y saltar cuesta lo que se salta. Un salto de octava cantado y
/// sostenido (más de ~0,4 s) se respeta; uno corto que vuelve, o que termina la frase, se baja.
fn corregir_octavas(tono: &mut [Option<f32>]) {
    const CAMBIO: f32 = 0.25;
    let n = tono.len();
    let mut i = 0;
    while i < n {
        if tono[i].is_none() {
            i += 1;
            continue;
        }
        // Frase: tramos con voz, con huecos de hasta 100 ms.
        let ini = i;
        let mut fin = i;
        let mut hueco = 0;
        let mut k = i;
        while k < n && hueco <= 20 {
            if tono[k].is_some() {
                fin = k;
                hueco = 0;
            } else {
                hueco += 1;
            }
            k += 1;
        }
        let idx: Vec<usize> = (ini..=fin).filter(|&k| tono[k].is_some()).collect();
        if idx.len() >= 3 {
            // Programación dinámica sobre las tres octavas posibles de cada tramo.
            // También ±19 (octava y quinta: cuando lee el tercer armónico).
            let opciones = [0.0f32, -12.0, 12.0, -19.0, 19.0];
            let mut costo = vec![[0.0f32; 5]; idx.len()];
            let mut desde = vec![[0usize; 5]; idx.len()];
            for (o, c) in opciones.iter().zip(costo[0].iter_mut()) {
                *c = if *o == 0.0 { 0.0 } else { CAMBIO };
            }
            for p in 1..idx.len() {
                let (va, vb) = (tono[idx[p - 1]].unwrap(), tono[idx[p]].unwrap());
                let lejos = (idx[p] - idx[p - 1]) > 1;
                for (b, ob) in opciones.iter().enumerate() {
                    let (mut mejor, mut de) = (f32::MAX, 0);
                    for (a, oa) in opciones.iter().enumerate() {
                        let salto = ((vb + ob) - (va + oa)).abs();
                        let c = costo[p - 1][a] + if lejos { salto * 0.5 } else { salto };
                        if c < mejor {
                            (mejor, de) = (c, a);
                        }
                    }
                    costo[p][b] = mejor + if *ob == 0.0 { 0.0 } else { CAMBIO };
                    desde[p][b] = de;
                }
            }
            let mut b = (0..opciones.len()).min_by(|&x, &y| costo[idx.len() - 1][x].total_cmp(&costo[idx.len() - 1][y])).unwrap_or(0);
            for p in (0..idx.len()).rev() {
                if let Some(t) = tono[idx[p]].as_mut() {
                    *t += opciones[b];
                }
                b = desde[p][b];
            }
        }
        i = fin + 1;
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
    let a_tono_hay = |k: usize| a.tono.get(k).is_some_and(|t| t.is_some());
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
        // Dos notas están «unidas» solo si la voz sigue sin cortarse entre ellas (cerca y con voz en
        // todo el hueco). Con un corte (una consonante, una respiración), cada una va por su lado:
        // arrastrar la corrección de una a la otra hacía un pico al empezar la siguiente.
        let unidas = |a: &NotaVoz, b: &NotaVoz| {
            let (x, y) = (a.fin.min(n), b.inicio.min(n));
            y.saturating_sub(x) <= hueco_max && (x..y).all(|k| a_tono_hay(k))
        };
        let previo = ni.checked_sub(1).map(|p| &notas[p]).filter(|p| unidas(p, nota));
        let sigue_pegada = notas.get(ni + 1).is_some_and(|s| unidas(nota, s) && s.transicion > 0.0);
        // Si después de la nota sigue la voz sin corte, la nota vuelve a su tono de a poco (50 ms);
        // si termina la frase, se queda con el tono nuevo hasta el final (volver de golpe en los
        // últimos milisegundos sonaba como un gorgoteo).
        // Con otra nota pegada después (o casi), no se vuelve al original: el paso entre las dos lo
        // hacen la entrada de la siguiente y el relleno del hueco (abajo). Volver y subir otra vez
        // entre dos notas movidas era el «agua» al final de cada edición.
        let pegada_sig = notas.get(ni + 1).is_some_and(|s| unidas(nota, s));
        let sigue_voz = !pegada_sig && a.tono.get(fin).is_some_and(|t| t.is_some());
        let salida = ((0.05 / a.paso_s).ceil() as usize).max(suave).min(largo);
        // Entrada: con transición, lo pedido; si viene de otra nota unida corrida distinto, 40 ms
        // (más rápido se oye un pico); si antes hay voz suelta, 15 ms; después de un silencio, nada
        // (arranca directo en su tono: no hay nada que unir).
        let antes_voz = ini > 0 && a_tono_hay(ini - 1);
        let base = if previo.is_some_and(|p| (p.mover - nota.mover).abs() > 0.05) {
            ((0.04 / a.paso_s).ceil() as usize).max(suave)
        } else if antes_voz || previo.is_some() {
            suave
        } else {
            0
        };
        let entrada = ((nota.transicion.clamp(0.0, 1.0) * largo as f32) as usize).max(base).min(largo);
        for (k, i) in (ini..fin).enumerate() {
            let Some(t) = a.tono[i] else { continue };
            let d = desvio[k].unwrap_or(0.0);
            let deseado = nota.destino() + deriva[k] * (1.0 - nota.enderezar) + (d - deriva[k]) * nota.vibrato;
            let mut valor = deseado;
            if k < entrada {
                // Sin transición, desde lo que estaba corrida la nota anterior pegada (si estaban
                // corridas igual, no hay salto ni pozo); si no hay anterior, desde lo cantado.
                let desde = if nota.transicion > 0.0 { previo.map_or(t, |p| p.destino()) } else { t + previo.map_or(0.0, |p| p.mover) };
                valor = desde + (deseado - desde) * paso_suave(k as f32 / entrada as f32);
            }
            if !sigue_pegada && sigue_voz {
                let resto = largo - 1 - k;
                if resto < salida {
                    valor = t + (valor - t) * paso_suave(resto as f32 / salida as f32);
                }
            }
            destino[i] = Some(valor);
        }
    }
    // Huecos con voz entre dos notas pegadas: la corrección pasa de una a la otra en línea recta
    // (si no, el tono volvía al original en el medio).
    for par in notas.windows(2) {
        let (x, y) = (&par[0], &par[1]);
        let (a0, b0) = (x.fin.min(n), y.inicio.min(n));
        if b0 <= a0 || b0 - a0 > hueco_max || a0 == 0 || !(a0..b0).all(|k| a.tono[k].is_some()) {
            continue;
        }
        let delta = |i: usize| match (destino.get(i).copied().flatten(), a.tono.get(i).copied().flatten()) {
            (Some(d), Some(t)) => Some(d - t),
            _ => None,
        };
        // Nunca más de 3 semitonos lejos de lo que se movió cada nota (un valor raro en el borde
        // tiraba la curva hasta el fondo).
        let (da, db) = (delta(a0 - 1).unwrap_or(x.mover).clamp(x.mover - 3.0, x.mover + 3.0), delta(b0).unwrap_or(y.mover).clamp(y.mover - 3.0, y.mover + 3.0));
        for i in a0..b0 {
            if let Some(t) = a.tono[i] {
                let f = (i - a0 + 1) as f32 / (b0 - a0 + 1) as f32;
                destino[i] = Some(t + da + (db - da) * f);
            }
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
    let mut salida = aplicar_destino_mezcla(audio, sr, a, &destino, &formantes_por_tramo(a, notas), &absoluto_por_tramo(a, notas, dibujo));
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

/// Cuánto manda el tono pedido «tal cual» en cada tramo (0..1): 1 donde se endereza, se quita
/// vibrato, hay transición o se dibujó a mano (ahí el tono que sale tiene que ser exactamente la
/// curva pedida); 0 donde solo se corre la nota (ahí se respeta el período real de la voz, que no
/// tiene el ruido del análisis, y el cambio es fluido).
pub fn absoluto_por_tramo(a: &Analisis, notas: &[NotaVoz], dibujo: &[Option<f32>]) -> Vec<f32> {
    let mut v = vec![0.0f32; a.tono.len()];
    for x in notas {
        let peso = x.enderezar.max((1.0 - x.vibrato).abs()).clamp(0.0, 1.0);
        let largo = x.fin.saturating_sub(x.inicio);
        let entrada = if x.transicion > 0.0 { (x.transicion.clamp(0.0, 1.0) * largo as f32) as usize } else { 0 };
        for (k, f) in v.iter_mut().enumerate().take(x.fin.min(a.tono.len())).skip(x.inicio) {
            *f = if k - x.inicio < entrada { 1.0 } else { peso };
        }
    }
    for (f, d) in v.iter_mut().zip(dibujo) {
        if d.is_some() {
            *f = 1.0;
        }
    }
    v
}

/// Lleva el tono de `audio` (analizado en `a`) a `destino` (semitonos MIDI por tramo; `None` deja
/// el tramo como está), con TD-PSOLA y mezcla suave solo donde cambia.
pub fn aplicar_destino(audio: &[[f32; 2]], sr: f32, a: &Analisis, destino: &[Option<f32>]) -> Vec<[f32; 2]> {
    aplicar_destino_mezcla(audio, sr, a, destino, &[], &vec![1.0; a.tono.len()])
}

/// Como [`aplicar_destino`], y además corre los formantes `formantes` semitonos en cada tramo
/// (vacío: sin cambio).
pub fn aplicar_destino_formantes(audio: &[[f32; 2]], sr: f32, a: &Analisis, destino: &[Option<f32>], formantes: &[f32]) -> Vec<[f32; 2]> {
    aplicar_destino_mezcla(audio, sr, a, destino, formantes, &vec![1.0; a.tono.len()])
}

/// Como [`aplicar_destino_formantes`], con `absoluto` por tramo (ver [`absoluto_por_tramo`]; vacío:
/// todo relativo, solo correr).
pub fn aplicar_destino_mezcla(audio: &[[f32; 2]], sr: f32, a: &Analisis, destino: &[Option<f32>], formantes: &[f32], absoluto: &[f32]) -> Vec<[f32; 2]> {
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
    let abs_en = |pos: f32| -> f32 {
        let k = (((pos - centro) / paso_muestras).max(0.0)).round() as usize;
        absoluto.get(k).copied().unwrap_or(0.0)
    };
    // Tono, destino y formantes entre dos tramos del análisis, interpolados: con el valor del tramo
    // más cercano, la razón cambiaba de a saltos de 5 ms y la voz «temblaba» al moverse.
    let razon_en = |pos: f32| -> Option<(f32, f32, f32)> {
        let f = ((pos - centro) / paso_muestras).max(0.0);
        let k = f as usize;
        let fr = f - k as f32;
        let valores = |k: usize| -> Option<(f32, f32, f32)> {
            let (t, d) = (a.tono.get(k).copied().flatten()?, destino.get(k).copied().flatten()?);
            Some((t, d, formante(k)))
        };
        let (t, d, fm) = match (valores(k), valores(k + 1)) {
            (Some(x), Some(y)) => (x.0 + (y.0 - x.0) * fr, x.1 + (y.1 - x.1) * fr, x.2 + (y.2 - x.2) * fr),
            (Some(x), None) if fr < 0.5 => x,
            (None, Some(y)) if fr >= 0.5 => y,
            _ => return None,
        };
        Some((midi_a_hz(t), 2f32.powf((d - t) / 12.0), 2f32.powf(fm / 12.0)))
    };
    // Dónde cambia el tono (más de media centésima) o los formantes, ensanchado 10 ms a cada lado.
    let cambia: Vec<bool> = a
        .tono
        .iter()
        .zip(destino)
        .enumerate()
        .map(|(k, (t, d))| matches!((t, d), (Some(t), Some(d)) if (d - t).abs() > 0.005 || formante(k).abs() > 0.01))
        .collect();
    // Se sintetiza la frase entera donde algo cambia (de silencio a silencio, más 20 ms): así el
    // paso entre lo sintetizado y lo original cae donde no hay voz. Mezclarlos en medio de la voz,
    // con la fase de cada uno, sonaba «aguado» al final de cada nota editada.
    let cambia = {
        let mut v = cambia;
        let margen = (0.02 / a.paso_s).ceil() as usize;
        let n_t = v.len();
        let mut k = 0;
        while k < n_t {
            if !v[k] {
                k += 1;
                continue;
            }
            let (mut i, mut j) = (k, k);
            while i > 0 && a.tono[i - 1].is_some() {
                i -= 1;
            }
            while j + 1 < n_t && (v[j + 1] || a.tono[j + 1].is_some()) {
                j += 1;
            }
            for x in v.iter_mut().take((j + margen + 1).min(n_t)).skip(i.saturating_sub(margen)) {
                *x = true;
            }
            k = j + margen + 1;
        }
        v
    };
    let mut salida = audio.to_vec();
    if cambia.iter().any(|c| *c) {
        let sintesis = psola(audio, sr, &razon_en, &abs_en);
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
fn psola(audio: &[[f32; 2]], sr: f32, razon_en: &dyn Fn(f32) -> Option<(f32, f32, f32)>, abs_en: &dyn Fn(f32) -> f32) -> Vec<[f32; 2]> {
    let n = audio.len();
    let mut salida = vec![[0.0f32; 2]; n];
    let mut pesos = vec![0.0f32; n];
    // Las marcas se buscan en la voz filtrada (pasa bajos de ~900 Hz, dos polos, ida y vuelta para no
    // correr la fase): con el ruido, la respiración y la reverberación de una toma real, el pico más
    // alto de la onda cruda salta de un lugar a otro del período y eso suena «aguado».
    let mono: Vec<f32> = {
        let x: Vec<f32> = audio.iter().map(|f| f[0] + f[1]).collect();
        let c = 1.0 - (-std::f32::consts::TAU * 900.0 / sr).exp();
        let mut y = x.clone();
        for _ in 0..2 {
            let mut v = 0.0f32;
            for s in y.iter_mut() {
                v += (*s - v) * c;
                *s = v;
            }
            let mut v = 0.0f32;
            for s in y.iter_mut().rev() {
                v += (*s - v) * c;
                *s = v;
            }
        }
        y
    };
    // Marcas de análisis: (posición con decimales, período nominal, razón, formantes, con voz).
    let mut marcas: Vec<(f32, f32, f32, f32, bool)> = Vec::new();
    let mut pos = 0.0f32;
    while (pos as usize) < n {
        match razon_en(pos) {
            Some((f0, r, fm)) => {
                let periodo = sr / f0;
                let (a0, b0) = ((pos - periodo * 0.3).max(0.0) as usize, ((pos + periodo * 0.3) as usize).min(n - 1));
                let pico = (a0..=b0).max_by(|&i, &j| mono[i].total_cmp(&mono[j])).unwrap_or(pos as usize);
                // El pico con decimales (parábola por los tres puntos): las marcas en muestras
                // enteras temblaban media muestra de un período al otro.
                let fino = if pico > 0 && pico + 1 < n {
                    let (y0, y1, y2) = (mono[pico - 1], mono[pico], mono[pico + 1]);
                    let den = y0 - 2.0 * y1 + y2;
                    if den.abs() > 1e-12 { pico as f32 + (0.5 * (y0 - y2) / den).clamp(-0.5, 0.5) } else { pico as f32 }
                } else {
                    pico as f32
                };
                // Tono, razón y formantes en el lugar exacto de la marca (interpolados).
                let (f0, r, fm) = razon_en(fino).unwrap_or((f0, r, fm));
                marcas.push((fino, sr / f0, r, fm, true));
                pos = (fino + periodo).max(pos + 1.0);
            }
            None => {
                // Sin voz: grano fijo de 5 ms sin cambio de tono, sobre una grilla fija de 5 ms (la
                // misma del análisis): así la frase siguiente empieza con las mismas marcas se
                // calcule la región entera o solo esa frase.
                let periodo = 0.005 * sr;
                // Solo en un silencio de verdad (30 ms o más, donde puede empezar una frase): en los
                // huecos cortos dentro de la voz, las marcas siguen su cadena.
                let silencio = (1..=6).all(|k| razon_en(pos + k as f32 * periodo).is_none());
                let en_grilla = (pos / periodo).ceil() * periodo;
                let p = if !silencio || en_grilla - pos < 0.5 { pos } else { en_grilla };
                marcas.push((p, periodo, 1.0, 1.0, false));
                pos = p + periodo;
            }
        }
    }
    if marcas.is_empty() {
        return audio.to_vec();
    }
    // Período real de cada marca: la distancia a sus vecinas (si también tienen voz). Separar los
    // granos nuevos por el período del análisis en lugar del real hacía saltar el tono un poco en
    // cada período.
    let periodos: Vec<f32> = (0..marcas.len())
        .map(|k| {
            let (c, nominal, .., voz) = marcas[k];
            if !voz {
                return nominal;
            }
            // La distancia a la marca siguiente (o, en la última, a la anterior): con la razón en 1,
            // cada grano cae justo donde estaba y lo que no se tocó sale idéntico al original.
            let antes = k.checked_sub(1).map(|j| marcas[j]).filter(|m| m.4).map(|m| c - m.0);
            let despues = marcas.get(k + 1).filter(|m| m.4).map(|m| m.0 - c);
            let real = despues.or(antes).unwrap_or(nominal);
            real.clamp(nominal * 0.7, nominal * 1.4)
        })
        .collect();
    // Dónde empieza y termina el tramo con voz de cada marca (medio período antes de la primera y
    // después de la última): un grano con voz no lee el original fuera de ese tramo. Si no, al final
    // de una frase el grano copiaba el comienzo de la consonante que sigue (ruido) adelantado dentro
    // de la voz, y se oía un pico.
    let mut limites = vec![(f32::MIN, f32::MAX); marcas.len()];
    let mut k = 0;
    while k < marcas.len() {
        if !marcas[k].4 {
            k += 1;
            continue;
        }
        let ini = k;
        while k + 1 < marcas.len() && marcas[k + 1].4 {
            k += 1;
        }
        let (desde, hasta) = (marcas[ini].0 - periodos[ini] * 0.5, marcas[k].0 + periodos[k] * 0.5);
        for l in limites.iter_mut().take(k + 1).skip(ini) {
            *l = (desde, hasta);
        }
        k += 1;
    }
    let mut t_salida = marcas[0].0;
    let mut j = 0usize;
    let leer = |src: f32| -> Option<[f32; 2]> {
        if src < 0.0 || src as usize + 1 >= n {
            return None;
        }
        let (i0, fr) = (src as usize, src.fract());
        let (x0, x1) = (audio[i0], audio[i0 + 1]);
        Some([x0[0] + (x1[0] - x0[0]) * fr, x0[1] + (x1[1] - x0[1]) * fr])
    };
    while (t_salida as usize) < n {
        while j + 1 < marcas.len() && marcas[j + 1].0 <= t_salida {
            j += 1;
        }
        let k = if j + 1 < marcas.len() && (marcas[j + 1].0 - t_salida) < (t_salida - marcas[j].0) { j + 1 } else { j };
        let (centro_a, nominal, razon, fm, con_voz) = marcas[k];
        // Sin voz no hay tono que cambiar: el grano va justo en su lugar (si quedó corrido después
        // de una nota editada, la copia corrida del ruido se mezclaba con el original y hacía clic).
        // Lo mismo con el primer grano de cada tramo con voz (después de un silencio o una
        // consonante): la voz arranca justo en su lugar, sin un pedacito corrido que hacía clic.
        let arranca = con_voz && k > 0 && !marcas[k - 1].4;
        if !con_voz || arranca {
            t_salida = centro_a;
        }
        // Los granos nuevos se separan por el período real de la voz dividido por la razón (fluido,
        // sin el ruido del análisis) o, donde se endereza o se dibujó, por el del tono pedido (el
        // tono que sale es exactamente la curva pedida); en el medio, una mezcla.
        let periodo = periodos[k];
        let alfa = abs_en(centro_a).clamp(0.0, 1.0);
        let mut nuevo = ((periodo + (nominal - periodo) * alfa) / razon).max(16.0);
        // Cuando el tono vuelve a ser el original, los granos se vuelven a alinear de a poco con las
        // marcas del original (si no, quedaban corridos una fracción de período: detrás de lo
        // editado la voz salía «saltando» y al juntarse con el original hacía un golpe).
        // Solo donde se corre la nota (no donde se endereza o se copia una curva: ahí la razón
        // anda cerca de 1 justamente para corregir, y alinear la desharía).
        let dr = (razon - 1.0).abs();
        if dr < 0.02
            && alfa < 0.5
            && let Some(sig) = marcas.get(k + 1)
        {
            let err = sig.0 - (t_salida + nuevo);
            let ganancia = (1.0 - 2.0 * alfa) * if dr < 1e-4 { 1.0 } else { 0.5 * (1.0 - dr / 0.02) };
            // Hasta un período o un paso de la grilla de 5 ms (al pasar de voz a silencio).
            if err.abs() < periodo.max(0.0055 * sr) {
                nuevo = (nuevo + err * ganancia).max(16.0);
            }
        }
        // Grano de dos períodos del original (al bajar mucho el tono, hasta 1,5 del nuevo para que
        // no queden huecos): más largo junta dos pulsos en un grano y suena a eco.
        // Sin voz (ruido, consonantes) la ventana cubre siempre hasta el grano siguiente: si no,
        // al realinear quedaba un hueco donde la suma de las ventanas no llegaba y el volumen caía a
        // la mitad (un clic). Ahí no hay eco que evitar.
        let mitad = if con_voz { periodo.max(nuevo * 0.75) } else { periodo.max(nuevo) };
        // El grano va en su lugar exacto (con decimales): se lee el original interpolado.
        let (d0, d1) = ((t_salida - mitad).ceil().max(0.0) as usize, ((t_salida + mitad).floor() as usize).min(n - 1));
        for dst in d0..=d1 {
            let o = dst as f32 - t_salida;
            // Con formantes corridos se lee el grano a otra velocidad.
            let src = centro_a + o * fm;
            // Cerca del límite del tramo con voz el grano se apaga de a poco (cortarlo de golpe
            // hacía un escalón: un clic).
            let fundido = (periodo * 0.25).max(8.0);
            let borde = ((src - limites[k].0).min(limites[k].1 - src) / fundido).clamp(0.0, 1.0);
            if borde <= 0.0 {
                continue;
            }
            let Some(s) = leer(src) else { continue };
            let w = (0.5 + 0.5 * (std::f32::consts::PI * o / (mitad + 1.0)).cos()) * borde;
            let d = &mut salida[dst];
            d[0] += s[0] * w;
            d[1] += s[1] * w;
            pesos[dst] += w;
        }
        t_salida += nuevo;
    }
    // Huecos de la síntesis (para las pruebas): dónde la suma de ventanas queda baja con voz.
    let huecos: Vec<(usize, usize)> = if std::env::var_os("DEPURAR_PESOS").is_some() {
        let mut v = vec![];
        let mut i = 0;
        while i < n {
            if pesos[i] < 0.6 && audio[i][0].abs() > 0.01 {
                let j0 = i;
                while i < n && pesos[i] < 0.6 {
                    i += 1;
                }
                v.push((j0, i));
            }
            i += 1;
        }
        v
    } else {
        vec![]
    };
    // Normalización por la suma de las ventanas (sin huecos ni subidas de volumen). Donde casi no
    // hay granos no se divide por un número chico (eso subía el ruido): lo que falta se completa con
    // el original, que en esos lugares (el paso de la voz a una consonante o un silencio, al final
    // y al comienzo de cada frase) está en su lugar. Antes ahí el volumen caía de golpe uno a tres
    // milisegundos y se oía un «punto», un pop al terminar la frase.
    for ((s, p), o) in salida.iter_mut().zip(&pesos).zip(audio) {
        if *p >= 0.5 {
            s[0] /= p;
            s[1] /= p;
        } else {
            let falta = 1.0 - *p / 0.5;
            s[0] = s[0] / 0.5 + o[0] * falta;
            s[1] = s[1] / 0.5 + o[1] * falta;
        }
    }
    for (j0, j1) in huecos {
        let e = |x: &[[f32; 2]]| x[j0..j1].iter().map(|f| f[0] * f[0]).sum::<f32>();
        let r = (e(&salida) / e(audio).max(1e-12)).sqrt();
        if r < 0.6 {
            eprintln!("hueco {:.4}–{:.4} s: queda {:.0} % del volumen", j0 as f32 / sr, j1 as f32 / sr, r * 100.0);
        }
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

/// Todo lo de Matizar junto: tono por nota (deriva, vibrato, transición, volumen y formantes), la
/// curva dibujada a mano, las sibilancias y después el tiempo (correr y alargar notas).
pub fn matizar(audio: &[[f32; 2]], sr: f32, a: &Analisis, notas: &[NotaVoz], ajustes: &Ajustes, dibujo: &[Option<f32>], tiempos: &[TiempoNota]) -> Vec<[f32; 2]> {
    let tono = notas.iter().any(|n| n.corregida()) || dibujo.iter().any(|d| d.is_some()) || ajustes.sibilancias.abs() > 0.01;
    let afinado = if tono { aplicar_dibujo(audio, sr, a, notas, ajustes, dibujo) } else { audio.to_vec() };
    let marcas = marcas_tiempo(a, notas, tiempos, sr);
    if marcas.is_empty() { afinado } else { crate::estirar_por_tramos(&afinado, &marcas, sr) }
}

/// Si hay algo para aplicar.
pub fn hay_cambios(notas: &[NotaVoz], ajustes: &Ajustes, dibujo: &[Option<f32>], tiempos: &[TiempoNota]) -> bool {
    notas.iter().any(|n| n.corregida()) || dibujo.iter().any(|d| d.is_some()) || ajustes.sibilancias.abs() > 0.01 || tiempos.iter().any(|t| t.cambiado())
}

/// Qué tan periódica es la señal (1 = cada período igual al anterior): correlación normalizada
/// entre un período y el siguiente, promediada en la parte del medio. Lo «roto» o «aguado»
/// baja este número.
pub fn periodicidad(audio: &[[f32; 2]], sr: f32) -> f32 {
    let a = analizar(audio, sr);
    let x: Vec<f32> = audio.iter().map(|f| f[0]).collect();
    let mut suma = 0.0;
    let mut n = 0;
    for (k, t) in a.tono.iter().enumerate() {
        let tiempo = k as f32 * a.paso_s;
        let Some(t) = t else { continue };
        if !(0.2..0.8 * (audio.len() as f32 / sr)).contains(&tiempo) {
            continue;
        }
        let p = (sr / midi_a_hz(*t)).round() as usize;
        let i0 = (tiempo * sr) as usize;
        if i0 + 3 * p >= x.len() {
            continue;
        }
        // Mejor correlación con lag cerca del período (±3 muestras).
        let mejor = (p.saturating_sub(3)..=p + 3)
            .map(|lag| {
                let (mut xy, mut xx, mut yy) = (0.0f64, 0.0f64, 0.0f64);
                for j in 0..2 * p {
                    let (u, v) = (x[i0 + j] as f64, x[i0 + j + lag] as f64);
                    xy += u * v;
                    xx += u * u;
                    yy += v * v;
                }
                (xy / (xx * yy).sqrt().max(1e-12)) as f32
            })
            .fold(f32::MIN, f32::max);
        suma += mejor;
        n += 1;
    }
    suma / n.max(1) as f32
}

/// La frase que contiene los tramos `inicio..fin`: se extiende hasta silencios de más de 150 ms
/// (más que el hueco que todavía une dos notas), con 25 ms de margen. Calcular solo esa frase da lo
/// mismo que calcular toda la región (la escucha en vivo la usa: con un tramo más chico, si empezaba
/// en medio de lo ya editado, salía distinto y se oía un salto).
pub fn frase_de(a: &Analisis, inicio: usize, fin: usize) -> (usize, usize) {
    let n = a.tono.len();
    let hueco = 30;
    let mut i = inicio.min(n);
    let mut sin_voz = 0;
    while i > 0 && sin_voz < hueco {
        i -= 1;
        if a.tono[i].is_some() { sin_voz = 0 } else { sin_voz += 1 }
    }
    let mut j = fin.min(n);
    sin_voz = 0;
    while j < n && sin_voz < hueco {
        if a.tono[j].is_some() { sin_voz = 0 } else { sin_voz += 1 }
        j += 1;
    }
    // Quedarse con 5 tramos (25 ms) de silencio de cada lado.
    let i = if i == 0 { 0 } else { (i + hueco).saturating_sub(5).min(inicio) };
    let j = if j >= n { n } else { j.saturating_sub(hueco).saturating_add(5).max(fin).min(n) };
    (i, j)
}

/// Cuánto tiembla el tono de `salida` contra el ideal (el de `entrada` más `corrimiento`
/// semitonos), en centésimas: desvío típico del error, quitando su promedio. Los «saltitos» de
/// frecuencia suben este número; 0 es perfecto.
pub fn temblor(entrada: &[[f32; 2]], salida: &[[f32; 2]], sr: f32, corrimiento: f32) -> f32 {
    let (a, b) = (analizar(entrada, sr), analizar(salida, sr));
    let err: Vec<f32> = a.tono.iter().zip(&b.tono).filter_map(|(x, y)| Some((y.as_ref()? - x.as_ref()? - corrimiento) * 100.0)).filter(|e| e.abs() < 100.0).collect();
    if err.len() < 4 {
        return 0.0;
    }
    let m = err.iter().sum::<f32>() / err.len() as f32;
    (err.iter().map(|e| (e - m) * (e - m)).sum::<f32>() / err.len() as f32).sqrt()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Mueve una nota sola y mira cuánto cambió el resto de la frase (lejos de la nota): tiene que
    /// quedar igual al original. Si no, queda una «estela» de saltos detrás de lo editado.
    fn estela(audio: &[[f32; 2]], sr: f32) -> f32 {
        let a = analizar(audio, sr);
        let mut ns = notas(&a);
        assert!(ns.len() >= 3, "{}", ns.len());
        ns[0].mover = 2.0;
        let salida = aplicar(audio, sr, &a, &ns, &Ajustes::default());
        // Desde 150 ms después de la nota movida hasta el final de la frase.
        let desde = ((ns[0].fin as f32 * a.paso_s + 0.15) * sr) as usize;
        let hasta = ((ns.last().unwrap().fin as f32 * a.paso_s) * sr) as usize;
        let (mut dif, mut ref_) = (0.0f64, 0.0f64);
        for i in desde..hasta.min(audio.len()) {
            dif += ((salida[i][0] - audio[i][0]) as f64).powi(2);
            ref_ += (audio[i][0] as f64).powi(2);
        }
        (dif / ref_.max(1e-12)).sqrt() as f32
    }

    #[test]
    fn lo_que_no_se_toco_queda_igual() {
        let sr = 48_000.0;
        // Do, mi, sol, do pegados (una frase) con vibrato.
        let audio = voz(|t| [261.63, 329.63, 392.0, 523.25][((t / 0.35) as usize).min(3)] * (1.0 + 0.01 * (std::f32::consts::TAU * 5.0 * t).sin()), 1.4, sr);
        let e = estela(&audio, sr);
        eprintln!("estela detrás de la nota movida: {:.5} (0 = idéntico)", e);
        assert!(e < 0.01, "lo que no se tocó cambió: {e:.4}");
    }

    #[test]
    fn la_frase_sola_suena_igual_que_toda_la_region() {
        let sr = 48_000.0;
        // Dos frases (do-mi-sol y sol-mi) separadas por 0,3 s de silencio.
        let f = |t: f32| -> f32 { if t < 1.05 { [261.63f32, 329.63, 392.0][((t / 0.35) as usize).min(2)] } else if t < 1.35 { 0.0 } else { [392.0f32, 329.63][(((t - 1.35) / 0.35) as usize).min(1)] } };
        let mut audio = voz(|t| f(t).max(100.0), 2.05, sr);
        for (i, x) in audio.iter_mut().enumerate() {
            if f(i as f32 / sr) == 0.0 {
                *x = [0.0, 0.0];
            }
        }
        let a = analizar(&audio, sr);
        let mut ns = notas(&a);
        assert!(ns.len() >= 4, "{}", ns.len());
        // Dos notas seguidas movidas en la primera frase y una en la segunda.
        ns[0].mover = 0.4;
        ns[1].mover = 0.4;
        ns[3].mover = -0.6;
        let destino = curva_destino(&a, &ns);
        let todo = aplicar_destino_mezcla(&audio, sr, &a, &destino, &[], &absoluto_por_tramo(&a, &ns, &[]));
        let paso = a.paso_s * sr;
        for k in [1, 3] {
            let (k0, k1) = frase_de(&a, ns[k].inicio, ns[k].fin);
            let (s0, s1) = ((k0 as f32 * paso) as usize, ((k1 as f32 * paso) as usize).min(audio.len()));
            let sub = Analisis { paso_s: a.paso_s, tono: a.tono[k0..k1].to_vec(), energia: a.energia[k0..k1].to_vec() };
            let tramo = aplicar_destino_mezcla(&audio[s0..s1], sr, &sub, &destino[k0..k1], &[], &absoluto_por_tramo(&a, &ns, &[])[k0..k1]);
            let (n0, n1) = ((ns[k].inicio as f32 * paso) as usize - s0, (ns[k].fin as f32 * paso) as usize - s0);
            let (mut dif, mut r) = (0.0f64, 0.0f64);
            for j in n0..n1.min(tramo.len()) {
                dif += ((tramo[j][0] - todo[s0 + j][0]) as f64).powi(2);
                r += (todo[s0 + j][0] as f64).powi(2);
            }
            let e = (dif / r.max(1e-12)).sqrt();
            assert!(e < 0.01, "nota {k}: la frase sola difiere {e:.3}");
        }
    }

    #[test]
    fn corrige_saltos_de_octava_largos_y_respeta_los_cantados() {
        // 100 tramos en 64, 40 una octava arriba (falso) y vuelve, 60 más, y al final 30 arriba.
        let mut t: Vec<Option<f32>> = vec![];
        t.extend((0..100).map(|_| Some(64.0)));
        t.extend((0..40).map(|_| Some(76.0)));
        t.extend((0..60).map(|_| Some(64.2)));
        t.extend((0..30).map(|_| Some(76.1)));
        corregir_octavas(&mut t);
        assert!(t.iter().flatten().all(|v| (v - 64.0).abs() < 0.5), "quedó un salto de octava");
        // Un salto de octava cantado y sostenido (1 s) se respeta.
        let mut c: Vec<Option<f32>> = (0..200).map(|_| Some(60.0)).chain((0..200).map(|_| Some(72.0))).collect();
        corregir_octavas(&mut c);
        assert!((c[350].unwrap() - 72.0).abs() < 0.1 && (c[50].unwrap() - 60.0).abs() < 0.1);
    }

    #[test]
    fn un_salto_falso_al_final_de_la_frase_se_quita() {
        let sr = 48_000.0;
        let audio = voz(|_| 220.0, 0.8, sr);
        let mut a = analizar(&audio, sr);
        let n = a.tono.len();
        let ultimo = (0..n).rev().find(|&k| a.tono[k].is_some()).unwrap();
        // Un salto de una octava en el medio (3 tramos) y otro en los últimos 3 tramos.
        let medio = n / 2;
        for k in medio..medio + 3 {
            a.tono[k] = a.tono[k].map(|t| t + 12.0);
        }
        for k in ultimo - 2..=ultimo {
            a.tono[k] = a.tono[k].map(|t| t + 9.0);
        }
        limpiar(&mut a);
        let base = hz_a_midi(220.0);
        assert!(a.tono.iter().flatten().all(|t| (t - base).abs() < 1.0), "quedó un salto: {:?}", a.tono.iter().flatten().fold(0.0f32, |m, t| m.max((t - base).abs())));
    }

    #[test]
    fn dos_notas_pegadas_movidas_no_vuelven_al_original_entre_ellas() {
        let sr = 48_000.0;
        // Do y re pegados, 0,4 s cada uno.
        let audio = voz(|t| if t < 0.4 { 261.63 } else { 293.66 }, 0.8, sr);
        let a = analizar(&audio, sr);
        let mut ns = notas(&a);
        assert_eq!(ns.len(), 2, "{ns:?}");
        ns.iter_mut().for_each(|n| n.mover = 2.0);
        let d = curva_destino(&a, &ns);
        // Entre el medio de la primera y el medio de la segunda, la corrección nunca baja de 1,5.
        let (i, j) = ((ns[0].inicio + ns[0].fin) / 2, (ns[1].inicio + ns[1].fin) / 2);
        let peor = (i..j).filter_map(|k| Some(d[k]? - a.tono[k]?)).fold(f32::MAX, f32::min);
        assert!(peor > 1.5, "entre las notas la corrección baja a {peor:.2}");
    }

    #[test]
    fn matizar_junta_dibujo_y_tiempo() {
        let sr = 48_000.0;
        let audio = voz(|_| 220.0, 1.0, sr);
        let a = analizar(&audio, sr);
        let notas = notas(&a);
        assert!(!notas.is_empty());
        // Sin cambios: el mismo audio.
        let igual = matizar(&audio, sr, &a, &notas, &Ajustes::default(), &[], &[]);
        assert_eq!(igual.len(), audio.len());
        assert!(!hay_cambios(&notas, &Ajustes::default(), &[], &[]));
        // Dibujo dos semitonos arriba en el medio y la nota alargada 10 tramos.
        let mut dibujo = vec![None; a.tono.len()];
        let (i, j) = ((0.3 / a.paso_s) as usize, (0.7 / a.paso_s) as usize);
        for d in &mut dibujo[i..j] {
            *d = Some(hz_a_midi(220.0) + 2.0);
        }
        let mut tiempos = vec![TiempoNota::default(); notas.len()];
        tiempos[0].alargar = 10;
        assert!(hay_cambios(&notas, &Ajustes::default(), &dibujo, &tiempos));
        let salida = matizar(&audio, sr, &a, &notas, &Ajustes::default(), &dibujo, &tiempos);
        let b = analizar(&salida, sr);
        let m = mediana(&b, 0.4, 0.6);
        assert!((m - (hz_a_midi(220.0) + 2.0)).abs() < 0.15, "el dibujo sube dos semitonos: {m}");
        assert!(salida.len() >= audio.len(), "alargar no acorta el audio");
    }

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

    /// Voz con vibrato y tres formantes: más parecida a una voz real que un tono fijo.
    fn voz_rica(segundos: f32, sr: f32) -> Vec<[f32; 2]> {
        let n = (segundos * sr) as usize;
        let mut fase = 0.0f32;
        let mut res = [(0.0f32, 0.0f32); 3];
        (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                let f0 = 196.0 * (1.0 + 0.012 * (std::f32::consts::TAU * 5.5 * t).sin());
                fase = (fase + f0 / sr).fract();
                let mut x = (1.0 - fase).powi(4) - 0.2;
                let mut y = 0.0;
                for (k, (fc, r)) in [(650.0f32, 0.985f32), (1100.0, 0.98), (2600.0, 0.97)].iter().enumerate() {
                    let w = std::f32::consts::TAU * fc / sr;
                    let (y1, y2) = res[k];
                    let v = x + 2.0 * r * w.cos() * y1 - r * r * y2;
                    res[k] = (v, y1);
                    y += v / (k as f32 + 1.0);
                    x *= 0.6;
                }
                let v = y * 0.02;
                [v, v]
            })
            .collect()
    }

    #[test]
    fn el_tono_corrido_no_tiembla() {
        let sr = 48_000.0;
        for (nombre, audio) in [("fija", voz(|_| 196.0, 1.2, sr)), ("vibrato", voz_rica(1.2, sr))] {
            let a = analizar(&audio, sr);
            for st in [0.37f32, 3.0, -3.0] {
                let destino: Vec<Option<f32>> = a.tono.iter().map(|t| t.map(|t| t + st)).collect();
                let salida = aplicar_destino_mezcla(&audio, sr, &a, &destino, &[], &[]);
                let t = temblor(&audio, &salida, sr, st);
                eprintln!("temblor {nombre} {st:+.2} st: {t:.2} centésimas");
                assert!(t < 4.0, "{nombre} {st:+.2}: {t:.2} centésimas");
            }
        }
    }

    #[test]
    fn cambiar_el_tono_no_rompe_la_voz() {
        let sr = 48_000.0;
        let audio = voz_rica(1.5, sr);
        let a = analizar(&audio, sr);
        let base = periodicidad(&audio, sr);
        for corrimiento in [0.3f32, 2.0, -2.0, 5.0, -5.0] {
            let destino: Vec<Option<f32>> = a.tono.iter().map(|t| t.map(|t| t + corrimiento)).collect();
            let salida = aplicar_destino(&audio, sr, &a, &destino);
            let p = periodicidad(&salida, sr);
            eprintln!("calidad {corrimiento:+.1} st: periodicidad {p:.4} (original {base:.4})");
            assert!(p > base - 0.02, "{corrimiento:+.1} st: {p:.4} contra {base:.4}");
        }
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

