//! Cursor fluido: el motor avanza la posición de a un bloque de audio por vez (decenas de ms), y
//! dibujarla tal cual hace que el cursor salte. Entre bloque y bloque se estima con el reloj.
use std::cell::Cell;
use std::time::Instant;

pub struct Suave {
    crudo: Cell<u64>,
    cuando: Cell<Instant>,
    salida: Cell<f64>,
}

impl Default for Suave {
    fn default() -> Self {
        Self { crudo: Cell::new(0), cuando: Cell::new(Instant::now()), salida: Cell::new(0.0) }
    }
}

impl Suave {
    /// La posición (en frames) para dibujar, a partir de la que da el motor.
    pub fn pos(&self, crudo: u64, sr: f64, sonando: bool) -> f64 {
        let ahora = Instant::now();
        if !sonando {
            self.crudo.set(crudo);
            self.cuando.set(ahora);
            self.salida.set(crudo as f64);
            return crudo as f64;
        }
        if crudo != self.crudo.get() {
            self.crudo.set(crudo);
            self.cuando.set(ahora);
        }
        // Lo que pasó desde el último bloque, sin adelantarse más de un cuarto de segundo (si el
        // audio se trabó, el cursor espera).
        let est = crudo as f64 + ahora.duration_since(self.cuando.get()).as_secs_f64().min(0.25) * sr;
        let antes = self.salida.get();
        // Nunca para atrás por un bloque que llegó un poco tarde; sí si saltó (loop, clic, inicio).
        let out = if est < antes && antes - est < 0.25 * sr { antes } else { est };
        self.salida.set(out);
        out
    }
}
