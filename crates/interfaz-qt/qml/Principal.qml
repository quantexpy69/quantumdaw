// La ventana de QUANTUM: barra de arriba, y debajo la página de inicio o la canción abierta
// (el arreglo, el inspector, la biblioteca y el panel de abajo llegan en las etapas Q1 a Q5).
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import Quantum

ApplicationWindow {
    id: ventana
    width: 1400
    height: 860
    visible: true
    color: Tema.fondo
    title: (Cancion.abierta ? Cancion.nombre + (Cancion.cambios ? " •" : "") + " — " : "") + "QUANTUM DAW"
    font.family: Tema.fuente
    // Los controles estándar (casillas, listas, menús) con los colores del tema.
    palette {
        window: Tema.panel
        windowText: Tema.texto
        base: Tema.fondo
        alternateBase: Tema.panel
        text: Tema.texto
        button: Tema.control
        buttonText: Tema.texto
        brightText: "#FFFFFF"
        highlight: Tema.acento
        highlightedText: "#141414"
        light: Tema.controlHover
        midlight: Tema.control
        mid: Tema.borde
        dark: Tema.fondo
        shadow: "#000000"
        placeholderText: Tema.textoApagado
        toolTipBase: Tema.panel
        toolTipText: Tema.texto
    }

    property bool enInicio: !Cancion.abierta

    // El refresco: en cada cuadro de la pantalla se lee el motor y la canción.
    FrameAnimation {
        running: true
        onTriggered: {
            Motor.actualizar()
            Cancion.actualizar()
        }
    }
    Connections {
        target: Cancion
        function onAbiertaChanged() { if (Cancion.abierta) ventana.enInicio = false }
    }

    // Pruebas: QUANTUM_CAPTURA=<archivo.png> guarda una captura de la ventana a los 4 s y cierra.
    Timer {
        interval: 4000
        running: Cancion.captura.length > 0
        onTriggered: {
            const ok = raiz.grabToImage((r) => { console.log("captura:", r.saveToFile(Cancion.captura)); Cancion.salir() })
            if (!ok) Cancion.salir()
        }
    }

    FolderDialog {
        id: elegirCarpeta
        title: "Abrir una canción"
        onAccepted: Cancion.abrir(selectedFolder.toString())
    }

    Shortcut { sequence: "Space"; onActivated: Motor.alternarReproducir() }
    Shortcut { sequence: "Ctrl+S"; onActivated: Cancion.guardar() }
    Shortcut { sequence: "Ctrl+O"; onActivated: elegirCarpeta.open() }
    Shortcut { sequence: "Home"; onActivated: Motor.irInicio() }
    Shortcut { sequence: "End"; onActivated: Motor.irFinal() }
    Shortcut { sequence: "L"; onActivated: Motor.alternarBucle() }
    Shortcut { sequence: "K"; onActivated: Motor.alternarMetronomo() }
    Shortcut { sequences: ["Ctrl+R", "R"]; onActivated: Motor.grabar() }

    ColumnLayout {
        id: raiz
        anchors.fill: parent
        spacing: 0

        BarraSuperior {
            Layout.fillWidth: true
            onIrAInicio: ventana.enInicio = true
            onPedirAbrir: elegirCarpeta.open()
        }

        StackLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: ventana.enInicio ? 0 : 1
            Inicio { onPedirAbrir: elegirCarpeta.open() }
            // La canción abierta: el arreglo (el inspector, la biblioteca y el panel de abajo
            // llegan en las etapas Q2 a Q5).
            VistaArreglo {}
        }

        // Barra de estado: el último aviso.
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 24
            color: Tema.barra
            Text {
                anchors.verticalCenter: parent.verticalCenter
                anchors.left: parent.left
                anchors.leftMargin: 10
                text: Cancion.cargando ? "Abriendo la canción…" : Cancion.aviso
                color: Tema.textoSuave
                font.family: Tema.fuente
                font.pixelSize: Tema.letraMini
            }
        }
    }
}
