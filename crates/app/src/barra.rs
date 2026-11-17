//! Barra superior única: a la izquierda el logo, el menú y la canción; al centro el transporte y el
//! tiempo; a la derecha los paneles, la rejilla, las herramientas, deshacer y el medidor del master.
//! Lo que no entra en el ancho de la ventana pasa al botón ⋯, en el mismo orden.
use crate::{chrome::REJILLAS, *};
use egui::{Painter, Rect, Stroke, vec2};

/// Partes de la barra que pueden esconderse en ⋯.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Parte {
    Vistas,
    Inicio,
    Transporte,
    Tiempo,
    Paneles,
    Rejilla,
    Herramientas,
    Deshacer,
    Master,
}

const IZQUIERDA: [Parte; 1] = [Parte::Vistas];
const CENTRO: [Parte; 2] = [Parte::Transporte, Parte::Tiempo];
const DERECHA: [Parte; 6] = [Parte::Paneles, Parte::Rejilla, Parte::Herramientas, Parte::Deshacer, Parte::Master, Parte::Inicio];
/// Orden en que se esconden cuando falta ancho (el primero, primero). El transporte nunca.
const ESCONDER: [Parte; 8] = [Parte::Inicio, Parte::Deshacer, Parte::Rejilla, Parte::Herramientas, Parte::Vistas, Parte::Paneles, Parte::Master, Parte::Tiempo];
/// Índice en `bar_widths` del ancho fijo de la izquierda (logo, menú y canción).
const FIJO: usize = BASE + 15;
/// Las medidas de cada parte se guardan en `bar_widths` a partir de este índice.
const BASE: usize = 8;
/// Alto de la barra.
pub const ALTO: f32 = 50.0;

fn indice(p: Parte) -> usize {
    BASE + p as usize
}

fn draw_menu(p: &Painter, r: Rect, c: Color32) {
    let s = Stroke::new(1.6, c);
    for k in -1..=1 {
        let y = r.center().y + k as f32 * 4.5;
        p.line_segment([egui::pos2(r.center().x - 6.5, y), egui::pos2(r.center().x + 6.5, y)], s);
    }
}

fn draw_mas(p: &Painter, r: Rect, c: Color32) {
    for k in -1..=1 {
        p.circle_filled(r.center() + vec2(k as f32 * 5.0, 0.0), 1.6, c);
    }
}

impl App {
    /// La barra superior entera.
    pub fn barra_superior(&mut self, ui: &mut egui::Ui) {
        if self.bar_widths.len() < BASE + 16 {
            self.bar_widths.resize(BASE + 16, 0.0);
        }
        let fila = ui.max_rect();
        // Izquierda: logo, menú (o barra de menús) y la canción con lo seleccionado.
        let mut izq = ui.new_child(egui::UiBuilder::new().max_rect(fila).layout(egui::Layout::left_to_right(egui::Align::Center)));
        izq.spacing_mut().item_spacing.x = 8.0;
        izq.add(welcome::logo(22.0)).on_hover_text(format!("QUANTUM v{}", welcome::VERSION));
        if self.config.ver_menus {
            self.menu_bar(&mut izq);
        } else {
            let r = widgets::icon_button(&mut izq, false, draw_menu).on_hover_text(tr("Menú"));
            egui::Popup::menu(&r).show(|ui| {
                widgets::menu_style(ui);
                self.menus(ui);
            });
        }
        self.boton_cancion(&mut izq);
        let fijo = izq.min_rect().width() + 16.0;
        if (self.bar_widths[FIJO] - fijo).abs() > 1.0 {
            self.bar_widths[FIJO] = fijo;
        }

        // Qué partes entran: se esconden en orden hasta que el resto quepa (con el botón ⋯).
        let ancho_de = |app: &Self, p: Parte| app.bar_widths[indice(p)] + 10.0;
        let total = |app: &Self, ocultas: &[Parte]| IZQUIERDA.iter().chain(&CENTRO).chain(&DERECHA).filter(|p| !ocultas.contains(p)).map(|&p| ancho_de(app, p)).sum::<f32>();
        let disponible = fila.width() - fijo - 40.0;
        let mut ocultas: Vec<Parte> = Vec::new();
        for p in ESCONDER {
            if total(self, &ocultas) <= disponible {
                break;
            }
            ocultas.push(p);
        }
        for &p in IZQUIERDA.iter().filter(|p| !ocultas.contains(p)) {
            self.medir(&mut izq, p);
        }
        let w_izq = izq.min_rect().width() + 16.0;

        // Derecha: de derecha a izquierda, con ⋯ al final si hay algo escondido.
        let mut der = ui.new_child(egui::UiBuilder::new().max_rect(fila).layout(egui::Layout::right_to_left(egui::Align::Center)));
        der.spacing_mut().item_spacing.x = 10.0;
        if !ocultas.is_empty() {
            let r = widgets::icon_button(&mut der, false, draw_mas).on_hover_text(tr("Más controles"));
            egui::Popup::menu(&r).show(|ui| {
                widgets::menu_style(ui);
                for &p in ESCONDER.iter().rev().filter(|p| ocultas.contains(p)) {
                    ui.horizontal(|ui| self.parte(ui, p));
                }
            });
        }
        for &p in DERECHA.iter().rev().filter(|p| !ocultas.contains(p)) {
            self.medir(&mut der, p);
        }
        let w_der = der.min_rect().width();

        // Centro: centrado en la ventana si entra; si no, pegado a la izquierda.
        let ancho_centro: f32 = CENTRO.iter().filter(|p| !ocultas.contains(p)).map(|&p| ancho_de(self, p)).sum();
        let minimo = fila.left() + w_izq;
        let x = (fila.center().x - ancho_centro / 2.0).max(minimo).min((fila.right() - w_der - 12.0 - ancho_centro).max(minimo));
        let caja = Rect::from_min_max(egui::pos2(x, fila.top()), fila.max);
        let mut centro = ui.new_child(egui::UiBuilder::new().max_rect(caja).layout(egui::Layout::left_to_right(egui::Align::Center)));
        centro.spacing_mut().item_spacing.x = 10.0;
        for &p in CENTRO.iter().filter(|p| !ocultas.contains(p)) {
            self.medir(&mut centro, p);
        }
    }

    /// Dibuja una parte y recuerda su ancho (para decidir qué entra en el próximo cuadro).
    fn medir(&mut self, ui: &mut egui::Ui, p: Parte) {
        let r = ui.scope(|ui| self.parte(ui, p)).response;
        let w = r.rect.width();
        if (self.bar_widths[indice(p)] - w).abs() > 1.0 {
            self.bar_widths[indice(p)] = w;
            ui.ctx().request_discard("medir la barra superior");
        }
    }

    fn parte(&mut self, ui: &mut egui::Ui, p: Parte) {
        let atajo = |app: &Self, texto: &str, c: keys::Cmd| {
            let k = app.key_for(c);
            if k.is_empty() { tr(texto).to_string() } else { format!("{} ({k})", tr(texto)) }
        };
        match p {
            Parte::Vistas => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    self.bar_group(ui, "views");
                });
            }
            Parte::Inicio => self.boton_inicio(ui),
            Parte::Transporte => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 30.0;
                    widgets::grupo(ui, |ui| self.transport_box(ui));
                });
            }
            Parte::Tiempo => {
                ui.horizontal(|ui| self.lcd_box(ui));
            }
            Parte::Paneles => {
                widgets::grupo(ui, |ui| {
                    if widgets::chip(ui, self.show_lib, widgets::draw_biblioteca, "", ACCENT()).on_hover_text(atajo(self, "Biblioteca", keys::Cmd::Library)).clicked() {
                        self.show_lib = !self.show_lib;
                    }
                    if widgets::chip(ui, self.show_inspector, widgets::draw_inspector, "", ACCENT()).on_hover_text(atajo(self, "Inspector", keys::Cmd::Inspector)).clicked() {
                        self.show_inspector = !self.show_inspector;
                    }
                    if widgets::chip(ui, self.ver_escenario, widgets::draw_escenario, "", ACCENT()).on_hover_text(tr("Escenario de clips: lanza regiones y escenas en bucle")).clicked() {
                        self.ver_escenario = !self.ver_escenario;
                    }
                    if widgets::chip(ui, self.show_mixer, widgets::draw_editor, "", ACCENT()).on_hover_text(tr("Panel inferior: mixer, efectos, piano roll y editores (X)")).clicked() {
                        self.show_mixer = !self.show_mixer;
                    }
                });
            }
            Parte::Rejilla => {
                widgets::grupo(ui, |ui| {
                    if widgets::chip(ui, self.snap, widgets::draw_iman, "", ACCENT()).on_hover_text(atajo(self, "Ajustar a la rejilla de tiempos", keys::Cmd::Snap)).clicked() {
                        self.snap = !self.snap;
                    }
                    let actual = REJILLAS.get(self.rejilla).map_or("1/4", |r| r.0);
                    egui::ComboBox::from_id_salt("rejilla").width(62.0).selected_text(tr(actual)).show_ui(ui, |ui| {
                        widgets::menu_style(ui);
                        for (k, (nombre, _)) in REJILLAS.iter().enumerate() {
                            if ui.selectable_label(self.rejilla == k, tr(nombre)).clicked() {
                                (self.rejilla, self.snap) = (k, true);
                            }
                        }
                    })
                    .response
                    .on_hover_text(tr("Rejilla: a qué se ajustan las regiones, las marcas y el loop"));
                });
            }
            Parte::Herramientas => {
                widgets::grupo(ui, |ui| {
                    type Draw = fn(&Painter, Rect, Color32);
                    let tools: [(Tool, Draw, &str, keys::Cmd); 4] = [
                        (Tool::Select, widgets::draw_pointer, "Puntero", keys::Cmd::Select),
                        (Tool::Pencil, widgets::draw_pencil, "Lápiz", keys::Cmd::Pencil),
                        (Tool::Blade, widgets::draw_scissors, "Cuchilla", keys::Cmd::Blade),
                        (Tool::Ganancia, widgets::draw_ganancia, "Ganancia", keys::Cmd::Ganancia),
                    ];
                    for (tool, draw, nombre, cmd) in tools {
                        if widgets::chip(ui, self.tool == tool, draw, "", ACCENT()).on_hover_text(atajo(self, nombre, cmd)).clicked() {
                            self.set_tool(tool);
                        }
                    }
                    if widgets::chip(ui, self.show_auto, widgets::draw_automatizacion, "", ACCENT()).on_hover_text(atajo(self, "Automatización", keys::Cmd::Automation)).clicked() {
                        self.show_auto = !self.show_auto;
                    }
                    if widgets::chip(ui, false, widgets::draw_importar, "", ACCENT()).on_hover_text(atajo(self, "Importar audio", keys::Cmd::Import)).clicked() {
                        self.run(keys::Cmd::Import);
                    }
                });
            }
            Parte::Deshacer => {
                widgets::grupo(ui, |ui| {
                    let (hay_deshacer, hay_rehacer) = (!self.undo.is_empty(), !self.redo.is_empty());
                    if ui.add_enabled_ui(hay_deshacer, |ui| widgets::chip(ui, false, widgets::draw_deshacer, "", ACCENT())).inner.on_hover_text(atajo(self, "Deshacer", keys::Cmd::Undo)).clicked() {
                        self.undo();
                    }
                    if ui.add_enabled_ui(hay_rehacer, |ui| widgets::chip(ui, false, widgets::draw_rehacer, "", ACCENT())).inner.on_hover_text(atajo(self, "Rehacer", keys::Cmd::Redo)).clicked() {
                        self.redo();
                    }
                });
            }
            Parte::Master => self.medidor_master(ui),
        }
    }
}
