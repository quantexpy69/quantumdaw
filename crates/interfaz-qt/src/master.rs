//! `Master` para QML: la sonoridad EBU R128 de la salida (momentánea, corto plazo, integrada),
//! true peak, rango de sonoridad y correlación, el historial de corto plazo (para dibujarlo) y el
//! objetivo de entrega (Spotify, Apple Music, CD…).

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
        #[qproperty(f64, momentaneo)]
        #[qproperty(f64, corto)]
        #[qproperty(f64, integrado)]
        #[qproperty(f64, rango)]
        #[qproperty(f64, pico)]
        #[qproperty(f64, correlacion)]
        #[qproperty(QString, historia)]
        #[qproperty(QString, objetivos)]
        #[qproperty(i32, objetivo)]
        #[qproperty(f64, objetivo_lufs, cxx_name = "objetivoLufs")]
        #[qproperty(f64, objetivo_pico, cxx_name = "objetivoPico")]
        type Master = super::MasterRust;

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>);
        #[qinvokable]
        fn reiniciar(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "ponerObjetivo"]
        fn poner_objetivo(self: Pin<&mut Self>, i: i32);
    }
}

use crate::estado;
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use nucleo::masterizacion::OBJETIVOS;
use std::collections::VecDeque;
use std::sync::atomic::Ordering::Relaxed;

/// Cuántos valores de corto plazo se guardan (uno cada 200 ms: 36 s).
const HISTORIA: usize = 180;

pub struct MasterRust {
    momentaneo: f64,
    corto: f64,
    integrado: f64,
    rango: f64,
    pico: f64,
    correlacion: f64,
    historia: QString,
    objetivos: QString,
    objetivo: i32,
    objetivo_lufs: f64,
    objetivo_pico: f64,
    valores: VecDeque<f32>,
    ultimo: Option<std::time::Instant>,
}

impl Default for MasterRust {
    fn default() -> Self {
        Self {
            momentaneo: -120.0,
            corto: -120.0,
            integrado: -120.0,
            rango: 0.0,
            pico: -120.0,
            correlacion: 1.0,
            historia: QString::default(),
            objetivos: QString::from(&OBJETIVOS.iter().map(|(n, l, tp)| format!("{n} · {l:.0} LUFS · {tp:.1} dBTP")).collect::<Vec<_>>().join("\n")),
            objetivo: 0,
            objetivo_lufs: OBJETIVOS[0].1 as f64,
            objetivo_pico: OBJETIVOS[0].2 as f64,
            valores: VecDeque::with_capacity(HISTORIA),
            ultimo: None,
        }
    }
}

fn r1(v: f32) -> f64 {
    (v as f64 * 10.0).round() / 10.0
}

impl qobject::Master {
    /// Cinco veces por segundo (aunque QML llame en cada cuadro).
    fn actualizar(mut self: Pin<&mut Self>) {
        let ahora = std::time::Instant::now();
        if self.rust().ultimo.is_some_and(|t| ahora.duration_since(t).as_millis() < 200) {
            return;
        }
        self.as_mut().rust_mut().ultimo = Some(ahora);
        let Some((m, c, i, lra, tp, corr, sonando)) = estado::con(|e| {
            let m = e.motor.as_ref()?;
            let (i, lra) = m.medidor.resumen();
            Some((m.medidor.momentaneo.get(), m.medidor.corto.get(), i, lra, m.medidor.true_peak.get(), m.medidor.correlacion.get(), m.playing.load(Relaxed)))
        }) else {
            return;
        };
        self.as_mut().set_momentaneo(r1(m));
        self.as_mut().set_corto(r1(c));
        self.as_mut().set_integrado(r1(i));
        self.as_mut().set_rango(r1(lra));
        self.as_mut().set_pico(r1(tp));
        self.as_mut().set_correlacion((corr as f64 * 100.0).round() / 100.0);
        if sonando {
            let mut v = std::mem::take(&mut self.as_mut().rust_mut().valores);
            if v.len() >= HISTORIA {
                v.pop_front();
            }
            v.push_back(c);
            let texto = v.iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(",");
            self.as_mut().rust_mut().valores = v;
            self.as_mut().set_historia(QString::from(&texto));
        }
    }

    fn reiniciar(mut self: Pin<&mut Self>) {
        estado::con(|e| {
            if let Some(m) = &e.motor {
                m.medidor.reiniciar.store(true, Relaxed);
            }
        });
        self.as_mut().rust_mut().valores.clear();
        self.as_mut().set_historia(QString::default());
    }

    fn poner_objetivo(mut self: Pin<&mut Self>, i: i32) {
        let i = i.clamp(0, OBJETIVOS.len() as i32 - 1);
        self.as_mut().set_objetivo(i);
        self.as_mut().set_objetivo_lufs(OBJETIVOS[i as usize].1 as f64);
        self.as_mut().set_objetivo_pico(OBJETIVOS[i as usize].2 as f64);
    }
}
