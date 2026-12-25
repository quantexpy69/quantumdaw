//! Ventana «Plugins en línea»: el catálogo de plugins libres de `nucleo::descargas`. Con conexión
//! muestra la última versión de cada uno y los instala con un clic (después se vuelven a buscar y
//! aparecen en la biblioteca). Sin conexión lo avisa y no busca nada.
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Label, Orientation, glib};
use nucleo::descargas::{self, CATALOGO, Version};
use std::{cell::RefCell, rc::Rc, sync::mpsc};

/// Lo que llega del hilo que consulta GitHub.
enum Llega {
    SinConexion,
    Version(usize, Result<Version, String>),
}

struct Fila {
    fila: gtk::ListBoxRow,
    detalle: Label,
    estado: Label,
    boton: gtk::Button,
    version: RefCell<Option<Version>>,
}

pub fn abrir(padre: Option<&gtk::Window>) -> gtk::Window {
    let v = gtk::Window::builder().title("Plugins en línea").default_width(680).default_height(580).build();
    v.set_transient_for(padre);
    let raiz = Caja::new(Orientation::Vertical, 8);
    raiz.set_margin_top(12);
    raiz.set_margin_bottom(12);
    raiz.set_margin_start(14);
    raiz.set_margin_end(14);
    let titulo = Label::new(Some("Plugins libres para instalar"));
    titulo.add_css_class("grande");
    titulo.set_xalign(0.0);
    raiz.append(&titulo);
    let aviso = Label::new(Some("Revisando la conexión…"));
    aviso.add_css_class("info");
    aviso.set_xalign(0.0);
    aviso.set_wrap(true);
    raiz.append(&aviso);
    let buscar = gtk::SearchEntry::new();
    buscar.set_placeholder_text(Some("Buscar un plugin (reverb, sinte, delay…)"));
    raiz.append(&buscar);
    let lista = gtk::ListBox::new();
    lista.add_css_class("biblioteca-lista");
    lista.set_selection_mode(gtk::SelectionMode::None);
    let desplazar = gtk::ScrolledWindow::new();
    desplazar.set_vexpand(true);
    desplazar.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    desplazar.set_child(Some(&lista));
    raiz.append(&desplazar);
    let nada = Label::new(Some("No hay plugins con ese nombre en el catálogo en línea."));
    nada.add_css_class("info");
    nada.set_visible(false);
    raiz.append(&nada);
    let pie = Label::new(Some("Se instalan en tu carpeta personal (~/.vst3 o ~/.lv2), sin pedir permisos de administrador. Son plugins de código abierto de sus autores."));
    pie.add_css_class("info");
    pie.set_wrap(true);
    pie.set_xalign(0.0);
    raiz.append(&pie);
    v.set_child(Some(&raiz));

    let instalados: Vec<String> = nucleo::efectos::Efecto::todos().iter().map(|e| e.nombre()).collect();
    let filas: Rc<Vec<Fila>> = Rc::new(
        CATALOGO
            .iter()
            .map(|f| {
                let caja = Caja::new(Orientation::Horizontal, 10);
                caja.set_margin_top(6);
                caja.set_margin_bottom(6);
                caja.set_margin_start(6);
                caja.set_margin_end(6);
                let textos = Caja::new(Orientation::Vertical, 2);
                textos.set_hexpand(true);
                let nombre = Label::new(None);
                nombre.set_markup(&format!("<b>{}</b>  <span size='small' alpha='70%'>{}</span>", glib::markup_escape_text(f.nombre), if f.instrumento { "Instrumento" } else { "Efecto" }));
                nombre.set_xalign(0.0);
                let desc = Label::new(Some(f.descripcion));
                desc.set_xalign(0.0);
                desc.set_wrap(true);
                desc.add_css_class("info");
                let detalle = Label::new(Some(&format!("Buscando la versión… · {}", f.licencia)));
                detalle.set_xalign(0.0);
                detalle.add_css_class("info");
                textos.append(&nombre);
                textos.append(&desc);
                textos.append(&detalle);
                let estado = Label::new(None);
                estado.add_css_class("info");
                estado.set_valign(Align::Center);
                let ya = descargas::instalado(f, &instalados);
                let boton = gtk::Button::with_label(if ya { "Instalado" } else { "Instalar" });
                boton.set_valign(Align::Center);
                boton.set_sensitive(false);
                if !ya {
                    boton.add_css_class("suggested-action");
                }
                caja.append(&textos);
                caja.append(&estado);
                caja.append(&boton);
                let fila = gtk::ListBoxRow::new();
                fila.set_child(Some(&caja));
                fila.set_widget_name(&format!("{} {}", f.nombre, f.descripcion).to_lowercase());
                lista.append(&fila);
                Fila { fila, detalle, estado, boton, version: RefCell::new(None) }
            })
            .collect(),
    );

    // Buscar: filtra; si no queda ninguno, lo dice (y no se busca en otro lado).
    {
        let (filas, nada) = (filas.clone(), nada.clone());
        buscar.connect_search_changed(move |s| {
            let t = s.text().to_lowercase();
            let mut alguna = false;
            for f in filas.iter() {
                let ve = t.is_empty() || t.split_whitespace().all(|p| f.fila.widget_name().contains(p));
                f.fila.set_visible(ve);
                alguna |= ve;
            }
            nada.set_visible(!alguna);
        });
    }

    // Instalar: descarga en otro hilo; al terminar se vuelven a buscar los plugins.
    for (i, f) in filas.iter().enumerate() {
        let filas2 = filas.clone();
        f.boton.connect_clicked(move |b| {
            let Some(ver) = filas2[i].version.borrow().clone() else { return };
            b.set_sensitive(false);
            b.set_label("Instalando…");
            let (tx, rx) = mpsc::channel::<Result<String, String>>();
            std::thread::spawn(move || {
                let tx2 = tx.clone();
                let r = descargas::instalar(&ver, move |p| {
                    let _ = tx2.send(Ok(p.to_string()));
                });
                let _ = tx.send(match r {
                    Ok(b) => Err(format!("✓ {} plugin{} instalado{}", b.len(), if b.len() == 1 { "" } else { "s" }, if b.len() == 1 { "" } else { "s" })),
                    Err(e) => Err(format!("No se pudo: {e}")),
                });
            });
            let filas3 = filas2.clone();
            glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                let f = &filas3[i];
                loop {
                    match rx.try_recv() {
                        Ok(Ok(paso)) => f.estado.set_text(&paso),
                        // El último mensaje (bien o mal) llega como Err.
                        Ok(Err(fin)) => {
                            let bien = fin.starts_with('✓');
                            f.estado.set_text(&if bien { format!("{fin} · ya aparece en la biblioteca") } else { fin });
                            f.boton.set_label(if bien { "Instalado" } else { "Reintentar" });
                            f.boton.set_sensitive(!bien);
                            if bien {
                                f.boton.remove_css_class("suggested-action");
                                nucleo::plugins::rebuscar(nucleo::plugins::carpetas(&nucleo::proyecto::Ajustes::cargar()));
                            }
                            return glib::ControlFlow::Break;
                        }
                        Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                        Err(mpsc::TryRecvError::Disconnected) => return glib::ControlFlow::Break,
                    }
                }
            });
        });
    }

    // Conexión y versiones, en otro hilo. Sin conexión no se consulta nada más.
    let (tx, rx) = mpsc::channel::<Llega>();
    std::thread::spawn(move || {
        if !descargas::hay_conexion() {
            let _ = tx.send(Llega::SinConexion);
            return;
        }
        for (i, f) in CATALOGO.iter().enumerate() {
            if tx.send(Llega::Version(i, descargas::ultima(f))).is_err() {
                return;
            }
        }
    });
    let (filas2, aviso2, buscar2) = (filas.clone(), aviso.clone(), buscar.clone());
    let primero = std::cell::Cell::new(true);
    glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
        loop {
            match rx.try_recv() {
                Ok(Llega::SinConexion) => {
                    aviso2.set_text("Sin conexión a internet: el buscador en línea funciona cuando la computadora está conectada. Mientras tanto puedes instalar plugins a mano; QUANTUM los reconoce solo.");
                    buscar2.set_sensitive(false);
                    for f in filas2.iter() {
                        f.fila.set_visible(false);
                    }
                    return glib::ControlFlow::Break;
                }
                Ok(Llega::Version(i, r)) => {
                    if primero.replace(false) {
                        aviso2.set_text("Conectado. Elige un plugin e instálalo con un clic.");
                    }
                    let f = &filas2[i];
                    match r {
                        Ok(ver) => {
                            f.detalle.set_text(&format!("Versión {} · {} MB · {}", ver.etiqueta, (ver.tamano / 1_048_576).max(1), CATALOGO[i].licencia));
                            if f.boton.label().as_deref() == Some("Instalar") {
                                f.boton.set_sensitive(true);
                            }
                            *f.version.borrow_mut() = Some(ver);
                        }
                        Err(e) => f.detalle.set_text(&format!("No disponible: {e}")),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => return glib::ControlFlow::Break,
            }
        }
    });
    v.present();
    v
}
