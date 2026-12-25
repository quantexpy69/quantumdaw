//! Carga un .sfz y toca notas fuera de tiempo real: dice cuánto suena cada una (para revisar
//! librerías que no suenan). Uso: `cargo run -p engine --example probar_sfz -- <archivo.sfz>`.
fn main() {
    let ruta = std::env::args().nth(1).expect("falta el .sfz");
    let s = engine::Sampler::load(std::path::Path::new(&ruta), 48000).expect("no carga");
    println!("teclas con nombre: {:?}", s.key_names.len());
    for nota in [48u8, 60, 67, 72, 79, 84, 96] {
        let mut out = vec![[0f32; 2]; 48000];
        s.render(&mut out[..512], &[(0, [0x90, nota, 100])], 48000.0, true, 0, true);
        for b in 1..90 {
            let (a, z) = (b * 512, (b + 1) * 512);
            s.render(&mut out[a..z], &[], 48000.0, true, a as u64, true);
        }
        s.render(&mut out[46080..46592], &[(0, [0x80, nota, 0])], 48000.0, true, 46080, true);
        let pico = out.iter().fold(0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
        println!("nota {nota}: pico {pico:.4}");
    }
}
