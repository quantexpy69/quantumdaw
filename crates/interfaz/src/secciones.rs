//! Pista de arreglo: secciones con nombre (Intro, Verso, Coro…) que marcan partes de la canción y
//! las mueven, duplican o borran enteras: las regiones de todas las pistas, la automatización y los
//! acordes que caen en ellas. Al duplicar o mover se abre lugar (lo de después se corre) y al borrar
//! se cierra el hueco. Los bordes caen siempre en compases.
use crate::{Estado, SeccionVista, Ventana, globales::Acorde};
use engine::Clip;
use slint::Color;

/// Una sección: de `inicio` a `fin` (segundos, en compases).
#[derive(Clone, Debug, PartialEq)]
pub struct Seccion {
    pub inicio: f64,
    pub fin: f64,
    pub nombre: String,
}

/// Color de la sección según su nombre (las del mismo tipo comparten color).
pub fn color_de(nombre: &str) -> Color {
    let n = nombre.to_lowercase();
    let c: u32 = if n.starts_with("intro") {
        0x4f8fe6
    } else if n.starts_with("pre") {
        0x2fb3a6
    } else if n.starts_with("verso") || n.starts_with("estrofa") || n.starts_with("verse") {
        0x48b860
    } else if n.starts_with("coro") || n.starts_with("estribillo") || n.starts_with("chorus") {
        0xe0683c
    } else if n.starts_with("puente") || n.starts_with("bridge") {
        0x9b6ce0
    } else if n.starts_with("solo") {
        0xd9a521
    } else if n.starts_with("final") || n.starts_with("outro") || n.starts_with("coda") {
        0x7d8594
    } else {
        // Otros: un color fijo a partir del nombre.
        let h = n.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        [0xd65a8c, 0x3fa7d6, 0x8bc34a, 0xc77dff, 0xf08a4b][(h % 5) as usize]
    };
    Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Lo que hay en un tramo, con los tiempos desde su inicio: regiones (por pista), automatización
/// (por pista) y acordes.
struct Contenido {
    clips: Vec<Vec<Clip>>,
    vol: Vec<Vec<(u64, f32)>>,
    pan: Vec<Vec<(u64, f32)>>,
    acordes: Vec<Acorde>,
}

impl Estado {
    /// El inicio del compás más cercano a `t`.
    fn a_compas(&self, t: f64) -> f64 {
        let (k, frac) = self.compas_en(t.max(0.0));
        self.inicio_compas(if frac > 0.5 { k + 1 } else { k })
    }

    fn frames(&self, t: f64) -> u64 {
        (t.max(0.0) * self.motor.sample_rate as f64).round() as u64
    }

    /// Corta en `x` (frames) toda región de cualquier pista que lo cruce.
    fn partir_todo(&mut self, x: u64) {
        for p in &mut self.pistas {
            let mut nuevas = Vec::with_capacity(p.clips.len() + 1);
            for c in p.clips.drain(..) {
                if c.start < x && c.end() > x {
                    let izq = Clip { len: x - c.start, fade_out: 0, ..c.clone() };
                    let der = Clip { start: x, offset: c.offset + (x - c.start), len: c.end() - x, fade_in: 0, ..c };
                    nuevas.push(izq);
                    nuevas.push(der);
                } else {
                    nuevas.push(c);
                }
            }
            p.clips = nuevas;
        }
    }

    /// Copia lo que hay entre `a` y `b` (segundos).
    fn copiar_tramo(&self, a: f64, b: f64) -> Contenido {
        let (fa, fb) = (self.frames(a), self.frames(b));
        let clips = self
            .pistas
            .iter()
            .map(|p| {
                p.clips
                    .iter()
                    .filter(|c| c.start < fb && c.end() > fa)
                    .map(|c| {
                        let ini = c.start.max(fa);
                        let fin = c.end().min(fb);
                        Clip {
                            start: ini - fa,
                            offset: c.offset + (ini - c.start),
                            len: fin - ini,
                            fade_in: if ini > c.start { 0 } else { c.fade_in },
                            fade_out: if fin < c.end() { 0 } else { c.fade_out },
                            selected: false,
                            ..c.clone()
                        }
                    })
                    .collect()
            })
            .collect();
        let auto = |v: &Vec<(u64, f32)>| v.iter().filter(|x| x.0 >= fa && x.0 < fb).map(|&(t, y)| (t - fa, y)).collect::<Vec<_>>();
        Contenido {
            clips,
            vol: self.pistas.iter().map(|p| auto(&p.vol_auto)).collect(),
            pan: self.pistas.iter().map(|p| auto(&p.pan_auto)).collect(),
            acordes: self
                .acordes
                .iter()
                .filter(|c| c.inicio < b && c.fin > a)
                .map(|c| Acorde { inicio: c.inicio.max(a) - a, fin: c.fin.min(b) - a, nombre: c.nombre.clone() })
                .collect(),
        }
    }

    /// Quita lo que hay entre `a` y `b` y corre lo de después hacia la izquierda (cierra el hueco).
    /// Las secciones que empiezan en `b` o después también se corren.
    fn quitar_tramo(&mut self, a: f64, b: f64) {
        let (fa, fb) = (self.frames(a), self.frames(b));
        let (d, df) = (b - a, fb - fa);
        let compases = self.compas_en(b).0.saturating_sub(self.compas_en(a).0);
        let ka = self.compas_en(a).0;
        self.partir_todo(fa);
        self.partir_todo(fb);
        for p in &mut self.pistas {
            p.clips.retain(|c| !(c.start >= fa && c.end() <= fb));
            for c in &mut p.clips {
                if c.start >= fb {
                    c.start -= df;
                }
            }
            for v in [&mut p.vol_auto, &mut p.pan_auto] {
                v.retain(|x| !(x.0 >= fa && x.0 < fb));
                for x in v.iter_mut() {
                    if x.0 >= fb {
                        x.0 -= df;
                    }
                }
            }
        }
        let mut acordes = Vec::new();
        for c in self.acordes.drain(..) {
            if c.fin <= a {
                acordes.push(c);
            } else if c.inicio >= b {
                acordes.push(Acorde { inicio: c.inicio - d, fin: c.fin - d, ..c });
            } else {
                // Lo que queda antes y después del tramo, unido.
                let fin = if c.fin > b { c.fin - d } else { a };
                if fin - c.inicio.min(a) > 1e-3 {
                    acordes.push(Acorde { inicio: c.inicio.min(a), fin, ..c });
                }
            }
        }
        self.acordes = acordes;
        // Cambios de tempo (van por compás): los del tramo se van, los de después se corren.
        self.tempos.retain(|t| !(t.0 >= ka && t.0 < ka + compases));
        for t in &mut self.tempos {
            if t.0 >= ka + compases {
                t.0 -= compases;
            }
        }
        for s in &mut self.secciones {
            if s.inicio >= b - 1e-6 {
                s.inicio -= d;
                s.fin -= d;
            }
        }
    }

    /// Abre un hueco de `d` segundos en `t`: lo que está en `t` o después se corre a la derecha.
    fn abrir_hueco(&mut self, t: f64, d: f64, compases: u32) {
        let (ft, df) = (self.frames(t), self.frames(t + d) - self.frames(t));
        let kt = self.compas_en(t).0;
        self.partir_todo(ft);
        for p in &mut self.pistas {
            for c in &mut p.clips {
                if c.start >= ft {
                    c.start += df;
                }
            }
            for v in [&mut p.vol_auto, &mut p.pan_auto] {
                for x in v.iter_mut() {
                    if x.0 >= ft {
                        x.0 += df;
                    }
                }
            }
        }
        let mut acordes = Vec::new();
        for c in self.acordes.drain(..) {
            if c.inicio >= t {
                acordes.push(Acorde { inicio: c.inicio + d, fin: c.fin + d, ..c });
            } else if c.fin > t {
                acordes.push(Acorde { fin: t, ..c.clone() });
                acordes.push(Acorde { inicio: t + d, fin: c.fin + d, ..c });
            } else {
                acordes.push(c);
            }
        }
        self.acordes = acordes;
        for x in &mut self.tempos {
            if x.0 >= kt {
                x.0 += compases;
            }
        }
        for s in &mut self.secciones {
            if s.inicio >= t - 1e-6 {
                s.inicio += d;
                s.fin += d;
            }
        }
    }

    /// Pone lo copiado empezando en `t`.
    fn pegar_tramo(&mut self, t: f64, c: Contenido) {
        let ft = self.frames(t);
        for (p, clips) in self.pistas.iter_mut().zip(c.clips) {
            p.clips.extend(clips.into_iter().map(|x| Clip { start: x.start + ft, ..x }));
            p.clips.sort_by_key(|x| x.start);
        }
        for (p, v) in self.pistas.iter_mut().zip(c.vol) {
            p.vol_auto.extend(v.into_iter().map(|(x, y)| (x + ft, y)));
            p.vol_auto.sort_by_key(|x| x.0);
        }
        for (p, v) in self.pistas.iter_mut().zip(c.pan) {
            p.pan_auto.extend(v.into_iter().map(|(x, y)| (x + ft, y)));
            p.pan_auto.sort_by_key(|x| x.0);
        }
        self.acordes.extend(c.acordes.into_iter().map(|x| Acorde { inicio: x.inicio + t, fin: x.fin + t, ..x }));
        self.acordes.sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
    }

    fn ordenar_secciones(&mut self) {
        self.secciones.sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
    }

    /// Después de cambiar el contenido: vistas, sonido y pistas globales.
    fn tras_cambio_de_tramos(&mut self) {
        self.ordenar_secciones();
        self.seleccion = None;
        self.marcadas.clear();
        self.rehacer_vistas();
        self.reconstruir_grafo();
        self.globales_version += 1;
    }

    /// Agrega una sección en el compás de `t`: hasta la sección siguiente (como mucho 8 compases).
    /// Si `t` cae dentro de otra, esa se corta ahí. Devuelve su índice.
    pub fn agregar_seccion(&mut self, t: f64, nombre: &str) -> usize {
        let (k, _) = self.compas_en(t.max(0.0));
        let inicio = self.inicio_compas(k);
        let mut fin = self.inicio_compas(k + 8);
        if let Some(s) = self.secciones.iter_mut().find(|s| s.inicio < inicio - 1e-6 && s.fin > inicio + 1e-6) {
            fin = s.fin;
            s.fin = inicio;
        }
        if let Some(sig) = self.secciones.iter().filter(|s| s.inicio > inicio + 1e-6).map(|s| s.inicio).reduce(f64::min) {
            fin = fin.min(sig);
        }
        self.secciones.retain(|s| (s.inicio - inicio).abs() > 1e-6);
        self.secciones.push(Seccion { inicio, fin, nombre: nombre.to_string() });
        self.ordenar_secciones();
        self.globales_version += 1;
        self.secciones.iter().position(|s| (s.inicio - inicio).abs() < 1e-6).unwrap_or(0)
    }

    /// Mueve el borde izquierdo (o el derecho) de la sección `i` al compás más cercano a `t`, sin
    /// pisar a las vecinas. Solo cambia la marca, no el contenido.
    pub fn borde_seccion(&mut self, i: usize, izquierdo: bool, t: f64) {
        let Some(s) = self.secciones.get(i).cloned() else { return };
        let t = self.a_compas(t);
        let antes = if i > 0 { self.secciones[i - 1].fin } else { 0.0 };
        let despues = self.secciones.get(i + 1).map_or(f64::MAX, |x| x.inicio);
        let minimo = self.inicio_compas(self.compas_en(s.inicio).0 + 1) - s.inicio;
        if izquierdo {
            self.secciones[i].inicio = t.clamp(antes, (s.fin - minimo).max(antes));
        } else {
            let un_compas = self.inicio_compas(self.compas_en(s.inicio).0 + 1);
            self.secciones[i].fin = t.clamp(un_compas, despues);
        }
        self.globales_version += 1;
    }

    /// Duplica la sección `i` con todo su contenido justo después de ella.
    pub fn duplicar_seccion(&mut self, i: usize) -> Option<usize> {
        let s = self.secciones.get(i)?.clone();
        let compases = self.compas_en(s.fin).0.saturating_sub(self.compas_en(s.inicio).0);
        let c = self.copiar_tramo(s.inicio, s.fin);
        let d = s.fin - s.inicio;
        self.abrir_hueco(s.fin, d, compases);
        self.pegar_tramo(s.fin, c);
        self.secciones.push(Seccion { inicio: s.fin, fin: s.fin + d, nombre: s.nombre.clone() });
        self.tras_cambio_de_tramos();
        self.secciones.iter().position(|x| (x.inicio - (s.fin)).abs() < 1e-6)
    }

    /// Borra la sección `i` con todo su contenido y cierra el hueco.
    pub fn borrar_seccion(&mut self, i: usize) {
        let Some(s) = self.secciones.get(i).cloned() else { return };
        self.secciones.remove(i);
        self.quitar_tramo(s.inicio, s.fin);
        self.tras_cambio_de_tramos();
    }

    /// Lleva la sección `i` (con su contenido) a empezar en `destino` (segundos, se ajusta al
    /// compás): lo de en medio se corre para hacerle lugar. Devuelve su índice nuevo.
    pub fn mover_seccion(&mut self, i: usize, destino: f64) -> Option<usize> {
        let s = self.secciones.get(i)?.clone();
        let destino = self.a_compas(destino);
        // Dentro de sí misma no se mueve.
        if destino >= s.inicio - 1e-6 && destino <= s.fin + 1e-6 {
            return Some(i);
        }
        let compases = self.compas_en(s.fin).0.saturating_sub(self.compas_en(s.inicio).0);
        let d = s.fin - s.inicio;
        let c = self.copiar_tramo(s.inicio, s.fin);
        self.secciones.remove(i);
        self.quitar_tramo(s.inicio, s.fin);
        // Si iba después, al quitarla todo se corrió `d` hacia atrás.
        let destino = if destino > s.fin { destino - d } else { destino };
        self.abrir_hueco(destino, d, compases);
        self.pegar_tramo(destino, c);
        self.secciones.push(Seccion { inicio: destino, fin: destino + d, nombre: s.nombre });
        self.tras_cambio_de_tramos();
        self.secciones.iter().position(|x| (x.inicio - destino).abs() < 1e-6)
    }

    /// Elige las regiones que caen (aunque sea en parte) entre `a` y `b`. Devuelve cuántas.
    pub fn elegir_en_tramo(&mut self, a: f64, b: f64) -> usize {
        let (fa, fb) = (self.frames(a), self.frames(b));
        let v: Vec<(usize, usize)> = self
            .pistas
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.clips.iter().enumerate().filter(|(_, c)| c.start < fb && c.end() > fa).map(move |(j, _)| (i, j)))
            .collect();
        let n = v.len();
        self.fijar_elegidas(v.first().copied(), v);
        n
    }

    /// Lo que muestra la pista de arreglo.
    pub fn vistas_secciones(&self) -> Vec<SeccionVista> {
        self.secciones
            .iter()
            .map(|s| SeccionVista { inicio: s.inicio as f32, fin: s.fin as f32, nombre: s.nombre.as_str().into(), color: color_de(&s.nombre) })
            .collect()
    }

    /// Muestra las secciones (lo llama `refrescar_globales`).
    pub fn refrescar_secciones(&self, w: &Ventana) {
        crate::globales::poner_modelo(w.get_secciones(), self.vistas_secciones(), |m| w.set_secciones(m));
    }
}
