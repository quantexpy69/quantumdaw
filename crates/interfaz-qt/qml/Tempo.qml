// El tempo de la barra: la rueda lo sube o baja de a 1, arrastrar arriba o abajo lo cambia y un
// clic (cualquier botón) abre un recuadro para escribirlo, con −10/−1/+1/+10 y «Tap».
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    id: t
    implicitWidth: 74
    implicitHeight: Tema.alto
    radius: Tema.radio
    color: zona.containsMouse ? Tema.controlHover : Tema.control

    Text {
        anchors.centerIn: parent
        text: Motor.tempo.toFixed(Motor.tempo % 1 === 0 ? 0 : 2) + " bpm"
        font.family: Tema.fuente
        font.pixelSize: Tema.letra
        font.weight: Font.Medium
        color: Tema.acento
    }

    MouseArea {
        id: zona
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.AllButtons
        cursorShape: Qt.SizeVerCursor
        property real desde: 0
        property real tempoInicial: 120
        property bool movido: false
        onPressed: (m) => { desde = m.y; tempoInicial = Motor.tempo; movido = false }
        onPositionChanged: (m) => {
            if (!pressed) return
            const dy = desde - m.y
            if (Math.abs(dy) > 3) movido = true
            if (movido) Motor.ponerTempo(Math.round(tempoInicial + dy / 4))
        }
        onReleased: if (!movido) recuadro.open()
        onWheel: (r) => Motor.ponerTempo(Math.round(Motor.tempo) + (r.angleDelta.y > 0 ? 1 : -1))
    }

    ToolTip.visible: zona.containsMouse && !recuadro.opened
    ToolTip.delay: 700
    ToolTip.text: "Tempo: clic para escribirlo, arrastra o usa la rueda"

    Popup {
        id: recuadro
        y: t.height + 4
        padding: 10
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.borde }
        onOpened: campo.forceActiveFocus()
        ColumnLayout {
            spacing: 8
            RowLayout {
                spacing: 6
                SpinBox {
                    id: campo
                    from: 2000; to: 30000; stepSize: 100
                    editable: true
                    value: Math.round(Motor.tempo * 100)
                    property int decimales: 2
                    textFromValue: (v) => (v / 100).toFixed(v % 100 === 0 ? 0 : 2)
                    valueFromText: (s) => Math.round(parseFloat(s.replace(",", ".")) * 100)
                    onValueModified: Motor.ponerTempo(value / 100)
                    Layout.preferredWidth: 120
                }
                Text { text: "bpm"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            }
            RowLayout {
                spacing: 4
                Repeater {
                    model: [-10, -1, 1, 10]
                    Boton {
                        required property int modelData
                        text: (modelData > 0 ? "+" : "−") + Math.abs(modelData)
                        onClicked: Motor.ponerTempo(Math.round(Motor.tempo) + modelData)
                    }
                }
                Boton {
                    text: "Tap"
                    ayuda: "Toca al ritmo: el tempo sale del promedio de los toques"
                    onClicked: Motor.tap()
                }
            }
        }
    }
}
