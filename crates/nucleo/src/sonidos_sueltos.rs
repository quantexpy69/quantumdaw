//! Paquetes que solo traen sonidos sueltos, sin un .sfz que los reparta en las teclas: aquí se arma
//! ese reparto. Queda una batería completa (con las teclas habituales: 36 bombo, 38 caja, 42 hi-hat…)
//! y un instrumento por carpeta, con un sonido en cada tecla desde Do2.
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
};

/// Primera tecla de los instrumentos por carpeta y cuántos sonidos entran en cada uno.
const PRIMERA: usize = 36;
const POR_INSTRUMENTO: usize = 64;
/// Desde este tamaño un sonido es largo (loop, ambiente): suena mientras se sostiene la tecla.
const LARGO: u64 = 1_500_000;

struct Sonido {
    /// Ruta desde la carpeta de la librería, con `/`.
    ruta: String,
    bytes: u64,
}

impl Sonido {
    fn carpeta(&self) -> &str {
        self.ruta.rsplit_once('/').map_or("", |r| r.0)
    }

    fn archivo(&self) -> &str {
        let a = self.ruta.rsplit('/').next().unwrap_or("");
        a.rsplit_once('.').map_or(a, |a| a.0)
    }
}

fn sonidos(raiz: &Path) -> Vec<Sonido> {
    let mut v = Vec::new();
    let mut pendientes = vec![raiz.to_path_buf()];
    while let Some(d) = pendientes.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let nombre = e.file_name();
            let (p, Some(nombre)) = (e.path(), nombre.to_str()) else { continue };
            if nombre.starts_with('.') || nombre == "__MACOSX" {
                continue;
            }
            // (Un enlace podría salir de la carpeta: no se sigue.)
            let Ok(tipo) = e.file_type() else { continue };
            if tipo.is_dir() {
                pendientes.push(p);
                continue;
            }
            let es_audio = p.extension().and_then(|x| x.to_str()).is_some_and(|x| ["wav", "aif", "aiff", "flac", "ogg"].iter().any(|a| x.eq_ignore_ascii_case(a)));
            let Some(ruta) = p.strip_prefix(raiz).ok().and_then(Path::to_str).map(|r| r.replace('\\', "/")) else { continue };
            // Lo que en un .sfz significa otra cosa no se puede escribir en una ruta.
            if tipo.is_file() && es_audio && !ruta.contains(['=', '<', '>', '$', '\n', '\r']) {
                v.push(Sonido { ruta, bytes: e.metadata().map_or(0, |m| m.len()) });
            }
        }
    }
    ordenar(&mut v);
    v
}

fn ordenar(v: &mut [Sonido]) {
    v.sort_by_cached_key(|s| (s.carpeta().to_lowercase(), natural(s.archivo())));
    for c in v.chunk_by_mut(|a, b| a.carpeta() == b.carpeta()) {
        if c.iter().all(|s| perillas(s.archivo()).is_some()) {
            c.sort_by_cached_key(|s| perillas(s.archivo()).map(|p| (p.0.to_string(), p.1)));
        }
    }
}

/// Las cajas de ritmos muestreadas dicen en el nombre cómo estaban sus perillas, de a dos cifras:
/// «BD5010» es un bombo con la primera al 50 % y la segunda al 100 % (no entra «100»).
fn perillas(archivo: &str) -> Option<(&str, Vec<u32>)> {
    let i = archivo.find(|c: char| c.is_ascii_digit())?;
    let (letras, cifras) = archivo.split_at(i);
    if !(1..=3).contains(&i) || !letras.chars().all(|c| c.is_ascii_uppercase()) || !matches!(cifras.len(), 2 | 4) {
        return None;
    }
    let valor = |c: &[u8]| match c {
        b"00" => Some(0),
        b"25" => Some(25),
        b"50" => Some(50),
        b"75" => Some(75),
        b"10" => Some(100),
        _ => None,
    };
    Some((letras, cifras.as_bytes().chunks(2).map(valor).collect::<Option<_>>()?))
}

/// Para ordenar «kick 2» antes que «kick 10».
fn natural(t: &str) -> Vec<(u64, String)> {
    let mut v = vec![];
    let mut resto = t.to_lowercase();
    while !resto.is_empty() {
        let letras: String = resto.chars().take_while(|c| !c.is_ascii_digit()).collect();
        resto.drain(..letras.len());
        let cifras: String = resto.chars().take_while(char::is_ascii_digit).collect();
        resto.drain(..cifras.len());
        v.push((0, letras));
        v.push((cifras.parse().unwrap_or(0), String::new()));
    }
    v
}

/// Qué pieza de una batería es un sonido, por su archivo y su carpeta: tecla y nombre.
fn pieza(s: &Sonido) -> Option<(u8, &'static str)> {
    let carpeta = s.carpeta().to_lowercase();
    // Un loop o un efecto no es una pieza, aunque se llame «snare».
    if carpeta.split('/').any(|c| c.contains("loop") || c.contains("fx") || c.contains("vocal")) {
        return None;
    }
    let archivo = s.archivo().to_lowercase();
    let ultima = carpeta.rsplit('/').next().unwrap_or("");
    // Las cajas de ritmos clásicas abrevian: BD (bombo), SD (caja), CH (hi-hat cerrado)…
    let corta = ultima.trim_end_matches(|c: char| c.is_ascii_digit());
    let corta = match corta {
        "bd" => Some((36, "Bombo")),
        "sd" => Some((38, "Caja")),
        "rs" => Some((37, "Aro")),
        "cp" => Some((39, "Palmas")),
        "ch" | "hh" => Some((42, "Hi-hat cerrado")),
        "oh" => Some((46, "Hi-hat abierto")),
        "lt" => Some((45, "Tom grave")),
        "mt" => Some((47, "Tom medio")),
        "ht" => Some((50, "Tom agudo")),
        "cy" | "cr" => Some((49, "Platillo")),
        "cb" => Some((56, "Cencerro")),
        "cl" => Some((75, "Claves")),
        "ma" => Some((70, "Maracas")),
        "hc" => Some((63, "Conga aguda")),
        "mc" => Some((62, "Conga media")),
        "lc" => Some((64, "Conga grave")),
        _ => None,
    };
    if corta.is_some() {
        return corta;
    }
    // Primero lo que dice el archivo; si no dice nada, la carpeta.
    [archivo.as_str(), ultima].into_iter().find_map(|t| {
        let tiene = |p: &[&str]| p.iter().any(|p| t.contains(p));
        let abierto = archivo.contains("open") || ultima == "open";
        // («hat» como palabra: «what» o «that» no son un hi-hat.)
        let hat = t.split(|c: char| !c.is_alphabetic()).any(|w| w.starts_with("hat") || (w.trim_end_matches('s').ends_with("hat") && !["what", "that", "chat"].contains(&w)));
        Some(if hat || (t == "open" || t == "closed") {
            if abierto { (46, "Hi-hat abierto") } else { (42, "Hi-hat cerrado") }
        } else if tiene(&["rimshot", "rim shot"]) || t.starts_with("rim") {
            (37, "Aro")
        } else if tiene(&["snare"]) {
            (38, "Caja")
        } else if tiene(&["kick", "bass drum", "bdrum"]) {
            (36, "Bombo")
        } else if tiene(&["clap"]) {
            (39, "Palmas")
        } else if tiene(&["crash"]) {
            (49, "Platillo")
        } else if t.starts_with("ride") || tiene(&["-ride", "_ride", " ride"]) {
            (51, "Ride")
        } else if tiene(&["cowbell"]) {
            (56, "Cencerro")
        } else if tiene(&["claves"]) {
            (75, "Claves")
        } else if tiene(&["hitom", "hi tom", "high tom"]) {
            (50, "Tom agudo")
        } else if tiene(&["midtom", "mid tom"]) {
            (47, "Tom medio")
        } else if tiene(&["lotom", "low tom"]) || t == "toms" || t.starts_with("tom") {
            (45, "Tom grave")
        } else {
            return None;
        })
    })
}

/// Un nombre para leer: sin el autor («@…»), sin el número y el usuario de Freesound («123__ana__»)
/// ni guiones bajos.
fn legible(archivo: &str) -> String {
    if let Some((letras, p)) = perillas(archivo) {
        return format!("{letras} {}", p.iter().map(u32::to_string).collect::<Vec<_>>().join("/"));
    }
    let t = archivo.split('@').next().filter(|t| !t.trim().is_empty()).unwrap_or(archivo);
    let mut partes = t.splitn(3, "__");
    let t = match (partes.next(), partes.next(), partes.next()) {
        (Some(n), Some(_), Some(r)) if n.chars().all(|c| c.is_ascii_digit()) => r,
        _ => t,
    };
    let t = t.trim_end_matches("_Sum").trim_end_matches("_Mid").replace('_', " ");
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// El nombre sin la fuerza (`_v2`, `_vl2`) ni la repetición (`_rr1`), y esa fuerza.
fn capa(archivo: &str) -> (String, u32) {
    let mut fuerza = 0;
    let numero = |p: &str, x: &str| p.to_lowercase().strip_prefix(x).and_then(|n| n.parse::<u32>().ok());
    let base: Vec<&str> = archivo
        .split('_')
        .filter(|p| {
            if numero(p, "rr").is_some() {
                return false;
            }
            if let Some(n) = numero(p, "vl").or(numero(p, "v")) {
                fuerza = n;
            } else {
                return true;
            }
            false
        })
        .collect();
    if base.is_empty() {
        return (archivo.to_string(), 0);
    }
    (base.join("_"), fuerza)
}

/// Las regiones de una tecla: sus capas de fuerza y, en cada una, las grabaciones que se alternan.
fn tecla(out: &mut String, k: usize, nombre: &str, grupo: &str, capas: &BTreeMap<u32, Vec<&Sonido>>) {
    *out += &format!("\n<group> key={k} pitch_keytrack=0 {grupo}\ngroup_label={nombre}\n");
    let n = capas.len();
    for (i, vueltas) in capas.values().enumerate() {
        let (lo, hi) = ((i * 127 / n) + 1, (i + 1) * 127 / n);
        for (j, s) in vueltas.iter().enumerate() {
            let modo = if grupo.is_empty() && s.bytes > LARGO { "no_loop ampeg_release=0.1" } else { "one_shot" };
            *out += &format!("<region> lovel={lo} hivel={hi} seq_length={} seq_position={} loop_mode={modo}\nsample={}\n", vueltas.len(), j + 1, s.ruta);
        }
    }
}

/// La batería: de cada pieza, un sonido. Se prefiere la carpeta que tiene más piezas, para que
/// suenen parejas entre ellas.
fn bateria(todos: &[Sonido]) -> Option<String> {
    let juego = |s: &Sonido| s.carpeta().rsplit_once('/').map_or("", |c| c.0).to_string();
    let mut piezas: BTreeMap<u8, (&str, Vec<&Sonido>)> = BTreeMap::new();
    let mut por_juego: HashMap<String, std::collections::BTreeSet<u8>> = HashMap::new();
    for s in todos {
        if let Some((k, nombre)) = pieza(s) {
            piezas.entry(k).or_insert((nombre, vec![])).1.push(s);
            por_juego.entry(juego(s)).or_default().insert(k);
        }
    }
    if piezas.len() < 3 {
        return None;
    }
    let mut out = String::new();
    for (k, (nombre, lista)) in &piezas {
        let mejor = lista.iter().map(|s| por_juego[&juego(s)].len()).max()?;
        let primero = lista.iter().find(|s| por_juego[&juego(s)].len() == mejor)?;
        let mismos: Vec<&&Sonido> = lista.iter().filter(|s| s.carpeta() == primero.carpeta()).collect();
        // El mismo sonido con otros ajustes («BD0010», «BD0025»…): el del medio.
        let sin_cifras = |s: &Sonido| s.archivo().chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
        let variantes = mismos.iter().all(|s| sin_cifras(s) == sin_cifras(primero) && !s.archivo().contains(' '));
        let s = if variantes { mismos[mismos.len() / 2] } else { primero };
        // El hi-hat cerrado apaga al abierto.
        let grupo = match k {
            42 => "group=1",
            46 => "group=2 off_by=1",
            _ => "group=0",
        };
        // Los sonidos sueltos suelen venir todos al máximo: lo agudo queda detrás del bombo y la caja.
        let volumen = match k {
            36 | 38 => 0,
            45 | 47 | 50 => -2,
            37 | 39 | 62..=64 => -4,
            70 => -10,
            _ => -7,
        };
        let grupo = &format!("{grupo} volume={volumen}");
        tecla(&mut out, *k as usize, nombre, grupo, &BTreeMap::from([(0, vec![*s])]));
    }
    Some(out)
}

/// Los instrumentos de un paquete de sonidos: nombre y contenido del .sfz. La batería va primera.
fn instrumentos(todos: &[Sonido]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = bateria(todos).map(|b| ("Batería completa".to_string(), b)).into_iter().collect();
    let mut carpetas: BTreeMap<String, Vec<&Sonido>> = BTreeMap::new();
    for s in todos {
        carpetas.entry(s.carpeta().to_string()).or_default().push(s);
    }
    // El nombre: la carpeta y la que la contiene, sin la parte que todas comparten.
    let partes: Vec<Vec<&str>> = carpetas.keys().map(|c| c.split('/').collect()).collect();
    let comun = (0..).take_while(|&i| partes.iter().all(|p| p.len() > i + 1 && p[i] == partes[0][i])).count();
    let corto = |c: &str, n: usize| {
        let p: Vec<&str> = c.split('/').skip(comun).collect();
        legible(&p[p.len().saturating_sub(n)..].join(" · "))
    };
    for (c, lista) in &carpetas {
        let repetido = carpetas.keys().filter(|o| corto(o, 2) == corto(c, 2)).count() > 1;
        let mut nombre = corto(c, if repetido { usize::MAX } else { 2 });
        // «bd8» no dice nada: se usa el nombre de la pieza.
        if nombre.chars().count() <= 3
            && let Some((_, p)) = lista.first().and_then(|s| pieza(s))
        {
            nombre = p.to_string();
        }
        if nombre.is_empty() {
            nombre = "Sonidos".into();
        }
        // Las capas y repeticiones de un mismo golpe van en una sola tecla.
        let mut teclas: Vec<(String, BTreeMap<u32, Vec<&Sonido>>)> = vec![];
        for s in lista {
            let (base, fuerza) = capa(s.archivo());
            let i = teclas.iter().position(|t| t.0 == base).unwrap_or_else(|| {
                teclas.push((base, BTreeMap::new()));
                teclas.len() - 1
            });
            teclas[i].1.entry(fuerza).or_default().push(s);
        }
        let trozos = teclas.len().div_ceil(POR_INSTRUMENTO);
        for (t, trozo) in teclas.chunks(POR_INSTRUMENTO).enumerate() {
            let mut out = String::new();
            for (i, (base, capas)) in trozo.iter().enumerate() {
                tecla(&mut out, PRIMERA + i, &legible(base), "", capas);
            }
            v.push((if trozos > 1 { format!("{nombre} ({} de {trozos})", t + 1) } else { nombre.clone() }, out));
        }
    }
    v
}

/// Escribe en `raiz` los .sfz de un paquete que solo trae sonidos. Devuelve cuántos armó.
/// (Sin comentarios adentro: el sampler los toma como el nombre de la tecla que sigue.)
pub fn armar(raiz: &Path) -> std::io::Result<usize> {
    let v = instrumentos(&sonidos(raiz));
    for (i, (nombre, texto)) in v.iter().enumerate() {
        let nombre: String = nombre.chars().filter(|c| !r#"/\:*?"<>|"#.contains(*c)).take(90).collect();
        let ruta: PathBuf = raiz.join(format!("{:02}-{}.sfz", i + 1, nombre.trim()));
        std::fs::write(ruta, texto)?;
    }
    Ok(v.len())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn s(ruta: &str, bytes: u64) -> Sonido {
        Sonido { ruta: ruta.into(), bytes }
    }

    #[test]
    fn piezas_por_nombre_y_carpeta() {
        let p = |r: &str| pieza(&s(r, 1)).map(|p| p.0);
        for (r, k) in [
            ("tr/bd8/BD0010.WAV", 36),
            ("tr/oh8/OH50.WAV", 46),
            ("d/hihats/distkit-hatclsd.wav", 42),
            ("d/hihats/distkit-hatopen.wav", 46),
            ("d/cymbal/open/317097__shpira__hat-open3.wav", 46),
            ("d/one shot/hi hats/ch 1 @TeaBoi.wav", 42),
            ("d/one shot/kicks/Couch Kick 23 @TeaBoi.wav", 36),
            ("d/cymbals/distkit-ride.wav", 51),
            ("d/toms/distkit-lotom.wav", 45),
        ] {
            assert_eq!(p(r), Some(k), "{r}");
        }
        for r in ["d/loops/120-filterhats.wav", "synth/whatsinthere.wav", "vocals/that.wav", "fx/Metal-Crash.wav"] {
            assert_eq!(p(r), None, "{r}");
        }
    }

    #[test]
    fn nombres_legibles() {
        assert_eq!(legible("219157__jagadamba__bongo01"), "bongo01");
        assert_eq!(legible("weeb noise  1 @TeaBoi"), "weeb noise 1");
        assert_eq!(legible("distort c# @TeaBoi"), "distort c#");
        assert_eq!(capa("Conga_HitN_v2_rr1_Sum"), ("Conga_HitN_Sum".into(), 2));
        assert!(natural("kick 2") < natural("kick 10"));
    }

    #[test]
    fn bateria_e_instrumentos_por_carpeta() {
        assert_eq!(legible("BD5010"), "BD 50/100");
        assert_eq!(perillas("SD13"), None);
        let mut v: Vec<Sonido> = ["00", "10", "25", "50", "75"].iter().flat_map(|a| ["BD", "SD", "OH"].map(|p| s(&format!("tr-808/{}8/{p}{a}.WAV", p.to_lowercase()), 9))).collect();
        v.push(s("tr-808/ch8/CH.WAV", 9));
        v.extend((0..70).map(|i| s(&format!("tr-808/loops/l{i}.wav"), 9_000_000)));
        v.extend(["v1_rr1", "v1_rr2", "v2_rr1"].map(|c| s(&format!("tr-808/perc/Conga_{c}.wav"), 9)));
        ordenar(&mut v);
        let i = instrumentos(&v);
        let nombres: Vec<&str> = i.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(nombres, ["Batería completa", "Bombo", "Hi-hat cerrado", "loops (1 de 2)", "loops (2 de 2)", "Hi-hat abierto", "perc", "Caja"]);
        assert!(i[0].1.contains("sample=tr-808/bd8/BD50.WAV") && i[0].1.contains("key=46 pitch_keytrack=0 group=2 off_by=1 volume=-7"));
        assert!(i[3].1.contains("no_loop"), "un loop se puede parar soltando la tecla");
        assert_eq!(i[6].1.matches("<group>").count(), 1, "las capas de un golpe van en una tecla");
        assert!(i[6].1.contains("lovel=1 hivel=63 seq_length=2 seq_position=2") && i[6].1.contains("lovel=64 hivel=127 seq_length=1"));
    }
}
