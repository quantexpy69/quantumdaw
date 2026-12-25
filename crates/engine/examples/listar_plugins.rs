//! Lista los plugins LV2 y VST3 que encuentra QUANTUM (nombre, marca, categoría, instrumento).
fn main() {
    for i in engine::lv2::catalogo().iter() {
        println!("LV2\t{}\t{}\t{:?}\t{}\t{}", i.marca, i.nombre, i.categoria, i.instrumento, i.uri);
    }
    for i in engine::vst3::catalogo().iter() {
        println!("VST3\t{}\t{}\t{:?}\t{}", i.marca, i.nombre, i.categoria, i.instrumento);
    }
}
