//! Inspector de la pista elegida: nombre, entrada y su ganancia, polaridad, retardo, transponer y
//! velocidad (instrumentos), salida (Master o un bus), envíos a buses y su cadena de efectos.
//! El mismo contenido va en el panel lateral (I) y en un panel flotante desde la tira del mixer.
use crate::App;
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Button, Label, Orientation};
use nucleo::pista::{EntradaAudio, TipoPista};
use std::{rc::Rc, sync::atomic::Ordering::Relaxed};

fn leyenda(t: &str) -> Label {
    let l = Label::new(Some(t));
    l.add_css_class("leyenda");
    l.add_css_class("insp-seccion");
    l.set_halign(Align::Fill);
    l.set_xalign(0.0);
    l
}

/// Fila «etiqueta · control» compacta.
fn fila(t: &str, control: &impl IsA<gtk::Widget>) -> Caja {
    let f = Caja::new(Orientation::Horizontal, 6);
    let l = Label::new(Some(t));
    l.add_css_class("info");
    l.set_width_chars(8);
    l.set_max_width_chars(8);
    l.set_xalign(0.0);
    f.append(&l);
    control.set_hexpand(true);
    f.append(control);
    f
}

fn avisar_cambio(e: &Rc<App>) {
    e.cambios.set(true);
    let f = e.al_cambiar.borrow().clone();
    if let Some(f) = f {
        f();
    }
}

/// Las entradas que se pueden elegir con `canales` canales en la interfaz de audio.
pub fn entradas(canales: usize) -> Vec<(EntradaAudio, String)> {
    let mut v = vec![(EntradaAudio::Ninguna, "Ninguna".to_string())];
    for c in (0..canales.saturating_sub(1)).step_by(2) {
        v.push((EntradaAudio::Estereo(c), format!("Estéreo {}+{}", c + 1, c + 2)));
    }
    for c in 0..canales {
        v.push((EntradaAudio::Mono(c), format!("Mono {}", c + 1)));
    }
    v
}

/// Vuelve a llenar `caja` con el inspector de la pista `k` (o un aviso si no hay pista elegida).
pub fn llenar(e: &Rc<App>, k: Option<usize>, caja: &Caja) {
    while let Some(h) = caja.first_child() {
        caja.remove(&h);
    }
    let datos = k.and_then(|k| e.pistas.borrow().get(k).map(|p| (p.nombre.clone(), p.tipo, p.bus, p.entrada, p.salida, p.envios.clone(), p.params.clone(), p.fx.len())));
    let (Some(k), Some((nombre, tipo, es_bus, entrada, salida, envios, params, n_fx))) = (k, datos) else {
        let l = Label::new(Some("Elige una pista para ver sus ajustes."));
        l.add_css_class("info");
        l.set_halign(Align::Start);
        caja.append(&l);
        return;
    };
    // Nombre (se aplica al escribir).
    let nombre_e = gtk::Entry::new();
    nombre_e.set_text(&nombre);
    {
        let e = e.clone();
        nombre_e.connect_changed(move |w| {
            let t = w.text().trim().to_string();
            if t.is_empty() {
                return;
            }
            if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                p.nombre = t;
            }
            avisar_cambio(&e);
        });
    }
    // La región elegida de esta pista (si hay): sus ediciones primero.
    if let Some((rk, rj)) = e.region.get().filter(|r| r.0 == k) {
        region(e, rk, rj, caja);
    }
    // Cabecera: el color de la pista, su nombre y su tipo.
    let cabecera = Caja::new(Orientation::Horizontal, 8);
    cabecera.add_css_class("insp-cabecera");
    let color = e.pistas.borrow()[k].color;
    // El color de la pista: un clic abre la paleta (también las elegidas, si esta es una de ellas).
    let a_quien = {
        let e = e.clone();
        move || {
            let marcadas = e.marcadas();
            if marcadas.contains(&k) { marcadas } else { vec![k] }
        }
    };
    let punto = crate::color_ui::muestra(color, 20, false, |_| {});
    punto.set_valign(Align::Center);
    punto.set_tooltip_text(Some("Color de la pista…"));
    {
        let (e, a_quien, b2) = (e.clone(), a_quien.clone(), punto.clone());
        punto.connect_clicked(move |_| {
            let (e, a_quien) = (e.clone(), a_quien.clone());
            crate::color_ui::elegir(&b2, None, color, move |c| crate::color_ui::aplicar(&e, &a_quien(), c));
        });
    }
    nombre_e.add_css_class("insp-nombre");
    nombre_e.set_hexpand(true);
    nombre_e.set_width_chars(4);
    let tipo_l = Label::new(Some(&format!("{} · {}", k + 1, if es_bus { "Bus" } else { match tipo { TipoPista::Audio => "Audio", TipoPista::Instrumento => "Instrumento", TipoPista::Video => "Video" } })));
    tipo_l.add_css_class("insp-tipo");
    cabecera.append(&punto);
    cabecera.append(&nombre_e);
    cabecera.append(&tipo_l);
    let borrar = Button::from_icon_name("user-trash-symbolic");
    borrar.add_css_class("flat");
    borrar.add_css_class("menu-peligro");
    borrar.set_tooltip_text(Some(if es_bus { "Eliminar este bus" } else { "Eliminar esta pista" }));
    {
        let e = e.clone();
        borrar.connect_clicked(move |_| {
            e.elegida.set(Some(k));
            let v = e.ventana.borrow().clone();
            if let Some(v) = v {
                gtk::glib::idle_add_local_once(move || {
                    let _ = v.activate_action("app.eliminar", None);
                });
            }
        });
    }
    cabecera.append(&borrar);
    // Tarjeta de arriba, teñida con el color de la pista: nombre, volumen, panorama y su nivel.
    let tarjeta = Caja::new(Orientation::Vertical, 6);
    tarjeta.add_css_class("insp-tarjeta");
    {
        // Panel negro de equipo; el color de la pista, como una franja arriba.
        let (r, g, b) = ((color >> 16) & 255, (color >> 8) & 255, color & 255);
        let prov = gtk::CssProvider::new();
        prov.load_from_string(&format!("box {{ border-left: 4px solid rgb({r},{g},{b}); }}"));
        #[allow(deprecated)]
        tarjeta.style_context().add_provider(&prov, gtk::STYLE_PROVIDER_PRIORITY_USER);
    }
    tarjeta.append(&cabecera);
    tarjeta.append(&botones_rims(e, k, &params));
    tarjeta.append(&tira_mini(e, k, &params, color));
    caja.append(&tarjeta);
    // Color de la pista.
    let colores = gtk::FlowBox::new();
    colores.set_selection_mode(gtk::SelectionMode::None);
    colores.set_max_children_per_line(12);
    colores.set_min_children_per_line(4);
    let actual = e.pistas.borrow()[k].color;
    for &c in nucleo::pista::COLORES.iter() {
        let (e, a_quien) = (e.clone(), a_quien.clone());
        let b = crate::color_ui::muestra(c, 18, c == actual, move |c| crate::color_ui::aplicar(&e, &a_quien(), c));
        colores.insert(&b, -1);
    }
    tarjeta.append(&colores);
    // Automatización: leerla o apagarla (queda guardada, solo no suena).
    // Escribir: mientras suena, lo que se mueve con una perilla MIDI queda como puntos (al grabar en
    // la pista armada se escribe igual, sin elegirlo).
    let auto = gtk::DropDown::from_strings(&nucleo::pista::MODOS_AUTO);
    auto.set_selected(e.pistas.borrow()[k].modo_auto as u32);
    auto.set_tooltip_text(Some("Leer: la curva mueve fader y panorama · Touch: escribe mientras mueves y vuelve al soltar · Latch: escribe desde que mueves hasta parar · Escribir: graba todo el paso · Trim: sube o baja la curva que había · Apagada: no suena"));
    {
        let e = e.clone();
        auto.connect_selected_notify(move |d| {
            if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                p.poner_modo_auto(d.selected() as u8);
            }
            e.reconstruir();
            avisar_cambio(&e);
        });
    }
    caja.append(&fila("Automatización", &auto));

    // Entrada (pistas de audio que no son bus) y su ganancia.
    if tipo == TipoPista::Audio && !es_bus {
        caja.append(&leyenda("ENTRADA"));
        let canales = e.motor.as_ref().map_or(0, |m| m.motor.in_channels);
        let opciones = entradas(canales);
        let nombres: Vec<&str> = opciones.iter().map(|(_, n)| n.as_str()).collect();
        let lista = gtk::DropDown::from_strings(&nombres);
        lista.set_selected(opciones.iter().position(|(o, _)| *o == entrada).unwrap_or(0) as u32);
        {
            let e = e.clone();
            lista.connect_selected_notify(move |d| {
                let Some((o, _)) = opciones.get(d.selected() as usize) else { return };
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.entrada = *o;
                }
                e.reconstruir();
                avisar_cambio(&e);
            });
        }
        caja.append(&fila("Entrada", &lista));
        // Ganancia de entrada (−24 a +24 dB): perilla de consola, como el preamplificador.
        let db0 = 20.0 * (params.in_gain.get().max(1e-6) as f64).log10();
        let g = {
            let (p, e) = (params.clone(), e.clone());
            deslizador(-24.0, 24.0, db0, 0.0, |v| format!("{v:+.1} dB"), move |v| {
                p.in_gain.set(10f32.powf(v as f32 / 20.0));
                e.cambios.set(true);
            })
        };
        caja.append(&fila("Ganancia", &g));
    }

    // Polaridad y retardo.
    caja.append(&leyenda("SEÑAL"));
    let fase = gtk::Switch::new();
    fase.set_halign(Align::Start);
    fase.set_active(params.invert.load(Relaxed));
    {
        let (p, e) = (params.clone(), e.clone());
        fase.connect_state_set(move |_, v| {
            p.invert.store(v, Relaxed);
            e.cambios.set(true);
            gtk::glib::Propagation::Proceed
        });
    }
    caja.append(&fila("Polaridad Ø", &fase));
    let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate) as f64;
    let retardo = gtk::SpinButton::with_range(-200.0, 200.0, 0.5);
    retardo.set_digits(1);
    retardo.set_value(params.retardo.load(Relaxed) as f64 * 1000.0 / sr);
    {
        let (p, e) = (params.clone(), e.clone());
        retardo.connect_value_changed(move |s| {
            p.retardo.store((s.value() * sr / 1000.0).round() as i64, Relaxed);
            e.cambios.set(true);
        });
    }
    caja.append(&fila("Retardo ms", &retardo));
    if tipo == TipoPista::Instrumento {
        let tr = gtk::SpinButton::with_range(-24.0, 24.0, 1.0);
        tr.set_value(params.transponer.load(Relaxed) as f64);
        {
            let (p, e) = (params.clone(), e.clone());
            tr.connect_value_changed(move |s| {
                p.transponer.store(s.value() as i32, Relaxed);
                e.cambios.set(true);
            });
        }
        caja.append(&fila("Transponer", &tr));
        let vel = gtk::Scale::with_range(Orientation::Horizontal, -100.0, 100.0, 1.0);
        vel.set_value(params.velocidad.get() as f64);
        vel.set_draw_value(true);
        vel.set_value_pos(gtk::PositionType::Right);
        {
            let (p, e) = (params.clone(), e.clone());
            vel.connect_value_changed(move |s| {
                p.velocidad.set(s.value() as f32);
                e.cambios.set(true);
            });
        }
        caja.append(&fila("Velocidad %", &vel));
        // Propiedades MIDI en tiempo real: cambian cómo suenan las notas sin tocarlas.
        const REJILLAS: [(u32, &str); 7] = [(0, "No"), (4, "1/4"), (8, "1/8"), (12, "1/8 tresillo"), (16, "1/16"), (24, "1/16 tresillo"), (32, "1/32")];
        let nombres: Vec<&str> = REJILLAS.iter().map(|r| r.1).collect();
        let cuant = gtk::DropDown::from_strings(&nombres);
        cuant.set_selected(REJILLAS.iter().position(|r| r.0 == params.cuantizar.load(Relaxed)).unwrap_or(0) as u32);
        cuant.set_tooltip_text(Some("Cuantizar en tiempo real: las notas suenan en la rejilla sin moverlas en la región"));
        {
            let (p, e) = (params.clone(), e.clone());
            cuant.connect_selected_notify(move |d| {
                p.cuantizar.store(REJILLAS.get(d.selected() as usize).map_or(0, |r| r.0), Relaxed);
                e.cambios.set(true);
            });
        }
        caja.append(&fila("Cuantizar", &cuant));
        for (nombre, min, max, valor, ayuda, cual) in [
            ("Fuerza %", 1.0, 100.0, params.cuantizar_fuerza.get(), "Cuánto se acercan las notas a la rejilla (100 % = justo encima)", 0),
            ("Duración %", 5.0, 400.0, params.duracion.get(), "Largo de las notas: 50 % las acorta a la mitad, 200 % las alarga al doble", 1),
        ] {
            let s = gtk::Scale::with_range(Orientation::Horizontal, min, max, 1.0);
            s.set_value(valor as f64);
            s.set_draw_value(true);
            s.set_value_pos(gtk::PositionType::Right);
            s.set_tooltip_text(Some(ayuda));
            let (p, e) = (params.clone(), e.clone());
            s.connect_value_changed(move |s| {
                if cual == 0 { p.cuantizar_fuerza.set(s.value() as f32) } else { p.duracion.set(s.value() as f32) }
                e.cambios.set(true);
            });
            caja.append(&fila(nombre, &s));
        }
    }

    // Salida: Master o un bus (los buses no salen a otro bus, así no hay ciclos).
    let buses: Vec<(usize, String)> = e.pistas.borrow().iter().enumerate().filter(|(j, p)| p.bus && *j != k).map(|(j, p)| (j, p.nombre.clone())).collect();
    caja.append(&leyenda("SALIDA Y ENVÍOS"));
    if !es_bus {
        let mut nombres = vec!["Master".to_string()];
        nombres.extend(buses.iter().map(|(_, n)| n.clone()));
        let refs: Vec<&str> = nombres.iter().map(String::as_str).collect();
        let sal = gtk::DropDown::from_strings(&refs);
        sal.set_selected(salida.and_then(|s| buses.iter().position(|(j, _)| *j == s)).map_or(0, |i| i as u32 + 1));
        {
            let (e, buses) = (e.clone(), buses.clone());
            sal.connect_selected_notify(move |d| {
                let i = d.selected() as usize;
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.salida = if i == 0 { None } else { buses.get(i - 1).map(|b| b.0) };
                }
                e.reconstruir();
                avisar_cambio(&e);
            });
        }
        caja.append(&fila("Salida", &sal));
    }
    // Envíos: nivel (posición de fader) y quitar.
    for (i, (destino, g)) in envios.iter().copied().enumerate() {
        let nombre_bus = e.pistas.borrow().get(destino).map(|p| p.nombre.clone()).unwrap_or_default();
        let f = Caja::new(Orientation::Horizontal, 4);
        let l = Label::new(Some(&format!("→ {nombre_bus}")));
        l.add_css_class("info");
        l.set_width_chars(10);
        l.set_xalign(0.0);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let s = gtk::Scale::with_range(Orientation::Horizontal, 0.0, 1.0, 0.005);
        s.set_hexpand(true);
        s.set_value(engine::fader_pos(g) as f64);
        let db = Label::new(Some(&db_txt(g)));
        db.add_css_class("valor-fx");
        db.set_width_chars(6);
        {
            let (e, db) = (e.clone(), db.clone());
            s.connect_value_changed(move |s| {
                let g = engine::fader_gain(s.value() as f32);
                db.set_text(&db_txt(g));
                if let Some(env) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.envios.get_mut(i)) {
                    env.1 = g;
                }
                e.reconstruir();
                e.cambios.set(true);
            });
        }
        let quitar = Button::with_label("×");
        quitar.add_css_class("chico");
        {
            let (e, c) = (e.clone(), caja.clone());
            quitar.connect_clicked(move |_| {
                e.paso(false);
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.quitar_envio(i);
                }
                e.reconstruir();
                avisar_cambio(&e);
                llenar(&e, Some(k), &c);
            });
        }
        f.append(&l);
        f.append(&s);
        f.append(&db);
        f.append(&quitar);
        caja.append(&f);
    }
    if !es_bus {
        let agregar = Caja::new(Orientation::Horizontal, 4);
        agregar.add_css_class("linked");
        let destinos: Vec<(Option<usize>, String)> = buses.iter().filter(|(j, _)| !envios.iter().any(|en| en.0 == *j)).map(|(j, n)| (Some(*j), format!("→ {n}"))).chain([(None, "+ Bus nuevo".to_string())]).collect();
        // Un botón por destino, uno debajo del otro y todos del mismo ancho y alto.
        let flujo = Caja::new(Orientation::Vertical, 4);
        for (destino, t) in destinos {
            let b = Button::with_label(&t);
            b.set_hexpand(true);
            b.set_tooltip_text(Some("Agregar un envío (después del fader) a este bus"));
            let (e, c) = (e.clone(), caja.clone());
            b.connect_clicked(move |_| {
                e.paso(false);
                let b = destino.unwrap_or_else(|| nueva_bus(&e));
                if let Some(p) = e.pistas.borrow_mut().get_mut(k)
                    && !p.envios.iter().any(|en| en.0 == b)
                {
                    p.envios.push((b, 10f32.powf(-12.0 / 20.0)));
                }
                e.reconstruir();
                avisar_cambio(&e);
                llenar(&e, Some(k), &c);
            });
            flujo.append(&b);
        }
        caja.append(&flujo);
    }

    // Instrumento (pistas de instrumento): sintetizador, un archivo SFZ o un plugin.
    if tipo == TipoPista::Instrumento {
        caja.append(&leyenda("INSTRUMENTO"));
        instrumento(e, k, caja);
        // Efectos MIDI: antes del instrumento (arpegiador, acordes, velocidad).
        caja.append(&leyenda("EFECTOS MIDI"));
        let refrescar: Rc<dyn Fn()> = {
            let (e, c) = (e.clone(), caja.clone());
            Rc::new(move || refrescar(&e, k, &c))
        };
        caja.append(&crate::midi_fx_ui::seccion(e, k, refrescar));
    }
    // Controles MIDI: las perillas del teclado asignadas a esta pista (volumen, panorama, efectos).
    caja.append(&leyenda("CONTROLES MIDI"));
    for (cc, d) in e.controles.borrow().de_pista(k as i32) {
        let f = Caja::new(Orientation::Horizontal, 4);
        let l = Label::new(Some(&format!("CC {cc} → {}", e.nombre_control(&d).split(" de «").next().unwrap_or(""))));
        l.add_css_class("info");
        l.set_xalign(0.0);
        l.set_hexpand(true);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let quitar = Button::from_icon_name("window-close-symbolic");
        quitar.add_css_class("insp-power");
        quitar.set_tooltip_text(Some("Quitar este control"));
        let (e2, cj) = (e.clone(), caja.clone());
        quitar.connect_clicked(move |_| {
            e2.controles.borrow_mut().olvidar(&d);
            e2.cambios.set(true);
            refrescar(&e2, k, &cj);
        });
        f.append(&l);
        f.append(&quitar);
        caja.append(&f);
    }
    let botones_cc = Caja::new(Orientation::Horizontal, 4);
    botones_cc.set_homogeneous(true);
    for (texto, que) in [("Volumen", "vol"), ("Panorama", "pan")] {
        let b = Button::with_label(texto);
        b.set_hexpand(true);
        b.set_tooltip_text(Some("Después mueve una perilla o fader del teclado MIDI"));
        let e2 = e.clone();
        b.connect_clicked(move |_| e2.aprender(format!("{que}:{k}")));
        botones_cc.append(&b);
    }
    caja.append(&fila("Aprender", &botones_cc));
    // Inserts: diez lugares numerados (como en el mixer); cada efecto con su encendido y su nombre (abre la vista de
    // efectos del panel de abajo); los libres también la abren para agregar.
    let _ = n_fx;
    caja.append(&leyenda("INSERTS"));
    let cadena = e.pistas.borrow()[k].fx.clone();
    let cuenta = Label::new(Some(&format!("{} de 10 lugares", cadena.len())));
    cuenta.add_css_class("insp-cuenta");
    cuenta.set_xalign(0.0);
    caja.append(&cuenta);
    // Los efectos que tiene y un lugar para agregar (hasta 10, como en el mixer).
    for i in 0..(cadena.len() + 1).min(cadena.len().max(10)) {
        let fila_i = Caja::new(Orientation::Horizontal, 4);
        fila_i.add_css_class("insp-slot");
        let n = Label::new(Some(&(i + 1).to_string()));
        n.add_css_class("insp-num");
        n.set_width_chars(2);
        fila_i.append(&n);
        let abrir = {
            let e = e.clone();
            move |b: &Button| {
                e.elegida.set(Some(k));
                let _ = b.activate_action("app.abrir-efectos", None);
            }
        };
        match cadena.get(i) {
            Some(f) => {
                fila_i.add_css_class("insp-fx-tarjeta");
                if f.bypass.load(std::sync::atomic::Ordering::Relaxed) {
                    fila_i.add_css_class("apagado");
                }
                let on = gtk::ToggleButton::new();
                on.set_icon_name("system-shutdown-symbolic");
                on.add_css_class("insp-power");
                on.set_active(!f.bypass.load(std::sync::atomic::Ordering::Relaxed));
                on.set_tooltip_text(Some("Encender / apagar"));
                let (f2, e2) = (f.clone(), e.clone());
                on.connect_toggled(move |b| {
                    f2.bypass.store(!b.is_active(), std::sync::atomic::Ordering::Relaxed);
                    e2.cambios.set(true);
                });
                fila_i.append(&on);
                let b = Button::with_label(f.nombre());
                b.add_css_class("insp-fx");
                b.set_hexpand(true);
                if let Some(l) = b.child().and_downcast::<Label>() {
                    l.set_xalign(0.0);
                    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                }
                b.set_tooltip_text(Some("Abrir en la vista de efectos"));
                b.connect_clicked(abrir);
                fila_i.append(&b);
                let quitar = Button::from_icon_name("window-close-symbolic");
                quitar.add_css_class("insp-power");
                quitar.set_tooltip_text(Some("Quitar este efecto"));
                let (e3, cj) = (e.clone(), caja.clone());
                quitar.connect_clicked(move |_| {
                    e3.paso(false);
                    crate::efectos_ui::cambiar(&e3, crate::efectos_ui::Cadena::Pista(k), |v| {
                        if i < v.len() {
                            v.remove(i);
                        }
                    });
                    e3.cambios.set(true);
                    let f = e3.al_cambiar.borrow().clone();
                    if let Some(f) = f {
                        f();
                    }
                    refrescar(&e3, k, &cj);
                });
                fila_i.append(&quitar);
            }
            None => {
                // Un lugar libre: el buscador de efectos ahí mismo (sin ir a la vista de efectos).
                let _ = &abrir;
                let b = gtk::MenuButton::new();
                b.set_label("+  Agregar efecto");
                b.set_always_show_arrow(false);
                b.add_css_class("insp-fx");
                b.add_css_class("insp-vacio");
                b.set_hexpand(true);
                b.set_tooltip_text(Some("Agregar un efecto en este lugar"));
                b.set_popover(Some(&crate::rack::selector_efectos(e, crate::efectos_ui::Cadena::Pista(k), None)));
                fila_i.append(&b);
            }
        }
        caja.append(&fila_i);
    }
}

/// Ediciones de la región `j` de la pista `k`: ganancia, fundidos, medir LUFS y pico, normalizar,
/// tono, velocidad y edición rápida.
fn region(e: &Rc<App>, k: usize, j: usize, caja: &Caja) {
    let Some(c) = e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return };
    let es_midi = c.notes().is_some();
    let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate) as f64;
    let nombre = c.buf().map(|b| b.file.rsplit('/').next().unwrap_or(&b.file).trim_end_matches(".wav").to_string()).unwrap_or_else(|| "Región MIDI".into());
    caja.append(&leyenda("REGIÓN ELEGIDA"));
    let l = Label::new(Some(&nombre));
    l.add_css_class("nombre");
    l.set_halign(Align::Start);
    l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    caja.append(&l);
    let info = Label::new(Some(&format!("Desde {:.2} s · dura {:.2} s{}", c.start as f64 / sr, c.len as f64 / sr, if es_midi { format!(" · {} notas", c.notes().map_or(0, |n| n.len())) } else { String::new() })));
    info.add_css_class("info");
    info.set_halign(Align::Start);
    caja.append(&info);
    if !es_midi {
        // Ganancia de la región (se aplica al soltar el deslizador, rehaciendo el grafo).
        let g = gtk::Scale::with_range(Orientation::Horizontal, -48.0, 24.0, 0.5);
        g.set_value(if c.gain <= 0.0 { -48.0 } else { 20.0 * (c.gain as f64).log10() });
        g.set_draw_value(true);
        g.set_value_pos(gtk::PositionType::Right);
        g.add_mark(0.0, gtk::PositionType::Bottom, None);
        {
            let e = e.clone();
            g.connect_value_changed(move |s| {
                if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
                    c.gain = if s.value() <= -47.9 { 0.0 } else { 10f32.powf(s.value() as f32 / 20.0) };
                }
                e.reconstruir();
                e.cambios.set(true);
                let f = e.al_cambiar.borrow().clone();
                if let Some(f) = f {
                    f();
                }
            });
        }
        caja.append(&fila("Ganancia dB", &g));
        // Fundidos en ms.
        for (t, de_entrada) in [("Fundido entra", true), ("Fundido sale", false)] {
            let s = gtk::SpinButton::with_range(0.0, (c.len as f64 / sr * 1000.0 / 2.0).max(1.0), 5.0);
            s.set_value((if de_entrada { c.fade_in } else { c.fade_out }) as f64 / sr * 1000.0);
            let e = e.clone();
            s.connect_value_changed(move |s| {
                if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
                    let f = (s.value() / 1000.0 * sr) as u64;
                    if de_entrada { c.fade_in = f } else { c.fade_out = f }
                }
                e.reconstruir();
                e.cambios.set(true);
                let f = e.al_cambiar.borrow().clone();
                if let Some(f) = f {
                    f();
                }
            });
            caja.append(&fila(&format!("{t} ms"), &s));
        }
        // Medir y normalizar.
        let medida = Label::new(Some("Sonoridad: — · pico: —"));
        medida.add_css_class("valor-fx");
        medida.set_halign(Align::Start);
        let medir = Button::with_label("Medir LUFS");
        medir.add_css_class("chico");
        {
            let (e, medida) = (e.clone(), medida.clone());
            medir.connect_clicked(move |_| {
                let c = e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned();
                if let Some((l, p)) = c.and_then(|c| nucleo::edicion::medir(&c, sr as u32)) {
                    medida.set_text(&format!("Sonoridad: {} · pico: {p:+.1} dBFS", if l <= -70.0 { "silencio".into() } else { format!("{l:.1} LUFS") }));
                }
            });
        }
        let f = Caja::new(Orientation::Horizontal, 6);
        f.append(&medir);
        f.append(&medida);
        caja.append(&f);
        let objetivo = gtk::SpinButton::with_range(-40.0, -5.0, 0.5);
        objetivo.set_value(-14.0);
        let a_lufs = Button::with_label("Normalizar LUFS");
        a_lufs.add_css_class("chico");
        {
            let (e, o, cj) = (e.clone(), objetivo.clone(), caja.clone());
            a_lufs.connect_clicked(move |_| {
                crate::region_ui::normalizar(&e, k, j, Some(o.value() as f32));
                refrescar(&e, k, &cj);
            });
        }
        let a_pico = Button::with_label("Pico −1 dB");
        a_pico.add_css_class("chico");
        {
            let (e, cj) = (e.clone(), caja.clone());
            a_pico.connect_clicked(move |_| {
                crate::region_ui::normalizar(&e, k, j, None);
                refrescar(&e, k, &cj);
            });
        }
        let f = Caja::new(Orientation::Horizontal, 6);
        f.append(&objetivo);
        f.append(&a_lufs);
        f.append(&a_pico);
        caja.append(&fila("Normalizar", &f));
    }
    // Tono y velocidad (con «Aplicar»: el audio se procesa en otro hilo).
    let tono = gtk::SpinButton::with_range(-24.0, 24.0, if es_midi { 1.0 } else { 0.5 });
    tono.set_digits(if es_midi { 0 } else { 1 });
    // Arranca en 0 (sin cambio); si no, GTK muestra el mínimo (−24).
    tono.set_value(0.0);
    let aplicar_tono = Button::with_label("Aplicar");
    aplicar_tono.add_css_class("chico");
    {
        let (e, t) = (e.clone(), tono.clone());
        aplicar_tono.connect_clicked(move |_| {
            if t.value() != 0.0 {
                crate::region_ui::procesar(&e, k, j, nucleo::edicion::Proceso::Tono(t.value() as f32));
            }
        });
    }
    let f = Caja::new(Orientation::Horizontal, 6);
    f.append(&tono);
    f.append(&aplicar_tono);
    caja.append(&fila("Tono (semitonos)", &f));
    let vel = gtk::SpinButton::with_range(25.0, 400.0, 1.0);
    vel.set_value(100.0);
    let bpm_txt = Label::new(None);
    bpm_txt.add_css_class("info");
    {
        let (b, bpm) = (bpm_txt.clone(), e.bpm.get());
        vel.connect_value_changed(move |s| b.set_text(&format!("≈ {:.1} BPM si estaba a {bpm:.0}", bpm as f64 * s.value() / 100.0)));
    }
    let aplicar_vel = Button::with_label("Aplicar");
    aplicar_vel.add_css_class("chico");
    {
        let (e, v) = (e.clone(), vel.clone());
        aplicar_vel.connect_clicked(move |_| {
            if (v.value() - 100.0).abs() > 0.01 {
                crate::region_ui::procesar(&e, k, j, nucleo::edicion::Proceso::Velocidad(v.value() as f32));
            }
        });
    }
    let f = Caja::new(Orientation::Horizontal, 6);
    f.append(&vel);
    f.append(&aplicar_vel);
    caja.append(&fila("Velocidad %", &f));
    bpm_txt.set_halign(Align::Start);
    caja.append(&bpm_txt);
    // Edición rápida.
    let f = gtk::FlowBox::new();
    f.set_selection_mode(gtk::SelectionMode::None);
    f.set_max_children_per_line(4);
    type Rapida = fn(&Rc<App>, usize, usize);
    let mut rapidas: Vec<(&str, Rapida)> = vec![("Duplicar", crate::region_ui::duplicar), ("Dividir en cursor", crate::region_ui::dividir), ("Silenciar", crate::region_ui::silenciar)];
    if !es_midi {
        rapidas.push(("Invertir", |e, k, j| crate::region_ui::procesar(e, k, j, nucleo::edicion::Proceso::Invertir)));
    }
    rapidas.push(("Borrar", crate::region_ui::borrar));
    for (t, accion) in rapidas {
        let b = Button::with_label(t);
        b.add_css_class("chico");
        let (e, cj) = (e.clone(), caja.clone());
        b.connect_clicked(move |_| {
            accion(&e, k, j);
            refrescar(&e, k, &cj);
        });
        f.insert(&b, -1);
    }
    caja.append(&f);
    let sep = gtk::Separator::new(Orientation::Horizontal);
    sep.set_margin_top(6);
    caja.append(&sep);
}

/// El instrumento actual y para cambiarlo: sintetizador, SFZ (archivo) o plugin de instrumento.
fn instrumento(e: &Rc<App>, k: usize, caja: &Caja) {
    let (actual, plugin) = {
        let pistas = e.pistas.borrow();
        let p = &pistas[k];
        let t = match (&p.plugin, &p.sampler) {
            (Some(f), _) => format!("{} · {}", f.nombre(), nucleo::plugins::formato(f)),
            (None, Some(_)) => p.libreria.clone().map_or("Instrumento sampleado (SFZ)".into(), |l| format!("Librería {l}")),
            _ => "Sintetizador QUANTUM".into(),
        };
        (t, p.plugin.clone())
    };
    let l = Label::new(Some(&actual));
    l.add_css_class("nombre");
    l.set_halign(Align::Start);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    caja.append(&l);
    let botones = Caja::new(Orientation::Horizontal, 4);
    if let Some(f) = plugin.filter(|f| nucleo::plugins::tiene_ventana(f)) {
        let v = Button::with_label("Ventana");
        v.add_css_class("chico");
        let e = e.clone();
        v.connect_clicked(move |_| abrir_ventana(&e, &f));
        botones.append(&v);
    }
    let synth = Button::with_label("Sintetizador");
    synth.add_css_class("chico");
    {
        let (e, c) = (e.clone(), caja.clone());
        synth.connect_clicked(move |_| {
            e.paso(false);
            poner(&e, k, None, None, String::new());
            refrescar(&e, k, &c);
        });
    }
    let sfz = Button::with_label("Archivo SFZ…");
    sfz.add_css_class("chico");
    {
        let (e, c) = (e.clone(), caja.clone());
        sfz.connect_clicked(move |b| {
            let filtro = gtk::FileFilter::new();
            filtro.set_name(Some("Instrumentos SFZ"));
            filtro.add_suffix("sfz");
            let filtros = gtk::gio::ListStore::new::<gtk::FileFilter>();
            filtros.append(&filtro);
            let d = gtk::FileDialog::builder().title("Elegir un instrumento SFZ").filters(&filtros).build();
            let ventana = b.root().and_downcast::<gtk::Window>();
            let (e, c) = (e.clone(), c.clone());
            d.open(ventana.as_ref(), gtk::gio::Cancellable::NONE, move |r| {
                let Some(ruta) = r.ok().and_then(|f| f.path()) else { return };
                let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
                match engine::Sampler::load(&ruta, sr) {
                    Ok(s) => {
                        e.paso(false);
                        poner(&e, k, None, Some(std::sync::Arc::new(s)), format!("sfz:{}", ruta.display()));
                        refrescar(&e, k, &c);
                    }
                    Err(err) => eprintln!("no se pudo cargar {}: {err}", ruta.display()),
                }
            });
        });
    }
    botones.append(&synth);
    botones.append(&sfz);
    caja.append(&botones);
    // Plugins de instrumento (cuando terminó la búsqueda).
    let plugins: Vec<nucleo::efectos::Efecto> = nucleo::efectos::Efecto::todos().into_iter().filter(|ef| ef.es_instrumento()).collect();
    if plugins.is_empty() {
        let l = Label::new(Some(if nucleo::plugins::encontrados().is_some() { "No hay plugins de instrumento instalados." } else { "Buscando plugins de instrumento…" }));
        l.add_css_class("info");
        l.set_halign(Align::Start);
        caja.append(&l);
        return;
    }
    let nombres: Vec<String> = std::iter::once("Plugin de instrumento…".to_string()).chain(plugins.iter().map(|p| p.detalle_corto())).collect();
    let refs: Vec<&str> = nombres.iter().map(String::as_str).collect();
    let lista = gtk::DropDown::from_strings(&refs);
    lista.set_enable_search(true);
    let (e, c) = (e.clone(), caja.clone());
    lista.connect_selected_notify(move |d| {
        let i = d.selected() as usize;
        let Some(ef) = i.checked_sub(1).and_then(|i| plugins.get(i)) else { return };
        let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
        let (c, titulo) = (c.clone(), ef.nombre());
        crate::biblioteca::crear_plugin(&e, ef.clone(), sr, move |e, r| match r {
            Ok(f) => {
                e.paso(false);
                let clave = f.clave();
                let f = std::sync::Arc::new(f);
                poner(e, k, Some(f.clone()), None, clave);
                refrescar(e, k, &c);
                abrir_si_tiene_ventana(e, &f);
            }
            Err(t) => *e.aviso.borrow_mut() = Some(format!("No se pudo abrir «{titulo}»: {t}")),
        });
    });
    caja.append(&lista);
}

/// Abre la ventana propia del plugin; si no se puede, lo dice en la barra de estado.
pub fn abrir_ventana(e: &Rc<App>, f: &engine::Fx) {
    if let Err(t) = e.ventanas.borrow_mut().abrir(f) {
        eprintln!("{t}");
        *e.aviso.borrow_mut() = Some(t);
    }
}

/// Al poner un instrumento con interfaz propia (Kontakt, Decent Sampler…), su ventana se abre sola.
pub fn abrir_si_tiene_ventana(e: &Rc<App>, f: &engine::Fx) {
    if nucleo::plugins::tiene_ventana(f) {
        abrir_ventana(e, f);
    }
}

/// Cambia el instrumento de la pista `k` (lo anota también en cómo se guarda).
pub fn poner(e: &Rc<App>, k: usize, plugin: Option<std::sync::Arc<engine::Fx>>, sampler: Option<std::sync::Arc<engine::Sampler>>, texto: String) {
    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
        p.plugin = plugin;
        p.sampler = sampler;
        p.libreria = None;
        let o = p.original.get_or_insert_with(|| {
            let mut t = project::TrackState::default();
            t.kind = project::TrackKind::Midi;
            t
        });
        o.instrument = texto;
        o.plugin_estado.clear();
        o.plugin_params.clear();
    }
    e.reconstruir();
    avisar_cambio(e);
}

/// Vuelve a llenar el inspector donde está `c` (panel lateral o flotante).
/// Volumen y panorama de la pista con barras grandes, y su nivel (vúmetro) que se mueve mientras
/// suena.
fn tira_mini(e: &Rc<App>, k: usize, params: &std::sync::Arc<engine::Params>, color: u32) -> Caja {
    let caja = Caja::new(Orientation::Vertical, 4);
    // Vúmetro: nivel de la pista (lineal → posición del fader), con la marca de 0 dB.
    let vu = gtk::DrawingArea::new();
    vu.set_content_height(10);
    vu.set_hexpand(true);
    {
        let e = e.clone();
        vu.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.35);
            cr.rectangle(0.0, 0.0, w, h);
            let _ = cr.fill();
            let nivel = e.niveles.borrow().get(k).copied().unwrap_or(0.0);
            let pos = engine::fader_pos(nivel) as f64;
            if pos > 0.0 {
                let g = gtk::cairo::LinearGradient::new(0.0, 0.0, w, 0.0);
                g.add_color_stop_rgb(0.0, 0.2, 0.75, 0.55);
                g.add_color_stop_rgb(0.7, 0.35, 0.85, 0.45);
                g.add_color_stop_rgb(0.85, 0.98, 0.8, 0.3);
                g.add_color_stop_rgb(1.0, 0.98, 0.3, 0.27);
                let _ = cr.set_source(&g);
                cr.rectangle(0.0, 0.0, w * pos, h);
                let _ = cr.fill();
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.5);
            cr.rectangle(w * engine::fader_pos(1.0) as f64, 0.0, 1.0, h);
            let _ = cr.fill();
        });
    }
    // Se redibuja mientras exista (al cambiar de pista, el inspector se vuelve a armar).
    {
        let w = vu.downgrade();
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(50), move || match w.upgrade() {
            Some(v) => {
                v.queue_draw();
                gtk::glib::ControlFlow::Continue
            }
            None => gtk::glib::ControlFlow::Break,
        });
    }
    // Volumen y panorama: dos perillas redondas lado a lado, con su valor debajo (arrastrar arriba o
    // abajo, Mayús: fino; rueda; doble clic: 0 dB / centro).
    let _ = color;
    let vol = {
        let (p, e) = (params.clone(), e.clone());
        perilla("VOLUMEN", false, 0.0, 1.0, engine::fader_pos(params.gain.get()) as f64, engine::fader_pos(1.0) as f64, |v| format!("{} dB", db_txt(engine::fader_gain(v as f32))), move |v| {
            p.gain.set(engine::fader_gain(v as f32));
            e.cambios.set(true);
        })
    };
    let pan = {
        let (p, e) = (params.clone(), e.clone());
        perilla("PANORAMA", true, -1.0, 1.0, params.pan.get() as f64, 0.0, |v| if v.abs() < 0.02 { "C".to_string() } else if v < 0.0 { format!("L {:.0}", -v * 100.0) } else { format!("R {:.0}", v * 100.0) }, move |v| {
            p.pan.set(v as f32);
            e.cambios.set(true);
        })
    };
    let perillas = Caja::new(Orientation::Horizontal, 18);
    perillas.set_halign(Align::Center);
    perillas.append(&vol);
    perillas.append(&pan);
    caja.append(&perillas);
    caja.append(&vu);
    caja
}

/// Perilla redonda con su título arriba y el valor debajo: arrastrar arriba o abajo cambia el valor
/// (Mayús: fino), la rueda también, y el doble clic vuelve a `defecto`.
#[allow(clippy::too_many_arguments)]
fn perilla(titulo: &str, bipolar: bool, min: f64, max: f64, valor: f64, defecto: f64, texto: impl Fn(f64) -> String + 'static, cambio: impl Fn(f64) + 'static) -> Caja {
    use std::cell::Cell;
    use std::rc::Rc;
    let c = Caja::new(Orientation::Vertical, 2);
    let t = Label::new(Some(titulo));
    t.add_css_class("insp-perilla-titulo");
    c.append(&t);
    let v = Rc::new(Cell::new(valor.clamp(min, max)));
    let area = gtk::DrawingArea::new();
    area.set_content_width(48);
    area.set_content_height(48);
    area.set_halign(Align::Center);
    area.set_cursor_from_name(Some("ns-resize"));
    {
        let v = v.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let f = (v.get() - min) / (max - min);
            crate::perilla::dibujar_perilla(cr, w as f64 / 2.0, h as f64 / 2.0, 17.0, f, bipolar, crate::perilla::GRAFITO, &[]);
        });
    }
    let l = Label::new(Some(&texto(v.get())));
    l.add_css_class("insp-lectura");
    l.set_width_chars(7);
    c.append(&area);
    c.append(&l);
    let texto = Rc::new(texto);
    let cambio = Rc::new(cambio);
    let poner = {
        let (v, area, l, texto, cambio) = (v.clone(), area.clone(), l.clone(), texto.clone(), cambio.clone());
        Rc::new(move |x: f64| {
            let x = x.clamp(min, max);
            v.set(x);
            l.set_text(&texto(x));
            area.queue_draw();
            cambio(x);
        })
    };
    let arrastre = gtk::GestureDrag::new();
    let inicio = Rc::new(Cell::new(valor));
    {
        let (v, i) = (v.clone(), inicio.clone());
        arrastre.connect_drag_begin(move |_, _, _| i.set(v.get()));
    }
    {
        let (p, i) = (poner.clone(), inicio.clone());
        arrastre.connect_drag_update(move |g, _, dy| {
            let fino = g.current_event_state().contains(gtk::gdk::ModifierType::SHIFT_MASK);
            p(i.get() - dy / if fino { 600.0 } else { 150.0 } * (max - min));
        });
    }
    area.add_controller(arrastre);
    let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let (p, v) = (poner.clone(), v.clone());
        rueda.connect_scroll(move |_, _, dy| {
            p(v.get() - dy * (max - min) / 50.0);
            gtk::glib::Propagation::Stop
        });
    }
    area.add_controller(rueda);
    let doble = gtk::GestureClick::new();
    {
        let p = poner.clone();
        doble.connect_pressed(move |_, n, _, _| {
            if n == 2 {
                p(defecto);
            }
        });
    }
    area.add_controller(doble);
    c
}

/// Una barra horizontal con su valor a la derecha (doble clic: vuelve a `defecto`).
fn deslizador(min: f64, max: f64, valor: f64, defecto: f64, texto: impl Fn(f64) -> String + 'static, cambio: impl Fn(f64) + 'static) -> Caja {
    let f = Caja::new(Orientation::Horizontal, 8);
    let s = gtk::Scale::with_range(Orientation::Horizontal, min, max, (max - min) / 200.0);
    s.set_draw_value(false);
    s.set_value(valor);
    s.set_hexpand(true);
    s.add_css_class("insp-barra");
    let v = Label::new(Some(&texto(valor)));
    v.add_css_class("insp-lectura");
    v.set_width_chars(6);
    s.set_size_request(56, -1);
    {
        let v = v.clone();
        s.connect_value_changed(move |s| {
            v.set_text(&texto(s.value()));
            cambio(s.value());
        });
    }
    let doble = gtk::GestureClick::new();
    doble.set_button(1);
    {
        let s = s.clone();
        doble.connect_pressed(move |_, n, _, _| {
            if n == 2 {
                s.set_value(defecto);
            }
        });
    }
    s.add_controller(doble);
    f.append(&s);
    f.append(&v);
    f
}

/// Botones grabar, escuchar la entrada, mute y solo: redondos, con el ícono y el color de los de la
/// cabecera y el mixer. En un grupo, cambian todas sus pistas (como en la cabecera y el mixer).
fn botones_rims(e: &Rc<App>, k: usize, params: &std::sync::Arc<engine::Params>) -> Caja {
    use crate::botones::Funcion as F;
    let fila = Caja::new(Orientation::Horizontal, 10);
    fila.set_halign(Align::Start);
    let campos: [(F, &str, fn(&engine::Params) -> &std::sync::atomic::AtomicBool); 4] = [
        (F::Grabar, "Armar para grabar", |p| &p.arm),
        (F::Entrada, "Escuchar la entrada", |p| &p.monitor),
        (F::Mute, "Silenciar (mute)", |p| &p.mute),
        (F::Solo, "Solo", |p| &p.solo),
    ];
    for (funcion, ayuda, campo) in campos {
        let b = gtk::ToggleButton::new();
        b.add_css_class("rims-redondo");
        b.set_tooltip_text(Some(ayuda));
        b.set_active(campo(params).load(Relaxed));
        let dibujo = gtk::DrawingArea::new();
        dibujo.set_content_width(30);
        dibujo.set_content_height(30);
        {
            let b = b.clone();
            dibujo.set_draw_func(move |_, cr, w, h| crate::botones::redondo(cr, w as f64 / 2.0, h as f64 / 2.0 - 0.5, 13.0, funcion, b.is_active()));
        }
        b.set_child(Some(&dibujo));
        let e = e.clone();
        b.connect_toggled(move |b| {
            dibujo.queue_draw();
            let v = b.is_active();
            let mut todas = e.grupo_de(k);
            if todas.is_empty() {
                todas.push(k);
            }
            for i in todas {
                if let Some(p) = e.pistas.borrow().get(i) {
                    campo(&p.params).store(v, Relaxed);
                }
            }
            e.cambios.set(true);
        });
        fila.append(&b);
    }
    fila
}

/// Números de la escala de volumen (en la posición del fader).
#[allow(dead_code)]
fn marcas_volumen() -> Vec<(f64, String)> {
    [(-144.0, "-∞"), (-24.0, "-24"), (-12.0, "-12"), (-6.0, "-6"), (0.0, "0"), (6.0, "+6")]
        .iter()
        .map(|&(db, t)| (engine::fader_pos(10f32.powf(db / 20.0)) as f64, t.to_string()))
        .collect()
}

fn refrescar(e: &Rc<App>, k: usize, c: &Caja) {
    let c = c.clone();
    let e = e.clone();
    gtk::glib::idle_add_local_once(move || llenar(&e, Some(k), &c));
}

fn db_txt(g: f32) -> String {
    if g <= 1e-6 { "−∞".into() } else { format!("{:+.1}", 20.0 * g.log10()) }
}

/// Agrega una pista bus al final (sin entrada) y devuelve su índice.
pub fn nueva_bus(e: &Rc<App>) -> usize {
    let mut pistas = e.pistas.borrow_mut();
    let n = pistas.iter().filter(|p| p.bus).count() + 1;
    let i = pistas.len();
    let mut p = nucleo::pista::Pista::nueva(format!("Bus {n}"), nucleo::pista::COLORES[(i + 5) % nucleo::pista::COLORES.len()], TipoPista::Audio, vec![]);
    p.bus = true;
    p.entrada = EntradaAudio::Ninguna;
    pistas.push(p);
    i
}

/// El inspector de la pista `k` en un panel flotante (desde la tira del mixer).
pub fn abrir(e: &Rc<App>, k: usize, sobre: &impl IsA<gtk::Widget>, x: f64, y: f64) {
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.add_css_class("panel-efectos");
    let caja = Caja::new(Orientation::Vertical, 4);
    caja.set_margin_top(8);
    caja.set_margin_bottom(8);
    caja.set_margin_start(10);
    caja.set_margin_end(10);
    caja.set_size_request(280, -1);
    llenar(e, Some(k), &caja);
    pop.set_child(Some(&caja));
    pop.connect_closed(|p| {
        let p = p.clone();
        gtk::glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
}

/// Nombre de la entrada de una pista, para mostrarla en su menú.
pub fn nombre_entrada(e: &Rc<App>, en: EntradaAudio) -> String {
    let canales = e.motor.as_ref().map_or(0, |m| m.motor.in_channels);
    entradas(canales).into_iter().find(|(o, _)| *o == en).map_or("Ninguna".into(), |(_, n)| n)
}

/// Menú para elegir la entrada de las pistas `ks` (desde la cabecera de la pista).
pub fn menu_entrada(e: &Rc<App>, sobre: &impl IsA<gtk::Widget>, x: f64, y: f64, ks: Vec<usize>) {
    use crate::menu::{Item, mostrar, opcion};
    let canales = e.motor.as_ref().map_or(0, |m| m.motor.in_channels);
    let actual = ks.first().and_then(|&k| e.pistas.borrow().get(k).map(|p| p.entrada));
    let mut items = vec![Item::Titulo("Entrada de audio".into())];
    for (o, n) in entradas(canales) {
        let (e, ks) = (e.clone(), ks.clone());
        let icono = if Some(o) == actual { "object-select-symbolic" } else { "audio-input-microphone-symbolic" };
        items.push(opcion(icono, n, "", move || {
            for &k in &ks {
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.entrada = o;
                }
            }
            e.reconstruir();
            avisar_cambio(&e);
        }));
    }
    mostrar(sobre, x, y, items);
}
