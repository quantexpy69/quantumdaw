# Migración de la interfaz a Qt 6 + QML + Rust

Decidido el 11-12-2026. La interfaz de QUANTUM deja GTK 4 y se hace de nuevo en **Qt 6 con
QML**, unida a Rust con **cxx-qt**. Es un **reemplazo directo**: no se mantienen dos interfaces
y GTK no se sigue arreglando. Mientras dure la migración, el DAW puede quedar incompleto.

**Regla:** no se pierde ninguna función. La lista de abajo sale del código GTK actual
(`crates/interfaz-gtk`, ~24.800 líneas en 34 archivos). Cada punto se tacha recién cuando
funciona en Qt.

## Qué no cambia

- `engine` (motor de audio, VST3, afinación), `nucleo` (canción, pistas, efectos, ajustes),
  `project` (archivos `.qtm`) quedan igual. La interfaz nueva los usa como hoy los usa GTK.
- El hilo de audio no se toca: la interfaz sigue leyendo los atómicos del motor.
- El diseño: transporte arriba, inspector a la izquierda, biblioteca a la derecha, dispositivos
  abajo, acento naranja `#F0862D` sobre grises oscuros, botones de arriba cuadrados y los de las
  pistas redondos. Todo original (sin código, íconos ni textos de otros programas).

## Cómo se arma

- **Crate nuevo** `crates/interfaz-qt` (binario `quantum`), con `cxx-qt`, `cxx-qt-lib` y
  `cxx-qt-build`. Qt 6 se enlaza de forma dinámica (LGPL).
- **QML para la estructura**: ventana, barras, paneles, pestañas, menús, diálogos, listas.
  Un tema único en `qml/Tema.qml` (colores, tipografía Rubik, radios).
- **Rust para el estado**: objetos de cxx-qt que QML ve con propiedades y señales:
  `Motor` (transporte, tempo, compás, metrónomo, posición, vúmetros), `Cancion` (pistas como
  modelo de lista, regiones, marcadores, grupos), `Seleccion`, `Biblioteca`, `Ajustes`.
- **Vistas dibujadas a mano** (arreglo, mixer, piano roll, patrón, editor de audio, Matizar,
  Sync, perillas): ítems de Qt Quick que pintan desde Rust. Las ondas y lo que no cambia en cada
  cuadro van a texturas que se arman una vez; en cada cuadro solo se mueve el cursor. Así la
  placa de video hace el trabajo y no la CPU, que era el problema de GTK maximizado.
- **Refresco**: un temporizador atado al cuadro de la pantalla lee el motor (posición, niveles) y
  avisa a QML solo lo que cambió.

## Etapas

Cada etapa termina con la app compilando, una captura y su entrada en «Avance» del roadmap.

| Etapa | Qué entra | Desde (GTK) |
|---|---|---|
| Q0 | Crate, ventana, tema, barra superior con transporte, tempo, compás, metrónomo y vúmetro funcionando con el motor; abrir y guardar canción; página de inicio | `main.rs`, `inicio.rs`, `medir.rs`, `suave.rs` |
| Q1 | Arreglo: regla, cabeceras con botones redondos, carriles, regiones con ondas y MIDI, cursor fluido, herramientas, rejilla, fundidos y estirar, tomas, marcadores con color, grupos con carpeta, alto de pistas, menú de región | `arreglo.rs`, `region_ui.rs`, `onda.rs`, `botones.rs`, `iconos_pista.rs`, `menu.rs`, `color_ui.rs` |
| Q2 | Inspector con perillas, mixer, vista master | `inspector.rs`, `mixer.rs`, `master.rs`, `perilla.rs` |
| Q3 | Panel de abajo: dispositivos (rack), efectos MIDI, piano roll, patrón, editor de audio, teclado | `rack.rs`, `efectos_ui.rs`, `editores.rs`, `midi_fx_ui.rs`, `pianoroll.rs`, `patron.rs`, `editor_audio.rs`, `teclado.rs` |
| Q4 | Matizar, Sync, Separar (IA) | `afinacion_ui.rs`, `sync_ui.rs`, `separar_ui.rs` |
| Q5 | Biblioteca (y en ventana aparte), agregar pistas, exportar, preferencias, presets de pista, plugins en línea, commit y bounce, diálogos | `biblioteca.rs`, `agregar_pistas.rs`, `exportar.rs`, `preferencias.rs`, `presets_pista_ui.rs`, `en_linea.rs`, `commit_ui.rs`, `dialogo.rs` |
| Q6 | Revisión completa contra esta lista, atajos de teclado, se borra `crates/interfaz-gtk` | — |

## Lista de funciones (se tachan al pasar)

- [ ] Menús completos con atajos
- [x] Transporte: reproducir, parar, grabar, bucle, punch, cuenta previa, ir al inicio / al final
- [x] Tempo con clic, ±1/±10, Tap y arrastre; compás; metrónomo con puntos de tiempo
- [x] Barra de herramientas movible (sobre el arreglo o columna izquierda)
- [ ] Biblioteca a la derecha o en ventana aparte
- [x] Arreglo completo (ver Q1; las pistas de video, sin probar con un video real)
- [x] Inspector compacto con perillas de volumen y paneo (falta: velocidad y cuantizar de instrumentos, MIDI Learn, sección de la región)
- [x] Mixer y master (EBU R128, true peak) (la cadena del Master va con los dispositivos, en Q3)
- [x] Dispositivos de la pista (instrumento primero, nombres verticales, ventanas de VST3) (Q3a)
- [x] Piano roll, patrón, editor de audio, teclado virtual que suena, efectos MIDI
- [ ] Matizar (escucha en vivo, notas, formantes, dibujo, tiempos)
- [ ] Sync de voces, Separar en pistas
- [ ] Exportar mezcla y stems; commit y bounce
- [ ] Preferencias, presets de pista, plugins en línea, escaneo de VST3 al iniciar
- [ ] Variables de prueba (`QUANTUM_MEDIR`, `QUANTUM_CAPTURA`, `QUANTUM_PISTA`, …)
