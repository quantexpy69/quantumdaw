//! Presets de pista: toda la configuración de una pista (tipo, color, ícono, alto, volumen y
//! panorama, efectos con sus ajustes, efectos MIDI, instrumento, entrada, ganancia, fase, retardo,
//! transposición y modo de automatización) guardada en un archivo `.qtp` para crear pistas nuevas
//! iguales o aplicarla a una que ya existe. No guarda regiones, tomas, automatización ni el ruteo
//! (grupos, carpetas, VCA, salida y envíos dependen de cada canción).
use crate::cancion::{Carga, estado_de, nombre_archivo, pista_de};
use crate::pista::Pista;
use project::TrackState;
use std::{collections::HashMap, path::{Path, PathBuf}};

/// Extensión de los archivos de preset de pista.
pub const EXTENSION: &str = "qtp";

/// Carpeta donde se guardan (~/Documentos/Quantum DAW/Presets de pista).
pub fn carpeta() -> PathBuf {
    crate::proyecto::carpeta_proyectos_defecto().join("Presets de pista")
}

/// Lo que guarda un preset de la pista `t`: su estado sin regiones, automatización ni ruteo.
pub fn estado_preset(t: &Pista, sr: u32) -> TrackState {
    let mut ts = estado_de(t, sr);
    ts.clips.clear();
    ts.takes.clear();
    ts.show_takes = false;
    ts.comp.clear();
    ts.playlist.clear();
    ts.playlists.clear();
    ts.vol_auto.clear();
    ts.pan_auto.clear();
    ts.fx_auto.clear();
    ts.group = None;
    ts.carpeta = None;
    ts.vca = None;
    ts.salida = None;
    ts.no_master = false;
    ts.sends.clear();
    ts.sends_modo.clear();
    ts.bus_carpeta = None;
    ts.fijada = false;
    ts.mute = false;
    ts.solo = false;
    ts.desactivada = false;
    ts
}

/// Guarda el preset de la pista `t` con el nombre `nombre` en `dir` y devuelve la ruta.
pub fn guardar_en(dir: &Path, nombre: &str, t: &Pista, sr: u32) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let ruta = dir.join(format!("{}.{EXTENSION}", nombre_archivo(nombre)));
    std::fs::write(&ruta, serde_json::to_string_pretty(&estado_preset(t, sr))?)?;
    Ok(ruta)
}

/// Guarda el preset en la carpeta de presets.
pub fn guardar(nombre: &str, t: &Pista, sr: u32) -> anyhow::Result<PathBuf> {
    guardar_en(&carpeta(), nombre, t, sr)
}

/// Los presets de `dir` (nombre y ruta), por orden alfabético.
pub fn lista_en(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut v: Vec<(String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == EXTENSION))
        .filter_map(|p| Some((p.file_stem()?.to_string_lossy().to_string(), p)))
        .collect();
    v.sort_by_key(|(n, _)| n.to_lowercase());
    v
}

/// Los presets guardados.
pub fn lista() -> Vec<(String, PathBuf)> {
    lista_en(&carpeta())
}

/// Arma una pista nueva con el preset de `ruta` (a la frecuencia `sr`). Devuelve la pista y los
/// avisos (por ejemplo, un plugin o instrumento que no se pudo cargar).
pub fn pista_desde(ruta: &Path, i: usize, sr: u32) -> anyhow::Result<(Pista, Vec<String>)> {
    let ts: TrackState = serde_json::from_str(&std::fs::read_to_string(ruta)?)?;
    let (mut cargados, mut archivos, mut avisos, mut librerias) = (HashMap::new(), HashMap::new(), Vec::new(), Vec::new());
    let dir = ruta.parent().unwrap_or(Path::new("."));
    let mut p = pista_de(i, &ts, dir, sr, &mut cargados, &mut archivos, &mut avisos, &mut librerias);
    for (_, nombre, carga) in librerias {
        match carga {
            Carga::Sfz(r) => match engine::Sampler::load(&r, sr) {
                Ok(s) => p.sampler = Some(std::sync::Arc::new(s)),
                Err(e) => avisos.push(format!("«{nombre}»: no se pudo cargar el instrumento ({e})")),
            },
            Carga::Clasico(_) => avisos.push(format!("«{nombre}»: su instrumento clásico no está instalado (suena el sintetizador)")),
        }
    }
    Ok((p, avisos))
}

/// Aplica el preset `nuevo` a la pista `vieja`: toma sus ajustes, efectos e instrumento y conserva
/// de la vieja el nombre, las regiones, tomas, playlists, automatización y ruteo.
pub fn aplicar(vieja: &Pista, mut nuevo: Pista) -> Pista {
    nuevo.nombre = vieja.nombre.clone();
    nuevo.clips = vieja.clips.clone();
    nuevo.tomas = vieja.tomas.clone();
    nuevo.tomas_visibles = vieja.tomas_visibles;
    nuevo.playlist = vieja.playlist.clone();
    nuevo.playlists = vieja.playlists.clone();
    nuevo.vol_auto = vieja.vol_auto.clone();
    nuevo.pan_auto = vieja.pan_auto.clone();
    nuevo.grupo = vieja.grupo;
    nuevo.carpeta = vieja.carpeta;
    nuevo.vca = vieja.vca;
    nuevo.salida = vieja.salida;
    nuevo.envios = vieja.envios.clone();
    nuevo.envios_modo = vieja.envios_modo.clone();
    nuevo.bus_de = vieja.bus_de;
    nuevo.fijada = vieja.fijada;
    // Las regiones guardadas con la canción siguen viniendo de la pista vieja.
    if let (Some(o), Some(v)) = (nuevo.original.as_mut(), vieja.original.as_ref()) {
        o.clips = v.clips.clone();
        o.takes = v.takes.clone();
        o.playlists = v.playlists.clone();
        o.name = v.name.clone();
    }
    nuevo
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pista::TipoPista;
    use std::sync::atomic::Ordering::Relaxed;

    #[test]
    fn preset_de_pista_guarda_y_vuelve() {
        let dir = std::env::temp_dir().join(format!("quantum-presets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut t = Pista::nueva("Voz".into(), 0x3366cc, TipoPista::Audio, vec![]);
        t.params.gain.set(0.5);
        t.params.pan.set(-0.25);
        t.params.invert.store(true, Relaxed);
        t.params.cuantizar.store(16, Relaxed);
        t.params.duracion.set(50.0);
        t.alto = 140.0;
        t.envios = vec![(3, 0.7)];
        t.grupo = Some(1);
        t.fx.push(std::sync::Arc::new(engine::Fx::new(engine::FxKind::Compressor, 48_000)));
        let ruta = guardar_en(&dir, "Voz principal", &t, 48_000).unwrap();
        assert_eq!(lista_en(&dir).len(), 1);
        let (p, _) = pista_desde(&ruta, 0, 48_000).unwrap();
        assert_eq!(p.nombre, "Voz");
        assert_eq!(p.color, 0x3366cc);
        assert!((p.params.gain.get() - 0.5).abs() < 1e-6);
        assert!((p.params.pan.get() + 0.25).abs() < 1e-6);
        assert!(p.params.invert.load(Relaxed));
        assert_eq!(p.params.cuantizar.load(Relaxed), 16);
        assert_eq!(p.params.duracion.get(), 50.0);
        assert_eq!(p.params.cuantizar_fuerza.get(), 100.0);
        assert_eq!(p.alto, 140.0);
        assert_eq!(p.fx.len(), 1);
        // El ruteo no viaja con el preset.
        assert!(p.envios.is_empty());
        assert_eq!(p.grupo, None);
        // Aplicado a otra pista: conserva el nombre y el ruteo de esa pista.
        let mut otra = Pista::nueva("Coro".into(), 0, TipoPista::Audio, vec![]);
        otra.envios = vec![(2, 1.0)];
        let a = aplicar(&otra, p);
        assert_eq!(a.nombre, "Coro");
        assert_eq!(a.envios, vec![(2, 1.0)]);
        assert_eq!(a.fx.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
