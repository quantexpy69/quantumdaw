//! Procesos offline sobre audio: time-stretch (WSOLA) y cambio de tono.
use crate::io::resample_by;

pub fn peak(frames: &[[f32; 2]]) -> f32 {
    frames.iter().fold(0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()))
}

/// Estira el audio por `factor` (> 1 más largo) conservando el tono, con WSOLA: cada ventana se
/// toma de la posición (dentro de una tolerancia) que mejor continúa la forma de onda anterior.
pub fn stretch(input: &[[f32; 2]], factor: f64) -> Vec<[f32; 2]> {
    const N: usize = 2048;
    const HS: usize = N / 2;
    const TOL: usize = 512;
    let out_len = (input.len() as f64 * factor) as usize;
    if input.len() < N * 2 || (factor - 1.0).abs() < 1e-4 {
        return resample_by(input, 1.0 / factor);
    }
    let win: Vec<f32> = (0..N).map(|i| (std::f32::consts::PI * i as f32 / N as f32).sin().powi(2)).collect();
    let mono = |i: usize| input.get(i).map_or(0.0, |s| s[0] + s[1]);
    let corr = |a: usize, b: usize| (0..HS).step_by(4).map(|j| mono(a + j) * mono(b + j)).sum::<f32>();
    let (mut out, mut norm) = (vec![[0f32; 2]; out_len + N], vec![0f32; out_len + N]);
    let (ha, last) = (HS as f64 / factor, input.len() - N);
    let mut prev = 0;
    for k in 0..=out_len / HS {
        let nominal = ((k as f64 * ha) as usize).min(last);
        let best = match k {
            0 => 0,
            _ => (nominal.saturating_sub(TOL)..=(nominal + TOL).min(last)).step_by(8).map(|c| (c, corr(prev + HS, c))).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(nominal, |b| b.0),
        };
        for (j, w) in win.iter().enumerate() {
            let (s, o) = (input[best + j], k * HS + j);
            out[o] = [out[o][0] + s[0] * w, out[o][1] + s[1] * w];
            norm[o] += w;
        }
        prev = best;
    }
    out.truncate(out_len);
    out.iter_mut().zip(norm).filter(|(_, n)| *n > 1e-3).for_each(|(o, n)| *o = [o[0] / n, o[1] / n]);
    out
}

/// Transpone `semitones` sin cambiar la duración: estira y vuelve a remuestrear.
pub fn pitch_shift(input: &[[f32; 2]], semitones: f32) -> Vec<[f32; 2]> {
    let ratio = 2f64.powf(semitones as f64 / 12.0);
    let mut out = resample_by(&stretch(input, ratio), ratio);
    out.resize(input.len(), [0.0; 2]);
    out
}

/// Estima el tempo (BPM, 70–180) por autocorrelación de la envolvente de ataques.
pub fn detect_bpm(frames: &[[f32; 2]], sr: f32) -> Option<f32> {
    const HOP: usize = 256;
    let energy: Vec<f32> = frames.chunks(HOP).map(|c| (c.iter().map(|s| s[0] * s[0] + s[1] * s[1]).sum::<f32>() / c.len() as f32 + 1e-9).ln()).collect();
    let onset: Vec<f32> = energy.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
    let rate = sr / HOP as f32;
    let lag = |bpm: f32| (rate * 60.0 / bpm).round() as usize;
    let (lo, hi) = (lag(180.0), lag(70.0));
    if onset.len() < hi * 4 {
        return None;
    }
    let ac = |l: usize| onset.iter().zip(&onset[l..]).map(|(a, b)| a * b).sum::<f32>() / (onset.len() - l) as f32;
    // Preferencia perceptual (log-normal centrada en 120 BPM) para decidir entre octavas (70 o 140).
    let score = |l: usize| {
        let octaves = (rate * 60.0 / l as f32 / 120.0).log2();
        ac(l) * (-0.5 * octaves * octaves).exp()
    };
    let best = (lo..=hi).max_by(|&a, &b| score(a).total_cmp(&score(b)))?;
    // Interpolación parabólica alrededor del máximo para afinar el tempo.
    let (y0, y1, y2) = (score(best - 1), score(best), score(best + 1));
    let d = 0.5 * (y0 - y2) / (y0 - 2.0 * y1 + y2).min(-1e-9);
    Some(rate * 60.0 / (best as f32 + d.clamp(-0.5, 0.5)))
}

/// Picos: el máximo de cada ventana de 50 ms que supera `thresh` (lineal), como posiciones en frames.
pub fn find_peaks(frames: &[[f32; 2]], sr: f32, thresh: f32) -> Vec<usize> {
    let win = (sr * 0.05) as usize;
    frames
        .chunks(win.max(1))
        .enumerate()
        .filter_map(|(k, c)| {
            let (i, v) = c.iter().enumerate().map(|(i, s)| (i, s[0].abs().max(s[1].abs()))).max_by(|a, b| a.1.total_cmp(&b.1))?;
            (v >= thresh).then_some(k * win + i)
        })
        .collect()
}

/// Ataques (transientes): posiciones en frames donde la energía sube de golpe. `sensibilidad` 0–1
/// (más alta = más cortes). Separación mínima de 60 ms y nada por debajo de -50 dBFS.
pub fn find_onsets(frames: &[[f32; 2]], sr: f32, sensibilidad: f32) -> Vec<usize> {
    const HOP: usize = 256;
    let energia: Vec<f32> = frames.chunks(HOP).map(|c| c.iter().map(|s| s[0] * s[0] + s[1] * s[1]).sum::<f32>() / c.len() as f32).collect();
    let log: Vec<f32> = energia.iter().map(|e| (e + 1e-10).ln()).collect();
    let flujo: Vec<f32> = (0..log.len()).map(|k| if k == 0 { 0.0 } else { (log[k] - log[k - 1]).max(0.0) }).collect();
    let (minimo, piso) = (((sr * 0.06) as usize / HOP).max(1), 10f32.powf(-50.0 / 10.0));
    let factor = 1.5 + (1.0 - sensibilidad.clamp(0.0, 1.0)) * 3.0;
    let mut out: Vec<usize> = vec![];
    for k in 1..flujo.len().saturating_sub(1) {
        let (a, b) = (k.saturating_sub(8), (k + 9).min(flujo.len()));
        let media = flujo[a..b].iter().sum::<f32>() / (b - a) as f32;
        let es_pico = flujo[k] >= flujo[k - 1] && flujo[k] > flujo[k + 1];
        if es_pico && flujo[k] > media * factor + 0.5 && energia[k] > piso && out.last().is_none_or(|&u| k * HOP >= u + minimo * HOP) {
            out.push((k * HOP).saturating_sub(HOP / 2));
        }
    }
    out
}

/// Tramos de silencio (frames inicio–fin) por debajo de `thresh_db` durante al menos `min_ms`.
pub fn find_silences(frames: &[[f32; 2]], sr: f32, thresh_db: f32, min_ms: f32) -> Vec<(usize, usize)> {
    let win = (sr * 0.01) as usize;
    let thresh = 10f32.powf(thresh_db / 20.0);
    let (mut out, mut start) = (vec![], None);
    for (k, c) in frames.chunks(win.max(1)).enumerate() {
        let quiet = c.iter().all(|s| s[0].abs().max(s[1].abs()) < thresh);
        match (quiet, start) {
            (true, None) => start = Some(k * win),
            (false, Some(a)) => {
                out.push((a, k * win));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(a) = start {
        out.push((a, frames.len()));
    }
    out.retain(|(a, b)| (b - a) as f32 >= sr * min_ms / 1000.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bpm_of_click_track() {
        let sr = 48_000.0;
        for bpm in [96.0, 120.0, 140.0] {
            let beat = (sr * 60.0 / bpm) as usize;
            let frames: Vec<[f32; 2]> = (0..beat * 24).map(|i| if i % beat < 400 { [0.8, 0.8] } else { [0.0; 2] }).collect();
            let found = detect_bpm(&frames, sr).unwrap();
            assert!((found - bpm).abs() < 1.5, "{bpm} → {found}");
            assert!(find_peaks(&frames, sr, 0.5).len() >= 24);
            assert!(find_silences(&frames, sr, -60.0, 100.0).len() >= 20);
            let golpes = find_onsets(&frames, sr, 0.5);
            // 24 golpes; el del instante 0 no tiene nada antes con qué compararse.
            assert!((23..=24).contains(&golpes.len()), "{} golpes", golpes.len());
            assert!(golpes.iter().all(|g| g % beat < 400 || g % beat > beat - 400), "golpes fuera de lugar");
        }
    }
}

/// Semitonos de una curva (frame, semitonos) en el frame `f`, interpolando entre puntos.
pub fn tono_en(curva: &[(u64, f32)], f: u64) -> f32 {
    match curva.iter().position(|p| p.0 > f) {
        None => curva.last().map_or(0.0, |p| p.1),
        Some(0) => curva[0].1,
        Some(k) => {
            let (a, b) = (curva[k - 1], curva[k]);
            let x = (f - a.0) as f32 / (b.0 - a.0).max(1) as f32;
            a.1 + (b.1 - a.1) * x
        }
    }
}

/// Cambia el tono de `input` siguiendo `curva` (frames del propio audio, semitonos), sin cambiar la
/// duración. Los tramos de tono parejo se procesan enteros (sin costuras) y los que cambian, en
/// pasos de 0,1 semitonos; entre tramos hay un fundido cruzado corto.
pub fn curva_de_tono(input: &[[f32; 2]], curva: &[(u64, f32)]) -> Vec<[f32; 2]> {
    const MIN: usize = 2048;
    const FUNDIDO: usize = 1024;
    const MARGEN: usize = 8192;
    let n = input.len();
    if n == 0 || curva.iter().all(|p| p.1.abs() < 0.01) {
        return input.to_vec();
    }
    // Tramos de tono parejo (cuantizado a 0,1 semitonos), de al menos MIN frames.
    let q = |f: usize| (tono_en(curva, f as u64) * 10.0).round() / 10.0;
    let mut tramos: Vec<(usize, usize, f32)> = Vec::new();
    let mut a = 0;
    let mut actual = q(0);
    let mut f = 256;
    while f < n {
        let v = q(f);
        if (v - actual).abs() >= 0.05 && f - a >= MIN {
            tramos.push((a, f, actual));
            a = f;
            actual = v;
        }
        f += 256;
    }
    tramos.push((a, n, actual));
    let mut out = vec![[0f32; 2]; n];
    let mut peso = vec![0f32; n];
    for &(a, b, st) in &tramos {
        // Con margen a los lados (el estirado necesita contexto) y el fundido de entrada y salida.
        let (ia, ib) = (a.saturating_sub(MARGEN), (b + MARGEN).min(n));
        let hecho = if st.abs() < 0.01 { input[ia..ib].to_vec() } else { pitch_shift(&input[ia..ib], st) };
        let (oa, ob) = (a.saturating_sub(FUNDIDO / 2), (b + FUNDIDO / 2).min(n));
        for i in oa..ob {
            let g_in = if a == 0 { 1.0 } else { ((i as f32 - (a as f32 - FUNDIDO as f32 / 2.0)) / FUNDIDO as f32).clamp(0.0, 1.0) };
            let g_out = if b == n { 1.0 } else { (((b as f32 + FUNDIDO as f32 / 2.0) - i as f32) / FUNDIDO as f32).clamp(0.0, 1.0) };
            let g = (g_in.min(g_out) * std::f32::consts::FRAC_PI_2).sin();
            if let Some(s) = hecho.get(i - ia) {
                out[i] = [out[i][0] + s[0] * g, out[i][1] + s[1] * g];
                peso[i] += g * g;
            }
        }
    }
    // Potencia constante en los cruces.
    for (o, w) in out.iter_mut().zip(peso) {
        if w > 1e-4 {
            let k = 1.0 / w.sqrt();
            *o = [o[0] * k, o[1] * k];
        }
    }
    out
}

#[cfg(test)]
mod pruebas_curva {
    use super::*;

    /// Frecuencia dominante aproximada por cruces por cero.
    fn frecuencia(x: &[[f32; 2]], sr: f32) -> f32 {
        let cruces = x.windows(2).filter(|w| w[0][0] <= 0.0 && w[1][0] > 0.0).count();
        cruces as f32 / (x.len() as f32 / sr)
    }

    #[test]
    fn sube_una_octava_a_mitad() {
        let sr = 48_000.0;
        let x: Vec<[f32; 2]> = (0..96_000).map(|i| { let v = (std::f32::consts::TAU * 220.0 * i as f32 / sr).sin() * 0.5; [v, v] }).collect();
        let y = curva_de_tono(&x, &[(0, 0.0), (47_000, 0.0), (49_000, 12.0)]);
        assert_eq!(y.len(), x.len());
        let antes = frecuencia(&y[8_000..40_000], sr);
        let despues = frecuencia(&y[60_000..90_000], sr);
        assert!((antes - 220.0).abs() < 10.0, "antes {antes}");
        assert!((despues - 440.0).abs() < 25.0, "después {despues}");
    }
}
