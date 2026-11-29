//! Exportar la canción: la mezcla en un archivo o una pista por archivo (stems), de toda la canción
//! o del loop, en WAV, FLAC, MP3 u OGG. La mezcla se hace en otro hilo, con avance y cancelar.
use crate::App;
use gtk::prelude::*;
use gtk::{Label, glib};
use std::{
    path::PathBuf,
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
};

/// Abre la ventana de exportar sobre `padre`: secciones Archivo, Rango y Detalles, y abajo
/// Cerrar y Exportar.
pub fn abrir(e: &Rc<App>, padre: &gtk::ApplicationWindow) {
    use crate::dialogo;
    let Some(motor) = e.motor.as_ref().map(|m| m.motor.clone()) else { return };
    let sr = motor.sample_rate;
    let (v, cuerpo, pie) = dialogo::ventana(Some(padre), "Exportar", 460);

    let g = dialogo::seccion(&cuerpo, "Archivo");
    let titulo_c = e.dir.borrow().as_ref().and_then(|d| d.file_name()).map_or("Mezcla".into(), |n| n.to_string_lossy().to_string());
    let nombre = gtk::Entry::new();
    nombre.set_text(&titulo_c);
    dialogo::fila(&g, "Nombre", &nombre);
    let formatos: Vec<&str> = project::Format::ALL.iter().map(|f| f.label()).collect();
    let formato = gtk::DropDown::from_strings(&formatos);
    formato.set_selected(1);
    dialogo::fila(&g, "Formato", &formato);
    let que = gtk::DropDown::from_strings(&["Mezcla (un archivo)", "Pistas por separado (stems)"]);
    dialogo::fila(&g, "Qué exportar", &que);

    let g = dialogo::seccion(&cuerpo, "Rango");
    let hay_loop = motor.loop_end.load(Relaxed) > motor.loop_start.load(Relaxed);
    let rango = gtk::DropDown::from_strings(&["Toda la canción", "Solo el loop"]);
    rango.set_sensitive(hay_loop);
    dialogo::fila(&g, "Desde / hasta", &rango);
    let cola = gtk::SpinButton::with_range(0.0, 10.0, 0.5);
    cola.set_value(1.0);
    cola.set_tooltip_text(Some("Segundos extra al final para que terminen las reverbs y los delays"));
    dialogo::fila(&g, "Cola (segundos)", &cola);

    let g = dialogo::seccion(&cuerpo, "Detalles");
    let frecuencia = Label::new(Some(&format!("{:.1} kHz (la del proyecto)", sr as f64 / 1000.0)));
    frecuencia.set_xalign(0.0);
    dialogo::fila(&g, "Frecuencia", &frecuencia);
    let duracion = Label::new(None);
    duracion.set_xalign(0.0);
    dialogo::fila(&g, "Duración", &duracion);
    let destino_t = Label::new(Some(&e.dir.borrow().as_ref().map_or("Se elige al exportar".into(), |d| format!("{} (se puede cambiar)", d.display()))));
    destino_t.set_xalign(0.0);
    destino_t.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    dialogo::fila(&g, "Carpeta", &destino_t);
    // La duración cambia con el rango y la cola.
    let calcular = {
        let (e, motor, rango, cola, duracion) = (e.clone(), motor.clone(), rango.clone(), cola.clone(), duracion.clone());
        move || {
            let (a, b) = if rango.selected() == 1 && hay_loop {
                (motor.loop_start.load(Relaxed), motor.loop_end.load(Relaxed))
            } else {
                (0, e.pistas.borrow().iter().flat_map(|p| &p.clips).map(|c| c.end()).max().unwrap_or(0))
            };
            let s = b.saturating_sub(a) as f64 / sr as f64 + cola.value();
            duracion.set_text(&format!("{}:{:04.1}", (s / 60.0) as u64, s % 60.0));
        }
    };
    calcular();
    {
        let c = calcular.clone();
        rango.connect_selected_notify(move |_| c());
        let c = calcular.clone();
        cola.connect_value_changed(move |_| c());
    }

    let avance = gtk::ProgressBar::new();
    avance.set_visible(false);
    dialogo::ancha(&g, &avance);
    let estado = dialogo::nota(&g, "");

    let b = dialogo::botones(&pie, &["Cerrar", "Exportar…"]);
    let (cancelar, exportar) = (b[0].clone(), b[1].clone());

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
        let titulo = Some(nombre.text().trim().to_string()).filter(|t| !t.is_empty()).unwrap_or(titulo_c.clone());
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
