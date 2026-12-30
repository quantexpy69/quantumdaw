#include "pintor.h"
#include <QtGui/QFont>
#include <QtGui/QFontMetricsF>
#include <QtGui/QImage>
#include <QtCore/QHash>
#include <QtCore/QPointer>
#include <QtGui/QFontDatabase>
#include <QtGui/QGuiApplication>
#include <QtGui/QKeyEvent>
#include <QtGui/QMouseEvent>
#include <QtCore/QElapsedTimer>
#include <QtCore/QTimer>
#include <QtQuick/QQuickItem>
#include <QtQuick/QQuickWindow>
#include <QtQuick/QSGRendererInterface>
#include <cmath>
#include <cstdio>
#include <memory>
#include <tuple>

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

// La letra de un tamaño y un peso. Cada hilo guarda las suyas: buscarla es lento.
static const QFont& letra(int tamano, int peso) {
    // (No se borra al salir: para entonces Qt ya soltó las letras.)
    static thread_local auto& hechas = *new QHash<int, QFont>;
    auto it = hechas.find(tamano * 1000 + peso);
    if (it == hechas.end()) {
        QFont f(QStringLiteral("Rubik"));
        f.setPixelSize(tamano);
        f.setWeight(QFont::Weight(peso));
        it = hechas.insert(tamano * 1000 + peso, f);
    }
    return *it;
}

static const QFontMetricsF& medidas(int tamano, int peso) {
    static thread_local auto& hechas = *new QHash<int, QFontMetricsF>;
    auto it = hechas.find(tamano * 1000 + peso);
    if (it == hechas.end()) {
        it = hechas.insert(tamano * 1000 + peso, QFontMetricsF(letra(tamano, peso)));
    }
    return *it;
}

static int entero(double tamano) { return int(tamano + 0.5); }

void pintor_suave(Lista& p, bool suave) { p.suave = suave; }
void pintor_guardar(Lista& p) { p.guardados.emplace_back(p.suave, p.recorte); }
void pintor_restaurar(Lista& p) {
    if (!p.guardados.empty()) {
        std::tie(p.suave, p.recorte) = p.guardados.back();
        p.guardados.pop_back();
    }
}

void pintor_recortar(Lista& p, double x, double y, double w, double h) {
    p.recorte = p.recorte.intersected(QRectF(x, y, std::max(w, 0.0), std::max(h, 0.0)));
}

void pintor_zona(Lista& p, std::array<double, 4>& zona) {
    zona = {p.zona.left(), p.zona.top(), p.zona.right(), p.zona.bottom()};
}

void pintor_rect(Lista& p, double x, double y, double w, double h, std::uint32_t color) {
    QRectF r = QRectF(x, y, w, h).normalized();
    if ((color >> 24) == 0 || r.isEmpty()) {
        return;
    }
    Orden o{Orden::Rect, false, {}, {}};
    o.a[0] = r.x(), o.a[1] = r.y(), o.a[2] = r.width(), o.a[3] = r.height();
    o.relleno = color;
    p.agregar(o, r);
}

void pintor_rect_redondo(Lista& p, double x, double y, double w, double h, double radio, std::uint32_t relleno, std::uint32_t borde, double grosor) {
    // Un borde de 1 px va en el centro de los píxeles: si cae entre dos, se ve borroso.
    if (grosor == 1.0 && (borde >> 24) != 0) {
        double x0 = std::floor(x) + 0.5, y0 = std::floor(y) + 0.5;
        w = std::max(1.0, std::ceil(x + w) - 0.5 - x0);
        h = std::max(1.0, std::ceil(y + h) - 0.5 - y0);
        x = x0;
        y = y0;
    }
    Orden o{Orden::Redondo, false, {}, {}};
    o.a[0] = x, o.a[1] = y, o.a[2] = w, o.a[3] = h, o.a[4] = radio;
    o.relleno = relleno, o.borde = borde, o.grosor = grosor;
    p.agregar(o, QRectF(x, y, w, h).normalized().adjusted(-grosor, -grosor, grosor, grosor));
}

void pintor_linea(Lista& p, double x1, double y1, double x2, double y2, std::uint32_t color, double grosor) {
    Orden o{Orden::Linea, false, {}, {}};
    o.a[0] = x1, o.a[1] = y1, o.a[2] = x2, o.a[3] = y2;
    o.borde = color, o.grosor = grosor;
    p.agregar(o, QRectF(QPointF(std::min(x1, x2), std::min(y1, y2)), QPointF(std::max(x1, x2), std::max(y1, y2))).adjusted(-grosor, -grosor, grosor, grosor));
}

void pintor_circulo(Lista& p, double cx, double cy, double r, std::uint32_t relleno, std::uint32_t borde, double grosor) {
    Orden o{Orden::Circulo, false, {}, {}};
    o.a[0] = cx, o.a[1] = cy, o.a[2] = r;
    o.relleno = relleno, o.borde = borde, o.grosor = grosor;
    const double m = r + grosor;
    p.agregar(o, QRectF(cx - m, cy - m, 2 * m, 2 * m));
}

void pintor_arco(Lista& p, double cx, double cy, double r, double desde, double largo, std::uint32_t color, double grosor) {
    Orden o{Orden::Arco, false, {}, {}};
    o.a[0] = cx, o.a[1] = cy, o.a[2] = r, o.a[3] = desde, o.a[4] = largo;
    o.borde = color, o.grosor = grosor;
    const double m = r + grosor;
    p.agregar(o, QRectF(cx - m, cy - m, 2 * m, 2 * m));
}

static void con_puntos(Lista& p, Orden o, rust::Slice<const double> xy) {
    const std::size_t n = xy.size() / 2;
    if (n < 2) {
        return;
    }
    o.i0 = int(p.puntos.size());
    o.i1 = int(n);
    double x0 = xy[0], x1 = x0, y0 = xy[1], y1 = y0;
    for (std::size_t i = 0; i < n; i++) {
        const double x = xy[2 * i], y = xy[2 * i + 1];
        x0 = std::min(x0, x), x1 = std::max(x1, x), y0 = std::min(y0, y), y1 = std::max(y1, y);
        p.puntos.emplace_back(x, y);
    }
    const double g = o.grosor;
    p.agregar(o, QRectF(QPointF(x0, y0), QPointF(x1, y1)).adjusted(-g, -g, g, g));
}

void pintor_poligono(Lista& p, rust::Slice<const double> xy, std::uint32_t relleno) {
    Orden o{Orden::Poligono, false, {}, {}};
    o.relleno = relleno;
    con_puntos(p, o, xy);
}

void pintor_polilinea(Lista& p, rust::Slice<const double> xy, std::uint32_t color, double grosor) {
    Orden o{Orden::Polilinea, false, {}, {}};
    o.borde = color, o.grosor = grosor;
    con_puntos(p, o, xy);
}

void pintor_texto(Lista& p, double x, double y, double w, double h, rust::Str texto, std::uint32_t color, double tamano, int peso, int alineacion) {
    Orden o{Orden::Texto, false, {}, {}};
    o.a[0] = x, o.a[1] = y, o.a[2] = w, o.a[3] = h, o.a[4] = alineacion;
    o.relleno = color, o.i0 = entero(tamano), o.i1 = peso;
    o.extra = int(p.textos.size());
    const QFontMetricsF& m = medidas(o.i0, peso);
    // Si no entra, se corta con «…».
    p.textos.append(m.elidedText(QString::fromUtf8(texto.data(), qsizetype(texto.size())), Qt::ElideRight, w));
    // Las letras pueden salir de una caja más baja que ellas.
    const double sobra = std::max(0.0, m.height() - h) + 2.0;
    p.agregar(o, QRectF(x, y, w, h).normalized().adjusted(-3, -sobra, 3, sobra));
}

double pintor_ancho_texto(Lista& p, rust::Str texto, double tamano, int peso) {
    (void)p;
    return medidas(entero(tamano), peso).horizontalAdvance(QString::fromUtf8(texto.data(), qsizetype(texto.size())));
}

static void con_imagen(Lista& p, double x, double y, double w, double h, const QImage& img) {
    Orden o{Orden::Imagen, false, {}, {}};
    o.a[0] = x, o.a[1] = y, o.a[2] = w, o.a[3] = h;
    o.extra = int(p.imagenes.size());
    p.imagenes.append(img);
    p.agregar(o, QRectF(x, y, w, h).normalized());
}

void pintor_imagen(Lista& p, double x, double y, double w, double h, rust::Slice<const std::uint8_t> argb, int ancho, int alto) {
    if (ancho <= 0 || alto <= 0 || argb.size() < std::size_t(ancho) * std::size_t(alto) * 4) {
        return;
    }
    // Una copia: se dibuja después de que Rust suelte la suya.
    con_imagen(p, x, y, w, h, QImage(argb.data(), ancho, alto, ancho * 4, QImage::Format_ARGB32_Premultiplied).copy());
}

bool pintor_imagen_archivo(Lista& p, double x, double y, double w, double h, rust::Str ruta) {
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
    con_imagen(p, x, y, w, h, *it);
    return true;
}

void dibujar_orden(QPainter& p, const Lista& l, const Orden& o) {
    const double* a = o.a;
    switch (o.tipo) {
    case Orden::Rect:
        p.fillRect(QRectF(a[0], a[1], a[2], a[3]), color_de(o.relleno));
        break;
    case Orden::Redondo:
        p.setPen(pluma(o.borde, o.grosor));
        p.setBrush(pincel(o.relleno));
        p.drawRoundedRect(QRectF(a[0], a[1], a[2], a[3]), a[4], a[4]);
        break;
    case Orden::Linea:
        p.setPen(pluma(o.borde, o.grosor));
        p.drawLine(QPointF(a[0], a[1]), QPointF(a[2], a[3]));
        break;
    case Orden::Circulo:
        p.setPen(pluma(o.borde, o.grosor));
        p.setBrush(pincel(o.relleno));
        p.drawEllipse(QPointF(a[0], a[1]), a[2], a[2]);
        break;
    case Orden::Arco: {
        QPen q = pluma(o.borde, o.grosor);
        q.setCapStyle(Qt::RoundCap);
        p.setPen(q);
        p.setBrush(Qt::NoBrush);
        // Grados, en sentido de las agujas del reloj desde las 3 (como en cairo con y hacia abajo).
        p.drawArc(QRectF(a[0] - a[2], a[1] - a[2], 2 * a[2], 2 * a[2]), int(-a[3] * 16.0), int(-a[4] * 16.0));
        break;
    }
    case Orden::Poligono:
        p.setPen(Qt::NoPen);
        p.setBrush(pincel(o.relleno));
        p.drawPolygon(l.puntos.data() + o.i0, o.i1);
        break;
    case Orden::Polilinea: {
        QPen q = pluma(o.borde, o.grosor);
        q.setCapStyle(Qt::RoundCap);
        p.setPen(q);
        p.setBrush(Qt::NoBrush);
        p.drawPolyline(l.puntos.data() + o.i0, o.i1);
        break;
    }
    case Orden::Texto:
        p.setFont(letra(o.i0, o.i1));
        p.setPen(color_de(o.relleno));
        p.drawText(QRectF(a[0], a[1], a[2], a[3]), int(a[4]), l.textos[o.extra]);
        break;
    case Orden::Imagen:
        p.drawImage(QRectF(a[0], a[1], a[2], a[3]), l.imagenes[o.extra]);
        break;
    }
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

// Con QUANTUM_MEDIR=1, cada segundo se escribe cómo va la ventana: su tamaño, los cuadros, lo que
// tardó cada uno (medio y el peor) y el salto más largo entre dos seguidos.
void medir_ventana(QQuickWindow* v) {
    struct Cuenta {
        QElapsedTimer cuadro, salto, segundo;
        int n = 0;
        double suma = 0, peor = 0, hueco = 0;
    };
    auto c = std::make_shared<Cuenta>();
    c->segundo.start();
    QObject::connect(v, &QQuickWindow::beforeSynchronizing, v, [c] { c->cuadro.start(); }, Qt::DirectConnection);
    QObject::connect(v, &QQuickWindow::frameSwapped, v, [c, v] {
        const double ms = double(c->cuadro.nsecsElapsed()) / 1e6;
        c->n++;
        c->suma += ms;
        c->peor = std::max(c->peor, ms);
        if (c->salto.isValid()) {
            c->hueco = std::max(c->hueco, double(c->salto.nsecsElapsed()) / 1e6);
        }
        c->salto.start();
        if (c->segundo.elapsed() >= 1000) {
            std::fprintf(stderr, "CUADROS %dx%d api %d: %.0f por segundo, %.1f ms cada uno, el peor %.1f, salto %.1f\n", v->width(), v->height(),
                int(v->rendererInterface()->graphicsApi()), c->n * 1000.0 / double(c->segundo.elapsed()), c->suma / c->n, c->peor, c->hueco);
            c->segundo.start();
            c->n = 0;
            c->suma = c->peor = c->hueco = 0;
        }
    }, Qt::DirectConnection);
}

} // namespace

void preparar_app(rust::Slice<const std::uint8_t> letra) {
    QFontDatabase::addApplicationFontFromData(QByteArray(reinterpret_cast<const char*>(letra.data()), qsizetype(letra.size())));
    qApp->installEventFilter(new SoltarFoco(qApp));
    if (qEnvironmentVariableIsSet("QUANTUM_MEDIR")) {
        QTimer::singleShot(500, qApp, [] {
            for (QWindow* w : QGuiApplication::allWindows()) {
                if (auto* v = qobject_cast<QQuickWindow*>(w)) {
                    medir_ventana(v);
                }
            }
        });
    }
    // El escritorio une la ventana con su lanzador (ícono y nombre) por este nombre.
    QGuiApplication::setDesktopFileName(QStringLiteral("quantum-daw"));
}
