//! `Acordes` para QML (la ventana de acordes de la pista de acordes): la lista completa de tipos,
//! el círculo de quintas y los acordes de cada tonalidad, cómo se toca cada acorde en la guitarra
//! (varias digitaciones) y en el piano, la escucha previa y ponerlo en la pista de acordes.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type Acordes = super::AcordesRust;

        /// Los tipos de acorde, en JSON: índice, sufijo, nombre y grupo.
        #[qinvokable]
        fn tipos(self: &Self) -> QString;
        /// Un acorde (raíz 0..11, tipo): cifrado, nombres, notas, teclas del piano y digitaciones de
        /// guitarra, en JSON.
        #[qinvokable]
        fn info(self: &Self, raiz: i32, tipo: i32) -> QString;
        /// Los acordes de la tonalidad (grados I a VII), en JSON.
        #[qinvokable]
        fn diatonicos(self: &Self, tonica: i32, menor: bool) -> QString;
        /// Lee un cifrado («Am7», «Sol», «F#m»): {raiz, tipo} en JSON, o vacío si no se entiende.
        #[qinvokable]
        fn leer(self: &Self, cifrado: &QString) -> QString;
        /// Hace sonar el acorde como en el piano (todas juntas).
        #[qinvokable]
        fn escuchar(self: &Self, raiz: i32, tipo: i32);
        /// Hace sonar una digitación de guitarra rasgueada (trastes de la 6.ª a la 1.ª, JSON).
        #[qinvokable]
        #[cxx_name = "escucharGuitarra"]
        fn escuchar_guitarra(self: &Self, trastes: &QString);
        /// Pone el acorde en la pista de acordes, donde está el cursor: cambia el que hay ahí o
        /// agrega uno de un compás.
        #[qinvokable]
        fn poner(self: &Self, cifrado: &QString);
        /// Con qué suena la escucha previa: el nombre del piano o de la guitarra, o si se está
        /// descargando.
        #[qinvokable]
        fn sonido(self: &Self, guitarra: bool) -> QString;
        /// El acorde de la pista de acordes donde está el cursor (vacío si no hay).
        #[qinvokable]
        #[cxx_name = "enCursor"]
        fn en_cursor(self: &Self) -> QString;
    }
}

use crate::estado;
use cxx_qt_lib::QString;
use nucleo::acordes as ac;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

#[derive(Default)]
pub struct AcordesRust;

fn texto(v: serde_json::Value) -> QString {
    QString::from(&v.to_string())
}

/// Librerías livianas para la escucha previa (CC0, de FreePats): el piano y la guitarra.
const PIANO: &str = "upright-piano-kw";
const GUITARRA: &str = "spanish-classical-guitar";

/// Los samplers de la escucha previa ya cargados (se cargan la primera vez que se usan).
static SONIDOS: std::sync::Mutex<Vec<(&'static str, Arc<engine::Sampler>)>> = std::sync::Mutex::new(Vec::new());

fn sampler_de(id: &'static str, sr: u32) -> Option<Arc<engine::Sampler>> {
    if let Some(s) = SONIDOS.lock().ok()?.iter().find(|x| x.0 == id).map(|x| x.1.clone()) {
        return Some(s);
    }
    let s = Arc::new(engine::Sampler::load(&nucleo::librerias::sfz(id)?, sr).ok()?);
    SONIDOS.lock().ok()?.push((id, s.clone()));
    Some(s)
}

/// Hace sonar el acorde con el piano o la guitarra de la escucha previa: se dibuja aparte (cada
/// nota `entre` ms después de la anterior, sueltas a `dura` ms) y suena por la escucha previa del
/// motor, sin pasar por la pista elegida. Si la librería no está, se descarga y mientras tanto
/// suena por la pista elegida, como un teclado.
fn sonar(id: &'static str, notas: Vec<u8>, entre: u64, dura: u64) {
    if !nucleo::librerias::instalada(id) {
        estado::con(|e| {
            e.descargar_libreria(id, None);
            if let Some(m) = e.motor.clone() {
                sonar_por_pista(m, notas, entre, dura);
            }
        });
        return;
    }
    let sr = estado::con(|e| e.sr());
    let (tx, rx) = std::sync::mpsc::channel();
    estado::con(|e| *e.escucha.borrow_mut() = Some(rx));
    std::thread::spawn(move || {
        let Some(s) = sampler_de(id, sr) else { return };
        let ms = |x: u64| (x as f64 * sr as f64 / 1000.0) as usize;
        let mut eventos: Vec<(usize, engine::MidiEvent)> = vec![];
        for (k, &n) in notas.iter().enumerate() {
            eventos.push((ms(entre * k as u64), [0x90, n, if k == 0 { 100 } else { 88 }]));
            eventos.push((ms(entre * k as u64 + dura), [0x80, n, 0]));
        }
        eventos.sort_by_key(|e| e.0);
        let largo = ms(entre * notas.len() as u64 + dura + 1500);
        const BLOQUE: usize = 256;
        let mut audio = vec![[0f32; 2]; largo];
        for (b, trozo) in audio.chunks_mut(BLOQUE).enumerate() {
            let desde = b * BLOQUE;
            let ev: Vec<(usize, engine::MidiEvent)> = eventos.iter().filter(|e| e.0 >= desde && e.0 < desde + trozo.len()).map(|e| (e.0 - desde, e.1)).collect();
            s.render(trozo, &ev, sr as f32, true, desde as u64, true);
        }
        // Un acorde entero suma mucho: a la mitad, para que no sature.
        audio.iter_mut().for_each(|x| *x = [x[0] * 0.5, x[1] * 0.5]);
        let _ = tx.send(audio);
    });
}

/// Manda notas al motor como un teclado (suenan con el instrumento de la pista elegida).
fn sonar_por_pista(m: Arc<engine::Engine>, notas: Vec<u8>, entre: u64, dura: u64) {
    std::thread::spawn(move || {
        for (k, &n) in notas.iter().enumerate() {
            if let Ok(mut tx) = m.midi_tx.lock() {
                let _ = tx.push([0x90, n, if k == 0 { 96 } else { 84 }]);
            }
            if entre > 0 {
                std::thread::sleep(std::time::Duration::from_millis(entre));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(dura));
        if let Ok(mut tx) = m.midi_tx.lock() {
            for &n in &notas {
                let _ = tx.push([0x80, n, 0]);
            }
        }
    });
}

/// Las teclas del piano del acorde: raíz desde Do4 (o Do3 si es aguda) y las demás hacia arriba.
fn piano(raiz: u8, tipo: usize) -> Vec<u8> {
    let base = 48 + raiz + if raiz >= 7 { 0 } else { 12 };
    ac::TIPOS.get(tipo).map_or(vec![], |t| t.1.iter().map(|i| base + i).collect())
}

impl qobject::Acordes {
    fn tipos(&self) -> QString {
        texto(json!(ac::TIPOS.iter().zip(ac::NOMBRES_TIPOS).enumerate().map(|(i, (t, n))| json!({ "i": i, "sufijo": t.0, "nombre": n.0, "grupo": n.1 })).collect::<Vec<_>>()))
    }

    fn info(&self, raiz: i32, tipo: i32) -> QString {
        let (r, t) = (raiz.rem_euclid(12) as u8, (tipo.max(0) as usize).min(ac::TIPOS.len() - 1));
        let clases = ac::clases(r, t);
        texto(json!({
            "cifrado": format!("{}{}", ac::CIFRADOS[r as usize], ac::TIPOS[t].0),
            "latino": format!("{}{}", ac::LATINOS[r as usize], ac::TIPOS[t].0),
            "nombre": format!("{} {}", ac::LATINOS[r as usize], ac::NOMBRES_TIPOS[t].0.to_lowercase()),
            "notas": clases.iter().map(|&c| ac::CIFRADOS[c as usize]).collect::<Vec<_>>(),
            "notasLatinas": clases.iter().map(|&c| ac::LATINOS[c as usize]).collect::<Vec<_>>(),
            "clases": clases,
            "raiz": r,
            "piano": piano(r, t),
            "guitarra": ac::guitarra(r, t, 8),
        }))
    }

    fn diatonicos(&self, tonica: i32, menor: bool) -> QString {
        texto(json!(ac::diatonicos(tonica.rem_euclid(12) as u8, menor).into_iter().map(|(c, g)| {
            let (r, resto) = ac::raiz(&c).unwrap_or((0, ""));
            let t = ac::TIPOS.iter().position(|x| x.0 == resto).unwrap_or(0);
            json!({ "cifrado": c, "grado": g, "raiz": r, "tipo": t })
        }).collect::<Vec<_>>()))
    }

    fn leer(&self, cifrado: &QString) -> QString {
        let c = cifrado.to_string();
        let acorde = c.split('/').next().unwrap_or("").trim().to_string();
        let Some((r, resto)) = ac::raiz(&acorde) else { return QString::default() };
        // Mismos sinónimos que `notas`: se busca el tipo cuyas notas coinciden.
        let Some(notas) = ac::notas(&acorde) else { return QString::default() };
        let base = notas[0] as i32;
        let intervalos: Vec<u8> = notas.iter().map(|&n| (n as i32 - base) as u8).collect();
        let t = ac::TIPOS.iter().position(|x| x.0 == resto).or_else(|| ac::TIPOS.iter().position(|x| x.1 == intervalos.as_slice())).unwrap_or(0);
        texto(json!({ "raiz": r, "tipo": t }))
    }

    fn escuchar(&self, raiz: i32, tipo: i32) {
        sonar(PIANO, piano(raiz.rem_euclid(12) as u8, tipo.max(0) as usize), 0, 1400);
    }

    fn escuchar_guitarra(&self, trastes: &QString) {
        let d: Vec<i8> = serde_json::from_str(&trastes.to_string()).unwrap_or_default();
        let mut dig: ac::Digitacion = [-1; 6];
        for (a, b) in dig.iter_mut().zip(d) {
            *a = b;
        }
        sonar(GUITARRA, ac::notas_guitarra(&dig), 30, 1600);
    }

    fn poner(&self, cifrado: &QString) {
        let nombre = cifrado.to_string();
        if nombre.trim().is_empty() {
            return;
        }
        estado::con(|e| {
            let Some(m) = e.motor.clone() else { return };
            let s = m.pos.load(Relaxed) as f64 / m.sample_rate as f64;
            let (n, d) = e.metrica.get();
            let compas = 60.0 / e.bpm.get().max(1.0) as f64 * 4.0 / d.max(1) as f64 * n as f64;
            e.paso(false);
            {
                let mut v = e.acordes.borrow_mut();
                match v.iter_mut().find(|a| a.inicio <= s && s < a.fin) {
                    Some(a) => a.nombre = nombre.clone(),
                    None => {
                        let inicio = (s / compas).floor() * compas;
                        // Hasta el próximo acorde, como mucho un compás.
                        let fin = v.iter().map(|a| a.inicio).filter(|&x| x > inicio).fold(inicio + compas, f64::min);
                        v.push(ac::Acorde { inicio, fin, nombre: nombre.clone() });
                        v.sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
                    }
                }
            }
            e.cambio();
            e.avisar(format!("«{nombre}» en la pista de acordes"));
        });
    }

    fn sonido(&self, guitarra: bool) -> QString {
        let id = if guitarra { GUITARRA } else { PIANO };
        let nombre = nucleo::librerias::CATALOGO.iter().find(|p| p.id == id).map_or(id, |p| p.nombre);
        let t = if nucleo::librerias::instalada(id) {
            format!("Suena con {nombre}")
        } else if estado::con(|e| e.descargando(id)) {
            format!("Descargando {nombre}…")
        } else {
            format!("{nombre} se descarga al escuchar ({})", nucleo::librerias::CATALOGO.iter().find(|p| p.id == id).map_or(String::new(), |p| nucleo::librerias::tamano(p.bytes)))
        };
        QString::from(&t)
    }

    fn en_cursor(&self) -> QString {
        let n = estado::con(|e| {
            let m = e.motor.clone()?;
            let s = m.pos.load(Relaxed) as f64 / m.sample_rate as f64;
            e.acordes.borrow().iter().find(|a| a.inicio <= s && s < a.fin).map(|a| a.nombre.clone())
        });
        QString::from(&n.unwrap_or_default())
    }
}
