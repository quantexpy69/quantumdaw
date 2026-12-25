//! `Metronomo` para QML: el sonido del clic (clásico, madera, campana, electrónico, suave o uno
//! propio cargado de un archivo), la subdivisión, el acento del primer tiempo, el nivel, «solo al
//! grabar» y el metrónomo de batería (estilo y variación). Se aplica al motor y se guarda en los
//! ajustes del usuario.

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
        #[qproperty(i32, sonido)]
        #[qproperty(i32, subdivision)]
        #[qproperty(bool, acentuar)]
        #[qproperty(f64, nivel)]
        #[qproperty(f64, acento)]
        #[qproperty(bool, solo_grabando, cxx_name = "soloGrabando")]
        #[qproperty(i32, estilo)]
        #[qproperty(i32, variacion)]
        #[qproperty(QString, propio)]
        #[qproperty(QString, estilos)]
        type Metronomo = super::MetronomoRust;

        #[qinvokable]
        fn poner(self: Pin<&mut Self>, que: &QString, valor: f64);
        #[qinvokable]
        #[cxx_name = "cargarPropio"]
        fn cargar_propio(self: Pin<&mut Self>, ruta: &QString);
        #[qinvokable]
        fn probar(self: Pin<&mut Self>);
    }
}

use crate::estado;
use core::pin::Pin;
use cxx_qt_lib::QString;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

pub struct MetronomoRust {
    sonido: i32,
    subdivision: i32,
    acentuar: bool,
    nivel: f64,
    acento: f64,
    solo_grabando: bool,
    estilo: i32,
    variacion: i32,
    propio: QString,
    estilos: QString,
}

impl Default for MetronomoRust {
    fn default() -> Self {
        let a = nucleo::proyecto::Ajustes::cargar();
        let r = Self {
            sonido: a.clic_sonido.unwrap_or(0) as i32,
            subdivision: a.clic_subdivision.unwrap_or(1) as i32,
            acentuar: a.clic_acentuar.unwrap_or(true),
            nivel: a.clic_nivel.unwrap_or(-6.0) as f64,
            acento: a.clic_acento.unwrap_or(4.0) as f64,
            solo_grabando: a.clic_solo_grabando.unwrap_or(false),
            estilo: if a.clic_modo.unwrap_or(0) == 1 { a.clic_estilo.unwrap_or(0) as i32 } else { -1 },
            variacion: a.clic_variacion.unwrap_or(0) as i32,
            propio: QString::from(a.clic_propio.first().map_or("", |s| s.as_str())),
            estilos: QString::from(&engine::bateria::estilos().join("\n")),
        };
        r.aplicar();
        if let Some(ruta) = a.clic_propio.first() {
            cargar(ruta.clone());
        }
        r
    }
}

/// Decodifica el sonido propio en otro hilo y lo pasa al motor.
fn cargar(ruta: String) {
    estado::con(|e| {
        let (Some(m), sr) = (e.motor.clone(), e.sr()) else { return };
        std::thread::spawn(move || {
            if let Some((_, Ok(mut a))) = nucleo::importar::decodificar(&[std::path::PathBuf::from(&ruta)], sr).into_iter().next() {
                // Hasta 1 s (un clic largo taparía el siguiente).
                a.truncate(sr as usize);
                m.clic_muestra.store(Some(Arc::new(a)));
            }
        });
    });
}

impl MetronomoRust {
    /// Pasa todo al motor.
    fn aplicar(&self) {
        estado::con(|e| {
            let Some(m) = &e.motor else { return };
            m.clic_sonido.store(self.sonido.max(0) as usize, Relaxed);
            m.clic_subdivision.store(self.subdivision.clamp(1, 4) as usize, Relaxed);
            m.clic_acentuar.store(self.acentuar, Relaxed);
            m.clic_nivel.set(self.nivel as f32);
            m.clic_acento.set(self.acento as f32);
            m.clic_solo_grabando.store(self.solo_grabando, Relaxed);
            m.clic_bateria.store((self.estilo >= 0).then(|| Arc::new(engine::bateria::ritmo(self.estilo as usize, self.variacion.max(0) as usize))));
        });
    }

    /// Lo guarda en los ajustes del usuario (no en las pruebas con guion).
    fn guardar(&self) {
        if std::env::var_os("QUANTUM_GUION").is_some() {
            return;
        }
        let mut a = nucleo::proyecto::Ajustes::cargar();
        a.clic_sonido = Some(self.sonido.max(0) as u32);
        a.clic_subdivision = Some(self.subdivision.clamp(1, 4) as u32);
        a.clic_acentuar = Some(self.acentuar);
        a.clic_nivel = Some(self.nivel as f32);
        a.clic_acento = Some(self.acento as f32);
        a.clic_solo_grabando = Some(self.solo_grabando);
        a.clic_modo = Some(if self.estilo >= 0 { 1 } else { 0 });
        if self.estilo >= 0 {
            a.clic_estilo = Some(self.estilo as u32);
        }
        a.clic_variacion = Some(self.variacion.max(0) as u32);
        let p = self.propio.to_string();
        a.clic_propio = if p.is_empty() { vec![] } else { vec![p] };
        a.guardar();
    }
}

impl qobject::Metronomo {
    fn poner(mut self: Pin<&mut Self>, que: &QString, valor: f64) {
        match que.to_string().as_str() {
            "sonido" => self.as_mut().set_sonido(valor as i32),
            "subdivision" => self.as_mut().set_subdivision(valor as i32),
            "acentuar" => self.as_mut().set_acentuar(valor >= 0.5),
            "nivel" => self.as_mut().set_nivel(valor.clamp(-40.0, 6.0)),
            "acento" => self.as_mut().set_acento(valor.clamp(0.0, 12.0)),
            "soloGrabando" => self.as_mut().set_solo_grabando(valor >= 0.5),
            "estilo" => self.as_mut().set_estilo(valor as i32),
            "variacion" => self.as_mut().set_variacion(valor as i32),
            _ => return,
        }
        use cxx_qt::CxxQtType;
        self.rust().aplicar();
        self.rust().guardar();
    }

    /// Carga un sonido propio (wav, mp3, flac…) y lo usa.
    fn cargar_propio(mut self: Pin<&mut Self>, ruta: &QString) {
        let r = ruta.to_string();
        let r = r.strip_prefix("file://").unwrap_or(&r).to_string();
        self.as_mut().set_propio(QString::from(&r));
        self.as_mut().set_sonido(5);
        cargar(r);
        use cxx_qt::CxxQtType;
        self.rust().aplicar();
        self.rust().guardar();
    }

    /// Hace sonar el metrónomo un compás (con la canción parada, lo enciende y reproduce un momento).
    fn probar(self: Pin<&mut Self>) {
        estado::con(|e| {
            if let Some(m) = &e.motor {
                m.metronome.store(true, Relaxed);
            }
        });
    }
}
