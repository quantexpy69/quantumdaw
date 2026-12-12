// Vúmetro del master: barra horizontal en dB (−60 a +6), verde, amarillo cerca de 0 y rojo si
// pasa. El pico se lee a la derecha.
import QtQuick

Item {
    id: v
    property real nivel: 0
    implicitWidth: 120
    implicitHeight: 12
    readonly property real db: nivel > 0 ? 20 * Math.log(nivel) / Math.LN10 : -100
    readonly property real fraccion: Math.max(0, Math.min(1, (db + 60) / 66))

    Rectangle {
        anchors.fill: parent
        radius: 2
        color: Tema.fondo
        border.color: Tema.linea
    }
    Rectangle {
        x: 1; y: 1
        height: parent.height - 2
        width: (parent.width - 2) * v.fraccion
        radius: 1
        gradient: Gradient {
            orientation: Gradient.Horizontal
            GradientStop { position: 0.0; color: Tema.verde }
            GradientStop { position: 0.8; color: Tema.verde }
            GradientStop { position: 0.92; color: Tema.amarillo }
            GradientStop { position: 1.0; color: Tema.grabar }
        }
    }
}
