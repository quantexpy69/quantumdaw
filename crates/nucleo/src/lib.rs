//! QUANTUM: la lógica de la interfaz que no depende de ninguna biblioteca gráfica. La usan la
//! interfaz de Slint (`crates/interfaz`) y la de GTK (`crates/interfaz-gtk`). Ver docs/roadmap-gtk.md.
pub mod a_midi;
pub mod barajar;
pub mod biblioteca;
pub mod cancion;
pub mod clasicos;
pub mod controles;
pub mod demo;
pub mod descargas;
pub mod edicion;
pub mod exportar;
pub mod fundidos;
pub mod escalas;
pub mod generar;
pub mod efectos;
pub mod grabacion;
pub mod importar;
pub mod informe;
pub mod intercambio;
pub mod librerias;
pub mod midi_archivo;
pub mod pista;
pub mod plugins;
pub mod presets;
pub mod presets_pista;
pub mod proyecto;
pub mod seleccion;
pub mod separar;
mod sonidos_sueltos;
pub mod masterizacion;
pub mod acordes;
pub mod afinacion_guardada;
pub mod asistente;
pub mod sync_voces;
pub mod tipos;
pub mod tomas;
pub mod velocidad;
pub mod video;

/// Sin diálogos del sistema (pruebas y capturas): `QUANTUM_SIN_DIALOGOS`.
pub fn sin_dialogos() -> bool {
    std::env::var_os("QUANTUM_SIN_DIALOGOS").is_some()
}
