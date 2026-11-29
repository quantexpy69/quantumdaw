//! Ediciones de una región: menú de clic derecho en el arreglo y botones del inspector.
//! Normalizar (pico o LUFS), cambiar el tono y la velocidad (el audio se procesa en otro hilo),
//! invertir, duplicar, dividir en el cursor, silenciar y borrar. Todo se deshace.
use crate::App;
use gtk::prelude::*;
use gtk::glib;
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
    if let Some(t) = e.pistas.borrow_mut().get_mut(k) {
        e.quitar_clip(&mut t.clips, j);
    }
    e.region.set(None);
    listo(e, "Región borrada");
}

/// Convierte la región de audio (k, j) a MIDI en otro hilo y pone el resultado en una pista de
/// instrumento nueva (al final), en el mismo lugar. En modo ritmo, el sintetizador va como batería.
pub fn a_midi(e: &Rc<App>, k: usize, j: usize, modo: engine::a_midi::Modo) {
    let Some((c, nombre)) = region(e, k, j) else { return };
    if c.buf().is_none() {
        return;
    }
    let sr = sr(e);
    *e.aviso.borrow_mut() = Some(format!("Convirtiendo «{nombre}» a MIDI…"));
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(edicion::a_midi(&c, sr, modo, 0.5));
    });
    let e = e.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(80), move || match rx.try_recv() {
        Ok(Some(clip)) => {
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
            listo(&e, &format!("MIDI listo: {n} notas en una pista nueva (Ctrl+Z para quitarla)"));
            glib::ControlFlow::Break
        }
        Ok(None) => {
            *e.aviso.borrow_mut() = Some("No se encontraron notas en la región".into());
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
    if !es_midi {
        let s2: gtk::Widget = sobre.clone().upcast();
        items.push(opcion("audio-x-generic-symbolic", "Abrir en el editor de audio", "", move || {
            let _ = s2.activate_action("app.abrir-editor-audio", None);
        }));
        let s3: gtk::Widget = sobre.clone().upcast();
        items.push(opcion("audio-input-microphone-symbolic", "Afinar la voz…", "", move || {
            let _ = s3.activate_action("app.abrir-afinacion", None);
        }));
        items.push(opcion("view-dual-symbolic", "Separar en pistas (IA)…", "", con(Box::new(move |e| crate::separar_ui::abrir(e, k, j)))));
        // Audio a MIDI: el resultado va en una pista de instrumento nueva, alineada con la región.
        for (texto, modo) in [("Convertir a MIDI: melodía", engine::a_midi::Modo::Melodia), ("Convertir a MIDI: ritmo (batería)", engine::a_midi::Modo::Ritmo), ("Convertir a MIDI: acordes", engine::a_midi::Modo::Acordes)] {
            items.push(opcion("audio-x-generic-symbolic", texto, "", con(Box::new(move |e| a_midi(e, k, j, modo)))));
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
        items.push(opcion("media-playlist-repeat-symbolic", "Seguir el tempo de la canción", "", con(Box::new(move |e| {
            let bpm = e.bpm.get();
            procesar(e, k, j, Proceso::SeguirTempo(bpm));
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
