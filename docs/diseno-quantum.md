# Guía de diseño de QUANTUM

Reglas visuales de la interfaz GTK. Se inspiran en dos referencias que eligió el autor (un channel
strip analógico y un concepto de DAW plano y oscuro), pero todo se dibuja con código propio: no se
copian imágenes, íconos, textos ni marcas de nadie.

## Colores

| Uso | Color |
|---|---|
| Negro (huecos, bordes duros, rieles) | `#000000` |
| Fondo de la ventana, carriles | `#1C1C1C` |
| Paneles, barras de arriba y abajo, menús | `#282828` |
| Controles (botones, campos) | `#303030` |
| Controles al pasar el mouse | `#383838` |
| Bordes finos de controles | `#434343` |
| Texto apagado, separadores | `#555555` |
| Acento: lo elegido o encendido | `#4A7BD0` (azul sobrio, con texto blanco) |
| Acento claro: valores, brillo | `#E6ECF5` |
| Acento oscuro | `#2F5596` |

El acento fue verde menta (como la referencia) del 28 al 29-11-2026; el autor prefirió el azul.

Los colores de función no cambian, para que se reconozcan al instante: grabar rojo, mute ámbar, monitoreo
verde, automatización violeta. El color de cada pista se usa en sus regiones y en una franja de su tira o
tarjeta, nunca de fondo de los controles.

## Letra

Una sola familia: **Rubik**, en cuatro tamaños. Va dentro del programa
(`assets/fonts/rubik/Rubik-Variable.ttf`, de Light a Black) y se registra al arrancar solo para QUANTUM
(`registrar_fuente` en `main.rs`), sin instalar nada en el sistema. Es de licencia libre **SIL Open Font
License 1.1**: al distribuir QUANTUM hay que incluir `assets/fonts/rubik/OFL.txt` (por ejemplo en la carpeta
`licencias/`). Si no se pudiera cargar, se usa Noto Sans.

| Tamaño | Para |
|---|---|
| 14 px | Títulos de secciones, nombres de presets |
| 12 px | Menús, nombres y números de pistas |
| 10 px | Parámetros y sus valores, botones, marcas de la regla, marcadores |
| 9 px | Nombres de funciones, ayudas cortas |

## Formas y medidas

- Esquinas de **3 px** (4 px en lo más grande). Las perillas y los LED son redondos.
- Líneas finas: 1 px de borde, 0,5 px en las divisiones dentro de un control.
- Medidas de los elementos: 10, 12, 13, 14, 16, 20 y 26 px.
- **Todos los botones del mismo alto:** 26 px los normales, 20 px los chicos (M, S, I, R…). Nunca un botón
  más grande que su vecino.

## Controles de equipo (mixer, inspector, efectos)

Se dibujan con las funciones de `crates/interfaz-gtk/src/perilla.rs`:

- **Perilla** (`dibujar_perilla`, y `perilla` como control GTK): falda de color apagado (azul pizarra,
  verde petróleo, rojo, grafito), tapa de metal moleteada, raya blanca del valor, once puntos de escala
  que se encienden hasta el valor y, si entra, los números alrededor. Arrastrar arriba o abajo la gira
  (Mayús: fino), la rueda también, doble clic al valor por defecto.
- **Tecla** (`tecla`): rectangular, oscura con letra gris; encendida, más clara con letra blanca y una
  línea de luz de su color arriba. Todas las de una fila miden lo mismo.
- **Panel** (`panel`) y **tornillo** (`tornillo`): negro con textura fina de metal cepillado, borde y
  tornillos en las esquinas. Cada tira del mixer y la tarjeta del inspector son un panel.
- **Ranura** (`ranura`): hueco negro para inserts, envíos y salida, con un **LED** (`led`) que dice si el
  efecto está encendido.

## Dónde está

- Tema de GTK: la constante `TEMA` en `crates/interfaz-gtk/src/main.rs` (la sección «Sistema de diseño» al
  final manda sobre lo de antes).
- Lo dibujado (arreglo, mixer, piano roll) usa los mismos grises y el mismo acento.
