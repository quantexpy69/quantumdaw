//! `Cancion` para QML: abrir (en otro hilo), crear, guardar, la lista de recientes y el estado
//! (abierta, cargando, cambios sin guardar, el último aviso).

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
        #[qproperty(bool, abierta)]
        #[qproperty(bool, cargando)]
        #[qproperty(bool, cambios)]
        #[qproperty(QString, nombre)]
        #[qproperty(QString, carpeta)]
        #[qproperty(QString, aviso)]
        #[qproperty(QString, recientes)]
        #[qproperty(i32, pistas)]
        #[qproperty(QString, captura)]
        #[qproperty(QString, guion)]
        #[qproperty(QString, lugar, cxx_name = "lugarHerramientas")]
        type Cancion = super::CancionRust;

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>);
        #[qinvokable]
        fn abrir(self: Pin<&mut Self>, ruta: &QString);
        #[qinvokable]
        fn nueva(self: Pin<&mut Self>, titulo: &QString, bpm: f64, numerador: i32, denominador: i32);
        #[qinvokable]
        fn guardar(self: Pin<&mut Self>);
        #[qinvokable]
        fn salir(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "moverHerramientas"]
        fn mover_herramientas(self: Pin<&mut Self>, lugar: &QString);
        #[qinvokable]
        fn deshacer(self: Pin<&mut Self>);
        #[qinvokable]
        fn rehacer(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "borrarElegidas"]
        fn borrar_elegidas(self: Pin<&mut Self>);
        #[qinvokable]
        fn copiar(self: Pin<&mut Self>, cortar: bool);
        #[qinvokable]
        fn pegar(self: Pin<&mut Self>);
        #[qinvokable]
        fn agrupar(self: Pin<&mut Self>);
        #[qinvokable]
        fn desagrupar(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "crearCarpeta"]
        fn crear_carpeta(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "agregarPista"]
        fn agregar_pista(self: Pin<&mut Self>, tipo: &QString);
        #[qinvokable]
        #[cxx_name = "leerRecientes"]
        fn leer_recientes(self: Pin<&mut Self>);
    }
}

use crate::estado;
use core::pin::Pin;
use cxx_qt_lib::QString;
use std::path::{Path, PathBuf};

pub struct CancionRust {
    abierta: bool,
    cargando: bool,
    cambios: bool,
    nombre: QString,
    carpeta: QString,
    aviso: QString,
    recientes: QString,
    pistas: i32,
    /// `QUANTUM_CAPTURA`: dónde guardar una captura de la ventana (para pruebas).
    captura: QString,
    /// `QUANTUM_GUION`: un archivo de acciones de prueba para el arreglo.
    guion: QString,
    /// Dónde va la barra de herramientas del arreglo: «arreglo» (arriba) o «izquierda».
    lugar: QString,
}

/// Los recientes, uno por línea: «nombre\truta».
fn recientes() -> String {
    nucleo::proyecto::recientes().iter().map(|d| format!("{}\t{}", nombre_de(d), d.display())).collect::<Vec<_>>().join("\n")
}

fn nombre_de(d: &Path) -> String {
    project::Project::load(d)
        .ok()
        .map(|p| p.meta.title)
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| d.file_name().map_or("Canción".into(), |n| n.to_string_lossy().to_string()))
}

impl Default for CancionRust {
    fn default() -> Self {
        Self {
            abierta: false,
            cargando: false,
            cambios: false,
            nombre: QString::default(),
            carpeta: QString::default(),
            aviso: QString::default(),
            recientes: QString::from(&recientes()),
            pistas: 0,
            captura: QString::from(&std::env::var("QUANTUM_CAPTURA").unwrap_or_default()),
            guion: QString::from(&std::env::var("QUANTUM_GUION").unwrap_or_default()),
            lugar: QString::from(if nucleo::proyecto::Ajustes::cargar().lugar_herramientas == "izquierda" { "izquierda" } else { "arreglo" }),
        }
    }
}

/// Una ruta de QML (texto o `file://…`) como ruta del disco. Si es el archivo `.qtm`, su carpeta.
fn ruta_de(r: &QString) -> PathBuf {
    let s = r.to_string();
    let s = s.strip_prefix("file://").unwrap_or(&s);
    let s = percent_decode(s);
    let p = PathBuf::from(s);
    if p.is_file() { p.parent().map(Path::to_path_buf).unwrap_or(p) } else { p }
}

/// `%20` y demás de una URL a texto.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(x) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            v.push(x);
            i += 3;
            continue;
        }
        v.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&v).to_string()
}

impl qobject::Cancion {
    fn avisar(mut self: Pin<&mut Self>, texto: &str) {
        self.as_mut().set_aviso(QString::from(texto));
    }

    fn actualizar(mut self: Pin<&mut Self>) {
        let (cargando, recibido, cambios, n) = estado::con(|e| {
            let r = e.recibir();
            (e.cargando.borrow().is_some(), r, e.cambios.get(), e.pistas.borrow().len() as i32)
        });
        if *self.cargando() != cargando {
            self.as_mut().set_cargando(cargando);
        }
        match recibido {
            Some(Ok(dir)) => {
                self.as_mut().set_abierta(true);
                self.as_mut().set_nombre(QString::from(&nombre_de(&dir)));
                self.as_mut().set_carpeta(QString::from(&dir.display().to_string()));
                self.as_mut().set_recientes(QString::from(&recientes()));
                let texto = format!("«{}» abierta", nombre_de(&dir));
                self.as_mut().avisar(&texto);
            }
            Some(Err(e)) => {
                let texto = format!("No se pudo abrir: {e}");
                self.as_mut().avisar(&texto);
            }
            None => {}
        }
        if let Some(t) = estado::con(|e| e.aviso.borrow_mut().take()) {
            self.as_mut().avisar(&t);
        }
        if *self.cambios() != cambios {
            self.as_mut().set_cambios(cambios);
        }
        if *self.pistas() != n {
            self.as_mut().set_pistas(n);
        }
    }

    fn abrir(mut self: Pin<&mut Self>, ruta: &QString) {
        let dir = ruta_de(ruta);
        if !project::existe(&dir) {
            let texto = format!("No hay una canción en {}", dir.display());
            self.as_mut().avisar(&texto);
            return;
        }
        estado::con(|e| e.abrir(dir));
        self.as_mut().set_cargando(true);
        self.as_mut().avisar("Abriendo…");
    }

    fn nueva(mut self: Pin<&mut Self>, titulo: &QString, bpm: f64, numerador: i32, denominador: i32) {
        let r = estado::con(|e| e.nueva(&titulo.to_string(), bpm as f32, (numerador.max(1) as u32, denominador.max(1) as u32)));
        match r {
            Ok(_) => {
                self.as_mut().set_cargando(true);
                self.as_mut().avisar("Creando la canción…");
            }
            Err(err) => {
                let texto = format!("No se pudo crear la canción: {err}");
                self.as_mut().avisar(&texto);
            }
        }
    }

    fn guardar(mut self: Pin<&mut Self>) {
        let r = estado::con(|e| e.guardar());
        match r {
            Ok(t) => {
                self.as_mut().set_cambios(false);
                self.as_mut().avisar(&t);
            }
            Err(t) => self.as_mut().avisar(&t),
        }
    }

    /// Mueve la barra de herramientas y lo recuerda (en los ajustes del usuario).
    fn mover_herramientas(mut self: Pin<&mut Self>, lugar: &QString) {
        let l = if lugar.to_string() == "izquierda" { "izquierda" } else { "arreglo" };
        if std::env::var_os("QUANTUM_GUION").is_none() {
            let mut a = nucleo::proyecto::Ajustes::cargar();
            a.lugar_herramientas = l.into();
            a.guardar();
        }
        self.as_mut().set_lugar(QString::from(l));
    }

    fn deshacer(mut self: Pin<&mut Self>) {
        let hecho = estado::con(|e| e.deshacer());
        self.as_mut().avisar(if hecho { "Deshecho" } else { "Nada para deshacer" });
    }

    fn rehacer(mut self: Pin<&mut Self>) {
        let hecho = estado::con(|e| e.rehacer());
        self.as_mut().avisar(if hecho { "Rehecho" } else { "Nada para rehacer" });
    }

    fn borrar_elegidas(mut self: Pin<&mut Self>) {
        let hecho = estado::con(|e| {
            e.paso(false);
            let h = e.borrar_elegidas();
            if h {
                e.cambios.set(true);
                e.reconstruir();
            }
            h
        });
        if hecho {
            self.as_mut().avisar("Regiones borradas");
        }
    }

    fn copiar(mut self: Pin<&mut Self>, cortar: bool) {
        let n = estado::con(|e| e.copiar(cortar));
        let t = if n == 0 { "Elige una región para copiar".to_string() } else { format!("{n} región(es) {}", if cortar { "cortadas" } else { "copiadas" }) };
        self.as_mut().avisar(&t);
    }

    fn pegar(mut self: Pin<&mut Self>) {
        let n = estado::con(|e| e.pegar());
        let t = if n == 0 { "Nada para pegar (o la pista no es del mismo tipo)".to_string() } else { format!("{n} región(es) pegadas en el cursor") };
        self.as_mut().avisar(&t);
    }

    fn agrupar(mut self: Pin<&mut Self>) {
        let t = estado::con(|e| e.agrupar());
        self.as_mut().avisar(&t);
    }

    fn desagrupar(mut self: Pin<&mut Self>) {
        estado::con(|e| {
            let v = e.marcadas();
            e.desagrupar(&v);
        });
        self.as_mut().avisar("Pistas desagrupadas");
    }

    fn crear_carpeta(mut self: Pin<&mut Self>) {
        let t = estado::con(|e| e.crear_carpeta());
        self.as_mut().avisar(&t);
    }

    fn agregar_pista(mut self: Pin<&mut Self>, tipo: &QString) {
        let t = estado::con(|e| e.agregar_pistas(&tipo.to_string(), 1));
        self.as_mut().avisar(&t);
    }

    /// Cierra la app de inmediato (las pruebas, después de la captura).
    fn salir(self: Pin<&mut Self>) {
        std::process::exit(0);
    }

    fn leer_recientes(mut self: Pin<&mut Self>) {
        self.as_mut().set_recientes(QString::from(&recientes()));
    }
}
