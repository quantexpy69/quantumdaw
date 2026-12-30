#include "interfaz-qt/src/lienzo.h"
#include <QtCore/QCoreApplication>
#include <QtCore/QElapsedTimer>
#include <QtCore/QHashFunctions>
#include <QtCore/QSemaphore>
#include <QtCore/QThread>
#include <QtCore/QThreadPool>
#include <QtGui/QPainter>
#include <QtQuick/QQuickWindow>
#include <QtQuick/QSGSimpleTextureNode>
#include <QtQuick/QSGTexture>
#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdio>
#include "interfaz-qt/src/pintor.h"

namespace {

// El lado de cada cuadrito, en píxeles de la pantalla.
constexpr int LADO = 256;

struct Cuadro {
    QSGSimpleTextureNode* nodo = nullptr;
    std::size_t huella = 0;
    bool pintado = false;
};

struct NodoLienzo : QSGNode {
    int columnas = 0, filas = 0;
    double escala = 0;
    std::vector<Cuadro> cuadros;
};

struct Trabajo {
    int indice;
    QRect px; // en píxeles de la pantalla
    QRectF r; // en unidades de la vista
    std::vector<int> ordenes;
    std::size_t huella = 0;
    QImage imagen;
};

// Los ayudantes para dibujar: quedan vivos (cada uno guarda las letras que ya usó).
QThreadPool& ayudantes() {
    static QThreadPool* p = [] {
        auto* p = new QThreadPool;
        p->setMaxThreadCount(std::clamp(QThread::idealThreadCount() / 2, 1, 6));
        p->setExpiryTimeout(-1);
        // Terminan con la aplicación, antes que las letras de Qt.
        qAddPostRoutine([] { ayudantes().setExpiryTimeout(0); ayudantes().clear(); ayudantes().waitForDone(); });
        return p;
    }();
    return *p;
}

// Hace f(0) … f(n − 1) entre este hilo y los ayudantes; vuelve cuando terminaron todos.
template <class F>
void repartir(int n, const F& f) {
    std::atomic<int> sigue{0};
    auto tanda = [&] {
        for (int i; (i = sigue.fetch_add(1, std::memory_order_relaxed)) < n;) {
            f(i);
        }
    };
    const int otros = n <= 2 ? 0 : std::min(n - 1, ayudantes().maxThreadCount());
    QSemaphore listos;
    int pedidos = 0;
    for (int i = 0; i < otros; i++) {
        pedidos += ayudantes().tryStart([&] {
            tanda();
            listos.release();
        });
    }
    tanda();
    listos.acquire(pedidos);
}

std::size_t mezclar(std::size_t h, std::size_t v) {
    return h ^ (v + 0x9e3779b97f4a7c15ull + (h << 6) + (h >> 2));
}

void hacer_cuadro(const Lista& l, Trabajo& t, double escala) {
    t.imagen = QImage(t.px.size(), QImage::Format_ARGB32_Premultiplied);
    t.imagen.fill(Qt::transparent);
    QPainter p(&t.imagen);
    p.setRenderHint(QPainter::TextAntialiasing, true);
    p.setRenderHint(QPainter::SmoothPixmapTransform, l.suave);
    p.translate(-t.px.x(), -t.px.y());
    if (escala != 1.0) {
        p.scale(escala, escala);
    }
    QRectF recorte;
    bool suave = false;
    for (int i : t.ordenes) {
        const Orden& o = l.ordenes[std::size_t(i)];
        if (o.recorte != recorte) {
            recorte = o.recorte;
            p.setClipRect(recorte);
        }
        if (o.suave != suave) {
            suave = o.suave;
            p.setRenderHint(QPainter::Antialiasing, suave);
        }
        dibujar_orden(p, l, o);
    }
    p.end();
    // Como la quiere la tarjeta de video: si no, Qt la convierte después, en el hilo de la ventana.
    t.imagen.convertTo(QImage::Format_RGBA8888_Premultiplied);
}

} // namespace

void Lista::agregar(Orden o, const QRectF& caja) {
    // Un margen por los bordes suavizados.
    o.caja = caja.adjusted(-2, -2, 2, 2).intersected(recorte);
    if (o.caja.isEmpty()) {
        return;
    }
    o.suave = suave;
    o.recorte = recorte;
    const double d[] = {o.a[0], o.a[1], o.a[2], o.a[3], o.a[4], o.grosor, recorte.x(), recorte.y(), recorte.width(), recorte.height()};
    const std::uint32_t n[] = {o.relleno, o.borde, std::uint32_t(o.tipo), std::uint32_t(o.suave)};
    std::size_t h = qHashBits(d, sizeof d, qHashBits(n, sizeof n, 7));
    if (o.tipo == Orden::Poligono || o.tipo == Orden::Polilinea) {
        h = qHashBits(puntos.data() + o.i0, std::size_t(o.i1) * sizeof(QPointF), h);
    } else {
        h = mezclar(mezclar(h, std::size_t(o.i0)), std::size_t(o.i1));
        if (o.tipo == Orden::Texto) {
            h = qHash(textos[o.extra], h);
        } else if (o.tipo == Orden::Imagen) {
            h = mezclar(h, std::size_t(imagenes[o.extra].cacheKey()));
        }
    }
    o.huella = h;
    ordenes.push_back(o);
}

Lienzo::Lienzo(QQuickItem* padre) : QQuickItem(padre) {
    setFlag(ItemHasContents, true);
}

void Lienzo::update(const QRect& r) {
    if (r.isEmpty()) {
        todo = true;
    } else {
        sucio = sucio.united(r);
    }
    QQuickItem::update();
}

void Lienzo::geometryChange(const QRectF& nueva, const QRectF& vieja) {
    QQuickItem::geometryChange(nueva, vieja);
    if (nueva.size() != vieja.size()) {
        update();
    }
}

void Lienzo::itemChange(ItemChange c, const ItemChangeData& d) {
    if (c == ItemDevicePixelRatioHasChanged || (c == ItemVisibleHasChanged && d.boolValue)) {
        update();
    }
    QQuickItem::itemChange(c, d);
}

QSGNode* Lienzo::updatePaintNode(QSGNode* viejo, UpdatePaintNodeData*) {
    auto* nodo = static_cast<NodoLienzo*>(viejo);
    const double escala = window()->effectiveDevicePixelRatio();
    const int ancho = int(std::ceil(width() * escala)), alto = int(std::ceil(height() * escala));
    if (ancho <= 0 || alto <= 0) {
        delete nodo;
        todo = true;
        return nullptr;
    }
    const int columnas = (ancho + LADO - 1) / LADO, filas = (alto + LADO - 1) / LADO;
    if (!nodo || nodo->columnas != columnas || nodo->filas != filas || nodo->escala != escala) {
        delete nodo;
        nodo = new NodoLienzo;
        nodo->columnas = columnas;
        nodo->filas = filas;
        nodo->escala = escala;
        nodo->cuadros.resize(std::size_t(columnas) * std::size_t(filas));
        todo = true;
    }
    // Lo pedido, llevado a cuadritos enteros.
    int c0 = 0, c1 = columnas - 1, f0 = 0, f1 = filas - 1;
    if (!todo) {
        c0 = std::clamp(int(std::floor(sucio.left() * escala / LADO)), 0, columnas);
        f0 = std::clamp(int(std::floor(sucio.top() * escala / LADO)), 0, filas);
        c1 = std::min(int(std::ceil((sucio.right() + 1) * escala / LADO)) - 1, columnas - 1);
        f1 = std::min(int(std::ceil((sucio.bottom() + 1) * escala / LADO)) - 1, filas - 1);
    }
    todo = false;
    sucio = QRect();
    if (c1 < c0 || f1 < f0) {
        return nodo;
    }
    const double lado = LADO / escala;
    Lista lista(QRectF(c0 * lado, f0 * lado, (c1 - c0 + 1) * lado, (f1 - f0 + 1) * lado), antialiasing());
    static const bool medir = qEnvironmentVariableIsSet("QUANTUM_MEDIR");
    QElapsedTimer reloj;
    reloj.start();
    paint(&lista);
    const double anotar = double(reloj.nsecsElapsed()) / 1e6;

    // Qué órdenes tocan cada cuadrito.
    const int nc = c1 - c0 + 1, nf = f1 - f0 + 1;
    std::vector<Trabajo> trabajos(std::size_t(nc) * std::size_t(nf));
    for (int f = 0; f < nf; f++) {
        for (int c = 0; c < nc; c++) {
            Trabajo& t = trabajos[std::size_t(f * nc + c)];
            t.indice = (f + f0) * columnas + c + c0;
            t.px = QRect((c + c0) * LADO, (f + f0) * LADO, LADO, LADO).intersected(QRect(0, 0, ancho, alto));
            t.r = QRectF(t.px.x() / escala, t.px.y() / escala, t.px.width() / escala, t.px.height() / escala);
            t.huella = mezclar(std::size_t(t.px.width()), std::size_t(t.px.height()));
        }
    }
    for (std::size_t i = 0; i < lista.ordenes.size(); i++) {
        const Orden& o = lista.ordenes[i];
        const int a = std::max(int(std::floor(o.caja.left() / lado)) - c0, 0), b = std::min(int(std::floor(o.caja.right() / lado)) - c0, nc - 1);
        const int g = std::max(int(std::floor(o.caja.top() / lado)) - f0, 0), k = std::min(int(std::floor(o.caja.bottom() / lado)) - f0, nf - 1);
        for (int f = g; f <= k; f++) {
            for (int c = a; c <= b; c++) {
                Trabajo& t = trabajos[std::size_t(f * nc + c)];
                t.ordenes.push_back(int(i));
                if (o.tipo == Orden::Rect) {
                    // De un rectángulo liso cuenta solo lo que cae en el cuadrito: si crece por otro
                    // lado (el recuadro de elegir), este no cambió.
                    const QRectF r = QRectF(o.a[0], o.a[1], o.a[2], o.a[3]).intersected(o.recorte).intersected(t.r);
                    const double d[] = {r.x(), r.y(), r.width(), r.height()};
                    t.huella = qHashBits(d, sizeof d, mezclar(t.huella, o.relleno * 2ull + o.suave));
                } else {
                    t.huella = mezclar(t.huella, o.huella);
                }
            }
        }
    }
    trabajos.erase(std::remove_if(trabajos.begin(), trabajos.end(), [&](const Trabajo& t) {
        const Cuadro& c = nodo->cuadros[std::size_t(t.indice)];
        return c.pintado && c.huella == t.huella;
    }), trabajos.end());
    const double juntar = double(reloj.nsecsElapsed()) / 1e6;
    repartir(int(trabajos.size()), [&](int i) { hacer_cuadro(lista, trabajos[std::size_t(i)], escala); });
    const double dibujar = double(reloj.nsecsElapsed()) / 1e6;
    if (medir && dibujar > 3.0) {
        std::fprintf(stderr, "LIENZO %dx%d: %zu de %zu cuadritos, %zu órdenes, anotar %.1f, repartir %.1f, dibujar %.1f ms\n", ancho, alto, trabajos.size(),
            nodo->cuadros.size(), lista.ordenes.size(), anotar, juntar - anotar, dibujar - juntar);
    }
    for (Trabajo& t : trabajos) {
        Cuadro& c = nodo->cuadros[std::size_t(t.indice)];
        c.huella = t.huella;
        c.pintado = true;
        QSGTexture* x = window()->createTextureFromImage(t.imagen);
        if (!c.nodo) {
            c.nodo = new QSGSimpleTextureNode;
            c.nodo->setOwnsTexture(true);
            c.nodo->setFiltering(QSGTexture::Nearest);
            c.nodo->setTexture(x);
            nodo->appendChildNode(c.nodo);
        } else {
            c.nodo->setTexture(x);
        }
        c.nodo->setRect(t.r);
    }
    return nodo;
}
