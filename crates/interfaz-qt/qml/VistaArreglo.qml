// El arreglo: el lienzo pintado desde Rust, el cursor de reproducción (un rectángulo que solo se
// mueve), el mouse y las barras para moverse en el tiempo y entre las pistas.
import QtQuick
import QtQuick.Controls.Basic
import Quantum

Item {
    id: vista
    clip: true

    // La barra de herramientas del arreglo: arriba del arreglo o en una columna a la izquierda.
    // El agarre (los puntitos) abre el menú para moverla.
    readonly property bool vertical: Cancion.lugarHerramientas === "izquierda"
    Rectangle {
        id: herramientas
        anchors.left: parent.left
        anchors.top: parent.top
        width: vista.vertical ? 44 : parent.width
        height: vista.vertical ? parent.height : 36
        color: Tema.barra
        Rectangle { visible: !vista.vertical; anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Tema.fondo }
        Rectangle { visible: vista.vertical; anchors.right: parent.right; width: 1; height: parent.height; color: Tema.fondo }
        Grid {
            id: grilla
            anchors.left: parent.left
            anchors.top: parent.top
            anchors.leftMargin: vista.vertical ? 8 : 6
            anchors.topMargin: vista.vertical ? 6 : 4
            columns: vista.vertical ? 1 : 100
            spacing: 4
            // Agarre.
            Rectangle {
                width: vista.vertical ? 28 : 12
                height: vista.vertical ? 12 : 28
                color: "transparent"
                Grid {
                    anchors.centerIn: parent
                    columns: vista.vertical ? 3 : 2
                    spacing: 3
                    Repeater { model: 6; Rectangle { width: 2; height: 2; radius: 1; color: Tema.textoApagado } }
                }
                MouseArea {
                    anchors.fill: parent
                    cursorShape: Qt.SizeAllCursor
                    onClicked: menuLugar.popup()
                    ToolTip.visible: containsMouse
                    ToolTip.text: "Mover la barra de herramientas"
                    hoverEnabled: true
                }
                Menu {
                    id: menuLugar
                    MenuItem { text: "Arriba del arreglo"; checkable: true; checked: !vista.vertical; onTriggered: Cancion.moverHerramientas("arreglo") }
                    MenuItem { text: "Columna a la izquierda"; checkable: true; checked: vista.vertical; onTriggered: Cancion.moverHerramientas("izquierda") }
                }
            }
            Boton { icono: "deshacer"; ayuda: "Deshacer (Ctrl+Z)"; onClicked: Cancion.deshacer() }
            Boton { icono: "rehacer"; ayuda: "Rehacer (Ctrl+Mayús+Z)"; onClicked: Cancion.rehacer() }
            Boton { icono: "puntero"; ayuda: "Puntero (1)"; encendido: arreglo.herramienta === 0; onClicked: arreglo.ponerHerramienta(0) }
            Boton { icono: "cuchilla"; ayuda: "Cuchilla: corta donde haces clic (2)"; encendido: arreglo.herramienta === 1; onClicked: arreglo.ponerHerramienta(1) }
            Boton { icono: "goma"; ayuda: "Goma: borra la región o el punto (3)"; encendido: arreglo.herramienta === 2; onClicked: arreglo.ponerHerramienta(2) }
            Boton { icono: "iman"; ayuda: "Imán a la rejilla (Mayús al arrastrar: libre)"; encendido: arreglo.iman; onClicked: arreglo.ponerIman(!arreglo.iman) }
            Boton {
                text: ({1: "1 c", 2: "1/2", 4: "1/4", 8: "1/8", 16: "1/16", 32: "1/32"})[arreglo.rejilla] || ("1/" + arreglo.rejilla)
                ayuda: "Paso de la rejilla"
                implicitWidth: vista.vertical ? Tema.alto : 46
                onClicked: menuRejilla.popup()
                Menu {
                    id: menuRejilla
                    Repeater {
                        model: [[1, "1 compás"], [2, "1/2"], [4, "1/4"], [8, "1/8"], [16, "1/16"], [32, "1/32"]]
                        MenuItem {
                            required property var modelData
                            text: modelData[1]
                            checkable: true
                            checked: arreglo.rejilla === modelData[0]
                            onTriggered: arreglo.ponerRejilla(modelData[0])
                        }
                    }
                }
            }
            Boton { icono: "carpeta"; ayuda: "Agrupar las pistas elegidas (Ctrl+G) · carpeta: Ctrl+Mayús+F"; onClicked: menuAgrupar.popup()
                Menu {
                    id: menuAgrupar
                    MenuItem { text: "Agrupar (Ctrl+G)"; onTriggered: Cancion.agrupar() }
                    MenuItem { text: "Desagrupar (Ctrl+Mayús+G)"; onTriggered: Cancion.desagrupar() }
                    MenuSeparator {}
                    MenuItem { text: "Poner en una carpeta (Ctrl+Mayús+F)"; onTriggered: Cancion.crearCarpeta() }
                }
            }
            Boton { icono: "mas"; text: vista.vertical ? "" : "Audio"; ayuda: "Agregar una pista de audio (Ctrl+T)"; onClicked: Cancion.agregarPista("audio") }
            Boton { icono: "mas"; text: vista.vertical ? "" : "Instr."; ayuda: "Agregar una pista de instrumento (Ctrl+Mayús+T)"; onClicked: Cancion.agregarPista("instrumento") }
        }
        Text {
            visible: !vista.vertical
            anchors.right: parent.right
            anchors.rightMargin: 12
            anchors.verticalCenter: parent.verticalCenter
            text: arreglo.ayuda
            color: Tema.textoApagado
            font.family: Tema.fuente
            font.pixelSize: Tema.letraMini
        }
    }

    Shortcut { sequence: "Ctrl+C"; onActivated: Cancion.copiar(false) }
    Shortcut { sequence: "Ctrl+X"; onActivated: Cancion.copiar(true) }
    Shortcut { sequence: "Ctrl+V"; onActivated: Cancion.pegar() }
    Shortcut { sequence: "Ctrl+G"; onActivated: Cancion.agrupar() }
    Shortcut { sequence: "Ctrl+Shift+G"; onActivated: Cancion.desagrupar() }
    Shortcut { sequence: "Ctrl+Shift+F"; onActivated: Cancion.crearCarpeta() }
    Shortcut { sequence: "Ctrl+Z"; onActivated: Cancion.deshacer() }
    Shortcut { sequences: ["Ctrl+Shift+Z", "Ctrl+Y"]; onActivated: Cancion.rehacer() }
    Shortcut { sequence: "Delete"; onActivated: Cancion.borrarElegidas() }
    Shortcut { sequence: "Ctrl+T"; onActivated: Cancion.agregarPista("audio") }
    Shortcut { sequence: "Ctrl+Shift+T"; onActivated: Cancion.agregarPista("instrumento") }
    Shortcut { sequence: "1"; onActivated: arreglo.ponerHerramienta(0) }
    Shortcut { sequence: "2"; onActivated: arreglo.ponerHerramienta(1) }
    Shortcut { sequence: "3"; onActivated: arreglo.ponerHerramienta(2) }

    Arreglo {
        id: arreglo
        anchors.fill: parent
        anchors.topMargin: vista.vertical ? 0 : herramientas.height
        anchors.leftMargin: vista.vertical ? herramientas.width : 0
        anchors.rightMargin: barraV.visible ? barraV.width : 0
        anchors.bottomMargin: barraH.height
        fillColor: "#161616"
        onWidthChanged: repintar()
        onHeightChanged: repintar()
        onZoomChanged: repintar()
        onDesdeChanged: repintar()
        onDesplChanged: repintar()
    }

    // El refresco de cada cuadro (scroll al seguir la reproducción, cambios de la canción).
    FrameAnimation {
        running: true
        onTriggered: arreglo.actualizar(Motor.reproduciendo, Motor.segundos)
    }

    // El cursor.
    Rectangle {
        readonly property real px: arreglo.xDe(Motor.segundos) + 0 * arreglo.desde * arreglo.zoom * arreglo.cabecera
        visible: px >= arreglo.cabecera && px <= arreglo.width
        x: arreglo.x + Math.round(px) - 1
        y: arreglo.y
        width: 2
        height: arreglo.height
        color: Tema.acento
        Rectangle {
            x: -5; y: 0; width: 12; height: 8
            color: Tema.acento
            radius: 2
        }
    }

    MouseArea {
        anchors.fill: arreglo
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        preventStealing: true
        onPressed: (m) => arreglo.presionar(m.x, m.y, m.button, m.modifiers, Motor.reproduciendo)
        onPositionChanged: (m) => {
            if (pressed) arreglo.arrastrar(m.x, m.y, m.modifiers)
            else arreglo.mirar(m.x, m.y)
        }
        onReleased: (m) => arreglo.soltar(m.x, m.y)
        onDoubleClicked: (m) => arreglo.doble(m.x, m.y)
        onWheel: (r) => arreglo.rueda(r.x, r.angleDelta.x, r.angleDelta.y, r.modifiers)
        cursorShape: arreglo.cursor
    }

    // Los menús de clic derecho (Rust dice cuál abrir en `arreglo.menu`).
    property real menuX: 0
    property real menuY: 0
    Connections {
        target: arreglo
        function onMenuChanged() {
            const m = arreglo.menu
            if (m === "region") menuRegion.popup()
            else if (m === "pista") menuPista.popup()
            else if (m === "marca") menuMarca.popup()
            else if (m === "fondo") menuFondo.popup()
            else if (m === "grupo") menuGrupo.popup()
            else if (m === "carpeta") menuCarpeta.popup()
            else if (m === "toma") menuToma.popup()
        }
    }
    Menu {
        id: menuRegion
        MenuItem { text: "Cortar en el cursor"; onTriggered: arreglo.accion("cortar-cursor", "") }
        MenuItem { text: "Duplicar"; onTriggered: arreglo.accion("duplicar", "") }
        MenuItem { text: "Borrar (Supr)"; onTriggered: arreglo.accion("borrar", "") }
        MenuSeparator {}
        MenuItem { text: "Normalizar a −1 dB"; onTriggered: arreglo.accion("normalizar", "") }
        MenuItem { text: "Ganancia a 0 dB"; onTriggered: arreglo.accion("ganancia-0", "") }
        MenuItem { text: "Quitar los fundidos"; onTriggered: arreglo.accion("sin-fundidos", "") }
        MenuItem { text: "Invertir (al revés)"; onTriggered: arreglo.accion("invertir", "") }
        MenuSeparator {}
        MenuItem { text: "Bucle en la región"; onTriggered: arreglo.accion("bucle", "") }
    }
    Menu {
        id: menuPista
        MenuItem { text: "Renombrar…"; onTriggered: pedirTexto.pedir("Nombre de la pista", arreglo.menuTexto, "renombrar") }
        Menu {
            title: "Color"
            Repeater {
                model: ["#F0862D", "#E5484D", "#E54D8C", "#A06CF0", "#6E7BF2", "#3E9BF5", "#2FB8C9", "#37B87A", "#7CC24A", "#D6C13A", "#B08A5B", "#8A8F99"]
                MenuItem {
                    required property string modelData
                    required property int index
                    text: "  "
                    background: Rectangle { color: modelData; radius: 3; implicitHeight: 22 }
                    onTriggered: arreglo.accion("color", "" + index)
                }
            }
        }
        Menu {
            title: "Alto"
            Repeater {
                model: [["Micro", 40], ["Mini", 52], ["Chico", 70], ["Mediano", 128], ["Grande", 180], ["Jumbo", 220], ["Extremo", 320]]
                MenuItem {
                    required property var modelData
                    text: modelData[0]
                    onTriggered: arreglo.accion("alto", "" + modelData[1])
                }
            }
        }
        MenuSeparator {}
        MenuItem { text: "Agregar pista de audio"; onTriggered: arreglo.accion("agregar-audio", "") }
        MenuItem { text: "Agregar pista de instrumento"; onTriggered: arreglo.accion("agregar-instrumento", "") }
        MenuSeparator {}
        MenuItem { text: "Eliminar la pista"; onTriggered: arreglo.accion("eliminar", "") }
    }
    Menu {
        id: menuMarca
        MenuItem { text: "Renombrar…"; onTriggered: pedirTexto.pedir("Nombre del marcador", arreglo.menuTexto, "renombrar") }
        Menu {
            title: "Color"
            Repeater {
                model: ["#F0862D", "#E5484D", "#E54D8C", "#A06CF0", "#6E7BF2", "#3E9BF5", "#2FB8C9", "#37B87A", "#7CC24A", "#D6C13A", "#B08A5B", "#8A8F99"]
                MenuItem {
                    required property string modelData
                    required property int index
                    text: "  "
                    background: Rectangle { color: modelData; radius: 3; implicitHeight: 22 }
                    onTriggered: arreglo.accion("color", "" + index)
                }
            }
        }
        MenuItem { text: "Borrar el marcador"; onTriggered: arreglo.accion("borrar", "") }
    }
    Menu {
        id: menuGrupo
        MenuItem { text: "Renombrar el grupo…"; onTriggered: pedirTexto.pedir("Nombre del grupo", arreglo.menuTexto, "renombrar") }
        MenuItem { text: "Desagrupar"; onTriggered: arreglo.accion("desagrupar", "") }
    }
    Menu {
        id: menuCarpeta
        MenuItem { text: "Renombrar la carpeta…"; onTriggered: pedirTexto.pedir("Nombre de la carpeta", arreglo.menuTexto, "renombrar") }
        MenuItem { text: "Quitar la carpeta (las pistas quedan)"; onTriggered: arreglo.accion("quitar", "") }
    }
    Menu {
        id: menuToma
        MenuItem { text: "Usar esta toma entera"; onTriggered: arreglo.accion("usar", "") }
        MenuItem { text: "Borrar la toma"; onTriggered: arreglo.accion("borrar", "") }
    }
    Menu {
        id: menuFondo
        MenuItem { text: "Agregar pista de audio"; onTriggered: arreglo.accion("agregar-audio", "") }
        MenuItem { text: "Agregar pista de instrumento"; onTriggered: arreglo.accion("agregar-instrumento", "") }
    }

    // Recuadro para escribir un nombre.
    Popup {
        id: pedirTexto
        property string accionNombre: ""
        property alias titulo: tituloTexto.text
        function pedir(t, inicial, accion) {
            titulo = t
            campoTexto.text = inicial
            accionNombre = accion
            open()
            campoTexto.selectAll()
            campoTexto.forceActiveFocus()
        }
        anchors.centerIn: parent
        modal: true
        padding: 14
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.borde }
        Column {
            spacing: 8
            Text { id: tituloTexto; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra }
            TextField {
                id: campoTexto
                width: 260
                color: Tema.texto
                background: Rectangle { color: Tema.fondo; radius: Tema.radio; border.color: campoTexto.activeFocus ? Tema.acento : Tema.borde }
                onAccepted: { arreglo.accion(pedirTexto.accionNombre, text); pedirTexto.close() }
            }
            Row {
                spacing: 6
                anchors.right: parent.right
                Boton { text: "Cancelar"; onClicked: pedirTexto.close() }
                Boton { text: "Aceptar"; encendido: true; onClicked: { arreglo.accion(pedirTexto.accionNombre, campoTexto.text); pedirTexto.close() } }
            }
        }
    }

    // Pruebas: QUANTUM_GUION=<archivo> ejecuta acciones, una por línea: «presionar x y botón mods»,
    // «arrastrar x y mods», «soltar x y», «rueda x dx dy mods», «esperar ms», «captura archivo.png».
    Timer {
        id: guion
        property var pasos: []
        interval: 1
        onTriggered: {
            // Primero, que termine de abrirse la canción.
            if (Cancion.cargando || !Cancion.abierta) { interval = 200; start(); return }
            while (pasos.length > 0) {
                const p = pasos.shift().trim().split(/\s+/)
                const n = p.slice(1).map(Number)
                if (p[0] === "presionar") arreglo.presionar(n[0], n[1], n[2] || 1, n[3] || 0, Motor.reproduciendo)
                else if (p[0] === "arrastrar") arreglo.arrastrar(n[0], n[1], n[2] || 0)
                else if (p[0] === "soltar") arreglo.soltar(n[0], n[1])
                else if (p[0] === "doble") arreglo.doble(n[0], n[1])
                else if (p[0] === "accion") arreglo.accion(p[1], p.slice(2).join(" "))
                else if (p[0] === "herramienta") arreglo.ponerHerramienta(n[0])
                else if (p[0] === "deshacer") Cancion.deshacer()
                else if (p[0] === "grabar") Motor.grabar()
                else if (p[0] === "lugar") Cancion.moverHerramientas(p[1])
                else if (p[0] === "agrupar") Cancion.agrupar()
                else if (p[0] === "carpeta") Cancion.crearCarpeta()
                else if (p[0] === "copiar") Cancion.copiar(false)
                else if (p[0] === "pegar") Cancion.pegar()
                else if (p[0] === "rueda") arreglo.rueda(n[0], n[1], n[2], n[3] || 0)
                else if (p[0] === "esperar") { interval = n[0]; start(); return }
                else if (p[0] === "captura") {
                    const archivo = p[1]
                    vista.grabToImage((r) => { r.saveToFile(archivo); console.log("captura:", archivo); guion.interval = 1; guion.start() })
                    return
                }
                else if (p[0] === "salir") Cancion.salir()
                console.log("guion:", p.join(" "), "·", Cancion.aviso)
            }
        }
    }
    Component.onCompleted: {
        if (Cancion.guion.length === 0) return
        const x = new XMLHttpRequest()
        x.open("GET", "file://" + Cancion.guion, false)
        x.send()
        guion.pasos = x.responseText.split("\n").filter((l) => l.trim().length > 0 && !l.startsWith("#"))
        guion.interval = 3000
        guion.start()
    }

    ScrollBar {
        id: barraH
        anchors.left: arreglo.left
        anchors.leftMargin: arreglo.cabecera
        anchors.right: arreglo.right
        anchors.bottom: parent.bottom
        orientation: Qt.Horizontal
        policy: ScrollBar.AlwaysOn
        readonly property real visibleSeg: (arreglo.width - arreglo.cabecera) / arreglo.zoom
        readonly property real total: Math.max(arreglo.duracion, arreglo.desde + visibleSeg)
        size: Math.min(1, visibleSeg / total)
        position: arreglo.desde / total
        onPositionChanged: if (pressed) arreglo.desde = Math.max(0, position * total)
    }
    ScrollBar {
        id: barraV
        anchors.top: arreglo.top
        anchors.topMargin: arreglo.regla
        anchors.right: parent.right
        anchors.bottom: barraH.top
        orientation: Qt.Vertical
        readonly property real visibleAlto: arreglo.height - arreglo.regla
        readonly property real total: Math.max(arreglo.altoTotal + 40, visibleAlto)
        visible: total > visibleAlto + 1
        policy: ScrollBar.AlwaysOn
        size: Math.min(1, visibleAlto / total)
        position: arreglo.despl / total
        onPositionChanged: if (pressed) arreglo.despl = Math.max(0, position * total)
    }
}
