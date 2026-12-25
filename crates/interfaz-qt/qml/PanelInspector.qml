// El inspector de la pista elegida (panel de la izquierda, se muestra u oculta con I): nombre,
// volumen y paneo con perillas, botones, entrada, polaridad, retardo, transponer, salida y envíos.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    id: panel
    readonly property var midiJs: Inspector.midi.length > 2 ? JSON.parse(Inspector.midi) : null
    color: Tema.panel
    implicitWidth: 210

    signal cerrar()
    FrameAnimation { running: panel.visible; onTriggered: Inspector.actualizar() }

    Rectangle {
        id: cabeza
        width: parent.width; height: 24
        color: Tema.barra
        z: 2
        Text { x: 10; anchors.verticalCenter: parent.verticalCenter; text: "INSPECTOR"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8 }
        Row {
            anchors.right: parent.right; anchors.rightMargin: 2; anchors.verticalCenter: parent.verticalCenter
            AbstractButton {
                    implicitWidth: 22; implicitHeight: 20
                    hoverEnabled: true
                    ToolTip.visible: hovered
                    ToolTip.delay: 600
                    ToolTip.text: "Cerrar este panel"
                    background: Rectangle { radius: Tema.radio; color: parent.hovered ? Tema.controlHover : "transparent" }
                    contentItem: Icono { nombre: "cerrar"; color: Tema.textoSuave; width: 10; height: 10 }
                    onClicked: panel.cerrar()
                }
        }
    }

    component Seccion: Rectangle {
        property alias texto: t.text
        Layout.fillWidth: true
        implicitHeight: 20
        color: "#161616"
        Text { id: t; anchors.verticalCenter: parent.verticalCenter; x: 10; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8 }
    }
    component Fila: RowLayout {
        property alias etiqueta: e.text
        Layout.fillWidth: true
        Layout.leftMargin: 10
        Layout.rightMargin: 10
        spacing: 6
        Text { id: e; Layout.preferredWidth: 70; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; elide: Text.ElideRight }
    }

    Text {
        visible: !Inspector.hay
        anchors.centerIn: parent
        text: "Elige una pista"
        color: Tema.textoApagado
        font.family: Tema.fuente
    }

    Flickable {
        visible: Inspector.hay
        anchors.fill: parent
        anchors.topMargin: cabeza.height
        contentHeight: col.implicitHeight + 12
        clip: true
        ScrollBar.vertical: ScrollBar {}
        ColumnLayout {
            id: col
            width: panel.width
            spacing: 8

            // Nombre y color.
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 44
                color: Qt.darker(Inspector.color, 2.6)
                Rectangle { width: 5; height: parent.height; color: Inspector.color }
                TextField {
                    id: nombre
                    x: 12; y: 4
                    width: parent.width - 20
                    text: Inspector.nombre
                    font.family: Tema.fuente
                    font.pixelSize: Tema.letra
                    font.weight: Font.Medium
                    color: Tema.texto
                    background: Rectangle { color: nombre.activeFocus ? Tema.fondo : "transparent"; radius: Tema.radio; border.color: nombre.activeFocus ? Tema.acento : "transparent" }
                    onEditingFinished: Inspector.ponerNombre(text)
                }
                Text { x: 16; y: 27; text: Inspector.tipo; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
            }

            // El color de la pista.
            Flow {
                Layout.fillWidth: true
                Layout.leftMargin: 10
                Layout.rightMargin: 10
                spacing: 3
                Repeater {
                    model: ["#F0862D", "#E5484D", "#E54D8C", "#A06CF0", "#6E7BF2", "#3E9BF5", "#2FB8C9", "#37B87A", "#7CC24A", "#D6C13A", "#B08A5B", "#8A8F99"]
                    Rectangle {
                        required property string modelData
                        required property int index
                        width: 13; height: 13; radius: 2
                        color: modelData
                        border.color: Inspector.color.toUpperCase() === modelData.toUpperCase() ? "#FFFFFF" : "transparent"
                        MouseArea { anchors.fill: parent; onClicked: Inspector.ponerColor(parent.index) }
                    }
                }
            }

            // Volumen y paneo.
            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                spacing: 18
                Perilla {
                    titulo: "VOLUMEN"
                    valor: Inspector.volumen
                    defecto: 0.82644
                    texto: {
                        const v = Inspector.volumen
                        if (v <= 0.0001) return "−∞ dB"
                        const db = Math.sqrt(v) * 66 - 60
                        if (Math.abs(db) < 0.05) return "0.0 dB"
                        return (db >= 0 ? "+" : "−") + Math.abs(db).toFixed(1) + " dB"
                    }
                    onCambiado: (v) => Inspector.ponerVolumen(v)
                }
                Perilla {
                    titulo: "PANEO"
                    bipolar: true
                    desde: -1; hasta: 1
                    valor: Inspector.pan
                    texto: Math.abs(Inspector.pan) < 0.01 ? "C" : (Inspector.pan < 0 ? "L" : "R") + Math.round(Math.abs(Inspector.pan) * 100)
                    onCambiado: (v) => Inspector.ponerPan(v)
                }
            }
            // Botones y nivel.
            RowLayout {
                Layout.alignment: Qt.AlignHCenter
                spacing: 8
                Redondo { letra: "R"; color: "#ED423D"; ayuda: "Armar para grabar"; encendido: Inspector.arm; onClicked: Inspector.alternar("arm") }
                Redondo { letra: "I"; color: "#4DA8FF"; ayuda: "Escuchar la entrada"; encendido: Inspector.monitor; onClicked: Inspector.alternar("monitor") }
                Redondo { letra: "M"; color: "#FF9E21"; ayuda: "Silenciar"; encendido: Inspector.mute; onClicked: Inspector.alternar("mute") }
                Redondo { letra: "S"; color: "#FFDB33"; ayuda: "Solo"; encendido: Inspector.solo; onClicked: Inspector.alternar("solo") }
            }
            Vumetro { nivel: Inspector.nivel; Layout.fillWidth: true; Layout.leftMargin: 10; Layout.rightMargin: 10; implicitHeight: 8 }

            Seccion { texto: "ENTRADA" }
            Fila {
                etiqueta: "Ganancia"
                Slider { id: ent; Layout.fillWidth: true; from: -24; to: 24; value: Inspector.gananciaEntrada; onMoved: Inspector.ponerEntrada(value) }
                Text { text: (Inspector.gananciaEntrada >= 0 ? "+" : "") + Inspector.gananciaEntrada.toFixed(1); color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; Layout.preferredWidth: 32 }
            }
            Fila {
                etiqueta: "Polaridad Ø"
                Switch { checked: Inspector.polaridad; onToggled: Inspector.alternar("polaridad") }
            }
            Fila {
                etiqueta: "Retardo ms"
                SpinBox {
                    from: -2000; to: 2000; stepSize: 5; editable: true
                    value: Math.round(Inspector.retardo * 10)
                    textFromValue: (v) => (v / 10).toFixed(1)
                    valueFromText: (t) => Math.round(parseFloat(t.replace(",", ".")) * 10)
                    onValueModified: Inspector.ponerRetardo(value / 10)
                    Layout.fillWidth: true
                }
            }
            Fila {
                visible: Inspector.instrumento
                etiqueta: "Transponer"
                SpinBox { from: -48; to: 48; editable: true; value: Inspector.transponer; onValueModified: Inspector.ponerTransponer(value); Layout.fillWidth: true }
            }

            // Ruteo MIDI (pistas de instrumento y pistas MIDI).
            Seccion { visible: Inspector.instrumento; texto: "MIDI" }
            Fila {
                visible: Inspector.instrumento
                etiqueta: "Canal de entrada"
                ComboBox {
                    Layout.fillWidth: true
                    font.pixelSize: Tema.letraChica
                    model: ["Todos"].concat(Array.from({ length: 16 }, (_, i) => "Canal " + (i + 1)))
                    currentIndex: panel.midiJs ? panel.midiJs.canalEntrada : 0
                    onActivated: (i) => Inspector.ponerMidi("canal-entrada", "" + i)
                }
            }
            Fila {
                visible: Inspector.instrumento
                etiqueta: "Tocar en"
                ComboBox {
                    Layout.fillWidth: true
                    font.pixelSize: Tema.letraChica
                    readonly property var destinos: panel.midiJs ? panel.midiJs.destinos : []
                    model: ["Su propio instrumento"].concat(destinos.map((d) => d.nombre))
                    currentIndex: panel.midiJs ? Math.max(0, destinos.findIndex((d) => d.k === panel.midiJs.a) + 1) : 0
                    onActivated: (i) => Inspector.ponerMidi("a", i === 0 ? "-1" : "" + destinos[i - 1].k)
                }
            }
            Fila {
                visible: Inspector.instrumento
                etiqueta: "Salida MIDI"
                ComboBox {
                    Layout.fillWidth: true
                    font.pixelSize: Tema.letraChica
                    readonly property var puertos: panel.midiJs ? panel.midiJs.puertos : []
                    model: ["Ninguna"].concat(puertos)
                    currentIndex: panel.midiJs && panel.midiJs.salida ? Math.max(0, puertos.indexOf(panel.midiJs.salida) + 1) : 0
                    onActivated: (i) => Inspector.ponerMidi("salida", i === 0 ? "" : puertos[i - 1])
                }
            }
            Fila {
                visible: Inspector.instrumento && panel.midiJs !== null && panel.midiJs.salida.length > 0
                etiqueta: "Canal de salida"
                SpinBox { from: 1; to: 16; editable: true; value: panel.midiJs ? panel.midiJs.canalSalida : 1; onValueModified: Inspector.ponerMidi("canal-salida", "" + value); Layout.fillWidth: true }
            }
            Fila {
                visible: Inspector.instrumento && panel.midiJs !== null && panel.midiJs.salida.length > 0
                etiqueta: "Corrimiento ms"
                SpinBox {
                    from: -200; to: 200; editable: true; Layout.fillWidth: true
                    value: panel.midiJs ? Math.round(panel.midiJs.retardo) : 0
                    onValueModified: Inspector.ponerMidi("retardo", "" + value)
                    ToolTip.visible: hovered
                    ToolTip.delay: 700
                    ToolTip.text: "La salida MIDI ya espera la latencia del audio para quedar a tiempo con lo que suena. Esto la corre más (positivo) o la adelanta (negativo)."
                }
            }

            // La región elegida en el arreglo (de esta pista).
            Seccion { visible: Inspector.region.length > 0; texto: "REGIÓN · " + Inspector.region.toUpperCase() }
            Fila {
                visible: Inspector.region.length > 0
                etiqueta: "Ganancia"
                Slider { Layout.fillWidth: true; from: -48; to: 12; value: Inspector.regionDb; onMoved: Inspector.ponerRegionDb(value) }
                Text { text: (Inspector.regionDb >= 0 ? "+" : "") + Inspector.regionDb.toFixed(1); color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; Layout.preferredWidth: 32 }
            }
            Fila {
                visible: Inspector.region.length > 0 && Inspector.region !== "MIDI"
                etiqueta: "Tono"
                SpinBox { id: tono; from: -24; to: 24; value: 0; editable: true; Layout.fillWidth: true }
                Boton { text: "Aplicar"; onClicked: Inspector.procesarRegion("tono", tono.value) }
            }
            Fila {
                visible: Inspector.region.length > 0 && Inspector.region !== "MIDI"
                etiqueta: "Velocidad %"
                SpinBox { id: vel; from: 25; to: 400; value: 100; editable: true; Layout.fillWidth: true }
                Boton { text: "Aplicar"; onClicked: Inspector.procesarRegion("velocidad", vel.value) }
            }
            RowLayout {
                visible: Inspector.region.length > 0 && Inspector.region !== "MIDI"
                Layout.leftMargin: 10
                spacing: 6
                Boton { text: "Normalizar −1 dB"; onClicked: Inspector.procesarRegion("normalizar", -1) }
                Boton { text: "Invertir"; onClicked: Inspector.procesarRegion("invertir", 0) }
            }

            Seccion { visible: Inspector.instrumento; texto: "EFECTOS MIDI" }
            Repeater {
                model: Inspector.instrumento && Inspector.midiFx.length > 2 ? JSON.parse(Inspector.midiFx) : []
                ColumnLayout {
                    id: mfx
                    required property var modelData
                    required property int index
                    Layout.fillWidth: true
                    Layout.leftMargin: 10
                    Layout.rightMargin: 10
                    spacing: 2
                    opacity: modelData.apagado ? 0.5 : 1
                    RowLayout {
                        Text { text: mfx.modelData.nombre; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; font.weight: Font.Medium; Layout.fillWidth: true }
                        Boton { implicitWidth: 20; implicitHeight: 20; text: mfx.modelData.apagado ? "○" : "●"; ayuda: "Encender o apagar"; onClicked: Inspector.puentearMidiFx(mfx.index) }
                        Boton { implicitWidth: 20; implicitHeight: 20; text: "↑"; enabled: mfx.index > 0; onClicked: Inspector.moverMidiFx(mfx.index, mfx.index - 1) }
                        Boton { implicitWidth: 20; implicitHeight: 20; text: "×"; ayuda: "Quitar"; onClicked: Inspector.quitarMidiFx(mfx.index) }
                    }
                    Repeater {
                        model: mfx.modelData.params
                        RowLayout {
                            required property var modelData
                            required property int index
                            visible: modelData.visible !== false
                            Text { text: modelData.nombre; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; Layout.preferredWidth: 64; elide: Text.ElideRight; ToolTip.text: modelData.nombre; ToolTip.visible: ma.containsMouse && truncated; MouseArea { id: ma; anchors.fill: parent; hoverEnabled: true } }
                            ComboBox {
                                visible: modelData.opciones.length > 0
                                Layout.fillWidth: true
                                implicitHeight: 24
                                model: modelData.opciones
                                currentIndex: Math.round(modelData.valor)
                                onActivated: (i) => Inspector.ponerParamMidiFx(mfx.index, parent.index, i)
                            }
                            Slider {
                                visible: modelData.opciones.length === 0
                                Layout.fillWidth: true
                                from: modelData.min; to: modelData.max; value: modelData.valor
                                onMoved: Inspector.ponerParamMidiFx(mfx.index, parent.index, value)
                            }
                            Text { visible: modelData.opciones.length === 0; text: Math.round(modelData.valor); color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; Layout.preferredWidth: 26 }
                        }
                    }
                }
            }
            RowLayout {
                visible: Inspector.instrumento
                Layout.leftMargin: 10
                spacing: 6
                Boton {
                    text: "+ Efecto MIDI"
                    onClicked: menuMidi.popup()
                    Menu {
                        id: menuMidi
                        width: 300
                        Instantiator {
                            model: JSON.parse(Inspector.tiposMidiFx())
                            delegate: MenuItem {
                                required property var modelData
                                text: modelData.nombre + "  ·  " + modelData.detalle
                                onTriggered: Inspector.agregarMidiFx(modelData.n)
                            }
                            onObjectAdded: (i, o) => menuMidi.insertItem(i, o)
                            onObjectRemoved: (i, o) => menuMidi.removeItem(o)
                        }
                    }
                }
                Boton { text: "Aplicar a la región"; ayuda: "Escribe el resultado como notas en la región MIDI elegida"; onClicked: Inspector.aplicarMidiFx() }
            }

            Seccion { texto: "SALIDA Y ENVÍOS" }
            Fila {
                visible: !Inspector.bus
                etiqueta: "Salida"
                ComboBox {
                    Layout.fillWidth: true
                    model: Inspector.salidas.split("\n")
                    currentIndex: Inspector.salida
                    onActivated: (i) => Inspector.ponerSalida(i)
                }
            }
            Repeater {
                model: Inspector.envios.length > 0 ? Inspector.envios.split("\n") : []
                Fila {
                    required property string modelData
                    required property int index
                    readonly property var partes: modelData.split("\t")
                    etiqueta: "→ " + partes[0]
                    Slider { Layout.fillWidth: true; from: -60; to: 6; value: parseFloat(parent.partes[1]); onMoved: Inspector.ponerEnvio(parent.index, value) }
                    Boton { text: "×"; implicitWidth: 22; implicitHeight: 22; ayuda: "Quitar el envío"; onClicked: Inspector.quitarEnvio(parent.index) }
                }
            }
            RowLayout {
                visible: !Inspector.bus
                Layout.leftMargin: 10
                spacing: 6
                Boton {
                    text: "+ Envío"
                    enabled: Inspector.buses.length > 0
                    onClicked: menuBuses.popup()
                    Menu {
                        id: menuBuses
                        Repeater {
                            model: Inspector.buses.length > 0 ? Inspector.buses.split("\n") : []
                            MenuItem {
                                required property string modelData
                                text: modelData.split("\t")[1]
                                onTriggered: Inspector.agregarEnvio(parseInt(modelData.split("\t")[0]))
                            }
                        }
                    }
                }
                Boton { text: "+ Bus nuevo"; ayuda: "Crea un bus y le envía esta pista"; onClicked: Inspector.nuevoBus() }
            }
            Item { implicitHeight: 6 }
        }
    }
    Marco {}
}
