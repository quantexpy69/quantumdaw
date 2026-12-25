//! Lista los saltos de tono del análisis de una grabación (para ver los «tonos falsos»):
//! `cargo run --release -p engine --example matizar_saltos -- voz.wav`.
use engine::afinacion as af;
use std::path::Path;

fn main() {
    let ruta = std::env::args().nth(1).expect("archivo");
    let sr = 48_000.0;
    let audio = engine::decode(Path::new(&ruta), sr as u32).expect("audio");
    let a = af::analizar(&audio, sr);
    let t = &a.tono;
    let mut k = 1;
    while k < t.len() {
        if let (Some(x), Some(y)) = (t[k - 1], t[k])
            && (y - x).abs() > 4.0
        {
            // Cuánto dura la excursión (hasta volver cerca de x o perder la voz).
            let mut j = k;
            while j < t.len() && t[j].is_some_and(|v| (v - x).abs() > 2.0) {
                j += 1;
            }
            let fin = if j < t.len() && t[j].is_some() { "vuelve" } else { "se corta la voz" };
            let e: f32 = a.energia[k..j.max(k + 1).min(a.energia.len())].iter().sum::<f32>() / (j.max(k + 1) - k) as f32;
            let e_antes: f32 = a.energia[k.saturating_sub(10)..k].iter().sum::<f32>() / 10.0;
            println!("{:.3} s: {x:.1} → {y:.1}, {} tramos ({fin}), energía {:.4} (antes {:.4})", k as f32 * a.paso_s, j - k, e, e_antes);
            k = j.max(k + 1);
        } else {
            k += 1;
        }
    }
}
