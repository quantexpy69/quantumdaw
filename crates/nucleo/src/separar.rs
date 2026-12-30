//! Separar una región en pistas con IA local: voz, batería, bajo, guitarra, piano y otros (modelo
//! htdemucs de 6 fuentes, MIT). Dos motores, que se instalan desde QUANTUM mismo:
//! - Procesador: demucs.cpp (MIT), un programa aparte, unos 60 MB.
//! - GPU (NVIDIA): Demucs con PyTorch para CUDA en un entorno de Python propio (unos 2,5 GB), mucho
//!   más rápido.
//!
//! Se eligen las pistas que se quieren (lo demás puede ir junto en «Resto»); las pistas nuevas
//! quedan alineadas con la región, con el color de su instrumento, y la región se silencia.
use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, mpsc};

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

/// Separa `tramo` (audio a `sr`) en otro hilo con el motor GPU (si `gpu` y está) o el de
/// procesador. Manda el avance y, al final, `Listo` con las pistas pedidas o `Error`. `nombre`,
/// `inicio` y `region` vuelven en `Listo` para colocar las pistas.
#[allow(clippy::too_many_arguments)]
pub fn lanzar(tramo: Vec<[f32; 2]>, sr: u32, nombre: String, inicio: u64, region: (usize, usize), mascara: u32, resto: bool, gpu: bool, enviar: &mpsc::Sender<Separacion>, cancelar: Arc<AtomicBool>) -> Result<String, String> {
    let motor_gpu = if gpu { instalado_gpu() } else { None };
    let motor_cpu = instalado_cpu();
    if motor_gpu.is_none() && motor_cpu.is_none() {
        return Err("Instala primero un motor del separador".into());
    }
    if mascara == 0 && !resto {
        return Err("Elige al menos una pista".into());
    }
    let (i, j) = region;
    let enviar = enviar.clone();
    let motor_texto = if motor_gpu.is_some() { "GPU" } else { "procesador" };
    let segundos = tramo.len() as f32 / sr as f32;
        std::thread::spawn(move || {
            let r = (|| -> Result<Vec<(String, Vec<[f32; 2]>)>, String> {
                let dir = std::env::temp_dir().join(format!("quantum-separar-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(dir.join("salida")).map_err(|e| e.to_string())?;
                // El modelo trabaja a 44,1 kHz.
                let entrada = engine::resample(tramo, sr, 44_100);
                let muestras: Vec<f32> = entrada.iter().flat_map(|f| [f[0], f[1]]).collect();
                let mut comando = if let Some(py) = &motor_gpu {
                    let raw = dir.join("entrada.f32");
                    std::fs::write(&raw, muestras.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>()).map_err(|e| e.to_string())?;
                    let script = dir.join("separar_gpu.py");
                    std::fs::write(&script, SEPARAR_GPU).map_err(|e| e.to_string())?;
                    let mut c = std::process::Command::new(py);
                    c.arg(&script).arg(&raw).arg(dir.join("salida"));
                    c
                } else {
                    let (bin, modelo) = motor_cpu.clone().ok_or("falta el motor")?;
                    let wav = dir.join("entrada.wav");
                    project::write_wav(&wav, 44_100, 2, 24, &muestras).map_err(|e| e.to_string())?;
                    // Un hilo cada 2,5 s de audio (entre 1 y 8, sin pasar los núcleos): con audio corto y
                    // muchos hilos, demucs.cpp se cae (pedazos de menos de ~1 s) y además va más lento.
                    let nucleos = std::thread::available_parallelism().map_or(4, |n| n.get());
                    let hilos = ((entrada.len() as f64 / 44_100.0 / 2.5).floor() as usize).clamp(1, nucleos.clamp(1, 8));
                    let mut c = std::process::Command::new(bin);
                    c.arg(modelo).arg(&wav).arg(dir.join("salida")).arg(hilos.to_string());
                    c
                };
                let mut hijo = comando
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .map_err(|e| format!("no se pudo abrir el separador: {e}"))?;
                // Los errores, guardados aparte (para decir por qué falló).
                let mut err = hijo.stderr.take();
                let errores = std::thread::spawn(move || {
                    let mut s = String::new();
                    if let Some(e) = err.as_mut() {
                        let _ = e.read_to_string(&mut s);
                    }
                    s
                });
                let mut por_hilo: Vec<f32> = Vec::new();
                let mut ultimo = -1.0f32;
                let empezo = std::time::Instant::now();
                if let Some(out) = hijo.stdout.take() {
                    for linea in BufReader::new(out).lines().map_while(Result::ok) {
                        if cancelar.load(Relaxed) {
                            let _ = hijo.kill();
                            break;
                        }
                        let Some((hilo, p)) = avance_de(&linea) else { continue };
                        let total = match hilo {
                            Some(h) => {
                                if por_hilo.len() <= h {
                                    por_hilo.resize(h + 1, 0.0);
                                }
                                por_hilo[h] = por_hilo[h].max(p);
                                por_hilo.iter().sum::<f32>() / por_hilo.len().max(1) as f32
                            }
                            None => p,
                        };
                        if (total - ultimo).abs() >= 1.0 {
                            ultimo = total;
                            let pasado = empezo.elapsed().as_secs_f32();
                            let falta = if total > 3.0 { format!(" · faltan unos {:.0} s", pasado * (100.0 - total) / total) } else { String::new() };
                            let _ = enviar.send(Separacion::Progreso(total / 100.0, format!("Separando «{nombre}» con la {motor_texto}… {total:.0} %{falta}")));
                        }
                    }
                }
                let estado = hijo.wait().map_err(|e| e.to_string())?;
                let detalle = errores.join().unwrap_or_default();
                if cancelar.load(Relaxed) {
                    let _ = std::fs::remove_dir_all(&dir);
                    return Err("cancelada".into());
                }
                if !estado.success() {
                    let ultima = detalle.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
                    return Err(format!("el separador terminó con un error {ultima}"));
                }
                let mut fuentes = Vec::new();
                for e in std::fs::read_dir(dir.join("salida")).map_err(|e| e.to_string())?.flatten() {
                    let p = e.path();
                    let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
                    let ingles = stem.rsplit('_').next().unwrap_or(&stem).to_string();
                    let frames = if p.extension().is_some_and(|x| x == "f32") {
                        let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
                        let v: Vec<[f32; 2]> = bytes
                            .chunks_exact(8)
                            .map(|c| [f32::from_le_bytes([c[0], c[1], c[2], c[3]]), f32::from_le_bytes([c[4], c[5], c[6], c[7]])])
                            .collect();
                        engine::resample(v, 44_100, sr)
                    } else {
                        engine::decode(&p, sr).map_err(|e| format!("{e:#}"))?
                    };
                    fuentes.push((ingles, frames));
                }
                let _ = std::fs::remove_dir_all(&dir);
                if fuentes.is_empty() {
                    return Err("el separador no dejó pistas".into());
                }
                Ok(fuentes)
            })();
            let _ = enviar.send(match r {
                Ok(fuentes) => Separacion::Listo { nombre, inicio, region: (i, j), pistas: repartir(fuentes, mascara, resto) },
                Err(e) if e == "cancelada" => Separacion::Error("Separación cancelada".into()),
                Err(e) => Separacion::Error(format!("No se pudo separar: {e}")),
            });
        });
    Ok(format!("Separando con la {motor_texto} ({segundos:.0} s de audio)…"))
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

// ───────────────────────── Motor propio: ONNX dentro de QUANTUM ─────────────────────────
//
// Sin programas aparte ni Python: el modelo htdemucs (MIT) en ONNX corre con ONNX Runtime en el
// mismo programa. Se descarga la primera vez que se usa. Trabaja a 44,1 kHz en ventanas de 7,8 s
// que se solapan un cuarto y se juntan con fundidos lineales.

/// Un modelo para separar: id, nombre, cuántas partes, archivo, dirección, tamaño y el orden de
/// sus fuentes (nombres en inglés, como en `FUENTES`).
pub struct Modelo {
    pub id: &'static str,
    pub nombre: &'static str,
    pub archivo: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub fuentes: &'static [&'static str],
}

pub const MODELOS: [Modelo; 2] = [
    Modelo {
        id: "4",
        nombre: "4 partes: voz, batería, bajo y otros",
        archivo: "htdemucs-4.onnx",
        url: "https://huggingface.co/StemSplitio/htdemucs-onnx/resolve/main/htdemucs_fp16weights.onnx",
        bytes: 165_612_636,
        fuentes: &["drums", "bass", "other", "vocals"],
    },
    Modelo {
        id: "6",
        nombre: "6 partes: voz, batería, bajo, guitarra, piano y otros",
        archivo: "htdemucs-6.onnx",
        url: "https://huggingface.co/smank/htdemucs-onnx/resolve/main/htdemucs_6s.onnx",
        bytes: 246_034_354,
        fuentes: &["drums", "bass", "other", "vocals", "guitar", "piano"],
    },
];

pub fn modelo(id: &str) -> &'static Modelo {
    MODELOS.iter().find(|m| m.id == id).unwrap_or(&MODELOS[0])
}

pub fn ruta_modelo(m: &Modelo) -> PathBuf {
    carpeta().join("modelos").join(m.archivo)
}

pub fn modelo_instalado(m: &Modelo) -> bool {
    ruta_modelo(m).is_file()
}

/// Muestras por ventana del modelo (7,8 s a 44,1 kHz).
pub const VENTANA: usize = 343_980;

/// Descarga el modelo con curl, contando el avance; corta si se cancela.
fn descargar_modelo(m: &Modelo, enviar: &mpsc::Sender<Separacion>, cancelar: &AtomicBool) -> Result<PathBuf, String> {
    let destino = ruta_modelo(m);
    if destino.is_file() {
        return Ok(destino);
    }
    let parte = destino.with_extension("part");
    std::fs::create_dir_all(destino.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut curl = std::process::Command::new("curl");
    curl.args(["-sfL", "--retry", "2", "-o"]).arg(&parte).arg(m.url);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        curl.creation_flags(0x0800_0000);
    }
    let mut hijo = curl.spawn().map_err(|e| format!("no se pudo ejecutar curl: {e}"))?;
    loop {
        if cancelar.load(Relaxed) {
            let _ = hijo.kill();
            let _ = hijo.wait();
            let _ = std::fs::remove_file(&parte);
            return Err("cancelada".into());
        }
        if let Some(st) = hijo.try_wait().map_err(|e| e.to_string())? {
            if !st.success() {
                let _ = std::fs::remove_file(&parte);
                return Err("la descarga del modelo falló (revisa la conexión)".into());
            }
            break;
        }
        let hay = std::fs::metadata(&parte).map_or(0, |x| x.len());
        let f = (hay as f32 / m.bytes as f32).min(1.0);
        let _ = enviar.send(Separacion::Progreso(f, format!("Descargando el modelo de {} (una sola vez)… {:.0} %", crate::librerias::tamano(m.bytes), f * 100.0)));
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    std::fs::rename(&parte, &destino).map_err(|e| e.to_string())?;
    Ok(destino)
}

/// Pesos de una ventana: sube en el primer cuarto y baja en el último (el solape).
fn pesos(n: usize, solape: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let sube = (i + 1) as f32 / solape as f32;
            let baja = (n - i) as f32 / solape as f32;
            sube.min(baja).min(1.0)
        })
        .collect()
}

fn error_ort(e: impl std::fmt::Display) -> String {
    format!("{e}")
}

/// El entorno de ONNX Runtime, uno solo para todo el programa.
pub(crate) fn entorno() -> Result<&'static ort::environment::Environment, String> {
    static ENTORNO: std::sync::OnceLock<Result<ort::environment::Environment, String>> = std::sync::OnceLock::new();
    ENTORNO.get_or_init(|| ort::init().with_name("quantum").build().map_err(error_ort)).as_ref().map_err(|e| e.clone())
}

/// Separa audio a 44,1 kHz (estéreo) con el modelo: una pista por fuente, en el orden del modelo.
/// `avance(fracción)` se llama tras cada ventana; devuelve Err("cancelada") si se cancela.
pub fn separar_onnx(ruta: &std::path::Path, entrada: &[[f32; 2]], fuentes: usize, cancelar: &AtomicBool, mut avance: impl FnMut(f32)) -> Result<Vec<Vec<[f32; 2]>>, String> {
    use ort::session::Session;
    use ort::value::Tensor;
    let entorno = entorno()?;
    // Deja dos núcleos libres para que el audio y la interfaz sigan andando.
    let hilos = std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(2).max(1);
    let mut sesion = Session::builder(entorno)
        .map_err(error_ort)?
        .with_intra_threads(hilos)
        .map_err(error_ort)?
        .commit_from_file(ruta)
        .map_err(|e| format!("no se pudo abrir el modelo: {e}"))?;
    let nombre_entrada = sesion.inputs().first().map(|i| i.name().to_string()).ok_or("el modelo no tiene entrada")?;
    let n = VENTANA;
    let solape = n / 4;
    let paso = n - solape;
    let largo = entrada.len();
    let ventanas = if largo <= n { 1 } else { (largo - solape).div_ceil(paso) };
    let w = pesos(n, solape);
    let mut salida = vec![vec![[0.0f32; 2]; largo]; fuentes];
    let mut suma = vec![0.0f32; largo];
    let mut datos = vec![0.0f32; 2 * n];
    for v in 0..ventanas {
        if cancelar.load(Relaxed) {
            return Err("cancelada".into());
        }
        let ini = v * paso;
        let fin = (ini + n).min(largo);
        datos.iter_mut().for_each(|x| *x = 0.0);
        for (i, f) in entrada[ini..fin].iter().enumerate() {
            datos[i] = f[0];
            datos[n + i] = f[1];
        }
        let x = Tensor::from_array(([1usize, 2, n], datos.clone())).map_err(error_ort)?;
        let out = sesion.run(ort::inputs![nombre_entrada.as_str() => x]).map_err(|e| format!("el modelo falló: {e}"))?;
        let (forma, y) = out[0].try_extract_tensor::<f32>().map_err(error_ort)?;
        if forma.len() != 4 || forma[1] as usize != fuentes || forma[3] as usize != n {
            return Err(format!("el modelo devolvió una forma inesperada {forma:?}"));
        }
        for (s, pista) in salida.iter_mut().enumerate() {
            let base = s * 2 * n;
            for i in 0..fin - ini {
                let p = w[i];
                let f = &mut pista[ini + i];
                f[0] += y[base + i] * p;
                f[1] += y[base + n + i] * p;
            }
        }
        for i in 0..fin - ini {
            suma[ini + i] += w[i];
        }
        avance((v + 1) as f32 / ventanas as f32);
    }
    for pista in salida.iter_mut() {
        for (f, &p) in pista.iter_mut().zip(&suma) {
            if p > 0.0 {
                f[0] /= p;
                f[1] /= p;
            }
        }
    }
    Ok(salida)
}

/// Como [`lanzar`], con el motor propio y el modelo `id` («4» o «6»): lo descarga si falta y
/// separa en otro hilo.
#[allow(clippy::too_many_arguments)]
pub fn lanzar_onnx(id: &str, tramo: Vec<[f32; 2]>, sr: u32, nombre: String, inicio: u64, region: (usize, usize), mascara: u32, resto: bool, enviar: &mpsc::Sender<Separacion>, cancelar: Arc<AtomicBool>) -> Result<String, String> {
    if mascara == 0 && !resto {
        return Err("Elige al menos una pista".into());
    }
    let m = modelo(id);
    let enviar = enviar.clone();
    let segundos = tramo.len() as f32 / sr as f32;
    std::thread::spawn(move || {
        let r = (|| -> Result<Vec<(String, Vec<[f32; 2]>)>, String> {
            let ruta = descargar_modelo(m, &enviar, &cancelar)?;
            let _ = enviar.send(Separacion::Progreso(0.0, format!("Preparando el separador para «{nombre}»…")));
            let entrada = engine::resample(tramo, sr, 44_100);
            let empezo = std::time::Instant::now();
            let pistas = separar_onnx(&ruta, &entrada, m.fuentes.len(), &cancelar, |f| {
                let pasado = empezo.elapsed().as_secs_f32();
                let falta = if f > 0.02 { format!(" · faltan unos {:.0} s", pasado * (1.0 - f) / f) } else { String::new() };
                let _ = enviar.send(Separacion::Progreso(f, format!("Separando «{nombre}»… {:.0} %{falta}", f * 100.0)));
            })?;
            Ok(m.fuentes.iter().zip(pistas).map(|(ingles, audio)| (ingles.to_string(), engine::resample(audio, 44_100, sr))).collect())
        })();
        let _ = enviar.send(match r {
            Ok(fuentes) => Separacion::Listo { nombre, inicio, region, pistas: repartir(fuentes, mascara, resto) },
            Err(e) if e == "cancelada" => Separacion::Error("Separación cancelada".into()),
            Err(e) => Separacion::Error(format!("No se pudo separar: {e}")),
        });
    });
    Ok(format!("Separando {segundos:.0} s de audio…"))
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
    fn pesos_del_solape_suman_parejo() {
        let n = 400;
        let w = pesos(n, n / 4);
        let paso = n - n / 4;
        // En la zona solapada, la ventana que baja y la que sube suman 1 (más o menos un paso).
        for i in 0..n / 4 {
            let s = w[paso + i] + w[i];
            assert!((s - 1.0).abs() < 0.02, "{i}: {s}");
        }
        assert_eq!(w[n / 2], 1.0);
    }

    #[test]
    fn avance_de_los_dos_motores() {
        assert_eq!(avance_de("AVANCE 45"), Some((None, 45.0)));
        assert_eq!(avance_de("[THREAD 3] ( 45.500%) Encoder"), Some((Some(3), 45.5)));
        assert_eq!(avance_de("demucs_model_load returned true"), None);
    }
}
