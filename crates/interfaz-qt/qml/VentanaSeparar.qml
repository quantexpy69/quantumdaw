// Separar en pistas con IA (clic derecho en una región de audio): se elige el modelo (4 o 6
// partes), qué partes se quieren y si lo demás va junto en «Resto». Separa dentro de QUANTUM,
// con barra de avance y Cancelar; las pistas nuevas quedan debajo, alineadas con la región.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Popup {
    id: v
    anchors.centerIn: Overlay.overlay
    width: 520
    padding: 0
    modal: true
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle { color: Tema.panel; radius: 6; border.color: Tema.marcoClaro }

    property var info: ({ region: "", segundos: 0, audio: false, modelos: [] })
    property string modelo: "4"
    property var elegidas: ({})
    property bool resto: true
    property var avance: ({ activo: false, fraccion: 0, texto: "" })
    readonly property var actual: info.modelos.find(m => m.id === modelo) || { fuentes: [], tamano: "", instalado: true, nombre: "" }

    function abrir() {
        info = JSON.parse(Separador.info())
        avance = JSON.parse(Separador.avance())
        if (!avance.activo) avance = { activo: false, fraccion: 0, texto: "" }
        if (Object.keys(elegidas).length === 0) todas()
        open()
    }
    function todas() {
        const e = {}
        for (const f of actual.fuentes) e[f.id] = true
        elegidas = e
    }
    function mascara() {
        let m = 0
        for (const f of actual.fuentes) if (elegidas[f.id]) m |= (1 << f.id)
        return m
    }
    function cuantas() {
        let n = 0
        for (const f of actual.fuentes) if (elegidas[f.id]) n++
        return n
    }
    onModeloChanged: todas()

    Timer {
        interval: 200
        repeat: true
        running: v.visible || v.avance.activo
        onTriggered: v.avance = JSON.parse(Separador.avance())
    }

    component Chip: Rectangle {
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
            Rectangle { visible: chip.punto !== "transparent"; anchors.verticalCenter: parent.verticalCenter; width: 9; height: 9; radius: 5; color: chip.punto }
            Column {
                anchors.verticalCenter: parent.verticalCenter
                Text { text: chip.texto; color: chip.elegido ? Tema.texto : Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; font.weight: Font.Medium }
                Text { visible: chip.sub.length > 0; text: chip.sub; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
            }
        }
        MouseArea { id: ma; anchors.fill: parent; hoverEnabled: true; enabled: chip.habilitado; cursorShape: Qt.PointingHandCursor; onClicked: chip.clic() }
    }

    contentItem: ColumnLayout {
        spacing: 0
        // ── Encabezado ──
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 58
            color: Tema.barra
            radius: 6
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 6; color: Tema.barra }
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Tema.marco }
            ColumnLayout {
                anchors.fill: parent
                anchors.leftMargin: 18
                anchors.rightMargin: 18
                spacing: 2
                Item { Layout.fillHeight: true }
                Text { text: "Separar en pistas"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: 16; font.weight: Font.Medium }
                Text {
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                    text: v.info.audio ? "«" + v.info.region + "» · " + Math.round(v.info.segundos) + " s de audio" : "Elige una región de audio"
                    color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraChica
                }
                Item { Layout.fillHeight: true }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: 18
            spacing: 10

            Text { text: "Modelo"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            RowLayout {
                spacing: 8
                Repeater {
                    model: v.info.modelos
                    Chip {
                        required property var modelData
                        Layout.fillWidth: true
                        texto: modelData.id + " partes"
                        sub: modelData.instalado ? "listo" : "se descarga la primera vez (" + modelData.tamano + ")"
                        elegido: v.modelo === modelData.id
                        habilitado: !v.avance.activo
                        onClic: v.modelo = modelData.id
                    }
                }
            }
            Text {
                visible: v.modelo === "6"
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: "La guitarra y el piano salen menos limpios que la voz, la batería y el bajo."
                color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini
            }

            Text { Layout.topMargin: 4; text: "Partes"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            Flow {
                Layout.fillWidth: true
                spacing: 8
                Repeater {
                    model: v.actual.fuentes
                    Chip {
                        required property var modelData
                        texto: modelData.nombre
                        punto: modelData.color
                        elegido: !!v.elegidas[modelData.id]
                        habilitado: !v.avance.activo
                        onClic: { const e = Object.assign({}, v.elegidas); e[modelData.id] = !e[modelData.id]; v.elegidas = e }
                    }
                }
            }
            Chip {
                visible: v.cuantas() < v.actual.fuentes.length
                texto: v.cuantas() === 1 && v.elegidas[0] ? "Lo demás junto en «Acompañamiento»" : "Lo demás junto en «Resto»"
                elegido: v.resto
                habilitado: !v.avance.activo
                onClic: v.resto = !v.resto
            }

            // ── Avance ──
            ColumnLayout {
                Layout.fillWidth: true
                Layout.topMargin: 6
                spacing: 6
                visible: v.avance.activo || v.avance.texto.length > 0
                Rectangle {
                    visible: v.avance.activo
                    Layout.fillWidth: true
                    implicitHeight: 6
                    radius: 3
                    color: Tema.canal
                    Rectangle {
                        width: parent.width * Math.max(0.02, Math.min(1, v.avance.fraccion))
                        height: parent.height
                        radius: 3
                        color: Tema.acento
                        Behavior on width { NumberAnimation { duration: 180 } }
                    }
                }
                Text {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: v.avance.texto
                    color: v.avance.activo ? Tema.textoSuave : Tema.textoApagado
                    font.family: Tema.fuente; font.pixelSize: Tema.letraChica
                }
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: 6
                spacing: 8
                Text {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: "Corre en tu equipo, sin internet (salvo la primera descarga). La región queda silenciada; Ctrl+Z lo deshace."
                    color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini
                }
                Chip { texto: v.avance.activo ? "Cancelar" : "Cerrar"; onClic: v.avance.activo ? Separador.cancelar() : v.close() }
                Chip {
                    texto: "Separar"
                    elegido: true
                    habilitado: !v.avance.activo && v.info.audio && (v.cuantas() > 0 || v.resto)
                    onClic: { Separador.separar(v.modelo, v.mascara(), v.resto && v.cuantas() < v.actual.fuentes.length); v.avance = JSON.parse(Separador.avance()) }
                }
            }
        }
    }
}
