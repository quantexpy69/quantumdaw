//! Una pista de la canción (sin interfaz): sus regiones, efectos, instrumento, envíos, entrada y
//! automatización, y el nodo que le da al motor de audio. La usan la interfaz de Slint y la de GTK.
use engine::{Clip, Fx, Node, Params, Sampler, Synth};
use std::sync::Arc;

/// Entrada de una pista de audio.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EntradaAudio {
    Ninguna,
    /// Un canal (desde 0).
    Mono(usize),
    /// Un par: el canal y el siguiente.
    Estereo(usize),
}

impl EntradaAudio {
    /// Canales (izquierdo, derecho) para el motor, si la interfaz los tiene.
    pub fn canales(self, canales: usize) -> Option<(usize, usize)> {
        match self {
            Self::Ninguna => None,
            Self::Mono(k) if k < canales => Some((k, k)),
            Self::Estereo(k) if k + 1 < canales => Some((k, k + 1)),
            // Un par en una interfaz de una sola entrada: esa entrada en los dos lados.
            Self::Estereo(0) if canales == 1 => Some((0, 0)),
            _ => None,
        }
    }

    pub fn etiqueta(self) -> String {
        match self {
            Self::Ninguna => "Sin entrada".into(),
            Self::Mono(k) => format!("Entrada {}", k + 1),
            Self::Estereo(k) => format!("Entradas {}+{}", k + 1, k + 2),
        }
    }

    /// Todas las que permite una interfaz de `canales` entradas: los pares estéreo, cada canal
    /// suelto y ninguna.
    pub fn opciones(canales: usize) -> Vec<Self> {
        let mut v: Vec<Self> = (0..canales.saturating_sub(1)).step_by(2).map(Self::Estereo).collect();
        v.extend((0..canales).map(Self::Mono));
        v.push(Self::Ninguna);
        v
    }

    /// Para el proyecto: primer canal (`input`) y si es estéreo; `u16::MAX` = ninguna.
    pub fn a_proyecto(self) -> (u16, bool) {
        match self {
            Self::Ninguna => (u16::MAX, true),
            Self::Mono(k) => (k as u16, false),
            Self::Estereo(k) => (k as u16, true),
        }
    }

    pub fn de_proyecto(input: u16, estereo: bool) -> Self {
        match (input, estereo) {
            (u16::MAX, _) => Self::Ninguna,
            (k, true) => Self::Estereo(k as usize),
            (k, false) => Self::Mono(k as usize),
        }
    }
}

/// Colores de pista: vivos y bien distintos entre sí, para que cada pista se reconozca de lejos
/// sobre el fondo gris oscuro.
pub const COLORES: [u32; 12] = [
    0xFF4D5E, 0xFF8A2E, 0xFFC531, 0x7ED646, 0x22D3A0, 0x25C2F2, 0x4E86FF, 0x8F6BFF, 0xD45CF0,
    0xFF5FA8, 0xB8E04A, 0xF0A070,
];

/// La paleta de antes (apagada): las pistas con uno de estos colores pasan al vivo que le
/// corresponde al abrir la canción.
const COLORES_ANTES: [(u32, u32); 10] = [
    (0xB4555C, 0xFF4D5E),
    (0xC0883F, 0xFF8A2E),
    (0x6A9C62, 0x7ED646),
    (0x4C8FA6, 0x25C2F2),
    (0x7B70AE, 0x8F6BFF),
    (0xA06A88, 0xFF5FA8),
    (0xB07A50, 0xF0A070),
    (0x5B80B4, 0x4E86FF),
    (0x8C9A52, 0xB8E04A),
    (0x4E978C, 0x22D3A0),
];

/// El color vivo que reemplaza a uno de la paleta de antes (los demás quedan igual).
pub fn color_vivo(c: u32) -> u32 {
    COLORES_ANTES.iter().find(|(a, _)| *a == c).map_or(c, |(_, n)| *n)
}

/// Una pista: sus parámetros (compartidos con el hilo de audio) y sus regiones.
#[derive(Clone)]
pub struct Pista {
    /// Envíos (pista destino, ganancia lineal, después del fader), salida a un bus (o al master)
    /// y si es una pista bus.
    pub envios: Vec<(usize, f32)>,
    /// Cómo es cada envío (mismo orden que `envios`; si falta, 0): `ENVIO_PRE` antes del fader,
    /// `ENVIO_APAGADO` no manda nada.
    pub envios_modo: Vec<u8>,
    pub salida: Option<usize>,
    pub bus: bool,
    pub nombre: String,
    pub color: u32,
    pub params: Arc<Params>,
    pub clips: Vec<Clip>,
    pub fx: Vec<Arc<Fx>>,
    pub tipo: TipoPista,
    /// Alto en el arreglo (píxeles) y si está entre las pistas elegidas.
    pub alto: f32,
    pub marcada: bool,
    /// Instrumento de una pista de instrumento: sintetizador o librería (sampler SFZ).
    pub synth: Option<Arc<Synth>>,
    pub sampler: Option<Arc<Sampler>>,
    /// Instrumento de un plugin LV2 (tiene prioridad sobre el sampler y el sintetizador).
    pub plugin: Option<Arc<Fx>>,
    /// Librería cargada (id del catálogo) y la pista tal como se abrió de disco (para no perder
    /// al guardar lo que esta interfaz todavía no edita).
    pub libreria: Option<String>,
    /// Qué instrumento de esa librería suena y con qué controles.
    pub ajuste: crate::librerias::Ajuste,
    pub original: Option<project::TrackState>,
    /// Automatización (frame, valor): volumen como posición del fader 0..1 y panorama -1..1; si está
    /// a la vista y cuál se edita (0 volumen, 1 panorama).
    pub vol_auto: Vec<(u64, f32)>,
    pub pan_auto: Vec<(u64, f32)>,
    /// Los tramos doblados de esas dos líneas (los demás van en línea recta).
    pub vol_curvas: engine::curvas::Curvas,
    pub pan_curvas: engine::curvas::Curvas,
    /// Curva de tono (frames, 0..1 = −12..+12 semitonos): cambia el tono de sus regiones de audio.
    pub tono_auto: Vec<(u64, f32)>,
    pub auto_visible: bool,
    pub auto_param: u8,
    /// Automatización apagada (modo Off): los puntos quedan pero no mueven nada.
    pub auto_apagada: bool,
    /// Automatización en «Escribir»: mientras suena, el volumen (y el panorama) quedan como puntos.
    pub auto_escribir: bool,
    /// Modo de automatización (`AUTO_LEER`… `AUTO_APAGADA`); `auto_apagada` y `auto_escribir`
    /// se derivan de él con `poner_modo_auto`.
    pub modo_auto: u8,
    /// Entrada de la interfaz que graba y escucha (pistas de audio) y teclado MIDI que la toca
    /// (pistas de instrumento; `None`: todos).
    pub entrada: EntradaAudio,
    pub teclado: Option<String>,
    /// Grupo al que pertenece (índice en los grupos de la canción).
    pub grupo: Option<usize>,
    /// Carpeta que la contiene (índice en las carpetas de la canción).
    pub carpeta: Option<usize>,
    /// VCA que la controla (índice en los VCA de la canción).
    pub vca: Option<usize>,
    /// Fijada arriba del arreglo: queda a la vista aunque se desplacen las demás.
    pub fijada: bool,
    /// Imagen de referencia («bateria», «guitarra», «voz»…; vacío: ninguna).
    pub icono: String,
    /// Desactivada: no suena (queda en mute) y se ve apagada.
    pub desactivada: bool,
    /// Automatización de parámetros de efectos de la pista.
    pub fx_auto: Vec<AutoFx>,
    /// Efectos MIDI (pistas de instrumento), antes del instrumento.
    pub midi_fx: Vec<Arc<engine::midi_fx::MidiFx>>,
    /// Canal MIDI que escucha del teclado (1..16; 0 = todos).
    pub canal_entrada: u8,
    /// Pista de instrumento que toca lo de esta pista (MIDI a otra pista).
    pub midi_a: Option<usize>,
    /// Salida MIDI externa (nombre del puerto; vacío = ninguna) y su canal (1..16).
    pub salida_midi: String,
    pub canal_salida: u8,
    /// Corrimiento de la salida MIDI en ms (negativo: antes), sobre la latencia del audio.
    pub retardo_salida_ms: f32,
    /// Bus de una carpeta (índice de la carpeta): no se ve en el arreglo (la carpeta es su fila) y
    /// las pistas de la carpeta salen a él.
    pub bus_de: Option<usize>,
    /// La salida que tenía antes de entrar a una carpeta con bus (para devolverla al salir).
    pub salida_antes: Option<Option<usize>>,
    /// Tomas guardadas (cada una, sus regiones) y si se ven sus carriles bajo la pista.
    pub tomas: Vec<Vec<Clip>>,
    pub tomas_visibles: bool,
    /// Alto de cada carril de tomas (entre `ALTO_TOMA_MIN` y `ALTO_TOMA_MAX`).
    pub alto_toma: f32,
    /// Playlist activa (su nombre) y las otras: versiones completas de las regiones de la pista.
    pub playlist: String,
    pub playlists: Vec<(String, Vec<Clip>)>,
}

/// Fader VCA: multiplica el volumen de sus pistas (sus faders no se mueven).
#[derive(Clone, Debug, PartialEq)]
pub struct Vca {
    pub nombre: String,
    pub color: u32,
    pub ganancia: f32,
    pub mute: bool,
}

/// Crea un VCA con las pistas `elegidas` (las saca del que tuvieran) y devuelve su índice.
pub fn crear_vca(pistas: &mut [Pista], vcas: &mut Vec<Vca>, elegidas: &[usize]) -> Option<usize> {
    let elegidas: Vec<usize> = elegidas.iter().copied().filter(|&k| k < pistas.len()).collect();
    if elegidas.is_empty() {
        return None;
    }
    let mut n = vcas.len() + 1;
    while vcas.iter().any(|v| v.nombre == format!("VCA {n}")) {
        n += 1;
    }
    vcas.push(Vca { nombre: format!("VCA {n}"), color: COLORES[(vcas.len() * 3 + 1) % COLORES.len()], ganancia: 1.0, mute: false });
    let v = vcas.len() - 1;
    for &k in &elegidas {
        pistas[k].vca = Some(v);
    }
    limpiar_vcas(pistas, vcas);
    pistas[elegidas[0]].vca
}

/// Borra el VCA `v` (sus pistas quedan sin VCA).
pub fn quitar_vca(pistas: &mut [Pista], vcas: &mut Vec<Vca>, v: usize) {
    for p in pistas.iter_mut().filter(|p| p.vca == Some(v)) {
        p.vca = None;
    }
    limpiar_vcas(pistas, vcas);
}

/// Borra los VCA sin pistas y vuelve a numerar.
pub fn limpiar_vcas(pistas: &mut [Pista], vcas: &mut Vec<Vca>) {
    let mut nuevo = vec![None; vcas.len()];
    let mut quedan = vec![];
    for (v, vca) in vcas.iter().enumerate() {
        if pistas.iter().any(|p| p.vca == Some(v)) {
            nuevo[v] = Some(quedan.len());
            quedan.push(vca.clone());
        }
    }
    for p in pistas.iter_mut() {
        p.vca = p.vca.and_then(|v| nuevo.get(v).copied().flatten());
    }
    *vcas = quedan;
}

/// El multiplicador de volumen que le toca a la pista por su VCA.
pub fn factor_vca(p: &Pista, vcas: &[Vca]) -> f32 {
    match p.vca.and_then(|v| vcas.get(v)) {
        Some(v) if v.mute => 0.0,
        Some(v) => v.ganancia,
        None => 1.0,
    }
}

/// Automatización de un parámetro de un efecto de la pista: puntos (frame, 0..1 sobre el rango del
/// parámetro).
#[derive(Clone)]
pub struct AutoFx {
    pub fx: Arc<Fx>,
    pub param: usize,
    pub puntos: Vec<(u64, f32)>,
    pub curvas: engine::curvas::Curvas,
}

impl Pista {
    /// Los puntos del carril de automatización `param`: 0 volumen, 1 panorama, 2 en adelante los
    /// parámetros de efectos (`fx_auto[param − 2]`).
    pub fn puntos_auto(&self, param: u8) -> &Vec<(u64, f32)> {
        match param {
            0 => &self.vol_auto,
            1 => &self.pan_auto,
            n => self.fx_auto.get(n as usize - 2).map_or(&self.vol_auto, |a| &a.puntos),
        }
    }
    pub fn puntos_auto_mut(&mut self, param: u8) -> &mut Vec<(u64, f32)> {
        match param {
            0 => &mut self.vol_auto,
            1 => &mut self.pan_auto,
            n if (n as usize - 2) < self.fx_auto.len() => &mut self.fx_auto[n as usize - 2].puntos,
            _ => &mut self.vol_auto,
        }
    }
    /// Los tramos doblados del carril `param` (ver `puntos_auto`).
    pub fn curvas_auto(&self, param: u8) -> &engine::curvas::Curvas {
        match param {
            0 => &self.vol_curvas,
            1 => &self.pan_curvas,
            n => self.fx_auto.get(n as usize - 2).map_or(&self.vol_curvas, |a| &a.curvas),
        }
    }
    pub fn curvas_auto_mut(&mut self, param: u8) -> &mut engine::curvas::Curvas {
        match param {
            1 => &mut self.pan_curvas,
            n if n >= 2 && (n as usize - 2) < self.fx_auto.len() => &mut self.fx_auto[n as usize - 2].curvas,
            _ => &mut self.vol_curvas,
        }
    }
    /// Fundido de toda la pista en su línea de volumen: `largo` frames desde donde empieza su primera
    /// región (`entrada`) o hasta donde termina la última. Lo que ya había en ese tramo se reemplaza;
    /// el resto de la línea queda como está. Devuelve si había algo para fundir.
    pub fn fundido_de_pista(&mut self, entrada: bool, largo: u64, curva: engine::curvas::Curva) -> bool {
        use engine::curvas::{podar, poner_curva, valor_en};
        let (Some(a), Some(z)) = (self.clips.iter().map(|c| c.start).min(), self.clips.iter().map(|c| c.end()).max()) else { return false };
        let largo = largo.clamp(1, (z - a).max(1));
        let (d, h) = if entrada { (a, a + largo) } else { (z - largo, z) };
        // El volumen en la punta que no se funde: el de la línea ahí, o el del fader.
        let punta = if entrada { h } else { d };
        let fader = engine::fader_pos(self.params.gain.get());
        // (Con un fundido de antes el fader puede haber quedado abajo: vale el tope de la línea.)
        let tope = self.vol_auto.iter().map(|p| p.1).fold(0f32, f32::max);
        let v = [valor_en(&self.vol_auto, &self.vol_curvas, punta).unwrap_or(0.0), if self.vol_auto.is_empty() { fader } else { tope }].into_iter().find(|v| *v > 1e-3).unwrap_or(engine::fader_pos(1.0));
        self.vol_auto.retain(|p| p.0 < d || p.0 > h);
        self.vol_auto.extend(if entrada { [(d, 0.0), (h, v)] } else { [(d, v), (h, 0.0)] });
        self.vol_auto.sort_by_key(|p| p.0);
        podar(&mut self.vol_curvas, &self.vol_auto);
        poner_curva(&mut self.vol_curvas, d, curva);
        self.auto_param = 0;
        self.auto_visible = true;
        true
    }
    /// Nombre del carril de automatización `param` («Volumen», «EQ · Corte»…).
    pub fn nombre_auto(&self, param: u8) -> String {
        match param {
            0 => "Volumen".into(),
            1 => "Panorama".into(),
            n => self.fx_auto.get(n as usize - 2).map_or("Volumen".into(), |a| format!("{} · {}", a.fx.nombre(), a.fx.defs().get(a.param).map_or("?", |d| d.0))),
        }
    }
    /// El carril para el parámetro `param` del efecto `fx` (lo crea si no estaba, con un punto en el
    /// valor actual al principio) y su número de carril.
    pub fn carril_fx(&mut self, fx: &Arc<Fx>, param: usize) -> u8 {
        if let Some(i) = self.fx_auto.iter().position(|a| Arc::ptr_eq(&a.fx, fx) && a.param == param) {
            return (i + 2) as u8;
        }
        self.fx_auto.push(AutoFx { fx: fx.clone(), param, puntos: vec![], curvas: vec![] });
        (self.fx_auto.len() + 1) as u8
    }
    /// ¿Tiene algo de automatización que leer?
    pub fn tiene_auto(&self) -> bool {
        !self.vol_auto.is_empty() || !self.pan_auto.is_empty() || self.fx_auto.iter().any(|a| !a.puntos.is_empty())
    }
}

/// Envío antes del fader (bit de `Pista::envios_modo`).
pub const ENVIO_PRE: u8 = 1;
/// Envío apagado (bit de `Pista::envios_modo`).
pub const ENVIO_APAGADO: u8 = 2;

impl Pista {
    /// Cómo es el envío `i` (`ENVIO_PRE`, `ENVIO_APAGADO`).
    pub fn modo_envio(&self, i: usize) -> u8 {
        self.envios_modo.get(i).copied().unwrap_or(0)
    }
    /// Cambia el bit `bit` del envío `i`.
    pub fn alternar_envio(&mut self, i: usize, bit: u8) {
        if i >= self.envios.len() {
            return;
        }
        self.envios_modo.resize(self.envios.len(), 0);
        self.envios_modo[i] ^= bit;
    }
    /// Quita el envío `i` (y su modo).
    pub fn quitar_envio(&mut self, i: usize) {
        if i < self.envios.len() {
            self.envios.remove(i);
            if i < self.envios_modo.len() {
                self.envios_modo.remove(i);
            }
        }
    }
}

/// A las pistas de audio `ks` (en orden) les da entradas seguidas desde el canal 0: una por pista
/// (mono) o un par por pista (`estereo`). Las que no entran en `canales` quedan como estaban.
/// Devuelve cuántas cambió.
pub fn entradas_seguidas(pistas: &mut [Pista], ks: &[usize], canales: usize, estereo: bool) -> usize {
    let mut siguiente = 0;
    let mut hechas = 0;
    for &k in ks {
        let Some(p) = pistas.get_mut(k).filter(|p| p.tipo == TipoPista::Audio && !p.bus) else { continue };
        let ancho = if estereo { 2 } else { 1 };
        if siguiente + ancho > canales {
            break;
        }
        p.entrada = if estereo { EntradaAudio::Estereo(siguiente) } else { EntradaAudio::Mono(siguiente) };
        siguiente += ancho;
        hechas += 1;
    }
    hechas
}

#[cfg(test)]
mod pruebas_entradas {
    use super::*;

    #[test]
    fn entradas_seguidas_a_las_elegidas() {
        let mut p: Vec<Pista> = (0..5).map(|i| Pista::nueva(format!("P{i}"), 0, TipoPista::Audio, vec![])).collect();
        assert_eq!(entradas_seguidas(&mut p, &[0, 2, 3, 4], 3, false), 3);
        assert_eq!((p[0].entrada, p[2].entrada, p[3].entrada), (EntradaAudio::Mono(0), EntradaAudio::Mono(1), EntradaAudio::Mono(2)));
        assert_eq!(p[4].entrada, EntradaAudio::Estereo(0), "no entraba: queda como estaba");
        assert_eq!(entradas_seguidas(&mut p, &[1, 4], 4, true), 2);
        assert_eq!(p[4].entrada, EntradaAudio::Estereo(2));
    }
}

/// Alto de cada carril de tomas (bajo la pista, cuando se ven).
pub const ALTO_TOMA: f32 = 34.0;
pub const ALTO_TOMA_MIN: f32 = 18.0;
pub const ALTO_TOMA_MAX: f32 = 96.0;

impl Pista {
    /// Alto de la fila entera: la pista y, si se ven, sus carriles de tomas.
    pub fn alto_fila(&self) -> f32 {
        // Las pistas de instrumento y MIDI no muestran tomas.
        self.alto + if self.tomas_visibles && self.tipo != TipoPista::Instrumento { self.tomas.len() as f32 * self.alto_toma } else { 0.0 }
    }
}

/// Las pistas fijadas arriba: (pista, y desde la regla, alto) y el alto de esa zona.
pub fn fijas(pistas: &[Pista]) -> (Vec<(usize, f64, f64)>, f64) {
    let mut y = 0.0;
    let v = pistas
        .iter()
        .enumerate()
        .filter(|(_, p)| p.fijada)
        .map(|(k, p)| {
            let f = (k, y, p.alto as f64);
            y += p.alto_fila() as f64;
            f
        })
        .collect();
    (v, y)
}

/// Carpeta de pistas: una fila que agrupa pistas seguidas y se pliega para ocultarlas (siguen
/// sonando). Mute y solo de la carpeta van a todas sus pistas.
#[derive(Clone, Debug, PartialEq)]
pub struct Carpeta {
    pub nombre: String,
    pub color: u32,
    pub plegada: bool,
}

/// Alto de la fila de una carpeta.
pub const ALTO_CARPETA: f32 = 30.0;

/// Disposición vertical del arreglo (desde 0): por pista, su y y su alto visible (0 si su carpeta
/// está plegada); y la fila de cada carpeta (carpeta, y), justo antes de su primera pista.
pub fn disposicion(pistas: &[Pista], carpetas: &[Carpeta]) -> (Vec<(f64, f64)>, Vec<(usize, f64)>) {
    let (mut filas, mut cabeceras, mut y) = (Vec::with_capacity(pistas.len()), vec![], 0.0);
    for (k, p) in pistas.iter().enumerate() {
        if let Some(c) = p.carpeta.filter(|&c| c < carpetas.len())
            && (k == 0 || pistas[k - 1].carpeta != Some(c))
        {
            cabeceras.push((c, y));
            y += ALTO_CARPETA as f64;
        }
        // Las fijadas van en su propia zona (ver `fijas`); las de una carpeta plegada no se ven.
        // El alto es el de la pista; sus carriles de tomas (si se ven) van debajo.
        let oculta = p.fijada || p.bus_de.is_some() || p.carpeta.and_then(|c| carpetas.get(c)).is_some_and(|c| c.plegada);
        filas.push((y, if oculta { 0.0 } else { p.alto as f64 }));
        y += if oculta { 0.0 } else { p.alto_fila() as f64 };
    }
    (filas, cabeceras)
}

/// Alto total del arreglo (pistas visibles con sus carriles de tomas y filas de carpeta).
pub fn alto_total(pistas: &[Pista], carpetas: &[Carpeta]) -> f64 {
    let (filas, cabeceras) = disposicion(pistas, carpetas);
    let fin = filas.iter().zip(pistas).filter(|((_, h), _)| *h > 0.0).map(|((y, _), p)| y + p.alto_fila() as f64).fold(0.0, f64::max);
    fin.max(cabeceras.last().map_or(0.0, |&(_, y)| y + ALTO_CARPETA as f64))
}

/// Pone en una carpeta nueva las pistas de `desde` a `hasta` (seguidas; las saca de la que tuvieran)
/// y devuelve su índice.
pub fn crear_carpeta(pistas: &mut [Pista], carpetas: &mut Vec<Carpeta>, desde: usize, hasta: usize) -> Option<usize> {
    let (a, b) = (desde.min(hasta), desde.max(hasta).min(pistas.len().checked_sub(1)?));
    let mut n = carpetas.len() + 1;
    while carpetas.iter().any(|c| c.nombre == format!("Carpeta {n}")) {
        n += 1;
    }
    carpetas.push(Carpeta { nombre: format!("Carpeta {n}"), color: COLORES[(carpetas.len() * 5 + 4) % COLORES.len()], plegada: false });
    let c = carpetas.len() - 1;
    for p in pistas.iter_mut().take(b + 1).skip(a) {
        p.carpeta = Some(c);
    }
    limpiar_carpetas(pistas, carpetas);
    pistas[a].carpeta
}

/// Quita la carpeta `c` (sus pistas quedan sueltas).
pub fn quitar_carpeta(pistas: &mut [Pista], carpetas: &mut Vec<Carpeta>, c: usize) {
    for p in pistas.iter_mut().filter(|p| p.carpeta == Some(c)) {
        p.carpeta = None;
    }
    limpiar_carpetas(pistas, carpetas);
}

/// Cada carpeta queda con un solo tramo de pistas seguidas (las de otros tramos salen), se borran
/// las vacías y se vuelven a numerar.
pub fn limpiar_carpetas(pistas: &mut [Pista], carpetas: &mut Vec<Carpeta>) {
    let mut vista = vec![false; carpetas.len()];
    let mut k = 0;
    while k < pistas.len() {
        match pistas[k].carpeta.filter(|&c| c < carpetas.len()) {
            Some(c) => {
                let fin = (k..pistas.len()).find(|&i| pistas[i].carpeta != Some(c)).unwrap_or(pistas.len());
                if vista[c] {
                    for p in &mut pistas[k..fin] {
                        p.carpeta = None;
                    }
                }
                vista[c] = true;
                k = fin;
            }
            None => {
                pistas[k].carpeta = None;
                k += 1;
            }
        }
    }
    let mut nuevo = vec![None; carpetas.len()];
    let mut quedan = vec![];
    for (c, carpeta) in carpetas.iter().enumerate() {
        if vista[c] {
            nuevo[c] = Some(quedan.len());
            quedan.push(carpeta.clone());
        }
    }
    for p in pistas.iter_mut() {
        p.carpeta = p.carpeta.and_then(|c| nuevo.get(c).copied().flatten());
        // El bus de una carpeta que ya no existe queda como un bus común.
        p.bus_de = p.bus_de.and_then(|c| nuevo.get(c).copied().flatten());
    }
    *carpetas = quedan;
}

/// El bus de la carpeta `c` (índice de la pista), si tiene.
pub fn bus_de_carpeta(pistas: &[Pista], c: usize) -> Option<usize> {
    pistas.iter().position(|p| p.bus && p.bus_de == Some(c))
}

/// Le da a la carpeta `c` su bus: una pista bus al final de la lista (así se procesa después de las
/// de la carpeta), con el nombre y el color de la carpeta. Devuelve su índice.
pub fn crear_bus_de_carpeta(pistas: &mut Vec<Pista>, carpetas: &[Carpeta], c: usize) -> Option<usize> {
    if let Some(b) = bus_de_carpeta(pistas, c) {
        return Some(b);
    }
    let carpeta = carpetas.get(c)?;
    let mut b = Pista::nueva(carpeta.nombre.clone(), carpeta.color, TipoPista::Audio, vec![]);
    b.bus = true;
    b.bus_de = Some(c);
    b.entrada = EntradaAudio::Ninguna;
    pistas.push(b);
    let k = pistas.len() - 1;
    rutear_carpetas(pistas, carpetas);
    Some(k)
}

/// Las pistas de una carpeta con bus salen a él (guardando la salida que tenían); las que salieron
/// de la carpeta vuelven a su salida de antes. El bus toma el nombre de su carpeta.
/// Mueve las pistas `mover` (índices) para que queden juntas antes de la que estaba en `destino`
/// (`pistas.len()`: al final), en el orden que tenían. Corrige las salidas y los envíos a buses que
/// apuntan por índice. Devuelve, por cada índice viejo, su índice nuevo.
pub fn mover_pistas(pistas: &mut Vec<Pista>, mover: &[usize], destino: usize) -> Vec<usize> {
    let n = pistas.len();
    let mut elegidas: Vec<usize> = mover.iter().copied().filter(|&k| k < n).collect();
    elegidas.sort_unstable();
    elegidas.dedup();
    let destino = destino.min(n);
    let resto = |rango: std::ops::Range<usize>| rango.filter(|k| !elegidas.contains(k)).collect::<Vec<_>>();
    let orden: Vec<usize> = resto(0..destino).into_iter().chain(elegidas.iter().copied()).chain(resto(destino..n)).collect();
    let mut nuevo = vec![0; n];
    for (i, &viejo) in orden.iter().enumerate() {
        nuevo[viejo] = i;
    }
    let mut viejas: Vec<Option<Pista>> = std::mem::take(pistas).into_iter().map(Some).collect();
    *pistas = orden.iter().map(|&k| viejas[k].take().expect("cada pista una vez")).collect();
    for p in pistas.iter_mut() {
        p.salida = p.salida.map(|s| nuevo.get(s).copied().unwrap_or(s));
        p.midi_a = p.midi_a.map(|s| nuevo.get(s).copied().unwrap_or(s));
        p.salida_antes = p.salida_antes.map(|a| a.map(|s| nuevo.get(s).copied().unwrap_or(s)));
        for e in p.envios.iter_mut() {
            e.0 = nuevo.get(e.0).copied().unwrap_or(e.0);
        }
    }
    nuevo
}

/// Pone una pista nueva en `donde` y acomoda lo que apunta a otras (salidas, envíos y ruteo MIDI).
/// Devuelve dónde quedó.
pub fn insertar(pistas: &mut Vec<Pista>, donde: usize, p: Pista) -> usize {
    pistas.push(p);
    let ultima = pistas.len() - 1;
    mover_pistas(pistas, &[ultima], donde.min(ultima))[ultima]
}

pub fn rutear_carpetas(pistas: &mut [Pista], carpetas: &[Carpeta]) {
    let buses: Vec<Option<usize>> = (0..carpetas.len()).map(|c| bus_de_carpeta(pistas, c)).collect();
    for (c, b) in buses.iter().enumerate() {
        if let (Some(b), Some(car)) = (b, carpetas.get(c)) {
            pistas[*b].nombre = car.nombre.clone();
        }
    }
    let es_bus_de_carpeta: Vec<bool> = pistas.iter().map(|p| p.bus_de.is_some()).collect();
    for (i, p) in pistas.iter_mut().enumerate() {
        if p.bus_de.is_some() {
            continue;
        }
        match p.carpeta.and_then(|c| buses.get(c).copied().flatten()).filter(|&b| b != i) {
            Some(b) => {
                if p.salida != Some(b) {
                    if p.salida_antes.is_none() {
                        p.salida_antes = Some(p.salida);
                    }
                    p.salida = Some(b);
                }
            }
            None => {
                // Salía al bus de una carpeta en la que ya no está: vuelve a lo de antes.
                if p.salida.is_some_and(|s| es_bus_de_carpeta.get(s).copied().unwrap_or(false)) {
                    p.salida = p.salida_antes.take().flatten();
                }
            }
        }
    }
}

#[cfg(test)]
mod pruebas_carpeta_bus {
    use super::*;

    #[test]
    fn las_pistas_de_la_carpeta_salen_a_su_bus_y_vuelven() {
        let mut p: Vec<Pista> = (0..4).map(|i| Pista::nueva(format!("P{i}"), 0, TipoPista::Audio, vec![])).collect();
        let mut c = vec![];
        let car = crear_carpeta(&mut p, &mut c, 1, 2).unwrap();
        let b = crear_bus_de_carpeta(&mut p, &c, car).unwrap();
        assert_eq!(b, 4);
        assert_eq!((p[0].salida, p[1].salida, p[2].salida, p[3].salida), (None, Some(4), Some(4), None));
        // El bus no se ve en el arreglo (su fila es la de la carpeta).
        assert_eq!(disposicion(&p, &c).0[4].1, 0.0);
        // La pista 2 sale de la carpeta: vuelve al master.
        p[2].carpeta = None;
        rutear_carpetas(&mut p, &c);
        assert_eq!((p[1].salida, p[2].salida), (Some(4), None));
        // Sin pistas, la carpeta desaparece y su bus queda como un bus común.
        p[1].carpeta = None;
        limpiar_carpetas(&mut p, &mut c);
        assert!(c.is_empty() && p[4].bus && p[4].bus_de.is_none());
    }
}

/// Las pistas de la carpeta `c`.
pub fn de_la_carpeta(pistas: &[Pista], c: usize) -> Vec<usize> {
    pistas.iter().enumerate().filter(|(_, p)| p.carpeta == Some(c)).map(|(i, _)| i).collect()
}

/// Grupo de pistas: mute, solo, grabar, monitoreo y volumen van juntos; con `edicion`, también
/// las ediciones de las regiones que empiezan juntas (mover, recortar, cortar, borrar).
#[derive(Clone, Debug, PartialEq)]
pub struct Grupo {
    pub nombre: String,
    pub color: u32,
    pub edicion: bool,
}

/// Agrupa las pistas `elegidas` en un grupo nuevo (las saca del que tuvieran) y devuelve su índice.
/// Con menos de dos pistas no hace nada.
pub fn agrupar(pistas: &mut [Pista], grupos: &mut Vec<Grupo>, elegidas: &[usize]) -> Option<usize> {
    let elegidas: Vec<usize> = elegidas.iter().copied().filter(|&k| k < pistas.len()).collect();
    if elegidas.len() < 2 {
        return None;
    }
    // Un nombre que no esté usado: «Grupo 1», «Grupo 2»…
    let mut n = grupos.len() + 1;
    while grupos.iter().any(|g| g.nombre == format!("Grupo {n}")) {
        n += 1;
    }
    grupos.push(Grupo { nombre: format!("Grupo {n}"), color: COLORES[(grupos.len() * 3 + 2) % COLORES.len()], edicion: true });
    let g = grupos.len() - 1;
    for &k in &elegidas {
        pistas[k].grupo = Some(g);
    }
    limpiar_grupos(pistas, grupos);
    pistas[elegidas[0]].grupo
}

/// Saca las pistas `elegidas` de su grupo (los grupos que quedan con menos de dos pistas se borran).
pub fn desagrupar(pistas: &mut [Pista], grupos: &mut Vec<Grupo>, elegidas: &[usize]) {
    for &k in elegidas {
        if let Some(p) = pistas.get_mut(k) {
            p.grupo = None;
        }
    }
    limpiar_grupos(pistas, grupos);
}

/// Borra los grupos con menos de dos pistas y vuelve a numerar los que quedan.
pub fn limpiar_grupos(pistas: &mut [Pista], grupos: &mut Vec<Grupo>) {
    let cuenta = |g: usize, pistas: &[Pista]| pistas.iter().filter(|p| p.grupo == Some(g)).count();
    let mut nuevo = vec![None; grupos.len()];
    let mut quedan = vec![];
    for (g, grupo) in grupos.iter().enumerate() {
        if cuenta(g, pistas) >= 2 {
            nuevo[g] = Some(quedan.len());
            quedan.push(grupo.clone());
        }
    }
    for p in pistas.iter_mut() {
        p.grupo = p.grupo.and_then(|g| nuevo.get(g).copied().flatten());
    }
    *grupos = quedan;
}

/// Las pistas que van con la `k`: todas las de su grupo (ella incluida) o solo ella.
pub fn del_grupo(pistas: &[Pista], k: usize) -> Vec<usize> {
    match pistas.get(k).and_then(|p| p.grupo) {
        Some(g) => pistas.iter().enumerate().filter(|(_, p)| p.grupo == Some(g)).map(|(i, _)| i).collect(),
        None => vec![k],
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipoPista {
    Audio,
    Instrumento,
    Video,
}

/// Alto de una pista nueva y límites al cambiarlo con Ctrl+rueda.
/// Modos de automatización: leer, Touch (escribe mientras se mueve), Latch (escribe desde que se
/// mueve hasta parar), Escribir (todo el paso), Trim (sube o baja la curva que había) y apagada.
pub const AUTO_LEER: u8 = 0;
pub const AUTO_TOUCH: u8 = 1;
pub const AUTO_LATCH: u8 = 2;
pub const AUTO_ESCRIBIR: u8 = 3;
pub const AUTO_TRIM: u8 = 4;
pub const AUTO_APAGADA: u8 = 5;
pub const MODOS_AUTO: [&str; 6] = ["Leer", "Touch", "Latch", "Escribir", "Trim", "Apagada"];

impl Pista {
    pub fn poner_modo_auto(&mut self, m: u8) {
        self.modo_auto = m.min(AUTO_APAGADA);
        self.auto_apagada = self.modo_auto == AUTO_APAGADA;
        self.auto_escribir = matches!(self.modo_auto, AUTO_TOUCH | AUTO_LATCH | AUTO_ESCRIBIR | AUTO_TRIM);
    }
}

pub const ALTO_PISTA: f32 = 128.0;
/// Altos con nombre (como los de una consola): del más chico al más grande.
pub const ALTOS: [(&str, f32); 7] = [("Micro", 40.0), ("Mini", 52.0), ("Chico", 70.0), ("Mediano", 128.0), ("Grande", 180.0), ("Jumbo", 220.0), ("Extremo", 320.0)];

/// El alto con nombre siguiente (`paso` = 1) o anterior (−1) al alto `actual`.
pub fn alto_vecino(actual: f32, paso: i32) -> f32 {
    let i = ALTOS.iter().position(|&(_, h)| h >= actual - 0.5).unwrap_or(ALTOS.len() - 1) as i32;
    // Si no estaba justo en uno, el «siguiente» es ese mismo.
    let exacto = ALTOS.get(i as usize).is_some_and(|&(_, h)| (h - actual).abs() < 0.5);
    let j = if paso > 0 { if exacto { i + 1 } else { i } } else { i - 1 };
    ALTOS[j.clamp(0, ALTOS.len() as i32 - 1) as usize].1
}

pub const ALTO_MIN: f32 = 40.0;

pub const ALTO_MAX: f32 = 320.0;

impl Pista {
    pub fn nueva(nombre: String, color: u32, tipo: TipoPista, clips: Vec<Clip>) -> Self {
        let synth = (tipo == TipoPista::Instrumento).then(|| Arc::new(Synth::default()));
        Self {
            envios: vec![],
            envios_modo: vec![],
            salida: None,
            bus: false,
            nombre,
            color,
            params: Arc::new(Params::default()),
            clips,
            fx: vec![],
            tipo,
            alto: ALTO_PISTA,
            marcada: false,
            synth,
            sampler: None,
            plugin: None,
            libreria: None,
            ajuste: Default::default(),
            original: None,
            vol_auto: vec![],
            pan_auto: vec![],
            vol_curvas: vec![],
            pan_curvas: vec![],
            tono_auto: vec![],
            auto_visible: false,
            auto_apagada: false,
            auto_escribir: false,
            modo_auto: AUTO_LEER,
            auto_param: 0,
            entrada: EntradaAudio::Estereo(0),
            teclado: None,
            grupo: None,
            carpeta: None,
            vca: None,
            fijada: false,
            icono: String::new(),
            desactivada: false,
            fx_auto: vec![],
            midi_fx: vec![],
            canal_entrada: 0,
            midi_a: None,
            salida_midi: String::new(),
            canal_salida: 1,
            retardo_salida_ms: 0.0,
            bus_de: None,
            salida_antes: None,
            tomas: vec![],
            tomas_visibles: false,
            alto_toma: ALTO_TOMA,
            playlist: "Principal".into(),
            playlists: vec![],
        }
    }
}

pub fn nodo(p: &Pista, canales_entrada: usize, puerto: Option<u8>) -> Node {
    Node {
        params: p.params.clone(),
        clips: p.clips.clone(),
        fx: p.fx.clone(),
        // Plugin LV2, si no librería (sampler), si no el sintetizador.
        synth: if p.sampler.is_some() || p.plugin.is_some() {
            None
        } else {
            p.synth.clone()
        },
        sampler: if p.plugin.is_some() {
            None
        } else {
            p.sampler.clone()
        },
        plugin: p.plugin.clone(),
        // Las pistas de audio escuchan la entrada de la interfaz (monitoreo y grabación).
        input: if p.tipo == TipoPista::Audio {
            p.entrada.canales(canales_entrada)
        } else {
            None
        },
        midi_puerto: if p.tipo == TipoPista::Instrumento { puerto } else { None },
        vol_auto: engine::curvas::en_rectas(&p.vol_auto, &p.vol_curvas),
        pan_auto: engine::curvas::en_rectas(&p.pan_auto, &p.pan_curvas),
        gain_auto: vec![],
        // Envíos (los encendidos, después del fader) y, si sale a un bus, un envío más a 0 dB en
        // lugar del master; los de antes del fader, aparte.
        sends: p.envios.iter().enumerate().filter(|(i, _)| p.modo_envio(*i) & (ENVIO_PRE | ENVIO_APAGADO) == 0).map(|(_, e)| *e).chain(p.salida.map(|b| (b, 1.0))).collect(),
        fx_auto: p.fx_auto.iter().filter(|a| !a.puntos.is_empty() && p.fx.iter().any(|f| Arc::ptr_eq(f, &a.fx))).map(|a| (a.fx.clone(), a.param, engine::curvas::en_rectas(&a.puntos, &a.curvas))).collect(),
        midi_fx: if p.tipo == TipoPista::Instrumento { p.midi_fx.clone() } else { vec![] },
        sends_pre: p.envios.iter().enumerate().filter(|(i, _)| p.modo_envio(*i) & (ENVIO_PRE | ENVIO_APAGADO) == ENVIO_PRE).map(|(_, e)| *e).collect(),
        to_master: p.salida.is_none(),
        bus: p.bus,
        click: false,
        recv: Node::recv_buffer(),
        salida: Node::recv_buffer(),
        salidas: None,
        canal_entrada: p.canal_entrada,
        escucha_de: vec![],
        salida_midi: None,
        canal_salida: p.canal_salida,
        retardo_salida_ns: (p.retardo_salida_ms as f64 * 1e6) as i64,
    }
}

#[cfg(test)]
mod pruebas_fundido_de_pista {
    use super::*;
    use engine::curvas::{Curva, Forma};

    #[test]
    fn entra_y_sale_sin_tocar_el_resto() {
        let region = |a: u64, n: u64| engine::Clip::new(engine::Source::Midi(Arc::new(vec![])), a, n);
        let mut p = Pista::nueva("P".into(), 0, TipoPista::Audio, vec![region(1000, 5000), region(8000, 2000)]);
        let lenta = Curva::new(Forma::Lenta, 0.0);
        assert!(p.fundido_de_pista(true, 2000, lenta) && p.fundido_de_pista(false, 1000, Curva::RECTA));
        let v = engine::fader_pos(1.0);
        assert_eq!(p.vol_auto, vec![(1000, 0.0), (3000, v), (9000, v), (10_000, 0.0)]);
        assert_eq!(p.vol_curvas, vec![(1000, lenta)]);
        // Otra vez, más corto: reemplaza el de antes.
        assert!(p.fundido_de_pista(false, 500, Curva::RECTA));
        assert_eq!(p.vol_auto.last(), Some(&(10_000, 0.0)));
        assert!(!Pista::nueva("Vacía".into(), 0, TipoPista::Audio, vec![]).fundido_de_pista(true, 100, lenta));
        // El motor recibe el tramo doblado en rectas.
        assert!(nodo(&p, 0, None).vol_auto.len() > 40);
    }
}

#[cfg(test)]
mod pruebas_vca_y_fijas {
    use super::*;

    #[test]
    fn vca_y_fijadas() {
        let mut p: Vec<Pista> = (0..4).map(|i| Pista::nueva(format!("P{i}"), 0, TipoPista::Audio, vec![])).collect();
        let mut v = vec![];
        assert_eq!(crear_vca(&mut p, &mut v, &[1, 3]), Some(0));
        v[0].ganancia = 0.5;
        assert_eq!((factor_vca(&p[0], &v), factor_vca(&p[1], &v)), (1.0, 0.5));
        v[0].mute = true;
        assert_eq!(factor_vca(&p[3], &v), 0.0);
        quitar_vca(&mut p, &mut v, 0);
        assert!(v.is_empty() && p[1].vca.is_none());
        // Fijada: sale de la disposición que se desplaza y va a la zona fija.
        p[2].fijada = true;
        let (f, alto) = fijas(&p);
        assert_eq!((f, alto), (vec![(2, 0.0, ALTO_PISTA as f64)], ALTO_PISTA as f64));
        let (filas, _) = disposicion(&p, &[]);
        assert_eq!((filas[2].1, filas[3].0), (0.0, 2.0 * ALTO_PISTA as f64));
    }
}

#[cfg(test)]
mod pruebas_carpetas {
    use super::*;

    fn pistas(n: usize) -> Vec<Pista> {
        (0..n).map(|i| Pista::nueva(format!("P{i}"), 0, TipoPista::Audio, vec![])).collect()
    }

    #[test]
    fn carpetas_y_disposicion() {
        let (mut p, mut c) = (pistas(5), vec![]);
        assert_eq!(crear_carpeta(&mut p, &mut c, 3, 1), Some(0));
        assert_eq!(de_la_carpeta(&p, 0), vec![1, 2, 3]);
        let a = ALTO_PISTA as f64;
        let f = ALTO_CARPETA as f64;
        let (filas, cab) = disposicion(&p, &c);
        assert_eq!(cab, vec![(0, a)]);
        assert_eq!(filas[1], (a + f, a));
        assert_eq!(filas[4], (4.0 * a + f, a));
        // Plegada: sus pistas miden 0 y la siguiente sube.
        c[0].plegada = true;
        let (filas, _) = disposicion(&p, &c);
        assert_eq!((filas[2].1, filas[4]), (0.0, (a + f, a)));
        assert_eq!(alto_total(&p, &c), 2.0 * a + f);
        // Una carpeta nueva en el medio parte la vieja: la vieja se queda con su primer tramo.
        c[0].plegada = false;
        crear_carpeta(&mut p, &mut c, 2, 2);
        assert_eq!((p[1].carpeta, p[2].carpeta, p[3].carpeta), (Some(0), Some(1), None));
        quitar_carpeta(&mut p, &mut c, 0);
        assert_eq!((c.len(), p[1].carpeta, p[2].carpeta), (1, None, Some(0)));
    }
}

#[cfg(test)]
mod pruebas_insertar {
    use super::*;

    #[test]
    fn los_envios_y_salidas_siguen_a_su_bus() {
        let nueva = |n: &str| Pista::nueva(n.into(), 0, TipoPista::Audio, vec![]);
        let mut v = vec![nueva("a"), nueva("b"), nueva("bus")];
        v[2].bus = true;
        v[0].salida = Some(2);
        v[0].envios = vec![(2, 0.5)];
        assert_eq!(insertar(&mut v, 1, nueva("nueva")), 1);
        assert_eq!(v.iter().map(|p| p.nombre.as_str()).collect::<Vec<_>>(), ["a", "nueva", "b", "bus"]);
        assert_eq!((v[0].salida, v[0].envios[0].0), (Some(3), 3));
        assert_eq!(insertar(&mut v, 99, nueva("fin")), 4);
    }
}

#[cfg(test)]
mod pruebas_grupos {
    use super::*;

    fn pistas(n: usize) -> Vec<Pista> {
        (0..n).map(|i| Pista::nueva(format!("P{i}"), 0, TipoPista::Audio, vec![])).collect()
    }

    #[test]
    fn agrupar_y_desagrupar() {
        let (mut p, mut g) = (pistas(5), vec![]);
        assert_eq!(agrupar(&mut p, &mut g, &[1]), None);
        assert_eq!(agrupar(&mut p, &mut g, &[0, 1, 2]), Some(0));
        assert_eq!(del_grupo(&p, 1), vec![0, 1, 2]);
        assert_eq!(del_grupo(&p, 4), vec![4]);
        // Un segundo grupo con una pista del primero: se la lleva.
        assert_eq!(agrupar(&mut p, &mut g, &[2, 3]), Some(1));
        assert_eq!(del_grupo(&p, 0), vec![0, 1]);
        assert_eq!(g.len(), 2);
        // Al sacar una pista del primero queda con una sola: se borra y el otro pasa a ser el 0.
        desagrupar(&mut p, &mut g, &[0]);
        assert_eq!(g.len(), 1);
        assert_eq!((p[1].grupo, p[2].grupo, p[3].grupo), (None, Some(0), Some(0)));
        assert_eq!(g[0].nombre, "Grupo 2");
    }

    #[test]
    fn mover_pistas_corrige_salidas_y_envios() {
        let mut v: Vec<Pista> = (0..4).map(|i| Pista::nueva(format!("P{i}"), 0, TipoPista::Audio, vec![])).collect();
        v[0].salida = Some(3);
        v[1].envios = vec![(3, 0.5)];
        // La 3 (un bus) pasa al principio.
        let nuevo = mover_pistas(&mut v, &[3], 0);
        assert_eq!(nuevo, vec![1, 2, 3, 0]);
        assert_eq!(v.iter().map(|p| p.nombre.as_str()).collect::<Vec<_>>(), ["P3", "P0", "P1", "P2"]);
        assert_eq!(v[1].salida, Some(0));
        assert_eq!(v[2].envios[0].0, 0);
        // Dos juntas (0 y 1) al final, en su orden.
        mover_pistas(&mut v, &[0, 1], 4);
        assert_eq!(v.iter().map(|p| p.nombre.as_str()).collect::<Vec<_>>(), ["P1", "P2", "P3", "P0"]);
        assert_eq!(v[0].envios[0].0, 2);
    }
}

#[cfg(test)]
mod pruebas_colores {
    use super::*;

    #[test]
    fn la_paleta_de_antes_pasa_a_la_viva() {
        assert_eq!(color_vivo(0xB4555C), COLORES[0]);
        assert_eq!(color_vivo(0x4E978C), 0x22D3A0);
        // Un color propio (no de la paleta de antes) queda igual.
        assert_eq!(color_vivo(0xF26D6D), 0xF26D6D);
        assert!(COLORES.iter().all(|&c| color_vivo(c) == c));
    }
}
