//! Efectos: catálogo para agregar, escala de las perillas, valores escritos y gráficas.
use crate::{Dispositivo, Parametro, TipoEfecto};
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
        Compressor | Limiter | Gate | DeEsser | AntiPop | Transitorios => "Dinámica",
        Delay | Reverb | Chorus | SpacePro => "Espacio",
        Drive | LoFi | TapePro => "Color",
        Phaser | Flanger | AutoPan | AutoFiltro | PuertaRitmica | FiltroDj | Desplazador
        | TapeStop => "Modulación",
        Tune | VozAlFrente | Afinador | VocalPro => "Voz",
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
}

impl Efecto {
    pub fn nombre(&self) -> String {
        match self {
            Self::Interno(k) => k.name().to_string(),
            Self::Vst3(i) => i.nombre.clone(),
            Self::Vst2(i) => i.nombre.clone(),
            Self::Lv2(i) => i.nombre.clone(),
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
        }
    }
    /// Abre el efecto o el plugin.
    pub fn crear(&self, sr: u32) -> Result<Fx, String> {
        match self {
            Self::Interno(k) => Ok(Fx::new(*k, sr)),
            Self::Vst3(i) => Fx::vst3(i, sr).map_err(|e| format!("{e:#}")),
            Self::Vst2(i) => Fx::vst2(i, sr).map_err(|e| format!("{e:#}")),
            Self::Lv2(i) => Fx::lv2(i, sr).ok_or_else(|| "el plugin no se pudo abrir".to_string()),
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
        vivo: true,
        ..Default::default()
    }
}

/// Visor en vivo de la tarjeta: entrada, salida y reducción de los últimos segundos (comandos de
/// trazo en 160 × 40) y los niveles actuales. Devuelve si cambió algo.
pub fn vivo(fx: &Fx, d: &mut Dispositivo) -> bool {
    let v = &fx.vivo;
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
    cambio
}

/// Reducción de ganancia del compresor (dB, positiva).
pub fn reduccion(fx: &Fx) -> f32 {
    if fx.kind == FxKind::Compressor {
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
        for e in catalogo() {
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
