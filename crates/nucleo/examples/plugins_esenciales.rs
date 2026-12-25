//! Muestra los plugins como los ve el navegador: esenciales y sin repetidos, por grupo.
fn main() {
    nucleo::plugins::buscar(vec![]);
    while nucleo::plugins::encontrados().is_none() {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let mut v: Vec<(String, String)> = nucleo::efectos::Efecto::todos()
        .iter()
        .filter(|e| !matches!(e, nucleo::efectos::Efecto::Interno(_) | nucleo::efectos::Efecto::Herramienta(_)))
        .map(|e| (nucleo::efectos::grupo_plugin(e), nucleo::efectos::nombre_base(&e.nombre())))
        .collect();
    v.sort();
    for (g, n) in &v {
        println!("{g}\t{n}");
    }
    println!("total: {}", v.len());
}
