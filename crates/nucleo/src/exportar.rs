//! Exportar la canción: la mezcla en un archivo, o cada pista en el suyo, en WAV, FLAC, MP3 u OGG.
//! Corre en otro hilo (ver `lanzar`), con avance y cancelar. Nunca pisa un archivo que ya existe.
use engine::{Engine, Params};
use project::Format;
use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
};

/// Lo que se espera a que se apaguen reverbs y ecos al final de la canción (segundos, como mucho).
const COLA: u64 = 10;
/// Bajo este nivel (−90 dB) el final se da por apagado.
const SILENCIO: f32 = 3.2e-5;

pub struct Pedido {
    /// Nombre del archivo (o de la carpeta de las pistas), sin extensión.
    pub nombre: String,
    pub carpeta: PathBuf,
    pub formato: Format,
    /// Desde y hasta, en frames.
    pub desde: u64,
    pub hasta: u64,
    /// Seguir después de `hasta` hasta que se apague (toda la canción); si no, corta justo ahí.
    pub cola: bool,
    /// Vacío: la mezcla. Si no, estas pistas, una por archivo.
    pub pistas: Vec<(String, Arc<Params>)>,
    /// Con los efectos y el volumen del Master (la mezcla siempre los lleva).
    pub con_master: bool,
}

pub struct Hecho {
    /// El archivo de la mezcla o la carpeta de las pistas.
    pub ruta: PathBuf,
    pub archivos: usize,
    pub segundos: f64,
    /// Pico más alto (1.0 = 0 dBFS).
    pub pico: f32,
    /// Sonoridad integrada de la mezcla (LUFS); `None` en pistas separadas o si no hay sonido.
    pub lufs: Option<f32>,
}

pub enum Aviso {
    /// Qué está haciendo; el avance fino va en `Engine::progreso`: pasada `.0` de `.1`.
    Paso(usize, usize, String),
    Listo(Hecho),
    Cancelada,
    Error(String),
}

/// `carpeta/nombre.ext`, o «nombre 2», «nombre 3»… si ya existe.
fn libre(carpeta: &Path, nombre: &str, ext: &str) -> PathBuf {
    let ruta = |n: &str| if ext.is_empty() { carpeta.join(n) } else { carpeta.join(format!("{n}.{ext}")) };
    let mut r = ruta(nombre);
    let mut i = 2;
    while r.exists() {
        r = ruta(&format!("{nombre} {i}"));
        i += 1;
    }
    r
}

/// Un nombre que sirve en cualquier sistema: sin separadores ni signos reservados.
fn limpio(nombre: &str, si_vacio: &str) -> String {
    let n: String = nombre.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '_' } else { c }).take(120).collect();
    let n = n.trim().trim_matches('.').trim();
    if n.is_empty() { si_vacio.to_string() } else { n.to_string() }
}

/// Escribe con otro nombre y recién al terminar lo renombra: si algo falla no queda uno a medias.
fn escribir(ruta: &Path, f: Format, sr: u32, muestras: &[f32]) -> Result<(), String> {
    let parcial = ruta.with_extension(format!("{}.parcial", f.ext()));
    let r = project::export(&parcial, f, sr, muestras).map_err(|e| format!("{e:#}")).and_then(|_| std::fs::rename(&parcial, ruta).map_err(|e| e.to_string()));
    if r.is_err() {
        let _ = std::fs::remove_file(&parcial);
    }
    r.map_err(|e| format!("No se pudo escribir {}: {e}", ruta.display()))
}

fn sonoridad(sr: u32, muestras: &[f32]) -> Option<f32> {
    let m = engine::loudness::Medidor::new(sr);
    let mut b = Vec::with_capacity(1024);
    for t in muestras.chunks(2048) {
        b.clear();
        b.extend(t.chunks_exact(2).map(|s| [s[0], s[1]]));
        m.medir(&b);
    }
    Some(m.resumen().0).filter(|&l| l > -70.0)
}

/// Exporta y espera a que termine (`None`: se canceló).
pub fn exportar(m: &Engine, p: &Pedido, avisar: &dyn Fn(Aviso)) -> Result<Option<Hecho>, String> {
    let sr = m.sample_rate;
    if p.hasta <= p.desde {
        return Err("No hay nada que exportar en ese rango".into());
    }
    if p.formato == Format::Mp3 && sr > 48_000 {
        return Err(format!("El MP3 llega hasta 48 kHz y la canción está a {:.1} kHz: elige WAV, FLAC u OGG", sr as f32 / 1000.0));
    }
    std::fs::create_dir_all(&p.carpeta).map_err(|e| format!("No se pudo usar la carpeta {}: {e}", p.carpeta.display()))?;
    let nombre = limpio(&p.nombre, "Mezcla");
    let hasta = p.hasta + if p.cola { COLA * sr as u64 } else { 0 };
    let largo = (p.hasta - p.desde) as usize * 2;
    let pico = |v: &[f32]| v.iter().fold(0f32, |x, s| x.max(s.abs()));
    // El final hasta donde se oye, con un poco de aire.
    let final_de = |v: &[f32]| v.iter().rposition(|s| s.abs() > SILENCIO).map_or(largo, |i| ((i / 2 + 1 + sr as usize / 20) * 2).max(largo)).min(v.len());
    let cancelado = || m.cancelar.load(Relaxed);

    if p.pistas.is_empty() {
        avisar(Aviso::Paso(0, 1, "Mezclando la canción…".into()));
        let mut v = m.exportar(p.desde, hasta, None, true);
        if cancelado() {
            return Ok(None);
        }
        v.truncate(final_de(&v));
        avisar(Aviso::Paso(1, 1, format!("Escribiendo el {}…", p.formato.label())));
        let ruta = libre(&p.carpeta, &nombre, p.formato.ext());
        escribir(&ruta, p.formato, sr, &v)?;
        return Ok(Some(Hecho { ruta, archivos: 1, segundos: v.len() as f64 / 2.0 / sr as f64, pico: pico(&v), lufs: sonoridad(sr, &v) }));
    }

    let ruta = libre(&p.carpeta, &format!("{nombre} - pistas"), "");
    std::fs::create_dir_all(&ruta).map_err(|e| format!("No se pudo crear {}: {e}", ruta.display()))?;
    let n = p.pistas.len();
    let mut h = Hecho { ruta: ruta.clone(), archivos: 0, segundos: 0.0, pico: 0.0, lufs: None };
    for (i, (pista, params)) in p.pistas.iter().enumerate() {
        avisar(Aviso::Paso(i, n, format!("Pista {} de {n}: {pista}", i + 1)));
        let mut v = m.exportar(p.desde, hasta, Some(params), p.con_master);
        if cancelado() {
            // Lo que alcanzó a salir se queda; si no salió nada, no deja la carpeta vacía.
            let _ = std::fs::remove_dir(&ruta);
            return Ok(None);
        }
        v.truncate(final_de(&v));
        escribir(&libre(&ruta, &format!("{:02} {}", i + 1, limpio(pista, "Pista")), p.formato.ext()), p.formato, sr, &v)?;
        h.archivos += 1;
        h.pico = h.pico.max(pico(&v));
        h.segundos = h.segundos.max(v.len() as f64 / 2.0 / sr as f64);
    }
    Ok(Some(h))
}

/// Exporta en otro hilo; el resultado llega por el canal. Se corta con `Engine::cancelar`.
pub fn lanzar(m: Arc<Engine>, p: Pedido) -> mpsc::Receiver<Aviso> {
    let (tx, rx) = mpsc::channel();
    m.playing.store(false, Relaxed);
    m.cancelar.store(false, Relaxed);
    m.progreso.store(0, Relaxed);
    std::thread::spawn(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            exportar(&m, &p, &|a| {
                let _ = tx.send(a);
            })
        }));
        // Pase lo que pase, el motor vuelve a sonar.
        m.terminar_exportacion();
        let _ = tx.send(match r {
            Ok(Ok(Some(h))) => Aviso::Listo(h),
            Ok(Ok(None)) => Aviso::Cancelada,
            Ok(Err(e)) => Aviso::Error(e),
            Err(_) => Aviso::Error("La exportación falló por un error interno".into()),
        });
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pista::{Pista, TipoPista, nodo};

    fn motor() -> (Arc<Engine>, Vec<Pista>) {
        let tono = |hz: f32| engine::AudioBuf::new("p".into(), (0..48_000).map(|i| [(i as f32 * hz * std::f32::consts::TAU / 48_000.0).sin() * 0.3; 2]).collect());
        let pista = |n: &str, hz: f32| Pista::nueva(n.into(), 0, TipoPista::Audio, vec![engine::Clip::new(engine::Source::Audio(tono(hz)), 0, 48_000)]);
        let pistas = vec![pista("Voz / coro", 440.0), pista("Bajo", 110.0)];
        let m = Engine::sin_dispositivo(48_000, 1);
        m.graph.store(Arc::new(pistas.iter().map(|p| nodo(p, 0, None)).collect()));
        (m, pistas)
    }

    fn pedido(carpeta: &Path, formato: Format, pistas: Vec<(String, Arc<Params>)>) -> Pedido {
        Pedido { nombre: "Mi: canción".into(), carpeta: carpeta.into(), formato, desde: 0, hasta: 48_000, cola: true, pistas, con_master: false }
    }

    #[test]
    fn exporta_la_mezcla_y_las_pistas_sin_pisar_nada() {
        let d = std::env::temp_dir().join(format!("quantum-exportar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (m, pistas) = motor();
        for f in Format::ALL {
            let h = exportar(&m, &pedido(&d, f, vec![]), &|_| ()).unwrap().unwrap();
            assert!(h.ruta.exists() && h.pico > 0.3 && h.lufs.is_some(), "{f:?}");
            assert!((1.0..1.2).contains(&h.segundos), "{f:?}: {}", h.segundos);
        }
        assert!(d.join("Mi_ canción.wav").exists() && d.join("Mi_ canción 2.wav").exists());
        let todas: Vec<_> = pistas.iter().map(|p| (p.nombre.clone(), p.params.clone())).collect();
        let h = exportar(&m, &pedido(&d, Format::Wav24, todas), &|_| ()).unwrap().unwrap();
        assert_eq!(h.archivos, 2);
        assert!(h.ruta.join("01 Voz _ coro.wav").exists() && h.ruta.join("02 Bajo.wav").exists());
        // Un tramo sin cola mide justo lo pedido; vacío, avisa.
        let tramo = |a, b| Pedido { desde: a, hasta: b, cola: false, ..pedido(&d, Format::Wav16, vec![]) };
        assert_eq!(exportar(&m, &tramo(1000, 25_000), &|_| ()).unwrap().unwrap().segundos, 0.5);
        assert!(exportar(&m, &tramo(10, 10), &|_| ()).is_err());
        assert!(!std::fs::read_dir(&d).unwrap().flatten().any(|f| f.path().to_string_lossy().contains("parcial")));
        // Cancelada: no deja archivos nuevos y el motor sigue andando.
        let antes = std::fs::read_dir(&d).unwrap().count();
        m.cancelar.store(true, Relaxed);
        assert!(exportar(&m, &pedido(&d, Format::Wav16, vec![]), &|_| ()).unwrap().is_none());
        m.terminar_exportacion();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), antes);
        let _ = std::fs::remove_dir_all(&d);
    }
}
