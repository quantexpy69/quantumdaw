//! Convertir audio en MIDI.
//! - Voz, melodías y acordes: el modelo Basic Pitch de Spotify (Apache 2.0, 230 KB, incluido en el
//!   programa). Da, cada 11,6 ms y para las 88 teclas, cuánto suena la nota y si empieza ahí; el
//!   paso de eso a notas es propio.
//! - Batería: los golpes se buscan por bandas (bombo, caja y platillos), sin modelo.
use engine::Note;
use rustfft::{FftPlanner, num_complex::Complex};
use ort::session::Session;
use ort::value::Tensor;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const MODELO: &[u8] = include_bytes!("../../../assets/modelos/basic-pitch.onnx");
/// El modelo trabaja a 22 050 Hz, con un cuadro cada 256 muestras y ventanas de 43 844.
const SR: u32 = 22_050;
const PASO: usize = 256;
const VENTANA: usize = 43_844;
const CUADROS: usize = 172;
/// Cuadros que se descartan en cada punta de la ventana (ahí el modelo ve menos contexto).
const PUNTA: usize = 15;
const UTILES: usize = CUADROS - 2 * PUNTA;
const TECLAS: usize = 88;
/// La primera tecla (La 0) en MIDI.
const TECLA_0: u8 = 21;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    /// Una nota por vez: voz, bajo, vientos.
    Melodia,
    /// Varias notas a la vez: guitarra, piano, teclados.
    Acordes,
    Bateria,
}

/// Una nota en cuadros del modelo.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hallada {
    ini: usize,
    fin: usize,
    tecla: usize,
    fuerza: f32,
    /// Empieza con un ataque claro (si no, es algo que quedó sonando).
    atacada: bool,
}

/// Lo que dice el modelo de cada cuadro: cuánto suena y cuánto empieza cada tecla (0 a 1).
struct Activaciones {
    nota: Vec<[f32; TECLAS]>,
    ataque: Vec<[f32; TECLAS]>,
}

/// Las notas de `audio` (estéreo, a `sr`), en frames desde su comienzo. `sensibilidad` 0..1: más alta
/// encuentra notas más suaves (y más falsas). `Err("cancelada")` si se cancela.
pub fn convertir(audio: &[[f32; 2]], sr: u32, modo: Modo, sensibilidad: f32, cancelar: &AtomicBool, mut avance: impl FnMut(f32)) -> Result<Vec<Note>, String> {
    let s = sensibilidad.clamp(0.0, 1.0);
    if modo == Modo::Bateria {
        return bateria(audio, sr, s, cancelar, avance);
    }
    let mono: Vec<f32> = engine::resample(audio.to_vec(), sr, SR).iter().map(|f| (f[0] + f[1]) * 0.5).collect();
    let a = analizar(&mono, cancelar, &mut avance)?;
    let minimo = if modo == Modo::Melodia { 8 } else { 7 };
    let mut v = notas(&a, 0.75 - 0.5 * s, 0.45 - 0.3 * s, minimo);
    if modo == Modo::Melodia {
        v = una_voz(v, minimo);
        afinar_inicios(&mut v, &mono);
    }
    v.sort_by_key(|n| (n.ini, n.tecla));
    let por_cuadro = PASO as f64 / SR as f64 * sr as f64;
    let fuerza: Vec<f32> = v.iter().map(|n| nivel(&mono, n.ini * PASO) * (0.5 + 0.5 * n.fuerza)).collect();
    let mayor = fuerza.iter().copied().fold(1e-6, f32::max);
    Ok(v.iter()
        .zip(&fuerza)
        .map(|(n, &f)| {
            let ini = ((n.ini as f64 * por_cuadro) as u64).min(audio.len().saturating_sub(1) as u64);
            let fin = ((n.fin as f64 * por_cuadro) as u64).min(audio.len() as u64);
            Note::new(ini, fin.saturating_sub(ini).max(1), TECLA_0 + n.tecla as u8, velocidad(f / mayor))
        })
        .collect())
}

/// Volumen del ataque: el tramo más fuerte de los 120 ms que siguen a `en`.
fn nivel(mono: &[f32], en: usize) -> f32 {
    let t = &mono[en.min(mono.len())..(en + SR as usize * 12 / 100).min(mono.len())];
    t.chunks(512).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt()).fold(0.0, f32::max)
}

/// Velocidad MIDI de un nivel relativo al más fuerte: 0 dB = 112, y baja 2 por dB hasta 30.
fn velocidad(rel: f32) -> u8 {
    (112.0 + 40.0 * rel.max(1e-6).log10()).clamp(30.0, 112.0) as u8
}

fn error(e: impl std::fmt::Display) -> String {
    format!("{e}")
}

fn analizar(mono: &[f32], cancelar: &AtomicBool, avance: &mut impl FnMut(f32)) -> Result<Activaciones, String> {
    let hilos = std::thread::available_parallelism().map_or(2, |n| n.get()).saturating_sub(2).clamp(1, 4);
    let mut sesion = Session::builder(crate::separar::entorno()?)
        .map_err(error)?
        .with_intra_threads(hilos)
        .map_err(error)?
        .commit_from_memory(MODELO)
        .map_err(|e| format!("no se pudo abrir el modelo: {e}"))?;
    let entrada = sesion.inputs().first().map(|i| i.name().to_string()).ok_or("el modelo no tiene entrada")?;
    let total = mono.len() / PASO + 1;
    let ventanas = total.div_ceil(UTILES);
    let mut a = Activaciones { nota: Vec::with_capacity(total), ataque: Vec::with_capacity(total) };
    for v in 0..ventanas {
        if cancelar.load(Relaxed) {
            return Err("cancelada".into());
        }
        // El primer cuadro útil de la ventana `v` cae justo en el cuadro `v * UTILES` del audio.
        let ini = (v * UTILES) as i64 - PUNTA as i64;
        let datos: Vec<f32> = (0..VENTANA as i64).map(|i| usize::try_from(ini * PASO as i64 + i).ok().and_then(|i| mono.get(i)).copied().unwrap_or(0.0)).collect();
        let x = Tensor::from_array(([1usize, VENTANA, 1], datos)).map_err(error)?;
        let out = sesion.run(ort::inputs![entrada.as_str() => x]).map_err(|e| format!("el modelo falló: {e}"))?;
        for (nombre, a) in [("StatefulPartitionedCall:1", &mut a.nota), ("StatefulPartitionedCall:2", &mut a.ataque)] {
            let (forma, y) = out.get(nombre).ok_or("el modelo no tiene la salida esperada")?.try_extract_tensor::<f32>().map_err(error)?;
            if y.len() != CUADROS * TECLAS {
                return Err(format!("el modelo devolvió una forma inesperada {forma:?}"));
            }
            for c in y.as_chunks::<TECLAS>().0.iter().skip(PUNTA).take(UTILES) {
                if a.len() < total {
                    a.push(*c);
                }
            }
        }
        avance((v + 1) as f32 / ventanas as f32);
    }
    Ok(a)
}

/// De activaciones a notas: cada ataque abre una nota, que dura hasta que deja de sonar o hasta el
/// siguiente ataque de la misma tecla.
fn notas(a: &Activaciones, umbral_ataque: f32, umbral_nota: f32, minimo: usize) -> Vec<Hallada> {
    /// Cuadros que puede apagarse una nota sin darse por terminada.
    const HUECO: usize = 9;
    let n = a.nota.len();
    let mayor = |v: &[[f32; TECLAS]]| v.iter().flatten().copied().fold(0.0f32, f32::max);
    // Las subidas bruscas de volumen también son ataques (el modelo se pierde algunos).
    let sube = |t: usize, k: usize| if t < 2 { 0.0 } else { (a.nota[t][k] - a.nota[t - 1][k].max(a.nota[t - 2][k])).max(0.0) };
    let subida = (0..n).flat_map(|t| (0..TECLAS).map(move |k| (t, k))).map(|(t, k)| sube(t, k)).fold(1e-6f32, f32::max);
    let escala = mayor(&a.ataque) / subida;
    let ataque = |t: usize, k: usize| a.ataque[t][k].max(sube(t, k) * escala);

    let mut v = vec![];
    for k in 0..TECLAS {
        let suena = |t: usize| a.nota[t][k] >= umbral_nota;
        // Dónde termina lo que empieza en `t`, sin pasar de `tope`.
        let hasta = |t: usize, tope: usize| {
            let (mut ultimo, mut i) = (t, t + 1);
            while i < tope && i - ultimo <= HUECO {
                if suena(i) {
                    ultimo = i;
                }
                i += 1;
            }
            ultimo + 1
        };
        let fuerza = |i: usize, f: usize| (i..f).map(|t| a.nota[t][k]).sum::<f32>() / (f - i).max(1) as f32;
        let mut inicios: Vec<usize> = (0..n)
            .filter(|&t| {
                let x = ataque(t, k);
                x >= umbral_ataque && (t == 0 || x > ataque(t - 1, k)) && (t + 1 >= n || x >= ataque(t + 1, k)) && (t..(t + 5).min(n)).any(suena)
            })
            .collect();
        // Dos ataques casi pegados son uno solo.
        inicios.dedup_by(|b, a| *b - *a < 5);
        let mut cubierto = 0;
        for i in 0..=inicios.len() {
            let ini = inicios.get(i).copied().unwrap_or(n);
            // Lo que suena claro sin un ataque marcado también es una nota.
            let mut t = cubierto;
            while t < ini {
                if a.nota[t][k] < umbral_nota * 1.3 {
                    t += 1;
                    continue;
                }
                let fin = hasta(t, ini);
                if fin - t >= minimo + 3 {
                    v.push(Hallada { ini: t, fin, tecla: k, fuerza: fuerza(t, fin), atacada: false });
                }
                t = fin;
            }
            if ini < n {
                let fin = hasta(ini, inicios.get(i + 1).copied().unwrap_or(n));
                if fin - ini >= minimo {
                    v.push(Hallada { ini, fin, tecla: k, fuerza: fuerza(ini, fin), atacada: true });
                }
                cubierto = fin;
            }
        }
    }
    // Una nota suele encender un poco a sus vecinas: la más débil de dos pegadas sobra.
    let cruce = |x: &Hallada, y: &Hallada| x.fin.min(y.fin).saturating_sub(x.ini.max(y.ini));
    let vecina = |x: &Hallada, y: &Hallada| x.tecla.abs_diff(y.tecla) == 1 && y.fuerza > x.fuerza && cruce(x, y) * 2 > x.fin - x.ini;
    // Y los armónicos de una nota (o su octava de abajo) aparecen como notas más débiles y cortas
    // que empiezan con ella, o como restos sin ataque mientras suena.
    let armonico = |x: &Hallada, y: &Hallada| {
        let d = x.tecla as i32 - y.tecla as i32;
        [-12, 12, 19, 24, 28].contains(&d)
            && x.fuerza < y.fuerza * if d > 19 { 0.6 } else { 0.68 }
            && if x.atacada { x.ini.abs_diff(y.ini) <= 4 && (x.fin - x.ini) * 4 < (y.fin - y.ini) * 3 } else { cruce(x, y) * 2 > x.fin - x.ini }
    };
    let sobra: Vec<bool> = v.iter().map(|x| v.iter().any(|y| vecina(x, y) || armonico(x, y))).collect();
    let mut i = 0;
    v.retain(|_| {
        i += 1;
        !sobra[i - 1]
    });
    v
}

/// Deja una sola nota por vez: cada nota nueva corta a la anterior, salvo que sea mucho más débil.
fn una_voz(mut v: Vec<Hallada>, minimo: usize) -> Vec<Hallada> {
    v.sort_by_key(|n| (n.ini, n.tecla));
    let mut r: Vec<Hallada> = vec![];
    for mut n in v {
        while let Some(m) = r.last_mut().filter(|m| m.fin > n.ini) {
            if n.ini < m.ini + minimo {
                // Empiezan casi juntas: queda la más fuerte.
                if n.fuerza <= m.fuerza {
                    n.ini = m.fin;
                } else {
                    r.pop();
                }
            } else if n.atacada && n.fuerza >= m.fuerza * 0.55 {
                m.fin = n.ini;
            } else {
                n.ini = m.fin;
            }
        }
        if n.fin >= n.ini + minimo {
            r.push(n);
        }
    }
    r
}

/// En los graves y los ataques lentos el modelo marca la nota un poco tarde: la lleva hasta donde el
/// audio empieza a subir (como mucho 190 ms antes, sin pisar la anterior).
fn afinar_inicios(v: &mut [Hallada], mono: &[f32]) {
    const ATRAS: usize = 16;
    let rms = |t: usize| {
        let s = &mono[(t * PASO).min(mono.len())..((t + 1) * PASO).min(mono.len())];
        (s.iter().map(|x| x * x).sum::<f32>() / s.len().max(1) as f32).sqrt()
    };
    for i in 0..v.len() {
        // La anterior puede perder la cola, pero no más de la mitad.
        let tope = if i > 0 { v[i - 1].ini + (v[i - 1].fin - v[i - 1].ini).div_ceil(2) } else { 0 };
        let ini = v[i].ini;
        let desde = ini.saturating_sub(ATRAS).max(tope);
        if desde >= ini {
            continue;
        }
        let env: Vec<f32> = (desde..ini + 3).map(rms).collect();
        let pico = env.iter().copied().fold(0.0, f32::max);
        let (valle, piso) = env.iter().copied().enumerate().rev().fold((0, f32::MAX), |m, (t, x)| if x < m.1 { (t, x) } else { m });
        if piso < pico * 0.4
            && let Some(sube) = (valle..env.len()).find(|&t| env[t] > piso + (pico - piso) * 0.15)
            && desde + sube < ini
        {
            v[i].ini = desde + sube;
            if i > 0 {
                v[i - 1].fin = v[i - 1].fin.min(v[i].ini);
            }
        }
    }
}

/// Batería: en cada banda, los golpes son subidas bruscas de energía. Bombo (36): graves; caja (38):
/// cuerpo y ruido a la vez; platillo (42): agudos sin caja.
fn bateria(audio: &[[f32; 2]], sr: u32, s: f32, cancelar: &AtomicBool, mut avance: impl FnMut(f32)) -> Result<Vec<Note>, String> {
    const N: usize = 1024;
    const SALTO: usize = 256;
    const BANDAS: [(f32, f32); 4] = [(35.0, 110.0), (160.0, 450.0), (2000.0, 6000.0), (8000.0, 15000.0)];
    let mono: Vec<f32> = engine::resample(audio.to_vec(), sr, 44_100).iter().map(|f| (f[0] + f[1]) * 0.5).collect();
    let cuadros = mono.len() / SALTO;
    let fft = FftPlanner::<f32>::new().plan_fft_forward(N);
    let forma: Vec<f32> = (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect();
    let mut buf = vec![Complex::new(0.0f32, 0.0); N];
    let mut energia = vec![[0f32; 4]; cuadros];
    for (t, e) in energia.iter_mut().enumerate() {
        if t % 2000 == 0 {
            if cancelar.load(Relaxed) {
                return Err("cancelada".into());
            }
            avance(t as f32 / cuadros as f32);
        }
        // (Centrado un poco adelante: el golpe se ve en el cuadro donde empieza.)
        for (i, (c, w)) in buf.iter_mut().zip(&forma).enumerate() {
            let x = (t * SALTO + i).checked_sub(N / 4).and_then(|i| mono.get(i)).copied().unwrap_or(0.0);
            *c = Complex::new(x * w, 0.0);
        }
        fft.process(&mut buf);
        for (b, &(lo, hi)) in BANDAS.iter().enumerate() {
            let bin = |hz: f32| (hz * N as f32 / 44_100.0).round() as usize;
            let v = &buf[bin(lo).max(1)..=bin(hi).min(N / 2 - 1)];
            e[b] = (v.iter().map(|c| c.norm_sqr()).sum::<f32>() / v.len() as f32).sqrt();
        }
    }
    // Subida de cada banda respecto de los tres cuadros de antes.
    let sube = |t: usize, b: usize| if t == 0 { energia[0][b] } else { (energia[t][b] - (t.saturating_sub(3)..t).map(|i| energia[i][b]).fold(0.0, f32::max)).max(0.0) };
    // El golpe típico fuerte de cada banda (no el máximo: uno solo muy fuerte taparía a los demás).
    let fuerte: Vec<f32> = (0..4)
        .map(|b| {
            let mut v: Vec<f32> = (1..cuadros.max(2) - 1).map(|t| sube(t, b)).collect();
            v.sort_by(f32::total_cmp);
            v.get(v.len().saturating_sub(1 + v.len() / 200)).copied().unwrap_or(0.0).max(1e-4)
        })
        .collect();
    let rel = |t: usize, b: usize| sube(t, b) / fuerte[b];
    let umbral = 0.55 - 0.45 * s;
    let cerca = |t: usize, b: usize| (t.saturating_sub(3)..(t + 4).min(cuadros)).map(|i| rel(i, b)).fold(0.0, f32::max);
    let golpes = |b: usize, separacion: usize| {
        let mut v: Vec<usize> = vec![];
        for t in 0..cuadros {
            let x = rel(t, b);
            let pico = (t.saturating_sub(3)..(t + 4).min(cuadros)).all(|i| rel(i, b) <= x);
            if x >= umbral && pico && v.last().is_none_or(|&u| t - u >= separacion) {
                v.push(t);
            }
        }
        v
    };
    let mut r = vec![];
    let por_cuadro = SALTO as f64 / 44_100.0 * sr as f64;
    let largo = (sr as u64 / 10).max(1);
    let mut poner = |t: usize, tecla: u8, fuerza: f32| {
        let ini = (t as f64 * por_cuadro) as u64;
        if (ini as usize) < audio.len() {
            r.push(Note::new(ini, largo.min(audio.len() as u64 - ini), tecla, velocidad(fuerza.min(1.0))));
        }
    };
    let cajas: Vec<usize> = golpes(2, 12).into_iter().filter(|&t| cerca(t, 1) >= umbral).collect();
    // (El cuerpo de la caja también mueve los graves: junto a ella, el bombo tiene que oírse de verdad.)
    for t in golpes(0, 12) {
        if rel(t, 0) >= 0.6 || !cajas.iter().any(|&c| c.abs_diff(t) <= 6) {
            poner(t, 36, rel(t, 0));
        }
    }
    for &t in &cajas {
        poner(t, 38, rel(t, 2));
    }
    for t in golpes(3, 10) {
        if !cajas.iter().any(|&c| c.abs_diff(t) <= 6) {
            poner(t, 42, rel(t, 3));
        }
    }
    r.sort_by_key(|n| (n.start, n.key));
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u32 = 48_000;

    /// Notas (segundo, duración, tecla) tocadas con un timbre de cuerda pulsada.
    fn tocar(notas: &[(f32, f32, u8)], largo: f32) -> Vec<[f32; 2]> {
        let mut v = vec![[0.0f32; 2]; (largo * S as f32) as usize];
        for &(ini, dur, tecla) in notas {
            let hz = 440.0 * 2f32.powf((tecla as f32 - 69.0) / 12.0);
            for i in 0..(dur * S as f32) as usize {
                let t = i as f32 / S as f32;
                let env = (t / 0.005).min(1.0) * ((dur - t) / 0.02).min(1.0);
                let x: f32 = (1..=6).map(|h| (std::f32::consts::TAU * hz * h as f32 * t).sin() * (-t * (1.0 + h as f32)).exp() / h as f32).sum();
                if let Some(s) = v.get_mut((ini * S as f32) as usize + i) {
                    *s = [s[0] + x * env * 0.2, s[1] + x * env * 0.2];
                }
            }
        }
        v
    }

    fn acierta(halladas: &[Note], esperadas: &[(f32, f32, u8)]) -> usize {
        esperadas.iter().filter(|e| halladas.iter().any(|n| n.key == e.2 && (n.start as f32 / S as f32 - e.0).abs() < 0.05)).count()
    }

    fn ver(n: &[Note]) -> Vec<(f32, f32, u8, u8)> {
        n.iter().map(|n| (n.start as f32 / S as f32, n.len as f32 / S as f32, n.key, n.vel)).collect()
    }

    fn pasar(audio: &[[f32; 2]], modo: Modo) -> Vec<Note> {
        convertir(audio, S, modo, 0.5, &AtomicBool::new(false), |_| ()).unwrap()
    }

    #[test]
    fn una_melodia_vuelve_nota_por_nota() {
        let escala: Vec<_> = [60, 62, 64, 65, 67, 69, 71, 72, 72, 67].iter().enumerate().map(|(i, &k)| (0.2 + i as f32 * 0.4, 0.38, k)).collect();
        let n = pasar(&tocar(&escala, 4.6), Modo::Melodia);
        assert_eq!((n.len(), acierta(&n, &escala)), (escala.len(), escala.len()), "{:?}", ver(&n));
        assert!(n.windows(2).all(|w| w[0].start + w[0].len <= w[1].start + 1));
    }

    #[test]
    fn los_acordes_traen_todas_sus_notas() {
        // Más largo que varias ventanas: el tiempo no se corre.
        let acordes = [[48, 55, 64], [45, 52, 60], [41, 57, 65], [43, 59, 62]];
        let v: Vec<_> = (0..8).flat_map(|i| acordes[i % 4].map(|k| (0.3 + i as f32, 0.9, k))).collect();
        let n = pasar(&tocar(&v, 8.5), Modo::Acordes);
        assert!(acierta(&n, &v) >= 22 && n.len() <= 30, "{} de 24, {} halladas: {:?}", acierta(&n, &v), n.len(), ver(&n));
    }

    #[test]
    fn la_bateria_separa_bombo_caja_y_platillo() {
        let mut a = vec![[0.0f32; 2]; S as usize * 4];
        let mut semilla = 1u32;
        let mut ruido = || {
            semilla = semilla.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            semilla as f32 / u32::MAX as f32 * 2.0 - 1.0
        };
        let mut esperadas = vec![];
        for i in 0..16 {
            let en = 0.1 + i as f32 * 0.24;
            let tecla = [36, 42, 38, 42][i % 4];
            esperadas.push((en, 0.1, tecla));
            let mut antes = 0.0;
            for j in 0..S as usize / 5 {
                let t = j as f32 / S as f32;
                let r = ruido();
                let agudo = r - antes;
                antes = r;
                let x = match tecla {
                    36 => (std::f32::consts::TAU * (55.0 * t + 4.0 * (1.0 - (-t * 30.0).exp()))).sin() * (-t * 14.0).exp() * 0.8,
                    38 => ((std::f32::consts::TAU * 200.0 * t).sin() * 0.5 + r * 0.4) * (-t * 22.0).exp(),
                    _ => (agudo - r * 0.3) * (-t * 60.0).exp() * 0.15,
                };
                let s = &mut a[(en * S as f32) as usize + j];
                *s = [s[0] + x, s[1] + x];
            }
        }
        let n = pasar(&a, Modo::Bateria);
        assert!(acierta(&n, &esperadas) >= 15 && n.len() <= 18, "{} de 16, {} halladas: {:?}", acierta(&n, &esperadas), n.len(), ver(&n));
    }

    #[test]
    fn el_silencio_no_da_notas_y_se_puede_cancelar() {
        let nada = vec![[0.0f32; 2]; S as usize];
        for m in [Modo::Melodia, Modo::Acordes, Modo::Bateria] {
            assert!(pasar(&nada, m).is_empty(), "{m:?}");
            assert_eq!(convertir(&nada, S, m, 0.5, &AtomicBool::new(true), |_| ()).err().as_deref(), Some("cancelada"));
        }
    }

    /// Con instrumentos de verdad (las librerías instaladas en esta computadora):
    /// `cargo test --release -p nucleo a_midi -- --ignored --nocapture`.
    #[test]
    #[ignore = "necesita las librerías instaladas"]
    fn con_instrumentos_de_verdad() {
        use crate::pista::{Pista, TipoPista, nodo};
        let frase = [(0.0, 0.45, 0), (0.5, 0.2, 4), (0.75, 0.2, 7), (1.0, 0.9, 12), (2.0, 0.45, 11), (2.5, 0.45, 7), (3.0, 0.2, 5), (3.25, 0.2, 4), (3.5, 0.2, 2), (3.75, 0.2, 0), (4.0, 1.4, 0)];
        let acordes: Vec<_> = [[0, 7, 16], [-3, 4, 12], [-7, 9, 17], [-5, 11, 14]].iter().enumerate().flat_map(|(i, a)| a.map(|k| (i as f32, 0.9, k))).collect();
        for (id, base, octava, modo) in [
            ("upright-piano-kw", 60, 0, Modo::Acordes),
            ("osiris-piano", 60, 0, Modo::Acordes),
            ("spanish-classical-guitar", 52, 0, Modo::Acordes),
            ("spanish-classical-guitar", 52, 0, Modo::Melodia),
            ("big-little-bass", 45, -12, Modo::Melodia),
            ("cello", 48, 12, Modo::Melodia),
            ("ixox-flute", 72, 0, Modo::Melodia),
        ] {
            let Some(sfz) = crate::librerias::sfz(id) else { continue };
            let frases: &[(f32, f32, i32)] = if modo == Modo::Acordes { &acordes } else { &frase };
            let v: Vec<(f32, f32, u8)> = (0..3).flat_map(|r| frases.iter().map(move |f| (0.2 + r as f32 * 6.0 + f.0, f.1, (base + f.2) as u8))).collect();
            let notas = v.iter().map(|n| Note::new((n.0 * S as f32) as u64, (n.1 * S as f32) as u64, n.2, 90)).collect();
            let mut p = Pista::nueva("P".into(), 0, TipoPista::Instrumento, vec![engine::Clip::new(engine::Source::Midi(std::sync::Arc::new(notas)), 0, S as u64 * 18)]);
            p.sampler = Some(std::sync::Arc::new(engine::Sampler::load(&sfz, S).unwrap()));
            let m = engine::Engine::sin_dispositivo(S, 2);
            m.graph.store(std::sync::Arc::new(vec![nodo(&p, 0, None)]));
            let audio: Vec<[f32; 2]> = m.exportar(0, S as u64 * 18, None, true).as_chunks::<2>().0.to_vec();
            // Lo que suena de verdad: algunas librerías están una octava corridas.
            let v: Vec<_> = v.iter().map(|n| (n.0, n.1, (n.2 as i32 + octava) as u8)).collect();
            for s in [0.3, 0.5, 0.7] {
                let t = std::time::Instant::now();
                let n = convertir(&audio, S, modo, s, &AtomicBool::new(false), |_| ()).unwrap();
                println!("{id} {modo:?} sens {s}: {} de {} bien, {} halladas, {:.1} s", acierta(&n, &v), v.len(), n.len(), t.elapsed().as_secs_f32());
                if s == 0.5 && acierta(&n, &v) < v.len() * 8 / 10 {
                    println!("  {:?}", &ver(&n)[..n.len().min(16)]);
                }
            }
        }
    }
}
