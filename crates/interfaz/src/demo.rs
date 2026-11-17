//! Demo sintetizada: ocho compases a 120 BPM en La menor, seis pistas (batería, bajo, pad y melodía).

/// Generador de ruido sencillo y repetible.
struct Ruido(u32);
impl Ruido {
    fn siguiente(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

/// Demo de 8 compases a 120 BPM en La menor: seis pistas sintetizadas.
pub fn demo(sr: u32) -> Vec<(String, Vec<[f32; 2]>)> {
    let sr_f = sr as f32;
    let tiempo = sr_f * 0.5; // una negra a 120 BPM
    let largo = (tiempo * 32.0) as usize; // 8 compases de 4/4
    let tau = std::f32::consts::TAU;
    let nota = |n: i32| 440.0 * 2f32.powf((n - 69) as f32 / 12.0);
    // Acordes por compás (raíz MIDI): Am F C G, dos veces.
    let raices = [57, 53, 48, 55, 57, 53, 48, 55];
    let mayor = |raiz: i32| if raiz == 57 { [0, 3, 7] } else { [0, 4, 7] };
    let mut pistas: Vec<(String, Vec<[f32; 2]>)> = Vec::new();

    // Bombo: seno con caída de afinación en cada tiempo.
    let mut v = vec![[0f32; 2]; largo];
    for golpe in 0..32 {
        let ini = (golpe as f32 * tiempo) as usize;
        let mut fase = 0f32;
        for k in 0..(sr_f * 0.35) as usize {
            let t = k as f32 / sr_f;
            fase += tau * (45.0 + 90.0 * (-t * 30.0).exp()) / sr_f;
            let s = fase.sin() * (-t * 9.0).exp() * 0.9;
            if let Some(m) = v.get_mut(ini + k) {
                *m = [m[0] + s, m[1] + s];
            }
        }
    }
    pistas.push(("Bombo".into(), v));

    // Caja: ruido y tono en los tiempos 2 y 4.
    let mut v = vec![[0f32; 2]; largo];
    let mut r = Ruido(7);
    for golpe in (1..32).step_by(2) {
        let ini = (golpe as f32 * tiempo) as usize;
        for k in 0..(sr_f * 0.22) as usize {
            let t = k as f32 / sr_f;
            let s =
                (r.siguiente() * 0.55 + (tau * 190.0 * t).sin() * 0.35) * (-t * 18.0).exp() * 0.7;
            if let Some(m) = v.get_mut(ini + k) {
                *m = [m[0] + s, m[1] + s];
            }
        }
    }
    pistas.push(("Caja".into(), v));

    // Charles: ruido agudo y corto en corcheas, un poco a la derecha.
    let mut v = vec![[0f32; 2]; largo];
    let mut r = Ruido(99);
    for golpe in 0..64 {
        let ini = (golpe as f32 * tiempo / 2.0) as usize;
        let (mut previo, fuerza) = (0f32, if golpe % 2 == 0 { 0.32 } else { 0.2 });
        for k in 0..(sr_f * 0.05) as usize {
            let t = k as f32 / sr_f;
            let n = r.siguiente();
            let agudo = n - previo; // paso alto simple
            previo = n;
            let s = agudo * (-t * 70.0).exp() * fuerza;
            if let Some(m) = v.get_mut(ini + k) {
                *m = [m[0] + s * 0.8, m[1] + s];
            }
        }
    }
    pistas.push(("Charles".into(), v));

    // Bajo: diente de sierra suave (cinco armónicos) en corcheas sobre la raíz.
    let mut v = vec![[0f32; 2]; largo];
    for (compas, &raiz) in raices.iter().enumerate() {
        let f = nota(raiz - 24);
        for corchea in 0..8 {
            let ini = ((compas * 8 + corchea) as f32 * tiempo / 2.0) as usize;
            for k in 0..(tiempo / 2.0 * 0.9) as usize {
                let t = k as f32 / sr_f;
                let s: f32 = (1..=5)
                    .map(|h| (tau * f * h as f32 * t).sin() / h as f32)
                    .sum::<f32>()
                    * (-t * 5.0).exp()
                    * 0.35;
                if let Some(m) = v.get_mut(ini + k) {
                    *m = [m[0] + s, m[1] + s];
                }
            }
        }
    }
    pistas.push(("Bajo".into(), v));

    // Pad: el acorde de cada compás, abierto en estéreo, con entrada y salida suaves.
    let mut v = vec![[0f32; 2]; largo];
    let compas_len = (tiempo * 4.0) as usize;
    for (compas, &raiz) in raices.iter().enumerate() {
        let ini = compas * compas_len;
        for (j, &int) in mayor(raiz).iter().enumerate() {
            let f = nota(raiz + int);
            let lado = [0.3, 0.5, 0.7][j];
            for k in 0..compas_len {
                let t = k as f32 / sr_f;
                let env = (k as f32 / (sr_f * 0.3)).min(1.0)
                    * ((compas_len - k) as f32 / (sr_f * 0.3)).min(1.0);
                let s = ((tau * f * t).sin() + (tau * f * 1.003 * t).sin() * 0.5) * env * 0.09;
                let m = &mut v[ini + k];
                *m = [m[0] + s * (1.0 - lado), m[1] + s * lado];
            }
        }
    }
    pistas.push(("Pad".into(), v));

    // Melodía: arpegio en semicorcheas con onda triangular.
    let mut v = vec![[0f32; 2]; largo];
    for (compas, &raiz) in raices.iter().enumerate() {
        let tonos = mayor(raiz);
        for paso in 0..16 {
            let n = raiz + 12 + tonos[paso % 3] + if paso % 8 >= 6 { 12 } else { 0 };
            let f = nota(n);
            let ini = ((compas * 16 + paso) as f32 * tiempo / 4.0) as usize;
            for k in 0..(tiempo / 4.0 * 0.95) as usize {
                let t = k as f32 / sr_f;
                let fase = (f * t).fract();
                let tri = 4.0 * (fase - 0.5).abs() - 1.0;
                let s = tri * (-t * 9.0).exp() * 0.22;
                if let Some(m) = v.get_mut(ini + k) {
                    *m = [m[0] + s * 0.6, m[1] + s];
                }
            }
        }
    }
    pistas.push(("Melodía".into(), v));
    pistas
}
