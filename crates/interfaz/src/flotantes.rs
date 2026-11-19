//! Plugins en su propia ventana del sistema: la misma tarjeta que en la cadena, a tamaño completo, en
//! una ventana que se puede llevar fuera del DAW o a otra pantalla. Cada ventana trabaja sobre su
//! efecto (no sobre la pista elegida), así sigue funcionando aunque se elija otra pista.
use crate::{Estado, Ventana, VentanaPlugin, conservar_perillas, efectos, presets};
use engine::Fx;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, sync::Arc, sync::atomic::Ordering::Relaxed};

impl Estado {
    /// Nombre de la cadena donde está el efecto: la pista, «Master» o «Masterización».
    fn cadena_de(&self, f: &Arc<Fx>) -> String {
        let en = |v: &[Arc<Fx>]| v.iter().any(|g| Arc::ptr_eq(g, f));
        if let Some(p) = self.pistas.iter().find(|p| en(&p.fx)) {
            return p.nombre.clone();
        }
        if en(&self.master_fx) { "Master".into() } else if en(&self.master_cadena) { "Masterización".into() } else { String::new() }
    }

    /// Pone al día la ventana del efecto y su tarjeta en la cadena (si se está viendo).
    fn refrescar_flotante(&self, f: &Arc<Fx>) {
        if let Some((_, v)) = self.flotantes.iter().find(|(g, _)| Arc::ptr_eq(g, f)) {
            let mut nuevo = self.vista_de(f);
            conservar_perillas(v.get_dispositivo(), &mut nuevo);
            v.set_dispositivo(nuevo);
        }
        if let Some(d) = self.fx_elegidos().iter().position(|g| Arc::ptr_eq(g, f)) {
            self.refrescar_dispositivo(d);
        }
    }

    /// Medidores y visores en vivo de las ventanas abiertas (en el temporizador).
    pub fn flotantes_vivo(&self) {
        for (f, v) in &self.flotantes {
            let mut d = v.get_dispositivo();
            let mut cambio = efectos::vivo(f, &mut d);
            let r = efectos::reduccion(f);
            if (d.reduccion - r).abs() > 0.05 {
                d.reduccion = r;
                cambio = true;
            }
            if cambio {
                v.set_dispositivo(d);
            }
        }
    }

    /// Saca el efecto de la cadena donde esté.
    fn quitar_fx(&mut self, f: &Arc<Fx>) -> bool {
        let mut quitado = false;
        for v in self.pistas.iter_mut().map(|p| &mut p.fx).chain([&mut self.master_fx, &mut self.master_cadena]) {
            let antes = v.len();
            v.retain(|g| !Arc::ptr_eq(g, f));
            quitado |= v.len() != antes;
        }
        if quitado {
            self.reconstruir_grafo();
            self.refrescar_dispositivos();
        }
        quitado
    }
}

/// Abre (o trae al frente) la ventana propia del efecto `f`.
pub fn abrir(estado: &Rc<RefCell<Estado>>, debil: &slint::Weak<Ventana>, f: Arc<Fx>) -> Result<(), slint::PlatformError> {
    if let Some((_, v)) = estado.borrow().flotantes.iter().find(|(g, _)| Arc::ptr_eq(g, &f)) {
        return v.show();
    }
    let v = VentanaPlugin::new()?;
    {
        let e = estado.borrow();
        v.set_dispositivo(e.vista_de(&f));
        v.set_pista(e.cadena_de(&f).into());
    }
    let con = |accion: Box<dyn Fn(&mut Estado, &Arc<Fx>)>| {
        let (estado, f) = (estado.clone(), f.clone());
        move || {
            let mut e = estado.borrow_mut();
            accion(&mut e, &f);
            e.refrescar_flotante(&f);
        }
    };
    {
        let (estado, f) = (estado.clone(), f.clone());
        v.on_parametro(move |k, t| {
            let e = estado.borrow();
            if let (Some(&(_, min, max, _)), Some(p)) = (f.defs().get(k as usize), f.params.get(k as usize)) {
                p.set(efectos::de_perilla(t, min, max));
                e.refrescar_flotante(&f);
            }
        });
    }
    {
        let (estado, f) = (estado.clone(), f.clone());
        v.on_reiniciar(move |k| {
            let e = estado.borrow();
            if let (Some(&(_, _, _, d)), Some(p)) = (f.defs().get(k as usize), f.params.get(k as usize)) {
                p.set(d);
                e.refrescar_flotante(&f);
            }
        });
    }
    v.on_alternar(con(Box::new(|_, f| {
        let b = f.bypass.load(Relaxed);
        f.bypass.store(!b, Relaxed);
    })));
    v.on_restablecer(con(Box::new(|e, f| {
        e.paso();
        for (p, d) in f.params.iter().zip(f.defs()) {
            p.set(d.3);
        }
    })));
    {
        let (estado, f, debil, vd) = (estado.clone(), f.clone(), debil.clone(), v.as_weak());
        v.on_quitar(move || {
            let mut e = estado.borrow_mut();
            e.paso();
            if e.quitar_fx(&f)
                && let Some(w) = debil.upgrade()
            {
                crate::refrescar_efectos_canal(&e, &w);
                w.set_estado(format!("{} quitado", f.nombre()).into());
            }
            e.flotantes.retain(|(g, _)| !Arc::ptr_eq(g, &f));
            if let Some(v) = vd.upgrade() {
                let _ = v.hide();
            }
        });
    }
    {
        let (estado, f, debil) = (estado.clone(), f.clone(), debil.clone());
        v.on_accion(move |id| {
            let mut e = estado.borrow_mut();
            if let Some(k) = id.strip_prefix("preset:").and_then(|k| k.parse::<usize>().ok()) {
                if let Some(n) = presets::aplicar(&f, k) {
                    let clave = Arc::as_ptr(&f) as usize;
                    if k == 0 {
                        e.presets_elegidos.remove(&clave);
                    } else {
                        e.presets_elegidos.insert(clave, n.clone());
                    }
                    if let Some(w) = debil.upgrade() {
                        w.set_estado(format!("{}: preset «{n}»", f.nombre()).into());
                    }
                }
            } else if id == "abrir-ventana" {
                let r = e.ventanas.abrir(&f);
                if let (Err(err), Some(w)) = (r, debil.upgrade()) {
                    w.set_estado(err.into());
                }
            }
            e.refrescar_flotante(&f);
        });
    }
    {
        let (estado, f) = (estado.clone(), f.clone());
        v.on_eq(move |b, campo, a, c| {
            let mut e = estado.borrow_mut();
            if !matches!(campo.as_str(), "mover" | "q" | "q-abs" | "escala") {
                e.paso();
            }
            let Some(elegida) = efectos::eq_cambiar(&f, b, &campo, a, c) else { return };
            e.eq_elegidas.insert(Arc::as_ptr(&f) as usize, elegida);
            e.presets_elegidos.remove(&(Arc::as_ptr(&f) as usize));
            e.refrescar_flotante(&f);
        });
    }
    {
        let (estado, f) = (estado.clone(), f.clone());
        v.window().on_close_requested(move || {
            // Se suelta después: la ventana todavía está atendiendo este evento.
            let (estado, f) = (estado.clone(), f.clone());
            slint::Timer::single_shot(std::time::Duration::from_millis(1), move || {
                estado.borrow_mut().flotantes.retain(|(g, _)| !Arc::ptr_eq(g, &f));
            });
            slint::CloseRequestResponse::HideWindow
        });
    }
    v.show()?;
    estado.borrow_mut().flotantes.push((f, v));
    Ok(())
}
