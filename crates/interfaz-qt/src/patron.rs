//! `Patron` para QML: las notas de la región MIDI elegida como una rejilla de pasos. Cada carril
//! es una nota (el kit de batería GM o notas seguidas desde una base) y cada columna un paso. Todo
//! se escribe como notas normales de la región: se guarda, suena y se exporta igual, y se sigue
//! editando en el piano roll.
//! - Clic prende o apaga el paso (QML pinta arrastrando); clic derecho: redobles (1 a 4 golpes).
//! - La velocidad de cada paso del carril elegido.
//! - Pasos, figura (con tresillos y puntillo), swing y gate reescriben el patrón.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(bool, hay)]
        #[qproperty(QString, titulo)]
        #[qproperty(QString, carriles)]
        #[qproperty(QString, celdas)]
        #[qproperty(i32, pasos)]
        #[qproperty(i32, figura)]
        #[qproperty(f64, swing)]
        #[qproperty(f64, gate)]
        #[qproperty(bool, bateria)]
        #[qproperty(i32, base)]
        #[qproperty(i32, carril)]
        #[qproperty(i32, sonando)]
        type Patron = super::PatronRust;

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>);
        #[qinvokable]
        fn poner(self: Pin<&mut Self>, carril: i32, paso: i32, prendido: bool);
        #[qinvokable]
        fn redoble(self: Pin<&mut Self>, carril: i32, paso: i32);
        #[qinvokable]
        fn velocidad(self: Pin<&mut Self>, paso: i32, v: i32);
        #[qinvokable]
        fn ajustes(self: Pin<&mut Self>, pasos: i32, figura: i32, swing: f64, gate: f64);
        #[qinvokable]
        #[cxx_name = "ponerBateria"]
        fn poner_bateria(self: Pin<&mut Self>, si: bool);
        #[qinvokable]
        #[cxx_name = "ponerBase"]
        fn poner_base(self: Pin<&mut Self>, base: i32);
        #[qinvokable]
        #[cxx_name = "elegirCarril"]
        fn elegir_carril(self: Pin<&mut Self>, i: i32);
        #[qinvokable]
        fn repetir(self: Pin<&mut Self>);
        #[qinvokable]
        fn llenar(self: Pin<&mut Self>, carril: i32, cada: i32);
        #[qinvokable]
        fn azar(self: Pin<&mut Self>, carril: i32);
        #[qinvokable]
        fn correr(self: Pin<&mut Self>, carril: i32, pasos: i32);
        #[qinvokable]
        fn limpiar(self: Pin<&mut Self>, carril: i32);
        #[qinvokable]
        #[cxx_name = "velocidadCelda"]
        fn velocidad_celda(self: Pin<&mut Self>, carril: i32, paso: i32, v: i32);
        #[qinvokable]
        fn tocar(self: Pin<&mut Self>, carril: i32);
        /// Probabilidad (%) del paso en el carril elegido.
        #[qinvokable]
        fn probabilidad(self: Pin<&mut Self>, paso: i32, p: i32);
        /// Condición por vuelta del paso en el carril elegido (índice en `condiciones()`).
        #[qinvokable]
        fn condicion(self: Pin<&mut Self>, paso: i32, i: i32);
        /// Los nombres de las condiciones, en orden.
        #[qinvokable]
        fn condiciones(self: &Self) -> QString;
        /// Crea un patrón de batería: una pista de instrumento con la caja de ritmos de QUANTUM y
        /// una región MIDI vacía en el cursor.
        #[qinvokable]
        fn crear(self: Pin<&mut Self>);
        /// Un sonido propio (archivo de audio) para el carril.
        #[qinvokable]
        #[cxx_name = "ponerSonido"]
        fn poner_sonido(self: Pin<&mut Self>, carril: i32, ruta: &QString);
        /// El carril vuelve al sonido de QUANTUM.
        #[qinvokable]
        #[cxx_name = "sonidoQuantum"]
        fn sonido_quantum(self: Pin<&mut Self>, carril: i32);
        /// Toca el patrón en bucle (otra vez: lo para).
        #[qinvokable]
        #[cxx_name = "tocarPatron"]
        fn tocar_patron(self: Pin<&mut Self>);
        /// Los kits para el patrón: la batería sintetizada de QUANTUM y las librerías de batería y
        /// percusión (instaladas o para descargar), con cuál usa la pista.
        #[qinvokable]
        fn kits(self: &Self) -> QString;
        /// Cambia el kit de la pista del patrón («quantum» o el id de una librería).
        #[qinvokable]
        #[cxx_name = "ponerKit"]
        fn poner_kit(self: Pin<&mut Self>, id: &QString);
        /// Pasa el patrón a audio (con los efectos de la pista) en una pista nueva.
        #[qinvokable]
        #[cxx_name = "aAudio"]
        fn a_audio(self: Pin<&mut Self>);
    }
}

use crate::estado::{self, Estado};
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use engine::Note;
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

const CARRILES: usize = 16;
/// Kit de batería General MIDI, con los más usados arriba.
const BATERIA: [(u8, &str); CARRILES] = [
    (36, "Bombo"), (38, "Caja"), (39, "Palmas"), (37, "Aro"), (42, "Hi-hat cerrado"), (44, "Hi-hat pedal"),
    (46, "Hi-hat abierto"), (40, "Caja 2"), (50, "Tom agudo"), (48, "Tom alto"), (47, "Tom medio"), (45, "Tom bajo"),
    (43, "Tom de piso"), (41, "Tom grave"), (49, "Crash"), (51, "Ride"),
];
/// Figuras del paso: (nombre, negras que dura).
pub const FIGURAS: [(&str, f64); 8] = [("1/4", 1.0), ("1/8", 0.5), ("1/16", 0.25), ("1/32", 0.125), ("1/64", 0.0625), ("1/8 tresillo", 1.0 / 3.0), ("1/16 tresillo", 1.0 / 6.0), ("1/16 puntillo", 0.375)];

pub fn nombre_nota(k: u8) -> String {
    const N: [&str; 12] = ["Do", "Do#", "Re", "Re#", "Mi", "Fa", "Fa#", "Sol", "Sol#", "La", "La#", "Si"];
    format!("{}{}", N[k as usize % 12], k as i32 / 12 - 1)
}

#[derive(Clone, Copy, PartialEq)]
struct Ajustes {
    pasos: usize,
    figura: usize,
    swing: f64,
    gate: f64,
}

/// Lo que hay en cada celda (nota, paso): redobles, velocidad, probabilidad (%) y condición por
/// vuelta del bucle (`engine::CONDICIONES`).
type Rejilla = HashMap<(u8, usize), (u8, u8, u8, u8)>;

pub struct PatronRust {
    hay: bool,
    titulo: QString,
    carriles: QString,
    celdas: QString,
    pasos: i32,
    figura: i32,
    swing: f64,
    gate: f64,
    bateria: bool,
    base: i32,
    carril: i32,
    sonando: i32,
    version: u64,
    /// La pista que se mostró la última vez (al cambiar, el modo se ajusta a su instrumento).
    pista_vista: Option<(usize, String)>,
}

impl Default for PatronRust {
    fn default() -> Self {
        Self { hay: false, titulo: QString::default(), carriles: QString::default(), celdas: QString::default(), pasos: 16, figura: 2, swing: 0.0, gate: 0.8, bateria: true, base: 48, carril: 0, sonando: -1, version: u64::MAX, pista_vista: None }
    }
}

/// La región MIDI elegida: (pista, región, notas, offset, largo, inicio).
fn region(e: &Estado) -> Option<(usize, usize, Vec<Note>, u64, u64, u64)> {
    let (k, j) = crate::pianoroll::region_de(e)?;
    let pistas = e.pistas.borrow();
    let c = pistas.get(k)?.clips.get(j)?;
    Some((k, j, (**c.notes()?).clone(), c.offset, c.len, c.start))
}

impl qobject::Patron {
    fn ajustes_de(&self) -> Ajustes {
        Ajustes { pasos: self.pasos().clamp(&1, &64).to_owned() as usize, figura: (*self.figura()).clamp(0, FIGURAS.len() as i32 - 1) as usize, swing: *self.swing(), gate: *self.gate() }
    }

    fn paso_frames(e: &Estado, a: Ajustes) -> f64 {
        60.0 / e.bpm.get() as f64 * e.sr() as f64 * FIGURAS[a.figura].1
    }

    fn inicio_paso(e: &Estado, a: Ajustes, offset: u64, s: usize) -> f64 {
        let paso = Self::paso_frames(e, a);
        offset as f64 + s as f64 * paso + if s % 2 == 1 { a.swing * paso * 0.5 } else { 0.0 }
    }

    fn teclas(&self) -> Vec<(u8, String)> {
        if *self.bateria() {
            BATERIA.iter().map(|(k, n)| (*k, n.to_string())).collect()
        } else {
            let b = *self.base() as usize;
            (0..CARRILES).rev().map(|i| ((b + i).min(127) as u8, nombre_nota((b + i).min(127) as u8))).collect()
        }
    }

    fn leer(e: &Estado, a: Ajustes) -> Rejilla {
        let mut rej = Rejilla::new();
        let Some((_, _, notas, offset, _, _)) = region(e) else { return rej };
        let paso = Self::paso_frames(e, a);
        for s in 0..a.pasos {
            let t = Self::inicio_paso(e, a, offset, s);
            let fin = (t + paso * 0.9).min(Self::inicio_paso(e, a, offset, s + 1) - paso * 0.1);
            for n in notas.iter().filter(|n| (n.start as f64) >= t - paso * 0.25 && (n.start as f64) < fin) {
                let c = rej.entry((n.key, s)).or_insert((0, n.vel, n.prob, n.cond));
                c.0 = (c.0 + 1).min(4);
                c.1 = c.1.max(n.vel);
            }
        }
        rej
    }

    /// Escribe la rejilla: quita las notas de los pasos (leídos con `viejo`) y pone las de `rej` con
    /// `a`. Las notas fuera del patrón no se tocan; la región crece si no entra.
    fn escribir(e: &Estado, rej: &Rejilla, viejo: Ajustes, a: Ajustes) {
        // Pista de instrumento sin región: se crea una en el cursor con lo que se escribe.
        if region(e).is_none()
            && let Some(k) = Self::pista_instrumento(e)
        {
            e.crear_region_midi(k, None, Self::compases(e, a));
        }
        let Some((k, j, notas, offset, largo, _)) = region(e) else { return };
        let (pv, pn) = (Self::paso_frames(e, viejo), Self::paso_frames(e, a));
        let fin_viejo = Self::inicio_paso(e, viejo, offset, 0) + viejo.pasos as f64 * pv;
        let ini = offset as f64 - pv * 0.25;
        let mut quedan: Vec<Note> = notas.into_iter().filter(|n| (n.start as f64) < ini || (n.start as f64) >= fin_viejo - pv * 0.25).collect();
        for (&(tecla, s), &(golpes, vel, prob, cond)) in rej {
            if s >= a.pasos {
                continue;
            }
            let t = Self::inicio_paso(e, a, offset, s);
            let golpes = golpes.max(1) as f64;
            for g in 0..golpes as usize {
                let inicio = t + g as f64 * pn / golpes;
                quedan.push(Note { prob: prob.min(100), cond, ..Note::new(inicio.max(0.0) as u64, (pn / golpes * a.gate).max(1.0) as u64, tecla, vel.max(1)) });
            }
        }
        quedan.sort_by_key(|n| (n.start, n.key));
        let necesario = (a.pasos as f64 * pn).ceil() as u64;
        if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
            c.src = engine::Source::Midi(Arc::new(quedan));
            c.len = largo.max(necesario);
        }
        e.cambios.set(true);
        e.reconstruir();
    }

    fn refrescar(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().version = u64::MAX;
        self.as_mut().actualizar();
    }

    /// Batería o notas según el instrumento de la pista: un kit (la batería de QUANTUM, un kit
    /// propio o una librería de batería o percusión) va por carriles de batería; los demás, por
    /// notas desde donde suena el instrumento (una librería, desde su tecla más grave).
    fn modo_de(e: &Estado, k: usize) -> (bool, i32) {
        let pistas = e.pistas.borrow();
        let Some(p) = pistas.get(k) else { return (true, 48) };
        let kit_lib = p.libreria.as_deref().and_then(|id| nucleo::librerias::CATALOGO.iter().find(|l| l.id == id)).is_some_and(|l| l.categoria == "Baterías" || l.categoria == "Percusión");
        let kit = p.plugin.is_none() && (kit_lib || crate::kit::sfz_de(p).is_some() || (p.sampler.is_none() && p.synth.as_ref().is_some_and(|s| s.kit.load(Relaxed))));
        if kit {
            return (true, 48);
        }
        let base = match (&p.plugin, &p.sampler) {
            (None, Some(s)) => s.rango().map_or(60, |(lo, _)| ((lo as i32 + 11) / 12 * 12).clamp(0, 111)),
            _ => 60,
        };
        (false, base)
    }

    fn actualizar(mut self: Pin<&mut Self>) {
        // Al cambiar de pista, el modo sigue a su instrumento.
        let (pista, modo) = estado::con(|e| {
            let k = crate::pianoroll::region_de(e).map(|r| r.0).or_else(|| Self::pista_instrumento(e));
            // La pista y su instrumento (si se cambia el instrumento, también se ajusta).
            let clave = k.map(|k| (k, e.pistas.borrow().get(k).and_then(crate::arreglo::instrumento_txt).unwrap_or_default()));
            (clave, k.map(|k| Self::modo_de(e, k)))
        });
        if pista != self.rust().pista_vista {
            self.as_mut().rust_mut().pista_vista = pista;
            if let Some((bateria, base)) = modo {
                self.as_mut().set_bateria(bateria);
                if !bateria {
                    self.as_mut().set_base(base);
                }
                self.as_mut().rust_mut().version = u64::MAX;
            }
        }
        let a = self.ajustes_de();
        let (version, hay, titulo, sonando) = estado::con(|e| {
            let r = region(e);
            let titulo = crate::pianoroll::region_de(e).and_then(|(k, _)| e.pistas.borrow().get(k).map(|p| p.nombre.clone())).unwrap_or_default();
            // El paso que suena (si el cursor está dentro del patrón).
            let sonando = r.as_ref().and_then(|(_, _, _, offset, _, start)| {
                let m = e.motor.as_ref()?;
                let pos = m.pos.load(Relaxed) as f64 - *start as f64 + *offset as f64;
                let paso = Self::paso_frames(e, a);
                let s = ((pos - *offset as f64) / paso).floor();
                (s >= 0.0 && (s as usize) < a.pasos && m.playing.load(Relaxed)).then_some(s as i32)
            });
            let pista = if r.is_none() { Self::pista_instrumento(e) } else { None };
            let titulo = match pista {
                Some(k) => format!("{} (sin región: se crea al tocar un paso)", e.pistas.borrow()[k].nombre),
                None => titulo,
            };
            (e.version.get(), r.is_some() || pista.is_some(), titulo, sonando.unwrap_or(-1))
        });
        if *self.sonando() != sonando {
            self.as_mut().set_sonando(sonando);
        }
        if version == self.rust().version {
            return;
        }
        self.as_mut().rust_mut().version = version;
        if *self.hay() != hay {
            self.as_mut().set_hay(hay);
        }
        self.as_mut().set_titulo(QString::from(&titulo));
        // El nombre del sonido de cada carril, si la pista tiene un kit propio.
        let sonidos: HashMap<u8, String> = estado::con(|e| {
            let k = crate::pianoroll::region_de(e).map(|r| r.0).or(e.elegida.get())?;
            let pistas = e.pistas.borrow();
            let s = pistas.get(k)?.sampler.as_ref()?;
            Some(s.key_names.iter().cloned().collect())
        })
        .unwrap_or_default();
        let bateria = *self.bateria();
        let carriles = json!(self.teclas().iter().map(|(k, n)| {
            let propio = sonidos.get(k).filter(|s| bateria && *s != n).cloned().unwrap_or_default();
            json!({ "tecla": k, "nombre": n, "sonido": propio })
        }).collect::<Vec<_>>()).to_string();
        if self.carriles().to_string() != carriles {
            self.as_mut().set_carriles(QString::from(&carriles));
        }
        let rej = estado::con(|e| Self::leer(e, a));
        let mut mapa = serde_json::Map::new();
        for ((k, s), (g, v, pr, co)) in rej {
            mapa.insert(format!("{k}:{s}"), json!([g, v, pr, co]));
        }
        let celdas = serde_json::Value::Object(mapa).to_string();
        if self.celdas().to_string() != celdas {
            self.as_mut().set_celdas(QString::from(&celdas));
        }
    }

    fn tecla_de(&self, carril: i32) -> Option<u8> {
        self.teclas().get(carril.max(0) as usize).map(|t| t.0)
    }

    fn poner(mut self: Pin<&mut Self>, carril: i32, paso: i32, prendido: bool) {
        let Some(tecla) = self.tecla_de(carril) else { return };
        if prendido {
            self.asegurar();
        }
        let a = self.ajustes_de();
        estado::con(|e| {
            let mut rej = Self::leer(e, a);
            let clave = (tecla, paso.max(0) as usize);
            if prendido == rej.contains_key(&clave) {
                return;
            }
            e.paso(true);
            if prendido {
                rej.insert(clave, (1, 100, 100, 0));
                e.nota(tecla, 100);
                let m = e.motor.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    if let Some(m) = m
                        && let Ok(mut tx) = m.midi_tx.lock()
                    {
                        let _ = tx.push([0x80, tecla, 0]);
                    }
                });
            } else {
                rej.remove(&clave);
            }
            Self::escribir(e, &rej, a, a);
        });
        self.as_mut().set_carril(carril);
        self.as_mut().refrescar();
    }

    /// Clic derecho: 1, 2, 3, 4 golpes dentro del paso (y vuelta a 1).
    fn redoble(mut self: Pin<&mut Self>, carril: i32, paso: i32) {
        let Some(tecla) = self.tecla_de(carril) else { return };
        let a = self.ajustes_de();
        estado::con(|e| {
            let mut rej = Self::leer(e, a);
            let c = rej.entry((tecla, paso.max(0) as usize)).or_insert((0, 100, 100, 0));
            c.0 = if c.0 >= 4 { 1 } else { c.0 + 1 };
            e.paso(false);
            Self::escribir(e, &rej, a, a);
        });
        self.as_mut().refrescar();
    }

    fn velocidad(mut self: Pin<&mut Self>, paso: i32, v: i32) {
        let Some(tecla) = self.tecla_de(*self.carril()) else { return };
        let a = self.ajustes_de();
        estado::con(|e| {
            let mut rej = Self::leer(e, a);
            if let Some(c) = rej.get_mut(&(tecla, paso.max(0) as usize)) {
                e.paso(true);
                c.1 = v.clamp(1, 127) as u8;
                Self::escribir(e, &rej, a, a);
            }
        });
        self.as_mut().refrescar();
    }

    /// Cambia pasos, figura, swing o gate y reescribe el patrón con ellos.
    fn ajustes(mut self: Pin<&mut Self>, pasos: i32, figura: i32, swing: f64, gate: f64) {
        let viejo = self.ajustes_de();
        let nuevo = Ajustes { pasos: pasos.clamp(1, 64) as usize, figura: figura.clamp(0, FIGURAS.len() as i32 - 1) as usize, swing: swing.clamp(0.0, 0.75), gate: gate.clamp(0.05, 1.0) };
        estado::con(|e| {
            let rej = Self::leer(e, viejo);
            if !rej.is_empty() {
                e.paso(true);
                Self::escribir(e, &rej, viejo, nuevo);
            }
        });
        self.as_mut().set_pasos(nuevo.pasos as i32);
        self.as_mut().set_figura(nuevo.figura as i32);
        self.as_mut().set_swing(nuevo.swing);
        self.as_mut().set_gate(nuevo.gate);
        self.as_mut().refrescar();
    }

    fn poner_bateria(mut self: Pin<&mut Self>, si: bool) {
        self.as_mut().set_bateria(si);
        self.as_mut().refrescar();
    }

    fn poner_base(mut self: Pin<&mut Self>, base: i32) {
        self.as_mut().set_base(base.clamp(0, 111));
        self.as_mut().refrescar();
    }

    fn elegir_carril(mut self: Pin<&mut Self>, i: i32) {
        self.as_mut().set_carril(i.clamp(0, CARRILES as i32 - 1));
    }

    /// Cambia la rejilla con `f` (un paso para deshacer) y la vuelve a escribir.
    fn con_rejilla(mut self: Pin<&mut Self>, f: impl FnOnce(&mut Rejilla, usize)) {
        self.asegurar();
        let a = self.ajustes_de();
        estado::con(|e| {
            if region(e).is_none() {
                return;
            }
            let mut rej = Self::leer(e, a);
            f(&mut rej, a.pasos);
            e.paso(false);
            Self::escribir(e, &rej, a, a);
        });
        self.as_mut().refrescar();
    }

    /// Prende un paso cada `cada` en el carril (borra los demás de ese carril).
    fn llenar(self: Pin<&mut Self>, carril: i32, cada: i32) {
        let Some(t) = self.tecla_de(carril) else { return };
        let cada = cada.max(1) as usize;
        self.con_rejilla(|rej, pasos| {
            rej.retain(|(k, _), _| *k != t);
            for s in (0..pasos).step_by(cada) {
                rej.insert((t, s), (1, 100, 100, 0));
            }
        });
    }

    /// Pasos al azar en el carril (uno de cada tres, más o menos), con velocidades variadas.
    fn azar(self: Pin<&mut Self>, carril: i32) {
        let Some(t) = self.tecla_de(carril) else { return };
        let mut semilla = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64) | 1;
        let mut azar = move || {
            semilla ^= semilla << 13;
            semilla ^= semilla >> 7;
            semilla ^= semilla << 17;
            semilla
        };
        self.con_rejilla(|rej, pasos| {
            rej.retain(|(k, _), _| *k != t);
            for s in 0..pasos {
                if azar() % 3 == 0 {
                    rej.insert((t, s), (1, (70 + azar() % 57) as u8, 100, 0));
                }
            }
        });
    }

    /// Corre el carril `pasos` lugares (a la derecha si es positivo), dando la vuelta.
    fn correr(self: Pin<&mut Self>, carril: i32, pasos: i32) {
        let Some(t) = self.tecla_de(carril) else { return };
        self.con_rejilla(|rej, n| {
            let del: Vec<(usize, (u8, u8, u8, u8))> = rej.iter().filter(|((k, _), _)| *k == t).map(|((_, s), v)| (*s, *v)).collect();
            rej.retain(|(k, _), _| *k != t);
            for (s, v) in del {
                let nuevo = (s as i64 + pasos as i64).rem_euclid(n as i64) as usize;
                rej.insert((t, nuevo), v);
            }
        });
    }

    /// Borra el carril (o todo el patrón con −1).
    fn limpiar(self: Pin<&mut Self>, carril: i32) {
        let t = if carril < 0 { None } else { self.tecla_de(carril) };
        self.con_rejilla(|rej, _| match t {
            Some(t) => rej.retain(|(k, _), _| *k != t),
            None => rej.clear(),
        });
    }

    /// Cambia la celda (`paso`) del carril elegido con `f`, si está prendida.
    fn con_celda(mut self: Pin<&mut Self>, paso: i32, f: impl FnOnce(&mut (u8, u8, u8, u8))) {
        let Some(tecla) = self.tecla_de(*self.carril()) else { return };
        let a = self.ajustes_de();
        estado::con(|e| {
            let mut rej = Self::leer(e, a);
            if let Some(c) = rej.get_mut(&(tecla, paso.max(0) as usize)) {
                e.paso(true);
                f(c);
                Self::escribir(e, &rej, a, a);
            }
        });
        self.as_mut().refrescar();
    }

    fn probabilidad(self: Pin<&mut Self>, paso: i32, p: i32) {
        self.con_celda(paso, |c| c.2 = p.clamp(0, 100) as u8);
    }

    fn condicion(self: Pin<&mut Self>, paso: i32, i: i32) {
        let Some(&(codigo, _)) = engine::CONDICIONES.get(i.max(0) as usize) else { return };
        self.con_celda(paso, |c| c.3 = codigo);
    }

    fn condiciones(&self) -> QString {
        QString::from(&json!(engine::CONDICIONES.iter().map(|c| json!({ "codigo": c.0, "nombre": c.1 })).collect::<Vec<_>>()).to_string())
    }

    /// La velocidad de una celda (arrastrar con Mayús sobre ella, como en los secuenciadores).
    fn velocidad_celda(mut self: Pin<&mut Self>, carril: i32, paso: i32, v: i32) {
        self.as_mut().set_carril(carril);
        self.as_mut().velocidad(paso, v);
    }

    /// Hace sonar la nota del carril (clic en su nombre).
    fn tocar(mut self: Pin<&mut Self>, carril: i32) {
        let Some(t) = self.tecla_de(carril) else { return };
        self.as_mut().set_carril(carril);
        estado::con(|e| {
            e.nota(t, 100);
            let m = e.motor.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(200));
                if let Some(m) = m
                    && let Ok(mut tx) = m.midi_tx.lock()
                {
                    let _ = tx.push([0x80, t, 0]);
                }
            });
        });
    }

    fn crear(mut self: Pin<&mut Self>) {
        let a = self.ajustes_de();
        // En la pista de instrumento elegida: una región nueva ahí (no otra pista).
        let en_pista = estado::con(|e| {
            let k = Self::pista_instrumento(e)?;
            let compases = Self::compases(e, a);
            let vacia = e.pistas.borrow().get(k).is_some_and(|p| p.clips.is_empty() && p.plugin.is_none() && p.sampler.is_none());
            e.crear_region_midi(k, None, compases)?;
            if vacia {
                Self::kit_sintetizado(e, k);
            }
            let nombre = e.pistas.borrow()[k].nombre.clone();
            e.avisar(format!("Patrón nuevo en «{nombre}»"));
            Some(())
        });
        if en_pista.is_some() {
            self.refrescar();
            return;
        }
        estado::con(|e| {
            e.paso(false);
            let sr = e.sr() as f64;
            let (num, den) = e.metrica.get();
            let compas = 60.0 / e.bpm.get() as f64 * sr * 4.0 / den as f64 * num as f64;
            let pos = e.motor.as_ref().map_or(0, |m| m.pos.load(Relaxed)) as f64;
            let inicio = ((pos / compas).floor() * compas).max(0.0) as u64;
            let largo = (Self::paso_frames(e, a) * a.pasos as f64).max(compas).ceil() as u64;
            let n = e.pistas.borrow().iter().filter(|p| p.nombre.starts_with("Patrón")).count() + 1;
            let clip = engine::Clip::new(engine::Source::Midi(Arc::new(vec![])), inicio, largo);
            let k = {
                let mut pistas = e.pistas.borrow_mut();
                let color = nucleo::pista::COLORES[(pistas.len() + 3) % nucleo::pista::COLORES.len()];
                let mut p = nucleo::pista::Pista::nueva(format!("Patrón {n}"), color, nucleo::pista::TipoPista::Instrumento, vec![clip]);
                let s = p.synth.get_or_insert_with(|| Arc::new(engine::Synth::default()));
                s.kit.store(true, Relaxed);
                let mut t = project::TrackState::default();
                t.kind = project::TrackKind::Midi;
                t.instrument = "synth:kit".into();
                p.original = Some(t);
                p.icono = "bateria".into();
                pistas.push(p);
                pistas.len() - 1
            };
            e.elegida.set(Some(k));
            e.region.set(Some((k, 0)));
            e.cambio();
            e.reconstruir();
            e.avisar(format!("Patrón {n} listo: toca los pasos para armar el ritmo"));
            // Con una batería de sonidos reales instalada, el patrón suena con ella.
            if let Some(id) = Self::kit_instalado() {
                e.usar_libreria(Some(k), id);
            }
        });
        self.as_mut().set_bateria(true);
        self.refrescar();
    }

    /// Si la pista elegida es de instrumento y no tiene región MIDI, crea una en el cursor. En modo
    /// batería, si la pista suena con el sintetizador y no tenía otras regiones, lo pone como caja
    /// de ritmos.
    fn asegurar(&self) {
        let a = self.ajustes_de();
        let bateria = *self.bateria();
        estado::con(|e| {
            if region(e).is_some() {
                return;
            }
            let Some(k) = Self::pista_instrumento(e) else { return };
            let vacia = e.pistas.borrow().get(k).is_some_and(|p| p.clips.is_empty() && p.plugin.is_none() && p.sampler.is_none());
            e.crear_region_midi(k, None, Self::compases(e, a));
            if bateria && vacia {
                Self::kit_sintetizado(e, k);
            }
        });
    }

    /// El sintetizador de la pista como caja de ritmos (y así se guarda).
    fn kit_sintetizado(e: &Estado, k: usize) {
        if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
            let s = p.synth.get_or_insert_with(|| Arc::new(engine::Synth::default()));
            s.kit.store(true, Relaxed);
            let o = p.original.get_or_insert_with(|| {
                let mut t = project::TrackState::default();
                t.kind = project::TrackKind::Midi;
                t
            });
            o.instrument = "synth:kit".into();
        }
        e.reconstruir();
    }

    /// La pista elegida, si es de instrumento.
    fn pista_instrumento(e: &Estado) -> Option<usize> {
        let k = e.elegida.get()?;
        e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento).then_some(k)
    }

    /// Cuántos compases ocupa el patrón.
    fn compases(e: &Estado, a: Ajustes) -> usize {
        let (num, den) = e.metrica.get();
        let compas = 60.0 / e.bpm.get() as f64 * e.sr() as f64 * 4.0 / den.max(1) as f64 * num.max(1) as f64;
        ((Self::paso_frames(e, a) * a.pasos as f64) / compas).ceil().max(1.0) as usize
    }

    fn poner_sonido(mut self: Pin<&mut Self>, carril: i32, ruta: &QString) {
        let Some(nota) = self.tecla_de(carril) else { return };
        let r = ruta.to_string();
        let r = PathBuf::from(r.strip_prefix("file://").unwrap_or(&r));
        let carriles = BATERIA.iter().map(|(k, n)| (*k, n.to_string())).collect::<Vec<_>>();
        estado::con(|e| {
            let Some(k) = crate::pianoroll::region_de(e).map(|r| r.0).or_else(|| Self::pista_instrumento(e)) else { return };
            match crate::kit::poner_sonido(e, k, nota, Some(&r), &carriles) {
                Ok(t) => e.avisar(t),
                Err(t) => e.avisar(format!("No se pudo usar el sonido: {t}")),
            }
        });
        self.as_mut().set_carril(carril);
        self.refrescar();
    }

    fn sonido_quantum(self: Pin<&mut Self>, carril: i32) {
        let Some(nota) = self.tecla_de(carril) else { return };
        let carriles = BATERIA.iter().map(|(k, n)| (*k, n.to_string())).collect::<Vec<_>>();
        estado::con(|e| {
            let Some(k) = crate::pianoroll::region_de(e).map(|r| r.0) else { return };
            if e.pistas.borrow().get(k).and_then(crate::kit::sfz_de).is_none() {
                return;
            }
            match crate::kit::poner_sonido(e, k, nota, None, &carriles) {
                Ok(t) => e.avisar(t),
                Err(t) => e.avisar(format!("No se pudo: {t}")),
            }
            // Si ya ningún carril tiene sonido propio, vuelve la caja de ritmos.
            let propios = e.pistas.borrow().get(k).and_then(|p| p.sampler.as_ref().map(|s| s.key_names.iter().filter(|(n, nom)| BATERIA.iter().any(|(b, bn)| b == n && bn != nom)).count()));
            if propios == Some(0) {
                crate::kit::volver_a_quantum(e, k);
            }
        });
        self.refrescar();
    }

    fn kits(&self) -> QString {

        let _medir = crate::medir::Medir::new("patron.kits");
        let actual = estado::con(|e| {
            let k = crate::pianoroll::region_de(e).map(|r| r.0).or_else(|| Self::pista_instrumento(e))?;
            let p = e.pistas.borrow();
            let p = p.get(k)?;
            Some(match (&p.libreria, &p.sampler, &p.plugin) {
                (Some(id), _, _) => id.clone(),
                (None, None, None) => "quantum".to_string(),
                _ => "otro".to_string(),
            })
        })
        .unwrap_or_default();
        let mut v = vec![json!({ "id": "quantum", "nombre": "Batería QUANTUM (sintetizada)", "instalada": true, "actual": actual == "quantum" })];
        for p in nucleo::librerias::CATALOGO.iter().filter(|p| p.categoria == "Baterías" || p.categoria == "Percusión") {
            let instalada = nucleo::librerias::instalada(p.id);
            v.push(json!({ "id": p.id, "nombre": p.nombre, "categoria": p.categoria, "instalada": instalada, "tamano": nucleo::librerias::tamano(p.bytes), "actual": actual == p.id }));
        }
        QString::from(&json!(v).to_string())
    }

    fn poner_kit(self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        self.asegurar();
        estado::con(|e| {
            let Some(k) = crate::pianoroll::region_de(e).map(|r| r.0).or_else(|| Self::pista_instrumento(e)) else { return };
            if id == "quantum" {
                crate::kit::volver_a_quantum(e, k);
                if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                    p.libreria = None;
                }
                e.avisar("Batería QUANTUM en el patrón");
            } else if nucleo::librerias::instalada(&id) {
                e.usar_libreria(Some(k), &id);
            } else {
                e.descargar_libreria(&id, Some(k));
            }
        });
        self.refrescar();
    }

    /// La primera librería de batería instalada (para los patrones nuevos: sonidos reales).
    fn kit_instalado() -> Option<&'static str> {
        nucleo::librerias::CATALOGO.iter().find(|p| p.categoria == "Baterías" && nucleo::librerias::instalada(p.id)).map(|p| p.id)
    }

    fn a_audio(self: Pin<&mut Self>) {
        estado::con(|e| {
            if let Some((k, j)) = crate::pianoroll::region_de(e) {
                e.midi_a_audio(k, j, true);
            }
        });
    }

    fn tocar_patron(self: Pin<&mut Self>) {
        estado::con(|e| {
            let Some((_, _, _, _, largo, inicio)) = region(e) else { return };
            let Some(m) = &e.motor else { return };
            if m.playing.load(Relaxed) && m.looping.load(Relaxed) && m.loop_start.load(Relaxed) == inicio {
                m.playing.store(false, Relaxed);
                return;
            }
            m.loop_start.store(inicio, Relaxed);
            m.loop_end.store(inicio + largo, Relaxed);
            m.looping.store(true, Relaxed);
            m.pos.store(inicio, Relaxed);
            m.playing.store(true, Relaxed);
        });
    }

    /// Copia el patrón (los pasos) hasta el final de la región.
    fn repetir(mut self: Pin<&mut Self>) {
        let a = self.ajustes_de();
        estado::con(|e| {
            let Some((k, j, notas, offset, largo, _)) = region(e) else { return };
            let largo_patron = Self::paso_frames(e, a) * a.pasos as f64;
            if largo_patron < 1.0 {
                return;
            }
            let fin_patron = offset as f64 + largo_patron;
            let base: Vec<Note> = notas.iter().filter(|n| (n.start as f64) >= offset as f64 && (n.start as f64) < fin_patron).copied().collect();
            let mut todas: Vec<Note> = notas.iter().filter(|n| (n.start as f64) < fin_patron).copied().collect();
            let mut vez = 1.0;
            while offset as f64 + largo_patron * vez < (offset + largo) as f64 {
                for n in &base {
                    let s = n.start as f64 + largo_patron * vez;
                    if s < (offset + largo) as f64 {
                        todas.push(Note { start: s as u64, ..*n });
                    }
                }
                vez += 1.0;
            }
            todas.sort_by_key(|n| (n.start, n.key));
            e.paso(false);
            if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
                c.src = engine::Source::Midi(Arc::new(todas));
            }
            e.cambios.set(true);
            e.reconstruir();
            e.avisar("Patrón repetido hasta el final de la región");
        });
        self.as_mut().refrescar();
    }
}
