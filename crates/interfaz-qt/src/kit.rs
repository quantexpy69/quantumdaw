//! El kit de sonidos de un patrón. De entrada suena la caja de ritmos sintetizada de QUANTUM (el
//! sintetizador en modo batería, sin muestras). Cuando se elige un sonido propio para un carril, la
//! pista pasa a un kit SFZ propio guardado con la canción (`<canción>/kits/<id>/kit.sfz`), con una
//! muestra por carril. Los carriles sin sonido propio llevan el de QUANTUM, renderizado a un WAV
//! para ese kit. El nombre de cada carril queda como comentario antes de su región, y el sampler lo
//! lee como nombre de tecla.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// El sonido de QUANTUM de la nota `nota` como estéreo (la caja de ritmos tocada fuera de tiempo real).
fn render_quantum(nota: u8, sr: u32) -> Vec<f32> {
    let s = engine::Synth::default();
    s.kit.store(true, std::sync::atomic::Ordering::Relaxed);
    let n = (sr as f32 * 1.6) as usize;
    let mut out = vec![[0f32; 2]; n];
    s.render(&mut out, &[(0, [0x90, nota, 112])], sr as f32, true, 0, true);
    // Sin el silencio del final (con un poco de cola).
    let fin = out.iter().rposition(|f| f[0].abs() > 1e-4).map_or(n, |i| (i + sr as usize / 50).min(n));
    out[..fin].iter().flat_map(|f| [f[0], f[1]]).collect()
}

/// La carpeta de un kit nuevo para la canción (o, sin canción guardada, en la configuración).
fn carpeta_nueva(dir: Option<&Path>) -> PathBuf {
    let base = dir.map(|d| d.join("kits")).unwrap_or_else(|| nucleo::proyecto::carpeta_config().join("kits"));
    let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    base.join(format!("patron-{id}"))
}

/// El kit SFZ de la pista, si tiene uno propio.
pub fn sfz_de(p: &nucleo::pista::Pista) -> Option<PathBuf> {
    let i = p.original.as_ref()?.instrument.strip_prefix("sfz:")?;
    let r = PathBuf::from(i);
    r.is_file().then_some(r)
}

/// Lo que hay en un kit: por nota, (nombre, archivo).
fn leer(sfz: &Path) -> HashMap<u8, (String, PathBuf)> {
    let dir = sfz.parent().unwrap_or(Path::new("."));
    let mut v = HashMap::new();
    let mut nombre = String::new();
    for l in std::fs::read_to_string(sfz).unwrap_or_default().lines() {
        let l = l.trim();
        if let Some(c) = l.strip_prefix("//") {
            nombre = c.trim().to_string();
        } else if let Some(r) = l.strip_prefix("<region>") {
            let key = r.split_whitespace().find_map(|t| t.strip_prefix("key=")).and_then(|k| k.parse::<u8>().ok());
            let sample = r.split_once("sample=").map(|(_, s)| s.trim().to_string());
            if let (Some(k), Some(s)) = (key, sample) {
                v.insert(k, (std::mem::take(&mut nombre), dir.join(s)));
            }
        }
    }
    v
}

/// Pone en la pista `k` el sonido `ruta` para la nota `nota` (o, con `None`, vuelve al de QUANTUM),
/// reescribe su kit y lo carga. `carriles` son las notas y nombres del patrón.
pub fn poner_sonido(e: &crate::estado::Estado, k: usize, nota: u8, ruta: Option<&Path>, carriles: &[(u8, String)]) -> Result<String, String> {
    let sr = e.sr();
    let actual = e.pistas.borrow().get(k).and_then(sfz_de);
    let (carpeta, mut mapa) = match &actual {
        Some(s) => (s.parent().map(Path::to_path_buf).unwrap_or_default(), leer(s)),
        None => (carpeta_nueva(e.dir.borrow().as_deref()), HashMap::new()),
    };
    std::fs::create_dir_all(&carpeta).map_err(|x| x.to_string())?;
    // Cada carril sin muestra todavía: el sonido de QUANTUM.
    for (n, nombre) in carriles {
        if !mapa.contains_key(n) || (*n == nota && ruta.is_none()) {
            let archivo = carpeta.join(format!("quantum-{n}.wav"));
            if !archivo.is_file() {
                project::write_wav(&archivo, sr, 2, 24, &render_quantum(*n, sr)).map_err(|x| x.to_string())?;
            }
            mapa.insert(*n, (nombre.clone(), archivo));
        }
    }
    let aviso;
    if let Some(r) = ruta {
        let ext = r.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_else(|| "wav".into());
        let destino = carpeta.join(format!("propio-{nota}-{}.{ext}", mapa.len()));
        std::fs::copy(r, &destino).map_err(|x| format!("no se pudo copiar el sonido: {x}"))?;
        let nombre = r.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        aviso = format!("«{nombre}» en el carril");
        mapa.insert(nota, (nombre, destino));
    } else {
        aviso = "Vuelve el sonido de QUANTUM".into();
    }
    // El kit: cada región con su nombre en un comentario.
    let mut t = String::from("// Kit de patrón de QUANTUM\n<global> loop_mode=one_shot ampeg_release=0.05\n");
    let mut notas: Vec<_> = mapa.keys().copied().collect();
    notas.sort_unstable();
    for n in notas {
        let (nombre, archivo) = &mapa[&n];
        let rel = archivo.strip_prefix(&carpeta).map(Path::to_path_buf).unwrap_or_else(|_| archivo.clone());
        t.push_str(&format!("// {nombre}\n<region> key={n} sample={}\n", rel.display()));
    }
    let sfz = carpeta.join("kit.sfz");
    std::fs::write(&sfz, t).map_err(|x| x.to_string())?;
    let sampler = engine::Sampler::load(&sfz, sr).map_err(|x| x.to_string())?;
    e.paso(false);
    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
        p.sampler = Some(Arc::new(sampler));
        p.plugin = None;
        p.libreria = None;
        let o = p.original.get_or_insert_with(|| {
            let mut t = project::TrackState::default();
            t.kind = project::TrackKind::Midi;
            t
        });
        o.instrument = format!("sfz:{}", sfz.display());
    }
    e.cambio();
    e.reconstruir();
    Ok(aviso)
}

/// Si en el kit propio de la pista todos los carriles vuelven a QUANTUM, la pista vuelve a la caja
/// de ritmos sintetizada.
pub fn volver_a_quantum(e: &crate::estado::Estado, k: usize) {
    e.paso(false);
    if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
        p.sampler = None;
        p.plugin = None;
        p.libreria = None;
        let s = p.synth.get_or_insert_with(|| Arc::new(engine::Synth::default()));
        s.kit.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(o) = p.original.as_mut() {
            o.instrument = "synth:kit".into();
        }
    }
    e.cambio();
    e.reconstruir();
}
