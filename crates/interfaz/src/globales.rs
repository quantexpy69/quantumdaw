//! Pistas globales del arreglo: la pista de acordes (cifrados sobre la línea de tiempo, que se
//! pueden convertir en notas) y la pista de tempo (cambios de tempo por compás).
use crate::{AcordeVista, Estado, TempoVista, TipoPista, Ventana, bpm, negras_compas};
use slint::{Model, ModelRc, SharedString, VecModel};

/// Pone `nuevo` en el modelo que muestra la ventana: fila por fila si tiene el mismo largo (con un
/// modelo nuevo Slint rearmaría los bloques y cortaría el arrastre del que se está moviendo).
pub fn poner_modelo<T: Clone + PartialEq + 'static>(actual: ModelRc<T>, nuevo: Vec<T>, fijar: impl FnOnce(ModelRc<T>)) {
    poner(actual, nuevo, fijar)
}

fn poner<T: Clone + PartialEq + 'static>(actual: ModelRc<T>, nuevo: Vec<T>, fijar: impl FnOnce(ModelRc<T>)) {
    if actual.row_count() == nuevo.len() && actual.row_count() > 0 {
        for (k, v) in nuevo.into_iter().enumerate() {
            if actual.row_data(k).as_ref() != Some(&v) {
                actual.set_row_data(k, v);
            }
        }
    } else {
        fijar(ModelRc::new(VecModel::from(nuevo)));
    }
}
use engine::{Clip, Note, Source};
use std::sync::Arc;

/// Un acorde de la pista de acordes: de `inicio` a `fin` (segundos).
#[derive(Clone, Debug, PartialEq)]
pub struct Acorde {
    pub inicio: f64,
    pub fin: f64,
    pub nombre: String,
}

/// Tipos de acorde: (sufijo, intervalos desde la raíz).
pub const TIPOS: [(&str, &[u8]); 14] = [
    ("", &[0, 4, 7]),
    ("m", &[0, 3, 7]),
    ("7", &[0, 4, 7, 10]),
    ("maj7", &[0, 4, 7, 11]),
    ("m7", &[0, 3, 7, 10]),
    ("m7b5", &[0, 3, 6, 10]),
    ("dim", &[0, 3, 6]),
    ("dim7", &[0, 3, 6, 9]),
    ("aug", &[0, 4, 8]),
    ("sus2", &[0, 2, 7]),
    ("sus4", &[0, 5, 7]),
    ("6", &[0, 4, 7, 9]),
    ("add9", &[0, 4, 7, 14]),
    ("9", &[0, 4, 7, 10, 14]),
];

/// Notas (MIDI) de un cifrado: «Am», «F#m7», «Bb», «Sol7», «Lam», «C/E»… `None` si no se entiende.
/// Las notas quedan alrededor del Do central; con bajo («/E»), el bajo va una octava abajo.
pub fn notas(cifrado: &str) -> Option<Vec<u8>> {
    let c = cifrado.trim();
    let (acorde, bajo) = match c.split_once('/') {
        Some((a, b)) => (a.trim(), Some(b.trim())),
        None => (c, None),
    };
    let (r0, resto) = raiz(acorde)?;
    let resto = match resto {
        "M" | "maj" | "mayor" => "",
        "min" | "-" | "menor" => "m",
        "maj7" | "M7" | "7M" | "Δ" => "maj7",
        "m7b5" | "ø" | "-7b5" => "m7b5",
        "°" | "o" => "dim",
        "+" => "aug",
        r => r,
    };
    let (_, intervalos) = TIPOS.iter().find(|(s, _)| *s == resto)?;
    let base = 60 + r0 as u8;
    let mut v: Vec<u8> = intervalos.iter().map(|i| base + i).collect();
    // Que no quede muy agudo: los acordes de Fa en adelante, una octava abajo.
    if r0 >= 6 {
        v.iter_mut().for_each(|n| *n -= 12);
    }
    if let Some(b) = bajo {
        let (rb, _) = raiz(b)?;
        v.insert(0, 36 + rb as u8 + if rb >= 6 { 0 } else { 12 });
    }
    Some(v)
}

/// Raíz (0 = Do) y lo que sigue. Acepta «C», «C#», «Db» y «Do», «Do#», «Reb», «Sol», «La»…
pub(crate) fn raiz(s: &str) -> Option<(u32, &str)> {
    const LATINAS: [(&str, u32); 7] = [("Sol", 7), ("Do", 0), ("Re", 2), ("Mi", 4), ("Fa", 5), ("La", 9), ("Si", 11)];
    let (mut n, mut resto) = if let Some((nombre, k)) = LATINAS.iter().find(|(n, _)| s.get(..n.len()).is_some_and(|p| p.eq_ignore_ascii_case(n))) {
        (*k as i32, &s[nombre.len()..])
    } else {
        let k = match s.chars().next()?.to_ascii_uppercase() {
            'C' => 0,
            'D' => 2,
            'E' => 4,
            'F' => 5,
            'G' => 7,
            'A' => 9,
            'B' => 11,
            _ => return None,
        };
        (k, &s[1..])
    };
    if let Some(r) = resto.strip_prefix('#').or_else(|| resto.strip_prefix('♯')) {
        (n, resto) = (n + 1, r);
    } else if let Some(r) = resto.strip_prefix('b').or_else(|| resto.strip_prefix('♭')) {
        (n, resto) = (n - 1, r);
    }
    Some((n.rem_euclid(12) as u32, resto))
}

impl Estado {
    /// Muestra las pistas globales: compases, acordes (y los usados, para elegirlos rápido) y tempo.
    pub fn refrescar_globales(&self, w: &Ventana) {
        let hasta = self.total() as f64 + 600.0;
        poner(w.get_marcas(), self.marcas(hasta), |m| w.set_marcas(m));
        let acordes: Vec<AcordeVista> = self.acordes.iter().map(|c| AcordeVista { inicio: c.inicio as f32, fin: c.fin as f32, nombre: c.nombre.as_str().into(), valido: notas(&c.nombre).is_some() }).collect();
        poner(w.get_acordes(), acordes, |m| w.set_acordes(m));
        let mut usados: Vec<SharedString> = Vec::new();
        for c in &self.acordes {
            if !usados.iter().any(|u| u.as_str() == c.nombre) {
                usados.push(c.nombre.as_str().into());
            }
        }
        usados.truncate(12);
        w.set_acordes_usados(ModelRc::new(VecModel::from(usados)));
        let tramos = self.tramos_tempo();
        let fin = hasta as f32;
        let tempos: Vec<TempoVista> = tramos
            .iter()
            .enumerate()
            .map(|(i, &(k, b))| TempoVista { inicio: self.inicio_compas(k) as f32, fin: tramos.get(i + 1).map_or(fin, |s| self.inicio_compas(s.0) as f32), bpm: b, compas: k as i32 })
            .collect();
        poner(w.get_tempos(), tempos, |m| w.set_tempos(m));
        self.refrescar_secciones(w);
    }

    // ── Tempo ──

    /// Tramos de tempo: (compás desde 0, BPM), empezando por el tempo de la canción en el compás 1.
    pub fn tramos_tempo(&self) -> Vec<(u32, f32)> {
        let mut v = vec![(0, bpm())];
        let mut cambios = self.tempos.clone();
        cambios.sort_by_key(|c| c.0);
        for (k, b) in cambios {
            if k == 0 {
                continue;
            }
            if v.last().is_some_and(|l| l.0 == k) {
                v.pop();
            }
            v.push((k, b));
        }
        v
    }

    fn dur_compas(b: f32) -> f64 {
        negras_compas() as f64 * 60.0 / b as f64
    }

    /// Dónde empieza el compás `k` (desde 0), en segundos.
    pub fn inicio_compas(&self, k: u32) -> f64 {
        let tramos = self.tramos_tempo();
        let mut t = 0.0;
        for (i, &(c, b)) in tramos.iter().enumerate() {
            let hasta = tramos.get(i + 1).map_or(u32::MAX, |s| s.0);
            if k < hasta {
                return t + (k - c) as f64 * Self::dur_compas(b);
            }
            t += (hasta - c) as f64 * Self::dur_compas(b);
        }
        t
    }

    /// Compás (desde 0) y fracción del compás en el tiempo `t` (segundos).
    pub fn compas_en(&self, t: f64) -> (u32, f64) {
        let tramos = self.tramos_tempo();
        let mut t0 = 0.0;
        for (i, &(c, b)) in tramos.iter().enumerate() {
            let d = Self::dur_compas(b);
            let fin = tramos.get(i + 1).map(|s| t0 + (s.0 - c) as f64 * d);
            if fin.is_none_or(|f| t < f) {
                let x = ((t - t0) / d).max(0.0);
                return (c + x.floor() as u32, x.fract());
            }
            t0 = fin.unwrap_or(t0);
        }
        (0, 0.0)
    }

    /// Tempo en el tiempo `t`.
    pub fn bpm_en(&self, t: f64) -> f32 {
        let (k, _) = self.compas_en(t);
        self.tramos_tempo().iter().rev().find(|c| c.0 <= k).map_or(bpm(), |c| c.1)
    }

    /// Inicio de cada compás hasta pasar `hasta` (para la regla y la rejilla).
    pub fn marcas(&self, hasta: f64) -> Vec<f32> {
        let mut v = Vec::new();
        let mut k = 0;
        loop {
            let t = self.inicio_compas(k);
            v.push(t as f32);
            if t > hasta || k > 5000 {
                break;
            }
            k += 1;
        }
        v
    }

    /// Mapa de tempo para el motor (metrónomo y efectos a tempo): (frame, BPM).
    pub fn aplicar_tempo(&self) {
        let sr = self.motor.sample_rate as f64;
        let mapa: Vec<(u64, f32)> = self.tramos_tempo().iter().map(|&(k, b)| ((self.inicio_compas(k) * sr) as u64, b)).collect();
        self.motor.tempo.store(Arc::new(mapa));
    }

    /// Mapa de tempo para el proyecto: (inicio en segundos, BPM) de cada cambio.
    pub fn mapa_tempo_proyecto(&self) -> Vec<(f64, f32)> {
        let t = self.tramos_tempo();
        if t.len() <= 1 { vec![] } else { t.iter().map(|&(k, b)| (self.inicio_compas(k), b)).collect() }
    }

    /// Lee el mapa de tempo del proyecto (los cambios caen en compases).
    pub fn cargar_tempo(&mut self, mapa: &[(f64, f32)]) {
        self.tempos.clear();
        for &(t, b) in mapa.iter().skip(1) {
            let (k, frac) = self.compas_en(t);
            let k = if frac > 0.5 { k + 1 } else { k };
            if k > 0 {
                self.tempos.push((k, b.clamp(20.0, 300.0)));
            }
        }
    }

    /// Agrega (o cambia) un cambio de tempo en el compás del tiempo `t`. Devuelve su compás.
    pub fn tempo_en(&mut self, t: f64, b: f32) -> u32 {
        let (k, frac) = self.compas_en(t);
        let k = if frac > 0.5 { k + 1 } else { k };
        if k == 0 {
            crate::fijar_bpm(b);
        } else {
            self.tempos.retain(|c| c.0 != k);
            self.tempos.push((k, b.clamp(20.0, 300.0)));
        }
        k
    }

    // ── Acordes ──

    /// Pone el acorde `nombre` en el compás del tiempo `t` (o en la zona del loop si `t` cae
    /// dentro de ella), reemplazando lo que hubiera ahí. Devuelve su índice.
    pub fn poner_acorde(&mut self, t: f64, nombre: &str, zona: Option<(f64, f64)>) -> usize {
        let (a, b) = match zona {
            Some((a, b)) if b > a && t >= a && t < b => (a, b),
            _ => {
                let (k, _) = self.compas_en(t);
                (self.inicio_compas(k), self.inicio_compas(k + 1))
            }
        };
        self.recortar_acordes(a, b, usize::MAX);
        self.acordes.push(Acorde { inicio: a, fin: b, nombre: nombre.trim().to_string() });
        self.acordes.sort_by(|x, y| x.inicio.total_cmp(&y.inicio));
        self.acordes.iter().position(|c| c.inicio == a).unwrap_or(0)
    }

    /// Deja libre `a..b` (menos el acorde `salvo`): recorta o quita lo que se superponga.
    fn recortar_acordes(&mut self, a: f64, b: f64, salvo: usize) {
        let mut nuevos = Vec::new();
        for (i, c) in std::mem::take(&mut self.acordes).into_iter().enumerate() {
            if i == salvo || c.fin <= a + 1e-6 || c.inicio >= b - 1e-6 {
                nuevos.push(c);
                continue;
            }
            if c.inicio < a {
                nuevos.push(Acorde { fin: a, ..c.clone() });
            }
            if c.fin > b {
                nuevos.push(Acorde { inicio: b, ..c });
            }
        }
        self.acordes = nuevos;
    }

    /// Al tiempo (de la rejilla de tiempos del compás) más cercano.
    pub fn al_tiempo(&self, t: f64) -> f64 {
        let (k, frac) = self.compas_en(t.max(0.0));
        let n = negras_compas() as f64;
        let ini = self.inicio_compas(k);
        let d = self.inicio_compas(k + 1) - ini;
        ini + (frac * n).round() / n * d
    }

    /// Mueve el acorde `i` para que empiece en `t` (con su largo). Devuelve su índice nuevo.
    pub fn mover_acorde(&mut self, i: usize, t: f64) -> usize {
        let Some(c) = self.acordes.get(i).cloned() else { return i };
        let largo = c.fin - c.inicio;
        let a = self.al_tiempo(t);
        self.acordes[i] = Acorde { inicio: a, fin: a + largo, ..c };
        self.recortar_acordes(a, a + largo, i);
        self.ordenar_acordes(a)
    }

    /// Estira el acorde `i`: su borde izquierdo (`izquierdo`) o derecho a `t`.
    pub fn estirar_acorde(&mut self, i: usize, izquierdo: bool, t: f64) -> usize {
        let Some(c) = self.acordes.get(i).cloned() else { return i };
        let t = self.al_tiempo(t);
        let (a, b) = if izquierdo { (t.min(c.fin - 0.05), c.fin) } else { (c.inicio, t.max(c.inicio + 0.05)) };
        self.acordes[i] = Acorde { inicio: a, fin: b, ..c };
        self.recortar_acordes(a, b, i);
        self.ordenar_acordes(a)
    }

    fn ordenar_acordes(&mut self, inicio: f64) -> usize {
        self.acordes.sort_by(|x, y| x.inicio.total_cmp(&y.inicio));
        self.acordes.iter().position(|c| (c.inicio - inicio).abs() < 1e-9).unwrap_or(0)
    }

    /// Escribe los acordes (todos, o solo el `i`) como notas en una región MIDI de la pista de
    /// instrumento `pista`. Devuelve cuántos acordes se escribieron.
    pub fn acordes_a_notas(&mut self, pista: usize, solo: Option<usize>) -> Result<usize, String> {
        let p = self.pistas.get(pista).filter(|p| p.tipo == TipoPista::Instrumento).ok_or("Elige una pista de instrumento para escribir los acordes")?;
        let _ = p;
        let elegidos: Vec<Acorde> = match solo {
            Some(i) => self.acordes.get(i).cloned().into_iter().collect(),
            None => self.acordes.clone(),
        };
        let sr = self.motor.sample_rate as f64;
        let utiles: Vec<(Acorde, Vec<u8>)> = elegidos.into_iter().filter_map(|c| notas(&c.nombre).map(|n| (c, n))).collect();
        if utiles.is_empty() {
            return Err("No hay acordes que se entiendan (por ejemplo «C», «Am», «F#m7», «Sol7»)".into());
        }
        let inicio = (utiles[0].0.inicio * sr) as u64;
        let fin = (utiles.iter().map(|(c, _)| c.fin).fold(0.0, f64::max) * sr) as u64;
        let mut nuevas = Vec::new();
        for (c, ns) in &utiles {
            let (a, b) = ((c.inicio * sr) as u64 - inicio, (c.fin * sr) as u64 - inicio);
            for &k in ns {
                nuevas.push(Note { start: a, len: (b - a).saturating_sub((0.01 * sr) as u64).max(1), key: k, vel: 90, gain: 100, attack: 0 });
            }
        }
        let clips = &mut self.pistas[pista].clips;
        let r = clips.iter().position(|c| c.start > inicio).unwrap_or(clips.len());
        clips.insert(r, Clip::new(Source::Midi(Arc::new(nuevas)), inicio, fin - inicio));
        self.seleccion = Some((pista, r));
        self.marcadas.clear();
        self.refrescar_pista(pista);
        self.reconstruir_grafo();
        Ok(utiles.len())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cifrados() {
        assert_eq!(notas("C"), Some(vec![60, 64, 67]));
        assert_eq!(notas("Am"), Some(vec![57, 60, 64]));
        assert_eq!(notas("Lam"), Some(vec![57, 60, 64]));
        assert_eq!(notas("F#m7"), Some(vec![54, 57, 61, 64]));
        assert_eq!(notas("Sol7"), Some(vec![55, 59, 62, 65]));
        assert_eq!(notas("Bb"), Some(vec![58, 62, 65]));
        assert_eq!(notas("C/E"), Some(vec![52, 60, 64, 67]));
        assert_eq!(notas("Do#dim"), Some(vec![61, 64, 67]));
        assert_eq!(notas("hola"), None);
    }
}
