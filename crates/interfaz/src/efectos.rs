//! Efectos: catálogo para agregar, escala de las perillas, valores escritos y gráficas.
use crate::{BandaEq, Dispositivo, Parametro, TipoEfecto};
use engine::eq_pro::{self, BANDAS_EQ, P_ANALIZADOR, P_AUTO, P_ESCALA, P_SOLO, POR_BANDA, Tipo};
use engine::{Fx, FxKind};
use slint::{ModelRc, SharedString, VecModel};
// Lo que no es de la interfaz está en el núcleo.
pub use nucleo::efectos::*;

/// El catálogo, con los plugins si ya se buscaron.
pub fn catalogo() -> Vec<Efecto> {
    nucleo::efectos::catalogo(crate::plugins::encontrados().is_some())
}

/// El valor escrito de un parámetro («+3.0 dB», «2.50 kHz»…).
pub fn texto(nombre: &str, v: f32, min: f32, max: f32) -> SharedString {
    nucleo::efectos::texto(nombre, v, min, max).into()
}

use std::sync::atomic::Ordering::Relaxed;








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
