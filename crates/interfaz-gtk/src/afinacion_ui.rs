//! **Matizar** (pestaña del panel de abajo): el editor de voz de QUANTUM. La región de audio elegida
//! se analiza nota por nota (`engine::afinacion`); cada nota es una pieza con la forma de su volumen
//! sobre la rejilla de tonos, con la curva cantada y la curva que va a sonar.
//!
//! - **Herramientas** (teclas 1 a 8, botones con ícono): Tono y tiempo (arrastrar arriba o abajo:
//!   tono, libre para microediciones; con el imán o Mayús, de a semitono; de lado: correr; borde
//!   derecho: alargar), Deriva, Vibrato, Transición, Volumen y
//!   Formantes (arrastrar arriba o abajo sobre la nota cambia ese valor), Cortar (clic: corta la nota
//!   ahí; doble clic: la une con la siguiente) y Lápiz (dibuja la curva de tono a mano; Mayús borra).
//! - **Zoom:** Ctrl+rueda (tiempo, donde está el mouse), Alt+rueda (tonos), rueda (subir o bajar),
//!   Mayús+rueda (de lado), «Ver todo».
//! - **Deshacer** propio (Ctrl+Z / Ctrl+Mayús+Z con el editor enfocado).
//! - **Escucha en vivo:** al tomar una nota suena en bucle y, mientras se arrastra (tono, deriva,
//!   vibrato, transición, volumen o formantes), se oye cada cambio al instante: se vuelve a calcular
//!   solo ese tramo en un hilo propio, sin cortar el bucle.
//! - Aspecto claro, con las notas en color cálido y la forma de su volumen.
//! - «Corregir» lleva las notas a la escala o a los acordes de la canción con una fuerza;
//!   «Sibilantes» baja o sube las eses.
//! - **No destructivo:** lo editado se aplica solo a la región cuando se deja de editar (suena con el
//!   transporte del DAW); el original no se toca y Ctrl+Z en Matizar vuelve atrás. La versión
//!   editada se escribe en un WAV propio de la región, con las notas, el dibujo y las sibilancias al
//!   lado (`nucleo::afinacion_guardada`), para seguir editando desde el original otro día.
//! - **Clic en un lugar vacío:** lleva el cursor del DAW ahí; **arrastrar en vacío:** elige las notas
//!   del recuadro (Ctrl o Mayús suman).
use crate::App;
use engine::afinacion::{self as af, Analisis, NotaVoz, TiempoNota};
use gtk::prelude::*;
use gtk::{Box as Caja, Label, Orientation, cairo, gdk, glib};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
};

const TECLADO: f64 = 46.0;
const NOMBRES: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];

/// «La4», «Do#3»… de un tono MIDI.
fn nombre_nota(m: f32) -> String {
    let r = m.round() as i32;
    format!("{}{}", NOMBRES[r.rem_euclid(12) as usize], r.div_euclid(12) - 1)
}

/// Íconos de la barra de Matizar (dibujados, del mismo trazo todos).
#[derive(Clone, Copy)]
enum Icono {
    Herramienta(Herramienta),
    Iman,
    /// En el tiempo (o en los tonos), acercar (o alejar).
    Zoom(bool, bool),
    VerTodo,
    BorrarDibujo,
}

fn icono(i: Icono) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::new();
    a.set_content_width(26);
    a.set_content_height(26);
    a.set_draw_func(move |w, cr, _, _| {
        let c = w.color();
        cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, c.alpha() as f64);
        cr.set_line_width(1.8);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_join(cairo::LineJoin::Round);
        dibujar_icono(cr, i);
    });
    a
}

/// Trazo de cada ícono en una caja de 26 × 26.
fn dibujar_icono(cr: &cairo::Context, i: Icono) {
    use std::f64::consts::{PI, TAU};
    let onda = |cr: &cairo::Context, y: f64, amp: f64, ciclos: f64, x0: f64, x1: f64| {
        for k in 0..=40 {
            let f = k as f64 / 40.0;
            let (x, yy) = (x0 + f * (x1 - x0), y + amp * (f * ciclos * TAU).sin());
            if k == 0 { cr.move_to(x, yy) } else { cr.line_to(x, yy) }
        }
        let _ = cr.stroke();
    };
    let nota = |cr: &cairo::Context, x: f64, y: f64, w: f64| {
        cr.rectangle(x, y - 2.5, w, 5.0);
        let _ = cr.fill();
    };
    match i {
        // Flecha (tono y tiempo) con una nota.
        Icono::Herramienta(Herramienta::Tono) => {
            cr.move_to(6.0, 4.0);
            cr.line_to(6.0, 19.0);
            cr.line_to(10.0, 15.0);
            cr.line_to(13.0, 21.0);
            cr.line_to(15.5, 20.0);
            cr.line_to(12.5, 14.0);
            cr.line_to(18.0, 14.0);
            cr.close_path();
            let _ = cr.fill();
            nota(cr, 15.0, 6.0, 8.0);
        }
        // Deriva: una curva lenta y la recta a la que se lleva.
        Icono::Herramienta(Herramienta::Deriva) => {
            cr.move_to(3.0, 17.0);
            cr.curve_to(8.0, 8.0, 12.0, 20.0, 23.0, 9.0);
            let _ = cr.stroke();
            cr.set_dash(&[2.0, 2.0], 0.0);
            cr.move_to(3.0, 13.0);
            cr.line_to(23.0, 13.0);
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);
        }
        // Vibrato: onda rápida.
        Icono::Herramienta(Herramienta::Vibrato) => onda(cr, 13.0, 5.0, 3.0, 3.0, 23.0),
        // Transición: una nota que sube en rampa a la siguiente.
        Icono::Herramienta(Herramienta::Transicion) => {
            nota(cr, 3.0, 18.0, 7.0);
            nota(cr, 16.0, 8.0, 7.0);
            cr.move_to(10.0, 18.0);
            cr.curve_to(13.0, 18.0, 13.0, 8.0, 16.0, 8.0);
            let _ = cr.stroke();
        }
        // Volumen: altavoz con ondas.
        Icono::Herramienta(Herramienta::Volumen) => {
            cr.move_to(4.0, 10.0);
            cr.line_to(8.0, 10.0);
            cr.line_to(13.0, 5.5);
            cr.line_to(13.0, 20.5);
            cr.line_to(8.0, 16.0);
            cr.line_to(4.0, 16.0);
            cr.close_path();
            let _ = cr.fill();
            for r in [4.5, 8.0] {
                cr.new_sub_path();
                cr.arc(13.0, 13.0, r, -PI / 4.0, PI / 4.0);
                let _ = cr.stroke();
            }
        }
        // Formantes: dos lomas (las resonancias de la voz) con una flecha.
        Icono::Herramienta(Herramienta::Formantes) => {
            cr.move_to(2.0, 21.0);
            cr.curve_to(6.0, 21.0, 6.0, 7.0, 9.0, 7.0);
            cr.curve_to(12.0, 7.0, 11.0, 17.0, 14.0, 17.0);
            cr.curve_to(17.0, 17.0, 17.0, 10.0, 19.0, 10.0);
            cr.curve_to(21.0, 10.0, 22.0, 21.0, 24.0, 21.0);
            let _ = cr.stroke();
            cr.move_to(17.0, 3.0);
            cr.line_to(23.5, 3.0);
            cr.move_to(21.5, 1.0);
            cr.line_to(23.5, 3.0);
            cr.line_to(21.5, 5.0);
            let _ = cr.stroke();
        }
        // Cortar: una nota partida por una línea.
        Icono::Herramienta(Herramienta::Cortar) => {
            nota(cr, 3.0, 13.0, 8.0);
            nota(cr, 15.0, 13.0, 8.0);
            cr.move_to(13.0, 3.0);
            cr.line_to(13.0, 23.0);
            let _ = cr.stroke();
        }
        // Lápiz.
        Icono::Herramienta(Herramienta::Lapiz) => {
            cr.move_to(5.0, 21.0);
            cr.line_to(6.5, 15.5);
            cr.line_to(17.0, 5.0);
            cr.line_to(21.0, 9.0);
            cr.line_to(10.5, 19.5);
            cr.close_path();
            let _ = cr.stroke();
            cr.move_to(15.0, 7.0);
            cr.line_to(19.0, 11.0);
            let _ = cr.stroke();
        }
        // Imán.
        Icono::Iman => {
            cr.arc(13.0, 12.0, 7.0, PI, TAU);
            cr.move_to(6.0, 12.0);
            cr.line_to(6.0, 19.0);
            cr.move_to(20.0, 12.0);
            cr.line_to(20.0, 19.0);
            let _ = cr.stroke();
            cr.rectangle(4.5, 18.0, 3.0, 4.0);
            cr.rectangle(18.5, 18.0, 3.0, 4.0);
            let _ = cr.fill();
        }
        // Lupa con + o −; en los tonos, con una flecha hacia arriba.
        Icono::Zoom(tiempo, acercar) => {
            cr.arc(11.0, 11.0, 6.5, 0.0, TAU);
            cr.move_to(16.0, 16.0);
            cr.line_to(22.0, 22.0);
            cr.move_to(8.0, 11.0);
            cr.line_to(14.0, 11.0);
            if acercar {
                cr.move_to(11.0, 8.0);
                cr.line_to(11.0, 14.0);
            }
            let _ = cr.stroke();
            if !tiempo {
                cr.move_to(22.5, 2.5);
                cr.line_to(22.5, 9.5);
                cr.move_to(20.5, 4.5);
                cr.line_to(22.5, 2.5);
                cr.line_to(24.5, 4.5);
                let _ = cr.stroke();
            }
        }
        // Ver todo: cuatro esquinas alrededor de una nota.
        Icono::VerTodo => {
            for (x, y, dx, dy) in [(4.0, 4.0, 1.0, 1.0), (22.0, 4.0, -1.0, 1.0), (4.0, 22.0, 1.0, -1.0), (22.0, 22.0, -1.0, -1.0)] {
                cr.move_to(x + 6.0 * dx, y);
                cr.line_to(x, y);
                cr.line_to(x, y + 6.0 * dy);
            }
            let _ = cr.stroke();
            nota(cr, 9.0, 13.0, 8.0);
        }
        // Borrar el dibujo: una curva tachada.
        Icono::BorrarDibujo => {
            onda(cr, 13.0, 4.0, 1.5, 3.0, 23.0);
            cr.move_to(6.0, 21.0);
            cr.line_to(20.0, 5.0);
            let _ = cr.stroke();
        }
    }
}

/// Lo analizado de la región: su audio, el análisis y las notas (con lo que se les cambió).
struct Datos {
    region: (usize, usize),
    audio: Arc<Vec<[f32; 2]>>,
    analisis: Analisis,
    notas: Vec<NotaVoz>,
    /// Lo cambiado de cada nota en el tiempo (mismo orden que `notas`).
    tiempos: Vec<TiempoNota>,
    /// De qué archivo y tramo sale `audio` (el original, aunque la región ya esté afinada).
    original: (String, u64, u64),
    /// Curva de tono dibujada con el lápiz (una por tramo del análisis).
    dibujo: Vec<Option<f32>>,
    ajustes: af::Ajustes,
    /// Dónde empieza la región en la canción (para encontrarla y para el cursor).
    inicio_clip: u64,
    /// El WAV de la versión editada de esta región (se crea con la primera edición).
    matizado: Option<String>,
}

/// Escucha en vivo al arrastrar: el tramo de una nota (con un poco antes y después) y lo que se le
/// pide, para calcularlo en el hilo de la escucha.
struct TrabajoVivo {
    audio: Vec<[f32; 2]>,
    analisis: Analisis,
    destino: Vec<Option<f32>>,
    formantes: Vec<f32>,
    absoluto: Vec<f32>,
    ganancia: f32,
    /// Lo que suena de lo calculado (muestras, desde y hasta): la nota con un poco antes y después.
    recorte: (usize, usize),
}

/// Lo que se puede deshacer en Matizar.
#[derive(Clone)]
struct Paso {
    notas: Vec<NotaVoz>,
    tiempos: Vec<TiempoNota>,
    dibujo: Vec<Option<f32>>,
    ajustes: af::Ajustes,
}

/// Herramientas de Matizar (en el orden de sus teclas, 1 a 8).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Herramienta {
    Tono,
    Deriva,
    Vibrato,
    Transicion,
    Volumen,
    Formantes,
    Cortar,
    Lapiz,
}

const HERRAMIENTAS: [(Herramienta, &str, &str); 8] = [
    (Herramienta::Tono, "Tono", "Tono y tiempo (tecla 1)\n\nPara qué sirve: afinar una nota y ponerla a tiempo.\nCómo se usa: toma la nota y arrastra hacia arriba o abajo para subir o bajar el tono (se oye mientras la mueves); de lado la corre en el tiempo; desde su borde derecho la alarga o la acorta.\nSe mueve libre, de a centésimas; con el imán prendido (o con Mayús) salta de a semitono. Doble clic: vuelve a como se cantó."),
    (Herramienta::Deriva, "Deriva", "Deriva (tecla 2)\n\nPara qué sirve: corregir el tono que se va de a poco hacia arriba o hacia abajo dentro de una nota larga (una nota que se «cae» o se «sube»), sin tocar el vibrato.\nCómo se usa: arrastra la nota hacia arriba para enderezarla (100 % = recta), hacia abajo para dejarla como se cantó. Doble clic: 0 %."),
    (Herramienta::Vibrato, "Vibrato", "Vibrato (tecla 3)\n\nPara qué sirve: cambiar cuánto vibra la nota.\nCómo se usa: arrastra hacia arriba para más vibrato (hasta 200 %) y hacia abajo para menos (0 % = nota quieta). 100 % es como se cantó. Doble clic: 100 %."),
    (Herramienta::Transicion, "Transición", "Transición (tecla 4)\n\nPara qué sirve: cómo llega la voz a esta nota desde la anterior: de golpe o deslizándose (portamento).\nCómo se usa: arrastra hacia arriba para que el deslizamiento sea más largo (hasta toda la nota) y hacia abajo para que llegue directo. Doble clic: sin transición."),
    (Herramienta::Volumen, "Volumen", "Volumen (tecla 5)\n\nPara qué sirve: subir o bajar una nota o una sílaba que quedó fuerte o débil.\nCómo se usa: arrastra hacia arriba para más volumen y hacia abajo para menos (de −24 a +12 dB). Doble clic: 0 dB."),
    (Herramienta::Formantes, "Formantes", "Formantes (tecla 6)\n\nPara qué sirve: cambiar el color de la voz sin cambiar la nota: más arriba suena más chica o brillante, más abajo más grande u oscura. Sirve para que una nota muy subida no suene «a ardilla».\nCómo se usa: arrastra hacia arriba o abajo (de −12 a +12 semitonos). Doble clic: sin cambio."),
    (Herramienta::Cortar, "Cortar", "Cortar (tecla 7)\n\nPara qué sirve: separar una nota en dos (cuando dos sílabas quedaron juntas) o unir dos que quedaron separadas.\nCómo se usa: clic sobre la nota la corta ahí; clic sobre la línea entre dos notas pegadas las une."),
    (Herramienta::Lapiz, "Lápiz", "Lápiz (tecla 8)\n\nPara qué sirve: dibujar a mano la curva de tono exacta en un tramo (un adorno, un final, un deslizamiento) cuando las otras herramientas no alcanzan.\nCómo se usa: arrastra sobre la voz y la curva sigue al mouse; con Mayús borra lo dibujado. El botón «borrar el dibujo» lo quita todo."),
];

impl Herramienta {
    /// Valor de la nota que cambia esta herramienta, su rango y cuánto se mueve por píxel.
    fn valor(self, n: &NotaVoz) -> Option<(f32, f32, f32, f32)> {
        Some(match self {
            Herramienta::Deriva => (n.enderezar, 0.0, 1.0, 0.005),
            Herramienta::Vibrato => (n.vibrato, 0.0, 2.0, 0.01),
            Herramienta::Transicion => (n.transicion, 0.0, 1.0, 0.005),
            Herramienta::Volumen => (n.ganancia, -24.0, 12.0, 0.1),
            Herramienta::Formantes => (n.formante, -12.0, 12.0, 0.05),
            _ => return None,
        })
    }

    fn poner(self, n: &mut NotaVoz, v: f32) {
        match self {
            Herramienta::Deriva => n.enderezar = v,
            Herramienta::Vibrato => n.vibrato = v,
            Herramienta::Transicion => n.transicion = v,
            Herramienta::Volumen => n.ganancia = v,
            Herramienta::Formantes => n.formante = v,
            _ => {}
        }
    }

    fn texto(self, v: f32) -> String {
        match self {
            Herramienta::Deriva => format!("Deriva corregida {:.0} %", v * 100.0),
            Herramienta::Vibrato => format!("Vibrato {:.0} %", v * 100.0),
            Herramienta::Transicion => format!("Transición {:.0} %", v * 100.0),
            Herramienta::Volumen => format!("Volumen {v:+.1} dB"),
            Herramienta::Formantes => format!("Formantes {v:+.1} st"),
            _ => String::new(),
        }
    }
}

/// Qué hace el arrastre: todavía no se sabe (hasta que el mouse se mueva), tono, correr o alargar.
#[derive(Clone, Copy, PartialEq)]
enum Eje {
    Nada,
    Tono,
    Correr,
    Alargar,
}

pub struct Afinacion {
    pub raiz: Caja,
    area: gtk::DrawingArea,
    titulo: Label,
    datos: RefCell<Option<Datos>>,
    /// Notas elegidas.
    elegidas: RefCell<Vec<usize>>,
    /// Nota que se arrastra y cuánto se había movido al empezar.
    arrastre: Cell<Option<(usize, f32)>>,
    eje: Cell<Eje>,
    /// Cómo estaban los tiempos al empezar a arrastrar.
    tiempos0: RefCell<Vec<TiempoNota>>,
    escala: gtk::DropDown,
    tonica: gtk::DropDown,
    fuerza: gtk::SpinButton,
    /// Corregir a la escala (0) o a los acordes de la canción (1).
    objetivo: gtk::DropDown,
    analizando: Cell<Option<(usize, usize)>>,
    previa: Cell<Option<(usize, usize)>>,
    herramienta: Cell<Herramienta>,
    botones: Vec<gtk::ToggleButton>,
    sibilancias: gtk::SpinButton,
    /// Lo que se ve: segundos (desde, hasta) y tonos (abajo, arriba); `None` = todo.
    vista_t: Cell<Option<(f32, f32)>>,
    vista_m: Cell<Option<(f32, f32)>>,
    mouse_x: Cell<f64>,
    /// Al arrastrar con una herramienta de valor: el valor de cada nota elegida al empezar.
    valores0: RefCell<Vec<(usize, f32)>>,
    /// Lápiz: último tramo dibujado (para no dejar huecos al mover rápido) y si borra.
    lapiz: Cell<Option<(usize, f32, bool)>>,
    historia: RefCell<Vec<Paso>>,
    futuro: RefCell<Vec<Paso>>,
    /// La región con todo lo editado, calculada en otro hilo cuando se deja de editar (para que una
    /// nota suene al tocarla y «Escuchar» arranque al instante): huella de lo editado y el audio.
    render: RefCell<Option<(u64, Arc<Vec<[f32; 2]>>)>>,
    /// Huella que se está calculando y desde cuándo está quieta la última que se vio.
    calculando: Cell<Option<u64>>,
    quieta: Cell<(u64, Option<std::time::Instant>)>,
    /// Lo que suena al tocar una nota: desde qué segundo de la región (para el cursor).
    oyendo: Cell<Option<f32>>,
    /// Escucha en vivo: el hilo que calcula (pedidos y respuestas) y la nota que suena al arrastrar.
    vivo: RefCell<Option<(mpsc::Sender<TrabajoVivo>, Rc<mpsc::Receiver<Vec<[f32; 2]>>>)>>,
    vivo_nota: Cell<Option<usize>>,
    /// Mover el tono de a semitono (imán); si no, libre (para microediciones). Mayús invierte.
    iman: gtk::ToggleButton,
    /// Recuadro de selección (al arrastrar en un lugar vacío): desde y hasta, en la pantalla.
    marco: Cell<Option<(f64, f64, f64, f64)>>,
    /// Cursores (del DAW y de la escucha) como franjas que se corren.
    cursor_daw: gtk::DrawingArea,
    cursor_oir: gtk::DrawingArea,
    /// Notas elegidas al empezar el recuadro (con Ctrl o Mayús se suman).
    elegidas0: RefCell<Vec<usize>>,
    e: Rc<App>,
}

impl Afinacion {
    pub fn nueva(e: &Rc<App>) -> Rc<Self> {
        let raiz = Caja::new(Orientation::Vertical, 4);
        let titulo = Label::new(Some("MATIZAR · elige una región de audio con voz."));
        titulo.add_css_class("rack-titulo");
        titulo.set_xalign(0.0);
        titulo.set_margin_start(10);
        raiz.append(&titulo);
        // Herramientas (una a la vez) y la vista.
        let barra = Caja::new(Orientation::Horizontal, 6);
        barra.set_margin_start(8);
        barra.set_margin_end(8);
        barra.add_css_class("matizar-herramientas");
        let mut botones: Vec<gtk::ToggleButton> = vec![];
        for (herr, _, ayuda) in HERRAMIENTAS.iter() {
            let b = gtk::ToggleButton::new();
            b.set_child(Some(&icono(Icono::Herramienta(*herr))));
            b.add_css_class("matizar-herr");
            b.set_tooltip_text(Some(ayuda));
            if let Some(primero) = botones.first() {
                b.set_group(Some(primero));
            }
            barra.append(&b);
            botones.push(b);
        }
        botones[0].set_active(true);
        let separador = gtk::Separator::new(Orientation::Vertical);
        separador.set_margin_start(10);
        separador.set_margin_end(10);
        barra.append(&separador);
        let mut zooms = vec![];
        for (ic, ayuda) in [(Icono::Zoom(true, true), "Acercar en el tiempo\n\nMuestra menos segundos y más detalle, para trabajar sílaba por sílaba. También con Ctrl+rueda del mouse, donde está el puntero."), (Icono::Zoom(true, false), "Alejar en el tiempo\n\nMuestra más segundos de la voz. También con Ctrl+rueda del mouse."), (Icono::Zoom(false, true), "Agrandar los tonos\n\nCada semitono ocupa más alto: se ven mejor las curvas y se afina con más precisión. También con Alt+rueda."), (Icono::Zoom(false, false), "Achicar los tonos\n\nEntran más notas a la vista (voces con saltos grandes). También con Alt+rueda. La rueda sola sube o baja la vista.")] {
            let b = gtk::Button::new();
            b.set_child(Some(&icono(ic)));
            b.add_css_class("matizar-herr");
            b.set_tooltip_text(Some(ayuda));
            barra.append(&b);
            zooms.push(b);
        }
        let iman = gtk::ToggleButton::new();
        iman.set_child(Some(&icono(Icono::Iman)));
        iman.add_css_class("matizar-herr");
        iman.set_tooltip_text(Some("Imán a semitonos\n\nPrendido: al arrastrar una nota, su tono salta de semitono en semitono (afinar rápido a notas exactas).\nApagado: se mueve libre, de a centésimas (microediciones).\nMayús al arrastrar hace lo contrario de lo que esté elegido."));
        barra.append(&iman);
        let ver_todo = gtk::Button::new();
        ver_todo.set_child(Some(&icono(Icono::VerTodo)));
        ver_todo.add_css_class("matizar-herr");
        ver_todo.set_tooltip_text(Some("Ver todo\n\nVuelve a mostrar la región entera, con todas sus notas, después de haber hecho zoom."));
        barra.append(&ver_todo);
        let borrar_dibujo = gtk::Button::new();
        borrar_dibujo.set_child(Some(&icono(Icono::BorrarDibujo)));
        borrar_dibujo.add_css_class("matizar-herr");
        borrar_dibujo.set_tooltip_text(Some("Borrar el dibujo\n\nQuita toda la curva dibujada con el lápiz en esta región (las notas vuelven a mandar). Se puede deshacer con Ctrl+Z."));
        barra.append(&borrar_dibujo);
        raiz.append(&barra);
        let controles = gtk::FlowBox::new();
        controles.set_selection_mode(gtk::SelectionMode::None);
        controles.set_max_children_per_line(12);
        controles.set_column_spacing(4);
        controles.set_margin_start(6);
        let grupo = |t: &str, w: &gtk::Widget| {
            let g = Caja::new(Orientation::Horizontal, 4);
            let l = Label::new(Some(t));
            l.add_css_class("info");
            g.append(&l);
            g.append(w);
            controles.insert(&g, -1);
        };
        let escala = gtk::DropDown::from_strings(&af::ESCALAS.iter().map(|x| x.0).collect::<Vec<_>>());
        escala.set_tooltip_text(Some("Escala\n\nLas notas permitidas al corregir (con la tónica de al lado). Cromática: todas las notas (cada una va al semitono más cercano). Las notas de la escala se ven más claras en la rejilla."));
        grupo("Escala", escala.upcast_ref());
        let tonica = gtk::DropDown::from_strings(&NOMBRES);
        tonica.set_tooltip_text(Some("Tónica\n\nLa nota principal de la escala (la «casa» de la canción). Con «Tonalidad de la canción» se elige sola desde los acordes."));
        grupo("Tónica", tonica.upcast_ref());
        let de_la_cancion = gtk::Button::with_label("Tonalidad de la canción");
        de_la_cancion.add_css_class("chico");
        de_la_cancion.set_tooltip_text(Some("Tonalidad de la canción\n\nMira los acordes del carril de acordes y elige sola la escala y la tónica que mejor les corresponden (por ejemplo «La menor»). Después «Corregir» lleva las notas a esa escala."));
        controles.insert(&de_la_cancion, -1);
        let objetivo = gtk::DropDown::from_strings(&["Escala", "Acordes de la canción"]);
        objetivo.set_tooltip_text(Some("Corregir a\n\nEscala: «Corregir» lleva cada nota a la nota más cercana de la escala elegida.\nAcordes de la canción: cada nota va a la nota más cercana del acorde que suena en ese momento en el carril de acordes (donde no hay acorde, a la escala). Sirve para coros y armonías."));
        grupo("Corregir a", objetivo.upcast_ref());
        let fuerza = gtk::SpinButton::with_range(0.0, 100.0, 10.0);
        fuerza.set_tooltip_text(Some("Fuerza %\n\nCuánto acerca «Corregir» cada nota a la nota correcta: 100 % la deja justo en la nota; 50 % la deja a mitad de camino (más natural, conserva algo de la interpretación)."));
        fuerza.set_value(100.0);
        fuerza.set_width_chars(3);
        grupo("Fuerza %", fuerza.upcast_ref());
        let corregir = gtk::Button::with_label("Corregir");
        corregir.set_tooltip_text(Some("Corregir\n\nAfina de una vez todas las notas: las lleva a la escala o a los acordes de la canción (según «Corregir a») con la fuerza elegida. Se puede deshacer con Ctrl+Z."));
        corregir.add_css_class("chico");
        controles.insert(&corregir, -1);
        let enderezar = gtk::SpinButton::with_range(0.0, 100.0, 10.0);
        enderezar.set_width_chars(3);
        enderezar.set_tooltip_text(Some("Enderezar %\n\nLo mismo que la herramienta Deriva pero con un número: endereza el tono que se va de a poco en las notas elegidas (o en todas si no hay ninguna elegida). 0 % = como se cantó, 100 % = recta."));
        grupo("Enderezar %", enderezar.upcast_ref());
        let vibrato = gtk::SpinButton::with_range(0.0, 200.0, 10.0);
        vibrato.set_value(100.0);
        vibrato.set_width_chars(3);
        vibrato.set_tooltip_text(Some("Vibrato %\n\nCuánto vibrato tienen las notas elegidas (o todas): 100 % como se cantó, 0 % sin vibrato, 200 % el doble."));
        grupo("Vibrato %", vibrato.upcast_ref());
        let volumen = gtk::SpinButton::with_range(-24.0, 12.0, 1.0);
        volumen.set_digits(1);
        volumen.set_value(0.0);
        volumen.set_width_chars(4);
        volumen.set_tooltip_text(Some("Volumen dB\n\nSube o baja el volumen de las notas elegidas (o de todas), en decibeles: −6 dB es la mitad de fuerte, +6 el doble."));
        grupo("Volumen dB", volumen.upcast_ref());
        let formantes = gtk::SpinButton::with_range(-12.0, 12.0, 0.5);
        formantes.set_digits(1);
        formantes.set_value(0.0);
        formantes.set_width_chars(4);
        formantes.set_tooltip_text(Some("Formantes\n\nCambia el color de la voz de las notas elegidas (o de todas) sin cambiar la nota, en semitonos: más arriba, voz más chica o brillante; más abajo, más grande u oscura."));
        grupo("Formantes", formantes.upcast_ref());
        let sibilancias = gtk::SpinButton::with_range(-24.0, 6.0, 1.0);
        sibilancias.set_digits(0);
        sibilancias.set_value(0.0);
        sibilancias.set_width_chars(3);
        sibilancias.set_tooltip_text(Some("Sibilantes dB\n\nBaja (o sube) solo las «s», «f» y «ch» de toda la región, que suelen sonar fuerte y molestar; el resto de la voz no cambia. Por ejemplo −6 las suaviza bastante."));
        grupo("Sibilantes dB", sibilancias.upcast_ref());
        let restablecer = gtk::Button::with_label("Restablecer");
        restablecer.set_tooltip_text(Some("Restablecer\n\nVuelve toda la región a como se cantó: quita todos los cambios de tono, tiempo, volumen, formantes, el dibujo y las sibilantes. Se puede deshacer con Ctrl+Z."));
        restablecer.add_css_class("chico");
        controles.insert(&restablecer, -1);
        raiz.append(&controles);
        let area = gtk::DrawingArea::new();
        area.set_vexpand(true);
        area.set_hexpand(true);
        area.set_focusable(true);
        // Los cursores son franjas angostas encima del editor que se corren (no se vuelve a pintar
        // todo el editor en cada cuadro: maximizado en una pantalla ancha, eso trababa todo).
        let capas = gtk::Overlay::new();
        capas.set_child(Some(&area));
        let cursor = |r: f64, g: f64, b: f64| {
            let c = gtk::DrawingArea::new();
            c.set_content_width(2);
            c.set_halign(gtk::Align::Start);
            c.set_valign(gtk::Align::Fill);
            c.set_can_target(false);
            c.set_visible(false);
            c.set_draw_func(move |_, cr, w, h| {
                cr.set_source_rgb(r, g, b);
                cr.rectangle(0.0, 0.0, w as f64, h as f64);
                let _ = cr.fill();
            });
            capas.add_overlay(&c);
            c
        };
        let cursor_daw = cursor(0.12, 0.13, 0.15);
        let cursor_oir = cursor(0.98, 0.36, 0.2);
        raiz.append(&capas);
        let a = Rc::new(Self { raiz, area, titulo, datos: RefCell::new(None), elegidas: RefCell::new(vec![]), arrastre: Cell::new(None), eje: Cell::new(Eje::Nada), tiempos0: RefCell::new(vec![]), escala, tonica, fuerza, objetivo: objetivo.clone(), analizando: Cell::new(None), previa: Cell::new(None), herramienta: Cell::new(Herramienta::Tono), botones: botones.clone(), sibilancias: sibilancias.clone(), vista_t: Cell::new(None), vista_m: Cell::new(None), mouse_x: Cell::new(0.0), valores0: RefCell::new(vec![]), lapiz: Cell::new(None), historia: RefCell::new(vec![]), futuro: RefCell::new(vec![]), render: RefCell::new(None), calculando: Cell::new(None), quieta: Cell::new((0, None)), oyendo: Cell::new(None), vivo: RefCell::new(None), vivo_nota: Cell::new(None), iman: iman.clone(), marco: Cell::new(None), cursor_daw: cursor_daw.clone(), cursor_oir: cursor_oir.clone(), elegidas0: RefCell::new(vec![]), e: e.clone() });
        for (k, b) in botones.iter().enumerate() {
            let w = Rc::downgrade(&a);
            b.connect_toggled(move |b| {
                if b.is_active()
                    && let Some(a) = w.upgrade()
                {
                    a.herramienta.set(HERRAMIENTAS[k].0);
                    a.area.grab_focus();
                    a.area.queue_draw();
                }
            });
        }
        for (k, b) in zooms.iter().enumerate() {
            let w = Rc::downgrade(&a);
            b.connect_clicked(move |_| {
                let Some(a) = w.upgrade() else { return };
                // En el tiempo, anclado en el medio de lo que se ve.
                let medio = TECLADO + (a.area.width() as f64 - TECLADO) / 2.0;
                match k {
                    0 => a.zoom_t(0.6, medio),
                    1 => a.zoom_t(1.6, medio),
                    2 => a.zoom_m(0.7, 0.0),
                    _ => a.zoom_m(1.4, 0.0),
                }
            });
        }
        {
            let w = Rc::downgrade(&a);
            ver_todo.connect_clicked(move |_| {
                if let Some(a) = w.upgrade() {
                    a.vista_t.set(None);
                    a.vista_m.set(None);
                    a.area.queue_draw();
                }
            });
            let w = Rc::downgrade(&a);
            borrar_dibujo.connect_clicked(move |_| {
                let Some(a) = w.upgrade() else { return };
                a.guardar_paso();
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    d.dibujo.iter_mut().for_each(|x| *x = None);
                }
                a.area.queue_draw();
            });
            let w = Rc::downgrade(&a);
            sibilancias.connect_value_changed(move |s| {
                let Some(a) = w.upgrade() else { return };
                let nuevo = s.value() as f32;
                let cambia = a.datos.borrow().as_ref().is_some_and(|d| (d.ajustes.sibilancias - nuevo).abs() > 0.01);
                if cambia {
                    a.guardar_paso();
                    if let Some(d) = a.datos.borrow_mut().as_mut() {
                        d.ajustes.sibilancias = nuevo;
                    }
                }
            });
        }
        {
            let w = Rc::downgrade(&a);
            corregir.connect_clicked(move |_| {
                if let Some(a) = w.upgrade() {
                    a.corregir();
                }
            });
        }
        {
            let w = Rc::downgrade(&a);
            de_la_cancion.connect_clicked(move |_| {
                let Some(a) = w.upgrade() else { return };
                let nombres: Vec<String> = a.e.acordes.borrow().iter().map(|c| c.nombre.clone()).collect();
                if nombres.is_empty() {
                    a.titulo.set_text("MATIZAR · la canción no tiene acordes: agrégalos en el carril de acordes para saber su tonalidad");
                    return;
                }
                let (t, menor) = nucleo::asistente::tonalidad(&nombres);
                // En menor, la tónica es la relativa (seis grados arriba de la mayor).
                let (tonica, esc) = if menor { ((t + 9) % 12, 2) } else { (t, 1) };
                a.tonica.set_selected(tonica);
                a.escala.set_selected(esc);
                a.titulo.set_text(&format!("MATIZAR · tonalidad de la canción: {}", nucleo::asistente::nombre_tonalidad(t, menor)));
            });
        }
        for (spin, volumen_o_formantes) in [(volumen.clone(), true), (formantes.clone(), false)] {
            let w = Rc::downgrade(&a);
            spin.connect_value_changed(move |s| {
                let Some(a) = w.upgrade() else { return };
                a.guardar_paso();
                let elegidas = a.elegidas.borrow().clone();
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    for (i, n) in d.notas.iter_mut().enumerate() {
                        if elegidas.is_empty() || elegidas.contains(&i) {
                            if volumen_o_formantes { n.ganancia = s.value() as f32 } else { n.formante = s.value() as f32 }
                        }
                    }
                }
                a.area.queue_draw();
            });
        }
        for (spin, enderezar_o_vibrato) in [(enderezar.clone(), true), (vibrato.clone(), false)] {
            let w = Rc::downgrade(&a);
            spin.connect_value_changed(move |s| {
                let Some(a) = w.upgrade() else { return };
                a.guardar_paso();
                let elegidas = a.elegidas.borrow().clone();
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    for (i, n) in d.notas.iter_mut().enumerate() {
                        if elegidas.is_empty() || elegidas.contains(&i) {
                            if enderezar_o_vibrato { n.enderezar = s.value() as f32 / 100.0 } else { n.vibrato = s.value() as f32 / 100.0 }
                        }
                    }
                }
                a.area.queue_draw();
            });
        }
        {
            let w = Rc::downgrade(&a);
            restablecer.connect_clicked(move |_| {
                let Some(a) = w.upgrade() else { return };
                a.guardar_paso();
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    d.notas = af::notas(&d.analisis);
                    d.tiempos = vec![TiempoNota::default(); d.notas.len()];
                    d.dibujo.iter_mut().for_each(|x| *x = None);
                    d.ajustes = af::Ajustes::default();
                }
                a.sibilancias.set_value(0.0);
                a.area.queue_draw();
            });
        }
        Self::conectar(&a);
        a
    }

    /// Clases (0 = do … 11 = si) del acorde de la pista de acordes que suena en el medio de cada
    /// nota (`None`: sin acorde ahí), según dónde está la región en la canción.
    fn clases_de_acordes(&self) -> Vec<Option<Vec<u8>>> {
        let d = self.datos.borrow();
        let Some(d) = d.as_ref() else { return vec![] };
        let Some(inicio) = self.e.pistas.borrow().get(d.region.0).and_then(|p| p.clips.get(d.region.1)).map(|c| c.start as f64 / self.sr() as f64) else { return vec![] };
        let acordes = self.e.acordes.borrow();
        (0..d.notas.len())
            .map(|i| {
                let (a, b) = Self::tramo_nota(d, i);
                let t = inicio + (a + b) as f64 / 2.0;
                let acorde = acordes.iter().find(|c| t >= c.inicio && t < c.fin)?;
                let mut clases: Vec<u8> = nucleo::acordes::notas(&acorde.nombre)?.iter().map(|n| n % 12).collect();
                clases.dedup();
                Some(clases)
            })
            .collect()
    }

    /// Lleva todas las notas a la escala o a los acordes de la canción, con la fuerza elegida.
    /// Devuelve cuántas notas fueron a un acorde.
    fn corregir(&self) -> usize {
        let (t, esc, f) = (self.tonica.selected() as usize, self.escala.selected() as usize, self.fuerza.value() as f32 / 100.0);
        let con_acordes = self.objetivo.selected() == 1;
        let acordes = self.clases_de_acordes();
        if con_acordes && acordes.iter().all(|c| c.is_none()) {
            self.titulo.set_text("MATIZAR · no hay acordes en la pista de acordes debajo de esta región: se corrigió a la escala");
        }
        let mut con_acorde = 0;
        self.guardar_paso();
        if let Some(d) = self.datos.borrow_mut().as_mut() {
            for (i, n) in d.notas.iter_mut().enumerate() {
                let destino = match acordes.get(i).and_then(|c| c.as_ref()).filter(|_| con_acordes) {
                    Some(clases) => {
                        con_acorde += 1;
                        af::a_las_clases(n.centro, clases)
                    }
                    None => af::a_la_escala(n.centro, t, esc),
                };
                n.mover = (destino - n.centro) * f;
            }
        }
        self.area.queue_draw();
        con_acorde
    }

    fn sr(&self) -> f32 {
        self.e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f32)
    }

    /// Rango de tonos a la vista (MIDI) y segundos que se ven.
    fn rango(&self) -> Option<(f32, f32, f32)> {
        let (lo, hi, t0, t1) = self.vista()?;
        Some((lo, hi, (t1 - t0).max(0.01)))
    }

    /// Lo que se ve: tonos (abajo, arriba) y segundos (desde, hasta).
    fn vista(&self) -> Option<(f32, f32, f32, f32)> {
        let (lo, hi, largo) = self.todo()?;
        let (lo, hi) = self.vista_m.get().unwrap_or((lo, hi));
        let (t0, t1) = self.vista_t.get().unwrap_or((0.0, largo));
        Some((lo, hi, t0, t1))
    }

    /// Segundo de la región en el borde izquierdo.
    fn t0(&self) -> f32 {
        self.vista_t.get().map_or(0.0, |v| v.0)
    }

    /// Toda la región: tonos y segundos.
    fn todo(&self) -> Option<(f32, f32, f32)> {
        let d = self.datos.borrow();
        let d = d.as_ref()?;
        // Lo cantado sin los saltos sueltos del análisis (del 3 % al 97 %) y todas las notas.
        let mut v: Vec<f32> = d.analisis.tono.iter().flatten().copied().collect();
        v.sort_by(f32::total_cmp);
        let (mut lo, mut hi) = if v.is_empty() { (f32::MAX, f32::MIN) } else { (v[v.len() * 3 / 100], v[(v.len() * 97 / 100).min(v.len() - 1)]) };
        for n in &d.notas {
            lo = lo.min(n.destino());
            hi = hi.max(n.destino());
        }
        if lo > hi {
            (lo, hi) = (57.0, 72.0);
        }
        let largo = d.analisis.tono.len() as f32 * d.analisis.paso_s;
        Some(((lo - 3.0).floor(), (hi + 3.0).ceil(), largo.max(0.1)))
    }

    fn x_de(&self, t: f32, largo: f32) -> f64 {
        TECLADO + (t - self.t0()) as f64 / largo as f64 * (self.area.width() as f64 - TECLADO - 6.0)
    }

    /// Zoom en el tiempo (factor < 1 acerca) anclado en la x de la pantalla.
    fn zoom_t(&self, f: f32, x: f64) {
        let (Some((_, _, t0, t1)), Some((_, _, largo))) = (self.vista(), self.todo()) else { return };
        let ancho = (self.area.width() as f64 - TECLADO - 6.0).max(1.0);
        let ancla = t0 + (((x - TECLADO) / ancho).clamp(0.0, 1.0) as f32) * (t1 - t0);
        let nuevo = ((t1 - t0) * f).clamp(0.05, largo);
        if nuevo >= largo - 1e-3 {
            self.vista_t.set(None);
        } else {
            let a = (ancla - (ancla - t0) * nuevo / (t1 - t0)).clamp(0.0, largo - nuevo);
            self.vista_t.set(Some((a, a + nuevo)));
        }
        self.area.queue_draw();
    }

    /// Corre la vista en el tiempo una fracción de lo que se ve.
    fn correr_t(&self, fraccion: f32) {
        let (Some((_, _, t0, t1)), Some((_, _, largo))) = (self.vista(), self.todo()) else { return };
        if t1 - t0 >= largo - 1e-3 {
            return;
        }
        let a = (t0 + (t1 - t0) * fraccion).clamp(0.0, largo - (t1 - t0));
        self.vista_t.set(Some((a, a + (t1 - t0))));
        self.area.queue_draw();
    }

    /// Zoom en los tonos (factor < 1 acerca) o, con `correr`, subir o bajar semitonos.
    fn zoom_m(&self, f: f32, correr: f32) {
        let Some((lo, hi, _, _)) = self.vista() else { return };
        let medio = (lo + hi) / 2.0 + correr;
        let mitad = ((hi - lo) * f / 2.0).clamp(3.0, 40.0);
        self.vista_m.set(Some((medio - mitad, medio + mitad)));
        self.area.queue_draw();
    }

    /// Guarda cómo está todo para poder deshacer.
    fn guardar_paso(&self) {
        let Some(p) = self.datos.borrow().as_ref().map(|d| Paso { notas: d.notas.clone(), tiempos: d.tiempos.clone(), dibujo: d.dibujo.clone(), ajustes: d.ajustes }) else { return };
        let mut h = self.historia.borrow_mut();
        h.push(p);
        let sobra = h.len().saturating_sub(200);
        h.drain(..sobra);
        self.futuro.borrow_mut().clear();
    }

    /// Ctrl+Z (o Ctrl+Mayús+Z con `rehacer`) dentro de Matizar, si el editor tiene el foco.
    /// Devuelve si lo hizo (si no, el DAW deshace lo suyo).
    pub fn deshacer(&self, rehacer: bool) -> bool {
        if !self.area.has_focus() || !self.raiz.is_mapped() {
            return false;
        }
        let (desde, hacia) = if rehacer { (&self.futuro, &self.historia) } else { (&self.historia, &self.futuro) };
        let Some(p) = desde.borrow_mut().pop() else {
            self.titulo.set_text(if rehacer { "MATIZAR · nada para rehacer" } else { "MATIZAR · nada para deshacer" });
            return true;
        };
        if let Some(d) = self.datos.borrow_mut().as_mut() {
            hacia.borrow_mut().push(Paso { notas: d.notas.clone(), tiempos: d.tiempos.clone(), dibujo: d.dibujo.clone(), ajustes: d.ajustes });
            (d.notas, d.tiempos, d.dibujo, d.ajustes) = (p.notas, p.tiempos, p.dibujo, p.ajustes);
            self.sibilancias.set_value(d.ajustes.sibilancias as f64);
        }
        self.elegidas.borrow_mut().clear();
        self.titulo.set_text(if rehacer { "MATIZAR · rehecho" } else { "MATIZAR · deshecho" });
        self.area.queue_draw();
        true
    }

    fn y_de(&self, m: f32, lo: f32, hi: f32) -> f64 {
        let alto = self.area.height() as f64 - 8.0;
        4.0 + (hi - m) as f64 / (hi - lo).max(1.0) as f64 * alto
    }

    /// Desde y hasta (segundos) donde queda la nota `i`, con lo corrido y alargado.
    fn tramo_nota(d: &Datos, i: usize) -> (f32, f32) {
        let n = &d.notas[i];
        let t = d.tiempos.get(i).copied().unwrap_or_default();
        let p = d.analisis.paso_s;
        let a = (n.inicio as i64 + t.correr as i64).max(0) as f32 * p;
        let b = a + ((n.fin - n.inicio) as i64 + t.alargar as i64).max(2) as f32 * p;
        (a, b)
    }

    /// La nota bajo (x, y) y si está sobre su borde derecho.
    fn nota_borde(&self, x: f64, y: f64) -> Option<(usize, bool)> {
        let (lo, hi, largo) = self.rango()?;
        let d = self.datos.borrow();
        let d = d.as_ref()?;
        let fila = (self.area.height() as f64 - 8.0) / (hi - lo).max(1.0) as f64;
        (0..d.notas.len()).find_map(|i| {
            let (a, b) = Self::tramo_nota(d, i);
            let (x0, x1) = (self.x_de(a, largo), self.x_de(b, largo));
            let yc = self.y_de(d.notas[i].destino(), lo, hi);
            (x >= x0 && x <= x1 + 3.0 && (y - yc).abs() <= fila.max(8.0) * 0.6).then_some((i, x > x1 - 6.0))
        })
    }

    fn nota_en(&self, x: f64, y: f64) -> Option<usize> {
        self.nota_borde(x, y).map(|n| n.0)
    }

    /// El tramo del análisis bajo la x.
    fn tramo_en(&self, x: f64) -> Option<usize> {
        let (_, _, largo) = self.rango()?;
        let d = self.datos.borrow();
        let p = d.as_ref()?.analisis.paso_s;
        let t = self.t0() as f64 + (x - TECLADO) / (self.area.width() as f64 - TECLADO - 6.0) * largo as f64;
        Some((t / p as f64).max(0.0) as usize)
    }

    /// Clic derecho en una nota: cortarla ahí, unirla con la siguiente, volverla a su lugar.
    fn menu_nota(self: &Rc<Self>, i: usize, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let en = self.tramo_en(x).unwrap_or(0);
        let hacer = |f: Box<dyn Fn(&mut Datos) -> bool>| {
            let w = Rc::downgrade(self);
            move || {
                let Some(a) = w.upgrade() else { return };
                a.guardar_paso();
                let hecho = a.datos.borrow_mut().as_mut().is_some_and(|d| f(d));
                if hecho {
                    a.elegidas.borrow_mut().clear();
                }
                a.area.queue_draw();
            }
        };
        let items = vec![
            Item::Titulo("NOTA".into()),
            opcion("edit-cut-symbolic", "Cortar la nota aquí", "", hacer(Box::new(move |d| {
                let t = d.tiempos.get(i).copied().unwrap_or_default();
                // Se corta en el lugar original de la nota (el clic se ve corrido si se movió).
                let en = (en as i64 - t.correr as i64).max(0) as usize;
                let hecho = af::cortar(&d.analisis, &mut d.notas, i, en);
                if hecho {
                    d.tiempos.insert(i + 1, TiempoNota { correr: t.correr, alargar: 0 });
                }
                hecho
            }))),
            opcion("object-merge-symbolic", "Unir con la siguiente", "", hacer(Box::new(move |d| {
                let hecho = af::unir(&d.analisis, &mut d.notas, i);
                if hecho && i + 1 < d.tiempos.len() {
                    d.tiempos.remove(i + 1);
                }
                hecho
            }))),
            opcion("edit-undo-symbolic", "Volver a su lugar (tono, tiempo, volumen y formantes)", "", hacer(Box::new(move |d| {
                if let Some(n) = d.notas.get_mut(i) {
                    n.mover = 0.0;
                    n.ganancia = 0.0;
                    n.formante = 0.0;
                }
                if let Some(t) = d.tiempos.get_mut(i) {
                    *t = TiempoNota::default();
                }
                true
            }))),
        ];
        mostrar(&self.area, x, y, items);
    }

    /// Analiza la región elegida si cambió (en otro hilo).
    pub fn tick(self: &Rc<Self>) {
        let r = self.e.region.get().filter(|&(k, j)| self.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).is_some_and(|c| c.buf().is_some()));
        if r == self.previa.get() {
            self.preparar_render();
            let oyendo = self.oyendo.get().is_some() && self.e.motor.as_ref().is_some_and(|m| m.motor.preview_loop.load(Relaxed) || m.motor.preview.load().as_ref().is_some_and(|p| (m.motor.preview_pos.load(Relaxed) as usize) < p.len()));
            if !oyendo && self.oyendo.get().is_some() {
                self.oyendo.set(None);
            }
            self.mover_cursores();
            return;
        }
        self.previa.set(r);
        let Some((k, j)) = r else {
            *self.datos.borrow_mut() = None;
            self.titulo.set_text("MATIZAR · elige una región de audio con voz.");
            self.area.queue_draw();
            return;
        };
        let Some(c) = self.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return };
        let Some(b) = c.buf() else { return };
        let (a0, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
        let mut audio = b.frames[a0..z].to_vec();
        let sr = self.sr();
        // ¿Ya se afinó antes? Entonces se sigue desde el original, con las notas como quedaron.
        let dir = self.e.dir.borrow().clone();
        let guardado = dir.as_deref().and_then(|d| nucleo::afinacion_guardada::cargar(d, &b.file));
        let mut original = (b.file.clone(), c.offset, c.len);
        let inicio_clip = c.start;
        let matizado = guardado.as_ref().map(|_| b.file.clone());
        self.titulo.set_text(if guardado.is_some() { "MATIZAR · abriendo lo editado antes…" } else { "MATIZAR · analizando la voz…" });
        self.analizando.set(Some((k, j)));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut previas = None;
            let (mut dibujo, mut sib) = (vec![], 0.0f32);
            if let (Some(g), Some(d)) = (guardado, dir)
                && let Ok(todo) = engine::decode(&d.join(&g.original), sr as u32)
            {
                let (a, z) = ((g.offset as usize).min(todo.len()), ((g.offset + g.len) as usize).min(todo.len()));
                audio = todo[a..z].to_vec();
                original = (g.original.clone(), g.offset, g.len);
                previas = Some(nucleo::afinacion_guardada::a_notas(&g.notas));
                (dibujo, sib) = (g.dibujo.clone(), g.sibilancias);
            }
            let analisis = af::analizar(&audio, sr);
            let (notas, tiempos) = previas.unwrap_or_else(|| {
                let n = af::notas(&analisis);
                let t = vec![TiempoNota::default(); n.len()];
                (n, t)
            });
            dibujo.resize(analisis.tono.len(), None);
            let _ = tx.send((analisis, notas, tiempos, Arc::new(audio), original, dibujo, sib));
        });
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            match rx.try_recv() {
                Ok((analisis, notas, tiempos, audio, original, dibujo, sib)) => {
                    if a.analizando.get() == Some((k, j)) {
                        let n = notas.len();
                        let nombre = a.e.pistas.borrow().get(k).map(|p| p.nombre.clone()).unwrap_or_default();
                        a.titulo.set_text(&format!("MATIZAR · {nombre} · {n} notas · lo editado se aplica solo (Ctrl+Z deshace) · clic en vacío: cursor · Espacio: reproducir"));
                        *a.datos.borrow_mut() = Some(Datos { region: (k, j), audio, analisis, notas, tiempos, original, dibujo, ajustes: af::Ajustes { sibilancias: sib }, inicio_clip, matizado: matizado.clone() });
                        a.sibilancias.set_value(sib as f64);
                        a.elegidas.borrow_mut().clear();
                        a.historia.borrow_mut().clear();
                        a.futuro.borrow_mut().clear();
                        *a.render.borrow_mut() = None;
                        a.vista_t.set(None);
                        a.vista_m.set(None);
                        a.area.queue_draw();
                    }
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(_) => glib::ControlFlow::Break,
            }
        });
    }

    /// Pruebas: sube todas las notas dos semitonos y aplica (cuando termina el análisis).
    /// QUANTUM_PRUEBA_AFINAR: `1` sube dos semitonos todas las notas y aplica; `formantes` pone
    /// −6 dB en las notas pares y +4 semitonos de formantes en las impares, y aplica; `acordes`
    /// corrige a los acordes de la canción (sin aplicar, para la captura).
    pub fn prueba(self: &Rc<Self>) {
        let modo = std::env::var("QUANTUM_PRUEBA_AFINAR").unwrap_or_default();
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            if a.datos.borrow().is_none() {
                return glib::ControlFlow::Continue;
            }
            if modo == "acordes" {
                a.objetivo.set_selected(1);
                let n = a.corregir();
                eprintln!("prueba afinar: {n} notas corregidas al acorde que suena");
                return glib::ControlFlow::Break;
            }
            let listo = a
                .datos
                .borrow_mut()
                .as_mut()
                .map(|d| {
                    for (i, n) in d.notas.iter_mut().enumerate() {
                        match modo.as_str() {
                            "formantes" if i % 2 == 0 => n.ganancia = -6.0,
                            "formantes" => n.formante = 4.0,
                            _ => n.mover = 2.0,
                        }
                    }
                })
                .is_some();
            if listo {
                // Se aplica sola (no destructivo) cuando lo editado queda quieto.
                a.area.queue_draw();
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    /// No destructivo: la región pasa a sonar con lo editado (el original queda como está). El WAV
    /// de la versión editada y las ediciones se escriben en otro hilo, siempre en el mismo archivo.
    fn aplicar_en_region(&self, h: u64, render: &Arc<Vec<[f32; 2]>>) {
        let e = &self.e;
        let Some((region, inicio, original, notas, tiempos, dibujo, ajustes, matizado)) = self.datos.borrow().as_ref().filter(|d| Self::huella(d) == h).map(|d| (d.region, d.inicio_clip, d.original.clone(), d.notas.clone(), d.tiempos.clone(), d.dibujo.clone(), d.ajustes, d.matizado.clone())) else { return };
        let hay = af::hay_cambios(&notas, &ajustes, &dibujo, &tiempos);
        // Sin ediciones y sin versión editada todavía: la región sigue con su original.
        if !hay && matizado.is_none() {
            return;
        }
        let matizado_nuevo = matizado.is_none();
        let rel = matizado.unwrap_or_else(|| {
            let base = std::path::Path::new(&original.0).file_stem().map_or("Voz".into(), |x| x.to_string_lossy().to_string());
            let base = base.split(" matizada ").next().unwrap_or(&base).split(" afinada ").next().unwrap_or(&base).to_string();
            let marca = glib::DateTime::now_local().ok().and_then(|d| d.format("%H%M%S").ok()).map(|x| x.to_string()).unwrap_or_default();
            format!("{}/{base} matizada {marca}.wav", project::AUDIO_DIR)
        });
        if let Some(d) = self.datos.borrow_mut().as_mut() {
            d.matizado = Some(rel.clone());
        }
        let t_reemplazo = std::time::Instant::now();
        // ¿Cambia algo que se ve en el arreglo? El nombre (la primera vez) o el largo de la región.
        let mut se_ve = matizado_nuevo;
        {
            let mut pistas = e.pistas.borrow_mut();
            let Some(p) = pistas.get_mut(region.0) else { return };
            // La región por su lugar (si se reordenaron, se la busca por dónde empieza).
            let j = if p.clips.get(region.1).is_some_and(|c| c.start == inicio) { Some(region.1) } else { p.clips.iter().position(|c| c.start == inicio && c.buf().is_some()) };
            let Some(c) = j.and_then(|j| p.clips.get_mut(j)) else { return };
            let corrido = c.offset;
            c.ganancia = c.ganancia.take().map(|g| Arc::new(g.iter().filter(|(t, _)| *t >= corrido).map(|&(t, v)| (t - corrido, v)).collect()));
            c.src = engine::Source::Audio(engine::AudioBuf::new(rel.clone(), render.to_vec()));
            c.offset = 0;
            se_ve |= c.len != render.len() as u64;
            c.len = render.len() as u64;
            c.original = None;
        }
        let t_motor = std::time::Instant::now();
        e.cambios.set(true);
        crate::medir::tiempo("aplicar: motor", || e.reconstruir());
        let t_arreglo = std::time::Instant::now();
        // El arreglo se vuelve a dibujar solo si cambió algo que se ve: redibujarlo entero en cada
        // edición costaba ~90 ms en una pantalla ancha (un tirón cada vez que se editaba).
        let f = e.al_cambiar.borrow().clone();
        if let Some(f) = f.filter(|_| se_ve) {
            crate::medir::tiempo("aplicar: arreglo", || f());
        }
        if std::env::var_os("QUANTUM_MEDIR").is_some() {
            eprintln!("QUANTUM_MEDIR aplicar a la región: copiar audio {:.0} ms · motor {:.0} ms · arreglo {:.0} ms", (t_motor - t_reemplazo).as_secs_f64() * 1000.0, (t_arreglo - t_motor).as_secs_f64() * 1000.0, t_arreglo.elapsed().as_secs_f64() * 1000.0);
        }
        if std::env::var_os("QUANTUM_PRUEBA_AFINAR").is_some() {
            eprintln!("matizar: región aplicada sola en {rel} ({} muestras)", render.len());
        }
        // Al disco, en otro hilo: primero a un archivo de paso y después se renombra (si llegan dos
        // seguidos, nunca queda uno a medias).
        let Some(dir) = e.dir.borrow().clone() else { return };
        let sr = self.sr() as u32;
        let audio = render.clone();
        let guardado = nucleo::afinacion_guardada::Guardado { original: original.0, offset: original.1, len: original.2, notas: nucleo::afinacion_guardada::de_notas(&notas, &tiempos), dibujo: if dibujo.iter().any(|x| x.is_some()) { dibujo } else { vec![] }, sibilancias: ajustes.sibilancias };
        std::thread::spawn(move || {
            let destino = dir.join(&rel);
            let paso = destino.with_extension(format!("{h:x}.tmp"));
            let _ = std::fs::create_dir_all(dir.join(project::AUDIO_DIR));
            let muestras: Vec<f32> = audio.iter().flat_map(|f| [f[0], f[1]]).collect();
            if project::write_wav(&paso, sr, 2, 24, &muestras).is_ok() {
                let _ = std::fs::rename(&paso, &destino);
            }
            let _ = nucleo::afinacion_guardada::guardar(&dir, &rel, &guardado);
        });
    }

    /// Lleva el cursor del DAW al segundo `t` de la región.
    fn poner_cursor(&self, t: f32) {
        let Some(m) = &self.e.motor else { return };
        let inicio = self.datos.borrow().as_ref().map_or(0, |d| d.inicio_clip);
        m.motor.pos.store(inicio + (t.max(0.0) * self.sr()) as u64, Relaxed);
        self.area.queue_draw();
    }

    /// Huella de lo editado (cambia con cualquier edición).
    fn huella(d: &Datos) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for n in &d.notas {
            (n.inicio, n.fin).hash(&mut h);
            for v in [n.mover, n.enderezar, n.vibrato, n.transicion, n.ganancia, n.formante] {
                v.to_bits().hash(&mut h);
            }
        }
        for t in &d.tiempos {
            (t.correr, t.alargar).hash(&mut h);
        }
        for x in &d.dibujo {
            x.map(f32::to_bits).hash(&mut h);
        }
        d.ajustes.sibilancias.to_bits().hash(&mut h);
        h.finish()
    }

    /// Calcula la región editada en otro hilo cuando lo editado lleva 250 ms quieto.
    fn preparar_render(self: &Rc<Self>) {
        if self.arrastre.get().is_some() || self.lapiz.get().is_some() || self.calculando.get().is_some() {
            return;
        }
        let Some(h) = self.datos.borrow().as_ref().map(Self::huella) else { return };
        if self.render.borrow().as_ref().is_some_and(|(r, _)| *r == h) {
            return;
        }
        let ahora = std::time::Instant::now();
        let (vista, desde) = self.quieta.get();
        if vista != h || desde.is_none() {
            self.quieta.set((h, Some(ahora)));
            return;
        }
        if desde.is_some_and(|t| ahora.duration_since(t).as_millis() < 250) {
            return;
        }
        let Some((audio, analisis, notas, tiempos, dibujo, ajustes)) = self.datos.borrow().as_ref().map(|d| (d.audio.clone(), Analisis { paso_s: d.analisis.paso_s, tono: d.analisis.tono.clone(), energia: d.analisis.energia.clone() }, d.notas.clone(), d.tiempos.clone(), d.dibujo.clone(), d.ajustes)) else { return };
        let sr = self.sr();
        self.calculando.set(Some(h));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let r = if af::hay_cambios(&notas, &ajustes, &dibujo, &tiempos) { af::matizar(&audio, sr, &analisis, &notas, &ajustes, &dibujo, &tiempos) } else { audio.to_vec() };
            let _ = tx.send(r);
        });
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(40), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            match rx.try_recv() {
                Ok(r) => {
                    a.calculando.set(None);
                    let r = Arc::new(r);
                    *a.render.borrow_mut() = Some((h, r.clone()));
                    a.aplicar_en_region(h, &r);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(_) => {
                    a.calculando.set(None);
                    glib::ControlFlow::Break
                }
            }
        });
    }

    /// Escucha en vivo: la nota `i` empieza a sonar en bucle con lo editado y sigue cada cambio
    /// mientras se arrastra (se vuelve a calcular solo ese tramo, en otro hilo, sin cortar).
    fn vivo_empezar(self: &Rc<Self>, i: usize) {
        if self.vivo.borrow().is_none() {
            let (tx, rx_trabajo) = mpsc::channel::<TrabajoVivo>();
            let (tx_listo, rx) = mpsc::channel::<Vec<[f32; 2]>>();
            let sr = self.sr();
            std::thread::spawn(move || {
                while let Ok(mut t) = rx_trabajo.recv() {
                    // Solo el último pedido (si llegaron varios mientras calculaba).
                    while let Ok(otro) = rx_trabajo.try_recv() {
                        t = otro;
                    }
                    let todo = af::aplicar_destino_mezcla(&t.audio, sr, &t.analisis, &t.destino, &t.formantes, &t.absoluto);
                    let (c0, c1) = (t.recorte.0.min(todo.len()), t.recorte.1.min(todo.len()));
                    let mut salida = todo[c0..c1.max(c0)].to_vec();
                    if salida.len() < 64 {
                        continue;
                    }
                    let g = 10f32.powf(t.ganancia / 20.0);
                    if (g - 1.0).abs() > 1e-3 {
                        salida.iter_mut().for_each(|x| *x = [x[0] * g, x[1] * g]);
                    }
                    // Bordes suaves para que el bucle no haga clic.
                    let f = ((0.008 * sr) as usize).min(salida.len() / 2).max(1);
                    let n = salida.len();
                    for k in 0..f {
                        let v = k as f32 / f as f32;
                        for c in 0..2 {
                            salida[k][c] *= v;
                            salida[n - 1 - k][c] *= v;
                        }
                    }
                    if tx_listo.send(salida).is_err() {
                        break;
                    }
                }
            });
            *self.vivo.borrow_mut() = Some((tx, Rc::new(rx)));
        }
        self.vivo_nota.set(Some(i));
        if let Some(m) = &self.e.motor {
            m.motor.playing.store(false, Relaxed);
        }
        self.vivo_actualizar();
        // Lo que vuelve del hilo va al canal de escucha, en el mismo lugar del bucle.
        let Some(rx) = self.vivo.borrow().as_ref().map(|v| v.1.clone()) else { return };
        let w = Rc::downgrade(self);
        let mut primero = true;
        glib::timeout_add_local(std::time::Duration::from_millis(15), move || {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            let mut ultimo = None;
            while let Ok(x) = rx.try_recv() {
                ultimo = Some(x);
            }
            if let (Some(audio), Some(m)) = (ultimo, a.e.motor.as_ref()) {
                let n = audio.len().max(1);
                let pos = if primero { 0 } else { m.motor.preview_pos.load(Relaxed) as usize % n };
                primero = false;
                m.motor.preview.store(Some(Arc::new(audio)));
                m.motor.preview_pos.store(pos as u64, Relaxed);
                m.motor.preview_loop.store(a.vivo_nota.get().is_some(), Relaxed);
            }
            if a.vivo_nota.get().is_none() && a.arrastre.get().is_none() {
                return glib::ControlFlow::Break;
            }
            glib::ControlFlow::Continue
        });
    }

    /// Pide al hilo de la escucha el tramo de la nota que suena con lo editado ahora.
    fn vivo_actualizar(&self) {
        let Some(i) = self.vivo_nota.get() else { return };
        let Some(tx) = self.vivo.borrow().as_ref().map(|v| v.0.clone()) else { return };
        let d = self.datos.borrow();
        let Some(d) = d.as_ref() else { return };
        let Some(n) = d.notas.get(i) else { return };
        let sr = self.sr();
        let paso = d.analisis.paso_s * sr;
        // Se calcula la frase entera que contiene la nota (de silencio a silencio): así sale igual
        // que la región aplicada. Con solo el tramo de la nota, si empezaba en medio de lo ya
        // editado (dos notas seguidas movidas), salía distinto y se oía un salto. Suena solo la
        // nota, con 40 ms antes y después.
        let (k0, k1) = af::frase_de(&d.analisis, n.inicio, n.fin);
        let (s0, s1) = ((k0 as f32 * paso) as usize, ((k1 as f32 * paso) as usize).min(d.audio.len()));
        if s1 <= s0 + 64 {
            return;
        }
        let margen = 0.04 * sr;
        let (n0, n1) = (((n.inicio as f32 * paso - margen).max(s0 as f32)) as usize, ((n.fin as f32 * paso + margen) as usize).min(s1));
        let recorte = (n0 - s0, n1 - s0);
        let destino = af::con_dibujo(af::curva_destino(&d.analisis, &d.notas), &d.analisis.tono, &d.dibujo);
        let formantes = af::formantes_por_tramo(&d.analisis, &d.notas);
        let absoluto = af::absoluto_por_tramo(&d.analisis, &d.notas, &d.dibujo);
        let tramo = |v: &[f32]| if v.is_empty() { vec![] } else { v[k0..k1.min(v.len())].to_vec() };
        let analisis = Analisis { paso_s: d.analisis.paso_s, tono: d.analisis.tono[k0..k1].to_vec(), energia: d.analisis.energia[k0..k1.min(d.analisis.energia.len())].to_vec() };
        let _ = tx.send(TrabajoVivo { audio: d.audio[s0..s1].to_vec(), analisis, destino: destino[k0..k1].to_vec(), formantes: tramo(&formantes), absoluto: tramo(&absoluto), ganancia: n.ganancia, recorte });
        self.oyendo.set(Some(n0 as f32 / sr));
    }

    /// Se soltó el mouse: el bucle termina la vuelta que está dando y se calla.
    fn vivo_terminar(&self) {
        if self.vivo_nota.take().is_some()
            && let Some(m) = &self.e.motor
        {
            m.motor.preview_loop.store(false, Relaxed);
        }
    }

    /// Corre las franjas de los cursores (sin volver a pintar el editor).
    fn mover_cursores(&self) {
        let poner = |c: &gtk::DrawingArea, t: Option<f32>| {
            let x = match (t, self.rango()) {
                (Some(t), Some((_, _, largo))) => Some(self.x_de(t, largo)),
                _ => None,
            };
            match x.filter(|&x| x >= TECLADO && x < self.area.width() as f64) {
                Some(x) => {
                    let m = x.round() as i32;
                    if c.margin_start() != m {
                        c.set_margin_start(m);
                    }
                    if !c.is_visible() {
                        c.set_visible(true);
                    }
                }
                None => {
                    if c.is_visible() {
                        c.set_visible(false);
                    }
                }
            }
        };
        let Some(m) = &self.e.motor else { return };
        let sr = self.sr();
        let inicio = self.datos.borrow().as_ref().map(|d| d.inicio_clip);
        poner(&self.cursor_daw, inicio.map(|i| (m.motor.pos.load(Relaxed) as f64 - i as f64) as f32 / sr));
        poner(&self.cursor_oir, self.oyendo.get().map(|d| d + m.motor.preview_pos.load(Relaxed) as f32 / sr));
    }

    fn conectar(a: &Rc<Self>) {
        let w = Rc::downgrade(a);
        a.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(a) = w.upgrade() {
                crate::medir::tiempo("matizar", || a.dibujar(cr, ancho as f64, alto as f64));
            }
        });
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(a);
        gesto.connect_drag_begin(move |g, x, y| {
            let Some(a) = w.upgrade() else { return };
            a.area.grab_focus();
            let estado = g.current_event_state();
            let mayus = estado.contains(gdk::ModifierType::SHIFT_MASK) || estado.contains(gdk::ModifierType::CONTROL_MASK);
            let herr = a.herramienta.get();
            // Lápiz: dibuja (o borra con Mayús) desde aquí.
            if herr == Herramienta::Lapiz {
                if let (Some(k), Some((lo, hi, _))) = (a.tramo_en(x), a.rango()) {
                    a.guardar_paso();
                    let m = a.m_de(y, lo, hi);
                    let borra = estado.contains(gdk::ModifierType::SHIFT_MASK);
                    a.lapiz.set(Some((k, m, borra)));
                    a.trazar(k, m, k, m, borra);
                }
                return;
            }
            let Some(i) = a.nota_en(x, y) else {
                // Lugar vacío: el cursor del DAW va ahí y, si se arrastra, un recuadro elige notas.
                if x > TECLADO
                    && let Some((_, _, largo)) = a.rango()
                {
                    let t = a.t0() + ((x - TECLADO) / (a.area.width() as f64 - TECLADO - 6.0).max(1.0)) as f32 * largo;
                    a.poner_cursor(t);
                }
                *a.elegidas0.borrow_mut() = if mayus { a.elegidas.borrow().clone() } else { vec![] };
                if !mayus {
                    a.elegidas.borrow_mut().clear();
                }
                a.marco.set(Some((x, y, x, y)));
                a.area.queue_draw();
                return;
            };
            // Cortar: un clic corta la nota ahí (en su lugar original); sobre una línea de corte
            // (dos notas pegadas), las une.
            if herr == Herramienta::Cortar {
                let en = a.tramo_en(x).unwrap_or(0);
                let union = a.union_en(x, i);
                a.guardar_paso();
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    if let Some(u) = union {
                        if af::unir(&d.analisis, &mut d.notas, u) && u + 1 < d.tiempos.len() {
                            d.tiempos.remove(u + 1);
                        }
                    } else {
                        let t = d.tiempos.get(i).copied().unwrap_or_default();
                        let en = (en as i64 - t.correr as i64).max(0) as usize;
                        if af::cortar(&d.analisis, &mut d.notas, i, en) {
                            d.tiempos.insert(i + 1, TiempoNota { correr: t.correr, alargar: 0 });
                        }
                    }
                }
                a.elegidas.borrow_mut().clear();
                a.area.queue_draw();
                return;
            }
            {
                let mut el = a.elegidas.borrow_mut();
                if mayus {
                    if !el.contains(&i) {
                        el.push(i);
                    }
                } else if !el.contains(&i) {
                    *el = vec![i];
                }
            }
            a.guardar_paso();
            a.vivo_empezar(i);
            let m = a.datos.borrow().as_ref().map_or(0.0, |d| d.notas[i].mover);
            a.arrastre.set(Some((i, m)));
            if herr == Herramienta::Tono {
                // Desde el borde derecho, alargar; si no, lo decide el primer movimiento.
                let borde = a.nota_borde(x, y).is_some_and(|n| n.1);
                a.eje.set(if borde { Eje::Alargar } else { Eje::Nada });
                *a.tiempos0.borrow_mut() = a.datos.borrow().as_ref().map_or_else(Vec::new, |d| d.tiempos.clone());
            } else {
                let elegidas = a.elegidas.borrow().clone();
                *a.valores0.borrow_mut() = a.datos.borrow().as_ref().map_or_else(Vec::new, |d| elegidas.iter().filter_map(|&k| herr.valor(d.notas.get(k)?).map(|v| (k, v.0))).collect());
            }
            a.area.queue_draw();
        });
        let w = Rc::downgrade(a);
        gesto.connect_drag_update(move |g, dx, dy| {
            let Some(a) = w.upgrade() else { return };
            let herr = a.herramienta.get();
            if herr == Herramienta::Lapiz {
                let (Some((k0, m0, borra)), Some((x0, y0))) = (a.lapiz.get(), g.start_point()) else { return };
                let Some((lo, hi, _)) = a.rango() else { return };
                if let Some(k) = a.tramo_en(x0 + dx) {
                    let m = a.m_de(y0 + dy, lo, hi);
                    a.trazar(k0, m0, k, m, borra);
                    a.lapiz.set(Some((k, m, borra)));
                }
                return;
            }
            if let (Some((x0, y0, _, _)), Some((lo, hi, largo))) = (a.marco.get(), a.rango()) {
                let (x1, y1) = (x0 + dx, y0 + dy);
                a.marco.set(Some((x0, y0, x1, y1)));
                let (xa, xb, ya, yb) = (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
                let mut el = a.elegidas0.borrow().clone();
                if let Some(d) = a.datos.borrow().as_ref() {
                    for i in 0..d.notas.len() {
                        let (ta, tb) = Self::tramo_nota(d, i);
                        let (na, nb) = (a.x_de(ta, largo), a.x_de(tb, largo));
                        let yc = a.y_de(d.notas[i].destino(), lo, hi);
                        if nb >= xa && na <= xb && yc >= ya && yc <= yb && !el.contains(&i) {
                            el.push(i);
                        }
                    }
                }
                *a.elegidas.borrow_mut() = el;
                a.area.queue_draw();
                return;
            }
            let Some((i, m0)) = a.arrastre.get() else { return };
            let Some((lo, hi, largo)) = a.rango() else { return };
            // Herramientas de valor: arriba sube, abajo baja (en todas las elegidas).
            if herr != Herramienta::Tono {
                let mut ultimo = None;
                let v0 = a.valores0.borrow().clone();
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    for (k, base) in v0 {
                        if let Some(n) = d.notas.get_mut(k)
                            && let Some((_, min, max, paso)) = herr.valor(n)
                        {
                            let v = (base - dy as f32 * paso).clamp(min, max);
                            herr.poner(n, v);
                            if k == i {
                                ultimo = Some(v);
                            }
                        }
                    }
                }
                if let Some(v) = ultimo {
                    a.titulo.set_text(&format!("MATIZAR · {}", herr.texto(v)));
                }
                a.vivo_actualizar();
                a.area.queue_draw();
                return;
            }
            if a.eje.get() == Eje::Nada {
                if dx.abs().max(dy.abs()) < 4.0 {
                    return;
                }
                a.eje.set(if dx.abs() > dy.abs() { Eje::Correr } else { Eje::Tono });
            }
            // Tiempo: los tramos del análisis que entran en dx.
            if matches!(a.eje.get(), Eje::Correr | Eje::Alargar) {
                let ancho = (a.area.width() as f64 - TECLADO - 6.0).max(1.0);
                let elegidas = a.elegidas.borrow().clone();
                let t0 = a.tiempos0.borrow().clone();
                if let Some(d) = a.datos.borrow_mut().as_mut() {
                    let tramos = (dx / ancho * largo as f64 / d.analisis.paso_s as f64).round() as i32;
                    let todas = if elegidas.contains(&i) { elegidas } else { vec![i] };
                    for k in todas {
                        let base = t0.get(k).copied().unwrap_or_default();
                        let largo_n = d.notas.get(k).map_or(0, |n| (n.fin - n.inicio) as i32);
                        if let Some(t) = d.tiempos.get_mut(k) {
                            match a.eje.get() {
                                Eje::Correr => t.correr = base.correr + tramos,
                                _ => t.alargar = (base.alargar + tramos).max(4 - largo_n),
                            }
                        }
                    }
                }
                a.area.queue_draw();
                return;
            }
            let fila = (a.area.height() as f64 - 8.0) / (hi - lo).max(1.0) as f64;
            let libre = a.iman.is_active() == g.current_event_state().contains(gdk::ModifierType::SHIFT_MASK);
            let delta = -(dy / fila) as f32;
            let elegidas = a.elegidas.borrow().clone();
            if let Some(d) = a.datos.borrow_mut().as_mut() {
                let base = d.notas[i].centro;
                // De a semitono: el destino de la nota tomada cae en un semitono entero.
                let destino = base + m0 + delta;
                let mover = if libre { m0 + delta } else { destino.round() - base };
                let cambio = mover - d.notas[i].mover;
                for &k in &elegidas {
                    if let Some(n) = d.notas.get_mut(k) {
                        n.mover += cambio;
                    }
                }
                a.titulo.set_text(&format!("MATIZAR · {} {:+.2} st", nombre_nota(d.notas[i].destino()), d.notas[i].mover));
            }
            a.vivo_actualizar();
            a.area.queue_draw();
        });
        let w = Rc::downgrade(a);
        gesto.connect_drag_end(move |_, _, _| {
            if let Some(a) = w.upgrade() {
                a.arrastre.set(None);
                a.eje.set(Eje::Nada);
                a.vivo_terminar();
                a.lapiz.set(None);
                a.valores0.borrow_mut().clear();
                if a.marco.take().is_some() {
                    let n = a.elegidas.borrow().len();
                    if n > 0 {
                        a.titulo.set_text(&format!("MATIZAR · {n} notas elegidas"));
                    }
                    a.area.queue_draw();
                }
            }
        });
        a.area.add_controller(gesto);
        let doble = gtk::GestureClick::new();
        doble.set_button(0);
        let w = Rc::downgrade(a);
        doble.connect_pressed(move |g, n, x, y| {
            let Some(a) = w.upgrade() else { return };
            if g.current_button() == 3 {
                if let Some(i) = a.nota_en(x, y) {
                    a.menu_nota(i, x, y);
                }
                return;
            }
            if n != 2 {
                return;
            }
            let Some(i) = a.nota_en(x, y) else { return };
            a.guardar_paso();
            let herr = a.herramienta.get();
            if let Some(d) = a.datos.borrow_mut().as_mut() {
                match herr {
                    // Cortar y lápiz: el clic ya hizo lo suyo.
                    Herramienta::Cortar | Herramienta::Lapiz => {}
                    // Las de valor: doble clic vuelve ese valor al original.
                    h if h != Herramienta::Tono => {
                        let original = NotaVoz::nueva(0, 0, 0.0);
                        if let Some((v, ..)) = h.valor(&original) {
                            h.poner(&mut d.notas[i], v);
                        }
                    }
                    _ => {
                        d.notas[i].mover = 0.0;
                        if let Some(t) = d.tiempos.get_mut(i) {
                            *t = TiempoNota::default();
                        }
                    }
                }
            }
            a.area.queue_draw();
        });
        a.area.add_controller(doble);
        // Rueda: Ctrl, zoom en el tiempo; Alt, zoom en los tonos; Mayús (o de lado), correr en el
        // tiempo; sola, subir o bajar los tonos.
        let mov = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(a);
        mov.connect_motion(move |_, x, _| {
            if let Some(a) = w.upgrade() {
                a.mouse_x.set(x);
            }
        });
        a.area.add_controller(mov);
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let w = Rc::downgrade(a);
        rueda.connect_scroll(move |c, dx, dy| {
            let Some(a) = w.upgrade() else { return glib::Propagation::Proceed };
            if a.datos.borrow().is_none() {
                return glib::Propagation::Proceed;
            }
            let m = c.current_event_state();
            if m.contains(gdk::ModifierType::CONTROL_MASK) {
                a.zoom_t(if dy > 0.0 { 1.25 } else { 0.8 }, a.mouse_x.get());
            } else if m.contains(gdk::ModifierType::ALT_MASK) {
                a.zoom_m(if dy > 0.0 { 1.2 } else { 0.83 }, 0.0);
            } else if dx != 0.0 || m.contains(gdk::ModifierType::SHIFT_MASK) {
                a.correr_t(0.1 * if dx != 0.0 { dx } else { dy } as f32);
            } else {
                a.zoom_m(1.0, -dy as f32 * 2.0);
            }
            glib::Propagation::Stop
        });
        a.area.add_controller(rueda);
        // Teclas: 1 a 8 eligen la herramienta.
        let teclas = gtk::EventControllerKey::new();
        let w = Rc::downgrade(a);
        teclas.connect_key_pressed(move |_, k, _, mods| {
            let Some(a) = w.upgrade() else { return glib::Propagation::Proceed };
            if mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK) {
                return glib::Propagation::Proceed;
            }
            let n = k.to_unicode().and_then(|c| c.to_digit(10)).unwrap_or(0) as usize;
            if (1..=HERRAMIENTAS.len()).contains(&n) {
                a.botones[n - 1].set_active(true);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        teclas.set_propagation_phase(gtk::PropagationPhase::Capture);
        a.area.add_controller(teclas);
    }

    /// Si la x está sobre una línea de corte de la nota `i` (pegada a la anterior o a la siguiente,
    /// a 5 píxeles): la primera de las dos notas a unir.
    fn union_en(&self, x: f64, i: usize) -> Option<usize> {
        let (_, _, largo) = self.rango()?;
        let d = self.datos.borrow();
        let d = d.as_ref()?;
        let pegadas = |a: usize| d.notas.get(a + 1).is_some_and(|b| b.inicio <= d.notas[a].fin + 1);
        let (ta, tb) = Self::tramo_nota(d, i);
        if (x - self.x_de(tb, largo)).abs() <= 5.0 && pegadas(i) {
            return Some(i);
        }
        if (x - self.x_de(ta, largo)).abs() <= 5.0 && i > 0 && pegadas(i - 1) {
            return Some(i - 1);
        }
        None
    }

    /// El tono (MIDI) a la altura y.
    fn m_de(&self, y: f64, lo: f32, hi: f32) -> f32 {
        let alto = self.area.height() as f64 - 8.0;
        hi - ((y - 4.0) / alto) as f32 * (hi - lo).max(1.0)
    }

    /// Lápiz: pone (o borra) la curva entre dos tramos, en línea recta.
    fn trazar(&self, k0: usize, m0: f32, k1: usize, m1: f32, borra: bool) {
        if let Some(d) = self.datos.borrow_mut().as_mut() {
            let n = d.dibujo.len();
            let (a, b) = (k0.min(k1), k0.max(k1));
            for k in a..=b.min(n.saturating_sub(1)) {
                let f = if b == a { 1.0 } else { (k - a) as f32 / (b - a) as f32 };
                let m = if k0 <= k1 { m0 + (m1 - m0) * f } else { m1 + (m0 - m1) * f };
                // Solo donde hay voz (donde no hay, no cambia nada al aplicar).
                d.dibujo[k] = if borra || d.analisis.tono[k].is_none() { None } else { Some(m) };
            }
        }
        self.area.queue_draw();
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        // Matizar es claro (como una hoja): las notas de color cálido se leen bien encima.
        cr.set_source_rgb(0.886, 0.898, 0.914);
        let _ = cr.paint();
        let Some((lo, hi, largo)) = self.rango() else {
            cr.set_source_rgb(0.28, 0.3, 0.34);
            cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cr.set_font_size(11.0);
            cr.move_to(16.0, 30.0);
            let _ = cr.show_text("Elige una región de audio con voz (clic en el arreglo) para matizarla.");
            return;
        };
        let d = self.datos.borrow();
        let Some(d) = d.as_ref() else { return };
        let (esc, ton) = (self.escala.selected() as usize, self.tonica.selected() as usize);
        let notas_esc = af::ESCALAS[esc.min(af::ESCALAS.len() - 1)].1;
        let _t_sec = crate::medir::Lapso::nuevo("matizar: filas");
        // Filas: los semitonos (los de la escala más claros) y el teclado.
        cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(9.5);
        let fila_px = (alto - 8.0) / (hi - lo).max(1.0) as f64;
        let mut m = (lo - 0.5).floor() as i32;
        while (m as f32) <= hi + 0.5 {
            let y = self.y_de(m as f32, lo, hi);
            let (y0, y1) = (y - fila_px / 2.0, y + fila_px / 2.0);
            let en_escala = notas_esc.contains(&((m - ton as i32).rem_euclid(12) as u8));
            // Franja del semitono: las de la escala más claras.
            if en_escala { cr.set_source_rgb(0.925, 0.933, 0.945) } else { cr.set_source_rgb(0.866, 0.878, 0.898) }
            cr.rectangle(TECLADO, y0, ancho - TECLADO, y1 - y0);
            let _ = cr.fill();
            // Línea entre semitonos; más marcada en cada Do.
            let es_do = m.rem_euclid(12) == 0;
            if es_do { cr.set_source_rgb(0.62, 0.66, 0.71) } else { cr.set_source_rgb(0.8, 0.82, 0.85) }
            cr.rectangle(TECLADO, y1 - 0.5, ancho - TECLADO, if es_do { 1.2 } else { 0.8 });
            let _ = cr.fill();
            // Teclado: blancas y negras.
            let negra = matches!(m.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            if negra { cr.set_source_rgb(0.2, 0.21, 0.24) } else { cr.set_source_rgb(0.98, 0.98, 0.98) }
            cr.rectangle(0.0, y0, TECLADO - 2.0, y1 - y0);
            let _ = cr.fill();
            cr.set_source_rgb(0.72, 0.74, 0.77);
            cr.rectangle(0.0, y1 - 0.5, TECLADO - 2.0, 0.6);
            let _ = cr.fill();
            // Con filas bajas, solo los Do (si no, los nombres se pisan).
            if fila_px >= 11.0 || es_do {
                if negra { cr.set_source_rgb(0.9, 0.9, 0.9) } else { cr.set_source_rgb(0.22, 0.24, 0.28) }
                cr.move_to(5.0, y + 3.5);
                let _ = cr.show_text(&format!("{}{}", NOMBRES[m.rem_euclid(12) as usize], m.div_euclid(12) - 1));
            }
            m += 1;
        }
        cr.set_source_rgb(0.62, 0.65, 0.7);
        cr.rectangle(TECLADO - 2.0, 0.0, 2.0, alto);
        let _ = cr.fill();
        drop(_t_sec);
        let _t_sec = crate::medir::Lapso::nuevo("matizar: regla");
        // Regla de segundos arriba (a la escala del zoom).
        let t0 = self.t0();
        let paso_regla = [0.01f32, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0].into_iter().find(|p| (*p / largo) as f64 * (ancho - TECLADO) >= 70.0).unwrap_or(60.0);
        cr.set_font_size(9.0);
        cr.set_source_rgba(0.8, 0.82, 0.86, 0.95);
        cr.rectangle(TECLADO, 0.0, ancho - TECLADO, 15.0);
        let _ = cr.fill();
        let mut t = (t0 / paso_regla).ceil() * paso_regla;
        while t <= t0 + largo {
            let x = self.x_de(t, largo);
            cr.set_source_rgba(0.45, 0.5, 0.56, 0.18);
            cr.rectangle(x, 0.0, 1.0, alto);
            let _ = cr.fill();
            cr.set_source_rgb(0.27, 0.3, 0.35);
            cr.move_to(x + 3.0, 11.0);
            let _ = cr.show_text(&if paso_regla < 1.0 { format!("{t:.2} s") } else { format!("{t:.0} s") });
            t += paso_regla;
        }
        // Lo de la derecha del teclado no se dibuja encima de él.
        let _ = cr.save();
        cr.rectangle(TECLADO, 0.0, ancho - TECLADO, alto);
        cr.clip();
        drop(_t_sec);
        let _t_sec = crate::medir::Lapso::nuevo("matizar: curvas");
        // Curvas: lo cantado (tenue), lo que va a sonar (claro, donde cambia) y el dibujo del lápiz.
        let destino = af::con_dibujo(af::curva_destino(&d.analisis, &d.notas), &d.analisis.tono, &d.dibujo);
        let curva = |cr: &cairo::Context, v: &dyn Fn(usize) -> Option<f32>, (r, g, b, al): (f64, f64, f64, f64), grosor: f64| {
            cr.set_source_rgba(r, g, b, al);
            cr.set_line_width(grosor);
            let mut empezado = false;
            for i in 0..d.analisis.tono.len() {
                match v(i) {
                    Some(t) => {
                        let (x, y) = (self.x_de(i as f32 * d.analisis.paso_s, largo), self.y_de(t, lo, hi));
                        if empezado { cr.line_to(x, y) } else { cr.move_to(x, y) }
                        empezado = true;
                    }
                    None => {
                        if empezado {
                            let _ = cr.stroke();
                        }
                        empezado = false;
                    }
                }
            }
            if empezado {
                let _ = cr.stroke();
            }
        };
        curva(cr, &|i| d.analisis.tono[i], (0.3, 0.33, 0.38, 0.55), 1.1);
        curva(cr, &|i| destino.get(i).copied().flatten().filter(|t| d.analisis.tono[i].is_some_and(|o| (o - t).abs() > 0.02)), (0.12, 0.37, 0.75, 0.95), 1.6);
        curva(cr, &|i| d.dibujo.get(i).copied().flatten(), (0.76, 0.09, 0.36, 1.0), 2.2);
        let e_max = d.analisis.energia.iter().copied().fold(1e-6f32, f32::max);
        drop(_t_sec);
        let _t_sec = crate::medir::Lapso::nuevo("matizar: notas");
        // Notas: donde estaban (punteado, si se movieron) y donde quedan.
        let fila = ((alto - 8.0) / (hi - lo).max(1.0) as f64).clamp(6.0, 26.0);
        let elegidas = self.elegidas.borrow();
        for (i, n) in d.notas.iter().enumerate() {
            let (xo0, xo1) = (self.x_de(n.inicio as f32 * d.analisis.paso_s, largo), self.x_de(n.fin as f32 * d.analisis.paso_s, largo));
            let (ta, tb) = Self::tramo_nota(d, i);
            let (x0, x1) = (self.x_de(ta, largo), self.x_de(tb, largo));
            let movida_t = d.tiempos.get(i).is_some_and(|t| t.cambiado());
            if n.mover.abs() > 1e-3 || movida_t {
                let (x0, x1) = (xo0, xo1);
                let y0 = self.y_de(n.centro, lo, hi);
                cr.set_source_rgba(0.35, 0.38, 0.44, 0.6);
                cr.set_dash(&[3.0, 3.0], 0.0);
                cr.set_line_width(1.0);
                cr.rectangle(x0, y0 - fila * 0.4, (x1 - x0).max(3.0), fila * 0.8);
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
            }
            let y = self.y_de(n.destino(), lo, hi);
            let elegida = elegidas.contains(&i);
            // Color cálido: ámbar las notas como se cantaron, naranja las cambiadas, rojizo las elegidas.
            let (r, g, b) = if elegida { (0.86, 0.33, 0.13) } else if n.corregida() || movida_t { (0.93, 0.5, 0.2) } else { (0.96, 0.67, 0.33) };
            // Un píxel de aire a cada lado: dos notas pegadas se ven como dos.
            let (x0, x1) = if x1 - x0 > 6.0 { (x0 + 1.0, x1 - 1.0) } else { (x0, x1) };
            let ancho_n = (x1 - x0).max(3.0);
            // La nota con la forma de su volumen: más alta donde canta más fuerte (cada tramo del
            // original llevado a su lugar nuevo, si se corrió o alargó).
            let largo_t = (n.fin - n.inicio).max(1);
            let pasos = ((ancho_n / 2.0) as usize).clamp(2, 400);
            let medio_alto = |f: f64| {
                let k = n.inicio + ((f * largo_t as f64) as usize).min(largo_t - 1);
                let e = d.analisis.energia.get(k).copied().unwrap_or(0.0) / e_max;
                fila * (0.05 + 0.45 * (e.max(0.0).powf(0.6) as f64).min(1.0))
            };
            cr.new_path();
            for p in 0..=pasos {
                let f = p as f64 / pasos as f64;
                cr.line_to(x0 + f * ancho_n, y - medio_alto(f));
            }
            for p in (0..=pasos).rev() {
                let f = p as f64 / pasos as f64;
                cr.line_to(x0 + f * ancho_n, y + medio_alto(f));
            }
            cr.close_path();
            cr.set_source_rgba(r, g, b, 0.92);
            let _ = cr.fill_preserve();
            if elegida { cr.set_source_rgb(0.36, 0.1, 0.02) } else { cr.set_source_rgb(0.6, 0.33, 0.12) }
            cr.set_line_width(if elegida { 1.8 } else { 1.0 });
            let _ = cr.stroke();
            // Lo cambiado, arriba de la nota: tono siempre que esté elegida; volumen y formantes
            // siempre que no estén en cero (así se ve qué notas los tienen).
            let mut partes = vec![];
            if elegida && n.mover.abs() > 1e-3 {
                partes.push(format!("{:+.2}", n.mover));
            }
            // La herramienta elegida muestra su valor en las notas elegidas.
            let herr = self.herramienta.get();
            if elegida
                && let Some((v, ..)) = herr.valor(n)
                && !matches!(herr, Herramienta::Volumen | Herramienta::Formantes)
            {
                partes.push(herr.texto(v));
            }
            if n.ganancia.abs() > 0.05 {
                partes.push(format!("{:+.1} dB", n.ganancia));
            }
            if n.formante.abs() > 0.05 {
                partes.push(format!("F {:+.1}", n.formante));
            }
            if !partes.is_empty() {
                let texto = partes.join(" · ");
                let cabe = cr.text_extents(&texto).is_ok_and(|t| t.width() <= ancho_n + 4.0);
                if cabe || elegida {
                    cr.set_source_rgb(0.16, 0.18, 0.21);
                    cr.move_to(x0 + 2.0, y - fila * 0.4 - 3.0);
                    let _ = cr.show_text(&texto);
                } else {
                    // Notas cortas: un punto por lo cambiado (claro: volumen; violeta: formantes).
                    let mut px = x0 + 3.0;
                    for (hay, (r, g, b)) in [(n.ganancia.abs() > 0.05, (0.2, 0.22, 0.26)), (n.formante.abs() > 0.05, (0.48, 0.25, 0.78))] {
                        if hay {
                            cr.set_source_rgb(r, g, b);
                            cr.arc(px, y - fila * 0.4 - 4.0, 2.0, 0.0, std::f64::consts::TAU);
                            let _ = cr.fill();
                            px += 5.0;
                        }
                    }
                }
            }
        }
        let _ = cr.restore();
        drop(_t_sec);
        let _t_sec = crate::medir::Lapso::nuevo("matizar: recuadro");
        // Recuadro de selección.
        if let Some((x0, y0, x1, y1)) = self.marco.get() {
            cr.rectangle(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
            cr.set_source_rgba(0.12, 0.37, 0.75, 0.12);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.12, 0.37, 0.75, 0.8);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        }
    }
}
