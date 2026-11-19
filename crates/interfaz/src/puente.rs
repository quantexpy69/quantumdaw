//! Puente entre los datos del núcleo (`nucleo::tipos`) y los tipos de la interfaz de Slint.
use crate::{Entrada, Ficha};

impl From<nucleo::tipos::Entrada> for Entrada {
    fn from(e: nucleo::tipos::Entrada) -> Self {
        Self { nombre: e.nombre.into(), detalle: e.detalle.into(), carpeta: e.carpeta, ruta: e.ruta.into() }
    }
}

impl From<nucleo::tipos::Ficha> for Ficha {
    fn from(f: nucleo::tipos::Ficha) -> Self {
        Self {
            titulo: f.titulo.into(),
            artista: f.artista.into(),
            proyecto: f.proyecto.into(),
            creado: f.creado.into(),
            guardado: f.guardado.into(),
            formato: f.formato.into(),
            tempo: f.tempo.into(),
            pistas: f.pistas,
            ruta: f.ruta.into(),
        }
    }
}

/// Una lista del núcleo convertida a los tipos de la interfaz.
pub fn lista<T, U: From<T>>(v: Vec<T>) -> Vec<U> {
    v.into_iter().map(U::from).collect()
}
