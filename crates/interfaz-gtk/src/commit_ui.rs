//! Commit y Bounce de pistas: pasan a audio las pistas elegidas en otro hilo y ponen el resultado
//! en una pista de audio nueva debajo de cada una.
//! - **Commit**: el instrumento y los inserts quedan grabados; la pista nueva conserva el volumen,
//!   el panorama, la salida y los envíos, y la original queda desactivada (se puede activar).
//! - **Bounce**: todo, también el volumen y el panorama; la pista nueva sale al master en 0 dB y la
//!   original queda silenciada.
use crate::App;
use std::{rc::Rc, sync::mpsc};

#[derive(Clone, Copy, PartialEq)]
pub enum Modo {
    Commit,
    Bounce,
}

/// Commit o Bounce de las pistas elegidas (o de la elegida).
pub fn procesar(e: &Rc<App>, modo: Modo) {
    use nucleo::pista::TipoPista;
    let Some(m) = e.motor.as_ref().map(|m| m.motor.clone()) else { return };
    let sr = m.sample_rate;
    let cola = sr as u64 * 2;
    // Hasta dónde llega la canción (para los buses, que no tienen regiones propias).
    let fin_cancion = e.pistas.borrow().iter().flat_map(|p| p.clips.iter().map(|c| c.end())).max().unwrap_or(0);
    let trabajos: Vec<(usize, String, std::sync::Arc<engine::Params>, u64, u64)> = {
        let pistas = e.pistas.borrow();
        e.marcadas()
            .into_iter()
            .filter_map(|k| {
                let p = pistas.get(k)?;
                if p.tipo == TipoPista::Video || p.desactivada {
                    return None;
                }
                let (a, z) = if p.clips.is_empty() { (0, fin_cancion) } else { (p.clips.iter().map(|c| c.start).min()?, p.clips.iter().map(|c| c.end()).max()?) };
                (z > a).then(|| (k, p.nombre.clone(), p.params.clone(), a, z))
            })
            .collect()
    };
    if trabajos.is_empty() {
        *e.aviso.borrow_mut() = Some("Elige una pista con regiones (o un bus) para pasarla a audio".into());
        return;
    }
    let verbo = if modo == Modo::Commit { "Commit" } else { "Bounce" };
    *e.aviso.borrow_mut() = Some(format!("{verbo} de {} pista(s)…", trabajos.len()));
    let dir = e.dir.borrow().clone();
    let (tx, rx) = mpsc::channel();
    let lista: Vec<(usize, std::sync::Arc<engine::Params>, u64, u64, String)> = trabajos.iter().map(|t| (t.0, t.2.clone(), t.3, t.4, t.1.clone())).collect();
    std::thread::spawn(move || {
        let mut hechos = vec![];
        for (k, params, a, z, nombre) in lista {
            let crudo = match modo {
                Modo::Commit => m.bounce_prefader(a, z + cola, &params),
                Modo::Bounce => m.bounce_stem(a, z + cola, std::slice::from_ref(&params), false),
            };
            let mut audio: Vec<[f32; 2]> = crudo.chunks_exact(2).map(|f| [f[0], f[1]]).collect();
            // Sin el silencio del final (pero nunca antes del final de la última región).
            let ultimo = audio.iter().rposition(|f| f[0].abs().max(f[1].abs()) > 1e-4).map_or(0, |i| i + 1);
            audio.truncate(ultimo.max(((z - a) as usize).min(audio.len())));
            let r = if audio.iter().any(|f| f[0] != 0.0 || f[1] != 0.0) {
                nucleo::edicion::region_de_audio(audio, a, &format!("{nombre} {}", if modo == Modo::Commit { "commit" } else { "bounce" }), dir.as_deref(), sr)
            } else {
                Err(format!("«{nombre}» no sonó"))
            };
            hechos.push((k, r));
        }
        let _ = tx.send(hechos);
    });
    let e = e.clone();
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(80), move || match rx.try_recv() {
        Ok(mut hechos) => {
            e.paso(false);
            let mut errores = vec![];
            let mut n = 0;
            // De abajo hacia arriba: así los índices de las que faltan no cambian.
            hechos.sort_by_key(|h| std::cmp::Reverse(h.0));
            for (k, r) in hechos {
                match r {
                    Ok(clip) => {
                        insertar(&e, k, clip, modo);
                        n += 1;
                    }
                    Err(m) => errores.push(m),
                }
            }
            let mut t = match modo {
                Modo::Commit => format!("Commit hecho: {n} pista(s) nueva(s) con el instrumento y los inserts grabados; las originales quedaron desactivadas"),
                Modo::Bounce => format!("Bounce hecho: {n} pista(s) nueva(s) con todo el procesamiento; las originales quedaron silenciadas"),
            };
            if !errores.is_empty() {
                t = format!("{t} · {}", errores.join(" · "));
            }
            crate::region_ui::listo(&e, &t);
            gtk::glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
        Err(_) => gtk::glib::ControlFlow::Break,
    });
}

/// La pista nueva con el audio, justo debajo de la `k` (los índices de salidas y envíos de las
/// demás se corrigen al moverla).
fn insertar(e: &App, k: usize, clip: engine::Clip, modo: Modo) {
    use std::sync::atomic::Ordering::Relaxed;
    let mut pistas = e.pistas.borrow_mut();
    let Some(o) = pistas.get(k) else { return };
    let sufijo = if modo == Modo::Commit { "commit" } else { "bounce" };
    let mut p = nucleo::pista::Pista::nueva(format!("{} ({sufijo})", o.nombre), o.color, nucleo::pista::TipoPista::Audio, vec![clip]);
    p.alto = o.alto;
    p.icono = o.icono.clone();
    p.grupo = o.grupo;
    p.carpeta = o.carpeta;
    if modo == Modo::Commit {
        // Lo que va después de los inserts sigue igual: fader, panorama, salida, envíos, VCA.
        p.params.gain.set(o.params.gain.get());
        p.params.pan.set(o.params.pan.get());
        p.salida = o.salida;
        p.envios = o.envios.clone();
        p.envios_modo = o.envios_modo.clone();
        p.vca = o.vca;
        p.vol_auto = o.vol_auto.clone();
        p.pan_auto = o.pan_auto.clone();
    }
    let n = pistas.len();
    pistas.push(p);
    nucleo::pista::mover_pistas(&mut pistas, &[n], k + 1);
    if let Some(o) = pistas.get_mut(k) {
        match modo {
            Modo::Commit => {
                o.desactivada = true;
                o.params.mute.store(true, Relaxed);
            }
            Modo::Bounce => o.params.mute.store(true, Relaxed),
        }
    }
}
