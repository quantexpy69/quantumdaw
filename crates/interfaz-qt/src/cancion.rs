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
        #[qproperty(i32, pestana)]
        #[qproperty(i32, entradas)]
        #[qproperty(QString, lugar, cxx_name = "lugarHerramientas")]
        type Cancion = super::CancionRust;

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>);
        #[qinvokable]
        fn abrir(self: Pin<&mut Self>, ruta: &QString);
        #[qinvokable]
        fn nueva(self: Pin<&mut Self>, titulo: &QString, bpm: f64, numerador: i32, denominador: i32, datos: &QString);
        /// Los datos de la canción abierta (título, artista, álbum…) como JSON.
        #[qinvokable]
        fn datos(self: &Self) -> QString;
        /// Cambia los datos de la canción abierta (JSON con las mismas claves que `datos`) y los
        /// guarda en el proyecto.
        #[qinvokable]
        #[cxx_name = "ponerDatos"]
        fn poner_datos(self: Pin<&mut Self>, datos: &QString);
        #[qinvokable]
        fn guardar(self: Pin<&mut Self>);
        /// Capturar MIDI: lo último que se tocó en el teclado, como región.
        #[qinvokable]
        #[cxx_name = "capturarMidi"]
        fn capturar_midi(self: Pin<&mut Self>);
        #[qinvokable]
        fn salir(self: Pin<&mut Self>);
        /// Importa archivos (rutas o `file://`, una por línea): audio y video.
        #[qinvokable]
        #[cxx_name = "importarArchivos"]
        fn importar_archivos(self: Pin<&mut Self>, rutas: &QString);
        /// El fotograma del video en el segundo `s` (`file://…`), o vacío.
        #[qinvokable]
        #[cxx_name = "cuadroVideo"]
        fn cuadro_video(self: &Self, s: f64) -> QString;
        #[qinvokable]
        #[cxx_name = "hayVideo"]
        fn hay_video(self: &Self) -> bool;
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
        /// Duplica lo elegido justo después (Ctrl+D).
        #[qinvokable]
        fn duplicar(self: Pin<&mut Self>);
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
    /// `QUANTUM_PESTANA`: la pestaña del panel de abajo al abrir (para pruebas; −1: la de siempre).
    pestana: i32,
    /// Canales de entrada de la interfaz de audio.
    entradas: i32,
    /// Dónde va la barra de herramientas del arreglo: «arreglo» (arriba) o «izquierda».
    lugar: QString,
}

/// Los recientes, uno por línea: «nombre\truta».
fn recientes() -> String {
    nucleo::proyecto::recientes().iter().map(|d| format!("{}\t{}", nombre_de(d), d.display())).collect::<Vec<_>>().join("\n")
}

pub fn nombre_de(d: &Path) -> String {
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
            pestana: std::env::var("QUANTUM_PESTANA").ok().and_then(|v| v.parse().ok()).unwrap_or(-1),
            entradas: estado::con(|e| e.motor.as_ref().map_or(2, |m| m.in_channels as i32)),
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

/// Una ruta de QML (texto o `file://…`) como archivo del disco.
pub fn archivo_de(r: &str) -> PathBuf {
    let s = r.strip_prefix("file://").unwrap_or(r);
    PathBuf::from(percent_decode(s))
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

        let _medir = crate::medir::Medir::new("cancion");
        let (cargando, recibido, cambios, n) = estado::con(|e| {
            let r = e.recibir();
            e.recibir_instrumentos();
            (e.cargando.borrow().is_some(), r, e.cambios.get(), e.pistas.borrow().len() as i32)
        });
        if *self.cargando() != cargando {
            self.as_mut().set_cargando(cargando);
        }
        match recibido {
            Some(Ok(dir)) => {
                self.as_mut().set_abierta(true);
                self.as_mut().set_nombre(QString::from(&nombre_de(&dir)));
                // Vacía y después la nueva: así QML se entera aunque se vuelva a abrir la misma
                // canción (y sale de la página de inicio).
                self.as_mut().set_carpeta(QString::default());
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

    fn datos(&self) -> QString {
        let t = estado::con(|e| e.dir.borrow().clone()).and_then(|d| project::Project::load(&d).ok()).map_or_else(|| "{}".to_string(), |p| nucleo::proyecto::datos_json(&p.meta).to_string());
        QString::from(&t)
    }

    fn poner_datos(mut self: Pin<&mut Self>, datos: &QString) {
        let v: serde_json::Value = serde_json::from_str(&datos.to_string()).unwrap_or_default();
        let r = estado::con(|e| {
            let d = e.dir.borrow().clone().ok_or("No hay una canción abierta".to_string())?;
            let mut p = project::Project::load(&d).map_err(|x| format!("{x:#}"))?;
            nucleo::proyecto::poner_datos(&mut p.meta, &v);
            p.save(&d).map_err(|x| format!("No se pudieron guardar los datos: {x:#}"))?;
            Ok::<_, String>(d)
        });
        match r {
            Ok(d) => {
                self.as_mut().set_nombre(QString::from(&nombre_de(&d)));
                self.as_mut().avisar("Datos de la canción guardados");
            }
            Err(t) => self.as_mut().avisar(&t),
        }
    }

    fn nueva(mut self: Pin<&mut Self>, titulo: &QString, bpm: f64, numerador: i32, denominador: i32, datos: &QString) {
        let v: serde_json::Value = serde_json::from_str(&datos.to_string()).unwrap_or_default();
        let r = estado::con(|e| e.nueva(&titulo.to_string(), bpm as f32, (numerador.max(1) as u32, denominador.max(1) as u32), &v));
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

    fn capturar_midi(mut self: Pin<&mut Self>) {
        let t = estado::con(|e| e.capturar_midi());
        self.as_mut().avisar(&t);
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
            if e.borrar_rango() {
                return true;
            }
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

    fn duplicar(mut self: Pin<&mut Self>) {
        let n = estado::con(|e| e.duplicar());
        let t = if n == 0 { "Elige una o más regiones para duplicar".to_string() } else { format!("{n} región(es) duplicadas") };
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
        // «tipo» o «tipo:cantidad».
        let t = tipo.to_string();
        let (tipo, n) = t.split_once(':').map_or((t.as_str(), 1), |(a, b)| (a, b.parse().unwrap_or(1)));
        let t = estado::con(|e| e.agregar_pistas(tipo, n));
        self.as_mut().avisar(&t);
    }

    fn importar_archivos(mut self: Pin<&mut Self>, rutas: &QString) {
        let rutas: Vec<PathBuf> = rutas.to_string().lines().filter(|l| !l.trim().is_empty()).map(|l| archivo_de(l.trim())).collect();
        let t = estado::con(|e| {
            let inicio = e.motor.as_ref().map_or(0.0, |m| m.pos.load(std::sync::atomic::Ordering::Relaxed) as f64 / m.sample_rate as f64);
            e.importar_archivos(rutas, e.elegida.get(), inicio)
        });
        self.as_mut().avisar(&t);
    }

    fn cuadro_video(&self, s: f64) -> QString {
        QString::from(&estado::con(|e| e.cuadro_video(s)).map_or(String::new(), |p| format!("file://{}", p.display())))
    }

    fn hay_video(&self) -> bool {
        estado::con(|e| e.pistas.borrow().iter().any(|p| p.tipo == nucleo::pista::TipoPista::Video))
    }

    /// Cierra la app de inmediato (las pruebas, después de la captura).
    fn salir(self: Pin<&mut Self>) {
        std::process::exit(0);
    }

    fn leer_recientes(mut self: Pin<&mut Self>) {
        self.as_mut().set_recientes(QString::from(&recientes()));
    }
}
