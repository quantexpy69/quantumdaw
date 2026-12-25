// Archivo → Datos de la canción (también al hacer clic en el nombre, arriba a la derecha): título,
// artista, álbum y el resto de los datos que acompañan a la canción y a lo que se exporta.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Popup {
    id: v
    anchors.centerIn: Overlay.overlay
    width: 520
    modal: true
    padding: 16
    background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.marcoClaro }
    property var datos: ({})
    onOpened: { datos = JSON.parse(Cancion.datos()); campos.cargar(datos) }

    function guardar() {
        Cancion.ponerDatos(JSON.stringify(campos.leer()))
        v.close()
    }

    contentItem: ColumnLayout {
        spacing: 10
        RowLayout {
            Text { text: "Datos de la canción"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium; Layout.fillWidth: true }
            Boton { text: "Cerrar"; onClicked: v.close() }
        }
        CamposDatos { id: campos; Layout.fillWidth: true; Layout.preferredHeight: implicitHeight; onAceptado: v.guardar() }
        Text {
            Layout.fillWidth: true
            wrapMode: Text.WordWrap
            color: Tema.textoApagado
            font.family: Tema.fuente
            font.pixelSize: Tema.letraMini
            text: {
                const d = v.datos
                const p = []
                if (d.creado) p.push("Creada" + (d.creadoPor ? " por " + d.creadoPor : "") + " el " + d.creado)
                if (d.guardado) p.push("guardada el " + d.guardado)
                return p.join(" · ")
            }
        }
        RowLayout {
            Item { Layout.fillWidth: true }
            Boton { text: "Cancelar"; onClicked: v.close() }
            Boton { text: "Guardar"; encendido: true; onClicked: v.guardar() }
        }
    }
}
