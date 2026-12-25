//! Vista de efectos (pestaña «Efectos» del panel de abajo): la cadena de la pista elegida (o del
//! Master) como dispositivos uno al lado del otro, en orden de señal. Cada dispositivo es una
//! tarjeta con la cabecera del color de su categoría (encender, nombre, presets, mover, ventana del
//! plugin, quitar) y su cuerpo: el editor propio si lo tiene (curva del EQ, aguja del compresor) y
//! perillas giratorias dibujadas a mano para sus parámetros. Al final, «+» agrega un efecto.
use crate::App;
use crate::efectos_ui::Cadena;
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Label, Orientation, cairo, gdk, glib};
use std::{
    cell::{Cell, RefCell},
    f64::consts::PI,
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
};

/// Color de cada categoría (cabecera de la tarjeta y arco de las perillas).
fn color_categoria(f: &engine::Fx) -> (f64, f64, f64) {
    if !nucleo::plugins::formato(f).is_empty() {
        return (0.56, 0.58, 0.63);
    }
    match nucleo::efectos::categoria(f.kind) {
        // Tonos sobrios (de estudio), que no cansan la vista.
        "EQ" => (0.42, 0.6, 0.8),
        "Dinámica" => (0.8, 0.6, 0.38),
        "Espacio" => (0.56, 0.52, 0.8),
        "Color" => (0.78, 0.46, 0.42),
        "Modulación" => (0.4, 0.7, 0.66),
        "Voz" => (0.76, 0.52, 0.66),
        _ => (0.58, 0.63, 0.7),
    }
}

/// Lo que se muestra: la cadena y la identidad de sus efectos (para rehacer solo si cambió).
type Firma = (Option<Cadena>, Vec<usize>);

pub struct Rack {
    pub raiz: Caja,
    fila: Caja,
    titulo: Label,
    /// Cadena fija (Master) o `None`: la de la pista elegida.
    objetivo: Cell<Option<Cadena>>,
    firma: RefCell<Firma>,
    perillas: RefCell<Vec<gtk::DrawingArea>>,
    /// Los valores de los parámetros la última vez que se dibujaron (para no redibujar en vano).
    valores: RefCell<Vec<f32>>,
    e: Rc<App>,
}

impl Rack {
    pub fn nuevo(e: &Rc<App>) -> Rc<Self> {
        let raiz = Caja::new(Orientation::Vertical, 6);
        let cab = Caja::new(Orientation::Horizontal, 8);
        cab.set_margin_start(10);
        cab.set_margin_end(10);
        let titulo = Label::new(None);
        titulo.add_css_class("rack-titulo");
        titulo.set_xalign(0.0);
        titulo.set_hexpand(true);
        cab.append(&titulo);
        raiz.append(&cab);
        // Todas las tarjetas con el alto del panel (cada una se desplaza por dentro si no entra);
        // el ancho se reparte y, si son muchas, la fila se desplaza de lado.
        let fila = Caja::new(Orientation::Horizontal, 10);
        fila.set_margin_start(10);
        fila.set_margin_end(10);
        fila.set_margin_bottom(8);
        fila.set_vexpand(true);
        let desplazar = gtk::ScrolledWindow::new();
        desplazar.set_vexpand(true);
        desplazar.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
        desplazar.set_child(Some(&fila));
        raiz.append(&desplazar);
        let r = Rc::new(Self { raiz, fila, titulo, objetivo: Cell::new(None), firma: RefCell::new((None, vec![usize::MAX])), perillas: RefCell::new(vec![]), valores: RefCell::new(vec![]), e: e.clone() });
        // Copiar y pegar la cadena entera.
        for (texto, ayuda, copiar) in [("Copiar cadena", "Copia todos los efectos (con sus ajustes)", true), ("Pegar", "Agrega al final la cadena copiada", false)] {
            let b = gtk::Button::with_label(texto);
            b.add_css_class("chico");
            b.set_tooltip_text(Some(ayuda));
            let w = Rc::downgrade(&r);
            b.connect_clicked(move |_| {
                let Some(r) = w.upgrade() else { return };
                let Some(c) = r.cadena() else { return };
                let fx = r.efectos(c);
                if copiar {
                    *r.e.cadena_copiada.borrow_mut() = fx.iter().map(|f| nucleo::cancion::CopiaFx::de(f)).collect();
                    *r.e.aviso.borrow_mut() = Some(format!("{} efectos copiados", fx.len()));
                } else {
                    let sr = r.e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
                    let nuevos: Vec<Arc<engine::Fx>> = r.e.cadena_copiada.borrow().iter().filter_map(|x| x.crear(sr)).collect();
                    if nuevos.is_empty() {
                        return;
                    }
                    r.e.paso(false);
                    crate::efectos_ui::cambiar(&r.e, c, |v| v.extend(nuevos));
                    r.cambio();
                }
            });
            cab.append(&b);
        }
        r
    }

    /// Muestra la cadena del Master (o, con `None`, la de la pista elegida).
    pub fn mostrar(&self, c: Option<Cadena>) {
        self.objetivo.set(c);
        self.tick();
    }

    fn cadena(&self) -> Option<Cadena> {
        self.objetivo.get().or_else(|| self.e.elegida.get().filter(|&k| k < self.e.pistas.borrow().len()).map(Cadena::Pista))
    }

    fn efectos(&self, c: Cadena) -> Vec<Arc<engine::Fx>> {
        match c {
            Cadena::Pista(k) => self.e.pistas.borrow().get(k).map(|p| p.fx.clone()).unwrap_or_default(),
            Cadena::Master => self.e.motor.as_ref().map(|m| (**m.motor.master_fx.load()).clone()).unwrap_or_default(),
        }
    }

    fn cambio(&self) {
        self.e.cambios.set(true);
        let f = self.e.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        self.firma.borrow_mut().1 = vec![usize::MAX];
        self.tick();
    }

    /// Rehace las tarjetas si cambió la cadena; si no, redibuja las perillas (automatización,
    /// presets).
    pub fn tick(&self) {
        let c = self.cadena();
        let fx = c.map(|c| self.efectos(c)).unwrap_or_default();
        let firma: Firma = (c, std::iter::once(self.instrumento_id(c)).chain(fx.iter().map(|f| Arc::as_ptr(f) as usize)).collect());
        if *self.firma.borrow() == firma {
            // Solo si cambió algún valor (automatización, perilla MIDI, preset): si no, nada.
            let ahora: Vec<f32> = fx.iter().flat_map(|f| f.params.iter().map(|p| p.get())).collect();
            if *self.valores.borrow() != ahora {
                *self.valores.borrow_mut() = ahora;
                for p in self.perillas.borrow().iter() {
                    p.queue_draw();
                }
            }
            return;
        }
        *self.firma.borrow_mut() = firma;
        self.rehacer(c, &fx);
    }

    fn rehacer(&self, c: Option<Cadena>, fx: &[Arc<engine::Fx>]) {
        while let Some(h) = self.fila.first_child() {
            self.fila.remove(&h);
        }
        self.perillas.borrow_mut().clear();
        let Some(c) = c else {
            self.titulo.set_text("EFECTOS · elige una pista");
            return;
        };
        let nombre = match c {
            Cadena::Pista(k) => self.e.pistas.borrow().get(k).map(|p| p.nombre.clone()).unwrap_or_default(),
            Cadena::Master => "MASTER".into(),
        };
        self.titulo.set_text(&format!("DISPOSITIVOS · {nombre} · {} efecto{} en cadena", fx.len(), if fx.len() == 1 { "" } else { "s" }));
        // En las pistas de instrumento, el instrumento va primero (la señal nace ahí).
        if let Cadena::Pista(k) = c
            && self.e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento)
        {
            self.fila.append(&self.tarjeta_instrumento(k));
        }
        for (i, f) in fx.iter().enumerate() {
            let t = self.tarjeta(c, f, i, fx.len());
            self.fila.append(&t);
        }
        self.fila.append(&self.tarjeta_agregar(c));
    }

    fn tarjeta(&self, c: Cadena, f: &Arc<engine::Fx>, i: usize, n: usize) -> Caja {
        let (r, g, b) = color_categoria(f);
        // La tarjeta: a la izquierda una franja del color de la categoría con el nombre en vertical
        // y los botones (encender, presets, mover, ventana, quitar); a la derecha, el cuerpo.
        let tarjeta = Caja::new(Orientation::Horizontal, 0);
        tarjeta.add_css_class("fx-tarjeta");
        // Ancho fijo (no se estira a todo el panel); el alto es el del panel.
        let ancho = if f.kind == engine::FxKind::EqPro { 380 } else { 250 };
        tarjeta.set_size_request(ancho + FRANJA, -1);
        tarjeta.set_hexpand(false);
        tarjeta.set_vexpand(true);
        if f.bypass.load(Relaxed) {
            tarjeta.set_opacity(0.55);
        }
        // Franja del color de la categoría.
        let cab = Caja::new(Orientation::Vertical, 2);
        cab.add_css_class("fx-cabecera");
        cab.add_css_class("vertical");
        cab.set_size_request(FRANJA, -1);
        let prov = gtk::CssProvider::new();
        prov.load_from_string(&format!(
            "box {{ background: linear-gradient(180deg, rgba({:.0},{:.0},{:.0},0.55), rgba({:.0},{:.0},{:.0},0.35)); border-bottom: 2px solid rgba({:.0},{:.0},{:.0},0.9); }}",
            r * 200.0, g * 200.0, b * 200.0, r * 150.0, g * 150.0, b * 150.0, r * 255.0, g * 255.0, b * 255.0
        ));
        #[allow(deprecated)]
        cab.style_context().add_provider(&prov, gtk::STYLE_PROVIDER_PRIORITY_USER);
        let on = gtk::ToggleButton::new();
        on.set_icon_name("system-shutdown-symbolic");
        on.add_css_class("fx-encendido");
        on.set_active(!f.bypass.load(Relaxed));
        on.set_tooltip_text(Some("Encender / apagar el efecto"));
        {
            let (f, e, t) = (f.clone(), self.e.clone(), tarjeta.clone());
            on.connect_toggled(move |b| {
                f.bypass.store(!b.is_active(), Relaxed);
                t.set_opacity(if b.is_active() { 1.0 } else { 0.55 });
                e.cambios.set(true);
            });
        }
        cab.append(&on);
        let formato = nucleo::plugins::formato(f);
        let nombre = nombre_vertical(f.nombre());
        nombre.set_tooltip_text(Some(&if formato.is_empty() { f.nombre().to_string() } else { format!("{} · {formato}", f.nombre()) }));
        cab.append(&nombre);
        let boton = |icono: &str, ayuda: &str| {
            let b = gtk::Button::from_icon_name(icono);
            b.add_css_class("fx-boton");
            b.set_tooltip_text(Some(ayuda));
            cab.append(&b);
            b
        };
        let e = self.e.clone();
        // Tras mover o quitar: el reloj ve que la cadena cambió y rehace las tarjetas.
        let rehacer = |e: &Rc<App>| {
            e.cambios.set(true);
            let f = e.al_cambiar.borrow().clone();
            if let Some(f) = f {
                f();
            }
        };
        // Presets: un botón de la cabecera con la lista.
        let nombres = nucleo::presets::nombres(f);
        if !nombres.is_empty() {
            let mb = gtk::MenuButton::new();
            mb.set_icon_name("view-list-symbolic");
            mb.add_css_class("fx-boton");
            mb.set_tooltip_text(Some("Presets"));
            let pop = gtk::Popover::new();
            let caja = Caja::new(Orientation::Vertical, 1);
            for (i, n) in nombres.iter().enumerate() {
                let b = gtk::Button::with_label(n);
                b.add_css_class("fila-cancion");
                if let Some(l) = b.child().and_downcast::<Label>() {
                    l.set_xalign(0.0);
                }
                let (f, e, pop) = (f.clone(), e.clone(), pop.clone());
                b.connect_clicked(move |_| {
                    nucleo::presets::aplicar(&f, i);
                    e.cambios.set(true);
                    pop.popdown();
                });
                caja.append(&b);
            }
            pop.set_child(Some(&caja));
            mb.set_popover(Some(&pop));
            cab.append(&mb);
        }
        for (icono, ayuda, delta) in [("go-previous-symbolic", "Antes en la cadena", -1i32), ("go-next-symbolic", "Después en la cadena", 1)] {
            let b = boton(icono, ayuda);
            let destino = i as i32 + delta;
            b.set_sensitive(destino >= 0 && (destino as usize) < n);
            let e = e.clone();
            b.connect_clicked(move |_| {
                e.paso(false);
                crate::efectos_ui::cambiar(&e, c, |v| {
                    if (destino as usize) < v.len() {
                        v.swap(i, destino as usize);
                    }
                });
                rehacer(&e);
            });
        }
        if nucleo::plugins::tiene_ventana(f) {
            let b = boton("window-new-symbolic", "Abrir la ventana del plugin");
            let (f, e) = (f.clone(), e.clone());
            b.connect_clicked(move |_| {
                if let Err(t) = e.ventanas.borrow_mut().abrir(&f) {
                    *e.aviso.borrow_mut() = Some(t);
                }
            });
        }
        let quitar = boton("window-close-symbolic", "Quitar el efecto");
        {
            let e = e.clone();
            quitar.connect_clicked(move |_| {
                e.paso(false);
                crate::efectos_ui::cambiar(&e, c, |v| {
                    if i < v.len() {
                        v.remove(i);
                    }
                });
                rehacer(&e);
            });
        }
        tarjeta.append(&cab);
        let cuerpo = Caja::new(Orientation::Vertical, 6);
        cuerpo.add_css_class("fx-cuerpo");
        // Gráfica funcional del efecto (ecos, caída, respuesta en frecuencia, LFO…).
        if let Some(gr) = grafica(f, (r, g, b)) {
            self.perillas.borrow_mut().push(gr.clone());
            cuerpo.append(&gr);
        }
        // Editor propio (curva del EQ, aguja del compresor y del Opto).
        let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
        let ec = e.clone();
        if let Some(ed) = crate::editores::editor(f, sr, Rc::new(move || ec.cambios.set(true))) {
            // Más bajo que en el panel flotante: así entra la tarjeta en el panel de abajo.
            ed.set_content_height(if f.kind == engine::FxKind::EqPro { 150 } else { 110 });
            // Del ancho de la tarjeta (el editor se adapta).
            ed.set_content_width(ancho - 24);
            cuerpo.append(&ed);
        }
        // Parámetros: perillas (interruptores y listas para los que son de ese tipo).
        if f.kind != engine::FxKind::EqPro {
            let rejilla = gtk::FlowBox::new();
            rejilla.set_selection_mode(gtk::SelectionMode::None);
            rejilla.set_max_children_per_line(if ancho > 300 { 5 } else { 3 });
            rejilla.set_min_children_per_line(3);
            rejilla.set_row_spacing(4);
            rejilla.set_column_spacing(2);
            rejilla.set_homogeneous(true);
            for (j, &(pn, min, max, defecto)) in f.defs().iter().enumerate() {
                if f.params.get(j).is_none() {
                    continue;
                }
                let meta = engine::lv2::param(pn);
                let w: gtk::Widget = match meta {
                    Some(m) if m.conmutador || (max - min == 1.0 && m.entero && m.opciones.is_empty()) => interruptor(f, j, pn, e.clone()).upcast(),
                    Some(m) if !m.opciones.is_empty() => lista_opciones(f, j, pn, &m.opciones, e.clone()).upcast(),
                    _ => {
                        let pista = match c {
                            Cadena::Pista(k) => k as i32,
                            Cadena::Master => -1,
                        };
                        let destino = format!("fx:{pista}:{i}:{j}");
                        let p = perilla(f, j, pn, min, max, defecto, meta.is_some_and(|m| m.entero), (r, g, b), e.clone(), destino);
                        self.perillas.borrow_mut().push(p.clone());
                        p.upcast()
                    }
                };
                rejilla.insert(&w, -1);
            }
            cuerpo.append(&rejilla);
        }
        let desplazar = gtk::ScrolledWindow::new();
        desplazar.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        desplazar.set_vexpand(true);
        desplazar.set_min_content_height(80);
        desplazar.set_hexpand(true);
        desplazar.set_child(Some(&cuerpo));
        tarjeta.append(&desplazar);
        tarjeta
    }

    /// Identidad del instrumento de la pista (para rehacer las tarjetas si se cambia).
    fn instrumento_id(&self, c: Option<Cadena>) -> usize {
        let Some(Cadena::Pista(k)) = c else { return 0 };
        let pistas = self.e.pistas.borrow();
        let Some(p) = pistas.get(k) else { return 0 };
        p.plugin.as_ref().map(|f| Arc::as_ptr(f) as usize).or(p.sampler.as_ref().map(|s| Arc::as_ptr(s) as usize)).or(p.synth.as_ref().map(|s| Arc::as_ptr(s) as usize)).unwrap_or(1)
    }

    /// Tarjeta del instrumento de la pista `k`: qué suena (plugin, librería o el sintetizador), su
    /// ventana si la tiene y el acceso para cambiarlo.
    fn tarjeta_instrumento(&self, k: usize) -> Caja {
        let (nombre, formato, plugin) = {
            let pistas = self.e.pistas.borrow();
            let p = &pistas[k];
            match (&p.plugin, &p.sampler) {
                (Some(f), _) => (f.nombre().to_string(), nucleo::plugins::formato(f).to_string(), Some(f.clone())),
                (None, Some(_)) => (p.libreria.clone().map_or("Instrumento sampleado".into(), |l| l.trim_start_matches("sfz:").rsplit('/').next().unwrap_or(&l).to_string()), "SFZ".into(), None),
                _ => ("Sintetizador QUANTUM".into(), "interno".into(), None),
            }
        };
        let tarjeta = Caja::new(Orientation::Horizontal, 0);
        tarjeta.add_css_class("fx-tarjeta");
        tarjeta.add_css_class("instrumento-tarjeta");
        tarjeta.set_size_request(210 + FRANJA, -1);
        tarjeta.set_hexpand(false);
        tarjeta.set_vexpand(true);
        let cab = Caja::new(Orientation::Vertical, 4);
        cab.add_css_class("fx-cabecera");
        cab.add_css_class("vertical");
        cab.add_css_class("instrumento-cabecera");
        cab.set_size_request(FRANJA, -1);
        let icono = gtk::Image::from_icon_name("audio-card-symbolic");
        icono.set_margin_top(4);
        cab.append(&icono);
        let l = nombre_vertical(&nombre);
        l.set_tooltip_text(Some(&format!("{nombre} · {formato}")));
        cab.append(&l);
        tarjeta.append(&cab);
        let cuerpo = Caja::new(Orientation::Vertical, 8);
        cuerpo.set_hexpand(true);
        cuerpo.set_margin_start(12);
        cuerpo.set_margin_end(12);
        cuerpo.set_margin_top(12);
        cuerpo.set_vexpand(true);
        let tipo = Label::new(Some("INSTRUMENTO"));
        tipo.add_css_class("rack-titulo");
        tipo.set_xalign(0.0);
        cuerpo.append(&tipo);
        let ayuda = Label::new(Some("Lo que suena en esta pista. Los efectos de la derecha procesan su sonido, en orden."));
        ayuda.add_css_class("info");
        ayuda.set_wrap(true);
        ayuda.set_max_width_chars(30);
        ayuda.set_xalign(0.0);
        cuerpo.append(&ayuda);
        if let Some(f) = plugin.filter(|f| nucleo::plugins::tiene_ventana(f)) {
            let b = gtk::Button::with_label("Abrir su ventana");
            b.add_css_class("primario");
            let e = self.e.clone();
            b.connect_clicked(move |_| {
                if let Err(t) = e.ventanas.borrow_mut().abrir(&f) {
                    *e.aviso.borrow_mut() = Some(t);
                }
            });
            cuerpo.append(&b);
        }
        let cambiar = gtk::Button::with_label("Cambiar instrumento…");
        cambiar.set_tooltip_text(Some("Abre el inspector, donde se elige el sintetizador, una librería SFZ o un plugin de instrumento"));
        cambiar.connect_clicked(move |_| {
            // El inspector se muestra (si estaba oculto) con la pista elegida.
            if let Some(app) = gtk::gio::Application::default()
                && let Some(a) = app.lookup_action("inspector").and_downcast::<gtk::gio::SimpleAction>()
                && a.state().and_then(|s| s.get::<bool>()) != Some(true)
            {
                a.activate(None);
            }
        });
        cuerpo.append(&cambiar);
        tarjeta.append(&cuerpo);
        tarjeta
    }

    /// Tarjeta «+»: agregar un efecto (con buscador).
    fn tarjeta_agregar(&self, c: Cadena) -> gtk::Widget {
        let b = gtk::MenuButton::new();
        b.add_css_class("fx-agregar");
        b.set_label("+  Agregar efecto");
        b.set_vexpand(true);
        b.set_size_request(150, -1);
        b.set_popover(Some(&selector_efectos(&self.e, c, None)));
        b.upcast()
    }
}

/// Buscador de efectos y plugins: al elegir uno, se agrega a la cadena `c` (en el lugar `pos`, o al
/// final). Las herramientas de QUANTUM se abren en su ventana o panel.
pub fn selector_efectos(e: &Rc<App>, c: Cadena, pos: Option<usize>) -> gtk::Popover {
    let pop = gtk::Popover::new();
    let caja = Caja::new(Orientation::Vertical, 4);
    let buscar = gtk::SearchEntry::new();
    buscar.set_placeholder_text(Some("Buscar efecto o plugin…"));
    caja.append(&buscar);
    let lista = gtk::ListBox::new();
    lista.add_css_class("biblioteca-lista");
    let todos = nucleo::efectos::Efecto::todos();
    let mut categoria = String::new();
    // Herramientas de QUANTUM (se abren en su ventana o panel).
    let cabeza = |t: &str| {
        let l = Label::new(Some(t));
        l.add_css_class("leyenda");
        l.set_xalign(0.0);
        let fila = gtk::ListBoxRow::new();
        fila.set_child(Some(&l));
        fila.set_selectable(false);
        fila.set_activatable(false);
        fila.set_widget_name(&t.to_lowercase());
        fila
    };
    lista.append(&cabeza("QUANTUM · HERRAMIENTAS"));
    for (id, nombre, ayuda, _) in nucleo::efectos::HERRAMIENTAS {
        let l = Label::new(Some(nombre));
        l.set_xalign(0.0);
        let fila = gtk::ListBoxRow::new();
        fila.set_child(Some(&l));
        fila.set_tooltip_text(Some(ayuda));
        fila.set_widget_name(&format!("h:{id}|{}", nombre.to_lowercase()));
        lista.append(&fila);
    }
    let mut con_plugins = false;
    for (i, ef) in todos.iter().enumerate() {
        if matches!(ef, nucleo::efectos::Efecto::Herramienta(_)) || ef.es_instrumento() {
            continue;
        }
        let interno = matches!(ef, nucleo::efectos::Efecto::Interno(_));
        if !interno {
            if !con_plugins {
                lista.append(&cabeza("PLUGINS (VST3 · VST2 · LV2)"));
                con_plugins = true;
            }
            categoria = String::from("plugins");
        }
        let cat = if interno { format!("QUANTUM · {}", ef.detalle()) } else { categoria.clone() };
        if cat != categoria {
            let l = Label::new(Some(&cat.to_uppercase()));
            l.add_css_class("leyenda");
            l.set_xalign(0.0);
            let fila = gtk::ListBoxRow::new();
            fila.set_child(Some(&l));
            fila.set_selectable(false);
            fila.set_activatable(false);
            fila.set_widget_name(&cat.to_lowercase());
            lista.append(&fila);
            categoria = cat;
        }
        let l = Label::new(Some(&ef.nombre()));
        l.set_xalign(0.0);
        let fila = gtk::ListBoxRow::new();
        fila.set_child(Some(&l));
        fila.set_tooltip_text(Some(&ef.descripcion()));
        fila.set_widget_name(&format!("{i}|{}", ef.detalle_corto().to_lowercase()));
        lista.append(&fila);
    }
    let s = buscar.clone();
    lista.set_filter_func(move |f| {
        let t = s.text().to_lowercase();
        t.is_empty() || f.widget_name().contains(t.as_str())
    });
    let l2 = lista.clone();
    buscar.connect_search_changed(move |_| l2.invalidate_filter());
    let desplazar = gtk::ScrolledWindow::new();
    desplazar.set_min_content_height(360);
    desplazar.set_min_content_width(280);
    desplazar.set_child(Some(&lista));
    caja.append(&desplazar);
    pop.set_child(Some(&caja));
    let (e, pop2) = (e.clone(), pop.clone());
    lista.connect_row_activated(move |_, f| {
        if let Some(id) = f.widget_name().split('|').next().and_then(|n| n.strip_prefix("h:")) {
            pop2.popdown();
            crate::biblioteca::abrir_herramienta(&e, id, None);
            return;
        }
        let Some(i) = f.widget_name().split('|').next().and_then(|n| n.parse::<usize>().ok()) else { return };
        let Some(ef) = nucleo::efectos::Efecto::todos().into_iter().nth(i) else { return };
        let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
        let titulo = ef.nombre();
        crate::biblioteca::crear_plugin(&e, ef, sr, move |e, r| match r {
            Ok(nuevo) => {
                e.paso(false);
                crate::efectos_ui::cambiar(e, c, |v| match pos {
                    Some(p) if p < v.len() => v.insert(p, Arc::new(nuevo)),
                    _ => v.push(Arc::new(nuevo)),
                });
                e.cambios.set(true);
                let f = e.al_cambiar.borrow().clone();
                if let Some(f) = f {
                    f();
                }
            }
            Err(t) => *e.aviso.borrow_mut() = Some(format!("No se pudo abrir «{titulo}»: {t}")),
        });
        pop2.popdown();
    });
    pop
}

/// El buscador de efectos abierto junto a (x, y) de `sobre` (el «+» de un insert en el mixer): se
/// agrega ahí mismo, sin pasar por la vista de efectos.
pub fn agregar_efecto_en(e: &Rc<App>, sobre: &impl IsA<gtk::Widget>, x: f64, y: f64, c: Cadena, pos: Option<usize>) {
    let pop = selector_efectos(e, c, pos);
    pop.set_parent(sobre);
    pop.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.connect_closed(|p| {
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
}

/// Los inserts de una cadena en un recuadro junto a (x, y) de `sobre`, como en el arreglo de una
/// consola: los 10 lugares numerados; cada efecto con su encendido, su nombre (clic: editarlo ahí
/// mismo) y quitar; en el primer lugar libre, «+ Agregar efecto» con el buscador. Todo se hace sin
/// pasar por la vista de efectos (abajo hay un acceso por si se quiere la vista grande).
pub fn inserts_en(e: &Rc<App>, sobre: &gtk::DrawingArea, x: f64, y: f64, c: Cadena, titulo: &str) {
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.add_css_class("inserts-pista");
    let caja = Caja::new(Orientation::Vertical, 4);
    caja.set_size_request(260, -1);
    pop.set_child(Some(&caja));
    let llenar: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let f: Rc<dyn Fn()> = {
        let (e, caja, sobre, pop, llenar_w, titulo) = (e.clone(), caja.clone(), sobre.clone(), pop.clone(), Rc::downgrade(&llenar), titulo.to_string());
        Rc::new(move || {
            while let Some(h) = caja.first_child() {
                caja.remove(&h);
            }
            let t = Label::new(Some(&format!("INSERTS · {titulo}")));
            t.add_css_class("menu-titulo");
            t.set_xalign(0.0);
            caja.append(&t);
            let fx = cadena_de(&e, c);
            // Pista de instrumento: primero sus efectos MIDI (van antes del instrumento).
            if let Cadena::Pista(k) = c
                && e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Instrumento)
            {
                let tm = Label::new(Some("EFECTOS MIDI"));
                tm.add_css_class("menu-titulo");
                tm.set_xalign(0.0);
                caja.append(&tm);
                let r: Rc<dyn Fn()> = {
                    let l = llenar_w.clone();
                    Rc::new(move || {
                        if let Some(f) = l.upgrade().and_then(|l| l.borrow().clone()) {
                            f();
                        }
                    })
                };
                caja.append(&crate::midi_fx_ui::seccion(&e, k, r));
                let ta = Label::new(Some("EFECTOS DE AUDIO"));
                ta.add_css_class("menu-titulo");
                ta.set_xalign(0.0);
                caja.append(&ta);
            }
            let refrescar = {
                let l = llenar_w.clone();
                move || {
                    if let Some(f) = l.upgrade().and_then(|l| l.borrow().clone()) {
                        glib::idle_add_local_once(move || f());
                    }
                }
            };
            for i in 0..(fx.len() + 1).min(fx.len().max(10)) {
                let fila = Caja::new(Orientation::Horizontal, 4);
                fila.add_css_class("insert-fila");
                let n = Label::new(Some(&format!("{}", i + 1)));
                n.add_css_class("insp-num");
                n.set_width_chars(2);
                fila.append(&n);
                match fx.get(i) {
                    Some(f) => {
                        let on = gtk::ToggleButton::new();
                        on.set_icon_name("system-shutdown-symbolic");
                        on.set_active(!f.bypass.load(Relaxed));
                        on.set_tooltip_text(Some("Encender / apagar"));
                        let (f2, e2) = (f.clone(), e.clone());
                        on.connect_toggled(move |b| {
                            f2.bypass.store(!b.is_active(), Relaxed);
                            e2.cambios.set(true);
                        });
                        fila.append(&on);
                        let b = gtk::Button::with_label(f.nombre());
                        b.set_hexpand(true);
                        if let Some(l) = b.child().and_downcast::<Label>() {
                            l.set_xalign(0.0);
                            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
                        }
                        b.set_tooltip_text(Some("Editar este efecto aquí"));
                        let (e2, s2, p2) = (e.clone(), sobre.clone(), pop.clone());
                        b.connect_clicked(move |_| {
                            p2.popdown();
                            editor_rapido(&e2, &s2, x, y, c, i);
                        });
                        fila.append(&b);
                        let quitar = gtk::Button::from_icon_name("window-close-symbolic");
                        quitar.set_tooltip_text(Some("Quitar este efecto"));
                        let (e2, r2) = (e.clone(), refrescar.clone());
                        quitar.connect_clicked(move |_| {
                            e2.paso(false);
                            crate::efectos_ui::cambiar(&e2, c, |v| {
                                if i < v.len() {
                                    v.remove(i);
                                }
                            });
                            e2.cambios.set(true);
                            let f = e2.al_cambiar.borrow().clone();
                            if let Some(f) = f {
                                f();
                            }
                            r2();
                        });
                        fila.append(&quitar);
                    }
                    None => {
                        let b = gtk::MenuButton::new();
                        b.set_label("+  Agregar efecto");
                        b.set_hexpand(true);
                        b.set_always_show_arrow(false);
                        let sel = selector_efectos(&e, c, Some(i));
                        // Al elegir uno, la lista se vuelve a armar con el nuevo.
                        let r2 = refrescar.clone();
                        sel.connect_closed(move |_| r2());
                        b.set_popover(Some(&sel));
                        fila.append(&b);
                    }
                }
                caja.append(&fila);
            }
            let vista = gtk::Button::with_label("Abrir la vista de efectos");
            vista.add_css_class("flat");
            let (e2, s2, p2) = (e.clone(), sobre.clone(), pop.clone());
            vista.connect_clicked(move |_| {
                p2.popdown();
                if let Cadena::Pista(k) = c {
                    e2.elegida.set(Some(k));
                }
                let _ = s2.activate_action(if matches!(c, Cadena::Master) { "app.abrir-efectos-master" } else { "app.abrir-efectos" }, None);
            });
            caja.append(&vista);
        })
    };
    *llenar.borrow_mut() = Some(f.clone());
    f();
    let guarda = llenar.clone();
    pop.connect_closed(move |p| {
        guarda.borrow_mut().take();
        let p = p.clone();
        glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
}

/// Ancho de la franja de la izquierda de cada tarjeta (con el nombre en vertical).
const FRANJA: i32 = 26;

/// El nombre de un dispositivo escrito de abajo hacia arriba, a lo alto de su franja (si no entra,
/// termina en «…»).
fn nombre_vertical(t: &str) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::new();
    a.set_vexpand(true);
    a.set_content_width(FRANJA - 4);
    let t = t.to_string();
    a.set_draw_func(move |_, cr, w, h| {
        cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
        cr.set_font_size(11.0);
        let alto = h as f64 - 8.0;
        let ancho_de = |x: &str| cr.text_extents(x).map_or(0.0, |e| e.x_advance());
        let mut texto = t.clone();
        if ancho_de(&texto) > alto {
            let mut base: Vec<char> = t.chars().collect();
            while base.len() > 1 && ancho_de(&format!("{}…", base.iter().collect::<String>())) > alto {
                base.pop();
            }
            texto = format!("{}…", base.iter().collect::<String>().trim_end());
        }
        let _ = cr.save();
        cr.translate(w as f64 / 2.0 + 4.0, h as f64 - 4.0);
        cr.rotate(-std::f64::consts::FRAC_PI_2);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
        cr.move_to(0.0, 0.0);
        let _ = cr.show_text(&texto);
        let _ = cr.restore();
    });
    a
}

fn texto(cr: &cairo::Context, x: f64, y: f64, t: &str, tam: f64, negrita: bool) {
    cr.select_font_face("Rubik", cairo::FontSlant::Normal, if negrita { cairo::FontWeight::Bold } else { cairo::FontWeight::Normal });
    cr.set_font_size(tam);
    let w = cr.text_extents(t).map_or(0.0, |e| e.x_advance());
    cr.move_to(x - w / 2.0, y);
    let _ = cr.show_text(t);
}

/// Perilla giratoria: arco de 270°, el valor en el color de la categoría, el nombre y el valor
/// escrito. Arrastrar arriba/abajo (Mayús: fino), rueda, doble clic: valor por defecto.
#[allow(clippy::too_many_arguments)]
fn perilla(f: &Arc<engine::Fx>, j: usize, nombre: &'static str, min: f32, max: f32, defecto: f32, entero: bool, (r, g, b): (f64, f64, f64), e: Rc<App>, destino: String) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    // Clic derecho: asignarle una perilla del teclado MIDI (o quitarla).
    {
        let derecho = gtk::GestureClick::new();
        derecho.set_button(3);
        let (e, a2, d) = (e.clone(), area.clone(), destino.clone());
        derecho.connect_pressed(move |_, _, x, y| menu_control(&e, &a2, x, y, &d));
        area.add_controller(derecho);
    }
    area.set_content_width(72);
    area.set_content_height(90);
    area.set_tooltip_text(Some(nombre));
    let poner = {
        let (f, e) = (f.clone(), e.clone());
        Rc::new(move |t: f32| {
            let mut v = nucleo::efectos::de_perilla(t, min, max);
            if entero {
                v = v.round();
            }
            if let Some(a) = f.params.get(j) {
                a.set(v);
            }
            e.cambios.set(true);
        })
    };
    let posicion = {
        let f = f.clone();
        move || f.params.get(j).map_or(0.0, |a| nucleo::efectos::a_perilla(a.get(), min, max))
    };
    {
        let (f, e, destino) = (f.clone(), e.clone(), destino.clone());
        area.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            // Asignada a una perilla del teclado: «CC n» arriba a la derecha.
            if let Some(cc) = e.controles.borrow().de(&destino) {
                cr.set_source_rgba(0.62, 0.73, 0.92, 0.95);
                texto(cr, w - 13.0, 9.0, &format!("CC{cc}"), 7.5, true);
            }
            let v = f.params.get(j).map_or(defecto, |a| a.get());
            let t = nucleo::efectos::a_perilla(v, min, max) as f64;
            let (cx, cy, rad) = (w / 2.0, 30.0, 22.0);
            let (a0, a1) = (0.75 * PI, 2.25 * PI);
            // Cuerpo: un disco con degradé.
            let grad = cairo::LinearGradient::new(0.0, cy - rad, 0.0, cy + rad);
            grad.add_color_stop_rgb(0.0, 0.30, 0.32, 0.37);
            grad.add_color_stop_rgb(1.0, 0.16, 0.17, 0.2);
            cr.arc(cx, cy, rad - 6.0, 0.0, 2.0 * PI);
            let _ = cr.set_source(&grad);
            let _ = cr.fill();
            // Pista del arco y el valor.
            cr.set_line_width(4.0);
            cr.set_line_cap(cairo::LineCap::Round);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
            cr.arc(cx, cy, rad, a0, a1);
            let _ = cr.stroke();
            // Rangos bipolares (−x..+x): el arco sale del centro.
            let desde = if min < 0.0 && max > 0.0 { nucleo::efectos::a_perilla(0.0, min, max) as f64 } else { 0.0 };
            let (p0, p1) = (a0 + (a1 - a0) * desde.min(t), a0 + (a1 - a0) * desde.max(t));
            cr.set_source_rgb(r, g, b);
            cr.arc(cx, cy, rad, p0, p1.max(p0 + 0.001));
            let _ = cr.stroke();
            // Indicador.
            let ang = a0 + (a1 - a0) * t;
            cr.set_line_width(2.5);
            cr.set_source_rgb(0.95, 0.95, 0.95);
            cr.move_to(cx + (rad - 15.0) * ang.cos(), cy + (rad - 15.0) * ang.sin());
            cr.line_to(cx + (rad - 7.0) * ang.cos(), cy + (rad - 7.0) * ang.sin());
            let _ = cr.stroke();
            // Nombre y valor.
            let mut n = nombre.to_string();
            if n.chars().count() > 11 {
                n = n.chars().take(10).collect::<String>() + "…";
            }
            cr.set_source_rgba(0.76, 0.79, 0.85, 1.0);
            texto(cr, cx, h - 20.0, &n, 10.0, false);
            cr.set_source_rgb(0.96, 0.97, 0.99);
            texto(cr, cx, h - 5.0, &nucleo::efectos::texto(nombre, v, min, max), 11.0, true);
        });
    }
    // Arrastrar.
    let gesto = gtk::GestureDrag::new();
    let inicio = Rc::new(Cell::new(0.0f32));
    {
        let (inicio, posicion) = (inicio.clone(), posicion.clone());
        gesto.connect_drag_begin(move |_, _, _| inicio.set(posicion()));
    }
    {
        let (inicio, poner, area2) = (inicio.clone(), poner.clone(), area.clone());
        gesto.connect_drag_update(move |g, _, dy| {
            let fino = g.current_event_state().contains(gdk::ModifierType::SHIFT_MASK);
            poner(inicio.get() - dy as f32 / if fino { 900.0 } else { 180.0 });
            area2.queue_draw();
        });
    }
    area.add_controller(gesto);
    // Rueda.
    let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    {
        let (poner, posicion, area2) = (poner.clone(), posicion.clone(), area.clone());
        rueda.connect_scroll(move |c, _, dy| {
            let fino = c.current_event_state().contains(gdk::ModifierType::SHIFT_MASK);
            poner(posicion() - dy as f32 * if fino { 0.005 } else { 0.03 });
            area2.queue_draw();
            glib::Propagation::Stop
        });
    }
    area.add_controller(rueda);
    // Doble clic: valor por defecto.
    let doble = gtk::GestureClick::new();
    {
        let (poner, area2) = (poner.clone(), area.clone());
        doble.connect_pressed(move |_, n, _, _| {
            if n == 2 {
                poner(nucleo::efectos::a_perilla(defecto, min, max));
                area2.queue_draw();
            }
        });
    }
    area.add_controller(doble);
    area.set_cursor_from_name(Some("ns-resize"));
    area
}

/// Parámetro de encendido: un botón que se prende.
fn interruptor(f: &Arc<engine::Fx>, j: usize, nombre: &str, e: Rc<App>) -> gtk::Widget {
    let caja = Caja::new(Orientation::Vertical, 2);
    caja.set_valign(Align::Center);
    let b = gtk::ToggleButton::with_label(nombre);
    b.add_css_class("fx-interruptor");
    b.set_active(f.params.get(j).is_some_and(|a| a.get() >= 0.5));
    let f = f.clone();
    b.connect_toggled(move |b| {
        if let Some(a) = f.params.get(j) {
            a.set(if b.is_active() { 1.0 } else { 0.0 });
        }
        e.cambios.set(true);
    });
    caja.append(&b);
    caja.upcast()
}

/// Parámetro con opciones con nombre: una lista.
fn lista_opciones(f: &Arc<engine::Fx>, j: usize, nombre: &str, opciones: &[(f32, String)], e: Rc<App>) -> gtk::Widget {
    let caja = Caja::new(Orientation::Vertical, 2);
    caja.set_valign(Align::Center);
    let l = Label::new(Some(nombre));
    l.add_css_class("info");
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let refs: Vec<&str> = opciones.iter().map(|o| o.1.as_str()).collect();
    let d = gtk::DropDown::from_strings(&refs);
    d.add_css_class("chico");
    let actual = f.params.get(j).map_or(0.0, |a| a.get());
    if let Some(i) = opciones.iter().position(|o| (o.0 - actual).abs() < 0.01) {
        d.set_selected(i as u32);
    }
    let (f, valores) = (f.clone(), opciones.iter().map(|o| o.0).collect::<Vec<_>>());
    d.connect_selected_notify(move |d| {
        if let (Some(a), Some(v)) = (f.params.get(j), valores.get(d.selected() as usize)) {
            a.set(*v);
        }
        e.cambios.set(true);
    });
    caja.append(&l);
    caja.append(&d);
    caja.upcast()
}

/// Valor de un parámetro por el comienzo de su nombre.
fn valor(f: &engine::Fx, nombre: &str) -> Option<f32> {
    f.defs().iter().position(|d| d.0.starts_with(nombre)).and_then(|i| f.params.get(i)).map(|a| a.get())
}

/// Respuesta (dB) de un filtro de campana, de estante o de corte a la frecuencia `x` (Hz).
fn campana(x: f64, fc: f64, db: f64, q: f64) -> f64 {
    let r = x / fc - fc / x;
    db / (1.0 + (q * r).powi(2))
}
fn estante_bajo(x: f64, fc: f64, db: f64) -> f64 {
    db / (1.0 + (x / fc).powi(2))
}
fn estante_alto(x: f64, fc: f64, db: f64) -> f64 {
    db * (x / fc).powi(2) / (1.0 + (x / fc).powi(2))
}
fn pasa_altos(x: f64, fc: f64, orden: i32) -> f64 {
    -10.0 * (1.0 + (fc / x).powi(2 * orden)).log10()
}
fn pasa_bajos(x: f64, fc: f64, orden: i32) -> f64 {
    -10.0 * (1.0 + (x / fc).powi(2 * orden)).log10()
}

/// Gráfica funcional de un efecto interno (los que no tienen editor propio). `None` si no lleva.
fn grafica(f: &Arc<engine::Fx>, color: (f64, f64, f64)) -> Option<gtk::DrawingArea> {
    use engine::FxKind as K;
    if !nucleo::plugins::formato(f).is_empty() {
        return None;
    }
    let tipo = match f.kind {
        K::Delay => 0,
        K::Reverb | K::SpacePro => 1,
        K::Eq | K::Curves | K::FiltroDj | K::AutoFiltro => 2,
        K::Drive | K::TapePro => 3,
        K::AutoPan | K::Phaser | K::Flanger | K::Chorus => 4,
        K::PuertaRitmica => 5,
        K::LoFi => 6,
        K::Utilidad | K::Ancho => 7,
        _ => return None,
    };
    let area = gtk::DrawingArea::new();
    area.set_content_height(84);
    area.set_hexpand(true);
    let f = f.clone();
    // En las gráficas, el color de la categoría más claro (se ve mejor sobre el fondo oscuro).
    let (r, g, b) = (color.0 + (1.0 - color.0) * 0.35, color.1 + (1.0 - color.1) * 0.35, color.2 + (1.0 - color.2) * 0.35);
    area.set_draw_func(move |_, cr, w, h| {
        let (w, h) = (w as f64, h as f64);
        // Pantalla oscura con rejilla.
        let fondo = cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
        fondo.add_color_stop_rgb(0.0, 0.09, 0.1, 0.12);
        fondo.add_color_stop_rgb(1.0, 0.06, 0.065, 0.08);
        cr.rectangle(0.0, 0.0, w, h);
        let _ = cr.set_source(&fondo);
        let _ = cr.fill();
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.08);
        for k in 1..8 {
            cr.rectangle(w * k as f64 / 8.0, 0.0, 1.0, h);
        }
        for k in 1..4 {
            cr.rectangle(0.0, h * k as f64 / 4.0, w, 1.0);
        }
        let _ = cr.fill();
        let v = |n: &str, d: f32| valor(&f, n).unwrap_or(d) as f64;
        cr.set_line_width(2.4);
        cr.set_line_join(cairo::LineJoin::Round);
        // Dibuja una curva y(x) de 0 a 1 con relleno debajo.
        let curva = |cr: &cairo::Context, ys: &dyn Fn(f64) -> f64, base: f64| {
            cr.move_to(0.0, base);
            for i in 0..=(w as i32) {
                let t = i as f64 / w;
                cr.line_to(i as f64, ys(t).clamp(2.0, h - 2.0));
            }
            cr.line_to(w, base);
            cr.close_path();
            cr.set_source_rgba(r, g, b, 0.24);
            let _ = cr.fill_preserve();
            cr.new_path();
            for i in 0..=(w as i32) {
                let t = i as f64 / w;
                let y = ys(t).clamp(2.0, h - 2.0);
                if i == 0 { cr.move_to(0.0, y) } else { cr.line_to(i as f64, y) }
            }
            cr.set_source_rgb(r, g, b);
            let _ = cr.stroke();
        };
        match tipo {
            // Ecos: uno por cada repetición, cada vez más bajos (ping-pong: izquierda arriba,
            // derecha abajo).
            0 => {
                let (tiempo, fb, mezcla, pp) = (v("Tiempo", 375.0) / 1000.0, v("Feedback", 0.35), v("Mezcla", 0.3), v("Ping", 0.0) >= 0.5);
                let total = 2.5;
                let medio = h / 2.0;
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.5);
                cr.rectangle(2.0, 4.0, 2.0, h - 8.0);
                let _ = cr.fill();
                // El primer eco alto (más con más mezcla) y cada uno se apaga según el feedback.
                let mut amp = 0.55 + 0.4 * mezcla;
                let mut k = 1;
                while k as f64 * tiempo < total && amp > 0.01 {
                    let x = k as f64 * tiempo / total * w;
                    let alto = amp * (medio - 6.0);
                    cr.set_source_rgba(r, g, b, 0.95);
                    if pp {
                        if k % 2 == 1 { cr.rectangle(x, medio - alto, 2.5, alto) } else { cr.rectangle(x, medio, 2.5, alto) }
                    } else {
                        cr.rectangle(x, medio - alto, 2.5, alto * 2.0);
                    }
                    let _ = cr.fill();
                    amp *= fb;
                    k += 1;
                }
                cr.set_source_rgba(0.93, 0.93, 0.93, 0.95);
                texto_izq(cr, 6.0, 12.0, &format!("{:.0} ms · {:.0} %", tiempo * 1000.0, fb * 100.0));
            }
            // Reverb: silencio hasta el pre-delay y la caída (más larga con más tamaño), con la
            // densidad de reflexiones.
            1 => {
                let (tam, amort, pre) = (v("Tamaño", 0.6), v("Amort", 0.4), v("Pre-delay", 10.0) / 1000.0);
                let total = 4.0;
                let caida = 0.3 + tam * 3.5;
                let env = |t: f64| if t < pre { 0.0 } else { (-(t - pre) * 6.9 / caida).exp() };
                cr.set_source_rgba(r, g, b, 0.55);
                let mut sem: u32 = 7;
                for i in 0..(w as i32) {
                    let t = i as f64 / w * total;
                    sem = sem.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    let ruido = 0.4 + 0.6 * ((sem >> 16) & 255) as f64 / 255.0;
                    let a = env(t) * ruido * (1.0 - amort * 0.5 * (t / total));
                    cr.rectangle(i as f64, h - 4.0 - a * (h - 10.0), 1.0, a * (h - 10.0));
                }
                let _ = cr.fill();
                curva(cr, &|t| h - 4.0 - env(t * total) * (h - 10.0), h - 4.0);
                cr.set_source_rgba(0.93, 0.93, 0.93, 0.95);
                texto_izq(cr, 6.0, 12.0, &format!("caída {:.1} s · pre {:.0} ms", caida, pre * 1000.0));
            }
            // Respuesta en frecuencia (20 Hz – 20 kHz, ±18 dB).
            2 => {
                let fx = |t: f64| 20.0 * 1000f64.powf(t);
                let db = |x: f64| -> f64 {
                    match f.kind {
                        K::Eq => estante_bajo(x, v("Frec. graves", 200.0), v("Graves", 0.0)) + campana(x, v("Frec. medios", 1000.0), v("Medios", 0.0), v("Q medios", 0.7)) + estante_alto(x, v("Frec. agudos", 5000.0), v("Agudos", 0.0)) + v("Salida", 0.0),
                        K::Curves => {
                            let mut d = pasa_altos(x, v("Corte graves", 20.0), 2) + estante_bajo(x, v("Frec. graves", 120.0), v("Graves", 0.0));
                            for bnd in ["Banda 1", "Banda 2", "Banda 3"] {
                                d += campana(x, v(&format!("{bnd} Hz"), 1000.0), v(&format!("{bnd} dB"), 0.0), v(&format!("{bnd} Q"), 1.0));
                            }
                            d
                        }
                        K::FiltroDj => {
                            let (pos, res) = (v("Filtro", 0.0), v("Reson", 0.3));
                            if pos < -0.01 {
                                let fc = 20000.0 * (1.0 + pos * 0.995).max(0.004);
                                pasa_bajos(x, fc, 2) + campana(x, fc, res * 12.0, 4.0)
                            } else if pos > 0.01 {
                                let fc = 20.0 * 1000f64.powf(pos);
                                pasa_altos(x, fc, 2) + campana(x, fc, res * 12.0, 4.0)
                            } else {
                                0.0
                            }
                        }
                        _ => {
                            let (fc, res) = (v("Corte", 900.0), v("Reson", 0.5));
                            let pico = campana(x, fc, res * 12.0, 4.0);
                            match v("Tipo", 0.0).round() as i32 {
                                0 => pasa_bajos(x, fc, 2) + pico,
                                1 => campana(x, fc, 12.0, 1.0 + res * 4.0) - 12.0,
                                _ => pasa_altos(x, fc, 2) + pico,
                            }
                        }
                    }
                };
                let y = |d: f64| h / 2.0 - d / 18.0 * (h / 2.0 - 4.0);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
                cr.rectangle(0.0, h / 2.0, w, 1.0);
                let _ = cr.fill();
                curva(cr, &|t| y(db(fx(t))), h / 2.0);
                cr.set_source_rgba(0.79, 0.79, 0.79, 1.0);
                for (hz, t) in [("100", 100.0f64), ("1k", 1000.0), ("10k", 10000.0)] {
                    texto_izq(cr, (t / 20.0).log10() / 3.0 * w + 3.0, h - 4.0, hz);
                }
            }
            // Curva de saturación (entrada → salida).
            3 => {
                let gan = 10f64.powf(v("Drive", 12.0) / 20.0);
                let m = v("Mezcla", 1.0);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.15);
                cr.move_to(0.0, h);
                cr.line_to(w, 0.0);
                let _ = cr.stroke();
                cr.new_path();
                for i in 0..=(w as i32) {
                    let xin = i as f64 / w * 2.0 - 1.0;
                    let sat = (gan * xin).tanh() / gan.tanh();
                    let o = sat * m + xin * (1.0 - m);
                    let y = h / 2.0 - o * (h / 2.0 - 4.0);
                    if i == 0 { cr.move_to(0.0, y) } else { cr.line_to(i as f64, y) }
                }
                cr.set_source_rgb(r, g, b);
                cr.set_line_width(2.2);
                let _ = cr.stroke();
                cr.set_source_rgba(0.93, 0.93, 0.93, 0.95);
                texto_izq(cr, 6.0, 12.0, &format!("drive {:+.0} dB", v("Drive", 12.0)));
            }
            // LFO: la onda que mueve el efecto (dos segundos).
            4 => {
                let vel = valor(&f, "Velocidad").map(|x| x as f64).unwrap_or_else(|| 2f64.powf(v("División", 1.0) - 1.0));
                let prof = v("Profundidad", 0.7).min(1.0).max(0.05);
                let forma = v("Forma", 0.0).round() as i32;
                let onda = |t: f64| {
                    let fase = (t * 2.0 * vel).fract();
                    match forma {
                        1 => 1.0 - 4.0 * (fase - 0.5).abs(),
                        2 => if fase < 0.5 { 1.0 } else { -1.0 },
                        _ => (fase * 2.0 * PI).sin(),
                    }
                };
                curva(cr, &|t| h / 2.0 - onda(t) * prof * (h / 2.0 - 6.0), h / 2.0);
                cr.set_source_rgba(0.93, 0.93, 0.93, 0.95);
                texto_izq(cr, 6.0, 12.0, &format!("{vel:.2} Hz · {:.0} %", prof * 100.0));
            }
            // Puerta rítmica: los 16 pasos del patrón.
            5 => {
                let patron = v("Patrón", 0.0).round() as u32;
                let prof = v("Profundidad", 1.0);
                let ancho = w / 16.0;
                for k in 0..16u32 {
                    let abierto = match patron % 8 {
                        0 => k % 2 == 0,
                        1 => k % 4 != 3,
                        2 => k % 3 != 2,
                        3 => matches!(k % 8, 0 | 3 | 6),
                        4 => k % 4 == 0 || k % 4 == 2,
                        5 => k < 8 || k % 2 == 0,
                        6 => k % 8 != 7,
                        _ => (k * 7 + 3) % 5 != 0,
                    };
                    let alto = if abierto { h - 12.0 } else { (h - 12.0) * (1.0 - prof) };
                    cr.set_source_rgba(r, g, b, if abierto { 0.9 } else { 0.35 });
                    cr.rectangle(k as f64 * ancho + 2.0, h - 6.0 - alto, ancho - 4.0, alto.max(2.0));
                    let _ = cr.fill();
                }
            }
            // Lo-fi: una onda con menos bits y menos muestras.
            6 => {
                let bits = v("Bits", 8.0).clamp(2.0, 16.0);
                let red = v("Reducción", 4.0).max(1.0);
                let niveles = 2f64.powf(bits.min(7.0));
                let paso = red * 2.0;
                curva(cr, &|t| {
                    let tq = (t * w / paso).floor() * paso / w;
                    let s = (tq * 4.0 * PI).sin();
                    h / 2.0 - (s * niveles).round() / niveles * (h / 2.0 - 6.0)
                }, h / 2.0);
                cr.set_source_rgba(0.93, 0.93, 0.93, 0.95);
                texto_izq(cr, 6.0, 12.0, &format!("{bits:.0} bits · ÷{red:.0}"));
            }
            // Campo estéreo: más ancho, más abierto.
            _ => {
                let anchura = v("Anchura", 1.0);
                let pan = v("Panorama", 0.0);
                let (cx, cy) = (w / 2.0 + pan * w * 0.3, h / 2.0);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.12);
                cr.rectangle(w / 2.0, 0.0, 1.0, h);
                let _ = cr.fill();
                let mut sem: u32 = 3;
                for _ in 0..220 {
                    sem = sem.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    let a = ((sem >> 8) & 1023) as f64 / 1023.0 * 2.0 * PI;
                    sem = sem.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    let rr = ((sem >> 8) & 1023) as f64 / 1023.0;
                    let x = cx + a.cos() * rr * (w * 0.22) * anchura;
                    let y = cy + a.sin() * rr * (h * 0.4);
                    cr.set_source_rgba(r, g, b, 0.75);
                    cr.rectangle(x, y, 2.0, 2.0);
                    let _ = cr.fill();
                }
                cr.set_source_rgba(0.93, 0.93, 0.93, 0.95);
                texto_izq(cr, 6.0, 12.0, &format!("ancho {:.0} %", anchura * 100.0));
            }
        }
    });
    Some(area)
}

fn texto_izq(cr: &cairo::Context, x: f64, y: f64, t: &str) {
    cr.select_font_face("Rubik", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cr.set_font_size(10.5);
    cr.move_to(x, y);
    let _ = cr.show_text(t);
}

/// Menú para asignar una perilla o fader del teclado MIDI a `destino` (o quitar la que tiene).
pub fn menu_control(e: &Rc<App>, sobre: &impl IsA<gtk::Widget>, x: f64, y: f64, destino: &str) {
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.set_has_arrow(false);
    pop.add_css_class("panel-efectos");
    let caja = Caja::new(Orientation::Vertical, 2);
    let t = Label::new(Some(&e.nombre_control(destino)));
    t.add_css_class("leyenda");
    t.set_xalign(0.0);
    caja.append(&t);
    let aprender = gtk::Button::with_label("Aprender con una perilla MIDI");
    aprender.add_css_class("fila-cancion");
    {
        let (e, d, pop) = (e.clone(), destino.to_string(), pop.clone());
        aprender.connect_clicked(move |_| {
            e.aprender(d.clone());
            pop.popdown();
        });
    }
    caja.append(&aprender);
    if let Some(cc) = e.controles.borrow().de(destino) {
        let quitar = gtk::Button::with_label(&format!("Quitar el control (CC {cc})"));
        quitar.add_css_class("fila-cancion");
        let (e, d, pop) = (e.clone(), destino.to_string(), pop.clone());
        quitar.connect_clicked(move |_| {
            e.controles.borrow_mut().olvidar(&d);
            e.cambios.set(true);
            *e.aviso.borrow_mut() = Some("Control MIDI quitado".into());
            pop.popdown();
        });
        caja.append(&quitar);
    }
    pop.set_child(Some(&caja));
    pop.connect_closed(|p| p.unparent());
    pop.popup();
}

/// Los efectos de una cadena.
fn cadena_de(e: &App, c: Cadena) -> Vec<Arc<engine::Fx>> {
    match c {
        Cadena::Pista(k) => e.pistas.borrow().get(k).map(|p| p.fx.clone()).unwrap_or_default(),
        Cadena::Master => e.motor.as_ref().map(|m| (**m.motor.master_fx.load()).clone()).unwrap_or_default(),
    }
}

/// Edición rápida de un efecto (desde el mixer): encendido, presets y una barrita por parámetro, sin
/// abrir la vista de efectos.
pub fn editor_rapido(e: &Rc<App>, sobre: &impl IsA<gtk::Widget>, x: f64, y: f64, c: Cadena, i: usize) {
    let Some(f) = cadena_de(e, c).get(i).cloned() else { return };
    let pop = gtk::Popover::new();
    pop.set_parent(sobre);
    pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    pop.add_css_class("menu-quantum");
    let caja = Caja::new(Orientation::Vertical, 4);
    caja.set_size_request(300, -1);
    let cab = Caja::new(Orientation::Horizontal, 6);
    let on = gtk::Switch::new();
    on.set_active(!f.bypass.load(Relaxed));
    on.set_valign(Align::Center);
    {
        let (f, e) = (f.clone(), e.clone());
        on.connect_state_set(move |_, v| {
            f.bypass.store(!v, Relaxed);
            e.cambios.set(true);
            glib::Propagation::Proceed
        });
    }
    let t = Label::new(Some(f.nombre()));
    t.add_css_class("fx-nombre");
    t.set_hexpand(true);
    t.set_xalign(0.0);
    cab.append(&on);
    cab.append(&t);
    let abrir = gtk::Button::from_icon_name("view-fullscreen-symbolic");
    abrir.set_tooltip_text(Some("Abrir en la vista de efectos"));
    abrir.add_css_class("flat");
    {
        let (e, pop2) = (e.clone(), pop.clone());
        abrir.connect_clicked(move |b| {
            if let Cadena::Pista(k) = c {
                e.elegida.set(Some(k));
            }
            let _ = b.activate_action(if matches!(c, Cadena::Master) { "app.abrir-efectos-master" } else { "app.abrir-efectos" }, None);
            pop2.popdown();
        });
    }
    cab.append(&abrir);
    caja.append(&cab);
    // Presets.
    let nombres = nucleo::presets::nombres(&f);
    let barras: Rc<std::cell::RefCell<Vec<(gtk::Scale, usize)>>> = Rc::new(std::cell::RefCell::new(vec![]));
    if !nombres.is_empty() {
        let refs: Vec<&str> = std::iter::once("Presets…").chain(nombres.iter().map(String::as_str)).collect();
        let lista = gtk::DropDown::from_strings(&refs);
        let (f2, e2, barras2) = (f.clone(), e.clone(), barras.clone());
        lista.connect_selected_notify(move |d| {
            let Some(i) = (d.selected() as usize).checked_sub(1) else { return };
            nucleo::presets::aplicar(&f2, i);
            e2.cambios.set(true);
            // Las barritas muestran los valores nuevos.
            for (s, j) in barras2.borrow().iter() {
                if let (Some(a), Some(&(_, min, max, _))) = (f2.params.get(*j), f2.defs().get(*j)) {
                    s.set_value(nucleo::efectos::a_perilla(a.get(), min, max) as f64);
                }
            }
        });
        caja.append(&lista);
    }
    // Una barrita por parámetro (con su valor escrito); doble clic: valor por defecto.
    let rejilla = gtk::Grid::new();
    rejilla.set_row_spacing(2);
    rejilla.set_column_spacing(8);
    for (j, &(pn, min, max, defecto)) in f.defs().iter().enumerate() {
        let Some(a) = f.params.get(j) else { continue };
        let l = Label::new(Some(pn));
        l.add_css_class("info");
        l.set_xalign(0.0);
        l.set_width_chars(13);
        l.set_max_width_chars(13);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let s = gtk::Scale::with_range(Orientation::Horizontal, 0.0, 1.0, 0.001);
        s.set_draw_value(false);
        s.set_hexpand(true);
        s.set_value(nucleo::efectos::a_perilla(a.get(), min, max) as f64);
        let v = Label::new(Some(&nucleo::efectos::texto(pn, a.get(), min, max)));
        v.add_css_class("valor-fx");
        v.set_width_chars(9);
        v.set_xalign(1.0);
        {
            let (f, v, e) = (f.clone(), v.clone(), e.clone());
            s.connect_value_changed(move |s| {
                let x = nucleo::efectos::de_perilla(s.value() as f32, min, max);
                if let Some(a) = f.params.get(j) {
                    a.set(x);
                }
                v.set_text(&nucleo::efectos::texto(pn, x, min, max));
                e.cambios.set(true);
            });
        }
        let doble = gtk::GestureClick::new();
        {
            let s2 = s.clone();
            doble.connect_pressed(move |_, n, _, _| {
                if n == 2 {
                    s2.set_value(nucleo::efectos::a_perilla(defecto, min, max) as f64);
                }
            });
        }
        s.add_controller(doble);
        rejilla.attach(&l, 0, j as i32, 1, 1);
        rejilla.attach(&s, 1, j as i32, 1, 1);
        rejilla.attach(&v, 2, j as i32, 1, 1);
        barras.borrow_mut().push((s, j));
    }
    let desp = gtk::ScrolledWindow::new();
    desp.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    desp.set_propagate_natural_height(true);
    desp.set_max_content_height(420);
    desp.set_child(Some(&rejilla));
    caja.append(&desp);
    pop.set_child(Some(&caja));
    pop.connect_closed(|p| p.unparent());
    pop.popup();
}

/// Menú de un insert (clic derecho en el mixer): editar aquí, abrir, copiar, pegar, encender o
/// apagar, quitar.
pub fn menu_insert(e: &Rc<App>, sobre: &gtk::DrawingArea, x: f64, y: f64, c: Cadena, i: usize) {
    use crate::menu::{Item, mostrar, opcion};
    let fx = cadena_de(e, c);
    let mut items = vec![];
    if let Some(f) = fx.get(i).cloned() {
        items.push(Item::Titulo(f.nombre().to_uppercase()));
        let (e2, s2) = (e.clone(), sobre.clone());
        items.push(opcion("document-edit-symbolic", "Editar aquí", "", move || editor_rapido(&e2, &s2, x, y, c, i)));
        let (e2, s2) = (e.clone(), sobre.clone());
        items.push(opcion("view-fullscreen-symbolic", "Abrir en la vista de efectos", "", move || {
            if let Cadena::Pista(k) = c {
                e2.elegida.set(Some(k));
            }
            let _ = s2.activate_action(if matches!(c, Cadena::Master) { "app.abrir-efectos-master" } else { "app.abrir-efectos" }, None);
        }));
        let (e2, f2) = (e.clone(), f.clone());
        items.push(opcion("edit-copy-symbolic", "Copiar el efecto (con su configuración)", "", move || {
            *e2.fx_copiado.borrow_mut() = Some(nucleo::cancion::CopiaFx::de(&f2));
            *e2.aviso.borrow_mut() = Some(format!("«{}» copiado: clic derecho en otro insert → Pegar", f2.nombre()));
        }));
        let (e2, f2, s2) = (e.clone(), f.clone(), sobre.clone());
        let apagado = f.bypass.load(Relaxed);
        items.push(opcion("system-shutdown-symbolic", if apagado { "Encender" } else { "Apagar" }, "", move || {
            f2.bypass.store(!apagado, Relaxed);
            e2.cambios.set(true);
            s2.queue_draw();
        }));
    }
    if let Some(copia) = e.fx_copiado.borrow().clone() {
        let (e2, s2) = (e.clone(), sobre.clone());
        items.push(opcion("edit-paste-symbolic", "Pegar el efecto copiado aquí", "", move || {
            let sr = e2.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
            let Some(nuevo) = copia.crear(sr) else { return };
            e2.paso(false);
            crate::efectos_ui::cambiar(&e2, c, |v| {
                let pos = i.min(v.len());
                v.insert(pos, nuevo);
            });
            e2.cambios.set(true);
            let f = e2.al_cambiar.borrow().clone();
            if let Some(f) = f {
                f();
            }
            s2.queue_draw();
        }));
    }
    if fx.get(i).is_some() {
        let (e2, s2) = (e.clone(), sobre.clone());
        items.push(Item::Separador);
        items.push(opcion("user-trash-symbolic", "Quitar el efecto", "", move || {
            e2.paso(false);
            crate::efectos_ui::cambiar(&e2, c, |v| {
                if i < v.len() {
                    v.remove(i);
                }
            });
            e2.cambios.set(true);
            let f = e2.al_cambiar.borrow().clone();
            if let Some(f) = f {
                f();
            }
            s2.queue_draw();
        }));
    }
    if items.is_empty() {
        let s2 = sobre.clone();
        items.push(opcion("list-add-symbolic", "Agregar un efecto…", "", move || {
            let _ = s2.activate_action(if matches!(c, Cadena::Master) { "app.abrir-efectos-master" } else { "app.abrir-efectos" }, None);
        }));
    }
    mostrar(sobre, x, y, items);
}
