#include "pintor.h"
#include <QtGui/QFont>
#include <QtGui/QFontMetricsF>
#include <QtGui/QImage>
#include <QtGui/QPainterPath>
#include <QtGui/QPolygonF>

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

void pintor_mover(QPainter& p, double dx, double dy) { p.translate(dx, dy); }

void pintor_rect(QPainter& p, double x, double y, double w, double h, std::uint32_t color) {
    p.fillRect(QRectF(x, y, w, h), color_de(color));
}

void pintor_rect_redondo(QPainter& p, double x, double y, double w, double h, double radio, std::uint32_t relleno, std::uint32_t borde, double grosor) {
    p.setPen(pluma(borde, grosor));
    p.setBrush(pincel(relleno));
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
