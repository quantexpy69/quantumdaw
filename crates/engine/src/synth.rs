//! QUANTUM Synth: sintetizador polifónico sustractivo (2 osciladores, filtro SVF y ADSR) para pistas MIDI.
use crate::{AtomicF32, MidiEvent};
use std::{
    f32::consts::{PI, TAU},
    sync::Mutex,
};

/// (nombre, mínimo, máximo, valor por defecto). Onda: 0 sierra, 1 cuadrada, 2 triángulo, 3 seno.
pub const SYNTH_PARAMS: [(&str, f32, f32, f32); 10] = [
    ("Onda", 0.0, 3.0, 0.0),
    ("Desafinar", 0.0, 50.0, 8.0),
    ("Corte", 80.0, 16000.0, 2400.0),
    ("Resonancia", 0.0, 0.95, 0.25),
    ("Env. filtro", 0.0, 1.0, 0.45),
    ("Ataque", 1.0, 2000.0, 4.0),
    ("Caída", 5.0, 3000.0, 350.0),
    ("Sostenido", 0.0, 1.0, 0.6),
    ("Liberación", 5.0, 5000.0, 260.0),
    ("Volumen", -24.0, 6.0, -8.0),
];
const VOICES: usize = 16;

/// Los parámetros de QUANTUM Keys van después de los del Synth en el mismo vector (así se guardan,
/// se copian y se asignan a controles MIDI igual que los del Synth).
pub const KEYS_BASE: usize = SYNTH_PARAMS.len();

/// Definición del parámetro `k` del vector del Synth (Synth o Keys).
pub fn param_def(k: usize) -> Option<(&'static str, f32, f32, f32)> {
    SYNTH_PARAMS.get(k).or_else(|| crate::keys::KEYS_PARAMS.get(k.checked_sub(KEYS_BASE)?)).copied()
}

#[derive(Clone, Copy, Default)]
struct Voice {
    key: u8,
    vel: f32,
    /// 0 libre, 1 ataque, 2 caída/sostenido, 3 liberación.
    stage: u8,
    env: f32,
    age: u32,
    phase: [f32; 2],
    /// Estado del filtro por oscilador (ic1, ic2) y coeficiente g actual.
    svf: [[f32; 2]; 2],
    g: f32,
    /// Ganancia y ataque propios de la nota (ataque 0 = el del sintetizador).
    gain: f32,
    attack_ms: f32,
    /// Ya se soltó la tecla, pero el pedal de sustain la mantiene.
    pedal: bool,
}

#[derive(Default)]
struct State {
    voices: [Voice; VOICES],
    next: u64,
    playing: bool,
    clock: u32,
    /// Ganancia y ataque pedidos para la próxima nota (controladores 16 y 73).
    cc_gain: Option<u8>,
    cc_attack: Option<u8>,
    expresion: crate::expresion::Expresion,
}

pub struct Synth {
    pub params: Vec<AtomicF32>,
    /// Modo caja de ritmos: las notas disparan sonidos de batería sintetizados (mapa General MIDI).
    pub kit: std::sync::atomic::AtomicBool,
    /// Modo QUANTUM Keys: piano eléctrico, Wurli u órgano (parámetros desde `KEYS_BASE`).
    pub keys: std::sync::atomic::AtomicBool,
    state: Mutex<State>,
    teclas: Mutex<crate::keys::Keys>,
    caja: Mutex<crate::caja::Caja>,
}

impl Synth {
    /// Otro sintetizador con los mismos valores (y voces propias): para duplicar una pista.
    pub fn copia(&self) -> Synth {
        use std::sync::atomic::Ordering::Relaxed;
        let s = Synth::default();
        for (a, b) in s.params.iter().zip(&self.params) {
            a.set(b.get());
        }
        s.kit.store(self.kit.load(Relaxed), Relaxed);
        s.keys.store(self.keys.load(Relaxed), Relaxed);
        s
    }
}

impl Default for Synth {
    fn default() -> Self {
        Self {
            params: SYNTH_PARAMS.iter().chain(crate::keys::KEYS_PARAMS.iter()).map(|p| AtomicF32::new(p.3)).collect(),
            kit: Default::default(),
            keys: Default::default(),
            state: Default::default(),
            teclas: Default::default(),
            caja: Default::default(),
        }
    }
}

fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        2.0 * t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

impl State {
    fn handle(&mut self, e: MidiEvent) {
        self.clock += 1;
        use crate::expresion::Cambio;
        match self.expresion.evento(e) {
            Cambio::Nada => {}
            Cambio::Hecho => return,
            Cambio::PedalSuelto => {
                self.voices.iter_mut().filter(|v| v.pedal).for_each(|v| (v.pedal, v.stage) = (false, 3));
                return;
            }
        }
        let pedal = self.expresion.pedal;
        match (e[0] & 0xF0, e[2]) {
            (0x90, vel) if vel > 0 => {
                let i = (0..VOICES).find(|&i| self.voices[i].stage == 0 || self.voices[i].key == e[1]).unwrap_or_else(|| (0..VOICES).min_by_key(|&i| self.voices[i].age).unwrap_or(0));
                let v = &mut self.voices[i];
                (v.key, v.vel, v.stage, v.age, v.pedal) = (e[1], vel as f32 / 127.0, 1, self.clock, false);
                v.gain = self.cc_gain.take().map_or(1.0, crate::ganancia_nota);
                v.attack_ms = self.cc_attack.take().map_or(0.0, crate::ataque_ms);
            }
            (0xB0, _) if e[1] == crate::CC_GANANCIA => self.cc_gain = Some(e[2]),
            (0xB0, _) if e[1] == crate::CC_ATAQUE => self.cc_attack = Some(e[2]),
            (0x80 | 0x90, _) => self.voices.iter_mut().filter(|v| v.key == e[1] && matches!(v.stage, 1 | 2) && !v.pedal).for_each(|v| if pedal { v.pedal = true } else { v.stage = 3 }),
            // Controladores 120/123: silenciar todo.
            (0xB0, _) if e[1] >= 120 => self.release_all(),
            _ => {}
        }
    }

    fn release_all(&mut self) {
        self.voices.iter_mut().filter(|v| v.stage > 0).for_each(|v| (v.pedal, v.stage) = (false, 3));
    }
}

impl Synth {
    /// Modo caja de ritmos: cada nota dispara su golpe; el volumen es el parámetro «Volumen».
    fn render_kit(&self, out: &mut [[f32; 2]], events: &[(usize, MidiEvent)], sr: f32, offline: bool) {
        let Some(mut caja) = (if offline { self.caja.lock().ok() } else { self.caja.try_lock().ok() }) else {
            return;
        };
        let vol = 10f32.powf(self.params[9].get() / 20.0) * 2.0;
        let mut ev = events.iter().peekable();
        for (i, o) in out.iter_mut().enumerate() {
            while let Some(&(_, e)) = ev.next_if(|e| e.0 <= i) {
                match (e[0] & 0xF0, e[2]) {
                    (0x90, v) if v > 0 => caja.golpear(e[1], v),
                    (0xB0, _) if e[1] >= 120 => caja.callar(),
                    _ => {}
                }
            }
            let v = caja.muestra(sr) * vol;
            *o = [o[0] + v, o[1] + v];
        }
    }

    /// Suma al buffer las voces activas, aplicando los eventos en su posición exacta dentro del bloque.
    pub fn render(&self, out: &mut [[f32; 2]], events: &[(usize, MidiEvent)], sr: f32, offline: bool, pos: u64, playing: bool) {
        if self.kit.load(std::sync::atomic::Ordering::Relaxed) {
            self.render_kit(out, events, sr, offline);
            return;
        }
        if self.keys.load(std::sync::atomic::Ordering::Relaxed) {
            let Some(mut k) = (if offline { self.teclas.lock().ok() } else { self.teclas.try_lock().ok() }) else {
                return;
            };
            let p: [f32; crate::keys::KEYS_PARAMS.len()] = std::array::from_fn(|i| self.params[KEYS_BASE + i].get());
            k.render(out, events, sr, &p, pos, playing);
            return;
        }
        let Some(mut st) = (if offline { self.state.lock().ok() } else { self.state.try_lock().ok() }) else {
            return;
        };
        let st = &mut *st;
        let p: [f32; 10] = std::array::from_fn(|i| self.params[i].get());
        // Stop, loop o salto del cursor: las notas que venían de las regiones se liberan.
        if (st.playing && !playing) || (playing && pos != st.next) {
            st.release_all();
        }
        (st.playing, st.next) = (playing, pos + out.len() as u64);
        let coef = |ms: f32| 1.0 - (-1.0 / (ms * 0.001 * sr)).exp();
        let (att, dec, rel) = (coef(p[5]), coef(p[6]), coef(p[8]));
        let (wave, det, res_k, vol) = (p[0].round() as u8, 2f32.powf(p[1] / 1200.0), 2.0 - 2.0 * p[3], 10f32.powf(p[9] / 20.0));
        let mut ev = events.iter().peekable();
        for (i, o) in out.iter_mut().enumerate() {
            while let Some(&(_, e)) = ev.next_if(|e| e.0 <= i) {
                st.handle(e);
            }
            let tono = st.expresion.factor(sr);
            let vol = vol * st.expresion.ganancia();
            for v in st.voices.iter_mut().filter(|v| v.stage > 0) {
                match v.stage {
                    1 => {
                        v.env += (1.2 - v.env) * if v.attack_ms > 0.0 { coef(v.attack_ms) } else { att };
                        if v.env >= 1.0 {
                            (v.env, v.stage) = (1.0, 2);
                        }
                    }
                    2 => v.env += (p[7] - v.env) * dec,
                    _ => {
                        v.env -= v.env * rel;
                        if v.env < 1e-4 {
                            (v.env, v.stage) = (0.0, 0);
                            continue;
                        }
                    }
                }
                let f = 440.0 * 2f32.powf((v.key as f32 - 69.0) / 12.0) * tono;
                if i % 16 == 0 {
                    let cutoff = (p[2] * 2f32.powf(p[4] * v.env * 5.0)).min(sr * 0.45);
                    v.g = (PI * cutoff / sr).tan();
                }
                let (a1, gain) = (1.0 / (1.0 + v.g * (v.g + res_k)), v.env * v.vel * v.gain * vol);
                for (osc, out) in o.iter_mut().enumerate() {
                    let dt = f * if osc == 0 { 1.0 / det } else { det } / sr;
                    let t = v.phase[osc];
                    let x = match wave {
                        0 => 2.0 * t - 1.0 - poly_blep(t, dt),
                        1 => (if t < 0.5 { 1.0 } else { -1.0 }) + poly_blep(t, dt) - poly_blep((t + 0.5).fract(), dt),
                        2 => 1.0 - 4.0 * (t - 0.5).abs(),
                        _ => (TAU * t).sin(),
                    };
                    v.phase[osc] = (t + dt).fract();
                    // Filtro paso bajo SVF (topología TPT), estable con modulación.
                    let [ic1, ic2] = v.svf[osc];
                    let v3 = x - ic2;
                    let v1 = a1 * ic1 + v.g * a1 * v3;
                    let v2 = ic2 + v.g * v1;
                    v.svf[osc] = [2.0 * v1 - ic1, 2.0 * v2 - ic2];
                    *out += v2 * gain;
                }
            }
        }
        // Eventos que llegaran con offset fuera del bloque.
        ev.for_each(|&(_, e)| st.handle(e));
    }
}

#[cfg(test)]
mod pruebas_nota {
    use super::*;

    /// Energía de una nota de 0,3 s con la ganancia y el ataque indicados (primeros `n` cuadros).
    fn energia(gain: u8, attack: u8, n: usize) -> f32 {
        let synth = Synth::default();
        let mut out = vec![[0f32; 2]; n];
        let ev = [(0, [0xB0, crate::CC_GANANCIA, gain]), (0, [0xB0, crate::CC_ATAQUE, attack]), (0, [0x90, 60, 100])];
        synth.render(&mut out, &ev, 48_000.0, true, 0, true);
        out.iter().map(|s| s[0] * s[0]).sum()
    }

    #[test]
    fn ganancia_y_ataque_por_nota() {
        let (normal, mitad) = (energia(100, 0, 14_400), energia(71, 0, 14_400));
        // 71 ≈ -6 dB de amplitud → un cuarto de energía.
        assert!((mitad / normal - 0.254).abs() < 0.03, "{}", mitad / normal);
        assert_eq!(energia(0, 0, 4800), 0.0);
        // Con ataque lento los primeros 20 ms suenan mucho menos.
        assert!(energia(100, 100, 960) < energia(100, 0, 960) * 0.2);
    }

    /// Energía de cada bloque de 0,1 s después de tocar y soltar una nota, con o sin pedal.
    fn bloques(ev: &[(usize, MidiEvent)], n: usize) -> Vec<f32> {
        let synth = Synth::default();
        let mut out = vec![[0f32; 2]; 4800 * n];
        synth.render(&mut out, ev, 48_000.0, true, 0, true);
        out.chunks(4800).map(|b| b.iter().map(|s| s[0] * s[0]).sum()).collect()
    }

    #[test]
    fn pedal_de_sustain() {
        let suelta = bloques(&[(0, [0x90, 60, 100]), (4800, [0x80, 60, 0])], 16);
        let pedal = bloques(&[(0, [0xB0, 64, 127]), (0, [0x90, 60, 100]), (4800, [0x80, 60, 0]), (4800 * 6, [0xB0, 64, 0])], 16);
        // Sin pedal la nota se apaga al soltarla; con pedal sigue sonando hasta levantarlo.
        assert!(pedal[5] > suelta[5] * 10.0, "{} {}", pedal[5], suelta[5]);
        assert!(pedal[15] < pedal[5] * 0.01, "{} {}", pedal[15], pedal[5]);
    }
}
