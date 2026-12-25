//! `Inspector` para QML: la pista elegida (nombre, color, volumen, paneo, botones, ganancia de
//! entrada, polaridad, retardo, transponer, salida y envíos a buses). QML lo refresca en cada
//! cuadro con `actualizar()`; solo avisa lo que cambió.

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
        #[qproperty(bool, hay)]
        #[qproperty(i32, indice)]
        #[qproperty(QString, nombre)]
        #[qproperty(QString, color)]
        #[qproperty(QString, tipo)]
        #[qproperty(bool, instrumento)]
        #[qproperty(bool, bus)]
        #[qproperty(f64, volumen)]
        #[qproperty(f64, pan)]
        #[qproperty(bool, mute)]
        #[qproperty(bool, solo)]
        #[qproperty(bool, arm)]
        #[qproperty(bool, monitor)]
        #[qproperty(f64, entrada, cxx_name = "gananciaEntrada")]
        #[qproperty(bool, polaridad)]
        #[qproperty(f64, retardo)]
        #[qproperty(i32, transponer)]
        #[qproperty(i32, salida)]
        #[qproperty(QString, salidas)]
        #[qproperty(QString, envios)]
        #[qproperty(QString, buses)]
        #[qproperty(f64, nivel)]
        #[qproperty(QString, midi_fx, cxx_name = "midiFx")]
        #[qproperty(QString, midi)]
        #[qproperty(QString, region)]
        #[qproperty(f64, region_db, cxx_name = "regionDb")]
        type Inspector = super::InspectorRust;

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "ponerVolumen"]
        fn poner_volumen(self: Pin<&mut Self>, pos: f64);
        #[qinvokable]
        #[cxx_name = "ponerPan"]
        fn poner_pan(self: Pin<&mut Self>, v: f64);
        #[qinvokable]
        fn alternar(self: Pin<&mut Self>, cual: &QString);
        #[qinvokable]
        #[cxx_name = "ponerNombre"]
        fn poner_nombre(self: Pin<&mut Self>, nombre: &QString);
        #[qinvokable]
        #[cxx_name = "ponerEntrada"]
        fn poner_entrada(self: Pin<&mut Self>, db: f64);
        #[qinvokable]
        #[cxx_name = "ponerRetardo"]
        fn poner_retardo(self: Pin<&mut Self>, ms: f64);
        #[qinvokable]
        #[cxx_name = "ponerTransponer"]
        fn poner_transponer(self: Pin<&mut Self>, st: i32);
        #[qinvokable]
        #[cxx_name = "tiposMidiFx"]
        fn tipos_midi_fx(self: &Self) -> QString;
        #[qinvokable]
        #[cxx_name = "ponerMidi"]
        fn poner_midi(self: Pin<&mut Self>, clave: &QString, valor: &QString);
        #[qinvokable]
        #[cxx_name = "ponerSalida"]
        fn poner_salida(self: Pin<&mut Self>, i: i32);
        #[qinvokable]
        #[cxx_name = "ponerEnvio"]
        fn poner_envio(self: Pin<&mut Self>, i: i32, db: f64);
        #[qinvokable]
        #[cxx_name = "agregarEnvio"]
        fn agregar_envio(self: Pin<&mut Self>, bus: i32);
        #[qinvokable]
        #[cxx_name = "quitarEnvio"]
        fn quitar_envio(self: Pin<&mut Self>, i: i32);
        #[qinvokable]
        #[cxx_name = "nuevoBus"]
        fn nuevo_bus(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "agregarMidiFx"]
        fn agregar_midi_fx(self: Pin<&mut Self>, tipo: i32);
        #[qinvokable]
        #[cxx_name = "quitarMidiFx"]
        fn quitar_midi_fx(self: Pin<&mut Self>, i: i32);
        #[qinvokable]
        #[cxx_name = "moverMidiFx"]
        fn mover_midi_fx(self: Pin<&mut Self>, i: i32, a: i32);
        #[qinvokable]
        #[cxx_name = "puentearMidiFx"]
        fn puentear_midi_fx(self: Pin<&mut Self>, i: i32);
        #[qinvokable]
        #[cxx_name = "ponerParamMidiFx"]
        fn poner_param_midi_fx(self: Pin<&mut Self>, i: i32, j: i32, v: f64);
        #[qinvokable]
        #[cxx_name = "aplicarMidiFx"]
        fn aplicar_midi_fx(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "ponerColor"]
        fn poner_color(self: Pin<&mut Self>, i: i32);
        #[qinvokable]
        #[cxx_name = "ponerRegionDb"]
        fn poner_region_db(self: Pin<&mut Self>, db: f64);
        #[qinvokable]
        #[cxx_name = "procesarRegion"]
        fn procesar_region(self: Pin<&mut Self>, que: &QString, valor: f64);
    }
}

use crate::estado::{self, Estado};
use core::pin::Pin;
use cxx_qt_lib::QString;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Default)]
pub struct InspectorRust {
    hay: bool,
    indice: i32,
    nombre: QString,
    color: QString,
    tipo: QString,
    instrumento: bool,
    bus: bool,
    volumen: f64,
    pan: f64,
    mute: bool,
    solo: bool,
    arm: bool,
    monitor: bool,
    entrada: f64,
    polaridad: bool,
    retardo: f64,
    transponer: i32,
    salida: i32,
    salidas: QString,
    envios: QString,
    buses: QString,
    nivel: f64,
    midi_fx: QString,
    midi: QString,
    region: QString,
    region_db: f64,
}

/// La región elegida de la pista elegida: (pista, región).
fn region_elegida(e: &Estado) -> Option<(usize, usize)> {
    let k = e.elegida.get()?;
    let (rk, j) = e.region.get().filter(|r| r.0 == k)?;
    e.pistas.borrow().get(rk)?.clips.get(j)?;
    Some((rk, j))
}

/// Lo que se ve de la pista elegida (para comparar con lo que ya tiene QML).
#[derive(PartialEq)]
struct Foto {
    indice: i32,
    nombre: String,
    color: String,
    tipo: String,
    instrumento: bool,
    bus: bool,
    volumen: f64,
    pan: f64,
    botones: [bool; 4],
    entrada: f64,
    polaridad: bool,
    retardo: f64,
    transponer: i32,
    salida: i32,
    salidas: String,
    envios: String,
    buses: String,
    midi_fx: String,
    midi: String,
    region: String,
    region_db: f64,
}


fn redondo(v: f64, d: f64) -> f64 {
    (v * d).round() / d
}

fn foto(e: &Estado) -> Option<(Foto, f64)> {
    let k = e.elegida.get()?;
    let pistas = e.pistas.borrow();
    let p = pistas.get(k)?;
    let sr = e.sr() as f64;
    // Salidas posibles: Master y los buses (un bus no sale a otro bus).
    let buses: Vec<(usize, String)> = pistas.iter().enumerate().filter(|(j, q)| q.bus && *j != k).map(|(j, q)| (j, q.nombre.clone())).collect();
    let mut salidas = vec!["Master".to_string()];
    salidas.extend(buses.iter().map(|b| b.1.clone()));
    let salida = p.salida.and_then(|s| buses.iter().position(|b| b.0 == s)).map_or(0, |i| i as i32 + 1);
    let envios = p.envios.iter().map(|&(b, g)| format!("{}\t{:.1}", pistas.get(b).map_or("?", |q| q.nombre.as_str()), if g > 0.0 { 20.0 * g.log10() } else { -60.0 })).collect::<Vec<_>>().join("\n");
    let todos_buses = buses.iter().map(|b| format!("{}\t{}", b.0, b.1)).collect::<Vec<_>>().join("\n");
    let pa = &p.params;
    let nivel = e.nivel(k) as f64;
    let midi_fx = serde_json::json!(p
        .midi_fx
        .iter()
        .map(|f| serde_json::json!({
            "nombre": f.nombre(),
            "apagado": f.bypass.load(Relaxed),
            "params": f.tipo.params().iter().enumerate().map(|(j, &(n, min, max, _))| serde_json::json!({
                "nombre": n, "min": min, "max": max,
                "valor": f.params.get(j).map_or(0.0, |v| v.get()),
                "opciones": opciones_midi_fx(f, j, &p.fx),
                "visible": f.se_usa(j),
            })).collect::<Vec<_>>(),
        }))
        .collect::<Vec<_>>())
    .to_string();
    // Ruteo MIDI: canal de entrada, a qué pista toca y la salida externa.
    let midi = serde_json::json!({
        "canalEntrada": p.canal_entrada,
        "a": p.midi_a.map_or(-1, |d| d as i64),
        "destinos": pistas.iter().enumerate().filter(|(j, q)| *j != k && q.tipo == nucleo::pista::TipoPista::Instrumento).map(|(j, q)| serde_json::json!({ "k": j, "nombre": q.nombre })).collect::<Vec<_>>(),
        "salida": p.salida_midi,
        "canalSalida": p.canal_salida,
        "retardo": p.retardo_salida_ms,
        "puertos": e.midi_salidas_vistas.borrow().clone(),
        "abierta": p.salida_midi.is_empty() || e.salidas_midi.borrow().contains_key(&p.salida_midi),
    })
    .to_string();
    Some((
        Foto {
            indice: k as i32,
            nombre: p.nombre.clone(),
            color: format!("#{:06X}", p.color & 0xFF_FFFF),
            tipo: match p.tipo {
                nucleo::pista::TipoPista::Audio if p.bus => "Bus".into(),
                nucleo::pista::TipoPista::Audio => "Audio".into(),
                nucleo::pista::TipoPista::Instrumento => "Instrumento".into(),
                nucleo::pista::TipoPista::Video => "Video".into(),
            },
            instrumento: p.tipo == nucleo::pista::TipoPista::Instrumento,
            bus: p.bus,
            volumen: redondo(engine::fader_pos(pa.gain.get()) as f64, 1e4),
            pan: redondo(pa.pan.get() as f64, 1e3),
            botones: [pa.mute.load(Relaxed), pa.solo.load(Relaxed), pa.arm.load(Relaxed), pa.monitor.load(Relaxed)],
            entrada: redondo(20.0 * (pa.in_gain.get().max(1e-6) as f64).log10(), 10.0),
            polaridad: pa.invert.load(Relaxed),
            retardo: redondo(pa.retardo.load(Relaxed) as f64 * 1000.0 / sr, 10.0),
            transponer: pa.transponer.load(Relaxed),
            salida,
            salidas: salidas.join("\n"),
            envios,
            buses: todos_buses,
            midi_fx,
            midi,
            region: region_elegida(e).and_then(|(rk, j)| {
                let c = pistas.get(rk)?.clips.get(j)?;
                Some(match &c.src {
                    engine::Source::Audio(b) => std::path::Path::new(&b.file).file_stem().map_or("Audio".into(), |n| n.to_string_lossy().to_string()),
                    engine::Source::Midi(_) => "MIDI".to_string(),
                })
            }).unwrap_or_default(),
            region_db: region_elegida(e).and_then(|(rk, j)| pistas.get(rk)?.clips.get(j).map(|c| if c.gain > 0.0 { redondo(20.0 * (c.gain as f64).log10(), 10.0) } else { -48.0 })).unwrap_or(0.0),
        },
        nivel,
    ))
}

impl qobject::Inspector {
    fn actualizar(mut self: Pin<&mut Self>) {
        let _medir = crate::medir::Medir::new("inspector");
        let Some((f, nivel)) = estado::con(foto) else {
            if *self.hay() {
                self.as_mut().set_hay(false);
            }
            return;
        };
        if !*self.hay() {
            self.as_mut().set_hay(true);
        }
        macro_rules! poner {
            ($get:ident, $set:ident, $v:expr) => {
                if *self.$get() != $v {
                    self.as_mut().$set($v);
                }
            };
        }
        macro_rules! texto {
            ($get:ident, $set:ident, $v:expr) => {
                if self.$get().to_string() != $v {
                    self.as_mut().$set(QString::from(&$v));
                }
            };
        }
        poner!(indice, set_indice, f.indice);
        texto!(nombre, set_nombre, f.nombre);
        texto!(color, set_color, f.color);
        texto!(tipo, set_tipo, f.tipo);
        poner!(instrumento, set_instrumento, f.instrumento);
        poner!(bus, set_bus, f.bus);
        poner!(volumen, set_volumen, f.volumen);
        poner!(pan, set_pan, f.pan);
        poner!(mute, set_mute, f.botones[0]);
        poner!(solo, set_solo, f.botones[1]);
        poner!(arm, set_arm, f.botones[2]);
        poner!(monitor, set_monitor, f.botones[3]);
        poner!(entrada, set_entrada, f.entrada);
        poner!(polaridad, set_polaridad, f.polaridad);
        poner!(retardo, set_retardo, f.retardo);
        poner!(transponer, set_transponer, f.transponer);
        poner!(salida, set_salida, f.salida);
        texto!(salidas, set_salidas, f.salidas);
        texto!(envios, set_envios, f.envios);
        texto!(buses, set_buses, f.buses);
        texto!(midi_fx, set_midi_fx, f.midi_fx);
        texto!(midi, set_midi, f.midi);
        texto!(region, set_region, f.region);
        poner!(region_db, set_region_db, f.region_db);
        let nivel = redondo(nivel, 1e3);
        poner!(nivel, set_nivel, nivel);
    }

    /// Cambia algo de la pista elegida (guardando el paso para deshacer, juntando los seguidos).
    fn con_pista(f: impl FnOnce(&Estado, &mut nucleo::pista::Pista)) {
        estado::con(|e| {
            let Some(k) = e.elegida.get() else { return };
            e.paso(true);
            if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                f(e, p);
            }
            e.cambio();
        });
    }

    fn poner_volumen(self: Pin<&mut Self>, pos: f64) {
        Self::con_pista(|_, p| p.params.gain.set(engine::fader_gain(pos.clamp(0.0, 1.0) as f32)));
    }

    fn poner_pan(self: Pin<&mut Self>, v: f64) {
        Self::con_pista(|_, p| p.params.pan.set(v.clamp(-1.0, 1.0) as f32));
    }

    fn alternar(self: Pin<&mut Self>, cual: &QString) {
        let cual = cual.to_string();
        Self::con_pista(|_, p| {
            let b = match cual.as_str() {
                "mute" => &p.params.mute,
                "solo" => &p.params.solo,
                "arm" => &p.params.arm,
                "monitor" => &p.params.monitor,
                "polaridad" => &p.params.invert,
                _ => return,
            };
            b.fetch_xor(true, Relaxed);
        });
    }

    fn poner_nombre(self: Pin<&mut Self>, nombre: &QString) {
        let n = nombre.to_string();
        if n.trim().is_empty() {
            return;
        }
        Self::con_pista(|_, p| p.nombre = n.trim().to_string());
    }

    fn poner_entrada(self: Pin<&mut Self>, db: f64) {
        Self::con_pista(|_, p| p.params.in_gain.set(10f32.powf(db.clamp(-24.0, 24.0) as f32 / 20.0)));
    }

    fn poner_retardo(self: Pin<&mut Self>, ms: f64) {
        Self::con_pista(|e, p| p.params.retardo.store((ms.clamp(-200.0, 200.0) * e.sr() as f64 / 1000.0).round() as i64, Relaxed));
    }

    /// Los efectos MIDI que hay (para el menú y el navegador): número, nombre y qué hace.
    fn tipos_midi_fx(&self) -> QString {
        let v: Vec<_> = engine::midi_fx::TipoMidiFx::TODOS.iter().enumerate().map(|(n, t)| serde_json::json!({ "n": n, "nombre": t.nombre(), "detalle": t.detalle(), "descripcion": t.detalle(), "categoria": "MIDI" })).collect();
        QString::from(&serde_json::json!(v).to_string())
    }

    /// Ruteo MIDI de la pista elegida: «canal-entrada» (0..16), «a» (índice de pista o -1),
    /// «salida» (nombre del puerto o vacío) y «canal-salida» (1..16).
    fn poner_midi(self: Pin<&mut Self>, clave: &QString, valor: &QString) {
        let (c, v) = (clave.to_string(), valor.to_string());
        Self::con_pista(|_, p| match c.as_str() {
            "canal-entrada" => p.canal_entrada = v.parse::<u8>().unwrap_or(0).min(16),
            "a" => p.midi_a = v.parse::<i64>().ok().filter(|&d| d >= 0).map(|d| d as usize),
            "salida" => p.salida_midi = v.clone(),
            "canal-salida" => p.canal_salida = v.parse::<u8>().unwrap_or(1).clamp(1, 16),
            "retardo" => p.retardo_salida_ms = v.replace(',', ".").parse::<f32>().unwrap_or(0.0).clamp(-200.0, 200.0),
            _ => {}
        });
        estado::con(|e| {
            e.reconstruir();
            if c == "salida" && !v.is_empty() && !e.salidas_midi.borrow().contains_key(&v) {
                e.avisar(format!("No se pudo abrir la salida MIDI «{}»", estado::corto_puerto(&v)));
            }
        });
    }

    fn poner_transponer(self: Pin<&mut Self>, st: i32) {
        Self::con_pista(|_, p| p.params.transponer.store(st.clamp(-48, 48), Relaxed));
    }

    /// 0 = Master; 1.. = los buses en el orden de `salidas`.
    fn poner_salida(self: Pin<&mut Self>, i: i32) {
        estado::con(|e| {
            let Some(k) = e.elegida.get() else { return };
            let buses: Vec<usize> = e.pistas.borrow().iter().enumerate().filter(|(j, q)| q.bus && *j != k).map(|(j, _)| j).collect();
            e.paso(false);
            if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                p.salida = if i <= 0 { None } else { buses.get(i as usize - 1).copied() };
            }
            e.cambios.set(true);
            e.reconstruir();
        });
    }

    fn poner_envio(self: Pin<&mut Self>, i: i32, db: f64) {
        Self::con_pista(|_, p| {
            if let Some(env) = p.envios.get_mut(i.max(0) as usize) {
                env.1 = if db <= -59.9 { 0.0 } else { 10f32.powf(db.clamp(-60.0, 6.0) as f32 / 20.0) };
            }
        });
        estado::con(|e| e.reconstruir());
    }

    /// Un envío nuevo a la pista bus `bus` (su índice en la canción), a −12 dB.
    fn agregar_envio(self: Pin<&mut Self>, bus: i32) {
        estado::con(|e| {
            let Some(k) = e.elegida.get() else { return };
            let b = bus.max(0) as usize;
            if b == k || !e.pistas.borrow().get(b).is_some_and(|q| q.bus) {
                return;
            }
            e.paso(false);
            if let Some(p) = e.pistas.borrow_mut().get_mut(k)
                && !p.envios.iter().any(|x| x.0 == b)
            {
                p.envios.push((b, 10f32.powf(-12.0 / 20.0)));
                p.envios_modo.push(0);
            }
            e.cambios.set(true);
            e.reconstruir();
        });
    }

    fn quitar_envio(self: Pin<&mut Self>, i: i32) {
        estado::con(|e| {
            let Some(k) = e.elegida.get() else { return };
            e.paso(false);
            if let Some(p) = e.pistas.borrow_mut().get_mut(k)
                && (i as usize) < p.envios.len()
            {
                p.quitar_envio(i as usize);
            }
            e.cambios.set(true);
            e.reconstruir();
        });
    }

    /// Cambia la lista de efectos MIDI de la pista elegida (y rehace el grafo).
    fn con_midi_fx(f: impl FnOnce(&mut Vec<std::sync::Arc<engine::midi_fx::MidiFx>>)) {
        estado::con(|e| {
            let Some(k) = e.elegida.get() else { return };
            e.paso(false);
            if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                f(&mut p.midi_fx);
            }
            e.cambios.set(true);
            e.reconstruir();
        });
    }

    fn agregar_midi_fx(self: Pin<&mut Self>, tipo: i32) {
        let Some(t) = engine::midi_fx::TipoMidiFx::TODOS.get(tipo.max(0) as usize).copied() else { return };
        Self::con_midi_fx(|v| v.push(std::sync::Arc::new(engine::midi_fx::MidiFx::new(t))));
    }

    fn quitar_midi_fx(self: Pin<&mut Self>, i: i32) {
        Self::con_midi_fx(|v| {
            if (i as usize) < v.len() {
                v.remove(i as usize);
            }
        });
    }

    fn mover_midi_fx(self: Pin<&mut Self>, i: i32, a: i32) {
        Self::con_midi_fx(|v| {
            let (i, a) = (i.max(0) as usize, a.max(0) as usize);
            if i < v.len() {
                let f = v.remove(i);
                v.insert(a.min(v.len()), f);
            }
        });
    }

    fn puentear_midi_fx(self: Pin<&mut Self>, i: i32) {
        Self::con_pista(|_, p| {
            if let Some(f) = p.midi_fx.get(i.max(0) as usize) {
                f.bypass.fetch_xor(true, Relaxed);
            }
        });
    }

    fn poner_param_midi_fx(self: Pin<&mut Self>, i: i32, j: i32, v: f64) {
        Self::con_pista(|_, p| {
            if let Some(f) = p.midi_fx.get(i.max(0) as usize)
                && let (Some(par), Some(&(_, min, max, _))) = (f.params.get(j.max(0) as usize), f.tipo.params().get(j.max(0) as usize))
            {
                par.set((v as f32).clamp(min, max));
            }
        });
    }

    /// Escribe el resultado de los efectos MIDI como notas en la región elegida de la pista.
    fn aplicar_midi_fx(self: Pin<&mut Self>) {
        estado::con(|e| {
            let Some(k) = e.elegida.get() else { return };
            let j = e.region.get().filter(|r| r.0 == k).map(|r| r.1).or_else(|| e.pistas.borrow().get(k).and_then(|p| p.clips.iter().position(|c| c.notes().is_some())));
            let Some(j) = j else {
                e.avisar("Elige una región MIDI de esta pista");
                return;
            };
            let negra = 60.0 / e.bpm.get() as f64 * e.sr() as f64;
            e.paso(false);
            let hecho = e.pistas.borrow_mut().get_mut(k).and_then(|p| nucleo::grabacion::aplicar_midi_fx(p, j, negra, e.sr() as f64));
            match hecho {
                Some(n) => {
                    e.cambios.set(true);
                    e.reconstruir();
                    e.avisar(format!("Efectos MIDI aplicados: {n} notas en la región"));
                }
                None => e.avisar("No hay efectos MIDI encendidos o la región no es MIDI"),
            }
        });
    }

    fn poner_color(self: Pin<&mut Self>, i: i32) {
        estado::con(|e| {
            let Some(k) = e.elegida.get() else { return };
            e.paso(false);
            e.poner_color(k, crate::arreglo::COLORES[i.max(0) as usize % crate::arreglo::COLORES.len()]);
            e.cambio();
        });
    }

    fn poner_region_db(self: Pin<&mut Self>, db: f64) {
        estado::con(|e| {
            let Some((k, j)) = region_elegida(e) else { return };
            e.paso(true);
            if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
                c.gain = if db <= -47.9 { 0.0 } else { 10f32.powf(db.clamp(-48.0, 12.0) as f32 / 20.0) };
            }
            e.cambio();
            e.reconstruir();
        });
    }

    /// Procesa la región elegida: «tono» (semitonos), «velocidad» (%), «invertir» o «normalizar».
    fn procesar_region(self: Pin<&mut Self>, que: &QString, valor: f64) {
        let que = que.to_string();
        estado::con(|e| {
            let Some((k, j)) = region_elegida(e) else {
                e.avisar("Elige una región de esta pista en el arreglo");
                return;
            };
            match que.as_str() {
                "tono" => e.procesar(k, j, nucleo::edicion::Proceso::Tono(valor as f32), "tono"),
                "velocidad" => e.procesar(k, j, nucleo::edicion::Proceso::Velocidad(valor as f32), "velocidad"),
                "invertir" => e.procesar(k, j, nucleo::edicion::Proceso::Invertir, "invertida"),
                "normalizar" => {
                    let g = e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).and_then(|c| nucleo::edicion::normalizar_pico(c, valor as f32));
                    if let Some(g) = g {
                        e.paso(false);
                        if let Some(c) = e.pistas.borrow_mut().get_mut(k).and_then(|p| p.clips.get_mut(j)) {
                            c.gain = g;
                        }
                        e.cambio();
                        e.reconstruir();
                        e.avisar(format!("Región normalizada a {valor:.0} dB de pico"));
                    }
                }
                _ => {}
            }
        });
    }

    /// Un bus nuevo, y la pista elegida le envía a −12 dB.
    fn nuevo_bus(mut self: Pin<&mut Self>) {
        let (antes, bus) = estado::con(|e| {
            let antes = e.elegida.get();
            e.agregar_pistas("bus", 1);
            (antes, e.pistas.borrow().len() as i32 - 1)
        });
        if let Some(k) = antes {
            estado::con(|e| e.elegida.set(Some(k)));
            self.as_mut().agregar_envio(bus);
        }
    }
}

/// Las opciones del parámetro `j` de un efecto MIDI. El Modulador elige un efecto de la pista y uno
/// de sus parámetros por nombre.
fn opciones_midi_fx(f: &engine::midi_fx::MidiFx, j: usize, fx: &[std::sync::Arc<engine::Fx>]) -> Vec<String> {
    use engine::midi_fx::TipoMidiFx;
    match (f.tipo, j) {
        (TipoMidiFx::Modulador, 5) => std::iter::once("Ninguno".to_string()).chain(fx.iter().enumerate().map(|(i, x)| format!("{}. {}", i + 1, x.nombre()))).collect(),
        (TipoMidiFx::Modulador, 6) => {
            let e = f.valor(5).round() as usize;
            match e.checked_sub(1).and_then(|i| fx.get(i)) {
                Some(x) => x.defs().iter().map(|d| d.0.to_string()).collect(),
                None => vec!["—".into()],
            }
        }
        _ => f.tipo.opciones(j).map(|o| o.iter().map(|s| s.to_string()).collect()).unwrap_or_default(),
    }
}
