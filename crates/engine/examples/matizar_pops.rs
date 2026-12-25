//! Busca «pops» (huecos o golpes de volumen de pocos milisegundos) que deja Matizar: compara la
//! envolvente de 1 ms de la salida contra la del original y avisa donde se van muy lejos.
//! `cargo run --release -p engine --example matizar_pops -- voz.wav semitonos`
use engine::afinacion::{self as af, Ajustes};
use std::path::Path;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let sr = 48_000.0;
    let audio = engine::decode(Path::new(&a[1]), sr as u32).expect("audio");
    // `semitonos`: mover todas; «sem»: llevar todas al semitono; «N:st»: mover solo la nota N.
    let an = af::analizar(&audio, sr);
    let mut notas = af::notas(&an);
    if a[2] == "sem" {
        af::al_semitono(&mut notas, 1.0);
    } else if let Some((i, st)) = a[2].split_once(':') {
        let i: usize = i.parse().unwrap();
        notas[i].mover = st.parse().unwrap();
        println!("nota {i}: {:.3}–{:.3} s", notas[i].inicio as f32 * an.paso_s, notas[i].fin as f32 * an.paso_s);
    } else {
        let st: f32 = a[2].parse().unwrap();
        notas.iter_mut().for_each(|n| n.mover = st);
    }
    if let Some((t0, t1)) = std::env::var("TONO").ok().and_then(|v| { let (a, b) = v.split_once(',')?; Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?)) }) {
        for k in (t0 / an.paso_s) as usize..(t1 / an.paso_s) as usize {
            println!("{:.3}: tono {:?} energía {:.4}", k as f32 * an.paso_s, an.tono[k].map(|t| (t * 10.0).round() / 10.0), an.energia[k]);
        }
    }
    let salida = af::matizar(&audio, sr, &an, &notas, &Ajustes::default(), &[], &[]);
    if let Some(r) = a.get(3) {
        // WAV flotante de 32 bits, estéreo, 48 kHz.
        let datos: Vec<u8> = salida.iter().flat_map(|f| [f[0].to_le_bytes(), f[1].to_le_bytes()]).flatten().collect();
        let mut w = Vec::new();
        w.extend(b"RIFF"); w.extend((36 + datos.len() as u32).to_le_bytes()); w.extend(b"WAVEfmt ");
        w.extend(16u32.to_le_bytes()); w.extend(3u16.to_le_bytes()); w.extend(2u16.to_le_bytes());
        w.extend(48_000u32.to_le_bytes()); w.extend((48_000u32 * 8).to_le_bytes()); w.extend(8u16.to_le_bytes()); w.extend(32u16.to_le_bytes());
        w.extend(b"data"); w.extend((datos.len() as u32).to_le_bytes()); w.extend(datos);
        std::fs::write(r, w).unwrap();
    }
    // Envolvente de 8 ms cada 2 ms (más que un período: no confunde el hueco entre pulsos) y la
    // parte grave (< 150 Hz, donde suena un «pop»).
    let grave = |x: &[[f32; 2]]| -> Vec<f32> {
        let c = 1.0 - (-std::f32::consts::TAU * 150.0 / sr).exp();
        let mut v = 0.0f32;
        x.iter().map(|f| { v += (f[0] - v) * c; v }).collect()
    };
    let (go, gs) = (grave(&audio), grave(&salida));
    let (ve, hop) = ((0.008 * sr) as usize, (0.002 * sr) as usize);
    let rms = |x: &dyn Fn(usize) -> f32, k: usize| ((k..k + ve).map(|i| x(i) * x(i)).sum::<f32>() / ve as f32).sqrt();
    let pico = audio.iter().fold(0.0f32, |m, f| m.max(f[0].abs()));
    let mut filas = vec![];
    let mut k = 0;
    while k + ve < audio.len() {
        let o = rms(&|i| audio[i][0], k);
        let s_ = rms(&|i| salida[i][0], k);
        let lo = rms(&|i| go[i], k);
        let ls = rms(&|i| gs[i], k);
        filas.push((k, o, s_, lo, ls));
        k += hop;
    }
    let mut cuenta = 0;
    for j in 20..filas.len().saturating_sub(20) {
        let (k, o, s_, lo, ls) = filas[j];
        if o < pico * 0.02 && s_ < pico * 0.02 {
            continue;
        }
        // Razón típica alrededor (±40 ms).
        let mut rs: Vec<f32> = filas[j - 20..j + 20].iter().filter(|f| f.1 > pico * 0.02).map(|f| f.2 / f.1).collect();
        if rs.len() < 10 { continue; }
        rs.sort_by(f32::total_cmp);
        let med = rs[rs.len() / 2];
        let r = s_ / o.max(1e-6);
        let grave_mal = ls > pico * 0.01 && ls > 3.0 * lo.max(pico * 0.003);
        if r < med * 0.45 || r > med * 2.2 || grave_mal {
            cuenta += 1;
            if cuenta <= 40 {
                println!("{:.3} s: razón {r:.2} (típica {med:.2}) salida {s_:.4} original {o:.4} graves {ls:.4}/{lo:.4}", k as f32 / sr);
            }
        }
    }
    println!("{cuenta} problemas");
}
