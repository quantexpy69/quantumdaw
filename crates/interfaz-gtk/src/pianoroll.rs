//! Piano roll de la región MIDI elegida, en el panel inferior: teclado a la izquierda (suena al
//! tocarlo), rejilla de compases y semicorcheas, y las notas con su velocidad como color.
//! - Doble clic en un lugar vacío: nota nueva (con imán a la rejilla); un clic solo no escribe nada
//!   (suelta la selección). Arrastrar una nota: moverla (tiempo y tono) junto con las demás
//!   elegidas; desde su borde derecho: alargarlas o acortarlas.
//! - Selección: clic en una nota la elige; Ctrl+clic suma o quita; Ctrl+arrastrar en un lugar vacío
//!   elige con un rectángulo; Ctrl+A todas; Esc ninguna.
//! - Con notas elegidas: flechas arriba/abajo transponen (Mayús: octava), izquierda/derecha mueven
//!   una semicorchea (Mayús: un compás); Supr borra; Ctrl+C/X/V copia, corta y pega en el cursor;
//!   Ctrl+D duplica a continuación.
//! - Doble clic sobre una nota: borrarla (o todas las elegidas). Clic derecho: opciones (borrar,
//!   cortar, copiar, pegar, duplicar, cuantizar, octava, elegir todas, velocidad). Rueda sobre una
//!   nota: velocidad (de todas las elegidas).
//! - Rueda: subir y bajar por el teclado; Mayús+rueda: de lado; Ctrl+rueda: zoom; Alt+rueda: alto
//!   de las filas (notas más grandes para editar).
//! - Carril de velocidades (abajo): un palito por nota. Arrastrar uno lo cambia (si estaba
//!   elegida, todas las elegidas); en un acorde se toma el palito más cercano al clic (o los
//!   elegidos). Arrastrar en un lugar vacío dibuja; Mayús+arrastrar hace una recta (rampa); doble
//!   clic escribe el valor; clic derecho: sumar, escalar, comprimir o al azar las elegidas.
//!   Todo se deshace (Ctrl+Z).
use crate::App;
use engine::{Note, Source};
use gtk::prelude::*;
use gtk::{cairo, glib};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
};

const TECLADO: f64 = 52.0;
const REGLA: f64 = 18.0;
/// Alto de cada fila (tecla) al abrir; Alt+rueda lo cambia.
const ALTO_NOTA: f64 = 11.0;
const ALTO_NOTA_MIN: f64 = 6.0;
const ALTO_NOTA_MAX: f64 = 40.0;
/// Alto del carril de velocidades (abajo), si el panel es lo bastante alto.
const CARRIL_VEL: f64 = 84.0;

/// Lo que se arrastra en el carril de velocidades.
enum ArrVel {
    /// Palitos tomados (índices de las notas) y sus velocidades al empezar.
    Palitos { cuales: Vec<usize>, originales: Vec<u8> },
    /// Dibujo a mano: el último punto (x, y).
    Dibujo { ultimo: (f64, f64) },
    /// Recta desde el punto donde empezó; las velocidades de antes, para rehacerla al moverse.
    Recta { desde: (f64, f64), originales: Vec<u8> },
}

/// Qué se está arrastrando: las notas elegidas como empezaron (`movidas`), las demás (`fijas`), la
/// nota que se tomó con el mouse (`ancla`), si es el borde (alargar) y la última tecla que sonó.
struct Arrastre {
    borde: bool,
    fijas: Vec<Note>,
    movidas: Vec<Note>,
    ancla: Note,
    sonada: u8,
}

pub struct Roll {
    pub raiz: gtk::Box,
    area: gtk::DrawingArea,
    titulo: gtk::Label,
    /// Píxeles por segundo, desplazamiento horizontal (px) y tecla de arriba de la vista.
    zoom: Cell<f64>,
    /// Alto de cada fila (px): Alt+rueda lo agranda o achica.
    alto_nota: Cell<f64>,
    offx: Cell<f64>,
    arriba: Cell<f64>,
    arrastre: RefCell<Option<Arrastre>>,
    /// Índices (en la lista ordenada de notas) de las notas elegidas.
    sel: RefCell<BTreeSet<usize>>,
    /// Rectángulo de selección mientras se arrastra: (x0, y0, x1, y1).
    caja: Cell<Option<(f64, f64, f64, f64)>>,
    /// Notas copiadas (con su inicio relativo a la primera) y dónde empezaba la primera.
    copia: RefCell<Vec<Note>>,
    copia_desde: Cell<u64>,
    /// La región que se mostró la última vez (para redibujar al cambiar).
    previa: Cell<Option<(usize, usize)>>,
    /// Carril de velocidades: lo que se arrastra y dónde empezó.
    vel_arr: RefCell<Option<ArrVel>>,
    vel_ini: Cell<(f64, f64)>,
    /// Referencia a sí mismo, para los recuadros que se abren desde el carril.
    yo: RefCell<std::rc::Weak<Self>>,
    e: Rc<App>,
}

fn es_negra(k: u8) -> bool {
    matches!(k % 12, 1 | 3 | 6 | 8 | 10)
}

fn nombre_nota(k: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[k as usize % 12], k as i32 / 12 - 1)
}

impl Roll {
    pub fn nuevo(e: &Rc<App>) -> Rc<Self> {
        let raiz = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let titulo = gtk::Label::new(Some("Elige una región MIDI (doble clic) para editar sus notas."));
        titulo.add_css_class("info");
        titulo.set_halign(gtk::Align::Start);
        titulo.set_margin_start(10);
        titulo.set_margin_bottom(4);
        raiz.append(&titulo);
        let area = gtk::DrawingArea::new();
        area.set_vexpand(true);
        area.set_hexpand(true);
        area.set_focusable(true);
        raiz.append(&area);
        let r = Rc::new(Self { raiz, area, titulo, zoom: Cell::new(120.0), alto_nota: Cell::new(ALTO_NOTA), offx: Cell::new(0.0), arriba: Cell::new(84.0), arrastre: RefCell::new(None), sel: RefCell::new(BTreeSet::new()), caja: Cell::new(None), copia: RefCell::new(Vec::new()), copia_desde: Cell::new(0), previa: Cell::new(None), vel_arr: RefCell::new(None), vel_ini: Cell::new((0.0, 0.0)), yo: RefCell::new(std::rc::Weak::new()), e: e.clone() });
        *r.yo.borrow_mut() = Rc::downgrade(&r);
        Self::conectar(&r);
        r
    }

    /// La región MIDI elegida: (pista, región).
    fn region(&self) -> Option<(usize, usize)> {
        let (k, j) = self.e.region.get()?;
        let pistas = self.e.pistas.borrow();
        pistas.get(k)?.clips.get(j)?.notes()?;
        Some((k, j))
    }

    fn sr(&self) -> f64 {
        self.e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64)
    }

    /// Frames de una semicorchea (la rejilla del roll).
    fn paso(&self) -> f64 {
        let (n, d) = self.e.metrica.get();
        let compas = 60.0 / self.e.bpm.get() as f64 * 4.0 / d as f64 * n as f64 * self.sr();
        compas / (n as f64 * 16.0 / d as f64)
    }

    /// Frame relativo al origen de la región bajo x, y tecla bajo y.
    fn tiempo_en(&self, x: f64) -> f64 {
        ((x - TECLADO + self.offx.get()) / self.zoom.get() * self.sr()).max(0.0)
    }

    fn tecla_en(&self, y: f64) -> u8 {
        (self.arriba.get() - ((y - REGLA) / self.alto_nota.get()).floor()).clamp(0.0, 127.0) as u8
    }

    fn x_de(&self, frames: f64) -> f64 {
        TECLADO + frames / self.sr() * self.zoom.get() - self.offx.get()
    }

    fn y_de(&self, k: u8) -> f64 {
        REGLA + (self.arriba.get() - k as f64) * self.alto_nota.get()
    }

    fn yo(&self) -> std::rc::Weak<Self> {
        self.yo.borrow().clone()
    }

    /// Hasta dónde llegan las notas (el carril de velocidades va debajo, si hay lugar).
    fn alto_notas(alto: f64) -> f64 {
        if alto > 190.0 { alto - CARRIL_VEL } else { alto }
    }
    /// Zona de los palitos del carril de velocidades: de arriba (127) a abajo (0).
    fn zona_vel(&self) -> Option<(f64, f64)> {
        let alto = self.area.height() as f64;
        let y0 = Self::alto_notas(alto);
        (y0 < alto).then_some((y0 + 18.0, alto - 6.0))
    }
    fn y_de_vel(&self, v: u8) -> f64 {
        let (a, b) = self.zona_vel().unwrap_or((0.0, 1.0));
        b - v as f64 / 127.0 * (b - a)
    }
    fn vel_de_y(&self, y: f64) -> u8 {
        let (a, b) = self.zona_vel().unwrap_or((0.0, 1.0));
        ((b - y) / (b - a).max(1.0) * 127.0).round().clamp(1.0, 127.0) as u8
    }

    /// Cambia las velocidades (índice → valor) sin rehacer el grafo; `confirmar` al final.
    fn poner_vel(&self, cambios: &[(usize, u8)]) {
        let Some(mut v) = self.marcadas() else { return };
        for &(i, vel) in cambios {
            if let Some((n, _)) = v.get_mut(i) {
                n.vel = vel.clamp(1, 127);
            }
        }
        self.poner_con(v);
    }

    /// Clic en el carril de velocidades.
    fn presionar_vel(&self, x: f64, y: f64, n_clics: i32, derecho: bool, mayus: bool) {
        let Some(v) = self.marcadas() else { return };
        self.vel_ini.set((x, y));
        // Palitos bajo el clic (a 4 px de su x): si hay elegidos ahí, esos; si no, el de punta
        // más cercana al clic (en un acorde, elige cuál).
        let bajo: Vec<usize> = v.iter().enumerate().filter(|(_, (n, _))| (self.x_de(n.start as f64) - x).abs() <= 4.0).map(|(i, _)| i).collect();
        if derecho {
            self.menu_vel(x, y);
            return;
        }
        if n_clics >= 2 && !bajo.is_empty() {
            self.escribir_vel(&bajo, x, y);
            return;
        }
        if mayus {
            self.e.paso(false);
            *self.vel_arr.borrow_mut() = Some(ArrVel::Recta { desde: (x, y), originales: v.iter().map(|(n, _)| n.vel).collect() });
            return;
        }
        if bajo.is_empty() {
            // Dibujar: la nota bajo el lápiz toma la altura.
            self.e.paso(false);
            self.dibujar_vel((x, y), (x, y));
            *self.vel_arr.borrow_mut() = Some(ArrVel::Dibujo { ultimo: (x, y) });
            return;
        }
        let elegidos_bajo: Vec<usize> = bajo.iter().copied().filter(|&i| v[i].1).collect();
        let tomado = if elegidos_bajo.is_empty() {
            let i = *bajo.iter().min_by(|&&a, &&b| (self.y_de_vel(v[a].0.vel) - y).abs().total_cmp(&(self.y_de_vel(v[b].0.vel) - y).abs())).unwrap();
            // Si la tomada no estaba elegida, queda sola elegida.
            let v2 = v.iter().enumerate().map(|(j, (n, _))| (*n, j == i)).collect();
            self.poner_con(v2);
            vec![i]
        } else {
            v.iter().enumerate().filter(|(_, (_, s))| *s).map(|(i, _)| i).collect()
        };
        let v = self.marcadas().unwrap_or_default();
        self.e.paso(false);
        let originales = tomado.iter().map(|&i| v[i].0.vel).collect();
        *self.vel_arr.borrow_mut() = Some(ArrVel::Palitos { cuales: tomado, originales });
    }

    /// Muestra un aviso corto en la línea de arriba del roll y después vuelve el texto de ayuda.
    fn avisar(&self, t: &str) {
        let antes = self.titulo.text().to_string();
        if antes == t {
            return;
        }
        self.titulo.set_text(t);
        let titulo = self.titulo.clone();
        let t = t.to_string();
        glib::timeout_add_local_once(std::time::Duration::from_millis(2500), move || {
            if titulo.text() == t {
                titulo.set_text(&antes);
            }
        });
    }

    /// Clic derecho en las notas: opciones para las elegidas y para pegar.
    fn menu_notas(&self, x: f64, y: f64) {
        let pop = gtk::Popover::new();
        pop.set_parent(&self.area);
        pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        pop.set_has_arrow(false);
        let caja = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let hay = self.hay_seleccion();
        let hay_copia = !self.copia.borrow().is_empty();
        type Accion = fn(&Roll) -> &'static str;
        let opciones: [(&str, &str, bool, Accion); 11] = [
            ("Borrar", "Supr", hay, |r| r.borrar()),
            ("Cortar", "Ctrl+X", hay, |r| r.copiar(true)),
            ("Copiar", "Ctrl+C", hay, |r| r.copiar(false)),
            ("Pegar en el cursor", "Ctrl+V", hay_copia, |r| r.pegar()),
            ("Duplicar a continuación", "Ctrl+D", hay, |r| r.duplicar()),
            ("Cuantizar el inicio", "", hay, |r| r.cuantizar(false)),
            ("Cuantizar inicio y final", "", hay, |r| r.cuantizar(true)),
            ("Subir una octava", "Mayús+↑", hay, |r| if r.transformar(false, |n| n.key = (n.key as i32 + 12).min(127) as u8) { "Una octava arriba" } else { "" }),
            ("Bajar una octava", "Mayús+↓", hay, |r| if r.transformar(false, |n| n.key = (n.key as i32 - 12).max(0) as u8) { "Una octava abajo" } else { "" }),
            ("Elegir todas", "Ctrl+A", true, |r| {
                if let Some(v) = r.marcadas() {
                    r.poner_con(v.into_iter().map(|(n, _)| (n, true)).collect());
                }
                ""
            }),
            ("Velocidad…", "", true, |_| "velocidad"),
        ];
        for (nombre, atajo, activo, accion) in opciones {
            let fila = gtk::Box::new(gtk::Orientation::Horizontal, 16);
            let l = gtk::Label::new(Some(nombre));
            l.set_xalign(0.0);
            l.set_hexpand(true);
            fila.append(&l);
            if !atajo.is_empty() {
                let a = gtk::Label::new(Some(atajo));
                a.add_css_class("info");
                fila.append(&a);
            }
            let b = gtk::Button::new();
            b.set_child(Some(&fila));
            b.add_css_class("flat");
            b.set_sensitive(activo);
            let (w, pop2) = (self.yo(), pop.clone());
            b.connect_clicked(move |_| {
                pop2.popdown();
                let Some(r) = w.upgrade() else { return };
                match accion(&r) {
                    "velocidad" => r.menu_vel(x, y),
                    "" => {}
                    t => r.avisar(t),
                }
                r.area.queue_draw();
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

    /// Las notas cuya x cae entre dos puntos del lápiz toman la altura de la línea entre ellos.
    fn dibujar_vel(&self, (xa, ya): (f64, f64), (xb, yb): (f64, f64)) {
        let Some(v) = self.marcadas() else { return };
        let (x0, x1) = (xa.min(xb) - 2.0, xa.max(xb) + 2.0);
        let (va, vb) = (self.vel_de_y(ya) as f64, self.vel_de_y(yb) as f64);
        let cambios: Vec<(usize, u8)> = v.iter().enumerate().filter_map(|(i, (n, _))| {
            let nx = self.x_de(n.start as f64);
            (nx >= x0 && nx <= x1).then(|| (i, nucleo::velocidad::en_recta(nx, (xa, va), (xb, vb))))
        }).collect();
        self.poner_vel(&cambios);
    }

    fn arrastrar_vel(&self, dx: f64, dy: f64) -> bool {
        let (x0, y0) = self.vel_ini.get();
        let (x, y) = (x0 + dx, y0 + dy);
        let mut ar = self.vel_arr.borrow_mut();
        match ar.as_mut() {
            None => return false,
            Some(ArrVel::Palitos { cuales, originales }) => {
                // Todas suben o bajan lo mismo que la tomada.
                let (a, b) = self.zona_vel().unwrap_or((0.0, 1.0));
                let d = (-dy / (b - a).max(1.0) * 127.0).round() as i32;
                let cambios: Vec<(usize, u8)> = cuales.iter().zip(originales.iter()).map(|(&i, &o)| (i, (o as i32 + d).clamp(1, 127) as u8)).collect();
                drop(ar);
                self.poner_vel(&cambios);
            }
            Some(ArrVel::Dibujo { ultimo }) => {
                let antes = *ultimo;
                *ultimo = (x, y);
                drop(ar);
                self.dibujar_vel(antes, (x, y));
            }
            Some(ArrVel::Recta { desde, originales }) => {
                let (desde, originales) = (*desde, originales.clone());
                drop(ar);
                let Some(v) = self.marcadas() else { return true };
                let (xa, xb) = (desde.0.min(x), desde.0.max(x));
                let (va, vb) = (self.vel_de_y(desde.1) as f64, self.vel_de_y(y) as f64);
                let cambios: Vec<(usize, u8)> = v.iter().enumerate().map(|(i, (n, _))| {
                    let nx = self.x_de(n.start as f64);
                    let nueva = if nx >= xa && nx <= xb { nucleo::velocidad::en_recta(nx, (desde.0, va), (x, vb)) } else { originales.get(i).copied().unwrap_or(n.vel) };
                    (i, nueva)
                }).collect();
                self.poner_vel(&cambios);
            }
        }
        true
    }

    /// Escribir el valor exacto de los palitos `cuales` (doble clic).
    fn escribir_vel(&self, cuales: &[usize], x: f64, y: f64) {
        let Some(v) = self.marcadas() else { return };
        let elegidos: Vec<usize> = cuales.iter().copied().filter(|&i| v[i].1).collect();
        let cuales = if elegidos.is_empty() { cuales.to_vec() } else { elegidos };
        let pop = gtk::Popover::new();
        pop.set_parent(&self.area);
        pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let caja = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        caja.append(&gtk::Label::new(Some("Velocidad")));
        let valor = gtk::Entry::new();
        valor.set_width_chars(5);
        valor.set_text(&v[cuales[0]].0.vel.to_string());
        caja.append(&valor);
        pop.set_child(Some(&caja));
        let w = self.yo();
        let aplicar = {
            let pop = pop.clone();
            move |s: &gtk::Entry| {
                let Ok(n) = s.text().trim().parse::<u8>() else { return };
                if let Some(r) = w.upgrade() {
                    r.e.paso(false);
                    r.poner_vel(&cuales.iter().map(|&i| (i, n)).collect::<Vec<_>>());
                    r.confirmar();
                }
                pop.popdown();
            }
        };
        valor.connect_activate(aplicar);
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
        valor.grab_focus();
        valor.select_region(0, -1);
    }

    /// Clic derecho en el carril: ajustes para las elegidas (o todas, si no hay elegidas).
    fn menu_vel(&self, x: f64, y: f64) {
        use nucleo::velocidad::Ajuste;
        let pop = gtk::Popover::new();
        pop.set_parent(&self.area);
        pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let rejilla = gtk::Grid::new();
        rejilla.set_row_spacing(4);
        rejilla.set_column_spacing(6);
        let titulo = gtk::Label::new(Some(if self.hay_seleccion() { "Velocidad de las notas elegidas" } else { "Velocidad de todas las notas" }));
        titulo.set_xalign(0.0);
        rejilla.attach(&titulo, 0, 0, 3, 1);
        let filas: [(&str, f64, f64, f64, fn(f64) -> Ajuste); 4] = [
            ("Sumar", -126.0, 126.0, 10.0, |v| Ajuste::Sumar(v as i32)),
            ("Escalar %", 1.0, 400.0, 110.0, |v| Ajuste::Escalar(v as f32)),
            ("Comprimir %", 0.0, 100.0, 50.0, |v| Ajuste::Comprimir(v as f32)),
            ("Al azar ±", 1.0, 64.0, 8.0, |v| Ajuste::Azar(v as u8, glib::random_int())),
        ];
        for (k, (nombre, min, max, inicial, ajuste)) in filas.into_iter().enumerate() {
            let fila = k as i32 + 1;
            let l = gtk::Label::new(Some(nombre));
            l.set_xalign(0.0);
            rejilla.attach(&l, 0, fila, 1, 1);
            let s = gtk::SpinButton::with_range(min, max, 1.0);
            s.set_value(inicial);
            rejilla.attach(&s, 1, fila, 1, 1);
            let b = gtk::Button::with_label("Aplicar");
            rejilla.attach(&b, 2, fila, 1, 1);
            let w = self.yo();
            b.connect_clicked(move |_| {
                let Some(r) = w.upgrade() else { return };
                let Some(mut v) = r.marcadas() else { return };
                let todas = !v.iter().any(|(_, s)| *s);
                let mut vels: Vec<u8> = v.iter().filter(|(_, s)| todas || *s).map(|(n, _)| n.vel).collect();
                nucleo::velocidad::ajustar(&mut vels, ajuste(s.value()));
                r.e.paso(false);
                let mut nuevas = vels.into_iter();
                for (n, s) in v.iter_mut() {
                    if todas || *s {
                        n.vel = nuevas.next().unwrap_or(n.vel);
                    }
                }
                r.poner_con(v);
                r.confirmar();
            });
        }
        pop.set_child(Some(&rejilla));
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }

    /// Las notas de la región (copia) y el origen de la región en frames de la canción.
    fn notas(&self) -> Option<(Vec<Note>, i64, u64, u64)> {
        let (k, j) = self.region()?;
        let pistas = self.e.pistas.borrow();
        let c = &pistas[k].clips[j];
        Some(((**c.notes()?).clone(), c.origin(), c.start, c.len))
    }

    /// Cambia las notas de la región, cada una con si queda elegida (sin rehacer el grafo hasta
    /// `confirmar`).
    fn poner_con(&self, v: Vec<(Note, bool)>) {
        let Some((k, j)) = self.region() else { return };
        let mut v = v;
        v.sort_by_key(|(n, _)| (n.start, n.key));
        *self.sel.borrow_mut() = v.iter().enumerate().filter(|(_, (_, s))| *s).map(|(i, _)| i).collect();
        let notas = v.into_iter().map(|(n, _)| n).collect();
        if let Some(c) = self.e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            c.src = Source::Midi(Arc::new(notas));
        }
        self.area.queue_draw();
    }

    /// Las notas de la región, cada una con si está elegida.
    fn marcadas(&self) -> Option<Vec<(Note, bool)>> {
        let (notas, _, _, _) = self.notas()?;
        let sel = self.sel.borrow();
        Some(notas.into_iter().enumerate().map(|(i, n)| (n, sel.contains(&i))).collect())
    }

    fn hay_seleccion(&self) -> bool {
        self.marcadas().is_some_and(|v| v.iter().any(|(_, s)| *s))
    }

    /// Aplica `f` a las notas elegidas (un paso de deshacer; `juntar` agrupa pulsaciones seguidas).
    fn transformar(&self, juntar: bool, f: impl Fn(&mut Note)) -> bool {
        let Some(mut v) = self.marcadas() else { return false };
        if !v.iter().any(|(_, s)| *s) {
            return false;
        }
        self.e.paso(juntar);
        for (n, s) in v.iter_mut() {
            if *s {
                f(n);
            }
        }
        self.poner_con(v);
        self.confirmar();
        true
    }

    /// Frames de un compás.
    fn compas(&self) -> f64 {
        let (n, d) = self.e.metrica.get();
        self.paso() * (n as f64 * 16.0 / d.max(1) as f64)
    }

    fn confirmar(&self) {
        self.e.cambios.set(true);
        self.e.reconstruir();
        let f = self.e.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    /// Nota bajo (x, y) y si está sobre su borde derecho.
    fn nota_en(&self, notas: &[Note], x: f64, y: f64) -> Option<(usize, bool)> {
        let tecla = self.tecla_en(y);
        notas.iter().enumerate().rev().find_map(|(i, n)| {
            let (x0, x1) = (self.x_de(n.start as f64), self.x_de((n.start + n.len) as f64));
            (n.key == tecla && x >= x0 && x <= x1.max(x0 + 4.0)).then_some((i, x > x1 - 6.0))
        })
    }

    fn tocar(&self, tecla: u8, vel: u8) {
        let Some(m) = self.e.motor.as_ref().map(|m| m.motor.clone()) else { return };
        if let Ok(mut tx) = m.midi_tx.lock() {
            let _ = tx.push([0x90, tecla, vel]);
        }
        glib::timeout_add_local_once(std::time::Duration::from_millis(260), move || {
            if let Ok(mut tx) = m.midi_tx.lock() {
                let _ = tx.push([0x80, tecla, 0]);
            }
        });
    }

    fn presionar(&self, x: f64, y: f64, n_clics: i32, derecho: bool, ctrl: bool, mayus: bool) {
        self.area.grab_focus();
        if y < REGLA {
            return;
        }
        if y >= Self::alto_notas(self.area.height() as f64) {
            if x >= TECLADO {
                self.presionar_vel(x, y, n_clics, derecho, mayus);
            }
            return;
        }
        if x < TECLADO {
            self.tocar(self.tecla_en(y), 100);
            return;
        }
        let Some(mut v) = self.marcadas() else { return };
        let notas: Vec<Note> = v.iter().map(|(n, _)| *n).collect();
        match self.nota_en(&notas, x, y) {
            // Clic derecho en una nota: la elige (si no estaba) y abre sus opciones.
            Some((i, _)) if derecho => {
                if !v[i].1 {
                    for (j, m) in v.iter_mut().enumerate() {
                        m.1 = j == i;
                    }
                    self.poner_con(v);
                }
                self.menu_notas(x, y);
            }
            Some((i, _)) if n_clics >= 2 => {
                // Borra la nota; si estaba elegida, todas las elegidas.
                self.e.paso(false);
                if v[i].1 {
                    v.retain(|(_, s)| !*s);
                } else {
                    v.remove(i);
                }
                self.poner_con(v);
                self.confirmar();
            }
            Some((i, _)) if ctrl => {
                v[i].1 = !v[i].1;
                self.poner_con(v);
            }
            Some((i, borde)) => {
                if !v[i].1 {
                    for (j, m) in v.iter_mut().enumerate() {
                        m.1 = j == i;
                    }
                }
                self.e.paso(false);
                let ancla = v[i].0;
                let (movidas, fijas): (Vec<&(Note, bool)>, Vec<_>) = v.iter().partition(|(_, s)| *s);
                *self.arrastre.borrow_mut() = Some(Arrastre { borde, fijas: fijas.into_iter().map(|m| m.0).collect(), movidas: movidas.into_iter().map(|m| m.0).collect(), ancla, sonada: ancla.key });
                self.poner_con(v);
                self.tocar(ancla.key, ancla.vel);
            }
            None if ctrl && !derecho => {
                // Rectángulo de selección.
                self.caja.set(Some((x, y, x, y)));
                for m in v.iter_mut() {
                    m.1 = false;
                }
                self.poner_con(v);
            }
            None if derecho => self.menu_notas(x, y),
            None if n_clics >= 2 => {
                // Doble clic en un lugar vacío: nota nueva en la rejilla, de dos semicorcheas; queda
                // elegida y tomada, para arrastrarla enseguida y alargarla.
                let paso = self.paso();
                let t = (self.tiempo_en(x) / paso).floor() * paso;
                let tecla = self.tecla_en(y);
                self.e.paso(false);
                let n = Note::new(t as u64, (paso * 2.0) as u64, tecla, 100);
                let fijas = notas;
                v = fijas.iter().map(|m| (*m, false)).collect();
                v.push((n, true));
                self.poner_con(v);
                *self.arrastre.borrow_mut() = Some(Arrastre { borde: true, fijas, movidas: vec![n], ancla: n, sonada: tecla });
                self.tocar(tecla, 100);
            }
            None => {
                for m in v.iter_mut() {
                    m.1 = false;
                }
                self.poner_con(v);
            }
        }
    }

    fn arrastrar(&self, dx: f64, dy: f64, fino: bool) {
        if self.arrastrar_vel(dx, dy) {
            return;
        }
        if let Some((x0, y0, _, _)) = self.caja.get() {
            let (x1, y1) = (x0 + dx, y0 + dy);
            self.caja.set(Some((x0, y0, x1, y1)));
            let (xa, xb, ya, yb) = (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1));
            if let Some(v) = self.marcadas() {
                let v = v
                    .into_iter()
                    .map(|(n, _)| {
                        let (nx0, nx1) = (self.x_de(n.start as f64), self.x_de((n.start + n.len) as f64).max(self.x_de(n.start as f64) + 4.0));
                        let ny = self.y_de(n.key);
                        (n, nx1 >= xa && nx0 <= xb && ny + self.alto_nota.get() >= ya && ny <= yb)
                    })
                    .collect();
                self.poner_con(v);
            }
            return;
        }
        let mut ar = self.arrastre.borrow_mut();
        let Some(a) = ar.as_mut() else { return };
        let paso = self.paso();
        let df = dx / self.zoom.get() * self.sr();
        let ajustar = |v: f64| if fino { v } else { (v / paso).round() * paso };
        let movidas: Vec<Note> = if a.borde {
            let dl = ajustar(a.ancla.len as f64 + df).max(paso / 4.0) - a.ancla.len as f64;
            a.movidas.iter().map(|n| Note { len: (n.len as f64 + dl).max(paso / 4.0) as u64, ..*n }).collect()
        } else {
            // Todas se mueven igual que la nota tomada, sin salirse del inicio ni del teclado.
            let min_ini = a.movidas.iter().map(|n| n.start).min().unwrap_or(0) as f64;
            let dt = (ajustar(a.ancla.start as f64 + df) - a.ancla.start as f64).max(-min_ini);
            let (kmin, kmax) = a.movidas.iter().fold((127i32, 0i32), |(p, q), n| (p.min(n.key as i32), q.max(n.key as i32)));
            let dk = (-(dy / self.alto_nota.get()).round() as i32).clamp(-kmin, 127 - kmax);
            let tecla = (a.ancla.key as i32 + dk) as u8;
            if tecla != a.sonada {
                a.sonada = tecla;
                self.tocar(tecla, a.ancla.vel);
            }
            a.movidas.iter().map(|n| Note { start: (n.start as f64 + dt).max(0.0) as u64, key: (n.key as i32 + dk) as u8, ..*n }).collect()
        };
        let v = a.fijas.iter().map(|n| (*n, false)).chain(movidas.into_iter().map(|n| (n, true))).collect();
        drop(ar);
        self.poner_con(v);
    }

    /// Si el piano roll tiene el foco y hay una región: entonces Supr, Ctrl+C/X/V y Ctrl+D son suyos.
    pub fn activo(&self) -> bool {
        self.area.has_focus() && self.region().is_some()
    }

    /// Borra las notas elegidas.
    pub fn borrar(&self) -> &'static str {
        let Some(mut v) = self.marcadas() else { return "Elige una región MIDI" };
        if !v.iter().any(|(_, s)| *s) {
            return "Elige notas primero (clic, Ctrl+clic, Ctrl+arrastrar o Ctrl+A)";
        }
        self.e.paso(false);
        v.retain(|(_, s)| !*s);
        self.poner_con(v);
        self.confirmar();
        "Notas borradas"
    }

    /// Copia las notas elegidas (y las borra si `cortar`).
    pub fn copiar(&self, cortar: bool) -> &'static str {
        let Some(v) = self.marcadas() else { return "Elige una región MIDI" };
        let elegidas: Vec<Note> = v.iter().filter(|(_, s)| *s).map(|(n, _)| *n).collect();
        let Some(desde) = elegidas.iter().map(|n| n.start).min() else { return "Elige notas primero (clic, Ctrl+clic, Ctrl+arrastrar o Ctrl+A)" };
        *self.copia.borrow_mut() = elegidas.iter().map(|n| Note { start: n.start - desde, ..*n }).collect();
        self.copia_desde.set(desde);
        if cortar {
            self.borrar();
            "Notas cortadas: Ctrl+V las pega en el cursor"
        } else {
            "Notas copiadas: Ctrl+V las pega en el cursor"
        }
    }

    /// Pega las notas copiadas en el cursor de reproducción (si está dentro de la región; si no,
    /// justo después de donde se copiaron). Quedan elegidas.
    pub fn pegar(&self) -> &'static str {
        let copia = self.copia.borrow().clone();
        if copia.is_empty() {
            return "No hay notas copiadas";
        }
        let Some((notas, origen, inicio, largo)) = self.notas() else { return "Elige una región MIDI" };
        let paso = self.paso();
        let cursor = self.e.motor.as_ref().map_or(-1, |m| m.motor.pos.load(Relaxed) as i64) - origen;
        let (ini, fin) = (inicio as i64 - origen, inicio as i64 - origen + largo as i64);
        let en = if cursor >= ini && cursor < fin {
            ((cursor as f64 / paso).floor() * paso).max(0.0) as u64
        } else {
            let span = copia.iter().map(|n| n.start + n.len).max().unwrap_or(0) as f64;
            self.copia_desde.get() + ((span / paso).ceil() * paso) as u64
        };
        self.e.paso(false);
        let v = notas.into_iter().map(|n| (n, false)).chain(copia.into_iter().map(|n| (Note { start: n.start + en, ..n }, true))).collect();
        self.poner_con(v);
        self.confirmar();
        "Notas pegadas"
    }

    /// Duplica las notas elegidas a continuación (redondeado al tiempo); la copia queda elegida.
    pub fn duplicar(&self) -> &'static str {
        let Some(v) = self.marcadas() else { return "Elige una región MIDI" };
        let elegidas: Vec<Note> = v.iter().filter(|(_, s)| *s).map(|(n, _)| *n).collect();
        let (Some(ini), Some(fin)) = (elegidas.iter().map(|n| n.start).min(), elegidas.iter().map(|n| n.start + n.len).max()) else {
            return "Elige notas primero (clic, Ctrl+clic, Ctrl+arrastrar o Ctrl+A)";
        };
        let (_, d) = self.e.metrica.get();
        let tiempo = self.paso() * (16 / d.max(1)).max(1) as f64;
        let salto = (((fin - ini) as f64 / tiempo).ceil().max(1.0) * tiempo) as u64;
        self.e.paso(false);
        let v = v.into_iter().map(|(n, _)| (n, false)).chain(elegidas.into_iter().map(|n| (Note { start: n.start + salto, ..n }, true))).collect();
        self.poner_con(v);
        self.confirmar();
        "Notas duplicadas"
    }

    /// Cuantiza a la semicorchea el inicio (y con `finales`, también el final) de las notas
    /// elegidas, o de todas si no hay elegidas.
    pub fn cuantizar(&self, finales: bool) -> &'static str {
        let Some(mut v) = self.marcadas() else { return "Elige una región MIDI" };
        if v.is_empty() {
            return "La región no tiene notas";
        }
        let todas = !v.iter().any(|(_, s)| *s);
        let paso = self.paso();
        let a_rejilla = |f: u64| ((f as f64 / paso).round() * paso) as u64;
        self.e.paso(false);
        for (n, s) in v.iter_mut() {
            if todas || *s {
                let fin = n.start + n.len;
                n.start = a_rejilla(n.start);
                n.len = if finales { a_rejilla(fin).saturating_sub(n.start).max(paso as u64) } else { n.len };
            }
        }
        self.poner_con(v);
        self.confirmar();
        match (todas, finales) {
            (true, false) => "Todas las notas cuantizadas a la semicorchea",
            (true, true) => "Inicio y final de todas las notas cuantizados",
            (false, false) => "Notas elegidas cuantizadas a la semicorchea",
            (false, true) => "Inicio y final de las notas elegidas cuantizados",
        }
    }

    /// Teclas propias del roll (con el foco en él).
    fn tecla(&self, tecla: gtk::gdk::Key, estado: gtk::gdk::ModifierType) -> bool {
        use gtk::gdk::{Key, ModifierType as M};
        let (ctrl, mayus) = (estado.contains(M::CONTROL_MASK), estado.contains(M::SHIFT_MASK));
        let paso = self.paso() as i64;
        let compas = self.compas() as i64;
        let mover = |dt: i64, dk: i32| {
            let Some(v) = self.marcadas() else { return false };
            let elegidas = v.iter().filter(|(_, s)| *s);
            let min_ini = elegidas.clone().map(|(n, _)| n.start).min().unwrap_or(0) as i64;
            let (kmin, kmax) = elegidas.fold((127i32, 0i32), |(p, q), (n, _)| (p.min(n.key as i32), q.max(n.key as i32)));
            let (dt, dk) = (dt.max(-min_ini), dk.clamp(-kmin, 127 - kmax));
            let hecho = self.transformar(true, |n| {
                n.start = (n.start as i64 + dt) as u64;
                n.key = (n.key as i32 + dk) as u8;
            });
            if hecho && dk != 0 && let Some(n) = self.marcadas().and_then(|v| v.into_iter().find(|(_, s)| *s)) {
                self.tocar(n.0.key, n.0.vel);
            }
            hecho
        };
        match tecla {
            Key::a | Key::A if ctrl => {
                if let Some(v) = self.marcadas() {
                    self.poner_con(v.into_iter().map(|(n, _)| (n, true)).collect());
                }
                true
            }
            Key::Escape => {
                self.sel.borrow_mut().clear();
                self.area.queue_draw();
                true
            }
            Key::Up if !ctrl => mover(0, if mayus { 12 } else { 1 }),
            Key::Down if !ctrl => mover(0, if mayus { -12 } else { -1 }),
            Key::Right if !ctrl => mover(if mayus { compas } else { paso }, 0),
            Key::Left if !ctrl => mover(if mayus { -compas } else { -paso }, 0),
            Key::Delete | Key::BackSpace | Key::KP_Delete if self.hay_seleccion() => {
                self.borrar();
                true
            }
            _ => false,
        }
    }

    pub fn tick(&self) {
        let r = self.region();
        if r != self.previa.get() {
            self.previa.set(r);
            self.sel.borrow_mut().clear();
            let texto = match r {
                Some((k, _)) => {
                    let pistas = self.e.pistas.borrow();
                    format!("PIANO ROLL · {} — doble clic: nota nueva o borrarla · clic derecho: opciones · Ctrl+arrastrar: elegir · arrastrar: mover/alargar · flechas: mover · Supr: borrar · rueda o carril de abajo: velocidad · Alt+rueda: alto de las notas", pistas[k].nombre)
                }
                None => "Elige una región MIDI (doble clic) para editar sus notas.".into(),
            };
            self.titulo.set_text(&texto);
            // Centrar la vista en las notas de la región.
            if let Some((notas, _, _, _)) = self.notas()
                && !notas.is_empty()
            {
                let (min, max) = notas.iter().fold((127u8, 0u8), |(a, b), n| (a.min(n.key), b.max(n.key)));
                let filas = ((self.area.height() as f64 - REGLA) / self.alto_nota.get()).max(12.0);
                self.arriba.set(((min as f64 + max as f64) / 2.0 + filas / 2.0).clamp(filas, 127.0));
            }
            self.offx.set(0.0);
            self.area.queue_draw();
        }
    }

    fn conectar(r: &Rc<Self>) {
        let w = Rc::downgrade(r);
        r.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(r) = w.upgrade() {
                r.dibujar(cr, ancho as f64, alto as f64);
            }
        });
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(r);
        gesto.connect_drag_update(move |g, dx, dy| {
            if let Some(r) = w.upgrade() {
                let fino = g.current_event_state().contains(gtk::gdk::ModifierType::SHIFT_MASK);
                r.arrastrar(dx, dy, fino);
            }
        });
        let w = Rc::downgrade(r);
        gesto.connect_drag_end(move |_, _, _| {
            let Some(r) = w.upgrade() else { return };
            if r.caja.take().is_some() {
                r.area.queue_draw();
            }
            if r.arrastre.borrow_mut().take().is_some() || r.vel_arr.borrow_mut().take().is_some() {
                r.confirmar();
            }
        });
        r.area.add_controller(gesto);
        // Doble clic y clic derecho: borrar la nota.
        let clic = gtk::GestureClick::new();
        clic.set_button(0);
        let w = Rc::downgrade(r);
        clic.connect_pressed(move |g, n, x, y| {
            let Some(r) = w.upgrade() else { return };
            // Todos los clics pasan por aquí (el arrastre solo mueve lo que se tomó).
            let derecho = g.current_button() == 3;
            let ctrl = g.current_event_state().contains(gtk::gdk::ModifierType::CONTROL_MASK);
            let mayus = g.current_event_state().contains(gtk::gdk::ModifierType::SHIFT_MASK);
            r.arrastre.borrow_mut().take();
            r.vel_arr.borrow_mut().take();
            r.caja.set(None);
            r.presionar(x, y, n, derecho, ctrl, mayus);
        });
        r.area.add_controller(clic);
        let teclas = gtk::EventControllerKey::new();
        let w = Rc::downgrade(r);
        teclas.connect_key_pressed(move |c, tecla, _, _| {
            let Some(r) = w.upgrade() else { return glib::Propagation::Proceed };
            if r.tecla(tecla, c.current_event_state()) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        r.area.add_controller(teclas);
        // Rueda: velocidad sobre una nota; si no, desplazar o zoom.
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let pos = Rc::new(Cell::new((0.0, 0.0)));
        let movimiento = gtk::EventControllerMotion::new();
        {
            let pos = pos.clone();
            movimiento.connect_motion(move |_, x, y| pos.set((x, y)));
        }
        r.area.add_controller(movimiento);
        let w = Rc::downgrade(r);
        rueda.connect_scroll(move |c, dx, dy| {
            let Some(r) = w.upgrade() else { return glib::Propagation::Proceed };
            let estado = c.current_event_state();
            let (x, y) = pos.get();
            if estado.contains(gtk::gdk::ModifierType::ALT_MASK) {
                // Alt+rueda: alto de las filas, sin mover la tecla que está bajo el mouse.
                let viejo = r.alto_nota.get();
                let d = if dy != 0.0 { dy } else { dx };
                let nuevo = (viejo * if d < 0.0 { 1.15 } else { 1.0 / 1.15 }).clamp(ALTO_NOTA_MIN, ALTO_NOTA_MAX);
                let tecla = r.arriba.get() - (y - REGLA) / viejo;
                r.alto_nota.set(nuevo);
                r.arriba.set((tecla + (y - REGLA) / nuevo).clamp(12.0, 127.0));
            } else if estado.contains(gtk::gdk::ModifierType::CONTROL_MASK) {
                let viejo = r.zoom.get();
                let nuevo = (viejo * if dy < 0.0 { 1.25 } else { 0.8 }).clamp(20.0, 2000.0);
                let t = (x - TECLADO + r.offx.get()) / viejo;
                r.zoom.set(nuevo);
                r.offx.set((t * nuevo - (x - TECLADO)).max(0.0));
            } else if estado.contains(gtk::gdk::ModifierType::SHIFT_MASK) || dx != 0.0 {
                let d = if dx != 0.0 { dx } else { dy };
                r.offx.set((r.offx.get() + d * 40.0).max(0.0));
            } else if let Some(mut v) = r.marcadas()
                && let Some((i, _)) = r.nota_en(&v.iter().map(|m| m.0).collect::<Vec<_>>(), x, y)
            {
                // Sobre una nota elegida cambia todas las elegidas; si no, solo esa.
                let todas = v[i].1;
                r.e.paso(true);
                for (j, (n, s)) in v.iter_mut().enumerate() {
                    if (todas && *s) || j == i {
                        n.vel = (n.vel as f64 - dy * 6.0).clamp(1.0, 127.0) as u8;
                    }
                }
                r.poner_con(v);
                r.confirmar();
            } else {
                r.arriba.set((r.arriba.get() - dy * 3.0).clamp(12.0, 127.0));
            }
            r.area.queue_draw();
            glib::Propagation::Stop
        });
        r.area.add_controller(rueda);
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto_total: f64) {
        cr.set_source_rgb(0.110, 0.110, 0.110);
        let _ = cr.paint();
        let alto = Self::alto_notas(alto_total);
        let _ = cr.save();
        cr.rectangle(0.0, 0.0, ancho, alto);
        cr.clip();
        let datos = self.notas();
        let primera = self.arriba.get().floor() as i32;
        let filas = ((alto - REGLA) / self.alto_nota.get()).ceil() as i32 + 1;
        // Filas: las teclas negras un poco más oscuras; línea en cada Do.
        for f in 0..filas {
            let k = primera - f;
            if !(0..=127).contains(&k) {
                continue;
            }
            let y = self.y_de(k as u8);
            if es_negra(k as u8) {
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.18);
                cr.rectangle(TECLADO, y, ancho - TECLADO, self.alto_nota.get());
                let _ = cr.fill();
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, if k % 12 == 0 { 0.10 } else { 0.035 });
            cr.rectangle(TECLADO, y + self.alto_nota.get() - 1.0, ancho - TECLADO, 1.0);
            let _ = cr.fill();
        }
        // Rejilla: semicorcheas, tiempos y compases.
        let paso = self.paso();
        let (n_compas, d) = self.e.metrica.get();
        let por_tiempo = (16 / d.max(1)).max(1) as i64;
        let por_compas = por_tiempo * n_compas as i64;
        let desde = (self.tiempo_en(TECLADO) / paso).floor() as i64;
        let hasta = (self.tiempo_en(ancho) / paso).ceil() as i64;
        let (fuera_ini, fuera_fin) = datos.as_ref().map_or((0.0, 0.0), |(_, origen, inicio, largo)| ((*inicio as i64 - origen) as f64, (*inicio as i64 - origen) as f64 + *largo as f64));
        for s in desde..=hasta {
            let x = self.x_de(s as f64 * paso);
            let a = if s % por_compas == 0 { 0.22 } else if s % por_tiempo == 0 { 0.09 } else { 0.035 };
            cr.set_source_rgba(1.0, 1.0, 1.0, a);
            cr.rectangle(x, REGLA, 1.0, alto - REGLA);
            let _ = cr.fill();
            if s % por_compas == 0 && x > TECLADO {
                cr.set_source_rgba(0.62, 0.62, 0.62, 1.0);
                texto(cr, x + 3.0, 13.0, &(s / por_compas + 1).to_string(), 9.0);
            }
        }
        // Fuera de la región: velo.
        cr.set_source_rgba(0.0, 0.0, 0.0, 0.28);
        if datos.is_some() {
            let x0 = self.x_de(fuera_ini).max(TECLADO);
            cr.rectangle(TECLADO, REGLA, (x0 - TECLADO).max(0.0), alto - REGLA);
            let x1 = self.x_de(fuera_fin).max(TECLADO);
            cr.rectangle(x1, REGLA, (ancho - x1).max(0.0), alto - REGLA);
        } else {
            cr.rectangle(TECLADO, REGLA, ancho - TECLADO, alto - REGLA);
        }
        let _ = cr.fill();
        // Notas: color por velocidad (de azul tenue a naranja).
        if let Some((notas, _, _, _)) = &datos {
            let sel = self.sel.borrow();
            for (i, n) in notas.iter().enumerate() {
                let (x0, x1) = (self.x_de(n.start as f64), self.x_de((n.start + n.len) as f64));
                if x1 < TECLADO || x0 > ancho {
                    continue;
                }
                let y = self.y_de(n.key);
                if y + self.alto_nota.get() < REGLA || y > alto {
                    continue;
                }
                let v = n.vel as f64 / 127.0;
                let x0c = x0.max(TECLADO);
                let elegida = sel.contains(&i);
                redondeado(cr, x0c, y + 1.0, (x1 - x0c).max(3.0), self.alto_nota.get() - 2.0, 2.5);
                let (rr, gg, bb) = (0.30 + 0.62 * v, 0.50 + 0.12 * v, 0.95 - 0.68 * v);
                if elegida {
                    // Elegida: más clara y con borde blanco, para que se vea siempre.
                    cr.set_source_rgb(rr + (1.0 - rr) * 0.35, gg + (1.0 - gg) * 0.35, bb + (1.0 - bb) * 0.35);
                    let _ = cr.fill_preserve();
                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    cr.set_line_width(1.5);
                    let _ = cr.stroke();
                } else {
                    cr.set_source_rgb(rr, gg, bb);
                    let _ = cr.fill();
                }
                // Con filas altas, el nombre de la nota adentro.
                if self.alto_nota.get() >= 18.0 && x1 - x0c > 26.0 {
                    cr.set_source_rgba(0.090, 0.090, 0.090, 0.85);
                    texto(cr, x0c + 4.0, y + self.alto_nota.get() / 2.0 + 3.5, &nombre_nota(n.key), 9.5);
                }
                // Barra de velocidad dentro de la nota.
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.55);
                cr.rectangle(x0c + 2.0, y + self.alto_nota.get() - 3.5, ((x1 - x0c - 4.0) * v).max(1.0), 1.5);
                let _ = cr.fill();
            }
        }
        // Rectángulo de selección.
        if let Some((x0, y0, x1, y1)) = self.caja.get() {
            cr.rectangle(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
            cr.set_source_rgba(0.70, 0.78, 0.65, 0.15);
            let _ = cr.fill_preserve();
            cr.set_source_rgba(0.45, 0.7, 1.0, 0.9);
            cr.set_line_width(1.0);
            let _ = cr.stroke();
        }
        // Teclado.
        for f in 0..filas {
            let k = primera - f;
            if !(0..=127).contains(&k) {
                continue;
            }
            let y = self.y_de(k as u8);
            if es_negra(k as u8) {
                cr.set_source_rgb(0.120, 0.120, 0.120);
            } else {
                cr.set_source_rgb(0.86, 0.88, 0.91);
            }
            cr.rectangle(0.0, y, TECLADO - 1.0, self.alto_nota.get() - 1.0);
            let _ = cr.fill();
            // Con filas altas, el nombre en cada tecla blanca; si no, solo en cada Do.
            let alto_fila = self.alto_nota.get();
            if k % 12 == 0 || (alto_fila >= 15.0 && !es_negra(k as u8)) {
                cr.set_source_rgb(0.25, 0.27, 0.32);
                let tam = (alto_fila * 0.6).clamp(8.0, 11.0);
                texto(cr, 4.0, y + alto_fila / 2.0 + tam * 0.35, &nombre_nota(k as u8), tam);
            }
        }
        // Regla.
        cr.set_source_rgb(0.157, 0.157, 0.157);
        cr.rectangle(0.0, 0.0, ancho, REGLA);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        cr.rectangle(0.0, REGLA - 1.0, ancho, 1.0);
        let _ = cr.fill();
        let _ = cr.restore();
        if alto < alto_total {
            self.dibujar_carril_vel(cr, ancho, alto, alto_total, datos.as_ref().map(|d| &d.0));
        }
        // Cursor de reproducción (relativo a la región).
        if let (Some((_, origen, _, _)), Some(m)) = (&datos, &self.e.motor) {
            let pos = m.motor.pos.load(Relaxed) as i64 - origen;
            let x = self.x_de(pos as f64);
            if x > TECLADO && x < ancho {
                cr.set_source_rgb(0.95, 0.95, 0.95);
                cr.rectangle(x, 0.0, 1.5, alto_total);
                let _ = cr.fill();
            }
        }
    }

    /// Carril de velocidades: fondo, líneas de 32/64/96/127, un palito por nota (las elegidas en
    /// blanco) y el valor de las elegidas.
    fn dibujar_carril_vel(&self, cr: &cairo::Context, ancho: f64, y0: f64, alto: f64, notas: Option<&Vec<Note>>) {
        cr.set_source_rgb(0.110, 0.110, 0.110);
        cr.rectangle(0.0, y0, ancho, alto - y0);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
        cr.rectangle(0.0, y0, ancho, 1.0);
        let _ = cr.fill();
        for v in [32u8, 64, 96, 127] {
            let y = self.y_de_vel(v);
            cr.set_source_rgba(1.0, 1.0, 1.0, if v == 64 { 0.08 } else { 0.04 });
            cr.rectangle(TECLADO, y, ancho - TECLADO, 1.0);
            let _ = cr.fill();
            cr.set_source_rgba(0.62, 0.62, 0.62, 0.8);
            texto(cr, TECLADO - 22.0, y + 3.0, &v.to_string(), 8.0);
        }
        let Some(notas) = notas else { return };
        let sel = self.sel.borrow();
        let base = self.y_de_vel(0);
        for (i, n) in notas.iter().enumerate() {
            let x = self.x_de(n.start as f64);
            if x < TECLADO - 2.0 || x > ancho {
                continue;
            }
            let y = self.y_de_vel(n.vel);
            let v = n.vel as f64 / 127.0;
            if sel.contains(&i) {
                cr.set_source_rgb(1.0, 1.0, 1.0);
            } else {
                cr.set_source_rgb(0.30 + 0.62 * v, 0.50 + 0.12 * v, 0.95 - 0.68 * v);
            }
            cr.rectangle(x - 1.0, y, 2.0, base - y);
            let _ = cr.fill();
            cr.arc(x, y, 3.0, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        }
        // Título y valor de las elegidas.
        let elegidas: Vec<u8> = notas.iter().enumerate().filter(|(i, _)| sel.contains(i)).map(|(_, n)| n.vel).collect();
        let t = match (elegidas.iter().min(), elegidas.iter().max()) {
            (Some(a), Some(b)) if a == b => format!("VELOCIDAD · {a}"),
            (Some(a), Some(b)) => format!("VELOCIDAD · {a}–{b} ({} notas)", elegidas.len()),
            _ => "VELOCIDAD · arrastra un palito · dibuja · Mayús: recta · doble clic: valor · clic derecho: más".into(),
        };
        cr.set_source_rgba(0.78, 0.78, 0.78, 1.0);
        texto(cr, TECLADO + 6.0, y0 + 13.0, &t, 9.0);
    }

    /// Para capturas (`QUANTUM_PRUEBA_ROLL`): agrega una pista de instrumento con cuatro acordes,
    /// la abre en el roll, elige las notas de arriba y deja un rectángulo de selección a la vista.
    pub fn prueba(&self) {
        // QUANTUM_ROLL_ALTO=px: alto de las filas (para ver las notas grandes en la captura).
        if let Some(a) = std::env::var("QUANTUM_ROLL_ALTO").ok().and_then(|v| v.parse::<f64>().ok()) {
            self.alto_nota.set(a.clamp(ALTO_NOTA_MIN, ALTO_NOTA_MAX));
        }
        let paso = self.paso() as u64;
        let mut notas = vec![];
        for (c, acorde) in [[60u8, 64, 67], [57, 60, 64], [53, 57, 60], [55, 59, 62]].iter().enumerate() {
            for &k in acorde {
                notas.push(Note::new(c as u64 * paso * 16, paso * 14, k, 70 + k / 2));
            }
        }
        let largo = paso * 64;
        let n = self.e.pistas.borrow().len();
        let clip = engine::Clip::new(Source::Midi(Arc::new(notas)), 0, largo);
        let p = nucleo::pista::Pista::nueva("Piano".into(), nucleo::pista::COLORES[n % nucleo::pista::COLORES.len()], nucleo::pista::TipoPista::Instrumento, vec![clip]);
        self.e.pistas.borrow_mut().push(p);
        self.e.elegida.set(Some(n));
        self.e.region.set(Some((n, 0)));
        self.e.reconstruir();
        self.tick();
        if let Some(v) = self.marcadas() {
            self.poner_con(v.into_iter().map(|(n, _)| (n, n.key >= 62)).collect());
        }
        let (x0, x1) = (self.x_de(paso as f64 * 31.0), self.x_de(paso as f64 * 52.0));
        self.caja.set(Some((x0, self.y_de(66), x1, self.y_de(58))));
    }

    /// Mientras suena, el cursor del roll se mueve.
    pub fn redibujar_si_suena(&self) {
        if self.previa.get().is_some() && self.e.motor.as_ref().is_some_and(|m| m.motor.playing.load(Relaxed)) {
            self.area.queue_draw();
        }
    }
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64) {
    cr.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(tam);
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

fn redondeado(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -std::f64::consts::FRAC_PI_2, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
    cr.arc(x + r, y + h - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
    cr.arc(x + r, y + r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
    cr.close_path();
}
