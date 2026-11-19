//! Datos simples que la interfaz muestra (cada interfaz los pasa a sus propios widgets).

/// Un archivo o carpeta del navegador.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entrada {
    pub nombre: String,
    pub detalle: String,
    pub carpeta: bool,
    pub ruta: String,
}

/// Ficha de una canción guardada (recientes y proyectos).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ficha {
    pub titulo: String,
    pub artista: String,
    pub proyecto: String,
    pub creado: String,
    pub guardado: String,
    pub formato: String,
    pub tempo: String,
    pub pistas: i32,
    pub ruta: String,
}
