# QUANTUM DAW

**Estación de audio digital para grabar, editar y mezclar música.** El motor de audio está escrito en
Rust y la interfaz en Qt 6 + QML.

Desarrollo: **Ivan Cheaib — QUANTUM DAW** · [www.quantumdaw.com](https://www.quantumdaw.com) · [www.quantex.com.py](https://www.quantex.com.py)

![El arreglo y el mixer de QUANTUM DAW](capturas-qt/24-mixer-completo.png)

> **En desarrollo.** La interfaz se acaba de rehacer en Qt. Se usa y se prueba en Linux; todavía no hay
> instaladores y [faltan funciones](#lo-que-falta).

## Qué hace

### Grabar y editar
- Pistas de audio, instrumento, MIDI, video y buses, con grupos y carpetas.
- Grabación con la onda en vivo, punch, bucle, cuenta previa y **varias tomas** para armar la mejor.
- Elegir varias regiones o pistas con un recuadro, `Ctrl` o `Mayús`, y moverlas o copiarlas juntas.
- Cortar, recortar, estirar sin cambiar el tono, duplicar y fundido cruzado, con deshacer y rehacer.
- **Fundidos con curvas** y línea de volumen dentro de cada región, de audio o MIDI.
- Automatización de volumen, paneo y parámetros de los efectos, también con curvas.
- Marcadores, pista de acordes y metrónomo configurable.
- Importa WAV, FLAC, OGG, MP3, AIFF, M4A y video (el video necesita `ffmpeg`).

### Componer con MIDI
- **Piano roll** con escalas, varias regiones a la vez, probabilidad por nota y carriles de controles.
- **Secuenciador de pasos** para baterías y notas, con sonidos propios por carril.
- Generadores de progresiones, bajos, ritmos euclídeos y rellenos de batería; grooves y variaciones.
- 16 efectos MIDI, entre ellos escala, eco, redoble, rasgueo y modulador.
- **Capturar MIDI**: recupera lo último que tocaste aunque no estuvieras grabando.
- Teclados y controladores USB que se conectan sin reiniciar, y salida a sintetizadores externos.
- **Acordes** con círculo de quintas y su posición en la guitarra y el piano, con escucha previa.

![Acordes con círculo de quintas y diapasón de guitarra](capturas-qt/49-acordes-guitarra.png)

### Mezclar
- Mixer de consola con inserts, envíos, buses y ruteo.
- 29 efectos propios: ecualizadores, compresores, reverb, delay, saturación, afinación
  automática, limpieza de voz, modulación y limitador, con analizador en vivo.
- Medición de loudness (LUFS), true peak y correlación en el Master.
- **Exportar** la mezcla o cada pista por separado en WAV, FLAC, MP3 u OGG: toda la canción, el bucle
  o un rango.
- **Plugins VST3, VST2 y LV2**, efectos e instrumentos.

### Instrumentos y herramientas
- Sintetizador propio y un catálogo de librerías libres (pianos, baterías, bajos, cuerdas, vientos…) que
  se descargan desde el programa; cada una conserva su licencia.
- Ventana de cada librería con sus instrumentos, sus controles y un teclado que muestra lo que suena.
- **Separar en pistas con IA**: divide un audio en voz, batería, bajo y otros (4 partes), o también
  guitarra y piano (6 partes). Corre en tu computadora; solo descarga el modelo la primera vez.
- **Convertir audio en MIDI**: clic derecho en un audio y las notas de una melodía, unos acordes o una
  batería quedan en una pista MIDI nueva, listas para corregir en el piano roll.

![El secuenciador de pasos bajo el arreglo](capturas-qt/47-patron-probabilidad-y-condicion.png)

## Lo que falta

- Matizar (edición de voz nota por nota) y Sync (igualar voces).
- Partitura, importar y exportar archivos MIDI, y autoguardado.
- Instaladores para Linux, Windows y macOS con la interfaz nueva. Los de `packaging/` y GitHub Actions
  todavía arman la anterior.

El avance de cada etapa está en [docs/roadmap-gtk.md](docs/roadmap-gtk.md).

## Instalar en Linux desde el código

En Ubuntu o Debian, primero las dependencias:

```bash
sudo apt install build-essential clang pkg-config curl git libasound2-dev liblilv-dev \
  qt6-base-dev qt6-declarative-dev qml6-module-qtquick-controls qml6-module-qtquick-dialogs \
  qml6-module-qtquick-layouts qml6-module-qtquick-window
```

Después:

```bash
git clone https://github.com/quantexpy69/quantumdaw.git
cd quantumdaw
./install.sh
```

`install.sh` instala Rust dentro de la carpeta del proyecto si hace falta, compila y deja **QUANTUM DAW**
en el menú de aplicaciones, sin `sudo`. Vuelve a ejecutarlo para actualizar. Se usa con Qt 6.10; no se
probó con versiones anteriores ni en otras distribuciones.

Opcional: `ffmpeg`, para importar video.

## Atajos principales

| Acción | Atajo |
|---|---|
| Reproducir / pausa · grabar | `Espacio` · `R` |
| Ir al inicio · ir al final | `Inicio` · `Fin` |
| Bucle · metrónomo | `L` · `K` |
| Puntero · cuchilla · goma · rango | `1` · `2` · `3` · `4` |
| Elegir todas las regiones | `Ctrl+A` |
| Cortar · copiar · pegar · duplicar · borrar | `Ctrl+X` · `Ctrl+C` · `Ctrl+V` · `Ctrl+D` · `Supr` |
| Deshacer · rehacer | `Ctrl+Z` · `Ctrl+Mayús+Z` |
| Pista de audio · de instrumento | `Ctrl+T` · `Ctrl+Mayús+T` |
| Importar · exportar · abrir · guardar | `Ctrl+Mayús+I` · `Ctrl+E` · `Ctrl+O` · `Ctrl+S` |
| Navegador · inspector · mixer | `B` · `I` · `Ctrl+M` |

Se cambian en **Configuración → Atajos de teclado…**

## Cómo se guarda cada canción

Cada canción es una carpeta con todo lo suyo, por defecto en `~/Documentos/Quantum DAW/`:

```
Mi canción/
├── Mi canción.qtm   pistas, regiones, mezcla, efectos, automatización, acordes…
├── Audio Files/     grabaciones e importaciones
├── Video/           videos importados
├── Rendered/        lo que exportas
└── Backups/         las 20 últimas copias, una por cada vez que guardas
```

Las librerías de instrumentos se guardan una sola vez en `~/.local/share/quantum-daw` y las preferencias en
`~/.config/quantum-daw`.

## Desarrollo

```bash
cargo run --release -p interfaz-qt
cargo test --release -p engine -p nucleo -p project
```

- `crates/engine`: motor en tiempo real, efectos, sintetizador, sampler y plugins.
- `crates/nucleo`: la lógica que no depende de la interfaz (edición, tomas, acordes, generadores…).
- `crates/project`: el formato de las canciones.
- `crates/interfaz-qt`: la interfaz actual, en Qt 6 + QML con [cxx-qt](https://github.com/KDAB/cxx-qt).
- `crates/app`, `crates/interfaz` y `crates/interfaz-gtk`: interfaces anteriores, solo como referencia.

---

© 2026 Ivan Cheaib — QUANTUM DAW. Código disponible bajo la [Business Source License 1.1](LICENSE): puedes leerlo, compilarlo, modificarlo y usar Quantum DAW para cualquier trabajo, incluido hacer y vender música; lo que no se permite es vender o distribuir el programa (o uno derivado) como producto o servicio. Cada versión pasa a [MPL-2.0](https://mozilla.org/MPL/2.0/) cuatro años después de publicarse, y las versiones hasta la 0.13.2 siguen bajo MPL-2.0. Los plugins QUANTUM Pro son propietarios: su código no está en este repositorio y se venden en [quantumdaw.com](https://www.quantumdaw.com); quien compila este código obtiene el DAW sin ellos. Los instrumentos de terceros conservan sus propias licencias; la fuente musical Bravura es de Steinberg bajo SIL Open Font License 1.1 (`assets/fuentes/OFL-Bravura.txt`). QUANTUM Voz Limpia usa [nnnoiseless](https://github.com/jneem/nnnoiseless) (derivado de RNNoise de Xiph.Org y Jean-Marc Valin) bajo licencia BSD de 3 cláusulas (`assets/licencias/BSD-nnnoiseless.txt`). Convertir audio en MIDI usa el modelo [Basic Pitch](https://github.com/spotify/basic-pitch) de Spotify bajo licencia Apache 2.0 (`assets/licencias/basic-pitch.txt`).
