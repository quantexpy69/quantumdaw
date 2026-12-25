// Los datos de una canción: título, artista, álbum, compositor, productor, año, género, sello,
// copyright, ISRC y notas. Se usa al crear la canción (Inicio) y en «Datos de la canción…».
// `cargar(obj)` llena los campos; `leer()` devuelve el objeto con las mismas claves.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Column {
    id: g
    spacing: 6
    // Con `conTitulo: false` el título lo pone otro campo (el de Inicio, que ya existe).
    property bool conTitulo: true
    signal aceptado()

    readonly property var campos: [
        ["titulo", "Título", "Canción nueva"],
        ["artista", "Artista", "Quién la interpreta"],
        ["album", "Álbum", "Disco o EP"],
        ["compositor", "Compositor", "Quién la escribió"],
        ["productor", "Productor", ""],
        ["anio", "Año", ""],
        ["genero", "Género", "Rock, cumbia, pop…"],
        ["editorial", "Sello / editorial", ""],
        ["copyright", "Copyright", "© año, titular"],
        ["isrc", "ISRC", "AA-XXX-00-00000"],
        ["notas", "Notas", ""],
    ]
    property var valores: ({})

    function cargar(o) {
        const v = {}
        for (const c of campos) v[c[0]] = (o && o[c[0]]) ? o[c[0]] : ""
        valores = v
    }
    function leer() {
        const v = {}
        for (let i = 0; i < rep.count; i++) {
            const f = rep.itemAt(i)
            if (f) v[f.clave] = f.texto
        }
        return v
    }

    IntValidator { id: anio; bottom: 0; top: 9999 }
    Repeater {
        id: rep
        model: g.campos.filter((c) => g.conTitulo || c[0] !== "titulo")
        delegate: Item {
            id: fila
            required property var modelData
            readonly property string clave: modelData[0]
            property alias texto: campo.text
            width: g.width
            height: 26
            Text {
                width: 104
                anchors.verticalCenter: parent.verticalCenter
                text: fila.modelData[1]
                color: Tema.textoSuave
                font.family: Tema.fuente
                font.pixelSize: Tema.letraChica
                elide: Text.ElideRight
            }
            TextField {
                id: campo
                x: 114
                width: fila.width - 114
                height: 26
                text: g.valores[fila.clave] || ""
                placeholderText: fila.modelData[2]
                placeholderTextColor: Tema.textoApagado
                font.family: Tema.fuente
                font.pixelSize: Tema.letraChica
                color: Tema.texto
                validator: fila.clave === "anio" ? anio : null
                background: Rectangle { color: Tema.fondo; radius: Tema.radio; border.color: campo.activeFocus ? Tema.acento : Tema.borde }
                onAccepted: g.aceptado()
            }
        }
    }
}
