//! Editores gráficos de los efectos de QUANTUM (en su tarjeta de Dispositivos), pintados desde
//! Rust y vivos mientras suena:
//! - **EQ:** el analizador de espectro, la curva de cada banda y la total, y un nodo por banda que
//!   se arrastra (frecuencia y ganancia). Doble clic en un lugar vacío agrega una banda; doble
//!   clic o clic derecho en un nodo la borra; la rueda sobre un nodo cambia su ancho (Q).
//! - **Compresor:** la curva de entrada contra salida, el umbral que se arrastra (con la rueda, la
//!   relación) y la reducción de ganancia en vivo.
//! - **Todos los demás (también los plugins):** el espectro en vivo de lo que entra (gris) y de lo
//!   que sale (naranja), y debajo el historial de nivel. Encima, un dibujo de lo que hace según el
//!   efecto: los ecos del delay, la caída de la reverb, la onda de la modulación o la curva de la
//!   saturación.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qpainter.h");
        type QPainter = cxx_qt_lib::QPainter;
        include!("cxx-qt-lib/qrect.h");
        type QRect = cxx_qt_lib::QRect;
    }

    unsafe extern "C++Qt" {
        include!(<QtQuick/QQuickPaintedItem>);
        type QQuickPaintedItem = crate::arreglo::qobject::QQuickPaintedItem;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QQuickPaintedItem]
        #[qproperty(bool, master)]
        #[qproperty(i32, indice)]
        type EditorFx = super::EditorFxRust;

        #[cxx_override]
        unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter);
        #[inherit]
        fn update(self: Pin<&mut Self>, rect: &QRect);
        #[inherit]
        fn width(self: &Self) -> f64;
        #[inherit]
        fn height(self: &Self) -> f64;

        #[qinvokable]
        fn repintar(self: Pin<&mut Self>);
        /// Deja de pedir el espectro al efecto (cuando se cierra la vista).
        #[qinvokable]
        fn dejar(self: Pin<&mut Self>);
        #[qinvokable]
        fn presionar(self: Pin<&mut Self>, x: f64, y: f64, derecho: bool);
        #[qinvokable]
        fn arrastrar(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn soltar(self: Pin<&mut Self>);
        #[qinvokable]
        fn doble(self: Pin<&mut Self>, x: f64, y: f64);
        #[qinvokable]
        fn rueda(self: Pin<&mut Self>, x: f64, y: f64, dy: f64);
    }

    impl cxx_qt::Constructor<()> for EditorFx {}
}

impl cxx_qt::Constructor<()> for qobject::EditorFx {
    type BaseArguments = ();
    type InitializeArguments = ();
    type NewArguments = ();
    fn route_arguments(_: ()) -> ((), (), ()) {
        ((), (), ())
    }
    fn new(_: ()) -> EditorFxRust {
        EditorFxRust { elegida: -1, ..Default::default() }
    }
}

use crate::estado::{self, Estado};
use crate::pintor::{self as pt, Pintor, con_alfa};
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QPainter, QRect};
use engine::FxKind;
use engine::eq_pro::{self, BANDAS_EQ, POR_BANDA};
use nucleo::efectos::{COLORES_EQ, eq_hz, eq_x};
use std::sync::Arc;

const ACENTO: u32 = 0xFFF0862D;

#[derive(Default)]
pub struct EditorFxRust {
    master: bool,
    indice: i32,
    /// Banda elegida del EQ (o −1) y si se está arrastrando algo.
    elegida: i32,
    arrastrando: bool,
}

/// Qué editor gráfico tiene un efecto («eq», «din» o ninguno).
pub fn grafico(f: &engine::Fx) -> &'static str {
    if f.kind == FxKind::Externo {
        return "analizador";
    }
    match f.kind {
        FxKind::EqPro => "eq",
        FxKind::Compressor | FxKind::Opto => "din",
        FxKind::Delay => "eco",
        FxKind::Reverb | FxKind::SpacePro => "sala",
        FxKind::Chorus | FxKind::Flanger | FxKind::Phaser | FxKind::AutoPan | FxKind::AutoFiltro | FxKind::PuertaRitmica => "lfo",
        FxKind::Drive | FxKind::LoFi | FxKind::TapePro => "curva",
        _ => "analizador",
    }
}

/// El valor del parámetro cuyo nombre empieza con `nombre` (o `defecto`).
fn param(f: &engine::Fx, nombre: &str, defecto: f32) -> f32 {
    f.defs().iter().position(|d| d.0.starts_with(nombre)).and_then(|i| f.params.get(i)).map_or(defecto, |a| a.get())
}

fn color_banda(b: usize) -> u32 {
    let (r, g, bl) = COLORES_EQ[b % COLORES_EQ.len()];
    0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | bl as u32
}

impl qobject::EditorFx {
    fn fx(&self, e: &Estado) -> Option<Arc<engine::Fx>> {
        let k = if *self.master() { None } else { e.elegida.get() };
        e.cadena(k).get((*self.indice()).max(0) as usize).cloned()
    }

    fn repintar(mut self: Pin<&mut Self>) {
        self.as_mut().update(&QRect::default());
    }

    fn dejar(self: Pin<&mut Self>) {
        estado::con(|e| {
            if let Some(f) = self.fx(e) {
                f.mira.mirar(false);
            }
        });
    }

    /// Rango vertical del EQ (dB) según su escala.
    fn rango(p: &[f32]) -> f64 {
        match p.get(eq_pro::P_ESCALA).map_or(2, |v| v.round() as i32) {
            0 => 6.0,
            1 => 12.0,
            3 => 36.0,
            _ => 24.0,
        }
    }

    unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter) {
        let Some(mut p) = (unsafe { Pintor::de(painter) }) else { return };
        let (w, h) = (self.width(), self.height());
        estado::con(|e| {
            let Some(f) = self.fx(e) else { return };
            p.suave(false);
            p.rect(0.0, 0.0, w, h, 0xFF101012);
            match grafico(&f) {
                "eq" => self.pintar_eq(&mut p, &f, e.sr() as f32, w, h),
                "din" => self.pintar_din(&mut p, &f, w, h),
                g => {
                    f.mira.mirar(true);
                    self.pintar_analizador(&mut p, &f, e.sr() as f32, w, h);
                    self.pintar_dibujo(&mut p, &f, g, e.bpm.get() as f64, w, h);
                }
            }
            p.suave(false);
            p.redondo(0.5, 0.5, w - 1.0, h - 1.0, 3.0, 0, 0xFF46464B, 1.0);
        });
    }

    fn pintar_eq(&self, p: &mut Pintor, f: &engine::Fx, sr: f32, w: f64, h: f64) {
        let v = nucleo::efectos::valores_eq(f);
        let r = Self::rango(&v);
        let y_db = |db: f64| (r - db) / (2.0 * r) * h;
        let x_f = |hz: f32| eq_x(hz) as f64 * w;
        // Rejilla.
        for hz in [20.0f32, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0] {
            let x = x_f(hz).round();
            p.rect(x, 0.0, 1.0, h, 0x10FFFFFF);
            p.texto(x + 2.0, h - 13.0, 30.0, 12.0, &if hz >= 1000.0 { format!("{}k", hz / 1000.0) } else { format!("{hz}") }, 0xFF6A6A6A, 9.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        }
        for k in [-2.0, -1.0, 0.0, 1.0, 2.0] {
            let db = r / 2.0 * k;
            let y = y_db(db).round();
            p.rect(0.0, y, w, 1.0, if k == 0.0 { 0x24FFFFFF } else { 0x0EFFFFFF });
            if k != 0.0 {
                p.texto(3.0, y - 12.0, 30.0, 12.0, &format!("{db:+.0}"), 0xFF6A6A6A, 9.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
            }
        }
        // Analizador de espectro (después del EQ): un relleno tenue que se mueve.
        if !f.espectro.is_empty() {
            let n = f.espectro.len();
            let mut pts = vec![0.0, h];
            for (b, a) in f.espectro.iter().enumerate() {
                let hz = 20.0 * 1000f32.powf((b as f32 + 0.5) / n as f32);
                let val = (a.get().clamp(-90.0, 0.0) as f64 + 90.0) / 90.0;
                pts.extend([x_f(hz), h - val * h * 0.9]);
            }
            pts.extend([w, h]);
            p.suave(true);
            p.poligono(&pts, 0x2E6E9BF2);
        }
        // Curva de cada banda (fina, de su color) y la total (blanca, rellena).
        let pasos = (w as usize / 2).max(60);
        let hz_de = |i: usize| eq_hz(i as f32 / pasos as f32);
        p.suave(true);
        for b in 0..BANDAS_EQ {
            if v[b * POR_BANDA] < 0.5 {
                continue;
            }
            let pts: Vec<f64> = (0..=pasos).flat_map(|i| {
                let hz = hz_de(i);
                [x_f(hz), y_db(eq_pro::respuesta_banda(&v, b, hz, sr) as f64)]
            }).collect();
            p.polilinea(&pts, con_alfa(color_banda(b), if self.rust().elegida == b as i32 { 0.9 } else { 0.45 }), 1.2);
        }
        let mut total: Vec<f64> = (0..=pasos).flat_map(|i| {
            let hz = hz_de(i);
            [x_f(hz), y_db(eq_pro::respuesta(&v, hz, sr) as f64).clamp(0.0, h)]
        }).collect();
        let linea = total.clone();
        total.extend([w, y_db(0.0), 0.0, y_db(0.0)]);
        p.poligono(&total, 0x22F0862D);
        p.polilinea(&linea, 0xFFF4F4F4, 2.0);
        // Nodos.
        for b in 0..BANDAS_EQ {
            let k = b * POR_BANDA;
            if v[k] < 0.5 {
                continue;
            }
            let banda = eq_pro::banda(&v, b);
            let x = x_f(banda.freq);
            let y = if banda.tipo.usa_ganancia() { y_db(banda.gain as f64) } else { y_db(0.0) };
            let elegida = self.rust().elegida == b as i32;
            p.circulo(x, y, if elegida { 8.0 } else { 6.5 }, color_banda(b), if elegida { 0xFFFFFFFF } else { 0xFF000000 }, 1.5);
            p.texto(x - 6.0, y - 6.0, 12.0, 12.0, &format!("{}", b + 1), 0xFF141414, 9.0, pt::FUERTE, pt::CENTRO);
            if elegida {
                let t = format!("{} · {:+.1} dB · Q {:.2}", nucleo::efectos::texto_hz(banda.freq), banda.gain, banda.q);
                p.texto((x + 10.0).min(w - 150.0), (y - 22.0).max(2.0), 150.0, 14.0, &t, 0xFFFFFFFF, 10.0, pt::MEDIO, pt::IZQ | pt::CENTRO_V);
            }
        }
        if !(0..BANDAS_EQ).any(|b| v[b * POR_BANDA] >= 0.5) {
            p.texto(0.0, 0.0, w, h, "Doble clic para agregar una banda", 0xFF8A8A8A, 11.0, pt::NORMAL, pt::CENTRO);
        }
    }

    /// El espectro de entrada (relleno gris) y de salida (línea naranja), y abajo el historial de
    /// nivel de entrada y salida.
    fn pintar_analizador(&self, p: &mut Pintor, f: &engine::Fx, sr: f32, w: f64, h: f64) {
        let alto = (h * 0.72).max(40.0);
        let x_f = |hz: f32| eq_x(hz) as f64 * w;
        p.suave(false);
        for hz in [50.0f32, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0] {
            let x = x_f(hz).round();
            p.rect(x, 0.0, 1.0, alto, 0x0EFFFFFF);
            p.texto(x + 2.0, alto - 13.0, 30.0, 12.0, &if hz >= 1000.0 { format!("{}k", hz / 1000.0) } else { format!("{hz}") }, 0xFF5A5A60, 9.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        }
        for db in [-12.0, -24.0, -36.0, -48.0, -60.0] {
            let y = (alto * (-db / 72.0)).round();
            p.rect(0.0, y, w, 1.0, 0x0AFFFFFF);
        }
        let y_db = |db: f32| alto * (-(db.clamp(-72.0, 0.0)) as f64 / 72.0);
        if let Some((ent, sal)) = f.mira.espectros(96, sr) {
            let n = ent.len();
            let hz = |b: usize| 20.0 * 1000f32.powf((b as f32 + 0.5) / n as f32);
            let mut rel = vec![0.0, alto];
            rel.extend((0..n).flat_map(|b| [x_f(hz(b)), y_db(ent[b])]));
            rel.extend([w, alto]);
            p.suave(true);
            p.poligono(&rel, 0x30A0A0A8);
            let linea: Vec<f64> = (0..n).flat_map(|b| [x_f(hz(b)), y_db(sal[b])]).collect();
            p.polilinea(&linea, ACENTO, 1.6);
        }
        // Historial de nivel: entrada gris, salida naranja (de izquierda a derecha, lo último a la derecha).
        let (y0, hh) = (alto + 4.0, h - alto - 6.0);
        if hh > 8.0 {
            let v = &f.vivo;
            let n = v.entrada.len();
            let pos = v.pos.load(std::sync::atomic::Ordering::Relaxed);
            let alto_de = |x: f32| (((20.0 * x.max(1e-5).log10()).clamp(-60.0, 0.0) + 60.0) / 60.0) as f64 * hh;
            p.suave(false);
            p.rect(0.0, y0, w, hh, 0xFF0C0C0E);
            let paso = w / n as f64;
            for i in 0..n {
                let k = (pos + i) % n;
                let (a, b) = (alto_de(v.entrada[k].get()), alto_de(v.salida[k].get()));
                p.rect(i as f64 * paso, y0 + hh - a, paso.max(1.0), a, 0x40A0A0A8);
                p.rect(i as f64 * paso, y0 + hh - b, paso.max(1.0), 1.5, ACENTO);
            }
            p.texto(4.0, y0 + 2.0, 120.0, 11.0, "Nivel: entrada / salida", 0xFF6A6A70, 8.5, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        }
    }

    /// Lo que hace el efecto, dibujado con sus parámetros (encima del analizador).
    fn pintar_dibujo(&self, p: &mut Pintor, f: &engine::Fx, g: &str, bpm: f64, w: f64, h: f64) {
        let alto = (h * 0.72).max(40.0);
        let (cx, cy, cw, ch) = (w * 0.56, 8.0, w * 0.42, alto * 0.5);
        let caja = |p: &mut Pintor, titulo: &str| {
            p.suave(true);
            p.redondo(cx, cy, cw, ch, 3.0, 0xC0141416, 0xFF3A3A40, 1.0);
            p.texto(cx + 6.0, cy + 2.0, cw - 12.0, 12.0, titulo, 0xFF9A9AA0, 9.0, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        };
        let (ix, iy, iw, ih) = (cx + 8.0, cy + 16.0, cw - 16.0, ch - 22.0);
        match g {
            "eco" => {
                caja(p, "Ecos");
                let fb = param(f, "Feedback", 0.35).clamp(0.0, 0.95) as f64;
                let tiempo = if param(f, "Sincronía", 0.0) >= 0.5 {
                    let div = [1.0, 0.5, 0.25, 0.125, 1.0 / 3.0, 0.75][(param(f, "División", 2.0) as usize).min(5)];
                    60.0 / bpm * 4.0 * div * 1000.0
                } else {
                    param(f, "Tiempo", 375.0) as f64
                };
                let total = (tiempo * 8.0).max(1.0);
                let ping = param(f, "Ping-pong", 0.0) >= 0.5;
                p.suave(false);
                p.rect(ix, iy + ih - 1.0, iw, 1.0, 0x30FFFFFF);
                let mut a = 1.0;
                for k in 0..9 {
                    let x = ix + (k as f64 * tiempo / total) * iw;
                    if x > ix + iw {
                        break;
                    }
                    let alto_b = ih * a;
                    let c = if k == 0 { 0xFFE4E4E4 } else if ping && k % 2 == 0 { 0xFF6E9BF2 } else { ACENTO };
                    p.rect(x, iy + ih - alto_b, 3.0, alto_b, c);
                    a *= fb;
                }
                p.texto(ix, iy, iw, 12.0, &format!("{tiempo:.0} ms · {:.0}%", fb * 100.0), 0xFFB8B8BE, 9.0, pt::NORMAL, pt::DER | pt::CENTRO_V);
            }
            "sala" => {
                caja(p, "Caída de la sala");
                let tam = param(f, "Tamaño", 0.6) as f64;
                let pre = param(f, "Pre-delay", 10.0) as f64;
                let amort = param(f, "Amortiguación", 0.4) as f64;
                let largo = 0.3 + tam * 4.0;
                let x_pre = ix + (pre / 1000.0 / (largo + 0.2)).min(0.4) * iw;
                p.suave(true);
                let mut pts = vec![ix, iy + ih, x_pre, iy + ih, x_pre, iy];
                for i in 0..=40 {
                    let t = i as f64 / 40.0;
                    pts.extend([x_pre + t * (ix + iw - x_pre), iy + ih - ih * (-t * (3.0 + amort * 4.0) / (0.5 + tam)).exp()]);
                }
                pts.extend([ix + iw, iy + ih]);
                p.poligono(&pts, con_alfa(ACENTO, 0.35));
                p.texto(ix, iy, iw, 12.0, &format!("≈{largo:.1} s"), 0xFFB8B8BE, 9.0, pt::NORMAL, pt::DER | pt::CENTRO_V);
            }
            "lfo" => {
                caja(p, "Modulación");
                let prof = param(f, "Profundidad", 0.7).clamp(0.05, 1.0) as f64;
                let vel = param(f, "Velocidad", 1.0).max(0.05) as f64;
                let ciclos = (vel.clamp(0.25, 8.0) * 1.5).clamp(1.0, 6.0);
                let cuadrada = f.kind == FxKind::PuertaRitmica || (f.kind == FxKind::AutoPan && param(f, "Forma", 0.0) >= 1.5);
                let pts: Vec<f64> = (0..=120).flat_map(|i| {
                    let t = i as f64 / 120.0;
                    let mut v = (t * ciclos * std::f64::consts::TAU).sin();
                    if cuadrada {
                        v = v.signum();
                    }
                    [ix + t * iw, iy + ih / 2.0 - v * prof * ih / 2.0]
                }).collect();
                p.suave(true);
                p.linea(ix, iy + ih / 2.0, ix + iw, iy + ih / 2.0, 0x30FFFFFF, 1.0);
                p.polilinea(&pts, ACENTO, 1.8);
            }
            "curva" => {
                caja(p, "Saturación");
                let drive = match f.kind {
                    FxKind::LoFi => 1.0 + (16.0 - param(f, "Bits", 8.0) as f64).max(0.0) * 0.4,
                    _ => 10f64.powf(param(f, "Drive", 12.0) as f64 / 20.0),
                };
                let bits = if f.kind == FxKind::LoFi { param(f, "Bits", 8.0) as f64 } else { 0.0 };
                let lado = ih.min(iw);
                let (ox, oy) = (ix + (iw - lado) / 2.0, iy);
                p.suave(false);
                p.rect(ox, oy + lado / 2.0, lado, 1.0, 0x20FFFFFF);
                p.rect(ox + lado / 2.0, oy, 1.0, lado, 0x20FFFFFF);
                let pts: Vec<f64> = (0..=100).flat_map(|i| {
                    let x = i as f64 / 50.0 - 1.0;
                    let mut y = (x * drive).tanh() / drive.tanh();
                    if bits > 0.0 {
                        let q = 2f64.powf(bits - 1.0);
                        y = (x * q).round() / q;
                    }
                    [ox + (x + 1.0) / 2.0 * lado, oy + lado / 2.0 - y * lado / 2.0]
                }).collect();
                p.suave(true);
                p.polilinea(&pts, ACENTO, 1.8);
            }
            _ => {}
        }
    }

    fn pintar_din(&self, p: &mut Pintor, f: &engine::Fx, w: f64, h: f64) {
        // Cuadrado de −60 a 0 dB: entrada (x) contra salida (y).
        let lado = (h - 8.0).min(w - 40.0);
        let (ox, oy) = (6.0, 4.0);
        let x_db = |db: f64| ox + (db + 60.0) / 60.0 * lado;
        let y_db = |db: f64| oy + lado - (db + 60.0) / 60.0 * lado;
        for db in [-48.0, -36.0, -24.0, -12.0] {
            p.rect(x_db(db).round(), oy, 1.0, lado, 0x10FFFFFF);
            p.rect(ox, y_db(db).round(), lado, 1.0, 0x10FFFFFF);
        }
        p.suave(true);
        p.linea(x_db(-60.0), y_db(-60.0), x_db(0.0), y_db(0.0), 0x30FFFFFF, 1.0);
        let pts: Vec<f64> = (0..=120).flat_map(|i| {
            let ent = -60.0 + i as f32 * 0.5;
            let sal = nucleo::efectos::din_salida(f, ent).clamp(-60.0, 12.0);
            [x_db(ent as f64), y_db(sal as f64)]
        }).collect();
        p.polilinea(&pts, ACENTO, 2.0);
        // El umbral.
        let umbral = f.params.first().map_or(-18.0, |u| u.get()) as f64;
        p.linea(x_db(umbral), oy, x_db(umbral), oy + lado, 0x80FFFFFF, 1.0);
        p.circulo(x_db(umbral), y_db(nucleo::efectos::din_salida(f, umbral as f32) as f64), 5.5, 0xFFFFFFFF, 0xFF000000, 1.0);
        p.texto(ox + 4.0, oy + 2.0, lado - 8.0, 12.0, &format!("Umbral {umbral:.1} dB").replace('-', "−"), 0xFFE4E4E4, 9.5, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        if let Some(r) = f.params.get(1) {
            p.texto(ox + 4.0, oy + 14.0, lado - 8.0, 12.0, &format!("Relación {:.1}:1 (rueda)", r.get()), 0xFF9A9A9A, 9.5, pt::NORMAL, pt::IZQ | pt::CENTRO_V);
        }
        // Reducción de ganancia en vivo (barra naranja que baja desde arriba).
        let red = nucleo::efectos::reduccion(f).min(24.0) as f64;
        let gx = ox + lado + 10.0;
        p.suave(false);
        p.rect(gx, oy, 12.0, lado, 0xFF0B0B0B);
        p.rect(gx, oy, 12.0, lado * red / 24.0, ACENTO);
        p.texto(gx - 4.0, oy + lado - 12.0, 24.0, 12.0, "GR", 0xFF6A6A6A, 8.5, pt::NORMAL, pt::CENTRO);
    }

    /// La banda del EQ cerca de (x, y).
    fn banda_en(&self, f: &engine::Fx, x: f64, y: f64) -> Option<usize> {
        let v = nucleo::efectos::valores_eq(f);
        let r = Self::rango(&v);
        let (w, h) = (self.width(), self.height());
        (0..BANDAS_EQ).filter(|b| v[b * POR_BANDA] >= 0.5).find(|&b| {
            let banda = eq_pro::banda(&v, b);
            let bx = eq_x(banda.freq) as f64 * w;
            let by = if banda.tipo.usa_ganancia() { (r - banda.gain as f64) / (2.0 * r) * h } else { h / 2.0 };
            (bx - x).hypot(by - y) <= 10.0
        })
    }

    /// x, y de la vista → los valores de `eq_cambiar` (frecuencia 0..1 y la y en el rango de 24 dB).
    fn eq_xy(&self, f: &engine::Fx, x: f64, y: f64) -> (f32, f32) {
        let r = Self::rango(&nucleo::efectos::valores_eq(f));
        let db = r - y / self.height() * 2.0 * r;
        ((x / self.width()).clamp(0.0, 1.0) as f32, ((24.0 - db) / 48.0) as f32)
    }

    fn presionar(mut self: Pin<&mut Self>, x: f64, y: f64, derecho: bool) {
        let elegida = estado::con(|e| -> Option<i32> {
            let f = self.fx(e)?;
            match grafico(&f) {
                "eq" => {
                    let b = self.banda_en(&f, x, y);
                    e.paso(false);
                    if derecho {
                        if let Some(b) = b {
                            nucleo::efectos::eq_cambiar(&f, b as i32, "borrar", 0.0, 0.0);
                            e.cambios.set(true);
                        }
                        return Some(-1);
                    }
                    Some(b.map_or(-1, |b| b as i32))
                }
                "din" => {
                    e.paso(false);
                    Some(-2)
                }
                _ => None,
            }
        });
        if let Some(b) = elegida {
            self.as_mut().rust_mut().elegida = if b == -2 { -1 } else { b };
            self.as_mut().rust_mut().arrastrando = b >= 0 || b == -2;
            if b == -2 {
                self.as_mut().arrastrar(x, y);
            }
        }
        self.as_mut().repintar();
    }

    fn arrastrar(mut self: Pin<&mut Self>, x: f64, y: f64) {
        if !self.rust().arrastrando {
            return;
        }
        let b = self.rust().elegida;
        estado::con(|e| {
            let Some(f) = self.fx(e) else { return };
            match grafico(&f) {
                "eq" if b >= 0 => {
                    let (a, c) = self.eq_xy(&f, x, y);
                    nucleo::efectos::eq_cambiar(&f, b, "mover", a, c);
                }
                "din" => {
                    // El umbral sigue al mouse (entrada −60..0 dB).
                    let lado = (self.height() - 8.0).min(self.width() - 40.0);
                    let db = ((x - 6.0) / lado * 60.0 - 60.0).clamp(-60.0, 0.0) as f32;
                    if let (Some(u), Some(&(_, min, max, _))) = (f.params.first(), f.defs().first()) {
                        u.set(db.clamp(min, max));
                    }
                }
                _ => {}
            }
            e.cambios.set(true);
        });
        self.as_mut().repintar();
    }

    fn soltar(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().arrastrando = false;
    }

    fn doble(mut self: Pin<&mut Self>, x: f64, y: f64) {
        let nueva = estado::con(|e| -> Option<i32> {
            let f = self.fx(e)?;
            if grafico(&f) != "eq" {
                return None;
            }
            e.paso(false);
            e.cambios.set(true);
            match self.banda_en(&f, x, y) {
                Some(b) => nucleo::efectos::eq_cambiar(&f, b as i32, "borrar", 0.0, 0.0),
                None => {
                    let (a, c) = self.eq_xy(&f, x, y);
                    nucleo::efectos::eq_cambiar(&f, -1, "agregar", a, c)
                }
            }
        });
        if let Some(b) = nueva {
            self.as_mut().rust_mut().elegida = b;
        }
        self.as_mut().repintar();
    }

    /// Rueda: en el EQ, el ancho (Q) de la banda bajo el mouse (o de la elegida); en el compresor,
    /// la relación.
    fn rueda(mut self: Pin<&mut Self>, x: f64, y: f64, dy: f64) {
        let elegida = self.rust().elegida;
        estado::con(|e| {
            let Some(f) = self.fx(e) else { return };
            e.paso(true);
            match grafico(&f) {
                "eq" => {
                    let b = self.banda_en(&f, x, y).map_or(elegida, |b| b as i32);
                    if b >= 0 {
                        nucleo::efectos::eq_cambiar(&f, b, "q", if dy > 0.0 { 1.12 } else { 1.0 / 1.12 }, 0.0);
                    }
                }
                "din" => {
                    if let (Some(r), Some(&(_, min, max, _))) = (f.params.get(1), f.defs().get(1)) {
                        r.set((r.get() + if dy > 0.0 { 0.5 } else { -0.5 }).clamp(min, max));
                    }
                }
                _ => {}
            }
            e.cambios.set(true);
        });
        self.as_mut().repintar();
    }
}
