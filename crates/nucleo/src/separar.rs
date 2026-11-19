//! Separar una región en pistas con IA local: voz, batería, bajo, guitarra, piano y otros (modelo
//! htdemucs de 6 fuentes, MIT). Dos motores, que se instalan desde QUANTUM mismo:
//! - Procesador: demucs.cpp (MIT), un programa aparte, unos 60 MB.
//! - GPU (NVIDIA): Demucs con PyTorch para CUDA en un entorno de Python propio (unos 2,5 GB), mucho
//!   más rápido.
//!
//! Se eligen las pistas que se quieren (lo demás puede ir junto en «Resto»); las pistas nuevas
//! quedan alineadas con la región, con el color de su instrumento, y la región se silencia.
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::mpsc;

/// Las fuentes del modelo: nombre en inglés (el del modelo), en castellano y color.
pub const FUENTES: [(&str, &str, u32); 6] = [
    ("vocals", "Voz", 0xE5534B),
    ("drums", "Batería", 0xE0A020),
    ("bass", "Bajo", 0x3F8FE0),
    ("guitar", "Guitarra", 0x4CB860),
    ("piano", "Piano", 0xA070E0),
    ("other", "Otros", 0x8A93A3),
];

pub const SCRIPT_CPU: &str = include_str!("../../../scripts/instalar-separador.sh");
pub const SCRIPT_GPU: &str = include_str!("../../../scripts/instalar-separador-gpu.sh");
pub const SEPARAR_GPU: &str = include_str!("../../../scripts/separar_gpu.py");

pub enum Separacion {
    Progreso(f32, String),
    Error(String),
    Listo { nombre: String, inicio: u64, region: (usize, usize), pistas: Vec<(String, u32, Vec<[f32; 2]>)> },
    /// Instalando un motor: una línea de lo que va haciendo, y el final (bien o mal).
    Instalando(String),
    Instalado(bool, String),
}

pub fn carpeta() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share"));
    base.join("quantum-daw/ia")
}

/// El motor de procesador (programa y modelo), si está instalado.
pub fn instalado_cpu() -> Option<(PathBuf, PathBuf)> {
    let d = carpeta();
    let bin = d.join("demucs.cpp/build/demucs_mt.cpp.main");
    let modelo = d.join("modelos/ggml-model-htdemucs-6s-f16.bin");
    (bin.is_file() && modelo.is_file()).then_some((bin, modelo))
}

/// El Python del motor GPU, si está instalado.
pub fn instalado_gpu() -> Option<PathBuf> {
    let d = carpeta().join("gpu");
    let py = d.join("bin/python");
    (py.is_file() && d.join(".listo").is_file()).then_some(py)
}

/// Instala un motor («cpu» o «gpu») en otro hilo, contando lo que hace.
pub fn instalar(cual: &str, enviar: &mpsc::Sender<Separacion>) {
    let (script, nombre) = if cual == "gpu" { (SCRIPT_GPU, "motor GPU") } else { (SCRIPT_CPU, "motor de procesador") };
    let enviar = enviar.clone();
    let nombre = nombre.to_string();
    std::thread::spawn(move || {
        let ruta = std::env::temp_dir().join(format!("quantum-instalar-{}.sh", std::process::id()));
        if let Err(e) = std::fs::write(&ruta, script) {
            let _ = enviar.send(Separacion::Instalado(false, format!("No se pudo preparar la instalación: {e}")));
            return;
        }
        let hijo = std::process::Command::new("bash")
            .arg(&ruta)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn();
        let mut hijo = match hijo {
            Ok(h) => h,
            Err(e) => {
                let _ = enviar.send(Separacion::Instalado(false, format!("No se pudo instalar: {e}")));
                return;
            }
        };
        // Lo que dice la instalación (salida y errores), línea por línea.
        let err = hijo.stderr.take();
        let enviar_err = enviar.clone();
        let errores = std::thread::spawn(move || {
            let mut ultimas = Vec::new();
            if let Some(e) = err {
                for l in BufReader::new(e).lines().map_while(Result::ok) {
                    let l = l.trim().to_string();
                    if !l.is_empty() {
                        let _ = enviar_err.send(Separacion::Instalando(l.clone()));
                        ultimas.push(l);
                        if ultimas.len() > 4 {
                            ultimas.remove(0);
                        }
                    }
                }
            }
            ultimas
        });
        if let Some(o) = hijo.stdout.take() {
            for l in BufReader::new(o).lines().map_while(Result::ok) {
                let l = l.trim().to_string();
                if !l.is_empty() {
                    let _ = enviar.send(Separacion::Instalando(l));
                }
            }
        }
        let ok = hijo.wait().is_ok_and(|s| s.success());
        let ultimas = errores.join().unwrap_or_default();
        let _ = std::fs::remove_file(&ruta);
        let _ = enviar.send(Separacion::Instalado(
            ok,
            if ok { format!("Separador de pistas: {nombre} instalado") } else { format!("No se pudo instalar el {nombre}: {}", ultimas.join(" · ")) },
        ));
    });
}

/// Arma las pistas pedidas: las fuentes elegidas (bits de `mascara`, en el orden de `FUENTES`) y,
/// si `resto`, lo demás sumado en «Resto». Devuelve (nombre, color, audio).
pub fn repartir(fuentes: Vec<(String, Vec<[f32; 2]>)>, mascara: u32, resto: bool) -> Vec<(String, u32, Vec<[f32; 2]>)> {
    let mut salida = Vec::new();
    let mut suma: Vec<[f32; 2]> = Vec::new();
    for (k, &(ingles, nombre, color)) in FUENTES.iter().enumerate() {
        let Some((_, audio)) = fuentes.iter().find(|f| f.0 == ingles) else { continue };
        if mascara & (1 << k) != 0 {
            salida.push((nombre.to_string(), color, audio.clone()));
        } else if resto {
            if suma.len() < audio.len() {
                suma.resize(audio.len(), [0.0; 2]);
            }
            for (r, s) in suma.iter_mut().zip(audio) {
                *r = [r[0] + s[0], r[1] + s[1]];
            }
        }
    }
    if !suma.is_empty() {
        salida.push((if mascara == 1 { "Acompañamiento" } else { "Resto" }.to_string(), 0x6B7280, suma));
    }
    salida
}

/// Lee un número de avance de una línea: «AVANCE 45» (GPU) o «[THREAD 3] ( 45.000%)» (procesador).
pub fn avance_de(linea: &str) -> Option<(Option<usize>, f32)> {
    if let Some(r) = linea.strip_prefix("AVANCE ") {
        return r.trim().parse().ok().map(|p| (None, p));
    }
    let hilo = linea.split("[THREAD ").nth(1).and_then(|r| r.split(']').next()).and_then(|n| n.trim().parse::<usize>().ok());
    let pct = linea.split('(').nth(1).and_then(|r| r.split('%').next()).and_then(|n| n.trim().parse::<f32>().ok());
    Some((Some(hilo?), pct?))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn repartir_lo_elegido_y_el_resto() {
        let f = |n: &str, v: f32| (n.to_string(), vec![[v, v]; 4]);
        let todas = || vec![f("drums", 1.0), f("bass", 2.0), f("other", 3.0), f("vocals", 4.0), f("guitar", 5.0), f("piano", 6.0)];
        let dos = repartir(todas(), 1, true);
        assert_eq!(dos.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Voz", "Acompañamiento"]);
        assert_eq!(dos[1].2[0][0], 1.0 + 2.0 + 3.0 + 5.0 + 6.0);
        let tres = repartir(todas(), 0b000111, false);
        assert_eq!(tres.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Voz", "Batería", "Bajo"]);
        assert_eq!(repartir(todas(), 0b111111, true).len(), 6);
    }

    #[test]
    fn avance_de_los_dos_motores() {
        assert_eq!(avance_de("AVANCE 45"), Some((None, 45.0)));
        assert_eq!(avance_de("[THREAD 3] ( 45.500%) Encoder"), Some((Some(3), 45.5)));
        assert_eq!(avance_de("demucs_model_load returned true"), None);
    }
}
