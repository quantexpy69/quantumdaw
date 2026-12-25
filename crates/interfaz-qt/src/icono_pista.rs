//! `IconoPista`: un ítem de QML que dibuja el ícono de una pista (para la vista previa en los
//! menús y en la ventana de agregar pistas), con los mismos dibujos de la cabecera.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qpainter.h");
        type QPainter = cxx_qt_lib::QPainter;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qcolor.h");
        type QColor = cxx_qt_lib::QColor;
    }

    unsafe extern "C++Qt" {
        include!(<QtQuick/QQuickPaintedItem>);
        type QQuickPaintedItem = crate::arreglo::qobject::QQuickPaintedItem;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QQuickPaintedItem]
        #[qproperty(QString, clave)]
        #[qproperty(QColor, color)]
        type IconoPista = super::IconoPistaRust;

        #[cxx_override]
        unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter);
        #[inherit]
        fn width(self: &Self) -> f64;
        #[inherit]
        fn height(self: &Self) -> f64;
    }

    impl cxx_qt::Constructor<()> for IconoPista {}
}

impl cxx_qt::Constructor<()> for qobject::IconoPista {
    type BaseArguments = ();
    type InitializeArguments = ();
    type NewArguments = ();
    fn route_arguments(_: ()) -> ((), (), ()) {
        ((), (), ())
    }
    fn new(_: ()) -> IconoPistaRust {
        IconoPistaRust { clave: cxx_qt_lib::QString::default(), color: cxx_qt_lib::QColor::from_rgb(240, 134, 45) }
    }
}

use core::pin::Pin;
use cxx_qt_lib::{QColor, QPainter, QString};

pub struct IconoPistaRust {
    clave: QString,
    color: QColor,
}

impl qobject::IconoPista {
    unsafe fn paint(self: Pin<&mut Self>, painter: *mut QPainter) {
        let Some(mut p) = (unsafe { crate::pintor::Pintor::de(painter) }) else { return };
        let c = self.color();
        let argb = 0xFF00_0000 | (c.red() as u32) << 16 | (c.green() as u32) << 8 | c.blue() as u32;
        let t = self.width().min(self.height());
        crate::iconos::dibujar(&mut p, &self.clave().to_string(), (self.width() - t) / 2.0, (self.height() - t) / 2.0, t, argb);
    }
}
