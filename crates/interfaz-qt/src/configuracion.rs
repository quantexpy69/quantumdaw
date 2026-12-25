//! `Configuracion` para QML (Configuración → Audio y MIDI):
//! - **Audio**: salida y entrada (las placas del sistema, USB primero), frecuencia de muestreo,
//!   búfer y sistema de audio. Se guardan en los ajustes y se aplican reiniciando QUANTUM (con la
//!   canción abierta); también se ve lo que el motor usa de verdad (frecuencia, bloque, latencia,
//!   canales de entrada y carga).
//! - **MIDI**: los teclados y controladores conectados, con su actividad en vivo (se ilumina al
//!   tocar) y un interruptor para usarlos o no. Los que se enchufan con QUANTUM abierto se conectan
//!   solos (ver `Estado::revisar_midi`); «Buscar de nuevo» lo fuerza.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(QString, audio)]
        #[qproperty(QString, midi)]
        #[qproperty(QString, nota)]
        #[qproperty(QString, salidas)]
        type Configuracion = super::ConfiguracionRust;

        /// Vuelve a leer los dispositivos de audio y lo que usa el motor.
        #[qinvokable]
        #[cxx_name = "leerAudio"]
        fn leer_audio(self: Pin<&mut Self>);
        /// Vuelve a leer las entradas MIDI y su actividad (barato: se llama seguido).
        #[qinvokable]
        #[cxx_name = "leerMidi"]
        fn leer_midi(self: Pin<&mut Self>);
        /// Guarda la configuración de audio (se aplica al reiniciar).
        #[qinvokable]
        #[cxx_name = "ponerAudio"]
        fn poner_audio(self: Pin<&mut Self>, salida: &QString, entrada: &QString, frecuencia: i32, bufer: i32, sistema: &QString);
        /// Usa o deja de usar una entrada MIDI (por su nombre).
        #[qinvokable]
        #[cxx_name = "ponerMidi"]
        fn poner_midi(self: Pin<&mut Self>, nombre: &QString, usar: bool);
        /// La curva de fuerza de los teclados (0 normal, 1 más sensible, 2 muy sensible, 3 fija).
        #[qinvokable]
        fn curva(self: &Self) -> i32;
        #[qinvokable]
        #[cxx_name = "ponerCurva"]
        fn poner_curva(self: Pin<&mut Self>, curva: i32);
        /// MIDI con bucle: juntar las vueltas en una región (si no, una toma por vuelta).
        #[qinvokable]
        #[cxx_name = "juntarVueltas"]
        fn juntar_vueltas(self: &Self) -> bool;
        #[qinvokable]
        #[cxx_name = "ponerJuntarVueltas"]
        fn poner_juntar_vueltas(self: Pin<&mut Self>, si: bool);
        /// Manda (o no) el reloj MIDI a la salida `nombre`.
        #[qinvokable]
        #[cxx_name = "ponerReloj"]
        fn poner_reloj(self: Pin<&mut Self>, nombre: &QString, si: bool);
        /// Vuelve a buscar y conectar los teclados y controladores MIDI.
        #[qinvokable]
        #[cxx_name = "buscarMidi"]
        fn buscar_midi(self: Pin<&mut Self>);
        /// Vuelve a abrir QUANTUM con la canción abierta (para aplicar el audio). Guardar antes
        /// lo decide QML.
        #[qinvokable]
        fn reiniciar(self: Pin<&mut Self>);
    }
}

use crate::estado;
use core::pin::Pin;
use cxx_qt_lib::QString;
use serde_json::json;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Default)]
pub struct ConfiguracionRust {
    audio: QString,
    midi: QString,
    nota: QString,
    salidas: QString,
}

impl qobject::Configuracion {
    fn leer_audio(mut self: Pin<&mut Self>) {
        let a = nucleo::proyecto::Ajustes::cargar();
        let dispositivos = engine::audio_devices();
        let lista = |entrada: bool| -> Vec<_> { dispositivos.iter().filter(|d| d.input == entrada).map(|d| json!({ "id": d.id, "nombre": d.name, "tipo": d.kind })).collect() };
        let motor = estado::con(|e| {
            let Some(m) = &e.motor else {
                return json!({ "activo": false, "aviso": e.aviso_motor });
            };
            let sr = m.sample_rate.max(1) as f64;
            let bloque = m.bloque.load(Relaxed);
            json!({
                "activo": true,
                "sistema": m.sistema,
                "frecuencia": m.sample_rate,
                "bloque": bloque,
                "bloqueMs": bloque as f64 / sr * 1000.0,
                "latenciaMs": (m.latencia_salida.load(Relaxed) + m.latencia_entrada.load(Relaxed)) as f64 / sr * 1000.0,
                "entradas": m.in_channels,
                "carga": m.carga.get(),
                "aviso": e.aviso_motor,
            })
        });
        let t = json!({
            "salidas": lista(false),
            "entradas": lista(true),
            "salida": a.salida,
            "entrada": a.entrada,
            "frecuencia": a.frecuencia,
            "bufer": a.bufer,
            "sistema": a.sistema,
            "forzado": engine::bloque_forzado(),
            "pipewireNativo": engine::PIPEWIRE_NATIVO,
            "motor": motor,
        })
        .to_string();
        self.as_mut().set_audio(QString::from(&t));
    }

    fn leer_midi(mut self: Pin<&mut Self>) {
        let apagados = nucleo::proyecto::Ajustes::cargar().midi_apagados;
        let t = estado::con(|e| {
            let conectados = e.midi_nombres.borrow().clone();
            let vistos = e.midi_vistos.borrow().clone();
            let v: Vec<_> = vistos
                .iter()
                .map(|n| {
                    let k = conectados.iter().position(|c| c == n);
                    let hace = k.and_then(engine::actividad_midi);
                    json!({
                        "nombre": n,
                        "corto": estado::corto_puerto(n),
                        "usar": !apagados.contains(n),
                        "conectado": k.is_some(),
                        "activo": hace.is_some_and(|s| s < 0.25),
                        "alguna": hace.is_some(),
                    })
                })
                .collect();
            json!(v).to_string()
        });
        if self.midi().to_string() != t {
            self.as_mut().set_midi(QString::from(&t));
        }
        // La última nota tocada y el rango del instrumento de la pista elegida.
        let n = estado::con(|e| {
            let ultima = e.ultima_nota.get().map(|(k, v, c)| format!("Última nota: {} ({k}) · fuerza {v} · canal {c}", crate::patron::nombre_nota(k)));
            let rango = e.elegida.get().and_then(|k| {
                let pistas = e.pistas.borrow();
                let p = pistas.get(k).filter(|p| p.tipo == nucleo::pista::TipoPista::Instrumento)?;
                let nombre = crate::arreglo::instrumento_txt(p).unwrap_or_else(|| p.nombre.clone());
                Some(match p.sampler.as_ref().filter(|_| p.plugin.is_none()).and_then(|s| s.rango()) {
                    Some((lo, hi)) => format!("{nombre} suena de {} a {}", crate::patron::nombre_nota(lo), crate::patron::nombre_nota(hi)),
                    None => format!("Escucha: {nombre}"),
                })
            });
            [ultima, rango].into_iter().flatten().collect::<Vec<_>>().join("  ·  ")
        });
        if self.nota().to_string() != n {
            self.as_mut().set_nota(QString::from(&n));
        }
        // Las salidas MIDI del sistema: si reciben el reloj y qué pistas mandan a cada una.
        let relojes = nucleo::proyecto::Ajustes::cargar().midi_reloj;
        let s = estado::con(|e| {
            let pistas = e.pistas.borrow();
            let v: Vec<_> = e
                .midi_salidas_vistas
                .borrow()
                .iter()
                .map(|n| {
                    let usan: Vec<String> = pistas.iter().filter(|p| p.salida_midi == *n).map(|p| p.nombre.clone()).collect();
                    json!({ "nombre": n, "corto": estado::corto_puerto(n), "reloj": relojes.contains(n), "abierta": e.salidas_midi.borrow().contains_key(n), "pistas": usan })
                })
                .collect();
            json!(v).to_string()
        });
        if self.salidas().to_string() != s {
            self.as_mut().set_salidas(QString::from(&s));
        }
    }

    fn poner_audio(mut self: Pin<&mut Self>, salida: &QString, entrada: &QString, frecuencia: i32, bufer: i32, sistema: &QString) {
        let mut a = nucleo::proyecto::Ajustes::cargar();
        a.salida = salida.to_string();
        a.entrada = entrada.to_string();
        a.frecuencia = frecuencia.max(0) as u32;
        a.bufer = bufer.max(0) as u32;
        a.sistema = sistema.to_string();
        a.guardar();
        self.as_mut().leer_audio();
    }

    fn poner_midi(mut self: Pin<&mut Self>, nombre: &QString, usar: bool) {
        let n = nombre.to_string();
        let mut a = nucleo::proyecto::Ajustes::cargar();
        a.midi_apagados.retain(|x| *x != n);
        if !usar {
            a.midi_apagados.push(n.clone());
        }
        a.guardar();
        estado::con(|e| {
            e.conectar_midi();
            e.reconstruir();
            e.avisar(format!("{}: {}", estado::corto_puerto(&n), if usar { "en uso" } else { "sin usar" }));
        });
        self.as_mut().leer_midi();
    }

    fn curva(&self) -> i32 {
        nucleo::proyecto::Ajustes::cargar().midi_curva as i32
    }

    fn poner_curva(self: Pin<&mut Self>, curva: i32) {
        let c = curva.clamp(0, 3) as u8;
        let mut a = nucleo::proyecto::Ajustes::cargar();
        a.midi_curva = c;
        a.guardar();
        engine::poner_curva_fuerza(c);
        estado::con(|e| e.avisar(format!("Fuerza del teclado: {}", ["normal", "más sensible", "muy sensible", "fija (100)"][c as usize])));
    }

    fn poner_reloj(mut self: Pin<&mut Self>, nombre: &QString, si: bool) {
        let n = nombre.to_string();
        let mut a = nucleo::proyecto::Ajustes::cargar();
        a.midi_reloj.retain(|x| *x != n);
        if si {
            a.midi_reloj.push(n.clone());
        }
        a.guardar();
        estado::con(|e| {
            e.reconstruir();
            let ok = !si || e.salidas_midi.borrow().contains_key(&n);
            e.avisar(match (si, ok) {
                (true, true) => format!("Reloj MIDI a {}", estado::corto_puerto(&n)),
                (true, false) => format!("No se pudo abrir {}", estado::corto_puerto(&n)),
                _ => format!("Sin reloj a {}", estado::corto_puerto(&n)),
            });
        });
        self.as_mut().leer_midi();
    }

    fn juntar_vueltas(&self) -> bool {
        nucleo::proyecto::Ajustes::cargar().midi_juntar_vueltas
    }

    fn poner_juntar_vueltas(self: Pin<&mut Self>, si: bool) {
        let mut a = nucleo::proyecto::Ajustes::cargar();
        a.midi_juntar_vueltas = si;
        a.guardar();
        estado::con(|e| e.avisar(if si { "MIDI en bucle: las vueltas se juntan en una región" } else { "MIDI en bucle: una toma por vuelta" }));
    }

    fn buscar_midi(mut self: Pin<&mut Self>) {
        estado::con(|e| {
            *e.midi_salidas_vistas.borrow_mut() = engine::midi_salidas();
            e.conectar_midi();
            e.reconstruir();
            let n = e.midi_nombres.borrow().len();
            e.avisar(if n == 0 { "No hay teclados ni controladores MIDI conectados".to_string() } else { format!("{n} entrada(s) MIDI conectada(s)") });
        });
        self.as_mut().leer_midi();
    }

    fn reiniciar(self: Pin<&mut Self>) {
        // Si el programa se reinstaló mientras estaba abierto, Linux agrega « (deleted)».
        let Ok(exe) = std::env::current_exe().map(|p| std::path::PathBuf::from(p.to_string_lossy().trim_end_matches(" (deleted)").to_string())) else { return };
        let mut cmd = std::process::Command::new(exe);
        cmd.env_remove("QUANTUM_ABRIR");
        if let Some(dir) = estado::con(|e| e.dir.borrow().clone()) {
            cmd.env("QUANTUM_ABRIR", dir);
        }
        if cmd.spawn().is_ok() {
            std::process::exit(0);
        }
        estado::con(|e| e.avisar("No se pudo reiniciar: ábrelo de nuevo a mano"));
    }
}
