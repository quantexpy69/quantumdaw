//! Deshacer y rehacer: cada paso guarda una foto de las pistas (regiones, efectos, automatización,
//! volumen, panorama, botones…) y de los efectos del master. Los efectos e instrumentos se
//! reutilizan (las mismas instancias), con los valores de sus parámetros de ese momento.
use crate::{Estado, Pista};
use engine::{Fx, Params};
use std::sync::{Arc, atomic::Ordering::Relaxed};

/// Pasos que se recuerdan.
const PASOS: usize = 100;

/// Valores de un canal: volumen, panorama, mute, solo, monitoreo, armado y ganancia de entrada.
#[derive(Clone, Copy)]
struct Mezcla(f32, f32, bool, bool, bool, bool, f32, bool, i64, i32, f32);

impl Mezcla {
    fn de(p: &Params) -> Self {
        Self(
            p.gain.get(),
            p.pan.get(),
            p.mute.load(Relaxed),
            p.solo.load(Relaxed),
            p.monitor.load(Relaxed),
            p.arm.load(Relaxed),
            p.in_gain.get(),
            p.invert.load(Relaxed),
            p.retardo.load(Relaxed),
            p.transponer.load(Relaxed),
            p.velocidad.get(),
        )
    }
    fn aplicar(self, p: &Params) {
        p.gain.set(self.0);
        p.pan.set(self.1);
        p.mute.store(self.2, Relaxed);
        p.solo.store(self.3, Relaxed);
        p.monitor.store(self.4, Relaxed);
        p.arm.store(self.5, Relaxed);
        p.in_gain.set(self.6);
        p.invert.store(self.7, Relaxed);
        p.retardo.store(self.8, Relaxed);
        p.transponer.store(self.9, Relaxed);
        p.velocidad.set(self.10);
    }
}

/// Un efecto con los valores de sus parámetros y si estaba encendido.
type EfectoFoto = (Arc<Fx>, Vec<f32>, bool);

fn foto_fx(fx: &[Arc<Fx>]) -> Vec<EfectoFoto> {
    fx.iter()
        .map(|f| {
            (
                f.clone(),
                f.params.iter().map(|p| p.get()).collect(),
                f.bypass.load(Relaxed),
            )
        })
        .collect()
}

fn volver_fx(fotos: &[EfectoFoto]) -> Vec<Arc<Fx>> {
    fotos
        .iter()
        .map(|(f, valores, bypass)| {
            for (p, v) in f.params.iter().zip(valores) {
                p.set(*v);
            }
            f.bypass.store(*bypass, Relaxed);
            f.clone()
        })
        .collect()
}

#[derive(Clone)]
pub struct Foto {
    pistas: Vec<(Pista, Mezcla, Vec<EfectoFoto>)>,
    master: Vec<EfectoFoto>,
    elegido: i32,
    /// Pistas globales: acordes, cambios de tempo y tempo de la canción.
    acordes: Vec<crate::globales::Acorde>,
    tempos: Vec<(u32, f32)>,
    secciones: Vec<crate::secciones::Seccion>,
    bpm: f32,
}

#[derive(Default)]
pub struct Historial {
    deshacer: Vec<Foto>,
    rehacer: Vec<Foto>,
    /// Foto de antes de un gesto que dura (arrastrar, mover un tirador): se guarda al terminarlo.
    en_curso: Option<Foto>,
}

impl Historial {
    pub fn puede_deshacer(&self) -> bool {
        !self.deshacer.is_empty() || self.en_curso.is_some()
    }
    pub fn puede_rehacer(&self) -> bool {
        !self.rehacer.is_empty()
    }
    /// Hay un arrastre en curso.
    pub fn hay_gesto(&self) -> bool {
        self.en_curso.is_some()
    }
}

impl Estado {
    fn foto(&self) -> Foto {
        Foto {
            pistas: self
                .pistas
                .iter()
                .map(|p| (p.clone(), Mezcla::de(&p.params), foto_fx(&p.fx)))
                .collect(),
            master: foto_fx(&self.master_fx),
            elegido: self.elegido,
            acordes: self.acordes.clone(),
            tempos: self.tempos.clone(),
            secciones: self.secciones.clone(),
            bpm: crate::bpm(),
        }
    }

    fn volver_a(&mut self, f: Foto) {
        self.pistas = f
            .pistas
            .into_iter()
            .map(|(mut p, m, fx)| {
                m.aplicar(&p.params);
                p.fx = volver_fx(&fx);
                p
            })
            .collect();
        self.master_fx = volver_fx(&f.master);
        (self.acordes, self.tempos, self.secciones) = (f.acordes, f.tempos, f.secciones);
        crate::fijar_bpm(f.bpm);
        self.motor.bpm.set(f.bpm);
        self.globales_version += 1;
        self.elegido = f.elegido.min(self.pistas.len() as i32 - 1);
        self.seleccion = None;
        self.marcadas.clear();
        self.notas_elegidas.clear();
        self.rehacer_vistas();
        self.reconstruir_grafo();
    }

    /// Antes de un cambio de un solo paso (cortar, borrar, agregar…): se guarda cómo estaba.
    pub fn paso(&mut self) {
        self.cambios += 1;
        self.cerrar_gesto();
        let f = self.foto();
        self.historial.deshacer.push(f);
        if self.historial.deshacer.len() > PASOS {
            self.historial.deshacer.remove(0);
        }
        self.historial.rehacer.clear();
    }

    /// Durante un gesto que dura (arrastrar una región, un tirador, una nota): la foto de antes se
    /// toma solo al empezar.
    pub fn gesto(&mut self) {
        if self.historial.en_curso.is_none() {
            self.cambios += 1;
            self.historial.en_curso = Some(self.foto());
            self.historial.rehacer.clear();
        }
    }

    /// Termina el gesto en curso: su foto de antes queda para deshacer.
    pub fn cerrar_gesto(&mut self) {
        if let Some(f) = self.historial.en_curso.take() {
            self.historial.deshacer.push(f);
            if self.historial.deshacer.len() > PASOS {
                self.historial.deshacer.remove(0);
            }
        }
    }

    pub fn deshacer(&mut self) -> bool {
        self.cerrar_gesto();
        let Some(f) = self.historial.deshacer.pop() else {
            return false;
        };
        let ahora = self.foto();
        self.historial.rehacer.push(ahora);
        self.volver_a(f);
        true
    }

    pub fn rehacer(&mut self) -> bool {
        let Some(f) = self.historial.rehacer.pop() else {
            return false;
        };
        let ahora = self.foto();
        self.historial.deshacer.push(ahora);
        self.volver_a(f);
        true
    }
}
