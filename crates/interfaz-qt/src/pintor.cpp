#include "pintor.h"
#include <QtGui/QFont>
#include <QtGui/QFontMetricsF>
#include <QtGui/QImage>
#include <QtGui/QPainterPath>
#include <QtGui/QPolygonF>
#include <QtCore/QHash>
#include <QtCore/QPointer>
#include <QtGui/QFontDatabase>
#include <QtGui/QGuiApplication>
#include <QtGui/QKeyEvent>
#include <QtGui/QMouseEvent>
#include <QtQuick/QQuickItem>
#include <QtQuick/QQuickWindow>
#include <cmath>

static QColor color_de(std::uint32_t c) {
    return QColor::fromRgba(c);
}

static QPen pluma(std::uint32_t c, double grosor) {
    if ((c >> 24) == 0 || grosor <= 0.0) {
        return QPen(Qt::NoPen);
    }
    QPen p(color_de(c));
    p.setWidthF(grosor);
    p.setCapStyle(Qt::FlatCap);
    p.setJoinStyle(Qt::RoundJoin);
    return p;
}

static QBrush pincel(std::uint32_t c) {
    if ((c >> 24) == 0) {
        return QBrush(Qt::NoBrush);
    }
    return QBrush(color_de(c));
}

static QFont letra(double tamano, int peso) {
    QFont f(QStringLiteral("Rubik"));
    f.setPixelSize(int(tamano + 0.5));
    f.setWeight(QFont::Weight(peso));
    return f;
}

static QPolygonF poligono(rust::Slice<const double> xy) {
    QPolygonF v;
    v.reserve(int(xy.size() / 2));
    for (std::size_t i = 0; i + 1 < xy.size(); i += 2) {
        v.append(QPointF(xy[i], xy[i + 1]));
    }
    return v;
}

void pintor_suave(QPainter& p, bool suave) {
    p.setRenderHint(QPainter::Antialiasing, suave);
    p.setRenderHint(QPainter::TextAntialiasing, true);
}

void pintor_guardar(QPainter& p) { p.save(); }
void pintor_restaurar(QPainter& p) { p.restore(); }

void pintor_recortar(QPainter& p, double x, double y, double w, double h) {
    p.setClipRect(QRectF(x, y, w, h), Qt::IntersectClip);
}

void pintor_zona(QPainter& p, std::array<double, 4>& zona) {
    // Qt recorta el pintor a lo que se pidió repintar; sin recorte, es todo el lienzo.
    QRectF r = p.hasClipping() ? p.clipBoundingRect() : QRectF(0, 0, p.device()->width(), p.device()->height());
    zona = {r.left(), r.top(), r.right(), r.bottom()};
}

void pintor_rect(QPainter& p, double x, double y, double w, double h, std::uint32_t color) {
    p.fillRect(QRectF(x, y, w, h), color_de(color));
}

void pintor_rect_redondo(QPainter& p, double x, double y, double w, double h, double radio, std::uint32_t relleno, std::uint32_t borde, double grosor) {
    p.setPen(pluma(borde, grosor));
    p.setBrush(pincel(relleno));
    // Un borde de 1 px va en el centro de los píxeles: si cae entre dos, se ve borroso.
    if (grosor == 1.0 && (borde >> 24) != 0) {
        double x0 = std::floor(x) + 0.5, y0 = std::floor(y) + 0.5;
        p.drawRoundedRect(QRectF(x0, y0, std::max(1.0, std::ceil(x + w) - 0.5 - x0), std::max(1.0, std::ceil(y + h) - 0.5 - y0)), radio, radio);
        return;
    }
    p.drawRoundedRect(QRectF(x, y, w, h), radio, radio);
}

void pintor_linea(QPainter& p, double x1, double y1, double x2, double y2, std::uint32_t color, double grosor) {
    p.setPen(pluma(color, grosor));
    p.drawLine(QPointF(x1, y1), QPointF(x2, y2));
}

void pintor_circulo(QPainter& p, double cx, double cy, double r, std::uint32_t relleno, std::uint32_t borde, double grosor) {
    p.setPen(pluma(borde, grosor));
    p.setBrush(pincel(relleno));
    p.drawEllipse(QPointF(cx, cy), r, r);
}

void pintor_arco(QPainter& p, double cx, double cy, double r, double desde, double largo, std::uint32_t color, double grosor) {
    QPen q = pluma(color, grosor);
    q.setCapStyle(Qt::RoundCap);
    p.setPen(q);
    p.setBrush(Qt::NoBrush);
    // Grados, en sentido de las agujas del reloj desde las 3 (como en cairo con y hacia abajo).
    p.drawArc(QRectF(cx - r, cy - r, 2 * r, 2 * r), int(-desde * 16.0), int(-largo * 16.0));
}

void pintor_poligono(QPainter& p, rust::Slice<const double> xy, std::uint32_t relleno) {
    p.setPen(Qt::NoPen);
    p.setBrush(pincel(relleno));
    p.drawPolygon(poligono(xy));
}

void pintor_polilinea(QPainter& p, rust::Slice<const double> xy, std::uint32_t color, double grosor) {
    QPen q = pluma(color, grosor);
    q.setCapStyle(Qt::RoundCap);
    p.setPen(q);
    p.setBrush(Qt::NoBrush);
    p.drawPolyline(poligono(xy));
}

void pintor_texto(QPainter& p, double x, double y, double w, double h, rust::Str texto, std::uint32_t color, double tamano, int peso, int alineacion) {
    QFont f = letra(tamano, peso);
    p.setFont(f);
    p.setPen(color_de(color));
    QString s = QString::fromUtf8(texto.data(), int(texto.size()));
    QFontMetricsF m(f);
    // Si no entra, se corta con «…».
    s = m.elidedText(s, Qt::ElideRight, w);
    p.drawText(QRectF(x, y, w, h), alineacion, s);
}

double pintor_ancho_texto(QPainter& p, rust::Str texto, double tamano, int peso) {
    (void)p;
    QFontMetricsF m(letra(tamano, peso));
    return m.horizontalAdvance(QString::fromUtf8(texto.data(), int(texto.size())));
}

void pintor_imagen(QPainter& p, double x, double y, double w, double h, rust::Slice<const std::uint8_t> argb, int ancho, int alto) {
    if (ancho <= 0 || alto <= 0 || argb.size() < std::size_t(ancho) * std::size_t(alto) * 4) {
        return;
    }
    QImage img(argb.data(), ancho, alto, ancho * 4, QImage::Format_ARGB32_Premultiplied);
    p.drawImage(QRectF(x, y, w, h), img);
}

bool pintor_imagen_archivo(QPainter& p, double x, double y, double w, double h, rust::Str ruta) {
    // Las imágenes ya leídas quedan en memoria (las miniaturas de los videos se repiten mucho).
    static QHash<QString, QImage> cache;
    QString r = QString::fromUtf8(ruta.data(), int(ruta.size()));
    auto it = cache.find(r);
    if (it == cache.end()) {
        if (cache.size() > 600) {
            cache.clear();
        }
        QImage img(r);
        if (img.isNull()) {
            return false;
        }
        it = cache.insert(r, img);
    }
    p.drawImage(QRectF(x, y, w, h), *it);
    return true;
}

namespace {

// ¿El campo donde se escribe? (los TextField y el número de los SpinBox son QQuickTextInput)
bool es_texto(const QQuickItem* i) {
    return i && (i->inherits("QQuickTextInput") || i->inherits("QQuickTextEdit"));
}

// Un campo de texto se queda con las teclas (y con ellas el espacio, la R…) hasta que pierde el
// foco. En QML un clic en otro lado no se lo quita: acá se le quita al hacer clic afuera, con Enter
// o Escape, y si quedó escondido (el título de la canción nueva, al abrirse la canción).
class SoltarFoco : public QObject {
public:
    using QObject::QObject;

protected:
    bool eventFilter(QObject* o, QEvent* ev) override {
        switch (ev->type()) {
        case QEvent::MouseButtonPress: {
            auto* v = qobject_cast<QQuickWindow*>(o);
            QQuickItem* f = v ? v->activeFocusItem() : nullptr;
            if (es_texto(f) && !f->contains(f->mapFromScene(static_cast<QMouseEvent*>(ev)->scenePosition()))) {
                f->setFocus(false, Qt::MouseFocusReason);
            }
            break;
        }
        case QEvent::ShortcutOverride: {
            auto* f = qobject_cast<QQuickItem*>(QGuiApplication::focusObject());
            if (es_texto(f) && !f->isVisible()) {
                f->setFocus(false, Qt::OtherFocusReason);
                return true;
            }
            break;
        }
        case QEvent::KeyPress: {
            const int t = static_cast<QKeyEvent*>(ev)->key();
            auto* f = qobject_cast<QQuickItem*>(o);
            if ((t == Qt::Key_Return || t == Qt::Key_Enter || t == Qt::Key_Escape) && f && f->inherits("QQuickTextInput")) {
                // Después de que el campo atienda la tecla (aceptar, buscar, cerrar la ventana).
                QMetaObject::invokeMethod(f, [p = QPointer<QQuickItem>(f)] {
                    if (p && p->hasActiveFocus()) {
                        p->setFocus(false, Qt::OtherFocusReason);
                    }
                }, Qt::QueuedConnection);
            }
            break;
        }
        default:
            break;
        }
        return QObject::eventFilter(o, ev);
    }
};

} // namespace

void preparar_app(rust::Slice<const std::uint8_t> letra) {
    QFontDatabase::addApplicationFontFromData(QByteArray(reinterpret_cast<const char*>(letra.data()), qsizetype(letra.size())));
    qApp->installEventFilter(new SoltarFoco(qApp));
    // El escritorio une la ventana con su lanzador (ícono y nombre) por este nombre.
    QGuiApplication::setDesktopFileName(QStringLiteral("quantum-daw"));
}
