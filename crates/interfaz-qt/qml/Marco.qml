// El marco claro de un recuadro (se pone encima del contenido, sin tapar los clics): así cada zona
// del DAW queda bien separada, con las esquinas apenas redondeadas.
import QtQuick
import Quantum

Rectangle {
    anchors.fill: parent
    color: "transparent"
    radius: 4
    border.width: 1
    border.color: Tema.marco
    z: 1000
}
