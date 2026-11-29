//! Efectos MIDI de una pista de instrumento en la interfaz: la lista (encender, editar, subir o
//! bajar, quitar), agregar uno nuevo y «Aplicar a la región». Se usa en el inspector y en el recuadro
//! de inserts de la pista (botón FX).
use crate::App;
use engine::midi_fx::{MidiFx, TipoMidiFx};
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Button, Label, Orientation};
use std::{
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
};

/// El motor toma la cadena nueva, se marca el cambio y se vuelve a armar la lista.
fn listo(e: &Rc<App>, refrescar: &Rc<dyn Fn()>) {
    e.cambios.set(true);
    e.reconstruir();
    let r = refrescar.clone();
    gtk::glib::idle_add_local_once(move || r());
}

/// La sección de efectos MIDI de la pista `k`. `refrescar` vuelve a armar lo que la contiene.
pub fn seccion(e: &Rc<App>, k: usize, refrescar: Rc<dyn Fn()>) -> Caja {
    let caja = Caja::new(Orientation::Vertical, 4);
    let cadena: Vec<Arc<MidiFx>> = e.pistas.borrow().get(k).map(|p| p.midi_fx.clone()).unwrap_or_default();
    for (i, fx) in cadena.iter().enumerate() {
        let fila = Caja::new(Orientation::Horizontal, 4);
        fila.add_css_class("insp-fx-tarjeta");
        if fx.bypass.load(Relaxed) {
            fila.add_css_class("apagado");
        }
        let on = gtk::ToggleButton::new();
        on.set_icon_name("system-shutdown-symbolic");
        on.add_css_class("insp-power");
        on.set_active(!fx.bypass.load(Relaxed));
        on.set_tooltip_text(Some("Encender / apagar"));
        {
            let (fx, e) = (fx.clone(), e.clone());
            on.connect_toggled(move |b| {
                fx.bypass.store(!b.is_active(), Relaxed);
                e.cambios.set(true);
            });
        }
        fila.append(&on);
        let nombre = Button::with_label(fx.nombre());
        nombre.add_css_class("insp-fx");
        nombre.set_hexpand(true);
        if let Some(l) = nombre.child().and_downcast::<Label>() {
            l.set_xalign(0.0);
        }
        nombre.set_tooltip_text(Some("Editar sus parámetros"));
        {
            let fx = fx.clone();
            let e = e.clone();
            nombre.connect_clicked(move |b| editar(&e, &fx, b));
        }
        fila.append(&nombre);
        // Subir, bajar y quitar.
        for (icono, ayuda, mover) in [("go-up-symbolic", "Subir (antes en la cadena)", -1i32), ("go-down-symbolic", "Bajar", 1), ("window-close-symbolic", "Quitar", 0)] {
            let b = Button::from_icon_name(icono);
            b.add_css_class("insp-power");
            b.set_tooltip_text(Some(ayuda));
            let (e, r) = (e.clone(), refrescar.clone());
            b.connect_clicked(move |_| {
                e.paso(false);
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    let n = p.midi_fx.len();
                    match mover {
                        0 if i < n => {
                            p.midi_fx.remove(i);
                        }
                        d => {
                            let j = i as i32 + d;
                            if j >= 0 && (j as usize) < n {
                                p.midi_fx.swap(i, j as usize);
                            }
                        }
                    }
                }
                listo(&e, &r);
            });
            fila.append(&b);
        }
        caja.append(&fila);
    }
    // Agregar uno nuevo (al final de la cadena).
    let agregar = gtk::MenuButton::new();
    agregar.set_label("+  Agregar efecto MIDI");
    agregar.set_always_show_arrow(false);
    agregar.add_css_class("insp-vacio");
    let pop = gtk::Popover::new();
    let lista = Caja::new(Orientation::Vertical, 2);
    for tipo in TipoMidiFx::TODOS {
        let b = Button::with_label(tipo.nombre());
        b.add_css_class("flat");
        b.set_tooltip_text(Some(match tipo {
            TipoMidiFx::Arpegiador => "Las teclas apretadas suenan de a una, al ritmo del tempo",
            TipoMidiFx::Acordes => "Cada tecla toca un acorde",
            TipoMidiFx::Velocidad => "Escala, suma, curva y límites de la velocidad",
        }));
        let (e, r, pop2) = (e.clone(), refrescar.clone(), pop.clone());
        b.connect_clicked(move |_| {
            pop2.popdown();
            e.paso(false);
            if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                p.midi_fx.push(Arc::new(MidiFx::new(tipo)));
            }
            listo(&e, &r);
        });
        lista.append(&b);
    }
    pop.set_child(Some(&lista));
    agregar.set_popover(Some(&pop));
    caja.append(&agregar);
    // Aplicar a la región elegida de esta pista: escribe el resultado como notas.
    if !cadena.is_empty() {
        let aplicar = Button::with_label("Aplicar a la región elegida");
        aplicar.set_tooltip_text(Some("Escribe en la región MIDI elegida las notas que salen de los efectos (después se apagan)"));
        let (e, r) = (e.clone(), refrescar.clone());
        aplicar.connect_clicked(move |_| {
            let Some((rk, j)) = e.region.get().filter(|r| r.0 == k) else {
                *e.aviso.borrow_mut() = Some("Elige primero una región MIDI de esta pista".into());
                return;
            };
            let sr = e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64);
            let mpn = sr * 60.0 / e.bpm.get().max(1.0) as f64;
            e.paso(false);
            let hecho = e.pistas.borrow_mut().get_mut(rk).and_then(|p| nucleo::grabacion::aplicar_midi_fx(p, j, mpn));
            match hecho {
                Some(n) => {
                    *e.aviso.borrow_mut() = Some(format!("Efectos MIDI aplicados: {n} notas en la región (los efectos quedaron apagados)"));
                    let f = e.al_cambiar.borrow().clone();
                    if let Some(f) = f {
                        f();
                    }
                    listo(&e, &r);
                }
                None => {
                    e.descartar_paso();
                    *e.aviso.borrow_mut() = Some("No hay efectos MIDI encendidos o la región no es MIDI".into());
                }
            }
        });
        caja.append(&aplicar);
    }
    caja
}

/// Los parámetros de un efecto MIDI en un recuadro junto a `sobre`: listas para los que son opciones
/// y perillas para los números.
fn editar(e: &Rc<App>, fx: &Arc<MidiFx>, sobre: &impl IsA<gtk::Widget>) {
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    let caja = Caja::new(Orientation::Vertical, 8);
    caja.add_css_class("inspector");
    let t = Label::new(Some(&fx.nombre().to_uppercase()));
    t.add_css_class("menu-titulo");
    t.set_xalign(0.0);
    caja.append(&t);
    let perillas = gtk::FlowBox::new();
    perillas.set_selection_mode(gtk::SelectionMode::None);
    perillas.set_max_children_per_line(3);
    perillas.set_min_children_per_line(3);
    perillas.set_homogeneous(true);
    for (k, &(nombre, min, max, defecto)) in fx.tipo.params().iter().enumerate() {
        let actual = fx.params[k].get();
        if let Some(opciones) = fx.tipo.opciones(k) {
            let d = gtk::DropDown::from_strings(opciones);
            d.set_selected(actual.round().clamp(0.0, (opciones.len() - 1) as f32) as u32);
            let (fx, e) = (fx.clone(), e.clone());
            d.connect_selected_notify(move |d| {
                fx.params[k].set(d.selected() as f32);
                e.cambios.set(true);
            });
            let fila = Caja::new(Orientation::Horizontal, 8);
            let l = Label::new(Some(nombre));
            l.add_css_class("info");
            l.set_width_chars(9);
            l.set_xalign(0.0);
            d.set_hexpand(true);
            fila.append(&l);
            fila.append(&d);
            caja.append(&fila);
            continue;
        }
        let rango = (max - min).max(1e-6);
        let entero = matches!(nombre, "Octavas" | "Inversión" | "Abierto" | "Bajo" | "Velocidad" | "Suma" | "Mínimo" | "Máximo" | "Azar");
        let texto = move |v: f64| {
            let x = min + v as f32 * rango;
            match nombre {
                "Abierto" | "Bajo" => if x >= 0.5 { "Sí".into() } else { "No".into() },
                "Velocidad" if x.round() == 0.0 => "Como se tocó".into(),
                _ if entero => format!("{}", x.round() as i32),
                _ => format!("{x:.1}"),
            }
        };
        let p = {
            let (fx, e) = (fx.clone(), e.clone());
            crate::perilla::perilla(nombre, ((actual - min) / rango) as f64, ((defecto - min) / rango) as f64, min < 0.0, crate::perilla::PIZARRA, 70, vec![], texto, move |v| {
                let x = min + v as f32 * rango;
                fx.params[k].set(if entero { x.round() } else { x });
                e.cambios.set(true);
            })
        };
        perillas.insert(&p, -1);
    }
    caja.append(&perillas);
    pop.set_child(Some(&caja));
    pop.set_halign(Align::Start);
    pop.connect_closed(|p| {
        let p = p.clone();
        gtk::glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
}
