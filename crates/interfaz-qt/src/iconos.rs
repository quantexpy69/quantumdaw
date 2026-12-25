//! Íconos de las pistas (batería, guitarra, voz…), dibujados a mano con el pintor: se reconocen de
//! un vistazo en la cabecera. Las claves son las mismas que guarda la canción (`Pista::icono`).
use crate::pintor::Pintor;

pub const ICONOS: [(&str, &str); 10] = [
    ("bateria", "Batería"),
    ("percusion", "Percusión"),
    ("bajo", "Bajo"),
    ("guitarra", "Guitarra"),
    ("teclado", "Teclado / piano"),
    ("sinte", "Sintetizador"),
    ("voz", "Voz"),
    ("cuerdas", "Cuerdas"),
    ("vientos", "Vientos"),
    ("fx", "Efectos / ambiente"),
];

/// El ícono de una pista sin uno elegido: según su tipo.
pub fn por_defecto(p: &nucleo::pista::Pista) -> &'static str {
    match p.tipo {
        nucleo::pista::TipoPista::Instrumento => "teclado",
        _ if p.bus => "fx",
        _ => "onda",
    }
}

/// Dibuja el ícono `clave` en un cuadrado de lado `t` con esquina en (x, y), en el color `c`.
pub fn dibujar(p: &mut Pintor, clave: &str, x: f64, y: f64, t: f64, c: u32) {
    let (cx, cy, s) = (x + t / 2.0, y + t / 2.0, t / 2.0);
    let g = (t * 0.09).max(1.2);
    p.suave(true);
    match clave {
        "bateria" => {
            // Un tambor visto de costado y dos palillos.
            p.redondo(cx - s * 0.7, cy - s * 0.1, s * 1.4, s * 0.75, s * 0.15, 0, c, g);
            p.linea(cx - s * 0.7, cy + s * 0.15, cx + s * 0.7, cy + s * 0.15, c, g * 0.7);
            p.linea(cx - s * 0.55, cy - s * 0.75, cx - s * 0.05, cy - s * 0.2, c, g);
            p.linea(cx + s * 0.55, cy - s * 0.75, cx + s * 0.05, cy - s * 0.2, c, g);
        }
        "percusion" => {
            // Dos congas.
            for (dx, alto) in [(-0.35, 0.85), (0.35, 0.7)] {
                let bx = cx + s * dx;
                p.poligono(&[bx - s * 0.28, cy - s * alto * 0.6, bx + s * 0.28, cy - s * alto * 0.6, bx + s * 0.18, cy + s * 0.75, bx - s * 0.18, cy + s * 0.75], c);
            }
        }
        "bajo" | "guitarra" => {
            // Cuerpo, mástil y clavijero (el bajo, más largo y fino).
            let largo = if clave == "bajo" { 0.95 } else { 0.75 };
            p.circulo(cx - s * 0.25, cy + s * 0.35, s * 0.42, c, 0, 0.0);
            p.circulo(cx - s * 0.05, cy + s * 0.02, s * 0.3, c, 0, 0.0);
            p.linea(cx - s * 0.05, cy, cx + s * largo * 0.85, cy - s * largo, c, g * 1.3);
            p.redondo(cx + s * largo * 0.75, cy - s * largo - s * 0.18, s * 0.3, s * 0.22, s * 0.05, c, 0, 0.0);
            p.circulo(cx - s * 0.2, cy + s * 0.3, s * 0.1, 0xFF141414, 0, 0.0);
        }
        "teclado" => {
            p.redondo(cx - s * 0.85, cy - s * 0.5, s * 1.7, s * 1.0, s * 0.12, 0, c, g);
            for i in 1..5 {
                let kx = cx - s * 0.85 + i as f64 * s * 0.34;
                p.linea(kx, cy - s * 0.5, kx, cy + s * 0.5, c, g * 0.6);
            }
            for i in [1, 2, 4] {
                let kx = cx - s * 0.85 + i as f64 * s * 0.34;
                p.rect(kx - s * 0.08, cy - s * 0.5, s * 0.16, s * 0.55, c);
            }
        }
        "sinte" => {
            // Una onda y dos perillas.
            let mut v = vec![];
            for i in 0..=16 {
                let u = i as f64 / 16.0;
                v.extend([cx - s * 0.8 + u * s * 1.6, cy - s * 0.25 + (u * std::f64::consts::TAU).sin() * s * 0.32]);
            }
            p.polilinea(&v, c, g);
            p.circulo(cx - s * 0.4, cy + s * 0.55, s * 0.16, c, 0, 0.0);
            p.circulo(cx + s * 0.4, cy + s * 0.55, s * 0.16, c, 0, 0.0);
        }
        "voz" => {
            // Micrófono.
            p.redondo(cx - s * 0.25, cy - s * 0.85, s * 0.5, s * 0.95, s * 0.25, c, 0, 0.0);
            p.arco(cx, cy - s * 0.05, s * 0.45, 0.0, 180.0, c, g);
            p.linea(cx, cy + s * 0.4, cx, cy + s * 0.75, c, g);
            p.linea(cx - s * 0.3, cy + s * 0.75, cx + s * 0.3, cy + s * 0.75, c, g);
        }
        "cuerdas" => {
            // Violín: cuerpo en ocho y el arco.
            p.circulo(cx - s * 0.1, cy + s * 0.35, s * 0.35, c, 0, 0.0);
            p.circulo(cx - s * 0.1, cy - s * 0.15, s * 0.27, c, 0, 0.0);
            p.linea(cx - s * 0.1, cy - s * 0.4, cx - s * 0.1, cy - s * 0.9, c, g);
            p.linea(cx - s * 0.75, cy + s * 0.65, cx + s * 0.75, cy - s * 0.55, c, g * 0.8);
        }
        "vientos" => {
            // Trompeta.
            p.linea(cx - s * 0.85, cy, cx + s * 0.25, cy, c, g * 1.4);
            p.poligono(&[cx + s * 0.2, cy - s * 0.12, cx + s * 0.85, cy - s * 0.5, cx + s * 0.85, cy + s * 0.5, cx + s * 0.2, cy + s * 0.12], c);
            for dx in [-0.35, -0.1, 0.15] {
                p.linea(cx + s * dx, cy - s * 0.35, cx + s * dx, cy, c, g);
            }
        }
        "fx" => {
            // Una estrella de cuatro puntas.
            p.poligono(&[cx, cy - s * 0.85, cx + s * 0.18, cy - s * 0.18, cx + s * 0.85, cy, cx + s * 0.18, cy + s * 0.18, cx, cy + s * 0.85, cx - s * 0.18, cy + s * 0.18, cx - s * 0.85, cy, cx - s * 0.18, cy - s * 0.18], c);
        }
        _ => {
            // Onda de audio.
            for (i, a) in [0.3, 0.7, 1.0, 0.55, 0.85, 0.4].iter().enumerate() {
                let bx = cx - s * 0.75 + i as f64 * s * 0.3;
                p.linea(bx, cy - s * 0.8 * a, bx, cy + s * 0.8 * a, c, g * 1.2);
            }
        }
    }
}
