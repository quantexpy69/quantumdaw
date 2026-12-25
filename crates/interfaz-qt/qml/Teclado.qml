// Teclado virtual (pestaña del panel de abajo): tres octavas que suenan en la pista elegida, con
// la octava y la fuerza de la nota. También se toca con las teclas A W S E D F T G Y H U J K.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    id: teclado
    color: Tema.fondo
    property int octava: 4
    property int fuerza: 96
    readonly property int base: (octava + 1) * 12 - 12   // C de la octava de la izquierda
    focus: visible

    readonly property var mapa: ({ "A": 0, "W": 1, "S": 2, "E": 3, "D": 4, "F": 5, "T": 6, "G": 7, "Y": 8, "H": 9, "U": 10, "J": 11, "K": 12 })
    property var sonando: ({})
    function tocar(n, on) {
        Motor.nota(n, on ? fuerza : 0)
        const s = Object.assign({}, sonando); if (on) s[n] = true; else delete s[n]; sonando = s
    }
    Keys.onPressed: (ev) => {
        const k = ev.text.toUpperCase()
        if (k in mapa && !ev.isAutoRepeat) { tocar(base + 12 + mapa[k], true); ev.accepted = true }
        else if (k === "Z") { octava = Math.max(0, octava - 1); ev.accepted = true }
        else if (k === "X") { octava = Math.min(8, octava + 1); ev.accepted = true }
    }
    Keys.onReleased: (ev) => {
        const k = ev.text.toUpperCase()
        if (k in mapa && !ev.isAutoRepeat) { tocar(base + 12 + mapa[k], false); ev.accepted = true }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 10
        spacing: 8
        RowLayout {
            spacing: 6
            Text { text: "TECLADO · suena en la pista elegida"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8; Layout.fillWidth: true }
            Boton { text: "Oct −"; ayuda: "Una octava abajo (Z)"; onClicked: teclado.octava = Math.max(0, teclado.octava - 1) }
            Text { text: "C" + teclado.octava; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letra }
            Boton { text: "Oct +"; ayuda: "Una octava arriba (X)"; onClicked: teclado.octava = Math.min(8, teclado.octava + 1) }
            Text { text: "Fuerza"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; Layout.leftMargin: 10 }
            Slider { from: 1; to: 127; value: teclado.fuerza; onMoved: teclado.fuerza = Math.round(value); Layout.preferredWidth: 140 }
        }
        Item {
            id: teclas
            Layout.fillWidth: true
            Layout.fillHeight: true
            readonly property int blancas: 21
            readonly property real ancho: width / blancas
            // Blancas.
            Repeater {
                model: 21
                Rectangle {
                    required property int index
                    readonly property int nota: teclado.base + Math.floor(index / 7) * 12 + [0, 2, 4, 5, 7, 9, 11][index % 7]
                    x: index * teclas.ancho; width: teclas.ancho - 2; height: teclas.height
                    radius: 3
                    color: teclado.sonando[nota] ? Tema.acento : "#E8E8E8"
                    Text { visible: index % 7 === 0; anchors.bottom: parent.bottom; anchors.bottomMargin: 6; anchors.horizontalCenter: parent.horizontalCenter; text: "C" + (teclado.octava + Math.floor(index / 7)); color: "#666"; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                    MouseArea { anchors.fill: parent; onPressed: teclado.tocar(parent.nota, true); onReleased: teclado.tocar(parent.nota, false); onCanceled: teclado.tocar(parent.nota, false) }
                }
            }
            // Negras.
            Repeater {
                model: 21
                Rectangle {
                    required property int index
                    readonly property int grado: index % 7
                    readonly property int nota: teclado.base + Math.floor(index / 7) * 12 + [1, 3, -1, 6, 8, 10, -1][grado]
                    visible: grado !== 2 && grado !== 6
                    x: (index + 1) * teclas.ancho - teclas.ancho * 0.32; width: teclas.ancho * 0.62; height: teclas.height * 0.6
                    radius: 2
                    color: teclado.sonando[nota] ? Tema.acento : "#1A1A1A"
                    border.color: "#000"
                    MouseArea { anchors.fill: parent; onPressed: teclado.tocar(parent.nota, true); onReleased: teclado.tocar(parent.nota, false); onCanceled: teclado.tocar(parent.nota, false) }
                }
            }
        }
    }
}
