//! Acordes: cifrados («Am», «F#m7», «Sol7», «C/E»…), sus notas y su raíz. Sin interfaz.

/// Un acorde de la pista de acordes: de `inicio` a `fin` (segundos).
#[derive(Clone, Debug, PartialEq)]
pub struct Acorde {
    pub inicio: f64,
    pub fin: f64,
    pub nombre: String,
}

/// Tipos de acorde: (sufijo, intervalos desde la raíz).
pub const TIPOS: [(&str, &[u8]); 30] = [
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
    ("5", &[0, 7]),
    ("m6", &[0, 3, 7, 9]),
    ("mmaj7", &[0, 3, 7, 11]),
    ("7sus4", &[0, 5, 7, 10]),
    ("aug7", &[0, 4, 8, 10]),
    ("madd9", &[0, 3, 7, 14]),
    ("6/9", &[0, 4, 7, 9, 14]),
    ("maj9", &[0, 4, 7, 11, 14]),
    ("m9", &[0, 3, 7, 10, 14]),
    ("7b9", &[0, 4, 7, 10, 13]),
    ("7#9", &[0, 4, 7, 10, 15]),
    ("11", &[0, 4, 7, 10, 14, 17]),
    ("m11", &[0, 3, 7, 10, 14, 17]),
    ("7#11", &[0, 4, 7, 10, 18]),
    ("13", &[0, 4, 7, 10, 14, 21]),
    ("maj13", &[0, 4, 7, 11, 14, 21]),
];

/// El nombre de cada tipo (mismo orden que `TIPOS`) y su grupo, para la lista de acordes.
pub const NOMBRES_TIPOS: [(&str, &str); 30] = [
    ("Mayor", "Tríadas"),
    ("Menor", "Tríadas"),
    ("Séptima (dominante)", "Séptimas"),
    ("Séptima mayor", "Séptimas"),
    ("Menor séptima", "Séptimas"),
    ("Semidisminuido", "Séptimas"),
    ("Disminuido", "Tríadas"),
    ("Disminuido séptima", "Séptimas"),
    ("Aumentado", "Tríadas"),
    ("Suspendido 2", "Suspendidos"),
    ("Suspendido 4", "Suspendidos"),
    ("Sexta", "Sextas"),
    ("Novena agregada", "Extendidos"),
    ("Novena", "Extendidos"),
    ("Quinta (power chord)", "Tríadas"),
    ("Menor sexta", "Sextas"),
    ("Menor con séptima mayor", "Séptimas"),
    ("Séptima suspendida 4", "Suspendidos"),
    ("Aumentado séptima", "Séptimas"),
    ("Menor novena agregada", "Extendidos"),
    ("Seis nueve", "Sextas"),
    ("Novena mayor", "Extendidos"),
    ("Menor novena", "Extendidos"),
    ("Séptima novena bemol", "Alterados"),
    ("Séptima novena aumentada", "Alterados"),
    ("Oncena", "Extendidos"),
    ("Menor oncena", "Extendidos"),
    ("Séptima oncena aumentada", "Alterados"),
    ("Trecena", "Extendidos"),
    ("Trecena mayor", "Extendidos"),
];

/// Nombres de las notas en cifrado americano y en latino (con sostenidos).
pub const CIFRADOS: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
pub const LATINOS: [&str; 12] = ["Do", "Do#", "Re", "Mib", "Mi", "Fa", "Fa#", "Sol", "Lab", "La", "Sib", "Si"];

/// Las notas (clases 0..11) de un acorde: raíz y tipo (índice en `TIPOS`).
pub fn clases(raiz: u8, tipo: usize) -> Vec<u8> {
    TIPOS.get(tipo).map_or(vec![], |t| t.1.iter().map(|i| (raiz + i) % 12).collect())
}

/// Afinación estándar de la guitarra, de la 6.ª (Mi grave) a la 1.ª (Mi agudo).
pub const AFINACION: [u8; 6] = [40, 45, 50, 55, 59, 64];

/// Una forma de tocar el acorde en la guitarra: el traste de cada cuerda (de la 6.ª a la 1.ª;
/// -1 = no se toca, 0 = al aire).
pub type Digitacion = [i8; 6];

/// Las notas MIDI que suenan con una digitación.
pub fn notas_guitarra(d: &Digitacion) -> Vec<u8> {
    d.iter().zip(AFINACION).filter(|(f, _)| **f >= 0).map(|(f, c)| c + *f as u8).collect()
}

/// Digitaciones de guitarra para el acorde (raíz 0..11 y tipo en `TIPOS`), de la más cómoda a la
/// menos, hasta `cuantas`. Se buscan en ventanas de 4 trastes (más las cuerdas al aire) por todo el
/// diapasón hasta el traste 12: el bajo es la raíz, están todas las notas (la quinta se puede
/// omitir en acordes de 4 o más), las cuerdas que suenan van seguidas y hacen falta 4 dedos o menos
/// (una cejilla cuenta como uno).
pub fn guitarra(raiz: u8, tipo: usize, cuantas: usize) -> Vec<Digitacion> {
    let Some(&(_, intervalos)) = TIPOS.get(tipo) else { return vec![] };
    let clases: Vec<u8> = intervalos.iter().map(|i| (raiz + i) % 12).collect();
    let mut unicas = clases.clone();
    unicas.sort();
    unicas.dedup();
    // Con muchas notas, la quinta (y en los de 6 notas, también la novena) puede faltar.
    let quinta = (raiz + 7) % 12;
    let novena = (raiz + 2) % 12;
    let opcionales: Vec<u8> = match unicas.len() {
        0..=3 => vec![],
        4 | 5 => vec![quinta],
        _ => vec![quinta, novena],
    };
    let mut halladas: Vec<(i32, Digitacion)> = vec![];
    for base in 0..=12i8 {
        // Lo que puede tocar cada cuerda en esta ventana.
        let mut opciones: Vec<Vec<i8>> = vec![];
        for &c in &AFINACION {
            let mut o = vec![-1i8];
            for f in std::iter::once(0).chain(base.max(1)..=base.max(1) + 3) {
                if clases.contains(&((c + f as u8) % 12)) {
                    o.push(f);
                }
            }
            o.dedup();
            opciones.push(o);
        }
        let mut d: Digitacion = [-1; 6];
        probar(&opciones, 0, &mut d, &mut |d| {
            if let Some(p) = puntaje(d, raiz, &unicas, &opcionales, base) {
                halladas.push((p, *d));
            }
        });
    }
    halladas.sort_by_key(|h| h.0);
    let mut v: Vec<Digitacion> = vec![];
    for (_, d) in halladas {
        if !v.contains(&d) {
            v.push(d);
        }
        if v.len() >= cuantas {
            break;
        }
    }
    v
}

fn probar(opciones: &[Vec<i8>], i: usize, d: &mut Digitacion, f: &mut impl FnMut(&Digitacion)) {
    if i == 6 {
        f(d);
        return;
    }
    for &x in &opciones[i] {
        d[i] = x;
        probar(opciones, i + 1, d, f);
    }
}

/// Cuánto cuesta tocar la digitación (menos es mejor), o `None` si no sirve.
fn puntaje(d: &Digitacion, raiz: u8, clases: &[u8], opcionales: &[u8], base: i8) -> Option<i32> {
    let suenan: Vec<usize> = (0..6).filter(|&i| d[i] >= 0).collect();
    if suenan.len() < 3.min(clases.len()).max(2) || suenan.len() < 4 && clases.len() > 2 {
        return None;
    }
    // Seguidas: ninguna cuerda apagada en el medio.
    let (pri, ult) = (suenan[0], *suenan.last()?);
    if suenan.len() != ult - pri + 1 {
        return None;
    }
    let notas: Vec<u8> = suenan.iter().map(|&i| (AFINACION[i] + d[i] as u8) % 12).collect();
    if notas[0] != raiz {
        return None;
    }
    if clases.iter().any(|c| !opcionales.contains(c) && !notas.contains(c)) {
        return None;
    }
    // Dedos: los trastes apretados; si el más bajo se repite, una cejilla los toma a todos.
    let apretados: Vec<i8> = suenan.iter().map(|&i| d[i]).filter(|&f| f > 0).collect();
    let min = apretados.iter().copied().min().unwrap_or(0);
    let max = apretados.iter().copied().max().unwrap_or(0);
    if max - min > 3 {
        return None;
    }
    let en_min = apretados.iter().filter(|&&f| f == min).count();
    let cejilla = en_min >= 2 && suenan.iter().filter(|&&i| d[i] >= 0 && d[i] < min).count() == 0;
    let dedos = if cejilla { apretados.len() - en_min + 1 } else { apretados.len() };
    if dedos > 4 {
        return None;
    }
    // Que no se repita la misma búsqueda desde otra ventana con los mismos trastes.
    if min > 0 && min < base.max(1) {
        return None;
    }
    let faltan = clases.iter().filter(|c| !notas.contains(c)).count() as i32;
    // Cuerdas al aire junto a trastes lejanos: estiran la mano y suenan raro.
    let al_aire = suenan.iter().filter(|&&i| d[i] == 0).count() as i32;
    let mut p = min as i32 * 3 + (max - min) as i32 * 2 + dedos as i32 + faltan * 6 + (6 - suenan.len() as i32) * 3;
    if max >= 4 {
        p += al_aire * 4;
    }
    if cejilla {
        p += 1;
    }
    Some(p)
}

/// Los acordes de una tonalidad (grados I a VII): mayor o menor natural, con su cifrado.
pub fn diatonicos(tonica: u8, menor: bool) -> Vec<(String, &'static str)> {
    let (escala, tipos, grados): ([u8; 7], [&str; 7], [&str; 7]) = if menor {
        ([0, 2, 3, 5, 7, 8, 10], ["m", "dim", "", "m", "m", "", ""], ["i", "ii°", "III", "iv", "v", "VI", "VII"])
    } else {
        ([0, 2, 4, 5, 7, 9, 11], ["", "m", "m", "", "", "m", "dim"], ["I", "ii", "iii", "IV", "V", "vi", "vii°"])
    };
    (0..7).map(|k| (format!("{}{}", CIFRADOS[((tonica + escala[k]) % 12) as usize], tipos[k]), grados[k])).collect()
}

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
        "mM7" | "m(maj7)" => "mmaj7",
        "+7" | "7#5" => "aug7",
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
pub fn raiz(s: &str) -> Option<(u32, &str)> {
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

#[cfg(test)]
mod pruebas_guitarra {
    use super::*;

    #[test]
    fn digitaciones_conocidas() {
        // Do mayor al aire: x32010.
        let c = guitarra(0, 0, 8);
        assert!(c.contains(&[-1, 3, 2, 0, 1, 0]), "{c:?}");
        // Mi menor al aire: 022000.
        assert!(guitarra(4, 1, 8).contains(&[0, 2, 2, 0, 0, 0]));
        // Fa mayor con cejilla: 133211.
        assert!(guitarra(5, 0, 12).contains(&[1, 3, 3, 2, 1, 1]), "{:?}", guitarra(5, 0, 12));
        for t in 0..TIPOS.len() {
            for r in 0..12 {
                assert!(!guitarra(r, t, 3).is_empty(), "sin digitación: {}{}", CIFRADOS[r as usize], TIPOS[t].0);
            }
        }
        assert_eq!(diatonicos(7, false)[4].0, "D");
        assert_eq!(diatonicos(9, true)[0].0, "Am");
    }
}
