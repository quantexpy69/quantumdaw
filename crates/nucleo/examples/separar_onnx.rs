//! Prueba del separador propio: `cargo run --release -p nucleo --example separar_onnx -- <modelo.onnx> <4|6> <audio> <carpeta>`.
use std::sync::atomic::AtomicBool;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let m = nucleo::separar::modelo(&a[2]);
    let audio = engine::decode(std::path::Path::new(&a[3]), 44_100).expect("audio");
    let t = std::time::Instant::now();
    let pistas = nucleo::separar::separar_onnx(std::path::Path::new(&a[1]), &audio, m.fuentes.len(), &AtomicBool::new(false), |f| eprint!("\r{:.0} %", f * 100.0)).expect("separar");
    eprintln!("\n{:.1} s de audio en {:.1} s", audio.len() as f32 / 44_100.0, t.elapsed().as_secs_f32());
    std::fs::create_dir_all(&a[4]).unwrap();
    let mut suma = vec![[0.0f32; 2]; audio.len()];
    for (nombre, p) in m.fuentes.iter().zip(&pistas) {
        let rms = (p.iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum::<f32>() / (2 * p.len()) as f32).sqrt();
        println!("{nombre}: rms {rms:.4}");
        for (s, f) in suma.iter_mut().zip(p) {
            s[0] += f[0];
            s[1] += f[1];
        }
        let m: Vec<f32> = p.iter().flat_map(|f| [f[0], f[1]]).collect();
        project::write_wav(&std::path::Path::new(&a[4]).join(format!("{nombre}.wav")), 44_100, 2, 16, &m).unwrap();
    }
    let err = (suma.iter().zip(&audio).map(|(s, o)| (s[0] - o[0]).powi(2)).sum::<f32>() / audio.len() as f32).sqrt();
    println!("suma de las partes vs original: rms de la diferencia {err:.4}");
}
