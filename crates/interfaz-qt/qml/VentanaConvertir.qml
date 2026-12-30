// Convertir audio en MIDI (clic derecho en una región de audio): qué suena en ella y cuánta
// sensibilidad. Las notas quedan en una pista nueva, debajo del audio.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Popup {
    id: v
    anchors.centerIn: Overlay.overlay
    width: 500
    padding: 0
    modal: true
    focus: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { color: Tema.panel; radius: 6; border.color: Tema.marcoClaro }

    property var info: ({ region: "", segundos: 0, audio: false, modo: "acordes" })
    property var avance: ({ activo: false, fraccion: 0, texto: "", listo: false })
    property string modo: "acordes"
    readonly property var notas: ({
        melodia: "Una nota por vez. Con la voz, el resultado mejora si está sola y sin mucha reverb.",
        acordes: "Varias notas a la vez. Con distorsión o muchos instrumentos juntos aparecen notas de más.",
        bateria: "Bombo, caja y platillos, en las notas de una batería General MIDI (36, 38 y 42)."
    })
    signal verNotas()

    function abrir() {
        info = JSON.parse(Convertidor.info())
        modo = info.modo
        avance = JSON.parse(Convertidor.avance())
        open()
    }
    function empezar() {
        if (avance.activo || avance.listo || !info.audio) return
        Convertidor.convertir(modo, sensibilidad.value)
        avance = JSON.parse(Convertidor.avance())
    }

    Timer {
        interval: 80
        repeat: true
        running: v.avance.activo
        onTriggered: v.avance = JSON.parse(Convertidor.avance())
    }

    component Titulo: Text { color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }

    contentItem: ColumnLayout {
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 58
            color: Tema.barra
            radius: 6
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 6; color: Tema.barra }
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Tema.marco }
            Column {
                anchors.verticalCenter: parent.verticalCenter
                x: 18
                width: parent.width - 36
                spacing: 2
                Text { text: "Convertir audio en MIDI"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: 16; font.weight: Font.Medium }
                Text {
                    width: parent.width
                    elide: Text.ElideRight
                    text: v.info.audio ? "«" + v.info.region + "» · " + Math.floor(v.info.segundos / 60) + ":" + String(Math.floor(v.info.segundos % 60)).padStart(2, "0") : "Elige una región de audio"
                    color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraChica
                }
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: 18
            spacing: 8

            Titulo { text: "Qué suena" }
            RowLayout {
                spacing: 8
                Repeater {
                    model: [["melodia", "Una melodía", "voz, bajo, vientos"], ["acordes", "Acordes", "guitarra, piano"], ["bateria", "Batería", "o percusión"]]
                    Chip {
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        texto: modelData[1]
                        sub: modelData[2]
                        elegido: v.modo === modelData[0]
                        habilitado: !v.avance.activo && !v.avance.listo
                        onClic: v.modo = modelData[0]
                    }
                }
            }
            Text {
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: v.notas[v.modo]
                color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraChica
            }

            RowLayout {
                Layout.topMargin: 6
                spacing: 10
                Titulo { text: "Menos notas" }
                Slider { id: sensibilidad; Layout.fillWidth: true; from: 0; to: 1; value: 0.5; enabled: !v.avance.activo && !v.avance.listo }
                Titulo { text: "Más notas" }
            }

            Rectangle {
                visible: v.avance.activo
                Layout.fillWidth: true
                implicitHeight: 6
                radius: 3
                color: Tema.canal
                Rectangle { width: parent.width * Math.max(0.02, v.avance.fraccion); height: parent.height; radius: 3; color: Tema.acento }
            }
            Text {
                visible: v.avance.texto.length > 0
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: v.avance.texto
                color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica
            }

            RowLayout {
                Layout.topMargin: 6
                spacing: 8
                Chip { visible: v.avance.listo; texto: "Probar de nuevo"; onClic: { const m = v.modo; if (Convertidor.volver()) Cancion.deshacer(); v.abrir(); v.modo = m } }
                Item { Layout.fillWidth: true }
                Chip { texto: v.avance.activo ? "Cancelar" : "Cerrar"; onClic: v.avance.activo ? Convertidor.cancelar() : v.close() }
                Chip { visible: !v.avance.listo; texto: "Convertir"; elegido: true; habilitado: v.info.audio && !v.avance.activo; onClic: v.empezar() }
                Chip { visible: v.avance.listo; texto: "Ver las notas"; elegido: true; onClic: { v.close(); v.verNotas() } }
            }
        }
    }
}
