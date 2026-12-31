//! El estado de QUANTUM sin nada de interfaz: el motor de audio, la canción abierta y sus pistas.
//! Vive en el hilo de la interfaz (los objetos de QML lo leen y lo cambian desde ahí); el hilo de
//! audio solo ve lo que se le pasa al motor por sus atómicos y su grafo.
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// Canción leída en otro hilo, esperando que el refresco la ponga en el motor.
type Carga = std::sync::mpsc::Receiver<(PathBuf, Result<nucleo::cancion::Abierta, String>)>;

/// Una foto para deshacer: tempo, métrica, pistas, la elegida, acordes, grupos, marcadores,
/// carpetas y VCA.
#[derive(Clone)]
pub struct Foto {
    bpm: f32,
    metrica: (u32, u32),
    pistas: Vec<nucleo::pista::Pista>,
    elegida: Option<usize>,
    acordes: Vec<nucleo::acordes::Acorde>,
    grupos: Vec<nucleo::pista::Grupo>,
    marcadores: Vec<(f64, String)>,
    marcas_color: Vec<(f64, u32)>,
    carpetas: Vec<nucleo::pista::Carpeta>,
    vcas: Vec<nucleo::pista::Vca>,
}

/// Una región que se procesa en otro hilo (estirar): pista, región y el resultado.
type Proceso = std::sync::mpsc::Receiver<(usize, usize, Result<engine::Clip, String>)>;

pub struct Estado {
    /// El motor (si se pudo abrir el audio) y el aviso si no.
    pub motor: Option<Arc<engine::Engine>>,
    pub aviso_motor: String,
    pub bpm: Cell<f32>,
    pub metrica: Cell<(u32, u32)>,
    pub dir: RefCell<Option<PathBuf>>,
    pub cambios: Cell<bool>,
    pub cargando: RefCell<Option<Carga>>,
    /// Instrumentos que se cargan después de abrir (librerías y plugins): lo que va llegando y
    /// cuántos faltan.
    pub instrumentos: RefCell<Option<(std::sync::mpsc::Receiver<(Arc<engine::Params>, nucleo::cancion::Cargado)>, usize)>>,
    pub pistas: RefCell<Vec<nucleo::pista::Pista>>,
    pub acordes: RefCell<Vec<nucleo::acordes::Acorde>>,
    pub grupos: RefCell<Vec<nucleo::pista::Grupo>>,
    pub marcadores: RefCell<Vec<(f64, String)>>,
    pub marcas_color: RefCell<Vec<(f64, u32)>>,
    pub carpetas: RefCell<Vec<nucleo::pista::Carpeta>>,
    pub vcas: RefCell<Vec<nucleo::pista::Vca>>,
    pub modo_edicion: Cell<u8>,
    /// Los toques de «Tap» (para sacar el tempo del promedio).
    pub toques: RefCell<Vec<std::time::Instant>>,
    /// Sube con cada cambio que se ve (las vistas se vuelven a dibujar cuando cambia).
    pub version: Cell<u64>,
    /// La pista elegida y la última región elegida en el arreglo (pista, región).
    pub elegida: Cell<Option<usize>>,
    pub region: Cell<Option<(usize, usize)>>,
    /// Imán a la rejilla y paso de la rejilla (1 = compás, 4 = negra, 8 = corchea…).
    pub iman: Cell<bool>,
    pub rejilla: Cell<u32>,
    /// Herramienta del arreglo: 0 puntero, 1 cuchilla, 2 goma, 3 rango.
    pub herramienta: Cell<u8>,
    /// Deshacer y rehacer (hasta 100 pasos); los cambios seguidos en menos de 1 s se juntan.
    atras: RefCell<Vec<Foto>>,
    adelante: RefCell<Vec<Foto>>,
    ultimo_paso: Cell<Option<std::time::Instant>>,
    /// Regiones que se están procesando en otro hilo.
    pub procesos: RefCell<Vec<Proceso>>,
    /// El último aviso para la barra de estado (lo lee `Cancion`).
    pub aviso: RefCell<Option<String>>,
    /// La toma en curso, los teclados MIDI conectados (tienen que seguir vivos) y sus nombres.
    pub grabacion: RefCell<nucleo::grabacion::Grabacion>,
    midi: RefCell<Option<Box<dyn std::any::Any>>>,
    pub midi_nombres: RefCell<Vec<String>>,
    /// Regiones copiadas: (cuántas pistas debajo de la primera, la región).
    portapapeles: RefCell<Vec<(usize, engine::Clip)>>,
    /// Punch (grabar solo dentro del bucle) y cuenta previa (compases; 0 = sin cuenta).
    pub punch: Cell<bool>,
    pub cuenta: Cell<u32>,
    /// El rango de tiempo elegido: (desde, hasta) en segundos y de qué pista a qué pista.
    pub rango: Cell<Option<(f64, f64, usize, usize)>>,
    /// Si el rango se marcó en el carril de una toma: cuál (el rango es solo de esa toma).
    pub rango_toma: Cell<Option<usize>>,
    /// Videos de la canción: datos, carpeta de fotogramas y si ya están listos.
    pub videos: RefCell<std::collections::HashMap<String, (nucleo::video::Info, PathBuf, bool)>>,
    videos_listos: RefCell<Vec<std::sync::mpsc::Receiver<(String, Result<usize, String>)>>>,
    /// Niveles de las pistas y del Master con su caída: se leen del motor una vez por cuadro y los
    /// usan el arreglo, el mixer y el inspector.
    pub niveles: RefCell<Vec<f32>>,
    pub nivel_master: Cell<f32>,
    /// Ventanas propias de los plugins VST3 abiertas.
    pub ventanas: RefCell<nucleo::plugins::Ventanas>,
    /// Plugins que se abren en otro hilo (los de Windows por yabridge tardan): adónde van y el
    /// resultado.
    plugins: RefCell<Vec<std::sync::mpsc::Receiver<(Option<usize>, Option<usize>, String, Result<engine::Fx, String>)>>>,
    /// Audio que se importa (decodificándose en otro hilo): pista de destino, segundo y archivos.
    importando: RefCell<Option<Importacion>>,
    /// Escucha previa de la biblioteca (decodificándose).
    pub escucha: RefCell<Option<std::sync::mpsc::Receiver<Vec<[f32; 2]>>>>,
    /// Librería (SFZ) que se está cargando en una pista: la pista, el id y el sampler cuando termina.
    cargando_lib: RefCell<Vec<(usize, String, std::sync::mpsc::Receiver<Result<engine::Sampler, String>>)>>,
    /// El sampler que se está rearmando (se cambió un control de su librería) y las pistas que
    /// esperan su turno.
    #[allow(clippy::type_complexity)]
    recarga: RefCell<Option<(Arc<engine::Params>, nucleo::librerias::Ajuste, std::sync::mpsc::Receiver<Result<engine::Sampler, String>>)>>,
    por_recargar: RefCell<Vec<Arc<engine::Params>>>,
    /// Librerías que se están descargando (y la pista donde usarla al terminar, si se pidió).
    pub descargas: RefCell<Vec<(&'static nucleo::librerias::Paquete, Arc<std::sync::Mutex<nucleo::librerias::Descarga>>, Option<usize>)>>,
    /// Las entradas MIDI que había en la última revisión (para notar las que se enchufan) y cuándo.
    pub midi_vistos: RefCell<Vec<String>>,
    midi_revisado: Cell<Option<std::time::Instant>>,
    /// Hasta cuándo se miraron las notas del teclado (ver `revisar_notas`).
    notas_vistas: Cell<std::time::Instant>,
    /// La última nota tocada en el teclado: (tecla, fuerza, canal 1..16).
    pub ultima_nota: Cell<Option<(u8, u8, u8)>>,
    /// Cuándo se avisó por última vez de una tecla fuera del rango del instrumento.
    aviso_rango: Cell<Option<std::time::Instant>>,
    /// Los puertos MIDI de salida del sistema (se revisan cada 2 s).
    pub midi_salidas_vistas: RefCell<Vec<String>>,
    /// El groove sacado de una región (para aplicarlo a otras).
    pub groove: RefCell<Option<nucleo::generar::Groove>>,
    /// Escala de la canción (resaltar y plegar en el piano roll, transponer por grados).
    pub escala: Cell<Option<nucleo::escalas::Escala>>,
    /// Lo último tocado en el teclado para «Capturar MIDI»: (cuándo, lugar de la canción si
    /// estaba sonando, evento).
    captura: RefCell<std::collections::VecDeque<(std::time::Instant, Option<u64>, engine::MidiEvent)>>,
    /// Entrada por pasos: el cursor (frame de la canción; `None` = apagada), el largo del paso y
    /// cuándo llegó la última nota (para juntar los acordes).
    pub pasos: Cell<Option<u64>>,
    pub pasos_largo: Cell<u64>,
    pasos_ultimo: Cell<Option<std::time::Instant>>,
    /// Salidas MIDI externas abiertas, por nombre de puerto.
    pub salidas_midi: RefCell<std::collections::HashMap<String, engine::SalidaAbierta>>,
    /// Cuántas notas muy suaves seguidas llegaron del teclado (para avisar).
    fuerzas_bajas: Cell<u32>,
    /// La pista de instrumento que escucha sola por estar elegida (como en Ableton Live): al
    /// elegir otra, deja de escuchar.
    escucha_auto: Cell<Option<usize>>,
    /// MIDI a audio en curso: la pista, la región y el resultado cuando termina.
    a_audio: RefCell<Option<(usize, usize, std::sync::mpsc::Receiver<Result<engine::Clip, String>>)>>,
}

/// Audio importado: (pista de destino, desde qué segundo, (nombre, ruta en la canción, audio)).
type Importacion = std::sync::mpsc::Receiver<(Option<usize>, f64, Vec<(String, String, Result<Vec<[f32; 2]>, String>)>)>;

/// El nombre de un puerto MIDI sin lo que repite ALSA («A-Series Keyboard:A-Series Keyboard
/// Keyboard 28:0» → «A-Series Keyboard Keyboard»).
pub fn corto_puerto(n: &str) -> String {
    let n = n.split_once(':').map_or(n, |(_, r)| r);
    let n = n.rsplit_once(' ').filter(|(_, r)| r.contains(':') && r.chars().all(|c| c.is_ascii_digit() || c == ':')).map_or(n, |(a, _)| a);
    n.trim().to_string()
}

thread_local! {
    static ESTADO: Estado = Estado::nuevo();
}

/// El estado compartido (solo desde el hilo de la interfaz).
pub fn con<R>(f: impl FnOnce(&Estado) -> R) -> R {
    ESTADO.with(f)
}

impl Estado {
    fn nuevo() -> Self {
        let ajustes = nucleo::proyecto::Ajustes::cargar();
        let (motor, aviso_motor) = match engine::Engine::start(&ajustes.audio()) {
            Ok((motor, flujos)) => {
                // Los flujos de audio tienen que seguir vivos mientras dure la app.
                std::mem::forget(flujos);
                motor.dim_solo.store(ajustes.dim_solo.unwrap_or(false), Relaxed);
                (Some(motor), String::new())
            }
            Err(e) => (None, format!("Sin audio: {e:#}")),
        };
        // Plugins VST3, VST2 y LV2: se buscan en otro hilo al iniciar.
        nucleo::plugins::buscar(nucleo::plugins::carpetas(&ajustes));
        Estado {
            motor,
            aviso_motor,
            bpm: Cell::new(120.0),
            metrica: Cell::new((4, 4)),
            dir: RefCell::new(None),
            cambios: Cell::new(false),
            cargando: RefCell::new(None),
            instrumentos: RefCell::new(None),
            pistas: RefCell::new(vec![]),
            acordes: RefCell::new(vec![]),
            grupos: RefCell::new(vec![]),
            marcadores: RefCell::new(vec![]),
            marcas_color: RefCell::new(vec![]),
            carpetas: RefCell::new(vec![]),
            vcas: RefCell::new(vec![]),
            modo_edicion: Cell::new(0),
            toques: RefCell::new(vec![]),
            version: Cell::new(0),
            elegida: Cell::new(None),
            region: Cell::new(None),
            iman: Cell::new(true),
            rejilla: Cell::new(4),
            herramienta: Cell::new(0),
            atras: RefCell::new(vec![]),
            adelante: RefCell::new(vec![]),
            ultimo_paso: Cell::new(None),
            procesos: RefCell::new(vec![]),
            aviso: RefCell::new(None),
            grabacion: RefCell::new(Default::default()),
            midi: RefCell::new(None),
            midi_nombres: RefCell::new(vec![]),
            portapapeles: RefCell::new(vec![]),
            punch: Cell::new(false),
            cuenta: Cell::new(0),
            rango: Cell::new(None),
            rango_toma: Cell::new(None),
            videos: RefCell::new(Default::default()),
            videos_listos: RefCell::new(vec![]),
            niveles: RefCell::new(vec![]),
            nivel_master: Cell::new(0.0),
            ventanas: RefCell::new(Default::default()),
            plugins: RefCell::new(vec![]),
            importando: RefCell::new(None),
            escucha: RefCell::new(None),
            a_audio: RefCell::new(None),
            cargando_lib: RefCell::new(Vec::new()),
            recarga: RefCell::new(None),
            por_recargar: RefCell::new(Vec::new()),
            escucha_auto: Cell::new(None),
            midi_vistos: RefCell::new(Vec::new()),
            midi_revisado: Cell::new(None),
            notas_vistas: Cell::new(std::time::Instant::now()),
            ultima_nota: Cell::new(None),
            aviso_rango: Cell::new(None),
            fuerzas_bajas: Cell::new(0),
            salidas_midi: RefCell::new(std::collections::HashMap::new()),
            midi_salidas_vistas: RefCell::new(Vec::new()),
            captura: RefCell::new(std::collections::VecDeque::new()),
            escala: Cell::new(None),
            groove: RefCell::new(None),
            pasos: Cell::new(None),
            pasos_largo: Cell::new(12_000),
            pasos_ultimo: Cell::new(None),
            descargas: RefCell::new(Vec::new()),
        }
    }

    /// Conecta todos los teclados y controladores MIDI al motor (los de antes se sueltan).
    pub fn conectar_midi(&self) {
        let Some(m) = &self.motor else { return };
        *self.midi.borrow_mut() = None;
        let ajustes = nucleo::proyecto::Ajustes::cargar();
        engine::poner_curva_fuerza(ajustes.midi_curva);
        let (conexiones, nombres) = engine::conectar_midi_puertos_menos(m.midi_ext_tx.clone(), &ajustes.midi_apagados);
        *self.midi.borrow_mut() = Some(Box::new(conexiones));
        *self.midi_nombres.borrow_mut() = nombres;
        *self.midi_vistos.borrow_mut() = engine::midi_ports();
        *self.midi_salidas_vistas.borrow_mut() = engine::midi_salidas();
        self.midi_revisado.set(Some(std::time::Instant::now()));
    }

    /// Cada 2 s: si se enchufó o desenchufó un teclado o controlador MIDI, se vuelven a conectar
    /// las entradas (sin reiniciar) y se avisa.
    fn revisar_midi(&self) {
        if self.motor.is_none() || self.midi_revisado.get().is_some_and(|t| t.elapsed().as_secs_f32() < 2.0) {
            return;
        }
        self.midi_revisado.set(Some(std::time::Instant::now()));
        *self.midi_salidas_vistas.borrow_mut() = engine::midi_salidas();
        let ahora = engine::midi_ports();
        let antes = self.midi_vistos.borrow().clone();
        if ahora == antes {
            return;
        }
        let nuevos: Vec<&String> = ahora.iter().filter(|p| !antes.contains(p)).collect();
        let idos: Vec<&String> = antes.iter().filter(|p| !ahora.contains(p)).collect();
        let aviso = if let Some(n) = nuevos.first() {
            format!("MIDI conectado: {}", corto_puerto(n))
        } else if let Some(n) = idos.first() {
            format!("MIDI desconectado: {}", corto_puerto(n))
        } else {
            String::new()
        };
        self.conectar_midi();
        self.reconstruir();
        if !aviso.is_empty() {
            self.avisar(aviso);
        }
    }

    /// Cada cuadro: las notas que llegaron del teclado. Anota la última (se ve en Configuración →
    /// Audio y MIDI) y, si cae fuera del rango del instrumento de la pista elegida (una librería
    /// que suena solo en parte del teclado), avisa: si no, parece que el teclado no anda.
    fn revisar_notas(&self) {
        let ahora = std::time::Instant::now();
        let desde = self.notas_vistas.replace(ahora);
        let llegadas = engine::llegadas_desde(desde);
        // Para «Capturar MIDI»: todo lo tocado, con el lugar de la canción si estaba sonando.
        if !llegadas.is_empty()
            && let Some(m) = &self.motor
        {
            let sonando = m.playing.load(Relaxed) && !m.recording.load(Relaxed);
            let (pos, sr) = (m.pos.load(Relaxed) as f64, m.sample_rate as f64);
            let mut c = self.captura.borrow_mut();
            for &(s, e) in &llegadas {
                let t = desde + std::time::Duration::from_secs_f64(s);
                let lugar = sonando.then(|| (pos - ahora.duration_since(t).as_secs_f64() * sr).max(0.0) as u64);
                c.push_back((t, lugar, e));
            }
            while c.len() > 8192 || c.front().is_some_and(|x| ahora.duration_since(x.0).as_secs() > 600) {
                c.pop_front();
            }
        }
        let notas: Vec<_> = llegadas.into_iter().map(|(_, e)| e).filter(|e| e[0] & 0xF0 == 0x90 && e[2] > 0).collect();
        if !notas.is_empty() && self.pasos.get().is_some() {
            self.entrada_por_pasos(&notas);
        }
        let Some(&ultima) = notas.last() else { return };
        self.ultima_nota.set(Some((ultima[1], ultima[2], (ultima[0] & 0x0F) + 1)));
        if self.aviso_rango.get().is_some_and(|t| t.elapsed().as_secs_f32() < 4.0) {
            return;
        }
        // Notas muy suaves (fuerza baja): casi no suenan. Pasa con teclados de curva «pesada».
        let suaves = self.fuerzas_bajas.get() + notas.iter().filter(|e| e[2] < 24).count() as u32;
        let fuertes = notas.iter().any(|e| e[2] >= 24);
        self.fuerzas_bajas.set(if fuertes { 0 } else { suaves });
        if suaves >= 4 && !fuertes {
            self.fuerzas_bajas.set(0);
            self.aviso_rango.set(Some(ahora));
            self.avisar(format!("El teclado manda notas muy suaves (fuerza {}): en Configuración → Audio y MIDI elige «Más sensible» o «Muy sensible»", ultima[2]));
            return;
        }
        let Some(k) = self.elegida.get() else { return };
        let pistas = self.pistas.borrow();
        let Some(p) = pistas.get(k).filter(|p| p.tipo == nucleo::pista::TipoPista::Instrumento && p.plugin.is_none()) else { return };
        let Some((lo, hi)) = p.sampler.as_ref().and_then(|s| s.rango()) else { return };
        let st = p.params.transponer.load(Relaxed);
        let fuera = notas.iter().map(|e| (e[1] as i32 + st).clamp(0, 127) as u8).find(|&n| n < lo || n > hi);
        let Some(n) = fuera else { return };
        let nombre = crate::arreglo::instrumento_txt(p).unwrap_or_else(|| p.nombre.clone());
        drop(pistas);
        self.aviso_rango.set(Some(ahora));
        let (a, b, x) = (crate::patron::nombre_nota(lo), crate::patron::nombre_nota(hi), crate::patron::nombre_nota(n));
        self.avisar(format!("{nombre} suena de {a} a {b}: {x} queda {} (cambia de octava en el teclado)", if n < lo { "por debajo" } else { "por encima" }));
    }

    /// Entrada por pasos: con el transporte parado, cada nota (o acorde, si llegan juntas) se
    /// escribe en la región MIDI elegida en el cursor de pasos, del largo del paso, y el cursor avanza.
    fn entrada_por_pasos(&self, notas: &[engine::MidiEvent]) {
        let (Some(cursor), Some(m)) = (self.pasos.get(), &self.motor) else { return };
        if m.playing.load(Relaxed) {
            return;
        }
        let Some((k, j)) = self.region.get() else {
            self.avisar("Entrada por pasos: elige una región MIDI");
            return;
        };
        let largo = self.pasos_largo.get().max(1);
        // Un acorde: lo que llega en menos de 80 ms va al mismo paso.
        let ahora = std::time::Instant::now();
        let acorde = self.pasos_ultimo.get().is_some_and(|t| ahora.duration_since(t).as_millis() < 80);
        self.pasos_ultimo.set(Some(ahora));
        let en = if acorde { cursor.saturating_sub(largo) } else { cursor };
        self.paso(acorde);
        {
            let mut pistas = self.pistas.borrow_mut();
            let Some(c) = pistas.get_mut(k).and_then(|p| p.clips.get_mut(j)).filter(|c| c.notes().is_some()) else { return };
            let rel = (en as i64 - c.origin()).max(0) as u64;
            let mut v = c.notes().map(|n| (**n).clone()).unwrap_or_default();
            for e in notas {
                v.push(engine::Note::new(rel, largo * 9 / 10, e[1], e[2]));
            }
            v.sort_by_key(|n| (n.start, n.key));
            c.src = engine::Source::Midi(Arc::new(v));
            // La región crece si el paso queda afuera.
            if en + largo > c.end() {
                c.len = en + largo - c.start;
            }
        }
        let siguiente = if acorde { cursor } else { cursor + largo };
        self.pasos.set(Some(siguiente));
        m.pos.store(siguiente, Relaxed);
        self.cambio();
        self.reconstruir();
    }

    /// Capturar MIDI: lo último que se tocó (hasta un silencio de 8 s) queda como región en la
    /// pista elegida (o en una pista MIDI nueva). Si se tocó con la canción sonando, va donde
    /// sonó; si no, desde el compás del cursor.
    pub fn capturar_midi(&self) -> String {
        let Some(m) = &self.motor else { return "Sin audio no hay MIDI para capturar".into() };
        let eventos: Vec<(std::time::Instant, Option<u64>, engine::MidiEvent)> = {
            let c = self.captura.borrow();
            let v: Vec<_> = c.iter().copied().collect();
            let mut desde = 0;
            for i in (1..v.len()).rev() {
                if v[i].0.duration_since(v[i - 1].0).as_secs_f32() > 8.0 {
                    desde = i;
                    break;
                }
            }
            v[desde..].to_vec()
        };
        if !eventos.iter().any(|e| e.2[0] & 0xF0 == 0x90 && e.2[2] > 0) {
            return "No hay nada tocado para capturar".into();
        }
        let sr = m.sample_rate as f64;
        // Tocado con la canción parada: se busca el tempo. Si la canción está vacía, toma ese tempo
        // (como al empezar una idea); si no, solo se avisa.
        let mut aviso_tempo = String::new();
        if eventos.iter().any(|e| e.1.is_none()) {
            let t0 = eventos[0].0;
            let inicios: Vec<f64> = eventos.iter().filter(|e| e.2[0] & 0xF0 == 0x90 && e.2[2] > 0).map(|e| e.0.duration_since(t0).as_secs_f64()).collect();
            if let Some(bpm) = nucleo::grabacion::tempo_de(&inicios) {
                let vacia = self.pistas.borrow().iter().all(|p| p.clips.is_empty());
                if vacia {
                    self.poner_tempo(bpm);
                    aviso_tempo = format!(" · tempo de la canción: {bpm:.1} bpm (el que tocaste)");
                } else if (bpm - self.bpm.get()).abs() > 1.0 {
                    aviso_tempo = format!(" · tocaste a unos {bpm:.1} bpm");
                }
            }
        }
        let compas = (sr * 60.0 / self.bpm.get().max(1.0) as f64 * 4.0 * self.metrica.get().0 as f64 / self.metrica.get().1.max(1) as f64).max(1.0) as u64;
        let con_lugar = eventos.iter().all(|e| e.1.is_some());
        let t0 = eventos[0].0;
        let base = (m.pos.load(Relaxed) / compas) * compas;
        let en: Vec<(u64, engine::MidiEvent)> = eventos.iter().map(|&(t, l, e)| (if con_lugar { l.unwrap_or(0) } else { base + (t.duration_since(t0).as_secs_f64() * sr) as u64 }, e)).collect();
        let inicio = (en.iter().map(|e| e.0).min().unwrap_or(0) / compas) * compas;
        let ultimo = en.iter().map(|e| e.0).max().unwrap_or(inicio) + 1;
        let fin = ultimo.div_ceil(compas).max(inicio / compas + 1) * compas;
        let notas = nucleo::grabacion::notas_de(&en, inicio, fin);
        let controles = nucleo::grabacion::controles_de(&en, inicio, fin);
        let n = notas.len();
        let es_midi = |p: &nucleo::pista::Pista| p.tipo == nucleo::pista::TipoPista::Instrumento;
        let k = match self.elegida.get().filter(|&k| self.pistas.borrow().get(k).is_some_and(es_midi)) {
            Some(k) => k,
            None => {
                self.agregar_pistas("midi", 1);
                self.pistas.borrow().len() - 1
            }
        };
        self.paso(false);
        let mut c = engine::Clip::new(engine::Source::Midi(Arc::new(notas)), inicio, fin - inicio);
        c.controles = (!controles.is_empty()).then(|| Arc::new(controles));
        let nombre = {
            let mut pistas = self.pistas.borrow_mut();
            let p = &mut pistas[k];
            p.clips.push(c);
            p.nombre.clone()
        };
        self.captura.borrow_mut().clear();
        self.cambio();
        self.reconstruir();
        format!("Capturadas {n} notas en «{nombre}»{aviso_tempo}")
    }

    /// ¿Se está grabando o esperando la cuenta previa para grabar?
    pub fn grabando(&self) -> bool {
        self.motor.as_ref().is_some_and(|m| m.recording.load(Relaxed) || m.grabar_tras_cuenta.load(Relaxed))
    }

    /// Empieza a grabar en las pistas armadas desde el cursor (con el loop, cada vuelta es una
    /// toma). Con punch, solo dentro del bucle (empieza 2 s antes para escuchar).
    pub fn empezar_grabacion(&self) -> String {
        let Some(m) = &self.motor else { return "Sin audio".into() };
        let cuenta = self.cuenta.get();
        if self.punch.get() {
            let (i, f) = (m.loop_start.load(Relaxed), m.loop_end.load(Relaxed));
            if i >= f {
                return "Punch: marca un bucle en la regla para grabar solo ahí".into();
            }
            m.punch_in.store(i, Relaxed);
            m.punch_out.store(f, Relaxed);
            m.punch.store(true, Relaxed);
        } else {
            m.punch.store(false, Relaxed);
        }
        let dir = self.dir.borrow().clone();
        let preroll = 2 * m.sample_rate as u64;
        let r = self.grabacion.borrow_mut().empezar(m, &self.pistas.borrow(), cuenta, dir.as_deref(), preroll);
        self.grabacion.borrow_mut().juntar_vueltas = nucleo::proyecto::Ajustes::cargar().midi_juntar_vueltas;
        match r {
            Ok(t) | Err(t) => t,
        }
    }

    /// Termina la toma (o cancela la cuenta previa) y coloca lo grabado; devuelve el aviso.
    pub fn terminar_grabacion(&self) -> String {
        let Some(m) = &self.motor else { return String::new() };
        if m.recording.load(Relaxed) {
            self.paso(false);
        }
        let dir = self.dir.borrow().clone();
        let nombres = self.midi_nombres.borrow().clone();
        let t = self.grabacion.borrow_mut().terminar(m, &mut self.pistas.borrow_mut(), dir.as_deref(), |p| p.teclado.as_ref().and_then(|t| nombres.iter().position(|n| n == t)).map(|k| k as u8));
        if t.is_empty() {
            return "Grabación cancelada".into();
        }
        self.cambio();
        self.reconstruir();
        t
    }

    /// Cada cuadro, mientras se graba: vacía las colas del motor hacia el disco. Con punch y sin
    /// bucle, termina sola 1 s después del rango.
    pub fn atender_grabacion(&self) {
        let Some(m) = &self.motor else { return };
        if m.recording.load(Relaxed) {
            // La onda en vivo la repinta el arreglo, solo en la punta (`Arreglo::actualizar`): marcar
            // la canción como cambiada en cada cuadro repintaba todas las vistas enteras.
            self.grabacion.borrow_mut().vaciar(m);
            let fin = m.punch_out.load(Relaxed) + m.sample_rate as u64;
            if m.punch.load(Relaxed) && !m.looping.load(Relaxed) && m.pos.load(Relaxed) > fin {
                let t = self.terminar_grabacion();
                self.avisar(t);
            }
        }
    }

    /// El rango elegido en frames, sus pistas y, si se marcó en el carril de una toma, cuál.
    fn rango_en_frames(&self) -> Option<(u64, u64, usize, usize, Option<usize>)> {
        let (a, b, k0, k1) = self.rango.get()?;
        let sr = self.sr() as f64;
        Some(((a * sr).round() as u64, (b * sr).round() as u64, k0, k1, self.rango_toma.get()))
    }

    /// Borra lo que hay dentro del rango elegido en sus pistas (las regiones que lo cruzan se cortan
    /// en los bordes), también en la toma que suena ahí. Devuelve si había rango.
    pub fn borrar_rango(&self) -> bool {
        let Some((a, b, k0, k1, toma)) = self.rango_en_frames() else { return false };
        self.paso(false);
        for p in self.pistas.borrow_mut().iter_mut().take(k1 + 1).skip(k0) {
            nucleo::tomas::borrar_tramo(p, a, b, toma);
        }
        self.rango.set(None);
        self.cambios.set(true);
        self.reconstruir();
        true
    }

    /// Corta las regiones (o la toma) en los dos bordes del rango elegido, sin borrar nada.
    pub fn cortar_en_rango(&self) -> bool {
        let Some((a, b, k0, k1, toma)) = self.rango_en_frames() else { return false };
        let min = self.sr() as u64 / 100;
        self.paso(false);
        let mut hubo = false;
        for p in self.pistas.borrow_mut().iter_mut().take(k1 + 1).skip(k0) {
            hubo |= nucleo::tomas::cortar(p, a, toma, min);
            hubo |= nucleo::tomas::cortar(p, b, toma, min);
        }
        self.rango.set(None);
        self.cambios.set(true);
        self.reconstruir();
        hubo
    }

    /// Hace sonar un acorde medio segundo en la pista elegida (al tocarlo en su fila).
    pub fn tocar_acorde(&self, nombre: &str) {
        let (Some(notas), Some(m)) = (nucleo::acordes::notas(nombre), self.motor.clone()) else { return };
        if let Ok(mut tx) = m.midi_tx.lock() {
            for &k in &notas {
                let _ = tx.push([0x90, k, 90]);
            }
        }
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(500));
            if let Ok(mut tx) = m.midi_tx.lock() {
                for &k in &notas {
                    let _ = tx.push([0x80, k, 0]);
                }
            }
        });
    }

    /// El video de una pista de video: (archivo dentro de la canción, dónde empieza en segundos).
    pub fn video_de(&self, k: usize) -> Option<(String, f64)> {
        let p = self.pistas.borrow();
        let p = p.get(k)?;
        (p.tipo == nucleo::pista::TipoPista::Video).then(|| p.original.as_ref().map(|o| (o.video.clone(), o.video_start))).flatten().filter(|(v, _)| !v.is_empty())
    }

    /// Prepara los datos y los fotogramas de un video (los fotogramas, en otro hilo si faltan).
    pub fn preparar_video(&self, rel: &str) {
        let Some(dir) = self.dir.borrow().clone() else { return };
        if self.videos.borrow().contains_key(rel) {
            return;
        }
        let ruta = dir.join(rel);
        let info = match nucleo::video::info(&ruta) {
            Ok(i) => i,
            Err(t) => {
                self.avisar(format!("Video «{rel}»: {t}"));
                return;
            }
        };
        let carpeta = nucleo::video::carpeta_cuadros(&dir, rel);
        let listo = nucleo::video::cuadros_listos(&carpeta);
        self.videos.borrow_mut().insert(rel.to_string(), (info, carpeta.clone(), listo));
        if listo {
            return;
        }
        self.avisar("Preparando los fotogramas del video…");
        let (tx, rx) = std::sync::mpsc::channel();
        let rel = rel.to_string();
        std::thread::spawn(move || {
            let _ = tx.send((rel, nucleo::video::extraer_cuadros(&ruta, &carpeta)));
        });
        self.videos_listos.borrow_mut().push(rx);
    }

    /// Los videos cuyos fotogramas terminaron de prepararse.
    pub fn recibir_videos(&self) {
        let mut listos = vec![];
        self.videos_listos.borrow_mut().retain(|rx| match rx.try_recv() {
            Ok(r) => {
                listos.push(r);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (rel, r) in listos {
            if let Some(v) = self.videos.borrow_mut().get_mut(&rel) {
                v.2 = r.is_ok();
            }
            self.avisar(match r {
                Ok(n) => format!("Video listo ({n} fotogramas de referencia)"),
                Err(t) => format!("No se pudieron sacar los fotogramas: {t}"),
            });
            self.tocar();
        }
    }

    /// Lee los medidores del motor (una vez por cuadro) y aplica la caída.
    pub fn medir(&self) {
        let Some(m) = &self.motor else { return };
        let pistas = self.pistas.borrow();
        let mut niveles = self.niveles.borrow_mut();
        niveles.resize(pistas.len(), 0.0);
        let corte = |v: f32| if v < 1e-4 { 0.0 } else { v };
        for (n, p) in niveles.iter_mut().zip(pistas.iter()) {
            *n = corte(p.params.meter.take().max(*n * 0.85));
        }
        self.nivel_master.set(corte(m.master.meter.take().max(self.nivel_master.get() * 0.85)));
    }

    pub fn nivel(&self, k: usize) -> f32 {
        self.niveles.borrow().get(k).copied().unwrap_or(0.0)
    }

    /// La cadena de efectos de la pista `k` (o, con `None`, la del Master).
    pub fn cadena(&self, k: Option<usize>) -> Vec<Arc<engine::Fx>> {
        match k {
            Some(k) => self.pistas.borrow().get(k).map(|p| p.fx.clone()).unwrap_or_default(),
            None => self.motor.as_ref().map(|m| (**m.master_fx.load()).clone()).unwrap_or_default(),
        }
    }

    /// Cambia la cadena (y rehace el grafo si es de una pista; la del Master la lee el motor).
    pub fn cambiar_cadena(&self, k: Option<usize>, f: impl FnOnce(&mut Vec<Arc<engine::Fx>>)) {
        match k {
            Some(k) => {
                if let Some(p) = self.pistas.borrow_mut().get_mut(k) {
                    f(&mut p.fx);
                }
                self.reconstruir();
            }
            None => {
                if let Some(m) = &self.motor {
                    let mut v = (**m.master_fx.load()).clone();
                    f(&mut v);
                    m.master_fx.store(Arc::new(v));
                }
                self.tocar();
            }
        }
        self.cambios.set(true);
    }

    /// Agrega el efecto `n` del catálogo a la cadena `k` (en `pos`, o al final). Los plugins de
    /// Windows se abren en otro hilo y se agregan cuando están listos.
    pub fn agregar_efecto(&self, k: Option<usize>, n: usize, pos: Option<usize>) {
        let Some(ef) = nucleo::efectos::Efecto::todos().into_iter().nth(n) else { return };
        let (sr, nombre) = (self.sr(), ef.nombre());
        if !ef.puenteado() {
            match ef.crear(sr) {
                Ok(f) => self.poner_efecto(k, pos, f, &nombre),
                Err(t) => self.avisar(format!("No se pudo abrir «{nombre}»: {t}")),
            }
            return;
        }
        self.avisar(format!("Abriendo «{nombre}»…"));
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send((k, pos, nombre, ef.crear(sr)));
        });
        self.plugins.borrow_mut().push(rx);
    }

    fn poner_efecto(&self, k: Option<usize>, pos: Option<usize>, f: engine::Fx, nombre: &str) {
        self.paso(false);
        let f = Arc::new(f);
        self.cambiar_cadena(k, |v| match pos {
            Some(p) if p < v.len() => v.insert(p, f),
            _ => v.push(f),
        });
        self.avisar(format!("«{nombre}» agregado"));
    }

    /// Deja la pista `k` como pista MIDI pura: sin instrumento ni muestras (sus regiones quedan).
    pub fn quitar_instrumento(&self, k: usize) {
        self.paso(false);
        if let Some(p) = self.pistas.borrow_mut().get_mut(k).filter(|p| p.tipo == nucleo::pista::TipoPista::Instrumento) {
            p.synth = None;
            p.sampler = None;
            p.plugin = None;
            p.libreria = None;
            if let Some(o) = p.original.as_mut() {
                o.instrument = "ninguno".into();
            }
        }
        self.cambio();
        self.reconstruir();
        self.avisar("La pista queda solo con MIDI (sin instrumento)");
    }

    /// Pone el instrumento en la pista `k`: un plugin o, con `None`, el sintetizador de QUANTUM.
    pub fn poner_instrumento(&self, k: usize, plugin: Option<Arc<engine::Fx>>, nombre: &str) {
        self.paso(false);
        if let Some(p) = self.pistas.borrow_mut().get_mut(k) {
            let clave = plugin.as_ref().map(|f| f.clave()).unwrap_or_default();
            if plugin.is_none() {
                p.synth.get_or_insert_with(|| Arc::new(engine::Synth::default()));
            } else {
                p.nombre = nombre.to_string();
            }
            p.plugin = plugin.clone();
            p.sampler = None;
            p.libreria = None;
            let o = p.original.get_or_insert_with(|| {
                let mut t = project::TrackState::default();
                t.kind = project::TrackKind::Midi;
                t
            });
            o.instrument = clave;
            o.plugin_estado.clear();
            o.plugin_params.clear();
        }
        self.elegida.set(Some(k));
        self.cambios.set(true);
        self.reconstruir();
        self.avisar(format!("«{nombre}» en la pista"));
        // Si el plugin tiene ventana propia, se abre.
        if let Some(f) = plugin
            && nucleo::plugins::tiene_ventana(&f)
        {
            let _ = self.ventanas.borrow_mut().abrir(&f);
        }
    }

    /// Usa el instrumento `n` (0: el sintetizador de QUANTUM; 1..: los plugins de instrumento) en
    /// la pista elegida si es de instrumento; si no, en una pista de instrumento nueva.
    pub fn usar_instrumento(&self, n: usize) {
        let es_inst = self.elegida.get().filter(|&k| self.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento));
        let k = match es_inst {
            Some(k) => k,
            None => {
                self.agregar_pistas("instrumento", 1);
                self.pistas.borrow().len() - 1
            }
        };
        if n == 0 {
            self.poner_instrumento(k, None, "Sintetizador QUANTUM");
            return;
        }
        let Some(ef) = nucleo::efectos::Efecto::todos().into_iter().filter(|ef| ef.es_instrumento()).nth(n - 1) else { return };
        let (sr, nombre) = (self.sr(), ef.nombre());
        if !ef.puenteado() {
            match ef.crear(sr) {
                Ok(f) => self.poner_instrumento(k, Some(Arc::new(f)), &nombre),
                Err(t) => self.avisar(format!("No se pudo abrir «{nombre}»: {t}")),
            }
            return;
        }
        self.avisar(format!("Abriendo «{nombre}»…"));
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send((Some(k), Some(usize::MAX), nombre, ef.crear(sr)));
        });
        self.plugins.borrow_mut().push(rx);
    }

    /// Cada cuadro: los plugins que terminaron de abrirse y los pedidos y ventanas de los VST3.
    pub fn atender_plugins(&self) {
        let mut listos = vec![];
        self.plugins.borrow_mut().retain(|rx| match rx.try_recv() {
            Ok(r) => {
                listos.push(r);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (k, pos, nombre, r) in listos {
            match r {
                // `pos` en el máximo: es el instrumento de la pista `k`.
                Ok(f) if pos == Some(usize::MAX) => {
                    if let Some(k) = k {
                        self.poner_instrumento(k, Some(Arc::new(f)), &nombre);
                    }
                }
                Ok(f) => self.poner_efecto(k, pos, f, &nombre),
                Err(t) => self.avisar(format!("No se pudo abrir «{nombre}»: {t}")),
            }
        }
        let mut en_uso: Vec<Arc<engine::Fx>> = self.pistas.borrow().iter().flat_map(|p| p.fx.iter().cloned().chain(p.plugin.clone())).collect();
        en_uso.extend(self.cadena(None));
        self.ventanas.borrow_mut().atender(en_uso.iter());
    }

    /// Copia los archivos a la carpeta de audio de la canción y los decodifica en otro hilo. Sobre
    /// una pista de audio van uno detrás del otro; si no, una pista nueva por archivo.
    pub fn importar(&self, archivos: Vec<PathBuf>, destino: Option<usize>, inicio: f64) -> Result<usize, String> {
        let Some(dir) = self.dir.borrow().clone() else { return Err("Abre o crea una canción antes de importar".into()) };
        let carpeta = dir.join(project::AUDIO_DIR);
        std::fs::create_dir_all(&carpeta).map_err(|e| format!("No se pudo crear {}: {e}", carpeta.display()))?;
        let mut copias = Vec::new();
        for a in archivos {
            let nombre = a.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "audio".into());
            let (base, ext) = match nombre.rsplit_once('.') {
                Some((b, e)) => (b.to_string(), format!(".{e}")),
                None => (nombre.clone(), String::new()),
            };
            let mut final_ = nombre.clone();
            let mut k = 2;
            while carpeta.join(&final_).exists() {
                final_ = format!("{base} {k}{ext}");
                k += 1;
            }
            std::fs::copy(&a, carpeta.join(&final_)).map_err(|e| format!("No se pudo copiar {}: {e}", a.display()))?;
            copias.push((base, format!("{}/{final_}", project::AUDIO_DIR), carpeta.join(&final_)));
        }
        let n = copias.len();
        let sr = self.sr();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rutas: Vec<PathBuf> = copias.iter().map(|c| c.2.clone()).collect();
            let deco = nucleo::importar::decodificar(&rutas, sr);
            let _ = tx.send((destino, inicio, copias.into_iter().zip(deco).map(|((nombre, rel, _), (_, r))| (nombre, rel, r)).collect()));
        });
        *self.importando.borrow_mut() = Some(rx);
        self.avisar(format!("Importando {n} archivo(s)…"));
        Ok(n)
    }

    /// Pone la librería `id` (instrumento SFZ instalado) en la pista `k`, o en la pista de
    /// instrumento elegida, o en una nueva. La carga va en otro hilo.
    pub fn usar_libreria(&self, k: Option<usize>, id: &str) {
        let Some(p) = nucleo::librerias::CATALOGO.iter().find(|p| p.id == id) else { return };
        let Some(sfz) = nucleo::librerias::sfz(id) else {
            self.avisar(format!("«{}» no está instalada", p.nombre));
            return;
        };
        let es_inst = |k: usize| self.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento);
        let k = match k.or(self.elegida.get()).filter(|&k| es_inst(k)) {
            Some(k) => k,
            None => {
                self.agregar_pistas("instrumento", 1);
                let k = self.pistas.borrow().len() - 1;
                if let Some(t) = self.pistas.borrow_mut().get_mut(k) {
                    t.nombre = p.nombre.to_string();
                }
                k
            }
        };
        let sr = self.sr();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(engine::Sampler::load(&sfz, sr).map_err(|e| e.to_string()));
        });
        self.cargando_lib.borrow_mut().push((k, id.to_string(), rx));
        self.avisar(format!("Cargando «{}»…", p.nombre));
    }

    /// Si la librería `id` se está descargando.
    pub fn descargando(&self, id: &str) -> bool {
        self.descargas.borrow().iter().any(|d| d.0.id == id)
    }

    /// Descarga la librería `id` (y al terminar la pone en la pista `usar`, si se pidió).
    pub fn descargar_libreria(&self, id: &str, usar: Option<usize>) {
        let Some(p) = nucleo::librerias::CATALOGO.iter().find(|p| p.id == id) else { return };
        if self.descargas.borrow().iter().any(|d| d.0.id == id) {
            return;
        }
        self.descargas.borrow_mut().push((p, nucleo::librerias::instalar(p), usar));
        self.avisar(format!("Descargando «{}» ({})…", p.nombre, nucleo::librerias::tamano(p.bytes)));
    }

    /// La pista de instrumento elegida escucha el MIDI en vivo (el teclado, la ventana del
    /// instrumento, los carriles del patrón) sin tener que encender «I» o «R»; la que estaba antes
    /// deja de escuchar si se había encendido sola.
    fn seguir_eleccion(&self) {
        let elegida = self.elegida.get().filter(|&k| self.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento));
        let antes = self.escucha_auto.get();
        if elegida == antes {
            return;
        }
        let pistas = self.pistas.borrow();
        if let Some(p) = antes.and_then(|k| pistas.get(k)) {
            p.params.monitor.store(false, Relaxed);
        }
        let mut auto = None;
        if let Some(p) = elegida.and_then(|k| pistas.get(k))
            && !p.params.monitor.load(Relaxed)
            && !p.params.arm.load(Relaxed)
        {
            p.params.monitor.store(true, Relaxed);
            auto = elegida;
        }
        drop(pistas);
        self.escucha_auto.set(auto);
        self.tocar();
    }

    /// Cambia el instrumento de la librería de la pista elegida (`programa`: su archivo) o mueve uno
    /// de sus controles. El sonido nuevo se arma en otro hilo: ver [`Estado::atender_recargas`].
    pub fn ajustar_libreria(&self, programa: Option<&str>, control: Option<(u16, f32)>) {
        let Some(k) = self.elegida.get() else { return };
        if self.pistas.borrow().get(k).is_none_or(|p| p.libreria.is_none() || p.plugin.is_some()) {
            return;
        }
        self.paso(programa.is_none());
        if let Some(p) = self.pistas.borrow_mut().get_mut(k) {
            if let Some(a) = programa {
                // Otro instrumento tiene otros controles.
                p.ajuste = nucleo::librerias::Ajuste { programa: a.to_string(), ..Default::default() };
            }
            if let Some((n, v)) = control {
                p.ajuste.controles.insert(n, v);
            }
            let mut v = self.por_recargar.borrow_mut();
            if !v.iter().any(|x| Arc::ptr_eq(x, &p.params)) {
                v.push(p.params.clone());
            }
        }
        self.cambio();
    }

    /// Cada cuadro: pone los samplers que se rearmaron y arma el siguiente que haga falta (de a
    /// uno: al girar una perilla solo importa la última posición).
    fn atender_recargas(&self) {
        let listo = match self.recarga.borrow().as_ref() {
            Some((_, _, rx)) => match rx.try_recv() {
                Ok(r) => Some(r),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(_) => Some(Err("se interrumpió la carga".to_string())),
            },
            None => None,
        };
        let hecha = self.recarga.borrow_mut().take();
        if let (Some((params, ajuste, _)), Some(r)) = (hecha, listo) {
            match r {
                Ok(s) => {
                    let mut puesto = false;
                    if let Some(p) = self.pistas.borrow_mut().iter_mut().find(|p| Arc::ptr_eq(&p.params, &params))
                        && p.libreria.is_some()
                        && p.ajuste == ajuste
                    {
                        if let Some(v) = &p.sampler {
                            s.gain.set(v.gain.get());
                        }
                        p.sampler = Some(Arc::new(s));
                        puesto = true;
                    }
                    if puesto {
                        self.reconstruir();
                        self.tocar();
                    }
                }
                Err(t) => self.avisar(format!("No se pudo cambiar el sonido de la librería: {t}")),
            }
        }
        let Some(params) = self.por_recargar.borrow_mut().pop() else { return };
        let pistas = self.pistas.borrow();
        let Some(p) = pistas.iter().find(|p| Arc::ptr_eq(&p.params, &params)) else { return };
        let Some(ruta) = p.libreria.as_deref().and_then(|id| p.ajuste.sfz(id)) else { return };
        let (ajuste, previo, sr) = (p.ajuste.clone(), p.sampler.clone(), self.sr());
        let (tx, rx) = std::sync::mpsc::channel();
        let controles = ajuste.controles.clone();
        std::thread::spawn(move || {
            let _ = tx.send(engine::Sampler::load_con(&ruta, sr, &controles, previo.as_deref()).map_err(|e| e.to_string()));
        });
        *self.recarga.borrow_mut() = Some((params.clone(), ajuste, rx));
    }

    /// Cada cuadro: las librerías que terminaron de cargarse o de descargarse.
    fn atender_librerias(&self) {
        self.atender_recargas();
        let listas: Vec<_> = {
            let mut v = self.cargando_lib.borrow_mut();
            let mut listas = vec![];
            v.retain(|(k, id, rx)| match rx.try_recv() {
                Ok(r) => {
                    listas.push((*k, id.clone(), r));
                    false
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => true,
                Err(_) => false,
            });
            listas
        };
        for (k, id, r) in listas {
            let nombre = nucleo::librerias::CATALOGO.iter().find(|p| p.id == id).map_or(id.clone(), |p| p.nombre.to_string());
            match r {
                Ok(s) => {
                    // Una librería de pocas teclas (una caja): se dice cuáles son, o parece que no suena.
                    let teclas = s.rango().filter(|(lo, hi)| hi - lo < 24).map_or(String::new(), |(lo, hi)| format!(": suena de {} a {}", crate::patron::nombre_nota(lo), crate::patron::nombre_nota(hi)));
                    self.paso(false);
                    if let Some(p) = self.pistas.borrow_mut().get_mut(k) {
                        p.sampler = Some(Arc::new(s));
                        p.plugin = None;
                        p.libreria = Some(id.clone());
                        p.ajuste = Default::default();
                        if let Some(o) = p.original.as_mut() {
                            o.instrument = format!("libreria:{id}");
                        }
                    }
                    self.cambio();
                    self.reconstruir();
                    self.avisar(format!("«{nombre}» en la pista{teclas}"));
                }
                Err(t) => self.avisar(format!("No se pudo cargar «{nombre}»: {t}")),
            }
        }
        let terminadas: Vec<_> = {
            let mut v = self.descargas.borrow_mut();
            let mut t = vec![];
            v.retain(|(p, d, usar)| match d.lock().ok().and_then(|d| d.terminada.clone()) {
                Some(r) => {
                    t.push((*p, r, *usar));
                    false
                }
                None => true,
            });
            t
        };
        for (p, r, usar) in terminadas {
            match r {
                Ok(()) => {
                    self.avisar(format!("«{}» instalada", p.nombre));
                    if let Some(k) = usar {
                        self.usar_libreria(Some(k), p.id);
                    }
                    self.tocar();
                }
                Err(t) => self.avisar(format!("No se pudo descargar «{}»: {t}", p.nombre)),
            }
        }
    }

    /// Duplica lo elegido (Ctrl+D, como en Ableton Live): las regiones marcadas (o la región elegida)
    /// se copian justo después del final del grupo, en sus mismas pistas, y la copia queda elegida
    /// para seguir duplicando. Devuelve cuántas copió.
    pub fn duplicar(&self) -> usize {
        let mut elegidas: Vec<(usize, usize)> = self.pistas.borrow().iter().enumerate().flat_map(|(k, p)| p.clips.iter().enumerate().filter(|(_, c)| c.selected).map(move |(j, _)| (k, j))).collect();
        if elegidas.is_empty() {
            elegidas.extend(self.region.get());
        }
        if elegidas.is_empty() {
            return 0;
        }
        let (inicio, fin) = {
            let pistas = self.pistas.borrow();
            let v: Vec<&engine::Clip> = elegidas.iter().filter_map(|&(k, j)| pistas.get(k)?.clips.get(j)).collect();
            (v.iter().map(|c| c.start).min().unwrap_or(0), v.iter().map(|c| c.end()).max().unwrap_or(0))
        };
        let corrimiento = fin.saturating_sub(inicio);
        if corrimiento == 0 {
            return 0;
        }
        self.paso(false);
        let mut ultima = None;
        {
            let mut pistas = self.pistas.borrow_mut();
            for p in pistas.iter_mut() {
                for c in p.clips.iter_mut() {
                    c.selected = false;
                }
            }
            for &(k, j) in &elegidas {
                if let Some(c) = pistas.get(k).and_then(|p| p.clips.get(j)).cloned() {
                    pistas[k].clips.push(engine::Clip { start: c.start + corrimiento, selected: true, ..c });
                    ultima = Some((k, pistas[k].clips.len() - 1));
                }
            }
        }
        if let Some(r) = ultima {
            self.region.set(Some(r));
        }
        self.cambio();
        self.reconstruir();
        elegidas.len()
    }

    /// Crea una región MIDI vacía de `compases` compases en la pista de instrumento `k`, desde el
    /// compás donde cae `en` (en frames; sin él, el cursor), y la deja elegida. Devuelve su índice.
    pub fn crear_region_midi(&self, k: usize, en: Option<u64>, compases: usize) -> Option<usize> {
        if self.pistas.borrow().get(k).is_none_or(|p| p.tipo != nucleo::pista::TipoPista::Instrumento) {
            return None;
        }
        let sr = self.sr() as f64;
        let (num, den) = self.metrica.get();
        let compas = 60.0 / self.bpm.get() as f64 * sr * 4.0 / den.max(1) as f64 * num.max(1) as f64;
        let pos = en.unwrap_or_else(|| self.motor.as_ref().map_or(0, |m| m.pos.load(Relaxed))) as f64;
        let inicio = ((pos / compas).floor() * compas).max(0.0) as u64;
        let largo = (compas * compases.max(1) as f64).ceil() as u64;
        self.paso(false);
        let j = {
            let mut pistas = self.pistas.borrow_mut();
            let p = pistas.get_mut(k)?;
            p.clips.push(engine::Clip::new(engine::Source::Midi(Arc::new(vec![])), inicio, largo));
            p.clips.len() - 1
        };
        self.elegida.set(Some(k));
        self.region.set(Some((k, j)));
        self.cambio();
        self.reconstruir();
        Some(j)
    }

    /// MIDI a audio: toca la región `j` de la pista `k` con su instrumento (con o sin sus efectos)
    /// fuera del tiempo real, en otro hilo. Cuando termina ([`Self::atender_importacion`]), el
    /// audio va a una pista nueva debajo y la región MIDI queda silenciada.
    pub fn midi_a_audio(&self, k: usize, j: usize, con_efectos: bool) {
        if self.a_audio.borrow().is_some() {
            self.avisar("Ya se está pasando una región a audio");
            return;
        }
        let Some(m) = self.motor.clone() else { return };
        let (c, params, nombre, siguiente) = {
            let pistas = self.pistas.borrow();
            let Some(p) = pistas.get(k) else { return };
            let Some(c) = p.clips.get(j).filter(|c| c.notes().is_some()).cloned() else {
                drop(pistas);
                self.avisar("Elige una región MIDI");
                return;
            };
            let siguiente = p.clips.iter().filter(|o| o.start >= c.end()).map(|o| o.start).min();
            (c, p.params.clone(), p.nombre.clone(), siguiente)
        };
        let (dir, sr) = (self.dir.borrow().clone(), self.sr());
        // Un poco de cola para que el sonido se apague (sin pisar la región siguiente).
        let fin = (c.end() + sr as u64 * 2).min(siguiente.unwrap_or(u64::MAX)).max(c.end());
        let inicio = c.start;
        let base = format!("{nombre} audio");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let crudo = if con_efectos { m.bounce_prefader(inicio, fin, &params) } else { m.bounce_prefx(inicio, fin, &params) };
            let mut audio: Vec<[f32; 2]> = crudo.chunks_exact(2).map(|f| [f[0], f[1]]).collect();
            let ultimo = audio.iter().rposition(|f| f[0].abs().max(f[1].abs()) > 1e-4).map_or(0, |i| i + 1);
            audio.truncate(ultimo.max((c.len as usize).min(audio.len())));
            let r = if audio.iter().any(|f| f[0] != 0.0 || f[1] != 0.0) {
                nucleo::edicion::region_de_audio(audio, inicio, &base, dir.as_deref(), sr)
            } else {
                Err("el instrumento no sonó (¿la pista no tiene instrumento?)".into())
            };
            let _ = tx.send(r);
        });
        *self.a_audio.borrow_mut() = Some((k, j, rx));
        self.avisar(format!("Pasando «{nombre}» a audio…"));
    }

    fn atender_a_audio(&self) {
        let r = match self.a_audio.borrow().as_ref().map(|(_, _, rx)| rx.try_recv()) {
            Some(Ok(r)) => r,
            Some(Err(std::sync::mpsc::TryRecvError::Empty)) | None => return,
            Some(Err(_)) => Err("se cortó".into()),
        };
        let Some((k, j, _)) = self.a_audio.borrow_mut().take() else { return };
        match r {
            Ok(clip) => {
                self.paso(false);
                {
                    let mut pistas = self.pistas.borrow_mut();
                    let (color, alto, nom) = pistas.get(k).map_or((0x6DB4F2, nucleo::pista::ALTO_PISTA, String::new()), |p| (p.color, p.alto, p.nombre.clone()));
                    let mut p = nucleo::pista::Pista::nueva(format!("{nom} · audio"), color, nucleo::pista::TipoPista::Audio, vec![clip]);
                    p.alto = alto;
                    p.entrada = nucleo::pista::EntradaAudio::Ninguna;
                    if let Some(r) = pistas.get_mut(k).and_then(|t| t.clips.get_mut(j)) {
                        r.gain = 0.0;
                    }
                    let donde = (k + 1).min(pistas.len());
                    nucleo::pista::insertar(&mut pistas, donde, p);
                }
                self.cambio();
                self.reconstruir();
                self.avisar("MIDI pasado a audio en una pista nueva; la región MIDI quedó silenciada (Ctrl+Z para deshacer)");
            }
            Err(t) => self.avisar(format!("No se pudo pasar a audio: {t}")),
        }
    }

    /// Cada cuadro: lo importado que ya se decodificó y la escucha previa lista.
    pub fn atender_importacion(&self) {
        self.seguir_eleccion();
        self.revisar_midi();
        self.revisar_notas();
        self.atender_a_audio();
        self.atender_librerias();
        if let Some(audio) = self.escucha.borrow().as_ref().and_then(|rx| rx.try_recv().ok())
            && let Some(m) = &self.motor
        {
            m.preview.store(Some(Arc::new(audio)));
            m.preview_pos.store(0, Relaxed);
            m.preview_loop.store(false, Relaxed);
        }
        let Some((destino, inicio, lista)) = self.importando.borrow().as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        *self.importando.borrow_mut() = None;
        self.paso(false);
        let sr = self.sr() as f64;
        let (mut hechas, mut errores) = (0, Vec::new());
        let mut cursor = (inicio * sr) as u64;
        for (nombre, rel, r) in lista {
            match r {
                Ok(frames) if !frames.is_empty() => {
                    let largo = frames.len() as u64;
                    let mut clip = engine::Clip::audio(engine::AudioBuf::new(rel, frames), 0);
                    clip.start = cursor;
                    let es_audio = destino.filter(|&k| self.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Audio && !p.bus));
                    if let Some(k) = es_audio {
                        self.pistas.borrow_mut()[k].clips.push(clip);
                        cursor += largo;
                    } else {
                        let n = self.pistas.borrow().len();
                        let mut p = nucleo::pista::Pista::nueva(nombre, nucleo::pista::COLORES[n % nucleo::pista::COLORES.len()], nucleo::pista::TipoPista::Audio, vec![clip]);
                        p.alto = self.pistas.borrow().first().map_or(nucleo::pista::ALTO_PISTA, |q| q.alto);
                        self.pistas.borrow_mut().push(p);
                        self.elegida.set(Some(n));
                    }
                    hechas += 1;
                }
                Ok(_) => errores.push(format!("{nombre}: está vacío")),
                Err(err) => errores.push(format!("{nombre}: {err}")),
            }
        }
        self.cambios.set(true);
        self.reconstruir();
        self.avisar(if errores.is_empty() { format!("{hechas} archivo(s) importado(s) · Ctrl+S para guardar") } else { format!("{hechas} importado(s) · {}", errores.join(" · ")) });
    }

    /// ¿Es un video (por su extensión)?
    pub fn es_video(ruta: &std::path::Path) -> bool {
        ruta.extension().and_then(|e| e.to_str()).is_some_and(|e| ["mp4", "mov", "mkv", "avi", "webm", "m4v", "mpg", "mpeg", "wmv", "flv", "3gp", "ogv", "mts", "ts"].contains(&e.to_lowercase().as_str()))
    }

    /// Importa un video: va a la única pista de video, arriba de todo (si ya hay una, cambia su
    /// video), desde el cursor; su audio va en una pista aparte. Los fotogramas se preparan en otro
    /// hilo.
    pub fn importar_video(&self, ruta: PathBuf) -> String {
        let Some(dir) = self.dir.borrow().clone() else { return "Abre o crea una canción antes de importar un video".into() };
        let carpeta = dir.join(project::VIDEO_DIR);
        let _ = std::fs::create_dir_all(&carpeta);
        let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "video.mp4".into());
        let destino = carpeta.join(&nombre);
        if destino != ruta
            && let Err(e) = std::fs::copy(&ruta, &destino)
        {
            return format!("No se pudo copiar el video: {e}");
        }
        let rel = format!("{}/{nombre}", project::VIDEO_DIR);
        let inicio = self.motor.as_ref().map_or(0.0, |m| m.pos.load(Relaxed) as f64 / m.sample_rate as f64);
        self.paso(false);
        let base = std::path::Path::new(&nombre).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let ya = self.pistas.borrow().iter().position(|p| p.tipo == nucleo::pista::TipoPista::Video);
        {
            let mut ps = self.pistas.borrow_mut();
            let mut ts = project::TrackState::default();
            ts.kind = project::TrackKind::Video;
            ts.video = rel.clone();
            ts.video_start = inicio;
            match ya {
                Some(k) => {
                    ps[k].nombre = format!("Video · {base}");
                    ps[k].original = Some(ts);
                }
                None => {
                    let n = ps.len();
                    let mut p = nucleo::pista::Pista::nueva(format!("Video · {base}"), nucleo::pista::COLORES[n % nucleo::pista::COLORES.len()], nucleo::pista::TipoPista::Video, vec![]);
                    p.alto = 80.0;
                    p.icono = "fx".into();
                    p.original = Some(ts);
                    ps.push(p);
                    // Arriba de todo.
                    let ultima = ps.len() - 1;
                    nucleo::pista::mover_pistas(&mut ps, &[ultima], 0);
                }
            }
        }
        self.cambios.set(true);
        self.reconstruir();
        self.preparar_video(&rel);
        let _ = self.importar(vec![destino], None, inicio);
        format!("Video «{nombre}» importado arriba (su audio va en una pista aparte)")
    }

    /// Importa archivos de cualquier tipo: los videos a su pista y el audio como siempre.
    pub fn importar_archivos(&self, rutas: Vec<PathBuf>, destino: Option<usize>, inicio: f64) -> String {
        let (videos, audios): (Vec<PathBuf>, Vec<PathBuf>) = rutas.into_iter().partition(|r| Self::es_video(r));
        let mut avisos = vec![];
        for v in videos {
            avisos.push(self.importar_video(v));
        }
        if !audios.is_empty() {
            match self.importar(audios, destino, inicio) {
                Ok(n) => avisos.push(format!("Importando {n} archivo(s)…")),
                Err(t) => avisos.push(t),
            }
        }
        avisos.join(" · ")
    }

    /// El fotograma del video de la canción en el segundo `s` (ruta del archivo), si hay video.
    pub fn cuadro_video(&self, s: f64) -> Option<PathBuf> {
        let pistas = self.pistas.borrow();
        let k = pistas.iter().position(|p| p.tipo == nucleo::pista::TipoPista::Video)?;
        drop(pistas);
        let (rel, inicio) = self.video_de(k)?;
        let v = self.videos.borrow();
        let (info, carpeta, listo) = v.get(&rel)?;
        let t = s - inicio;
        (*listo && t >= 0.0 && t <= info.duracion).then(|| nucleo::video::cuadro(carpeta, nucleo::video::indice(t)))
    }

    /// Escucha un archivo de la biblioteca (se decodifica en otro hilo); `None` la calla.
    pub fn escuchar(&self, ruta: Option<PathBuf>) {
        if let Some(m) = &self.motor {
            m.preview.store(None);
        }
        let Some(ruta) = ruta else {
            *self.escucha.borrow_mut() = None;
            return;
        };
        let sr = self.sr();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Some((_, Ok(a))) = nucleo::importar::decodificar(&[ruta], sr).into_iter().next() {
                let _ = tx.send(a);
            }
        });
        *self.escucha.borrow_mut() = Some(rx);
    }

    /// Hace sonar (o calla) una nota en la pista elegida, como un teclado MIDI.
    pub fn nota(&self, tecla: u8, velocidad: u8) {
        let Some(m) = &self.motor else { return };
        if let Ok(mut tx) = m.midi_tx.lock() {
            let _ = tx.push(if velocidad > 0 { [0x90, tecla, velocidad] } else { [0x80, tecla, 0] });
        }
    }

    /// Pone el color `c` a la pista `k` y, si es una de las marcadas, a todas las marcadas. Si
    /// todas las de un grupo quedan del mismo color, el grupo toma ese color.
    pub fn poner_color(&self, k: usize, c: u32) {
        let marcadas = self.marcadas();
        let cuales = if marcadas.contains(&k) { marcadas } else { vec![k] };
        let mut pistas = self.pistas.borrow_mut();
        for &i in &cuales {
            if let Some(p) = pistas.get_mut(i) {
                p.color = c;
            }
        }
        let mut grupos = self.grupos.borrow_mut();
        for (g, grupo) in grupos.iter_mut().enumerate() {
            let mut de = pistas.iter().filter(|p| p.grupo == Some(g));
            if let Some(primera) = de.next()
                && de.all(|p| p.color == primera.color)
            {
                grupo.color = primera.color;
            }
        }
    }

    /// Las pistas elegidas: las marcadas (Ctrl/Mayús+clic) o, si no hay, la elegida.
    pub fn marcadas(&self) -> Vec<usize> {
        let v: Vec<usize> = self.pistas.borrow().iter().enumerate().filter(|(_, p)| p.marcada).map(|(i, _)| i).collect();
        if v.is_empty() { self.elegida.get().into_iter().collect() } else { v }
    }

    /// Copia el rango elegido o, si no hay, las regiones elegidas (con `cortar`, también lo saca).
    pub fn copiar(&self, cortar: bool) -> usize {
        if let Some((a, b, k0, k1, toma)) = self.rango_en_frames() {
            let mut v = vec![];
            for (k, p) in self.pistas.borrow().iter().enumerate().take(k1 + 1).skip(k0) {
                let clips = toma.map_or(Some(&p.clips), |t| p.tomas.get(t));
                v.extend(clips.into_iter().flatten().filter_map(|c| nucleo::tomas::recorte(c, a, b)).map(|c| (k - k0, c)));
            }
            let n = v.len();
            if n > 0 {
                *self.portapapeles.borrow_mut() = v;
                if cortar {
                    self.borrar_rango();
                }
            }
            return n;
        }
        let pistas = self.pistas.borrow();
        let primera = pistas.iter().position(|p| p.clips.iter().any(|c| c.selected));
        let Some(primera) = primera else { return 0 };
        let mut v = vec![];
        for (k, p) in pistas.iter().enumerate().skip(primera) {
            for c in p.clips.iter().filter(|c| c.selected) {
                v.push((k - primera, engine::Clip { selected: false, ..c.clone() }));
            }
        }
        drop(pistas);
        let n = v.len();
        *self.portapapeles.borrow_mut() = v;
        if cortar && n > 0 {
            self.paso(false);
            self.borrar_elegidas();
            self.cambios.set(true);
            self.reconstruir();
        }
        n
    }

    /// Pega lo copiado en el cursor, desde la pista elegida hacia abajo (solo en pistas del mismo tipo).
    pub fn pegar(&self) -> usize {
        let copia = self.portapapeles.borrow().clone();
        let (Some(base), Some(m)) = (self.elegida.get(), &self.motor) else { return 0 };
        if copia.is_empty() {
            return 0;
        }
        let pos = m.pos.load(Relaxed);
        let inicio = copia.iter().map(|(_, c)| c.start).min().unwrap_or(0);
        self.paso(false);
        let mut pistas = self.pistas.borrow_mut();
        for p in pistas.iter_mut() {
            for c in p.clips.iter_mut() {
                c.selected = false;
            }
        }
        let mut n = 0;
        for (dk, c) in copia {
            let Some(p) = pistas.get_mut(base + dk) else { continue };
            let es_audio = matches!(c.src, engine::Source::Audio(_));
            if es_audio != (p.tipo != nucleo::pista::TipoPista::Instrumento) {
                continue;
            }
            p.clips.push(engine::Clip { start: pos + (c.start - inicio), selected: true, ..c });
            n += 1;
        }
        drop(pistas);
        self.cambios.set(true);
        self.reconstruir();
        n
    }

    /// Agrupa las pistas elegidas (mute, solo, armar y volumen van juntos).
    pub fn agrupar(&self) -> String {
        let v = self.marcadas();
        if v.len() < 2 {
            return "Elige dos o más pistas (Ctrl+clic en sus nombres) para agruparlas".into();
        }
        self.paso(false);
        nucleo::pista::agrupar(&mut self.pistas.borrow_mut(), &mut self.grupos.borrow_mut(), &v);
        self.cambio();
        format!("{} pistas agrupadas", v.len())
    }

    pub fn desagrupar(&self, pistas: &[usize]) {
        self.paso(false);
        nucleo::pista::desagrupar(&mut self.pistas.borrow_mut(), &mut self.grupos.borrow_mut(), pistas);
        self.cambio();
    }

    /// Pone las pistas elegidas (de la primera a la última) en una carpeta nueva.
    pub fn crear_carpeta(&self) -> String {
        let v = self.marcadas();
        let (Some(&a), Some(&b)) = (v.iter().min(), v.iter().max()) else { return "Elige las pistas para la carpeta".into() };
        self.paso(false);
        nucleo::pista::crear_carpeta(&mut self.pistas.borrow_mut(), &mut self.carpetas.borrow_mut(), a, b);
        self.cambios.set(true);
        self.reconstruir();
        "Carpeta creada".into()
    }

    /// Algo cambió y se ve: las vistas se vuelven a dibujar.
    pub fn tocar(&self) {
        self.version.set(self.version.get() + 1);
    }

    /// Un cambio de la canción (queda para guardar y se ve).
    pub fn cambio(&self) {
        self.cambios.set(true);
        self.tocar();
    }

    fn foto(&self) -> Foto {
        Foto {
            bpm: self.bpm.get(),
            metrica: self.metrica.get(),
            pistas: self.pistas.borrow().clone(),
            elegida: self.elegida.get(),
            acordes: self.acordes.borrow().clone(),
            grupos: self.grupos.borrow().clone(),
            marcadores: self.marcadores.borrow().clone(),
            marcas_color: self.marcas_color.borrow().clone(),
            carpetas: self.carpetas.borrow().clone(),
            vcas: self.vcas.borrow().clone(),
        }
    }

    /// Guarda el estado para poder deshacer lo que viene. Con `juntar`, los cambios seguidos (en
    /// menos de 1 s, como girar la rueda) cuentan como uno.
    pub fn paso(&self, juntar: bool) {
        let ahora = std::time::Instant::now();
        let junto = juntar && self.ultimo_paso.get().is_some_and(|t| ahora.duration_since(t).as_secs_f32() < 1.0);
        self.ultimo_paso.set(juntar.then_some(ahora));
        if !junto {
            let f = self.foto();
            let mut atras = self.atras.borrow_mut();
            atras.push(f);
            let sobra = atras.len().saturating_sub(100);
            atras.drain(..sobra);
            self.adelante.borrow_mut().clear();
        }
    }

    fn poner_foto(&self, f: Foto) {
        self.poner_tempo(f.bpm);
        self.poner_metrica(f.metrica.0, f.metrica.1);
        *self.pistas.borrow_mut() = f.pistas;
        *self.acordes.borrow_mut() = f.acordes;
        *self.grupos.borrow_mut() = f.grupos;
        *self.marcadores.borrow_mut() = f.marcadores;
        *self.marcas_color.borrow_mut() = f.marcas_color;
        *self.carpetas.borrow_mut() = f.carpetas;
        *self.vcas.borrow_mut() = f.vcas;
        self.elegida.set(f.elegida);
        self.reconstruir();
        self.cambios.set(true);
        self.ultimo_paso.set(None);
    }

    pub fn deshacer(&self) -> bool {
        let Some(f) = self.atras.borrow_mut().pop() else { return false };
        self.adelante.borrow_mut().push(self.foto());
        self.poner_foto(f);
        true
    }

    pub fn rehacer(&self) -> bool {
        let Some(f) = self.adelante.borrow_mut().pop() else { return false };
        self.atras.borrow_mut().push(self.foto());
        self.poner_foto(f);
        true
    }

    pub fn avisar(&self, texto: impl Into<String>) {
        *self.aviso.borrow_mut() = Some(texto.into());
    }

    /// Procesa la región (k, j) en otro hilo; al terminar, [`Estado::recibir_procesos`] la pone.
    pub fn procesar(&self, k: usize, j: usize, p: nucleo::edicion::Proceso, nombre: &str) {
        self.procesar_con(k, j, nombre, move |c, n, dir, sr| nucleo::edicion::procesar(c, p, n, dir, sr));
    }

    /// Igual, con cualquier proceso: recibe la región, el nombre, la carpeta y la frecuencia.
    pub fn procesar_con(&self, k: usize, j: usize, nombre: &str, f: impl FnOnce(&engine::Clip, &str, Option<&std::path::Path>, u32) -> Result<engine::Clip, String> + Send + 'static) {
        let Some(c) = self.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return };
        let (dir, sr, nombre) = (self.dir.borrow().clone(), self.sr(), nombre.to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = f(&c, &nombre, dir.as_deref(), sr);
            let _ = tx.send((k, j, r));
        });
        self.procesos.borrow_mut().push(rx);
        self.avisar("Procesando la región…");
    }

    /// Pone las regiones que terminaron de procesarse.
    pub fn recibir_procesos(&self) {
        let mut listos = vec![];
        self.procesos.borrow_mut().retain(|rx| match rx.try_recv() {
            Ok(r) => {
                listos.push(r);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        if listos.is_empty() {
            return;
        }
        self.paso(false);
        for (k, j, r) in listos {
            match r {
                Ok(nuevo) => {
                    if let Some(c) = self.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
                        *c = nuevo;
                    }
                    self.avisar("Región procesada");
                }
                Err(e) => self.avisar(format!("No se pudo procesar: {e}")),
            }
        }
        self.reconstruir();
        self.cambios.set(true);
    }

    /// Corta en dos la región de la pista `k` que pasa por `corte` (frames).
    pub fn cortar(&self, k: usize, corte: u64) -> bool {
        self.cortar_en(k, corte, None)
    }

    /// Lo mismo en la toma `toma` de la pista `k`.
    pub fn cortar_en(&self, k: usize, corte: u64, toma: Option<usize>) -> bool {
        let min = self.sr() as u64 / 100;
        self.pistas.borrow_mut().get_mut(k).is_some_and(|p| nucleo::tomas::cortar(p, corte, toma, min))
    }

    /// Borra las regiones elegidas (de todas las pistas), también en la toma que suena ahí.
    pub fn borrar_elegidas(&self) -> bool {
        let mut hubo = false;
        for p in self.pistas.borrow_mut().iter_mut() {
            while let Some(j) = p.clips.iter().position(|c| c.selected) {
                hubo |= nucleo::tomas::borrar_region(p, j);
            }
        }
        hubo
    }

    /// Agrega `n` pistas de `tipo` («audio», «instrumento» o «bus») al final y elige la última.
    pub fn agregar_pistas(&self, tipo: &str, n: usize) -> String {
        use nucleo::pista::{COLORES, Pista, TipoPista};
        let (clase, base) = match tipo {
            "instrumento" => (TipoPista::Instrumento, "Instrumento"),
            "midi" => (TipoPista::Instrumento, "MIDI"),
            "bus" => (TipoPista::Audio, "Bus"),
            _ => (TipoPista::Audio, "Audio"),
        };
        let (ya_midi, total) = {
            let p = self.pistas.borrow();
            (p.iter().filter(|t| t.tipo == TipoPista::Instrumento).count(), p.len())
        };
        let n = n.clamp(1, 128);
        let n = if clase == TipoPista::Instrumento { n.min(128usize.saturating_sub(ya_midi)) } else { n }.min(256usize.saturating_sub(total));
        if n == 0 {
            return "Se llegó al máximo de pistas (128 de instrumento, 256 en total)".into();
        }
        self.paso(false);
        let alto = self.pistas.borrow().first().map_or(nucleo::pista::ALTO_PISTA, |p| p.alto);
        let mut pistas = self.pistas.borrow_mut();
        for _ in 0..n {
            let i = pistas.len();
            let numero = pistas.iter().filter(|t| t.nombre.starts_with(base)).count() + 1;
            let mut p = Pista::nueva(format!("{base} {numero}"), COLORES[i % COLORES.len()], clase, vec![]);
            p.alto = alto;
            if tipo == "midi" {
                // Solo MIDI: sin instrumento ni muestras (se le puede poner uno después).
                p.synth = None;
            }
            if tipo == "bus" {
                p.bus = true;
                p.entrada = nucleo::pista::EntradaAudio::Ninguna;
            }
            pistas.push(p);
        }
        let ultima = pistas.len() - 1;
        drop(pistas);
        self.elegida.set(Some(ultima));
        self.cambios.set(true);
        self.reconstruir();
        if n == 1 { format!("Pista «{base}» agregada") } else { format!("{n} pistas de {} agregadas", base.to_lowercase()) }
    }

    /// Elimina la pista `k` (y lo que apuntaba a ella).
    pub fn eliminar_pista(&self, k: usize) -> Option<String> {
        if k >= self.pistas.borrow().len() {
            return None;
        }
        self.paso(false);
        let p = self.pistas.borrow_mut().remove(k);
        nucleo::cancion::quitar_referencias(&mut self.pistas.borrow_mut(), k);
        nucleo::pista::limpiar_grupos(&mut self.pistas.borrow_mut(), &mut self.grupos.borrow_mut());
        nucleo::pista::limpiar_carpetas(&mut self.pistas.borrow_mut(), &mut self.carpetas.borrow_mut());
        nucleo::pista::limpiar_vcas(&mut self.pistas.borrow_mut(), &mut self.vcas.borrow_mut());
        let n = self.pistas.borrow().len();
        self.elegida.set(if n == 0 { None } else { Some(k.min(n - 1)) });
        self.cambios.set(true);
        self.reconstruir();
        Some(format!("Pista «{}» eliminada (no se guarda hasta Ctrl+S)", p.nombre))
    }

    /// Mueve la pista `k` (o las marcadas, si es una de ellas) para que quede antes de `destino`.
    pub fn reordenar(&self, k: usize, destino: usize) -> bool {
        let mover: Vec<usize> = {
            let pistas = self.pistas.borrow();
            let marcadas: Vec<usize> = pistas.iter().enumerate().filter(|(_, p)| p.marcada).map(|(i, _)| i).collect();
            if marcadas.len() > 1 && marcadas.contains(&k) {
                marcadas
            } else {
                let g = nucleo::pista::del_grupo(&pistas, k);
                if g.len() > 1 { g } else { vec![k] }
            }
        };
        let (min, max) = (*mover.iter().min().unwrap_or(&k), *mover.iter().max().unwrap_or(&k));
        if mover.len() == max - min + 1 && (min..=max + 1).contains(&destino) {
            return false;
        }
        self.paso(false);
        let nuevo = nucleo::pista::mover_pistas(&mut self.pistas.borrow_mut(), &mover, destino);
        let cambiar = |i: usize| nuevo.get(i).copied().unwrap_or(i);
        self.elegida.set(self.elegida.get().map(cambiar));
        self.cambios.set(true);
        self.reconstruir();
        true
    }

    pub fn sr(&self) -> u32 {
        self.motor.as_ref().map_or(48_000, |m| m.sample_rate)
    }

    pub fn poner_tempo(&self, bpm: f32) {
        let bpm = bpm.clamp(20.0, 300.0);
        let bpm = (bpm * 100.0).round() / 100.0;
        self.bpm.set(bpm);
        if let Some(m) = &self.motor {
            m.tempo.store(Arc::new(vec![(0, bpm)]));
        }
    }

    pub fn poner_metrica(&self, n: u32, d: u32) {
        let (n, d) = (n.clamp(1, 32), if [1, 2, 4, 8, 16, 32].contains(&d) { d } else { 4 });
        self.metrica.set((n, d));
        if let Some(m) = &self.motor {
            m.beats.store(n, Relaxed);
            m.unit.store(d, Relaxed);
        }
    }

    /// Lee la canción de `dir` en otro hilo; [`Estado::recibir`] la pone en el motor al llegar.
    pub fn abrir(&self, dir: PathBuf) {
        let sr = self.sr();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = nucleo::cancion::abrir_rapido(&dir, sr).map_err(|e| format!("{e:#}"));
            let _ = tx.send((dir, r));
        });
        *self.cargando.borrow_mut() = Some(rx);
    }

    /// Si terminó de leerse una canción, la pone. Devuelve el resultado (para avisar en la interfaz).
    pub fn recibir(&self) -> Option<Result<PathBuf, String>> {
        let r = self.cargando.borrow().as_ref()?.try_recv().ok();
        let (dir, r) = r?;
        *self.cargando.borrow_mut() = None;
        Some(match r {
            Ok(mut c) => {
                let pendientes = std::mem::take(&mut c.pendientes);
                self.poner_cancion(&c);
                self.cargar_instrumentos(pendientes);
                self.marcas_color.replace(project::Project::load(&dir).map(|p| p.marker_colors).unwrap_or_default());
                nucleo::proyecto::agregar_reciente(&dir);
                *self.dir.borrow_mut() = Some(dir.clone());
                // Pruebas: QUANTUM_REPRODUCIR=1 empieza a sonar apenas se abre.
                if std::env::var_os("QUANTUM_REPRODUCIR").is_some()
                    && let Some(m) = &self.motor
                {
                    m.playing.store(true, Relaxed);
                }
                Ok(dir)
            }
            Err(e) => Err(e),
        })
    }

    /// Carga en otro hilo los instrumentos que faltan (la canción ya se ve y se puede editar);
    /// [`Estado::recibir_instrumentos`] los pone a medida que llegan.
    fn cargar_instrumentos(&self, pendientes: Vec<(Arc<engine::Params>, String, nucleo::cancion::Carga)>) {
        if pendientes.is_empty() {
            *self.instrumentos.borrow_mut() = None;
            return;
        }
        let n = pendientes.len();
        let sr = self.sr();
        let (tx, rx) = std::sync::mpsc::channel();
        // Las librerías, cada una en su hilo (y cada una reparte sus muestras en más hilos); los
        // plugins, de a uno en un hilo propio (sus anfitriones no siempre aceptan abrir dos a la
        // vez).
        let (plugins, librerias): (Vec<_>, Vec<_>) = pendientes.into_iter().partition(|x| matches!(x.2, nucleo::cancion::Carga::Plugin(..)));
        let tx2 = tx.clone();
        std::thread::spawn(move || {
            for (params, nombre, carga) in plugins {
                let c = nucleo::cancion::cargar(&nombre, carga, sr);
                let _ = tx2.send((params, c));
            }
        });
        for (params, nombre, carga) in librerias {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let c = nucleo::cancion::cargar(&nombre, carga, sr);
                let _ = tx.send((params, c));
            });
        }
        *self.instrumentos.borrow_mut() = Some((rx, n));
        self.avisar(format!("Cargando {n} instrumento(s)…"));
    }

    /// Pone en sus pistas los instrumentos que ya terminaron de cargarse.
    pub fn recibir_instrumentos(&self) {
        let mut llegados = vec![];
        let mut termino = false;
        if let Some((rx, faltan)) = self.instrumentos.borrow_mut().as_mut() {
            while let Ok(x) = rx.try_recv() {
                llegados.push(x);
                *faltan = faltan.saturating_sub(1);
            }
            termino = *faltan == 0;
        }
        if llegados.is_empty() {
            return;
        }
        let mut avisos = vec![];
        {
            let mut pistas = self.pistas.borrow_mut();
            for (params, c) in llegados {
                if let Some(p) = pistas.iter_mut().find(|p| Arc::ptr_eq(&p.params, &params))
                    && let Some(a) = nucleo::cancion::poner_cargado(p, c)
                {
                    avisos.push(a);
                }
            }
        }
        self.reconstruir();
        if termino {
            *self.instrumentos.borrow_mut() = None;
            self.avisar(if avisos.is_empty() { "Instrumentos listos".to_string() } else { avisos.join(" · ") });
        } else if !avisos.is_empty() {
            self.avisar(avisos.join(" · "));
        }
    }

    /// Pone la canción en el motor: pistas, master, tempo, métrica, bucle y metrónomo.
    fn poner_cancion(&self, c: &nucleo::cancion::Abierta) {
        if let Some(m) = &self.motor {
            m.playing.store(false, Relaxed);
            m.pos.store(0, Relaxed);
            m.master_fx.store(Arc::new(c.master_fx.clone()));
            let (a, b) = c.loop_secs;
            let sr = m.sample_rate as f64;
            if b > a {
                m.loop_start.store((a * sr) as u64, Relaxed);
                m.loop_end.store((b * sr) as u64, Relaxed);
            }
            m.looping.store(c.looping && b > a, Relaxed);
            m.metronome.store(c.metronomo, Relaxed);
        }
        *self.pistas.borrow_mut() = c.pistas.clone();
        *self.acordes.borrow_mut() = c.acordes.clone();
        *self.grupos.borrow_mut() = c.grupos.clone();
        *self.marcadores.borrow_mut() = c.marcadores.clone();
        *self.carpetas.borrow_mut() = c.carpetas.clone();
        *self.vcas.borrow_mut() = c.vcas.clone();
        self.modo_edicion.set(c.modo_edicion);
        self.escala.set(c.escala);
        engine::midi_fx::poner_escala_cancion(c.escala.map(|x| (x.raiz, x.tipo)));
        self.poner_tempo(c.bpm);
        self.poner_metrica(c.metrica.0, c.metrica.1);
        self.elegida.set((!c.pistas.is_empty()).then_some(0));
        self.reconstruir();
        self.cambios.set(false);
        self.tocar();
    }

    /// Las pistas al motor (después de abrir, agregar, borrar o reordenar).
    pub fn reconstruir(&self) {
        let Some(m) = &self.motor else { return };
        let ich = m.in_channels;
        nucleo::pista::rutear_carpetas(&mut self.pistas.borrow_mut(), &self.carpetas.borrow());
        let pistas = self.pistas.borrow();
        let vcas = self.vcas.borrow();
        for p in pistas.iter() {
            p.params.vca.set(nucleo::pista::factor_vca(p, &vcas));
            p.params.auto_read.store(!p.auto_apagada && p.tiene_auto(), Relaxed);
        }
        let mut nodos: Vec<engine::Node> = pistas.iter().map(|p| nucleo::pista::nodo(p, ich, None)).collect();
        // Salidas MIDI externas: se abren las que se usan y se cierran las que ya no.
        {
            let relojes = nucleo::proyecto::Ajustes::cargar().midi_reloj;
            let mut abiertas = self.salidas_midi.borrow_mut();
            abiertas.retain(|n, _| pistas.iter().any(|p| p.salida_midi == *n) || relojes.contains(n));
            for n in &relojes {
                if !abiertas.contains_key(n)
                    && let Some(s) = engine::abrir_salida_midi(n)
                {
                    abiertas.insert(n.clone(), s);
                }
            }
            m.relojes.store(Arc::new(relojes.iter().filter_map(|n| abiertas.get(n).map(|s| s.0.clone())).collect()));
            for (k, p) in pistas.iter().enumerate().filter(|(_, p)| !p.salida_midi.is_empty()) {
                if !abiertas.contains_key(&p.salida_midi)
                    && let Some(s) = engine::abrir_salida_midi(&p.salida_midi)
                {
                    abiertas.insert(p.salida_midi.clone(), s);
                }
                nodos[k].salida_midi = abiertas.get(&p.salida_midi).map(|s| s.0.clone());
            }
        }
        // MIDI a otra pista: el instrumento de destino toca también las regiones de la pista MIDI y
        // escucha el teclado cuando ella escucha.
        for (k, p) in pistas.iter().enumerate() {
            if let Some(d) = p.midi_a.filter(|&d| d != k && pistas.get(d).is_some_and(|q| q.tipo == nucleo::pista::TipoPista::Instrumento)) {
                let midi: Vec<engine::Clip> = p.clips.iter().filter(|c| c.notes().is_some()).cloned().collect();
                nodos[d].clips.extend(midi);
                nodos[d].escucha_de.push(p.params.clone());
            }
        }
        m.graph.store(Arc::new(nodos));
        drop(pistas);
        self.tocar();
    }

    pub fn guardar(&self) -> Result<String, String> {
        let Some(dir) = self.dir.borrow().clone() else { return Err("No hay una canción abierta".into()) };
        nucleo::pista::limpiar_grupos(&mut self.pistas.borrow_mut(), &mut self.grupos.borrow_mut());
        nucleo::pista::limpiar_carpetas(&mut self.pistas.borrow_mut(), &mut self.carpetas.borrow_mut());
        nucleo::pista::limpiar_vcas(&mut self.pistas.borrow_mut(), &mut self.vcas.borrow_mut());
        let (looping, loop_secs, metronomo) = self.motor.as_ref().map_or((false, (0.0, 0.0), false), |m| {
            let sr = m.sample_rate as f64;
            (m.looping.load(Relaxed), (m.loop_start.load(Relaxed) as f64 / sr, m.loop_end.load(Relaxed) as f64 / sr), m.metronome.load(Relaxed))
        });
        let a = nucleo::cancion::Ajustes { bpm: self.bpm.get(), metrica: self.metrica.get(), metronomo, looping, loop_secs, modo_edicion: self.modo_edicion.get() };
        nucleo::cancion::guardar(&dir, &a, &self.pistas.borrow(), self.sr()).map_err(|e| format!("No se pudo guardar: {e:#}"))?;
        if let Some(m) = &self.motor {
            nucleo::cancion::guardar_master(&dir, &m.master_fx.load()).map_err(|e| format!("No se pudo guardar el Master: {e:#}"))?;
        }
        nucleo::cancion::guardar_acordes(&dir, &self.acordes.borrow()).map_err(|e| format!("No se pudo guardar la pista de acordes: {e:#}"))?;
        nucleo::cancion::guardar_grupos(&dir, &self.grupos.borrow()).map_err(|e| format!("No se pudieron guardar los grupos: {e:#}"))?;
        nucleo::cancion::guardar_marcadores(&dir, &self.marcadores.borrow()).map_err(|e| format!("No se pudieron guardar los marcadores: {e:#}"))?;
        nucleo::cancion::guardar_carpetas(&dir, &self.carpetas.borrow()).map_err(|e| format!("No se pudieron guardar las carpetas: {e:#}"))?;
        {
            let marcas = self.marcadores.borrow();
            let colores: Vec<(f64, u32)> = self.marcas_color.borrow().iter().filter(|(t, _)| marcas.iter().any(|m| (m.0 - t).abs() < 1e-6)).copied().collect();
            let mut p = project::Project::load(&dir).map_err(|e| format!("No se pudieron guardar los colores de los marcadores: {e:#}"))?;
            p.marker_colors = colores;
            p.meta.saved_at = nucleo::proyecto::ahora();
            p.escala = self.escala.get().map(|e| (e.raiz, e.tipo));
            p.save(&dir).map_err(|e| format!("No se pudieron guardar los colores de los marcadores: {e:#}"))?;
        }
        self.cambios.set(false);
        Ok(format!("Guardada en {}", dir.display()))
    }

    /// Crea una canción vacía en la carpeta de proyectos y la abre.
    pub fn nueva(&self, titulo: &str, bpm: f32, metrica: (u32, u32), datos: &serde_json::Value) -> Result<PathBuf, String> {
        let titulo = if titulo.trim().is_empty() { "Canción nueva" } else { titulo.trim() };
        let raiz = nucleo::proyecto::Ajustes::cargar().carpeta_proyectos();
        let mut dir = raiz.join(titulo);
        let mut k = 2;
        while dir.exists() {
            dir = raiz.join(format!("{titulo} {k}"));
            k += 1;
        }
        let mut p = project::Project { bpm, signature: metrica, ..Default::default() };
        nucleo::proyecto::poner_datos(&mut p.meta, datos);
        p.meta.title = titulo.to_string();
        if p.meta.created_by.trim().is_empty() {
            p.meta.created_by = nucleo::proyecto::autor();
        }
        p.meta.created_at = nucleo::proyecto::ahora();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        p.save(&dir).map_err(|e| format!("{e:#}"))?;
        self.abrir(dir.clone());
        Ok(dir)
    }
}
