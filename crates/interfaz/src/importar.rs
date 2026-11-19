//! Importar audio: colocar lo decodificado en pistas (la parte pura está en `nucleo::importar`).
pub use nucleo::importar::*;
use crate::{COLORES, Estado, Pista, TipoPista};
use engine::{AudioBuf, Clip};

impl Estado {
    /// Coloca lo importado según el modo. Devuelve el aviso para la barra de estado.
    pub fn colocar_importados(&mut self, imp: AudioImportado) -> String {
        let mut buenos = Vec::new();
        let mut errores = Vec::new();
        for (n, r) in imp.archivos {
            match r {
                Ok(f) if !f.is_empty() => buenos.push((n, f)),
                Ok(_) => errores.push(format!("«{n}»: no tiene audio")),
                Err(e) => errores.push(format!("«{n}»: {e}")),
            }
        }
        if buenos.is_empty() {
            return format!("No se pudo importar: {}", errores.join(" · "));
        }
        self.paso();
        let n = buenos.len();
        let primero = buenos[0].0.clone();
        let sigue = |inicio: u64, archivos: Vec<(String, Vec<[f32; 2]>)>| -> Vec<Clip> {
            let mut t = inicio;
            archivos
                .into_iter()
                .map(|(nombre, frames)| {
                    let c = Clip::audio(AudioBuf::new(nombre, frames), t);
                    t = c.end();
                    c
                })
                .collect()
        };
        let mut texto = match (imp.modo, imp.pista) {
            (EN_LA_ELEGIDA, Some(i)) if i < self.pistas.len() => {
                let clips = sigue(imp.inicio, buenos);
                self.pistas[i].clips.extend(clips);
                self.pistas[i].clips.sort_by_key(|c| c.start);
                self.elegido = i as i32;
                self.seleccion = None;
                self.rehacer_vistas();
                format!("{} en la pista «{}»", if n == 1 { format!("«{primero}» puesto") } else { format!("{n} archivos puestos") }, self.pistas[i].nombre)
            }
            (UNA_PISTA, _) => {
                let clips = sigue(imp.inicio, buenos);
                let color = COLORES[self.pistas.len() % COLORES.len()];
                self.insertar_pista(Pista::nueva(primero.clone(), color, TipoPista::Audio, clips));
                self.elegido = self.pistas.len() as i32 - 1;
                format!("{n} {} en la pista nueva «{primero}»", if n == 1 { "archivo" } else { "archivos seguidos" })
            }
            _ => {
                for (nombre, frames) in buenos {
                    let color = COLORES[self.pistas.len() % COLORES.len()];
                    let clip = Clip::audio(AudioBuf::new(nombre.clone(), frames), imp.inicio);
                    self.insertar_pista(Pista::nueva(nombre, color, TipoPista::Audio, vec![clip]));
                }
                self.elegido = self.pistas.len() as i32 - 1;
                if n == 1 { format!("«{primero}» agregada como pista {}", self.pistas.len()) } else { format!("{n} pistas nuevas, una por archivo") }
            }
        };
        self.grafo_pendiente = true;
        if !errores.is_empty() {
            texto += &format!(" · no se pudieron abrir: {}", errores.join(" · "));
        }
        texto
    }
}
