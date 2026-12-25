// Atajos de teclado (Configuración → Atajos): cada comando con su tecla. «Cambiar» espera la
// próxima combinación de teclas; «×» lo deja sin tecla; «Restablecer» vuelve a los de fábrica.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Popup {
    id: v
    anchors.centerIn: Overlay.overlay
    width: 520
    height: Math.min(620, (parent ? parent.height : 700) - 60)
    modal: true
    padding: 12
    background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.borde }
    property string grabando: ""
    readonly property var lista: JSON.parse(Atajos.lista)

    // La combinación de teclas como texto de Qt («Ctrl+Shift+Z»).
    function combinacion(ev) {
        const nombres = { [Qt.Key_Space]: "Space", [Qt.Key_Delete]: "Delete", [Qt.Key_Backspace]: "Backspace", [Qt.Key_Home]: "Home", [Qt.Key_End]: "End", [Qt.Key_Left]: "Left", [Qt.Key_Right]: "Right", [Qt.Key_Up]: "Up", [Qt.Key_Down]: "Down", [Qt.Key_Return]: "Return", [Qt.Key_Tab]: "Tab", [Qt.Key_PageUp]: "PgUp", [Qt.Key_PageDown]: "PgDown" }
        if ([Qt.Key_Control, Qt.Key_Shift, Qt.Key_Alt, Qt.Key_Meta].indexOf(ev.key) >= 0) return ""
        let k = nombres[ev.key]
        if (!k && ev.key >= Qt.Key_F1 && ev.key <= Qt.Key_F12) k = "F" + (ev.key - Qt.Key_F1 + 1)
        if (!k) k = String.fromCharCode(ev.key).toUpperCase()
        let m = ""
        if (ev.modifiers & Qt.ControlModifier) m += "Ctrl+"
        if (ev.modifiers & Qt.AltModifier) m += "Alt+"
        if (ev.modifiers & Qt.ShiftModifier) m += "Shift+"
        return m + k
    }

    contentItem: FocusScope {
        focus: true
        Keys.onPressed: (ev) => {
            if (v.grabando.length === 0) return
            if (ev.key === Qt.Key_Escape) { v.grabando = ""; ev.accepted = true; return }
            const c = v.combinacion(ev)
            if (c.length > 0) { Atajos.poner(v.grabando, c); v.grabando = ""; ev.accepted = true }
        }
        ColumnLayout {
            anchors.fill: parent
            spacing: 6
            RowLayout {
                Text { text: "Atajos de teclado"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium; Layout.fillWidth: true }
                Boton { text: "Restablecer"; ayuda: "Vuelve a los atajos de fábrica"; onClicked: Atajos.restablecer() }
                Boton { text: "Listo"; encendido: true; onClicked: v.close() }
            }
            Text { text: v.grabando.length > 0 ? "Toca la combinación nueva (Esc: cancelar)" : "«Cambiar» y después toca la combinación de teclas"; color: v.grabando.length > 0 ? Tema.acento : Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: v.lista
                section.property: "grupo"
                section.delegate: Text { text: section.toUpperCase(); color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8; topPadding: 8; bottomPadding: 2 }
                ScrollBar.vertical: ScrollBar { background: Rectangle { color: Tema.panel } }
                delegate: RowLayout {
                    required property var modelData
                    width: ListView.view.width - 10
                    height: 26
                    Text { text: modelData.nombre; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; Layout.fillWidth: true }
                    Rectangle {
                        implicitWidth: 120; implicitHeight: 20; radius: Tema.radio
                        color: v.grabando === modelData.clave ? Qt.rgba(Tema.acento.r, Tema.acento.g, Tema.acento.b, 0.25) : Tema.fondo
                        border.color: v.grabando === modelData.clave ? Tema.acento : Tema.borde
                        Text { anchors.centerIn: parent; text: v.grabando === modelData.clave ? "…" : (modelData.tecla || "—"); color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                    }
                    Boton { text: "Cambiar"; implicitHeight: 20; onClicked: { v.grabando = modelData.clave; v.contentItem.forceActiveFocus() } }
                    Boton { text: "×"; implicitWidth: 20; implicitHeight: 20; ayuda: "Sin tecla"; onClicked: Atajos.poner(modelData.clave, "") }
                }
            }
        }
    }
}
