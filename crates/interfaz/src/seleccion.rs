//! Varias regiones elegidas a la vez: Ctrl+clic suma o quita una, Mayús+clic elige el rango desde
//! la región elegida hasta la que se toca (en el tiempo y en las pistas de por medio) y arrastrar en un lugar vacío dibuja un recuadro que elige lo
//! que toca. Las elegidas se mueven, borran, duplican, copian y pegan juntas.
//!
//! `seleccion` es la principal (la que abre el piano roll o el editor de afinación) y `marcadas`
//! las demás.
use crate::Estado;
use engine::Clip;

impl Estado {
    pub fn elegida(&self, i: usize, j: usize) -> bool {
        self.seleccion == Some((i, j)) || self.marcadas.contains(&(i, j))
    }

    /// Todas las elegidas, ordenadas por pista y posición.
    pub fn elegidas(&self) -> Vec<(usize, usize)> {
        let mut v: Vec<(usize, usize)> = self.seleccion.into_iter().chain(self.marcadas.iter().copied()).collect();
        v.sort();
        v.dedup();
        v.retain(|&(i, j)| self.pistas.get(i).is_some_and(|p| j < p.clips.len()));
        v
    }

    /// Elige exactamente `v` (la primera queda como principal) y redibuja lo que cambió.
    pub fn fijar_elegidas(&mut self, principal: Option<(usize, usize)>, v: Vec<(usize, usize)>) {
        let antes = self.elegidas();
        self.seleccion = principal.or_else(|| v.first().copied());
        self.marcadas = v.into_iter().filter(|x| Some(*x) != self.seleccion).collect();
        let ahora = self.elegidas();
        for (i, j) in antes.into_iter().chain(ahora) {
            self.refrescar_region(i, j);
        }
    }

    /// Clic en una región: `modo` 0 normal, 1 Ctrl (sumar o quitar), 2 Mayús (rango desde la
    /// elegida: de su inicio al final de la tocada, en esas pistas y las de por medio), 3 Ctrl+Mayús
    /// (sumar el rango).
    pub fn presionar_region(&mut self, p: usize, r: usize, modo: i32) {
        let mut v = self.elegidas();
        match modo {
            1 => {
                if let Some(k) = v.iter().position(|x| *x == (p, r)) {
                    v.remove(k);
                    let principal = if self.seleccion == Some((p, r)) { v.first().copied() } else { self.seleccion };
                    self.fijar_elegidas(principal, v);
                } else {
                    v.push((p, r));
                    self.fijar_elegidas(Some((p, r)), v);
                }
            }
            2 | 3 => {
                // El punto de partida es la región elegida (se queda como principal para poder
                // seguir agrandando o achicando el rango desde ahí).
                let Some((pa, ra)) = self.seleccion.filter(|&(i, j)| self.pistas.get(i).is_some_and(|x| j < x.clips.len())) else {
                    self.fijar_elegidas(Some((p, r)), vec![(p, r)]);
                    return;
                };
                let (a, b) = (&self.pistas[pa].clips[ra], &self.pistas[p].clips[r]);
                let (t0, t1) = (a.start.min(b.start), a.end().max(b.end()));
                if modo == 2 {
                    v.clear();
                }
                for i in pa.min(p)..=pa.max(p) {
                    for (j, c) in self.pistas[i].clips.iter().enumerate() {
                        if c.start < t1 && c.end() > t0 && !v.contains(&(i, j)) {
                            v.push((i, j));
                        }
                    }
                }
                self.fijar_elegidas(Some((pa, ra)), v);
            }
            // Clic en una de varias elegidas: siguen todas (para arrastrarlas juntas).
            _ if v.len() > 1 && v.contains(&(p, r)) => {
                self.fijar_elegidas(Some((p, r)), v);
            }
            _ => self.fijar_elegidas(Some((p, r)), vec![(p, r)]),
        }
    }

    /// Recuadro: elige las regiones que toca, de `t0` a `t1` segundos y de `y0` a `y1` píxeles del
    /// arreglo. `primera`: empieza el recuadro (se guarda lo elegido antes, por si se suma).
    pub fn seleccionar_zona(&mut self, t0: f32, t1: f32, y0: f32, y1: f32, sumar: bool, primera: bool) {
        if primera {
            self.marco_base = if sumar { self.elegidas() } else { Vec::new() };
        }
        let (t0, t1) = (t0.min(t1), t0.max(t1));
        let (y0, y1) = (y0.min(y1), y0.max(y1));
        let sr = self.sr();
        let mut v = self.marco_base.clone();
        let mut y = 0.0;
        for (i, p) in self.pistas.iter().enumerate() {
            let alto = p.alto;
            if y < y1 && y + alto > y0 {
                for (j, c) in p.clips.iter().enumerate() {
                    let (a, b) = (c.start as f32 / sr, c.end() as f32 / sr);
                    if a < t1 && b > t0 && !v.contains(&(i, j)) {
                        v.push((i, j));
                    }
                }
            }
            y += alto;
        }
        let principal = self.seleccion.filter(|s| v.contains(s));
        self.fijar_elegidas(principal, v);
    }

    /// Mueve las elegidas juntas: la región `(p, r)` queda en `t` segundos y las demás se corren lo
    /// mismo (ninguna antes del 0).
    pub fn mover_elegidas(&mut self, p: usize, r: usize, t: f32) {
        let sr = self.sr();
        let Some(c) = self.pistas.get(p).and_then(|x| x.clips.get(r)) else { return };
        let mut v = self.elegidas();
        if !v.contains(&(p, r)) {
            v = vec![(p, r)];
        }
        let minimo = v.iter().filter_map(|&(i, j)| self.pistas[i].clips.get(j).map(|c| c.start)).min().unwrap_or(0) as i64;
        let delta = ((t.max(0.0) * sr) as i64 - c.start as i64).max(-minimo);
        for (i, j) in v {
            if let Some(c) = self.pistas[i].clips.get_mut(j) {
                c.start = (c.start as i64 + delta) as u64;
                let inicio = c.start as f32 / sr;
                self.ajustar_vista(i, j, |x| x.inicio = inicio);
            }
        }
        self.grafo_pendiente = true;
    }

    /// Al soltar: las pistas tocadas funden sus regiones (las elegidas siguen elegidas).
    pub fn soltar_elegidas(&mut self, p: usize) {
        let mut pistas: Vec<usize> = self.elegidas().iter().map(|x| x.0).collect();
        pistas.push(p);
        pistas.sort();
        pistas.dedup();
        for i in pistas {
            self.fundir(i);
        }
    }

    /// Borra las elegidas. Devuelve cuántas.
    pub fn borrar_elegidas(&mut self) -> usize {
        let v = self.elegidas();
        for &(i, j) in v.iter().rev() {
            self.pistas[i].clips.remove(j);
        }
        self.seleccion = None;
        self.marcadas.clear();
        let mut pistas: Vec<usize> = v.iter().map(|x| x.0).collect();
        pistas.dedup();
        for i in pistas {
            self.refrescar_pista(i);
        }
        self.reconstruir_grafo();
        v.len()
    }

    /// Copia las elegidas: cada una con su pista (relativa a la primera) y su inicio relativo.
    pub fn copiar_elegidas(&mut self) -> usize {
        let v = self.elegidas();
        let Some(&(p0, _)) = v.first() else { return 0 };
        let inicio = v.iter().map(|&(i, j)| self.pistas[i].clips[j].start).min().unwrap_or(0);
        self.copia_region = v
            .iter()
            .map(|&(i, j)| {
                let c = &self.pistas[i].clips[j];
                (i - p0, Clip { start: c.start - inicio, selected: false, ..c.clone() })
            })
            .collect();
        v.len()
    }

    /// Pega lo copiado desde la pista `p` en `inicio` (frames). Lo pegado queda elegido.
    pub fn pegar_en(&mut self, p: usize, inicio: u64) -> usize {
        let copia = self.copia_region.clone();
        let mut pegadas = Vec::new();
        for (k, c) in copia {
            let i = p + k;
            let Some(pista) = self.pistas.get_mut(i) else { continue };
            let start = inicio + c.start;
            let r = pista.clips.iter().position(|x| x.start > start).unwrap_or(pista.clips.len());
            // Lo ya pegado en esta pista detrás de `r` se corre un lugar.
            for x in pegadas.iter_mut() {
                let (pi, pj): &mut (usize, usize) = x;
                if *pi == i && *pj >= r {
                    *pj += 1;
                }
            }
            pista.clips.insert(r, Clip { start, ..c });
            pegadas.push((i, r));
        }
        let mut pistas: Vec<usize> = pegadas.iter().map(|x| x.0).collect();
        pistas.sort();
        pistas.dedup();
        for &i in &pistas {
            self.refrescar_pista(i);
        }
        self.fijar_elegidas(None, pegadas.clone());
        self.reconstruir_grafo();
        pegadas.len()
    }

    /// Duplica las elegidas justo después de donde terminan (como grupo). Devuelve cuántas.
    pub fn duplicar_elegidas(&mut self) -> usize {
        let v = self.elegidas();
        let Some(&(p0, _)) = v.first() else { return 0 };
        let inicio = v.iter().map(|&(i, j)| self.pistas[i].clips[j].start).min().unwrap_or(0);
        let fin = v.iter().map(|&(i, j)| self.pistas[i].clips[j].end()).max().unwrap_or(0);
        let guardada = std::mem::take(&mut self.copia_region);
        self.copiar_elegidas();
        let n = self.pegar_en(p0, inicio + (fin - inicio));
        self.copia_region = guardada;
        n
    }
}
