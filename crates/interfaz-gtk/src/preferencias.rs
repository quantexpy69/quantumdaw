//! Preferencias: autoguardado, carpeta de proyectos, carpetas de plugins (y volver a buscar),
//! Dim Solo y procesamiento en varios núcleos. El audio y el MIDI están en Inicio → Audio / MIDI.
//! Todo se guarda al momento en los ajustes compartidos.
use crate::App;
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Button, Label, Orientation};
use nucleo::proyecto::Ajustes;
use std::{path::PathBuf, rc::Rc, sync::atomic::Ordering::Relaxed};

/// Cambia un ajuste y lo guarda.
fn cambiar(f: impl FnOnce(&mut Ajustes)) {
    let mut a = Ajustes::cargar();
    f(&mut a);
    a.guardar();
}

fn elegir_carpeta(padre: Option<gtk::Window>, titulo: &str, listo: impl Fn(PathBuf) + 'static) {
    let d = gtk::FileDialog::builder().title(titulo).build();
    let padre = padre.map(|v| crate::ventana_a_la_vista(&v));
    d.select_folder(padre.as_ref(), gtk::gio::Cancellable::NONE, move |r| {
        if let Some(p) = r.ok().and_then(|f| f.path()) {
            listo(p);
        }
    });
}

pub fn abrir(e: &Rc<App>, padre: &gtk::ApplicationWindow) {
    let a = Ajustes::cargar();
    use crate::dialogo;
    let (v, cuerpo, pie) = dialogo::ventana(Some(padre), "Preferencias", 560);
    let g = dialogo::seccion(&cuerpo, "Canciones");
    let auto = gtk::DropDown::from_strings(&["Apagado", "Cada 1 minuto", "Cada 2 minutos", "Cada 5 minutos", "Cada 10 minutos", "Cada 15 minutos"]);
    let minutos = [0u32, 1, 2, 5, 10, 15];
    auto.set_selected(minutos.iter().position(|&m| m == a.autoguardado.unwrap_or(5)).unwrap_or(3) as u32);
    auto.connect_selected_notify(move |d| {
        let m = minutos[d.selected() as usize % minutos.len()];
        cambiar(|a| a.autoguardado = Some(m));
    });
    dialogo::fila(&g, "Autoguardado", &auto);
    let carpeta = Button::with_label(&a.carpeta_proyectos().display().to_string());
    carpeta.set_tooltip_text(Some("Dónde se crean las canciones y los proyectos nuevos"));
    carpeta.connect_clicked(|b| {
        let b2 = b.clone();
        elegir_carpeta(b.root().and_downcast(), "Carpeta de proyectos", move |p| {
            b2.set_label(&p.display().to_string());
            cambiar(|a| a.carpeta_proyectos = Some(p));
        });
    });
    dialogo::fila(&g, "Carpeta de proyectos", &carpeta);

    let g = dialogo::seccion(&cuerpo, "Plugins");
    let lista = Caja::new(Orientation::Vertical, 2);
    let mostrar = {
        fn llenar(lista: &Caja) {
            while let Some(h) = lista.first_child() {
                lista.remove(&h);
            }
            let dirs = Ajustes::cargar().carpetas_plugins;
            if dirs.is_empty() {
                let l = Label::new(Some("Solo las carpetas estándar del sistema."));
                l.add_css_class("info");
                l.set_halign(Align::Start);
                lista.append(&l);
            }
            for (i, d) in dirs.iter().enumerate() {
                let f = Caja::new(Orientation::Horizontal, 6);
                let l = Label::new(Some(&d.display().to_string()));
                l.add_css_class("info");
                l.set_hexpand(true);
                l.set_xalign(0.0);
                l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
                let q = Button::with_label("Quitar");
                q.add_css_class("chico");
                let lista2 = lista.clone();
                q.connect_clicked(move |_| {
                    cambiar(|a| {
                        if i < a.carpetas_plugins.len() {
                            a.carpetas_plugins.remove(i);
                        }
                    });
                    llenar(&lista2);
                });
                f.append(&l);
                f.append(&q);
                lista.append(&f);
            }
        }
        llenar
    };
    mostrar(&lista);
    dialogo::fila(&g, "Carpetas extra", &lista);
    let botones = Caja::new(Orientation::Horizontal, 6);
    let agregar = Button::with_label("Agregar carpeta…");
    {
        let lista = lista.clone();
        agregar.connect_clicked(move |b| {
            let lista = lista.clone();
            elegir_carpeta(b.root().and_downcast(), "Carpeta de plugins", move |p| {
                cambiar(|a| {
                    if !a.carpetas_plugins.contains(&p) {
                        a.carpetas_plugins.push(p);
                    }
                });
                mostrar(&lista);
            });
        });
    }
    let buscar = Button::with_label("Volver a buscar plugins");
    let estado = Label::new(None);
    estado.add_css_class("info");
    buscar.connect_clicked({
        let estado = estado.clone();
        move |_| {
            engine::vst3::recargar();
            engine::vst2::recargar();
            engine::lv2::recargar();
            nucleo::plugins::buscar(nucleo::plugins::carpetas(&Ajustes::cargar()));
            estado.set_text("Buscando… (los plugins aparecen en Agregar efecto al terminar)");
        }
    });
    botones.append(&agregar);
    botones.append(&buscar);
    dialogo::fila(&g, "", &botones);
    estado.set_xalign(0.0);
    dialogo::fila(&g, "", &estado);
    if let Some((a3, a2, l)) = nucleo::plugins::encontrados() {
        let t = Label::new(Some(&format!("{a3} VST3 · {a2} VST2 · {l} LV2")));
        t.set_xalign(0.0);
        dialogo::fila(&g, "Encontrados", &t);
    }

    let g = dialogo::seccion(&cuerpo, "Mezcla y rendimiento");
    let dim = gtk::Switch::new();
    dim.set_halign(Align::Start);
    dim.set_active(a.dim_solo.unwrap_or(false));
    dim.set_tooltip_text(Some("Con una pista en solo, las demás bajan en vez de callarse"));
    let dim_db = gtk::SpinButton::with_range(-60.0, 0.0, 1.0);
    dim_db.set_value(a.dim_db.unwrap_or(-20.0) as f64);
    if let Some(m) = e.motor.as_ref().map(|m| m.motor.clone()) {
        let m2 = m.clone();
        dim.connect_state_set(move |_, v| {
            m.dim_solo.store(v, Relaxed);
            cambiar(|a| a.dim_solo = Some(v));
            gtk::glib::Propagation::Proceed
        });
        dim_db.connect_value_changed(move |s| {
            m2.dim_db.set(s.value() as f32);
            cambiar(|a| a.dim_db = Some(s.value() as f32));
        });
    }
    dialogo::fila(&g, "Dim Solo", &dim);
    dialogo::fila(&g, "Nivel del Dim (dB)", &dim_db);
    let multi = gtk::Switch::new();
    multi.set_halign(Align::Start);
    multi.set_active(a.multinucleo.unwrap_or(true));
    let motor = e.motor.as_ref().map(|m| m.motor.clone());
    multi.connect_state_set(move |_, v| {
        if let Some(m) = &motor {
            m.multinucleo.store(v, Relaxed);
        }
        cambiar(|a| a.multinucleo = Some(v));
        gtk::glib::Propagation::Proceed
    });
    dialogo::fila(&g, "Varios núcleos", &multi);
    dialogo::nota(&g, "Reparte el audio entre los núcleos del procesador.");

    let g = dialogo::seccion(&cuerpo, "Audio y MIDI");
    dialogo::nota(&g, "El dispositivo de audio, la frecuencia, el búfer y los teclados MIDI están en Inicio → Audio y MIDI.");
    let b = dialogo::botones(&pie, &["Cerrar"]);
    {
        let v = v.clone();
        b[0].connect_clicked(move |_| v.close());
    }
    v.present();
}
