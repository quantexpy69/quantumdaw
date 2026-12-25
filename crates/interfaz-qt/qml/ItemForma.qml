// Una forma de curva en un menú: su dibujo, su nombre y, si es la que está puesta, en naranja.
import QtQuick
import QtQuick.Controls
import Quantum

MenuItem {
    id: it
    property int forma: 0
    property bool baja: false
    property bool actual: false
    readonly property var nombres: ["Natural", "Recta", "Suave en S", "Lenta al empezar", "Rápida al empezar"]
    readonly property color tinta: actual ? Tema.acento : Tema.texto
    text: nombres[forma]
    contentItem: Row {
        spacing: 10
        Canvas {
            width: 30; height: 16
            anchors.verticalCenter: parent.verticalCenter
            property color tinta: it.tinta
            onTintaChanged: requestPaint()
            // Las mismas fórmulas que el motor (engine/src/curvas.rs).
            function valor(x) {
                switch (it.forma) {
                case 0: return Math.sin(x * Math.PI / 2)
                case 1: return x
                case 2: return x * x * (3 - 2 * x)
                case 3: return x * x * x
                }
                return 1 - Math.pow(1 - x, 3)
            }
            onPaint: {
                const c = getContext("2d")
                c.reset()
                c.strokeStyle = tinta
                c.lineWidth = 1.6
                c.beginPath()
                for (let i = 0; i <= 28; i++) {
                    const u = i / 28
                    const y = 14.5 - valor(it.baja ? 1 - u : u) * 13
                    if (i === 0) c.moveTo(1, y)
                    else c.lineTo(1 + i, y)
                }
                c.stroke()
            }
        }
        Text {
            text: it.text
            color: it.tinta
            font.family: Tema.fuente
            font.pixelSize: Tema.letra
            anchors.verticalCenter: parent.verticalCenter
        }
    }
}
