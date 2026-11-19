//! Exportar la canción: la mezcla en un archivo o una pista por archivo (stems), de toda la canción
//! o del loop, en WAV, FLAC, MP3 u OGG. La mezcla se hace en otro hilo, con avance y cancelar.
use crate::App;
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Button, Label, Orientation, glib};
use std::{
    path::PathBuf,
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
};

fn fila(t: &str, w: &impl IsA<gtk::Widget>) -> Caja {
    let f = Caja::new(Orientation::Horizontal, 8);
    let l = Label::new(Some(t));
    l.add_css_class("info");
    l.set_width_chars(10);
    l.set_xalign(0.0);
    f.append(&l);
    w.set_hexpand(true);
    f.append(w);
    f
}

/// Abre la ventana de exportar sobre `padre`.
pub fn abrir(e: &Rc<App>, padre: &gtk::ApplicationWindow) {
    let Some(motor) = e.motor.as_ref().map(|m| m.motor.clone()) else { return };
    let sr = motor.sample_rate;
    let v = gtk::Window::builder().title("Exportar").transient_for(padre).modal(true).resizable(false).default_width(420).build();
    let caja = Caja::new(Orientation::Vertical, 8);
    caja.set_margin_top(14);
    caja.set_margin_bottom(14);
    caja.set_margin_start(16);
    caja.set_margin_end(16);
    let titulo = Label::new(Some("EXPORTAR AUDIO"));
    titulo.add_css_class("leyenda");
    titulo.set_halign(Align::Start);
    caja.append(&titulo);

    let formatos: Vec<&str> = project::Format::ALL.iter().map(|f| f.label()).collect();
    let formato = gtk::DropDown::from_strings(&formatos);
    formato.set_selected(1);
    caja.append(&fila("Formato", &formato));
    let que = gtk::DropDown::from_strings(&["Mezcla (un archivo)", "Pistas por separado (stems)"]);
    caja.append(&fila("Qué", &que));
    let hay_loop = motor.loop_end.load(Relaxed) > motor.loop_start.load(Relaxed);
    let rango = gtk::DropDown::from_strings(&["Toda la canción", "Solo el loop"]);
    rango.set_sensitive(hay_loop);
    caja.append(&fila("Rango", &rango));
    let cola = gtk::SpinButton::with_range(0.0, 10.0, 0.5);
    cola.set_value(1.0);
    cola.set_tooltip_text(Some("Segundos extra al final para que terminen las reverbs y los delays"));
    caja.append(&fila("Cola (s)", &cola));

    let avance = gtk::ProgressBar::new();
    avance.set_visible(false);
    caja.append(&avance);
    let estado = Label::new(None);
    estado.add_css_class("info");
    estado.set_wrap(true);
    estado.set_xalign(0.0);
    caja.append(&estado);

    let botones = Caja::new(Orientation::Horizontal, 8);
    botones.set_halign(Align::End);
    let cancelar = Button::with_label("Cerrar");
    let exportar = Button::with_label("Exportar…");
    exportar.add_css_class("primario");
    botones.append(&cancelar);
    botones.append(&exportar);
    caja.append(&botones);
    v.set_child(Some(&caja));

    let trabajando = Rc::new(std::cell::Cell::new(false));
    {
        let (v, motor, trabajando) = (v.clone(), motor.clone(), trabajando.clone());
        cancelar.connect_clicked(move |_| {
            if trabajando.get() {
                motor.cancelar.store(true, Relaxed);
            } else {
                v.close();
            }
        });
    }
    let e = e.clone();
    exportar.connect_clicked(move |b| {
        let f = project::Format::ALL[formato.selected() as usize % project::Format::ALL.len()];
        let stems = que.selected() == 1;
        // Desde y hasta (frames): toda la canción (hasta la última región) o el loop.
        let (desde, hasta) = if rango.selected() == 1 && hay_loop {
            (motor.loop_start.load(Relaxed), motor.loop_end.load(Relaxed))
        } else {
            (0, e.pistas.borrow().iter().flat_map(|p| &p.clips).map(|c| c.end()).max().unwrap_or(0))
        };
        if hasta <= desde {
            estado.set_text("La canción está vacía: no hay nada que exportar.");
            return;
        }
        let hasta = hasta + (cola.value() * sr as f64) as u64;
        let pistas: Vec<(String, Arc<engine::Params>)> = e.pistas.borrow().iter().filter(|p| !p.bus).map(|p| (p.nombre.clone(), p.params.clone())).collect();
        let titulo = e.dir.borrow().as_ref().and_then(|d| d.file_name()).map_or("Mezcla".into(), |n| n.to_string_lossy().to_string());
        let d = gtk::FileDialog::builder().title(if stems { "Carpeta para las pistas" } else { "Guardar la mezcla" }).initial_name(format!("{titulo}.{}", f.ext())).build();
        if let Some(dir) = e.dir.borrow().as_ref() {
            d.set_initial_folder(Some(&gtk::gio::File::for_path(dir)));
        }
        let ventana = b.root().and_downcast::<gtk::Window>();
        let (motor, avance, estado, trabajando, exportar_b, cancelar_b) = (motor.clone(), avance.clone(), estado.clone(), trabajando.clone(), b.clone(), cancelar.clone());
        let empezar = move |destino: PathBuf| {
            let (tx, rx) = mpsc::channel::<Result<String, String>>();
            motor.playing.store(false, Relaxed);
            motor.cancelar.store(false, Relaxed);
            trabajando.set(true);
            exportar_b.set_sensitive(false);
            cancelar_b.set_label("Cancelar");
            avance.set_visible(true);
            estado.set_text("Exportando…");
            let m = motor.clone();
            let pistas = pistas.clone();
            let total = if stems { pistas.len().max(1) } else { 1 };
            let hecho = Arc::new(std::sync::atomic::AtomicU32::new(0));
            let hecho_hilo = hecho.clone();
            std::thread::spawn(move || {
                let guardar = |ruta: &std::path::Path, muestras: &[f32]| -> Result<f32, String> {
                    project::export(ruta, f, sr, muestras).map_err(|e| format!("{e:#}"))?;
                    Ok(muestras.iter().fold(0f32, |x, v| x.max(v.abs())))
                };
                let r = if stems {
                    let _ = std::fs::create_dir_all(&destino);
                    let mut pico = 0f32;
                    let mut res = Ok(());
                    for (i, (nombre, p)) in pistas.iter().enumerate() {
                        hecho_hilo.store(i as u32, Relaxed);
                        let muestras = m.bounce_stem(desde, hasta, std::slice::from_ref(p), false);
                        if m.cancelar.load(Relaxed) {
                            break;
                        }
                        let ruta = destino.join(format!("{:02} {}.{}", i + 1, nombre.replace(['/', '\\'], "_"), f.ext()));
                        match guardar(&ruta, &muestras) {
                            Ok(x) => pico = pico.max(x),
                            Err(e) => {
                                res = Err(e);
                                break;
                            }
                        }
                    }
                    res.map(|_| (format!("{} pistas en {}", pistas.len(), destino.display()), pico))
                } else {
                    let muestras = m.bounce(desde, hasta, None);
                    let ruta = if destino.extension().is_none() { destino.with_extension(f.ext()) } else { destino };
                    guardar(&ruta, &muestras).map(|x| (ruta.display().to_string(), x))
                };
                let r = r.map(|(t, pico)| {
                    if m.cancelar.load(Relaxed) {
                        "Exportación cancelada".to_string()
                    } else if pico > 1.0 {
                        format!("Listo: {t} · ¡atención! satura (pico {:+.1} dBFS): baja el master o usa el Limitador", 20.0 * pico.log10())
                    } else {
                        format!("Listo: {t}")
                    }
                });
                let _ = tx.send(r);
            });
            let (motor, avance, estado, trabajando, exportar_b, cancelar_b) = (motor.clone(), avance.clone(), estado.clone(), trabajando.clone(), exportar_b.clone(), cancelar_b.clone());
            glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
                let parte = motor.progreso.load(Relaxed) as f64 / 1000.0;
                avance.set_fraction(((hecho.load(Relaxed) as f64 + parte) / total as f64).clamp(0.0, 1.0));
                match rx.try_recv() {
                    Ok(r) => {
                        estado.set_text(&r.unwrap_or_else(|e| format!("No se pudo exportar: {e}")));
                        trabajando.set(false);
                        exportar_b.set_sensitive(true);
                        cancelar_b.set_label("Cerrar");
                        avance.set_fraction(1.0);
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(_) => glib::ControlFlow::Break,
                }
            });
        };
        if stems {
            d.select_folder(ventana.as_ref(), gtk::gio::Cancellable::NONE, move |r| {
                if let Some(p) = r.ok().and_then(|f| f.path()) {
                    empezar(p);
                }
            });
        } else {
            d.save(ventana.as_ref(), gtk::gio::Cancellable::NONE, move |r| {
                if let Some(p) = r.ok().and_then(|f| f.path()) {
                    empezar(p);
                }
            });
        }
    });
    v.present();
}
