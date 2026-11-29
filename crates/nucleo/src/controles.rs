//! MIDI Learn: perillas y faders del teclado MIDI asignados a lo que se quiera mover. Sin interfaz.
//!
//! Cada asignación es (número de control CC, destino). Destinos:
//! - `vol:i` y `pan:i`: volumen o panorama de la pista `i` (`-1` = el Master);
//! - `fx:i:f:k`: el parámetro `k` del efecto `f` de la cadena de la pista `i` (`-1` = el Master).
//!
//! Los controles asignados no llegan a los instrumentos (el motor los separa con
//! `engine::tomar_controles`).
use crate::pista::Pista;
use engine::{Fx, MidiEvent, Params};
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Controles {
    pub lista: Vec<(u8, String)>,
    /// Destino que espera la próxima perilla que se mueva.
    pub aprendiendo: Option<String>,
}

impl Controles {
    pub fn nuevo(lista: Vec<(u8, String)>) -> Self {
        let c = Self { lista, aprendiendo: None };
        c.tomar();
        c
    }

    /// Le dice al motor qué controles maneja QUANTUM.
    pub fn tomar(&self) {
        engine::tomar_controles(self.lista.iter().map(|c| c.0));
    }

    /// La próxima perilla que se mueva queda en `destino`.
    pub fn aprender(&mut self, destino: String) {
        self.aprendiendo = Some(destino);
    }

    pub fn olvidar(&mut self, destino: &str) {
        self.lista.retain(|(_, d)| d != destino);
        self.tomar();
    }

    /// El control asignado a un destino (si hay).
    pub fn de(&self, destino: &str) -> Option<u8> {
        self.lista.iter().find(|(_, d)| d == destino).map(|c| c.0)
    }

    /// Las asignaciones de la pista `i` (`-1` = Master).
    pub fn de_pista(&self, i: i32) -> Vec<(u8, String)> {
        self.lista.iter().filter(|(_, d)| d.split(':').nth(1).and_then(|x| x.parse::<i32>().ok()) == Some(i)).cloned().collect()
    }

    /// Cambia los números de pista de los destinos (al borrar o mover pistas); `None` los quita.
    pub fn remapear(&mut self, f: impl Fn(usize) -> Option<usize>) {
        self.lista = std::mem::take(&mut self.lista)
            .into_iter()
            .filter_map(|(cc, d)| {
                let mut partes: Vec<String> = d.split(':').map(str::to_string).collect();
                let i: i32 = partes.get(1)?.parse().ok()?;
                if i >= 0 {
                    partes[1] = f(i as usize)?.to_string();
                }
                Some((cc, partes.join(":")))
            })
            .collect();
        self.tomar();
    }

    /// Lo que llegó de las perillas: si se estaba aprendiendo, la asignación nueva (CC, destino);
    /// y los destinos a mover con su valor (0..1).
    pub fn llegados(&mut self, eventos: &[MidiEvent]) -> (Option<(u8, String)>, Vec<(String, f32)>) {
        let (mut aprendido, mut mover) = (None, vec![]);
        for e in eventos.iter().filter(|e| e[0] & 0xF0 == 0xB0) {
            let (cc, v) = (e[1], e[2] as f32 / 127.0);
            if let Some(d) = self.aprendiendo.take() {
                self.lista.retain(|(c, x)| *c != cc && *x != d);
                self.lista.push((cc, d.clone()));
                self.tomar();
                aprendido = Some((cc, d));
                continue;
            }
            for (_, d) in self.lista.iter().filter(|c| c.0 == cc) {
                mover.retain(|(x, _): &(String, f32)| x != d);
                mover.push((d.clone(), v));
            }
        }
        (aprendido, mover)
    }
}

fn partes(d: &str) -> (String, i32, usize, usize) {
    let p: Vec<&str> = d.split(':').collect();
    let n = |k: usize| p.get(k).and_then(|x| x.parse::<i64>().ok());
    (p.first().unwrap_or(&"").to_string(), n(1).unwrap_or(-2) as i32, n(2).unwrap_or(0) as usize, n(3).unwrap_or(0) as usize)
}

/// Mueve el destino `d` al valor `v` (0..1).
pub fn aplicar(d: &str, v: f32, pistas: &[Pista], master: &Params, master_fx: &[Arc<Fx>]) {
    let (que, i, f, k) = partes(d);
    let params = |i: i32| -> Option<&Params> { if i < 0 { Some(master) } else { pistas.get(i as usize).map(|p| &*p.params) } };
    match que.as_str() {
        "vol" => {
            if let Some(p) = params(i) {
                p.gain.set(engine::fader_gain(v));
            }
        }
        "pan" => {
            if let Some(p) = params(i) {
                p.pan.set(v * 2.0 - 1.0);
            }
        }
        "fx" => {
            let lista = if i < 0 { Some(master_fx) } else { pistas.get(i as usize).map(|p| p.fx.as_slice()) };
            if let Some(fx) = lista.and_then(|l| l.get(f))
                && let (Some(&(_, min, max, _)), Some(p)) = (fx.defs().get(k), fx.params.get(k))
            {
                p.set(crate::efectos::de_perilla(v, min, max));
            }
        }
        _ => {}
    }
}

/// La pista y el carril de automatización (0 volumen, 1 panorama) de un destino `vol:i` o `pan:i`
/// de una pista (no del Master), y el valor como se guarda en el carril.
pub fn carril_de(d: &str, v: f32) -> Option<(usize, u8, f32)> {
    let (que, i, _, _) = partes(d);
    let i = usize::try_from(i).ok()?;
    match que.as_str() {
        "vol" => Some((i, 0, v.clamp(0.0, 1.0))),
        "pan" => Some((i, 1, (v * 2.0 - 1.0).clamp(-1.0, 1.0))),
        _ => None,
    }
}

/// Escribe un punto de automatización en `t` mientras se mueve una perilla: lo que había desde el
/// punto anterior escrito (`desde`) hasta `t` se reemplaza, así la curva queda como se movió.
pub fn escribir_punto(puntos: &mut Vec<(u64, f32)>, desde: Option<u64>, t: u64, v: f32) {
    match desde {
        // El punto anterior (ya escrito) queda; lo de después, hasta `t`, se reemplaza.
        Some(a) => puntos.retain(|&(f, _)| f <= a.min(t) || f > t),
        None => puntos.retain(|&(f, _)| f != t),
    }
    puntos.push((t, v));
    puntos.sort_by_key(|p| p.0);
}

/// Qué es un destino, en palabras («volumen de «Voz»», «Mezcla de Delay en el Master»…).
pub fn nombre(d: &str, pistas: &[Pista], master_fx: &[Arc<Fx>]) -> String {
    let (que, i, f, k) = partes(d);
    let pista = if i < 0 { "el Master".to_string() } else { pistas.get(i as usize).map_or("?".into(), |p| format!("«{}»", p.nombre)) };
    match que.as_str() {
        "vol" => format!("volumen de {pista}"),
        "pan" => format!("panorama de {pista}"),
        "fx" => {
            let lista = if i < 0 { Some(master_fx) } else { pistas.get(i as usize).map(|p| p.fx.as_slice()) };
            match lista.and_then(|l| l.get(f)) {
                Some(fx) => format!("«{}» de {} en {pista}", fx.defs().get(k).map_or("?", |x| x.0), fx.nombre()),
                None => format!("un efecto de {pista}"),
            }
        }
        _ => d.to_string(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn aprende_mueve_y_remapea() {
        let mut c = Controles::default();
        c.aprender("vol:1".into());
        let (a, m) = c.llegados(&[[0xB0, 74, 100]]);
        assert_eq!(a, Some((74, "vol:1".into())));
        assert!(m.is_empty());
        // Ahora la perilla mueve el volumen; las notas no cuentan.
        let (a, m) = c.llegados(&[[0x90, 60, 100], [0xB0, 74, 127], [0xB0, 74, 64]]);
        assert_eq!(a, None);
        assert_eq!(m, vec![("vol:1".to_string(), 64.0 / 127.0)]);
        assert_eq!(c.de("vol:1"), Some(74));
        // Otra perilla al mismo destino reemplaza a la anterior.
        c.aprender("vol:1".into());
        c.llegados(&[[0xB0, 75, 0]]);
        assert_eq!(c.lista, vec![(75, "vol:1".to_string())]);
        // Borrar la pista 0: la 1 pasa a ser la 0; borrar la 0 entonces la quita.
        c.remapear(|k| k.checked_sub(1));
        assert_eq!(c.lista, vec![(75, "vol:0".to_string())]);
        c.remapear(|k| if k == 0 { None } else { Some(k) });
        assert!(c.lista.is_empty());
    }

    #[test]
    fn aplica_volumen_panorama_y_efecto() {
        let pistas = vec![Pista::nueva("Voz".into(), 0, crate::pista::TipoPista::Audio, vec![])];
        let master = Params::default();
        let fx = vec![Arc::new(Fx::new(engine::FxKind::Delay, 48_000))];
        aplicar("pan:0", 1.0, &pistas, &master, &fx);
        assert_eq!(pistas[0].params.pan.get(), 1.0);
        assert_eq!(carril_de("vol:2", 0.5), Some((2, 0, 0.5)));
        assert_eq!(carril_de("pan:0", 1.0), Some((0, 1, 1.0)));
        assert_eq!(carril_de("vol:-1", 0.5), None);
        // Escribir reemplaza lo que había en el tramo que se movió.
        let mut p = vec![(0, 0.1), (100, 0.2), (200, 0.3), (300, 0.4)];
        escribir_punto(&mut p, None, 150, 0.9);
        escribir_punto(&mut p, Some(150), 250, 0.8);
        assert_eq!(p, vec![(0, 0.1), (100, 0.2), (150, 0.9), (250, 0.8), (300, 0.4)]);
        aplicar("vol:-1", 0.0, &pistas, &master, &fx);
        assert!(master.gain.get() < 0.01);
        aplicar("fx:-1:0:2", 0.5, &pistas, &master, &fx);
        assert!((fx[0].params[2].get() - 0.5).abs() < 0.01);
        assert_eq!(nombre("pan:0", &pistas, &fx), "panorama de «Voz»");
    }
}
