# Spec 002: herramientas MIDI de QUANTUM

- **Estado**: P1 completo (14-12-2026). Lo hecho está marcado ✅ en cada tabla; lo que sigue es P2 (§4).
- **Interfaz**: Qt 6 + QML + Rust (`crates/interfaz-qt`), motor en `crates/engine`, lógica en `crates/nucleo`.
- **Regla principal**: **todo propio y dentro de QUANTUM.** Cada herramienta se escribe desde cero en Rust, con nombres, íconos, dibujos y textos propios. No se usan plugins, bibliotecas MIDI ni servicios de terceros para estas funciones. Lo que ofrecen los DAW y los plugins MIDI del mercado sirve solo como lista de qué funciones existen y cómo se trabaja con ellas. No se copia código, nombres de productos, presets ni gráficos. Las dependencias que ya usa el proyecto para hablar con el sistema (`midir` para los puertos MIDI) siguen igual.

## 1. Para qué

Una pista MIDI no necesita muestras ni un instrumento para ser útil. El MIDI se graba, se edita, se transforma, se genera y se manda a donde se quiera:

- a un instrumento de QUANTUM;
- a otra pista;
- a un aparato externo;
- a un archivo.

Hoy QUANTUM ya tiene:

- un **piano roll** con notas, velocidades, cuantizar, copiar y transponer;
- un **patrón de pasos**;
- **3 efectos MIDI**: arpegiador, acordes y velocidad;
- **conversiones**: audio → MIDI (melodía, ritmo y acordes) y MIDI → audio;
- **archivos MIDI**: leer y escribir;
- la **pista de acordes** con su asistente;
- **MIDI Learn** y varios teclados, cada uno con su pista;
- la **curva de fuerza** del teclado.

Falta llegar a lo que trae un DAW completo más los plugins MIDI más usados: más edición y transformaciones, generadores, efectos MIDI en tiempo real, carriles de controles, salida MIDI, sincronía y otros editores, como la lista de eventos, la partitura y la batería.

## 2. Qué ya hay y qué falta

Estados: ✅ hecho · 🟡 en parte · ⬜ falta. Los nombres en **negrita** son los de QUANTUM.

### 2.1 Pistas MIDI y ruteo

| Función | Estado | Qué hace / qué falta |
|---|---|---|
| Pista MIDI sin instrumento | ✅ | **Pista MIDI**: solo notas, sin muestras ni sintetizador. Se agrega desde «Agregar pistas» o el clic derecho. Se guarda como `instrument: "ninguno"`, y el chip de la cabecera y el mixer dicen «Solo MIDI». Se le puede poner el Sintetizador u otro instrumento cuando se quiera, y a una pista de instrumento se le puede quitar («Quitar el instrumento (solo MIDI)»). |
| Entrada por teclado | ✅ | Todos los teclados o uno, por pista (`midi_puerto`). |
| Filtro de canal de entrada | ✅ | Inspector → MIDI → «Canal de entrada»: un canal (1–16) o todos (`Node::canal_entrada`). |
| **MIDI a otra pista** | ✅ | Inspector → MIDI → «Tocar en»: el instrumento de destino toca las regiones de la pista MIDI y escucha el teclado cuando ella escucha. Varias pistas pueden tocar el mismo instrumento. Hoy el transponer y la velocidad que se usan son los de la pista de destino. |
| **Salida MIDI externa** | ✅ | Inspector → MIDI → «Salida MIDI», «Canal de salida» y «Corrimiento ms». Cada mensaje sale a la hora exacta en que suena su muestra en la salida de audio (ya compensa la latencia; medido: pasos de 136,4 ms salen a 137/273/409 ms), con un hilo por puerto. Al parar se sueltan todas las notas. QUANTUM no escucha sus propios puertos (evita que lo que manda vuelva a entrar). |
| **Multitímbrico** | ⬜ | Un instrumento con 16 canales: cada pista MIDI elige su canal de destino. |
| Monitoreo de entrada | 🟡 | Hoy es automático en la pista elegida. Falta el modo «siempre / con armado / nunca», como en audio. |
| Congelar / aplanar | 🟡 | «Convertir MIDI a audio» ya existe. Falta congelar sin borrar el MIDI y volver atrás. |

### 2.2 Grabación

| Función | Estado | Qué hace / qué falta |
|---|---|---|
| Grabar MIDI en pistas armadas | ✅ | Con cuenta previa y punch. |
| Grabar encima (sobregrabar) | ✅ | Una pasada sin punch suma las notas (y ahora los controles) a la región donde empezó. |
| Tomas en bucle | ✅ | Configuración → Audio y MIDI → «Grabar con bucle»: una toma por vuelta o todas las vueltas juntas en una región. |
| **Capturar** (lo que se tocó sin grabar) | ✅ | Transporte → «Capturar MIDI» (Ctrl+Mayús+C): lo último tocado (hasta un silencio de 8 s) con sus controles. Si sonaba la canción, va donde sonó; si no, desde el compás del cursor y con el tempo detectado (`grabacion::tempo_de`). En una canción vacía toma ese tempo; si no, lo avisa (medido: notas cada 0,6 s → 100,0 bpm). |
| **Entrada por pasos** | ✅ | Piano roll → «Por pasos»: cada tecla escribe una nota del largo de la rejilla y avanza; lo que llega en menos de 80 ms va junto (acorde). |
| Cuantizar al grabar | ⬜ | Opcional, con fuerza en %. |
| Reemplazar solo lo tocado | ⬜ | Borra las notas viejas solo en el rango de teclas que se tocó. |

### 2.3 Edición en el piano roll

| Función | Estado | Qué hace / qué falta |
|---|---|---|
| Dibujar, mover, alargar, borrar y elegir | ✅ | Doble clic, arrastre y rectángulo de selección. |
| Carril de velocidades | ✅ | Arrastrar y dibujar. |
| Cuantizar (inicios y finales) | ✅ | Q y Mayús+Q. |
| Herramientas: lápiz, goma, cuchilla, pegamento, silenciar nota | 🟡 | Hoy funcionan en el arreglo. Faltan en el piano roll: cortar una nota en dos, pegar dos notas seguidas y silenciar sin borrar. |
| **Carriles de controles** | ✅ | Piano roll → «Carril»: pitch bend, CC 1/7/10/11/64/71/74, aftertouch, cambio de programa y «Otro CC…» con cualquier número. Arrastrar dibuja escalones, Mayús+arrastrar una línea, Ctrl+Mayús+arrastrar una curva y Alt+arrastrar borra. Se guardan en la región y se graban del teclado. El sintetizador y el sampler responden a pitch bend, modulación, volumen, expresión y sustain. El aftertouch por nota va con MPE (P3). |
| **Notas fantasma** | ⬜ | Las notas de otras pistas en gris, de fondo, para escribir contra ellas. |
| **Escala** | ✅ | Piano roll → «Escala»: 13 escalas propias (`nucleo::escalas`), guardadas con la canción. Resalta la escala y la tónica; «Plegar ▾» muestra todas las filas, las de la escala o solo las que tienen notas; «De los acordes» la saca de la pista de acordes. |
| Acordes en el piano roll | ⬜ | Poner un acorde entero con un clic, del tipo elegido o el de la pista de acordes. |
| Nombres de batería | 🟡 | El patrón ya los muestra. Falta que el piano roll ponga el nombre de la pieza en cada fila cuando el instrumento es una batería. |
| Varias regiones a la vez | ⬜ | Editar las notas de varias regiones o pistas juntas, cada una con su color. |
| Elegir por criterio | ⬜ | Todas las Do, las de velocidad menor a 40, las de los tiempos débiles, una de cada N… |
| MPE | ⬜ | Tono, presión y timbre por nota, con curvas dibujables en cada nota. |

### 2.4 Transformaciones (sobre las notas elegidas o la región)

| Función | Estado | Nombre en QUANTUM |
|---|---|---|
| Cuantizar con fuerza, ventana y swing | ✅ | Transformar → «Cuantizar…»: fuerza, ventana, swing (50–75 %) y finales; también «Cuantizar al 50 %» y «Swing» directos. |
| Groove: aplicar la sensación de otra región o de un groove propio | ✅ | Transformar → «Groove…»: 4 grooves propios (swing de corcheas y de semicorcheas, atrás, adelante), el sacado de una región MIDI o el sacado de una región de audio (sus golpes y su fuerza), con cantidad. |
| Humanizar | ✅ | Transformar → «Humanizar» (±12 ms, ±6 % de largo, ±8 de velocidad). |
| Legato y largo fijo | ✅ | Transformar → «Legato» y «Largo de la rejilla». |
| Transponer cromático y por la escala | ✅ | Flechas (semitonos), Transformar → octavas, grados de la escala y «Llevar a la escala». |
| Invertir, retrógrado, espejo | ✅ | Transformar → «Al revés» y «Espejo». |
| Estirar y comprimir el tiempo | 🟡 | Transformar → «Estirar al doble» y «Comprimir a la mitad». Falta un factor libre. |
| Estrum y flam | ⬜ | **Rasgueo**: corre las notas de un acorde, hacia arriba o abajo, en ms o en figura. |
| Arpegiar en la región | ⬜ | **Arpegiar**: escribe el arpegio en notas, el mismo motor que el efecto en vivo. |
| Armonizar | ⬜ | **Armonizar**: suma terceras, quintas, octavas o voces de la escala. |
| Acordes a voces | ⬜ | **Voces**: reparte un acorde en el registro con el menor movimiento entre acordes. |
| Quitar repetidas y solapadas | ✅ | Transformar → «Limpiar». |
| Velocidades: escala, curva, rampa, azar, compresión | 🟡 | `nucleo::velocidad` ya tiene ajustes. Falta un menú con todas. |
| Dividir y unir notas | ⬜ | En partes iguales (redobles) o unir las ligadas. |
| Consolidar regiones | ⬜ | Juntar varias regiones MIDI en una. |

### 2.5 Generadores (escriben MIDI nuevo)

| Función | Estado | Nombre en QUANTUM |
|---|---|---|
| Patrón de pasos | ✅ | **Patrón** (batería y notas). |
| Ritmos euclídeos | ✅ | Piano roll → «Generar…»: golpes, pasos, rotación, nota y acento; un paso por división de la rejilla (`nucleo::generar`). |
| Progresiones de acordes | ✅ | «Generar…» → Progresión: 8 progresiones en la tonalidad de la escala (mayor o relativa menor), con ritmo, y también en la pista de acordes. |
| Bajo desde los acordes | ✅ | «Generar…» → Bajo: raíz, raíz y quinta, octavas o caminando (con nota de paso al próximo acorde). |
| Melodía por escala | ⬜ | **Melodía**: notas de la escala con reglas (saltos, contorno, repetición, motivo y variación) y semilla para repetir el resultado. |
| Variaciones de un patrón | ✅ | Transformar → **Variar…**: % de tonos (por grados de la escala), tiempos (un paso de la rejilla), fuerzas y notas quitadas, con semilla; «Otra» deshace y prueba otra (`nucleo::generar::variar`). |
| Rellenos de batería | ✅ | «Generar…» → **Relleno de batería**: último tiempo, dos tiempos o el compás; redoble de caja, tambores bajando, caja y tambores o tresillos, creciendo, con bombo y platillo al empezar. |
| Generador con probabilidad por paso | ✅ | Patrón: la fila de abajo muestra **Fuerza**, **Probabilidad** o **Condición** de cada paso (siempre, solo la 1.ª vuelta, menos la 1.ª, la k.ª de cada 2, 3 o 4). La condición es de la nota (`Note::cond`, se guarda) y vale también fuera del patrón; la repetición son los redobles (clic derecho). |

### 2.6 Efectos MIDI en tiempo real (antes del instrumento)

| Función | Estado | Nombre en QUANTUM |
|---|---|---|
| Arpegiador | ✅ | Falta: groove y que el patrón se reinicie por compás. |
| Acordes | ✅ | — |
| Velocidad | ✅ | — |
| Escala | ✅ | **Escala**: lleva cada nota a la escala; la de la canción (`midi_fx::poner_escala_cancion`) o una propia. |
| Tono | ✅ | **Tono**: semitonos, grados de la escala y octavas. |
| Azar | ✅ | **Azar**: probabilidad, opciones, intervalo y hacia dónde. |
| Largo | ✅ | **Largo**: fijo (una figura) o hasta la siguiente (legato). |
| Eco de notas | ✅ | **Eco MIDI**: figura, repeticiones, caída de fuerza, tono por repetición y largo. |
| Repetidor de notas | ✅ | **Redoble**: repite lo apretado en la figura, con gate y acento. |
| Rasgueo en vivo | ✅ | **Rasgueo**: ms entre cuerdas, dirección (también alterna) y fuerza por cuerda. |
| Puerta por pasos | ⬜ | **Puerta**: deja pasar las notas solo en los pasos encendidos. |
| LFO y envolvente a CC | ✅ | **Modulador**: forma (seno, triángulo, sierra, cuadrada, azar o **envolvente** con ataque, caída, sostén y soltar que arranca con cada nota), ciclo, profundidad, centro y destino (CC 1, 11, 74, 7, pitch bend o **un parámetro de un efecto de la pista**, elegidos por nombre). |
| Divisor por tecla o velocidad | ✅ | **Divisor**: separa por tecla o por fuerza; deja pasar abajo, arriba o las dos, cada zona con su tono. Para tocar dos pistas con un teclado partido: un Divisor en cada una (una deja pasar abajo, la otra arriba). |
| Mono / legato / portamento | ✅ | **Mono**: la última, la más alta o la más baja; volver a la anterior al soltar; legato (la nueva antes de soltar la vieja); portamento como CC 5 y CC 65 para los instrumentos que lo usan. |
| Mapa de notas | ✅ | **Mapa**: cuatro pares «de → a» con nombres de la batería General MIDI; las demás pasan o se quitan. |
| Filtro de eventos | ✅ | **Filtro MIDI**: notas, CC, pitch bend, presión y programa pasan o se quitan; un canal; rango de notas y fuerza mínima. |
| Pedal | ✅ | **Pedal**: sostener y sostenuto propios; el CC 64 del teclado puede manejarlo el efecto (para instrumentos que no lo entienden). |

### 2.7 Otros editores

| Editor | Estado | Qué hace |
|---|---|---|
| **Lista de eventos** | ⬜ | Tabla con cada evento (hora, tipo, canal, valor) para editar a mano. |
| **Batería** | 🟡 | El patrón ya lo cubre en parte. Falta un editor de rejilla para regiones largas, con nombres por fila y notas sin largo. |
| **Partitura** | ⬜ | Ver y editar en pentagrama, e imprimir o exportar a PDF (hay un comienzo en `project::partitura`). |
| **Acordes y letra** | 🟡 | La pista de acordes ya existe. Falta: letra por sílaba sobre las notas. |

### 2.8 Teclados, controladores y sincronía

| Función | Estado | Qué hace / qué falta |
|---|---|---|
| Teclados USB en caliente | ✅ | Configuración → Audio y MIDI. |
| Curva de fuerza | ✅ | Normal, más sensible, muy sensible y fija. |
| MIDI Learn | ✅ | CC a parámetros de la app. |
| Teclado de la computadora como teclado MIDI | 🟡 | Hay un teclado en pantalla. Falta tocar con las letras (A, S, D…), con octava y fuerza. |
| Controlador de pads | ⬜ | Pads con su nota y color, con nombres de la batería de la pista. |
| **Reloj MIDI** de entrada y salida | 🟡 | Salida hecha: Configuración → Audio y MIDI → Salidas → «Reloj» por puerto (24 pulsos por negra, posición, inicio, continuar y parada, a tiempo con el audio; medido: 90 pulsos en 2 s a 110 bpm). Falta seguir un reloj de entrada (P3). |
| **Código de tiempo (MTC)** | ⬜ | Para video y otros programas. |
| SysEx | ⬜ | Mandar y guardar mensajes de sistema (volcados de sonidos de aparatos). |
| Plantillas de controladores | ⬜ | Mapas guardados por modelo de controlador, hechos por QUANTUM o por el usuario. |

### 2.9 Archivos y conversiones

| Función | Estado | Qué hace / qué falta |
|---|---|---|
| Leer y escribir archivos MIDI | ✅ | `nucleo::midi_archivo`. |
| Exportar una región o pista como .mid | 🟡 | Revisar que se pueda desde el clic derecho de la región. |
| Arrastrar un .mid desde el navegador | 🟡 | Confirmar que crea regiones en pistas MIDI. |
| Audio → MIDI | ✅ | Melodía, ritmo y acordes (`engine::a_midi`). |
| MIDI → audio | ✅ | Con o sin efectos. |
| Audio → acordes en la pista de acordes | ⬜ | Detectar la armonía de una región de audio. |

## 3. Requisitos

1. **Propio**: ninguna función de este spec depende de un plugin, biblioteca o servicio de terceros.
2. **Tiempo real**: los efectos MIDI corren en el hilo de audio sin pedir memoria (búferes fijos, como `NotasPendientes`). Las transformaciones corren fuera del hilo de audio.
3. **Deshacer**: cada transformación y cada generador es un paso de deshacer.
4. **Sin pérdida**: guardar y abrir conserva las notas, los controles, los canales, los efectos MIDI y los ruteos.
5. **Todo con teclado y mouse**: cada transformación está en el menú de la región, en el del piano roll y en atajos.
6. **Pruebas**: cada efecto y transformación tiene una prueba de unidad en el motor o en el núcleo, y una prueba con `QUANTUM_GUION` cuando toca la interfaz.

## 4. Orden de construcción

- **P1, base** (hecho el 14-12-2026):
  - MIDI a otra pista;
  - salida MIDI externa;
  - filtro de canal;
  - grabar encima y capturar;
  - entrada por pasos;
  - carriles de controles;
  - escala (resaltar y plegar);
  - transformaciones básicas: cuantizar…, humanizar, largo, transponer por escala y limpiar.
- **P2, creatividad** (hecho el 14-12-2026, ver §7.4):
  - efectos MIDI Escala, Tono, Azar, Largo, Eco, Redoble, Rasgueo y Modulador;
  - generadores Euclídeo, Bajo y progresiones;
  - groove;
  - notas fantasma.
- **P3, completo:**
  - lista de eventos, partitura y editor de batería;
  - reloj MIDI y MTC;
  - multitímbrico;
  - MPE;
  - SysEx;
  - plantillas de controladores;
  - melodía por escala y variaciones.

## 5. Preguntas abiertas

1. ~~¿«MIDI a otra pista» va también al revés?~~ Se hizo con la propuesta: se elige en la pista MIDI y el instrumento suma todo lo que le llega.
2. ¿La partitura va en P3 o antes?
3. ¿Qué controladores tienen plantilla primero? (Propuesta: el Roland A-49 que ya está conectado.)

## 6. Decisiones

- 14-12-2026: las pistas MIDI no necesitan instrumento ni muestras; se pueden editar y transformar igual. Hecho como **Pista MIDI** («Solo MIDI»).
- 14-12-2026: todas las herramientas MIDI se hacen dentro de QUANTUM, sin nada de terceros.

## 7. Revisión del 14-12-2026: qué falta para que sea la más completa y fácil de usar

Revisión del piano roll y de las pistas MIDI después de P1, pensada en cómo se usa con el mouse.

### 7.1 Ya arreglado en esta revisión: elegir varias notas con el mouse

- **Rectángulo**: arrastrar en un lugar vacío elige con un rectángulo. Antes hacía falta Ctrl.
  Con Mayús o Ctrl se suma a lo elegido, en vez de reemplazarlo.
- **Mayús+clic** en una nota suma o quita, igual que Ctrl+clic.
- **Teclado de la izquierda**: clic en una tecla hace sonar la nota y elige todas las notas de esa
  altura; arrastrando por el teclado se elige un rango de alturas, y con Mayús se suma.
- Probado con guion: rectángulo, Mayús+tecla y «una octava arriba» cambian solo las elegidas.

### 7.2 Para que sea más fácil de usar (hecho el 14-12-2026)

| Qué | Estado | Cómo quedó |
|---|---|---|
| **Herramientas del piano roll**: puntero, lápiz y goma | ✅ | Tres botones con ícono (lápiz dibujado a mano) y las teclas 1, 2 y 3 cuando el piano roll tiene el foco (si no, siguen siendo las del arreglo). Lápiz: clic crea una nota pegada a la rejilla, del largo de la última, y arrastrar la alarga. Goma: clic o arrastrar borra lo que toca |
| **Cabecera más simple** | ✅ | Una sola fila: herramientas · rejilla · «Escala ▾» (tónica, tipo, de los acordes y qué filas se ven, en un solo panel) · carril · Transformar ▾ (con Cuantizar) · Por pasos · Seguir · Ver todo · ? |
| **Barra de la nota elegida** | ✅ | Abajo: pista y cuántas notas hay elegidas; «Nota» (la más grave, corre todas), «Fuerza» y «Largo» (de redonda a tresillos), editables. Sin nada elegido muestra cómo se usa la herramienta |
| **Copiar arrastrando** | ✅ | Alt+arrastrar copia lo elegido (si no se mueve, no queda duplicado) |
| **Seguir el cursor y ver las notas** | ✅ | «Seguir» (encendido de entrada) pasa de página al sonar; por pasos, la vista sigue al cursor y a la última nota escrita |
| **Ajustar el zoom a la región** | ✅ | «Ver todo» y doble clic en la regla |
| **Ayuda** | ✅ | Botón «?» con cómo elegir, crear, borrar, mover, copiar, cuantizar, la vista, el carril y el teclado MIDI, más ayuda en cada botón |

### 7.3 Para que sea más completa (funciones)

| Qué | Estado | Cómo quedó |
|---|---|---|
| Silenciar notas sin borrarlas | ✅ | Tecla 0, «Silenciar» en la barra o Transformar: la nota queda gris y no suena (`Note::silenciada`) |
| Probabilidad por nota y azar de fuerza | ✅ | «Prob. %» y «± fuerza» en la barra, y el carril «Probabilidad». El motor sortea en cada pasada (sube al arrancar y en cada vuelta del bucle), así que exportar da lo mismo que se oyó (`Note::prob`, `Note::azar`, `PropMidi::ronda`) |
| Dibujar en la escala | ✅ | Con una escala elegida, las notas nuevas (lápiz o doble clic) caen en la escala |
| Elegir por criterio y dar vuelta la selección | ✅ | «Elegir ▾»: todas, ninguna, dar vuelta, misma altura, mismo largo, en los tiempos, en los contratiempos, suaves, fuertes, una de cada dos, silenciadas |
| Notas fantasma de otras pistas | ✅ | Vista ▾ → «Notas de las otras pistas», en gris de fondo |
| Bucle de la región | ✅ | Ícono de bucle en la cabecera: repite la región (otra vez: apaga) |
| Largo de nota nueva = el de la última | ✅ | Lápiz y doble clic |
| Cortar y unir notas | ✅ | Cuchilla (4), Transformar → «Unir notas seguidas» y «Partir en la rejilla» |
| La región crece al dibujar afuera | ✅ | Hasta el compás siguiente (antes, esas notas no sonaban) |
| Varias regiones a la vez en el piano roll | ✅ | Las regiones MIDI elegidas en el arreglo se ven juntas, cada una con el color de su pista; un clic en una de sus notas pasa a editar esa región sin mover la vista. Las transformaciones son sobre la región activa |
| Efectos MIDI en vivo, generadores y groove (§2.5 y §2.6) | ✅ | 13 efectos nuevos (16 en total), generadores, variar, relleno y groove (ver §2.5 y §2.6) |
| Lista de eventos, partitura y editor de batería (§2.7) | ⬜ | P3 |
| Reloj MIDI de entrada, MTC, MPE, SysEx y plantillas | ⬜ | P3 |

### 7.4 Orden propuesto

1. ~~Facilidad de uso (§7.2)~~: hecho el 14-12-2026.
2. ~~Notas silenciadas, probabilidad, dibujo en la escala, selección por criterio y bucle de la
   región (§7.3)~~: hecho el 14-12-2026.
3. ~~El resto de P2~~: hecho el 14-12-2026, salvo lo marcado 🟡 (modulador a parámetros, groove desde audio) y lo que sigue ⬜ en §2.5 y §2.6 (variaciones, rellenos, probabilidad por paso en el patrón, divisor, mono, mapa, filtro, pedal), que pasan a la siguiente ronda.
4. ~~Lo que quedó de P2~~: hecho el 14-12-2026: Divisor, Mono, Mapa, Filtro MIDI y Pedal; Modulador con envolvente y hacia un parámetro de un efecto; Variar…; Relleno de batería; probabilidad y condición por paso en el Patrón; groove sacado de un audio. Quedan en §2.5 y §2.6 solo la **Melodía por escala** y la **Puerta por pasos** (P3).
