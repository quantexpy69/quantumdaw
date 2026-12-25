//! Efectos: categorías, descripciones, el catálogo (QUANTUM y plugins), cómo se escriben los
//! valores, la escala de las perillas y los cambios del editor de QUANTUM EQ. Sin interfaz.
use engine::eq_pro::{self, BANDAS_EQ, P_ANALIZADOR, P_AUTO, P_CANAL, P_ESCALA, P_SOLO, POR_BANDA, Tipo};
use engine::{Fx, FxKind};
use std::sync::Arc;

/// Categoría de cada efecto (en el orden en que se listan).
pub const CATEGORIAS: [&str; 7] = [
    "EQ",
    "Dinámica",
    "Espacio",
    "Color",
    "Modulación",
    "Voz",
    "Utilidad",
];

pub fn categoria(k: FxKind) -> &'static str {
    use FxKind::*;
    match k {
        Eq | EqPro | Curves => "EQ",
        Compressor | Opto | Limiter | Gate | DeEsser | AntiPop | Transitorios => "Dinámica",
        Delay | Reverb | Chorus | SpacePro => "Espacio",
        Drive | LoFi | TapePro => "Color",
        Phaser | Flanger | AutoPan | AutoFiltro | PuertaRitmica | FiltroDj | Desplazador
        | TapeStop => "Modulación",
        Tune | VozAlFrente | VozLimpia | Afinador | VocalPro => "Voz",
        _ => "Utilidad",
    }
}

/// Qué hace cada efecto de QUANTUM, en una o dos frases (para el panel de efectos).
pub fn descripcion(k: FxKind) -> &'static str {
    use FxKind::*;
    match k {
        Eq => "Ecualizador simple de graves, medios y agudos. Para retoques rápidos de color.",
        EqPro => "Ecualizador paramétrico de varias bandas con gráfica en vivo: corta, realza y limpia con precisión.",
        Compressor => "Controla la dinámica: baja los picos para que el sonido quede parejo y más presente.",
        Opto => "Compresor-nivelador óptico: ataque suave, release en dos etapas que depende de lo que suena y color de válvula. Dos perillas (Reducción y Ganancia) y listo: voces, bajos y buses parejos y musicales.",
        Delay => "Eco que repite la señal en el tiempo, sincronizable con el tempo de la canción.",
        Reverb => "Simula una sala: da espacio y profundidad a voces e instrumentos.",
        Drive => "Saturación cálida: agrega armónicos, cuerpo y un poco de suciedad analógica.",
        Tune => "Afinación automática en tiempo real hacia la escala elegida, de sutil a robótica.",
        Curves => "Ecualizador dinámico por curvas, con compresión por banda y sidechain.",
        Limiter => "Techo duro para que nada pase de 0 dB; sube el volumen sin saturar.",
        Gate => "Silencia lo que queda bajo el umbral: quita ruido de fondo entre frases.",
        Chorus => "Duplica la señal con pequeñas variaciones de tono: más ancho y brillo.",
        DeEsser => "Suaviza las eses y los sonidos sibilantes de la voz.",
        AntiPop => "Detecta y quita los golpes de aire (p, b) de las grabaciones de voz.",
        VozLimpia => "Deja solo la voz: quita el ruido de fondo (red neuronal), el eco y la reverberación de la sala. Limpieza general y por bandas, cuánto fondo conservar y escuchar lo quitado, con espectrograma en vivo.",
        VozAlFrente => "Cadena lista para la voz: limpia, comprime y la pone delante de la mezcla.",
        Ancho => "Abre o cierra la imagen estéreo; también pasa a mono.",
        AutoPan => "Mueve el sonido de un lado a otro al ritmo de la canción.",
        FiltroDj => "Filtro de una sola perilla: a la izquierda quita agudos, a la derecha graves.",
        AutoFiltro => "Filtro que se abre y se cierra solo, siguiendo el tempo o la intensidad.",
        PuertaRitmica => "Corta el sonido en patrones rítmicos sincronizados (efecto trance gate).",
        Phaser => "Barrido de fase que da movimiento y un sonido envolvente.",
        Flanger => "Barrido metálico tipo avión, de sutil a extremo.",
        LoFi => "Baja la resolución y la frecuencia: sonido de radio vieja o videojuego.",
        TapeStop => "Frena el sonido como una cinta que se detiene.",
        Utilidad => "Ganancia, fase, panorama y mono: lo básico para ordenar una pista.",
        Transitorios => "Realza o suaviza el ataque y la cola de cada golpe.",
        Desplazador => "Corre todas las frecuencias una cantidad fija: sonidos metálicos e inarmónicos.",
        Afinador => "Muestra la nota y cuántas centésimas está desafinada (para afinar instrumentos).",
        TapePro => "Emulación de grabadora de cinta: compresión suave, saturación y calidez.",
        SpacePro => "Reverberación de alta calidad con salas, placas y espacios grandes.",
        VocalPro => "Procesador completo de voz: ecualización, compresión, de-esser y brillo.",
        MasterPro => "Cadena de mastering: ecualización, compresión y limitador para el volumen final.",
        Externo => "Plugin de terceros.",
    }
}

/// Algo que se puede agregar desde el selector: un efecto de QUANTUM o un plugin.
#[derive(Clone)]
pub enum Efecto {
    Interno(FxKind),
    Vst3(Arc<engine::vst3::Info>),
    Vst2(Arc<engine::vst2::Info>),
    Lv2(Arc<engine::lv2::Info>),
    /// Herramienta de QUANTUM que trabaja en su propia ventana (no va en la cadena): «sync».
    Herramienta(&'static str),
}

/// Herramientas de QUANTUM que trabajan en su propia ventana o panel (no van en la cadena):
/// (clave, nombre, qué hace, detalle).
pub const HERRAMIENTAS: [(&str, &str, &str, &str); 3] = [
    ("sync", "QUANTUM Sync (igualar voces)", "Iguala dobles y coros a una voz guía: los mueve para que canten a tiempo y copien su afinación (las armonías conservan su nota). Toda la pista, un rango marcado o el loop, con las ondas antes y después. Se abre en su ventana (no va en la cadena de efectos).", "Voz · ventana"),
    ("afinacion", "QUANTUM Matizar", "Editor de voz nota por nota: tono, tiempo, deriva, vibrato, transiciones, volumen, formantes, sibilantes y curva dibujada a mano, con zoom hasta el detalle. Se abre en el panel de abajo.", "Voz · panel"),
    ("separar", "QUANTUM Separar en pistas (IA)", "Separa la región de audio elegida en voz, batería, bajo, guitarra, piano y otros, cada uno en su pista. Se abre en su ventana.", "IA · ventana"),
];

pub fn herramienta(id: &str) -> Option<&'static (&'static str, &'static str, &'static str, &'static str)> {
    HERRAMIENTAS.iter().find(|h| h.0 == id)
}

impl Efecto {
    pub fn nombre(&self) -> String {
        match self {
            Self::Interno(k) => k.name().to_string(),
            Self::Vst3(i) => i.nombre.clone(),
            Self::Vst2(i) => i.nombre.clone(),
            Self::Lv2(i) => i.nombre.clone(),
            Self::Herramienta(id) => herramienta(id).map_or("QUANTUM", |h| h.1).to_string(),
        }
    }
    /// Marca o colección del plugin («LSP», «Calf»…); vacío en los de QUANTUM.
    pub fn marca(&self) -> String {
        match self {
            Self::Vst3(i) => i.marca.clone(),
            Self::Vst2(i) => i.marca.clone(),
            Self::Lv2(i) => i.marca.clone(),
            _ => String::new(),
        }
    }
    /// Qué hace (los plugins: su tipo, formato y marca).
    pub fn descripcion(&self) -> String {
        let plug = |nombre: &str, cat: engine::lv2::Categoria, formato: &str, marca: &str, instr: bool| {
            let tipo = if instr { "Instrumento".to_string() } else { format!("Efecto de {}", cat.nombre().to_lowercase()) };
            let de = if marca.is_empty() { String::new() } else { format!(" de {marca}") };
            format!("{tipo} {formato}{de}. «{nombre}» tiene sus propios controles: {}.", if formato == "VST3" { "se abren en su ventana al agregarlo" } else { "aparecen como perillas en su tarjeta" })
        };
        match self {
            Self::Interno(k) => descripcion(*k).to_string(),
            Self::Vst3(i) => plug(&i.nombre, i.categoria, "VST3", &i.marca, i.instrumento),
            Self::Vst2(i) => plug(&i.nombre, i.categoria, "VST2", &i.marca, i.instrumento),
            Self::Lv2(i) => plug(&i.nombre, i.categoria, "LV2", "", i.instrumento),
            Self::Herramienta(id) => herramienta(id).map_or("", |h| h.2).to_string(),
        }
    }
    /// «Dinámica», o «Reverb · VST3 · LSP» para un plugin.
    pub fn detalle(&self) -> String {
        let plug = |cat: engine::lv2::Categoria, formato: &str, marca: &str, instr: bool| {
            let tipo = if instr { "Instrumento".to_string() } else { cat.nombre().to_string() };
            if marca.is_empty() { format!("{tipo} · {formato}") } else { format!("{tipo} · {formato} · {marca}") }
        };
        match self {
            Self::Interno(k) => categoria(*k).to_string(),
            Self::Vst3(i) => plug(i.categoria, "VST3", &i.marca, i.instrumento),
            Self::Vst2(i) => plug(i.categoria, "VST2", &i.marca, i.instrumento),
            Self::Lv2(i) => plug(i.categoria, "LV2", "", i.instrumento),
            Self::Herramienta(id) => herramienta(id).map_or("Voz · ventana", |h| h.3).to_string(),
        }
    }
    /// Abre el efecto o el plugin.
    /// ¿Es un instrumento de plugin (va en una pista de instrumento, no en la cadena)?
    pub fn es_instrumento(&self) -> bool {
        match self {
            Self::Vst3(i) => i.instrumento,
            Self::Vst2(i) => i.instrumento,
            Self::Lv2(i) => i.instrumento,
            _ => false,
        }
    }

    /// Nombre con el formato («Surge XT · VST3»), para listas.
    pub fn detalle_corto(&self) -> String {
        match self {
            Self::Vst3(_) => format!("{} · VST3", self.nombre()),
            Self::Vst2(_) => format!("{} · VST2", self.nombre()),
            Self::Lv2(_) => format!("{} · LV2", self.nombre()),
            _ => self.nombre(),
        }
    }

    /// Todo el catálogo: con los plugins solo si su búsqueda ya terminó (no la frena).
    pub fn todos() -> Vec<Efecto> {
        catalogo(crate::plugins::encontrados().is_some())
    }

    /// Plugin de Windows que corre por yabridge: al abrirse arranca Wine (varios segundos la primera
    /// vez), así que conviene abrirlo fuera del hilo de la interfaz.
    pub fn puenteado(&self) -> bool {
        let ruta = match self {
            Self::Vst3(i) => &i.ruta,
            Self::Vst2(i) => &i.ruta,
            _ => return false,
        };
        ruta.join("Contents/x86_64-win").exists() || ruta.components().any(|c| c.as_os_str() == "yabridge")
    }

    pub fn crear(&self, sr: u32) -> Result<Fx, String> {
        match self {
            Self::Interno(k) => Ok(Fx::new(*k, sr)),
            Self::Vst3(i) => Fx::vst3(i, sr).map_err(|e| format!("{e:#}")),
            Self::Vst2(i) => Fx::vst2(i, sr).map_err(|e| format!("{e:#}")),
            Self::Lv2(i) => Fx::lv2(i, sr).ok_or_else(|| "el plugin no se pudo abrir".to_string()),
            Self::Herramienta(_) => Err("se abre en su ventana".to_string()),
        }
    }
}

/// Efectos que se pueden agregar: los de QUANTUM agrupados por categoría y, si ya se buscaron, los
/// plugins de terceros (VST3, VST2, LV2) en orden alfabético.
/// `con_plugins`: si ya se buscaron los plugins (se suman al final).
pub fn catalogo(con_plugins: bool) -> Vec<Efecto> {
    let mut v: Vec<FxKind> = FxKind::disponibles()
        .filter(|k| *k != FxKind::Externo)
        .collect();
    v.sort_by_key(|k| {
        CATEGORIAS
            .iter()
            .position(|c| *c == categoria(*k))
            .unwrap_or(99)
    });
    let mut todo: Vec<Efecto> = v.into_iter().map(Efecto::Interno).collect();
    // QUANTUM Sync, con los de voz.
    let tras_voz = todo.iter().rposition(|e| matches!(e, Efecto::Interno(k) if categoria(*k) == "Voz")).map_or(todo.len(), |p| p + 1);
    todo.insert(tras_voz, Efecto::Herramienta("sync"));
    if con_plugins {
        let mut plugins: Vec<Efecto> = engine::vst3::catalogo().iter().cloned().map(Efecto::Vst3).collect();
        plugins.extend(engine::vst2::catalogo().iter().cloned().map(Efecto::Vst2));
        plugins.extend(engine::lv2::listo().unwrap_or_default().iter().cloned().map(Efecto::Lv2));
        todo.extend(depurar(plugins, TODOS_LOS_PLUGINS.load(std::sync::atomic::Ordering::Relaxed)));
    }
    todo
}

/// Mostrar todos los plugins instalados (si no, solo los esenciales, sin repetidos).
pub static TODOS_LOS_PLUGINS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Los plugins esenciales de LSP (de cada uno, la versión estéreo).
const LSP_ESENCIALES: [&str; 23] = [
    "Parametric Equalizer x16", "Graphic Equalizer x16", "Filter", "Compressor", "Sidechain Compressor",
    "Multiband Compressor", "Limiter", "Gate", "Expander", "Dynamics Processor", "Clipper", "Impulse Reverb",
    "Room Builder", "Artistic Delay", "Slapback Delay", "Chorus", "Flanger", "Phaser", "Sampler", "Multi-Sampler x12",
    "Spectrum Analyzer x2", "Crossover", "Trigger MIDI",
];

/// El nombre sin la marca ni la variante de canales («LSP Compressor Stereo» → «Compressor»).
pub fn nombre_base(nombre: &str) -> String {
    let mut n = nombre.trim().to_string();
    for pre in ["LSP ", "Calf ", "x42-", "x42 - ", "x42 "] {
        if let Some(r) = n.strip_prefix(pre) {
            n = r.to_string();
        }
    }
    let sin: Vec<&str> = n.split_whitespace().filter(|p| !matches!(*p, "Stereo" | "Mono" | "LeftRight" | "MidSide" | "DirectOut" | "(Stereo)" | "(Mono)" | "x8")).collect();
    sin.join(" ")
}

/// Qué variante de canales es (para elegir la estéreo entre las repetidas).
fn rango_variante(nombre: &str) -> u8 {
    if nombre.contains("Stereo") {
        0
    } else if nombre.contains("Mono") || nombre.contains("LeftRight") || nombre.contains("MidSide") || nombre.contains("DirectOut") {
        2
    } else {
        1
    }
}

/// Sin repetidos (el mismo plugin en varios formatos o variantes de canales: queda uno, VST3 antes
/// que LV2 y la versión estéreo) y, salvo `todos`, solo los esenciales: de LSP la lista de arriba,
/// nada de las colecciones grandes de LV2 (Calf, x42) y todos los demás (VST3 y VST2 del usuario).
fn depurar(plugins: Vec<Efecto>, todos: bool) -> Vec<Efecto> {
    let formato = |e: &Efecto| match e {
        Efecto::Vst3(_) => 0,
        Efecto::Lv2(_) => 1,
        _ => 2,
    };
    let mut v: Vec<Efecto> = plugins
        .into_iter()
        .filter(|e| {
            if todos {
                return true;
            }
            let marca = e.marca();
            let nombre = e.nombre();
            if marca == "LSP" || nombre.starts_with("LSP ") {
                let base = nombre_base(&nombre);
                return LSP_ESENCIALES.contains(&base.as_str()) && rango_variante(&nombre) < 2;
            }
            !(marca == "Calf" || marca == "x42")
        })
        .collect();
    v.sort_by_key(|e| (e.marca().to_lowercase(), nombre_base(&e.nombre()).to_lowercase(), formato(e), rango_variante(&e.nombre())));
    // Sin repetidos: el mismo nombre base de la misma marca (en modo «todos», solo el mismo nombre).
    v.dedup_by(|b, a| a.marca() == b.marca() && if todos { a.nombre() == b.nombre() } else { nombre_base(&a.nombre()) == nombre_base(&b.nombre()) });
    v
}

/// Grupo de un plugin en el navegador: marca y categoría («LSP · Compresores y dinámica»).
pub fn grupo_plugin(e: &Efecto) -> String {
    let cat = match e {
        Efecto::Vst3(i) => i.categoria,
        Efecto::Vst2(i) => i.categoria,
        Efecto::Lv2(i) => i.categoria,
        _ => return String::new(),
    };
    let instrumento = matches!(e, Efecto::Vst3(i) if i.instrumento) || matches!(e, Efecto::Vst2(i) if i.instrumento) || matches!(e, Efecto::Lv2(i) if i.instrumento);
    let nombre = match cat {
        engine::lv2::Categoria::Utilidad if instrumento => "Instrumentos",
        engine::lv2::Categoria::Eq => "Ecualizadores y filtros",
        engine::lv2::Categoria::Dinamica => "Compresores y dinámica",
        engine::lv2::Categoria::Reverb => "Reverbs",
        engine::lv2::Categoria::Delay => "Delays",
        engine::lv2::Categoria::Modulacion => "Modulación",
        engine::lv2::Categoria::Sampler => "Samplers",
        engine::lv2::Categoria::Sintetizador => "Sintetizadores",
        engine::lv2::Categoria::Analisis => "Análisis",
        c => c.nombre(),
    };
    let marca = e.marca();
    format!("{} · {nombre}", if marca.is_empty() { "Otros" } else { marca.as_str() })
}

/// Escala logarítmica para rangos amplios (frecuencias, tiempos).
pub fn es_log(min: f32, max: f32) -> bool {
    min > 0.0 && max / min >= 50.0
}

/// Valor real → posición de la perilla (0..1).
pub fn a_perilla(v: f32, min: f32, max: f32) -> f32 {
    let t = if es_log(min, max) {
        (v / min).ln() / (max / min).ln()
    } else {
        (v - min) / (max - min)
    };
    t.clamp(0.0, 1.0)
}

/// Posición de la perilla (0..1) → valor real.
pub fn de_perilla(t: f32, min: f32, max: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if es_log(min, max) {
        min * (max / min).powf(t)
    } else {
        min + (max - min) * t
    }
}

/// Valor escrito según lo que mide el parámetro (por su nombre y su rango).
pub fn texto(nombre: &str, v: f32, min: f32, max: f32) -> String {
    let n = nombre.to_lowercase();
    let s = if n.split_whitespace().any(|w| w == "db") {
        format!("{v:+.1} dB")
    } else if n.contains("hz") || n.starts_with("frec") || n.starts_with("corte") || n == "tono" {
        if v >= 1000.0 {
            format!("{:.2} kHz", v / 1000.0)
        } else {
            format!("{v:.0} Hz")
        }
    } else if n.contains("ms") {
        if v < 10.0 {
            format!("{v:.1} ms")
        } else {
            format!("{v:.0} ms")
        }
    } else if n == "limitar" {
        if v >= 0.5 { "Limitar".into() } else { "Comprimir".into() }
    } else if n == "ratio" {
        format!("{v:.1}:1")
    } else if n.ends_with(" s") {
        format!("{v:.1} s")
    } else if min == 0.0 && max == 1.0 {
        format!("{:.0} %", v * 100.0)
    } else if min == -1.0 && max == 1.0 {
        format!("{:+.0} %", v * 100.0)
    } else if min.fract() == 0.0 && max.fract() == 0.0 && max - min <= 32.0 {
        format!("{:.0}", v.round())
    } else {
        format!("{v:.2}")
    };
    s.into()
}

/// Salida estática (dB) del compresor o del Opto para una entrada (dB): la curva que se dibuja.
pub fn din_salida(fx: &Fx, entrada: f32) -> f32 {
    let p: Vec<f32> = fx.params.iter().map(|a| a.get()).collect();
    if fx.kind == FxKind::Opto {
        return engine::opto::salida_estatica(entrada, &p);
    }
    let (umbral, ratio, ganancia, rodilla) = (p[0], p[1].max(1.0), p[2], p[5].max(0.01));
    let pendiente = 1.0 - 1.0 / ratio;
    let sobre = entrada - umbral;
    let red = if sobre <= -rodilla / 2.0 {
        0.0
    } else if sobre < rodilla / 2.0 {
        pendiente * (sobre + rodilla / 2.0).powi(2) / (2.0 * rodilla)
    } else {
        pendiente * sobre
    };
    entrada - red + ganancia
}

pub const EQ_RANGO: f32 = 24.0;

/// Posición horizontal (0..1) de una frecuencia y su inversa.
pub fn eq_x(f: f32) -> f32 {
    ((f / 10.0).log10() / 2000f32.log10()).clamp(0.0, 1.0)
}

pub fn eq_hz(x: f32) -> f32 {
    10.0 * 2000f32.powf(x.clamp(0.0, 1.0))
}

/// Posición vertical (0..1, desde arriba) de una ganancia y su inversa.
pub fn eq_y(db: f32) -> f32 {
    (EQ_RANGO - db) / (2.0 * EQ_RANGO)
}

pub fn eq_db(y: f32) -> f32 {
    EQ_RANGO - y * 2.0 * EQ_RANGO
}

/// Color de cada banda.
pub const COLORES_EQ: [(u8, u8, u8); BANDAS_EQ] = [(0xFF, 0x6B, 0x6B), (0xFF, 0xA9, 0x4D), (0xF5, 0xD5, 0x47), (0x5F, 0xD0, 0x7A), (0x3F, 0xD2, 0xC7), (0x4F, 0x9D, 0xFF), (0x9B, 0x7B, 0xFF), (0xF0, 0x6B, 0xD6)];

pub const NOTAS: [&str; 12] = ["Do", "Do♯", "Re", "Re♯", "Mi", "Fa", "Fa♯", "Sol", "Sol♯", "La", "La♯", "Si"];

pub fn texto_hz(f: f32) -> String {
    if f >= 1000.0 { format!("{:.2} kHz", f / 1000.0) } else if f >= 100.0 { format!("{f:.0} Hz") } else { format!("{f:.1} Hz") }
}

pub fn valores_eq(fx: &Fx) -> Vec<f32> {
    (0..eq_pro::N_PARAMS).map(|k| fx.params.get(k).map_or(eq_pro::PARAMS[k].3, |a| a.get())).collect()
}

/// Cambia el EQ desde su editor. `campo`: «elegir», «mover» (x, y de 0..1), «q» (factor), «q-abs»,
/// «activa», «borrar», «solo», «tipo», «canal», «pendiente», «agregar» o «agregar:T» (en x, y),
/// «analizador», «auto», «escala». Devuelve la banda que queda elegida.
pub fn eq_cambiar(fx: &Fx, b: i32, campo: &str, a: f32, c: f32) -> Option<i32> {
    if fx.kind != FxKind::EqPro {
        return None;
    }
    let fijar = |k: usize, v: f32| {
        if let (Some(p), Some(&(_, min, max, _))) = (fx.params.get(k), eq_pro::PARAMS.get(k)) {
            p.set(v.clamp(min, max));
        }
    };
    let leer = |k: usize| fx.params.get(k).map_or(eq_pro::PARAMS[k].3, |p| p.get());
    match campo {
        "analizador" => fijar(P_ANALIZADOR, a),
        "auto" => fijar(P_AUTO, if leer(P_AUTO) >= 0.5 { 0.0 } else { 1.0 }),
        "escala" => fijar(P_ESCALA, a),
        _ if campo == "agregar" || campo.starts_with("agregar:") => {
            let libre = (0..BANDAS_EQ).find(|&k| leer(k * POR_BANDA) < 0.5)?;
            let tipo = match campo.strip_prefix("agregar:").and_then(|t| t.parse::<usize>().ok()) {
                Some(t) => Tipo::TODOS[t.min(Tipo::TODOS.len() - 1)],
                None if a < 0.05 => Tipo::CorteGraves,
                None if a > 0.96 => Tipo::CorteAgudos,
                None => Tipo::Campana,
            };
            let k = libre * POR_BANDA;
            fijar(k, 1.0);
            fijar(k + 1, tipo.valor());
            fijar(k + 2, eq_hz(a));
            fijar(k + 3, if tipo.usa_ganancia() && tipo != Tipo::Inclinacion { eq_db(c) } else { 0.0 });
            fijar(k + 4, if tipo.es_corte() { 0.707 } else { 1.0 });
            fijar(k + 5, 1.0);
            fijar(P_CANAL + libre, 0.0);
            return Some(libre as i32);
        }
        _ => {
            let bu = usize::try_from(b).ok().filter(|&b| b < BANDAS_EQ)?;
            let k = bu * POR_BANDA;
            let tipo = Tipo::desde(leer(k + 1));
            match campo {
                "elegir" => {}
                // Banda activa anterior o siguiente.
                "paso" => {
                    let paso = if a < 0.0 { BANDAS_EQ - 1 } else { 1 };
                    return (1..=BANDAS_EQ).map(|n| (bu + n * paso) % BANDAS_EQ).find(|&k| leer(k * POR_BANDA) >= 0.5).map(|k| k as i32).or(Some(b));
                }
                "mover" => {
                    fijar(k + 2, eq_hz(a));
                    if tipo.usa_ganancia() {
                        fijar(k + 3, eq_db(c));
                    }
                }
                "q" if tipo.es_corte() => fijar(k + 5, leer(k + 5) + if a > 1.0 { 1.0 } else { -1.0 }),
                "q" => fijar(k + 4, leer(k + 4) * a),
                "q-abs" => fijar(k + 4, a),
                "activa" => fijar(k, if leer(k) >= 0.5 { 0.0 } else { 1.0 }),
                "borrar" => {
                    fijar(k, 0.0);
                    if leer(P_SOLO).round() as i32 == b + 1 {
                        fijar(P_SOLO, 0.0);
                    }
                    return Some(-1);
                }
                "solo" => fijar(P_SOLO, if leer(P_SOLO).round() as i32 == b + 1 { 0.0 } else { (b + 1) as f32 }),
                "tipo" => {
                    let nuevo = Tipo::TODOS[(a.max(0.0) as usize).min(Tipo::TODOS.len() - 1)];
                    fijar(k + 1, nuevo.valor());
                    if nuevo.es_corte() && !tipo.es_corte() {
                        fijar(k + 4, 0.707);
                    }
                }
                "canal" => fijar(P_CANAL + bu, a),
                "dinamica" => fijar(eq_pro::P_DIN + 2 * bu, if leer(eq_pro::P_DIN + 2 * bu) >= 0.5 { 0.0 } else { 1.0 }),
                "pendiente" => fijar(k + 5, a),
                _ => return None,
            }
        }
    }
    Some(b)
}

/// Reducción de ganancia del compresor (dB, positiva).
pub fn reduccion(fx: &Fx) -> f32 {
    if matches!(fx.kind, FxKind::Compressor | FxKind::Opto) {
        fx.readout[0].get().abs()
    } else {
        0.0
    }
}
