// Pintor de QUANTUM: lo que el arreglo, el mixer y los editores anotan desde Rust para dibujar
// (rellenos, bordes, círculos, polígonos, texto, imágenes). Los colores van como 0xAARRGGBB.
#pragma once
#include <QtGui/QPainter>
#include <array>
#include <cstdint>
#include "rust/cxx.h"
#include "interfaz-qt/src/lienzo.h"

// Dibuja una orden de la lista (la llaman los ayudantes del lienzo, cada uno en su hilo).
void dibujar_orden(QPainter& p, const Lista& l, const Orden& o);

void pintor_suave(Lista& p, bool suave);
void pintor_guardar(Lista& p);
void pintor_restaurar(Lista& p);
void pintor_recortar(Lista& p, double x, double y, double w, double h);
void pintor_zona(Lista& p, std::array<double, 4>& zona);
void preparar_app(rust::Slice<const std::uint8_t> letra);
void pintor_rect(Lista& p, double x, double y, double w, double h, std::uint32_t color);
void pintor_rect_redondo(Lista& p, double x, double y, double w, double h, double radio, std::uint32_t relleno, std::uint32_t borde, double grosor);
void pintor_linea(Lista& p, double x1, double y1, double x2, double y2, std::uint32_t color, double grosor);
void pintor_circulo(Lista& p, double cx, double cy, double r, std::uint32_t relleno, std::uint32_t borde, double grosor);
void pintor_arco(Lista& p, double cx, double cy, double r, double desde, double largo, std::uint32_t color, double grosor);
void pintor_poligono(Lista& p, rust::Slice<const double> xy, std::uint32_t relleno);
void pintor_polilinea(Lista& p, rust::Slice<const double> xy, std::uint32_t color, double grosor);
void pintor_texto(Lista& p, double x, double y, double w, double h, rust::Str texto, std::uint32_t color, double tamano, int peso, int alineacion);
double pintor_ancho_texto(Lista& p, rust::Str texto, double tamano, int peso);
bool pintor_imagen_archivo(Lista& p, double x, double y, double w, double h, rust::Str ruta);
void pintor_imagen(Lista& p, double x, double y, double w, double h, rust::Slice<const std::uint8_t> argb, int ancho, int alto);
