//! Mide cuánto tarda en leerse una canción y cada instrumento sampleado o plugin.
//! `cargo run --release -p nucleo --example medir_abrir -- <carpeta de la canción>`
use std::time::Instant;

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("carpeta"));
    let p = project::Project::load(&dir).expect("canción");
    for t in &p.tracks {
        let t0 = Instant::now();
        match nucleo::cancion::instrumento(&t.instrument) {
            nucleo::cancion::Instrumento::Sfz(ruta, _) => {
                let r = engine::Sampler::load(&ruta, 48_000);
                println!("{:<35} sfz {:>6.2} s {}", t.name, t0.elapsed().as_secs_f64(), r.is_ok());
            }
            nucleo::cancion::Instrumento::Plugin(c) => {
                let r = engine::Fx::desde_clave(&c, 48_000);
                println!("{:<35} plugin {:>6.2} s {}", t.name, t0.elapsed().as_secs_f64(), r.is_some());
            }
            _ => {}
        }
    }
    let t0 = Instant::now();
    let a = nucleo::cancion::abrir(&dir, 48_000).expect("abrir");
    println!("abrir completo: {:.2} s, {} pistas", t0.elapsed().as_secs_f64(), a.pistas.len());
}
