//! Plugins de terceros: VST3, VST2 y LV2 (efectos e instrumentos).
//!
//! Al arrancar se buscan en otro hilo (en las rutas estándar de cada sistema y en las carpetas que
//! elija la persona); la pantalla de carga muestra el avance y el selector de efectos los suma cuando
//! la búsqueda termina. Las ventanas propias de los plugins VST3 se atienden desde el reloj de la
//! interfaz ([`Ventanas::atender`]).
use engine::{Fx, vst3};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

/// Cuántos se encontraron de cada formato (VST3, VST2, LV2), cuando la búsqueda terminó.
static ENCONTRADOS: Mutex<Option<(usize, usize, usize)>> = Mutex::new(None);
static BUSCANDO: AtomicBool = AtomicBool::new(false);
/// Qué se está buscando ahora (para la pantalla de carga).
static PASO: Mutex<&'static str> = Mutex::new("");

/// Carpetas donde buscar: las de los ajustes y las de `QUANTUM_PLUGINS` (separadas como el PATH).
pub fn carpetas(ajustes: &crate::proyecto::Ajustes) -> Vec<PathBuf> {
    let mut v = ajustes.carpetas_plugins.clone();
    if let Some(p) = std::env::var_os("QUANTUM_PLUGINS") {
        v.extend(std::env::split_paths(&p));
    }
    v
}

/// Empieza a buscar los plugins en otro hilo.
pub fn buscar(dirs: Vec<PathBuf>) {
    if BUSCANDO.swap(true, Relaxed) {
        return;
    }
    engine::lv2::carpetas(&dirs);
    vst3::carpetas(&dirs);
    engine::vst2::carpetas(&dirs);
    engine::vst2::archivo_cache(crate::proyecto::carpeta_config().join("plugins-vst2.json"));
    vst3::archivo_cache(crate::proyecto::carpeta_config().join("plugins-vst3.json"));
    std::thread::Builder::new()
        .name("buscar plugins".into())
        .spawn(|| {
            let paso = |p: &'static str| {
                if let Ok(mut g) = PASO.lock() {
                    *g = p;
                }
            };
            paso("Buscando plugins VST3…");
            let a = vst3::catalogo().len();
            paso("Buscando plugins LV2…");
            let c = engine::lv2::catalogo().len();
            paso("Buscando plugins VST2…");
            let b = engine::vst2::catalogo().len();
            if let Ok(mut g) = ENCONTRADOS.lock() {
                *g = Some((a, b, c));
            }
            BUSCANDO.store(false, Relaxed);
        })
        .ok();
}

/// Vuelve a buscar todos los plugins (tras instalar o borrar alguno, o cambiar las carpetas).
pub fn rebuscar(dirs: Vec<PathBuf>) {
    if BUSCANDO.load(Relaxed) {
        return;
    }
    vst3::recargar();
    engine::vst2::recargar();
    engine::lv2::recargar();
    buscar(dirs);
}

/// Carpetas estándar de plugins de este sistema (las que existen), más las propias: se vigilan
/// para reconocer al momento los plugins que se instalan.
pub fn carpetas_vigiladas(propias: &[PathBuf]) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let mut v: Vec<PathBuf> = if cfg!(target_os = "linux") {
        vec![
            home.join(".vst3"), home.join(".vst"), home.join(".lxvst"), home.join(".lv2"),
            "/usr/lib/vst3".into(), "/usr/local/lib/vst3".into(), "/usr/lib64/vst3".into(),
            "/usr/lib/vst".into(), "/usr/local/lib/vst".into(), "/usr/lib/lxvst".into(), "/usr/local/lib/lxvst".into(),
            "/usr/lib/lv2".into(), "/usr/local/lib/lv2".into(), "/usr/lib64/lv2".into(),
        ]
    } else if cfg!(target_os = "macos") {
        vec![home.join("Library/Audio/Plug-Ins/VST3"), "/Library/Audio/Plug-Ins/VST3".into(), home.join("Library/Audio/Plug-Ins/VST"), "/Library/Audio/Plug-Ins/VST".into(), home.join("Library/Audio/Plug-Ins/LV2"), "/Library/Audio/Plug-Ins/LV2".into()]
    } else {
        let comunes = std::env::var_os("CommonProgramFiles").map(PathBuf::from).unwrap_or_else(|| "C:\\Program Files\\Common Files".into());
        vec![comunes.join("VST3"), comunes.join("LV2")]
    };
    v.extend(propias.iter().cloned());
    v.retain(|d| d.is_dir());
    v.dedup();
    v
}

/// Qué está buscando ahora («» si no busca).
pub fn paso() -> &'static str {
    if BUSCANDO.load(Relaxed) { PASO.lock().map(|p| *p).unwrap_or("") } else { "" }
}

/// (VST3, VST2, LV2) encontrados, si la búsqueda ya terminó.
pub fn encontrados() -> Option<(usize, usize, usize)> {
    ENCONTRADOS.lock().ok().and_then(|g| *g)
}

/// Formato de un plugin («VST3», «VST2», «LV2»), o «» si es un efecto de QUANTUM.
pub fn formato(f: &Fx) -> &'static str {
    if f.vst3.is_some() {
        "VST3"
    } else if f.vst2.is_some() {
        "VST2"
    } else if f.lv2.is_some() {
        "LV2"
    } else {
        ""
    }
}

/// ¿Tiene ventana propia (que QUANTUM sabe abrir)?
pub fn tiene_ventana(f: &Fx) -> bool {
    f.vst3.as_ref().is_some_and(|v| v.tiene_ventana())
}

/// Ventanas propias de plugins VST3 abiertas.
#[derive(Default)]
pub struct Ventanas(Vec<(Arc<vst3::Instancia>, vst3::PluginWindow)>);

impl Ventanas {
    /// Abre la ventana del plugin (si ya estaba abierta, la vuelve a abrir al frente).
    pub fn abrir(&mut self, f: &Fx) -> Result<(), String> {
        let Some(v) = f.vst3.clone() else {
            return Err(format!("«{}» no tiene ventana propia: sus controles están en la tarjeta", f.nombre()));
        };
        self.cerrar(f);
        let mut w = vst3::PluginWindow::new(v.plugin.clone());
        w.open().map_err(|e| format!("no se pudo abrir la ventana de «{}»: {e}", v.info.nombre))?;
        self.0.push((v, w));
        Ok(())
    }

    pub fn cerrar(&mut self, f: &Fx) {
        if let Some(v) = &f.vst3 {
            self.0.retain_mut(|(i, w)| {
                let es = Arc::ptr_eq(i, v);
                if es {
                    w.close();
                }
                !es
            });
        }
    }

    /// Cada cuadro: los pedidos y temporizadores de todos los VST3 en uso, y los eventos de sus
    /// ventanas. Se cierran las que la persona cerró o cuyo plugin ya no está en ninguna pista.
    pub fn atender<'a>(&mut self, en_uso: impl Iterator<Item = &'a Arc<Fx>>) {
        let vivos: Vec<Arc<vst3::Instancia>> = en_uso.filter_map(|f| f.vst3.clone()).collect();
        for v in &vivos {
            vst3::servir_plugin(v);
        }
        if !vivos.is_empty() {
            vst3::atender_temporizadores();
        }
        self.0.retain_mut(|(v, w)| {
            let sigue = vivos.iter().any(|x| Arc::ptr_eq(x, v)) && vst3::servir_ventana(w, &v.plugin);
            if !sigue {
                w.close();
            }
            sigue
        });
    }
}

/// `QUANTUM_PRUEBA_PLUGINS`: busca los plugins, abre uno de cada formato (efecto con reverb o
/// compresor e instrumento si hay), le pasa audio, mide lo que sale y prueba guardar y reabrir.
pub fn prueba(dirs: Vec<PathBuf>) {
    let t0 = std::time::Instant::now();
    buscar(dirs);
    let (a, b, c) = loop {
        if let Some(n) = encontrados() {
            break n;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    };
    println!("encontrados en {:.1} s: VST3 {a} · VST2 {b} · LV2 {c}", t0.elapsed().as_secs_f32());
    let sr = 48_000u32;
    let catalogo = crate::efectos::catalogo(true);
    let rms = |v: &[[f32; 2]]| (v.iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum::<f32>() / (2 * v.len().max(1)) as f32).sqrt();
    for formato in ["VST3", "VST2", "LV2"] {
        let de_formato = |e: &&crate::efectos::Efecto| e.detalle().contains(formato);
        // Una reverb (se oye la cola después del golpe) y un instrumento.
        let reverbs: Vec<&crate::efectos::Efecto> = catalogo.iter().filter(de_formato).filter(|e| e.detalle().starts_with("Reverb")).collect();
        let reverb = reverbs.iter().find(|e| e.nombre().contains("Hall")).or(reverbs.first()).copied();
        let mut cats: Vec<String> = catalogo.iter().filter(de_formato).map(|e| e.detalle().split(" · ").next().unwrap_or("").to_string()).collect();
        cats.sort();
        cats.dedup();
        println!("{formato}: categorías {cats:?}");
        let instrumento = catalogo.iter().filter(de_formato).find(|e| e.detalle().starts_with("Instrumento"));
        match reverb {
            Some(e) => match e.crear(sr) {
                Ok(f) => {
                    // Un golpe y medio segundo de silencio: la cola es la reverb.
                    let mut buf = vec![[0.0f32; 2]; sr as usize];
                    for (i, s) in buf.iter_mut().take(480).enumerate() {
                        let v = (i as f32 * 0.2).sin() * 0.8;
                        *s = [v, v];
                    }
                    let entrada_cola = rms(&buf[sr as usize / 20..]);
                    for bloque in buf.chunks_mut(engine::BLOCK) {
                        f.process(bloque, sr as f32, 120.0, true);
                    }
                    let cola = rms(&buf[sr as usize / 20..]);
                    // Guardar y reabrir: misma clave y mismos parámetros.
                    if let Some(p) = f.params.first() {
                        p.set((p.get() + 0.1).min(1.0));
                    }
                    let copia = crate::cancion::CopiaFx::de(&f).crear(sr);
                    let igual = copia.as_ref().is_some_and(|g| g.clave() == f.clave() && g.params.iter().zip(&f.params).all(|(x, y)| (x.get() - y.get()).abs() < 1e-6));
                    println!(
                        "{formato} efecto «{}»: {} parámetros · cola de reverb {:.4} (sin efecto {:.4}) · guardar y reabrir {}",
                        f.nombre(),
                        f.params.len(),
                        cola,
                        entrada_cola,
                        if igual { "igual" } else { "DISTINTO" }
                    );
                }
                Err(err) => println!("{formato} efecto «{}»: NO ABRE: {err}", e.nombre()),
            },
            None => println!("{formato}: sin reverbs para probar"),
        }
        // Un compresor: un tono entra y tiene que salir sonido (el plugin procesa de verdad).
        if let Some(e) = catalogo.iter().filter(de_formato).find(|e| e.nombre().contains("Compressor") && e.nombre().contains("Stereo")) {
            match e.crear(sr) {
                Ok(f) => {
                    let mut buf: Vec<[f32; 2]> = (0..sr as usize).map(|i| {
                        let v = (i as f32 * 440.0 * std::f32::consts::TAU / sr as f32).sin() * 0.5;
                        [v, v]
                    }).collect();
                    let entra = rms(&buf);
                    for bloque in buf.chunks_mut(engine::BLOCK) {
                        f.process(bloque, sr as f32, 120.0, true);
                    }
                    println!("{formato} compresor «{}»: entra {entra:.3} → sale {:.3}", f.nombre(), rms(&buf[sr as usize / 2..]));
                    if tiene_ventana(&f) {
                        let mut v = Ventanas::default();
                        let r = v.abrir(&f);
                        let arc = Arc::new(f);
                        for _ in 0..40 {
                            v.atender(std::iter::once(&arc));
                            std::thread::sleep(std::time::Duration::from_millis(25));
                        }
                        println!("{formato} ventana propia: {}", match r { Ok(()) => format!("abierta ({} sigue abierta tras 1 s)", if v.0.is_empty() { "no" } else { "sí" }), Err(e) => e });
                        v.cerrar(&arc);
                    }
                }
                Err(err) => println!("{formato} compresor «{}»: NO ABRE: {err}", e.nombre()),
            }
        }
        if let Some(e) = instrumento {
            match e.crear(sr) {
                Ok(f) => {
                    let mut buf = vec![[0.0f32; 2]; sr as usize / 2];
                    for (k, bloque) in buf.chunks_mut(engine::BLOCK).enumerate() {
                        let ev: Vec<(usize, engine::MidiEvent)> = if k == 0 { vec![(0, [0x90, 60, 110])] } else { vec![] };
                        f.tocar(bloque, &ev, true);
                    }
                    println!("{formato} instrumento «{}»: nivel con un do {:.4}", f.nombre(), rms(&buf));
                }
                Err(err) => println!("{formato} instrumento «{}»: NO ABRE: {err}", e.nombre()),
            }
        }
    }
}
