// Perilla redonda: arrastrar arriba o abajo la gira (Mayús: fino), la rueda también, y doble clic
// vuelve al valor por defecto. `bipolar` pinta el arco desde el centro (paneo).
import QtQuick
import Quantum

Item {
    id: p
    property string titulo: ""
    property real valor: 0          // en [desde, hasta]
    property real desde: 0
    property real hasta: 1
    property real defecto: 0
    property bool bipolar: false
    property string texto: ""
    signal cambiado(real v)
    implicitWidth: 60
    implicitHeight: 70
    readonly property real fraccion: (valor - desde) / Math.max(1e-9, hasta - desde)

    Text {
        anchors.horizontalCenter: parent.horizontalCenter
        text: p.titulo
        color: Tema.textoApagado
        font.family: Tema.fuente
        font.pixelSize: Tema.letraMini
        font.letterSpacing: 0.6
    }
    Canvas {
        id: lienzo
        y: 14
        width: parent.width; height: 40
        onPaint: {
            const g = getContext("2d")
            g.reset()
            const cx = width / 2, cy = height / 2, r = 13
            const a0 = Math.PI * 0.75, a1 = Math.PI * 2.25
            g.lineCap = "round"
            g.lineWidth = 3
            g.strokeStyle = "#333336"
            g.beginPath(); g.arc(cx, cy, r + 4, a0, a1); g.stroke()
            const av = a0 + (a1 - a0) * Math.max(0, Math.min(1, p.fraccion))
            const ac = (a0 + a1) / 2
            g.strokeStyle = Tema.acento
            g.beginPath()
            if (p.bipolar) { if (av >= ac) g.arc(cx, cy, r + 4, ac, av); else g.arc(cx, cy, r + 4, av, ac) }
            else g.arc(cx, cy, r + 4, a0, av)
            g.stroke()
            const grad = g.createLinearGradient(0, cy - r, 0, cy + r)
            grad.addColorStop(0, "#3A3A3E"); grad.addColorStop(1, "#202023")
            g.fillStyle = grad
            g.beginPath(); g.arc(cx, cy, r, 0, Math.PI * 2); g.fill()
            g.strokeStyle = "#0E0E0E"; g.lineWidth = 1
            g.beginPath(); g.arc(cx, cy, r, 0, Math.PI * 2); g.stroke()
            g.strokeStyle = "#F2F2F2"; g.lineWidth = 2.2
            g.beginPath(); g.moveTo(cx + Math.cos(av) * 5, cy + Math.sin(av) * 5); g.lineTo(cx + Math.cos(av) * (r - 3), cy + Math.sin(av) * (r - 3)); g.stroke()
        }
        Connections { target: p; function onFraccionChanged() { lienzo.requestPaint() } }
        MouseArea {
            anchors.fill: parent
            cursorShape: Qt.SizeVerCursor
            property real y0: 0
            property real v0: 0
            onPressed: (m) => { y0 = m.y; v0 = p.valor }
            onPositionChanged: (m) => {
                const fino = (m.modifiers & Qt.ShiftModifier) ? 0.2 : 1
                const v = v0 + (y0 - m.y) / 150 * (p.hasta - p.desde) * fino
                p.cambiado(Math.max(p.desde, Math.min(p.hasta, v)))
            }
            onDoubleClicked: p.cambiado(p.defecto)
            onWheel: (r) => p.cambiado(Math.max(p.desde, Math.min(p.hasta, p.valor + (r.angleDelta.y > 0 ? 1 : -1) * (p.hasta - p.desde) / 50)))
        }
    }
    Text {
        anchors.horizontalCenter: parent.horizontalCenter
        y: 55
        text: p.texto
        color: Tema.acento
        font.family: Tema.fuente
        font.pixelSize: Tema.letraChica
        font.weight: Font.Medium
    }
}
