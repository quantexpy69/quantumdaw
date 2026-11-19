# QUANTUM GTK (en construcción)

La interfaz de QUANTUM en GTK 4. Plan completo: [`docs/roadmap-gtk.md`](../../docs/roadmap-gtk.md).

Estado: **etapa 0**. Abre la ventana principal con el tema de QUANTUM, la barra superior y la barra
de estado. Los botones todavía no hacen nada.

## Compilar y abrir (Linux)

1. Instalar GTK 4 para desarrollar (una sola vez):

   ```bash
   sudo apt install libgtk-4-dev
   ```

2. Compilar y abrir, desde la raíz de esta carpeta (`~/proyectos/quantumdaw-gtk`):

   ```bash
   cargo run --release -p interfaz-gtk
   ```

Esta carpeta es un *worktree* de git en la rama `interfaz-gtk`. La interfaz de Slint
(`quantum-daw`, carpeta `~/proyectos/quantumdaw`, rama `interfaz-nueva`) sigue siendo la que se usa
y se instala.

## Captura sin pantalla (para revisar el diseño)

```bash
gtk4-broadwayd :7 &
GDK_BACKEND=broadway BROADWAY_DISPLAY=:7 QUANTUM_CAPTURA=captura.png cargo run --release -p interfaz-gtk
```

La captura corre como una instancia aparte (no molesta a la ventana que tengas abierta).
