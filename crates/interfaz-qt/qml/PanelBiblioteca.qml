// El navegador (panel de la izquierda, B): a la izquierda las categorías con su ícono
// (Instrumentos, Sonidos, Efectos, Plugins, MIDI, Lugares); a la derecha la lista, con buscador.
// Un clic elige (y en Sonidos, escucha); abajo, la ficha con un dibujo de lo que hace, su
// descripción y el botón para usarlo. Doble clic lo usa enseguida.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    id: nav
    color: Tema.panel
    property string categoria: "instrumentos"
    property var elegido: null
    readonly property var efectos: Dispositivos.catalogo.length > 0 ? JSON.parse(Dispositivos.catalogo) : []
    readonly property var instrumentos: Biblioteca.instrumentos.length > 0 ? JSON.parse(Biblioteca.instrumentos) : []
    readonly property var entradas: Biblioteca.entradas.length > 0 ? JSON.parse(Biblioteca.entradas) : []
    readonly property var lugares: Biblioteca.lugares.length > 0 ? JSON.parse(Biblioteca.lugares) : []
    // Librerías de sonidos reales (pianos, baterías, percusión, cuerdas, vientos…): instaladas o
    // por descargar. Se vuelven a leer seguido mientras se ven (para el avance de las descargas).
    readonly property var librerias: Biblioteca.librerias.length > 0 ? JSON.parse(Biblioteca.librerias) : []
    // Las librerías instaladas (recorre sus carpetas: cada 3 s alcanza; las descargas avisan solas).
    Timer { interval: 3000; repeat: true; triggeredOnStart: true; running: nav.visible && (nav.categoria === "librerias" || nav.categoria === "instrumentos"); onTriggered: Biblioteca.leerLibrerias() }
    // Los efectos MIDI (la lista la da el motor).
    readonly property var midi: JSON.parse(Inspector.tiposMidiFx())
    signal cerrar()
    Component.onCompleted: Dispositivos.leerCatalogo()
    // Los plugins se buscan al iniciar en otro hilo: al terminar, se vuelven a leer las listas
    // (si no, los VST3 como Kontakt no aparecían).
    Timer {
        interval: 800; repeat: true; running: true
        onTriggered: if (Biblioteca.recargar()) { Dispositivos.leerCatalogo(); running = false }
    }
    // La escucha del sonido elegido: la onda real, por dónde va y si suena.
    property string onda: ""
    property real avance: -1
    readonly property bool sonando: avance >= 0 && avance < 0.999
    Timer {
        interval: 50; repeat: true
        running: nav.visible && nav.categoria === "sonidos" && nav.elegido !== null
        onTriggered: {
            nav.avance = Biblioteca.progreso()
            if (nav.onda.length === 0 && nav.avance >= 0) nav.onda = Biblioteca.onda(160)
        }
    }
    onElegidoChanged: { onda = ""; avance = -1 }

    readonly property var categorias: [
        ["instrumentos", "Instrumentos", "teclado"],
        ["librerias", "Librerías", "biblioteca"],
        ["sonidos", "Sonidos", "nota"],
        ["efectos", "Efectos", "efecto"],
        ["plugins", "Plugins", "plugin"],
        ["midi", "MIDI", "midi"],
        ["lugares", "Lugares", "carpeta"]
    ]

    // La lista de la categoría elegida, filtrada por el buscador.
    readonly property var lista: {
        const t = buscar.text.toLowerCase()
        let v = []
        // Instrumentos: los de QUANTUM y los plugins, y las librerías de sonidos reales instaladas.
        if (categoria === "instrumentos") v = instrumentos.map((i) => Object.assign({ categoria: i.formato === "QUANTUM" ? "QUANTUM" : (i.grupo || "Plugins") }, i)).concat(librerias.filter((l) => l.instalada).map((l) => Object.assign({}, l, { categoria: "Sonidos reales · " + l.categoria })))
        else if (categoria === "efectos") v = efectos.filter((e) => e.formato === "QUANTUM")
        else if (categoria === "plugins") {
            // Por proveedor y categoría («LSP · Compresores y dinámica»), en orden.
            v = efectos.filter((e) => e.formato !== "QUANTUM").concat(instrumentos.filter((i) => i.formato !== "QUANTUM").map((i) => Object.assign({ instrumento: true, categoria: i.grupo || "Instrumentos" }, i)))
            v = v.slice().sort((a, b) => a.categoria === b.categoria ? a.nombre.localeCompare(b.nombre) : a.categoria.localeCompare(b.categoria))
        }
        else if (categoria === "midi") v = midi
        else if (categoria === "librerias") v = librerias.slice().sort((a, b) => a.categoria === b.categoria ? (b.instalada - a.instalada) || a.nombre.localeCompare(b.nombre) : a.categoria.localeCompare(b.categoria))
        else if (categoria === "sonidos") v = entradas
        else v = lugares
        return t.length === 0 || categoria === "sonidos" ? v : v.filter((e) => (e.nombre + " " + (e.categoria || "")).toLowerCase().indexOf(t) >= 0)
    }

    function usar(e) {
        if (!e) return
        if (e.libreria) { if (e.instalada) Biblioteca.usarLibreria(e.id); else Biblioteca.descargarLibreria(e.id, true); return }
        if (categoria === "instrumentos" || e.instrumento) Biblioteca.usarInstrumento(e.n)
        else if (categoria === "efectos" || categoria === "plugins") Dispositivos.agregar(e.n, -1)
        else if (categoria === "midi") Inspector.agregarMidiFx(e.n)
        else if (e.carpeta) Biblioteca.abrir(e.ruta)
        else Biblioteca.importar(e.ruta)
    }

    // Lo que se ve al arrastrar algo del navegador.
    Rectangle {
        id: fantasma
        property string texto: ""
        property string dato: ""
        parent: Overlay.overlay
        visible: Drag.active
        width: et.implicitWidth + 16; height: 22; radius: 3
        color: Qt.rgba(Tema.acento.r, Tema.acento.g, Tema.acento.b, 0.9)
        Text { id: et; anchors.centerIn: parent; text: fantasma.texto; color: "#141414"; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
        Drag.keys: ["quantum"]
        Drag.hotSpot.x: 8
        Drag.hotSpot.y: 11
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0
        // Categorías.
        Rectangle {
            Layout.fillHeight: true
            Layout.preferredWidth: 104
            color: "#171717"
            Row {
                x: 6; y: 3
                width: parent.width - 8
                Text { text: "NAVEGADOR"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: 9; font.letterSpacing: 0.6; width: parent.width - 22; anchors.verticalCenter: parent.verticalCenter }
                AbstractButton {
                    implicitWidth: 22; implicitHeight: 20
                    hoverEnabled: true
                    ToolTip.visible: hovered
                    ToolTip.delay: 600
                    ToolTip.text: "Cerrar este panel"
                    background: Rectangle { radius: Tema.radio; color: parent.hovered ? Tema.controlHover : "transparent" }
                    contentItem: Icono { nombre: "cerrar"; color: Tema.textoSuave; width: 10; height: 10 }
                    onClicked: nav.cerrar()
                }
            }
            Column {
                y: 26
                width: parent.width
                spacing: 1
                Repeater {
                    model: nav.categorias
                    Rectangle {
                        required property var modelData
                        width: parent.width; height: 26
                        color: nav.categoria === modelData[0] ? Tema.control : (zc.containsMouse ? "#1F1F1F" : "transparent")
                        Rectangle { visible: nav.categoria === modelData[0]; width: 3; height: parent.height; color: Tema.acento }
                        Row {
                            x: 9
                            anchors.verticalCenter: parent.verticalCenter
                            spacing: 6
                            Icono { nombre: modelData[2]; width: 13; height: 13; color: nav.categoria === modelData[0] ? Tema.acento : Tema.textoSuave; anchors.verticalCenter: parent.verticalCenter }
                            Text { text: modelData[1]; color: nav.categoria === modelData[0] ? Tema.texto : Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                        }
                        MouseArea { id: zc; anchors.fill: parent; hoverEnabled: true; onClicked: { nav.categoria = modelData[0]; nav.elegido = null; if (modelData[0] !== "sonidos") Biblioteca.callar() } }
                    }
                }
            }
        }
        Rectangle { Layout.fillHeight: true; implicitWidth: 1; color: Tema.fondo }
        // Lista y ficha.
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 6
            spacing: 4
            TextField {
                id: buscar
                Layout.fillWidth: true
                implicitHeight: 24
                placeholderText: nav.categoria === "sonidos" ? "Buscar en esta carpeta…" : "Buscar…"
                font.pixelSize: Tema.letraChica
                color: Tema.texto
                background: Rectangle { color: Tema.fondo; radius: Tema.radio; border.color: buscar.activeFocus ? Tema.acento : Tema.borde }
                onTextChanged: if (nav.categoria === "sonidos") Biblioteca.buscar(text)
            }
            // Plugins: solo los esenciales (sin repetidos) o todos los instalados.
            property bool todos: false
            RowLayout {
                visible: nav.categoria === "plugins"
                Text { text: "Mostrar"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                Boton { text: "Esenciales"; encendido: !parent.parent.todos; implicitHeight: 20; ayuda: "Solo los plugins esenciales, sin repetidos"; onClicked: { parent.parent.todos = false; Dispositivos.todosLosPlugins(false); Biblioteca.releer() } }
                Boton { text: "Todos"; encendido: parent.parent.todos; implicitHeight: 20; ayuda: "Todos los plugins instalados (también las variantes mono, M/S…)"; onClicked: { parent.parent.todos = true; Dispositivos.todosLosPlugins(true); Biblioteca.releer() } }
                Item { Layout.fillWidth: true }
            }
            RowLayout {
                visible: nav.categoria === "sonidos"
                Boton { text: "↑"; implicitWidth: 22; implicitHeight: 20; ayuda: "Carpeta de arriba"; onClicked: Biblioteca.subir() }
                Text { text: Biblioteca.carpeta; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; elide: Text.ElideLeft; Layout.fillWidth: true }
                Boton { text: "■"; implicitWidth: 22; implicitHeight: 20; ayuda: "Callar la escucha"; onClicked: Biblioteca.callar() }
            }
            ListView {
                id: listaV
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: nav.lista
                section.property: (nav.categoria === "efectos" || nav.categoria === "plugins" || nav.categoria === "librerias" || nav.categoria === "instrumentos") ? "categoria" : ""
                section.delegate: Text { text: section.toUpperCase(); color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8; topPadding: 6; bottomPadding: 1 }
                ScrollBar.vertical: ScrollBar { background: Rectangle { color: Tema.panel } }
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 24
                    radius: 2
                    color: nav.elegido === modelData ? Qt.rgba(Tema.acento.r, Tema.acento.g, Tema.acento.b, 0.22) : (zl.containsMouse ? Tema.control : "transparent")
                    Row {
                        x: 6
                        anchors.verticalCenter: parent.verticalCenter
                        spacing: 6
                        Icono {
                            nombre: modelData.carpeta ? "carpeta" : (nav.categoria === "sonidos" ? "nota" : (nav.categoria === "instrumentos" || modelData.instrumento ? "teclado" : (nav.categoria === "midi" ? "midi" : "efecto")))
                            width: 12; height: 12
                            color: modelData.carpeta ? Tema.textoSuave : Tema.acento
                            anchors.verticalCenter: parent.verticalCenter
                        }
                        Text { text: modelData.nombre; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; elide: Text.ElideRight; width: listaV.width - 60 }
                    }
                    Text { visible: modelData.formato !== undefined && modelData.formato !== "QUANTUM"; anchors.right: parent.right; anchors.rightMargin: 6; anchors.verticalCenter: parent.verticalCenter; text: modelData.formato || ""; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: 9 }
                    // Lo que lleva al arrastrarlo: «efecto:N», «instrumento:N», «libreria:id», «midifx:N»
                    // o la ruta.
                    readonly property string dato: modelData.carpeta ? "" : (modelData.libreria ? "libreria:" + modelData.id : (nav.categoria === "sonidos" ? modelData.ruta : (nav.categoria === "instrumentos" || modelData.instrumento ? "instrumento:" + modelData.n : (nav.categoria === "midi" ? "midifx:" + modelData.n : "efecto:" + modelData.n))))
                    Drag.active: zl.drag.active
                    Drag.keys: ["quantum"]
                    Drag.hotSpot.x: 10
                    Drag.hotSpot.y: 10
                    Drag.dragType: Drag.Internal
                    property string datoArrastre: dato
                    MouseArea {
                        id: zl
                        anchors.fill: parent
                        hoverEnabled: true
                        drag.target: parent.dato.length > 0 ? fantasma : null
                        onPressed: { fantasma.texto = modelData.nombre; fantasma.dato = parent.dato; fantasma.x = mapToItem(nav, mouseX, mouseY).x; fantasma.y = mapToItem(nav, mouseX, mouseY).y }
                        onReleased: { if (fantasma.Drag.active) fantasma.Drag.drop(); fantasma.Drag.active = false }
                        onPositionChanged: if (pressed && parent.dato.length > 0 && !fantasma.Drag.active) fantasma.Drag.active = true
                        onClicked: {
                            if (modelData.carpeta) { Biblioteca.abrir(modelData.ruta); return }
                            nav.elegido = modelData
                            if (nav.categoria === "sonidos") Biblioteca.escuchar(modelData.ruta)
                        }
                        onDoubleClicked: nav.usar(modelData)
                    }
                }
            }
            // La ficha de lo elegido: un dibujo de lo que hace, la descripción y usarlo.
            Rectangle {
                visible: nav.elegido !== null && nav.categoria !== "lugares"
                Layout.fillWidth: true
                implicitHeight: 172
                radius: 4
                color: "#1A1A1C"
                border.color: Tema.borde
                Column {
                    anchors.fill: parent
                    anchors.margins: 8
                    spacing: 4
                    Text { text: nav.elegido ? nav.elegido.nombre : ""; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium; elide: Text.ElideRight; width: parent.width }
                    Canvas {
                        id: dibujo
                        width: parent.width; height: 58
                        property var de: nav.elegido
                        onDeChanged: requestPaint()
                        property string ondaReal: nav.onda
                        onOndaRealChanged: requestPaint()
                        property real avance: nav.avance
                        onAvanceChanged: if (nav.categoria === "sonidos") requestPaint()
                        onPaint: {
                            const g = getContext("2d")
                            g.reset()
                            g.fillStyle = "#121214"; g.fillRect(0, 0, width, height)
                            const e = nav.elegido
                            if (!e) return
                            const cat = (e.categoria || "").toLowerCase()
                            const w = width, h = height
                            if (nav.categoria === "sonidos" && nav.onda.length > 0) {
                                // La onda del archivo: lo ya escuchado en naranja, lo que falta en gris.
                                const v = nav.onda.split(",").map(Number)
                                const bw = w / v.length
                                const hasta = nav.avance >= 0 ? nav.avance * w : -1
                                for (let i = 0; i < v.length; i++) {
                                    const x = i * bw, a = Math.max(1, v[i] * (h - 8) / 2)
                                    g.fillStyle = x < hasta ? Tema.acento : "#6A6A70"
                                    g.fillRect(x, h / 2 - a, Math.max(1, bw - 0.6), a * 2)
                                }
                                if (hasta >= 0) { g.fillStyle = "#FFFFFF"; g.fillRect(hasta, 0, 1, h) }
                                return
                            }
                            g.strokeStyle = Tema.acento; g.fillStyle = Qt.rgba(Tema.acento.r, Tema.acento.g, Tema.acento.b, 0.18); g.lineWidth = 2
                            g.beginPath()
                            if (cat === "eq") {
                                // Curva de ecualizador: graves abajo, una campana y agudos arriba.
                                for (let x = 0; x <= w; x += 2) {
                                    const u = x / w
                                    const y = h * 0.55 + Math.exp(-Math.pow((u - 0.45) * 7, 2)) * -h * 0.3 + (u < 0.15 ? (0.15 - u) * h * 1.2 : 0) - (u > 0.8 ? (u - 0.8) * h * 0.6 : 0)
                                    if (x === 0) g.moveTo(x, y); else g.lineTo(x, y)
                                }
                            } else if (cat === "dinámica") {
                                // Curva de compresión: recta hasta el umbral y después más plana.
                                g.moveTo(4, h - 4); g.lineTo(w * 0.55, h * 0.35); g.lineTo(w - 4, h * 0.22)
                            } else if (cat === "espacio") {
                                // Ecos que se apagan.
                                for (let i = 0; i < 8; i++) { const x = 8 + i * (w - 16) / 8; g.moveTo(x, h - 4); g.lineTo(x, h - 4 - (h - 10) * Math.pow(0.72, i)) }
                            } else if (cat === "color") {
                                // Saturación: una curva en S.
                                for (let x = 0; x <= w; x += 2) { const u = x / w * 2 - 1; const y = h / 2 - Math.tanh(u * 2.5) * h * 0.4; if (x === 0) g.moveTo(x, y); else g.lineTo(x, y) }
                            } else if (cat === "modulación") {
                                for (let x = 0; x <= w; x += 2) { const y = h / 2 + Math.sin(x / w * Math.PI * 6) * h * 0.3; if (x === 0) g.moveTo(x, y); else g.lineTo(x, y) }
                            } else if (nav.categoria === "instrumentos" || e.instrumento || e.libreria || nav.categoria === "midi") {
                                // Teclas.
                                for (let i = 0; i < 14; i++) { g.strokeRect(4 + i * (w - 8) / 14, 6, (w - 8) / 14, h - 12) }
                                for (let i of [0, 1, 3, 4, 5, 7, 8, 10, 11, 12]) g.fillRect(4 + (i + 0.65) * (w - 8) / 14, 6, (w - 8) / 14 * 0.7, (h - 12) * 0.6)
                            } else {
                                // Onda.
                                for (let x = 0; x <= w; x += 3) { const a = Math.sin(x * 0.4) * Math.sin(x / w * Math.PI) * h * 0.4; g.moveTo(x, h / 2 - a); g.lineTo(x, h / 2 + a) }
                            }
                            g.stroke()
                        }
                    }
                    Text { text: nav.elegido ? ((nav.elegido.descripcion || nav.elegido.detalle || "") + (nav.elegido.libreria ? " · " + nav.elegido.autor + " · " + nav.elegido.licencia : "")) : ""; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; width: parent.width; maximumLineCount: 3; elide: Text.ElideRight }
                    Row {
                        spacing: 4
                        Boton {
                            visible: nav.categoria === "sonidos"
                            icono: "reproducir"
                            encendido: nav.sonando
                            implicitWidth: 24; implicitHeight: 22
                            ayuda: "Escuchar desde el principio"
                            onClicked: { nav.onda = ""; Biblioteca.escuchar(nav.elegido.ruta) }
                        }
                        Boton {
                            visible: nav.categoria === "sonidos"
                            icono: "parar"
                            implicitWidth: 24; implicitHeight: 22
                            ayuda: "Parar"
                            onClicked: { Biblioteca.callar(); nav.avance = -1 }
                        }
                    Boton {
                        implicitHeight: 22
                        // Una librería: la versión al día (instalada, bajando…).
                        readonly property var lib: nav.elegido && nav.elegido.libreria ? (nav.librerias.find((l) => l.id === nav.elegido.id) || nav.elegido) : null
                        text: lib ? (lib.instalada ? "Usar en la pista" : (lib.avance >= 0 ? "Bajando " + Math.round(lib.avance * 100) + "%…" : "Descargar y usar (" + lib.tamano + ")"))
                              : nav.categoria === "sonidos" ? "Importar en el cursor" : (nav.categoria === "instrumentos" || (nav.elegido && nav.elegido.instrumento) ? "Usar en la pista" : "Agregar a la pista")
                        encendido: true
                        onClicked: nav.usar(nav.elegido)
                    }
                    }
                }
            }
        }
    }
    Marco {}
}
