//! Diálogos de archivos del sistema, sin bloquear la interfaz.
//!
//! Un diálogo abierto de forma "bloqueante" deja la ventana sin responder mientras la persona elige:
//! a los pocos segundos el escritorio (GNOME, KDE…) avisa que QUANTUM "no responde" y ofrece
//! forzar el cierre. Por eso el diálogo se abre aparte y la acción que lo pidió **se vuelve a
//! ejecutar** con la respuesta: la primera vez `pick_file()` devuelve `None` (la acción termina ahí)
//! y, cuando la persona elige, la acción corre de nuevo y esta vez recibe la ruta.
//!
//! En las pruebas automáticas (`QUANTUM_SIN_DIALOGOS`) no se abren y equivalen a "cancelado".
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};

pub fn sin_dialogos() -> bool {
    std::env::var_os("QUANTUM_SIN_DIALOGOS").is_some()
}

enum Respuesta {
    Uno(Option<PathBuf>),
    Varios(Option<Vec<PathBuf>>),
}

type Accion = Rc<dyn Fn(&str)>;

thread_local! {
    /// Respuestas que esperan a que su acción vuelva a correr.
    static RESPUESTAS: RefCell<HashMap<String, Respuesta>> = RefCell::new(HashMap::new());
    /// Quién ejecuta cada familia de acciones (prefijo de la clave → acción).
    static ACCIONES: RefCell<Vec<(String, Accion)>> = const { RefCell::new(Vec::new()) };
    /// Hay un diálogo abierto (no se abre otro encima).
    static ABIERTO: RefCell<bool> = const { RefCell::new(false) };
}

/// Registra quién ejecuta las acciones cuyas claves empiezan con `prefijo` (recibe la clave sin él).
pub fn registrar(prefijo: &str, accion: Accion) {
    ACCIONES.with(|a| a.borrow_mut().push((prefijo.to_string(), accion)));
}

fn volver_a_ejecutar(clave: &str) {
    let accion = ACCIONES.with(|a| {
        a.borrow().iter().filter(|(p, _)| clave.starts_with(p.as_str())).max_by_key(|(p, _)| p.len()).map(|(p, f)| (p.len(), f.clone()))
    });
    if let Some((n, f)) = accion {
        f(&clave[n..]);
    }
}

#[derive(Clone, Copy)]
enum Tipo {
    Abrir,
    AbrirVarios,
    Carpeta,
    Guardar,
}

pub struct Dialogo {
    clave: String,
    titulo: String,
    carpeta: Option<PathBuf>,
    nombre: Option<String>,
    filtros: Vec<(String, Vec<String>)>,
}

impl Dialogo {
    /// `clave`: la acción que pide el diálogo (la que se vuelve a ejecutar con la respuesta).
    pub fn new(clave: impl Into<String>) -> Self {
        Self { clave: clave.into(), titulo: String::new(), carpeta: None, nombre: None, filtros: vec![] }
    }
    pub fn add_filter(mut self, nombre: impl Into<String>, ext: &[impl ToString]) -> Self {
        self.filtros.push((nombre.into(), ext.iter().map(|e| e.to_string()).collect()));
        self
    }
    pub fn set_title(mut self, t: impl Into<String>) -> Self {
        self.titulo = t.into();
        self
    }
    pub fn set_directory<P: AsRef<Path>>(mut self, p: P) -> Self {
        self.carpeta = Some(p.as_ref().to_path_buf());
        self
    }
    pub fn set_file_name(mut self, n: impl Into<String>) -> Self {
        self.nombre = Some(n.into());
        self
    }

    /// La respuesta, si ya llegó; si no, abre el diálogo aparte y devuelve `None`.
    fn pedir(self, tipo: Tipo) -> Option<Respuesta> {
        if sin_dialogos() {
            return None;
        }
        if let Some(r) = RESPUESTAS.with(|r| r.borrow_mut().remove(&self.clave)) {
            return Some(r);
        }
        if ABIERTO.with(|a| a.replace(true)) {
            return None;
        }
        let mut d = rfd::AsyncFileDialog::new().set_title(&self.titulo);
        if let Some(c) = &self.carpeta {
            d = d.set_directory(c);
        }
        if let Some(n) = &self.nombre {
            d = d.set_file_name(n);
        }
        for (nombre, ext) in &self.filtros {
            d = d.add_filter(nombre, ext);
        }
        let clave = self.clave;
        let r = slint::spawn_local(async move {
            let ruta = |h: rfd::FileHandle| h.path().to_path_buf();
            let respuesta = match tipo {
                Tipo::Abrir => Respuesta::Uno(d.pick_file().await.map(ruta)),
                Tipo::Carpeta => Respuesta::Uno(d.pick_folder().await.map(ruta)),
                Tipo::Guardar => Respuesta::Uno(d.save_file().await.map(ruta)),
                Tipo::AbrirVarios => Respuesta::Varios(d.pick_files().await.map(|v| v.into_iter().map(ruta).collect())),
            };
            ABIERTO.with(|a| *a.borrow_mut() = false);
            RESPUESTAS.with(|r| r.borrow_mut().insert(clave.clone(), respuesta));
            volver_a_ejecutar(&clave);
            // Si la acción no la usó, no queda guardada para la próxima vez.
            RESPUESTAS.with(|r| r.borrow_mut().remove(&clave));
        });
        if r.is_err() {
            ABIERTO.with(|a| *a.borrow_mut() = false);
        }
        None
    }

    fn uno(self, tipo: Tipo) -> Option<PathBuf> {
        match self.pedir(tipo)? {
            Respuesta::Uno(r) => r,
            Respuesta::Varios(v) => v.and_then(|v| v.into_iter().next()),
        }
    }
    pub fn pick_file(self) -> Option<PathBuf> {
        self.uno(Tipo::Abrir)
    }
    pub fn pick_folder(self) -> Option<PathBuf> {
        self.uno(Tipo::Carpeta)
    }
    pub fn save_file(self) -> Option<PathBuf> {
        self.uno(Tipo::Guardar)
    }
    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        match self.pedir(Tipo::AbrirVarios)? {
            Respuesta::Varios(v) => v,
            Respuesta::Uno(r) => r.map(|r| vec![r]),
        }
    }
}
