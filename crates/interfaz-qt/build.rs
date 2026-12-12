use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(QmlModule::new("Quantum").qml_file(QmlFile::from("qml/Tema.qml").singleton(true)).qml_files([
        "qml/Principal.qml",
        "qml/BarraSuperior.qml",
        "qml/Boton.qml",
        "qml/Icono.qml",
        "qml/Inicio.qml",
        "qml/Tempo.qml",
        "qml/Vumetro.qml",
        "qml/VistaArreglo.qml",
    ]))
    .files(["src/motor.rs", "src/cancion.rs", "src/arreglo.rs", "src/pintor.rs"])
    .cpp_file("src/pintor.cpp")
    .qt_module("Quick")
    .qt_module("QuickControls2")
    .build();
}
