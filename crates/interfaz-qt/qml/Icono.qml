// Íconos de QUANTUM dibujados a mano (sin imágenes): reproducir, parar, grabar, bucle,
// metrónomo, inicio, final, guardar, abrir, casa. El color lo da `color`.
import QtQuick

Canvas {
    id: c
    property string nombre: ""
    property color color: Tema.texto
    implicitWidth: 16
    implicitHeight: 16
    onNombreChanged: requestPaint()
    onColorChanged: requestPaint()

    onPaint: {
        const g = getContext("2d")
        const w = width, h = height, s = Math.min(w, h)
        const cx = w / 2, cy = h / 2
        g.reset()
        g.fillStyle = c.color
        g.strokeStyle = c.color
        g.lineWidth = Math.max(1.4, s * 0.11)
        g.lineCap = "round"
        g.lineJoin = "round"
        switch (nombre) {
        case "reproducir":
            g.beginPath(); g.moveTo(cx - s * 0.28, cy - s * 0.36); g.lineTo(cx + s * 0.38, cy); g.lineTo(cx - s * 0.28, cy + s * 0.36); g.closePath(); g.fill(); break
        case "pausa":
            g.fillRect(cx - s * 0.3, cy - s * 0.34, s * 0.2, s * 0.68); g.fillRect(cx + s * 0.1, cy - s * 0.34, s * 0.2, s * 0.68); break
        case "parar":
            g.fillRect(cx - s * 0.3, cy - s * 0.3, s * 0.6, s * 0.6); break
        case "grabar":
            g.beginPath(); g.arc(cx, cy, s * 0.32, 0, Math.PI * 2); g.fill(); break
        case "inicio":
            g.fillRect(cx - s * 0.36, cy - s * 0.32, s * 0.12, s * 0.64)
            g.beginPath(); g.moveTo(cx + s * 0.34, cy - s * 0.32); g.lineTo(cx - s * 0.2, cy); g.lineTo(cx + s * 0.34, cy + s * 0.32); g.closePath(); g.fill(); break
        case "final":
            g.fillRect(cx + s * 0.24, cy - s * 0.32, s * 0.12, s * 0.64)
            g.beginPath(); g.moveTo(cx - s * 0.34, cy - s * 0.32); g.lineTo(cx + s * 0.2, cy); g.lineTo(cx - s * 0.34, cy + s * 0.32); g.closePath(); g.fill(); break
        case "bucle":
            g.beginPath(); g.arc(cx, cy, s * 0.3, Math.PI * 0.15, Math.PI * 1.75); g.stroke()
            g.beginPath(); g.moveTo(cx + s * 0.36, cy - s * 0.36); g.lineTo(cx + s * 0.3, cy - s * 0.08); g.lineTo(cx + s * 0.06, cy - s * 0.2); g.stroke(); break
        case "metronomo":
            g.beginPath(); g.moveTo(cx - s * 0.3, cy + s * 0.38); g.lineTo(cx - s * 0.12, cy - s * 0.38); g.lineTo(cx + s * 0.12, cy - s * 0.38); g.lineTo(cx + s * 0.3, cy + s * 0.38); g.closePath(); g.stroke()
            g.beginPath(); g.moveTo(cx, cy + s * 0.2); g.lineTo(cx + s * 0.3, cy - s * 0.3); g.stroke(); break
        case "casa":
            g.beginPath(); g.moveTo(cx - s * 0.36, cy); g.lineTo(cx, cy - s * 0.36); g.lineTo(cx + s * 0.36, cy); g.stroke()
            g.beginPath(); g.moveTo(cx - s * 0.24, cy - s * 0.08); g.lineTo(cx - s * 0.24, cy + s * 0.34); g.lineTo(cx + s * 0.24, cy + s * 0.34); g.lineTo(cx + s * 0.24, cy - s * 0.08); g.stroke(); break
        case "guardar":
            g.strokeRect(cx - s * 0.32, cy - s * 0.32, s * 0.64, s * 0.64)
            g.fillRect(cx - s * 0.16, cy - s * 0.32, s * 0.32, s * 0.2)
            g.fillRect(cx - s * 0.2, cy + s * 0.06, s * 0.4, s * 0.2); break
        case "abrir":
            g.beginPath(); g.moveTo(cx - s * 0.38, cy + s * 0.3); g.lineTo(cx - s * 0.38, cy - s * 0.28); g.lineTo(cx - s * 0.1, cy - s * 0.28); g.lineTo(cx, cy - s * 0.18); g.lineTo(cx + s * 0.34, cy - s * 0.18); g.lineTo(cx + s * 0.34, cy + s * 0.3); g.closePath(); g.stroke(); break
        case "puntero":
            g.beginPath(); g.moveTo(cx - s * 0.22, cy - s * 0.38); g.lineTo(cx - s * 0.22, cy + s * 0.3); g.lineTo(cx - s * 0.04, cy + s * 0.12); g.lineTo(cx + s * 0.1, cy + s * 0.4); g.lineTo(cx + s * 0.2, cy + s * 0.34); g.lineTo(cx + s * 0.06, cy + s * 0.07); g.lineTo(cx + s * 0.3, cy + s * 0.06); g.closePath(); g.fill(); break
        case "cuchilla":
            g.beginPath(); g.moveTo(cx - s * 0.34, cy + s * 0.34); g.lineTo(cx + s * 0.3, cy - s * 0.3); g.stroke()
            g.beginPath(); g.moveTo(cx + s * 0.3, cy - s * 0.3); g.lineTo(cx + s * 0.38, cy - s * 0.12); g.lineTo(cx - s * 0.06, cy + s * 0.3); g.closePath(); g.fill(); break
        case "goma":
            g.save(); g.translate(cx, cy); g.rotate(-Math.PI / 4)
            g.strokeRect(-s * 0.36, -s * 0.18, s * 0.72, s * 0.36); g.fillRect(-s * 0.36, -s * 0.18, s * 0.3, s * 0.36); g.restore(); break
        case "iman":
            g.beginPath(); g.arc(cx, cy - s * 0.02, s * 0.26, Math.PI, 0, true); g.lineTo(cx + s * 0.26, cy + s * 0.34); g.moveTo(cx - s * 0.26, cy - s * 0.02); g.lineTo(cx - s * 0.26, cy + s * 0.34); g.stroke()
            g.fillRect(cx - s * 0.34, cy + s * 0.2, s * 0.16, s * 0.16); g.fillRect(cx + s * 0.18, cy + s * 0.2, s * 0.16, s * 0.16); break
        case "deshacer":
            g.beginPath(); g.arc(cx + s * 0.04, cy + s * 0.06, s * 0.28, Math.PI * 1.05, Math.PI * 0.45, false); g.stroke()
            g.beginPath(); g.moveTo(cx - s * 0.36, cy - s * 0.2); g.lineTo(cx - s * 0.26, cy + s * 0.08); g.lineTo(cx - s * 0.04, cy - s * 0.12); g.stroke(); break
        case "rehacer":
            g.save(); g.translate(2 * cx, 0); g.scale(-1, 1)
            g.beginPath(); g.arc(cx + s * 0.04, cy + s * 0.06, s * 0.28, Math.PI * 1.05, Math.PI * 0.45, false); g.stroke()
            g.beginPath(); g.moveTo(cx - s * 0.36, cy - s * 0.2); g.lineTo(cx - s * 0.26, cy + s * 0.08); g.lineTo(cx - s * 0.04, cy - s * 0.12); g.stroke(); g.restore(); break
        case "carpeta":
            g.beginPath(); g.moveTo(cx - s * 0.38, cy + s * 0.3); g.lineTo(cx - s * 0.38, cy - s * 0.28); g.lineTo(cx - s * 0.1, cy - s * 0.28); g.lineTo(cx, cy - s * 0.18); g.lineTo(cx + s * 0.38, cy - s * 0.18); g.lineTo(cx + s * 0.38, cy + s * 0.3); g.closePath(); g.fill(); break
        case "mas":
            g.beginPath(); g.moveTo(cx - s * 0.3, cy); g.lineTo(cx + s * 0.3, cy); g.moveTo(cx, cy - s * 0.3); g.lineTo(cx, cy + s * 0.3); g.stroke(); break
        }
    }
}
