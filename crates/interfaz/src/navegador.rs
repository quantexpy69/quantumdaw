//! Navegador de archivos (pestaña Archivos de la barra derecha): lugares y favoritas, búsqueda en
//! subcarpetas y escucha previa del archivo elegido, sola, sin la canción.
use crate::{Estado, Ventana, biblioteca};
use slint::{ModelRc, VecModel};
use std::{path::PathBuf, sync::Arc, sync::atomic::Ordering::Relaxed};

/// Lo que se está escuchando: de qué archivo y el audio que se le dio al motor.
pub struct Previa {
    pub ruta: String,
    pub audio: Arc<Vec<[f32; 2]>>,
}

impl Estado {
    /// Pone al día la carpeta, los lugares y si la carpeta es favorita.
    pub fn vista_navegador(&self, w: &Ventana) {
        w.set_carpeta(self.carpeta.to_string_lossy().to_string().into());
        let lugares = biblioteca::lugares(&self.ajustes.carpeta_proyectos(), &self.ajustes.favoritas);
        w.set_lugares(ModelRc::new(VecModel::from(crate::puente::lista::<_, crate::Entrada>(lugares))));
        w.set_carpeta_favorita(self.ajustes.favoritas.contains(&self.carpeta));
    }

    /// Agrega o quita una carpeta de las favoritas (la actual si `ruta` está vacía).
    pub fn alternar_favorita(&mut self, ruta: &str) -> bool {
        let r = if ruta.is_empty() { self.carpeta.clone() } else { PathBuf::from(ruta) };
        let ahora = if let Some(k) = self.ajustes.favoritas.iter().position(|f| *f == r) {
            self.ajustes.favoritas.remove(k);
            false
        } else {
            self.ajustes.favoritas.push(r);
            true
        };
        self.ajustes.guardar();
        ahora
    }

    /// Busca en la carpeta actual y sus subcarpetas (vacío: la carpeta sola).
    pub fn buscar_archivos(&mut self, texto: &str) {
        self.entradas.set_vec(crate::puente::lista::<_, crate::Entrada>(biblioteca::buscar(&self.carpeta, texto)));
    }

    /// Lo leído para escuchar llegó: si sigue siendo lo pedido, suena desde el principio.
    pub fn previa_lista(&mut self, ruta: String, r: Result<engine::AudioLeido, String>, w: &Ventana) {
        if ruta != self.previa_pedida {
            return;
        }
        let nombre = std::path::Path::new(&ruta).file_name().map_or(ruta.clone(), |n| n.to_string_lossy().to_string());
        match r {
            Ok(d) if !d.frames.is_empty() => {
                let sr = self.sr();
                w.set_previa_info(biblioteca::texto_info(d.frames.len() as f32 / sr, d.frecuencia, d.canales).into());
                let audio = Arc::new(d.frames);
                self.motor.preview_loop.store(false, Relaxed);
                self.motor.preview_pos.store(0, Relaxed);
                self.motor.preview.store(Some(audio.clone()));
                self.previa = Some(Previa { ruta, audio });
                w.set_previa_nombre(nombre.into());
            }
            Ok(_) => w.set_previa_info("sin audio".into()),
            Err(e) => {
                w.set_previa_info("no se pudo leer".into());
                w.set_estado(format!("No se pudo escuchar «{nombre}»: {e}").into());
            }
        }
    }

    /// Para la escucha del navegador (si es la que suena).
    pub fn parar_previa(&mut self) {
        if let Some(p) = self.previa.take()
            && self.motor.preview.load().as_ref().is_some_and(|a| Arc::ptr_eq(a, &p.audio))
        {
            self.motor.preview.store(None);
        }
    }

    /// Si suena la escucha del navegador y por dónde va (0..1).
    pub fn estado_previa(&self) -> (bool, f32) {
        let Some(p) = &self.previa else { return (false, 0.0) };
        if !self.motor.preview.load().as_ref().is_some_and(|a| Arc::ptr_eq(a, &p.audio)) {
            return (false, 0.0);
        }
        let pos = self.motor.preview_pos.load(Relaxed) as f32;
        let n = p.audio.len().max(1) as f32;
        (pos < n, (pos / n).clamp(0.0, 1.0))
    }
}
