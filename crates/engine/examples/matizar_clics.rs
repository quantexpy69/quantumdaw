//! Busca clics (saltos) que aparecen al editar: mueve las notas que empiezan entre dos tiempos y
//! compara la energía de altas frecuencias (2 ms) contra el original.
//! `cargo run --release -p engine --example matizar_clics -- voz.wav desde hasta semitonos [offset largo]`
use engine::afinacion::{self as af, Ajustes};
use std::path::Path;

fn alta(x: &[[f32; 2]], i: usize) -> f32 {
    if i < 2 {
        return 0.0;
    }
    let d = x[i][0] - 2.0 * x[i - 1][0] + x[i - 2][0];
    d * d
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sr = 48_000.0;
    let todo = engine::decode(Path::new(&a[1]), sr as u32).expect("audio");
    // Opcional: el tramo de la región (desde y largo en segundos), como lo ve Matizar.
    let audio: Vec<[f32; 2]> = match (a.get(5).and_then(|x| x.parse::<f32>().ok()), a.get(6).and_then(|x| x.parse::<f32>().ok())) {
        (Some(o), Some(l)) => todo[(o * sr) as usize..(((o + l) * sr) as usize).min(todo.len())].to_vec(),
        _ => todo,
    };
    let (desde, hasta, st): (f32, f32, f32) = (a[2].parse().unwrap(), a[3].parse().unwrap(), a[4].parse().unwrap());
    let an = af::analizar(&audio, sr);
    let mut notas = af::notas(&an);
    let mut movidas = vec![];
    for (i, n) in notas.iter_mut().enumerate() {
        let t = n.inicio as f32 * an.paso_s;
        if t >= desde && t < hasta {
            n.mover = st;
            movidas.push((i, t, n.fin as f32 * an.paso_s));
        }
    }
    println!("notas movidas: {movidas:?}");
    let reloj = std::time::Instant::now();
    let ventana_alta = |x: &[[f32; 2]], t0: f32, t1: f32| ((t0 * sr) as usize..((t1 * sr) as usize).min(x.len())).map(|i| alta(x, i)).sum::<f32>();
    let salida = af::aplicar(&audio, sr, &an, &notas, &Ajustes::default());
    if let Some(d) = std::env::var("DEPURAR_PSOLA").ok().and_then(|v| v.parse::<usize>().ok()) {
        for i in d..d + 4 {
            eprintln!("salida {i}: {:+.4} original {:+.4}", salida[i][0], audio[i][0]);
        }
        std::process::exit(0);
    }
    println!("cálculo entero ({:.1} s de audio): {:.0} ms", audio.len() as f32 / sr, reloj.elapsed().as_secs_f32() * 1000.0);
    // Tono que salió contra el pedido (la curva azul), tramo por tramo.
    let destino = af::curva_destino(&an, &notas);
    let b = af::analizar(&salida, sr);
    let mut peor = 0.0f32;
    for k in 0..destino.len().min(b.tono.len()) {
        if let (Some(d), Some(t), Some(o)) = (destino[k], b.tono[k], an.tono[k]) {
            let err = (t - d) * 100.0;
            peor = peor.max(err.abs());
            if err.abs() > 25.0 && (d - o).abs() > 0.01 {
                println!("{:.3} s: salió {:.2} y se pidió {:.2} (original {:.2}) → error {err:+.0} centésimas", k as f32 * an.paso_s, t, d, o);
            }
        }
    }
    println!("peor error de tono: {peor:.0} centésimas");
    if let Some((t0, t1)) = std::env::var("VENTANA").ok().and_then(|v| { let (a, b) = v.split_once(',')?; Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?)) }) {
        println!("altas frecuencias entre {t0} y {t1} s: editada {:.3e} original {:.3e}", ventana_alta(&salida, t0, t1), ventana_alta(&audio, t0, t1));
    }
    // Detalle alrededor del final de cada nota movida: tono pedido, salido y original, y el pico
    // de la onda (editada contra original) cada 5 ms.
    for &(i, _, fin) in &movidas {
        println!("-- final de la nota {i} ({fin:.3} s)");
        let k0 = ((fin - 0.05) / an.paso_s) as usize;
        for k in k0..(k0 + 30).min(destino.len()) {
            let (s0, s1) = ((k as f32 * an.paso_s * sr) as usize, (((k + 1) as f32 * an.paso_s * sr) as usize).min(audio.len()));
            let pico = |x: &[[f32; 2]]| x[s0..s1].iter().fold(0.0f32, |m, v| m.max(v[0].abs()));
            println!("  {:.3}: pedido {:>6} salió {:>6} original {:>6} | pico {:.3} (orig {:.3})", k as f32 * an.paso_s,
                destino[k].map_or("-".into(), |v| format!("{v:.2}")), b.tono.get(k).copied().flatten().map_or("-".into(), |v| format!("{v:.2}")), an.tono[k].map_or("-".into(), |v| format!("{v:.2}")), pico(&salida), pico(&audio));
        }
    }
    // La escucha en vivo calcula solo el tramo de una nota (40 ms antes y después): ¿sale igual que
    // ese mismo tramo del cálculo entero?
    let formantes = af::formantes_por_tramo(&an, &notas);
    let absoluto = af::absoluto_por_tramo(&an, &notas, &[]);
    let paso = an.paso_s * sr;
    for &(i, _, _) in &movidas {
        let n = &notas[i];
        let (k0, k1) = af::frase_de(&an, n.inicio, n.fin);
        let (s0, s1) = ((k0 as f32 * paso) as usize, ((k1 as f32 * paso) as usize).min(audio.len()));
        let sub = af::Analisis { paso_s: an.paso_s, tono: an.tono[k0..k1].to_vec(), energia: an.energia[k0..k1].to_vec() };
        let tramo = af::aplicar_destino_mezcla(&audio[s0..s1], sr, &sub, &destino[k0..k1], if formantes.is_empty() { &[] } else { &formantes[k0..k1] }, &absoluto[k0..k1]);
        let (mut dif, mut r) = (0.0f64, 0.0f64);
        let borde = (0.01 * sr) as usize;
        for j in borde..tramo.len().saturating_sub(borde) {
            dif += ((tramo[j][0] - salida[s0 + j][0]) as f64).powi(2);
            r += (salida[s0 + j][0] as f64).powi(2);
        }
        println!("escucha en vivo de la nota {i}: diferencia con el cálculo entero {:.3} (0 = igual)", (dif / r.max(1e-12)).sqrt());
    }
    let v = (0.002 * sr) as usize;
    let mut k = v;
    while k + v < audio.len().min(salida.len()) {
        let (mut eo, mut es, mut nivel) = (0.0f32, 0.0f32, 0.0f32);
        for i in k..k + v {
            eo += alta(&audio, i);
            es += alta(&salida, i);
            nivel += audio[i][0] * audio[i][0];
        }
        let base = eo.max(nivel * 1e-3).max(1e-7);
        if es > 3.0 * base && es > 1e-6 {
            println!("{:.4} s: clic {:.1}× (alta {:.2e} contra {:.2e})", k as f32 / sr, es / base, es, eo);
            if es / base > 20.0 {
                // La muestra con el salto más grande y las de alrededor.
                let m = (k..k + v).max_by(|&x, &y| alta(&salida, x).total_cmp(&alta(&salida, y))).unwrap_or(k);
                for i in m.saturating_sub(6)..m + 6 {
                    println!("    {:.5} ({i}): editada {:+.4} original {:+.4}", i as f32 / sr, salida[i][0], audio[i][0]);
                }
            }
        }
        k += v;
    }
}
