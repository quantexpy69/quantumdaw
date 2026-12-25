//! Botones redondos de las pistas (grabar, efectos, escucha de la entrada, automatización, mute y
//! solo), cada uno con su ícono dibujado y su color propio. Apagado: círculo oscuro con un anillo
//! y el ícono del color de su función. Encendido: lleno de ese color con el ícono oscuro encima.
use crate::pintor::{Pintor, con_alfa};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Funcion {
    Grabar,
    Efectos,
    Entrada,
    Automatizacion,
    Mute,
    Solo,
}

impl Funcion {
    pub fn color(self) -> u32 {
        match self {
            Self::Grabar => 0xFFED423D,
            Self::Efectos => 0xFF33C7B8,
            Self::Entrada => 0xFF4DA8FF,
            Self::Automatizacion => 0xFFA87AFF,
            Self::Mute => 0xFFFF9E21,
            Self::Solo => 0xFFFFDB33,
        }
    }
    pub fn ayuda(self) -> &'static str {
        match self {
            Self::Grabar => "Armar para grabar",
            Self::Efectos => "Efectos de la pista",
            Self::Entrada => "Escuchar la entrada",
            Self::Automatizacion => "Ver la automatización",
            Self::Mute => "Silenciar",
            Self::Solo => "Solo",
        }
    }
}

pub fn redondo(p: &mut Pintor, cx: f64, cy: f64, r: f64, f: Funcion, encendido: bool) {
    let c = f.color();
    p.suave(true);
    p.circulo(cx, cy + 1.0, r, 0x73000000, 0, 0.0);
    let tinta = if encendido {
        p.circulo(cx, cy, r, c, 0x47FFFFFF, 1.0);
        0xEB121214
    } else {
        p.circulo(cx, cy, r, 0xFF2B2B2E, con_alfa(c, 0.55), 1.2);
        con_alfa(c, 0.92)
    };
    icono(p, cx, cy, r * 0.55, f, tinta);
}

/// Botón cuadrado (el del mixer): apagado, todos del mismo gris con el ícono claro; encendido, lleno
/// del color de su función con el ícono oscuro.
pub fn cuadrado(p: &mut Pintor, x: f64, y: f64, w: f64, h: f64, f: Funcion, encendido: bool) {
    p.suave(true);
    let tinta = if encendido {
        p.redondo(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 2.0, f.color(), 0x40FFFFFF, 1.0);
        0xEB121214
    } else {
        p.redondo(x + 0.5, y + 0.5, w - 1.0, h - 1.0, 2.0, 0xFF2C2C30, 0xFF48484E, 1.0);
        0xFFB8B8BE
    };
    icono(p, x + w / 2.0, y + h / 2.0, h.min(w) * 0.34, f, tinta);
}

fn icono(p: &mut Pintor, cx: f64, cy: f64, s: f64, f: Funcion, t: u32) {
    let g = (s * 0.22).max(1.2);
    match f {
        Funcion::Grabar => p.circulo(cx, cy, s * 0.62, t, 0, 0.0),
        Funcion::Efectos => {
            for (i, alto) in [0.55, 1.0, 0.75].iter().enumerate() {
                let x = cx + (i as f64 - 1.0) * s * 0.62;
                p.linea(x, cy + s * 0.7, x, cy + s * 0.7 - s * 1.4 * alto, t, g);
            }
        }
        Funcion::Entrada => {
            p.arco(cx + s * 0.15, cy, s * 0.7, -90.0, 180.0, t, g);
            p.polilinea(&[cx - s * 0.95, cy, cx + s * 0.2, cy], t, g);
            p.polilinea(&[cx - s * 0.15, cy - s * 0.38, cx + s * 0.2, cy, cx - s * 0.15, cy + s * 0.38], t, g);
        }
        Funcion::Automatizacion => {
            let mut v = Vec::with_capacity(24);
            for i in 0..=10 {
                let u = i as f64 / 10.0;
                // Curva suave de abajo a la izquierda a arriba a la derecha.
                let y = 0.5 - 1.05 * (u * u * (3.0 - 2.0 * u));
                v.extend([cx + s * (-0.9 + 1.8 * u), cy + s * y]);
            }
            p.polilinea(&v, t, g);
            p.circulo(cx - s * 0.9, cy + s * 0.5, s * 0.2, t, 0, 0.0);
            p.circulo(cx + s * 0.9, cy - s * 0.55, s * 0.2, t, 0, 0.0);
        }
        Funcion::Mute => {
            let x = cx - s * 0.3;
            p.poligono(&[x - s * 0.6, cy - s * 0.28, x - s * 0.3, cy - s * 0.28, x + s * 0.15, cy - s * 0.7, x + s * 0.15, cy + s * 0.7, x - s * 0.3, cy + s * 0.28, x - s * 0.6, cy + s * 0.28], t);
            p.linea(cx + s * 0.35, cy - s * 0.35, cx + s * 0.95, cy + s * 0.35, t, g);
            p.linea(cx + s * 0.95, cy - s * 0.35, cx + s * 0.35, cy + s * 0.35, t, g);
        }
        Funcion::Solo => {
            p.arco(cx, cy + s * 0.15, s * 0.78, 180.0, 180.0, t, g);
            for lado in [-1.0, 1.0] {
                let x = cx + lado * s * 0.78;
                p.redondo(x - s * 0.28, cy + s * 0.05, s * 0.56, s * 0.72, s * 0.15, t, 0, 0.0);
            }
        }
    }
}
