//! `Motor` para QML: el transporte (reproducir, parar, grabar, bucle, metrónomo), el tempo y el
//! compás, la posición en compases y en tiempo, el nivel del master y la carga del audio.
//! QML lo refresca en cada cuadro de la pantalla con `actualizar()`, que lee los atómicos del
//! motor y avisa solo lo que cambió.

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
        #[qproperty(bool, audio)]
        #[qproperty(QString, aviso)]
        #[qproperty(bool, reproduciendo)]
        #[qproperty(bool, grabando)]
        #[qproperty(bool, bucle)]
        #[qproperty(bool, metronomo)]
        #[qproperty(f64, tempo)]
        #[qproperty(i32, numerador)]
        #[qproperty(i32, denominador)]
        #[qproperty(QString, compas)]
        #[qproperty(QString, reloj)]
        #[qproperty(i32, tiempo)]
        #[qproperty(f64, nivel)]
        #[qproperty(f64, carga)]
        #[qproperty(f64, segundos)]
        #[qproperty(bool, punch)]
        #[qproperty(i32, cuenta)]
        type Motor = super::MotorRust;

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>);
        #[qinvokable]
        fn reproducir(self: Pin<&mut Self>);
        #[qinvokable]
        fn parar(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "alternarReproducir"]
        fn alternar_reproducir(self: Pin<&mut Self>);
        #[qinvokable]
        fn grabar(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "alternarBucle"]
        fn alternar_bucle(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "alternarMetronomo"]
        fn alternar_metronomo(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "ponerTempo"]
        fn poner_tempo(self: Pin<&mut Self>, bpm: f64);
        #[qinvokable]
        fn tap(self: Pin<&mut Self>);
        #[qinvokable]
        fn nota(self: Pin<&mut Self>, tecla: i32, velocidad: i32);
        #[qinvokable]
        #[cxx_name = "alternarPunch"]
        fn alternar_punch(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "ponerCuenta"]
        fn poner_cuenta(self: Pin<&mut Self>, compases: i32);
        #[qinvokable]
        #[cxx_name = "ponerMetrica"]
        fn poner_metrica(self: Pin<&mut Self>, numerador: i32, denominador: i32);
        #[qinvokable]
        #[cxx_name = "irInicio"]
        fn ir_inicio(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "irFinal"]
        fn ir_final(self: Pin<&mut Self>);
    }
}

use crate::estado;
use core::pin::Pin;
use cxx_qt_lib::QString;
use std::sync::atomic::Ordering::Relaxed;

pub struct MotorRust {
    audio: bool,
    aviso: QString,
    reproduciendo: bool,
    grabando: bool,
    bucle: bool,
    metronomo: bool,
    tempo: f64,
    numerador: i32,
    denominador: i32,
    compas: QString,
    reloj: QString,
    tiempo: i32,
    nivel: f64,
    carga: f64,
    segundos: f64,
    punch: bool,
    cuenta: i32,
}

impl Default for MotorRust {
    fn default() -> Self {
        let (audio, aviso) = estado::con(|e| (e.motor.is_some(), e.aviso_motor.clone()));
        Self {
            audio,
            aviso: QString::from(&aviso),
            reproduciendo: false,
            grabando: false,
            bucle: false,
            metronomo: false,
            tempo: 120.0,
            numerador: 4,
            denominador: 4,
            compas: QString::from("1.1.000"),
            reloj: QString::from("00:00.000"),
            tiempo: 0,
            nivel: 0.0,
            carga: 0.0,
            segundos: 0.0,
            punch: false,
            cuenta: 0,
        }
    }
}

/// Posición en compases (compás.tiempo.ticks, de a 1000 por tiempo) y en reloj (mm:ss.mmm), y
/// el tiempo del compás que suena (desde 0).
fn posicion(segundos: f64, bpm: f64, (n, d): (u32, u32)) -> (String, String, i32) {
    let tiempos = segundos * bpm / 60.0 * (d as f64 / 4.0);
    let n = n.max(1) as f64;
    let compas = (tiempos / n).floor();
    let dentro = tiempos - compas * n;
    let tiempo = dentro.floor();
    let ticks = ((dentro - tiempo) * 1000.0).floor();
    let ms = (segundos * 1000.0).round() as u64;
    (
        format!("{}.{}.{:03}", compas as i64 + 1, tiempo as i64 + 1, ticks as i64),
        format!("{:02}:{:02}.{:03}", ms / 60_000, ms / 1000 % 60, ms % 1000),
        tiempo as i32,
    )
}

impl qobject::Motor {
    fn actualizar(mut self: Pin<&mut Self>) {
        let _medir = crate::medir::Medir::new("motor");
        estado::con(|e| {
            e.atender_grabacion();
            e.medir();
            e.atender_plugins();
            e.atender_importacion();
        });
        let Some(datos) = estado::con(|e| {
            let m = e.motor.as_ref()?;
            let sr = m.sample_rate as f64;
            let segundos = m.pos.load(Relaxed) as f64 / sr;
            let bpm = e.bpm.get() as f64;
            let metrica = e.metrica.get();
            let (compas, reloj, tiempo) = posicion(segundos, bpm, metrica);
            Some((
                m.playing.load(Relaxed),
                m.recording.load(Relaxed),
                m.looping.load(Relaxed),
                m.metronome.load(Relaxed),
                bpm,
                metrica,
                compas,
                reloj,
                tiempo,
                e.nivel_master.get() as f64,
                m.carga.get() as f64,
                segundos,
            ))
        }) else {
            return;
        };
        let (rep, gra, bucle, metro, bpm, (n, d), compas, reloj, tiempo, pico, carga, segundos) = datos;
        if *self.segundos() != segundos {
            self.as_mut().set_segundos(segundos);
        }
        if *self.reproduciendo() != rep {
            self.as_mut().set_reproduciendo(rep);
        }
        if *self.grabando() != gra {
            self.as_mut().set_grabando(gra);
        }
        if *self.bucle() != bucle {
            self.as_mut().set_bucle(bucle);
        }
        if *self.metronomo() != metro {
            self.as_mut().set_metronomo(metro);
        }
        if (*self.tempo() - bpm).abs() > 1e-6 {
            self.as_mut().set_tempo(bpm);
        }
        if *self.numerador() != n as i32 {
            self.as_mut().set_numerador(n as i32);
        }
        if *self.denominador() != d as i32 {
            self.as_mut().set_denominador(d as i32);
        }
        if self.compas().to_string() != compas {
            self.as_mut().set_compas(QString::from(&compas));
        }
        if self.reloj().to_string() != reloj {
            self.as_mut().set_reloj(QString::from(&reloj));
        }
        if *self.tiempo() != tiempo {
            self.as_mut().set_tiempo(tiempo);
        }
        let nivel = (pico * 1000.0).round() / 1000.0;
        if (*self.nivel() - nivel).abs() > 1e-4 {
            self.as_mut().set_nivel(nivel);
        }
        let carga = (carga * 100.0).round() / 100.0;
        if (*self.carga() - carga).abs() > 1e-3 {
            self.as_mut().set_carga(carga);
        }
    }

    fn reproducir(self: Pin<&mut Self>) {
        estado::con(|e| {
            if let Some(m) = &e.motor {
                m.playing.store(true, Relaxed);
            }
        });
    }

    fn parar(self: Pin<&mut Self>) {
        estado::con(|e| {
            if e.grabando() {
                let t = e.terminar_grabacion();
                e.avisar(t);
                return;
            }
            if let Some(m) = &e.motor {
                // Parado dos veces: vuelve al inicio.
                if !m.playing.swap(false, Relaxed) {
                    m.pos.store(0, Relaxed);
                }
            }
        });
    }

    fn alternar_reproducir(self: Pin<&mut Self>) {
        estado::con(|e| {
            if e.grabando() {
                let t = e.terminar_grabacion();
                e.avisar(t);
                return;
            }
            if let Some(m) = &e.motor {
                m.playing.fetch_xor(true, Relaxed);
            }
        });
    }

    /// Graba en las pistas armadas desde el cursor; otra vez (o parar) termina y coloca la toma.
    fn grabar(self: Pin<&mut Self>) {
        estado::con(|e| {
            let t = if e.grabando() { e.terminar_grabacion() } else { e.empezar_grabacion() };
            e.avisar(t);
        });
    }

    fn alternar_bucle(self: Pin<&mut Self>) {
        estado::con(|e| {
            if let Some(m) = &e.motor {
                let hay_rango = m.loop_end.load(Relaxed) > m.loop_start.load(Relaxed);
                m.looping.store(hay_rango && !m.looping.load(Relaxed), Relaxed);
                e.cambios.set(true);
            }
        });
    }

    fn alternar_metronomo(self: Pin<&mut Self>) {
        estado::con(|e| {
            if let Some(m) = &e.motor {
                m.metronome.fetch_xor(true, Relaxed);
                e.cambios.set(true);
            }
        });
    }

    fn poner_tempo(self: Pin<&mut Self>, bpm: f64) {
        estado::con(|e| {
            e.poner_tempo(bpm as f32);
            e.cambios.set(true);
        });
    }

    /// Tocar al ritmo: el tempo sale del promedio de los últimos toques (hasta 8; después de 2 s
    /// sin tocar se empieza de nuevo).
    fn tap(self: Pin<&mut Self>) {
        estado::con(|e| {
            let ahora = std::time::Instant::now();
            let mut t = e.toques.borrow_mut();
            if t.last().is_some_and(|u| ahora.duration_since(*u).as_secs_f32() > 2.0) {
                t.clear();
            }
            t.push(ahora);
            let sobra = t.len().saturating_sub(8);
            t.drain(..sobra);
            if t.len() >= 2 {
                let total = t[t.len() - 1].duration_since(t[0]).as_secs_f32();
                let bpm = 60.0 * (t.len() - 1) as f32 / total.max(1e-3);
                e.poner_tempo(bpm.round());
                e.cambios.set(true);
            }
        });
    }

    /// Una nota del teclado virtual (velocidad 0: se suelta).
    fn nota(self: Pin<&mut Self>, tecla: i32, velocidad: i32) {
        estado::con(|e| e.nota(tecla.clamp(0, 127) as u8, velocidad.clamp(0, 127) as u8));
    }

    fn alternar_punch(mut self: Pin<&mut Self>) {
        let v = estado::con(|e| {
            e.punch.set(!e.punch.get());
            if !e.punch.get() && let Some(m) = &e.motor {
                m.punch.store(false, Relaxed);
            }
            e.avisar(if e.punch.get() { "Punch: R graba solo dentro del bucle" } else { "Punch apagado" });
            e.punch.get()
        });
        self.as_mut().set_punch(v);
    }

    fn poner_cuenta(mut self: Pin<&mut Self>, compases: i32) {
        let c = compases.clamp(0, 4);
        estado::con(|e| e.cuenta.set(c as u32));
        self.as_mut().set_cuenta(c);
    }

    fn poner_metrica(self: Pin<&mut Self>, numerador: i32, denominador: i32) {
        estado::con(|e| {
            e.poner_metrica(numerador.max(1) as u32, denominador.max(1) as u32);
            e.cambios.set(true);
        });
    }

    fn ir_inicio(self: Pin<&mut Self>) {
        estado::con(|e| {
            if let Some(m) = &e.motor {
                m.pos.store(0, Relaxed);
            }
        });
    }

    /// Al final de la última región de la canción.
    fn ir_final(self: Pin<&mut Self>) {
        estado::con(|e| {
            if let Some(m) = &e.motor {
                let fin = e.pistas.borrow().iter().flat_map(|p| p.clips.iter()).map(|c| c.start + c.len).max().unwrap_or(0);
                m.pos.store(fin, Relaxed);
            }
        });
    }
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn posicion_en_compases() {
        // 120 bpm en 4/4: 2 s son 4 tiempos, el comienzo del compás 2.
        assert_eq!(super::posicion(2.0, 120.0, (4, 4)).0, "2.1.000");
        assert_eq!(super::posicion(2.25, 120.0, (4, 4)).0, "2.1.500");
        assert_eq!(super::posicion(61.5, 120.0, (4, 4)).1, "01:01.500");
        // En 6/8 cada tiempo es una corchea: 120 bpm de negra son 4 corcheas por segundo.
        assert_eq!(super::posicion(1.5, 120.0, (6, 8)).0, "2.1.000");
    }
}
