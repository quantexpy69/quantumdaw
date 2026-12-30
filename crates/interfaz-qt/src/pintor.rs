//! El pintor de QUANTUM desde Rust: anota en la lista de una vista (`lienzo.h`) lo que
//! hay que dibujar (rellenos, bordes, círculos, polígonos, texto e imágenes).
//! Los colores son `0xAARRGGBB`.

#[cxx::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("interfaz-qt/src/pintor.h");
        /// Lo que una vista manda a dibujar (`lienzo.h`): se dibuja después, en varios hilos.
        type Lista;
        fn pintor_suave(p: Pin<&mut Lista>, suave: bool);
        fn pintor_guardar(p: Pin<&mut Lista>);
        fn pintor_restaurar(p: Pin<&mut Lista>);
        fn pintor_recortar(p: Pin<&mut Lista>, x: f64, y: f64, w: f64, h: f64);
        /// La zona que hay que repintar: x0, y0, x1, y1.
        fn pintor_zona(p: Pin<&mut Lista>, zona: &mut [f64; 4]);
        /// Antes de crear la aplicación y con ella creada (la letra y el foco de los campos).
        fn preparar_app(letra: &'static [u8]);
        fn pintor_rect(p: Pin<&mut Lista>, x: f64, y: f64, w: f64, h: f64, color: u32);
        fn pintor_rect_redondo(p: Pin<&mut Lista>, x: f64, y: f64, w: f64, h: f64, radio: f64, relleno: u32, borde: u32, grosor: f64);
        fn pintor_linea(p: Pin<&mut Lista>, x1: f64, y1: f64, x2: f64, y2: f64, color: u32, grosor: f64);
        fn pintor_circulo(p: Pin<&mut Lista>, cx: f64, cy: f64, r: f64, relleno: u32, borde: u32, grosor: f64);
        fn pintor_arco(p: Pin<&mut Lista>, cx: f64, cy: f64, r: f64, desde: f64, largo: f64, color: u32, grosor: f64);
        fn pintor_poligono(p: Pin<&mut Lista>, xy: &[f64], relleno: u32);
        fn pintor_polilinea(p: Pin<&mut Lista>, xy: &[f64], color: u32, grosor: f64);
        fn pintor_texto(p: Pin<&mut Lista>, x: f64, y: f64, w: f64, h: f64, texto: &str, color: u32, tamano: f64, peso: i32, alineacion: i32);
        fn pintor_ancho_texto(p: Pin<&mut Lista>, texto: &str, tamano: f64, peso: i32) -> f64;
        fn pintor_imagen_archivo(p: Pin<&mut Lista>, x: f64, y: f64, w: f64, h: f64, ruta: &str) -> bool;
        fn pintor_imagen(p: Pin<&mut Lista>, x: f64, y: f64, w: f64, h: f64, argb: &[u8], ancho: i32, alto: i32);
    }
}

use core::pin::Pin;
pub use ffi::Lista;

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

/// Con la aplicación ya creada: carga la letra Rubik (va dentro del programa) y hace que los campos
/// de texto suelten el teclado al hacer clic en otro lado, con Enter o con Escape.
pub fn preparar_app() {
    ffi::preparar_app(include_bytes!("../../../assets/fonts/rubik/Rubik-Variable.ttf"));
}

/// El pintor y la zona que se repinta (x0, y0, x1, y1): lo que cae afuera no se dibuja, así repintar
/// un pedazo (los medidores, la punta de la onda que se graba) cuesta poco.
pub struct Pintor<'a>(Pin<&'a mut Lista>, [f64; 4]);

impl<'a> Pintor<'a> {
    /// # Safety
    /// `p` tiene que ser el pintor válido que Qt le pasa a `paint`.
    pub unsafe fn de(p: *mut Lista) -> Option<Self> {
        unsafe { p.as_mut() }.map(|p| {
            let mut p = unsafe { Pin::new_unchecked(p) };
            let mut zona = [0.0; 4];
            ffi::pintor_zona(p.as_mut(), &mut zona);
            Pintor(p, zona)
        })
    }
    /// La zona que se repinta: x0, y0, x1, y1.
    pub fn zona(&self) -> [f64; 4] {
        self.1
    }
    /// ¿Cae este rectángulo fuera de la zona (con 3 px de margen por los bordes suavizados)?
    fn fuera(&self, x: f64, y: f64, w: f64, h: f64) -> bool {
        let [x0, y0, x1, y1] = self.1;
        x > x1 + 3.0 || y > y1 + 3.0 || x + w < x0 - 3.0 || y + h < y0 - 3.0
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
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: u32) {
        if self.fuera(x, y, w, h) {
            return;
        }
        ffi::pintor_rect(self.0.as_mut(), x, y, w, h, color);
    }
    pub fn redondo(&mut self, x: f64, y: f64, w: f64, h: f64, radio: f64, relleno: u32, borde: u32, grosor: f64) {
        if self.fuera(x, y, w, h) {
            return;
        }
        ffi::pintor_rect_redondo(self.0.as_mut(), x, y, w, h, radio, relleno, borde, grosor);
    }
    pub fn linea(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, color: u32, grosor: f64) {
        if self.fuera(x1.min(x2) - grosor, y1.min(y2) - grosor, (x1 - x2).abs() + 2.0 * grosor, (y1 - y2).abs() + 2.0 * grosor) {
            return;
        }
        ffi::pintor_linea(self.0.as_mut(), x1, y1, x2, y2, color, grosor);
    }
    pub fn circulo(&mut self, cx: f64, cy: f64, r: f64, relleno: u32, borde: u32, grosor: f64) {
        if self.fuera(cx - r - grosor, cy - r - grosor, 2.0 * (r + grosor), 2.0 * (r + grosor)) {
            return;
        }
        ffi::pintor_circulo(self.0.as_mut(), cx, cy, r, relleno, borde, grosor);
    }
    /// Arco en grados, desde las 3 y en el sentido de las agujas del reloj.
    pub fn arco(&mut self, cx: f64, cy: f64, r: f64, desde: f64, largo: f64, color: u32, grosor: f64) {
        if self.fuera(cx - r - grosor, cy - r - grosor, 2.0 * (r + grosor), 2.0 * (r + grosor)) {
            return;
        }
        ffi::pintor_arco(self.0.as_mut(), cx, cy, r, desde, largo, color, grosor);
    }
    pub fn poligono(&mut self, xy: &[f64], relleno: u32) {
        ffi::pintor_poligono(self.0.as_mut(), xy, relleno);
    }
    /// Lo que queda entre dos líneas con las mismas x enteras (una onda). Va en tramos de 128 px:
    /// cada cuadrito del lienzo dibuja solo los suyos.
    pub fn franja(&mut self, arriba: &[f64], abajo: &[f64], relleno: u32) {
        let n = (arriba.len() / 2).min(abajo.len() / 2);
        let mut i = 0;
        while i + 1 < n {
            // Hasta el próximo múltiplo de 128 (así el tramo es el mismo aunque cambie el comienzo).
            let tope = (arriba[2 * i] / 128.0).floor() * 128.0 + 128.0;
            let mut j = i + 1;
            while j + 1 < n && arriba[2 * j] < tope {
                j += 1;
            }
            let mut v = arriba[2 * i..=2 * j + 1].to_vec();
            for k in (i..=j).rev() {
                v.extend([abajo[2 * k], abajo[2 * k + 1]]);
            }
            self.poligono(&v, relleno);
            i = j;
        }
    }
    pub fn polilinea(&mut self, xy: &[f64], color: u32, grosor: f64) {
        ffi::pintor_polilinea(self.0.as_mut(), xy, color, grosor);
    }
    pub fn texto(&mut self, x: f64, y: f64, w: f64, h: f64, t: &str, color: u32, tamano: f64, peso: i32, alineacion: i32) {
        if self.fuera(x, y, w, h) {
            return;
        }
        ffi::pintor_texto(self.0.as_mut(), x, y, w, h, t, color, tamano, peso, alineacion);
    }
    pub fn ancho_texto(&mut self, t: &str, tamano: f64, peso: i32) -> f64 {
        ffi::pintor_ancho_texto(self.0.as_mut(), t, tamano, peso)
    }
    /// Una imagen de un archivo (con caché); devuelve si se pudo leer.
    pub fn imagen_archivo(&mut self, x: f64, y: f64, w: f64, h: f64, ruta: &str) -> bool {
        ffi::pintor_imagen_archivo(self.0.as_mut(), x, y, w, h, ruta)
    }
    /// Una imagen ARGB premultiplicada (4 bytes por píxel, en el orden de la memoria de Qt).
    pub fn imagen(&mut self, x: f64, y: f64, w: f64, h: f64, argb: &[u8], ancho: i32, alto: i32) {
        if self.fuera(x, y, w, h) {
            return;
        }
        ffi::pintor_imagen(self.0.as_mut(), x, y, w, h, argb, ancho, alto);
    }
}
