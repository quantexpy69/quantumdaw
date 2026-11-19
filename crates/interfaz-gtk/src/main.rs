//! QUANTUM en GTK 4: la ventana principal con la barra de menús completa, la barra superior con los
//! íconos de QUANTUM y el motor de audio real (transporte, metrónomo, tempo y métrica).
//!
//! Lo que necesita la canción cargada (abrir, guardar, editar pistas) aparece en los menús pero
//! desactivado hasta la etapa 0, parte 2, del roadmap (docs/roadmap-gtk.md).
use gtk::prelude::*;
use gtk::{Align, Application, ApplicationWindow, Box as Caja, Button, CssProvider, Image, Label, Orientation, ToggleButton, gdk, gio, glib};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
};

const ID: &str = "app.quantum.daw.gtk";

/// Colores de QUANTUM (los de `tema.slint`). Todo en la misma grilla: cápsulas de 36 px, botones de
/// 28 px con radio de 7 px, íconos de 16 px.
const TEMA: &str = r#"
window.quantum {
    background: linear-gradient(180deg, #121823 0%, #0d1118 45%, #0a0d13 100%);
    color: #e6e9ef;
    font-family: "Noto Sans", sans-serif;
    font-size: 11px;
}
popovermenubar { background: transparent; padding: 0 6px; border-bottom: 1px solid rgba(255,255,255,0.05); }
popovermenubar > item { padding: 4px 10px; border-radius: 6px; color: #c9ced8; }
popovermenubar > item:selected { background: rgba(255,255,255,0.08); color: white; }
.barra { padding: 8px 12px; border-bottom: 1px solid rgba(255,255,255,0.07); }
.logo { font-size: 15px; font-weight: 800; letter-spacing: 1.5px; }
.version { font-size: 9px; color: #6b7280; }
.capsula {
    min-height: 36px;
    background: rgba(255,255,255,0.035);
    border: 1px solid rgba(255,255,255,0.10);
    border-radius: 10px;
    padding: 0 3px;
}
.capsula > button, .capsula > menubutton > button {
    min-height: 28px;
    min-width: 28px;
    padding: 0 6px;
    margin: 4px 1px;
    border-radius: 7px;
    border: none;
    box-shadow: none;
    background: transparent;
    color: #c9ced8;
    font-weight: 600;
}
.capsula > button:hover, .capsula > menubutton > button:hover { background: rgba(255,255,255,0.08); }
.capsula > button:checked { background: #3b6fe0; color: white; }
.capsula > button.ambar:checked { background: #d9a43a; }
.capsula > button.play { background: #3b6fe0; min-width: 34px; border-radius: 9px; }
.capsula > button.play:hover { background: #4d80f0; }
.capsula > button.grabar:checked { background: #d9473e; }
.separador { min-width: 1px; margin: 9px 3px; background: rgba(255,255,255,0.10); }
.rejilla { font-size: 10px; font-weight: 700; }
.visor {
    min-height: 36px;
    background: rgba(255,255,255,0.035);
    border: 1px solid rgba(255,255,255,0.07);
    border-radius: 10px;
    padding: 0 12px;
}
.valor { font-size: 15px; font-weight: 800; font-feature-settings: "tnum"; }
.valor.sonando { color: #4cc38a; }
.leyenda { font-size: 8px; font-weight: 700; letter-spacing: 1px; color: #6b7280; }
.panel {
    background: rgba(0,0,0,0.22);
    border: 1px solid rgba(255,255,255,0.07);
    border-radius: 12px;
    margin: 8px;
}
.panel .titulo { font-size: 10px; font-weight: 800; letter-spacing: 1px; color: #8b93a3; margin: 10px 12px; }
.centro .grande { font-size: 18px; font-weight: 800; }
.centro .detalle { color: #8b93a3; }
button.reciente { background: rgba(255,255,255,0.03); border: 1px solid rgba(255,255,255,0.08); border-radius: 10px; padding: 8px 14px; min-width: 440px; box-shadow: none; }
button.reciente:hover { background: rgba(255,255,255,0.07); }
.nombre { font-size: 12px; font-weight: 700; }
.info { color: #8b93a3; font-size: 10px; }
.fila-pista { background: rgba(255,255,255,0.03); border: 1px solid rgba(255,255,255,0.07); border-radius: 8px; padding: 6px 12px; min-width: 440px; }
.fila-pista.elegida { background: rgba(59,111,224,0.22); border-color: rgba(59,111,224,0.7); }
button.ms { min-width: 24px; min-height: 22px; padding: 0; border-radius: 6px; font-size: 10px; font-weight: 800; background: rgba(255,255,255,0.05); border: 1px solid rgba(255,255,255,0.10); box-shadow: none; color: #c9ced8; }
button.ms.mute:checked { background: #d9a43a; color: #1a1205; }
button.ms.solo:checked { background: #3b6fe0; color: white; }
.estado { padding: 4px 12px; color: #8b93a3; font-size: 10px; border-top: 1px solid rgba(255,255,255,0.07); }
"#;

/// Íconos de QUANTUM (los SVG de la interfaz de Slint), pintados del color de la barra y dibujados al
/// doble de tamaño para que se vean nítidos en pantallas HiDPI.
fn icono(nombre: &str) -> Image {
    let svg: &[u8] = match nombre {
        "inicio" => include_bytes!("../../interfaz/ui/iconos/inicio.svg"),
        "detener" => include_bytes!("../../interfaz/ui/iconos/detener.svg"),
        "reproducir" => include_bytes!("../../interfaz/ui/iconos/reproducir.svg"),
        "pausa" => include_bytes!("../../interfaz/ui/iconos/pausa.svg"),
        "grabar" => include_bytes!("../../interfaz/ui/iconos/grabar.svg"),
        "final" => include_bytes!("../../interfaz/ui/iconos/final.svg"),
        "loop" => include_bytes!("../../interfaz/ui/iconos/loop.svg"),
        "seguir" => include_bytes!("../../interfaz/ui/iconos/seguir.svg"),
        "puntero" => include_bytes!("../../interfaz/ui/iconos/puntero.svg"),
        "cuchilla" => include_bytes!("../../interfaz/ui/iconos/cuchilla.svg"),
        "borrar" => include_bytes!("../../interfaz/ui/iconos/borrar.svg"),
        "silenciar" => include_bytes!("../../interfaz/ui/iconos/silenciar.svg"),
        "lapiz" => include_bytes!("../../interfaz/ui/iconos/lapiz.svg"),
        "iman" => include_bytes!("../../interfaz/ui/iconos/iman.svg"),
        "lupa-menos" => include_bytes!("../../interfaz/ui/iconos/lupa-menos.svg"),
        "lupa-mas" => include_bytes!("../../interfaz/ui/iconos/lupa-mas.svg"),
        "metronomo" => include_bytes!("../../interfaz/ui/iconos/metronomo.svg"),
        "inspector" => include_bytes!("../../interfaz/ui/iconos/inspector.svg"),
        "panel" => include_bytes!("../../interfaz/ui/iconos/panel.svg"),
        "biblioteca" => include_bytes!("../../interfaz/ui/iconos/biblioteca.svg"),
        _ => b"",
    };
    let texto = String::from_utf8_lossy(svg).replace("#000", "#dfe3ea").replacen("<svg ", "<svg width=\"32\" height=\"32\" ", 1);
    let img = match gdk::Texture::from_bytes(&glib::Bytes::from_owned(texto.into_bytes())) {
        Ok(t) => Image::from_paintable(Some(&t)),
        Err(_) => Image::new(),
    };
    img.set_pixel_size(16);
    img
}

fn capsula() -> Caja {
    let c = Caja::new(Orientation::Horizontal, 0);
    c.add_css_class("capsula");
    c.set_valign(Align::Center);
    c
}

fn separador() -> Caja {
    let s = Caja::new(Orientation::Horizontal, 0);
    s.add_css_class("separador");
    s
}

/// Botón con ícono ligado a una acción (`app.algo` o `app.algo::valor`).
fn boton(icono_: &str, accion: &str, ayuda: &str) -> Button {
    let b = Button::new();
    b.set_child(Some(&icono(icono_)));
    b.set_detailed_action_name(accion);
    b.set_tooltip_text(Some(ayuda));
    b
}

fn interruptor(icono_: &str, accion: &str, ayuda: &str) -> ToggleButton {
    let b = ToggleButton::new();
    b.set_child(Some(&icono(icono_)));
    b.set_detailed_action_name(accion);
    b.set_tooltip_text(Some(ayuda));
    b
}

/// Visor de la barra: valor grande arriba y leyenda abajo, centrados.
fn visor(leyenda: &str, ancho: i32) -> (Caja, Label) {
    let c = Caja::new(Orientation::Vertical, 0);
    c.add_css_class("visor");
    c.set_valign(Align::Center);
    c.set_size_request(ancho, 36);
    let dentro = Caja::new(Orientation::Vertical, 0);
    dentro.set_valign(Align::Center);
    dentro.set_vexpand(true);
    let v = Label::new(None);
    v.add_css_class("valor");
    let l = Label::new(Some(leyenda));
    l.add_css_class("leyenda");
    dentro.append(&v);
    dentro.append(&l);
    c.append(&dentro);
    (c, v)
}

/// El motor de audio y sus flujos, que tienen que seguir vivos.
struct Motor {
    motor: Arc<engine::Engine>,
    _flujos: Box<dyn std::any::Any>,
}

/// Lo que comparten las acciones y el refresco.
/// Una foto para deshacer: tempo, métrica, pistas y la elegida.
#[derive(Clone)]
struct Foto {
    bpm: f32,
    metrica: (u32, u32),
    pistas: Vec<nucleo::pista::Pista>,
    elegida: Option<usize>,
}

/// Audio importado: (nombre, ruta dentro de la canción, lo decodificado).
type Importacion = std::sync::mpsc::Receiver<Vec<(String, String, Result<Vec<[f32; 2]>, String>)>>;

type Carga = std::sync::mpsc::Receiver<(PathBuf, Result<nucleo::cancion::Abierta, String>)>;

struct App {
    motor: Option<Motor>,
    bpm: Cell<f32>,
    metrica: Cell<(u32, u32)>,
    /// Canción que se está leyendo en otro hilo.
    cargando: RefCell<Option<Carga>>,
    /// Canción abierta (carpeta), si hay cambios sin guardar, metrónomo y loop.
    dir: RefCell<Option<PathBuf>>,
    cambios: Cell<bool>,
    metronomo: Cell<bool>,
    looping: Cell<bool>,
    /// Deshacer y rehacer (tempo y métrica); los cambios seguidos de tempo se juntan en uno.
    atras: RefCell<Vec<Foto>>,
    adelante: RefCell<Vec<Foto>>,
    ultimo_paso: Cell<Option<std::time::Instant>>,
    /// Pistas de la canción y la elegida.
    pistas: RefCell<Vec<nucleo::pista::Pista>>,
    elegida: Cell<Option<usize>>,
    importando: RefCell<Option<Importacion>>,
}

impl App {
    /// Lee la canción de `dir` en otro hilo (el refresco la recibe y la pone en el motor).
    fn abrir(&self, dir: PathBuf) {
        let Some(m) = &self.motor else { return };
        let sr = m.motor.sample_rate;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = nucleo::cancion::abrir(&dir, sr).map_err(|e| format!("{e:#}"));
            let _ = tx.send((dir, r));
        });
        *self.cargando.borrow_mut() = Some(rx);
    }
    /// Pone la canción en el motor: pistas, master, tempo y métrica.
    fn poner_cancion(&self, c: &nucleo::cancion::Abierta) {
        let Some(m) = &self.motor else { return };
        m.motor.playing.store(false, Relaxed);
        m.motor.pos.store(0, Relaxed);
        let ich = m.motor.in_channels;
        m.motor.graph.store(Arc::new(c.pistas.iter().map(|p| nucleo::pista::nodo(p, ich, None)).collect()));
        m.motor.master_fx.store(Arc::new(c.master_fx.clone()));
        self.poner_tempo(c.bpm);
        self.poner_metrica(c.metrica.0, c.metrica.1);
        let (a, b) = c.loop_secs;
        let sr = m.motor.sample_rate as f64;
        if b > a {
            m.motor.loop_start.store((a * sr) as u64, Relaxed);
            m.motor.loop_end.store((b * sr) as u64, Relaxed);
        }
        self.looping.set(c.looping && b > a);
        m.motor.looping.store(self.looping.get(), Relaxed);
        self.metronomo.set(c.metronomo);
        m.motor.metronome.store(c.metronomo, Relaxed);
        self.atras.borrow_mut().clear();
        self.adelante.borrow_mut().clear();
        self.cambios.set(false);
    }
    /// Guarda el estado para deshacer (los cambios seguidos, en menos de 1 s, cuentan como uno).
    fn foto(&self) -> Foto {
        Foto { bpm: self.bpm.get(), metrica: self.metrica.get(), pistas: self.pistas.borrow().clone(), elegida: self.elegida.get() }
    }
    /// Guarda una foto para deshacer. Con `juntar`, los cambios seguidos (en menos de 1 s, como los
    /// giros de la rueda sobre el tempo) cuentan como uno.
    fn paso(&self, juntar: bool) {
        let ahora = std::time::Instant::now();
        let junto = juntar && self.ultimo_paso.get().is_some_and(|t| ahora.duration_since(t).as_secs_f32() < 1.0);
        self.ultimo_paso.set(juntar.then_some(ahora));
        if !junto {
            let f = self.foto();
            let mut atras = self.atras.borrow_mut();
            atras.push(f);
            // Hasta 100 pasos atrás.
            let sobra = atras.len().saturating_sub(100);
            atras.drain(..sobra);
            self.adelante.borrow_mut().clear();
        }
        self.cambios.set(true);
    }
    fn volver(&self, desde: &RefCell<Vec<Foto>>, hacia: &RefCell<Vec<Foto>>) -> bool {
        let Some(f) = desde.borrow_mut().pop() else { return false };
        hacia.borrow_mut().push(self.foto());
        self.poner_tempo(f.bpm);
        self.poner_metrica(f.metrica.0, f.metrica.1);
        *self.pistas.borrow_mut() = f.pistas;
        self.elegida.set(f.elegida);
        self.reconstruir();
        self.cambios.set(true);
        self.ultimo_paso.set(None);
        true
    }
    /// Copia los archivos a la carpeta de audio de la canción y los decodifica en otro hilo (cada uno
    /// será una pista nueva). Devuelve cuántos se copiaron.
    fn importar(&self, archivos: Vec<PathBuf>) -> Result<usize, String> {
        let Some(dir) = self.dir.borrow().clone() else { return Err("Abre o crea una canción antes de importar".into()) };
        let Some(m) = &self.motor else { return Err("Sin audio".into()) };
        let carpeta = dir.join(project::AUDIO_DIR);
        std::fs::create_dir_all(&carpeta).map_err(|e| format!("No se pudo crear {}: {e}", carpeta.display()))?;
        let mut copias = Vec::new();
        for a in archivos {
            let nombre = a.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "audio".into());
            // Sin pisar lo que ya hay: «toma.wav», «toma 2.wav»…
            let (base, ext) = match nombre.rsplit_once('.') { Some((b, e)) => (b.to_string(), format!(".{e}")), None => (nombre.clone(), String::new()) };
            let mut final_ = nombre.clone();
            let mut k = 2;
            while carpeta.join(&final_).exists() {
                final_ = format!("{base} {k}{ext}");
                k += 1;
            }
            std::fs::copy(&a, carpeta.join(&final_)).map_err(|e| format!("No se pudo copiar {}: {e}", a.display()))?;
            copias.push((base, format!("{}/{final_}", project::AUDIO_DIR), carpeta.join(&final_)));
        }
        let n = copias.len();
        let sr = m.motor.sample_rate;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rutas: Vec<PathBuf> = copias.iter().map(|c| c.2.clone()).collect();
            let decodificados = nucleo::importar::decodificar(&rutas, sr);
            let _ = tx.send(copias.into_iter().zip(decodificados).map(|((nombre, rel, _), (_, r))| (nombre, rel, r)).collect());
        });
        *self.importando.borrow_mut() = Some(rx);
        Ok(n)
    }
    /// Las pistas al motor (después de agregar, borrar o reordenar).
    fn reconstruir(&self) {
        let Some(m) = &self.motor else { return };
        let ich = m.motor.in_channels;
        m.motor.graph.store(Arc::new(self.pistas.borrow().iter().map(|p| nucleo::pista::nodo(p, ich, None)).collect()));
    }
    fn guardar(&self) -> Result<String, String> {
        let Some(dir) = self.dir.borrow().clone() else { return Err("No hay una canción abierta".into()) };
        let a = nucleo::cancion::Ajustes { bpm: self.bpm.get(), metrica: self.metrica.get(), metronomo: self.metronomo.get(), looping: self.looping.get() };
        nucleo::cancion::guardar(&dir, &a, &self.pistas.borrow(), self.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate)).map_err(|e| format!("No se pudo guardar: {e:#}"))?;
        self.cambios.set(false);
        Ok(format!("Guardada en {}", dir.display()))
    }
    fn poner_tempo(&self, bpm: f32) {
        let bpm = bpm.clamp(20.0, 300.0).round();
        self.bpm.set(bpm);
        if let Some(m) = &self.motor {
            m.motor.tempo.store(Arc::new(vec![(0, bpm)]));
        }
    }
    fn poner_metrica(&self, n: u32, d: u32) {
        self.metrica.set((n, d));
        if let Some(m) = &self.motor {
            m.motor.beats.store(n, Relaxed);
            m.motor.unit.store(d, Relaxed);
        }
    }
}

/// La barra de menús: Archivo, Editar, Pista, Ver, Transporte y Ayuda.
fn menus() -> gio::Menu {
    let seccion = |items: &[(&str, &str)]| {
        let m = gio::Menu::new();
        for (t, a) in items {
            m.append(Some(t), Some(a));
        }
        m
    };
    let menu = |secciones: &[gio::Menu]| {
        let m = gio::Menu::new();
        for s in secciones {
            m.append_section(None, s);
        }
        m
    };
    let barra = gio::Menu::new();
    barra.append_submenu(Some("Archivo"), &menu(&[
        seccion(&[("Nueva canción", "app.nueva"), ("Abrir…", "app.abrir"), ("Guardar", "app.guardar"), ("Guardar como…", "app.guardar-como")]),
        seccion(&[("Importar audio…", "app.importar"), ("Exportar…", "app.exportar")]),
        seccion(&[("Preferencias…", "app.preferencias")]),
        seccion(&[("Salir", "app.salir")]),
    ]));
    barra.append_submenu(Some("Editar"), &menu(&[
        seccion(&[("Deshacer", "app.deshacer"), ("Rehacer", "app.rehacer")]),
        seccion(&[("Cortar", "app.cortar"), ("Copiar", "app.copiar"), ("Pegar", "app.pegar"), ("Borrar", "app.borrar")]),
        seccion(&[("Puntero", "app.herramienta::0"), ("Cuchilla", "app.herramienta::1"), ("Goma", "app.herramienta::2"), ("Silenciar regiones", "app.herramienta::3"), ("Lápiz", "app.herramienta::4")]),
    ]));
    barra.append_submenu(Some("Pista"), &menu(&[
        seccion(&[("Nueva pista de audio", "app.nueva-audio"), ("Nueva pista de instrumento", "app.nueva-instrumento"), ("Nueva pista de bus", "app.nueva-bus")]),
        seccion(&[("Cambiar nombre…", "app.renombrar"), ("Duplicar pista", "app.duplicar"), ("Eliminar pista", "app.eliminar")]),
    ]));
    let ver = menu(&[
        seccion(&[("Arreglo", "app.vista::0"), ("Mixer", "app.vista::1"), ("Master", "app.vista::2")]),
        seccion(&[("Inspector", "app.inspector"), ("Panel inferior", "app.panel"), ("Biblioteca", "app.biblioteca")]),
        seccion(&[("Acercar", "app.acercar"), ("Alejar", "app.alejar"), ("Ajustar a la rejilla", "app.iman")]),
    ]);
    ver.append_submenu(Some("Paso de la rejilla"), &seccion(&[("Compás", "app.rejilla::1"), ("1/2", "app.rejilla::2"), ("1/4", "app.rejilla::4"), ("1/8", "app.rejilla::8"), ("1/16", "app.rejilla::16")]));
    barra.append_submenu(Some("Ver"), &ver);
    let transporte = menu(&[
        seccion(&[("Reproducir / pausa", "app.reproducir"), ("Detener", "app.detener"), ("Grabar", "app.grabar")]),
        seccion(&[("Ir al inicio", "app.inicio"), ("Ir al final", "app.final")]),
        seccion(&[("Loop", "app.loop"), ("Seguir la reproducción", "app.seguir"), ("Metrónomo", "app.metronomo")]),
        seccion(&[("Subir el tempo", "app.tempo-mas"), ("Bajar el tempo", "app.tempo-menos")]),
    ]);
    transporte.append_submenu(Some("Métrica"), &seccion(&[("2/4", "app.metrica::2/4"), ("3/4", "app.metrica::3/4"), ("4/4", "app.metrica::4/4"), ("5/4", "app.metrica::5/4"), ("6/8", "app.metrica::6/8"), ("7/8", "app.metrica::7/8")]));
    barra.append_submenu(Some("Transporte"), &transporte);
    barra.append_submenu(Some("Ayuda"), &menu(&[seccion(&[("Atajos de teclado", "app.atajos"), ("Acerca de QUANTUM", "app.acerca")])]));
    barra
}

/// Canciones recientes como botones (un clic la abre).
fn mostrar_recientes(lista: &Caja, e: &Rc<App>) {
    while let Some(h) = lista.first_child() {
        lista.remove(&h);
    }
    let fichas: Vec<nucleo::tipos::Ficha> = nucleo::proyecto::recientes().iter().filter_map(|d| nucleo::proyecto::ficha(d)).take(8).collect();
    if fichas.is_empty() {
        return;
    }
    let t = Label::new(Some("CANCIONES RECIENTES"));
    t.add_css_class("leyenda");
    lista.append(&t);
    for f in fichas {
        let b = Button::new();
        b.add_css_class("reciente");
        let c = Caja::new(Orientation::Vertical, 2);
        let n = Label::new(Some(&f.titulo));
        n.add_css_class("nombre");
        n.set_halign(Align::Start);
        let i = Label::new(Some(&format!("{} pistas · {} · guardada {}", f.pistas, f.tempo, f.guardado)));
        i.add_css_class("info");
        i.set_halign(Align::Start);
        c.append(&n);
        c.append(&i);
        b.set_child(Some(&c));
        let (e, ruta) = (e.clone(), PathBuf::from(&f.ruta));
        b.connect_clicked(move |_| e.abrir(ruta.clone()));
        lista.append(&b);
    }
}

/// Las pistas de la canción (hasta que llegue el arreglo, en la etapa 2): clic para elegir, M y S.
fn mostrar_pistas(lista: &Caja, e: &Rc<App>) {
    while let Some(h) = lista.first_child() {
        lista.remove(&h);
    }
    let elegida = e.elegida.get();
    for (k, p) in e.pistas.borrow().iter().enumerate() {
        let fila = Caja::new(Orientation::Horizontal, 10);
        fila.add_css_class("fila-pista");
        if elegida == Some(k) {
            fila.add_css_class("elegida");
        }
        // El color de la pista: una barrita redondeada dibujada a mano.
        let color = gtk::DrawingArea::new();
        color.set_size_request(6, 26);
        color.set_valign(Align::Center);
        let (r, g, b) = (((p.color >> 16) & 255) as f64 / 255.0, ((p.color >> 8) & 255) as f64 / 255.0, (p.color & 255) as f64 / 255.0);
        color.set_draw_func(move |_, cr, w, h| {
            let (w, h, rad) = (w as f64, h as f64, 3.0);
            cr.new_sub_path();
            cr.arc(w - rad, rad, rad, -std::f64::consts::FRAC_PI_2, 0.0);
            cr.arc(w - rad, h - rad, rad, 0.0, std::f64::consts::FRAC_PI_2);
            cr.arc(rad, h - rad, rad, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
            cr.arc(rad, rad, rad, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
            cr.close_path();
            cr.set_source_rgb(r, g, b);
            let _ = cr.fill();
        });
        let n = Label::new(Some(&format!("{}  {}", k + 1, p.nombre)));
        n.add_css_class("nombre");
        n.set_halign(Align::Start);
        n.set_hexpand(true);
        let regiones = p.clips.len();
        let tipo = match p.tipo {
            nucleo::pista::TipoPista::Instrumento => "instrumento",
            nucleo::pista::TipoPista::Video => "video",
            nucleo::pista::TipoPista::Audio => "audio",
        };
        let i = Label::new(Some(&format!("{tipo} · {regiones} {}", if regiones == 1 { "región" } else { "regiones" })));
        i.add_css_class("info");
        fila.append(&color);
        fila.append(&n);
        fila.append(&i);
        // Mute y solo, directo sobre la mezcla de la pista.
        for (texto, clase, es_solo) in [("M", "mute", false), ("S", "solo", true)] {
            let b = ToggleButton::with_label(texto);
            b.add_css_class("ms");
            b.add_css_class(clase);
            let atomo = if es_solo { &p.params.solo } else { &p.params.mute };
            b.set_active(atomo.load(Relaxed));
            let (params, e2) = (p.params.clone(), e.clone());
            b.connect_toggled(move |b| {
                if es_solo { params.solo.store(b.is_active(), Relaxed) } else { params.mute.store(b.is_active(), Relaxed) }
                e2.cambios.set(true);
            });
            fila.append(&b);
        }
        let clic = gtk::GestureClick::new();
        let (e2, lista2) = (e.clone(), lista.clone());
        clic.connect_released(move |_, _, _, _| {
            e2.elegida.set(Some(k));
            let (e3, l3) = (e2.clone(), lista2.clone());
            glib::idle_add_local_once(move || mostrar_pistas(&l3, &e3));
        });
        fila.add_controller(clic);
        lista.append(&fila);
    }
}

/// Una carpeta para una canción nueva en la carpeta de proyectos («Nombre», «Nombre 2»…).
fn carpeta_libre(nombre: &str) -> PathBuf {
    let raiz = nucleo::proyecto::Ajustes::cargar().carpeta_proyectos();
    let limpio: String = nombre.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let mut dir = raiz.join(limpio.trim());
    let mut k = 2;
    while dir.exists() {
        dir = raiz.join(format!("{} {k}", limpio.trim()));
        k += 1;
    }
    dir
}

/// Crea una canción vacía (120 BPM, 4/4) y devuelve su carpeta.
fn nueva_cancion(nombre: &str) -> Result<PathBuf, String> {
    let dir = carpeta_libre(nombre);
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear la carpeta: {e}"))?;
    let mut p = project::Project { bpm: 120.0, signature: (4, 4), ..Default::default() };
    p.meta.title = nombre.trim().to_string();
    p.save(&dir).map_err(|e| format!("No se pudo crear la canción: {e:#}"))?;
    Ok(dir)
}

fn copiar_carpeta(desde: &std::path::Path, hacia: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(hacia)?;
    for e in std::fs::read_dir(desde)? {
        let e = e?;
        let destino = hacia.join(e.file_name());
        if e.file_type()?.is_dir() { copiar_carpeta(&e.path(), &destino)? } else { std::fs::copy(e.path(), destino).map(|_| ())? }
    }
    Ok(())
}

/// Pide un nombre en una ventanita (Enter acepta, Esc cancela).
fn pedir_nombre(padre: &ApplicationWindow, titulo: &str, actual: &str, listo: impl Fn(String) + 'static) {
    let v = gtk::Window::builder().transient_for(padre).modal(true).title(titulo).default_width(360).resizable(false).build();
    v.add_css_class("quantum");
    let caja = Caja::new(Orientation::Vertical, 10);
    caja.set_margin_top(14);
    caja.set_margin_bottom(14);
    caja.set_margin_start(14);
    caja.set_margin_end(14);
    let entrada = gtk::Entry::new();
    entrada.set_text(actual);
    let botones = Caja::new(Orientation::Horizontal, 8);
    botones.set_halign(Align::End);
    let cancelar = Button::with_label("Cancelar");
    let aceptar = Button::with_label("Aceptar");
    aceptar.add_css_class("suggested-action");
    botones.append(&cancelar);
    botones.append(&aceptar);
    caja.append(&entrada);
    caja.append(&botones);
    v.set_child(Some(&caja));
    let listo = Rc::new(listo);
    let hecho = {
        let (v, entrada, listo) = (v.clone(), entrada.clone(), listo.clone());
        move || {
            let t = entrada.text().trim().to_string();
            if !t.is_empty() {
                listo(t);
            }
            v.close();
        }
    };
    let h2 = hecho.clone();
    entrada.connect_activate(move |_| h2());
    aceptar.connect_clicked(move |_| hecho());
    let v2 = v.clone();
    cancelar.connect_clicked(move |_| v2.close());
    v.present();
    entrada.grab_focus();
}

fn construir(app: &Application) {
    if let Some(ajustes) = gtk::Settings::default() {
        ajustes.set_gtk_application_prefer_dark_theme(true);
    }
    let proveedor = CssProvider::new();
    proveedor.load_from_string(TEMA);
    if let Some(pantalla) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&pantalla, &proveedor, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }

    // Motor de audio con la configuración guardada (la misma que usa la interfaz de Slint).
    let ajustes = nucleo::proyecto::Ajustes::cargar();
    let (motor, aviso_motor) = match engine::Engine::start(&ajustes.audio()) {
        Ok((motor, flujos)) => (Some(Motor { motor, _flujos: Box::new(flujos) }), String::new()),
        Err(e) => (None, format!(" · sin audio: {e:#}")),
    };
    let estado = Rc::new(App { motor, bpm: Cell::new(120.0), metrica: Cell::new((4, 4)), cargando: RefCell::new(None), dir: RefCell::new(None), cambios: Cell::new(false), metronomo: Cell::new(false), looping: Cell::new(false), atras: RefCell::new(vec![]), adelante: RefCell::new(vec![]), ultimo_paso: Cell::new(None), pistas: RefCell::new(vec![]), elegida: Cell::new(None), importando: RefCell::new(None) });
    estado.poner_tempo(120.0);
    estado.poner_metrica(4, 4);
    // QUANTUM_ABRIR=carpeta: abre esa canción al arrancar (pruebas y capturas).
    if let Some(d) = std::env::var_os("QUANTUM_ABRIR") {
        estado.abrir(PathBuf::from(d));
    }

    // ── Barra superior ──
    let barra = Caja::new(Orientation::Horizontal, 8);
    barra.add_css_class("barra");
    barra.set_vexpand(false);
    let logo = Caja::new(Orientation::Vertical, 0);
    logo.set_valign(Align::Center);
    let nombre = Label::new(Some("QUANTUM"));
    nombre.add_css_class("logo");
    let version = Label::new(Some(&format!("v{} · GTK", env!("CARGO_PKG_VERSION"))));
    version.add_css_class("version");
    version.set_halign(Align::Start);
    logo.append(&nombre);
    logo.append(&version);
    barra.append(&logo);

    let vistas = capsula();
    for (k, t) in ["Arreglo", "Mixer", "Master"].iter().enumerate() {
        let b = ToggleButton::with_label(t);
        b.set_detailed_action_name(&format!("app.vista::{k}"));
        vistas.append(&b);
    }
    barra.append(&vistas);

    let transporte = capsula();
    transporte.append(&boton("inicio", "app.inicio", "Ir al inicio (Inicio)"));
    transporte.append(&boton("detener", "app.detener", "Detener (otra vez: al inicio)"));
    let play = boton("reproducir", "app.reproducir", "Reproducir / pausa (Espacio)");
    play.add_css_class("play");
    transporte.append(&play);
    let grabar = interruptor("grabar", "app.grabar", "Grabar en las pistas armadas (Ctrl+R)");
    grabar.add_css_class("grabar");
    transporte.append(&grabar);
    transporte.append(&boton("final", "app.final", "Ir al final (Fin)"));
    transporte.append(&separador());
    transporte.append(&interruptor("loop", "app.loop", "Loop (L)"));
    transporte.append(&interruptor("seguir", "app.seguir", "Seguir la reproducción (F)"));
    barra.append(&transporte);

    let herramientas = capsula();
    for (k, (i, a)) in [("puntero", "Puntero (V)"), ("cuchilla", "Cuchilla (C)"), ("borrar", "Goma (E)"), ("silenciar", "Silenciar regiones (U)"), ("lapiz", "Lápiz: automatización (P)")].iter().enumerate() {
        herramientas.append(&interruptor(i, &format!("app.herramienta::{k}"), a));
    }
    herramientas.append(&separador());
    let iman = interruptor("iman", "app.iman", "Ajustar a la rejilla (N)");
    iman.add_css_class("ambar");
    herramientas.append(&iman);
    let rejilla = gtk::MenuButton::new();
    rejilla.set_label("1/4");
    rejilla.set_always_show_arrow(false);
    rejilla.add_css_class("rejilla");
    rejilla.set_tooltip_text(Some("Paso de la rejilla"));
    let menu_rejilla = gio::Menu::new();
    for (t, v) in [("Compás", 1), ("1/2", 2), ("1/4", 4), ("1/8", 8), ("1/16", 16)] {
        menu_rejilla.append(Some(t), Some(&format!("app.rejilla::{v}")));
    }
    rejilla.set_menu_model(Some(&menu_rejilla));
    herramientas.append(&rejilla);
    herramientas.append(&separador());
    herramientas.append(&boton("lupa-menos", "app.alejar", "Alejar (Ctrl+−)"));
    herramientas.append(&boton("lupa-mas", "app.acercar", "Acercar (Ctrl++)"));
    barra.append(&herramientas);

    let (caja_tiempo, tiempo) = visor("TIEMPO", 96);
    barra.append(&caja_tiempo);
    let compas = capsula();
    compas.append(&interruptor("metronomo", "app.metronomo", "Metrónomo (K)"));
    let (caja_pos, posicion) = visor("POSICIÓN", 82);
    caja_pos.remove_css_class("visor");
    compas.append(&caja_pos);
    barra.append(&compas);
    let (caja_bpm, bpm) = visor("BPM", 66);
    caja_bpm.set_tooltip_text(Some("Tempo: rueda del mouse ±1 (Mayús ±10) · Ctrl ↑ / Ctrl ↓"));
    barra.append(&caja_bpm);
    let (caja_metrica, metrica) = visor("MÉTRICA", 66);
    caja_metrica.set_tooltip_text(Some("Métrica: clic para elegir"));
    barra.append(&caja_metrica);

    let espacio = Caja::new(Orientation::Horizontal, 0);
    espacio.set_hexpand(true);
    barra.append(&espacio);
    let paneles = capsula();
    paneles.append(&interruptor("inspector", "app.inspector", "Inspector (I)"));
    paneles.append(&interruptor("panel", "app.panel", "Panel inferior (D)"));
    paneles.append(&interruptor("biblioteca", "app.biblioteca", "Biblioteca (B)"));
    barra.append(&paneles);

    // ── Cuerpo: inspector, centro y biblioteca; abajo, el panel inferior ──
    let panel = |titulo: &str, ancho: i32, alto: i32| {
        let p = Caja::new(Orientation::Vertical, 0);
        p.add_css_class("panel");
        p.set_size_request(ancho, alto);
        let t = Label::new(Some(titulo));
        t.add_css_class("titulo");
        t.set_halign(Align::Start);
        p.append(&t);
        p
    };
    let inspector = panel("INSPECTOR", 250, -1);
    let biblioteca = panel("BIBLIOTECA", 300, -1);
    let inferior = panel("DISPOSITIVOS", -1, 240);
    inspector.set_visible(false);
    inferior.set_visible(false);
    let centro = Caja::new(Orientation::Vertical, 6);
    centro.add_css_class("panel");
    centro.add_css_class("centro");
    centro.set_hexpand(true);
    centro.set_vexpand(true);
    let titulo_vista = Label::new(Some("Arreglo"));
    titulo_vista.add_css_class("grande");
    titulo_vista.set_vexpand(true);
    titulo_vista.set_valign(Align::End);
    let detalle = Label::new(Some("Llega en la etapa 2 del roadmap (docs/roadmap-gtk.md)."));
    detalle.add_css_class("detalle");
    detalle.set_vexpand(true);
    detalle.set_valign(Align::Start);
    centro.append(&titulo_vista);
    centro.append(&detalle);
    let lista = Caja::new(Orientation::Vertical, 6);
    lista.set_halign(Align::Center);
    lista.set_vexpand(true);
    lista.set_valign(Align::Start);
    centro.append(&lista);
    mostrar_recientes(&lista, &estado);
    let columna = Caja::new(Orientation::Vertical, 0);
    columna.set_hexpand(true);
    columna.append(&centro);
    columna.append(&inferior);
    let medio = Caja::new(Orientation::Horizontal, 0);
    medio.set_vexpand(true);
    medio.append(&inspector);
    medio.append(&columna);
    medio.append(&biblioteca);

    let estado_txt = Label::new(Some(&format!("QUANTUM GTK · {} efectos de QUANTUM{aviso_motor}", nucleo::efectos::catalogo(false).len())));
    estado_txt.add_css_class("estado");
    estado_txt.set_halign(Align::Start);
    estado_txt.set_ellipsize(gtk::pango::EllipsizeMode::End);

    let raiz = Caja::new(Orientation::Vertical, 0);
    raiz.append(&gtk::PopoverMenuBar::from_model(Some(&menus())));
    raiz.append(&barra);
    raiz.append(&medio);
    raiz.append(&estado_txt);
    let ventana = ApplicationWindow::builder().application(app).title("QUANTUM").default_width(1440).default_height(880).child(&raiz).build();
    ventana.add_css_class("quantum");

    // ── Acciones ──
    let accion = |nombre: &str, f: Box<dyn Fn()>| {
        let a = gio::SimpleAction::new(nombre, None);
        a.connect_activate(move |_, _| f());
        app.add_action(&a);
        a
    };
    let interruptor_accion = |nombre: &str, inicial: bool, f: Box<dyn Fn(bool)>| {
        let a = gio::SimpleAction::new_stateful(nombre, None, &inicial.to_variant());
        a.connect_activate(move |a, _| {
            let v = !a.state().and_then(|s| s.get::<bool>()).unwrap_or(false);
            a.set_state(&v.to_variant());
            f(v);
        });
        app.add_action(&a);
    };
    let eleccion = |nombre: &str, inicial: &str, f: Box<dyn Fn(&str)>| {
        let a = gio::SimpleAction::new_stateful(nombre, Some(glib::VariantTy::STRING), &inicial.to_variant());
        a.connect_activate(move |a, v| {
            if let Some(v) = v.and_then(|v| v.get::<String>()) {
                a.set_state(&v.to_variant());
                f(&v);
            }
        });
        app.add_action(&a);
    };
    let avisar = {
        let l = estado_txt.clone();
        move |t: &str| l.set_text(t)
    };

    // Lo que espera a la canción cargada (etapa 0, parte 2): visible pero desactivado.
    {
        let (e, v) = (estado.clone(), ventana.clone());
        accion("abrir", Box::new(move || {
            let e = e.clone();
            let dialogo = gtk::FileDialog::builder().title("Abrir una canción de QUANTUM").modal(true).build();
            dialogo.set_initial_folder(Some(&gio::File::for_path(nucleo::proyecto::Ajustes::cargar().carpeta_proyectos())));
            dialogo.select_folder(Some(&v), gio::Cancellable::NONE, move |r| {
                if let Some(dir) = r.ok().and_then(|f| f.path()) {
                    e.abrir(dir);
                }
            });
        }));
    }
    {
        let (e, avisar) = (estado.clone(), avisar.clone());
        accion("guardar", Box::new(move || avisar(&match e.guardar() { Ok(t) | Err(t) => t })));
    }
    for (nombre, adelante) in [("deshacer", false), ("rehacer", true)] {
        let (e, avisar, l) = (estado.clone(), avisar.clone(), lista.clone());
        accion(nombre, Box::new(move || {
            let hecho = if adelante { e.volver(&e.adelante, &e.atras) } else { e.volver(&e.atras, &e.adelante) };
            if hecho {
                mostrar_pistas(&l, &e);
            }
            avisar(if !hecho { "No hay nada para deshacer" } else if adelante { "Rehecho" } else { "Deshecho" });
        }));
    }
    // Pistas: nueva de audio o instrumento, renombrar, duplicar y eliminar la elegida.
    for (nombre, tipo) in [("nueva-audio", nucleo::pista::TipoPista::Audio), ("nueva-instrumento", nucleo::pista::TipoPista::Instrumento)] {
        let (e, l, avisar) = (estado.clone(), lista.clone(), avisar.clone());
        accion(nombre, Box::new(move || {
            e.paso(false);
            let n = e.pistas.borrow().len();
            let base = if tipo == nucleo::pista::TipoPista::Audio { "Audio" } else { "Instrumento" };
            let p = nucleo::pista::Pista::nueva(format!("{base} {}", n + 1), nucleo::pista::COLORES[n % nucleo::pista::COLORES.len()], tipo, vec![]);
            e.pistas.borrow_mut().push(p);
            e.elegida.set(Some(n));
            e.cambios.set(true);
            e.reconstruir();
            mostrar_pistas(&l, &e);
            avisar(&format!("Pista «{base} {}» agregada", n + 1));
        }));
    }
    {
        let (e, l, v) = (estado.clone(), lista.clone(), ventana.clone());
        accion("renombrar", Box::new(move || {
            let Some(k) = e.elegida.get().filter(|&k| k < e.pistas.borrow().len()) else { return };
            let actual = e.pistas.borrow()[k].nombre.clone();
            let (e2, l2) = (e.clone(), l.clone());
            pedir_nombre(&v, "Cambiar el nombre de la pista", &actual, move |t| {
                e2.paso(false);
                if let Some(p) = e2.pistas.borrow_mut().get_mut(k) {
                    p.nombre = t;
                }
                e2.cambios.set(true);
                mostrar_pistas(&l2, &e2);
            });
        }));
    }
    {
        let (e, l, avisar) = (estado.clone(), lista.clone(), avisar.clone());
        accion("duplicar", Box::new(move || {
            let Some(k) = e.elegida.get().filter(|&k| k < e.pistas.borrow().len()) else { return };
            let copia = {
                let pistas = e.pistas.borrow();
                let o = &pistas[k];
                // Las regiones se comparten (el audio no se copia); los efectos no, porque cada
                // pista necesita los suyos.
                let mut c = nucleo::pista::Pista::nueva(format!("{} (copia)", o.nombre), o.color, o.tipo, o.clips.clone());
                c.params.gain.set(o.params.gain.get());
                c.params.pan.set(o.params.pan.get());
                c.original = o.original.clone().map(|mut ts| {
                    ts.fx.clear();
                    ts
                });
                c
            };
            e.paso(false);
            e.pistas.borrow_mut().insert(k + 1, copia);
            e.elegida.set(Some(k + 1));
            e.cambios.set(true);
            e.reconstruir();
            mostrar_pistas(&l, &e);
            avisar("Pista duplicada (sin sus efectos)");
        }));
    }
    {
        let (e, l, avisar) = (estado.clone(), lista.clone(), avisar.clone());
        accion("eliminar", Box::new(move || {
            let Some(k) = e.elegida.get().filter(|&k| k < e.pistas.borrow().len()) else { return };
            e.paso(false);
            let p = e.pistas.borrow_mut().remove(k);
            nucleo::cancion::quitar_referencias(&mut e.pistas.borrow_mut(), k);
            let n = e.pistas.borrow().len();
            e.elegida.set(if n == 0 { None } else { Some(k.min(n - 1)) });
            e.cambios.set(true);
            e.reconstruir();
            mostrar_pistas(&l, &e);
            avisar(&format!("Pista «{}» eliminada (no se guarda hasta Ctrl+S)", p.nombre));
        }));
    }
    {
        let (e, v, avisar) = (estado.clone(), ventana.clone(), avisar.clone());
        accion("nueva", Box::new(move || {
            let (e2, avisar) = (e.clone(), avisar.clone());
            pedir_nombre(&v, "Nueva canción", "Canción nueva", move |nombre| match nueva_cancion(&nombre) {
                Ok(dir) => e2.abrir(dir),
                Err(err) => avisar(&err),
            });
        }));
    }
    {
        let (e, v, avisar) = (estado.clone(), ventana.clone(), avisar.clone());
        accion("guardar-como", Box::new(move || {
            let Some(actual) = e.dir.borrow().clone() else {
                avisar("No hay una canción abierta");
                return;
            };
            let nombre_actual = actual.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let (e2, avisar) = (e.clone(), avisar.clone());
            pedir_nombre(&v, "Guardar como", &format!("{nombre_actual} (copia)"), move |nombre| {
                let destino = carpeta_libre(&nombre);
                // Se copia la carpeta entera (audio incluido) y se guarda ahí lo de ahora.
                if let Err(err) = copiar_carpeta(&actual, &destino) {
                    avisar(&format!("No se pudo copiar la canción: {err}"));
                    return;
                }
                *e2.dir.borrow_mut() = Some(destino);
                avisar(&match e2.guardar() { Ok(t) | Err(t) => t });
            });
        }));
    }
    {
        let (e, v, avisar) = (estado.clone(), ventana.clone(), avisar.clone());
        accion("importar", Box::new(move || {
            let filtro = gtk::FileFilter::new();
            filtro.set_name(Some("Audio"));
            for x in nucleo::importar::extensiones_dialogo() {
                filtro.add_suffix(&x);
            }
            let filtros = gio::ListStore::new::<gtk::FileFilter>();
            filtros.append(&filtro);
            let dialogo = gtk::FileDialog::builder().title("Importar audio (cada archivo, una pista nueva)").modal(true).filters(&filtros).build();
            let (e2, avisar) = (e.clone(), avisar.clone());
            dialogo.open_multiple(Some(&v), gio::Cancellable::NONE, move |r| {
                let Ok(lista) = r else { return };
                let archivos: Vec<PathBuf> = (0..lista.n_items()).filter_map(|i| lista.item(i).and_downcast::<gio::File>()?.path()).collect();
                if archivos.is_empty() {
                    return;
                }
                avisar(&match e2.importar(archivos) {
                    Ok(n) => format!("Importando {n} archivo(s)…"),
                    Err(t) => t,
                });
            });
        }));
    }
    for n in [ "exportar", "preferencias", "cortar", "copiar", "pegar", "borrar", "nueva-bus", "final", "grabar"] {
        accion(n, Box::new(|| {})).set_enabled(false);
    }
    {
        let app = app.clone();
        accion("salir", Box::new(move || app.quit()));
    }
    {
        let (e, avisar) = (estado.clone(), avisar.clone());
        accion("reproducir", Box::new(move || {
            if let Some(m) = &e.motor {
                let v = !m.motor.playing.load(Relaxed);
                m.motor.playing.store(v, Relaxed);
                avisar(if v { "Reproduciendo" } else { "En pausa" });
            }
        }));
    }
    {
        let e = estado.clone();
        accion("detener", Box::new(move || {
            if let Some(m) = &e.motor
                && !m.motor.playing.swap(false, Relaxed)
            {
                m.motor.pos.store(0, Relaxed);
            }
        }));
    }
    {
        let e = estado.clone();
        accion("inicio", Box::new(move || {
            if let Some(m) = &e.motor {
                m.motor.pos.store(0, Relaxed);
            }
        }));
    }
    {
        let e = estado.clone();
        interruptor_accion("loop", false, Box::new(move |v| {
            if let Some(m) = &e.motor {
                m.motor.looping.store(v, Relaxed);
            }
            e.looping.set(v);
            e.cambios.set(true);
        }));
    }
    interruptor_accion("seguir", true, Box::new(|_| {}));
    {
        let (e, avisar) = (estado.clone(), avisar.clone());
        interruptor_accion("metronomo", false, Box::new(move |v| {
            if let Some(m) = &e.motor {
                m.motor.metronome.store(v, Relaxed);
            }
            e.metronomo.set(v);
            e.cambios.set(true);
            avisar(if v { "Metrónomo encendido" } else { "Metrónomo apagado" });
        }));
    }
    interruptor_accion("iman", true, Box::new(|_| {}));
    {
        let r = rejilla.clone();
        eleccion("rejilla", "4", Box::new(move |v| r.set_label(&format!("1/{v}"))));
    }
    {
        let avisar = avisar.clone();
        eleccion("herramienta", "0", Box::new(move |v| avisar(["Puntero", "Cuchilla", "Goma", "Silenciar regiones", "Lápiz"][v.parse::<usize>().unwrap_or(0).min(4)])));
    }
    {
        let t = titulo_vista.clone();
        eleccion("vista", "0", Box::new(move |v| t.set_text(["Arreglo", "Mixer", "Master"][v.parse::<usize>().unwrap_or(0).min(2)])));
    }
    for (nombre, p, inicial) in [("inspector", inspector.clone(), false), ("panel", inferior.clone(), false), ("biblioteca", biblioteca.clone(), true)] {
        interruptor_accion(nombre, inicial, Box::new(move |v| p.set_visible(v)));
    }
    let zoom = Rc::new(Cell::new(40.0f32));
    for (nombre, factor) in [("acercar", 1.4f32), ("alejar", 1.0 / 1.4)] {
        let (z, avisar) = (zoom.clone(), avisar.clone());
        accion(nombre, Box::new(move || {
            z.set((z.get() * factor).clamp(4.0, 3000.0));
            avisar(&format!("Zoom: {:.0} px por segundo", z.get()));
        }));
    }
    for (nombre, d) in [("tempo-mas", 1.0f32), ("tempo-menos", -1.0)] {
        let e = estado.clone();
        accion(nombre, Box::new(move || {
            e.paso(true);
            e.poner_tempo(e.bpm.get() + d);
        }));
    }
    {
        let e = estado.clone();
        eleccion("metrica", "4/4", Box::new(move |v| {
            if let Some((n, d)) = v.split_once('/').and_then(|(n, d)| Some((n.parse().ok()?, d.parse().ok()?)))
                && (n, d) != e.metrica.get()
            {
                e.paso(false);
                e.poner_metrica(n, d);
            }
        }));
    }
    {
        let v = ventana.clone();
        accion("atajos", Box::new(move || {
            let texto = "Espacio — reproducir / pausa\nInicio — ir al inicio\nL — loop    F — seguir    K — metrónomo\nV C E U P — herramientas    N — imán\nCtrl + / Ctrl − — zoom\nCtrl ↑ / Ctrl ↓ — tempo\nI D B — paneles\nCtrl+T / Ctrl+Mayús+T — pista de audio / instrumento\nF2 — cambiar nombre · Ctrl+D — duplicar · Ctrl+Supr — eliminar\nCtrl+S — guardar · Ctrl+Z / Ctrl+Y — deshacer / rehacer\nCtrl+Q — salir";
            gtk::AlertDialog::builder().modal(true).message("Atajos de teclado").detail(texto).build().show(Some(&v));
        }));
    }
    {
        let v = ventana.clone();
        accion("acerca", Box::new(move || {
            gtk::AlertDialog::builder().modal(true).message(format!("QUANTUM {}", env!("CARGO_PKG_VERSION"))).detail("Estación de trabajo de audio digital. Interfaz en GTK 4 (en construcción).").build().show(Some(&v));
        }));
    }
    for (a, teclas) in [
        ("app.reproducir", &["space"][..]),
        ("app.inicio", &["Home"]),
        ("app.final", &["End"]),
        ("app.loop", &["l"]),
        ("app.seguir", &["f"]),
        ("app.metronomo", &["k"]),
        ("app.herramienta::0", &["v"]),
        ("app.herramienta::1", &["c"]),
        ("app.herramienta::2", &["e"]),
        ("app.herramienta::3", &["u"]),
        ("app.herramienta::4", &["p"]),
        ("app.iman", &["n"]),
        ("app.acercar", &["<Control>plus", "<Control>equal"]),
        ("app.alejar", &["<Control>minus"]),
        ("app.tempo-mas", &["<Control>Up"]),
        ("app.tempo-menos", &["<Control>Down"]),
        ("app.inspector", &["i"]),
        ("app.panel", &["d"]),
        ("app.biblioteca", &["b"]),
        ("app.grabar", &["<Control>r"]),
        ("app.abrir", &["<Control>o"]),
        ("app.guardar", &["<Control>s"]),
        ("app.deshacer", &["<Control>z"]),
        ("app.salir", &["<Control>q"]),
    ] {
        app.set_accels_for_action(a, teclas);
    }
    app.set_accels_for_action("app.rehacer", &["<Control><Shift>z", "<Control>y"]);
    for (a, t) in [("app.renombrar", "F2"), ("app.importar", "<Control><Shift>i"), ("app.nueva", "<Control>n"), ("app.guardar-como", "<Control><Shift>s"), ("app.nueva-audio", "<Control>t"), ("app.nueva-instrumento", "<Control><Shift>t"), ("app.duplicar", "<Control>d"), ("app.eliminar", "<Control>Delete")] {
        app.set_accels_for_action(a, &[t]);
    }

    // Tempo con la rueda; métrica con clic.
    {
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let e = estado.clone();
        rueda.connect_scroll(move |c, _, dy| {
            let paso = if c.current_event_state().contains(gdk::ModifierType::SHIFT_MASK) { 10.0 } else { 1.0 };
            e.paso(true);
            e.poner_tempo(e.bpm.get() - dy.signum() as f32 * paso);
            glib::Propagation::Stop
        });
        caja_bpm.add_controller(rueda);
    }
    {
        let m = gio::Menu::new();
        for t in ["2/4", "3/4", "4/4", "5/4", "6/8", "7/8"] {
            m.append(Some(t), Some(&format!("app.metrica::{t}")));
        }
        let pop = gtk::PopoverMenu::from_model(Some(&m));
        pop.set_parent(&caja_metrica);
        let clic = gtk::GestureClick::new();
        clic.connect_released(move |_, _, _, _| pop.popup());
        caja_metrica.add_controller(clic);
    }

    // ── Refresco en vivo (30 por segundo): solo se toca lo que cambió ──
    {
        let (e, tiempo, posicion, bpm, metrica, play) = (estado.clone(), tiempo.clone(), posicion.clone(), bpm.clone(), metrica.clone(), play.clone());
        let previo = Rc::new(Cell::new((u64::MAX, false, 0f32, (0u32, 0u32))));
        let (img_play, img_pausa) = (icono("reproducir"), icono("pausa"));
        let (lista, titulo_vista, detalle, estado_txt, app, ventana) = (lista.clone(), titulo_vista.clone(), detalle.clone(), estado_txt.clone(), app.clone(), ventana.clone());
        let titulo_previo = RefCell::new(String::new());
        glib::timeout_add_local(std::time::Duration::from_millis(33), move || {
            // Canción leída en otro hilo: al motor y a la vista.
            let llego = e.cargando.borrow().as_ref().and_then(|rx| rx.try_recv().ok());
            if let Some((dir, r)) = llego {
                *e.cargando.borrow_mut() = None;
                match r {
                    Ok(c) => {
                        e.poner_cancion(&c);
                        *e.dir.borrow_mut() = Some(dir.clone());
                        // QUANTUM_IMPORTAR=archivo: lo importa al abrir (pruebas).
                        if let Some(a) = std::env::var_os("QUANTUM_IMPORTAR") {
                            let _ = e.importar(vec![PathBuf::from(a)]);
                        }
                        // Los botones de loop y metrónomo, como quedó la canción.
                        for (n, v) in [("loop", e.looping.get()), ("metronomo", e.metronomo.get())] {
                            if let Some(a) = app.lookup_action(n).and_downcast::<gio::SimpleAction>() {
                                a.set_state(&v.to_variant());
                            }
                        }
                        *titulo_previo.borrow_mut() = c.titulo.clone();
                        if std::env::var_os("QUANTUM_CAPTURA").is_none() {
                            nucleo::proyecto::agregar_reciente(&dir);
                        }
                        titulo_vista.set_text(&c.titulo);
                        detalle.set_text(&format!("{} pistas · {:.0} BPM · {}/{} · Espacio para escuchar", c.pistas.len(), c.bpm, c.metrica.0, c.metrica.1));
                        let n_pistas = c.pistas.len();
                        *e.pistas.borrow_mut() = c.pistas;
                        e.elegida.set((n_pistas > 0).then_some(0));
                        mostrar_pistas(&lista, &e);
                        estado_txt.set_text(&if c.avisos.is_empty() { format!("«{}» abierta", c.titulo) } else { format!("«{}» abierta · {}", c.titulo, c.avisos.join(" · ")) });
                    }
                    Err(err) => estado_txt.set_text(&format!("No se pudo abrir {}: {err}", dir.display())),
                }
            }
            // Audio importado: una pista nueva por archivo.
            let importado = e.importando.borrow().as_ref().and_then(|rx| rx.try_recv().ok());
            if let Some(lista_imp) = importado {
                *e.importando.borrow_mut() = None;
                e.paso(false);
                let (mut hechas, mut errores) = (0, Vec::new());
                for (nombre, rel, r) in lista_imp {
                    match r {
                        Ok(frames) if !frames.is_empty() => {
                            let n = e.pistas.borrow().len();
                            let clip = engine::Clip::audio(engine::AudioBuf::new(rel, frames), 0);
                            let p = nucleo::pista::Pista::nueva(nombre, nucleo::pista::COLORES[n % nucleo::pista::COLORES.len()], nucleo::pista::TipoPista::Audio, vec![clip]);
                            e.pistas.borrow_mut().push(p);
                            e.elegida.set(Some(n));
                            hechas += 1;
                        }
                        Ok(_) => errores.push(format!("{nombre}: está vacío")),
                        Err(err) => errores.push(format!("{nombre}: {err}")),
                    }
                }
                e.reconstruir();
                mostrar_pistas(&lista, &e);
                estado_txt.set_text(&if errores.is_empty() { format!("{hechas} pista(s) importada(s) · Ctrl+S para guardar") } else { format!("{hechas} importada(s) · {}", errores.join(" · ")) });
            }
            // Título de la ventana: la canción y un punto si hay cambios sin guardar.
            let titulo = titulo_previo.borrow();
            let nuevo = if titulo.is_empty() { "QUANTUM".to_string() } else { format!("{}{} · QUANTUM", if e.cambios.get() { "• " } else { "" }, titulo) };
            if ventana.title().as_deref() != Some(nuevo.as_str()) {
                ventana.set_title(Some(&nuevo));
            }
            drop(titulo);
            let (pos, sonando, sr) = e.motor.as_ref().map_or((0, false, 48_000), |m| (m.motor.pos.load(Relaxed), m.motor.playing.load(Relaxed), m.motor.sample_rate));
            let ahora = (pos, sonando, e.bpm.get(), e.metrica.get());
            let antes = previo.replace(ahora);
            if ahora == antes {
                return glib::ControlFlow::Continue;
            }
            let s = pos as f64 / sr as f64;
            tiempo.set_text(&format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0));
            let (n, d) = e.metrica.get();
            let tiempos = s * e.bpm.get() as f64 / 60.0 * d as f64 / 4.0;
            posicion.set_text(&format!("{}.{}.{}", (tiempos / n as f64) as u64 + 1, (tiempos % n as f64) as u64 + 1, (tiempos.fract() * 4.0) as u64 + 1));
            if ahora.2 != antes.2 {
                bpm.set_text(&format!("{:.0}", ahora.2));
            }
            if ahora.3 != antes.3 {
                metrica.set_text(&format!("{n}/{d}"));
            }
            if sonando != antes.1 {
                if sonando { tiempo.add_css_class("sonando") } else { tiempo.remove_css_class("sonando") }
                play.set_child(Some(if sonando { &img_pausa } else { &img_play }));
            }
            glib::ControlFlow::Continue
        });
    }

    ventana.present();
    capturar_si_se_pide(app, &ventana);
}

/// Modo captura: con `QUANTUM_CAPTURA=archivo.png` dibuja la ventana a un PNG y termina (para revisar
/// el diseño sin mirar la pantalla; sin pantalla, con `GDK_BACKEND=broadway`).
fn capturar_si_se_pide(app: &Application, ventana: &ApplicationWindow) {
    let Ok(ruta) = std::env::var("QUANTUM_CAPTURA") else { return };
    let (app, ventana) = (app.clone(), ventana.clone());
    let espera = std::env::var("QUANTUM_CAPTURA_ESPERA").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
    glib::timeout_add_local_once(std::time::Duration::from_millis(espera), move || {
        let (w, h) = (ventana.width() as f64, ventana.height() as f64);
        let pintable = gtk::WidgetPaintable::new(Some(&ventana));
        let snapshot = gtk::Snapshot::new();
        pintable.snapshot(&snapshot, w, h);
        match (snapshot.to_node(), ventana.native().and_then(|n| n.renderer())) {
            (Some(nodo), Some(r)) => match r.render_texture(&nodo, None).save_to_png(&ruta) {
                Ok(()) => println!("Captura guardada en {ruta}"),
                Err(e) => eprintln!("No se pudo guardar la captura: {e}"),
            },
            _ => eprintln!("No se pudo dibujar la ventana para la captura"),
        }
        app.quit();
    });
}

fn main() -> glib::ExitCode {
    // La captura corre siempre aparte (si no, GTK le pasa el pedido a la ventana ya abierta).
    let flags = if std::env::var_os("QUANTUM_CAPTURA").is_some() { gio::ApplicationFlags::NON_UNIQUE } else { gio::ApplicationFlags::empty() };
    let app = Application::builder().application_id(ID).flags(flags).build();
    app.connect_activate(construir);
    app.run()
}
