//! Lista las entradas MIDI que ve QUANTUM (para revisar teclados que no aparecen).
fn main() {
    let (tx, _rx) = rtrb::RingBuffer::new(16);
    let (_c, nombres) = engine::conectar_midi_puertos(std::sync::Arc::new(std::sync::Mutex::new(tx)));
    for n in nombres {
        println!("{n}");
    }
}
