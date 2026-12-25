// Botón cuadrado de QUANTUM (radio chico): ícono, texto o los dos. `encendido` lo pinta con el
// color de su función (naranja si no se dice otro).
import QtQuick
import QtQuick.Controls.Basic

AbstractButton {
    id: b
    property string icono: ""
    property bool encendido: false
    property color colorEncendido: Tema.acento
    property string ayuda: ""
    implicitHeight: Tema.alto
    implicitWidth: Math.max(Tema.alto, fila.implicitWidth + 14)
    hoverEnabled: true
    focusPolicy: Qt.NoFocus

    ToolTip.visible: hovered && ayuda.length > 0
    ToolTip.delay: 600
    ToolTip.text: ayuda

    background: Rectangle {
        radius: Tema.radio
        color: b.encendido ? b.colorEncendido : (b.down ? Tema.borde : (b.hovered ? Tema.controlHover : Tema.control))
        border.width: 1
        border.color: b.encendido ? Qt.darker(b.colorEncendido, 1.25) : (b.hovered ? Tema.marcoClaro : Tema.marco)
    }
    contentItem: Item {
        Row {
            id: fila
            anchors.centerIn: parent
            spacing: 6
            Icono {
                visible: b.icono.length > 0
                nombre: b.icono
                width: 14; height: 14
                anchors.verticalCenter: parent.verticalCenter
                color: b.encendido ? "#141414" : Tema.texto
            }
            Text {
                visible: b.text.length > 0
                text: b.text
                font.family: Tema.fuente
                font.pixelSize: Tema.letraChica
                color: b.encendido ? "#141414" : Tema.texto
                anchors.verticalCenter: parent.verticalCenter
            }
        }
    }
}
