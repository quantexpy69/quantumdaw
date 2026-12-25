//! Ventana «Separar en pistas (IA)»: la región de audio elegida en voz, batería, bajo, guitarra,
//! piano y otros (modelo htdemucs de 6 fuentes, con el motor de procesador o el de GPU NVIDIA de
//! `nucleo::separar`). Se eligen las pistas que se quieren (lo demás puede ir junto en «Resto»).
//! Las pistas nuevas se escriben como WAV en la carpeta de la canción, quedan alineadas con la
//! región y con el color de su instrumento, y la región original se silencia (Ctrl+Z lo deshace).
use crate::App;
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Label, Orientation, glib};
use nucleo::separar::{self, FUENTES, Separacion};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool, mpsc},
};

fn estado_motores() -> String {
    format!(
        "Procesador: {} · GPU NVIDIA: {}",
        if separar::instalado_cpu().is_some() { "instalado" } else { "no instalado" },
        if separar::instalado_gpu().is_some() { "instalado" } else { "no instalado" }
    )
}

pub fn abrir(e: &Rc<App>, k: usize, j: usize) {
    let Some((c, nombre)) = e.pistas.borrow().get(k).and_then(|p| p.clips.get(j)).and_then(|c| {
        let b = c.buf()?;
        Some((c.clone(), std::path::Path::new(&b.file).file_stem().map_or("Región".into(), |s| s.to_string_lossy().to_string())))
    }) else {
        *e.aviso.borrow_mut() = Some("Elige una región de audio para separarla".into());
        return;
    };
    let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
    let v = gtk::Window::builder().title("Separar en pistas (IA)").default_width(480).build();
    v.set_transient_for(e.ventana.borrow().as_ref());
    let caja = Caja::new(Orientation::Vertical, 10);
    caja.set_margin_top(14);
    caja.set_margin_bottom(14);
    caja.set_margin_start(16);
    caja.set_margin_end(16);
    let t = Label::new(Some(&format!("«{nombre}» · {:.1} s", c.len as f64 / sr as f64)));
    t.add_css_class("ap-titulo");
    t.set_xalign(0.0);
    caja.append(&t);
    let d = Label::new(Some("Elige las pistas que quieres. Se crean debajo, alineadas con la región, y la región original queda silenciada."));
    d.add_css_class("info");
    d.set_wrap(true);
    d.set_xalign(0.0);
    caja.append(&d);
    // Fuentes con su color.
    let rejilla = gtk::Grid::new();
    rejilla.set_column_spacing(18);
    rejilla.set_row_spacing(6);
    let mut checks = vec![];
    for (i, (_, nombre_f, color)) in FUENTES.iter().enumerate() {
        let fila = Caja::new(Orientation::Horizontal, 8);
        let punto = gtk::DrawingArea::new();
        punto.set_content_width(12);
        punto.set_content_height(12);
        punto.set_valign(Align::Center);
        let col = *color;
        punto.set_draw_func(move |_, cr, w, h| {
            cr.set_source_rgb(((col >> 16) & 255) as f64 / 255.0, ((col >> 8) & 255) as f64 / 255.0, (col & 255) as f64 / 255.0);
            cr.arc(w as f64 / 2.0, h as f64 / 2.0, 5.5, 0.0, std::f64::consts::TAU);
            let _ = cr.fill();
        });
        let ch = gtk::CheckButton::with_label(nombre_f);
        // Por defecto: voz, batería, bajo y otros.
        ch.set_active(matches!(i, 0 | 1 | 2 | 5));
        fila.append(&punto);
        fila.append(&ch);
        rejilla.attach(&fila, (i % 3) as i32, (i / 3) as i32, 1, 1);
        checks.push(ch);
    }
    caja.append(&rejilla);
    let resto = gtk::CheckButton::with_label("Juntar lo que no elijas en una pista «Resto»");
    caja.append(&resto);
    // Motor.
    let motores = Caja::new(Orientation::Horizontal, 8);
    let cpu = gtk::ToggleButton::with_label("Procesador");
    let gpu = gtk::ToggleButton::with_label("GPU NVIDIA (más rápido)");
    gpu.set_group(Some(&cpu));
    if separar::instalado_gpu().is_some() {
        gpu.set_active(true);
    } else {
        cpu.set_active(true);
    }
    motores.append(&cpu);
    motores.append(&gpu);
    motores.add_css_class("eleccion");
    motores.set_halign(Align::Start);
    caja.append(&motores);
    let estado = Label::new(Some(&estado_motores()));
    estado.add_css_class("info");
    estado.set_xalign(0.0);
    estado.set_wrap(true);
    caja.append(&estado);
    let instalar = Caja::new(Orientation::Horizontal, 8);
    let inst_cpu = gtk::Button::with_label("Instalar motor de procesador (unos 60 MB)");
    let inst_gpu = gtk::Button::with_label("Instalar motor GPU (unos 2,5 GB)");
    inst_cpu.add_css_class("chico");
    inst_gpu.add_css_class("chico");
    inst_cpu.set_visible(separar::instalado_cpu().is_none());
    inst_gpu.set_visible(separar::instalado_gpu().is_none());
    instalar.append(&inst_cpu);
    instalar.append(&inst_gpu);
    caja.append(&instalar);
    let barra = gtk::ProgressBar::new();
    barra.set_visible(false);
    caja.append(&barra);
    let botones = Caja::new(Orientation::Horizontal, 8);
    botones.set_halign(Align::End);
    let cancelar = gtk::Button::with_label("Cancelar");
    cancelar.set_sensitive(false);
    let separar_b = gtk::Button::with_label("Separar");
    separar_b.add_css_class("suggested-action");
    botones.append(&cancelar);
    botones.append(&separar_b);
    caja.append(&botones);
    v.set_child(Some(&caja));

    let (tx, rx) = mpsc::channel::<Separacion>();
    let corte: Rc<RefCell<Option<Arc<AtomicBool>>>> = Rc::new(RefCell::new(None));
    // Instalar motores.
    for (b, cual) in [(inst_cpu.clone(), "cpu"), (inst_gpu.clone(), "gpu")] {
        let (tx, estado, ic, ig) = (tx.clone(), estado.clone(), inst_cpu.clone(), inst_gpu.clone());
        b.connect_clicked(move |_| {
            ic.set_sensitive(false);
            ig.set_sensitive(false);
            estado.set_text("Instalando… (puede tardar varios minutos)");
            separar::instalar(cual, &tx);
        });
    }
    // Separar.
    {
        let (e, tx, corte, barra, estado, cancelar2, gpu) = (e.clone(), tx.clone(), corte.clone(), barra.clone(), estado.clone(), cancelar.clone(), gpu.clone());
        let checks = checks.clone();
        let resto = resto.clone();
        separar_b.connect_clicked(move |b| {
            let mascara = checks.iter().enumerate().filter(|(_, c)| c.is_active()).fold(0u32, |m, (i, _)| m | (1 << i));
            let (a, z) = c.buf().map_or((0, 0), |buf| ((c.offset as usize).min(buf.frames.len()), ((c.offset + c.len) as usize).min(buf.frames.len())));
            let tramo = c.buf().map(|buf| buf.frames[a..z].to_vec()).unwrap_or_default();
            let flag = Arc::new(AtomicBool::new(false));
            match separar::lanzar(tramo, sr, nombre.clone(), c.start, (k, j), mascara, resto.is_active(), gpu.is_active(), &tx, flag.clone()) {
                Ok(t) => {
                    *corte.borrow_mut() = Some(flag);
                    b.set_sensitive(false);
                    cancelar2.set_sensitive(true);
                    barra.set_visible(true);
                    barra.set_fraction(0.0);
                    estado.set_text(&t);
                }
                Err(t) => estado.set_text(&t),
            }
            let _ = &e;
        });
    }
    {
        let corte = corte.clone();
        cancelar.connect_clicked(move |_| {
            if let Some(f) = corte.borrow().as_ref() {
                f.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        });
    }
    // Lo que llega del separador o de la instalación.
    let (e2, v2) = (e.clone(), v.clone());
    glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
        while let Ok(m) = rx.try_recv() {
            match m {
                Separacion::Progreso(f, t) => {
                    barra.set_fraction(f as f64);
                    estado.set_text(&t);
                }
                Separacion::Error(t) => {
                    estado.set_text(&t);
                    barra.set_visible(false);
                    separar_b.set_sensitive(true);
                    cancelar.set_sensitive(false);
                }
                Separacion::Listo { nombre, inicio, region, pistas } => {
                    let t = colocar(&e2, &nombre, inicio, region, pistas);
                    estado.set_text(&t);
                    *e2.aviso.borrow_mut() = Some(t);
                    barra.set_fraction(1.0);
                    separar_b.set_sensitive(true);
                    cancelar.set_sensitive(false);
                }
                Separacion::Instalando(l) => estado.set_text(&l),
                Separacion::Instalado(_, t) => {
                    estado.set_text(&format!("{t} · {}", estado_motores()));
                    inst_cpu.set_visible(separar::instalado_cpu().is_none());
                    inst_gpu.set_visible(separar::instalado_gpu().is_none());
                    inst_cpu.set_sensitive(true);
                    inst_gpu.set_sensitive(true);
                }
            }
        }
        if v2.is_visible() { glib::ControlFlow::Continue } else { glib::ControlFlow::Break }
    });
    v.present();
}

/// Pone las pistas separadas al final, alineadas con la región y con el color de su instrumento,
/// escritas como WAV en la carpeta de la canción; silencia la región original.
fn colocar(e: &Rc<App>, nombre: &str, inicio: u64, region: (usize, usize), pistas: Vec<(String, u32, Vec<[f32; 2]>)>) -> String {
    let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
    let dir = e.dir.borrow().clone();
    e.paso(false);
    let n = pistas.len();
    let alto = e.pistas.borrow().first().map_or(nucleo::pista::ALTO_PISTA, |p| p.alto);
    for (fuente, color, frames) in pistas {
        // El archivo dentro de la canción (sin pisar otro con el mismo nombre).
        let mut rel = format!("{}/{nombre} - {fuente}.wav", project::AUDIO_DIR);
        if let Some(d) = &dir {
            let _ = std::fs::create_dir_all(d.join(project::AUDIO_DIR));
            let mut k = 2;
            while d.join(&rel).exists() {
                rel = format!("{}/{nombre} - {fuente} {k}.wav", project::AUDIO_DIR);
                k += 1;
            }
            let muestras: Vec<f32> = frames.iter().flat_map(|f| [f[0], f[1]]).collect();
            let _ = project::write_wav(&d.join(&rel), sr, 2, 24, &muestras);
        }
        let clip = engine::Clip::audio(engine::AudioBuf::new(rel, frames), inicio);
        let mut p = nucleo::pista::Pista::nueva(format!("{fuente} ({nombre})"), color, nucleo::pista::TipoPista::Audio, vec![clip]);
        p.alto = alto;
        p.icono = match fuente.as_str() {
            "Voz" => "voz",
            "Batería" => "bateria",
            "Bajo" => "bajo",
            "Guitarra" => "guitarra",
            "Piano" => "teclado",
            _ => "",
        }
        .into();
        e.pistas.borrow_mut().push(p);
    }
    if let Some(c) = e.pistas.borrow_mut().get_mut(region.0).and_then(|p| p.clips.get_mut(region.1)) {
        c.gain = 0.0;
    }
    e.cambios.set(true);
    e.reconstruir();
    let f = e.al_cambiar.borrow().clone();
    if let Some(f) = f {
        f();
    }
    format!("«{nombre}» separada en {n} pistas (la región original quedó silenciada; Ctrl+Z lo deshace)")
}
