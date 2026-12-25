//! QUANTUM Opto: compresor-nivelador óptico.
//!
//! Imita cómo trabaja una celda óptica (un panel que se ilumina con la señal y una fotorresistencia
//! que baja el volumen según cuánta luz recibe), que es lo que le da su carácter suave y «musical»:
//!
//! - **Ataque** de unos 10 ms, algo más rápido cuanto más fuerte es el golpe.
//! - **Release en dos etapas**: la primera mitad de la reducción se suelta en ~60 ms y el resto
//!   lentamente (de 0,5 a varios segundos). Esa parte lenta depende de la historia: cuanto más tiempo
//!   y más fuerte se comprimió, más tarda en soltar (la celda «se acuerda»). Un golpe aislado se
//!   recupera rápido; una frase larga y fuerte queda nivelada.
//! - **Curva estática** con rodilla ancha: unos 3:1 en «Comprimir» y unos 12:1 con rodilla más corta
//!   en «Limitar». La «Reducción» sube la señal que ilumina la celda (baja el umbral de 0 a −45 dBFS).
//! - **Énfasis de agudos** en el detector: la celda ve más los agudos (útil para voces sibilantes).
//! - **Color**: la etapa de salida a válvula satura suave y algo asimétrica (agrega 2.º armónico).
//!
//! La reducción se calcula en dB (curva estática) y luego pasa por la dinámica de la celda, así la
//! curva que se dibuja en la interfaz es exactamente la que se aplica en estado estable.

/// (nombre, mínimo, máximo, por defecto).
pub const PARAMS: [(&str, f32, f32, f32); 6] = [
    ("Reducción", 0.0, 1.0, 0.35),
    ("Ganancia dB", 0.0, 30.0, 4.0),
    ("Limitar", 0.0, 1.0, 0.0),
    ("Énfasis agudos", 0.0, 1.0, 0.0),
    ("Color", 0.0, 1.0, 0.3),
    ("Mezcla", 0.0, 1.0, 1.0),
];

/// Umbral (dBFS) según la «Reducción» (0..1).
pub fn umbral(reduccion: f32) -> f32 {
    -45.0 * reduccion.clamp(0.0, 1.0)
}

/// Ratio y ancho de rodilla (dB) de cada modo.
pub fn curva(limitar: bool) -> (f32, f32) {
    if limitar { (12.0, 6.0) } else { (3.0, 12.0) }
}

/// Reducción estática (dB, positiva) para un nivel de detector `nivel` (dBFS).
pub fn reduccion_estatica(nivel: f32, reduccion: f32, limitar: bool) -> f32 {
    let (ratio, rodilla) = curva(limitar);
    let pendiente = 1.0 - 1.0 / ratio;
    let sobre = nivel - umbral(reduccion);
    if sobre <= -rodilla / 2.0 {
        0.0
    } else if sobre < rodilla / 2.0 {
        pendiente * (sobre + rodilla / 2.0).powi(2) / (2.0 * rodilla)
    } else {
        pendiente * sobre
    }
}

/// Nivel de salida (dB) para una entrada (dB) en estado estable, con la ganancia: para la gráfica.
pub fn salida_estatica(entrada: f32, p: &[f32]) -> f32 {
    entrada - reduccion_estatica(entrada, p[0], p[2] >= 0.5) + p[1]
}

#[derive(Default)]
pub struct Opto {
    /// Detector: paso alto para el énfasis y nivel de pico (la «luz» del panel).
    hp: [f32; 2],
    previo: [f32; 2],
    luz: f32,
    /// Celdas: rápida, lenta y su memoria (0..1).
    rapida: f32,
    lenta: f32,
    memoria: f32,
}

impl Opto {
    pub fn new() -> Self {
        Self::default()
    }

    /// Procesa `buf`; devuelve la mayor reducción del bloque (dB, positiva).
    pub fn procesar(&mut self, buf: &mut [[f32; 2]], p: &[f32], sr: f32) -> f32 {
        let c = |ms: f32| (-1.0 / (ms * 0.001 * sr)).exp();
        let (reduccion, makeup, limitar) = (p[0], 10f32.powf(p[1] / 20.0), p[2] >= 0.5);
        let (enfasis, color, mezcla) = (p[3].clamp(0.0, 1.0), p[4].clamp(0.0, 1.0), p[5].clamp(0.0, 1.0));
        // Paso alto de un polo en 2 kHz: lo que se suma para el énfasis (hasta +12 dB de agudos).
        let a_hp = c(1000.0 / (std::f32::consts::TAU * 2000.0));
        let k_enfasis = enfasis * 3.0;
        let c_luz = c(20.0);
        let (rel_rapida, carga_lenta, carga_memoria, suelta_memoria) = (c(60.0), c(300.0), c(3000.0), c(10_000.0));
        // Válvula: tanh(k·x + b) − tanh(b), normalizado para que lo suave pase igual.
        let (k, b) = (1.0 + 3.0 * color, 0.15 * color);
        let (tb, norma) = (b.tanh(), k * (1.0 - b.tanh().powi(2)));
        let mut maxima = 0f32;
        for s in buf.iter_mut() {
            let mut det = 0f32;
            for ch in 0..2 {
                self.hp[ch] = a_hp * (self.hp[ch] + s[ch] - self.previo[ch]);
                self.previo[ch] = s[ch];
                det = det.max((s[ch] + k_enfasis * self.hp[ch]).abs());
            }
            // La luz sube enseguida y se apaga en ~20 ms: sigue los picos de la señal.
            self.luz = if det > self.luz { det } else { det + c_luz * (self.luz - det) };
            let nivel = 20.0 * self.luz.max(1e-6).log10();
            let objetivo = reduccion_estatica(nivel, reduccion, limitar);
            // Celda rápida: ataque ~10 ms (hasta 5 ms en saltos grandes), release 60 ms.
            if objetivo > self.rapida {
                let ms = 10.0 - 5.0 * ((objetivo - self.rapida) / 12.0).clamp(0.0, 1.0);
                self.rapida = objetivo + c(ms) * (self.rapida - objetivo);
            } else {
                self.rapida = objetivo + rel_rapida * (self.rapida - objetivo);
            }
            // Celda lenta: se carga hasta la mitad de la reducción en ~300 ms y suelta en 0,5–4 s
            // según su memoria.
            let mitad = objetivo * 0.5;
            if mitad > self.lenta {
                self.lenta = mitad + carga_lenta * (self.lenta - mitad);
            } else {
                self.lenta = mitad + c(500.0 + 3500.0 * self.memoria) * (self.lenta - mitad);
            }
            let m = (objetivo / 10.0).clamp(0.0, 1.0);
            self.memoria = m + if m > self.memoria { carga_memoria } else { suelta_memoria } * (self.memoria - m);
            let gr = self.rapida.max(self.lenta);
            maxima = maxima.max(gr);
            let g = 10f32.powf(-gr / 20.0) * makeup;
            for ch in 0..2 {
                let mojado = s[ch] * g;
                let mojado = if color > 0.001 { ((k * mojado + b).tanh() - tb) / norma } else { mojado };
                s[ch] += (mojado - s[ch]) * mezcla;
            }
        }
        if !self.rapida.is_finite() || !self.lenta.is_finite() {
            *self = Self::default();
        }
        maxima
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn seno(amp: f32, n: usize) -> Vec<[f32; 2]> {
        (0..n).map(|i| [(i as f32 * 0.05).sin() * amp; 2]).collect()
    }

    /// En estado estable baja lo que dice la curva estática.
    #[test]
    fn sigue_la_curva_estatica() {
        let sr = 48_000.0;
        let p = [0.5, 0.0, 0.0, 0.0, 0.0, 1.0];
        let mut o = Opto::new();
        let mut buf = seno(0.5, 96_000);
        let mut gr = 0.0;
        for t in buf.chunks_mut(256) {
            gr = o.procesar(t, &p, sr);
        }
        let esperada = reduccion_estatica(20.0 * 0.5f32.log10(), 0.5, false);
        assert!((gr - esperada).abs() < 0.8, "reducción {gr} dB, curva {esperada} dB");
        // −6 dBFS con umbral −22,5: 16,5 dB por encima a 3:1 → unos 11 dB.
        assert!(esperada > 10.0 && esperada < 11.5, "{esperada}");
    }

    /// Release en dos etapas: tras una frase larga suelta la mitad rápido y el resto lento; tras un
    /// golpe corto se recupera casi entero enseguida.
    #[test]
    fn release_en_dos_etapas_y_con_memoria() {
        let sr = 48_000.0;
        let p = [0.6, 0.0, 0.0, 0.0, 0.0, 1.0];
        let medir = |largo: usize| {
            let mut o = Opto::new();
            let mut buf = seno(0.7, largo);
            buf.extend(std::iter::repeat_n([0.0; 2], 9600)); // 200 ms de silencio
            let mut gr_fin = 0.0;
            let mut gr_max = 0f32;
            for t in buf.chunks_mut(240) {
                gr_fin = o.procesar(t, &p, sr);
                gr_max = gr_max.max(gr_fin);
            }
            gr_fin / gr_max
        };
        let tras_frase = medir(3 * 48_000);
        let tras_golpe = medir(2400); // 50 ms
        assert!(tras_frase > 0.3 && tras_frase < 0.55, "tras una frase queda {tras_frase} de la reducción");
        assert!(tras_golpe < tras_frase * 0.6, "tras un golpe queda {tras_golpe} (frase {tras_frase})");
    }

    #[test]
    fn limitar_aprieta_mas() {
        let (c, l) = (reduccion_estatica(-6.0, 0.5, false), reduccion_estatica(-6.0, 0.5, true));
        assert!(l > c * 1.3, "comprimir {c} dB, limitar {l} dB");
        assert_eq!(reduccion_estatica(-40.0, 0.5, false), 0.0);
    }
}
