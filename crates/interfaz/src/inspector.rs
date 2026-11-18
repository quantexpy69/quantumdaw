//! Inspector (panel de la derecha): además de la pista elegida, la región elegida con su inicio,
//! largo, ganancia, fundidos, y acciones sobre el audio (transponer, normalizar, invertir el sentido,
//! silenciar). Lo que cambia el audio crea un audio nuevo para la región (se puede deshacer).
use crate::{Estado, RegionInspector, TipoPista, Ventana, bpm, negras_compas};
use engine::{AudioBuf, Clip, Source};
use std::sync::atomic::Ordering::Relaxed;

impl Estado {
    /// «compás.tiempo» y segundos de un instante.
    fn texto_tiempo(&self, t: f32) -> String {
        let (k, frac) = self.compas_en(t as f64);
        let tiempo = (frac * negras_compas() as f64) as u32 + 1;
        format!("{}.{}  ({}:{:05.2})", k + 1, tiempo, (t / 60.0) as u32, t % 60.0)
    }

    /// Lo que muestra el inspector de la región elegida.
    pub fn region_inspector(&self) -> RegionInspector {
        let Some((i, j)) = self.seleccion else { return RegionInspector::default() };
        let (Some(p), sr) = (self.pistas.get(i), self.sr()) else { return RegionInspector::default() };
        let Some(c) = p.clips.get(j) else { return RegionInspector::default() };
        let nombre = match &c.src {
            Source::Audio(b) => std::path::Path::new(&b.file).file_stem().map_or(b.file.clone(), |s| s.to_string_lossy().to_string()),
            _ => "Región MIDI".to_string(),
        };
        let (ini, largo) = (c.start as f32 / sr, c.len as f32 / sr);
        let negras = largo * bpm() / 60.0;
        RegionInspector {
            hay: true,
            midi: p.tipo == TipoPista::Instrumento || c.buf().is_none(),
            nombre: nombre.into(),
            pista: p.nombre.as_str().into(),
            inicio: self.texto_tiempo(ini).into(),
            fin: self.texto_tiempo(ini + largo).into(),
            largo: format!("{:.2} s · {:.1} tiempos", largo, negras).into(),
            desfase: format!("{:.3} s", c.offset as f32 / sr).into(),
            ganancia: 20.0 * c.gain.max(1e-6).log10(),
            silenciada: c.gain <= 1e-5,
            fundido_entrada: c.fade_in as f32 / sr * 1000.0,
            fundido_salida: c.fade_out as f32 / sr * 1000.0,
            varias: self.elegidas().len() as i32,
        }
    }

    /// Cambios desde el inspector a las regiones elegidas: «ganancia» (dB), «fundido-entrada» y
    /// «fundido-salida» (ms), «silenciar», «normalizar», «invertir», «transponer» (semitonos).
    pub fn inspector_region(&mut self, que: &str, v: f32) -> Option<String> {
        let sr = self.sr();
        let elegidas = self.elegidas();
        if elegidas.is_empty() {
            return None;
        }
        let mut hechas = 0;
        for &(i, j) in &elegidas {
            let Some(c) = self.pistas.get_mut(i).and_then(|p| p.clips.get_mut(j)) else { continue };
            match que {
                "ganancia" => c.gain = 10f32.powf(v.clamp(-60.0, 24.0) / 20.0),
                "fundido-entrada" => c.fade_in = ((v.max(0.0) / 1000.0 * sr) as u64).min(c.len / 2),
                "fundido-salida" => c.fade_out = ((v.max(0.0) / 1000.0 * sr) as u64).min(c.len / 2),
                "silenciar" => c.gain = if c.gain <= 1e-5 { 1.0 } else { 0.0 },
                "normalizar" => {
                    let Some(b) = c.buf() else { continue };
                    let (a, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
                    let pico = b.frames[a..z].iter().fold(0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
                    if pico > 1e-6 {
                        // −0,3 dBFS, sin tocar el audio (es la ganancia de la región).
                        c.gain = 10f32.powf(-0.3 / 20.0) / pico;
                    }
                }
                "invertir" | "transponer" => {
                    let Some(b) = c.buf().cloned() else { continue };
                    let (a, z) = ((c.offset as usize).min(b.frames.len()), ((c.offset + c.len) as usize).min(b.frames.len()));
                    let tramo = &b.frames[a..z];
                    let nombre = std::path::Path::new(&b.file).file_stem().map_or(b.file.clone(), |s| s.to_string_lossy().to_string());
                    let (audio, nombre) = if que == "invertir" {
                        (tramo.iter().rev().copied().collect::<Vec<_>>(), format!("{nombre} invertida"))
                    } else {
                        if v.abs() < 0.01 {
                            continue;
                        }
                        (engine::pitch_shift(tramo, v), format!("{nombre} {v:+.0} st"))
                    };
                    *c = Clip { src: Source::Audio(AudioBuf::new(nombre, audio)), offset: 0, ..c.clone() };
                    self.ondas_region.push((i, j));
                }
                _ => return None,
            }
            hechas += 1;
            self.refrescar_region(i, j);
        }
        self.grafo_pendiente = true;
        let que_texto = match que {
            "normalizar" => "normalizada",
            "invertir" => "invertida (al revés)",
            "transponer" => "transpuesta",
            "silenciar" => "silenciada o activada",
            _ => return None,
        };
        Some(if hechas == 1 { format!("Región {que_texto}") } else { format!("{hechas} regiones: {que_texto}") })
    }

    /// Cambios desde el inspector a la pista elegida: «fase» (invertir), «ganancia-entrada» (dB),
    /// «retardo» (ms), «transponer» (semitonos), «velocidad» (%) y «automatizacion» (alternar
    /// entre leer y apagada).
    pub fn inspector_pista(&mut self, que: &str, v: f32) {
        let sr = self.sr();
        let Some(i) = usize::try_from(self.elegido).ok().filter(|&i| i < self.pistas.len()) else { return };
        if que == "automatizacion" {
            // 0 leer, 1 escribir, 2 apagada.
            let p = &mut self.pistas[i];
            (p.auto_escribir, p.auto_apagada) = (v as i32 == 1, v as i32 == 2);
            if p.auto_escribir {
                (p.auto_visible, p.auto_param) = (true, 0);
            }
            self.reconstruir_grafo();
            self.acomodar();
            return;
        }
        let p = &self.pistas[i];
        match que {
            "retardo" => p.params.retardo.store((v.clamp(-200.0, 200.0) / 1000.0 * sr) as i64, Relaxed),
            "transponer" => p.params.transponer.store((v as i32).clamp(-48, 48), Relaxed),
            "velocidad" => p.params.velocidad.set(v.clamp(-100.0, 100.0)),
            "fase" => {
                let x = !p.params.invert.load(Relaxed);
                p.params.invert.store(x, Relaxed);
            }
            "ganancia-entrada" => p.params.in_gain.set(10f32.powf(v.clamp(-24.0, 24.0) / 20.0)),
            _ => {}
        }
        self.refrescar_canales();
    }

    /// Pone el inspector al día (la región elegida).
    pub fn vista_inspector(&self, w: &Ventana) {
        let controles = self.texto_controles(self.elegido);
        if w.get_pista_controles().as_str() != controles {
            w.set_pista_controles(controles.into());
        }
        let r = self.region_inspector();
        if w.get_region_inspector() != r {
            w.set_region_inspector(r);
        }
        if let Some(p) = usize::try_from(self.elegido).ok().and_then(|i| self.pistas.get(i)) {
            let (fase, g) = (p.params.invert.load(Relaxed), 20.0 * p.params.in_gain.get().max(1e-6).log10());
            if w.get_pista_fase() != fase {
                w.set_pista_fase(fase);
            }
            if (w.get_pista_ganancia_entrada() - g).abs() > 0.01 {
                w.set_pista_ganancia_entrada(g);
            }
            let retardo = p.params.retardo.load(Relaxed) as f32 / self.sr() * 1000.0;
            if (w.get_pista_retardo() - retardo).abs() > 0.01 {
                w.set_pista_retardo(retardo);
            }
            let st = p.params.transponer.load(Relaxed);
            if w.get_pista_transponer() != st {
                w.set_pista_transponer(st);
            }
            let vel = p.params.velocidad.get();
            if (w.get_pista_velocidad() - vel).abs() > 0.01 {
                w.set_pista_velocidad(vel);
            }
            let modo = if p.auto_escribir { 1 } else if p.auto_apagada { 2 } else { 0 };
            if w.get_pista_auto_modo() != modo {
                w.set_pista_auto_modo(modo);
            }
            let hay = !p.vol_auto.is_empty() || !p.pan_auto.is_empty();
            if w.get_pista_hay_auto() != hay {
                w.set_pista_hay_auto(hay);
            }
        }
    }
}
