//! El arreglo, dibujado a mano en un solo lienzo: cabeceras de pista, regla de compases, carriles,
//! regiones con su onda (de los picos precalculados del motor) y el loop. Se dibuja solo lo visible,
//! con desplazamiento y zoom propios, así no hay límite de tamaño por larga que sea la canción. El
//! cursor de reproducción es una línea aparte que se mueve sin volver a dibujar las ondas.
use crate::App;
use gtk::prelude::*;
use gtk::{cairo, gdk, glib};
use std::{
    cell::{Cell, RefCell},
    f64::consts::PI,
    rc::Rc,
    sync::atomic::Ordering::Relaxed,
};

/// Qué hace un arrastre con el puntero sobre una región.
#[derive(Clone, Copy, PartialEq)]
enum Modo {
    Mover,
    Inicio,
    Fin,
    /// Fundidos: desde las esquinas de arriba (la barra del título).
    FundidoEntrada,
    FundidoSalida,
    /// Estirar o encoger en el tiempo sin cambiar el tono, desde la esquina de abajo a la derecha.
    Estirar,
    /// Ganancia del clip: la línea de arriba, que se arrastra hacia arriba o abajo.
    Ganancia,
    /// Herramienta inteligente: la mitad de arriba marca un rango dentro de la región.
    Rango,
    /// Herramienta inteligente: la unión de esta región con la que le sigue; arrastrar hace un
    /// fundido cruzado entre las dos.
    Cruzado,
}

/// Rango de la línea de ganancia de los clips (dB): abajo del todo y arriba del todo.
const GAN_MIN: f64 = -48.0;
const GAN_MAX: f64 = 12.0;

/// Altura de la línea de ganancia de un clip (cuerpo desde `ry`, alto `rh`): 0 dB cerca de arriba.
fn y_ganancia(ry: f64, rh: f64, gain: f32) -> f64 {
    let db = if gain <= 0.0 { GAN_MIN } else { (20.0 * (gain as f64).log10()).clamp(GAN_MIN, GAN_MAX) };
    let t = (db - GAN_MIN) / (GAN_MAX - GAN_MIN);
    ry + rh - 5.0 - t * (rh - 24.0).max(4.0)
}

fn texto_db(gain: f32) -> String {
    if gain <= 0.0 { "−∞ dB".into() } else { format!("{:+.1} dB", 20.0 * gain.log10()) }
}

/// Arrastre en curso: la región (pista e índice), qué se hace y cómo estaba al empezar.
struct Arrastre {
    pista: usize,
    region: usize,
    modo: Modo,
    original: engine::Clip,
    y0: f64,
    /// La pista donde empezó (si la región pasa a otra, las del grupo vuelven a su lugar).
    pista0: usize,
    /// Regiones de las otras pistas del grupo que se editan junto con esta: (pista, índice, cómo
    /// estaban).
    vinculadas: Vec<(usize, usize, engine::Clip)>,
    /// Fundido cruzado: la región de la derecha (índice y cómo estaba).
    derecha: Option<(usize, engine::Clip)>,
}

/// Distancia (px) al borde de una región para recortarla en vez de moverla.
const BORDE: f64 = 5.0;

/// Ancho de la columna con el nombre y los controles de la pista.
pub const NOMBRE: f64 = 220.0;
/// Ancho de cada columna que se puede sumar a la derecha (inserts, envíos, entrada y salida).
const COLUMNA: f64 = 104.0;
/// Columnas de la cabecera (se eligen en Ver → Columnas de las pistas).
pub const COL_INS_AE: u8 = 1;
pub const COL_INS_FJ: u8 = 2;
pub const COL_ENV_AE: u8 = 4;
pub const COL_ENV_FJ: u8 = 8;
pub const COL_ES: u8 = 16;
pub const COLUMNAS_TODAS: [(u8, &str); 5] = [(COL_INS_AE, "Inserts A–E"), (COL_INS_FJ, "Inserts F–J"), (COL_ENV_AE, "Envíos A–E"), (COL_ENV_FJ, "Envíos F–J"), (COL_ES, "Entrada y salida")];

thread_local! {
    static COLUMNAS: Cell<u8> = const { Cell::new(0) };
}

/// Las columnas a la vista (máscara de `COL_*`).
pub fn columnas() -> u8 {
    COLUMNAS.with(|c| c.get())
}

/// Ancho total de las cabeceras: el nombre y las columnas a la vista. A partir de aquí va el tiempo.
pub fn cabecera() -> f64 {
    NOMBRE + COLUMNA * columnas().count_ones() as f64
}
/// Donde empiezan los botones R · FX · I · A · M · S de la cabecera (deja lugar al vúmetro).
const BOTONES: f64 = NOMBRE - 184.0;
/// Cajas de vista y modo de automatización en la cabecera: ancho total.
const CAJAS_ANCHO: f64 = 112.0;
/// Ancho de la franja del cursor de reproducción (la línea y su cabeza en la regla).
const ANCHO_CURSOR: i32 = 14;
/// Botón «Tomas» en la línea del tipo de la cabecera (x, ancho): hasta las cajas de vista.
const BOTON_TOMAS: (f64, f64) = (14.0, NOMBRE - 36.0 - CAJAS_ANCHO - 18.0);

/// Lado del botón que borra una toma (en su cabecera).
const BORRAR_TOMA: f64 = 16.0;

/// Alto de la regla de compases y de cada carril chico de arriba (acordes y tempo).
const ALTO_COMPASES: f64 = 26.0;
const CARRIL: f64 = 22.0;
/// Regla de minutos y segundos (bajo la de compases).
const Y_SEG: f64 = ALTO_COMPASES;
const Y_MARCAS: f64 = ALTO_COMPASES + CARRIL;
const Y_ACORDES: f64 = ALTO_COMPASES + 2.0 * CARRIL;
const Y_TEMPO: f64 = ALTO_COMPASES + 3.0 * CARRIL;
/// Donde empiezan las pistas: la regla y, debajo, los carriles de acordes y de tempo.
pub const REGLA: f64 = ALTO_COMPASES + 4.0 * CARRIL;

/// Automatización que se está editando: pista, punto que se arrastra (si hay) y último tiempo del
/// lápiz.
struct AutoArrastre {
    pista: usize,
    punto: Option<usize>,
    ultimo: Option<u64>,
}

pub struct Arreglo {
    pub raiz: gtk::Overlay,
    area: gtk::DrawingArea,
    /// Capa del cursor de reproducción: una línea que se redibuja sola (sin rehacer el arreglo ni
    /// recalcular la disposición), en cada cuadro de la pantalla.
    cursor: gtk::DrawingArea,
    /// X del cursor en la capa (negativo: no se ve).
    cursor_x: Cell<f64>,
    /// Si el cursor se está siguiendo cuadro a cuadro (solo mientras suena o cambia: quieto, no se
    /// piden cuadros y la interfaz no trabaja de más).
    siguiendo: Cell<bool>,
    /// Capa de los vúmetros de las pistas (se redibuja sola, sin repintar el arreglo).
    vus: gtk::DrawingArea,
    hadj: gtk::Adjustment,
    /// Píxeles por segundo, desplazamiento vertical y última x del mouse (para el zoom).
    pub zoom: Cell<f64>,
    offy: Cell<f64>,
    mouse_x: Cell<f64>,
    mouse_y: Cell<f64>,
    arrastre: RefCell<Option<Arrastre>>,
    auto: RefCell<Option<AutoArrastre>>,
    /// Arrastre en la regla: desde qué segundo (marca el rango del loop).
    regla: Cell<Option<f64>>,
    /// Rango elegido (segundos de inicio y fin, primera y última pista) y dónde empezó a marcarse.
    rango: Cell<Option<(f64, f64, usize, usize)>>,
    rango_ini: Cell<Option<(f64, usize)>>,
    /// Acorde que se arrastra: índice, si es desde el borde derecho (alargar) y cómo estaba.
    acorde_arr: RefCell<Option<(usize, bool, nucleo::acordes::Acorde)>>,
    /// Largo nuevo (frames) mientras se estira una región desde su esquina.
    estirado: Cell<Option<u64>>,
    /// La región bajo el mouse (muestra sus tiradores de fundido y de estirar).
    hover: Cell<Option<(usize, usize)>>,
    /// Teclas (Ctrl, Mayús) al presionar: para elegir varias pistas en las cabeceras.
    mods: Cell<gdk::ModifierType>,
    /// Marcador que se arrastra: índice y dónde estaba (segundos).
    marca_arr: Cell<Option<(usize, f64)>>,
    /// Fader de volumen de una cabecera que se arrastra: pista y posición al empezar.
    fader_arr: Cell<Option<(usize, f32)>>,
    /// Nivel de un envío que se arrastra en su columna: pista, envío y posición al empezar.
    envio_arr: Cell<Option<(usize, usize, f32)>>,
    /// La barra de desplazamiento de abajo (empieza donde terminan las cabeceras).
    barra: gtk::Scrollbar,
    /// Alto de una pista que se está estirando desde su borde de abajo: pista y alto al empezar.
    alto_arr: Cell<Option<(usize, f32)>>,
    /// Pista que se arrastra desde su cabecera para reordenar, y antes de cuál quedaría.
    pista_arr: Cell<Option<usize>>,
    pista_dest: Cell<Option<usize>>,
    /// Pico de cada vúmetro (cae despacio).
    picos: RefCell<Vec<f64>>,
    /// Etiquetas de grupo dibujadas: (x0, y0, x1, y1, primera pista del grupo), para el clic.
    etiquetas_grupo: RefCell<Vec<(f64, f64, f64, f64, usize)>>,
    /// Video que se arrastra: pista y segundo en que empezaba.
    video_arr: Cell<Option<(usize, f64)>>,
    /// Miniaturas de video ya cargadas (para la tira de fotogramas).
    miniaturas: RefCell<std::collections::HashMap<std::path::PathBuf, cairo::ImageSurface>>,
    /// Comping: el arrastre en un carril de tomas (pista, toma, tiempo donde empezó) y el tramo
    /// marcado (pista, toma, desde, hasta en segundos).
    comp_arr: Cell<Option<(usize, usize, f64)>>,
    comp_sel: Cell<Option<(usize, usize, f64, f64)>>,
    e: Rc<App>,
}

fn rgb(c: u32) -> (f64, f64, f64) {
    (((c >> 16) & 255) as f64 / 255.0, ((c >> 8) & 255) as f64 / 255.0, (c & 255) as f64 / 255.0)
}

fn redondeado(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64, negrita: bool) {
    cr.select_font_face("Rubik", cairo::FontSlant::Normal, if negrita { cairo::FontWeight::Bold } else { cairo::FontWeight::Normal });
    cr.set_font_size(tam);
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

impl Arreglo {
    pub fn new(e: Rc<App>) -> Rc<Self> {
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_vexpand(true);
        area.set_focusable(true);
        let hadj = gtk::Adjustment::new(0.0, 0.0, 1.0, 40.0, 400.0, 1.0);
        let barra = gtk::Scrollbar::new(gtk::Orientation::Horizontal, Some(&hadj));
        // QUANTUM_COLUMNAS (pruebas) elige las columnas sin tocar los ajustes guardados.
        let cols = std::env::var("QUANTUM_COLUMNAS").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| nucleo::proyecto::Ajustes::cargar().columnas_pista);
        COLUMNAS.with(|c| c.set(cols));
        barra.set_margin_start(cabecera() as i32);
        let columna = gtk::Box::new(gtk::Orientation::Vertical, 0);
        columna.append(&area);
        columna.append(&barra);
        let raiz = gtk::Overlay::new();
        raiz.set_child(Some(&columna));
        raiz.add_css_class("arreglo");
        // El cursor es una franja angosta que se corre (no una capa del ancho de la ventana que se
        // vuelve a pintar entera en cada cuadro: maximizada en una pantalla ancha, eso trababa todo).
        let cursor = gtk::DrawingArea::new();
        cursor.set_content_width(ANCHO_CURSOR);
        cursor.set_hexpand(false);
        cursor.set_halign(gtk::Align::Start);
        cursor.set_vexpand(true);
        cursor.set_valign(gtk::Align::Fill);
        cursor.set_visible(false);
        cursor.set_can_target(false);
        cursor.set_margin_bottom(14);
        raiz.add_overlay(&cursor);
        let vus = gtk::DrawingArea::new();
        vus.set_size_request(NOMBRE as i32, -1);
        vus.set_halign(gtk::Align::Start);
        vus.set_valign(gtk::Align::Fill);
        vus.set_margin_start(0);
        vus.set_margin_bottom(14);
        vus.set_can_target(false);
        raiz.add_overlay(&vus);
        // Abajo a la derecha: una barrita vertical que cambia el alto de todas las pistas a la vez
        // (más alto, ondas más grandes y más controles a la vista).
        let alto_todas = gtk::Scale::with_range(gtk::Orientation::Vertical, nucleo::pista::ALTO_MIN as f64, nucleo::pista::ALTO_MAX as f64, 4.0);
        alto_todas.set_inverted(true);
        alto_todas.set_draw_value(false);
        alto_todas.set_value(nucleo::pista::ALTO_PISTA as f64);
        alto_todas.set_size_request(-1, 110);
        alto_todas.set_halign(gtk::Align::End);
        alto_todas.set_valign(gtk::Align::End);
        alto_todas.set_margin_end(4);
        alto_todas.set_margin_bottom(20);
        alto_todas.add_css_class("alto-todas");
        alto_todas.set_tooltip_text(Some("Alto de todas las pistas (arriba: más altas)"));
        raiz.add_overlay(&alto_todas);
        let a = Rc::new(Self { raiz, area, cursor, cursor_x: Cell::new(-1.0), siguiendo: Cell::new(false), vus, hadj, zoom: Cell::new(40.0), offy: Cell::new(0.0), mouse_x: Cell::new(0.0), mouse_y: Cell::new(0.0), arrastre: RefCell::new(None), auto: RefCell::new(None), regla: Cell::new(None), rango: Cell::new(None), rango_ini: Cell::new(None), acorde_arr: RefCell::new(None), estirado: Cell::new(None), hover: Cell::new(None), mods: Cell::new(gdk::ModifierType::empty()), marca_arr: Cell::new(None), fader_arr: Cell::new(None), envio_arr: Cell::new(None), barra: barra.clone(), alto_arr: Cell::new(None), pista_arr: Cell::new(None), pista_dest: Cell::new(None), picos: RefCell::new(vec![]), etiquetas_grupo: RefCell::new(vec![]), video_arr: Cell::new(None), miniaturas: RefCell::new(Default::default()), comp_arr: Cell::new(None), comp_sel: Cell::new(None), e });
        Self::conectar(&a);
        {
            let w = Rc::downgrade(&a);
            alto_todas.connect_value_changed(move |s| {
                if let Some(a) = w.upgrade() {
                    a.alto_todas(s.value() as f32);
                }
            });
        }
        a
    }

    fn conectar(a: &Rc<Self>) {
        // Cursor de reproducción: su capa se dibuja sola; se mueve con cada cuadro de la pantalla
        // (fluido, al ritmo del monitor).
        let w = Rc::downgrade(a);
        a.cursor.set_draw_func(move |_, cr, _, alto| {
            if w.upgrade().is_none() {
                return;
            }
            let x = (ANCHO_CURSOR / 2) as f64;
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
            cr.rectangle(x + 1.0, 0.0, 1.0, alto as f64);
            let _ = cr.fill();
            cr.set_source_rgb(0.97, 0.97, 0.97);
            cr.rectangle(x - 0.5, 0.0, 1.6, alto as f64);
            let _ = cr.fill();
            // Cabeza en la regla.
            cr.move_to(x - 5.0, 0.0);
            cr.line_to(x + 5.5, 0.0);
            cr.line_to(x + 0.3, 7.0);
            cr.close_path();
            let _ = cr.fill();
        });
        a.despertar();
        let w = Rc::downgrade(a);
        a.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(a) = w.upgrade() {
                crate::medir::tiempo("arreglo", || a.dibujar(cr, ancho as f64, alto as f64));
                a.vus.queue_draw();
            }
        });
        // Clic derecho sobre una región: su menú de ediciones.
        let derecho = gtk::GestureClick::new();
        derecho.set_button(3);
        let w = Rc::downgrade(a);
        derecho.connect_pressed(move |_, _, x, y| {
            let Some(a) = w.upgrade() else { return };
            // Clic derecho en la regla o sobre el rango elegido: loop y rango.
            let en_rango = a.rango.get().is_some_and(|(ta, tb, k0, k1)| {
                let t = a.tiempo_en(x);
                x > cabecera() && y > REGLA && t >= ta && t <= tb && a.pista_en(y).is_some_and(|(k, _, _)| k >= k0 && k <= k1)
            });
            if (x > cabecera() && y < Y_MARCAS) || en_rango {
                a.menu_loop(x, y);
                return;
            }
            // Clic derecho sobre una carpeta: su menú.
            if let Some((c, _)) = a.carpeta_en(y) {
                Self::menu_carpeta(&a, c, x, y);
                return;
            }
            // Clic derecho sobre un marcador: su menú (nombre, color, borrar).
            if x > cabecera() && (Y_MARCAS..Y_ACORDES).contains(&y)
                && let Some(i) = a.marca_en(x)
            {
                Self::menu_marca(&a, i, x);
                return;
            }
            // Clic derecho sobre un acorde: borrarlo.
            if x > cabecera() && (Y_ACORDES..Y_TEMPO).contains(&y)
                && let Some((i, _)) = a.acorde_en(x)
            {
                a.e.paso(false);
                a.e.acordes.borrow_mut().remove(i);
                a.e.cambios.set(true);
                a.area.queue_draw();
                return;
            }
            if let Some((k, t, _)) = a.toma_en(y) {
                a.e.elegida.set(Some(k));
                Self::menu_toma(&a, k, t, x, y);
                return;
            }
            if x > cabecera() && y > REGLA
                && let Some((k, j, _)) = a.region_en(x, y)
            {
                a.e.elegida.set(Some(k));
                a.e.region.set(Some((k, j)));
                a.area.queue_draw();
                crate::region_ui::menu(&a.e, k, j, &a.area, x, y);
                return;
            }
            // Un envío en su columna: su menú.
            if let Some((k, y0, h)) = a.pista_en(y).filter(|_| x >= NOMBRE && x < cabecera())
                && let Some((c, i)) = Self::ranura_columna(y0, h, x, y)
                && c & (COL_ENV_AE | COL_ENV_FJ) != 0
                && a.e.pistas.borrow().get(k).is_some_and(|p| i < p.envios.len())
            {
                crate::mixer::menu_envio(&a.e, &a.area, k, i, x, y);
                return;
            }
            // En la cabecera de una pista o en un lugar vacío de su carril: el menú de la pista;
            // debajo de la última pista: agregar pistas y más.
            if y > REGLA
                && let Some((k, _, _)) = a.pista_en(y)
            {
                Self::menu_pista(&a, k, x, y);
                return;
            }
            if y > REGLA {
                a.menu_pistas(x, y);
            }
        });
        a.area.add_controller(derecho);
        // Doble clic sobre el nombre de la pista: cambiarle el nombre.
        let doble = gtk::GestureClick::new();
        let w = Rc::downgrade(a);
        doble.connect_pressed(move |_, n, x, y| {
            let Some(a) = w.upgrade() else { return };
            // Doble clic en la regla, dentro del loop: quitarlo.
            // Doble clic en el fader de una cabecera: 0 dB.
            if n == 2
                && let Some(k) = a.en_fader(x, y)
            {
                if let Some(p) = a.e.pistas.borrow().get(k) {
                    p.params.gain.set(1.0);
                }
                a.e.cambios.set(true);
                a.vus.queue_draw();
                return;
            }
            // Doble clic en el nombre de una carpeta: cambiarlo.
            if n == 2 && x > 28.0 && x < cabecera()
                && let Some((c, _)) = a.carpeta_en(y)
            {
                a.renombrar_carpeta(c, x, y);
                return;
            }
            // Doble clic en el carril de marcadores: ponerle nombre o agregar uno ahí.
            if n == 2 && x > cabecera() && (Y_MARCAS..Y_ACORDES).contains(&y) {
                match a.marca_en(x) {
                    Some(i) => a.renombrar_marca(i, x),
                    None => {
                        let t = a.ajustar(a.tiempo_en(x));
                        a.e.paso(false);
                        let n = a.e.marcadores.borrow().len() + 1;
                        a.e.marcadores.borrow_mut().push((t, format!("Marca {n}")));
                        a.e.marcadores.borrow_mut().sort_by(|p, q| p.0.total_cmp(&q.0));
                        a.e.cambios.set(true);
                        a.area.queue_draw();
                        if let Some(i) = a.e.marcadores.borrow().iter().position(|m| m.0 == t) {
                            a.renombrar_marca(i, x);
                        }
                    }
                }
                return;
            }
            // Doble clic en el carril de acordes: editar el acorde o agregar uno (el que sugiere el
            // asistente) en ese compás.
            if n == 2 && x > cabecera() && (Y_ACORDES..Y_TEMPO).contains(&y) {
                match a.acorde_en(x) {
                    Some((i, _)) => a.editar_acorde(i, x),
                    None => a.nuevo_acorde(x),
                }
                return;
            }
            // Doble clic en el carril de tempo: escribir el tempo.
            if n == 2 && x > cabecera() && (Y_TEMPO..REGLA).contains(&y) {
                a.editar_tempo(x);
                return;
            }
            if n == 2 && y < Y_MARCAS && x > cabecera()
                && let Some(m) = &a.e.motor
            {
                let t = a.tiempo_en(x) * a.sr();
                if (m.motor.loop_start.load(Relaxed) as f64..=m.motor.loop_end.load(Relaxed) as f64).contains(&t) {
                    let _ = a.area.activate_action("app.quitar-loop", None);
                }
                return;
            }
            // Doble clic en una región MIDI: elegirla y abrir el piano roll.
            if n == 2 && x > cabecera()
                && let Some((k, j, _)) = a.region_en(x, y)
                && a.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).is_some_and(|c| c.notes().is_some())
            {
                a.e.region.set(Some((k, j)));
                a.area.queue_draw();
                let _ = a.area.activate_action("app.abrir-editor", None);
                return;
            }
            // Doble clic en la línea de ganancia de un clip: 0 dB.
            if n == 2 && x > cabecera()
                && let Some((k, j, Modo::Ganancia)) = a.region_en(x, y)
            {
                a.e.paso(false);
                if let Some(c) = a.e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
                    c.gain = 1.0;
                }
                a.e.cambios.set(true);
                a.e.reconstruir();
                a.area.queue_draw();
                return;
            }
            // Doble clic en la región de una pista de video: el visor.
            if n == 2 && x > cabecera()
                && let Some((k, _, _)) = a.pista_en(y)
                && a.e.video_de(k).is_some()
            {
                a.e.abrir_visor();
                return;
            }
            // Doble clic en una región de audio: el editor de audio.
            if n == 2 && x > cabecera()
                && let Some((k, j, _)) = a.region_en(x, y)
                && a.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).is_some_and(|c| c.buf().is_some())
            {
                a.e.region.set(Some((k, j)));
                a.area.queue_draw();
                let _ = a.area.activate_action("app.abrir-editor-audio", None);
                return;
            }
            // Doble clic en un lugar vacío de una pista de instrumento: región MIDI nueva de un compás.
            if n == 2 && x > cabecera() && y > REGLA
                && let Some((k, _, _)) = a.pista_en(y)
                && a.e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento)
            {
                let (nm, d) = a.e.metrica.get();
                let compas = 60.0 / a.e.bpm.get() as f64 * 4.0 / d as f64 * nm as f64 * a.sr();
                let inicio = ((a.tiempo_en(x) * a.sr() / compas).floor() * compas) as u64;
                a.e.paso(false);
                let j = {
                    let mut pistas = a.e.pistas.borrow_mut();
                    let p = &mut pistas[k];
                    p.clips.push(engine::Clip::new(engine::Source::Midi(std::sync::Arc::new(vec![])), inicio, compas as u64));
                    p.clips.sort_by_key(|c| c.start);
                    p.clips.iter().position(|c| c.start == inicio && c.notes().is_some_and(|n| n.is_empty())).unwrap_or(0)
                };
                a.e.region.set(Some((k, j)));
                a.e.cambios.set(true);
                a.e.reconstruir();
                a.area.queue_draw();
                let _ = a.area.activate_action("app.abrir-editor", None);
                return;
            }
            if n == 2 && x < cabecera() && y > REGLA
                && let Some((_, y0, _)) = a.pista_en(y)
                && y < y0 + 34.0
            {
                let _ = a.area.activate_action("app.renombrar", None);
                return;
            }
            // Doble clic debajo de la última pista (cabeceras o carriles): pista de audio nueva.
            if n == 2 && y > REGLA && a.pista_en(y).is_none() && a.carpeta_en(y).is_none() && a.toma_en(y).is_none() {
                let _ = a.area.activate_action("app.nueva-audio", None);
            }
        });
        a.area.add_controller(doble);
        let w = Rc::downgrade(a);
        a.vus.set_draw_func(move |_, cr, _, alto| {
            if let Some(a) = w.upgrade() {
                crate::medir::tiempo("vúmetros", || a.dibujar_vus(cr, alto as f64));
            }
        });
        let w = Rc::downgrade(a);
        a.hadj.connect_value_changed(move |_| {
            if let Some(a) = w.upgrade() {
                a.area.queue_draw();
            }
        });
        let w = Rc::downgrade(a);
        a.area.connect_resize(move |_, _, _| {
            if let Some(a) = w.upgrade() {
                a.actualizar_rango();
            }
        });
        // Mouse: la x para el zoom.
        let mov = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(a);
        mov.connect_motion(move |_, x, y| {
            if let Some(a) = w.upgrade() {
                a.mouse_x.set(x);
                a.mouse_y.set(y);
            }
        });
        a.area.add_controller(mov);
        // Rueda: vertical; Mayús (o rueda horizontal): de lado; Ctrl: zoom donde está el mouse.
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let w = Rc::downgrade(a);
        rueda.connect_scroll(move |c, dx, dy| {
            let Some(a) = w.upgrade() else { return glib::Propagation::Proceed };
            let m = c.current_event_state();
            // Rueda sobre el carril de tempo: ±1 BPM (Mayús: ±10).
            if a.mouse_x.get() > cabecera() && (Y_TEMPO..REGLA).contains(&a.mouse_y.get()) {
                let paso = if m.contains(gdk::ModifierType::SHIFT_MASK) { 10.0 } else { 1.0 };
                a.e.paso(true);
                a.e.poner_tempo(a.e.bpm.get() + if dy < 0.0 { paso } else { -paso });
                a.area.queue_draw();
                return glib::Propagation::Stop;
            }
            // Alt+rueda: alto de la pista bajo el mouse; si está entre las elegidas, de todas las
            // elegidas. Sin pistas elegidas cambian todas juntas (quedan iguales).
            if m.contains(gdk::ModifierType::ALT_MASK) {
                let d = if dy < 0.0 { 8.0 } else { -8.0 };
                // Sobre un carril de tomas: el alto de los carriles de esa pista.
                if let Some((k, _, _)) = a.toma_en(a.mouse_y.get()) {
                    let h = a.e.pistas.borrow().get(k).map_or(nucleo::pista::ALTO_TOMA, |p| p.alto_toma);
                    a.alto_tomas(k, h + d / 2.0);
                    return glib::Propagation::Stop;
                }
                if let Some((k, _, _)) = a.pista_en(a.mouse_y.get()) {
                    let mut pistas = a.e.pistas.borrow_mut();
                    let alguna = pistas.iter().any(|p| p.marcada);
                    let nuevo = (pistas[k].alto + d).clamp(nucleo::pista::ALTO_MIN, nucleo::pista::ALTO_MAX);
                    let solo_marcadas = alguna && pistas[k].marcada;
                    for (i, p) in pistas.iter_mut().enumerate() {
                        // Elegidas (si la del mouse es una de ellas), todas (si no hay elegidas) o solo esa.
                        let cambia = if solo_marcadas { p.marcada } else if !alguna { true } else { i == k };
                        if cambia {
                            p.alto = nuevo;
                        }
                    }
                    drop(pistas);
                    a.e.cambios.set(true);
                    a.area.queue_draw();
                }
                return glib::Propagation::Stop;
            }
            if m.contains(gdk::ModifierType::CONTROL_MASK) && a.mouse_x.get() < cabecera() {
                // Ctrl+rueda sobre las cabeceras: alto de esa pista (con Mayús, de todas).
                let d = if dy < 0.0 { 12.0 } else { -12.0 };
                let todas = m.contains(gdk::ModifierType::SHIFT_MASK);
                let k = a.pista_en(a.mouse_y.get()).map(|(k, _, _)| k);
                for (i, p) in a.e.pistas.borrow_mut().iter_mut().enumerate() {
                    if todas || Some(i) == k {
                        p.alto = (p.alto + d as f32).clamp(nucleo::pista::ALTO_MIN, nucleo::pista::ALTO_MAX);
                    }
                }
                a.e.cambios.set(true);
                a.area.queue_draw();
            } else if m.contains(gdk::ModifierType::CONTROL_MASK) {
                a.zoom_por(if dy < 0.0 { 1.25 } else { 0.8 }, Some(a.mouse_x.get()));
            } else if m.contains(gdk::ModifierType::SHIFT_MASK) || dx.abs() > dy.abs() {
                let d = if dx.abs() > dy.abs() { dx } else { dy };
                a.hadj.set_value(a.hadj.value() + d * 60.0);
            } else {
                let total = nucleo::pista::alto_total(&a.e.pistas.borrow(), &a.e.carpetas.borrow()) + nucleo::pista::fijas(&a.e.pistas.borrow()).1;
                let max = (total - (a.area.height() as f64 - REGLA) + 40.0).max(0.0);
                a.offy.set((a.offy.get() + dy * 40.0).clamp(0.0, max));
                a.area.queue_draw();
            }
            glib::Propagation::Stop
        });
        a.area.add_controller(rueda);
        // Presionar y arrastrar: en la regla lleva el cursor; en una cabecera elige la pista (o M /
        // S); sobre una región actúa la herramienta (puntero: mover o recortar desde un borde;
        // cuchilla: dividir; goma: borrar; silenciar); en un lugar vacío elige la pista y lleva el
        // cursor.
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(a);
        gesto.connect_drag_begin(move |g, x, y| {
            if let Some(a) = w.upgrade() {
                a.area.grab_focus();
                a.mods.set(g.current_event_state());
                a.presionar(x, y);
            }
        });
        let w = Rc::downgrade(a);
        gesto.connect_drag_update(move |g, dx, dy| {
            if let Some(a) = w.upgrade() {
                let (x0, y0) = g.start_point().unwrap_or((0.0, 0.0));
                // En la regla: arrastrar marca el rango del loop (con imán a la rejilla).
                if let Some(t0) = a.regla.get() {
                    if dx.abs() > 4.0 {
                        a.marcar_loop(t0, a.tiempo_en(x0 + dx));
                    }
                    return;
                }
                if let Some((k, t0)) = a.video_arr.get() {
                    let nuevo = a.ajustar((t0 + dx / a.zoom.get()).max(0.0));
                    if let Some(o) = a.e.pistas.borrow_mut().get_mut(k).and_then(|p| p.original.as_mut()) {
                        o.video_start = nuevo;
                    }
                    a.e.cambios.set(true);
                    a.area.queue_draw();
                    return;
                }
                if let Some((k, alto0)) = a.alto_arr.get() {
                    let nuevo = (alto0 + dy as f32).clamp(nucleo::pista::ALTO_MIN, nucleo::pista::ALTO_MAX);
                    if let Some(p) = a.e.pistas.borrow_mut().get_mut(k) {
                        p.alto = nuevo;
                    }
                    a.e.cambios.set(true);
                    a.actualizar_rango();
                    return;
                }
                if a.pista_arr.get().is_some() {
                    if dy.abs() > 6.0 {
                        let y = y0 + dy;
                        let n = a.e.pistas.borrow().len();
                        let destino = match a.pista_en(y.max(REGLA)) {
                            Some((kk, yy, hh)) => if y < yy + hh / 2.0 { kk } else { kk + 1 },
                            None => n,
                        };
                        a.pista_dest.set(Some(destino));
                        a.area.queue_draw();
                    }
                    return;
                }
                if let Some((k, i, p0)) = a.envio_arr.get() {
                    let pos = (p0 + dx as f32 / (COLUMNA - 24.0) as f32).clamp(0.0, 1.0);
                    if let Some(e) = a.e.pistas.borrow_mut().get_mut(k).and_then(|p| p.envios.get_mut(i)) {
                        e.1 = engine::fader_gain(pos);
                    }
                    a.e.cambios.set(true);
                    a.area.queue_draw();
                    return;
                }
                if let Some((k, p0)) = a.fader_arr.get() {
                    let pos = (p0 + dx as f32 / (NOMBRE - 56.0 - 34.0) as f32).clamp(0.0, 1.0);
                    let pistas = a.e.pistas.borrow();
                    // En un grupo, las demás se mueven lo mismo (en la escala del fader).
                    let delta = pos - engine::fader_pos(pistas[k].params.gain.get());
                    for i in a.e.grupo_de(k).into_iter().filter(|&i| i != k) {
                        if let Some(q) = pistas.get(i) {
                            q.params.gain.set(engine::fader_gain((engine::fader_pos(q.params.gain.get()) + delta).clamp(0.0, 1.0)));
                        }
                    }
                    pistas[k].params.gain.set(engine::fader_gain(pos));
                    drop(pistas);
                    a.e.cambios.set(true);
                    a.vus.queue_draw();
                    return;
                }
                if a.arrastrar_acorde(dx) || a.arrastrar_marca(dx) {
                    return;
                }
                if let Some((k, t, t0)) = a.comp_arr.get() {
                    let t1 = a.tiempo_en(x0 + dx);
                    let (ta, tb) = (a.ajustar(t0.min(t1)), a.ajustar(t0.max(t1)));
                    a.comp_sel.set((tb > ta).then_some((k, t, ta, tb)));
                    a.area.queue_draw();
                    return;
                }
                // En un lugar vacío: marcar un rango (tiempo y pistas), que se ve en azul.
                if let Some((t0, k0)) = a.rango_ini.get() {
                    if dx.abs() > 4.0 || a.rango.get().is_some() {
                        let n = a.e.pistas.borrow().len();
                        let k1 = a.pista_en((y0 + dy).max(REGLA)).map_or(n.saturating_sub(1), |(k, _, _)| k);
                        let t1 = a.tiempo_en(x0 + dx);
                        let (ta, tb) = (a.ajustar(t0.min(t1)), a.ajustar(t0.max(t1)));
                        a.rango.set((tb > ta).then_some((ta, tb, k0.min(k1), k0.max(k1))));
                        a.area.queue_draw();
                    }
                    return;
                }
                if !a.arrastrar_auto(x0 + dx, y0 + dy) {
                    a.arrastrar(dx, dy);
                }
            }
        });
        let w = Rc::downgrade(a);
        gesto.connect_drag_end(move |_, _, _| {
            let Some(a) = w.upgrade() else { return };
            a.regla.set(None);
            a.rango_ini.set(None);
            a.video_arr.set(None);
            if a.alto_arr.take().is_some() {
                a.area.queue_draw();
                return;
            }
            if let Some(k) = a.pista_arr.take() {
                if let Some(d) = a.pista_dest.take() {
                    a.reordenar(k, d);
                }
                a.area.queue_draw();
                return;
            }
            // Comping: el tramo marcado en una toma pasa a la pista.
            if a.comp_arr.take().is_some() {
                if let Some((k, t, ta, tb)) = a.comp_sel.take() {
                    a.usar_toma(k, t, Some((ta, tb)));
                }
                a.area.queue_draw();
                return;
            }
            if a.envio_arr.take().is_some() {
                a.e.reconstruir();
            }
            if a.fader_arr.take().is_some() {
                let f = a.e.al_cambiar.borrow().clone();
                if let Some(f) = f {
                    f();
                }
            }
            if a.marca_arr.take().is_some() {
                a.e.marcadores.borrow_mut().sort_by(|p, q| p.0.total_cmp(&q.0));
                a.e.cambios.set(true);
            }
            if a.acorde_arr.borrow_mut().take().is_some() {
                a.e.acordes.borrow_mut().sort_by(|x, y| x.inicio.total_cmp(&y.inicio));
                a.e.cambios.set(true);
                a.area.queue_draw();
            }
            // Estirar desde la esquina: se procesa al soltar (sin cambiar el tono).
            let estirada = a.arrastre.borrow().as_ref().filter(|r| r.modo == Modo::Estirar).map(|r| (r.pista, r.region, r.original.len, r.vinculadas.iter().map(|v| (v.0, v.1)).collect::<Vec<_>>()));
            if let Some((k, j, largo, vinculadas)) = estirada {
                a.arrastre.borrow_mut().take();
                if let Some(nuevo) = a.estirado.take()
                    && nuevo != largo
                {
                    let velocidad = largo as f64 / nuevo.max(1) as f64 * 100.0;
                    // Esta y las del grupo que empiezan con ella.
                    for (i, jj) in std::iter::once((k, j)).chain(vinculadas) {
                        crate::region_ui::procesar(&a.e, i, jj, nucleo::edicion::Proceso::Velocidad(velocidad as f32));
                    }
                }
                a.area.queue_draw();
                return;
            }
            let soltada = a.arrastre.borrow_mut().take();
            if let Some(r) = &soltada {
                a.barajar_al_soltar(r);
                // Spot: al soltar (o con un clic) una región, se escribe su inicio exacto.
                if a.e.modo_edicion.get() == nucleo::barajar::ModoEdicion::Spot && r.modo == Modo::Mover {
                    let (x, y) = (a.mouse_x.get(), a.mouse_y.get());
                    let (k, j) = (r.pista, r.region);
                    a.e.reconstruir();
                    a.spot(k, j, x, y);
                    return;
                }
            }
            let region = soltada.is_some();
            let auto = a.auto.borrow_mut().take().is_some();
            if region || auto {
                a.e.reconstruir();
                a.actualizar_rango();
            }
        });
        a.area.add_controller(gesto);
        // Al pasar sobre el borde de una región con el puntero: cursor de recortar.
        let mov2 = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(a);
        mov2.connect_motion(move |_, x, y| {
            let Some(a) = w.upgrade() else { return };
            let bajo = a.region_en(x, y);
            let hover = bajo.map(|(k, j, _)| (k, j));
            if hover != a.hover.get() {
                a.hover.set(hover);
                a.area.queue_draw();
            }
            if let Some((_, y0, h)) = a.pista_en(y)
                && y >= y0 + h - 5.0
            {
                a.area.set_cursor_from_name(Some("row-resize"));
                return;
            }
            if x > cabecera() && (Y_ACORDES..Y_TEMPO).contains(&y) {
                a.area.set_cursor_from_name(Some(match a.acorde_en(x) {
                    Some((_, true)) => "col-resize",
                    Some(_) => "default",
                    None => "default",
                }));
                return;
            }
            let nombre = match (a.e.herramienta.get(), bajo) {
                (0, Some((_, _, Modo::Rango))) => "text",
                (0, Some((_, _, Modo::Cruzado))) => "ew-resize",
                (0, Some((_, _, Modo::Estirar))) => "se-resize",
                (0, Some((_, _, Modo::Ganancia))) => "ns-resize",
                (0, Some((_, _, Modo::FundidoEntrada | Modo::FundidoSalida))) => "e-resize",
                (0, Some((_, _, m))) if m != Modo::Mover => "col-resize",
                (0, Some(_)) => "default",
                (1, Some(_)) => "crosshair",
                (2 | 3, Some(_)) => "pointer",
                _ => "default",
            };
            a.area.set_cursor_from_name(Some(nombre));
        });
        a.area.add_controller(mov2);
        // Esc: suelta el rango y la región elegidos.
        let teclas = gtk::EventControllerKey::new();
        let w = Rc::downgrade(a);
        teclas.connect_key_pressed(move |_, tecla, _, _| {
            let Some(a) = w.upgrade() else { return glib::Propagation::Proceed };
            if tecla == gdk::Key::Escape && (a.rango.get().is_some() || a.e.region.get().is_some()) {
                a.rango.set(None);
                a.e.region.set(None);
                a.area.queue_draw();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        a.area.add_controller(teclas);
        // Ayudas cortas al pasar el mouse por los botones, la regla, los carriles y los tiradores.
        a.area.set_has_tooltip(true);
        let w = Rc::downgrade(a);
        a.area.connect_query_tooltip(move |_, x, y, _, tip| {
            let Some(a) = w.upgrade() else { return false };
            let Some(t) = a.ayuda_en(x as f64, y as f64) else { return false };
            tip.set_text(Some(&t));
            // Una zona chica, así la ayuda cambia al moverse a otro botón.
            tip.set_tip_area(&gdk::Rectangle::new(x - 4, y - 4, 8, 8));
            true
        });
    }

    /// La pista bajo la y: índice, y de arriba y alto (cada pista tiene su alto).
    fn pista_en(&self, y: f64) -> Option<(usize, f64, f64)> {
        if y < REGLA {
            return None;
        }
        let pistas = self.e.pistas.borrow();
        let (filas, _, fijo) = self.pantalla(&pistas, &self.e.carpetas.borrow());
        filas.into_iter().enumerate().find_map(|(k, (y0, h))| {
            // Bajo la zona fija solo se ven las que se desplazan.
            let en_zona = pistas[k].fijada || y >= REGLA + fijo;
            (h > 0.0 && en_zona && y >= y0 && y < y0 + h).then_some((k, y0, h))
        })
    }

    /// Posiciones en la pantalla: por pista (y, alto visible), las filas de carpeta (carpeta, y) y
    /// el alto de la zona de las fijadas (justo bajo la regla; no se desplaza).
    fn pantalla(&self, pistas: &[nucleo::pista::Pista], carpetas: &[nucleo::pista::Carpeta]) -> (Vec<(f64, f64)>, Vec<(usize, f64)>, f64) {
        let (filas, cabeceras) = nucleo::pista::disposicion(pistas, carpetas);
        let (fijas, alto_fijo) = nucleo::pista::fijas(pistas);
        let base = REGLA + alto_fijo - self.offy.get();
        let mut v: Vec<(f64, f64)> = filas.iter().map(|&(y, h)| (base + y, h)).collect();
        for (k, y, h) in fijas {
            v[k] = (REGLA + y, h);
        }
        (v, cabeceras.into_iter().map(|(c, y)| (c, base + y)).collect(), alto_fijo)
    }

    /// El carril de tomas bajo la y: pista, toma y la y de arriba del carril.
    fn toma_en(&self, y: f64) -> Option<(usize, usize, f64)> {
        if y < REGLA {
            return None;
        }
        let pistas = self.e.pistas.borrow();
        let (filas, _, fijo) = self.pantalla(&pistas, &self.e.carpetas.borrow());
        filas.iter().enumerate().find_map(|(k, &(y0, h))| {
            let p = &pistas[k];
            let alto = p.alto_toma as f64;
            if h <= 0.0 || !p.tomas_visibles || (!p.fijada && y < REGLA + fijo) {
                return None;
            }
            let base = y0 + h;
            (y >= base && y < base + alto * p.tomas.len() as f64).then(|| {
                let t = ((y - base) / alto) as usize;
                (k, t, base + t as f64 * alto)
            })
        })
    }

    /// Clic en un carril de tomas: en su etiqueta (a la izquierda), usar la toma entera; en el resto,
    /// arrastrar marca el tramo que pasa a la pista.
    fn presionar_toma(&self, k: usize, t: usize, x: f64, _dy: f64) {
        self.e.elegida.set(Some(k));
        if x >= cabecera() - BORRAR_TOMA - 6.0 && x < cabecera() - 6.0 {
            self.borrar_toma(k, Some(t));
            return;
        }
        if x < cabecera() {
            self.usar_toma(k, t, None);
            return;
        }
        self.comp_arr.set(Some((k, t, self.tiempo_en(x))));
        self.comp_sel.set(None);
    }

    /// Vista de la pista: forma de onda (o notas) o una curva de automatización.
    fn menu_vista(&self, k: usize, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let e = self.e.clone();
        let area = self.area.clone();
        let poner = move |visible: bool, param: u8| {
            let (e, area) = (e.clone(), area.clone());
            move || {
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.auto_visible = visible;
                    if visible {
                        p.auto_param = param;
                    }
                }
                area.queue_draw();
            }
        };
        let es_midi = self.e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento);
        mostrar(&self.area, x, y, vec![
            Item::Titulo("Vista de la pista".into()),
            opcion("view-list-symbolic", if es_midi { "Notas" } else { "Forma de onda" }, "", poner(false, 0)),
            opcion("audio-volume-high-symbolic", "Volumen", "", poner(true, 0)),
            opcion("object-flip-horizontal-symbolic", "Panorama", "", poner(true, 1)),
        ]);
    }

    /// Modo de automatización de la pista (Leer, Touch, Latch, Escribir, Trim, Apagada).
    fn menu_modo_auto(&self, k: usize, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let actual = self.e.pistas.borrow().get(k).map_or(0, |p| p.modo_auto);
        let ayudas = ["La curva mueve fader y panorama", "Escribe mientras mueves; al soltar vuelve a leer", "Escribe desde que mueves hasta parar", "Graba volumen y panorama en todo el paso", "Sube o baja la curva que había", "La curva queda guardada pero no suena"];
        let mut items = vec![Item::Titulo("Automatización".into())];
        for (i, nombre) in nucleo::pista::MODOS_AUTO.iter().enumerate() {
            let (e, area) = (self.e.clone(), self.area.clone());
            let marca = if i as u8 == actual { "  ✓" } else { "" };
            items.push(opcion("media-record-symbolic", format!("{nombre}{marca} — {}", ayudas[i]), "", move || {
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.poner_modo_auto(i as u8);
                }
                e.cambios.set(true);
                e.reconstruir();
                area.queue_draw();
            }));
        }
        mostrar(&self.area, x, y, items);
    }

    /// Alto de las pistas elegidas (o de la elegida): `Some(h)` o, con `None`, el que hace que todas
    /// las pistas quepan en la ventana.
    /// El mismo alto para todas las pistas (la barrita vertical de abajo a la derecha).
    pub fn alto_todas(&self, h: f32) {
        let h = h.clamp(nucleo::pista::ALTO_MIN, nucleo::pista::ALTO_MAX);
        for p in self.e.pistas.borrow_mut().iter_mut() {
            p.alto = h;
        }
        self.e.cambios.set(true);
        self.actualizar_rango();
    }

    pub fn poner_alto(&self, alto: Option<f32>) {
        let mut pistas = self.e.pistas.borrow_mut();
        let elegidas: Vec<usize> = {
            let m: Vec<usize> = pistas.iter().enumerate().filter(|(_, p)| p.marcada).map(|(i, _)| i).collect();
            if m.is_empty() { self.e.elegida.get().into_iter().collect() } else { m }
        };
        let h = match alto {
            Some(h) => h,
            None => {
                let n = pistas.iter().filter(|p| p.bus_de.is_none()).count().max(1) as f64;
                ((self.area.height() as f64 - REGLA - 8.0) / n) as f32
            }
        }
        .clamp(nucleo::pista::ALTO_MIN, nucleo::pista::ALTO_MAX);
        // «Ajustar» cambia todas; un alto con nombre, las elegidas.
        for (i, p) in pistas.iter_mut().enumerate() {
            if alto.is_none() || elegidas.contains(&i) {
                p.alto = h;
            }
        }
        drop(pistas);
        self.e.cambios.set(true);
        self.actualizar_rango();
    }

    /// Un alto con nombre más (`paso` = 1) o menos (−1) para las pistas elegidas.
    pub fn alto_paso(&self, paso: i32) {
        let actual = self.e.elegida.get().and_then(|k| self.e.pistas.borrow().get(k).map(|p| p.alto)).unwrap_or(nucleo::pista::ALTO_PISTA);
        self.poner_alto(Some(nucleo::pista::alto_vecino(actual, paso)));
    }

    /// Mueve la pista `k` (o las elegidas, si `k` es una de ellas; o todo su grupo) para que quede
    /// antes de la que estaba en `destino`. Se deshace con Ctrl+Z.
    fn reordenar(&self, k: usize, destino: usize) {
        let mover: Vec<usize> = {
            let pistas = self.e.pistas.borrow();
            let marcadas: Vec<usize> = pistas.iter().enumerate().filter(|(_, p)| p.marcada).map(|(i, _)| i).collect();
            if marcadas.len() > 1 && marcadas.contains(&k) {
                marcadas
            } else {
                let g = self.e.grupo_de(k);
                if g.len() > 1 { g } else { vec![k] }
            }
        };
        // Soltada en su mismo lugar: nada.
        let (min, max) = (*mover.iter().min().unwrap_or(&k), *mover.iter().max().unwrap_or(&k));
        if mover.len() == max - min + 1 && (min..=max + 1).contains(&destino) {
            return;
        }
        self.e.paso(false);
        let nuevo = nucleo::pista::mover_pistas(&mut self.e.pistas.borrow_mut(), &mover, destino);
        let cambiar = |i: usize| nuevo.get(i).copied().unwrap_or(i);
        self.e.elegida.set(self.e.elegida.get().map(cambiar));
        self.e.region.set(self.e.region.get().map(|(i, j)| (cambiar(i), j)));
        self.e.cambios.set(true);
        self.e.reconstruir();
        let f = self.e.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        *self.e.aviso.borrow_mut() = Some(if mover.len() > 1 { format!("{} pistas movidas", mover.len()) } else { "Pista movida".into() });
    }

    /// Borra la toma `t` (o, con `None`, las que la pista no usa).
    fn borrar_toma(&self, k: usize, t: Option<usize>) {
        self.e.paso(false);
        let aviso = {
            let mut pistas = self.e.pistas.borrow_mut();
            let Some(p) = pistas.get_mut(k) else { return };
            match t {
                Some(t) => nucleo::tomas::borrar(p, t).then(|| format!("Toma {} borrada", t + 1)),
                None => Some(nucleo::tomas::borrar_sin_usar(p)).filter(|&n| n > 0).map(|n| format!("{n} tomas sin usar borradas")),
            }
        };
        match aviso {
            Some(a) => {
                *self.e.aviso.borrow_mut() = Some(a);
                self.comp_sel.set(None);
                self.e.cambios.set(true);
                self.e.reconstruir();
                self.actualizar_rango();
            }
            None => {
                self.e.descartar_paso();
                *self.e.aviso.borrow_mut() = Some("Todas las tomas tienen algo en uso".into());
            }
        }
        self.area.queue_draw();
    }

    /// Si la pista lleva el botón «Tomas» en la línea del tipo.
    /// Contrae todas las tomas (si alguna pista las muestra) o las expande todas.
    pub fn alternar_todas_las_tomas(&self) -> bool {
        let mostrar = !self.e.pistas.borrow().iter().any(|p| Self::con_boton_tomas(p) && p.tomas_visibles);
        self.e.paso(false);
        for p in self.e.pistas.borrow_mut().iter_mut().filter(|p| Self::con_boton_tomas(p)) {
            p.tomas_visibles = mostrar;
        }
        self.e.cambios.set(true);
        self.actualizar_rango();
        self.area.queue_draw();
        mostrar
    }
    fn con_boton_tomas(p: &nucleo::pista::Pista) -> bool {
        !p.tomas.is_empty() && p.tipo != nucleo::pista::TipoPista::Video
    }

    /// Muestra u oculta los carriles de tomas de la pista `k`.
    fn alternar_tomas(&self, k: usize) {
        let Some(visibles) = self.e.pistas.borrow().get(k).map(|p| p.tomas_visibles) else { return };
        self.e.paso(false);
        if let Some(p) = self.e.pistas.borrow_mut().get_mut(k) {
            p.tomas_visibles = !visibles;
        }
        self.e.elegida.set(Some(k));
        self.e.cambios.set(true);
        self.actualizar_rango();
        self.area.queue_draw();
    }

    /// Cambia el alto de los carriles de tomas de la pista `k` (a `alto`, dentro de los límites).
    fn alto_tomas(&self, k: usize, alto: f32) {
        if let Some(p) = self.e.pistas.borrow_mut().get_mut(k) {
            p.alto_toma = alto.clamp(nucleo::pista::ALTO_TOMA_MIN, nucleo::pista::ALTO_TOMA_MAX);
        }
        self.e.cambios.set(true);
        self.actualizar_rango();
        self.area.queue_draw();
    }

    /// Clic derecho en un carril de tomas: usarla, borrarla, borrar las que no se usan y su alto.
    fn menu_toma(a: &Rc<Self>, k: usize, t: usize, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let w = Rc::downgrade(a);
        let con = |f: Box<dyn Fn(&Self)>| {
            let w = w.clone();
            move || {
                if let Some(a) = w.upgrade() {
                    f(&a);
                }
            }
        };
        let alto = a.e.pistas.borrow().get(k).map_or(nucleo::pista::ALTO_TOMA, |p| p.alto_toma);
        let mut items = vec![
            Item::Titulo(format!("Toma {}", t + 1)),
            opcion("object-select-symbolic", "Usar esta toma entera", "", con(Box::new(move |a| a.usar_toma(k, t, None)))),
            opcion("user-trash-symbolic", "Borrar esta toma", "", con(Box::new(move |a| a.borrar_toma(k, Some(t))))),
            opcion("edit-clear-all-symbolic", "Borrar las tomas que no se usan", "", con(Box::new(move |a| a.borrar_toma(k, None)))),
            opcion("object-merge-symbolic", "Aplanar: quedarse con lo armado y olvidar todas", "", con(Box::new(move |a| {
                a.e.paso(false);
                if let Some(p) = a.e.pistas.borrow_mut().get_mut(k) {
                    nucleo::tomas::aplanar(p);
                }
                a.e.cambios.set(true);
                a.actualizar_rango();
                a.area.queue_draw();
            }))),
            Item::Separador,
            Item::Titulo("Alto de los carriles · Alt+rueda".into()),
        ];
        for (nombre, h) in [("Chico", 20.0f32), ("Mediano", nucleo::pista::ALTO_TOMA), ("Grande", 60.0)] {
            let marca = if (alto - h).abs() < 0.5 { "  ✓" } else { "" };
            items.push(opcion("view-fullscreen-symbolic", format!("{nombre}{marca}"), "", con(Box::new(move |a| a.alto_tomas(k, h)))));
        }
        mostrar(&a.area, x, y, items);
    }

    /// Lleva a la pista la toma `t` entera o el tramo (segundos) indicado.
    fn usar_toma(&self, k: usize, t: usize, tramo: Option<(f64, f64)>) {
        let sr = self.sr();
        let fundido = (sr * 0.005) as u64;
        self.e.paso(false);
        let hecho = {
            let mut pistas = self.e.pistas.borrow_mut();
            let Some(p) = pistas.get_mut(k) else { return };
            match tramo {
                Some((a, b)) => nucleo::tomas::usar(p, t, (a * sr) as u64, (b * sr) as u64, fundido),
                None => nucleo::tomas::usar_entera(p, t, fundido),
            }
        };
        if hecho {
            self.e.cambios.set(true);
            self.e.reconstruir();
            *self.e.aviso.borrow_mut() = Some(match tramo {
                Some(_) => format!("Tramo de la toma {} en la pista", t + 1),
                None => format!("Toma {} entera en la pista", t + 1),
            });
        } else {
            self.e.descartar_paso();
        }
        self.area.queue_draw();
    }

    /// Los carriles de tomas de la pista `p` (desde `y`): cada toma con sus regiones; lo que la pista
    /// usa de cada una, más claro; el tramo que se está marcando, en azul.
    #[allow(clippy::too_many_arguments)]
    fn dibujar_tomas(&self, cr: &cairo::Context, k: usize, p: &nucleo::pista::Pista, y: f64, ancho: f64, sr: f64, zoom: f64, offx: f64) {
        let alto = p.alto_toma as f64;
        let x_de = |f: u64| cabecera() + f as f64 / sr * zoom - offx;
        let (r, g, b) = rgb(p.color);
        for (t, toma) in p.tomas.iter().enumerate() {
            let yt = y + t as f64 * alto;
            cr.set_source_rgb(0.149, 0.149, 0.149);
            cr.rectangle(cabecera(), yt, ancho - cabecera(), alto);
            let _ = cr.fill();
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            cr.rectangle(cabecera(), yt + alto - 1.0, ancho - cabecera(), 1.0);
            let _ = cr.fill();
            for c in toma {
                let (x0, x1) = (x_de(c.start), x_de(c.end()));
                if x1 < cabecera() || x0 > ancho {
                    continue;
                }
                redondeado(cr, x0.max(cabecera() - 4.0), yt + 3.0, (x1 - x0.max(cabecera() - 4.0)).max(3.0), alto - 6.0, 3.0);
                cr.set_source_rgba(r, g, b, 0.28);
                let _ = cr.fill();
                // Lo que la pista usa de esta toma.
                for (a, bb) in nucleo::tomas::en_uso(p, c) {
                    let (ua, ub) = (x_de(a).max(cabecera()), x_de(bb).min(ancho));
                    if ub > ua {
                        redondeado(cr, ua, yt + 3.0, ub - ua, alto - 6.0, 3.0);
                        cr.set_source_rgba(r, g, b, 0.85);
                        let _ = cr.fill();
                    }
                }
                // La onda (audio) o las notas (MIDI), simplificadas.
                cr.set_source_rgba(0.05, 0.05, 0.07, 0.55);
                if let Some(buf) = c.buf() {
                    let medio = yt + alto / 2.0;
                    let (a, bb) = (x0.max(cabecera()) as i64, x1.min(ancho) as i64);
                    let amp = alto / 2.0 - 5.0;
                    crate::onda::columnas(cr, self.area.scale_factor().max(1) as f64, a, bb, medio - amp - 1.0, medio + amp + 1.0, |px, w| {
                        let f0 = c.offset as f64 + (px - x0) / zoom * sr;
                        let b0 = (f0 / engine::PEAK_BLOCK as f64) as usize;
                        let b1 = b0 + ((sr / zoom * w / engine::PEAK_BLOCK as f64).ceil() as usize).max(1);
                        let pico = buf.peaks.get(b0..b1.min(buf.peaks.len())).map_or(0.0, |s| s.iter().fold(0f32, |m, v| m.max(*v))) as f64;
                        let m = (pico.min(1.0) * amp).max(0.5);
                        Some((medio - m, medio + m))
                    });
                } else if let Some(notas) = c.notes() {
                    let (lo, hi) = notas.iter().fold((127u8, 0u8), |(l, h), n| (l.min(n.key), h.max(n.key)));
                    let rango = (hi.saturating_sub(lo) as f64 + 1.0).max(12.0);
                    for n in notas.iter() {
                        let ini = (c.start as f64 - c.offset as f64 + n.start as f64).max(0.0) as u64;
                        let ny = yt + 5.0 + (alto - 12.0) * (1.0 - (n.key - lo) as f64 / rango);
                        cr.rectangle(x_de(ini), ny, (n.len as f64 / sr * zoom).max(2.0), 2.0);
                    }
                    let _ = cr.fill();
                }
            }
            if let Some((kk, tt, ta, tb)) = self.comp_sel.get()
                && kk == k
                && tt == t
            {
                let (a, bb) = (cabecera() + ta * zoom - offx, cabecera() + tb * zoom - offx);
                cr.set_source_rgba(0.941, 0.525, 0.176, 0.35);
                cr.rectangle(a, yt + 1.0, bb - a, alto - 2.0);
                let _ = cr.fill();
            }
            if alto >= 26.0 {
                redondeado(cr, cabecera() + 4.0, yt + 4.0, 52.0, 14.0, 3.0);
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
                let _ = cr.fill();
                cr.set_source_rgb(0.91, 0.91, 0.91);
                texto(cr, cabecera() + 9.0, yt + 14.5, &format!("Toma {}", t + 1), 9.0, true);
            }
        }
    }

    /// Las etiquetas de los carriles de tomas en la columna de cabeceras.
    fn dibujar_cabeceras_tomas(&self, cr: &cairo::Context, p: &nucleo::pista::Pista, y: f64) {
        let alto = p.alto_toma as f64;
        for t in 0..p.tomas.len() {
            let yt = y + t as f64 * alto;
            cr.set_source_rgb(0.165, 0.165, 0.165);
            cr.rectangle(0.0, yt, cabecera(), alto);
            let _ = cr.fill();
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            cr.rectangle(0.0, yt + alto - 1.0, cabecera(), 1.0);
            let _ = cr.fill();
            cr.set_source_rgba(0.78, 0.78, 0.78, 1.0);
            let medio = yt + alto / 2.0;
            texto(cr, 28.0, medio + 3.5, &if alto >= 26.0 { format!("Toma {} · clic: usarla entera", t + 1) } else { format!("Toma {}", t + 1) }, if alto >= 26.0 { 10.0 } else { 9.0 }, false);
            // Botón para borrarla (a la derecha de la cabecera).
            let (bx, lado) = (cabecera() - BORRAR_TOMA - 6.0, BORRAR_TOMA.min(alto - 4.0));
            redondeado(cr, bx, medio - lado / 2.0, lado, lado, 3.0);
            cr.set_source_rgb(0.19, 0.19, 0.19);
            let _ = cr.fill();
            cr.set_source_rgb(0.70, 0.70, 0.70);
            cr.set_line_width(1.2);
            let d = lado * 0.22;
            let cx = bx + lado / 2.0;
            cr.move_to(cx - d, medio - d);
            cr.line_to(cx + d, medio + d);
            cr.move_to(cx + d, medio - d);
            cr.line_to(cx - d, medio + d);
            let _ = cr.stroke();
        }
    }

    /// La fila de carpeta bajo la y: carpeta e y de arriba (en la pantalla).
    fn carpeta_en(&self, y: f64) -> Option<(usize, f64)> {
        if y < REGLA {
            return None;
        }
        let alto = nucleo::pista::ALTO_CARPETA as f64;
        let (_, cabeceras, fijo) = self.pantalla(&self.e.pistas.borrow(), &self.e.carpetas.borrow());
        if y < REGLA + fijo {
            return None;
        }
        cabeceras.into_iter().find_map(|(c, y0)| (y0..y0 + alto).contains(&y).then_some((c, y0)))
    }

    /// Valor de automatización (volumen 0..1 o panorama −1..1) a la altura y del carril, y al revés.
    fn valor_auto(param: u8, y: f64, y0: f64, h: f64) -> f32 {
        let n = (1.0 - (y - y0 - 18.0) / (h - 24.0)).clamp(0.0, 1.0) as f32;
        if param == 1 { n * 2.0 - 1.0 } else { n }
    }
    fn y_auto(param: u8, v: f32, y0: f64, h: f64) -> f64 {
        let n = if param == 1 { (v + 1.0) / 2.0 } else { v } as f64;
        y0 + 18.0 + (1.0 - n.clamp(0.0, 1.0)) * (h - 24.0)
    }

    /// Edita la automatización de la pista `k` en (x, y): lápiz (dibuja), puntero (agrega o mueve un
    /// punto), goma (borra el punto). Devuelve si la tomó.
    fn presionar_auto(&self, k: usize, x: f64, y: f64, y0: f64, h: f64) -> bool {
        let (sr, zoom, offx) = (self.sr(), self.zoom.get(), self.hadj.value());
        let mut pistas = self.e.pistas.borrow_mut();
        let p = &mut pistas[k];
        if !p.auto_visible {
            return false;
        }
        // La etiqueta de arriba a la izquierda elige qué se automatiza (volumen, panorama o un
        // parámetro de un efecto).
        if y < y0 + 17.0 && x < cabecera() + 214.0 {
            drop(pistas);
            self.menu_param_auto(k, x, y);
            return true;
        }
        let param = p.auto_param;
        let t = (self.tiempo_en(x) * sr) as u64;
        let v = Self::valor_auto(param, y, y0, h);
        let puntos = p.puntos_auto_mut(param);
        let x_de = |f: u64| cabecera() + f as f64 / sr * zoom - offx;
        let cerca = puntos.iter().position(|&(f, val)| (x_de(f) - x).abs() <= 6.0 && (Self::y_auto(param, val, y0, h) - y).abs() <= 6.0);
        drop(pistas);
        self.e.paso(false);
        let mut pistas = self.e.pistas.borrow_mut();
        let p = &mut pistas[k];
        let puntos = p.puntos_auto_mut(param);
        match self.e.herramienta.get() {
            2 => {
                if let Some(i) = cerca {
                    puntos.remove(i);
                }
            }
            4 => {
                puntos.retain(|&(f, _)| f != t);
                puntos.push((t, v));
                puntos.sort_by_key(|q| q.0);
                *self.auto.borrow_mut() = Some(AutoArrastre { pista: k, punto: None, ultimo: Some(t) });
            }
            _ => {
                let i = cerca.unwrap_or_else(|| {
                    puntos.push((t, v));
                    puntos.sort_by_key(|q| q.0);
                    puntos.iter().position(|&q| q == (t, v)).unwrap_or(0)
                });
                *self.auto.borrow_mut() = Some(AutoArrastre { pista: k, punto: Some(i), ultimo: None });
            }
        }
        drop(pistas);
        self.e.cambios.set(true);
        self.area.queue_draw();
        true
    }

    /// Qué se automatiza en el carril de la pista `k`: volumen, panorama o cualquier parámetro de sus
    /// efectos (el carril se crea al elegirlo, con un punto en el valor actual al principio).
    fn menu_param_auto(&self, k: usize, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let (fx, carriles): (Vec<std::sync::Arc<engine::Fx>>, Vec<(u8, String, usize)>) = {
            let pistas = self.e.pistas.borrow();
            let Some(p) = pistas.get(k) else { return };
            (p.fx.clone(), p.fx_auto.iter().enumerate().map(|(i, a)| ((i + 2) as u8, p.nombre_auto((i + 2) as u8), a.puntos.len())).collect())
        };
        let elegir = |param: u8| {
            let (e, area) = (self.e.clone(), self.area.clone());
            move || {
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.auto_param = param;
                }
                area.queue_draw();
            }
        };
        let mut items = vec![Item::Titulo("Automatizar".into()), opcion("audio-volume-high-symbolic", "Volumen", "", elegir(0)), opcion("object-flip-horizontal-symbolic", "Panorama", "", elegir(1))];
        if !carriles.is_empty() {
            items.push(Item::Separador);
            for (param, nombre, n) in carriles {
                items.push(opcion("document-edit-symbolic", format!("{nombre} · {n} puntos"), "", elegir(param)));
            }
        }
        for f in fx {
            items.push(Item::Titulo(f.nombre().to_string()));
            for (i, d) in f.defs().iter().enumerate().take(24) {
                let (e, area, f2) = (self.e.clone(), self.area.clone(), f.clone());
                items.push(opcion("preferences-system-symbolic", d.0.to_string(), "", move || {
                    let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
                    e.paso(false);
                    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                        let param = p.carril_fx(&f2, i);
                        p.auto_param = param;
                        p.auto_visible = true;
                        // Un punto con el valor de ahora, para que el carril arranque donde está.
                        let puntos = p.puntos_auto_mut(param);
                        if puntos.is_empty()
                            && let (Some(v), Some(&(_, min, max, _))) = (f2.params.get(i), f2.defs().get(i))
                        {
                            puntos.push((0, ((v.get() - min) / (max - min).max(1e-9)).clamp(0.0, 1.0)));
                        }
                        let _ = sr;
                    }
                    e.cambios.set(true);
                    e.reconstruir();
                    area.queue_draw();
                }));
            }
        }
        mostrar(&self.area, x, y, items);
    }

    /// Arrastre sobre la automatización: el lápiz dibuja (reemplaza lo que pisa), el puntero mueve el
    /// punto.
    fn arrastrar_auto(&self, x: f64, y: f64) -> bool {
        let mut au = self.auto.borrow_mut();
        let Some(a) = au.as_mut() else { return false };
        let Some((k, y0, h)) = self.pista_en(y.clamp(REGLA, 1e9)).filter(|(k, _, _)| *k == a.pista).or_else(|| {
            // Fuera del carril: se sigue usando el de la pista que se edita.
            let (y0, h) = *self.pantalla(&self.e.pistas.borrow(), &self.e.carpetas.borrow()).0.get(a.pista)?;
            (h > 0.0).then_some((a.pista, y0, h))
        }) else {
            return true;
        };
        let sr = self.sr();
        let t = (self.tiempo_en(x) * sr) as u64;
        let mut pistas = self.e.pistas.borrow_mut();
        let p = &mut pistas[k];
        let param = p.auto_param;
        let v = Self::valor_auto(param, y, y0, h);
        let puntos = p.puntos_auto_mut(param);
        match (a.punto, a.ultimo) {
            (Some(i), _) => {
                if let Some(q) = puntos.get_mut(i) {
                    *q = (t, v);
                }
                puntos.sort_by_key(|q| q.0);
                a.punto = puntos.iter().position(|&q| q == (t, v));
            }
            (None, Some(u)) => {
                let (lo, hi) = (u.min(t), u.max(t));
                puntos.retain(|&(f, _)| f < lo || f > hi || f == u);
                puntos.push((t, v));
                puntos.sort_by_key(|q| q.0);
                a.ultimo = Some(t);
            }
            _ => {}
        }
        drop(pistas);
        self.area.queue_draw();
        true
    }

    /// Segundos de la x (en la zona de carriles).
    fn tiempo_en(&self, x: f64) -> f64 {
        ((x - cabecera() + self.hadj.value()) / self.zoom.get()).max(0.0)
    }

    /// Paso de la rejilla (s): compás o la figura elegida.
    fn rejilla(&self) -> f64 {
        let (n, d) = self.e.metrica.get();
        let negra = 60.0 / self.e.bpm.get() as f64;
        match self.e.rejilla.get() {
            1 => negra * 4.0 / d as f64 * n as f64,
            v => negra * 4.0 / v.max(1) as f64,
        }
    }

    /// Con el imán, el tiempo más cercano de la rejilla.
    /// Marca el loop entre dos tiempos (segundos, en cualquier orden) y lo enciende.
    fn marcar_loop(&self, a: f64, b: f64) {
        let (a, b) = (self.ajustar(a.min(b)), self.ajustar(a.max(b)));
        if b - a < 0.05 {
            return;
        }
        let sr = self.sr();
        if let Some(m) = &self.e.motor {
            m.motor.loop_start.store((a * sr) as u64, Relaxed);
            m.motor.loop_end.store((b * sr) as u64, Relaxed);
            m.motor.looping.store(true, Relaxed);
        }
        self.e.looping.set(true);
        self.e.cambios.set(true);
        self.area.queue_draw();
    }

    /// Modo shuffle, al soltar una región: si se movió, sale de donde estaba (las que la seguían
    /// cierran el hueco) y entra donde se soltó haciéndose lugar; si se recortó, vuelve a su inicio y
    /// las que la siguen se corren lo que cambió el largo. Igual con las del grupo.
    fn barajar_al_soltar(&self, r: &Arrastre) {
        use nucleo::barajar as b;
        if self.e.modo_edicion.get() != b::ModoEdicion::Shuffle {
            return;
        }
        let mut pistas = self.e.pistas.borrow_mut();
        let aplicar = |pistas: &mut Vec<nucleo::pista::Pista>, origen: usize, destino: usize, j: usize, o: &engine::Clip| -> Option<usize> {
            if pistas.get(destino).is_none_or(|p| j >= p.clips.len()) {
                return None;
            }
            match r.modo {
                Modo::Mover => {
                    let c = pistas[destino].clips.remove(j);
                    if c.start == o.start && origen == destino {
                        pistas[destino].clips.insert(j, c);
                        return Some(j);
                    }
                    b::correr_desde(&mut pistas[origen].clips, o.start, -(o.len as i64), None);
                    // En la misma pista, lo que estaba después del hueco se corrió: el lugar donde
                    // se soltó también.
                    let mut t = c.start;
                    if origen == destino && t > o.start {
                        t = t.saturating_sub(o.len);
                    }
                    Some(b::insertar(&mut pistas[destino].clips, c, t))
                }
                Modo::Inicio | Modo::Fin => {
                    b::recortada(&mut pistas[destino].clips, j, o);
                    Some(j)
                }
                _ => None,
            }
        };
        if let Some(j) = aplicar(&mut pistas, r.pista0, r.pista, r.region, &r.original) {
            self.e.region.set(Some((r.pista, j)));
        }
        if r.pista == r.pista0 {
            for (i, jj, v) in &r.vinculadas {
                aplicar(&mut pistas, *i, *i, *jj, v);
            }
        }
    }

    /// Modo spot: un recuadro junto a (x, y) para escribir el inicio exacto de la región (k, j), en
    /// compases, en tiempo o en muestras. La región ya tiene su paso para deshacer (se tomó al
    /// presionarla): aceptar lo conserva y cancelar vuelve a como estaba.
    fn spot(&self, k: usize, j: usize, x: f64, y: f64) {
        use nucleo::barajar::FormatoSpot;
        thread_local! {
            static FORMATO: Cell<usize> = const { Cell::new(0) };
        }
        let Some(c) = self.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return };
        let sr = self.sr();
        let mapa: Vec<(u64, f32)> = self.e.motor.as_ref().map_or_else(|| vec![(0, self.e.bpm.get())], |m| m.motor.tempo.load().as_ref().clone());
        let metrica = self.e.metrica.get();
        let pop = gtk::Popover::new();
        pop.set_parent(&self.area);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.add_css_class("panel-efectos");
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let titulo = gtk::Label::new(Some("Inicio exacto de la región"));
        titulo.add_css_class("nombre");
        titulo.set_xalign(0.0);
        caja.append(&titulo);
        let formatos = gtk::DropDown::from_strings(&FormatoSpot::TODOS.map(|f| f.nombre()));
        formatos.set_selected(FORMATO.with(|f| f.get()) as u32);
        caja.append(&formatos);
        let entrada = gtk::Entry::new();
        let formato = move |d: &gtk::DropDown| FormatoSpot::TODOS[(d.selected() as usize).min(2)];
        entrada.set_text(&formato(&formatos).texto(c.start, sr, &mapa, metrica));
        caja.append(&entrada);
        let aviso = gtk::Label::new(Some("Enter: mover · Esc: dejarla donde estaba"));
        aviso.add_css_class("info");
        aviso.set_xalign(0.0);
        caja.append(&aviso);
        let fila = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        fila.set_halign(gtk::Align::End);
        let cancelar = gtk::Button::with_label("Cancelar");
        let mover = gtk::Button::with_label("Mover");
        mover.add_css_class("primario");
        fila.append(&cancelar);
        fila.append(&mover);
        caja.append(&fila);
        pop.set_child(Some(&caja));
        {
            // Al cambiar el formato, el mismo lugar escrito en el nuevo.
            let (entrada, mapa) = (entrada.clone(), mapa.clone());
            let anterior = Cell::new(formato(&formatos));
            formatos.connect_selected_notify(move |d| {
                let nuevo = formato(d);
                FORMATO.with(|f| f.set(d.selected() as usize));
                let frames = anterior.get().leer(&entrada.text(), sr, &mapa, metrica).unwrap_or(c.start);
                entrada.set_text(&nuevo.texto(frames, sr, &mapa, metrica));
                anterior.set(nuevo);
            });
        }
        let hecho = Rc::new(Cell::new(false));
        // Esta región y las del grupo que empiezan con ella.
        let mut todas = self.vinculadas(k, &c);
        todas.push((k, j));
        let aplicar = {
            let (entrada, formatos, aviso, pop, hecho, mapa, e, area) = (entrada.clone(), formatos.clone(), aviso.clone(), pop.clone(), hecho.clone(), mapa.clone(), self.e.clone(), self.area.clone());
            Rc::new(move || {
                let Some(nuevo) = formato(&formatos).leer(&entrada.text(), sr, &mapa, metrica) else {
                    aviso.set_text("No se entiende: compás|tiempo|tick (5|1|000), min:seg.ms (1:02.500) o muestras");
                    return;
                };
                let actual = e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).map(|c| c.start);
                let Some(actual) = actual else { return };
                let delta = nuevo as i64 - actual as i64;
                let mut pistas = e.pistas.borrow_mut();
                for &(i, jj) in &todas {
                    if let Some(c) = pistas.get_mut(i).and_then(|p| p.clips.get_mut(jj)) {
                        c.start = (c.start as i64 + delta).max(0) as u64;
                    }
                }
                drop(pistas);
                hecho.set(true);
                e.cambios.set(true);
                e.reconstruir();
                area.queue_draw();
                pop.popdown();
            })
        };
        {
            let aplicar = aplicar.clone();
            entrada.connect_activate(move |_| aplicar());
        }
        mover.connect_clicked(move |_| aplicar());
        {
            let pop = pop.clone();
            cancelar.connect_clicked(move |_| pop.popdown());
        }
        let (e, area) = (self.e.clone(), self.area.clone());
        pop.connect_closed(move |p| {
            if !hecho.get() {
                e.descartar_paso();
                area.queue_draw();
            }
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
        entrada.grab_focus();
        entrada.select_region(0, -1);
    }

    fn ajustar(&self, t: f64) -> f64 {
        if self.e.iman.get() {
            let g = self.rejilla();
            (t / g).round() * g
        } else {
            t
        }
    }

    /// La región bajo (x, y): pista, índice y si está sobre un borde.
    fn region_en(&self, x: f64, y: f64) -> Option<(usize, usize, Modo)> {
        if x < cabecera() || y < REGLA {
            return None;
        }
        let (k, y0, h) = self.pista_en(y)?;
        let pistas = self.e.pistas.borrow();
        let p = pistas.get(k)?;
        let (sr, zoom, offx) = (self.sr(), self.zoom.get(), self.hadj.value());
        let x_de = |f: u64| cabecera() + f as f64 / sr * zoom - offx;
        let (ry, rh) = (y0 + 4.0, h - 9.0);
        // La de más arriba (la última dibujada) gana.
        // Solo dentro del recuadro de la región (no en el margen de la fila de la pista).
        if y < ry || y > ry + rh {
            return None;
        }
        let inteligente = self.e.herramienta.get() == 0 && self.e.inteligente.get();
        // La unión de dos regiones de audio juntas (la de la izquierda), cerca de la x y en la parte
        // de abajo: fundido cruzado.
        if inteligente && y > ry + rh * 0.55 {
            let audio = |c: &engine::Clip| c.buf().is_some();
            for (j, c) in p.clips.iter().enumerate().filter(|(_, c)| audio(c)) {
                let xu = x_de(c.start + c.len);
                if (x - xu).abs() <= 6.0 && p.clips.iter().any(|o| audio(o) && (x_de(o.start) - xu).abs() <= 2.0 && o.start > c.start) {
                    return Some((k, j, Modo::Cruzado));
                }
            }
        }
        p.clips.iter().enumerate().rev().find_map(|(j, c)| {
            let (x0, x1) = (x_de(c.start), x_de(c.start + c.len));
            (x >= x0 && x <= x1).then(|| {
                let borde = BORDE.min((x1 - x0) / 4.0);
                // Fundidos: solo sobre su tirador (arriba de la barra del título).
                let (fi, fo) = (x0 + c.fade_in as f64 / sr * zoom, x1 - c.fade_out as f64 / sr * zoom);
                let (hi, ho) = (fi.clamp(x0 + 4.0, x1 - 4.0), fo.clamp(x0 + 4.0, x1 - 4.0));
                // El tirador se dibuja en la línea de abajo de la barra del título (ry + 15): se toma
                // en un círculo de 8 px a su alrededor o en la barra del título justo encima.
                let sobre = |hx: f64| (x - hx).abs() <= 8.0 && (y - (ry + 15.0)).abs() <= 8.0 || ((x - hx).abs() <= 5.0 && y - ry <= 15.0);
                let modo = if sobre(hi) && x - x0 < (x1 - x0) / 2.0 {
                    Modo::FundidoEntrada
                } else if sobre(ho) && x - x0 >= (x1 - x0) / 2.0 {
                    Modo::FundidoSalida
                } else if x1 - x <= 10.0 && y >= ry + rh - 10.0 && x1 - x0 > 30.0 {
                    Modo::Estirar
                } else if (y - y_ganancia(ry, rh, c.gain)).abs() <= 4.0 && x - x0 > borde && x1 - x > borde && rh >= 30.0 {
                    Modo::Ganancia
                } else if x - x0 <= borde {
                    Modo::Inicio
                } else if x1 - x <= borde {
                    Modo::Fin
                } else if inteligente && y < ry + rh / 2.0 {
                    Modo::Rango
                } else {
                    Modo::Mover
                };
                (k, j, modo)
            })
        })
    }

    fn presionar(&self, x: f64, y: f64) {
        let tiempo = self.tiempo_en(x);
        let n = self.e.pistas.borrow().len();
        if y < REGLA {
            // Botón «+ Agregar pistas» de la esquina de arriba de las cabeceras.
            if x < cabecera() && y < ALTO_COMPASES {
                crate::agregar_pistas::abrir(&self.e, &self.area, x, ALTO_COMPASES);
                return;
            }
            if x > cabecera() && y < Y_MARCAS {
                self.regla.set(Some(tiempo));
                self.llevar_cursor(tiempo);
            } else if x > cabecera() && y < Y_ACORDES {
                self.presionar_marca(x);
            } else if x > cabecera() && y < Y_TEMPO {
                self.presionar_acorde(x);
            }
            return;
        }
        // Clic en la etiqueta de un grupo: su menú.
        let etiqueta = self.etiquetas_grupo.borrow().iter().find(|e| x >= e.0 && x <= e.2 && y >= e.1 && y <= e.3).map(|e| e.4);
        if let Some(k) = etiqueta {
            self.menu_grupo(k, x, y);
            return;
        }
        self.rango.set(None);
        let _ = n;
        if let Some((k, t, yt)) = self.toma_en(y) {
            self.presionar_toma(k, t, x, y - yt);
            return;
        }
        if let Some((c, y0)) = self.carpeta_en(y) {
            self.presionar_carpeta(c, x, y - y0);
            return;
        }
        // Fader de volumen de la cabecera.
        if let Some(k) = self.en_fader(x, y) {
            self.e.elegida.set(Some(k));
            let g = self.e.pistas.borrow()[k].params.gain.get();
            self.fader_arr.set(Some((k, engine::fader_pos(g))));
            return;
        }
        let Some((k, y0, h)) = self.pista_en(y) else { return };
        let previa = self.e.elegida.get();
        self.e.elegida.set(Some(k));
        // El borde de abajo de la pista (en la cabecera o en el carril): estirar su alto.
        if y >= y0 + h - 5.0 {
            let alto = self.e.pistas.borrow()[k].alto;
            self.alto_arr.set(Some((k, alto)));
            return;
        }
        // Ctrl o Mayús en cualquier parte de la cabecera (también sobre un botón o una columna):
        // elegir varias pistas, sin tocar el botón.
        if x < cabecera() && self.eligiendo_varias() {
            self.elegir_pistas(k, previa);
            self.area.queue_draw();
            return;
        }
        // Clic en el ícono de la pista (al lado del número): elegir otro.
        {
            let cab = Cab::de(y0, h);
            let cifras = (k + 1).to_string().len() as f64;
            let x_icono = 17.0 + cifras * 6.5 + 6.0;
            if (x_icono - 2.0..=x_icono + 18.0).contains(&x) && (cab.placa_y..=cab.placa_y + Cab::PLACA_ALTO).contains(&y) {
                self.e.elegida.set(Some(k));
                self.elegir_imagen(k, x, y);
                return;
            }
        }
        if x >= NOMBRE && x < cabecera() {
            self.clic_columna(k, y0, h, x, y);
            return;
        }
        if x < cabecera() {
            let boton = Self::boton_cabecera(y0, h, x, y).map(|i| i as i32 - 1);
            // Un insert de la cabecera: editar el efecto ahí mismo, o elegir uno nuevo.
            if boton.is_none() {
                let (desde, n, xa, xb) = Self::ranuras_cabecera(y0, h);
                let i = ((y - desde) / 17.0).floor();
                let n_fx = self.e.pistas.borrow()[k].fx.len();
                if x >= xa && x <= xb && y >= desde && i >= 0.0 && (i as usize) < n.min(n_fx + 1) {
                    let i = i as usize;
                    let cadena = crate::efectos_ui::Cadena::Pista(k);
                    if i < n_fx && !(i == n - 1 && n_fx > n) {
                        crate::rack::editor_rapido(&self.e, &self.area, x, y, cadena, i);
                    } else if i == n - 1 && n_fx > n {
                        let nombre = self.e.pistas.borrow()[k].nombre.clone();
                        crate::rack::inserts_en(&self.e, &self.area, x, y, cadena, &nombre);
                    } else {
                        crate::rack::agregar_efecto_en(&self.e, &self.area, x, y, cadena, None);
                    }
                    self.area.queue_draw();
                    return;
                }
            }
            // La flechita de tomas en la placa (pistas bajas, sin la fila de «Tomas»).
            {
                let c = Cab::de(y0, h);
                if c.fila2.is_none()
                    && (c.placa_y..=c.placa_y + Cab::PLACA_ALTO).contains(&y)
                    && (12.0 + c.placa_ancho - 20.0..=12.0 + c.placa_ancho).contains(&x)
                    && self.e.pistas.borrow().get(k).is_some_and(Self::con_boton_tomas)
                {
                    self.alternar_tomas(k);
                    return;
                }
            }
            // «Tomas» (en la línea del tipo): mostrar u ocultar los carriles de tomas.
            if boton.is_none()
                && let Some(f2) = Cab::de(y0, h).fila2
                && (f2..=f2 + 14.0).contains(&y)
                && (BOTON_TOMAS.0..BOTON_TOMAS.0 + BOTON_TOMAS.1).contains(&x)
                && self.e.pistas.borrow().get(k).is_some_and(Self::con_boton_tomas)
            {
                self.alternar_tomas(k);
                return;
            }
            // Las cajas de vista y de automatización.
            let fila2 = Cab::de(y0, h).fila2;
            if let Some(f2) = fila2.filter(|&f2| boton.is_none() && y >= f2 && y <= f2 + 14.0) {
                let _ = f2;
                let x0 = NOMBRE - 36.0 - CAJAS_ANCHO;
                if x >= x0 && x < x0 + 58.0 {
                    self.menu_vista(k, x, y);
                    return;
                }
                if x >= x0 + 62.0 && x < x0 + CAJAS_ANCHO {
                    self.menu_modo_auto(k, x, y);
                    return;
                }
            }
            // Fuera de los botones: elegir pistas (Ctrl+clic suma o quita; Mayús+clic, un tramo).
            // Arrastrar la cabecera hacia arriba o abajo reordena (la pista, las elegidas o su grupo).
            if boton.is_none() {
                self.pista_arr.set(Some(k));
                self.pista_dest.set(None);
                self.elegir_pistas(k, previa);
            }
            match boton {
                // R: armar la pista para grabar (todo el grupo).
                Some(-1) => {
                    self.alternar(k, 0);
                    self.area.queue_draw();
                    return;
                }
                // FX: la cadena de efectos de la pista, para agregar y editar aquí mismo.
                Some(0) => {
                    self.area.queue_draw();
                    // Los inserts de la pista ahí mismo, junto al botón (como en una consola).
                    let nombre = self.e.pistas.borrow().get(k).map(|p| p.nombre.clone()).unwrap_or_default();
                    crate::rack::inserts_en(&self.e, &self.area, x, y, crate::efectos_ui::Cadena::Pista(k), &nombre);
                    return;
                }
                // I: escuchar la entrada (monitoreo; todo el grupo).
                Some(1) => {
                    self.alternar(k, 1);
                    self.e.cambios.set(true);
                    self.area.queue_draw();
                    return;
                }
                // A: muestra u oculta la automatización de la pista.
                Some(2) => {
                    let mut pistas = self.e.pistas.borrow_mut();
                    pistas[k].auto_visible = !pistas[k].auto_visible;
                    drop(pistas);
                    self.area.queue_draw();
                    return;
                }
                _ => {}
            }
            // M y S: todo el grupo.
            match boton {
                Some(3) => self.alternar(k, 2),
                Some(4) => self.alternar(k, 3),
                _ => {}
            }
            if matches!(boton, Some(3 | 4)) {
                self.e.cambios.set(true);
            }
            self.area.queue_draw();
            return;
        }
        if self.presionar_auto(k, x, y, y0, h) {
            return;
        }
        // Pista de video: arrastrar su región la mueve en el tiempo.
        if let Some((rel, inicio)) = self.e.video_de(k)
            && let Some(dur) = self.e.videos.borrow().get(&rel).map(|v| v.0.duracion)
        {
            let t = self.tiempo_en(x);
            if t >= inicio && t <= inicio + dur {
                self.e.paso(false);
                self.video_arr.set(Some((k, inicio)));
                return;
            }
        }
        let Some((k, j, modo)) = self.region_en(x, y) else {
            // Lugar vacío con Ctrl o Mayús: elegir varias pistas (como en las cabeceras).
            if self.eligiendo_varias() {
                self.elegir_pistas(k, previa);
                self.area.queue_draw();
                return;
            }
            // Lugar vacío: con el puntero, arrastrar marca un rango.
            if self.e.herramienta.get() == 0 {
                self.rango_ini.set(Some((tiempo, k)));
            }
            self.e.region.set(None);
            // Parado: el clic pone el cursor ahí (y desde ahí se reproduce). Sonando, el cursor
            // sigue su camino (para moverlo, la regla).
            if !self.sonando() {
                self.llevar_cursor(self.ajustar(tiempo));
            }
            self.area.queue_draw();
            return;
        };
        self.e.region.set(Some((k, j)));
        // Parado, un clic en la pista (también sobre una región) lleva ahí el cursor, ajustado a la
        // rejilla; sonando, no lo mueve (se edita sin que salte la reproducción).
        if !self.sonando() {
            self.llevar_cursor(self.ajustar(tiempo));
        }
        let sr = self.sr();
        match self.e.herramienta.get() {
            // Cuchilla: divide la región en el tiempo del clic (ajustado a la rejilla).
            // En un grupo con edición vinculada, también corta las otras pistas del grupo ahí mismo.
            1 => {
                let corte = (self.ajustar(tiempo) * sr) as u64;
                let c = self.e.pistas.borrow()[k].clips[j].clone();
                if corte > c.start + (0.01 * sr) as u64 && corte + ((0.01 * sr) as u64) < c.start + c.len {
                    self.e.paso(false);
                    let todas = if self.edicion_vinculada(k) { self.e.grupo_de(k) } else { vec![k] };
                    let mut pistas = self.e.pistas.borrow_mut();
                    for i in todas {
                        cortar(&mut pistas[i], corte, sr);
                    }
                    drop(pistas);
                    self.e.reconstruir();
                }
            }
            // Goma: la borra (y las que empiezan con ella en el grupo).
            2 => {
                self.e.paso(false);
                let c = self.e.pistas.borrow()[k].clips[j].clone();
                let mut todas = self.vinculadas(k, &c);
                todas.push((k, j));
                todas.sort_by_key(|x| std::cmp::Reverse(x.1));
                let mut pistas = self.e.pistas.borrow_mut();
                for (i, jj) in todas {
                    self.e.quitar_clip(&mut pistas[i].clips, jj);
                }
                drop(pistas);
                self.e.region.set(None);
                self.e.reconstruir();
            }
            // Silenciar: la apaga o la vuelve a prender (y las que empiezan con ella en el grupo).
            3 => {
                self.e.paso(false);
                let c = self.e.pistas.borrow()[k].clips[j].clone();
                let nueva = if c.gain > 0.0 { 0.0 } else { 1.0 };
                let mut todas = self.vinculadas(k, &c);
                todas.push((k, j));
                let mut pistas = self.e.pistas.borrow_mut();
                for (i, jj) in todas {
                    pistas[i].clips[jj].gain = nueva;
                }
                drop(pistas);
                self.e.reconstruir();
            }
            // Puntero: empieza a mover o a recortar.
            // Herramienta inteligente, mitad de arriba: arrastrar marca un rango (como en un lugar
            // vacío); un clic lleva el cursor.
            _ if modo == Modo::Rango => {
                self.rango_ini.set(Some((tiempo, k)));
            }
            _ => {
                self.e.paso(false);
                let original = self.e.pistas.borrow()[k].clips[j].clone();
                let vinculadas = self.vinculadas(k, &original).into_iter().map(|(i, jj)| (i, jj, self.e.pistas.borrow()[i].clips[jj].clone())).collect();
                // Fundido cruzado: la región que empieza donde termina esta.
                let derecha = (modo == Modo::Cruzado)
                    .then(|| {
                        let pistas = self.e.pistas.borrow();
                        let fin = original.start + original.len;
                        let tol = (2.0 / self.zoom.get() * sr) as u64 + 1;
                        pistas[k].clips.iter().enumerate().filter(|(jj, o)| *jj != j && o.buf().is_some() && o.start.abs_diff(fin) <= tol && o.start > original.start).map(|(jj, o)| (jj, o.clone())).next()
                    })
                    .flatten();
                *self.arrastre.borrow_mut() = Some(Arrastre { pista: k, region: j, modo, original, y0: y, pista0: k, vinculadas, derecha });
            }
        }
        self.area.queue_draw();
    }

    fn arrastrar(&self, dx: f64, dy: f64) {
        let mut ar = self.arrastre.borrow_mut();
        let Some(a) = ar.as_mut() else { return };
        let (sr, zoom) = (self.sr(), self.zoom.get());
        let o = &a.original;
        let min = (0.01 * sr) as u64;
        // A otra pista del mismo tipo, si el mouse bajó o subió de carril.
        let destino = self.pista_en(a.y0 + dy).map_or(-1.0, |(k, _, _)| k as f64);
        let mut pistas = self.e.pistas.borrow_mut();
        match a.modo {
            Modo::Rango => {}
            Modo::Cruzado => {
                // Alejarse de la unión (a cualquier lado) agranda el fundido: la izquierda se alarga
                // y la derecha empieza antes, tanto como dé el material de cada una.
                if let Some((jd, od)) = &a.derecha {
                    let union = o.start + o.len;
                    let mitad = (dx.abs() / zoom * sr) as u64;
                    let resto_izq = o.buf().map_or(0, |b| (b.frames.len() as u64).saturating_sub(o.offset + o.len));
                    let (ma, mb) = (mitad.min(resto_izq).min(od.len / 2), mitad.min(od.offset).min(o.len / 2));
                    if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                        c.len = o.len + ma;
                        c.fade_out = ma + mb;
                    }
                    if let Some(c) = pistas[a.pista].clips.get_mut(*jd) {
                        c.start = union - mb;
                        c.offset = od.offset - mb;
                        c.len = od.len + mb;
                        c.fade_in = ma + mb;
                    }
                }
            }
            Modo::Ganancia => {
                // Arriba sube, abajo baja (0.15 dB por píxel); en −48 dB queda en silencio.
                let db0 = if o.gain <= 0.0 { GAN_MIN } else { 20.0 * (o.gain as f64).log10() };
                let db = (db0 - dy * 0.15).clamp(GAN_MIN, GAN_MAX);
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.gain = if db <= GAN_MIN + 0.05 { 0.0 } else { 10f64.powf(db / 20.0) as f32 };
                }
            }
            Modo::Estirar => {
                // Solo se muestra el largo nuevo; el audio se procesa al soltar.
                let fin = (self.ajustar((o.start + o.len) as f64 / sr + dx / zoom) * sr).round() as i64;
                let largo = (fin - o.start as i64).clamp((o.len / 10).max(min) as i64, (o.len * 10) as i64) as u64;
                self.estirado.set(Some(largo));
            }
            Modo::Mover => {
                let inicio = self.ajustar((o.start as f64 / sr + dx / zoom).max(0.0));
                if destino >= 0.0 && (destino as usize) < pistas.len() && destino as usize != a.pista && pistas[destino as usize].tipo == pistas[a.pista].tipo {
                    let c = pistas[a.pista].clips.remove(a.region);
                    let d = destino as usize;
                    pistas[d].clips.push(c);
                    (a.pista, a.region) = (d, pistas[d].clips.len() - 1);
                    self.e.elegida.set(Some(d));
                    self.e.region.set(Some((a.pista, a.region)));
                }
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.start = (inicio * sr) as u64;
                }
            }
            Modo::Inicio => {
                let nuevo = (self.ajustar(o.start as f64 / sr + dx / zoom) * sr).round() as i64;
                // Ni antes del principio del material ni dejarla en nada.
                let d = (nuevo - o.start as i64).clamp(-(o.offset as i64), o.len as i64 - min as i64);
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.start = (o.start as i64 + d).max(0) as u64;
                    c.offset = (o.offset as i64 + d) as u64;
                    c.len = (o.len as i64 - d) as u64;
                }
            }
            Modo::FundidoEntrada => {
                let f = (o.fade_in as f64 + dx / zoom * sr).max(0.0) as u64;
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.fade_in = f.min(c.len.saturating_sub(c.fade_out));
                }
            }
            Modo::FundidoSalida => {
                let f = (o.fade_out as f64 - dx / zoom * sr).max(0.0) as u64;
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.fade_out = f.min(c.len.saturating_sub(c.fade_in));
                }
            }
            Modo::Fin => {
                let fin = (self.ajustar((o.start + o.len) as f64 / sr + dx / zoom) * sr).round() as i64;
                let tope = o.buf().map_or(u64::MAX / 4, |b| (b.frames.len() as u64).saturating_sub(o.offset));
                if let Some(c) = pistas[a.pista].clips.get_mut(a.region) {
                    c.len = ((fin - o.start as i64).max(min as i64) as u64).min(tope);
                }
            }
        }
        // Las regiones del grupo que empiezan con esta se editan igual.
        if !a.vinculadas.is_empty()
            && let Some(c) = pistas.get(a.pista).and_then(|p| p.clips.get(a.region)).cloned()
        {
            let otra_pista = a.pista != a.pista0;
            for (i, jj, v) in &a.vinculadas {
                let Some(d) = pistas.get_mut(*i).and_then(|p| p.clips.get_mut(*jj)) else { continue };
                if otra_pista {
                    *d = v.clone();
                    continue;
                }
                match a.modo {
                    Modo::Mover => d.start = (v.start as i64 + c.start as i64 - o.start as i64).max(0) as u64,
                    Modo::Inicio => {
                        let delta = (c.start as i64 - o.start as i64).clamp(-(v.offset as i64), v.len as i64 - min as i64);
                        d.start = (v.start as i64 + delta).max(0) as u64;
                        d.offset = (v.offset as i64 + delta) as u64;
                        d.len = (v.len as i64 - delta) as u64;
                    }
                    Modo::Fin => {
                        let tope = v.buf().map_or(u64::MAX / 4, |b| (b.frames.len() as u64).saturating_sub(v.offset));
                        d.len = ((v.len as i64 + c.len as i64 - o.len as i64).max(min as i64) as u64).min(tope);
                    }
                    Modo::FundidoEntrada => d.fade_in = c.fade_in.min(d.len.saturating_sub(d.fade_out)),
                    Modo::FundidoSalida => d.fade_out = c.fade_out.min(d.len.saturating_sub(d.fade_in)),
                    Modo::Ganancia => d.gain = c.gain,
                    Modo::Estirar | Modo::Rango | Modo::Cruzado => {}
                }
            }
        }
        drop(pistas);
        self.e.cambios.set(true);
        self.area.queue_draw();
    }

    /// Lleva el inicio de la región elegida (y las de su grupo) a la rejilla más cercana.
    pub fn cuantizar_region(&self) -> bool {
        let Some((k, j)) = self.e.region.get() else { return false };
        let Some(c) = self.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return false };
        let sr = self.sr();
        let g = self.rejilla();
        let nuevo = ((c.start as f64 / sr / g).round() * g * sr) as u64;
        self.e.paso(false);
        let mut todas = self.vinculadas(k, &c);
        todas.push((k, j));
        let mut pistas = self.e.pistas.borrow_mut();
        for (i, jj) in todas {
            let x = &mut pistas[i].clips[jj];
            x.start = (x.start as i64 + nuevo as i64 - c.start as i64).max(0) as u64;
        }
        drop(pistas);
        self.e.reconstruir();
        self.area.queue_draw();
        true
    }

    /// ¿La pista `k` está en un grupo con edición vinculada?
    fn edicion_vinculada(&self, k: usize) -> bool {
        let g = self.e.pistas.borrow().get(k).and_then(|p| p.grupo);
        g.is_some_and(|g| self.e.grupos.borrow().get(g).is_some_and(|g| g.edicion))
    }

    /// Regiones de las otras pistas del grupo que empiezan y duran como `c` (±10 ms): se editan con
    /// ella. Vacío si la pista no está en un grupo con edición vinculada.
    fn vinculadas(&self, k: usize, c: &engine::Clip) -> Vec<(usize, usize)> {
        if !self.edicion_vinculada(k) {
            return vec![];
        }
        let tol = (0.01 * self.sr()) as i64;
        let pistas = self.e.pistas.borrow();
        self.e
            .grupo_de(k)
            .into_iter()
            .filter(|&i| i != k)
            .flat_map(|i| {
                pistas[i]
                    .clips
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| (x.start as i64 - c.start as i64).abs() <= tol && (x.len as i64 - c.len as i64).abs() <= tol)
                    .map(move |(jj, _)| (i, jj))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// Cambia armar (0), monitoreo (1), mute (2) o solo (3) de la pista `k` y de su grupo.
    fn alternar(&self, k: usize, cual: u8) {
        let grupo = self.e.grupo_de(k);
        let pistas = self.e.pistas.borrow();
        let de = |p: &engine::Params| -> bool {
            match cual {
                0 => p.arm.load(Relaxed),
                1 => p.monitor.load(Relaxed),
                2 => p.mute.load(Relaxed),
                _ => p.solo.load(Relaxed),
            }
        };
        let nuevo = !de(&pistas[k].params);
        for i in grupo {
            let p = &pistas[i].params;
            match cual {
                0 => p.arm.store(nuevo, Relaxed),
                1 => p.monitor.store(nuevo, Relaxed),
                2 => p.mute.store(nuevo, Relaxed),
                _ => p.solo.store(nuevo, Relaxed),
            }
        }
    }

    /// La pista y el tiempo (s) bajo un punto del arreglo (para soltar archivos).
    pub fn lugar_en(&self, x: f64, y: f64) -> (Option<usize>, f64) {
        let pista = self.pista_en(y).map(|(k, _, _)| k);
        (pista, self.ajustar(self.tiempo_en(x.max(cabecera()))))
    }

    /// Copia la región elegida (y la borra si `cortar`).
    pub fn copiar_region(&self, cortar: bool) -> bool {
        let Some((k, j)) = self.e.region.get() else { return false };
        let Some(c) = self.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return false };
        *self.e.portapapeles.borrow_mut() = Some(c);
        if cortar {
            self.borrar_region();
        }
        true
    }

    /// Pega la región copiada en la pista elegida, en el cursor (ajustado a la rejilla).
    pub fn pegar_region(&self) -> Result<(), &'static str> {
        let Some(c) = self.e.portapapeles.borrow().clone() else { return Err("No hay ninguna región copiada") };
        let Some(k) = self.e.elegida.get() else { return Err("Elige una pista") };
        let midi = c.notes().is_some();
        let tipo = self.e.pistas.borrow().get(k).map(|p| p.tipo);
        if tipo.is_none() || (midi != (tipo == Some(nucleo::pista::TipoPista::Instrumento))) {
            return Err("Esa región no va en esta pista (audio en pistas de audio, MIDI en las de instrumento)");
        }
        let sr = self.sr();
        let pos = self.e.motor.as_ref().map_or(0.0, |m| m.motor.pos.load(Relaxed) as f64 / sr);
        self.e.paso(false);
        let mut pistas = self.e.pistas.borrow_mut();
        pistas[k].clips.push(engine::Clip { start: (self.ajustar(pos) * sr) as u64, ..c });
        let j = pistas[k].clips.len() - 1;
        drop(pistas);
        self.e.region.set(Some((k, j)));
        self.e.reconstruir();
        self.actualizar_rango();
        Ok(())
    }

    /// Borra la región elegida (Supr).
    pub fn borrar_region(&self) -> bool {
        let Some((k, j)) = self.e.region.get() else { return false };
        if self.e.pistas.borrow().get(k).is_none_or(|p| j >= p.clips.len()) {
            return false;
        }
        self.e.paso(false);
        self.e.quitar_clip(&mut self.e.pistas.borrow_mut()[k].clips, j);
        self.e.region.set(None);
        self.e.reconstruir();
        self.area.queue_draw();
        true
    }

    /// Menú del grupo de la pista `k` (desde su etiqueta): desagrupar o cambiarle el nombre.
    fn menu_grupo(&self, k: usize, x: f64, y: f64) {
        self.e.elegida.set(Some(k));
        let menu = gtk::gio::Menu::new();
        menu.append(Some("Desagrupar"), Some("app.desagrupar"));
        menu.append(Some("Cambiar el nombre del grupo…"), Some("app.renombrar-grupo"));
        let pop = gtk::PopoverMenu::from_model(Some(&menu));
        pop.set_parent(&self.area);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.set_has_arrow(true);
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }

    fn sonando(&self) -> bool {
        self.e.motor.as_ref().is_some_and(|m| m.motor.playing.load(Relaxed))
    }

    fn llevar_cursor(&self, segundos: f64) {
        if let Some(m) = &self.e.motor {
            m.motor.pos.store((segundos * m.motor.sample_rate as f64) as u64, Relaxed);
        }
    }

    fn sr(&self) -> f64 {
        self.e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64)
    }

    /// Largo de la canción (s): la región que más tarde termina (o el cursor, si va más lejos, como
    /// al grabar una toma nueva al final), más un margen para seguir.
    fn largo(&self) -> f64 {
        let fin = self.e.pistas.borrow().iter().flat_map(|p| &p.clips).map(|c| c.end()).max().unwrap_or(0);
        let pos = self.e.motor.as_ref().map_or(0, |m| m.motor.pos.load(Relaxed));
        (fin as u64).max(pos) as f64 / self.sr() + 30.0
    }

    /// Rango de la barra de desplazamiento según el largo, el zoom y el ancho visible.
    pub fn actualizar_rango(&self) {
        let vista = (self.area.width() as f64 - cabecera()).max(1.0);
        let total = (self.largo() * self.zoom.get()).max(vista);
        self.hadj.configure(self.hadj.value().min(total - vista), 0.0, total, 40.0, vista * 0.9, vista);
        self.area.queue_draw();
    }

    /// Muestra u oculta columnas de la cabecera (máscara de `COL_*`) y lo recuerda.
    pub fn poner_columnas(&self, m: u8) {
        COLUMNAS.with(|c| c.set(m));
        self.barra.set_margin_start(cabecera() as i32);
        let mut aj = nucleo::proyecto::Ajustes::cargar();
        aj.columnas_pista = m;
        aj.guardar();
        self.actualizar_rango();
    }

    /// Elige la pista `k` según las teclas del clic: Ctrl suma o quita, Mayús elige el tramo desde
    /// `previa` (la que estaba elegida), sin teclas queda sola.
    fn elegir_pistas(&self, k: usize, previa: Option<usize>) {
        let m = self.mods.get();
        let mut pistas = self.e.pistas.borrow_mut();
        if k >= pistas.len() {
            return;
        }
        if m.contains(gdk::ModifierType::CONTROL_MASK) {
            if !pistas.iter().any(|p| p.marcada)
                && let Some(p) = previa.filter(|&i| i != k).and_then(|i| pistas.get_mut(i))
            {
                p.marcada = true;
            }
            pistas[k].marcada = !pistas[k].marcada;
        } else if m.contains(gdk::ModifierType::SHIFT_MASK) {
            let a = previa.unwrap_or(k);
            for (i, p) in pistas.iter_mut().enumerate() {
                p.marcada = (a.min(k)..=a.max(k)).contains(&i);
            }
        } else {
            for (i, p) in pistas.iter_mut().enumerate() {
                p.marcada = i == k;
            }
        }
    }

    /// ¿El clic lleva Ctrl o Mayús (elegir varias pistas)?
    fn eligiendo_varias(&self) -> bool {
        self.mods.get().intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK)
    }

    pub fn redibujar(&self) {
        self.actualizar_rango();
    }

    /// Zoom por un factor, anclado en la x del mouse (o en el cursor si no hay).
    pub fn zoom_por(&self, factor: f64, x: Option<f64>) {
        let ancla = x.map(|x| (x - cabecera()).max(0.0)).unwrap_or_else(|| {
            let pos = self.e.motor.as_ref().map_or(0.0, |m| m.motor.pos.load(Relaxed) as f64 / m.motor.sample_rate as f64);
            (pos * self.zoom.get() - self.hadj.value()).max(0.0)
        });
        let t = (ancla + self.hadj.value()) / self.zoom.get();
        let nuevo = (self.zoom.get() * factor).clamp(2.0, 4000.0);
        self.zoom.set(nuevo);
        self.actualizar_rango();
        self.hadj.set_value((t * nuevo - ancla).max(0.0));
        self.area.queue_draw();
    }

    /// Cursor de reproducción (en el refresco): lo ubica y, si sigue la reproducción y se sale de la
    /// vista, corre la vista para seguirlo.
    /// Cambiaron los niveles: solo se repinta la capa de los vúmetros.
    pub fn medidores(&self) {
        self.vus.queue_draw();
    }

    /// Un vúmetro fino por pista al borde derecho de la cabecera (verde, amarillo, rojo arriba).
    /// Fader de volumen y vúmetro de cada pista en su cabecera: riel oscuro con el nivel en degradé
    /// (verde, amarillo, rojo), la marca de pico que cae despacio, la tapa del fader y los dB. En las
    /// pistas bajas, solo un vúmetro vertical a la derecha.
    fn dibujar_vus(&self, cr: &cairo::Context, alto: f64) {
        let pistas = self.e.pistas.borrow();
        let niveles = self.e.niveles.borrow();
        let mut picos = self.picos.borrow_mut();
        picos.resize(pistas.len(), 0.0);
        cr.rectangle(0.0, REGLA, cabecera(), alto - REGLA);
        cr.clip();
        let fraccion = |n: f32| (((20.0 * n.max(1e-6).log10() + 60.0) / 66.0).clamp(0.0, 1.0)) as f64;
        let (filas, _, fijo) = self.pantalla(&pistas, &self.e.carpetas.borrow());
        for (k, p) in pistas.iter().enumerate() {
            let (y0, h) = filas[k];
            let f = fraccion(niveles.get(k).copied().unwrap_or(0.0));
            picos[k] = if f >= picos[k] { f } else { (picos[k] - 0.006).max(0.0) };
            if h <= 0.0 || y0 + h < REGLA || y0 > alto || (!p.fijada && y0 + h - 34.0 < REGLA + fijo) {
                continue;
            }
            // Las pistas de video no tienen sonido propio: sin fader ni vúmetro.
            if p.tipo == nucleo::pista::TipoPista::Video {
                continue;
            }
            match Self::riel_fader(y0, h) {
                Some((x0, x1, fy)) => {
                    let ancho = x1 - x0;
                    // Riel.
                    redondeado(cr, x0, fy - 3.0, ancho, 6.0, 3.0);
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
                    let _ = cr.fill();
                    // Nivel en degradé continuo.
                    if f > 0.0 {
                        let g = cairo::LinearGradient::new(x0, 0.0, x1, 0.0);
                        g.add_color_stop_rgb(0.0, 0.2, 0.75, 0.55);
                        g.add_color_stop_rgb(0.72, 0.35, 0.85, 0.45);
                        g.add_color_stop_rgb(0.86, 0.98, 0.8, 0.3);
                        g.add_color_stop_rgb(1.0, 0.98, 0.3, 0.27);
                        redondeado(cr, x0, fy - 3.0, (ancho * f).max(3.0), 6.0, 3.0);
                        let _ = cr.set_source(&g);
                        let _ = cr.fill();
                    }
                    // Pico.
                    if picos[k] > 0.01 {
                        cr.set_source_rgba(1.0, 1.0, 1.0, 0.85);
                        cr.rectangle(x0 + ancho * picos[k] - 1.0, fy - 3.0, 2.0, 6.0);
                        let _ = cr.fill();
                    }
                    // 0 dB.
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.25);
                    cr.rectangle(x0 + ancho * 60.0 / 66.0, fy - 5.0, 1.0, 10.0);
                    let _ = cr.fill();
                    // Tapa del fader en la posición del volumen.
                    let g = p.params.gain.get();
                    let px = x0 + ancho * engine::fader_pos(g) as f64;
                    redondeado(cr, px - 4.5, fy - 8.0, 9.0, 16.0, 3.0);
                    let tapa = cairo::LinearGradient::new(0.0, fy - 8.0, 0.0, fy + 8.0);
                    tapa.add_color_stop_rgb(0.0, 0.92, 0.94, 0.97);
                    tapa.add_color_stop_rgb(1.0, 0.68, 0.71, 0.77);
                    let _ = cr.set_source(&tapa);
                    let _ = cr.fill();
                    cr.set_source_rgba(0.1, 0.12, 0.15, 0.9);
                    cr.rectangle(px - 0.5, fy - 5.0, 1.0, 10.0);
                    let _ = cr.fill();
                    // dB.
                    cr.set_source_rgba(0.82, 0.85, 0.9, 1.0);
                    let t = if g <= 1e-6 { "−∞".to_string() } else { format!("{:+.1}", 20.0 * g.log10()) };
                    texto(cr, x1 + 9.0, fy + 3.5, &t, 9.5, true);
                }
                None => {
                    let (vx, vy0, vy1) = (NOMBRE - 12.0, y0 + 6.0, y0 + h - 7.0);
                    redondeado(cr, vx, vy0, 5.0, vy1 - vy0, 2.5);
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
                    let _ = cr.fill();
                    if f > 0.0 {
                        let g = cairo::LinearGradient::new(0.0, vy1, 0.0, vy0);
                        g.add_color_stop_rgb(0.0, 0.2, 0.75, 0.55);
                        g.add_color_stop_rgb(0.86, 0.98, 0.8, 0.3);
                        g.add_color_stop_rgb(1.0, 0.98, 0.3, 0.27);
                        let alto_v = (vy1 - vy0) * f;
                        redondeado(cr, vx, vy1 - alto_v, 5.0, alto_v, 2.5);
                        let _ = cr.set_source(&g);
                        let _ = cr.fill();
                    }
                }
            }
        }
    }

    /// Sigue el cursor cuadro a cuadro mientras suena (fluido, al ritmo del monitor, no a saltos de
    /// bloque de audio). Parado, da un último cuadro y se duerme: así no se piden 60 cuadros por
    /// segundo sin nada que mover (con la ventana maximizada en una pantalla ancha, eso solo ya
    /// cargaba la interfaz). El programa lo despierta cuando suena o el cursor cambia.
    pub fn despertar(self: &Rc<Self>) {
        if self.siguiendo.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        let suave = crate::suave::Suave::default();
        self.area.add_tick_callback(move |_, _| {
            let Some(a) = w.upgrade() else { return glib::ControlFlow::Break };
            let Some(m) = &a.e.motor else {
                a.siguiendo.set(false);
                return glib::ControlFlow::Break;
            };
            let sr = m.motor.sample_rate as f64;
            let sonando = m.motor.playing.load(Relaxed);
            let segundos = suave.pos(m.motor.pos.load(Relaxed), sr, sonando) / sr;
            a.tick(segundos, sonando, a.e.seguir.get());
            if sonando {
                glib::ControlFlow::Continue
            } else {
                a.siguiendo.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    pub fn tick(&self, segundos: f64, sonando: bool, seguir: bool) {
        let vista = (self.area.width() as f64 - cabecera()).max(1.0);
        let mut x = segundos * self.zoom.get() - self.hadj.value();
        // Mientras se arrastra algo (región, fader, rango, loop…) la vista no se corre sola: si no,
        // lo que se edita se mueve bajo el mouse.
        let arrastrando = self.arrastre.borrow().is_some()
            || self.auto.borrow().is_some()
            || self.acorde_arr.borrow().is_some()
            || self.fader_arr.get().is_some()
            || self.rango_ini.get().is_some()
            || self.regla.get().is_some()
            || self.marca_arr.get().is_some()
            || self.video_arr.get().is_some();
        if sonando && seguir && !arrastrando && (x > vista * 0.92 || x < 0.0) {
            // El rango tiene que alcanzar al cursor (al grabar más allá de la última región), si no
            // la barra recorta el valor y la vista no salta.
            if segundos * self.zoom.get() + vista > self.hadj.upper() {
                self.actualizar_rango();
            }
            self.hadj.set_value((segundos * self.zoom.get() - vista * 0.08).max(0.0));
            x = segundos * self.zoom.get() - self.hadj.value();
        }
        // Solo se redibuja la capa del cursor, y solo si se movió.
        let nuevo = if (0.0..=vista).contains(&x) { cabecera() + x } else { -1.0 };
        if (nuevo - self.cursor_x.get()).abs() >= 0.5 {
            self.cursor_x.set(nuevo);
            if nuevo < 0.0 {
                self.cursor.set_visible(false);
            } else {
                self.cursor.set_margin_start((nuevo.round() as i32 - ANCHO_CURSOR / 2).max(0));
                self.cursor.set_visible(true);
            }
        }
    }

    /// Para capturas (`QUANTUM_PRUEBA_ARREGLO`): cuatro acordes, un rango sobre las pistas 2 y 3 y
    /// los tiradores de la primera región a la vista.
    pub fn prueba(&self) {
        let c = self.compas();
        *self.e.acordes.borrow_mut() = ["Am", "F", "C", "G"].iter().enumerate().map(|(i, n)| nucleo::acordes::Acorde { inicio: i as f64 * 2.0 * c, fin: (i as f64 + 1.0) * 2.0 * c, nombre: n.to_string() }).collect();
        self.rango.set(Some((2.0 * c, 5.0 * c, 1, 2)));
        self.hover.set(Some((0, 0)));
        if let Some(c) = self.e.pistas.borrow_mut().get_mut(0).and_then(|p| p.clips.get_mut(0)) {
            c.gain = 0.5;
        }
        nucleo::pista::agrupar(&mut self.e.pistas.borrow_mut(), &mut self.e.grupos.borrow_mut(), &[0, 1]);
        *self.e.marcadores.borrow_mut() = vec![(0.0, "Intro".into()), (4.0 * c, "Estrofa".into()), (6.0 * c, "Coro".into())];
        for (k, icono) in ["bateria", "percusion", "bajo", "teclado"].iter().enumerate() {
            if let Some(p) = self.e.pistas.borrow_mut().get_mut(k) {
                p.icono = icono.to_string();
            }
        }
        let creada = nucleo::pista::crear_carpeta(&mut self.e.pistas.borrow_mut(), &mut self.e.carpetas.borrow_mut(), 2, 3);
        if let Some(i) = creada {
            let mut carpetas = self.e.carpetas.borrow_mut();
            if let Some(cp) = carpetas.get_mut(i) {
                cp.nombre = "Armonía".into();
                cp.plegada = std::env::var_os("QUANTUM_PRUEBA_PLEGADA").is_some();
            }
        }
        let vca = nucleo::pista::crear_vca(&mut self.e.pistas.borrow_mut(), &mut self.e.vcas.borrow_mut(), &[0, 1, 2]);
        if let Some(v) = vca {
            let mut vcas = self.e.vcas.borrow_mut();
            if let Some(v) = vcas.get_mut(v) {
                v.ganancia = 0.5;
                v.nombre = "Ritmo".into();
            }
        }
        self.e.aplicar_vcas();
        if std::env::var_os("QUANTUM_PRUEBA_FIJA").is_some() {
            if let Some(p) = self.e.pistas.borrow_mut().get_mut(3) {
                p.fijada = true;
            }
            self.offy.set(70.0);
        }
        if std::env::var_os("QUANTUM_PRUEBA_AUDIO").is_some() {
            // La región de Bass recortada, con su línea de ganancia de tres puntos.
            let sr = self.sr();
            if let Some(cl) = self.e.pistas.borrow_mut().get_mut(2).and_then(|p| p.clips.get_mut(0)) {
                let o = cl.offset;
                cl.offset = o + (2.0 * sr) as u64;
                cl.start += (2.0 * sr) as u64;
                cl.len = cl.len.saturating_sub((4.0 * sr) as u64);
                cl.ganancia = Some(std::sync::Arc::new(vec![(cl.offset + (1.0 * sr) as u64, 0.0), (cl.offset + (3.0 * sr) as u64, -9.0), (cl.offset + (6.0 * sr) as u64, 3.0)]));
            }
            self.e.region.set(Some((2, 0)));
        }
        if std::env::var_os("QUANTUM_PRUEBA_FX").is_some() {
            let sr = self.sr() as u32;
            if let Some(p) = self.e.pistas.borrow_mut().get_mut(0) {
                p.fx = [engine::FxKind::Compressor, engine::FxKind::Delay, engine::FxKind::Reverb, engine::FxKind::Drive, engine::FxKind::AutoFiltro, engine::FxKind::EqPro].into_iter().map(|k| std::sync::Arc::new(engine::Fx::new(k, sr))).collect();
            }
            self.e.elegida.set(Some(0));
            self.e.reconstruir();
            *self.e.controles.borrow_mut() = nucleo::controles::Controles::nuevo(vec![(7, "vol:0".into()), (10, "pan:0".into()), (74, "fx:0:1:0".into())]);
        }
        // Que suene, para ver los vúmetros.
        if let Some(m) = &self.e.motor {
            m.motor.playing.store(true, Relaxed);
        }
        if let Some(p) = self.e.pistas.borrow_mut().get_mut(3) {
            p.marcada = true;
        }
        self.area.queue_draw();
    }

    /// El marcador bajo la x (en su banderita).
    fn marca_en(&self, x: f64) -> Option<usize> {
        let (offx, zoom) = (self.hadj.value(), self.zoom.get());
        self.e.marcadores.borrow().iter().enumerate().rev().find_map(|(i, (t, n))| {
            let xm = cabecera() + t * zoom - offx;
            (x >= xm - 3.0 && x <= xm + ancho_marca(n)).then_some(i)
        })
    }

    /// Clic en un marcador: lleva el cursor ahí y lo toma para moverlo.
    fn presionar_marca(&self, x: f64) {
        let Some(i) = self.marca_en(x) else { return };
        let t = self.e.marcadores.borrow()[i].0;
        self.llevar_cursor(t);
        self.e.paso(false);
        self.marca_arr.set(Some((i, t)));
    }

    fn arrastrar_marca(&self, dx: f64) -> bool {
        let Some((i, t0)) = self.marca_arr.get() else { return false };
        if let Some(m) = self.e.marcadores.borrow_mut().get_mut(i) {
            let nuevo = self.ajustar(t0 + dx / self.zoom.get()).max(0.0);
            // El color va con la marca.
            for c in self.e.marcas_color.borrow_mut().iter_mut().filter(|c| (c.0 - m.0).abs() < 1e-6) {
                c.0 = nuevo;
            }
            m.0 = nuevo;
        }
        self.area.queue_draw();
        true
    }

    /// El color de la marca que está en `t` segundos (naranja si no se le eligió otro).
    fn color_marca(&self, t: f64) -> (f64, f64, f64) {
        rgb(self.e.marcas_color.borrow().iter().find(|c| (c.0 - t).abs() < 1e-6).map_or(0xD99433, |c| c.1))
    }

    /// Menú de un marcador: cambiarle el nombre, elegir su color o borrarlo.
    fn menu_marca(a: &Rc<Self>, i: usize, x: f64) {
        let Some(t) = a.e.marcadores.borrow().get(i).map(|m| m.0) else { return };
        let pop = gtk::Popover::new();
        pop.set_parent(&a.area);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, Y_ACORDES as i32, 1, 1)));
        pop.add_css_class("panel-efectos");
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let titulo = gtk::Label::new(Some("MARCADOR"));
        titulo.add_css_class("menu-titulo");
        titulo.set_xalign(0.0);
        caja.append(&titulo);
        let renombrar = gtk::Button::with_label("Cambiar el nombre…");
        renombrar.add_css_class("menu-opcion");
        {
            let (a2, p) = (a.clone(), pop.clone());
            renombrar.connect_clicked(move |_| {
                p.popdown();
                a2.renombrar_marca(i, x);
            });
        }
        caja.append(&renombrar);
        // Colores: los de las pistas.
        let colores = gtk::FlowBox::new();
        colores.set_selection_mode(gtk::SelectionMode::None);
        colores.set_max_children_per_line(6);
        colores.set_min_children_per_line(6);
        for &c in nucleo::pista::COLORES.iter() {
            let b = gtk::Button::new();
            b.add_css_class("muestra-color");
            b.set_size_request(22, 22);
            let prov = gtk::CssProvider::new();
            prov.load_from_string(&format!("button {{ background: #{c:06X}; min-width: 22px; min-height: 22px; padding: 0; border-radius: 3px; border: 1px solid rgba(0,0,0,0.5); }}"));
            #[allow(deprecated)]
            b.style_context().add_provider(&prov, gtk::STYLE_PROVIDER_PRIORITY_USER);
            let (a2, p) = (a.clone(), pop.clone());
            b.connect_clicked(move |_| {
                let mut v = a2.e.marcas_color.borrow_mut();
                v.retain(|m| (m.0 - t).abs() >= 1e-6);
                v.push((t, c));
                drop(v);
                a2.e.cambios.set(true);
                a2.area.queue_draw();
                p.popdown();
            });
            colores.insert(&b, -1);
        }
        caja.append(&colores);
        let borrar = gtk::Button::with_label("Borrar el marcador");
        borrar.add_css_class("menu-opcion");
        borrar.add_css_class("menu-peligro");
        {
            let (a2, p) = (a.clone(), pop.clone());
            borrar.connect_clicked(move |_| {
                p.popdown();
                a2.e.paso(false);
                if i < a2.e.marcadores.borrow().len() {
                    a2.e.marcadores.borrow_mut().remove(i);
                }
                a2.e.cambios.set(true);
                a2.area.queue_draw();
            });
        }
        caja.append(&borrar);
        pop.set_child(Some(&caja));
        pop.connect_closed(|p| p.unparent());
        pop.popup();
    }

    /// Ponerle nombre a un marcador.
    fn renombrar_marca(&self, i: usize, x: f64) {
        let Some(actual) = self.e.marcadores.borrow().get(i).map(|m| m.1.clone()) else { return };
        let pop = gtk::Popover::new();
        pop.set_parent(&self.area);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, Y_ACORDES as i32, 1, 1)));
        let entrada = gtk::Entry::new();
        entrada.set_text(&actual);
        entrada.set_placeholder_text(Some("Intro, Estrofa, Coro…"));
        pop.set_child(Some(&entrada));
        let (e, area, p2) = (self.e.clone(), self.area.clone(), pop.clone());
        entrada.connect_activate(move |en| {
            let t = en.text().trim().to_string();
            if !t.is_empty() {
                e.paso(false);
                if let Some(m) = e.marcadores.borrow_mut().get_mut(i) {
                    m.1 = t;
                }
                e.cambios.set(true);
                area.queue_draw();
            }
            p2.popdown();
        });
        pop.connect_closed(|p| p.unparent());
        pop.popup();
        entrada.grab_focus();
        entrada.select_region(0, -1);
    }

    /// Clic derecho en un lugar vacío: agregar una pista de cada tipo, o varias de una vez.
    fn menu_pistas(&self, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let (e, area) = (self.e.clone(), self.area.clone());
        let accion = |nombre: &'static str| {
            let area = area.clone();
            move || {
                let _ = area.activate_action(nombre, None);
            }
        };
        let items = vec![
            {
                let (e, area) = (e.clone(), area.clone());
                opcion("list-add-symbolic", "Agregar pistas…", "", move || crate::agregar_pistas::abrir(&e, &area, x, y))
            },
            Item::Separador,
            opcion("video-x-generic-symbolic", "Importar video…", "", accion("app.importar-video")),
            Item::Separador,
            opcion("insert-link-symbolic", "Agrupar las pistas elegidas", "Ctrl+G", accion("app.agrupar")),
            opcion("folder-new-symbolic", "Poner las elegidas en una carpeta", "Ctrl+Mayús+F", accion("app.crear-carpeta")),
            opcion("go-top-symbolic", "Fijar arriba / soltar", "", accion("app.fijar")),
            opcion("view-continuous-symbolic", "Igualar el alto de las pistas", "", accion("app.igualar-alto")),
            opcion("bookmark-new-symbolic", "Agregar marcador en el cursor", "M", accion("app.marcador")),
        ];
        mostrar(&self.area, x, y, items);
    }

    /// Menú de la pista `k` (clic derecho en su cabecera). Si está entre las elegidas, las opciones
    /// van a todas las elegidas.
    fn menu_pista(a: &Rc<Self>, k: usize, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let e = a.e.clone();
        // La pista queda elegida; si no estaba entre las marcadas, queda sola.
        {
            let mut ps = e.pistas.borrow_mut();
            if !ps[k].marcada {
                for (i, p) in ps.iter_mut().enumerate() {
                    p.marcada = i == k;
                }
            }
        }
        e.elegida.set(Some(k));
        a.area.queue_draw();
        let (nombre, grupo, fijada, desactivada) = {
            let p = &e.pistas.borrow()[k];
            (p.nombre.clone(), p.grupo.is_some(), p.fijada, p.desactivada)
        };
        let accion = |nombre: &'static str| {
            let area = a.area.clone();
            move || {
                let _ = area.activate_action(nombre, None);
            }
        };
        let con = |f: Box<dyn Fn(&Rc<App>, &[usize])>| {
            let e = e.clone();
            let area = a.area.clone();
            move || {
                let elegidas = e.marcadas();
                f(&e, &elegidas);
                e.cambios.set(true);
                area.queue_draw();
            }
        };
        let w = Rc::downgrade(a);
        let entrada = {
            let p = &e.pistas.borrow()[k];
            (p.tipo == nucleo::pista::TipoPista::Audio && !p.bus).then_some(p.entrada)
        };
        let mut items = vec![Item::Titulo(nombre)];
        // Alto de las pistas elegidas: los altos con nombre y «Ajustar a la ventana».
        {
            let actual = e.pistas.borrow()[k].alto;
            items.push(Item::Titulo("Alto de la pista · Alt+− / Alt++".into()));
            for (nombre, h) in nucleo::pista::ALTOS {
                let w = Rc::downgrade(a);
                let marca = if (actual - h).abs() < 0.5 { "  ✓" } else { "" };
                items.push(opcion("view-continuous-symbolic", format!("{nombre}{marca}"), "", move || {
                    if let Some(a) = w.upgrade() {
                        a.poner_alto(Some(h));
                    }
                }));
            }
            let w = Rc::downgrade(a);
            items.push(opcion("zoom-fit-best-symbolic", "Ajustar a la ventana", "", move || {
                if let Some(a) = w.upgrade() {
                    a.poner_alto(None);
                }
            }));
            items.push(Item::Separador);
        }
        if let Some(en) = entrada {
            let (e2, area) = (e.clone(), a.area.clone());
            items.push(opcion("audio-input-microphone-symbolic", format!("Entrada: {}…", crate::inspector::nombre_entrada(&e, en)), "", move || {
                let ks: Vec<usize> = e2.marcadas().into_iter().filter(|&i| e2.pistas.borrow().get(i).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Audio && !p.bus)).collect();
                crate::inspector::menu_entrada(&e2, &area, x, y, ks);
            }));
        }
        {
            let (e2, area, actual) = (e.clone(), a.area.clone(), e.pistas.borrow()[k].color);
            items.push(opcion("applications-graphics-symbolic", "Color…", "", move || {
                let e3 = e2.clone();
                crate::color_ui::elegir(&area, Some((x, y)), actual, move |c| crate::color_ui::aplicar(&e3, &e3.marcadas(), c));
            }));
            let (e2, area) = (e.clone(), a.area.clone());
            items.push(opcion("list-add-symbolic", "Agregar un efecto (insert)…", "", move || {
                crate::rack::agregar_efecto_en(&e2, &area, x, y, crate::efectos_ui::Cadena::Pista(k), None);
            }));
        }
        items.extend(vec![
            opcion("image-x-generic-symbolic", "Ícono de la pista…", "", move || {
                if let Some(a) = w.upgrade() {
                    a.elegir_imagen(k, x, y);
                }
            }),
            opcion("document-edit-symbolic", "Cambiar nombre", "F2", accion("app.renombrar")),
            opcion("edit-copy-symbolic", "Duplicar pista", "Ctrl+D", accion("app.duplicar")),
            opcion(
                if desactivada { "media-playback-start-symbolic" } else { "action-unavailable-symbolic" },
                if desactivada { "Activar la pista" } else { "Desactivar la pista" },
                "",
                con(Box::new(move |e, ks| {
                    e.paso(false);
                    for &i in ks {
                        if let Some(p) = e.pistas.borrow_mut().get_mut(i) {
                            p.desactivada = !desactivada;
                            p.params.mute.store(!desactivada, Relaxed);
                        }
                    }
                })),
            ),
            opcion("user-trash-symbolic", "Eliminar pista", "Ctrl+Supr", accion("app.eliminar")),
            Item::Separador,
            opcion("audio-volume-high-symbolic", "Automatizar volumen", "", con(Box::new(|e, ks| {
                for &i in ks {
                    if let Some(p) = e.pistas.borrow_mut().get_mut(i) {
                        p.auto_visible = true;
                        p.auto_param = 0;
                    }
                }
            }))),
            opcion("object-flip-horizontal-symbolic", "Automatizar panorama", "", con(Box::new(|e, ks| {
                for &i in ks {
                    if let Some(p) = e.pistas.borrow_mut().get_mut(i) {
                        p.auto_visible = true;
                        p.auto_param = 1;
                    }
                }
            }))),
            Item::Separador,
        ]);
        // Grabar con muchas entradas: armar todas las elegidas y darles entradas seguidas.
        {
            let canales = e.motor.as_ref().map_or(0, |m| m.motor.in_channels);
            items.push(opcion("media-record-symbolic", "Armar las elegidas para grabar", "", con(Box::new(|e, ks| {
                let pistas = e.pistas.borrow();
                let todas = ks.iter().all(|&i| pistas.get(i).is_some_and(|p| p.params.arm.load(Relaxed)));
                for &i in ks {
                    if let Some(p) = pistas.get(i).filter(|p| !p.bus && p.tipo != nucleo::pista::TipoPista::Video) {
                        p.params.arm.store(!todas, Relaxed);
                    }
                }
            }))));
            for (texto, estereo) in [("Entradas seguidas a las elegidas (1, 2, 3… mono)", false), ("Entradas seguidas a las elegidas (1-2, 3-4… estéreo)", true)] {
                items.push(opcion("audio-input-microphone-symbolic", texto, "", con(Box::new(move |e, ks| {
                    e.paso(false);
                    let n = nucleo::pista::entradas_seguidas(&mut e.pistas.borrow_mut(), ks, canales, estereo);
                    e.reconstruir();
                    *e.aviso.borrow_mut() = Some(format!("{n} pistas con entradas seguidas (la interfaz tiene {canales} canales)"));
                }))));
            }
            items.push(Item::Separador);
        }
        // Tomas y playlists de esta pista.
        {
            let (n_tomas, visibles, playlist, otras) = {
                let p = &e.pistas.borrow()[k];
                (p.tomas.len(), p.tomas_visibles, p.playlist.clone(), p.playlists.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>())
            };
            // Hace `f` sobre esta pista (con su paso para deshacer) y redibuja.
            let sobre = |f: Box<dyn Fn(&mut nucleo::pista::Pista) -> Option<String>>| {
                let (e, w) = (e.clone(), Rc::downgrade(a));
                move || {
                    e.paso(false);
                    let aviso = e.pistas.borrow_mut().get_mut(k).and_then(|p| f(p));
                    if let Some(t) = aviso {
                        *e.aviso.borrow_mut() = Some(t);
                    }
                    e.cambios.set(true);
                    e.reconstruir();
                    if let Some(a) = w.upgrade() {
                        a.actualizar_rango();
                    }
                }
            };
            items.push(Item::Titulo(format!("Playlist «{playlist}»{}", if n_tomas > 0 { format!(" · {n_tomas} tomas") } else { String::new() })));
            if n_tomas > 0 {
                items.push(opcion("view-list-symbolic", if visibles { "Ocultar las tomas" } else { "Mostrar las tomas (comping)" }, "", sobre(Box::new(move |p| {
                    p.tomas_visibles = !visibles;
                    None
                }))));
                items.push(opcion("object-merge-symbolic", "Aplanar: quedarse con lo armado y olvidar las tomas", "", sobre(Box::new(|p| {
                    nucleo::tomas::aplanar(p);
                    Some("Tomas aplanadas: la pista queda como está".into())
                }))));
            }
            items.push(opcion("list-add-symbolic", "Nueva playlist (vacía)", "", sobre(Box::new(|p| Some(format!("Playlist nueva «{}»", nucleo::tomas::nueva_playlist(p, false)))))));
            items.push(opcion("edit-copy-symbolic", "Duplicar la playlist", "", sobre(Box::new(|p| Some(format!("Playlist «{}»", nucleo::tomas::nueva_playlist(p, true)))))));
            {
                let (e2, area, w) = (e.clone(), a.area.clone(), Rc::downgrade(a));
                let actual = playlist.clone();
                items.push(opcion("document-edit-symbolic", "Cambiar el nombre de la playlist…", "", move || {
                    let pop = gtk::Popover::new();
                    pop.set_parent(&area);
                    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                    let entrada = gtk::Entry::new();
                    entrada.set_text(&actual);
                    pop.set_child(Some(&entrada));
                    let (e3, pop2, w2) = (e2.clone(), pop.clone(), w.clone());
                    entrada.connect_activate(move |en| {
                        e3.paso(false);
                        let ok = e3.pistas.borrow_mut().get_mut(k).is_some_and(|p| nucleo::tomas::renombrar_playlist(p, &en.text()));
                        if ok {
                            e3.cambios.set(true);
                            pop2.popdown();
                            if let Some(a) = w2.upgrade() {
                                a.area.queue_draw();
                            }
                        } else {
                            e3.descartar_paso();
                        }
                    });
                    pop.connect_closed(|p| {
                        let p = p.clone();
                        glib::idle_add_local_once(move || p.unparent());
                    });
                    pop.popup();
                    entrada.grab_focus();
                }));
            }
            if !otras.is_empty() {
                items.push(opcion("user-trash-symbolic", "Borrar esta playlist", "", sobre(Box::new(|p| nucleo::tomas::borrar_playlist(p).then(|| format!("Ahora en «{}»", p.playlist))))));
                for nombre in otras {
                    let n2 = nombre.clone();
                    items.push(opcion("go-next-symbolic", format!("Pasar a «{nombre}»"), "", sobre(Box::new(move |p| nucleo::tomas::cambiar_playlist(p, &n2).then(|| format!("Playlist «{n2}»"))))));
                }
            }
        }
        items.extend(vec![
            Item::Separador,
            opcion("go-top-symbolic", if fijada { "Soltar (deja de estar fijada)" } else { "Fijar arriba" }, "", accion("app.fijar")),
            if grupo { opcion("edit-cut-symbolic", "Desagrupar", "Ctrl+Mayús+G", accion("app.desagrupar")) } else { opcion("insert-link-symbolic", "Agrupar las elegidas", "Ctrl+G", accion("app.agrupar")) },
            opcion("folder-new-symbolic", "Mover a una carpeta nueva", "Ctrl+Mayús+F", accion("app.crear-carpeta")),
            opcion("folder-new-symbolic", "Mover a una carpeta nueva con bus", "", accion("app.crear-carpeta-bus")),
            opcion("folder-new-symbolic", "Mover a una carpeta nueva con grupo", "", con(Box::new(|e, ks| {
                let (Some(&a0), Some(&b0)) = (ks.iter().min(), ks.iter().max()) else { return };
                e.paso(false);
                nucleo::pista::crear_carpeta(&mut e.pistas.borrow_mut(), &mut e.carpetas.borrow_mut(), a0, b0);
                let todas: Vec<usize> = (a0..=b0).collect();
                if todas.len() >= 2 {
                    nucleo::pista::agrupar(&mut e.pistas.borrow_mut(), &mut e.grupos.borrow_mut(), &todas);
                }
            }))),
            opcion("preferences-system-symbolic", "Crear VCA con las elegidas", "", accion("app.crear-vca")),
            Item::Separador,
            opcion("send-to-symbolic", "Enviar a un efecto nuevo (reverb)", "", con(Box::new(|e, ks| {
                let t = e.enviar_a_efecto(ks);
                *e.aviso.borrow_mut() = Some(t);
            }))),
            opcion("view-list-symbolic", "Enviar a un grupo nuevo (bus)", "", con(Box::new(|e, ks| {
                let t = e.enviar_a_grupo(ks);
                *e.aviso.borrow_mut() = Some(t);
            }))),
            {
                let e = e.clone();
                opcion("input-keyboard-symbolic", "Controlar el volumen con una perilla MIDI", "", move || e.aprender(format!("vol:{k}")))
            },
        ]);
        mostrar(&a.area, x, y, items);
    }

    /// Menú del loop y del rango (clic derecho en la regla o sobre el rango elegido).
    fn menu_loop(&self, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let looping = self.e.motor.as_ref().is_some_and(|m| m.motor.looping.load(Relaxed));
        let sr = self.sr();
        let (la, lb) = self.e.motor.as_ref().map_or((0.0, 0.0), |m| (m.motor.loop_start.load(Relaxed) as f64 / sr, m.motor.loop_end.load(Relaxed) as f64 / sr));
        let mut items = vec![Item::Titulo("LOOP Y RANGO".into())];
        if let Some((ta, tb, _, _)) = self.rango.get() {
            let (e, area) = (self.e.clone(), self.area.clone());
            items.push(opcion("media-playlist-repeat-symbolic", "Hacer loop con este rango", "", move || {
                if let Some(m) = &e.motor {
                    m.motor.loop_start.store((ta * sr) as u64, Relaxed);
                    m.motor.loop_end.store((tb * sr) as u64, Relaxed);
                    m.motor.looping.store(true, Relaxed);
                }
                e.looping.set(true);
                e.cambios.set(true);
                area.queue_draw();
            }));
            let area = self.area.clone();
            items.push(opcion("edit-delete-symbolic", "Borrar lo que hay en el rango", "Supr", move || {
                let _ = area.activate_action("app.borrar", None);
            }));
        }
        if lb > la {
            let area = self.area.clone();
            items.push(opcion("media-playlist-repeat-symbolic", if looping { "Apagar el loop" } else { "Encender el loop" }, "L", move || {
                // La misma acción que el botón Loop (así quedan iguales).
                let _ = area.activate_action("app.loop", None);
                area.queue_draw();
            }));
            let area = self.area.clone();
            items.push(opcion("edit-clear-symbolic", "Quitar el loop", "", move || {
                let _ = area.activate_action("app.quitar-loop", None);
            }));
        }
        if items.len() == 1 {
            items.push(opcion("dialog-information-symbolic", "Arrastra en la regla para marcar un loop", "", || {}));
        }
        mostrar(&self.area, x, y, items);
    }

    /// Elegir la imagen de referencia de la pista (cuadrícula de imágenes dibujadas).
    fn elegir_imagen(&self, k: usize, x: f64, y: f64) {
        let pop = gtk::Popover::new();
        pop.set_parent(&self.area);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.add_css_class("menu-quantum");
        let rejilla = gtk::FlowBox::new();
        rejilla.set_selection_mode(gtk::SelectionMode::None);
        rejilla.set_max_children_per_line(5);
        rejilla.set_min_children_per_line(5);
        let color = self.e.pistas.borrow().get(k).map_or(0x6DB4F2, |p| p.color);
        let rgb_p = rgb(color);
        for (clave, nombre) in std::iter::once(("", "Ninguna")).chain(crate::iconos_pista::ICONOS.iter().copied()) {
            let b = gtk::Button::new();
            b.add_css_class("imagen-pista");
            b.set_tooltip_text(Some(nombre));
            let caja = gtk::Box::new(gtk::Orientation::Vertical, 2);
            let dib = gtk::DrawingArea::new();
            dib.set_content_width(30);
            dib.set_content_height(30);
            let c = clave.to_string();
            dib.set_draw_func(move |_, cr, w, h| {
                if c.is_empty() {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.3);
                    cr.set_line_width(1.5);
                    cr.arc(w as f64 / 2.0, h as f64 / 2.0, 9.0, 0.0, 2.0 * PI);
                    cr.move_to(w as f64 / 2.0 - 6.0, h as f64 / 2.0 + 6.0);
                    cr.line_to(w as f64 / 2.0 + 6.0, h as f64 / 2.0 - 6.0);
                    let _ = cr.stroke();
                } else {
                    crate::iconos_pista::dibujar(cr, &c, 3.0, 3.0, 24.0, rgb_p);
                }
            });
            let l = gtk::Label::new(Some(nombre));
            l.add_css_class("info");
            l.set_max_width_chars(9);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            caja.append(&dib);
            caja.append(&l);
            b.set_child(Some(&caja));
            let (e, area, pop2, clave) = (self.e.clone(), self.area.clone(), pop.clone(), clave.to_string());
            b.connect_clicked(move |_| {
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.icono = clave.clone();
                }
                e.cambios.set(true);
                area.queue_draw();
                pop2.popdown();
            });
            rejilla.insert(&b, -1);
        }
        pop.set_child(Some(&rejilla));
        pop.connect_closed(|p| p.unparent());
        pop.popup();
    }

    /// Inserts en la cabecera (pistas altas): desde qué y, cuántos lugares entran y la x de la
    /// columna (la misma del fader).
    fn ranuras_cabecera(y0: f64, h: f64) -> (f64, usize, f64, f64) {
        let c = Cab::de(y0, h);
        let n = if columnas() & COL_INS_AE != 0 { 0 } else { c.inserts.1 };
        (c.inserts.0, n, 34.0, NOMBRE - 56.0)
    }

    /// El fader de volumen de la cabecera de una pista de alto `h` que empieza en `y0`: desde, hasta
    /// (x) y la y de su riel. `None` si la pista es baja (no lleva fader).
    fn riel_fader(y0: f64, h: f64) -> Option<(f64, f64, f64)> {
        Cab::de(y0, h).fader.map(|fy| (34.0, NOMBRE - 56.0, fy))
    }

    /// El botón de la cabecera bajo (x, y): 0 armar, 1 FX, 2 entrada, 3 automatización, 4 M, 5 S.
    fn boton_cabecera(y0: f64, h: f64, x: f64, y: f64) -> Option<usize> {
        let c = Cab::de(y0, h);
        if y < c.botones_y || y > c.botones_y + 20.0 {
            return None;
        }
        c.botones.iter().enumerate().find(|&(i, _)| {
            let bx = c.boton_x(i);
            x >= bx && x <= bx + 24.0
        }).map(|(_, &b)| b)
    }

    /// ¿(x, y) cae en el fader de la cabecera de la pista `k`?
    fn en_fader(&self, x: f64, y: f64) -> Option<usize> {
        if x >= NOMBRE {
            return None;
        }
        let (k, y0, h) = self.pista_en(y)?;
        if self.e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Video) {
            return None;
        }
        let (x0, x1, fy) = Self::riel_fader(y0, h)?;
        (x >= x0 - 6.0 && x <= x1 + 6.0 && (y - fy).abs() <= 8.0).then_some(k)
    }

    /// Una miniatura de video como superficie de Cairo (cargada una vez).
    fn miniatura(&self, ruta: &std::path::Path) -> Option<cairo::ImageSurface> {
        if let Some(s) = self.miniaturas.borrow().get(ruta) {
            return Some(s.clone());
        }
        let tex = gdk::Texture::from_filename(ruta).ok()?;
        let (w, h) = (tex.width(), tex.height());
        let stride = w as usize * 4;
        let mut datos = vec![0u8; stride * h as usize];
        tex.download(&mut datos, stride);
        let s = cairo::ImageSurface::create_for_data(datos, cairo::Format::ARgb32, w, h, stride as i32).ok()?;
        let mut m = self.miniaturas.borrow_mut();
        if m.len() > 600 {
            m.clear();
        }
        m.insert(ruta.to_path_buf(), s.clone());
        Some(s)
    }

    /// La región de una pista de video: barra del título y la tira de fotogramas (los del momento
    /// que corresponde a cada lugar).
    #[allow(clippy::too_many_arguments)]
    fn dibujar_video(&self, cr: &cairo::Context, rel: &str, inicio: f64, y: f64, h: f64, ancho: f64, (r, g, b): (f64, f64, f64)) {
        let datos = self.e.videos.borrow().get(rel).cloned();
        let (zoom, offx) = (self.zoom.get(), self.hadj.value());
        let x_de = |t: f64| cabecera() + t * zoom - offx;
        let dur = datos.as_ref().map_or(10.0, |d| d.0.duracion);
        let (x0, x1) = (x_de(inicio), x_de(inicio + dur));
        if x1 < cabecera() || x0 > ancho {
            return;
        }
        let (ry, rh) = (y + 4.0, h - 9.0);
        let (vx0, vx1) = (x0.max(cabecera() - 8.0), x1.min(ancho + 8.0));
        let _ = cr.save();
        redondeado(cr, vx0, ry, vx1 - vx0, rh, 5.0);
        cr.clip_preserve();
        cr.set_source_rgb(0.06, 0.065, 0.08);
        let _ = cr.fill();
        // Fotogramas.
        let alto_c = (rh - 16.0).max(10.0);
        let aspecto = datos.as_ref().map_or(16.0 / 9.0, |d| d.0.ancho as f64 / d.0.alto.max(1) as f64);
        let ancho_c = (alto_c * aspecto).max(12.0);
        match &datos {
            Some((_, carpeta, true)) => {
                let mut px = x0 + ((vx0 - x0) / ancho_c).floor().max(0.0) * ancho_c;
                while px < vx1 {
                    let t = (px - x0) / zoom;
                    if let Some(s) = self.miniatura(&nucleo::video::cuadro(carpeta, nucleo::video::indice(t))) {
                        let _ = cr.save();
                        cr.translate(px, ry + 16.0);
                        cr.scale(ancho_c / s.width() as f64, alto_c / s.height() as f64);
                        let _ = cr.set_source_surface(&s, 0.0, 0.0);
                        let _ = cr.paint();
                        let _ = cr.restore();
                    }
                    px += ancho_c;
                }
            }
            _ => {
                cr.set_source_rgba(0.79, 0.79, 0.79, 0.9);
                texto(cr, x0.max(cabecera()) + 8.0, ry + 16.0 + alto_c / 2.0 + 4.0, "Preparando los fotogramas…", 10.0, true);
            }
        }
        // Barra del título.
        cr.set_source_rgba(r, g, b, 0.9);
        cr.rectangle(vx0, ry, vx1 - vx0, 15.0);
        let _ = cr.fill();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        let nombre = std::path::Path::new(rel).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        texto(cr, x0.max(cabecera()) + 6.0, ry + 11.5, &format!("VIDEO · {nombre}"), 10.0, true);
        let _ = cr.restore();
        redondeado(cr, vx0, ry, vx1 - vx0, rh, 5.0);
        cr.set_source_rgba(r, g, b, 0.85);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
    }

    /// Segundos de un compás.
    fn compas(&self) -> f64 {
        let (n, d) = self.e.metrica.get();
        60.0 / self.e.bpm.get() as f64 * 4.0 / d.max(1) as f64 * n as f64
    }

    /// El acorde bajo la x (carril de acordes) y si está sobre su borde derecho.
    fn acorde_en(&self, x: f64) -> Option<(usize, bool)> {
        let t = self.tiempo_en(x);
        let zoom = self.zoom.get();
        self.e.acordes.borrow().iter().enumerate().find_map(|(i, c)| (t >= c.inicio && t <= c.fin).then_some((i, (c.fin - t) * zoom <= 6.0)))
    }

    /// Hace sonar un acorde por el instrumento de la pista elegida (como el teclado del piano roll).
    fn tocar_acorde(&self, nombre: &str) {
        let (Some(notas), Some(m)) = (nucleo::acordes::notas(nombre), self.e.motor.as_ref().map(|m| m.motor.clone())) else { return };
        if let Ok(mut tx) = m.midi_tx.lock() {
            for &k in &notas {
                let _ = tx.push([0x90, k, 90]);
            }
        }
        glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            if let Ok(mut tx) = m.midi_tx.lock() {
                for &k in &notas {
                    let _ = tx.push([0x80, k, 0]);
                }
            }
        });
    }

    /// Clic en el carril de acordes: toma el acorde para moverlo o alargarlo, y suena.
    fn presionar_acorde(&self, x: f64) {
        let Some((i, borde)) = self.acorde_en(x) else { return };
        self.e.paso(false);
        let c = self.e.acordes.borrow()[i].clone();
        self.tocar_acorde(&c.nombre);
        *self.acorde_arr.borrow_mut() = Some((i, borde, c));
    }

    fn arrastrar_acorde(&self, dx: f64) -> bool {
        let ar = self.acorde_arr.borrow();
        let Some((i, borde, o)) = ar.as_ref() else { return false };
        let d = dx / self.zoom.get();
        let mut v = self.e.acordes.borrow_mut();
        if let Some(c) = v.get_mut(*i) {
            if *borde {
                c.fin = self.ajustar(o.fin + d).max(o.inicio + 0.05);
            } else {
                let largo = o.fin - o.inicio;
                c.inicio = self.ajustar(o.inicio + d).max(0.0);
                c.fin = c.inicio + largo;
            }
        }
        drop(v);
        self.area.queue_draw();
        true
    }

    /// Acorde nuevo en el compás bajo la x (hasta el acorde siguiente, como mucho un compás), con
    /// el cifrado que sugiere el asistente; enseguida se abre para cambiarlo.
    fn nuevo_acorde(&self, x: f64) {
        let compas = self.compas();
        let inicio = (self.tiempo_en(x) / compas).floor() * compas;
        let (siguiente, anteriores): (f64, Vec<String>) = {
            let v = self.e.acordes.borrow();
            (v.iter().map(|c| c.inicio).filter(|&t| t > inicio).fold(f64::INFINITY, f64::min), v.iter().filter(|c| c.inicio < inicio).map(|c| c.nombre.clone()).collect())
        };
        let nombre = nucleo::asistente::sugerir(&anteriores, 0).0.first().map_or("C".to_string(), |s| s.0.clone());
        self.e.paso(false);
        let i = {
            let mut v = self.e.acordes.borrow_mut();
            v.push(nucleo::acordes::Acorde { inicio, fin: (inicio + compas).min(siguiente), nombre: nombre.clone() });
            v.sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
            v.iter().position(|c| c.inicio == inicio).unwrap_or(0)
        };
        self.e.cambios.set(true);
        self.tocar_acorde(&nombre);
        self.area.queue_draw();
        self.editar_acorde(i, x);
    }

    /// Cambiar el cifrado de un acorde: se escribe o se elige una de las sugerencias del asistente.
    fn editar_acorde(&self, i: usize, x: f64) {
        let Some(c) = self.e.acordes.borrow().get(i).cloned() else { return };
        let anteriores: Vec<String> = self.e.acordes.borrow().iter().take(i).map(|c| c.nombre.clone()).collect();
        let (sugerencias, tono, menor) = nucleo::asistente::sugerir(&anteriores, 1);
        let pop = gtk::Popover::new();
        pop.set_parent(&self.area);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, (Y_ACORDES + CARRIL) as i32, 1, 1)));
        pop.add_css_class("panel-efectos");
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let entrada = gtk::Entry::new();
        entrada.set_text(&c.nombre);
        entrada.set_placeholder_text(Some("Am, F#m7, Sol7, C/E…"));
        caja.append(&entrada);
        let info = gtk::Label::new(Some(&format!("Tonalidad estimada: {} · sugerencias:", nucleo::asistente::nombre_tonalidad(tono, menor))));
        info.add_css_class("info");
        info.set_xalign(0.0);
        caja.append(&info);
        let fila = gtk::FlowBox::new();
        fila.set_selection_mode(gtk::SelectionMode::None);
        fila.set_max_children_per_line(4);
        caja.append(&fila);
        pop.set_child(Some(&caja));
        let e = self.e.clone();
        let area = self.area.clone();
        let poner = Rc::new(move |nombre: &str| -> bool {
            if nucleo::acordes::notas(nombre).is_none() {
                return false;
            }
            e.paso(false);
            if let Some(c) = e.acordes.borrow_mut().get_mut(i) {
                c.nombre = nombre.to_string();
            }
            e.cambios.set(true);
            area.queue_draw();
            true
        });
        for (nombre, prob, grado) in sugerencias.into_iter().take(8) {
            let b = gtk::Button::with_label(&nombre);
            b.set_tooltip_text(Some(&format!("{grado} · {:.0} %", prob * 100.0)));
            let (poner, pop) = (poner.clone(), pop.clone());
            let n2 = nombre.clone();
            b.connect_clicked(move |_| {
                if poner(&n2) {
                    pop.popdown();
                }
            });
            fila.insert(&b, -1);
        }
        let pop2 = pop.clone();
        entrada.connect_activate(move |en| {
            let t = en.text().trim().to_string();
            if poner(&t) {
                pop2.popdown();
            } else {
                en.add_css_class("error");
            }
        });
        pop.connect_closed(|p| p.unparent());
        pop.popup();
        entrada.grab_focus();
    }

    /// Escribir el tempo (carril de tempo).
    fn editar_tempo(&self, x: f64) {
        let pop = gtk::Popover::new();
        pop.set_parent(&self.area);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, REGLA as i32, 1, 1)));
        let caja = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let l = gtk::Label::new(Some("Tempo (BPM)"));
        let giro = gtk::SpinButton::with_range(20.0, 300.0, 1.0);
        giro.set_value(self.e.bpm.get() as f64);
        caja.append(&l);
        caja.append(&giro);
        pop.set_child(Some(&caja));
        let (e, area) = (self.e.clone(), self.area.clone());
        // Cambia al momento (los cambios seguidos se deshacen juntos).
        giro.connect_value_changed(move |g| {
            e.paso(true);
            e.poner_tempo(g.value() as f32);
            area.queue_draw();
        });
        pop.connect_closed(|p| p.unparent());
        pop.popup();
        giro.grab_focus();
    }

    /// El rango marcado, en segundos (para el punch).
    pub fn rango_tiempo(&self) -> Option<(f64, f64)> {
        self.rango.get().map(|(a, b, _, _)| (a, b))
    }

    /// Borra lo que hay dentro del rango elegido en sus pistas (las regiones que lo cruzan se
    /// cortan en los bordes). Devuelve si había rango.
    pub fn borrar_rango(&self) -> bool {
        let Some((a, b, k0, k1)) = self.rango.get() else { return false };
        let sr = self.sr();
        let (fa, fb) = ((a * sr) as u64, (b * sr) as u64);
        self.e.paso(false);
        let mut pistas = self.e.pistas.borrow_mut();
        for p in pistas.iter_mut().take(k1 + 1).skip(k0) {
            let mut nuevas = Vec::with_capacity(p.clips.len());
            for c in p.clips.drain(..) {
                let fin = c.start + c.len;
                if fin <= fa || c.start >= fb {
                    nuevas.push(c);
                    continue;
                }
                if c.start < fa {
                    nuevas.push(engine::Clip { len: fa - c.start, fade_out: 0, ..c.clone() });
                }
                if fin > fb {
                    nuevas.push(engine::Clip { start: fb, offset: c.offset + (fb - c.start), len: fin - fb, fade_in: 0, ..c });
                }
            }
            p.clips = nuevas;
            // Shuffle: lo que seguía al rango se corre hasta su inicio.
            if self.e.modo_edicion.get() == nucleo::barajar::ModoEdicion::Shuffle {
                nucleo::barajar::cerrar_hueco(&mut p.clips, fa, fb - fa);
            }
        }
        drop(pistas);
        self.e.region.set(None);
        self.rango.set(None);
        self.e.reconstruir();
        let f = self.e.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        true
    }

    /// Clic en la fila de una carpeta (`dy` desde su borde de arriba).
    fn presionar_carpeta(&self, c: usize, x: f64, dy: f64) {
        let miembros = nucleo::pista::de_la_carpeta(&self.e.pistas.borrow(), c);
        if x < 30.0 {
            // La flecha: plegar o desplegar.
            if let Some(cp) = self.e.carpetas.borrow_mut().get_mut(c) {
                cp.plegada = !cp.plegada;
            }
            self.e.cambios.set(true);
        } else if x < cabecera() && (5.0..25.0).contains(&dy) && (BOTONES + 4.0 * 28.0..BOTONES + 4.0 * 28.0 + 24.0).contains(&x) {
            self.alternar_carpeta(&miembros, true);
        } else if x < cabecera() && (5.0..25.0).contains(&dy) && (BOTONES + 5.0 * 28.0..BOTONES + 5.0 * 28.0 + 24.0).contains(&x) {
            self.alternar_carpeta(&miembros, false);
        } else {
            // Elegir todas sus pistas.
            for (i, p) in self.e.pistas.borrow_mut().iter_mut().enumerate() {
                p.marcada = miembros.contains(&i);
            }
            self.e.elegida.set(miembros.first().copied());
        }
        self.area.queue_draw();
    }

    /// Mute (o solo) de todas las pistas de una carpeta: si todas lo tienen, se apaga; si no, se prende.
    fn alternar_carpeta(&self, miembros: &[usize], mute: bool) {
        let pistas = self.e.pistas.borrow();
        let de = |k: usize| if mute { &pistas[k].params.mute } else { &pistas[k].params.solo };
        let nuevo = !miembros.iter().all(|&k| de(k).load(Relaxed));
        for &k in miembros {
            de(k).store(nuevo, Relaxed);
        }
        self.e.cambios.set(true);
    }

    fn renombrar_carpeta(&self, c: usize, x: f64, y: f64) {
        let Some(actual) = self.e.carpetas.borrow().get(c).map(|c| c.nombre.clone()) else { return };
        let pop = gtk::Popover::new();
        pop.set_parent(&self.area);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let entrada = gtk::Entry::new();
        entrada.set_text(&actual);
        entrada.set_placeholder_text(Some("Batería, Voces, Guitarras…"));
        pop.set_child(Some(&entrada));
        let (e, area, p2) = (self.e.clone(), self.area.clone(), pop.clone());
        entrada.connect_activate(move |en| {
            let t = en.text().trim().to_string();
            if !t.is_empty() {
                e.paso(false);
                if let Some(cp) = e.carpetas.borrow_mut().get_mut(c) {
                    cp.nombre = t;
                }
                e.cambios.set(true);
                area.queue_draw();
            }
            p2.popdown();
        });
        pop.connect_closed(|p| p.unparent());
        pop.popup();
        entrada.grab_focus();
        entrada.select_region(0, -1);
    }

    /// Clic derecho en una carpeta: plegar, cambiar el nombre o quitarla.
    fn menu_carpeta(a: &Rc<Self>, c: usize, x: f64, y: f64) {
        let pop = gtk::Popover::new();
        pop.set_parent(&a.area);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.set_has_arrow(false);
        pop.add_css_class("panel-efectos");
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let plegada = a.e.carpetas.borrow().get(c).is_some_and(|c| c.plegada);
        let opciones: [(&str, u8); 3] = [(if plegada { "Desplegar" } else { "Plegar" }, 0), ("Cambiar el nombre…", 1), ("Quitar la carpeta (deja las pistas)", 2)];
        for (texto_b, que) in opciones {
            let b = gtk::Button::with_label(texto_b);
            b.add_css_class("fila-cancion");
            if let Some(l) = b.child().and_downcast::<gtk::Label>() {
                l.set_xalign(0.0);
            }
            let (e, area, pop2, w) = (a.e.clone(), a.area.clone(), pop.clone(), Rc::downgrade(a));
            b.connect_clicked(move |_| {
                pop2.popdown();
                match que {
                    0 => {
                        if let Some(cp) = e.carpetas.borrow_mut().get_mut(c) {
                            cp.plegada = !cp.plegada;
                        }
                    }
                    1 => {
                        // Después de que el menú se cierre (si no, la ventana queda tomada).
                        let w = w.clone();
                        gtk::glib::idle_add_local_once(move || {
                            if let Some(a) = w.upgrade() {
                                a.renombrar_carpeta(c, x, y);
                            }
                        });
                        return;
                    }
                    _ => {
                        e.paso(false);
                        nucleo::pista::quitar_carpeta(&mut e.pistas.borrow_mut(), &mut e.carpetas.borrow_mut(), c);
                    }
                }
                e.cambios.set(true);
                area.queue_draw();
            });
            caja.append(&b);
        }
        pop.set_child(Some(&caja));
        pop.connect_closed(|p| p.unparent());
        pop.popup();
    }

    /// Ayuda corta para lo que hay bajo el mouse.
    fn ayuda_en(&self, x: f64, y: f64) -> Option<String> {
        if let Some((c, _)) = self.carpeta_en(y) {
            let n = self.e.carpetas.borrow().get(c).map(|c| c.nombre.clone()).unwrap_or_default();
            return Some(format!("Carpeta «{n}»: la flecha la pliega · clic: elige sus pistas · M/S: todas · doble clic: nombre · clic derecho: más"));
        }
        if x < cabecera() {
            if y < ALTO_COMPASES {
                return None;
            }
            if y < Y_MARCAS {
                return Some("Regla de minutos y segundos".into());
            }
            if y < Y_ACORDES {
                return Some("Marcadores: M agrega uno en el cursor · doble clic para ponerle nombre".into());
            }
            if y < Y_TEMPO {
                return Some("Pista de acordes: doble clic agrega o cambia un acorde".into());
            }
            if y < REGLA {
                return Some("Pista de tempo: rueda o doble clic para cambiarlo".into());
            }
            if self.en_fader(x, y).is_some() {
                return Some("Volumen de la pista: arrastrar · doble clic: 0 dB".into());
            }
            let (_, y0, h) = self.pista_en(y)?;
            if let Some(i) = Self::boton_cabecera(y0, h, x, y) {
                return Some(["Armar para grabar", "Efectos de la pista", "Escuchar la entrada (monitoreo)", "Mostrar la automatización", "Silenciar (M)", "Solo (S)"][i].into());
            }
            let grupo = self.e.pistas.borrow().get(self.pista_en(y)?.0).and_then(|p| p.grupo);
            if let Some(g) = grupo.and_then(|g| self.e.grupos.borrow().get(g).map(|g| g.nombre.clone())) {
                return Some(format!("Grupo «{g}»: mute, solo, grabar, volumen y edición van juntos · Pista → Desagrupar (Ctrl+Mayús+G)"));
            }
            return (y < y0 + 48.0).then(|| "Clic: elegir · Ctrl+clic o Mayús+clic: elegir varias (Ctrl+G las agrupa) · Doble clic: nombre · Ctrl+rueda: alto".into());
        }
        if y < Y_MARCAS {
            return Some("Clic: llevar el cursor · Arrastrar: marcar el loop · Doble clic en el loop: quitarlo".into());
        }
        if y < Y_ACORDES {
            return Some(match self.marca_en(x) {
                Some(_) => "Clic: ir ahí · Arrastrar: mover · Doble clic: nombre · Clic derecho: borrar".into(),
                None => "Doble clic: agregar un marcador aquí (o M en el cursor)".into(),
            });
        }
        if y < Y_TEMPO {
            return Some(match self.acorde_en(x) {
                Some(_) => "Arrastra para mover (desde el borde: alargar) · Doble clic: cambiar · Clic derecho: borrar".into(),
                None => "Doble clic: agregar un acorde (sugerido por el asistente)".into(),
            });
        }
        if y < REGLA {
            return Some(format!("Tempo {:.0} BPM · Rueda: ±1 (Mayús ±10) · Doble clic: escribirlo", self.e.bpm.get()));
        }
        if self.e.herramienta.get() != 0 {
            return None;
        }
        match self.region_en(x, y)? {
            (_, _, Modo::FundidoEntrada) => Some("Fundido de entrada: arrastra".into()),
            (_, _, Modo::FundidoSalida) => Some("Fundido de salida: arrastra".into()),
            (_, _, Modo::Estirar) => Some("Estirar o encoger sin cambiar el tono".into()),
            (k, j, Modo::Ganancia) => {
                let g = self.e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).map_or(1.0, |c| c.gain);
                Some(format!("Ganancia del clip: {} · arrastra arriba o abajo · doble clic: 0 dB", texto_db(g)))
            }
            (_, _, Modo::Rango) => Some("Arrastrar: marcar un rango · clic: llevar el cursor (abajo: mover)".into()),
            (_, _, Modo::Cruzado) => Some("Fundido cruzado: arrastra desde la unión para hacerlo más largo".into()),
            (_, _, Modo::Inicio) => Some("Recortar el inicio".into()),
            (_, _, Modo::Fin) => Some("Recortar el final".into()),
            _ => None,
        }
    }

    /// Los carriles de acordes y de tempo, bajo la regla.
    fn dibujar_carriles(&self, cr: &cairo::Context, ancho: f64) {
        let (offx, zoom) = (self.hadj.value(), self.zoom.get());
        let x_de = |t: f64| cabecera() + t * zoom - offx;
        // Fondo y nombres en la columna de las cabeceras.
        for (y, fondo, nombre) in [(Y_SEG, 0.155, "MIN:SEG"), (Y_MARCAS, 0.148, "MARCADORES"), (Y_ACORDES, 0.142, "ACORDES"), (Y_TEMPO, 0.135, "TEMPO")] {
            cr.set_source_rgb(fondo, fondo + 0.008, fondo + 0.03);
            cr.rectangle(0.0, y, ancho, CARRIL);
            let _ = cr.fill();
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
            cr.rectangle(0.0, y + CARRIL - 1.0, ancho, 1.0);
            let _ = cr.fill();
            cr.set_source_rgba(0.56, 0.56, 0.56, 1.0);
            texto(cr, 14.0, y + 14.5, nombre, 9.0, true);
        }
        // Títulos de las columnas de la cabecera (en el carril de arriba).
        for (c, cx) in columnas_vista() {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.3);
            cr.rectangle(cx, Y_SEG, 1.0, REGLA - Y_SEG);
            let _ = cr.fill();
            let t = COLUMNAS_TODAS.iter().find(|x| x.0 == c).map_or("", |x| x.1).to_uppercase();
            cr.set_source_rgba(0.56, 0.56, 0.56, 1.0);
            texto(cr, cx + 8.0, Y_TEMPO + 14.5, &t, 8.5, true);
        }
        // Minutos y segundos: una marca cada tanto (que los números no se encimen) y rayitas.
        {
            let _ = cr.save();
            cr.rectangle(cabecera(), Y_SEG, ancho - cabecera(), CARRIL);
            cr.clip();
            let paso = [0.5f64, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0].into_iter().find(|&p| p * zoom >= 64.0).unwrap_or(600.0);
            let sub = paso / 5.0;
            let t0 = (offx / zoom / sub).floor().max(0.0) as i64;
            let t1 = ((offx + ancho) / zoom / sub).ceil() as i64;
            for i in t0..=t1 {
                let t = i as f64 * sub;
                let x = x_de(t);
                let mayor = i % 5 == 0;
                cr.set_source_rgba(1.0, 1.0, 1.0, if mayor { 0.40 } else { 0.14 });
                cr.rectangle(x, Y_SEG + if mayor { 10.0 } else { 15.0 }, 1.0, if mayor { 12.0 } else { 7.0 });
                let _ = cr.fill();
                if mayor {
                    cr.set_source_rgba(0.80, 0.80, 0.80, 0.9);
                    let txt = if paso < 1.0 { format!("{}:{:04.1}", (t / 60.0) as u64, t % 60.0) } else { format!("{}:{:02}", (t / 60.0) as u64, (t % 60.0).round() as u64) };
                    texto(cr, x + 4.0, Y_SEG + 15.0, &txt, 9.0, false);
                }
            }
            let _ = cr.restore();
        }
        let _ = cr.save();
        cr.rectangle(cabecera(), Y_MARCAS, ancho - cabecera(), 3.0 * CARRIL);
        cr.clip();
        // Compases (líneas finas).
        let compas = self.compas();
        let primero = (offx / zoom / compas).floor().max(0.0) as u64;
        let ultimo = ((offx + ancho) / zoom / compas).ceil() as u64;
        if compas * zoom >= 8.0 {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            for k in primero..=ultimo {
                cr.rectangle(x_de(k as f64 * compas), Y_MARCAS, 1.0, 3.0 * CARRIL);
            }
            let _ = cr.fill();
        }
        // Marcadores: una línea y una banderita con el nombre.
        for (t, nombre) in self.e.marcadores.borrow().iter() {
            let xm = x_de(*t);
            if xm < cabecera() - 160.0 || xm > ancho {
                continue;
            }
            let w = ancho_marca(nombre);
            let (mr, mg, mb) = self.color_marca(*t);
            redondeado(cr, xm, Y_MARCAS + 2.0, w, CARRIL - 4.0, 3.0);
            cr.set_source_rgba(mr, mg, mb, 0.95);
            let _ = cr.fill();
            cr.rectangle(xm, Y_MARCAS, 1.5, CARRIL);
            let _ = cr.fill();
            // Letra oscura sobre colores claros y blanca sobre los oscuros.
            if 0.299 * mr + 0.587 * mg + 0.114 * mb > 0.55 { cr.set_source_rgb(0.10, 0.08, 0.05) } else { cr.set_source_rgb(1.0, 1.0, 1.0) }
            texto(cr, xm + 5.0, Y_MARCAS + 15.0, nombre, 9.0, true);
        }
        // Acordes: cápsulas con el cifrado.
        for c in self.e.acordes.borrow().iter() {
            let (x0, x1) = (x_de(c.inicio), x_de(c.fin));
            if x1 < cabecera() || x0 > ancho {
                continue;
            }
            redondeado(cr, x0 + 1.0, Y_ACORDES + 2.0, (x1 - x0 - 2.0).max(4.0), CARRIL - 4.0, 4.0);
            cr.set_source_rgba(0.27, 0.52, 0.47, 0.85);
            let _ = cr.fill();
            cr.set_source_rgb(0.93, 0.98, 0.96);
            let _ = cr.save();
            cr.rectangle(x0, Y_ACORDES, (x1 - x0).max(0.0), CARRIL);
            cr.clip();
            texto(cr, x0.max(cabecera()) + 5.0, Y_ACORDES + 15.0, &c.nombre, 9.5, true);
            let _ = cr.restore();
        }
        // Tempo: el valor al comienzo y, si hay mapa de tempo, sus tramos.
        let sr = self.sr();
        let mapa = self.e.motor.as_ref().map(|m| m.motor.tempo.load_full()).unwrap_or_default();
        cr.set_source_rgba(0.95, 0.62, 0.3, 0.9);
        cr.set_line_width(1.5);
        let y_bpm = |b: f32| Y_TEMPO + CARRIL - 3.0 - ((b as f64 - 40.0) / 200.0).clamp(0.0, 1.0) * (CARRIL - 6.0);
        if mapa.len() > 1 {
            for (i, &(f, b)) in mapa.iter().enumerate() {
                let x0 = x_de(f as f64 / sr).max(cabecera());
                let x1 = mapa.get(i + 1).map_or(ancho, |s| x_de(s.0 as f64 / sr));
                cr.move_to(x0, y_bpm(b));
                cr.line_to(x1, y_bpm(b));
                texto(cr, x0 + 4.0, Y_TEMPO + 15.0, &format!("{b:.0}"), 9.0, true);
            }
        } else {
            cr.move_to(cabecera(), y_bpm(self.e.bpm.get()));
            cr.line_to(ancho, y_bpm(self.e.bpm.get()));
        }
        let _ = cr.stroke();
        let (n, d) = self.e.metrica.get();
        // El valor en una cápsula, para que la línea no lo tape.
        redondeado(cr, cabecera() + 3.0, Y_TEMPO + 2.0, 92.0, CARRIL - 4.0, 4.0);
        cr.set_source_rgb(0.2, 0.17, 0.15);
        let _ = cr.fill();
        cr.set_source_rgba(0.98, 0.8, 0.6, 1.0);
        texto(cr, cabecera() + 8.0, Y_TEMPO + 15.0, &format!("{:.0} BPM · {n}/{d}", self.e.bpm.get()), 9.0, true);
        let _ = cr.restore();
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        let (offx, zoom, sr) = (self.hadj.value(), self.zoom.get(), self.sr());
        let pistas = self.e.pistas.borrow();
        let grupos = self.e.grupos.borrow();
        let carpetas = self.e.carpetas.borrow();
        let (filas, cabeceras, alto_fijo) = self.pantalla(&pistas, &carpetas);
        // Primero las que se desplazan y al final las fijadas (quedan encima).
        let orden: Vec<usize> = (0..pistas.len()).filter(|&k| !pistas[k].fijada).chain((0..pistas.len()).filter(|&k| pistas[k].fijada)).collect();
        let alto_carpeta = nucleo::pista::ALTO_CARPETA as f64;
        let elegida = self.e.elegida.get();
        // Gris oscuro (no negro): carriles, cabeceras y regla en tres tonos cercanos.
        cr.set_source_rgb(0.149, 0.149, 0.149);
        let _ = cr.paint();
        // ── Carriles y regiones (recortados a la zona de carriles) ──
        let _t_sec = crate::medir::Lapso::nuevo("arreglo: carriles");
        let _ = cr.save();
        cr.rectangle(cabecera(), REGLA, ancho - cabecera(), alto - REGLA);
        cr.clip();
        let x_de = |segundos: f64| cabecera() + segundos * zoom - offx;
        for (k, p) in orden.iter().map(|&k| (k, &pistas[k])) {
            let (y, h) = filas[k];
            if h <= 0.0 || y + h < REGLA || y > alto {
                continue;
            }
            // Las que se desplazan no se dibujan sobre la zona de las fijadas.
            let _ = cr.save();
            if !p.fijada {
                cr.rectangle(0.0, REGLA + alto_fijo, ancho, alto);
                cr.clip();
            } else {
                cr.set_source_rgb(0.165, 0.165, 0.165);
                cr.rectangle(cabecera(), y, ancho - cabecera(), h);
                let _ = cr.fill();
            }
            if elegida == Some(k) || p.marcada {
                cr.set_source_rgba(0.941, 0.525, 0.176, if elegida == Some(k) { 0.10 } else { 0.07 });
                cr.rectangle(cabecera(), y, ancho - cabecera(), h);
                let _ = cr.fill();
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            cr.rectangle(cabecera(), y + h - 1.0, ancho - cabecera(), 1.0);
            let _ = cr.fill();
            let (r, g, b) = rgb(p.color);
            let apagada = p.params.mute.load(Relaxed);
            for (j_region, c) in p.clips.iter().enumerate() {
                let (x0, x1) = (x_de(c.start as f64 / sr), x_de((c.start + c.len) as f64 / sr));
                if x1 < cabecera() || x0 > ancho {
                    continue;
                }
                let (ry, rh) = (y + 4.0, h - 9.0);
                // Solo la parte visible del rectángulo (las regiones largas no pesan nada).
                let (vx0, vx1) = (x0.max(cabecera() - 8.0), x1.min(ancho + 8.0));
                let silenciada = c.gain <= 0.0;
                let elegida_r = self.e.region.get() == Some((k, j_region));
                let alfa = if apagada || silenciada { 0.45 } else { 1.0 };
                // Cuerpo de color pleno (un poco más claro arriba), borde más oscuro; la elegida, con
                // borde blanco.
                redondeado(cr, vx0, ry, (vx1 - vx0).max(3.0), rh, 4.0);
                let cuerpo = cairo::LinearGradient::new(0.0, ry, 0.0, ry + rh);
                // Opaco y luminoso: el color de la pista se ve pleno sobre el fondo oscuro.
                cuerpo.add_color_stop_rgba(0.0, (r * 1.14).min(1.0), (g * 1.14).min(1.0), (b * 1.14).min(1.0), alfa);
                cuerpo.add_color_stop_rgba(1.0, r * 0.97, g * 0.97, b * 0.97, alfa);
                let _ = cr.set_source(&cuerpo);
                let _ = cr.fill_preserve();
                if elegida_r {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
                    cr.set_line_width(2.0);
                } else {
                    cr.set_source_rgba(r * 0.5, g * 0.5, b * 0.5, 0.95 * alfa);
                    cr.set_line_width(1.0);
                }
                let _ = cr.stroke();
                // Nombre en una etiqueta chica arriba a la izquierda.
                let _ = cr.save();
                redondeado(cr, vx0, ry, (vx1 - vx0).max(3.0), rh, 4.0);
                cr.clip();
                let nombre = c.buf().map(|b| std::path::Path::new(&b.file).file_stem().map_or(b.file.clone(), |s| s.to_string_lossy().to_string())).unwrap_or_else(|| "MIDI".into());
                let nombre = if silenciada { format!("{nombre} · silenciada") } else { nombre };
                cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
                cr.set_font_size(10.5);
                let ancho_n = cr.text_extents(&nombre).map_or(40.0, |t| t.x_advance()).min((x1 - x0 - 8.0).max(0.0));
                let lx = x0.max(cabecera()) + 3.0;
                redondeado(cr, lx, ry + 2.0, ancho_n + 10.0, 14.0, 3.0);
                cr.set_source_rgba(r * 0.45, g * 0.45, b * 0.45, 0.85 * alfa);
                let _ = cr.fill();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.97 * alfa);
                texto(cr, lx + 5.0, ry + 12.5, &nombre, 10.5, true);
                // Lo de adentro (onda, notas), casi negro con un tinte de la pista: bien contrastado
                // sobre el color vivo de la región.
                let (or, og, ob) = (r * 0.12, g * 0.12, b * 0.12);
                // Onda: el pico de cada columna de píxeles, desde los bloques precalculados.
                if let Some(buf) = c.buf() {
                    let (medio, amp) = (ry + 15.0 + (rh - 15.0) / 2.0, (rh - 19.0) / 2.0);
                    let por_px = sr / zoom;
                    cr.set_source_rgba(or, og, ob, 0.96 * alfa);
                    let (desde, hasta) = (vx0.max(cabecera()).floor() as i64, vx1.min(ancho).ceil() as i64);
                    crate::onda::columnas(cr, self.area.scale_factor().max(1) as f64, desde, hasta, medio - amp - 1.0, medio + amp + 1.0, |px, w| {
                        let t0 = (px - x0) * por_px;
                        let (f0, f1) = (c.offset as f64 + t0, c.offset as f64 + t0 + por_px * w);
                        let (b0, b1) = ((f0 / engine::PEAK_BLOCK as f64) as usize, ((f1 / engine::PEAK_BLOCK as f64).ceil() as usize).max((f0 / engine::PEAK_BLOCK as f64) as usize + 1));
                        let pico = buf.peaks.get(b0..b1.min(buf.peaks.len())).map_or(0.0, |s| s.iter().fold(0f32, |m, v| m.max(*v))) as f64 * c.gain as f64;
                        let m = (pico.min(1.0) * amp).max(0.5);
                        Some((medio - m, medio + m))
                    });
                } else if let Some(notas) = c.notes() {
                    // Región MIDI: sus notas como barritas.
                    let (lo, hi) = notas.iter().fold((127u8, 0u8), |(l, h), n| (l.min(n.key), h.max(n.key)));
                    let rango = (hi.saturating_sub(lo) as f64 + 1.0).max(12.0);
                    cr.set_source_rgba(or, og, ob, 0.9 * alfa);
                    for n in notas.iter() {
                        let inicio = (c.start as f64 - c.offset as f64 + n.start as f64) / sr;
                        let nx = x_de(inicio);
                        let ny = ry + 17.0 + (rh - 21.0) * (1.0 - (n.key - lo) as f64 / rango);
                        cr.rectangle(nx, ny, (n.len as f64 / sr * zoom).max(2.0), 3.0);
                    }
                    let _ = cr.fill();
                }
                // Línea de ganancia del clip, con su tirador al centro de lo visible (y los dB al pasar
                // el mouse o mientras se arrastra).
                if rh >= 30.0 {
                    let yg = y_ganancia(ry, rh, c.gain);
                    let activa = self.hover.get() == Some((k, j_region)) || self.arrastre.borrow().as_ref().is_some_and(|ar| ar.modo == Modo::Ganancia && ar.pista == k && ar.region == j_region);
                    cr.set_source_rgba(1.0, 1.0, 1.0, if activa { 0.85 } else { 0.4 });
                    cr.rectangle(vx0.max(cabecera()), yg - 0.6, vx1.min(ancho) - vx0.max(cabecera()), 1.2);
                    let _ = cr.fill();
                    if activa {
                        let cx = (vx0.max(cabecera()) + vx1.min(ancho)) / 2.0;
                        redondeado(cr, cx - 5.0, yg - 4.0, 10.0, 8.0, 2.0);
                        cr.set_source_rgb(1.0, 1.0, 1.0);
                        let _ = cr.fill();
                        let t = texto_db(c.gain);
                        redondeado(cr, cx + 9.0, yg - 8.0, 56.0, 15.0, 3.0);
                        cr.set_source_rgba(0.090, 0.090, 0.090, 0.9);
                        let _ = cr.fill();
                        cr.set_source_rgb(1.0, 1.0, 1.0);
                        texto(cr, cx + 14.0, yg + 3.0, &t, 10.0, true);
                    }
                }
                // La ganancia de la región, siempre a la vista abajo a la izquierda (como en una consola).
                if rh >= 40.0 && vx1 - vx0.max(cabecera()) > 60.0 {
                    let t = texto_db(c.gain);
                    let bx = vx0.max(cabecera()) + 4.0;
                    redondeado(cr, bx, ry + rh - 17.0, 46.0, 13.0, 2.0);
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
                    let _ = cr.fill();
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
                    texto(cr, bx + 4.0, ry + rh - 7.5, &t, 8.5, true);
                }
                // Fundidos: la parte que se apaga, sombreada, con la línea y su tirador.
                let (fi, fo) = (c.fade_in as f64 / sr * zoom, c.fade_out as f64 / sr * zoom);
                let (arriba, abajo) = (ry + 15.0, ry + rh);
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.32);
                if fi > 0.5 {
                    cr.move_to(x0, arriba);
                    cr.line_to(x0 + fi, arriba);
                    cr.line_to(x0, abajo);
                    cr.close_path();
                    let _ = cr.fill();
                }
                if fo > 0.5 {
                    cr.move_to(x1, arriba);
                    cr.line_to(x1 - fo, arriba);
                    cr.line_to(x1, abajo);
                    cr.close_path();
                    let _ = cr.fill();
                }
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.75 * alfa);
                cr.set_line_width(1.0);
                if fi > 0.5 {
                    cr.move_to(x0, abajo);
                    cr.line_to(x0 + fi, arriba);
                    let _ = cr.stroke();
                }
                if fo > 0.5 {
                    cr.move_to(x1, abajo);
                    cr.line_to(x1 - fo, arriba);
                    let _ = cr.stroke();
                }
                // Tiradores (en la elegida o bajo el mouse): fundidos en las esquinas de arriba y
                // estirar en la esquina de abajo a la derecha.
                // Siempre a la vista (suaves), plenos en la elegida o bajo el mouse: así se sabe
                // dónde tomar cada cosa sin buscarla.
                let activa = elegida_r || self.hover.get() == Some((k, j_region));
                // Los tiradores de fundido: siempre si hay fundido; si no, solo en la elegida o bajo
                // el mouse (una región sin fundido no muestra marcas).
                if x1 - x0 > 24.0 {
                    for (hx, hay) in [(x0 + fi, fi > 0.5), (x1 - fo, fo > 0.5)] {
                        if !hay && !activa {
                            continue;
                        }
                        let cx = hx.clamp(x0 + 5.0, x1 - 5.0);
                        // Trazo nuevo: si no, cairo une el círculo con el final del último texto.
                        cr.new_path();
                        cr.arc(cx, arriba, if activa { 4.0 } else { 3.0 }, 0.0, 2.0 * PI);
                        cr.set_source_rgba(0.08, 0.08, 0.08, 0.55 * alfa);
                        let _ = cr.fill_preserve();
                        cr.set_source_rgba(1.0, 1.0, 1.0, if activa { 1.0 } else { 0.7 } * alfa);
                        cr.set_line_width(1.2);
                        let _ = cr.stroke();
                    }
                }
                if x1 - x0 > 30.0 && rh >= 26.0 {
                    // Estirar en el tiempo: dos rayas diagonales en la esquina de abajo a la derecha.
                    cr.new_path();
                    cr.set_source_rgba(0.08, 0.08, 0.08, 0.5 * alfa);
                    cr.move_to(x1 - 15.0, abajo - 1.0);
                    cr.line_to(x1 - 1.0, abajo - 15.0);
                    cr.line_to(x1 - 1.0, abajo - 1.0);
                    cr.close_path();
                    let _ = cr.fill();
                    cr.set_source_rgba(1.0, 1.0, 1.0, if activa { 0.95 } else { 0.6 } * alfa);
                    cr.set_line_width(1.2);
                    for d in [4.0, 8.0] {
                        cr.move_to(x1 - 2.0 - d, abajo - 2.0);
                        cr.line_to(x1 - 2.0, abajo - 2.0 - d);
                    }
                    let _ = cr.stroke();
                }
                let _ = cr.restore();
                // Estirando: el largo nuevo punteado y cuánto cambia la velocidad.
                if let Some(nuevo) = self.estirado.get()
                    && self.arrastre.borrow().as_ref().is_some_and(|r| r.modo == Modo::Estirar && r.pista == k && r.region == j_region)
                {
                    let xn = x_de((c.start + nuevo) as f64 / sr);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
                    cr.set_line_width(1.5);
                    cr.set_dash(&[5.0, 3.0], 0.0);
                    redondeado(cr, x0, ry, (xn - x0).max(4.0), rh, 5.0);
                    let _ = cr.stroke();
                    cr.set_dash(&[], 0.0);
                    let pct = c.len as f64 / nuevo.max(1) as f64 * 100.0;
                    let t = format!("{pct:.0} % · sin cambiar el tono");
                    redondeado(cr, xn - 150.0, ry + rh - 22.0, 144.0, 16.0, 4.0);
                    cr.set_source_rgba(0.1, 0.1, 0.12, 0.85);
                    let _ = cr.fill();
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    texto(cr, xn - 144.0, ry + rh - 10.5, &t, 9.5, true);
                }
            }
            // Pista de video: la región con la tira de fotogramas.
            if let Some((rel, inicio)) = self.e.video_de(k) {
                self.dibujar_video(cr, &rel, inicio, y, h, ancho, (r, g, b));
            }
            // Toma en curso: región roja con la onda que va entrando, en las pistas de audio armadas.
            if let Some(m) = self.e.motor.as_ref().map(|m| &m.motor)
                && m.recording.load(Relaxed)
                && p.tipo == nucleo::pista::TipoPista::Audio
                && p.params.arm.load(Relaxed)
            {
                let rec = self.e.grabacion.borrow();
                let vacio: &[(f32, f32)] = &[];
                let picos = rec.picos_de(&p.params).unwrap_or(vacio);
                let ini = nucleo::grabacion::Grabacion::inicio(m) as f64 / sr;
                let largo = (picos.len() * nucleo::grabacion::BLOQUE) as f64 / sr;
                let (x0, x1) = (x_de(ini), x_de(ini + largo).max(x_de(ini) + 4.0));
                redondeado(cr, x0, y + 3.0, x1 - x0, h - 7.0, 5.0);
                cr.set_source_rgba(0.85, 0.28, 0.24, 0.28);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(0.92, 0.32, 0.27, 0.9);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
                let medio = y + h / 2.0;
                let escala = (h - 14.0) / 2.0;
                let por_px = (picos.len() as f64 / (x1 - x0).max(1.0)).max(1.0);
                let (a, b) = ((cabecera() - x0).max(0.0), (ancho - x0).min(x1 - x0));
                cr.set_source_rgba(1.0, 0.82, 0.8, 0.95);
                let mut px = a;
                while px < b {
                    let i0 = (px * por_px) as usize;
                    let i1 = (((px + 1.0) * por_px) as usize).min(picos.len());
                    if i0 < i1 {
                        let (mn, mx) = picos[i0..i1].iter().fold((0f32, 0f32), |(a, b), &(mn, mx)| (a.min(mn), b.max(mx)));
                        cr.rectangle(x0 + px, medio - mx as f64 * escala, 1.0, ((mx - mn) as f64 * escala).max(1.0));
                    }
                    px += 1.0;
                }
                let _ = cr.fill();
                cr.set_source_rgb(1.0, 1.0, 1.0);
                texto(cr, x0 + 6.0, y + 16.0, "Grabando…", 10.0, true);
            }
            // Toma MIDI en curso: región roja hasta el cursor con las notas que se van tocando, en
            // las pistas de instrumento armadas (de su teclado, si eligieron uno).
            if let Some(m) = self.e.motor.as_ref().map(|m| &m.motor)
                && m.recording.load(Relaxed)
                && p.tipo == nucleo::pista::TipoPista::Instrumento
                && p.params.arm.load(Relaxed)
            {
                let puerto = p.teclado.as_ref().and_then(|t| self.e.midi_nombres.borrow().iter().position(|n| n == t)).map(|k| k as u8);
                let (ini, notas) = self.e.grabacion.borrow().notas_en_curso(m, puerto);
                let fin = m.pos.load(Relaxed) as f64 / sr;
                let (x0, x1) = (x_de(ini as f64 / sr), x_de(fin).max(x_de(ini as f64 / sr) + 4.0));
                redondeado(cr, x0, y + 3.0, x1 - x0, h - 7.0, 5.0);
                cr.set_source_rgba(0.85, 0.28, 0.24, 0.28);
                let _ = cr.fill_preserve();
                cr.set_source_rgba(0.92, 0.32, 0.27, 0.9);
                cr.set_line_width(1.0);
                let _ = cr.stroke();
                if !notas.is_empty() {
                    let (lo, hi) = notas.iter().fold((127u8, 0u8), |(l, h), n| (l.min(n.key), h.max(n.key)));
                    let rango = (hi.saturating_sub(lo) as f64 + 1.0).max(12.0);
                    let (ry, rh) = (y + 4.0, h - 9.0);
                    cr.set_source_rgba(1.0, 0.86, 0.84, 0.95);
                    for n in &notas {
                        let nx = x_de((ini + n.start) as f64 / sr);
                        let ny = ry + 17.0 + (rh - 21.0) * (1.0 - (n.key - lo) as f64 / rango);
                        cr.rectangle(nx, ny, (n.len as f64 / sr * zoom).max(2.0), 3.0);
                    }
                    let _ = cr.fill();
                }
                cr.set_source_rgb(1.0, 1.0, 1.0);
                texto(cr, x0 + 6.0, y + 16.0, &format!("Grabando MIDI… {} notas", notas.len()), 10.0, true);
            }
            // Automatización a la vista: velo, curva y puntos (volumen o panorama).
            if p.auto_visible {
                cr.set_source_rgba(0.06, 0.06, 0.09, 0.55);
                cr.rectangle(cabecera(), y, ancho - cabecera(), h - 1.0);
                let _ = cr.fill();
                let param = p.auto_param;
                let puntos = p.puntos_auto(param);
                if param == 1 {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.15);
                    cr.rectangle(cabecera(), Self::y_auto(1, 0.0, y, h), ancho - cabecera(), 1.0);
                    let _ = cr.fill();
                }
                cr.set_source_rgb(0.69, 0.49, 1.0);
                cr.set_line_width(2.0);
                if puntos.is_empty() {
                    // Sin puntos: la línea del valor de la pista.
                    let v = if param == 1 { p.params.pan.get() } else { engine::fader_pos(p.params.gain.get()) };
                    cr.move_to(cabecera(), Self::y_auto(param, v, y, h));
                    cr.line_to(ancho, Self::y_auto(param, v, y, h));
                    let _ = cr.stroke();
                } else {
                    cr.move_to(cabecera(), Self::y_auto(param, puntos[0].1, y, h));
                    for &(f, v) in puntos {
                        cr.line_to(x_de(f as f64 / sr), Self::y_auto(param, v, y, h));
                    }
                    cr.line_to(ancho, Self::y_auto(param, puntos[puntos.len() - 1].1, y, h));
                    let _ = cr.stroke();
                    for &(f, v) in puntos {
                        let px = x_de(f as f64 / sr);
                        if px >= cabecera() - 6.0 && px <= ancho + 6.0 {
                            cr.arc(px, Self::y_auto(param, v, y, h), 4.0, 0.0, 2.0 * PI);
                            let _ = cr.fill();
                        }
                    }
                }
                let etiqueta = format!("{} · cambiar", p.nombre_auto(param));
                cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
                cr.set_font_size(9.5);
                let ancho_e = cr.text_extents(&etiqueta).map_or(100.0, |e| e.width()).min(200.0) + 12.0;
                redondeado(cr, cabecera() + 4.0, y + 3.0, ancho_e, 14.0, 4.0);
                cr.set_source_rgba(0.29, 0.2, 0.5, 0.9);
                let _ = cr.fill();
                cr.set_source_rgb(0.85, 0.78, 1.0);
                texto(cr, cabecera() + 10.0, y + 13.5, &etiqueta, 9.5, true);
            }
            if p.desactivada {
                cr.set_source_rgba(0.085, 0.085, 0.085, 0.6);
                cr.rectangle(cabecera(), y, ancho - cabecera(), h);
                let _ = cr.fill();
            }
            if p.tomas_visibles {
                self.dibujar_tomas(cr, k, p, y + h, ancho, sr, zoom, offx);
            }
            let _ = cr.restore();
        }
        // Grupos: donde empieza cada uno, una línea de su color sobre las pistas y una etiqueta con
        // una carpetita y su nombre (así se ve qué pistas se editan juntas); un clic en la
        // etiqueta abre su menú (desagrupar, cambiar el nombre).
        self.etiquetas_grupo.borrow_mut().clear();
        let _ = cr.save();
        cr.rectangle(cabecera(), REGLA + alto_fijo, ancho - cabecera(), alto);
        cr.clip();
        for (k, p) in pistas.iter().enumerate() {
            let Some(g) = p.grupo else { continue };
            let Some(gr) = grupos.get(g) else { continue };
            if k > 0 && pistas[k - 1].grupo == p.grupo {
                continue;
            }
            let (y, h) = filas[k];
            if h <= 0.0 || y + h < REGLA || y > alto {
                continue;
            }
            let (gr_r, gr_g, gr_b) = rgb(gr.color);
            cr.set_source_rgba(gr_r, gr_g, gr_b, 0.9);
            cr.rectangle(cabecera(), y, ancho - cabecera(), 2.0);
            let _ = cr.fill();
            cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cr.set_font_size(9.5);
            let nombre = gr.nombre.to_uppercase();
            let w = cr.text_extents(&nombre).map_or(40.0, |t| t.x_advance()) + 26.0;
            redondeado(cr, cabecera() + 2.0, y, w, 14.0, 2.0);
            cr.set_source_rgb(gr_r, gr_g, gr_b);
            let _ = cr.fill();
            if 0.299 * gr_r + 0.587 * gr_g + 0.114 * gr_b > 0.55 { cr.set_source_rgb(0.08, 0.08, 0.08) } else { cr.set_source_rgb(1.0, 1.0, 1.0) }
            // Carpetita.
            let (fx, fy) = (cabecera() + 7.0, y + 3.5);
            cr.new_path();
            cr.move_to(fx, fy + 1.0);
            cr.line_to(fx + 4.0, fy + 1.0);
            cr.line_to(fx + 5.0, fy + 2.2);
            cr.line_to(fx + 10.0, fy + 2.2);
            cr.line_to(fx + 10.0, fy + 8.0);
            cr.line_to(fx, fy + 8.0);
            cr.close_path();
            let _ = cr.fill();
            texto(cr, cabecera() + 21.0, y + 10.5, &nombre, 9.5, true);
            self.etiquetas_grupo.borrow_mut().push((cabecera() + 2.0, y, cabecera() + 2.0 + w, y + 14.0, k));
        }
        let _ = cr.restore();
        // Filas de carpeta (carriles): tinte de su color y un resumen de las regiones de sus pistas.
        let _ = cr.save();
        cr.rectangle(0.0, REGLA + alto_fijo, ancho, alto);
        cr.clip();
        for &(c, yc) in &cabeceras {
            let y = yc;
            if y + alto_carpeta < REGLA || y > alto {
                continue;
            }
            let (cr_, cg, cb) = rgb(carpetas[c].color);
            cr.set_source_rgba(cr_, cg, cb, 0.10);
            cr.rectangle(cabecera(), y, ancho - cabecera(), alto_carpeta);
            let _ = cr.fill();
            for p in pistas.iter().filter(|p| p.carpeta == Some(c)) {
                let (r, g, b) = rgb(p.color);
                cr.set_source_rgba(r, g, b, 0.75);
                for cl in &p.clips {
                    let (x0, x1) = (x_de(cl.start as f64 / sr), x_de((cl.start + cl.len) as f64 / sr));
                    if x1 < cabecera() || x0 > ancho {
                        continue;
                    }
                    redondeado(cr, x0.max(cabecera() - 4.0), y + 9.0, (x1 - x0.max(cabecera() - 4.0)).max(2.0), alto_carpeta - 18.0, 3.0);
                    let _ = cr.fill();
                }
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
            cr.rectangle(cabecera(), y + alto_carpeta - 1.0, ancho - cabecera(), 1.0);
            let _ = cr.fill();
        }
        let _ = cr.restore();
        // La zona de las fijadas termina con una línea.
        if alto_fijo > 0.0 {
            cr.set_source_rgba(0.62, 0.73, 0.92, 0.6);
            cr.rectangle(0.0, REGLA + alto_fijo - 1.0, ancho, 2.0);
            let _ = cr.fill();
        }
        // Los marcadores, como líneas finas sobre las pistas.
        for (t, _) in self.e.marcadores.borrow().iter() {
            let (mr, mg, mb) = self.color_marca(*t);
            cr.set_source_rgba(mr, mg, mb, 0.4);
            cr.rectangle(x_de(*t), REGLA, 1.0, alto - REGLA);
            let _ = cr.fill();
        }
        // El loop, apenas teñido sobre las pistas; el rango elegido, en azul sobre sus pistas.
        if let Some(m) = &self.e.motor
            && m.motor.looping.load(Relaxed)
        {
            let (a, b) = (x_de(m.motor.loop_start.load(Relaxed) as f64 / sr), x_de(m.motor.loop_end.load(Relaxed) as f64 / sr));
            cr.set_source_rgba(0.941, 0.525, 0.176, 0.05);
            cr.rectangle(a, REGLA, b - a, alto - REGLA);
            let _ = cr.fill();
        }
        if let Some((a, b, k0, k1)) = self.rango.get() {
            let arriba: f64 = filas.get(k0).map_or(0.0, |f| f.0);
            let alto_r: f64 = filas.get(k1).map_or(0.0, |f| f.0 + f.1) - filas.get(k0).map_or(0.0, |f| f.0);
            let (xa, xb) = (x_de(a), x_de(b));
            cr.set_source_rgba(0.941, 0.525, 0.176, 0.22);
            cr.rectangle(xa, arriba, xb - xa, alto_r);
            let _ = cr.fill();
            cr.set_source_rgba(0.62, 0.73, 0.92, 0.9);
            cr.set_line_width(1.0);
            cr.rectangle(xa + 0.5, arriba + 0.5, xb - xa - 1.0, alto_r - 1.0);
            let _ = cr.stroke();
        }
        let _ = cr.restore();
        // ── Regla: compases (con números) y tiempos ──
        drop(_t_sec);
        let _t_sec = crate::medir::Lapso::nuevo("arreglo: regla");
        cr.set_source_rgb(0.157, 0.165, 0.188);
        cr.rectangle(cabecera(), 0.0, ancho - cabecera(), ALTO_COMPASES);
        let _ = cr.fill();
        if let Some(m) = &self.e.motor
            && m.motor.looping.load(Relaxed)
        {
            let (a, b) = (m.motor.loop_start.load(Relaxed) as f64 / sr, m.motor.loop_end.load(Relaxed) as f64 / sr);
            cr.set_source_rgba(0.941, 0.525, 0.176, 0.55);
            redondeado(cr, x_de(a).max(cabecera()), 3.0, (x_de(b).min(ancho) - x_de(a).max(cabecera())).max(0.0), 7.0, 3.0);
            let _ = cr.fill();
        }
        let (n, d) = self.e.metrica.get();
        let tiempo = 60.0 / self.e.bpm.get() as f64 * 4.0 / d as f64;
        let compas = tiempo * n as f64;
        // Cada cuántos compases se escribe el número, para que no se encimen (≥ 56 px).
        let paso = [1u64, 2, 4, 8, 16, 32, 64].into_iter().find(|&k| k as f64 * compas * zoom >= 56.0).unwrap_or(128);
        let primero = (offx / zoom / compas).floor().max(0.0) as u64;
        let ultimo = ((offx + ancho) / zoom / compas).ceil() as u64;
        let _ = cr.save();
        cr.rectangle(cabecera(), 0.0, ancho - cabecera(), alto);
        cr.clip();
        // La rejilla sobre las pistas: una línea suave por cada paso elegido (1/4, 1/8…), los
        // tiempos un poco más marcados y cada compás más todavía, para ver a qué se ajusta lo que
        // se mueve. Solo si las líneas quedan a 6 px o más.
        let paso_rejilla = self.rejilla();
        if paso_rejilla * zoom >= 6.0 {
            let (a, b) = ((offx / zoom / paso_rejilla).floor().max(0.0) as u64, ((offx + ancho) / zoom / paso_rejilla).ceil() as u64);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.035);
            for i in a..=b {
                let t = i as f64 * paso_rejilla;
                let en_tiempo = ((t / tiempo) - (t / tiempo).round()).abs() < 1e-6;
                if !en_tiempo {
                    cr.rectangle(x_de(t), REGLA, 1.0, alto - REGLA);
                }
            }
            let _ = cr.fill();
        }
        if tiempo * zoom >= 6.0 {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.055);
            let (a, b) = ((offx / zoom / tiempo).floor().max(0.0) as u64, ((offx + ancho) / zoom / tiempo).ceil() as u64);
            for i in a..=b {
                if !i.is_multiple_of(n as u64) {
                    cr.rectangle(x_de(i as f64 * tiempo), REGLA, 1.0, alto - REGLA);
                }
            }
            let _ = cr.fill();
        }
        if compas * zoom >= 8.0 {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.085);
            for k in primero..=ultimo {
                cr.rectangle(x_de(k as f64 * compas), REGLA, 1.0, alto - REGLA);
            }
            let _ = cr.fill();
        }
        for k in primero..=ultimo {
            let x = x_de(k as f64 * compas);
            if k % paso == 0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
                cr.rectangle(x, REGLA, 1.0, alto - REGLA);
                let _ = cr.fill();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.45);
                cr.rectangle(x, 12.0, 1.0, ALTO_COMPASES - 12.0);
                let _ = cr.fill();
                cr.set_source_rgba(0.88, 0.88, 0.88, 0.9);
                texto(cr, x + 4.0, 20.0, &(k + 1).to_string(), 11.0, true);
            } else if compas * zoom >= 10.0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.18);
                cr.rectangle(x, 18.0, 1.0, ALTO_COMPASES - 18.0);
                let _ = cr.fill();
            }
            // Tiempos dentro del compás, si hay lugar.
            if tiempo * zoom >= 14.0 {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
                for t in 1..n {
                    cr.rectangle(x + t as f64 * tiempo * zoom, 21.0, 1.0, ALTO_COMPASES - 21.0);
                }
                let _ = cr.fill();
                // Con mucho zoom, cada tiempo con su número (compás.tiempo).
                if tiempo * zoom >= 46.0 {
                    cr.set_source_rgba(0.70, 0.70, 0.70, 0.75);
                    for t in 1..n {
                        texto(cr, x + t as f64 * tiempo * zoom + 3.0, 20.0, &format!("{}.{}", k + 1, t + 1), 8.5, false);
                    }
                }
            }
        }
        let _ = cr.restore();
        self.dibujar_carriles(cr, ancho);
        // Botón «+ Agregar pistas» en la esquina de arriba de las cabeceras.
        redondeado(cr, 10.0, 4.0, NOMBRE - 20.0, ALTO_COMPASES - 8.0, 6.0);
        cr.set_source_rgba(0.941, 0.525, 0.176, 0.22);
        let _ = cr.fill_preserve();
        cr.set_source_rgba(0.62, 0.73, 0.92, 0.7);
        cr.set_line_width(1.0);
        let _ = cr.stroke();
        cr.set_source_rgb(0.62, 0.73, 0.92);
        texto(cr, 22.0, 17.5, "+  Agregar pistas", 10.5, true);
        // El rango elegido también en la regla.
        if let Some((a, b, _, _)) = self.rango.get() {
            let (xa, xb) = (x_de(a).max(cabecera()), x_de(b).min(ancho));
            if xb > xa {
                cr.set_source_rgba(0.941, 0.525, 0.176, 0.45);
                cr.rectangle(xa, ALTO_COMPASES - 5.0, xb - xa, 4.0);
                let _ = cr.fill();
            }
        }
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        cr.rectangle(0.0, REGLA - 1.0, ancho, 1.0);
        let _ = cr.fill();
        // ── Cabeceras ──
        drop(_t_sec);
        let _t_sec = crate::medir::Lapso::nuevo("arreglo: cabeceras");
        let _ = cr.save();
        cr.rectangle(0.0, REGLA, cabecera(), alto - REGLA);
        cr.clip();
        cr.set_source_rgb(0.19, 0.19, 0.19);
        cr.rectangle(0.0, REGLA, cabecera(), alto - REGLA);
        let _ = cr.fill();
        for (k, p) in orden.iter().map(|&k| (k, &pistas[k])) {
            let (y, h) = filas[k];
            if h <= 0.0 || y > alto {
                continue;
            }
            if p.tomas_visibles && (p.fijada || y + h >= REGLA + alto_fijo) {
                self.dibujar_cabeceras_tomas(cr, p, y + h);
            }
            if y + h < REGLA {
                continue;
            }
            let _ = cr.save();
            cr.rectangle(0.0, y, cabecera(), h);
            cr.clip();
            if !p.fijada {
                cr.rectangle(0.0, REGLA + alto_fijo, cabecera(), alto);
                cr.clip();
            } else {
                cr.set_source_rgb(0.170, 0.170, 0.170);
                cr.rectangle(0.0, y, cabecera(), h);
                let _ = cr.fill();
                // Chinche: la pista está fijada arriba.
                cr.set_source_rgb(0.62, 0.73, 0.92);
                cr.arc(NOMBRE - 24.0, y + 12.0, 3.5, 0.0, 2.0 * PI);
                let _ = cr.fill();
                cr.rectangle(NOMBRE - 24.75, y + 12.0, 1.5, 7.0);
                let _ = cr.fill();
            }
            let (r, g, b) = rgb(p.color);
            // Toda la cabecera lleva un tinte del color de la pista (como las tiras del mixer).
            cr.set_source_rgba(r, g, b, if elegida == Some(k) { 0.24 } else { 0.13 });
            cr.rectangle(0.0, y, cabecera(), h);
            let _ = cr.fill();
            // Fila continua (como el carril): la elegida, teñida; una línea fina abajo.
            if elegida == Some(k) || p.marcada {
                cr.set_source_rgba(0.941, 0.525, 0.176, if p.marcada { 0.22 } else { 0.16 });
                cr.rectangle(0.0, y, cabecera(), h);
                let _ = cr.fill();
            }
            // Las elegidas con Ctrl/Mayús+clic, además, con un borde naranja (se ve cuáles van).
            if p.marcada {
                cr.set_source_rgba(0.941, 0.525, 0.176, 0.9);
                cr.set_line_width(1.5);
                cr.new_path();
                cr.rectangle(1.0, y + 1.0, cabecera() - 2.0, h - 2.0);
                let _ = cr.stroke();
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            cr.rectangle(0.0, y + h - 1.0, cabecera(), 1.0);
            let _ = cr.fill();
            // El color de la pista: franja a la izquierda de toda la fila.
            cr.set_source_rgb(r, g, b);
            cr.rectangle(0.0, y, 4.0, h - 1.0);
            let _ = cr.fill();
            // En una carpeta: una línea fina de su color junto a la franja de la pista.
            if let Some(cp) = p.carpeta.and_then(|c| carpetas.get(c)) {
                let (fr, fg, fb) = rgb(cp.color);
                cr.set_source_rgb(fr, fg, fb);
                cr.rectangle(4.0, y, 2.0, h);
                let _ = cr.fill();
            }
            // Grupo: un corchete del color del grupo que une sus pistas seguidas.
            let grupo = p.grupo.and_then(|g| grupos.get(g));
            if let Some(gr) = grupo {
                let (gr_r, gr_g, gr_b) = rgb(gr.color);
                let arriba = k > 0 && pistas[k - 1].grupo == p.grupo;
                let abajo = pistas.get(k + 1).is_some_and(|q| q.grupo == p.grupo);
                let (ya, yb) = (if arriba { y } else { y + 6.0 }, if abajo { y + h } else { y + h - 7.0 });
                cr.set_source_rgb(gr_r, gr_g, gr_b);
                cr.rectangle(7.0, ya, 3.5, yb - ya);
                if !arriba {
                    cr.rectangle(7.0, ya, 7.0, 2.5);
                }
                if !abajo {
                    cr.rectangle(7.0, yb - 2.5, 7.0, 2.5);
                }
                let _ = cr.fill();
            }
            let cab = Cab::de(y, h);
            // El número y el nombre van en una placa (más clara), como en una consola.
            let py = cab.placa_y;
            redondeado(cr, 12.0, py, cab.placa_ancho, Cab::PLACA_ALTO, 3.0);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.28);
            let _ = cr.fill();
            redondeado(cr, 12.5, py + 0.5, cab.placa_ancho - 1.0, Cab::PLACA_ALTO - 1.0, 3.0);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.07);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
            cr.set_source_rgba(0.70, 0.70, 0.70, 1.0);
            let num = (k + 1).to_string();
            texto(cr, 17.0, py + 15.5, &num, 10.5, true);
            let x_icono = 17.0 + cr.text_extents(&num).map_or(7.0, |t| t.x_advance()) + 6.0;
            // Ícono (si tiene; un clic en él lo cambia) y el nombre a su lado.
            if p.icono.is_empty() {
                // Sin imagen elegida: el ícono del tipo de pista, en gris.
                let tipo_ic = match p.tipo {
                    nucleo::pista::TipoPista::Instrumento => "teclado",
                    nucleo::pista::TipoPista::Video => "video",
                    nucleo::pista::TipoPista::Audio => if p.bus { "bus" } else { "audio" },
                };
                crate::iconos_pista::dibujar(cr, tipo_ic, x_icono, py + 4.0, 14.0, (0.62, 0.66, 0.73));
            } else {
                crate::iconos_pista::dibujar(cr, &p.icono, x_icono, py + 3.0, 16.0, (r, g, b));
            }
            let x_nombre = x_icono + 20.0;
            cr.set_source_rgba(0.93, 0.93, 0.93, 1.0);
            cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cr.set_font_size(12.5);
            // Pista baja con tomas (sin la fila de «Tomas»): una flechita al final de la placa las
            // muestra u oculta.
            let flecha_tomas = cab.fila2.is_none() && Self::con_boton_tomas(p);
            let nombre = recortar(cr, &p.nombre, 12.0 + cab.placa_ancho - 6.0 - x_nombre - if flecha_tomas { 16.0 } else { 0.0 });
            texto(cr, x_nombre, py + 15.5, &nombre, 12.5, true);
            if flecha_tomas {
                let (cx, cy) = (12.0 + cab.placa_ancho - 11.0, py + Cab::PLACA_ALTO / 2.0);
                cr.new_path();
                if p.tomas_visibles {
                    cr.move_to(cx - 4.5, cy - 2.5);
                    cr.line_to(cx + 4.5, cy - 2.5);
                    cr.line_to(cx, cy + 3.0);
                } else {
                    cr.move_to(cx - 2.5, cy - 4.5);
                    cr.line_to(cx + 3.0, cy);
                    cr.line_to(cx - 2.5, cy + 4.5);
                }
                cr.close_path();
                cr.set_source_rgba(0.941, 0.525, 0.176, 1.0);
                let _ = cr.fill();
            }
            let tipo = match p.tipo {
                nucleo::pista::TipoPista::Instrumento => "Instr.",
                nucleo::pista::TipoPista::Video => "Video",
                nucleo::pista::TipoPista::Audio if p.bus => "Bus",
                nucleo::pista::TipoPista::Audio => "Audio",
            };
            if let Some(f2) = cab.fila2 {
                if Self::con_boton_tomas(p) {
                    // Con tomas, en lugar del tipo: «Tomas» con su flechita (▸ contraídas, ▾ a la
                    // vista); un clic las muestra u oculta.
                    let (bx, bw) = BOTON_TOMAS;
                    redondeado(cr, bx, f2, bw, 14.0, 2.0);
                    if p.tomas_visibles { cr.set_source_rgba(0.55, 0.75, 1.0, 0.22) } else { cr.set_source_rgba(0.0, 0.0, 0.0, 0.35) }
                    let _ = cr.fill();
                    cr.set_source_rgba(0.85, 0.85, 0.85, 0.95);
                    let (ax, ay) = (bx + 7.0, f2 + 7.0);
                    if p.tomas_visibles {
                        cr.move_to(ax - 3.0, ay - 1.5);
                        cr.line_to(ax + 3.0, ay - 1.5);
                        cr.line_to(ax, ay + 2.0);
                    } else {
                        cr.move_to(ax - 1.5, ay - 3.0);
                        cr.line_to(ax + 2.0, ay);
                        cr.line_to(ax - 1.5, ay + 3.0);
                    }
                    cr.close_path();
                    let _ = cr.fill();
                    if p.tomas_visibles { cr.set_source_rgb(0.55, 0.75, 1.0) } else { cr.set_source_rgba(0.88, 0.88, 0.88, 0.95) }
                    texto(cr, bx + 13.0, f2 + 10.5, "Tomas", 8.5, true);
                } else {
                    cr.set_source_rgba(0.60, 0.60, 0.60, 1.0);
                    texto(cr, 17.0, f2 + 10.5, tipo, 9.5, false);
                }
                // El nombre del grupo, en una cápsula de su color (solo en video: en las demás van
                // las cajas de vista y automatización; el grupo igual se ve en el corchete).
                if let Some(gr) = grupo.filter(|_| p.tipo == nucleo::pista::TipoPista::Video) {
                    cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
                    cr.set_font_size(8.5);
                    let t = recortar(cr, &gr.nombre, NOMBRE - 60.0 - 60.0);
                    let ancho_g = cr.text_extents(&t).map_or(40.0, |t| t.x_advance());
                    let px = 60.0;
                    let (gr_r, gr_g, gr_b) = rgb(gr.color);
                    redondeado(cr, px, f2 + 1.0, ancho_g + 10.0, 12.0, 4.0);
                    cr.set_source_rgba(gr_r, gr_g, gr_b, 0.85);
                    let _ = cr.fill();
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    texto(cr, px + 5.0, f2 + 10.0, &t, 8.5, true);
                }
            }
            // Vista y modo de automatización: dos cajas a la derecha de la línea del tipo.
            if let Some(f2) = cab.fila2.filter(|_| p.tipo != nucleo::pista::TipoPista::Video) {
                let vista = if !p.auto_visible { "Onda".to_string() } else { match p.auto_param { 0 => "Volumen".into(), 1 => "Panorama".into(), 2 => "Tono".into(), _ => "Parám.".into() } };
                let modo = nucleo::pista::MODOS_AUTO[(p.modo_auto as usize).min(5)];
                for (bx, bw, t, activa) in [(NOMBRE - 36.0 - CAJAS_ANCHO, 58.0, vista.as_str(), p.auto_visible), (NOMBRE - 36.0 - CAJAS_ANCHO + 62.0, CAJAS_ANCHO - 62.0, modo, p.modo_auto != 0)] {
                    redondeado(cr, bx, f2, bw, 14.0, 2.0);
                    cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
                    let _ = cr.fill();
                    let _ = cr.save();
                    cr.rectangle(bx, f2, bw - 9.0, 14.0);
                    cr.clip();
                    if activa && t != "Leer" && t != "Onda" {
                        if matches!(t, "Escribir" | "Touch" | "Latch" | "Trim") { cr.set_source_rgb(0.95, 0.42, 0.36) } else { cr.set_source_rgb(0.55, 0.75, 1.0) }
                    } else {
                        cr.set_source_rgba(0.88, 0.88, 0.88, 0.95);
                    }
                    texto(cr, bx + 4.0, f2 + 10.5, t, 8.5, true);
                    let _ = cr.restore();
                    // Flechita del menú.
                    cr.set_source_rgba(0.75, 0.75, 0.75, 0.9);
                    let (ax, ay) = (bx + bw - 6.0, f2 + 6.0);
                    cr.move_to(ax - 2.5, ay);
                    cr.line_to(ax + 2.5, ay);
                    cr.line_to(ax, ay + 3.0);
                    cr.close_path();
                    let _ = cr.fill();
                }
            }
            // Inserts a la vista en la cabecera (si la pista es alta): los efectos y un lugar libre.
            {
                let (desde, n, xa, xb) = Self::ranuras_cabecera(y, h);
                let mostrar = n.min(p.fx.len() + 1);
                for i in 0..mostrar {
                    let ry = desde + i as f64 * 17.0;
                    let f = p.fx.get(i);
                    let encendido = f.is_some_and(|f| !f.bypass.load(Relaxed));
                    crate::perilla::ranura(cr, xa, ry, xb - xa, 15.0, f.map(|_| (encendido, (0.3, 0.9, 0.45))));
                    let t = match f {
                        Some(f) => f.nombre().to_string(),
                        None if p.fx.len() > n - 1 && i == n - 1 => format!("+{} más", p.fx.len() - (n - 1)),
                        None => "+  Agregar efecto".into(),
                    };
                    let t = if i == n - 1 && p.fx.len() > n { format!("+{} más", p.fx.len() - (n - 1)) } else { t };
                    let _ = cr.save();
                    cr.rectangle(xa, ry, xb - xa - 2.0, 15.0);
                    cr.clip();
                    cr.set_source_rgba(0.91, 0.91, 0.91, if f.is_some() { 0.95 } else { 0.5 });
                    texto(cr, xa + if f.is_some() { 11.0 } else { 6.0 }, ry + 11.0, &t, 9.0, false);
                    let _ = cr.restore();
                }
            }
            use crate::botones::Funcion as F;
            let botones = [
                (F::Grabar, p.params.arm.load(Relaxed)),
                (F::Efectos, !p.fx.is_empty()),
                (F::Entrada, p.params.monitor.load(Relaxed)),
                (F::Automatizacion, p.auto_visible),
                (F::Mute, p.params.mute.load(Relaxed)),
                (F::Solo, p.params.solo.load(Relaxed)),
            ];
            // Botones redondos, cada uno con su ícono y su color (los del mixer son iguales).
            for (i, &n) in cab.botones.iter().enumerate() {
                let (f, activo) = botones[n];
                crate::botones::redondo(cr, cab.boton_x(i) + 12.0, cab.botones_y + 10.0, 10.0, f, activo);
            }
            self.dibujar_columnas(cr, &pistas, k, y, h);
            // Desactivada: toda la fila apagada.
            if p.desactivada {
                cr.set_source_rgba(0.085, 0.085, 0.085, 0.6);
                cr.rectangle(0.0, y, cabecera(), h);
                let _ = cr.fill();
                cr.set_source_rgba(0.88, 0.88, 0.88, 0.9);
                // La etiqueta tapa las cajas de vista y automatización (que no se usan apagada).
                let (lx, ly) = (NOMBRE - 36.0 - CAJAS_ANCHO, cab.fila2.unwrap_or(cab.placa_y + 4.0));
                redondeado(cr, lx, ly, CAJAS_ANCHO, 14.0, 2.0);
                cr.set_source_rgb(0.16, 0.16, 0.16);
                let _ = cr.fill();
                cr.set_source_rgba(0.88, 0.88, 0.88, 0.9);
                texto(cr, lx + 26.0, ly + 10.5, "desactivada", 9.0, true);
            }
            let _ = cr.restore();
        }
        // Filas de carpeta (cabeceras): flecha para plegar, nombre, cuántas pistas, M y S de todas.
        let _ = cr.save();
        cr.rectangle(0.0, REGLA + alto_fijo, cabecera(), alto);
        cr.clip();
        for &(c, yc) in &cabeceras {
            let y = yc;
            if y + alto_carpeta < REGLA || y > alto {
                continue;
            }
            let carpeta = &carpetas[c];
            let (fr, fg, fb) = rgb(carpeta.color);
            cr.set_source_rgba(fr, fg, fb, 0.22);
            cr.rectangle(0.0, y, cabecera(), alto_carpeta);
            let _ = cr.fill();
            cr.set_source_rgb(fr, fg, fb);
            cr.rectangle(0.0, y, 6.0, alto_carpeta);
            let _ = cr.fill();
            // Flecha: abajo si está abierta, a la derecha si está plegada.
            cr.set_source_rgb(0.93, 0.93, 0.93);
            let (ax, ay) = (16.0, y + alto_carpeta / 2.0);
            if carpeta.plegada {
                cr.move_to(ax - 3.0, ay - 5.0);
                cr.line_to(ax + 4.0, ay);
                cr.line_to(ax - 3.0, ay + 5.0);
            } else {
                cr.move_to(ax - 5.0, ay - 3.0);
                cr.line_to(ax + 5.0, ay - 3.0);
                cr.line_to(ax, ay + 4.0);
            }
            cr.close_path();
            let _ = cr.fill();
            let miembros = nucleo::pista::de_la_carpeta(&pistas, c);
            let mut nombre = carpeta.nombre.clone();
            if nombre.chars().count() > 16 {
                nombre = nombre.chars().take(15).collect::<String>() + "…";
            }
            texto(cr, 30.0, y + 19.0, &nombre, 11.5, true);
            cr.set_source_rgba(0.78, 0.78, 0.78, 1.0);
            let ancho_n = cr.text_extents(&nombre).map_or(60.0, |t| t.x_advance());
            let con_bus = if nucleo::pista::bus_de_carpeta(&pistas, c).is_some() { " · bus" } else { "" };
            texto(cr, 30.0 + ancho_n + 8.0, y + 19.0, &format!("{} pistas{con_bus}", miembros.len()), 9.0, false);
            let todas = |f: &dyn Fn(&engine::Params) -> bool| !miembros.is_empty() && miembros.iter().all(|&k| f(&pistas[k].params));
            for (i, (t, activo, (ar, ag, ab))) in [("M", todas(&|p| p.mute.load(Relaxed)), (0.85, 0.64, 0.23)), ("S", todas(&|p| p.solo.load(Relaxed)), (0.23, 0.43, 0.88))].into_iter().enumerate() {
                let bx = BOTONES + (4 + i) as f64 * 28.0;
                redondeado(cr, bx, y + 5.0, 24.0, 20.0, 6.0);
                if activo {
                    cr.set_source_rgb(ar, ag, ab);
                } else {
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
                }
                let _ = cr.fill();
                cr.set_source_rgba(1.0, 1.0, 1.0, if activo { 1.0 } else { 0.75 });
                texto(cr, bx + 9.0, y + 19.0, t, 10.0, true);
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.06);
            cr.rectangle(0.0, y + alto_carpeta - 1.0, cabecera(), 1.0);
            let _ = cr.fill();
        }
        let _ = cr.restore();
        if alto_fijo > 0.0 {
            cr.set_source_rgba(0.62, 0.73, 0.92, 0.6);
            cr.rectangle(0.0, REGLA + alto_fijo - 1.0, cabecera(), 2.0);
            let _ = cr.fill();
        }
        let _ = cr.restore();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        cr.rectangle(cabecera() - 1.0, 0.0, 1.0, alto);
        let _ = cr.fill();
        // Reordenando: una línea azul donde quedaría la pista.
        if let Some(d) = self.pista_dest.get() {
            let filas = self.pantalla(&pistas, &carpetas).0;
            let y = match filas.get(d) {
                Some(&(y, _)) => y,
                None => filas.last().map_or(REGLA, |&(y, h)| y + h),
            };
            cr.set_source_rgb(0.941, 0.525, 0.176);
            cr.rectangle(0.0, y - 1.5, ancho, 3.0);
            let _ = cr.fill();
        }
    }
}

/// Las columnas a la vista, en orden, con la x donde empieza cada una.
fn columnas_vista() -> Vec<(u8, f64)> {
    let m = columnas();
    let mut x = NOMBRE;
    COLUMNAS_TODAS
        .iter()
        .filter(|(c, _)| m & c != 0)
        .map(|&(c, _)| {
            let r = (c, x);
            x += COLUMNA;
            r
        })
        .collect()
}

/// Cuántas ranuras (de 17 px) entran en una columna de una pista de alto `h` (hasta cinco).
fn ranuras_columna(h: f64) -> usize {
    (((h - 8.0) / 17.0).floor().max(0.0) as usize).min(5)
}

impl Arreglo {
    /// La columna y el número de ranura bajo (x, y) en la cabecera de una pista (el número ya
    /// cuenta desde A: F–J empiezan en 5).
    fn ranura_columna(y0: f64, h: f64, x: f64, y: f64) -> Option<(u8, usize)> {
        let (c, _) = columnas_vista().into_iter().find(|&(_, cx)| x >= cx && x < cx + COLUMNA)?;
        let i = ((y - y0 - 5.0) / 17.0).floor();
        if i < 0.0 || i as usize >= ranuras_columna(h) {
            return None;
        }
        let base = if c & (COL_INS_FJ | COL_ENV_FJ) != 0 { 5 } else { 0 };
        Some((c, base + i as usize))
    }

    /// Clic en una columna: un insert se edita (o se elige uno en un lugar libre; Ctrl+clic lo
    /// enciende o apaga), un envío se arrastra para cambiar su nivel (en un lugar libre se elige el
    /// destino) y entrada, salida y VCA se eligen en el recuadro de la pista.
    fn clic_columna(&self, k: usize, y0: f64, h: f64, x: f64, y: f64) {
        self.e.elegida.set(Some(k));
        self.area.queue_draw();
        let Some((c, i)) = Self::ranura_columna(y0, h, x, y) else { return };
        if self.e.pistas.borrow().get(k).is_none_or(|p| p.tipo == nucleo::pista::TipoPista::Video) {
            return;
        }
        if c & (COL_INS_AE | COL_INS_FJ) != 0 {
            let fx = self.e.pistas.borrow()[k].fx.get(i).cloned();
            let cadena = crate::efectos_ui::Cadena::Pista(k);
            match fx {
                Some(f) if self.mods.get().contains(gdk::ModifierType::CONTROL_MASK) => {
                    f.bypass.store(!f.bypass.load(Relaxed), Relaxed);
                    self.e.cambios.set(true);
                }
                Some(_) => crate::rack::editor_rapido(&self.e, &self.area, x, y, cadena, i),
                None => crate::rack::agregar_efecto_en(&self.e, &self.area, x, y, cadena, None),
            }
            return;
        }
        if c & (COL_ENV_AE | COL_ENV_FJ) != 0 {
            let nivel = self.e.pistas.borrow()[k].envios.get(i).map(|e| e.1);
            match nivel {
                Some(g) => {
                    self.e.paso(false);
                    self.envio_arr.set(Some((k, i, engine::fader_pos(g))));
                }
                None => crate::inspector::abrir(&self.e, k, &self.area, x, y),
            }
            return;
        }
        // Entrada y salida: cada fila con su menú (en la de volumen, el recuadro de la pista).
        match i {
            0 if self.e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Audio && !p.bus) => {
                let ks = if self.e.pistas.borrow()[k].marcada { self.e.marcadas() } else { vec![k] };
                crate::inspector::menu_entrada(&self.e, &self.area, x, y, ks);
            }
            1 => self.menu_salida(k, x, y),
            2 => self.menu_vca(k, x, y),
            _ => crate::inspector::abrir(&self.e, k, &self.area, x, y),
        }
    }

    /// Menú de la salida de la pista `k`: Master o un bus (un bus no sale a otro bus).
    fn menu_salida(&self, k: usize, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let (actual, es_bus, buses) = {
            let pistas = self.e.pistas.borrow();
            let Some(p) = pistas.get(k) else { return };
            let buses: Vec<(usize, String)> = pistas.iter().enumerate().filter(|(j, q)| q.bus && *j != k).map(|(j, q)| (j, q.nombre.clone())).collect();
            (p.salida, p.bus, buses)
        };
        let mut items = vec![Item::Titulo("Salida".into())];
        let destinos: Vec<(Option<usize>, String)> = std::iter::once((None, "Master".to_string())).chain(if es_bus { vec![] } else { buses.into_iter().map(|(j, n)| (Some(j), n)).collect() }).collect();
        for (d, nombre) in destinos {
            let (e, area) = (self.e.clone(), self.area.clone());
            let icono = if d == actual { "object-select-symbolic" } else { "audio-speakers-symbolic" };
            items.push(opcion(icono, nombre, "", move || {
                e.paso(false);
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.salida = d;
                }
                e.reconstruir();
                e.cambios.set(true);
                area.queue_draw();
            }));
        }
        if !es_bus {
            items.push(Item::Separador);
            let (e, area) = (self.e.clone(), self.area.clone());
            items.push(opcion("list-add-symbolic", "Nuevo bus", "", move || {
                e.paso(false);
                let b = crate::inspector::nueva_bus(&e);
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.salida = Some(b);
                }
                e.reconstruir();
                e.cambios.set(true);
                let f = e.al_cambiar.borrow().clone();
                if let Some(f) = f {
                    f();
                }
                area.queue_draw();
            }));
        }
        mostrar(&self.area, x, y, items);
    }

    /// Menú del VCA de la pista `k` (o de las elegidas): ninguno, uno de los que hay o uno nuevo.
    fn menu_vca(&self, k: usize, x: f64, y: f64) {
        use crate::menu::{Item, mostrar, opcion};
        let ks = if self.e.pistas.borrow().get(k).is_some_and(|p| p.marcada) { self.e.marcadas() } else { vec![k] };
        let actual = self.e.pistas.borrow().get(k).and_then(|p| p.vca);
        let vcas: Vec<String> = self.e.vcas.borrow().iter().map(|v| v.nombre.clone()).collect();
        let hecho = |e: &Rc<App>, area: &gtk::DrawingArea| {
            e.aplicar_vcas();
            e.cambios.set(true);
            area.queue_draw();
        };
        let mut items = vec![Item::Titulo("VCA".into())];
        let destinos: Vec<(Option<usize>, String)> = std::iter::once((None, "Sin VCA".to_string())).chain(vcas.into_iter().enumerate().map(|(v, n)| (Some(v), n))).collect();
        for (d, nombre) in destinos {
            let (e, area, ks) = (self.e.clone(), self.area.clone(), ks.clone());
            let icono = if d == actual { "object-select-symbolic" } else { "view-list-symbolic" };
            items.push(opcion(icono, nombre, "", move || {
                e.paso(false);
                {
                    let mut pistas = e.pistas.borrow_mut();
                    for &k in &ks {
                        if let Some(p) = pistas.get_mut(k) {
                            p.vca = d;
                        }
                    }
                    nucleo::pista::limpiar_vcas(&mut pistas, &mut e.vcas.borrow_mut());
                }
                hecho(&e, &area);
            }));
        }
        items.push(Item::Separador);
        let (e, area) = (self.e.clone(), self.area.clone());
        items.push(opcion("list-add-symbolic", "Nuevo VCA con estas pistas", "", move || {
            e.paso(false);
            nucleo::pista::crear_vca(&mut e.pistas.borrow_mut(), &mut e.vcas.borrow_mut(), &ks);
            hecho(&e, &area);
        }));
        mostrar(&self.area, x, y, items);
    }

    /// Las columnas de la cabecera de la pista `k`: inserts, envíos (con su nivel en una línea) y
    /// entrada, salida, VCA y volumen/panorama.
    fn dibujar_columnas(&self, cr: &cairo::Context, pistas: &[nucleo::pista::Pista], k: usize, y: f64, h: f64) {
        use nucleo::pista::{ENVIO_APAGADO, ENVIO_PRE};
        let p = &pistas[k];
        let n = ranuras_columna(h);
        for (c, cx) in columnas_vista() {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.3);
            cr.rectangle(cx, y, 1.0, h - 1.0);
            let _ = cr.fill();
            if p.tipo == nucleo::pista::TipoPista::Video {
                continue;
            }
            let (xa, w) = (cx + 6.0, COLUMNA - 12.0);
            let base = if c & (COL_INS_FJ | COL_ENV_FJ) != 0 { 5 } else { 0 };
            let escribir = |cr: &cairo::Context, ry: f64, dx: f64, t: &str, alfa: f64| {
                let _ = cr.save();
                cr.rectangle(xa, ry, w - 2.0, 15.0);
                cr.clip();
                cr.set_source_rgba(0.91, 0.91, 0.91, alfa);
                texto(cr, xa + dx, ry + 11.0, t, 9.0, false);
                let _ = cr.restore();
            };
            for i in 0..n {
                let ry = y + 5.0 + i as f64 * 17.0;
                match c {
                    COL_INS_AE | COL_INS_FJ => {
                        let f = p.fx.get(base + i);
                        crate::perilla::ranura(cr, xa, ry, w, 15.0, f.map(|f| (!f.bypass.load(Relaxed), (0.3, 0.9, 0.45))));
                        if let Some(f) = f {
                            escribir(cr, ry, 11.0, f.nombre(), 0.95);
                        }
                    }
                    COL_ENV_AE | COL_ENV_FJ => {
                        let e = p.envios.get(base + i);
                        let modo = p.modo_envio(base + i);
                        let luz = if modo & ENVIO_PRE != 0 { (0.3, 0.85, 0.8) } else { (0.95, 0.7, 0.3) };
                        crate::perilla::ranura(cr, xa, ry, w, 15.0, e.map(|_| (modo & ENVIO_APAGADO == 0, luz)));
                        if let Some(&(d, nivel)) = e {
                            let nombre = pistas.get(d).map_or("?", |b| b.nombre.as_str());
                            escribir(cr, ry, 11.0, nombre, if modo & ENVIO_APAGADO != 0 { 0.45 } else { 0.95 });
                            cr.set_source_rgba(0.941, 0.525, 0.176, 0.95);
                            cr.rectangle(xa + 10.0, ry + 12.5, (w - 14.0) * engine::fader_pos(nivel) as f64, 1.5);
                            let _ = cr.fill();
                        }
                    }
                    _ => {
                        crate::perilla::ranura(cr, xa, ry, w, 15.0, None);
                        let (etiqueta, valor) = match i {
                            0 => ("In", crate::mixer::entrada_de(pistas, k)),
                            1 => ("Out", crate::mixer::salida_de(pistas, k)),
                            2 => ("VCA", p.vca.and_then(|v| self.e.vcas.borrow().get(v).map(|v| v.nombre.clone())).unwrap_or_else(|| "—".into())),
                            3 => {
                                let pan = p.params.pan.get();
                                let lado = if pan.abs() < 0.005 { "C".to_string() } else if pan < 0.0 { format!("<{:.0}", -pan * 100.0) } else { format!("{:.0}>", pan * 100.0) };
                                ("Vol", format!("{} · {lado}", texto_db(p.params.gain.get())))
                            }
                            _ => continue,
                        };
                        cr.set_source_rgba(0.55, 0.55, 0.55, 1.0);
                        texto(cr, xa + 5.0, ry + 11.0, etiqueta, 8.0, true);
                        escribir(cr, ry, 27.0, &valor, 0.95);
                    }
                }
            }
        }
    }
}

/// Cómo se reparte la cabecera de una pista según su alto (lo usan el dibujo y los clics, así nunca
/// se enciman), de arriba abajo: la placa con el nombre, la fila del tipo y las cajas de vista y
/// automatización, los botones, el fader y los inserts. Las pistas bajas (Micro, Mini) van en
/// una sola fila: el nombre y los botones de armar, M y S.
struct Cab {
    placa_y: f64,
    placa_ancho: f64,
    fila2: Option<f64>,
    fader: Option<f64>,
    inserts: (f64, usize),
    botones_y: f64,
    botones: &'static [usize],
    compacta: bool,
}

impl Cab {
    const PLACA_ALTO: f64 = 22.0;

    fn de(y0: f64, h: f64) -> Cab {
        if h < 64.0 {
            return Cab {
                placa_y: y0 + ((h - Self::PLACA_ALTO) / 2.0).floor(),
                placa_ancho: NOMBRE - 18.0 - 3.0 * 28.0 - 14.0,
                fila2: None,
                fader: None,
                inserts: (y0, 0),
                botones_y: y0 + ((h - 20.0) / 2.0).floor(),
                botones: &[0, 4, 5],
                compacta: true,
            };
        }
        // Todo va anclado arriba, en este orden: nombre, botones, volumen y, si hay lugar, la fila de
        // tomas, vista y automatización. Así una pista baja (con las tomas contraídas) muestra los
        // botones y el volumen sin tener que estirarla; lo que no entra en el alto no se muestra.
        let botones_y = y0 + 31.0;
        let fader = (h >= 66.0).then_some(y0 + 59.0);
        let fila2 = (h >= 88.0).then_some(y0 + 68.0);
        let desde = y0 + 90.0;
        let n = if fader.is_some() { (((y0 + h - 6.0 - desde) / 17.0).floor().max(0.0) as usize).min(10) } else { 0 };
        Cab { placa_y: y0 + 5.0, placa_ancho: NOMBRE - 46.0, fila2, fader, inserts: (desde, n), botones_y, botones: &[0, 1, 2, 3, 4, 5], compacta: false }
    }

    /// X del botón número `i` de los que se ven.
    fn boton_x(&self, i: usize) -> f64 {
        if self.compacta { NOMBRE - 18.0 - 3.0 * 28.0 + 4.0 + i as f64 * 28.0 } else { BOTONES + i as f64 * 28.0 }
    }
}

/// `t` cortado con «…» para que entre en `ancho` px con la letra que tiene `cr`.
fn recortar(cr: &cairo::Context, t: &str, ancho: f64) -> String {
    let mide = |s: &str| cr.text_extents(s).map_or(0.0, |e| e.x_advance());
    if mide(t) <= ancho {
        return t.to_string();
    }
    let mut c: Vec<char> = t.chars().collect();
    while !c.is_empty() && mide(&(c.iter().collect::<String>() + "…")) > ancho {
        c.pop();
    }
    c.into_iter().collect::<String>() + "…"
}

/// Corta en `corte` (frames) la región de la pista que lo cruza (si hay una y no queda en nada).
fn cortar(p: &mut nucleo::pista::Pista, corte: u64, sr: f64) {
    let min = (0.01 * sr) as u64;
    let Some(j) = p.clips.iter().position(|c| corte > c.start + min && corte + min < c.start + c.len) else { return };
    let c = p.clips[j].clone();
    let d = corte - c.start;
    p.clips[j] = engine::Clip { len: d, fade_out: 0, ..c.clone() };
    p.clips.insert(j + 1, engine::Clip { start: corte, offset: c.offset + d, len: c.len - d, fade_in: 0, ..c });
}

/// Ancho de la banderita de un marcador (según su nombre).
fn ancho_marca(nombre: &str) -> f64 {
    (nombre.chars().count() as f64 * 6.0 + 12.0).clamp(24.0, 160.0)
}
