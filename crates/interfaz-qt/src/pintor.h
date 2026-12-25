// Pintor de QUANTUM: lo que el arreglo, el mixer y los editores dibujan desde Rust con QPainter
// (rellenos, bordes, círculos, polígonos, texto, imágenes). Los colores van como 0xAARRGGBB.
#pragma once
#include <QtGui/QPainter>
#include <array>
#include <cstdint>
#include "rust/cxx.h"

void pintor_suave(QPainter& p, bool suave);
void pintor_guardar(QPainter& p);
void pintor_restaurar(QPainter& p);
void pintor_recortar(QPainter& p, double x, double y, double w, double h);
void pintor_zona(QPainter& p, std::array<double, 4>& zona);
void preparar_app(rust::Slice<const std::uint8_t> letra);
void pintor_rect(QPainter& p, double x, double y, double w, double h, std::uint32_t color);
void pintor_rect_redondo(QPainter& p, double x, double y, double w, double h, double radio, std::uint32_t relleno, std::uint32_t borde, double grosor);
void pintor_linea(QPainter& p, double x1, double y1, double x2, double y2, std::uint32_t color, double grosor);
void pintor_circulo(QPainter& p, double cx, double cy, double r, std::uint32_t relleno, std::uint32_t borde, double grosor);
void pintor_arco(QPainter& p, double cx, double cy, double r, double desde, double largo, std::uint32_t color, double grosor);
void pintor_poligono(QPainter& p, rust::Slice<const double> xy, std::uint32_t relleno);
void pintor_polilinea(QPainter& p, rust::Slice<const double> xy, std::uint32_t color, double grosor);
void pintor_texto(QPainter& p, double x, double y, double w, double h, rust::Str texto, std::uint32_t color, double tamano, int peso, int alineacion);
double pintor_ancho_texto(QPainter& p, rust::Str texto, double tamano, int peso);
bool pintor_imagen_archivo(QPainter& p, double x, double y, double w, double h, rust::Str ruta);
void pintor_imagen(QPainter& p, double x, double y, double w, double h, rust::Slice<const std::uint8_t> argb, int ancho, int alto);
