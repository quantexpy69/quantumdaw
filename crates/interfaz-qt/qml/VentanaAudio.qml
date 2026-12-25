// Configuración → Audio y MIDI.
// - Audio: salida, entrada, frecuencia, búfer y sistema. Se guardan y se aplican reiniciando
//   QUANTUM con la canción abierta. Abajo, lo que el motor usa ahora.
// - MIDI: los teclados y controladores conectados, con una luz que se prende al tocar y un
//   interruptor para usarlos o no. Los que se enchufan con QUANTUM abierto aparecen solos.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Popup {
    id: v
    anchors.centerIn: Overlay.overlay
    width: 620
    height: Math.min(640, (parent ? parent.height : 700) - 60)
    modal: true
    padding: 14
    background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.marcoClaro }
    onOpened: { Configuracion.leerAudio(); Configuracion.leerMidi(); v.cargar() }

    readonly property var audio: Configuracion.audio.length > 0 ? JSON.parse(Configuracion.audio) : null
    readonly property var midi: Configuracion.midi.length > 0 ? JSON.parse(Configuracion.midi) : []
    Timer { interval: 120; repeat: true; running: v.opened; onTriggered: Configuracion.leerMidi() }
    Timer { interval: 1500; repeat: true; running: v.opened; onTriggered: Configuracion.leerAudio() }

    // Lo elegido (se guarda con «Aplicar»).
    property string salida: ""
    property string entrada: ""
    property int frecuencia: 0
    property int bufer: 0
    property string sistema: ""
    property bool cambiado: false
    function cargar() {
        if (!audio) return
        salida = audio.salida; entrada = audio.entrada; frecuencia = audio.frecuencia; bufer = audio.bufer; sistema = audio.sistema
        cambiado = false
    }

    readonly property var opcionesSalida: [{ "id": "", "nombre": "La del sistema" }].concat(audio ? audio.salidas : [])
    readonly property var opcionesEntrada: [{ "id": "", "nombre": "La del sistema" }, { "id": "-", "nombre": "Ninguna (sin grabar)" }].concat(audio ? audio.entradas : [])
    readonly property var frecuencias: [0, 44100, 48000, 88200, 96000]
    readonly property var bufers: [0, 64, 128, 256, 512, 1024, 2048]

    component Titulo: Text { color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8; Layout.topMargin: 6 }
    component Etiqueta: Text { color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; Layout.preferredWidth: 110 }
    component Lista: ComboBox {
        Layout.fillWidth: true
        implicitHeight: 26
        font.pixelSize: Tema.letraChica
    }

    contentItem: Flickable {
        contentHeight: col.height
        clip: true
        ScrollBar.vertical: ScrollBar { background: Rectangle { color: Tema.panel } }
        ColumnLayout {
            id: col
            width: parent.width - 8
            spacing: 6
            RowLayout {
                Text { text: "Audio y MIDI"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium; Layout.fillWidth: true }
                Boton { text: "Cerrar"; onClicked: v.close() }
            }

            Titulo { text: "AUDIO" }
            RowLayout {
                Etiqueta { text: "Salida" }
                Lista {
                    model: v.opcionesSalida.map((d) => d.nombre + (d.tipo ? "  · " + d.tipo : ""))
                    currentIndex: Math.max(0, v.opcionesSalida.findIndex((d) => d.id === v.salida))
                    onActivated: (i) => { v.salida = v.opcionesSalida[i].id; v.cambiado = true }
                }
            }
            RowLayout {
                Etiqueta { text: "Entrada" }
                Lista {
                    model: v.opcionesEntrada.map((d) => d.nombre + (d.tipo ? "  · " + d.tipo : ""))
                    currentIndex: Math.max(0, v.opcionesEntrada.findIndex((d) => d.id === v.entrada))
                    onActivated: (i) => { v.entrada = v.opcionesEntrada[i].id; v.cambiado = true }
                }
            }
            RowLayout {
                Etiqueta { text: "Frecuencia" }
                Lista {
                    model: v.frecuencias.map((f) => f === 0 ? "Automática" : (f / 1000) + " kHz")
                    currentIndex: Math.max(0, v.frecuencias.indexOf(v.frecuencia))
                    onActivated: (i) => { v.frecuencia = v.frecuencias[i]; v.cambiado = true }
                }
            }
            RowLayout {
                Etiqueta { text: "Búfer" }
                Lista {
                    model: v.bufers.map((b) => b === 0 ? "Automático" : b + " muestras" + (v.audio && v.audio.motor.frecuencia ? "  (" + (b / v.audio.motor.frecuencia * 1000).toFixed(1) + " ms)" : ""))
                    currentIndex: Math.max(0, v.bufers.indexOf(v.bufer))
                    onActivated: (i) => { v.bufer = v.bufers[i]; v.cambiado = true }
                }
            }
            RowLayout {
                visible: Qt.platform.os === "linux"
                Etiqueta { text: "Sistema" }
                Lista {
                    model: ["Automático (PipeWire si está)", "ALSA"]
                    currentIndex: v.sistema === "alsa" ? 1 : 0
                    onActivated: (i) => { v.sistema = i === 1 ? "alsa" : ""; v.cambiado = true }
                }
            }
            Text {
                visible: v.audio !== null && v.audio.forzado !== null && v.audio.forzado !== undefined
                text: v.audio && v.audio.forzado ? "PipeWire fuerza bloques de " + v.audio.forzado + " muestras a todos los programas: el búfer no puede ser más chico." : ""
                color: "#E5B84D"; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.fillWidth: true
            }
            // Lo que usa el motor ahora.
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: enUso.implicitHeight + 12
                radius: 3
                color: "#18181A"; border.color: Tema.marco
                Text {
                    id: enUso
                    x: 8; y: 6; width: parent.width - 16
                    wrapMode: Text.WordWrap
                    color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini
                    text: {
                        const m = v.audio ? v.audio.motor : null
                        if (!m) return ""
                        if (!m.activo) return "Sin audio: " + m.aviso
                        return "En uso: " + m.sistema + " · " + m.frecuencia + " Hz · bloque de " + m.bloque + " (" + m.bloqueMs.toFixed(1) + " ms) · latencia ≈ " + m.latenciaMs.toFixed(1) + " ms · " + m.entradas + " canales de entrada · carga " + Math.round(m.carga * 100) + " %" + (m.aviso ? "\n" + m.aviso : "")
                    }
                }
            }
            RowLayout {
                Text { text: v.cambiado ? "Para aplicar los cambios QUANTUM se vuelve a abrir con la canción (se guarda antes)." : "Elige y aplica; QUANTUM se vuelve a abrir con la canción."; color: v.cambiado ? Tema.acento : Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                Boton {
                    text: "Aplicar y reiniciar"
                    encendido: v.cambiado
                    enabled: v.cambiado
                    onClicked: {
                        Configuracion.ponerAudio(v.salida, v.entrada, v.frecuencia, v.bufer, v.sistema)
                        if (Cancion.abierta && Cancion.cambios) Cancion.guardar()
                        Configuracion.reiniciar()
                    }
                }
            }

            Titulo { text: "MIDI · TECLADOS Y CONTROLADORES" }
            Text {
                text: "Se conectan solos al enchufarlos. La pista de instrumento elegida escucha lo que tocas; la luz se prende cuando llega algo."
                color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.fillWidth: true
            }
            Repeater {
                model: v.midi
                Rectangle {
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: 34
                    radius: 3
                    color: "#18181A"; border.color: modelData.activo ? Tema.acento : Tema.marco
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 10
                        anchors.rightMargin: 8
                        spacing: 8
                        Rectangle { width: 10; height: 10; radius: 5; color: modelData.activo ? "#3FD88A" : (modelData.conectado ? "#2A4A36" : "#3A3A3E") }
                        Column {
                            Layout.fillWidth: true
                            Text { text: modelData.corto; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; elide: Text.ElideRight; width: parent.width }
                            Text { text: !modelData.usar ? "Sin usar" : (modelData.conectado ? (modelData.alguna ? "Conectado · recibiendo" : "Conectado · toca una tecla para probar") : "No se pudo conectar"); color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                        }
                        Boton { text: modelData.usar ? "En uso" : "Usar"; encendido: modelData.usar; implicitHeight: 22; ayuda: modelData.usar ? "Dejar de usar esta entrada" : "Usar esta entrada"; onClicked: Configuracion.ponerMidi(modelData.nombre, !modelData.usar) }
                    }
                }
            }
            RowLayout {
                Etiqueta { text: "Fuerza al tocar" }
                Lista {
                    id: curva
                    model: ["Normal (como la manda el teclado)", "Más sensible (notas suaves suenan más)", "Muy sensible", "Fija (todas a 100)"]
                    onActivated: (i) => Configuracion.ponerCurva(i)
                    Connections { target: v; function onOpened() { curva.currentIndex = Configuracion.curva() } }
                }
            }
            Text {
                visible: Configuracion.nota.length > 0
                text: Configuracion.nota
                color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.fillWidth: true
            }
            Text {
                visible: v.midi.length === 0
                text: "No hay teclados ni controladores MIDI conectados."
                color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica
            }
            Titulo { text: "MIDI · SALIDAS (APARATOS Y OTROS PROGRAMAS)" }
            Text {
                text: "Cada pista elige su salida en el Inspector (MIDI → Salida MIDI). «Reloj» manda el tempo, el inicio, la parada y la posición, para que el aparato siga a QUANTUM."
                color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.fillWidth: true
            }
            Repeater {
                model: Configuracion.salidas.length > 2 ? JSON.parse(Configuracion.salidas) : []
                Rectangle {
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: 34
                    radius: 3
                    color: "#18181A"; border.color: Tema.marco
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 10
                        anchors.rightMargin: 8
                        spacing: 8
                        Rectangle { width: 10; height: 10; radius: 5; color: modelData.abierta ? "#3FD88A" : "#3A3A3E" }
                        Column {
                            Layout.fillWidth: true
                            Text { text: modelData.corto; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; elide: Text.ElideRight; width: parent.width }
                            Text { text: modelData.pistas.length > 0 ? "La usan: " + modelData.pistas.join(", ") : (modelData.reloj ? "Solo el reloj" : "Sin usar"); color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; elide: Text.ElideRight; width: parent.width }
                        }
                        Boton { text: "Reloj"; encendido: modelData.reloj; implicitHeight: 22; ayuda: "Mandar el reloj MIDI (tempo, inicio, parada y posición) a esta salida"; onClicked: Configuracion.ponerReloj(modelData.nombre, !modelData.reloj) }
                    }
                }
            }
            Text {
                visible: Configuracion.salidas.length <= 2
                text: "No hay salidas MIDI (aparatos u otros programas) conectadas."
                color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica
            }
            RowLayout {
                Item { Layout.fillWidth: true }
                Boton { text: "Buscar de nuevo"; ayuda: "Vuelve a buscar y conectar los teclados y controladores"; onClicked: Configuracion.buscarMidi() }
            }
        }
    }
}
