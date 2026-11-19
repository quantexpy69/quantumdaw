//! separar: la parte que toca el estado y la ventana (lo demás está en `nucleo::separar`).
use crate::{Estado, Pista, TipoPista};
use engine::{AudioBuf, Clip};
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, mpsc};
pub use nucleo::separar::*;

impl Estado {
    /// Empieza a separar la región elegida (en otro hilo). `gpu`: usar ese motor si está.
    pub fn separar_region(&self, mascara: u32, resto: bool, gpu: bool, enviar: &mpsc::Sender<Separacion>, cancelar: Arc<AtomicBool>) -> Result<String, String> {
        let motor_gpu = if gpu { instalado_gpu() } else { None };
        let motor_cpu = instalado_cpu();
        if motor_gpu.is_none() && motor_cpu.is_none() {
            return Err("Instala primero un motor del separador".into());
        }
        if mascara == 0 && !resto {
            return Err("Elige al menos una pista".into());
        }
        let (i, j) = self.seleccion.ok_or("Elige una región de audio")?;
        let c = self.pistas.get(i).and_then(|p| p.clips.get(j)).ok_or("Elige una región de audio")?;
        let b = c.buf().ok_or("Esa región no es de audio")?;
        let (a, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
        let tramo = b.frames[a..z].to_vec();
        let nombre = std::path::Path::new(&b.file).file_stem().map_or("Región".to_string(), |s| s.to_string_lossy().to_string());
        let (sr, inicio, enviar) = (self.motor.sample_rate, c.start, enviar.clone());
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
                    let hilos = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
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

    /// Pone las pistas separadas debajo de todo, alineadas con la región y con el color de su
    /// instrumento, y silencia la región.
    pub fn colocar_separadas(&mut self, nombre: &str, inicio: u64, region: (usize, usize), pistas: Vec<(String, u32, Vec<[f32; 2]>)>) -> String {
        self.paso();
        let n = pistas.len();
        for (fuente, color, frames) in pistas {
            let clip = Clip::audio(AudioBuf::new(format!("{nombre} - {fuente}"), frames), inicio);
            self.insertar_pista(Pista::nueva(format!("{fuente} ({nombre})"), color, TipoPista::Audio, vec![clip]));
        }
        if let Some(c) = self.pistas.get_mut(region.0).and_then(|p| p.clips.get_mut(region.1)) {
            c.gain = 0.0;
            self.refrescar_region(region.0, region.1);
        }
        self.grafo_pendiente = true;
        format!("«{nombre}» separada en {n} pistas (la región original quedó silenciada)")
    }
}
