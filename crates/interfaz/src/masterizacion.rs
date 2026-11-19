//! Masterización: una ventana aparte donde se juntan las canciones terminadas (la mezcla de la
//! canción abierta o archivos de audio), se ordenan con sus pausas, se igualan en volumen y pasan por
//! una cadena de master común (EQ, compresor, limitador…), con medidores de loudness EBU R128, para
//! exportar el disco entero listo para publicar.
use crate::{CancionMaster, Estado, Ventana, importar};
use engine::{Fx, FxKind};
use slint::{ModelRc, SharedString, VecModel};
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
};

/// Una canción del master.
pub struct Cancion {
    pub nombre: String,
    pub audio: Arc<Vec<[f32; 2]>>,
    /// Ganancia de la canción antes de la cadena (dB) y pausa antes de ella (s).
    pub ganancia: f32,
    pub pausa: f32,
    /// Sonoridad integrada (LUFS) y pico (dBFS) del audio original.
    pub lufs: f32,
    pub pico: f32,
    /// Forma de onda para la línea de tiempo (1000 × 100).
    pub onda: String,
}

pub enum Aviso {
    Cancion(String, Result<Vec<[f32; 2]>, String>),
    Exportado(Result<String, String>),
}

/// Objetivos de entrega: nombre, sonoridad integrada (LUFS) y techo de true peak (dBTP).
pub const OBJETIVOS: [(&str, f32, f32); 5] = [("Spotify · YouTube", -14.0, -1.0), ("Apple Music", -16.0, -1.0), ("Amazon · Tidal", -14.0, -2.0), ("CD", -10.0, -0.3), ("Club · radio", -8.0, -0.3)];

const COLORES: [(u8, u8, u8); 6] = [(0x4F, 0x9D, 0xFF), (0x9B, 0x7B, 0xFF), (0x3F, 0xD2, 0xC7), (0xF0, 0xB8, 0x5A), (0xF0, 0x6B, 0xD6), (0x5F, 0xD0, 0x7A)];

/// Sonoridad integrada (LUFS) y pico (dBFS) de un audio.
pub fn medir(audio: &[[f32; 2]], sr: u32) -> (f32, f32) {
    let m = engine::loudness::Medidor::new(sr);
    for b in audio.chunks(4096) {
        m.medir(b);
    }
    let pico = audio.iter().fold(0f32, |x, s| x.max(s[0].abs()).max(s[1].abs()));
    (m.resumen().0, 20.0 * pico.max(1e-9).log10())
}

/// Forma de onda (picos por columna) en 1000 × 100, simétrica.
fn onda(audio: &[[f32; 2]]) -> String {
    if audio.is_empty() {
        return String::new();
    }
    const N: usize = 400;
    let paso = audio.len().div_ceil(N).max(1);
    let picos: Vec<f32> = audio.chunks(paso).map(|c| c.iter().fold(0f32, |x, s| x.max(s[0].abs()).max(s[1].abs())).min(1.0)).collect();
    let x = |k: usize| k as f32 * 1000.0 / picos.len().max(1) as f32;
    let mut t = String::with_capacity(picos.len() * 24);
    t.push_str("M 0 50 ");
    for (k, p) in picos.iter().enumerate() {
        t.push_str(&format!("L {:.1} {:.1} ", x(k), 50.0 - p * 48.0));
    }
    for (k, p) in picos.iter().enumerate().rev() {
        t.push_str(&format!("L {:.1} {:.1} ", x(k), 50.0 + p * 48.0));
    }
    t.push('Z');
    t
}

fn tiempo(s: f32) -> String {
    format!("{}:{:02}", (s / 60.0) as u32, (s % 60.0) as u32)
}

fn db(v: f32) -> f32 {
    10f32.powf(v / 20.0)
}

impl Estado {
    /// La cadena de master por defecto: QUANTUM EQ, QUANTUM Opto sutil y el limitador.
    pub fn master_preparar(&mut self) {
        if !self.master_cadena.is_empty() {
            return;
        }
        let sr = self.motor.sample_rate;
        let opto = Fx::new(FxKind::Opto, sr);
        if let Some(k) = crate::presets::nombres(&opto).iter().position(|n| n == "Master: color sutil") {
            crate::presets::aplicar(&opto, k);
        }
        let lim = Fx::new(FxKind::Limiter, sr);
        lim.params[0].set(OBJETIVOS[self.master_objetivo].2);
        self.master_cadena = vec![Arc::new(Fx::new(FxKind::EqPro, sr)), Arc::new(opto), Arc::new(lim)];
        self.motor.master_cadena.store(Arc::new(self.master_cadena.clone()));
    }

    pub fn master_agregar(&mut self, nombre: String, audio: Vec<[f32; 2]>) {
        let (lufs, pico) = medir(&audio, self.motor.sample_rate);
        let onda = onda(&audio);
        let pausa = if self.master.is_empty() { 0.0 } else { 2.0 };
        self.master.push(Cancion { nombre, audio: Arc::new(audio), ganancia: 0.0, pausa, lufs, pico, onda });
        self.master_elegida = self.master.len() - 1;
        self.master_secuencia();
    }

    /// Junta las canciones con sus pausas y ganancias y se la pasa al motor. Devuelve dónde empieza
    /// y termina cada una (frames).
    pub fn master_secuencia(&self) -> Vec<(usize, usize)> {
        let sr = self.motor.sample_rate as f32;
        let mut audio: Vec<[f32; 2]> = Vec::new();
        let mut lugares = Vec::new();
        for c in &self.master {
            audio.extend(std::iter::repeat_n([0.0; 2], (c.pausa.max(0.0) * sr) as usize));
            let (inicio, g) = (audio.len(), db(c.ganancia));
            audio.extend(c.audio.iter().map(|s| [s[0] * g, s[1] * g]));
            lugares.push((inicio, audio.len()));
        }
        // Un segundo de cola para que el limitador y las reverbs terminen.
        audio.extend(std::iter::repeat_n([0.0; 2], sr as usize));
        let pos = self.motor.master_pos.load(Relaxed).min(audio.len() as u64);
        self.motor.master_pos.store(pos, Relaxed);
        self.motor.master_audio.store(Some(Arc::new(audio)));
        lugares
    }

    fn master_largo(&self) -> usize {
        self.motor.master_audio.load().as_ref().map_or(0, |a| a.len())
    }

    /// Lista de canciones y línea de tiempo.
    pub fn vista_master(&self, w: &Ventana) {
        let sr = self.motor.sample_rate as f32;
        let lugares = self.master_secuencia();
        let total = self.master_largo().max(1) as f32;
        let canciones: Vec<CancionMaster> = self
            .master
            .iter()
            .zip(&lugares)
            .enumerate()
            .map(|(k, (c, &(a, b)))| {
                let (r, g, bl) = COLORES[k % COLORES.len()];
                CancionMaster {
                    numero: k as i32 + 1,
                    nombre: c.nombre.clone().into(),
                    duracion: tiempo(c.audio.len() as f32 / sr).into(),
                    lufs: if c.lufs > -100.0 { format!("{:.1} LUFS", c.lufs + c.ganancia) } else { "silencio".into() }.into(),
                    pico: format!("{:+.1} dB", c.pico + c.ganancia).into(),
                    ganancia: c.ganancia,
                    texto_ganancia: format!("{:+.1} dB", c.ganancia).into(),
                    pausa: c.pausa,
                    texto_pausa: format!("{:.1} s", c.pausa).into(),
                    elegida: k == self.master_elegida,
                    color: slint::Color::from_rgb_u8(r, g, bl),
                    inicio: a as f32 / total,
                    ancho: (b - a) as f32 / total,
                    onda: c.onda.clone().into(),
                }
            })
            .collect();
        w.set_master_canciones(ModelRc::new(VecModel::from(canciones)));
        w.set_master_total(tiempo(total / sr).into());
        w.set_master_objetivo(self.master_objetivo as i32);
        let (_, lufs, tp) = OBJETIVOS[self.master_objetivo];
        w.set_master_objetivo_lufs(lufs);
        w.set_master_objetivo_tp(tp);
    }

    /// Medidores, cursor e historial (en el temporizador, con la vista Master abierta).
    pub fn master_vivo(&mut self, w: &Ventana) {
        let m = &self.motor.master_medidor;
        let sonando = self.motor.master_sonando.load(Relaxed);
        if w.get_master_sonando() != sonando {
            w.set_master_sonando(sonando);
        }
        let sr = self.motor.sample_rate as f32;
        let pos = self.motor.master_pos.load(Relaxed) as f32;
        w.set_master_cursor(pos / self.master_largo().max(1) as f32);
        w.set_master_tiempo(tiempo(pos / sr).into());
        let (mom, corto) = (m.momentaneo.get(), m.corto.get());
        w.set_master_momentaneo(if sonando { mom } else { -120.0 });
        w.set_master_corto(corto);
        w.set_master_tp(m.true_peak.get());
        w.set_master_correlacion(m.correlacion.get());
        // Integrado y LRA: cada medio segundo (recorren el historial).
        self.master_cuenta = (self.master_cuenta + 1) % 15;
        if self.master_cuenta == 0 {
            let (i, lra) = m.resumen();
            w.set_master_integrado(i);
            w.set_master_lra(lra);
        }
        // Historial de la sonoridad de corto plazo (últimos 60 s, uno cada 1/30 s mientras suena).
        if sonando {
            self.master_historia.push(corto);
            let sobra = self.master_historia.len().saturating_sub(1800);
            self.master_historia.drain(..sobra);
        }
        if sonando || self.master_cuenta == 0 {
            let n = self.master_historia.len();
            let mut t = String::with_capacity(n.min(300) * 16);
            let paso = n.div_ceil(300).max(1);
            let puntos: Vec<f32> = self.master_historia.chunks(paso).map(|c| c.iter().copied().fold(-120.0, f32::max)).collect();
            if !puntos.is_empty() {
                // −36..0 LUFS de abajo arriba, en 300 × 100; los últimos 60 s a lo ancho.
                let x0 = 300.0 - puntos.len() as f32 * paso as f32 / 6.0;
                t.push_str(&format!("M {x0:.1} 100 "));
                for (k, v) in puntos.iter().enumerate() {
                    t.push_str(&format!("L {:.1} {:.1} ", x0 + k as f32 * paso as f32 / 6.0, ((-v / 36.0) * 100.0).clamp(0.0, 100.0)));
                }
                t.push_str("L 300 100 Z");
            }
            w.set_master_historia(t.into());
        }
    }

    /// Acciones de la vista Master.
    pub fn master_accion(&mut self, w: &Ventana, id: &str, k: i32, v: f32) {
        let k = usize::try_from(k).ok();
        let sr = self.motor.sample_rate;
        match id {
            "play" => {
                if self.master.is_empty() {
                    w.set_estado("Agrega una canción al master primero".into());
                    return;
                }
                if self.motor.master_sonando.load(Relaxed) {
                    self.motor.master_sonando.store(false, Relaxed);
                    return;
                }
                self.motor.playing.store(false, Relaxed);
                if self.motor.master_pos.load(Relaxed) as usize + 1 >= self.master_largo() {
                    self.motor.master_pos.store(0, Relaxed);
                }
                if self.motor.master_pos.load(Relaxed) == 0 {
                    self.motor.master_medidor.reiniciar.store(true, Relaxed);
                    self.master_historia.clear();
                }
                self.motor.master_sonando.store(true, Relaxed);
            }
            "parar" => {
                self.motor.master_sonando.store(false, Relaxed);
                self.motor.master_pos.store(0, Relaxed);
            }
            "ir" => {
                let f = (v.clamp(0.0, 1.0) * self.master_largo() as f32) as u64;
                self.motor.master_pos.store(f, Relaxed);
            }
            "elegir" => {
                if let Some(k) = k.filter(|&k| k < self.master.len()) {
                    self.master_elegida = k;
                    // Doble función: también lleva el cursor al inicio de la canción.
                    let lugares = self.master_secuencia();
                    self.motor.master_pos.store(lugares[k].0 as u64, Relaxed);
                }
            }
            "ganancia" | "pausa" => {
                if let Some(c) = k.and_then(|k| self.master.get_mut(k)) {
                    if id == "ganancia" {
                        c.ganancia = v.clamp(-24.0, 24.0);
                    } else {
                        c.pausa = v.clamp(0.0, 30.0);
                    }
                }
            }
            "subir" | "bajar" => {
                let Some(k) = k.filter(|&k| k < self.master.len()) else { return };
                let j = if id == "subir" { k.checked_sub(1) } else { Some(k + 1).filter(|&j| j < self.master.len()) };
                if let Some(j) = j {
                    self.master.swap(k, j);
                    self.master_elegida = j;
                }
            }
            "quitar" => {
                if let Some(k) = k.filter(|&k| k < self.master.len()) {
                    self.motor.master_sonando.store(false, Relaxed);
                    let c = self.master.remove(k);
                    self.master_elegida = self.master_elegida.min(self.master.len().saturating_sub(1));
                    w.set_estado(format!("«{}» quitada del master", c.nombre).into());
                }
            }
            "objetivo" => {
                if let Some(k) = k.filter(|&k| k < OBJETIVOS.len()) {
                    self.master_objetivo = k;
                    // El techo del limitador sigue al objetivo.
                    if let Some(l) = self.master_cadena.iter().rev().find(|f| f.kind == FxKind::Limiter) {
                        l.params[0].set(OBJETIVOS[k].2);
                    }
                    self.refrescar_dispositivos();
                }
            }
            "igualar" => {
                // Todas las canciones a la misma sonoridad antes de la cadena: el objetivo menos lo que
                // suele sumar la cadena (se afina mirando el integrado al escuchar).
                let objetivo = OBJETIVOS[self.master_objetivo].1;
                let mut n = 0;
                for c in self.master.iter_mut().filter(|c| c.lufs > -70.0) {
                    c.ganancia = (objetivo - c.lufs).clamp(-24.0, 24.0);
                    n += 1;
                }
                w.set_estado(format!("{n} canción(es) igualadas a {objetivo:.0} LUFS (antes de la cadena)").into());
            }
            "agregar-actual" => {
                let fin = self.pistas.iter().flat_map(|p| &p.clips).map(|c| c.end()).max().unwrap_or(0);
                if fin == 0 {
                    w.set_estado("La canción abierta está vacía".into());
                    return;
                }
                let (motor, enviar, nombre) = (self.motor.clone(), self.master_tx.clone(), self.titulo());
                self.motor.playing.store(false, Relaxed);
                self.motor.master_sonando.store(false, Relaxed);
                w.set_master_ocupado(format!("Mezclando «{nombre}»…").into());
                std::thread::spawn(move || {
                    let m = motor.bounce(0, fin + sr as u64, None);
                    let audio: Vec<[f32; 2]> = m.chunks_exact(2).map(|s| [s[0], s[1]]).collect();
                    let _ = enviar.send(Aviso::Cancion(nombre, Ok(audio)));
                });
                return;
            }
            "importar" => {
                let Some(rutas) = crate::dialogo::Dialogo::new("master-importar")
                    .set_title("Agregar canciones al master")
                    .set_directory(crate::biblioteca::carpeta_inicial())
                    .add_filter("Audio", &importar::extensiones_dialogo())
                    .pick_files()
                else {
                    return;
                };
                self.master_importar(rutas, w);
                return;
            }
            "exportar" => {
                self.master_exportar(w);
                return;
            }
            _ => return,
        }
        self.vista_master(w);
    }

    /// Decodifica archivos para el master (en otro hilo).
    pub fn master_importar(&mut self, rutas: Vec<PathBuf>, w: &Ventana) {
        if rutas.is_empty() {
            return;
        }
        let (enviar, sr) = (self.master_tx.clone(), self.motor.sample_rate);
        w.set_master_ocupado(format!("Leyendo {} archivo(s)…", rutas.len()).into());
        std::thread::spawn(move || {
            for (nombre, r) in importar::decodificar(&rutas, sr) {
                let _ = enviar.send(Aviso::Cancion(nombre, r));
            }
        });
    }

    /// Exporta cada canción masterizada (WAV 24 bits) y el disco entero en una carpeta.
    fn master_exportar(&mut self, w: &Ventana) {
        if self.master.is_empty() {
            w.set_estado("No hay canciones en el master".into());
            return;
        }
        let Some(dir) = crate::dialogo::Dialogo::new("master-exportar").set_title("Carpeta para el disco masterizado").set_directory(self.dir.clone().unwrap_or_else(|| self.ajustes.carpeta_proyectos())).pick_folder() else {
            return;
        };
        self.motor.master_sonando.store(false, Relaxed);
        self.motor.cancelar.store(false, Relaxed);
        let lugares = self.master_secuencia();
        let Some(audio) = self.motor.master_audio.load_full() else { return };
        let nombres: Vec<String> = self.master.iter().map(|c| c.nombre.clone()).collect();
        let (motor, enviar, sr) = (self.motor.clone(), self.master_tx.clone(), self.motor.sample_rate);
        w.set_master_ocupado("Masterizando y exportando…".into());
        std::thread::spawn(move || {
            // Se masteriza la secuencia entera (la cadena sigue de una canción a la otra, como al
            // escucharla) y se corta en las canciones.
            let hecho = motor.masterizar(&audio);
            let limpio = |n: &str| n.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect::<String>();
            let r = (|| -> anyhow::Result<String> {
                for (k, (&(a, b), n)) in lugares.iter().zip(&nombres).enumerate() {
                    let ruta = dir.join(format!("{:02} {}.wav", k + 1, limpio(n)));
                    let m: Vec<f32> = hecho[a..b.min(hecho.len())].iter().flat_map(|s| [s[0], s[1]]).collect();
                    project::export(&ruta, project::Format::Wav24, sr, &m)?;
                }
                let todo: Vec<f32> = hecho.iter().flat_map(|s| [s[0], s[1]]).collect();
                project::export(&dir.join("Disco completo.wav"), project::Format::Wav24, sr, &todo)?;
                let (lufs, pico) = medir(&hecho, sr);
                Ok(format!("{} canción(es) en «{}» · {lufs:.1} LUFS integrado · pico {pico:+.1} dBFS", nombres.len(), dir.display()))
            })()
            .map_err(|e| format!("No se pudo exportar: {e:#}"));
            let _ = enviar.send(Aviso::Exportado(r));
        });
    }

    /// Lo que llegó de los hilos (canciones leídas o mezcladas, exportación terminada).
    pub fn revisar_master(&mut self, w: &Ventana) {
        // Si arranca el transporte de la canción, el master se calla (no suenan los dos a la vez).
        if self.motor.playing.load(Relaxed) && self.motor.master_sonando.load(Relaxed) {
            self.motor.master_sonando.store(false, Relaxed);
        }
        let mut hubo = false;
        while let Ok(a) = self.master_rx.try_recv() {
            hubo = true;
            w.set_master_ocupado(SharedString::new());
            match a {
                Aviso::Cancion(nombre, Ok(audio)) if !audio.is_empty() => {
                    w.set_estado(format!("«{nombre}» agregada al master").into());
                    self.master_agregar(nombre, audio);
                }
                Aviso::Cancion(nombre, Ok(_)) => w.set_estado(format!("«{nombre}» está vacía").into()),
                Aviso::Cancion(nombre, Err(e)) => w.set_estado(format!("No se pudo leer «{nombre}»: {e}").into()),
                Aviso::Exportado(r) => w.set_estado(match r { Ok(t) | Err(t) => t }.into()),
            }
        }
        if hubo {
            self.vista_master(w);
        }
    }

    /// Cadena de master para el motor (después de agregar, quitar o mover efectos).
    pub fn master_cadena_al_motor(&self) {
        self.motor.master_cadena.store(Arc::new(self.master_cadena.clone()));
    }
}

/// Canal para los avisos de los hilos del master.
pub fn canal() -> (mpsc::Sender<Aviso>, mpsc::Receiver<Aviso>) {
    mpsc::channel()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn medir_un_seno() {
        // Seno de 1 kHz a −20 dBFS de pico en estéreo: unos −20 LUFS (−23 + 3 por los dos canales).
        let sr = 48_000;
        let a = 0.1f32;
        let audio: Vec<[f32; 2]> = (0..sr * 5).map(|i| [(i as f32 * std::f32::consts::TAU * 1000.0 / sr as f32).sin() * a; 2]).collect();
        let (lufs, pico) = medir(&audio, sr as u32);
        assert!((lufs + 20.0).abs() < 0.5, "{lufs} LUFS");
        assert!((pico + 20.0).abs() < 0.1, "{pico} dB");
        assert!(onda(&audio).starts_with("M 0 50"));
    }
}
