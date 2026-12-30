// El panel de abajo: pestañas con los dispositivos de la pista, los editores, el mixer, el
// Master y el teclado. Las que todavía no llegaron a Qt dicen en qué etapa vienen.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    id: panel
    color: Tema.panel
    property int pestana: 5
    function verNotas() { pianoRoll.verComienzo() }
    signal cerrar()

    readonly property var pestanas: [["Dispositivos", ""], ["Piano roll", ""], ["Patrón", ""], ["Audio", ""], ["Matizar", "Q4"], ["Mixer", ""], ["Master", ""], ["Teclado", ""]]

    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 26
            color: Tema.barra
            Row {
                anchors.right: parent.right; anchors.rightMargin: 4; anchors.verticalCenter: parent.verticalCenter
                AbstractButton {
                    implicitWidth: 22; implicitHeight: 20
                    hoverEnabled: true
                    ToolTip.visible: hovered
                    ToolTip.delay: 600
                    ToolTip.text: "Cerrar este panel"
                    background: Rectangle { radius: Tema.radio; color: parent.hovered ? Tema.controlHover : "transparent" }
                    contentItem: Icono { nombre: "cerrar"; color: Tema.textoSuave; width: 10; height: 10 }
                    onClicked: panel.cerrar()
                }
            }
            Row {
                x: 6
                anchors.verticalCenter: parent.verticalCenter
                spacing: 2
                Repeater {
                    model: panel.pestanas
                    AbstractButton {
                        required property var modelData
                        required property int index
                        implicitWidth: et.implicitWidth + 22
                        implicitHeight: 22
                        hoverEnabled: true
                        onClicked: panel.pestana = index
                        background: Rectangle {
                            radius: Tema.radio
                            color: panel.pestana === index ? Tema.control : (parent.hovered ? "#262626" : "transparent")
                            Rectangle { visible: panel.pestana === index; anchors.bottom: parent.bottom; width: parent.width; height: 2; color: Tema.acento }
                        }
                        contentItem: Text {
                            id: et
                            text: modelData[0]
                            horizontalAlignment: Text.AlignHCenter
                            verticalAlignment: Text.AlignVCenter
                            color: panel.pestana === index ? Tema.texto : Tema.textoSuave
                            font.family: Tema.fuente
                            font.pixelSize: Tema.letraChica
                        }
                    }
                }
            }
        }
        StackLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: panel.pestana
            VistaDispositivos {}
            VistaPianoRoll { id: pianoRoll }
            VistaPatron {}
            VistaAudio {}
            Repeater {
                model: 1
                Rectangle {
                    color: Tema.fondo
                    Text {
                        anchors.centerIn: parent
                        text: panel.pestanas[index + 4][0] + " llega a Qt en la etapa " + panel.pestanas[index + 4][1]
                        color: Tema.textoApagado
                        font.family: Tema.fuente
                    }
                }
            }
            VistaMixer {}
            VistaMaster {}
            Teclado {}
        }
    }
    Marco {}
}
