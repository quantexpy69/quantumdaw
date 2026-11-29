//! Efectos MIDI: van en la pista de instrumento antes del instrumento y transforman las notas por
//! bloque, en vivo y al exportar.
//! - **Arpegiador:** las teclas apretadas suenan de a una, al ritmo del tempo (arriba, abajo, arriba y
//!   abajo, al azar o como se tocaron), con figura, octavas, gate, swing y velocidad.
//! - **Acordes:** cada tecla toca un acorde (tipo, inversión, voicing abierto y bajo una octava abajo).
//! - **Velocidad:** escala, suma, curva, mínimo, máximo y un poco al azar.
use crate::{AtomicF32, MidiEvent};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering::Relaxed},
};

/// Cuántas teclas se recuerdan a la vez (arpegiador y acordes).
const TECLAS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipoMidiFx {
    Arpegiador,
    Acordes,
    Velocidad,
}

/// Parámetros de cada tipo: (nombre, mínimo, máximo, por defecto). Los que son una lista se guardan
/// como el número de la opción.
const ARPEGIADOR: [(&str, f32, f32, f32); 6] = [("Modo", 0.0, 4.0, 0.0), ("Figura", 0.0, 5.0, 3.0), ("Octavas", 1.0, 4.0, 1.0), ("Gate %", 10.0, 100.0, 80.0), ("Swing %", 0.0, 75.0, 0.0), ("Velocidad", 0.0, 127.0, 0.0)];
const ACORDES: [(&str, f32, f32, f32); 4] = [("Tipo", 0.0, 9.0, 0.0), ("Inversión", 0.0, 3.0, 0.0), ("Abierto", 0.0, 1.0, 0.0), ("Bajo", 0.0, 1.0, 0.0)];
const VELOCIDAD: [(&str, f32, f32, f32); 6] = [("Escala %", 0.0, 200.0, 100.0), ("Suma", -64.0, 64.0, 0.0), ("Curva", -1.0, 1.0, 0.0), ("Mínimo", 1.0, 127.0, 1.0), ("Máximo", 1.0, 127.0, 127.0), ("Azar", 0.0, 64.0, 0.0)];

/// Opciones de los parámetros que son listas.
pub const MODOS_ARP: [&str; 5] = ["Arriba", "Abajo", "Arriba y abajo", "Al azar", "Como se tocó"];
pub const FIGURAS: [&str; 6] = ["1/4", "1/8", "1/8 T", "1/16", "1/16 T", "1/32"];
/// Largo de cada figura en negras.
const FIGURA_NEGRAS: [f64; 6] = [1.0, 0.5, 1.0 / 3.0, 0.25, 1.0 / 6.0, 0.125];
pub const TIPOS_ACORDE: [&str; 10] = ["Mayor", "Menor", "7", "Maj7", "m7", "Sus2", "Sus4", "Disminuido", "Aumentado", "Quinta"];
const INTERVALOS: [&[i32]; 10] = [&[0, 4, 7], &[0, 3, 7], &[0, 4, 7, 10], &[0, 4, 7, 11], &[0, 3, 7, 10], &[0, 2, 7], &[0, 5, 7], &[0, 3, 6], &[0, 4, 8], &[0, 7, 12]];

impl TipoMidiFx {
    pub const TODOS: [TipoMidiFx; 3] = [TipoMidiFx::Arpegiador, TipoMidiFx::Acordes, TipoMidiFx::Velocidad];
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Arpegiador => "Arpegiador",
            Self::Acordes => "Acordes",
            Self::Velocidad => "Velocidad",
        }
    }
    /// Identificador para guardar.
    pub fn clave(self) -> &'static str {
        match self {
            Self::Arpegiador => "arpegiador",
            Self::Acordes => "acordes",
            Self::Velocidad => "velocidad",
        }
    }
    pub fn de_clave(c: &str) -> Option<Self> {
        Self::TODOS.into_iter().find(|t| t.clave() == c)
    }
    pub fn params(self) -> &'static [(&'static str, f32, f32, f32)] {
        match self {
            Self::Arpegiador => &ARPEGIADOR,
            Self::Acordes => &ACORDES,
            Self::Velocidad => &VELOCIDAD,
        }
    }
    /// Las opciones del parámetro `k`, si es una lista.
    pub fn opciones(self, k: usize) -> Option<&'static [&'static str]> {
        match (self, k) {
            (Self::Arpegiador, 0) => Some(&MODOS_ARP),
            (Self::Arpegiador, 1) => Some(&FIGURAS),
            (Self::Acordes, 0) => Some(&TIPOS_ACORDE),
            _ => None,
        }
    }
}

/// Dónde está el bloque: su posición en negras al empezar, cuántas muestras dura una negra y cuántas
/// muestras tiene el bloque. `sonando`: si el transporte corre (si no, el arpegiador lleva su propio
/// reloj, para tocarlo en vivo).
#[derive(Clone, Copy, Debug)]
pub struct Bloque {
    pub negras: f64,
    pub muestras_negra: f64,
    pub largo: usize,
    pub sonando: bool,
}

#[derive(Default)]
struct Estado {
    /// Teclas apretadas en el orden en que se tocaron: (nota, velocidad).
    apretadas: Vec<(u8, u8)>,
    /// Arpegiador: la nota que suena y en qué negra se apaga; el paso y el sentido.
    sonando: Option<(u8, f64)>,
    paso: usize,
    ultimo_paso: i64,
    reloj: f64,
    /// Acordes: qué notas puso cada tecla.
    acordes: Vec<(u8, Vec<u8>)>,
    azar: u32,
}

/// Un efecto MIDI de la cadena de una pista.
pub struct MidiFx {
    pub tipo: TipoMidiFx,
    pub params: Vec<AtomicF32>,
    pub bypass: AtomicBool,
    estado: Mutex<Estado>,
}

impl MidiFx {
    pub fn new(tipo: TipoMidiFx) -> Self {
        Self { tipo, params: tipo.params().iter().map(|p| AtomicF32::new(p.3)).collect(), bypass: AtomicBool::new(false), estado: Mutex::new(Estado { azar: 0x9E37_79B9, ultimo_paso: i64::MIN, ..Default::default() }) }
    }
    pub fn nombre(&self) -> &'static str {
        self.tipo.nombre()
    }
    fn p(&self, k: usize) -> f32 {
        self.params.get(k).map_or(0.0, |p| p.get())
    }
    /// Una copia con los mismos valores (y estado propio).
    pub fn copia(&self) -> Self {
        let c = Self::new(self.tipo);
        for (a, b) in c.params.iter().zip(&self.params) {
            a.set(b.get());
        }
        c.bypass.store(self.bypass.load(Relaxed), Relaxed);
        c
    }

    /// Transforma los eventos de un bloque (`entrada`, con su muestra dentro del bloque) y deja el
    /// resultado en `salida`, ordenado.
    pub fn procesar(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, b: Bloque) {
        salida.clear();
        if self.bypass.load(Relaxed) {
            salida.extend_from_slice(entrada);
            return;
        }
        // En el hilo de audio no se espera: si la interfaz lo tiene tomado, pasa todo igual.
        let Ok(mut st) = self.estado.try_lock() else {
            salida.extend_from_slice(entrada);
            return;
        };
        match self.tipo {
            TipoMidiFx::Velocidad => self.velocidad(entrada, salida, &mut st),
            TipoMidiFx::Acordes => self.acordes(entrada, salida, &mut st),
            TipoMidiFx::Arpegiador => self.arpegiar(entrada, salida, &mut st, b),
        }
        salida.sort_by_key(|e| (e.0, e.1[0] & 0xF0 == 0x90));
    }

    fn velocidad(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado) {
        let (escala, suma, curva, min, max, azar) = (self.p(0), self.p(1), self.p(2), self.p(3), self.p(4), self.p(5));
        for &(t, mut e) in entrada {
            if e[0] & 0xF0 == 0x90 && e[2] > 0 {
                let x = (e[2] as f32 / 127.0).powf(2f32.powf(-curva * 2.0));
                let ruido = if azar > 0.0 { (siguiente(&mut st.azar) * 2.0 - 1.0) * azar } else { 0.0 };
                let v = x * 127.0 * escala / 100.0 + suma + ruido;
                e[2] = v.round().clamp(min.min(max), max.max(min)).clamp(1.0, 127.0) as u8;
            }
            salida.push((t, e));
        }
    }

    fn acordes(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado) {
        let tipo = (self.p(0).round() as usize).min(INTERVALOS.len() - 1);
        let inversion = self.p(1).round() as usize;
        let (abierto, bajo) = (self.p(2) >= 0.5, self.p(3) >= 0.5);
        for &(t, e) in entrada {
            let estado = e[0] & 0xF0;
            match (estado, e[2]) {
                (0x90, v) if v > 0 => {
                    let mut notas: Vec<i32> = INTERVALOS[tipo].iter().map(|i| e[1] as i32 + i).collect();
                    // Inversión: las de abajo suben una octava, una por una.
                    for k in 0..inversion.min(notas.len().saturating_sub(1)) {
                        notas[k] += 12;
                    }
                    // Abierto: la segunda de abajo sube una octava (voicing más abierto).
                    if abierto && notas.len() >= 3 {
                        notas.sort();
                        notas[1] += 12;
                    }
                    if bajo {
                        notas.push(e[1] as i32 - 12);
                    }
                    let notas: Vec<u8> = notas.into_iter().filter(|n| (0..=127).contains(n)).map(|n| n as u8).collect();
                    for &n in &notas {
                        salida.push((t, [e[0], n, v]));
                    }
                    st.acordes.retain(|(k, _)| *k != e[1]);
                    if st.acordes.len() < TECLAS {
                        st.acordes.push((e[1], notas));
                    }
                }
                (0x80 | 0x90, _) => match st.acordes.iter().position(|(k, _)| *k == e[1]) {
                    Some(i) => {
                        let (_, notas) = st.acordes.remove(i);
                        for n in notas {
                            salida.push((t, [0x80 | (e[0] & 0x0F), n, 0]));
                        }
                    }
                    None => salida.push((t, e)),
                },
                _ => salida.push((t, e)),
            }
        }
    }

    fn arpegiar(&self, entrada: &[(usize, MidiEvent)], salida: &mut Vec<(usize, MidiEvent)>, st: &mut Estado, b: Bloque) {
        let modo = self.p(0).round() as usize;
        let figura = FIGURA_NEGRAS[(self.p(1).round() as usize).min(FIGURA_NEGRAS.len() - 1)];
        let octavas = (self.p(2).round() as usize).clamp(1, 4);
        let gate = (self.p(3) / 100.0).clamp(0.05, 1.0) as f64;
        let swing = (self.p(4) / 100.0).clamp(0.0, 0.75) as f64;
        let vel_fija = self.p(5).round() as u8;
        let mpn = b.muestras_negra.max(1.0);
        // El reloj: el de la canción si suena; si no, uno propio que arranca con la primera tecla.
        let n0 = if b.sonando { b.negras } else { st.reloj };
        let n1 = n0 + b.largo as f64 / mpn;
        let muestra = |negra: f64| (((negra - n0) * mpn).round().max(0.0) as usize).min(b.largo.saturating_sub(1));
        // Las teclas: se apuntan (no suenan solas); lo demás pasa igual.
        let mut cambios: Vec<(usize, bool, u8, u8)> = vec![];
        for &(t, e) in entrada {
            match (e[0] & 0xF0, e[2]) {
                (0x90, v) if v > 0 => cambios.push((t, true, e[1], v)),
                (0x80 | 0x90, _) => cambios.push((t, false, e[1], 0)),
                _ => salida.push((t, e)),
            }
        }
        let aplicar = |st: &mut Estado, hasta: usize, cambios: &mut Vec<(usize, bool, u8, u8)>| {
            while let Some(&(t, on, nota, v)) = cambios.first() {
                if t > hasta {
                    break;
                }
                cambios.remove(0);
                st.apretadas.retain(|(n, _)| *n != nota);
                if on && st.apretadas.len() < TECLAS {
                    st.apretadas.push((nota, v));
                }
            }
        };
        // Si la canción saltó (loop, otro lugar), el arpegiador sigue desde ahí.
        if b.sonando && ((n0 - st.reloj).abs() > 1e-6) {
            st.ultimo_paso = (n0 / figura).ceil() as i64 - 1;
            if let Some((n, _)) = st.sonando.take() {
                salida.push((0, [0x80, n, 0]));
            }
        }
        // Pasos que caen en este bloque: en la grilla de la figura, los impares corridos por el swing.
        let primero = ((n0 / figura).floor() as i64).max(st.ultimo_paso + 1).max((n0 / figura).floor() as i64);
        let mut k = primero;
        loop {
            let base = k as f64 * figura;
            let inicio = base + if k % 2 == 1 { swing * figura * 0.5 } else { 0.0 };
            if inicio >= n1 {
                break;
            }
            if inicio < n0 {
                k += 1;
                continue;
            }
            let t = muestra(inicio);
            aplicar(st, t, &mut cambios);
            // Se apaga la anterior.
            if let Some((n, _)) = st.sonando.take() {
                salida.push((t, [0x80, n, 0]));
            }
            if !st.apretadas.is_empty() {
                let mut lista: Vec<(u8, u8)> = st.apretadas.clone();
                if modo != 4 {
                    lista.sort_by_key(|x| x.0);
                }
                let mut todas: Vec<(u8, u8)> = (0..octavas).flat_map(|o| lista.iter().filter_map(move |&(n, v)| (n as usize + o * 12 <= 127).then_some(((n as usize + o * 12) as u8, v)))).collect();
                if modo == 1 {
                    todas.reverse();
                }
                let largo = todas.len();
                let i = match modo {
                    2 if largo > 1 => {
                        // Arriba y abajo, sin repetir las puntas.
                        let ciclo = 2 * largo - 2;
                        let p = st.paso % ciclo;
                        if p < largo { p } else { ciclo - p }
                    }
                    3 => (siguiente(&mut st.azar) * largo as f32) as usize % largo,
                    _ => st.paso % largo,
                };
                let (n, v) = todas[i.min(largo - 1)];
                let v = if vel_fija > 0 { vel_fija } else { v };
                salida.push((t, [0x90, n, v]));
                st.sonando = Some((n, inicio + figura * gate));
                st.paso += 1;
            } else {
                st.paso = 0;
            }
            st.ultimo_paso = k;
            k += 1;
        }
        aplicar(st, usize::MAX, &mut cambios);
        // Gate: la nota que suena se apaga dentro del bloque si le toca.
        if let Some((n, fin)) = st.sonando
            && fin < n1
        {
            salida.push((muestra(fin.max(n0)), [0x80, n, 0]));
            st.sonando = None;
        }
        // Sin teclas, no queda nada sonando.
        if st.apretadas.is_empty()
            && let Some((n, _)) = st.sonando.take()
        {
            salida.push((b.largo.saturating_sub(1), [0x80, n, 0]));
        }
        if b.sonando {
            st.reloj = n1;
        } else if st.apretadas.is_empty() && st.sonando.is_none() {
            // En vivo, el reloj propio vuelve a empezar con la próxima tecla.
            st.reloj = 0.0;
            st.ultimo_paso = -1;
        } else {
            st.reloj = n1;
        }
    }
}

fn siguiente(s: &mut u32) -> f32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    *s as f32 / u32::MAX as f32
}

/// Pasa eventos por una cadena de efectos MIDI fuera del tiempo real (para «Aplicar a la región»):
/// `eventos` en muestras absolutas, desde 0 hasta `fin`, al tempo `muestras_negra`. Devuelve los
/// eventos resultantes, en muestras absolutas.
pub fn procesar_offline(cadena: &[&MidiFx], eventos: &[(u64, MidiEvent)], fin: u64, muestras_negra: f64) -> Vec<(u64, MidiEvent)> {
    const BLOQUE: usize = 256;
    let mut fuera = vec![];
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let mut pos = 0u64;
    let mut i = 0;
    while pos < fin + BLOQUE as u64 * 4 {
        a.clear();
        while i < eventos.len() && eventos[i].0 < pos + BLOQUE as u64 {
            a.push(((eventos[i].0.saturating_sub(pos)) as usize, eventos[i].1));
            i += 1;
        }
        let bloque = Bloque { negras: pos as f64 / muestras_negra, muestras_negra, largo: BLOQUE, sonando: true };
        for fx in cadena {
            fx.procesar(&a, &mut b, bloque);
            std::mem::swap(&mut a, &mut b);
        }
        fuera.extend(a.iter().map(|&(t, e)| (pos + t as u64, e)));
        pos += BLOQUE as u64;
    }
    fuera
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn bloque(negras: f64, largo: usize) -> Bloque {
        Bloque { negras, muestras_negra: 1000.0, largo, sonando: true }
    }

    #[test]
    fn velocidad_escala_suma_y_limita() {
        let fx = MidiFx::new(TipoMidiFx::Velocidad);
        fx.params[0].set(50.0);
        fx.params[1].set(10.0);
        fx.params[4].set(40.0);
        let mut s = vec![];
        fx.procesar(&[(0, [0x90, 60, 100]), (5, [0x90, 62, 20]), (9, [0x80, 60, 0])], &mut s, bloque(0.0, 64));
        assert_eq!(s, vec![(0, [0x90, 60, 40]), (5, [0x90, 62, 20]), (9, [0x80, 60, 0])]);
    }

    #[test]
    fn acordes_tocan_y_sueltan_las_mismas_notas() {
        let fx = MidiFx::new(TipoMidiFx::Acordes);
        fx.params[0].set(1.0);
        fx.params[1].set(1.0);
        let mut s = vec![];
        fx.procesar(&[(0, [0x90, 60, 90])], &mut s, bloque(0.0, 64));
        let mut on: Vec<u8> = s.iter().map(|e| e.1[1]).collect();
        on.sort();
        // Do menor en primera inversión: Mib, Sol, Do arriba.
        assert_eq!(on, vec![63, 67, 72]);
        fx.procesar(&[(3, [0x80, 60, 0])], &mut s, bloque(0.0, 64));
        let mut off: Vec<u8> = s.iter().map(|e| e.1[1]).collect();
        off.sort();
        assert_eq!(off, on);
        assert!(s.iter().all(|e| e.1[0] & 0xF0 == 0x80));
    }

    #[test]
    fn arpegiador_toca_una_por_figura_hacia_arriba() {
        let fx = MidiFx::new(TipoMidiFx::Arpegiador);
        fx.params[1].set(1.0); // corcheas: un paso cada 500 muestras
        let (mut s, mut todo) = (vec![], vec![]);
        // Un acorde apretado y 4 negras.
        fx.procesar(&[(0, [0x90, 64, 100]), (0, [0x90, 60, 100]), (0, [0x90, 67, 100])], &mut s, bloque(0.0, 1000));
        todo.extend(s.iter().map(|e| e.0 as u64).zip(s.iter().map(|e| e.1)));
        for k in 1..4 {
            fx.procesar(&[], &mut s, bloque(k as f64, 1000));
            todo.extend(s.iter().map(|e| (e.0 + k * 1000) as u64).zip(s.iter().map(|e| e.1)));
        }
        let ons: Vec<(u64, u8)> = todo.iter().filter(|e| e.1[0] == 0x90).map(|e| (e.0, e.1[1])).collect();
        assert_eq!(ons[..4], [(0, 60), (500, 64), (1000, 67), (1500, 60)]);
        assert_eq!(ons.len(), 8);
        // Cada nota se apaga antes de la siguiente (gate 80 %).
        let offs = todo.iter().filter(|e| e.1[0] == 0x80).count();
        assert!(offs >= 7);
    }

    #[test]
    fn arpegiador_sigue_tras_un_salto_atras() {
        let fx = MidiFx::new(TipoMidiFx::Arpegiador);
        fx.params[1].set(0.0); // negras
        let mut s = vec![];
        fx.procesar(&[(0, [0x90, 60, 100])], &mut s, bloque(0.0, 1000));
        fx.procesar(&[], &mut s, bloque(1.0, 1000));
        // El loop vuelve al principio: tiene que volver a sonar en la negra 0.
        fx.procesar(&[], &mut s, bloque(0.0, 1000));
        assert!(s.iter().any(|e| e.0 == 0 && e.1[0] == 0x90), "{s:?}");
    }

    #[test]
    fn aplicar_a_notas_fuera_del_tiempo_real() {
        let arp = MidiFx::new(TipoMidiFx::Arpegiador);
        arp.params[1].set(0.0); // negras
        let eventos = vec![(0, [0x90, 60, 100]), (0, [0x90, 64, 100]), (4000, [0x80, 60, 0]), (4000, [0x80, 64, 0])];
        let r = procesar_offline(&[&arp], &eventos, 4000, 1000.0);
        let ons: Vec<(u64, u8)> = r.iter().filter(|e| e.1[0] == 0x90).map(|e| (e.0, e.1[1])).collect();
        assert_eq!(ons, vec![(0, 60), (1000, 64), (2000, 60), (3000, 64)]);
    }
}
