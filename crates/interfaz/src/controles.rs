//! Controles MIDI, automatización escrita y orden de las pistas.
//!
//! - MIDI Learn: «Aprender control MIDI» y mover una perilla del teclado (por ejemplo una de las
//!   del A-49) la asigna al volumen o al panorama de una pista, o a un parámetro de un efecto.
//!   Desde ahí la perilla lo mueve (y no le llega al instrumento).
//! - Automatización «Escribir»: mientras suena, el volumen (y el panorama si se toca) de la pista
//!   queda escrito como puntos, se mueva con la perilla o con el fader. Al parar vuelve a «Leer».
//! - Lápiz: arrastrar en el carril de automatización dibuja la curva.
//! - Mover pistas: arrastrar la cabecera o «Subir/Bajar la pista».
use crate::{Estado, Ventana, efectos, fader_gain, fader_pos, mixer_fx};
use slint::Model;
use std::sync::atomic::Ordering::Relaxed;

/// Lo que se va escribiendo de un parámetro en esta pasada: hasta dónde se escribió, el último
/// valor y dónde quedó el último punto.
#[derive(Clone, Copy)]
pub struct Escritura {
    hasta: u64,
    valor: f32,
    punto: u64,
}

impl Estado {
    /// Le dice al motor qué controles maneja QUANTUM (esos no van a los instrumentos).
    pub fn tomar_controles(&self) {
        engine::tomar_controles(self.controles_midi.iter().map(|c| c.0));
    }

    /// Qué es un destino, en palabras.
    fn nombre_destino(&self, d: &str) -> String {
        let partes: Vec<&str> = d.split(':').collect();
        let i: i32 = partes.get(1).and_then(|x| x.parse().ok()).unwrap_or(-1);
        let pista = if i < 0 { "el master".to_string() } else { self.pistas.get(i as usize).map_or("?".into(), |p| format!("«{}»", p.nombre)) };
        match partes[0] {
            "vol" => format!("volumen de {pista}"),
            "pan" => format!("panorama de {pista}"),
            "fx" => {
                let (f, k): (usize, usize) = (partes.get(2).and_then(|x| x.parse().ok()).unwrap_or(0), partes.get(3).and_then(|x| x.parse().ok()).unwrap_or(0));
                let lista = if i < 0 { &self.master_fx } else { self.pistas.get(i as usize).map_or(&self.master_fx, |p| &p.fx) };
                match lista.get(f) {
                    Some(fx) => format!("«{}» de {} en {pista}", fx.defs().get(k).map_or("?", |x| x.0), fx.nombre()),
                    None => format!("un efecto de {pista}"),
                }
            }
            _ => d.to_string(),
        }
    }

    /// Empieza a aprender: la próxima perilla que se mueva queda en `destino`.
    pub fn aprender(&mut self, destino: String) -> String {
        let t = format!("Mueve una perilla del teclado para controlar el {}…", self.nombre_destino(&destino));
        self.aprendiendo = Some(destino);
        t
    }

    /// Quita los controles de la pista `i` (todos sus destinos). Devuelve cuántos.
    pub fn olvidar_controles(&mut self, i: i32) -> usize {
        let antes = self.controles_midi.len();
        self.controles_midi.retain(|(_, d)| d.split(':').nth(1).and_then(|x| x.parse::<i32>().ok()) != Some(i));
        self.tomar_controles();
        antes - self.controles_midi.len()
    }

    pub fn olvidar_destino(&mut self, destino: &str) {
        self.controles_midi.retain(|(_, d)| d != destino);
        self.tomar_controles();
    }

    /// Los controles de la pista `i`, para el inspector («CC 74 → volumen · CC 71 → panorama»).
    pub fn texto_controles(&self, i: i32) -> String {
        self.controles_midi
            .iter()
            .filter(|(_, d)| d.split(':').nth(1).and_then(|x| x.parse::<i32>().ok()) == Some(i))
            .map(|(cc, d)| {
                let que = match d.split(':').next() {
                    Some("vol") => "volumen".to_string(),
                    Some("pan") => "panorama".to_string(),
                    _ => self.nombre_destino(d).split(" en ").next().unwrap_or("").to_string(),
                };
                format!("CC {cc} → {que}")
            })
            .collect::<Vec<_>>()
            .join(" · ")
    }

    /// Cambia los números de pista de los destinos (al mover o borrar pistas); `None` los quita.
    pub fn remapear_controles(&mut self, f: impl Fn(usize) -> Option<usize>) {
        self.controles_midi = std::mem::take(&mut self.controles_midi)
            .into_iter()
            .filter_map(|(cc, d)| {
                let mut partes: Vec<String> = d.split(':').map(str::to_string).collect();
                let i: i32 = partes.get(1)?.parse().ok()?;
                if i >= 0 {
                    partes[1] = f(i as usize)?.to_string();
                }
                Some((cc, partes.join(":")))
            })
            .collect();
        self.tomar_controles();
    }

    /// Lo que llegó de las perillas: aprende o mueve lo asignado. Devuelve un aviso si hay.
    pub fn controles_llegados(&mut self, w: &Ventana) -> Option<String> {
        let mut aviso = None;
        for e in engine::controles() {
            if e[0] & 0xF0 != 0xB0 {
                continue;
            }
            let (cc, v) = (e[1], e[2] as f32 / 127.0);
            if let Some(d) = self.aprendiendo.take() {
                self.controles_midi.retain(|(c, x)| *c != cc && *x != d);
                self.controles_midi.push((cc, d.clone()));
                self.tomar_controles();
                self.cambios += 1;
                aviso = Some(format!("Perilla CC {cc} → {} (gírala para probar)", self.nombre_destino(&d)));
                continue;
            }
            let destinos: Vec<String> = self.controles_midi.iter().filter(|c| c.0 == cc).map(|c| c.1.clone()).collect();
            for d in destinos {
                self.aplicar_control(&d, v, w);
            }
        }
        aviso
    }

    /// Mueve el destino `d` al valor `v` (0..1) y lo muestra.
    fn aplicar_control(&mut self, d: &str, v: f32, w: &Ventana) {
        let partes: Vec<&str> = d.split(':').collect();
        let i: i32 = partes.get(1).and_then(|x| x.parse().ok()).unwrap_or(-1);
        if i >= self.pistas.len() as i32 {
            return;
        }
        match partes[0] {
            "vol" => self.params(i).gain.set(fader_gain(v)),
            "pan" => {
                self.params(i).pan.set(v * 2.0 - 1.0);
                // Tocar el panorama mientras se escribe: también se escribe.
                if i >= 0 && self.pistas[i as usize].auto_escribir && self.motor.playing.load(Relaxed) {
                    self.escritura.entry(format!("pan:{i}")).or_insert(Escritura { hasta: self.motor.pos.load(Relaxed), valor: f32::NAN, punto: 0 });
                }
            }
            "fx" => {
                let (f, k): (usize, usize) = (partes.get(2).and_then(|x| x.parse().ok()).unwrap_or(0), partes.get(3).and_then(|x| x.parse().ok()).unwrap_or(0));
                let lista = if i < 0 { self.master_fx.clone() } else { self.pistas[i as usize].fx.clone() };
                if let Some(fx) = lista.get(f)
                    && let (Some(&(_, min, max, _)), Some(p)) = (fx.defs().get(k), fx.params.get(k))
                {
                    p.set(efectos::de_perilla(v, min, max));
                    if self.elegido == i {
                        self.refrescar_dispositivo(f);
                    }
                }
            }
            _ => return,
        }
        // La tira del mixer y la cabecera (o el master).
        if i < 0 {
            let mut m = w.get_master();
            let g = self.motor.master.gain.get();
            (m.fader, m.db, m.pan) = (fader_pos(g), crate::texto_db(g), self.motor.master.pan.get());
            mixer_fx::poner_inserts(&mut m.inserts, &self.master_fx);
            w.set_master(m);
        } else {
            let c = self.canal(i as usize);
            self.canales.set_row_data(i as usize, c);
        }
    }

    /// Mientras suena: las pistas en «Escribir» dejan su volumen (y el panorama si se tocó) como
    /// puntos, borrando lo que había en lo recorrido. Al parar, vuelven a «Leer».
    pub fn escribir_automatizacion(&mut self) -> Option<String> {
        let sonando = self.motor.playing.load(Relaxed);
        if !sonando {
            if self.escritura.is_empty() {
                return None;
            }
            self.escritura.clear();
            self.cerrar_gesto();
            let mut nombres = Vec::new();
            for p in &mut self.pistas {
                if p.auto_escribir {
                    p.auto_escribir = false;
                    nombres.push(p.nombre.clone());
                }
            }
            self.reconstruir_grafo();
            self.acomodar();
            return Some(format!("Automatización escrita en {} (ahora en «Leer»)", nombres.iter().map(|n| format!("«{n}»")).collect::<Vec<_>>().join(", ")));
        }
        let pos = self.motor.pos.load(Relaxed);
        let sr = self.motor.sample_rate as u64;
        let mut cambio = false;
        for i in 0..self.pistas.len() {
            if !self.pistas[i].auto_escribir {
                continue;
            }
            if self.escritura.is_empty() || !self.escritura.contains_key(&format!("vol:{i}")) {
                self.gesto();
            }
            let vol = fader_pos(self.pistas[i].params.gain.get());
            let pan = self.pistas[i].params.pan.get();
            for (clave, valor) in [(format!("vol:{i}"), Some(vol)), (format!("pan:{i}"), self.escritura.contains_key(&format!("pan:{i}")).then_some(pan))] {
                let Some(valor) = valor else { continue };
                let mut es = *self.escritura.entry(clave.clone()).or_insert(Escritura { hasta: pos, valor: f32::NAN, punto: 0 });
                // Si el cursor saltó para atrás (loop), sigue desde ahí.
                if pos < es.hasta {
                    es.hasta = pos;
                }
                let lista = if clave.starts_with("vol") { &mut self.pistas[i].vol_auto } else { &mut self.pistas[i].pan_auto };
                lista.retain(|x| !(x.0 > es.hasta && x.0 <= pos));
                // Un punto si el valor cambió o cada medio segundo (para no llenar de puntos).
                if es.valor.is_nan() || (valor - es.valor).abs() > 0.003 || pos.saturating_sub(es.punto) > sr / 2 {
                    lista.retain(|x| x.0 != pos);
                    lista.push((pos, valor));
                    lista.sort_by_key(|x| x.0);
                    es.valor = valor;
                    es.punto = pos;
                }
                es.hasta = pos;
                self.escritura.insert(clave, es);
                cambio = true;
            }
        }
        if cambio {
            self.acomodar();
        }
        None
    }

    /// Lápiz en el carril de automatización de la pista `i`: `t` segundos, `v` 0..1 del carril.
    pub fn auto_dibujar(&mut self, i: usize, t: f32, v: f32, inicio: bool) {
        let Some(p) = self.pistas.get(i) else { return };
        let valor = if p.auto_param == 1 { v * 2.0 - 1.0 } else { v };
        let f = (t.max(0.0) * self.sr()) as u64;
        if inicio {
            self.gesto();
            self.lapiz = None;
        }
        let desde = self.lapiz;
        // Muy cerca del anterior: no hace falta otro punto.
        if desde.is_some_and(|a| a.abs_diff(f) < (self.sr() * 0.01) as u64) {
            return;
        }
        self.editar_auto(i, |pts| {
            if let Some(a) = desde {
                let (x, y) = (a.min(f), a.max(f));
                pts.retain(|q| !(q.0 > x && q.0 < y) || q.0 == a);
            }
            pts.retain(|q| q.0 != f);
            pts.push((f, valor));
        });
        self.lapiz = Some(f);
    }

    /// La pista que está a la altura `y` (píxeles del contenido del arreglo).
    pub fn pista_en_y(&self, y: f32) -> usize {
        let mut y0 = 0.0;
        for (k, p) in self.pistas.iter().enumerate() {
            if y < y0 + p.alto {
                return k;
            }
            y0 += p.alto;
        }
        self.pistas.len().saturating_sub(1)
    }

    /// Lleva la pista `i` al lugar `j`: sus envíos, salidas y controles MIDI siguen apuntando bien.
    pub fn mover_pista(&mut self, i: usize, j: usize) -> bool {
        let n = self.pistas.len();
        if i >= n || j >= n || i == j {
            return false;
        }
        // Dónde queda cada pista de antes.
        let mut orden: Vec<usize> = (0..n).collect();
        let x = orden.remove(i);
        orden.insert(j, x);
        let mut nuevo = vec![0; n];
        for (k, &viejo) in orden.iter().enumerate() {
            nuevo[viejo] = k;
        }
        let p = self.pistas.remove(i);
        self.pistas.insert(j, p);
        for p in &mut self.pistas {
            p.envios.iter_mut().for_each(|e| e.0 = nuevo[e.0.min(n - 1)]);
            p.salida = p.salida.map(|b| nuevo[b.min(n - 1)]);
        }
        self.remapear_controles(|k| nuevo.get(k).copied());
        self.elegido = j as i32;
        self.seleccion = None;
        self.marcadas.clear();
        self.rehacer_vistas();
        self.reconstruir_grafo();
        true
    }
}
