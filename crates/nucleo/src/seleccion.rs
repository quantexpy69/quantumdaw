//! Elegir y mover varias regiones a la vez en el arreglo.
use crate::pista::Pista;

/// Una región que se está moviendo: dónde está ahora (pista, índice) y dónde estaba al empezar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Movida {
    pub k: usize,
    pub j: usize,
    pub k0: usize,
    pub inicio: u64,
}

/// Las regiones elegidas, con `primera` adelante (la que se agarró con el mouse).
pub fn agarrar(pistas: &[Pista], primera: (usize, usize)) -> Vec<Movida> {
    let mut v: Vec<Movida> = pistas
        .iter()
        .enumerate()
        .flat_map(|(k, p)| p.clips.iter().enumerate().filter(move |(j, c)| c.selected || (k, *j) == primera).map(move |(j, c)| Movida { k, j, k0: k, inicio: c.start }))
        .collect();
    v.sort_by_key(|m| (m.k, m.j) != primera);
    v
}

/// Deja elegidas las regiones que tocan `[a, b]` en las `filas` indicadas y las de `antes`.
pub fn elegir(pistas: &mut [Pista], filas: &[usize], a: u64, b: u64, antes: &[(usize, usize)]) -> usize {
    let mut n = 0;
    for (k, p) in pistas.iter_mut().enumerate() {
        let en_fila = filas.contains(&k);
        for (j, c) in p.clips.iter_mut().enumerate() {
            c.selected = (en_fila && c.start <= b && c.end() >= a) || antes.contains(&(k, j));
            n += c.selected as usize;
        }
    }
    n
}

/// Quita la selección de regiones y de pistas.
pub fn soltar_todo(pistas: &mut [Pista]) {
    for p in pistas {
        p.marcada = false;
        for c in p.clips.iter_mut() {
            c.selected = false;
        }
    }
}

/// Pone el grupo a `delta` frames de donde estaba al empezar (sin pasarse del comienzo de la
/// canción) y cada región en la pista `destino(pista de origen)`. Si alguna no cabe ahí (no hay
/// pista o es de otro tipo), todas se quedan en la pista donde están.
pub fn mover(pistas: &mut [Pista], grupo: &mut [Movida], delta: i64, destino: impl Fn(usize) -> Option<usize>) {
    let nuevas: Option<Vec<usize>> = grupo.iter().map(|m| destino(m.k0).filter(|&d| d < pistas.len() && pistas[d].tipo == pistas[m.k].tipo)).collect();
    if let Some(nuevas) = nuevas
        && grupo.iter().zip(&nuevas).any(|(m, &d)| m.k != d)
    {
        // Primero se sacan todas (de atrás hacia adelante, para no correr los índices).
        let mut orden: Vec<usize> = (0..grupo.len()).collect();
        orden.sort_by_key(|&i| std::cmp::Reverse((grupo[i].k, grupo[i].j)));
        let mut sacadas: Vec<_> = orden.into_iter().map(|i| (i, pistas[grupo[i].k].clips.remove(grupo[i].j))).collect();
        sacadas.reverse();
        for (i, c) in sacadas {
            let p = &mut pistas[nuevas[i]];
            p.clips.push(c);
            (grupo[i].k, grupo[i].j) = (nuevas[i], p.clips.len() - 1);
        }
    }
    let delta = delta.max(-(grupo.iter().map(|m| m.inicio).min().unwrap_or(0) as i64));
    for m in grupo.iter() {
        pistas[m.k].clips[m.j].start = (m.inicio as i64 + delta) as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pista::TipoPista;

    fn clip(start: u64, len: u64) -> engine::Clip {
        engine::Clip::new(engine::Source::Audio(engine::AudioBuf::new("x".into(), vec![[0.0; 2]; 1000])), start, len)
    }

    fn pistas() -> Vec<Pista> {
        let p = |t, c| Pista::nueva("P".into(), 0, t, c);
        vec![
            p(TipoPista::Audio, vec![clip(100, 50), clip(300, 50)]),
            p(TipoPista::Audio, vec![clip(120, 50)]),
            p(TipoPista::Audio, vec![]),
            p(TipoPista::Instrumento, vec![]),
        ]
    }

    #[test]
    fn el_recuadro_elige_lo_que_toca_y_suma_a_lo_de_antes() {
        let mut p = pistas();
        assert_eq!(elegir(&mut p, &[0, 1], 90, 130, &[]), 2);
        assert!(p[0].clips[0].selected && !p[0].clips[1].selected && p[1].clips[0].selected);
        assert_eq!(elegir(&mut p, &[1], 0, 1000, &[(0, 1)]), 2);
        assert!(!p[0].clips[0].selected && p[0].clips[1].selected);
        soltar_todo(&mut p);
        assert!(p.iter().all(|p| p.clips.iter().all(|c| !c.selected)));
    }

    #[test]
    fn se_mueven_juntas_y_vuelven_a_su_lugar() {
        let mut p = pistas();
        elegir(&mut p, &[0, 1], 0, 1000, &[]);
        let mut g = agarrar(&p, (1, 0));
        assert_eq!((g.len(), g[0].k), (3, 1));
        let inicios = |p: &[Pista]| p.iter().map(|p| p.clips.iter().map(|c| c.start).collect::<Vec<_>>()).collect::<Vec<_>>();
        mover(&mut p, &mut g, 40, Some);
        assert_eq!(inicios(&p), vec![vec![140, 340], vec![160], vec![], vec![]]);
        // Una pista más abajo, y hacia atrás sin pasar del comienzo.
        mover(&mut p, &mut g, -500, |k| Some(k + 1));
        assert_eq!(inicios(&p), vec![vec![], vec![0, 200], vec![20], vec![]]);
        // Dos más abajo caería en una de instrumento: se quedan donde estaban.
        mover(&mut p, &mut g, 0, |k| Some(k + 2));
        assert_eq!(inicios(&p), vec![vec![], vec![100, 300], vec![120], vec![]]);
        mover(&mut p, &mut g, 0, Some);
        assert_eq!(inicios(&p), inicios(&pistas()));
        assert!(g.iter().all(|m| p[m.k].clips[m.j].start == m.inicio));
    }
}
