//! separar: la parte que toca el estado y la ventana (lo demás está en `nucleo::separar`).
use crate::{Estado, Pista, TipoPista};
use engine::{AudioBuf, Clip};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};
pub use nucleo::separar::*;

impl Estado {
    /// Empieza a separar la región elegida (en otro hilo). `gpu`: usar ese motor si está.
    pub fn separar_region(&self, mascara: u32, resto: bool, gpu: bool, enviar: &mpsc::Sender<Separacion>, cancelar: Arc<AtomicBool>) -> Result<String, String> {
        let (i, j) = self.seleccion.ok_or("Elige una región de audio")?;
        let c = self.pistas.get(i).and_then(|p| p.clips.get(j)).ok_or("Elige una región de audio")?;
        let b = c.buf().ok_or("Esa región no es de audio")?;
        let (a, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
        let nombre = std::path::Path::new(&b.file).file_stem().map_or("Región".to_string(), |s| s.to_string_lossy().to_string());
        lanzar(b.frames[a..z].to_vec(), self.motor.sample_rate, nombre, c.start, (i, j), mascara, resto, gpu, enviar, cancelar)
    }

    /// Pone las pistas separadas debajo de todo, alineadas con la región y con el color de su
    /// instrumento, y silencia la región.
    pub fn colocar_separadas(&mut self, nombre: &str, inicio: u64, region: (usize, usize), pistas: Vec<(String, u32, Vec<[f32; 2]>)>) -> String {
        self.paso();
        let n = pistas.len();
        for (fuente, color, frames) in pistas {
            let clip = Clip::audio(AudioBuf::new(format!("{nombre} - {fuente}"), frames), inicio);
            self.insertar_pista(Pista::nueva(format!("{fuente} ({nombre})"), color, TipoPista::Audio, vec![clip]));
        }
        if let Some(c) = self.pistas.get_mut(region.0).and_then(|p| p.clips.get_mut(region.1)) {
            c.gain = 0.0;
            self.refrescar_region(region.0, region.1);
        }
        self.grafo_pendiente = true;
        format!("«{nombre}» separada en {n} pistas (la región original quedó silenciada)")
    }
}
