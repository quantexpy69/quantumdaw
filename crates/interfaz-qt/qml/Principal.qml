// La ventana de QUANTUM: barra de arriba, y debajo la página de inicio o la canción abierta
// (el arreglo, el inspector, la biblioteca y el panel de abajo llegan en las etapas Q1 a Q5).
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import Quantum

ApplicationWindow {
    id: ventana
    width: 1400
    height: 860
    visible: true
    color: Tema.canal
    // Sin el marco del sistema: la barra de arriba de QUANTUM es la de la ventana (del mismo color).
    flags: Qt.Window | Qt.FramelessWindowHint
    title: (Cancion.abierta ? Cancion.nombre + (Cancion.cambios ? " •" : "") + " — " : "") + "QUANTUM DAW"
    font.family: Tema.fuente
    // Los controles estándar (casillas, listas, menús) con los colores del tema.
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
        highlightedText: "#141414"
        light: Tema.controlHover
        midlight: Tema.control
        mid: Tema.borde
        dark: Tema.fondo
        shadow: "#000000"
        placeholderText: Tema.textoApagado
        toolTipBase: Tema.panel
        toolTipText: Tema.texto
    }

    property bool enInicio: !Cancion.abierta
    property bool verInspector: false

    // Todos los comandos (los usan los atajos, los menús y los botones).
    function comando(c) {
        // Mientras se exporta, la canción no se toca.
        if (ventanaExportar.activo) return
        const a = vistaArreglo.lienzo
        switch (c) {
        case "reproducir": Motor.alternarReproducir(); break
        case "grabar": Motor.grabar(); break
        case "bucle": Motor.alternarBucle(); break
        case "metronomo": Motor.alternarMetronomo(); break
        case "inicio": Motor.irInicio(); break
        case "final": Motor.irFinal(); break
        case "parar": Motor.parar(); break
        case "guardar": Cancion.guardar(); break
        case "abrir": elegirCarpeta.open(); break
        case "abrir-reciente-1": case "abrir-reciente-2": case "abrir-reciente-3": case "abrir-reciente-4": case "abrir-reciente-5": {
            const r = Cancion.recientes.length > 0 ? Cancion.recientes.split("\n") : []
            const i = parseInt(c.substring(15)) - 1
            if (i < r.length) Cancion.abrir(r[i].split("\t")[1])
            break
        }
        case "importar": elegirArchivos.open(); break
        case "exportar": if (Cancion.abierta) ventanaExportar.abrir(); break
        case "nueva": ventana.enInicio = true; break
        case "salir": ventana.close(); break
        case "deshacer": Cancion.deshacer(); break
        case "rehacer": Cancion.rehacer(); break
        case "cortar": if (enRoll()) teclaRoll("X", Qt.ControlModifier, "No hay notas elegidas para cortar"); else Cancion.copiar(true); break
        case "copiar": if (enRoll()) teclaRoll("C", Qt.ControlModifier, "No hay notas elegidas para copiar"); else Cancion.copiar(false); break
        case "pegar": if (enRoll()) teclaRoll("V", Qt.ControlModifier, "No hay notas copiadas"); else Cancion.pegar(); break
        case "duplicar": if (enRoll()) teclaRoll("D", Qt.ControlModifier, "No hay notas elegidas para duplicar"); else Cancion.duplicar(); break
        case "borrar": if (enRoll()) teclaRoll("Delete", 0, "No hay notas elegidas (para borrar la región, haz clic en ella en el arreglo)"); else Cancion.borrarElegidas(); break
        case "elegir_todo": if (enRoll()) rollConFoco.tecla("A", Qt.ControlModifier); else a.accion("elegir-todo", ""); break
        case "puntero": if (enRoll()) rollConFoco.ponerHerramienta(0); else a.ponerHerramienta(0); break
        case "cuchilla": if (enRoll()) rollConFoco.ponerHerramienta(1); else a.ponerHerramienta(1); break
        case "goma": if (enRoll()) rollConFoco.ponerHerramienta(2); else a.ponerHerramienta(2); break
        case "rango": if (enRoll()) rollConFoco.ponerHerramienta(3); else a.ponerHerramienta(3); break
        case "agrupar": Cancion.agrupar(); break
        case "desagrupar": Cancion.desagrupar(); break
        case "carpeta": Cancion.crearCarpeta(); break
        case "pista_audio": Cancion.agregarPista("audio"); break
        case "pista_instrumento": Cancion.agregarPista("instrumento"); break
        case "agregar_pistas": vistaArreglo.abrirAgregarPistas(); break
        case "navegador": alternar("biblioteca"); break
        case "instrumentos": verBiblioteca = true; panelBiblioteca.categoria = "instrumentos"; break
        case "inspector": alternar("inspector"); break
        case "mixer": alternar("mixer"); break
        case "abajo": alternar("abajo"); break
        case "pantalla": ventana.visibility === Window.FullScreen ? ventana.showNormal() : ventana.showFullScreen(); break
        case "atajos": ventanaAtajos.open(); break
        case "audio-midi": ventanaAudio.open(); break
        case "capturar": Cancion.capturarMidi(); break
        case "datos": if (Cancion.abierta) ventanaDatos.open(); break
        case "acordes": ventanaAcordes.abrirCon(""); break
        case "metronomo-ajustes": barra.abrirMetronomo(); break
        case "acerca": acercaDe.open(); break
        case "visor": visor.visible = !visor.visible; break
        case "punch": Motor.alternarPunch(); break
        default:
            if (c.startsWith("pestana:")) { verAbajo = true; pestanaAbajo = parseInt(c.split(":")[1]) }
            else if (c.startsWith("acordes:")) ventanaAcordes.abrirCon(c.substring(8))
            else if (c === "acordes-piano") ventanaAcordes.guitarra = false
            else if (c === "acordes-guitarra") ventanaAcordes.guitarra = true
            else if (c === "a-midi") ventanaConvertir.abrir()
            else if (c === "separar") ventanaSeparar.abrir()
            else if (c.startsWith("separar:")) { const x = c.split(":"); ventanaSeparar.abrir(); ventanaSeparar.modelo = x[1]; Separador.separar(x[1], parseInt(x[2]), x[3] === "1") }
            else if (c === "acordes-escuchar") ventanaAcordes.escuchar()
        }
    }
    // ¿Tiene el foco el piano roll? (Las teclas 1 a 4 van a sus herramientas: puntero, lápiz, goma, cuchilla.)
    // Vale también con el foco en uno de sus botones o campos, o en un menú abierto desde él.
    property Item rollConFoco: null
    function enRoll() { return rollConFoco !== null && rollConFoco.visible }
    function teclaRoll(t, mods, aviso) { if (!rollConFoco.tecla(t, mods)) Cancion.aviso = aviso }
    onActiveFocusItemChanged: {
        if (activeFocusItem === null) return
        for (let i = activeFocusItem; i; i = i.parent) {
            if (i.objectName === "pianoRoll") { rollConFoco = i; return }
            if (i === ventana.Overlay.overlay) return
        }
        rollConFoco = null
    }
    // Los atajos, configurables (Configuración → Atajos de teclado).
    readonly property var listaAtajos: JSON.parse(Atajos.lista)
    Instantiator {
        model: ventana.listaAtajos
        delegate: Shortcut {
            required property var modelData
            sequence: modelData.tecla
            enabled: modelData.tecla.length > 0
            // El transporte responde también con una ventana flotante (un efecto, el visor) al frente.
            context: modelData.grupo === "Transporte" ? Qt.ApplicationShortcut : Qt.WindowShortcut
            onActivated: ventana.comando(modelData.clave)
        }
    }
    Shortcut { sequence: "Ctrl+Y"; onActivated: ventana.comando("rehacer") }

    FileDialog {
        id: elegirArchivos
        title: "Importar audio o video"
        fileMode: FileDialog.OpenFiles
        nameFilters: ["Audio y video (*.wav *.mp3 *.flac *.ogg *.aiff *.aif *.m4a *.mp4 *.mov *.mkv *.avi *.webm *.m4v *.mpg)", "Todos (*)"]
        onAccepted: Cancion.importarArchivos(selectedFiles.map((u) => u.toString()).join("\n"))
    }
    VentanaAtajos { id: ventanaAtajos }
    VentanaAudio { id: ventanaAudio }
    VentanaDatos { id: ventanaDatos }
    VentanaAcordes { id: ventanaAcordes }
    VentanaSeparar { id: ventanaSeparar }
    VentanaExportar { id: ventanaExportar }
    VentanaConvertir { id: ventanaConvertir; onVerNotas: { ventana.comando("pestana:1"); Qt.callLater(abajo.verNotas) } }
    // Al cerrar con cambios sin guardar: guardar, cerrar sin guardar o seguir trabajando.
    property bool cerrarYa: false
    onClosing: (cierre) => {
        if (ventanaExportar.activo) { cierre.accepted = false; return }
        if (ventana.cerrarYa || !Cancion.abierta || Cancion.guion.length > 0) return
        Cancion.actualizar()
        if (!Cancion.cambios) return
        cierre.accepted = false
        preguntaGuardar.open()
    }
    Popup {
        id: preguntaGuardar
        anchors.centerIn: parent
        modal: true
        padding: 18
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.marcoClaro }
        Column {
            spacing: 10
            Text { text: "¿Guardar los cambios de «" + Cancion.nombre + "»?"; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra; font.weight: Font.Medium }
            Text { text: "Si cierras sin guardar, se pierde lo que cambiaste desde la última vez."; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            Row {
                spacing: 6
                anchors.right: parent.right
                Boton { text: "Cancelar"; implicitHeight: 26; onClicked: preguntaGuardar.close() }
                Boton { text: "Cerrar sin guardar"; implicitHeight: 26; onClicked: { ventana.cerrarYa = true; preguntaGuardar.close(); ventana.close() } }
                Boton {
                    text: "Guardar y cerrar"
                    encendido: true
                    implicitHeight: 26
                    onClicked: {
                        Cancion.guardar()
                        preguntaGuardar.close()
                        if (!Cancion.cambios) { ventana.cerrarYa = true; ventana.close() }
                    }
                }
            }
        }
    }
    Popup {
        id: acercaDe
        anchors.centerIn: parent
        modal: true
        padding: 18
        background: Rectangle { color: Tema.panel; radius: 4; border.color: Tema.borde }
        Column {
            spacing: 6
            Text { text: "QUANTUM DAW"; color: Tema.acento; font.family: Tema.fuente; font.pixelSize: 18; font.weight: Font.DemiBold; font.letterSpacing: 1.5 }
            Text { text: "Estación de audio digital · interfaz Qt 6 + QML + Rust"; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
            Text { text: "Atajos: Configuración → Atajos de teclado"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
        }
    }
    // El visor del video de la canción (sigue al cursor).
    Window {
        id: visor
        title: "Visor de video"
        width: 480; height: 290
        color: "#000000"
        visible: false
        Image {
            anchors.fill: parent
            fillMode: Image.PreserveAspectFit
            asynchronous: true
            cache: true
            source: visor.visible ? Cancion.cuadroVideo(Motor.segundos) : ""
        }
        Text { anchors.centerIn: parent; visible: !Cancion.hayVideo(); text: "Importa un video (Archivo → Importar)"; color: Tema.textoApagado; font.family: Tema.fuente }
    }
    property bool verBiblioteca: true
    property bool verAbajo: true
    function alternar(panel) {
        if (panel === "inspector") verInspector = !verInspector
        else if (panel === "biblioteca") verBiblioteca = !verBiblioteca
        else if (panel === "abajo") verAbajo = !verAbajo
        else if (panel === "mixer") {
            // El mixer va en el panel de abajo: lo abre en su pestaña (o lo cierra si ya se ve).
            if (verAbajo && pestanaAbajo === 5) verAbajo = false
            else { verAbajo = true; pestanaAbajo = 5 }
        }
    }
    property int pestanaAbajo: Cancion.pestana >= 0 ? Cancion.pestana : 5

    // El refresco: en cada cuadro de la pantalla se lee el motor y la canción.
    FrameAnimation {
        running: true
        onTriggered: {
            Motor.actualizar()
            Cancion.actualizar()
        }
    }
    Connections {
        target: Cancion
        function onAbiertaChanged() { if (Cancion.abierta) ventana.enInicio = false }
        // Cada canción que termina de abrirse (también si ya había otra abierta) sale del inicio.
        function onCarpetaChanged() { if (Cancion.carpeta.length > 0) ventana.enInicio = false }
    }

    // Pruebas: QUANTUM_CAPTURA=<archivo.png> guarda una captura de la ventana a los 4 s y cierra.
    Timer {
        interval: 4000
        running: Cancion.captura.length > 0
        onTriggered: {
            const ok = raiz.grabToImage((r) => { console.log("captura:", r.saveToFile(Cancion.captura)); Cancion.salir() })
            if (!ok) Cancion.salir()
        }
    }

    FolderDialog {
        id: elegirCarpeta
        title: "Abrir una canción"
        onAccepted: Cancion.abrir(selectedFolder.toString())
    }


    // Bordes para agrandar o achicar la ventana (no tiene el marco del sistema).
    Repeater {
        model: [
            [Qt.LeftEdge, Qt.SizeHorCursor], [Qt.RightEdge, Qt.SizeHorCursor], [Qt.TopEdge, Qt.SizeVerCursor], [Qt.BottomEdge, Qt.SizeVerCursor],
            [Qt.LeftEdge | Qt.TopEdge, Qt.SizeFDiagCursor], [Qt.RightEdge | Qt.BottomEdge, Qt.SizeFDiagCursor],
            [Qt.RightEdge | Qt.TopEdge, Qt.SizeBDiagCursor], [Qt.LeftEdge | Qt.BottomEdge, Qt.SizeBDiagCursor]
        ]
        MouseArea {
            required property var modelData
            readonly property int borde: modelData[0]
            readonly property int g: 5
            visible: ventana.visibility !== Window.Maximized
            z: 100
            cursorShape: modelData[1]
            x: (borde & Qt.RightEdge) ? ventana.width - g : 0
            y: (borde & Qt.BottomEdge) ? ventana.height - g : 0
            width: (borde & (Qt.LeftEdge | Qt.RightEdge)) ? ((borde & (Qt.TopEdge | Qt.BottomEdge)) ? g * 3 : g) : ventana.width
            height: (borde & (Qt.TopEdge | Qt.BottomEdge)) ? ((borde & (Qt.LeftEdge | Qt.RightEdge)) ? g * 3 : g) : ventana.height
            onPressed: ventana.startSystemResize(borde)
        }
    }

    // El fondo de todo: el canal oscuro que separa los recuadros.
    Rectangle { anchors.fill: parent; color: Tema.canal }

    ColumnLayout {
        id: raiz
        anchors.fill: parent
        spacing: 0

        BarraSuperior {
            id: barra
            Layout.fillWidth: true
            onComando: (c) => ventana.comando(c)
            verInspector: ventana.verInspector
            verBiblioteca: ventana.verBiblioteca
            verAbajo: ventana.verAbajo
            verMixer: ventana.verAbajo && ventana.pestanaAbajo === 5
            onAlternar: (panel) => ventana.alternar(panel)
            onIrAInicio: ventana.enInicio = true
            onPedirAbrir: elegirCarpeta.open()
        }

        StackLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            currentIndex: ventana.enInicio ? 0 : 1
            Inicio { onPedirAbrir: elegirCarpeta.open() }
            // La canción abierta: el arreglo (el inspector, la biblioteca y el panel de abajo
            // llegan en las etapas Q2 a Q5).
            RowLayout {
                spacing: 4
                Layout.margins: 4
                // La columna de paneles, debajo del nombre: navegador e inspector (siempre a mano).
                Rectangle {
                    Layout.fillHeight: true
                    implicitWidth: 34
                    color: Tema.barra
                    radius: 4
                    Marco {}
                    Column {
                        anchors.horizontalCenter: parent.horizontalCenter
                        y: 6
                        spacing: 4
                        Boton { icono: "biblioteca"; implicitWidth: 26; implicitHeight: 26; encendido: ventana.verBiblioteca; ayuda: "Navegador: instrumentos, sonidos, efectos, plugins (B)"; onClicked: ventana.alternar("biblioteca") }
                        Boton { icono: "inspector"; implicitWidth: 26; implicitHeight: 26; encendido: ventana.verInspector; ayuda: "Inspector de la pista (I)"; onClicked: ventana.alternar("inspector") }
                        Item { width: 1; height: 6 }
                        Boton { icono: "mixer"; implicitWidth: 26; implicitHeight: 26; encendido: ventana.verAbajo && ventana.pestanaAbajo === 5; ayuda: "Mixer (Ctrl+M)"; onClicked: ventana.alternar("mixer") }
                        Boton { icono: "abajo"; implicitWidth: 26; implicitHeight: 26; encendido: ventana.verAbajo; ayuda: "Dispositivos y editores (Ctrl+B)"; onClicked: ventana.alternar("abajo") }
                        Boton { icono: "video"; implicitWidth: 26; implicitHeight: 26; encendido: visor.visible; ayuda: "Visor de video"; onClicked: visor.visible = !visor.visible }
                    }
                }
                // El navegador.
                PanelBiblioteca {
                    id: panelBiblioteca
                    visible: ventana.verBiblioteca
                    onCerrar: ventana.verBiblioteca = false
                    Layout.fillHeight: true
                    Layout.preferredWidth: 300
                }
                PanelInspector {
                    id: inspector
                    onCerrar: ventana.verInspector = false
                    visible: ventana.verInspector
                    Layout.fillHeight: true
                    Layout.preferredWidth: 210
                }
                SplitView {
                    orientation: Qt.Vertical
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    handle: Rectangle { implicitHeight: 4; color: SplitHandle.pressed ? Tema.acento : Tema.canal }
                    VistaArreglo { id: vistaArreglo; SplitView.fillHeight: true; SplitView.minimumHeight: 160; onComando: (c) => ventana.comando(c) }
                    PanelAbajo {
                        id: abajo
                        visible: ventana.verAbajo
                        SplitView.preferredHeight: ventana.pestanaAbajo === 5 ? 430 : 300
                        SplitView.minimumHeight: 30
                        pestana: ventana.pestanaAbajo
                        onCerrar: ventana.verAbajo = false
                        onPestanaChanged: ventana.pestanaAbajo = pestana
                    }
                }

            }
        }

        // Barra de estado: el último aviso.
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 24
            color: Tema.barra
            Text {
                anchors.verticalCenter: parent.verticalCenter
                anchors.left: parent.left
                anchors.leftMargin: 10
                text: Cancion.cargando ? "Abriendo la canción…" : Cancion.aviso
                color: Tema.textoSuave
                font.family: Tema.fuente
                font.pixelSize: Tema.letraMini
            }
        }
    }
}
