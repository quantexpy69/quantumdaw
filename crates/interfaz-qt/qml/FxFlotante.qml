// La ventana flotante de un efecto (o del instrumento): todas sus opciones a la vista. Arriba, su
// gráfico grande si tiene (EQ con espectro, compresor); abajo, todos sus parámetros como perillas,
// en grupos (las bandas del EQ, una por fila). Se mueve desde su barra, se agranda desde la
// esquina y se pueden tener varias abiertas a la vez.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Window {
    id: v
    property bool master: false
    property int indice: 0          // −1: el instrumento de la pista
    property var datos: null
    property string crudo: ""
    property var vivas: []          // las teclas que suenan ahora
    width: 760
    height: 560
    minimumWidth: 420
    minimumHeight: 260
    visible: true
    color: Tema.fondo
    flags: Qt.Window | Qt.FramelessWindowHint
    title: datos ? datos.nombre : "Efecto"
    palette {
        window: Tema.panel
        windowText: Tema.texto
        base: Tema.fondo
        alternateBase: Tema.panel
        text: Tema.texto
        button: Tema.control
        buttonText: Tema.texto
        brightText: "#FFFFFF"
        highlight: Tema.acento
        highlightedText: Tema.texto
        light: Tema.controlHover
        midlight: Tema.control
        mid: Tema.borde
        dark: Tema.fondo
        shadow: "#000000"
        placeholderText: Tema.textoApagado
        toolTipBase: Tema.panel
        toolTipText: Tema.texto
    }

    // Los datos se vuelven a leer 15 veces por segundo (los valores se mueven con la automatización).
    function leer() {
        const t = Dispositivos.parametrosDe(v.master, v.indice)
        if (t.length === 0) { v.close(); return }
        if (v.crudo !== t) { v.crudo = t; v.datos = JSON.parse(t) }
    }
    function leerTeclas() {
        const t = Dispositivos.teclasVivas()
        if (v.vivas.join(",") !== t) v.vivas = t.length > 0 ? t.split(",").map(Number) : []
    }
    Timer { interval: 33; running: v.visible && v.indice < 0; repeat: true; onTriggered: v.leerTeclas() }
    Timer { interval: 66; running: v.visible; repeat: true; triggeredOnStart: true; onTriggered: v.leer() }
    onClosing: v.destroy()

    readonly property var params: datos ? datos.params : []
    // Grupos: en el EQ, una fila por banda (6 parámetros) y lo general al final; en los demás, de a 8.
    readonly property int porGrupo: datos && datos.grafico === "eq" ? 6 : 8

    Rectangle {
        anchors.fill: parent
        color: Tema.fondo
        border.color: Tema.borde
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: 1
            spacing: 0
            // Barra de la ventana.
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 32
                color: Tema.barra
                MouseArea { anchors.fill: parent; onPressed: v.startSystemMove(); onDoubleClicked: v.visibility === Window.Maximized ? v.showNormal() : v.showMaximized() }
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 8
                    anchors.rightMargin: 4
                    spacing: 6
                    Rectangle { width: 4; height: 18; radius: 2; color: v.datos ? v.datos.color : Tema.acento }
                    Text { text: v.datos ? v.datos.nombre : ""; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium; Layout.fillWidth: true; elide: Text.ElideRight }
                    Text { visible: v.datos && v.datos.formato.length > 0; text: v.datos ? v.datos.formato : ""; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                    Boton {
                        visible: v.indice >= 0
                        text: v.datos && v.datos.apagado ? "Apagado" : "Encendido"
                        encendido: v.datos && !v.datos.apagado
                        implicitHeight: 22
                        ayuda: "Encender o puentear el efecto"
                        onClicked: Dispositivos.puentear(v.indice)
                    }
                    Boton {
                        visible: v.datos && v.datos.ventana
                        text: "Su ventana"
                        implicitHeight: 22
                        ayuda: "Abrir la ventana propia del plugin"
                        onClicked: v.indice < 0 ? Dispositivos.ventanaInstrumento() : Dispositivos.ventana(v.indice)
                    }
                    AbstractButton {
                        implicitWidth: 30; implicitHeight: 24
                        hoverEnabled: true
                        onClicked: v.close()
                        background: Rectangle { radius: Tema.radio; color: parent.hovered ? "#C9403A" : "transparent" }
                        contentItem: Icono { nombre: "cerrar"; color: Tema.textoSuave; width: 12; height: 12 }
                    }
                }
            }
            // El gráfico, grande.
            EditorFx {
                id: grafico
                visible: v.datos !== null && v.datos.grafico.length > 0 && v.indice >= 0
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? Math.max(180, v.height * 0.45) : 0
                Layout.margins: 8
                master: v.master
                indice: v.indice
                FrameAnimation { running: grafico.visible; onTriggered: grafico.repintar() }
                Component.onDestruction: grafico.dejar()
                MouseArea {
                    anchors.fill: parent
                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                    onPressed: (m) => grafico.presionar(m.x, m.y, m.button === Qt.RightButton)
                    onPositionChanged: (m) => grafico.arrastrar(m.x, m.y)
                    onReleased: grafico.soltar()
                    onDoubleClicked: (m) => grafico.doble(m.x, m.y)
                    onWheel: (r) => grafico.rueda(r.x, r.y, r.angleDelta.y)
                }
            }
            // El instrumento: un teclado para tocarlo (las teclas que suenan, claras; las demás, apagadas).
            Item {
                id: teclado
                visible: v.indice < 0
                Layout.fillWidth: true
                Layout.preferredHeight: visible ? 96 : 0
                Layout.margins: 8
                Layout.topMargin: 18
                readonly property var rango: v.datos && v.datos.rango ? v.datos.rango : [0, 127]
                // Desde el Do de abajo de lo que suena (o Do3), las octavas que entren.
                readonly property int desde: Math.max(0, Math.min(Math.floor(rango[0] / 12) * 12, 127 - 12))
                readonly property int blancas: Math.max(14, Math.floor(width / 22))
                readonly property real ancho: width / blancas
                property int tocando: -1
                function blanca(i) { return desde + Math.floor(i / 7) * 12 + [0, 2, 4, 5, 7, 9, 11][i % 7] }
                Text {
                    anchors.left: parent.left; anchors.bottom: parent.top; anchors.bottomMargin: 1
                    text: "Toca para escucharlo" + (v.datos && v.datos.rango ? " · suena de " + (v.datos.rangoTexto || "la tecla " + teclado.rango[0] + " a la " + teclado.rango[1]) : "") + (v.datos && v.datos.info ? " · " + v.datos.info : "")
                    color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini
                }
                Repeater {
                    model: teclado.blancas
                    Rectangle {
                        required property int index
                        readonly property int nota: teclado.blanca(index)
                        readonly property bool suena: nota >= teclado.rango[0] && nota <= teclado.rango[1]
                        x: index * teclado.ancho; y: 12
                        width: teclado.ancho - 1; height: teclado.height - 12
                        radius: 2
                        readonly property bool viva: teclado.tocando === nota || v.vivas.indexOf(nota) >= 0
                        // Fuera de su rango también se ve lo que se toca, pero apagado: no suena.
                        color: viva ? (suena ? Tema.acento : Tema.acentoOscuro) : (suena ? "#E8E8EA" : "#5A5A60")
                        Text { visible: nota % 12 === 0; anchors.bottom: parent.bottom; anchors.horizontalCenter: parent.horizontalCenter; anchors.bottomMargin: 2; text: "Do" + (Math.floor(nota / 12) - 1); color: "#333"; font.pixelSize: 9 }
                    }
                }
                Repeater {
                    model: teclado.blancas
                    Rectangle {
                        required property int index
                        readonly property int nota: teclado.blanca(index) + 1
                        visible: [0, 1, 3, 4, 5].indexOf(index % 7) >= 0 && index < teclado.blancas - 1
                        readonly property bool suena: nota >= teclado.rango[0] && nota <= teclado.rango[1]
                        x: (index + 1) * teclado.ancho - teclado.ancho * 0.3; y: 12
                        width: teclado.ancho * 0.6; height: (teclado.height - 12) * 0.6
                        radius: 2
                        readonly property bool viva: teclado.tocando === nota || v.vivas.indexOf(nota) >= 0
                        color: viva ? (suena ? Tema.acento : Tema.acentoOscuro) : (suena ? "#1A1A1C" : "#3A3A3E")
                    }
                }
                MouseArea {
                    anchors.fill: parent
                    anchors.topMargin: 12
                    function nota(m) {
                        const i = Math.floor(m.x / teclado.ancho)
                        const negra = m.y < (teclado.height - 12) * 0.6
                        if (negra) {
                            const r = m.x - i * teclado.ancho
                            if (r > teclado.ancho * 0.7 && [0, 1, 3, 4, 5].indexOf(i % 7) >= 0) return teclado.blanca(i) + 1
                            if (r < teclado.ancho * 0.3 && i > 0 && [0, 1, 3, 4, 5].indexOf((i - 1) % 7) >= 0) return teclado.blanca(i - 1) + 1
                        }
                        return teclado.blanca(i)
                    }
                    onPressed: (m) => { teclado.tocando = nota(m); Motor.nota(teclado.tocando, 100) }
                    onPositionChanged: (m) => { const n = nota(m); if (n !== teclado.tocando && teclado.tocando >= 0) { Motor.nota(teclado.tocando, 0); teclado.tocando = n; Motor.nota(n, 100) } }
                    onReleased: { if (teclado.tocando >= 0) Motor.nota(teclado.tocando, 0); teclado.tocando = -1 }
                }
            }
            // Qué instrumento de la librería suena, lo que se elige de una lista y lo que se prende.
            Flow {
                visible: v.indice < 0 && v.datos !== null && ((v.datos.programas || []).length > 1 || (v.datos.listas || []).length > 0 || (v.datos.botones || []).length > 0)
                Layout.fillWidth: true
                Layout.leftMargin: 8
                Layout.rightMargin: 8
                spacing: 8
                component Lista: Column {
                    property alias titulo: rotulo.text
                    property alias opciones: caja.model
                    property int actual: 0
                    signal elegida(int i)
                    spacing: 2
                    Text { id: rotulo; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                    ComboBox {
                        id: caja
                        width: 168; height: 26
                        font.family: Tema.fuente
                        font.pixelSize: Tema.letraChica
                        currentIndex: parent.actual
                        onActivated: (i) => { parent.elegida(i); currentIndex = Qt.binding(() => parent.actual) }
                    }
                }
                Lista {
                    visible: v.datos !== null && (v.datos.programas || []).length > 1
                    titulo: "Instrumento"
                    opciones: v.datos && v.datos.programas ? v.datos.programas.map((p) => p.nombre) : []
                    actual: v.datos && v.datos.programa ? v.datos.programa : 0
                    onElegida: (i) => Dispositivos.elegirPrograma(v.datos.programas[i].archivo)
                }
                Repeater {
                    model: v.datos && v.datos.listas ? v.datos.listas.length : 0
                    Lista {
                        required property int index
                        readonly property var dato: v.datos && v.datos.listas ? v.datos.listas[index] : null
                        titulo: dato ? dato.nombre : ""
                        opciones: dato ? dato.opciones : []
                        actual: dato ? dato.actual : 0
                        onElegida: (i) => Dispositivos.ponerControl(dato.n, dato.valores[i])
                    }
                }
                Repeater {
                    model: v.datos && v.datos.botones ? v.datos.botones.length : 0
                    Column {
                        required property int index
                        readonly property var dato: v.datos && v.datos.botones ? v.datos.botones[index] : null
                        spacing: 2
                        Text { text: parent.dato ? parent.dato.nombre : ""; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                        Boton {
                            implicitHeight: 26
                            text: parent.dato && parent.dato.si ? "Encendido" : "Apagado"
                            encendido: parent.dato ? parent.dato.si : false
                            onClicked: Dispositivos.ponerControl(parent.dato.n, parent.dato.si ? 0 : 127)
                        }
                    }
                }
            }
            // Las teclas de la librería (qué suena en cada nota), si las nombra.
            Flow {
                visible: v.datos !== null && v.datos.teclas !== undefined && v.datos.teclas.length > 0
                Layout.fillWidth: true
                Layout.margins: 8
                spacing: 4
                Repeater {
                    model: v.datos && v.datos.teclas ? v.datos.teclas : []
                    Rectangle {
                        required property var modelData
                        readonly property bool viva: v.vivas.indexOf(modelData.nota) >= 0
                        width: etiqueta.implicitWidth + 12; height: 20; radius: 3
                        color: "#1C1C20"; border.color: viva ? Tema.acento : Tema.marco
                        Text { id: etiqueta; anchors.centerIn: parent; text: modelData.nota + " · " + modelData.nombre; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                    }
                }
            }
            // Todos los parámetros.
            Flickable {
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentHeight: grupos.height + 12
                clip: true
                ScrollBar.vertical: ScrollBar { background: Rectangle { color: Tema.panel } }
                Column {
                    id: grupos
                    x: 8; y: 6
                    width: parent.width - 16
                    spacing: 6
                    Repeater {
                        model: Math.ceil(v.params.length / v.porGrupo)
                        Rectangle {
                            required property int index
                            readonly property int g: index
                            width: grupos.width
                            height: fila.height + 10
                            radius: 3
                            color: "#18181A"
                            Text {
                                x: 8; y: 4
                                text: v.datos && v.datos.grafico === "eq" && g < 8 ? "Banda " + (g + 1) : (v.params.length > v.porGrupo ? "Grupo " + (g + 1) : "")
                                color: Tema.textoApagado
                                font.family: Tema.fuente
                                font.pixelSize: Tema.letraMini
                            }
                            Flow {
                                id: fila
                                x: 6; y: 20
                                width: parent.width - 12
                                spacing: 2
                                Repeater {
                                    // Por cantidad y no por lista: si no, cada cambio de valor rehace la perilla que se
                                    // está girando.
                                    model: Math.max(0, Math.min(v.porGrupo, v.params.length - g * v.porGrupo))
                                    Perilla {
                                        required property int index
                                        readonly property var modelData: v.params[j] || ({ nombre: "", t: 0, defecto: 0, texto: "" })
                                        readonly property int j: g * v.porGrupo + index
                                        width: 70; height: 70
                                        titulo: modelData.nombre.length > 13 ? modelData.nombre.substring(0, 12) + "…" : modelData.nombre
                                        valor: modelData.t
                                        defecto: modelData.defecto
                                        texto: modelData.texto
                                        onCambiado: (val) => v.indice < 0 ? Dispositivos.ponerParamInstrumento(modelData.j !== undefined ? modelData.j : j, val) : Dispositivos.ponerParamDe(v.master, v.indice, j, val)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        // Agrandar desde la esquina.
        MouseArea {
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            width: 14; height: 14
            cursorShape: Qt.SizeFDiagCursor
            onPressed: v.startSystemResize(Qt.RightEdge | Qt.BottomEdge)
        }
    }
}
