# Spec 001: dispositivos, plugins y librerías de QUANTUM

- **Estado**: en revisión; las decisiones del 14-12-2026 están en el §6
- **Interfaz**: Qt 6 + QML + Rust (`crates/interfaz-qt`), motor en `crates/engine`, lógica en `crates/nucleo`.
- **Referencia**: el modelo de trabajo de Ableton Live: su serie «How to» del blog, la guía de mezcla y las referencias de efectos, instrumentos y efectos MIDI del manual. **Solo se toma como referencia de qué funciones existen y cómo se trabaja con ellas.** Todo se implementa desde cero en Rust, con nombres, íconos, dibujos y textos propios. No se copia código, nombres de dispositivos, sonidos, presets ni gráficos de Ableton ni de otro producto.

## 1. Para qué

QUANTUM ya tiene:

- 32 efectos propios: EQ, dinámica, espacio, color, modulación, voz y utilidad;
- un sintetizador con modo caja de ritmos, un sampler SFZ y 3 efectos MIDI;
- plugins VST3, VST2 y LV2;
- librerías descargables;
- el patrón de pasos y las conversiones MIDI ↔ audio.

Lo que falta para trabajar como en un DAW moderno de producción:

1. **Instrumentos propios** que cubran lo básico sin plugins: sampler de una muestra, kit de pads, sintetizadores de otras familias y modelado físico.
2. **Efectos creativos** que hoy no hay: repetición de compases, granular, espectrales, vocoder, resonadores, amplificador y cabina, reverb por convolución.
3. **Racks**: agrupar dispositivos con macros, cadenas en paralelo y guardarlos como presets.
4. **Más efectos MIDI y generadores** de patrones.
5. **Librerías propias de QUANTUM** (kits, one-shots, loops, respuestas de sala, tablas de onda y presets) y un navegador que las encuentre rápido: etiquetas, favoritos, búsqueda por parecido.
6. **Flujos de producción** de la serie «How to»: remuestrear, glitch de batería, pads rítmicos, acordes que evolucionan, voces armonizadas, remix con stems.

## 2. Qué ya hay y qué falta

Leyenda: ✅ ya está · 🟡 parcial · ⬜ falta. La columna de la izquierda dice qué *función* cumple el dispositivo, no su nombre en la referencia.

### 2.1 Efectos de audio

| Función | En QUANTUM | Estado | Qué falta |
|---|---|---|---|
| EQ paramétrico de 8 bandas con gráfica | QUANTUM EQ Pro, Curves | ✅ | Modo M/S y L/R por banda |
| EQ de 3 bandas tipo mesa / DJ | QUANTUM EQ, Filtro DJ | ✅ | Cortes totales (kill) por banda |
| Compresor, limitador, puerta | Compressor, Opto, Limiter, Gate | ✅ | Sidechain externo desde otra pista en el compresor y la puerta |
| Compresor de bus («pegamento») | — | ⬜ | **Pegamento**: compresor de bus con ratios fijos, auto-release y mezcla en paralelo |
| Dinámica multibanda | Curves (por banda) | 🟡 | **Multibanda 3**: tres bandas con compresión arriba y abajo (expansión) |
| Batería al frente (cuerpo, golpe, graves) | Transitorios | 🟡 | **Bombo y Caja**: transitorios, drive, refuerzo de graves afinable y compresión |
| Saturación y distorsión | Drive, LoFi, TapePro | ✅ | Más curvas (válvula, diodo, plegado) y una etapa multibanda |
| Degradación digital | LoFi | ✅ | Erosión: ruido modulando un retardo corto |
| Amplificador y cabina de guitarra | — | ⬜ | **Ampli** (5 modelos propios) y **Caja** (cabinas por respuesta de impulso) |
| Pedales de guitarra | — | ⬜ | **Pedal**: overdrive, distorsión y fuzz con tono |
| Delay sincronizado y ping-pong | Delay, SpacePro | ✅ | Delay con filtros en el feedback y modulación (eco de cinta) |
| Tres delays filtrados | — | ⬜ | **Triple eco**: tres líneas (izquierda, centro, derecha) con su filtro |
| Delay granular | — | ⬜ | **Granos**: el sonido en granos, con retardo, tono y azar por grano |
| Repetición de compases (glitch) | — | ⬜ | **Repetidor**: captura un tramo y lo repite con probabilidad, rejilla, variación y tono que baja |
| Looper en vivo | — | ⬜ | **Bucle vivo**: graba, superpone, deshace capas y exporta el bucle a una región |
| Reverb algorítmica | Reverb, SpacePro | ✅ | Modo «congelar» |
| Reverb por convolución | — | ⬜ | **Sala real**: respuestas de impulso propias, mezcla con la algorítmica y carga de archivos IR |
| Chorus, flanger, phaser, auto-pan, auto-filtro, puerta rítmica | Chorus, Flanger, Phaser, AutoPan, AutoFiltro, PuertaRitmica | ✅ | Formas de LFO dibujables |
| Desplazador de tono / frecuencia | Desplazador | ✅ | Modo anillo |
| Afinación automática y formantes | Tune, VocalPro | ✅ | Armonías: hasta 3 voces según una escala o el acorde de la pista de acordes |
| Resonadores (cuerdas, placas, tubos) | — | ⬜ | **Cuerpo**: resonador físico afinado por MIDI (barra, cuerda, membrana, placa, tubo) |
| Resonador espectral / tiempo espectral | — | ⬜ | **Espectro**: congela, difumina y desplaza el espectro; resonancias afinadas por MIDI |
| Vocoder | — | ⬜ | **Vocoder**: portadora interna (ruido, sierra) o desde otra pista (sidechain) |
| Vinilo y cinta | TapeStop, TapePro | 🟡 | **Vinilo**: crujido, desgaste y fluctuación |
| Utilidad (ganancia, fase, ancho, mono) | Utilidad, Ancho | ✅ | — |
| Analizador de espectro | dentro de EQ Pro | 🟡 | **Analizador**: suelto, con promedio, pico y comparación entre pistas |
| Afinador | Afinador | ✅ | — |
| Mezcla final | MasterPro | ✅ | — |
| Hardware externo | — | ⬜ | **Externo**: manda a salidas de la interfaz y vuelve por entradas, con latencia medida |

### 2.2 Instrumentos

| Función | En QUANTUM | Estado | Qué falta |
|---|---|---|---|
| Sintetizador sustractivo | Sintetizador QUANTUM | ✅ | Unísono, 2 filtros, matriz de modulación de 4 ranuras, polifonía MPE |
| Caja de ritmos sintetizada | Sintetizador en modo batería | ✅ | Perillas por golpe: tono, caída y color |
| Sampler multimuestra (SFZ, Decent Sampler) | Sampler | ✅ | Editor de zonas en pantalla |
| **Sampler de una muestra** | — | ⬜ | **Muestra**: un archivo en el teclado; modos clásico, one-shot y **rebanadas** (por transitorios, por rejilla o a mano, una nota por rebanada); envolventes, filtro y estiramiento |
| **Kit de pads** | Kit SFZ del patrón | 🟡 | **Pads**: funciona como el kit de pads de Ableton Live (rack de batería); el detalle está en el §2.7 |
| Sintetizador de tablas de onda | — | ⬜ | **Ondas**: 2 osciladores de tabla de onda con posición modulable; tablas propias e importadas |
| Sintetizador FM | — | ⬜ | **FM4**: 4 operadores, 11 algoritmos propios, envolventes por operador |
| Sintetizador «macro» de dos motores | — | ⬜ | **Doble**: dos motores (virtual analógico, tabla de onda, ruido, cuerdas pulsadas) con 8 macros |
| Piano eléctrico modelado | — | ⬜ | **Eléctrico**: púa, barra de tono y amortiguación modeladas |
| Mallets y percusión física | — | ⬜ | **Choque**: excitador (mazo o ruido) y dos resonadores |
| Cuerdas modeladas | — | ⬜ | **Tensión**: excitador (arco, púa, martillo), cuerda, traste, caja |
| Instrumento externo | — | ⬜ | **MIDI externo**: manda MIDI a hardware o a un plugin multitímbrico y recibe su audio |
| Plugins VST3, VST2, LV2 | ✅ | ✅ | CLAP; plugins de Windows por yabridge con aviso de carga; escaneo en segundo plano con lista negra |

### 2.3 Efectos MIDI y generadores

| Función | En QUANTUM | Estado | Qué falta |
|---|---|---|---|
| Arpegiador | Arpegiador | ✅ | Groove y repetición por compás |
| Acordes | Acordes | ✅ | — |
| Velocidad | Velocidad | ✅ | — |
| Escala (forzar a una escala) | — | ⬜ | **Escala**: matriz de notas, escalas comunes y escala de la canción |
| Transponer por semitonos o grados | Transponer de la pista | 🟡 | **Tono** como efecto MIDI, por grados de la escala |
| Azar de notas | — | ⬜ | **Azar**: probabilidad, cantidad de opciones e intervalo |
| Largo de nota | Duración de la pista | 🟡 | **Largo**: fijo, en tiempo o desde el «note off» |
| Eco de notas | — | ⬜ | **Eco MIDI**: repeticiones con feedback, tono y caída de velocidad |
| Control de CC | — | ⬜ | **Controles**: 8 perillas que mandan CC a hardware o plugins |
| Generador de líneas (estilo acid) | — | ⬜ | **Línea**: secuenciador de 16 pasos con nota, acento, ligadura, octava y azar «sin fin» |
| Acordes que evolucionan | — | ⬜ | **Acordes vivos**: progresión con inversiones y voicings que cambian por compás |
| Generadores de patrones de batería | Patrón (pasos, llenar, azar, redobles) | 🟡 | Euclidiano por carril, probabilidad por paso, «fills» cada N compases, variaciones A/B/C/D |
| Transformaciones de patrones | — | ⬜ | Invertir, humanizar, estirar ×2 / ÷2, rotar en el piano roll |

### 2.4 Racks (grupos de dispositivos)

| Función | Estado | Qué hace |
|---|---|---|
| **Dónde se ve** | ⬜ | En «Dispositivos», como una tarjeta que se abre y muestra sus cadenas, y también en una **ventana flotante** (⧉) si se quiere: las macros arriba, la lista de cadenas a la izquierda y los dispositivos de la cadena elegida a la derecha |
| **Rack de efectos** | ⬜ | Varias cadenas en paralelo dentro de un dispositivo, con mezcla, mute y solo por cadena |
| **Rack de instrumentos** | ⬜ | Capas de instrumentos (tocan juntos) o zonas por tecla y velocidad |
| **8 macros** | ⬜ | Cada perilla mueve uno o varios parámetros de adentro, con rango; automatizable y mapeable a MIDI |
| **Variaciones** | ⬜ | Fotos de las macros que se recuperan con un clic o se cambian al azar |
| **Rack de bandas** | ⬜ | Separa graves, medios y agudos y pone una cadena en cada banda |
| **Guardar como preset** | ⬜ | El rack entero con sus muestras, en la biblioteca del usuario |

### 2.5 Librerías y navegador

| Función | Estado | Qué hace |
|---|---|---|
| Librerías descargables (pianos, kits, percusión, bajos) | ✅ | Ya hay paquetes libres que se instalan en la carpeta del usuario |
| **Biblioteca QUANTUM propia** | ⬜ | Primero **percusión, vientos y cuerdas** (el detalle está en el §2.8). Después: loops, salas (respuestas de impulso) y tablas de onda |
| **Presets por dispositivo** | ⬜ | Cada efecto e instrumento con presets de fábrica y del usuario (guardar, renombrar, borrar), en su menú y en el navegador |
| **Etiquetas y favoritos** | ⬜ | Etiquetas por tipo, género y carácter; favoritos con colores; colecciones |
| **Búsqueda por parecido** | ⬜ | «Sonidos parecidos a este» por huella espectral (brillo, ataque, tono, ruido) calculada en local |
| **Escucha en tempo y tono** | 🟡 | Hoy suena tal cual; falta escuchar loops al tempo de la canción y one-shots en su tono |
| **Arrastrar a donde sea** | 🟡 | Hoy al arreglo, al mixer y al patrón; falta a los pads, a «Muestra» y a una cadena de efectos |
| **Lugares del usuario** | ✅ | Carpetas propias en «Lugares» |

### 2.6 Flujos de producción (serie «How to» como referencia)

| Flujo | Estado | Qué hace falta en QUANTUM |
|---|---|---|
| Remuestrear (grabar lo que suena en una pista nueva) | ⬜ | Entrada «Remuestreo» en las pistas de audio (el master u otra pista como entrada) y «Congelar y aplanar» por pista |
| Glitch de batería | 🟡 | Repetidor y Granos (2.1) y tomas para elegir el mejor tramo (las tomas ya están) |
| Pads rítmicos con automatización | 🟡 | Curvas en la automatización (hoy son rectas) y formas de LFO dibujables |
| Acordes que evolucionan | ⬜ | Ondas (2.2) y Acordes vivos (2.3) |
| Baterías R&B / bus de batería | 🟡 | Pegamento y Bombo y Caja (2.1); buses y envíos ya están en el mixer |
| Bucles de guitarra y voz en vivo | ⬜ | Bucle vivo (2.1) y mapeo de teclas o MIDI a sus botones |
| Patrones de batería generados | 🟡 | Euclidiano, probabilidad y fills (2.3) y búsqueda por parecido (2.5) |
| «Ear candy» melódico | ⬜ | Espectro y LoFi |
| Patrones MIDI desde pocas notas | 🟡 | Escala, Azar, Eco MIDI y Arpegiador |
| Diseño de sonido por capas | ⬜ | Rack de instrumentos (2.4) y Doble (2.2) |
| Líneas de bajo acid sin fin | ⬜ | Línea (2.3) |
| Armonizar voces | 🟡 | Armonías en Tune (2.1) y Sala real |
| Remix con stems | 🟡 | Separar en stems (Q5, pendiente en Qt), Muestra con rebanadas y audio → MIDI (ya está) |

### 2.7 Kit de pads en detalle (como en Ableton Live)

**Decisión (14-12-2026)**: el kit de pads funciona como el rack de batería de Ableton Live y **reemplaza al kit SFZ del patrón**. La caja de ritmos sintetizada de QUANTUM pasa a ser el kit de pads de fábrica («Kit QUANTUM»). Las canciones con el kit SFZ de antes se convierten a pads al abrirlas.

**Los pads**
- Hay una rejilla de 4×4 a la vista sobre 128 notas. Al costado, un mapa chico de los 128 permite moverse de a 16. La primera vista empieza en la nota 36 (Do1), donde va el bombo.
- Cada pad muestra el nombre de su sonido, su color, **M** (mute), **S** (solo) y un punto que se ilumina cuando suena (desde el patrón, el piano roll, el teclado o un controlador MIDI).
- Un clic toca el pad y lo elige. Ctrl o Mayús elige varios, para cambiarlos juntos.

**Arrastrar**
- Un sonido del navegador sobre un pad vacío crea su cadena con «Muestra» en modo one-shot.
- Varios sonidos llenan pads seguidos.
- Un instrumento o plugin sobre un pad hace que ese pad lo use.
- Un efecto sobre un pad lo agrega a la cadena de ese pad.
- Un pad sobre otro los intercambia; con Ctrl, lo copia.
- Un pad hacia el arreglo pasa su patrón a una pista aparte.
- Con un pad elegido, el navegador ofrece «Reemplazar en el pad» para cambiar el sonido sin tocar sus efectos ni ajustes.

**Cada pad es una cadena**
- Lleva un instrumento (una muestra, el sintetizador, un plugin o un rack de capas) y sus efectos.
- En la lista de cadenas, cada pad tiene:
  - la nota que recibe y la nota que manda al instrumento (para afinar o cambiar de tecla);
  - el **grupo de corte** (1 a 16): el hi-hat cerrado corta al abierto;
  - volumen, paneo y envíos a los retornos internos.

**El rack**
- **Retornos internos**: hasta 6 cadenas de retorno dentro del kit (por ejemplo una reverb para la caja). Cada una sale al kit o a la pista.
- **Salidas aparte**: «Sacar a su pista» manda un pad a una pista del mixer, para mezclarlo y ponerle efectos ahí. Usa la multisalida que ya tiene el motor.
- **8 macros y variaciones**, como cualquier rack (§2.4).

**Con el resto de QUANTUM**
- **Patrón**: sus carriles son los pads que tienen sonido, en orden de nota y con su nombre. Tocar el nombre del carril toca el pad.
- **Piano roll**: las teclas muestran los nombres de los pads.
- **Rebanar a pads**: las rebanadas de «Muestra» (o de un loop del arreglo) van a pads seguidos, y se escribe el MIDI que vuelve a tocar el loop.

**Dónde se ve**
- En «Dispositivos»: arriba los pads y abajo la cadena del pad elegido.
- En una **ventana flotante** (⧉), igual que los racks.

**Se guarda**
- En la canción, con sus muestras copiadas (R9).
- Como preset de kit en la biblioteca (R7), para usarlo en otra canción.

**Motor**
- `KitPads` es un instrumento nuevo en `engine`, con hasta 128 cadenas.
- Cada cadena tiene voces one-shot (o su instrumento), sus `Fx`, ganancia, paneo, envíos y grupo de corte.
- Una cadena solo se procesa mientras tiene voces sonando o cola de efectos, para no gastar CPU en pads callados.
- El estado va a `TrackState` en un campo nuevo con `#[serde(default)]`, para que las canciones viejas sigan abriendo.

### 2.8 Biblioteca: primera tanda (percusión, vientos y cuerdas)

**Decisión (14-12-2026)**: la biblioteca empieza por **percusión, vientos y cuerdas**.

| Familia | Qué trae | Cómo se arma |
|---|---|---|
| **Percusión** | Kits de pads listos: Kit QUANTUM (sintetizado), acústico, electrónico, latino (congas, bongós, timbal, cencerro, güiro, maracas), orquestal (timbales, bombo de concierto, platillos, triángulo, glockenspiel) y mundo (cajón, djembé, tabla, darbuka). Además, one-shots sueltos | Los sintetizados se renderizan con la caja de ritmos de QUANTUM y con «Choque» (modelado de mazo y resonador). Los acústicos vienen de grabaciones con licencia libre (R8). Cada kit es un preset de pads |
| **Vientos** | Flauta, clarinete, oboe, fagot, trompeta, trombón, corno, tuba y saxo; notas sostenidas y cortas (staccato), con 2 o 3 capas de fuerza | Instrumentos multimuestra (Sampler SFZ) desde grabaciones con licencia libre. Más adelante, un modelo propio de soplo («Soplo»: tubo, boquilla, embocadura) para renderizar variantes |
| **Cuerdas** | Violín, viola, cello y contrabajo, solos y en sección; arco largo, staccato y pizzicato; trémolo en la sección | Multimuestra desde grabaciones con licencia libre. «Tensión» (modelado de cuerda) para renderizar pizzicatos y texturas propias |

**Reglas**
- **Licencias**: antes de incluir un paquete, se verifica su licencia en la fuente original. Solo entran dominio público, CC0 o licencias que permitan redistribuir y usar en obras comerciales. La licencia y el autor quedan al lado de cada paquete y en «Acerca de». Hay que **evaluar como candidata la VSCO 2 Community Edition** (orquesta: percusión, vientos y cuerdas), confirmando su licencia antes de usarla.
- **Formato**: cada instrumento es un SFZ (lo lee el Sampler que ya existe) con muestras FLAC normalizadas a −1 dBFS, nombres y etiquetas en español, rango tocable y articulaciones como keyswitches o como instrumentos aparte.
- **Navegador**: la categoría «Instrumentos» se divide en Percusión, Vientos y Cuerdas, con la ficha (dibujo, descripción y escucha). Se descargan desde «Librerías», como las de ahora, o vienen con la app los más chicos.
- **Aceptación**: cada familia con al menos 5 instrumentos o kits tocables desde el piano roll y el patrón, que suenen igual al exportar y tengan su licencia anotada.

## 3. Historias de usuario (prioridad)

- **P1. Sampler con rebanadas.** Arrastro un loop a una pista de instrumento y se abre «Muestra». Lo corto por transitorios y cada rebanada queda en una nota. Toco las rebanadas desde el patrón o el piano roll. *Aceptación*: un loop de 2 compases queda en 8 a 32 rebanadas, el patrón las toca en tempo, y al guardar y volver a abrir suena igual.
- **P1. Kit de pads (§2.7).** Creo un kit, arrastro sonidos del navegador a los pads (uno o varios de una vez) y cada pad tiene su volumen, tono, paneo, efectos y envíos a un retorno interno. El patrón muestra los pads como carriles.
  *Aceptación*:
  - 16 pads con muestras distintas;
  - un pad con un efecto propio y otro enviado a una reverb interna;
  - el hi-hat cerrado corta al abierto (grupo de corte);
  - un pad sacado a su propia pista del mixer;
  - el kit se ve en «Dispositivos» y en la ventana flotante;
  - se guarda como preset y abre en otra canción;
  - las canciones con el kit SFZ de antes abren convertidas a pads.
- **P1. Racks y macros.** Agrupo 3 efectos en un rack, asigno 2 parámetros a una macro y la automatizo. *Aceptación*: la macro mueve los dos parámetros en su rango, el rack se abre en «Dispositivos» y en la ventana flotante, se guarda en la canción y se puede guardar como preset.
- **P1. Presets.** Guardo y recupero presets de cualquier efecto o instrumento propio desde su ventana flotante y desde el navegador.
- **P2. Efectos creativos**: Repetidor, Granos, Sala real, Pegamento, Ampli y Caja, Vocoder. Cada uno con su gráfico en la ventana flotante, como EQ Pro.
- **P2. Efectos MIDI**: Escala, Azar, Eco MIDI, Largo y Línea.
- **P2. Biblioteca, primera tanda (§2.8)**: percusión (kits de pads), vientos y cuerdas, con licencias verificadas y etiquetas.
- **P2. Remuestrear y congelar.**
- **P3. Instrumentos**: Ondas, FM4, Doble, Eléctrico, Choque y Tensión.
- **P3. Búsqueda por parecido**, escucha en tempo y tono, y el resto de la biblioteca.
- **P3. Externo y MIDI externo**, y CLAP.

## 4. Requisitos

- **R1. Tiempo real.** Ningún dispositivo reserva memoria, bloquea ni hace E/S en el hilo de audio. Las muestras, IR y tablas se cargan en otro hilo y se cambian con `ArcSwap`.
- **R2. Igual que lo que ya hay.** Cada dispositivo nuevo:
  - es un `FxKind` (o un instrumento) con sus parámetros, normalizados 0..1, en `Fx::params`;
  - se guarda en el `.qtm` con `estado_fx` y `fx_de`;
  - aparece en el catálogo del navegador con categoría, descripción y dibujo;
  - se abre en la ventana flotante con todos sus parámetros;
  - es automatizable y se copia entre pistas en el mixer.
- **R3. Gráficos.** Los efectos con algo que mirar tienen su gráfico en `editor_fx`: curva, espectro, rejilla de repeticiones, granos, forma de LFO o rebanadas.
- **R4. Latencia.** Los que la agregan (lookahead, convolución, espectrales) la informan, y el motor la compensa en el grafo.
- **R5. Offline igual a tiempo real.** «MIDI a audio», congelar y exportar suenan igual que la reproducción. Hace falta una semilla fija para el azar y el mismo estado inicial.
- **R6. Racks.** Un rack es un `Fx` que adentro tiene cadenas de `Fx`. Las macros son parámetros del rack con una tabla (parámetro interno, mínimo, máximo) que se aplica antes de procesar. Sin recursión infinita: un rack dentro de otro está permitido hasta 3 niveles.
- **R7. Presets.**
  - Formato propio en JSON: dispositivo, versión, parámetros por nombre y muestras con ruta relativa.
  - Los de fábrica van con la app y los del usuario en `carpeta_config()/presets/<dispositivo>/`.
  - Los de plugins guardan su estado binario.
- **R8. Biblioteca.**
  - Solo sonidos generados por QUANTUM o con licencia libre que permita redistribuirlos, con su licencia al lado.
  - Cada archivo con etiquetas en un índice local (`biblioteca.json`) y su huella para la búsqueda por parecido.
- **R9. Muestras en la canción.** Lo que una canción usa de fuera (muestras de pads, de «Muestra», IR propias) se copia a `<canción>/Samples/`, como ya hace el kit del patrón, para que la canción se pueda mover entera.
- **R10. Original.** Nombres, íconos, dibujos, presets y textos propios. La referencia de Ableton (y de cualquier otro producto) solo dice qué función existe. No se usa su marca ni sus nombres de dispositivos en la interfaz.

## 5. Fuera de este spec

- Vista de sesión con clips en escenas: sería un spec aparte.
- Lenguaje de dispositivos programables (tipo Max): sería un spec aparte.
- Separación de stems: ya está en el plan de migración, en Q5.

## 6. Decisiones y preguntas abiertas

Decidido el 14-12-2026:

1. El kit de pads funciona como en Ableton Live y reemplaza al kit SFZ del patrón (§2.7).
2. Los racks (y el kit de pads) se ven en «Dispositivos» y también en una ventana flotante si se quiere.
3. La biblioteca empieza por percusión, vientos y cuerdas (§2.8).

Sigue abierto:

4. ¿CLAP entra en P2 o en P3?
5. ¿Qué paquete de vientos y cuerdas usar de base? Depende de la verificación de licencias (§2.8).

## 7. Orden propuesto

1. Presets (R7), porque todo lo demás los usa.
2. Muestra, con rebanadas.
3. Pads como en Ableton Live (§2.7), reemplazando el kit del patrón.
4. Racks y macros.
5. Efectos P2.
6. Efectos MIDI P2.
7. Biblioteca: percusión, vientos y cuerdas (§2.8).
8. Remuestrear y congelar.
9. Instrumentos P3.
10. Búsqueda por parecido.

Cada paso se anota en «Avance» de `docs/roadmap-gtk.md` con su captura.
