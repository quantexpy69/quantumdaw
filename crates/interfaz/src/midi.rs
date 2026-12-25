//! MIDI: tiempos ↔ frames, vista previa de las notas en el arreglo, el piano roll y la partitura.
//!
//! Las notas del motor (`engine::Note`) están en frames desde el origen de la región; la interfaz
//! trabaja en tiempos (negras) desde el inicio de la región.
use crate::{Linea, NotaRoll, Simbolo};
use engine::Note;

/// Frames por tiempo (negra) a un tempo dado.
pub fn frames_por_tiempo(sr: f32, bpm: f32) -> f64 {
    sr as f64 * 60.0 / bpm as f64
}

/// Trazado de las notas para la región del arreglo: un rectángulo fino por nota, en píxeles del
/// cuerpo de la región (`ancho` × `alto`), que cubre su largo (en frames) y el registro de las notas.
pub fn vista_previa(notas: &[Note], largo: u64, ancho: f32, alto: f32) -> String {
    if notas.is_empty() || largo == 0 {
        return String::new();
    }
    let (min, max) = notas
        .iter()
        .fold((127u8, 0u8), |(a, b), n| (a.min(n.key), b.max(n.key)));
    let (min, max) = (min.saturating_sub(2) as f32, (max + 2).min(127) as f32);
    let fila = (alto / (max - min + 1.0)).clamp(1.5, 8.0);
    let mut s = String::with_capacity(notas.len() * 40);
    for n in notas {
        let x = n.start as f64 / largo as f64 * ancho as f64;
        let w = (n.len as f64 / largo as f64 * ancho as f64).max(2.0);
        let y = (max - n.key as f32) / (max - min + 1.0) * alto;
        s.push_str(&format!(
            "M {x:.1} {y:.1} h {w:.1} v {fila:.1} h {:.1} Z ",
            -w
        ));
    }
    s
}

/// Notas para el piano roll (en tiempos desde el inicio de la región).
pub fn notas_roll(notas: &[Note], offset: u64, fpt: f64, elegidas: &[bool]) -> Vec<NotaRoll> {
    notas
        .iter()
        .enumerate()
        .map(|(i, n)| NotaRoll {
            inicio: ((n.start as f64 - offset as f64) / fpt) as f32,
            largo: (n.len as f64 / fpt) as f32,
            tecla: n.key as i32,
            vel: n.vel as i32,
            elegida: elegidas.get(i).copied().unwrap_or(false),
        })
        .collect()
}

// ── Partitura ──

/// Separación entre líneas del pentagrama y medidas de la partitura (píxeles).
pub const LINEA: f32 = 9.0;
pub const MARGEN: f32 = 86.0;
pub const PX_TIEMPO: f32 = 58.0;
/// Línea superior del pentagrama de sol y del de fa.
pub const SOL_ARRIBA: f32 = 46.0;
pub const FA_ARRIBA: f32 = SOL_ARRIBA + 4.0 * LINEA + 7.0 * LINEA;

/// Nota diatónica (0 = do de la octava -1) y si lleva sostenido.
fn diatonica(tecla: u8) -> (i32, bool) {
    const PASO: [(i32, bool); 12] = [
        (0, false),
        (0, true),
        (1, false),
        (1, true),
        (2, false),
        (3, false),
        (3, true),
        (4, false),
        (4, true),
        (5, false),
        (5, true),
        (6, false),
    ];
    let (p, sost) = PASO[(tecla % 12) as usize];
    ((tecla / 12) as i32 * 7 + p, sost)
}

/// Tecla de una posición diatónica (sin alteración).
fn tecla_de(d: i32) -> u8 {
    const SEMI: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    (d.div_euclid(7) * 12 + SEMI[d.rem_euclid(7) as usize]).clamp(0, 127) as u8
}

// Referencias: mi4 en la línea de abajo del pentagrama de sol, sol2 en la de abajo del de fa.
const MI4: i32 = 5 * 7 + 2;
const SOL2: i32 = 3 * 7 + 4;

fn y_sol(d: i32) -> f32 {
    SOL_ARRIBA + 4.0 * LINEA - (d - MI4) as f32 * LINEA / 2.0
}
fn y_fa(d: i32) -> f32 {
    FA_ARRIBA + 4.0 * LINEA - (d - SOL2) as f32 * LINEA / 2.0
}

/// Dibujo de la partitura de una región: cabezas de nota, sostenidos, plicas, líneas adicionales y
/// barras de compás. Las notas desde el do central van en el pentagrama de sol; las de abajo, en
/// el de fa. Devuelve los símbolos, las líneas y el ancho total.
pub fn partitura(
    notas: &[NotaRoll],
    largo_tiempos: f32,
    tiempos_compas: u32,
) -> (Vec<Simbolo>, Vec<Linea>, f32) {
    let mut simbolos = Vec::new();
    let mut lineas = Vec::new();
    let x_de = |t: f32| MARGEN + t * PX_TIEMPO;
    for (i, n) in notas.iter().enumerate() {
        let (d, sost) = diatonica(n.tecla.clamp(0, 127) as u8);
        let en_sol = n.tecla >= 60;
        let y = if en_sol { y_sol(d) } else { y_fa(d) };
        let x = x_de(n.inicio) + 8.0;
        // Duración: redonda (4+ tiempos), blanca (2+), negra; las más cortas llevan corchete.
        let tipo = if n.largo >= 1.9 { 1 } else { 0 };
        simbolos.push(Simbolo {
            x,
            y,
            tipo,
            elegida: n.elegida,
            indice: i as i32,
        });
        if sost {
            simbolos.push(Simbolo {
                x: x - 13.0,
                y,
                tipo: 2,
                elegida: n.elegida,
                indice: i as i32,
            });
        }
        // Líneas adicionales.
        let (abajo, arriba) = if en_sol {
            (MI4, MI4 + 8)
        } else {
            (SOL2, SOL2 + 8)
        };
        let y_linea = |k: i32| if en_sol { y_sol(k) } else { y_fa(k) };
        let mut k = abajo - 2;
        while k >= d {
            lineas.push(Linea {
                x: x - 4.0,
                y: y_linea(k),
                ancho: 18.0,
                alto: 1.2,
            });
            k -= 2;
        }
        let mut k = arriba + 2;
        while k <= d {
            lineas.push(Linea {
                x: x - 4.0,
                y: y_linea(k),
                ancho: 18.0,
                alto: 1.2,
            });
            k += 2;
        }
        // Plica: hacia arriba si la nota está por debajo de la línea del medio.
        if n.largo < 3.9 {
            let medio = if en_sol { MI4 + 4 } else { SOL2 + 4 };
            let arriba_plica = d < medio;
            let largo_plica = LINEA * 3.5;
            if arriba_plica {
                lineas.push(Linea {
                    x: x + 9.0,
                    y: y - largo_plica,
                    ancho: 1.3,
                    alto: largo_plica,
                });
            } else {
                lineas.push(Linea {
                    x: x,
                    y,
                    ancho: 1.3,
                    alto: largo_plica,
                });
            }
            // Corchete de las corcheas y más cortas: un trazo diagonal simple.
            if n.largo < 0.9 {
                let (xf, yf) = if arriba_plica {
                    (x + 9.0, y - largo_plica)
                } else {
                    (x, y + largo_plica - 8.0)
                };
                simbolos.push(Simbolo {
                    x: xf,
                    y: yf,
                    tipo: if arriba_plica { 3 } else { 4 },
                    elegida: n.elegida,
                    indice: i as i32,
                });
            }
        }
    }
    // Barras de compás a lo alto de los dos pentagramas.
    let compases = (largo_tiempos / tiempos_compas as f32).ceil().max(1.0) as u32;
    for c in 0..=compases {
        let x = x_de((c * tiempos_compas) as f32);
        lineas.push(Linea {
            x,
            y: SOL_ARRIBA,
            ancho: if c == compases { 2.5 } else { 1.0 },
            alto: FA_ARRIBA + 4.0 * LINEA - SOL_ARRIBA,
        });
    }
    (
        simbolos,
        lineas,
        x_de((compases * tiempos_compas) as f32) + 40.0,
    )
}

/// Nota que corresponde a un punto de la partitura (para escribir): (tiempo, tecla).
pub fn punto_a_nota(x: f32, y: f32) -> (f32, u8) {
    let t = ((x - MARGEN) / PX_TIEMPO).max(0.0);
    let medio = (SOL_ARRIBA + 4.0 * LINEA + FA_ARRIBA) / 2.0;
    let d = if y < medio {
        MI4 as f32 + (SOL_ARRIBA + 4.0 * LINEA - y) / (LINEA / 2.0)
    } else {
        SOL2 as f32 + (FA_ARRIBA + 4.0 * LINEA - y) / (LINEA / 2.0)
    };
    (t, tecla_de(d.round() as i32))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn notas_en_el_pentagrama() {
        // Mi4 en la primera línea del pentagrama de sol; fa5 en la quinta.
        assert_eq!(y_sol(diatonica(64).0), SOL_ARRIBA + 4.0 * LINEA);
        assert_eq!(y_sol(diatonica(77).0), SOL_ARRIBA);
        // Sol2 en la primera línea del de fa; la3 en la quinta.
        assert_eq!(y_fa(diatonica(43).0), FA_ARRIBA + 4.0 * LINEA);
        assert_eq!(y_fa(diatonica(57).0), FA_ARRIBA);
        // Do# lleva sostenido y se escribe en la línea de do.
        assert_eq!(diatonica(61), (diatonica(60).0, true));
    }

    #[test]
    fn escribir_en_la_partitura() {
        // Clic en la línea de abajo del pentagrama de sol, al principio del segundo tiempo: mi4.
        let (t, tecla) = punto_a_nota(MARGEN + PX_TIEMPO, SOL_ARRIBA + 4.0 * LINEA);
        assert_eq!((t, tecla), (1.0, 64));
        // En la línea de arriba del pentagrama de fa: la3.
        assert_eq!(punto_a_nota(MARGEN, FA_ARRIBA).1, 57);
    }

    #[test]
    fn do_central_con_linea_adicional() {
        let n = [NotaRoll {
            inicio: 0.0,
            largo: 1.0,
            tecla: 60,
            vel: 100,
            elegida: false,
        }];
        let (_, lineas, _) = partitura(&n, 4.0, 4);
        // Una línea adicional (do4) a la altura que le toca, además de plica y barras.
        assert!(
            lineas
                .iter()
                .any(|l| l.ancho == 18.0 && (l.y - y_sol(diatonica(60).0)).abs() < 0.01)
        );
    }
}
