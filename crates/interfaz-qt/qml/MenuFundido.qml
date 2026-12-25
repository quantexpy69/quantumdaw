// Un fundido de la región: su forma y su largo. Sirve como menú propio (clic derecho sobre el
// fundido) y como submenú del de la región.
import QtQuick
import QtQuick.Controls
import Quantum

Menu {
    id: menu
    required property var lienzo
    property bool entrada: true
    // Como menú propio ofrece volver al de la región.
    property bool suelto: false
    property int actual: -1
    signal masOpciones()
    readonly property string cual: entrada ? "fundido-entrada" : "fundido-salida"
    title: entrada ? "Fundido de entrada" : "Fundido de salida"
    width: 230
    onAboutToShow: actual = lienzo.formaDe(entrada ? "entrada" : "salida")
    ItemForma { forma: 0; baja: !menu.entrada; actual: menu.actual === forma; onTriggered: menu.lienzo.accion(menu.cual, "forma:0") }
    ItemForma { forma: 1; baja: !menu.entrada; actual: menu.actual === forma; onTriggered: menu.lienzo.accion(menu.cual, "forma:1") }
    ItemForma { forma: 2; baja: !menu.entrada; actual: menu.actual === forma; onTriggered: menu.lienzo.accion(menu.cual, "forma:2") }
    ItemForma { forma: 3; baja: !menu.entrada; actual: menu.actual === forma; onTriggered: menu.lienzo.accion(menu.cual, "forma:3") }
    ItemForma { forma: 4; baja: !menu.entrada; actual: menu.actual === forma; onTriggered: menu.lienzo.accion(menu.cual, "forma:4") }
    MenuSeparator {}
    MenuItem { text: "Largo: medio tiempo"; onTriggered: menu.lienzo.accion(menu.cual, "tiempos:0.5") }
    MenuItem { text: "Largo: 1 tiempo"; onTriggered: menu.lienzo.accion(menu.cual, "tiempos:1") }
    MenuItem { text: "Largo: 4 tiempos"; onTriggered: menu.lienzo.accion(menu.cual, "tiempos:4") }
    MenuItem { text: "Largo: 8 tiempos"; onTriggered: menu.lienzo.accion(menu.cual, "tiempos:8") }
    MenuSeparator {}
    MenuItem { text: "Quitar el fundido"; enabled: menu.actual >= 0; onTriggered: menu.lienzo.accion(menu.cual, "quitar") }
    MenuItem { text: "Más opciones de la región…"; visible: menu.suelto; height: visible ? implicitHeight : 0; onTriggered: menu.masOpciones() }
}
