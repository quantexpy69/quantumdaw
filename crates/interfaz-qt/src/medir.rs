//! Medición de lo que corre en cada cuadro (para buscar lentitudes): con `QUANTUM_MEDIR=1`, lo que
//! tarda más de 4 ms se escribe en la salida de errores.
use std::time::Instant;

pub struct Medir(&'static str, Instant);

impl Medir {
    pub fn new(nombre: &'static str) -> Self {
        Self(nombre, Instant::now())
    }
}

impl Drop for Medir {
    fn drop(&mut self) {
        thread_local!(static ACTIVO: bool = std::env::var_os("QUANTUM_MEDIR").is_some());
        let ms = self.1.elapsed().as_secs_f64() * 1000.0;
        if ms > 2.0 && ACTIVO.with(|a| *a) {
            eprintln!("MEDIR {} {:.1} ms", self.0, ms);
        }
    }
}
