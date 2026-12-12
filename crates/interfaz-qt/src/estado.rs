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
    /// La pista elegida.
    pub elegida: Cell<Option<usize>>,
    /// Imán a la rejilla y paso de la rejilla (1 = compás, 4 = negra, 8 = corchea…).
    pub iman: Cell<bool>,
    pub rejilla: Cell<u32>,
    /// Herramienta del arreglo: 0 puntero, 1 cuchilla, 2 goma.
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
    midi_nombres: RefCell<Vec<String>>,
    /// Regiones copiadas: (cuántas pistas debajo de la primera, la región).
    portapapeles: RefCell<Vec<(usize, engine::Clip)>>,
    /// Punch (grabar solo dentro del bucle) y cuenta previa (compases; 0 = sin cuenta).
    pub punch: Cell<bool>,
    pub cuenta: Cell<u32>,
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
        }
    }

    /// Conecta todos los teclados y controladores MIDI al motor (los de antes se sueltan).
    pub fn conectar_midi(&self) {
        let Some(m) = &self.motor else { return };
        *self.midi.borrow_mut() = None;
        let (conexiones, nombres) = engine::conectar_midi_puertos(m.midi_ext_tx.clone());
        *self.midi.borrow_mut() = Some(Box::new(conexiones));
        *self.midi_nombres.borrow_mut() = nombres;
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
        match self.grabacion.borrow_mut().empezar(m, &self.pistas.borrow(), cuenta, dir.as_deref(), preroll) {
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
        self.cambios.set(true);
        self.reconstruir();
        t
    }

    /// Cada cuadro, mientras se graba: vacía las colas del motor hacia el disco. Con punch y sin
    /// bucle, termina sola 1 s después del rango.
    pub fn atender_grabacion(&self) {
        let Some(m) = &self.motor else { return };
        if m.recording.load(Relaxed) {
            self.grabacion.borrow_mut().vaciar(m);
            self.tocar();
            let fin = m.punch_out.load(Relaxed) + m.sample_rate as u64;
            if m.punch.load(Relaxed) && !m.looping.load(Relaxed) && m.pos.load(Relaxed) > fin {
                let t = self.terminar_grabacion();
                self.avisar(t);
            }
        }
    }

    /// Las pistas elegidas: las marcadas (Ctrl/Mayús+clic) o, si no hay, la elegida.
    pub fn marcadas(&self) -> Vec<usize> {
        let v: Vec<usize> = self.pistas.borrow().iter().enumerate().filter(|(_, p)| p.marcada).map(|(i, _)| i).collect();
        if v.is_empty() { self.elegida.get().into_iter().collect() } else { v }
    }

    /// Copia las regiones elegidas (con `cortar`, también las saca).
    pub fn copiar(&self, cortar: bool) -> usize {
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
        let Some(c) = self.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).cloned() else { return };
        let (dir, sr, nombre) = (self.dir.borrow().clone(), self.sr(), nombre.to_string());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = nucleo::edicion::procesar(&c, p, &nombre, dir.as_deref(), sr);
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
        let sr = self.sr() as u64;
        let min = sr / 100;
        let mut pistas = self.pistas.borrow_mut();
        let Some(p) = pistas.get_mut(k) else { return false };
        let Some(j) = p.clips.iter().position(|c| corte > c.start + min && corte + min < c.start + c.len) else { return false };
        let c = p.clips[j].clone();
        let d = corte - c.start;
        p.clips[j] = engine::Clip { len: d, fade_out: 0, ..c.clone() };
        p.clips.insert(j + 1, engine::Clip { start: corte, offset: c.offset + d, len: c.len - d, fade_in: 0, selected: false, ..c });
        true
    }

    /// Borra las regiones elegidas (de todas las pistas).
    pub fn borrar_elegidas(&self) -> bool {
        let mut hubo = false;
        for p in self.pistas.borrow_mut().iter_mut() {
            let antes = p.clips.len();
            p.clips.retain(|c| !c.selected);
            hubo |= p.clips.len() != antes;
        }
        hubo
    }

    /// Agrega `n` pistas de `tipo` («audio», «instrumento» o «bus») al final y elige la última.
    pub fn agregar_pistas(&self, tipo: &str, n: usize) -> String {
        use nucleo::pista::{COLORES, Pista, TipoPista};
        let (clase, base) = match tipo {
            "instrumento" => (TipoPista::Instrumento, "Instrumento"),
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
            let r = nucleo::cancion::abrir(&dir, sr).map_err(|e| format!("{e:#}"));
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
            Ok(c) => {
                self.poner_cancion(&c);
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
        m.graph.store(Arc::new(pistas.iter().map(|p| nucleo::pista::nodo(p, ich, None)).collect()));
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
            p.save(&dir).map_err(|e| format!("No se pudieron guardar los colores de los marcadores: {e:#}"))?;
        }
        self.cambios.set(false);
        Ok(format!("Guardada en {}", dir.display()))
    }

    /// Crea una canción vacía en la carpeta de proyectos y la abre.
    pub fn nueva(&self, titulo: &str, bpm: f32, metrica: (u32, u32)) -> Result<PathBuf, String> {
        let titulo = if titulo.trim().is_empty() { "Canción nueva" } else { titulo.trim() };
        let raiz = nucleo::proyecto::Ajustes::cargar().carpeta_proyectos();
        let mut dir = raiz.join(titulo);
        let mut k = 2;
        while dir.exists() {
            dir = raiz.join(format!("{titulo} {k}"));
            k += 1;
        }
        let mut p = project::Project { bpm, signature: metrica, ..Default::default() };
        p.meta.title = titulo.to_string();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        p.save(&dir).map_err(|e| format!("{e:#}"))?;
        self.abrir(dir.clone());
        Ok(dir)
    }
}
