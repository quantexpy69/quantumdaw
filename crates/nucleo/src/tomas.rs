//! Tomas y playlists de una pista, sin interfaz.
//!
//! - **Tomas:** cada grabación encima de algo guarda una toma (ver `grabacion::colocar_tomas`). Con
//!   `usar` se lleva a la pista un tramo de una toma (o la toma entera): así se arma la versión final
//!   (comping) con lo mejor de cada una. Las uniones son bordes de regiones normales y se mueven
//!   recortando. `aplanar` olvida las tomas y deja la pista como está.
//!   Lo que se corta o se borra en la pista (`cortar`, `borrar_tramo`, `borrar_region`) se corta o se
//!   borra también en la toma que suena ahí, y al revés: lo que se hace en la toma que suena llega a
//!   la pista. Las demás tomas no se tocan.
//! - **Playlists:** versiones completas de las regiones de la pista, con nombre; una está activa.
use crate::grabacion::vaciar_tramo;
use crate::pista::{Pista, TipoPista};
use engine::Clip;

/// La parte de la región que cae en `[a, b)` (las notas MIDI son relativas al origen: alcanza con
/// mover el offset igual que el audio). Los bordes nuevos quedan sin fundido.
pub fn recorte(c: &Clip, a: u64, b: u64) -> Option<Clip> {
    let (ia, ib) = (a.max(c.start), b.min(c.end()));
    (ib > ia).then(|| Clip {
        start: ia,
        offset: c.offset + (ia - c.start),
        len: ib - ia,
        fade_in: if ia > c.start { 0 } else { c.fade_in.min(ib - ia) },
        fade_out: if ib < c.end() { 0 } else { c.fade_out.min(ib - ia) },
        selected: false,
        ..c.clone()
    })
}

/// Frames que se perdonan al comparar lugares: la canción se guarda en segundos, y al abrirla una
/// región puede quedar corrida alguna muestra.
const HOLGURA: u64 = 4;

/// Saca `[a, b)` de una lista de regiones (las que lo cruzan quedan recortadas).
fn sacar(clips: &[Clip], a: u64, b: u64) -> Vec<Clip> {
    let mut v = Vec::with_capacity(clips.len() + 1);
    for c in clips {
        if c.end() <= a || c.start >= b {
            v.push(c.clone());
            continue;
        }
        v.extend([recorte(c, 0, a), recorte(c, b, u64::MAX)].into_iter().flatten().filter(|n| n.len > HOLGURA).map(|n| Clip { selected: c.selected, ..n }));
    }
    v
}

/// Dónde suena la región `x` con el material de la región `c` de una toma (mismo material, mismo lugar).
fn comun(x: &Clip, c: &Clip) -> Option<(u64, u64)> {
    let mismo = match (x.buf(), c.buf(), x.notes(), c.notes()) {
        (Some(a), Some(b), _, _) => std::sync::Arc::ptr_eq(a, b),
        (_, _, Some(a), Some(b)) => std::sync::Arc::ptr_eq(a, b),
        _ => false,
    };
    let (a, b) = (x.start.max(c.start), x.end().min(c.end()));
    (mismo && x.origin().abs_diff(c.origin()) <= HOLGURA && b > a).then_some((a, b))
}

/// Saca de las tomas lo que la región `x` usa de ellas dentro de `[a, b)`. Una toma nunca queda
/// vacía por editar la pista: si se borra todo lo que tiene, se conserva para volver a usarla.
fn sacar_de_tomas(p: &mut Pista, x: &Clip, a: u64, b: u64) {
    if p.tipo == TipoPista::Instrumento {
        return;
    }
    for toma in p.tomas.iter_mut() {
        let tramos: Vec<(u64, u64)> = toma.iter().filter_map(|c| comun(x, c)).map(|(i, f)| (i.max(a), f.min(b))).filter(|(i, f)| f > i).collect();
        let mut nueva = toma.clone();
        for (i, f) in tramos {
            nueva = sacar(&nueva, i, f);
        }
        if !nueva.is_empty() {
            *toma = nueva;
        }
    }
}

/// Borra `[a, b)`. Con `toma` vacío: en la pista, y en la toma que suena ahí. Con una toma: en esa
/// toma, y en la pista donde esa toma suena (si la toma queda vacía, se quita). Devuelve si cambió algo.
pub fn borrar_tramo(p: &mut Pista, a: u64, b: u64, toma: Option<usize>) -> bool {
    match toma {
        None => {
            let tocadas: Vec<Clip> = p.clips.iter().filter(|c| c.end() > a && c.start < b).cloned().collect();
            for x in &tocadas {
                sacar_de_tomas(p, x, a, b);
            }
            p.clips = sacar(&p.clips, a, b);
            !tocadas.is_empty()
        }
        Some(t) => {
            let Some(clips) = p.tomas.get(t) else { return false };
            if !clips.iter().any(|c| c.end() > a && c.start < b) {
                return false;
            }
            let nueva = sacar(clips, a, b);
            let suenan: Vec<(u64, u64)> = clips.iter().flat_map(|c| en_uso(p, c)).map(|(i, f)| (i.max(a), f.min(b))).filter(|(i, f)| f > i).collect();
            for (i, f) in suenan {
                p.clips = sacar(&p.clips, i, f);
            }
            if nueva.is_empty() { borrar(p, t) } else { p.tomas[t] = nueva; true }
        }
    }
}

/// Borra la región `j` de la pista, y su parte de la toma que suena ahí.
pub fn borrar_region(p: &mut Pista, j: usize) -> bool {
    if j >= p.clips.len() {
        return false;
    }
    let x = p.clips.remove(j);
    sacar_de_tomas(p, &x, x.start, x.end());
    true
}

/// Corta en dos, en `corte`, la región de la pista y la toma que suena ahí (o, con `toma`, esa toma y
/// la pista si es la que suena). No corta a menos de `min` frames de un borde.
pub fn cortar(p: &mut Pista, corte: u64, toma: Option<usize>, min: u64) -> bool {
    let cabe = |c: &Clip| corte > c.start + min && corte + min < c.end();
    let partir = |v: &mut Vec<Clip>, j: usize| {
        let c = v[j].clone();
        if let (Some(i), Some(d)) = (recorte(&c, 0, corte), recorte(&c, corte, u64::MAX)) {
            v[j] = Clip { selected: c.selected, ..i };
            v.insert(j + 1, d);
        }
    };
    let suena = |x: &Clip, c: &Clip| comun(x, c).is_some_and(|(a, b)| corte > a && corte < b);
    match toma {
        None => {
            let Some(j) = p.clips.iter().position(cabe) else { return false };
            let x = p.clips[j].clone();
            partir(&mut p.clips, j);
            if p.tipo != TipoPista::Instrumento {
                for t in p.tomas.iter_mut() {
                    if let Some(i) = t.iter().position(|c| cabe(c) && suena(&x, c)) {
                        partir(t, i);
                    }
                }
            }
        }
        Some(t) => {
            let Some(i) = p.tomas.get(t).and_then(|v| v.iter().position(cabe)) else { return false };
            let c = p.tomas[t][i].clone();
            partir(&mut p.tomas[t], i);
            if let Some(j) = p.clips.iter().position(|x| cabe(x) && suena(x, &c)) {
                partir(&mut p.clips, j);
            }
        }
    }
    true
}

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
            n.selected = false;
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
    p.clips.iter().filter_map(|x| comun(x, c)).collect()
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

    fn tramos(v: &[Clip]) -> Vec<(u64, u64, u64)> {
        v.iter().map(|c| (c.start, c.end(), c.offset)).collect()
    }

    #[test]
    fn borrar_un_tramo_llega_a_la_toma_que_suena() {
        // La pista usa la toma 1: se corta en la pista y en la toma 1, y la 0 queda entera.
        let mut p = pista_con_tomas();
        assert!(borrar_tramo(&mut p, 2_000, 5_000, None));
        let quedo = vec![(0, 2_000, 0), (5_000, 10_000, 5_000)];
        assert_eq!((tramos(&p.clips), tramos(&p.tomas[1])), (quedo.clone(), quedo));
        assert_eq!(tramos(&p.tomas[0]), [(0, 10_000, 0)]);
        // Donde no hay nada, no cambia nada.
        assert!(!borrar_tramo(&mut p, 3_000, 4_000, None));
        // Con una parte de cada toma, cada una pierde solo lo suyo.
        let mut p = pista_con_tomas();
        usar(&mut p, 0, 4_000, 10_000, 0);
        borrar_tramo(&mut p, 3_000, 6_000, None);
        assert_eq!(tramos(&p.tomas[1]), [(0, 3_000, 0), (4_000, 10_000, 4_000)]);
        assert_eq!(tramos(&p.tomas[0]), [(0, 4_000, 0), (6_000, 10_000, 6_000)]);
        assert_eq!(tramos(&p.clips), [(0, 3_000, 0), (6_000, 10_000, 6_000)]);
    }

    #[test]
    fn una_region_corrida_por_el_redondeo_sigue_siendo_de_su_toma() {
        let mut p = pista_con_tomas();
        p.clips[0] = Clip { start: 1, len: 9_998, ..p.clips[0].clone() };
        assert!(borrar_tramo(&mut p, 0, 5_000, None));
        assert_eq!(tramos(&p.tomas[1]), [(5_000, 10_000, 5_000)], "sin restos de una muestra");
    }

    #[test]
    fn editar_la_toma_en_su_carril() {
        // La que no suena: la pista no cambia.
        let mut p = pista_con_tomas();
        assert!(borrar_tramo(&mut p, 0, 1_000, Some(0)));
        assert_eq!((tramos(&p.tomas[0]), tramos(&p.clips)), (vec![(1_000, 10_000, 1_000)], vec![(0, 10_000, 0)]));
        // La que suena: la pista también.
        assert!(borrar_tramo(&mut p, 0, 1_000, Some(1)));
        assert_eq!(tramos(&p.clips), [(1_000, 10_000, 1_000)]);
        // Borrarla toda la quita.
        assert!(borrar_tramo(&mut p, 0, 20_000, Some(0)));
        assert_eq!(p.tomas.len(), 1);
    }

    #[test]
    fn cortar_y_borrar_el_pedazo() {
        let mut p = pista_con_tomas();
        assert!(cortar(&mut p, 4_000, None, 100));
        assert_eq!((p.clips.len(), p.tomas[1].len(), p.tomas[0].len()), (2, 2, 1));
        assert!(!cortar(&mut p, 4_050, None, 100), "muy cerca del borde");
        assert!(borrar_region(&mut p, 0));
        assert_eq!(tramos(&p.tomas[1]), [(4_000, 10_000, 4_000)]);
        // Borrar lo último que suena no deja la toma vacía: se puede volver a usar.
        assert!(borrar_region(&mut p, 0));
        assert!(p.clips.is_empty());
        assert_eq!(tramos(&p.tomas[1]), [(4_000, 10_000, 4_000)]);
        // Desde el carril: la toma 0 no suena, así que la pista no se corta.
        let mut p = pista_con_tomas();
        assert!(cortar(&mut p, 4_000, Some(0), 100));
        assert_eq!((p.tomas[0].len(), p.clips.len()), (2, 1));
        assert!(cortar(&mut p, 4_000, Some(1), 100));
        assert_eq!((p.tomas[1].len(), p.clips.len()), (2, 2));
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
