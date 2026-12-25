// Botón redondo de pista (M, S, R, I…) con el color de su función.
import QtQuick
import QtQuick.Controls.Basic
import Quantum

AbstractButton {
    id: b
    property color color: Tema.acento
    property bool encendido: false
    property string letra: ""
    property string ayuda: ""
    implicitWidth: 26; implicitHeight: 26
    hoverEnabled: true
    focusPolicy: Qt.NoFocus
    ToolTip.visible: hovered && ayuda.length > 0
    ToolTip.delay: 500
    ToolTip.text: ayuda
    background: Rectangle {
        radius: width / 2
        color: b.encendido ? b.color : "#2B2B2E"
        border.width: 1.2
        border.color: Qt.rgba(b.color.r, b.color.g, b.color.b, b.encendido ? 0.9 : 0.55)
    }
    contentItem: Text {
        text: b.letra
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        color: b.encendido ? "#141414" : b.color
        font.family: Tema.fuente
        font.pixelSize: 11
        font.weight: Font.DemiBold
    }
}
