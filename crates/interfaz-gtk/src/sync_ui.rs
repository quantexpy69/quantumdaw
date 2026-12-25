//! Ventana «QUANTUM Sync»: iguala voces dobladas, coros y armonías a una voz guía en tiempo, tono y
//! (si se quiere) volumen (`engine::igualar`).
//!
//! Un carril por pista de audio, con su onda en el tiempo: la guía arriba y debajo las demás, con la
//! guía tenue detrás para comparar. Arrastrar sobre las ondas elige un rango (se iguala solo eso);
//! si no, toda la pista o el loop. «Igualar» calcula y muestra el antes y el después de cada carril
//! (se puede ver uno, otro o los dos y escuchar cada uno, solo o con la guía de fondo); «Aplicar»
//! reemplaza las regiones por las igualadas, escritas como WAV en la canción (un solo Ctrl+Z).
use crate::App;
use engine::{Clip, Source, igualar};
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Label, Orientation, cairo, gdk, glib};
use nucleo::sync_voces::{Aviso, Region, empalmar};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc},
};

/// Frames por punto de las ondas guardadas.
const BLOQUE: u64 = 256;
const ALTO_CARRIL: i32 = 92;
const REGLA: i32 = 24;

fn rgb(c: u32) -> (f64, f64, f64) {
    (((c >> 16) & 255) as f64 / 255.0, ((c >> 8) & 255) as f64 / 255.0, (c & 255) as f64 / 255.0)
}

/// Mínimo y máximo (mono) de lo que suenan `clips` en cada bloque entre `t0` y `t1`.
fn picos(clips: &[Clip], t0: u64, t1: u64) -> Vec<(f32, f32)> {
    let n = ((t1 - t0) / BLOQUE + 1) as usize;
    let mut suma = vec![0f32; BLOQUE as usize];
    let mut out = Vec::with_capacity(n);
    for b in 0..n as u64 {
        let (a, z) = (t0 + b * BLOQUE, (t0 + (b + 1) * BLOQUE).min(t1));
        if z <= a {
            out.push((0.0, 0.0));
            continue;
        }
        suma.iter_mut().for_each(|s| *s = 0.0);
        let mut algo = false;
        for c in clips {
            let Some(buf) = c.buf() else { continue };
            let (ca, cz) = (c.start.max(a), (c.start + c.len).min(z));
            for t in ca..cz {
                if let Some(s) = buf.frames.get((c.offset + t - c.start) as usize) {
                    suma[(t - a) as usize] += (s[0] + s[1]) * 0.5 * c.gain;
                    algo = true;
                }
            }
        }
        out.push(if algo { suma[..(z - a) as usize].iter().fold((0f32, 0f32), |(lo, hi), v| (lo.min(*v), hi.max(*v))) } else { (0.0, 0.0) });
    }
    out
}

/// Lo que suenan `clips` entre `desde` y `desde + largo` (estéreo).
fn audio_de(clips: &[Clip], desde: u64, largo: u64) -> Vec<[f32; 2]> {
    let mut out = vec![[0f32; 2]; largo as usize];
    for c in clips {
        let Some(b) = c.buf() else { continue };
        let (a, z) = (c.start.max(desde), (c.start + c.len).min(desde + largo));
        for t in a..z {
            if let (Some(s), Some(o)) = (b.frames.get((c.offset + t - c.start) as usize), out.get_mut((t - desde) as usize)) {
                o[0] += s[0] * c.gain;
                o[1] += s[1] * c.gain;
            }
        }
    }
    out
}

struct Carril {
    pista: usize,
    color: u32,
    antes: Vec<(f32, f32)>,
    despues: Option<Vec<(f32, f32)>>,
    incluido: gtk::CheckButton,
    /// Reproductor: M la saca de la mezcla; S deja sonar solo las que tienen S.
    mute: gtk::ToggleButton,
    solo: gtk::ToggleButton,
}

pub struct Sync {
    e: Rc<App>,
    area: gtk::DrawingArea,
    cabeceras: Caja,
    estado: Label,
    guia: gtk::DropDown,
    /// Pistas de audio (índice) en el orden del desplegable.
    pistas: Vec<usize>,
    carriles: RefCell<Vec<Carril>>,
    /// Lo que abarcan las pistas de audio (frames) y lo que se ve.
    total: (u64, u64),
    vista: Cell<(u64, u64)>,
    rango: Cell<Option<(u64, u64)>>,
    arrastre: Cell<Option<u64>>,
    alcance_loop: gtk::ToggleButton,
    /// 0 antes, 1 después, 2 los dos.
    ver: Cell<u8>,
    resultado: RefCell<Vec<Region>>,
    /// Lo que se escucha: desde qué frame del tiempo (para el cursor).
    escucha: Cell<Option<u64>>,
    /// Reproductor de todas las pistas: si lo que suena es la mezcla, dónde quedó en pausa (o
    /// donde se hizo clic) y qué versión suena.
    mezcla: Cell<bool>,
    cabezal: Cell<Option<u64>>,
    mezcla_despues: Cell<bool>,
    repetir: gtk::ToggleButton,
    play_b: gtk::Button,
    reloj: Label,
    suave: crate::suave::Suave,
    deshacer_b: gtk::Button,
    con_guia: gtk::CheckButton,
    igualar_b: gtk::Button,
    aplicar_b: gtk::Button,
    descartar_b: gtk::Button,
    tiempo: gtk::Scale,
    tono: gtk::Scale,
    volumen: gtk::Scale,
    margen: gtk::Scale,
}

/// Deslizador con su nombre y el valor.
fn deslizador(fila: &Caja, nombre: &str, ayuda: &str, min: f64, max: f64, valor: f64, unidad: &'static str) -> gtk::Scale {
    let g = Caja::new(Orientation::Vertical, 0);
    g.set_hexpand(true);
    let arriba = Caja::new(Orientation::Horizontal, 4);
    let l = Label::new(Some(nombre));
    l.add_css_class("info");
    l.set_xalign(0.0);
    l.set_hexpand(true);
    let v = Label::new(Some(&format!("{valor:.0} {unidad}")));
    v.add_css_class("sync-valor");
    arriba.append(&l);
    arriba.append(&v);
    let s = gtk::Scale::with_range(Orientation::Horizontal, min, max, 1.0);
    s.set_value(valor);
    g.set_tooltip_text(Some(ayuda));
    s.connect_value_changed(move |s| v.set_text(&format!("{:.0} {unidad}", s.value())));
    g.append(&arriba);
    g.append(&s);
    fila.append(&g);
    s
}

fn eleccion(textos: &[&str], ayuda: &[&str]) -> (Caja, Vec<gtk::ToggleButton>) {
    let c = Caja::new(Orientation::Horizontal, 0);
    c.add_css_class("eleccion");
    c.set_valign(Align::Center);
    let mut v: Vec<gtk::ToggleButton> = vec![];
    for (t, a) in textos.iter().zip(ayuda) {
        let b = gtk::ToggleButton::with_label(t);
        b.set_tooltip_text(Some(a));
        b.set_group(v.first());
        c.append(&b);
        v.push(b);
    }
    v[0].set_active(true);
    (c, v)
}

pub fn abrir(e: &Rc<App>) {
    let pistas: Vec<usize> = e.pistas.borrow().iter().enumerate().filter(|(_, p)| p.clips.iter().any(|c| c.buf().is_some())).map(|(i, _)| i).collect();
    if pistas.len() < 2 {
        *e.aviso.borrow_mut() = Some("QUANTUM Sync necesita al menos dos pistas con audio (la guía y la que se iguala)".into());
        return;
    }
    let (mut t0, mut t1) = (u64::MAX, 0);
    for &i in &pistas {
        for c in e.pistas.borrow()[i].clips.iter().filter(|c| c.buf().is_some()) {
            t0 = t0.min(c.start);
            t1 = t1.max(c.start + c.len);
        }
    }
    let v = gtk::Window::builder().title("QUANTUM Sync").default_width(1180).default_height(720).build();
    v.set_transient_for(e.ventana.borrow().as_ref());
    let raiz = Caja::new(Orientation::Vertical, 0);
    // Barra de arriba.
    let barra = Caja::new(Orientation::Horizontal, 10);
    barra.add_css_class("sync-barra");
    let titulo = Label::new(Some("QUANTUM Sync"));
    titulo.add_css_class("ap-titulo");
    barra.append(&titulo);
    let l = Label::new(Some("Guía"));
    l.add_css_class("info");
    barra.append(&l);
    let nombres: Vec<String> = pistas.iter().map(|&i| format!("{} · {}", i + 1, e.pistas.borrow()[i].nombre)).collect();
    let guia = gtk::DropDown::from_strings(&nombres.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    guia.set_tooltip_text(Some("La voz que se toma como referencia"));
    let elegida = e.elegida.get().and_then(|k| pistas.iter().position(|i| *i == k)).unwrap_or(0);
    guia.set_selected(elegida as u32);
    barra.append(&guia);
    let (alcance, alc) = eleccion(&["Rango o toda la pista", "Solo el loop"], &["Lo marcado arrastrando sobre las ondas; sin marca, toda la pista", "Lo que está dentro del loop del arreglo"]);
    barra.append(&alcance);
    let (ver_c, ver_b) = eleccion(&["Antes", "Después", "Los dos"], &["La onda original", "La onda igualada", "La original en contorno y la igualada encima"]);
    ver_b[2].set_active(true);
    barra.append(&ver_c);
    let espacio = Caja::new(Orientation::Horizontal, 0);
    espacio.set_hexpand(true);
    barra.append(&espacio);
    let mut zb = vec![];
    for (ic, ay) in [("zoom-out-symbolic", "Alejar"), ("zoom-in-symbolic", "Acercar (Ctrl+rueda)"), ("zoom-fit-best-symbolic", "Ver todo")] {
        let b = gtk::Button::from_icon_name(ic);
        b.set_tooltip_text(Some(ay));
        b.add_css_class("flat");
        barra.append(&b);
        zb.push(b);
    }
    let con_guia = gtk::CheckButton::with_label("Escuchar con la guía");
    con_guia.set_tooltip_text(Some("Con «▶ Antes» o «▶ Después» de un carril, la guía suena de fondo"));
    barra.append(&con_guia);
    raiz.append(&barra);
    // Carriles: cabeceras a la izquierda y ondas a la derecha.
    let medio = Caja::new(Orientation::Horizontal, 0);
    let cabeceras = Caja::new(Orientation::Vertical, 0);
    cabeceras.set_size_request(200, -1);
    cabeceras.set_hexpand(false);
    cabeceras.add_css_class("sync-cabeceras");
    let area = gtk::DrawingArea::new();
    area.set_hexpand(true);
    medio.append(&cabeceras);
    medio.append(&area);
    let desliza = gtk::ScrolledWindow::new();
    desliza.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    desliza.set_vexpand(true);
    desliza.set_child(Some(&medio));
    raiz.append(&desliza);
    // Reproductor: todas las pistas juntas (o las que se elijan con M y S), antes o después.
    let transporte = Caja::new(Orientation::Horizontal, 8);
    transporte.add_css_class("sync-transporte");
    let boton = |icono: &str, ayuda: &str| {
        let b = gtk::Button::from_icon_name(icono);
        b.set_tooltip_text(Some(ayuda));
        b.add_css_class("sync-tr");
        transporte.append(&b);
        b
    };
    let inicio_b = boton("media-skip-backward-symbolic", "Al principio (del rango o de las pistas)");
    let play_b = boton("media-playback-start-symbolic", "Reproducir todas las pistas que suenan (Espacio)");
    play_b.add_css_class("sync-play");
    let parar = boton("media-playback-stop-symbolic", "Parar");
    let reloj = Label::new(Some("0:00.0"));
    reloj.add_css_class("sync-reloj");
    transporte.append(&reloj);
    let l = Label::new(Some("Versión"));
    l.add_css_class("info");
    l.set_margin_start(10);
    transporte.append(&l);
    let (version_c, version_b) = eleccion(&["Antes", "Después"], &["Todas suenan como estaban", "Las igualadas suenan con su versión nueva (se cambia sin cortar)"]);
    version_b[0].set_active(true);
    transporte.append(&version_c);
    let repetir = gtk::ToggleButton::with_label("Repetir");
    repetir.set_tooltip_text(Some("Vuelve a empezar al terminar el rango (o las pistas)"));
    repetir.add_css_class("sync-repetir");
    transporte.append(&repetir);
    let espacio = Caja::new(Orientation::Horizontal, 0);
    espacio.set_hexpand(true);
    transporte.append(&espacio);
    let ayuda = Label::new(Some("M saca una pista de la mezcla · S deja sonar solo esa"));
    ayuda.add_css_class("info");
    transporte.append(&ayuda);
    let todas_b = gtk::Button::with_label("Que suenen todas");
    todas_b.add_css_class("chico");
    todas_b.set_tooltip_text(Some("Quita todas las M y las S"));
    transporte.append(&todas_b);
    raiz.append(&transporte);
    // Ajustes y botones.
    let abajo = Caja::new(Orientation::Horizontal, 18);
    abajo.add_css_class("sync-abajo");
    let def = igualar::Ajustes::default();
    let tiempo = deslizador(&abajo, "Tiempo", "Cuánto se acerca el tiempo de cada sílaba al de la guía", 0.0, 100.0, (def.tiempo * 100.0) as f64, "%");
    let tono = deslizador(&abajo, "Tono", "Cuánto copia la afinación, los deslizamientos y el vibrato de la guía (cada voz conserva su nota)", 0.0, 100.0, (def.tono * 100.0) as f64, "%");
    let volumen = deslizador(&abajo, "Volumen", "Cuánto sigue la envolvente de volumen de la guía", 0.0, 100.0, (def.volumen * 100.0) as f64, "%");
    let margen = deslizador(&abajo, "Margen", "Lo más que se puede correr un instante para alcanzar a la guía", 10.0, 500.0, def.margen_ms as f64, "ms");
    let botones = Caja::new(Orientation::Horizontal, 8);
    botones.set_valign(Align::Center);
    let descartar_b = gtk::Button::with_label("Descartar");
    let igualar_b = gtk::Button::with_label("Igualar");
    igualar_b.add_css_class("azul");
    let aplicar_b = gtk::Button::with_label("Aplicar a las pistas");
    aplicar_b.add_css_class("suggested-action");
    descartar_b.set_sensitive(false);
    aplicar_b.set_sensitive(false);
    let deshacer_b = gtk::Button::with_label("Deshacer lo aplicado");
    deshacer_b.set_tooltip_text(Some("Vuelve las pistas a como estaban antes de «Aplicar» (Ctrl+Z)"));
    deshacer_b.set_sensitive(false);
    botones.append(&deshacer_b);
    botones.append(&descartar_b);
    botones.append(&igualar_b);
    botones.append(&aplicar_b);
    abajo.append(&botones);
    raiz.append(&abajo);
    let estado = Label::new(Some("Marca «Igualar» en las pistas que quieres igualar a la guía (solo esas cambian), elige un rango arrastrando (o toda la pista) y pulsa «Igualar»."));
    estado.add_css_class("info");
    estado.add_css_class("sync-estado");
    estado.set_xalign(0.0);
    raiz.append(&estado);
    v.set_child(Some(&raiz));

    let s = Rc::new(Sync {
        e: e.clone(),
        area,
        cabeceras,
        estado,
        guia,
        pistas,
        carriles: RefCell::new(vec![]),
        total: (t0, t1),
        vista: Cell::new((t0, t1)),
        rango: Cell::new(None),
        arrastre: Cell::new(None),
        alcance_loop: alc[1].clone(),
        ver: Cell::new(2),
        resultado: RefCell::new(vec![]),
        escucha: Cell::new(None),
        mezcla: Cell::new(false),
        cabezal: Cell::new(None),
        mezcla_despues: Cell::new(false),
        repetir,
        play_b,
        reloj,
        suave: crate::suave::Suave::default(),
        deshacer_b,
        con_guia,
        igualar_b,
        aplicar_b,
        descartar_b,
        tiempo,
        tono,
        volumen,
        margen,
    });
    s.armar_carriles();
    for (n, b) in ver_b.iter().enumerate() {
        let w = Rc::downgrade(&s);
        b.connect_toggled(move |b| {
            if b.is_active()
                && let Some(s) = w.upgrade()
            {
                s.ver.set(n as u8);
                s.area.queue_draw();
            }
        });
    }
    {
        let w = Rc::downgrade(&s);
        s.guia.connect_selected_notify(move |_| {
            if let Some(s) = w.upgrade() {
                s.resultado.borrow_mut().clear();
                s.aplicar_b.set_sensitive(false);
                s.descartar_b.set_sensitive(false);
                s.armar_carriles();
            }
        });
    }
    for (n, b) in zb.iter().enumerate() {
        let w = Rc::downgrade(&s);
        b.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                match n {
                    0 => s.zoom(1.6, 0.5),
                    1 => s.zoom(1.0 / 1.6, 0.5),
                    _ => s.vista.set(s.total),
                }
                s.area.queue_draw();
            }
        });
    }
    {
        let w = Rc::downgrade(&s);
        parar.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                s.parar();
                s.cabezal.set(None);
                s.area.queue_draw();
            }
        });
        let w = Rc::downgrade(&s);
        s.play_b.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                s.tocar();
            }
        });
        let w = Rc::downgrade(&s);
        inicio_b.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                let (a, _) = s.tramo_mezcla();
                s.ir_a(a);
            }
        });
        for (n, b) in version_b.iter().enumerate() {
            let w = Rc::downgrade(&s);
            b.connect_toggled(move |b| {
                if b.is_active()
                    && let Some(s) = w.upgrade()
                {
                    s.mezcla_despues.set(n == 1);
                    if n == 1 && s.resultado.borrow().is_empty() {
                        s.estado.set_text("Todavía no hay versión igualada: pulsa «Igualar» (mientras, «Después» suena igual que «Antes»).");
                    }
                    s.rehacer_mezcla();
                }
            });
        }
        let w = Rc::downgrade(&s);
        s.repetir.connect_toggled(move |b| {
            if let Some(s) = w.upgrade()
                && s.mezcla.get()
                && let Some(m) = &s.e.motor
            {
                m.motor.preview_loop.store(b.is_active(), Relaxed);
            }
        });
        let w = Rc::downgrade(&s);
        s.deshacer_b.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                s.deshacer();
            }
        });
        let w = Rc::downgrade(&s);
        todas_b.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                for c in s.carriles.borrow().iter() {
                    c.mute.set_active(false);
                    c.solo.set_active(false);
                }
            }
        });
        // Espacio: reproducir o pausar (salvo escribiendo en un campo).
        let teclas = gtk::EventControllerKey::new();
        let w = Rc::downgrade(&s);
        teclas.connect_key_pressed(move |_, k, _, mods| {
            let Some(s) = w.upgrade() else { return glib::Propagation::Proceed };
            if k == gdk::Key::space {
                s.tocar();
                return glib::Propagation::Stop;
            }
            // Ctrl+Z aquí también deshace lo aplicado (la ventana de Sync no tiene los atajos del DAW).
            if mods.contains(gdk::ModifierType::CONTROL_MASK) && matches!(k, gdk::Key::z | gdk::Key::Z) {
                s.deshacer();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        teclas.set_propagation_phase(gtk::PropagationPhase::Capture);
        v.add_controller(teclas);
    }
    {
        let w = Rc::downgrade(&s);
        s.igualar_b.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                s.igualar();
            }
        });
    }
    {
        let w = Rc::downgrade(&s);
        s.aplicar_b.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                s.aplicar();
            }
        });
    }
    {
        let w = Rc::downgrade(&s);
        s.descartar_b.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                s.resultado.borrow_mut().clear();
                s.carriles.borrow_mut().iter_mut().for_each(|c| c.despues = None);
                s.aplicar_b.set_sensitive(false);
                s.descartar_b.set_sensitive(false);
                s.estado.set_text("Se descartó lo igualado.");
                s.area.queue_draw();
            }
        });
    }
    Sync::conectar(&s);
    {
        // La ventana se queda con la ventanita viva hasta que se cierra.
        let s2 = s.clone();
        v.connect_close_request(move |_| {
            s2.parar();
            glib::Propagation::Proceed
        });
    }
    v.present();
    // QUANTUM_PRUEBA_SYNC=igualar: elige un rango y empieza a igualar al abrir (pruebas).
    if std::env::var("QUANTUM_PRUEBA_SYNC").is_ok_and(|v| v == "igualar") {
        let sr = s.sr() as u64;
        s.rango.set(Some((t0 + sr, (t0 + 9 * sr).min(t1))));
        s.igualar();
        // QUANTUM_PRUEBA_SYNC_APLICAR=1: aplica cuando termina.
        if std::env::var_os("QUANTUM_PRUEBA_SYNC_APLICAR").is_some() {
            let w = Rc::downgrade(&s);
            glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
                let Some(s) = w.upgrade() else { return glib::ControlFlow::Break };
                if s.resultado.borrow().is_empty() {
                    return glib::ControlFlow::Continue;
                }
                s.aplicar();
                glib::ControlFlow::Break
            });
        }
    }
}

impl Sync {
    fn sr(&self) -> u32 {
        self.e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate)
    }

    fn guia_pista(&self) -> usize {
        self.pistas[(self.guia.selected() as usize).min(self.pistas.len() - 1)]
    }

    /// Un carril por pista de audio, la guía primero.
    fn armar_carriles(self: &Rc<Self>) {
        while let Some(h) = self.cabeceras.first_child() {
            self.cabeceras.remove(&h);
        }
        let g = self.guia_pista();
        let regla = Caja::new(Orientation::Horizontal, 0);
        regla.set_size_request(-1, REGLA);
        regla.add_css_class("sync-regla");
        self.cabeceras.append(&regla);
        let mut orden = vec![g];
        orden.extend(self.pistas.iter().copied().filter(|&i| i != g));
        let mut carriles = vec![];
        for i in orden {
            let (nombre, color, clips) = {
                let p = &self.e.pistas.borrow()[i];
                (p.nombre.clone(), p.color, p.clips.clone())
            };
            let cab = Caja::new(Orientation::Vertical, 4);
            cab.add_css_class("sync-cabecera");
            cab.set_size_request(-1, ALTO_CARRIL);
            let arriba = Caja::new(Orientation::Horizontal, 6);
            let punto = gtk::DrawingArea::new();
            punto.set_content_width(10);
            punto.set_content_height(10);
            punto.set_valign(Align::Center);
            punto.set_draw_func(move |_, cr, w, h| {
                let (r, gg, b) = rgb(color);
                cr.set_source_rgb(r, gg, b);
                cr.arc(w as f64 / 2.0, h as f64 / 2.0, 4.5, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            });
            let n = Label::new(Some(&format!("{} · {nombre}", i + 1)));
            n.add_css_class("sync-nombre");
            n.set_xalign(0.0);
            n.set_hexpand(true);
            n.set_ellipsize(gtk::pango::EllipsizeMode::End);
            arriba.append(&punto);
            arriba.append(&n);
            let mute = gtk::ToggleButton::with_label("M");
            mute.add_css_class("ms");
            mute.add_css_class("mute");
            mute.set_tooltip_text(Some("No escucharla en el reproductor de Sync (no cambia la canción)"));
            let solo = gtk::ToggleButton::with_label("S");
            solo.add_css_class("ms");
            solo.add_css_class("solo");
            solo.set_tooltip_text(Some("Escuchar solo esta en el reproductor de Sync (con S en varias, suenan esas; no cambia la canción)"));
            for b in [&mute, &solo] {
                b.set_valign(Align::Center);
                let w = Rc::downgrade(self);
                b.connect_toggled(move |_| {
                    if let Some(s) = w.upgrade() {
                        s.rehacer_mezcla();
                        s.area.queue_draw();
                    }
                });
                arriba.append(b);
            }
            cab.append(&arriba);
            let incluido = gtk::CheckButton::with_label("Igualar");
            if i == g {
                let insignia = Label::new(Some("GUÍA"));
                insignia.add_css_class("sync-insignia");
                insignia.set_halign(Align::Start);
                cab.append(&insignia);
            } else {
                // Solo las que se eligen: de entrada, las marcadas en el arreglo (Ctrl+clic).
                incluido.set_active(self.e.pistas.borrow()[i].marcada && i != g);
                incluido.set_tooltip_text(Some("Igualar esta pista a la guía: solo las marcadas cambian al aplicar"));
                let w = Rc::downgrade(self);
                incluido.connect_toggled(move |_| {
                    if let Some(s) = w.upgrade() {
                        s.area.queue_draw();
                    }
                });
                cab.append(&incluido);
            }
            let oir = Caja::new(Orientation::Horizontal, 4);
            let opciones: &[(&str, bool)] = if i == g { &[("▶ Escuchar", false)] } else { &[("▶ Antes", false), ("▶ Después", true)] };
            for &(t, despues) in opciones {
                let b = gtk::Button::with_label(t);
                b.add_css_class("chico");
                b.set_tooltip_text(Some(if despues { "Escuchar la versión igualada (el rango elegido o lo que se ve)" } else { "Escuchar la original (el rango elegido o lo que se ve)" }));
                let w = Rc::downgrade(self);
                b.connect_clicked(move |_| {
                    if let Some(s) = w.upgrade() {
                        s.escuchar(i, despues);
                    }
                });
                oir.append(&b);
            }
            cab.append(&oir);
            self.cabeceras.append(&cab);
            carriles.push(Carril { pista: i, color, antes: picos(&clips, self.total.0, self.total.1), despues: None, incluido, mute, solo });
        }
        let n = carriles.len() as i32;
        *self.carriles.borrow_mut() = carriles;
        self.area.set_content_height(REGLA + n * ALTO_CARRIL);
        self.area.queue_draw();
    }

    /// Las regiones de la pista `i` con el audio igualado puesto (para la onda y para escuchar).
    fn clips_despues(&self, i: usize) -> Vec<Clip> {
        let mut clips = self.e.pistas.borrow().get(i).map(|p| p.clips.clone()).unwrap_or_default();
        for (k, inicio, largo, audio, ..) in self.resultado.borrow().iter() {
            if *k != i {
                continue;
            }
            if let Some(c) = clips.iter_mut().find(|c| c.start == *inicio && c.len == *largo && c.buf().is_some()) {
                c.src = Source::Audio(engine::AudioBuf::new("igualada".into(), audio.clone()));
                c.offset = 0;
            }
        }
        clips
    }

    fn zoom(&self, f: f64, centro: f64) {
        let (a, b) = self.vista.get();
        let todo = (self.total.1 - self.total.0) as f64;
        let largo = ((b - a) as f64 * f).clamp((self.sr() as f64 * 0.25).min(todo), todo);
        let medio = a as f64 + (b - a) as f64 * centro;
        let na = (medio - largo * centro).clamp(self.total.0 as f64, self.total.1 as f64 - largo);
        self.vista.set((na as u64, (na + largo) as u64));
    }

    fn x_de(&self, t: u64, ancho: f64) -> f64 {
        let (a, b) = self.vista.get();
        (t as f64 - a as f64) / (b - a).max(1) as f64 * ancho
    }

    fn t_de(&self, x: f64) -> u64 {
        let (a, b) = self.vista.get();
        let ancho = self.area.width().max(1) as f64;
        (a as f64 + (x / ancho).clamp(0.0, 1.0) * (b - a) as f64) as u64
    }

    fn parar(&self) {
        if let Some(m) = &self.e.motor {
            m.motor.preview.store(None);
        }
        self.escucha.set(None);
        self.mezcla.set(false);
        self.play_b.set_icon_name("media-playback-start-symbolic");
        self.area.queue_draw();
    }

    /// Escucha el carril de la pista `i` (la original o la igualada) en el rango o lo que se ve.
    fn escuchar(self: &Rc<Self>, i: usize, despues: bool) {
        let Some(m) = &self.e.motor else { return };
        if despues && !self.resultado.borrow().iter().any(|r| r.0 == i) {
            self.estado.set_text("Esa pista todavía no tiene versión igualada: pulsa «Igualar».");
            return;
        }
        let (a, z) = self.rango.get().unwrap_or(self.vista.get());
        let z = z.min(a + self.sr() as u64 * 120);
        let clips = if despues { self.clips_despues(i) } else { self.e.pistas.borrow()[i].clips.clone() };
        let mut audio = audio_de(&clips, a, z - a);
        let g = self.guia_pista();
        if self.con_guia.is_active() && i != g {
            let guia = audio_de(&self.e.pistas.borrow()[g].clips, a, z - a);
            for (o, s) in audio.iter_mut().zip(guia) {
                o[0] = o[0] * 0.8 + s[0] * 0.5;
                o[1] = o[1] * 0.8 + s[1] * 0.5;
            }
        }
        m.motor.playing.store(false, Relaxed);
        m.motor.preview_loop.store(false, Relaxed);
        m.motor.preview_pos.store(0, Relaxed);
        m.motor.preview.store(Some(Arc::new(audio)));
        self.mezcla.set(false);
        self.play_b.set_icon_name("media-playback-start-symbolic");
        self.seguir(a);
    }

    /// Empieza a mover el cursor (lo que suena empezó en el frame `a`) hasta que se termina.
    fn seguir(self: &Rc<Self>, a: u64) {
        let ya = self.escucha.replace(Some(a)).is_some();
        if ya {
            return;
        }
        let w = Rc::downgrade(self);
        self.area.add_tick_callback(move |_, _| {
            let Some(s) = w.upgrade() else { return glib::ControlFlow::Break };
            let sigue = s.escucha.get().is_some() && s.e.motor.as_ref().is_some_and(|m| m.motor.preview_loop.load(Relaxed) || m.motor.preview.load().as_ref().is_some_and(|p| (m.motor.preview_pos.load(Relaxed) as usize) < p.len()));
            if let Some(t) = s.sonando_en() {
                s.poner_reloj(t);
            }
            s.area.queue_draw();
            if sigue {
                glib::ControlFlow::Continue
            } else {
                // Terminó: el reproductor vuelve al principio de lo que sonó.
                if s.mezcla.get() {
                    s.cabezal.set(None);
                    s.play_b.set_icon_name("media-playback-start-symbolic");
                    s.mezcla.set(false);
                }
                s.escucha.set(None);
                glib::ControlFlow::Break
            }
        });
    }

    fn poner_reloj(&self, t: u64) {
        let s = t as f64 / self.sr() as f64;
        self.reloj.set_text(&format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0));
    }

    /// Lo que abarca el reproductor: el rango (o el loop, si se iguala el loop) o todas las pistas.
    fn tramo_mezcla(&self) -> (u64, u64) {
        let (a, z) = self.rango.get().unwrap_or(self.total);
        (a, z.min(a + self.sr() as u64 * 600).max(a + 1))
    }

    /// Si el carril `c` suena en la mezcla (S manda sobre M).
    fn suena(carriles: &[Carril], c: &Carril) -> bool {
        if carriles.iter().any(|x| x.solo.is_active()) { c.solo.is_active() } else { !c.mute.is_active() }
    }

    /// La mezcla de las pistas que suenan, en la versión elegida, entre `a` y `z`.
    fn mezcla_de(&self, a: u64, z: u64) -> Vec<[f32; 2]> {
        let mut out = vec![[0f32; 2]; (z - a) as usize];
        let despues = self.mezcla_despues.get();
        let carriles = self.carriles.borrow();
        for c in carriles.iter().filter(|c| Self::suena(&carriles, c)) {
            let igualada = despues && c.incluido.is_active() && self.resultado.borrow().iter().any(|r| r.0 == c.pista);
            let clips = if igualada { self.clips_despues(c.pista) } else { self.e.pistas.borrow()[c.pista].clips.clone() };
            for (o, x) in out.iter_mut().zip(audio_de(&clips, a, z - a)) {
                o[0] += x[0];
                o[1] += x[1];
            }
        }
        // Que la suma de varias voces no sature.
        let pico = out.iter().fold(0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
        if pico > 1.0 {
            let g = 0.98 / pico;
            out.iter_mut().for_each(|s| *s = [s[0] * g, s[1] * g]);
        }
        out
    }

    /// Reproducir o pausar la mezcla.
    fn tocar(self: &Rc<Self>) {
        let Some(m) = &self.e.motor else { return };
        if self.mezcla.get() {
            // Pausa: se recuerda dónde quedó.
            let ahora = self.escucha.get().map(|d| d + m.motor.preview_pos.load(Relaxed));
            self.parar();
            self.cabezal.set(ahora);
            return;
        }
        let (a, z) = self.tramo_mezcla();
        let desde = self.cabezal.get().filter(|&t| t >= a && t < z).unwrap_or(a);
        self.sonar_mezcla(a, z, desde);
    }

    /// Arma la mezcla de `a` a `z` y la hace sonar desde `desde`.
    fn sonar_mezcla(self: &Rc<Self>, a: u64, z: u64, desde: u64) {
        let Some(m) = &self.e.motor else { return };
        let audio = self.mezcla_de(a, z);
        m.motor.playing.store(false, Relaxed);
        m.motor.preview_loop.store(self.repetir.is_active(), Relaxed);
        m.motor.preview.store(Some(Arc::new(audio)));
        m.motor.preview_pos.store(desde - a, Relaxed);
        self.mezcla.set(true);
        self.play_b.set_icon_name("media-playback-pause-symbolic");
        self.seguir(a);
    }

    /// Algo cambió (M, S, versión): si la mezcla suena, se rearma sin cortar donde va.
    fn rehacer_mezcla(self: &Rc<Self>) {
        let Some(m) = &self.e.motor else { return };
        if !self.mezcla.get() {
            return;
        }
        let Some(desde) = self.escucha.get() else { return };
        let (a, z) = self.tramo_mezcla();
        let ahora = (desde + m.motor.preview_pos.load(Relaxed)).clamp(a, z - 1);
        let audio = self.mezcla_de(a, z);
        m.motor.preview.store(Some(Arc::new(audio)));
        m.motor.preview_pos.store(ahora - a, Relaxed);
        self.escucha.set(Some(a));
    }

    /// Lleva el cabezal del reproductor a `t` (si suena, salta ahí).
    fn ir_a(self: &Rc<Self>, t: u64) {
        self.cabezal.set(Some(t));
        self.poner_reloj(t);
        if self.mezcla.get()
            && let (Some(m), Some(desde)) = (&self.e.motor, self.escucha.get())
        {
            let (a, z) = self.tramo_mezcla();
            if desde == a && t >= a && t < z {
                m.motor.preview_pos.store(t - a, Relaxed);
            } else {
                self.sonar_mezcla(a, z, t.clamp(a, z - 1));
            }
        }
        self.area.queue_draw();
    }

    fn igualar(self: &Rc<Self>) {
        let g = self.guia_pista();
        let sr = self.sr();
        let rango = if self.alcance_loop.is_active() {
            let Some(m) = &self.e.motor else { return };
            let (a, z) = (m.motor.loop_start.load(Relaxed), m.motor.loop_end.load(Relaxed));
            if z <= a {
                self.estado.set_text("No hay un loop marcado en el arreglo.");
                return;
            }
            Some((a, z))
        } else {
            self.rango.get()
        };
        let marcadas: Vec<usize> = self.carriles.borrow().iter().filter(|c| c.pista != g && c.incluido.is_active()).map(|c| c.pista).collect();
        let guia_clips = self.e.pistas.borrow()[g].clips.clone();
        let mut trabajos = vec![];
        for &i in &marcadas {
            let clips = self.e.pistas.borrow()[i].clips.clone();
            for c in clips {
                let Some(buf) = c.buf() else { continue };
                // Solo lo que cae en el tramo elegido (al menos 200 ms).
                let (ra, rb) = rango.map_or((c.start, c.start + c.len), |(a, z)| (a.max(c.start), z.min(c.start + c.len)));
                if rb <= ra || ((rb - ra) as f32) < 0.2 * sr as f32 {
                    continue;
                }
                let (a, z) = ((c.offset as usize).min(buf.frames.len()), ((c.offset + c.len) as usize).min(buf.frames.len()));
                trabajos.push((i, c.start, c.len, buf.frames[a..z].to_vec(), (ra - c.start) as usize, audio_de(&guia_clips, ra, rb - ra)));
            }
        }
        if trabajos.is_empty() {
            self.estado.set_text(if rango.is_some() { "Las pistas marcadas no tienen audio en ese rango." } else { "Marca las pistas a igualar (con regiones de audio)." });
            return;
        }
        let aj = igualar::Ajustes { tiempo: self.tiempo.value() as f32 / 100.0, tono: self.tono.value() as f32 / 100.0, volumen: self.volumen.value() as f32 / 100.0, margen_ms: self.margen.value() as f32 };
        self.parar();
        if let Some(m) = &self.e.motor {
            m.motor.playing.store(false, Relaxed);
        }
        self.igualar_b.set_sensitive(false);
        self.estado.set_text(&format!("Igualando {} región(es)…", trabajos.len()));
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || trabajar(trabajos, sr as f32, aj, tx));
        let w = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
            let Some(s) = w.upgrade() else { return glib::ControlFlow::Break };
            while let Ok(a) = rx.try_recv() {
                match a {
                    Aviso::Progreso(t) => s.estado.set_text(&t),
                    Aviso::Error(t) => {
                        s.estado.set_text(&t);
                        s.igualar_b.set_sensitive(true);
                        return glib::ControlFlow::Break;
                    }
                    Aviso::Listo { regiones, resumen } => {
                        s.igualar_b.set_sensitive(true);
                        *s.resultado.borrow_mut() = regiones;
                        let con: Vec<usize> = s.resultado.borrow().iter().map(|r| r.0).collect();
                        let (t0, t1) = s.total;
                        let pistas: Vec<usize> = s.carriles.borrow().iter().map(|c| c.pista).filter(|p| con.contains(p)).collect();
                        let nuevos: Vec<(usize, Vec<(f32, f32)>)> = pistas.into_iter().map(|p| (p, picos(&s.clips_despues(p), t0, t1))).collect();
                        for c in s.carriles.borrow_mut().iter_mut() {
                            c.despues = nuevos.iter().find(|(p, _)| *p == c.pista).map(|(_, v)| v.clone());
                        }
                        s.aplicar_b.set_sensitive(true);
                        s.descartar_b.set_sensitive(true);
                        s.estado.set_text(&format!("{resumen} · compara y pulsa «Aplicar a las pistas»"));
                        s.area.queue_draw();
                        return glib::ControlFlow::Break;
                    }
                }
            }
            glib::ControlFlow::Continue
        });
    }

    /// Reemplaza las regiones igualadas de una vez (un solo paso para deshacer).
    fn aplicar(&self) {
        let todas = std::mem::take(&mut *self.resultado.borrow_mut());
        // Solo las pistas con «Igualar» marcado ahora (pudo desmarcarse después de igualar), y nunca
        // un resultado mudo sobre una región que sonaba.
        let marcadas: Vec<usize> = self.carriles.borrow().iter().filter(|c| c.incluido.is_active()).map(|c| c.pista).collect();
        let mudo = |a: &[[f32; 2]]| a.iter().all(|s| s[0].abs() < 1e-5 && s[1].abs() < 1e-5);
        let regiones: Vec<Region> = todas.into_iter().filter(|r| marcadas.contains(&r.0) && !mudo(&r.3)).collect();
        if regiones.is_empty() {
            self.estado.set_text("No hay nada igualado en las pistas marcadas con «Igualar».");
            return;
        }
        let e = &self.e;
        e.paso(false);
        let n = regiones.len();
        for (i, inicio, largo, audio, _, _) in regiones {
            let j = e.pistas.borrow().get(i).and_then(|p| p.clips.iter().position(|c| c.start == inicio && c.len == largo && c.buf().is_some()));
            if let Some(j) = j {
                e.reemplazar_audio(i, j, audio, "igualada");
            }
        }
        e.cambios.set(true);
        e.reconstruir();
        let f = e.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        // Lo aplicado pasa a ser el «antes».
        let (t0, t1) = self.total;
        for c in self.carriles.borrow_mut().iter_mut() {
            if c.despues.take().is_some() {
                c.antes = picos(&e.pistas.borrow()[c.pista].clips, t0, t1);
            }
        }
        self.aplicar_b.set_sensitive(false);
        self.descartar_b.set_sensitive(false);
        self.deshacer_b.set_sensitive(true);
        let t = format!("{n} región(es) igualada(s) en las pistas («Deshacer lo aplicado» o Ctrl+Z lo deshace)");
        self.estado.set_text(&t);
        *e.aviso.borrow_mut() = Some(t);
        self.area.queue_draw();
    }

    /// Deshace lo último aplicado (el mismo paso que Ctrl+Z en el DAW) y vuelve a leer las ondas.
    fn deshacer(&self) {
        self.parar();
        // Por la ventana principal: esta no es de la aplicación y no ve sus acciones.
        let v = self.e.ventana.borrow().clone();
        if let Some(v) = v {
            let _ = v.activate_action("app.deshacer", None);
        }
        let (t0, t1) = self.total;
        for c in self.carriles.borrow_mut().iter_mut() {
            c.antes = picos(&self.e.pistas.borrow().get(c.pista).map(|p| p.clips.clone()).unwrap_or_default(), t0, t1);
            c.despues = None;
        }
        self.resultado.borrow_mut().clear();
        self.aplicar_b.set_sensitive(false);
        self.descartar_b.set_sensitive(false);
        self.deshacer_b.set_sensitive(false);
        self.estado.set_text("Se deshizo lo aplicado: las pistas volvieron a como estaban.");
        self.area.queue_draw();
    }

    /// Dónde va lo que suena (frames del tiempo), con el cursor fluido entre bloques de audio.
    fn sonando_en(&self) -> Option<u64> {
        let (desde, m) = (self.escucha.get()?, self.e.motor.as_ref()?);
        Some(desde + self.suave.pos(m.motor.preview_pos.load(Relaxed), self.sr() as f64, true) as u64)
    }

    fn conectar(s: &Rc<Self>) {
        let w = Rc::downgrade(s);
        s.area.set_draw_func(move |_, cr, ancho, alto| {
            if let Some(s) = w.upgrade() {
                s.dibujar(cr, ancho as f64, alto as f64);
            }
        });
        // Arrastrar: elegir el rango; un clic sin arrastrar lo quita.
        let gesto = gtk::GestureDrag::new();
        let w = Rc::downgrade(s);
        gesto.connect_drag_begin(move |_, x, _| {
            if let Some(s) = w.upgrade() {
                s.arrastre.set(Some(s.t_de(x)));
            }
        });
        let w = Rc::downgrade(s);
        gesto.connect_drag_update(move |g, dx, _| {
            let Some(s) = w.upgrade() else { return };
            let (Some(a), Some((x0, _))) = (s.arrastre.get(), g.start_point()) else { return };
            if dx.abs() > 3.0 {
                let b = s.t_de(x0 + dx);
                s.rango.set(Some((a.min(b), a.max(b))));
                s.area.queue_draw();
            }
        });
        let w = Rc::downgrade(s);
        gesto.connect_drag_end(move |_, dx, _| {
            let Some(s) = w.upgrade() else { return };
            if dx.abs() <= 3.0 {
                // Un clic: quita el rango y lleva ahí el cabezal del reproductor.
                let t = s.arrastre.get().unwrap_or(0);
                s.rango.set(None);
                s.ir_a(t);
            }
            s.arrastre.set(None);
            s.area.queue_draw();
        });
        s.area.add_controller(gesto);
        // Rueda: Ctrl, zoom donde está el mouse; Mayús o de costado, desplazar.
        let pos = Rc::new(Cell::new(0.5));
        let mov = gtk::EventControllerMotion::new();
        {
            let (pos, a) = (pos.clone(), s.area.clone());
            mov.connect_motion(move |_, x, _| pos.set(x / a.width().max(1) as f64));
        }
        s.area.add_controller(mov);
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
        let w = Rc::downgrade(s);
        rueda.connect_scroll(move |c, dx, dy| {
            let Some(s) = w.upgrade() else { return glib::Propagation::Proceed };
            let mods = c.current_event_state();
            if mods.contains(gdk::ModifierType::CONTROL_MASK) {
                s.zoom(if dy > 0.0 { 1.25 } else { 0.8 }, pos.get());
            } else if dx != 0.0 || mods.contains(gdk::ModifierType::SHIFT_MASK) {
                let (a, b) = s.vista.get();
                let paso = ((b - a) as f64 * 0.1 * if dx != 0.0 { dx } else { dy }) as i64;
                let na = (a as i64 + paso).clamp(s.total.0 as i64, (s.total.1 - (b - a)) as i64) as u64;
                s.vista.set((na, na + (b - a)));
            } else {
                return glib::Propagation::Proceed;
            }
            s.area.queue_draw();
            glib::Propagation::Stop
        });
        s.area.add_controller(rueda);
    }

    /// La onda (`p` en bloques) en el carril que va de `y0` a `y0 + h`: rellena o en contorno.
    fn onda(&self, cr: &cairo::Context, p: &[(f32, f32)], ancho: f64, y0: f64, h: f64, relleno: bool) {
        let (a, b) = self.vista.get();
        let medio = y0 + h / 2.0;
        let esc = h * 0.46;
        let cols = ancho.max(1.0) as u64;
        let puntos: Vec<(f64, f64)> = (0..cols)
            .map(|x| {
                let (ta, tb) = (a + (b - a) * x / cols, a + (b - a) * (x + 1) / cols);
                let ia = (((ta - self.total.0) / BLOQUE) as usize).min(p.len());
                let ib = ((((tb - self.total.0) / BLOQUE) as usize) + 1).clamp(ia, p.len());
                let (lo, hi) = p[ia..ib].iter().fold((0f32, 0f32), |(lo, hi), v| (lo.min(v.0), hi.max(v.1)));
                (lo.max(-1.0) as f64, hi.min(1.0) as f64)
            })
            .collect();
        if relleno {
            // Como máscara de píxeles (ver `crate::onda`), no un rectángulo por columna.
            crate::onda::columnas(cr, self.area.scale_factor().max(1) as f64, 0, puntos.len() as i64, y0, y0 + h, |x, _| {
                puntos.get(x as usize).map(|(lo, hi)| (medio - hi * esc, medio - hi * esc + ((hi - lo) * esc).max(0.6)))
            });
        } else {
            for borde in [0, 1] {
                for (x, (lo, hi)) in puntos.iter().enumerate() {
                    let y = medio - if borde == 0 { *hi } else { *lo } * esc;
                    if x == 0 { cr.move_to(0.0, y) } else { cr.line_to(x as f64, y) }
                }
                let _ = cr.stroke();
            }
        }
    }

    fn dibujar(&self, cr: &cairo::Context, ancho: f64, alto: f64) {
        cr.set_source_rgb(0.090, 0.090, 0.090);
        let _ = cr.paint();
        let sr = self.sr() as f64;
        let (a, b) = self.vista.get();
        cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(10.0);
        // Regla en segundos.
        cr.set_source_rgb(0.12, 0.125, 0.145);
        cr.rectangle(0.0, 0.0, ancho, REGLA as f64);
        let _ = cr.fill();
        let seg = (b - a) as f64 / sr;
        let paso = [0.1, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0].into_iter().find(|p| seg / p <= ancho / 80.0).unwrap_or(120.0);
        let mut t = (a as f64 / sr / paso).ceil() * paso;
        while t * sr < b as f64 {
            let x = self.x_de((t * sr) as u64, ancho);
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.05);
            cr.rectangle(x, REGLA as f64, 1.0, alto);
            let _ = cr.fill();
            cr.set_source_rgb(0.62, 0.66, 0.72);
            cr.rectangle(x, REGLA as f64 - 6.0, 1.0, 6.0);
            let _ = cr.fill();
            cr.move_to(x + 3.0, 14.0);
            let _ = cr.show_text(&format!("{}:{:04.1}", (t / 60.0) as u32, t % 60.0));
            t += paso;
        }
        // Carriles.
        let carriles = self.carriles.borrow();
        let ver = self.ver.get();
        let guia = carriles.first().map(|c| &c.antes);
        for (n, c) in carriles.iter().enumerate() {
            let y0 = REGLA as f64 + n as f64 * ALTO_CARRIL as f64;
            let h = ALTO_CARRIL as f64;
            let (r, g, bb) = rgb(c.color);
            if n == 0 {
                cr.set_source_rgba(r, g, bb, 0.06);
                cr.rectangle(0.0, y0, ancho, h);
                let _ = cr.fill();
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
            cr.rectangle(0.0, y0 + h - 1.0, ancho, 1.0);
            let _ = cr.fill();
            let apagado = n > 0 && !c.incluido.is_active();
            // La guía, tenue detrás de los demás, para comparar.
            if n > 0
                && let Some(gp) = guia
            {
                cr.set_source_rgba(0.8, 0.85, 0.95, 0.25);
                cr.set_line_width(1.0);
                self.onda(cr, gp, ancho, y0 + 4.0, h - 8.0, false);
            }
            let alfa = if apagado { 0.3 } else { 1.0 };
            match (&c.despues, ver) {
                (Some(d), 1) => {
                    cr.set_source_rgba(r, g, bb, 0.9 * alfa);
                    self.onda(cr, d, ancho, y0 + 4.0, h - 8.0, true);
                }
                (Some(d), 2) => {
                    cr.set_source_rgba(r, g, bb, 0.85 * alfa);
                    self.onda(cr, d, ancho, y0 + 4.0, h - 8.0, true);
                    cr.set_source_rgba(1.0, 1.0, 1.0, 0.8 * alfa);
                    cr.set_line_width(1.0);
                    self.onda(cr, &c.antes, ancho, y0 + 4.0, h - 8.0, false);
                }
                _ => {
                    cr.set_source_rgba(r, g, bb, 0.85 * alfa);
                    self.onda(cr, &c.antes, ancho, y0 + 4.0, h - 8.0, true);
                }
            }
            // Etiqueta del carril.
            let etiqueta = if n == 0 {
                "GUÍA"
            } else if c.despues.is_some() {
                ["ANTES", "DESPUÉS", "ANTES (contorno) · DESPUÉS"][ver as usize]
            } else if apagado {
                "NO SE IGUALA"
            } else {
                ""
            };
            if !etiqueta.is_empty() {
                cr.set_font_size(9.0);
                let ext = cr.text_extents(etiqueta).map(|e| e.width()).unwrap_or(30.0);
                cr.set_source_rgba(0.0, 0.0, 0.0, 0.5);
                cr.rectangle(6.0, y0 + 5.0, ext + 10.0, 15.0);
                let _ = cr.fill();
                cr.set_source_rgb(0.93, 0.93, 0.93);
                cr.move_to(11.0, y0 + 16.0);
                let _ = cr.show_text(etiqueta);
                cr.set_font_size(10.0);
            }
        }
        // Rango elegido.
        if let Some((ra, rb)) = self.rango.get() {
            let (x0, x1) = (self.x_de(ra, ancho), self.x_de(rb, ancho));
            cr.set_source_rgba(0.35, 0.55, 1.0, 0.15);
            cr.rectangle(x0, 0.0, x1 - x0, alto);
            let _ = cr.fill();
            cr.set_source_rgba(0.62, 0.73, 0.92, 0.95);
            cr.rectangle(x0, 0.0, 1.5, alto);
            cr.rectangle(x1 - 1.5, 0.0, 1.5, alto);
            cr.rectangle(x0, 0.0, x1 - x0, 3.0);
            let _ = cr.fill();
            cr.set_source_rgb(0.62, 0.73, 0.92);
            cr.move_to(x0 + 6.0, alto - 8.0);
            let _ = cr.show_text(&format!("rango {:.2} s", (rb - ra) as f64 / sr));
        }
        // Cabezal del reproductor en pausa (o donde se hizo clic).
        if self.escucha.get().is_none()
            && let Some(t) = self.cabezal.get()
        {
            let x = self.x_de(t, ancho);
            cr.set_source_rgba(0.97, 0.97, 0.97, 0.55);
            cr.rectangle(x, 0.0, 1.5, alto);
            let _ = cr.fill();
        }
        // Cursor de lo que se escucha.
        if let Some(t) = self.sonando_en() {
            let x = self.x_de(t, ancho);
            cr.set_source_rgb(0.97, 0.97, 0.97);
            cr.rectangle(x, 0.0, 1.5, alto);
            let _ = cr.fill();
        }
    }
}

/// Iguala cada región (en otro hilo) y manda el resultado.
fn trabajar(trabajos: Vec<(usize, u64, u64, Vec<[f32; 2]>, usize, Vec<[f32; 2]>)>, sr: f32, aj: igualar::Ajustes, enviar: mpsc::Sender<Aviso>) {
    let total = trabajos.len();
    let mut regiones: Vec<Region> = Vec::new();
    let (mut antes, mut despues, mut c_antes, mut c_despues) = (0f32, 0f32, 0f32, 0f32);
    for (n, (i, inicio, largo, completo, desde, guia)) in trabajos.into_iter().enumerate() {
        let _ = enviar.send(Aviso::Progreso(format!("Igualando región {} de {total}…", n + 1)));
        if guia.iter().all(|s| s[0] == 0.0 && s[1] == 0.0) {
            continue;
        }
        let hasta = (desde + guia.len()).min(completo.len());
        let r = igualar::igualar(&guia[..hasta - desde], &completo[desde..hasta], sr, &aj);
        (antes, despues) = (antes + r.desfase_antes_ms, despues + r.desfase_despues_ms);
        (c_antes, c_despues) = (c_antes + r.tono_antes, c_despues + r.tono_despues);
        let audio = empalmar(&completo, desde, &r.audio, sr);
        regiones.push((i, inicio, largo, audio, r.tono_guia, r.tono_doble));
    }
    if regiones.is_empty() {
        let _ = enviar.send(Aviso::Error("La guía no canta donde están las regiones marcadas".into()));
        return;
    }
    let m = regiones.len() as f32;
    let resumen = format!("{} región(es) igualada(s) · tiempo {:.0} → {:.0} ms · afinación {:.0} → {:.0} centésimas", regiones.len(), antes / m, despues / m, c_antes / m, c_despues / m);
    let _ = enviar.send(Aviso::Listo { regiones, resumen });
}
