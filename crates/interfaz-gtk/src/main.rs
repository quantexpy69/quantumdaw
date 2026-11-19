//! QUANTUM en GTK 4: esqueleto de la etapa 0 del roadmap (docs/roadmap-gtk.md).
//!
//! Por ahora: la ventana principal con el tema de QUANTUM, la barra superior (vistas, transporte,
//! herramientas, tiempo, BPM y métrica) y la barra de estado. Los botones todavía no hacen nada: se
//! conectan al motor en la etapa 1, cuando la lógica de la interfaz esté en `crates/nucleo`.
use gtk::prelude::*;
use gtk::{Align, Application, ApplicationWindow, Box as Caja, Button, CssProvider, Label, Orientation, ToggleButton, gdk, glib};

const ID: &str = "app.quantum.daw.gtk";

/// Colores de QUANTUM (los mismos de `crates/interfaz/ui/tema.slint`), como CSS de GTK.
const TEMA: &str = r#"
window.quantum {
    background: linear-gradient(180deg, #121823 0%, #0d1118 45%, #0a0d13 100%);
    color: #e6e9ef;
    font-family: "Noto Sans", sans-serif;
    font-size: 11px;
}
.barra { padding: 8px 12px; border-bottom: 1px solid rgba(255,255,255,0.07); }
.logo { font-size: 15px; font-weight: 800; letter-spacing: 1.5px; }
.version { font-size: 9px; color: #6b7280; }
.capsula {
    background: rgba(255,255,255,0.03);
    border: 1px solid rgba(255,255,255,0.11);
    border-radius: 12px;
    padding: 3px;
}
.capsula button {
    background: transparent;
    border: none;
    box-shadow: none;
    color: #c9ced8;
    min-height: 26px;
    min-width: 30px;
    padding: 0 8px;
    border-radius: 8px;
}
.capsula button:hover { background: rgba(255,255,255,0.08); }
.capsula button:checked, .capsula button.activo { background: #3b6fe0; color: white; }
.capsula button.play { background: #3b6fe0; color: white; border-radius: 14px; }
.capsula button.play:hover { background: #4d80f0; }
.capsula button.grabar { color: #e5534b; }
.visor {
    background: rgba(255,255,255,0.03);
    border: 1px solid rgba(255,255,255,0.06);
    border-radius: 12px;
    padding: 3px 14px 5px 14px;
}
.visor .valor { font-size: 15px; font-weight: 800; font-feature-settings: "tnum"; }
.visor .leyenda { font-size: 8px; letter-spacing: 1px; color: #6b7280; margin-bottom: 1px; }
.lienzo {
    background: rgba(0,0,0,0.25);
    border: 1px solid rgba(255,255,255,0.07);
    border-radius: 14px;
    margin: 8px 12px;
}
.lienzo .titulo { font-size: 18px; font-weight: 800; }
.lienzo .detalle { color: #8b93a3; }
.reciente {
    background: rgba(255,255,255,0.03);
    border: 1px solid rgba(255,255,255,0.07);
    border-radius: 10px;
    padding: 8px 14px;
    min-width: 420px;
}
.reciente .nombre { font-size: 12px; font-weight: 700; }
.reciente .info { color: #8b93a3; font-size: 10px; }
.seccion { font-size: 9.5px; font-weight: 800; letter-spacing: 1px; color: #8b93a3; margin-top: 18px; }
.estado { padding: 4px 12px; color: #8b93a3; font-size: 10px; border-top: 1px solid rgba(255,255,255,0.07); }
"#;

fn capsula() -> Caja {
    let c = Caja::new(Orientation::Horizontal, 2);
    c.add_css_class("capsula");
    c.set_valign(Align::Center);
    c
}

fn boton(texto: &str, ayuda: &str) -> Button {
    let b = Button::with_label(texto);
    b.set_tooltip_text(Some(ayuda));
    b
}

/// Un visor de la barra (tiempo, posición, BPM, métrica): valor grande y leyenda.
fn visor(valor: &str, leyenda: &str) -> Caja {
    let c = Caja::new(Orientation::Vertical, 0);
    c.add_css_class("visor");
    c.set_valign(Align::Center);
    let v = Label::new(Some(valor));
    v.add_css_class("valor");
    let l = Label::new(Some(leyenda));
    l.add_css_class("leyenda");
    c.append(&v);
    c.append(&l);
    c
}

fn barra_superior() -> Caja {
    let barra = Caja::new(Orientation::Horizontal, 8);
    barra.add_css_class("barra");

    // Logo.
    let logo = Caja::new(Orientation::Vertical, 0);
    logo.set_valign(Align::Center);
    let nombre = Label::new(Some("QUANTUM"));
    nombre.add_css_class("logo");
    let version = Label::new(Some(&format!("v{} · GTK", env!("CARGO_PKG_VERSION"))));
    version.add_css_class("version");
    version.set_halign(Align::Start);
    logo.append(&nombre);
    logo.append(&version);
    barra.append(&logo);

    // Vistas: Arreglo, Mixer y Master (solo una a la vez).
    let vistas = capsula();
    let arreglo = ToggleButton::with_label("Arreglo");
    arreglo.set_active(true);
    let mixer = ToggleButton::with_label("Mixer");
    mixer.set_group(Some(&arreglo));
    let master = ToggleButton::with_label("Master");
    master.set_group(Some(&arreglo));
    for b in [&arreglo, &mixer, &master] {
        vistas.append(b);
    }
    barra.append(&vistas);

    // Transporte.
    let transporte = capsula();
    transporte.append(&boton("⏮", "Ir al inicio (Inicio)"));
    transporte.append(&boton("■", "Detener"));
    let play = boton("▶", "Reproducir (Espacio)");
    play.add_css_class("play");
    transporte.append(&play);
    let grabar = boton("●", "Grabar en las pistas armadas (Ctrl+R)");
    grabar.add_css_class("grabar");
    transporte.append(&grabar);
    transporte.append(&boton("⏭", "Ir al final (Fin)"));
    transporte.append(&boton("⟲", "Loop (L)"));
    barra.append(&transporte);

    // Herramientas.
    let herramientas = capsula();
    for (t, a) in [("↖", "Puntero (V)"), ("✂", "Cuchilla (C)"), ("⌫", "Goma (E)"), ("🔇", "Silenciar regiones (U)"), ("✎", "Lápiz: automatización (P)")] {
        herramientas.append(&boton(t, a));
    }
    barra.append(&herramientas);

    barra.append(&visor("0:00.0", "TIEMPO"));
    barra.append(&visor("1.1.1", "POSICIÓN"));
    barra.append(&visor("120", "BPM"));
    barra.append(&visor("4/4", "MÉTRICA"));

    let espacio = Caja::new(Orientation::Horizontal, 0);
    espacio.set_hexpand(true);
    barra.append(&espacio);

    let paneles = capsula();
    for (t, a) in [("◧", "Inspector (I)"), ("⬓", "Panel inferior (D / X)"), ("◨", "Biblioteca (B)")] {
        paneles.append(&boton(t, a));
    }
    barra.append(&paneles);
    barra
}

fn construir(app: &Application) {
    // Barra de título y diálogos del sistema en oscuro, como el resto de QUANTUM.
    if let Some(ajustes) = gtk::Settings::default() {
        ajustes.set_gtk_application_prefer_dark_theme(true);
    }
    let proveedor = CssProvider::new();
    proveedor.load_from_string(TEMA);
    if let Some(pantalla) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&pantalla, &proveedor, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }

    let raiz = Caja::new(Orientation::Vertical, 0);
    raiz.append(&barra_superior());

    // Lugar del arreglo (etapa 2).
    let lienzo = Caja::new(Orientation::Vertical, 6);
    lienzo.add_css_class("lienzo");
    lienzo.set_vexpand(true);
    lienzo.set_valign(Align::Fill);
    let centro = Caja::new(Orientation::Vertical, 6);
    centro.set_valign(Align::Center);
    centro.set_vexpand(true);
    let titulo = Label::new(Some("QUANTUM en GTK 4"));
    titulo.add_css_class("titulo");
    let detalle = Label::new(Some("Esqueleto de la etapa 0: el arreglo, el mixer y los efectos llegan en las próximas etapas (docs/roadmap-gtk.md)."));
    detalle.add_css_class("detalle");
    centro.append(&titulo);
    centro.append(&detalle);
    // Canciones recientes (las lee el núcleo, igual que la interfaz de Slint).
    let fichas: Vec<nucleo::tipos::Ficha> = nucleo::proyecto::recientes().iter().filter_map(|d| nucleo::proyecto::ficha(d)).take(6).collect();
    if !fichas.is_empty() {
        let s = Label::new(Some("CANCIONES RECIENTES"));
        s.add_css_class("seccion");
        centro.append(&s);
        for f in &fichas {
            let fila = Caja::new(Orientation::Vertical, 2);
            fila.add_css_class("reciente");
            fila.set_halign(Align::Center);
            let n = Label::new(Some(&f.titulo));
            n.add_css_class("nombre");
            n.set_halign(Align::Start);
            let i = Label::new(Some(&format!("{} pistas · {} · guardada {}", f.pistas, f.tempo, f.guardado)));
            i.add_css_class("info");
            i.set_halign(Align::Start);
            fila.append(&n);
            fila.append(&i);
            centro.append(&fila);
        }
    }
    lienzo.append(&centro);
    raiz.append(&lienzo);

    let efectos = nucleo::efectos::catalogo(false).len();
    let estado = Label::new(Some(&format!("QUANTUM GTK · etapa 0 · núcleo compartido: {efectos} efectos de QUANTUM · {} canciones recientes", nucleo::proyecto::recientes().len())));
    estado.add_css_class("estado");
    estado.set_halign(Align::Start);
    raiz.append(&estado);

    let ventana = ApplicationWindow::builder().application(app).title("QUANTUM").default_width(1440).default_height(880).child(&raiz).build();
    ventana.add_css_class("quantum");
    ventana.present();
    capturar_si_se_pide(app, &ventana);
}

/// Modo captura: con `QUANTUM_CAPTURA=archivo.png` dibuja la ventana a un PNG y termina (para revisar
/// el diseño sin mirar la pantalla; sin pantalla, con `GDK_BACKEND=broadway`).
fn capturar_si_se_pide(app: &Application, ventana: &ApplicationWindow) {
    let Ok(ruta) = std::env::var("QUANTUM_CAPTURA") else { return };
    let (app, ventana) = (app.clone(), ventana.clone());
    glib::timeout_add_local_once(std::time::Duration::from_millis(800), move || {
        let (w, h) = (ventana.width() as f64, ventana.height() as f64);
        let pintable = gtk::WidgetPaintable::new(Some(&ventana));
        let snapshot = gtk::Snapshot::new();
        pintable.snapshot(&snapshot, w, h);
        match (snapshot.to_node(), ventana.native().and_then(|n| n.renderer())) {
            (Some(nodo), Some(r)) => {
                let textura = r.render_texture(&nodo, None);
                match textura.save_to_png(&ruta) {
                    Ok(()) => println!("Captura guardada en {ruta}"),
                    Err(e) => eprintln!("No se pudo guardar la captura: {e}"),
                }
            }
            _ => eprintln!("No se pudo dibujar la ventana para la captura"),
        }
        app.quit();
    });
}

fn main() -> glib::ExitCode {
    // La captura corre siempre aparte (si no, GTK le pasa el pedido a la ventana ya abierta).
    let flags = if std::env::var_os("QUANTUM_CAPTURA").is_some() { gtk::gio::ApplicationFlags::NON_UNIQUE } else { gtk::gio::ApplicationFlags::empty() };
    let app = Application::builder().application_id(ID).flags(flags).build();
    app.connect_activate(construir);
    app.run()
}
