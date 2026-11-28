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

/// Colores de pista: apagados (como cinta de rotulación de consola) pero bien distintos entre sí.
pub const COLORES: [u32; 10] = [
    0xB4555C, 0xC0883F, 0x6A9C62, 0x4C8FA6, 0x7B70AE, 0xA06A88, 0xB07A50, 0x5B80B4, 0x8C9A52,
    0x4E978C,
];

/// Una pista: sus parámetros (compartidos con el hilo de audio) y sus regiones.
#[derive(Clone)]
pub struct Pista {
    /// Envíos (pista destino, ganancia lineal, después del fader), salida a un bus (o al master)
    /// y si es una pista bus.
    pub envios: Vec<(usize, f32)>,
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
    pub original: Option<project::TrackState>,
    /// Automatización (frame, valor): volumen como posición del fader 0..1 y panorama -1..1; si está
    /// a la vista y cuál se edita (0 volumen, 1 panorama).
    pub vol_auto: Vec<(u64, f32)>,
    pub pan_auto: Vec<(u64, f32)>,
    /// Curva de tono (frames, 0..1 = −12..+12 semitonos): cambia el tono de sus regiones de audio.
    pub tono_auto: Vec<(u64, f32)>,
    pub auto_visible: bool,
    pub auto_param: u8,
    /// Automatización apagada (modo Off): los puntos quedan pero no mueven nada.
    pub auto_apagada: bool,
    /// Automatización en «Escribir»: mientras suena, el volumen (y el panorama) quedan como puntos.
    pub auto_escribir: bool,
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
    /// Tomas guardadas (cada una, sus regiones) y si se ven sus carriles bajo la pista.
    pub tomas: Vec<Vec<Clip>>,
    pub tomas_visibles: bool,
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

impl Pista {
    /// Alto de la fila entera: la pista y, si se ven, sus carriles de tomas.
    pub fn alto_fila(&self) -> f32 {
        self.alto + if self.tomas_visibles { self.tomas.len() as f32 * ALTO_TOMA } else { 0.0 }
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
        let oculta = p.fijada || p.carpeta.and_then(|c| carpetas.get(c)).is_some_and(|c| c.plegada);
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
    }
    *carpetas = quedan;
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
pub const ALTO_PISTA: f32 = 92.0;

pub const ALTO_MIN: f32 = 40.0;

pub const ALTO_MAX: f32 = 320.0;

impl Pista {
    pub fn nueva(nombre: String, color: u32, tipo: TipoPista, clips: Vec<Clip>) -> Self {
        let synth = (tipo == TipoPista::Instrumento).then(|| Arc::new(Synth::default()));
        Self {
            envios: vec![],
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
            original: None,
            vol_auto: vec![],
            pan_auto: vec![],
            tono_auto: vec![],
            auto_visible: false,
            auto_apagada: false,
            auto_escribir: false,
            auto_param: 0,
            entrada: EntradaAudio::Estereo(0),
            teclado: None,
            grupo: None,
            carpeta: None,
            vca: None,
            fijada: false,
            icono: String::new(),
            desactivada: false,
            tomas: vec![],
            tomas_visibles: false,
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
        vol_auto: p.vol_auto.clone(),
        pan_auto: p.pan_auto.clone(),
        gain_auto: vec![],
        // Envíos y, si sale a un bus, un envío más a 0 dB en lugar del master.
        sends: p.envios.iter().copied().chain(p.salida.map(|b| (b, 1.0))).collect(),
        to_master: p.salida.is_none(),
        bus: p.bus,
        click: false,
        recv: Node::recv_buffer(),
        salida: Node::recv_buffer(),
        salidas: None,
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
}
