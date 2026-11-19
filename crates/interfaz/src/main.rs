//! Interfaz nueva de QUANTUM DAW con Slint, conectada al motor de audio real.
//!
//! Uso: `quantum-nuevo [ARCHIVO_DE_AUDIO…]`. Sin archivos, abre una demo sintetizada de seis pistas.
//! La biblioteca agrega pistas desde archivos de audio; el arreglo, el mixer y la barra de transporte
//! mueven el motor en vivo, y los medidores leen el nivel real de cada canal.
mod afinar;
mod arranque;
mod asistente;
mod cancion;
mod captura;
mod controles;
mod masterizacion;
mod sync_voces;
mod flotantes;
mod dialogo;
mod efectos;
mod entradas;
mod espectro;
mod globales;
mod grabacion;
mod historial;
mod importar;
mod inspector;
mod midi;
mod mixer_fx;
mod navegador;
mod plugins;
mod secciones;
mod seleccion;
mod separar;
mod tono;
mod puente;

use engine::{
    AudioBuf, AudioConfig, Clip, Engine, Fx, FxKind, Node, Note, Params, Sampler, Source, Synth,
    fader_gain, fader_pos,
};
use slint::{Color, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
    time::{Duration, Instant},
};

slint::include_modules!();
// La lógica sin interfaz vive en el núcleo (la comparte la interfaz de GTK).
use nucleo::{biblioteca, clasicos, demo, informe, intercambio, librerias, midi_archivo, presets, proyecto};

/// Colores de pista: apagados (como cinta de rotulación de consola) pero bien distintos entre sí.
const COLORES: [u32; 10] = [
    0xB4555C, 0xC0883F, 0x6A9C62, 0x4C8FA6, 0x7B70AE, 0xA06A88, 0xB07A50, 0x5B80B4, 0x8C9A52,
    0x4E978C,
];
/// Tempo y métrica de la demo (y por ahora de toda canción).
/// Tempo y métrica de la canción (se cambian desde la barra; los lee también el reloj).
static TEMPO: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x42F0_0000); // 120.0
static METRICA: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(2);
/// Métricas que se pueden elegir: (tiempos, unidad).
const METRICAS: [(u32, u32); 6] = [(2, 4), (3, 4), (4, 4), (5, 4), (6, 8), (12, 8)];

/// Tempo en negras por minuto.
/// Hora local «hh:mm» (para los avisos).
fn chrono_hora() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    // Desfase de la zona horaria del sistema (TZ o /etc/localtime no se leen: se usa `date`).
    let desfase = std::process::Command::new("date").arg("+%z").output().ok().and_then(|o| {
        let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
        let signo = if s.starts_with('-') { -1 } else { 1 };
        let n: i64 = s.trim_start_matches(['+', '-']).parse().ok()?;
        Some(signo * ((n / 100) * 3600 + (n % 100) * 60))
    });
    let l = t + desfase.unwrap_or(0);
    format!("{:02}:{:02}", (l / 3600).rem_euclid(24), (l / 60).rem_euclid(60))
}

fn bpm() -> f32 {
    f32::from_bits(TEMPO.load(Relaxed))
}

fn fijar_bpm(v: f32) {
    TEMPO.store(v.clamp(20.0, 300.0).to_bits(), Relaxed);
}

/// Métrica actual: (tiempos, unidad).
fn metrica() -> (u32, u32) {
    METRICAS[METRICA.load(Relaxed).min(METRICAS.len() - 1)]
}

/// Negras por compás (6/8 = 3, 12/8 = 6).
fn negras_compas() -> u32 {
    let (n, u) = metrica();
    (n * 4 / u).max(1)
}

fn color(c: u32) -> Color {
    Color::from_rgb_u8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn db(lineal: f32) -> f32 {
    if lineal <= 1e-6 {
        -120.0
    } else {
        20.0 * lineal.log10()
    }
}

fn texto_db(lineal: f32) -> SharedString {
    match db(lineal) {
        d if d <= -60.0 => "-∞".into(),
        d if d.abs() < 0.05 => "0.0".into(),
        d => format!("{d:+.1}").into(),
    }
}

/// Audio decodificado en otro hilo (el error ya escrito, para cruzar entre hilos).
type Decodificado = Result<Vec<[f32; 2]>, String>;

/// Tempo escrito para la barra («120» o «92.5»).
fn texto_tempo() -> String {
    let v = bpm();
    if (v - v.round()).abs() < 0.05 {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

/// Avisos de la importación de proyectos, que hace la copia en otro hilo.
enum Importacion {
    Progreso(String),
    /// Terminó de copiar varias canciones: cuántas y los errores.
    Listo(usize, Vec<String>),
    /// Una canción copiada, para abrirla.
    Abrir(PathBuf),
    Error(String),
}

/// Segundos de un compás.
fn compas_s() -> f32 {
    60.0 / bpm() * negras_compas() as f32
}

/// Una pista: sus parámetros (compartidos con el hilo de audio) y sus regiones.
#[derive(Clone)]
struct Pista {
    /// Envíos (pista destino, ganancia lineal, después del fader), salida a un bus (o al master)
    /// y si es una pista bus.
    envios: Vec<(usize, f32)>,
    salida: Option<usize>,
    bus: bool,
    nombre: String,
    color: u32,
    params: Arc<Params>,
    clips: Vec<Clip>,
    fx: Vec<Arc<Fx>>,
    tipo: TipoPista,
    /// Alto en el arreglo (píxeles) y si está entre las pistas elegidas.
    alto: f32,
    marcada: bool,
    /// Instrumento de una pista de instrumento: sintetizador o librería (sampler SFZ).
    synth: Option<Arc<Synth>>,
    sampler: Option<Arc<Sampler>>,
    /// Instrumento de un plugin LV2 (tiene prioridad sobre el sampler y el sintetizador).
    plugin: Option<Arc<Fx>>,
    /// Librería cargada (id del catálogo) y la pista tal como se abrió de disco (para no perder
    /// al guardar lo que esta interfaz todavía no edita).
    libreria: Option<String>,
    original: Option<project::TrackState>,
    /// Automatización (frame, valor): volumen como posición del fader 0..1 y panorama -1..1; si está
    /// a la vista y cuál se edita (0 volumen, 1 panorama).
    vol_auto: Vec<(u64, f32)>,
    pan_auto: Vec<(u64, f32)>,
    /// Curva de tono (frames, 0..1 = −12..+12 semitonos): cambia el tono de sus regiones de audio.
    tono_auto: Vec<(u64, f32)>,
    auto_visible: bool,
    auto_param: u8,
    /// Automatización apagada (modo Off): los puntos quedan pero no mueven nada.
    auto_apagada: bool,
    /// Automatización en «Escribir»: mientras suena, el volumen (y el panorama) quedan como puntos.
    auto_escribir: bool,
    /// Entrada de la interfaz que graba y escucha (pistas de audio) y teclado MIDI que la toca
    /// (pistas de instrumento; `None`: todos).
    entrada: entradas::EntradaAudio,
    teclado: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TipoPista {
    Audio,
    Instrumento,
    Video,
}

/// Alto de una pista nueva y límites al cambiarlo con Ctrl+rueda.
const ALTO_PISTA: f32 = 92.0;
const ALTO_MIN: f32 = 40.0;
const ALTO_MAX: f32 = 320.0;

impl Pista {
    fn nueva(nombre: String, color: u32, tipo: TipoPista, clips: Vec<Clip>) -> Self {
        let synth = (tipo == TipoPista::Instrumento).then(|| Arc::new(Synth::default()));
        Self {
            envios: vec![],
            salida: None,
            bus: false,
            nombre,
            color,
            params: Arc::new(Params::default()),
            clips,
            fx: vec![],
            tipo,
            alto: ALTO_PISTA,
            marcada: false,
            synth,
            sampler: None,
            plugin: None,
            libreria: None,
            original: None,
            vol_auto: vec![],
            pan_auto: vec![],
            tono_auto: vec![],
            auto_visible: false,
            auto_apagada: false,
            auto_escribir: false,
            auto_param: 0,
            entrada: entradas::EntradaAudio::Estereo(0),
            teclado: None,
        }
    }
}

fn nodo(p: &Pista, canales_entrada: usize, puerto: Option<u8>) -> Node {
    Node {
        params: p.params.clone(),
        clips: p.clips.clone(),
        fx: p.fx.clone(),
        // Plugin LV2, si no librería (sampler), si no el sintetizador.
        synth: if p.sampler.is_some() || p.plugin.is_some() {
            None
        } else {
            p.synth.clone()
        },
        sampler: if p.plugin.is_some() {
            None
        } else {
            p.sampler.clone()
        },
        plugin: p.plugin.clone(),
        // Las pistas de audio escuchan la entrada de la interfaz (monitoreo y grabación).
        input: if p.tipo == TipoPista::Audio {
            p.entrada.canales(canales_entrada)
        } else {
            None
        },
        midi_puerto: if p.tipo == TipoPista::Instrumento { puerto } else { None },
        vol_auto: p.vol_auto.clone(),
        pan_auto: p.pan_auto.clone(),
        gain_auto: vec![],
        // Envíos y, si sale a un bus, un envío más a 0 dB en lugar del master.
        sends: p.envios.iter().copied().chain(p.salida.map(|b| (b, 1.0))).collect(),
        to_master: p.salida.is_none(),
        bus: p.bus,
        click: false,
        recv: Node::recv_buffer(),
        salida: Node::recv_buffer(),
        salidas: None,
    }
}

/// Ancho máximo de la imagen de una onda (más allá se estira; el detalle ya es de muestras).
const ONDA_MAX: usize = 8192;

/// Forma de onda de un tramo del audio como imagen de `ancho` × `alto` píxeles: una raya vertical
/// por columna, del mínimo al máximo de esa parte del audio, con los bordes suavizados. Es blanca:
/// la interfaz le pone el color de la pista. `altura` agranda (o achica) la onda en el alto.
///
/// Una imagen se dibuja copiándola, casi sin costo; un trazado de miles de puntos (como era antes)
/// la tarjeta de video lo vuelve a procesar en cada cuadro.
fn onda(
    buf: &AudioBuf,
    offset: u64,
    largo: u64,
    ancho: f32,
    alto: f32,
    altura: f32,
) -> slint::SharedPixelBuffer<slint::Rgba8Pixel> {
    let a = (offset as usize).min(buf.frames.len());
    let b = ((offset + largo) as usize).min(buf.frames.len());
    let tramo = &buf.frames[a..b];
    let (w, h) = ((ancho.ceil() as usize).clamp(1, ONDA_MAX), (alto.ceil() as usize).clamp(1, 2048));
    let mut img = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w as u32, h as u32);
    if tramo.is_empty() || ancho < 1.0 || alto < 1.0 {
        return img;
    }
    let paso = tramo.len() as f64 / w as f64;
    let (medio, amp) = (h as f32 / 2.0, h as f32 / 2.0 * 0.98);
    let pixeles = img.make_mut_slice();
    for x in 0..w {
        let i = ((x as f64 * paso) as usize).min(tramo.len() - 1);
        let j = (((x + 1) as f64 * paso) as usize).max(i + 1).min(tramo.len());
        // Muchas muestras por columna: se saltea para no recorrer millones (el pico casi no cambia).
        let salto = ((j - i) / 64).max(1);
        let (mut mx, mut mn) = (f32::MIN, f32::MAX);
        for f in tramo[i..j].iter().step_by(salto) {
            let v = (f[0] + f[1]) * 0.5;
            mx = mx.max(v);
            mn = mn.min(v);
        }
        // De arriba (y0) a abajo (y1), al menos un píxel de alto (el silencio se ve como una línea).
        let y0 = medio - (mx * altura).clamp(-1.0, 1.0) * amp;
        let y1 = (medio - (mn * altura).clamp(-1.0, 1.0) * amp).max(y0 + 1.0);
        let (desde, hasta) = (y0.floor().max(0.0) as usize, (y1.ceil() as usize).min(h));
        for y in desde..hasta {
            // Cuánto del píxel cubre la raya (bordes suaves).
            let cubre = ((y as f32 + 1.0).min(y1) - (y as f32).max(y0)).clamp(0.0, 1.0);
            pixeles[y * w + x] = slint::Rgba8Pixel { r: 255, g: 255, b: 255, a: (cubre * 255.0) as u8 };
        }
    }
    img
}

/// Todo lo que la interfaz muestra y edita.
/// Pone en `nuevo` la lista de perillas de `viejo` con los valores nuevos, en su lugar (con una lista
/// nueva Slint rearmaría las perillas y cortaría el arrastre de la que se está moviendo), y conserva
/// el visor en vivo.
fn conservar_perillas(viejo: Dispositivo, nuevo: &mut Dispositivo) {
    if viejo.parametros.row_count() != nuevo.parametros.row_count() {
        return;
    }
    for k in 0..nuevo.parametros.row_count() {
        if let Some(p) = nuevo.parametros.row_data(k)
            && viejo.parametros.row_data(k).as_ref() != Some(&p)
        {
            viejo.parametros.set_row_data(k, p);
        }
    }
    nuevo.parametros = viejo.parametros;
    // Las bandas del EQ, igual: su punto se está arrastrando.
    if viejo.eq_bandas.row_count() == nuevo.eq_bandas.row_count() && nuevo.eq_bandas.row_count() > 0 {
        for k in 0..nuevo.eq_bandas.row_count() {
            if let Some(b) = nuevo.eq_bandas.row_data(k)
                && viejo.eq_bandas.row_data(k).as_ref() != Some(&b)
            {
                viejo.eq_bandas.set_row_data(k, b);
            }
        }
        nuevo.eq_bandas = viejo.eq_bandas;
    }
    (nuevo.eq_espectro, nuevo.eq_espectro_pre) = (viejo.eq_espectro, viejo.eq_espectro_pre);
    (nuevo.espectrograma, nuevo.voz_bandas) = (viejo.espectrograma, viejo.voz_bandas);
    (nuevo.vivo_entrada, nuevo.vivo_salida, nuevo.vivo_reduccion) = (viejo.vivo_entrada, viejo.vivo_salida, viejo.vivo_reduccion);
    (nuevo.nivel_entrada, nuevo.nivel_salida) = (viejo.nivel_entrada, viejo.nivel_salida);
}

/// Lo que se escribe en el cuadro de texto.
#[derive(Clone, Copy)]
enum Pedido {
    /// Un acorde nuevo en ese tiempo.
    AcordeNuevo(f64),
    /// Cambiar el nombre del acorde.
    Acorde(usize),
    /// El tempo desde ese compás.
    Tempo(u32),
    /// El tempo de la canción (el del compás 1, en la barra de arriba).
    TempoCancion,
    /// El nombre de esa pista.
    NombrePista(usize),
    /// Una sección nueva en ese tiempo, o el nombre de la sección.
    SeccionNueva(f64),
    Seccion(usize),
}

struct Estado {
    motor: Arc<Engine>,
    pistas: Vec<Pista>,
    canales: Rc<VecModel<Canal>>,
    arreglo: Rc<VecModel<PistaArreglo>>,
    niveles: Vec<f32>,
    picos: Vec<f32>,
    carpeta: PathBuf,
    entradas: Rc<VecModel<Entrada>>,
    /// Efectos del master, la pista elegida (-1 = master) y la vista de su cadena.
    master_fx: Vec<Arc<Fx>>,
    elegido: i32,
    dispositivos: Rc<VecModel<Dispositivo>>,
    catalogo: Vec<efectos::Efecto>,
    /// Lo que se escribió en la búsqueda del selector de efectos.
    filtro_efectos: String,
    /// Ventanas propias de plugins VST3 abiertas.
    ventanas: plugins::Ventanas,
    /// Los plugins encontrados ya están en el selector.
    plugins_sumados: bool,
    /// Región abierta en el editor de afinación de voz.
    afinacion: Option<afinar::Sesion>,
    espectro: Option<espectro::Sesion>,
    /// Regiones de cada pista tal como las ve el arreglo, y la región elegida (pista, región).
    regiones: Vec<Rc<VecModel<Region>>>,
    seleccion: Option<(usize, usize)>,
    /// Portapapeles: una cadena de efectos (tipo, parámetros, encendido) y una región.
    copia_cadena: Vec<CopiaFx>,
    /// Regiones copiadas: (pista relativa a la primera, región con su inicio relativo).
    copia_region: Vec<(usize, Clip)>,
    /// Otras regiones elegidas además de `seleccion` (Ctrl+clic, Mayús+clic, recuadro).
    marcadas: Vec<(usize, usize)>,
    /// Lo elegido antes de empezar un recuadro con Ctrl o Mayús (se le suma).
    marco_base: Vec<(usize, usize)>,
    /// Alto total de las pistas en el arreglo (píxeles).
    alto_total: f32,
    /// Librerías de instrumentos: su vista y las descargas en curso (índice en el catálogo).
    librerias: Rc<VecModel<Libreria>>,
    descargas: Vec<(usize, Arc<std::sync::Mutex<librerias::Descarga>>)>,
    /// Librerías esperando su turno para descargarse («Descargar todas»).
    cola: Vec<usize>,
    /// Canción abierta: su carpeta, el proyecto como se abrió, sus datos y el archivo de cada audio
    /// (por su dirección en memoria) dentro de la carpeta.
    dir: Option<PathBuf>,
    original: Option<project::Project>,
    meta: project::SongMeta,
    archivos: std::collections::HashMap<usize, String>,
    /// Ajustes de la interfaz y los que estaban al arrancar (el audio cambiado pide reiniciar).
    ajustes: proyecto::Ajustes,
    ajustes_inicio: proyecto::Ajustes,
    /// Notas elegidas de la región MIDI que se edita (mismo orden que sus notas).
    notas_elegidas: Vec<bool>,
    /// Zoom del arreglo (píxeles por segundo) y altura de la onda: de ellos sale el dibujo de cada
    /// región; si cambian, las ondas se recalculan en el próximo cuadro.
    zoom: f32,
    altura_onda: f32,
    ondas_pendientes: bool,
    /// Deshacer y rehacer.
    historial: historial::Historial,
    /// Grabación en curso: audio intercalado de la entrada (desde `rec_start`) y eventos MIDI.
    rec_audio: Vec<f32>,
    rec_midi: Vec<(u64, engine::MidiEvent)>,
    /// Vista de la toma mientras se graba: picos (mín, máx) cada 256 cuadros, cuántos cuadros ya
    /// se contaron y la región provisoria de cada pista armada (pista, fila en su modelo).
    rec_picos: Vec<(f32, f32)>,
    /// De qué teclado vino cada evento de `rec_midi` (255: de QUANTUM).
    rec_midi_origen: Vec<u8>,
    /// Teclados MIDI conectados (sus puertos, en el orden que usa el motor) y cuándo se revisó.
    midi_conexiones: engine::MidiConnections,
    midi_teclados: Vec<String>,
    midi_revisado: Instant,
    /// Último preset elegido de cada efecto (por la dirección de su `Arc`).
    presets_elegidos: std::collections::HashMap<usize, String>,
    /// Cambios de tempo: (compás desde 0, BPM); el compás 1 usa el tempo de la canción.
    tempos: Vec<(u32, f32)>,
    /// Pista de acordes.
    acordes: Vec<globales::Acorde>,
    /// Pista de arreglo: secciones (Intro, Verso, Coro…).
    secciones: Vec<secciones::Seccion>,
    /// Asistente de acordes: dónde se pone el próximo acorde y la complejidad.
    asis_t: f64,
    asis_complejidad: u32,
    /// Qué se está escribiendo en el cuadro de texto (un acorde o un tempo).
    pedido: Option<Pedido>,
    /// Cambios hechos (sube con cada paso para deshacer) y los que había al guardar o abrir: si
    /// son distintos, hay algo sin guardar.
    cambios: u64,
    guardado: u64,
    /// Se pidió guardar antes de cerrar: al terminar de guardar, QUANTUM se cierra.
    cerrar_al_guardar: bool,
    /// Último guardado automático.
    autoguardado: Instant,
    /// Sube con cada cambio de acordes o tempo: el temporizador vuelve a mostrar las pistas globales.
    globales_version: u64,
    /// Banda elegida en el editor de cada QUANTUM EQ (por la dirección de su `Arc`).
    eq_elegidas: std::collections::HashMap<usize, i32>,
    /// Efecto de la vista previa del panel lateral: se puede probar y ajustar antes de agregarlo.
    fx_previa: Option<(usize, Arc<Fx>)>,
    rec_contados: usize,
    rec_vista: Vec<(usize, usize)>,
    /// Cambios en vivo (arrastres): el grafo de audio y las ondas tocadas se rehacen una vez por
    /// cuadro, no en cada movimiento del mouse.
    grafo_pendiente: bool,
    /// Archivos elegidos para importar, mientras se elige cómo repartirlos.
    importar_rutas: Vec<PathBuf>,
    /// Escucha del navegador de archivos: lo que suena y el último archivo pedido.
    previa: Option<navegador::Previa>,
    previa_pedida: String,
    ondas_region: Vec<(usize, usize)>,
    /// Regiones que se están procesando con la curva de tono (por su clave).
    tono_en_curso: Vec<u64>,
    /// Controles MIDI asignados (número de control, destino: «vol:3», «pan:-1», «fx:2:0:1»), el
    /// destino que se está aprendiendo, lo que se escribe de automatización y el último punto del lápiz.
    controles_midi: Vec<(u8, String)>,
    /// Masterización: canciones, cadena de master (elegido = -2), la canción elegida, el objetivo de
    /// entrega, el historial de sonoridad y el canal de los hilos (ver `masterizacion.rs`).
    master: Vec<masterizacion::Cancion>,
    master_cadena: Vec<Arc<Fx>>,
    master_elegida: usize,
    master_objetivo: usize,
    master_historia: Vec<f32>,
    master_cuenta: u32,
    master_tx: mpsc::Sender<masterizacion::Aviso>,
    master_rx: mpsc::Receiver<masterizacion::Aviso>,
    /// QUANTUM Sync (igualar voces): guía, pistas marcadas, ajustes y el canal de su hilo.
    sync_guia: Option<usize>,
    sync_marcadas: Vec<bool>,
    /// Pista que se mira en la ventana, sus ondas y la parte visible (0..1).
    sync_ver: Option<usize>,
    sync_vista: Option<sync_voces::Vista>,
    sync_zoom: (f32, f32),
    /// Qué se iguala: 0 toda la pista, 1 la parte marcada (`sync_marca`, frames), 2 el loop.
    sync_alcance: i32,
    /// Ventana propia de QUANTUM Sync, la escucha (carril, desde dónde) y si suena con la guía.
    sync_win: Option<VentanaSync>,
    sync_escucha: i32,
    sync_escucha_inicio: usize,
    sync_con_guia: bool,
    /// Plugins abiertos en su propia ventana.
    flotantes: Vec<(Arc<Fx>, VentanaPlugin)>,
    sync_marca: Option<(u64, u64)>,
    sync_ajustes: engine::igualar::Ajustes,
    sync_tx: mpsc::Sender<sync_voces::Aviso>,
    sync_rx: mpsc::Receiver<sync_voces::Aviso>,
    aprendiendo: Option<String>,
    escritura: std::collections::HashMap<String, controles::Escritura>,
    lapiz: Option<u64>,
    /// Separación con IA en curso: su aviso para cancelarla.
    sep_cancelar: Option<Arc<std::sync::atomic::AtomicBool>>,
    /// Notas del piano roll (se actualizan en su lugar para no cortar el arrastre).
    roll_modelo: Rc<VecModel<NotaRoll>>,
}

/// Descargas de librerías a la vez.
const DESCARGAS_A_LA_VEZ: usize = 3;

impl Estado {
    /// Empieza la descarga de la librería `k` (si no está instalada ni bajándose ya).
    fn empezar_descarga(&mut self, k: usize) {
        let p = &librerias::CATALOGO[k];
        if librerias::instalada(p.id) || self.descargas.iter().any(|d| d.0 == k) {
            return;
        }
        self.descargas.push((k, librerias::instalar(p)));
        if let Some(mut v) = self.librerias.row_data(k) {
            (v.estado, v.progreso) = (1, 0.0);
            self.librerias.set_row_data(k, v);
        }
    }

    /// «12 de 51 instaladas · 3 descargando · faltan 9,8 GB».
    fn resumen_librerias(&self) -> (String, bool) {
        let total = librerias::CATALOGO.len();
        let estados: Vec<i32> = (0..total)
            .map(|k| self.librerias.row_data(k).map_or(0, |v| v.estado))
            .collect();
        let instaladas = estados.iter().filter(|&&e| e == 2).count();
        let bajando = self.descargas.len() + self.cola.len();
        let faltan: u64 = librerias::CATALOGO
            .iter()
            .zip(&estados)
            .filter(|(_, e)| **e != 2)
            .map(|(p, _)| p.bytes)
            .sum();
        let mut s = format!("{instaladas} de {total} instaladas");
        if bajando > 0 {
            s += &format!(" · {bajando} en descarga");
        }
        if faltan > 0 {
            s += &format!(" · faltan {}", librerias::tamano(faltan));
        }
        (s, instaladas < total && bajando == 0)
    }
}

/// Vista de una librería del catálogo.
fn libreria_vista(k: usize) -> Libreria {
    let p = &librerias::CATALOGO[k];
    let detalle = format!(
        "{} — {} · {} · {}",
        p.descripcion,
        p.autor,
        librerias::tamano(p.bytes),
        p.licencia
    );
    Libreria {
        nombre: p.nombre.into(),
        detalle: detalle.into(),
        credito: p.credito.into(),
        categoria: p.categoria.into(),
        estado: if librerias::instalada(p.id) { 2 } else { 0 },
        progreso: 0.0,
    }
}

/// Un efecto copiado: su tipo (o la clave del plugin), sus parámetros, si estaba encendido y el
/// estado interno del plugin.
#[derive(Clone)]
pub struct CopiaFx {
    kind: FxKind,
    /// «lv2:…», «vst3:…» o «vst2:…» si es un plugin; vacío si es un efecto de QUANTUM.
    clave: String,
    params: Vec<f32>,
    activo: bool,
    estado: String,
}

impl CopiaFx {
    pub fn de(f: &Fx) -> Self {
        Self {
            kind: f.kind,
            clave: if f.kind == FxKind::Externo { f.clave() } else { String::new() },
            params: f.params.iter().map(|p| p.get()).collect(),
            activo: !f.bypass.load(Relaxed),
            estado: cancion::estado_plugin(f),
        }
    }

    /// Un efecto nuevo con los mismos valores (None si el plugin ya no se puede abrir).
    pub fn crear(&self, sr: u32) -> Option<Arc<Fx>> {
        let f = if self.clave.is_empty() { Fx::new(self.kind, sr) } else { Fx::desde_clave(&self.clave, sr)? };
        // Primero el estado interno del plugin y después los valores de las perillas (mandan).
        cancion::restaurar_plugin(&f, &self.estado);
        for (p, v) in f.params.iter().zip(&self.params) {
            p.set(*v);
        }
        f.bypass.store(!self.activo, Relaxed);
        Some(Arc::new(f))
    }
}

/// Vista de una región para el arreglo.
/// Vista de una región. `zoom` (píxeles por segundo) da el detalle de la onda y `altura` su amplitud.
fn region_vista(
    clip: &Clip,
    sr: f32,
    elegida: bool,
    zoom: f32,
    altura: f32,
    alto_carril: f32,
) -> Region {
    // Cuerpo de la región en píxeles (sin el título): los trazados se hacen a esa medida.
    let (ancho, alto) = (
        (clip.len as f32 / sr * zoom).max(4.0),
        (alto_carril - 9.0 - 17.0).max(4.0),
    );
    let fundidos = (clip.fade_in as f32 / sr, clip.fade_out as f32 / sr);
    let ganancia = 20.0 * clip.gain.max(1e-6).log10();
    if let Some(notas) = clip.notes() {
        // Las notas se ubican desde el inicio visible de la región (el origen menos el recorte).
        let visibles: Vec<Note> = notas
            .iter()
            .map(|n| Note {
                start: n.start.saturating_sub(clip.offset),
                ..*n
            })
            .collect();
        let nombre = format!(
            "MIDI · {} {}",
            notas.len(),
            if notas.len() == 1 { "nota" } else { "notas" }
        );
        return Region {
            inicio: clip.start as f32 / sr,
            largo: clip.len as f32 / sr,
            nombre: nombre.into(),
            onda: midi::vista_previa(&visibles, clip.len, ancho, alto).into(),
            imagen: slint::Image::default(),
            elegida,
            midi: true,
            fundido_entrada: fundidos.0,
            fundido_salida: fundidos.1,
            ganancia,
        };
    }
    let (nombre, imagen) = match clip.buf() {
        // El nombre sin carpeta ni extensión («Audio Files/Bombo.wav» → «Bombo»).
        Some(b) => (
            Path::new(&b.file)
                .file_stem()
                .map_or_else(|| b.file.clone(), |n| n.to_string_lossy().to_string()),
            slint::Image::from_rgba8(onda(b, clip.offset, clip.len, ancho, alto, altura * clip.gain)),
        ),
        None => (String::new(), slint::Image::default()),
    };
    Region {
        inicio: clip.start as f32 / sr,
        largo: clip.len as f32 / sr,
        nombre: nombre.into(),
        onda: SharedString::new(),
        imagen,
        elegida,
        midi: false,
        fundido_entrada: fundidos.0,
        fundido_salida: fundidos.1,
        ganancia,
    }
}

impl Estado {
    fn sr(&self) -> f32 {
        self.motor.sample_rate as f32
    }

    /// Largo de la canción en segundos (lo que termina más tarde).
    fn total(&self) -> f32 {
        let fin = self
            .pistas
            .iter()
            .flat_map(|p| &p.clips)
            .map(|c| c.end())
            .max()
            .unwrap_or(0);
        fin as f32 / self.sr()
    }

    fn canal(&self, k: usize) -> Canal {
        let p = &self.pistas[k];
        let solo = self.pistas.iter().any(|o| o.params.solo.load(Relaxed));
        let mut c = self.canales.row_data(k).unwrap_or_default();
        let gain = p.params.gain.get();
        c.nombre = p.nombre.clone().into();
        c.color = color(p.color);
        c.fader = fader_pos(gain);
        c.db = texto_db(gain);
        c.pan = p.params.pan.get();
        c.mute = p.params.mute.load(Relaxed);
        c.solo = p.params.solo.load(Relaxed);
        c.grabar = p.params.arm.load(Relaxed);
        c.monitor = p.params.monitor.load(Relaxed);
        c.audible = !solo || c.solo;
        c.efectos = ModelRc::new(VecModel::from(
            p.fx.iter()
                .map(|f| SharedString::from(f.nombre()))
                .collect::<Vec<_>>(),
        ));
        mixer_fx::poner_inserts(&mut c.inserts, &p.fx);
        c.entrada = self.etiqueta_entrada(k).into();
        c.entrada_corta = self.etiqueta_entrada(k).replace("Entradas ", "Ent ").replace("Entrada ", "Ent ").replace("Sin entrada", "Sin ent.").replace("Todos los teclados", "Todos").into();
        c.tipo = match p.tipo {
            TipoPista::Audio => 0,
            TipoPista::Instrumento => 1,
            TipoPista::Video => 2,
        };
        c.es_bus = p.bus;
        c.salida = match p.salida.and_then(|b| self.pistas.get(b)) {
            Some(b) => b.nombre.as_str().into(),
            None => "Master".into(),
        };
        c.envios = ModelRc::new(VecModel::from(
            p.envios
                .iter()
                .map(|&(d, g)| EnvioVista {
                    destino: self.pistas.get(d).map_or("?".into(), |x| x.nombre.as_str().into()),
                    nivel: fader_pos(g),
                    db: texto_db(g),
                })
                .collect::<Vec<_>>(),
        ));
        c
    }

    /// Acomoda las pistas una debajo de otra según su alto; guarda y devuelve el alto total.
    fn acomodar(&mut self) -> f32 {
        let mut y = 0.0;
        let sr = self.sr();
        let largo = self.total() + compas_s() * 8.0;
        for (i, p) in self.pistas.iter().enumerate() {
            if let Some(mut fila) = self.arreglo.row_data(i) {
                (fila.y, fila.alto, fila.marcada) = (y, p.alto, p.marcada);
                // Automatización: puntos en 0..1 (el panorama de -1..1 pasa a 0..1) y la curva.
                let puntos: Vec<PuntoAuto> = self
                    .auto_de(p)
                    .iter()
                    .map(|&(f, v)| PuntoAuto {
                        t: f as f32 / sr,
                        v: if p.auto_param == 1 {
                            (v + 1.0) / 2.0
                        } else {
                            v
                        },
                    })
                    .collect();
                let ancho = puntos
                    .last()
                    .map_or(largo, |u| u.t.max(largo) + compas_s() * 4.0);
                // La curva en píxeles del carril (ancho del zoom actual, alto de la pista).
                let (zx, h) = (self.zoom, p.alto);
                let mut trazo = String::new();
                if let Some(primero) = puntos.first() {
                    trazo = format!("M 0 {:.1}", (1.0 - primero.v) * h);
                    for q in &puntos {
                        trazo += &format!(" L {:.1} {:.1}", q.t * zx, (1.0 - q.v) * h);
                    }
                    trazo += &format!(
                        " L {:.1} {:.1}",
                        ancho * zx,
                        (1.0 - puntos.last().map_or(0.0, |u| u.v)) * h
                    );
                }
                (fila.auto_visible, fila.auto_param, fila.auto_ancho) =
                    (p.auto_visible, p.auto_param as i32, ancho);
                fila.auto_puntos = ModelRc::new(VecModel::from(puntos));
                fila.auto_trazo = trazo.into();
                self.arreglo.set_row_data(i, fila);
            }
            y += p.alto;
        }
        self.alto_total = y;
        y
    }

    /// Elige pistas: 0 solo `i`, 1 suma o quita `i` (Ctrl), 2 el rango desde la elegida (Mayús).
    fn elegir_pistas(&mut self, i: usize, modo: i32) {
        if i >= self.pistas.len() {
            return;
        }
        match modo {
            1 => {
                // Al sumar la primera, la que ya estaba elegida entra también.
                if !self.pistas.iter().any(|p| p.marcada)
                    && let Some(p) = usize::try_from(self.elegido)
                        .ok()
                        .and_then(|e| self.pistas.get_mut(e))
                {
                    p.marcada = true;
                }
                self.pistas[i].marcada = !self.pistas[i].marcada;
            }
            2 => {
                let desde = usize::try_from(self.elegido)
                    .unwrap_or(i)
                    .min(self.pistas.len() - 1);
                let (a, b) = (desde.min(i), desde.max(i));
                for (k, p) in self.pistas.iter_mut().enumerate() {
                    p.marcada = (a..=b).contains(&k);
                }
            }
            _ => {
                self.pistas.iter_mut().for_each(|p| p.marcada = false);
                self.elegido = i as i32;
            }
        }
    }

    /// Cambia el alto de la pista `i` o, si está entre las elegidas, de todas las elegidas.
    fn cambiar_alto(&mut self, i: usize, direccion: i32) -> usize {
        let todas = self.pistas.get(i).is_some_and(|p| p.marcada);
        let factor = if direccion > 0 { 1.18 } else { 1.0 / 1.18 };
        let mut n = 0;
        for (k, p) in self.pistas.iter_mut().enumerate() {
            if (todas && p.marcada) || (!todas && k == i) {
                p.alto = (p.alto * factor).clamp(ALTO_MIN, ALTO_MAX);
                n += 1;
            }
        }
        n
    }

    /// Vuelve a armar las regiones de la pista `i` (tras cortar, duplicar, borrar o elegir).
    fn refrescar_pista(&self, i: usize) {
        let (Some(p), Some(m)) = (self.pistas.get(i), self.regiones.get(i)) else {
            return;
        };
        let sr = self.sr();
        m.set_vec(
            p.clips
                .iter()
                .enumerate()
                .map(|(j, c)| {
                    region_vista(
                        c,
                        sr,
                        self.elegida(i, j),
                        self.zoom,
                        self.altura_onda,
                        p.alto,
                    )
                })
                .collect::<Vec<_>>(),
        );
    }

    /// Actualiza una sola región en su lugar (no rehace la lista: la región que se está tocando sigue
    /// viva y recibe el clic, el arrastre o el corte).
    fn refrescar_region(&self, i: usize, j: usize) {
        let (Some(p), Some(m)) = (self.pistas.get(i), self.regiones.get(i)) else {
            return;
        };
        let Some(c) = p.clips.get(j) else { return };
        if j < m.row_count() {
            m.set_row_data(
                j,
                region_vista(
                    c,
                    self.sr(),
                    self.elegida(i, j),
                    self.zoom,
                    self.altura_onda,
                    p.alto,
                ),
            );
        }
    }

    /// Cambia solo algunos datos de la vista de una región (sin recalcular su onda): para arrastres.
    fn ajustar_vista(&self, i: usize, j: usize, cambio: impl FnOnce(&mut Region)) {
        if let Some(m) = self.regiones.get(i)
            && let Some(mut v) = m.row_data(j)
        {
            cambio(&mut v);
            m.set_row_data(j, v);
        }
    }

    /// Vuelve a dibujar todas las ondas (cambió el zoom o la altura), en su lugar.
    fn refrescar_ondas(&self) {
        for (i, p) in self.pistas.iter().enumerate() {
            for j in 0..p.clips.len() {
                self.refrescar_region(i, j);
            }
        }
    }

    /// Fundido cruzado donde se juntan regiones de la pista `p`: si se solapan, cada una se funde
    /// en el tramo común; si apenas se tocan, un fundido muy corto evita el clic.
    fn fundir(&mut self, p: usize) {
        let sr = self.motor.sample_rate as u64;
        let Some(pista) = self.pistas.get_mut(p) else {
            return;
        };
        let elegida = self
            .seleccion
            .filter(|s| s.0 == p)
            .and_then(|s| pista.clips.get(s.1).map(|c| (c.start, c.offset, c.len)));
        let marcadas: Vec<_> = self.marcadas.iter().filter(|s| s.0 == p).filter_map(|s| pista.clips.get(s.1).map(|c| (c.start, c.offset, c.len))).collect();
        pista.clips.sort_by_key(|c| c.start);
        for k in 1..pista.clips.len() {
            let (fin_a, ini_b) = (pista.clips[k - 1].end(), pista.clips[k].start);
            let tramo = if fin_a > ini_b {
                fin_a - ini_b
            } else if ini_b - fin_a <= sr / 1000 {
                sr * 3 / 1000
            } else {
                0
            };
            if tramo > 0 {
                let a = &mut pista.clips[k - 1];
                a.fade_out = a.fade_out.max(tramo.min(a.len / 2));
                let b = &mut pista.clips[k];
                b.fade_in = b.fade_in.max(tramo.min(b.len / 2));
            }
        }
        if let Some(e) = elegida {
            self.seleccion = pista
                .clips
                .iter()
                .position(|c| (c.start, c.offset, c.len) == e)
                .map(|j| (p, j));
        }
        // Las demás elegidas de esta pista, en su lugar nuevo.
        self.marcadas.retain(|s| s.0 != p);
        for m in marcadas {
            if let Some(j) = pista.clips.iter().position(|c| (c.start, c.offset, c.len) == m) {
                self.marcadas.push((p, j));
            }
        }
        self.refrescar_pista(p);
        self.reconstruir_grafo();
    }

    /// Recorta la región desde un borde: `izquierdo` mueve su inicio a `t` segundos (el material
    /// corre con él), si no su final. Se puede recuperar lo recortado hasta donde llega el audio.
    fn recortar_region(&mut self, p: usize, r: usize, izquierdo: bool, t: f32) {
        let sr = self.sr();
        let minimo = (0.01 * sr) as u64;
        let Some(c) = self.pistas.get_mut(p).and_then(|x| x.clips.get_mut(r)) else { return };
        let total = c.buf().map(|b| b.frames.len() as u64);
        let t = (t.max(0.0) * sr) as u64;
        if izquierdo {
            // No antes del principio del material (ni del inicio de la canción).
            let desde = c.start.saturating_sub(c.offset);
            let nuevo = t.clamp(desde, c.end().saturating_sub(minimo));
            let fin = c.end();
            c.offset = (c.offset as i64 + nuevo as i64 - c.start as i64).max(0) as u64;
            c.start = nuevo;
            c.len = fin - nuevo;
        } else {
            let hasta = total.map_or(u64::MAX, |n| c.start + n.saturating_sub(c.offset));
            let fin = t.clamp(c.start + minimo, hasta);
            c.len = fin - c.start;
        }
        c.fade_in = c.fade_in.min(c.len / 2);
        c.fade_out = c.fade_out.min(c.len / 2);
        self.ondas_region.push((p, r));
        self.grafo_pendiente = true;
    }

    /// Estira (o encoge) la región en el tiempo hasta `largo` segundos, sin cambiar su tono.
    fn estirar_region(&mut self, p: usize, r: usize, largo: f32) -> anyhow::Result<()> {
        let sr = self.sr();
        let Some(c) = self.pistas.get(p).and_then(|x| x.clips.get(r)).cloned() else {
            return Ok(());
        };
        let nuevo = ((largo.max(0.01) * sr) as u64).max(1);
        let factor = nuevo as f64 / c.len.max(1) as f64;
        let escalar = |f: u64| (f as f64 * factor) as u64;
        let clip = if let Some(notas) = c.notes() {
            let ns: Vec<Note> = notas
                .iter()
                .map(|n| Note {
                    start: escalar(n.start),
                    len: escalar(n.len).max(1),
                    ..*n
                })
                .collect();
            Clip {
                offset: escalar(c.offset),
                len: nuevo,
                src: Source::Midi(Arc::new(ns)),
                ..c
            }
        } else {
            let b = c
                .buf()
                .ok_or_else(|| anyhow::anyhow!("la región no tiene audio"))?;
            let (a, z) = (
                (c.offset as usize).min(b.frames.len()),
                ((c.offset + c.len) as usize).min(b.frames.len()),
            );
            let estirado = engine::stretch(&b.frames[a..z], factor);
            let base = Path::new(&b.file)
                .file_stem()
                .map_or_else(|| b.file.clone(), |n| n.to_string_lossy().to_string());
            let nb = AudioBuf::new(format!("{base} estirado"), estirado);
            Clip {
                offset: 0,
                len: (nb.frames.len() as u64).min(nuevo),
                fade_in: escalar(c.fade_in),
                fade_out: escalar(c.fade_out),
                ..Clip {
                    start: c.start,
                    gain: c.gain,
                    ..Clip::audio(nb, c.start)
                }
            }
        };
        self.pistas[p].clips[r] = clip;
        self.refrescar_pista(p);
        self.reconstruir_grafo();
        Ok(())
    }

    /// Elige una región (o ninguna) y actualiza las pistas afectadas.
    fn elegir_region(&mut self, nueva: Option<(usize, usize)>) {
        let antes = self.seleccion;
        for (i, j) in std::mem::take(&mut self.marcadas) {
            self.refrescar_region(i, j);
        }
        self.seleccion = nueva;
        // En su lugar: si se rehiciera la lista, la región bajo el mouse se perdería su clic.
        for (i, j) in [antes, nueva].into_iter().flatten() {
            self.refrescar_region(i, j);
        }
    }

    /// Divide la región `r` de la pista `p` en el segundo `t` (si cae dentro).
    fn cortar_region(&mut self, p: usize, r: usize, t: f32) -> bool {
        let sr = self.sr();
        let Some(clip) = self.pistas.get(p).and_then(|x| x.clips.get(r)).cloned() else {
            return false;
        };
        let corte = (t.max(0.0) * sr) as u64;
        if corte <= clip.start + 64 || corte + 64 >= clip.end() {
            return false;
        }
        let izquierda = Clip {
            len: corte - clip.start,
            fade_out: 0,
            ..clip.clone()
        };
        let derecha = Clip {
            start: corte,
            offset: clip.offset + (corte - clip.start),
            len: clip.end() - corte,
            fade_in: 0,
            ..clip
        };
        let clips = &mut self.pistas[p].clips;
        clips[r] = izquierda;
        clips.insert(r + 1, derecha);
        self.seleccion = Some((p, r + 1));
        self.marcadas.clear();
        self.refrescar_pista(p);
        self.reconstruir_grafo();
        true
    }

    /// Duplica la región justo después de sí misma.
    fn duplicar_region(&mut self, p: usize, r: usize) {
        let Some(clip) = self.pistas.get(p).and_then(|x| x.clips.get(r)).cloned() else {
            return;
        };
        let copia = Clip {
            start: clip.end(),
            ..clip
        };
        self.pistas[p].clips.insert(r + 1, copia);
        self.seleccion = Some((p, r + 1));
        self.marcadas.clear();
        self.refrescar_pista(p);
        self.reconstruir_grafo();
    }

    fn borrar_region(&mut self, p: usize, r: usize) {
        if self.pistas.get(p).is_some_and(|x| r < x.clips.len()) {
            self.pistas[p].clips.remove(r);
            self.seleccion = None;
            self.marcadas.clear();
            self.refrescar_pista(p);
            self.reconstruir_grafo();
        }
    }

    fn borrar_pista(&mut self, i: usize) {
        if i >= self.pistas.len() {
            return;
        }
        self.pistas.remove(i);
        for p in &mut self.pistas {
            p.envios.retain(|e| e.0 != i);
            p.envios.iter_mut().for_each(|e| if e.0 > i { e.0 -= 1 });
            p.salida = match p.salida {
                Some(b) if b == i => None,
                Some(b) if b > i => Some(b - 1),
                otra => otra,
            };
        }
        self.remapear_controles(|k| if k == i { None } else if k > i { Some(k - 1) } else { Some(k) });
        self.regiones.remove(i);
        self.canales.remove(i);
        self.arreglo.remove(i);
        self.niveles.remove(i);
        self.picos.remove(i);
        self.seleccion = None;
        self.marcadas.clear();
        self.refrescar_canales();
        self.acomodar();
        self.reconstruir_grafo();
    }

    /// Canción vacía: sin pistas ni efectos en el master.
    fn vaciar(&mut self) {
        self.pistas.clear();
        self.regiones.clear();
        self.canales.set_vec(Vec::new());
        self.arreglo.set_vec(Vec::new());
        self.niveles = vec![0.0];
        self.picos = vec![0.0];
        self.master_fx.clear();
        self.seleccion = None;
        self.marcadas.clear();
        self.alto_total = 0.0;
        self.archivos.clear();
        self.acordes.clear();
        self.secciones.clear();
        self.tempos.clear();
        self.globales_version += 1;
        self.reconstruir_grafo();
    }

    /// Vuelve a escribir todos los canales (el solo de una pista cambia lo que suena en las demás).
    fn refrescar_canales(&self) {
        for k in 0..self.pistas.len() {
            let c = self.canal(k);
            self.canales.set_row_data(k, c);
        }
    }

    fn reconstruir_grafo(&self) {
        let ich = self.motor.in_channels;
        for p in &self.pistas {
            p.params
                .auto_read
                .store(!p.auto_apagada && !p.auto_escribir && (!p.vol_auto.is_empty() || !p.pan_auto.is_empty()), Relaxed);
        }
        self.motor.graph.store(Arc::new(
            self.pistas.iter().map(|p| nodo(p, ich, self.puerto_de(&p.teclado))).collect(),
        ));
        self.motor.master_fx.store(Arc::new(self.master_fx.clone()));
        self.master_cadena_al_motor();
    }

    /// Efectos de la pista elegida (o del master).
    fn fx_elegidos(&self) -> &[Arc<Fx>] {
        match self.elegido {
            -2 => &self.master_cadena,
            i if i < 0 => &self.master_fx,
            i => self.pistas.get(i as usize).map_or(&[][..], |p| &p.fx),
        }
    }

    fn fx_elegidos_mut(&mut self) -> Option<&mut Vec<Arc<Fx>>> {
        match self.elegido {
            -2 => Some(&mut self.master_cadena),
            i if i < 0 => Some(&mut self.master_fx),
            i => self.pistas.get_mut(i as usize).map(|p| &mut p.fx),
        }
    }

    /// Vuelve a armar las tarjetas de la cadena de la pista elegida.
    fn refrescar_dispositivos(&self) {
        self.dispositivos.set_vec(
            self.fx_elegidos()
                .iter()
                .map(|f| self.vista_de(f))
                .collect::<Vec<_>>(),
        );
    }

    /// Actualiza una sola tarjeta (al mover una perilla o encenderla). Las perillas se actualizan en
    /// su lugar: con una lista nueva, Slint rearmaría la perilla que se está arrastrando y el
    /// arrastre se cortaría.
    fn refrescar_dispositivo(&self, d: usize) {
        let Some(f) = self.fx_elegidos().get(d) else { return };
        let mut nuevo = self.vista_de(f);
        if let Some(viejo) = self.dispositivos.row_data(d) {
            conservar_perillas(viejo, &mut nuevo);
        }
        self.dispositivos.set_row_data(d, nuevo);
    }

    /// Tarjeta de un efecto de la cadena: su vista, el preset elegido y la banda elegida del EQ.
    fn vista_de(&self, f: &Arc<Fx>) -> Dispositivo {
        let mut v = efectos::vista(f, self.sr());
        v.preset = self.preset_de(f);
        if v.editor_eq {
            let activa = |k: i32| usize::try_from(k).ok().and_then(|k| v.eq_bandas.row_data(k)).is_some_and(|b| b.activa);
            v.eq_elegida = match self.eq_elegidas.get(&(Arc::as_ptr(f) as usize)) {
                Some(&k) if activa(k) => k,
                _ => (0..8).find(|&k| activa(k)).unwrap_or(-1),
            };
        }
        v
    }

    /// Último preset elegido de un efecto («» si no se eligió ninguno o se tocó después).
    fn preset_de(&self, f: &Arc<Fx>) -> SharedString {
        self.presets_elegidos.get(&(Arc::as_ptr(f) as usize)).map(SharedString::from).unwrap_or_default()
    }

    /// «3 regiones · 0:16» de la pista elegida.
    fn detalle(&self) -> String {
        let Some(p) = usize::try_from(self.elegido)
            .ok()
            .and_then(|i| self.pistas.get(i))
        else {
            return String::new();
        };
        let fin = p.clips.iter().map(|c| c.end()).max().unwrap_or(0) as f32 / self.sr();
        let n = p.clips.len();
        format!(
            "{n} {} · {}:{:02}",
            if n == 1 { "región" } else { "regiones" },
            (fin / 60.0) as u32,
            (fin % 60.0) as u32
        )
    }

    /// Agrega una pista con un audio desde el principio.
    fn agregar_pista(&mut self, nombre: String, frames: Vec<[f32; 2]>) {
        self.agregar_pista_tipo(nombre, frames, TipoPista::Audio);
    }

    /// Agrega una pista vacía de audio o de instrumento.
    /// Duplica la pista `i` justo debajo: con sus efectos, instrumento y ajustes (copias propias) y,
    /// si `con_regiones`, también sus regiones y su automatización. Devuelve el índice de la copia.
    fn duplicar_pista(&mut self, i: usize, con_regiones: bool) -> Option<usize> {
        let sr = self.motor.sample_rate;
        let p = self.pistas.get(i)?;
        let mut n = p.clone();
        let params = Params::default();
        params.gain.set(p.params.gain.get());
        params.pan.set(p.params.pan.get());
        params.mute.store(p.params.mute.load(Relaxed), Relaxed);
        params.in_gain.set(p.params.in_gain.get());
        params.invert.store(p.params.invert.load(Relaxed), Relaxed);
        params.retardo.store(p.params.retardo.load(Relaxed), Relaxed);
        params.transponer.store(p.params.transponer.load(Relaxed), Relaxed);
        params.velocidad.set(p.params.velocidad.get());
        n.params = Arc::new(params);
        n.fx = p.fx.iter().filter_map(|f| CopiaFx::de(f).crear(sr)).collect();
        n.synth = p.synth.as_ref().map(|s| Arc::new(s.copia()));
        n.sampler = p.sampler.as_ref().map(|s| Arc::new(s.copia()));
        n.plugin = p.plugin.as_ref().and_then(|f| CopiaFx::de(f).crear(sr));
        n.nombre = format!("{} (copia)", p.nombre);
        n.marcada = false;
        if !con_regiones {
            n.clips.clear();
            n.vol_auto.clear();
            n.pan_auto.clear();
        }
        self.pistas.insert(i + 1, n);
        // Lo que apuntaba a pistas de más abajo se corre un lugar.
        for q in &mut self.pistas {
            q.envios.iter_mut().for_each(|e| if e.0 > i { e.0 += 1 });
            q.salida = q.salida.map(|b| if b > i { b + 1 } else { b });
        }
        self.niveles.insert(i + 1, 0.0);
        self.picos.insert(i + 1, 0.0);
        self.remapear_controles(|k| Some(if k > i { k + 1 } else { k }));
        self.seleccion = None;
        self.marcadas.clear();
        self.rehacer_vistas();
        self.refrescar_canales();
        self.reconstruir_grafo();
        Some(i + 1)
    }

    /// El metrónomo según los ajustes guardados.
    fn aplicar_metronomo(&self) {
        let (a, m) = (&self.ajustes, &self.motor);
        m.clic_nivel.set(a.clic_nivel.unwrap_or(0.0));
        m.clic_acento.set(a.clic_acento.unwrap_or(3.0));
        m.clic_sonido.store(a.clic_sonido.unwrap_or(0) as usize, Relaxed);
        m.clic_subdivision.store(a.clic_subdivision.unwrap_or(1) as usize, Relaxed);
        m.clic_acentuar.store(a.clic_acentuar.unwrap_or(true), Relaxed);
        m.clic_solo_grabando.store(a.clic_solo_grabando.unwrap_or(false), Relaxed);
        m.clic_bateria.store((a.clic_modo == Some(1)).then(|| Arc::new(self.ritmo_metronomo())));
        m.dim_solo.store(a.dim_solo.unwrap_or(false), Relaxed);
        m.dim_db.set(a.dim_db.unwrap_or(-20.0));
    }

    /// El ritmo elegido para el metrónomo de batería (el propio si es el estilo 15).
    fn ritmo_metronomo(&self) -> engine::bateria::Ritmo {
        let a = &self.ajustes;
        let estilo = a.clic_estilo.unwrap_or(0) as usize;
        if estilo >= 15 && a.clic_propio.len() == 6 {
            let l: Vec<&str> = a.clic_propio.iter().map(String::as_str).collect();
            return engine::bateria::Ritmo::de_texto(a.clic_propio_por_tiempo.unwrap_or(4), &[l[0], l[1], l[2], l[3], l[4], l[5]]);
        }
        engine::bateria::ritmo(estilo.min(14), a.clic_variacion.unwrap_or(0) as usize)
    }

    /// Muestra los ajustes del metrónomo en su ventana.
    fn vista_metronomo(&self, w: &Ventana) {
        let a = &self.ajustes;
        w.set_met_nivel(a.clic_nivel.unwrap_or(0.0));
        w.set_met_acento(a.clic_acento.unwrap_or(3.0));
        w.set_met_sonido(a.clic_sonido.unwrap_or(0) as i32);
        w.set_met_subdivision(a.clic_subdivision.unwrap_or(1) as i32);
        w.set_met_acentuar(a.clic_acentuar.unwrap_or(true));
        w.set_met_solo_grabando(a.clic_solo_grabando.unwrap_or(false));
        w.set_met_cuenta(a.clic_cuenta.unwrap_or(0) as i32);
        w.set_met_modo(a.clic_modo.unwrap_or(0) as i32);
        w.set_met_estilo(a.clic_estilo.unwrap_or(0) as i32);
        w.set_met_variacion(a.clic_variacion.unwrap_or(0) as i32);
        w.set_met_estilos(ModelRc::new(VecModel::from(engine::bateria::estilos().into_iter().map(SharedString::from).collect::<Vec<_>>())));
        let r = self.ritmo_metronomo();
        let n = r.pasos.len();
        let pasos: Vec<i32> = (0..6).flat_map(|i| r.pasos.iter().map(move |p| p[i] as i32)).collect();
        w.set_met_n_pasos(n as i32);
        w.set_met_por_tiempo(r.por_tiempo as i32);
        w.set_met_pasos(ModelRc::new(VecModel::from(pasos)));
        w.set_dim_solo(a.dim_solo.unwrap_or(false));
        w.set_dim_db(a.dim_db.unwrap_or(-20.0));
    }

    /// Pista bus nueva (sin entrada); devuelve su índice.
    fn nueva_bus(&mut self) -> usize {
        let n = self.pistas.iter().filter(|p| p.bus).count() + 1;
        self.agregar_vacia(TipoPista::Audio);
        let i = self.pistas.len() - 1;
        let p = &mut self.pistas[i];
        p.bus = true;
        p.nombre = format!("Bus {n}");
        p.entrada = entradas::EntradaAudio::Ninguna;
        let c = self.canal(i);
        self.canales.set_row_data(i, c);
        self.reconstruir_grafo();
        i
    }

    /// Envíos desde el mixer: «agregar» al bus `k` (-1: uno nuevo), «nivel» del envío `k` (posición
    /// de fader 0..1), «quitar» el envío `k`. Devuelve el aviso.
    fn mixer_envio(&mut self, i: usize, que: &str, k: i32, v: f32) -> Option<String> {
        if i >= self.pistas.len() {
            return None;
        }
        let aviso = match que {
            "agregar" => {
                let b = if k < 0 { self.nueva_bus() } else { k as usize };
                if b == i || b >= self.pistas.len() || self.pistas[i].envios.iter().any(|e| e.0 == b) {
                    return None;
                }
                self.pistas[i].envios.push((b, 10f32.powf(-12.0 / 20.0)));
                Some(format!("«{}» envía a «{}» (sube el envío para mandar más)", self.pistas[i].nombre, self.pistas[b].nombre))
            }
            "nivel" => {
                let e = self.pistas[i].envios.get_mut(usize::try_from(k).ok()?)?;
                e.1 = fader_gain(v.clamp(0.0, 1.0));
                None
            }
            "quitar" => {
                let k = usize::try_from(k).ok().filter(|&k| k < self.pistas[i].envios.len())?;
                self.pistas[i].envios.remove(k);
                Some("Envío quitado".into())
            }
            _ => return None,
        };
        self.reconstruir_grafo();
        self.refrescar_canales();
        aviso
    }

    /// Salida de la pista `i`: el master (`b` < 0) o el bus `b`.
    fn mixer_salida(&mut self, i: usize, b: i32) -> Option<String> {
        let b = usize::try_from(b).ok().filter(|&b| b != i && b < self.pistas.len());
        // Un bus no puede salir a una pista que sale a él (se haría un lazo).
        if let Some(b) = b
            && self.pistas.get(b).is_some_and(|x| x.salida == Some(i))
        {
            return Some("No se puede: ese bus ya sale a esta pista".into());
        }
        self.pistas.get_mut(i)?.salida = b;
        self.reconstruir_grafo();
        self.refrescar_canales();
        Some(format!("«{}» sale a {}", self.pistas[i].nombre, b.map_or("Master".to_string(), |b| format!("«{}»", self.pistas[b].nombre))))
    }

    fn agregar_vacia(&mut self, tipo: TipoPista) {
        let n = self.pistas.iter().filter(|p| p.tipo == tipo).count() + 1;
        let nombre = match tipo {
            TipoPista::Instrumento => format!("Instrumento {n}"),
            TipoPista::Video => format!("Video {n}"),
            TipoPista::Audio => format!("Audio {n}"),
        };
        self.insertar_pista(Pista::nueva(
            nombre,
            COLORES[self.pistas.len() % COLORES.len()],
            tipo,
            vec![],
        ));
    }

    fn agregar_pista_tipo(&mut self, nombre: String, frames: Vec<[f32; 2]>, tipo: TipoPista) {
        let buf = AudioBuf::new(nombre.clone(), frames);
        let color = COLORES[self.pistas.len() % COLORES.len()];
        self.insertar_pista(Pista::nueva(nombre, color, tipo, vec![Clip::audio(buf, 0)]));
    }

    fn insertar_pista(&mut self, pista: Pista) {
        self.pistas.push(pista);
        self.agregar_vista(self.pistas.len() - 1);
    }

    /// Vuelve a armar todas las vistas (canales, cabeceras y regiones) desde las pistas.
    fn rehacer_vistas(&mut self) {
        self.canales.set_vec(Vec::new());
        self.arreglo.set_vec(Vec::new());
        self.regiones.clear();
        self.niveles = vec![0.0];
        self.picos = vec![0.0];
        for k in 0..self.pistas.len() {
            self.agregar_vista(k);
        }
        self.refrescar_canales();
        self.acomodar();
        self.refrescar_dispositivos();
    }

    /// Agrega al final de las vistas la pista `k` (ya está en `pistas`).
    fn agregar_vista(&mut self, k: usize) {
        let sr = self.sr();
        let pista = &self.pistas[k];
        let regiones: Vec<Region> = pista
            .clips
            .iter()
            .map(|c| region_vista(c, sr, false, self.zoom, self.altura_onda, pista.alto))
            .collect();
        self.niveles.push(0.0);
        self.picos.push(0.0);
        self.canales.push(Canal::default());
        let c = self.canal(k);
        self.canales.set_row_data(k, c);
        let regiones = Rc::new(VecModel::from(regiones));
        self.arreglo.push(PistaArreglo {
            regiones: ModelRc::from(regiones.clone()),
            ..Default::default()
        });
        self.regiones.push(regiones);
        self.acomodar();
        self.refrescar_canales();
        self.reconstruir_grafo();
    }

    fn params(&self, i: i32) -> &Params {
        if i < 0 {
            &self.motor.master
        } else {
            &self.pistas[i as usize].params
        }
    }

    fn abrir_carpeta(&mut self, carpeta: PathBuf) {
        self.entradas.set_vec(puente::lista::<_, Entrada>(biblioteca::listar(&carpeta)));
        self.carpeta = carpeta;
    }
}

impl Estado {
    /// Puntos de la automatización que se edita en la pista.
    fn auto_de<'a>(&self, p: &'a Pista) -> &'a [(u64, f32)] {
        match p.auto_param {
            1 => &p.pan_auto,
            2 => &p.tono_auto,
            _ => &p.vol_auto,
        }
    }

    /// Cambia la automatización que se edita en la pista `i` y vuelve a dibujarla.
    fn editar_auto(&mut self, i: usize, cambio: impl FnOnce(&mut Vec<(u64, f32)>)) {
        let Some(p) = self.pistas.get_mut(i) else {
            return;
        };
        let v = match p.auto_param {
            1 => &mut p.pan_auto,
            2 => &mut p.tono_auto,
            _ => &mut p.vol_auto,
        };
        cambio(v);
        v.sort_by_key(|x| x.0);
        self.acomodar();
        self.grafo_pendiente = true;
    }

    /// Frames por tiempo (negra) al tempo de la canción.
    fn fpt(&self) -> f64 {
        midi::frames_por_tiempo(self.sr(), bpm())
    }

    /// La región elegida si es MIDI: (pista, región, notas).
    fn region_midi(&self) -> Option<(usize, usize, Arc<Vec<Note>>)> {
        let (p, r) = self.seleccion?;
        let n = self.pistas.get(p)?.clips.get(r)?.notes()?.clone();
        Some((p, r, n))
    }

    /// Cambia las notas de la región MIDI elegida; la región se alarga (al compás) si las notas se
    /// salen de ella. Devuelve falso si no hay región MIDI elegida.
    fn editar_notas(
        &mut self,
        cambio: impl FnOnce(&mut Vec<Note>, &mut Vec<bool>, f64, u64),
    ) -> bool {
        let ordenar = self.historial_sin_gesto();
        self.editar_notas_con(ordenar, cambio)
    }

    /// Si no hay un arrastre en curso (mientras se arrastra, las notas no se reordenan: la que está
    /// bajo el mouse debe seguir siendo la misma).
    fn historial_sin_gesto(&self) -> bool {
        !self.historial.hay_gesto()
    }

    fn editar_notas_con(
        &mut self,
        ordenar: bool,
        cambio: impl FnOnce(&mut Vec<Note>, &mut Vec<bool>, f64, u64),
    ) -> bool {
        let Some((p, r, notas)) = self.region_midi() else {
            return false;
        };
        let fpt = self.fpt();
        let offset = self.pistas[p].clips[r].offset;
        let mut v = (*notas).clone();
        let mut elegidas = std::mem::take(&mut self.notas_elegidas);
        elegidas.resize(v.len(), false);
        cambio(&mut v, &mut elegidas, fpt, offset);
        // Orden por inicio (las elegidas se mueven con sus notas), salvo durante un arrastre.
        let mut juntas: Vec<(Note, bool)> = v.into_iter().zip(elegidas).collect();
        if ordenar {
            juntas.sort_by_key(|(n, _)| (n.start, n.key));
        }
        let (v, elegidas): (Vec<Note>, Vec<bool>) = juntas.into_iter().unzip();
        let compas = (fpt * negras_compas() as f64) as u64;
        let fin = v
            .iter()
            .map(|n| n.start + n.len)
            .max()
            .unwrap_or(0)
            .saturating_sub(offset);
        let clip = &mut self.pistas[p].clips[r];
        if fin > clip.len {
            clip.len = fin.div_ceil(compas.max(1)) * compas;
        }
        clip.src = Source::Midi(Arc::new(v));
        self.notas_elegidas = elegidas;
        self.refrescar_region(p, r);
        self.grafo_pendiente = true;
        true
    }

    /// Región MIDI vacía de dos compases en la pista `i` desde el segundo `t`.
    fn nueva_region_midi(&mut self, i: usize, t: f32) -> Option<usize> {
        let compas = (self.fpt() * negras_compas() as f64) as u64;
        let pista = self
            .pistas
            .get_mut(i)
            .filter(|p| p.tipo == TipoPista::Instrumento)?;
        let inicio = (t.max(0.0) * self.motor.sample_rate as f32) as u64 / compas.max(1) * compas;
        let clips = &mut pista.clips;
        let r = clips
            .iter()
            .position(|c| c.start > inicio)
            .unwrap_or(clips.len());
        clips.insert(
            r,
            Clip::new(Source::Midi(Arc::new(vec![])), inicio, compas * 2),
        );
        self.seleccion = Some((i, r));
        self.marcadas.clear();
        self.notas_elegidas.clear();
        self.refrescar_pista(i);
        self.reconstruir_grafo();
        Some(r)
    }
}

/// Importa un archivo MIDI: una pista de instrumento por cada pista del archivo que tenga notas,
/// con una región que las contiene. Devuelve cuántas pistas se crearon.
fn importar_midi(e: &mut Estado, ruta: &Path) -> anyhow::Result<usize> {
    let datos = std::fs::read(ruta)?;
    let (pistas, _bpm) = midi_archivo::leer(&datos)?;
    let sr = e.sr() as f64;
    let compas = (e.fpt() * negras_compas() as f64) as u64;
    let base = ruta
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();
    let mut creadas = 0;
    for pm in pistas.into_iter().filter(|p| !p.notas.is_empty()) {
        let notas: Vec<Note> = pm
            .notas
            .iter()
            .map(|&(ini, dur, tecla, vel)| {
                Note::new((ini * sr) as u64, ((dur * sr) as u64).max(1), tecla, vel)
            })
            .collect();
        let fin = notas
            .iter()
            .map(|n| n.start + n.len)
            .max()
            .unwrap_or(compas);
        let nombre = if pm.nombre.trim().is_empty() {
            base.clone()
        } else {
            pm.nombre.trim().to_string()
        };
        let mut pista = Pista::nueva(
            nombre,
            COLORES[e.pistas.len() % COLORES.len()],
            TipoPista::Instrumento,
            vec![],
        );
        pista.clips.push(Clip::new(
            Source::Midi(Arc::new(notas)),
            0,
            fin.div_ceil(compas.max(1)) * compas,
        ));
        e.insertar_pista(pista);
        creadas += 1;
    }
    anyhow::ensure!(creadas > 0, "el archivo no tiene notas");
    e.reconstruir_grafo();
    Ok(creadas)
}

/// Exporta las regiones MIDI de las pistas de instrumento a un archivo MIDI (una pista por pista).
fn exportar_midi(e: &Estado, ruta: &Path) -> anyhow::Result<usize> {
    let sr = e.sr() as f64;
    let pistas: Vec<midi_archivo::PistaMidi> = e
        .pistas
        .iter()
        .filter(|p| p.tipo == TipoPista::Instrumento)
        .map(|p| {
            let mut notas = Vec::new();
            for c in &p.clips {
                let Some(ns) = c.notes() else { continue };
                for n in ns.iter() {
                    let ini = c.origin() + n.start as i64;
                    if ini >= c.start as i64 && ini < c.end() as i64 {
                        let fin = (ini + n.len as i64).min(c.end() as i64);
                        notas.push((ini as f64 / sr, (fin - ini) as f64 / sr, n.key, n.vel));
                    }
                }
            }
            midi_archivo::PistaMidi {
                nombre: p.nombre.clone(),
                notas,
            }
        })
        .filter(|p| !p.notas.is_empty())
        .collect();
    anyhow::ensure!(!pistas.is_empty(), "no hay notas MIDI para exportar");
    std::fs::write(ruta, midi_archivo::escribir(&pistas, bpm() as f64))?;
    Ok(pistas.len())
}

/// Muestra en el piano roll y en la partitura la región MIDI elegida (o nada).
fn refrescar_roll(e: &Estado, w: &Ventana) {
    match e.region_midi() {
        Some((p, r, notas)) => {
            let clip = &e.pistas[p].clips[r];
            let fpt = e.fpt();
            let roll = midi::notas_roll(&notas, clip.offset, fpt, &e.notas_elegidas);
            let largo = (clip.len as f64 / fpt) as f32;
            let (simbolos, lineas, ancho) = midi::partitura(&roll, largo, negras_compas());
            w.set_hay_notas_elegidas(e.notas_elegidas.iter().any(|&x| x));
            // Centro del registro de las notas (do central si no hay); cambia solo al abrir otra región.
            if !notas.is_empty() && !e.notas_elegidas.iter().any(|&x| x) {
                let (min, max) = notas.iter().fold((127, 0), |(a, b), n| {
                    (a.min(n.key as i32), b.max(n.key as i32))
                });
                w.set_roll_centro((min + max) / 2);
            } else if notas.is_empty() {
                w.set_roll_centro(60);
            }
            // En su lugar: si se rehiciera la lista, la nota que se arrastra se perdería.
            if e.roll_modelo.row_count() == roll.len() {
                for (k, n) in roll.into_iter().enumerate() {
                    e.roll_modelo.set_row_data(k, n);
                }
            } else {
                e.roll_modelo.set_vec(roll);
            }
            w.set_roll_largo(largo);
            w.set_roll_nombre(
                format!(
                    "{} · {} compases",
                    e.pistas[p].nombre,
                    (largo / negras_compas() as f32).ceil()
                )
                .into(),
            );
            w.set_roll_color(color(e.pistas[p].color));
            w.set_partitura_simbolos(ModelRc::new(VecModel::from(simbolos)));
            w.set_partitura_lineas(ModelRc::new(VecModel::from(lineas)));
            w.set_partitura_ancho(ancho);
            w.set_roll_activo(true);
        }
        None => {
            w.set_roll_activo(false);
            w.set_hay_notas_elegidas(false);
        }
    }
}

/// Tras cambiar la cadena de efectos de la pista elegida: sus ranuras en el mixer.
fn refrescar_efectos_canal(e: &Estado, w: &Ventana) {
    if e.elegido < 0 {
        let mut m = w.get_master();
        m.efectos = ModelRc::new(VecModel::from(
            e.master_fx
                .iter()
                .map(|f| SharedString::from(f.nombre()))
                .collect::<Vec<_>>(),
        ));
        mixer_fx::poner_inserts(&mut m.inserts, &e.master_fx);
        w.set_master(m);
    } else if let Ok(i) = usize::try_from(e.elegido)
        && i < e.pistas.len()
    {
        let c = e.canal(i);
        e.canales.set_row_data(i, c);
    }
}

fn canal_master(motor: &Engine) -> Canal {
    let gain = motor.master.gain.get();
    Canal {
        nombre: "Master".into(),
        color: color(0x4A86C8),
        fader: fader_pos(gain),
        db: texto_db(gain),
        pan: motor.master.pan.get(),
        audible: true,
        ..Default::default()
    }
}

/// Abre el audio con los ajustes guardados; si esa interfaz no abre, la del sistema.
fn abrir_audio(ajustes: &proyecto::Ajustes) -> Result<(Arc<Engine>, engine::HiloAudio), String> {
    Engine::abrir_en_hilo(&ajustes.audio(), None, Duration::from_secs(10))
        .or_else(|e| {
            eprintln!("No se pudo abrir el audio elegido ({e:#}); se usa el del sistema");
            Engine::abrir_en_hilo(&AudioConfig::default(), None, Duration::from_secs(10))
        })
        .map_err(|e| format!("{e:#}"))
}

/// Cierra QUANTUM ya: oculta todas las ventanas y termina el bucle. Al volver de él, el proceso
/// sale sin esperar a que cada plugin y el audio se cierren uno por uno (podían colgarse y dejar
/// la ventana abierta).
fn salir(w: &Ventana) {
    let _ = w.hide();
    let _ = slint::quit_event_loop();
}

fn main() -> Result<(), slint::PlatformError> {
    // Linux con Wayland: la ventana se abre por X11 (XWayland) si está, porque solo así llegan los
    // archivos que se sueltan desde el explorador de archivos. `QUANTUM_WAYLAND=1` usa Wayland.
    #[cfg(target_os = "linux")]
    if std::env::var_os("QUANTUM_WAYLAND").is_none()
        && std::env::var_os("DISPLAY").is_some()
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
    {
        // SAFETY: es lo primero del programa, antes de abrir ningún hilo.
        unsafe { std::env::remove_var("WAYLAND_DISPLAY") };
        // Por X11 el dibujo con OpenGL deja las letras feas (sobre todo con NVIDIA): se dibuja con el
        // renderizador propio, igual que en Wayland. `SLINT_BACKEND` lo cambia si hace falta.
        if std::env::var_os("SLINT_BACKEND").is_none() {
            // SAFETY: igual que arriba, todavía no hay hilos.
            unsafe { std::env::set_var("SLINT_BACKEND", "winit-software") };
        }
    }
    // Si este proceso se abrió solo para probar un plugin VST2, lo prueba y termina aquí.
    engine::vst2::atender_escaneo();
    engine::vst3::atender_escaneo();
    informe::iniciar(env!("CARGO_PKG_VERSION"));
    let ajustes = proyecto::Ajustes::cargar();
    if std::env::var_os("QUANTUM_PRUEBA_PLUGINS").is_some() {
        plugins::prueba(plugins::carpetas(&ajustes));
        return Ok(());
    }
    // Los plugins se buscan en otro hilo mientras arranca el resto.
    plugins::buscar(plugins::carpetas(&ajustes));
    // Captura de la pantalla de carga misma (a mitad de la carga).
    if let Ok(ruta) = std::env::var("QUANTUM_CAPTURA")
        && std::env::var("QUANTUM_CAPTURA_PANEL").is_ok_and(|p| p == "arranque")
    {
        let v = captura::instalar();
        let c = Arranque::new()?;
        c.set_version(env!("CARGO_PKG_VERSION").into());
        c.set_onda(arranque::onda(560.0, 120.0).into());
        c.set_progreso(0.62);
        c.set_estado("Abriendo el motor de audio…".into());
        c.show()?;
        if let Err(e) = captura::guardar(&v, &ruta) {
            eprintln!("No se pudo guardar la captura: {e}");
        }
        println!("Captura guardada en {ruta}");
        return Ok(());
    }
    // Capturas y pruebas: sin pantalla de carga.
    if std::env::var_os("QUANTUM_CAPTURA").is_some() || std::env::var_os("QUANTUM_SIN_CARGA").is_some() {
        let (motor, audio) = abrir_audio(&ajustes).unwrap_or_else(|e| {
            eprintln!("No se pudo abrir el audio: {e}");
            std::process::exit(1);
        });
        if let Some(vida) = arrancar(motor, audio)? {
            slint::run_event_loop()?;
            drop(vida);
        }
        return Ok(());
    }
    // Pantalla de carga: el audio abre en otro hilo mientras ella se dibuja.
    let carga = Arranque::new()?;
    carga.set_version(env!("CARGO_PKG_VERSION").into());
    carga.set_onda(arranque::onda(560.0, 120.0).into());
    carga.show()?;
    let (listo_tx, listo_rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = listo_tx.send(abrir_audio(&ajustes));
    });
    let inicio = Instant::now();
    // Lo que tiene que seguir vivo mientras la app está abierta (ventana, reloj, audio…).
    let vida: Rc<RefCell<Option<Box<dyn std::any::Any>>>> = Rc::new(RefCell::new(None));
    let reloj_carga = Rc::new(Timer::default());
    {
        let (debil, vida, reloj) = (carga.as_weak(), vida.clone(), Rc::downgrade(&reloj_carga));
        let mut audio = None;
        let mut armando = false;
        reloj_carga.start(TimerMode::Repeated, Duration::from_millis(16), move || {
            let Some(c) = debil.upgrade() else { return };
            let t = inicio.elapsed().as_secs_f32();
            if audio.is_none()
                && let Ok(r) = listo_rx.try_recv()
            {
                audio = Some(r);
            }
            match &audio {
                // Mientras abre el audio, la barra avanza sola hasta el 70 % (siempre se mueve).
                None => {
                    c.set_progreso(0.7 * (1.0 - (-t * 1.6).exp()));
                    c.set_estado("Abriendo el motor de audio…".into());
                }
                Some(Err(e)) => {
                    c.set_estado(format!("No se pudo abrir el audio: {e}").into());
                    informe::escribir("ERROR", &format!("no se pudo abrir el audio: {e}"));
                    if t > 6.0 {
                        let _ = slint::quit_event_loop();
                    }
                }
                Some(Ok(_)) if armando => {}
                Some(Ok(_)) => {
                    // Mientras se buscan plugins (como mucho 8 s; después siguen en segundo plano).
                    let paso = plugins::paso();
                    let p = c.get_progreso();
                    if !paso.is_empty() && t < 8.0 {
                        c.set_progreso((p + 0.004).min(0.88));
                        c.set_estado(paso.into());
                    } else {
                        // Un momento mínimo en pantalla, para que se vea (y se lea) la carga.
                        c.set_progreso((p + 0.03).min(0.92));
                        c.set_estado(match plugins::encontrados() {
                            Some((a, b, l)) if a + b + l > 0 => format!("{} plugins encontrados (VST3 {a} · VST2 {b} · LV2 {l}) · preparando la interfaz…", a + b + l),
                            _ => "Preparando la interfaz y tus proyectos…".to_string(),
                        }
                        .into());
                        if !armando && t > 1.3 && p >= 0.9 {
                            armando = true;
                        }
                    }
                }
            }
            if armando && vida.borrow().is_none() {
                // Este cuadro dibuja la barra casi llena; el siguiente arma la interfaz.
                if c.get_progreso() < 0.97 {
                    c.set_progreso(0.97);
                    return;
                }
                let Some(Ok((motor, hilo))) = audio.take() else { return };
                match arrancar(motor, hilo) {
                    Ok(Some(v)) => {
                        *vida.borrow_mut() = Some(v);
                        c.set_progreso(1.0);
                        let _ = c.hide();
                        if let Some(r) = reloj.upgrade() {
                            r.stop();
                        }
                    }
                    Ok(None) => {
                        let _ = slint::quit_event_loop();
                    }
                    Err(e) => {
                        informe::escribir("ERROR", &format!("no se pudo abrir la ventana: {e}"));
                        eprintln!("No se pudo abrir la ventana: {e}");
                        let _ = slint::quit_event_loop();
                    }
                }
            }
        });
    }
    slint::run_event_loop()?;
    informe::escribir("INFO", "QUANTUM se cerró");
    // Sin soltar `vida` a mano: el sistema libera todo (audio, plugins) de una vez.
    std::mem::forget(vida);
    std::process::exit(0);
}

/// Arma la interfaz con el motor ya abierto y la muestra. Devuelve lo que tiene que seguir vivo
/// mientras la app está abierta, o `None` si era una captura o una prueba que ya terminó.
fn arrancar(motor: Arc<Engine>, _audio: engine::HiloAudio) -> Result<Option<Box<dyn std::any::Any>>, slint::PlatformError> {
    let ajustes = proyecto::Ajustes::cargar();
    let sr = motor.sample_rate;
    motor.bpm.set(bpm());
    motor.tempo.store(Arc::new(vec![(0, bpm())]));

    // Modo captura: dibujar una vez a un PNG y salir (ver `captura.rs`).
    let captura = std::env::var("QUANTUM_CAPTURA")
        .ok()
        .filter(|r| !r.is_empty());
    let ventana_captura = captura.as_ref().map(|_| captura::instalar());
    let ventana = Ventana::new()?;
    let master_canal = masterizacion::canal();
    let sync_canal = sync_voces::canal();
    let estado = Rc::new(RefCell::new(Estado {
        motor: motor.clone(),
        pistas: vec![],
        canales: Rc::new(VecModel::default()),
        arreglo: Rc::new(VecModel::default()),
        niveles: vec![0.0],
        picos: vec![0.0],
        carpeta: PathBuf::new(),
        entradas: Rc::new(VecModel::default()),
        master_fx: vec![],
        elegido: 0,
        dispositivos: Rc::new(VecModel::default()),
        catalogo: efectos::catalogo(),
        filtro_efectos: String::new(),
        plugins_sumados: false,
        afinacion: None,
        espectro: None,
        ventanas: plugins::Ventanas::default(),
        regiones: vec![],
        seleccion: None,
        copia_cadena: vec![],
        copia_region: Vec::new(),
        marcadas: Vec::new(),
        marco_base: Vec::new(),
        alto_total: 0.0,
        librerias: Rc::new(VecModel::from(
            (0..librerias::CATALOGO.len())
                .map(libreria_vista)
                .collect::<Vec<_>>(),
        )),
        descargas: vec![],
        cola: vec![],
        dir: None,
        original: None,
        meta: Default::default(),
        archivos: Default::default(),
        ajustes: ajustes.clone(),
        ajustes_inicio: ajustes.clone(),
        notas_elegidas: vec![],
        zoom: 40.0,
        altura_onda: 1.0,
        ondas_pendientes: false,
        historial: Default::default(),
        rec_audio: vec![],
        rec_midi: vec![],
        rec_picos: vec![],
        rec_midi_origen: vec![],
        midi_conexiones: vec![],
        midi_teclados: vec![],
        midi_revisado: Instant::now(),
        presets_elegidos: Default::default(),
        eq_elegidas: Default::default(),
        tempos: Vec::new(),
        acordes: Vec::new(),
        secciones: Vec::new(),
        asis_t: 0.0,
        asis_complejidad: 0,
        pedido: None,
        globales_version: 1,
        cambios: 0,
        guardado: 0,
        cerrar_al_guardar: false,
        autoguardado: Instant::now(),
        fx_previa: None,
        rec_contados: 0,
        rec_vista: vec![],
        grafo_pendiente: false,
        importar_rutas: Vec::new(),
        previa: None,
        previa_pedida: String::new(),
        ondas_region: vec![],
        tono_en_curso: vec![],
        sep_cancelar: None,
        controles_midi: Vec::new(),
        master: Vec::new(),
        master_cadena: Vec::new(),
        master_elegida: 0,
        master_objetivo: 0,
        master_historia: Vec::new(),
        master_cuenta: 0,
        master_tx: master_canal.0,
        master_rx: master_canal.1,
        sync_guia: None,
        sync_marcadas: Vec::new(),
        sync_ver: None,
        sync_vista: None,
        sync_zoom: (0.0, 1.0),
        sync_alcance: 0,
        sync_win: None,
        sync_escucha: 0,
        sync_escucha_inicio: 0,
        sync_con_guia: false,
        flotantes: Vec::new(),
        sync_marca: None,
        sync_ajustes: Default::default(),
        sync_tx: sync_canal.0,
        sync_rx: sync_canal.1,
        aprendiendo: None,
        escritura: std::collections::HashMap::new(),
        lapiz: None,
        roll_modelo: Rc::new(VecModel::default()),
    }));
    // Teclados y controladores MIDI: tocan las pistas de instrumento armadas o en monitoreo.
    // Teclados MIDI: cada uno con su número, para que cada pista elija cuál escucha.
    estado.borrow_mut().conectar_teclados();
    {
        let e = estado.borrow();
        e.motor.multinucleo.store(e.ajustes.multinucleo.unwrap_or(true), Relaxed);
        e.aplicar_metronomo();
    }
    let _midi = ();
    {
        let mut e = estado.borrow_mut();
        ventana.set_canales(ModelRc::from(e.canales.clone()));
        ventana.set_pistas(ModelRc::from(e.arreglo.clone()));
        ventana.set_entradas(ModelRc::from(e.entradas.clone()));
        ventana.set_dispositivos(ModelRc::from(e.dispositivos.clone()));
        ventana.set_librerias(ModelRc::from(e.librerias.clone()));
        ventana.set_roll_notas(ModelRc::from(e.roll_modelo.clone()));
        ventana.set_tipos(ModelRc::new(VecModel::from(efectos::tipos(&e.catalogo, ""))));
        ventana.set_colores(ModelRc::new(VecModel::from(
            COLORES.iter().map(|&c| color(c)).collect::<Vec<_>>(),
        )));
        e.abrir_carpeta(biblioteca::carpeta_inicial());
        e.vista_navegador(&ventana);
        ventana.set_previa_auto(e.ajustes.previa_auto.unwrap_or(true));

        // Material inicial: una canción (carpeta o .qtm), archivos de audio, o nada (la bienvenida).
        let archivos: Vec<String> = std::env::args().skip(1).collect();
        let es_cancion =
            archivos.len() == 1 && project::existe(&project::carpeta_de(Path::new(&archivos[0])));
        let captura_con_demo = captura.is_some()
            && std::env::var("QUANTUM_CAPTURA_PANEL").is_ok_and(|v| v != "bienvenida");
        if es_cancion {
            let dir = project::carpeta_de(Path::new(&archivos[0]));
            match e.abrir(&dir) {
                Ok((libs, avisos)) => {
                    for (params, nombre, carga) in libs {
                        match cargar_instrumento(carga, sr) {
                            Ok(sm) => {
                                if let Some(p) = e
                                    .pistas
                                    .iter_mut()
                                    .find(|p| Arc::ptr_eq(&p.params, &params))
                                {
                                    p.sampler = Some(Arc::new(sm));
                                }
                            }
                            Err(err) => {
                                eprintln!("No se pudo cargar el instrumento de «{nombre}»: {err}")
                            }
                        }
                    }
                    e.reconstruir_grafo();
                    avisos.iter().for_each(|a| eprintln!("aviso: {a}"));
                    if captura.is_some() {
                        let regiones: usize = e.pistas.iter().map(|p| p.clips.len()).sum();
                        let notas: usize = e
                            .pistas
                            .iter()
                            .flat_map(|p| &p.clips)
                            .filter_map(|c| c.notes())
                            .map(|n| n.len())
                            .sum();
                        let efectos: usize =
                            e.pistas.iter().map(|p| p.fx.len()).sum::<usize>() + e.master_fx.len();
                        let instrumentos: Vec<String> = e
                            .pistas
                            .iter()
                            .filter(|p| p.tipo == TipoPista::Instrumento)
                            .map(|p| {
                                format!(
                                    "{}: {}",
                                    p.nombre,
                                    if p.plugin.is_some() {
                                        "LV2"
                                    } else if p.sampler.is_some() {
                                        "sampler"
                                    } else {
                                        "Synth"
                                    }
                                )
                            })
                            .collect();
                        println!(
                            "abierta «{}»: {} pistas, {regiones} regiones, {notas} notas, {efectos} efectos, {:.0} BPM {}/{}, {:.1} s · instrumentos {:?}",
                            e.titulo(),
                            e.pistas.len(),
                            bpm(),
                            metrica().0,
                            metrica().1,
                            e.total(),
                            instrumentos
                        );
                    }
                }
                Err(err) => eprintln!("No se pudo abrir {}: {err:#}", dir.display()),
            }
            ventana.set_ver_bienvenida(false);
        } else if archivos.is_empty() {
            if captura_con_demo {
                for (nombre, frames) in demo::demo(sr) {
                    e.agregar_pista(nombre, frames);
                }
                ventana.set_ver_bienvenida(false);
            }
        } else {
            ventana.set_ver_bienvenida(false);
            for a in &archivos {
                if Path::new(a).extension().is_some_and(|x| {
                    x.eq_ignore_ascii_case("mid") || x.eq_ignore_ascii_case("midi")
                }) {
                    if let Err(err) = importar_midi(&mut e, Path::new(a)) {
                        eprintln!("No se pudo importar {a}: {err:#}");
                    }
                    continue;
                }
                match engine::decode(Path::new(a), sr) {
                    Ok(frames) => e.agregar_pista(
                        Path::new(a)
                            .file_stem()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                        frames,
                    ),
                    Err(err) => eprintln!("No se pudo abrir {a}: {err:#}"),
                }
            }
        }
        // Loop sobre la canción entera, redondeada al compás.
        let fin = (e.total() / compas_s()).ceil().max(1.0) * compas_s();
        let con_loop = if es_cancion {
            motor.looping.load(Relaxed)
        } else {
            !e.pistas.is_empty()
        };
        if !es_cancion {
            motor.loop_start.store(0, Relaxed);
            motor.loop_end.store((fin * sr as f32) as u64, Relaxed);
        }
        motor.looping.store(con_loop, Relaxed);
        ventana.set_loop(con_loop);
        ventana.set_loop_inicio(motor.loop_start.load(Relaxed) as f32 / sr as f32);
        ventana.set_loop_fin(motor.loop_end.load(Relaxed) as f32 / sr as f32);
        ventana.set_metronomo(motor.metronome.load(Relaxed));
        ventana.set_total(e.total());
        ventana.set_estado(
            if e.pistas.is_empty() {
                "Listo".to_string()
            } else {
                format!("{} pistas listas", e.pistas.len())
            }
            .into(),
        );
        ventana.set_titulo_cancion(
            if e.dir.is_some() {
                e.titulo()
            } else {
                String::new()
            }
            .into(),
        );
        ventana.set_hay_cancion_abierta(!e.pistas.is_empty());
        if e.pistas.is_empty() {
            ventana.set_elegido(-1);
            e.elegido = -1;
        }
        e.refrescar_dispositivos();
        ventana.set_detalle(e.detalle().into());
    }
    ventana.set_master(canal_master(&motor));
    ventana.set_version(env!("CARGO_PKG_VERSION").into());
    ventana.set_compas(compas_s());
    ventana.set_tempo(texto_tempo().into());
    ventana.set_metrica(format!("{}/{}", metrica().0, metrica().1).into());
    ventana.set_tiempo("0:00.0".into());
    ventana.set_posicion("1.1.1".into());

    // ── Mixer y cabeceras ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_fader(move |i, v| {
            let e = estado.borrow();
            e.params(i).gain.set(fader_gain(v));
            if i < 0 {
                if let Some(w) = debil.upgrade() {
                    let mut m = w.get_master();
                    (m.fader, m.db) = (v, texto_db(e.motor.master.gain.get()));
                    w.set_master(m);
                }
            } else {
                let c = e.canal(i as usize);
                e.canales.set_row_data(i as usize, c);
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_pan(move |i, v| {
            let e = estado.borrow();
            e.params(i).pan.set(v);
            if i < 0 {
                if let Some(w) = debil.upgrade() {
                    let mut m = w.get_master();
                    m.pan = v;
                    w.set_master(m);
                }
            } else {
                let c = e.canal(i as usize);
                e.canales.set_row_data(i as usize, c);
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_boton(move |i, cual| {
            let e = estado.borrow();
            if i < 0 || i as usize >= e.pistas.len() {
                return;
            }
            let p = e.params(i);
            let bandera = match cual.as_str() {
                "mute" => &p.mute,
                "solo" => &p.solo,
                "monitor" => &p.monitor,
                _ => &p.arm,
            };
            let nuevo = !bandera.load(Relaxed);
            bandera.store(nuevo, Relaxed);
            e.refrescar_canales();
            let nombre = &e.pistas[i as usize].nombre;
            let texto = match (cual.as_str(), nuevo) {
                ("mute", true) => format!("{nombre}: en mute"),
                ("mute", false) => format!("{nombre}: suena"),
                ("solo", true) => format!("{nombre}: en solo"),
                ("solo", false) => format!("{nombre}: sin solo"),
                ("monitor", true) => format!("{nombre}: monitoreando la entrada"),
                ("monitor", false) => format!("{nombre}: sin monitoreo"),
                (_, true) => format!("{nombre}: armada para grabar"),
                (_, false) => format!("{nombre}: desarmada"),
            };
            if let Some(w) = debil.upgrade() {
                w.set_estado(texto.into());
            }
        });
    }
    {
        let estado = estado.clone();
        ventana.on_reiniciar_pico(move |i| {
            let mut e = estado.borrow_mut();
            let k = if i < 0 { e.pistas.len() } else { i as usize };
            if let Some(p) = e.picos.get_mut(k) {
                *p = 0.0;
            }
        });
    }

    // ── Pista elegida, inspector y dispositivos ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_elegir_pista(move |i| {
            let mut e = estado.borrow_mut();
            e.elegido = i;
            // -2: la cadena de la masterización (vista Master).
            if i == -2 {
                e.master_preparar();
                if let Some(w) = debil.upgrade() {
                    e.vista_master(&w);
                }
            }
            e.refrescar_dispositivos();
            if let Some(w) = debil.upgrade() {
                w.set_detalle(e.detalle().into());
            }
        });
    }
    {
        let estado = estado.clone();
        ventana.on_parametro(move |d, k, t| {
            let e = estado.borrow();
            if let Some(f) = e.fx_elegidos().get(d as usize)
                && let (Some(&(_, min, max, _)), Some(p)) =
                    (f.defs().get(k as usize), f.params.get(k as usize))
            {
                p.set(efectos::de_perilla(t, min, max));
                e.refrescar_dispositivo(d as usize);
            }
        });
    }
    // Editor gráfico de QUANTUM EQ: mover, agregar, borrar o cambiar una banda (ver `efectos::eq_cambiar`).
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_eq_banda(move |d, b, campo, a, c| {
            let mut e = estado.borrow_mut();
            let Some(f) = e.fx_elegidos().get(d as usize).cloned() else { return };
            // Un paso para deshacer al empezar cada gesto (al agarrar una banda) y en cada cambio
            // que no es un arrastre.
            if !matches!(campo.as_str(), "mover" | "q" | "q-abs" | "escala") {
                e.paso();
            }
            let Some(elegida) = efectos::eq_cambiar(&f, b, &campo, a, c) else { return };
            e.eq_elegidas.insert(Arc::as_ptr(&f) as usize, elegida);
            e.presets_elegidos.remove(&(Arc::as_ptr(&f) as usize));
            e.refrescar_dispositivo(d as usize);
            if campo.starts_with("agregar")
                && let Some(w) = debil.upgrade()
            {
                w.set_estado(format!("Banda {} agregada: arrástrala; rueda = Q, doble clic = quitarla", elegida + 1).into());
            }
        });
    }
    {
        let estado = estado.clone();
        ventana.on_reiniciar_parametro(move |d, k| {
            let e = estado.borrow();
            if let Some(f) = e.fx_elegidos().get(d as usize)
                && let (Some(&(_, _, _, defecto)), Some(p)) =
                    (f.defs().get(k as usize), f.params.get(k as usize))
            {
                p.set(defecto);
                e.refrescar_dispositivo(d as usize);
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_alternar_dispositivo(move |d| {
            let e = estado.borrow();
            if let Some(f) = e.fx_elegidos().get(d as usize) {
                let activo = f.bypass.load(Relaxed);
                f.bypass.store(!activo, Relaxed);
                e.refrescar_dispositivo(d as usize);
                if let Some(w) = debil.upgrade() {
                    w.set_estado(
                        format!(
                            "{}: {}",
                            f.nombre(),
                            if activo { "activado" } else { "desactivado" }
                        )
                        .into(),
                    );
                }
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_quitar_dispositivo(move |d| {
            let mut e = estado.borrow_mut();
            e.paso();
            let Some(fx) = e.fx_elegidos_mut() else {
                return;
            };
            if (d as usize) < fx.len() {
                let quitado = fx.remove(d as usize);
                e.reconstruir_grafo();
                e.refrescar_dispositivos();
                if let Some(w) = debil.upgrade() {
                    refrescar_efectos_canal(&e, &w);
                    w.set_estado(format!("{} quitado", quitado.nombre()).into());
                }
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_agregar_dispositivo(move |t| {
            let mut e = estado.borrow_mut();
            let Some(elegido) = e.catalogo.get(t as usize).cloned() else {
                return;
            };
            let Some(w) = debil.upgrade() else { return };
            // QUANTUM Sync trabaja en su ventana.
            if matches!(elegido, efectos::Efecto::Herramienta("sync")) {
                e.abrir_sync(&w);
                return;
            }
            let sr = e.motor.sample_rate;
            let nuevo = match elegido.crear(sr) {
                Ok(f) => Arc::new(f),
                Err(err) => {
                    w.set_estado(format!("No se pudo abrir «{}»: {err}", elegido.nombre()).into());
                    return;
                }
            };
            // Si es el de la vista previa, con lo que se ajustó ahí.
            if let Some((k, previa)) = &e.fx_previa
                && *k == t as usize
                && previa.kind == nuevo.kind
                && previa.params.len() == nuevo.params.len()
            {
                for (a, b) in nuevo.params.iter().zip(&previa.params) {
                    a.set(b.get());
                }
                let preset = w.get_vista_efecto().preset;
                if !preset.is_empty() {
                    e.presets_elegidos.insert(Arc::as_ptr(&nuevo) as usize, preset.to_string());
                }
            }
            let nombre = nuevo.nombre().to_string();
            e.paso();
            // Un instrumento en una pista de instrumento la hace sonar (reemplaza al anterior);
            // como efecto no recibiría las notas.
            let pista_instrumento = usize::try_from(e.elegido).ok().filter(|&i| e.pistas.get(i).is_some_and(|p| p.tipo == TipoPista::Instrumento));
            if nuevo.es_instrumento()
                && let Some(i) = pista_instrumento
            {
                let p = &mut e.pistas[i];
                (p.plugin, p.sampler, p.libreria) = (Some(nuevo.clone()), None, None);
                let pista = p.nombre.clone();
                e.reconstruir_grafo();
                w.set_estado(format!("«{nombre}» suena en «{pista}»: tócalo con tu teclado MIDI o escribe notas").into());
            } else {
                let aviso = if nuevo.es_instrumento() { " (es un instrumento: en una pista de instrumento sonaría con las notas)" } else { "" };
                let Some(fx) = e.fx_elegidos_mut() else {
                    return;
                };
                fx.push(nuevo.clone());
                e.reconstruir_grafo();
                e.refrescar_dispositivos();
                refrescar_efectos_canal(&e, &w);
                w.set_estado(format!("{nombre} agregado{aviso}").into());
            }
            // Los VST3 abren su ventana al agregarlos (ahí están sus controles).
            if plugins::tiene_ventana(&nuevo)
                && let Err(err) = e.ventanas.abrir(&nuevo)
            {
                w.set_estado(err.into());
            }
        });
    }
    // ── Editor de afinación ──
    {
        // Cada acción del editor: cambia las notas, vuelve a sintetizar (si `sintetizar`) y redibuja.
        let hacer = {
            let (estado, debil) = (estado.clone(), ventana.as_weak());
            Rc::new(move |f: &dyn Fn(&mut Estado), sintetizar: bool| {
                let Some(w) = debil.upgrade() else { return };
                let mut e = estado.borrow_mut();
                f(&mut e);
                if sintetizar {
                    e.sintetizar_afinacion();
                }
                e.vista_afinacion(&w);
            })
        };
        let h = hacer.clone();
        ventana.on_afinacion_elegir(move |k, m| h(&|e| e.afinacion_elegir(k, m == 1), false));
        // Mientras se arrastra solo se mueve el bloque; al soltar se escucha el resultado.
        let h = hacer.clone();
        ventana.on_afinacion_mover(move |k, t| {
            h(
                &|e| {
                    e.gesto();
                    e.afinacion_mover(k.max(0) as usize, t)
                },
                false,
            )
        });
        let h = hacer.clone();
        ventana.on_afinacion_soltar(move || {
            h(
                &|e| {
                    e.cerrar_gesto();
                },
                true,
            )
        });
        let h = hacer.clone();
        ventana.on_afinacion_semitono(move |k| {
            h(
                &|e| {
                    e.paso();
                    e.afinacion_al_semitono(k.max(0) as usize)
                },
                true,
            )
        });
        let h = hacer.clone();
        ventana.on_afinacion_corregir(move || {
            h(
                &|e| {
                    e.paso();
                    e.afinacion_corregir_todo()
                },
                true,
            )
        });
        let h = hacer.clone();
        ventana.on_afinacion_cambiar_enderezar(move |v| {
            h(
                &|e| {
                    e.gesto();
                    e.afinacion_enderezar(v)
                },
                false,
            )
        });
        // Deslizadores: mientras se arrastran solo cambian los valores; al soltar se sintetiza.
        let h = hacer.clone();
        ventana.on_afinacion_ajuste(move |que, v| {
            h(
                &|e| {
                    e.gesto();
                    e.afinacion_ajuste(&que, v)
                },
                false,
            )
        });
        let h = hacer.clone();
        ventana.on_afinacion_escuchar(move |k| h(&|e| e.afinacion_escuchar(k), false));
        let h = hacer.clone();
        ventana.on_afinacion_cambiar_posicion(move |t| h(&|e| e.afinacion_posicion(t), false));
        let h = hacer.clone();
        ventana.on_afinacion_auto(move |que, v| h(&|e| e.afinacion_auto(&que, v), false));
        // Lápiz: mientras se dibuja se ve la curva; al soltar se sintetiza y se escucha.
        let h = hacer.clone();
        ventana.on_afinacion_dibujar(move |t, n, primero| {
            h(
                &|e| {
                    if primero {
                        e.gesto();
                    }
                    e.afinacion_dibujar(t, n, primero)
                },
                false,
            )
        });
        let h = hacer.clone();
        ventana.on_afinacion_borrar_dibujo(move || {
            h(
                &|e| {
                    e.paso();
                    e.afinacion_borrar_dibujo()
                },
                true,
            )
        });
        let h = hacer.clone();
        ventana.on_afinacion_restablecer(move || {
            h(
                &|e| {
                    e.paso();
                    e.afinacion_restablecer()
                },
                true,
            )
        });
        let h = hacer.clone();
        ventana.on_afinacion_zoom(move |px| {
            h(
                &|e| {
                    if let Some(s) = e.afinacion.as_mut() {
                        s.px_seg = px.clamp(20.0, 1200.0);
                    }
                },
                false,
            )
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_fijar_entrada(move |k| {
            let mut e = estado.borrow_mut();
            let Ok(i) = usize::try_from(e.elegido) else { return };
            if let (Some(t), Some(w)) = (e.fijar_entrada(i, k.max(0) as usize), debil.upgrade()) {
                w.set_estado(t.into());
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_ver_efecto(move |i| {
            let (Some(w), mut e) = (debil.upgrade(), estado.borrow_mut()) else { return };
            let Some(ef) = e.catalogo.get(i as usize).cloned() else { return };
            w.set_efecto_elegido(i);
            w.set_descripcion_efecto(ef.descripcion().into());
            // Los de QUANTUM muestran su tarjeta real, que se puede ajustar y probar presets antes
            // de agregarlo; un plugin, su nombre y formato (abrirlo solo para mirarlo sería lento).
            e.fx_previa = None;
            let vista = match &ef {
                efectos::Efecto::Interno(k) => {
                    let fx = Arc::new(Fx::new(*k, e.motor.sample_rate));
                    let v = efectos::vista(&fx, e.sr());
                    e.fx_previa = Some((i as usize, fx));
                    v
                }
                otro => Dispositivo {
                    nombre: otro.nombre().into(),
                    activo: true,
                    formato: otro.detalle().split(" · ").nth(1).unwrap_or("").into(),
                    ..Default::default()
                },
            };
            w.set_vista_efecto(vista);
        });
    }
    // Perillas y presets de la vista previa (se actualiza en su lugar, como las tarjetas).
    let previa: Rc<dyn Fn(&slint::Weak<Ventana>, &Estado, SharedString)> = Rc::new(|debil, e, preset| {
        let (Some(w), Some((_, fx))) = (debil.upgrade(), e.fx_previa.as_ref()) else { return };
        let mut nuevo = efectos::vista(fx, e.sr());
        nuevo.preset = preset;
        conservar_perillas(w.get_vista_efecto(), &mut nuevo);
        w.set_vista_efecto(nuevo);
    });
    {
        let (estado, debil, previa) = (estado.clone(), ventana.as_weak(), previa.clone());
        ventana.on_previa_parametro(move |k, t| {
            let e = estado.borrow();
            let Some((_, fx)) = &e.fx_previa else { return };
            if let (Some(&(_, min, max, _)), Some(p)) = (fx.defs().get(k as usize), fx.params.get(k as usize)) {
                p.set(efectos::de_perilla(t, min, max));
            }
            let preset = debil.upgrade().map(|w| w.get_vista_efecto().preset).unwrap_or_default();
            previa(&debil, &e, preset);
        });
    }
    {
        let (estado, debil, previa) = (estado.clone(), ventana.as_weak(), previa.clone());
        ventana.on_previa_reiniciar(move |k| {
            let e = estado.borrow();
            let Some((_, fx)) = &e.fx_previa else { return };
            if let (Some(&(_, _, _, d)), Some(p)) = (fx.defs().get(k as usize), fx.params.get(k as usize)) {
                p.set(d);
            }
            let preset = debil.upgrade().map(|w| w.get_vista_efecto().preset).unwrap_or_default();
            previa(&debil, &e, preset);
        });
    }
    {
        let (estado, debil, previa) = (estado.clone(), ventana.as_weak(), previa.clone());
        ventana.on_previa_accion(move |id| {
            let e = estado.borrow();
            let Some((_, fx)) = &e.fx_previa else { return };
            let Some(k) = id.strip_prefix("preset:").and_then(|k| k.parse::<usize>().ok()) else { return };
            let nombre = presets::aplicar(fx, k).filter(|_| k > 0).unwrap_or_default();
            previa(&debil, &e, nombre.into());
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_agregar_efecto_en(move |i, destino| {
            let Some(w) = debil.upgrade() else { return };
            match destino.as_str() {
                "master" => {
                    estado.borrow_mut().elegido = -1;
                    w.set_elegido(-1);
                }
                "nueva" => {
                    let mut e = estado.borrow_mut();
                    let es_instrumento = e.catalogo.get(i as usize).is_some_and(|x| x.detalle().starts_with("Instrumento"));
                    e.paso();
                    e.agregar_vacia(if es_instrumento { TipoPista::Instrumento } else { TipoPista::Audio });
                    let k = e.pistas.len() as i32 - 1;
                    e.elegido = k;
                    w.set_elegido(k);
                    w.set_total(e.total());
                }
                _ => {}
            }
            w.invoke_agregar_dispositivo(i);
            let e = estado.borrow();
            e.refrescar_dispositivos();
            w.set_detalle(e.detalle().into());
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_buscar_efecto(move |texto| {
            let mut e = estado.borrow_mut();
            e.filtro_efectos = texto.to_string();
            if let Some(w) = debil.upgrade() {
                w.set_tipos(ModelRc::new(VecModel::from(efectos::tipos(&e.catalogo, &e.filtro_efectos))));
            }
        });
    }
    {
        let estado = estado.clone();
        ventana.on_cambiar_color(move |k| {
            let mut e = estado.borrow_mut();
            let i = e.elegido;
            e.paso();
            if let (Ok(i), Some(&c)) = (usize::try_from(i), COLORES.get(k as usize))
                && let Some(p) = e.pistas.get_mut(i)
            {
                p.color = c;
                let canal = e.canal(i);
                e.canales.set_row_data(i, canal);
            }
        });
    }

    {
        let estado = estado.clone();
        ventana.on_restablecer_dispositivo(move |d| {
            let e = estado.borrow();
            if let Some(f) = e.fx_elegidos().get(d as usize) {
                for (p, def) in f.params.iter().zip(f.defs()) {
                    p.set(def.3);
                }
                e.refrescar_dispositivo(d as usize);
            }
        });
    }

    // ── Regiones ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_region_presionar(move |p, r, modo| {
            let mut e = estado.borrow_mut();
            e.cerrar_gesto();
            e.presionar_region(p as usize, r as usize, modo);
            e.notas_elegidas.clear();
            if let Some(w) = debil.upgrade() {
                w.set_hay_region(true);
                refrescar_roll(&e, &w);
            }
        });
    }
    {
        let estado = estado.clone();
        ventana.on_region_mover(move |p, r, t| {
            let mut e = estado.borrow_mut();
            e.gesto();
            e.mover_elegidas(p as usize, r as usize, t);
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_region_soltar(move |p, _| {
            let mut e = estado.borrow_mut();
            // Si quedaron junto a otra región (o encima), se funden.
            e.soltar_elegidas(p as usize);
            e.cerrar_gesto();
            if let Some(w) = debil.upgrade() {
                w.set_total(e.total());
                w.set_estado(
                    format!(
                        "Región movida en «{}»",
                        e.pistas.get(p as usize).map_or("", |x| x.nombre.as_str())
                    )
                    .into(),
                );
            }
        });
    }
    {
        let estado = estado.clone();
        ventana.on_region_recortar(move |p, r, lado, t| {
            let mut e = estado.borrow_mut();
            e.gesto();
            e.recortar_region(p as usize, r as usize, lado == 0, t);
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_region_cortar(move |p, r, t| {
            let mut e = estado.borrow_mut();
            e.paso();
            let ok = e.cortar_region(p as usize, r as usize, t);
            if let Some(w) = debil.upgrade() {
                w.set_hay_region(e.seleccion.is_some());
                w.set_estado(
                    if ok {
                        "Región dividida"
                    } else {
                        "El corte cae en el borde de la región"
                    }
                    .into(),
                );
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_region_borrar(move |p, r| {
            let mut e = estado.borrow_mut();
            e.paso();
            let n = if e.elegida(p as usize, r as usize) && e.elegidas().len() > 1 {
                e.borrar_elegidas()
            } else {
                e.borrar_region(p as usize, r as usize);
                1
            };
            if let Some(w) = debil.upgrade() {
                w.set_hay_region(false);
                w.set_total(e.total());
                w.set_estado(if n == 1 { "Región eliminada".to_string() } else { format!("{n} regiones eliminadas") }.into());
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_region_duplicar(move |p, r| {
            let mut e = estado.borrow_mut();
            e.paso();
            let n = if e.elegida(p as usize, r as usize) && e.elegidas().len() > 1 {
                e.duplicar_elegidas()
            } else {
                e.duplicar_region(p as usize, r as usize);
                1
            };
            if let Some(w) = debil.upgrade() {
                w.set_total(e.total());
                w.set_estado(if n == 1 { "Región duplicada".to_string() } else { format!("{n} regiones duplicadas") }.into());
            }
        });
    }

    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_seleccionar_zona(move |t0, t1, y0, y1, sumar, primera| {
            let mut e = estado.borrow_mut();
            e.seleccionar_zona(t0, t1, y0, y1, sumar, primera);
            if let Some(w) = debil.upgrade() {
                let n = e.elegidas().len();
                w.set_hay_region(n > 0);
                // Un clic suelto (recuadro sin tamaño) solo quita lo elegido, sin aviso.
                if (t1 - t0).abs() > 1e-6 || (y1 - y0).abs() > 1e-3 {
                    w.set_estado(if n == 0 { "Ninguna región en el recuadro".to_string() } else if n == 1 { "1 región elegida".to_string() } else { format!("{n} regiones elegidas: arrástralas juntas, Supr las borra, Ctrl+D las duplica") }.into());
                }
            }
        });
    }

    // ── Transporte ──
    {
        let motor = motor.clone();
        ventana.on_reproducir(move || {
            let sonando = !motor.playing.load(Relaxed);
            motor.playing.store(sonando, Relaxed);
        });
    }
    {
        let motor = motor.clone();
        ventana.on_detener(move || {
            // Si había una cuenta previa en curso, no arranca después.
            motor.cuenta.store(0, Relaxed);
            motor.grabar_tras_cuenta.store(false, Relaxed);
            motor.playing.store(false, Relaxed);
            motor.pos.store(0, Relaxed);
        });
    }
    {
        let motor = motor.clone();
        ventana.on_ir_al_inicio(move || motor.pos.store(0, Relaxed));
    }
    {
        let (estado, motor) = (estado.clone(), motor.clone());
        ventana.on_ir_al_final(move || {
            let fin = estado
                .borrow()
                .pistas
                .iter()
                .flat_map(|p| &p.clips)
                .map(|c| c.end())
                .max()
                .unwrap_or(0);
            motor.pos.store(fin, Relaxed);
        });
    }
    {
        let (motor, debil) = (motor.clone(), ventana.as_weak());
        ventana.on_alternar_loop(move || {
            let loop_on = !motor.looping.load(Relaxed);
            motor.looping.store(loop_on, Relaxed);
            if let Some(w) = debil.upgrade() {
                w.set_loop(loop_on);
                w.set_estado(
                    if loop_on {
                        "Loop activado"
                    } else {
                        "Loop desactivado"
                    }
                    .into(),
                );
            }
        });
    }
    {
        let (motor, debil) = (motor.clone(), ventana.as_weak());
        ventana.on_quitar_loop(move || {
            motor.looping.store(false, Relaxed);
            motor.loop_start.store(0, Relaxed);
            motor.loop_end.store(0, Relaxed);
            if let Some(w) = debil.upgrade() {
                w.set_loop(false);
                w.set_loop_inicio(0.0);
                w.set_loop_fin(0.0);
                w.set_estado("Zona del loop quitada: arrastra en la regla para marcar otra".into());
            }
        });
    }
    {
        // Zona del loop marcada en la regla: queda encendido. Moverla o estirarla no lo enciende.
        let (motor, debil) = (motor.clone(), ventana.as_weak());
        ventana.on_cambiar_loop(move |a, b, encender| {
            let (a, b) = (a.max(0.0), b.max(0.0));
            if b - a < 0.01 {
                return;
            }
            motor.loop_start.store((a * sr as f32) as u64, Relaxed);
            motor.loop_end.store((b * sr as f32) as u64, Relaxed);
            if encender {
                motor.looping.store(true, Relaxed);
            }
            let encendido = motor.looping.load(Relaxed);
            if let Some(w) = debil.upgrade() {
                w.set_loop(encendido);
                w.set_loop_inicio(a);
                w.set_loop_fin(b);
                let compas = |t: f32| {
                    let (n, u) = metrica();
                    let tiempos = t * bpm() / 60.0 * u as f32 / 4.0;
                    format!("{}.{}", (tiempos / n as f32) as u32 + 1, (tiempos as u32) % n + 1)
                };
                w.set_estado(format!("Loop de {} a {} ({:.2} s){}", compas(a), compas(b), b - a, if encendido { " · L, doble clic o clic derecho en la barra lo apaga" } else { " (apagado)" }).into());
            }
        });
    }
    {
        let (motor, debil) = (motor.clone(), ventana.as_weak());
        ventana.on_alternar_metronomo(move || {
            let on = !motor.metronome.load(Relaxed);
            motor.metronome.store(on, Relaxed);
            if let Some(w) = debil.upgrade() {
                w.set_metronomo(on);
                w.set_estado(
                    if on {
                        "Metrónomo activado"
                    } else {
                        "Metrónomo desactivado"
                    }
                    .into(),
                );
            }
        });
    }
    {
        let motor = motor.clone();
        ventana.on_mover_cursor(move |s| motor.pos.store((s.max(0.0) * sr as f32) as u64, Relaxed));
    }

    // ── Biblioteca ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_abrir_carpeta(move |ruta| {
            let mut e = estado.borrow_mut();
            e.abrir_carpeta(PathBuf::from(ruta.as_str()));
            if let Some(w) = debil.upgrade() {
                e.vista_navegador(&w);
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_subir(move || {
            let mut e = estado.borrow_mut();
            if let Some(padre) = e.carpeta.parent().map(Path::to_path_buf) {
                e.abrir_carpeta(padre);
                if let Some(w) = debil.upgrade() {
                    e.vista_navegador(&w);
                }
            }
        });
    }
    let (enviar_importacion, recibir_importacion) = mpsc::channel::<Importacion>();
    let (enviar_audio, recibir_audio) = mpsc::channel::<importar::AudioImportado>();
    let (enviar_tono, recibir_tono) = mpsc::channel::<tono::TonoListo>();
    let (enviar_sep, recibir_sep) = mpsc::channel::<separar::Separacion>();
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        let enviar = enviar_sep.clone();
        ventana.on_separar_iniciar(move |mascara, resto, gpu| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let cancelar = Arc::new(std::sync::atomic::AtomicBool::new(false));
            match e.separar_region(mascara.max(0) as u32, resto, gpu, &enviar, cancelar.clone()) {
                Ok(t) => {
                    e.sep_cancelar = Some(cancelar);
                    w.set_sep_activo(true);
                    w.set_sep_progreso(0.0);
                    w.set_sep_texto(t.clone().into());
                    w.set_estado(t.into());
                }
                Err(t) => w.set_estado(t.into()),
            }
        });
    }
    {
        let estado = estado.clone();
        ventana.on_separar_cancelar(move || {
            if let Some(c) = &estado.borrow().sep_cancelar {
                c.store(true, Relaxed);
            }
        });
    }
    {
        let debil = ventana.as_weak();
        let enviar = enviar_sep.clone();
        ventana.on_separar_instalar(move |cual| {
            let Some(w) = debil.upgrade() else { return };
            w.set_sep_instalando(true);
            w.set_sep_log(if cual == "gpu" { "preparando (la descarga es grande, puede tardar)…" } else { "descargando y compilando (unos minutos)…" }.into());
            separar::instalar(&cual, &enviar);
        });
    }
    // Navegador: favoritas, búsqueda y escucha previa (se lee en otro hilo).
    let (enviar_previa, recibir_previa) = mpsc::channel::<(String, Result<engine::AudioLeido, String>)>();
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_alternar_favorita(move |ruta| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let nombre = if ruta.is_empty() { e.carpeta.clone() } else { PathBuf::from(ruta.as_str()) };
            let nombre = nombre.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string());
            let ahora = e.alternar_favorita(ruta.as_str());
            e.vista_navegador(&w);
            w.set_estado(if ahora { format!("«{nombre}» en tus favoritas") } else { format!("«{nombre}» ya no es favorita") }.into());
        });
    }
    {
        let estado = estado.clone();
        ventana.on_buscar_archivos(move |texto| estado.borrow_mut().buscar_archivos(texto.as_str()));
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        let enviar = enviar_previa.clone();
        ventana.on_escuchar_archivo(move |ruta| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            // Vacío o el mismo que suena: parar.
            let sonando = e.estado_previa().0;
            if ruta.is_empty() || (sonando && e.previa.as_ref().is_some_and(|p| p.ruta == ruta.as_str())) {
                e.parar_previa();
                e.previa_pedida.clear();
                return;
            }
            e.parar_previa();
            let ruta = ruta.to_string();
            let p = PathBuf::from(&ruta);
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mid") || x.eq_ignore_ascii_case("midi")) {
                return;
            }
            e.previa_pedida = ruta.clone();
            w.set_previa_nombre(p.file_name().map_or(String::new(), |n| n.to_string_lossy().to_string()).into());
            w.set_previa_info("leyendo…".into());
            let enviar = enviar.clone();
            std::thread::spawn(move || {
                let r = engine::decode_info(&p, sr).map_err(|e| format!("{e:#}"));
                let _ = enviar.send((ruta, r));
            });
        });
    }
    {
        let estado = estado.clone();
        ventana.on_previa_auto_cambio(move |v| {
            let mut e = estado.borrow_mut();
            e.ajustes.previa_auto = Some(v);
            e.ajustes.guardar();
        });
    }
    {
        let estado = estado.clone();
        ventana.on_previa_ir(move |x| {
            let e = estado.borrow();
            if let Some(p) = &e.previa {
                e.motor.preview_pos.store((x.clamp(0.0, 1.0) * p.audio.len() as f32) as u64, Relaxed);
                if !e.estado_previa().0 || e.motor.preview.load().is_none() {
                    e.motor.preview.store(Some(p.audio.clone()));
                }
            }
        });
    }
    {
        // Un archivo arrastrado desde el navegador: a la pista donde se soltó (si es de audio), en
        // el tiempo donde se soltó; si no, a una pista nueva.
        let (estado, debil, motor) = (estado.clone(), ventana.as_weak(), motor.clone());
        let (enviar, progreso) = (enviar_audio.clone(), enviar_importacion.clone());
        ventana.on_soltar_archivo(move |ruta, destino, tiempo| {
            let Some(w) = debil.upgrade() else { return };
            let p = PathBuf::from(ruta.as_str());
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mid") || x.eq_ignore_ascii_case("midi")) {
                w.invoke_agregar(ruta);
                return;
            }
            let e = estado.borrow();
            let pista = usize::try_from(destino).ok().filter(|&i| e.pistas.get(i).is_some_and(|p| p.tipo == TipoPista::Audio));
            if destino >= 0 && pista.is_none() {
                w.set_estado("Esa pista no es de audio: el archivo va a una pista nueva".into());
            }
            let inicio = if tiempo >= 0.0 { (tiempo as f64 * sr as f64) as u64 } else if pista.is_some() { motor.pos.load(Relaxed) } else { 0 };
            let modo = if pista.is_some() { importar::EN_LA_ELEGIDA } else { 0 };
            w.set_estado(format!("Importando «{}»…", importar::nombre(&p)).into());
            let (enviar, progreso) = (enviar.clone(), progreso.clone());
            std::thread::spawn(move || {
                let archivos = importar::decodificar(&[p], sr);
                let _ = progreso.send(Importacion::Progreso("Colocando el audio…".into()));
                let _ = enviar.send(importar::AudioImportado { modo, pista, inicio, archivos });
            });
        });
    }
    // Los archivos se decodifican en otro hilo; el reloj de la interfaz los recibe y crea la pista.
    let (enviar, recibir) = mpsc::channel::<(String, Decodificado)>();
    // Audio de los videos (pistas de video), decodificado en otro hilo como el resto.
    let (enviar_video, recibir_video) = mpsc::channel::<(String, Decodificado)>();
    // Un sampler (librería) cargado en otro hilo vuelve con los parámetros de su pista.
    let (enviar_sampler, recibir_sampler) =
        mpsc::channel::<(Arc<Params>, String, Result<Arc<Sampler>, String>)>();

    // Importación de proyectos anteriores en otro hilo.

    // Exportación de la mezcla en otro hilo: vuelve la ruta escrita o el error.
    let (enviar_exportacion, recibir_exportacion) = mpsc::channel::<Result<String, String>>();

    // Abrir una canción: reemplaza todo lo abierto y pone la interfaz al día.
    let abrir_cancion: Rc<dyn Fn(&Path)> = {
        let (estado, debil, motor, enviar_sampler) = (
            estado.clone(),
            ventana.as_weak(),
            motor.clone(),
            enviar_sampler.clone(),
        );
        Rc::new(move |dir: &Path| {
            let Some(w) = debil.upgrade() else { return };
            motor.playing.store(false, Relaxed);
            motor.pos.store(0, Relaxed);
            let mut e = estado.borrow_mut();
            match e.abrir(dir) {
                Ok((libs, avisos)) => {
                    let mut descargas: Vec<String> = vec![];
                    for (params, nombre, carga) in libs {
                        if let cancion::Carga::Clasico(c) = &carga {
                            let d = format!("{} ({} MB)", c.name, c.mb);
                            if !descargas.contains(&d) {
                                descargas.push(d);
                            }
                        }
                        let enviar = enviar_sampler.clone();
                        std::thread::spawn(move || {
                            let r = cargar_instrumento(carga, sr).map(Arc::new);
                            let _ = enviar.send((params, nombre, r));
                        });
                    }
                    let k = if e.pistas.is_empty() { -1 } else { 0 };
                    e.elegido = k;
                    w.set_elegido(k);
                    e.refrescar_dispositivos();
                    w.set_detalle(e.detalle().into());
                    w.set_master(canal_master(&motor));
                    w.set_total(e.total());
                    w.set_loop(motor.looping.load(Relaxed));
                    w.set_loop_inicio(motor.loop_start.load(Relaxed) as f32 / sr as f32);
                    w.set_loop_fin(motor.loop_end.load(Relaxed) as f32 / sr as f32);
                    w.set_metronomo(motor.metronome.load(Relaxed));
                    w.set_hay_region(false);
                    w.set_titulo_cancion(e.titulo().into());
                    w.set_hay_cancion_abierta(true);
                    w.set_ver_bienvenida(false);
                    let mut texto = format!("«{}» abierta: {} pistas", e.titulo(), e.pistas.len());
                    if !avisos.is_empty() {
                        texto += &format!(
                            " · {} {}",
                            avisos.len(),
                            if avisos.len() == 1 { "aviso" } else { "avisos" }
                        );
                        w.set_titulo_avisos(
                            format!("«{}»: lo que no se pudo cargar", e.titulo()).into(),
                        );
                        w.set_avisos(ModelRc::new(VecModel::from(
                            avisos.iter().map(SharedString::from).collect::<Vec<_>>(),
                        )));
                        w.invoke_mostrar_avisos();
                    }
                    if !descargas.is_empty() {
                        texto += &format!(
                            " · descargando {} (suenan al terminar)",
                            descargas.join(", ")
                        );
                    }
                    w.set_estado(texto.into());
                }
                Err(err) => {
                    w.set_estado(format!("No se pudo abrir {}: {err:#}", dir.display()).into())
                }
            }
        })
    };
    {
        let (debil, enviar) = (ventana.as_weak(), enviar.clone());
        let estado_midi = estado.clone();
        ventana.on_agregar(move |ruta| {
            let ruta = PathBuf::from(ruta.as_str());
            // Archivos MIDI: pistas de instrumento con sus notas.
            if ruta
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("mid") || x.eq_ignore_ascii_case("midi"))
            {
                let Some(w) = debil.upgrade() else { return };
                let mut e = estado_midi.borrow_mut();
                match importar_midi(&mut e, &ruta) {
                    Ok(n) => {
                        w.set_total(e.total());
                        w.set_estado(
                            format!(
                                "MIDI importado: {n} {}",
                                if n == 1 { "pista" } else { "pistas" }
                            )
                            .into(),
                        );
                    }
                    Err(err) => {
                        w.set_estado(format!("No se pudo importar el MIDI: {err:#}").into())
                    }
                }
                return;
            }
            let nombre = ruta
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if let Some(w) = debil.upgrade() {
                w.set_estado(format!("Cargando «{nombre}»…").into());
            }
            let enviar = enviar.clone();
            std::thread::spawn(move || {
                let r = engine::decode(&ruta, sr).map_err(|e| format!("{e:#}"));
                let _ = enviar.send((nombre, r));
            });
        });
    }

    // ── Acciones de los menús, atajos y clics derechos (una sola función para todos) ──
    let ejecutar: Rc<dyn Fn(&str)> = {
        let (estado, debil, motor) = (estado.clone(), ventana.as_weak(), motor.clone());
        let (enviar_video, abrir_cancion, enviar_exportacion, enviar_importacion) = (
            enviar_video.clone(),
            abrir_cancion.clone(),
            enviar_exportacion.clone(),
            enviar_importacion.clone(),
        );
        Rc::new(move |id: &str| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let cursor = motor.pos.load(Relaxed) as f32 / sr as f32;
            match id {
                "nueva" => {
                    motor.playing.store(false, Relaxed);
                    motor.pos.store(0, Relaxed);
                    e.vaciar();
                    e.elegido = -1;
                    w.set_elegido(-1);
                    e.refrescar_dispositivos();
                    w.set_master(canal_master(&motor));
                    w.set_total(0.0);
                    w.set_hay_region(false);
                    e.dir = None;
                    e.original = None;
                    e.meta = Default::default();
                    w.set_titulo_cancion("".into());
                    w.set_hay_cancion_abierta(true);
                    w.set_ver_bienvenida(false);
                    w.set_estado("Canción nueva: crea pistas con clic derecho, importa audio (Ctrl+I) o usa la biblioteca".into());
                }
                "guardar" | "guardar-como" => {
                    let dir = match (&e.dir, id) {
                        (Some(d), "guardar") => d.clone(),
                        _ => {
                            let raiz = e.ajustes.carpeta_proyectos();
                            let _ = std::fs::create_dir_all(&raiz);
                            let sugerido = if e.meta.title.is_empty() {
                                "Mi canción".to_string()
                            } else {
                                e.meta.title.clone()
                            };
                            drop(e);
                            let Some(ruta) = dialogo::Dialogo::new(id)
                                .set_title("Guardar canción")
                                .set_directory(&raiz)
                                .set_file_name(&sugerido)
                                .save_file()
                            else {
                                return;
                            };
                            e = estado.borrow_mut();
                            // La canción es una carpeta con ese nombre.
                            let dir = ruta.with_extension("");
                            if e.meta.title.is_empty() || id == "guardar-como" {
                                e.meta.title = dir
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string();
                            }
                            dir
                        }
                    };
                    match e.guardar(&dir) {
                        Ok(()) => {
                            w.set_titulo_cancion(e.titulo().into());
                            w.set_estado(format!("Guardada en {}", dir.display()).into());
                            if e.cerrar_al_guardar {
                                salir(&w);
                            }
                        }
                        Err(err) => w.set_estado(format!("No se pudo guardar: {err:#}").into()),
                    }
                }
                "abrir" => {
                    let raiz = e.ajustes.carpeta_proyectos();
                    drop(e);
                    let Some(ruta) = dialogo::Dialogo::new(id)
                        .set_title("Abrir canción")
                        .add_filter("Canción de QUANTUM", &["qtm", "qproj"])
                        .set_directory(&raiz)
                        .pick_file()
                    else {
                        return;
                    };
                    abrir_cancion(&project::carpeta_de(&ruta));
                }
                "refrescar-bienvenida" => {
                    w.set_recientes(ModelRc::new(VecModel::from(
                        proyecto::recientes()
                            .iter()
                            .filter_map(|d| proyecto::ficha(d))
                            .map(Ficha::from)
                            .collect::<Vec<_>>(),
                    )));
                    let raiz = e.ajustes.carpeta_proyectos();
                    w.set_proyectos(ModelRc::new(VecModel::from(puente::lista::<_, Ficha>(proyecto::listar(&raiz)))));
                    w.set_carpeta_proyectos(raiz.to_string_lossy().to_string().into());
                }
                "importar" => {
                    drop(e);
                    let elegidos = dialogo::Dialogo::new(id)
                        .set_title("Importar audio")
                        .add_filter("Audio", &importar::extensiones_dialogo())
                        .set_directory(biblioteca::carpeta_inicial())
                        .pick_files()
                        .unwrap_or_default();
                    if elegidos.is_empty() {
                        return;
                    }
                    let mut e = estado.borrow_mut();
                    // La pista elegida sirve de destino si es de audio.
                    let pista = usize::try_from(e.elegido)
                        .ok()
                        .and_then(|i| e.pistas.get(i))
                        .filter(|p| p.tipo == TipoPista::Audio)
                        .map_or(String::new(), |p| p.nombre.clone());
                    let nombres: Vec<String> = elegidos.iter().map(|r| importar::nombre(r)).collect();
                    let lista = if nombres.len() <= 4 {
                        nombres.join(", ")
                    } else {
                        format!("{} y {} más", nombres[..3].join(", "), nombres.len() - 3)
                    };
                    w.set_importar_cuantos(elegidos.len() as i32);
                    w.set_importar_nombres(lista.into());
                    w.set_importar_pista(pista.into());
                    e.importar_rutas = elegidos;
                    w.invoke_mostrar_importar();
                }
                // Salir: si hay cambios sin guardar, pregunta antes.
                "salir" => {
                    if e.grabando() {
                        let aviso = e.terminar_grabacion();
                        w.set_grabando(false);
                        w.set_estado(aviso.into());
                    }
                    if e.cambios != e.guardado && !e.pistas.is_empty() {
                        w.set_cerrar_cancion(e.titulo().into());
                        w.invoke_mostrar_cerrar();
                    } else {
                        salir(&w);
                    }
                }
                "config-audio" => {
                    w.set_nucleos(e.motor.nucleos as i32);
                    w.set_multinucleo(e.motor.multinucleo.load(Relaxed));
                    w.set_autoguardado(e.ajustes.autoguardado.unwrap_or(5) as i32);
                    w.invoke_mostrar_config_audio();
                }
                "duplicar-pista" | "duplicar-pista-vacia" => {
                    let Ok(i) = usize::try_from(e.elegido) else { return };
                    e.paso();
                    if let Some(k) = e.duplicar_pista(i, id == "duplicar-pista") {
                        e.elegido = k as i32;
                        w.set_elegido(k as i32);
                        e.refrescar_dispositivos();
                        w.set_total(e.total());
                        w.set_estado(format!("Pista duplicada: «{}»{}", e.pistas[k].nombre, if id == "duplicar-pista" { "" } else { " (sin regiones)" }).into());
                    }
                }
                "renombrar-pista" => {
                    let Some(i) = usize::try_from(e.elegido).ok().filter(|&i| i < e.pistas.len()) else { return };
                    e.pedido = Some(Pedido::NombrePista(i));
                    w.set_pedir_titulo("Nombre de la pista".into());
                    w.set_pedir_valor(e.pistas[i].nombre.as_str().into());
                    w.set_pedir_ayuda("También: doble clic en el nombre de la pista (en la cabecera o en el mixer).".into());
                    w.invoke_mostrar_pedir();
                }
                "ver-automatizacion" => {
                    let i = e.elegido;
                    drop(e);
                    if i >= 0 {
                        w.invoke_auto_alternar(i);
                    }
                }
                "dim-solo" | "dim-10" | "dim-20" | "dim-30" => {
                    let a = &mut e.ajustes;
                    match id {
                        "dim-solo" => a.dim_solo = Some(!a.dim_solo.unwrap_or(false)),
                        _ => {
                            a.dim_solo = Some(true);
                            a.dim_db = Some(-(id[4..].parse::<f32>().unwrap_or(20.0)));
                        }
                    }
                    e.ajustes.guardar();
                    e.aplicar_metronomo();
                    e.vista_metronomo(&w);
                    let a = &e.ajustes;
                    w.set_estado(if a.dim_solo.unwrap_or(false) { format!("Dim Solo: con una pista en solo, las demás bajan {:.0} dB", -a.dim_db.unwrap_or(-20.0)) } else { "Dim Solo apagado: el solo calla a las demás".to_string() }.into());
                }
                "separar" => {
                    if e.seleccion.and_then(|(i, j)| e.pistas.get(i)?.clips.get(j)?.buf().cloned()).is_none() {
                        w.set_estado("Elige una región de audio para separarla".into());
                        return;
                    }
                    w.set_separador_cpu(separar::instalado_cpu().is_some());
                    w.set_separador_gpu(separar::instalado_gpu().is_some());
                    if separar::instalado_gpu().is_none() {
                        w.set_sep_usar_gpu(false);
                    }
                    w.invoke_mostrar_separar();
                }
                "igualar-voces" => e.abrir_sync(&w),
                "aprender-vol" | "aprender-pan" => {
                    let d = format!("{}:{}", if id == "aprender-vol" { "vol" } else { "pan" }, e.elegido);
                    let t = e.aprender(d);
                    w.set_estado(t.into());
                }
                "olvidar-controles" => {
                    let i = e.elegido;
                    let n = e.olvidar_controles(i);
                    w.set_estado(if n == 0 { "Esa pista no tenía controles MIDI".to_string() } else { format!("{n} control(es) MIDI olvidado(s)") }.into());
                    e.vista_inspector(&w);
                }
                "auto-escribir" => {
                    if let Some(p) = usize::try_from(e.elegido).ok().and_then(|i| e.pistas.get_mut(i)) {
                        p.auto_escribir = true;
                        p.auto_apagada = false;
                        p.auto_visible = true;
                        p.auto_param = 0;
                        let n = p.nombre.clone();
                        e.reconstruir_grafo();
                        e.acomodar();
                        e.vista_inspector(&w);
                        w.set_estado(format!("«{n}» en «Escribir»: dale play y mueve la perilla o el fader").into());
                    }
                }
                "subir-pista" | "bajar-pista" => {
                    let Ok(i) = usize::try_from(e.elegido) else { return };
                    let j = if id == "subir-pista" { i.checked_sub(1) } else { Some(i + 1).filter(|&j| j < e.pistas.len()) };
                    if let Some(j) = j {
                        e.paso();
                        e.mover_pista(i, j);
                        w.set_elegido(j as i32);
                    }
                }
                "config-metronomo" => {
                    e.vista_metronomo(&w);
                    w.invoke_mostrar_metronomo();
                }
                // Pista bus: recibe envíos de otras pistas (para una reverb o un grupo compartidos).
                "nueva-bus" => {
                    e.paso();
                    let i = e.nueva_bus();
                    e.elegido = i as i32;
                    w.set_elegido(i as i32);
                    e.refrescar_dispositivos();
                    w.set_estado(format!("«{}» creado: en el mixer, «+ Envío» de cada pista le manda señal", e.pistas[i].nombre).into());
                }
                "alternar-multinucleo" => {
                    let v = !e.motor.multinucleo.load(Relaxed);
                    e.motor.multinucleo.store(v, Relaxed);
                    e.ajustes.multinucleo = Some(v);
                    e.ajustes.guardar();
                    w.set_multinucleo(v);
                    w.set_estado(if v { format!("Pistas en {} núcleos", e.motor.nucleos) } else { "Pistas en un solo núcleo".to_string() }.into());
                }
                "dividir" => match e.seleccion {
                    Some((p, r)) => {
                        e.paso();
                        let ok = e.cortar_region(p, r, cursor);
                        w.set_estado(
                            if ok {
                                "Región dividida en el cursor"
                            } else {
                                "El cursor no está dentro de la región elegida"
                            }
                            .into(),
                        );
                    }
                    None => w.set_estado("Elige una región para dividirla".into()),
                },
                "duplicar" => {
                    if e.seleccion.is_some() {
                        e.paso();
                        let n = e.duplicar_elegidas();
                        w.set_total(e.total());
                        w.set_estado(if n == 1 { "Región duplicada".to_string() } else { format!("{n} regiones duplicadas") }.into());
                    }
                }
                "borrar-region" => {
                    if e.seleccion.is_some() {
                        e.paso();
                        let n = e.borrar_elegidas();
                        w.set_hay_region(false);
                        w.set_total(e.total());
                        w.set_estado(if n == 1 { "Región eliminada".to_string() } else { format!("{n} regiones eliminadas") }.into());
                    }
                }
                "elegir-regiones-todas" => {
                    let v: Vec<(usize, usize)> = e.pistas.iter().enumerate().flat_map(|(i, p)| (0..p.clips.len()).map(move |j| (i, j))).collect();
                    let n = v.len();
                    e.fijar_elegidas(None, v);
                    w.set_hay_region(n > 0);
                    w.set_estado(format!("{n} regiones elegidas").into());
                }
                "borrar-pista" => {
                    if let Ok(i) = usize::try_from(e.elegido) {
                        e.paso();
                        let nombre = e
                            .pistas
                            .get(i)
                            .map(|p| p.nombre.clone())
                            .unwrap_or_default();
                        e.borrar_pista(i);
                        let nuevo = if e.pistas.is_empty() {
                            -1
                        } else {
                            i.min(e.pistas.len() - 1) as i32
                        };
                        e.elegido = nuevo;
                        w.set_elegido(nuevo);
                        e.refrescar_dispositivos();
                        w.set_hay_region(false);
                        w.set_total(e.total());
                        w.set_estado(format!("Pista «{nombre}» eliminada").into());
                    }
                }
                // Agregar pistas: el popup pregunta cuántas y de qué tipo (crear_pistas las crea).
                "nueva-audio" | "nueva-instrumento" => {
                    w.set_entradas_interfaz(e.motor.in_channels as i32);
                    w.invoke_mostrar_menu_pistas(if id == "nueva-audio" { 1 } else { 2 });
                }
                "nueva-video" => {
                    drop(e);
                    let Some(ruta) = dialogo::Dialogo::new(id)
                        .set_title("Nueva pista de video")
                        .add_filter("Video", &["mp4", "m4v", "mov", "mkv", "webm"])
                        .pick_file()
                    else {
                        return;
                    };
                    let nombre = ruta
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    w.set_estado(format!("Cargando el audio de «{nombre}»…").into());
                    let enviar = enviar_video.clone();
                    std::thread::spawn(move || {
                        let r = engine::decode(&ruta, sr).map_err(|e| format!("{e:#}"));
                        let _ = enviar.send((nombre, r));
                    });
                }
                "importar-anterior" => {
                    let raiz = e.ajustes.carpeta_proyectos();
                    drop(e);
                    let Some(ruta) = dialogo::Dialogo::new(id)
                        .set_title("Importar proyecto anterior")
                        .add_filter("Canción de QUANTUM", &["qtm", "qproj"])
                        .pick_file()
                    else {
                        return;
                    };
                    let origen = project::carpeta_de(&ruta);
                    // Si ya está en la carpeta de proyectos, se abre ahí mismo.
                    if origen.starts_with(&raiz) {
                        abrir_cancion(&origen);
                        return;
                    }
                    let destino = proyecto::destino_libre(
                        &raiz,
                        &origen.file_name().unwrap_or_default().to_string_lossy(),
                    );
                    w.set_estado(
                        format!("Copiando «{}» a tu carpeta de proyectos…", origen.display())
                            .into(),
                    );
                    let enviar = enviar_importacion.clone();
                    std::thread::spawn(move || {
                        let _ = enviar.send(match proyecto::copiar_cancion(&origen, &destino) {
                            Ok(_) => Importacion::Abrir(destino),
                            Err(err) => Importacion::Error(format!(
                                "No se pudo copiar {}: {err}",
                                origen.display()
                            )),
                        });
                    });
                }
                "importar-carpeta" => {
                    let raiz = e.ajustes.carpeta_proyectos();
                    drop(e);
                    let Some(carpeta) = dialogo::Dialogo::new(id)
                        .set_title("Carpeta con proyectos anteriores")
                        .pick_folder()
                    else {
                        return;
                    };
                    w.set_estado(format!("Buscando canciones en {}…", carpeta.display()).into());
                    let enviar = enviar_importacion.clone();
                    std::thread::spawn(move || {
                        let canciones = proyecto::buscar_canciones(&carpeta, 5);
                        if canciones.is_empty() {
                            let _ = enviar.send(Importacion::Error(format!(
                                "No hay canciones de QUANTUM en {}",
                                carpeta.display()
                            )));
                            return;
                        }
                        let (mut copiadas, mut errores) = (0, Vec::new());
                        for (k, origen) in canciones.iter().enumerate() {
                            if origen.starts_with(&raiz) {
                                continue;
                            }
                            let nombre = origen
                                .file_name()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .to_string();
                            let _ = enviar.send(Importacion::Progreso(format!(
                                "Importando {}/{}: «{nombre}»…",
                                k + 1,
                                canciones.len()
                            )));
                            match proyecto::copiar_cancion(
                                origen,
                                &proyecto::destino_libre(&raiz, &nombre),
                            ) {
                                Ok(_) => copiadas += 1,
                                Err(err) => errores.push(format!("{nombre}: {err}")),
                            }
                        }
                        let _ = enviar.send(Importacion::Listo(copiadas, errores));
                    });
                }
                "grabar" => {
                    if e.grabando() {
                        let texto = e.terminar_grabacion();
                        w.set_total(e.total());
                        w.set_estado(texto.into());
                    } else {
                        match e.empezar_grabacion() {
                            Ok(t) | Err(t) => w.set_estado(t.into()),
                        }
                    }
                    w.set_grabando(e.grabando());
                }
                "deshacer" | "rehacer" => {
                    let hecho = if id == "deshacer" {
                        e.deshacer()
                    } else {
                        e.rehacer()
                    };
                    if hecho {
                        let k = e.elegido;
                        w.set_elegido(k);
                        w.set_total(e.total());
                        w.set_hay_region(false);
                        refrescar_roll(&e, &w);
                        w.set_estado(
                            if id == "deshacer" {
                                "Deshecho"
                            } else {
                                "Rehecho"
                            }
                            .into(),
                        );
                    } else {
                        w.set_estado(
                            if id == "deshacer" {
                                "No hay nada para deshacer"
                            } else {
                                "No hay nada para rehacer"
                            }
                            .into(),
                        );
                    }
                }
                "exportar-reaper" | "exportar-ardour" => {
                    // Se guarda la canción y se escribe el proyecto del otro DAW en su carpeta.
                    let Some(dir) = e.dir.clone() else {
                        w.set_estado("Guarda primero la canción (Ctrl+S): el proyecto exportado usa sus archivos de audio".into());
                        return;
                    };
                    if let Err(err) = e.guardar(&dir) {
                        w.set_estado(format!("No se pudo guardar antes de exportar: {err:#}").into());
                        return;
                    }
                    let titulo = e.titulo();
                    let r = if id == "exportar-reaper" { intercambio::exportar_reaper(&dir, &titulo) } else { intercambio::exportar_ardour(&dir, &titulo) };
                    match r {
                        Ok(ruta) => {
                            w.set_estado(format!("Exportado: {} (ábrelo en {})", ruta.display(), if id == "exportar-reaper" { "Reaper" } else { "Ardour" }).into());
                            proyecto::mostrar_carpeta(ruta.parent().unwrap_or(&dir));
                        }
                        Err(err) => w.set_estado(format!("No se pudo exportar: {err:#}").into()),
                    }
                }
                "exportar" => {
                    let fin = e
                        .pistas
                        .iter()
                        .flat_map(|p| &p.clips)
                        .map(|c| c.end())
                        .max()
                        .unwrap_or(0);
                    if fin == 0 {
                        w.set_estado("No hay nada para exportar".into());
                        return;
                    }
                    let raiz = e
                        .dir
                        .clone()
                        .unwrap_or_else(|| e.ajustes.carpeta_proyectos());
                    let nombre = format!("{}.wav", e.titulo());
                    drop(e);
                    let Some(ruta) = dialogo::Dialogo::new(id)
                        .set_title("Exportar mezcla")
                        .add_filter("WAV (24 bits)", &["wav"])
                        .add_filter("FLAC (24 bits)", &["flac"])
                        .add_filter("MP3", &["mp3"])
                        .add_filter("OGG", &["ogg"])
                        .set_directory(&raiz)
                        .set_file_name(&nombre)
                        .save_file()
                    else {
                        return;
                    };
                    let formato = match ruta
                        .extension()
                        .map(|x| x.to_string_lossy().to_lowercase())
                        .as_deref()
                    {
                        Some("flac") => project::Format::Flac24,
                        Some("mp3") => project::Format::Mp3,
                        Some("ogg") => project::Format::Ogg,
                        _ => project::Format::Wav24,
                    };
                    let ruta = if ruta.extension().is_none() {
                        ruta.with_extension(formato.ext())
                    } else {
                        ruta
                    };
                    motor.playing.store(false, Relaxed);
                    motor.cancelar.store(false, Relaxed);
                    w.set_estado(format!("Exportando «{}»…", ruta.display()).into());
                    let (m, enviar) = (motor.clone(), enviar_exportacion.clone());
                    // Un segundo de cola para que terminen las reverbs y los delays.
                    let hasta = fin + sr as u64;
                    std::thread::spawn(move || {
                        let muestras = m.bounce(0, hasta, None);
                        // Si la mezcla pasa de 0 dBFS, el archivo satura: se avisa cuánto.
                        let pico = muestras.iter().fold(0f32, |x, v| x.max(v.abs()));
                        let aviso = if pico > 1.0 {
                            format!(
                                " · ¡atención! la mezcla satura (pico {:+.1} dBFS): baja el master o usa el Limitador",
                                20.0 * pico.log10()
                            )
                        } else {
                            String::new()
                        };
                        let r = project::export(&ruta, formato, sr, &muestras)
                            .map(|_| format!("{}{aviso}", ruta.display()))
                            .map_err(|e| format!("{e:#}"));
                        let _ = enviar.send(r);
                    });
                }
                "importar-midi" => {
                    let raiz = biblioteca::carpeta_inicial();
                    drop(e);
                    let Some(ruta) = dialogo::Dialogo::new(id)
                        .set_title("Importar MIDI")
                        .add_filter("MIDI", &["mid", "midi"])
                        .set_directory(&raiz)
                        .pick_file()
                    else {
                        return;
                    };
                    let mut e = estado.borrow_mut();
                    match importar_midi(&mut e, &ruta) {
                        Ok(n) => {
                            let k = e.pistas.len() as i32 - 1;
                            e.elegido = k;
                            w.set_elegido(k);
                            e.elegir_region(Some((k as usize, 0)));
                            w.set_total(e.total());
                            w.set_hay_region(true);
                            refrescar_roll(&e, &w);
                            w.set_estado(
                                format!(
                                    "MIDI importado: {n} {}",
                                    if n == 1 { "pista" } else { "pistas" }
                                )
                                .into(),
                            );
                        }
                        Err(err) => {
                            w.set_estado(format!("No se pudo importar el MIDI: {err:#}").into())
                        }
                    }
                }
                "exportar-midi" => {
                    let raiz = e
                        .dir
                        .clone()
                        .unwrap_or_else(|| e.ajustes.carpeta_proyectos());
                    let nombre = format!("{}.mid", e.titulo());
                    drop(e);
                    let Some(ruta) = dialogo::Dialogo::new(id)
                        .set_title("Exportar MIDI")
                        .add_filter("MIDI", &["mid"])
                        .set_directory(&raiz)
                        .set_file_name(&nombre)
                        .save_file()
                    else {
                        return;
                    };
                    let e = estado.borrow();
                    match exportar_midi(&e, &ruta) {
                        Ok(n) => w.set_estado(
                            format!(
                                "MIDI exportado ({n} {}) en {}",
                                if n == 1 { "pista" } else { "pistas" },
                                ruta.display()
                            )
                            .into(),
                        ),
                        Err(err) => {
                            w.set_estado(format!("No se pudo exportar el MIDI: {err:#}").into())
                        }
                    }
                }
                "region-midi" => {
                    e.paso();
                    if let Ok(i) = usize::try_from(e.elegido) {
                        match e.nueva_region_midi(i, cursor) {
                            Some(_) => {
                                w.set_hay_region(true);
                                w.set_total(e.total());
                                w.set_pestana_panel(2);
                                w.set_ver_mixer(true);
                                refrescar_roll(&e, &w);
                            }
                            None => w.set_estado(
                                "Las regiones MIDI van en pistas de instrumento".into(),
                            ),
                        }
                    }
                }
                "borrar-notas" => {
                    e.paso();
                    e.editar_notas(|v, el, _, _| {
                        let mut k = 0;
                        v.retain(|_| {
                            let quitar = el.get(k).copied().unwrap_or(false);
                            k += 1;
                            !quitar
                        });
                        el.retain(|x| !x);
                    });
                    refrescar_roll(&e, &w);
                    w.set_estado("Notas borradas".into());
                }
                "elegir-todas" => {
                    e.pistas.iter_mut().for_each(|p| p.marcada = true);
                    e.acomodar();
                    w.set_estado(
                        format!(
                            "{} pistas elegidas: Ctrl+rueda cambia el alto de todas",
                            e.pistas.len()
                        )
                        .into(),
                    );
                }
                "agrandar" | "achicar" => {
                    if let Ok(i) = usize::try_from(e.elegido) {
                        let n = e.cambiar_alto(i, if id == "agrandar" { 1 } else { -1 });
                        let total = e.acomodar();
                        w.set_alto_total(total);
                        w.set_estado(
                            format!(
                                "Alto cambiado en {n} {}",
                                if n == 1 { "pista" } else { "pistas" }
                            )
                            .into(),
                        );
                    }
                }
                "copiar" | "cortar" => {
                    if e.seleccion.is_some() {
                        let n = e.copiar_elegidas();
                        w.set_hay_region_copiada(n > 0);
                        let que = if n == 1 { "Región".to_string() } else { format!("{n} regiones") };
                        if id == "cortar" {
                            e.paso();
                            e.borrar_elegidas();
                            w.set_hay_region(false);
                            w.set_total(e.total());
                            w.set_estado(format!("{que} {}", if n == 1 { "cortada" } else { "cortadas" }).into());
                        } else {
                            w.set_estado(format!("{que} {}", if n == 1 { "copiada" } else { "copiadas" }).into());
                        }
                    }
                }
                "pegar" => {
                    let Ok(p) = usize::try_from(e.elegido) else { return };
                    if p >= e.pistas.len() || e.copia_region.is_empty() {
                        return;
                    }
                    e.paso();
                    let n = e.pegar_en(p, (cursor * sr as f32) as u64);
                    w.set_hay_region(n > 0);
                    w.set_total(e.total());
                    w.set_estado(format!("{} en «{}»", if n == 1 { "Región pegada".to_string() } else { format!("{n} regiones pegadas") }, e.pistas[p].nombre).into());
                }
                "elegir-entrada" => {
                    // Menú de la entrada de la pista elegida (desde su cabecera o su tira del mixer).
                    let Ok(i) = usize::try_from(e.elegido) else { return };
                    let Some(p) = e.pistas.get(i) else { return };
                    let opciones = e.opciones_entrada(i);
                    if opciones.is_empty() {
                        return;
                    }
                    let actual = match p.tipo {
                        TipoPista::Audio => entradas::EntradaAudio::opciones(e.motor.in_channels).iter().position(|x| *x == p.entrada),
                        _ => Some(p.teclado.as_ref().and_then(|t| e.midi_teclados.iter().position(|n| n == t)).map_or(0, |k| k + 1)),
                    };
                    let ich = e.motor.in_channels;
                    let n = e.midi_teclados.len();
                    let info = match p.tipo {
                        TipoPista::Audio if ich == 0 => "La interfaz de audio no tiene entradas: elige una en la pantalla de bienvenida → Audio y motor".to_string(),
                        TipoPista::Audio => format!("Tu interfaz de audio tiene {ich} {}. Lo que entra por aquí se graba y se escucha con I.", if ich == 1 { "entrada" } else { "entradas" }),
                        _ if n == 0 => "No hay teclados MIDI conectados: enchufa uno por USB y aparece solo.".to_string(),
                        _ => format!("{n} {} conectado{} por USB o MIDI.", if n == 1 { "teclado o controlador" } else { "teclados o controladores" }, if n == 1 { "" } else { "s" }),
                    };
                    w.set_titulo_entrada(format!("Entrada de «{}»", p.nombre).into());
                    w.set_info_entradas(info.into());
                    w.set_entrada_actual(actual.map_or(-1, |k| k as i32));
                    w.set_opciones_entrada(ModelRc::new(VecModel::from(opciones.into_iter().map(SharedString::from).collect::<Vec<_>>())));
                    w.invoke_mostrar_menu_entrada();
                }
                "afinar" => {
                    let r = e.abrir_afinacion();
                    w.set_pestana_panel(4);
                    w.set_ver_mixer(true);
                    match r {
                        Ok(t) => {
                            e.vista_afinacion(&w);
                            w.set_estado(t.into());
                        }
                        // Sin región elegida: el editor sigue con la que tenía (si tenía).
                        Err(t) => {
                            e.vista_afinacion(&w);
                            if e.afinacion.is_none() {
                                w.set_afinacion_estado(t.clone().into());
                            }
                            w.set_estado(t.into());
                        }
                    }
                }
                "espectro" => {
                    let r = e.abrir_espectro();
                    w.set_pestana_panel(5);
                    w.set_ver_mixer(true);
                    match r {
                        Ok(t) => w.set_estado(t.into()),
                        Err(t) => {
                            if e.espectro.is_none() {
                                w.set_espectro_estado(t.clone().into());
                            }
                            w.set_estado(t.into());
                        }
                    }
                    e.vista_espectro(&w);
                }
                "copiar-cadena" => {
                    let copia: Vec<CopiaFx> =
                        e.fx_elegidos().iter().map(|f| CopiaFx::de(f)).collect();
                    let n = copia.len();
                    e.copia_cadena = copia;
                    w.set_hay_cadena_copiada(n > 0);
                    w.set_estado(
                        match n {
                            0 => "La pista no tiene efectos para copiar".to_string(),
                            1 => "Cadena copiada (1 efecto)".to_string(),
                            n => format!("Cadena copiada ({n} efectos)"),
                        }
                        .into(),
                    );
                }
                "pegar-cadena" => {
                    e.paso();
                    let srate = e.motor.sample_rate;
                    let nuevos: Vec<Arc<Fx>> =
                        e.copia_cadena.iter().filter_map(|c| c.crear(srate)).collect();
                    let n = nuevos.len();
                    if n == 0 {
                        return;
                    }
                    if let Some(fx) = e.fx_elegidos_mut() {
                        fx.extend(nuevos);
                    }
                    e.reconstruir_grafo();
                    e.refrescar_dispositivos();
                    refrescar_efectos_canal(&e, &w);
                    w.set_estado(
                        format!(
                            "{n} {} pegados al final de la cadena",
                            if n == 1 { "efecto" } else { "efectos" }
                        )
                        .into(),
                    );
                }
                "ventana-instrumento" => {
                    let pl = usize::try_from(e.elegido).ok().and_then(|i| e.pistas.get(i)).and_then(|p| p.plugin.clone());
                    match pl {
                        Some(f) => match e.ventanas.abrir(&f) {
                            Ok(()) => w.set_estado(format!("Ventana de «{}» abierta", f.nombre()).into()),
                            Err(err) => w.set_estado(err.into()),
                        },
                        None => w.set_estado("La pista elegida no suena con un instrumento de plugin".into()),
                    }
                }
                "vaciar-cadena" => {
                    e.paso();
                    if let Some(fx) = e.fx_elegidos_mut() {
                        fx.clear();
                    }
                    e.reconstruir_grafo();
                    e.refrescar_dispositivos();
                    refrescar_efectos_canal(&e, &w);
                    w.set_estado("Cadena vaciada".into());
                }
                otra => w.set_estado(format!("Acción sin implementar: {otra}").into()),
            }
        })
    };
    {
        let ejecutar = ejecutar.clone();
        ventana.on_accion(move |id| ejecutar(id.as_str()));
    }
    // Los diálogos de archivos vuelven a ejecutar la acción que los abrió, con la respuesta.
    dialogo::registrar("", ejecutar.clone());
    {
        let debil = ventana.as_weak();
        dialogo::registrar(
            "bienvenida:",
            Rc::new(move |id: &str| {
                if let Some(w) = debil.upgrade() {
                    w.invoke_accion_bienvenida(id.into());
                }
            }),
        );
    }

    // ── Pantalla de bienvenida ──
    {
        let e = estado.borrow();
        ventana.set_autor(proyecto::autor().into());
        ventana.set_carpeta_librerias(
            librerias::carpeta("")
                .to_string_lossy()
                .trim_end_matches('/')
                .to_string()
                .into(),
        );
        ventana.set_carpeta_config(
            proyecto::carpeta_config()
                .to_string_lossy()
                .to_string()
                .into(),
        );
        let dispositivos = engine::audio_devices();
        let lista = |entrada: bool| {
            ModelRc::new(VecModel::from(
                dispositivos
                    .iter()
                    .filter(|d| d.input == entrada)
                    .map(|d| DispositivoAudio {
                        id: d.id.clone().into(),
                        nombre: format!("{} · {}", d.kind, d.name).into(),
                    })
                    .collect::<Vec<_>>(),
            ))
        };
        ventana.set_salidas(lista(false));
        ventana.set_entradas_audio(lista(true));
        ventana.set_ajuste_salida(e.ajustes.salida.clone().into());
        ventana.set_ajuste_entrada(e.ajustes.entrada.clone().into());
        ventana.set_ajuste_frecuencia(e.ajustes.frecuencia as i32);
        ventana.set_ajuste_bufer(e.ajustes.bufer as i32);
        if let Some(m) = e.ajustes.ver_marca {
            ventana.set_ver_marca(m);
        }
    }
    ejecutar("refrescar-bienvenida");
    {
        let abrir_cancion = abrir_cancion.clone();
        ventana.on_abrir_cancion(move |ruta| abrir_cancion(Path::new(ruta.as_str())));
    }
    {
        // Ajustes de audio elegidos (se aplican al reiniciar el audio).
        let actualizar = {
            let (estado, debil) = (estado.clone(), ventana.as_weak());
            Rc::new(move |cambio: &dyn Fn(&mut proyecto::Ajustes)| {
                let mut e = estado.borrow_mut();
                cambio(&mut e.ajustes);
                let Some(w) = debil.upgrade() else { return };
                w.set_ajuste_salida(e.ajustes.salida.clone().into());
                w.set_ajuste_entrada(e.ajustes.entrada.clone().into());
                w.set_ajuste_frecuencia(e.ajustes.frecuencia as i32);
                w.set_ajuste_bufer(e.ajustes.bufer as i32);
                w.set_audio_cambiado(e.ajustes.audio() != e.ajustes_inicio.audio());
            })
        };
        let a = actualizar.clone();
        ventana.on_elegir_salida(move |d| a(&|x| x.salida = d.to_string()));
        let a = actualizar.clone();
        ventana.on_elegir_entrada(move |d| a(&|x| x.entrada = d.to_string()));
        let a = actualizar.clone();
        ventana.on_elegir_frecuencia(move |f| a(&|x| x.frecuencia = f.max(0) as u32));
        let a = actualizar.clone();
        ventana.on_elegir_bufer(move |b| a(&|x| x.bufer = b.max(0) as u32));
    }
    {
        let (estado, debil, ejecutar, motor) = (
            estado.clone(),
            ventana.as_weak(),
            ejecutar.clone(),
            motor.clone(),
        );
        ventana.on_accion_bienvenida(move |id| {
            let Some(w) = debil.upgrade() else { return };
            match id.as_str() {
                "nueva" => ejecutar("nueva"),
                "abrir" => ejecutar("abrir"),
                "importar-carpeta" => ejecutar("importar-carpeta"),
                "demo" => {
                    {
                        let mut e = estado.borrow_mut();
                        e.vaciar();
                        (e.dir, e.original, e.meta) = (None, None, Default::default());
                        for (nombre, frames) in demo::demo(sr) {
                            e.agregar_pista(nombre, frames);
                        }
                        let fin = (e.total() / compas_s()).ceil().max(1.0) * compas_s();
                        motor.loop_start.store(0, Relaxed);
                        motor.loop_end.store((fin * sr as f32) as u64, Relaxed);
                        motor.looping.store(true, Relaxed);
                        e.elegido = 0;
                        e.refrescar_dispositivos();
                        w.set_elegido(0);
                        w.set_detalle(e.detalle().into());
                        w.set_total(e.total());
                        (
                            w.set_loop(true),
                            w.set_loop_inicio(0.0),
                            w.set_loop_fin(fin),
                        );
                    }
                    w.set_titulo_cancion("Demostración".into());
                    w.set_hay_cancion_abierta(true);
                    w.set_ver_bienvenida(false);
                    w.set_estado("Canción de demostración: pulsa Espacio para escucharla".into());
                }
                "cambiar-carpeta" => {
                    let actual = estado.borrow().ajustes.carpeta_proyectos();
                    if let Some(d) = dialogo::Dialogo::new(format!("bienvenida:{id}"))
                        .set_title("Carpeta de proyectos")
                        .set_directory(&actual)
                        .pick_folder()
                    {
                        {
                            let mut e = estado.borrow_mut();
                            e.ajustes.carpeta_proyectos = Some(d);
                            e.ajustes.guardar();
                        }
                        ejecutar("refrescar-bienvenida");
                    }
                }
                "ver-proyectos" => {
                    proyecto::mostrar_carpeta(&estado.borrow().ajustes.carpeta_proyectos())
                }
                "ver-librerias" => proyecto::mostrar_carpeta(&librerias::carpeta("")),
                "ver-config" => proyecto::mostrar_carpeta(&proyecto::carpeta_config()),
                "aplicar-audio" => {
                    // Se guarda la canción (si ya tiene carpeta) y QUANTUM se vuelve a abrir con ella.
                    let mut e = estado.borrow_mut();
                    e.ajustes.guardar();
                    let dir = e.dir.clone();
                    if let Some(d) = &dir
                        && let Err(err) = e.guardar(d)
                    {
                        w.set_estado(
                            format!("No se pudo guardar antes de reiniciar: {err:#}").into(),
                        );
                        return;
                    }
                    drop(e);
                    if let Ok(exe) = std::env::current_exe()
                        && !dialogo::sin_dialogos()
                    {
                        let mut c = std::process::Command::new(exe);
                        if let Some(d) = &dir {
                            c.arg(d);
                        }
                        if c.spawn().is_ok() {
                            let _ = slint::quit_event_loop();
                        }
                    }
                }
                _ => {}
            }
        });
    }
    {
        // Elegir la pista y aplicar la acción en el mismo paso (el clic derecho elige y actúa).
        let (ejecutar, estado, debil) = (ejecutar.clone(), estado.clone(), ventana.as_weak());
        ventana.on_accion_pista(move |i, id| {
            // Cambiar el nombre (desde la cabecera o el mixer): «renombrar:Nombre nuevo».
            if let Some(nombre) = id.strip_prefix("renombrar:") {
                let nombre = nombre.trim();
                let mut e = estado.borrow_mut();
                let Some(viejo) = usize::try_from(i).ok().and_then(|k| e.pistas.get(k)).map(|p| p.nombre.clone()) else { return };
                if nombre.is_empty() || nombre == viejo {
                    return;
                }
                e.paso();
                e.pistas[i as usize].nombre = nombre.to_string();
                e.refrescar_canales();
                if let Some(w) = debil.upgrade() {
                    w.set_detalle(e.detalle().into());
                    w.set_estado(format!("«{viejo}» ahora se llama «{nombre}»").into());
                }
                return;
            }
            if !(id.starts_with("nueva") || id == "importar") {
                let mut e = estado.borrow_mut();
                e.elegido = i;
                e.refrescar_dispositivos();
                if let Some(w) = debil.upgrade() {
                    w.set_detalle(e.detalle().into());
                }
            }
            ejecutar(id.as_str());
        });
    }
    {
        let (ejecutar, estado, debil) = (ejecutar.clone(), estado.clone(), ventana.as_weak());
        ventana.on_accion_dispositivo(move |id, d| {
            if d < 0 {
                ejecutar(id.as_str());
                return;
            }
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let srate = e.motor.sample_rate;
            let d = d as usize;
            let Some(f) = e.fx_elegidos().get(d).cloned() else {
                return;
            };
            // Sacar el plugin a su propia ventana (se puede mover fuera del DAW).
            if id == "ventana-aparte" {
                drop(e);
                match flotantes::abrir(&estado, &debil, f.clone()) {
                    Ok(()) => w.set_estado(format!("«{}» en su propia ventana: muévela donde quieras, incluso a otra pantalla", f.nombre()).into()),
                    Err(err) => w.set_estado(format!("No se pudo abrir la ventana: {err}").into()),
                }
                return;
            }
            if id == "abrir-ventana" {
                match e.ventanas.abrir(&f) {
                    Ok(()) => w.set_estado(format!("Ventana de «{}» abierta", f.nombre()).into()),
                    Err(err) => w.set_estado(err.into()),
                }
                return;
            }
            if id != "copiar-efecto" {
                e.paso();
            }
            match id.as_str() {
                "copiar-efecto" => {
                    e.copia_cadena = vec![CopiaFx::de(&f)];
                    w.set_hay_cadena_copiada(true);
                    w.set_estado(
                        format!(
                            "{} copiado: pégalo con «Pegar cadena de efectos»",
                            f.nombre()
                        )
                        .into(),
                    );
                    return;
                }
                "duplicar-efecto" => {
                    if let Some(copia) = CopiaFx::de(&f).crear(srate)
                        && let Some(fx) = e.fx_elegidos_mut()
                    {
                        fx.insert(d + 1, copia);
                    }
                    w.set_estado(format!("{} duplicado", f.nombre()).into());
                }
                "mover-izquierda" | "mover-derecha" => {
                    let destino = if id == "mover-izquierda" {
                        d.checked_sub(1)
                    } else {
                        Some(d + 1)
                    };
                    if let (Some(fx), Some(t)) = (e.fx_elegidos_mut(), destino)
                        && t < fx.len()
                    {
                        fx.swap(d, t);
                    }
                }
                _ if id.starts_with("preset:") => {
                    let k = id["preset:".len()..].parse::<usize>().unwrap_or(0);
                    if let Some(n) = presets::aplicar(&f, k) {
                        let clave = Arc::as_ptr(&f) as usize;
                        if k == 0 {
                            e.presets_elegidos.remove(&clave);
                        } else {
                            e.presets_elegidos.insert(clave, n.clone());
                        }
                        w.set_estado(format!("{}: preset «{n}»", f.nombre()).into());
                    }
                    e.refrescar_dispositivo(d);
                    return;
                }
                _ => return,
            }
            e.reconstruir_grafo();
            e.refrescar_dispositivos();
            refrescar_efectos_canal(&e, &w);
        });
    }

    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_elegir_autoguardado(move |m| {
            let mut e = estado.borrow_mut();
            e.ajustes.autoguardado = Some(m.max(0) as u32);
            e.ajustes.guardar();
            e.autoguardado = Instant::now();
            if let Some(w) = debil.upgrade() {
                w.set_autoguardado(m);
                w.set_estado(if m > 0 { format!("Guardado automático cada {m} minutos") } else { "Guardado automático apagado".to_string() }.into());
            }
        });
    }
    // ── Metrónomo ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        let enviar_audio_met = enviar_audio.clone();
        ventana.on_metronomo_ajuste(move |que, v| {
            let mut e = estado.borrow_mut();
            {
                let a = &mut e.ajustes;
                match que.as_str() {
                    "nivel" => a.clic_nivel = Some(v.clamp(-40.0, 6.0)),
                    "acento" => a.clic_acento = Some(v.clamp(0.0, 12.0)),
                    "sonido" => a.clic_sonido = Some(v.max(0.0) as u32 % 5),
                    "subdivision" => a.clic_subdivision = Some((v as u32).clamp(1, 4)),
                    "acentuar" => a.clic_acentuar = Some(!a.clic_acentuar.unwrap_or(true)),
                    "solo-grabando" => a.clic_solo_grabando = Some(!a.clic_solo_grabando.unwrap_or(false)),
                    "cuenta" => a.clic_cuenta = Some((v.max(0.0) as u32).min(4)),
                    "modo" => a.clic_modo = Some((v as u32).min(1)),
                    "estilo" => a.clic_estilo = Some((v.max(0.0) as u32).min(15)),
                    "variacion" => a.clic_variacion = Some((v.max(0.0) as u32).min(4)),
                    _ => {}
                }
            }
            // Editar un paso del ritmo: parte del que suena y queda como «Propio».
            if que == "paso" {
                let mut r = e.ritmo_metronomo();
                let (i, p) = ((v as usize) / 64, (v as usize) % 64);
                if i < 6 && p < r.pasos.len() {
                    let g = &mut r.pasos[p][i];
                    // Nada → normal → acento → suave → nada.
                    *g = match *g { 0 => 2, 2 => 3, 3 => 1, _ => 0 };
                    e.ajustes.clic_propio = r.a_texto();
                    e.ajustes.clic_propio_por_tiempo = Some(r.por_tiempo);
                    e.ajustes.clic_estilo = Some(15);
                }
            }
            // El metrónomo como audio en una pista nueva: del loop si está activo, si no de toda la canción.
            if que == "renderizar" {
                let sr = e.motor.sample_rate as u64;
                let (a, b) = if e.motor.looping.load(Relaxed) && e.motor.loop_end.load(Relaxed) > e.motor.loop_start.load(Relaxed) {
                    (e.motor.loop_start.load(Relaxed), e.motor.loop_end.load(Relaxed))
                } else {
                    (0, ((e.total() as f64).max(e.inicio_compas(8)) * sr as f64) as u64)
                };
                let estilo = e.ajustes.clic_estilo.unwrap_or(0) as usize;
                let nombre = if estilo >= 15 { "Batería (ritmo propio)".to_string() } else { format!("Batería ({})", engine::bateria::estilos()[estilo.min(14)]) };
                let (motor, enviar) = (e.motor.clone(), enviar_audio_met.clone());
                if let Some(w) = debil.upgrade() {
                    w.set_estado("Renderizando el ritmo…".into());
                }
                std::thread::spawn(move || {
                    let audio = motor.renderizar_metronomo(a, b);
                    let _ = enviar.send(importar::AudioImportado { modo: 0, pista: None, inicio: a, archivos: vec![(nombre, Ok(audio))] });
                });
            }
            e.ajustes.guardar();
            e.aplicar_metronomo();
            if que == "probar" || matches!(que.as_str(), "sonido" | "subdivision" | "acentuar" | "acento" | "estilo" | "variacion" | "modo") {
                // Un compás de prueba, solo (sin la canción).
                let compas = e.motor.compas_de_prueba(bpm());
                e.motor.preview_loop.store(false, Relaxed);
                e.motor.preview_pos.store(0, Relaxed);
                e.motor.preview.store(Some(Arc::new(compas)));
            }
            if let Some(w) = debil.upgrade() {
                e.vista_metronomo(&w);
            }
        });
    }
    // ── Efectos desde el mixer (micro vistas): mover un parámetro o encender y apagar ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_mixer_insert(move |i, que, f, k, v| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let lista = if i < 0 { e.master_fx.clone() } else { e.pistas.get(i as usize).map(|p| p.fx.clone()).unwrap_or_default() };
            let Some(fx) = lista.get(f.max(0) as usize).cloned() else { return };
            match que.as_str() {
                "param" => {
                    e.gesto();
                    if let (Some(&(_, min, max, _)), Some(p)) = (fx.defs().get(k as usize), fx.params.get(k as usize)) {
                        p.set(efectos::de_perilla(v, min, max));
                    }
                    e.presets_elegidos.remove(&(Arc::as_ptr(&fx) as usize));
                }
                "aprender" => {
                    let t = e.aprender(format!("fx:{i}:{f}:{k}"));
                    w.set_estado(t.into());
                    return;
                }
                "olvidar" => {
                    e.olvidar_destino(&format!("fx:{i}:{f}:{k}"));
                    w.set_estado("Control MIDI olvidado".into());
                    return;
                }
                "bypass" => {
                    e.paso();
                    let b = !fx.bypass.load(Relaxed);
                    fx.bypass.store(b, Relaxed);
                    w.set_estado(format!("{} {}", fx.nombre(), if b { "apagado" } else { "encendido" }).into());
                }
                _ => return,
            }
            // La tira (en el lugar) y, si es la pista elegida, su panel de efectos.
            if i < 0 {
                let mut m = w.get_master();
                mixer_fx::poner_inserts(&mut m.inserts, &e.master_fx);
                w.set_master(m);
            } else {
                let c = e.canal(i as usize);
                e.canales.set_row_data(i as usize, c);
            }
            if e.elegido == i {
                e.refrescar_dispositivo(f as usize);
            }
        });
    }
    // ── Envíos y salida desde el mixer ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_mixer_envio(move |i, que, k, v| {
            let mut e = estado.borrow_mut();
            if que == "nivel" { e.gesto() } else { e.paso() }
            let Ok(i) = usize::try_from(i) else { return };
            if let (Some(t), Some(w)) = (e.mixer_envio(i, &que, k, v), debil.upgrade()) {
                w.set_estado(t.into());
                w.set_total(e.total());
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_mixer_salida(move |i, b| {
            let mut e = estado.borrow_mut();
            e.paso();
            let Ok(i) = usize::try_from(i) else { return };
            if let (Some(t), Some(w)) = (e.mixer_salida(i, b), debil.upgrade()) {
                w.set_estado(t.into());
            }
        });
    }
    // ── Inspector ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_region_accion(move |que, v| {
            let mut e = estado.borrow_mut();
            // Arrastrar un deslizador es un solo paso para deshacer; un botón, uno cada vez.
            if matches!(que.as_str(), "ganancia" | "fundido-entrada" | "fundido-salida") {
                e.gesto();
            } else {
                e.paso();
            }
            let aviso = e.inspector_region(&que, v);
            if let Some(w) = debil.upgrade() {
                e.vista_inspector(&w);
                if let Some(t) = aviso {
                    w.set_estado(t.into());
                }
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_pista_accion(move |que, v| {
            let mut e = estado.borrow_mut();
            e.gesto();
            e.inspector_pista(&que, v);
            if let Some(w) = debil.upgrade() {
                e.vista_inspector(&w);
            }
        });
    }
    // ── Cerrar: guardar, no guardar o cancelar; y la ✕ de la ventana ──
    {
        let (estado, ejecutar, debil) = (estado.clone(), ejecutar.clone(), ventana.as_weak());
        ventana.on_cerrar_respuesta(move |k| match k {
            0 => {
                let id = {
                    let mut e = estado.borrow_mut();
                    e.cerrar_al_guardar = true;
                    if e.dir.is_some() { "guardar" } else { "guardar-como" }
                };
                ejecutar(id);
                // Si se canceló el diálogo de guardar (o falló), no se cierra.
                estado.borrow_mut().cerrar_al_guardar = false;
            }
            1 => {
                if let Some(w) = debil.upgrade() {
                    salir(&w);
                } else {
                    let _ = slint::quit_event_loop();
                }
            }
            _ => {}
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.window().on_close_requested(move || {
            let mut e = estado.borrow_mut();
            // Si estaba grabando, la toma se coloca antes de preguntar (y entra en lo que se guarda).
            if e.grabando() {
                let aviso = e.terminar_grabacion();
                if let Some(w) = debil.upgrade() {
                    w.set_grabando(false);
                    w.set_estado(aviso.into());
                }
            }
            if e.cambios != e.guardado && !e.pistas.is_empty()
                && let Some(w) = debil.upgrade()
            {
                w.set_cerrar_cancion(e.titulo().into());
                w.invoke_mostrar_cerrar();
                return slint::CloseRequestResponse::KeepWindowShown;
            }
            let _ = slint::quit_event_loop();
            slint::CloseRequestResponse::HideWindow
        });
    }

    // ── Soltar archivos desde el explorador: audio (cualquier formato que se pueda leer) a pistas
    // nuevas, una por archivo, desde el inicio; MIDI a pistas de instrumento; una carpeta, su audio.
    {
        use slint::winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent};
        let soltados: Rc<RefCell<Vec<PathBuf>>> = Rc::default();
        let reloj = Rc::new(Timer::default());
        let (debil, enviar, progreso) = (ventana.as_weak(), enviar_audio.clone(), enviar_importacion.clone());
        ventana.window().on_winit_window_event(move |_, ev| {
            match ev {
                WindowEvent::HoveredFile(_) => {
                    if let Some(w) = debil.upgrade() {
                        w.set_soltando_archivos(true);
                    }
                }
                WindowEvent::HoveredFileCancelled => {
                    if let Some(w) = debil.upgrade() {
                        w.set_soltando_archivos(false);
                    }
                }
                WindowEvent::DroppedFile(ruta) => {
                    soltados.borrow_mut().push(ruta.clone());
                    // Llegan de a uno: se importan todos juntos un momento después del último.
                    let (soltados, debil, enviar, progreso) = (soltados.clone(), debil.clone(), enviar.clone(), progreso.clone());
                    reloj.start(TimerMode::SingleShot, Duration::from_millis(150), move || {
                        let Some(w) = debil.upgrade() else { return };
                        w.set_soltando_archivos(false);
                        let mut rutas = Vec::new();
                        for r in soltados.take() {
                            if r.is_dir() {
                                let mut dentro: Vec<PathBuf> = std::fs::read_dir(&r)
                                    .into_iter()
                                    .flatten()
                                    .flatten()
                                    .map(|e| e.path())
                                    .filter(|p| p.is_file() && biblioteca::es_audio(p))
                                    .collect();
                                dentro.sort();
                                rutas.extend(dentro);
                            } else {
                                rutas.push(r);
                            }
                        }
                        let es_midi = |p: &PathBuf| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mid") || x.eq_ignore_ascii_case("midi"));
                        let (midis, audios): (Vec<_>, Vec<_>) = rutas.into_iter().partition(es_midi);
                        for m in midis {
                            w.invoke_agregar(m.to_string_lossy().to_string().into());
                        }
                        if audios.is_empty() {
                            return;
                        }
                        let n = audios.len();
                        w.set_estado(if n == 1 { format!("Importando «{}»…", importar::nombre(&audios[0])) } else { format!("Importando {n} archivos…") }.into());
                        let (enviar, progreso) = (enviar.clone(), progreso.clone());
                        std::thread::spawn(move || {
                            let archivos = importar::decodificar(&audios, sr);
                            let _ = progreso.send(Importacion::Progreso("Colocando el audio…".into()));
                            let _ = enviar.send(importar::AudioImportado { modo: 0, pista: None, inicio: 0, archivos });
                        });
                    });
                }
                _ => {}
            }
            EventResult::Propagate
        });
    }

    // ── Editor espectral ──
    {
        let hacer = {
            let (estado, debil) = (estado.clone(), ventana.as_weak());
            Rc::new(move |f: &dyn Fn(&mut Estado) -> Option<String>| {
                let Some(w) = debil.upgrade() else { return };
                let mut e = estado.borrow_mut();
                if let Some(t) = f(&mut e) {
                    w.set_estado(t.into());
                }
                e.vista_espectro(&w);
                w.set_total(e.total());
            })
        };
        let h = hacer.clone();
        ventana.on_espectro_zona(move |a, b, c, d, modo, db| {
            h(&|e| {
                e.paso();
                e.espectro_zona(a, b, c, d, &modo, db)
            })
        });
        let h = hacer.clone();
        ventana.on_espectro_deshacer(move || {
            h(&|e| {
                e.paso();
                e.espectro_deshacer();
                Some("Última zona quitada".into())
            })
        });
        let h = hacer.clone();
        ventana.on_espectro_restablecer(move || {
            h(&|e| {
                e.paso();
                e.espectro_restablecer();
                Some("Región como estaba (sin zonas)".into())
            })
        });
        let h = hacer.clone();
        ventana.on_espectro_escuchar(move |a, b| {
            h(&|e| {
                e.espectro_escuchar(a, b);
                None
            })
        });
        let h = hacer.clone();
        ventana.on_espectro_cambiar_posicion(move |t| {
            h(&|e| {
                e.espectro_posicion(t);
                None
            })
        });
        let h = hacer.clone();
        ventana.on_espectro_zoom(move |px| {
            h(&|e| {
                if let Some(s) = e.espectro.as_mut() {
                    s.px_seg = px.clamp(10.0, 2000.0);
                }
                None
            })
        });
    }

    // ── Librerías de instrumentos ──
    // Un sampler cargado en otro hilo vuelve con los parámetros de su pista (para encontrarla).
    // Usar la librería `k`: en la pista de instrumento `destino` (soltada ahí) o en una pista nueva.
    let usar_libreria: Rc<dyn Fn(usize, Option<usize>)> = {
        let (estado, debil, enviar_sampler) = (estado.clone(), ventana.as_weak(), enviar_sampler.clone());
        Rc::new(move |k, destino| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let Some(p) = librerias::CATALOGO.get(k) else {
                return;
            };
            if let Some(sfz) = librerias::sfz(p.id) {
                e.paso();
                let existente = destino.filter(|&i| e.pistas.get(i).is_some_and(|p| p.tipo == TipoPista::Instrumento));
                let i = match existente {
                    // Soltada en una pista de instrumento: esa pista pasa a sonar con la librería.
                    Some(i) => {
                        e.pistas[i].plugin = None;
                        i
                    }
                    // Si no: pista de instrumento nueva con esa librería.
                    None => {
                        e.agregar_vacia(TipoPista::Instrumento);
                        let i = e.pistas.len() - 1;
                        e.pistas[i].nombre = p.nombre.to_string();
                        i
                    }
                };
                e.pistas[i].libreria = Some(p.id.to_string());
                let c = e.canal(i);
                e.canales.set_row_data(i, c);
                e.elegido = i as i32;
                w.set_elegido(i as i32);
                e.refrescar_dispositivos();
                let params = e.pistas[i].params.clone();
                let (enviar, nombre) = (enviar_sampler.clone(), p.nombre.to_string());
                w.set_estado(format!("Cargando «{nombre}»…").into());
                std::thread::spawn(move || {
                    let r = Sampler::load(&sfz, sr)
                        .map(Arc::new)
                        .map_err(|e| format!("{e:#}"));
                    let _ = enviar.send((params, nombre, r));
                });
            } else if !e.descargas.iter().any(|d| d.0 == k) {
                e.empezar_descarga(k);
                w.set_estado(
                    format!(
                        "Descargando «{}» ({}){}…",
                        p.nombre,
                        librerias::tamano(p.bytes),
                        if destino.is_some() { ": cuando termine, arrástrala de nuevo a la pista" } else { "" }
                    )
                    .into(),
                );
            }
        })
    };
    {
        let usar = usar_libreria.clone();
        ventana.on_libreria(move |k| usar(k as usize, None));
    }
    // Se soltó algo arrastrado desde la barra lateral: un efecto (tipo 1) o una librería (tipo 2),
    // sobre la pista `destino`, el master (-3) o debajo de las pistas (-2: pista nueva).
    {
        let (estado, debil, usar) = (estado.clone(), ventana.as_weak(), usar_libreria.clone());
        ventana.on_soltar_en(move |tipo, i, destino| {
            let Some(w) = debil.upgrade() else { return };
            match tipo {
                1 => {
                    match destino {
                        d if d >= 0 => {
                            let mut e = estado.borrow_mut();
                            if d as usize >= e.pistas.len() {
                                return;
                            }
                            e.elegido = d;
                            w.set_elegido(d);
                        }
                        -2 => {
                            w.invoke_agregar_efecto_en(i, "nueva".into());
                            return;
                        }
                        -3 => {
                            estado.borrow_mut().elegido = -1;
                            w.set_elegido(-1);
                        }
                        _ => {
                            w.set_estado("Suelta el efecto sobre una pista, en el master del mixer o debajo de las pistas".into());
                            return;
                        }
                    }
                    w.invoke_agregar_dispositivo(i);
                    let e = estado.borrow();
                    e.refrescar_dispositivos();
                    w.set_detalle(e.detalle().into());
                }
                2 => match destino {
                    d if d >= 0 => usar(i as usize, Some(d as usize)),
                    -2 => usar(i as usize, None),
                    _ => w.set_estado("Suelta la librería sobre una pista de instrumento o debajo de las pistas".into()),
                },
                _ => {}
            }
        });
    }
    // Agregar varias pistas a la vez (popup «Agregar pistas»): 0 audio mono, 1 audio estéreo,
    // 2 instrumento; las de audio pueden tomar entradas seguidas de la interfaz.
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_crear_pistas(move |n, tipo, seguidas| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            e.paso();
            let tp = if tipo == 2 { TipoPista::Instrumento } else { TipoPista::Audio };
            let ich = e.motor.in_channels;
            let n = n.clamp(1, 64) as usize;
            for k in 0..n {
                e.agregar_vacia(tp);
                let i = e.pistas.len() - 1;
                if tp == TipoPista::Audio {
                    e.pistas[i].entrada = match (tipo, seguidas) {
                        (0, true) if k < ich => entradas::EntradaAudio::Mono(k),
                        (0, true) => entradas::EntradaAudio::Ninguna,
                        (0, false) => entradas::EntradaAudio::Mono(0),
                        (_, true) if 2 * k + 1 < ich || (k == 0 && ich == 1) => entradas::EntradaAudio::Estereo(2 * k),
                        (_, true) => entradas::EntradaAudio::Ninguna,
                        _ => entradas::EntradaAudio::Estereo(0),
                    };
                }
            }
            let k = e.pistas.len() as i32 - 1;
            e.elegido = k;
            w.set_elegido(k);
            e.reconstruir_grafo();
            e.refrescar_canales();
            e.refrescar_dispositivos();
            w.set_detalle(e.detalle().into());
            w.set_total(e.total());
            let que = match tipo {
                0 => if n == 1 { "pista de audio mono" } else { "pistas de audio mono" },
                1 => if n == 1 { "pista de audio estéreo" } else { "pistas de audio estéreo" },
                _ => if n == 1 { "pista de instrumento (QUANTUM Synth)" } else { "pistas de instrumento (QUANTUM Synth)" },
            };
            w.set_estado(format!("{n} {que} {}", if n == 1 { "creada" } else { "creadas" }).into());
        });
    }

    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_descargar_todas(move || {
            let mut e = estado.borrow_mut();
            let faltan: Vec<usize> = (0..librerias::CATALOGO.len())
                .filter(|&k| {
                    !librerias::instalada(librerias::CATALOGO[k].id)
                        && !e.descargas.iter().any(|d| d.0 == k)
                })
                .collect();
            let bytes: u64 = faltan.iter().map(|&k| librerias::CATALOGO[k].bytes).sum();
            for &k in &faltan {
                if let Some(mut v) = e.librerias.row_data(k) {
                    (v.estado, v.progreso) = (1, 0.0);
                    e.librerias.set_row_data(k, v);
                }
            }
            e.cola.extend(faltan.iter().copied());
            if let Some(w) = debil.upgrade() {
                w.set_estado(
                    format!(
                        "Descargando {} librerías ({}) en segundo plano, de a {DESCARGAS_A_LA_VEZ}",
                        faltan.len(),
                        librerias::tamano(bytes)
                    )
                    .into(),
                );
            }
        });
    }

    // ── Fundidos, ganancia y estirar el tiempo de las regiones ──
    {
        let estado = estado.clone();
        ventana.on_region_fundidos(move |p, r, fi, fo| {
            let mut e = estado.borrow_mut();
            e.gesto();
            let sr = e.sr();
            if let Some(c) = e
                .pistas
                .get_mut(p as usize)
                .and_then(|x| x.clips.get_mut(r as usize))
            {
                (c.fade_in, c.fade_out) = ((fi.max(0.0) * sr) as u64, (fo.max(0.0) * sr) as u64);
                let (a, b) = (c.fade_in as f32 / sr, c.fade_out as f32 / sr);
                e.ajustar_vista(p as usize, r as usize, |v| {
                    (v.fundido_entrada, v.fundido_salida) = (a, b)
                });
                e.grafo_pendiente = true;
            }
        });
    }
    {
        let estado = estado.clone();
        ventana.on_region_ganancia(move |p, r, db| {
            let mut e = estado.borrow_mut();
            e.gesto();
            if let Some(c) = e
                .pistas
                .get_mut(p as usize)
                .and_then(|x| x.clips.get_mut(r as usize))
            {
                c.gain = 10f32.powf(db.clamp(-60.0, 24.0) / 20.0);
                let g = db.clamp(-60.0, 24.0);
                e.ajustar_vista(p as usize, r as usize, |v| v.ganancia = g);
                // La onda (que crece con la ganancia) se redibuja en el próximo cuadro.
                if !e.ondas_region.contains(&(p as usize, r as usize)) {
                    e.ondas_region.push((p as usize, r as usize));
                }
                e.grafo_pendiente = true;
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_region_estirar(move |p, r, largo| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let antes = e
                .pistas
                .get(p as usize)
                .and_then(|x| x.clips.get(r as usize))
                .map_or(1.0, |c| c.len as f32 / e.sr());
            e.paso();
            match e.estirar_region(p as usize, r as usize, largo) {
                Ok(()) => {
                    w.set_total(e.total());
                    w.set_estado(
                        format!(
                            "Región estirada al {:.0} % ({:.2} s → {:.2} s), sin cambiar el tono",
                            largo / antes * 100.0,
                            antes,
                            largo
                        )
                        .into(),
                    );
                }
                Err(err) => w.set_estado(format!("No se pudo estirar: {err:#}").into()),
            }
        });
    }
    {
        // Zoom o altura de la onda: las ondas se recalculan en el próximo cuadro.
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_vista_cambio(move || {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            (e.zoom, e.altura_onda) = (w.get_zoom(), w.get_escala_onda());
            e.ondas_pendientes = true;
        });
    }

    // ── Automatización ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_auto_alternar(move |i| {
            let mut e = estado.borrow_mut();
            let Some(p) = e.pistas.get_mut(i as usize) else { return };
            p.auto_visible = !p.auto_visible;
            let (visible, nombre) = (p.auto_visible, p.nombre.clone());
            e.acomodar();
            if let Some(w) = debil.upgrade() {
                w.set_estado(if visible { format!("{nombre}: automatización a la vista · clic agrega un punto, arrastrar lo mueve, doble clic lo borra") } else { format!("{nombre}: automatización oculta") }.into());
            }
        });
    }
    {
        let estado = estado.clone();
        ventana.on_auto_param_cambio(move |i| {
            let mut e = estado.borrow_mut();
            if let Some(p) = e.pistas.get_mut(i as usize) {
                // Volumen → panorama → tono (solo en pistas de audio) → volumen.
                let con_tono = p.tipo == TipoPista::Audio && !p.bus;
                p.auto_param = match p.auto_param { 0 => 1, 1 if con_tono => 2, _ => 0 };
            }
            e.acomodar();
        });
    }
    {
        let estado = estado.clone();
        ventana.on_auto_agregar(move |i, t, v| {
            let mut e = estado.borrow_mut();
            e.paso();
            let sr = e.sr();
            let pan = e.pistas.get(i as usize).is_some_and(|p| p.auto_param == 1);
            e.editar_auto(i as usize, |pts| {
                pts.push((
                    (t.max(0.0) * sr) as u64,
                    if pan { v * 2.0 - 1.0 } else { v },
                ))
            });
        });
    }
    {
        let estado = estado.clone();
        ventana.on_auto_mover(move |i, k, t, v| {
            let mut e = estado.borrow_mut();
            e.gesto();
            let sr = e.sr();
            let pan = e.pistas.get(i as usize).is_some_and(|p| p.auto_param == 1);
            e.editar_auto(i as usize, |pts| {
                // El punto no pasa a sus vecinos (así sigue siendo el mismo bajo el mouse).
                let k = k as usize;
                let (min, max) = (
                    if k > 0 { pts[k - 1].0 + 1 } else { 0 },
                    pts.get(k + 1).map_or(u64::MAX, |q| q.0.saturating_sub(1)),
                );
                if let Some(x) = pts.get_mut(k) {
                    *x = (
                        ((t.max(0.0) * sr) as u64).clamp(min, max.max(min)),
                        if pan { v * 2.0 - 1.0 } else { v },
                    );
                }
            });
        });
    }
    {
        let estado = estado.clone();
        ventana.on_auto_borrar(move |i, k| {
            let mut e = estado.borrow_mut();
            e.paso();
            e.editar_auto(i as usize, |pts| {
                if (k as usize) < pts.len() {
                    pts.remove(k as usize);
                }
            });
        });
    }

    // ── Tempo y métrica ──
    {
        let (motor, debil) = (motor.clone(), ventana.as_weak());
        ventana.on_cambiar_tempo(move |v| {
            fijar_bpm(v);
            motor.bpm.set(bpm());
            // El mapa de tempo (con los cambios de la pista de tempo) lo rehace el reloj.
            if let Some(w) = debil.upgrade() {
                w.set_tempo(texto_tempo().into());
                w.set_compas(compas_s());
            }
        });
    }
    {
        // Importar: cómo repartir los archivos elegidos (se decodifican en otro hilo).
        let (estado, debil, motor) = (estado.clone(), ventana.as_weak(), motor.clone());
        let (enviar, progreso) = (enviar_audio.clone(), enviar_importacion.clone());
        ventana.on_importar_como(move |modo, en_cursor| {
            let mut e = estado.borrow_mut();
            let rutas = std::mem::take(&mut e.importar_rutas);
            if rutas.is_empty() {
                return;
            }
            let pista = usize::try_from(e.elegido).ok().filter(|&i| e.pistas.get(i).is_some_and(|p| p.tipo == TipoPista::Audio));
            let inicio = if en_cursor { motor.pos.load(Relaxed) } else { 0 };
            let n = rutas.len();
            if let Some(w) = debil.upgrade() {
                w.set_estado(if n == 1 { format!("Importando «{}»…", importar::nombre(&rutas[0])) } else { format!("Importando {n} archivos…") }.into());
            }
            let (enviar, progreso) = (enviar.clone(), progreso.clone());
            std::thread::spawn(move || {
                let archivos = importar::decodificar(&rutas, sr);
                let _ = progreso.send(Importacion::Progreso("Colocando el audio…".into()));
                let _ = enviar.send(importar::AudioImportado { modo, pista, inicio, archivos });
            });
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_pedir_tempo(move || {
            let Some(w) = debil.upgrade() else { return };
            estado.borrow_mut().pedido = Some(Pedido::TempoCancion);
            w.set_pedir_titulo("Tempo de la canción".into());
            w.set_pedir_valor(texto_tempo().into());
            w.set_pedir_ayuda("En BPM, de 20 a 300 (se puede con decimales: 92.5). Los cambios de la pista de tempo se mantienen.".into());
            w.invoke_mostrar_pedir();
        });
    }
    {
        let (motor, debil) = (motor.clone(), ventana.as_weak());
        ventana.on_poner_metrica(move |k| {
            METRICA.store((k.max(0) as usize).min(METRICAS.len() - 1), Relaxed);
            let (n, u) = metrica();
            motor.beats.store(n, Relaxed);
            motor.unit.store(u, Relaxed);
            if let Some(w) = debil.upgrade() {
                w.set_metrica(format!("{n}/{u}").into());
                w.set_compas(compas_s());
                w.set_estado(format!("Métrica {n}/{u}").into());
            }
        });
    }
    {
        let (motor, debil) = (motor.clone(), ventana.as_weak());
        ventana.on_cambiar_metrica(move || {
            METRICA.store((METRICA.load(Relaxed) + 1) % METRICAS.len(), Relaxed);
            let (n, u) = metrica();
            motor.beats.store(n, Relaxed);
            motor.unit.store(u, Relaxed);
            if let Some(w) = debil.upgrade() {
                w.set_metrica(format!("{n}/{u}").into());
                w.set_compas(compas_s());
                w.set_estado(format!("Métrica {n}/{u}").into());
            }
        });
    }

    // ── Pistas globales: acordes y tempo ──
    {
        let (estado, debil, motor) = (estado.clone(), ventana.as_weak(), motor.clone());
        ventana.on_acorde(move |que, i, t, nombre| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let i = usize::try_from(i).ok();
            let zona = {
                let (a, b) = (motor.loop_start.load(Relaxed) as f64 / sr as f64, motor.loop_end.load(Relaxed) as f64 / sr as f64);
                (b > a).then_some((a, b))
            };
            let t = t as f64;
            match (que.as_str(), i) {
                ("poner", _) => {
                    e.paso();
                    e.poner_acorde(t, &nombre, zona);
                    w.set_estado(format!("Acorde {nombre} puesto (si está dentro del loop, ocupa toda la zona)").into());
                }
                ("asistente", _) => {
                    // Con un acorde: después de él; en un lugar vacío: en ese compás.
                    e.asis_t = match i.and_then(|i| e.acordes.get(i)) { Some(c) => c.fin, None => { let (k, _) = e.compas_en(t); e.inicio_compas(k) } };
                    e.vista_asistente(&w);
                    w.invoke_mostrar_asistente();
                    return;
                }
                ("escribir", _) => {
                    e.pedido = Some(Pedido::AcordeNuevo(t));
                    w.set_pedir_titulo("Escribir un acorde".into());
                    w.set_pedir_valor("".into());
                    w.set_pedir_ayuda("Por ejemplo: C, Am, F#m7, Bb, Gsus4, C/E, o en español: Do, Lam, Sol7".into());
                    w.invoke_mostrar_pedir();
                }
                ("editar", Some(i)) if i < e.acordes.len() => {
                    e.pedido = Some(Pedido::Acorde(i));
                    w.set_pedir_titulo("Cambiar el acorde".into());
                    w.set_pedir_valor(e.acordes[i].nombre.as_str().into());
                    w.set_pedir_ayuda("Por ejemplo: C, Am, F#m7, Bb, Gsus4, C/E, o en español: Do, Lam, Sol7".into());
                    w.invoke_mostrar_pedir();
                }
                ("cambiar", Some(i)) if i < e.acordes.len() => {
                    e.paso();
                    e.acordes[i].nombre = nombre.to_string();
                }
                ("quitar", Some(i)) if i < e.acordes.len() => {
                    e.paso();
                    let c = e.acordes.remove(i);
                    w.set_estado(format!("Acorde {} quitado", c.nombre).into());
                }
                ("presionar", _) => e.paso(),
                ("mover", Some(i)) => {
                    e.mover_acorde(i, t);
                }
                ("estirar-izq", Some(i)) => {
                    e.estirar_acorde(i, true, t);
                }
                ("estirar-der", Some(i)) => {
                    e.estirar_acorde(i, false, t);
                }
                ("notas", _) | ("notas-todos", _) => {
                    let pista = usize::try_from(e.elegido).unwrap_or(usize::MAX);
                    e.paso();
                    match e.acordes_a_notas(pista, if que == "notas" { i } else { None }) {
                        Ok(n) => {
                            w.set_hay_region(true);
                            w.set_total(e.total());
                            refrescar_roll(&e, &w);
                            w.set_estado(format!("{n} {} escritos como notas en «{}»", if n == 1 { "acorde" } else { "acordes" }, e.pistas[pista].nombre).into());
                        }
                        Err(err) => w.set_estado(err.into()),
                    }
                    return;
                }
                _ => return,
            }
            e.globales_version += 1;
        });
    }
    // ── QUANTUM Sync: igualar voces, en su propia ventana (en el modo captura solo para su panel) ──
    if captura.is_none() || std::env::var("QUANTUM_CAPTURA_PANEL").is_ok_and(|p| p == "sync") {
        let vs = VentanaSync::new()?;
        {
            let (estado, debil) = (estado.clone(), ventana.as_weak());
            vs.on_sync_accion(move |id, k, v| {
                let Some(w) = debil.upgrade() else { return };
                estado.borrow_mut().sync_accion(&w, &id, k, v);
            });
        }
        let cerrar = {
            let (estado, debil, vsd) = (estado.clone(), ventana.as_weak(), vs.as_weak());
            move || {
                if let Some(w) = debil.upgrade() {
                    estado.borrow_mut().sync_parar_escucha(&w);
                }
                if let Some(v) = vsd.upgrade() {
                    let _ = v.hide();
                }
            }
        };
        vs.on_cerrar(cerrar.clone());
        vs.window().on_close_requested(move || {
            cerrar();
            slint::CloseRequestResponse::HideWindow
        });
        estado.borrow_mut().sync_win = Some(vs);
    }
    // ── Masterización ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_master_accion(move |id, k, v| {
            let Some(w) = debil.upgrade() else { return };
            estado.borrow_mut().master_accion(&w, &id, k, v);
        });
    }
    // ── Lápiz de automatización y mover pistas ──
    {
        let estado = estado.clone();
        ventana.on_auto_dibujar(move |i, t, v, inicio| {
            estado.borrow_mut().auto_dibujar(i.max(0) as usize, t, v, inicio);
        });
    }
    {
        let estado = estado.clone();
        ventana.on_auto_soltar(move |_| {
            let mut e = estado.borrow_mut();
            e.lapiz = None;
            e.cerrar_gesto();
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_mover_pista(move |i, y| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let j = e.pista_en_y(y);
            let i = i.max(0) as usize;
            if i != j {
                e.paso();
                if e.mover_pista(i, j) {
                    w.set_elegido(j as i32);
                    w.set_estado(format!("«{}» movida al lugar {}", e.pistas[j].nombre, j + 1).into());
                }
            }
        });
    }
    // ── Asistente de acordes ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_asistente(move |que, valor| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            match que.as_str() {
                "complejidad" => e.asis_complejidad = valor.parse().unwrap_or(0),
                "poner" => {
                    e.paso();
                    let t = e.asis_t;
                    e.poner_acorde(t + 1e-4, &valor, None);
                    // El próximo, en el compás siguiente.
                    let (k, _) = e.compas_en(t + 1e-4);
                    e.asis_t = e.inicio_compas(k + 1);
                    e.globales_version += 1;
                    w.set_estado(format!("Acorde {valor} puesto en el compás {}", k + 1).into());
                }
                "escuchar" => {
                    if let Some(notas) = globales::notas(&valor) {
                        let audio = asistente::sonar(&notas, e.sr());
                        e.motor.preview_loop.store(false, Relaxed);
                        e.motor.preview_pos.store(0, Relaxed);
                        e.motor.preview.store(Some(Arc::new(audio)));
                    }
                    return;
                }
                _ => return,
            }
            e.vista_asistente(&w);
        });
    }
    // ── Pista de arreglo: secciones ──
    {
        let (estado, debil, motor) = (estado.clone(), ventana.as_weak(), motor.clone());
        ventana.on_seccion(move |que, i, t, nombre| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let (t, i) = (t as f64, usize::try_from(i).ok().filter(|&i| i < e.secciones.len()));
            let pedir = |e: &mut Estado, p: Pedido, titulo: &str, valor: &str| {
                e.pedido = Some(p);
                w.set_pedir_titulo(titulo.into());
                w.set_pedir_valor(valor.into());
                w.set_pedir_ayuda("Por ejemplo: Intro, Verso 1, Pre-coro, Coro, Puente, Solo, Final.".into());
                w.invoke_mostrar_pedir();
            };
            match (que.as_str(), i) {
                ("agregar", _) if !nombre.is_empty() => {
                    e.paso();
                    e.agregar_seccion(t, &nombre);
                    w.set_estado(format!("Sección «{nombre}» agregada: arrastra sus bordes para el largo").into());
                }
                ("agregar", _) => pedir(&mut e, Pedido::SeccionNueva(t), "Sección nueva", ""),
                ("renombrar", Some(i)) if !nombre.is_empty() => {
                    e.paso();
                    e.secciones[i].nombre = nombre.to_string();
                }
                ("renombrar", Some(i)) => {
                    let actual = e.secciones[i].nombre.clone();
                    pedir(&mut e, Pedido::Seccion(i), "Nombre de la sección", &actual);
                }
                ("presionar", Some(_)) => e.gesto(),
                ("soltar", _) => e.cerrar_gesto(),
                ("borde-izq", Some(i)) => e.borde_seccion(i, true, t),
                ("borde-der", Some(i)) => e.borde_seccion(i, false, t),
                ("ir", Some(i)) => {
                    let s = e.secciones[i].clone();
                    motor.pos.store((s.inicio * sr as f64) as u64, Relaxed);
                    w.set_estado(format!("«{}»: compases {} a {}", s.nombre, e.compas_en(s.inicio).0 + 1, e.compas_en(s.fin).0).into());
                    return;
                }
                ("loop", Some(i)) => {
                    let s = e.secciones[i].clone();
                    motor.loop_start.store((s.inicio * sr as f64) as u64, Relaxed);
                    motor.loop_end.store((s.fin * sr as f64) as u64, Relaxed);
                    motor.looping.store(true, Relaxed);
                    motor.pos.store((s.inicio * sr as f64) as u64, Relaxed);
                    w.set_estado(format!("Loop en «{}»", s.nombre).into());
                }
                ("elegir", Some(i)) => {
                    let s = e.secciones[i].clone();
                    let n = e.elegir_en_tramo(s.inicio, s.fin);
                    w.set_estado(format!("{n} regiones de «{}» elegidas", s.nombre).into());
                }
                ("mover", Some(i)) => {
                    e.paso();
                    let nombre = e.secciones[i].nombre.clone();
                    e.mover_seccion(i, t);
                    w.set_total(e.total());
                    w.set_estado(format!("«{nombre}» movida con todo su contenido").into());
                }
                ("antes", Some(i)) if i > 0 => {
                    e.paso();
                    let destino = e.secciones[i - 1].inicio;
                    e.mover_seccion(i, destino);
                }
                ("despues", Some(i)) if i + 1 < e.secciones.len() => {
                    e.paso();
                    let destino = e.secciones[i + 1].fin;
                    e.mover_seccion(i, destino);
                }
                ("duplicar", Some(i)) => {
                    e.paso();
                    let nombre = e.secciones[i].nombre.clone();
                    e.duplicar_seccion(i);
                    w.set_total(e.total());
                    w.set_estado(format!("«{nombre}» duplicada: lo que seguía se corrió para hacerle lugar").into());
                }
                ("borrar", Some(i)) => {
                    e.paso();
                    let nombre = e.secciones[i].nombre.clone();
                    e.borrar_seccion(i);
                    w.set_total(e.total());
                    w.set_estado(format!("«{nombre}» borrada con su contenido; lo de después se corrió").into());
                }
                ("quitar", Some(i)) => {
                    e.paso();
                    let s = e.secciones.remove(i);
                    w.set_estado(format!("Marca «{}» quitada (el audio queda)", s.nombre).into());
                }
                _ => return,
            }
            e.globales_version += 1;
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_tempo_pista(move |que, k, t, b| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            match que.as_str() {
                "agregar" => {
                    let (c, frac) = e.compas_en(t as f64);
                    let c = if frac > 0.5 { c + 1 } else { c };
                    let actual = e.bpm_en(e.inicio_compas(c));
                    e.pedido = Some(Pedido::Tempo(c));
                    w.set_pedir_titulo(format!("Tempo desde el compás {}", c + 1).into());
                    w.set_pedir_valor(format!("{actual}").into());
                    w.set_pedir_ayuda("BPM, de 20 a 300 (por ejemplo 128 o 92.5). El tempo sigue así hasta el próximo cambio.".into());
                    w.invoke_mostrar_pedir();
                    return;
                }
                "editar" => {
                    let c = k.max(0) as u32;
                    let actual = e.tramos_tempo().iter().find(|x| x.0 == c).map_or(bpm(), |x| x.1);
                    e.pedido = Some(Pedido::Tempo(c));
                    w.set_pedir_titulo(if c == 0 { "Tempo de la canción".to_string() } else { format!("Tempo desde el compás {}", c + 1) }.into());
                    w.set_pedir_valor(format!("{actual}").into());
                    w.set_pedir_ayuda("BPM, de 20 a 300 (por ejemplo 128 o 92.5).".into());
                    w.invoke_mostrar_pedir();
                    return;
                }
                "cambiar" => {
                    let c = k.max(0) as u32;
                    if c == 0 {
                        fijar_bpm(b);
                        e.motor.bpm.set(bpm());
                        w.set_compas(compas_s());
                    } else if let Some(x) = e.tempos.iter_mut().find(|x| x.0 == c) {
                        x.1 = b.clamp(20.0, 300.0);
                    }
                }
                "quitar" => {
                    e.paso();
                    e.tempos.retain(|x| x.0 != k.max(0) as u32);
                    w.set_estado("Cambio de tempo quitado".into());
                }
                _ => return,
            }
            e.globales_version += 1;
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_pedir_aceptar(move |texto| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let texto = texto.trim().to_string();
            let Some(pedido) = e.pedido.take() else { return };
            if texto.is_empty() {
                return;
            }
            match pedido {
                Pedido::AcordeNuevo(t) => {
                    e.paso();
                    let zona = {
                        let m = &e.motor;
                        let (a, b) = (m.loop_start.load(Relaxed) as f64 / sr as f64, m.loop_end.load(Relaxed) as f64 / sr as f64);
                        (b > a).then_some((a, b))
                    };
                    e.poner_acorde(t, &texto, zona);
                    if globales::notas(&texto).is_none() {
                        w.set_estado(format!("«{texto}» puesto como texto: no es un acorde que se pueda pasar a notas").into());
                    }
                }
                Pedido::Acorde(i) => {
                    if i < e.acordes.len() {
                        e.paso();
                        e.acordes[i].nombre = texto;
                    }
                }
                Pedido::Tempo(c) => {
                    let Ok(b) = texto.replace(',', ".").parse::<f32>() else {
                        w.set_estado(format!("«{texto}» no es un tempo (escribe un número, por ejemplo 120)").into());
                        return;
                    };
                    e.paso();
                    let t = e.inicio_compas(c);
                    e.tempo_en(t, b);
                    if c == 0 {
                        e.motor.bpm.set(bpm());
                        w.set_compas(compas_s());
                    }
                    w.set_estado(format!("Tempo {:.1} desde el compás {}", b.clamp(20.0, 300.0), c + 1).replace(".0 ", " ").into());
                }
                Pedido::SeccionNueva(t) => {
                    e.paso();
                    e.agregar_seccion(t, &texto);
                    w.set_estado(format!("Sección «{texto}» agregada").into());
                }
                Pedido::Seccion(i) => {
                    if i < e.secciones.len() {
                        e.paso();
                        e.secciones[i].nombre = texto;
                    }
                }
                Pedido::NombrePista(i) => {
                    if i < e.pistas.len() && e.pistas[i].nombre != texto {
                        e.paso();
                        let viejo = std::mem::replace(&mut e.pistas[i].nombre, texto.clone());
                        e.refrescar_canales();
                        w.set_detalle(e.detalle().into());
                        w.set_estado(format!("«{viejo}» ahora se llama «{texto}»").into());
                    }
                }
                Pedido::TempoCancion => {
                    let Ok(b) = texto.replace(',', ".").trim_end_matches("bpm").trim_end_matches("BPM").trim().parse::<f32>() else {
                        w.set_estado(format!("«{texto}» no es un tempo (escribe un número, por ejemplo 120)").into());
                        return;
                    };
                    fijar_bpm(b);
                    e.motor.bpm.set(bpm());
                    w.set_tempo(texto_tempo().into());
                    w.set_compas(compas_s());
                    w.set_estado(format!("Tempo de la canción: {} BPM", texto_tempo()).into());
                }
            }
            e.globales_version += 1;
        });
    }

    // ── MIDI: regiones, piano roll y partitura ──
    {
        let (estado, debil, motor) = (estado.clone(), ventana.as_weak(), motor.clone());
        ventana.on_region_midi_nueva(move |i, t| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let t = if t < 0.0 { motor.pos.load(Relaxed) as f32 / sr as f32 } else { t };
            match e.nueva_region_midi(i as usize, t) {
                Some(_) => {
                    w.set_hay_region(true);
                    w.set_total(e.total());
                    refrescar_roll(&e, &w);
                    w.set_estado("Región MIDI nueva: doble clic en el piano roll para agregar notas".into());
                }
                None => w.set_estado("Las regiones MIDI van en pistas de instrumento (Pista → Nueva pista de instrumento)".into()),
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_region_abrir(move |p, r| {
            let mut e = estado.borrow_mut();
            e.elegir_region(Some((p as usize, r as usize)));
            e.notas_elegidas.clear();
            if let Some(w) = debil.upgrade() {
                w.set_hay_region(true);
                refrescar_roll(&e, &w);
            }
        });
    }
    // Paso de la rejilla en tiempos (lo que dura una nota nueva).
    let paso_rejilla =
        |w: &Ventana| 4.0 / [1.0, 2.0, 4.0, 8.0, 16.0][w.get_rejilla().clamp(0, 4) as usize];
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_roll_agregar(move |t, tecla| {
            let Some(w) = debil.upgrade() else { return };
            let paso = paso_rejilla(&w) as f64;
            let mut e = estado.borrow_mut();
            e.paso();
            e.editar_notas(|v, el, fpt, offset| {
                el.iter_mut().for_each(|x| *x = false);
                v.push(Note::new(
                    offset + (t.max(0.0) as f64 * fpt) as u64,
                    (paso * fpt) as u64,
                    tecla.clamp(0, 127) as u8,
                    100,
                ));
                el.push(true);
            });
            refrescar_roll(&e, &w);
        });
    }
    {
        // Mover una nota mueve también las demás elegidas, con el mismo desplazamiento.
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_roll_mover(move |i, t, tecla| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            e.gesto();
            e.editar_notas(|v, el, fpt, offset| {
                let Some(n) = v.get(i as usize).copied() else {
                    return;
                };
                let nuevo = offset as i64 + (t.max(0.0) as f64 * fpt) as i64;
                let (dt, dk) = (nuevo - n.start as i64, tecla - n.key as i32);
                if !el.get(i as usize).copied().unwrap_or(false) {
                    el.iter_mut().for_each(|x| *x = false);
                    el[i as usize] = true;
                }
                for (m, _) in v.iter_mut().zip(el.iter()).filter(|(_, e)| **e) {
                    m.start = (m.start as i64 + dt).max(offset as i64) as u64;
                    m.key = (m.key as i32 + dk).clamp(0, 127) as u8;
                }
            });
            refrescar_roll(&e, &w);
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_roll_alargar(move |i, largo| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            e.gesto();
            e.editar_notas(|v, _, fpt, _| {
                if let Some(n) = v.get_mut(i as usize) {
                    n.len = ((largo.max(0.03) as f64) * fpt) as u64;
                }
            });
            refrescar_roll(&e, &w);
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_roll_elegir(move |i, modo| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let n = e.region_midi().map_or(0, |r| r.2.len());
            e.notas_elegidas.resize(n, false);
            if i < 0 {
                e.notas_elegidas.iter_mut().for_each(|x| *x = false);
            } else if let Some(x) = e.notas_elegidas.get_mut(i as usize) {
                if modo == 1 {
                    *x = !*x;
                } else if !*x {
                    let k = i as usize;
                    e.notas_elegidas
                        .iter_mut()
                        .enumerate()
                        .for_each(|(j, y)| *y = j == k);
                }
            }
            refrescar_roll(&e, &w);
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_roll_velocidad(move |i, vel| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            e.gesto();
            e.editar_notas(|v, _, _, _| {
                if let Some(n) = v.get_mut(i as usize) {
                    n.vel = vel.clamp(1, 127) as u8;
                }
            });
            refrescar_roll(&e, &w);
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_roll_soltar(move || {
            let mut e = estado.borrow_mut();
            e.cerrar_gesto();
            // Al soltar, las notas vuelven a quedar ordenadas.
            e.editar_notas_con(true, |_, _, _, _| {});
            if let Some(w) = debil.upgrade() {
                refrescar_roll(&e, &w);
            }
            if let Some(w) = debil.upgrade() {
                w.set_total(e.total());
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_roll_borrar(move |i| {
            let Some(w) = debil.upgrade() else { return };
            let mut e = estado.borrow_mut();
            e.paso();
            e.editar_notas(|v, el, _, _| {
                if (i as usize) < v.len() {
                    v.remove(i as usize);
                    el.remove(i as usize);
                }
            });
            refrescar_roll(&e, &w);
        });
    }
    {
        // Escuchar una tecla del piano roll: la pista de la región suena mientras se mantiene.
        let (estado, motor) = (estado.clone(), motor.clone());
        let monitor_previo = Rc::new(std::cell::Cell::new(false));
        ventana.on_roll_tocar(move |tecla, on| {
            let e = estado.borrow();
            let Some((p, _, _)) = e.region_midi() else {
                return;
            };
            let params = &e.pistas[p].params;
            if on {
                monitor_previo.set(params.monitor.load(Relaxed));
                params.monitor.store(true, Relaxed);
            }
            if let Ok(mut tx) = motor.midi_tx.lock() {
                let _ = tx.push(if on {
                    [0x90, tecla.clamp(0, 127) as u8, 100]
                } else {
                    [0x80, tecla.clamp(0, 127) as u8, 0]
                });
            }
            if !on {
                params.monitor.store(monitor_previo.get(), Relaxed);
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_partitura_escribir(move |x, y| {
            let Some(w) = debil.upgrade() else { return };
            let paso = paso_rejilla(&w);
            let (t, tecla) = midi::punto_a_nota(x, y);
            let t = if w.get_ajuste() {
                (t / paso).floor() * paso
            } else {
                t
            };
            let mut e = estado.borrow_mut();
            e.paso();
            e.editar_notas(|v, el, fpt, offset| {
                el.iter_mut().for_each(|x| *x = false);
                v.push(Note::new(
                    offset + (t as f64 * fpt) as u64,
                    (paso as f64 * fpt) as u64,
                    tecla,
                    100,
                ));
                el.push(true);
            });
            refrescar_roll(&e, &w);
        });
    }

    // ── Elegir varias pistas y cambiar su alto ──
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_elegir_pistas(move |i, modo| {
            let mut e = estado.borrow_mut();
            e.elegir_pistas(i as usize, modo);
            e.acomodar();
            let n = e.pistas.iter().filter(|p| p.marcada).count();
            if let Some(w) = debil.upgrade()
                && n > 1
            {
                w.set_estado(
                    format!("{n} pistas elegidas: Ctrl+rueda cambia el alto de todas").into(),
                );
            }
        });
    }
    {
        let (estado, debil) = (estado.clone(), ventana.as_weak());
        ventana.on_cambiar_alto(move |i, d| {
            let mut e = estado.borrow_mut();
            e.cambiar_alto(i as usize, d);
            let total = e.acomodar();
            e.refrescar_ondas();
            if let Some(w) = debil.upgrade() {
                w.set_alto_total(total);
            }
        });
    }

    // ── Reloj: medidores, posición, carga y pistas nuevas, unas 60 veces por segundo ──
    let reloj = Timer::default();
    {
        let (estado, debil, motor) = (estado.clone(), ventana.as_weak(), motor.clone());
        let (abrir_cancion_reloj, ejecutar_reloj) = (abrir_cancion.clone(), ejecutar.clone());
        let mut antes = Instant::now();
        let mut cuadro = 0u32;
        let mut globales_vistas = (0u64, 0u32, 0usize, 0u32);
        let medidas = Rc::new(VecModel::<Medicion>::default());
        ventana.set_medidas(ModelRc::from(medidas.clone()));
        let medir_reloj = std::env::var_os("QUANTUM_TIEMPOS").is_some();
        let (mut gastado, mut desde) = (Duration::ZERO, Instant::now());
        reloj.start(TimerMode::Repeated, Duration::from_millis(16), move || {
            let Some(w) = debil.upgrade() else { return };
            let t0 = Instant::now();
            let _medida = Medida(medir_reloj.then_some((t0, &mut gastado, &mut desde)));
            // Importación de proyectos anteriores (antes de tomar el estado: abrir lo necesita).
            while let Ok(m) = recibir_importacion.try_recv() {
                match m {
                    Importacion::Progreso(t) | Importacion::Error(t) => w.set_estado(t.into()),
                    Importacion::Abrir(dir) => abrir_cancion_reloj(&dir),
                    Importacion::Listo(n, errores) => {
                        ejecutar_reloj("refrescar-bienvenida");
                        w.set_seccion_bienvenida(1);
                        let mut t = format!("{n} {} a tu carpeta de proyectos", if n == 1 { "canción importada" } else { "canciones importadas" });
                        if !errores.is_empty() {
                            t += &format!(" · {} con errores: {}", errores.len(), errores.join("; "));
                        }
                        w.set_estado(t.into());
                    }
                }
            }
            let mut e = estado.borrow_mut();
            // Grabación: las colas del motor se vacían en cada cuadro.
            if e.grabando() {
                e.vaciar_colas();
                // La onda de la toma crece mientras se graba (unas 10 veces por segundo).
                if cuadro % 6 == 0 {
                    e.vista_grabacion();
                }
            }
            w.set_grabando(e.grabando());
            w.set_puede_deshacer(e.historial.puede_deshacer());
            w.set_puede_rehacer(e.historial.puede_rehacer());
            if motor.exportando.load(Relaxed) {
                w.set_estado(format!("Exportando… {:.0} %", motor.progreso.load(Relaxed) as f32 / 10.0).into());
            }
            while let Ok(r) = recibir_exportacion.try_recv() {
                w.set_estado(match r {
                    Ok(ruta) => format!("Mezcla exportada en {ruta}"),
                    Err(err) => format!("No se pudo exportar: {err}"),
                }.into());
            }
            // Cambios en vivo acumulados en este cuadro.
            for (i, j) in std::mem::take(&mut e.ondas_region) {
                e.refrescar_region(i, j);
            }
            if e.grafo_pendiente {
                e.grafo_pendiente = false;
                e.reconstruir_grafo();
            }
            if e.ondas_pendientes {
                e.ondas_pendientes = false;
                e.refrescar_ondas();
                e.acomodar();
            }
            // Librerías: progreso de las descargas y samplers ya cargados.
            let mut terminadas = Vec::new();
            for (k, d) in &e.descargas {
                let fin = d.lock().ok().and_then(|x| x.terminada.clone());
                let p = &librerias::CATALOGO[*k];
                if let Some(mut v) = e.librerias.row_data(*k) {
                    match &fin {
                        None => {
                            let bajado = std::fs::metadata(librerias::temporal(p.id)).map(|m| m.len()).unwrap_or(0);
                            let prog = (bajado as f32 / p.bytes.max(1) as f32).min(0.99);
                            if (v.progreso - prog).abs() > 0.005 {
                                v.progreso = prog;
                                e.librerias.set_row_data(*k, v);
                            }
                        }
                        Some(Ok(())) => {
                            (v.estado, v.progreso) = (2, 1.0);
                            e.librerias.set_row_data(*k, v);
                            w.set_estado(format!("«{}» instalada: pulsa «Usar» para crear su pista", p.nombre).into());
                        }
                        Some(Err(err)) => {
                            v.estado = 3;
                            e.librerias.set_row_data(*k, v);
                            w.set_estado(format!("No se pudo instalar «{}»: {err}", p.nombre).into());
                        }
                    }
                }
                if fin.is_some() {
                    terminadas.push(*k);
                }
            }
            e.descargas.retain(|d| !terminadas.contains(&d.0));
            // La cola de «Descargar todas»: siempre hasta 3 a la vez.
            while e.descargas.len() < DESCARGAS_A_LA_VEZ && !e.cola.is_empty() {
                let k = e.cola.remove(0);
                e.empezar_descarga(k);
            }
            let (resumen, faltan) = e.resumen_librerias();
            w.set_resumen_librerias(resumen.into());
            w.set_faltan_librerias(faltan);
            while let Ok((params, nombre, r)) = recibir_sampler.try_recv() {
                match r {
                    Ok(sampler) => {
                        if let Some(p) = e.pistas.iter_mut().find(|p| Arc::ptr_eq(&p.params, &params)) {
                            p.sampler = Some(sampler);
                        }
                        e.reconstruir_grafo();
                        w.set_estado(format!("«{nombre}» lista: arma la pista (●) y toca con tu teclado MIDI").into());
                    }
                    Err(err) => w.set_estado(format!("No se pudo cargar «{nombre}»: {err}").into()),
                }
            }
            while let Ok((nombre, r)) = recibir_video.try_recv() {
                match r {
                    Ok(frames) => {
                        e.agregar_pista_tipo(nombre.clone(), frames, TipoPista::Video);
                        let k = e.pistas.len() as i32 - 1;
                        e.elegido = k;
                        w.set_elegido(k);
                        w.set_total(e.total());
                        w.set_estado(format!("Pista de video «{nombre}» creada con su audio (el visor de imagen todavía no está en esta interfaz)").into());
                    }
                    Err(err) => w.set_estado(format!("No se pudo leer el audio del video «{nombre}»: {err}").into()),
                }
            }
            while let Ok((nombre, r)) = recibir.try_recv() {
                match r {
                    Ok(frames) => {
                        e.agregar_pista(nombre.clone(), frames);
                        w.set_total(e.total());
                        w.set_elegido(e.pistas.len() as i32 - 1);
                        e.elegido = e.pistas.len() as i32 - 1;
                        e.refrescar_dispositivos();
                        w.set_detalle(e.detalle().into());
                        w.set_estado(format!("«{nombre}» agregada como pista {}", e.pistas.len()).into());
                    }
                    Err(err) => w.set_estado(format!("No se pudo abrir «{nombre}»: {err}").into()),
                }
            }
            while let Ok((ruta, r)) = recibir_previa.try_recv() {
                e.previa_lista(ruta, r, &w);
            }
            {
                let (sonando, progreso) = e.estado_previa();
                if w.get_previa_sonando() != sonando {
                    w.set_previa_sonando(sonando);
                }
                if (w.get_previa_progreso() - progreso).abs() > 0.001 {
                    w.set_previa_progreso(progreso);
                }
            }
            // Masterización: lo que llega de sus hilos y, con la vista abierta, medidores y cursor.
            e.revisar_master(&w);
            e.revisar_sync(&w);
            e.sync_vivo(&w);
            e.flotantes_vivo();
            if w.get_vista() == 2 {
                e.master_vivo(&w);
            }
            // Perillas MIDI: aprender o mover lo asignado; y la automatización que se escribe.
            if let Some(t) = e.controles_llegados(&w) {
                w.set_estado(t.into());
                e.vista_inspector(&w);
            }
            if let Some(t) = e.escribir_automatizacion() {
                w.set_estado(t.into());
                e.vista_inspector(&w);
            }
            // Separación con IA: avance y pistas listas.
            while let Ok(m) = recibir_sep.try_recv() {
                match m {
                    separar::Separacion::Progreso(p, t) => {
                        w.set_sep_progreso(p);
                        w.set_sep_texto(t.clone().into());
                        w.set_estado(t.into());
                    }
                    separar::Separacion::Error(t) => {
                        w.set_sep_activo(false);
                        e.sep_cancelar = None;
                        w.set_estado(t.into());
                    }
                    separar::Separacion::Instalando(l) => w.set_sep_log(l.into()),
                    separar::Separacion::Instalado(ok, t) => {
                        w.set_sep_instalando(false);
                        w.set_separador_cpu(separar::instalado_cpu().is_some());
                        w.set_separador_gpu(separar::instalado_gpu().is_some());
                        if ok && separar::instalado_gpu().is_some() {
                            w.set_sep_usar_gpu(true);
                        }
                        w.set_estado(t.into());
                    }
                    separar::Separacion::Listo { nombre, inicio, region, pistas } => {
                        w.set_sep_activo(false);
                        e.sep_cancelar = None;
                        let aviso = e.colocar_separadas(&nombre, inicio, region, pistas);
                        w.set_total(e.total());
                        e.refrescar_dispositivos();
                        w.set_estado(aviso.into());
                    }
                }
            }
            // Curva de tono: lo que terminó de procesarse y, cada tanto, lo que hay que procesar.
            while let Ok(t) = recibir_tono.try_recv() {
                e.recibir_tono(t);
            }
            if cuadro % 15 == 7 {
                e.revisar_tono(&enviar_tono);
            }
            while let Ok(imp) = recibir_audio.try_recv() {
                let aviso = e.colocar_importados(imp);
                w.set_total(e.total());
                w.set_elegido(e.elegido);
                e.refrescar_dispositivos();
                w.set_detalle(e.detalle().into());
                w.set_estado(aviso.into());
            }
            // Medidores, cursor y tiempo: mientras suena se dibujan 30 veces por segundo (cada cuadro
            // los vuelve a dibujar enteros; a 30 se ve igual de fluido y cuesta la mitad).
            if !motor.playing.load(Relaxed) || cuadro % 2 == 0 {
                let dt = antes.elapsed().as_secs_f32().clamp(0.0, 0.25);
                antes = Instant::now();
                // Sube enseguida y cae 20 dB por segundo; el pico queda hasta que se reinicia.
                let medir = |e: &mut Estado, k: usize, p: &Params| {
                    let nuevo = p.meter.take();
                    let (a, b) = (db(e.niveles[k].max(1e-6)), db(nuevo.max(1e-6)));
                    let d = if b > a { b } else { (a - 20.0 * dt).max(b) };
                    e.niveles[k] = if d <= -90.0 { 0.0 } else { 10f32.powf(d / 20.0) };
                    e.picos[k] = e.picos[k].max(e.niveles[k]);
                    Medicion {
                        nivel: fader_pos(e.niveles[k]),
                        pico: fader_pos(e.picos[k]),
                        pico_db: texto_db(e.picos[k]),
                        saturado: db(e.picos[k]) > 0.0,
                    }
                };
                let n = e.pistas.len();
                if medidas.row_count() != n {
                    medidas.set_vec(vec![Medicion { pico_db: "-∞".into(), ..Default::default() }; n]);
                }
                for k in 0..n {
                    let params = e.pistas[k].params.clone();
                    let m = medir(&mut e, k, &params);
                    if medidas.row_data(k).as_ref() != Some(&m) {
                        medidas.set_row_data(k, m);
                    }
                }
                // Visores en vivo y reducción de ganancia de las tarjetas de la pista elegida.
                for (d, f) in e.fx_elegidos().iter().enumerate() {
                    if let Some(mut v) = e.dispositivos.row_data(d) {
                        let mut cambio = efectos::vivo(f, &mut v);
                        let r = efectos::reduccion(f);
                        if (v.reduccion - r).abs() > 0.05 {
                            v.reduccion = r;
                            cambio = true;
                        }
                        if cambio {
                            e.dispositivos.set_row_data(d, v);
                        }
                    }
                }
                let master = motor.clone();
                let m = medir(&mut e, n, &master.master);
                if w.get_medida_master() != m {
                    w.set_medida_master(m);
                }
                // Posición, tiempo y compás.
                let pos = motor.pos.load(Relaxed) as f32 / sr as f32;
                w.set_cursor(pos);
                w.set_tiempo(format!("{}:{:04.1}", (pos / 60.0) as u32, pos % 60.0).into());
                // Compás . tiempo . semicorchea (en métricas de x/8 el tiempo es la corchea).
                let n = metrica().0;
                let (k, frac) = e.compas_en(pos as f64);
                let tiempos = frac as f32 * n as f32;
                w.set_posicion(format!("{}.{}.{}", k + 1, tiempos as u32 + 1, (tiempos.fract() * 4.0) as u32 + 1).into());
                // Tempo del lugar donde está el cursor (cambia con la pista de tempo).
                let ahora = if motor.playing.load(Relaxed) { e.bpm_en(pos as f64) } else { bpm() };
                let texto = if (ahora - ahora.round()).abs() < 0.05 { format!("{ahora:.0}") } else { format!("{ahora:.1}") };
                if w.get_tempo().as_str() != texto {
                    w.set_tempo(texto.into());
                }
            }
            w.set_sonando(motor.playing.load(Relaxed));
            w.set_alto_total(e.alto_total);
            // Buses (para los menús de envíos y salida del mixer).
            let buses: Vec<BusVista> = e.pistas.iter().enumerate().filter(|(_, p)| p.bus).map(|(k, p)| BusVista { nombre: p.nombre.as_str().into(), indice: k as i32 }).collect();
            let actuales = w.get_buses();
            if actuales.row_count() != buses.len() || buses.iter().enumerate().any(|(k, b)| actuales.row_data(k).as_ref() != Some(b)) {
                w.set_buses(ModelRc::new(VecModel::from(buses)));
            }
            // Inspector: la región elegida y la pista.
            e.vista_inspector(&w);
            // Cursor del editor de afinación y del espectral.
            let c = e.afinacion_cursor();
            if (w.get_afinacion_cursor() - c).abs() > 1e-4 {
                w.set_afinacion_cursor(c);
            }
            let c = e.espectro_cursor();
            if (w.get_espectro_cursor() - c).abs() > 1e-4 {
                w.set_espectro_cursor(c);
            }
            // Guardado automático: cada tantos minutos, si hay cambios y la canción ya tiene carpeta.
            let cada = e.ajustes.autoguardado.unwrap_or(5);
            if cada > 0 && e.autoguardado.elapsed().as_secs() >= cada as u64 * 60 {
                e.autoguardado = Instant::now();
                if e.cambios != e.guardado
                    && !motor.recording.load(Relaxed)
                    && let Some(dir) = e.dir.clone()
                {
                    match e.guardar(&dir) {
                        Ok(()) => w.set_estado(format!("Guardado automático ({})", chrono_hora()).into()),
                        Err(err) => w.set_estado(format!("No se pudo guardar automáticamente: {err:#}").into()),
                    }
                }
            }
            // Pistas globales (acordes, tempo y compases) cuando cambian.
            let clave = (e.globales_version, bpm().to_bits(), METRICA.load(Relaxed), (e.total() / 10.0) as u32);
            if clave != globales_vistas {
                globales_vistas = clave;
                e.aplicar_tempo();
                e.refrescar_globales(&w);
                w.set_compas(compas_s());
                w.set_tiempos_compas(metrica().0 as i32);
            }
            // Barra de estado: formato y carga.
            let bloque = motor.bloque.load(Relaxed);
            let formato = if bloque > 0 { format!("{:.1} kHz · {bloque} muestras ({:.1} ms) · {}", sr as f32 / 1000.0, bloque as f32 / sr as f32 * 1000.0, motor.sistema) } else { format!("{:.1} kHz · {}", sr as f32 / 1000.0, motor.sistema) };
            w.set_formato(formato.clone().into());
            // Latencia aproximada: un búfer de entrada y uno de salida.
            let ms = bloque as f32 / sr as f32 * 1000.0;
            w.set_latencia(if bloque > 0 { format!("Entrada ≈ {ms:.1} ms · Salida ≈ {ms:.1} ms · Ida y vuelta ≈ {:.1} ms", ms * 2.0) } else { "Latencia: la que elige el sistema".to_string() }.into());
            w.set_info_motor(format!("{formato} · entrada: {} canales", motor.in_channels).into());
            // Teclados MIDI enchufados o desenchufados mientras QUANTUM está abierto.
            if let Some(aviso) = e.revisar_teclados() {
                w.set_estado(aviso.into());
            }
            // Plugins: cuando termina la búsqueda se suman al selector; sus ventanas se atienden.
            let paso_plugins = plugins::paso();
            if w.get_buscando_plugins() != paso_plugins {
                w.set_buscando_plugins(paso_plugins.into());
            }
            if plugins::encontrados().is_some() && !e.catalogo.iter().any(|x| !matches!(x, efectos::Efecto::Interno(_))) && !e.plugins_sumados {
                e.plugins_sumados = true;
                e.catalogo = efectos::catalogo();
                w.set_tipos(ModelRc::new(VecModel::from(efectos::tipos(&e.catalogo, &e.filtro_efectos))));
            }
            {
                let Estado { pistas, master_fx, ventanas, .. } = &mut *e;
                ventanas.atender(pistas.iter().flat_map(|p| p.plugin.iter().chain(&p.fx)).chain(master_fx.iter()));
            }
            let con_ventana = usize::try_from(e.elegido).ok().and_then(|i| e.pistas.get(i)).and_then(|p| p.plugin.as_ref()).is_some_and(|f| plugins::tiene_ventana(f));
            if w.get_hay_instrumento_plugin() != con_ventana {
                w.set_hay_instrumento_plugin(con_ventana);
            }
            // La carga del DSP cambia en cada bloque: se muestra 4 veces por segundo y en % enteros
            // (si cambiara en cada cuadro, la ventana entera se volvería a dibujar 60 veces por segundo).
            cuadro += 1;
            if cuadro % 15 == 0 {
                w.set_carga((motor.carga.get() * 100.0).round() / 100.0);
            }
        });
    }
    // Prueba de importación: QUANTUM_PRUEBA_IMPORTAR=origen|destino busca las canciones del origen
    // y copia «Mi canción 2» al destino (sin tocar la carpeta de proyectos del usuario).
    if let Some(v) = std::env::var("QUANTUM_PRUEBA_IMPORTAR")
        .ok()
        .filter(|v| v.contains('|'))
    {
        let (origen, destino) = v.split_once('|').unwrap();
        let canciones = proyecto::buscar_canciones(Path::new(origen), 5);
        println!(
            "encontradas {}: {:?}",
            canciones.len(),
            canciones
                .iter()
                .map(|c| c
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string())
                .collect::<Vec<_>>()
        );
        if let Some(c) = canciones.iter().find(|c| c.ends_with("Mi canción 2")) {
            let d = proyecto::destino_libre(Path::new(destino), "Mi canción 2");
            match proyecto::copiar_cancion(c, &d) {
                Ok(b) => println!("copiada a {} ({:.1} MB)", d.display(), b as f64 / 1e6),
                Err(err) => println!("error: {err}"),
            }
        }
        return Ok(None);
    }
    // Prueba del sistema con el motor real: QUANTUM_PRUEBA_SISTEMA=carpeta graba (audio y una nota
    // MIDI inyectada), corta y deshace, cambia el tempo y exporta la mezcla en esa carpeta.
    if let Some(dir) = std::env::var_os("QUANTUM_PRUEBA_SISTEMA") {
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let mut e = estado.borrow_mut();
        // Grabar: una pista de audio y una de instrumento, armadas.
        e.agregar_vacia(TipoPista::Audio);
        e.agregar_vacia(TipoPista::Instrumento);
        let n = e.pistas.len();
        e.pistas[n - 2].params.arm.store(true, Relaxed);
        e.pistas[n - 1].params.arm.store(true, Relaxed);
        motor.pos.store(0, Relaxed);
        match e.empezar_grabacion() {
            Ok(t) => println!("grabar: {t}"),
            Err(t) => println!("grabar (no se pudo): {t}"),
        }
        let espera = |ms| std::thread::sleep(Duration::from_millis(ms));
        espera(400);
        if let Ok(mut tx) = motor.midi_tx.lock() {
            let _ = tx.push([0x90, 64, 100]);
        }
        espera(600);
        if let Ok(mut tx) = motor.midi_tx.lock() {
            let _ = tx.push([0x80, 64, 0]);
        }
        espera(500);
        e.vaciar_colas();
        // A mitad de la toma ya se ve su onda en la pista de audio.
        e.vista_grabacion();
        let provisoria = slint::Model::row_data(&*e.regiones[n - 2], 0);
        println!(
            "durante la toma: {} · {:.2} s desde {:.2} s",
            provisoria.as_ref().map_or("sin región".into(), |r| r.nombre.to_string()),
            provisoria.as_ref().map_or(0.0, |r| r.largo),
            provisoria.as_ref().map_or(0.0, |r| r.inicio)
        );
        println!("{}", e.terminar_grabacion());
        println!(
            "  audio: {} regiones · instrumento: {} regiones, {} notas",
            e.pistas[n - 2].clips.len(),
            e.pistas[n - 1].clips.len(),
            e.pistas[n - 1]
                .clips
                .first()
                .and_then(|c| c.notes())
                .map_or(0, |v| v.len())
        );
        // Deshacer y rehacer un corte.
        let antes = e.pistas[0].clips.len();
        e.paso();
        e.cortar_region(0, 0, 3.0);
        let cortada = e.pistas[0].clips.len();
        e.deshacer();
        let deshecha = e.pistas[0].clips.len();
        e.rehacer();
        println!(
            "deshacer: {antes} → cortar {cortada} → deshacer {deshecha} → rehacer {}",
            e.pistas[0].clips.len()
        );
        // Tempo.
        fijar_bpm(90.0);
        println!("tempo: {} BPM, compás {:.3} s", texto_tempo(), compas_s());
        // Exportar.
        let fin = e
            .pistas
            .iter()
            .flat_map(|p| &p.clips)
            .map(|c| c.end())
            .max()
            .unwrap_or(0);
        drop(e);
        let muestras = motor.bounce(0, fin, None);
        let ruta = dir.join("mezcla.wav");
        match project::export(&ruta, project::Format::Wav24, sr, &muestras) {
            Ok(_) => println!(
                "exportar: {} ({:.2} s, pico {:.2})",
                ruta.display(),
                muestras.len() as f32 / 2.0 / sr as f32,
                muestras.iter().fold(0f32, |m, v| m.max(v.abs()))
            ),
            Err(err) => println!("exportar (falló): {err:#}"),
        }
        return Ok(None);
    }
    // Prueba de guardado: QUANTUM_GUARDAR_EN=carpeta guarda lo abierto (con un EQ en la primera
    // pista y el volumen de la segunda bajado) y termina.
    if let Some(dir) = std::env::var_os("QUANTUM_GUARDAR_EN") {
        let mut e = estado.borrow_mut();
        if let Some(p) = e.pistas.first_mut() {
            p.fx.push(Arc::new(Fx::new(FxKind::Eq, sr)));
        }
        if let Some(p) = e.pistas.get(1) {
            p.params.gain.set(0.5);
            p.params.mute.store(true, Relaxed);
        }
        e.meta.title = "Prueba de guardado".into();
        match e.guardar(Path::new(&dir)) {
            Ok(()) => println!("Guardada en {}", Path::new(&dir).display()),
            Err(err) => {
                eprintln!("No se pudo guardar: {err:#}");
                std::process::exit(1);
            }
        }
        return Ok(None);
    }
    if let (Some(ruta), Some(v)) = (&captura, &ventana_captura) {
        // QUANTUM_CAPTURA_PANEL: «mixer» muestra el mixer abajo; «efectos» agrega un EQ y un
        // compresor a la pista elegida para ver sus tarjetas.
        match std::env::var("QUANTUM_CAPTURA_PANEL").as_deref() {
            Ok("mixer") => {
                ventana.set_pestana_panel(1);
                ventana.set_alto_mixer(500.0);
                // Un bus con un envío y una salida, para ver el ruteo en las tiras.
                let mut e = estado.borrow_mut();
                let b = e.nueva_bus();
                e.pistas[0].envios.push((b, 0.5));
                e.pistas[1].salida = Some(b);
                e.reconstruir_grafo();
                e.refrescar_canales();
            }
            Ok("lapiz") => {
                // Una curva dibujada con el lápiz en «Caja» y «Bombo» llevada al tercer lugar.
                let mut e = estado.borrow_mut();
                e.pistas[1].auto_visible = true;
                e.pistas[1].alto = 120.0;
                for k in 0..=80 {
                    let t = k as f32 * 0.2;
                    e.auto_dibujar(1, t, 0.55 + 0.35 * (t * 0.9).sin(), k == 0);
                }
                e.cerrar_gesto();
                let puntos = e.pistas[1].vol_auto.len();
                e.mover_pista(0, 2);
                e.controles_midi.push((74, "vol:2".into()));
                eprintln!("lápiz: {puntos} puntos · orden: {:?} · controles: {}", e.pistas.iter().map(|p| p.nombre.clone()).collect::<Vec<_>>(), e.texto_controles(2));
                e.elegido = 2;
                ventana.set_elegido(2);
                ventana.set_ver_inspector(true);
                e.vista_inspector(&ventana);
                e.acomodar();
            }
            Ok("asistente") => {
                let mut e = estado.borrow_mut();
                for (k, n) in ["C", "G", "Am"].iter().enumerate() {
                    let t = e.inicio_compas(k as u32);
                    e.poner_acorde(t + 1e-4, n, None);
                }
                e.asis_t = e.inicio_compas(3);
                e.refrescar_globales(&ventana);
                e.vista_asistente(&ventana);
                ventana.invoke_mostrar_asistente();
            }
            Ok("tono") => {
                let mut e = estado.borrow_mut();
                let sr_f = e.sr() as f64;
                if let Some(p) = e.pistas.get_mut(3) {
                    p.tono_auto = vec![(0, 0.5), ((4.0 * sr_f) as u64, 0.5), ((6.0 * sr_f) as u64, 0.75), ((10.0 * sr_f) as u64, 0.75), ((12.0 * sr_f) as u64, 0.375)];
                    p.auto_param = 2;
                    p.auto_visible = true;
                    p.alto = 130.0;
                }
                e.acomodar();
            }
            Ok("separar") => {
                ventana.set_separador_cpu(true);
                ventana.set_separador_gpu(false);
                ventana.set_sep_usar_gpu(false);
                ventana.set_sep_mascara(0b001011);
                ventana.set_sep_activo(true);
                ventana.set_sep_progreso(0.42);
                ventana.set_sep_texto("Separando «Canción» con el procesador… 42 % · faltan unos 75 s".into());
                ventana.invoke_mostrar_separar();
            }
            Ok("metronomo") => {
                let mut e = estado.borrow_mut();
                e.ajustes.clic_modo = Some(1);
                e.ajustes.clic_estilo = Some(3);
                e.vista_metronomo(&ventana);
                ventana.invoke_mostrar_metronomo();
            }
            Ok("secciones") => {
                // Pista de arreglo: tres secciones, duplicar el verso y llevar la intro al final.
                let mut e = estado.borrow_mut();
                let t = |e: &Estado, k: u32| e.inicio_compas(k);
                let (a, b, c) = (t(&e, 0), t(&e, 2), t(&e, 4));
                e.agregar_seccion(a, "Intro");
                e.agregar_seccion(b, "Verso");
                e.agregar_seccion(c, "Coro");
                let ocho = t(&e, 8);
                e.borde_seccion(2, false, ocho);
                let antes: Vec<_> = e.pistas[0].clips.iter().map(|c| (c.start, c.len)).collect();
                e.duplicar_seccion(1);
                let fin = e.secciones.last().map_or(0.0, |s| s.fin);
                e.mover_seccion(0, fin);
                let despues: Vec<_> = e.pistas[0].clips.iter().map(|c| (c.start, c.len)).collect();
                eprintln!("secciones: {:?}", e.secciones.iter().map(|s| (s.nombre.clone(), s.inicio, s.fin)).collect::<Vec<_>>());
                eprintln!("pista 1 antes: {antes:?}\npista 1 después: {despues:?}");
                e.refrescar_globales(&ventana);
                ventana.set_total(e.total());
            }
            Ok("edicion") => {
                // Las mismas funciones que usan los tiradores y la cuchilla.
                let mut e = estado.borrow_mut();
                let sr_f = e.sr();
                let cortada = e.cortar_region(0, 0, 3.0);
                if let Some(c) = e.pistas.get_mut(1).and_then(|p| p.clips.get_mut(0)) {
                    (c.fade_in, c.fade_out) = ((0.6 * sr_f) as u64, (1.2 * sr_f) as u64);
                }
                if let Some(c) = e.pistas.get_mut(2).and_then(|p| p.clips.get_mut(0)) {
                    c.gain = 10f32.powf(-9.0 / 20.0);
                }
                let largo = e
                    .pistas
                    .get(3)
                    .and_then(|p| p.clips.first())
                    .map_or(1.0, |c| c.len as f32 / sr_f);
                let estirada = e.estirar_region(3, 0, largo * 1.25).is_ok();
                if let Some(p) = e.pistas.get_mut(2) {
                    p.vol_auto = vec![
                        (0, 0.8),
                        ((4.0 * sr_f) as u64, 0.3),
                        ((8.0 * sr_f) as u64, 0.9),
                        ((12.0 * sr_f) as u64, 0.5),
                    ];
                    p.auto_visible = true;
                }
                e.altura_onda = 1.6;
                ventana.set_escala_onda(1.6);
                e.refrescar_ondas();
                e.acomodar();
                e.reconstruir_grafo();
                ventana.set_total(e.total());
                println!(
                    "cortada: {cortada} · estirada: {estirada} · regiones de Bombo: {} (fundidos {} y {})",
                    e.pistas[0].clips.len(),
                    e.pistas[0].clips[0].fade_out,
                    e.pistas[0].clips.get(1).map_or(0, |c| c.fade_in)
                );
            }
            Ok(v @ ("pianoroll" | "partitura")) => {
                // La primera región MIDI que haya, en el piano roll o en la partitura.
                let mut e = estado.borrow_mut();
                let hallada = e.pistas.iter().enumerate().find_map(|(i, p)| {
                    p.clips
                        .iter()
                        .position(|c| c.notes().is_some())
                        .map(|r| (i, r))
                });
                if let Some((i, r)) = hallada {
                    e.elegido = i as i32;
                    ventana.set_elegido(i as i32);
                    e.elegir_region(Some((i, r)));
                    refrescar_roll(&e, &ventana);
                }
                ventana.set_pestana_panel(if v == "pianoroll" { 2 } else { 3 });
            }
            Ok("afinacion") => {
                // La región QUANTUM_REGION (0) de la pista QUANTUM_PISTA (0) en el editor de afinación;
                // QUANTUM_AFINAR=corregir|enderezar aplica una corrección a todas sus notas.
                let num = |v: &str| std::env::var(v).ok().and_then(|x| x.parse::<usize>().ok()).unwrap_or(0);
                let (i, r) = (num("QUANTUM_PISTA"), num("QUANTUM_REGION"));
                let mut e = estado.borrow_mut();
                e.elegido = i as i32;
                ventana.set_elegido(i as i32);
                e.elegir_region(Some((i, r)));
                drop(e);
                ejecutar("afinar");
                let mut e = estado.borrow_mut();
                let t0 = Instant::now();
                match std::env::var("QUANTUM_AFINAR").as_deref() {
                    Ok("corregir") => e.afinacion_corregir_todo(),
                    Ok("enderezar") => {
                        e.afinacion_corregir_todo();
                        e.afinacion_enderezar(1.0);
                    }
                    _ => {}
                }
                e.sintetizar_afinacion();
                let sintesis = t0.elapsed().as_secs_f32();
                e.vista_afinacion(&ventana);
                if let Some(s) = &e.afinacion {
                    let desvio: f32 = s.notas.iter().map(|n| (n.destino() - n.destino().round()).abs()).sum::<f32>() / s.notas.len().max(1) as f32;
                    let antes: f32 = s.notas.iter().map(|n| (n.centro - n.centro.round()).abs()).sum::<f32>() / s.notas.len().max(1) as f32;
                    println!(
                        "afinación: {} notas · desafinación media {:.1} → {:.1} centésimas · síntesis {:.2} s",
                        s.notas.len(),
                        antes * 100.0,
                        desvio * 100.0,
                        sintesis
                    );
                }
                let mut lejos = e.afinacion_verificar();
                if !lejos.is_empty() {
                    lejos.iter_mut().for_each(|x| *x = x.abs() * 100.0);
                    lejos.sort_by(f32::total_cmp);
                    println!(
                        "audio afinado, vuelto a analizar: {} notas medidas · mediana {:.1} centésimas del objetivo · 90 % a menos de {:.1}",
                        lejos.len(),
                        lejos[lejos.len() / 2],
                        lejos[lejos.len() * 9 / 10]
                    );
                }
                println!("estado: {}", ventana.get_estado());
            }
            Ok("librerias") => {
                ventana.set_pestana_biblioteca(1);
                ventana.set_ver_inspector(true);
            }
            Ok("lateral-efectos") => {
                ventana.set_pestana_biblioteca(2);
                ventana.invoke_buscar_efecto("".into());
                let quiero = if std::env::var_os("QUANTUM_CAPTURA_SYNC").is_some() { "QUANTUM Sync (igualar voces)" } else { "QUANTUM EQ" };
                let k = estado.borrow().catalogo.iter().position(|x| x.nombre() == quiero).unwrap_or(0);
                ventana.invoke_ver_efecto(k as i32);
            }
            Ok(v @ ("exportar-reaper" | "exportar-ardour")) => {
                ejecutar(v);
                println!("{}", ventana.get_estado());
            }
            Ok("teclados") => {
                // Dos teclados virtuales (como si se enchufaran por USB): se detectan solos; la pista
                // de instrumento 1 escucha solo el A y la 2 solo el B; se graba un do tocado en el A.
                use midir::os::unix::VirtualOutput;
                let mut e = estado.borrow_mut();
                println!("entradas de audio de la interfaz: {} · teclados al empezar: {:?}", e.motor.in_channels, e.midi_teclados.iter().map(|n| entradas::nombre_corto(n)).collect::<Vec<_>>());
                let crear = |n: &str| midir::MidiOutput::new("prueba").ok().and_then(|o| o.create_virtual(n).ok());
                let (mut a, b) = (crear("Teclado A"), crear("Teclado B"));
                e.midi_revisado = Instant::now() - Duration::from_secs(5);
                println!("al enchufar: {:?}", e.revisar_teclados());
                let nombre = |e: &Estado, x: &str| e.midi_teclados.iter().find(|n| n.contains(x)).cloned();
                e.agregar_vacia(TipoPista::Instrumento);
                e.agregar_vacia(TipoPista::Instrumento);
                let n = e.pistas.len();
                (e.pistas[n - 2].teclado, e.pistas[n - 1].teclado) = (nombre(&e, "Teclado A"), nombre(&e, "Teclado B"));
                e.pistas[n - 2].params.arm.store(true, Relaxed);
                e.pistas[n - 1].params.arm.store(true, Relaxed);
                e.reconstruir_grafo();
                e.refrescar_canales();
                println!("etiquetas: «{}» · «{}» · audio: «{}»", e.etiqueta_entrada(n - 2), e.etiqueta_entrada(n - 1), e.etiqueta_entrada(0));
                let _ = e.empezar_grabacion();
                std::thread::sleep(Duration::from_millis(300));
                if let Some(a) = a.as_mut() {
                    let _ = a.send(&[0x90, 60, 100]);
                    std::thread::sleep(Duration::from_millis(300));
                    let _ = a.send(&[0x80, 60, 0]);
                }
                std::thread::sleep(Duration::from_millis(300));
                e.vaciar_colas();
                e.terminar_grabacion();
                let cuenta = |p: &Pista| p.clips.iter().filter_map(|c| c.notes()).map(|v| v.len()).sum::<usize>();
                println!("grabado: pista del A {} notas · pista del B {} notas (esperado 1 y 0)", cuenta(&e.pistas[n - 2]), cuenta(&e.pistas[n - 1]));
                drop((a, b));
                std::thread::sleep(Duration::from_millis(200));
                e.midi_revisado = Instant::now() - Duration::from_secs(5);
                println!("al desenchufar: {:?} · la pista del A dice «{}»", e.revisar_teclados(), e.etiqueta_entrada(n - 2));
            }
            Ok("entrada") => {
                // El menú de la entrada de la primera pista, con el mixer abajo.
                ventana.set_pestana_panel(1);
                estado.borrow_mut().elegido = 0;
                ventana.set_elegido(0);
                ejecutar("elegir-entrada");
            }
            Ok("demo-mixer") => {
                // Como al abrir la demo desde la bienvenida, con el mixer abajo.
                ventana.invoke_accion_bienvenida("demo".into());
                ventana.set_pestana_panel(1);
                ventana.set_ver_mixer(true);
                if std::env::var_os("QUANTUM_PRUEBA_PERILLA").is_some() {
                    use slint::{LogicalPosition, platform::{PointerEventButton, WindowEvent}};
                    let v = ventana.window();
                    let mut buf = vec![slint::platform::software_renderer::PremultipliedRgbaColor::default(); (captura::ancho() * captura::alto()) as usize];
                    ventana_captura.as_ref().unwrap().draw_if_needed(|r| { r.render(&mut buf, captura::ancho() as usize); });
                    let pos = |y: f32| LogicalPosition::new(72.0, y);
                    v.dispatch_event(WindowEvent::PointerMoved { position: pos(590.0) });
                    v.dispatch_event(WindowEvent::PointerPressed { position: pos(590.0), button: PointerEventButton::Left });
                    for k in 1..=8 {
                        v.dispatch_event(WindowEvent::PointerMoved { position: pos(590.0 - 8.0 * k as f32) });
                    }
                    v.dispatch_event(WindowEvent::PointerReleased { position: pos(526.0), button: PointerEventButton::Left });
                    println!("perilla (captura): panorama {:.2}", estado.borrow().pistas[0].params.pan.get());
                }
            }
            Ok("mixer-micro") => {
                ventana.set_pestana_panel(1);
                ventana.set_alto_mixer(560.0);
                ventana.set_mixer_micro(true);
                let mut e = estado.borrow_mut();
                let sr = e.motor.sample_rate;
                for (i, kinds) in [(0, vec![FxKind::Compressor, FxKind::Eq]), (1, vec![FxKind::Reverb]), (3, vec![FxKind::Delay])] {
                    if let Some(p) = e.pistas.get_mut(i) {
                        p.fx.extend(kinds.into_iter().map(|k| Arc::new(Fx::new(k, sr))));
                    }
                }
                e.ajustes.dim_solo = Some(true);
                e.vista_metronomo(&ventana);
                e.reconstruir_grafo();
                e.refrescar_canales();
            }
            Ok("sync") => {
                // Ventana de QUANTUM Sync con el resultado de igualar un doble sintético.
                let mut e = estado.borrow_mut();
                let sr = e.motor.sample_rate as f32;
                let voz = |notas: &[(f32, f32, f32)]| -> Vec<[f32; 2]> {
                    let mut x = vec![[0f32; 2]; (3.2 * sr) as usize];
                    for &(a, b, m) in notas {
                        let f = 440.0 * 2f32.powf((m - 69.0) / 12.0);
                        let (ia, ib) = ((a * sr) as usize, (b * sr) as usize);
                        let mut fase = 0f32;
                        for (i, s) in x.iter_mut().enumerate().take(ib).skip(ia) {
                            let t = (i - ia) as f32 / sr;
                            let env = (t / 0.02).min(1.0) * (((ib - i) as f32 / sr) / 0.05).min(1.0);
                            fase += f * (1.0 + 0.004 * (t * 33.0).sin()) / sr;
                            let v: f32 = (1..10).map(|h| (std::f32::consts::TAU * fase * h as f32).sin() / h as f32).sum();
                            *s = [v * env * 0.15; 2];
                        }
                    }
                    x
                };
                let guia = voz(&[(0.2, 0.9, 64.0), (1.0, 1.6, 67.0), (1.8, 2.9, 69.0)]);
                let doble = voz(&[(0.26, 0.95, 64.35), (0.96, 1.58, 67.3), (1.86, 2.95, 68.7)]);
                let r = engine::igualar::igualar(&guia, &doble, sr, &e.sync_ajustes);
                e.sync_guia = Some(0);
                e.sync_marcadas = vec![false; e.pistas.len()];
                for k in [1, 2] {
                    if let Some(m) = e.sync_marcadas.get_mut(k) {
                        *m = true;
                    }
                }
                e.sync_ver = Some(1);
                let mono = |a: &[[f32; 2]]| a.iter().map(|s| (s[0] + s[1]) * 0.5).collect::<Vec<f32>>();
                e.sync_vista = Some(sync_voces::Vista { pista: 1, inicio: 0, guia: mono(&guia), antes: mono(&doble), despues: Some(mono(&r.audio)), tono_guia: r.tono_guia.clone(), tono_doble: r.tono_doble.clone() });
                e.vista_sync(&ventana);
                if std::env::var_os("QUANTUM_CAPTURA_ZOOM").is_some() {
                    e.sync_zoom = (0.03, 0.4);
                }
                if std::env::var_os("QUANTUM_CAPTURA_PARTE").is_some() {
                    e.sync_alcance = 1;
                    e.sync_marca = Some(((0.95 * sr) as u64, (1.65 * sr) as u64));
                }
                e.sync_dibujar(&ventana);
                if let Some(vs) = e.sync_win.as_ref() {
    vs.set_sync_estado(format!("1 región igualada · tiempo {:.0} → {:.0} ms · afinación {:.0} → {:.0} centésimas · Ctrl+Z deshace", r.desfase_antes_ms, r.desfase_despues_ms, r.tono_antes, r.tono_despues).into());
                    vs.set_sync_con_guia(true);
                    vs.set_sync_escucha(3);
                    vs.set_sync_cursor(0.42);
                    let _ = vs.show();
                }
            }
            Ok("master") => {
                // Dos canciones sintéticas en la vista Master, con medidores de ejemplo.
                let mut e = estado.borrow_mut();
                let sr = e.motor.sample_rate as usize;
                for (k, (nombre, segs, amp)) in [("Amanecer", 34, 0.35f32), ("Ciudad de noche", 41, 0.6), ("Final", 26, 0.25)].into_iter().enumerate() {
                    let audio: Vec<[f32; 2]> = (0..sr * segs)
                        .map(|i| {
                            let t = i as f32 / sr as f32;
                            let env = amp * (0.55 + 0.45 * (t * (0.7 + k as f32 * 0.3)).sin().abs()) * (t * 3.0).min(1.0);
                            let v = env * ((t * 220.0 * std::f32::consts::TAU).sin() * 0.6 + (t * 331.0 * std::f32::consts::TAU).sin() * 0.4);
                            [v, v * 0.95]
                        })
                        .collect();
                    e.master_agregar(nombre.into(), audio);
                }
                e.master_elegida = 1;
                e.master_preparar();
                e.elegido = -2;
                e.master_historia = (0..900).map(|k| -15.5 + 2.5 * (k as f32 * 0.02).sin() + (k as f32 * 0.31).sin()).collect();
                ventana.set_vista(2);
                ventana.set_elegido(-2);
                e.refrescar_dispositivos();
                e.vista_master(&ventana);
                e.motor.master_pos.store((sr * 50) as u64, Relaxed);
                for _ in 0..15 {
                    e.master_vivo(&ventana);
                }
                e.motor.master_medidor.momentaneo.set(-12.8);
                e.motor.master_medidor.corto.set(-13.9);
                e.motor.master_medidor.true_peak.set(-1.2);
                ventana.set_master_integrado(-14.4);
                ventana.set_master_momentaneo(-12.8);
                ventana.set_master_corto(-13.9);
                ventana.set_master_tp(-1.2);
                ventana.set_master_lra(6.3);
                ventana.set_master_correlacion(0.82);
            }
            Ok("zoom-largo") => {
                // Mucho zoom con la pista elegida: el tramo de tempo y la fila miden cientos de miles
                // de píxeles (antes cerraba el programa con el dibujante por software).
                ventana.set_zoom(400.0);
                ventana.set_elegido(0);
                ventana.set_loop(true);
                ventana.set_loop_inicio(0.0);
                ventana.set_loop_fin(300.0);
            }
            Ok("plugin-aparte") => {
                // QUANTUM EQ en su propia ventana (en la captura se ve solo esa ventana).
                let f = {
                    let mut e = estado.borrow_mut();
                    let sr = e.motor.sample_rate;
                    let eq = Arc::new(Fx::new(FxKind::EqPro, sr));
                    for (k, v) in [(0, 1.0), (2, 80.0), (12, 1.0), (14, 300.0), (15, -3.0), (30, 1.0), (32, 6000.0), (33, -6.0), (34, 2.0)] {
                        eq.params[k].set(v);
                    }
                    e.pistas[0].fx.push(eq.clone());
                    e.reconstruir_grafo();
                    eq
                };
                flotantes::abrir(&estado, &ventana.as_weak(), f)?;
            }
            Ok("dinamica") => {
                // QUANTUM EQ y el compresor óptico en la pista elegida, con el panel alto.
                let mut e = estado.borrow_mut();
                let sr = e.motor.sample_rate;
                if let Some(p) = e.pistas.first_mut() {
                    let eq = Fx::new(FxKind::EqPro, sr);
                    // Corte de graves, una campana fija y una dinámica en 6 kHz (bajando ahora 5 de 8 dB).
                    for (k, v) in [(0, 1.0), (2, 80.0), (12, 1.0), (14, 300.0), (15, -3.0), (30, 1.0), (32, 6000.0), (33, -8.0), (34, 2.0), (62 + 10, 1.0), (62 + 11, -30.0)] {
                        eq.params[k].set(v);
                    }
                    eq.reduccion[5].set(-5.0);
                    p.fx.push(Arc::new(eq));
                    let opto = Fx::new(FxKind::Opto, sr);
                    opto.readout[0].set(6.5);
                    opto.vivo.nivel[0].set(0.4);
                    p.fx.push(Arc::new(opto));
                    if std::env::var_os("QUANTUM_CAPTURA_CONGELAR").is_some() {
                        for f in &p.fx {
                            f.bypass.store(true, Relaxed);
                        }
                    }
                    if std::env::var_os("QUANTUM_CAPTURA_COMPRESOR").is_some() {
                        let c = Fx::new(FxKind::Compressor, sr);
                        c.readout[0].set(4.0);
                        c.vivo.nivel[0].set(0.3);
                        p.fx.remove(0);
                        p.fx.push(Arc::new(c));
                    }
                }
                ventana.set_alto_mixer(430.0);
                e.reconstruir_grafo();
                e.refrescar_dispositivos();
            }
            Ok("efectos") => {
                let mut e = estado.borrow_mut();
                let sr = e.motor.sample_rate;
                if let Some(p) = e.pistas.first_mut() {
                    p.fx.push(Arc::new(Fx::new(FxKind::Eq, sr)));
                    p.fx.push(Arc::new(Fx::new(FxKind::Compressor, sr)));
                    p.fx.push(Arc::new(Fx::new(FxKind::Reverb, sr)));
                }
                e.reconstruir_grafo();
                e.refrescar_dispositivos();
            }
            _ => {}
        }
        ventana.show()?;
        // QUANTUM_PRUEBA_ARRASTRE: arrastres de verdad con el mouse (eventos de la ventana) sobre la
        // demo, y el resultado de cada uno.
        if std::env::var_os("QUANTUM_PRUEBA_ARRASTRE").is_some() {
            use slint::LogicalPosition;
            use slint::platform::{PointerEventButton, WindowEvent};
            let arrastre = |desde: (f32, f32), hasta: (f32, f32)| {
                let pos = |x: f32, y: f32| LogicalPosition::new(x, y);
                v.dispatch_event(WindowEvent::PointerMoved {
                    position: pos(desde.0, desde.1),
                });
                let r = v.dispatch_event_with_result(WindowEvent::PointerPressed {
                    position: pos(desde.0, desde.1),
                    button: PointerEventButton::Left,
                });
                if std::env::var_os("QUANTUM_DEPURAR").is_some() {
                    println!("  presionar en {desde:?}: {r:?} · tamaño {:?}", v.size());
                }
                for k in 1..=8 {
                    let f = k as f32 / 8.0;
                    v.dispatch_event(WindowEvent::PointerMoved {
                        position: pos(
                            desde.0 + (hasta.0 - desde.0) * f,
                            desde.1 + (hasta.1 - desde.1) * f,
                        ),
                    });
                    slint::platform::update_timers_and_animations();
                }
                v.dispatch_event(WindowEvent::PointerReleased {
                    position: pos(hasta.0, hasta.1),
                    button: PointerEventButton::Left,
                });
                slint::platform::update_timers_and_animations();
            };
            // Dibujar una vez para que existan los elementos.
            let mut buf = vec![
                slint::platform::software_renderer::PremultipliedRgbaColor::default();
                (captura::ancho() * captura::alto()) as usize
            ];
            v.request_redraw();
            v.draw_if_needed(|r| {
                r.render(&mut buf, captura::ancho() as usize);
            });
            let sr_f = sr as f32;
            // 0) Comprobación: clic en el botón de loop (arriba) cambia el loop.
            let antes = motor.looping.load(Relaxed);
            arrastre((513.0, 54.0), (513.0, 54.0));
            println!("clic en loop: {} → {}", antes, motor.looping.load(Relaxed));
            // 1) Mover la región de Caja 120 px a la derecha (3 s a 40 px/s).
            arrastre((600.0, 245.0), (720.0, 245.0));
            println!("elegida tras presionar: {:?}", estado.borrow().seleccion);
            let caja = estado.borrow().pistas[1].clips[0].start as f32 / sr_f;
            // 2) Subir 10 px la raya de ganancia de Caja (≈ +7,2 dB): ahora la región empieza en 3 s.
            let x_gan = 270.0 + caja * 40.0 + 60.0;
            arrastre((x_gan, 226.0), (x_gan, 216.0));
            let gan = 20.0 * estado.borrow().pistas[1].clips[0].gain.log10();
            // 3) Fundido de entrada de Charles: el tirador a la izquierda, 40 px a la derecha (1 s).
            arrastre((270.0, 290.0), (310.0, 290.0));
            let fade = estado.borrow().pistas[2].clips[0].fade_in as f32 / sr_f;
            // 4) Estirar Bajo: el tirador de abajo a la derecha, 80 px a la derecha (+2 s, 112,5 %).
            let largo_bajo = estado.borrow().pistas[3].clips[0].len as f32 / sr_f;
            let x_fin = 270.0 + largo_bajo * 40.0;
            arrastre((x_fin - 5.0, 408.0), (x_fin + 75.0, 408.0));
            let estirado = estado.borrow().pistas[3].clips[0].len as f32 / sr_f;
            println!(
                "estirar: Bajo {largo_bajo:.2} s → {estirado:.2} s (esperado {:.2}) · Bombo sigue en {:.2} s",
                largo_bajo + 2.0,
                estado.borrow().pistas[0].clips[0].start as f32 / sr_f
            );
            // 5) Subir el borde del panel inferior 100 px, en pasos: el panel sigue al mouse.
            let alto_antes = ventana.get_alto_mixer();
            let mut altos = vec![];
            v.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(580.0, 428.0) });
            v.dispatch_event(WindowEvent::PointerPressed { position: LogicalPosition::new(580.0, 428.0), button: PointerEventButton::Left });
            for k in 1..=10 {
                v.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(580.0, 428.0 - 10.0 * k as f32) });
                slint::platform::update_timers_and_animations();
                altos.push(ventana.get_alto_mixer() - alto_antes);
            }
            v.dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(580.0, 328.0), button: PointerEventButton::Left });
            println!("panel inferior: +{:.0} px (esperado +100) · pasos {:?}", ventana.get_alto_mixer() - alto_antes, altos.iter().map(|a| a.round() as i32).collect::<Vec<_>>());
            // 8) Regla (a 40 px/s desde x = 270): marcar el loop de 2 s a 6 s arrastrando, un clic
            // que mueve el cursor sin tocar el loop, estirar el borde derecho a 8 s y mover la zona 1 s.
            let lazo = || (motor.loop_start.load(Relaxed) as f32 / sr_f, motor.loop_end.load(Relaxed) as f32 / sr_f, motor.looping.load(Relaxed));
            arrastre((350.0, 106.0), (510.0, 106.0));
            let l1 = lazo();
            arrastre((430.0, 106.0), (430.0, 106.0));
            let (cur, l2) = (motor.pos.load(Relaxed) as f32 / sr_f, lazo());
            arrastre((508.0, 92.0), (588.0, 92.0));
            let l3 = lazo();
            arrastre((470.0, 92.0), (510.0, 92.0));
            let l4 = lazo();
            println!("loop: marcar {:.2}–{:.2} s encendido {} (esperado 2–6, true)", l1.0, l1.1, l1.2);
            println!("loop: clic → cursor {cur:.2} s, loop sigue {:.2}–{:.2} (esperado 4, 2–6)", l2.0, l2.1);
            println!("loop: estirar borde → {:.2}–{:.2} (esperado 2–8) · mover → {:.2}–{:.2} (esperado 3–9)", l3.0, l3.1, l4.0, l4.1);
            // 7) Bordes de Bombo (empieza en 0, dura 16 s, a 40 px/s): el izquierdo 40 px a la
            // derecha (recorta 1 s), luego 20 px a la izquierda (recupera 0,5 s); el derecho 80 px
            // a la izquierda (recorta 2 s).
            let datos = |e: &Estado| { let c = &e.pistas[0].clips[0]; (c.start as f32 / sr_f, c.offset as f32 / sr_f, c.len as f32 / sr_f) };
            arrastre((273.0, 155.0), (313.0, 155.0));
            let a = datos(&estado.borrow());
            arrastre((313.0, 155.0), (293.0, 155.0));
            let b = datos(&estado.borrow());
            let fin = 270.0 + (b.0 + b.2) * 40.0;
            arrastre((fin - 3.0, 155.0), (fin - 83.0, 155.0));
            let c = datos(&estado.borrow());
            println!("bordes: recortar inicio → empieza {:.2} s, recorte {:.2} s, dura {:.2} s (esperado 1, 1, 15)", a.0, a.1, a.2);
            println!("bordes: recuperar → empieza {:.2} s, recorte {:.2} s, dura {:.2} s (esperado 0.5, 0.5, 15.5)", b.0, b.1, b.2);
            println!("bordes: recortar final → dura {:.2} s (esperado 13.5)", c.2);
            // 6) Perilla de panorama de Bombo en el mixer: 60 px arriba (≈ +0,5).
            let pan_antes = estado.borrow().pistas[0].params.pan.get();
            arrastre((72.0, 490.0), (72.0, 430.0));
            println!("perilla de panorama: {pan_antes:.2} → {:.2} (esperado ≈ 0.50)", estado.borrow().pistas[0].params.pan.get());
            println!("mover: Caja empieza en {caja:.2} s (esperado 3.00)");
            println!("ganancia: {gan:+.1} dB (esperado ≈ +7.2)");
            println!("fundido: {fade:.2} s (esperado 1.00)");
            println!(
                "deshacer disponible: {}",
                estado.borrow().historial.puede_deshacer()
            );
        }
        // QUANTUM_PRUEBA_AZAR=N: N acciones al azar con el mouse y el teclado sobre la ventana (clics,
        // dobles clics, clic derecho, arrastres, rueda con Ctrl o Mayús, teclas y atajos) para buscar
        // cierres inesperados. QUANTUM_SEMILLA cambia la secuencia.
        if let Some(n) = std::env::var("QUANTUM_PRUEBA_AZAR").ok().and_then(|v| v.parse::<usize>().ok()) {
            let mut azar = Azar::nuevo();
            let mut buf = vec![slint::platform::software_renderer::PremultipliedRgbaColor::default(); (captura::ancho() * captura::alto()) as usize];
            for paso in 0..n {
                accion_al_azar(ventana.window(), &mut azar, captura::ancho() as f32, captura::alto() as f32, paso);
                slint::platform::update_timers_and_animations();
                if paso % 25 == 0 {
                    v.request_redraw();
                    v.draw_if_needed(|r| {
                        r.render(&mut buf, captura::ancho() as usize);
                    });
                }
            }
            let e = estado.borrow();
            println!("azar: {n} acciones sin cierres · {} pistas · {} regiones", e.pistas.len(), e.pistas.iter().map(|p| p.clips.len()).sum::<usize>());
        }
        // Unos cuadros del reloj para que lleguen medidores y posición.
        for _ in 0..3 {
            slint::platform::update_timers_and_animations();
            std::thread::sleep(Duration::from_millis(20));
        }
        if let Err(e) = captura::guardar(v, ruta) {
            eprintln!("No se pudo guardar la captura: {e}");
            std::process::exit(1);
        }
        println!("Captura guardada en {ruta}");
        return Ok(None);
    }
    // QUANTUM_PRUEBA_DIALOGO: abre «Abrir canción» y cuenta los cuadros del reloj durante 3 s con el
    // diálogo abierto (si el diálogo bloqueara la ventana, no habría ninguno); luego se cierra.
    let _prueba_dialogo = std::env::var_os("QUANTUM_PRUEBA_DIALOGO").map(|_| {
        let ejecutar = ejecutar.clone();
        let cuadros = Rc::new(std::cell::Cell::new(0u32));
        let abierto = std::cell::Cell::new(false);
        let inicio = Instant::now();
        let t = Timer::default();
        t.start(TimerMode::Repeated, Duration::from_millis(16), move || {
            let ms = inicio.elapsed().as_millis();
            if !abierto.get() && ms > 300 {
                abierto.set(true);
                ejecutar("abrir");
                cuadros.set(0);
            }
            cuadros.set(cuadros.get() + 1);
            if ms > 3300 {
                println!("diálogo abierto: la ventana siguió respondiendo ({} cuadros en 3 s)", cuadros.get());
                let _ = slint::quit_event_loop();
            }
        });
        t
    });
    // QUANTUM_PRUEBA_PERILLA: en la ventana de verdad, con la demo y el mixer abajo, arrastra la
    // perilla de panorama de la primera tira y dice cuánto cambió.
    let _prueba_perilla = std::env::var_os("QUANTUM_PRUEBA_PERILLA").map(|_| {
        let (debil, estado) = (ventana.as_weak(), estado.clone());
        let inicio = Instant::now();
        let mut paso = 0;
        let t = Timer::default();
        t.start(TimerMode::Repeated, Duration::from_millis(50), move || {
            use slint::{LogicalPosition, platform::{PointerEventButton, WindowEvent}};
            let Some(w) = debil.upgrade() else { return };
            let ms = inicio.elapsed().as_millis();
            let v = w.window();
            let pos = |y: f32| LogicalPosition::new(72.0, y);
            match paso {
                0 if ms > 300 => {
                    v.set_size(slint::LogicalSize::new(1440.0, 880.0));
                    w.invoke_accion_bienvenida("demo".into());
                    w.set_pestana_panel(1);
                    w.set_ver_mixer(true);
                    paso = 1;
                }
                1 if ms > 1500 => {
                    println!("tamaño {:?} · escala {} · bienvenida {} · vista {} · pestaña {}", v.size(), v.scale_factor(), w.get_ver_bienvenida(), w.get_vista(), w.get_pestana_panel());
                    // Clic en el botón M de la primera tira.
                    let m = LogicalPosition::new(41.0, 646.0);
                    v.dispatch_event(WindowEvent::PointerMoved { position: m });
                    v.dispatch_event(WindowEvent::PointerPressed { position: m, button: PointerEventButton::Left });
                    v.dispatch_event(WindowEvent::PointerReleased { position: m, button: PointerEventButton::Left });
                    println!("mute tras clic en M: {}", estado.borrow().pistas.first().is_some_and(|p| p.params.mute.load(Relaxed)));
                    v.dispatch_event(WindowEvent::PointerMoved { position: pos(590.0) });
                    v.dispatch_event(WindowEvent::PointerPressed { position: pos(590.0), button: PointerEventButton::Left });
                    // Todo en el mismo ciclo: entre ciclos llegan los movimientos del mouse real.
                    for k in 1..=8 {
                        v.dispatch_event(WindowEvent::PointerMoved { position: pos(590.0 - 8.0 * k as f32) });
                    }
                    paso = 10;
                }
                10 => {
                    v.dispatch_event(WindowEvent::PointerReleased { position: pos(526.0), button: PointerEventButton::Left });
                    let e = estado.borrow();
                    println!("perilla (ventana real): panorama {:.2} · en la tira {:.2}", e.pistas.first().map_or(-9.0, |p| p.params.pan.get()), w.get_canales().row_data(0).map_or(-9.0, |c| c.pan));
                    drop(e);
                    // Arrastre de lado (40 px a la izquierda) y rueda (4 pasos arriba) en la segunda tira.
                    let x2 = LogicalPosition::new(170.0, 590.0);
                    v.dispatch_event(WindowEvent::PointerMoved { position: x2 });
                    v.dispatch_event(WindowEvent::PointerPressed { position: x2, button: PointerEventButton::Left });
                    for k in 1..=4 {
                        v.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(170.0 - 10.0 * k as f32, 590.0) });
                    }
                    v.dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(130.0, 590.0), button: PointerEventButton::Left });
                    let lado = estado.borrow().pistas[1].params.pan.get();
                    let x3 = LogicalPosition::new(268.0, 590.0);
                    v.dispatch_event(WindowEvent::PointerMoved { position: x3 });
                    for _ in 0..4 {
                        v.dispatch_event(WindowEvent::PointerScrolled { position: x3, delta_x: 0.0, delta_y: 120.0 });
                    }
                    println!("perilla de lado: {lado:.2} (esperado ≈ -0.33) · con la rueda: {:.2} (esperado 0.20)", estado.borrow().pistas[2].params.pan.get());
                    paso = 11;
                }
                11 if ms > 3500 => {
                    let _ = slint::quit_event_loop();
                }
                _ => {}
            }
        });
        t
    });
    // QUANTUM_PRUEBA_VIVA=N: la prueba al azar sobre la ventana de verdad (dibujo en la GPU, audio
    // sonando, cambios de tamaño), una acción cada 4 ms; al terminar, la app se cierra sola.
    let _prueba_viva = std::env::var("QUANTUM_PRUEBA_VIVA").ok().and_then(|v| v.parse::<usize>().ok()).map(|n| {
        let (debil, motor) = (ventana.as_weak(), motor.clone());
        let mut azar = Azar::nuevo();
        let mut paso = 0;
        let t = Timer::default();
        t.start(TimerMode::Repeated, Duration::from_millis(4), move || {
            let Some(w) = debil.upgrade() else { return };
            if paso >= n {
                println!("viva: {n} acciones sin cierres");
                let _ = slint::quit_event_loop();
                return;
            }
            let tam = w.window().size().to_logical(w.window().scale_factor());
            if paso % 300 == 0 {
                // Tamaño de ventana al azar, y que suene.
                w.window().set_size(slint::LogicalSize::new(900.0 + azar.n(900) as f32, 600.0 + azar.n(500) as f32));
                motor.playing.store(true, Relaxed);
            }
            accion_al_azar(w.window(), &mut azar, tam.width, tam.height, paso);
            paso += 1;
        });
        t
    });
    // QUANTUM_REPRODUCIR: empieza a sonar al abrir (para medir el rendimiento reproduciendo).
    if std::env::var_os("QUANTUM_REPRODUCIR").is_some() {
        motor.playing.store(true, Relaxed);
    }
    ventana.show()?;
    Ok(Some(Box::new((ventana, reloj, _midi, _audio, _prueba_dialogo, _prueba_viva, _prueba_perilla))))
}

/// Con `QUANTUM_TIEMPOS`, suma lo que tarda cada vuelta del reloj y lo muestra cada 3 s.
struct Medida<'a>(Option<(Instant, &'a mut Duration, &'a mut Instant)>);

impl Drop for Medida<'_> {
    fn drop(&mut self) {
        if let Some((t0, gastado, desde)) = self.0.as_mut() {
            **gastado += t0.elapsed();
            if desde.elapsed() > Duration::from_secs(3) {
                println!("reloj: {:.1} % del tiempo", gastado.as_secs_f64() / desde.elapsed().as_secs_f64() * 100.0);
                **gastado = Duration::ZERO;
                **desde = Instant::now();
            }
        }
    }
}

/// Números al azar (xorshift) para las pruebas; `QUANTUM_SEMILLA` cambia la secuencia.
struct Azar(u64);

impl Azar {
    fn nuevo() -> Self {
        Self(std::env::var("QUANTUM_SEMILLA").ok().and_then(|v| v.parse().ok()).filter(|&s: &u64| s != 0).unwrap_or(0x9E37_79B9_7F4A_7C15))
    }
    fn n(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as u32
    }
}

/// Una acción al azar sobre la ventana: clic (o clic derecho, o doble), arrastre, rueda o tecla, a
/// veces con Ctrl, Mayús o Alt.
fn accion_al_azar(v: &slint::Window, azar: &mut Azar, ancho: f32, alto: f32, paso: usize) {
    use slint::LogicalPosition;
    use slint::platform::{Key, PointerEventButton, WindowEvent};
    let tecla = |t: SharedString, abajo: bool| {
        v.dispatch_event(if abajo { WindowEvent::KeyPressed { text: t } } else { WindowEvent::KeyReleased { text: t } });
    };
    let teclas: [SharedString; 28] = [
        " ".into(), "i".into(), "m".into(), "s".into(), "r".into(), "b".into(), "c".into(), "v".into(), "x".into(), "z".into(),
        "a".into(), "d".into(), "l".into(), "1".into(), "2".into(), "+".into(), "-".into(),
        Key::Delete.into(), Key::Backspace.into(), Key::Escape.into(), Key::Return.into(), Key::Home.into(), Key::End.into(),
        Key::LeftArrow.into(), Key::RightArrow.into(), Key::UpArrow.into(), Key::DownArrow.into(), Key::Tab.into(),
    ];
    let mods: [SharedString; 3] = [Key::Control.into(), Key::Shift.into(), Key::Alt.into()];
    let (x, y) = (azar.n(ancho as u32) as f32, azar.n(alto as u32) as f32);
    let pos = LogicalPosition::new(x, y);
    let m = azar.n(8);
    let modif = if m < 3 { Some(mods[m as usize].clone()) } else { None };
    if let Some(t) = &modif {
        tecla(t.clone(), true);
    }
    let tipo = azar.n(100);
    if std::env::var_os("QUANTUM_DEPURAR").is_some() {
        println!("paso {paso}: tipo {tipo} en ({x:.0}, {y:.0}) modificador {modif:?}");
    }
    v.dispatch_event(WindowEvent::PointerMoved { position: pos });
    match tipo {
        0..=29 => {
            let b = if azar.n(6) == 0 { PointerEventButton::Right } else { PointerEventButton::Left };
            let veces = if azar.n(4) == 0 { 2 } else { 1 };
            for _ in 0..veces {
                v.dispatch_event(WindowEvent::PointerPressed { position: pos, button: b });
                v.dispatch_event(WindowEvent::PointerReleased { position: pos, button: b });
            }
        }
        30..=54 => {
            let (dx, dy) = (azar.n(400) as f32 - 200.0, azar.n(300) as f32 - 150.0);
            let a = |f: f32| LogicalPosition::new((x + dx * f).clamp(0.0, ancho - 1.0), (y + dy * f).clamp(0.0, alto - 1.0));
            v.dispatch_event(WindowEvent::PointerPressed { position: pos, button: PointerEventButton::Left });
            for k in 1..=6 {
                v.dispatch_event(WindowEvent::PointerMoved { position: a(k as f32 / 6.0) });
                slint::platform::update_timers_and_animations();
            }
            v.dispatch_event(WindowEvent::PointerReleased { position: a(1.0), button: PointerEventButton::Left });
        }
        55..=74 => {
            let d = if azar.n(2) == 0 { 120.0 } else { -120.0 };
            let (dx, dy) = if azar.n(4) == 0 { (d, 0.0) } else { (0.0, d) };
            v.dispatch_event(WindowEvent::PointerScrolled { position: pos, delta_x: dx, delta_y: dy });
        }
        _ => {
            let t = teclas[azar.n(teclas.len() as u32) as usize].clone();
            tecla(t.clone(), true);
            tecla(t, false);
        }
    }
    if let Some(t) = modif {
        tecla(t, false);
    }
}

/// Sampler de una pista al abrir: lee el .sfz, o primero descarga el instrumento clásico.
fn cargar_instrumento(carga: cancion::Carga, sr: u32) -> Result<Sampler, String> {
    let sfz = match carga {
        cancion::Carga::Sfz(p) => p,
        cancion::Carga::Clasico(e) => {
            clasicos::instalar(e).map_err(|x| format!("no se pudo descargar «{}»: {x}", e.name))?;
            cancion::primer_sfz(&clasicos::dir(e.id))
                .ok_or_else(|| format!("«{}» se descargó pero no trae un .sfz", e.name))?
        }
    };
    Sampler::load(&sfz, sr).map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Copiar y pegar un efecto conserva su tipo, sus parámetros y si está apagado.
    #[test]
    fn copiar_y_pegar_efecto() {
        let f = Fx::new(FxKind::Compressor, 48_000);
        f.params[0].set(-24.0);
        f.params[1].set(8.0);
        f.bypass.store(true, Relaxed);
        let pegado = CopiaFx::de(&f).crear(48_000).unwrap();
        assert_eq!(pegado.kind, FxKind::Compressor);
        assert_eq!(pegado.params[0].get(), -24.0);
        assert_eq!(pegado.params[1].get(), 8.0);
        assert!(pegado.bypass.load(Relaxed));
        // Es otro efecto: cambiar el pegado no toca el original.
        pegado.params[0].set(-6.0);
        assert_eq!(f.params[0].get(), -24.0);
    }

    /// La onda se dibuja a la medida del cuerpo de la región y solo con su parte del audio.
    #[test]
    fn onda_de_una_parte() {
        let mut frames = vec![[0.0f32; 2]; 1000];
        frames[750] = [1.0, 1.0];
        let buf = AudioBuf::new("x".into(), frames);
        // Alfa del píxel (x, y) y la fila más alta pintada en una columna.
        let alfa = |img: &slint::SharedPixelBuffer<slint::Rgba8Pixel>, x: usize, y: usize| img.as_slice()[y * img.width() as usize + x].a;
        let todo = onda(&buf, 0, 1000, 300.0, 50.0, 1.0);
        let mitad = onda(&buf, 0, 500, 300.0, 50.0, 1.0);
        // Ocupa el tamaño pedido.
        assert_eq!((todo.width(), todo.height()), (300, 50));
        // El pico (muestra 750 → columna 225) llega casi arriba; en la primera mitad no está.
        assert!(alfa(&todo, 225, 1) > 0);
        assert!((0..300).all(|x| alfa(&mitad, x, 1) == 0));
        // El silencio es una línea fina al medio.
        assert!(alfa(&todo, 10, 25) > 0 && alfa(&todo, 10, 20) == 0);
        // La altura de la onda la recorta en el borde.
        let grande = onda(&buf, 0, 1000, 300.0, 50.0, 4.0);
        assert!(alfa(&grande, 225, 0) > 0);
    }
}
