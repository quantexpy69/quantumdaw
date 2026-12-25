//! Presets de pista en la interfaz: guardar la configuración de la pista elegida y la ventana para
//! crear una pista nueva desde un preset o aplicarlo a la elegida.
use crate::{App, dialogo};
use gtk::prelude::*;
use gtk::Label;
use std::rc::Rc;

fn sr(e: &App) -> u32 {
    e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate)
}

/// Pide un nombre y guarda el preset de la pista elegida.
pub fn guardar(e: &Rc<App>, padre: &gtk::ApplicationWindow) {
    let Some(k) = e.elegida.get().filter(|&k| k < e.pistas.borrow().len()) else {
        *e.aviso.borrow_mut() = Some("Elige primero una pista".into());
        return;
    };
    let nombre = e.pistas.borrow()[k].nombre.clone();
    let e2 = e.clone();
    crate::pedir_nombre(padre, "Guardar preset de pista", &nombre, move |t| {
        let hecho = e2.pistas.borrow().get(k).map(|p| nucleo::presets_pista::guardar(&t, p, sr(&e2)));
        *e2.aviso.borrow_mut() = Some(match hecho {
            Some(Ok(_)) => format!("Preset de pista «{t}» guardado"),
            Some(Err(err)) => format!("No se pudo guardar el preset: {err}"),
            None => "La pista ya no existe".into(),
        });
    });
}

/// La ventana de presets de pista: la lista, y crear una pista nueva o aplicar a la elegida.
/// `listo` se llama después de cambiar las pistas (para redibujar la lista y el arreglo).
pub fn ventana(e: &Rc<App>, padre: &gtk::ApplicationWindow, listo: Rc<dyn Fn()>) {
    let (v, cuerpo, pie) = dialogo::ventana(Some(padre), "Presets de pista", 440);
    let g = dialogo::seccion(&cuerpo, "Presets guardados");
    let lista = gtk::ListBox::new();
    lista.add_css_class("presets-lista");
    lista.set_selection_mode(gtk::SelectionMode::Single);
    let desplazar = gtk::ScrolledWindow::new();
    desplazar.set_min_content_height(220);
    desplazar.set_child(Some(&lista));
    dialogo::ancha(&g, &desplazar);
    let presets = Rc::new(std::cell::RefCell::new(Vec::new()));
    let llenar = {
        let (lista, presets) = (lista.clone(), presets.clone());
        move || {
            while let Some(f) = lista.first_child() {
                lista.remove(&f);
            }
            *presets.borrow_mut() = nucleo::presets_pista::lista();
            for (nombre, _) in presets.borrow().iter() {
                let l = Label::new(Some(nombre));
                l.set_xalign(0.0);
                l.set_margin_top(4);
                l.set_margin_bottom(4);
                l.set_margin_start(6);
                lista.append(&l);
            }
            if let Some(f) = lista.row_at_index(0) {
                lista.select_row(Some(&f));
            }
        }
    };
    llenar();
    dialogo::nota(&g, "Un preset guarda el tipo, color, alto, volumen y panorama, los efectos con sus ajustes, el instrumento y la entrada. No guarda regiones, automatización ni ruteo. Para guardar uno: Pista → Guardar preset de pista (Alt+Mayús+P).");
    let elegido = {
        let (lista, presets) = (lista.clone(), presets.clone());
        move || lista.selected_row().and_then(|r| presets.borrow().get(r.index() as usize).cloned())
    };
    let b = dialogo::botones(&pie, &["Mover a la papelera", "Aplicar a la elegida", "Nueva pista"]);
    {
        let (elegido, llenar) = (elegido.clone(), llenar.clone());
        b[0].connect_clicked(move |_| {
            if let Some((_, ruta)) = elegido() {
                let _ = gtk::gio::File::for_path(&ruta).trash(gtk::gio::Cancellable::NONE);
                llenar();
            }
        });
    }
    {
        let (e, elegido, listo, v) = (e.clone(), elegido.clone(), listo.clone(), v.clone());
        b[1].connect_clicked(move |_| {
            let Some((nombre, ruta)) = elegido() else { return };
            let Some(k) = e.elegida.get().filter(|&k| k < e.pistas.borrow().len()) else {
                *e.aviso.borrow_mut() = Some("Elige primero la pista a la que aplicarlo".into());
                return;
            };
            match nucleo::presets_pista::pista_desde(&ruta, k, sr(&e)) {
                Ok((nueva, avisos)) => {
                    if nueva.tipo != e.pistas.borrow()[k].tipo {
                        *e.aviso.borrow_mut() = Some(format!("«{nombre}» es de otro tipo de pista: créala como pista nueva"));
                        return;
                    }
                    e.paso(false);
                    {
                        let mut pistas = e.pistas.borrow_mut();
                        let p = nucleo::presets_pista::aplicar(&pistas[k], nueva);
                        pistas[k] = p;
                    }
                    terminar(&e, &listo, format!("Preset «{nombre}» aplicado"), avisos);
                    v.close();
                }
                Err(err) => *e.aviso.borrow_mut() = Some(format!("No se pudo leer «{nombre}»: {err}")),
            }
        });
    }
    {
        let (e, listo, v) = (e.clone(), listo.clone(), v.clone());
        b[2].connect_clicked(move |_| {
            let Some((nombre, ruta)) = elegido() else { return };
            let n = e.pistas.borrow().len();
            let donde = e.elegida.get().map_or(n, |k| (k + 1).min(n));
            match nucleo::presets_pista::pista_desde(&ruta, donde, sr(&e)) {
                Ok((nueva, avisos)) => {
                    e.paso(false);
                    e.pistas.borrow_mut().push(nueva);
                    // Al final y después se lleva junto a la elegida (así las salidas y envíos de
                    // las demás siguen apuntando bien).
                    if donde < n {
                        nucleo::pista::mover_pistas(&mut e.pistas.borrow_mut(), &[n], donde);
                    }
                    e.elegida.set(Some(donde));
                    terminar(&e, &listo, format!("Pista nueva desde «{nombre}»"), avisos);
                    v.close();
                }
                Err(err) => *e.aviso.borrow_mut() = Some(format!("No se pudo leer «{nombre}»: {err}")),
            }
        });
    }
    v.present();
}

fn terminar(e: &Rc<App>, listo: &Rc<dyn Fn()>, texto: String, avisos: Vec<String>) {
    e.cambios.set(true);
    e.reconstruir();
    listo();
    *e.aviso.borrow_mut() = Some(if avisos.is_empty() { texto } else { format!("{texto} · {}", avisos.join(" · ")) });
}
