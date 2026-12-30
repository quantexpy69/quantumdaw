//! QUANTUM DAW en Qt 6 + QML. La estructura de la ventana está en `qml/`; el estado y el motor
//! de audio en Rust (`estado.rs`), que QML ve por los objetos `Motor` y `Cancion`.
//!
//! `quantum-daw <canción.qtm o su carpeta>` abre esa canción (doble clic en el archivo).
//! `QUANTUM_ABRIR=<carpeta>` abre esa canción al iniciar (para pruebas y capturas).

mod arreglo;
mod atajos;
mod biblioteca;
mod botones;
mod cancion;
mod configuracion;
mod convertidor;
mod diccionario;
mod separador;
mod dispositivos;
mod editor_audio;
mod editor_fx;
mod estado;
mod exportador;
mod icono_pista;
mod iconos;
mod inspector;
mod kit;
mod medir;
mod master;
mod metronomo;
mod mixer;
mod motor;
mod patron;
mod pianoroll;
mod pintor;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

/// La carpeta de la canción pedida al abrir el programa: un archivo de proyecto o su carpeta.
fn cancion_pedida() -> Option<std::path::PathBuf> {
    let ruta = std::path::absolute(std::env::args_os().nth(1)?).ok()?;
    let dir = if ruta.is_file() { ruta.parent()?.to_path_buf() } else { ruta };
    project::existe(&dir).then_some(dir)
}

fn main() {
    // Este mismo programa, abierto aparte solo para leer un plugin: lo lee y termina.
    engine::vst2::atender_escaneo();
    engine::vst3::atender_escaneo();
    // El motor de audio arranca antes que la ventana (el primer `Motor` de QML ya lo encuentra).
    estado::con(|e| e.conectar_midi());
    if let Some(dir) = std::env::var_os("QUANTUM_ABRIR").map(Into::into).or_else(cancion_pedida) {
        estado::con(|e| e.abrir(dir));
    }
    // El guion de prueba se lee desde QML como archivo local.
    if std::env::var_os("QUANTUM_GUION").is_some() {
        // SAFETY: todavía no hay otros hilos que lean el entorno.
        unsafe { std::env::set_var("QML_XHR_ALLOW_FILE_READ", "1") };
    }
    // Las vistas leen el estado de este hilo al dibujarse. Según la plataforma, Qt dibuja desde otro
    // hilo, que ve una canción vacía: siempre desde este.
    // SAFETY: igual que arriba; Qt todavía no arrancó.
    unsafe { std::env::set_var("QSG_RENDER_LOOP", "basic") };
    let mut app = QGuiApplication::new();
    if let Some(mut a) = app.as_mut() {
        a.as_mut().set_application_name(&QString::from("QUANTUM DAW"));
        a.as_mut().set_organization_name(&QString::from("QUANTUM"));
    }
    pintor::preparar_app();
    let mut motor_qml = QQmlApplicationEngine::new();
    if let Some(m) = motor_qml.as_mut() {
        m.load(&QUrl::from("qrc:/qt/qml/Quantum/qml/Principal.qml"));
    }
    if let Some(a) = app.as_mut() {
        a.exec();
    }
}
