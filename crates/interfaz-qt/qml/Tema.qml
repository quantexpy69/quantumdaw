// El tema de QUANTUM: grises oscuros, acento naranja, Rubik, radios chicos.
pragma Singleton
import QtQuick

QtObject {
    // Fondos, del más hondo al más alto.
    readonly property color fondo: "#111111"
    readonly property color panel: "#1A1A1A"
    readonly property color barra: "#202020"
    readonly property color control: "#2A2A2A"
    readonly property color controlHover: "#313131"
    readonly property color borde: "#4A4A4A"
    // El marco de cada recuadro (más claro que el fondo) y el canal oscuro entre recuadros.
    readonly property color marco: "#3F3F44"
    readonly property color marcoClaro: "#55555B"
    readonly property color canal: "#0A0A0B"
    readonly property color linea: "#2A2A2A"
    // Texto.
    readonly property color texto: "#E4E4E4"
    readonly property color textoSuave: "#BDBDBD"
    readonly property color textoApagado: "#8A8A8A"
    // Acento naranja y sus variantes.
    readonly property color acento: "#F0862D"
    readonly property color acentoOscuro: "#B8621C"
    readonly property color acentoClaro: "#FBE3CF"
    // Funciones de las pistas.
    readonly property color grabar: "#ED423D"
    readonly property color verde: "#3FC86A"
    readonly property color amarillo: "#FFDB33"

    readonly property string fuente: "Rubik"
    readonly property int letra: 13
    readonly property int letraChica: 11
    readonly property int letraMini: 10
    readonly property int radio: 3
    readonly property int alto: 24
}
