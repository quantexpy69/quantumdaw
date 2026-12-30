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
        "qml/ItemForma.qml",
        "qml/MenuFundido.qml",
        "qml/Perilla.qml",
        "qml/Redondo.qml",
        "qml/PanelInspector.qml",
        "qml/VistaMixer.qml",
        "qml/VistaMaster.qml",
        "qml/PanelAbajo.qml",
        "qml/VistaDispositivos.qml",
        "qml/Teclado.qml",
        "qml/VistaPianoRoll.qml",
        "qml/VistaPatron.qml",
        "qml/VistaAudio.qml",
        "qml/PanelBiblioteca.qml",
        "qml/FxFlotante.qml",
        "qml/VentanaAtajos.qml",
        "qml/Marco.qml",
        "qml/VentanaAudio.qml",
        "qml/VentanaDatos.qml",
        "qml/CamposDatos.qml",
        "qml/VentanaAcordes.qml",
        "qml/VentanaSeparar.qml",
        "qml/VentanaExportar.qml",
        "qml/VentanaConvertir.qml",
        "qml/Chip.qml",
    ]))
    .files(["src/motor.rs", "src/cancion.rs", "src/arreglo.rs", "src/pintor.rs", "src/inspector.rs", "src/mixer.rs", "src/master.rs", "src/dispositivos.rs", "src/pianoroll.rs", "src/patron.rs", "src/editor_audio.rs", "src/biblioteca.rs", "src/editor_fx.rs", "src/metronomo.rs", "src/atajos.rs", "src/icono_pista.rs", "src/configuracion.rs", "src/diccionario.rs", "src/separador.rs", "src/exportador.rs", "src/convertidor.rs"])
    .cpp_file("src/pintor.cpp")
    .cpp_file("src/lienzo.cpp")
    .cpp_file("src/lienzo.h")
    .qt_module("Quick")
    .qt_module("QuickControls2")
    .build();
}
