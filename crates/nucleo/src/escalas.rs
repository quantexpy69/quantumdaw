//! Escalas: cuáles notas entran, llevar una nota a la escala y moverla por grados. Las usan el piano
//! roll (resaltar y plegar), las transformaciones (transponer por grados) y los efectos MIDI.

/// Nombre de cada escala y sus intervalos desde la tónica (la tabla vive en el motor, que la usa
/// el efecto MIDI Escala).
pub use engine::midi_fx::ESCALAS;

/// Nombres de las notas (con sostenidos), de Do a Si.
pub const NOTAS: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];

/// Una escala concreta: tónica (0..12, Do = 0) y tipo (índice en `ESCALAS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Escala {
    pub raiz: u8,
    pub tipo: u8,
}

impl Escala {
    fn intervalos(&self) -> &'static [u8] {
        ESCALAS.get(self.tipo as usize).map_or(ESCALAS[0].1, |e| e.1)
    }

    /// ¿La nota MIDI `k` está en la escala?
    pub fn tiene(&self, k: i32) -> bool {
        let g = (k - self.raiz as i32).rem_euclid(12) as u8;
        self.intervalos().contains(&g)
    }

    /// ¿Es la tónica?
    pub fn es_raiz(&self, k: i32) -> bool {
        (k - self.raiz as i32).rem_euclid(12) == 0
    }

    pub fn nombre(&self) -> String {
        format!("{} {}", NOTAS[self.raiz as usize % 12], ESCALAS.get(self.tipo as usize).map_or("", |e| e.0).to_lowercase())
    }

    /// La nota de la escala más cercana a `k` (si empata, la de abajo).
    pub fn ajustar(&self, k: i32) -> i32 {
        (0..12).flat_map(|d| [k - d, k + d]).find(|&n| self.tiene(n)).unwrap_or(k)
    }

    /// Mueve `k` (llevada antes a la escala) `grados` grados de la escala, arriba o abajo.
    pub fn mover(&self, k: i32, grados: i32) -> i32 {
        let mut n = self.ajustar(k);
        let paso = grados.signum();
        for _ in 0..grados.abs() {
            n += paso;
            while !self.tiene(n) {
                n += paso;
            }
        }
        n
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn do_mayor() {
        let e = Escala { raiz: 0, tipo: 0 };
        assert!(e.tiene(60) && e.tiene(62) && !e.tiene(61));
        assert_eq!(e.ajustar(61), 60);
        assert_eq!(e.mover(60, 2), 64);
        assert_eq!(e.mover(60, -1), 59);
        assert_eq!(e.mover(64, 7), 76);
        let la_menor = Escala { raiz: 9, tipo: 1 };
        assert!(la_menor.tiene(60) && la_menor.es_raiz(57));
        assert_eq!(la_menor.nombre(), "La menor natural");
    }
}
