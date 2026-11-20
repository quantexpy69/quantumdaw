//! Ediciones de una región: menú de clic derecho en el arreglo y botones del inspector.
//! Normalizar (pico o LUFS), cambiar el tono y la velocidad (el audio se procesa en otro hilo),
//! invertir, duplicar, dividir en el cursor, silenciar y borrar. Todo se deshace.
use crate::App;
use gtk::prelude::*;
use gtk::{Box as Caja, Button, Label, Orientation, glib};
use nucleo::edicion::{self, Proceso};
use std::{rc::Rc, sync::mpsc};

fn sr(e: &App) -> u32 {
    e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate)
}

/// Tras cambiar regiones: rehacer el grafo, marcar cambios y redibujar.
pub fn listo(e: &App, aviso: &str) {
    e.cambios.set(true);
    e.reconstruir();
    let f = e.al_cambiar.borrow().clone();
    if let Some(f) = f {
        f();
    }
    *e.aviso.borrow_mut() = Some(aviso.to_string());
}

fn region(e: &App, k: usize, j: usize) -> Option<(engine::Clip, String)> {
    let pistas = e.pistas.borrow();
    let p = pistas.get(k)?;
    Some((p.clips.get(j)?.clone(), p.nombre.clone()))
}

/// Normaliza por ganancia (no destructivo): `lufs` = None → pico a −1 dBFS.
pub fn normalizar(e: &Rc<App>, k: usize, j: usize, lufs: Option<f32>) {
    let Some((c, _)) = region(e, k, j) else { return };
    let g = match lufs {
        Some(l) => edicion::normalizar_lufs(&c, l, sr(e)),
        None => edicion::normalizar_pico(&c, -1.0),
    };
    let Some(g) = g else {
        *e.aviso.borrow_mut() = Some("La región está en silencio (o no es de audio): no se puede normalizar".into());
        return;
    };
    e.paso(false);
    if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
        c.gain = g.min(31.6);
    }
    listo(e, &match lufs {
        Some(l) => format!("Región normalizada a {l:.0} LUFS ({:+.1} dB)", 20.0 * g.log10()),
        None => format!("Región normalizada a −1 dBFS de pico ({:+.1} dB)", 20.0 * g.log10()),
    });
}

/// Tono, velocidad o invertir. Las regiones MIDI cambian al momento; las de audio en otro hilo.
pub fn procesar(e: &Rc<App>, k: usize, j: usize, p: Proceso) {
    let Some((c, nombre)) = region(e, k, j) else { return };
    if c.notes().is_some() {
        let Some(nuevo) = edicion::procesar_midi(&c, p) else { return };
        e.paso(false);
        if let Some(r) = e.pistas.borrow_mut().get_mut(k).and_then(|t| t.clips.get_mut(j)) {
            *r = nuevo;
        }
        listo(e, "Región MIDI cambiada");
        return;
    }
    let (dir, sr) = (e.dir.borrow().clone(), sr(e));
    *e.aviso.borrow_mut() = Some(format!("Procesando «{nombre}»… ({p:?})"));
    let (tx, rx) = mpsc::channel();
    let original = c.clone();
    std::thread::spawn(move || {
        let _ = tx.send(edicion::procesar(&c, p, &nombre, dir.as_deref(), sr));
    });
    let e = e.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(80), move || match rx.try_recv() {
        Ok(Ok(nuevo)) => {
            // La región puede haberse movido mientras tanto: se busca por su posición original.
            let lugar = e.pistas.borrow().get(k).and_then(|t| t.clips.iter().position(|x| x.start == original.start && x.len == original.len && x.offset == original.offset));
            match lugar {
                Some(j) => {
                    e.paso(false);
                    if let Some(r) = e.pistas.borrow_mut().get_mut(k).and_then(|t| t.clips.get_mut(j)) {
                        *r = nuevo;
                    }
                    listo(&e, "Listo: la región se procesó (Ctrl+Z para volver)");
                }
                None => *e.aviso.borrow_mut() = Some("La región cambió mientras se procesaba: no se aplicó".into()),
            }
            glib::ControlFlow::Break
        }
        Ok(Err(t)) => {
            *e.aviso.borrow_mut() = Some(format!("No se pudo procesar: {t}"));
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(_) => glib::ControlFlow::Break,
    });
}

/// Duplica la región justo después de ella.
pub fn duplicar(e: &Rc<App>, k: usize, j: usize) {
    let Some((c, _)) = region(e, k, j) else { return };
    e.paso(false);
    let copia = engine::Clip { start: c.start + c.len, ..c };
    if let Some(t) = e.pistas.borrow_mut().get_mut(k) {
        t.clips.push(copia);
        t.clips.sort_by_key(|x| x.start);
    }
    listo(e, "Región duplicada");
}

/// Divide la región en el cursor de reproducción.
pub fn dividir(e: &Rc<App>, k: usize, j: usize) {
    let Some((c, _)) = region(e, k, j) else { return };
    let Some(corte) = e.motor.as_ref().map(|m| m.motor.pos.load(std::sync::atomic::Ordering::Relaxed)) else { return };
    if corte <= c.start || corte >= c.start + c.len {
        *e.aviso.borrow_mut() = Some("Pon el cursor dentro de la región para dividirla".into());
        return;
    }
    e.paso(false);
    let d = corte - c.start;
    let izquierda = engine::Clip { len: d, fade_out: 0, ..c.clone() };
    let derecha = engine::Clip { start: corte, offset: c.offset + d, len: c.len - d, fade_in: 0, ..c };
    if let Some(t) = e.pistas.borrow_mut().get_mut(k) {
        t.clips[j] = izquierda;
        t.clips.insert(j + 1, derecha);
    }
    listo(e, "Región dividida en el cursor");
}

pub fn silenciar(e: &Rc<App>, k: usize, j: usize) {
    e.paso(false);
    if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
        c.gain = if c.gain > 0.0 { 0.0 } else { 1.0 };
    }
    listo(e, "Región silenciada / activada");
}

pub fn borrar(e: &Rc<App>, k: usize, j: usize) {
    e.paso(false);
    if let Some(t) = e.pistas.borrow_mut().get_mut(k)
        && j < t.clips.len()
    {
        t.clips.remove(j);
    }
    e.region.set(None);
    listo(e, "Región borrada");
}

/// Menú de la región (clic derecho), apuntando a (x, y) de `sobre`.
pub fn menu(e: &Rc<App>, k: usize, j: usize, sobre: &impl IsA<gtk::Widget>, x: f64, y: f64) {
    let Some((c, _)) = region(e, k, j) else { return };
    let es_midi = c.notes().is_some();
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.set_has_arrow(false);
    pop.add_css_class("menu-region");
    let caja = Caja::new(Orientation::Vertical, 1);
    caja.set_margin_top(6);
    caja.set_margin_bottom(6);
    caja.set_margin_start(6);
    caja.set_margin_end(6);
    let seccion = |t: &str| {
        let l = Label::new(Some(t));
        l.add_css_class("leyenda");
        l.set_xalign(0.0);
        l.set_margin_top(4);
        l.set_margin_start(6);
        l
    };
    type Accion = Box<dyn Fn(&Rc<App>)>;
    let mut items: Vec<(Option<&str>, &str, Accion)> = vec![];
    if !es_midi {
        items.push((Some("NIVEL"), "Normalizar a −1 dBFS (pico)", Box::new(move |e| normalizar(e, k, j, None))));
        items.push((None, "Normalizar a −14 LUFS", Box::new(move |e| normalizar(e, k, j, Some(-14.0)))));
        items.push((None, "Normalizar a −23 LUFS (broadcast)", Box::new(move |e| normalizar(e, k, j, Some(-23.0)))));
    }
    items.push((Some("TONO"), "Subir un semitono", Box::new(move |e| procesar(e, k, j, Proceso::Tono(1.0)))));
    items.push((None, "Bajar un semitono", Box::new(move |e| procesar(e, k, j, Proceso::Tono(-1.0)))));
    items.push((None, "Subir una octava", Box::new(move |e| procesar(e, k, j, Proceso::Tono(12.0)))));
    items.push((None, "Bajar una octava", Box::new(move |e| procesar(e, k, j, Proceso::Tono(-12.0)))));
    items.push((Some("VELOCIDAD (sin cambiar el tono)"), "Mitad de velocidad (50 %)", Box::new(move |e| procesar(e, k, j, Proceso::Velocidad(50.0)))));
    items.push((None, "Doble de velocidad (200 %)", Box::new(move |e| procesar(e, k, j, Proceso::Velocidad(200.0)))));
    items.push((Some("EDITAR"), "Duplicar", Box::new(move |e| duplicar(e, k, j))));
    items.push((None, "Dividir en el cursor", Box::new(move |e| dividir(e, k, j))));
    if !es_midi {
        items.push((None, "Invertir (al revés)", Box::new(move |e| procesar(e, k, j, Proceso::Invertir))));
    }
    items.push((None, if c.gain > 0.0 { "Silenciar" } else { "Activar" }, Box::new(move |e| silenciar(e, k, j))));
    items.push((None, "Borrar", Box::new(move |e| borrar(e, k, j))));
    for (sec, t, f) in items {
        if let Some(s) = sec {
            caja.append(&seccion(s));
        }
        let b = Button::with_label(t);
        b.add_css_class("fila-cancion");
        if let Some(l) = b.child().and_downcast::<Label>() {
            l.set_xalign(0.0);
        }
        let (e, pop2) = (e.clone(), pop.clone());
        b.connect_clicked(move |_| {
            pop2.popdown();
            f(&e);
        });
        caja.append(&b);
    }
    pop.set_child(Some(&caja));
    pop.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
}
