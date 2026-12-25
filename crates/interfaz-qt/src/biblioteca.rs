//! `Biblioteca` para QML: un explorador de archivos de audio (lugares rápidos, carpetas, buscar),
//! escuchar un archivo con un clic e importarlo a la canción (a la pista elegida si es de audio,
//! si no en una pista nueva), en el cursor.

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
        #[qproperty(QString, carpeta)]
        #[qproperty(QString, entradas)]
        #[qproperty(QString, lugares)]
        #[qproperty(QString, instrumentos)]
        #[qproperty(QString, librerias)]
        type Biblioteca = super::BibliotecaRust;

        #[qinvokable]
        fn abrir(self: Pin<&mut Self>, ruta: &QString);
        #[qinvokable]
        fn subir(self: Pin<&mut Self>);
        #[qinvokable]
        fn buscar(self: Pin<&mut Self>, texto: &QString);
        #[qinvokable]
        fn escuchar(self: Pin<&mut Self>, ruta: &QString);
        #[qinvokable]
        fn callar(self: Pin<&mut Self>);
        #[qinvokable]
        fn importar(self: Pin<&mut Self>, ruta: &QString);
        #[qinvokable]
        #[cxx_name = "usarInstrumento"]
        fn usar_instrumento(self: Pin<&mut Self>, n: i32);
        /// Cuando terminó la búsqueda de plugins, vuelve a leer los instrumentos (true si terminó).
        #[qinvokable]
        fn recargar(self: Pin<&mut Self>) -> bool;
        /// Vuelve a leer las librerías (instaladas, descargándose y por descargar).
        #[qinvokable]
        #[cxx_name = "leerLibrerias"]
        fn leer_librerias(self: Pin<&mut Self>);
        /// Usa una librería instalada en la pista de instrumento elegida (o en una nueva).
        #[qinvokable]
        #[cxx_name = "usarLibreria"]
        fn usar_libreria(self: Pin<&mut Self>, id: &QString);
        /// Descarga una librería (y la usa al terminar si `usar`).
        #[qinvokable]
        #[cxx_name = "descargarLibreria"]
        fn descargar_libreria(self: Pin<&mut Self>, id: &QString, usar: bool);
        /// Vuelve a leer la lista de instrumentos (al cambiar entre esenciales y todos).
        #[qinvokable]
        fn releer(self: Pin<&mut Self>);
        /// Por dónde va la escucha (0–1), o −1 si no suena.
        #[qinvokable]
        fn progreso(self: &Self) -> f64;
        /// La onda del sonido que se escucha: `n` picos (0–1) separados por comas («» si no hay).
        #[qinvokable]
        fn onda(self: &Self, n: i32) -> QString;
    }
}

use crate::estado;
use core::pin::Pin;
use cxx_qt_lib::QString;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;

pub struct BibliotecaRust {
    carpeta: QString,
    entradas: QString,
    lugares: QString,
    instrumentos: QString,
    librerias: QString,
}

/// Los instrumentos: el sintetizador de QUANTUM y los plugins de instrumento (VST3, VST2, LV2).
fn instrumentos() -> String {
    let mut v = vec![json!({ "n": 0, "nombre": "Sintetizador QUANTUM", "formato": "QUANTUM", "detalle": "Sintetizador propio: suena enseguida, sin cargar nada" })];
    for (i, ef) in nucleo::efectos::Efecto::todos().iter().filter(|ef| ef.es_instrumento()).enumerate() {
        let formato = match ef {
            nucleo::efectos::Efecto::Vst3(_) => "VST3",
            nucleo::efectos::Efecto::Vst2(_) => "VST2",
            nucleo::efectos::Efecto::Lv2(_) => "LV2",
            _ => "QUANTUM",
        };
        v.push(json!({ "n": i + 1, "nombre": nucleo::efectos::nombre_base(&ef.nombre()), "formato": formato, "detalle": ef.detalle_corto(), "grupo": nucleo::efectos::grupo_plugin(ef) }));
    }
    json!(v).to_string()
}

/// Las librerías del catálogo: instaladas, descargándose (con su avance) o por descargar.
fn librerias() -> String {
    let bajando: Vec<&str> = estado::con(|e| e.descargas.borrow().iter().map(|d| d.0.id).collect());
    let v: Vec<_> = nucleo::librerias::CATALOGO
        .iter()
        .map(|p| {
            let instalada = nucleo::librerias::instalada(p.id);
            let avance = if bajando.contains(&p.id) {
                let b = std::fs::metadata(nucleo::librerias::temporal(p.id)).map_or(0, |m| m.len());
                (b as f64 / p.bytes.max(1) as f64).clamp(0.0, 0.99)
            } else {
                -1.0
            };
            json!({
                "id": p.id, "nombre": p.nombre, "categoria": p.categoria, "descripcion": p.descripcion,
                "detalle": if instalada { "Instalada".to_string() } else if avance >= 0.0 { format!("Bajando {:.0}%", avance * 100.0) } else { nucleo::librerias::tamano(p.bytes) },
                "autor": p.autor, "licencia": p.licencia, "tamano": nucleo::librerias::tamano(p.bytes),
                "instalada": instalada, "avance": avance, "libreria": true,
            })
        })
        .collect();
    json!(v).to_string()
}

fn a_json(v: &[nucleo::tipos::Entrada]) -> String {
    json!(v.iter().map(|e| json!({ "nombre": e.nombre, "detalle": e.detalle, "carpeta": e.carpeta, "ruta": e.ruta })).collect::<Vec<_>>()).to_string()
}

impl Default for BibliotecaRust {
    fn default() -> Self {
        let inicial = nucleo::biblioteca::carpeta_inicial();
        let ajustes = nucleo::proyecto::Ajustes::cargar();
        Self {
            carpeta: QString::from(&inicial.display().to_string()),
            entradas: QString::from(&a_json(&nucleo::biblioteca::listar(&inicial))),
            lugares: QString::from(&a_json(&nucleo::biblioteca::lugares(&ajustes.carpeta_proyectos(), &[]))),
            instrumentos: QString::from(&instrumentos()),
            librerias: QString::default(),
        }
    }
}

impl qobject::Biblioteca {
    fn ir(mut self: Pin<&mut Self>, d: &Path) {
        self.as_mut().set_carpeta(QString::from(&d.display().to_string()));
        self.as_mut().set_entradas(QString::from(&a_json(&nucleo::biblioteca::listar(d))));
    }

    fn abrir(self: Pin<&mut Self>, ruta: &QString) {
        let d = PathBuf::from(ruta.to_string());
        if d.is_dir() {
            self.ir(&d);
        }
    }

    fn subir(self: Pin<&mut Self>) {
        let d = PathBuf::from(self.carpeta().to_string());
        if let Some(p) = d.parent() {
            let p = p.to_path_buf();
            self.ir(&p);
        }
    }

    fn buscar(mut self: Pin<&mut Self>, texto: &QString) {
        let d = PathBuf::from(self.carpeta().to_string());
        let t = texto.to_string();
        let v = if t.trim().is_empty() { nucleo::biblioteca::listar(&d) } else { nucleo::biblioteca::buscar(&d, t.trim()) };
        self.as_mut().set_entradas(QString::from(&a_json(&v)));
    }

    fn escuchar(self: Pin<&mut Self>, ruta: &QString) {
        let r = PathBuf::from(ruta.to_string());
        if nucleo::biblioteca::es_audio(&r) {
            estado::con(|e| e.escuchar(Some(r)));
        }
    }

    fn callar(self: Pin<&mut Self>) {
        estado::con(|e| e.escuchar(None));
    }

    fn usar_instrumento(mut self: Pin<&mut Self>, n: i32) {
        estado::con(|e| e.usar_instrumento(n.max(0) as usize));
        // La lista se vuelve a leer (los plugins se buscan al iniciar, en otro hilo).
        self.as_mut().set_instrumentos(QString::from(&instrumentos()));
    }

    fn recargar(mut self: Pin<&mut Self>) -> bool {
        if nucleo::plugins::encontrados().is_none() {
            return false;
        }
        self.as_mut().set_instrumentos(QString::from(&instrumentos()));
        true
    }

    fn leer_librerias(mut self: Pin<&mut Self>) {

        let _medir = crate::medir::Medir::new("biblioteca.librerias");
        let t = librerias();
        if self.librerias().to_string() != t {
            self.as_mut().set_librerias(QString::from(&t));
        }
    }

    fn usar_libreria(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        estado::con(|e| e.usar_libreria(None, &id));
        self.as_mut().leer_librerias();
    }

    fn descargar_libreria(mut self: Pin<&mut Self>, id: &QString, usar: bool) {
        let id = id.to_string();
        estado::con(|e| {
            let k = if usar { e.elegida.get() } else { None };
            e.descargar_libreria(&id, k);
        });
        self.as_mut().leer_librerias();
    }

    fn releer(self: Pin<&mut Self>) {
        let _ = self.recargar();
    }

    fn progreso(&self) -> f64 {
        estado::con(|e| {
            let Some(m) = &e.motor else { return -1.0 };
            let g = m.preview.load();
            match g.as_ref().filter(|p| !p.is_empty()) {
                Some(p) => (m.preview_pos.load(Relaxed) as f64 / p.len() as f64).clamp(0.0, 1.0),
                None => -1.0,
            }
        })
    }

    fn onda(&self, n: i32) -> QString {
        estado::con(|e| {
            let Some(m) = &e.motor else { return QString::default() };
            let g = m.preview.load();
            let Some(p) = g.as_ref().filter(|p| !p.is_empty()) else { return QString::default() };
            let n = n.clamp(8, 1000) as usize;
            let paso = p.len().div_ceil(n).max(1);
            let v: Vec<f32> = p.chunks(paso).map(|c| c.iter().fold(0f32, |a, s| a.max(s[0].abs()).max(s[1].abs()))).collect();
            let max = v.iter().cloned().fold(0.0001f32, f32::max);
            QString::from(&v.iter().map(|x| format!("{:.3}", x / max)).collect::<Vec<_>>().join(","))
        })
    }

    fn importar(self: Pin<&mut Self>, ruta: &QString) {
        let r = PathBuf::from(ruta.to_string());
        estado::con(|e| {
            e.escuchar(None);
            let inicio = e.motor.as_ref().map_or(0.0, |m| m.pos.load(Relaxed) as f64 / m.sample_rate as f64);
            if let Err(t) = e.importar(vec![r], e.elegida.get(), inicio) {
                e.avisar(t);
            }
        });
    }
}
