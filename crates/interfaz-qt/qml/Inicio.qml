// Página de inicio: las canciones recientes a la izquierda y una nueva a la derecha (título,
// tempo, compás y los datos de la canción: artista, álbum, género…).
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    id: inicio
    color: Tema.fondo
    signal pedirAbrir()

    RowLayout {
        anchors.fill: parent
        anchors.margins: 32
        spacing: 32

        // Recientes.
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 10
            RowLayout {
                Text {
                    text: "Canciones recientes"
                    font.family: Tema.fuente
                    font.pixelSize: 20
                    font.weight: Font.Medium
                    color: Tema.texto
                    Layout.fillWidth: true
                }
                Boton { icono: "abrir"; text: "Abrir otra…"; onClicked: inicio.pedirAbrir() }
            }
            ListView {
                id: lista
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                spacing: 4
                model: Cancion.recientes.length > 0 ? Cancion.recientes.split("\n") : []
                delegate: Rectangle {
                    id: fila
                    required property string modelData
                    readonly property var partes: modelData.split("\t")
                    width: lista.width
                    height: 52
                    radius: Tema.radio
                    color: zona.containsMouse ? Tema.control : Tema.panel
                    border.color: zona.containsMouse ? Tema.acento : "transparent"
                    Column {
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.left: parent.left
                        anchors.leftMargin: 14
                        anchors.right: parent.right
                        anchors.rightMargin: 14
                        spacing: 2
                        Text { text: fila.partes[0]; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; elide: Text.ElideRight; width: parent.width }
                        Text { text: fila.partes[1] || ""; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; elide: Text.ElideMiddle; width: parent.width }
                    }
                    MouseArea {
                        id: zona
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: Cancion.abrir(fila.partes[1])
                    }
                }
                Text {
                    anchors.centerIn: parent
                    visible: lista.count === 0
                    text: "Todavía no hay canciones recientes"
                    color: Tema.textoApagado
                    font.family: Tema.fuente
                }
            }
        }

        // Nueva.
        Rectangle {
            Layout.preferredWidth: 420
            Layout.fillHeight: true
            color: Tema.panel
            radius: 4
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 20
                spacing: 10
                Text { text: "Canción nueva"; font.family: Tema.fuente; font.pixelSize: 20; font.weight: Font.Medium; color: Tema.texto }
                Text { text: "Título"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                TextField {
                    id: titulo
                    Layout.fillWidth: true
                    placeholderText: "Canción nueva"
                    font.family: Tema.fuente
                    color: Tema.texto
                    background: Rectangle { color: Tema.fondo; radius: Tema.radio; border.color: titulo.activeFocus ? Tema.acento : Tema.borde }
                    onAccepted: crear.clicked()
                }
                RowLayout {
                    spacing: 10
                    ColumnLayout {
                        Text { text: "Tempo"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                        SpinBox { id: tempo; from: 20; to: 300; value: 120; editable: true }
                    }
                    ColumnLayout {
                        Text { text: "Compás"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                        ComboBox { id: compas; model: ["2/4", "3/4", "4/4", "5/4", "6/8", "7/8", "12/8"]; currentIndex: 2 }
                    }
                }
                Text { text: "Datos de la canción"; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8; Layout.topMargin: 6 }
                Flickable {
                    id: hoja
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    contentHeight: datos.height
                    clip: true
                    ScrollBar.vertical: ScrollBar {}
                    CamposDatos {
                        id: datos
                        width: hoja.width - 10
                        conTitulo: false
                        onAceptado: crear.clicked()
                        Component.onCompleted: cargar({ "anio": String(new Date().getFullYear()) })
                    }
                }
                Text { text: "Se pueden cambiar después en Archivo → Datos de la canción."; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                Boton {
                    id: crear
                    text: "Crear y abrir"
                    icono: "mas"
                    encendido: true
                    Layout.alignment: Qt.AlignRight
                    onClicked: {
                        const p = compas.currentText.split("/")
                        Cancion.nueva(titulo.text, tempo.value, parseInt(p[0]), parseInt(p[1]), JSON.stringify(datos.leer()))
                    }
                }
            }
        }
    }
}
