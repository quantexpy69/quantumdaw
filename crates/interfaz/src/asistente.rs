//! Asistente de acordes: mira los acordes que ya hay, estima la tonalidad y sugiere cuál puede venir
//! después, con su probabilidad (según cómo suelen moverse los grados en la música popular).
//! Complejidad: 0 tríadas, 1 con séptimas, 2 con colores (sus, add9, 6).

const NOTAS: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];

/// Grados de la escala mayor: (semitonos desde la tónica, tipo en tríada, nombre del grado).
const GRADOS: [(u32, &str, &str); 7] =
    [(0, "", "I"), (2, "m", "ii"), (4, "m", "iii"), (5, "", "IV"), (7, "", "V"), (9, "m", "vi"), (11, "dim", "vii°")];

/// Acordes prestados que también se sugieren: (semitonos, tipo, nombre).
const PRESTADOS: [(u32, &str, &str); 4] = [(10, "", "bVII"), (5, "m", "iv"), (2, "", "II (V/V)"), (8, "", "bVI")];

/// Desde cada grado (0..7) hacia cada grado (0..7) y luego hacia los prestados (4).
const TRANSICIONES: [[f32; 11]; 7] = [
    //  I     ii    iii   IV    V     vi    vii   bVII  iv    II    bVI
    [0.02, 0.12, 0.06, 0.25, 0.22, 0.20, 0.02, 0.05, 0.02, 0.02, 0.02], // I
    [0.10, 0.02, 0.05, 0.10, 0.45, 0.10, 0.08, 0.03, 0.02, 0.02, 0.03], // ii
    [0.10, 0.15, 0.02, 0.25, 0.10, 0.33, 0.01, 0.01, 0.01, 0.01, 0.01], // iii
    [0.28, 0.12, 0.05, 0.02, 0.30, 0.10, 0.02, 0.05, 0.04, 0.01, 0.01], // IV
    [0.50, 0.06, 0.04, 0.12, 0.02, 0.20, 0.01, 0.01, 0.01, 0.01, 0.02], // V
    [0.10, 0.22, 0.10, 0.30, 0.20, 0.02, 0.01, 0.02, 0.01, 0.01, 0.01], // vi
    [0.60, 0.02, 0.15, 0.03, 0.10, 0.08, 0.00, 0.01, 0.00, 0.00, 0.01], // vii°
];

/// (raíz 0..12, menor) de un cifrado.
fn leer(cifrado: &str) -> Option<(u32, bool)> {
    let c = cifrado.split('/').next()?.trim();
    let (r, resto) = crate::globales::raiz(c)?;
    let menor = (resto.starts_with('m') && !resto.starts_with("maj")) || resto.starts_with("min") || resto.starts_with('-') || resto.starts_with("dim") || resto.starts_with('°');
    Some((r, menor))
}

/// La tonalidad (tónica de la escala mayor relativa, 0..12) que mejor explica los acordes; y si la
/// canción parece estar en menor (empieza o termina en el vi).
pub fn tonalidad(acordes: &[String]) -> (u32, bool) {
    let leidos: Vec<(u32, bool)> = acordes.iter().filter_map(|c| leer(c)).collect();
    if leidos.is_empty() {
        return (0, false);
    }
    let mut mejor = (0u32, f32::MIN);
    for t in 0..12 {
        let mut puntos = 0.0;
        for (k, &(r, menor)) in leidos.iter().enumerate() {
            let g = GRADOS.iter().position(|g| (t + g.0) % 12 == r);
            let encaja = g.is_some_and(|g| (GRADOS[g].1 != "") == menor);
            puntos += if encaja { 2.0 } else { -1.0 };
            // El primero y el último pesan más si son la tónica (o la relativa menor).
            if (k == 0 || k + 1 == leidos.len()) && (r == t && !menor || r == (t + 9) % 12 && menor) {
                puntos += 1.0;
            }
        }
        if puntos > mejor.1 {
            mejor = (t, puntos);
        }
    }
    let t = mejor.0;
    let en_menor = leidos.first().is_some_and(|&(r, m)| m && r == (t + 9) % 12) || leidos.last().is_some_and(|&(r, m)| m && r == (t + 9) % 12);
    (t, en_menor)
}

pub fn nombre_tonalidad(t: u32, menor: bool) -> String {
    if menor { format!("{}m (relativa de {})", NOTAS[((t + 9) % 12) as usize], NOTAS[t as usize]) } else { format!("{} mayor", NOTAS[t as usize]) }
}

/// El cifrado con la complejidad pedida.
fn con_color(raiz: u32, tipo: &str, grado: usize, complejidad: u32) -> String {
    let n = NOTAS[(raiz % 12) as usize];
    let sufijo = match (complejidad, tipo, grado) {
        (0, t, _) => t.to_string(),
        (1, "dim", _) => "m7b5".into(),
        (1, "m", _) => "m7".into(),
        (1, "", 4) => "7".into(),
        (1, "", _) => "maj7".into(),
        (_, "dim", _) => "m7b5".into(),
        (_, "m", _) => "m7".into(),
        (_, "", 4) => "sus4".into(),
        (_, "", 0) => "add9".into(),
        (_, "", 3) => "6".into(),
        (_, t, _) => t.to_string(),
    };
    format!("{n}{sufijo}")
}

/// Sugerencias para después de `anteriores` (los acordes hasta ahí, en orden): (cifrado,
/// probabilidad 0..1, función). Las 8 más probables, sin repetir el último.
pub fn sugerir(anteriores: &[String], complejidad: u32) -> (Vec<(String, f32, String)>, u32, bool) {
    let (t, menor) = tonalidad(anteriores);
    let ultimo = anteriores.last().and_then(|c| leer(c));
    // Fila de transiciones: la del grado del último acorde (o de la tónica si no hay o no encaja).
    let fila: Vec<f32> = match ultimo.and_then(|(r, m)| GRADOS.iter().position(|g| (t + g.0) % 12 == r && (g.1 != "") == m)) {
        Some(g) => TRANSICIONES[g].to_vec(),
        None if anteriores.is_empty() => {
            // Para empezar: la tónica (o la relativa menor), el IV y el V.
            if menor { vec![0.10, 0.08, 0.02, 0.20, 0.12, 0.40, 0.0, 0.04, 0.0, 0.0, 0.04] } else { vec![0.45, 0.05, 0.02, 0.18, 0.12, 0.14, 0.0, 0.02, 0.0, 0.0, 0.02] }
        }
        None => TRANSICIONES[0].to_vec(),
    };
    let mut v: Vec<(String, f32, String)> = Vec::new();
    for (k, &p) in fila.iter().enumerate() {
        let (semis, tipo, funcion, grado) = if k < 7 { (GRADOS[k].0, GRADOS[k].1, GRADOS[k].2, k) } else { (PRESTADOS[k - 7].0, PRESTADOS[k - 7].1, PRESTADOS[k - 7].2, 99) };
        let raiz = (t + semis) % 12;
        // En menor, el V del vi (el acorde mayor que resuelve a la tónica menor) también suma.
        let nombre = con_color(raiz, tipo, grado, complejidad);
        if ultimo.is_some_and(|(r, m)| r == raiz && m == (tipo != "")) {
            continue;
        }
        let funcion = if menor { format!("{funcion} · en {}m", NOTAS[((t + 9) % 12) as usize]) } else { funcion.to_string() };
        v.push((nombre, p, funcion));
    }
    if menor {
        // V mayor de la tonalidad menor (E en La menor): muy usado para volver a la tónica.
        let raiz = (t + 4) % 12;
        let nombre = con_color(raiz, "", 4, complejidad);
        v.push((nombre, 0.12, format!("V de {}m", NOTAS[((t + 9) % 12) as usize])));
    }
    let total: f32 = v.iter().map(|x| x.1).sum::<f32>().max(1e-6);
    v.iter_mut().for_each(|x| x.1 /= total);
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    v.truncate(8);
    (v, t, menor)
}

/// Un acorde sonando un momento (para escucharlo antes de ponerlo): senos suaves con caída.
pub fn sonar(notas: &[u8], sr: f32) -> Vec<[f32; 2]> {
    let n = (sr * 1.4) as usize;
    let k = notas.len().max(1) as f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / sr;
            let env = (t / 0.01).min(1.0) * (-t * 2.2).exp();
            let s: f32 = notas
                .iter()
                .map(|&m| {
                    let f = 440.0 * 2f32.powf((m as f32 - 69.0) / 12.0);
                    let x = std::f32::consts::TAU * f * t;
                    x.sin() + 0.3 * (2.0 * x).sin() + 0.1 * (3.0 * x).sin()
                })
                .sum();
            let v = s / k * env * 0.35;
            [v, v]
        })
        .collect()
}

impl crate::Estado {
    /// Muestra las sugerencias para el lugar `asis_t` (según los acordes de antes).
    pub fn vista_asistente(&self, w: &crate::Ventana) {
        let mut antes: Vec<&crate::globales::Acorde> = self.acordes.iter().filter(|c| c.inicio < self.asis_t - 1e-3).collect();
        antes.sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
        let nombres: Vec<String> = antes.iter().map(|c| c.nombre.clone()).collect();
        let (v, t, menor) = sugerir(&nombres, self.asis_complejidad);
        let filas: Vec<crate::AcordeSugerido> = v.into_iter().map(|(n, p, f)| crate::AcordeSugerido { nombre: n.into(), prob: p, funcion: f.into() }).collect();
        w.set_asis_sugeridos(slint::ModelRc::new(slint::VecModel::from(filas)));
        w.set_asis_tonalidad(nombre_tonalidad(t, menor).into());
        let (k, _) = self.compas_en(self.asis_t);
        w.set_asis_despues(match nombres.last() { Some(u) => format!("después de {u}, en el compás {}", k + 1), None => format!("para empezar, en el compás {}", k + 1) }.into());
        w.set_asis_complejidad(self.asis_complejidad as i32);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn tonalidad_de_una_progresion() {
        assert_eq!(tonalidad(&s(&["C", "G", "Am", "F"])).0, 0);
        assert_eq!(tonalidad(&s(&["G", "D", "Em", "C"])).0, 7);
        let (t, menor) = tonalidad(&s(&["Am", "F", "C", "G", "Am"]));
        assert_eq!((t, menor), (0, true));
    }

    #[test]
    fn despues_del_cinco_va_la_tonica() {
        let (v, _, _) = sugerir(&s(&["C", "F", "G"]), 0);
        assert_eq!(v[0].0, "C");
        assert!(v[0].1 > 0.3);
        let (v, _, _) = sugerir(&s(&["C", "F", "G"]), 1);
        assert_eq!(v[0].0, "Cmaj7");
        assert!(v.iter().all(|x| x.0 != "G"));
    }
}
