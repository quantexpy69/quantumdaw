// Una opción que se elige con un clic: texto, un renglón chico debajo y un punto de color.
import QtQuick
import Quantum

Rectangle {
    id: chip
    property string texto
    property string sub: ""
    property bool elegido: false
    property color punto: "transparent"
    property bool habilitado: true
    signal clic()
    implicitWidth: Math.max(60, fila.implicitWidth + 20)
    implicitHeight: sub.length > 0 ? 44 : 30
    radius: 4
    opacity: habilitado ? 1 : 0.45
    color: elegido ? Qt.rgba(Tema.acento.r, Tema.acento.g, Tema.acento.b, 0.18) : (ma.containsMouse ? Tema.controlHover : Tema.control)
    border.color: elegido ? Tema.acento : (ma.containsMouse ? Tema.marcoClaro : Tema.marco)
    Behavior on color { ColorAnimation { duration: 90 } }
    Row {
        id: fila
        anchors.centerIn: parent
        spacing: 7
        Rectangle { visible: chip.punto.a > 0; anchors.verticalCenter: parent.verticalCenter; width: 9; height: 9; radius: 5; color: chip.punto }
        Column {
            anchors.verticalCenter: parent.verticalCenter
            Text { text: chip.texto; color: chip.elegido ? Tema.texto : Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; font.weight: Font.Medium }
            Text { visible: chip.sub.length > 0; text: chip.sub; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
        }
    }
    MouseArea { id: ma; anchors.fill: parent; hoverEnabled: true; enabled: chip.habilitado; cursorShape: Qt.PointingHandCursor; onClicked: chip.clic() }
}
