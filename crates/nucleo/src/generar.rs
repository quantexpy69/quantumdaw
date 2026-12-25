//! Generadores de MIDI: escriben notas nuevas en una región. Sin interfaz.
//! - **Euclídeo:** reparte `pulsos` golpes lo más parejo posible en `pasos` pasos (con rotación).
//! - **Bajo:** sigue la pista de acordes (raíz, raíz y quinta, octavas o caminando).
//! - **Progresión:** escribe una progresión de acordes de la tonalidad, con su ritmo.
//! - **Variar:** cambia al azar (con semilla) un porcentaje de tonos, tiempos y fuerzas, o quita
//!   notas.
//! - **Relleno:** un redoble de batería al final de la región (último tiempo, dos o el compás).
//!
//! Los tiempos son frames relativos al comienzo de la región.

use engine::Note;

/// Patrón euclídeo: `pasos` lugares con `pulsos` golpes repartidos lo más parejo posible, corrido
/// `rotacion` lugares.
pub fn euclideo(pulsos: usize, pasos: usize, rotacion: usize) -> Vec<bool> {
    let pasos = pasos.max(1);
    let pulsos = pulsos.min(pasos);
    // Golpe en el paso i si el reparto entero cambia entre i e i+1 (Bresenham).
    let base: Vec<bool> = (0..pasos).map(|i| (i * pulsos) % pasos < pulsos).collect();
    (0..pasos).map(|i| base[(i + pasos - rotacion % pasos) % pasos]).collect()
}

/// Notas de un patrón euclídeo repetido a lo largo de `largo` frames, un paso cada `paso` frames.
pub fn notas_euclideo(patron: &[bool], paso: f64, largo: u64, nota: u8, fuerza: u8, acento: bool) -> Vec<Note> {
    let mut v = vec![];
    if patron.is_empty() || paso < 1.0 {
        return v;
    }
    let mut i = 0usize;
    loop {
        let a = (i as f64 * paso) as u64;
        if a >= largo {
            break;
        }
        if patron[i % patron.len()] {
            // Con acento, el primer golpe de cada vuelta del patrón suena más fuerte.
            let vel = if acento && i % patron.len() == patron.iter().position(|&x| x).unwrap_or(0) { fuerza.saturating_add(20).min(127) } else { fuerza };
            v.push(Note::new(a, (paso * 0.9).max(16.0) as u64, nota, vel));
        }
        i += 1;
    }
    v
}

/// Estilos del bajo.
pub const ESTILOS_BAJO: [&str; 4] = ["Raíz en cada tiempo", "Raíz y quinta", "Octavas en corcheas", "Caminando"];

/// Bajo que sigue los acordes: `acordes` en frames relativos a la región (inicio, fin, cifrado),
/// `negra` frames por tiempo. Las notas van en la octava 2 (Do2 = 36 a Si2 = 47).
pub fn bajo(acordes: &[(u64, u64, String)], estilo: usize, negra: f64, fuerza: u8) -> Vec<Note> {
    let mut v = vec![];
    for (k, (a, b, nombre)) in acordes.iter().enumerate() {
        let Some((raiz, resto)) = crate::acordes::raiz(nombre.split('/').next().unwrap_or("")) else { continue };
        let r = 36 + raiz as i32;
        let menor = resto.starts_with('m') && !resto.starts_with("maj");
        let tercera = if menor { 3 } else { 4 };
        let quinta = if resto.starts_with("dim") || resto.starts_with("m7b5") { 6 } else { 7 };
        // La raíz del acorde siguiente (para caminar hacia ella).
        let siguiente = acordes.get(k + 1).and_then(|x| crate::acordes::raiz(x.2.split('/').next().unwrap_or(""))).map(|(r, _)| 36 + r as i32);
        let paso = match estilo {
            2 => negra / 2.0,
            _ => negra,
        };
        let mut t = *a as f64;
        let mut i = 0;
        while t < *b as f64 - 1.0 {
            let nota = match estilo {
                1 => if i % 2 == 0 { r } else { r + quinta },
                2 => if i % 2 == 0 { r } else { r + 12 },
                3 => {
                    // Caminando: raíz, tercera, quinta y una nota de paso hacia el próximo acorde.
                    let quedan = ((*b as f64 - t) / paso).round() as i32;
                    match (i % 4, siguiente) {
                        (_, Some(s)) if quedan == 1 => if s > r { s - 1 } else { s + 1 },
                        (0, _) => r,
                        (1, _) => r + tercera,
                        (2, _) => r + quinta,
                        _ => r + tercera,
                    }
                }
                _ => r,
            };
            let largo = (paso * 0.85).min(*b as f64 - t).max(16.0) as u64;
            let vel = if i == 0 { fuerza.saturating_add(10).min(127) } else { fuerza };
            v.push(Note::new(t as u64, largo, nota.clamp(0, 127) as u8, vel));
            t += paso;
            i += 1;
        }
    }
    v
}

/// Progresiones: nombre, si es en menor y los grados (semitonos desde la tónica, si es menor).
pub const PROGRESIONES: [(&str, bool, &[(u8, &str)]); 8] = [
    ("I – V – vi – IV", false, &[(0, ""), (7, ""), (9, "m"), (5, "")]),
    ("I – vi – IV – V", false, &[(0, ""), (9, "m"), (5, ""), (7, "")]),
    ("vi – IV – I – V", false, &[(9, "m"), (5, ""), (0, ""), (7, "")]),
    ("ii – V – I – I", false, &[(2, "m7"), (7, "7"), (0, "maj7"), (0, "maj7")]),
    ("I – IV – V – IV", false, &[(0, ""), (5, ""), (7, ""), (5, "")]),
    ("i – VII – VI – VII", true, &[(0, "m"), (10, ""), (8, ""), (10, "")]),
    ("i – iv – v – i", true, &[(0, "m"), (5, "m"), (7, "m"), (0, "m")]),
    ("i – VI – III – VII", true, &[(0, "m"), (8, ""), (3, ""), (10, "")]),
];

/// Ritmos de la progresión.
pub const RITMOS: [&str; 4] = ["Sostenido", "Negras", "Corcheas", "Charleston"];

const LETRAS: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

/// Una progresión en la tonalidad de `tonica` (0..11): un acorde por compás de `compas` frames,
/// durante `compases` compases, con el ritmo elegido. Devuelve las notas y los acordes (inicio,
/// fin, cifrado) para la pista de acordes.
pub fn progresion(tonica: u8, cual: usize, compases: usize, compas: f64, negra: f64, ritmo: usize, fuerza: u8) -> (Vec<Note>, Vec<(u64, u64, String)>) {
    let (_, _, grados) = PROGRESIONES[cual.min(PROGRESIONES.len() - 1)];
    let (mut notas, mut acordes) = (vec![], vec![]);
    for k in 0..compases.max(1) {
        let (g, tipo) = grados[k % grados.len()];
        let raiz = (tonica as usize + g as usize) % 12;
        let nombre = format!("{}{}", LETRAS[raiz], tipo);
        let Some(tonos) = crate::acordes::notas(&nombre) else { continue };
        let (a, b) = (k as f64 * compas, (k + 1) as f64 * compas);
        acordes.push((a as u64, b as u64, nombre));
        // Golpes del compás: (desde, largo) en negras.
        let tiempos = (compas / negra).round().max(1.0) as usize;
        let golpes: Vec<(f64, f64)> = match ritmo {
            1 => (0..tiempos).map(|t| (t as f64, 0.9)).collect(),
            2 => (0..tiempos * 2).map(|t| (t as f64 * 0.5, 0.45)).collect(),
            3 => vec![(0.0, 1.4), (1.5, 0.45)],
            _ => vec![(0.0, tiempos as f64 - 0.05)],
        };
        for (i, (desde, largo)) in golpes.into_iter().enumerate() {
            let t = a + desde * negra;
            if t >= b {
                continue;
            }
            let vel = if i == 0 { fuerza.saturating_add(8).min(127) } else { fuerza };
            for &n in &tonos {
                notas.push(Note::new(t as u64, (largo * negra).min(b - t).max(16.0) as u64, n, vel));
            }
        }
    }
    (notas, acordes)
}

/// Un groove: por cada paso del compás (de `paso` negras), cuánto se corre (en pasos; positivo =
/// más tarde) y por cuánto se multiplica la fuerza.
#[derive(Clone, Debug, PartialEq)]
pub struct Groove {
    pub nombre: String,
    pub paso: f64,
    pub pasos: Vec<(f64, f32)>,
}

/// Grooves propios de QUANTUM (en semicorcheas, 16 pasos por compás de 4/4).
pub fn grooves() -> Vec<Groove> {
    let hacer = |nombre: &str, f: &dyn Fn(usize) -> (f64, f32)| Groove { nombre: nombre.into(), paso: 0.25, pasos: (0..16).map(f).collect() };
    vec![
        // Swing de corcheas al 60 %: la corchea de atrás (pasos 2, 6, 10, 14) se corre 0,4 pasos.
        hacer("Swing de corcheas (60 %)", &|k| if k % 4 == 2 { (0.4, 0.9) } else { (0.0, if k % 4 == 0 { 1.05 } else { 1.0 }) }),
        // Swing de semicorcheas al 57 %: las impares se corren 0,14 pasos.
        hacer("Swing de semicorcheas (57 %)", &|k| if k % 2 == 1 { (0.14, 0.85) } else { (0.0, 1.0) }),
        hacer("Atrás (relajado)", &|k| (0.12, if k % 4 == 0 { 1.05 } else { 0.95 })),
        hacer("Adelante (empujado)", &|k| (-0.08, if k % 4 == 0 { 1.1 } else { 0.95 })),
    ]
}

/// Saca el groove de unas notas (inicio absoluto en frames y fuerza): para cada paso del compás,
/// el corrimiento promedio respecto de la rejilla y la fuerza relativa.
pub fn sacar_groove(notas: &[(u64, u8)], paso_frames: f64, pasos_compas: usize, paso_negras: f64) -> Option<Groove> {
    if notas.len() < 2 || paso_frames < 1.0 || pasos_compas == 0 {
        return None;
    }
    let media = notas.iter().map(|n| n.1 as f64).sum::<f64>() / notas.len() as f64;
    let mut suma = vec![(0.0f64, 0.0f64, 0usize); pasos_compas];
    for &(t, v) in notas {
        let k = (t as f64 / paso_frames).round();
        let corrido = (t as f64 - k * paso_frames) / paso_frames;
        let s = &mut suma[(k as i64).rem_euclid(pasos_compas as i64) as usize];
        s.0 += corrido;
        s.1 += v as f64;
        s.2 += 1;
    }
    let pasos = suma.into_iter().map(|(c, v, n)| if n == 0 { (0.0, 1.0) } else { (c / n as f64, (v / n as f64 / media.max(1.0)) as f32) }).collect();
    Some(Groove { nombre: "Groove sacado de la región".into(), paso: paso_negras, pasos })
}

/// Groove de un audio: los ataques (`engine::find_onsets`) de `frames`, que empieza en `inicio`
/// (frames en la canción), con su fuerza según el pico de sus primeros 30 ms (el más fuerte = 127).
pub fn groove_de_audio(frames: &[[f32; 2]], inicio: u64, sr: f32, paso_frames: f64, pasos_compas: usize, paso_negras: f64) -> Option<Groove> {
    let ataques = engine::find_onsets(frames, sr, 0.5);
    let ventana = (sr * 0.03).max(1.0) as usize;
    let picos: Vec<f32> = ataques.iter().map(|&a| frames[a.min(frames.len())..(a + ventana).min(frames.len())].iter().fold(0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()))).collect();
    let maximo = picos.iter().copied().fold(0f32, f32::max).max(1e-6);
    let notas: Vec<(u64, u8)> = ataques.iter().zip(&picos).map(|(&a, &p)| (inicio + a as u64, (20.0 + 107.0 * p / maximo).round().clamp(1.0, 127.0) as u8)).collect();
    let mut g = sacar_groove(&notas, paso_frames, pasos_compas, paso_negras)?;
    g.nombre = format!("Groove sacado del audio ({} golpes)", notas.len());
    Some(g)
}

impl Groove {
    /// Dónde va una nota que empieza en `t` (frames absolutos) y con qué fuerza, con `cantidad` 0..1.
    pub fn aplicar(&self, t: u64, vel: u8, negra: f64, cantidad: f64) -> (u64, u8) {
        let paso = self.paso * negra;
        if paso < 1.0 || self.pasos.is_empty() {
            return (t, vel);
        }
        let k = (t as f64 / paso).round();
        let (corrido, fuerza) = self.pasos[(k as i64).rem_euclid(self.pasos.len() as i64) as usize];
        let destino = (k + corrido) * paso;
        let nuevo = t as f64 + (destino - t as f64) * cantidad;
        let v = vel as f32 * (1.0 + (fuerza - 1.0) * cantidad as f32);
        (nuevo.max(0.0) as u64, v.round().clamp(1.0, 127.0) as u8)
    }
}

/// Un número al azar repetible (xorshift) a partir de una semilla.
struct Azar(u64);

impl Azar {
    fn nuevo(semilla: u64) -> Self {
        Self(semilla.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    /// De 0 a 1.
    fn uno(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn si(&mut self, porciento: f64) -> bool {
        self.uno() * 100.0 < porciento
    }
    /// -1 o 1.
    fn signo(&mut self) -> i32 {
        if self.uno() < 0.5 { -1 } else { 1 }
    }
}

/// Cuánto cambia «Variar», en porcentaje de notas.
#[derive(Clone, Copy, Debug, Default)]
pub struct Variacion {
    pub tono: f64,
    pub tiempo: f64,
    pub fuerza: f64,
    pub quitar: f64,
}

/// Variar: de cada nota, con su porcentaje, cambia el tono (uno o dos grados de la escala, o
/// semitonos sin escala), el tiempo (un paso de `paso` frames antes o después, sin salir de
/// `rango`), la fuerza (hasta ±25) o la quita. Con la misma semilla sale lo mismo.
pub fn variar(notas: &[Note], v: Variacion, paso: f64, rango: (u64, u64), escala: Option<crate::escalas::Escala>, semilla: u64) -> Vec<Note> {
    let mut azar = Azar::nuevo(semilla);
    let mut fuera = Vec::with_capacity(notas.len());
    for n in notas {
        // Se sortea todo siempre, para que cambiar un porcentaje no cambie los demás.
        let (q, t, d, f) = (azar.si(v.quitar), azar.si(v.tono), azar.si(v.tiempo), azar.si(v.fuerza));
        let (grados, signo, signo_t, cuanto) = (1 + (azar.uno() * 2.0) as i32 % 2, azar.signo(), azar.signo(), azar.uno());
        if q {
            continue;
        }
        let mut m = *n;
        if t {
            let k = match escala {
                Some(e) => e.mover(n.key as i32, grados * signo),
                None => n.key as i32 + grados * signo,
            };
            m.key = k.clamp(0, 127) as u8;
        }
        if d && paso >= 1.0 {
            let a = n.start as f64 + signo_t as f64 * paso;
            if a >= rango.0 as f64 && (a as u64) < rango.1 {
                m.start = a as u64;
            }
        }
        if f {
            m.vel = (n.vel as f64 + (cuanto * 2.0 - 1.0) * 25.0).round().clamp(1.0, 127.0) as u8;
        }
        fuera.push(m);
    }
    fuera.sort_by_key(|n| (n.start, n.key));
    fuera
}

/// Estilos del relleno de batería.
pub const ESTILOS_RELLENO: [&str; 4] = ["Redoble de caja", "Tambores bajando", "Caja y tambores", "Tresillos"];
/// Largo del relleno, en tiempos.
pub const LARGOS_RELLENO: [(&str, f64); 3] = [("El último tiempo", 1.0), ("Los dos últimos tiempos", 2.0), ("El último compás", 4.0)];

/// Relleno de batería (General MIDI) que termina en `fin` (frames desde el inicio de la región) y
/// dura `tiempos` negras de `negra` frames, del estilo `estilo`, creciendo en fuerza hasta
/// `fuerza`. Con `platillo`, un crash al principio de la región (el tiempo fuerte al que llega el
/// relleno cuando la región se repite).
pub fn relleno(fin: u64, tiempos: f64, negra: f64, estilo: usize, fuerza: u8, platillo: bool) -> Vec<Note> {
    const CAJA: u8 = 38;
    const BOMBO: u8 = 36;
    const TOMS: [u8; 6] = [50, 48, 47, 45, 43, 41];
    let mut v = vec![];
    if negra < 1.0 {
        return v;
    }
    let largo = (tiempos * negra).min(fin as f64);
    let inicio = fin as f64 - largo;
    let tresillos = estilo == 3;
    let paso = if tresillos { negra / 3.0 } else { negra / 4.0 };
    let golpes = (largo / paso).round().max(1.0) as usize;
    for g in 0..golpes {
        let a = inicio + g as f64 * paso;
        // Crece de 60 % a 100 % de la fuerza.
        let vel = (fuerza as f64 * (0.6 + 0.4 * g as f64 / (golpes.max(2) - 1) as f64)).round().clamp(1.0, 127.0) as u8;
        let tom = TOMS[(g * TOMS.len() / golpes).min(TOMS.len() - 1)];
        let tecla = match estilo {
            0 => CAJA,
            1 => tom,
            // Caja en la primera mitad de cada tiempo y tambores en la segunda.
            2 => {
                let por_tiempo = (negra / paso).round() as usize;
                if g % por_tiempo < por_tiempo / 2 { CAJA } else { tom }
            }
            _ => if g % 2 == 0 { CAJA } else { tom },
        };
        v.push(Note::new(a as u64, (paso * 0.8).max(16.0) as u64, tecla, vel));
        // Bombo en cada tiempo del relleno.
        if estilo != 0 && (g as f64 * paso / negra).fract().abs() < 1e-6 {
            v.push(Note::new(a as u64, (paso * 0.8).max(16.0) as u64, BOMBO, vel));
        }
    }
    if platillo {
        v.push(Note::new(0, negra as u64, 49, fuerza));
        v.push(Note::new(0, (negra / 2.0) as u64, BOMBO, fuerza));
    }
    v.sort_by_key(|n| (n.start, n.key));
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn euclideo_tresillo_cubano() {
        // 3 en 8: x..x..x.
        let p = euclideo(3, 8, 0);
        assert_eq!(p.iter().filter(|&&x| x).count(), 3);
        assert_eq!(p, vec![true, false, false, true, false, false, true, false]);
        assert_eq!(euclideo(3, 8, 1)[1], true);
        let n = notas_euclideo(&p, 100.0, 1600, 36, 100, false);
        assert_eq!(n.iter().map(|x| x.start).collect::<Vec<_>>(), vec![0, 300, 600, 800, 1100, 1400]);
    }

    #[test]
    fn bajo_y_progresion() {
        let (notas, acordes) = progresion(0, 0, 4, 4000.0, 1000.0, 0, 90);
        assert_eq!(acordes.iter().map(|a| a.2.as_str()).collect::<Vec<_>>(), vec!["C", "G", "Am", "F"]);
        assert_eq!(notas.len(), 12);
        let b = bajo(&acordes, 1, 1000.0, 90);
        // Cuatro tiempos por acorde, raíz y quinta: Do, Sol, Do, Sol…
        assert_eq!(b.len(), 16);
        assert_eq!(b[0].key, 36);
        assert_eq!(b[1].key, 43);
        assert_eq!(b[4].key, 43); // Sol
        let swing = &grooves()[0];
        // La corchea de atrás (paso 2 de semicorcheas, en 500 a 1000 frames por negra) va a 600.
        assert_eq!(swing.aplicar(500, 100, 1000.0, 1.0), (600, 90));
        assert_eq!(swing.aplicar(0, 100, 1000.0, 1.0).0, 0);
        let sacado = sacar_groove(&[(0, 100), (600, 80), (1000, 100), (1600, 80)], 250.0, 16, 0.25).unwrap();
        assert!((sacado.pasos[2].0 - 0.4).abs() < 1e-9);
        let caminando = bajo(&acordes, 3, 1000.0, 90);
        // El último tiempo de Do va hacia Sol (una nota antes).
        assert_eq!(caminando[3].key, 42);
    }

    #[test]
    fn variar_con_semilla() {
        let notas: Vec<Note> = (0..32).map(|i| Note::new(i * 100, 90, 60, 100)).collect();
        let e = crate::escalas::Escala { raiz: 0, tipo: 0 };
        let v = Variacion { tono: 50.0, tiempo: 0.0, fuerza: 0.0, quitar: 25.0 };
        let a = variar(&notas, v, 100.0, (0, 3200), Some(e), 7);
        assert!(a == variar(&notas, v, 100.0, (0, 3200), Some(e), 7), "la misma semilla da lo mismo");
        assert!(a.len() < 32 && a.len() > 12, "{}", a.len());
        assert!(a.iter().any(|n| n.key != 60));
        assert!(a.iter().all(|n| e.tiene(n.key as i32)), "los tonos nuevos quedan en la escala");
        let nada = variar(&notas, Variacion::default(), 100.0, (0, 3200), None, 7);
        assert!(nada == notas);
    }

    #[test]
    fn relleno_al_final() {
        let r = relleno(4000, 1.0, 1000.0, 1, 100, true);
        let toms: Vec<&Note> = r.iter().filter(|n| n.start >= 3000 && n.key != 36).collect();
        assert_eq!(toms.len(), 4);
        assert!(toms[0].key > toms[3].key, "bajan");
        assert!(toms[3].vel > toms[0].vel, "crecen");
        assert!(r.iter().any(|n| n.start == 0 && n.key == 49));
        assert!(r.iter().all(|n| n.start < 4000));
    }

    #[test]
    fn groove_de_un_audio_con_swing() {
        // Clics en corcheas con swing: los de atrás llegan un tercio de paso tarde.
        let sr = 48_000.0;
        let corchea = 12_000usize; // 120 bpm
        let mut a = vec![[0f32; 2]; corchea * 16];
        for k in 0..16 {
            let t = k * corchea + if k % 2 == 1 { corchea / 3 } else { 0 };
            for i in 0..200 {
                let v = if k % 2 == 0 { 0.9 } else { 0.5 } * (1.0 - i as f32 / 200.0);
                a[t + i] = [v, v];
            }
        }
        let g = groove_de_audio(&a, 0, sr, corchea as f64, 8, 0.5).expect("groove");
        let (atras, fuerza) = g.pasos[1];
        assert!((atras - 1.0 / 3.0).abs() < 0.05, "{:?}", g.pasos);
        assert!(fuerza < g.pasos[0].1, "{:?}", g.pasos);
    }
}
