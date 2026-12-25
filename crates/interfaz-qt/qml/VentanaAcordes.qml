// Acordes (pista de acordes, Ventana → Acordes): el círculo de quintas con los acordes de cada
// tonalidad, la lista completa de acordes por raíz y tipo, cómo se tocan en la guitarra (cuerdas,
// trastes y cejilla, con varias posiciones) o en el piano (qué teclas), la escucha previa y
// «Poner en la pista» (cambia el acorde donde está el cursor o agrega uno).
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Popup {
    id: v
    anchors.centerIn: Overlay.overlay
    width: Math.min(1000, Overlay.overlay ? Overlay.overlay.width - 40 : 1000)
    height: Math.min(720, Overlay.overlay ? Overlay.overlay.height - 30 : 720)
    modal: true
    padding: 0
    background: Rectangle { color: Tema.panel; radius: 6; border.color: Tema.marcoClaro }

    // Lo elegido: raíz (0 = Do), tipo (índice en la lista), tonalidad del círculo.
    property int raiz: 0
    property int tipo: 0
    property int tonica: 0
    property bool menor: false
    property bool latino: false
    property bool guitarra: true
    property int posicion: 0
    property bool sonarAlElegir: true
    readonly property var tipos: JSON.parse(Acordes.tipos())
    readonly property var info: JSON.parse(Acordes.info(raiz, tipo))
    readonly property var tonalidad: JSON.parse(Acordes.diatonicos(tonica, menor))
    readonly property var digitacion: info.guitarra.length > 0 ? info.guitarra[Math.min(posicion, info.guitarra.length - 1)] : [-1, -1, -1, -1, -1, -1]
    readonly property var cifrados: ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"]
    readonly property var latinos: ["Do", "Do#", "Re", "Mib", "Mi", "Fa", "Fa#", "Sol", "Lab", "La", "Sib", "Si"]
    function nota(pc) { return (latino ? latinos : cifrados)[((pc % 12) + 12) % 12] }
    function cifradoDe(r, t) { return cifrados[r] + tipos[t].sufijo }
    function mostrar(r, t) { return nota(r) + tipos[t].sufijo }

    // Abre con un acorde (el de la pista donde está el cursor, si lo hay).
    function abrirCon(cifrado) {
        const c = cifrado && cifrado.length > 0 ? cifrado : Acordes.enCursor()
        if (c.length > 0) {
            const l = Acordes.leer(c)
            if (l.length > 0) { const x = JSON.parse(l); raiz = x.raiz; tipo = x.tipo; tonica = x.raiz; menor = tipos[x.tipo].sufijo.startsWith("m") && !tipos[x.tipo].sufijo.startsWith("maj") }
        }
        posicion = 0
        open()
    }
    function elegir(r, t) {
        raiz = r; tipo = t; posicion = 0
        if (sonarAlElegir) escuchar()
    }
    function escuchar() {
        if (guitarra) Acordes.escucharGuitarra(JSON.stringify(digitacion))
        else Acordes.escuchar(raiz, tipo)
    }

    component Chip: Rectangle {
        id: chip
        property string texto
        property string sub: ""
        property bool elegido: false
        property bool tenue: false
        signal clic()
        signal doble()
        implicitWidth: Math.max(34, col.implicitWidth + 16)
        implicitHeight: sub.length > 0 ? 38 : 25
        radius: 4
        color: elegido ? Tema.acento : (ma.containsMouse ? Tema.controlHover : (tenue ? "transparent" : Tema.control))
        border.color: elegido ? Qt.darker(Tema.acento, 1.2) : (ma.containsMouse ? Tema.marcoClaro : Tema.marco)
        Behavior on color { ColorAnimation { duration: 90 } }
        Column {
            id: col
            anchors.centerIn: parent
            Text { anchors.horizontalCenter: parent.horizontalCenter; text: chip.texto; color: chip.elegido ? "#141414" : Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letraChica; font.weight: Font.Medium }
            Text { visible: chip.sub.length > 0; anchors.horizontalCenter: parent.horizontalCenter; text: chip.sub; color: chip.elegido ? "#3A2410" : Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: 9 }
        }
        MouseArea { id: ma; anchors.fill: parent; hoverEnabled: true; cursorShape: Qt.PointingHandCursor; onClicked: chip.clic(); onDoubleClicked: chip.doble() }
    }

    contentItem: ColumnLayout {
        spacing: 0
        // ── Encabezado: el acorde elegido, sus notas y las opciones de nombres ──
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 64
            color: Tema.barra
            radius: 6
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 6; color: Tema.barra }
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Tema.marco }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 18
                anchors.rightMargin: 12
                spacing: 14
                Text { text: v.mostrar(v.raiz, v.tipo); color: Tema.acento; font.family: Tema.fuente; font.pixelSize: 30; font.weight: Font.Medium }
                ColumnLayout {
                    spacing: 3
                    Text { text: v.info.nombre; color: Tema.texto; font.family: Tema.fuente; font.pixelSize: Tema.letra }
                    Row {
                        spacing: 4
                        Repeater {
                            model: v.info.clases
                            Rectangle {
                                required property int modelData
                                required property int index
                                width: tn.implicitWidth + 10; height: 18; radius: 9
                                color: index === 0 ? Qt.rgba(Tema.acento.r, Tema.acento.g, Tema.acento.b, 0.25) : Tema.control
                                Text { id: tn; anchors.centerIn: parent; text: v.nota(parent.modelData); color: parent.index === 0 ? Tema.acento : Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: 10 }
                            }
                        }
                    }
                }
                Item { Layout.fillWidth: true }
                Chip { texto: "C D E"; elegido: !v.latino; onClic: v.latino = false }
                Chip { texto: "Do Re Mi"; elegido: v.latino; onClic: v.latino = true }
                Item { width: 6 }
                Boton { text: "Cerrar"; onClicked: v.close() }
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 16
            spacing: 18

            // ── Izquierda: el círculo de quintas y los acordes de la tonalidad ──
            ColumnLayout {
                Layout.preferredWidth: 300
                Layout.fillHeight: true
                spacing: 10
                Text { text: "Círculo de quintas"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                Canvas {
                    id: circulo
                    Layout.preferredWidth: 290
                    Layout.preferredHeight: 290
                    // Mayores en orden de quintas y sus relativas menores.
                    readonly property var mayores: [0, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10, 5]
                    property int sobre: -1
                    readonly property real c: width / 2
                    readonly property var radios: [c - 2, c - 46, c - 86, c - 118]
                    function indiceTonalidad() {
                        const pc = v.menor ? (v.tonica + 3) % 12 : v.tonica
                        return mayores.indexOf(pc)
                    }
                    onPaint: {
                        const ctx = getContext("2d")
                        ctx.reset()
                        const k = indiceTonalidad()
                        for (let anillo = 0; anillo < 2; anillo++) {
                            for (let i = 0; i < 12; i++) {
                                const a0 = (i - 0.5) * Math.PI / 6 - Math.PI / 2, a1 = (i + 0.5) * Math.PI / 6 - Math.PI / 2
                                const r0 = radios[anillo + 1], r1 = radios[anillo]
                                const d = Math.min((i - k + 12) % 12, (k - i + 12) % 12)
                                const esTonica = i === k && (anillo === 0) === !v.menor
                                const pc = anillo === 0 ? mayores[i] : (mayores[i] + 9) % 12
                                const elegido = pc === v.raiz && ((anillo === 0 && v.tipos[v.tipo].sufijo === "") || (anillo === 1 && v.tipos[v.tipo].sufijo === "m"))
                                ctx.beginPath()
                                ctx.arc(c, c, r1, a0, a1)
                                ctx.arc(c, c, r0, a1, a0, true)
                                ctx.closePath()
                                let fondo = anillo === 0 ? "#262628" : "#1F1F21"
                                if (d <= 1) fondo = anillo === 0 ? "#3A2B1E" : "#33271C"
                                if (esTonica) fondo = "#6B4219"
                                if (sobre === anillo * 12 + i) fondo = Qt.lighter(fondo, 1.35)
                                if (elegido) fondo = Tema.acento
                                ctx.fillStyle = fondo
                                ctx.fill()
                                ctx.strokeStyle = "#111112"
                                ctx.lineWidth = 2
                                ctx.stroke()
                                const am = i * Math.PI / 6 - Math.PI / 2, rm = (r0 + r1) / 2
                                ctx.fillStyle = elegido ? "#141414" : (d <= 1 ? "#F3E2D2" : "#BDBDBD")
                                ctx.font = (anillo === 0 ? "500 15px " : "12px ") + Tema.fuente
                                ctx.textAlign = "center"
                                ctx.textBaseline = "middle"
                                ctx.fillText(v.nota(pc) + (anillo === 1 ? "m" : ""), c + Math.cos(am) * rm, c + Math.sin(am) * rm)
                            }
                        }
                        // El centro: la tonalidad elegida y su armadura.
                        ctx.beginPath()
                        ctx.arc(c, c, radios[2] - 4, 0, Math.PI * 2)
                        ctx.fillStyle = "#161617"
                        ctx.fill()
                        ctx.fillStyle = Tema.acento
                        ctx.font = "500 17px " + Tema.fuente
                        ctx.fillText(v.nota(v.tonica) + (v.menor ? " menor" : " mayor"), c, c - 8)
                        const alt = [0, 1, 2, 3, 4, 5, 6, -5, -4, -3, -2, -1][k]
                        ctx.fillStyle = "#8A8A8A"
                        ctx.font = "11px " + Tema.fuente
                        ctx.fillText(alt === 0 ? "sin alteraciones" : Math.abs(alt) + (alt > 0 ? " ♯" : " ♭"), c, c + 13)
                    }
                    Connections {
                        target: v
                        function onTonicaChanged() { circulo.requestPaint() }
                        function onMenorChanged() { circulo.requestPaint() }
                        function onRaizChanged() { circulo.requestPaint() }
                        function onTipoChanged() { circulo.requestPaint() }
                        function onLatinoChanged() { circulo.requestPaint() }
                        function onOpened() { circulo.requestPaint() }
                    }
                    function lugar(x, y) {
                        const dx = x - c, dy = y - c, r = Math.hypot(dx, dy)
                        const anillo = r <= radios[0] && r > radios[1] ? 0 : (r <= radios[1] && r > radios[2] ? 1 : -1)
                        if (anillo < 0) return -1
                        const ang = (Math.atan2(dy, dx) + Math.PI / 2 + Math.PI * 2 + Math.PI / 12) % (Math.PI * 2)
                        return anillo * 12 + Math.floor(ang / (Math.PI / 6)) % 12
                    }
                    MouseArea {
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: circulo.sobre >= 0 ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onPositionChanged: (m) => { const s = circulo.lugar(m.x, m.y); if (s !== circulo.sobre) { circulo.sobre = s; circulo.requestPaint() } }
                        onExited: { circulo.sobre = -1; circulo.requestPaint() }
                        onClicked: (m) => {
                            const s = circulo.lugar(m.x, m.y)
                            if (s < 0) return
                            const i = s % 12, menorAnillo = s >= 12
                            const pc = menorAnillo ? (circulo.mayores[i] + 9) % 12 : circulo.mayores[i]
                            v.tonica = pc
                            v.menor = menorAnillo
                            v.elegir(pc, menorAnillo ? 1 : 0)
                        }
                        onDoubleClicked: Acordes.poner(v.cifradoDe(v.raiz, v.tipo))
                    }
                }
                Text { text: "Acordes de " + v.nota(v.tonica) + (v.menor ? " menor" : " mayor"); color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                Flow {
                    Layout.fillWidth: true
                    spacing: 5
                    Repeater {
                        model: v.tonalidad
                        Chip {
                            required property var modelData
                            texto: v.mostrar(modelData.raiz, modelData.tipo)
                            sub: modelData.grado
                            elegido: modelData.raiz === v.raiz && modelData.tipo === v.tipo
                            onClic: v.elegir(modelData.raiz, modelData.tipo)
                            onDoble: Acordes.poner(v.cifradoDe(modelData.raiz, modelData.tipo))
                        }
                    }
                }
                Item { Layout.fillHeight: true }
            }

            Rectangle { Layout.fillHeight: true; width: 1; color: Tema.marco }

            // ── Derecha: raíz, tipo y cómo se toca ──
            ColumnLayout {
                Layout.fillWidth: true
                Layout.fillHeight: true
                spacing: 10
                Text { text: "Raíz"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                Row {
                    spacing: 4
                    Repeater {
                        model: 12
                        Chip {
                            required property int index
                            texto: v.nota(index)
                            implicitWidth: 40
                            elegido: index === v.raiz
                            onClic: v.elegir(index, v.tipo)
                            onDoble: Acordes.poner(v.cifradoDe(index, v.tipo))
                        }
                    }
                }
                Text { text: "Tipo"; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini }
                ScrollView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: 196
                    clip: true
                    contentWidth: availableWidth
                    Column {
                        width: parent.width
                        spacing: 6
                        Repeater {
                            model: ["Tríadas", "Séptimas", "Suspendidos", "Sextas", "Extendidos", "Alterados"]
                            Row {
                                required property string modelData
                                spacing: 8
                                Text { width: 78; text: modelData; color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: 10; anchors.verticalCenter: parent.verticalCenter }
                                Flow {
                                    width: 470
                                    spacing: 4
                                    Repeater {
                                        model: v.tipos.filter((t) => t.grupo === parent.parent.modelData)
                                        Chip {
                                            required property var modelData
                                            texto: v.nota(v.raiz) + modelData.sufijo
                                            elegido: modelData.i === v.tipo
                                            ToolTip.visible: hovered2.hovered
                                            ToolTip.delay: 400
                                            ToolTip.text: modelData.nombre
                                            HoverHandler { id: hovered2 }
                                            onClic: v.elegir(v.raiz, modelData.i)
                                            onDoble: Acordes.poner(v.cifradoDe(v.raiz, modelData.i))
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                // Guitarra o piano.
                RowLayout {
                    spacing: 6
                    Chip { texto: "Guitarra"; elegido: v.guitarra; onClic: v.guitarra = true }
                    Chip { texto: "Piano"; elegido: !v.guitarra; onClic: v.guitarra = false }
                    Item { Layout.fillWidth: true }
                    Text { visible: v.guitarra; text: "Posición " + (Math.min(v.posicion, v.info.guitarra.length - 1) + 1) + " de " + v.info.guitarra.length; color: Tema.textoSuave; font.family: Tema.fuente; font.pixelSize: Tema.letraChica }
                    Boton { visible: v.guitarra; text: "‹"; enabled: v.posicion > 0; onClicked: { v.posicion--; if (v.sonarAlElegir) v.escuchar() } }
                    Boton { visible: v.guitarra; text: "›"; enabled: v.posicion < v.info.guitarra.length - 1; onClicked: { v.posicion++; if (v.sonarAlElegir) v.escuchar() } }
                }
                Rectangle {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    radius: 6
                    color: "#151516"
                    border.color: Tema.marco

                    // El diagrama de guitarra: cuerdas de la 6.ª (izquierda) a la 1.ª, trastes hacia abajo.
                    Canvas {
                        id: diapason
                        visible: v.guitarra
                        anchors.centerIn: parent
                        width: 250; height: Math.min(parent.height - 16, 250)
                        readonly property var d: v.digitacion
                        onDChanged: requestPaint()
                        Connections { target: v; function onLatinoChanged() { diapason.requestPaint() } function onGuitarraChanged() { diapason.requestPaint() } }
                        onPaint: {
                            const ctx = getContext("2d")
                            ctx.reset()
                            const afin = [40, 45, 50, 55, 59, 64]
                            const apretados = d.filter((f) => f > 0)
                            const min = apretados.length ? Math.min(...apretados) : 1, max = apretados.length ? Math.max(...apretados) : 1
                            const base = max <= 4 ? 1 : min
                            const x0 = 40, x1 = width - 30, y0 = 34, y1 = height - 30
                            const dx = (x1 - x0) / 5, dy = (y1 - y0) / 5
                            // Trastes y cejuela.
                            for (let f = 0; f <= 5; f++) {
                                ctx.fillStyle = f === 0 && base === 1 ? "#E4E4E4" : "#4A4A4E"
                                ctx.fillRect(x0 - 1, y0 + f * dy - (f === 0 && base === 1 ? 3 : 0.5), x1 - x0 + 2, f === 0 && base === 1 ? 5 : 1)
                            }
                            if (base > 1) {
                                ctx.fillStyle = "#BDBDBD"; ctx.font = "12px " + Tema.fuente; ctx.textAlign = "right"; ctx.textBaseline = "middle"
                                ctx.fillText(base + "ª", x0 - 10, y0 + dy / 2)
                            }
                            // Cuerdas (las graves más gruesas).
                            for (let s = 0; s < 6; s++) {
                                ctx.fillStyle = "#8C8C90"
                                ctx.fillRect(x0 + s * dx - (2.2 - s * 0.3) / 2, y0, 2.2 - s * 0.3, y1 - y0)
                            }
                            // Cejilla: el traste más bajo en varias cuerdas seguidas, sin cuerdas más bajas.
                            const enMin = []
                            for (let s = 0; s < 6; s++) if (d[s] === min && min > 0) enMin.push(s)
                            const cejilla = enMin.length >= 2 && d.every((f) => f < 0 || f >= min)
                            if (cejilla) {
                                const yb = y0 + (min - base + 0.5) * dy
                                ctx.fillStyle = Tema.acento
                                ctx.beginPath()
                                const a = x0 + enMin[0] * dx, b = x0 + enMin[enMin.length - 1] * dx
                                ctx.roundedRect(a - 9, yb - 9, b - a + 18, 18, 9, 9)
                                ctx.fill()
                            }
                            for (let s = 0; s < 6; s++) {
                                const f = d[s], x = x0 + s * dx
                                ctx.textAlign = "center"; ctx.textBaseline = "middle"
                                if (f < 0) {
                                    ctx.fillStyle = "#8A8A8A"; ctx.font = "13px " + Tema.fuente
                                    ctx.fillText("✕", x, y0 - 16)
                                    continue
                                }
                                const pc = (afin[s] + f) % 12
                                const esRaiz = pc === v.raiz
                                if (f === 0) {
                                    ctx.strokeStyle = esRaiz ? Tema.acento : "#E4E4E4"; ctx.lineWidth = 2
                                    ctx.beginPath(); ctx.arc(x, y0 - 16, 6, 0, Math.PI * 2); ctx.stroke()
                                } else if (!(cejilla && f === min)) {
                                    const y = y0 + (f - base + 0.5) * dy
                                    ctx.fillStyle = esRaiz ? Tema.acento : "#E4E4E4"
                                    ctx.beginPath(); ctx.arc(x, y, 9, 0, Math.PI * 2); ctx.fill()
                                }
                                // El nombre de la nota que suena, abajo.
                                ctx.fillStyle = esRaiz ? Tema.acento : "#9A9A9A"; ctx.font = "11px " + Tema.fuente
                                ctx.fillText(v.nota(pc), x, y1 + 16)
                            }
                        }
                    }

                    // El piano: dos octavas desde el Do de la raíz, con las teclas del acorde.
                    Item {
                        id: piano
                        visible: !v.guitarra
                        anchors.centerIn: parent
                        width: Math.min(parent.width - 30, 560); height: Math.min(parent.height - 30, 170)
                        readonly property int desde: Math.floor(v.info.piano[0] / 12) * 12
                        readonly property real ancho: width / 15
                        readonly property var blancas: [0, 2, 4, 5, 7, 9, 11]
                        function suena(n) { return v.info.piano.indexOf(n) >= 0 }
                        Repeater {
                            model: 15
                            Rectangle {
                                required property int index
                                readonly property int n: piano.desde + Math.floor(index / 7) * 12 + piano.blancas[index % 7]
                                x: index * piano.ancho; width: piano.ancho - 2; height: piano.height
                                radius: 3
                                color: piano.suena(n) ? Tema.acento : "#EDEDED"
                                Text { visible: piano.suena(parent.n); anchors.bottom: parent.bottom; anchors.bottomMargin: 8; anchors.horizontalCenter: parent.horizontalCenter; text: v.nota(parent.n % 12); color: "#141414"; font.family: Tema.fuente; font.pixelSize: 11; font.weight: Font.Medium }
                                MouseArea { anchors.fill: parent; onPressed: Motor.nota(parent.n, 90); onReleased: Motor.nota(parent.n, 0) }
                            }
                        }
                        Repeater {
                            model: 14
                            Rectangle {
                                required property int index
                                readonly property int grado: index % 7
                                readonly property int n: piano.desde + Math.floor(index / 7) * 12 + piano.blancas[grado] + 1
                                visible: grado !== 2 && grado !== 6
                                x: (index + 1) * piano.ancho - piano.ancho * 0.32; width: piano.ancho * 0.62; height: piano.height * 0.6
                                radius: 2
                                color: piano.suena(n) ? Qt.darker(Tema.acento, 1.15) : "#1B1B1C"
                                border.color: "#000000"
                                Text { visible: piano.suena(parent.n); anchors.bottom: parent.bottom; anchors.bottomMargin: 6; anchors.horizontalCenter: parent.horizontalCenter; text: v.nota(parent.n % 12); color: "#141414"; font.family: Tema.fuente; font.pixelSize: 9 }
                                MouseArea { anchors.fill: parent; onPressed: Motor.nota(parent.n, 90); onReleased: Motor.nota(parent.n, 0) }
                            }
                        }
                    }
                }
                // Escuchar y poner en la pista.
                RowLayout {
                    spacing: 8
                    Chip { texto: v.sonarAlElegir ? "♪  Escuchar al elegir" : "Sin escuchar al elegir"; elegido: v.sonarAlElegir; onClic: v.sonarAlElegir = !v.sonarAlElegir }
                    Text {
                        id: sonido
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        color: Tema.textoApagado; font.family: Tema.fuente; font.pixelSize: Tema.letraMini
                        text: Acordes.sonido(v.guitarra) + " · doble clic en un acorde: ponerlo en la pista"
                        Timer { running: v.visible; interval: 1000; repeat: true; onTriggered: sonido.text = Acordes.sonido(v.guitarra) + " · doble clic en un acorde: ponerlo en la pista" }
                        Connections { target: v; function onGuitarraChanged() { sonido.text = Acordes.sonido(v.guitarra) + " · doble clic en un acorde: ponerlo en la pista" } }
                    }
                    Boton { text: "▶  Escuchar"; onClicked: v.escuchar() }
                    Boton { text: "Poner en la pista"; encendido: true; ayuda: "Cambia el acorde donde está el cursor, o agrega uno de un compás"; onClicked: Acordes.poner(v.cifradoDe(v.raiz, v.tipo)) }
                }
            }
        }
    }
}
