//! Plugins en línea: un catálogo de plugins libres (código abierto) que publican versiones para
//! Linux en GitHub. Con conexión se consulta la última versión de cada uno; al instalar, se descarga,
//! se descomprime y se copian sus bundles a `~/.vst3` (si trae VST3) o a `~/.lv2`. Sin interfaz.
//!
//! Para descargar se usa `curl` del sistema; para descomprimir, `zip` y `sevenz` (ya en el núcleo),
//! `tar` del sistema (.tar.gz, .tar.xz) y `dpkg-deb` (.deb).
use std::path::{Path, PathBuf};
use std::process::Command;

/// Un plugin del catálogo en línea.
#[derive(Debug)]
pub struct Fuente {
    pub nombre: &'static str,
    pub descripcion: &'static str,
    pub instrumento: bool,
    /// Repositorio de GitHub («dueño/nombre»).
    pub repo: &'static str,
    /// Partes (en minúsculas) que tiene que tener el nombre del archivo para Linux de 64 bits.
    pub patron: &'static [&'static str],
    /// Nombres con que aparece una vez instalado (para saber si ya está).
    pub nombres: &'static [&'static str],
    /// Licencia, para mostrarla.
    pub licencia: &'static str,
}

/// Plugins libres con versión para Linux x86_64 (verificado el 22-11-2026).
pub const CATALOGO: &[Fuente] = &[
    Fuente { nombre: "Surge XT", descripcion: "Sintetizador híbrido muy completo: wavetable, FM, filtros analógicos y cientos de presets", instrumento: true, repo: "surge-synthesizer/releases-xt", patron: &["linux", "pluginsonly", ".tar.gz"], nombres: &["Surge XT"], licencia: "GPL-3.0" },
    Fuente { nombre: "Odin 2", descripcion: "Sintetizador de 24 voces con tres osciladores, filtros clásicos y secuenciador", instrumento: true, repo: "TheWaveWarden/odin2", patron: &["linux", ".zip"], nombres: &["Odin2", "Odin 2"], licencia: "GPL-3.0" },
    Fuente { nombre: "Dragonfly Reverb", descripcion: "Reverbs de sala, placa, habitación y primeras reflexiones", instrumento: false, repo: "michaelwillis/dragonfly-reverb", patron: &["linux", "x86_64", ".tar.xz"], nombres: &["Dragonfly"], licencia: "GPL-3.0" },
    Fuente { nombre: "DPF Plugins", descripcion: "Colección: ecualizadores de 3 bandas, MVerb, Kars (cuerda pulsada), Nekobi (bajo ácido) y más", instrumento: false, repo: "DISTRHO/DPF-Plugins", patron: &["linux", "x86_64", ".tar.xz"], nombres: &["MVerb", "Nekobi", "3 Band EQ"], licencia: "varias libres (ISC, GPL)" },
    Fuente { nombre: "Wolf Shaper", descripcion: "Distorsión y saturación dibujando la curva de transferencia", instrumento: false, repo: "wolf-plugins/wolf-shaper", patron: &["linux", "x64", ".zip"], nombres: &["Wolf Shaper"], licencia: "GPL-3.0" },
    Fuente { nombre: "CHOW Tape Model", descripcion: "Emulación de grabadora de cinta analógica: saturación, wow y flutter", instrumento: false, repo: "jatinchowdhury18/AnalogTapeModel", patron: &["linux", "x64", ".deb"], nombres: &["CHOWTapeModel", "ChowTape"], licencia: "GPL-3.0" },
    Fuente { nombre: "ChowMatrix", descripcion: "Delay en árbol: ecos que se ramifican con modulación", instrumento: false, repo: "Chowdhury-DSP/ChowMatrix", patron: &["linux", "x64", ".deb"], nombres: &["ChowMatrix"], licencia: "BSD-3" },
    Fuente { nombre: "Gate-12", descripcion: "Compuerta de volumen dibujada, con patrones sincronizados al tempo", instrumento: false, repo: "tiagolr/gate12", patron: &["linux", ".zip"], nombres: &["GATE-12", "gate12"], licencia: "GPL-3.0" },
    Fuente { nombre: "Filtr", descripcion: "Filtro con envolvente dibujada y sincronizada al tempo", instrumento: false, repo: "tiagolr/filtr", patron: &["linux", ".zip"], nombres: &["FILT-R", "filtr"], licencia: "GPL-3.0" },
    Fuente { nombre: "Time-12", descripcion: "Retardo y cambio de tiempo dibujados: tape stop, stutter y glitch", instrumento: false, repo: "tiagolr/time12", patron: &["linux", ".zip"], nombres: &["TIME-12", "time12"], licencia: "GPL-3.0" },
    Fuente { nombre: "LSP Plugins", descripcion: "Más de 200 efectos de estudio: ecualizadores, compresores, limitadores, analizadores, reverbs", instrumento: false, repo: "lsp-plugins/lsp-plugins", patron: &["linux", "x86_64", ".7z"], nombres: &["LSP "], licencia: "LGPL-3.0" },
];

/// La versión publicada que se puede descargar.
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    pub etiqueta: String,
    pub url: String,
    pub archivo: String,
    pub tamano: u64,
}

/// ¿Hay conexión con GitHub? (una consulta corta; sin conexión no se busca nada más).
pub fn hay_conexion() -> bool {
    Command::new("curl")
        .args(["-s", "-m", "6", "-o", "/dev/null", "-w", "%{http_code}", "https://api.github.com/rate_limit"])
        .output()
        .ok()
        .is_some_and(|o| String::from_utf8_lossy(&o.stdout).trim() == "200")
}

/// De los archivos de una versión (nombre, url, tamaño), el que cumple el patrón.
pub fn elegir(archivos: &[(String, String, u64)], patron: &[&str]) -> Option<(String, String, u64)> {
    archivos.iter().find(|(n, _, _)| {
        let n = n.to_lowercase();
        patron.iter().all(|p| n.contains(p))
    }).cloned()
}

/// La última versión de un plugin (consulta GitHub).
pub fn ultima(f: &Fuente) -> Result<Version, String> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", f.repo);
    let o = Command::new("curl").args(["-s", "-L", "-m", "15", "-H", "Accept: application/vnd.github+json", &url]).output().map_err(|e| format!("no se pudo usar curl: {e}"))?;
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).map_err(|_| "respuesta inválida de GitHub".to_string())?;
    let etiqueta = v["tag_name"].as_str().ok_or_else(|| v["message"].as_str().unwrap_or("sin versiones publicadas").to_string())?.to_string();
    let archivos: Vec<(String, String, u64)> = v["assets"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| Some((x["name"].as_str()?.to_string(), x["browser_download_url"].as_str()?.to_string(), x["size"].as_u64().unwrap_or(0)))).collect())
        .unwrap_or_default();
    let (archivo, url, tamano) = elegir(&archivos, f.patron).ok_or("no hay versión para Linux de 64 bits")?;
    Ok(Version { etiqueta, url, archivo, tamano })
}

/// ¿Ya está instalado? (por los nombres de los plugins encontrados).
pub fn instalado(f: &Fuente, nombres_instalados: &[String]) -> bool {
    nombres_instalados.iter().any(|n| f.nombres.iter().any(|b| n.to_lowercase().contains(&b.to_lowercase())))
}

/// Bundles de plugins dentro de una carpeta: (VST3, LV2). No se entra en los bundles.
pub fn bundles(dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut vst3, mut lv2) = (vec![], vec![]);
    let mut pendientes = vec![dir.to_path_buf()];
    while let Some(d) = pendientes.pop() {
        let Ok(leer) = std::fs::read_dir(&d) else { continue };
        for e in leer.flatten() {
            let p = e.path();
            if !p.is_dir() {
                continue;
            }
            let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            if n.ends_with(".vst3") {
                vst3.push(p);
            } else if n.ends_with(".lv2") {
                lv2.push(p);
            } else {
                pendientes.push(p);
            }
        }
    }
    vst3.sort();
    lv2.sort();
    (vst3, lv2)
}

fn copiar(desde: &Path, hacia: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(hacia)?;
    for e in std::fs::read_dir(desde)?.flatten() {
        let (a, b) = (e.path(), hacia.join(e.file_name()));
        if a.is_dir() {
            copiar(&a, &b)?;
        } else {
            std::fs::copy(&a, &b)?;
        }
    }
    Ok(())
}

fn ejecutar(c: &mut Command, que: &str) -> Result<(), String> {
    let o = c.output().map_err(|e| format!("no se pudo {que}: {e}"))?;
    if o.status.success() { Ok(()) } else { Err(format!("no se pudo {que}: {}", String::from_utf8_lossy(&o.stderr).trim())) }
}

/// Descomprime el archivo en `dir` según su tipo.
fn descomprimir(archivo: &Path, dir: &Path) -> Result<(), String> {
    let n = archivo.to_string_lossy().to_lowercase();
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if n.ends_with(".zip") {
        let f = std::fs::File::open(archivo).map_err(|e| e.to_string())?;
        zip::ZipArchive::new(f).and_then(|mut z| z.extract(dir)).map_err(|e| format!("no se pudo abrir el zip: {e}"))
    } else if n.ends_with(".7z") {
        sevenz_rust2::decompress_file(archivo, dir).map_err(|e| format!("no se pudo abrir el 7z: {e}"))
    } else if n.ends_with(".deb") {
        ejecutar(Command::new("dpkg-deb").arg("-x").arg(archivo).arg(dir), "abrir el .deb (falta dpkg-deb)")
    } else if n.contains(".tar") {
        ejecutar(Command::new("tar").arg("-xf").arg(archivo).arg("-C").arg(dir), "descomprimir")
    } else {
        Err("formato de archivo desconocido".into())
    }
}

/// Descarga e instala una versión: los VST3 a `~/.vst3`; si no trae VST3, los LV2 a `~/.lv2`.
/// `paso` recibe en qué va. Devuelve los bundles instalados.
pub fn instalar(v: &Version, paso: impl Fn(&str)) -> Result<Vec<PathBuf>, String> {
    let casa = std::env::var_os("HOME").map(PathBuf::from).ok_or("no se encontró la carpeta personal")?;
    let tmp = std::env::temp_dir().join(format!("quantum-plugin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let archivo = tmp.join(&v.archivo);
    paso(&format!("Descargando {} ({} MB)…", v.archivo, v.tamano / 1_048_576));
    ejecutar(Command::new("curl").args(["-s", "-L", "--fail", "-m", "900", "-o"]).arg(&archivo).arg(&v.url), "descargar")?;
    paso("Descomprimiendo…");
    let dentro = tmp.join("contenido");
    descomprimir(&archivo, &dentro)?;
    let (vst3, lv2) = bundles(&dentro);
    let (lista, destino) = if !vst3.is_empty() { (vst3, casa.join(".vst3")) } else { (lv2, casa.join(".lv2")) };
    if lista.is_empty() {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err("el archivo no trae plugins VST3 ni LV2".into());
    }
    paso("Instalando…");
    let mut hechos = vec![];
    for b in lista {
        let final_ = destino.join(b.file_name().unwrap_or_default());
        let _ = std::fs::remove_dir_all(&final_);
        copiar(&b, &final_).map_err(|e| format!("no se pudo copiar a {}: {e}", destino.display()))?;
        hechos.push(final_);
    }
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(hechos)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn elige_el_archivo_de_linux() {
        let a = |n: &str| (n.to_string(), format!("https://x/{n}"), 1);
        let archivos = vec![a("surge-xt-linux-x64-1.3.4.deb"), a("surge-xt-linux-1.3.4-pluginsonly.tar.gz"), a("surge-xt-macOS-1.3.4.dmg")];
        assert_eq!(elegir(&archivos, CATALOGO[0].patron).map(|x| x.0), Some("surge-xt-linux-1.3.4-pluginsonly.tar.gz".into()));
        let dragon = vec![a("dragonfly-reverb-3.2.10-linux-arm64.tar.xz"), a("dragonfly-reverb-3.2.10-linux-x86_64.tar.xz")];
        assert_eq!(elegir(&dragon, &["linux", "x86_64", ".tar.xz"]).map(|x| x.0), Some("dragonfly-reverb-3.2.10-linux-x86_64.tar.xz".into()));
        assert_eq!(elegir(&dragon, &["windows"]), None);
    }

    #[test]
    fn encuentra_bundles_sin_entrar_en_ellos() {
        let d = std::env::temp_dir().join(format!("quantum-bundles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for p in ["x/A.vst3/Contents/x86_64-linux", "x/A.lv2", "y/z/B.LV2", "y/Otro.vst3/Contents/C.vst3"] {
            std::fs::create_dir_all(d.join(p)).unwrap();
        }
        let (vst3, lv2) = bundles(&d);
        assert_eq!(vst3.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect::<Vec<_>>(), vec!["A.vst3", "Otro.vst3"]);
        assert_eq!(lv2.len(), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn sabe_si_esta_instalado() {
        let ya = vec!["LSP Compresor Mono".to_string(), "Calf Reverb".to_string()];
        assert!(instalado(&CATALOGO[10], &ya));
        assert!(!instalado(&CATALOGO[0], &ya));
    }
}
