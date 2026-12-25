//! Registro de la app (`registros/quantum-daw.log`, la misma carpeta que la app clásica): inicios y,
//! si la app se cierra por un error, qué pasó y dónde, para poder arreglarlo.
use std::{io::Write, path::PathBuf};

pub fn carpeta() -> PathBuf {
    crate::librerias::carpeta("").parent().map_or_else(PathBuf::new, |d| d.join("registros"))
}

pub fn escribir(tipo: &str, texto: &str) {
    let dir = carpeta();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("quantum-daw.log")) {
        let _ = writeln!(f, "{} [{tipo}] {texto}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    }
}

/// Anota el inicio y, ante un error que cierra la app (en cualquier hilo, también el de audio), el
/// mensaje, el lugar y la traza.
pub fn iniciar(version: &str) {
    if std::env::var_os("QUANTUM_CAPTURA").is_none() {
        escribir("INICIO", &format!("QUANTUM {version} (interfaz nueva) · {} {}", std::env::consts::OS, std::env::consts::ARCH));
    }
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let hilo = std::thread::current().name().unwrap_or("sin nombre").to_string();
        let lugar = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let msg = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let traza = std::backtrace::Backtrace::force_capture();
        escribir("CIERRE", &format!("hilo «{hilo}» · {lugar} · {msg}\n{traza}"));
        anterior(info);
    }));
}
