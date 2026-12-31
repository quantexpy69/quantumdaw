//! Carga un .sfz y toca todas las teclas fuera de tiempo real, flojo, medio y fuerte: dice cuánto
//! suena cada una y cuánto tarda en apagarse (para revisar librerías que no suenan o incompletas).
//! Uso: `cargo run --release -p engine --example probar_sfz -- <archivo.sfz>`.
fn main() {
    let ruta = std::env::args().nth(1).expect("falta el .sfz");
    let t = std::time::Instant::now();
    let s = engine::Sampler::load(std::path::Path::new(&ruta), 48000).expect("no carga");
    println!("cargada en {} ms", t.elapsed().as_millis());
    let mut reloj = 0u64;
    for nota in 0..128u8 {
        let mut picos = [0f32; 3];
        let mut dura = 0.0;
        for (pico, vel) in picos.iter_mut().zip([20u8, 70, 120]) {
            for b in 0..188 {
                let mut out = [[0f32; 2]; 512];
                let ev = [(0, [0x90, nota, vel])];
                s.render(&mut out, if b == 0 { &ev } else { &[] }, 48000.0, true, reloj, false);
                reloj += 512;
                let p = out.iter().fold(0f32, |m, f| m.max(f[0].abs()).max(f[1].abs()));
                *pico = pico.max(p);
                if p > 0.001 {
                    dura = (b + 1) as f32 * 512.0 / 48000.0;
                }
            }
        }
        if picos.iter().any(|p| *p > 0.0) {
            let nombre = s.key_names.iter().find(|k| k.0 == nota).map_or("", |k| k.1.as_str());
            println!("nota {nota:3}: {:.3} {:.3} {:.3}  {dura:.1} s  {nombre}", picos[0], picos[1], picos[2]);
        }
    }
}
