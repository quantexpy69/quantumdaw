# Interfaz nueva de QUANTUM DAW — objetivo y plan

Este documento describe la interfaz a la que vamos a llevar QUANTUM DAW (Rust + egui). La referencia
es **cómo se usa** la versión de escritorio que ya probamos (organización de pantallas, flujos de
trabajo y funciones), no su código.

## Reglas para mantener el proyecto 100 % propio

- Todo el código se escribe nuevo, en Rust, dentro de este repositorio. No se traduce, copia ni
  adapta código de Nota/Quantum DAW Nota (C#, C++, XAML), ni sus nombres de clases o archivos.
- No se copian íconos, imágenes, textos de ayuda, traducciones ni documentación de Nota. Los íconos
  se dibujan o se toman de juegos con licencia compatible (p. ej. Lucide, ISC) y se anotan en
  `licencias.rs`.
- Se puede usar como referencia lo que ve cualquier usuario: la distribución de los paneles, qué
  hace cada herramienta y el flujo de trabajo. Los valores de color y medidas se eligen nuevos.
- Tipografía: se puede usar Geist (SIL OFL 1.1) incluyendo su licencia, o seguir con la actual.
- El proyecto conserva su licencia (BSL 1.1, ver `LICENSE`).

## Estructura de la ventana objetivo

```
┌───────────────────────────────────────────────────────────────────────────────┐
│ Barra superior: menú ☰ · vistas (Arreglo/Sesión/Modular) · transporte ·      │
│ tempo · compás · rejilla · posición · herramientas · CPU · master · ⋯        │
├───────────┬───────────────────────────────────────────────────────────────────┤
│ Biblioteca│ Vista principal (Arreglo / Sesión / Modular)                      │
│ (pestañas:│  ─ franja de vista general (miniatura del proyecto)               │
│ archivos, │  ─ carril de secciones (Intro, Estrofa, Coro…)                    │
│ instrum., │  ─ regla                                                          │
│ efectos,  │  ─ cabeceras de pista | carriles con clips                        │
│ plugins)  │  ─ filas fijas de retornos y master                               │
│           ├───────────────────────────────────────────────────────────────────┤
│           │ Panel inferior: Dispositivos / Clip (piano roll, audio) / Patrón  │
├───────────┴───────────────────────────────────────────────────────────────────┤
│ Barra de estado: mensajes · frecuencia y búfer · cortes de audio · versión   │
└───────────────────────────────────────────────────────────────────────────────┘
Mixer: acoplado bajo cualquier vista o en ventana propia.
```

## Comparación con lo que ya tiene QUANTUM DAW (0.62.5)

| Área | Objetivo | Estado en Rust |
|---|---|---|
| Temas | Estudio oscuro/claro y cálidos, acento elegible, colores de pista que se adaptan | 8 temas (Marino…), sin acento elegible |
| Barra superior | Transporte, vistas, rejilla, herramientas y medidores en una sola franja con menú ⋯ al angostar | Barra de título + transporte (`chrome.rs`) |
| Vista Arreglo | Vista general, secciones que mueven su contenido, cabeceras redimensionables que se adaptan al alto, retornos/master fijos | Línea de tiempo, pista de arreglo, comping, razor (`timeline.rs`) |
| Vista Sesión | Rejilla de clips × escenas con modos de lanzamiento y acciones de seguimiento | Escenario de clips (`escenario.rs`) básico |
| Vista Modular | Grafo de la cadena con modulación CV por cables | No existe |
| Panel inferior | Dispositivos en tarjetas + editor de clip, desacoplable | Piano roll y editor de audio en ventanas aparte |
| Mixer | Acoplado o flotante, envíos, grupos plegables | Completo (`mixer.rs`) |
| Biblioteca | Pestañas, etiquetas, vista previa | Archivos, efectos, instrumentos, LV2 (`library.rs`) |
| Paleta de comandos | Búsqueda difusa de comandos, pistas, dispositivos y presets; aplica donde se abrió | Comandos (`paleta.rs`) |
| Menús contextuales | Un solo sistema: encabezado con el objeto, orden fijo, borrar al final en rojo | Menús circulares y contextuales sueltos |
| Valores tecleados | Alt+clic en cualquier perilla/fader para escribir el valor | Parcial |
| Barra de estado | Frecuencia/búfer con menú, contador de cortes | No existe |
| Preferencias | Ventana con barra lateral por grupos y buscador | En la pantalla inicial (`preferencias.rs`) |

## Fases

1. **Base lista**: Rust instalado, la versión actual compila y abre.
2. **Marco general**: sistema de temas nuevo (tokens), barra superior única, barra de estado,
   distribución de paneles con bordes arrastrables.
3. **Vista Arreglo**: vista general, secciones, cabeceras adaptables, filas de retornos/master.
4. **Panel inferior**: tarjetas de dispositivos y editor de clip acoplado.
5. **Menús y valores**: menús contextuales unificados, valores tecleados, paleta ampliada.
6. **Vista Sesión** ampliada y **Vista Modular** nueva.
7. Preferencias en ventana propia y pulido.

Cada fase queda compilando, se prueba abriendo la app y se sube como versión.
