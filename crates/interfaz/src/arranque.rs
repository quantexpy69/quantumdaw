//! Pantalla de carga: mientras el motor de audio abre en otro hilo, la ventana de carga se dibuja y
//! su barra avanza; cuando el motor está listo se arma la interfaz y la pantalla de carga se cierra.

/// Trazo relleno de una onda de audio de `ancho` × `alto` píxeles: golpes con ataque y caída sobre
/// una vibración, simétrica arriba y abajo, como un clip de una canción.
pub fn onda(ancho: f32, alto: f32) -> String {
    let n = (ancho / 2.0) as usize;
    let medio = alto / 2.0;
    // Golpes: (posición de 0 a 1, fuerza).
    let golpes = [(0.02, 0.55), (0.12, 0.9), (0.22, 0.6), (0.30, 1.0), (0.41, 0.7), (0.50, 0.95), (0.58, 0.5), (0.66, 0.85), (0.75, 1.0), (0.84, 0.65), (0.92, 0.8)];
    let mut semilla: u32 = 0x1234_5678;
    let mut amplitudes = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let mut env: f32 = 0.08;
        for &(p, f) in &golpes {
            let d = t - p;
            if d >= 0.0 {
                env = env.max(f * (-d * 22.0).exp());
            } else {
                env = env.max(f * (d * 120.0).exp());
            }
        }
        semilla ^= semilla << 13;
        semilla ^= semilla >> 17;
        semilla ^= semilla << 5;
        let ruido = 0.55 + 0.45 * (semilla % 1000) as f32 / 1000.0;
        let vibra = 0.75 + 0.25 * (t * 190.0).sin().abs();
        // Bordes suaves a los costados.
        let borde = (t * 30.0).min((1.0 - t) * 30.0).min(1.0);
        amplitudes.push((env * ruido * vibra * borde * 1.3).min(1.0) * (medio - 2.0));
    }
    let x = |i: usize| i as f32 * ancho / n as f32;
    let mut s = format!("M 0 {medio:.1}");
    for (i, a) in amplitudes.iter().enumerate() {
        s += &format!(" L {:.1} {:.1}", x(i), medio - a);
    }
    for (i, a) in amplitudes.iter().enumerate().rev() {
        s += &format!(" L {:.1} {:.1}", x(i), medio + a);
    }
    s + " Z"
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn onda_dentro_del_recuadro() {
        let s = super::onda(560.0, 120.0);
        assert!(s.starts_with("M 0 60.0") && s.ends_with('Z'));
        let ys: Vec<f32> = s.split(' ').collect::<Vec<_>>().chunks(3).filter(|c| c.len() == 3 && c[0] == "L").map(|c| c[2].parse().unwrap()).collect();
        assert!(ys.iter().all(|&y| (0.0..=120.0).contains(&y)));
        assert!(ys.iter().any(|&y| y < 15.0), "tiene golpes fuertes");
    }
}
