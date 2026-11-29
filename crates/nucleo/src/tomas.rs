//! Tomas y playlists de una pista, sin interfaz.
//!
//! - **Tomas:** cada grabación encima de algo guarda una toma (ver `grabacion::colocar_tomas`). Con
//!   `usar` se lleva a la pista un tramo de una toma (o la toma entera): así se arma la versión final
//!   (comping) con lo mejor de cada una. Las uniones son bordes de regiones normales y se mueven
//!   recortando. `aplanar` olvida las tomas y deja la pista como está.
//! - **Playlists:** versiones completas de las regiones de la pista, con nombre; una está activa.
use crate::grabacion::vaciar_tramo;
use crate::pista::Pista;
use engine::Clip;

/// Lleva a la pista el tramo `[a, b)` de la toma `t` (lo que había ahí se reemplaza). Los bordes
/// llevan fundidos de `fundido` frames para que las uniones no hagan clic. Devuelve si cambió algo.
pub fn usar(p: &mut Pista, t: usize, a: u64, b: u64, fundido: u64) -> bool {
    let Some(toma) = p.tomas.get(t) else { return false };
    let trozos: Vec<Clip> = toma
        .iter()
        .filter(|c| c.end() > a && c.start < b)
        .map(|c| {
            let (ia, ib) = (a.max(c.start), b.min(c.end()));
            let mut n = c.clone();
            // Las notas MIDI son relativas al origen: alcanza con mover el offset igual que el audio.
            n.offset += ia - c.start;
            n.start = ia;
            n.len = ib - ia;
            n.fade_in = if ia > c.start { fundido.min(n.len / 2) } else { c.fade_in };
            n.fade_out = if ib < c.end() { fundido.min(n.len / 2) } else { c.fade_out };
            n
        })
        .collect();
    if trozos.is_empty() {
        return false;
    }
    for c in &trozos {
        vaciar_tramo(p, c.start, c.end());
        for o in p.clips.iter_mut() {
            if o.end() == c.start {
                o.fade_out = o.fade_out.max(fundido.min(o.len / 2));
            }
            if o.start == c.end() {
                o.fade_in = o.fade_in.max(fundido.min(o.len / 2));
            }
        }
    }
    p.clips.extend(trozos);
    p.clips.sort_by_key(|c| c.start);
    true
}

/// La toma `t` entera.
pub fn usar_entera(p: &mut Pista, t: usize, fundido: u64) -> bool {
    let Some(toma) = p.tomas.get(t) else { return false };
    let (a, b) = (toma.iter().map(|c| c.start).min().unwrap_or(0), toma.iter().map(|c| c.end()).max().unwrap_or(0));
    usar(p, t, a, b, fundido)
}

/// ¿El tramo `[a, b)` de la pista sale de esta región de una toma? (mismo material, mismo lugar).
pub fn en_uso(p: &Pista, c: &Clip) -> Vec<(u64, u64)> {
    let mismo = |x: &Clip| match (x.buf(), c.buf(), x.notes(), c.notes()) {
        (Some(a), Some(b), _, _) => std::sync::Arc::ptr_eq(a, b),
        (_, _, Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
        _ => false,
    };
    p.clips
        .iter()
        .filter(|x| mismo(x) && x.origin() == c.origin())
        .filter_map(|x| {
            let (a, b) = (x.start.max(c.start), x.end().min(c.end()));
            (b > a).then_some((a, b))
        })
        .collect()
}

/// Borra la toma `t` (lo que la pista ya usa de ella se queda en la pista). Sin tomas, se ocultan
/// los carriles.
pub fn borrar(p: &mut Pista, t: usize) -> bool {
    if t >= p.tomas.len() {
        return false;
    }
    p.tomas.remove(t);
    if p.tomas.is_empty() {
        p.tomas_visibles = false;
    }
    true
}

/// Borra las tomas de las que la pista no usa nada. Devuelve cuántas borró.
pub fn borrar_sin_usar(p: &mut Pista) -> usize {
    let antes = p.tomas.len();
    let usadas: Vec<bool> = p.tomas.iter().map(|toma| toma.iter().any(|c| !en_uso(p, c).is_empty())).collect();
    let mut i = 0;
    p.tomas.retain(|_| {
        i += 1;
        usadas[i - 1]
    });
    if p.tomas.is_empty() {
        p.tomas_visibles = false;
    }
    antes - p.tomas.len()
}

/// Olvida las tomas: la pista queda con lo que tiene (la versión final).
pub fn aplanar(p: &mut Pista) {
    p.tomas.clear();
    p.tomas_visibles = false;
}

/// Un nombre que no use otra playlist: «base», «base 2», «base 3»…
fn nombre_libre(p: &Pista, base: &str) -> String {
    let usado = |n: &str| p.playlist == n || p.playlists.iter().any(|(x, _)| x == n);
    if !usado(base) {
        return base.to_string();
    }
    (2..).map(|k| format!("{base} {k}")).find(|n| !usado(n)).unwrap()
}

/// Guarda la playlist activa y deja activa una nueva: vacía o (con `copiar`) con las mismas regiones.
pub fn nueva_playlist(p: &mut Pista, copiar: bool) -> String {
    let nombre = nombre_libre(p, &if copiar { format!("{} copia", p.playlist) } else { "Playlist".to_string() });
    let clips = if copiar { p.clips.clone() } else { vec![] };
    let actual = std::mem::replace(&mut p.clips, clips);
    let viejo = std::mem::replace(&mut p.playlist, nombre.clone());
    p.playlists.push((viejo, actual));
    nombre
}

/// Pasa a la playlist `nombre` (la activa queda guardada). Devuelve si existía.
pub fn cambiar_playlist(p: &mut Pista, nombre: &str) -> bool {
    let Some(i) = p.playlists.iter().position(|(n, _)| n == nombre) else { return false };
    let (n, clips) = p.playlists.remove(i);
    let actual = std::mem::replace(&mut p.clips, clips);
    let viejo = std::mem::replace(&mut p.playlist, n);
    p.playlists.insert(i, (viejo, actual));
    true
}

/// Cambia el nombre de la playlist activa (si no lo usa otra).
pub fn renombrar_playlist(p: &mut Pista, nombre: &str) -> bool {
    let nombre = nombre.trim();
    if nombre.is_empty() || p.playlists.iter().any(|(n, _)| n == nombre) {
        return false;
    }
    p.playlist = nombre.to_string();
    true
}

/// Borra la playlist activa y pasa a la anterior guardada. Si es la única, no hace nada.
pub fn borrar_playlist(p: &mut Pista) -> bool {
    let Some((n, clips)) = p.playlists.pop() else { return false };
    p.playlist = n;
    p.clips = clips;
    true
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::pista::TipoPista;
    use engine::AudioBuf;

    fn pista_con_tomas() -> Pista {
        let a = AudioBuf::new("a".into(), vec![[0.1; 2]; 10_000]);
        let b = AudioBuf::new("b".into(), vec![[0.2; 2]; 10_000]);
        let mut p = Pista::nueva("Voz".into(), 0, TipoPista::Audio, vec![Clip::audio(b.clone(), 0)]);
        p.tomas = vec![vec![Clip::audio(a, 0)], vec![Clip::audio(b, 0)]];
        p
    }

    #[test]
    fn usar_un_tramo_de_otra_toma() {
        let mut p = pista_con_tomas();
        assert!(usar(&mut p, 0, 2_000, 5_000, 50));
        let tramos: Vec<(u64, u64, u64, &str)> = p.clips.iter().map(|c| (c.start, c.end(), c.offset, c.buf().unwrap().file.as_str())).collect();
        assert_eq!(tramos, vec![(0, 2_000, 0, "b"), (2_000, 5_000, 2_000, "a"), (5_000, 10_000, 5_000, "b")]);
        assert_eq!((p.clips[0].fade_out, p.clips[1].fade_in, p.clips[1].fade_out, p.clips[2].fade_in), (50, 50, 50, 50));
        // La toma 0 está en uso justo en ese tramo.
        assert_eq!(en_uso(&p, &p.tomas[0][0].clone()), vec![(2_000, 5_000)]);
        assert!(usar_entera(&mut p, 0, 0));
        assert_eq!(p.clips.len(), 1);
        aplanar(&mut p);
        assert!(p.tomas.is_empty());
    }

    #[test]
    fn borrar_tomas() {
        let mut p = pista_con_tomas();
        p.tomas_visibles = true;
        // La pista usa la toma 1 (mismo audio «b»): se borra solo la 0.
        assert_eq!(borrar_sin_usar(&mut p), 1);
        assert_eq!(p.tomas.len(), 1);
        assert!(borrar(&mut p, 0));
        assert!(!borrar(&mut p, 0));
        assert!(p.tomas.is_empty() && !p.tomas_visibles);
        assert_eq!(p.clips.len(), 1, "lo que la pista usaba se queda");
    }

    #[test]
    fn playlists_van_y_vuelven() {
        let mut p = pista_con_tomas();
        let antes = p.clips.len();
        let n = nueva_playlist(&mut p, false);
        assert_eq!((n.as_str(), p.clips.len()), ("Playlist", 0));
        assert!(cambiar_playlist(&mut p, "Principal"));
        assert_eq!((p.playlist.as_str(), p.clips.len()), ("Principal", antes));
        let c = nueva_playlist(&mut p, true);
        assert_eq!((c.as_str(), p.clips.len()), ("Principal copia", antes));
        assert!(renombrar_playlist(&mut p, "Coro doble"));
        assert!(!renombrar_playlist(&mut p, "Principal"));
        assert!(borrar_playlist(&mut p));
        assert_eq!(p.playlists.len(), 1);
    }
}
