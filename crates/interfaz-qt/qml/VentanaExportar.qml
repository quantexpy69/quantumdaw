// Exportar (Archivo → Exportar…, Ctrl+E): la mezcla o las pistas por separado, en qué formato, qué
// parte de la canción y en qué carpeta. Al terminar dice el pico y la sonoridad y abre la carpeta.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import Quantum

Popup {
    id: v
    anchors.centerIn: Overlay.overlay
    width: 560
    padding: 0
    modal: true
    focus: true
    closePolicy: avance.activo ? Popup.NoAutoClose : Popup.CloseOnEscape
    background: Rectangle { color: Tema.panel; radius: 6; border.color: Tema.marcoClaro }

    property var info: ({ nombre: "", carpeta: "", formatos: [], cancion: 0, bucle: 0, rango: 0, solo: false, pistas: [] })
    property var avance: ({ activo: false, fraccion: 0, texto: "", ruta: "", alerta: false })
    readonly property bool activo: avance.activo
    property bool separadas: false
    property int formato: 1
    property string tramo: "cancion"
    property bool conMaster: false
    property var elegidas: ({})
    // La carpeta elegida a mano (vacía: «Rendered», dentro de la canción).
    property string otraCarpeta: ""
    readonly property string carpeta: otraCarpeta.length > 0 ? otraCarpeta : info.carpeta
    readonly property var ks: info.pistas.filter((p) => elegidas[p.k]).map((p) => p.k)
    readonly property bool puede: !activo && info[tramo] > 0 && (!separadas || ks.length > 0)

    function abrir() {
        if (visible) return
        const antes = info.carpeta
        info = JSON.parse(Exportador.info())
        if (info.carpeta !== antes) otraCarpeta = ""
        avance = JSON.parse(Exportador.avance())
        if (info[tramo] <= 0) tramo = "cancion"
        nombre.text = info.nombre
        const e = {}
        for (const p of info.pistas) e[p.k] = p.elegida
        elegidas = e
        open()
    }
    function empezar() {
        if (!puede) return
        Exportador.exportar(JSON.stringify({ nombre: nombre.text, carpeta: carpeta, formato: formato, rango: tramo, pistas: separadas ? ks : [], master: conMaster }))
        avance = JSON.parse(Exportador.avance())
    }
    function duracion(s) { return Math.floor(s / 60) + ":" + String(Math.floor(s % 60)).padStart(2, "0") }

    Timer {
        interval: 100
        repeat: true
        running: v.avance.activo
        onTriggered: v.avance = JSON.parse(Exportador.avance())
    }
    FolderDialog {
        id: elegir
        title: "Carpeta para lo exportado"
        onAccepted: v.otraCarpeta = decodeURIComponent(selectedFolder.toString().replace(/^file:\/\//, ""))
    }

    component Titulo: Text { color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }

    contentItem: ColumnLayout {
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 44
            color: Tema.barra
            radius: 6
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 6; color: Tema.barra }
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Tema.marco }
            Text { anchors.verticalCenter: parent.verticalCenter; x: 18; text: "Exportar"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: 16; font.weight: Font.Medium }
        }

        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: 18
            spacing: 8

            Titulo { text: "Qué" }
            RowLayout {
                spacing: 8
                Chip { Layout.fillWidth: true; Layout.preferredWidth: 1; texto: "La mezcla"; sub: "un archivo, con el Master"; elegido: !v.separadas; habilitado: !v.activo; onClic: v.separadas = false }
                Chip { Layout.fillWidth: true; Layout.preferredWidth: 1; texto: "Pistas por separado"; sub: "un archivo por pista"; elegido: v.separadas; habilitado: !v.activo; onClic: v.separadas = true }
            }

            // Las pistas: clic para incluirlas o no.
            ScrollView {
                visible: v.separadas
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(150, flujo.implicitHeight)
                contentWidth: availableWidth
                clip: true
                Flow {
                    id: flujo
                    width: parent.width
                    spacing: 6
                    Repeater {
                        model: v.info.pistas
                        Chip {
                            required property var modelData
                            texto: modelData.nombre + (modelData.callada ? " (apagada)" : "")
                            punto: modelData.color
                            elegido: !!v.elegidas[modelData.k]
                            habilitado: !v.activo
                            onClic: { const e = Object.assign({}, v.elegidas); e[modelData.k] = !e[modelData.k]; v.elegidas = e }
                        }
                    }
                }
            }
            RowLayout {
                visible: v.separadas
                spacing: 8
                Chip { texto: "Con los efectos del Master"; elegido: v.conMaster; habilitado: !v.activo; onClic: v.conMaster = !v.conMaster }
                Text {
                    Layout.fillWidth: true
                    wrapMode: Text.WordWrap
                    text: "Cada pista sale como suena en la mezcla, con su parte de los buses y envíos."
                    color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini
                }
            }

            Titulo { Layout.topMargin: 4; text: "Formato" }
            Flow {
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: v.info.formatos
                    Chip {
                        required property string modelData
                        required property int index
                        texto: modelData
                        elegido: v.formato === index
                        habilitado: !v.activo
                        onClic: v.formato = index
                    }
                }
            }

            Titulo { Layout.topMargin: 4; text: "Qué parte" }
            RowLayout {
                spacing: 8
                Repeater {
                    model: [["cancion", "Toda la canción"], ["bucle", "El bucle"], ["rango", "El rango elegido"]]
                    Chip {
                        required property var modelData
                        Layout.fillWidth: true
                        Layout.preferredWidth: 1
                        texto: modelData[1]
                        sub: v.info[modelData[0]] > 0 ? v.duracion(v.info[modelData[0]]) : (modelData[0] === "cancion" ? "está vacía" : "no hay")
                        elegido: v.tramo === modelData[0]
                        habilitado: !v.activo && v.info[modelData[0]] > 0
                        onClic: v.tramo = modelData[0]
                    }
                }
            }

            GridLayout {
                Layout.fillWidth: true
                Layout.topMargin: 6
                columns: 3
                columnSpacing: 10
                rowSpacing: 6
                Titulo { text: "Nombre" }
                TextField {
                    id: nombre
                    Layout.fillWidth: true
                    Layout.columnSpan: 2
                    implicitHeight: 28
                    enabled: !v.activo
                    font.family: Tema.fuente
                    font.pixelSize: Tema.letraChica
                    color: Tema.texto
                    background: Rectangle { color: Tema.fondo; radius: Tema.radio; border.color: nombre.activeFocus ? Tema.acento : Tema.borde }
                    onAccepted: v.empezar()
                }
                Titulo { text: "Carpeta" }
                Text {
                    Layout.fillWidth: true
                    elide: Text.ElideMiddle
                    text: v.carpeta
                    color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica
                }
                Chip { texto: "Cambiar…"; habilitado: !v.activo; onClic: elegir.open() }
            }

            Text {
                visible: v.info.solo && !v.separadas
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: "Hay pistas en solo: en la mezcla van a salir solamente esas."
                color: Tema.amarillo; font.family: Tema.fuente; font.pixelSize: Tema.letraChica
            }

            // ── Avance y resultado ──
            Rectangle {
                visible: v.activo
                Layout.fillWidth: true
                Layout.topMargin: 6
                implicitHeight: 6
                radius: 3
                color: Tema.canal
                Rectangle {
                    width: parent.width * Math.max(0.02, v.avance.fraccion)
                    height: parent.height
                    radius: 3
                    color: Tema.acento
                    Behavior on width { NumberAnimation { duration: 100 } }
                }
            }
            Text {
                visible: v.avance.texto.length > 0
                Layout.fillWidth: true
                wrapMode: Text.WordWrap
                text: v.avance.texto
                color: v.avance.alerta ? Tema.amarillo : Tema.textoSuave
                font.family: Tema.fuente; font.pixelSize: Tema.letraChica
            }

            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: 6
                spacing: 8
                Chip { visible: !v.activo && v.avance.ruta.length > 0; texto: "Abrir la carpeta"; onClic: Qt.openUrlExternally("file://" + v.avance.ruta.split("/").map(encodeURIComponent).join("/")) }
                Item { Layout.fillWidth: true }
                Chip { texto: v.activo ? "Cancelar" : "Cerrar"; onClic: v.activo ? Exportador.cancelar() : v.close() }
                Chip { texto: "Exportar"; elegido: true; habilitado: v.puede; onClic: v.empezar() }
            }
        }
    }
}
