//! Efectos en el mixer, como en Studio Pro: cada inserción se puede abrir en la tira y sus
//! parámetros se mueven con barras. Los modelos se actualizan en el lugar (fila por fila) para que
//! no se corte el arrastre de una barra mientras cambia su valor.
use crate::{InsertMixer, Parametro, efectos};
use engine::Fx;
use slint::{Model, ModelRc, VecModel};
use std::sync::Arc;

/// Pone al día `modelo` con los efectos `fx`: si son los mismos, cambia solo lo que cambió.
pub fn poner_inserts(modelo: &mut ModelRc<InsertMixer>, fx: &[Arc<Fx>]) {
    let nuevos: Vec<(String, bool, Vec<Parametro>)> = fx
        .iter()
        .map(|f| (f.nombre().to_string(), !f.bypass.load(std::sync::atomic::Ordering::Relaxed), efectos::parametros(f)))
        .collect();
    let mismos = modelo.row_count() == nuevos.len()
        && nuevos.iter().enumerate().all(|(k, n)| modelo.row_data(k).is_some_and(|r| r.nombre == n.0.as_str() && r.params.row_count() == n.2.len()));
    if !mismos || nuevos.is_empty() {
        *modelo = ModelRc::new(VecModel::from(
            nuevos
                .into_iter()
                .map(|(nombre, activo, p)| InsertMixer { nombre: nombre.into(), activo, params: ModelRc::new(VecModel::from(p)) })
                .collect::<Vec<_>>(),
        ));
        return;
    }
    for (k, (_, activo, params)) in nuevos.into_iter().enumerate() {
        let Some(mut fila) = modelo.row_data(k) else { continue };
        for (j, p) in params.into_iter().enumerate() {
            if fila.params.row_data(j).as_ref() != Some(&p) {
                fila.params.set_row_data(j, p);
            }
        }
        if fila.activo != activo {
            fila.activo = activo;
            modelo.set_row_data(k, fila);
        }
    }
}
