//! `Atajos` para QML: las teclas de cada comando, configurables. Se guardan en
//! `~/.config/quantum-daw/atajos-qt.json`; QML las lee de `mapa` (JSON {comando: tecla}).

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(QString, mapa)]
        #[qproperty(QString, lista)]
        type Atajos = super::AtajosRust;

        #[qinvokable]
        fn poner(self: Pin<&mut Self>, comando: &QString, tecla: &QString);
        #[qinvokable]
        fn restablecer(self: Pin<&mut Self>);
    }
}

use core::pin::Pin;
use cxx_qt_lib::QString;
use serde_json::json;
use std::collections::BTreeMap;

/// Los comandos: (clave, grupo, nombre, tecla por defecto).
pub const COMANDOS: [(&str, &str, &str, &str); 35] = [
    ("reproducir", "Transporte", "Reproducir / pausa", "Space"),
    ("grabar", "Transporte", "Grabar", "R"),
    ("bucle", "Transporte", "Bucle", "L"),
    ("metronomo", "Transporte", "Metrónomo", "K"),
    ("inicio", "Transporte", "Ir al inicio", "Home"),
    ("final", "Transporte", "Ir al final", "End"),
    ("capturar", "Transporte", "Capturar MIDI (lo último que se tocó)", "Ctrl+Shift+C"),
    ("guardar", "Archivo", "Guardar", "Ctrl+S"),
    ("abrir", "Archivo", "Abrir una canción", "Ctrl+O"),
    ("importar", "Archivo", "Importar audio o video", "Ctrl+Shift+I"),
    ("exportar", "Archivo", "Exportar la canción o sus pistas", "Ctrl+E"),
    ("deshacer", "Editar", "Deshacer", "Ctrl+Z"),
    ("rehacer", "Editar", "Rehacer", "Ctrl+Shift+Z"),
    ("cortar", "Editar", "Cortar", "Ctrl+X"),
    ("copiar", "Editar", "Copiar", "Ctrl+C"),
    ("pegar", "Editar", "Pegar", "Ctrl+V"),
    ("duplicar", "Editar", "Duplicar lo elegido", "Ctrl+D"),
    ("borrar", "Editar", "Borrar lo elegido", "Delete"),
    ("elegir_todo", "Editar", "Elegir todas las regiones", "Ctrl+A"),
    ("puntero", "Herramientas", "Puntero", "1"),
    ("cuchilla", "Herramientas", "Cuchilla (cortar)", "2"),
    ("goma", "Herramientas", "Goma (borrar)", "3"),
    ("rango", "Herramientas", "Rango (elegir una parte)", "4"),
    ("agrupar", "Pistas", "Agrupar las elegidas", "Ctrl+G"),
    ("desagrupar", "Pistas", "Desagrupar", "Ctrl+Shift+G"),
    ("carpeta", "Pistas", "Poner en una carpeta", "Ctrl+Shift+F"),
    ("pista_audio", "Pistas", "Agregar pista de audio", "Ctrl+T"),
    ("pista_instrumento", "Pistas", "Agregar pista de instrumento", "Ctrl+Shift+T"),
    ("agregar_pistas", "Pistas", "Agregar pistas…", "Ctrl+Alt+T"),
    ("navegador", "Ver", "Navegador", "B"),
    ("inspector", "Ver", "Inspector", "I"),
    ("mixer", "Ver", "Mixer", "Ctrl+M"),
    ("abajo", "Ver", "Panel de abajo", "Ctrl+B"),
    ("pantalla", "Ver", "Pantalla completa", "F11"),
    ("atajos", "Configuración", "Atajos de teclado", "Ctrl+Alt+K"),
];

fn archivo() -> std::path::PathBuf {
    nucleo::proyecto::carpeta_config().join("atajos-qt.json")
}

fn leer() -> BTreeMap<String, String> {
    let guardados: BTreeMap<String, String> = std::fs::read_to_string(archivo()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    COMANDOS.iter().map(|(k, _, _, d)| (k.to_string(), guardados.get(*k).cloned().unwrap_or_else(|| d.to_string()))).collect()
}

fn lista(m: &BTreeMap<String, String>) -> String {
    json!(COMANDOS.iter().map(|(k, g, n, d)| json!({ "clave": k, "grupo": g, "nombre": n, "tecla": m.get(*k).cloned().unwrap_or_default(), "defecto": d })).collect::<Vec<_>>()).to_string()
}

pub struct AtajosRust {
    mapa: QString,
    lista: QString,
}

impl Default for AtajosRust {
    fn default() -> Self {
        let m = leer();
        Self { mapa: QString::from(&json!(m).to_string()), lista: QString::from(&lista(&m)) }
    }
}

impl qobject::Atajos {
    fn guardar(mut self: Pin<&mut Self>, m: BTreeMap<String, String>) {
        if std::env::var_os("QUANTUM_GUION").is_none() {
            let _ = std::fs::create_dir_all(nucleo::proyecto::carpeta_config());
            let _ = std::fs::write(archivo(), serde_json::to_string_pretty(&m).unwrap_or_default());
        }
        self.as_mut().set_mapa(QString::from(&json!(m).to_string()));
        self.as_mut().set_lista(QString::from(&lista(&m)));
    }

    /// Pone la tecla de un comando (si otro la tenía, ese queda sin tecla).
    fn poner(self: Pin<&mut Self>, comando: &QString, tecla: &QString) {
        let (c, t) = (comando.to_string(), tecla.to_string());
        let mut m = leer();
        if !t.is_empty() {
            for v in m.values_mut() {
                if *v == t {
                    v.clear();
                }
            }
        }
        m.insert(c, t);
        self.guardar(m);
    }

    fn restablecer(self: Pin<&mut Self>) {
        let m: BTreeMap<String, String> = COMANDOS.iter().map(|(k, _, _, d)| (k.to_string(), d.to_string())).collect();
        self.guardar(m);
    }
}
