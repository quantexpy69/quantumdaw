//! Curva de tono de las pistas de audio (como la automatización de volumen, pero en semitonos):
//! cambia el tono de sus regiones sin tocar el audio original. Cada región guarda su original y lo
//! procesado; si cambia la curva, la posición o el recorte, se vuelve a procesar en otro hilo.
use crate::{Estado, Pista, TipoPista};
use engine::{AudioBuf, Clip, Source};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, mpsc};

/// Lo procesado de una región, de vuelta del hilo.
pub struct TonoListo {
    pista: usize,
    original: Arc<AudioBuf>,
    clave: u64,
    audio: Vec<[f32; 2]>,
}

/// Margen de audio a cada lado de la región para procesarla (el cambio de tono necesita contexto).
const MARGEN: u64 = 8192;

/// Semitonos de la curva de la pista (0..1 = −12..+12) en el frame `f` de la canción.
fn semitonos(p: &Pista, f: u64) -> f32 {
    engine::tono_en(&p.tono_auto, f) * 24.0 - 12.0
}

/// Lo que define el resultado: el original, dónde está la región, su recorte y la curva.
fn clave(p: &Pista, c: &Clip, original: &Arc<AudioBuf>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (Arc::as_ptr(original) as usize, c.start, c.offset, c.len).hash(&mut h);
    for &(f, v) in &p.tono_auto {
        (f, v.to_bits()).hash(&mut h);
    }
    h.finish().max(1)
}

impl Estado {
    /// Revisa las regiones de audio: procesa las que tienen la curva de tono cambiada y devuelve el
    /// original a las de pistas sin curva. Devuelve si algo cambió (para redibujar).
    pub fn revisar_tono(&mut self, enviar: &mpsc::Sender<TonoListo>) -> bool {
        if self.historial.hay_gesto() {
            return false;
        }
        let mut cambio = false;
        let mut ondas = Vec::new();
        for (i, p) in self.pistas.iter_mut().enumerate() {
            if p.tipo != TipoPista::Audio {
                continue;
            }
            if p.tono_auto.is_empty() {
                for (j, c) in p.clips.iter_mut().enumerate() {
                    if let Some(o) = c.original.take() {
                        c.src = Source::Audio(o);
                        c.tono_clave = 0;
                        ondas.push((i, j));
                        cambio = true;
                    }
                }
                continue;
            }
            for c in &p.clips {
                let Some(b) = c.buf() else { continue };
                let original = c.original.clone().unwrap_or_else(|| b.clone());
                let k = clave(p, c, &original);
                if k == c.tono_clave || self.tono_en_curso.contains(&k) {
                    continue;
                }
                self.tono_en_curso.push(k);
                let total = original.frames.len() as u64;
                let (a, z) = (c.offset.saturating_sub(MARGEN).min(total), (c.offset + c.len + MARGEN).min(total));
                // La curva en frames del tramo: el valor al empezar, los puntos de adentro y al terminar.
                let a_cancion = |m: u64| (c.start as i64 - c.offset as i64 + m as i64).max(0) as u64;
                let mut curva = vec![(0u64, semitonos(p, a_cancion(a)))];
                for &(f, _) in &p.tono_auto {
                    let m = f as i64 - c.start as i64 + c.offset as i64;
                    if m > a as i64 && (m as u64) < z {
                        curva.push((m as u64 - a, semitonos(p, f)));
                    }
                }
                curva.push((z - a, semitonos(p, a_cancion(z))));
                let enviar = enviar.clone();
                std::thread::spawn(move || {
                    let hecho = engine::curva_de_tono(&original.frames[a as usize..z as usize], &curva);
                    let mut audio = original.frames.clone();
                    audio[a as usize..z as usize].copy_from_slice(&hecho);
                    let _ = enviar.send(TonoListo { pista: i, original, clave: k, audio });
                });
            }
        }
        for (i, j) in ondas {
            self.ondas_region.push((i, j));
            self.refrescar_region(i, j);
        }
        if cambio {
            self.grafo_pendiente = true;
        }
        cambio
    }

    /// Pone lo procesado en su región (si sigue igual que cuando se pidió).
    pub fn recibir_tono(&mut self, t: TonoListo) {
        self.tono_en_curso.retain(|&k| k != t.clave);
        let Some(p) = self.pistas.get(t.pista) else { return };
        let Some(j) = p.clips.iter().position(|c| {
            c.original.as_ref().or(c.buf()).is_some_and(|o| Arc::ptr_eq(o, &t.original)) && clave(p, c, &t.original) == t.clave
        }) else {
            return;
        };
        let c = &mut self.pistas[t.pista].clips[j];
        c.src = Source::Audio(AudioBuf::new(t.original.file.clone(), t.audio));
        c.original = Some(t.original);
        c.tono_clave = t.clave;
        self.ondas_region.push((t.pista, j));
        self.refrescar_region(t.pista, j);
        self.grafo_pendiente = true;
    }
}
