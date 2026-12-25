// El editor de audio (pestaña del panel de abajo): la región de audio elegida sobre su archivo.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    id: vista
    color: Tema.fondo
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 32
            color: Tema.barra
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 8
                anchors.rightMargin: 8
                spacing: 6
                Text { text: "AUDIO · " + (editor.hay ? editor.titulo : "elige una región de audio"); color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8; Layout.fillWidth: true }
                Boton { text: "Recortar"; encendido: editor.modo === 0; ayuda: "Arrastra los tiradores de inicio y fin"; onClicked: editor.ponerModo(0) }
                Boton { text: "Ganancia"; encendido: editor.modo === 1; ayuda: "Clic agrega un punto, arrastrar lo mueve, clic derecho o doble clic lo borra"; onClicked: editor.ponerModo(1) }
                Boton { text: "Tiempo"; encendido: editor.modo === 2; ayuda: "Marcadores en los ataques: arrastrar uno estira lo que hay entre sus vecinos; doble clic agrega; clic derecho quita"; onClicked: editor.ponerModo(2) }
                Item { width: 10 }
                Boton { text: "Región"; ayuda: "Encuadrar la región"; onClicked: editor.encuadrar(false) }
                Boton { text: "Archivo"; ayuda: "Ver el archivo entero"; onClicked: editor.encuadrar(true) }
            }
        }
        EditorAudio {
        antialiasing: true
            id: editor
            Layout.fillWidth: true
            Layout.fillHeight: true
            fillColor: "#131313"
        }
    }
    FrameAnimation { running: vista.visible; onTriggered: editor.actualizar(Motor.segundos) }
    MouseArea {
        x: editor.x; y: editor.y; width: editor.width; height: editor.height
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onPressed: (m) => editor.presionar(m.x, m.y, m.button === Qt.RightButton)
        onPositionChanged: (m) => pressed ? editor.arrastrar(m.x, m.y) : editor.mirar(m.x, m.y)
        onReleased: editor.soltar()
        onDoubleClicked: (m) => editor.doble(m.x, m.y)
        onWheel: (r) => editor.rueda(r.x, r.angleDelta.x, r.angleDelta.y, r.modifiers)
        cursorShape: editor.cursor
    }
}
