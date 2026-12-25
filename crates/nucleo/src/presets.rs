//! Presets de los efectos de QUANTUM: ajustes listos por instrumento o por uso. Cada preset nombra
//! solo los parámetros que cambia (por su nombre); los demás quedan en su valor por defecto.
use engine::{Fx, FxKind};

type Preset = (&'static str, &'static [(&'static str, f32)]);

/// Curves: corte graves, graves dB/Hz, banda 1 dB/Hz/Q, banda 2 dB/Hz/Q, banda 3 dB/Hz/Q, agudos
/// dB/Hz, corte agudos, resonancias, sensibilidad, salida dB y mezcla (en el orden de sus parámetros).
const CURVES: [(&str, [f32; 19]); 8] = [
    ("Plano", [20.0, 0.0, 120.0, 0.0, 300.0, 1.0, 0.0, 1200.0, 1.0, 0.0, 4000.0, 1.0, 0.0, 10000.0, 20000.0, 0.0, 0.5, 0.0, 1.0]),
    ("Batería", [30.0, 2.5, 80.0, -3.0, 400.0, 1.4, 1.5, 3500.0, 1.2, 2.0, 8000.0, 0.8, 2.5, 12000.0, 20000.0, 0.35, 0.5, 0.0, 1.0]),
    ("Guitarra acústica", [80.0, -1.5, 150.0, -2.5, 250.0, 1.6, 1.5, 3000.0, 1.0, 2.0, 10000.0, 0.8, 2.0, 12000.0, 20000.0, 0.45, 0.55, 0.0, 1.0]),
    ("Guitarra eléctrica", [90.0, 0.0, 120.0, -2.0, 300.0, 1.2, 2.0, 1800.0, 1.0, -2.5, 4500.0, 3.0, -1.0, 9000.0, 12000.0, 0.4, 0.5, 0.0, 1.0]),
    ("Guitarra ambiente", [120.0, -2.0, 200.0, -2.0, 450.0, 1.0, 1.5, 2500.0, 0.8, 2.5, 7000.0, 0.7, 3.0, 11000.0, 18000.0, 0.3, 0.45, 0.0, 1.0]),
    ("Voz principal", [90.0, -1.0, 150.0, -2.5, 300.0, 1.2, 2.0, 3000.0, 1.0, -2.0, 6500.0, 4.0, 2.5, 12000.0, 20000.0, 0.6, 0.6, 0.0, 1.0]),
    ("Coros", [150.0, -3.0, 200.0, -3.0, 400.0, 1.0, 1.0, 2500.0, 1.0, -2.0, 6000.0, 3.0, 2.0, 11000.0, 16000.0, 0.5, 0.55, 0.0, 1.0]),
    ("Synth", [40.0, 1.5, 90.0, -2.0, 350.0, 1.2, 0.0, 1500.0, 1.0, 2.0, 5000.0, 0.9, 2.0, 12000.0, 20000.0, 0.3, 0.5, 0.0, 1.0]),
];

fn lista(k: FxKind) -> &'static [Preset] {
    use FxKind::*;
    match k {
        Eq => &[
            ("Piano claro", &[("Graves dB", -2.0), ("Frec. graves", 120.0), ("Medios dB", -2.0), ("Frec. medios", 500.0), ("Agudos dB", 2.5), ("Frec. agudos", 7000.0)]),
            ("Caja con cuerpo", &[("Graves dB", 2.0), ("Frec. graves", 200.0), ("Medios dB", 3.0), ("Frec. medios", 5000.0), ("Q medios", 1.0)]),
            ("Voz: presencia", &[("Graves dB", -3.0), ("Frec. graves", 150.0), ("Medios dB", 2.5), ("Frec. medios", 3000.0), ("Q medios", 1.0), ("Agudos dB", 3.0), ("Frec. agudos", 9000.0)]),
            ("Bombo con golpe", &[("Graves dB", 5.0), ("Frec. graves", 70.0), ("Medios dB", -5.0), ("Frec. medios", 400.0), ("Q medios", 1.5), ("Agudos dB", 3.0), ("Frec. agudos", 4000.0)]),
            ("Guitarra brillante", &[("Graves dB", -4.0), ("Frec. graves", 120.0), ("Medios dB", 1.5), ("Frec. medios", 2500.0), ("Agudos dB", 4.0), ("Frec. agudos", 8000.0)]),
            ("Bajo redondo", &[("Graves dB", 3.0), ("Frec. graves", 90.0), ("Medios dB", -3.0), ("Frec. medios", 250.0), ("Agudos dB", 2.0), ("Frec. agudos", 2500.0)]),
            ("Teléfono", &[("Graves dB", -15.0), ("Frec. graves", 400.0), ("Medios dB", 8.0), ("Frec. medios", 1500.0), ("Q medios", 1.2), ("Agudos dB", -15.0), ("Frec. agudos", 3500.0)]),
            ("Quitar barro", &[("Medios dB", -4.0), ("Frec. medios", 350.0), ("Q medios", 1.2)]),
        ],
        EqPro => &[
            ("Corte de graves 80 Hz", &[("B1 activa", 1.0), ("B1 tipo", 3.0), ("B1 Hz", 80.0), ("B1 pendiente", 1.0)]),
            ("Voz clara", &[("B1 activa", 1.0), ("B1 tipo", 3.0), ("B1 Hz", 90.0), ("B3 activa", 1.0), ("B3 Hz", 300.0), ("B3 dB", -3.0), ("B3 Q", 1.2), ("B6 activa", 1.0), ("B6 Hz", 3500.0), ("B6 dB", 3.0), ("B7 activa", 1.0), ("B7 Hz", 10000.0), ("B7 dB", 2.0)]),
            ("Bombo con golpe", &[("B1 activa", 1.0), ("B1 tipo", 3.0), ("B1 Hz", 30.0), ("B2 activa", 1.0), ("B2 tipo", 0.0), ("B2 Hz", 60.0), ("B2 dB", 4.0), ("B2 Q", 1.2), ("B4 activa", 1.0), ("B4 Hz", 400.0), ("B4 dB", -5.0), ("B4 Q", 1.5), ("B6 activa", 1.0), ("B6 Hz", 4000.0), ("B6 dB", 3.0)]),
            ("Guitarra acústica", &[("B1 activa", 1.0), ("B1 tipo", 3.0), ("B1 Hz", 80.0), ("B3 activa", 1.0), ("B3 Hz", 250.0), ("B3 dB", -2.5), ("B3 Q", 1.4), ("B6 activa", 1.0), ("B6 Hz", 5000.0), ("B6 dB", 2.0), ("B7 activa", 1.0), ("B7 Hz", 12000.0), ("B7 dB", 2.5)]),
            ("Más brillo (inclinación)", &[("B5 activa", 1.0), ("B5 tipo", 7.0), ("B5 Hz", 1000.0), ("B5 dB", 4.0)]),
            ("Más calidez (inclinación)", &[("B5 activa", 1.0), ("B5 tipo", 7.0), ("B5 Hz", 800.0), ("B5 dB", -4.0)]),
            ("Teléfono", &[("B1 activa", 1.0), ("B1 tipo", 3.0), ("B1 Hz", 400.0), ("B1 pendiente", 2.0), ("B8 activa", 1.0), ("B8 tipo", 4.0), ("B8 Hz", 3500.0), ("B8 pendiente", 2.0), ("B5 activa", 1.0), ("B5 Hz", 1500.0), ("B5 dB", 6.0)]),
            ("De-esser dinámico (voz)", &[("B6 activa", 1.0), ("B6 tipo", 0.0), ("B6 Hz", 6500.0), ("B6 dB", -8.0), ("B6 Q", 2.5), ("B6 dinámica", 1.0), ("B6 umbral dB", -32.0), ("Ataque dinámico ms", 2.0), ("Release dinámico ms", 80.0)]),
            ("Graves controlados (dinámico)", &[("B2 activa", 1.0), ("B2 tipo", 1.0), ("B2 Hz", 120.0), ("B2 dB", -6.0), ("B2 dinámica", 1.0), ("B2 umbral dB", -20.0), ("Release dinámico ms", 200.0)]),
            ("Domar dureza 2–4 kHz (dinámico)", &[("B5 activa", 1.0), ("B5 tipo", 0.0), ("B5 Hz", 3000.0), ("B5 dB", -5.0), ("B5 Q", 1.4), ("B5 dinámica", 1.0), ("B5 umbral dB", -28.0)]),
            ("Master: aire y graves firmes", &[("B1 activa", 1.0), ("B1 tipo", 3.0), ("B1 Hz", 25.0), ("B2 activa", 1.0), ("B2 tipo", 1.0), ("B2 Hz", 90.0), ("B2 dB", -3.0), ("B2 dinámica", 1.0), ("B2 umbral dB", -18.0), ("B7 activa", 1.0), ("B7 tipo", 2.0), ("B7 Hz", 12000.0), ("B7 dB", 1.5)]),
            ("Lados abiertos (M/S)", &[("B7 activa", 1.0), ("B7 Hz", 8000.0), ("B7 dB", 3.0), ("B7 canal", 2.0), ("B1 activa", 1.0), ("B1 tipo", 3.0), ("B1 Hz", 150.0), ("B1 canal", 2.0)]),
        ],
        VozLimpia => &[
            ("Suave (natural)", &[("Limpieza", 0.55), ("Ruido", 0.8), ("Reverberación", 0.4), ("Fondo dB", -30.0)]),
            ("Podcast", &[("Limpieza", 0.9), ("Ruido", 1.0), ("Reverberación", 0.8), ("Sala s", 0.6), ("Fondo dB", -60.0)]),
            ("Solo ruido", &[("Limpieza", 0.85), ("Ruido", 1.0), ("Reverberación", 0.0), ("Fondo dB", -50.0)]),
            ("Solo sala y eco", &[("Limpieza", 0.85), ("Ruido", 0.0), ("Reverberación", 1.0), ("Sala s", 1.2)]),
            ("Sala grande", &[("Limpieza", 1.0), ("Ruido", 0.9), ("Reverberación", 1.0), ("Sala s", 2.5), ("Fondo dB", -60.0)]),
            ("Exterior con viento", &[("Limpieza", 1.0), ("Ruido", 1.0), ("Reverberación", 0.2), ("Graves", 1.0), ("Cuerpo", 0.8), ("Aire", 0.6)]),
        ],
        Compressor => &[
            ("Guitarra acústica", &[("Umbral dB", -20.0), ("Ratio", 3.0), ("Ataque ms", 15.0), ("Release ms", 150.0), ("Ganancia dB", 3.0), ("Rodilla dB", 6.0)]),
            ("Piano natural", &[("Umbral dB", -16.0), ("Ratio", 2.0), ("Ataque ms", 20.0), ("Release ms", 250.0), ("Ganancia dB", 2.0), ("Rodilla dB", 8.0)]),
            ("Bombo controlado", &[("Umbral dB", -14.0), ("Ratio", 4.0), ("Ataque ms", 15.0), ("Release ms", 60.0), ("Ganancia dB", 3.0)]),
            ("Caja con cuerpo", &[("Umbral dB", -20.0), ("Ratio", 5.0), ("Ataque ms", 10.0), ("Release ms", 90.0), ("Ganancia dB", 5.0)]),
            ("Master suave", &[("Umbral dB", -8.0), ("Ratio", 1.5), ("Ataque ms", 30.0), ("Release ms", 400.0), ("Ganancia dB", 1.5), ("Rodilla dB", 10.0)]),
            ("Voz suave", &[("Umbral dB", -20.0), ("Ratio", 3.0), ("Ataque ms", 10.0), ("Release ms", 120.0), ("Ganancia dB", 4.0), ("Rodilla dB", 6.0)]),
            ("Voz al frente", &[("Umbral dB", -26.0), ("Ratio", 6.0), ("Ataque ms", 3.0), ("Release ms", 80.0), ("Ganancia dB", 8.0), ("Rodilla dB", 4.0)]),
            ("Batería con pegada", &[("Umbral dB", -18.0), ("Ratio", 4.0), ("Ataque ms", 25.0), ("Release ms", 100.0), ("Ganancia dB", 4.0)]),
            ("Bajo parejo", &[("Umbral dB", -22.0), ("Ratio", 5.0), ("Ataque ms", 8.0), ("Release ms", 200.0), ("Ganancia dB", 5.0)]),
            ("Bus: pegamento", &[("Umbral dB", -12.0), ("Ratio", 2.0), ("Ataque ms", 30.0), ("Release ms", 300.0), ("Ganancia dB", 2.0), ("Rodilla dB", 8.0)]),
            ("Paralelo (Nueva York)", &[("Umbral dB", -35.0), ("Ratio", 10.0), ("Ataque ms", 1.0), ("Release ms", 120.0), ("Ganancia dB", 12.0), ("Mezcla", 0.4)]),
        ],
        // QUANTUM Opto: Reducción (0..1), Ganancia dB, Limitar, Énfasis agudos, Color y Mezcla.
        Opto => &[
            ("Voz: nivelar suave", &[("Reducción", 0.42), ("Ganancia dB", 5.0), ("Énfasis agudos", 0.15), ("Color", 0.3)]),
            ("Voz: al frente", &[("Reducción", 0.6), ("Ganancia dB", 9.0), ("Énfasis agudos", 0.25), ("Color", 0.45)]),
            ("Voz: sin eses fuertes", &[("Reducción", 0.5), ("Ganancia dB", 6.0), ("Énfasis agudos", 0.8), ("Color", 0.25)]),
            ("Locución / podcast", &[("Reducción", 0.62), ("Ganancia dB", 8.0), ("Limitar", 1.0), ("Énfasis agudos", 0.3), ("Color", 0.2)]),
            ("Bajo parejo", &[("Reducción", 0.55), ("Ganancia dB", 7.0), ("Color", 0.5)]),
            ("Bajo limitado", &[("Reducción", 0.5), ("Ganancia dB", 6.0), ("Limitar", 1.0), ("Color", 0.4)]),
            ("Guitarra acústica", &[("Reducción", 0.4), ("Ganancia dB", 4.5), ("Énfasis agudos", 0.35), ("Color", 0.2)]),
            ("Guitarra eléctrica: sustain", &[("Reducción", 0.65), ("Ganancia dB", 9.0), ("Color", 0.55)]),
            ("Piano y teclados", &[("Reducción", 0.35), ("Ganancia dB", 3.5), ("Color", 0.2)]),
            ("Cuerdas y pads", &[("Reducción", 0.3), ("Ganancia dB", 3.0), ("Color", 0.35)]),
            ("Batería: paralelo", &[("Reducción", 0.85), ("Ganancia dB", 14.0), ("Limitar", 1.0), ("Color", 0.6), ("Mezcla", 0.35)]),
            ("Room aplastado", &[("Reducción", 0.95), ("Ganancia dB", 16.0), ("Limitar", 1.0), ("Color", 0.7)]),
            ("Bus de mezcla: pegamento", &[("Reducción", 0.25), ("Ganancia dB", 2.0), ("Color", 0.25)]),
            ("Master: color sutil", &[("Reducción", 0.18), ("Ganancia dB", 1.5), ("Color", 0.35), ("Mezcla", 0.8)]),
        ],
        Delay => &[
            ("Slapback", &[("Tiempo ms", 90.0), ("Feedback", 0.1), ("Mezcla", 0.25)]),
            ("Doblador", &[("Tiempo ms", 25.0), ("Feedback", 0.0), ("Mezcla", 0.4)]),
            ("Eco de voz", &[("Tiempo ms", 250.0), ("Feedback", 0.3), ("Mezcla", 0.2), ("Corte graves", 200.0), ("Corte agudos", 6000.0)]),
            ("Eco largo de guitarra", &[("Tiempo ms", 480.0), ("Feedback", 0.45), ("Mezcla", 0.3), ("Corte agudos", 5000.0)]),
            ("Ping-pong ancho", &[("Tiempo ms", 375.0), ("Feedback", 0.4), ("Mezcla", 0.3), ("Ping-pong", 1.0)]),
            ("Dub", &[("Tiempo ms", 600.0), ("Feedback", 0.7), ("Mezcla", 0.35), ("Corte graves", 300.0), ("Corte agudos", 3000.0)]),
            ("Eco corto (slap)", &[("Tiempo ms", 110.0), ("Feedback", 0.1), ("Mezcla", 0.25)]),
            ("Negra a tempo", &[("Sincronía", 1.0), ("División", 2.0), ("Feedback", 0.35), ("Mezcla", 0.25)]),
            ("Corchea con puntillo", &[("Sincronía", 1.0), ("División", 3.0), ("Feedback", 0.45), ("Mezcla", 0.3)]),
            ("Ping-pong ancho", &[("Sincronía", 1.0), ("División", 3.0), ("Feedback", 0.5), ("Mezcla", 0.3), ("Ping-pong", 1.0)]),
            ("Cinta oscura", &[("Tiempo ms", 420.0), ("Feedback", 0.55), ("Mezcla", 0.3), ("Corte agudos", 2500.0), ("Corte graves", 200.0)]),
        ],
        Reverb => &[
            ("Habitación chica", &[("Tamaño", 0.25), ("Amortiguación", 0.6), ("Mezcla", 0.2), ("Pre-delay ms", 5.0)]),
            ("Placa de voz", &[("Tamaño", 0.55), ("Amortiguación", 0.3), ("Mezcla", 0.22), ("Pre-delay ms", 40.0), ("Corte graves", 200.0)]),
            ("Sala de conciertos", &[("Tamaño", 0.85), ("Amortiguación", 0.35), ("Mezcla", 0.3), ("Pre-delay ms", 25.0)]),
            ("Catedral", &[("Tamaño", 1.0), ("Amortiguación", 0.2), ("Mezcla", 0.35), ("Pre-delay ms", 60.0)]),
            ("Batería: ambiente", &[("Tamaño", 0.35), ("Amortiguación", 0.5), ("Mezcla", 0.18), ("Pre-delay ms", 0.0)]),
            ("Pad etéreo", &[("Tamaño", 0.95), ("Amortiguación", 0.15), ("Mezcla", 0.5), ("Pre-delay ms", 80.0), ("Anchura", 1.0)]),
            ("Habitación", &[("Tamaño", 0.3), ("Amortiguación", 0.5), ("Mezcla", 0.18), ("Pre-delay ms", 5.0)]),
            ("Sala", &[("Tamaño", 0.6), ("Amortiguación", 0.4), ("Mezcla", 0.25), ("Pre-delay ms", 15.0)]),
            ("Catedral", &[("Tamaño", 0.95), ("Amortiguación", 0.25), ("Mezcla", 0.35), ("Pre-delay ms", 40.0)]),
            ("Placa para voz", &[("Tamaño", 0.55), ("Amortiguación", 0.15), ("Mezcla", 0.22), ("Pre-delay ms", 30.0), ("Corte graves", 250.0)]),
            ("Ambiente de batería", &[("Tamaño", 0.25), ("Amortiguación", 0.6), ("Mezcla", 0.15), ("Corte graves", 300.0)]),
        ],
        Drive => &[
            ("Calidez de cinta", &[("Drive dB", 6.0), ("Mezcla", 0.6), ("Tono", 12000.0)]),
            ("Bajo saturado", &[("Drive dB", 14.0), ("Mezcla", 0.5), ("Tono", 6000.0), ("Salida dB", -4.0)]),
            ("Voz de radio", &[("Drive dB", 18.0), ("Mezcla", 1.0), ("Tono", 4000.0), ("Salida dB", -6.0)]),
            ("Fuzz", &[("Drive dB", 30.0), ("Mezcla", 1.0), ("Salida dB", -10.0), ("Modo", 2.0)]),
            ("Calidez", &[("Drive dB", 6.0), ("Mezcla", 0.6), ("Tono", 14000.0)]),
            ("Saturación de válvula", &[("Drive dB", 14.0), ("Mezcla", 1.0), ("Tono", 9000.0), ("Salida dB", -6.0)]),
            ("Distorsión", &[("Drive dB", 30.0), ("Mezcla", 1.0), ("Tono", 6000.0), ("Salida dB", -14.0), ("Modo", 2.0)]),
            ("Bajo sucio", &[("Drive dB", 18.0), ("Mezcla", 0.5), ("Tono", 4000.0), ("Salida dB", -6.0)]),
        ],
        Limiter => &[
            ("Seguro", &[("Techo dB", -1.0), ("Ganancia dB", 0.0)]),
            ("Más fuerte", &[("Techo dB", -1.0), ("Ganancia dB", 6.0), ("Release ms", 80.0)]),
            ("Mastering", &[("Techo dB", -0.3), ("Ganancia dB", 4.0), ("Release ms", 120.0), ("Anticipación ms", 5.0)]),
        ],
        Gate => &[
            ("Ruido de fondo", &[("Umbral dB", -50.0), ("Rango dB", -40.0), ("Release ms", 200.0)]),
            ("Batería seca", &[("Umbral dB", -30.0), ("Rango dB", -80.0), ("Ataque ms", 0.2), ("Release ms", 60.0), ("Retención ms", 10.0)]),
            ("Voz entre frases", &[("Umbral dB", -42.0), ("Rango dB", -25.0), ("Release ms", 250.0), ("Retención ms", 80.0)]),
        ],
        Chorus => &[
            ("Sutil", &[("Velocidad Hz", 0.4), ("Profundidad ms", 2.0), ("Mezcla", 0.3)]),
            ("Clásico", &[("Velocidad Hz", 0.8), ("Profundidad ms", 4.0), ("Mezcla", 0.5)]),
            ("Doble voz", &[("Velocidad Hz", 0.2), ("Profundidad ms", 3.0), ("Mezcla", 0.5), ("Retardo ms", 22.0)]),
            ("Ondulante", &[("Velocidad Hz", 2.5), ("Profundidad ms", 8.0), ("Mezcla", 0.6)]),
        ],
        DeEsser => &[
            ("Voz femenina", &[("Frecuencia", 7500.0), ("Umbral dB", -30.0), ("Reducción máx. dB", 8.0)]),
            ("Voz masculina", &[("Frecuencia", 5500.0), ("Umbral dB", -30.0), ("Reducción máx. dB", 8.0)]),
            ("Fuerte", &[("Frecuencia", 6500.0), ("Umbral dB", -40.0), ("Reducción máx. dB", 16.0)]),
        ],
        Phaser => &[
            ("Lento", &[("Velocidad Hz", 0.15), ("Profundidad", 0.8), ("Realimentación", 0.4)]),
            ("Clásico", &[("Velocidad Hz", 0.5), ("Profundidad", 0.7), ("Realimentación", 0.6)]),
            ("Rápido", &[("Velocidad Hz", 4.0), ("Profundidad", 0.6), ("Realimentación", 0.3)]),
        ],
        Flanger => &[
            ("Avión", &[("Velocidad Hz", 0.1), ("Profundidad ms", 5.0), ("Realimentación", 0.8)]),
            ("Metálico", &[("Velocidad Hz", 0.5), ("Profundidad ms", 1.5), ("Realimentación", -0.8)]),
            ("Sutil", &[("Velocidad Hz", 0.25), ("Profundidad ms", 1.5), ("Realimentación", 0.3), ("Mezcla", 0.5)]),
        ],
        LoFi => &[
            ("Radio vieja", &[("Bits", 10.0), ("Reducción", 3.0), ("Tono", 3500.0)]),
            ("Videojuego", &[("Bits", 4.0), ("Reducción", 12.0), ("Tono", 12000.0)]),
            ("Casete", &[("Bits", 12.0), ("Reducción", 2.0), ("Tono", 7000.0), ("Mezcla", 0.7)]),
        ],
        Ancho => &[
            ("Más ancho", &[("Anchura", 1.5)]),
            ("Mono", &[("Anchura", 0.0)]),
            ("Graves al centro", &[("Anchura", 1.2), ("Graves en mono Hz", 200.0)]),
        ],
        AutoPan => &[
            ("Lento", &[("División", 0.0), ("Profundidad", 0.6)]),
            ("A tempo", &[("División", 2.0), ("Profundidad", 0.8)]),
        ],
        AutoFiltro => &[
            ("Barrido lento", &[("Corte Hz", 600.0), ("Resonancia", 0.6), ("División", 0.0), ("LFO", 0.8)]),
            ("Wah por intensidad", &[("Corte Hz", 500.0), ("Resonancia", 0.7), ("LFO", 0.0), ("Envolvente", 0.9)]),
        ],
        Transitorios => &[
            ("Más ataque", &[("Ataque", 0.6)]),
            ("Menos sala", &[("Sostenido", -0.6)]),
            ("Suavizar golpes", &[("Ataque", -0.5), ("Sostenido", 0.2)]),
        ],
        Tune => &[
            ("Natural", &[("Velocidad ms", 60.0), ("Mezcla", 1.0)]),
            ("Robot", &[("Velocidad ms", 0.0), ("Mezcla", 1.0)]),
        ],
        VozAlFrente => &[
            ("Suave", &[("Quitar eco", 0.3), ("Presencia dB", 1.0)]),
            ("Podcast", &[("Quitar eco", 0.7), ("Presencia dB", 3.0), ("Suavidad", 0.6)]),
        ],
        FiltroDj => &[
            ("Barrido de graves", &[("Filtro", -0.6), ("Resonancia", 0.5)]),
            ("Solo agudos", &[("Filtro", 0.5), ("Resonancia", 0.4)]),
            ("Telón (casi cerrado)", &[("Filtro", -0.85), ("Resonancia", 0.7)]),
        ],
        PuertaRitmica => &[
            ("Trance 1/16", &[("Patrón", 0.0), ("Profundidad", 1.0), ("Suavizado ms", 2.0)]),
            ("Respiro suave", &[("Patrón", 1.0), ("Profundidad", 0.6), ("Suavizado ms", 10.0)]),
            ("Sincopado", &[("Patrón", 3.0), ("Profundidad", 1.0)]),
        ],
        Utilidad => &[
            ("Mono", &[("Mono", 1.0)]),
            ("Más ancho", &[("Anchura", 1.5)]),
            ("Bajar 6 dB", &[("Ganancia dB", -6.0)]),
            ("Subir 6 dB", &[("Ganancia dB", 6.0)]),
        ],
        _ => &[],
    }
}

/// Nombres de los presets del efecto (el primero vuelve todo a su valor por defecto).
pub fn nombres(fx: &Fx) -> Vec<String> {
    if fx.kind == FxKind::Externo {
        return vec![];
    }
    let mut v = vec!["Por defecto".to_string()];
    if fx.kind == FxKind::Curves {
        v.extend(CURVES.iter().skip(1).map(|p| p.0.to_string()));
    } else {
        v.extend(lista(fx.kind).iter().map(|p| p.0.to_string()));
    }
    if v.len() == 1 { vec![] } else { v }
}

/// Aplica el preset `k` de `nombres`. Devuelve su nombre.
pub fn aplicar(fx: &Fx, k: usize) -> Option<String> {
    let defs = fx.defs();
    let nombres = nombres(fx);
    let nombre = nombres.get(k)?.clone();
    for (p, &(_, _, _, d)) in fx.params.iter().zip(defs.iter()) {
        p.set(d);
    }
    if k == 0 {
        return Some(nombre);
    }
    if fx.kind == FxKind::Curves {
        for (p, (v, &(_, min, max, _))) in fx.params.iter().zip(CURVES[k].1.iter().zip(defs.iter())) {
            p.set(v.clamp(min, max));
        }
    } else {
        for &(n, v) in lista(fx.kind)[k - 1].1 {
            if let Some(i) = defs.iter().position(|d| d.0 == n) {
                let (_, min, max, _) = defs[i];
                fx.params[i].set(v.clamp(min, max));
            }
        }
    }
    Some(nombre)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Cada parámetro que nombra un preset existe en su efecto (un nombre mal escrito no haría nada).
    #[test]
    fn los_presets_nombran_parametros_reales() {
        for k in FxKind::ALL {
            let defs = k.params();
            for (preset, valores) in lista(k) {
                for (n, _) in *valores {
                    assert!(defs.iter().any(|d| d.0 == *n), "{k:?} «{preset}»: no hay «{n}»");
                }
            }
        }
    }
}
