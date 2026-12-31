# Roadmap: la interfaz de QUANTUM en GTK 4

Plan para rehacer la interfaz de QUANTUM con **Rust + GTK 4** (gtk4-rs), sin perder nada de lo que
hoy hace la interfaz de Slint y sin dejar nunca de tener un DAW que funcione.

- **Estado:** etapa 0 en curso (ver «Avance» al final).
- **Rama sugerida:** `interfaz-gtk`, a partir de `interfaz-nueva`.
- **Regla de oro:** la interfaz de Slint (`quantum-nuevo`) sigue siendo la que se instala hasta que
  la de GTK la iguale en todo (etapa 8). Las dos conviven en el repositorio mientras tanto.

---

## 1. Por qué GTK

| Tema | Slint (hoy) | GTK 4 |
|---|---|---|
| Créditos | La licencia gratuita exige mostrar el crédito de Slint en la app (o pagar, o usar GPL). | Ninguno dentro de la app. |
| Licencia | Royalty-free con atribución / GPL / comercial. | gtk4-rs: MIT. GTK, GLib, Pango, GDK: LGPL 2.1+. Cairo: LGPL/MPL. Permite software cerrado si se enlaza de forma dinámica. |
| Dibujo | Software (el de GPU dibujaba mal el texto en NVIDIA X11). Límite de 32 767 px por rectángulo, que ya causó cierres. | GSK con GPU (OpenGL/Vulkan) y respaldo Cairo. Sin ese límite práctico. |
| Wayland | winit 0.30 no recibe archivos soltados en Wayland: hoy se fuerza X11. | Nativo, también arrastrar y soltar (`DropTarget`). |
| Varias ventanas y pantallas | Posible, con límites (tema, captura). | Nativo (`gtk::Window`). |
| Accesibilidad, IME, portapapeles, diálogos | Parcial (usamos `rfd` para los diálogos). | Completo (`FileDialog`, AT-SPI, métodos de entrada). |
| Multiplataforma | Linux, Windows y macOS. | Linux excelente. Windows bien (más peso al instalar). macOS funciona, con menos integración nativa. |

**Obligaciones de la LGPL** (no son créditos en pantalla):

- Enlazar GTK de forma **dinámica**, que es lo normal con gtk4-rs.
- En Windows y macOS, donde se distribuyen las bibliotecas de GTK junto a QUANTUM:
  - incluir el texto de la LGPL y los avisos de copyright en la carpeta del programa (por ejemplo `licencias/`);
  - permitir que el usuario cambie esas bibliotecas por otras versiones, cosa que el enlace dinámico ya cumple.
- En Linux GTK viene con el sistema: no hay que distribuir nada.
- **No usar libadwaita** como base visual: es LGPL igual, pero da aspecto «GNOME», que no queremos en Windows y macOS. El aspecto lo da nuestro propio CSS (ver §4.4).

---

## 2. Qué se conserva y qué se rehace

- **Se conserva sin tocar:**
  - `crates/engine`: audio, DSP, efectos, plugins, MIDI, IA de separación, Sync, Opto, EQ, etc.
  - `crates/project`: formato de canción y exportación.
- **Se separa (etapa 0):** la lógica de la interfaz que no es de Slint pasa a un crate nuevo `crates/nucleo`. Hoy vive mezclada en `crates/interfaz`: `main.rs` tiene 7 223 líneas, unas 218 llamadas a la ventana de Slint, y 35 módulos más. Las dos interfaces van a usar este núcleo.
- **Se rehace:** todo lo visual, que hoy son unas 11 100 líneas de `.slint` en 18 archivos, más el cableado de eventos y la actualización de vistas.

Volumen estimado de la interfaz nueva: entre 15 000 y 20 000 líneas de Rust. Los widgets propios dibujados a mano (arreglo, ondas, mixer, editores) son la mayor parte.

---

## 3. Arquitectura nueva

```
crates/
  engine/          (igual)
  project/         (igual)
  nucleo/          NUEVO: estado de la canción y lógica de edición, sin interfaz
  interfaz/        Slint (la actual), usa nucleo; se borra en la etapa 8
  interfaz-gtk/    NUEVO: binario `quantum-gtk`, usa nucleo
    src/
      main.rs            arranque, gtk::Application, ventana principal
      app/               acciones (gio::SimpleAction), atajos, menús (gio::Menu)
      tema/              CSS con los colores de QUANTUM, íconos SVG, fuentes
      widgets/           widgets propios (subclases de gtk::Widget con snapshot)
        arreglo/         regla, carriles globales, pistas, regiones, automatización
        onda.rs          texturas de onda por nivel de zoom (gdk::MemoryTexture)
        perilla.rs, fader.rs, medidor.rs, deslizador.rs
        mixer/           tiras, inserts micro, envíos, buses
        dispositivos/    tarjetas, editor de EQ, editor de dinámica, Voz Limpia
        pianoroll.rs, partitura.rs, afinacion.rs, espectro.rs
      ventanas/          Master, Sync, separador, metrónomo, importar, exportar, preferencias…
      vivo.rs            refresco a 30–60 fps (glib::timeout / tick callback)
      captura.rs         capturas PNG sin pantalla para revisar el diseño
```

### 3.1 El núcleo (`nucleo`)

- **`Estado`** sin tipos de interfaz:
  - pistas, regiones, selección, historial (`paso`/`gesto`), canción y ajustes;
  - acordes, tempo, secciones;
  - automatización, controles MIDI (MIDI Learn) y grabación;
  - importar, separar con IA, masterización, Sync, presets y afinación.
- **Vistas como datos puros:** en vez de `ModelRc`, cada módulo devuelve `struct`s simples que cada interfaz convierte a sus widgets. Por ejemplo `RegionVista`, `CanalVista`, `DispositivoVista`, `CancionMaster`.
- **Avisos:** los hilos (decodificar, separar, exportar, igualar) siguen usando canales (`mpsc`). La interfaz los revisa en su temporizador.
- **Pruebas:** las 27 de la interfaz que no son visuales pasan al núcleo. La interfaz de Slint sigue funcionando igual: es la prueba de que la separación no rompió nada.

### 3.2 Modelo de hilos

- GTK corre en el hilo principal. El motor ya es *lock-free* (atómicos, `ArcSwap`, colas `rtrb`), así que no cambia nada.
- **Refresco en vivo** (medidores, cursor, visores, aguja del Opto, ondas que se graban):
  - `widget.add_tick_callback` en los widgets animados, sincronizado con la pantalla;
  - `glib::timeout_add_local(33 ms)` para el resto.
- **Hilos de trabajo:** `glib::MainContext::spawn_local` con `async-channel` reemplaza el sondeo de canales donde convenga.

### 3.3 Dibujo de lo pesado

- **Arreglo, mixer y editores:** widgets propios que dibujan en `snapshot()` con GSK, con la GPU.
  - Solo se dibuja lo visible, y las ondas como texturas.
  - Nada de miles de widgets hijos: una región **no** es un widget, es un rectángulo dibujado.
- **Ondas:** picos precalculados (como hoy `AudioBuf::peaks`) y luego texturas por región y nivel de zoom, en un caché LRU. Una onda cambia solo al editar o grabar.
- **Texto:** Pango, con la fuente Noto Sans incluida. Bravura para la partitura.
- **Respaldo:** si una máquina no tiene GPU, GSK usa Cairo y todo sigue funcionando.

---

## 4. Decisiones técnicas

1. **Versiones:** GTK ≥ 4.12 (Ubuntu 24.04 trae 4.14), crate `gtk4` 0.9 con la característica `v4_12`, y `glib`, `gio`, `gdk4`, `gsk4`, `pango`, `graphene` de la misma familia.
2. **Diálogos:** `gtk::FileDialog`, que reemplaza `rfd`. Sigue existiendo el modo `QUANTUM_SIN_DIALOGOS` para pruebas.
3. **Menús y atajos:**
   - barra de menús con `gio::Menu` y `PopoverMenuBar`;
   - acciones `app.*` y `win.*`, con atajos por `set_accels_for_action` y `ShortcutController`;
   - los mismos atajos de hoy: V, C, E, U, P, N, L, F, K, B, I, D, X, Ctrl+Z, etc.
4. **Tema:**
   - un CSS propio con los colores de `tema.slint` (fondo degradado, vidrio translúcido, acento, colores de pista y medidores);
   - modo oscuro siempre; los íconos SVG actuales se reutilizan.
5. **Arrastrar y soltar:**
   - archivos desde el sistema con `DropTarget`, `gdk::FileList`, en Wayland y X11;
   - dentro del DAW, con `DragSource` o con eventos propios del widget de arreglo.
6. **Ventanas de plugins:**
   - las nuestras son `gtk::Window` aparte (como hoy con ⧉);
   - las de VST3, VST2 y LV2 siguen siendo ventanas nativas propias, como ahora en `plugins.rs`. GTK 4 no incrusta ventanas ajenas, y no hace falta.
7. **Wayland:**
   - se elimina la línea que forzaba X11 (`WAYLAND_DISPLAY`) y el renderizador por software forzado;
   - los VST con ventana X11 siguen funcionando con XWayland.
8. **Capturas para revisar el diseño:** `QUANTUM_CAPTURA=archivo.png`.
   - La ventana se dibuja con `gtk::WidgetPaintable` y el renderizador de GSK, y se guarda como PNG.
   - En una máquina sin pantalla corre con `GDK_BACKEND=broadway` o bajo Xvfb.
   - Se mantienen los paneles de captura actuales (`mixer`, `dinamica`, `master`, `sync`…).

---

## 5. Etapas

Cada etapa termina con un binario `quantum-gtk` que se puede abrir y probar, una lista de qué probar
y capturas. Las horas son esfuerzo de desarrollo estimado; el calendario depende de cuántas sesiones
se le dediquen.

### Etapa 0 — Preparar el terreno (≈ 1 semana)

- Crear `crates/nucleo` y mudar la lógica sin interfaz:
  - `historial`, `cancion`, `proyecto`, `importar`, `secciones`, `asistente`, `tono`;
  - `separar`, `masterizacion`, la lógica de `sync_voces`, `controles` y la lógica de `efectos` (textos de valores, perillas, presets);
  - `grabacion`, `midi`, `afinar` y `librerias`.
- Convertir las funciones `vista_*` en productoras de datos puros. El adaptador a Slint queda en `crates/interfaz`.
- Crear `crates/interfaz-gtk` con una ventana vacía y compilarlo en Linux, Windows y macOS: compilación en CI y paquete mínimo.
- **Listo cuando:**
  - la interfaz de Slint funciona igual que antes y pasan todas las pruebas;
  - `quantum-gtk` abre una ventana con el tema de QUANTUM en los tres sistemas.

### Etapa 1 — Esqueleto y transporte (≈ 1 semana)

- Ventana principal con:
  - barra de menús (Archivo, Editar, Pista, Ver, Transporte, Ayuda);
  - barra superior: logo, vistas Arreglo/Mixer/Master, transporte, herramientas, rejilla, zoom, tiempo, compás con metrónomo, BPM, métrica y paneles;
  - barra de estado y paneles laterales vacíos (inspector y navegador).
- Atajos de teclado, más abrir, guardar y guardar como.
- Diálogo de cerrar sin guardar (guardar, no guardar, cancelar). El cierre real del programa ya funciona.
- Pantalla de arranque y bienvenida: recientes, nuevo y demo.
- Tempo: escribirlo, arrastrarlo o elegirlo con clic derecho. Métrica.
- Responsivo desde el inicio: la barra se compacta en ventanas angostas.
- **Listo cuando:** abre y guarda canciones, reproduce, para y graba con la barra, y el metrónomo suena.

### Etapa 2 — El arreglo (≈ 3 semanas, la más importante)

- Widget propio `Arreglo`:
  - regla con compases y tiempos, más loop (arrastrar, encender o apagar con doble clic);
  - carriles globales: Acordes, Tempo (tramos, arrastrar BPM) y Arreglo (secciones: duplicar, mover y borrar con *ripple*);
  - cabeceras de pista: número, nombre editable, M, S, grabar, I (monitor), A (automatización), entrada, volumen, color, Dim;
  - cabeceras que se arrastran para mover pistas, con su menú de clic derecho (incluye MIDI Learn, Sync, subir y bajar);
  - regiones de audio con onda (texturas) y regiones MIDI con notas.
- Edición de regiones:
  - elegir, recuadro, mover (también a otra pista), copiar con Ctrl;
  - recortar bordes, estirar, dividir con la cuchilla, borrar con la goma, silenciar;
  - fundidos de entrada y salida, fundido cruzado al juntar, raya de ganancia.
- Rejilla e imán, zoom con Ctrl+rueda, rueda configurable, alto de pista (ideal 92 px), escala de onda.
- Automatización:
  - carril de volumen, panorama o tono, con puntos (agregar, mover, borrar);
  - lápiz (P) y modo Escribir con la perilla MIDI;
  - curvas de tono en las regiones de audio.
- Cursor y seguimiento: seguir la reproducción y saltar donde se graba, para no perder la grabación de vista.
- Ondas que crecen mientras se graba.
- Soltar archivos de audio desde el sistema: a una pista o a una pista nueva, en el lugar donde se sueltan.
- Deshacer y rehacer con el historial del núcleo.
- **Listo cuando:**
  - se puede grabar, importar y editar una canción completa solo con la interfaz GTK;
  - 60 fps con 30 pistas y zoom alto, sin el límite de tamaño que cerraba la de Slint.

### Etapa 3 — Mixer e inspector (≈ 2 semanas)

- Vista Mixer:
  - tiras con fader, panorama, medidores con pico y M/S/grabar;
  - entrada y salida, envíos a buses, master;
  - vista micro de los inserts, con barras deslizables por parámetro, «Efectos abiertos» y Dim Solo con su nivel en dB.
- Panel inferior Mixer en el arreglo (X), con alto ajustable.
- Inspector: nombre, salida, envíos, fase, retardo, transponer, velocidad, automatización (Leer/Escribir/Apagada) y control MIDI (Aprender/Olvidar).
- MIDI Learn en faders, panoramas y parámetros de efectos.
- **Listo cuando:** se puede mezclar una canción completa (buses, envíos, master) y las perillas del A-49 mueven lo aprendido.

### Etapa 4 — Efectos y plugins (≈ 3 semanas)

- Panel Dispositivos (D):
  - cadena de tarjetas: encender, quitar, mover, copiar, pegar cadena, presets, restablecer;
  - las tarjetas se ajustan al ancho del panel.
- Tarjeta genérica: perillas por parámetro con texto de valor, doble clic para restablecer y rueda.
- Editores propios:
  - **QUANTUM EQ:** curva, nodos, piano, analizador antes y después, M/S, bandas dinámicas con la curva viva, auto ganancia y escala;
  - **Compresor y QUANTUM Opto:** aguja con inercia, curva de transferencia con el punto, historial, Comprimir/Limitar;
  - **Voz Limpia:** espectrograma en vivo;
  - **Curves, Tune, Pro** y el resto de los nativos.
- Navegador de efectos: categorías, búsqueda, vista previa que se puede probar antes de agregar, y Sync en el grupo Voz.
- Cualquier plugin en ventana aparte (⧉), que se puede mover a otra pantalla.
- VST3, VST2 y LV2: escaneo, catálogo y ventana propia del plugin; instrumentos de plugin.
- **Listo cuando:** todos los efectos nativos y los plugins se agregan, se editan y suenan igual que en Slint, con los presets.

### Etapa 5 — Editores (≈ 3 semanas)

- Piano roll: notas (agregar, mover, alargar, velocidad), rejilla, teclado que suena y regiones MIDI nuevas.
- Partitura, con Bravura.
- Afinación de voz: notas, arrastrar al semitono, dibujar el tono, enderezar, vibrato, sibilancias y escuchar.
- Espectro: reparación por zonas (bajar, borrar, reparar), zoom y escuchar.
- Asistente de acordes: sugerencias por complejidad, escuchar y poner.
- Teclado MIDI en pantalla y teclados externos, con la etiqueta de su entrada.
- **Listo cuando:** cada editor hace lo mismo que su versión en Slint, con sus atajos.

### Etapa 6 — Ventanas y herramientas (≈ 2 semanas)

- **Master:** canciones, ganancia y pausa, línea de tiempo, objetivos de entrega, LUFS (momentáneo, corto, integrado), true peak, LRA, correlación, historial, igualar, cadena de master y exportar el disco.
- **QUANTUM Sync** en su ventana:
  - guía y pistas a igualar, Tiempo/Tono/Volumen/Margen;
  - alcance: toda la pista, parte marcada o loop;
  - ondas Guía/Antes/Igualado con cabeceras para escuchar, «con la guía», zoom y cursor.
- Separador con IA (motores procesador y GPU, instalar desde la app, instrumentos con color y dibujo, avance y cancelar).
- Metrónomo y batería: modos, 15 estilos × 5 variaciones, patrón propio y renderizar.
- Importar con modos de reparto y nombres de pista.
- Exportar: WAV, FLAC, MP3, OGG, stems y la cola. Exportar a REAPER y a Ardour.
- Preferencias: audio (dispositivo, frecuencia, búfer), autoguardado, rueda del mouse, carpetas.
- Librerías de instrumentos: catálogo, descargar e instalar, instrumentos sampleados.
- Pista de video.
- **Listo cuando:** cada ventana funciona y se puede mover a otra pantalla cuando corresponde.

### Etapa 7 — Paridad, rendimiento y empaquetado (≈ 2 semanas)

- Repasar la lista de paridad (§6) completa, punto por punto.
- **Rendimiento:**
  - 60 fps al reproducir con medidores;
  - CPU de la interfaz por debajo del 5 % en reposo y del 15 % reproduciendo (la de Slint por software está en ~14 %);
  - abrir una canción de 30 pistas en menos de 2 s.
- **Paquetes:**
  - **Linux:** binario que usa el GTK del sistema, `install.sh` actualizado y Flatpak con el runtime de GNOME (opcional).
  - **Windows:** GTK de gvsbuild o MSYS2 junto al `.exe`, instalador (`packaging/windows`) y carpeta `licencias/` con la LGPL.
  - **macOS:** `.app` con las bibliotecas de GTK dentro (bundle propio o `gtk-mac-bundler`), firma y notarización, y licencias.
- **Listo cuando:** los paquetes de los tres sistemas instalan y abren QUANTUM GTK en máquinas limpias.

### Etapa 8 — Cambio y retiro de Slint (≈ 2–3 días)

- `install.sh` y los paquetes instalan `quantum-gtk` como `quantum-daw`.
- Una versión con las dos interfaces disponibles (`quantum-daw --slint`), por si hace falta volver.
- Después: borrar `crates/interfaz`, `slint`, `slint-build`, `rfd` y el crédito de Slint de la app.
- **Listo cuando:** ya nadie usa la interfaz de Slint y el repositorio no depende de ella.

**Total estimado:** de 17 a 19 semanas de desarrollo. Desde la etapa 2 en adelante ya se puede usar
QUANTUM GTK para el trabajo diario en partes: grabar y editar primero, mezclar después.

---

## 6. Lista de paridad (todo lo que la interfaz de Slint hace hoy)

Se marca ✅ cuando la versión GTK lo hace igual o mejor.

- **Canción**
  - [ ] Nueva, abrir, guardar, guardar como, recientes y autoguardado.
  - [ ] Cerrar preguntando si guardar (guardar / no guardar / cancelar).
  - [ ] Demo, bienvenida y arranque.
- **Transporte**
  - [ ] Play, stop, grabar, inicio, final, loop y seguir.
  - [ ] Cuenta previa, metrónomo (clic y batería), tempo (escribir, arrastrar, lista) y métrica.
- **Arreglo**
  - [ ] Pistas de audio, instrumento, bus y video.
  - [ ] Renombrar, duplicar, color, mover arrastrando, subir y bajar, alto ideal.
  - [ ] Regiones: mover, copiar, recortar, estirar, dividir, borrar, silenciar, fundidos, fundido cruzado y ganancia.
  - [ ] Acordes, Tempo, Arreglo (secciones con *ripple*) y rejilla con imán.
  - [ ] Automatización (puntos, lápiz, Escribir con MIDI) y curva de tono en audio.
  - [ ] Soltar archivos desde el sistema e importar (mp3, mpeg, wav, flac, ogg, m4a, aiff…).
  - [ ] Grabación con onda en vivo y vista que sigue la grabación.
- **Mixer**
  - [ ] Faders, panorama, medidores, M/S, entradas y salidas, envíos y buses, master.
  - [ ] Inserts en vista micro con barras, Dim Solo y MIDI Learn.
- **Inspector**
  - [ ] Pista (fase, retardo, transponer, velocidad), automatización Leer/Escribir/Apagada y control MIDI.
- **Efectos**
  - [ ] Cadena, presets, copiar y pegar cadena, ventana aparte.
  - [ ] EQ (con bandas dinámicas), Compresor, Opto y Voz Limpia con sus editores.
  - [ ] Todos los nativos y los Pro.
  - [ ] VST3, VST2 y LV2 con su ventana; instrumentos de plugin.
- **Editores**
  - [ ] Piano roll, partitura, afinación, espectro y asistente de acordes.
- **Herramientas**
  - [ ] Master (LUFS, objetivos, exportar disco).
  - [ ] Sync (ondas, escucha, alcance).
  - [ ] Separador IA (CPU y GPU).
- **Otros**
  - [ ] Exportar audio y stems, REAPER, Ardour.
  - [ ] Preferencias de audio, librerías de instrumentos y teclados MIDI.
- **Interfaz**
  - [ ] Responsiva, ventanas en otras pantallas, Wayland nativo, capturas PNG para revisar el diseño.

---

## 7. Riesgos y cómo se manejan

| Riesgo | Manejo |
|---|---|
| Separar el núcleo rompe la interfaz actual | La etapa 0 se hace con la interfaz de Slint funcionando y todas las pruebas pasando en cada paso. |
| Rendimiento del arreglo con muchas pistas | Widget propio con dibujo solo de lo visible y ondas como texturas en caché; medir desde la etapa 2. |
| GTK en Windows y macOS (peso, aspecto, empaquetado) | CI en los tres sistemas desde la etapa 0; CSS propio (no Adwaita); probar los paquetes temprano. |
| Ventanas de VST en Wayland | Siguen como ventanas X11 propias (XWayland); igual que hoy. |
| Diferencias de comportamiento entre las dos interfaces | Lista de paridad (§6) y las mismas capturas de revisión en las dos. |
| El trabajo se hace largo | Cada etapa deja algo usable; Slint sigue instalado hasta la etapa 8. |

---

## 8. Cómo se trabaja cada etapa

1. Rama propia desde `interfaz-gtk`, con un commit por funcionalidad.
2. Compilar y pasar todas las pruebas (`cargo test -p engine -p nucleo -p interfaz -p interfaz-gtk`).
3. Capturas PNG de lo nuevo en `capturas-novedades/`.
4. Instalar `quantum-gtk` en paralelo a `quantum-daw` (no lo reemplaza hasta la etapa 8).
5. Lista de qué probar en la app real.

---

## 9. Funciones profesionales

Funciones de trabajo diario de un estudio profesional, pedidas el 28-11-2026. Se usan otros DAW como
referencia de qué hace falta, pero los nombres, el diseño y el código son propios.

El estado sale de revisar el código (`crates/engine`, `crates/nucleo`, `crates/interfaz-gtk`) el
28-11-2026: ✅ hecho · 🟡 parcial · ⬜ falta.

### 9.1 Resumen

| # | Función | Estado | Fase |
|---|---|---|---|
| 1 | Uso de los núcleos con una canción pesada | 🟡 medido; buses en paralelo; faltan los 10 min sin cortes | A |
| 2 | Modos de edición: libre, rejilla, shuffle y spot | ✅ los cuatro (falta probarlos a mano) | A |
| 3 | Herramienta inteligente | ✅ rango, mover y fundido cruzado (falta probarla a mano) | A |
| 4 | Editor MIDI con velocidades | ✅ carril de velocidades (falta probarlo a mano) | A |
| 5 | Grabación con muchas entradas a la vez | 🟡 cada pista a su WAV mientras graba; falta reproducir desde el disco | B |
| 6 | Punch-in y punch-out sobre un rango | ✅ (falta probarlo con una interfaz) | B |
| 7 | Playlists de pista y comping de tomas (audio y MIDI) | ✅ (falta probarlo a mano) | B |
| 8 | Mixer de estilo consola (10 inserts y 10 envíos) | ✅ envíos pre/post y encendido; faltan ganancia y filtro arriba y el ancho de tira | C |
| 9 | Automatización de volumen, panorama y parámetros de efectos | ✅ con puntos; falta escribir en vivo y los modos Tocar/Mantener | C |
| 10 | Pistas carpeta con bus | ✅ (faltan carpetas dentro de carpetas) | C |
| 11 | Efectos MIDI: arpegiador, acordes y escalar la velocidad | ✅ faltan presets y seguir la pista de acordes | D |
| 12 | Estirar el tiempo del audio sin regrabar | ✅ marcadores a mano, cuantizar y seguir el mapa de tempo | E |
| 13 | Edición de afinación por nota | ✅ tono, tiempo, largo, cortar y unir, volumen y formantes, escuchar, guardado y corregir a los acordes o la tonalidad | E |
| 14 | Audio a MIDI | ✅ melodía, ritmo y acordes, con vista previa y sensibilidad | E |

**Orden de las fases:**

- **A — Medir y editar más rápido.** No cambia el formato de la canción. La medición de los núcleos va
  primero porque todo lo que sigue agrega carga.
- **B — Grabar como en un estudio.** Necesita campos nuevos en el formato (tomas y playlists).
- **C — Mezcla.** Terminar el mixer y llevar la automatización a los efectos.
- **D — MIDI creativo.** Un lugar nuevo en la cadena de la pista, antes del instrumento.
- **E — Audio avanzado.** Lo más pesado en procesamiento; se apoya en el análisis que ya existe.

Dentro de cada fase, las funciones se pueden hacer en cualquier orden.

### 9.2 Fase A — Medir y editar más rápido

**1. Uso de los núcleos con una canción pesada** 🟡 — medido el 28-11-2026 (ver «Avance: medición de los núcleos»)

- **Hay:**
  - `crear_hilos` (`crates/engine/src/lib.rs`) arma un grupo de hilos con prioridad de tiempo real,
    uno por núcleo, hasta 8 (`nucleos_audio`).
  - En cada bloque, las pistas que no reciben nada de otras se procesan a la vez con `par_iter`, hasta
    el final de sus efectos. No entran en paralelo: buses, pistas con envíos o sidechain que les
    llegan, salidas de un sampler y el clic.
  - `carga` mide el tiempo de cada bloque sobre lo que dura, y se ve en la barra de transporte.
- **A revisar:**
  - Si `node.salida.try_lock()` falla, esa pista suena en silencio en ese bloque: es un corte posible.
  - Los buses y la cadena del Master van en un solo hilo: con muchos buses pesados, un núcleo hace
    todo el trabajo.
  - No se sabe cuánto trabaja cada hilo, ni cuántos bloques llegaron tarde.
- **Falta:**
  - Una canción de prueba pesada, que se arma sola: 64 pistas de audio y 32 de instrumento, con EQ,
    compresor y reverb en cada una, 8 buses con envíos y una cadena de master.
  - Un modo de medición: carga promedio y pico, bloques tarde y tiempo de cada hilo, con 1, 2, 4 y 8
    núcleos, y búferes de 64, 128 y 256.
  - Ajustes según lo medido. Por ejemplo, repartir las pistas pesadas primero, procesar los buses
    independientes también en paralelo, y no perder el audio de una pista si el bloqueo falla.
- **Listo cuando:**
  - la canción de prueba suena 10 minutos sin cortes, con búfer de 128 a 48 kHz;
  - con 8 núcleos, la carga baja al menos a la mitad que con uno;
  - ningún hilo trabaja más del doble que el promedio;
  - el informe queda en «Avance», con los números de cada prueba.

**2. Modos de edición** ✅ — hecho el 28-11-2026 (ver «Avance: fase A, edición»)

- **Hay:**
  - Libre (imán apagado) y rejilla (imán, N), con `ajustar` en `arreglo.rs`.
  - Cuantizar regiones (Q).
  - Borrar un rango corta las regiones en los bordes, pero no corre lo que sigue.
- **Falta:**
  - Un selector de modo en la barra de herramientas, con atajo: Libre · Rejilla · Shuffle · Spot.
  - **Shuffle:** mover, borrar o recortar una región empuja a las que le siguen en la pista, sin dejar
    huecos ni encimarlas.
  - **Spot:** al soltar una región (o con doble clic y un atajo) se escribe su inicio exacto: compás,
    tiempo y tick, o minutos y segundos con milisegundos, o muestras.
- **Listo cuando:**
  - los cuatro modos se eligen desde la barra y con atajo, y el modo se guarda con la canción;
  - en shuffle, borrar o acortar una región cierra el hueco y alargarla corre las siguientes;
  - en spot, la región queda en el lugar escrito, hasta la muestra;
  - todo se deshace con un solo Ctrl+Z y funciona con grupos de edición vinculada.

**3. Herramienta inteligente** ✅ — hecho el 28-11-2026

- **Hay:** con el puntero, la acción ya depende de la zona de la región:
  - bordes de 5 px: recortar;
  - esquinas de arriba: fundidos;
  - esquina de abajo a la derecha: estirar;
  - línea de arriba: ganancia;
  - el resto: mover.
- **Falta:**
  - **Seleccionar un rango dentro de la región:** arrastrar en la mitad de arriba marca un rango. En la
    de abajo, se mueve.
  - **Fundido cruzado:** arrastrar sobre la unión de dos regiones juntas.
  - Que la herramienta se pueda encender o apagar, con el cursor que muestre qué va a pasar en cada
    zona.
- **Listo cuando:**
  - con la herramienta inteligente se recorta, se hace un fundido, se marca un rango y se mueve sin
    cambiar de herramienta;
  - el cursor y la ayuda dicen la acción antes de hacer clic;
  - apagada, el puntero vuelve al comportamiento de hoy.

**4. Editor MIDI con velocidades** ✅ — hecho el 28-11-2026

- **Hay:**
  - En el piano roll, la velocidad es el color y una barra dentro de cada nota, y la rueda la cambia
    (en todas las elegidas).
  - El editor de patrones tiene una fila de velocidades.
- **Falta:**
  - Un **carril de velocidades** bajo el piano roll, con un palito por nota:
    - arrastrar uno lo cambia;
    - con el lápiz se dibujan varios de un trazo;
    - una línea recta hace rampas de subida o bajada.
  - Escribir el valor exacto y ver la velocidad de la nota elegida.
  - Ajustes para las notas elegidas: más o menos, escalar, comprimir, al azar.
- **Listo cuando:**
  - las velocidades se editan una por una, dibujadas y en rampa desde el carril;
  - los cambios suenan enseguida, se deshacen y se guardan;
  - con notas encimadas (un acorde), se puede elegir cuál cambiar.

### 9.3 Fase B — Grabar como en un estudio

**5. Grabación con muchas entradas a la vez** 🟡 — avanzado el 28-11-2026 (ver «Avance: fase B»)

- **Hay:**
  - El motor abre todos los canales de la entrada del sistema (`in_channels`).
  - Cada pista elige un canal o un par (`EntradaAudio`).
  - Se graban a la vez todas las pistas armadas, con la latencia compensada y monitoreo por pista.
- **A revisar:**
  - Lo grabado queda en memoria hasta el final, con todos los canales. Con 32 entradas a 48 kHz son
    unos 6 MB por segundo: más de 20 GB en una hora.
  - La onda en vivo se calcula solo con los dos primeros canales.
- **Falta:**
  - Escribir cada pista a su WAV mientras se graba, desde otro hilo, sin tocar el hilo de audio.
  - La onda en vivo de cada pista con su propia entrada.
  - Armar varias a la vez: armar las elegidas, y asignar entradas seguidas (1, 2, 3…) a las elegidas.
  - Avisar si el disco no da abasto.
- **Listo cuando:**
  - con una interfaz de 8 entradas o más (o una entrada virtual de PipeWire con 32 canales), se graban
    32 pistas a la vez durante 30 minutos;
  - la memoria no crece con la duración;
  - no hay cortes, cada pista guarda su propio canal y su onda en vivo es la suya.

**6. Punch-in y punch-out** ✅ — hecho el 28-11-2026

- **Hay:**
  - Rango (arrastrar en un lugar vacío), loop y cuenta previa.
  - La grabación reemplaza lo que había en el tramo grabado (`vaciar_tramo`).
- **Falta:**
  - Un botón **Punch** en el transporte que use el rango (o el loop) como zona de grabación.
  - Suena desde antes del rango (pre-roll configurable) y graba solo dentro de él.
  - Opción de grabar todo y recortar al rango, por si se entra antes de tiempo.
  - Pequeños fundidos en los bordes para que no se escuche el corte.
- **Listo cuando:**
  - con Punch encendido y un rango marcado, se graba solo dentro del rango, en audio y en MIDI;
  - lo de afuera queda igual;
  - los bordes no hacen clic;
  - funciona con la cuenta previa y con varias pistas armadas.

**7. Playlists de pista y comping de tomas** ✅ — hecho el 28-11-2026

- **Hay:** nada de tomas. Una grabación nueva reemplaza el tramo (audio) o suma notas a la región
  (MIDI).
- **Falta:**
  - **Formato:**
    - cada pista con varias **playlists** (versiones completas de sus regiones, con nombre) y una
      activa;
    - cada grabación sobre algo ya grabado guarda una **toma** nueva en vez de borrar la anterior.
  - **Grabación en loop:** cada vuelta es una toma.
  - **Carriles de tomas:** se despliegan bajo la pista, una toma por carril, y cada una se puede
    escuchar sola.
  - **Comping:** marcar con un arrastre el tramo de la toma que vale.
    - La pista arma la versión final con los tramos elegidos de cada toma, con fundidos cruzados en
      las uniones.
    - Las uniones se pueden mover.
  - En MIDI, lo mismo, con regiones MIDI como tomas.
  - Acciones: nueva playlist, duplicar, cambiar el nombre, borrar, y «aplanar» (convertir el comp en
    regiones normales).
- **Listo cuando:**
  - tres vueltas de loop dejan tres tomas;
  - se arma una versión final con partes de las tres, que suena con fundidos en las uniones;
  - se puede cambiar de playlist y volver;
  - lo mismo funciona en una pista MIDI;
  - todo se guarda y se deshace;
  - las canciones viejas se abren igual.

### 9.4 Fase C — Mezcla

**8. Mixer de estilo consola** ✅ — 28-11-2026 (ver «Avance: fase C»)

- **Hay** (`crates/interfaz-gtk/src/mixer.rs`):
  - `MAX_INSERTS = 10` y `MAX_ENVIOS = 10`. El fader tiene un alto máximo (`FADER_MAX`), y el alto que
    sobra se reparte en ranuras: primero inserts y después envíos.
  - Edición rápida y copiar o pegar de inserts.
  - Envíos a buses, master y VCA.
- **Falta:**
  - Que las 10 y 10 estén siempre al alcance: con poco alto, desplazar la zona de inserts y envíos o
    plegarla.
  - El inspector muestra 8 lugares de insert: pasar a 10.
  - En cada envío: perilla de nivel en la tira, encendido, y **pre o post fader**. Hoy el motor solo
    tiene envíos post fader (`sends` es destino y ganancia).
  - Ganancia de entrada, fase y filtro en la parte de arriba de la tira, como en una consola.
  - Ancho de tira angosto o normal.
- **Listo cuando:**
  - cada tira muestra y edita 10 inserts y 10 envíos (nivel, pre o post, encendido) a cualquier alto
    de ventana;
  - el envío pre fader sigue sonando con el fader abajo;
  - se guarda y se deshace;
  - con 64 tiras, el mixer se desplaza fluido.

**9. Automatización** ✅ — 28-11-2026

- **Hay:**
  - Carriles de volumen, panorama y tono (`vol_auto`, `pan_auto`, `tono_auto`), con puntos y lápiz.
  - Modos Leer, Escribir y Apagada, y escribir con una perilla MIDI.
  - Ganancia de clip.
- **Falta:**
  - Automatizar **cualquier parámetro de un efecto** (nativo o plugin) y el nivel de los envíos.
    - El formato necesita carriles por destino (`fx:f:k`, igual que MIDI Learn).
    - El motor tiene que leer la curva de cada parámetro por bloque, sin escalones audibles.
  - Elegir el parámetro desde el carril, y crear el carril al tocar la perilla en modo Escribir.
  - Modos que siguen al tocar y soltar (Tocar, Mantener).
  - Copiar y pegar puntos.
- **Listo cuando:**
  - el corte de un EQ y la mezcla de una reverb (nativos) y un parámetro de un plugin VST3 se
    automatizan con puntos y escribiendo en vivo;
  - suenan igual al exportar;
  - se guardan y se deshacen.

**10. Pistas carpeta con bus** ✅ — 28-11-2026

- **Hay:**
  - Carpetas: plegar, M y S, resumen de las regiones, `FolderState`.
  - Por separado, «Enviar a un grupo nuevo»: un bus que recibe la salida de las pistas.
- **Falta:**
  - Que una carpeta pueda ser también un **bus**: su fila en el arreglo y su tira en el mixer, con
    fader, inserts y envíos.
  - Las pistas de adentro salen a ese bus solas. Al sacar una pista, vuelve a su salida anterior.
  - Elegir al crearla: carpeta simple o carpeta con bus.
  - Carpetas dentro de carpetas.
- **Listo cuando:**
  - poner pistas en una carpeta con bus las manda a él;
  - el fader y los efectos de la carpeta afectan a todas;
  - plegada sigue sonando;
  - se guarda, se deshace y se exporta igual.

### 9.5 Fase D — MIDI creativo

**11. Efectos MIDI** ✅ — 29-11-2026 (ver «Avance: fase D»)

- **Hay:**
  - Los instrumentos (sinte, sampler, plugins) reciben eventos MIDI por bloque.
  - El patrón y el teclado virtual generan notas.
  - No existe un lugar para procesar MIDI antes del instrumento.
- **Falta:**
  - Una **cadena MIDI** en la pista de instrumento, antes del instrumento, con su lugar en la vista de
    efectos y en el inspector. Se procesa en tiempo real y al exportar.
  - **Arpegiador:** arriba, abajo, arriba y abajo, al azar y como se tocó; figura, octavas, gate,
    swing y sincronía con el tempo.
  - **Acordes:** una tecla toca un acorde (tipo, inversión, voicing). Opción de seguir la pista de
    acordes o la escala.
  - **Escalar la velocidad:** escala, suma, mínimo y máximo, curva, y al azar.
  - «Aplicar a la región», para escribir el resultado como notas.
- **Listo cuando:**
  - los tres efectos se agregan, se ordenan y se apagan en una pista de instrumento;
  - suenan con el teclado en vivo y con las regiones, al ritmo del tempo;
  - se exportan igual;
  - se graban como notas con «Aplicar»;
  - se guardan con la canción, con presets.

### 9.6 Fase E — Audio avanzado

**12. Estirar el tiempo del audio sin regrabar** 🟡 — avanzado el 29-11-2026 (ver «Avance: fase E»)

- **Hay:**
  - `engine::stretch` (WSOLA) y `pitch_shift`.
  - Estirar la región entera desde la esquina (se procesa al soltar).
  - Cambiar la velocidad (`nucleo::edicion`).
  - `find_onsets` y `detect_bpm`.
- **Falta:**
  - **Marcadores de tiempo dentro de la región**, puestos solos en los ataques (`find_onsets`) o a
    mano. Arrastrar uno estira solo lo que hay entre sus vecinos.
  - **Seguir el tempo de la canción:** una región con su BPM detectado se ajusta al tempo y a los
    cambios del mapa de tempo.
  - **Cuantizar el audio:** llevar los ataques a la rejilla, con fuerza.
  - Que no sea destructivo: el original queda y el resultado va en caché.
  - Un algoritmo para material rítmico y otro para material sostenido.
- **Listo cuando:**
  - una batería grabada fuera de tiempo se cuantiza a la rejilla moviendo sus marcadores, sin
    artefactos audibles en los ataques;
  - un loop de otro tempo sigue al de la canción, también con cambios de tempo;
  - se puede volver al original en cualquier momento.

**13. Edición de afinación por nota** ✅ — 29-11-2026; volumen, formantes y acordes el 03-12-2026 (ver «Avance: afinación con volumen, formantes y acordes»)

- **Hay:** pestaña «Afinación» (`afinacion_ui.rs`, `engine::afinacion`), para una voz, una nota a la
  vez:
  - notas detectadas, mover de a semitono o libre;
  - corregir a la escala, enderezar, vibrato, dibujar el tono y sibilantes;
  - «Aplicar» escribe un WAV nuevo.
- **Falta:**
  - **Por nota:** mover en el tiempo, alargar o acortar, cortar una nota en dos y unir dos, con su
    transición. Formantes y volumen por nota.
  - Que siga siendo editable después de aplicar: guardar el análisis y las ediciones con la región.
  - Escuchar mientras se edita, sin esperar a «Aplicar».
  - Seguir la pista de acordes y la tonalidad.
- **Listo cuando:**
  - en una voz grabada se corrige una nota de tono, se corre en el tiempo y se alarga, sin cambiar el
    timbre;
  - se oye al momento;
  - al abrir la canción otro día, las notas siguen editables donde quedaron.

**14. Audio a MIDI** ✅ — 29-11-2026

- **Hay:**
  - El análisis de afinación da notas con inicio, fin y tono (`afinacion::notas`, `hz_a_midi`) para
    material de una sola voz.
  - `find_onsets` encuentra ataques.
- **Falta:**
  - «Convertir a MIDI» en el menú de la región, en tres modos:
    - **Melodía** (una voz: tono, largo y velocidad por volumen);
    - **Ritmo** (cada ataque, una nota, para disparar una batería);
    - **Acordes** (varias notas a la vez).
  - El resultado va en una pista de instrumento nueva, alineada con la región, con vista previa y un
    ajuste de sensibilidad.
- **Listo cuando:**
  - una melodía cantada o tocada se convierte en notas con el tono y el tiempo correctos (más del 90 %
    de las notas en una prueba con material conocido);
  - una batería se convierte en golpes en su lugar;
  - el resultado se edita en el piano roll y se deshace con un Ctrl+Z.

### 9.7 Por dónde empezar

Cada función es un trabajo propio, con su captura y su entrada en «Avance». Para empezar, hay dos
opciones:

- **Medir los núcleos (1).** Da los números contra los que se mide todo lo demás.
- **Una de edición de la fase A (2, 3 o 4).** Son las de efecto más inmediato en el trabajo diario y
  no cambian el formato.

## 10. Estudio moderno y Matizar

Pedido el 10-12-2026: que QUANTUM se sienta como un estudio moderno. Gráficos fluidos, botones bien
visibles, regiones con color, todo bien ubicado para grabar, editar y producir con cientos de pistas.
Se usa como referencia lo que trae un DAW comercial actual (leído el 10-12-2026: modulación desde
notas y eventos, separación en stems integrada, pistas de stem, editor de tono enchufado a la región,
presets de pista). **Nada de esa marca ni de otras:** nombres, diseño, íconos y código propios.

El editor de voz propio se llama **Matizar**. Reemplaza y supera a la pestaña «Afinación» actual.

Estado (revisando el código el 10-12-2026): ✅ hecho · 🟡 parcial · ⬜ falta.

### 10.1 Resumen

| # | Función | Estado | Etapa |
|---|---|---|---|
| 1 | Dibujo con la tarjeta gráfica (ondas y regiones como texturas, no cairo en cada cuadro) | 🟡 cursor liviano y ondas como máscaras de píxeles (redibujo maximizado ~110 → ~27 ms); falta pasar a nodos de la placa | E1 |
| 2 | Botones grandes y claros, regiones como bloques de color, paneles de abajo agrupados por pestañas | 🟡 colores vivos y pestañas; falta pasada de diseño | E1 |
| 3 | **Matizar**: editor de voz nota por nota, milímetro a milímetro | 🟡 primera parte hecha (herramientas, zoom, lápiz, deshacer); faltan varias voces, espectrograma y audio a MIDI | E2 |
| 4 | Matizar dentro de la región (no destructivo, sigue a la región al moverla o cortarla) | ⬜ hoy escribe un WAV nuevo | E2 |
| 5 | Modulación: LFO, envolvente, azar y **notas que modulan** parámetros | ⬜ solo automatización de vol/pan/tono/ganancia | E3 |
| 6 | Controles en el MIDI: carriles de CC, rueda de tono y expresión por nota | 🟡 velocidades; CC y MIDI Learn | E3 |
| 7 | Stems: acción rápida, tipo de pista «stem», vista de stems en el mixer, exportar por stem | 🟡 separador IA con procesador y GPU NVIDIA | E4 |
| 8 | Cientos de pistas de audio y MIDI sin trabas | 🟡 núcleos en paralelo y medidos; falta leer del disco y congelar | E5 |
| 9 | Ventana de plugins y librerías | 🟡 biblioteca, plugins en línea, escaneo VST3/VST2/LV2 | E6 |
| 10 | Presets de pista (cadena, modulación y contenido) | ⬜ | E6 |

### 10.2 E1 — Fluidez y aspecto

- **Dibujo:** las ondas de cada región se rasterizan una vez por zoom y se guardan como textura; al
  desplazarse o reproducir, GTK solo mueve texturas (con `snapshot` en lugar de cairo). Las capas que
  cambian seguido (cursor, vúmetros, selección) son widgets angostos aparte.
- **Medir antes y después** con la ventana maximizada en 3440×1440: cuadros por segundo al
  reproducir, al desplazarse y al hacer zoom, con 8, 64 y 200 pistas.
- **Aspecto:** botones de transporte y herramientas más grandes, estados claros (encendido, armado,
  solo), regiones como bloques de color pleno con su nombre legible, y el panel de abajo con pestañas
  agrupadas: Editar (piano roll, audio, Matizar), Mezcla (mixer, efectos) y Herramientas (stems, Sync).
- **Listo cuando:** maximizado se mueve igual de fluido que en una ventana chica.

### 10.3 E2 — Matizar

Parte de lo que ya hace «Afinación» (análisis por nota, PSOLA con formantes, escala y acordes) y lo
lleva a un editor completo.

**Vista**
- Rejilla de tono con teclado, la nota como una pieza con la forma de su volumen, la curva de tono
  cantada encima y la nota de destino; zoom hasta la muestra, con regla en compases y segundos.
- Varias voces a la vez: las otras pistas se ven tenues detrás (para coros y dobles) y se puede
  saltar de una a otra.
- Vista de frecuencias (espectrograma) para trabajar frecuencia por frecuencia.

**Herramientas** (cada una con su tecla)
- **Tono:** mover la nota (a semitono o libre), centrar el tono, deriva (lo que se va del centro)
  y vibrato, cada uno con su porcentaje.
- **Tiempo:** mover la nota en el tiempo, alargarla o acortarla (estira sin cambiar el tono) y
  cuantizar a la rejilla o al tempo de otra pista.
- **Separar y unir notas:** cortar una nota en dos o juntar dos.
- **Volumen y formantes** por nota (ya existen) y **sibilantes** (bajar las «s» sin tocar lo demás).
- **Curva a mano:** dibujar la curva de tono con el lápiz, punto por punto.
- **Macros:** corregir tono, deriva y tiempo de todo o de lo elegido con un deslizador.

**Motor**
- Mejorar el PSOLA para notas largas y saltos grandes, y sumar estirado por nota.
- Escuchar al instante: el cambio se calcula en otro hilo solo para el tramo tocado y queda en caché.
- **No destructivo:** las ediciones se guardan con la región (como hoy `.afinacion.json`) y se aplican
  al reproducir; mover, cortar o duplicar la región lleva sus ediciones. «Aplicar» queda como opción
  para congelar.
- **Audio a MIDI:** las notas de Matizar a una pista MIDI.
- **Listo cuando:** se puede afinar, poner a tiempo y emparejar un coro de 4 voces sin salir de
  Matizar, con Ctrl+Z en cada paso.

### 10.4 E3 — Modulación y controles MIDI

- **Moduladores por pista:** LFO, envolvente, azar y seguidor de volumen; se arrastran sobre
  cualquier perilla (efectos, instrumentos, volumen, panorama) y la perilla muestra el rango.
- **Notas que modulan:** una herramienta en el piano roll dibuja curvas dentro de cada nota que
  mueven un parámetro (por voz en los instrumentos que lo permiten).
- **Carriles de control** en el piano roll: CC, rueda de tono, presión y expresión por nota.
- **Listo cuando:** un LFO mueve el filtro del sintetizador y una nota abre un efecto, y al exportar
  suena igual.

### 10.5 E4 — Stems

- Acción rápida «Separar en stems» en la región y con tecla (ya hay motor de procesador y de GPU
  NVIDIA).
- Elegir la GPU sola si hay una NVIDIA con el motor instalado; si no, el procesador.
- Las pistas resultantes son de tipo **stem** (voz, batería, bajo, guitarra, piano, otros) y el mixer
  tiene una vista de stems con mute, solo y volumen.
- **Exportar por stem.**

### 10.6 E5 — Cientos de pistas

- Leer el audio del disco al reproducir (en lugar de todo en memoria) y congelar pistas.
- Dibujo que no crece con la cantidad de pistas (solo lo visible, texturas de E1).
- **Listo cuando:** 200 pistas (128 MIDI + 72 audio) cargan, se desplazan y suenan 10 minutos sin
  cortes, usando todos los núcleos (medido con `carga --realista --en-vivo`).

### 10.7 E6 — Plugins, librerías y presets de pista

- Una ventana de plugins y librerías con búsqueda, categorías, favoritos y preescucha.
- Presets de pista: la cadena, sus moduladores y el contenido; plantillas por tipo de pista.

### 10.8 Por dónde empezar

Cada etapa es un trabajo propio, con su captura y su entrada en «Avance». Dos opciones razonables:

- **E2, Matizar**: lo más pedido; parte de un editor que ya funciona.
- **E1, fluidez**: arregla lo que se nota en todo el resto (ventana maximizada) antes de sumar más.

---

## Avance

### Etapa 0 — primera parte (hecha)

- **`crates/nucleo` creado.** Pasaron enteros:
  - biblioteca, clásicos, demo, informe, intercambio (REAPER/Ardour), librerías, MIDI a archivo, presets y proyecto (ajustes, recientes, fichas);
  - `acordes`, que sale de `globales`.
- **Partes puras de los módulos mixtos:**
  - efectos: categorías, descripciones, catálogo, textos de valores, escala de perillas, ganancia del compresor y del Opto, cambios del editor de EQ;
  - importar (extensiones y decodificar), separar (fuentes, instalar, separar, avance), masterización (medir LUFS, ondas, objetivos);
  - asistente de acordes y Sync (ondas, empalme, curvas de tono).
- **Tipos de datos propios del núcleo** (`nucleo::tipos::Entrada`, `Ficha`), con un puente a los tipos de Slint (`crates/interfaz/src/puente.rs`).
- **La interfaz de Slint usa el núcleo y funciona igual:** las mismas 27 pruebas (14 en la interfaz y 13 en el núcleo) y las capturas sin cambios.
- **`quantum-gtk` usa el núcleo:** muestra las canciones recientes y el catálogo de efectos.

### Etapa 0 — segunda parte (en curso)

**Hecho:**
- `Pista`, `TipoPista`, `EntradaAudio`, colores, altos y el nodo que se le da al motor están en `nucleo::pista`.
- Los efectos guardados, los plugins, los instrumentos y `CopiaFx` están en `nucleo::cancion`.
- `nucleo::cancion::pista_de` arma cada pista de una canción guardada; la usa `abrir` de Slint.
- `nucleo::cancion::abrir` lee una canción entera sin interfaz.
- `quantum-gtk` abre canciones (Archivo → Abrir… o un clic en una reciente) en otro hilo, las pone en el motor y las reproduce.
- Guardar (Ctrl+S) en `quantum-gtk`: `nucleo::cancion::guardar_ajustes` cambia tempo, métrica, metrónomo y loop sobre la canción en disco, sin tocar pistas (con su prueba).
- Deshacer y rehacer (Ctrl+Z, Ctrl+Mayús+Z) de tempo y métrica; título con «•» si hay cambios sin guardar.
- Pistas en `quantum-gtk`: elegir, crear (audio e instrumento), renombrar, duplicar y eliminar, más mute y solo.
- Deshacer y rehacer con fotos completas (tempo, métrica, pistas, elegida), hasta 100 pasos.
- Importar audio (Ctrl+Mayús+I): copia los archivos a `Audio Files/` sin pisar nada, los decodifica en otro hilo y crea una pista por archivo; `nucleo::cancion::regiones_de` guarda sus regiones (con su prueba).
- Nueva canción (Ctrl+N) y Guardar como (Ctrl+Mayús+S, copia la carpeta con su audio).
- `nucleo::cancion::guardar` guarda las pistas actuales sobre lo que había en disco, y `quitar_referencias` corre los envíos al borrar (con su prueba).

**Falta:**

- Mudar el `Estado` (hoy en `crates/interfaz/src/main.rs`, con listas de Slint adentro) y lo que depende de él:
  - pistas, regiones, selección, historial, canción;
  - grabación, tono, controles MIDI, secciones, globales, inspector, afinar, espectro y el resto de los `impl Estado`.
- Las listas de Slint (`canales`, `dispositivos`, `entradas`…) quedan en la interfaz. El núcleo da los datos y cada interfaz arma sus listas.

### Etapa 2 — el arreglo (en curso)

**Hecho (`crates/interfaz-gtk/src/arreglo.rs`):**
- **Un solo lienzo dibujado a mano, solo lo visible:** cabeceras (color, número, nombre, tipo, M y S), regla con compases y tiempos, loop, carriles, regiones con su onda (de los picos del motor) y regiones MIDI con sus notas.
- **Desplazamiento y zoom propios:** rueda vertical, Mayús o rueda horizontal para ir de lado, Ctrl+rueda para el zoom donde está el mouse, y barra de desplazamiento.
- **Cursor de reproducción aparte** (no redibuja las ondas) que sigue la reproducción.
- **Clics:** en la regla y en los carriles llevan el cursor; en las cabeceras eligen la pista; M y S funcionan.

- **Edición de regiones:**
  - puntero: elegir, mover (también a otra pista del mismo tipo) y recortar desde los bordes;
  - cuchilla: dividir; goma: borrar; silenciar; Supr borra la elegida;
  - el imán ajusta a la rejilla; todo se deshace.
- **Guardado de regiones:** `nucleo::cancion::regiones_de` guarda las regiones editadas de todas las pistas (audio, MIDI con notas, fundidos, ganancia y línea de ganancia; la línea de ganancia ahora también se lee al abrir).
- **Estilo unificado:** barras y paneles como franjas continuas con separadores finos, y cabeceras como filas.

- **Fundidos:** se arrastran desde las esquinas de arriba de cada región y se ven sombreados, con su línea y tiradores.
- **Regiones:** cortar, copiar y pegar (Ctrl+X, Ctrl+C, Ctrl+V); se pegan en la pista elegida, en el cursor.
- **Soltar archivos desde el escritorio:** sobre una pista de audio van a esa pista desde el lugar donde se sueltan; en un lugar vacío, una pista nueva por archivo.

- **Alto de pista:** Ctrl+rueda sobre las cabeceras (con Mayús, todas); se guarda.
- **Automatización de volumen y panorama:**
  - botón A en cada cabecera; la etiqueta del carril cambia entre volumen y panorama;
  - lápiz para dibujar, puntero para agregar y mover puntos, goma para borrarlos;
  - suena (el motor la lee cuando hay puntos) y se guarda.

**Falta:** copiar regiones con Ctrl+arrastre, ganancia por región con el mouse, grabación.

### Distribución como Studio Pro (hecha)

- **Arriba:** menús, Inicio (página de canciones), vistas, herramientas, imán, rejilla, zoom y paneles.
- **Abajo, barra de transporte:**
  - rendimiento (MIDI y DSP), kHz y latencia, tiempo de grabación libre en disco;
  - segundos y compases, transporte (inicio, compás atrás y adelante, detener, reproducir, grabar, loop, seguir) y rango del loop;
  - metrónomo con cuenta previa y opciones (volumen, acento, sonido, subdivisión, compases de cuenta, acentuar, solo al grabar), tempo, métrica y vúmetro del master.

### Inicio en pestañas, gris oscuro y barras centradas (hecho)

- **Barras:** izquierda / centro / derecha con `CenterBox`, arriba y abajo; colores en gris oscuro en vez de negro.
- **Página de inicio en pestañas** (`crates/interfaz-gtk/src/inicio.rs`):
  - **Canciones:** recientes y nueva canción con metadatos (título, artista, proyecto, compositor, productor, año, género, tempo, métrica, notas).
  - **Proyectos:** discos, cada uno una carpeta con `proyecto.json` y sus canciones; se crean y se abren desde aquí.
  - **Audio:** salida, entrada, frecuencia y búfer, que se guardan en los ajustes compartidos.
  - **MIDI:** teclados conectados y volver a buscar.
- **MIDI real:** los teclados se conectan al arrancar y tocan las pistas de instrumento; la luz MIDI se enciende con la actividad.

### Etapa 3 — mixer e inspector (en curso)

**Hecho (`crates/interfaz-gtk/src/mixer.rs`):** vista Mixer dibujada a mano, con una tira por pista y el Master a la derecha.
- Cada tira: color, nombre, panorama, M y S, fader con escala en dB y valor, y medidor de segmentos en vivo.
- Arrastrar mueve el fader o el panorama (Mayús: fino); doble clic vuelve a 0 dB o al centro.
- Rueda para desplazarse; se redibuja solo cuando cambian los medidores.

**Falta:** envíos y buses, entradas y salidas, inserts de efectos en la tira, inspector de la pista y deshacer de la mezcla.

### Avance: monitoreo, vúmetros, efectos por pista
- Niveles leídos una sola vez por cuadro en `App::medir` (arregla el vúmetro del Master en el mixer).
- Cabecera de pista: FX · I · A · M · S, vúmetro por pista en una capa propia, doble clic en el nombre para renombrar.
- Mixer: I · M · S, cuatro ranuras de inserts (clic: panel de efectos), doble clic en el nombre para renombrar.
- Panel de efectos (`efectos_ui.rs`): agregar desde el catálogo, encender/apagar, quitar y editar parámetros.
- Grupo central de la barra de transporte en un recuadro de otro tono.

### Avance: grabación, buses, envíos e inspector
- **Grabación** (`nucleo::grabacion`, sin interfaz): botón ● en cada cabecera para armar; Ctrl+R o el ● del transporte graban desde el cursor (con cuenta previa si está encendida); Espacio, ■ o ● terminan. La toma crece en rojo con su onda; al terminar se compensa la latencia, el audio se escribe en «Audio Files» y el MIDI va a las pistas de instrumento. Se deshace.
- **Buses:** Pista → Nueva pista de bus, o «+ Bus nuevo» desde los envíos.
- **Inspector (I):** nombre, entrada y ganancia de entrada, polaridad, retardo, transponer y velocidad (instrumentos), salida (Master o bus), envíos con nivel y quitar, y la cadena de efectos.
- **Mixer:** fila de ruteo en cada tira (salida y envíos); el clic abre el inspector de esa pista.

### Avance: plugins, instrumentos, exportar y cerrar
- **Plugins VST3, VST2 y LV2** (`nucleo::plugins`): se buscan al arrancar en otro hilo; el panel de efectos los suma al terminar, con buscador, formato y botón «Ventana» para los que tienen ventana propia (se atienden desde el reloj de la interfaz).
- **Instrumentos** (inspector de pistas de instrumento): sintetizador QUANTUM, archivo SFZ o plugin de instrumento, con su ventana.
- **Guardar completo:** ahora también se guardan efectos (con el estado de los plugins), instrumento, entrada, monitoreo, ganancia de entrada, polaridad, retardo, transponer, velocidad y teclado.
- **Abrir:** los instrumentos sampleados (SFZ y librerías) se cargan al abrir la canción.
- **Exportar (Ctrl+E):** mezcla o stems, toda la canción o el loop, WAV/FLAC/MP3/OGG, cola, avance y cancelar; avisa si satura.
- **Ir al final (Fin)** y **cerrar preguntando si guardar**.

**Falta:** autoguardado, presets y copiar/pegar cadenas, editores propios (EQ, compresor, Opto…), piano roll, Master, Sync, separador, preferencias.

### Avance: autoguardado, presets, cadenas, preferencias y piano roll
- **Autoguardado** cada N minutos (Preferencias; 5 por defecto, 0 apagado), si hay cambios y no se graba.
- **Panel de efectos:** presets de cada efecto, subir y bajar en la cadena, copiar la cadena y pegarla en otra pista.
- **Preferencias (Ctrl+,):** autoguardado, carpeta de proyectos, carpetas de plugins y volver a buscar, Dim Solo con su nivel, varios núcleos.
- **Piano roll** (panel inferior, `pianoroll.rs`): doble clic en una región MIDI lo abre; doble clic en un lugar vacío de una pista de instrumento crea una región de un compás. Clic: nota nueva en la rejilla de semicorcheas; arrastrar: mover (tiempo y tono) o alargar desde el borde (Mayús: sin imán); doble clic o clic derecho: borrar; rueda sobre la nota: velocidad; teclado que suena; Ctrl+rueda zoom; cursor de reproducción. Todo se deshace.

**Falta:** selección múltiple en el piano roll, partitura, editores propios (EQ, compresor, Opto, Voz Limpia), Master, Sync, separador, afinación y espectro.

### Avance: editores propios y vista Master
- **QUANTUM EQ** (`editores.rs`): curva total y de cada banda con sus colores, analizador, nodos que se arrastran (frecuencia y ganancia), doble clic para agregar banda, clic derecho para borrarla, rueda para el Q o la pendiente; muestra tipo, Hz, dB y Q de la banda elegida.
- **Compresor y QUANTUM Opto:** curva de transferencia con el punto de la señal, aguja de reducción con inercia e historial de entrada, salida y reducción. Vivos solo mientras se ven.
- **Panel de efectos genérico** para pistas y Master (`Cadena`); el mixer abre los inserts del Master desde su tira.
- **Vista Master:** momentáneo, corto plazo, integrado, true peak, LRA y correlación; historial de corto plazo contra el objetivo de entrega (Spotify, Apple Music, CD…), reiniciar, exportar y la cadena del Master editable; se guarda con la canción.

**Falta:** masterización de disco (varias canciones), Sync, separador, partitura, afinación y espectro.

### Avance: ediciones de audio, inspector completo y loop
- **Ediciones de región** (`nucleo::edicion`, menú de clic derecho e inspector): normalizar al pico (−1 dBFS) o a una sonoridad LUFS (por ganancia, no destructivo), medir LUFS y pico, cambiar el tono (semitonos con decimales) y la velocidad conservando el tono (audio procesado en otro hilo y escrito en «Audio Files»), invertir, duplicar, dividir en el cursor, silenciar y borrar. Las regiones MIDI transponen y estiran sus notas. Todo se deshace.
- **Inspector completo:** sección de la región elegida (ganancia, fundidos en ms, medir, normalizar, tono, velocidad con el BPM resultante, edición rápida) y de la pista (color, automatización Leer/Apagada, además de lo anterior).
- **Loop:** arrastrar en la regla marca el rango (con imán) y lo enciende; doble clic dentro del loop o Transporte → Quitar el loop lo elimina. El rango se guarda con la canción.

### Avance: panel de abajo con mixer y piano roll
- **Panel de abajo (D)** en pestañas «Mixer» y «Piano roll», con un divisor que se arrastra para cambiar su alto.
- **Mixer bajo el arreglo:** el mismo mixer, compacto (con poco alto oculta inserts y ruteo y el fader ocupa ese lugar); se sincroniza con la vista Mixer y se redibuja solo cuando se ve.
- Doble clic en una región MIDI abre el panel en la pestaña del piano roll.
- `QUANTUM_PANEL=mixer|editor` abre el panel al arrancar (capturas `capturas-gtk/20-panel-*.png`).

### Avance: selección múltiple en el piano roll
- **Elegir notas:** clic en una nota la elige; Ctrl+clic suma o quita; Ctrl+arrastrar en un lugar vacío elige con un rectángulo; Ctrl+A todas; Esc ninguna. Las elegidas se ven más claras y con borde blanco.
- **Editar en grupo:** arrastrar una nota elegida mueve todas (tiempo y tono, sin salirse del inicio ni del teclado) o, desde el borde, las alarga juntas; la rueda sobre una elegida cambia la velocidad de todas; doble clic o clic derecho sobre una elegida las borra.
- **Teclado (con el foco en el roll):** flechas arriba/abajo transponen (Mayús: octava), izquierda/derecha mueven una semicorchea (Mayús: un compás); Supr o Retroceso borran; Ctrl+C/X/V copian, cortan y pegan en el cursor (o justo después si el cursor está fuera de la región); Ctrl+D duplica a continuación. Con el foco en el arreglo, esas teclas siguen siendo de las regiones.
- `QUANTUM_PRUEBA_ROLL=1` agrega una pista de acordes con notas elegidas para las capturas (`capturas-gtk/21-roll-seleccion.png`).

### Avance: paneles ajustables, biblioteca, carriles de acordes y tempo, rango y time-stretch
- **Inspector y biblioteca con divisor:** se arrastran para hacerlos más angostos o más anchos (inspector 220 px y biblioteca 250 px al empezar). La biblioteca conserva su ancho al cambiar el tamaño de la ventana. Los colores del inspector pasan a otra línea si no entran.
- **Barra de transporte compacta:** rendimiento, transporte, metrónomo, tempo y vúmetro juntos y centrados (en pantallas grandes ya no se separan a los extremos).
- **Biblioteca** (`biblioteca.rs`), en tres pestañas:
  - **Archivos:** carpetas y audio, con accesos a la canción, Música, la carpeta personal y Proyectos. Clic: preescucha. Doble clic: importa en la pista elegida, en el cursor. También se arrastra al arreglo.
  - **Instrumentos:** el sintetizador y los plugins de instrumento. Doble clic crea una pista con ese instrumento.
  - **Efectos:** los de QUANTUM por categoría y los plugins. Doble clic lo agrega a la pista elegida (o al Master).
  - El buscador filtra la pestaña que se ve.
- **Carriles chicos bajo la regla:**
  - **Acordes:** doble clic agrega el acorde que sugiere el asistente, con la tonalidad estimada y sugerencias para cambiarlo. Arrastrar lo mueve (desde el borde, lo alarga). Clic derecho lo borra y el clic lo hace sonar. Se guarda con la canción (`nucleo::cancion::guardar_acordes`, con prueba) y se deshace.
  - **Tempo:** muestra BPM y métrica (y los tramos si la canción tiene mapa de tempo). La rueda cambia el tempo; con doble clic se escribe.
- **Rango:** arrastrar en un lugar vacío marca un rango de tiempo sobre las pistas que abarca, en azul translúcido (también en la regla). Supr borra lo que hay dentro (corta las regiones en los bordes) y Esc lo suelta. El loop se tiñe apenas sobre las pistas.
- **Time-stretch:** se arrastra la esquina de abajo a la derecha de una región para estirarla o encogerla sin cambiar el tono. Mientras se arrastra se ve el largo nuevo y el porcentaje; se procesa al soltar y se deshace.
- **Tiradores visibles al pasar el mouse:** fundidos en las esquinas de arriba y estirar en la de abajo a la derecha.
- **Ayudas cortas (tooltips)** en los botones de las cabeceras, la regla, los carriles y los tiradores de las regiones.
- Capturas: `QUANTUM_INSPECTOR=1` y `QUANTUM_PRUEBA_ARREGLO=1` (`capturas-gtk/22-` a `25-`).

## Funciones grandes pedidas (22-11-2026)

Referencia: lista de funciones de un DAW comercial, **sin usar nada de esa marca**. Todo con nombres, sonidos y diseño propios.

| Función | Qué queremos en QUANTUM | Base que ya existe |
|---|---|---|
| Amplificadores de guitarra y bajo | Amplis vintage y modernos, gabinetes, pedales y presets propios | Efectos internos del motor |
| Biblioteca de samples con tempo y tono | Loops y samples que se ajustan al tempo y la tonalidad de la canción al soltarlos | Biblioteca (preescucha), `engine::stretch` y `pitch_shift` |
| Vistas generales | Vista general de canales y del arreglo completo para navegar la sesión | Mixer y arreglo |
| Afinación de voz propia | Corrección transparente o con efecto, formantes, presets, modo de baja latencia y que siga la pista de acordes y tonalidad | Pestaña «Afinación» (notas, escala, enderezar, vibrato), pista de acordes; Voz Limpia (pendiente) |
| Separación en stems y audio a MIDI | Voz, batería, bajo, guitarra, piano y otros; convertir interpretaciones de audio a MIDI | Separador IA (CPU y GPU, ya en GTK) |
| Más efectos e instrumentos | Más de 45 efectos y 9 instrumentos propios | Catálogo de efectos y sintetizador |
| Herramientas de IA para la voz y acompañamientos | Aislar, transformar voces y generar acompañamientos según tempo y estilo | Separador IA |
| Arrastrar y soltar en todo | Archivos, efectos, instrumentos y regiones | Archivos y regiones ya; faltan efectos e instrumentos sobre las pistas |
| Páginas de Masterización y Show | Master de varias canciones y una página de concierto con setlist de canciones y pistas de acompañamiento | Vista Master |
| Asistente de acordes | Sugerencias del acorde siguiente y armonías | `nucleo::asistente` (ya conectado a la pista de acordes) |
| Proyectos entre dispositivos | Sincronizar sesiones entre equipos | — |
| MIDI profesional | Hasta **128 pistas MIDI** y al menos **64 canales de audio simultáneos**, fluido | Motor; falta medir y optimizar (etapa 7) |
| Mapa de tempo editable | Cambios de tempo y de métrica en el carril de tempo | `engine::tempo` ya soporta tramos |

### Avance: grupos de pistas e inicio centrado
- **Elegir varias pistas:** Ctrl+clic (suma o quita) o Mayús+clic (un tramo) en las cabeceras; se tiñen de azul.
- **Agrupar (Ctrl+G) y desagrupar (Ctrl+Mayús+G),** también desde Pista, con «Cambiar el nombre del grupo…». Los grupos que quedan con una sola pista se borran.
- **Grupo vinculado:** mute, solo, grabar y monitoreo (en las cabeceras y en el mixer) y el fader (todas se mueven lo mismo en la escala del fader) van juntos. Con edición vinculada también van juntas las regiones que empiezan juntas (±10 ms) al moverlas, recortarlas, hacer fundidos, estirarlas, borrarlas o silenciarlas; la cuchilla corta todo el grupo en el mismo punto.
- **A la vista:** corchete del color del grupo en las cabeceras, cápsula con su nombre y franja en las tiras del mixer.
- Se guarda con la canción (`groups` y `group` del formato) y se deshace. Lógica en `nucleo::pista` (`agrupar`, `desagrupar`, `limpiar_grupos`, `del_grupo`), con pruebas.
- **Inicio centrado:** título, pestañas y contenido al medio de la ventana; en la página de inicio no se muestran el inspector ni la biblioteca (vuelven al abrir una canción).

### Avance: arrastrar efectos, agregar pistas, marcadores, vúmetros y plugins automáticos
- **Arrastrar desde la biblioteca:** los efectos se sueltan sobre una pista del arreglo o una tira del mixer (o el Master); los instrumentos, sobre una pista de instrumento (o en un lugar vacío: pista nueva con él). El doble clic sigue funcionando.
- **Clic derecho en el arreglo** (lugar vacío o cabeceras): agregar pista de audio, de instrumento (MIDI) o de bus; **varias de una vez** (tipo y cantidad, hasta 128); agrupar, igualar el alto y agregar marcador. Límites: 128 pistas de instrumento y 256 en total.
- **Mismo alto para todas:** las pistas nuevas toman el alto de las demás. **Alt+rueda** cambia el alto de las pistas elegidas (si el mouse está sobre una de ellas), de esa sola (si hay elegidas pero no es una de ellas) o de todas juntas (si no hay elegidas). Pista → «Igualar el alto de las pistas».
- **Marcadores** (carril arriba, sobre los acordes): M agrega uno en el cursor; doble clic en el carril agrega uno ahí y doble clic sobre él le pone nombre; clic: ir ahí; arrastrar: moverlo; clic derecho: borrarlo. Líneas finas sobre las pistas. Se guardan con la canción (`nucleo::cancion::guardar_marcadores`) y se deshacen.
- **Vúmetro en cada pista:** horizontal y segmentado en la cabecera (verde, amarillo desde −12 dB, rojo desde −3 dB, marca de 0 dB); vertical en las pistas bajas.
- **Mixer:** el Master tiene fondo propio y su divisoria.
- **Plugins automáticos:** se vigilan las carpetas estándar de VST3, VST2 y LV2 (y las propias); al instalar o borrar uno se vuelven a buscar solos (3 s después). La biblioteca muestra cuántos hay de cada formato y un botón para buscar de nuevo, y se actualiza sola al terminar la búsqueda.

## Funciones de referencia: Vandeta Horizon (leídas el 22-11-2026)

Fuente: vandeta-audio.com (home y manual, este último leído en parte). Referencia de funciones, sin copiar nada. ✅ ya está en QUANTUM GTK · 🟡 a medias · ⬜ falta.

| Área | Función | Estado |
|---|---|---|
| Flujo | Arrastrar y soltar todo (samples, eventos, plugins), cada soltado un solo deshacer | 🟡 audio, efectos e instrumentos; faltan regiones a pistas nuevas y plugins entre slots |
| Pistas | Audio, instrumento, MIDI, grupos, canales FX, carpetas, VCA, arreglo, acordes, marcadores, tempo y compás | 🟡 audio, instrumento, bus, grupos, acordes, marcadores, tempo; faltan carpetas, VCA, pista de arreglo y cambios de compás |
| Pistas | Fijar pistas arriba (Pin Track) | ⬜ |
| Edición | Cortes, fundidos, crossfades, ganancia de región, warp y ajuste de loops al tempo y la tonalidad | 🟡 falta warp por marcadores y ajuste automático al tempo y la tonalidad |
| Edición | Cuantizar, strum, rampa, largo y swing | ⬜ |
| Piano roll | Glide, rampa, bloqueo de escala, presets de patrón, strum | 🟡 selección múltiple hecha; falta el resto |
| Patrones | Editor de patrones por pasos (1–128 pasos, tresillos, swing, carriles con loop propio) | ⬜ |
| MIDI | Puertos MIDI elegibles, MIDI Remote (mapear controladores), teclado virtual | 🟡 teclados conectados; faltan mapeo y teclado virtual |
| MIDI | Generador de melodías por escala, audio a MIDI, rueda de escalas | ⬜ |
| Instrumentos | Sampler (one shot, mapeo, batería de 16 pads), sinte, piano, guitarra, bajo, batería | 🟡 sinte y SFZ; faltan sampler propio y más instrumentos |
| Efectos | ~44 efectos propios con su interfaz | 🟡 30 efectos, 3 con editor propio |
| Plugins | VST3/VST2/LV2, escaneo en segundo plano aislado (los que fallan se excluyen), compensación de latencia | 🟡 falta el escaneo aislado y la compensación de latencia |
| Mezcla | Mixer bajo el arreglo, VCA, canales FX, envíos, Control Room, pista de referencia, render in place | 🟡 mixer, buses y envíos; faltan VCA, Control Room, referencia y render in place |
| Mezcla | Vista de efectos (todos los inserts lado a lado bajo el arreglo) y ventana de ajustes de canal | ⬜ |
| Grabación | Punch in/out, loop con reemplazar o guardar tomas, 32 pistas armadas, compensación de latencia de entrada | 🟡 grabación armada; faltan punch y tomas |
| Comping | Versiones de pista, carriles y tomas | ⬜ |
| Automatización | Moduladores: macros, LFO sincronizados, envolventes, MIDI learn | 🟡 automatización de volumen y panorama |
| IA y audio | Separación en 4 o 6 stems, reverb inversa | 🟡 separador en GTK; falta reverb inversa |
| Lanzador | Clip launcher con escenas desde las secciones | ⬜ |
| Exportar | Mezcla y stems a 44.1–96 kHz, 16/24/32 bits; exportar MIDI | 🟡 falta exportar MIDI |
| Proyecto | Autoguardado con recuperación, plantillas, demos | 🟡 autoguardado; faltan plantillas y recuperación |
| Interfaz | Temas (skins), escala de 75 a 150 %, medidores de colores | ⬜ |

### Avance: plugins en línea, teclado virtual y cuantizar
- **Arreglado:** la biblioteca se liberaba al armar la ventana (sus señales no hacían nada y la línea de plugins se quedaba en «Buscando…»). Ahora encuentra los LV2 instalados (311 con LSP y Calf).
- **Plugins en línea** (`nucleo::descargas`, ventana `en_linea.rs`, botón de descarga en la biblioteca): catálogo de plugins libres con versión para Linux en GitHub (Surge XT, Odin 2, Dragonfly Reverb, DPF Plugins, Wolf Shaper, CHOW Tape Model, ChowMatrix, Gate-12, Filtr, Time-12, LSP). Con conexión muestra versión, tamaño y licencia, y los instala con un clic en `~/.vst3` (o `~/.lv2`), sin permisos de administrador; después se vuelven a buscar los plugins. Sin conexión lo avisa y no busca nada. Si el buscador no encuentra un nombre, lo dice. Descarga con `curl`; descomprime zip y 7z (núcleo), `tar` y `dpkg-deb`. Probado en vivo con Wolf Shaper, Dragonfly y ChowMatrix.
- **Teclado virtual** (pestaña «Teclado» del panel de abajo, Alt+K): tres octavas con el mouse; con «Tocar con la computadora», A W S E D F T G Y H U J K O L P Ñ tocan notas, Z/X cambian de octava y C/V la velocidad. Los atajos de una letra se apagan mientras tanto. Las notas suenan en la pista de instrumento y se graban.
- **Cuantizar:** Q lleva a la semicorchea el inicio de las notas elegidas (todas, si no hay elegidas) en el piano roll; Mayús+Q también el final. En el arreglo, Q ajusta a la rejilla la región elegida (y las de su grupo). También desde Pista.
- **Pendiente:** carpetas de pistas (necesitan un campo nuevo en el formato y repartir el alto del arreglo con carpetas plegadas).

### Avance: carpetas de pistas
- **Crear:** elige pistas (Ctrl/Mayús+clic) y Pista → «Poner las pistas elegidas en una carpeta» (Ctrl+Mayús+F). La carpeta toma las pistas seguidas de la primera a la última elegida (así no se reordenan pistas ni se rompen envíos y salidas).
- **Fila de carpeta** sobre sus pistas:
  - Flecha para plegar o desplegar: plegada, sus pistas se ocultan pero siguen sonando.
  - Nombre, cuántas pistas tiene, y M y S para todas sus pistas.
  - En los carriles, un resumen con las regiones de sus pistas.
  - Clic: elige sus pistas. Doble clic en el nombre: cambiarlo. Clic derecho: plegar, cambiar el nombre o quitar la carpeta (las pistas quedan).
- Las pistas de una carpeta llevan una línea fina de su color en la cabecera.
- **Formato:** `TrackState::carpeta` y `Project::carpetas` (`FolderState`: nombre, color, plegada), opcionales; las canciones viejas se abren igual.
- **Núcleo:** `nucleo::pista::{disposicion, alto_total, crear_carpeta, quitar_carpeta, limpiar_carpetas, de_la_carpeta}`, con pruebas. El arreglo calcula todas las alturas con `disposicion` (clics, dibujo, vúmetros, rango, automatización y desplazamiento).
- Captura: `capturas-gtk/31-carpeta.png` y `31-carpeta-plegada.png` (`QUANTUM_PRUEBA_PLEGADA=1`).

### Avance: faders VCA y pistas fijadas arriba
- **VCA:** Pista → «Crear VCA con las pistas elegidas» (también desde el clic derecho). Su tira va en el mixer, junto al Master: nombre, cuántas pistas controla, M y fader (doble clic: 0 dB). El motor multiplica el volumen de cada pista por el de su VCA (`Params::vca`), así sus faders no se mueven y vale también al exportar. «Quitar el VCA de la pista» lo saca. Se guarda con la canción (`TrackState::vca`, `Project::vcas`) y se deshace.
- **Fijar arriba:** Pista → «Fijar arriba / soltar» (también desde el clic derecho) con las pistas elegidas. Quedan en una zona fija bajo la regla, con una chinche azul y una línea que la separa; las demás se desplazan por debajo y se recortan. Se guarda con la canción (`TrackState::fijada`).
- Núcleo: `nucleo::pista::{Vca, crear_vca, quitar_vca, limpiar_vcas, factor_vca, fijas}`, con pruebas; el arreglo calcula todo con `pantalla()` (zona fija, carpetas y desplazamiento).
- Capturas: `capturas-gtk/32-fija.png` y `32-vca.png` (`QUANTUM_PRUEBA_FIJA=1`).

### Avance: vista de efectos nueva y puntero preciso
- **Vista de efectos** (`rack.rs`, pestaña «Efectos» del panel de abajo): la cadena de la pista elegida (o del Master) como dispositivos uno al lado del otro, en orden de señal.
  - Cada tarjeta tiene la cabecera del color de su categoría (EQ azul, dinámica naranja, espacio violeta, color rojo, modulación verde agua, voz rosa, plugins gris) con encendido, nombre, formato, presets, mover antes o después, ventana del plugin y quitar.
  - El cuerpo tiene el editor propio (curva del EQ, curva y aguja del compresor y del Opto) y perillas giratorias dibujadas a mano: arco de 270°, rangos bipolares desde el centro, nombre y valor. Arrastrar (Mayús: fino), rueda, doble clic: valor por defecto.
  - Los parámetros de encendido son botones y los de opciones, listas (LV2).
  - Al final, «+ Agregar efecto» con buscador. Copiar y pegar la cadena.
  - El botón FX de la pista y los inserts del mixer abren esta vista (el Master, su cadena).
- **Puntero:**
  - Flecha normal sobre las regiones (sin la mano).
  - Solo se toma la región si el clic cae dentro de su recuadro (no en el margen de la fila).
  - Los fundidos solo se toman sobre su tirador, arriba de la barra del título.
  - Los bordes para recortar son más angostos (5 px) y la esquina para estirar es de 10 px.
- Captura: `capturas-gtk/33-efectos.png` (`QUANTUM_PRUEBA_FX=1`, `QUANTUM_PANEL=efectos`).

### Avance: fundidos, agregar pistas, efectos con gráficas, editor de audio e inspector
- **Fundidos:** el tirador se toma otra vez donde se ve (círculo de 8 px en la línea de abajo de la barra del título).
- **Agregar pistas** (`agregar_pistas.rs`): botón «+ Agregar pistas» arriba de las cabeceras y en el clic derecho. Ventanita con tres tipos e íconos dibujados (Audio, Instrumento / MIDI, Bus), cantidad (hasta 128), nombre opcional y «dentro de una carpeta nueva».
  - Arreglado: las opciones del menú del clic derecho no hacían nada (el menú se cerraba antes de ejecutar la acción). Por eso no agregaba la pista MIDI.
- **Vista de efectos:**
  - Todas las tarjetas tienen el alto del panel (el contenido se desplaza adentro) y reparten el ancho; con muchas, la fila se desplaza de lado.
  - **Gráficas funcionales** que se mueven con las perillas: ecos del delay (ping-pong izquierda y derecha), caída de la reverb con pre-delay, respuesta en frecuencia (EQ, Curves, filtro DJ, autofiltro), curva de saturación, LFO (auto-pan, phaser, flanger, chorus), pasos de la puerta rítmica, onda lo-fi y campo estéreo.
  - Arreglado: «Feedback» se mostraba en dB (ahora solo cuenta «dB» como palabra).
- **Editor de audio** (`editor_audio.rs`, pestaña «Audio», doble clic en una región de audio):
  - El archivo completo en dos carriles (L y R): la región en color y el resto en gris. Se desplaza sin límite, antes del comienzo y después del final.
  - Recortar con los tiradores Inicio y Fin sobre la onda (el audio queda en su lugar en la canción).
  - Ganancia: puntos de la línea de ganancia; clic agrega, arrastrar mueve, clic derecho o doble clic borra. Rueda: desplazar; Ctrl+rueda: zoom; «Ajustar a la región», «Todo el archivo», «Quitar puntos».
- **Inspector:** cabecera con el color, el nombre y el tipo de la pista; secciones separadas; inserts numerados (8 lugares) con encendido y nombre, que abren la vista de efectos.
- Se quitó el panel flotante viejo de efectos (`efectos_ui::abrir`); todo abre la vista de efectos.
- Capturas: `capturas-gtk/34-efectos-graficas.png`, `35-editor-audio.png` (`QUANTUM_PRUEBA_AUDIO=1`, `QUANTUM_PANEL=audio`) y `36-inspector.png`.
- **Siguiente:** editor de patrones por pasos.

### Avance: editor de patrones
- **Editor de patrones** (`patron.rs`, pestaña «Patrón» del panel de abajo, o Pista → «Editor de patrones»): la región MIDI elegida como rejilla de pasos.
  - Todo se escribe como notas normales de la región: se guarda, suena y se exporta igual, y se sigue editando en el piano roll. No cambia el formato.
  - **Carriles:** kit de batería GM (Bombo, Caja, Palmas, Aro, Hi-hats, Toms, Crash, Ride; los más usados arriba) o 16 notas seguidas desde la octava elegida.
  - **Opciones:** pasos (1–128), figura del paso (1/4 a 1/64, tresillos de 1/8 y 1/16, 1/16 con puntillo), swing (atrasa los pasos pares) y gate (largo de cada nota). Al cambiar una opción, el patrón se reescribe con los valores nuevos. La región crece si el patrón no entra.
  - **Rejilla:** clic prende o apaga un paso; arrastrar pinta o borra varios; clic derecho pone redobles (1 a 4 golpes dentro del paso); el paso que suena se ilumina. La intensidad del color muestra la velocidad.
  - **Velocidad:** fila de abajo con las barras del carril elegido (arrastrar).
  - «Repetir en toda la región» copia el patrón hasta el final; «Limpiar» lo borra. Todo se deshace.
- Captura: `capturas-gtk/37-patron.png` (`QUANTUM_PRUEBA_PATRON=1`, `QUANTUM_PANEL=patron`).

### Avance: MIDI Learn (perillas y faders del teclado)
- **Lógica en el núcleo** (`nucleo::controles`, con pruebas): asignaciones (CC, destino) para volumen y panorama de cualquier pista o del Master (`vol:i`, `pan:i`, `-1` = Master) y para cualquier parámetro de un efecto (`fx:i:f:k`). Se aprende con la próxima perilla que se mueva; una perilla nueva al mismo destino reemplaza a la anterior. Los controles asignados no llegan a los instrumentos (`engine::tomar_controles`). Al borrar una pista, sus asignaciones se quitan y las de las siguientes se corren.
- **Dónde se asigna:**
  - clic derecho en una perilla de la vista de efectos;
  - clic derecho en el fader o el panorama del mixer (también el del Master);
  - sección «Controles MIDI» del inspector, con «Aprender: Volumen · Panorama» y la lista de lo asignado con su botón para quitar.
- **A la vista:** las perillas asignadas muestran «CC n»; la barra de estado guía el aprendizaje y confirma la asignación.
- Se guarda con la canción (campo `controles_midi` del formato, que ya existía; `nucleo::cancion::guardar_controles`).
- Captura: `capturas-gtk/38-midi-learn.png`.

### Avance: menú de pista, volumen en las cabeceras, vúmetros, cierre seguro y pulido
- **Cierre seguro:** una sola pregunta, «¿Deseas cerrar esta sesión?», con Guardar / Cerrar sin guardar / Cancelar.
  - Vale al cerrar la ventana, al salir (Ctrl+Q y el menú, que antes cerraban sin preguntar y perdían los cambios), al abrir otra canción y al crear una nueva.
  - Si guardar falla, lo avisa y no cierra.
  - El autoguardado sigue cada N minutos (Preferencias).
- **Menú de la pista** (clic derecho en la cabecera; `menu.rs`, letra de 12.5 px, ícono por opción y atajo), para la pista o las elegidas:
  - Imagen de la pista (10 imágenes dibujadas: batería, percusión, bajo, guitarra, teclado, sintetizador, voz, cuerdas, vientos, efectos), cambiar nombre, duplicar, desactivar o activar, eliminar.
  - Automatizar volumen o panorama.
  - Fijar arriba, agrupar o desagrupar, mover a una carpeta nueva (también con grupo), crear VCA.
  - Enviar a un efecto nuevo (bus con reverb y envío), enviar a un grupo nuevo (bus con la salida de las pistas).
  - Controlar el volumen con una perilla MIDI.
  - El menú de un lugar vacío también tiene el estilo nuevo.
- **Formato:** `TrackState::icono` y `::desactivada` (opcionales). Desactivada: en mute y apagada en el arreglo.
- **Desagrupar** ahora deshace el grupo entero de la pista elegida (antes fallaba si las pistas marcadas no eran del grupo).
- **Volumen en cada cabecera:** fader horizontal con el vúmetro integrado (degradé continuo, pico que cae, marca de 0 dB), la tapa y los dB. Arrastrar (en grupo, todas) y doble clic: 0 dB.
- **Vúmetros modernos** en las cabeceras, el mixer y la barra de transporte (degradé continuo en un riel oscuro).
- **Compresor y Opto:** curva, barra de reducción en degradé y el historial más ancho (sin la aguja que se encimaba).
- **Estilos parejos:** todos los botones, desplegables, campos y números con 26 px de alto. Los menús y listas desplegables tienen un solo estilo, sin el resaltado raro al pasar el mouse.
- **Carriles** de marcadores, acordes y tempo más altos (22 px).
- **Panel de abajo:** sube sin tope (la página de inicio ya no le impone su alto mínimo al arreglo).
- **Pendiente de lo pedido:** automatizar la ganancia de entrada (pre-gain) y marcar la pista de referencia necesitan cambios en el motor.
- Capturas: `capturas-gtk/39-faders-vu.png` y `40-pistas-imagen.png`.

### Avance: efectos más sobrios y legibles, más presets y letra más grande
- **Vista de efectos:**
  - Tarjetas de ancho fijo (250 px; el EQ, 380 px) en vez de estirarse a todo el panel; los editores propios toman el ancho de la tarjeta.
  - Colores de categoría sobrios: cabecera translúcida con una línea de su color abajo.
  - Gráficas más visibles: líneas más gruesas y claras, rejilla y rótulos más grandes.
  - Perillas más grandes, con nombre de 10 px y valor de 11 px en negrita.
- **Más presets:**
  - Compresor: guitarra acústica, piano, bombo, caja, master suave.
  - Delay: slapback, doblador, eco de voz, eco largo de guitarra, ping-pong ancho, dub.
  - Reverb: habitación chica, placa de voz, sala de conciertos, catedral, ambiente de batería, pad etéreo.
  - Drive: cinta, bajo saturado, voz de radio, fuzz.
  - EQ: piano claro, caja con cuerpo.
  - Nuevos: filtro DJ, puerta rítmica y utilidad.
  - La prueba verifica que cada preset nombra parámetros reales.
- **Letra más grande en todo el DAW:** base de 12 px; leyendas, información, botones, regla, cabeceras de pista y mixer, un punto más.
- Captura: `capturas-gtk/41-efectos-sobrios.png`.

### Avance: reproductor de la biblioteca, Play en verde, transporte y loop con clic derecho
- **Reproductor de la biblioteca** (abajo del panel): la onda del archivo que se escucha (lo ya escuchado en azul, el cursor) con Reproducir y Detener; clic en la onda: escuchar desde ahí.
- **Play en verde** mientras suena.
- **Recuadro central del transporte** con su propio color (azul oscuro con borde).
- **Clic derecho en la regla o sobre el rango elegido:** hacer loop con el rango, borrar lo que hay en el rango, encender o apagar el loop, quitar el loop. Al quitar el loop se apaga el botón Loop y se redibuja el arreglo.
- `QUANTUM_PRUEBA_PREESCUCHA=archivo` (captura `capturas-gtk/42-reproductor.png`).

### Avance: inserts editables desde el mixer, copiar efectos, acciones al reproducir y video
- **Inspector:** cada insert cargado tiene su ✕ para quitarlo.
- **Mixer:**
  - Clic en un insert abre la **edición rápida**: encendido, presets y una barrita por parámetro con su valor (doble clic: valor por defecto), sin ir a la vista de efectos.
  - Clic derecho en un insert: editar aquí, abrir en la vista de efectos, **copiar el efecto con su configuración**, **pegarlo en otro insert** (de cualquier pista o del Master), encender o apagar, quitar.
- **Mientras suena:** la vista ya no sigue al cursor mientras se arrastra algo (región, fader, rango, loop, acorde, marcador, video), así mover, recortar o estirar no se corre bajo el mouse. Nota: si la pista tiene automatización de volumen, la automatización manda sobre el fader mientras suena.
- **Video** (`nucleo::video`, con pruebas; necesita `ffmpeg` y `ffprobe`):
  - Pista → «Importar video…», clic derecho en el arreglo o el tipo «Video» de «Agregar pistas».
  - Copia el archivo a `Video/` de la canción, crea la pista de video en el cursor y una pista con su audio.
  - Las miniaturas (4 por segundo, 320 px) se sacan en otro hilo, en `Video/.cuadros <nombre>/`.
  - En el arreglo, la región de video es una tira de fotogramas y se arrastra para moverla (con imán).
  - **Visor de video** (Ver → «Visor de video», o doble clic en la región): muestra el fotograma del cursor, sincronizado al reproducir.
  - Se guarda con la canción (campos `video` y `video_start` del formato, que ya existían).
  - Las pistas de video no muestran fader ni vúmetro.
- El fader de las cabeceras aparece en las pistas de 84 px o más.
- Captura: `capturas-gtk/43-video.png` (`QUANTUM_IMPORTAR_VIDEO=archivo`, sobre una copia de la canción).

### Avance: pistas bien distinguibles
- **Regiones de color pleno** (degradé suave) con borde más oscuro; el nombre va en una etiqueta chica arriba a la izquierda; la onda y las notas MIDI, en un tono oscuro del color de la pista.
- **Cabeceras:** sin imagen elegida se ve el ícono del tipo de pista (onda: audio; teclado: instrumento; flechas: bus; película: video). Los botones tienen borde y se distinguen aunque estén apagados.
- **Menú contextual:** lo que borra (eliminar, quitar) va en rojo.
- Captura: `capturas-gtk/44-regiones-color.png`.

### Avance: ganancia de cada clip
- **Línea de ganancia** en la parte de arriba de cada clip (0 dB cerca del borde de arriba, −48 dB abajo), tenue siempre y marcada con su tirador y los dB al pasar el mouse o arrastrar.
- Arrastrar arriba o abajo cambia la ganancia del clip (0.15 dB por píxel, de −48 a +12 dB; en −48 queda en silencio). La onda crece o se achica. Doble clic: 0 dB. Cursor ↕ y ayuda con el valor.
- En un grupo con edición vinculada, las regiones que empiezan juntas cambian igual. Se deshace y se guarda (la ganancia de la región ya era parte del formato).
- Captura: `capturas-gtk/45-ganancia-clip.png`.

### Avance: fluidez
- **Medido** mientras suena: el arreglo no se redibuja entero y el reloj de la interfaz tarda 0.06 ms por vuelta. Lo entrecortado era el cursor: avanzaba con un temporizador de 30 cuadros por segundo, desfasado del refresco de la pantalla, y se movía cambiando el margen de un widget (GTK recalculaba la disposición en cada salto).
- **Cursor de reproducción** en una capa propia que se dibuja sola, movida con cada cuadro de la pantalla (reloj de cuadros de GTK, al ritmo del monitor), sin recalcular la disposición; con cabeza en la regla. El seguimiento de la vista también va con cada cuadro.
- **Vista de efectos:** las perillas y gráficas solo se redibujan si cambió algún valor (antes, todas a 30 cuadros por segundo).

### Avance: separar en pistas (IA)
- **Ventana «Separar en pistas (IA)»** desde el menú de la región: voz, batería, bajo, guitarra, piano y otros (las que se elijan; lo demás puede ir junto en «Resto»), motor de procesador o de GPU NVIDIA con su instalación, avance y cancelar.
- Las pistas nuevas se escriben como WAV en la canción, quedan alineadas con la región, con el color y el ícono de su instrumento, y la región original se silencia (Ctrl+Z lo deshace).
- Los hilos del separador dependen del largo del audio (con audio corto y muchos hilos se caía). La lógica está en `nucleo::separar` y la usan las dos interfaces.
- Captura: `capturas-gtk/46-separar.png`.

### Avance: afinación de voz
- **Pestaña «Afinación»** en el panel de abajo (también «Afinar la voz…» en el menú de la región): la región de audio elegida se analiza nota por nota en otro hilo.
- Rejilla de tonos con teclado a la izquierda (las notas de la escala más marcadas), la curva de lo que se cantó y cada nota como una pieza: naranja si se cambió, con su lugar original punteado.
- Arrastrar una nota la mueve de a semitono (Mayús: libre); Ctrl o Mayús al hacer clic eligen varias y se mueven juntas; doble clic la vuelve a su lugar.
- «Corregir a la escala» con escala, tónica y fuerza; «Enderezar» y «Vibrato» para las notas elegidas (o todas); «Restablecer».
- «Aplicar a la región» procesa en otro hilo (sin cambiar el largo ni el timbre), escribe un WAV nuevo en la canción y la región pasa a usarlo (Ctrl+Z la devuelve); después se vuelve a analizar.
- Captura: `capturas-gtk/47-afinacion.png`.

### Avance: QUANTUM Sync (igualar voces)
- **Ventana de carriles:** uno por pista de audio con su onda en el tiempo, la guía arriba (con su insignia) y las demás debajo, con la guía tenue detrás para comparar. Regla en segundos, zoom (Ctrl+rueda, botones, «Ver todo») y desplazamiento (Mayús+rueda).
- **Rango:** arrastrar sobre las ondas marca lo que se iguala (un clic lo quita); sin rango, toda la pista; o «Solo el loop».
- **Antes y después:** «Igualar» calcula en otro hilo y muestra cada carril como «Antes», «Después» o «Los dos» (la original en contorno y la igualada encima). Cada carril se escucha antes o después (solo o con la guía de fondo), con cursor.
- Ajustes de tiempo, tono, volumen y margen. «Aplicar a las pistas» reemplaza las regiones por WAV igualados en la canción (un solo Ctrl+Z); «Descartar» lo olvida.
- Menú nuevo **Audio** en la barra: afinar la voz, QUANTUM Sync y separar con IA.
- **Reproductor propio:** suena la mezcla de todas las pistas (la guía incluida) desde el cabezal (un clic en las ondas), en el rango o en todo; reproducir/pausar (Espacio), al principio, parar, reloj y «Repetir». «Versión: Antes / Después» cambia sin cortar donde va. Cada carril tiene **M** (sale de la mezcla) y **S** (suena solo esa; con S en varias, suenan esas); «Que suenen todas» las quita. La suma no satura. M y S son solo para escuchar ahí: no tocan la canción.
- **Aplicar solo a las elegidas:** «Igualar» viene sin marcar (salvo las pistas marcadas en el arreglo) y «Aplicar» cambia solo las que siguen marcadas; un resultado mudo nunca reemplaza una región. «Deshacer lo aplicado» (o Ctrl+Z en la ventana) vuelve las pistas atrás y relee las ondas.
- **Cursor fluido:** entre bloque y bloque de audio la posición se estima con el reloj (`suave.rs`), en el arreglo y en Sync.
- Captura: `capturas-gtk/48-sync.png`.

### Avance: apartado QUANTUM en la biblioteca
- **Pestaña «QUANTUM»** (la primera del panel de la derecha): herramientas (Sync, afinación, separar con IA), efectos propios por categoría, el sintetizador y las librerías de instrumentos por categoría.
- Doble clic o arrastrar: las herramientas se abren (soltadas sobre una pista, con su región); los efectos van a la pista; las librerías instaladas crean una pista (o se ponen en la pista de instrumento donde se sueltan); las que faltan se descargan.
- En «Efectos» y en «Agregar efecto» de la vista de efectos, primero las herramientas y efectos de QUANTUM y después los plugins (VST3 · VST2 · LV2) bajo su propio título.
- El sampler entiende `#include` y `#define` de SFZ (las librerías que los usan no cargaban).
- Captura: `capturas-gtk/49-biblioteca-quantum.png`.

### Avance: Matizar, primera parte (10-12-2026)
- **La pestaña «Afinación» pasa a ser «Matizar»** (también en el menú Audio, el menú de la región y la biblioteca).
- **Ocho herramientas** con su tecla (1 a 8) y un botón cada una:
  - **Tono y tiempo:** como antes (arriba o abajo, tono; de lado, correr; borde, alargar).
  - **Deriva, Vibrato, Transición, Volumen y Formantes:** arrastrar arriba o abajo sobre la nota cambia ese valor en las notas elegidas; el valor se ve arriba de la nota y en el título; doble clic lo vuelve al original.
  - **Cortar:** un clic corta la nota ahí; un clic sobre la línea entre dos notas pegadas las une.
  - **Lápiz:** dibuja la curva de tono a mano (solo donde hay voz); Mayús borra; «Borrar el dibujo» la quita entera.
- **Zoom** en el tiempo y en los tonos: botones, Ctrl+rueda (en el tiempo, donde está el mouse), Alt+rueda (tonos), rueda (subir o bajar), Mayús+rueda (de lado) y «Ver todo». Regla de segundos arriba que se ajusta al zoom (hasta 0,01 s). Al abrir, la vista de tonos ignora los saltos sueltos del análisis.
- **Dibujo:** cada nota tiene la forma de su volumen; se ven la curva cantada (tenue), la que va a sonar (donde cambia) y el dibujo del lápiz; notas pegadas con un píxel de aire; con filas bajas, el teclado nombra solo los Do.
- **Sibilantes dB** para toda la región (el motor ya lo tenía, ahora se usa).
- **Deshacer propio:** con el editor enfocado, Ctrl+Z / Ctrl+Mayús+Z deshacen lo editado en Matizar (hasta 200 pasos) y no la canción.
- **Motor:** `afinacion::matizar` junta tono, dibujo, sibilancias y tiempo (prueba `matizar_junta_dibujo_y_tiempo`). Se guardan el dibujo y las sibilancias al lado del audio (`afinacion_guardada`, campos nuevos opcionales: los archivos de antes se siguen abriendo). El WAV nuevo lleva «matizada» en el nombre.
- **Probado en la app** (copia de «Campo Abierto», pista «vz elsa», 33 notas): zoom, vibrato al 200 %, lápiz, Ctrl+Z dos veces, cortar, y «Aplicar» escribió el WAV y guardó 33 notas y 130 puntos dibujados, que volvieron al reabrir.
- **Falta (siguientes partes de E2):** ediciones no destructivas en la región, varias voces a la vez, espectrograma, macros, audio a MIDI y escuchar al instante sin «Escuchar».
- Captura: `capturas-gtk/79-matizar.png`.

### Avance: Matizar suena limpio, suena al tocar y es claro (10-12-2026)
- **Sonido al cambiar el tono** (se oía «roto, como en el agua»): en el PSOLA, las marcas de cada período se buscan en la voz filtrada (pasa bajos de ~900 Hz, ida y vuelta) en lugar del pico de la onda cruda, que con ruido y reverberación saltaba de lugar; y cada grano dura dos períodos del original (antes, al bajar el tono, juntaba más pulsos y sonaba a eco).
  - Medido con `cargo run --release -p engine --example matizar_calidad -- voz.wav` (periodicidad, 1 = limpio) en «vz elsa» de «Campo Abierto»: original 0,9345; antes +0,5 st 0,924 y +2 st 0,927; ahora 0,931, 0,936, −2 st 0,932, +5 st 0,944, −5 st 0,939. En «vz guido» también queda al nivel del original.
  - `afinacion::periodicidad` queda pública y hay prueba nueva `cambiar_el_tono_no_rompe_la_voz` (voz con vibrato y tres formantes, ±2 y ±5 st).
- **Tocar una nota la hace sonar** (con un cursor naranja mientras suena), como va a quedar: la región editada se calcula sola en otro hilo cuando lo editado queda quieto 250 ms; si todavía no está, suena la original y lo avisa. «Escuchar» arranca al instante si ya está calculada.
- **Mover libre:** el tono se arrastra sin saltos (microediciones, se ve «Fa4 +0,34 st» en el título); el botón **imán** (o Mayús) vuelve a mover de a semitono.
- **Barra de herramientas solo con íconos** dibujados (tono, deriva, vibrato, transición, volumen, formantes, cortar, lápiz, imán, zoom de tiempo y de tonos, ver todo, borrar el dibujo), botones grandes (38 × 34) y separados, con la herramienta elegida en naranja; el nombre y la tecla, en la ayuda.
- **Aspecto claro:** fondo de hoja gris claro, franjas de semitono (las de la escala más claras), línea más marcada en cada Do, teclado de piano a la izquierda, notas en ámbar (naranja las cambiadas, rojizo las elegidas) con borde oscuro y la forma de su volumen más marcada, curva cantada gris oscuro, la que va a sonar en azul y el lápiz en magenta.
- **Probado en la app:** tocar una nota (cursor naranja), mover +0,34 st libre, zoom y herramientas.
- **Falta:** que lo editado suene también con el transporte (no destructivo en la región); con el panel bajo, los controles de abajo le quitan alto al editor.
- Captura: `capturas-gtk/80-matizar-claro.png`.

### Avance: Matizar no destructivo, con el transporte del DAW y sin «agua» entre notas (10-12-2026)
- **El «agua» al final de cada edición:** la curva de destino volvía al tono original al final de cada nota y subía otra vez en la siguiente (se veía como pozos en la curva azul). Ahora:
  - entre dos notas pegadas (o casi), la corrección pasa de una a la otra sin volver: la siguiente entra desde lo que estaba corrida la anterior y el hueco con voz se rellena en línea recta;
  - si la frase termina, la nota se queda con el tono nuevo hasta el final; si sigue voz sin nota, vuelve de a poco (50 ms, antes 15);
  - se sintetiza la frase entera donde algo cambia (de silencio a silencio, más 20 ms), así el paso entre lo sintetizado y lo original cae donde no hay voz.
  - Prueba nueva `dos_notas_pegadas_movidas_no_vuelven_al_original_entre_ellas`; el ejemplo `matizar_calidad` mide también los finales de una nota movida sola.
- **No destructivo:** lo editado se aplica solo a la región cuando se deja de editar (250 ms): la región suena con el transporte del DAW, el original no se toca y Ctrl+Z en Matizar vuelve atrás (y la región con él). La versión editada va a un WAV propio de la región («… matizada …», siempre el mismo, escrito en otro hilo con archivo de paso y renombrado) con sus ediciones al lado. Se quitaron «Escuchar» y «Aplicar a la región».
- **Clic en un lugar vacío** lleva el cursor del DAW ahí (Espacio reproduce desde ahí); **arrastrar en vacío** elige las notas del recuadro (Ctrl o Mayús suman).
- **Probado en la app:** cursor con un clic, recuadro que eligió 10 notas, mover las elegidas +1,37 st, y la región se aplicó sola (WAV y ediciones en «Audio Files», título con «•»); `QUANTUM_PRUEBA_AFINAR=1` también se aplica solo.
- **Falta:** Ctrl+Z del DAW (con el foco fuera de Matizar) no deshace lo de Matizar; si una edición de tiempo alarga la región, puede pisar la siguiente.
- Captura: `capturas-gtk/81-matizar-no-destructivo.png`.

### Avance: Matizar fluido, con escucha en vivo y ayudas claras (10-12-2026)
- **Tono fluido (sin «saltitos»):** nueva medida `afinacion::temblor` (cuánto tiembla el tono que sale contra el pedido, en centésimas) y prueba `el_tono_corrido_no_tiembla`. En el PSOLA:
  - la razón de tono, el tono y los formantes se interpolan entre los tramos del análisis (antes cambiaban de a saltos de 5 ms);
  - las marcas de cada período van con decimales (pico por parábola) y los granos se ubican en su lugar exacto, leyendo el original interpolado;
  - al solo correr una nota, los granos nuevos se separan por el período real de la voz (sin el ruido del análisis); donde se endereza, se quita vibrato, hay transición o se dibujó, por el del tono pedido, para que salga exacto (`absoluto_por_tramo`, mezcla entre las dos);
  - medido: voz con vibrato +0,37 st de 7,4 a 1,8 centésimas; voz real («vz elsa») de 18–22 a 6–13 centésimas (con un corrimiento de 1 centésima, la medida misma da 6,6); enderezar sigue exacto (0,1 centésimas).
  - Se probó mezclar los dos períodos vecinos en cada grano: no mejoraba el temblor y ahondaba los pozos de volumen; se descartó.
- **Escucha en vivo al arrastrar:** al tomar una nota suena en bucle y cada movimiento (tono, deriva, vibrato, transición, volumen, formantes) se oye al instante: un hilo propio vuelve a calcular solo ese tramo (con 40 ms antes y después) y el bucle cambia sin cortar, en el mismo lugar. Al soltar, termina la vuelta y se calla.
- **Ayudas claras:** cada herramienta y cada control dicen para qué sirven y cómo se usan (con su tecla, el rango y qué hace el doble clic).
- **Probado en la app:** ayuda de «Transición», arrastrar una nota a Sol#4 (+2,01) con el cursor de la escucha corriendo.

### Avance: Matizar sin golpes de ruido al final de la frase y fluido maximizado (10-12-2026)
- **El golpe de ruido al terminar la frase:** el análisis leía el segundo armónico (o el tercero) y quedaba una octava arriba (o octava y quinta) por 65 a 300 ms, muchas veces hasta el final de la frase; con ese tono falso los granos salían del tamaño equivocado (golpe de ruido) y la curva azul se disparaba (y el relleno entre notas la tiraba al fondo). Ahora, en `limpiar`:
  - `corregir_octavas`: para cada frase se elige tramo por tramo la octava (la leída, ±12 o ±19) que hace la línea más continua (programación dinámica: cambiar de octava cuesta un poco por tramo, saltar cuesta lo que se salta). Un salto de octava cantado y sostenido se respeta.
  - Un valor que queda lejos de la mediana de lo de antes y de lo de después (40 ms) se repara; al principio o al final de una frase, se quita.
  - El relleno entre dos notas no se aleja más de 3 semitonos de lo que se movió cada una.
  - Medido con el ejemplo nuevo `matizar_saltos`: en «vz elsa» había 27 saltos falsos de octava; quedan 0 (también 0 en «vz guido»). Las notas falsas arriba desaparecen (33 → 24 notas reales). Pruebas nuevas: `corrige_saltos_de_octava_largos_y_respeta_los_cantados` y `un_salto_falso_al_final_de_la_frase_se_quita`.
- **Fluido maximizado:** los cursores de Matizar (del DAW y de la escucha) son franjas angostas encima del editor que se corren; el editor ya no se vuelve a pintar entero en cada cuadro mientras suena.
- Captura: `capturas-gtk/82-matizar-sin-saltos.png`.

### Avance: Matizar sin estela detrás de lo editado (10-12-2026)
- **La «estela» que saltaba detrás de las notas editadas** (y el golpe al empezar o terminar la frase, como un error de búfer de la tarjeta): desde que se sintetiza la frase entera, lo que no se tocó también pasaba por el PSOLA con razón 1, y los granos nuevos se separaban por el promedio de los períodos de cada lado; de a poco se corrían de las marcas del original y cada tanto se repetía o se salteaba un período. Ahora:
  - cada grano nuevo se separa por la distancia exacta a la marca siguiente: con la razón en 1, cada grano cae justo donde estaba y sale idéntico al original;
  - cuando el tono vuelve a ser el original después de una nota editada, los granos se vuelven a alinear de a poco con las marcas (solo donde se corre la nota; donde se endereza o se copia una curva, no, porque ahí la razón anda cerca de 1 para corregir).
- **Medido:** prueba nueva `lo_que_no_se_toco_queda_igual` (frase de 4 notas, una movida): lo que no se tocó cambiaba 0,265; ahora 0,002. En «vz elsa» (ejemplo `matizar_calidad`, medida nueva de estela): 0,93 → 0,10. Además, sin cambio de tono el temblor baja de 7 a 0,6 centésimas, con vibrato a 0,7–1,5, y el pozo de volumen al final de una nota mejora de 0,72 a 0,77. Enderezar y Sync siguen exactos (todas las pruebas del motor pasan).

### Avance: la escucha en vivo suena igual que lo aplicado (10-12-2026)
- **El salto al editar una nota después de otra ya editada** (la segunda nota de una frase, o la frase que sigue): la escucha en vivo calculaba solo el tramo de la nota (40 ms antes y después). Si ese tramo empezaba en medio de lo ya editado (la primera nota y el hueco entre las dos), salía distinto de la región aplicada: medido con el ejemplo nuevo `matizar_clics` (el caso de la captura: «vz elsa», las dos primeras notas +0,39 st), la segunda nota difería 0,76 del cálculo entero.
  - Ahora la escucha calcula la frase entera que contiene la nota (`afinacion::frase_de`: hasta silencios de más de 150 ms) y suena solo la nota: diferencia 0,000–0,005 en todas las notas. Una frase tarda poco (la región entera de 9,2 s, 37 ms).
  - En los silencios de verdad (30 ms o más), las marcas sin voz van sobre una grilla fija de 5 ms, así la frase siguiente empieza igual se calcule entera o sola; el realineado acepta hasta un paso de esa grilla.
  - Prueba nueva `la_frase_sola_suena_igual_que_toda_la_region` (dos frases, notas seguidas movidas). La estela y las demás medidas quedan igual (estela sintética 0,002; real 0,099).
- `matizar_clics` también busca clics de altas frecuencias y dónde el tono que sale se aleja del pedido.

### Avance: Matizar sin pico al final de la frase y medición de fluidez (10-12-2026)
- **El pico al editar la segunda nota de la frase** («vz elsa», la nota de 0,93 a 1,12 s): entre esa nota y la siguiente hay un corte sin voz de unos 30 ms, pero el motor las tomaba como pegadas y hacía arrancar la siguiente (sin editar) con la corrección, bajándola al original en 15 ms (con +1 st: 63,14 → 61,95 en 15 ms). Ahora:
  - dos notas están «unidas» solo si la voz sigue sin corte entre ellas; si no, cada una va por su lado (sin arrastrar la corrección ni rellenar el hueco);
  - una nota después de un silencio arranca directo en su tono nuevo; entre dos notas unidas corridas distinto, el paso dura 40 ms (antes 15).
- **Clics en el PSOLA** encontrados con el ejemplo `matizar_clics` (busca saltos de altas frecuencias y escalones muestra por muestra):
  - el primer grano de cada tramo con voz y los granos sin voz van justo en su lugar (después de una nota editada quedaban corridos);
  - sin voz, la ventana de cada grano cubre hasta el siguiente (al realinear quedaba un hueco y el volumen caía a la mitad: un clic);
  - un grano con voz no lee el original fuera de su tramo con voz (copiaba adelantado el comienzo de la consonante que sigue), con un fundido de un cuarto de período en el límite (cortarlo de golpe hacía un escalón).
  - Medido en «vz elsa» (región de la captura): con todas las notas a +0,39 o +2 st ya no queda ningún clic fuerte; la estela detrás de notas editadas baja de 0,099 a 0,006 y sin cambio de tono el temblor queda en 0,33 centésimas. Lo único que queda marcado al bajar −0,5 st es el final de una respiración corrido 1,8 ms (misma energía que el original: no se agrega ruido).
- **Medición de fluidez:** con `QUANTUM_MEDIR=1`, cada segundo se escribe en la terminal el tamaño de la ventana, los cuadros por segundo, el más lento y cuánto tarda cada parte (arreglo, vúmetros, Matizar, mixer, el tick de Matizar y aplicar a la región). En una pantalla virtual de 3440×1400: arreglo 2,4 ms, Matizar 1,2 ms, aplicar a la región 1 ms. Falta medir en la pantalla del usuario (y probar con `GSK_RENDERER=ngl`).

### Avance: medición en la pantalla del usuario y menos trabajo de GTK (10-12-2026)
- **Medido en la pantalla del usuario** (3373×1408, con `QUANTUM_MEDIR=1`, Vulkan y OpenGL dan lo mismo): lo de QUANTUM es barato (Matizar ~1 ms por dibujo, arreglo 2–10 ms, tick del programa < 1 ms, aplicar a la región 1 ms), pero **GTK** gasta 7–10 ms por cuadro mientras suena y **85–100 ms cada vez que se redibuja el arreglo entero** (convertir el dibujo de cairo de casi 3400 píxeles de ancho en imagen para la placa). Ese era el tirón al editar en Matizar.
- **Cambios:**
  - el cursor del arreglo y la onda de la biblioteca ya no piden cuadros todo el tiempo: el cursor se sigue cuadro a cuadro solo mientras suena o cuando cambia (el programa lo despierta) y la onda solo mientras suena; quieto, 0 cuadros por segundo;
  - aplicar una edición de Matizar ya no redibuja el arreglo entero, salvo la primera vez (cambia el nombre de la región) o si cambia su largo.
  - La medición ahora incluye «GTK por cuadro» (de antes a después de pintar) y el tick completo del programa.
- **Falta (etapa E1):** dibujar el arreglo y Matizar con nodos de la placa (texturas de las ondas guardadas, rectángulos y texto como nodos) en lugar de cairo, para que redibujar no cueste lo que mide la pantalla.

### Avance: medición de los núcleos (28-11-2026)
- **Banco de pruebas:** `cargo run --release -p engine --example carga -- [segundos] [núcleos] [búferes]`. Arma solo una canción pesada (64 pistas de audio y 32 de instrumento, cada una con EQ, compresor y reverb y un envío; 8 buses con reverb y delay; master con EQ, compresor y limitador) y la procesa como en vivo, sin tarjeta de sonido (`Engine::sin_dispositivo`). Informa la carga promedio, p99 y pico, los bloques tarde, el desbalance entre hilos (`medir_hilos` / `tiempo_hilos`) y la parte que va en serie (`tiempo_paralelo`). `CARGA_SIN_REVERB=1` quita la reverb de cada pista.
- **Cambio en el motor:** el paso en paralelo ahora va **por niveles**. Nivel 0: las pistas que no reciben nada. Cada pista que recibe (un bus, un canal de batería, la que usa otra como sidechain) va un nivel después de las que le llegan. Los buses y las pistas con sidechain, que antes iban en un solo hilo, ahora también se reparten, y el sidechain siempre lee la clave ya terminada. Prueba: `en_paralelo_suena_igual_que_en_un_hilo`.
- **Números** (i7-8750H, 6 núcleos / 12 hilos, laptop a 87 °C con el gobernador `powersave`; 10 s a 48 kHz):

  | Búfer | 1 núcleo | 2 | 4 | 6 | 8 | 12 | Tarde con 8 |
  |---|---|---|---|---|---|---|---|
  | 64 | 257 % | 155 % | 98 % | 77 % | 80 % (×3,2) | 82 % | 34 de 6750 |
  | 128 | 252 % | 150 % | 94 % | 83 % | 72 % (×3,5) | 70 % | 10 de 3375 |
  | 256 | 253 % | 151 % | 90 % | 78 % | 69 % (×3,7) | 64 % | 2 de 1688 |

  Antes del cambio, con búfer 128 y 8 núcleos: 71,5 % (×3,47), con buses en un hilo.
- **Contra el «listo cuando»:**
  - ✅ con 8 núcleos la carga baja a menos de la mitad (×3,5 con búfer 128);
  - ✅ ningún hilo trabaja más del doble del promedio (desbalance entre 1,00 y 1,23);
  - ❌ esta canción no suena sin cortes en este equipo: en un solo núcleo pide el 250 % y con 8 queda en el 72 %, con picos de más del 100 %;
  - la parte en serie (mezcla y master) es solo del 6 al 18 % del bloque.
- **Por qué no rinde más:** con 2 hilos en núcleos físicos distintos rinde ×1,5, no ×2, aunque solo el 6 % va en serie. Cada pista tarda más cuando trabajan varios núcleos: la laptop baja la frecuencia por temperatura y energía, y los dos hilos de un mismo núcleo físico (HT) dan poco (núcleos 0 y 6: ×1,13). Más de 8 hilos no mejora y empeora el p99 con búfer 64, así que el tope de 8 (`nucleos_audio`) queda.
- **Pendiente:**
  - repetir en un equipo de escritorio y con el gobernador `performance`;
  - probar 10 minutos con una canción realista (menos reverbs por pista, que es lo habitual);
  - ver si los hilos de rayon, que se duermen entre bloques, tardan en despertar en vivo (en el banco no se notan).

### Avance: medición en vivo (03-12-2026)
- **Banco:** `carga` ahora tiene `--en-vivo` (cada bloque espera su turno como lo pediría la tarjeta, con prioridad de tiempo real; cuenta los cortes con un búfer de margen) y `--realista` (48 pistas de audio y 16 de instrumento con EQ y compresor, 4 buses con reverb y delay). Ejemplo: `cargo run --release -p engine --example carga -- --realista --en-vivo 600 8 128`.
- **Despertar de los hilos:** no es el problema. Tras 2,7 ms dormidos, los 8 hilos de rayon empiezan en 50–70 µs (un 2 % del bloque por nivel).
- **El problema es la frecuencia del procesador:** con el modo de energía «equilibrado» (`powersave` / `balance_performance`), el procesador baja de ~3,1 GHz a ~1,3 GHz cuando trabaja a ratos. Por eso la canción realista con 8 núcleos y búfer 128 pide 21 % en bloques seguidos y 45–84 % en vivo, con decenas a cientos de cortes en 6 s (varía mucho de una prueba a otra).
- **Probado y descartado por ahora:** un hilo de prioridad mínima que gira mientras suena. Girando todo el tiempo, la carga queda en 27 % y sin cortes; girando la mitad de cada milisegundo, solo reduce los cortes a la mitad. Cuesta un núcleo entero mientras suena, así que no quedó en el motor.
- **Arreglado:** «Varios núcleos» de Preferencias no llegaba al motor en `quantum-gtk`. Ahora se aplica al arrancar y al cambiarlo.
- **Pendiente:** decidir cómo tratar el modo de energía (avisar cuando está en «equilibrado», o pedir «rendimiento» mientras suena) y repetir los 10 minutos con el modo «rendimiento».

### Avance: afinación con volumen, formantes y acordes (03-12-2026)
- **Formantes por nota** (`NotaVoz::formante`, en semitonos): en el PSOLA, cada grano se lee del original más rápido o más lento, con interpolación. El timbre sube o baja y el tono no cambia. Prueba `corre_los_formantes_sin_cambiar_el_tono`: con +4, el centro del espectro va de 590 a 725 Hz, y el tono se mueve 0,4 centésimas.
- **En la pestaña «Afinación»:**
  - «Volumen dB» (−24 a +12) y «Formantes» (−12 a +12) para las notas elegidas, o todas. Arriba de cada nota se ve lo cambiado: «−6.0 dB · F +4.0» si entra; en las notas cortas, un punto claro (volumen) o violeta (formantes).
  - «Volver a su lugar» del clic derecho también vuelve el volumen y los formantes.
- **Corregir a la escala o a los acordes:**
  - «Corregir a: Acordes de la canción» lleva cada nota a la nota más cercana del acorde que suena en el medio de la nota, según la pista de acordes. Sin acorde ahí, va a la escala (`afinacion::a_las_clases`, con prueba).
  - «Tonalidad de la canción» pone la tónica y la escala (mayor o menor) que mejor explican la pista de acordes (`asistente::tonalidad`).
- **Guardado:** las notas guardan los formantes como undécimo valor. Los archivos `.afinacion.json` de antes, con 10 valores, se siguen abriendo (con prueba).
- **Probado en la app** con una copia de la Demo (el bajo) y acordes Am · F · C · G: corregir a los acordes movió las 16 notas, y aplicar −6 dB y +4 de formantes escribió el WAV nuevo y sus notas con 11 valores.
- **Prueba:** `QUANTUM_PRUEBA_AFINAR=formantes` (aplica volumen y formantes) o `=acordes` (corrige a los acordes).
- Capturas: `capturas-gtk/75-afinacion-volumen-formantes.png` y `76-afinacion-acordes.png`.

### Avance: ventana, colores, pistas e Inicio → Audio (03-12-2026)
- **Ventana:**
  - **Cambiar de tamaño:** el ancho mínimo bajó de 1469 a 876 px. Lo imponían la barra de transporte (una sola fila que no se compactaba) y la página Master, que contaba aunque estuviera oculta (la pila medía todas sus páginas).
    - La pila ahora mide solo la página a la vista.
    - La barra de transporte se recorta en vez de agrandar la ventana, y por debajo de 1500 px oculta DSP, kHz y el tiempo de grabación libre.
  - **Cerrar:** Inicio era modal. Mientras se veía, la X y los bordes de la ventana principal no respondían. Ya no es modal: el DAW de atrás igual queda apagado mientras se ve. Al cerrar la ventana principal se cierra el programa entero, y el proceso termina aunque quede algún hilo vivo (audio, plugins).
- **Colores:**
  - Paleta nueva de 12 colores vivos (`nucleo::pista::COLORES`). Las pistas con un color de la paleta de antes pasan al vivo que le corresponde al abrir la canción (`color_vivo`, con prueba).
  - Las regiones se ven opacas y más luminosas, y la onda y las notas van casi negras con un tinte de la pista, para que contrasten.
  - **Elegir el color** (`color_ui.rs`): el cuadradito al lado del nombre en el inspector abre la paleta (con «Más colores…», el selector del sistema). Las muestras del inspector son más grandes, y el menú de la pista tiene «Color…». Va a las pistas elegidas, se deshace con Ctrl+Z, y el inspector se actualiza también cuando el color se cambia desde el menú.
  - Probado pulsando una muestra en la app real: el arreglo, la cabecera y el inspector cambian enseguida.
- **Pistas:**
  - **Ctrl+clic y Mayús+clic** eligen pistas desde cualquier parte de la cabecera (también sobre un botón o una columna, sin tocarlo) y desde un lugar vacío del carril. Con varias elegidas, el clic derecho muestra «Agrupar las elegidas» (Ctrl+G).
  - **Clic derecho** en un lugar vacío del carril de una pista abre el menú de esa pista (antes, el de agregar pistas, que sigue apareciendo debajo de la última).
  - **Doble clic** debajo de la última pista agrega una pista de audio.
  - **Menú de la pista:** «Color…», «Agregar un efecto (insert)…» e «Ícono de la pista…» (antes «Imagen…»). Un clic en el ícono de la cabecera también lo cambia.
- **Inicio → Audio:**
  - «Motor de audio»: Automático (PipeWire nativo si está en marcha, si no ALSA) o ALSA (`Ajustes::sistema`, que llega a `AudioConfig::sistema`).
  - «Guardar y reiniciar QUANTUM» guarda la configuración y vuelve a abrir el programa con la misma canción (si hay cambios sin guardar, pregunta antes). Probado: el proceso viejo se cierra y arranca uno nuevo.
  - La versión instalada se compila con PipeWire (como `install.sh`); probado: «Ahora: PipeWire · 48 kHz».
- **Arreglado:** «Varios núcleos» se aplica también al cambiarlo en Preferencias, sin reiniciar.
- **Sin probar con el mouse en la app** (el lienzo del arreglo no se puede pulsar desde las pruebas): el doble clic debajo de las pistas, el clic derecho en el carril y Ctrl/Mayús+clic sobre los botones de la cabecera.
- Capturas: `capturas-gtk/77-color-de-pista.png` y `78-inicio-motor-de-audio.png`.

### Avance: fase A, edición (28-11-2026)
- **Modos de edición** (`nucleo::barajar`): botón en la barra de herramientas, junto al imán, con **Libre · Rejilla · Shuffle · Spot** (Alt+1…4). El modo se guarda con la canción (`modo_edicion` en `proyecto.json`; 0 = rejilla, así las canciones viejas no cambian). Libre y Rejilla son el imán apagado o prendido, y N cambia entre los dos.
  - **Shuffle:** borrar una región (Supr, goma o menú) o un rango cierra el hueco. Recortarla por el inicio o el final la deja en su lugar y corre a las siguientes lo que cambió su largo. Moverla la saca de donde estaba y la mete donde se suelta: si cae sobre otra región, va justo antes de ella y corre a las que siguen. Las pistas del grupo con edición vinculada hacen lo mismo, y todo se deshace con un solo Ctrl+Z.
  - **Spot:** al soltar una región, o con un clic, se abre un recuadro para escribir su inicio exacto: compás|tiempo|tick (960 por tiempo, sigue el mapa de tempo), min:seg.ms o muestras. Enter mueve (con las del grupo) y Esc la deja donde estaba.
- **Herramienta inteligente** (botón junto a las herramientas, tecla Y; encendida por defecto). Con el puntero:
  - en la mitad de arriba de una región, arrastrar marca un rango y un clic lleva el cursor;
  - en la de abajo, mueve;
  - en la parte de abajo de la unión de dos regiones de audio juntas, arrastrar hace un fundido cruzado: la izquierda se alarga, la derecha empieza antes, tanto como dé el material de cada una, y las dos quedan con fundidos de potencia constante;
  - el cursor y la ayuda dicen qué va a pasar;
  - apagada, el puntero mueve y recorta como antes.
- **Carril de velocidades** en el piano roll (abajo, si el panel tiene más de 190 px):
  - un palito por nota, con las elegidas en blanco y su valor (o el rango) arriba;
  - arrastrar un palito lo cambia (si estaba elegido, todos los elegidos); en un acorde se toma el de punta más cercana al clic o los elegidos;
  - arrastrar en un lugar vacío dibuja; con Mayús, una recta (rampa);
  - doble clic escribe el valor exacto; clic derecho abre sumar, escalar %, comprimir % y al azar ±, para las elegidas o, si no hay, para todas (`nucleo::velocidad`).
- **Pruebas:** `nucleo::barajar` (shuffle y spot, hasta la muestra) y `nucleo::velocidad`.
- **Captura:** `capturas-gtk/50-carril-velocidades.png`. El arrastre con el mouse no se probó a mano: en esta sesión solo se sacaron capturas.

### Avance: fase B, grabar como en un estudio (28-11-2026)
- **Cada pista graba lo suyo** (`nucleo::grabacion`). Al empezar, cada pista de audio armada abre su WAV (24 bits, en «Audio Files»). Mientras graba, toma sus canales de la entrada con su ganancia, calcula su propia onda en vivo y manda lo suyo a escribir desde otro hilo (`Escritor`); la interfaz no espera al disco. Si el disco se atrasa más de 4 s, aparece un aviso. Ya no se guarda en memoria la entrada entera con todos sus canales: solo el estéreo de cada pista armada.
  - En el menú de la pista: **Armar las elegidas** y **Entradas seguidas a las elegidas** (1, 2, 3… en mono o 1-2, 3-4… en estéreo, hasta los canales de la interfaz).
  - **Falta:** lo grabado sigue en memoria para poder sonar (como todo el audio de la canción). Con 32 pistas durante 30 minutos serían unos 22 GB: para eso hace falta reproducir desde el disco. No se probó con una interfaz de muchas entradas.
- **Punch** (botón en el transporte, Mayús+P):
  - la zona es el rango marcado o, si no hay, el loop;
  - Ctrl+R empieza 2 s antes; la pista armada suena como siempre fuera de la zona (`Engine::en_punch`);
  - solo queda lo grabado dentro, con fundidos de 3 ms en los bordes para que no hagan clic;
  - sin loop, termina sola 1 s después de la zona;
  - en MIDI se reemplazan las notas de la zona;
  - funciona con la cuenta previa y con varias pistas armadas.
- **Tomas:**
  - grabando en loop, cada vuelta es una toma (`pasadas`: de un solo archivo por pista, cada vuelta es un tramo con su offset);
  - grabar encima de algo guarda lo de antes como la primera toma y lo nuevo como otra (`colocar_tomas`); la pista se queda con la última;
  - en MIDI, en loop, cada vuelta es una región; una sola pasada sin punch suma las notas como antes (overdub).
- **Comping** (`nucleo::tomas`):
  - las tomas se ven en carriles bajo la pista (se abren solas al grabar tomas; menú de la pista: mostrar u ocultar);
  - arrastrar en un carril lleva ese tramo de la toma a la pista, con fundidos de 5 ms en las uniones;
  - clic en la etiqueta del carril lleva la toma entera;
  - lo que la pista usa de cada toma se ve más claro;
  - las uniones son bordes de regiones normales: se mueven recortando, o con un fundido cruzado de la herramienta inteligente;
  - **Aplanar** olvida las tomas y deja lo armado.
  - Para escuchar una toma sola, se usa entera (clic en su etiqueta) y se vuelve con Ctrl+Z: todavía no hay botón de escucha por carril.
- **Playlists:** desde el menú de la pista, nueva (vacía), duplicar, cambiar el nombre, borrar y pasar a otra.
- **Formato:** las tomas van en `takes` (el campo que ya existía), si se ven en `show_takes`, y las playlists en `playlist` y `playlists` (nuevos). Las canciones viejas se abren igual. Todo se deshace con Ctrl+Z.
- **Pruebas:** pasadas con loop, latencia y punch; grabar encima guarda tomas; el WAV se escribe mientras se graba; usar un tramo o la toma entera; playlists; guardar y abrir tomas y playlists; entradas seguidas.
- **Captura:** `capturas-gtk/51-tomas-comping.png`. No se grabó con una interfaz de verdad en esta sesión.

### Avance: fase C, mezcla (28-11-2026)
- **Envíos pre y post fader, encendido** (motor: `Node::sends_pre`; pista: `envios_modo` con `ENVIO_PRE` y `ENVIO_APAGADO`; formato: `sends_modo`).
  - El envío pre fader sale después de los efectos y antes del fader y el panorama: suena aunque el fader esté abajo (prueba `el_envio_pre_fader_suena_con_el_fader_abajo`). Una pista en mute no manda nada.
  - En la tira del mixer, cada envío muestra su destino y su nivel como barra (violeta post, verde agua pre con «PRE», gris apagado). Se arrastra de lado para cambiar el nivel; con clic derecho: antes o después del fader, encender o apagar, 0 dB, quitar.
  - El inspector pasa de 8 a 10 lugares de insert, igual que el mixer.
- **Automatizar cualquier parámetro de un efecto** (`Pista::fx_auto`, `AutoFx`; motor: `Node::fx_auto`; formato: `fx_auto` con el índice del efecto, el parámetro y los puntos).
  - En el carril de automatización, la etiqueta de arriba («Volumen · cambiar») abre la lista: volumen, panorama, los carriles ya creados y cada parámetro de cada efecto de la pista. Al elegir uno se crea su carril, con un punto en el valor de ahora.
  - El motor pone el valor en la mitad de cada bloque, antes de los efectos, en vivo y al exportar (prueba `la_automatizacion_mueve_el_parametro_del_efecto`).
  - Los puntos se dibujan y se mueven como los de volumen (lápiz, puntero, goma) y todo se deshace.
  - **Falta:** escribir en vivo moviendo la perilla, los modos Tocar y Mantener, copiar y pegar puntos, y el nivel de los envíos.
- **Carpeta con bus** (`crear_bus_de_carpeta`, `rutear_carpetas`; formato: `bus_carpeta`).
  - «Mover a una carpeta nueva con bus» (menú de la pista o Pista → Carpeta con bus) crea la carpeta y un bus con su nombre y color, al final de la lista (así se procesa después de sus pistas).
  - El bus no se ve en el arreglo: la carpeta es su fila («2 pistas · con bus»). En el mixer es una tira con fader, inserts y envíos.
  - Las pistas de la carpeta salen al bus y recuerdan su salida de antes: al sacarlas de la carpeta, vuelven a ella. Plegada sigue sonando.
  - Si la carpeta se queda sin pistas, su bus queda como un bus común.
  - **Falta:** carpetas dentro de carpetas.
- **Pruebas:** envío pre fader, automatización de un efecto, guardar y abrir la automatización de efectos y los modos de envío, carpeta con bus (salidas, quitar una pista, carpeta vacía).
- **Capturas:** `capturas-gtk/52-mixer-envios-carpeta-bus.png` y `capturas-gtk/53-automatizar-efecto.png`. No se probó con el mouse en esta sesión.

### Avance: inspector más visual y agregar efectos ahí mismo (28-11-2026)
- **Inspector:**
  - más ancho (300 px) y con letra más grande;
  - arriba, una tarjeta teñida con el color de la pista: nombre grande, número y tipo, volumen y panorama con barras grandes y su valor, el vúmetro de la pista en vivo y los colores;
  - secciones con títulos más claros, controles más altos;
  - inserts como tarjetas («n de 10 lugares»), con un solo botón «+ Agregar efecto» al final.
- **Agregar un efecto sin ir a la vista de efectos:** el «+» de un insert libre en el mixer, y el de los inserts del inspector, abren el buscador de efectos y plugins ahí mismo (`rack::selector_efectos`, `rack::agregar_efecto_en`). «+N más» sigue abriendo la vista de efectos.
- **Captura:** `capturas-gtk/54-inspector-nuevo.png`.

### Avance: perillas de consola y perilla MIDI que escribe al grabar (28-11-2026)
- **Perillas redondas** (`perilla.rs`): volumen y panorama en la tarjeta del inspector, y la ganancia de entrada, son perillas de consola. Tienen cuerpo de metal con estrías, el arco del valor en el color de la pista (el panorama sale del centro), la marca blanca y el valor escrito debajo. Se giran arrastrando (Mayús: fino) o con la rueda; doble clic vuelve al valor por defecto (0 dB, centro).
- **Perilla MIDI y automatización** (`controles::carril_de`, `controles::escribir_punto`):
  - al moverla, el volumen o el panorama de la pista le hacen caso aunque haya automatización (antes el motor la volvía a poner en cada bloque y no se oía el cambio, por ejemplo tocando un instrumento);
  - grabando en una pista armada, de audio o de instrumento, lo que se mueve queda escrito como puntos de automatización (reemplaza lo que había en ese tramo);
  - lo mismo en el modo nuevo **Escribir** del inspector (Automatización: Leer · Apagada · Escribir), sin grabar;
  - al parar, la automatización escrita pasa al motor y vuelve a leerse.
- **Captura:** `capturas-gtk/55-inspector-perillas.png`.

### Avance: aspecto de equipo y sistema de diseño (28-11-2026)
- **Guía de diseño:** `docs/diseno-quantum.md` (colores, letra, medidas y controles de equipo).
- **Controles de equipo** (`perilla.rs`): perillas con falda de color, tapa moleteada, escala y números; teclas rectangulares todas del mismo tamaño; paneles negros con tornillos; ranuras con LED. Se usan en el mixer (panorama, I/M/S, inserts, envíos, salida), en las cabeceras de pista (●, FX, I, A, M, S) y en la tarjeta del inspector (volumen, panorama, ganancia).
- **Tema nuevo:** grises neutros de `#000000` a `#555555` en lugar del azulado, acento verde menta `#B2C6A5` / `#E7FFD9` en lugar del azul, esquinas de 3 px, todos los botones de 26 px (20 px los chicos), letra Rubik (con Noto Sans si no está instalada). Lo dibujado a mano usa los mismos colores.
- **Capturas:** `capturas-gtk/56-perillas-equipo.png`, `57-tema-arreglo.png` y `58-tema-mixer.png`.
- **Falta:**
  - pasar los editores de efectos y el piano roll a los controles de equipo;
  - las secciones plegables del mixer (plegado, semiplegado, desplegado).

### Avance: fuente Rubik (29-11-2026)
- Rubik (variable, de Light a Black) va dentro del programa (`assets/fonts/rubik/`, con `OFL.txt`). Al arrancar se escribe en `~/.cache/quantum/` y se registra en fontconfig solo para QUANTUM (`registrar_fuente`). La usan el tema de GTK y todo lo dibujado a mano.
- **Al empaquetar:** copiar `assets/fonts/rubik/OFL.txt` a la carpeta de licencias (lo pide la licencia OFL). En Windows y macOS todavía no se registra (se ve la fuente de respaldo).
- Captura: `capturas-gtk/59-fuente-rubik.png`.

### Avance: acento azul, inspector parejo y efectos en cada pista (29-11-2026)
- **Acento azul sobrio** (`#4A7BD0`, texto blanco) en lugar del verde menta, sobre los mismos grises neutros (ver `docs/diseno-quantum.md`).
- **Inspector parejo:** todos los controles de 28 px de alto y las etiquetas en una columna del mismo ancho. Volumen, panorama y ganancia son perillas del mismo tamaño. Los botones de envío («+ Bus nuevo», «→ Bus…») van uno debajo del otro y del mismo ancho; «Aprender» es una fila con dos botones iguales.
- **Efectos en cada pista, como en una consola:**
  - el botón **FX** de la cabecera abre ahí mismo los inserts de la pista (`rack::inserts_en`): los 10 lugares numerados, con encender, editar en el lugar (clic en el nombre), quitar y «+ Agregar efecto» con el buscador. Abajo, un acceso a la vista de efectos grande;
  - en las pistas altas, los inserts se ven en la cabecera (entre el nombre y el fader): clic en un efecto lo edita ahí, clic en «+ Agregar efecto» abre el buscador, y «+N más» abre la lista completa.
- **Captura:** `capturas-gtk/60-azul-inserts-pista.png`.

### Avance: fase D, efectos MIDI (29-11-2026)
- **Motor** (`engine::midi_fx`): una cadena MIDI en cada pista de instrumento, antes del instrumento (`Node::midi_fx`). Se procesa por bloque con búferes del hilo (sin pedir memoria en cada bloque), en vivo y al exportar.
  - **Arpegiador:** arriba, abajo, arriba y abajo, al azar y como se tocó; figura (1/4 a 1/32, con tresillos), octavas (1 a 4), gate, swing y velocidad fija o la tocada. Con la canción sonando sigue el tempo y se vuelve a sincronizar si el cursor salta (loop); con el transporte parado lleva su propio reloj, para tocarlo en vivo.
  - **Acordes:** mayor, menor, 7, maj7, m7, sus2, sus4, disminuido, aumentado y quinta; inversión, voicing abierto y bajo una octava abajo. Al soltar la tecla se apagan las mismas notas.
  - **Velocidad:** escala %, suma, curva, mínimo, máximo y azar.
- **Pista y formato:** `Pista::midi_fx`; se guardan en `midi_fx` (tipo, parámetros y apagado).
- **Interfaz** (`midi_fx_ui.rs`):
  - sección «Efectos MIDI» en el inspector de las pistas de instrumento y arriba del recuadro de inserts (botón FX);
  - cada efecto con encender, editar (clic en el nombre: perillas para los números y listas para las opciones), subir, bajar y quitar;
  - «+ Agregar efecto MIDI» y **«Aplicar a la región elegida»**, que escribe en la región las notas que salen de la cadena y después apaga los efectos (`grabacion::aplicar_midi_fx`, con `midi_fx::procesar_offline`).
- **Arreglo de paso:** «Tono (semitonos)» de la región arranca en 0 (mostraba −24).
- **Pruebas:** velocidad, acordes (tocan y sueltan las mismas notas), arpegiador (una por figura, y tras un salto atrás), aplicar fuera del tiempo real y a la región, guardar y abrir.
- **Falta:** presets de los efectos MIDI y que los acordes sigan la pista de acordes o la escala. No se probó con un teclado de verdad.
- **Captura:** `capturas-gtk/61-efectos-midi.png`.

### Avance: fase E, audio avanzado (29-11-2026)
- **Audio a MIDI** (`engine::a_midi`, `nucleo::edicion::a_midi`): en el menú de la región de audio, «Convertir a MIDI: melodía / ritmo (batería) / acordes». Se analiza en otro hilo y el resultado va en una pista de instrumento nueva, en el mismo lugar y del mismo largo que la región; se edita en el piano roll y se deshace con un Ctrl+Z.
  - **Melodía:** el análisis de tono de la afinación (YIN) dividido en notas; la velocidad sale del volumen. Prueba: una melodía de 5 notas sale con sus 5 notas exactas y cada una a menos de 30 ms de su lugar.
  - **Ritmo:** cada ataque, una nota corta; bombo (36), caja (38) o hi-hat (42) según cuánto grave o agudo tiene el golpe; la pista nueva usa el sintetizador como batería. Prueba: 4 golpes en su lugar y con su pieza.
  - **Acordes:** espectro por tramos y la suma de armónicos de cada nota, exigiendo que la fundamental suene (sin fantasmas una octava abajo). Prueba: un Do mayor sale como 60, 64 y 67.
- **Tiempo por partes** (`engine::estirar_por_tramos`, `marcas_cuantizar`): cada tramo entre dos marcas se estira solo (WSOLA, sin cambiar el tono), así el ataque queda intacto al principio de su tramo.
  - **«Cuantizar el audio a la rejilla»** (y una versión suave al 50 %): los ataques de la región van a la rejilla elegida. Prueba: una batería tocada fuera de tiempo queda con cada golpe a menos de 8 ms de la rejilla.
  - **«Seguir el tempo de la canción»:** detecta el tempo de la región (o su mitad o doble, el más cercano) y la ajusta al de la canción.
  - Se escribe un WAV nuevo y el original queda en la carpeta: se vuelve con Ctrl+Z.
- **Arreglo de paso:** `find_onsets` encuentra también un golpe justo al principio del audio.
- **Falta:**
  - marcadores de tiempo a mano dentro de la región (arrastrarlos) y que siga los cambios del mapa de tempo;
  - vista previa y sensibilidad al convertir a MIDI;
  - **edición de afinación por nota** (punto 13): sigue como estaba (la pestaña «Afinación»); faltan mover notas en el tiempo, cortarlas y unirlas, escuchar sin aplicar y guardar las ediciones con la región.

### Avance: lo que faltaba de la fase E (29-11-2026)
- **Convertir a MIDI con vista previa:** «Convertir a MIDI…» en el menú de la región abre un recuadro con el modo (melodía, ritmo, acordes), la **sensibilidad** y la **vista previa** de las notas encontradas. Se vuelve a analizar al cambiar algo (la sensibilidad, al soltarla), en otro hilo. «Crear pista con estas notas» pone el resultado en una pista de instrumento nueva.
- **Marcadores de tiempo a mano** (editor de audio, modo **Tiempo**): marcadores en los ataques, que se ponen solos. Arrastrar uno estira solo lo que hay entre sus vecinos, sin cambiar el tono; doble clic agrega uno; clic derecho lo quita. Al soltar se escribe el audio nuevo (`edicion::estirar_marcas`; se vuelve con Ctrl+Z).
- **Seguir el mapa de tempo:** «Seguir el tempo de la canción (con sus cambios)» pone cada tiempo de la región donde la canción llega a ese tiempo, también con cambios de tempo (`edicion::marcas_mapa`, `seguir_mapa`; prueba con un cambio de 120 a 60 BPM).
- **Afinación por nota** (`afinacion::cortar`, `unir`, `TiempoNota`, `marcas_tiempo`, `aplicar_con_tiempo`):
  - arrastrar arriba o abajo cambia el tono, como antes; **de lado corre la nota en el tiempo** (el primer movimiento decide); **desde el borde derecho, la alarga o la acorta**. El tiempo se aplica después del tono, estirando por tramos, sin cambiar el timbre;
  - clic derecho en una nota: **cortarla ahí**, **unirla con la siguiente** o volverla a su lugar; doble clic vuelve el tono y el tiempo;
  - **«▶ Escuchar»** toca la región con todo lo cambiado, sin aplicar (por el canal de escucha del motor);
  - **guardado:** al aplicar, las notas se escriben al lado del audio nuevo (`<archivo>.afinacion.json`, `nucleo::afinacion_guardada`) con el audio original y su tramo. Al volver a elegir la región, otro día también, se sigue editando desde el original con las notas donde quedaron. Probado con una copia de la Demo: después de aplicar, la región usa el audio afinado y la pestaña vuelve a mostrar las notas movidas y editables.
- **Falta:** formantes y volumen por nota, y que la afinación siga la pista de acordes y la tonalidad.
- **Captura:** `capturas-gtk/62-afinacion-guardada.png`.

### Avance: E1, la causa real de la lentitud al maximizar (11-12-2026)

- **Medido en la pantalla de 3440×1440** con `QUANTUM_MEDIR=auto` (nuevo: maximiza, reproduce 6 s,
  para y termina) y las fases de GTK separadas («GTK acomodar» y «GTK pintar»). GTK usa la placa
  (Vulkan, NVIDIA); lo caro era **pintar**: ~110 ms cada vez que se redibujaba el arreglo.
- **Por qué no se veía antes:** lo que se dibuja con cairo en un `DrawingArea` se graba y GTK lo pinta
  después, por software, al armar el cuadro; nuestro «arreglo 2 ms» medía solo la grabación. Pintándolo
  a una imagen para medir: 103 ms, de los que **88 ms eran las ondas** (un rectángulo de 1 px por
  columna, recortado con bordes redondeados).
- **Arreglo:** `onda.rs` arma la onda directo como máscara de píxeles (bordes suavizados, escala HiDPI)
  y la pinta de una vez. Se usa en las regiones y tomas del arreglo, el editor de audio y Sync.
  Ondas 88 → 3 ms; redibujo completo del arreglo en GTK ~110 → ~27 ms; al reproducir, ~5 ms por cuadro.
- Matizar ya era barato (~6 ms pintado de verdad). El reacomodo de ~60 ms que aparece una vez al
  arrancar es la biblioteca rearmando sus listas cuando termina la búsqueda de plugins.
- **Falta:** pasar el arreglo a nodos de la placa (texturas y rectángulos con `snapshot`) para bajar
  los ~27 ms del redibujo completo; la onda de la biblioteca usa todavía rectángulos.


### Avance: distribución nueva y botones redondos (11-12-2026)

Matizar queda en pausa; ahora todo es interfaz, con el funcionamiento de los DAW modernos como guía
(sin copiar su aspecto).

- **Transporte arriba:** una sola barra con el logo, Inicio y las vistas a la izquierda; al centro el
  tiempo, los compases, el transporte, el loop, el metrónomo, el tempo y la métrica; a la derecha el
  rendimiento, el vúmetro del master y los paneles. En ventanas angostas se ocultan primero los datos
  de rendimiento (menos de 1800 px) y después el vúmetro (menos de 1600 px); el ancho se vuelve a
  mirar al maximizar.
- **Herramientas de edición** (puntero, cuchilla, rejilla, imán, zoom) en una franja propia sobre el
  arreglo, junto a lo que editan.
- **Abajo, primero los dispositivos** de la pista elegida («Dispositivos»), después los editores
  (piano roll, patrón, audio, Matizar), el mixer y el teclado.
- **Botones de pista redondos** (`botones.rs`), en el arreglo y en el mixer, cada uno con su ícono y su
  color: grabar (punto rojo), efectos (barras turquesa), escuchar la entrada (flecha celeste),
  automatización (curva violeta), mute (parlante tachado naranja) y solo (auriculares amarillos).
  Apagados se ven con un anillo y el ícono de su color; encendidos, llenos de su color.
- **Transporte y herramientas redondos:** los botones de ícono son círculos iguales con un fondo
  suave; el play es más grande y grabar lleva un anillo rojo.
- La biblioteca arranca con 320 px (antes sus pestañas quedaban cortadas).
- Capturas: `capturas-gtk/83-distribucion-arriba.png` y `84-botones-redondos.png`.
- **Sigue:** íconos propios para los botones de texto (vistas, Punch, cuenta previa, rejilla),
  dispositivos como tarjetas con el instrumento primero, y una pasada de orden en el inspector y la
  biblioteca.

### Avance: el instrumento primero en «Dispositivos» e íconos en todos los botones (11-12-2026)

- **Dispositivos:** en las pistas de instrumento, la fila empieza con la tarjeta del instrumento
  (cabecera naranja, nombre y formato: plugin, SFZ o el sintetizador), con «Abrir su ventana» si es un
  plugin con ventana y «Cambiar instrumento…» (abre el inspector). Después vienen los efectos en orden
  de señal y el «+». El título dice «DISPOSITIVOS · pista · n efectos en cadena». Las tarjetas se
  rehacen también cuando cambia el instrumento.
- **Íconos propios** en los botones que eran solo texto: Inicio (casa), Arreglo (bloques), Mixer
  (faders), Master (parlante), modo de edición (deslizadores), paso de la rejilla (cuadrícula), Punch
  (corchetes con flecha), cuenta previa («12») y opciones del metrónomo (tres puntos). Los de menú
  conservan el ícono al cambiar de texto (`texto_menu`). Punch quedó solo con ícono para que la barra
  entre en 1440 px.
- `QUANTUM_PISTA=k` deja elegida esa pista al abrir (pruebas y capturas).
- Captura: `capturas-gtk/85-dispositivos-e-iconos.png`.

### Avance: inspector y biblioteca ordenados (11-12-2026)

- **Inspector:** grabar, escuchar la entrada, mute y solo pasan a ser los mismos botones redondos con
  ícono y color de la cabecera y el mixer (antes eran teclas R/I/M/S). Las secciones (Entrada, Señal,
  Salida y envíos, Controles MIDI…) llevan una marca azul a la izquierda y el título claro.
- **Biblioteca:** los títulos de grupo van en azul claro con una línea debajo, las filas tienen más
  aire y se resaltan al pasar el mouse, y las pestañas son píldoras como los botones de la barra.
- Captura: `capturas-gtk/86-inspector-y-biblioteca.png`.

### Avance: acento naranja, botones cuadrados, herramientas movibles y biblioteca aparte (11-12-2026)

Con una captura de referencia del usuario como guía de colores y tamaños:

- **Acento naranja** (`#F0862D`) en lugar del azul, y grises un poco más oscuros (`#202020`,
  `#2A2A2A`, `#313131`), en los estilos y en lo dibujado a mano (arreglo, mixer, teclado, patrón,
  master; el piano roll queda para cuando se toque ese archivo).
- **Botones de las barras cuadrados** (radio de 3 px, 28 px de alto, todos alineados): transporte,
  herramientas, vistas, paneles y pestañas. Los de las pistas siguen redondos.
- **Letra pareja:** los números de la barra y los títulos con peso medio (antes negrita 800).
- **Barra de herramientas movible:** se toma del agarre (seis puntos) y se suelta arriba (junto a las
  vistas), sobre el arreglo o a la izquierda (en columna, con desplazamiento). Se guarda en
  `interfaz.json` (`lugar_herramientas`).
- **Biblioteca en su propia ventana:** el botón de su título la saca (por ejemplo, a otro monitor) y
  el arreglo ocupa ese lugar; al cerrar esa ventana o con el mismo botón vuelve a su lugar.
  `QUANTUM_BIBLIOTECA_APARTE=1` la saca al abrir (pruebas).
- **Inspector compacto:** filas de 24 px, rótulos grises chicos, valores en campos oscuros con el
  número en naranja, secciones en franjas oscuras con una marca naranja, botones redondos sin caja.
- Capturas: `capturas-gtk/87-naranja-y-cuadrados.png`, `88-biblioteca-aparte.png` y
  `89-herramientas-izquierda.png`.

### Avance: lo que no funcionaba, inspector chico y nombres verticales (11-12-2026)

Probado por el usuario; arreglos y pedidos de esa prueba:

- **Metrónomo:** al abrir una canción que lo tenía encendido, el motor sonaba pero el botón quedaba
  apagado, y tocarlo lo apagaba (todo al revés). Ahora el botón sigue al motor (como el loop).
  Comprobado grabando la salida: el clic suena.
- **Rejilla:** el paso cambiaba pero no se veía. Ahora el arreglo dibuja sobre las pistas una línea
  suave por cada paso (1/4, 1/8…), los tiempos más marcados y cada compás más todavía.
- **Barra de herramientas:** además de arrastrarla, un clic en su agarre abre un menú con los tres
  lugares (arriba, sobre el arreglo, a la izquierda). La barra de arriba ya no agranda la ventana más
  allá de la pantalla: si no entra, se recorta.
- **Cuenta de tiempos** junto al metrónomo: un punto por tiempo del compás que se enciende mientras
  suena (el primero, en naranja).
- **Inspector más chico** (236 px, rótulos y barras más angostos) y su botón a la izquierda de la
  barra de arriba (además de la tecla I y del menú Ver).
- **Carpeta en la barra de herramientas:** poner las elegidas en una carpeta (o carpeta con bus),
  agrupar y desagrupar. Y un botón para **contraer o expandir las tomas de todas las pistas**
  (Mayús+T).
- **Dispositivos con el nombre en vertical:** cada tarjeta tiene a la izquierda una franja del color
  de su categoría con el nombre escrito de abajo hacia arriba y los botones en columna (encender,
  presets, mover, ventana, quitar). También la del instrumento.
- **Tiradores siempre a la vista:** los de fundido (círculos arriba) y el de estirar en el tiempo
  (esquina de abajo a la derecha), suaves, y plenos en la región elegida o bajo el mouse.
- Capturas: `capturas-gtk/90-inspector-chico-y-rejilla.png` y `91-dispositivos-nombre-vertical.png`.
- **Falta (pedido):** color propio para cada marcador; nombre de cada grupo arriba con su color;
  resaltar con contraste los cambios (tempo, MIDI, ganancia) en el arreglo; y **escenas** (lanzador
  de clips), que es una etapa propia.

### Avance: color de los marcadores y nombre de los grupos (11-12-2026)

- **Marcadores con color propio:** clic derecho sobre un marcador abre su menú (antes lo borraba
  directamente): cambiar el nombre, elegir uno de los 12 colores de las pistas o borrarlo. La
  banderita y su línea sobre las pistas toman ese color; la letra es oscura o blanca según el color.
  El color va con la marca al moverla. Se guarda en la canción (`marker_colors` del proyecto, por la
  posición de cada marca; las que no figuran siguen naranjas).
- **Grupos con su nombre arriba:** donde empieza cada grupo hay una línea de su color sobre las
  pistas y una etiqueta con el nombre (letra oscura o blanca según el color), además del corchete de
  la cabecera.
- Probado con clics (menú del marcador y cambio de color) y con una canción de prueba con un grupo.
  Captura: `capturas-gtk/92-marcadores-y-grupos.png`.

### Avance: cabeceras compactas, tomas a mano y sin línea falsa de fundido (11-12-2026)

- **Línea falsa al comienzo de cada región:** no era un fundido. El círculo del tirador se unía con
  una línea al final del último texto dibujado («+0.0 dB»), porque cairo seguía el trazo anterior.
  Ahora cada tirador empieza un trazo nuevo, y los círculos de fundido solo se ven si la región tiene
  fundido (o en la elegida o bajo el mouse).
- **Cabecera en este orden:** nombre, botones, volumen y, si hay lugar (88 px o más), la fila de
  tomas, vista y automatización. Con 66 px ya se ven los botones y el volumen, sin estirar la pista.
- **Tomas a mano en pistas bajas:** una flechita naranja al final de la placa del nombre (▸ contraídas,
  ▾ a la vista) las muestra u oculta. Probado con clics.
- Captura: `capturas-gtk/93-cabeceras-compactas.png`.

### Avance: clic sin mover la reproducción, grupos a mano y alto de pistas (11-12-2026)

- **Clic en la pista:** parado, pone el cursor ahí (y desde ahí se reproduce); sonando, ya no lo
  mueve (para saltar mientras suena, la regla).
- **Grupos:** la etiqueta de cada grupo lleva una carpetita; un clic en ella abre su menú
  (Desagrupar, Cambiar el nombre). Las pistas elegidas con Ctrl/Mayús+clic se ven con tinte más
  fuerte y un borde naranja.
- **Alto por defecto 128 px** (nombre, botones, volumen, fila de tomas y los dos primeros efectos);
  los altos con nombre: Mediano 128, Grande 180.
- **Barrita vertical abajo a la derecha del arreglo:** cambia el alto de todas las pistas a la vez.
- **Inspector con perillas:** volumen y panorama pasan a ser dos perillas redondas lado a lado, con
  su valor debajo (arrastrar arriba o abajo, Mayús: fino; rueda; doble clic: 0 dB o centro).
  Captura: `capturas-gtk/94-inspector-perillas.png`.
- **Tempo con clic:** un clic (izquierdo, doble o derecho) en el tempo abre un recuadro para
  escribirlo, con −10, −1, +1, +10 y «Tap» (tocar al ritmo: el tempo sale del promedio de los
  toques). Arrastrar arriba o abajo también lo cambia; la rueda sigue igual. Probado con clics.

### Avance: Matizar sin el pop al final de la frase (11-12-2026)

- **El pop o el «punto» al terminar una frase:** en el paso de la voz a una consonante o a un silencio (al final y al comienzo de cada frase), quedaban de 1 a 3 ms donde casi ningún grano de la síntesis cubría el audio, y el volumen caía de golpe. Ahora lo que falta ahí se completa con el original, que en ese lugar está en su sitio. En la voz de Elsa los huecos bajaron de 42 a 7 (todas las notas +1) y de 48 a 6 (todas al semitono). Los que quedan duran menos de 1 ms.
- **Saltitos dentro de una nota sostenida:** a veces el análisis pierde el tono unos milisegundos con la voz igual de fuerte, y en ese instante la nota editada volvía a su tono original. Los huecos de hasta 15 ms con el mismo tono a los dos lados se unen. En la voz de Guido el temblor bajó de 8,1 a 7,5 centésimas.
- No aparecen clics nuevos (la misma cuenta que antes en `matizar_clics`), y lo que queda detrás de las notas movidas sale idéntico al original.
- Nueva prueba: `cargo run --release -p engine --example matizar_pops -- voz.wav (semitonos | sem | N:st) [salida.wav]`. Con `DEPURAR_PESOS=1`, lista los huecos de la síntesis.

### Avance: etapa Q0 de la interfaz en Qt + QML (11-12-2026)

Empieza el cambio de GTK a **Qt 6 + QML + Rust** (cxx-qt 0.10, Qt 6.10). El plan completo, con las etapas y la lista de funciones, está en `docs/migracion-qt.md`. El crate nuevo es `crates/interfaz-qt` (binario `quantum`, instalado como `~/.local/bin/quantum-qt`).

- **Estado sin interfaz** (`estado.rs`): motor de audio, búsqueda de plugins, abrir la canción en otro hilo, crear, guardar (con master, acordes, grupos, marcadores y sus colores, carpetas) y pasar las pistas al motor.
- **`Motor` para QML**: reproducir o pausar, parar (dos veces: al inicio), bucle, metrónomo, tempo con Tap, compás, ir al inicio o al final; la posición en compases y en reloj, el tiempo del compás que suena, el nivel del master y la carga del audio. Se refresca en cada cuadro de la pantalla y avisa solo lo que cambió.
- **`Cancion` para QML**: abrir, crear, guardar, recientes, cambios sin guardar y avisos.
- **QML**:
  - El tema (grises, naranja, radio 3), botones cuadrados con íconos propios dibujados a mano y un vúmetro.
  - La barra superior con el transporte, la cuenta de tiempos, el tempo (clic para escribirlo, ±1/±10, Tap, arrastrar, rueda) y el compás.
  - La página de inicio (recientes y canción nueva) y la barra de estado.
  - Los atajos Espacio, Ctrl+S, Ctrl+O, Inicio, Fin, L y K.
- **Pruebas**: `QUANTUM_ABRIR`, `QUANTUM_REPRODUCIR=1` y `QUANTUM_CAPTURA=<png>`. Probado con Campo Abierto: abre (7 pistas, 110 bpm, 2/4), suena, la posición avanza bien y el vúmetro se mueve. Capturas: `capturas-qt/01-inicio.png` y `capturas-qt/02-sonando.png`.
- **Pendiente para Q1**: grabar (necesita las pistas armadas del arreglo).

### Avance: etapa Q1a, el arreglo en Qt (11-12-2026)

- **Pintor propio** (`pintor.h/.cpp` y `pintor.rs`): el arreglo se dibuja desde Rust con QPainter. Hay rellenos, bordes redondeados, círculos, arcos, polígonos, texto que se corta con «…» e imágenes; el pintor de cxx-qt-lib no traía rellenos.
- **Arreglo** (`arreglo.rs`, un QQuickPaintedItem): la regla con números de compás que no se enciman, la franja del bucle y los marcadores con su color.
- **Cabeceras de pista**:
  - el color, el nombre, los botones redondos (grabar, entrada, mute, solo) que funcionan, el fader con sus dB (Mayús: fino; Ctrl+clic: 0 dB) y el medidor;
  - en las pistas bajas va todo en una fila;
  - la pista elegida se tiñe y las marcadas (Ctrl/Mayús+clic) llevan borde naranja;
  - las filas de las carpetas.
- **Carriles**: la rejilla (paso, tiempo y compás, cada una solo si queda separada) y las regiones con su nombre, la onda (un polígono por región con el pico de cada columna), las notas MIDI y los fundidos.
- **El cursor** es un rectángulo de QML que solo se mueve: seguir la reproducción no vuelve a pintar todo. La vista pasa de página al llegar al borde. Sonando, solo las cabeceras se repintan, unas 20 veces por segundo, para los medidores.
- **Mouse**:
  - clic en la regla: lleva el cursor;
  - clic en un carril: elige la pista y la región, y con la canción parada mueve el cursor (sonando no se mueve);
  - arrastrar una región la mueve pegada a la rejilla (Mayús: libre);
  - rueda: pistas; Mayús+rueda: tiempo; Ctrl+rueda: zoom alrededor del mouse;
  - las barras de desplazamiento y la ayuda de cada botón.
- **Guion de prueba** `QUANTUM_GUION=<archivo>` (presionar, arrastrar, soltar, rueda, esperar, captura, salir). Con él se probaron el mute, la entrada, el fader, mover una región, el zoom y la regla. Capturas: `capturas-qt/03-arreglo.png` y `capturas-qt/04-arreglo-clics.png`.
- **Falta en Q1**: grabar, cortar, recortar los bordes, fundidos y estirar con las manijas, tomas, editar marcadores, grupos con su etiqueta, menú de región, agregar, borrar y reordenar pistas, alto de pistas, arrastrar el bucle, barra de herramientas, deshacer.

### Avance: etapa Q1b, edición en el arreglo de Qt (11-12-2026)

- **Deshacer y rehacer** (hasta 100 pasos, en `estado.rs`): Ctrl+Z, Ctrl+Mayús+Z o Ctrl+Y, y dos botones en la barra.
- **Barra de herramientas del arreglo**: deshacer y rehacer, puntero (1), cuchilla (2), goma (3), imán, paso de la rejilla (de 1 compás a 1/32) y agregar una pista de audio (Ctrl+T) o de instrumento (Ctrl+Mayús+T). A la derecha va la ayuda de lo que hay bajo el mouse, y el puntero cambia de forma según lo que se puede hacer.
- **Regiones**:
  - mover (también a otra pista del mismo tipo) y recortar los bordes;
  - fundidos desde las manijas de arriba;
  - estirar sin cambiar el tono desde la esquina, procesado en otro hilo al soltar;
  - la línea de ganancia (Mayús: fino);
  - borrar las elegidas con Supr.
- **Menú de región**: cortar en el cursor, duplicar, borrar, normalizar a −1 dB, ganancia a 0 dB, quitar los fundidos, invertir, bucle en la región.
- **Regla**: un clic lleva el cursor y arrastrar marca el bucle. En la fila de marcadores, doble clic agrega uno; se arrastran (el color va con el marcador) y con clic derecho se renombran, se les cambia el color o se borran.
- **Pistas**:
  - arrastrar la cabecera las reordena, con una línea naranja que muestra dónde caen;
  - el borde de abajo cambia el alto;
  - clic derecho: renombrar, color, alto (de Micro a Extremo), agregar o eliminar.
- **Grabar** (R o Ctrl+R): graba en las pistas armadas y, con el bucle puesto, cada vuelta es una toma. Espacio, ■ o R otra vez terminan y colocan la toma. Los teclados MIDI se conectan al iniciar.
- **Guion de prueba**: suma `doble`, `accion`, `herramienta`, `deshacer` y `grabar`, y espera a que la canción esté abierta. Se probaron la cuchilla, el fundido, el recorte, la ganancia, el marcador y su color, el bucle, el reordenar, el deshacer y una grabación en una copia de «nuevo test». Capturas: `capturas-qt/05-edicion.png` y `capturas-qt/06-grabacion.png`.
- **Falta en Q1**: los carriles de tomas, los grupos con su etiqueta y las carpetas (plegar, renombrar), la barra de herramientas movible, punch y cuenta previa, automatización, acordes, copiar y pegar, fundido cruzado y elegir un rango.

### Avance: etapa Q1c, tomas, grupos, carpetas y automatización en Qt (11-12-2026)

- **Copiar, cortar y pegar regiones** (Ctrl+C, Ctrl+X, Ctrl+V): se pega en el cursor desde la pista elegida hacia abajo, solo en pistas del mismo tipo.
- **Grupos**:
  - Ctrl+G agrupa las pistas marcadas y Ctrl+Mayús+G las desagrupa;
  - la primera pista del grupo lleva una línea de su color y la etiqueta «▣ NOMBRE»;
  - un clic en la etiqueta abre su menú (renombrar, desagrupar).
- **Carpetas**: Ctrl+Mayús+F pone las pistas marcadas en una carpeta. Un clic en su fila la pliega o despliega; con clic derecho se renombra o se quita.
- **Tomas**:
  - el botón «▸ n» de la cabecera muestra u oculta los carriles de tomas;
  - un clic en una región de una toma la usa en ese tramo, con un fundido de 5 ms;
  - clic derecho: usar la toma entera o borrarla.
- **Automatización**:
  - el botón A (violeta) muestra la curva de volumen sobre el carril y la etiqueta cambia entre volumen y paneo;
  - clic agrega un punto y arrastrarlo lo mueve (con imán);
  - clic derecho o la goma lo borran.
- **Punch y cuenta previa** en la barra de arriba: con punch, R graba solo dentro del bucle (empieza 2 s antes y termina sola si no hay bucle); la cuenta previa es de 0, 1, 2 o 4 compases.
- **Barra de herramientas movible**: el agarre (los puntitos) la lleva arriba del arreglo o a una columna a la izquierda, y se recuerda en los ajustes. Suma un botón de carpeta con agrupar, desagrupar y poner en una carpeta.
- Probado con guiones en Campo Abierto (sin guardar): agrupar, automatización con dos puntos, copiar y pegar, carpeta, columna a la izquierda, abrir las tomas y usar la Toma 1. Capturas: `capturas-qt/07-grupos-auto.png` y `capturas-qt/08-tomas.png`.
- **Falta en Q1** (para cerrarla): pista de acordes y cambios de tempo, fundido cruzado entre regiones, elegir un rango de tiempo, automatización de parámetros de efectos y pistas de video.

### Avance: cierre de la etapa Q1 en Qt (11-12-2026)

- **Elegir un rango**: arrastrar en un lugar vacío marca un rango de tiempo sobre las pistas que se cruzan, como una franja clara. Supr borra lo que hay adentro (las regiones se cortan en los bordes), y un clic en otro lado lo quita.
- **Fundido cruzado**: en la unión de dos regiones de audio seguidas, en la mitad de abajo, arrastrar hacia cualquier lado alarga la izquierda y cruza los fundidos, tanto como dé el material.
- **Acordes**: una fila nueva en la regla, debajo de los marcadores, que muestra también el tempo.
  - doble clic agrega un acorde de un compás y pide su nombre (C, Am7, F#m, G/B…);
  - un clic lo hace sonar;
  - se arrastra para moverlo, el borde derecho lo alarga y con clic derecho se cambia o se borra.

  El tempo es uno por canción, igual que en GTK, y se cambia desde la barra de arriba.
- **Automatización de efectos**: la etiqueta del carril abre la lista de qué automatizar: volumen, paneo, los carriles que ya hay (con cuántos puntos) y los parámetros de cada efecto de la pista. Elegir uno crea su carril con el valor de ahora.
- **Pistas de video**: la tira de fotogramas de referencia, sacados con ffmpeg en otro hilo la primera vez. El pintor lee imágenes de archivo con caché. Sin probar con un video real: Campo Abierto no tiene pistas de video.
- Probados con guion el acorde, el rango y el fundido cruzado. Capturas: `capturas-qt/09-acordes-cruzado.png` y `capturas-qt/10-rango.png`.
- **Q1 cerrada.** Lo que sigue es Q2: el inspector con perillas, el mixer y la vista master.

### Avance: etapa Q2, inspector, mixer y master en Qt (11-12-2026)

- **Inspector** (panel de la izquierda, I lo muestra u oculta; `inspector.rs` y `PanelInspector.qml`):
  - el nombre se edita ahí mismo;
  - el color y el tipo de pista;
  - perillas redondas de volumen y paneo (arrastrar, Mayús: fino, rueda, doble clic: 0 dB o centro);
  - botones redondos R, I, M y S y el medidor;
  - entrada (ganancia ±24 dB, polaridad, retardo ±200 ms) y transponer en los instrumentos;
  - salida a Master o a un bus;
  - envíos a buses con su nivel, quitar un envío y «+ Bus nuevo».

  Los cambios seguidos se deshacen juntos.
- **Mixer** (`mixer.rs`, pintado desde Rust, pestaña del panel de abajo): una tira por pista (color, nombre, perilla de paneo, R/I/M/S, fader con escala en dB, medidor verde/amarillo/rojo y el valor) y el Master a la derecha.
  - arrastrar el fader o el paneo (Mayús: fino) y doble clic para 0 dB o el centro;
  - un clic elige la pista;
  - la rueda mueve las tiras.
- **Master** (`master.rs` y `VistaMaster.qml`): sonoridad momentánea, de corto plazo e integrada, true peak, rango (LRA) y correlación.
  - la integrada sale en verde si está a 1 LU del objetivo y el true peak en rojo si lo pasa;
  - el objetivo de entrega se elige de una lista (Spotify, Apple Music, Amazon, CD, Club);
  - el historial de corto plazo de 36 s lleva la línea del objetivo;
  - «Volver a medir» reinicia la medición.
- **Panel de abajo** con pestañas (Dispositivos, Piano roll, Patrón, Audio, Matizar, Mixer, Master, Teclado) en un divisor que se arrastra. Las pestañas que todavía no llegaron dicen en qué etapa vienen.
- **Medidores**: se leen del motor una sola vez por cuadro, con su caída, y los comparten el arreglo, el mixer y el inspector.
- `QUANTUM_PESTANA=<n>` abre esa pestaña de abajo (para pruebas). Capturas: `capturas-qt/11-inspector-mixer.png` y `capturas-qt/12-master.png`.
- **Falta del inspector GTK**: velocidad y cuantizar de los instrumentos, MIDI Learn y la sección de la región. La cadena de efectos del Master va con los dispositivos, en Q3.

### Avance: etapa Q3a, dispositivos y teclado en Qt (11-12-2026)

- **Dispositivos** (pestaña del panel de abajo; `dispositivos.rs` y `VistaDispositivos.qml`): la cadena de la pista elegida en tarjetas, en orden.
  - cada tarjeta lleva una franja del color de su categoría, con el nombre vertical sin el «QUANTUM» del comienzo;
  - en la franja van los botones: encender o puentear, abrir su ventana (⧉, los VST3), mover antes o después, y quitar;
  - los parámetros son perillas en dos filas (arrastrar, Mayús: fino, rueda, doble clic: el valor por defecto), con escala logarítmica en frecuencias y tiempos, y el valor escrito.
  - En las pistas de instrumento va primero la tarjeta del instrumento: plugin con sus parámetros y su ventana, librería SFZ o el sintetizador.
  - «Master» muestra la cadena del Master, que se edita igual.
- **Agregar efecto** (el «+» del final o «+ Efecto»): un selector con buscador y el catálogo por categoría (EQ, Dinámica, Espacio, Color, Modulación, Voz, Utilidad y los plugins). Enter agrega el primero. Los plugins de Windows (yabridge) se abren en otro hilo y entran cuando están listos.
- **Ventanas de VST3**: se abren desde la tarjeta y se atienden en cada cuadro, igual que en GTK.
- **Teclado virtual** (pestaña Teclado): tres octavas que suenan en la pista elegida, con la octava (−/+, Z/X) y la fuerza. También se toca con las teclas A W S E D F T G Y H U J K.
- El guion suma `efecto n` y `param i j t`. Se probó agregar Compresor y EQ a vz elsa y mover una perilla. Captura: `capturas-qt/13-dispositivos.png`.
- Sin probar acá: abrir la ventana de un VST3, el sonido del teclado y el selector con el mouse (agregar sí se probó, por el guion).
- **Sigue Q3b**: el piano roll y el editor de patrones.

### Avance: etapa Q3b, piano roll y patrones en Qt (12-12-2026)

- **Piano roll** (`pianoroll.rs`, pintado desde Rust, pestaña del panel de abajo): la región MIDI elegida en el arreglo (o la primera de la pista elegida). La vista se abre en su comienzo y en sus notas.
  - **Vista**: teclado que suena al tocarlo, regla de compases, filas con las negras más oscuras y una línea en cada Do. Lo que queda fuera de la región se ve más oscuro, y la rejilla tiene compases, tiempos y paso.
  - **Notas**: el color va de oscuro a claro según la velocidad.
  - **Crear y borrar**: doble clic crea una nota pegada a la rejilla; doble clic en una nota la borra (o borra las elegidas).
  - **Mover y estirar**: arrastrar mueve en tiempo y tono junto con las elegidas, y suena al cambiar de tecla; desde un borde, alarga o acorta. Mayús: sin rejilla.
  - **Elegir**: clic, Ctrl+clic, rectángulo con Ctrl+arrastrar, Ctrl+A y Esc.
  - **Teclas**: las flechas transponen (Mayús: octava) o mueven (Mayús: compás); Supr borra; Ctrl+C, X y V copian, cortan y pegan en el cursor; Ctrl+D duplica; Q cuantiza (Mayús+Q también los finales).
  - **Rejilla**: 1/4 a 1/32, tresillos o libre, y el botón «Cuantizar».
  - **Rueda**: sube y baja; Mayús: de lado; Ctrl: zoom; Alt: alto de las filas; sobre una nota, su velocidad.
  - **Carril de velocidades**: arrastrar un palito (o los elegidos) o dibujar sobre varios.
- **Patrón** (`patron.rs` y `VistaPatron.qml`): la región como rejilla de pasos.
  - los carriles son el kit de batería GM o 16 notas desde una base;
  - clic prende o apaga y arrastrar pinta o borra; clic derecho cambia los redobles (1 a 4 golpes);
  - la velocidad es por paso, en el carril elegido;
  - pasos, figura (con tresillos y puntillo), swing y gate reescriben el patrón;
  - «Repetir» lo copia hasta el final de la región, y se ve el paso que suena.

  Todo se escribe como notas normales de la región, igual que en GTK.
- El arreglo recuerda la última región elegida para los editores.
- Los guiones de prueba suman las líneas «roll …» (piano roll), `paso` y `redoble` (patrón). Probados en una copia de «nuevo test»: nota nueva, rectángulo, transponer, y un patrón de bombo, caja y hi-hat con redoble. Capturas: `capturas-qt/14-piano-roll.png` y `capturas-qt/15-patron.png`.
- **Sigue Q3c**: el editor de audio y los efectos MIDI.

### Avance: etapa Q3c, editor de audio y efectos MIDI en Qt (12-12-2026)

- **Editor de audio** (`editor_audio.rs`, pintado desde Rust, pestaña Audio): la región de audio elegida sobre su archivo completo, en dos carriles (izquierdo y derecho). Lo de fuera de la región se ve apagado.
  - **Encuadre**: regla en segundos; «Región» encuadra la región y «Archivo» muestra el archivo entero.
  - **Recortar**: los tiradores de inicio y fin. El audio no se mueve en la canción; la región empieza antes o después.
  - **Ganancia**: los puntos de la línea de ganancia de la región. Clic agrega un punto, arrastrar lo mueve, y clic derecho o doble clic lo borran.
  - **Tiempo**: marcadores en los ataques (se detectan solos). Arrastrar uno estira solo lo que hay entre sus vecinos, sin cambiar el tono, y se procesa en otro hilo al soltar. Doble clic agrega uno y clic derecho lo quita.
  - **Rueda**: desplaza; Ctrl+rueda hace zoom donde está el mouse.
- **Efectos MIDI** en el inspector de las pistas de instrumento: arpegiador, acordes y velocidad.
  - cada efecto se enciende o apaga, se sube en la lista o se quita;
  - sus parámetros son listas (modo, figura, tipo de acorde) o deslizadores;
  - «Aplicar a la región» escribe el resultado como notas en la región MIDI elegida.
- **Procesar la región en otro hilo** sirve ahora para cualquier proceso: estirar, invertir y estirar entre marcadores.
- El guion suma `midifx` y `aplicarmidi`. Probados el editor de audio con Gtr base y un arpegiador aplicado a la región de Calf Organ (5 notas). Capturas: `capturas-qt/16-editor-audio.png` y `capturas-qt/17-efectos-midi.png`.
- **Q3 cerrada.** Sigue Q4: Matizar, Sync y Separar.

### Avance: interfaz Qt más compacta, barra de título propia, paneles, biblioteca y secuenciador de pasos (13-12-2026)

Después de probarla, pediste una pasada de interfaz antes de seguir con funciones.

- **Barra de título propia**: la ventana no lleva el marco del sistema. La barra de arriba de QUANTUM es la de la ventana, del mismo color:
  - arrastrarla la mueve y doble clic la maximiza;
  - a la derecha están minimizar, maximizar y cerrar (rojo al pasar);
  - los bordes y las esquinas agrandan la ventana.
- **Todo más chico**: letra 13/11/10, controles de 24 px y barra de arriba de 36 px. En el arreglo, cabeceras de 196 px con botones y fader más chicos, y regla de 22+17+17 px. Las tiras del mixer son de 76 px, las perillas de 60×70 y el inspector de 210 px. La barra de herramientas mide 30 px y las pestañas de abajo 26 px.
- **Botones de los paneles** en la barra de arriba:
  - Inspector (I);
  - Mixer (Ctrl+M, abre el panel de abajo en el mixer o lo cierra);
  - Panel de abajo (Ctrl+B);
  - Biblioteca (B).

  Con poco ancho se ocultan la carga y el vúmetro, y el transporte se corre para no encimarse.
- **Biblioteca** (panel de la derecha; `biblioteca.rs` y `PanelBiblioteca.qml`):
  - **Archivos**: lugares rápidos, subir de carpeta y buscar. Un clic escucha el archivo (se decodifica en otro hilo) y doble clic lo importa en el cursor: a la pista elegida si es de audio, si no en una pista nueva. «Callar» detiene la escucha.
  - **Efectos**: el catálogo por categoría; doble clic agrega a la pista elegida.
  - La importación copia a la carpeta de la canción y decodifica en otro hilo, igual que en GTK.
- **Inspector**: suma el color de la pista (12 muestras) y la sección de la región elegida: ganancia, tono y velocidad (se procesan en otro hilo), normalizar a −1 dB e invertir.
- **Secuenciador de pasos** más completo (`VistaPatron.qml`):
  - números de paso con los tiempos marcados y el paso que suena resaltado;
  - celdas con la fuerza como una barra que las llena, y los redobles como puntos;
  - Mayús+arrastrar sobre una celda cambia su fuerza;
  - el nombre de cada carril suena al tocarlo;
  - el menú «⋯» del carril: cada 1, 2, 4 u 8 pasos, al azar, correr a izquierda o derecha, limpiar;
  - botones de 8, 16, 32 o 64 pasos, «Limpiar» todo y el carril de fuerza abajo.
- **Corregido**: un tamaño de letra con decimales y el choque de nombres entre el panel y el objeto de la biblioteca impedían cargar la ventana; también un valor indefinido en los redobles. Captura: `capturas-qt/18-ui-compacta-pasos.png`.

### Avance: navegador a la izquierda, editores gráficos, íconos de pista y zoom hasta las muestras (13-12-2026)

Pedido tras probar la versión Qt, con una captura de referencia de otro DAW (solo como referencia del flujo de trabajo).

- **Navegador a la izquierda** (B, abierto al empezar; `PanelBiblioteca.qml`):
  - columna de categorías con su ícono: Instrumentos, Sonidos, Efectos, Plugins (VST3/VST2/LV2, también los de instrumento), MIDI y Lugares; al lado, la lista con buscador;
  - un clic elige, y en Sonidos además escucha;
  - abajo va la ficha: un dibujo de lo que hace según su categoría (curva de EQ, compresión, ecos, saturación, modulación, teclas u onda), la descripción y el botón para usarlo;
  - doble clic lo usa: el instrumento va a la pista elegida (o a una pista de instrumento nueva) y abre su ventana si la tiene; el efecto va a la cadena, el efecto MIDI a la pista y el sonido se importa en el cursor.
- **Editores gráficos** en las tarjetas de Dispositivos (`editor_fx.rs`), vivos mientras suena:
  - **QUANTUM EQ**: el analizador de espectro, la curva de cada banda en su color y la total rellena, y nodos numerados que se arrastran (frecuencia y ganancia). Doble clic agrega o borra una banda, clic derecho la borra y la rueda cambia el Q. Se maneja solo desde el gráfico, sin la pila de perillas.
  - **Compresor y Opto**: la curva de entrada contra salida, el umbral que se arrastra, la relación con la rueda y la reducción de ganancia en vivo.
- **Pistas**:
  - **ícono propio** dibujado a mano (batería, percusión, bajo, guitarra, teclado, sintetizador, voz, cuerdas, vientos, efectos; sin elegir, según el tipo): un clic en el ícono lo cambia, y también desde el menú;
  - **color más visible**: la cabecera se tiñe con el color de la pista, la franja es más ancha y las regiones son más saturadas;
  - **entrada de audio** a la derecha del nombre («In 1-2»), y el submenú Entrada (ninguna, estéreo o mono por canal);
  - **elegir varias**: Ctrl+clic suma o quita (la primera vez, también la que estaba elegida) y Mayús+clic elige el rango;
  - **menú de pista**: agrupar, desagrupar y poner en una carpeta;
  - **doble clic** en el nombre renombra y en el fader vuelve a 0 dB (como en el mixer y las perillas);
  - **agregar pistas**: doble clic debajo de las pistas abre una ventana con el tipo (audio, instrumento, bus; cada uno con su ícono y qué es) y la cantidad (1 a 64).
- **Zoom hasta las muestras** (Ctrl+rueda, de 1 a 400 000 píxeles por segundo):
  - de cerca, la onda es la forma real (mínimo y máximo de las muestras) en lugar de los picos;
  - muy de cerca, cada muestra con la línea que las une y, al final, un punto por muestra.

  Ahí se recortan los bordes y los fundidos con precisión (Mayús: sin imán).
- **Estirar sin cambiar el tono**: la manija de la esquina de abajo a la derecha es más grande y fácil de tomar.
- Probados con guion los gráficos del EQ y del compresor sonando, el navegador y los íconos. Sin probar: arrastrar los nodos del EQ, el zoom hasta las muestras, la ventana de agregar pistas, el cambio de ícono y de entrada, y la escucha de sonidos. Captura: `capturas-qt/19-navegador-graficos.png`.

### Avance: plugins en ventanas flotantes y paneles que se cierran (13-12-2026)

- **Ventana flotante de cada efecto** (`FxFlotante.qml`): todas sus opciones a la vista, para los de QUANTUM y para cualquier plugin.
  - arriba, el gráfico grande si tiene (EQ con espectro, compresor), que se maneja igual que en la tarjeta;
  - abajo, todos los parámetros como perillas, en grupos (las bandas del EQ, una por fila);
  - la barra es del color del DAW: se mueve desde ahí, doble clic la maximiza, la esquina la agranda, y lleva encender o puentear, «Su ventana» (los VST3 con ventana propia) y cerrar;
  - se pueden abrir varias a la vez. Los valores se leen 15 veces por segundo y se ven moverse con la automatización.
  - **Cómo se abre**: con el botón ⧉ de la tarjeta (los VST3 con ventana propia abren la suya; con clic derecho, la flotante) o con doble clic en la tarjeta. También sirve para el instrumento de la pista.
- **Paneles**: el inspector ya no se abre solo; se abre con I o con su botón de arriba. El navegador, el inspector y el panel de abajo tienen un × para cerrarlos, y se vuelven a abrir con sus botones o atajos (B, I, Ctrl+B).
- Probada la ventana flotante del QUANTUM EQ sonando, con el guion (`flotante`, `captura-flotante`). Sin probar: un plugin VST3 y moverla o agrandarla con el mouse. Captura: `capturas-qt/20-plugin-flotante.png`.

### Avance: menús, metrónomo completo, atajos configurables, arrastrar y soltar, video (13-12-2026)

- **Barra de arriba**:
  - **menús**: Archivo, Editar, Ver, Pista, Transporte, Ventana, Configuración y Ayuda, cada opción con su atajo a la derecha;
  - el transporte va al medio, o a la derecha de los menús si no entra, y punch y cuenta quedan como «P» y «C»;
  - minimizar, maximizar y cerrar van aparte, a la derecha de una línea.
- **Columna de paneles** debajo del nombre (siempre a la vista): navegador, inspector, mixer, panel de abajo y visor de video. Al cerrar el navegador, su botón queda ahí.
- **Metrónomo** (la flechita ▾ o clic derecho en su botón; también en Transporte y Configuración):
  - sonido clásico, madera, campana, electrónico, suave o **uno propio**: se carga un archivo y suena en cada tiempo (el motor suma `clic_muestra`);
  - subdivisión (negras, corcheas, tresillos, semicorcheas), acento del primer tiempo con sus dB, volumen y «solo al grabar»;
  - **batería** con 15 estilos y 5 variaciones.

  Se aplica al motor y se guarda en los ajustes (`metronomo.rs`).
- **Atajos de teclado configurables** (Configuración → Atajos; `atajos.rs` y `VentanaAtajos.qml`):
  - 30 comandos por grupo (transporte, archivo, editar, herramientas, pistas, ver);
  - «Cambiar» toma la combinación siguiente y «×» deja el comando sin tecla; «Restablecer» vuelve a los de fábrica;
  - se guardan en `atajos-qt.json`.

  Todos los atajos están ahora en un solo lugar y llaman a un único `comando()`, que también usan los menús.
- **Arrastrar y soltar** sobre el arreglo:
  - desde el navegador, efectos, plugins, instrumentos, efectos MIDI y sonidos (con una etiqueta naranja que sigue al mouse), y van a la pista donde se suelta;
  - archivos de audio o video desde el escritorio.
- **Video de cualquier formato** (mp4, mov, mkv, avi, webm…): va a una **única pista de video arriba de todo** (si ya hay una, cambia su video), y su audio va a una pista aparte para editar el sonido de películas. Se importa desde Archivo → Importar (Ctrl+Mayús+I) o soltándolo. Un **visor de video** (columna de paneles o Ver) sigue al cursor con los fotogramas.
- **Pistas**:
  - el ancho de las cabeceras se ajusta arrastrando su borde (de 170 a 460 px); con cabeceras anchas se ve y se arrastra el paneo;
  - íconos de 20 px, y el **selector de ícono con vista previa** (`icono_pista.rs`, los mismos dibujos de la cabecera);
  - una **ayuda corta junto al mouse** sobre los botones y el ícono de la cabecera.
- **Plugins LV2, VST2 y VST3**: ya se buscan al iniciar y aparecen en el navegador (Plugins, con su formato). Se arrastran o se agregan con doble clic, y se abren en su ventana o en la flotante.
- Probados con guion: soltar el QUANTUM EQ sobre Gtr base y la barra con los menús sin encimarse. Sin probar con el mouse: los menús, los ajustes del metrónomo, el sonido propio, la ventana de atajos, arrastrar desde el navegador o el escritorio, el video y el selector de íconos. Captura: `capturas-qt/21-menus-paneles.png`.

### Avance: marcos claros y recuadros separados (13-12-2026)

Con tres capturas de referencia de otro DAW (solo por la forma de separar las zonas):

- **Cada zona en su recuadro**: la columna de paneles, el navegador, el inspector, el arreglo y el panel de abajo llevan un marco gris claro (`Tema.marco`, `#3F3F44`) y esquinas de 4 px. Entre ellos queda un canal oscuro de 4 px (`Tema.canal`, `#0A0A0B`), también en el divisor de arriba y abajo. El componente `Marco.qml` se pone encima sin tapar los clics.
- **Adentro**:
  - las líneas entre pistas y de la regla son más claras (`#2E2E33`);
  - cada tira del mixer lleva su marco, más claro en la elegida;
  - las tarjetas de dispositivos y los gráficos de efectos tienen borde claro;
  - los botones llevan un borde que se aclara al pasar el mouse;
  - la barra de arriba tiene una línea clara abajo.
- Captura: `capturas-qt/22-marcos.png`.

### Avance: alto con Mayús+rueda, Kontakt, escucha y mixer de consola (13-12-2026)

- **Alto de pista con Mayús+rueda**: con el puntero sobre una pista, Mayús+rueda la agranda o achica de a 8 px (si está marcada, cambian todas las marcadas). Fuera de las pistas, Mayús+rueda sigue moviendo a los lados.
- **Plugins VST3 (Kontakt)**: el navegador leía la lista de instrumentos y efectos antes de que terminara la búsqueda de plugins, así que los VST3 (Kontakt 8 por yabridge, en `~/.vst3/yabridge`) no aparecían. Ahora, al terminar la búsqueda, las listas se vuelven a leer solas.
- **Escucha en el navegador**: la ficha de un sonido muestra su onda real (lo escuchado en naranja, lo que falta en gris, con la línea de por dónde va) y dos botones chicos: ▶ escuchar desde el principio y ■ parar.
- **Mixer más ancho, con fader de consola** (la guía de mezcla de Ableton se usó solo como referencia de orden):
  - tiras de 104 px y Master de 116 px;
  - fader dibujado como uno de consola, con ranura oscura, tapa gris con estrías y línea blanca, y escala en dB con 0 dB marcado;
  - medidor de segmentos verde, amarillo y rojo;
  - botones R, I, M y S cuadrados, en fila y todos del mismo gris; al encenderse toman el color de su función.
- Captura: `capturas-qt/23-mixer-consola.png`.

### Avance: mixer completo, con inserts, envíos, entrada y salida (13-12-2026)

Cada tira tiene, de arriba abajo (con el orden de la guía de mezcla de Ableton como referencia):

- **Entrada y salida**: un clic abre la lista.
  - Entrada: sin entrada, pares estéreo o canales mono de la interfaz.
  - Salida: Master, un bus o «Nuevo bus».
- **Inserts como cajitas**: cada efecto lleva una franja con el color de la pista (gris si está puenteado).
  - Elegir: un clic elige uno, Ctrl+clic suma o saca, Mayús+clic elige un tramo.
  - Arrastrar lo elegido a otra tira (también al Master) copia esos efectos con sus ajustes, en el lugar donde caen. En la misma tira los cambia de orden, y con Ctrl los duplica.
  - Doble clic abre su ventana flotante.
  - Clic derecho: abrir, puentear, copiar a todas las pistas, quitar.
  - La cajita «+» abre el menú de efectos por categoría.
  - Se pueden soltar efectos desde el navegador.
- **Envíos a buses**: una barra que se arrastra de lado (doble clic: 0 dB) y muestra el nivel o «PRE».
  - Clic derecho: pre/post, apagar, 0 dB o quitar.
  - «+ envío» manda a un bus que ya existe o crea uno.
- **Paneo, botones cuadrados y fader de consola**, como antes.
- **Medidor moderno**: una barra continua con degradé de verde a amarillo y rojo, sin rayitas, con un pico que cae despacio (rojo si pasa de 0 dB).
- **Abajo**: el volumen en naranja y el pico en dB.
- **Según el alto**: con poco alto se esconden primero los envíos y después la entrada y salida; con más alto aparecen más inserts y el fader crece. El panel de abajo se abre más alto en el mixer.
- **Ayuda corta** al dejar el mouse quieto sobre cada parte.
- Para pruebas: las líneas `#mx …` del guion manejan el mixer (presionar, arrastrar, soltar, elegir, esperar).
- Capturas: `capturas-qt/24-mixer-completo.png`, `capturas-qt/25-mixer-copiar-efectos.png`.

### Avance: doble clic abre el editor, colores de pista y guardar al cerrar (13-12-2026)

- **Doble clic abre el editor**:
  - Sobre un clip, lo elige y abre su editor abajo: el de audio, o el piano roll si la pista es de instrumento.
  - Sobre la cabecera de una pista (fuera del nombre y del fader) abre el editor de esa pista.
- **Colores de pista**:
  - Las pistas marcadas (Ctrl/Mayús+clic) ya no llevan un borde naranja grueso, sino uno fino del color de la pista.
  - Cambiar el color (menú de la pista o inspector) lo aplica a todas las marcadas.
  - Si todas las pistas de un grupo quedan del mismo color, el grupo toma ese color (antes quedaba naranja).
- **Guardar al cerrar**: si hay cambios sin guardar, cerrar pregunta «Guardar y cerrar», «Cerrar sin guardar» o «Cancelar». No pregunta en las pruebas con guion.
- Captura: `capturas-qt/26-doble-clic-editor.png`.

### Avance: patrones de batería con sonidos y MIDI a audio (13-12-2026)

- **Crear patrón**: en la pestaña Patrón, sin región MIDI aparece «Crear patrón de batería», y arriba siempre está «+ Patrón».
  - Crea una pista de instrumento «Patrón N» con una región MIDI vacía en el compás del cursor.
  - Suena con la caja de ritmos sintetizada de QUANTUM (el sintetizador en modo batería).
  - Se guarda como `synth:kit` y al abrir la canción vuelve a sonar como batería.
- **Sonidos propios por carril**:
  - Desde el menú ⋯ del carril, «Elegir un sonido propio…», o soltando un sonido del navegador (o un archivo) sobre el nombre del carril.
  - La pista pasa a un kit SFZ propio dentro de la canción (`kits/patron-<id>/kit.sfz`): los sonidos elegidos se copian ahí y los demás carriles llevan el de QUANTUM renderizado a WAV.
  - El carril muestra el nombre del sonido en naranja.
  - «Volver al sonido de QUANTUM» lo deshace. Si ningún carril queda propio, vuelve la caja de ritmos.
- **Tocar el patrón**: ▶ en la barra del patrón lo toca en bucle (bucle sobre la región).
- **MIDI a audio**:
  - Clic derecho en una región MIDI: «Convertir MIDI a audio» (con los efectos de la pista) o «(sin efectos)».
  - «Editar el patrón» abre la pestaña Patrón.
  - «A audio» en la barra del patrón hace lo mismo.
  - Se renderiza en otro hilo; el audio va a una pista nueva debajo y la región MIDI queda silenciada (Ctrl+Z deshace).
- Guion: `crear-patron`, `sonido-carril C ruta`, `tocar-patron`, `patron-audio`.
- Captura: `capturas-qt/27-patron-sonidos.png`.

### Avance: pistas de instrumento sin región (13-12-2026)

Una pista de instrumento recién agregada (doble clic abajo de las pistas, o clic derecho → agregar) no tiene regiones, y antes había que crear una para poder escribir notas o un patrón. Ahora:

- **Doble clic en el espacio vacío** de una pista de instrumento crea una región MIDI de un compás ahí y abre el piano roll.
- **Patrón**:
  - Con una pista de instrumento elegida, la rejilla aparece enseguida («sin región: se crea al tocar un paso»).
  - Al prender el primer paso (o llenar, o al azar) se crea la región en el cursor.
  - En modo batería, si la pista estaba vacía y con el sintetizador, pasa a la caja de ritmos.
  - «+ Patrón» con una pista de instrumento elegida crea la región en esa pista, no otra pista nueva.
- **Piano roll**: sin región muestra «Crear región MIDI en el cursor» para la pista de instrumento elegida.
- Arreglado: sin patrón, la barra de la pestaña Patrón se corría al medio.
- `Estado::crear_region_midi` lo hace en un solo lugar.
- Captura: `capturas-qt/28-instrumento-sin-region.png`.

### Avance: plugins esenciales, gráficos para todo, sonidos reales y duplicar (14-12-2026)

- **Plugins esenciales y sin repetidos**: de los 311 plugins encontrados (194 de LSP, 49 de Calf, 68 de x42) quedan 24.
  - De LSP, los esenciales, en su versión estéreo: EQ paramétrico y gráfico, filtro, compresor, sidechain, multibanda, limitador, puerta, expansor, procesador dinámico, clipper, reverbs, delays, chorus, flanger, phaser, samplers, analizador, crossover y trigger.
  - Los plugins del usuario (VST3 como Kontakt) siempre se muestran.
  - Del mismo plugin queda uno solo: VST3 antes que LV2 y estéreo antes que mono.
  - En el navegador se agrupan por proveedor y categoría («LSP · Compresores y dinámica»), sin «LSP» ni «Stereo» en el nombre.
  - «Esenciales / Todos» muestra el resto si hace falta.
  - Herramientas: `cargo run -p engine --example listar_plugins` y `cargo run -p nucleo --example plugins_esenciales`.
- **Todos los efectos tienen gráfico** (tarjeta y ventana flotante):
  - Un analizador en vivo en el motor (`Fx::mira`, FFT de 4096 muestras, solo mientras se mira) muestra el espectro de lo que entra (gris) y de lo que sale (naranja), con el historial de nivel abajo. Sirve para los efectos propios y para los plugins.
  - Encima, un dibujo con los parámetros: los ecos del delay, la caída de la reverb, la onda de la modulación y la curva de la saturación o de los bits.
  - El EQ y el compresor siguen con sus editores.
- **Sonidos reales**:
  - Nueva categoría «Librerías» en el navegador con las 51 librerías libres del catálogo (pianos, baterías, percusión, bajos, cuerdas, vientos…).
  - Se descargan con el avance a la vista y al terminar quedan en la pista.
  - Las instaladas también aparecen en «Instrumentos» (como «Sonidos reales · Pianos»…).
  - Usar una librería la carga en la pista de instrumento elegida (o en una nueva) en otro hilo.
  - **Patrón**: el botón «Kit» elige la batería QUANTUM o una librería de batería o percusión (instalada o para descargar). Los patrones nuevos usan la primera batería real instalada.
- **El instrumento de la pista a la vista**:
  - Las pistas de instrumento muestran en su cabecera una etiqueta con su instrumento: plugin, librería, «Batería QUANTUM» o «Sintetizador».
  - Un clic lo abre: la ventana propia del plugin si tiene, o la ventana flotante con los parámetros del sintetizador o el volumen y las teclas de la librería.
- **Duplicar como en Ableton Live**:
  - **Ctrl+D** (Editar → Duplicar, configurable en los atajos) copia las regiones elegidas justo después y deja elegida la copia para seguir duplicando.
  - **Alt+arrastrar** una región deja una copia en su lugar.
- Arreglado: al desplazar mientras sonaba, las cabeceras se movían y los clips no. Ahora, mientras suena, se repinta todo el lienzo.
- Capturas: `capturas-qt/29-analizador-efecto.png`, `30-libreria-en-pista.png`, `31-instrumentos-agrupados.png`.

### Avance: los instrumentos suenan al tocarlos y se ven en el mixer (14-12-2026)

- **Por qué no sonaba**: el motor solo pasa el MIDI en vivo (teclado, ventana del instrumento, carriles del patrón) a las pistas con «I» o «R» encendido, y las pistas nuevas los tienen apagados. Ahora, como en Ableton Live, la **pista de instrumento elegida escucha sola**: se enciende su «I», y al elegir otra pista se apaga si se había encendido sola. La librería sí sonaba al reproducir: Ixox Flute, pasada a audio desde la app, dio un pico de 0,52. Se probó con `cargo run -p engine --example probar_sfz -- <archivo.sfz>`.
- **Patrón según el instrumento**: con un instrumento melódico (una librería, un plugin o el sintetizador) abre en modo **Notas** desde donde suena el instrumento (la flauta, desde Do4). Con una batería o percusión, en modo **Batería**. Antes escribía notas 36–51, que la flauta no tiene.
- **Ventana del instrumento**:
  - un **teclado para tocarlo con el mouse**, con las teclas que suenan en claro y las otras apagadas;
  - el rango («suena de la tecla 60 a la 96») y cuántas muestras tiene;
  - el volumen y, si la librería las nombra, sus teclas;
  - el sintetizador muestra todos sus controles; el modo batería, su volumen.
- **Mixer**: en las pistas de instrumento, la primera casilla de la tira muestra el instrumento («Ixox Flute») y un clic lo abre (su ventana VST3 o la flotante).
- **Dispositivos**: la tarjeta del instrumento muestra el nombre real y sus controles (antes decía «Sintetizador QUANTUM» aunque hubiera una librería).
- `Sampler::rango()` y `Sampler::zonas()` en el motor.
- Capturas: `capturas-qt/32-ventana-instrumento.png`, `33-instrumento-en-mixer-y-patron.png`.

### Avance: teclados MIDI USB en caliente y Configuración → Audio y MIDI (14-12-2026)

- **Teclados y controladores MIDI al enchufarlos**:
  - QUANTUM ya conectaba todas las entradas MIDI, pero solo al arrancar: un teclado enchufado con QUANTUM abierto no aparecía.
  - Ahora `Estado::revisar_midi` mira las entradas cada 2 s. Si se enchufa o desenchufa algo, reconecta todas sin reiniciar y avisa («MIDI conectado: A-Series Keyboard Keyboard»).
  - Probado con el Roland A-Series que está conectado (`cargo run -p engine --example listar_midi` lo lista).
  - Junto con la escucha automática de la pista elegida, el teclado ya toca el instrumento de la pista.
- **Configuración → Audio y MIDI…** (ventana nueva):
  - **Audio**:
    - salida y entrada (las placas del sistema, USB primero, o «Ninguna» para no grabar), frecuencia (automática, 44,1, 48, 88,2 o 96 kHz), búfer (automático o de 64 a 2048 muestras, con los ms) y sistema (automático/PipeWire o ALSA);
    - aviso si PipeWire fuerza el tamaño de bloque;
    - lo que usa el motor ahora: sistema, frecuencia, bloque, latencia, canales de entrada y carga;
    - «Aplicar y reiniciar» guarda la canción si hay cambios y vuelve a abrir QUANTUM con ella.
  - **MIDI**:
    - cada teclado o controlador con una luz que se prende al tocar (actividad por puerto en el motor, `engine::actividad_midi`) y su estado;
    - «En uso / Usar» para apagar una entrada (se guarda en `Ajustes::midi_apagados`);
    - «Buscar de nuevo».
- Guion: `comando <nombre>` ejecuta un comando de la ventana (p. ej. `comando audio-midi`).
- Captura: `capturas-qt/34-audio-y-midi.png`.
- Pendiente aparte: `crates/app` (la app vieja en egui) no compila desde antes (`Node` sin `fx_auto`/`midi_fx`/`sends_pre`, `FxKind::Opto` sin cubrir). No se tocó.

### Avance: teclado fuera de rango, nombre de la canción arriba y datos al crearla (14-12-2026)

- **Teclado MIDI que «no suena»:** se probó mandando notas al puerto de QUANTUM con `aplaymidi`
  (el mismo camino que el teclado USB) y la pista elegida las toca. La causa probable es el rango:
  Ixox Flute suena solo de Do4 a Do7 (notas 60–96) y un teclado en su octava normal toca debajo.
  Ahora, si una tecla cae fuera del rango del instrumento de la pista elegida, QUANTUM avisa
  abajo: «Ixox Flute suena de Do4 a Do7: Do3 queda por debajo (cambia de octava en el teclado)»
  (como mucho cada 4 s). En Configuración → Audio y MIDI se ve la última nota recibida (nombre,
  número, fuerza y canal) y el rango del instrumento elegido (captura 35).
- **Nombre de la canción** en la barra de arriba, a la derecha, con un punto naranja si hay
  cambios sin guardar; un clic abre sus datos.
- **Datos de la canción** (título, artista, álbum, compositor, productor, año, género,
  sello/editorial, copyright, ISRC y notas): se completan al crear la canción en Inicio (el año
  viene puesto) y se cambian en Archivo → «Datos de la canción…» (capturas 36 y 37). Se guardan en
  `SongMeta` del proyecto; al crear se anotan autor y fecha, y al guardar, la fecha de guardado.
- Guion: comandos `nivel` (imprime el nivel del master) y `tocar <nota> [fuerza]`.
- Nota de pruebas: el guion corre en la vista de arreglo, así que hace falta `QUANTUM_ABRIR`; para
  ver Inicio se usa `comando nueva`.

### Avance: fuerza del teclado MIDI (14-12-2026)

- Con `aseqdump` se vio lo que manda el Roland A-49 al tocar normal: notas con fuerza de 1 a 59
  (casi todas por debajo de 15). Con fuerza 1–12 cualquier instrumento queda en −40 dB: «no suena
  nada», aunque QUANTUM recibe las notas.
- Nueva **curva de fuerza** para los teclados (Configuración → Audio y MIDI → «Fuerza al tocar»):
  Normal, Más sensible (v^0,5), Muy sensible (v^0,3) o Fija (100). Se aplica al llegar la nota
  (`engine::poner_curva_fuerza`), así vale también para lo que se graba. Se guarda en
  `Ajustes::midi_curva`.
- Si llegan varias notas seguidas muy suaves (fuerza < 24), QUANTUM avisa y sugiere la curva.
- Medido con notas de fuerza 5: master 0,010 con curva normal y 0,06–0,09 con «Más sensible».

### Avance: pista MIDI sin instrumento y spec 002 de herramientas MIDI (14-12-2026)

- **Pista MIDI** («Solo MIDI»): solo notas, sin muestras ni sintetizador. Se agrega desde
  «Agregar pistas» (nueva opción MIDI) o desde el clic derecho de pistas y del fondo. Se guarda como
  `instrument: "ninguno"` y al abrir queda igual. El chip de la cabecera y el mixer dicen «Solo
  MIDI»; un clic ofrece «Poner el Sintetizador QUANTUM» o «Elegir un instrumento en el
  navegador…». A una pista de instrumento se le puede quitar con «Quitar el instrumento (solo
  MIDI)» (`Estado::quitar_instrumento`). Las regiones y el piano roll funcionan igual.
- Probado con guion: pista MIDI con 3 notas del patrón, guardar, reabrir (sigue «Solo MIDI», con
  su región) y el menú del chip (captura 38).
- **Spec 002** (`specs/002-herramientas-midi/spec.md`): todas las herramientas MIDI que traen los
  DAW y los plugins del mercado, hechas dentro de QUANTUM sin nada de terceros. Cubre ruteo y
  salida MIDI, grabación (encima, capturar, por pasos), piano roll (carriles de CC, notas
  fantasma, escala), transformaciones, generadores, efectos MIDI en vivo, otros editores (lista,
  batería, partitura), teclados y sincronía, y archivos. Orden P1/P2/P3 y preguntas abiertas.

### Avance: spec 002, prioridad P1 de las herramientas MIDI (14-12-2026)

Todo propio, sin nada de terceros. Probado con guiones y con notas MIDI reales mandadas al
puerto de QUANTUM con `aplaymidi`.

- **Ruteo** (Inspector → MIDI):
  - «Canal de entrada» (1–16 o todos).
  - «Tocar en»: MIDI a otra pista. El instrumento de destino toca las regiones de la pista MIDI y
    escucha el teclado cuando ella escucha (`Node::escucha_de`). Probado: master 0 sin ruteo y
    0,06–0,31 con ruteo.
  - «Salida MIDI» y «Canal de salida» a un puerto externo (`engine::abrir_salida_midi`, un hilo
    por puerto; al parar se sueltan todas las notas). Probado con `aseqdump` en Midi Through.
  - Se guardan en el proyecto (`midi_canal_entrada`, `midi_a`, `midi_salida`,
    `midi_canal_salida`), y `midi_a` se corre al mover o borrar pistas.
- **Grabación:**
  - Grabar encima ya existía.
  - Ahora se graban también los controles (CC, pitch bend, aftertouch) en la región
    (`Clip::controles`, `ClipState::controles`).
  - Configuración → Audio y MIDI → «Grabar con bucle»: una toma por vuelta o todas juntas.
  - **Capturar MIDI** (Transporte, Ctrl+Mayús+C): probado, 6 notas y 3 CC 1 en su ritmo.
  - **Entrada por pasos** (piano roll → «Por pasos»): probado, 3 notas en pasos de 1/16 y un
    acorde de 3 juntas (captura 40).
- **Carriles de controles** en el piano roll («Carril»): pitch bend, CC 1/7/10/11/64/71/74 y
  aftertouch. Arrastrar dibuja escalones y Alt+arrastrar borra. El sintetizador y el sampler
  responden ahora también a volumen (CC 7) y expresión (CC 11).
- **Escala** (`nucleo::escalas`, 13 escalas, se guarda con la canción): resaltar con la tónica en
  naranja, «Plegar» y «De los acordes» (captura 39).
- **Transformar ▾**: cuantizar al 50 %, swing, humanizar, legato, largo de la rejilla, estirar y
  comprimir, un grado arriba o abajo, llevar a la escala, octavas, al revés, espejo y limpiar.
- Pruebas: 100 del motor y 55 del núcleo pasan, incluidas las nuevas de escalas y expresión.
- Queda de P1 (filas 🟡 del spec): reloj y compensación de latencia de la salida MIDI, cualquier
  CC por número y curvas en los carriles, y un diálogo de cuantizar con fuerza y ventana.

### Avance: P1 de las herramientas MIDI terminado (14-12-2026)

- **Salida MIDI a tiempo**:
  - Cada mensaje lleva la hora exacta en que suena su muestra en la salida de audio
    (`Engine::momento_bloque`, `devices::ns_de`). Así la latencia del audio queda compensada.
  - El hilo de cada puerto lo manda a esa hora, y cada pista tiene «Corrimiento ms» (±200).
  - Medido con `arecordmidi`: pasos de 136,4 ms salieron a 137, 273 y 409 ms, y el acorde junto.
- **Reloj MIDI de salida**:
  - Configuración → Audio y MIDI → Salidas → «Reloj» por puerto (`Ajustes::midi_reloj`,
    `Engine::relojes`).
  - Manda 24 pulsos por negra, posición, Start/Continue y Stop.
  - Medido: 90 pulsos en 2 s a 110 bpm.
- **Bug grave arreglado**: QUANTUM escuchaba su propio puerto de salida como si fuera un teclado.
  Lo que mandaba volvía a entrar y la pista elegida lo reenviaba en cada bloque. Ahora los puertos
  «Quantum DAW» no se escuchan (`devices::es_propio`).
- **Carriles**:
  - «Programa» (cambio de programa) y «Otro CC…» con cualquier número.
  - Mayús+arrastrar dibuja una línea y Ctrl+Mayús+arrastrar una curva.
  - Probado: CC 20 en rampa de 7 a 116 y programa 78 (captura 41).
- **Cuantizar…**: diálogo con fuerza, ventana, swing (50–75 %) y finales. Probado: humanizar y
  después cuantizar al 100 % devuelve las notas a la rejilla.
- **Plegar ▾**: todas las filas, las de la escala o solo las que tienen notas.
- **Tempo al capturar**:
  - Con la canción parada se detecta el tempo de lo tocado (`grabacion::tempo_de`, con prueba).
  - En una canción vacía la canción toma ese tempo; si no, solo se avisa.
  - Medido: notas cada 0,6 s → «tocaste a unos 100,0 bpm».
- La cabecera del piano roll pasa a dos filas.
- Pruebas: 100 del motor y 56 del núcleo pasan.

### Avance: elegir varias notas con el mouse y revisión de lo que falta (14-12-2026)

- **Piano roll, selección con el mouse:**
  - Arrastrar en un lugar vacío elige con un rectángulo (antes solo con Ctrl); con Mayús o Ctrl
    se suma a lo elegido.
  - Mayús+clic suma o quita una nota.
  - Clic en el teclado de la izquierda elige todas las notas de esa altura, y arrastrando por el
    teclado se elige un rango de alturas.
  - Probado con guion (capturas de la prueba en el scratchpad).
- **Spec 002 §7**: revisión de lo que falta para que la herramienta MIDI sea la más completa y fácil
  de usar, con un orden propuesto: primero facilidad de uso (herramientas puntero, lápiz y goma,
  cabecera en una fila, barra de la nota, copiar arrastrando, seguir el cursor), después notas
  silenciadas, probabilidad, dibujo en la escala y bucle de la región, y luego el resto de P2.

### Avance: piano roll más fácil de usar (spec 002 §7.2, 14-12-2026)

- **Herramientas**:
  - Puntero, lápiz y goma, con teclas 1, 2 y 3 cuando el piano roll tiene el foco
    (`Principal.enRoll`).
  - El lápiz crea una nota del largo de la última y arrastrando la alarga; la goma borra lo que
    toca.
  - Ícono de lápiz propio.
- **Alt+arrastrar** copia las notas elegidas; si no se mueven, no quedan duplicadas.
- **Cabecera en una fila**, con «Escala ▾» en un panel (tónica, tipo, de los acordes y filas).
- **Barra de la nota**: cuántas hay elegidas, y Nota, Fuerza y Largo editables (`PianoRoll::info`,
  `LARGOS`). Sin nada elegido, muestra la ayuda de la herramienta.
- **Seguir** el cursor al sonar y por pasos, **Ver todo** (también doble clic en la regla) y un
  botón **?** con la ayuda.
- Probado con guion: el lápiz crea y alarga, la goma borra, Alt+arrastrar copia, y elegir todo con
  fuerza 64 y largo 1/8 cambia las dos notas (captura 42).
- Sin probar con el teclado real: las teclas 1, 2 y 3 dentro del piano roll.

### Avance: piano roll más completo (spec 002 §7.3, 14-12-2026)

- **Notas silenciadas** (tecla 0), **probabilidad** por nota y **azar de fuerza**. El sorteo es fijo
  por nota y pasada (`PropMidi::ronda`, que sube al arrancar y en cada vuelta del bucle). Se
  guardan en `ClipState::notes_azar`. Prueba del motor `silenciadas_y_probabilidad`.
- **Carril «Probabilidad»**; en la barra de la nota, «Prob. %», «± fuerza» y «Silenciar».
- **Elegir ▾** por criterio y dar vuelta la selección.
- **Cuchilla** (herramienta 4), **Unir notas seguidas** y **Partir en la rejilla**.
- **Dibujo en la escala**, y el doble clic usa el largo de la última nota.
- **Notas fantasma** de las otras pistas (Vista ▾) y **bucle de la región** con el ícono.
- **Bug arreglado**: el lápiz creaba notas fuera de la región, que no sonaban. Ahora la región
  crece hasta el compás siguiente.
- Probado con guion: silenciadas, 50 %, una de cada dos, cuchilla, fantasma, bucle y región que
  crece (captura 43). Pruebas: 101 del motor y 56 del núcleo.

### Avance: P2 de las herramientas MIDI (14-12-2026)

- **8 efectos MIDI nuevos** (11 en total): Escala, Tono, Azar, Largo, Eco MIDI, Redoble, Rasgueo y
  Modulador.
  - Llevan una cola propia para programar notas a futuro y un reloj en negras que avanza siempre
    (comparado en muestras redondeadas).
  - Las escalas viven ahora en el motor (`midi_fx::ESCALAS`) y el efecto Escala sigue a la de la
    canción.
  - El menú «+ Efecto MIDI» y el navegador toman la lista del motor (`Inspector.tiposMidiFx`).
  - Pruebas nuevas del motor: escala y tono, eco, largo y rasgueo, redoble y modulador.
- **Generar…** (piano roll, `nucleo::generar`, con pruebas):
  - ritmo euclídeo;
  - bajo que sigue la pista de acordes (raíz, raíz y quinta, octavas, caminando);
  - 8 progresiones con ritmo, que también se escriben en la pista de acordes.
- **Groove…**: 4 grooves propios o el sacado de una región, con cantidad.
- **Varias regiones**: las regiones MIDI elegidas en el arreglo se ven juntas en el piano roll, cada
  una con su color; un clic en una nota de otra pasa a editarla sin mover la vista.
- La barra de la nota es más compacta para que entre todo.
- Probado con guion:
  - progresión C–G en la pista de acordes, bajo caminante, euclídeo, swing, y Eco aplicado a la
    región (76 notas) (captura 44);
  - varias regiones y cambio con un clic (capturas 45 y 46).
- Pruebas: 105 del motor y 58 del núcleo.

### Avance: lo que quedó de P2 de las herramientas MIDI (14-12-2026)

- **5 efectos MIDI nuevos** (16 en total):
  - **Divisor**: separa por tecla o por fuerza, con un tono para cada zona.
  - **Mono**: la última, la más alta o la más baja; volver a la anterior, legato y portamento
    (CC 5 y CC 65).
  - **Mapa**: cuatro pares «de → a» con los nombres de la batería General MIDI.
  - **Filtro MIDI**: tipos de mensaje, canal, rango de notas y fuerza mínima.
  - **Pedal**: sostener, sostenuto y el CC 64 del teclado manejado por el efecto.
- **Modulador** con envolvente (ataque, caída, sostén y soltar, con cada nota) y con destino
  «un parámetro de un efecto de la pista».
  - El motor pasa el valor (`MidiFx::modulacion`) al efecto después de la cadena MIDI.
  - El Inspector muestra los efectos y sus parámetros por nombre, y solo los parámetros que
    cuentan (`MidiFx::se_usa`).
- **Condición por vuelta** en las notas: `Note::cond`, `engine::CONDICIONES`, `Engine::vuelta`;
  se guarda en `notes_cond`.
  - En el Patrón, la fila de abajo muestra Fuerza, Probabilidad o Condición de cada paso.
- **Transformar → Variar…** (`nucleo::generar::variar`, con semilla); «Otra» deshace y prueba otra.
- **Generar… → Relleno de batería** (`nucleo::generar::relleno`).
- **Groove… → Sacarlo de un audio** (`nucleo::generar::groove_de_audio`, con `find_onsets`).
- Probado con guion:
  - el Patrón con un paso «1/2» y otro al 40 % (captura 47);
  - el relleno de tambores bajando (captura 48);
  - Modulador hacia el «Filtro DJ», Divisor y Pedal, todo guardado en la canción.
- Pruebas: 110 del motor y 61 del núcleo.

### Avance: clic derecho en la regla y en el fondo del arreglo (14-12-2026)

- Clic derecho en los compases de la regla (o en la fila de marcadores, fuera de un marcador): menú
  con «Poner el cursor aquí», encender o apagar el loop, «Loop en este compás», «Loop en las regiones
  elegidas», «Quitar el loop» y «Agregar un marcador aquí». Antes, el clic derecho solo movía el
  cursor.
- El menú del fondo del arreglo suma lo mismo y «Pegar aquí».
- Probado con guion: el loop se apaga y se quita desde el menú.

### Avance: abrir canciones más rápido (15-12-2026)

- El sampler decodifica las muestras de una librería en varios hilos a la vez
  (`sampler::decodificar_todas`).
  - Osiris Piano (1242 FLAC) pasó de 17,2 s a 3,0 s.
  - «nuevo test» abre en 7,7 s en vez de 18,8 s, contando el arranque.
- `nucleo/examples/medir_abrir.rs` mide cuánto tarda cada instrumento y la canción entera.
- La canción se abre sin esperar a los instrumentos (`nucleo::cancion::abrir_rapido`).
  - Las librerías y los plugins de instrumento se cargan después, en otros hilos: cada librería en
    el suyo y los plugins de a uno.
  - Cada uno se pone en su pista al llegar (`Estado::recibir_instrumentos`); abajo dice «Cargando N
    instrumento(s)…» y después «Instrumentos listos».
  - «nuevo test» se ve en 4,0 s contando el arranque (antes 18,8 s) y sus instrumentos quedan listos
    unos segundos después.

### Avance: la app ya no se cierra sola y sin tomas en MIDI (15-12-2026)

- Se cerraba al pasar el mouse sobre una región de menos de 8 píxeles (zoom alejado): las manijas
  de fundido usaban `clamp` con el mínimo por encima del máximo.
  - Ahora usan `entre`, que no falla.
  - Arreglados igual: estirar una región muy corta, cortar una nota de largo 1 en el piano roll y
    mover un marcador del editor de audio entre dos muy juntos.
- Las pistas de instrumento y MIDI no usan tomas.
  - Las vueltas del loop se juntan siempre en una región.
  - El punch reemplaza el tramo.
  - No se muestran carriles ni el botón de tomas.
  - Se quitó la opción «Grabar con bucle» de la configuración.

### Avance: acordes con círculo de quintas, guitarra y piano (15-12-2026)

- Ventana → «Acordes (guitarra y piano)…». También se abre con clic derecho en un lugar vacío de la
  fila de acordes (el cursor va ahí) o con «Ver en guitarra y piano…» en el menú de un acorde.
- Círculo de quintas: mayores afuera y relativas menores adentro.
  - Al centro, la tonalidad y su armadura.
  - Los acordes vecinos de la tonalidad se resaltan, y abajo están sus 7 grados.
- 30 tipos de acorde por grupo: tríadas, séptimas, suspendidos, sextas, extendidos y alterados
  (`nucleo::acordes::TIPOS` y `NOMBRES_TIPOS`). Nombres en C D E o en Do Re Mi.
- Guitarra: hasta 8 posiciones por acorde, calculadas en el diapasón (`nucleo::acordes::guitarra`).
  - Muestra cuerdas al aire y apagadas, cejilla, el traste de inicio y la nota de cada cuerda; la
    raíz va en naranja.
  - Prueba: hay digitación para los 360 acordes, y C, Em y F con cejilla salen como se tocan.
- Piano: dos octavas con las teclas del acorde. Las teclas suenan al tocarlas.
- Escucha previa al elegir (se puede apagar): la guitarra rasgueada y el piano con todas las notas
  juntas.
- «Poner en la pista» (o doble clic en un acorde) cambia el acorde donde está el cursor, o agrega uno
  que dura hasta el próximo acorde, como mucho un compás.
- Capturas 49 y 50.
- La escucha previa de los acordes suena con su propio piano y su propia guitarra, no con la pista
  elegida.
  - Son dos librerías livianas de FreePats, CC0: Upright Piano KW (piano vertical Kawai, 33 MB) y
    Spanish Classical Guitar (guitarra criolla de nylon, 4,7 MB).
  - Se descargan solas la primera vez; mientras tanto suena como antes.
  - El acorde se dibuja aparte con el sampler (rasgueado en la guitarra) y suena por la escucha
    previa del motor.
  - Las dos quedan también en el catálogo de librerías, para usarlas en pistas.
  - El instalador de librerías ahora abre también `.7z`.
  - Probado grabando la salida del sistema: se oyen la guitarra y el piano, con picos de 0,45.

### Avance: abrir recientes y abrir desde Inicio (15-12-2026)

- Archivo → «Abrir» es un submenú con las 5 canciones más recientes (nombre y carpeta) y «Abrir
  carpeta…».
- Desde Inicio, con otra canción ya abierta, abrir una reciente o con «Abrir otra…» quedaba en la
  página de inicio.
  - Ahora cada canción que termina de abrirse sale del inicio (`Cancion.carpeta` avisa siempre,
    aunque sea la misma).
  - Probado con guion.

### Avance: interfaz rápida con la ventana maximizada y soltar librerías en pistas (15-12-2026)

- Con la ventana maximizada en la pantalla de 3440×1440, cada cuadro tardaba 28,7 ms (unos 29 por
  segundo) y el arreglo hasta 97 ms.
  - Causa: el arreglo, el mixer, el piano roll y el editor de audio se dibujaban con el procesador
    en una imagen del tamaño de la ventana, que después se copiaba a la tarjeta de video.
  - Ahora se dibujan en la tarjeta de video (`renderTarget: FramebufferObject`, con suavizado):
    9,2 ms por cuadro, a 55–60 por segundo; el arreglo baja a 4 ms.
- El mixer redibuja sus medidores 30 veces por segundo, no en cada cuadro.
- El navegador relee las librerías cada 3 s (antes cada 0,7 s).
- Con `QUANTUM_MEDIR=1`, lo que tarda más de 2 ms en el hilo de la interfaz se escribe en la salida
  (`medir.rs`).
- Arrastrar una librería del navegador (Osiris Piano, Ixox Flute…) no hacía nada: llevaba
  «instrumento:undefined».
  - Ahora lleva «libreria:id». Soltada sobre una pista de instrumento o MIDI, reemplaza su
    instrumento; en otro lugar, crea una pista nueva.
  - Si no está instalada, se descarga y después se pone.
  - Probado con guion: Calf Organ pasa a Upright Piano KW e Ixox Flute a Spanish Classical Guitar.
- Probado: el dibujo en un hilo aparte (`QSG_RENDER_LOOP=threaded`) cierra el programa, porque el
  dibujo lee el estado del hilo de la interfaz.

### Avance: separar audio en pistas con IA, dentro de QUANTUM (18-12-2026)

- Clic derecho en una región de audio → «Separar en pistas con IA (voz, batería, bajo…)…».
  - Ventana: modelo de 4 partes (voz, batería, bajo, otros) o de 6 (más guitarra y piano), qué
    partes se quieren y «lo demás junto en Resto» (o «Acompañamiento» si solo se pide la voz).
  - Barra de avance con el tiempo que falta y Cancelar.
  - Las partes van a pistas nuevas debajo, alineadas con la región, con el color de cada parte;
    la región original queda silenciada. Ctrl+Z lo deshace. Los WAV quedan en la canción.
- Motor propio en Rust (`nucleo::separar::separar_onnx`): el modelo htdemucs (MIT) en ONNX corre
  con ONNX Runtime (crate `ort`) en el mismo programa. Sin Python ni programas aparte.
  - Ventanas de 7,8 s a 44,1 kHz, solapadas un cuarto y juntadas con fundidos lineales.
  - Deja dos núcleos libres para que el audio y la interfaz sigan andando.
  - Los modelos se descargan la primera vez a `~/.local/share/quantum-daw/ia/modelos`:
    4 partes 158 MB (StemSplitio/htdemucs-onnx, pesos fp16), 6 partes 235 MB
    (smank/htdemucs-onnx). Ambos MIT.
- Medido con el procesador: unos 50 s por 48 s de audio; una región de 200 s, unos 3 minutos.
- Probado: una grabación de voz queda casi entera en «Voz» y la suma de las partes da el original
  (diferencia rms 0,002). En la app, con guion: la región de guitarra de «Kuñatai Chokokue» se
  separó en 4 pistas (captura 51).
- Guion: `importar <ruta>` y `accion elegir-region <pista> <región>`; comando
  `separar:<4|6>:<máscara>:<resto 0|1>`.
- Los motores de la etapa GTK (demucs.cpp y Python con CUDA) siguen en `nucleo::separar` para
  esa interfaz.

### Avance: dibujo nítido, la toma en vivo y la barra espaciadora (24-12-2026)

- **Pixelado:** venía de dibujar las vistas con la tarjeta de video (15-12-2026): sin muestras
  múltiples (medido: 0) Qt no suaviza los bordes. Se vuelve al dibujo normal, suavizado, y para que
  no vuelva la lentitud se repinta solo lo que cambia: las cabeceras y los medidores al reproducir,
  la franja del cursor en los editores y la punta de la onda al grabar. A pantalla completa
  (3440×1440) el cuadro al reproducir tarda 10,3 ms de media (28,7 ms con el dibujo entero).
- La letra Rubik va dentro del programa: antes se usaba la del sistema.
- **La toma en curso se ve:** región roja «Grabando…» con la onda (audio) o las notas (MIDI) hasta el
  cursor, también en loop y con punch. La vista pasa de página y la barra de desplazamiento crece.
- **Espacio y los demás atajos:** un campo de texto (el título de la canción nueva, la búsqueda) se
  quedaba con el teclado. Ahora lo suelta con un clic afuera, Enter, Escape o al quedar escondido.
  El transporte responde también con una ventana flotante al frente.
- Qt dibuja siempre desde el hilo de la interfaz, fijado por el programa.
- Probado con mouse y teclado reales en una pantalla virtual, y con una señal y notas MIDI de prueba.

### Avance: editar las tomas (24-12-2026)

- **Lo que se corta en la región se corta en la toma que suena:** borrar un rango o una región,
  Ctrl+X, la cuchilla, la goma y «Cortar en el cursor» llegan también a esa toma. Las demás no se
  tocan. Si se borra todo lo que usa una toma, la toma se conserva para volver a usarla.
- **Rango sobre una grabación:** arrastrar por la mitad de abajo de una región marca un rango (antes
  solo se podía empezar en un lugar vacío); desde la mitad de arriba se mueve, como siempre. Ctrl+C y
  Ctrl+X usan el rango si hay uno. Menú de la región: «Cortar en los bordes del rango».
- **En los carriles de tomas:** clic usa esa parte, arrastrar marca un rango (Supr lo borra, un clic
  adentro lo usa), cuchilla, goma y menú con usar, cortar o borrar la parte. Lo que se hace en la toma
  que suena llega a la pista.
- La parte de cada toma que suena se ve con el color de la pista; el resto, apagado.
- Pruebas nuevas en `nucleo::tomas`, y probado con mouse y teclado en una pantalla virtual, también
  después de guardar y volver a abrir.

### Avance: curvas en fundidos, regiones, pistas y MIDI (25-12-2026)

- **Fundidos con forma:** Natural, Recta, Suave en S, Lenta al empezar y Rápida al empezar. El tirador
  naranja del medio dobla la curva (doble clic: sin doblar). Clic derecho sobre el fundido: forma,
  largo y quitar; también en el menú de la región, para todas las elegidas.
- **Línea de volumen en la región:** doble clic en la línea de ganancia agrega un punto (en un punto lo
  borra), se arrastran, y cada tramo se dobla o elige su forma. La onda se dibuja como suena.
- **Pistas:** los tramos de la automatización también se doblan (volumen, paneo y parámetros de
  efectos). Menú de la pista: fundido de entrada o de salida de 1, 2, 4 u 8 compases.
- **MIDI:** los fundidos, la ganancia y la línea de volumen de las regiones MIDI ahora suenan (antes solo
  se dibujaban): van sobre el sonido del instrumento, así se funden también las notas largas. En un
  sintetizador externo cambian la fuerza de cada nota. «Convertir MIDI a audio» ahora sí deja
  callada la región original.
- Corregido: arrastrar un punto de la automatización de un efecto movía la línea de volumen.
- Motor: `engine::curvas`; núcleo: `nucleo::fundidos` y `Pista::fundido_de_pista`. Se guardan con la
  canción; las canciones de antes se abren igual.

### Avance: el puntero siempre mueve, y herramienta Rango (25-12-2026)

- **Puntero (1):** arrastrar mueve la región desde cualquier parte. Antes la mitad de abajo marcaba un
  rango y no dejaba moverla (tampoco los pedazos después de cortar). En un lugar vacío sigue marcando
  un rango. Un clic corrido menos de 3 px ya no mueve la región.
- **Rango (4), herramienta nueva:** arrastrar sobre la región elige una parte, para borrarla (Supr),
  cortarla (Ctrl+X) o copiarla (Ctrl+C). Está en la barra, en el menú Editar y en los atajos. En el
  piano roll, 4 sigue siendo la cuchilla.

### Avance: la versión Qt es QUANTUM DAW (25-12-2026)

- Queda una sola instalada: la de Qt, como `~/.local/bin/quantum-daw`, con el lanzador «QUANTUM DAW».
  `install.sh` ya compila e instala esta. Los paquetes (`packaging/`, GitHub Actions) todavía arman la
  interfaz vieja: falta pasarlos a Qt antes de publicar una versión.
- **Doble clic en un `.qtm`** abre la canción (el programa acepta el archivo o su carpeta).
- **Escaneo de plugins VST2 y VST3:** la versión Qt no lo atendía y, con un plugin nuevo, abría otra
  copia del programa en vez de leerlo. Probado con Kontakt 8.
- **Mixer** vacío al arrancar directo con una canción: ahora se pinta al tomar su tamaño.
- La ventana se une a su lanzador en el escritorio (ícono y nombre).

### Avance: exportar la mezcla y las pistas (25-12-2026)

- **Archivo → Exportar… (Ctrl+E):** la mezcla en un archivo, o cada pista en el suyo, en WAV (16, 24 y
  32 bits), FLAC, MP3 320 u OGG. Toda la canción (con el final de los ecos y reverbs), el bucle o el
  rango elegido (corte exacto). Va a `Rendered/` dentro de la canción o a la carpeta que se elija, con
  avance y cancelar; nunca pisa un archivo que ya existe. Al terminar dice el pico y los LUFS, y avisa
  si pasa de 0 dB.
- **Pistas por separado:** cada una suena como en la mezcla, con su parte de los buses y envíos.
  Sumadas dan la mezcla sin el Master (probado con «Campo Abierto»). Con el Master, opcional.
- Motor: `Engine::exportar` deja apagarse lo que venía sonando para que no se cuele al principio, y al
  aislar una pista procesa solo lo que esa pista necesita. Núcleo: `nucleo::exportar`.
- El MP3 llega hasta 48 kHz: en canciones de 88,2 o 96 kHz lo dice y pide otro formato.

### Avance: elegir y mover varias regiones (30-12-2026)

- **Recuadro:** con el puntero, arrastrar desde un lugar vacío (también debajo de las pistas) elige las
  regiones que toca; en el borde, la vista se desliza. Antes marcaba un rango de tiempo: eso queda
  solo para la herramienta Rango (4).
- **Ctrl+clic** suma o quita una región, **Mayús+clic** elige todas hasta esa y **Ctrl+A**, todas las de
  la canción. En los nombres de las pistas, Ctrl y Mayús eligen también sus regiones.
- **Mover juntas:** arrastrar una mueve todas las elegidas (antes solo esa), en el tiempo y de pista, sin
  perder la distancia entre ellas. Con Alt se copian todas. Se deshace de una vez.
- Bajar o subir una región de pista ya no la corre en el tiempo por el imán.
- Núcleo: `nucleo::seleccion`.

### Avance: convertir audio en MIDI (30-12-2026)

- **Clic derecho en un audio → Convertir audio en MIDI…:** una melodía (una nota por vez), acordes o
  batería, con un control de menos a más notas. Las notas quedan en una pista nueva debajo del audio, que
  sigue igual; «Ver las notas» abre el piano roll y «Probar de nuevo» la quita para cambiar los ajustes.
- Melodías y acordes: modelo Basic Pitch (Apache 2.0, 230 KB, dentro del programa) con decodificación
  propia: quita armónicos, separa notas repetidas y ajusta el comienzo de las notas. Batería: detector
  propio de bombo, caja y platillos (36, 38 y 42).
- Medido con las librerías instaladas (piano, guitarra, bajo, chelo, flauta): entre 91 y 100 % de las
  notas con la sensibilidad del medio. En un bajo y una voz reales, 98 % coincide con el detector de tono
  del motor donde los dos oyen nota. Tres minutos de audio: unos 3 segundos.
- Límites: no pasa los deslizamientos de tono; con una mezcla completa conviene separar en pistas antes.
- Insertar una pista en el medio (también al separar y al pasar MIDI a audio) ya no desvía las salidas y
  los envíos de las de abajo. Ctrl+A vuelve a elegir todas las notas en el piano roll.
- Núcleo: `nucleo::a_midi`.

### Avance: clic derecho y Supr en el piano roll (30-12-2026)

- **Supr** (y Retroceso) en el piano roll borra las notas elegidas; antes el atajo general se adelantaba
  y borraba la región entera. Sin notas elegidas no borra nada y lo dice. Lo mismo con Ctrl+X, Ctrl+C,
  Ctrl+V y Ctrl+D. Al hacer clic en el arreglo, esas teclas vuelven a ser para sus regiones.
- **Clic derecho en una nota:** borrar, cortar, copiar, duplicar, partir ahí, silenciar, y submenús de
  altura, fuerza, largo, probabilidad, tiempo y elegir. Vale para todas las elegidas.
- **Clic derecho en un lugar vacío:** crear una nota, pegar ahí, llevar el cursor, elegir todas, bucle.
- La cuchilla corta donde se hace clic si la rejilla cae fuera de la nota.

### Avance: maximizada, los gráficos y el selector van fluidos (30-12-2026)

- **Causa:** cada vista era una sola imagen del tamaño de la ventana, dibujada con un núcleo. Con
  cualquier cambio (el recuadro de elegir, mover una región, desplazar, zoom) se rehacía entera y se
  copiaba entera a la tarjeta de video. Mientras suena no se notaba: ahí solo cambian franjas.
- **Lienzo propio** (`lienzo.h`, `lienzo.cpp`), base de arreglo, piano roll, mixer y editores:
  - la vista anota qué hay que dibujar; se reparte en cuadritos de 256 px;
  - solo se rehacen los cuadritos cuyo contenido cambió, entre varios núcleos, y solo esos van a la
    tarjeta de video;
  - las ondas van por tramos (`Pintor::franja`), para que cada cuadrito dibuje lo suyo.
- **Medido** a 3440×1440 con la GTX 1060, copia de «Contigo Soñé» (antes → ahora):
  - recuadro de elegir: 15 → 59 cuadros por segundo (68 → 10 ms cada uno);
  - desplazar: 13 → 51–56 (62 → 18 ms); con zoom, hasta 59; mover una región: 55–60;
  - reproducir, con el piano roll a la vista: 9 → 5 ms cada uno.
- La imagen es la misma: a escala 100 %, igual a la de antes en las seis pestañas probadas.
- `QUANTUM_MEDIR=1` escribe también cómo va la ventana cada segundo (`CUADROS …`) y los dibujos de
  más de 3 ms (`LIENZO …`). Guion: `maximizar` y `reproducir`.

### Avance: Frankensnare y las librerías SFZ grandes suenan como deben (30-12-2026)

- El lector de SFZ ahora entiende los **controles** (`set_cc`, `locc`/`hicc`, `…_oncc`, curvas propias), los niveles `<master>`, los **turnos** (`seq_length`/`seq_position`), `pitch_keytrack`, `amplitude`, `delay`, `width`, `ampeg_hold`/`ampeg_sustain` y los filtros fijos. Los controles arrancan en la posición que fija la librería.
- Antes Frankensnare cargaba sus 12.338 regiones (1,3 GB) y cada tecla sonaba con ocho muestras equivocadas mezcladas. Ahora carga las 288 de la caja elegida (0,25 GB) y suena de Do#2 a Mi2.
- También cambian Big Little Bass, Cello, Ergo, Ixox Flute y Osiris Piano: ya no suenan todas las grabaciones de una nota a la vez, así que quedan **más suaves** (Big Little Bass saturaba: pico 2,9 → 0,5).
- Una muestra que falta o está dañada ya no impide abrir el resto de la librería. Al poner una librería de pocas teclas se avisa cuáles son.

### Avance: la ventana de las librerías muestra sus controles y las teclas que suenan (30-12-2026)

- **Teclas**: el teclado de la ventana del instrumento se ilumina con lo que se toca (teclado MIDI, mouse o regiones). Fuera del rango se ve en naranja oscuro: llega la nota pero ahí no hay sonido.
- **Instrumento**: una lista con los instrumentos que trae la librería (en Frankensnare, 30 cajas y los extras).
- **Controles**: los que nombra la librería (`label_ccN`) y tienen efecto: listas para elegir, botones de encendido y perillas. El sonido se rearma en otro hilo, reutilizando las muestras ya leídas (6 a 170 ms).
- Todo se guarda en la canción (`libreria:id|p=archivo|100=5|v=0.8`), también el volumen de la librería, y se puede deshacer.
- Frankensnare y The Hat With The Phat aclaran en el catálogo que no son baterías completas.

### Avance: baterías completas (Muldjord Kit y parecidas) (31-12-2026)

- **Muldjord Kit** no cargaba: sus archivos traen varios `#include` y `#define` por renglón y solo se leía el primero. Ahora suena entera (bombos, caja, 4 toms, hi-hat, platillos), también al reabrir la canción.
- Una librería con el kit completo en «Stereo» y cada micrófono aparte abre el kit completo (Muldjord Kit, DRS Kit, Naked Drums); antes abría un solo micrófono.
- Las teclas sin nombre toman el de su grupo («Snare», «Tom1»), y las líneas de adorno ya no cuentan como nombres.
- El lector entiende además `note_polyphony`, `off_time` y `*silence` (las teclas que apagan un platillo). Las capas de un mismo golpe ya no se cortan entre ellas. En Osiris Piano, repetir una tecla ya no acumula golpes.
- `probar_sfz` toca las 128 teclas a tres fuerzas y muestra nombre, nivel y duración.
- TR-808, Stargate Sample Pack y The Libre Sample Pack no traen `.sfz`: ver el avance siguiente.

### Avance: los paquetes de sonidos sueltos se arman solos (31-12-2026)

- **TR-808**, **Stargate Sample Pack** y **The Libre Sample Pack** no traen `.sfz` y daban error al instalarse. Ahora QUANTUM reparte sus sonidos en las teclas al instalarlos (`crates/nucleo/src/sonidos_sueltos.rs`).
- Primero va una **batería completa** con las teclas habituales (36 bombo, 38 caja, 42/46 hi-hat…), con piezas del mismo juego siempre que se puede; el hi-hat cerrado apaga al abierto.
- Después, **un instrumento por carpeta** con un sonido por tecla desde Do2 (hasta 64; las carpetas grandes se dividen). Las capas de fuerza y repeticiones de un golpe (`_v2_rr1`) van en una tecla. Los loops y sonidos largos paran al soltar.
- El lector de SFZ respeta los nombres de archivo con dos espacios seguidos.
- TR-808 probada con sus sonidos reales: en sus nombres «10» es el 100 % de la perilla (se ordena y se muestra así, «BD 50/100») y la batería usa el ajuste del medio. Los platillos y la percusión quedan de 4 a 10 dB detrás del bombo y la caja.
- Stargate y The Libre Sample Pack se probaron con los nombres y carpetas reales y tonos adentro; falta escucharlos.
