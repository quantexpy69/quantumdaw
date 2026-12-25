//! Canciones y proyectos en disco: carpetas, recientes (compartidos con la app actual),
//! configuración de la interfaz nueva y la ficha de cada canción para la pantalla de bienvenida.
//!
//! Una canción es una carpeta con su `.qtm` (formato de `crates/project`); un proyecto es una
//! carpeta que agrupa canciones y lleva su ficha `proyecto.json`.
use crate::tipos::Ficha;
use std::path::{Path, PathBuf};

fn casa() -> PathBuf {
    PathBuf::from(
        std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default(),
    )
}

fn var(v: &str) -> Option<PathBuf> {
    std::env::var_os(v)
        .filter(|x| !x.is_empty())
        .map(PathBuf::from)
}

/// Configuración de QUANTUM (la misma carpeta que usa la app actual).
pub fn carpeta_config() -> PathBuf {
    if cfg!(windows) {
        var("APPDATA").unwrap_or_else(casa).join("Quantum DAW")
    } else if cfg!(target_os = "macos") {
        casa().join("Library/Application Support/Quantum DAW")
    } else {
        var("XDG_CONFIG_HOME")
            .unwrap_or_else(|| casa().join(".config"))
            .join("quantum-daw")
    }
}

/// Carpeta de proyectos por defecto: ~/Documentos/Quantum DAW.
pub fn carpeta_proyectos_defecto() -> PathBuf {
    let docs = ["Documentos", "Documents"]
        .iter()
        .map(|d| casa().join(d))
        .find(|d| d.is_dir())
        .unwrap_or_else(casa);
    docs.join("Quantum DAW")
}

/// Ajustes de la interfaz nueva (`interfaz.json`): carpeta de proyectos y audio.
#[derive(serde::Serialize, serde::Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Ajustes {
    pub carpeta_proyectos: Option<PathBuf>,
    /// Dispositivos ("" = por defecto, entrada "-" = ninguna), frecuencia y búfer (0 = automático).
    pub salida: String,
    pub entrada: String,
    pub frecuencia: u32,
    pub bufer: u32,
    /// Motor de audio (Linux): "" automático (PipeWire nativo si está en marcha, si no ALSA),
    /// "alsa" siempre por ALSA.
    pub sistema: String,
    pub ver_marca: Option<bool>,
    /// Carpetas propias donde también se buscan plugins (VST3, VST2, LV2).
    pub carpetas_plugins: Vec<PathBuf>,
    /// Guardado automático cada tantos minutos (0 = apagado; sin ajuste = 5).
    pub autoguardado: Option<u32>,
    /// Procesar las pistas en varios núcleos (sin ajuste = sí).
    pub multinucleo: Option<bool>,
    /// Metrónomo: volumen y acento (dB), sonido, subdivisión, acentuar el primer tiempo, sonar solo
    /// al grabar y compases de cuenta previa al grabar.
    pub clic_nivel: Option<f32>,
    pub clic_acento: Option<f32>,
    pub clic_sonido: Option<u32>,
    pub clic_subdivision: Option<u32>,
    pub clic_acentuar: Option<bool>,
    pub clic_solo_grabando: Option<bool>,
    pub clic_cuenta: Option<u32>,
    /// Metrónomo de batería: tipo (0 clic, 1 batería), estilo (15 = el propio), variación y el
    /// ritmo propio (una cadena por instrumento, con sus pasos por tiempo).
    pub clic_modo: Option<u32>,
    pub clic_estilo: Option<u32>,
    pub clic_variacion: Option<u32>,
    pub clic_propio: Vec<String>,
    pub clic_propio_por_tiempo: Option<u32>,
    /// Dim Solo y cuánto bajan las demás (dB).
    pub dim_solo: Option<bool>,
    pub dim_db: Option<f32>,
    /// Carpetas favoritas del navegador de archivos.
    pub favoritas: Vec<PathBuf>,
    /// Escuchar el archivo al elegirlo en el navegador (sin ajuste = sí).
    pub previa_auto: Option<bool>,
    /// Columnas a la vista en las cabeceras de las pistas (inserts, envíos, entrada y salida).
    pub columnas_pista: u8,
    /// Dónde va la barra de herramientas de edición: "arriba", "arreglo" (vacío) o "izquierda".
    pub lugar_herramientas: String,
    /// Entradas MIDI que no se usan (por su nombre): los demás teclados y controladores se
    /// conectan solos, también al enchufarlos con QUANTUM abierto.
    pub midi_apagados: Vec<String>,
    /// Curva de fuerza de los teclados MIDI (0 normal, 1 más sensible, 2 muy sensible, 3 fija).
    pub midi_curva: u8,
    /// MIDI con bucle: juntar todas las vueltas en una región (si no, una toma por vuelta).
    pub midi_juntar_vueltas: bool,
    /// Salidas MIDI que reciben el reloj de QUANTUM (nombres de puerto).
    pub midi_reloj: Vec<String>,
}

impl Ajustes {
    fn ruta() -> PathBuf {
        carpeta_config().join("interfaz.json")
    }
    pub fn cargar() -> Self {
        std::fs::read_to_string(Self::ruta())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn guardar(&self) {
        let _ = std::fs::create_dir_all(carpeta_config());
        let _ = std::fs::write(
            Self::ruta(),
            serde_json::to_string_pretty(self).unwrap_or_default(),
        );
    }
    pub fn carpeta_proyectos(&self) -> PathBuf {
        self.carpeta_proyectos
            .clone()
            .unwrap_or_else(carpeta_proyectos_defecto)
    }
    pub fn audio(&self) -> engine::AudioConfig {
        engine::AudioConfig {
            output: self.salida.clone(),
            input: self.entrada.clone(),
            rate: self.frecuencia,
            buffer: self.bufer,
            sistema: self.sistema.clone(),
        }
    }
}

/// `config.json` de la app actual, leído como JSON libre para no tocar los campos que no conocemos.
fn config_app() -> serde_json::Value {
    std::fs::read_to_string(carpeta_config().join("config.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}))
}

/// Canciones abiertas hace poco (las que todavía existen), la más nueva primero.
pub fn recientes() -> Vec<PathBuf> {
    config_app()
        .get("recent")
        .and_then(|r| r.as_array())
        .map(|v| {
            v.iter()
                .filter_map(|x| x.as_str())
                .map(PathBuf::from)
                .filter(|d| project::existe(d))
                .collect()
        })
        .unwrap_or_default()
}

/// Pone `dir` primera en los recientes (compartidos con la app actual), como mucho 12.
pub fn agregar_reciente(dir: &Path) {
    // Los modos de captura y de prueba no tocan la lista del usuario.
    if std::env::var_os("QUANTUM_CAPTURA").is_some()
        || std::env::var_os("QUANTUM_GUARDAR_EN").is_some()
    {
        return;
    }
    let mut c = config_app();
    let mut lista: Vec<String> = c
        .get("recent")
        .and_then(|r| r.as_array())
        .map(|v| {
            v.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let nuevo = dir.to_string_lossy().to_string();
    lista.retain(|d| d != &nuevo);
    lista.insert(0, nuevo);
    lista.truncate(12);
    c["recent"] = serde_json::json!(lista);
    let _ = std::fs::create_dir_all(carpeta_config());
    let _ = std::fs::write(
        carpeta_config().join("config.json"),
        serde_json::to_string_pretty(&c).unwrap_or_default(),
    );
}

/// Nombre de quien crea las canciones: el guardado en la app actual o el del sistema.
pub fn autor() -> String {
    let guardado = config_app()
        .get("author")
        .and_then(|a| a.as_str())
        .unwrap_or_default()
        .to_string();
    if !guardado.is_empty() {
        return guardado;
    }
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_default()
}

/// Los datos de una canción (título, artista, álbum…) como JSON para la interfaz.
pub fn datos_json(m: &project::SongMeta) -> serde_json::Value {
    serde_json::json!({
        "titulo": m.title, "artista": m.artist, "album": m.album, "compositor": m.composer,
        "productor": m.producer, "anio": m.year, "genero": m.genre, "copyright": m.copyright,
        "editorial": m.publisher, "isrc": m.isrc, "notas": m.notes,
        "creadoPor": m.created_by, "creado": m.created_at, "guardado": m.saved_at,
    })
}

/// Pone en `m` los datos de `v` (las mismas claves que `datos_json`; las que faltan no cambian).
pub fn poner_datos(m: &mut project::SongMeta, v: &serde_json::Value) {
    let campos: [(&str, &mut String); 12] = [
        ("titulo", &mut m.title),
        ("artista", &mut m.artist),
        ("album", &mut m.album),
        ("compositor", &mut m.composer),
        ("productor", &mut m.producer),
        ("anio", &mut m.year),
        ("genero", &mut m.genre),
        ("copyright", &mut m.copyright),
        ("editorial", &mut m.publisher),
        ("isrc", &mut m.isrc),
        ("notas", &mut m.notes),
        ("creadoPor", &mut m.created_by),
    ];
    for (k, c) in campos {
        if let Some(s) = v.get(k).and_then(|x| x.as_str()) {
            *c = s.trim().to_string();
        }
    }
}

pub fn ahora() -> String {
    chrono::Local::now().format("%d/%m/%Y %H:%M").to_string()
}

/// Ficha de una canción guardada (para recientes y proyectos).
pub fn ficha(dir: &Path) -> Option<Ficha> {
    let p = project::Project::load(dir).ok()?;
    let carpeta = dir
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let titulo = if p.meta.title.is_empty() {
        carpeta
    } else {
        p.meta.title.clone()
    };
    let proyecto = dir
        .parent()
        .filter(|d| d.join(project::Collection::FILE).exists())
        .and_then(|d| {
            project::Collection::load(d).map(|c| {
                if c.name.is_empty() {
                    d.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                } else {
                    c.name
                }
            })
        })
        .unwrap_or_default();
    let frecuencia = if p.sample_rate == 0 {
        "frecuencia del sistema".to_string()
    } else {
        format!("{:.1} kHz", p.sample_rate as f32 / 1000.0)
    };
    Some(Ficha {
        titulo: titulo.into(),
        artista: p.meta.artist.clone().into(),
        proyecto: proyecto.into(),
        creado: if p.meta.created_by.is_empty() {
            p.meta.created_at.clone()
        } else {
            format!("{} · {}", p.meta.created_by, p.meta.created_at)
        }
        .into(),
        guardado: p.meta.saved_at.clone().into(),
        formato: format!("{frecuencia} · {} bits", p.rec_bits).into(),
        tempo: format!("{:.0} BPM · {}/{}", p.bpm, p.signature.0, p.signature.1).into(),
        pistas: p.tracks.len() as i32,
        ruta: dir.to_string_lossy().to_string().into(),
    })
}

/// Proyectos y canciones de la carpeta de proyectos: cada canción con el nombre de su proyecto
/// (vacío para las canciones sueltas), ordenadas por proyecto y por fecha de guardado.
pub fn listar(raiz: &Path) -> Vec<Ficha> {
    let mut fichas = Vec::new();
    let Ok(leido) = std::fs::read_dir(raiz) else {
        return fichas;
    };
    for e in leido.flatten() {
        let d = e.path();
        if !d.is_dir()
            || d.file_name().is_some_and(|n| {
                n.to_string_lossy().starts_with('.') || n.to_string_lossy().contains(".antes-")
            })
        {
            continue;
        }
        if project::existe(&d) {
            fichas.extend(ficha(&d));
        } else if let Ok(sub) = std::fs::read_dir(&d) {
            let nombre = project::Collection::load(&d)
                .map(|c| c.name)
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| {
                    d.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string()
                });
            for s in sub
                .flatten()
                .map(|x| x.path())
                .filter(|x| x.is_dir() && project::existe(x))
            {
                if let Some(mut f) = ficha(&s) {
                    f.proyecto = nombre.clone().into();
                    fichas.push(f);
                }
            }
        }
    }
    fichas.sort_by(|a, b| {
        (
            a.proyecto.is_empty(),
            a.proyecto.to_lowercase(),
            b.guardado.clone(),
        )
            .cmp(&(
                b.proyecto.is_empty(),
                b.proyecto.to_lowercase(),
                a.guardado.clone(),
            ))
    });
    fichas
}

/// Abre una carpeta en el explorador de archivos del sistema.
pub fn mostrar_carpeta(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    if crate::sin_dialogos() {
        return;
    }
    let programa = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(programa).arg(dir).spawn();
}

/// Canciones (carpetas con un proyecto) dentro de `raiz`, hasta `profundidad` niveles; sin las
/// copias de seguridad ni las versiones viejas que dejaba el renombrado («.antes-»).
pub fn buscar_canciones(raiz: &Path, profundidad: usize) -> Vec<PathBuf> {
    let mut halladas = Vec::new();
    let mut pendientes = vec![(raiz.to_path_buf(), 0)];
    while let Some((d, nivel)) = pendientes.pop() {
        let nombre = d
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if nombre.starts_with('.')
            || nombre.contains(".antes-")
            || [
                project::BACKUP_DIR,
                project::AUDIO_DIR,
                project::PROXY_DIR,
                project::RENDER_DIR,
            ]
            .contains(&nombre.as_str())
        {
            continue;
        }
        if project::existe(&d) {
            halladas.push(d);
            continue;
        }
        if nivel < profundidad {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                if e.path().is_dir() {
                    pendientes.push((e.path(), nivel + 1));
                }
            }
        }
    }
    halladas.sort();
    halladas
}

/// Copia una canción a `destino` (sin `Backups` ni `Proxies`, que se rehacen solos). Devuelve los bytes copiados.
pub fn copiar_cancion(origen: &Path, destino: &Path) -> std::io::Result<u64> {
    let mut bytes = 0;
    std::fs::create_dir_all(destino)?;
    for e in std::fs::read_dir(origen)?.flatten() {
        let (p, nombre) = (e.path(), e.file_name());
        if nombre == project::BACKUP_DIR || nombre == project::PROXY_DIR {
            continue;
        }
        let d = destino.join(&nombre);
        if p.is_dir() {
            bytes += copiar_cancion(&p, &d)?;
        } else {
            bytes += std::fs::copy(&p, &d)?;
        }
    }
    Ok(bytes)
}

/// Carpeta libre en `raiz` para una canción importada (si ya existe una con ese nombre, «nombre 2»…).
pub fn destino_libre(raiz: &Path, nombre: &str) -> PathBuf {
    (1..)
        .map(|n| {
            if n == 1 {
                raiz.join(nombre)
            } else {
                raiz.join(format!("{nombre} {n}"))
            }
        })
        .find(|d| !d.exists())
        .unwrap_or_else(|| raiz.join(nombre))
}
