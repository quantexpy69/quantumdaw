// Los dispositivos de la pista elegida (pestaña del panel de abajo): primero el instrumento (en
// las pistas de instrumento), después la cadena de efectos en orden, cada uno en su tarjeta con
// una franja de su color (nombre vertical y botones) y sus parámetros como perillas. «Master»
// muestra la cadena del Master.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    id: vista
    color: Tema.fondo
    readonly property var cadena: Dispositivos.datos.length > 0 ? JSON.parse(Dispositivos.datos) : []
    readonly property var instrumento: Dispositivos.instrumento.length > 0 ? JSON.parse(Dispositivos.instrumento) : null

    FrameAnimation { running: vista.visible; onTriggered: Dispositivos.actualizar() }

    // Ventanas flotantes de los efectos (se pueden abrir varias).
    Component { id: ventanaFx; FxFlotante {} }
    function flotante(i) {
        ventanaFx.createObject(null, { master: Dispositivos.master, indice: i })
    }

    // Una tarjeta: franja vertical (nombre, encender, ventana, mover, quitar) y las perillas.
    component Tarjeta: Rectangle {
        id: t
        property var dato
        property int indice: -1
        property bool esInstrumento: false
        readonly property var params: dato ? dato.params : []
        readonly property int columnas: Math.max(1, Math.ceil(params.length / 2))
        readonly property string grafico: dato && dato.grafico ? dato.grafico : ""
        readonly property real anchoGrafico: t.grafico === "eq" ? 360 : (t.grafico === "din" ? 190 : 0)
        width: 30 + t.anchoGrafico + (t.params.length > 0 ? t.columnas * 58 + 12 : (t.grafico.length > 0 ? 12 : 150))
        height: parent ? parent.height : 200
        radius: 4
        color: "#1E1E20"
        border.color: Tema.marcoClaro
        opacity: dato && dato.apagado ? 0.55 : 1
        MouseArea { anchors.fill: parent; z: -1; onDoubleClicked: vista.flotante(t.esInstrumento ? -1 : t.indice) }
        Rectangle {
            id: franja
            width: 30; height: parent.height
            radius: 4
            color: t.esInstrumento ? Tema.acento : (t.dato ? t.dato.color : Tema.borde)
            Column {
                anchors.horizontalCenter: parent.horizontalCenter
                y: 5
                spacing: 2
                Boton {
                    visible: !t.esInstrumento
                    implicitWidth: 20; implicitHeight: 20
                    text: t.dato && t.dato.apagado ? "○" : "●"
                    ayuda: t.dato && t.dato.apagado ? "Encender" : "Apagar (puentear)"
                    onClicked: Dispositivos.puentear(t.indice)
                }
                Boton {
                    visible: t.dato !== null
                    implicitWidth: 20; implicitHeight: 20
                    text: "⧉"
                    ayuda: t.dato && t.dato.ventana ? "Abrir su ventana (clic derecho: todas las opciones en una ventana flotante)" : "Todas las opciones en una ventana flotante"
                    onClicked: {
                        if (t.dato && t.dato.ventana) { t.esInstrumento ? Dispositivos.ventanaInstrumento() : Dispositivos.ventana(t.indice); return }
                        vista.flotante(t.esInstrumento ? -1 : t.indice)
                    }
                    MouseArea { anchors.fill: parent; acceptedButtons: Qt.RightButton; onClicked: vista.flotante(t.esInstrumento ? -1 : t.indice) }
                }
                Boton {
                    visible: !t.esInstrumento && t.indice > 0
                    implicitWidth: 20; implicitHeight: 20
                    text: "‹"
                    ayuda: "Mover antes"
                    onClicked: Dispositivos.mover(t.indice, t.indice - 1)
                }
                Boton {
                    visible: !t.esInstrumento && t.indice < vista.cadena.length - 1
                    implicitWidth: 20; implicitHeight: 20
                    text: "›"
                    ayuda: "Mover después"
                    onClicked: Dispositivos.mover(t.indice, t.indice + 1)
                }
                Boton {
                    visible: !t.esInstrumento
                    implicitWidth: 20; implicitHeight: 20
                    text: "×"
                    ayuda: "Quitar de la cadena"
                    onClicked: Dispositivos.quitar(t.indice)
                }
            }
            // El nombre, vertical (de abajo hacia arriba) en la parte libre de la franja.
            Text {
                id: nombreV
                width: Math.max(20, franja.height - 122)
                height: 16
                rotation: -90
                x: 15 - width / 2
                y: franja.height - 8 - width / 2 - height / 2
                text: t.dato ? t.dato.nombre.replace(/^QUANTUM\s+/i, "").toUpperCase() : ""
                color: "#141414"
                font.family: Tema.fuente
                font.pixelSize: 11
                font.weight: Font.DemiBold
                font.letterSpacing: 0.8
                elide: Text.ElideRight
                verticalAlignment: Text.AlignVCenter
            }
        }
        // El editor gráfico (EQ o compresor), vivo mientras suena.
        EditorFx {
            Component.onDestruction: editorG.dejar()
            id: editorG
            visible: t.grafico.length > 0
            x: 36; y: 6
            width: t.anchoGrafico
            height: t.height - 12
            master: Dispositivos.master
            indice: t.indice
            fillColor: "#101012"
            FrameAnimation { running: editorG.visible && vista.visible; onTriggered: editorG.repintar() }
            MouseArea {
                anchors.fill: parent
                acceptedButtons: Qt.LeftButton | Qt.RightButton
                onPressed: (m) => editorG.presionar(m.x, m.y, m.button === Qt.RightButton)
                onPositionChanged: (m) => editorG.arrastrar(m.x, m.y)
                onReleased: editorG.soltar()
                onDoubleClicked: (m) => editorG.doble(m.x, m.y)
                onWheel: (r) => editorG.rueda(r.x, r.y, r.angleDelta.y)
            }
        }
        Text {
            visible: t.params.length === 0 && t.grafico.length === 0
            x: 42; y: 14
            width: t.width - 54
            wrapMode: Text.WordWrap
            text: t.dato ? (t.dato.formato ? t.dato.nombre + " · " + t.dato.formato : t.dato.nombre) + (t.dato.ventana ? "\nSus controles están en su ventana (⧉)." : "") : ""
            color: Tema.textoSuave
            font.family: Tema.fuente
            font.pixelSize: Tema.letraChica
        }
        Grid {
            x: 38 + (t.anchoGrafico > 0 ? t.anchoGrafico + 6 : 0); y: 8
            rows: 2
            flow: Grid.TopToBottom
            columnSpacing: 2
            rowSpacing: 2
            Repeater {
                model: t.params
                Perilla {
                    required property var modelData
                    required property int index
                    width: 56; height: 70
                    titulo: modelData.nombre.length > 11 ? modelData.nombre.substring(0, 10) + "…" : modelData.nombre
                    valor: modelData.t
                    defecto: modelData.defecto
                    texto: modelData.texto
                    onCambiado: (v) => t.esInstrumento ? Dispositivos.ponerParamInstrumento(modelData.j !== undefined ? modelData.j : index, v) : Dispositivos.ponerParam(t.indice, index, v)
                }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 8
        spacing: 6
        RowLayout {
            spacing: 6
            Text {
                text: "DISPOSITIVOS · " + (Dispositivos.titulo.length > 0 ? Dispositivos.titulo : "elige una pista") + " · " + vista.cadena.length + " en cadena"
                color: Tema.textoSuave
                font.family: Tema.fuente
                font.pixelSize: Tema.letraMini
                font.letterSpacing: 0.8
                Layout.fillWidth: true
            }
            Boton { text: "Master"; encendido: Dispositivos.master; ayuda: "Ver la cadena del Master"; onClicked: Dispositivos.verMaster(!Dispositivos.master) }
            Boton { icono: "mas"; text: "Efecto"; ayuda: "Agregar un efecto al final de la cadena"; onClicked: selector.abrir(-1) }
        }
        Flickable {
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentWidth: fila.width
            flickableDirection: Flickable.HorizontalFlick
            clip: true
            ScrollBar.horizontal: ScrollBar { background: Rectangle { color: Tema.panel } }
            Row {
                id: fila
                height: parent.height - 12
                spacing: 6
                Tarjeta { visible: vista.instrumento !== null && !Dispositivos.master; dato: vista.instrumento; esInstrumento: true }
                Repeater {
                    model: vista.cadena
                    Tarjeta {
                        required property var modelData
                        required property int index
                        dato: modelData
                        indice: index
                    }
                }
                // Agregar al final.
                Rectangle {
                    width: 120; height: parent.height
                    radius: 4
                    color: zonaMas.containsMouse ? "#202022" : "transparent"
                    border.color: "#2C2C30"
                    Column {
                        anchors.centerIn: parent
                        spacing: 6
                        Icono { nombre: "mas"; width: 22; height: 22; color: Tema.acento; anchors.horizontalCenter: parent.horizontalCenter }
                        Text { text: "Agregar efecto"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                    }
                    MouseArea { id: zonaMas; anchors.fill: parent; hoverEnabled: true; onClicked: selector.abrir(-1) }
                }
            }
        }
    }

    // El selector de efectos: buscador y lista por categoría.
    Popup {
        id: selector
        property int posicion: -1
        function abrir(pos) {
            posicion = pos
            Dispositivos.leerCatalogo()
            buscar.text = ""
            open()
            buscar.forceActiveFocus()
        }
        anchors.centerIn: parent
        width: 420; height: Math.min(460, vista.height - 20)
        padding: 10
        modal: true
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.borde }
        readonly property var todos: Dispositivos.catalogo.length > 0 ? JSON.parse(Dispositivos.catalogo) : []
        readonly property var filtrados: todos.filter((e) => buscar.text.length === 0 || (e.nombre + " " + e.categoria).toLowerCase().indexOf(buscar.text.toLowerCase()) >= 0)
        ColumnLayout {
            anchors.fill: parent
            spacing: 6
            TextField {
                id: buscar
                Layout.fillWidth: true
                placeholderText: "Buscar efecto…"
                color: Tema.texto
                background: Rectangle { color: Tema.fondo; radius: Tema.radio; border.color: buscar.activeFocus ? Tema.acento : Tema.borde }
                onAccepted: if (selector.filtrados.length > 0) { Dispositivos.agregar(selector.filtrados[0].n, selector.posicion); selector.close() }
            }
            ListView {
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                model: selector.filtrados
                section.property: "categoria"
                section.delegate: Text { text: section.toUpperCase(); color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8; topPadding: 6; bottomPadding: 2 }
                delegate: Rectangle {
                    required property var modelData
                    width: ListView.view.width
                    height: 34
                    radius: Tema.radio
                    color: zona.containsMouse ? Tema.control : "transparent"
                    Column {
                        x: 8
                        anchors.verticalCenter: parent.verticalCenter
                        Text { text: modelData.nombre; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                        Text { text: modelData.detalle; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                    }
                    MouseArea {
                        id: zona
                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: { Dispositivos.agregar(modelData.n, selector.posicion); selector.close() }
                    }
                }
            }
        }
    }
}
