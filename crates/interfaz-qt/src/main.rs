//! QUANTUM DAW en Qt 6 + QML. La estructura de la ventana está en `qml/`; el estado y el motor
//! de audio en Rust (`estado.rs`), que QML ve por los objetos `Motor` y `Cancion`.
//!
//! `QUANTUM_ABRIR=<carpeta>` abre esa canción al iniciar (para pruebas y capturas).

mod arreglo;
mod botones;
mod cancion;
mod estado;
mod motor;
mod pintor;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

fn main() {
    // El motor de audio arranca antes que la ventana (el primer `Motor` de QML ya lo encuentra).
    estado::con(|e| e.conectar_midi());
    if let Some(dir) = std::env::var_os("QUANTUM_ABRIR") {
        estado::con(|e| e.abrir(dir.into()));
    }
    // El guion de prueba se lee desde QML como archivo local.
    if std::env::var_os("QUANTUM_GUION").is_some() {
        // SAFETY: todavía no hay otros hilos que lean el entorno.
        unsafe { std::env::set_var("QML_XHR_ALLOW_FILE_READ", "1") };
    }
    let mut app = QGuiApplication::new();
    if let Some(mut a) = app.as_mut() {
        a.as_mut().set_application_name(&QString::from("QUANTUM DAW"));
        a.as_mut().set_organization_name(&QString::from("QUANTUM"));
    }
    let mut motor_qml = QQmlApplicationEngine::new();
    if let Some(m) = motor_qml.as_mut() {
        m.load(&QUrl::from("qrc:/qt/qml/Quantum/qml/Principal.qml"));
    }
    if let Some(a) = app.as_mut() {
        a.exec();
    }
}
