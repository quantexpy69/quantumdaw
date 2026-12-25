//! Mide la calidad del cambio de tono de Matizar con una grabación real:
//! `cargo run --release -p engine --example matizar_calidad -- voz.wav`.
//! Mueve todas las notas ±2 y ±5 semitonos y compara la periodicidad (1 = limpio) con la original.
use engine::afinacion::{self as af, Ajustes};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let sr = 48_000.0;
    let audio = engine::decode(Path::new(&args[1]), sr as u32).expect("audio");
    let a = af::analizar(&audio, sr);
    let base = af::periodicidad(&audio, sr);
    println!("original: periodicidad {base:.4} ({} notas)", af::notas(&a).len());
    for st in [0.01f32, 0.5, 2.0, -2.0, 5.0, -5.0] {
        let mut notas = af::notas(&a);
        notas.iter_mut().for_each(|n| n.mover = st);
        let salida = af::aplicar(&audio, sr, &a, &notas, &Ajustes::default());
        println!("{st:+.1} st: periodicidad {:.4} · temblor {:.2} centésimas", af::periodicidad(&salida, sr), af::temblor(&audio, &salida, sr, st));
    }
    println!("estela detrás de notas movidas: {:.4} (0 = idéntico)", estela(&audio, sr));
    let (o, e) = finales(&audio, sr);
    println!("final de una nota movida sola: periodicidad original {o:.4}; pozo de volumen medio {e:.3} (1 = sin cancelación)");
}

/// Mueve una nota sola (+1,5 st) y mide la periodicidad alrededor de su final (donde vuelve al
/// original): ahí se oía el «agua».
#[allow(dead_code)]
pub fn finales(audio: &[[f32; 2]], sr: f32) -> (f32, f32) {
    let a = af::analizar(audio, sr);
    let notas = af::notas(&a);
    let (mut antes, mut despues, mut n) = (0.0, 0.0, 0);
    for i in (2..notas.len().saturating_sub(2)).step_by((notas.len() / 12).max(1)) {
        let mut ns = notas.clone();
        ns[i].mover = 1.5;
        let salida = af::aplicar(audio, sr, &a, &ns, &Ajustes::default());
        let fin = (ns[i].fin as f32 * a.paso_s * sr) as usize;
        let (x0, x1) = (fin.saturating_sub((0.25 * sr) as usize), (fin + (0.25 * sr) as usize).min(audio.len()));
        if x1 <= x0 + (0.3 * sr) as usize {
            continue;
        }
        // Pozo de volumen: el menor cociente (5 ms) entre lo editado y lo original donde hay voz.
        let rms = |x: &[[f32; 2]]| (x.iter().map(|f| f[0] * f[0]).sum::<f32>() / x.len().max(1) as f32).sqrt();
        let paso = (0.005 * sr) as usize;
        let (z0, z1) = (fin.saturating_sub((0.06 * sr) as usize), (fin + (0.06 * sr) as usize).min(audio.len()));
        let mut pozo = 1.0f32;
        let mut k = z0;
        while k + paso <= z1 {
            let ro = rms(&audio[k..k + paso]);
            if ro > 0.01 {
                pozo = pozo.min(rms(&salida[k..k + paso]) / ro);
            }
            k += paso;
        }
        antes += af::periodicidad(&audio[x0..x1], sr);
        despues += pozo;
        n += 1;
    }
    (antes / n.max(1) as f32, despues / n.max(1) as f32)
}

/// Estela: mueve notas sueltas (+2 st) y mide cuánto cambió la voz que no se tocó, de 150 ms
/// después de la nota hasta la nota siguiente movible (0 = idéntico).
#[allow(dead_code)]
pub fn estela(audio: &[[f32; 2]], sr: f32) -> f32 {
    let a = af::analizar(audio, sr);
    let notas = af::notas(&a);
    let (mut dif, mut ref_) = (0.0f64, 0.0f64);
    for i in (1..notas.len().saturating_sub(3)).step_by((notas.len() / 10).max(1)) {
        let mut ns = notas.clone();
        ns[i].mover = 2.0;
        let salida = af::aplicar(audio, sr, &a, &ns, &Ajustes::default());
        let desde = ((ns[i].fin as f32 * a.paso_s + 0.15) * sr) as usize;
        let hasta = ((ns[i + 2].fin as f32 * a.paso_s) * sr) as usize;
        for k in desde..hasta.min(audio.len()) {
            dif += ((salida[k][0] - audio[k][0]) as f64).powi(2);
            ref_ += (audio[k][0] as f64).powi(2);
        }
    }
    (dif / ref_.max(1e-12)).sqrt() as f32
}
