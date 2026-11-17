//! Modo captura: con `QUANTUM_CAPTURA=archivo.png` la interfaz se dibuja una vez con el renderizador
//! por software de Slint, se guarda como imagen y el programa termina. Sirve para revisar el diseño
//! sin abrir la ventana (por ejemplo, desde un script o en una máquina sin pantalla).
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{Platform, WindowAdapter};
use std::rc::Rc;

/// Tamaño de la captura (píxeles lógicos = físicos, escala 1).
pub const ANCHO: u32 = 1440;
pub const ALTO: u32 = 880;

struct Plataforma {
    ventana: Rc<MinimalSoftwareWindow>,
}

impl Platform for Plataforma {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.ventana.clone())
    }
}

/// Instala la plataforma de captura. Llamar antes de crear la ventana.
pub fn instalar() -> Rc<MinimalSoftwareWindow> {
    let ventana = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    ventana.set_size(slint::PhysicalSize::new(ANCHO, ALTO));
    slint::platform::set_platform(Box::new(Plataforma {
        ventana: ventana.clone(),
    }))
    .expect("no se pudo instalar la plataforma de captura");
    ventana
}

/// Dibuja la ventana y la guarda en `ruta` como PNG.
pub fn guardar(ventana: &MinimalSoftwareWindow, ruta: &str) -> Result<(), String> {
    slint::platform::update_timers_and_animations();
    let mut buffer = vec![PremultipliedRgbaColor::default(); (ANCHO * ALTO) as usize];
    ventana.request_redraw();
    ventana.draw_if_needed(|r| {
        r.render(&mut buffer, ANCHO as usize);
    });
    let mut img = image::RgbaImage::new(ANCHO, ALTO);
    for (p, c) in img.pixels_mut().zip(&buffer) {
        // Desmultiplicar el alfa (el fondo de la ventana es opaco, así que alfa ≈ 255).
        let a = c.alpha.max(1) as u32;
        let des = |v: u8| ((v as u32 * 255 + a / 2) / a).min(255) as u8;
        *p = image::Rgba([des(c.red), des(c.green), des(c.blue), 255]);
    }
    img.save(ruta).map_err(|e| e.to_string())
}
