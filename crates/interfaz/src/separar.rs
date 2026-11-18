//! Separar una región en pistas con IA local: voz, batería, bajo, guitarra, piano y otros (modelo
//! htdemucs de 6 fuentes, MIT), con demucs.cpp (MIT) como programa aparte, en el procesador y sin
//! internet. Se instala con `scripts/instalar-separador.sh`. Las pistas nuevas quedan alineadas
//! con la región, que se silencia (no se borra).
use crate::{COLORES, Estado, Pista, TipoPista};
use engine::{AudioBuf, Clip};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::mpsc;

pub enum Separacion {
    Progreso(String),
    Error(String),
    Listo { nombre: String, inicio: u64, region: (usize, usize), pistas: Vec<(String, Vec<[f32; 2]>)> },
}

fn carpeta() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share"));
    base.join("quantum-daw/ia")
}

/// El programa y el modelo, si están instalados.
pub fn instalado() -> Option<(PathBuf, PathBuf)> {
    let d = carpeta();
    let bin = d.join("demucs.cpp/build/demucs_mt.cpp.main");
    let modelo = d.join("modelos/ggml-model-htdemucs-6s-f16.bin");
    (bin.is_file() && modelo.is_file()).then_some((bin, modelo))
}

/// Nombre en castellano de cada fuente del modelo.
fn nombre_fuente(ingles: &str) -> &'static str {
    match ingles {
        "drums" => "Batería",
        "bass" => "Bajo",
        "vocals" => "Voz",
        "guitar" => "Guitarra",
        "piano" => "Piano",
        _ => "Otros",
    }
}

/// Junta las fuentes según el modo (las que no van por separado, sumadas en «Otros» o
/// «Acompañamiento»), en un orden fijo.
fn repartir(mut fuentes: Vec<(String, Vec<[f32; 2]>)>, modo: u32) -> Vec<(String, Vec<[f32; 2]>)> {
    let solas: &[&str] = match modo {
        0 => &["Voz"],
        1 => &["Voz", "Batería", "Bajo"],
        _ => &["Voz", "Batería", "Bajo", "Guitarra", "Piano"],
    };
    let resto_nombre = if modo == 0 { "Acompañamiento" } else { "Otros" };
    let mut resto: Vec<[f32; 2]> = Vec::new();
    let mut salida = Vec::new();
    for n in solas {
        if let Some(k) = fuentes.iter().position(|f| f.0 == *n) {
            salida.push(fuentes.remove(k));
        }
    }
    for (_, a) in fuentes {
        if resto.len() < a.len() {
            resto.resize(a.len(), [0.0; 2]);
        }
        for (r, s) in resto.iter_mut().zip(a) {
            *r = [r[0] + s[0], r[1] + s[1]];
        }
    }
    if !resto.is_empty() {
        salida.push((resto_nombre.to_string(), resto));
    }
    salida
}

impl Estado {
    /// Empieza a separar la región elegida (en otro hilo). Devuelve el aviso o el error.
    pub fn separar_region(&self, modo: u32, enviar: &mpsc::Sender<Separacion>) -> Result<String, String> {
        let (bin, modelo) = instalado().ok_or("El separador de pistas no está instalado")?;
        let (i, j) = self.seleccion.ok_or("Elige una región de audio")?;
        let c = self.pistas.get(i).and_then(|p| p.clips.get(j)).ok_or("Elige una región de audio")?;
        let b = c.buf().ok_or("Esa región no es de audio")?;
        let (a, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
        let tramo = b.frames[a..z].to_vec();
        let nombre = std::path::Path::new(&b.file).file_stem().map_or("Región".to_string(), |s| s.to_string_lossy().to_string());
        let (sr, inicio, enviar) = (self.motor.sample_rate, c.start, enviar.clone());
        let segundos = tramo.len() as f32 / sr as f32;
        std::thread::spawn(move || {
            let r = (|| -> Result<Vec<(String, Vec<[f32; 2]>)>, String> {
                let dir = std::env::temp_dir().join(format!("quantum-separar-{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                // El modelo trabaja a 44,1 kHz.
                let entrada = engine::resample(tramo, sr, 44_100);
                let muestras: Vec<f32> = entrada.iter().flat_map(|f| [f[0], f[1]]).collect();
                let wav = dir.join("entrada.wav");
                project::write_wav(&wav, 44_100, 2, 24, &muestras).map_err(|e| e.to_string())?;
                let hilos = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
                let mut hijo = std::process::Command::new(&bin)
                    .arg(&modelo)
                    .arg(&wav)
                    .arg(dir.join("salida"))
                    .arg(hilos.to_string())
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                    .map_err(|e| format!("no se pudo abrir el separador: {e}"))?;
                // Avance: cada hilo dice «[THREAD k] ( 45.000%)»; se muestra el promedio.
                let mut avance = vec![0f32; hilos];
                let mut ultimo = -1i32;
                if let Some(out) = hijo.stdout.take() {
                    for linea in BufReader::new(out).lines().map_while(Result::ok) {
                        let hilo = linea.split("[THREAD ").nth(1).and_then(|r| r.split(']').next()).and_then(|n| n.trim().parse::<usize>().ok());
                        let pct = linea.split('(').nth(1).and_then(|r| r.split('%').next()).and_then(|n| n.trim().parse::<f32>().ok());
                        if let (Some(h), Some(p)) = (hilo, pct)
                            && h < avance.len()
                        {
                            avance[h] = avance[h].max(p);
                            let total = (avance.iter().sum::<f32>() / avance.len() as f32) as i32;
                            if total != ultimo {
                                ultimo = total;
                                let _ = enviar.send(Separacion::Progreso(format!("Separando «{nombre}» con IA… {total} %")));
                            }
                        }
                    }
                }
                let estado = hijo.wait().map_err(|e| e.to_string())?;
                if !estado.success() {
                    return Err("el separador terminó con un error".into());
                }
                let mut fuentes = Vec::new();
                for e in std::fs::read_dir(dir.join("salida")).map_err(|e| e.to_string())?.flatten() {
                    let p = e.path();
                    let Some(stem) = p.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
                    let Some(ingles) = stem.rsplit('_').next() else { continue };
                    let frames = engine::decode(&p, sr).map_err(|e| format!("{e:#}"))?;
                    fuentes.push((nombre_fuente(ingles).to_string(), frames));
                }
                let _ = std::fs::remove_dir_all(&dir);
                if fuentes.is_empty() {
                    return Err("el separador no dejó pistas".into());
                }
                Ok(repartir(fuentes, modo))
            })();
            let _ = enviar.send(match r {
                Ok(pistas) => Separacion::Listo { nombre, inicio, region: (i, j), pistas },
                Err(e) => Separacion::Error(format!("No se pudo separar: {e}")),
            });
        });
        Ok(format!("Separando con IA ({:.0} s de audio; tarda más o menos lo mismo que dura, según el procesador)…", segundos))
    }

    /// Pone las pistas separadas debajo de todo, alineadas con la región, y silencia la región.
    pub fn colocar_separadas(&mut self, nombre: &str, inicio: u64, region: (usize, usize), pistas: Vec<(String, Vec<[f32; 2]>)>) -> String {
        self.paso();
        let n = pistas.len();
        for (fuente, frames) in pistas {
            let color = COLORES[self.pistas.len() % COLORES.len()];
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

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn repartir_en_dos_cuatro_y_seis() {
        let f = |n: &str, v: f32| (n.to_string(), vec![[v, v]; 4]);
        let todas = || vec![f("Batería", 1.0), f("Bajo", 2.0), f("Otros", 3.0), f("Voz", 4.0), f("Guitarra", 5.0), f("Piano", 6.0)];
        let dos = repartir(todas(), 0);
        assert_eq!(dos.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Voz", "Acompañamiento"]);
        assert_eq!(dos[1].1[0][0], 1.0 + 2.0 + 3.0 + 5.0 + 6.0);
        let cuatro = repartir(todas(), 1);
        assert_eq!(cuatro.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Voz", "Batería", "Bajo", "Otros"]);
        assert_eq!(cuatro[3].1[0][0], 3.0 + 5.0 + 6.0);
        assert_eq!(repartir(todas(), 2).len(), 6);
    }
}
