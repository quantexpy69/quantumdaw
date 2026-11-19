//! asistente: la parte que toca el estado y la ventana (lo demás está en `nucleo::asistente`).

pub use nucleo::asistente::*;

impl crate::Estado {
    /// Muestra las sugerencias para el lugar `asis_t` (según los acordes de antes).
    pub fn vista_asistente(&self, w: &crate::Ventana) {
        let mut antes: Vec<&crate::globales::Acorde> = self.acordes.iter().filter(|c| c.inicio < self.asis_t - 1e-3).collect();
        antes.sort_by(|a, b| a.inicio.total_cmp(&b.inicio));
        let nombres: Vec<String> = antes.iter().map(|c| c.nombre.clone()).collect();
        let (v, t, menor) = sugerir(&nombres, self.asis_complejidad);
        let filas: Vec<crate::AcordeSugerido> = v.into_iter().map(|(n, p, f)| crate::AcordeSugerido { nombre: n.into(), prob: p, funcion: f.into() }).collect();
        w.set_asis_sugeridos(slint::ModelRc::new(slint::VecModel::from(filas)));
        w.set_asis_tonalidad(nombre_tonalidad(t, menor).into());
        let (k, _) = self.compas_en(self.asis_t);
        w.set_asis_despues(match nombres.last() { Some(u) => format!("después de {u}, en el compás {}", k + 1), None => format!("para empezar, en el compás {}", k + 1) }.into());
        w.set_asis_complejidad(self.asis_complejidad as i32);
    }
}
