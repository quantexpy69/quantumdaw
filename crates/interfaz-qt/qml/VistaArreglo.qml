// El arreglo: el lienzo pintado desde Rust, el cursor de reproducción (un rectángulo que solo se
// mueve), el mouse y las barras para moverse en el tiempo y entre las pistas.
import QtQuick
import QtQuick.Controls.Basic
import Quantum

Item {
    id: vista
    // Pide algo a la ventana (por ejemplo «pestana:3» para abrir el editor de audio).
    signal comando(string c)
    // El instrumento de la pista elegida: su ventana propia si la tiene (plugins VST3) y, si no,
    // la ventana flotante con sus parámetros.
    function abrirInstrumento() {
        const t = Dispositivos.parametrosDe(false, -1)
        if (t.length === 0 || arreglo.instrumentoElegida() === "Solo MIDI") { menuSoloMidi.popup(); return }
        if (JSON.parse(t).ventana) { Dispositivos.ventanaInstrumento(); return }
        Qt.createComponent("qrc:/qt/qml/Quantum/qml/FxFlotante.qml").createObject(null, { indice: -1 })
    }
    clip: true
    property alias lienzo: arreglo
    function abrirAgregarPistas() { agregarPistas.open() }
    Rectangle { anchors.fill: parent; color: Tema.panel; z: -1 }

    // La barra de herramientas del arreglo: arriba del arreglo o en una columna a la izquierda.
    // El agarre (los puntitos) abre el menú para moverla.
    readonly property bool vertical: Cancion.lugarHerramientas === "izquierda"
    Rectangle {
        id: herramientas
        anchors.left: parent.left
        anchors.top: parent.top
        width: vista.vertical ? 38 : parent.width
        height: vista.vertical ? parent.height : 30
        color: Tema.barra
        Rectangle { visible: !vista.vertical; anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Tema.fondo }
        Rectangle { visible: vista.vertical; anchors.right: parent.right; width: 1; height: parent.height; color: Tema.fondo }
        Grid {
            id: grilla
            anchors.left: parent.left
            anchors.top: parent.top
            anchors.leftMargin: vista.vertical ? 8 : 6
            anchors.topMargin: vista.vertical ? 6 : 3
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
            Boton { icono: "puntero"; ayuda: "Puntero: mueve la región desde cualquier parte (1)"; encendido: arreglo.herramienta === 0; onClicked: arreglo.ponerHerramienta(0) }
            Boton { icono: "cuchilla"; ayuda: "Cuchilla: corta donde haces clic (2)"; encendido: arreglo.herramienta === 1; onClicked: arreglo.ponerHerramienta(1) }
            Boton { icono: "goma"; ayuda: "Goma: borra la región o el punto (3)"; encendido: arreglo.herramienta === 2; onClicked: arreglo.ponerHerramienta(2) }
            Boton { icono: "rango"; ayuda: "Rango: arrastra para elegir una parte y cortarla, copiarla o borrarla (4)"; encendido: arreglo.herramienta === 3; onClicked: arreglo.ponerHerramienta(3) }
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


    Arreglo {
        antialiasing: true
        id: arreglo
        anchors.fill: parent
        anchors.topMargin: vista.vertical ? 0 : herramientas.height
        anchors.leftMargin: vista.vertical ? herramientas.width : 0
        anchors.rightMargin: barraV.visible ? barraV.width : 0
        anchors.bottomMargin: barraH.height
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
        id: zonaArreglo
        anchors.fill: arreglo
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        preventStealing: true
        // El foco pasa al arreglo: Supr, Ctrl+C… vuelven a ser para sus regiones y no para las notas.
        onPressed: (m) => { zonaArreglo.forceActiveFocus(); arreglo.presionar(m.x, m.y, m.button, m.modifiers, Motor.reproduciendo) }
        onPositionChanged: (m) => {
            if (pressed) arreglo.arrastrar(m.x, m.y, m.modifiers)
            else arreglo.mirar(m.x, m.y)
        }
        onReleased: (m) => arreglo.soltar(m.x, m.y)
        onDoubleClicked: (m) => arreglo.doble(m.x, m.y)
        onWheel: (r) => arreglo.rueda(r.x, r.y, r.angleDelta.x, r.angleDelta.y, r.modifiers)
        cursorShape: arreglo.cursor
    }
    // Arrastrando fuera del borde, el arreglo se desliza hacia ese lado.
    Timer {
        interval: 40
        repeat: true
        running: zonaArreglo.pressed
        onTriggered: arreglo.deslizar(zonaArreglo.mouseX, zonaArreglo.mouseY)
    }

    // Soltar: lo arrastrado del navegador (efecto, instrumento, efecto MIDI, sonido) o archivos
    // de audio y video del escritorio.
    DropArea {
        anchors.fill: arreglo
        keys: ["quantum", "text/uri-list"]
        onDropped: (d) => {
            const p = mapToItem(arreglo, d.x, d.y)
            if (d.hasUrls) arreglo.soltarEn(p.x, p.y, d.urls.map((u) => u.toString()).join("\n"))
            else if (d.source && d.source.dato) arreglo.soltarEn(p.x, p.y, d.source.dato)
        }
        Rectangle { anchors.fill: parent; visible: parent.containsDrag; color: "transparent"; border.color: Tema.acento; border.width: 2 }
    }

    // La ayuda corta de lo que hay bajo el mouse (los botones de la cabecera, el ícono).
    ToolTip {
        id: ayudaCorta
        parent: arreglo
        visible: zonaArreglo.containsMouse && !zonaArreglo.pressed && arreglo.ayuda.length > 0 && zonaArreglo.mouseX < arreglo.cabecera + 4
        x: zonaArreglo.mouseX + 14
        y: zonaArreglo.mouseY + 16
        delay: 450
        text: arreglo.ayuda
    }

    // Los menús de clic derecho (Rust dice cuál abrir en `arreglo.menu`).
    property real menuX: 0
    property real menuY: 0
    Connections {
        target: arreglo
        function onMenuChanged() {
            const m = arreglo.menu
            if (m === "region") menuRegion.popup()
            else if (m === "fundido-entrada") menuFundidoEntrada.popup()
            else if (m === "fundido-salida") menuFundidoSalida.popup()
            else if (m === "volumen") menuVolumen.popup()
            else if (m === "tramo") menuTramo.popup()
            else if (m === "pista") { menuPista.instrumento = arreglo.instrumentoElegida(); menuPista.popup() }
            else if (m === "marca") menuMarca.popup()
            else if (m === "fondo") { menuFondo.loop = Motor.bucle; menuFondo.popup() }
            else if (m === "regla") { menuRegla.loop = Motor.bucle; menuRegla.popup() }
            else if (m === "grupo") menuGrupo.popup()
            else if (m === "carpeta") menuCarpeta.popup()
            else if (m === "toma") menuToma.popup()
            else if (m === "acorde") menuAcorde.popup()
            else if (m === "acordes-ventana") vista.comando("acordes")
            else if (m === "acorde-nombre") pedirTexto.pedir("Acorde (por ejemplo C, Am7, F#m, G/B)", arreglo.menuTexto, "renombrar")
            else if (m === "auto") menuAuto.popup()
            else if (m === "pista-nombre") pedirTexto.pedir("Nombre de la pista", arreglo.menuTexto, "renombrar")
            else if (m === "icono") elegirIcono.open()
            else if (m === "agregar") agregarPistas.open()
            else if (m === "editar-midi") vista.comando("pestana:1")
            else if (m === "instrumento") vista.abrirInstrumento()
            else if (m === "editar-audio") vista.comando("pestana:3")
        }
    }
    // La línea de volumen de la región.
    component MenuVolumen: Menu {
        id: mv
        property int actual: -1
        property bool suelto: false
        title: "Línea de volumen"
        width: 250
        onAboutToShow: actual = arreglo.formaDe("volumen")
        MenuItem { text: "Agregar un punto aquí"; onTriggered: arreglo.accion("volumen", "punto") }
        MenuItem { text: "Borrar el punto de aquí"; enabled: mv.actual >= 0; onTriggered: arreglo.accion("volumen", "borrar") }
        MenuSeparator {}
        ItemForma { forma: 1; enabled: mv.actual >= 0; actual: mv.actual === forma; onTriggered: arreglo.accion("volumen", "forma:1") }
        ItemForma { forma: 2; enabled: mv.actual >= 0; actual: mv.actual === forma; onTriggered: arreglo.accion("volumen", "forma:2") }
        ItemForma { forma: 3; enabled: mv.actual >= 0; actual: mv.actual === forma; onTriggered: arreglo.accion("volumen", "forma:3") }
        ItemForma { forma: 4; enabled: mv.actual >= 0; actual: mv.actual === forma; onTriggered: arreglo.accion("volumen", "forma:4") }
        MenuSeparator {}
        MenuItem { text: "Quitar la línea"; enabled: mv.actual >= 0; onTriggered: arreglo.accion("volumen", "quitar") }
        MenuItem { text: "Más opciones de la región…"; visible: mv.suelto; height: visible ? implicitHeight : 0; onTriggered: menuRegion.popup() }
    }
    MenuFundido { id: menuFundidoEntrada; lienzo: arreglo; suelto: true; onMasOpciones: menuRegion.popup() }
    MenuFundido { id: menuFundidoSalida; lienzo: arreglo; entrada: false; suelto: true; onMasOpciones: menuRegion.popup() }
    MenuVolumen { id: menuVolumen; suelto: true }
    // La forma de un tramo de la automatización.
    Menu {
        id: menuTramo
        property int actual: -1
        width: 230
        onAboutToShow: actual = arreglo.formaDe("auto")
        ItemForma { forma: 1; actual: menuTramo.actual === forma; onTriggered: arreglo.accion("tramo", "1") }
        ItemForma { forma: 2; actual: menuTramo.actual === forma; onTriggered: arreglo.accion("tramo", "2") }
        ItemForma { forma: 3; actual: menuTramo.actual === forma; onTriggered: arreglo.accion("tramo", "3") }
        ItemForma { forma: 4; actual: menuTramo.actual === forma; onTriggered: arreglo.accion("tramo", "4") }
    }
    Menu {
        id: menuRegion
        MenuItem { text: "Cortar en el cursor"; onTriggered: arreglo.accion("cortar-cursor", "") }
        MenuItem { text: "Cortar en los bordes del rango"; onTriggered: arreglo.accion("cortar-rango", "") }
        MenuItem { text: "Duplicar (Ctrl+D)"; onTriggered: arreglo.accion("duplicar", "") }
        MenuItem { text: "Borrar (Supr)"; onTriggered: arreglo.accion("borrar", "") }
        MenuSeparator {}
        MenuItem { text: "Normalizar a −1 dB"; onTriggered: arreglo.accion("normalizar", "") }
        MenuItem { text: "Ganancia a 0 dB"; onTriggered: arreglo.accion("ganancia-0", "") }
        MenuItem { text: "Invertir (al revés)"; onTriggered: arreglo.accion("invertir", "") }
        MenuSeparator {}
        MenuFundido { lienzo: arreglo }
        MenuFundido { lienzo: arreglo; entrada: false }
        MenuVolumen {}
        MenuItem { text: "Quitar los fundidos"; onTriggered: arreglo.accion("sin-fundidos", "") }
        MenuSeparator {}
        MenuItem { text: "Bucle en la región"; onTriggered: arreglo.accion("bucle", "") }
        MenuSeparator { visible: arreglo.menuTexto !== "midi" }
        MenuItem {
            text: "Separar en pistas con IA (voz, batería, bajo…)…"
            visible: arreglo.menuTexto !== "midi"
            height: visible ? implicitHeight : 0
            onTriggered: { arreglo.accion("elegir-esta", ""); vista.comando("separar") }
        }
        MenuItem {
            text: "Convertir audio en MIDI…"
            visible: arreglo.menuTexto !== "midi"
            height: visible ? implicitHeight : 0
            onTriggered: { arreglo.accion("elegir-esta", ""); vista.comando("a-midi") }
        }
        MenuSeparator { visible: arreglo.menuTexto === "midi" }
        MenuItem { text: "Convertir MIDI a audio"; visible: arreglo.menuTexto === "midi"; height: visible ? implicitHeight : 0; onTriggered: arreglo.accion("a-audio", "efectos") }
        MenuItem { text: "Convertir MIDI a audio (sin efectos)"; visible: arreglo.menuTexto === "midi"; height: visible ? implicitHeight : 0; onTriggered: arreglo.accion("a-audio", "") }
        MenuItem { text: "Editar el patrón"; visible: arreglo.menuTexto === "midi"; height: visible ? implicitHeight : 0; onTriggered: vista.comando("pestana:2") }
    }
    // Pista MIDI sin instrumento: qué ponerle.
    Menu {
        id: menuSoloMidi
        width: 300
        MenuItem { text: "Solo MIDI: sin instrumento"; enabled: false }
        MenuSeparator {}
        MenuItem { text: "Poner el Sintetizador QUANTUM"; onTriggered: arreglo.accion("sintetizador", "") }
        MenuItem { text: "Elegir un instrumento en el navegador…"; onTriggered: vista.comando("instrumentos") }
    }
    Menu {
        id: menuPista
        property string instrumento: ""
        MenuItem { text: "Renombrar…"; onTriggered: pedirTexto.pedir("Nombre de la pista", arreglo.menuTexto, "renombrar") }
        MenuItem {
            text: "Quitar el instrumento (solo MIDI)"
            visible: menuPista.instrumento.length > 0 && menuPista.instrumento !== "Solo MIDI"
            height: visible ? implicitHeight : 0
            onTriggered: arreglo.accion("solo-midi", "")
        }
        MenuItem {
            text: "Poner el Sintetizador QUANTUM"
            visible: menuPista.instrumento === "Solo MIDI"
            height: visible ? implicitHeight : 0
            onTriggered: arreglo.accion("sintetizador", "")
        }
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
        Menu {
            title: "Fundido de entrada"
            Repeater {
                model: [["1 compás", 1], ["2 compases", 2], ["4 compases", 4], ["8 compases", 8]]
                MenuItem { required property var modelData; text: modelData[0]; onTriggered: arreglo.accion("fundido-pista", "entrada:" + modelData[1]) }
            }
        }
        Menu {
            title: "Fundido de salida"
            Repeater {
                model: [["1 compás", 1], ["2 compases", 2], ["4 compases", 4], ["8 compases", 8]]
                MenuItem { required property var modelData; text: modelData[0]; onTriggered: arreglo.accion("fundido-pista", "salida:" + modelData[1]) }
            }
        }
        Menu {
            id: menuIconoPista
            title: "Ícono"
            Repeater {
                model: vista.iconos
                MenuItem { required property var modelData; text: modelData[1]; onTriggered: arreglo.accion("icono", modelData[0]) }
            }
        }
        Menu {
            title: "Entrada"
            MenuItem { text: "Ninguna"; onTriggered: arreglo.accion("entrada", "ninguna") }
            Repeater {
                model: Math.max(1, Cancion.entradas - 1)
                MenuItem { required property int index; text: "Estéreo " + (index + 1) + "-" + (index + 2); onTriggered: arreglo.accion("entrada", "e:" + index) }
            }
            Repeater {
                model: Math.max(1, Cancion.entradas)
                MenuItem { required property int index; text: "Mono " + (index + 1); onTriggered: arreglo.accion("entrada", "m:" + index) }
            }
        }
        MenuSeparator {}
        MenuItem { text: "Agrupar las elegidas (Ctrl+G)"; onTriggered: arreglo.accion("agrupar", "") }
        MenuItem { text: "Desagrupar (Ctrl+Mayús+G)"; onTriggered: arreglo.accion("desagrupar", "") }
        MenuItem { text: "Poner las elegidas en una carpeta"; onTriggered: arreglo.accion("carpeta", "") }
        MenuSeparator {}
        MenuItem { text: "Agregar pistas…"; onTriggered: agregarPistas.open() }
        MenuItem { text: "Agregar pista de instrumento"; onTriggered: arreglo.accion("agregar-instrumento", "") }
        MenuItem { text: "Agregar pista MIDI (sin instrumento)"; onTriggered: arreglo.accion("agregar-midi", "") }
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
        MenuItem { text: "Usar esta parte"; onTriggered: arreglo.accion("usar-parte", "") }
        MenuItem { text: "Cortar la toma aquí"; onTriggered: arreglo.accion("cortar", "") }
        MenuItem { text: "Borrar esta parte"; onTriggered: arreglo.accion("borrar-parte", "") }
        MenuSeparator {}
        MenuItem { text: "Usar la toma entera"; onTriggered: arreglo.accion("usar", "") }
        MenuItem { text: "Borrar la toma entera"; onTriggered: arreglo.accion("borrar", "") }
    }
    Menu {
        id: menuAcorde
        MenuItem { text: "Ver en guitarra y piano…"; onTriggered: vista.comando("acordes:" + arreglo.menuTexto) }
        MenuItem { text: "Cambiar el acorde…"; onTriggered: pedirTexto.pedir("Acorde (por ejemplo C, Am7, F#m, G/B)", arreglo.menuTexto, "renombrar") }
        MenuItem { text: "Borrar el acorde"; onTriggered: arreglo.accion("borrar", "") }
    }
    // Qué automatizar: volumen, paneo, los carriles que ya hay y los parámetros de cada efecto.
    Menu {
        id: menuAuto
        Instantiator {
            model: arreglo.menu === "auto" ? arreglo.menuTexto.split("\n") : []
            delegate: MenuItem {
                required property string modelData
                readonly property var partes: modelData.split("\t")
                text: partes[1] || ""
                enabled: partes[0] !== "-"
                font.bold: partes[0] === "-"
                onTriggered: arreglo.accion("auto-param", partes[0])
            }
            onObjectAdded: (i, o) => menuAuto.insertItem(i, o)
            onObjectRemoved: (i, o) => menuAuto.removeItem(o)
        }
    }
    Menu {
        id: menuFondo
        property bool loop: false
        MenuItem { text: "Poner el cursor aquí"; onTriggered: arreglo.accion("cursor-aqui", "") }
        MenuItem { text: menuFondo.loop ? "Apagar el loop" : "Encender el loop"; onTriggered: arreglo.accion("loop-alternar", "") }
        MenuItem { text: "Loop en este compás"; onTriggered: arreglo.accion("loop-compas", "") }
        MenuItem { text: "Loop en las regiones elegidas"; onTriggered: arreglo.accion("loop-elegidas", "") }
        MenuItem { text: "Quitar el loop"; onTriggered: arreglo.accion("loop-quitar", "") }
        MenuSeparator {}
        MenuItem { text: "Pegar aquí"; onTriggered: { arreglo.accion("cursor-aqui", ""); Cancion.pegar() } }
        MenuItem { text: "Agregar un marcador aquí"; onTriggered: arreglo.accion("marcador-aqui", "") }
        MenuSeparator {}
        MenuItem { text: "Agregar pistas…"; onTriggered: agregarPistas.open() }
        MenuItem { text: "Agregar pista de audio"; onTriggered: arreglo.accion("agregar-audio", "") }
        MenuItem { text: "Agregar pista de instrumento"; onTriggered: arreglo.accion("agregar-instrumento", "") }
        MenuItem { text: "Agregar pista MIDI (sin instrumento)"; onTriggered: arreglo.accion("agregar-midi", "") }
    }
    // Clic derecho en la regla: el loop, el cursor y los marcadores.
    Menu {
        id: menuRegla
        property bool loop: false
        MenuItem { text: "Poner el cursor aquí"; onTriggered: arreglo.accion("cursor-aqui", "") }
        MenuSeparator {}
        MenuItem { text: menuRegla.loop ? "Apagar el loop" : "Encender el loop"; onTriggered: arreglo.accion("loop-alternar", "") }
        MenuItem { text: "Loop en este compás"; onTriggered: arreglo.accion("loop-compas", "") }
        MenuItem { text: "Loop en las regiones elegidas"; onTriggered: arreglo.accion("loop-elegidas", "") }
        MenuItem { text: "Quitar el loop"; onTriggered: arreglo.accion("loop-quitar", "") }
        MenuSeparator {}
        MenuItem { text: "Agregar un marcador aquí"; onTriggered: arreglo.accion("marcador-aqui", "") }
    }
    readonly property var iconos: [["bateria", "Batería"], ["percusion", "Percusión"], ["bajo", "Bajo"], ["guitarra", "Guitarra"], ["teclado", "Teclado / piano"], ["sinte", "Sintetizador"], ["voz", "Voz"], ["cuerdas", "Cuerdas"], ["vientos", "Vientos"], ["fx", "Efectos / ambiente"], ["", "Según el tipo"]]
    // El ícono de la pista, con la vista previa de cada uno.
    Popup {
        id: elegirIcono
        anchors.centerIn: parent
        padding: 10
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.borde }
        Column {
            spacing: 6
            Text { text: "Ícono de la pista"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra }
            Grid {
                columns: 4
                spacing: 6
                Repeater {
                    model: vista.iconos
                    Rectangle {
                        required property var modelData
                        width: 82; height: 64; radius: 4
                        color: zi.containsMouse ? Tema.controlHover : Tema.control
                        border.color: zi.containsMouse ? Tema.acento : Tema.borde
                        IconoPista { x: 25; y: 6; width: 32; height: 32; clave: modelData[0].length > 0 ? modelData[0] : "onda"; color: Tema.acento }
                        Text { y: 42; width: parent.width; horizontalAlignment: Text.AlignHCenter; text: modelData[1]; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: 9; elide: Text.ElideRight }
                        MouseArea { id: zi; anchors.fill: parent; hoverEnabled: true; onClicked: { arreglo.accion("icono", modelData[0]); elegirIcono.close() } }
                    }
                }
            }
        }
    }
    Menu {
        id: menuIcono
        Repeater {
            model: vista.iconos
            MenuItem { required property var modelData; text: modelData[1]; onTriggered: arreglo.accion("icono", modelData[0]) }
        }
    }

    // Agregar pistas: el tipo (con su ícono) y cuántas.
    Popup {
        id: agregarPistas
        property string tipo: "audio"
        anchors.centerIn: parent
        modal: true
        padding: 14
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.borde }
        onOpened: cantidad.value = 1
        Column {
            spacing: 10
            Text { text: "Agregar pistas"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium }
            Row {
                spacing: 8
                Repeater {
                    model: [["audio", "Audio", "Grabar voces, guitarras o importar audio"], ["instrumento", "Instrumento", "MIDI con un instrumento o plugin"], ["midi", "MIDI", "Solo notas: grabar y editar MIDI sin instrumento"], ["bus", "Bus", "Junta pistas o lleva efectos de envío"]]
                    Rectangle {
                        required property var modelData
                        width: 124; height: 92
                        radius: 4
                        color: agregarPistas.tipo === modelData[0] ? Qt.rgba(Tema.acento.r, Tema.acento.g, Tema.acento.b, 0.18) : Tema.control
                        border.color: agregarPistas.tipo === modelData[0] ? Tema.acento : Tema.borde
                        Column {
                            anchors.centerIn: parent
                            width: parent.width - 12
                            spacing: 4
                            Icono { nombre: modelData[0] === "audio" ? "nota" : (modelData[0] === "instrumento" ? "teclado" : (modelData[0] === "midi" ? "midi" : "mixer")); width: 22; height: 22; color: Tema.acento; anchors.horizontalCenter: parent.horizontalCenter }
                            Text { text: modelData[1]; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; font.weight: Font.Medium; anchors.horizontalCenter: parent.horizontalCenter }
                            Text { text: modelData[2]; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: 9; wrapMode: Text.WordWrap; width: parent.width; horizontalAlignment: Text.AlignHCenter }
                        }
                        MouseArea { anchors.fill: parent; onClicked: agregarPistas.tipo = modelData[0]; onDoubleClicked: { Cancion.agregarPista(modelData[0] + ":" + cantidad.value); agregarPistas.close() } }
                    }
                }
            }
            Row {
                spacing: 8
                Text { text: "Cantidad"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; anchors.verticalCenter: parent.verticalCenter }
                SpinBox { id: cantidad; from: 1; to: 64; value: 1; editable: true }
            }
            Row {
                spacing: 6
                anchors.right: parent.right
                Boton { text: "Cancelar"; onClicked: agregarPistas.close() }
                Boton { text: "Agregar"; encendido: true; onClicked: { Cancion.agregarPista(agregarPistas.tipo + ":" + cantidad.value); agregarPistas.close() } }
            }
        }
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
        property var flotante: null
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
                else if (p[0] === "paso") Patron.poner(n[0], n[1], n[2] === 1)
                else if (p[0] === "redoble") Patron.redoble(n[0], n[1])
                else if (p[0] === "llenar") Patron.llenar(n[0], n[1])
                else if (p[0] === "azar") Patron.azar(n[0])
                else if (p[0] === "crear-patron") Patron.crear()
                else if (p[0] === "notas-patron") { Patron.ponerBateria(false); Patron.ponerBase(n[0]) }
                else if (p[0] === "agregar-pista") Cancion.agregarPista(p[1])
                else if (p[0] === "duplicar") Cancion.duplicar()
                else if (p[0] === "comando") vista.comando(p[1])
                else if (p[0] === "importar") Cancion.importarArchivos(p.slice(1).join(" "))
                else if (p[0] === "usar-libreria") Biblioteca.usarLibreria(p[1])
                else if (p[0] === "descargar-libreria") Biblioteca.descargarLibreria(p[1], true)
                else if (p[0] === "abrir-instrumento") { vista.abrirInstrumento(); guion.flotante = null }
                else if (p[0] === "flotante-instrumento") guion.flotante = Qt.createComponent("qrc:/qt/qml/Quantum/qml/FxFlotante.qml").createObject(null, { indice: -1 })
                else if (p[0] === "sonido-carril") Patron.ponerSonido(n[0], p.slice(2).join(" "))
                else if (p[0] === "tocar-patron") Patron.tocarPatron()
                else if (p[0] === "patron-audio") Patron.aAudio()
                else if (p[0] === "midifx") Inspector.agregarMidiFx(n[0])
                else if (p[0] === "aplicarmidi") Inspector.aplicarMidiFx()
                else if (p[0] === "midifx-param") Inspector.ponerParamMidiFx(n[0], n[1], n[2])
                else if (p[0] === "carril-patron") Patron.elegirCarril(n[0])
                else if (p[0] === "patron-prob") Patron.probabilidad(n[0], n[1])
                else if (p[0] === "patron-cond") Patron.condicion(n[0], n[1])
                else if (p[0] === "efecto") Dispositivos.agregar(n[0], -1)
                else if (p[0] === "soltar-en") arreglo.soltarEn(n[0], n[1], p.slice(3).join(" "))
                else if (p[0] === "flotante") {
                    guion.flotante = Qt.createComponent("qrc:/qt/qml/Quantum/qml/FxFlotante.qml").createObject(null, { indice: n[0] })
                }
                else if (p[0] === "captura-flotante") {
                    const archivo = p[1]
                    guion.flotante.contentItem.children[0].grabToImage((r) => { r.saveToFile(archivo); console.log("captura:", archivo); guion.interval = 1; guion.start() })
                    return
                }
                else if (p[0] === "efecto-de") {
                    Dispositivos.leerCatalogo()
                    const buscado = p.slice(1).join(" ").toLowerCase()
                    const c = JSON.parse(Dispositivos.catalogo).find((e) => e.nombre.toLowerCase().indexOf(buscado) >= 0)
                    if (c) Dispositivos.agregar(c.n, -1)
                    console.log("efecto-de:", buscado, c ? c.nombre : "no está")
                }
                else if (p[0] === "param") Dispositivos.ponerParam(n[0], n[1], n[2])
                else if (p[0] === "lugar") Cancion.moverHerramientas(p[1])
                else if (p[0] === "agrupar") Cancion.agrupar()
                else if (p[0] === "carpeta") Cancion.crearCarpeta()
                else if (p[0] === "copiar") Cancion.copiar(false)
                else if (p[0] === "pegar") Cancion.pegar()
                else if (p[0] === "acordes") vista.comando("acordes:" + (p[1] || ""))
                else if (p[0] === "mirar") arreglo.mirar(n[0], n[1])
                else if (p[0] === "rueda") arreglo.rueda(n[0], n[4] || 0, n[1], n[2], n[3] || 0)
                else if (p[0] === "esperar") { interval = n[0]; start(); return }
                else if (p[0] === "captura") {
                    const archivo = p[1]
                    vista.Window.contentItem.grabToImage((r) => { r.saveToFile(archivo); console.log("captura:", archivo); guion.interval = 1; guion.start() })
                    return
                }
                else if (p[0] === "maximizar") vista.Window.window.showMaximized()
                else if (p[0] === "reproducir") Motor.alternarReproducir()
                else if (p[0] === "nivel") console.log("NIVEL " + Motor.nivel.toFixed(3))
                else if (p[0] === "midi-ruteo") Inspector.ponerMidi(p[1], p.slice(2).join(" "))
                else if (p[0] === "tocar") Motor.nota(n[0], n.length > 1 ? n[1] : 100)
                else if (p[0] === "programa") Dispositivos.elegirPrograma(p.slice(1).join(" "))
                else if (p[0] === "control") Dispositivos.ponerControl(n[0], n[1])
                else if (p[0] === "vivas") console.log("VIVAS " + Dispositivos.teclasVivas())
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
        background: Rectangle { color: Tema.panel }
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
        background: Rectangle { color: Tema.panel }
        readonly property real visibleAlto: arreglo.height - arreglo.regla
        readonly property real total: Math.max(arreglo.altoTotal + 40, visibleAlto)
        visible: total > visibleAlto + 1
        policy: ScrollBar.AlwaysOn
        size: Math.min(1, visibleAlto / total)
        position: arreglo.despl / total
        onPositionChanged: if (pressed) arreglo.despl = Math.max(0, position * total)
    }
    Marco {}
}
