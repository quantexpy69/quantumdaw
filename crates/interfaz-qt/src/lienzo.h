// El lienzo de QUANTUM: la base de las vistas que se dibujan desde Rust (arreglo, piano roll, mixer,
// editores). La vista anota lo que hay que dibujar en una lista de órdenes; el lienzo la reparte en
// cuadritos, rehace solo los que cambiaron, entre varios núcleos, y copia a la tarjeta de video solo
// esos. Así lo que cuesta depende de lo que cambia, y no del tamaño de la ventana.
#pragma once
#include <QtCore/QRect>
#include <QtCore/QString>
#include <QtCore/QStringList>
#include <QtCore/QList>
#include <QtGui/QImage>
#include <QtQuick/QQuickItem>
#include <cstdint>
#include <vector>

// Una orden de dibujo, con su recorte y la zona que toca.
struct Orden {
    enum Tipo : std::uint8_t { Rect, Redondo, Linea, Circulo, Arco, Poligono, Polilinea, Texto, Imagen };
    Tipo tipo;
    bool suave;
    QRectF caja;
    QRectF recorte;
    double a[5] = {0, 0, 0, 0, 0};
    double grosor = 0;
    std::uint32_t relleno = 0, borde = 0;
    int i0 = 0, i1 = 0; // tamaño y peso de la letra · primer punto y cuántos
    int extra = -1;     // el texto o la imagen
    std::size_t huella = 0;
};

// La lista de órdenes de una vista.
class Lista {
public:
    Lista(const QRectF& zona, bool suave) : zona(zona), suave(suave), recorte(zona) {}
    void agregar(Orden o, const QRectF& caja);

    QRectF zona;
    bool suave;
    QRectF recorte;
    std::vector<std::pair<bool, QRectF>> guardados;
    std::vector<Orden> ordenes;
    std::vector<QPointF> puntos;
    QStringList textos;
    QList<QImage> imagenes;
};

class Lienzo : public QQuickItem {
    Q_OBJECT
public:
    explicit Lienzo(QQuickItem* padre = nullptr);
    // Pide redibujar un pedazo (vacío: todo).
    void update(const QRect& r = QRect());
    virtual void paint(Lista* lista) = 0;

protected:
    QSGNode* updatePaintNode(QSGNode* viejo, UpdatePaintNodeData*) override;
    void geometryChange(const QRectF& nueva, const QRectF& vieja) override;
    void itemChange(ItemChange c, const ItemChangeData& d) override;

private:
    QRect sucio;
    bool todo = true;
};
