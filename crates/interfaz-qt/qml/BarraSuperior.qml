// La barra de arriba: a la izquierda inicio, abrir y guardar; al centro el transporte (posición,
// ir al inicio, reproducir, parar, grabar, bucle, metrónomo con la cuenta de tiempos, tempo y
// compás); a la derecha la carga del audio y el vúmetro del master.
import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import Quantum

Rectangle {
    id: barra
    signal irAInicio()
    signal pedirAbrir()
    color: Tema.barra
    implicitHeight: 44

    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Tema.fondo }

    // Izquierda.
    RowLayout {
        anchors.left: parent.left
        anchors.leftMargin: 10
        anchors.verticalCenter: parent.verticalCenter
        spacing: 6
        Text {
            text: "QUANTUM"
            font.family: Tema.fuente
            font.pixelSize: 15
            font.weight: Font.DemiBold
            font.letterSpacing: 1.5
            color: Tema.acento
            Layout.rightMargin: 8
        }
        Boton { icono: "casa"; ayuda: "Inicio"; onClicked: barra.irAInicio() }
        Boton { icono: "abrir"; ayuda: "Abrir una canción (Ctrl+O)"; onClicked: barra.pedirAbrir() }
        Boton {
            icono: "guardar"
            ayuda: "Guardar (Ctrl+S)"
            enabled: Cancion.abierta
            encendido: Cancion.cambios
            onClicked: Cancion.guardar()
        }
    }

    // Centro: el transporte.
    RowLayout {
        anchors.centerIn: parent
        spacing: 6

        // Posición en compases y en tiempo.
        Rectangle {
            implicitWidth: 168
            implicitHeight: 34
            radius: Tema.radio
            color: Tema.fondo
            Column {
                anchors.centerIn: parent
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: Motor.compas
                    font.family: Tema.fuente
                    font.pixelSize: 16
                    font.weight: Font.Medium
                    font.features: { "tnum": 1 }
                    color: Tema.texto
                }
                Text {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: Motor.reloj
                    font.family: Tema.fuente
                    font.pixelSize: Tema.letraMini
                    font.features: { "tnum": 1 }
                    color: Tema.textoApagado
                }
            }
        }

        Boton { icono: "inicio"; ayuda: "Ir al inicio (Inicio)"; onClicked: Motor.irInicio() }
        Boton {
            icono: Motor.reproduciendo ? "pausa" : "reproducir"
            implicitWidth: 34
            ayuda: "Reproducir / pausa (Espacio)"
            encendido: Motor.reproduciendo
            colorEncendido: Tema.verde
            onClicked: Motor.alternarReproducir()
        }
        Boton { icono: "parar"; ayuda: "Parar (dos veces: al inicio)"; onClicked: Motor.parar() }
        Boton {
            icono: "grabar"
            ayuda: "Grabar (R)"
            encendido: Motor.grabando
            colorEncendido: Tema.grabar
            onClicked: Motor.grabar()
        }
        Boton { icono: "final"; ayuda: "Ir al final (Fin)"; onClicked: Motor.irFinal() }
        Boton {
            text: "Punch"
            ayuda: "Punch: grabar solo dentro del bucle"
            encendido: Motor.punch
            colorEncendido: Tema.grabar
            onClicked: Motor.alternarPunch()
        }
        Boton {
            text: Motor.cuenta > 0 ? ("Cuenta " + Motor.cuenta) : "Cuenta"
            ayuda: "Cuenta previa antes de grabar"
            encendido: Motor.cuenta > 0
            onClicked: menuCuenta.popup()
            Menu {
                id: menuCuenta
                Repeater {
                    model: [[0, "Sin cuenta previa"], [1, "1 compás"], [2, "2 compases"], [4, "4 compases"]]
                    MenuItem {
                        required property var modelData
                        text: modelData[1]
                        checkable: true
                        checked: Motor.cuenta === modelData[0]
                        onTriggered: Motor.ponerCuenta(modelData[0])
                    }
                }
            }
        }
        Boton {
            icono: "bucle"
            ayuda: "Bucle (L)"
            encendido: Motor.bucle
            onClicked: Motor.alternarBucle()
        }
        Boton {
            icono: "metronomo"
            ayuda: "Metrónomo (K)"
            encendido: Motor.metronomo
            onClicked: Motor.alternarMetronomo()
        }
        // La cuenta de tiempos del compás: el que suena, encendido.
        Row {
            spacing: 3
            Layout.leftMargin: 2
            Layout.rightMargin: 4
            Repeater {
                model: Math.min(Motor.numerador, 12)
                Rectangle {
                    required property int index
                    width: 6; height: 6; radius: 3
                    anchors.verticalCenter: parent.verticalCenter
                    readonly property bool suena: Motor.reproduciendo && Motor.tiempo === index
                    color: suena ? (index === 0 ? Tema.acento : Tema.texto) : Tema.borde
                }
            }
        }
        Tempo {}
        // El compás: clic para elegir.
        Boton {
            text: Motor.numerador + "/" + Motor.denominador
            ayuda: "Compás"
            implicitWidth: 52
            onClicked: menuCompas.open()
            Menu {
                id: menuCompas
                y: parent.height + 4
                Repeater {
                    model: ["2/4", "3/4", "4/4", "5/4", "6/8", "7/8", "12/8"]
                    MenuItem {
                        required property string modelData
                        text: modelData
                        onTriggered: {
                            const p = modelData.split("/")
                            Motor.ponerMetrica(parseInt(p[0]), parseInt(p[1]))
                        }
                    }
                }
            }
        }
    }

    // Derecha: carga y vúmetro.
    RowLayout {
        anchors.right: parent.right
        anchors.rightMargin: 12
        anchors.verticalCenter: parent.verticalCenter
        spacing: 10
        Text {
            visible: !Motor.audio
            text: Motor.aviso
            color: Tema.grabar
            font.family: Tema.fuente
            font.pixelSize: Tema.letraChica
        }
        Text {
            text: "CPU " + Math.round(Motor.carga * 100) + " %"
            color: Motor.carga > 0.8 ? Tema.grabar : Tema.textoApagado
            font.family: Tema.fuente
            font.pixelSize: Tema.letraMini
            font.features: { "tnum": 1 }
        }
        Vumetro { nivel: Motor.nivel; Layout.preferredWidth: 140 }
    }
}
