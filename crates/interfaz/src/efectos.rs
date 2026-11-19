//! Efectos: catálogo para agregar, escala de las perillas, valores escritos y gráficas.
use crate::{BandaEq, Dispositivo, Parametro, TipoEfecto};
use engine::eq_pro::{self, BANDAS_EQ, P_ANALIZADOR, P_AUTO, P_CANAL, P_ESCALA, P_SOLO, POR_BANDA, Tipo};
use engine::{Fx, FxKind};
use slint::{ModelRc, SharedString, VecModel};
use std::sync::{Arc, atomic::Ordering::Relaxed};

/// Categoría de cada efecto (en el orden en que se listan).
const CATEGORIAS: [&str; 7] = [
    "EQ",
    "Dinámica",
    "Espacio",
    "Color",
    "Modulación",
    "Voz",
    "Utilidad",
];

fn categoria(k: FxKind) -> &'static str {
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

impl Efecto {
    pub fn nombre(&self) -> String {
        match self {
            Self::Interno(k) => k.name().to_string(),
            Self::Vst3(i) => i.nombre.clone(),
            Self::Vst2(i) => i.nombre.clone(),
            Self::Lv2(i) => i.nombre.clone(),
            Self::Herramienta(_) => "QUANTUM Sync (igualar voces)".to_string(),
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
            Self::Herramienta(_) => "Iguala dobles y coros a una voz guía: los mueve para que canten a tiempo y copien su afinación (las armonías conservan su nota). Toda la pista, una parte marcada o el loop, con las ondas antes y después. Se abre en su ventana (no va en la cadena de efectos).".to_string(),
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
            Self::Herramienta(_) => "Voz · ventana".to_string(),
        }
    }
    /// Abre el efecto o el plugin.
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
pub fn catalogo() -> Vec<Efecto> {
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
    if crate::plugins::encontrados().is_some() {
        let mut plugins: Vec<Efecto> = engine::vst3::catalogo().iter().cloned().map(Efecto::Vst3).collect();
        plugins.extend(engine::vst2::catalogo().iter().cloned().map(Efecto::Vst2));
        plugins.extend(engine::lv2::listo().unwrap_or_default().iter().cloned().map(Efecto::Lv2));
        plugins.sort_by_key(|e| e.nombre().to_lowercase());
        todo.extend(plugins);
    }
    todo
}

/// Las filas del selector que coinciden con `filtro` (en el nombre o el detalle), con su índice en
/// el catálogo.
pub fn tipos(catalogo: &[Efecto], filtro: &str) -> Vec<TipoEfecto> {
    let f = filtro.trim().to_lowercase();
    catalogo
        .iter()
        .enumerate()
        .map(|(i, e)| (i, e.nombre(), e.detalle()))
        .filter(|(_, n, d)| f.is_empty() || n.to_lowercase().contains(&f) || d.to_lowercase().contains(&f))
        .map(|(i, n, d)| TipoEfecto {
            nombre: n.into(),
            categoria: d.into(),
            indice: i as i32,
            descripcion: catalogo[i].descripcion().into(),
        })
        .collect()
}

/// Escala logarítmica para rangos amplios (frecuencias, tiempos).
fn es_log(min: f32, max: f32) -> bool {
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
pub fn texto(nombre: &str, v: f32, min: f32, max: f32) -> SharedString {
    let n = nombre.to_lowercase();
    let s = if n.contains("db") {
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

/// Curva para la gráfica de la tarjeta: 0 ninguna, 1 respuesta del EQ, 2 curva de compresión.
fn grafica(fx: &Fx, sr: f32) -> (i32, SharedString) {
    let p: Vec<f32> = fx.params.iter().map(|a| a.get()).collect();
    let respuesta: Option<fn(&[f32], f32, f32) -> f32> = match fx.kind {
        FxKind::Eq => Some(engine::eq_response),
        FxKind::EqPro => Some(engine::eq_pro::respuesta),
        FxKind::Curves => Some(engine::curves_response),
        _ => None,
    };
    if let Some(r) = respuesta {
        // 200 puntos de 20 Hz a 20 kHz; ±18 dB ocupan el alto.
        let mut s = String::with_capacity(200 * 14);
        for x in 0..200 {
            let f = 20.0 * 1000f32.powf(x as f32 / 199.0);
            let y = (50.0 - r(&p, f, sr) * 50.0 / 18.0).clamp(1.0, 99.0);
            s.push_str(&format!("{} {x} {y:.1} ", if x == 0 { "M" } else { "L" }));
        }
        return (1, s.into());
    }
    if fx.kind == FxKind::Compressor {
        // Entrada -60..0 dB a lo ancho; salida -60..0 dB a lo alto.
        let (umbral, ratio, ganancia) = (p[0], p[1].max(1.0), p[2]);
        let mut s = String::new();
        for x in 0..=40 {
            let entrada = -60.0 + x as f32 * 1.5;
            let salida = if entrada < umbral {
                entrada
            } else {
                umbral + (entrada - umbral) / ratio
            } + ganancia;
            let y = (-salida / 60.0 * 100.0).clamp(0.0, 100.0);
            s.push_str(&format!(
                "{} {} {y:.1} ",
                if x == 0 { "M" } else { "L" },
                x * 5
            ));
        }
        return (2, s.into());
    }
    (0, "".into())
}

/// Vista de un efecto para su tarjeta.
/// Los parámetros de un efecto como se muestran (valor 0..1 y su texto).
pub fn parametros(fx: &Fx) -> Vec<Parametro> {
    fx.defs()
        .iter()
        .zip(&fx.params)
        .enumerate()
        .map(|(k, (&(nombre, min, max, _), p))| {
            let v = p.get();
            Parametro {
                nombre: nombre.into(),
                valor: a_perilla(v, min, max),
                texto: fx.vst2.as_ref().and_then(|i| i.texto_parametro(k)).map(SharedString::from).unwrap_or_else(|| texto(nombre, v, min, max)),
                centrado: min < 0.0 && (min + max).abs() < 1e-3 * max.abs().max(1.0),
            }
        })
        .collect()
}

pub fn vista(fx: &Fx, sr: f32) -> Dispositivo {
    let parametros: Vec<Parametro> = fx
        .defs()
        .iter()
        .zip(&fx.params)
        .enumerate()
        .map(|(k, (&(nombre, min, max, _), p))| {
            let v = p.get();
            Parametro {
                nombre: nombre.into(),
                valor: a_perilla(v, min, max),
                // Un VST2 dice él mismo cómo se lee su valor («-6.0 dB», «Hall»…).
                texto: fx.vst2.as_ref().and_then(|i| i.texto_parametro(k)).map(SharedString::from).unwrap_or_else(|| texto(nombre, v, min, max)),
                centrado: min < 0.0 && (min + max).abs() < 1e-3 * max.abs().max(1.0),
            }
        })
        .collect();
    let (tipo, trazo) = grafica(fx, sr);
    Dispositivo {
        nombre: fx.nombre().into(),
        activo: !fx.bypass.load(Relaxed),
        parametros: ModelRc::new(VecModel::from(parametros)),
        grafica: tipo,
        trazo,
        reduccion: reduccion(fx),
        formato: crate::plugins::formato(fx).into(),
        ventana: crate::plugins::tiene_ventana(fx),
        presets: ModelRc::new(VecModel::from(crate::presets::nombres(fx).into_iter().map(SharedString::from).collect::<Vec<_>>())),
        vivo: !matches!(fx.kind, FxKind::EqPro | FxKind::VozLimpia),
        editor_voz: fx.kind == FxKind::VozLimpia,
        ..if fx.kind == FxKind::EqPro { eq_vista(fx, sr) } else { din_vista(fx) }
    }
}

// ── Compresor y QUANTUM Opto ──

/// Salida estática (dB) del compresor o del Opto para una entrada (dB): la curva que se dibuja.
fn din_salida(fx: &Fx, entrada: f32) -> f32 {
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

/// Editor de dinámica: la curva de transferencia (100 × 100, −60..0 dB en los dos ejes) y el umbral.
fn din_vista(fx: &Fx) -> Dispositivo {
    let tipo = match fx.kind {
        FxKind::Compressor => 1,
        FxKind::Opto => 2,
        _ => return Dispositivo::default(),
    };
    let mut curva = String::with_capacity(61 * 14);
    for k in 0..=60 {
        let e = -60.0 + k as f32;
        let y = (-din_salida(fx, e) / 60.0 * 100.0).clamp(-5.0, 105.0);
        curva.push_str(&format!("{} {:.1} {y:.1} ", if k == 0 { "M" } else { "L" }, k as f32 * 100.0 / 60.0));
    }
    let umbral = if tipo == 2 { engine::opto::umbral(fx.params[0].get()) } else { fx.params[0].get() };
    Dispositivo { editor_din: tipo, din_curva: curva.into(), din_umbral: ((umbral + 60.0) / 60.0).clamp(0.0, 1.0), ..Default::default() }
}

/// El punto que se mueve sobre la curva (0..1 desde arriba a la izquierda) y la reducción de ahora.
fn din_vivo(fx: &Fx, d: &mut Dispositivo) -> bool {
    let entrada = 20.0 * fx.vivo.nivel[0].get().max(1e-6).log10();
    let (x, y) = if entrada < -60.0 { (0.0, 1.0) } else { ((entrada + 60.0) / 60.0, (-din_salida(fx, entrada) / 60.0).clamp(0.0, 1.0)) };
    let gr = fx.readout[0].get().abs();
    let cambio = (d.din_x - x).abs() > 0.003 || (d.din_y - y).abs() > 0.003 || (d.din_gr - gr).abs() > 0.05;
    if cambio {
        (d.din_x, d.din_y, d.din_gr, d.reduccion) = (x, y, gr, gr);
    }
    cambio
}

// ── QUANTUM EQ ──
// Gráfica: frecuencia logarítmica de 10 Hz a 20 kHz a lo ancho y ±24 dB a lo alto.
const EQ_RANGO: f32 = 24.0;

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
const COLORES_EQ: [(u8, u8, u8); BANDAS_EQ] = [(0xFF, 0x6B, 0x6B), (0xFF, 0xA9, 0x4D), (0xF5, 0xD5, 0x47), (0x5F, 0xD0, 0x7A), (0x3F, 0xD2, 0xC7), (0x4F, 0x9D, 0xFF), (0x9B, 0x7B, 0xFF), (0xF0, 0x6B, 0xD6)];

const NOTAS: [&str; 12] = ["Do", "Do♯", "Re", "Re♯", "Mi", "Fa", "Fa♯", "Sol", "Sol♯", "La", "La♯", "Si"];

fn texto_hz(f: f32) -> String {
    if f >= 1000.0 { format!("{:.2} kHz", f / 1000.0) } else if f >= 100.0 { format!("{f:.0} Hz") } else { format!("{f:.1} Hz") }
}

fn valores_eq(fx: &Fx) -> Vec<f32> {
    (0..eq_pro::N_PARAMS).map(|k| fx.params.get(k).map_or(eq_pro::PARAMS[k].3, |a| a.get())).collect()
}

/// Vista del editor gráfico de QUANTUM EQ (vacía para los demás efectos).
fn eq_vista(fx: &Fx, sr: f32) -> Dispositivo {
    if fx.kind != FxKind::EqPro {
        return Dispositivo::default();
    }
    let p = valores_eq(fx);
    const N: usize = 240;
    let xs: Vec<f32> = (0..N).map(|k| k as f32 / (N - 1) as f32).collect();
    let mut suma = vec![p[eq_pro::P_SALIDA] + eq_pro::compensacion(&p, sr); N];
    let trazo = |ys: &[f32]| {
        let mut t = String::with_capacity(N * 14);
        for (k, (&x, &y)) in xs.iter().zip(ys).enumerate() {
            t.push_str(&format!("{} {:.1} {:.1} ", if k == 0 { "M" } else { "L" }, x * 1000.0, (eq_y(y) * 400.0).clamp(-20.0, 420.0)));
        }
        t
    };
    let bandas: Vec<BandaEq> = (0..BANDAS_EQ)
        .map(|b| {
            let bd = eq_pro::banda(&p, b);
            let (c, n) = eq_pro::secciones(&bd, sr);
            let ys: Vec<f32> = xs.iter().map(|&x| c[..n].iter().map(|c| eq_pro::magnitud_db(c, eq_hz(x) as f64, sr as f64)).sum::<f64>() as f32).collect();
            if bd.on {
                for (s, y) in suma.iter_mut().zip(&ys) {
                    *s += y;
                }
            }
            let curva = trazo(&ys);
            let relleno = format!("{curva}L 1000 200 L 0 200 Z");
            let db_banda = p[b * POR_BANDA + 3];
            let tecla = (12.0 * (bd.freq / 440.0).log2() + 69.0).round() as i32;
            let (r, g, bl) = COLORES_EQ[b];
            BandaEq {
                activa: bd.on,
                tipo: Tipo::TODOS.iter().position(|t| *t == bd.tipo).unwrap_or(0) as i32,
                canal: bd.canal as i32,
                pendiente: bd.pendiente as i32,
                usa_ganancia: bd.tipo.usa_ganancia(),
                es_corte: bd.tipo.es_corte(),
                x: eq_x(bd.freq),
                // Los cortes, el notch y el paso banda se agarran sobre la línea de 0 dB.
                y: eq_y(if bd.tipo.usa_ganancia() { bd.gain } else { 0.0 }),
                hz: bd.freq,
                db: db_banda,
                q: bd.q,
                color: slint::Color::from_rgb_u8(r, g, bl),
                curva: curva.into(),
                relleno: relleno.into(),
                nombre: bd.tipo.nombre().into(),
                texto_hz: texto_hz(bd.freq).into(),
                texto_db: if bd.tipo.usa_ganancia() { format!("{db_banda:+.1} dB") } else { "—".into() }.into(),
                texto_q: if bd.tipo.es_corte() { format!("{} dB/oct", (bd.pendiente + 1) * 12) } else { format!("{:.2}", bd.q) }.into(),
                tecla,
                dinamica: bd.dinamica,
                nota: format!("{}{}", NOTAS[tecla.rem_euclid(12) as usize], tecla.div_euclid(12) - 1).into(),
            }
        })
        .collect();
    let comp = eq_pro::compensacion(&p, sr);
    Dispositivo {
        editor_eq: true,
        eq_bandas: ModelRc::new(VecModel::from(bandas)),
        eq_suma: trazo(&suma).into(),
        eq_analizador: p[P_ANALIZADOR].round() as i32,
        eq_auto: p[P_AUTO] >= 0.5,
        eq_escala: p[P_ESCALA],
        eq_solo: p[P_SOLO].round() as i32,
        eq_compensacion: if p[P_AUTO] >= 0.5 { format!("Auto {comp:+.1} dB") } else { String::new() }.into(),
        eq_elegida: -1,
        ..Default::default()
    }
}

/// Curva del EQ que suena ahora, con cada banda dinámica en la ganancia que le da el motor (vacía si
/// no hay bandas dinámicas). Mismo trazo que `eq_suma` (1000 × 400).
fn eq_viva(fx: &Fx) -> String {
    let p = valores_eq(fx);
    let bandas: Vec<eq_pro::Banda> = (0..BANDAS_EQ).map(|b| eq_pro::banda(&p, b)).filter(|b| b.on).collect();
    if !bandas.iter().any(|b| b.dinamica) {
        return String::new();
    }
    let sr = 48_000.0;
    let secciones: Vec<_> = (0..BANDAS_EQ)
        .map(|b| eq_pro::banda(&p, b))
        .enumerate()
        .filter(|(_, b)| b.on)
        .map(|(k, b)| {
            let g = if b.dinamica { fx.reduccion.get(k).map_or(0.0, |a| a.get()) } else { b.gain };
            eq_pro::secciones(&eq_pro::Banda { gain: g, ..b }, sr)
        })
        .collect();
    const N: usize = 240;
    let base = p[eq_pro::P_SALIDA] + eq_pro::compensacion(&p, sr);
    let mut t = String::with_capacity(N * 14);
    for k in 0..N {
        let x = k as f32 / (N - 1) as f32;
        let f = eq_hz(x) as f64;
        let y = base + secciones.iter().map(|(c, n)| c[..*n].iter().map(|c| eq_pro::magnitud_db(c, f, sr as f64)).sum::<f64>() as f32).sum::<f32>();
        t.push_str(&format!("{} {:.1} {:.1} ", if k == 0 { "M" } else { "L" }, x * 1000.0, (eq_y(y) * 400.0).clamp(-20.0, 420.0)));
    }
    t
}

/// Espectro del analizador como trazo relleno (1000 × 400): -96..+6 dB de abajo arriba.
fn eq_espectro(v: &[engine::AtomicF32], cerrado: bool) -> String {
    if v.iter().all(|a| a.get() <= -119.0) {
        return String::new();
    }
    let n = v.len();
    let mut t = String::with_capacity(n * 14 + 20);
    if cerrado {
        t.push_str(&format!("M {:.1} 400 ", eq_x(engine::frecuencia_banda(0)) * 1000.0));
    }
    for (k, a) in v.iter().enumerate() {
        let x = eq_x(engine::frecuencia_banda(k)) * 1000.0;
        let y = ((6.0 - a.get()) / 102.0 * 400.0).clamp(0.0, 400.0);
        t.push_str(&format!("{} {x:.1} {y:.1} ", if k == 0 && !cerrado { "M" } else { "L" }));
    }
    if cerrado {
        t.push_str(&format!("L {:.1} 400 Z", eq_x(engine::frecuencia_banda(n - 1)) * 1000.0));
    }
    t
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


/// Visor en vivo de la tarjeta: entrada, salida y reducción de los últimos segundos (comandos de
/// trazo en 160 × 40) y los niveles actuales. Devuelve si cambió algo.
pub fn vivo(fx: &Fx, d: &mut Dispositivo) -> bool {
    let v = &fx.vivo;
    if fx.kind == FxKind::VozLimpia {
        return voz_vivo(fx, d);
    }
    if fx.kind == FxKind::EqPro {
        // Analizador del EQ (después y, si se pidió, antes) y los medidores de entrada y salida.
        let nivel = |x: f32| ((20.0 * x.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0);
        let modo = fx.params.get(P_ANALIZADOR).map_or(3.0, |p| p.get()).round() as i32;
        let post = if modo >= 1 { eq_espectro(&fx.espectro, true) } else { String::new() };
        let pre = if modo == 3 { eq_espectro(&fx.promedio, false) } else { String::new() };
        let (ne, ns) = (nivel(v.nivel[0].get()), nivel(v.nivel[1].get()));
        let viva = eq_viva(fx);
        let cambio = d.eq_espectro.as_str() != post || d.eq_espectro_pre.as_str() != pre || d.eq_viva.as_str() != viva || (d.nivel_entrada - ne).abs() > 0.004 || (d.nivel_salida - ns).abs() > 0.004;
        if cambio {
            (d.eq_espectro, d.eq_espectro_pre, d.eq_viva) = (post.into(), pre.into(), viva.into());
            (d.nivel_entrada, d.nivel_salida) = (ne, ns);
        }
        return cambio;
    }
    let din = matches!(fx.kind, FxKind::Compressor | FxKind::Opto) && din_vivo(fx, d);
    // Pico lineal → alto (-60..0 dB de abajo arriba).
    let alto = |x: f32| 40.0 * (1.0 - ((20.0 * x.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0));
    let nivel = |x: f32| ((20.0 * x.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0);
    let (entrada, salida, reduccion) = (v.serie(&v.entrada), v.serie(&v.salida), v.serie(&v.reduccion));
    let n = entrada.len().max(1) - 1;
    let x = |k: usize| k as f32 * 160.0 / n as f32;
    let mut e = String::with_capacity(entrada.len() * 12 + 16);
    let mut s = String::with_capacity(salida.len() * 12);
    if entrada.iter().chain(&salida).any(|v| *v > 1e-4) {
        e.push_str("M 0 40 ");
        for (k, a) in entrada.iter().enumerate() {
            e.push_str(&format!("L {:.1} {:.1} ", x(k), alto(*a)));
        }
        e.push_str(&format!("L {:.1} 40 Z", x(n)));
        for (k, a) in salida.iter().enumerate() {
            s.push_str(&format!("{} {:.1} {:.1} ", if k == 0 { "M" } else { "L" }, x(k), alto(*a)));
        }
    }
    let mut r = String::new();
    if reduccion.iter().any(|v| *v > 0.1) {
        r.push_str("M 0 0 ");
        for (k, a) in reduccion.iter().enumerate() {
            r.push_str(&format!("L {:.1} {:.1} ", x(k), (a / 24.0).clamp(0.0, 1.0) * 40.0));
        }
        r.push_str(&format!("L {:.1} 0 Z", x(n)));
    }
    let (ne, ns) = (nivel(v.nivel[0].get()), nivel(v.nivel[1].get()));
    let cambio = d.vivo_entrada.as_str() != e || d.vivo_salida.as_str() != s || d.vivo_reduccion.as_str() != r || (d.nivel_entrada - ne).abs() > 0.004 || (d.nivel_salida - ns).abs() > 0.004;
    if cambio {
        (d.vivo_entrada, d.vivo_salida, d.vivo_reduccion) = (e.into(), s.into(), r.into());
        (d.nivel_entrada, d.nivel_salida) = (ne, ns);
    }
    cambio || din
}

/// Reducción de ganancia del compresor (dB, positiva).
pub fn reduccion(fx: &Fx) -> f32 {
    if matches!(fx.kind, FxKind::Compressor | FxKind::Opto) {
        fx.readout[0].get().abs()
    } else {
        0.0
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// La perilla va y vuelve al mismo valor, lineal y logarítmica.
    #[test]
    fn perilla_ida_y_vuelta() {
        for &(v, min, max) in &[
            (0.0, -15.0, 15.0),
            (1000.0, 20.0, 20000.0),
            (375.0, 10.0, 2000.0),
            (0.3, 0.0, 1.0),
        ] {
            let t = a_perilla(v, min, max);
            assert!(
                (de_perilla(t, min, max) - v).abs() < v.abs().max(1.0) * 1e-4,
                "{v} en {min}..{max}"
            );
        }
        // 1 kHz cae a dos tercios de la escala de 20 Hz a 20 kHz.
        assert!((a_perilla(632.5, 20.0, 20000.0) - 0.5).abs() < 0.01);
    }

    #[test]
    fn valores_escritos() {
        assert_eq!(texto("Graves dB", 3.0, -15.0, 15.0), "+3.0 dB");
        assert_eq!(texto("Frec. medios", 2500.0, 200.0, 8000.0), "2.50 kHz");
        assert_eq!(texto("Corte graves", 80.0, 20.0, 1000.0), "80 Hz");
        assert_eq!(texto("Ratio", 4.0, 1.0, 20.0), "4.0:1");
        assert_eq!(texto("Mezcla", 0.25, 0.0, 1.0), "25 %");
        assert_eq!(texto("Ataque ms", 5.0, 0.1, 100.0), "5.0 ms");
    }

    /// Todos los efectos del catálogo se crean y tienen una vista con sus parámetros.
    #[test]
    fn catalogo_completo() {
        let todo = catalogo();
        // QUANTUM Sync está en la lista (con los de voz) y se abre en su ventana.
        assert!(todo.iter().any(|e| matches!(e, Efecto::Herramienta("sync")) && e.detalle().starts_with("Voz")));
        for e in todo.into_iter().filter(|e| !matches!(e, Efecto::Herramienta(_))) {
            let fx = e.crear(48_000).expect("los efectos de QUANTUM siempre se crean");
            let v = vista(&fx, 48_000.0);
            assert_eq!(
                slint::Model::row_count(&v.parametros),
                fx.defs().len(),
                "{}",
                e.nombre()
            );
        }
        // La búsqueda filtra por nombre o categoría y conserva el índice del catálogo.
        let todo = catalogo();
        let filtrado = tipos(&todo, "reverb");
        assert!(!filtrado.is_empty());
        assert!(filtrado.iter().all(|t| { let e = &todo[t.indice as usize]; e.nombre().to_lowercase().contains("reverb") || e.detalle().to_lowercase().contains("reverb") }));
    }
}

// ── QUANTUM Voz Limpia ──

/// Columnas del espectrograma (unos 8 s a 30 cuadros por segundo).
const COLUMNAS: usize = 240;

thread_local! {
    /// Historia del espectrograma de cada Voz Limpia (por la dirección del efecto): por columna, el
    /// nivel de entrada y lo quitado de cada banda.
    static HISTORIA: std::cell::RefCell<std::collections::HashMap<usize, std::collections::VecDeque<Vec<(f32, f32)>>>> = Default::default();
}

/// Espectrograma, medidores y reducción por banda de la tarjeta de Voz Limpia.
fn voz_vivo(fx: &Fx, d: &mut Dispositivo) -> bool {
    let nivel = |x: f32| ((20.0 * x.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0);
    // Nivel de cada banda en dBFS aproximados (la FFT de 1024 con ventana suma unos 50 dB).
    let columna: Vec<(f32, f32)> = fx.promedio.iter().zip(&fx.reduccion).map(|(e, q)| (e.get() - 50.0, q.get())).collect();
    if columna.is_empty() {
        return false;
    }
    let bandas = columna.len();
    let filas = HISTORIA.with(|h| {
        let mut h = h.borrow_mut();
        let cola = h.entry(fx as *const Fx as usize).or_default();
        cola.push_back(columna.clone());
        while cola.len() > COLUMNAS {
            cola.pop_front();
        }
        cola.clone()
    });
    let mut img = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(COLUMNAS as u32, bandas as u32);
    let ancho = COLUMNAS;
    let vacias = COLUMNAS - filas.len();
    for (x, col) in filas.iter().enumerate() {
        for (b, &(db, quitado)) in col.iter().enumerate() {
            let y = bandas - 1 - b;
            let l = ((db + 90.0) / 90.0).clamp(0.0, 1.0);
            let q = (quitado / 24.0).clamp(0.0, 1.0);
            // Lo que queda (la voz): de oscuro a blanco azulado; lo quitado: naranja.
            let voz = l * (1.0 - q);
            let fuera = l * q;
            let r = (13.0 + voz.powf(1.4) * 200.0 + fuera * 240.0).min(255.0) as u8;
            let g = (14.0 + voz.powf(1.4) * 220.0 + fuera * 120.0).min(255.0) as u8;
            let bl = (17.0 + voz.powf(1.2) * 238.0 + fuera * 40.0).min(255.0) as u8;
            img.make_mut_slice()[y * ancho + vacias + x] = slint::Rgba8Pixel { r, g, b: bl, a: 255 };
        }
    }
    for y in 0..bandas {
        for x in 0..vacias {
            img.make_mut_slice()[y * ancho + x] = slint::Rgba8Pixel { r: 13, g: 14, b: 17, a: 255 };
        }
    }
    d.espectrograma = slint::Image::from_rgba8(img);
    // Reducción promedio de cada una de las 6 bandas de limpieza.
    let bordes = engine::voz_limpia::BORDES;
    let mut suma = [0.0f32; 6];
    let mut cuenta = [0u32; 6];
    for (k, &(_, q)) in columna.iter().enumerate() {
        let f = engine::frecuencia_banda(k);
        let b = bordes.iter().filter(|&&x| f >= x).count();
        suma[b] += q;
        cuenta[b] += 1;
    }
    let reduccion: Vec<f32> = (0..6).map(|b| suma[b] / cuenta[b].max(1) as f32).collect();
    d.voz_bandas = ModelRc::new(VecModel::from(reduccion));
    let v = &fx.vivo;
    (d.nivel_entrada, d.nivel_salida) = (nivel(v.nivel[0].get()), nivel(v.nivel[1].get()));
    true
}
