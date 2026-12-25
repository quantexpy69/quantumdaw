// El secuenciador de pasos (pestaña «Patrón» del panel de abajo): la región MIDI elegida como
// rejilla. Cada carril es un sonido (kit de batería o notas) y cada columna un paso.
// - Clic prende o apaga; arrastrar pinta o borra varios; clic derecho: redobles (1 a 4 golpes).
// - Mayús+arrastrar arriba o abajo sobre una celda: su fuerza (se ve como una barra adentro).
// - El nombre del carril suena al tocarlo; su menú (⋯) llena cada 1/2/4/8 pasos, pone pasos al
//   azar, corre el carril o lo limpia.
// - Arriba: los números de paso con los tiempos marcados y el paso que suena.
// - Abajo, para el carril elegido: la fuerza, la probabilidad (%) o la condición de cada paso
//   (1.ª de cada 2, solo la primera vuelta…). Un paso con probabilidad se ve más tenue y uno con
//   condición lleva la marca arriba.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtQuick.Dialogs
import Quantum

Rectangle {
    id: vista
    color: Tema.fondo
    readonly property var carriles: Patron.carriles.length > 0 ? JSON.parse(Patron.carriles) : []
    readonly property var celdas: Patron.celdas.length > 0 ? JSON.parse(Patron.celdas) : ({})
    readonly property real nombres: 132
    readonly property real altoCarril: 20
    // Qué muestra la fila de abajo: 0 fuerza, 1 probabilidad, 2 condición.
    property int fila: 0
    readonly property var condiciones: JSON.parse(Patron.condiciones())
    function nombreCondicion(c) {
        for (let i = 0; i < condiciones.length; i++) if (condiciones[i].codigo === c) return condiciones[i].nombre
        return ""
    }
    // Una marca corta de la condición para la celda: «1/2», «1.ª», «>1».
    function marcaCondicion(c) {
        if (!c) return ""
        if (c === 1) return "1.ª"
        if (c === 2) return ">1"
        return ((c & 15) + 1) + "/" + (c >> 4)
    }
    FrameAnimation { running: vista.visible; onTriggered: Patron.actualizar() }

    // Pasos por tiempo (para marcar los grupos): 4 en semicorcheas, 2 en corcheas…
    readonly property int porTiempo: [1, 2, 4, 8, 16, 3, 6, 4][Patron.figura] || 4

    // Un sonido propio para un carril (archivo de audio).
    property int carrilSonido: 0
    FileDialog {
        id: elegirSonido
        title: "Sonido para el carril"
        nameFilters: ["Audio (*.wav *.mp3 *.flac *.ogg *.aiff *.aif *.m4a)", "Todos (*)"]
        onAccepted: Patron.ponerSonido(vista.carrilSonido, selectedFile.toString())
    }

    // Sin región MIDI: crear un patrón nuevo.
    Column {
        visible: !Patron.hay
        anchors.centerIn: parent
        anchors.verticalCenterOffset: 15
        spacing: 10
        z: 2
        Text { anchors.horizontalCenter: parent.horizontalCenter; text: "Arma ritmos paso a paso con los sonidos de batería de QUANTUM o con los tuyos"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
        Boton { anchors.horizontalCenter: parent.horizontalCenter; text: "Crear patrón de batería"; encendido: true; implicitHeight: 28; onClicked: Patron.crear() }
        Text { anchors.horizontalCenter: parent.horizontalCenter; text: "O elige una pista de instrumento o una región MIDI (también: doble clic en el espacio vacío de la pista)"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        // Controles del patrón.
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 30
            color: Tema.barra
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 8
                anchors.rightMargin: 8
                spacing: 5
                Boton { visible: Patron.hay; icono: Motor.reproduciendo ? "parar" : "reproducir"; encendido: Motor.reproduciendo; implicitWidth: 26; implicitHeight: 22; ayuda: "Tocar el patrón en bucle"; onClicked: Patron.tocarPatron() }
                Text { text: "PASOS · " + (Patron.hay ? Patron.titulo : "sin patrón"); color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8; Layout.fillWidth: true; elide: Text.ElideRight }
                Boton { visible: Patron.hay; text: "A audio"; implicitHeight: 22; ayuda: "Convertir el patrón en audio, en una pista nueva"; onClicked: Patron.aAudio() }
                Boton { text: "+ Patrón"; implicitHeight: 22; ayuda: "Crear un patrón de batería nuevo en el cursor"; onClicked: Patron.crear() }
                // El kit: la batería de QUANTUM o una librería de sonidos reales.
                Boton {
                    visible: Patron.hay && Patron.bateria
                    property var lista: []
                    text: { const a = lista.find((x) => x.actual); return "Kit: " + (a ? a.nombre : "elegir") + " ▾" }
                    implicitHeight: 22
                    ayuda: "Con qué sonidos suena el patrón"
                    Timer { interval: 1000; repeat: true; triggeredOnStart: true; running: parent.visible; onTriggered: parent.lista = JSON.parse(Patron.kits()) }
                    onClicked: { lista = JSON.parse(Patron.kits()); menuKit.popup() }
                    Menu {
                        id: menuKit
                        Instantiator {
                            model: parent.parent.lista
                            delegate: MenuItem {
                                required property var modelData
                                text: (modelData.actual ? "● " : "") + modelData.nombre + (modelData.instalada ? "" : "  (descargar " + modelData.tamano + ")")
                                onTriggered: Patron.ponerKit(modelData.id)
                            }
                            onObjectAdded: (i, o) => menuKit.insertItem(i, o)
                            onObjectRemoved: (i, o) => menuKit.removeItem(o)
                        }
                    }
                }
                Boton { text: "Batería"; encendido: Patron.bateria; implicitHeight: 22; onClicked: Patron.ponerBateria(true) }
                Boton { text: "Notas"; encendido: !Patron.bateria; implicitHeight: 22; onClicked: Patron.ponerBateria(false) }
                SpinBox { visible: !Patron.bateria; from: 0; to: 111; value: Patron.base; onValueModified: Patron.ponerBase(value); implicitWidth: 112; implicitHeight: 22; font.pixelSize: Tema.letraChica }
                Item { implicitWidth: 6 }
                Repeater {
                    model: [8, 16, 32, 64]
                    Boton { required property int modelData; text: "" + modelData; implicitHeight: 22; implicitWidth: 30; encendido: Patron.pasos === modelData; ayuda: modelData + " pasos"; onClicked: Patron.ajustes(modelData, Patron.figura, Patron.swing, Patron.gate) }
                }
                ComboBox {
                    model: ["1/4", "1/8", "1/16", "1/32", "1/64", "1/8 T", "1/16 T", "1/16 ·"]
                    currentIndex: Patron.figura
                    onActivated: (i) => Patron.ajustes(Patron.pasos, i, Patron.swing, Patron.gate)
                    implicitWidth: 78; implicitHeight: 22
                    font.pixelSize: Tema.letraChica
                }
                Text { text: "Swing " + Math.round(Patron.swing * 100) + "%"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                Slider { from: 0; to: 0.75; value: Patron.swing; onMoved: Patron.ajustes(Patron.pasos, Patron.figura, value, Patron.gate); implicitWidth: 70 }
                Text { text: "Largo " + Math.round(Patron.gate * 100) + "%"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                Slider { from: 0.05; to: 1; value: Patron.gate; onMoved: Patron.ajustes(Patron.pasos, Patron.figura, Patron.swing, value); implicitWidth: 70 }
                Boton { text: "Repetir"; implicitHeight: 22; ayuda: "Copia el patrón hasta el final de la región"; onClicked: Patron.repetir() }
                Boton { text: "Limpiar"; implicitHeight: 22; ayuda: "Borra todo el patrón"; onClicked: Patron.limpiar(-1) }
            }
        }
        Flickable {
            id: hoja
            // Sin patrón se esconde pero sigue ocupando su lugar (la barra queda arriba).
            opacity: Patron.hay ? 1 : 0
            enabled: Patron.hay
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentHeight: cuerpo.height + 8
            contentWidth: Math.max(width, vista.nombres + Patron.pasos * anchoPaso + 12)
            clip: true
            ScrollBar.vertical: ScrollBar { background: Rectangle { color: Tema.panel } }
            ScrollBar.horizontal: ScrollBar { background: Rectangle { color: Tema.panel } }
            readonly property real anchoPaso: Math.max(18, Math.min(34, (width - vista.nombres - 12) / Math.max(1, Patron.pasos)))
            Column {
                id: cuerpo
                y: 4
                spacing: 0
                // Números de paso, con los tiempos marcados.
                Row {
                    height: 18
                    Item { width: vista.nombres; height: 1 }
                    Repeater {
                        model: Patron.pasos
                        Item {
                            required property int index
                            width: hoja.anchoPaso; height: 18
                            readonly property bool tiempo: index % vista.porTiempo === 0
                            Rectangle {
                                anchors.fill: parent; anchors.margins: 1
                                radius: 2
                                color: Patron.sonando === index ? Tema.acento : "transparent"
                            }
                            Text {
                                anchors.centerIn: parent
                                text: index + 1
                                color: Patron.sonando === index ? "#141414" : (parent.tiempo ? Tema.texto : Tema.textoApagado)
                                font.family: Tema.fuente
                                font.pixelSize: 10
                                font.weight: parent.tiempo ? Font.Medium : Font.Normal
                            }
                        }
                    }
                }
                // Carriles.
                Repeater {
                    model: vista.carriles
                    Row {
                        id: fila
                        required property var modelData
                        required property int index
                        height: vista.altoCarril
                        // Nombre (suena al tocarlo) y su menú.
                        Rectangle {
                            width: vista.nombres - 4; height: vista.altoCarril - 2
                            radius: 2
                            color: Patron.carril === fila.index ? Tema.control : (zonaNombre.containsMouse ? "#202020" : "transparent")
                            Rectangle { visible: Patron.carril === fila.index; width: 3; height: parent.height; color: Tema.acento; radius: 1 }
                            Text {
                                x: 8; width: parent.width - 34; anchors.verticalCenter: parent.verticalCenter
                                text: fila.modelData.sonido ? fila.modelData.sonido : fila.modelData.nombre
                                color: fila.modelData.sonido ? Tema.acento : Tema.texto
                                font.family: Tema.fuente; font.pixelSize: Tema.letraChica; elide: Text.ElideRight
                            }
                            MouseArea { id: zonaNombre; anchors.fill: parent; hoverEnabled: true; onClicked: Patron.tocar(fila.index) }
                            ToolTip.visible: zonaNombre.containsMouse && fila.modelData.sonido.length > 0
                            ToolTip.delay: 600
                            ToolTip.text: fila.modelData.nombre + ": " + fila.modelData.sonido
                            // Soltar un sonido del navegador: ese carril suena con él.
                            DropArea {
                                anchors.fill: parent
                                keys: ["quantum", "text/uri-list"]
                                onDropped: (d) => {
                                    const r = d.hasUrls ? d.urls[0].toString() : (d.source && d.source.dato ? d.source.dato : "")
                                    // Solo archivos (no efectos ni instrumentos del navegador).
                                    if (Patron.bateria && (r.startsWith("/") || r.startsWith("file:"))) Patron.ponerSonido(fila.index, r)
                                }
                                Rectangle { anchors.fill: parent; visible: parent.containsDrag; color: "transparent"; border.color: Tema.acento; radius: 2 }
                            }
                            Boton {
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                implicitWidth: 22; implicitHeight: 16
                                text: "⋯"
                                ayuda: "Llenar, al azar, correr, limpiar o cambiar el sonido"
                                onClicked: menuCarril.popup()
                                Menu {
                                    id: menuCarril
                                    MenuItem { text: "Cada paso"; onTriggered: Patron.llenar(fila.index, 1) }
                                    MenuItem { text: "Cada 2 pasos"; onTriggered: Patron.llenar(fila.index, 2) }
                                    MenuItem { text: "Cada 4 pasos"; onTriggered: Patron.llenar(fila.index, 4) }
                                    MenuItem { text: "Cada 8 pasos"; onTriggered: Patron.llenar(fila.index, 8) }
                                    MenuSeparator {}
                                    MenuItem { text: "Al azar"; onTriggered: Patron.azar(fila.index) }
                                    MenuItem { text: "Correr a la izquierda"; onTriggered: Patron.correr(fila.index, -1) }
                                    MenuItem { text: "Correr a la derecha"; onTriggered: Patron.correr(fila.index, 1) }
                                    MenuSeparator {}
                                    MenuItem { text: "Limpiar el carril"; onTriggered: Patron.limpiar(fila.index) }
                                    MenuSeparator { visible: Patron.bateria }
                                    MenuItem { visible: Patron.bateria; height: visible ? implicitHeight : 0; text: "Elegir un sonido propio…"; onTriggered: { vista.carrilSonido = fila.index; elegirSonido.open() } }
                                    MenuItem { visible: Patron.bateria && fila.modelData.sonido.length > 0; height: visible ? implicitHeight : 0; text: "Volver al sonido de QUANTUM"; onTriggered: Patron.sonidoQuantum(fila.index) }
                                }
                            }
                        }
                        Item { width: 4; height: 1 }
                        // Pasos.
                        Repeater {
                            model: Patron.pasos
                            Rectangle {
                                required property int index
                                readonly property var celda: vista.celdas[fila.modelData.tecla + ":" + index]
                                readonly property bool grupo: Math.floor(index / vista.porTiempo) % 2 === 0
                                width: hoja.anchoPaso - 2; height: vista.altoCarril - 2
                                radius: 3
                                color: celda ? Qt.rgba(Tema.acento.r, Tema.acento.g, Tema.acento.b, 0.28)
                                             : (Patron.sonando === index ? "#353535" : (grupo ? "#262626" : "#1E1E1E"))
                                border.color: celda ? Tema.acento : (Patron.sonando === index ? "#555" : "transparent")
                                border.width: 1
                                // La fuerza: una barra que llena la celda desde abajo (más tenue si
                                // tiene probabilidad).
                                Rectangle {
                                    visible: parent.celda !== undefined
                                    x: 1; width: parent.width - 2
                                    height: parent.celda ? Math.max(2, (parent.height - 2) * parent.celda[1] / 127) : 0
                                    y: parent.height - 1 - height
                                    radius: 2
                                    color: Tema.acento
                                    opacity: parent.celda && parent.celda[2] < 100 ? 0.3 + 0.7 * parent.celda[2] / 100 : 1
                                }
                                Text {
                                    visible: parent.celda !== undefined && parent.celda[3] > 0
                                    anchors.top: parent.top; anchors.left: parent.left; anchors.leftMargin: 2
                                    text: parent.celda ? vista.marcaCondicion(parent.celda[3]) : ""
                                    color: Tema.texto; font.family: Tema.fuente; font.pixelSize: 8
                                }
                                Row {
                                    visible: parent.celda !== undefined && parent.celda[0] > 1
                                    anchors.centerIn: parent
                                    spacing: 2
                                    Repeater { model: parent.parent.celda ? parent.parent.celda[0] : 0; Rectangle { width: 3; height: 3; radius: 1.5; color: "#141414" } }
                                }
                            }
                        }
                    }
                }
                // La fuerza, la probabilidad o la condición de cada paso del carril elegido.
                Item {
                    width: vista.nombres + Patron.pasos * hoja.anchoPaso
                    height: 56
                    Column {
                        x: 6; y: 6
                        spacing: 1
                        Repeater {
                            model: ["Fuerza", "Probabilidad", "Condición"]
                            Text {
                                required property string modelData
                                required property int index
                                text: modelData
                                color: vista.fila === index ? Tema.acento : Tema.textoApagado
                                font.family: Tema.fuente; font.pixelSize: Tema.letraMini
                                MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: vista.fila = parent.index }
                            }
                        }
                        Text { text: vista.carriles[Patron.carril] ? vista.carriles[Patron.carril].nombre : ""; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; width: vista.nombres - 10; elide: Text.ElideRight }
                    }
                    Rectangle { x: vista.nombres; y: 6; width: Patron.pasos * hoja.anchoPaso; height: 50; color: "#161616"; radius: 2 }
                    Repeater {
                        model: Patron.pasos
                        Item {
                            id: barra
                            required property int index
                            readonly property var celda: vista.carriles[Patron.carril] ? vista.celdas[vista.carriles[Patron.carril].tecla + ":" + index] : undefined
                            visible: celda !== undefined
                            x: vista.nombres + index * hoja.anchoPaso
                            y: 6; width: hoja.anchoPaso; height: 50
                            Rectangle {
                                visible: vista.fila < 2
                                x: parent.width / 2 - 3; width: 6
                                height: barra.celda ? 46 * (vista.fila === 0 ? barra.celda[1] / 127 : barra.celda[2] / 100) : 0
                                y: 48 - height
                                radius: 2
                                color: Tema.acento
                            }
                            Text {
                                visible: vista.fila === 2
                                anchors.centerIn: parent
                                text: barra.celda ? (barra.celda[3] > 0 ? vista.marcaCondicion(barra.celda[3]) : "·") : ""
                                color: barra.celda && barra.celda[3] > 0 ? Tema.acento : Tema.textoApagado
                                font.family: Tema.fuente; font.pixelSize: Tema.letraMini
                            }
                        }
                    }
                    Menu {
                        id: menuCondicion
                        property int paso: 0
                        Repeater {
                            model: vista.condiciones
                            MenuItem {
                                required property var modelData
                                required property int index
                                text: modelData.nombre
                                onTriggered: Patron.condicion(menuCondicion.paso, index)
                            }
                        }
                    }
                    MouseArea {
                        x: vista.nombres; y: 6; width: Patron.pasos * hoja.anchoPaso; height: 50
                        function poner(m) {
                            const paso = Math.floor(m.x / hoja.anchoPaso)
                            const f = Math.max(0, Math.min(1, (50 - m.y) / 46))
                            if (vista.fila === 0) Patron.velocidad(paso, Math.round(f * 127))
                            else if (vista.fila === 1) Patron.probabilidad(paso, Math.round(f * 100))
                        }
                        onPressed: (m) => {
                            if (vista.fila === 2) {
                                menuCondicion.paso = Math.floor(m.x / hoja.anchoPaso)
                                menuCondicion.popup()
                                return
                            }
                            poner(m)
                        }
                        onPositionChanged: (m) => { if (vista.fila < 2) poner(m) }
                    }
                }
            }
            // El mouse sobre los pasos.
            MouseArea {
                x: vista.nombres; y: cuerpo.y + 18
                width: Patron.pasos * hoja.anchoPaso
                height: vista.carriles.length * vista.altoCarril
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                property bool prender: true
                property bool fuerza: false
                property int c0: 0
                property int s0: 0
                property real y0: 0
                property int v0: 100
                function celda(m) { return [Math.floor(m.y / vista.altoCarril), Math.floor(m.x / hoja.anchoPaso)] }
                onPressed: (m) => {
                    const [c, s] = celda(m)
                    if (m.button === Qt.RightButton) { Patron.redoble(c, s); return }
                    const t = vista.carriles[c] ? vista.carriles[c].tecla : -1
                    const actual = vista.celdas[t + ":" + s]
                    // Mayús sobre una celda prendida: arrastrar cambia su fuerza.
                    fuerza = (m.modifiers & Qt.ShiftModifier) && actual !== undefined
                    if (fuerza) { c0 = c; s0 = s; y0 = m.y; v0 = actual[1]; return }
                    prender = actual === undefined
                    Patron.poner(c, s, prender)
                }
                onPositionChanged: (m) => {
                    if (!(pressedButtons & Qt.LeftButton)) return
                    if (fuerza) { Patron.velocidadCelda(c0, s0, Math.max(1, Math.min(127, v0 + Math.round((y0 - m.y) * 1.5)))); return }
                    const [c, s] = celda(m)
                    if (c >= 0 && c < vista.carriles.length && s >= 0 && s < Patron.pasos) Patron.poner(c, s, prender)
                }
            }
        }
    }
}
