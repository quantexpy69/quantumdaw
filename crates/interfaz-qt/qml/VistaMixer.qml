// El mixer (pestaña del panel de abajo): lo pinta `Mixer` (Rust); acá van los menús (entrada,
// salida, envíos, inserts y el de efectos para agregar), la ventana de un efecto con doble clic,
// lo que se suelta desde el navegador y la ayuda corta.
import QtQuick
import QtQuick.Controls.Basic
import Quantum

Item {
    id: vista
    Mixer {
        antialiasing: true
        id: mixer
        anchors.fill: parent
        anchors.bottomMargin: barra.visible ? barra.height : 0
        fillColor: "#151515"
        onWidthChanged: actualizar(false)
    }
    FrameAnimation { running: mixer.visible; onTriggered: mixer.actualizar(Motor.reproduciendo) }

    Component { id: ventanaFx; FxFlotante {} }
    // El instrumento de la pista elegida: su ventana propia (plugins VST3) o la flotante.
    function abrirInstrumento() {
        const t = Dispositivos.parametrosDe(false, -1)
        if (t.length === 0) return
        if (JSON.parse(t).ventana) { Dispositivos.ventanaInstrumento(); return }
        ventanaFx.createObject(null, { indice: -1 })
    }
    function abrirFx(t) {
        if (t.length === 0) return
        const d = JSON.parse(t)
        ventanaFx.createObject(null, { master: d.master, indice: d.indice })
    }

    // Menú simple: opciones {t, v} que vuelven a `mixer.elegir`.
    property string clave: ""
    property var opciones: []
    Menu {
        id: menu
        Instantiator {
            model: vista.opciones
            delegate: MenuItem {
                required property var modelData
                text: modelData.t
                onTriggered: vista.abrirFx(mixer.elegir(vista.clave, modelData.v))
            }
            onObjectAdded: (i, o) => menu.insertItem(i, o)
            onObjectRemoved: (i, o) => menu.removeItem(o)
        }
    }
    // Menú de efectos para agregar: por categoría.
    readonly property var catalogo: Dispositivos.catalogo.length > 0 ? JSON.parse(Dispositivos.catalogo) : []
    readonly property var categorias: {
        const v = []
        for (const e of catalogo) if (v.indexOf(e.categoria) < 0) v.push(e.categoria)
        return v
    }
    Menu {
        id: menuFx
        Instantiator {
            model: vista.categorias
            delegate: Menu {
                id: sub
                required property string modelData
                title: modelData
                Instantiator {
                    model: vista.catalogo.filter((e) => e.categoria === sub.modelData)
                    delegate: MenuItem {
                        required property var modelData
                        text: modelData.nombre
                        onTriggered: mixer.elegir(vista.clave, String(modelData.n))
                    }
                    onObjectAdded: (i, o) => sub.insertItem(i, o)
                    onObjectRemoved: (i, o) => sub.removeItem(o)
                }
            }
            onObjectAdded: (i, o) => menuFx.insertMenu(i, o)
            onObjectRemoved: (i, o) => menuFx.removeMenu(o)
        }
    }
    function mostrar(t, x, y) {
        if (t.length === 0) return
        const d = JSON.parse(t)
        if (d.instrumento) { abrirInstrumento(); return }
        vista.clave = d.clave
        if (d.efectos) { menuFx.popup(mixer, x, y); return }
        vista.opciones = d.opciones
        menu.popup(mixer, x, y)
    }

    MouseArea {
        id: zona
        anchors.fill: mixer
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onPressed: (m) => vista.mostrar(mixer.presionar(m.x, m.y, m.modifiers, m.button === Qt.RightButton), m.x, m.y)
        onPositionChanged: (m) => {
            if (pressed) mixer.arrastrar(m.x, m.y, m.modifiers)
            else { ayudaCorta.texto = mixer.ayuda(m.x, m.y); ayudaCorta.x = m.x + 12; ayudaCorta.y = m.y + 16; pausa.restart() }
        }
        onReleased: (m) => mixer.soltar(m.x, m.y, m.modifiers)
        onDoubleClicked: (m) => vista.abrirFx(mixer.doble(m.x, m.y))
        onWheel: (r) => mixer.rueda(r.angleDelta.x, r.angleDelta.y)
        onExited: { pausa.stop(); ayudaCorta.visible = false }
    }
    Timer { id: pausa; interval: 700; onTriggered: ayudaCorta.visible = ayudaCorta.texto.length > 0 && zona.containsMouse && !zona.pressed }
    ToolTip {
        id: ayudaCorta
        parent: mixer
        property string texto: ""
        text: texto
        onTextChanged: if (visible && texto.length === 0) visible = false
    }

    // Efectos arrastrados desde el navegador.
    DropArea {
        anchors.fill: mixer
        keys: ["quantum"]
        onDropped: (d) => { if (d.source && d.source.dato) mixer.soltarEn(d.x, d.y, d.source.dato) }
        Rectangle { anchors.fill: parent; visible: parent.containsDrag; color: "transparent"; border.color: Tema.acento; border.width: 2 }
    }

    // Pruebas: las líneas «#mx …» del guion (el del arreglo las saltea) manejan el mixer:
    // presionar/arrastrar/soltar x y mods, elegir clave valor, esperar ms.
    Timer {
        id: guionMx
        property var pasos: []
        repeat: false
        onTriggered: {
            if (pasos.length === 0) return
            const p = pasos.shift().trim().split(/\s+/).slice(1)
            const n = p.slice(1).map(Number)
            guionMx.interval = 120
            if (p[0] === "presionar") mixer.presionar(n[0], n[1], n[2] || 0, false)
            else if (p[0] === "arrastrar") mixer.arrastrar(n[0], n[1], n[2] || 0)
            else if (p[0] === "soltar") mixer.soltar(n[0], n[1], n[2] || 0)
            else if (p[0] === "elegir") mixer.elegir(p[1], p[2])
            else if (p[0] === "esperar") guionMx.interval = n[0]
            console.log("mx:", p.join(" "), "·", Cancion.aviso)
            guionMx.start()
        }
    }
    Component.onCompleted: {
        if (Cancion.guion.length === 0) return
        const x = new XMLHttpRequest()
        x.open("GET", "file://" + Cancion.guion, false)
        x.send()
        guionMx.pasos = x.responseText.split("\n").filter((l) => l.startsWith("#mx "))
        guionMx.interval = 3500
        if (guionMx.pasos.length > 0) guionMx.start()
    }

    ScrollBar {
        id: barra
        anchors.bottom: parent.bottom
        width: parent.width - 120
        orientation: Qt.Horizontal
        background: Rectangle { color: Tema.panel }
        visible: mixer.anchoTotal > width
        size: Math.min(1, width / Math.max(1, mixer.anchoTotal))
        position: mixer.despl / Math.max(1, mixer.anchoTotal)
        onPositionChanged: if (pressed) { mixer.despl = position * mixer.anchoTotal; mixer.actualizar(false) }
    }
}
