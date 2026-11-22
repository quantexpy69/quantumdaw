//! La cadena de efectos de una pista en un panel flotante (desde la cabecera del arreglo o desde la
//! tira del mixer): cada efecto con encender/apagar, quitar y sus parámetros como deslizadores, y
//! «Agregar efecto» con el catálogo por categoría. Todo se edita aquí mismo, sin abrir ventanas.
use crate::App;
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Button, Label, Orientation};
use std::{rc::Rc, sync::Arc};

/// De qué cadena se trata: la de una pista o la del Master.
#[derive(Clone, Copy, PartialEq)]
pub enum Cadena {
    Pista(usize),
    Master,
}

/// Nombre y efectos de la cadena.
fn leer(e: &App, k: Cadena) -> Option<(String, Vec<Arc<engine::Fx>>)> {
    match k {
        Cadena::Pista(k) => e.pistas.borrow().get(k).map(|p| (p.nombre.clone(), p.fx.clone())),
        Cadena::Master => e.motor.as_ref().map(|m| ("MASTER".to_string(), (**m.motor.master_fx.load()).clone())),
    }
}

/// Cambia la cadena (y rehace el grafo si es de una pista; la del Master la lee el motor directo).
pub fn cambiar(e: &App, k: Cadena, f: impl FnOnce(&mut Vec<Arc<engine::Fx>>)) {
    match k {
        Cadena::Pista(k) => {
            if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                f(&mut p.fx);
            }
            e.reconstruir();
        }
        Cadena::Master => {
            if let Some(m) = &e.motor {
                let mut v = (**m.motor.master_fx.load()).clone();
                f(&mut v);
                m.motor.master_fx.store(Arc::new(v));
            }
        }
    }
}

/// La cadena dentro de una caja (para la vista Master); se rellena con `rellenar`.
pub fn caja(e: &Rc<App>, k: Cadena) -> Caja {
    let c = Caja::new(Orientation::Vertical, 6);
    llenar(e, k, &c);
    c
}

pub fn rellenar(e: &Rc<App>, k: Cadena, c: &Caja) {
    llenar(e, k, c);
}

/// Abre el panel de la pista `k`, apuntando a (x, y) de `sobre`.
pub fn abrir(e: &Rc<App>, k: Cadena, sobre: &impl IsA<gtk::Widget>, x: f64, y: f64) {
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.set_has_arrow(true);
    pop.add_css_class("panel-efectos");
    let contenido = Caja::new(Orientation::Vertical, 6);
    contenido.set_margin_top(8);
    contenido.set_margin_bottom(8);
    contenido.set_margin_start(10);
    contenido.set_margin_end(10);
    let desplazar = gtk::ScrolledWindow::new();
    desplazar.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    desplazar.set_propagate_natural_height(true);
    desplazar.set_max_content_height(560);
    desplazar.set_min_content_width(460);
    desplazar.set_child(Some(&contenido));
    pop.set_child(Some(&desplazar));
    llenar(e, k, &contenido);
    // Al cerrarse, el panel se suelta del widget (si no, quedaría colgado de él).
    pop.connect_closed(|p| {
        let p = p.clone();
        gtk::glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
}

fn llenar(e: &Rc<App>, k: Cadena, contenido: &Caja) {
    while let Some(h) = contenido.first_child() {
        contenido.remove(&h);
    }
    let Some(p) = leer(e, k) else { return };
    let (nombre, fx) = p;
    let t = Label::new(Some(&format!("EFECTOS · {nombre}")));
    t.add_css_class("leyenda");
    t.set_halign(Align::Start);
    t.set_hexpand(true);
    // Copiar y pegar la cadena entera (entre pistas).
    let cab_cadena = Caja::new(Orientation::Horizontal, 4);
    cab_cadena.append(&t);
    let copiar = Button::with_label("Copiar cadena");
    copiar.add_css_class("chico");
    copiar.set_sensitive(!fx.is_empty());
    {
        let (e, fx) = (e.clone(), fx.clone());
        copiar.connect_clicked(move |_| {
            *e.cadena_copiada.borrow_mut() = fx.iter().map(|f| nucleo::cancion::CopiaFx::de(f)).collect();
        });
    }
    let pegar = Button::with_label("Pegar");
    pegar.add_css_class("chico");
    pegar.set_sensitive(!e.cadena_copiada.borrow().is_empty());
    pegar.set_tooltip_text(Some("Agrega al final una copia de la cadena copiada"));
    {
        let (e, c) = (e.clone(), contenido.clone());
        pegar.connect_clicked(move |_| {
            let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
            let nuevos: Vec<Arc<engine::Fx>> = e.cadena_copiada.borrow().iter().filter_map(|x| x.crear(sr)).collect();
            if nuevos.is_empty() {
                return;
            }
            e.paso(false);
            cambiar(&e, k, |fx| fx.extend(nuevos));
            avisar_cambio(&e);
            llenar(&e, k, &c);
        });
    }
    cab_cadena.append(&copiar);
    cab_cadena.append(&pegar);
    contenido.append(&cab_cadena);
    if fx.is_empty() {
        let l = Label::new(Some("Sin efectos todavía."));
        l.add_css_class("info");
        l.set_halign(Align::Start);
        contenido.append(&l);
    }
    for (i, f) in fx.iter().enumerate() {
        let tarjeta = Caja::new(Orientation::Vertical, 3);
        tarjeta.add_css_class("tarjeta-fx");
        let cab = Caja::new(Orientation::Horizontal, 6);
        let on = gtk::Switch::new();
        on.set_active(!f.bypass.load(std::sync::atomic::Ordering::Relaxed));
        on.set_valign(Align::Center);
        on.set_tooltip_text(Some("Encender / apagar"));
        {
            let (f, e) = (f.clone(), e.clone());
            on.connect_state_set(move |_, v| {
                f.bypass.store(!v, std::sync::atomic::Ordering::Relaxed);
                e.cambios.set(true);
                gtk::glib::Propagation::Proceed
            });
        }
        let n = Label::new(Some(f.nombre()));
        n.add_css_class("nombre");
        n.set_hexpand(true);
        n.set_halign(Align::Start);
        // Subir y bajar en la cadena (el orden cambia el sonido).
        for (texto, delta) in [("↑", -1i32), ("↓", 1)] {
            let b = Button::with_label(texto);
            b.add_css_class("chico");
            let destino = i as i32 + delta;
            b.set_sensitive(destino >= 0 && (destino as usize) < fx.len());
            let (e, c) = (e.clone(), contenido.clone());
            b.connect_clicked(move |_| {
                e.paso(false);
                cambiar(&e, k, |fx| {
                    if (destino as usize) < fx.len() {
                        fx.swap(i, destino as usize);
                    }
                });
                avisar_cambio(&e);
                llenar(&e, k, &c);
            });
            cab.append(&b);
        }
        let quitar = Button::with_label("Quitar");
        quitar.add_css_class("chico");
        {
            let (e, c) = (e.clone(), contenido.clone());
            quitar.connect_clicked(move |_| {
                e.paso(false);
                cambiar(&e, k, |fx| {
                    if i < fx.len() {
                        fx.remove(i);
                    }
                });
                avisar_cambio(&e);
                llenar(&e, k, &c);
            });
        }
        cab.append(&on);
        cab.append(&n);
        // Plugins con ventana propia (VST3): abrirla, se puede llevar a otra pantalla.
        if nucleo::plugins::tiene_ventana(f) {
            let v = Button::with_label("Ventana");
            v.add_css_class("chico");
            let (f, e) = (f.clone(), e.clone());
            v.connect_clicked(move |_| {
                if let Err(t) = e.ventanas.borrow_mut().abrir(&f) {
                    eprintln!("{t}");
                }
            });
            cab.append(&v);
        }
        let formato = nucleo::plugins::formato(f);
        if !formato.is_empty() {
            let l = Label::new(Some(formato));
            l.add_css_class("leyenda");
            cab.append(&l);
        }
        cab.append(&quitar);
        tarjeta.append(&cab);
        // Presets del efecto (el primero vuelve todo a su valor por defecto).
        let nombres = nucleo::presets::nombres(f);
        if !nombres.is_empty() {
            let refs: Vec<&str> = std::iter::once("Presets…").chain(nombres.iter().map(String::as_str)).collect();
            let lista = gtk::DropDown::from_strings(&refs);
            lista.add_css_class("chico");
            let (f, e, c) = (f.clone(), e.clone(), contenido.clone());
            lista.connect_selected_notify(move |d| {
                let Some(i) = (d.selected() as usize).checked_sub(1) else { return };
                nucleo::presets::aplicar(&f, i);
                e.cambios.set(true);
                let (e, c) = (e.clone(), c.clone());
                gtk::glib::idle_add_local_once(move || llenar(&e, k, &c));
            });
            tarjeta.append(&lista);
        }
        // Editor propio (EQ con su curva, compresor y Opto con su aguja), vivo mientras se ve.
        let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
        let ec = e.clone();
        if let Some(ed) = crate::editores::editor(f, sr, Rc::new(move || ec.cambios.set(true))) {
            tarjeta.append(&ed);
        }
        // El EQ tiene decenas de parámetros: se editan en su curva, no en deslizadores.
        let solo_editor = f.kind == engine::FxKind::EqPro;
        // Parámetros: un deslizador por cada uno, con su valor escrito al lado.
        for (j, (pn, min, max, defecto)) in f.defs().iter().copied().enumerate().filter(|_| !solo_editor) {
            let Some(atomo) = f.params.get(j) else { continue };
            let fila = Caja::new(Orientation::Horizontal, 6);
            let l = Label::new(Some(pn));
            l.add_css_class("info");
            l.set_width_chars(14);
            l.set_xalign(0.0);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            let deslizador = gtk::Scale::with_range(Orientation::Horizontal, 0.0, 1.0, 0.001);
            deslizador.set_draw_value(false);
            deslizador.set_hexpand(true);
            deslizador.set_value(nucleo::efectos::a_perilla(atomo.get(), min, max) as f64);
            let valor = Label::new(Some(&nucleo::efectos::texto(pn, atomo.get(), min, max)));
            valor.add_css_class("valor-fx");
            valor.set_width_chars(9);
            valor.set_xalign(1.0);
            {
                let (f, valor, e) = (f.clone(), valor.clone(), e.clone());
                deslizador.connect_value_changed(move |s| {
                    let v = nucleo::efectos::de_perilla(s.value() as f32, min, max);
                    if let Some(a) = f.params.get(j) {
                        a.set(v);
                    }
                    valor.set_text(&nucleo::efectos::texto(pn, v, min, max));
                    e.cambios.set(true);
                });
            }
            // Doble clic: valor por defecto.
            let doble = gtk::GestureClick::new();
            {
                let d = deslizador.clone();
                doble.connect_pressed(move |_, n, _, _| {
                    if n == 2 {
                        d.set_value(nucleo::efectos::a_perilla(defecto, min, max) as f64);
                    }
                });
            }
            deslizador.add_controller(doble);
            fila.append(&l);
            fila.append(&deslizador);
            fila.append(&valor);
            tarjeta.append(&fila);
        }
        contenido.append(&tarjeta);
    }
    // Agregar: el catálogo de QUANTUM por categoría.
    let agregar = gtk::Expander::new(Some("Agregar efecto"));
    agregar.add_css_class("agregar-fx");
    let lista = Caja::new(Orientation::Vertical, 1);
    let buscar = gtk::SearchEntry::new();
    buscar.set_placeholder_text(Some("Buscar efecto o plugin…"));
    lista.append(&buscar);
    if nucleo::plugins::encontrados().is_none() {
        let l = Label::new(Some(&format!("{} (los plugins aparecen al terminar)", nucleo::plugins::paso())));
        l.add_css_class("info");
        l.set_halign(Align::Start);
        lista.append(&l);
    }
    let mut botones: Vec<(String, Button)> = vec![];
    let mut categoria_previa = String::new();
    let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
    for ef in nucleo::efectos::Efecto::todos() {
        if matches!(ef, nucleo::efectos::Efecto::Herramienta(_)) || ef.es_instrumento() {
            continue;
        }
        let cat = ef.detalle();
        if cat != categoria_previa {
            let c = Label::new(Some(&cat.to_uppercase()));
            c.add_css_class("leyenda");
            c.set_halign(Align::Start);
            c.set_margin_top(4);
            lista.append(&c);
            categoria_previa = cat;
        }
        let nombre_busqueda = ef.detalle_corto().to_lowercase();
        let b = Button::with_label(&ef.nombre());
        b.add_css_class("fila-cancion");
        if let Some(l) = b.child().and_downcast::<Label>() {
            l.set_xalign(0.0);
        }
        b.set_tooltip_text(Some(&ef.descripcion()));
        let (e, c) = (e.clone(), contenido.clone());
        b.connect_clicked(move |_| {
            let Ok(nuevo) = ef.crear(sr) else { return };
            e.paso(false);
            cambiar(&e, k, |fx| fx.push(Arc::new(nuevo)));
            avisar_cambio(&e);
            llenar(&e, k, &c);
        });
        lista.append(&b);
        botones.push((nombre_busqueda, b));
    }
    // Buscar: deja solo los que coinciden (las categorías quedan como guía).
    buscar.connect_search_changed(move |s| {
        let t = s.text().to_lowercase();
        for (n, b) in &botones {
            b.set_visible(t.is_empty() || n.contains(t.as_str()));
        }
    });
    agregar.set_child(Some(&lista));
    agregar.set_expanded(fx.is_empty());
    contenido.append(&agregar);
}

/// Avisa que cambiaron las pistas (redibujar el arreglo y el mixer).
fn avisar_cambio(e: &Rc<App>) {
    let f = e.al_cambiar.borrow().clone();
    if let Some(f) = f {
        f();
    }
}
