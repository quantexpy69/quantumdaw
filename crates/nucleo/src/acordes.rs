//! Acordes: cifrados («Am», «F#m7», «Sol7», «C/E»…), sus notas y su raíz. Sin interfaz.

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
