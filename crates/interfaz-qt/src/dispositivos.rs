//! `Dispositivos` para QML: la cadena de la pista elegida (o la del Master) como JSON, para que QML
//! arme las tarjetas (cada efecto con sus parámetros como perillas, encendido, ventana propia), el
//! instrumento de la pista y el catálogo para agregar efectos.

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
        #[qproperty(bool, master)]
        #[qproperty(QString, titulo)]
        #[qproperty(QString, datos)]
        #[qproperty(QString, instrumento)]
        #[qproperty(QString, catalogo)]
        type Dispositivos = super::DispositivosRust;

        #[qinvokable]
        fn actualizar(self: Pin<&mut Self>);
        #[qinvokable]
        #[cxx_name = "verMaster"]
        fn ver_master(self: Pin<&mut Self>, si: bool);
        #[qinvokable]
        #[cxx_name = "ponerParam"]
        fn poner_param(self: Pin<&mut Self>, i: i32, j: i32, t: f64);
        #[qinvokable]
        #[cxx_name = "ponerParamDe"]
        fn poner_param_de(self: Pin<&mut Self>, master: bool, i: i32, j: i32, t: f64);
        #[qinvokable]
        #[cxx_name = "ponerParamInstrumento"]
        fn poner_param_instrumento(self: Pin<&mut Self>, j: i32, t: f64);
        #[qinvokable]
        fn puentear(self: Pin<&mut Self>, i: i32);
        #[qinvokable]
        fn quitar(self: Pin<&mut Self>, i: i32);
        #[qinvokable]
        fn mover(self: Pin<&mut Self>, i: i32, a: i32);
        #[qinvokable]
        fn ventana(self: Pin<&mut Self>, i: i32);
        #[qinvokable]
        #[cxx_name = "ventanaInstrumento"]
        fn ventana_instrumento(self: Pin<&mut Self>);
        #[qinvokable]
        fn agregar(self: Pin<&mut Self>, n: i32, pos: i32);
        /// Todos los plugins instalados (`true`) o solo los esenciales, sin repetidos.
        #[qinvokable]
        #[cxx_name = "todosLosPlugins"]
        fn todos_los_plugins(self: Pin<&mut Self>, si: bool);
        #[qinvokable]
        #[cxx_name = "leerCatalogo"]
        fn leer_catalogo(self: Pin<&mut Self>);
        /// Todos los parámetros del efecto `i` (−1: el instrumento) como JSON, para su ventana.
        #[qinvokable]
        #[cxx_name = "parametrosDe"]
        fn parametros_de(self: &Self, master: bool, i: i32) -> QString;
        /// Cambia el instrumento de la librería de la pista (otro .sfz de los que trae).
        #[qinvokable]
        #[cxx_name = "elegirPrograma"]
        fn elegir_programa(self: Pin<&mut Self>, archivo: &QString);
        /// Pone el control `n` de la librería en `valor` (0 a 127).
        #[qinvokable]
        #[cxx_name = "ponerControl"]
        fn poner_control(self: Pin<&mut Self>, n: i32, valor: f64);
        /// Las teclas que suenan ahora en el instrumento de la pista elegida, separadas por comas
        /// (con los golpes cortos de hace un instante).
        #[qinvokable]
        #[cxx_name = "teclasVivas"]
        fn teclas_vivas(self: Pin<&mut Self>) -> QString;
    }
}

use crate::estado::{self, Estado};
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Default)]
pub struct DispositivosRust {
    master: bool,
    titulo: QString,
    datos: QString,
    instrumento: QString,
    catalogo: QString,
    ultimo: Option<std::time::Instant>,
    /// De la pista mirada: cuántos golpes tenía cada tecla y hasta cuándo se ve encendida.
    golpes: Vec<(u8, Option<std::time::Instant>)>,
    golpes_de: Option<usize>,
}

/// El color de la categoría (sobrio) para la franja de la tarjeta.
fn color(f: &engine::Fx) -> &'static str {
    if !nucleo::plugins::formato(f).is_empty() {
        return "#8F949F";
    }
    match nucleo::efectos::categoria(f.kind) {
        "EQ" => "#6B99CC",
        "Dinámica" => "#CC9961",
        "Espacio" => "#8F85CC",
        "Color" => "#C7756B",
        "Modulación" => "#66B3A8",
        "Voz" => "#C285A8",
        _ => "#94A1B3",
    }
}

/// La ventana del instrumento cuando no es un plugin: el sintetizador de QUANTUM (o su batería) o
/// una librería (el volumen y sus teclas). Cada parámetro lleva `j`, su número para
/// `ponerParamInstrumento` (la librería usa 1000 para su volumen).
fn instrumento_propio(p: &nucleo::pista::Pista) -> Option<serde_json::Value> {
    if p.tipo != nucleo::pista::TipoPista::Instrumento {
        return None;
    }
    let nombre = crate::arreglo::instrumento_txt(p).unwrap_or_default();
    if let Some(s) = &p.sampler {
        let db = 20.0 * s.gain.get().max(1e-4).log10();
        // Los controles de la librería: los que eligen un sonido van como listas, los de prender y
        // apagar como botones y los demás como perillas (`j` = 2000 + su número).
        let (mut params, mut listas, mut botones) = (vec![json!({ "j": 1000, "nombre": "Volumen dB", "t": nucleo::efectos::a_perilla(db, -36.0, 12.0), "texto": nucleo::efectos::texto("Volumen dB", db, -36.0, 12.0), "defecto": nucleo::efectos::a_perilla(0.0, -36.0, 12.0) })], vec![], vec![]);
        for c in &s.controles {
            let v = p.ajuste.controles.get(&c.n).copied().unwrap_or(c.defecto);
            let interruptor = c.nombre.to_lowercase().find("on/off");
            if !c.opciones.is_empty() {
                let actual = c.opciones.iter().position(|o| o.0 == v).unwrap_or(0);
                listas.push(json!({ "n": c.n, "nombre": c.nombre, "opciones": c.opciones.iter().map(|o| &o.1).collect::<Vec<_>>(), "valores": c.opciones.iter().map(|o| o.0).collect::<Vec<_>>(), "actual": actual }));
            } else if let Some(i) = interruptor {
                botones.push(json!({ "n": c.n, "nombre": c.nombre[..i].trim(), "si": v >= 63.0 }));
            } else {
                params.push(json!({ "j": 2000 + c.n as i32, "nombre": c.nombre, "t": v / 127.0, "texto": format!("{v:.0}"), "defecto": c.defecto / 127.0 }));
            }
        }
        // Primero lo principal («Main Select» antes que las capas).
        listas.sort_by_key(|l| !l["nombre"].as_str().is_some_and(|n| n.to_lowercase().contains("main")));
        let programas = p.libreria.as_deref().map_or(vec![], nucleo::librerias::programas);
        let programa = programas.iter().position(|x| x.0 == p.ajuste.programa).unwrap_or(0);
        let teclas: Vec<_> = s.key_names.iter().map(|(n, t)| json!({ "nota": n, "nombre": t })).collect();
        return Some(json!({
            "nombre": nombre, "formato": "Librería", "color": "#C2A15A", "apagado": false, "ventana": false, "grafico": "",
            "params": params, "listas": listas, "botones": botones,
            "programas": programas.iter().map(|x| json!({ "archivo": x.0, "nombre": x.1 })).collect::<Vec<_>>(), "programa": programa,
            "teclas": teclas,
            "rango": s.rango().map(|(a, b)| vec![a, b]),
            "rangoTexto": s.rango().map(|(a, b)| format!("{} a {}", crate::patron::nombre_nota(a), crate::patron::nombre_nota(b))),
            "info": format!("{} muestras", s.zonas()),
        }));
    }
    let s = p.synth.as_ref()?;
    let kit = s.kit.load(Relaxed);
    let params: Vec<_> = engine::SYNTH_PARAMS
        .iter()
        .enumerate()
        .filter(|(j, _)| !kit || *j == 9)
        .map(|(j, &(n, min, max, defecto))| {
            let v = s.params.get(j).map_or(defecto, |a| a.get());
            json!({ "j": j, "nombre": n, "t": nucleo::efectos::a_perilla(v, min, max), "texto": nucleo::efectos::texto(n, v, min, max), "defecto": nucleo::efectos::a_perilla(defecto, min, max) })
        })
        .collect();
    Some(json!({ "nombre": nombre, "formato": "QUANTUM", "color": "#F0862D", "apagado": false, "ventana": false, "grafico": "", "params": params, "rango": if kit { vec![35, 81] } else { vec![0, 127] } }))
}

/// Los parámetros de un efecto: nombre, posición de la perilla (0..1), texto y por defecto.
fn parametros(f: &engine::Fx) -> Vec<serde_json::Value> {
    f.defs()
        .iter()
        .enumerate()
        .take(32)
        .map(|(j, &(nombre, min, max, defecto))| {
            let v = f.params.get(j).map_or(defecto, |p| p.get());
            json!({
                "nombre": nombre,
                "t": (nucleo::efectos::a_perilla(v, min, max) * 1000.0).round() / 1000.0,
                "texto": nucleo::efectos::texto(nombre, v, min, max),
                "defecto": nucleo::efectos::a_perilla(defecto, min, max),
            })
        })
        .collect()
}

fn cadena_de(e: &Estado, master: bool) -> Option<usize> {
    if master { None } else { e.elegida.get() }
}

impl qobject::Dispositivos {
    /// Unas 15 veces por segundo: la cadena y el instrumento como JSON (solo si cambiaron).
    fn actualizar(mut self: Pin<&mut Self>) {
        let _medir = crate::medir::Medir::new("dispositivos");
        let ahora = std::time::Instant::now();
        if self.rust().ultimo.is_some_and(|t| ahora.duration_since(t).as_millis() < 66) {
            return;
        }
        self.as_mut().rust_mut().ultimo = Some(ahora);
        let master = *self.master();
        let (titulo, datos, instrumento) = estado::con(|e| {
            let k = cadena_de(e, master);
            let pistas = e.pistas.borrow();
            let titulo = match k {
                None if master => "MASTER".to_string(),
                None => String::new(),
                Some(k) => pistas.get(k).map(|p| p.nombre.clone()).unwrap_or_default(),
            };
            drop(pistas);
            let cadena = if !master && k.is_none() { vec![] } else { e.cadena(k) };
            let datos = json!(cadena
                .iter()
                .map(|f| json!({
                    "nombre": f.nombre(),
                    "formato": nucleo::plugins::formato(f),
                    "color": color(f),
                    "apagado": f.bypass.load(Relaxed),
                    "ventana": nucleo::plugins::tiene_ventana(f),
                    "grafico": crate::editor_fx::grafico(f),
                    // El EQ se maneja desde su gráfico (sin la pila de perillas).
                    "params": if crate::editor_fx::grafico(f) == "eq" { vec![] } else { parametros(f) },
                }))
                .collect::<Vec<_>>())
            .to_string();
            let pistas = e.pistas.borrow();
            let instrumento = match k.and_then(|k| pistas.get(k)).filter(|p| p.tipo == nucleo::pista::TipoPista::Instrumento) {
                Some(p) => match (&p.plugin, &p.sampler) {
                    (Some(f), _) => json!({ "nombre": f.nombre(), "formato": nucleo::plugins::formato(f), "ventana": nucleo::plugins::tiene_ventana(f), "params": parametros(f) }),
                    // El sintetizador (o su batería) o una librería: con sus controles.
                    // De una librería, solo el volumen: lo demás está en su ventana.
                    _ => instrumento_propio(p)
                        .map(|mut d| {
                            if p.sampler.is_some() {
                                d["params"].as_array_mut().map(|v| v.truncate(1));
                                for k in ["listas", "botones", "programas"] {
                                    d[k] = json!([]);
                                }
                            }
                            d
                        })
                        .unwrap_or_else(|| json!({ "nombre": "Sintetizador QUANTUM", "formato": "interno", "ventana": false, "params": [] })),
                }
                .to_string(),
                None => String::new(),
            };
            (titulo, datos, instrumento)
        });
        if self.titulo().to_string() != titulo {
            self.as_mut().set_titulo(QString::from(&titulo));
        }
        if self.datos().to_string() != datos {
            self.as_mut().set_datos(QString::from(&datos));
        }
        if self.instrumento().to_string() != instrumento {
            self.as_mut().set_instrumento(QString::from(&instrumento));
        }
    }

    fn parametros_de(&self, master: bool, i: i32) -> QString {
        let datos = estado::con(|e| {
            let f = if i < 0 {
                let k = e.elegida.get()?;
                let pistas = e.pistas.borrow();
                let p = pistas.get(k)?;
                match &p.plugin {
                    Some(f) => f.clone(),
                    // Sin plugin: el sintetizador o la librería de la pista.
                    None => return instrumento_propio(p),
                }
            } else {
                e.cadena(cadena_de(e, master)).get(i as usize)?.clone()
            };
            Some(json!({
                "nombre": f.nombre(),
                "formato": nucleo::plugins::formato(&f),
                "color": color(&f),
                "apagado": f.bypass.load(Relaxed),
                "ventana": nucleo::plugins::tiene_ventana(&f),
                "grafico": crate::editor_fx::grafico(&f),
                "params": f.defs().iter().enumerate().map(|(j, &(nombre, min, max, defecto))| {
                    let v = f.params.get(j).map_or(defecto, |p| p.get());
                    json!({ "nombre": nombre, "t": nucleo::efectos::a_perilla(v, min, max), "texto": nucleo::efectos::texto(nombre, v, min, max), "defecto": nucleo::efectos::a_perilla(defecto, min, max) })
                }).collect::<Vec<_>>(),
            }))
        });
        QString::from(&datos.map_or(String::new(), |d| d.to_string()))
    }

    fn elegir_programa(mut self: Pin<&mut Self>, archivo: &QString) {
        estado::con(|e| e.ajustar_libreria(Some(&archivo.to_string()), None));
        self.as_mut().rust_mut().ultimo = None;
    }

    fn poner_control(mut self: Pin<&mut Self>, n: i32, valor: f64) {
        if let Ok(n) = u16::try_from(n) {
            estado::con(|e| e.ajustar_libreria(None, Some((n, valor.clamp(0.0, 127.0) as f32))));
        }
        self.as_mut().rust_mut().ultimo = None;
    }

    fn teclas_vivas(mut self: Pin<&mut Self>) -> QString {
        let ahora = std::time::Instant::now();
        let (k, teclas) = estado::con(|e| {
            let k = e.elegida.get();
            let pistas = e.pistas.borrow();
            let p = k.and_then(|k| pistas.get(k));
            (k, p.map_or(vec![], |p| (0..128u8).map(|n| p.params.tecla(n)).collect::<Vec<_>>()))
        });
        let mut r = self.as_mut().rust_mut();
        if r.golpes_de != k || r.golpes.len() != teclas.len() {
            r.golpes_de = k;
            r.golpes = teclas.iter().map(|t| (t.1, None)).collect();
        }
        let mut vivas = String::new();
        for (n, (&(apretada, golpes), visto)) in teclas.iter().zip(r.golpes.iter_mut()).enumerate() {
            if visto.0 != golpes {
                *visto = (golpes, Some(ahora + std::time::Duration::from_millis(140)));
            }
            if apretada || visto.1.is_some_and(|t| t > ahora) {
                if !vivas.is_empty() {
                    vivas.push(',');
                }
                vivas += &n.to_string();
            }
        }
        QString::from(&vivas)
    }

    fn ver_master(mut self: Pin<&mut Self>, si: bool) {
        self.as_mut().set_master(si);
        self.as_mut().rust_mut().ultimo = None;
        self.as_mut().actualizar();
    }

    fn con_efecto(&self, i: i32, f: impl FnOnce(&Estado, &Arc<engine::Fx>)) {
        let master = *self.master();
        estado::con(|e| {
            let k = cadena_de(e, master);
            if let Some(fx) = e.cadena(k).get(i.max(0) as usize) {
                f(e, fx);
            }
        });
    }

    fn poner_param(mut self: Pin<&mut Self>, i: i32, j: i32, t: f64) {
        self.con_efecto(i, |e, f| {
            if let (Some(p), Some(&(_, min, max, _))) = (f.params.get(j as usize), f.defs().get(j as usize)) {
                e.paso(true);
                p.set(nucleo::efectos::de_perilla(t as f32, min, max));
                e.cambios.set(true);
            }
        });
        self.as_mut().rust_mut().ultimo = None;
    }

    /// Como `poner_param`, pero diciendo de qué cadena (la ventana flotante no depende de lo que se
    /// vea en la pestaña).
    fn poner_param_de(mut self: Pin<&mut Self>, master: bool, i: i32, j: i32, t: f64) {
        estado::con(|e| {
            let Some(f) = e.cadena(cadena_de(e, master)).get(i.max(0) as usize).cloned() else { return };
            if let (Some(p), Some(&(_, min, max, _))) = (f.params.get(j as usize), f.defs().get(j as usize)) {
                e.paso(true);
                p.set(nucleo::efectos::de_perilla(t as f32, min, max));
                e.cambios.set(true);
            }
        });
        self.as_mut().rust_mut().ultimo = None;
    }

    fn poner_param_instrumento(mut self: Pin<&mut Self>, j: i32, t: f64) {
        if (2000..3000).contains(&j) {
            self.poner_control(j - 2000, (t * 127.0).round());
            return;
        }
        estado::con(|e| {
            let Some(k) = e.elegida.get() else { return };
            // Sin plugin: el volumen de la librería o un parámetro del sintetizador.
            {
                let pistas = e.pistas.borrow();
                if let Some(p) = pistas.get(k).filter(|p| p.plugin.is_none()) {
                    if let (Some(smp), true) = (&p.sampler, j == 1000) {
                        smp.gain.set(10f32.powf(nucleo::efectos::de_perilla(t as f32, -36.0, 12.0) / 20.0));
                    } else if let (Some(syn), Some(&(_, min, max, _))) = (&p.synth, engine::SYNTH_PARAMS.get(j.max(0) as usize)) {
                        if let Some(a) = syn.params.get(j as usize) {
                            a.set(nucleo::efectos::de_perilla(t as f32, min, max));
                        }
                    }
                    drop(pistas);
                    e.cambios.set(true);
                    return;
                }
            }
            let f = e.pistas.borrow().get(k).and_then(|p| p.plugin.clone());
            if let Some(f) = f
                && let (Some(p), Some(&(_, min, max, _))) = (f.params.get(j as usize), f.defs().get(j as usize))
            {
                e.paso(true);
                p.set(nucleo::efectos::de_perilla(t as f32, min, max));
                e.cambios.set(true);
            }
        });
        self.as_mut().rust_mut().ultimo = None;
    }

    fn puentear(mut self: Pin<&mut Self>, i: i32) {
        self.con_efecto(i, |e, f| {
            e.paso(false);
            f.bypass.fetch_xor(true, Relaxed);
            e.cambios.set(true);
        });
        self.as_mut().rust_mut().ultimo = None;
    }

    fn quitar(mut self: Pin<&mut Self>, i: i32) {
        let master = *self.master();
        estado::con(|e| {
            let k = cadena_de(e, master);
            if let Some(f) = e.cadena(k).get(i.max(0) as usize) {
                e.ventanas.borrow_mut().cerrar(f);
            }
            e.paso(false);
            e.cambiar_cadena(k, |v| {
                if (i as usize) < v.len() {
                    v.remove(i as usize);
                }
            });
        });
        self.as_mut().rust_mut().ultimo = None;
    }

    /// Mueve el efecto `i` al lugar `a` de la cadena (el orden importa: el audio pasa en orden).
    fn mover(mut self: Pin<&mut Self>, i: i32, a: i32) {
        let master = *self.master();
        estado::con(|e| {
            let k = cadena_de(e, master);
            e.paso(false);
            e.cambiar_cadena(k, |v| {
                let (i, a) = (i.max(0) as usize, a.max(0) as usize);
                if i < v.len() {
                    let f = v.remove(i);
                    v.insert(a.min(v.len()), f);
                }
            });
        });
        self.as_mut().rust_mut().ultimo = None;
    }

    fn ventana(self: Pin<&mut Self>, i: i32) {
        self.con_efecto(i, |e, f| {
            if let Err(t) = e.ventanas.borrow_mut().abrir(f) {
                e.avisar(t);
            }
        });
    }

    fn ventana_instrumento(self: Pin<&mut Self>) {
        estado::con(|e| {
            let Some(k) = e.elegida.get() else { return };
            let f = e.pistas.borrow().get(k).and_then(|p| p.plugin.clone());
            match f {
                Some(f) => {
                    if let Err(t) = e.ventanas.borrow_mut().abrir(&f) {
                        e.avisar(t);
                    }
                }
                None => e.avisar("Este instrumento no tiene ventana propia"),
            }
        });
    }

    /// Agrega el efecto `n` del catálogo (en `pos`; −1: al final).
    fn agregar(mut self: Pin<&mut Self>, n: i32, pos: i32) {
        let master = *self.master();
        estado::con(|e| {
            let k = cadena_de(e, master);
            if !master && k.is_none() {
                e.avisar("Elige una pista para agregarle efectos");
                return;
            }
            e.agregar_efecto(k, n.max(0) as usize, (pos >= 0).then_some(pos as usize));
        });
        self.as_mut().rust_mut().ultimo = None;
    }

    fn todos_los_plugins(self: Pin<&mut Self>, si: bool) {
        nucleo::efectos::TODOS_LOS_PLUGINS.store(si, std::sync::atomic::Ordering::Relaxed);
        self.leer_catalogo();
    }

    /// El catálogo (efectos de QUANTUM por categoría y plugins), sin las herramientas ni los
    /// instrumentos: «índice, nombre, categoría, detalle».
    fn leer_catalogo(mut self: Pin<&mut Self>) {
        let v: Vec<serde_json::Value> = nucleo::efectos::Efecto::todos()
            .iter()
            .enumerate()
            .filter(|(_, ef)| !matches!(ef, nucleo::efectos::Efecto::Herramienta(_)) && !ef.es_instrumento())
            .map(|(n, ef)| {
                let cat = match ef {
                    nucleo::efectos::Efecto::Interno(k) => nucleo::efectos::categoria(*k).to_string(),
                    nucleo::efectos::Efecto::Herramienta(_) => "Plugins".to_string(),
                    _ => nucleo::efectos::grupo_plugin(ef),
                };
                // Los plugins sin la marca ni la variante de canales en el nombre.
                let nombre = match ef {
                    nucleo::efectos::Efecto::Interno(_) | nucleo::efectos::Efecto::Herramienta(_) => ef.nombre(),
                    _ => nucleo::efectos::nombre_base(&ef.nombre()),
                };
                let formato = match ef {
                    nucleo::efectos::Efecto::Vst3(_) => "VST3",
                    nucleo::efectos::Efecto::Vst2(_) => "VST2",
                    nucleo::efectos::Efecto::Lv2(_) => "LV2",
                    _ => "QUANTUM",
                };
                json!({ "n": n, "nombre": nombre, "categoria": cat, "detalle": ef.detalle_corto(), "descripcion": ef.descripcion(), "formato": formato })
            })
            .collect();
        self.as_mut().set_catalogo(QString::from(&json!(v).to_string()));
    }
}
