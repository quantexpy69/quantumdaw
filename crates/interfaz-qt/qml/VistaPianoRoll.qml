// El piano roll (pestaña del panel de abajo): la región MIDI elegida en el arreglo.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    id: vista
    objectName: "pianoRoll"
    color: Tema.fondo
    // Las teclas 1, 2 y 3 eligen la herramienta del piano roll cuando tiene el foco.
    function ponerHerramienta(h) { roll.ponerHerramienta(h) }
    function tecla(t, mods) { return roll.tecla(t, mods) }
    function verComienzo() { roll.verComienzo() }
    focus: visible

    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        // Cabecera en una fila: herramientas · rejilla · escala · carril · edición · vista.
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 34
            color: Tema.barra
            component Chico: ComboBox {
                implicitHeight: 26
                font.pixelSize: Tema.letraChica
            }
            component Etiqueta: Text { color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 6
                anchors.rightMargin: 6
                spacing: 5
                Repeater {
                    model: [["puntero", "Puntero (1): elegir, mover y alargar. Arrastrar en un lugar vacío elige con un rectángulo"], ["lapiz", "Lápiz (2): clic crea una nota; arrastrar la alarga"], ["goma", "Goma (3): borra las notas que toca"], ["cuchilla", "Cuchilla (4): clic corta la nota en la rejilla"]]
                    Boton {
                        required property var modelData
                        required property int index
                        icono: modelData[0]
                        implicitWidth: 28
                        encendido: roll.herramienta === index
                        ayuda: modelData[1]
                        onClicked: roll.ponerHerramienta(index)
                    }
                }
                Rectangle { implicitWidth: 1; implicitHeight: 20; color: Tema.borde }
                Etiqueta { text: "Rejilla" }
                Chico {
                    model: ["1/4", "1/8", "1/16", "1/32", "1/8 T", "1/16 T", "Libre"]
                    currentIndex: roll.rejilla
                    onActivated: (i) => roll.ponerRejilla(i)
                    implicitWidth: 80
                }
                Boton {
                    text: (roll.escala.length > 0 ? roll.escala : "Vista") + " ▾"
                    encendido: roll.escala.length > 0 || roll.pliegue > 0
                    ayuda: "Escala de la canción, qué filas se ven y las notas de las otras pistas"
                    onClicked: menuEscala.open()
                    Popup {
                        id: menuEscala
                        y: parent.height + 2
                        padding: 10
                        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.marcoClaro }
                        ColumnLayout {
                            spacing: 6
                            RowLayout {
                                Chico {
                                    id: tonica
                                    implicitWidth: 80
                                    model: ["—", "Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"]
                                    currentIndex: roll.escala.length > 0 ? parseInt(roll.escalaActual().split(",")[0]) + 1 : 0
                                    onActivated: (i) => roll.ponerEscala(i - 1, tipoEscala.currentIndex)
                                }
                                Chico {
                                    id: tipoEscala
                                    implicitWidth: 170
                                    model: roll.escalas().split("\n")
                                    currentIndex: roll.escala.length > 0 ? parseInt(roll.escalaActual().split(",")[1]) : 0
                                    onActivated: (i) => { if (tonica.currentIndex > 0) roll.ponerEscala(tonica.currentIndex - 1, i) }
                                }
                            }
                            Boton { text: "Sacarla de la pista de acordes"; Layout.fillWidth: true; onClicked: roll.escalaDeAcordes() }
                            Boton { text: "Notas de las otras pistas (fantasma)"; Layout.fillWidth: true; encendido: roll.fantasma; onClicked: roll.ponerFantasma(!roll.fantasma) }
                            Etiqueta { text: "Filas que se ven" }
                            Repeater {
                                model: ["Todas", "Solo las de la escala", "Solo las que tienen notas"]
                                Boton {
                                    required property string modelData
                                    required property int index
                                    text: modelData
                                    Layout.fillWidth: true
                                    encendido: roll.pliegue === index
                                    onClicked: roll.ponerPliegue(index)
                                }
                            }
                        }
                    }
                }
                Etiqueta { text: "Carril" }
                Chico {
                    model: roll.carriles().split("\n")
                    currentIndex: roll.carril
                    onActivated: (i) => roll.ponerCarril(i)
                    implicitWidth: 140
                    ToolTip.visible: hovered
                    ToolTip.delay: 700
                    ToolTip.text: "Qué se ve y se dibuja abajo: velocidad o un control. Arrastrar dibuja, Mayús+arrastrar una línea, Ctrl+Mayús+arrastrar una curva y Alt+arrastrar borra"
                }
                SpinBox {
                    visible: roll.carril === 11
                    from: 0; to: 127; editable: true
                    value: roll.ccLibre
                    implicitWidth: 100
                    implicitHeight: 26
                    onValueModified: roll.ponerCcLibre(value)
                }
                Item { Layout.fillWidth: true }
                Boton { text: "Generar…"; ayuda: "Escribe notas nuevas: ritmo euclídeo, bajo que sigue los acordes o una progresión"; onClicked: dialogoGenerar.open() }
                Boton {
                    text: "Elegir ▾"
                    ayuda: "Elegir notas por criterio (Ctrl+A: todas)"
                    onClicked: menuElegir.popup()
                    Menu {
                        id: menuElegir
                        width: 260
                        MenuItem { text: "Todas (Ctrl+A)"; onTriggered: roll.elegirPor("todas") }
                        MenuItem { text: "Ninguna (Esc)"; onTriggered: roll.elegirPor("ninguna") }
                        MenuItem { text: "Dar vuelta la selección"; onTriggered: roll.elegirPor("invertir") }
                        MenuSeparator {}
                        MenuItem { text: "Las de la misma altura"; onTriggered: roll.elegirPor("misma-altura") }
                        MenuItem { text: "Las del mismo largo"; onTriggered: roll.elegirPor("mismo-largo") }
                        MenuItem { text: "Las que caen en los tiempos"; onTriggered: roll.elegirPor("tiempos") }
                        MenuItem { text: "Las de los contratiempos"; onTriggered: roll.elegirPor("contratiempos") }
                        MenuItem { text: "Las suaves (fuerza < 64)"; onTriggered: roll.elegirPor("suaves") }
                        MenuItem { text: "Las fuertes (fuerza ≥ 64)"; onTriggered: roll.elegirPor("fuertes") }
                        MenuItem { text: "Una de cada dos"; onTriggered: roll.elegirPor("una-de-dos") }
                        MenuItem { text: "Las silenciadas"; onTriggered: roll.elegirPor("silenciadas") }
                    }
                }
                Boton {
                    text: "Transformar ▾"
                    ayuda: "Cambia las notas elegidas (o todas si no hay ninguna elegida). Q cuantiza"
                    onClicked: menuTransformar.popup()
                    Menu {
                        id: menuTransformar
                        width: 280
                        MenuItem { text: "Cuantizar (Q)"; onTriggered: roll.cuantizar(false) }
                        MenuItem { text: "Cuantizar…"; onTriggered: dialogoCuantizar.open() }
                        MenuItem { text: "Cuantizar al 50 %"; onTriggered: roll.transformarCon("cuantizar-50") }
                        MenuItem { text: "Swing (pasos pares, 60 %)"; onTriggered: roll.transformarCon("swing") }
                        MenuItem { text: "Humanizar"; onTriggered: roll.transformarCon("humanizar") }
                        MenuItem { text: "Groove…"; onTriggered: dialogoGroove.open() }
                        MenuItem { text: "Variar…"; onTriggered: dialogoVariar.open() }
                        MenuSeparator {}
                        MenuItem { text: "Legato (hasta la siguiente)"; onTriggered: roll.transformarCon("legato") }
                        MenuItem { text: "Largo de la rejilla"; onTriggered: roll.transformarCon("largo-rejilla") }
                        MenuItem { text: "Estirar al doble"; onTriggered: roll.transformarCon("estirar") }
                        MenuItem { text: "Comprimir a la mitad"; onTriggered: roll.transformarCon("comprimir") }
                        MenuSeparator {}
                        MenuItem { text: "Un grado arriba (escala)"; onTriggered: roll.transformarCon("grado+1") }
                        MenuItem { text: "Un grado abajo (escala)"; onTriggered: roll.transformarCon("grado-1") }
                        MenuItem { text: "Llevar a la escala"; onTriggered: roll.transformarCon("a-escala") }
                        MenuItem { text: "Una octava arriba"; onTriggered: roll.transformarCon("octava+1") }
                        MenuItem { text: "Una octava abajo"; onTriggered: roll.transformarCon("octava-1") }
                        MenuSeparator {}
                        MenuItem { text: "Al revés (en el tiempo)"; onTriggered: roll.transformarCon("al-reves") }
                        MenuItem { text: "Espejo (alturas)"; onTriggered: roll.transformarCon("espejo") }
                        MenuItem { text: "Limpiar repetidas y solapadas"; onTriggered: roll.transformarCon("limpiar") }
                        MenuItem { text: "Unir notas seguidas (misma altura)"; onTriggered: roll.transformarCon("unir") }
                        MenuItem { text: "Partir en la rejilla (redoble)"; onTriggered: roll.transformarCon("partir") }
                        MenuItem { text: "Silenciar / hacer sonar (0)"; onTriggered: roll.silenciarElegidas() }
                    }
                }
                Boton { text: "Por pasos"; encendido: roll.pasos; ayuda: "Entrada por pasos: con el transporte parado, cada tecla del teclado MIDI escribe una nota del largo de la rejilla y avanza (un acorde va junto)"; onClicked: roll.porPasos(!roll.pasos) }
                Rectangle { implicitWidth: 1; implicitHeight: 20; color: Tema.borde }
                Boton { icono: "bucle"; implicitWidth: 28; encendido: roll.bucle; ayuda: "Repetir la región en bucle mientras editas"; onClicked: roll.bucleRegion() }
                Boton { text: "Seguir"; encendido: roll.seguir; ayuda: "La vista sigue al cursor mientras suena"; onClicked: roll.ponerSeguir(!roll.seguir) }
                Boton { text: "Ver todo"; ayuda: "Ajusta la vista a la región y sus notas (también: doble clic en la regla)"; onClicked: roll.verTodo() }
                Boton { text: "?"; implicitWidth: 26; ayuda: "Cómo se usa el piano roll"; onClicked: ayudaRoll.open() }
            }
        }
        PianoRoll {
        antialiasing: true
            id: roll
            Layout.fillWidth: true
            Layout.fillHeight: true
            fillColor: "#141414"
            // Sin región: crearla en la pista de instrumento elegida (o pedir una).
            Column {
                visible: !roll.hay
                anchors.centerIn: parent
                spacing: 8
                z: 5
                property string pista: ""
                Timer { interval: 300; repeat: true; running: !roll.hay && roll.visible; triggeredOnStart: true; onTriggered: parent.pista = roll.pistaInstrumento() }
                Text { anchors.horizontalCenter: parent.horizontalCenter; text: parent.pista.length > 0 ? "«" + parent.pista + "» todavía no tiene una región MIDI" : "Elige una pista de instrumento o una región MIDI"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                Boton { visible: parent.pista.length > 0; anchors.horizontalCenter: parent.horizontalCenter; text: "Crear región MIDI en el cursor"; encendido: true; implicitHeight: 28; onClicked: roll.crearRegion() }
                Text { anchors.horizontalCenter: parent.horizontalCenter; text: "También: doble clic en el espacio vacío de la pista"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
            }
        }
        // Barra de la nota elegida: se ve y se cambia lo que está elegido.
        Rectangle {
            id: barraNota
            Layout.fillWidth: true
            implicitHeight: 30
            color: Tema.barra
            visible: roll.hay
            readonly property var i: roll.info.length > 2 ? JSON.parse(roll.info) : null
            readonly property bool hayElegidas: i !== null && i.n > 0
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 8
                anchors.rightMargin: 8
                spacing: 8
                Text {
                    text: (barraNota.hayElegidas ? "" : roll.titulo + " · ") + (barraNota.i ? (barraNota.hayElegidas ? barraNota.i.n + (barraNota.i.n === 1 ? " elegida" : " elegidas") : barraNota.i.total + " notas") : "")
                    color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica
                }
                Text { visible: barraNota.hayElegidas; text: "Nota"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                SpinBox {
                    visible: barraNota.hayElegidas
                    implicitHeight: 24; implicitWidth: 118
                    font.pixelSize: Tema.letraChica
                    from: 0; to: 127; editable: false
                    value: barraNota.i && barraNota.i.nota >= 0 ? barraNota.i.nota : 60
                    textFromValue: (v) => ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"][v % 12] + (Math.floor(v / 12) - 1)
                    onValueModified: roll.ponerNotaElegida(value)
                    ToolTip.visible: hovered; ToolTip.delay: 700; ToolTip.text: "La nota más grave de lo elegido (las demás se corren igual)"
                }
                Text { visible: barraNota.hayElegidas; text: "Fuerza"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                SpinBox {
                    visible: barraNota.hayElegidas
                    implicitHeight: 24; implicitWidth: 116
                    font.pixelSize: Tema.letraChica
                    from: 1; to: 127; editable: true
                    value: barraNota.i && barraNota.i.fuerza > 0 ? barraNota.i.fuerza : 100
                    onValueModified: roll.ponerFuerzaElegida(value)
                }
                Text { visible: barraNota.hayElegidas && barraNota.i.fuerza < 0; text: "(" + (barraNota.i ? barraNota.i.fuerzaTxt : "") + ")"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                Text { visible: barraNota.hayElegidas; text: "Largo"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                ComboBox {
                    visible: barraNota.hayElegidas
                    implicitHeight: 24; implicitWidth: 128
                    font.pixelSize: Tema.letraChica
                    model: ["—"].concat(roll.largos().split("\n"))
                    currentIndex: barraNota.i ? barraNota.i.largo + 1 : 0
                    onActivated: (k) => { if (k > 0) roll.ponerLargoElegido(k - 1) }
                }
                Text { visible: barraNota.hayElegidas; text: "Prob."; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                SpinBox {
                    visible: barraNota.hayElegidas
                    implicitHeight: 24; implicitWidth: 116
                    font.pixelSize: Tema.letraChica
                    from: 0; to: 100; stepSize: 5; editable: true
                    value: barraNota.i && barraNota.i.prob >= 0 ? barraNota.i.prob : 100
                    onValueModified: roll.ponerProbElegida(value)
                    ToolTip.visible: hovered; ToolTip.delay: 700; ToolTip.text: "Probabilidad: cuántas veces de cada 100 suena la nota en cada pasada"
                }
                Text { visible: barraNota.hayElegidas; text: "±"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                SpinBox {
                    visible: barraNota.hayElegidas
                    implicitHeight: 24; implicitWidth: 104
                    font.pixelSize: Tema.letraChica
                    from: 0; to: 64; editable: true
                    value: barraNota.i && barraNota.i.azar >= 0 ? barraNota.i.azar : 0
                    onValueModified: roll.ponerAzarElegido(value)
                    ToolTip.visible: hovered; ToolTip.delay: 700; ToolTip.text: "Azar de la fuerza en cada pasada (más o menos este valor)"
                }
                Boton {
                    visible: barraNota.hayElegidas
                    text: "Silenciar"
                    implicitHeight: 24
                    encendido: barraNota.i !== null && barraNota.i.silenciadas > 0 && barraNota.i.silenciadas === barraNota.i.n
                    ayuda: "Silencia lo elegido sin borrarlo (tecla 0); otra vez, vuelve a sonar"
                    onClicked: roll.silenciarElegidas()
                }
                Text {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignRight
                    elide: Text.ElideRight
                    color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini
                    text: barraNota.hayElegidas ? "Flechas: mover · Mayús+flechas: octava o compás · Alt+arrastrar: copiar · Supr: borrar"
                        : ["Clic elige · arrastrar en vacío: rectángulo · Mayús+clic suma · clic en el teclado: todas las de esa altura · doble clic: nota nueva",
                           "Lápiz: clic crea una nota del largo de la anterior; arrastrar la alarga",
                           "Goma: clic o arrastrar borra las notas que toca",
                           "Cuchilla: clic en una nota la corta en la rejilla"][roll.herramienta]
                }
            }
        }
    }
    FrameAnimation { running: vista.visible; onTriggered: roll.actualizar(Motor.segundos) }

    // Groove: aplicar uno de QUANTUM o el sacado de otra región.
    Popup {
        id: dialogoGroove
        anchors.centerIn: parent
        modal: true
        padding: 14
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.marcoClaro }
        property var nombres: []
        onOpened: nombres = roll.grooves().split("\n")
        ColumnLayout {
            spacing: 8
            Text { text: "Groove"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium }
            Text { text: "La sensación de tiempo y de fuerza de cada paso del compás. Se aplica a lo elegido (o a todas)."; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.preferredWidth: 360 }
            ComboBox { id: grooveElegido; Layout.fillWidth: true; model: dialogoGroove.nombres; currentIndex: Math.max(0, dialogoGroove.nombres.length - 1) }
            RowLayout {
                Text { text: "Cantidad"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                Slider { id: grooveCant; from: 0; to: 100; value: 100; stepSize: 5; Layout.fillWidth: true }
                Text { text: Math.round(grooveCant.value) + " %"; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
            }
            RowLayout {
                Boton { text: "Sacar el groove de esta región"; ayuda: "Guarda cómo se corren y qué fuerza tienen las notas de esta región (o las elegidas) para aplicarlo a otra"; onClicked: { roll.sacarGroove(); dialogoGroove.nombres = roll.grooves().split("\n"); grooveElegido.currentIndex = dialogoGroove.nombres.length - 1 } }
                Boton { text: "Sacarlo de un audio"; ayuda: "Toma los golpes de la región de audio elegida en el arreglo (Ctrl+clic para elegirla junto a esta) y su fuerza"; onClicked: { roll.sacarGrooveAudio(); dialogoGroove.nombres = roll.grooves().split("\n"); grooveElegido.currentIndex = dialogoGroove.nombres.length - 1 } }
                Item { Layout.fillWidth: true }
                Boton { text: "Cerrar"; onClicked: dialogoGroove.close() }
                Boton { text: "Aplicar"; encendido: true; onClicked: { roll.aplicarGroove(grooveElegido.currentIndex, grooveCant.value); dialogoGroove.close() } }
            }
        }
    }

    // Variar: cambia al azar (con semilla) un % de tonos, tiempos y fuerzas, o quita notas.
    Popup {
        id: dialogoVariar
        anchors.centerIn: parent
        modal: true
        padding: 14
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.marcoClaro }
        property int semilla: 1
        // Si ya hizo una variación desde que se abrió («Otra» la deshace antes de probar otra).
        property bool hecha: false
        onOpened: hecha = false
        component Porcentaje: RowLayout {
            property alias valor: s.value
            property string nombre
            spacing: 8
            Text { text: parent.nombre; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; Layout.preferredWidth: 90 }
            Slider { id: s; from: 0; to: 100; stepSize: 5; Layout.preferredWidth: 200 }
            Text { text: Math.round(s.value) + " %"; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; Layout.preferredWidth: 40 }
        }
        function variar() {
            roll.generar(JSON.stringify({ tipo: "variar", tono: vTono.valor, tiempo: vTiempo.valor, fuerzaVar: vFuerza.valor, quitar: vQuitar.valor, semilla: dialogoVariar.semilla }))
        }
        ColumnLayout {
            spacing: 8
            Text { text: "Variar las notas elegidas (o todas)"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium }
            Porcentaje { id: vTono; nombre: "Tonos"; valor: 20 }
            Porcentaje { id: vTiempo; nombre: "Tiempos"; valor: 0 }
            Porcentaje { id: vFuerza; nombre: "Fuerzas"; valor: 30 }
            Porcentaje { id: vQuitar; nombre: "Quitar notas"; valor: 0 }
            Text { text: "Los tonos se mueven uno o dos grados de la escala de la canción (sin escala, semitonos); los tiempos, un paso de la rejilla. Con la misma variación sale lo mismo; «Otra» deshace y prueba otra."; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.preferredWidth: 360 }
            RowLayout {
                Text { text: "Variación " + dialogoVariar.semilla; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                Item { Layout.fillWidth: true }
                Boton { text: "Cerrar"; onClicked: dialogoVariar.close() }
                Boton { text: "Otra"; ayuda: "Deshace la última variación y prueba otra"; onClicked: { if (dialogoVariar.hecha) roll.deshacer(); dialogoVariar.semilla += 1; dialogoVariar.variar(); dialogoVariar.hecha = true } }
                Boton { text: "Variar"; encendido: true; onClicked: { dialogoVariar.variar(); dialogoVariar.hecha = true } }
            }
        }
    }

    // Generadores: euclídeo, bajo, progresión y relleno.
    Popup {
        id: dialogoGenerar
        anchors.centerIn: parent
        modal: true
        padding: 14
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.marcoClaro }
        readonly property var listas: JSON.parse(roll.listasGenerar())
        property int tipo: 0
        component Campo: RowLayout {
            property alias etiqueta: et.text
            spacing: 8
            Text { id: et; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; Layout.preferredWidth: 110 }
        }
        ColumnLayout {
            spacing: 8
            Text { text: "Generar notas en la región"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium }
            RowLayout {
                spacing: 6
                Repeater {
                    model: ["Ritmo euclídeo", "Bajo de los acordes", "Progresión", "Relleno de batería"]
                    Boton { required property string modelData; required property int index; text: modelData; encendido: dialogoGenerar.tipo === index; onClicked: dialogoGenerar.tipo = index }
                }
            }
            // Euclídeo.
            Campo { visible: dialogoGenerar.tipo === 0; etiqueta: "Golpes"; SpinBox { id: gPulsos; from: 1; to: 32; value: 3; editable: true } }
            Campo { visible: dialogoGenerar.tipo === 0; etiqueta: "Pasos"; SpinBox { id: gPasos; from: 2; to: 32; value: 8; editable: true } }
            Campo { visible: dialogoGenerar.tipo === 0; etiqueta: "Rotación"; SpinBox { id: gRot; from: 0; to: 31; value: 0; editable: true } }
            Campo {
                visible: dialogoGenerar.tipo === 0; etiqueta: "Nota"
                SpinBox { id: gNota; from: 0; to: 127; value: 36; textFromValue: (v) => ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"][v % 12] + (Math.floor(v / 12) - 1) }
            }
            CheckBox { id: gAcento; visible: dialogoGenerar.tipo === 0; text: "Acentuar el primer golpe"; font.pixelSize: Tema.letraChica }
            Text { visible: dialogoGenerar.tipo === 0; text: "Un paso por cada división de la rejilla (" + ["1/4", "1/8", "1/16", "1/32", "1/8 T", "1/16 T", "libre"][roll.rejilla] + "). Ej.: 3 en 8 = tresillo cubano; 5 en 8 = cinquillo."; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.preferredWidth: 380 }
            // Bajo.
            Campo { visible: dialogoGenerar.tipo === 1; etiqueta: "Estilo"; ComboBox { id: gEstilo; implicitWidth: 220; model: dialogoGenerar.listas.bajo } }
            Text { visible: dialogoGenerar.tipo === 1; text: "Sigue los acordes de la pista de acordes que caen sobre la región."; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.preferredWidth: 380 }
            // Progresión.
            Campo { visible: dialogoGenerar.tipo === 2; etiqueta: "Progresión"; ComboBox { id: gProg; implicitWidth: 220; model: dialogoGenerar.listas.progresiones } }
            Campo { visible: dialogoGenerar.tipo === 2; etiqueta: "Ritmo"; ComboBox { id: gRitmo; implicitWidth: 220; model: dialogoGenerar.listas.ritmos } }
            Campo { visible: dialogoGenerar.tipo === 2; etiqueta: "Compases"; SpinBox { id: gCompases; from: 1; to: 32; value: 4; editable: true } }
            CheckBox { id: gAcordes; visible: dialogoGenerar.tipo === 2; checked: true; text: "Escribir también los acordes en la pista de acordes"; font.pixelSize: Tema.letraChica }
            Text { visible: dialogoGenerar.tipo === 2; text: "En la tonalidad de la escala de la canción (" + (roll.escala.length > 0 ? roll.escala : "Do, sin escala elegida") + ")."; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.preferredWidth: 380 }
            // Relleno.
            Campo { visible: dialogoGenerar.tipo === 3; etiqueta: "Estilo"; ComboBox { id: gEstiloRelleno; implicitWidth: 220; model: dialogoGenerar.listas.relleno } }
            Campo { visible: dialogoGenerar.tipo === 3; etiqueta: "Dónde"; ComboBox { id: gLargoRelleno; implicitWidth: 220; model: dialogoGenerar.listas.largosRelleno; currentIndex: 2 } }
            CheckBox { id: gPlatillo; visible: dialogoGenerar.tipo === 3; checked: true; text: "Platillo al empezar la región (adonde llega el relleno al repetirse)"; font.pixelSize: Tema.letraChica }
            CheckBox { id: gLimpiar; visible: dialogoGenerar.tipo === 3; checked: true; text: "Quitar lo que había en ese tramo"; font.pixelSize: Tema.letraChica }
            Text { visible: dialogoGenerar.tipo === 3; text: "Al final de la región, con la batería General MIDI (caja 38, tambores 50 a 41, bombo 36, crash 49)."; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.preferredWidth: 380 }
            Campo { etiqueta: "Fuerza"; SpinBox { id: gFuerza; from: 1; to: 127; value: 100; editable: true } }
            CheckBox { id: gReemplazar; visible: dialogoGenerar.tipo !== 3; text: "Reemplazar las notas que hay en la región"; font.pixelSize: Tema.letraChica }
            RowLayout {
                Item { Layout.fillWidth: true }
                Boton { text: "Cancelar"; onClicked: dialogoGenerar.close() }
                Boton {
                    text: "Generar"; encendido: true
                    onClicked: {
                        const t = ["euclideo", "bajo", "progresion", "relleno"][dialogoGenerar.tipo]
                        roll.generar(JSON.stringify({ tipo: t, pulsos: gPulsos.value, pasos: gPasos.value, rotacion: gRot.value, nota: gNota.value, acento: gAcento.checked, estilo: gEstilo.currentIndex, cual: gProg.currentIndex, ritmo: gRitmo.currentIndex, compases: gCompases.value, acordes: gAcordes.checked, fuerza: gFuerza.value, reemplazar: gReemplazar.checked && dialogoGenerar.tipo !== 3, estiloRelleno: gEstiloRelleno.currentIndex, largoRelleno: gLargoRelleno.currentIndex, platillo: gPlatillo.checked, limpiar: gLimpiar.checked }))
                        dialogoGenerar.close()
                    }
                }
            }
        }
    }

    // Cómo se usa el piano roll.
    Popup {
        id: ayudaRoll
        anchors.centerIn: parent
        modal: true
        padding: 14
        width: Math.min(560, vista.width - 40)
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.marcoClaro }
        ColumnLayout {
            width: parent.width
            spacing: 4
            Text { text: "Piano roll"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium }
            Repeater {
                model: [
                    ["Elegir", "clic · Mayús o Ctrl+clic suma · arrastrar en vacío: rectángulo · clic en el teclado: todas las de esa altura · Ctrl+A: todas"],
                    ["Crear", "lápiz (2) y clic · o doble clic en vacío con el puntero · con una escala elegida, las notas nuevas caen en la escala"],
                    ["Más opciones", "clic derecho en una nota o en un lugar vacío"],
                    ["Borrar", "goma (3) · doble clic en una nota · Supr"],
                    ["Cortar y unir", "cuchilla (4) corta en la rejilla · Transformar → Unir notas seguidas o Partir en la rejilla"],
                    ["Elegir por criterio", "Elegir ▾: misma altura, mismo largo, tiempos, contratiempos, suaves, fuertes, una de cada dos, dar vuelta"],
                    ["Silenciar", "tecla 0 o «Silenciar» en la barra: la nota queda gris y no suena"],
                    ["Probabilidad", "«Prob. %» en la barra o el carril «Probabilidad»: la nota suena ese % de las veces"],
                    ["Mover y alargar", "arrastrar la nota o sus bordes · flechas · Mayús+flechas: octava o compás"],
                    ["Copiar", "Alt+arrastrar · Ctrl+C y Ctrl+V · Ctrl+D duplica"],
                    ["Cuantizar", "Q · Mayús+Q también los finales · Transformar → Cuantizar…"],
                    ["Generar", "Generar…: ritmo euclídeo (golpes en pasos), bajo que sigue la pista de acordes, una progresión de acordes o un relleno de batería al final"],
                    ["Variar", "Transformar → Variar…: cambia al azar un % de tonos, tiempos o fuerzas, o quita notas · «Otra» prueba otra variación"],
                    ["Bucle y fantasma", "ícono de bucle: repite la región · Vista ▾ → notas de las otras pistas en gris"],
                    ["Vista", "rueda: subir y bajar · Mayús+rueda: de lado · Ctrl+rueda: zoom · Alt+rueda: alto de filas · doble clic en la regla: ver todo"],
                    ["Carril de abajo", "velocidad o controles · arrastrar dibuja · Mayús: línea · Ctrl+Mayús: curva · Alt: borra"],
                    ["Teclado MIDI", "«Por pasos»: con la canción parada, cada tecla escribe una nota y avanza"]
                ]
                RowLayout {
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 10
                    Text { text: modelData[0]; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; Layout.preferredWidth: 110; Layout.alignment: Qt.AlignTop }
                    Text { text: modelData[1]; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; wrapMode: Text.WordWrap; Layout.fillWidth: true }
                }
            }
            Boton { text: "Cerrar"; Layout.alignment: Qt.AlignRight; onClicked: ayudaRoll.close() }
        }
    }

    // Clic derecho en una nota: lo que se puede hacer con las elegidas.
    component Fila: MenuItem {
        id: fila
        property string tecla: ""
        contentItem: RowLayout {
            Text { text: fila.text; color: fila.enabled ? Tema.texto : Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; Layout.fillWidth: true }
            Text { text: fila.tecla; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
        }
        implicitHeight: 28
    }
    Menu {
        id: menuNota
        width: 250
        delegate: Fila {}
        readonly property int n: barraNota.i !== null ? barraNota.i.n : 0
        Fila { text: menuNota.n > 1 ? "Borrar las " + menuNota.n + " notas" : "Borrar la nota"; tecla: "Supr"; onTriggered: roll.tecla("Delete", 0) }
        Fila { text: "Cortar"; tecla: "Ctrl+X"; onTriggered: roll.tecla("X", Qt.ControlModifier) }
        Fila { text: "Copiar"; tecla: "Ctrl+C"; onTriggered: roll.tecla("C", Qt.ControlModifier) }
        Fila { text: "Duplicar a continuación"; tecla: "Ctrl+D"; onTriggered: roll.tecla("D", Qt.ControlModifier) }
        Fila { text: "Partir en dos aquí"; onTriggered: roll.accionMenu("cortar") }
        Fila { text: barraNota.i !== null && menuNota.n > 0 && barraNota.i.silenciadas === menuNota.n ? "Hacer sonar" : "Silenciar"; tecla: "0"; onTriggered: roll.silenciarElegidas() }
        MenuSeparator {}
        Menu {
            title: "Altura"
            width: 240
            Fila { text: "Un semitono arriba"; tecla: "↑"; onTriggered: roll.tecla("Up", 0) }
            Fila { text: "Un semitono abajo"; tecla: "↓"; onTriggered: roll.tecla("Down", 0) }
            Fila { text: "Una octava arriba"; tecla: "Mayús+↑"; onTriggered: roll.tecla("Up", Qt.ShiftModifier) }
            Fila { text: "Una octava abajo"; tecla: "Mayús+↓"; onTriggered: roll.tecla("Down", Qt.ShiftModifier) }
            Fila { text: "Un grado arriba (escala)"; onTriggered: roll.transformarCon("grado+1") }
            Fila { text: "Un grado abajo (escala)"; onTriggered: roll.transformarCon("grado-1") }
            Fila { text: "Llevar a la escala"; onTriggered: roll.transformarCon("a-escala") }
        }
        Menu {
            title: "Fuerza"
            width: 200
            Fila { text: "Más fuerte (+10)"; onTriggered: roll.accionMenu("fuerza:10") }
            Fila { text: "Más suave (−10)"; onTriggered: roll.accionMenu("fuerza:-10") }
            MenuSeparator {}
            Fila { text: "Suave"; tecla: "45"; onTriggered: roll.ponerFuerzaElegida(45) }
            Fila { text: "Media"; tecla: "80"; onTriggered: roll.ponerFuerzaElegida(80) }
            Fila { text: "Fuerte"; tecla: "110"; onTriggered: roll.ponerFuerzaElegida(110) }
            Fila { text: "Máxima"; tecla: "127"; onTriggered: roll.ponerFuerzaElegida(127) }
        }
        Menu {
            id: menuLargo
            title: "Largo"
            width: 220
            Fila { text: "Hasta la nota siguiente (legato)"; onTriggered: roll.transformarCon("legato") }
            Fila { text: "El de la rejilla"; onTriggered: roll.transformarCon("largo-rejilla") }
            MenuSeparator {}
            Instantiator {
                model: roll.largos().split("\n")
                delegate: Fila {
                    required property string modelData
                    required property int index
                    text: modelData
                    onTriggered: roll.ponerLargoElegido(index)
                }
                onObjectAdded: (i, o) => menuLargo.insertItem(3 + i, o)
                onObjectRemoved: (i, o) => menuLargo.removeItem(o)
            }
        }
        Menu {
            title: "Probabilidad"
            width: 200
            Fila { text: "Suena siempre"; tecla: "100 %"; onTriggered: roll.ponerProbElegida(100) }
            Fila { text: "Casi siempre"; tecla: "75 %"; onTriggered: roll.ponerProbElegida(75) }
            Fila { text: "La mitad de las veces"; tecla: "50 %"; onTriggered: roll.ponerProbElegida(50) }
            Fila { text: "Pocas veces"; tecla: "25 %"; onTriggered: roll.ponerProbElegida(25) }
        }
        Menu {
            title: "Tiempo"
            width: 250
            Fila { text: "Cuantizar"; tecla: "Q"; onTriggered: roll.cuantizar(false) }
            Fila { text: "Cuantizar…"; onTriggered: dialogoCuantizar.open() }
            Fila { text: "Humanizar"; onTriggered: roll.transformarCon("humanizar") }
            Fila { text: "Partir en la rejilla (redoble)"; onTriggered: roll.transformarCon("partir") }
            Fila { text: "Unir las seguidas (misma altura)"; onTriggered: roll.transformarCon("unir") }
        }
        MenuSeparator {}
        Menu {
            title: "Elegir también"
            width: 230
            Fila { text: "Las de la misma altura"; onTriggered: roll.elegirPor("misma-altura") }
            Fila { text: "Las del mismo largo"; onTriggered: roll.elegirPor("mismo-largo") }
            Fila { text: "Todas"; tecla: "Ctrl+A"; onTriggered: roll.elegirPor("todas") }
            Fila { text: "Las otras (dar vuelta)"; onTriggered: roll.elegirPor("invertir") }
        }
    }
    // Clic derecho fuera de las notas.
    Menu {
        id: menuVacio
        property bool enNotas: true
        property int copiadas: 0
        width: 240
        onAboutToShow: copiadas = roll.notasCopiadas()
        Fila { text: "Crear una nota aquí"; tecla: "doble clic"; enabled: menuVacio.enNotas; onTriggered: roll.accionMenu("crear") }
        Fila { text: menuVacio.copiadas > 1 ? "Pegar aquí (" + menuVacio.copiadas + " notas)" : "Pegar aquí"; enabled: menuVacio.enNotas && menuVacio.copiadas > 0; onTriggered: roll.accionMenu("pegar") }
        Fila { text: "Llevar el cursor aquí"; enabled: menuVacio.enNotas; onTriggered: roll.accionMenu("cursor") }
        MenuSeparator {}
        Fila { text: "Elegir todas"; tecla: "Ctrl+A"; onTriggered: roll.elegirPor("todas") }
        Fila { text: "Borrar las elegidas"; tecla: "Supr"; enabled: barraNota.hayElegidas; onTriggered: roll.tecla("Delete", 0) }
        MenuSeparator {}
        Fila { text: "Repetir la región en bucle"; onTriggered: roll.bucleRegion() }
        Fila { text: "Ver todo"; onTriggered: roll.verTodo() }
    }

    // Cuantizar con fuerza, ventana y swing.
    Popup {
        id: dialogoCuantizar
        anchors.centerIn: parent
        modal: true
        padding: 14
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.marcoClaro }
        component Deslizador: RowLayout {
            property alias valor: s.value
            property alias desde: s.from
            property alias hasta: s.to
            property string nombre
            property string unidad: " %"
            spacing: 8
            Text { text: parent.nombre; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; Layout.preferredWidth: 70 }
            Slider { id: s; stepSize: 1; Layout.preferredWidth: 200 }
            Text { text: Math.round(s.value) + parent.unidad; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; Layout.preferredWidth: 40 }
        }
        ColumnLayout {
            spacing: 8
            Text { text: "Cuantizar a la rejilla (" + ["1/4", "1/8", "1/16", "1/32", "1/8 T", "1/16 T", "libre"][roll.rejilla] + ")"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium }
            Text { text: "Sobre las notas elegidas, o todas si no hay ninguna elegida."; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
            Deslizador { id: qFuerza; nombre: "Fuerza"; desde: 0; hasta: 100; valor: 100 }
            Deslizador { id: qVentana; nombre: "Ventana"; desde: 10; hasta: 100; valor: 100 }
            Deslizador { id: qSwing; nombre: "Swing"; desde: 50; hasta: 75; valor: 50 }
            CheckBox { id: qFinales; text: "También los finales"; font.pixelSize: Tema.letraChica }
            Text { text: "Ventana: solo se mueven las notas que están así de cerca de la rejilla (100 % = todas). Swing: 50 % parejo, 66 % tresillo."; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; wrapMode: Text.WordWrap; Layout.preferredWidth: 340 }
            RowLayout {
                Item { Layout.fillWidth: true }
                Boton { text: "Cancelar"; onClicked: dialogoCuantizar.close() }
                Boton { text: "Cuantizar"; encendido: true; onClicked: { roll.cuantizarCon(qFuerza.valor, qVentana.valor, qSwing.valor, qFinales.checked); dialogoCuantizar.close() } }
            }
        }
    }

    // Pruebas: las líneas «roll …» de QUANTUM_GUION («roll doble x y», «roll presionar x y mods»,
    // «roll arrastrar x y mods», «roll soltar», «roll tecla T mods», «roll captura archivo»).
    Timer {
        id: guion
        property var pasos: []
        interval: 4000
        onTriggered: {
            if (Cancion.cargando || !Cancion.abierta) { interval = 200; start(); return }
            while (pasos.length > 0) {
                const p = pasos.shift().trim().split(/\s+/).slice(1)
                const n = p.slice(1).map(Number)
                if (p[0] === "doble") roll.doble(n[0], n[1])
                else if (p[0] === "presionar") roll.presionar(n[0], n[1], n[2] || 0)
                else if (p[0] === "arrastrar") roll.arrastrar(n[0], n[1], n[2] || 0)
                else if (p[0] === "soltar") roll.soltar()
                else if (p[0] === "crear-region") roll.crearRegion()
                else if (p[0] === "pasos") roll.porPasos(n[0] === 1)
                else if (p[0] === "carril") roll.ponerCarril(n[0])
                else if (p[0] === "herramienta") roll.ponerHerramienta(n[0])
                else if (p[0] === "ver-todo") roll.verTodo()
                else if (p[0] === "elegir-todo") roll.tecla("A", 0x04000000)
                else if (p[0] === "fuerza") roll.ponerFuerzaElegida(n[0])
                else if (p[0] === "largo") roll.ponerLargoElegido(n[0])
                else if (p[0] === "prob") roll.ponerProbElegida(n[0])
                else if (p[0] === "silenciar") roll.silenciarElegidas()
                else if (p[0] === "elegir") roll.elegirPor(p[1])
                else if (p[0] === "generar") roll.generar(p.slice(1).join(" "))
                else if (p[0] === "groove") roll.aplicarGroove(n[0], n[1])
                else if (p[0] === "sacar-groove") roll.sacarGroove()
                else if (p[0] === "sacar-groove-audio") roll.sacarGrooveAudio()
                else if (p[0] === "dialogo-variar") dialogoVariar.open()
                else if (p[0] === "dialogo-generar") { dialogoGenerar.tipo = n[0]; dialogoGenerar.open() }
                else if (p[0] === "cerrar-dialogos") { dialogoVariar.close(); dialogoGenerar.close() }
                else if (p[0] === "fantasma") roll.ponerFantasma(n[0] === 1)
                else if (p[0] === "bucle") roll.bucleRegion()
                else if (p[0] === "cc") roll.ponerCcLibre(n[0])
                else if (p[0] === "escala") roll.ponerEscala(n[0], n[1])
                else if (p[0] === "plegar") roll.ponerPliegue(n[0])
                else if (p[0] === "transformar") roll.transformarCon(p[1])
                else if (p[0] === "cuantizar-con") roll.cuantizarCon(n[0], n[1], n[2], n[3] === 1)
                else if (p[0] === "dialogo-cuantizar") dialogoCuantizar.open()
                else if (p[0] === "tecla") roll.tecla(p[1], n[1] || 0)
                else if (p[0] === "esperar") { interval = n[0]; start(); return }
                else if (p[0] === "captura") { const a = p[1]; vista.grabToImage((r) => { r.saveToFile(a); console.log("captura:", a); guion.interval = 1; guion.start() }); return }
                else if (p[0] === "salir") Cancion.salir()
                console.log("roll:", p.join(" "))
            }
        }
    }
    Component.onCompleted: {
        if (Cancion.guion.length === 0) return
        const x = new XMLHttpRequest()
        x.open("GET", "file://" + Cancion.guion, false)
        x.send()
        guion.pasos = x.responseText.split("\n").filter((l) => l.trim().startsWith("roll "))
        if (guion.pasos.length > 0) guion.start()
    }
    MouseArea {
        x: roll.x; y: roll.y; width: roll.width; height: roll.height
        hoverEnabled: true
        acceptedButtons: Qt.LeftButton | Qt.RightButton
        onPressed: (m) => {
            vista.forceActiveFocus()
            if (m.button === Qt.LeftButton) { roll.presionar(m.x, m.y, m.modifiers); return }
            // Con el izquierdo apretado (arrastrando), el derecho no abre nada.
            if (m.buttons & Qt.LeftButton) return
            const q = roll.menuEn(m.x, m.y)
            // Al lado del puntero: como el menú suele subir para entrar en la pantalla, si no
            // quedaría debajo del mouse y se abriría solo uno de los submenús.
            if (q === "nota") menuNota.popup(m.x + 8, m.y)
            else if (q.length > 0) { menuVacio.enNotas = q === "vacio"; menuVacio.popup(m.x + 8, m.y) }
        }
        onPositionChanged: (m) => (pressedButtons & Qt.LeftButton) ? roll.arrastrar(m.x, m.y, m.modifiers) : roll.mirar(m.x, m.y)
        onReleased: (m) => { if (m.button === Qt.LeftButton) roll.soltar() }
        onDoubleClicked: (m) => { if (m.button === Qt.LeftButton) roll.doble(m.x, m.y) }
        onWheel: (r) => roll.rueda(r.x, r.y, r.angleDelta.x, r.angleDelta.y, r.modifiers)
        cursorShape: roll.cursor
    }
    Keys.onPressed: (ev) => {
        const nombres = { [Qt.Key_Up]: "Up", [Qt.Key_Down]: "Down", [Qt.Key_Left]: "Left", [Qt.Key_Right]: "Right", [Qt.Key_Delete]: "Delete", [Qt.Key_Backspace]: "Backspace", [Qt.Key_Escape]: "Escape" }
        const t = nombres[ev.key] || ev.text.toUpperCase() || String.fromCharCode(ev.key)
        if (roll.tecla(t, ev.modifiers)) ev.accepted = true
    }
}
