// La barra de arriba (también es la barra de la ventana: se arrastra para moverla, doble clic
// maximiza). A la izquierda el nombre y los menús; al centro el transporte (posición, ir al inicio,
// reproducir, parar, grabar, ir al final, punch, cuenta, bucle, metrónomo con sus ajustes y la
// cuenta de tiempos, tempo y compás); a la derecha la carga y el vúmetro y, separados, minimizar,
// maximizar y cerrar.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import Quantum

Rectangle {
    id: barra
    signal irAInicio()
    signal pedirAbrir()
    signal comando(string c)
    // (Se mantienen para la ventana principal.)
    property bool verInspector: false
    property bool verBiblioteca: false
    property bool verAbajo: true
    property bool verMixer: false
    signal alternar(string panel)
    function abrirMetronomo() { ajustesClic.open() }
    color: Tema.barra
    implicitHeight: 36

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.LeftButton
        onPressed: barra.Window.window.startSystemMove()
        onDoubleClicked: {
            const w = barra.Window.window
            if (w.visibility === Window.Maximized) w.showNormal(); else w.showMaximized()
        }
    }
    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Tema.marco }

    // Un menú de la barra.
    component MenuArriba: AbstractButton {
        id: mb
        default property alias items: menu.contentData
        hoverEnabled: true
        implicitHeight: 24
        implicitWidth: et.implicitWidth + 14
        onClicked: menu.popup(0, height)
        background: Rectangle { radius: Tema.radio; color: menu.visible ? Tema.control : (mb.hovered ? Tema.controlHover : "transparent") }
        contentItem: Text { id: et; text: mb.text; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter }
        Menu { id: menu; width: 250 }
    }
    component Opcion: MenuItem {
        id: op
        property string cmd: ""
        property string tecla: ""
        onTriggered: barra.comando(cmd)
        // El atajo a la derecha.
        contentItem: RowLayout {
            Text { text: op.text; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; Layout.fillWidth: true }
            Text { text: op.tecla.length > 0 ? op.tecla.trim() : (JSON.parse(Atajos.mapa)[op.cmd] || ""); color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
        }
    }

    // Izquierda: el nombre y los menús.
    RowLayout {
        id: izquierda
        anchors.left: parent.left
        anchors.leftMargin: 10
        anchors.verticalCenter: parent.verticalCenter
        spacing: 2
        Text {
            text: "QUANTUM"
            font.family: Tema.fuente
            font.pixelSize: 13
            font.weight: Font.DemiBold
            font.letterSpacing: 1.5
            color: Tema.acento
            Layout.rightMargin: 8
        }
        MenuArriba {
            text: "Archivo"
            Opcion { text: "Inicio"; cmd: "nueva"; tecla: " " }
            Menu {
                id: menuRecientes
                title: "Abrir"
                width: 340
                // Las 5 canciones más recientes y abrir otra carpeta.
                readonly property var lista: Cancion.recientes.length > 0 ? Cancion.recientes.split("\n").slice(0, 5) : []
                Instantiator {
                    model: menuRecientes.lista
                    delegate: MenuItem {
                        id: rec
                        required property string modelData
                        required property int index
                        readonly property var partes: modelData.split("\t")
                        onTriggered: barra.comando("abrir-reciente-" + (index + 1))
                        contentItem: ColumnLayout {
                            spacing: 0
                            Text { text: rec.partes[0]; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; Layout.fillWidth: true; elide: Text.ElideRight }
                            Text { text: rec.partes[1] || ""; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: 9; Layout.fillWidth: true; elide: Text.ElideMiddle }
                        }
                    }
                    onObjectAdded: (i, o) => menuRecientes.insertItem(i, o)
                    onObjectRemoved: (i, o) => menuRecientes.removeItem(o)
                }
                MenuItem { enabled: false; visible: menuRecientes.lista.length === 0; height: visible ? implicitHeight : 0; text: "Todavía no hay canciones recientes" }
                MenuSeparator {}
                Opcion { text: "Abrir carpeta…"; cmd: "abrir" }
            }
            Opcion { text: "Guardar"; cmd: "guardar" }
            Opcion { text: "Datos de la canción…"; cmd: "datos"; tecla: " " }
            MenuSeparator {}
            Opcion { text: "Importar audio o video…"; cmd: "importar" }
            Opcion { text: "Exportar…"; cmd: "exportar" }
            MenuSeparator {}
            Opcion { text: "Salir"; cmd: "salir"; tecla: " " }
        }
        MenuArriba {
            text: "Editar"
            Opcion { text: "Deshacer"; cmd: "deshacer" }
            Opcion { text: "Rehacer"; cmd: "rehacer" }
            MenuSeparator {}
            Opcion { text: "Cortar"; cmd: "cortar" }
            Opcion { text: "Copiar"; cmd: "copiar" }
            Opcion { text: "Pegar"; cmd: "pegar" }
            Opcion { text: "Duplicar"; cmd: "duplicar" }
            Opcion { text: "Borrar lo elegido"; cmd: "borrar" }
            Opcion { text: "Elegir todo"; cmd: "elegir_todo" }
            MenuSeparator {}
            Opcion { text: "Puntero"; cmd: "puntero" }
            Opcion { text: "Cuchilla"; cmd: "cuchilla" }
            Opcion { text: "Goma"; cmd: "goma" }
            Opcion { text: "Rango"; cmd: "rango" }
        }
        MenuArriba {
            text: "Ver"
            Opcion { text: "Navegador"; cmd: "navegador" }
            Opcion { text: "Inspector"; cmd: "inspector" }
            Opcion { text: "Mixer"; cmd: "mixer" }
            Opcion { text: "Panel de abajo"; cmd: "abajo" }
            Opcion { text: "Visor de video"; cmd: "visor"; tecla: " " }
            MenuSeparator {}
            Opcion { text: "Pantalla completa"; cmd: "pantalla" }
        }
        MenuArriba {
            text: "Pista"
            Opcion { text: "Agregar pistas…"; cmd: "agregar_pistas" }
            Opcion { text: "Agregar pista de audio"; cmd: "pista_audio" }
            Opcion { text: "Agregar pista de instrumento"; cmd: "pista_instrumento" }
            MenuSeparator {}
            Opcion { text: "Agrupar las elegidas"; cmd: "agrupar" }
            Opcion { text: "Desagrupar"; cmd: "desagrupar" }
            Opcion { text: "Poner en una carpeta"; cmd: "carpeta" }
        }
        MenuArriba {
            text: "Transporte"
            Opcion { text: "Reproducir / pausa"; cmd: "reproducir" }
            Opcion { text: "Parar"; cmd: "parar"; tecla: " " }
            Opcion { text: "Grabar"; cmd: "grabar" }
            MenuSeparator {}
            Opcion { text: "Ir al inicio"; cmd: "inicio" }
            Opcion { text: "Ir al final"; cmd: "final" }
            MenuSeparator {}
            Opcion { text: "Bucle"; cmd: "bucle" }
            Opcion { text: "Punch"; cmd: "punch"; tecla: " " }
            Opcion { text: "Capturar MIDI"; cmd: "capturar" }
            Opcion { text: "Metrónomo"; cmd: "metronomo" }
            Opcion { text: "Ajustes del metrónomo…"; cmd: "metronomo-ajustes"; tecla: " " }
        }
        MenuArriba {
            text: "Ventana"
            Opcion { text: "Dispositivos"; cmd: "pestana:0"; tecla: " " }
            Opcion { text: "Piano roll"; cmd: "pestana:1"; tecla: " " }
            Opcion { text: "Pasos (patrón)"; cmd: "pestana:2"; tecla: " " }
            Opcion { text: "Editor de audio"; cmd: "pestana:3"; tecla: " " }
            Opcion { text: "Mixer"; cmd: "pestana:5"; tecla: " " }
            Opcion { text: "Master"; cmd: "pestana:6"; tecla: " " }
            Opcion { text: "Teclado"; cmd: "pestana:7"; tecla: " " }
            Opcion { text: "Acordes (guitarra y piano)…"; cmd: "acordes"; tecla: " " }
        }
        MenuArriba {
            text: "Configuración"
            Opcion { text: "Audio y MIDI…"; cmd: "audio-midi" }
            Opcion { text: "Atajos de teclado…"; cmd: "atajos" }
            Opcion { text: "Metrónomo…"; cmd: "metronomo-ajustes"; tecla: " " }
        }
        MenuArriba {
            text: "Ayuda"
            Opcion { text: "Atajos de teclado"; cmd: "atajos"; tecla: " " }
            Opcion { text: "Acerca de QUANTUM"; cmd: "acerca"; tecla: " " }
        }
    }

    // Centro: el transporte (si no entra en el medio, a la derecha de los menús).
    RowLayout {
        id: centro
        anchors.verticalCenter: parent.verticalCenter
        x: Math.max(izquierda.x + izquierda.width + 16, (barra.width - width) / 2)
        spacing: 4

        Rectangle {
            implicitWidth: 120
            implicitHeight: 28
            radius: Tema.radio
            color: Tema.fondo
            Column {
                anchors.centerIn: parent
                Text { anchors.horizontalCenter: parent.horizontalCenter; text: Motor.compas; font.family: Tema.fuente; font.pixelSize: 13; font.weight: Font.Medium; font.features: { "tnum": 1 }; color: Tema.texto }
                Text { anchors.horizontalCenter: parent.horizontalCenter; text: Motor.reloj; font.family: Tema.fuente; font.pixelSize: 9; font.features: { "tnum": 1 }; color: Tema.textoApagado }
            }
        }
        Boton { icono: "inicio"; ayuda: "Ir al inicio"; onClicked: Motor.irInicio() }
        Boton { icono: Motor.reproduciendo ? "pausa" : "reproducir"; implicitWidth: 32; ayuda: "Reproducir / pausa (Espacio)"; encendido: Motor.reproduciendo; colorEncendido: Tema.verde; onClicked: Motor.alternarReproducir() }
        Boton { icono: "parar"; ayuda: "Parar (dos veces: al inicio)"; onClicked: Motor.parar() }
        Boton { icono: "grabar"; ayuda: "Grabar en las pistas armadas (R)"; encendido: Motor.grabando; colorEncendido: Tema.grabar; onClicked: Motor.grabar() }
        Boton { icono: "final"; ayuda: "Ir al final"; onClicked: Motor.irFinal() }
        Boton { text: "P"; implicitWidth: 24; ayuda: "Punch: grabar solo dentro del bucle"; encendido: Motor.punch; colorEncendido: Tema.grabar; onClicked: Motor.alternarPunch() }
        Boton {
            text: Motor.cuenta > 0 ? "C" + Motor.cuenta : "C"
            implicitWidth: 28
            ayuda: "Cuenta previa antes de grabar"
            encendido: Motor.cuenta > 0
            onClicked: menuCuenta.popup()
            Menu {
                id: menuCuenta
                Repeater {
                    model: [[0, "Sin cuenta previa"], [1, "1 compás"], [2, "2 compases"], [4, "4 compases"]]
                    MenuItem { required property var modelData; text: modelData[1]; checkable: true; checked: Motor.cuenta === modelData[0]; onTriggered: Motor.ponerCuenta(modelData[0]) }
                }
            }
        }
        Boton { icono: "bucle"; ayuda: "Bucle (L)"; encendido: Motor.bucle; onClicked: Motor.alternarBucle() }
        // Metrónomo y sus ajustes (la flechita o clic derecho).
        Row {
            spacing: 0
            Boton {
                icono: "metronomo"; ayuda: "Metrónomo (K) · clic derecho: ajustes"; encendido: Motor.metronomo; onClicked: Motor.alternarMetronomo()
                MouseArea { anchors.fill: parent; acceptedButtons: Qt.RightButton; onClicked: ajustesClic.open() }
            }
            Boton { text: "▾"; implicitWidth: 14; ayuda: "Ajustes del metrónomo: sonido, uno propio, subdivisión, acento, batería"; onClicked: ajustesClic.open() }
        }
        Row {
            spacing: 3
            Layout.leftMargin: 2
            Layout.rightMargin: 2
            Repeater {
                model: Math.min(Motor.numerador, 12)
                Rectangle {
                    required property int index
                    width: 6; height: 6; radius: 3
                    anchors.verticalCenter: parent.verticalCenter
                    color: Motor.reproduciendo && Motor.tiempo === index ? (index === 0 ? Tema.acento : Tema.texto) : Tema.borde
                }
            }
        }
        Tempo {}
        Boton {
            text: Motor.numerador + "/" + Motor.denominador
            ayuda: "Compás"
            implicitWidth: 44
            onClicked: menuCompas.popup()
            Menu {
                id: menuCompas
                Repeater {
                    model: ["2/4", "3/4", "4/4", "5/4", "6/8", "7/8", "12/8"]
                    MenuItem { required property string modelData; text: modelData; onTriggered: { const p = modelData.split("/"); Motor.ponerMetrica(parseInt(p[0]), parseInt(p[1])) } }
                }
            }
        }
    }

    // Derecha: el nombre de la canción, la carga y el vúmetro; separados, los botones de la ventana.
    RowLayout {
        id: derecha
        anchors.right: parent.right
        anchors.rightMargin: 4
        anchors.verticalCenter: parent.verticalCenter
        spacing: 6
        // El nombre de la canción (con un punto si hay cambios sin guardar); un clic abre sus datos.
        AbstractButton {
            id: nombre
            visible: Cancion.abierta
            hoverEnabled: true
            focusPolicy: Qt.NoFocus
            implicitHeight: 26
            // Ancho medido aparte (TextMetrics) para no depender del propio texto recortado.
            implicitWidth: Math.min(medida.advanceWidth + (Cancion.cambios ? 34 : 22), 280)
            TextMetrics { id: medida; text: Cancion.nombre; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; font.weight: Font.Medium }
            Layout.rightMargin: 8
            ToolTip.visible: hovered
            ToolTip.delay: 600
            ToolTip.text: "Datos de la canción: título, artista, álbum…" + (Cancion.cambios ? "\nHay cambios sin guardar" : "")
            onClicked: barra.comando("datos")
            background: Rectangle { radius: Tema.radio; color: nombre.hovered ? Tema.controlHover : "transparent" }
            contentItem: Row {
                id: fila
                spacing: 6
                leftPadding: 8
                Text {
                    anchors.verticalCenter: parent.verticalCenter
                    text: Cancion.nombre
                    width: Math.min(medida.advanceWidth + 2, 280 - 34)
                    elide: Text.ElideRight
                    color: Tema.texto
                    font.family: Tema.fuente
                    font.pixelSize: Tema.letraChica
                    font.weight: Font.Medium
                }
                Rectangle { anchors.verticalCenter: parent.verticalCenter; width: 6; height: 6; radius: 3; color: Tema.acento; visible: Cancion.cambios }
            }
        }
        Text { visible: !Motor.audio; text: Motor.aviso; color: Tema.grabar; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
        Text { visible: barra.width > 1500; text: "CPU " + Math.round(Motor.carga * 100) + " %"; color: Motor.carga > 0.8 ? Tema.grabar : Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.features: { "tnum": 1 } }
        Vumetro { visible: barra.width > 1400; nivel: Motor.nivel; Layout.preferredWidth: 80; implicitHeight: 10 }
        Item { implicitWidth: 14 }
        Rectangle { implicitWidth: 1; implicitHeight: 22; color: Tema.borde }
        Item { implicitWidth: 6 }
        Repeater {
            model: [["minimizar", "Minimizar"], ["maximizar", "Maximizar"], ["cerrar", "Cerrar"]]
            AbstractButton {
                required property var modelData
                implicitWidth: 34; implicitHeight: 26
                hoverEnabled: true
                focusPolicy: Qt.NoFocus
                ToolTip.visible: hovered
                ToolTip.delay: 700
                ToolTip.text: modelData[1]
                onClicked: {
                    const w = barra.Window.window
                    if (modelData[0] === "minimizar") w.showMinimized()
                    else if (modelData[0] === "maximizar") { if (w.visibility === Window.Maximized) w.showNormal(); else w.showMaximized() }
                    else w.close()
                }
                background: Rectangle { radius: Tema.radio; color: parent.hovered ? (parent.modelData[0] === "cerrar" ? "#C9403A" : Tema.controlHover) : "transparent" }
                contentItem: Icono { nombre: parent.modelData[0]; color: Tema.textoSuave; width: 12; height: 12 }
            }
        }
    }

    // Ajustes del metrónomo.
    FileDialog {
        id: elegirClic
        title: "Un sonido para el metrónomo"
        nameFilters: ["Audio (*.wav *.mp3 *.flac *.ogg *.aiff *.aif)", "Todos (*)"]
        onAccepted: Metronomo.cargarPropio(selectedFile.toString())
    }
    Popup {
        id: ajustesClic
        x: (barra.width - width) / 2
        y: barra.height + 4
        padding: 12
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.borde }
        GridLayout {
            columns: 2
            columnSpacing: 10
            rowSpacing: 6
            Text { text: "METRÓNOMO"; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini; font.letterSpacing: 0.8; Layout.columnSpan: 2 }
            Text { text: "Sonido"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            ComboBox {
                Layout.preferredWidth: 220
                model: ["Clásico", "Madera", "Campana", "Electrónico", "Suave", "Propio" + (Metronomo.propio.length > 0 ? " · " + Metronomo.propio.split("/").pop() : "")]
                currentIndex: Metronomo.sonido
                onActivated: (i) => { if (i === 5 && Metronomo.propio.length === 0) elegirClic.open(); else Metronomo.poner("sonido", i) }
            }
            Item { implicitHeight: 1 }
            Boton { text: "Cargar un sonido propio…"; onClicked: elegirClic.open() }
            Text { text: "Subdivisión"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            Row {
                spacing: 3
                Repeater {
                    model: [[1, "Negras"], [2, "Corcheas"], [3, "Tresillos"], [4, "Semicorcheas"]]
                    Boton { required property var modelData; text: modelData[1]; encendido: Metronomo.subdivision === modelData[0]; onClicked: Metronomo.poner("subdivision", modelData[0]) }
                }
            }
            Text { text: "Acento"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            RowLayout {
                CheckBox { text: "Primer tiempo más fuerte"; checked: Metronomo.acentuar; onToggled: Metronomo.poner("acentuar", checked ? 1 : 0) }
                Slider { from: 0; to: 12; value: Metronomo.acento; enabled: Metronomo.acentuar; onMoved: Metronomo.poner("acento", value); Layout.preferredWidth: 80 }
                Text { text: "+" + Metronomo.acento.toFixed(0) + " dB"; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
            }
            Text { text: "Volumen"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            RowLayout {
                Slider { from: -40; to: 6; value: Metronomo.nivel; onMoved: Metronomo.poner("nivel", value); Layout.preferredWidth: 160 }
                Text { text: Metronomo.nivel.toFixed(0) + " dB"; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
            }
            Item { implicitHeight: 1 }
            CheckBox { text: "Solo al grabar"; checked: Metronomo.soloGrabando; onToggled: Metronomo.poner("soloGrabando", checked ? 1 : 0) }
            Text { text: "Batería"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            RowLayout {
                ComboBox {
                    Layout.preferredWidth: 130
                    model: ["Apagada"].concat(Metronomo.estilos.split("\n"))
                    currentIndex: Metronomo.estilo + 1
                    onActivated: (i) => Metronomo.poner("estilo", i - 1)
                }
                ComboBox {
                    enabled: Metronomo.estilo >= 0
                    Layout.preferredWidth: 120
                    model: ["Básico", "Más hi-hat", "Bombo movido", "Abierto", "Ride / suave"]
                    currentIndex: Metronomo.variacion
                    onActivated: (i) => Metronomo.poner("variacion", i)
                }
            }
        }
    }
}
