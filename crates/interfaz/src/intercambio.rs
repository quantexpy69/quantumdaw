//! Exportar la canción para abrirla en otros DAW: Reaper (`.rpp`) y Ardour (sesión `.ardour`).
//!
//! Se escribe a partir del proyecto guardado (`Project`): pistas con volumen, panorama, mute y solo,
//! y cada región con su posición, largo, recorte, fundidos y ganancia. El audio no se copia: los
//! archivos exportados apuntan a los de la canción (`Audio Files/…`), así que se guardan en la misma
//! carpeta. Las regiones MIDI van con sus notas.
use project::{ClipState, Project, TrackKind};
use std::{fmt::Write as _, path::Path};

/// Texto entre comillas para Reaper (sin comillas dentro).
fn comillas(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "'"))
}

fn db_a_lineal(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Notas de una región MIDI como eventos de Reaper («E <delta> <estado> <dato1> <dato2>», en
/// pulsos de 960 por negra), relativas al inicio visible de la región.
fn eventos_midi(c: &ClipState, bpm: f64) -> Vec<String> {
    let ppq = 960.0;
    let pulsos = |seg: f64| (seg * bpm / 60.0 * ppq).round().max(0.0) as i64;
    let mut ev: Vec<(i64, u8, u8, u8)> = Vec::new();
    for &(ini, dur, tecla, vel) in &c.notes {
        let (a, b) = (ini - c.offset, ini + dur - c.offset);
        if b <= 0.0 || a >= c.len {
            continue;
        }
        ev.push((pulsos(a.max(0.0)), 0x90, tecla, vel.max(1)));
        ev.push((pulsos(b.min(c.len)), 0x80, tecla, 0));
    }
    // Los apagados antes que los encendidos en el mismo instante.
    ev.sort_by_key(|e| (e.0, e.1 == 0x90));
    let mut v = Vec::new();
    let mut t = 0;
    for (p, st, d1, d2) in ev {
        v.push(format!("E {} {st:02x} {d1:02x} {d2:02x}", p - t));
        t = p;
    }
    let fin = pulsos(c.len);
    v.push(format!("E {} b0 7b 00", (fin - t).max(0)));
    v
}

/// Proyecto de Reaper con las pistas y regiones de la canción.
pub fn reaper(p: &Project) -> String {
    let mut s = String::new();
    let sr = if p.sample_rate > 0 { p.sample_rate } else { 48_000 };
    let bpm = if p.bpm > 0.0 { p.bpm as f64 } else { 120.0 };
    let _ = writeln!(s, "<REAPER_PROJECT 0.1 \"7.0\" 0");
    let _ = writeln!(s, "  TEMPO {bpm} {} {}", p.signature.0.max(1), p.signature.1.max(1));
    let _ = writeln!(s, "  SAMPLERATE {sr} 0 0");
    if p.looping && p.loop_secs.1 > p.loop_secs.0 {
        let _ = writeln!(s, "  LOOP 1");
        let _ = writeln!(s, "  SELECTION {} {}", p.loop_secs.0, p.loop_secs.1);
    }
    for (k, (t, nombre)) in p.markers.iter().enumerate() {
        let _ = writeln!(s, "  MARKER {} {t} {} 0", k + 1, comillas(nombre));
    }
    for t in &p.tracks {
        let [r, g, b] = t.color;
        let color = 0x0100_0000u32 | ((b as u32) << 16) | ((g as u32) << 8) | r as u32;
        let _ = writeln!(s, "  <TRACK");
        let _ = writeln!(s, "    NAME {}", comillas(&t.name));
        let _ = writeln!(s, "    PEAKCOL {color}");
        let _ = writeln!(s, "    VOLPAN {} {} -1 -1 1", t.gain, t.pan.clamp(-1.0, 1.0));
        let _ = writeln!(s, "    MUTESOLO {} {} 0", t.mute as u8, if t.solo { 2 } else { 0 });
        let _ = writeln!(s, "    NCHAN 2");
        for c in &t.clips {
            let midi = c.file.is_empty();
            if midi && t.kind != TrackKind::Midi && c.notes.is_empty() {
                continue;
            }
            let nombre = if midi { "MIDI".to_string() } else { Path::new(&c.file).file_stem().map_or_else(|| c.file.clone(), |n| n.to_string_lossy().to_string()) };
            let _ = writeln!(s, "    <ITEM");
            let _ = writeln!(s, "      POSITION {}", c.start);
            let _ = writeln!(s, "      LENGTH {}", c.len);
            let _ = writeln!(s, "      FADEIN 1 {} 0 1 0 0 0", c.fade_in);
            let _ = writeln!(s, "      FADEOUT 1 {} 0 1 0 0 0", c.fade_out);
            let _ = writeln!(s, "      VOLPAN {} 0 1 -1", db_a_lineal(c.gain_db));
            let _ = writeln!(s, "      SOFFS {}", if midi { 0.0 } else { c.offset });
            let _ = writeln!(s, "      NAME {}", comillas(&nombre));
            if midi {
                let _ = writeln!(s, "      <SOURCE MIDI");
                let _ = writeln!(s, "        HASDATA 1 960 QN");
                for e in eventos_midi(c, bpm) {
                    let _ = writeln!(s, "        {e}");
                }
                let _ = writeln!(s, "      >");
            } else {
                let tipo = match Path::new(&c.file).extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
                    Some("flac") => "FLAC",
                    Some("mp3") => "MP3",
                    Some("ogg") => "VORBIS",
                    _ => "WAVE",
                };
                let _ = writeln!(s, "      <SOURCE {tipo}");
                let _ = writeln!(s, "        FILE {}", comillas(&c.file));
                let _ = writeln!(s, "      >");
            }
            let _ = writeln!(s, "    >");
        }
        let _ = writeln!(s, "  >");
    }
    let _ = writeln!(s, ">");
    s
}

/// Escribe `<titulo>.rpp` en la carpeta de la canción y devuelve su ruta.
pub fn exportar_reaper(dir: &Path, titulo: &str) -> anyhow::Result<std::path::PathBuf> {
    let p = Project::load(dir)?;
    let ruta = dir.join(format!("{}.rpp", nombre_archivo(titulo)));
    std::fs::write(&ruta, reaper(&p))?;
    Ok(ruta)
}

/// Nombre de archivo seguro a partir del título.
pub fn nombre_archivo(titulo: &str) -> String {
    let n: String = titulo.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
    let n = n.trim().to_string();
    if n.is_empty() { "cancion".into() } else { n }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reaper_con_audio_y_midi() {
        let mut p = Project { bpm: 120.0, signature: (3, 4), sample_rate: 48_000, ..Default::default() };
        let mut voz = project::TrackState::default();
        (voz.name, voz.gain, voz.pan) = ("Voz".into(), 0.5, -0.25);
        voz.clips = vec![ClipState { file: "Audio Files/voz.wav".into(), start: 2.0, offset: 0.5, len: 3.0, fade_in: 0.1, gain_db: -6.0, ..Default::default() }];
        p.tracks.push(voz);
        let mut piano = project::TrackState::default();
        (piano.name, piano.kind) = ("Piano".into(), TrackKind::Midi);
        // Una negra (0,5 s a 120) desde el principio de la región.
        piano.clips = vec![ClipState { start: 0.0, len: 2.0, notes: vec![(0.0, 0.5, 60, 100)], ..Default::default() }];
        p.tracks.push(piano);
        let r = reaper(&p);
        assert!(r.contains("TEMPO 120 3 4"));
        assert!(r.contains("VOLPAN 0.5 -0.25 -1 -1 1"));
        assert!(r.contains("POSITION 2") && r.contains("SOFFS 0.5") && r.contains("FILE \"Audio Files/voz.wav\""));
        assert!(r.contains("E 0 90 3c 64") && r.contains("E 960 80 3c 00"), "{r}");
        // Bloques balanceados.
        assert_eq!(r.matches('<').count(), r.lines().filter(|l| l.trim() == ">").count());
    }
}

// ── Ardour ──

/// Unidad de tiempo de Ardour 7 en adelante (superclock por segundo).
const SUPERCLOCK: f64 = 282_240_000.0;

fn sc(seg: f64) -> String {
    format!("a{}", (seg.max(0.0) * SUPERCLOCK).round() as i64)
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Canales y frecuencia de un WAV (por su encabezado); `None` si no se puede leer.
fn datos_wav(ruta: &Path) -> Option<(usize, u32)> {
    use std::io::Read;
    let mut b = vec![0u8; 4096];
    let n = std::fs::File::open(ruta).ok()?.read(&mut b).ok()?;
    b.truncate(n);
    let mut i = 12;
    while i + 8 <= b.len() {
        let tam = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
        if &b[i..i + 4] == b"fmt " && i + 16 <= b.len() {
            let canales = u16::from_le_bytes([b[i + 10], b[i + 11]]).clamp(1, 2) as usize;
            let sr = u32::from_le_bytes([b[i + 12], b[i + 13], b[i + 14], b[i + 15]]);
            return Some((canales, sr));
        }
        i += 8 + tam + (tam & 1);
    }
    None
}

/// Sesión de Ardour (formato 7003, Ardour 7 a 9) con las pistas de audio y sus regiones.
pub fn ardour(p: &Project, dir: &Path, nombre: &str) -> String {
    // Ardour no convierte la frecuencia de los archivos: la sesión va a la de los archivos (la más
    // común entre ellos).
    let mut frecuencias: Vec<u32> = p.tracks.iter().flat_map(|t| &t.clips).filter(|c| !c.file.is_empty()).filter_map(|c| datos_wav(&dir.join(&c.file)).map(|d| d.1)).collect();
    frecuencias.sort();
    let sr = frecuencias.chunk_by(|a, b| a == b).max_by_key(|g| g.len()).map(|g| g[0]).unwrap_or(if p.sample_rate > 0 { p.sample_rate } else { 48_000 });
    let bpm = if p.bpm > 0.0 { p.bpm } else { 120.0 };
    let id = std::cell::Cell::new(1000u64);
    let nuevo = || {
        id.set(id.get() + 1);
        id.get()
    };
    let (mut fuentes, mut rutas, mut listas) = (String::new(), String::new(), String::new());
    // Una fuente por canal de cada archivo (se reutilizan entre regiones).
    let mut de_archivo: Vec<(String, Vec<u64>)> = Vec::new();
    let mut fin_cancion = 0.0f64;
    let ids_master = (nuevo(), nuevo(), nuevo(), nuevo(), nuevo(), nuevo());
    for (orden, t) in p.tracks.iter().enumerate() {
        if t.kind == TrackKind::Midi {
            continue;
        }
        let (rid, pl) = (nuevo(), nuevo());
        let mut en_lista = String::new();
        for c in t.clips.iter().filter(|c| !c.file.is_empty()) {
            let ruta = dir.join(&c.file);
            let fuentes_c = match de_archivo.iter().find(|f| f.0 == c.file) {
                Some(f) => f.1.clone(),
                None => {
                    let n = datos_wav(&ruta).map_or(2, |d| d.0);
                    let ids: Vec<u64> = (0..n).map(|_| nuevo()).collect();
                    for (ch, sid) in ids.iter().enumerate() {
                        fuentes += &format!("    <Source name=\"{}\" type=\"audio\" flags=\"\" id=\"{sid}\" captured-for=\"\" origin=\"\" channel=\"{ch}\" gain=\"1\"/>\n", xml(&ruta.to_string_lossy()));
                    }
                    de_archivo.push((c.file.clone(), ids.clone()));
                    ids
                }
            };
            let nombre_r = Path::new(&c.file).file_stem().map_or_else(|| c.file.clone(), |n| n.to_string_lossy().to_string());
            let fuentes_attr: String = fuentes_c.iter().enumerate().map(|(k, s)| format!(" source-{k}=\"{s}\" master-source-{k}=\"{s}\"")).collect();
            let fundido = |largo: f64, sube: bool| {
                let n = (largo * sr as f64).round().max(64.0) as i64;
                let (a, b) = if sube { (0.0, 1.0) } else { (1.0, 0.0) };
                format!("<AutomationList automation-id=\"{}\" id=\"{}\" interpolation-style=\"Linear\" time-domain=\"AudioTime\" state=\"Off\"><events>a0 {a}\na{} {b}\n</events></AutomationList>", if sube { "fadein" } else { "fadeout" }, nuevo(), (n as f64 * SUPERCLOCK / sr as f64) as i64)
            };
            let region = format!(
                "      <Region name=\"{}\" muted=\"0\" opaque=\"1\" locked=\"0\" video-locked=\"0\" automatic=\"0\" whole-file=\"0\" import=\"0\" external=\"1\" sync-marked=\"0\" left-of-split=\"0\" right-of-split=\"0\" hidden=\"0\" position-locked=\"0\" valid-transients=\"0\" start=\"{}\" length=\"{}\" position=\"{}\" sync-position=\"a0\" ancestral-start=\"a0\" ancestral-length=\"a0@{}\" stretch=\"1\" shift=\"1\" layering-index=\"0\" id=\"{}\" type=\"audio\"{fuentes_attr} channels=\"{}\" envelope-active=\"0\" default-fade-in=\"{}\" default-fade-out=\"{}\" fade-in-active=\"1\" fade-out-active=\"1\" scale-amplitude=\"{}\">\n        <FadeIn>{}</FadeIn>\n        <FadeOut>{}</FadeOut>\n      </Region>\n",
                xml(&nombre_r),
                sc(c.offset),
                // Un largo en Ardour 7+ es «distancia@posición».
                format!("{}@{}", sc(c.len), sc(c.start)),
                sc(c.start),
                sc(c.start),
                nuevo(),
                fuentes_c.len(),
                (c.fade_in <= 0.0) as u8,
                (c.fade_out <= 0.0) as u8,
                db_a_lineal(c.gain_db),
                fundido(c.fade_in.max(0.0014), true),
                fundido(c.fade_out.max(0.0014), false),
            );
            en_lista += &region;
            fin_cancion = fin_cancion.max(c.start + c.len);
        }
        listas += &format!("    <Playlist id=\"{pl}\" name=\"{}\" type=\"audio\" orig-track-id=\"{rid}\" shared-with-ids=\"\" frozen=\"0\" combine-ops=\"0\">\n{en_lista}    </Playlist>\n", xml(&t.name));
        let [r, g, b] = t.color;
        let color = ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | 0xff;
        let n = xml(&t.name);
        let pan = 0.5 - 0.5 * t.pan.clamp(-1.0, 1.0); // Ardour: 1 = izquierda.
        rutas += &format!(
            r#"    <Route version="7003" id="{rid}" name="{n}" default-type="audio" strict-io="1" active="1" denormal-protection="0" meter-point="MeterPostFader" disk-io-point="DiskIOPreFader" meter-type="MeterPeak" audio-playlist="{pl}" saved-meter-point="MeterPostFader" alignment-choice="Automatic" mode="Normal">
      <PresentationInfo order="{}" flags="AudioTrack,OrderSet" color="{color}"/>
      <Controllable name="solo" id="{}" flags="Toggle,RealTime" value="{}" self-solo="{}" soloed-by-upstream="0" soloed-by-downstream="0"/>
      <IO name="{n}" id="{}" direction="Input" default-type="audio">
        <Port name="{n}/audio_in 1" type="audio" direction="Input"/>
        <Port name="{n}/audio_in 2" type="audio" direction="Input"/>
      </IO>
      <IO name="{n}" id="{}" direction="Output" default-type="audio">
        <Port name="{n}/audio_out 1" type="audio" direction="Output"><Connection other="Master/audio_in 1"/></Port>
        <Port name="{n}/audio_out 2" type="audio" direction="Output"><Connection other="Master/audio_in 2"/></Port>
      </IO>
      <MuteMaster mute-point="PostFader,Listen,Main,SurroundSend" muted="{}"/>
      <Controllable name="mute" id="{}" flags="Toggle,RealTime" value="{}"/>
      <Pannable>
        <Controllable name="pan-azimuth" id="{}" flags="" value="{pan}"/>
      </Pannable>
      <Processor id="{}" name="Amp" active="1" user-latency="0" use-user-latency="0" type="amp">
        <Controllable name="gaincontrol" id="{}" flags="GainLike" value="{}"/>
      </Processor>
      <Processor id="{}" name="{n}" active="1" user-latency="0" use-user-latency="0" own-input="1" own-output="0" output="{n}" type="main-outs" role="Main">
        <PannerShell bypassed="0" user-panner="" linked-to-route="1"/>
      </Processor>
    </Route>
"#,
            orden + 1,
            nuevo(),
            t.solo as u8,
            t.solo as u8,
            nuevo(),
            nuevo(),
            t.mute as u8,
            nuevo(),
            t.mute as u8,
            nuevo(),
            nuevo(),
            nuevo(),
            t.gain,
            nuevo(),
        );
    }
    let (m0, m1, m2, m3, m4, m5) = ids_master;
    let master = format!(
        r#"    <Route version="7003" id="{m0}" name="Master" default-type="audio" strict-io="1" volume-applies-to-output="1" active="1" denormal-protection="0" meter-point="MeterOutput" disk-io-point="DiskIOPreFader" meter-type="MeterK14">
      <PresentationInfo order="0" flags="MasterOut,OrderSet" color="0"/>
      <IO name="Master" id="{m1}" direction="Input" default-type="audio">
        <Port name="Master/audio_in 1" type="audio" direction="Input"/>
        <Port name="Master/audio_in 2" type="audio" direction="Input"/>
      </IO>
      <IO name="Master" id="{m2}" direction="Output" default-type="audio">
        <Port name="Master/audio_out 1" type="audio" direction="Output"/>
        <Port name="Master/audio_out 2" type="audio" direction="Output"/>
      </IO>
      <Processor id="{m3}" name="Amp" active="1" user-latency="0" use-user-latency="0" type="amp">
        <Controllable name="gaincontrol" id="{m4}" flags="GainLike" value="1"/>
      </Processor>
      <Processor id="{m5}" name="Master" active="1" user-latency="0" use-user-latency="0" own-input="1" own-output="0" output="Master" type="main-outs" role="Main">
        <PannerShell bypassed="0" user-panner="" linked-to-route="1"/>
      </Processor>
    </Route>
"#
    );
    let (fin_id, lazo_id) = (nuevo(), nuevo());
    let lazo = if p.loop_secs.1 > p.loop_secs.0 {
        format!("    <Location id=\"{lazo_id}\" name=\"Loop\" start=\"{}\" end=\"{}\" flags=\"IsAutoLoop,IsHidden\" locked=\"0\" timestamp=\"0\" cue=\"0\" section=\"0\"/>\n", sc(p.loop_secs.0), sc(p.loop_secs.1))
    } else {
        String::new()
    };
    let marcas: String = p.markers.iter().map(|(t, n)| format!("    <Location id=\"{}\" name=\"{}\" start=\"{}\" end=\"{}\" flags=\"IsMark\" locked=\"0\" timestamp=\"0\" cue=\"0\" section=\"0\"/>\n", nuevo(), xml(n), sc(*t), sc(*t))).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Session version="7003" name="{}" sample-rate="{sr}" session-range-is-free="0" id-counter="{}" rg-counter="0" name-counter="1" event-counter="0" vca-counter="1">
  <ProgramVersion created-with="QUANTUM" modified-with="QUANTUM"/>
{config}
  <Metadata/>
  <Sources>
{fuentes}  </Sources>
  <Regions/>
  <Locations>
    <Location id="{fin_id}" name="session" start="a0" end="{}" flags="IsSessionRange" locked="0" timestamp="0" cue="0" section="0"/>
{lazo}{marcas}  </Locations>
  <Bundles/>
  <Routes>
{master}{rutas}  </Routes>
  <Playlists>
{listas}  </Playlists>
  <UnusedPlaylists/>
  <RouteGroups/>
  <TempoMap superclocks-per-second="282240000">
    <Tempos>
      <Tempo npm="{bpm}" enpm="{bpm}" note-type="4" type="Constant" locked-to-meter="0" continuing="0" active="1" sclock="0" quarters="0:0" bbt="1|1|0" omega="0"/>
    </Tempos>
    <Meters>
      <Meter note-value="{}" divisions-per-bar="{}" sclock="0" quarters="0:0" bbt="1|1|0"/>
    </Meters>
    <MusicTimes/>
  </TempoMap>
</Session>
"#,
        xml(nombre),
        id.get() + 10,
        sc(fin_cancion.max(1.0)),
        p.signature.1.max(1),
        p.signature.0.max(1),
        config = include_str!("ardour_config.xml"),
    )
}

/// Escribe una sesión de Ardour en `<carpeta de la canción>/Ardour/<título>/` (las carpetas que
/// Ardour espera, con el audio referido a los archivos de la canción) y devuelve el `.ardour`.
pub fn exportar_ardour(dir: &Path, titulo: &str) -> anyhow::Result<std::path::PathBuf> {
    let p = Project::load(dir)?;
    let nombre = nombre_archivo(titulo);
    let ses = dir.join("Ardour").join(&nombre);
    for sub in ["interchange", "peaks", "analysis", "dead", "export", "plugins", "externals"] {
        std::fs::create_dir_all(ses.join(sub))?;
    }
    let dir_abs = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let ruta = ses.join(format!("{nombre}.ardour"));
    std::fs::write(&ruta, ardour(&p, &dir_abs, &nombre))?;
    Ok(ruta)
}
