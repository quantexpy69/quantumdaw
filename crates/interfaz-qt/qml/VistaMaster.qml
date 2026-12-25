// La vista Master: sonoridad EBU R128 (momentánea, corto plazo, integrada), true peak, rango y
// correlación, y el historial de corto plazo contra el objetivo de entrega.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    color: Tema.fondo
    FrameAnimation { running: parent.visible; onTriggered: Master.actualizar() }

    component Dato: Column {
        property string titulo
        property string valor
        property color tinta: Tema.texto
        spacing: 2
        Text { text: parent.titulo; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8 }
        Text { text: parent.valor; color: parent.tinta; font.family: Tema.fuente; font.pixelSize: 22; font.weight: Font.Medium; font.features: { "tnum": 1 } }
    }
    function lufs(v) { return v <= -119 ? "—" : v.toFixed(1) }

    RowLayout {
        anchors.fill: parent
        anchors.margins: 14
        spacing: 18
        ColumnLayout {
            spacing: 12
            Layout.preferredWidth: 320
            Layout.maximumWidth: 320
            Layout.fillHeight: true
            GridLayout {
                columns: 3
                columnSpacing: 22
                rowSpacing: 10
                Dato { titulo: "MOMENTÁNEA"; valor: lufs(Master.momentaneo) }
                Dato { titulo: "CORTO PLAZO"; valor: lufs(Master.corto) }
                Dato { titulo: "INTEGRADA"; valor: lufs(Master.integrado); tinta: Math.abs(Master.integrado - Master.objetivoLufs) <= 1 ? Tema.verde : Tema.acento }
                Dato { titulo: "TRUE PEAK"; valor: Master.pico <= -119 ? "—" : Master.pico.toFixed(1); tinta: Master.pico > Master.objetivoPico ? Tema.grabar : Tema.texto }
                Dato { titulo: "RANGO (LRA)"; valor: Master.rango.toFixed(1) }
                Dato { titulo: "CORRELACIÓN"; valor: Master.correlacion.toFixed(2); tinta: Master.correlacion < 0 ? Tema.grabar : Tema.texto }
            }
            Text { text: "Objetivo de entrega"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            ComboBox {
                Layout.fillWidth: true
                model: Master.objetivos.split("\n")
                currentIndex: Master.objetivo
                onActivated: (i) => Master.ponerObjetivo(i)
            }
            Boton { text: "Volver a medir"; ayuda: "Reinicia la integrada, el true peak y el historial"; onClicked: Master.reiniciar() }
        }
        // Historial de corto plazo.
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: Tema.panel
            radius: 4
            Canvas {
                id: historia
                anchors.fill: parent
                anchors.margins: 10
                readonly property var valores: Master.historia.length > 0 ? Master.historia.split(",").map(Number) : []
                onValoresChanged: requestPaint()
                onPaint: {
                    const g = getContext("2d")
                    g.reset()
                    const y = (l) => height - (Math.max(-40, Math.min(0, l)) + 40) / 40 * height
                    g.strokeStyle = "#2A2A2A"; g.lineWidth = 1
                    for (let l = -40; l <= 0; l += 6) { g.beginPath(); g.moveTo(0, y(l)); g.lineTo(width, y(l)); g.stroke() }
                    g.strokeStyle = Tema.verde; g.setLineDash([4, 4])
                    g.beginPath(); g.moveTo(0, y(Master.objetivoLufs)); g.lineTo(width, y(Master.objetivoLufs)); g.stroke()
                    g.setLineDash([])
                    const v = valores
                    if (v.length < 2) return
                    g.strokeStyle = Tema.acento; g.lineWidth = 2
                    g.beginPath()
                    for (let i = 0; i < v.length; i++) {
                        const x = width - (v.length - 1 - i) * (width / 179)
                        if (i === 0) g.moveTo(x, y(v[i])); else g.lineTo(x, y(v[i]))
                    }
                    g.stroke()
                }
            }
            Text { x: 14; y: 8; text: "Corto plazo (36 s) · la línea verde es el objetivo"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
        }
    }
}
