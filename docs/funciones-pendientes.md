# Interfaz nueva (Slint): funciones hechas y pendientes

Comparación entre lo que ya hace QUANTUM (la app actual en egui, `crates/app`), lo que se agregó en
el fork de escritorio (Quantum DAW 1.x) y la interfaz nueva en Slint (`crates/interfaz`). Las
funciones del fork sirven solo como lista de *qué* hacer: se implementan desde cero en Rust.

Leyenda: ✅ hecho · 🟡 parcial · ⬜ pendiente. La prioridad (P1 a P3) ordena el trabajo.

## Ya en la interfaz nueva

| Función | Estado |
|---|---|
| Transporte: reproducir/pausa, detener, inicio, final, loop, metrónomo | ✅ |
| Arreglo: regla de compases, cursor, loop, zoom, forma de onda real | ✅ |
| Herramientas fijas en la barra: puntero, cuchilla, goma, imán, rejilla (1 a 1/16) y zoom | ✅ |
| Metrónomo junto al compás, con las marcas de cada tiempo | ✅ |
| Regiones: elegir, mover con ajuste, dividir (cuchilla o Ctrl+E), duplicar, cortar, copiar, pegar en el cursor, borrar | ✅ |
| Cadena de efectos: copiar y pegar entre pistas y al master, vaciar; efectos sueltos: copiar, duplicar, mover | ✅ |
| Pistas: mute, solo, monitoreo de entrada (I), armar, color, eliminar; nuevas de audio, instrumento (QUANTUM Synth) o video (con su audio) | ✅ |
| Elegir varias pistas (Ctrl+clic, Mayús+clic, Ctrl+A) y cambiar su alto con Ctrl+rueda | ✅ |
| Altura de la onda (amplitud) con un deslizador vertical abajo a la derecha; onda real y más detallada con el zoom | ✅ |
| Cuchilla: corta donde está el mouse, sin fundidos; al juntar o solapar regiones, fundido cruzado | ✅ |
| Fundidos de entrada y salida, raya de ganancia y estirar el tiempo (sin cambiar el tono) en cada región | ✅ |
| Automatización de volumen y panorama a la vista (botón A), con puntos editables y guardada | ✅ |
| Rueda: Mayús acerca o aleja (hasta 3000 px/s), Ctrl+Mayús desplaza, Ctrl cambia el alto | ✅ |
| Grabar audio y MIDI en las pistas armadas (botón ● del transporte, Ctrl+R), con la latencia compensada | ✅ |
| Deshacer y rehacer (Ctrl+Z, Ctrl+Mayús+Z / Ctrl+Y), 100 pasos | ✅ |
| Tempo editable (arrastrar, rueda o doble clic en BPM) y métrica (2/4, 3/4, 4/4, 5/4, 6/8, 12/8) | ✅ |
| Exportar la mezcla a WAV, FLAC, MP3 u OGG, con aviso si satura | ✅ |
| Regiones MIDI en pistas de instrumento (doble clic o clic derecho), guardadas en el `.qtm` | ✅ |
| Piano roll: agregar, mover (en grupo), alargar y borrar notas, velocidad, escuchar teclas, ajuste a la rejilla | ✅ |
| Partitura de la región MIDI (pentagrama doble, Bravura) y escribir notas sobre el pentagrama | ✅ |
| Importar y exportar archivos MIDI (también desde la biblioteca) | ✅ |
| Librerías: catálogo propio de 51 instrumentos libres (SFZ), «Descargar todas» de a 3, instalación y uso en una pista | ✅ |
| Guardar, guardar como y abrir canciones `.qtm` (mismo formato que la app actual, sin perder lo que esta interfaz no edita) | ✅ |
| Pantalla de bienvenida: recientes (compartidos con la app actual), proyectos con los datos de cada canción, audio y motor, carpetas | ✅ |
| Versión de QUANTUM visible arriba | ✅ |
| Teclados MIDI: tocan las pistas de instrumento armadas | ✅ |
| Mixer: fader, panorama, medidores con pico, ranuras con los efectos reales, «+ Efecto» | ✅ |
| Dispositivos: 31 efectos del motor, perillas, encender/quitar, gráficas de EQ y compresor | ✅ |
| Inspector de la pista o del master | ✅ |
| Biblioteca de archivos, importar audio (diálogo del sistema) | ✅ |
| Abrir e importar proyectos anteriores (.qtm / .qproj de QUANTUM y del fork): uno o todos los de una carpeta, copiados a Proyectos sin tocar el original | ✅ |
| Instrumentos clásicos de los proyectos anteriores (guitarras, bajos, batería, cuerdas, piano): se descargan solos al abrir y suenan en el sampler | ✅ |
| Plugins VST3, VST2 y LV2 (efectos e instrumentos): búsqueda al iniciar, selector con buscador, guardar y reabrir con su estado; ventana propia en VST3 | ✅ |
| Ventanas propias de VST2 y LV2 (hoy: perillas en la tarjeta); Audio Units (solo Mac, falta probarlo en una Mac) | ⏳ |
| Panel lateral «Efectos»: buscador, descripción, vista previa de la tarjeta, clic derecho (pista, master, pista nueva) | ✅ |
| Perillas: arrastre vertical u horizontal y rueda (Mayús: fino) | ✅ |
| Onda en vivo mientras se graba | ✅ |
| Exportar para Reaper (.rpp) y Ardour 7–9 (sesión con pistas y regiones de audio) | ✅ |
| Exportar regiones MIDI a Ardour; importar proyectos de Reaper o Ardour | ⏳ |
| Afinación de voz nota por nota (pestaña «Afinación», clic derecho → «Afinar la voz…») | ✅ |
| Pantalla de carga con logo, onda y barra | ✅ |
| Registro de cierres (`registros/quantum-daw.log`), diálogos de archivo sin congelar la ventana | ✅ |
| Menús Archivo, Editar, Ver, Transporte y Ayuda; Acerca de con crédito de Slint | ✅ |
| Clic derecho en regiones, cabeceras, tiras del mixer y tarjetas de efecto | ✅ |
| Barra de estado con formato de audio y carga de DSP | ✅ |

## Pendiente, por prioridad

### P1 — para trabajar con la nueva interfaz a diario
| Función | Dónde está hoy | Estado |
|---|---|---|
| Tomas y comping al grabar encima; elegir las entradas de cada pista | motor + `app` | ⬜ |
| Grabar MIDI desde el teclado; instrumentos Keys, VST3/LV2 en pistas de instrumento | motor + `app/instruments.rs` | ⬜ |
| Piano roll en el panel inferior | `app/pianoroll.rs` | ⬜ |
| Recortar los bordes de las regiones arrastrándolos (y recuperar lo recortado) | `app/timeline.rs` | ✅ |
| Mapa de tempo (cambios a lo largo de la canción) y que las regiones MIDI sigan al tempo | motor `tempo.rs` | ⬜ |
| Exportar stems (una pista por archivo) | `app/exportar.rs` | ⬜ |
| Configuración de audio (dispositivo, frecuencia, búfer) | `app/preferencias.rs` | 🟡 se aplica reiniciando QUANTUM |
| Recordar el diseño: paneles, alto del mixer, logo de fondo | `config.json` | ⬜ |

### P2 — lo que agregó el fork y la app actual
| Función | Estado |
|---|---|
| Automatización de parámetros de efectos (necesita soporte en el motor) | ⬜ |
| Corte en golpes (transitorios), Quantum Transient, zoom hasta la muestra | ⬜ |
| Alto de pistas con Mayús + rueda y «alto ideal» | ⬜ |
| Rueda del ratón configurable | ⬜ |
| Teclado MIDI en pantalla que suena | ⬜ |
| Envíos, buses, grupos y ruteo | ⬜ |
| Visor de imagen de la pista de video | 🟡 la pista y su audio ya están |
| Escaneo de VST3 al iniciar y plugins en las ranuras | ✅ |
| Paleta de comandos (Ctrl+K) | ⬜ |
| Atajos de teclado configurables | ⬜ |

### P3 — herramientas creativas y extras
| Función | Estado |
|---|---|
| Pista de arreglo (secciones) y de acordes | ⬜ |
| Partitura completa (silencios, ligaduras, armaduras, imprimir/PDF, MusicXML) | 🟡 vista y escritura básicas |
| Generador de progresiones, herramientas MIDI | ⬜ |
| Escenario de clips (Clip Stage) | ⬜ |
| Mastering y loudness | ⬜ |
| Pantalla inicial, proyectos que agrupan canciones | ⬜ |
| Temas de color e idiomas | ⬜ |

## Cómo se avanza
Cada función se conecta a lo que ya hace el motor (`crates/engine`) y a los datos del proyecto
(`crates/project`); la interfaz en Slint solo muestra y edita. Cada paso se revisa con el modo
captura (`QUANTUM_CAPTURA=archivo.png`) antes de darlo por terminado.
