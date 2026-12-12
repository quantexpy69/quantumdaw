//! La biblioteca (panel de la derecha), en cuatro pestañas:
//! - **QUANTUM:** todo lo propio de QUANTUM en un solo lugar: las herramientas (Sync, afinación,
//!   separar con IA), los efectos por categoría, el sintetizador y las librerías de instrumentos
//!   (las instaladas se usan con doble clic o arrastrándolas a una pista; las otras se descargan).
//! - **Archivos:** carpetas y archivos de audio con accesos (la canción, Música, Inicio, Proyectos).
//!   Un clic en un audio lo escucha (preescucha); doble clic lo importa en la pista elegida, en el
//!   cursor; también se puede arrastrar al arreglo.
//! - **Instrumentos:** el sintetizador y los plugins de instrumento; doble clic crea una pista con
//!   ese instrumento.
//! - **Efectos:** los de QUANTUM por categoría y los plugins; doble clic lo agrega a la pista elegida
//!   (o al Master si no hay pista elegida).
//!
//! El buscador de arriba filtra la pestaña que se ve.
use crate::App;
use crate::efectos_ui::Cadena;
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Label, Orientation, gdk, gio, glib};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
};

pub struct Biblioteca {
    pub raiz: Caja,
    buscar: gtk::SearchEntry,
    pila: gtk::Stack,
    archivos: gtk::ListBox,
    instrumentos: gtk::ListBox,
    efectos: gtk::ListBox,
    quantum: gtk::ListBox,
    /// Librerías descargándose (índice en el catálogo).
    descargas: RefCell<Vec<(usize, Arc<std::sync::Mutex<nucleo::librerias::Descarga>>)>>,
    ruta: Label,
    carpeta: RefCell<PathBuf>,
    /// Cuántos plugins había la última vez que se llenaron instrumentos y efectos.
    plugins: std::cell::Cell<usize>,
    /// Cuántos plugins se encontraron (o qué se está buscando).
    estado_plugins: Label,
    /// Reproductor de abajo: el audio que se escucha (nombre y muestras), su onda y su nombre.
    onda: RefCell<Option<(String, Arc<Vec<[f32; 2]>>)>>,
    area_onda: gtk::DrawingArea,
    nombre_onda: Label,
    e: Rc<App>,
}

fn es_audio(p: &Path) -> bool {
    p.extension().and_then(|x| x.to_str()).is_some_and(|x| nucleo::importar::EXTENSIONES.contains(&x.to_lowercase().as_str()))
}

fn fila(icono: &str, texto: &str, detalle: &str) -> gtk::ListBoxRow {
    let caja = Caja::new(Orientation::Horizontal, 6);
    caja.set_margin_start(6);
    caja.set_margin_end(6);
    caja.set_margin_top(2);
    caja.set_margin_bottom(2);
    let img = gtk::Image::from_icon_name(icono);
    img.set_pixel_size(14);
    img.add_css_class("dim-label");
    caja.append(&img);
    let l = Label::new(Some(texto));
    l.set_xalign(0.0);
    l.set_hexpand(true);
    l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    // Los nombres largos no ensanchan el panel: se acortan con «…».
    l.set_max_width_chars(18);
    caja.append(&l);
    if !detalle.is_empty() {
        let d = Label::new(Some(detalle));
        d.add_css_class("info");
        caja.append(&d);
    }
    let f = gtk::ListBoxRow::new();
    f.set_child(Some(&caja));
    f.set_tooltip_text(Some(texto));
    f
}

fn lista() -> (gtk::ScrolledWindow, gtk::ListBox) {
    let l = gtk::ListBox::new();
    l.add_css_class("biblioteca-lista");
    l.set_activate_on_single_click(false);
    let s = gtk::ScrolledWindow::new();
    s.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    s.set_vexpand(true);
    s.set_child(Some(&l));
    (s, l)
}

impl Biblioteca {
    pub fn nueva(e: &Rc<App>) -> Rc<Self> {
        let raiz = Caja::new(Orientation::Vertical, 4);
        raiz.set_vexpand(true);
        let buscar = gtk::SearchEntry::new();
        buscar.set_placeholder_text(Some("Buscar…"));
        buscar.set_width_chars(8);
        buscar.set_margin_start(8);
        buscar.set_margin_end(8);
        raiz.append(&buscar);
        let pila = gtk::Stack::new();
        pila.set_vexpand(true);
        // Pestañas propias (las de GTK son homogéneas y ensanchan el panel).
        let pestanas = Caja::new(Orientation::Horizontal, 2);
        pestanas.add_css_class("pestanas");
        pestanas.add_css_class("pestanas-chicas");
        pestanas.set_halign(Align::Center);
        let mut primera: Option<gtk::ToggleButton> = None;
        for (nombre, texto, ayuda) in [("quantum", "QUANTUM", "Herramientas, efectos, instrumentos y librerías propios de QUANTUM"), ("archivos", "Archivos", "Carpetas y audio: clic escucha, doble clic importa, o arrastra al arreglo"), ("instrumentos", "Instrumentos", "Doble clic: pista nueva con ese instrumento"), ("efectos", "Efectos", "Doble clic: agregar a la pista elegida (o al Master)")] {
            let t = gtk::ToggleButton::with_label(texto);
            t.set_tooltip_text(Some(ayuda));
            t.set_group(primera.as_ref());
            if primera.is_none() {
                t.set_active(true);
                primera = Some(t.clone());
            }
            let p = pila.clone();
            t.connect_toggled(move |t| {
                if t.is_active() {
                    p.set_visible_child_name(nombre);
                }
            });
            pestanas.append(&t);
        }
        raiz.append(&pestanas);
        // Plugins encontrados y volver a buscar (también se buscan solos al instalar alguno).
        let fila_plugins = Caja::new(Orientation::Horizontal, 4);
        fila_plugins.set_margin_start(10);
        fila_plugins.set_margin_end(6);
        let estado_plugins = Label::new(None);
        estado_plugins.add_css_class("info");
        estado_plugins.set_xalign(0.0);
        estado_plugins.set_hexpand(true);
        estado_plugins.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let rebuscar = gtk::Button::from_icon_name("view-refresh-symbolic");
        rebuscar.add_css_class("flat");
        rebuscar.set_tooltip_text(Some("Volver a buscar plugins VST3, VST2 y LV2 (se buscan solos al instalar uno)"));
        rebuscar.connect_clicked(|_| nucleo::plugins::rebuscar(nucleo::plugins::carpetas(&nucleo::proyecto::Ajustes::cargar())));
        let en_linea = gtk::Button::from_icon_name("folder-download-symbolic");
        en_linea.add_css_class("flat");
        en_linea.set_tooltip_text(Some("Buscar e instalar plugins libres en línea"));
        en_linea.connect_clicked(|b| {
            crate::en_linea::abrir(b.root().and_downcast::<gtk::Window>().as_ref());
        });
        fila_plugins.append(&estado_plugins);
        fila_plugins.append(&en_linea);
        fila_plugins.append(&rebuscar);
        raiz.append(&fila_plugins);
        raiz.append(&pila);
        // Reproductor: el archivo que se escucha, con su onda (clic: ir ahí), reproducir y detener.
        let reproductor = Caja::new(Orientation::Vertical, 4);
        reproductor.add_css_class("biblio-reproductor");
        let fila_rep = Caja::new(Orientation::Horizontal, 4);
        let b_play = gtk::Button::from_icon_name("media-playback-start-symbolic");
        b_play.add_css_class("biblio-transporte");
        b_play.set_tooltip_text(Some("Reproducir"));
        let b_stop = gtk::Button::from_icon_name("media-playback-stop-symbolic");
        b_stop.add_css_class("biblio-transporte");
        b_stop.set_tooltip_text(Some("Detener"));
        let nombre_onda = Label::new(Some("Clic en un audio para escucharlo"));
        nombre_onda.add_css_class("info");
        nombre_onda.set_xalign(0.0);
        nombre_onda.set_hexpand(true);
        nombre_onda.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        fila_rep.append(&b_play);
        fila_rep.append(&b_stop);
        fila_rep.append(&nombre_onda);
        let area_onda = gtk::DrawingArea::new();
        area_onda.set_content_height(56);
        area_onda.set_hexpand(true);
        reproductor.append(&fila_rep);
        reproductor.append(&area_onda);
        raiz.append(&reproductor);

        // Archivos: accesos, subir, la carpeta actual y su contenido.
        let pag_archivos = Caja::new(Orientation::Vertical, 4);
        let accesos = Caja::new(Orientation::Horizontal, 2);
        accesos.set_margin_start(8);
        accesos.set_margin_end(8);
        accesos.add_css_class("biblio-accesos");
        accesos.set_halign(Align::Center);
        let ruta = Label::new(None);
        ruta.add_css_class("info");
        ruta.set_xalign(0.0);
        ruta.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        ruta.set_max_width_chars(20);
        ruta.set_margin_start(10);
        ruta.set_margin_end(8);
        let (desp_arch, archivos) = lista();
        pag_archivos.append(&accesos);
        pag_archivos.append(&ruta);
        pag_archivos.append(&desp_arch);
        pila.add_titled(&pag_archivos, Some("archivos"), "Archivos");
        let (desp_inst, instrumentos) = lista();
        pila.add_titled(&desp_inst, Some("instrumentos"), "Instrumentos");
        let (desp_fx, efectos) = lista();
        pila.add_titled(&desp_fx, Some("efectos"), "Efectos");
        let (desp_q, quantum) = lista();
        pila.add_titled(&desp_q, Some("quantum"), "QUANTUM");
        pila.set_visible_child_name("quantum");

        let inicio = glib::user_special_dir(glib::UserDirectory::Music).filter(|p| p.is_dir()).unwrap_or_else(glib::home_dir);
        let b = Rc::new(Self { raiz, buscar, pila, archivos, instrumentos, efectos, quantum, descargas: RefCell::new(vec![]), ruta, carpeta: RefCell::new(inicio), plugins: std::cell::Cell::new(usize::MAX), estado_plugins, onda: RefCell::new(None), area_onda, nombre_onda, e: e.clone() });
        // Reproductor: botones, dibujo, clic para ir a un punto y redibujo mientras suena.
        {
            let w = Rc::downgrade(&b);
            b_play.connect_clicked(move |_| {
                if let Some(b) = w.upgrade() {
                    b.reproducir(None);
                }
            });
            let w = Rc::downgrade(&b);
            b_stop.connect_clicked(move |_| {
                if let Some(b) = w.upgrade() {
                    b.parar();
                    if let Some(m) = &b.e.motor {
                        m.motor.preview_pos.store(0, Relaxed);
                    }
                    b.area_onda.queue_draw();
                }
            });
            let w = Rc::downgrade(&b);
            b.area_onda.set_draw_func(move |_, cr, ancho, alto| {
                if let Some(b) = w.upgrade() {
                    b.dibujar_onda(cr, ancho as f64, alto as f64);
                }
            });
            let clic = gtk::GestureClick::new();
            let w = Rc::downgrade(&b);
            clic.connect_pressed(move |_, _, x, _| {
                if let Some(b) = w.upgrade() {
                    let ancho = b.area_onda.width().max(1) as f64;
                    b.reproducir(Some((x / ancho).clamp(0.0, 1.0)));
                }
            });
            b.area_onda.add_controller(clic);
            // La onda se redibuja cuadro a cuadro solo mientras suena (ver `reproducir`).
        }

        // Accesos rápidos: subir, la canción, Música, Inicio y Proyectos.
        let acceso = |icono: &str, ayuda: &str| {
            let boton = gtk::Button::from_icon_name(icono);
            boton.set_tooltip_text(Some(ayuda));
            boton.add_css_class("flat");
            accesos.append(&boton);
            boton
        };
        let w = Rc::downgrade(&b);
        acceso("go-up-symbolic", "Subir una carpeta").connect_clicked(move |_| {
            if let Some(b) = w.upgrade() {
                let padre = b.carpeta.borrow().parent().map(Path::to_path_buf);
                if let Some(p) = padre {
                    b.ir(p);
                }
            }
        });
        let w = Rc::downgrade(&b);
        acceso("audio-x-generic-symbolic", "Audio de la canción abierta").connect_clicked(move |_| {
            if let Some(b) = w.upgrade() {
                let d = b.e.dir.borrow().clone();
                match d {
                    Some(d) => b.ir(if d.join(project::AUDIO_DIR).is_dir() { d.join(project::AUDIO_DIR) } else { d }),
                    None => *b.e.aviso.borrow_mut() = Some("No hay una canción abierta".into()),
                }
            }
        });
        for (icono, ayuda, dir) in [
            ("folder-music-symbolic", "Música", glib::user_special_dir(glib::UserDirectory::Music)),
            ("user-home-symbolic", "Carpeta personal", Some(glib::home_dir())),
            ("folder-documents-symbolic", "Proyectos de QUANTUM", Some(nucleo::proyecto::Ajustes::cargar().carpeta_proyectos())),
        ] {
            let w = Rc::downgrade(&b);
            acceso(icono, ayuda).connect_clicked(move |_| {
                if let (Some(b), Some(d)) = (w.upgrade(), dir.clone()) {
                    b.ir(d);
                }
            });
        }
        let parar = acceso("media-playback-stop-symbolic", "Detener la preescucha");
        let w = Rc::downgrade(&b);
        parar.connect_clicked(move |_| {
            if let Some(b) = w.upgrade() {
                b.parar();
            }
        });

        // Archivos: un clic escucha; doble clic entra a la carpeta o importa el audio.
        let w = Rc::downgrade(&b);
        b.archivos.connect_row_selected(move |_, f| {
            if let (Some(b), Some(f)) = (w.upgrade(), f) {
                let p = PathBuf::from(f.widget_name().as_str());
                if es_audio(&p) {
                    b.escuchar(p);
                }
            }
        });
        let w = Rc::downgrade(&b);
        b.archivos.connect_row_activated(move |_, f| {
            let Some(b) = w.upgrade() else { return };
            let p = PathBuf::from(f.widget_name().as_str());
            if p.is_dir() {
                b.ir(p);
            } else {
                b.importar(p);
            }
        });
        let w = Rc::downgrade(&b);
        b.instrumentos.connect_row_activated(move |_, f| {
            if let Some(b) = w.upgrade() {
                b.instrumento(f.index() as usize);
            }
        });
        let w = Rc::downgrade(&b);
        b.efectos.connect_row_activated(move |_, f| {
            if let Some(b) = w.upgrade() {
                b.activar(f.widget_name().as_str());
            }
        });
        let w = Rc::downgrade(&b);
        b.quantum.connect_row_activated(move |_, f| {
            if let Some(b) = w.upgrade() {
                b.activar(f.widget_name().as_str());
            }
        });
        // El buscador filtra las listas por el texto de cada fila.
        for l in [&b.archivos, &b.instrumentos, &b.efectos, &b.quantum] {
            let s = b.buscar.clone();
            l.set_filter_func(move |f| {
                let t = s.text().to_lowercase();
                t.is_empty() || f.tooltip_text().is_some_and(|x| x.to_lowercase().contains(t.as_str()))
            });
        }
        let w = Rc::downgrade(&b);
        b.buscar.connect_search_changed(move |_| {
            if let Some(b) = w.upgrade() {
                b.archivos.invalidate_filter();
                b.instrumentos.invalidate_filter();
                b.efectos.invalidate_filter();
                b.quantum.invalidate_filter();
            }
        });
        // Los plugins se encuentran después de arrancar: se vuelven a listar al mirar la pestaña.
        let w = Rc::downgrade(&b);
        b.pila.connect_visible_child_name_notify(move |_| {
            if let Some(b) = w.upgrade() {
                b.llenar_catalogo();
            }
        });
        let carpeta = b.carpeta.borrow().clone();
        b.ir(carpeta);
        b.llenar_catalogo();
        // Cada segundo: si terminó una búsqueda de plugins, se suman a las listas. Este reloj guarda
        // la biblioteca (vive lo que la ventana): sin él se liberaba y sus señales no hacían nada.
        let fuerte = b.clone();
        glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
            fuerte.llenar_catalogo();
            glib::ControlFlow::Continue
        });
        b
    }

    /// Muestra el contenido de una carpeta: subcarpetas y archivos de audio (los ocultos no).
    fn ir(&self, dir: PathBuf) {
        let Ok(leer) = std::fs::read_dir(&dir) else {
            *self.e.aviso.borrow_mut() = Some(format!("No se puede abrir {}", dir.display()));
            return;
        };
        let mut v: Vec<(bool, String, PathBuf)> = leer
            .filter_map(|x| x.ok())
            .map(|x| x.path())
            .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
            .filter(|p| p.is_dir() || es_audio(p))
            .map(|p| (!p.is_dir(), p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), p))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.to_lowercase().cmp(&b.1.to_lowercase())));
        while let Some(f) = self.archivos.first_child() {
            self.archivos.remove(&f);
        }
        for (archivo, nombre, p) in v {
            let detalle = if archivo { p.metadata().map(|m| tamano(m.len())).unwrap_or_default() } else { String::new() };
            let f = fila(if archivo { "audio-x-generic-symbolic" } else { "folder-symbolic" }, &nombre, &detalle);
            f.set_widget_name(&p.to_string_lossy());
            if archivo {
                // Arrastrar el archivo al arreglo (como desde el escritorio).
                let fuente = gtk::DragSource::new();
                fuente.set_actions(gdk::DragAction::COPY);
                let lista = gdk::FileList::from_array(&[gio::File::for_path(&p)]);
                fuente.set_content(Some(&gdk::ContentProvider::for_value(&lista.to_value())));
                f.add_controller(fuente);
            }
            self.archivos.append(&f);
        }
        self.ruta.set_text(&dir.to_string_lossy());
        self.ruta.set_tooltip_text(Some(&dir.to_string_lossy()));
        *self.carpeta.borrow_mut() = dir;
    }

    /// Preescucha: decodifica en otro hilo y suena por la salida (no pasa por las pistas).
    fn escuchar(self: &Rc<Self>, p: PathBuf) {
        let Some(m) = self.e.motor.as_ref().map(|m| m.motor.clone()) else { return };
        let w = Rc::downgrade(self);
        let nombre = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let sr = m.sample_rate;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(engine::decode(&p, sr));
        });
        glib::timeout_add_local(std::time::Duration::from_millis(40), move || match rx.try_recv() {
            Ok(Ok(audio)) => {
                let audio = Arc::new(audio);
                m.preview_loop.store(false, Relaxed);
                m.preview_pos.store(0, Relaxed);
                m.preview.store(Some(audio.clone()));
                if let Some(b) = w.upgrade() {
                    b.nombre_onda.set_text(&nombre);
                    *b.onda.borrow_mut() = Some((nombre.clone(), audio));
                    b.area_onda.queue_draw();
                }
                glib::ControlFlow::Break
            }
            Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        });
    }

    /// Escuchar un archivo (desde fuera de la biblioteca).
    pub fn escuchar_ruta(self: &Rc<Self>, p: PathBuf) {
        self.escuchar(p);
    }

    /// Reproduce lo que está en el reproductor, desde `desde` (0..1) o desde el principio.
    fn reproducir(&self, desde: Option<f64>) {
        let (Some(m), Some((_, audio))) = (self.e.motor.as_ref(), self.onda.borrow().clone()) else { return };
        let pos = desde.map_or(0, |t| (t * audio.len() as f64) as u64);
        m.motor.preview_loop.store(false, Relaxed);
        m.motor.preview_pos.store(pos, Relaxed);
        m.motor.preview.store(Some(audio));
        self.area_onda.queue_draw();
        // Mientras suena, el cursor de la onda avanza cuadro a cuadro; cuando termina, se duerme
        // (antes pedía cuadros todo el tiempo, aunque no sonara nada).
        let motor = m.motor.clone();
        self.area_onda.add_tick_callback(move |a, _| {
            a.queue_draw();
            if motor.preview.load().is_some() { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
        });
    }

    /// La onda del audio del reproductor: lo ya escuchado en azul, el resto en gris, y el cursor.
    fn dibujar_onda(&self, cr: &gtk::cairo::Context, ancho: f64, alto: f64) {
        cr.set_source_rgb(0.090, 0.090, 0.090);
        let _ = cr.paint();
        let Some((_, audio)) = self.onda.borrow().clone() else {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
            cr.rectangle(0.0, alto / 2.0, ancho, 1.0);
            let _ = cr.fill();
            return;
        };
        let n = audio.len().max(1);
        let sonando = self.e.motor.as_ref().is_some_and(|m| m.motor.preview.load().is_some());
        let pos = self.e.motor.as_ref().map_or(0, |m| m.motor.preview_pos.load(Relaxed) as usize);
        let x_cursor = if sonando { pos as f64 / n as f64 * ancho } else { -1.0 };
        let medio = alto / 2.0;
        for px in 0..(ancho as usize) {
            let (i0, i1) = (px * n / ancho as usize, ((px + 1) * n / ancho as usize).min(n));
            let salto = ((i1 - i0) / 48).max(1);
            let mut pico = 0f32;
            let mut i = i0;
            while i < i1 {
                pico = pico.max(audio[i][0].abs().max(audio[i][1].abs()));
                i += salto;
            }
            if (px as f64) < x_cursor {
                cr.set_source_rgb(0.42, 0.65, 1.0);
            } else {
                cr.set_source_rgba(0.74, 0.74, 0.74, 0.55);
            }
            let h = (pico as f64 * (medio - 3.0)).max(0.5);
            cr.rectangle(px as f64, medio - h, 1.0, h * 2.0);
            let _ = cr.fill();
        }
        if x_cursor >= 0.0 {
            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.rectangle(x_cursor, 0.0, 1.5, alto);
            let _ = cr.fill();
        }
    }

    fn parar(&self) {
        if let Some(m) = &self.e.motor {
            m.motor.preview.store(None);
        }
    }

    /// Importa el audio en la pista de audio elegida (o en una nueva), en el cursor.
    fn importar(&self, p: PathBuf) {
        self.parar();
        let e = &self.e;
        let destino = e.elegida.get().filter(|&k| e.pistas.borrow().get(k).is_some_and(|t| t.tipo == nucleo::pista::TipoPista::Audio));
        let cursor = e.motor.as_ref().map_or(0.0, |m| m.motor.pos.load(Relaxed) as f64 / m.motor.sample_rate as f64);
        let t = match e.importar(vec![p], destino, cursor) {
            Ok(_) => "Importando el audio…".to_string(),
            Err(t) => t,
        };
        *e.aviso.borrow_mut() = Some(t);
    }

    /// Llena instrumentos y efectos (de nuevo si aparecieron plugins) y la línea de plugins.
    fn llenar_catalogo(&self) {
        self.estado_plugins.set_text(&match nucleo::plugins::encontrados() {
            _ if !nucleo::plugins::paso().is_empty() => nucleo::plugins::paso().to_string(),
            Some((a, b, c)) => format!("Plugins: {a} VST3 · {b} VST2 · {c} LV2"),
            None => "Buscando plugins…".into(),
        });
        // Descargas de librerías que terminaron: se avisa y se vuelve a llenar.
        let mut termino = false;
        self.descargas.borrow_mut().retain(|(k, d)| {
            let Some(r) = d.lock().ok().and_then(|d| d.terminada.clone()) else { return true };
            let nombre = nucleo::librerias::CATALOGO[*k].nombre;
            avisar(&self.e, match r {
                Ok(()) => format!("Librería «{nombre}» instalada: doble clic o arrástrala a una pista"),
                Err(t) => format!("No se pudo instalar «{nombre}»: {t}"),
            });
            termino = true;
            false
        });
        if termino {
            self.plugins.set(usize::MAX);
        }
        let todos = nucleo::efectos::Efecto::todos();
        if todos.len() == self.plugins.get() {
            return;
        }
        self.plugins.set(todos.len());
        for l in [&self.instrumentos, &self.efectos, &self.quantum] {
            while let Some(f) = l.first_child() {
                l.remove(&f);
            }
        }
        let synth = fila("audio-card-symbolic", "Sintetizador QUANTUM", "interno");
        arrastrable(&synth, "instrumento:0");
        self.instrumentos.append(&synth);
        for (n, ef) in todos.iter().filter(|ef| ef.es_instrumento()).enumerate() {
            let f = fila("audio-card-symbolic", &ef.nombre(), &formato(ef));
            arrastrable(&f, &format!("instrumento:{}", n + 1));
            self.instrumentos.append(&f);
        }
        // Efectos: primero las herramientas de QUANTUM, sus efectos por categoría y los plugins.
        let herramientas = |l: &gtk::ListBox| {
            for (id, nombre, ayuda, detalle) in nucleo::efectos::HERRAMIENTAS {
                let f = fila("emblem-system-symbolic", nombre.trim_start_matches("QUANTUM "), detalle.split(" · ").next().unwrap_or(""));
                f.add_css_class("fila-quantum");
                f.set_widget_name(&format!("herramienta:{id}"));
                f.set_tooltip_text(Some(&format!("{nombre} — {ayuda}")));
                arrastrable(&f, &format!("herramienta:{id}"));
                l.append(&f);
            }
        };
        let efectos_quantum = |l: &gtk::ListBox, prefijo: &str| {
            let mut categoria = String::new();
            for (i, ef) in todos.iter().enumerate() {
                if !matches!(ef, nucleo::efectos::Efecto::Interno(_)) {
                    continue;
                }
                let cat = ef.detalle();
                if cat != categoria {
                    l.append(&encabezado(&format!("{prefijo}{cat}")));
                    categoria = cat;
                }
                let f = fila("applications-multimedia-symbolic", &ef.nombre(), "");
                f.set_widget_name(&format!("efecto:{i}"));
                f.set_tooltip_text(Some(&format!("{} — {} · Arrástralo a una pista o al mixer", ef.nombre(), ef.descripcion())));
                arrastrable(&f, &format!("efecto:{i}"));
                l.append(&f);
            }
        };
        self.efectos.append(&encabezado("QUANTUM · HERRAMIENTAS"));
        herramientas(&self.efectos);
        efectos_quantum(&self.efectos, "QUANTUM · ");
        let mut con_plugins = false;
        for (i, ef) in todos.iter().enumerate() {
            if matches!(ef, nucleo::efectos::Efecto::Interno(_) | nucleo::efectos::Efecto::Herramienta(_)) || ef.es_instrumento() {
                continue;
            }
            if !con_plugins {
                self.efectos.append(&encabezado("PLUGINS (VST3 · VST2 · LV2)"));
                con_plugins = true;
            }
            let f = fila("application-x-addon-symbolic", &ef.nombre(), &formato(ef));
            f.set_widget_name(&format!("efecto:{i}"));
            f.set_tooltip_text(Some(&format!("{} — {} · Arrástralo a una pista o al mixer", ef.nombre(), ef.descripcion())));
            arrastrable(&f, &format!("efecto:{i}"));
            self.efectos.append(&f);
        }
        // QUANTUM: herramientas, efectos, instrumentos y librerías.
        let q = &self.quantum;
        q.append(&encabezado("HERRAMIENTAS"));
        herramientas(q);
        efectos_quantum(q, "EFECTOS · ");
        q.append(&encabezado("INSTRUMENTOS"));
        let synth = fila("audio-card-symbolic", "Sintetizador QUANTUM", "interno");
        synth.set_widget_name("instrumento:0");
        synth.set_tooltip_text(Some("Sintetizador QUANTUM — doble clic: pista nueva con él, o arrástralo a una pista de instrumento"));
        arrastrable(&synth, "instrumento:0");
        q.append(&synth);
        let mut categoria = "";
        let bajando: Vec<usize> = self.descargas.borrow().iter().map(|d| d.0).collect();
        for (k, p) in nucleo::librerias::CATALOGO.iter().enumerate() {
            if p.categoria != categoria {
                q.append(&encabezado(&format!("LIBRERÍAS · {}", p.categoria)));
                categoria = p.categoria;
            }
            let instalada = nucleo::librerias::instalada(p.id);
            let detalle = if instalada {
                "✓".to_string()
            } else if bajando.contains(&k) {
                "bajando…".to_string()
            } else {
                nucleo::librerias::tamano(p.bytes)
            };
            let f = fila(if instalada { "folder-music-symbolic" } else { "folder-download-symbolic" }, p.nombre, &detalle);
            f.set_widget_name(&format!("libreria:{k}"));
            let credito = if p.credito.is_empty() { String::new() } else { format!(" · {}", p.credito) };
            f.set_tooltip_text(Some(&format!(
                "{} — {} ({}, {}{credito}) · {}",
                p.nombre,
                p.descripcion,
                p.autor,
                p.licencia,
                if instalada { "doble clic: pista nueva con esta librería, o arrástrala a una pista de instrumento" } else { "doble clic: descargarla e instalarla" }
            )));
            if instalada {
                arrastrable(&f, &format!("libreria:{k}"));
            }
            q.append(&f);
        }
    }

    /// Doble clic en una fila de efectos o de QUANTUM.
    fn activar(&self, dato: &str) {
        match dato.split_once(':') {
            Some(("efecto", n)) => self.efecto(n.parse().unwrap_or(usize::MAX)),
            Some(("instrumento", n)) => self.instrumento(n.parse().unwrap_or(0)),
            Some(("herramienta", id)) => abrir_herramienta(&self.e, id, None),
            Some(("libreria", n)) => {
                let Ok(k) = n.parse::<usize>() else { return };
                let Some(p) = nucleo::librerias::CATALOGO.get(k) else { return };
                if nucleo::librerias::instalada(p.id) {
                    usar_libreria(&self.e, k, None);
                } else if !self.descargas.borrow().iter().any(|d| d.0 == k) {
                    self.descargas.borrow_mut().push((k, nucleo::librerias::instalar(p)));
                    avisar(&self.e, format!("Descargando «{}» ({})…", p.nombre, nucleo::librerias::tamano(p.bytes)));
                    self.plugins.set(usize::MAX);
                    self.llenar_catalogo();
                }
            }
            _ => {}
        }
    }

    /// Doble clic en un instrumento: pista nueva con él.
    fn instrumento(&self, i: usize) {
        soltar(&self.e, &format!("instrumento:{i}"), None);
    }

    /// Doble clic en un efecto: a la pista elegida (o al Master).
    fn efecto(&self, i: usize) {
        let k = self.e.elegida.get().filter(|&k| k < self.e.pistas.borrow().len());
        if k.is_some() {
            soltar(&self.e, &format!("efecto:{i}"), k);
        } else {
            soltar_master(&self.e, &format!("efecto:{i}"));
        }
    }
}

/// Encabezado de una sección de la lista (no se elige).
fn encabezado(t: &str) -> gtk::ListBoxRow {
    let l = Label::new(Some(&t.to_uppercase()));
    l.add_css_class("leyenda");
    l.set_xalign(0.0);
    l.set_margin_start(8);
    l.set_margin_top(6);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let f = gtk::ListBoxRow::new();
    f.set_child(Some(&l));
    f.set_selectable(false);
    f.set_activatable(false);
    f.set_tooltip_text(Some(t));
    f
}

/// Abre una herramienta de QUANTUM; `k`: la pista sobre la que se soltó (elige su primera región
/// de audio si la región elegida no es de ella).
pub fn abrir_herramienta(e: &Rc<App>, id: &str, k: Option<usize>) {
    if let Some(k) = k.filter(|&k| k < e.pistas.borrow().len()) {
        e.elegida.set(Some(k));
        if e.region.get().is_none_or(|(p, _)| p != k)
            && let Some(j) = e.pistas.borrow()[k].clips.iter().position(|c| c.buf().is_some())
        {
            e.region.set(Some((k, j)));
        }
    }
    let accion = match id {
        "sync" => "app.sync",
        "afinacion" => "app.abrir-afinacion",
        "separar" => "app.separar",
        _ => return,
    };
    let v = e.ventana.borrow().clone();
    if let Some(v) = v {
        let a = accion.to_string();
        glib::idle_add_local_once(move || {
            let _ = v.activate_action(&a, None);
        });
    }
}

/// Usa la librería `n` del catálogo: en la pista de instrumento `destino` o en una pista nueva. El
/// instrumento se carga en otro hilo.
pub fn usar_libreria(e: &Rc<App>, n: usize, destino: Option<usize>) -> bool {
    let Some(p) = nucleo::librerias::CATALOGO.get(n) else { return false };
    let Some(sfz) = nucleo::librerias::sfz(p.id) else {
        avisar(e, format!("La librería «{}» no está instalada: doble clic en ella para descargarla", p.nombre));
        return false;
    };
    let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
    e.paso(false);
    let es_inst = destino.is_some_and(|k| e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento));
    let k = match destino.filter(|_| es_inst) {
        Some(k) => k,
        None => {
            e.agregar_pistas("instrumento", 1);
            let k = e.pistas.borrow().len() - 1;
            if let Some(t) = e.pistas.borrow_mut().get_mut(k) {
                t.nombre = p.nombre.to_string();
            }
            k
        }
    };
    e.elegida.set(Some(k));
    cambio(e);
    avisar(e, format!("Cargando la librería «{}»…", p.nombre));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(engine::Sampler::load(&sfz, sr).map_err(|err| err.to_string()));
    });
    let (e, id, nombre) = (e.clone(), p.id, p.nombre);
    glib::timeout_add_local(std::time::Duration::from_millis(100), move || match rx.try_recv() {
        Ok(Ok(s)) => {
            crate::inspector::poner(&e, k, None, Some(Arc::new(s)), format!("libreria:{id}"));
            if let Some(t) = e.pistas.borrow_mut().get_mut(k) {
                t.libreria = Some(id.to_string());
            }
            avisar(&e, format!("Librería «{nombre}» en la pista"));
            glib::ControlFlow::Break
        }
        Ok(Err(t)) => {
            avisar(&e, format!("No se pudo cargar «{nombre}»: {t}"));
            glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(_) => glib::ControlFlow::Break,
    });
    true
}

/// La fila se puede arrastrar (lleva «efecto:N» o «instrumento:N»).
fn arrastrable(f: &gtk::ListBoxRow, dato: &str) {
    let fuente = gtk::DragSource::new();
    fuente.set_actions(gdk::DragAction::COPY);
    fuente.set_content(Some(&gdk::ContentProvider::for_value(&dato.to_value())));
    f.add_controller(fuente);
}

fn avisar(e: &App, t: String) {
    *e.aviso.borrow_mut() = Some(t);
}

/// Abre el efecto o instrumento y llama a `listo` con el resultado. Los plugins de Windows (por
/// yabridge) se abren en otro hilo: arrancar Wine tarda varios segundos y la ventana se quedaba
/// congelada («no responde»). Los demás se abren aquí mismo, porque varios plugins de Linux (los
/// hechos con JUCE, por ejemplo) tienen que crearse en el hilo de la interfaz.
pub fn crear_plugin(e: &Rc<App>, ef: nucleo::efectos::Efecto, sr: u32, listo: impl FnOnce(&Rc<App>, Result<engine::Fx, String>) + 'static) {
    if !ef.puenteado() {
        let r = ef.crear(sr);
        listo(e, r);
        return;
    }
    avisar(e, format!("Abriendo «{}»…", ef.nombre()));
    let e = e.clone();
    glib::spawn_future_local(async move {
        let r = gio::spawn_blocking(move || ef.crear(sr)).await.unwrap_or_else(|_| Err("el plugin se cerró al abrirse".into()));
        listo(&e, r);
    });
}

fn cambio(e: &App) {
    e.cambios.set(true);
    let f = e.al_cambiar.borrow().clone();
    if let Some(f) = f {
        f();
    }
}

/// Suelta algo de la biblioteca sobre la pista `k`:
/// - «efecto:N» lo agrega al final de su cadena.
/// - «instrumento:N» se lo pone si es de instrumento; si no (o sin pista), crea una pista nueva con él.
pub fn soltar(e: &Rc<App>, dato: &str, k: Option<usize>) -> bool {
    let Some((tipo, n)) = dato.split_once(':') else { return false };
    if tipo == "herramienta" {
        abrir_herramienta(e, n, k);
        return true;
    }
    if tipo == "libreria" {
        return n.parse().is_ok_and(|n| usar_libreria(e, n, k));
    }
    let Ok(n) = n.parse::<usize>() else { return false };
    let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
    match tipo {
        "efecto" => {
            let Some(k) = k.filter(|&k| k < e.pistas.borrow().len()) else { return soltar_master(e, dato) };
            let Some(ef) = nucleo::efectos::Efecto::todos().into_iter().nth(n) else { return false };
            let titulo = ef.nombre();
            crear_plugin(e, ef, sr, move |e, r| {
                let Ok(nuevo) = r else {
                    avisar(e, format!("No se pudo abrir «{titulo}»"));
                    return;
                };
                if k >= e.pistas.borrow().len() {
                    return;
                }
                e.paso(false);
                crate::efectos_ui::cambiar(e, Cadena::Pista(k), |fx| fx.push(Arc::new(nuevo)));
                e.elegida.set(Some(k));
                cambio(e);
                let nombre = e.pistas.borrow()[k].nombre.clone();
                avisar(e, format!("«{titulo}» agregado a «{nombre}»"));
            });
            true
        }
        "instrumento" => {
            let es_inst = k.is_some_and(|k| e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento));
            let k = match k.filter(|_| es_inst) {
                Some(k) => k,
                None => {
                    e.agregar_pistas("instrumento", 1);
                    e.pistas.borrow().len() - 1
                }
            };
            if n == 0 {
                e.paso(false);
                crate::inspector::poner(e, k, None, None, String::new());
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.synth.get_or_insert_with(|| Arc::new(engine::Synth::default()));
                }
                e.reconstruir();
                cambio(e);
                avisar(e, "Sintetizador QUANTUM en la pista".into());
                return true;
            }
            let Some(ef) = nucleo::efectos::Efecto::todos().into_iter().filter(|ef| ef.es_instrumento()).nth(n - 1) else { return false };
            let titulo = ef.nombre();
            crear_plugin(e, ef, sr, move |e, r| match r {
                Ok(f) => {
                    let clave = f.clave();
                    e.paso(false);
                    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                        p.nombre = titulo.clone();
                    }
                    let f = Arc::new(f);
                    crate::inspector::poner(e, k, Some(f.clone()), None, clave);
                    avisar(e, format!("«{titulo}» en la pista"));
                    crate::inspector::abrir_si_tiene_ventana(e, &f);
                }
                Err(t) => avisar(e, format!("No se pudo abrir el instrumento: {t}")),
            });
            true
        }
        _ => false,
    }
}

/// Suelta un efecto sobre el Master.
pub fn soltar_master(e: &Rc<App>, dato: &str) -> bool {
    if let Some(id) = dato.strip_prefix("herramienta:") {
        abrir_herramienta(e, id, None);
        return true;
    }
    let Some(n) = dato.strip_prefix("efecto:").and_then(|n| n.parse::<usize>().ok()) else { return false };
    let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
    let Some(ef) = nucleo::efectos::Efecto::todos().into_iter().nth(n) else { return false };
    let titulo = ef.nombre();
    crear_plugin(e, ef, sr, move |e, r| {
        let Ok(nuevo) = r else {
            avisar(e, format!("No se pudo abrir «{titulo}»"));
            return;
        };
        e.paso(false);
        crate::efectos_ui::cambiar(e, Cadena::Master, |fx| fx.push(Arc::new(nuevo)));
        cambio(e);
        avisar(e, format!("«{titulo}» agregado al Master"));
    });
    true
}

fn formato(ef: &nucleo::efectos::Efecto) -> String {
    match ef {
        nucleo::efectos::Efecto::Vst3(_) => "VST3".into(),
        nucleo::efectos::Efecto::Vst2(_) => "VST2".into(),
        nucleo::efectos::Efecto::Lv2(_) => "LV2".into(),
        _ => String::new(),
    }
}

fn tamano(b: u64) -> String {
    if b >= 1 << 20 { format!("{:.1} MB", b as f64 / (1u64 << 20) as f64) } else { format!("{} kB", b / 1024) }
}
