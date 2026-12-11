//! Medición de fluidez (para encontrar qué traba la interfaz en pantallas grandes): con
//! `QUANTUM_MEDIR=1`, cada segundo se escribe en la terminal cuántos cuadros por segundo se dibujaron,
//! el cuadro más lento y cuánto tardó cada parte en dibujarse (veces, total y la peor).
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

thread_local! {
    static ACTIVO: bool = std::env::var_os("QUANTUM_MEDIR").is_some();
    static PARTES: RefCell<BTreeMap<&'static str, (u32, f64, f64)>> = const { RefCell::new(BTreeMap::new()) };
}

/// Mide cuánto tarda `f` (solo con `QUANTUM_MEDIR`).
pub fn tiempo<R>(nombre: &'static str, f: impl FnOnce() -> R) -> R {
    if !ACTIVO.with(|a| *a) {
        return f();
    }
    let t = std::time::Instant::now();
    let r = f();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    PARTES.with(|p| {
        let mut p = p.borrow_mut();
        let e = p.entry(nombre).or_insert((0, 0.0, 0.0));
        e.0 += 1;
        e.1 += ms;
        e.2 = e.2.max(ms);
    });
    r
}

/// Mide desde que se crea hasta que se suelta (solo con `QUANTUM_MEDIR`).
pub struct Lapso(&'static str, Option<std::time::Instant>);

impl Lapso {
    pub fn nuevo(nombre: &'static str) -> Self {
        Self(nombre, ACTIVO.with(|a| *a).then(std::time::Instant::now))
    }
}

impl Drop for Lapso {
    fn drop(&mut self) {
        if let Some(t) = self.1 {
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            PARTES.with(|p| {
                let mut p = p.borrow_mut();
                let e = p.entry(self.0).or_insert((0, 0.0, 0.0));
                e.0 += 1;
                e.1 += ms;
                e.2 = e.2.max(ms);
            });
        }
    }
}

/// Empieza a medir los cuadros de la ventana y a escribir el resumen cada segundo.
pub fn iniciar(ventana: &gtk::Window) {
    if !ACTIVO.with(|a| *a) {
        return;
    }
    let ultimo = Cell::new(None::<i64>);
    let cuadros = std::rc::Rc::new(Cell::new((0u32, 0.0f64)));
    let c = cuadros.clone();
    ventana.add_tick_callback(move |_, reloj| {
        let t = reloj.frame_time();
        if let Some(u) = ultimo.replace(Some(t)) {
            let ms = (t - u) as f64 / 1000.0;
            let (n, peor) = c.get();
            c.set((n + 1, peor.max(ms)));
        }
        gtk::glib::ControlFlow::Continue
    });
    // Trabajo de GTK en cada cuadro (de «antes de pintar» a «después de pintar»: acomodar, dibujar
    // y mandar a la placa), una vez que la ventana tiene su reloj de cuadros.
    let conectado = Cell::new(false);
    let v = ventana.clone();
    gtk::glib::timeout_add_seconds_local(1, move || {
        if !conectado.get()
            && let Some(reloj) = v.frame_clock()
        {
            conectado.set(true);
            let inicio = std::rc::Rc::new(Cell::new(None::<std::time::Instant>));
            let i = inicio.clone();
            reloj.connect_before_paint(move |_| i.set(Some(std::time::Instant::now())));
            // Las fases de GTK: hasta «update» (callbacks por cuadro), «layout» (acomodar) y
            // «paint» (dibujar y mandar a la placa). Nuestro manejador corre después del de GTK.
            let marca = std::rc::Rc::new(Cell::new(None::<std::time::Instant>));
            let anotar = |nombre: &'static str, desde: std::time::Instant| {
                let ms = desde.elapsed().as_secs_f64() * 1000.0;
                PARTES.with(|p| {
                    let mut p = p.borrow_mut();
                    let e = p.entry(nombre).or_insert((0, 0.0, 0.0));
                    e.0 += 1;
                    e.1 += ms;
                    e.2 = e.2.max(ms);
                });
            };
            let m = marca.clone();
            reloj.connect_update(move |_| m.set(Some(std::time::Instant::now())));
            let m = marca.clone();
            reloj.connect_layout(move |_| {
                if let Some(t) = m.replace(Some(std::time::Instant::now())) {
                    anotar("GTK acomodar", t);
                }
            });
            let m = marca.clone();
            reloj.connect_paint(move |_| {
                if let Some(t) = m.take() {
                    anotar("GTK pintar", t);
                }
            });
            reloj.connect_after_paint(move |_| {
                if let Some(t) = inicio.take() {
                    let ms = t.elapsed().as_secs_f64() * 1000.0;
                    PARTES.with(|p| {
                        let mut p = p.borrow_mut();
                        let e = p.entry("GTK por cuadro").or_insert((0, 0.0, 0.0));
                        e.0 += 1;
                        e.1 += ms;
                        e.2 = e.2.max(ms);
                    });
                }
            });
        }
        gtk::glib::ControlFlow::Continue
    });
    // QUANTUM_MEDIR=auto: maximiza, reproduce unos segundos y termina (medición sin manos).
    if std::env::var("QUANTUM_MEDIR").as_deref() == Ok("auto") {
        ventana.maximize();
        let v = ventana.clone();
        gtk::glib::timeout_add_seconds_local_once(3, move || {
            eprintln!("QUANTUM_MEDIR reproduce");
            if std::env::var_os("QUANTUM_MEDIR_METRONOMO").is_some() {
                let _ = v.activate_action("app.metronomo", None);
            }
            let _ = v.activate_action("app.reproducir", None);
            let v = v.clone();
            gtk::glib::timeout_add_seconds_local_once(6, move || {
                let _ = v.activate_action("app.reproducir", None);
                eprintln!("QUANTUM_MEDIR quieto");
                gtk::glib::timeout_add_seconds_local_once(3, move || std::process::exit(0));
            });
        });
    }
    let v = ventana.clone();
    gtk::glib::timeout_add_seconds_local(1, move || {
        let (n, peor) = cuadros.replace((0, 0.0));
        let mut linea = format!("QUANTUM_MEDIR {}x{}: {n} cuadros/s, el más lento {peor:.0} ms", v.width(), v.height());
        PARTES.with(|p| {
            for (nombre, (veces, total, max)) in p.borrow_mut().iter_mut() {
                if *veces > 0 {
                    linea += &format!(" · {nombre} {veces}× {total:.0} ms (peor {max:.1})");
                }
                *veces = 0;
                *total = 0.0;
                *max = 0.0;
            }
        });
        eprintln!("{linea}");
        gtk::glib::ControlFlow::Continue
    });
}
