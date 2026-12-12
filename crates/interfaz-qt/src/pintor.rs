//! El pintor de QUANTUM desde Rust: envuelve el QPainter de una vista de Qt Quick con lo que
//! hace falta para dibujar a mano (rellenos, bordes, círculos, polígonos, texto e imágenes).
//! Los colores son `0xAARRGGBB`.

#[cxx::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qpainter.h");
        type QPainter = cxx_qt_lib::QPainter;
        include!("interfaz-qt/src/pintor.h");
        fn pintor_suave(p: Pin<&mut QPainter>, suave: bool);
        fn pintor_guardar(p: Pin<&mut QPainter>);
        fn pintor_restaurar(p: Pin<&mut QPainter>);
        fn pintor_recortar(p: Pin<&mut QPainter>, x: f64, y: f64, w: f64, h: f64);
        fn pintor_mover(p: Pin<&mut QPainter>, dx: f64, dy: f64);
        fn pintor_rect(p: Pin<&mut QPainter>, x: f64, y: f64, w: f64, h: f64, color: u32);
        fn pintor_rect_redondo(p: Pin<&mut QPainter>, x: f64, y: f64, w: f64, h: f64, radio: f64, relleno: u32, borde: u32, grosor: f64);
        fn pintor_linea(p: Pin<&mut QPainter>, x1: f64, y1: f64, x2: f64, y2: f64, color: u32, grosor: f64);
        fn pintor_circulo(p: Pin<&mut QPainter>, cx: f64, cy: f64, r: f64, relleno: u32, borde: u32, grosor: f64);
        fn pintor_arco(p: Pin<&mut QPainter>, cx: f64, cy: f64, r: f64, desde: f64, largo: f64, color: u32, grosor: f64);
        fn pintor_poligono(p: Pin<&mut QPainter>, xy: &[f64], relleno: u32);
        fn pintor_polilinea(p: Pin<&mut QPainter>, xy: &[f64], color: u32, grosor: f64);
        fn pintor_texto(p: Pin<&mut QPainter>, x: f64, y: f64, w: f64, h: f64, texto: &str, color: u32, tamano: f64, peso: i32, alineacion: i32);
        fn pintor_ancho_texto(p: Pin<&mut QPainter>, texto: &str, tamano: f64, peso: i32) -> f64;
        fn pintor_imagen(p: Pin<&mut QPainter>, x: f64, y: f64, w: f64, h: f64, argb: &[u8], ancho: i32, alto: i32);
    }
}

use core::pin::Pin;
use cxx_qt_lib::QPainter;

/// Alineación del texto (las mismas banderas de Qt).
pub const IZQ: i32 = 0x1;
pub const DER: i32 = 0x2;
pub const CENTRO_H: i32 = 0x4;
pub const CENTRO_V: i32 = 0x80;
pub const CENTRO: i32 = CENTRO_H | CENTRO_V;

/// Peso de la letra.
pub const NORMAL: i32 = 400;
pub const MEDIO: i32 = 500;
pub const FUERTE: i32 = 600;

/// Un color con opacidad aparte (0..1).
pub fn con_alfa(c: u32, a: f64) -> u32 {
    ((a.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | (c & 0x00FF_FFFF)
}

/// Un color de la paleta de las pistas (0xRRGGBB) como opaco.
pub fn opaco(rgb: u32) -> u32 {
    0xFF00_0000 | (rgb & 0x00FF_FFFF)
}

/// Mezcla dos colores (t = 0: `a`, t = 1: `b`), opaco.
pub fn mezcla(a: u32, b: u32, t: f64) -> u32 {
    let c = |s: u32| ((a >> s & 0xFF) as f64 * (1.0 - t) + (b >> s & 0xFF) as f64 * t).round() as u32;
    0xFF00_0000 | c(16) << 16 | c(8) << 8 | c(0)
}

pub struct Pintor<'a>(Pin<&'a mut QPainter>);

impl<'a> Pintor<'a> {
    /// # Safety
    /// `p` tiene que ser el pintor válido que Qt le pasa a `paint`.
    pub unsafe fn de(p: *mut QPainter) -> Option<Self> {
        unsafe { p.as_mut() }.map(|p| Pintor(unsafe { Pin::new_unchecked(p) }))
    }
    pub fn suave(&mut self, s: bool) {
        ffi::pintor_suave(self.0.as_mut(), s);
    }
    pub fn guardar(&mut self) {
        ffi::pintor_guardar(self.0.as_mut());
    }
    pub fn restaurar(&mut self) {
        ffi::pintor_restaurar(self.0.as_mut());
    }
    pub fn recortar(&mut self, x: f64, y: f64, w: f64, h: f64) {
        ffi::pintor_recortar(self.0.as_mut(), x, y, w, h);
    }
    pub fn mover(&mut self, dx: f64, dy: f64) {
        ffi::pintor_mover(self.0.as_mut(), dx, dy);
    }
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: u32) {
        ffi::pintor_rect(self.0.as_mut(), x, y, w, h, color);
    }
    pub fn redondo(&mut self, x: f64, y: f64, w: f64, h: f64, radio: f64, relleno: u32, borde: u32, grosor: f64) {
        ffi::pintor_rect_redondo(self.0.as_mut(), x, y, w, h, radio, relleno, borde, grosor);
    }
    pub fn linea(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, color: u32, grosor: f64) {
        ffi::pintor_linea(self.0.as_mut(), x1, y1, x2, y2, color, grosor);
    }
    pub fn circulo(&mut self, cx: f64, cy: f64, r: f64, relleno: u32, borde: u32, grosor: f64) {
        ffi::pintor_circulo(self.0.as_mut(), cx, cy, r, relleno, borde, grosor);
    }
    /// Arco en grados, desde las 3 y en el sentido de las agujas del reloj.
    pub fn arco(&mut self, cx: f64, cy: f64, r: f64, desde: f64, largo: f64, color: u32, grosor: f64) {
        ffi::pintor_arco(self.0.as_mut(), cx, cy, r, desde, largo, color, grosor);
    }
    pub fn poligono(&mut self, xy: &[f64], relleno: u32) {
        ffi::pintor_poligono(self.0.as_mut(), xy, relleno);
    }
    pub fn polilinea(&mut self, xy: &[f64], color: u32, grosor: f64) {
        ffi::pintor_polilinea(self.0.as_mut(), xy, color, grosor);
    }
    pub fn texto(&mut self, x: f64, y: f64, w: f64, h: f64, t: &str, color: u32, tamano: f64, peso: i32, alineacion: i32) {
        ffi::pintor_texto(self.0.as_mut(), x, y, w, h, t, color, tamano, peso, alineacion);
    }
    pub fn ancho_texto(&mut self, t: &str, tamano: f64, peso: i32) -> f64 {
        ffi::pintor_ancho_texto(self.0.as_mut(), t, tamano, peso)
    }
    /// Una imagen ARGB premultiplicada (4 bytes por píxel, en el orden de la memoria de Qt).
    pub fn imagen(&mut self, x: f64, y: f64, w: f64, h: f64, argb: &[u8], ancho: i32, alto: i32) {
        ffi::pintor_imagen(self.0.as_mut(), x, y, w, h, argb, ancho, alto);
    }
}
