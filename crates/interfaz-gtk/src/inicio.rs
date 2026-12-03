//! Página de inicio en pestañas: Canciones (recientes y una nueva con sus metadatos), Proyectos
//! (discos: una carpeta con `proyecto.json` y sus canciones adentro), Audio y MIDI.
use crate::App;
use gtk::prelude::*;
use gtk::{Align, Box as Caja, Button, Label, Orientation};
use std::{path::PathBuf, rc::Rc};

fn titulo_seccion(t: &str) -> Label {
    let l = Label::new(Some(t));
    l.add_css_class("leyenda");
    l.set_halign(Align::Start);
    l
}

/// Una carpeta libre «Nombre», «Nombre 2»… dentro de `raiz`.
fn libre_en(raiz: &std::path::Path, nombre: &str) -> PathBuf {
    let limpio: String = nombre.trim().chars().map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let limpio = if limpio.is_empty() { "Sin título".to_string() } else { limpio };
    let mut dir = raiz.join(&limpio);
    let mut k = 2;
    while dir.exists() {
        dir = raiz.join(format!("{limpio} {k}"));
        k += 1;
    }
    dir
}

/// Los proyectos (discos) de la carpeta de proyectos: nombre, carpeta y sus canciones.
fn proyectos() -> Vec<(String, PathBuf, Vec<nucleo::tipos::Ficha>)> {
    let raiz = nucleo::proyecto::Ajustes::cargar().carpeta_proyectos();
    let Ok(lectura) = std::fs::read_dir(&raiz) else { return vec![] };
    let mut v: Vec<_> = lectura
        .flatten()
        .map(|e| e.path())
        .filter_map(|d| {
            let c = project::Collection::load(&d)?;
            let nombre = if c.name.is_empty() { d.file_name()?.to_string_lossy().to_string() } else { c.name };
            let mut canciones: Vec<nucleo::tipos::Ficha> = std::fs::read_dir(&d).ok()?.flatten().map(|e| e.path()).filter(|s| project::existe(s)).filter_map(|s| nucleo::proyecto::ficha(&s)).collect();
            canciones.sort_by(|a, b| a.titulo.cmp(&b.titulo));
            Some((nombre, d, canciones))
        })
        .collect();
    v.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    v
}

fn fila_formulario(rejilla: &gtk::Grid, fila: i32, etiqueta: &str, w: &impl IsA<gtk::Widget>) {
    let l = Label::new(Some(etiqueta));
    l.set_halign(Align::End);
    l.add_css_class("info");
    rejilla.attach(&l, 0, fila, 1, 1);
    w.set_hexpand(true);
    rejilla.attach(w, 1, fila, 1, 1);
}

pub fn pagina(e: &Rc<App>, recientes: &Caja, titulo: &Label, detalle: &Label) -> Caja {
    let raiz = Caja::new(Orientation::Vertical, 0);
    raiz.add_css_class("inicio");
    let pila = gtk::Stack::new();
    pila.set_transition_type(gtk::StackTransitionType::Crossfade);
    pila.set_vexpand(true);
    let pestanas = gtk::StackSwitcher::new();
    pestanas.set_stack(Some(&pila));
    pestanas.add_css_class("pestanas");
    pestanas.set_halign(Align::Center);
    // Todo centrado en la ventana: el título, las pestañas y, debajo, el contenido en una columna
    // de ancho fijo al medio.
    let cabecera = Caja::new(Orientation::Vertical, 6);
    cabecera.add_css_class("inicio-cabecera");
    titulo.set_halign(Align::Center);
    detalle.set_halign(Align::Center);
    cabecera.append(titulo);
    cabecera.append(detalle);
    cabecera.append(&pestanas);
    raiz.append(&cabecera);
    let medio = Caja::new(Orientation::Vertical, 0);
    medio.set_halign(Align::Center);
    medio.set_vexpand(true);
    medio.set_size_request(980, -1);
    medio.set_margin_top(10);
    medio.set_margin_bottom(14);
    medio.append(&pila);
    raiz.append(&medio);

    // ── Canciones: recientes a la izquierda; una nueva con sus metadatos a la derecha ──
    let canciones = Caja::new(Orientation::Horizontal, 0);
    let izq = Caja::new(Orientation::Vertical, 4);
    izq.add_css_class("columna");
    izq.set_hexpand(true);
    izq.append(&titulo_seccion("CANCIONES RECIENTES"));
    let desplazar = gtk::ScrolledWindow::new();
    desplazar.set_vexpand(true);
    desplazar.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    recientes.set_valign(Align::Start);
    recientes.set_halign(Align::Fill);
    desplazar.set_child(Some(recientes));
    izq.append(&desplazar);
    canciones.append(&izq);
    let der = Caja::new(Orientation::Vertical, 8);
    der.add_css_class("columna");
    der.add_css_class("columna-derecha");
    der.set_size_request(560, -1);
    der.append(&titulo_seccion("NUEVA CANCIÓN"));
    let rejilla = gtk::Grid::new();
    rejilla.set_row_spacing(5);
    rejilla.set_column_spacing(8);
    let entrada = |t: &str| {
        let x = gtk::Entry::new();
        x.set_placeholder_text(Some(t));
        x
    };
    let (f_titulo, f_artista, f_compositor, f_productor, f_anio, f_genero, f_notas) =
        (entrada("Canción nueva"), entrada(""), entrada(""), entrada(""), entrada(""), entrada(""), entrada(""));
    let lista_proy: Vec<(String, PathBuf, Vec<nucleo::tipos::Ficha>)> = proyectos();
    let mut nombres_proy = vec!["Sin proyecto (canción suelta)".to_string()];
    nombres_proy.extend(lista_proy.iter().map(|p| p.0.clone()));
    let f_proyecto = gtk::DropDown::from_strings(&nombres_proy.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let f_tempo = gtk::SpinButton::with_range(20.0, 300.0, 1.0);
    f_tempo.set_value(120.0);
    const METRICAS: [&str; 6] = ["4/4", "3/4", "2/4", "6/8", "5/4", "7/8"];
    let f_metrica = gtk::DropDown::from_strings(&METRICAS);
    // Dos columnas: cada fila con dos campos; las notas, a lo ancho.
    let pares: [(&str, &gtk::Widget, &str, &gtk::Widget); 5] = [
        ("Título", f_titulo.upcast_ref(), "Artista", f_artista.upcast_ref()),
        ("Proyecto", f_proyecto.upcast_ref(), "Género", f_genero.upcast_ref()),
        ("Compositor", f_compositor.upcast_ref(), "Productor", f_productor.upcast_ref()),
        ("Tempo", f_tempo.upcast_ref(), "Métrica", f_metrica.upcast_ref()),
        ("Año", f_anio.upcast_ref(), "Notas", f_notas.upcast_ref()),
    ];
    for (k, (t1, w1, t2, w2)) in pares.into_iter().enumerate() {
        for (col, (t, w)) in [(t1, w1), (t2, w2)].into_iter().enumerate() {
            let l = Label::new(Some(t));
            l.set_halign(Align::End);
            l.add_css_class("info");
            rejilla.attach(&l, col as i32 * 2, k as i32, 1, 1);
            w.set_hexpand(true);
            rejilla.attach(w, col as i32 * 2 + 1, k as i32, 1, 1);
        }
    }
    der.append(&rejilla);
    let aviso = Label::new(None);
    aviso.add_css_class("info");
    aviso.set_wrap(true);
    aviso.set_halign(Align::Start);
    let crear = Button::with_label("Crear y abrir");
    crear.add_css_class("primario");
    crear.set_halign(Align::End);
    der.append(&crear);
    der.append(&aviso);
    canciones.append(&der);
    {
        let (e, aviso) = (e.clone(), aviso.clone());
        let proy_dirs: Vec<PathBuf> = lista_proy.iter().map(|p| p.1.clone()).collect();
        let (ft, fa, fc, fp, fy, fg, fn_, fpr, fte, fme) = (f_titulo.clone(), f_artista.clone(), f_compositor.clone(), f_productor.clone(), f_anio.clone(), f_genero.clone(), f_notas.clone(), f_proyecto.clone(), f_tempo.clone(), f_metrica.clone());
        crear.connect_clicked(move |_| {
            let titulo = if ft.text().trim().is_empty() { "Canción nueva".to_string() } else { ft.text().trim().to_string() };
            let raiz = match fpr.selected() as usize {
                0 => nucleo::proyecto::Ajustes::cargar().carpeta_proyectos(),
                k => proy_dirs.get(k - 1).cloned().unwrap_or_else(|| nucleo::proyecto::Ajustes::cargar().carpeta_proyectos()),
            };
            let dir = libre_en(&raiz, &titulo);
            let (n, d) = METRICAS[fme.selected() as usize].split_once('/').map(|(n, d)| (n.parse().unwrap_or(4), d.parse().unwrap_or(4))).unwrap_or((4, 4));
            let mut p = project::Project { bpm: fte.value() as f32, signature: (n, d), ..Default::default() };
            p.meta.title = titulo.clone();
            (p.meta.artist, p.meta.composer, p.meta.producer, p.meta.year, p.meta.genre, p.meta.notes) = (fa.text().into(), fc.text().into(), fp.text().into(), fy.text().into(), fg.text().into(), fn_.text().into());
            if let Some(a) = fpr.selected_item().and_downcast::<gtk::StringObject>().filter(|_| fpr.selected() > 0) {
                p.meta.album = a.string().to_string();
            }
            match std::fs::create_dir_all(&dir).map_err(|x| x.to_string()).and_then(|_| p.save(&dir).map_err(|x| format!("{x:#}"))) {
                Ok(()) => {
                    aviso.set_text(&format!("«{titulo}» creada en {}", dir.display()));
                    e.abrir(dir);
                }
                Err(err) => aviso.set_text(&format!("No se pudo crear la canción: {err}")),
            }
        });
    }
    // Enter en cualquier campo de texto crea la canción, igual que el botón.
    for f in [&f_titulo, &f_artista, &f_compositor, &f_productor, &f_anio, &f_genero, &f_notas] {
        let crear = crear.clone();
        f.connect_activate(move |_| crear.emit_clicked());
    }
    pila.add_titled(&canciones, Some("canciones"), "Canciones");

    // ── Proyectos: discos con sus canciones ──
    let proy = Caja::new(Orientation::Vertical, 6);
    proy.add_css_class("columna");
    let nuevo = Caja::new(Orientation::Horizontal, 8);
    let nombre_nuevo = gtk::Entry::new();
    nombre_nuevo.set_placeholder_text(Some("Nombre del proyecto (disco, EP…)"));
    nombre_nuevo.set_hexpand(true);
    let crear_proy = Button::with_label("Crear proyecto");
    crear_proy.add_css_class("primario");
    nuevo.append(&nombre_nuevo);
    nuevo.append(&crear_proy);
    proy.append(&titulo_seccion("NUEVO PROYECTO"));
    proy.append(&nuevo);
    proy.append(&titulo_seccion("PROYECTOS"));
    let lista_p = Caja::new(Orientation::Vertical, 6);
    let desplazar_p = gtk::ScrolledWindow::new();
    desplazar_p.set_vexpand(true);
    desplazar_p.set_child(Some(&lista_p));
    proy.append(&desplazar_p);
    let llenar: Rc<dyn Fn()> = {
        let (lista_p, e) = (lista_p.clone(), e.clone());
        Rc::new(move || {
            while let Some(h) = lista_p.first_child() {
                lista_p.remove(&h);
            }
            let todos = proyectos();
            if todos.is_empty() {
                let l = Label::new(Some("Todavía no hay proyectos. Un proyecto junta varias canciones (un disco, un EP): créalo arriba y elígelo al crear una canción."));
                l.add_css_class("info");
                l.set_wrap(true);
                lista_p.append(&l);
            }
            for (nombre, _, canciones) in todos {
                let grupo = Caja::new(Orientation::Vertical, 2);
                grupo.add_css_class("grupo-proyecto");
                let t = Label::new(Some(&format!("{nombre}  ·  {} {}", canciones.len(), if canciones.len() == 1 { "canción" } else { "canciones" })));
                t.add_css_class("nombre");
                t.set_halign(Align::Start);
                grupo.append(&t);
                for f in canciones {
                    let b = Button::with_label(&format!("{}   —   {} pistas · {}", f.titulo, f.pistas, f.tempo));
                    b.add_css_class("fila-cancion");
                    b.set_halign(Align::Fill);
                    let (e, ruta) = (e.clone(), PathBuf::from(&f.ruta));
                    b.connect_clicked(move |_| e.abrir(ruta.clone()));
                    grupo.append(&b);
                }
                lista_p.append(&grupo);
            }
        })
    };
    llenar();
    {
        let (llenar, nombre_nuevo) = (llenar.clone(), nombre_nuevo.clone());
        crear_proy.connect_clicked(move |_| {
            let nombre = nombre_nuevo.text().trim().to_string();
            if nombre.is_empty() {
                return;
            }
            let dir = libre_en(&nucleo::proyecto::Ajustes::cargar().carpeta_proyectos(), &nombre);
            let c = project::Collection { name: nombre, ..Default::default() };
            if c.save(&dir).is_ok() {
                nombre_nuevo.set_text("");
                llenar();
            }
        });
    }
    {
        let crear_proy = crear_proy.clone();
        nombre_nuevo.connect_activate(move |_| crear_proy.emit_clicked());
    }
    pila.add_titled(&proy, Some("proyectos"), "Proyectos");

    // ── Audio: dispositivos, frecuencia y búfer ──
    let audio = Caja::new(Orientation::Vertical, 8);
    audio.set_size_request(560, -1);
    audio.set_halign(Align::Start);
    audio.add_css_class("columna");
    audio.append(&titulo_seccion("CONFIGURACIÓN DE AUDIO"));
    let ajustes = nucleo::proyecto::Ajustes::cargar();
    let dispositivos = engine::audio_devices();
    let lista_de = |entrada: bool, actual: &str| {
        let mut ids = vec![String::new()];
        let mut nombres = vec![if entrada { "Por defecto del sistema".to_string() } else { "Por defecto del sistema".to_string() }];
        for d in dispositivos.iter().filter(|d| d.input == entrada) {
            ids.push(d.id.clone());
            nombres.push(format!("{} · {}", d.kind, d.name));
        }
        if entrada {
            ids.push("-".into());
            nombres.push("Ninguna (sin grabar)".into());
        }
        let dd = gtk::DropDown::from_strings(&nombres.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        dd.set_selected(ids.iter().position(|i| i == actual).unwrap_or(0) as u32);
        (dd, ids)
    };
    let (d_salida, ids_salida) = lista_de(false, &ajustes.salida);
    let (d_entrada, ids_entrada) = lista_de(true, &ajustes.entrada);
    const FRECUENCIAS: [u32; 5] = [0, 44_100, 48_000, 88_200, 96_000];
    let d_frec = gtk::DropDown::from_strings(&["La del dispositivo", "44,1 kHz", "48 kHz", "88,2 kHz", "96 kHz"]);
    d_frec.set_selected(FRECUENCIAS.iter().position(|&f| f == ajustes.frecuencia).unwrap_or(0) as u32);
    const BUFERES: [u32; 7] = [0, 64, 128, 256, 512, 1024, 2048];
    let d_bufer = gtk::DropDown::from_strings(&["El del sistema", "64 (1,3 ms)", "128 (2,7 ms)", "256 (5,3 ms)", "512 (10,7 ms)", "1024 (21 ms)", "2048 (43 ms)"]);
    d_bufer.set_selected(BUFERES.iter().position(|&b| b == ajustes.bufer).unwrap_or(0) as u32);
    // Motor de audio (Linux): automático (PipeWire nativo si se compiló con él y está en marcha,
    // si no ALSA) o siempre ALSA.
    let motores: Vec<(&str, String)> = if cfg!(target_os = "linux") {
        vec![
            ("", if engine::PIPEWIRE_NATIVO { "Automático (PipeWire si está en marcha)".into() } else { "Automático (ALSA)".to_string() }),
            ("alsa", "ALSA (a través de PipeWire si está)".into()),
        ]
    } else {
        vec![("", "El del sistema".into())]
    };
    let d_motor = gtk::DropDown::from_strings(&motores.iter().map(|m| m.1.as_str()).collect::<Vec<_>>());
    d_motor.set_selected(motores.iter().position(|m| m.0 == ajustes.sistema).unwrap_or(0) as u32);
    d_motor.set_tooltip_text(Some("Por dónde sale y entra el audio. PipeWire nativo da la latencia elegida; ALSA es lo más compatible"));
    let rej_a = gtk::Grid::new();
    rej_a.set_row_spacing(5);
    rej_a.set_column_spacing(8);
    fila_formulario(&rej_a, 0, "Motor de audio", &d_motor);
    fila_formulario(&rej_a, 1, "Salida", &d_salida);
    fila_formulario(&rej_a, 2, "Entrada", &d_entrada);
    fila_formulario(&rej_a, 3, "Frecuencia", &d_frec);
    fila_formulario(&rej_a, 4, "Búfer (latencia)", &d_bufer);
    audio.append(&rej_a);
    let ahora = Label::new(Some(&match &e.motor {
        Some(m) => format!("Ahora: {} · {:.1} kHz · bloques de {} muestras", m.motor.sistema, m.motor.sample_rate as f32 / 1000.0, m.motor.bloque.load(std::sync::atomic::Ordering::Relaxed)),
        None => "Sin audio: revisa la salida elegida".into(),
    }));
    ahora.add_css_class("info");
    ahora.set_halign(Align::Start);
    audio.append(&ahora);
    let guardar_a = Button::with_label("Guardar configuración de audio");
    guardar_a.add_css_class("primario");
    let reiniciar = Button::with_label("Guardar y reiniciar QUANTUM");
    reiniciar.add_css_class("primario");
    reiniciar.set_tooltip_text(Some("Guarda la configuración y vuelve a abrir QUANTUM con la misma canción, ya con el audio nuevo"));
    let botones_a = Caja::new(Orientation::Horizontal, 8);
    botones_a.append(&guardar_a);
    botones_a.append(&reiniciar);
    let aviso_a = Label::new(None);
    aviso_a.add_css_class("info");
    aviso_a.set_halign(Align::Start);
    audio.append(&botones_a);
    audio.append(&aviso_a);
    let guardar_config = Rc::new(move || {
        let mut a = nucleo::proyecto::Ajustes::cargar();
        a.sistema = motores.get(d_motor.selected() as usize).map(|m| m.0.to_string()).unwrap_or_default();
        a.salida = ids_salida.get(d_salida.selected() as usize).cloned().unwrap_or_default();
        a.entrada = ids_entrada.get(d_entrada.selected() as usize).cloned().unwrap_or_default();
        a.frecuencia = FRECUENCIAS[d_frec.selected() as usize];
        a.bufer = BUFERES[d_bufer.selected() as usize];
        a.guardar();
    });
    {
        let (g, aviso_a) = (guardar_config.clone(), aviso_a.clone());
        guardar_a.connect_clicked(move |_| {
            g();
            aviso_a.set_text("Guardada: se aplica al reiniciar QUANTUM (también la usa la versión de siempre).");
        });
    }
    {
        let (g, e) = (guardar_config.clone(), e.clone());
        reiniciar.connect_clicked(move |_| {
            g();
            e.reiniciar();
        });
    }
    pila.add_titled(&audio, Some("audio"), "Audio");

    // ── MIDI: teclados y controladores ──
    let midi = Caja::new(Orientation::Vertical, 6);
    midi.add_css_class("columna");
    midi.append(&titulo_seccion("TECLADOS Y CONTROLADORES MIDI"));
    let lista_m = Caja::new(Orientation::Vertical, 4);
    midi.append(&lista_m);
    let buscar = Button::with_label("Volver a buscar y conectar");
    buscar.add_css_class("primario");
    buscar.set_halign(Align::Start);
    midi.append(&buscar);
    let nota = Label::new(Some("Los teclados conectados tocan las pistas de instrumento. La luz MIDI de la barra de abajo se enciende cuando llega una nota o una perilla."));
    nota.add_css_class("info");
    nota.set_wrap(true);
    nota.set_halign(Align::Start);
    midi.append(&nota);
    let mostrar_midi: Rc<dyn Fn()> = {
        let (lista_m, e) = (lista_m.clone(), e.clone());
        Rc::new(move || {
            while let Some(h) = lista_m.first_child() {
                lista_m.remove(&h);
            }
            let conectados = e.midi_nombres.borrow().clone();
            let puertos = engine::midi_ports();
            if puertos.is_empty() {
                let l = Label::new(Some("No hay teclados MIDI conectados."));
                l.add_css_class("info");
                l.set_halign(Align::Start);
                lista_m.append(&l);
            }
            for p in puertos {
                let conectado = conectados.iter().any(|c| c == &p);
                let l = Label::new(Some(&format!("{}  {p}", if conectado { "●" } else { "○" })));
                l.add_css_class(if conectado { "nombre" } else { "info" });
                l.set_halign(Align::Start);
                lista_m.append(&l);
            }
        })
    };
    mostrar_midi();
    {
        let (e, mostrar_midi) = (e.clone(), mostrar_midi.clone());
        buscar.connect_clicked(move |_| {
            e.conectar_midi();
            mostrar_midi();
        });
    }
    pila.add_titled(&midi, Some("midi"), "MIDI");
    raiz
}
