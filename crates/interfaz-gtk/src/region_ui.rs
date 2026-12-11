//! Ediciones de una región: menú de clic derecho en el arreglo y botones del inspector.
//! Normalizar (pico o LUFS), cambiar el tono y la velocidad (el audio se procesa en otro hilo),
//! invertir, duplicar, dividir en el cursor, silenciar y borrar. Todo se deshace.
use crate::App;
use gtk::prelude::*;
use gtk::glib;
use nucleo::edicion::{self, Proceso};
use std::{
    rc::Rc,
    sync::{Arc, mpsc},
};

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
    let Some((c, _)) = region(e, k, j) else { return };
    if c.notes().is_some() {
        let Some(nuevo) = edicion::procesar_midi(&c, p) else { return };
        e.paso(false);
        if let Some(r) = e.pistas.borrow_mut().get_mut(k).and_then(|t| t.clips.get_mut(j)) {
            *r = nuevo;
        }
        listo(e, "Región MIDI cambiada");
        return;
    }
    procesar_con(e, k, j, &format!("{p:?}"), move |c, nombre, dir, sr| edicion::procesar(c, p, nombre, dir, sr));
}

/// Procesa la región de audio (k, j) con `f` en otro hilo y la reemplaza por el resultado (un paso de
/// deshacer). Si la región cambió mientras tanto, no se aplica.
pub fn procesar_con(e: &Rc<App>, k: usize, j: usize, que: &str, f: impl FnOnce(&engine::Clip, &str, Option<&std::path::Path>, u32) -> Result<engine::Clip, String> + Send + 'static) {
    let Some((c, nombre)) = region(e, k, j) else { return };
    let (dir, sr) = (e.dir.borrow().clone(), sr(e));
    *e.aviso.borrow_mut() = Some(format!("Procesando «{nombre}»… ({que})"));
    let (tx, rx) = mpsc::channel();
    let original = c.clone();
    std::thread::spawn(move || {
        let _ = tx.send(f(&c, &nombre, dir.as_deref(), sr));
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
    if let Some(t) = e.pistas.borrow_mut().get_mut(k) {
        e.quitar_clip(&mut t.clips, j);
    }
    e.region.set(None);
    listo(e, "Región borrada");
}

/// Recuadro de «Convertir a MIDI»: modo (melodía, ritmo, acordes), sensibilidad y la vista previa de
/// las notas que se encuentran (se vuelve a analizar al cambiar algo). «Crear pista» pone el resultado
/// en una pista de instrumento nueva.
pub fn convertir_a_midi(e: &Rc<App>, k: usize, j: usize, sobre: &gtk::Widget, x: f64, y: f64) {
    use engine::a_midi::Modo;
    use std::cell::{Cell, RefCell};
    let Some((c, nombre)) = region(e, k, j) else { return };
    if c.buf().is_none() {
        return;
    }
    let srate = sr(e);
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    let caja = gtk::Box::new(gtk::Orientation::Vertical, 8);
    caja.add_css_class("inspector");
    caja.set_size_request(420, -1);
    let t = gtk::Label::new(Some(&format!("CONVERTIR A MIDI · {nombre}")));
    t.add_css_class("menu-titulo");
    t.set_xalign(0.0);
    caja.append(&t);
    let modos = gtk::DropDown::from_strings(&["Melodía (una voz)", "Ritmo (batería)", "Acordes (varias notas)"]);
    let sens = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    sens.set_value(50.0);
    sens.set_hexpand(true);
    for (texto, w) in [("Modo", modos.clone().upcast::<gtk::Widget>()), ("Sensibilidad", sens.clone().upcast())] {
        let f = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let l = gtk::Label::new(Some(texto));
        l.add_css_class("info");
        l.set_width_chars(11);
        l.set_xalign(0.0);
        w.set_hexpand(true);
        f.append(&l);
        f.append(&w);
        caja.append(&f);
    }
    // Vista previa: las notas encontradas sobre el largo de la región.
    let notas: Rc<RefCell<Vec<engine::a_midi::NotaMidi>>> = Rc::new(RefCell::new(vec![]));
    let vista = gtk::DrawingArea::new();
    vista.set_content_height(150);
    vista.set_hexpand(true);
    {
        let (notas, largo) = (notas.clone(), c.len.max(1) as f64);
        vista.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            cr.set_source_rgb(0.08, 0.08, 0.08);
            cr.rectangle(0.0, 0.0, w, h);
            let _ = cr.fill();
            let n = notas.borrow();
            if n.is_empty() {
                return;
            }
            let (lo, hi) = n.iter().fold((127u8, 0u8), |(a, b), x| (a.min(x.nota), b.max(x.nota)));
            let rango = (hi.saturating_sub(lo) as f64 + 1.0).max(12.0);
            for x in n.iter() {
                let x0 = x.inicio as f64 / largo * w;
                let x1 = (x.fin as f64 / largo * w).max(x0 + 2.0);
                let y = 6.0 + (h - 16.0) * (1.0 - (x.nota - lo) as f64 / rango);
                let v = x.vel as f64 / 127.0;
                cr.set_source_rgb(0.29 + 0.4 * v, 0.48 + 0.2 * v, 0.82);
                cr.rectangle(x0, y, x1 - x0, 4.0);
                let _ = cr.fill();
            }
        });
    }
    caja.append(&vista);
    let info = gtk::Label::new(Some("Analizando…"));
    info.add_css_class("info");
    info.set_xalign(0.0);
    caja.append(&info);
    let crear = gtk::Button::with_label("Crear pista con estas notas");
    crear.add_css_class("primario");
    crear.set_sensitive(false);
    caja.append(&crear);
    pop.set_child(Some(&caja));
    let modo_de = |d: &gtk::DropDown| match d.selected() {
        1 => Modo::Ritmo,
        2 => Modo::Acordes,
        _ => Modo::Melodia,
    };
    // Analiza en otro hilo; si mientras tanto se pidió otro análisis, el viejo se descarta.
    let turno = Rc::new(Cell::new(0u32));
    let analizar: Rc<dyn Fn()> = {
        let (c, notas, vista, info, crear, modos, sens, turno) = (c.clone(), notas.clone(), vista.clone(), info.clone(), crear.clone(), modos.clone(), sens.clone(), turno.clone());
        Rc::new(move || {
            let mio = turno.get() + 1;
            turno.set(mio);
            info.set_text("Analizando…");
            crear.set_sensitive(false);
            let (c, modo, s) = (c.clone(), modo_de(&modos), sens.value() as f32 / 100.0);
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let r = edicion::tramo(&c).map(|t| engine::a_midi::convertir(t, srate as f32, modo, s)).unwrap_or_default();
                let _ = tx.send(r);
            });
            let (notas, vista, info, crear, turno) = (notas.clone(), vista.clone(), info.clone(), crear.clone(), turno.clone());
            glib::timeout_add_local(std::time::Duration::from_millis(60), move || match rx.try_recv() {
                Ok(r) => {
                    if turno.get() == mio {
                        info.set_text(&format!("{} notas encontradas", r.len()));
                        crear.set_sensitive(!r.is_empty());
                        *notas.borrow_mut() = r;
                        vista.queue_draw();
                    }
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(_) => glib::ControlFlow::Break,
            });
        })
    };
    {
        let a = analizar.clone();
        modos.connect_selected_notify(move |_| a());
    }
    {
        // La sensibilidad vuelve a analizar al soltarla (no en cada píxel).
        let (a, espera) = (analizar.clone(), Rc::new(Cell::new(None::<glib::SourceId>)));
        sens.connect_value_changed(move |_| {
            if let Some(id) = espera.take() {
                id.remove();
            }
            let (a, e2) = (a.clone(), espera.clone());
            espera.set(Some(glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
                e2.set(None);
                a();
            })));
        });
    }
    {
        let (e, notas, modos, pop2, nombre) = (e.clone(), notas.clone(), modos.clone(), pop.clone(), nombre.clone());
        let (inicio, largo) = (c.start, c.len);
        crear.connect_clicked(move |_| {
            let n: Vec<engine::Note> = notas.borrow().iter().map(|x| engine::Note::new(x.inicio as u64, (x.fin - x.inicio).max(1) as u64, x.nota, x.vel)).collect();
            if n.is_empty() {
                return;
            }
            let clip = engine::Clip::new(engine::Source::Midi(Arc::new(n)), inicio, largo);
            poner_pista_midi(&e, k, &nombre, modo_de(&modos), clip);
            pop2.popdown();
        });
    }
    pop.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
    analizar();
}

/// Pone una región MIDI en una pista de instrumento nueva (al final), con el color y el alto de la
/// pista `k`; en modo ritmo, el sintetizador va como batería.
fn poner_pista_midi(e: &Rc<App>, k: usize, nombre: &str, modo: engine::a_midi::Modo, clip: engine::Clip) {
    let n = clip.notes().map_or(0, |n| n.len());
    e.paso(false);
    {
        let mut pistas = e.pistas.borrow_mut();
        let color = pistas.get(k).map_or(0x6DB4F2, |p| p.color);
        let sufijo = match modo {
            engine::a_midi::Modo::Melodia => "melodía",
            engine::a_midi::Modo::Ritmo => "ritmo",
            engine::a_midi::Modo::Acordes => "acordes",
        };
        let mut p = nucleo::pista::Pista::nueva(format!("{nombre} · {sufijo}"), color, nucleo::pista::TipoPista::Instrumento, vec![clip]);
        if modo == engine::a_midi::Modo::Ritmo
            && let Some(s) = &p.synth
        {
            s.kit.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        p.alto = pistas.get(k).map_or(p.alto, |q| q.alto);
        pistas.push(p);
    }
    listo(e, &format!("MIDI listo: {n} notas en una pista nueva (Ctrl+Z para quitarla)"));
}

/// MIDI a audio: toca la región con el instrumento de su pista (con o sin sus efectos) fuera del
/// tiempo real, en otro hilo, y pone el audio en una pista nueva debajo. La región MIDI queda
/// silenciada (se puede volver a activar).
pub fn midi_a_audio(e: &Rc<App>, k: usize, j: usize, con_efectos: bool) {
    let Some((c, nombre)) = region(e, k, j) else { return };
    let (Some(m), Some(params)) = (e.motor.as_ref().map(|m| m.motor.clone()), e.pistas.borrow().get(k).map(|p| p.params.clone())) else { return };
    let (dir, sr) = (e.dir.borrow().clone(), sr(e));
    // Un poco de cola para que el sonido se apague (sin pisar la región siguiente de la pista).
    let siguiente = e.pistas.borrow().get(k).and_then(|p| p.clips.iter().filter(|o| o.start >= c.end()).map(|o| o.start).min());
    let fin = (c.end() + sr as u64 * 2).min(siguiente.unwrap_or(u64::MAX)).max(c.end());
    let inicio = c.start;
    *e.aviso.borrow_mut() = Some(format!("Pasando «{nombre}» a audio…"));
    let (tx, rx) = mpsc::channel();
    let base = format!("{nombre} audio");
    std::thread::spawn(move || {
        let crudo = if con_efectos { m.bounce_prefader(inicio, fin, &params) } else { m.bounce_prefx(inicio, fin, &params) };
        let mut audio: Vec<[f32; 2]> = crudo.chunks_exact(2).map(|f| [f[0], f[1]]).collect();
        // Sin el silencio del final.
        let ultimo = audio.iter().rposition(|f| f[0].abs().max(f[1].abs()) > 1e-4).map_or(0, |i| i + 1);
        audio.truncate(ultimo.max((c.len as usize).min(audio.len())));
        let _ = tx.send(if audio.iter().any(|f| f[0] != 0.0 || f[1] != 0.0) { edicion::region_de_audio(audio, inicio, &base, dir.as_deref(), sr) } else { Err("el instrumento no sonó (¿la pista no tiene instrumento?)".into()) });
    });
    let e = e.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(80), move || match rx.try_recv() {
        Ok(Ok(clip)) => {
            e.paso(false);
            {
                let mut pistas = e.pistas.borrow_mut();
                let (color, alto, nom) = pistas.get(k).map_or((0x6DB4F2, nucleo::pista::ALTO_PISTA, nombre.clone()), |p| (p.color, p.alto, p.nombre.clone()));
                let mut p = nucleo::pista::Pista::nueva(format!("{nom} · audio"), color, nucleo::pista::TipoPista::Audio, vec![clip]);
                p.alto = alto;
                if let Some(r) = pistas.get_mut(k).and_then(|t| t.clips.get_mut(j)) {
                    r.gain = 0.0;
                }
                let donde = (k + 1).min(pistas.len());
                pistas.insert(donde, p);
            }
            listo(&e, "MIDI pasado a audio en una pista nueva; la región MIDI quedó silenciada (Ctrl+Z para deshacer)");
            glib::ControlFlow::Break
        }
        Ok(Err(m)) => {
            *e.aviso.borrow_mut() = Some(format!("No se pudo pasar a audio: {m}"));
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(_) => glib::ControlFlow::Break,
    });
}

/// Escucha la región sola por el canal de escucha (Detener la corta). Las de audio suenan al
/// momento; las MIDI se tocan primero con su instrumento en otro hilo.
pub fn escuchar_sola(e: &Rc<App>, k: usize, j: usize) {
    let Some((c, nombre)) = region(e, k, j) else { return };
    let Some(m) = e.motor.as_ref().map(|m| m.motor.clone()) else { return };
    let poner = |m: &Arc<engine::Engine>, audio: Vec<[f32; 2]>| {
        m.preview_loop.store(false, std::sync::atomic::Ordering::Relaxed);
        m.preview_pos.store(0, std::sync::atomic::Ordering::Relaxed);
        m.preview.store(Some(Arc::new(audio)));
    };
    if let Some(b) = c.buf() {
        let (a, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
        let g = c.gain.max(0.0);
        poner(&m, b.frames[a..z].iter().map(|f| [f[0] * g, f[1] * g]).collect());
        *e.aviso.borrow_mut() = Some(format!("Escuchando «{nombre}» sola (Detener para cortar)"));
        return;
    }
    let Some(params) = e.pistas.borrow().get(k).map(|p| p.params.clone()) else { return };
    *e.aviso.borrow_mut() = Some(format!("Preparando «{nombre}» para escucharla…"));
    let (tx, rx) = mpsc::channel();
    let m2 = m.clone();
    std::thread::spawn(move || {
        let crudo = m2.bounce_prefader(c.start, c.end() + 24_000, &params);
        let _ = tx.send(crudo.chunks_exact(2).map(|f| [f[0], f[1]]).collect::<Vec<_>>());
    });
    let e = e.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(60), move || match rx.try_recv() {
        Ok(audio) => {
            poner(&m, audio);
            *e.aviso.borrow_mut() = Some(format!("Escuchando «{nombre}» sola (Detener para cortar)"));
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(_) => glib::ControlFlow::Break,
    });
}

/// Menú de la región (clic derecho), apuntando a (x, y) de `sobre`.
pub fn menu(e: &Rc<App>, k: usize, j: usize, sobre: &impl IsA<gtk::Widget>, x: f64, y: f64) {
    use crate::menu::{Item, mostrar, opcion};
    let Some((c, nombre)) = region(e, k, j) else { return };
    let es_midi = c.notes().is_some();
    let con = |f: Box<dyn Fn(&Rc<App>)>| {
        let e = e.clone();
        move || f(&e)
    };
    let mut items = vec![Item::Titulo(nombre.to_uppercase())];
    items.push(opcion("media-playback-start-symbolic", "Escuchar sola (vista previa)", "", con(Box::new(move |e| escuchar_sola(e, k, j)))));
    if es_midi {
        items.push(opcion("audio-x-generic-symbolic", "Convertir a audio (con los efectos de la pista)", "", con(Box::new(move |e| midi_a_audio(e, k, j, true)))));
        items.push(opcion("audio-x-generic-symbolic", "Convertir a audio (solo el instrumento)", "", con(Box::new(move |e| midi_a_audio(e, k, j, false)))));
        items.push(Item::Separador);
    }
    if !es_midi {
        let s2: gtk::Widget = sobre.clone().upcast();
        items.push(opcion("audio-x-generic-symbolic", "Abrir en el editor de audio", "", move || {
            let _ = s2.activate_action("app.abrir-editor-audio", None);
        }));
        let s3: gtk::Widget = sobre.clone().upcast();
        items.push(opcion("audio-input-microphone-symbolic", "Matizar la voz…", "", move || {
            let _ = s3.activate_action("app.abrir-afinacion", None);
        }));
        items.push(opcion("view-dual-symbolic", "Separar en pistas (IA)…", "", con(Box::new(move |e| crate::separar_ui::abrir(e, k, j)))));
        // Audio a MIDI: un recuadro con el modo, la sensibilidad y la vista previa de las notas; el
        // resultado va en una pista de instrumento nueva, alineada con la región.
        {
            let s4: gtk::Widget = sobre.clone().upcast();
            items.push(opcion("audio-x-generic-symbolic", "Convertir a MIDI…", "", con(Box::new(move |e| convertir_a_midi(e, k, j, &s4, x, y)))));
        }
        items.push(Item::Separador);
        items.push(opcion("audio-volume-high-symbolic", "Normalizar a −1 dBFS (pico)", "", con(Box::new(move |e| normalizar(e, k, j, None)))));
        items.push(opcion("audio-volume-medium-symbolic", "Normalizar a −14 LUFS", "", con(Box::new(move |e| normalizar(e, k, j, Some(-14.0))))));
        items.push(opcion("audio-volume-low-symbolic", "Normalizar a −23 LUFS (broadcast)", "", con(Box::new(move |e| normalizar(e, k, j, Some(-23.0))))));
    }
    items.push(Item::Separador);
    items.push(opcion("go-up-symbolic", "Subir un semitono", "", con(Box::new(move |e| procesar(e, k, j, Proceso::Tono(1.0))))));
    items.push(opcion("go-down-symbolic", "Bajar un semitono", "", con(Box::new(move |e| procesar(e, k, j, Proceso::Tono(-1.0))))));
    items.push(opcion("go-top-symbolic", "Subir una octava", "", con(Box::new(move |e| procesar(e, k, j, Proceso::Tono(12.0))))));
    items.push(opcion("go-bottom-symbolic", "Bajar una octava", "", con(Box::new(move |e| procesar(e, k, j, Proceso::Tono(-12.0))))));
    items.push(opcion("media-seek-backward-symbolic", "Mitad de velocidad (sin cambiar el tono)", "", con(Box::new(move |e| procesar(e, k, j, Proceso::Velocidad(50.0))))));
    items.push(opcion("media-seek-forward-symbolic", "Doble de velocidad (sin cambiar el tono)", "", con(Box::new(move |e| procesar(e, k, j, Proceso::Velocidad(200.0))))));
    if !es_midi {
        // Tiempo por partes: los ataques a la rejilla (cada tramo se estira solo) o todo al tempo.
        for (texto, fuerza) in [("Cuantizar el audio a la rejilla", 1.0f32), ("Cuantizar el audio (suave, 50 %)", 0.5)] {
            items.push(opcion("view-grid-symbolic", texto, "", con(Box::new(move |e| {
                let Some(c) = e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return };
                let s = sr(e) as f64;
                let (n, d) = e.metrica.get();
                let negra = s * 60.0 / e.bpm.get().max(1.0) as f64;
                let grilla = match e.rejilla.get() {
                    1 => negra * 4.0 / d.max(1) as f64 * n as f64,
                    v => negra * 4.0 / v.max(1) as f64,
                };
                procesar(e, k, j, Proceso::Cuantizar { grilla: grilla.round() as u64, inicio: c.start, fuerza });
            }))));
        }
        items.push(opcion("media-playlist-repeat-symbolic", "Seguir el tempo de la canción (con sus cambios)", "", con(Box::new(move |e| {
            // El mapa de tempo de la canción (con un solo tempo, es ese).
            let mapa: Vec<(u64, f32)> = e.motor.as_ref().map_or_else(|| vec![(0, e.bpm.get())], |m| m.motor.tempo.load().as_ref().clone());
            procesar_con(e, k, j, "seguir el tempo", move |c, nombre, dir, sr| edicion::seguir_mapa(c, &mapa, nombre, dir, sr));
        }))));
    }
    items.push(Item::Separador);
    items.push(opcion("edit-copy-symbolic", "Duplicar", "", con(Box::new(move |e| duplicar(e, k, j)))));
    items.push(opcion("edit-cut-symbolic", "Dividir en el cursor", "", con(Box::new(move |e| dividir(e, k, j)))));
    if !es_midi {
        items.push(opcion("object-flip-horizontal-symbolic", "Invertir (al revés)", "", con(Box::new(move |e| procesar(e, k, j, Proceso::Invertir)))));
    }
    items.push(opcion("audio-volume-muted-symbolic", if c.gain > 0.0 { "Silenciar" } else { "Activar" }, "", con(Box::new(move |e| silenciar(e, k, j)))));
    items.push(opcion("user-trash-symbolic", "Borrar", "Supr", con(Box::new(move |e| borrar(e, k, j)))));
    mostrar(sobre, x, y, items);
}
