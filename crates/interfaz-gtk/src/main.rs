//! QUANTUM en GTK 4: la ventana principal con la barra de menús completa, la barra superior con los
//! íconos de QUANTUM y el motor de audio real (transporte, metrónomo, tempo y métrica).
//!
//! Lo que necesita la canción cargada (abrir, guardar, editar pistas) aparece en los menús pero
//! desactivado hasta la etapa 0, parte 2, del roadmap (docs/roadmap-gtk.md).
mod agregar_pistas;
mod arreglo;
mod biblioteca;
mod en_linea;
mod inicio;
mod menu;
mod iconos_pista;
mod mixer;
mod efectos_ui;
mod inspector;
mod commit_ui;
mod dialogo;
mod presets_pista_ui;
mod exportar;
mod preferencias;
mod patron;
mod perilla;
mod midi_fx_ui;
mod pianoroll;
mod rack;
mod teclado;
mod editores;
mod editor_audio;
mod master;
mod region_ui;
mod separar_ui;
mod sync_ui;
mod afinacion_ui;
mod color_ui;
mod suave;
mod medir;
mod onda;
mod botones;

use gtk::prelude::*;
use gtk::{Align, Application, ApplicationWindow, Box as Caja, Button, CssProvider, Image, Label, Orientation, ToggleButton, gdk, gio, glib};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, atomic::Ordering::Relaxed},
};

const ID: &str = "app.quantum.daw.gtk";

/// Colores de QUANTUM (los de `tema.slint`). Todo en la misma grilla: cápsulas de 36 px, botones de
/// 28 px con radio de 7 px, íconos de 16 px.
const TEMA: &str = r#"
window.inicio-ventana { background: transparent; }
.inicio-marco { background: #202020; border-radius: 6px; border: 1px solid rgba(240,134,45,0.5); margin: 10px; box-shadow: 0 8px 30px rgba(0,0,0,0.55); }
/* Todas las ventanas (la principal, el inicio, preferencias, exportar, avisos…) con el mismo
   fondo, letra y barra de título: una sola familia. */
window, window.quantum {
    background: #202020;
    color: #E4E4E4;
    font-family: "Rubik", "Noto Sans", sans-serif;
    font-size: 12px;
}
/* Base pareja para todos los controles: misma altura, mismo radio, misma letra. */
button { min-height: 26px; border-radius: 3px; font-size: 12px; padding: 0 10px; }
button.chico { min-height: 24px; padding: 0 8px; font-size: 11.5px; }
dropdown > button { min-height: 26px; padding: 0 8px; }
spinbutton { min-height: 26px; }
spinbutton > button { min-height: 24px; min-width: 22px; padding: 0; }
entry { min-height: 26px; }
window.inicio-ventana { background: transparent; }
popover, popover label { font-family: "Rubik", "Noto Sans", sans-serif; }
headerbar { background: #202020; min-height: 32px; padding: 0 6px; border-bottom: 1px solid #000; box-shadow: none; }
headerbar .title { font-size: 12px; font-weight: 700; color: #E4E4E4; }
windowcontrols { border-spacing: 6px; }
windowcontrols button, button.circular { min-width: 24px; min-height: 24px; padding: 0; margin: 0; border-radius: 3px; background: #2A2A2A; border: 1px solid rgba(255,255,255,0.06); box-shadow: none; color: #BDBDBD; }
windowcontrols button:hover, button.circular:hover { background: #404040; color: #FFFFFF; }
windowcontrols button.close:hover, button.cerrar-ventana:hover { background: #B0413A; color: #FFFFFF; }
windowcontrols button image, button.circular image { -gtk-icon-size: 12px; }
/* Los botones de solo icono, cuadrados y del mismo tamaño que los demás. */
button.image-button { min-width: 26px; padding: 0; }
/* Menús y listas desplegables: un solo estilo, resaltado suave al pasar el mouse. */
popover > contents { background: #2A2A2A; border: 1px solid rgba(255,255,255,0.10); border-radius: 3px; box-shadow: 0 8px 28px rgba(0,0,0,0.5); padding: 4px; }
popover listview, popover list, popover scrolledwindow, popover viewport { background: transparent; }
popover listview > row, popover list > row { padding: 5px 10px; border-radius: 3px; min-height: 22px; color: #E0E0E0; outline: none; box-shadow: none; }
popover listview > row label, popover list > row label, popover modelbutton label { font-size: 12px; }
popover listview > row image { -gtk-icon-size: 12px; }
popover listview > row:hover, popover list > row:hover { background: rgba(255,255,255,0.07); }
popover listview > row:selected, popover list > row:selected { background: #F0862D; color: #FFFFFF; }
popover listview > row:focus, popover list > row:focus { outline: none; }
popover modelbutton { padding: 6px 10px; border-radius: 3px; min-height: 24px; }
popover modelbutton:hover { background: rgba(255,255,255,0.07); }
popovermenubar { background: transparent; padding: 0 6px; border-bottom: 1px solid rgba(255,255,255,0.05); }
popovermenubar > item { padding: 4px 10px; border-radius: 3px; color: #CFCFCF; }
popovermenubar > item:selected { background: rgba(255,255,255,0.08); color: white; }
.barra { padding: 2px 8px; min-height: 56px; background: #2A2A2A; border-bottom: 1px solid rgba(240,134,45,0.45); box-shadow: 0 2px 6px rgba(0,0,0,0.35); }
.logo { font-size: 15px; font-weight: 800; letter-spacing: 1.5px; }
.version { font-size: 9px; color: #6A6A6A; }
/* Grupos de una franja continua: sin cajas propias, separados por una línea fina. */
.capsula {
    min-height: 36px;
    background: transparent;
    border: none;
    border-right: 1px solid rgba(255,255,255,0.08);
    border-radius: 0;
    padding: 0 8px;
}
.capsula > button, .capsula > menubutton > button {
    min-height: 28px;
    min-width: 28px;
    padding: 0 6px;
    margin: 4px 1px;
    border-radius: 3px;
    border: none;
    box-shadow: none;
    background: transparent;
    color: #CFCFCF;
    font-weight: 600;
}
.capsula > button:hover, .capsula > menubutton > button:hover { background: rgba(255,255,255,0.08); }
.capsula > button:checked { background: #F0862D; color: #FFFFFF; }
.capsula > button.ambar:checked { background: #d9a43a; }
.capsula > button.play { background: #F0862D; min-width: 34px; border-radius: 3px; }
.capsula > button.grabar:checked { background: #d9473e; }
.separador { min-width: 1px; margin: 9px 3px; background: rgba(255,255,255,0.10); }
.rejilla { font-size: 10px; font-weight: 700; }
.visor {
    min-height: 36px;
    background: transparent;
    border: none;
    border-right: 1px solid rgba(255,255,255,0.08);
    border-radius: 0;
    padding: 0 12px;
}
.valor { font-size: 15px; font-weight: 800; font-feature-settings: "tnum"; }
.valor.sonando { color: #4cc38a; }
.leyenda { font-size: 9.5px; font-weight: 700; letter-spacing: 1px; color: #7A7A7A; }
/* Paneles pegados entre sí, separados por líneas finas (sin márgenes ni bordes redondeados). */
.panel {
    background: #202020;
    border: none;
    border-right: 1px solid rgba(255,255,255,0.08);
    border-radius: 0;
    margin: 0;
}
.panel .titulo { font-size: 11px; font-weight: 800; letter-spacing: 1px; color: #8A8A8A; margin: 10px 12px; }
.grande { font-size: 18px; font-weight: 800; }
.centro .detalle { color: #8A8A8A; }
button.reciente { background: transparent; border: none; border-bottom: 1px solid rgba(255,255,255,0.11); border-radius: 0; padding: 4px 8px; min-height: 0; box-shadow: none; }
button.reciente:hover { background: rgba(255,255,255,0.07); }
.nombre { font-size: 11.5px; font-weight: 700; }
.info { color: #9A9A9A; font-size: 11px; }
.fila-pista { background: rgba(255,255,255,0.03); border: 1px solid rgba(255,255,255,0.07); border-radius: 3px; padding: 6px 12px; min-width: 440px; }
.fila-pista.elegida { background: rgba(240,134,45,0.22); border-color: rgba(240,134,45,0.7); }
button.ms { min-width: 24px; min-height: 22px; padding: 0; border-radius: 3px; font-size: 10px; font-weight: 800; background: rgba(255,255,255,0.05); border: 1px solid rgba(255,255,255,0.10); box-shadow: none; color: #CFCFCF; }
button.ms.mute:checked { background: #d9a43a; color: #1a1205; }
button.ms.solo:checked { background: #F0862D; color: #FFFFFF; }
.cursor-reproduccion { background: white; }
.arreglo { border-radius: 0; }
.transporte-barra { padding: 2px 8px; min-height: 60px; border-top: 1px solid rgba(240,134,45,0.45); background: #2A2A2A; box-shadow: 0 -2px 6px rgba(0,0,0,0.35); }
/* Franja de herramientas de edición sobre el arreglo. */
.barra-herr { padding: 2px 8px; min-height: 36px; background: #2A2A2A; border-bottom: 1px solid rgba(255,255,255,0.06); }
/* El grupo central (tiempo, transporte, loop) va en un recuadro de otro tono, como en la referencia. */
.transporte-centro { background: #313131; border: 1px solid rgba(240,134,45,0.28); border-radius: 3px; margin: 5px 0; box-shadow: inset 0 1px rgba(255,255,255,0.06); }
.capsula > button.play.sonando { background: #2fae6a; }
.capsula > button.play.sonando:hover { background: #38c27a; }
.biblio-reproductor { margin: 6px 8px 8px; padding: 6px; border-radius: 3px; background: rgba(255,255,255,0.03); border: 1px solid rgba(255,255,255,0.07); }
button.biblio-transporte { min-width: 26px; min-height: 26px; padding: 0; border-radius: 99px; background: rgba(255,255,255,0.06); border: none; box-shadow: none; }
button.biblio-transporte:hover { background: rgba(240,134,45,0.4); }
.transporte-centro > .visor:last-child, .transporte-centro > .capsula:last-child { border-right: none; }
/* Panel de efectos de la pista. */
.tarjeta-fx { background: rgba(255,255,255,0.035); border: 1px solid rgba(255,255,255,0.07); border-radius: 3px; padding: 6px 8px; }
.tarjeta-fx .nombre { font-weight: 700; font-size: 11.5px; color: #E4E4E4; }
.valor-fx { font-size: 10px; color: #CFCFCF; font-feature-settings: "tnum"; }
button.chico { min-height: 0; padding: 1px 8px; font-size: 10px; border-radius: 3px; }
.panel-efectos scale { min-height: 14px; padding: 0; }
.dato-valor { font-size: 13px; font-weight: 800; font-feature-settings: "tnum"; }
/* Inicio compacto: poco relleno, líneas finas y claras entre las partes. */
.inicio-cabecera { padding: 14px 14px 10px; border-bottom: 1px solid rgba(255,255,255,0.13); }
.inicio .grande { font-size: 20px; font-weight: 800; letter-spacing: 2px; }
.inicio .detalle { font-size: 10px; }
.pestanas button { padding: 2px 12px; min-height: 24px; border-radius: 3px; background: transparent; border: none; box-shadow: none; color: #BDBDBD; font-weight: 700; font-size: 11px; }
.pestanas button:checked { background: #F0862D; color: #FFFFFF; }
checkbutton check:checked, checkbutton radio:checked { background: #F0862D; border-color: #F0862D; color: white; }
scale highlight { background: #F0862D; border-color: #F0862D; box-shadow: none; }
scale slider { background: #E6E6E6; }
progressbar progress { background: #F0862D; }
.eleccion { background: rgba(255,255,255,0.05); border-radius: 3px; padding: 2px; }
.eleccion > button { background: transparent; border: none; box-shadow: none; border-radius: 3px; color: #BDBDBD; font-weight: 700; }
.eleccion > button:checked { background: #F0862D; color: #FFFFFF; }
.sync-barra { padding: 8px 12px; background: #232323; border-bottom: 1px solid rgba(255,255,255,0.07); }
.sync-cabeceras { background: #202020; border-right: 1px solid rgba(255,255,255,0.08); }
.sync-regla { background: #232323; }
.sync-cabecera { padding: 6px 10px; border-bottom: 1px solid rgba(255,255,255,0.08); }
.sync-cabecera checkbutton label { font-size: 11.5px; }
.sync-nombre { font-weight: 700; font-size: 12px; color: #E8E8E8; }
.sync-insignia { background: #F0862D; color: #FFFFFF; font-size: 9.5px; font-weight: 800; padding: 1px 7px; border-radius: 3px; }
.sync-abajo { padding: 10px 14px; background: #232323; border-top: 1px solid rgba(255,255,255,0.07); }
.sync-valor { font-weight: 700; color: #E8E8E8; font-feature-settings: "tnum"; }
.sync-estado { padding: 4px 14px 8px 14px; background: #232323; }
.sync-transporte { padding: 6px 12px; background: #1d1d1d; border-top: 1px solid rgba(255,255,255,0.07); }
button.sync-tr { min-width: 30px; min-height: 28px; padding: 0; }
button.sync-play { background: #F0862D; color: #FFFFFF; }
.sync-reloj { font-weight: 700; font-size: 14px; color: #E8E8E8; font-feature-settings: "tnum"; margin: 0 6px; min-width: 64px; }
button.sync-repetir:checked { background: #F0862D; color: #FFFFFF; }
button.azul { background: #F0862D; color: #FFFFFF; font-weight: 700; }
.pestanas-chicas button { padding: 2px 7px; font-size: 10.5px; min-width: 0; }
.pestanas button:checked, .pestanas-chicas button:checked { background: #F0862D; color: #FFFFFF; }
.rack-titulo { font-size: 11px; font-weight: 800; letter-spacing: 1px; color: #8A8A8A; margin-top: 4px; }
/* Matizar: barra de herramientas clara, botones solo con ícono, grandes y separados. */
.matizar-herramientas { background: #D9DCE1; border-radius: 4px; padding: 5px 6px; margin-top: 2px; }
.matizar-herramientas separator { background: #AEB4BC; min-width: 1px; }
button.matizar-herr { min-width: 38px; min-height: 34px; padding: 0; border-radius: 4px; background: #F4F5F7; color: #2B2F36; border: 1px solid #B9BEC6; box-shadow: none; }
button.matizar-herr:hover { background: #FFFFFF; }
button.matizar-herr:checked { background: #E8823A; color: #FFFFFF; border-color: #9A5520; }
.fx-tarjeta { background: #2A2A2A; border: 1px solid rgba(255,255,255,0.09); border-radius: 3px; box-shadow: 0 2px 8px rgba(0,0,0,0.35); }
.fx-cabecera { border-radius: 3px 9px 0 0; padding: 3px 4px; min-height: 28px; }
.fx-nombre { font-weight: 800; font-size: 12.5px; color: white; text-shadow: 0 1px 1px rgba(0,0,0,0.4); }
/* El instrumento, primero en la fila de dispositivos: cabecera naranja cálida. */
.instrumento-cabecera { background: linear-gradient(180deg, rgba(232,130,58,0.75), rgba(190,100,40,0.55)); border-bottom: 2px solid #E8823A; padding: 3px 8px; }
.instrumento-tarjeta { border-color: rgba(232,130,58,0.45); }
.fx-formato { font-size: 8.5px; font-weight: 800; color: rgba(255,255,255,0.85); background: rgba(0,0,0,0.25); border-radius: 4px; padding: 0 4px; }
button.fx-boton { min-width: 20px; min-height: 20px; padding: 1px; background: transparent; border: none; box-shadow: none; color: rgba(255,255,255,0.9); }
button.fx-boton:hover { background: rgba(0,0,0,0.2); }
menubutton.fx-boton > button { min-width: 20px; min-height: 20px; padding: 1px; background: transparent; border: none; box-shadow: none; color: rgba(255,255,255,0.9); }
menubutton.fx-boton > button:hover { background: rgba(0,0,0,0.2); }
button.fx-encendido { min-width: 20px; min-height: 20px; padding: 1px; border-radius: 99px; background: rgba(0,0,0,0.3); border: none; color: rgba(255,255,255,0.5); }
button.fx-encendido:checked { background: #FBE3CF; color: #B8621C; }
.fx-cuerpo { padding: 8px; }
button.fx-interruptor { font-size: 9.5px; min-height: 22px; padding: 0 6px; border-radius: 3px; }
button.fx-interruptor:checked { background: #F0862D; color: #FFFFFF; }
menubutton.fx-agregar > button { border: 2px dashed rgba(255,255,255,0.18); border-radius: 3px; background: rgba(255,255,255,0.02); color: #BDBDBD; font-weight: 700; }
menubutton.fx-agregar > button:hover { background: rgba(240,134,45,0.15); color: white; }
.ap-titulo { font-size: 13px; font-weight: 800; }
button.ap-tipo { padding: 8px 10px; border-radius: 3px; background: rgba(255,255,255,0.03); border: 1px solid rgba(255,255,255,0.06); box-shadow: none; }
button.ap-tipo:hover { background: rgba(255,255,255,0.07); }
button.ap-tipo:checked { background: rgba(240,134,45,0.22); border-color: rgba(240,134,45,0.8); }
.ap-nombre { font-weight: 800; font-size: 12px; }
button.ap-agregar { min-height: 32px; font-weight: 800; border-radius: 3px; }
button.ap-entrada { font-weight: 800; color: #F0862D; }
.insp-seccion { margin-top: 14px; padding-top: 10px; border-top: 1px solid rgba(255,255,255,0.08); font-size: 11.5px; letter-spacing: 1.2px; color: #9A9A9A; }
.inspector .info { font-size: 12.5px; color: #BBBBBB; }
.inspector dropdown, .inspector spinbutton, .inspector entry { font-size: 12.5px; min-height: 30px; }
.inspector button { font-size: 12px; }
.insp-tarjeta { border-radius: 4px; padding: 10px 16px 14px; margin-top: 6px; border: 1px solid #000; background: linear-gradient(#222225, #161618); box-shadow: inset 0 1px rgba(255,255,255,0.06), 0 2px 6px rgba(0,0,0,0.5); }
/* Botones del inspector: teclas de equipo, todas del mismo alto, oscuras; la activa, más clara. */
.inspector button, .inspector menubutton > button { min-height: 28px; min-width: 28px; padding: 0 10px; border-radius: 3px; border: 1px solid #000; background: linear-gradient(#303034, #1d1d20); box-shadow: inset 0 1px rgba(255,255,255,0.08); color: rgba(255,255,255,0.78); font-size: 11.5px; font-weight: 700; }
.inspector button:hover, .inspector menubutton > button:hover { background: linear-gradient(#3a3a3f, #242428); }
.inspector button:checked { background: linear-gradient(#5a5c62, #3f4045); color: #fff; box-shadow: inset 0 2px rgba(240,134,45,0.9); }
.inspector button.insp-power { min-width: 28px; padding: 0; border-radius: 3px; }
.insp-cabecera { padding: 2px 0 6px; }
.insp-valor { font-size: 12px; font-weight: 700; color: #E8E8E8; }
.insp-control-titulo { font-size: 10.5px; font-weight: 700; letter-spacing: 1px; color: rgba(255,255,255,0.65); }
.insp-tarjeta scale trough { min-height: 6px; border-radius: 3px; }
.inspector scale slider { min-width: 16px; min-height: 16px; margin: -6px; border-radius: 99px; background: #FBE3CF; border: none; box-shadow: 0 1px 3px rgba(0,0,0,0.5); }
.insp-tarjeta scale highlight { border-radius: 3px; }
.insp-fx-tarjeta { border-radius: 3px; padding: 2px 4px; background: rgba(240,134,45,0.10); border: 1px solid rgba(240,134,45,0.22); }
.insp-fx-tarjeta.apagado { background: rgba(255,255,255,0.03); border-color: rgba(255,255,255,0.08); }
.insp-cuenta { font-size: 11px; color: #8A8A8A; }
entry.insp-nombre { font-weight: 800; font-size: 17px; min-height: 32px; background: transparent; border: 1px solid transparent; box-shadow: none; }
entry.insp-nombre:focus-within { background: rgba(255,255,255,0.05); border-color: rgba(240,134,45,0.7); }
.insp-tipo { font-size: 11px; font-weight: 700; color: rgba(255,255,255,0.75); background: rgba(0,0,0,0.25); border-radius: 99px; padding: 2px 8px; }
.insp-slot { min-height: 30px; border-radius: 3px; }
.insp-slot:hover { background: rgba(255,255,255,0.04); }
.insp-num { font-size: 11px; font-weight: 700; color: #808080; }
button.insp-power { min-width: 18px; min-height: 18px; padding: 0; border-radius: 99px; background: transparent; border: none; box-shadow: none; color: rgba(255,255,255,0.3); }
button.insp-power:checked { color: #F0862D; }
button.insp-fx { min-height: 28px; padding: 0 8px; background: transparent; border: none; box-shadow: none; font-size: 13px; color: #FBE3CF; font-weight: 700; }
button.insp-fx:hover { background: rgba(240,134,45,0.15); }
button.insp-vacio, menubutton.insp-vacio > button { color: #F0862D; font-weight: 700; border: 1px dashed rgba(240,134,45,0.45); border-radius: 3px; background: transparent; min-height: 30px; }
.panel dropdown > button, .panel spinbutton, .panel entry { min-height: 24px; }
popover.menu-quantum > contents { padding: 6px; min-width: 250px; }
.menu-titulo { font-size: 10px; font-weight: 800; letter-spacing: 1px; color: #8A8A8A; padding: 4px 10px 6px; }
button.menu-opcion { min-height: 30px; padding: 0 10px; border-radius: 3px; background: transparent; border: none; box-shadow: none; font-size: 12.5px; color: #E4E4E4; }
button.menu-opcion:hover { background: rgba(240,134,45,0.28); color: white; }
.menu-icono { color: #F0862D; }
button.menu-peligro { color: #ff7a70; }
button.menu-peligro .menu-icono { color: #ff7a70; }
button.menu-peligro:hover { background: rgba(220,70,60,0.25); }
.menu-atajo { font-size: 10.5px; color: #7A7A7A; }
separator.menu-separador { margin: 4px 6px; background: rgba(255,255,255,0.08); min-height: 1px; }
button.imagen-pista { padding: 6px; border-radius: 3px; background: transparent; border: 1px solid transparent; box-shadow: none; min-width: 64px; }
button.imagen-pista:hover { background: rgba(255,255,255,0.06); border-color: rgba(240,134,45,0.6); }
.biblio-accesos button { min-width: 20px; min-height: 20px; padding: 2px 3px; }
.biblioteca-lista { background: transparent; font-size: 11px; }
.biblioteca-lista > row { min-height: 0; padding: 1px 0; border-radius: 3px; margin: 0 4px; color: #D8D8D8; }
.biblioteca-lista > row:hover { background: rgba(255,255,255,0.05); }
.biblioteca-lista > row:selected { background: #F0862D; color: #FFFFFF; }
.columna { padding: 10px 14px; }
.columna-derecha { border-left: 1px solid rgba(255,255,255,0.13); background: rgba(255,255,255,0.02); }
.inicio entry, .inicio spinbutton, .inicio dropdown > button { min-height: 26px; font-size: 11px; padding-top: 0; padding-bottom: 0; }
.inicio .info { font-size: 10.5px; }
button.primario { background: #F0862D; color: #FFFFFF; border: none; box-shadow: none; border-radius: 3px; padding: 3px 14px; min-height: 26px; font-weight: 700; font-size: 11px; }
button.primario:hover { background: #FBE3CF; }
.grupo-proyecto { padding: 6px 0; border-bottom: 1px solid rgba(255,255,255,0.11); }
button.fila-cancion { background: transparent; border: none; box-shadow: none; border-radius: 3px; padding: 2px 8px; min-height: 0; color: #D8D8D8; font-size: 11px; }
button.fila-cancion:hover { background: rgba(255,255,255,0.06); }
entry, spinbutton, dropdown > button { background: #313131; border: 1px solid rgba(255,255,255,0.10); border-radius: 3px; color: #E4E4E4; box-shadow: none; }
.estado { padding: 4px 12px; color: #8A8A8A; font-size: 10px; border-top: 1px solid rgba(255,255,255,0.07); }

/* ── Sistema de diseño (ver docs/diseno-quantum.md) ──
   Grises #000000 #202020 #2A2A2A #313131 #404040 #4A4A4A #555555; acento azul #F0862D (claro #FBE3CF, oscuro #B8621C)
  ; letra Rubik 14 / 12 / 10 / 9; esquinas 3 px; líneas finas; todos los botones del mismo
   alto (26 px, 20 px los chicos). */
window.quantum button, window.quantum menubutton > button, window.quantum dropdown > button { min-height: 26px; border-radius: 3px; font-size: 11px; }
window.quantum button.chico, window.quantum button.ms { min-height: 20px; font-size: 10px; }
button { background: #313131; border: 1px solid #4A4A4A; color: #CFCFCF; box-shadow: none; }
button:hover { background: #404040; }
button:checked { background: #F0862D; color: #FFFFFF; border-color: #F0862D; }
.capsula > button, .capsula > menubutton > button { min-width: 26px; min-height: 26px; margin: 5px 1px; border: none; background: transparent; }
.capsula > button:checked { background: #F0862D; color: #FFFFFF; }
.barra, .transporte-barra { border-color: #000000; box-shadow: none; }
.transporte-centro { border: 1px solid #4A4A4A; border-radius: 3px; box-shadow: none; }
.panel { background: #202020; border-right: 1px solid #000000; }
.panel .titulo, .menu-titulo, .rack-titulo, .leyenda, .insp-seccion { color: #8A8A8A; }
.panel .titulo { font-size: 10px; }
.nombre, .sync-nombre, .fx-nombre { font-size: 12px; }
.ap-titulo { font-size: 14px; }
.info, .menu-atajo, .estado { font-size: 10px; }
entry, spinbutton, dropdown > button { background: #2A2A2A; border: 1px solid #4A4A4A; border-radius: 3px; }
popover > contents { background: #2A2A2A; border: 1px solid #4A4A4A; border-radius: 3px; }
scale trough { background: #000000; border-radius: 3px; min-height: 4px; }
scale highlight { background: #F0862D; border-radius: 3px; }
.valor { color: #FBE3CF; }
.valor.sonando { color: #F0862D; }
/* Inspector: todos los controles del mismo alto (28 px) y las etiquetas en una columna pareja. */
.inspector button, .inspector menubutton > button, .inspector dropdown > button, .inspector entry, .inspector spinbutton { min-height: 28px; font-size: 11.5px; }
.inspector button.chico { min-height: 28px; font-size: 11.5px; padding: 0 10px; }
.inspector spinbutton > button { min-width: 28px; min-height: 28px; padding: 0; }
.inspector switch { margin: 2px 0; }
.inspector .info { font-size: 11.5px; }
.inspector entry.insp-nombre { font-size: 16px; min-height: 32px; }
/* Botones con ícono: todos cuadrados de 28 px, el ícono de 16 px centrado. */
button.icono, .capsula > button.icono { min-width: 28px; min-height: 28px; padding: 0; margin: 4px 1px; }
button.icono image { -gtk-icon-size: 16px; }
/* Controles de la ventana (cerrar, minimizar, maximizar): los tres iguales. */
windowcontrols button { min-width: 26px; min-height: 22px; padding: 0; margin: 0 1px; border-radius: 3px; background: #313131; border: 1px solid #1A1A1A; box-shadow: inset 0 1px rgba(255,255,255,0.06); color: #CFCFCF; }
windowcontrols button:hover { background: #4A4A4A; color: #FFFFFF; }
windowcontrols button.close:hover { background: #C0392B; border-color: #8E2A20; }
windowcontrols button image { -gtk-icon-size: 12px; }
/* Ventanas emergentes: secciones con su franja, etiquetas a la derecha y el pie con los botones. */
window.dialogo { background: #2A2A2A; }
.dialogo-seccion { background: #202020; border-top: 1px solid #1A1A1A; border-bottom: 1px solid #1A1A1A; padding: 5px 14px; font-size: 11px; font-weight: 700; color: #D8D8D8; }
.dialogo-grilla { margin: 10px 16px 12px; }
.dialogo-etiqueta { color: #A8A8A8; font-size: 11px; }
.dialogo-pie { padding: 10px 14px; border-top: 1px solid #1A1A1A; background: #2A2A2A; }
.dialogo list { background: #1F1F1F; border-radius: 3px; }
.dialogo list row { border-radius: 2px; }
.dialogo list row:hover { background: #333333; }
.dialogo list row:selected { background: #F0862D; color: #FFFFFF; }
button.dialogo-boton { min-width: 88px; min-height: 26px; }
button.primario, button.suggested-action { background: #F0862D; border-color: #B8621C; color: #FFFFFF; font-weight: 700; }
button.primario:hover, button.suggested-action:hover { background: #3A8BF5; }
/* El tema del sistema dibuja un círculo en el ícono de cerrar/minimizar/maximizar: se quita, el
   cuadrado lo da el botón. */
windowcontrols button > image { background: none; border-radius: 0; padding: 0; box-shadow: none; min-width: 0; min-height: 0; }
/* Interruptores, casillas, barras de avance: el mismo azul. */
switch { background: #4A4A4A; border: 1px solid #1A1A1A; }
switch:checked { background: #F0862D; border-color: #B8621C; }
switch slider { background: #E4E4E4; border: none; box-shadow: none; }
check:checked, radio:checked { background: #F0862D; border-color: #B8621C; color: #FFFFFF; }
progressbar progress { background: #F0862D; border-radius: 3px; }
progressbar trough { background: #000000; border-radius: 3px; }
/* Al abrir una canción: velo sobre la ventana y una tarjeta con la barra de avance. */
.carga-fondo { background: rgba(0, 0, 0, 0.55); }
.carga-tarjeta { background: #202020; border: 1px solid #3A3A3A; border-radius: 4px; padding: 20px 24px; }
.carga-titulo { font-size: 14px; font-weight: 600; color: #E4E4E4; }
.carga-paso { font-size: 12px; color: #9A9A9A; }
.carga-tarjeta progressbar trough, .carga-tarjeta progressbar progress { min-height: 8px; }
.carga-tarjeta progressbar text { font-size: 12px; color: #E4E4E4; }
/* Inspector minimalista: tarjeta plana con el color de la pista a la izquierda, botones R I M S
   grandes y parejos, barras de volumen y panorama con su lectura. */
.insp-tarjeta { background: #2A2A2A; border: 1px solid #1A1A1A; border-radius: 3px; box-shadow: none; padding: 10px 12px 12px; }
.insp-seccion { margin-top: 12px; padding: 5px 8px; border: none; background: #202020; border-top: 1px solid #1A1A1A; border-bottom: 1px solid #1A1A1A; font-size: 10.5px; letter-spacing: 1px; color: #BDBDBD; }
button.rims { min-height: 28px; min-width: 28px; padding: 0; font-size: 12px; font-weight: 800; background: #313131; border: 1px solid #1A1A1A; color: #CFCFCF; box-shadow: none; }
button.rims:hover { background: #404040; }
button.rims-r:checked { background: #D9433A; border-color: #A3302A; color: #FFFFFF; }
button.rims-i:checked { background: #3FA35C; border-color: #2E7A44; color: #FFFFFF; }
button.rims-m:checked { background: #E0A43A; border-color: #A87A27; color: #1A1205; }
button.rims-s:checked { background: #F0862D; border-color: #B8621C; color: #FFFFFF; }
window.quantum button.rims-redondo, window.quantum button.rims-redondo:checked, window.quantum button.rims-redondo:hover { min-width: 0; min-height: 0; padding: 0; border: none; background: none; box-shadow: none; border-radius: 50%; }
scale.insp-barra trough { min-height: 4px; background: #111111; border-radius: 2px; }
scale.insp-barra highlight { background: #F0862D; border-radius: 2px; }
scale.insp-barra slider { min-width: 14px; min-height: 14px; margin: -6px; border-radius: 3px; background: #E4E4E4; border: 1px solid #1A1A1A; box-shadow: none; }
.insp-lectura { font-size: 11px; font-weight: 700; color: #E4E4E4; background: #111111; border-radius: 3px; padding: 3px 6px; }
.inspector button.muestra-color { min-width: 14px; min-height: 14px; }
/* Botones de las barras: cuadrados con las esquinas apenas redondeadas, todos de 28 px de alto y
   con un fondo suave (se ven aunque estén apagados). El play, un poco más ancho. */
window.quantum .capsula > button, window.quantum .capsula > menubutton > button { border-radius: 3px; }
window.quantum .capsula > button.icono, window.quantum .capsula > button.icono:checked { min-width: 28px; min-height: 28px; padding: 0; margin: 4px 1px; background: rgba(255,255,255,0.05); }
window.quantum .capsula > button.icono:hover { background: rgba(255,255,255,0.14); }
window.quantum .capsula > button.icono:checked { background: #F0862D; color: #FFFFFF; }
window.quantum .capsula > button.icono.ambar:checked { background: #d9a43a; }
window.quantum .capsula > button.play { min-width: 34px; min-height: 28px; margin: 4px 2px; background: #F0862D; border-radius: 3px; }
window.quantum .capsula > button.play:hover { background: #F59A4A; }
window.quantum .capsula > button.grabar { box-shadow: inset 0 0 0 1.5px rgba(229,72,64,0.75); }
window.quantum .capsula > button.grabar:checked { background: #E54840; box-shadow: none; }
/* Secciones del inspector: una franja con una marca azul a la izquierda y el título claro. */
.insp-seccion { border-left: 3px solid #F0862D; color: #D0D0D0; font-weight: 800; }
/* Biblioteca: títulos de grupo en naranja claro con una línea debajo, filas con más aire y resaltado
   al pasar el mouse; pestañas cuadradas, como los botones de la barra. */
.biblioteca-lista .leyenda { color: #E9A56B; font-weight: 700; padding-bottom: 3px; border-bottom: 1px solid rgba(240,134,45,0.22); margin-top: 10px; margin-right: 8px; }
.biblioteca-lista > row { min-height: 22px; border-radius: 4px; margin: 0 4px; }
.biblioteca-lista > row:hover { background: rgba(255,255,255,0.06); }
window.quantum .pestanas button, window.quantum .pestanas-chicas button { border-radius: 3px; }
.panel .titulo { color: #CFCFCF; }
/* Letra pareja: los números de la barra y los títulos sin negrita exagerada (peso medio), las
   leyendas chicas y grises. */
.valor { font-size: 14px; font-weight: 500; color: #E6E6E6; }
.valor.sonando { color: #F0862D; }
.dato-valor { font-size: 12.5px; font-weight: 500; }
.leyenda { font-size: 9px; font-weight: 600; letter-spacing: 0.8px; color: #808080; }
.logo { font-weight: 700; }
.panel .titulo, .rack-titulo, .menu-titulo { font-weight: 700; }
.fx-nombre, .ap-nombre { font-weight: 600; }
entry.insp-nombre { font-weight: 600; }
/* Todo lo de las barras centrado en alto, a la misma línea. */
.barra > *, .barra-herr > *, .capsula > * { margin-top: 0; margin-bottom: 0; }
.capsula { min-height: 36px; }
/* Barra de herramientas en columna (a la izquierda del arreglo) y su agarre para moverla. */
.barra-herr.vertical { min-height: 0; min-width: 40px; padding: 6px 4px; border-bottom: none; border-right: 1px solid rgba(255,255,255,0.06); }
.barra-herr.vertical .capsula { border-right: none; border-bottom: 1px solid rgba(255,255,255,0.08); padding: 4px 0; }
.barra-herr.vertical .separador { min-height: 1px; min-width: 0; margin: 4px 6px; }
.agarre { margin: 0 4px; }
/* Inspector compacto (como el resto): filas de 24 px, rótulos grises chicos a la izquierda, valores
   en campos oscuros con el número en naranja, secciones en franjas oscuras, menos aire. */
.inspector { font-size: 11px; }
.inspector label { font-size: 11px; color: #B4B4B4; }
.inspector .info { font-size: 10.5px; color: #8E8E8E; }
window.quantum .inspector button, window.quantum .inspector menubutton > button, window.quantum .inspector dropdown > button, window.quantum .inspector entry, window.quantum .inspector spinbutton { min-height: 24px; font-size: 11px; background: #1A1A1A; border: 1px solid #111111; box-shadow: none; border-radius: 3px; }
window.quantum .inspector button:hover, window.quantum .inspector dropdown > button:hover { background: #262626; }
window.quantum .inspector button:checked { background: #F0862D; color: #141414; box-shadow: none; }
window.quantum .inspector spinbutton > button { min-height: 22px; min-width: 22px; border: none; background: transparent; }
.insp-tarjeta { background: #262626; border: 1px solid #161616; border-radius: 3px; padding: 8px 10px 10px; margin-top: 4px; }
.inspector label.insp-lectura { font-size: 11px; font-weight: 500; color: #F2A060; background: #141414; border-radius: 3px; padding: 2px 4px; min-width: 40px; }
.inspector label.insp-valor { font-size: 11px; font-weight: 500; color: #F2A060; }
.insp-tipo { font-size: 10px; font-weight: 600; border-radius: 3px; background: #141414; color: #B4B4B4; }
window.quantum .inspector entry.insp-nombre { font-size: 14px; font-weight: 600; min-height: 26px; background: transparent; border-color: transparent; }
window.quantum .inspector entry.insp-nombre:focus-within { background: #141414; border-color: rgba(240,134,45,0.7); }
window.quantum .inspector button.rims-redondo, window.quantum .inspector button.rims-redondo:checked, window.quantum .inspector button.rims-redondo:hover { background: none; border: none; min-height: 0; min-width: 0; padding: 0; }
.inspector label.insp-seccion { color: #A8A8A8; }
.insp-seccion { margin-top: 8px; padding: 4px 8px; background: #1A1A1A; border-top: 1px solid #111111; border-bottom: 1px solid #111111; border-left: 2px solid #F0862D; font-size: 9.5px; font-weight: 700; letter-spacing: 1px; color: #A8A8A8; }
window.quantum .inspector button.muestra-color { min-width: 12px; min-height: 12px; padding: 0; border-radius: 2px; }
.inspector switch { min-height: 16px; }
.inspector scale slider { min-width: 12px; min-height: 12px; margin: -5px; background: #E6E6E6; }
.inspector scale trough { min-height: 4px; background: #111111; }
/* Tarjetas de dispositivos: la cabecera es una franja vertical a la izquierda. */
.fx-cabecera.vertical { border-radius: 3px 0 0 3px; padding: 4px 2px; min-height: 0; border-bottom: none; }
.fx-cabecera.vertical button, .fx-cabecera.vertical menubutton > button { min-width: 20px; min-height: 20px; padding: 0; margin: 0; }
.instrumento-cabecera.vertical { background: linear-gradient(90deg, rgba(232,130,58,0.85), rgba(190,100,40,0.65)); border-bottom: none; border-right: 2px solid #E8823A; }
/* Barrita del alto de todas las pistas (abajo a la derecha del arreglo). */
scale.alto-todas { background: rgba(20,20,20,0.75); border-radius: 3px; padding: 6px 2px; }
scale.alto-todas trough { min-width: 4px; background: #111111; }
scale.alto-todas highlight { background: #F0862D; }
scale.alto-todas slider { min-width: 12px; min-height: 12px; margin: -5px; background: #E6E6E6; border-radius: 3px; }
.inspector label.insp-perilla-titulo { font-size: 9px; font-weight: 700; letter-spacing: 0.8px; color: #8E8E8E; }
"#;

/// Íconos de QUANTUM (los SVG de la interfaz de Slint), pintados del color de la barra y dibujados al
/// doble de tamaño para que se vean nítidos en pantallas HiDPI.
fn icono(nombre: &str) -> Image {
    let svg: &[u8] = match nombre {
        "inicio" => include_bytes!("../../interfaz/ui/iconos/inicio.svg"),
        "detener" => include_bytes!("../../interfaz/ui/iconos/detener.svg"),
        "reproducir" => include_bytes!("../../interfaz/ui/iconos/reproducir.svg"),
        "pausa" => include_bytes!("../../interfaz/ui/iconos/pausa.svg"),
        "grabar" => include_bytes!("../../interfaz/ui/iconos/grabar.svg"),
        "final" => include_bytes!("../../interfaz/ui/iconos/final.svg"),
        "loop" => include_bytes!("../../interfaz/ui/iconos/loop.svg"),
        "seguir" => include_bytes!("../../interfaz/ui/iconos/seguir.svg"),
        "puntero" => include_bytes!("../../interfaz/ui/iconos/puntero.svg"),
        "cuchilla" => include_bytes!("../../interfaz/ui/iconos/cuchilla.svg"),
        "borrar" => include_bytes!("../../interfaz/ui/iconos/borrar.svg"),
        "silenciar" => include_bytes!("../../interfaz/ui/iconos/silenciar.svg"),
        "lapiz" => include_bytes!("../../interfaz/ui/iconos/lapiz.svg"),
        "iman" => include_bytes!("../../interfaz/ui/iconos/iman.svg"),
        "inteligente" => include_bytes!("../../interfaz/ui/iconos/inteligente.svg"),
        "lupa-menos" => include_bytes!("../../interfaz/ui/iconos/lupa-menos.svg"),
        "lupa-mas" => include_bytes!("../../interfaz/ui/iconos/lupa-mas.svg"),
        "metronomo" => include_bytes!("../../interfaz/ui/iconos/metronomo.svg"),
        "inspector" => include_bytes!("../../interfaz/ui/iconos/inspector.svg"),
        "panel" => include_bytes!("../../interfaz/ui/iconos/panel.svg"),
        "biblioteca" => include_bytes!("../../interfaz/ui/iconos/biblioteca.svg"),
        "atras" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="#000"><path d="M7.5 3.6v8.8a.6.6 0 0 1-1 .5L1.3 8.5a.6.6 0 0 1 0-1l5.2-4.4a.6.6 0 0 1 1 .5zm7 0v8.8a.6.6 0 0 1-1 .5L8.3 8.5a.6.6 0 0 1 0-1l5.2-4.4a.6.6 0 0 1 1 .5z"/></svg>"##,
        "adelante" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="#000"><path d="M8.5 3.6v8.8a.6.6 0 0 0 1 .5l5.2-4.4a.6.6 0 0 0 0-1L9.5 3.1a.6.6 0 0 0-1 .5zm-7 0v8.8a.6.6 0 0 0 1 .5l5.2-4.4a.6.6 0 0 0 0-1L2.5 3.1a.6.6 0 0 0-1 .5z"/></svg>"##,
        "casa" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 7.5L8 3l5.5 4.5"/><path d="M4 6.5v7h8v-7"/><path d="M6.5 13.5v-4h3v4"/></svg>"##,
        "arreglo" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M2 4h6.5M10.5 4H14M2 8h3.5M7.5 8H14M2 12h9" stroke-width="2.2"/></svg>"##,
        "master" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 6h2.5l3.5-3v10l-3.5-3H2.5z"/><path d="M11 5.5a3.5 3.5 0 0 1 0 5"/><path d="M12.8 3.8a6 6 0 0 1 0 8.4"/></svg>"##,
        "punch" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3 3v10M13 3v10"/><path d="M5.5 8h5M8.5 5.5L11 8l-2.5 2.5"/></svg>"##,
        "cuenta" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M2.8 5.5l1.7-1.2v7.4"/><path d="M8 6a1.9 1.9 0 0 1 3.7.4c0 1.8-3.8 3-3.8 5.3h4"/></svg>"##,
        "rejilla" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="2.5" width="11" height="11" rx="1"/><path d="M6.2 2.5v11M9.8 2.5v11M2.5 6.2h11M2.5 9.8h11"/></svg>"##,
        "modo" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M2.5 5h11M2.5 11h11"/><circle cx="5.5" cy="5" r="1.6" fill="#000"/><circle cx="10.5" cy="11" r="1.6" fill="#000"/></svg>"##,
        "opciones" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><circle cx="3.5" cy="8" r="1.2" fill="#000"/><circle cx="8" cy="8" r="1.2" fill="#000"/><circle cx="12.5" cy="8" r="1.2" fill="#000"/></svg>"##,
        "ventana-aparte" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="2.5" y="4.5" width="9" height="9" rx="1"/><path d="M8 2.5h5.5V8M13.5 2.5L7.5 8.5"/></svg>"##,
        "carpeta" => include_bytes!("../../interfaz/ui/iconos/carpeta.svg"),
        "tomas" => br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="2.5" width="12" height="3.5" rx="0.8"/><path d="M3.5 9h9M3.5 12.5h9"/><path d="M6.5 8l1.5 1.5L9.5 8" stroke-width="1.3"/></svg>"##,
        "mixer" => include_bytes!("../../interfaz/ui/iconos/mixer.svg"),
        _ => b"",
    };
    let texto = String::from_utf8_lossy(svg).replace("#000", "#dfe3ea").replacen("<svg ", "<svg width=\"32\" height=\"32\" ", 1);
    let img = match gdk::Texture::from_bytes(&glib::Bytes::from_owned(texto.into_bytes())) {
        Ok(t) => Image::from_paintable(Some(&t)),
        Err(_) => Image::new(),
    };
    img.set_pixel_size(16);
    img
}

/// Los tres lugares de la barra de herramientas de edición y cómo pasarla de uno a otro.
#[derive(Clone)]
struct LugaresHerramientas {
    herramientas: Caja,
    capsula: Caja,
    arriba: Caja,
    arreglo: Caja,
    izquierda: Caja,
    izq_marco: gtk::Widget,
}

impl LugaresHerramientas {
    /// La deja en `lugar` ("arriba", "izquierda" o, si no, sobre el arreglo), de lado o en columna.
    fn mover(&self, lugar: &str) {
        if let Some(padre) = self.herramientas.parent().and_downcast::<Caja>() {
            padre.remove(&self.herramientas);
        }
        let (destino, orientacion) = match lugar {
            "arriba" => (&self.arriba, Orientation::Horizontal),
            "izquierda" => (&self.izquierda, Orientation::Vertical),
            _ => (&self.arreglo, Orientation::Horizontal),
        };
        self.herramientas.set_orientation(orientacion);
        self.capsula.set_orientation(orientacion);
        // En columna, cada botón centrado con su ancho (no estirado de lado a lado).
        let mut hijo = self.capsula.first_child();
        while let Some(h) = hijo {
            h.set_halign(if orientacion == Orientation::Vertical { Align::Center } else { Align::Fill });
            hijo = h.next_sibling();
        }
        destino.append(&self.herramientas);
        // La franja de arriba del arreglo y la columna solo se ven si tienen la barra.
        self.arreglo.set_visible(self.herramientas.parent().as_ref() == Some(self.arreglo.upcast_ref()));
        self.izq_marco.set_visible(self.herramientas.parent().as_ref() == Some(self.izquierda.upcast_ref()));
    }

    /// Qué lugar corresponde a soltarla en (x, y) de la ventana `raiz`.
    fn lugar_en(&self, raiz: &gtk::Root, x: f64, y: f64) -> &'static str {
        // Arriba: a la altura de la barra del transporte.
        if let Some(padre) = self.arriba.parent()
            && let Some(b) = padre.compute_bounds(raiz)
            && y <= (b.y() + b.height()) as f64 + 6.0
        {
            return "arriba";
        }
        // A la izquierda: en la franja de 90 px del borde izquierdo del centro.
        let centro = self.izq_marco.parent().and_then(|p| p.compute_bounds(raiz));
        if let Some(c) = centro
            && x <= c.x() as f64 + 90.0
            && y > c.y() as f64 - 40.0
        {
            return "izquierda";
        }
        "arreglo"
    }
}

/// Contenido de un botón con ícono y texto (los botones de texto también llevan su dibujo).
fn con_icono(icono_: &str, texto: &str) -> Caja {
    let c = Caja::new(Orientation::Horizontal, 5);
    c.append(&icono(icono_));
    c.append(&Label::new(Some(texto)));
    c
}

/// Cambia el texto de un botón de menú hecho con `con_icono` (conserva el ícono).
fn texto_menu(mb: &gtk::MenuButton, texto: &str) {
    match mb.child().and_then(|c| c.last_child()).and_downcast::<Label>() {
        Some(l) => l.set_text(texto),
        None => mb.set_label(texto),
    }
}

fn capsula() -> Caja {
    let c = Caja::new(Orientation::Horizontal, 0);
    c.add_css_class("capsula");
    c.set_valign(Align::Center);
    c
}

fn separador() -> Caja {
    let s = Caja::new(Orientation::Horizontal, 0);
    s.add_css_class("separador");
    s
}

/// Botón con ícono ligado a una acción (`app.algo` o `app.algo::valor`).
fn boton(icono_: &str, accion: &str, ayuda: &str) -> Button {
    let b = Button::new();
    b.add_css_class("icono");
    b.set_child(Some(&icono(icono_)));
    b.set_detailed_action_name(accion);
    b.set_tooltip_text(Some(ayuda));
    b
}

fn interruptor(icono_: &str, accion: &str, ayuda: &str) -> ToggleButton {
    let b = ToggleButton::new();
    b.add_css_class("icono");
    b.set_child(Some(&icono(icono_)));
    b.set_detailed_action_name(accion);
    b.set_tooltip_text(Some(ayuda));
    b
}

/// Visor de la barra: valor grande arriba y leyenda abajo, centrados.
fn visor(leyenda: &str, ancho: i32) -> (Caja, Label) {
    let c = Caja::new(Orientation::Vertical, 0);
    c.add_css_class("visor");
    c.set_valign(Align::Center);
    c.set_size_request(ancho, 36);
    let dentro = Caja::new(Orientation::Vertical, 0);
    dentro.set_valign(Align::Center);
    dentro.set_vexpand(true);
    let v = Label::new(None);
    v.add_css_class("valor");
    // Ancho fijo: que el valor cambie no reacomoda la barra.
    v.set_width_chars(((ancho - 24) / 9).max(3));
    v.set_max_width_chars(((ancho - 24) / 9).max(3));
    let l = Label::new(Some(leyenda));
    l.add_css_class("leyenda");
    dentro.append(&v);
    dentro.append(&l);
    c.append(&dentro);
    (c, v)
}

/// El motor de audio y sus flujos, que tienen que seguir vivos.
struct Motor {
    motor: Arc<engine::Engine>,
    _flujos: Box<dyn std::any::Any>,
}

/// Lo que comparten las acciones y el refresco.
/// Una foto para deshacer: tempo, métrica, pistas y la elegida.
#[derive(Clone)]
struct Foto {
    bpm: f32,
    metrica: (u32, u32),
    pistas: Vec<nucleo::pista::Pista>,
    elegida: Option<usize>,
    acordes: Vec<nucleo::acordes::Acorde>,
    grupos: Vec<nucleo::pista::Grupo>,
    marcadores: Vec<(f64, String)>,
    carpetas: Vec<nucleo::pista::Carpeta>,
    vcas: Vec<nucleo::pista::Vca>,
}

/// Audio importado: (nombre, ruta dentro de la canción, lo decodificado).
/// Más la pista de destino (si se soltó sobre una de audio) y desde qué segundo van.
type Importacion = std::sync::mpsc::Receiver<(Option<usize>, f64, Vec<(String, String, Result<Vec<[f32; 2]>, String>)>)>;

type Carga = std::sync::mpsc::Receiver<(PathBuf, Result<nucleo::cancion::Abierta, String>)>;

struct App {
    en_inicio: Cell<bool>,
    motor: Option<Motor>,
    bpm: Cell<f32>,
    metrica: Cell<(u32, u32)>,
    /// Canción que se está leyendo en otro hilo.
    cargando: RefCell<Option<Carga>>,
    /// Canción abierta (carpeta), si hay cambios sin guardar, metrónomo y loop.
    dir: RefCell<Option<PathBuf>>,
    cambios: Cell<bool>,
    metronomo: Cell<bool>,
    looping: Cell<bool>,
    /// Deshacer y rehacer (tempo y métrica); los cambios seguidos de tempo se juntan en uno.
    atras: RefCell<Vec<Foto>>,
    adelante: RefCell<Vec<Foto>>,
    ultimo_paso: Cell<Option<std::time::Instant>>,
    /// Pistas de la canción y la elegida.
    pistas: RefCell<Vec<nucleo::pista::Pista>>,
    elegida: Cell<Option<usize>>,
    importando: RefCell<Option<Importacion>>,
    /// Seguir la reproducción y qué hacer cuando cambian las pistas (redibujar el arreglo).
    seguir: Cell<bool>,
    /// Herramienta (0 puntero, 1 cuchilla, 2 goma, 3 silenciar, 4 lápiz), imán, paso de la rejilla
    /// (1 compás, 2 = 1/2, 4 = 1/4…) y la región elegida (pista, índice).
    herramienta: Cell<u8>,
    iman: Cell<bool>,
    rejilla: Cell<u32>,
    /// Modo de edición del arreglo (libre, rejilla, shuffle, spot); se guarda con la canción.
    modo_edicion: Cell<nucleo::barajar::ModoEdicion>,
    /// Herramienta inteligente: con el puntero, la mitad de arriba de una región marca un rango y la
    /// unión de dos regiones hace un fundido cruzado.
    inteligente: Cell<bool>,
    /// Punch: grabar solo dentro del rango marcado (o del loop).
    punch: Cell<bool>,
    /// Perillas MIDI escribiendo automatización: (pista, carril) → último frame escrito.
    escritura: RefCell<std::collections::HashMap<(usize, u8), u64>>,
    /// Trim: el último valor de cada perilla (pista, carril), para sumar lo que se movió.
    trim_previo: RefCell<std::collections::HashMap<(usize, u8), f32>>,
    region: Cell<Option<(usize, usize)>>,
    /// Región copiada (Ctrl+C / Ctrl+X) para pegar.
    portapapeles: RefCell<Option<engine::Clip>>,
    /// Teclados MIDI conectados (las conexiones tienen que seguir vivas) y sus nombres; hasta
    /// cuándo se ve encendida la luz MIDI.
    midi: RefCell<Option<Box<dyn std::any::Any>>>,
    midi_nombres: RefCell<Vec<String>>,
    /// Cuenta previa: encendida y cuántos compases.
    cuenta: Cell<bool>,
    cuenta_compases: Cell<u32>,
    al_cambiar: RefCell<Option<Rc<dyn Fn()>>>,
    /// Niveles de las pistas y del Master con su caída: se leen del motor una sola vez por cuadro
    /// y los usan el vúmetro de abajo, el mixer y las cabeceras del arreglo.
    niveles: RefCell<Vec<f32>>,
    nivel_master: Cell<f32>,
    /// La toma en curso (colas del motor y picos para la vista).
    grabacion: RefCell<nucleo::grabacion::Grabacion>,
    /// Ventanas propias de los plugins VST3 abiertas.
    ventanas: RefCell<nucleo::plugins::Ventanas>,
    /// Cadena de efectos copiada (para pegar en otra pista) y último autoguardado.
    cadena_copiada: RefCell<Vec<nucleo::cancion::CopiaFx>>,
    autoguardado: Cell<std::time::Instant>,
    /// Aviso para la barra de estado desde cualquier parte (el refresco lo muestra).
    aviso: RefCell<Option<String>>,
    /// Pista de acordes de la canción (de dónde a dónde, en segundos, y el cifrado).
    acordes: RefCell<Vec<nucleo::acordes::Acorde>>,
    /// Grupos de pistas (cada pista dice a cuál pertenece).
    grupos: RefCell<Vec<nucleo::pista::Grupo>>,
    /// Marcadores de la línea de tiempo: (segundos, nombre), en orden.
    marcadores: RefCell<Vec<(f64, String)>>,
    /// Color de cada marcador, por su posición en segundos (los que no figuran: naranja).
    marcas_color: RefCell<Vec<(f64, u32)>>,
    /// Carpetas de pistas (cada pista dice en cuál está).
    carpetas: RefCell<Vec<nucleo::pista::Carpeta>>,
    /// Faders VCA (cada pista dice cuál la controla).
    vcas: RefCell<Vec<nucleo::pista::Vca>>,
    /// Perillas del teclado MIDI asignadas (MIDI Learn).
    controles: RefCell<nucleo::controles::Controles>,
    /// La ventana (para preguntar antes de cerrar o cambiar de canción).
    ventana: RefCell<Option<gtk::Window>>,
    /// Un efecto copiado (con su configuración) para pegar en otra pista.
    fx_copiado: RefCell<Option<nucleo::cancion::CopiaFx>>,
    /// Videos de la canción: datos, carpeta de miniaturas y si ya están listas.
    videos: RefCell<std::collections::HashMap<String, (nucleo::video::Info, PathBuf, bool)>>,
    /// Visor de video abierto: ventana, imagen y la última miniatura mostrada.
    visor: RefCell<Option<(gtk::Window, gtk::Picture, RefCell<Option<PathBuf>>)>>,
}

impl App {
    /// ¿Se está grabando o esperando la cuenta previa para grabar?
    fn grabando(&self) -> bool {
        self.motor.as_ref().is_some_and(|m| m.motor.recording.load(Relaxed) || m.motor.grabar_tras_cuenta.load(Relaxed))
    }

    /// Termina la toma (o cancela la cuenta previa) y coloca lo grabado; devuelve el aviso.
    fn terminar_grabacion(&self) -> String {
        let Some(m) = &self.motor else { return String::new() };
        if m.motor.recording.load(Relaxed) {
            self.paso(false);
        }
        let dir = self.dir.borrow().clone();
        let nombres = self.midi_nombres.borrow().clone();
        let t = self.grabacion.borrow_mut().terminar(&m.motor, &mut self.pistas.borrow_mut(), dir.as_deref(), |p| p.teclado.as_ref().and_then(|t| nombres.iter().position(|n| n == t)).map(|k| k as u8));
        if t.is_empty() {
            return "Grabación cancelada".into();
        }
        self.cambios.set(true);
        self.reconstruir();
        let f = self.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        t
    }

    /// Lee los medidores del motor (una vez por cuadro) y aplica la caída; dice si algo cambió.
    fn medir(&self) -> (bool, bool) {
        let Some(m) = &self.motor else { return (false, false) };
        let corte = |x: f32| if x < 1e-4 { 0.0 } else { x };
        let pistas = self.pistas.borrow();
        let mut niveles = self.niveles.borrow_mut();
        niveles.resize(pistas.len(), 0.0);
        let mut cambio = false;
        for (n, p) in niveles.iter_mut().zip(pistas.iter()) {
            let nuevo = corte(p.params.meter.take().max(*n * 0.85));
            cambio |= nuevo != *n;
            *n = nuevo;
        }
        let nuevo = corte(m.motor.master.meter.take().max(self.nivel_master.get() * 0.85));
        let cambio_master = nuevo != self.nivel_master.get();
        self.nivel_master.set(nuevo);
        (cambio, cambio_master)
    }
}

impl App {
    /// Abre otra canción; si hay cambios sin guardar, antes pregunta.
    fn abrir(self: &Rc<Self>, dir: PathBuf) {
        let e = self.clone();
        self.preguntar_guardar("¿Deseas cerrar esta sesión y abrir otra canción?", move || e.abrir_ya(dir));
    }
    /// Si hay cambios sin guardar: «Guardar», «Cerrar sin guardar» o «Cancelar»; con las dos
    /// primeras sigue con `despues`. Sin cambios, sigue directamente.
    /// Vuelve a abrir QUANTUM (con la canción abierta, si hay) y cierra este: así se aplican la
    /// configuración de audio y lo que solo se lee al arrancar. Si hay cambios, pregunta antes.
    fn reiniciar(self: &Rc<Self>) {
        let e = self.clone();
        self.preguntar_guardar("¿Guardar la canción antes de reiniciar QUANTUM?", move || {
            // Si el programa se reinstaló mientras estaba abierto, Linux agrega « (deleted)».
            let exe = std::env::current_exe().map(|p| PathBuf::from(p.to_string_lossy().trim_end_matches(" (deleted)").to_string()));
            let Ok(exe) = exe else {
                *e.aviso.borrow_mut() = Some("No se pudo reiniciar: ábrelo de nuevo a mano".into());
                return;
            };
            let mut cmd = std::process::Command::new(exe);
            cmd.env_remove("QUANTUM_ABRIR");
            if let Some(dir) = e.dir.borrow().clone() {
                cmd.env("QUANTUM_ABRIR", dir);
            }
            match cmd.spawn() {
                Ok(_) => {
                    e.cambios.set(false);
                    if let Some(app) = gio::Application::default() {
                        app.quit();
                    }
                }
                Err(err) => *e.aviso.borrow_mut() = Some(format!("No se pudo reiniciar: {err}")),
            }
        });
    }

    fn preguntar_guardar(self: &Rc<Self>, mensaje: &str, despues: impl FnOnce() + 'static) {
        if !self.cambios.get() || self.dir.borrow().is_none() {
            despues();
            return;
        }
        let titulo = self.dir.borrow().as_ref().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let d = gtk::AlertDialog::builder()
            .modal(true)
            .message(mensaje)
            .detail(format!("«{titulo}» tiene cambios sin guardar. Si cierras sin guardar, se pierden los cambios desde la última vez que guardaste."))
            .buttons(["Cancelar", "Cerrar sin guardar", "Guardar"])
            .cancel_button(0)
            .default_button(2)
            .build();
        let e = self.clone();
        let v = self.ventana.borrow().clone();
        d.choose(v.as_ref(), gio::Cancellable::NONE, move |r| match r {
            Ok(1) => {
                e.cambios.set(false);
                despues();
            }
            Ok(2) => match e.guardar() {
                Ok(_) => despues(),
                Err(t) => {
                    let v = e.ventana.borrow().clone();
                    gtk::AlertDialog::builder().modal(true).message("No se pudo guardar").detail(t).build().show(v.as_ref());
                }
            },
            _ => {}
        });
    }
    /// Lee la canción de `dir` en otro hilo (el refresco la recibe y la pone en el motor).
    fn abrir_ya(&self, dir: PathBuf) {
        let Some(m) = &self.motor else { return };
        let sr = m.motor.sample_rate;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let r = nucleo::cancion::abrir(&dir, sr).map_err(|e| format!("{e:#}"));
            let _ = tx.send((dir, r));
        });
        *self.cargando.borrow_mut() = Some(rx);
    }
    /// Saca la región `j` de `clips`; en modo shuffle, las que la seguían cierran el hueco.
    fn quitar_clip(&self, clips: &mut Vec<engine::Clip>, j: usize) {
        if j >= clips.len() {
            return;
        }
        if self.modo_edicion.get() == nucleo::barajar::ModoEdicion::Shuffle {
            nucleo::barajar::quitar(clips, j);
        } else {
            clips.remove(j);
        }
    }
    /// Pone la canción en el motor: pistas, master, tempo y métrica.
    fn poner_cancion(&self, c: &nucleo::cancion::Abierta) {
        let Some(m) = &self.motor else { return };
        m.motor.playing.store(false, Relaxed);
        m.motor.pos.store(0, Relaxed);
        let ich = m.motor.in_channels;
        for p in &c.pistas {
            p.params.auto_read.store(!p.auto_apagada && p.tiene_auto(), Relaxed);
        }
        m.motor.graph.store(Arc::new(c.pistas.iter().map(|p| nucleo::pista::nodo(p, ich, None)).collect()));
        m.motor.master_fx.store(Arc::new(c.master_fx.clone()));
        self.poner_tempo(c.bpm);
        self.poner_metrica(c.metrica.0, c.metrica.1);
        *self.acordes.borrow_mut() = c.acordes.clone();
        *self.grupos.borrow_mut() = c.grupos.clone();
        *self.marcadores.borrow_mut() = c.marcadores.clone();
        *self.carpetas.borrow_mut() = c.carpetas.clone();
        *self.vcas.borrow_mut() = c.vcas.clone();
        *self.controles.borrow_mut() = nucleo::controles::Controles::nuevo(c.controles.clone());
        self.aplicar_vcas_de(&c.pistas);
        let (a, b) = c.loop_secs;
        let sr = m.motor.sample_rate as f64;
        if b > a {
            m.motor.loop_start.store((a * sr) as u64, Relaxed);
            m.motor.loop_end.store((b * sr) as u64, Relaxed);
        }
        self.looping.set(c.looping && b > a);
        m.motor.looping.store(self.looping.get(), Relaxed);
        self.metronomo.set(c.metronomo);
        m.motor.metronome.store(c.metronomo, Relaxed);
        // El modo de edición de la canción (la barra muestra cuál).
        let modo = nucleo::barajar::ModoEdicion::de_u8(c.modo_edicion);
        if let Some(v) = self.ventana.borrow().as_ref() {
            let _ = v.activate_action("app.modo-edicion", Some(&modo.nombre().to_lowercase().to_variant()));
        } else {
            self.modo_edicion.set(modo);
        }
        self.atras.borrow_mut().clear();
        self.adelante.borrow_mut().clear();
        self.cambios.set(false);
    }
    /// La región (k, j) pasa a usar `audio` (lo que antes iba de su `offset` a `offset + len`, ya
    /// procesado): se escribe como WAV «<nombre> <sufijo> <hora>» en la canción y se conservan el
    /// inicio, los fundidos, la ganancia y su línea. No guarda el paso para deshacer (lo hace quien
    /// llama, una vez para todas las regiones) ni reconstruye el motor.
    fn reemplazar_audio(&self, k: usize, j: usize, audio: Vec<[f32; 2]>, sufijo: &str) -> bool {
        let sr = self.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
        let mut pistas = self.pistas.borrow_mut();
        let Some(c) = pistas.get_mut(k).and_then(|p| p.clips.get_mut(j)) else { return false };
        let Some(b) = c.buf() else { return false };
        let nombre = std::path::Path::new(&b.file).file_stem().map_or("Audio".into(), |s| s.to_string_lossy().to_string());
        // Sin repetir el sufijo si ya se procesó antes («Voz afinada afinada…»).
        let nombre = nombre.split(&format!(" {sufijo} ")).next().unwrap_or(&nombre).to_string();
        let marca = glib::DateTime::now_local().ok().and_then(|d| d.format("%H%M%S").ok()).map(|s| s.to_string()).unwrap_or_default();
        let rel = format!("{}/{nombre} {sufijo} {marca}.wav", project::AUDIO_DIR);
        if let Some(d) = self.dir.borrow().as_ref() {
            let _ = std::fs::create_dir_all(d.join(project::AUDIO_DIR));
            let muestras: Vec<f32> = audio.iter().flat_map(|f| [f[0], f[1]]).collect();
            let _ = project::write_wav(&d.join(&rel), sr, 2, 24, &muestras);
        }
        let largo = audio.len() as u64;
        let corrido = c.offset;
        c.ganancia = c.ganancia.take().map(|g| std::sync::Arc::new(g.iter().filter(|(t, _)| *t >= corrido).map(|&(t, v)| (t - corrido, v)).collect()));
        c.src = engine::Source::Audio(engine::AudioBuf::new(rel, audio));
        c.offset = 0;
        c.len = c.len.min(largo);
        c.original = None;
        true
    }
    /// Guarda el estado para deshacer (los cambios seguidos, en menos de 1 s, cuentan como uno).
    fn foto(&self) -> Foto {
        Foto { bpm: self.bpm.get(), metrica: self.metrica.get(), pistas: self.pistas.borrow().clone(), elegida: self.elegida.get(), acordes: self.acordes.borrow().clone(), grupos: self.grupos.borrow().clone(), marcadores: self.marcadores.borrow().clone(), carpetas: self.carpetas.borrow().clone(), vcas: self.vcas.borrow().clone() }
    }
    /// Guarda una foto para deshacer. Con `juntar`, los cambios seguidos (en menos de 1 s, como los
    /// giros de la rueda sobre el tempo) cuentan como uno.
    fn paso(&self, juntar: bool) {
        let ahora = std::time::Instant::now();
        let junto = juntar && self.ultimo_paso.get().is_some_and(|t| ahora.duration_since(t).as_secs_f32() < 1.0);
        self.ultimo_paso.set(juntar.then_some(ahora));
        if !junto {
            let f = self.foto();
            let mut atras = self.atras.borrow_mut();
            atras.push(f);
            // Hasta 100 pasos atrás.
            let sobra = atras.len().saturating_sub(100);
            atras.drain(..sobra);
            self.adelante.borrow_mut().clear();
        }
        self.cambios.set(true);
    }
    /// Vuelve a como estaba antes del último paso y lo olvida (no queda para rehacer): para una
    /// edición que se cancela.
    fn descartar_paso(&self) {
        if self.volver(&self.atras, &self.adelante) {
            self.adelante.borrow_mut().pop();
        }
    }
    fn volver(&self, desde: &RefCell<Vec<Foto>>, hacia: &RefCell<Vec<Foto>>) -> bool {
        let Some(f) = desde.borrow_mut().pop() else { return false };
        hacia.borrow_mut().push(self.foto());
        self.poner_tempo(f.bpm);
        self.poner_metrica(f.metrica.0, f.metrica.1);
        *self.pistas.borrow_mut() = f.pistas;
        *self.acordes.borrow_mut() = f.acordes;
        *self.grupos.borrow_mut() = f.grupos;
        *self.marcadores.borrow_mut() = f.marcadores;
        *self.carpetas.borrow_mut() = f.carpetas;
        *self.vcas.borrow_mut() = f.vcas;
        self.elegida.set(f.elegida);
        self.region.set(None);
        self.reconstruir();
        self.cambios.set(true);
        self.ultimo_paso.set(None);
        true
    }
    /// Copia los archivos a la carpeta de audio de la canción y los decodifica en otro hilo (cada uno
    /// será una pista nueva). Devuelve cuántos se copiaron.
    fn importar(&self, archivos: Vec<PathBuf>, destino: Option<usize>, inicio: f64) -> Result<usize, String> {
        let Some(dir) = self.dir.borrow().clone() else { return Err("Abre o crea una canción antes de importar".into()) };
        let Some(m) = &self.motor else { return Err("Sin audio".into()) };
        let carpeta = dir.join(project::AUDIO_DIR);
        std::fs::create_dir_all(&carpeta).map_err(|e| format!("No se pudo crear {}: {e}", carpeta.display()))?;
        let mut copias = Vec::new();
        for a in archivos {
            let nombre = a.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "audio".into());
            // Sin pisar lo que ya hay: «toma.wav», «toma 2.wav»…
            let (base, ext) = match nombre.rsplit_once('.') { Some((b, e)) => (b.to_string(), format!(".{e}")), None => (nombre.clone(), String::new()) };
            let mut final_ = nombre.clone();
            let mut k = 2;
            while carpeta.join(&final_).exists() {
                final_ = format!("{base} {k}{ext}");
                k += 1;
            }
            std::fs::copy(&a, carpeta.join(&final_)).map_err(|e| format!("No se pudo copiar {}: {e}", a.display()))?;
            copias.push((base, format!("{}/{final_}", project::AUDIO_DIR), carpeta.join(&final_)));
        }
        let n = copias.len();
        let sr = m.motor.sample_rate;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rutas: Vec<PathBuf> = copias.iter().map(|c| c.2.clone()).collect();
            let decodificados = nucleo::importar::decodificar(&rutas, sr);
            let _ = tx.send((destino, inicio, copias.into_iter().zip(decodificados).map(|((nombre, rel, _), (_, r))| (nombre, rel, r)).collect()));
        });
        *self.importando.borrow_mut() = Some(rx);
        Ok(n)
    }
    /// Conecta todos los teclados y controladores MIDI al motor (los de antes se sueltan).
    fn conectar_midi(&self) {
        let Some(m) = &self.motor else { return };
        *self.midi.borrow_mut() = None;
        let (conexiones, nombres) = engine::conectar_midi_puertos(m.motor.midi_ext_tx.clone());
        *self.midi.borrow_mut() = Some(Box::new(conexiones));
        *self.midi_nombres.borrow_mut() = nombres;
    }
    /// Las pistas al motor (después de agregar, borrar o reordenar).
    fn reconstruir(&self) {
        let Some(m) = &self.motor else { return };
        let ich = m.motor.in_channels;
        // Las pistas de una carpeta con bus salen a él.
        // (Si alguien tiene las pistas prestadas en este momento, se rutea en la próxima vez.)
        if let (Ok(mut p), Ok(c)) = (self.pistas.try_borrow_mut(), self.carpetas.try_borrow()) {
            nucleo::pista::rutear_carpetas(&mut p, &c);
        }
        let pistas = self.pistas.borrow();
        self.aplicar_vcas_de(&pistas);
        // La automatización mueve fader y panorama si la pista tiene puntos.
        for p in pistas.iter() {
            p.params.auto_read.store(!p.auto_apagada && p.tiene_auto(), Relaxed);
        }
        m.motor.graph.store(Arc::new(pistas.iter().map(|p| nucleo::pista::nodo(p, ich, None)).collect()));
    }
    fn guardar(&self) -> Result<String, String> {
        let Some(dir) = self.dir.borrow().clone() else { return Err("No hay una canción abierta".into()) };
        nucleo::pista::limpiar_grupos(&mut self.pistas.borrow_mut(), &mut self.grupos.borrow_mut());
        nucleo::pista::limpiar_carpetas(&mut self.pistas.borrow_mut(), &mut self.carpetas.borrow_mut());
        nucleo::pista::limpiar_vcas(&mut self.pistas.borrow_mut(), &mut self.vcas.borrow_mut());
        let loop_secs = self.motor.as_ref().map_or((0.0, 0.0), |m| (m.motor.loop_start.load(Relaxed) as f64 / m.motor.sample_rate as f64, m.motor.loop_end.load(Relaxed) as f64 / m.motor.sample_rate as f64));
        let a = nucleo::cancion::Ajustes { bpm: self.bpm.get(), metrica: self.metrica.get(), metronomo: self.metronomo.get(), looping: self.looping.get(), loop_secs, modo_edicion: self.modo_edicion.get().a_u8() };
        nucleo::cancion::guardar(&dir, &a, &self.pistas.borrow(), self.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate)).map_err(|e| format!("No se pudo guardar: {e:#}"))?;
        if let Some(mo) = &self.motor {
            nucleo::cancion::guardar_master(&dir, &mo.motor.master_fx.load()).map_err(|e| format!("No se pudo guardar el Master: {e:#}"))?;
        }
        nucleo::cancion::guardar_acordes(&dir, &self.acordes.borrow()).map_err(|e| format!("No se pudo guardar la pista de acordes: {e:#}"))?;
        nucleo::cancion::guardar_grupos(&dir, &self.grupos.borrow()).map_err(|e| format!("No se pudieron guardar los grupos: {e:#}"))?;
        nucleo::cancion::guardar_marcadores(&dir, &self.marcadores.borrow()).map_err(|e| format!("No se pudieron guardar los marcadores: {e:#}"))?;
        // Los colores de los marcadores (solo los de marcas que siguen existiendo).
        {
            let marcas = self.marcadores.borrow();
            let colores: Vec<(f64, u32)> = self.marcas_color.borrow().iter().filter(|(t, _)| marcas.iter().any(|m| (m.0 - t).abs() < 1e-6)).copied().collect();
            let mut p = project::Project::load(&dir).map_err(|e| format!("No se pudieron guardar los colores de los marcadores: {e:#}"))?;
            p.marker_colors = colores;
            p.save(&dir).map_err(|e| format!("No se pudieron guardar los colores de los marcadores: {e:#}"))?;
        }
        nucleo::cancion::guardar_carpetas(&dir, &self.carpetas.borrow()).map_err(|e| format!("No se pudieron guardar las carpetas: {e:#}"))?;
        nucleo::cancion::guardar_vcas(&dir, &self.vcas.borrow()).map_err(|e| format!("No se pudieron guardar los VCA: {e:#}"))?;
        nucleo::cancion::guardar_controles(&dir, &self.controles.borrow().lista).map_err(|e| format!("No se pudieron guardar los controles MIDI: {e:#}"))?;
        self.cambios.set(false);
        Ok(format!("Guardada en {}", dir.display()))
    }
    /// Agrega `n` pistas de un tipo de una vez (un solo paso de deshacer), con el mismo alto que las
    /// demás. Devuelve el aviso.
    fn agregar_pistas(&self, tipo: &str, n: usize) -> String {
        use nucleo::pista::{COLORES, Pista, TipoPista};
        let n = n.clamp(1, 128);
        let (clase, base) = match tipo {
            "instrumento" => (TipoPista::Instrumento, "Instrumento"),
            "bus" => (TipoPista::Audio, "Bus"),
            _ => (TipoPista::Audio, "Audio"),
        };
        // Límites: 128 pistas de instrumento (MIDI) y 256 en total.
        let (ya_midi, total) = {
            let p = self.pistas.borrow();
            (p.iter().filter(|t| t.tipo == TipoPista::Instrumento).count(), p.len())
        };
        let n = if clase == TipoPista::Instrumento { n.min(128usize.saturating_sub(ya_midi)) } else { n }.min(256usize.saturating_sub(total));
        if n == 0 {
            return "Se llegó al máximo de pistas (128 de instrumento, 256 en total)".into();
        }
        self.paso(false);
        let alto = self.pistas.borrow().first().map_or(nucleo::pista::ALTO_PISTA, |p| p.alto);
        let mut pistas = self.pistas.borrow_mut();
        for _ in 0..n {
            let i = pistas.len();
            let numero = pistas.iter().filter(|t| t.nombre.starts_with(base)).count() + 1;
            let mut p = Pista::nueva(format!("{base} {numero}"), COLORES[i % COLORES.len()], clase, vec![]);
            p.alto = alto;
            if tipo == "bus" {
                p.bus = true;
                p.entrada = nucleo::pista::EntradaAudio::Ninguna;
            }
            pistas.push(p);
        }
        let ultima = pistas.len() - 1;
        drop(pistas);
        self.elegida.set(Some(ultima));
        self.cambios.set(true);
        self.reconstruir();
        let f = self.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        if n == 1 { format!("Pista «{base}» agregada") } else { format!("{n} pistas de {} agregadas", base.to_lowercase()) }
    }
    /// El video de la pista `k` (archivo dentro de la canción y segundo en que empieza).
    fn video_de(&self, k: usize) -> Option<(String, f64)> {
        let p = self.pistas.borrow();
        let p = p.get(k)?;
        (p.tipo == nucleo::pista::TipoPista::Video).then(|| p.original.as_ref().map(|o| (o.video.clone(), o.video_start))).flatten().filter(|(v, _)| !v.is_empty())
    }
    /// Datos y miniaturas de un video de la canción (las miniaturas, en otro hilo si faltan).
    fn preparar_video(self: &Rc<Self>, rel: &str) {
        let Some(dir) = self.dir.borrow().clone() else { return };
        if self.videos.borrow().contains_key(rel) {
            return;
        }
        let ruta = dir.join(rel);
        let info = match nucleo::video::info(&ruta) {
            Ok(i) => i,
            Err(t) => {
                *self.aviso.borrow_mut() = Some(format!("Video «{rel}»: {t}"));
                return;
            }
        };
        let carpeta = nucleo::video::carpeta_cuadros(&dir, rel);
        let listo = nucleo::video::cuadros_listos(&carpeta);
        self.videos.borrow_mut().insert(rel.to_string(), (info, carpeta.clone(), listo));
        if listo {
            return;
        }
        *self.aviso.borrow_mut() = Some("Preparando los fotogramas del video…".into());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(nucleo::video::extraer_cuadros(&ruta, &carpeta));
        });
        let (e, rel) = (self.clone(), rel.to_string());
        glib::timeout_add_local(std::time::Duration::from_millis(200), move || match rx.try_recv() {
            Ok(r) => {
                if let Some(v) = e.videos.borrow_mut().get_mut(&rel) {
                    v.2 = r.is_ok();
                }
                *e.aviso.borrow_mut() = Some(match r {
                    Ok(n) => format!("Video listo ({n} fotogramas de referencia)"),
                    Err(t) => format!("No se pudieron sacar los fotogramas: {t}"),
                });
                let f = e.al_cambiar.borrow().clone();
                if let Some(f) = f {
                    f();
                }
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(_) => glib::ControlFlow::Break,
        });
    }
    /// Importa un video: lo copia a la canción, crea su pista de video en el cursor (y una pista con
    /// su audio) y abre el visor.
    fn importar_video(self: &Rc<Self>, ruta: PathBuf) -> String {
        let Some(dir) = self.dir.borrow().clone() else { return "Abre o crea una canción antes de importar un video".into() };
        let carpeta = dir.join(project::VIDEO_DIR);
        let _ = std::fs::create_dir_all(&carpeta);
        let nombre = ruta.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "video.mp4".into());
        let destino = carpeta.join(&nombre);
        if destino != ruta
            && let Err(e) = std::fs::copy(&ruta, &destino)
        {
            return format!("No se pudo copiar el video: {e}");
        }
        let rel = format!("{}/{nombre}", project::VIDEO_DIR);
        let inicio = self.motor.as_ref().map_or(0.0, |m| m.motor.pos.load(Relaxed) as f64 / m.motor.sample_rate as f64);
        self.paso(false);
        {
            let mut ps = self.pistas.borrow_mut();
            let n = ps.len();
            let base = std::path::Path::new(&nombre).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let mut p = nucleo::pista::Pista::nueva(format!("Video · {base}"), nucleo::pista::COLORES[n % nucleo::pista::COLORES.len()], nucleo::pista::TipoPista::Video, vec![]);
            p.alto = 80.0;
            p.icono = "fx".into();
            let mut ts = project::TrackState::default();
            ts.kind = project::TrackKind::Video;
            ts.video = rel.clone();
            ts.video_start = inicio;
            p.original = Some(ts);
            ps.push(p);
        }
        self.cambios.set(true);
        self.reconstruir();
        self.preparar_video(&rel);
        // El audio del video, en una pista aparte (si tiene).
        let _ = self.importar(vec![destino], None, inicio);
        let f = self.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        self.abrir_visor();
        format!("Video «{nombre}» importado (su audio va en una pista aparte)")
    }
    /// Abre (o muestra) el visor de video.
    fn abrir_visor(&self) {
        if let Some((v, _, _)) = self.visor.borrow().as_ref() {
            v.present();
            return;
        }
        let v = gtk::Window::builder().title("Visor de video").default_width(560).default_height(330).build();
        v.set_transient_for(self.ventana.borrow().as_ref());
        let pic = gtk::Picture::new();
        pic.set_content_fit(gtk::ContentFit::Contain);
        pic.add_css_class("visor-video");
        v.set_child(Some(&pic));
        v.set_hide_on_close(true);
        v.present();
        *self.visor.borrow_mut() = Some((v, pic, RefCell::new(None)));
    }
    /// El visor muestra el fotograma del cursor (el primer video que lo cubra).
    fn actualizar_visor(&self) {
        let visor = self.visor.borrow();
        let Some((v, pic, ultimo)) = visor.as_ref() else { return };
        if !v.is_visible() {
            return;
        }
        let Some(m) = &self.motor else { return };
        let t = m.motor.pos.load(Relaxed) as f64 / m.motor.sample_rate as f64;
        let n = self.pistas.borrow().len();
        let cuadro = (0..n).filter_map(|k| self.video_de(k)).find_map(|(rel, inicio)| {
            let vids = self.videos.borrow();
            let (info, carpeta, listo) = vids.get(&rel)?;
            let rel_t = t - inicio;
            (*listo && rel_t >= 0.0 && rel_t <= info.duracion).then(|| nucleo::video::cuadro(carpeta, nucleo::video::indice(rel_t)))
        });
        if *ultimo.borrow() != cuadro {
            match &cuadro {
                Some(c) if c.exists() => pic.set_filename(Some(c)),
                _ => pic.set_paintable(None::<&gdk::Paintable>),
            }
            *ultimo.borrow_mut() = cuadro;
        }
    }
    /// Un bus nuevo con una reverb y un envío desde cada pista de `pistas` (−12 dB).
    fn enviar_a_efecto(self: &Rc<Self>, pistas: &[usize]) -> String {
        self.paso(false);
        let i = crate::inspector::nueva_bus(self);
        let sr = self.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
        let n = self.pistas.borrow().iter().filter(|p| p.bus && p.nombre.starts_with("FX Reverb")).count() + 1;
        {
            let mut ps = self.pistas.borrow_mut();
            ps[i].nombre = format!("FX Reverb {n}");
            ps[i].fx.push(Arc::new(engine::Fx::new(engine::FxKind::Reverb, sr)));
            if let Some(m) = ps[i].fx[0].defs().iter().position(|d| d.0 == "Mezcla") {
                ps[i].fx[0].params[m].set(1.0);
            }
            for &k in pistas {
                if k != i && !ps[k].envios.iter().any(|e| e.0 == i) {
                    ps[k].envios.push((i, 0.25));
                }
            }
        }
        self.cambios.set(true);
        self.reconstruir();
        let f = self.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        format!("Bus «FX Reverb {n}» con envío desde {} pista(s) (el nivel se cambia en el inspector)", pistas.len())
    }
    /// Un bus nuevo de grupo: la salida de las pistas va a él (y el bus al Master).
    fn enviar_a_grupo(self: &Rc<Self>, pistas: &[usize]) -> String {
        self.paso(false);
        let i = crate::inspector::nueva_bus(self);
        let n = self.pistas.borrow().iter().filter(|p| p.bus && p.nombre.starts_with("Grupo")).count() + 1;
        {
            let mut ps = self.pistas.borrow_mut();
            ps[i].nombre = format!("Grupo {n}");
            for &k in pistas {
                if k != i {
                    ps[k].salida = Some(i);
                }
            }
        }
        self.cambios.set(true);
        self.reconstruir();
        let f = self.al_cambiar.borrow().clone();
        if let Some(f) = f {
            f();
        }
        format!("Bus «Grupo {n}»: {} pista(s) salen por él", pistas.len())
    }
    /// MIDI Learn: la próxima perilla del teclado que se mueva controla `destino`.
    fn aprender(&self, destino: String) {
        let que = self.nombre_control(&destino);
        self.controles.borrow_mut().aprender(destino);
        *self.aviso.borrow_mut() = Some(format!("Mueve una perilla o fader del teclado MIDI para controlar el {que}…"));
    }
    fn nombre_control(&self, destino: &str) -> String {
        let mfx = self.motor.as_ref().map(|m| (**m.motor.master_fx.load()).clone()).unwrap_or_default();
        nucleo::controles::nombre(destino, &self.pistas.borrow(), &mfx)
    }
    /// Automatización mientras suena, según el modo de cada pista: Escribir graba volumen y
    /// panorama en todo el paso; Latch sigue escribiendo el último valor desde que se movió; Touch
    /// vuelve a leer cuando se deja de mover (0,4 s).
    fn automatizar_paso(&self) {
        use nucleo::pista::{AUTO_ESCRIBIR, AUTO_LATCH, AUTO_TOUCH};
        let Some(m) = &self.motor else { return };
        if !m.motor.playing.load(Relaxed) {
            self.trim_previo.borrow_mut().clear();
            return;
        }
        let pos = m.motor.pos.load(Relaxed);
        let soltar = (m.motor.sample_rate as f64 * 0.4) as u64;
        let Ok(mut pistas) = self.pistas.try_borrow_mut() else { return };
        let mut escritura = self.escritura.borrow_mut();
        for (k, p) in pistas.iter_mut().enumerate() {
            for carril in [0u8, 1] {
                let tocada = escritura.get(&(k, carril)).copied();
                let escribir = match p.modo_auto {
                    AUTO_ESCRIBIR => true,
                    AUTO_LATCH => tocada.is_some(),
                    AUTO_TOUCH => {
                        if tocada.is_some_and(|t| pos > t + soltar) {
                            escritura.remove(&(k, carril));
                        }
                        false
                    }
                    _ => false,
                };
                if !escribir {
                    continue;
                }
                p.params.auto_read.store(false, Relaxed);
                let valor = if carril == 1 { p.params.pan.get() } else { engine::fader_pos(p.params.gain.get()) };
                let puntos = if carril == 1 { &mut p.pan_auto } else { &mut p.vol_auto };
                nucleo::controles::escribir_punto(puntos, tocada, pos, valor);
                escritura.insert((k, carril), pos);
                self.cambios.set(true);
            }
        }
    }
    /// Lo que llegó de las perillas: aprende o mueve lo asignado. Dice si algo cambió.
    fn atender_controles(&self) -> bool {
        let eventos = engine::controles();
        if eventos.is_empty() {
            return false;
        }
        let (aprendido, mover) = self.controles.borrow_mut().llegados(&eventos);
        if let Some((cc, d)) = aprendido {
            *self.aviso.borrow_mut() = Some(format!("Perilla CC {cc} → {} (gírala para probar)", self.nombre_control(&d)));
            self.cambios.set(true);
        }
        if let Some(m) = &self.motor {
            let mfx = m.motor.master_fx.load();
            let pos = m.motor.pos.load(Relaxed);
            let sonando = m.motor.playing.load(Relaxed);
            let grabando = m.motor.recording.load(Relaxed);
            let mut pistas = self.pistas.borrow_mut();
            for (d, v) in &mover {
                nucleo::controles::aplicar(d, *v, &pistas, &m.motor.master, &mfx);
                // Volumen o panorama de una pista: la perilla manda sobre la automatización mientras
                // se mueve (si no, el motor la vuelve a poner en cada bloque) y, si está grabando en
                // esa pista armada o en modo Escribir, queda escrita como automatización.
                let Some((k, carril, valor)) = nucleo::controles::carril_de(d, *v) else { continue };
                let Some(p) = pistas.get_mut(k) else { continue };
                p.params.auto_read.store(false, Relaxed);
                use nucleo::pista::{AUTO_ESCRIBIR, AUTO_LATCH, AUTO_TOUCH, AUTO_TRIM};
                let modo = p.modo_auto;
                let escribir = sonando && ((grabando && p.params.arm.load(Relaxed)) || matches!(modo, AUTO_TOUCH | AUTO_LATCH | AUTO_ESCRIBIR | AUTO_TRIM));
                if escribir && modo == AUTO_TRIM && !(grabando && p.params.arm.load(Relaxed)) {
                    // Trim: lo que se movió la perilla sube o baja la curva que había desde aquí.
                    let previo = self.trim_previo.borrow().get(&(k, carril)).copied().unwrap_or(valor);
                    let delta = valor - previo;
                    let (min, max) = if carril == 1 { (-1.0, 1.0) } else { (0.0, 1.0) };
                    let puntos = if carril == 1 { &mut p.pan_auto } else { &mut p.vol_auto };
                    for pt in puntos.iter_mut().filter(|pt| pt.0 >= pos) {
                        pt.1 = (pt.1 + delta).clamp(min, max);
                    }
                    self.trim_previo.borrow_mut().insert((k, carril), valor);
                    self.escritura.borrow_mut().insert((k, carril), pos);
                    self.cambios.set(true);
                } else if escribir {
                    let desde = self.escritura.borrow().get(&(k, carril)).copied();
                    let puntos = if carril == 1 { &mut p.pan_auto } else { &mut p.vol_auto };
                    nucleo::controles::escribir_punto(puntos, desde, pos, valor);
                    self.escritura.borrow_mut().insert((k, carril), pos);
                    self.cambios.set(true);
                }
            }
        }
        !mover.is_empty()
    }
    /// El volumen de cada VCA a sus pistas (el motor lo multiplica por el de la pista).
    fn aplicar_vcas_de(&self, pistas: &[nucleo::pista::Pista]) {
        let vcas = self.vcas.borrow();
        for p in pistas {
            p.params.vca.set(nucleo::pista::factor_vca(p, &vcas));
        }
    }
    fn aplicar_vcas(&self) {
        self.aplicar_vcas_de(&self.pistas.borrow());
    }
    /// Las pistas que van con la `k` (su grupo, o solo ella).
    fn grupo_de(&self, k: usize) -> Vec<usize> {
        nucleo::pista::del_grupo(&self.pistas.borrow(), k)
    }
    /// Las pistas elegidas con Ctrl/Mayús+clic (o la elegida, si no hay ninguna marcada).
    fn marcadas(&self) -> Vec<usize> {
        let v: Vec<usize> = self.pistas.borrow().iter().enumerate().filter(|(_, p)| p.marcada).map(|(i, _)| i).collect();
        if v.is_empty() { self.elegida.get().into_iter().collect() } else { v }
    }
    fn poner_tempo(&self, bpm: f32) {
        let bpm = bpm.clamp(20.0, 300.0).round();
        self.bpm.set(bpm);
        if let Some(m) = &self.motor {
            m.motor.tempo.store(Arc::new(vec![(0, bpm)]));
        }
    }
    fn poner_metrica(&self, n: u32, d: u32) {
        self.metrica.set((n, d));
        if let Some(m) = &self.motor {
            m.motor.beats.store(n, Relaxed);
            m.motor.unit.store(d, Relaxed);
        }
    }
}

/// La barra de menús: Archivo, Editar, Pista, Ver, Transporte y Ayuda.
fn menus() -> gio::Menu {
    let seccion = |items: &[(&str, &str)]| {
        let m = gio::Menu::new();
        for (t, a) in items {
            m.append(Some(t), Some(a));
        }
        m
    };
    let menu = |secciones: &[gio::Menu]| {
        let m = gio::Menu::new();
        for s in secciones {
            m.append_section(None, s);
        }
        m
    };
    let barra = gio::Menu::new();
    barra.append_submenu(Some("Archivo"), &menu(&[
        seccion(&[("Nueva canción", "app.nueva"), ("Abrir…", "app.abrir"), ("Guardar", "app.guardar"), ("Guardar como…", "app.guardar-como")]),
        seccion(&[("Importar audio…", "app.importar"), ("Exportar…", "app.exportar")]),
        seccion(&[("Preferencias…", "app.preferencias")]),
        seccion(&[("Salir", "app.salir")]),
    ]));
    barra.append_submenu(Some("Editar"), &menu(&[
        seccion(&[("Deshacer", "app.deshacer"), ("Rehacer", "app.rehacer")]),
        seccion(&[("Cortar", "app.cortar"), ("Copiar", "app.copiar"), ("Pegar", "app.pegar"), ("Borrar", "app.borrar")]),
        seccion(&[("Puntero", "app.herramienta::0"), ("Cuchilla", "app.herramienta::1"), ("Goma", "app.herramienta::2"), ("Silenciar regiones", "app.herramienta::3"), ("Lápiz", "app.herramienta::4")]),
    ]));
    barra.append_submenu(Some("Pista"), &menu(&[
        seccion(&[("Nueva pista de audio", "app.nueva-audio"), ("Nueva pista de instrumento", "app.nueva-instrumento"), ("Nueva pista de bus", "app.nueva-bus")]),
        seccion(&[("Cambiar nombre…", "app.renombrar"), ("Duplicar pista", "app.duplicar"), ("Eliminar pista", "app.eliminar")]),
        seccion(&[("Guardar preset de pista…", "app.guardar-preset-pista"), ("Presets de pista…", "app.presets-pista")]),
        seccion(&[("Commit (grabar instrumento e inserts)", "app.commit-pista"), ("Bounce de pista (con volumen y panorama)", "app.bounce-pista")]),
        seccion(&[("Agrupar las pistas elegidas", "app.agrupar"), ("Desagrupar", "app.desagrupar"), ("Cambiar el nombre del grupo…", "app.renombrar-grupo")]),
        seccion(&[("Importar video…", "app.importar-video"), ("Visor de video", "app.visor-video")]),
        seccion(&[("Crear VCA con las pistas elegidas", "app.crear-vca"), ("Quitar el VCA de la pista", "app.quitar-vca"), ("Fijar arriba / soltar", "app.fijar")]),
        seccion(&[("Poner las pistas elegidas en una carpeta", "app.crear-carpeta"), ("Carpeta con bus con las elegidas", "app.crear-carpeta-bus"), ("Plegar o desplegar la carpeta", "app.plegar-carpeta"), ("Quitar la carpeta (deja las pistas)", "app.quitar-carpeta")]),
        seccion(&[("Igualar el alto de las pistas", "app.igualar-alto"), ("Agregar marcador", "app.marcador")]),
        seccion(&[("Cuantizar", "app.cuantizar"), ("Cuantizar inicio y final", "app.cuantizar-todo"), ("Teclado virtual", "app.teclado-virtual"), ("Editor de patrones", "app.abrir-patron")]),
    ]));
    barra.append_submenu(Some("Audio"), &menu(&[
        seccion(&[("Matizar la voz (región elegida)", "app.abrir-afinacion"), ("QUANTUM Sync: igualar voces…", "app.sync")]),
        seccion(&[("Separar en pistas con IA (región elegida)…", "app.separar")]),
    ]));
    let ver = menu(&[
        seccion(&[("Arreglo", "app.vista::0"), ("Mixer", "app.vista::1"), ("Master", "app.vista::2")]),
        seccion(&[("Inspector", "app.inspector"), ("Panel inferior", "app.panel"), ("Biblioteca", "app.biblioteca"), ("Visor de video", "app.visor-video")]),
        seccion(&[("Acercar", "app.acercar"), ("Alejar", "app.alejar"), ("Ajustar a la rejilla", "app.iman")]),
    ]);
    let columnas = gio::Menu::new();
    for (bit, nombre) in arreglo::COLUMNAS_TODAS {
        columnas.append(Some(nombre), Some(&format!("app.columna-{bit}")));
    }
    ver.append_submenu(Some("Columnas de las pistas"), &columnas);
    ver.append_submenu(Some("Paso de la rejilla"), &seccion(&[("Compás", "app.rejilla::1"), ("1/2", "app.rejilla::2"), ("1/4", "app.rejilla::4"), ("1/8", "app.rejilla::8"), ("1/16", "app.rejilla::16")]));
    barra.append_submenu(Some("Ver"), &ver);
    let transporte = menu(&[
        seccion(&[("Reproducir / pausa", "app.reproducir"), ("Detener", "app.detener"), ("Grabar", "app.grabar")]),
        seccion(&[("Ir al inicio", "app.inicio"), ("Ir al final", "app.final")]),
        seccion(&[("Loop", "app.loop"), ("Quitar el loop", "app.quitar-loop"), ("Seguir la reproducción", "app.seguir"), ("Metrónomo", "app.metronomo")]),
        seccion(&[("Subir el tempo", "app.tempo-mas"), ("Bajar el tempo", "app.tempo-menos")]),
    ]);
    transporte.append_submenu(Some("Métrica"), &seccion(&[("2/4", "app.metrica::2/4"), ("3/4", "app.metrica::3/4"), ("4/4", "app.metrica::4/4"), ("5/4", "app.metrica::5/4"), ("6/8", "app.metrica::6/8"), ("7/8", "app.metrica::7/8")]));
    barra.append_submenu(Some("Transporte"), &transporte);
    barra.append_submenu(Some("Ayuda"), &menu(&[seccion(&[("Atajos de teclado", "app.atajos"), ("Acerca de QUANTUM", "app.acerca")])]));
    barra
}

/// Canciones recientes como botones (un clic la abre).
fn mostrar_recientes(lista: &Caja, e: &Rc<App>) {
    while let Some(h) = lista.first_child() {
        lista.remove(&h);
    }
    let fichas: Vec<nucleo::tipos::Ficha> = nucleo::proyecto::recientes().iter().filter_map(|d| nucleo::proyecto::ficha(d)).take(8).collect();
    if fichas.is_empty() {
        return;
    }
    for f in fichas {
        let b = Button::new();
        b.add_css_class("reciente");
        let c = Caja::new(Orientation::Vertical, 2);
        let n = Label::new(Some(&f.titulo));
        n.add_css_class("nombre");
        n.set_halign(Align::Start);
        let i = Label::new(Some(&format!("{} pistas · {} · guardada {}", f.pistas, f.tempo, f.guardado)));
        i.add_css_class("info");
        i.set_halign(Align::Start);
        c.append(&n);
        c.append(&i);
        b.set_child(Some(&c));
        let (e, ruta) = (e.clone(), PathBuf::from(&f.ruta));
        b.connect_clicked(move |_| e.abrir(ruta.clone()));
        lista.append(&b);
    }
}

/// Las pistas de la canción (hasta que llegue el arreglo, en la etapa 2): clic para elegir, M y S.
/// Reconocimiento automático de plugins: se vigilan las carpetas de plugins y, cuando se instala o
/// se borra alguno, se vuelve a buscar (3 s después del último cambio).
fn vigilar_plugins() {
    thread_local! {
        static VIGIAS: RefCell<Vec<gio::FileMonitor>> = const { RefCell::new(Vec::new()) };
    }
    let espera: Rc<Cell<Option<glib::SourceId>>> = Rc::new(Cell::new(None));
    let carpetas = nucleo::plugins::carpetas_vigiladas(&nucleo::plugins::carpetas(&nucleo::proyecto::Ajustes::cargar()));
    for d in carpetas {
        let Ok(m) = gio::File::for_path(&d).monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else { continue };
        let espera = espera.clone();
        m.connect_changed(move |_, _, _, _| {
            if let Some(id) = espera.take() {
                id.remove();
            }
            let e2 = espera.clone();
            espera.set(Some(glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
                e2.set(None);
                nucleo::plugins::rebuscar(nucleo::plugins::carpetas(&nucleo::proyecto::Ajustes::cargar()));
            })));
        });
        VIGIAS.with(|v| v.borrow_mut().push(m));
    }
}

fn mostrar_pistas(_lista: &Caja, e: &Rc<App>) {
    let f = e.al_cambiar.borrow().clone();
    if let Some(f) = f {
        f();
    }
}

fn arreglo_redondeado(cr: &gtk::cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let pi = std::f64::consts::PI;
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -pi / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, pi / 2.0);
    cr.arc(x + r, y + h - r, r, pi / 2.0, pi);
    cr.arc(x + r, y + r, r, pi, 1.5 * pi);
    cr.close_path();
}

/// Opciones del metrónomo: volumen, acento, sonido, subdivisión, acentuar el primer tiempo, sonar
/// solo al grabar y compases de cuenta previa.
fn opciones_metronomo(e: &Rc<App>) -> gtk::Popover {
    let pop = gtk::Popover::new();
    let caja = Caja::new(Orientation::Vertical, 8);
    caja.set_margin_top(10);
    caja.set_margin_bottom(10);
    caja.set_margin_start(12);
    caja.set_margin_end(12);
    caja.set_size_request(260, -1);
    let titulo = Label::new(Some("METRÓNOMO"));
    titulo.add_css_class("leyenda");
    titulo.set_halign(Align::Start);
    caja.append(&titulo);
    let Some(m) = e.motor.as_ref().map(|m| m.motor.clone()) else {
        caja.append(&Label::new(Some("Sin audio")));
        pop.set_child(Some(&caja));
        return pop;
    };
    let fila = |t: &str, w: &gtk::Widget| {
        let f = Caja::new(Orientation::Horizontal, 8);
        let l = Label::new(Some(t));
        l.set_halign(Align::Start);
        l.set_hexpand(true);
        f.append(&l);
        w.set_size_request(140, -1);
        f.append(w);
        caja.append(&f);
    };
    let volumen = gtk::Scale::with_range(Orientation::Horizontal, -30.0, 6.0, 1.0);
    volumen.set_value(m.clic_nivel.get() as f64);
    let m2 = m.clone();
    volumen.connect_value_changed(move |s| m2.clic_nivel.set(s.value() as f32));
    fila("Volumen (dB)", volumen.upcast_ref());
    let acento = gtk::Scale::with_range(Orientation::Horizontal, 0.0, 12.0, 1.0);
    acento.set_value(m.clic_acento.get() as f64);
    let m2 = m.clone();
    acento.connect_value_changed(move |s| m2.clic_acento.set(s.value() as f32));
    fila("Acento (dB)", acento.upcast_ref());
    let sonido = gtk::DropDown::from_strings(&["Clásico", "Madera", "Campana", "Electrónico", "Suave"]);
    sonido.set_selected(m.clic_sonido.load(Relaxed) as u32);
    let m2 = m.clone();
    sonido.connect_selected_notify(move |d| m2.clic_sonido.store(d.selected() as usize, Relaxed));
    fila("Sonido", sonido.upcast_ref());
    let sub = gtk::DropDown::from_strings(&["Negras", "Corcheas", "Tresillos", "Semicorcheas"]);
    sub.set_selected(m.clic_subdivision.load(Relaxed).clamp(1, 4) as u32 - 1);
    let m2 = m.clone();
    sub.connect_selected_notify(move |d| m2.clic_subdivision.store(d.selected() as usize + 1, Relaxed));
    fila("Subdivisión", sub.upcast_ref());
    let cuenta = gtk::SpinButton::with_range(1.0, 4.0, 1.0);
    cuenta.set_value(e.cuenta_compases.get() as f64);
    let e2 = e.clone();
    cuenta.connect_value_changed(move |s| e2.cuenta_compases.set(s.value() as u32));
    fila("Cuenta previa (compases)", cuenta.upcast_ref());
    let acentuar = gtk::CheckButton::with_label("Acentuar el primer tiempo");
    acentuar.set_active(m.clic_acentuar.load(Relaxed));
    let m2 = m.clone();
    acentuar.connect_toggled(move |c| m2.clic_acentuar.store(c.is_active(), Relaxed));
    caja.append(&acentuar);
    let solo_rec = gtk::CheckButton::with_label("Sonar solo al grabar");
    solo_rec.set_active(m.clic_solo_grabando.load(Relaxed));
    let m2 = m.clone();
    solo_rec.connect_toggled(move |c| m2.clic_solo_grabando.store(c.is_active(), Relaxed));
    caja.append(&solo_rec);
    pop.set_child(Some(&caja));
    pop
}

/// Tiempo de grabación estéreo de 24 bits que entra en el disco de `dir` («41 h 12 min»).
fn tiempo_de_grabacion(dir: &std::path::Path, sr: u32) -> Option<String> {
    #[cfg(unix)]
    {
        let c = std::ffi::CString::new(dir.to_string_lossy().as_bytes()).ok()?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return None;
        }
        let libres = st.f_bavail as f64 * st.f_frsize as f64;
        let segundos = libres / (sr as f64 * 2.0 * 3.0);
        let (h, m) = ((segundos / 3600.0) as u64, ((segundos % 3600.0) / 60.0) as u64);
        Some(if h > 0 { format!("{h} h {m:02} min") } else { format!("{m} min") })
    }
    #[cfg(not(unix))]
    {
        let _ = (dir, sr);
        None
    }
}

/// Una carpeta para una canción nueva en la carpeta de proyectos («Nombre», «Nombre 2»…).
fn carpeta_libre(nombre: &str) -> PathBuf {
    let raiz = nucleo::proyecto::Ajustes::cargar().carpeta_proyectos();
    let limpio: String = nombre.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
    let mut dir = raiz.join(limpio.trim());
    let mut k = 2;
    while dir.exists() {
        dir = raiz.join(format!("{} {k}", limpio.trim()));
        k += 1;
    }
    dir
}

/// Crea una canción vacía (120 BPM, 4/4) y devuelve su carpeta.
fn nueva_cancion(nombre: &str) -> Result<PathBuf, String> {
    let dir = carpeta_libre(nombre);
    std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo crear la carpeta: {e}"))?;
    let mut p = project::Project { bpm: 120.0, signature: (4, 4), ..Default::default() };
    p.meta.title = nombre.trim().to_string();
    p.save(&dir).map_err(|e| format!("No se pudo crear la canción: {e:#}"))?;
    Ok(dir)
}

fn copiar_carpeta(desde: &std::path::Path, hacia: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(hacia)?;
    for e in std::fs::read_dir(desde)? {
        let e = e?;
        let destino = hacia.join(e.file_name());
        if e.file_type()?.is_dir() { copiar_carpeta(&e.path(), &destino)? } else { std::fs::copy(e.path(), destino).map(|_| ())? }
    }
    Ok(())
}

/// Pide un nombre en una ventanita (Enter acepta, Esc cancela).
fn pedir_nombre(padre: &ApplicationWindow, titulo: &str, actual: &str, listo: impl Fn(String) + 'static) {
    let (v, cuerpo, pie) = dialogo::ventana(Some(padre), titulo, 380);
    let g = dialogo::seccion(&cuerpo, "Nombre");
    let entrada = gtk::Entry::new();
    entrada.set_text(actual);
    dialogo::fila(&g, "Nombre", &entrada);
    let b = dialogo::botones(&pie, &["Cancelar", "Aceptar"]);
    let (cancelar, aceptar) = (b[0].clone(), b[1].clone());
    let listo = Rc::new(listo);
    let hecho = {
        let (v, entrada, listo) = (v.clone(), entrada.clone(), listo.clone());
        move || {
            let t = entrada.text().trim().to_string();
            if !t.is_empty() {
                listo(t);
            }
            v.close();
        }
    };
    let h2 = hecho.clone();
    entrada.connect_activate(move |_| h2());
    aceptar.connect_clicked(move |_| hecho());
    let v2 = v.clone();
    cancelar.connect_clicked(move |_| v2.close());
    v.present();
    entrada.grab_focus();
}

fn construir(app: &Application) {
    if let Some(ajustes) = gtk::Settings::default() {
        ajustes.set_gtk_application_prefer_dark_theme(true);
    }
    let proveedor = CssProvider::new();
    proveedor.load_from_string(TEMA);
    if let Some(pantalla) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&pantalla, &proveedor, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }

    // Motor de audio con la configuración guardada (la misma que usa la interfaz de Slint).
    let ajustes = nucleo::proyecto::Ajustes::cargar();
    let (motor, aviso_motor) = match engine::Engine::start(&ajustes.audio()) {
        Ok((motor, flujos)) => (Some(Motor { motor, _flujos: Box::new(flujos) }), String::new()),
        Err(e) => (None, format!(" · sin audio: {e:#}")),
    };
    let estado = Rc::new(App { en_inicio: Cell::new(true), motor, bpm: Cell::new(120.0), metrica: Cell::new((4, 4)), cargando: RefCell::new(None), dir: RefCell::new(None), cambios: Cell::new(false), metronomo: Cell::new(false), looping: Cell::new(false), atras: RefCell::new(vec![]), adelante: RefCell::new(vec![]), ultimo_paso: Cell::new(None), pistas: RefCell::new(vec![]), elegida: Cell::new(None), importando: RefCell::new(None), seguir: Cell::new(true), herramienta: Cell::new(0), iman: Cell::new(true), rejilla: Cell::new(4), modo_edicion: Cell::new(Default::default()), inteligente: Cell::new(true), punch: Cell::new(false), escritura: RefCell::new(Default::default()), trim_previo: RefCell::new(Default::default()), region: Cell::new(None), portapapeles: RefCell::new(None), midi: RefCell::new(None), midi_nombres: RefCell::new(vec![]), cuenta: Cell::new(false), cuenta_compases: Cell::new(1), al_cambiar: RefCell::new(None), niveles: RefCell::new(vec![]), nivel_master: Cell::new(0.0), grabacion: RefCell::new(Default::default()), ventanas: RefCell::new(Default::default()), cadena_copiada: RefCell::new(vec![]), autoguardado: Cell::new(std::time::Instant::now()), aviso: RefCell::new(None), acordes: RefCell::new(vec![]), grupos: RefCell::new(vec![]), marcadores: RefCell::new(vec![]), marcas_color: RefCell::new(vec![]), carpetas: RefCell::new(vec![]), vcas: RefCell::new(vec![]), controles: RefCell::new(Default::default()), ventana: RefCell::new(None), fx_copiado: RefCell::new(None), videos: RefCell::new(Default::default()), visor: RefCell::new(None) });
    // Plugins VST3, VST2 y LV2: se buscan en otro hilo; el catálogo de efectos los suma al terminar.
    nucleo::plugins::buscar(nucleo::plugins::carpetas(&nucleo::proyecto::Ajustes::cargar()));
    vigilar_plugins();
    if let Some(mo) = &estado.motor {
        let aj = nucleo::proyecto::Ajustes::cargar();
        mo.motor.dim_solo.store(aj.dim_solo.unwrap_or(false), Relaxed);
        mo.motor.dim_db.set(aj.dim_db.unwrap_or(-20.0));
        mo.motor.multinucleo.store(aj.multinucleo.unwrap_or(true), Relaxed);
    }
    estado.poner_tempo(120.0);
    estado.poner_metrica(4, 4);
    estado.conectar_midi();
    // QUANTUM_ABRIR=carpeta: abre esa canción al arrancar (pruebas y capturas).
    if let Some(d) = std::env::var_os("QUANTUM_ABRIR") {
        estado.abrir(PathBuf::from(d));
    }

    // ── Barra superior ──
    let barra = Caja::new(Orientation::Horizontal, 0);
    barra.add_css_class("barra");
    barra.set_vexpand(false);
    let logo = Caja::new(Orientation::Vertical, 0);
    logo.set_valign(Align::Center);
    logo.add_css_class("capsula");
    let nombre = Label::new(Some("QUANTUM"));
    nombre.add_css_class("logo");
    let version = Label::new(Some(&format!("v{} · GTK", env!("CARGO_PKG_VERSION"))));
    version.add_css_class("version");
    version.set_halign(Align::Start);
    logo.append(&nombre);
    logo.append(&version);
    barra.append(&logo);
    let inicio_pagina = capsula();
    let b_inicio = Button::new();
    b_inicio.set_child(Some(&con_icono("casa", "Inicio")));
    b_inicio.set_detailed_action_name("app.pagina-inicio");
    b_inicio.set_tooltip_text(Some("Página de inicio: canciones recientes"));
    inicio_pagina.append(&b_inicio);
    barra.append(&inicio_pagina);

    let vistas = capsula();
    for (k, (t, i)) in [("Arreglo", "arreglo"), ("Mixer", "mixer"), ("Master", "master")].iter().enumerate() {
        let b = ToggleButton::new();
        b.set_child(Some(&con_icono(i, t)));
        b.set_detailed_action_name(&format!("app.vista::{k}"));
        vistas.append(&b);
    }
    barra.append(&vistas);

    let herramientas = capsula();
    for (k, (i, a)) in [("puntero", "Puntero (V)"), ("cuchilla", "Cuchilla (C)"), ("borrar", "Goma (E)"), ("silenciar", "Silenciar regiones (U)"), ("lapiz", "Lápiz: automatización (P)")].iter().enumerate() {
        herramientas.append(&interruptor(i, &format!("app.herramienta::{k}"), a));
    }
    let inteligente = interruptor("inteligente", "app.inteligente", "Herramienta inteligente (Y): con el puntero, arriba de la región marca un rango, abajo mueve, y en la unión de dos regiones hace un fundido cruzado");
    herramientas.append(&inteligente);
    herramientas.append(&separador());
    // Modo de edición: Libre · Rejilla · Shuffle · Spot (Alt+1…4).
    let modo_boton = gtk::MenuButton::new();
    modo_boton.set_child(Some(&con_icono("modo", "Rejilla")));
    modo_boton.set_always_show_arrow(false);
    modo_boton.add_css_class("rejilla");
    modo_boton.set_tooltip_text(Some("Modo de edición (Alt+1 Libre · Alt+2 Rejilla · Alt+3 Shuffle · Alt+4 Spot)"));
    let menu_modo = gio::Menu::new();
    for (k, m) in nucleo::barajar::ModoEdicion::TODOS.iter().enumerate() {
        let item = gio::MenuItem::new(Some(&format!("{}    Alt+{}", m.nombre(), k + 1)), Some(&format!("app.modo-edicion::{}", m.nombre().to_lowercase())));
        menu_modo.append_item(&item);
    }
    modo_boton.set_menu_model(Some(&menu_modo));
    herramientas.append(&modo_boton);
    let iman = interruptor("iman", "app.iman", "Ajustar a la rejilla (N)");
    iman.add_css_class("ambar");
    herramientas.append(&iman);
    let rejilla = gtk::MenuButton::new();
    rejilla.set_child(Some(&con_icono("rejilla", "1/4")));
    rejilla.set_always_show_arrow(false);
    rejilla.add_css_class("rejilla");
    rejilla.set_tooltip_text(Some("Paso de la rejilla"));
    let menu_rejilla = gio::Menu::new();
    for (t, v) in [("Compás", 1), ("1/2", 2), ("1/4", 4), ("1/8", 8), ("1/16", 16)] {
        menu_rejilla.append(Some(t), Some(&format!("app.rejilla::{v}")));
    }
    rejilla.set_menu_model(Some(&menu_rejilla));
    herramientas.append(&rejilla);
    herramientas.append(&separador());
    herramientas.append(&boton("lupa-menos", "app.alejar", "Alejar (Ctrl+−)"));
    herramientas.append(&boton("lupa-mas", "app.acercar", "Acercar (Ctrl++)"));
    herramientas.append(&separador());
    // Carpetas y grupos: las pistas elegidas (Ctrl/Mayús+clic en las cabeceras) a una carpeta o a
    // un grupo, y deshacerlos.
    let carpeta_b = gtk::MenuButton::new();
    carpeta_b.add_css_class("icono");
    carpeta_b.set_child(Some(&icono("carpeta")));
    carpeta_b.set_tooltip_text(Some("Agrupar o desagrupar las pistas elegidas (en una carpeta o en un grupo)"));
    let menu_carpeta = gio::Menu::new();
    menu_carpeta.append(Some("Poner las elegidas en una carpeta    Ctrl+Mayús+F"), Some("app.crear-carpeta"));
    menu_carpeta.append(Some("Carpeta con bus (suma su sonido)"), Some("app.crear-carpeta-bus"));
    menu_carpeta.append(Some("Agrupar las elegidas    Ctrl+G"), Some("app.agrupar"));
    menu_carpeta.append(Some("Desagrupar    Ctrl+Mayús+G"), Some("app.desagrupar"));
    carpeta_b.set_menu_model(Some(&menu_carpeta));
    herramientas.append(&carpeta_b);
    herramientas.append(&boton("tomas", "app.tomas-todas", "Contraer o expandir las tomas de todas las pistas (Mayús+T)"));
    let centro_b = Caja::new(Orientation::Horizontal, 0);
    centro_b.append(&herramientas);

    let der_b = Caja::new(Orientation::Horizontal, 0);
    let paneles = capsula();
    // El inspector se abre y cierra desde la izquierda de la barra (o con la tecla I).
    let insp_b = interruptor("inspector", "app.inspector", "Inspector de la pista elegida (I)");
    let insp_caps = capsula();
    insp_caps.append(&insp_b);
    barra.insert_child_after(&insp_caps, Some(&logo));
    paneles.append(&interruptor("panel", "app.panel", "Panel inferior (D)"));
    paneles.append(&interruptor("biblioteca", "app.biblioteca", "Biblioteca (B)"));
    der_b.append(&paneles);
    // Izquierda, centro y derecha (el centro queda centrado de verdad, aunque los lados midan distinto).
    let barra_cb = gtk::CenterBox::new();
    barra_cb.add_css_class("barra");
    barra.remove_css_class("barra");
    barra_cb.set_start_widget(Some(&barra));
    barra_cb.set_end_widget(Some(&der_b));

    // ── Cuerpo: inspector, centro y biblioteca; abajo, el panel inferior ──
    let panel = |titulo: &str, ancho: i32, alto: i32| {
        let p = Caja::new(Orientation::Vertical, 0);
        p.add_css_class("panel");
        p.set_size_request(ancho, alto);
        let t = Label::new(Some(titulo));
        t.add_css_class("titulo");
        t.set_halign(Align::Start);
        p.append(&t);
        p
    };
    // Inspector y biblioteca: angostos al empezar; un divisor que se arrastra cambia su ancho.
    let inspector = panel("INSPECTOR", 150, -1);
    let biblioteca = panel("BIBLIOTECA", 170, -1);
    let bib = biblioteca::Biblioteca::nueva(&estado);
    biblioteca.append(&bib.raiz);
    // QUANTUM_PRUEBA_PREESCUCHA=archivo: lo escucha en la biblioteca al arrancar (capturas).
    if let Some(f) = std::env::var_os("QUANTUM_PRUEBA_PREESCUCHA") {
        let b2 = bib.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(1200), move || b2.escuchar_ruta(PathBuf::from(f)));
    }
    // Panel de abajo: el mixer (canales bajo el arreglo) o el piano roll, en pestañas.
    let inferior = panel("", -1, 300);
    if let Some(t) = inferior.first_child() {
        t.set_visible(false);
    }
    let roll = pianoroll::Roll::nuevo(&estado);
    let abajo_pila = gtk::Stack::new();
    abajo_pila.set_vexpand(true);
    let pestanas = gtk::StackSwitcher::new();
    pestanas.set_stack(Some(&abajo_pila));
    pestanas.set_halign(Align::Start);
    pestanas.add_css_class("pestanas");
    pestanas.set_margin_start(8);
    pestanas.set_margin_top(4);
    pestanas.set_margin_bottom(4);
    inferior.append(&pestanas);
    inferior.append(&abajo_pila);
    inspector.set_visible(false);
    // Contenido del inspector (la pista elegida), con desplazamiento.
    let insp_caja = Caja::new(Orientation::Vertical, 6);
    insp_caja.add_css_class("inspector");
    insp_caja.set_margin_start(6);
    insp_caja.set_margin_end(6);
    insp_caja.set_margin_bottom(10);
    let insp_desplazar = gtk::ScrolledWindow::new();
    // Nunca de costado: el panel toma el ancho que pide su contenido (así nada queda cortado).
    insp_desplazar.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    insp_desplazar.set_vexpand(true);
    insp_desplazar.set_child(Some(&insp_caja));
    // QUANTUM_INSPECTOR_FIN: el inspector abierto y desplazado hasta abajo (capturas).
    if std::env::var_os("QUANTUM_INSPECTOR_FIN").is_some() {
        let d = insp_desplazar.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
            let a = d.vadjustment();
            a.set_value(a.upper());
            glib::ControlFlow::Continue
        });
    }
    inspector.append(&insp_desplazar);
    inferior.set_visible(false);
    let mixer_hook: Rc<RefCell<Vec<Rc<mixer::Mixer>>>>;
    // Página de inicio en pestañas (Canciones, Proyectos, Audio, MIDI).
    let titulo_vista = Label::new(Some("QUANTUM"));
    titulo_vista.add_css_class("grande");
    let detalle = Label::new(Some("Canciones, proyectos y ajustes"));
    detalle.add_css_class("detalle");
    let lista = Caja::new(Orientation::Vertical, 6);
    mostrar_recientes(&lista, &estado);
    let centro = inicio::pagina(&estado, &lista, &titulo_vista, &detalle);
    centro.add_css_class("panel");
    centro.set_hexpand(true);
    centro.set_vexpand(true);
    // El centro: las canciones recientes hasta que se abre una; después, el arreglo.
    let arr = arreglo::Arreglo::new(estado.clone());
    {
        let a = arr.clone();
        let m2: Rc<RefCell<Vec<Rc<mixer::Mixer>>>> = Rc::new(RefCell::new(vec![]));
        let m3 = m2.clone();
        *estado.al_cambiar.borrow_mut() = Some(Rc::new(move || {
            a.redibujar();
            for m in m3.borrow().iter() {
                m.actualizar_rango();
            }
        }));
        mixer_hook = m2;
    }
    // Soltar archivos de audio desde el escritorio: sobre una pista de audio van a esa pista, en el
    // lugar donde se sueltan; en un lugar vacío, una pista nueva por archivo.
    {
        let soltar = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        let (a, e) = (arr.clone(), estado.clone());
        soltar.connect_drop(move |_, valor, x, y| {
            let Ok(lista) = valor.get::<gdk::FileList>() else { return false };
            let archivos: Vec<PathBuf> = lista.files().iter().filter_map(|f| f.path()).collect();
            let (pista, tiempo) = a.lugar_en(x, y);
            let audio = pista.filter(|&k| e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Audio));
            e.importar(archivos, audio, tiempo).is_ok()
        });
        arr.raiz.add_controller(soltar);
    }
    // Soltar un efecto o instrumento de la biblioteca sobre una pista.
    {
        let soltar = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::COPY);
        let (a, e) = (arr.clone(), estado.clone());
        soltar.connect_drop(move |_, valor, x, y| {
            let Ok(dato) = valor.get::<String>() else { return false };
            let (pista, _) = a.lugar_en(x, y);
            biblioteca::soltar(&e, &dato, pista)
        });
        arr.raiz.add_controller(soltar);
    }
    let marco = Caja::new(Orientation::Vertical, 0);
    marco.add_css_class("panel");
    marco.set_overflow(gtk::Overflow::Hidden);
    marco.append(&arr.raiz);
    let pila = gtk::Stack::new();
    // Solo la página a la vista cuenta para el ancho mínimo (si no, el Master, aunque esté oculto,
    // no deja achicar la ventana).
    pila.set_hhomogeneous(false);
    pila.set_vhomogeneous(false);
    pila.set_hexpand(true);
    pila.set_vexpand(true);
    // La página de inicio, con desplazamiento: así no le impone su alto mínimo al arreglo (que
    // comparte la pila) cuando el panel de abajo sube.
    let centro_desp = gtk::ScrolledWindow::new();
    centro_desp.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    centro_desp.set_child(Some(&gtk::Box::new(Orientation::Vertical, 0)));
    let centro_desp_inicio = gtk::ScrolledWindow::new();
    centro_desp_inicio.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    centro_desp_inicio.set_vexpand(true);
    centro_desp_inicio.set_child(Some(&centro));
    pila.add_named(&centro_desp, Some("inicio"));
    pila.add_named(&marco, Some("arreglo"));
    let mix = mixer::Mixer::new(estado.clone());
    let marco_mix = Caja::new(Orientation::Vertical, 0);
    marco_mix.add_css_class("panel");
    marco_mix.append(&mix.raiz);
    pila.add_named(&marco_mix, Some("mixer"));
    // El mismo mixer en el panel de abajo (bajo el arreglo), compacto.
    let mix_abajo = mixer::Mixer::new(estado.clone());
    mix_abajo.raiz.set_vexpand(true);
    // Pestañas de abajo: primero los dispositivos de la pista elegida (instrumento y efectos en
    // fila), después los editores, el mixer y el teclado.
    let rack = rack::Rack::nuevo(&estado);
    abajo_pila.add_titled(&rack.raiz, Some("efectos"), "Dispositivos");
    abajo_pila.add_titled(&roll.raiz, Some("editor"), "Piano roll");
    let patron = patron::Patron::nuevo(&estado);
    abajo_pila.add_titled(&patron.raiz, Some("patron"), "Patrón");
    let ed_audio = editor_audio::EditorAudio::nuevo(&estado);
    abajo_pila.add_titled(&ed_audio.raiz, Some("audio"), "Audio");
    let afinacion = afinacion_ui::Afinacion::nueva(&estado);
    abajo_pila.add_titled(&afinacion.raiz, Some("afinacion"), "Matizar");
    abajo_pila.add_titled(&mix_abajo.raiz, Some("mixer"), "Mixer");
    let teclado = teclado::Teclado::nuevo(&estado);
    abajo_pila.add_titled(&teclado.raiz, Some("teclado"), "Teclado");
    {
        let m = mix_abajo.clone();
        inferior.connect_map(move |_| m.actualizar_rango());
    }
    mixer_hook.borrow_mut().extend([mix.clone(), mix_abajo.clone()]);
    // Soltar un efecto de la biblioteca sobre una tira del mixer (o el Master).
    for m in [mix.clone(), mix_abajo.clone()] {
        let soltar = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::COPY);
        let e = estado.clone();
        let m2 = m.clone();
        soltar.connect_drop(move |_, valor, x, y| {
            let Ok(dato) = valor.get::<String>() else { return false };
            match m2.tira_en(x, y) {
                Some((Some(k), _)) => biblioteca::soltar(&e, &dato, Some(k)),
                Some((None, _)) => biblioteca::soltar_master(&e, &dato),
                None => false,
            }
        });
        m.area.add_controller(soltar);
    }
    let mas = master::Master::nuevo(&estado);
    pila.add_named(&mas.raiz, Some("master"));
    // El centro y el panel de abajo con un divisor que se arrastra para cambiar su alto.
    let columna = gtk::Paned::new(Orientation::Vertical);
    columna.set_hexpand(true);
    columna.set_wide_handle(false);
    // Franja de herramientas de edición sobre el arreglo (puntero, cuchilla, rejilla, zoom): van con
    // lo que editan, no en la barra de arriba.
    let barra_herr = Caja::new(Orientation::Horizontal, 0);
    barra_herr.add_css_class("barra-herr");
    // O en una columna a la izquierda del arreglo (se arrastra de su agarre; ver `mover_herramientas`).
    let barra_izq = Caja::new(Orientation::Vertical, 0);
    barra_izq.add_css_class("barra-herr");
    barra_izq.add_css_class("vertical");
    // Con desplazamiento: la columna no impone su alto a la ventana.
    let izq_marco = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vscrollbar_policy(gtk::PolicyType::External).propagate_natural_width(true).child(&barra_izq).build();
    let fila_centro = Caja::new(Orientation::Horizontal, 0);
    fila_centro.append(&izq_marco);
    fila_centro.append(&pila);
    pila.set_hexpand(true);
    let arriba_centro = Caja::new(Orientation::Vertical, 0);
    arriba_centro.append(&barra_herr);
    arriba_centro.append(&fila_centro);
    let lugares = LugaresHerramientas { herramientas: centro_b.clone(), capsula: herramientas.clone(), arriba: barra.clone(), arreglo: barra_herr.clone(), izquierda: barra_izq.clone(), izq_marco: izq_marco.clone().upcast() };
    lugares.mover(&nucleo::proyecto::Ajustes::cargar().lugar_herramientas);
    {
        // Agarre al principio de la barra: arrastrarlo y soltarlo arriba (en la barra del
        // transporte), sobre el arreglo o a la izquierda.
        let agarre = gtk::DrawingArea::new();
        agarre.set_content_width(10);
        agarre.set_content_height(24);
        agarre.set_valign(Align::Center);
        agarre.set_halign(Align::Center);
        agarre.add_css_class("agarre");
        agarre.set_cursor_from_name(Some("grab"));
        agarre.set_tooltip_text(Some("Mover la barra de herramientas: arrástrala arriba, sobre el arreglo o a la izquierda (o haz clic para elegir)"));
        agarre.set_draw_func(|_, cr, w, h| {
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.35);
            for fila in 0..4 {
                for col in 0..2 {
                    let (x, y) = (w as f64 / 2.0 - 2.5 + col as f64 * 5.0, h as f64 / 2.0 - 7.5 + fila as f64 * 5.0);
                    cr.arc(x, y, 1.1, 0.0, std::f64::consts::TAU);
                    let _ = cr.fill();
                }
            }
        });
        let guardar = |lugar: &str| {
            let mut aj = nucleo::proyecto::Ajustes::cargar();
            aj.lugar_herramientas = lugar.to_string();
            aj.guardar();
        };
        let gesto = gtk::GestureDrag::new();
        let (l, a) = (lugares.clone(), agarre.clone());
        gesto.connect_drag_end(move |g, dx, dy| {
            let Some((x0, y0)) = g.start_point() else { return };
            // Un clic sin arrastrar: el menú con los tres lugares.
            if dx.abs() < 4.0 && dy.abs() < 4.0 {
                let pop = gtk::Popover::new();
                pop.set_parent(&a);
                pop.set_has_arrow(true);
                let caja = Caja::new(Orientation::Vertical, 2);
                let t = Label::new(Some("BARRA DE HERRAMIENTAS"));
                t.add_css_class("menu-titulo");
                t.set_xalign(0.0);
                caja.append(&t);
                for (lugar, texto) in [("arriba", "Arriba, junto a las vistas"), ("arreglo", "Sobre el arreglo"), ("izquierda", "A la izquierda, en columna")] {
                    let b = Button::with_label(texto);
                    b.add_css_class("menu-opcion");
                    if let Some(l) = b.child().and_downcast::<Label>() {
                        l.set_xalign(0.0);
                    }
                    let (l, p) = (l.clone(), pop.clone());
                    b.connect_clicked(move |_| {
                        p.popdown();
                        l.mover(lugar);
                        guardar(lugar);
                    });
                    caja.append(&b);
                }
                pop.set_child(Some(&caja));
                pop.connect_closed(|p| p.unparent());
                pop.popup();
                return;
            }
            let Some(raiz) = a.root() else { return };
            let Some(p) = a.compute_point(&raiz, &gtk::graphene::Point::new((x0 + dx) as f32, (y0 + dy) as f32)) else { return };
            let lugar = l.lugar_en(&raiz, p.x() as f64, p.y() as f64);
            l.mover(lugar);
            guardar(lugar);
        });
        agarre.add_controller(gesto);
        centro_b.prepend(&agarre);
    }
    columna.set_start_child(Some(&arriba_centro));
    columna.set_end_child(Some(&inferior));
    columna.set_resize_end_child(false);
    columna.set_shrink_end_child(false);
    // El arreglo se puede achicar todo lo que haga falta (el panel de abajo sube sin tope).
    columna.set_shrink_start_child(true);
    // Inspector | centro | biblioteca, con divisores que se arrastran. Al agrandar la ventana crece
    // el centro; los paneles de los costados conservan el ancho elegido.
    let con_biblioteca = gtk::Paned::new(Orientation::Horizontal);
    con_biblioteca.set_wide_handle(false);
    con_biblioteca.set_start_child(Some(&columna));
    con_biblioteca.set_end_child(Some(&biblioteca));
    con_biblioteca.set_resize_end_child(false);
    con_biblioteca.set_shrink_end_child(false);
    con_biblioteca.set_shrink_start_child(false);
    // La biblioteca empieza con 320 px (entran sus cuatro pestañas) y conserva el ancho que se le dé al arrastrar el divisor,
    // aunque cambie el tamaño de la ventana.
    {
        let ancho = Rc::new(Cell::new(320));
        // El último máximo visto: si el máximo cambió, el divisor lo movió el tamaño de la ventana,
        // no el usuario.
        let max_visto = Rc::new(Cell::new(-1));
        let (a, m) = (ancho.clone(), max_visto.clone());
        con_biblioteca.connect_notify_local(Some("max-position"), move |pn, _| {
            m.set(pn.max_position());
            pn.set_position((pn.width() - a.get()).max(0));
        });
        con_biblioteca.connect_notify_local(Some("position"), move |pn, _| {
            if pn.max_position() > 0 && pn.max_position() == max_visto.get() {
                ancho.set((pn.width() - pn.position()).max(120));
            }
        });
    }
    // La biblioteca se puede sacar a su propia ventana (por ejemplo, a otro monitor) con el botón de
    // su título, y vuelve a su lugar al cerrar esa ventana o con el mismo botón.
    {
        let titulo = biblioteca.first_child();
        let cab = Caja::new(Orientation::Horizontal, 4);
        if let Some(t) = titulo {
            biblioteca.remove(&t);
            t.set_hexpand(true);
            cab.append(&t);
        }
        let sacar = Button::new();
        sacar.add_css_class("icono");
        sacar.add_css_class("flat");
        sacar.set_child(Some(&icono("ventana-aparte")));
        sacar.set_valign(Align::Center);
        sacar.set_margin_end(8);
        sacar.set_tooltip_text(Some("Abrir la biblioteca en su propia ventana (por ejemplo, en otro monitor)"));
        cab.append(&sacar);
        biblioteca.prepend(&cab);
        // QUANTUM_BIBLIOTECA_APARTE=1: la saca a su ventana al abrir (pruebas y capturas).
        if std::env::var_os("QUANTUM_BIBLIOTECA_APARTE").is_some() {
            let s = sacar.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || s.emit_clicked());
        }
        let suelta: Rc<RefCell<Option<gtk::Window>>> = Rc::new(RefCell::new(None));
        let (bib, cb, app) = (biblioteca.clone(), con_biblioteca.clone(), app.clone());
        sacar.connect_clicked(move |b| {
            if let Some(v) = suelta.borrow().clone() {
                v.close();
                return;
            }
            cb.set_end_child(None::<&gtk::Widget>);
            let v = gtk::Window::builder().application(&app).title("Biblioteca · QUANTUM").default_width(380).default_height(900).build();
            v.add_css_class("quantum");
            bib.set_visible(true);
            v.set_child(Some(&bib));
            b.set_tooltip_text(Some("Volver a poner la biblioteca en la ventana principal"));
            let (bib, cb, s2, b2) = (bib.clone(), cb.clone(), suelta.clone(), b.clone());
            v.connect_close_request(move |v| {
                v.set_child(None::<&gtk::Widget>);
                cb.set_end_child(Some(&bib));
                s2.borrow_mut().take();
                b2.set_tooltip_text(Some("Abrir la biblioteca en su propia ventana (por ejemplo, en otro monitor)"));
                glib::Propagation::Proceed
            });
            v.present();
            *suelta.borrow_mut() = Some(v);
        });
    }
    let medio = gtk::Paned::new(Orientation::Horizontal);
    medio.set_vexpand(true);
    medio.set_wide_handle(false);
    medio.set_start_child(Some(&inspector));
    medio.set_end_child(Some(&con_biblioteca));
    medio.set_resize_start_child(false);
    medio.set_shrink_start_child(false);
    medio.set_shrink_end_child(false);
    // El inspector, ancho como para leerlo cómodo.
    medio.set_position(236);

    // ── Transporte, en la barra de arriba (como en los DAW modernos): al centro el tiempo, el
    // compás, el transporte y el loop, con el metrónomo, el tempo y la métrica; a la derecha el
    // rendimiento, el vúmetro del master y los paneles ──
    let abajo = Caja::new(Orientation::Horizontal, 10);
    abajo.set_valign(Align::Center);
    let (abajo_izq, abajo_centro, abajo_der) = (Caja::new(Orientation::Horizontal, 0), Caja::new(Orientation::Horizontal, 0), Caja::new(Orientation::Horizontal, 0));
    abajo_centro.add_css_class("transporte-centro");
    abajo.append(&abajo_centro);
    abajo.append(&abajo_der);
    barra_cb.set_center_widget(Some(&abajo));
    der_b.prepend(&abajo_izq);
    let dato = |titulo: &str| {
        let c = capsula();
        c.add_css_class("dato");
        let caja = Caja::new(Orientation::Vertical, 0);
        caja.set_valign(Align::Center);
        caja.set_margin_start(8);
        caja.set_margin_end(8);
        let v = Label::new(None);
        v.add_css_class("dato-valor");
        v.set_halign(Align::Start);
        v.set_xalign(0.0);
        v.set_width_chars(11);
        let t = Label::new(Some(titulo));
        t.add_css_class("leyenda");
        t.set_halign(Align::Start);
        caja.append(&v);
        caja.append(&t);
        c.append(&caja);
        (c, v)
    };
    let rendimiento = capsula();
    rendimiento.add_css_class("dato");
    let midi_luz = gtk::DrawingArea::new();
    midi_luz.set_size_request(8, 8);
    midi_luz.set_valign(Align::Center);
    midi_luz.set_margin_start(10);
    midi_luz.set_tooltip_text(Some("Actividad MIDI: se enciende con cada nota o perilla"));
    let luz_midi = Rc::new(Cell::new(false));
    {
        let encendida = luz_midi.clone();
        midi_luz.set_draw_func(move |_, cr, w, h| {
            cr.arc(w as f64 / 2.0, h as f64 / 2.0, w.min(h) as f64 / 2.0, 0.0, std::f64::consts::TAU);
            if encendida.get() { cr.set_source_rgb(0.30, 0.85, 0.55) } else { cr.set_source_rgba(1.0, 1.0, 1.0, 0.18) }
            let _ = cr.fill();
        });
    }
    let caja_rend = Caja::new(Orientation::Vertical, 0);
    caja_rend.set_valign(Align::Center);
    caja_rend.set_margin_start(6);
    caja_rend.set_margin_end(8);
    let dsp = Label::new(Some("DSP 0 %"));
    dsp.set_width_chars(8);
    dsp.set_xalign(0.0);
    dsp.add_css_class("dato-valor");
    dsp.set_halign(Align::Start);
    let t_rend = Label::new(Some("MIDI · RENDIMIENTO"));
    t_rend.add_css_class("leyenda");
    caja_rend.append(&dsp);
    caja_rend.append(&t_rend);
    rendimiento.append(&midi_luz);
    rendimiento.append(&caja_rend);
    abajo_izq.append(&rendimiento);
    let (caja_khz, khz) = dato("KHZ · LATENCIA");
    abajo_izq.append(&caja_khz);
    let (caja_disco, disco) = dato("GRABACIÓN LIBRE");
    caja_disco.set_tooltip_text(Some("Tiempo de grabación estéreo de 24 bits que entra en el disco de la canción"));
    abajo_izq.append(&caja_disco);

    let (caja_tiempo, tiempo) = visor("SEGUNDOS", 86);
    abajo_centro.append(&caja_tiempo);
    let (caja_pos, posicion) = visor("COMPASES", 74);
    abajo_centro.append(&caja_pos);
    let transporte = capsula();
    transporte.append(&boton("inicio", "app.inicio", "Ir al inicio (Inicio)"));
    transporte.append(&boton("atras", "app.atras", "Un compás atrás (,)"));
    transporte.append(&boton("adelante", "app.adelante", "Un compás adelante (.)"));
    transporte.append(&boton("detener", "app.detener", "Detener (otra vez: al inicio)"));
    let play = boton("reproducir", "app.reproducir", "Reproducir / pausa (Espacio)");
    play.add_css_class("play");
    transporte.append(&play);
    let grabar = interruptor("grabar", "app.grabar", "Grabar en las pistas armadas (Ctrl+R)");
    grabar.add_css_class("grabar");
    transporte.append(&grabar);
    transporte.append(&separador());
    transporte.append(&interruptor("loop", "app.loop", "Loop (L)"));
    // Punch: graba solo dentro del rango marcado (o del loop), sonando desde un poco antes.
    let punch = ToggleButton::new();
    punch.set_child(Some(&icono("punch")));
    punch.add_css_class("icono");
    punch.set_detailed_action_name("app.punch");
    punch.set_tooltip_text(Some("Punch (Mayús+P): graba solo dentro del rango marcado (o del loop), sonando desde 2 s antes; termina 1 s después del rango"));
    transporte.append(&punch);
    transporte.append(&interruptor("seguir", "app.seguir", "Seguir la reproducción (F)"));
    abajo_centro.append(&transporte);
    let (caja_loop, loop_txt) = visor("LOOP", 76);
    abajo_centro.append(&caja_loop);

    // Metrónomo: encender, cuenta previa y todas sus opciones.
    let metro = capsula();
    metro.append(&interruptor("metronomo", "app.metronomo", "Metrónomo (K)"));
    // Cuenta de tiempos: un punto por tiempo del compás; mientras suena se enciende el tiempo en
    // curso (el primero, en naranja; los demás, en blanco), como la luz de un metrónomo.
    let tiempos_luz = gtk::DrawingArea::new();
    let cuenta_luz: Rc<Cell<(u32, i32)>> = Rc::new(Cell::new((4, -1)));
    {
        let c = cuenta_luz.clone();
        tiempos_luz.set_content_height(28);
        tiempos_luz.set_valign(Align::Center);
        tiempos_luz.set_margin_start(4);
        tiempos_luz.set_margin_end(4);
        tiempos_luz.set_tooltip_text(Some("Cuenta de tiempos del compás"));
        tiempos_luz.set_content_width(38);
        tiempos_luz.set_draw_func(move |_, cr, w, h| {
            let (n, actual) = c.get();
            let n = n.clamp(1, 16);
            let paso = 9.0;
            for i in 0..n {
                let (x, y) = (5.0 + i as f64 * paso, h as f64 / 2.0);
                let encendido = actual == i as i32;
                if encendido {
                    if i == 0 { cr.set_source_rgb(0.941, 0.525, 0.176) } else { cr.set_source_rgb(0.92, 0.92, 0.92) }
                } else {
                    cr.set_source_rgba(1.0, 1.0, 1.0, if i == 0 { 0.28 } else { 0.14 });
                }
                cr.arc(x, y, if encendido { 3.4 } else { 2.6 }, 0.0, std::f64::consts::TAU);
                let _ = cr.fill();
            }
            let _ = w;
        });
    }
    metro.append(&tiempos_luz);
    let cuenta_b = ToggleButton::new();
    cuenta_b.add_css_class("icono");
    cuenta_b.set_child(Some(&icono("cuenta")));
    cuenta_b.set_detailed_action_name("app.cuenta");
    cuenta_b.set_tooltip_text(Some("Cuenta previa antes de reproducir"));
    metro.append(&cuenta_b);
    let opciones = gtk::MenuButton::new();
    opciones.set_child(Some(&icono("opciones")));
    opciones.set_tooltip_text(Some("Opciones del metrónomo"));
    opciones.set_popover(Some(&opciones_metronomo(&estado)));
    metro.append(&opciones);
    abajo_der.append(&metro);
    let (caja_bpm, bpm) = visor("TEMPO", 60);
    caja_bpm.set_tooltip_text(Some("Tempo: rueda del mouse ±1 (Mayús ±10) · Ctrl ↑ / Ctrl ↓"));
    abajo_der.append(&caja_bpm);
    let (caja_metrica, metrica) = visor("MÉTRICA", 58);
    caja_metrica.set_tooltip_text(Some("Métrica: clic para elegir"));
    abajo_der.append(&caja_metrica);
    // Vúmetro del master.
    let vu_caja = capsula();
    let vu = gtk::DrawingArea::new();
    vu.set_size_request(104, 28);
    vu.set_valign(Align::Center);
    vu.set_margin_start(8);
    vu.set_margin_end(8);
    vu.set_tooltip_text(Some("Nivel del master (−60 a 0 dBFS)"));
    let nivel_vu = Rc::new(Cell::new((0f32, 0f32)));
    {
        let n = nivel_vu.clone();
        vu.set_draw_func(move |_, cr, w, h| {
            let (w, h) = (w as f64, h as f64);
            let (nivel, pico) = n.get();
            let pos = |x: f32| (((20.0 * x.max(1e-6).log10() + 60.0) / 60.0).clamp(0.0, 1.0)) as f64;
            let (barra_h, y) = (8.0, 4.0);
            // Riel oscuro, el nivel en degradé continuo (verde, amarillo, rojo) y el pico.
            arreglo_redondeado(cr, 0.0, y, w, barra_h, 4.0);
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
            let _ = cr.fill();
            let f = pos(nivel);
            if f > 0.0 {
                let g = gtk::cairo::LinearGradient::new(0.0, 0.0, w, 0.0);
                g.add_color_stop_rgb(0.0, 0.2, 0.75, 0.55);
                g.add_color_stop_rgb(0.72, 0.35, 0.85, 0.45);
                g.add_color_stop_rgb(0.86, 0.98, 0.8, 0.3);
                g.add_color_stop_rgb(1.0, 0.98, 0.3, 0.27);
                arreglo_redondeado(cr, 0.0, y, (w * f).max(4.0), barra_h, 4.0);
                let _ = cr.set_source(&g);
                let _ = cr.fill();
            }
            cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
            cr.rectangle((w * pos(pico) - 1.0).max(0.0), y, 2.0, barra_h);
            let _ = cr.fill();
            // Escala: −48, −24, −12, 0.
            cr.set_source_rgba(0.56, 0.56, 0.56, 1.0);
            cr.select_font_face("Rubik", gtk::cairo::FontSlant::Normal, gtk::cairo::FontWeight::Normal);
            cr.set_font_size(7.5);
            for db in [-48.0f32, -24.0, -12.0, 0.0] {
                let x = w * pos(10f32.powf(db / 20.0)).min(0.999);
                cr.move_to((x - 6.0).clamp(0.0, w - 10.0), h - 2.0);
                let _ = cr.show_text(&format!("{}", db as i32));
            }
        });
    }
    vu_caja.append(&vu);
    der_b.insert_child_after(&vu_caja, Some(&abajo_izq));

    let estado_txt = Label::new(Some(&format!("QUANTUM GTK · {} efectos de QUANTUM{aviso_motor}", nucleo::efectos::catalogo(false).len())));
    estado_txt.add_css_class("estado");
    estado_txt.set_halign(Align::Start);
    estado_txt.set_ellipsize(gtk::pango::EllipsizeMode::End);

    let raiz = Caja::new(Orientation::Vertical, 0);
    raiz.append(&gtk::PopoverMenuBar::from_model(Some(&menus())));
    // La barra de arriba no impone su ancho a la ventana (con las herramientas arriba, en una
    // ventana chica se recorta en vez de agrandar la ventana más allá de la pantalla).
    let barra_desp = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::External).vscrollbar_policy(gtk::PolicyType::Never).propagate_natural_height(true).child(&barra_cb).build();
    raiz.append(&barra_desp);
    raiz.append(&medio);
    let abajo_izq_resp = abajo_izq.clone();
    let vu_resp = vu_caja.clone();
    raiz.append(&estado_txt);
    // Mientras se ve la página de inicio, el DAW de fondo no responde: las herramientas y el
    // transporte quedan apagados y los atajos sin Ctrl/Alt también (así se escribe tranquilo).
    let ajustar_inicio: Rc<dyn Fn(bool)> = {
        let guardados: Rc<RefCell<teclado::Atajos>> = Rc::new(RefCell::new(vec![]));
        let (app, cb, db, ab, e) = (app.clone(), centro_b.clone(), der_b.clone(), abajo.clone(), estado.clone());
        Rc::new(move |inicio: bool| {
            e.en_inicio.set(inicio);
            for w in [cb.upcast_ref::<gtk::Widget>(), db.upcast_ref(), ab.upcast_ref()] {
                w.set_sensitive(!inicio);
            }
            let mut g = guardados.borrow_mut();
            if inicio && g.is_empty() {
                *g = app
                    .list_action_descriptions()
                    .iter()
                    .filter_map(|a| {
                        let t: Vec<String> = app.accels_for_action(a).iter().map(|s| s.to_string()).collect();
                        let libre = t.iter().any(|t| gtk::accelerator_parse(t).is_some_and(|(_, m)| !m.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK)));
                        libre.then(|| (a.to_string(), t))
                    })
                    .collect();
                teclado::apagar_atajos(&app, &g);
            } else if !inicio && !g.is_empty() {
                teclado::devolver_atajos(&app, &g);
                g.clear();
            }
        })
    };
    // Mientras se abre una canción (en otro hilo): velo con la barra de avance y su porcentaje. El velo
    // también evita tocar la canción anterior a medio cambiar.
    let carga = Caja::new(Orientation::Vertical, 0);
    carga.add_css_class("carga-fondo");
    carga.set_visible(false);
    let carga_tarjeta = Caja::new(Orientation::Vertical, 10);
    carga_tarjeta.add_css_class("carga-tarjeta");
    carga_tarjeta.set_halign(Align::Center);
    carga_tarjeta.set_valign(Align::Center);
    carga_tarjeta.set_vexpand(true);
    carga_tarjeta.set_size_request(420, -1);
    let carga_titulo = Label::new(Some("Abriendo la canción"));
    carga_titulo.add_css_class("carga-titulo");
    carga_titulo.set_halign(Align::Start);
    let carga_barra = gtk::ProgressBar::new();
    carga_barra.set_show_text(true);
    carga_barra.set_text(Some("0 %"));
    let carga_paso = Label::new(Some("Leyendo la canción…"));
    carga_paso.add_css_class("carga-paso");
    carga_paso.set_halign(Align::Start);
    carga_paso.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    carga_tarjeta.append(&carga_titulo);
    carga_tarjeta.append(&carga_barra);
    carga_tarjeta.append(&carga_paso);
    carga.append(&carga_tarjeta);
    let capas = gtk::Overlay::new();
    capas.set_child(Some(&raiz));
    capas.add_overlay(&carga);
    let ventana = ApplicationWindow::builder().application(app).title("QUANTUM").default_width(1440).default_height(880).child(&capas).build();
    // Ventanas angostas: la barra de transporte oculta los datos de rendimiento (DSP, kHz y tiempo
    // de grabación libre) para que el transporte, el tempo y el vúmetro sigan enteros.
    {
        let izq = abajo_izq_resp.clone();
        let vu_c = vu_resp.clone();
        let ajustar = move |v: &ApplicationWindow| {
            let ancho = if v.width() > 0 { v.width() } else { v.default_width() };
            izq.set_visible(ancho >= 1800);
            vu_c.set_visible(ancho >= 1600);
        };
        ajustar(&ventana);
        ventana.connect_default_width_notify(ajustar.clone());
        ventana.connect_maximized_notify(ajustar.clone());
        ventana.connect_fullscreened_notify(ajustar.clone());
        // Al maximizar, el aviso llega antes de que cambie el ancho: se vuelve a mirar un rato
        // después (y cada medio segundo, por si el escritorio cambia el tamaño de otra forma).
        let v = ventana.downgrade();
        let ultimo = Cell::new(0);
        glib::timeout_add_local(std::time::Duration::from_millis(500), move || {
            let Some(v) = v.upgrade() else { return glib::ControlFlow::Break };
            if v.width() != ultimo.replace(v.width()) {
                ajustar(&v);
            }
            glib::ControlFlow::Continue
        });
    }
    teclado::conectar(&teclado, app, &ventana);
    ventana.add_css_class("quantum");

    // ── Acciones ──
    let accion = |nombre: &str, f: Box<dyn Fn()>| {
        let a = gio::SimpleAction::new(nombre, None);
        a.connect_activate(move |_, _| f());
        app.add_action(&a);
        a
    };
    let interruptor_accion = |nombre: &str, inicial: bool, f: Box<dyn Fn(bool)>| {
        let a = gio::SimpleAction::new_stateful(nombre, None, &inicial.to_variant());
        a.connect_activate(move |a, _| {
            let v = !a.state().and_then(|s| s.get::<bool>()).unwrap_or(false);
            a.set_state(&v.to_variant());
            f(v);
        });
        app.add_action(&a);
    };
    let eleccion = |nombre: &str, inicial: &str, f: Box<dyn Fn(&str)>| {
        let a = gio::SimpleAction::new_stateful(nombre, Some(glib::VariantTy::STRING), &inicial.to_variant());
        a.connect_activate(move |a, v| {
            if let Some(v) = v.and_then(|v| v.get::<String>()) {
                a.set_state(&v.to_variant());
                f(&v);
            }
        });
        app.add_action(&a);
    };
    let avisar = {
        let l = estado_txt.clone();
        move |t: &str| l.set_text(t)
    };

    // Lo que espera a la canción cargada (etapa 0, parte 2): visible pero desactivado.
    {
        let (e, v) = (estado.clone(), ventana.clone());
        accion("abrir", Box::new(move || {
            let e = e.clone();
            let dialogo = gtk::FileDialog::builder().title("Abrir una canción de QUANTUM").modal(true).build();
            dialogo.set_initial_folder(Some(&gio::File::for_path(nucleo::proyecto::Ajustes::cargar().carpeta_proyectos())));
            dialogo.select_folder(Some(&ventana_a_la_vista(v.upcast_ref())), gio::Cancellable::NONE, move |r| {
                if let Some(dir) = r.ok().and_then(|f| f.path()) {
                    e.abrir(dir);
                }
            });
        }));
    }
    {
        let (e, avisar) = (estado.clone(), avisar.clone());
        accion("guardar", Box::new(move || avisar(&match e.guardar() { Ok(t) | Err(t) => t })));
    }
    {
        let (e, v) = (estado.clone(), ventana.clone());
        accion("exportar", Box::new(move || exportar::abrir(&e, &v)));
    }
    {
        let e = estado.clone();
        accion("sync", Box::new(move || sync_ui::abrir(&e)));
    }
    {
        let e = estado.clone();
        accion("separar", Box::new(move || match e.region.get() {
            Some((k, j)) => separar_ui::abrir(&e, k, j),
            None => *e.aviso.borrow_mut() = Some("Elige una región de audio para separarla".into()),
        }));
    }
    {
        // Ir al final de la canción (después de la última región).
        let e = estado.clone();
        accion("final", Box::new(move || {
            if let Some(m) = &e.motor {
                let fin = e.pistas.borrow().iter().flat_map(|p| &p.clips).map(|c| c.end()).max().unwrap_or(0);
                m.motor.pos.store(fin, Relaxed);
            }
        }));
    }
    {
        // Cerrar con cambios sin guardar: preguntar (guardar / no guardar / cancelar).
        let e = estado.clone();
        *estado.ventana.borrow_mut() = Some(ventana.clone().upcast());
        // Mientras se escribe en un campo de texto, los atajos de una sola tecla quedan apagados
        // (si no, se comen las letras: no se podía escribir el título de una canción nueva).
        {
            let guardados: Rc<RefCell<teclado::Atajos>> = Rc::new(RefCell::new(vec![]));
            let app = app.clone();
            ventana.connect_focus_widget_notify(move |v| {
                let escribiendo = gtk::prelude::GtkWindowExt::focus(v).is_some_and(|f| f.is::<gtk::Text>() || f.is::<gtk::TextView>());
                let mut g = guardados.borrow_mut();
                if escribiendo && g.is_empty() {
                    *g = teclado::atajos_simples(&app);
                    teclado::apagar_atajos(&app, &g);
                } else if !escribiendo && !g.is_empty() {
                    teclado::devolver_atajos(&app, &g);
                    g.clear();
                }
            });
        }
        // Cerrar la ventana principal cierra el programa entero: la ventana de inicio (oculta) y
        // el visor de video siguen siendo de la aplicación y, si no, la dejaban viva en segundo plano.
        let app = app.clone();
        ventana.connect_close_request(move |v| {
            if e.grabando() {
                e.terminar_grabacion();
            }
            if !e.cambios.get() || e.dir.borrow().is_none() {
                app.quit();
                return glib::Propagation::Proceed;
            }
            let (e2, v2) = (e.clone(), v.clone());
            e.preguntar_guardar("¿Deseas cerrar esta sesión?", move || {
                e2.cambios.set(false);
                v2.close();
            });
            glib::Propagation::Stop
        });
    }
    for (nombre, adelante) in [("deshacer", false), ("rehacer", true)] {
        let (e, avisar, l, mat) = (estado.clone(), avisar.clone(), lista.clone(), afinacion.clone());
        accion(nombre, Box::new(move || {
            // Con Matizar enfocado, Ctrl+Z deshace lo editado ahí (las notas), no la canción.
            if mat.deshacer(adelante) {
                return;
            }
            let hecho = if adelante { e.volver(&e.adelante, &e.atras) } else { e.volver(&e.atras, &e.adelante) };
            if hecho {
                mostrar_pistas(&l, &e);
            }
            avisar(if !hecho { "No hay nada para deshacer" } else if adelante { "Rehecho" } else { "Deshecho" });
        }));
    }
    {
        let (a, avisar, roll) = (arr.clone(), avisar.clone(), roll.clone());
        accion("borrar", Box::new(move || {
            if roll.activo() {
                avisar(roll.borrar());
            } else if a.borrar_rango() {
                avisar("Rango borrado (Ctrl+Z para volver)");
            } else if a.borrar_region() {
                avisar("Región borrada");
            }
        }));
    }
    for (nombre, cortar) in [("copiar", false), ("cortar", true)] {
        let (a, avisar, roll) = (arr.clone(), avisar.clone(), roll.clone());
        accion(nombre, Box::new(move || {
            if roll.activo() {
                avisar(roll.copiar(cortar));
            } else if a.copiar_region(cortar) {
                avisar(if cortar { "Región cortada: Ctrl+V la pega en el cursor" } else { "Región copiada: Ctrl+V la pega en el cursor" });
            } else {
                avisar("Elige una región primero");
            }
        }));
    }
    {
        let (a, avisar, roll) = (arr.clone(), avisar.clone(), roll.clone());
        accion("pegar", Box::new(move || {
            if roll.activo() {
                return avisar(roll.pegar());
            }
            avisar(match a.pegar_region() {
                Ok(()) => "Región pegada",
                Err(t) => t,
            })
        }));
    }
    // Agregar varias pistas: «tipo:cantidad» (desde el clic derecho en el arreglo).
    {
        let (e, avisar) = (estado.clone(), avisar.clone());
        let a = gio::SimpleAction::new("agregar-pistas", Some(glib::VariantTy::STRING));
        a.connect_activate(move |_, v| {
            let Some(v) = v.and_then(|v| v.get::<String>()) else { return };
            let (tipo, n) = v.split_once(':').unwrap_or((v.as_str(), "1"));
            avisar(&e.agregar_pistas(tipo, n.parse().unwrap_or(1)));
        });
        app.add_action(&a);
    }
    // Todas las pistas con el alto de la elegida.
    {
        let (e, a, avisar) = (estado.clone(), arr.clone(), avisar.clone());
        accion("igualar-alto", Box::new(move || {
            let alto = e.elegida.get().and_then(|k| e.pistas.borrow().get(k).map(|p| p.alto)).unwrap_or(nucleo::pista::ALTO_PISTA);
            for p in e.pistas.borrow_mut().iter_mut() {
                p.alto = alto;
            }
            e.cambios.set(true);
            a.redibujar();
            avisar(&format!("Todas las pistas con {alto:.0} px de alto (Alt+rueda lo cambia)"));
        }));
    }
    // Marcador en el cursor (M); doble clic sobre él para ponerle nombre.
    {
        let (e, a, avisar) = (estado.clone(), arr.clone(), avisar.clone());
        accion("marcador", Box::new(move || {
            let Some(m) = &e.motor else { return };
            let t = m.motor.pos.load(Relaxed) as f64 / m.motor.sample_rate as f64;
            if e.marcadores.borrow().iter().any(|(x, _)| (x - t).abs() < 0.05) {
                return avisar("Ya hay un marcador ahí");
            }
            e.paso(false);
            let n = e.marcadores.borrow().len() + 1;
            let mut v = e.marcadores.borrow_mut();
            v.push((t, format!("Marca {n}")));
            v.sort_by(|x, y| x.0.total_cmp(&y.0));
            drop(v);
            e.cambios.set(true);
            a.redibujar();
            avisar("Marcador agregado: doble clic sobre él para ponerle nombre");
        }));
    }
    // Video: importar (copia a la canción, pista de video y su audio) y visor.
    {
        let (e, v, avisar) = (estado.clone(), ventana.clone(), avisar.clone());
        accion("importar-video", Box::new(move || {
            let filtro = gtk::FileFilter::new();
            filtro.set_name(Some("Videos"));
            for x in nucleo::video::EXTENSIONES {
                filtro.add_suffix(x);
                filtro.add_suffix(&x.to_uppercase());
            }
            let filtros = gio::ListStore::new::<gtk::FileFilter>();
            filtros.append(&filtro);
            let d = gtk::FileDialog::builder().title("Importar un video").modal(true).filters(&filtros).build();
            let (e, avisar) = (e.clone(), avisar.clone());
            d.open(Some(&v), gio::Cancellable::NONE, move |r| {
                if let Some(p) = r.ok().and_then(|f| f.path()) {
                    avisar(&e.importar_video(p));
                }
            });
        }));
    }
    {
        let e = estado.clone();
        accion("visor-video", Box::new(move || e.abrir_visor()));
    }
    // VCA: con las pistas elegidas; quitar el de la pista elegida.
    {
        let (e, a, mixes, avisar) = (estado.clone(), arr.clone(), [mix.clone(), mix_abajo.clone()], avisar.clone());
        accion("crear-vca", Box::new(move || {
            let elegidas = e.marcadas();
            if elegidas.is_empty() {
                return avisar("Elige pistas con Ctrl+clic o Mayús+clic en sus cabeceras");
            }
            e.paso(false);
            let v = nucleo::pista::crear_vca(&mut e.pistas.borrow_mut(), &mut e.vcas.borrow_mut(), &elegidas);
            e.aplicar_vcas();
            e.cambios.set(true);
            a.redibujar();
            for m in &mixes {
                m.actualizar_rango();
            }
            let nombre = v.and_then(|v| e.vcas.borrow().get(v).map(|v| v.nombre.clone())).unwrap_or_default();
            avisar(&format!("«{nombre}» controla {} pistas: su fader está en el mixer, junto al Master", elegidas.len()));
        }));
    }
    {
        let (e, a, mixes, avisar) = (estado.clone(), arr.clone(), [mix.clone(), mix_abajo.clone()], avisar.clone());
        accion("quitar-vca", Box::new(move || {
            let Some(v) = e.elegida.get().and_then(|k| e.pistas.borrow().get(k).and_then(|p| p.vca)) else {
                return avisar("La pista elegida no tiene VCA");
            };
            e.paso(false);
            nucleo::pista::quitar_vca(&mut e.pistas.borrow_mut(), &mut e.vcas.borrow_mut(), v);
            e.aplicar_vcas();
            e.cambios.set(true);
            a.redibujar();
            for m in &mixes {
                m.actualizar_rango();
            }
            avisar("VCA quitado");
        }));
    }
    // Fijar arriba: las pistas elegidas quedan a la vista; si todas ya lo estaban, se sueltan.
    {
        let (e, a, avisar) = (estado.clone(), arr.clone(), avisar.clone());
        accion("fijar", Box::new(move || {
            let elegidas = e.marcadas();
            if elegidas.is_empty() {
                return avisar("Elige una pista");
            }
            let mut pistas = e.pistas.borrow_mut();
            let fijar = !elegidas.iter().all(|&k| pistas[k].fijada);
            for &k in &elegidas {
                pistas[k].fijada = fijar;
            }
            drop(pistas);
            e.cambios.set(true);
            a.redibujar();
            avisar(if fijar { "Fijadas arriba: quedan a la vista aunque desplaces las demás" } else { "Pistas sueltas" });
        }));
    }
    // Carpetas: con las pistas elegidas (de la primera a la última), plegar y quitar.
    {
        let (e, a, avisar) = (estado.clone(), arr.clone(), avisar.clone());
        accion("crear-carpeta", Box::new(move || {
            let elegidas = e.marcadas();
            let (Some(&desde), Some(&hasta)) = (elegidas.iter().min(), elegidas.iter().max()) else {
                return avisar("Elige pistas con Ctrl+clic o Mayús+clic en sus cabeceras");
            };
            e.paso(false);
            let c = nucleo::pista::crear_carpeta(&mut e.pistas.borrow_mut(), &mut e.carpetas.borrow_mut(), desde, hasta);
            e.cambios.set(true);
            a.redibujar();
            let nombre = c.and_then(|c| e.carpetas.borrow().get(c).map(|c| c.nombre.clone())).unwrap_or_default();
            avisar(&format!("«{nombre}» con {} pistas: clic en la flecha para plegarla", hasta - desde + 1));
        }));
    }
    {
        // Carpeta con bus: las elegidas en una carpeta nueva, que además es un bus (fader, efectos y
        // envíos en el mixer) al que salen todas sus pistas.
        let (e, a, avisar) = (estado.clone(), arr.clone(), avisar.clone());
        accion("crear-carpeta-bus", Box::new(move || {
            let elegidas = e.marcadas();
            let (Some(&desde), Some(&hasta)) = (elegidas.iter().min(), elegidas.iter().max()) else {
                return avisar("Elige pistas con Ctrl+clic o Mayús+clic en sus cabeceras");
            };
            e.paso(false);
            // Si la primera ya está en una carpeta, se le agrega el bus a esa.
            let c = e.pistas.borrow()[desde].carpeta.filter(|_| desde == hasta).or_else(|| nucleo::pista::crear_carpeta(&mut e.pistas.borrow_mut(), &mut e.carpetas.borrow_mut(), desde, hasta));
            let Some(c) = c else { return };
            nucleo::pista::crear_bus_de_carpeta(&mut e.pistas.borrow_mut(), &e.carpetas.borrow(), c);
            e.cambios.set(true);
            e.reconstruir();
            let f = e.al_cambiar.borrow().clone();
            if let Some(f) = f {
                f();
            }
            a.redibujar();
            let nombre = e.carpetas.borrow().get(c).map(|c| c.nombre.clone()).unwrap_or_default();
            avisar(&format!("«{nombre}» con bus: sus pistas salen a él (fader y efectos en el mixer)"));
        }));
    }
    for (nombre, quitar) in [("plegar-carpeta", false), ("quitar-carpeta", true)] {
        let (e, a, avisar) = (estado.clone(), arr.clone(), avisar.clone());
        accion(nombre, Box::new(move || {
            let Some(c) = e.elegida.get().and_then(|k| e.pistas.borrow().get(k).and_then(|p| p.carpeta)) else {
                return avisar("La pista elegida no está en una carpeta");
            };
            e.paso(false);
            if quitar {
                nucleo::pista::quitar_carpeta(&mut e.pistas.borrow_mut(), &mut e.carpetas.borrow_mut(), c);
            } else if let Some(x) = e.carpetas.borrow_mut().get_mut(c) {
                x.plegada = !x.plegada;
            }
            e.cambios.set(true);
            a.redibujar();
        }));
    }
    // Grupos: agrupar las pistas elegidas (Ctrl/Mayús+clic en las cabeceras), desagrupar y renombrar.
    {
        let (e, a, avisar) = (estado.clone(), arr.clone(), avisar.clone());
        accion("agrupar", Box::new(move || {
            let elegidas = e.marcadas();
            if elegidas.len() < 2 {
                return avisar("Elige dos o más pistas con Ctrl+clic (o Mayús+clic) en sus cabeceras");
            }
            e.paso(false);
            let g = nucleo::pista::agrupar(&mut e.pistas.borrow_mut(), &mut e.grupos.borrow_mut(), &elegidas);
            e.cambios.set(true);
            a.redibujar();
            let nombre = g.and_then(|g| e.grupos.borrow().get(g).map(|g| g.nombre.clone())).unwrap_or_default();
            avisar(&format!("{} pistas en «{nombre}»: mute, solo, volumen y edición van juntos", elegidas.len()));
        }));
    }
    {
        let (e, a, avisar) = (estado.clone(), arr.clone(), avisar.clone());
        accion("desagrupar", Box::new(move || {
            // Deshace el grupo entero de la pista elegida (y los de las marcadas).
            let mut base = e.marcadas();
            base.extend(e.elegida.get());
            let grupos: std::collections::BTreeSet<usize> = base.iter().filter_map(|&k| e.pistas.borrow().get(k).and_then(|p| p.grupo)).collect();
            if grupos.is_empty() {
                return avisar("La pista elegida no está en un grupo");
            }
            let todas: Vec<usize> = e.pistas.borrow().iter().enumerate().filter(|(_, p)| p.grupo.is_some_and(|g| grupos.contains(&g))).map(|(i, _)| i).collect();
            e.paso(false);
            nucleo::pista::desagrupar(&mut e.pistas.borrow_mut(), &mut e.grupos.borrow_mut(), &todas);
            e.cambios.set(true);
            a.redibujar();
            avisar("Pistas fuera del grupo");
        }));
    }
    {
        let (e, a, v, avisar) = (estado.clone(), arr.clone(), ventana.clone(), avisar.clone());
        accion("renombrar-grupo", Box::new(move || {
            let Some(g) = e.elegida.get().and_then(|k| e.pistas.borrow().get(k).and_then(|p| p.grupo)) else {
                return avisar("La pista elegida no está en un grupo");
            };
            let actual = e.grupos.borrow().get(g).map(|g| g.nombre.clone()).unwrap_or_default();
            let (e2, a2) = (e.clone(), a.clone());
            pedir_nombre(&v, "Cambiar el nombre del grupo", &actual, move |t| {
                e2.paso(false);
                if let Some(gr) = e2.grupos.borrow_mut().get_mut(g) {
                    gr.nombre = t;
                }
                e2.cambios.set(true);
                a2.redibujar();
            });
        }));
    }
    // Pistas: nueva de audio o instrumento, renombrar, duplicar y eliminar la elegida.
    // Nueva pista de audio o de instrumento, con el mismo alto que las demás.
    for (nombre, tipo) in [("nueva-audio", "audio"), ("nueva-instrumento", "instrumento")] {
        let (e, avisar) = (estado.clone(), avisar.clone());
        accion(nombre, Box::new(move || avisar(&e.agregar_pistas(tipo, 1))));
    }
    {
        let (e, l, avisar) = (estado.clone(), lista.clone(), avisar.clone());
        accion("nueva-bus", Box::new(move || {
            e.paso(false);
            let i = inspector::nueva_bus(&e);
            e.elegida.set(Some(i));
            e.cambios.set(true);
            e.reconstruir();
            mostrar_pistas(&l, &e);
            avisar("Bus agregado: envíale pistas desde el inspector (I) o desde la tira del mixer");
        }));
    }
    {
        let e = estado.clone();
        accion("commit-pista", Box::new(move || commit_ui::procesar(&e, commit_ui::Modo::Commit)));
    }
    {
        let e = estado.clone();
        accion("bounce-pista", Box::new(move || commit_ui::procesar(&e, commit_ui::Modo::Bounce)));
    }
    {
        let (e, v) = (estado.clone(), ventana.clone());
        accion("guardar-preset-pista", Box::new(move || presets_pista_ui::guardar(&e, &v)));
    }
    {
        let (e, l, v) = (estado.clone(), lista.clone(), ventana.clone());
        accion("presets-pista", Box::new(move || {
            let (e2, l2) = (e.clone(), l.clone());
            let listo: Rc<dyn Fn()> = Rc::new(move || {
                mostrar_pistas(&l2, &e2);
                let f = e2.al_cambiar.borrow().clone();
                if let Some(f) = f {
                    f();
                }
            });
            presets_pista_ui::ventana(&e, &v, listo);
        }));
    }
    {
        let (e, l, v) = (estado.clone(), lista.clone(), ventana.clone());
        accion("renombrar", Box::new(move || {
            let Some(k) = e.elegida.get().filter(|&k| k < e.pistas.borrow().len()) else { return };
            let actual = e.pistas.borrow()[k].nombre.clone();
            let (e2, l2) = (e.clone(), l.clone());
            pedir_nombre(&v, "Cambiar el nombre de la pista", &actual, move |t| {
                e2.paso(false);
                if let Some(p) = e2.pistas.borrow_mut().get_mut(k) {
                    p.nombre = t;
                }
                e2.cambios.set(true);
                mostrar_pistas(&l2, &e2);
            });
        }));
    }
    // Alto de las pistas: un alto con nombre más o menos (Alt+− / Alt++).
    for (nombre, paso) in [("alto-mas", 1), ("alto-menos", -1)] {
        let arr = arr.clone();
        accion(nombre, Box::new(move || arr.alto_paso(paso)));
    }
    {
        let arr = arr.clone();
        accion("alto-ajustar", Box::new(move || arr.poner_alto(None)));
    }
    {
        let (e, l, avisar, roll) = (estado.clone(), lista.clone(), avisar.clone(), roll.clone());
        accion("duplicar", Box::new(move || {
            if roll.activo() {
                return avisar(roll.duplicar());
            }
            let Some(k) = e.elegida.get().filter(|&k| k < e.pistas.borrow().len()) else { return };
            let copia = {
                let pistas = e.pistas.borrow();
                let o = &pistas[k];
                // Las regiones se comparten (el audio no se copia); los efectos no, porque cada
                // pista necesita los suyos.
                let mut c = nucleo::pista::Pista::nueva(format!("{} (copia)", o.nombre), o.color, o.tipo, o.clips.clone());
                c.params.gain.set(o.params.gain.get());
                c.params.pan.set(o.params.pan.get());
                c.original = o.original.clone().map(|mut ts| {
                    ts.fx.clear();
                    ts
                });
                c
            };
            e.paso(false);
            e.pistas.borrow_mut().insert(k + 1, copia);
            e.elegida.set(Some(k + 1));
            e.cambios.set(true);
            e.reconstruir();
            mostrar_pistas(&l, &e);
            avisar("Pista duplicada (sin sus efectos)");
        }));
    }
    {
        let (e, l, avisar) = (estado.clone(), lista.clone(), avisar.clone());
        accion("eliminar", Box::new(move || {
            let Some(k) = e.elegida.get().filter(|&k| k < e.pistas.borrow().len()) else { return };
            e.paso(false);
            let p = e.pistas.borrow_mut().remove(k);
            nucleo::cancion::quitar_referencias(&mut e.pistas.borrow_mut(), k);
            e.controles.borrow_mut().remapear(|i| if i == k { None } else if i > k { Some(i - 1) } else { Some(i) });
            nucleo::pista::limpiar_grupos(&mut e.pistas.borrow_mut(), &mut e.grupos.borrow_mut());
            nucleo::pista::limpiar_carpetas(&mut e.pistas.borrow_mut(), &mut e.carpetas.borrow_mut());
            nucleo::pista::limpiar_vcas(&mut e.pistas.borrow_mut(), &mut e.vcas.borrow_mut());
            let n = e.pistas.borrow().len();
            e.elegida.set(if n == 0 { None } else { Some(k.min(n - 1)) });
            e.cambios.set(true);
            e.reconstruir();
            mostrar_pistas(&l, &e);
            avisar(&format!("Pista «{}» eliminada (no se guarda hasta Ctrl+S)", p.nombre));
        }));
    }
    {
        let (e, v, avisar) = (estado.clone(), ventana.clone(), avisar.clone());
        accion("nueva", Box::new(move || {
            let (e2, avisar) = (e.clone(), avisar.clone());
            pedir_nombre(&v, "Nueva canción", "Canción nueva", move |nombre| match nueva_cancion(&nombre) {
                Ok(dir) => e2.abrir(dir),
                Err(err) => avisar(&err),
            });
        }));
    }
    {
        let (e, v, avisar) = (estado.clone(), ventana.clone(), avisar.clone());
        accion("guardar-como", Box::new(move || {
            let Some(actual) = e.dir.borrow().clone() else {
                avisar("No hay una canción abierta");
                return;
            };
            let nombre_actual = actual.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let (e2, avisar) = (e.clone(), avisar.clone());
            pedir_nombre(&v, "Guardar como", &format!("{nombre_actual} (copia)"), move |nombre| {
                let destino = carpeta_libre(&nombre);
                // Se copia la carpeta entera (audio incluido) y se guarda ahí lo de ahora.
                if let Err(err) = copiar_carpeta(&actual, &destino) {
                    avisar(&format!("No se pudo copiar la canción: {err}"));
                    return;
                }
                *e2.dir.borrow_mut() = Some(destino);
                avisar(&match e2.guardar() { Ok(t) | Err(t) => t });
            });
        }));
    }
    {
        let (e, v, avisar) = (estado.clone(), ventana.clone(), avisar.clone());
        accion("importar", Box::new(move || {
            let filtro = gtk::FileFilter::new();
            filtro.set_name(Some("Audio"));
            for x in nucleo::importar::extensiones_dialogo() {
                filtro.add_suffix(&x);
            }
            let filtros = gio::ListStore::new::<gtk::FileFilter>();
            filtros.append(&filtro);
            let dialogo = gtk::FileDialog::builder().title("Importar audio (cada archivo, una pista nueva)").modal(true).filters(&filtros).build();
            let (e2, avisar) = (e.clone(), avisar.clone());
            dialogo.open_multiple(Some(&v), gio::Cancellable::NONE, move |r| {
                let Ok(lista) = r else { return };
                let archivos: Vec<PathBuf> = (0..lista.n_items()).filter_map(|i| lista.item(i).and_downcast::<gio::File>()?.path()).collect();
                if archivos.is_empty() {
                    return;
                }
                avisar(&match e2.importar(archivos, None, 0.0) {
                    Ok(n) => format!("Importando {n} archivo(s)…"),
                    Err(t) => t,
                });
            });
        }));
    }
    // Editor de patrones (panel de abajo): la región MIDI elegida como rejilla de pasos.
    {
        let (app2, ap) = (app.clone(), abajo_pila.clone());
        accion("abrir-patron", Box::new(move || {
            ap.set_visible_child_name("patron");
            if let Some(a) = app2.lookup_action("panel").and_downcast::<gio::SimpleAction>()
                && a.state().and_then(|s| s.get::<bool>()) == Some(false)
            {
                a.activate(None);
            }
        }));
    }
    // Afinación de voz (panel de abajo): la región de audio elegida.
    {
        let (app2, ap) = (app.clone(), abajo_pila.clone());
        accion("abrir-afinacion", Box::new(move || {
            ap.set_visible_child_name("afinacion");
            if let Some(a) = app2.lookup_action("panel").and_downcast::<gio::SimpleAction>()
                && a.state().and_then(|s| s.get::<bool>()) == Some(false)
            {
                a.activate(None);
            }
        }));
    }
    // Editor de audio (panel de abajo): la región de audio elegida.
    {
        let (app2, ap) = (app.clone(), abajo_pila.clone());
        accion("abrir-editor-audio", Box::new(move || {
            ap.set_visible_child_name("audio");
            if let Some(a) = app2.lookup_action("panel").and_downcast::<gio::SimpleAction>()
                && a.state().and_then(|s| s.get::<bool>()) == Some(false)
            {
                a.activate(None);
            }
        }));
    }
    // Vista de efectos (panel de abajo): la cadena de la pista elegida, o la del Master.
    for (nombre, master) in [("abrir-efectos", false), ("abrir-efectos-master", true)] {
        let (app2, ap, rk, col) = (app.clone(), abajo_pila.clone(), rack.clone(), columna.clone());
        accion(nombre, Box::new(move || {
            rk.mostrar(master.then_some(efectos_ui::Cadena::Master));
            ap.set_visible_child_name("efectos");
            if let Some(a) = app2.lookup_action("panel").and_downcast::<gio::SimpleAction>()
                && a.state().and_then(|s| s.get::<bool>()) == Some(false)
            {
                a.activate(None);
            }
            // Los dispositivos necesitan alto: el panel de abajo con al menos 400 px.
            let col = col.clone();
            glib::idle_add_local_once(move || {
                let alto = col.height();
                if alto - 400 >= 250 && alto - col.position() < 400 {
                    col.set_position(alto - 400);
                }
            });
        }));
    }
    // Teclado virtual (Alt+K): abre el panel en su pestaña con el teclado de la computadora encendido.
    {
        let (app2, ap, t) = (app.clone(), abajo_pila.clone(), teclado.clone());
        accion("teclado-virtual", Box::new(move || {
            ap.set_visible_child_name("teclado");
            if let Some(a) = app2.lookup_action("panel").and_downcast::<gio::SimpleAction>()
                && a.state().and_then(|s| s.get::<bool>()) == Some(false)
            {
                a.activate(None);
            }
            t.computadora.set_active(!t.computadora.is_active());
        }));
    }
    // Cuantizar (Q; Mayús+Q también los finales): las notas en el piano roll, o la región elegida.
    for (nombre, finales) in [("cuantizar", false), ("cuantizar-todo", true)] {
        let (roll, a, avisar) = (roll.clone(), arr.clone(), avisar.clone());
        accion(nombre, Box::new(move || {
            if roll.activo() {
                avisar(roll.cuantizar(finales));
            } else if a.cuantizar_region() {
                avisar("Región ajustada a la rejilla");
            } else {
                avisar("Elige una región o notas para cuantizar");
            }
        }));
    }
    {
        // Abrir el editor (panel inferior) desde un doble clic en una región MIDI.
        let (app2, ap) = (app.clone(), abajo_pila.clone());
        accion("abrir-editor", Box::new(move || {
            ap.set_visible_child_name("editor");
            if let Some(a) = app2.lookup_action("panel").and_downcast::<gio::SimpleAction>()
                && a.state().and_then(|s| s.get::<bool>()) == Some(false)
            {
                a.activate(None);
            }
        }));
    }
    {
        let (e, v) = (estado.clone(), ventana.clone());
        accion("preferencias", Box::new(move || preferencias::abrir(&e, &v)));
    }
    {
        // Grabar (Ctrl+R): en las pistas armadas, desde el cursor (con la cuenta previa si está
        // encendida); otra vez, Espacio o ■ terminan y colocan la toma.
        let (e, avisar, a) = (estado.clone(), avisar.clone(), arr.clone());
        interruptor_accion("grabar", false, Box::new(move |_| {
            if e.grabando() {
                avisar(&e.terminar_grabacion());
                return;
            }
            let Some(m) = &e.motor else { return };
            let cuenta = if e.cuenta.get() { e.cuenta_compases.get() } else { 0 };
            // Punch: la zona es el rango marcado; si no hay, el loop.
            let sr = m.motor.sample_rate as f64;
            let zona = a.rango_tiempo().map(|(x, y)| ((x * sr) as u64, (y * sr) as u64)).or_else(|| {
                let (i, f) = (m.motor.loop_start.load(Relaxed), m.motor.loop_end.load(Relaxed));
                (i < f).then_some((i, f))
            });
            match zona.filter(|_| e.punch.get()) {
                Some((i, f)) => {
                    m.motor.punch_in.store(i, Relaxed);
                    m.motor.punch_out.store(f, Relaxed);
                    m.motor.punch.store(true, Relaxed);
                }
                None if e.punch.get() => {
                    avisar("Punch: marca un rango (arrastrando en un lugar vacío) o un loop para grabar solo ahí");
                    return;
                }
                None => m.motor.punch.store(false, Relaxed),
            }
            let dir = e.dir.borrow().clone();
            let r = e.grabacion.borrow_mut().empezar(&m.motor, &e.pistas.borrow(), cuenta, dir.as_deref(), (2.0 * sr) as u64);
            match r {
                Ok(t) => avisar(&t),
                Err(t) => avisar(&t),
            }
        }));
    }
    {
        let (e, avisar) = (estado.clone(), avisar.clone());
        interruptor_accion("punch", false, Box::new(move |v| {
            e.punch.set(v);
            if !v && let Some(m) = &e.motor {
                m.motor.punch.store(false, Relaxed);
            }
            avisar(if v { "Punch encendido: Ctrl+R graba solo dentro del rango marcado (o del loop)" } else { "Punch apagado" });
        }));
    }
    {
        // Salir pasa por cerrar la ventana: así pregunta si hay cambios sin guardar.
        let v = ventana.clone();
        accion("salir", Box::new(move || v.close()));
    }
    {
        let (e, avisar) = (estado.clone(), avisar.clone());
        accion("reproducir", Box::new(move || {
            if e.grabando() {
                avisar(&e.terminar_grabacion());
                return;
            }
            if let Some(m) = &e.motor {
                let v = !m.motor.playing.load(Relaxed);
                if v && e.cuenta.get() {
                    // Cuenta previa: suena el clic y después arranca.
                    m.motor.empezar_cuenta(e.cuenta_compases.get(), false);
                    avisar("Cuenta previa…");
                } else {
                    m.motor.playing.store(v, Relaxed);
                    avisar(if v { "Reproduciendo" } else { "En pausa" });
                }
            }
        }));
    }
    {
        let (e, avisar) = (estado.clone(), avisar.clone());
        accion("detener", Box::new(move || {
            if e.grabando() {
                avisar(&e.terminar_grabacion());
                return;
            }
            if let Some(m) = &e.motor {
                // Detener también corta lo que suena por el canal de escucha (afinación, biblioteca).
                let escuchaba = m.motor.preview.swap(None).is_some_and(|p| (m.motor.preview_pos.load(Relaxed) as usize) < p.len());
                if !m.motor.playing.swap(false, Relaxed) && !escuchaba {
                    m.motor.pos.store(0, Relaxed);
                }
            }
        }));
    }
    {
        let (pila, lista, e) = (pila.clone(), lista.clone(), estado.clone());
        accion("pagina-inicio", Box::new(move || {
            mostrar_recientes(&lista, &e);
            pila.set_visible_child_name(if pila.visible_child_name().as_deref() == Some("inicio") && e.dir.borrow().is_some() { "arreglo" } else { "inicio" });
        }));
    }
    for (nombre, signo) in [("atras", -1.0f64), ("adelante", 1.0)] {
        let e = estado.clone();
        accion(nombre, Box::new(move || {
            if let Some(m) = &e.motor {
                let (n, d) = e.metrica.get();
                let compas = 60.0 / e.bpm.get() as f64 * 4.0 / d as f64 * n as f64 * m.motor.sample_rate as f64;
                let pos = m.motor.pos.load(Relaxed) as f64;
                // Al compás anterior o siguiente (si está justo en uno, salta uno entero).
                let k = (pos / compas + if signo < 0.0 { -1e-6 } else { 1e-6 }).floor() + if signo > 0.0 { 1.0 } else { 0.0 };
                let k = if signo < 0.0 && (pos / compas - k).abs() < 1e-3 { k - 1.0 } else { k };
                m.motor.pos.store((k.max(0.0) * compas) as u64, Relaxed);
            }
        }));
    }
    {
        let e = estado.clone();
        interruptor_accion("cuenta", false, Box::new(move |v| e.cuenta.set(v)));
    }
    {
        let e = estado.clone();
        accion("inicio", Box::new(move || {
            if let Some(m) = &e.motor {
                m.motor.pos.store(0, Relaxed);
            }
        }));
    }
    // Columnas de las cabeceras de las pistas (Ver → Columnas de las pistas).
    for (bit, _) in arreglo::COLUMNAS_TODAS {
        let a = arr.clone();
        interruptor_accion(&format!("columna-{bit}"), arreglo::columnas() & bit != 0, Box::new(move |v| {
            let m = if v { arreglo::columnas() | bit } else { arreglo::columnas() & !bit };
            a.poner_columnas(m);
        }));
    }
    {
        let e = estado.clone();
        interruptor_accion("loop", false, Box::new(move |v| {
            if let Some(m) = &e.motor {
                m.motor.looping.store(v, Relaxed);
            }
            e.looping.set(v);
            e.cambios.set(true);
        }));
    }
    {
        // Quitar el loop: lo apaga y borra su rango (doble clic dentro del loop en la regla).
        let (e, avisar, app_q, arr_q) = (estado.clone(), avisar.clone(), app.clone(), arr.clone());
        accion("quitar-loop", Box::new(move || {
            if let Some(m) = &e.motor {
                m.motor.looping.store(false, Relaxed);
                m.motor.loop_start.store(0, Relaxed);
                m.motor.loop_end.store(0, Relaxed);
            }
            e.looping.set(false);
            e.cambios.set(true);
            // El botón Loop de la barra, apagado, y el arreglo sin la marca.
            if let Some(acc) = app_q.lookup_action("loop").and_downcast::<gio::SimpleAction>() {
                acc.set_state(&false.to_variant());
            }
            arr_q.redibujar();
            avisar("Loop quitado (arrastra en la regla para marcar otro)");
        }));
    }
    {
        let e = estado.clone();
        interruptor_accion("seguir", true, Box::new(move |v| e.seguir.set(v)));
    }
    {
        let (e, avisar) = (estado.clone(), avisar.clone());
        interruptor_accion("metronomo", false, Box::new(move |v| {
            if let Some(m) = &e.motor {
                m.motor.metronome.store(v, Relaxed);
            }
            e.metronomo.set(v);
            e.cambios.set(true);
            avisar(if v { "Metrónomo encendido" } else { "Metrónomo apagado" });
        }));
    }
    {
        let e = estado.clone();
        let mb = modo_boton.clone();
        interruptor_accion("iman", true, Box::new(move |v| {
            e.iman.set(v);
            // En libre o rejilla, el imán es el modo: prenderlo pasa a rejilla y apagarlo a libre.
            use nucleo::barajar::ModoEdicion as M;
            if matches!(e.modo_edicion.get(), M::Libre | M::Rejilla) {
                let m = if v { M::Rejilla } else { M::Libre };
                e.modo_edicion.set(m);
                texto_menu(&mb, m.nombre());
            }
        }));
    }
    {
        let (e, avisar) = (estado.clone(), avisar.clone());
        interruptor_accion("inteligente", true, Box::new(move |v| {
            e.inteligente.set(v);
            avisar(if v { "Herramienta inteligente: arriba de la región marca un rango, abajo mueve, en la unión hace un fundido cruzado" } else { "Herramienta inteligente apagada: el puntero mueve y recorta" });
        }));
    }
    {
        let (e, mb, app2, avisar) = (estado.clone(), modo_boton.clone(), app.clone(), avisar.clone());
        eleccion("modo-edicion", "rejilla", Box::new(move |v| {
            use nucleo::barajar::ModoEdicion as M;
            let Some(m) = M::TODOS.into_iter().find(|m| m.nombre().to_lowercase() == v) else { return };
            if e.modo_edicion.get() != m {
                e.cambios.set(true);
            }
            e.modo_edicion.set(m);
            texto_menu(&mb, m.nombre());
            avisar(m.ayuda());
            // Libre y rejilla mueven el imán.
            let iman = match m {
                M::Libre => Some(false),
                M::Rejilla => Some(true),
                _ => None,
            };
            if let Some(iman) = iman
                && let Some(a) = app2.lookup_action("iman").and_downcast::<gio::SimpleAction>()
            {
                a.set_state(&iman.to_variant());
                e.iman.set(iman);
            }
        }));
    }
    {
        let r = rejilla.clone();
        let e = estado.clone();
        eleccion("rejilla", "4", Box::new(move |v| {
            texto_menu(&r, &format!("1/{v}"));
            e.rejilla.set(v.parse().unwrap_or(4));
        }));
    }
    {
        let (avisar, e) = (avisar.clone(), estado.clone());
        eleccion("herramienta", "0", Box::new(move |v| {
            let k = v.parse::<usize>().unwrap_or(0).min(4);
            e.herramienta.set(k as u8);
            avisar(["Puntero: mover regiones, recortar desde los bordes", "Cuchilla: clic divide la región", "Goma: clic borra la región", "Silenciar: clic apaga o prende la región", "Lápiz"][k]);
        }));
    }
    {
        let (pila, e, mix, mas) = (pila.clone(), estado.clone(), mix.clone(), mas.clone());
        eleccion("vista", "0", Box::new(move |v| {
            let nombre = match v {
                "1" => "mixer",
                "2" => "master",
                _ if e.dir.borrow().is_some() => "arreglo",
                _ => "inicio",
            };
            if nombre == "mixer" {
                mix.actualizar_rango();
            }
            if nombre == "master" {
                mas.mostrar();
            }
            pila.set_visible_child_name(nombre);
        }));
    }
    for (nombre, p, inicial) in [("inspector", inspector.clone(), false), ("panel", inferior.clone(), false), ("biblioteca", biblioteca.clone(), true)] {
        let pl = pila.clone();
        // En la página de inicio los paneles de los costados no se muestran (queda centrada).
        interruptor_accion(nombre, inicial, Box::new(move |v| p.set_visible(v && pl.visible_child_name().as_deref() != Some("inicio"))));
    }
    {
        let (app, insp, bib, inf) = (app.clone(), inspector.clone(), biblioteca.clone(), inferior.clone());
        let estado_de = move |n: &str| app.lookup_action(n).and_then(|a| a.state()).and_then(|v| v.get::<bool>()).unwrap_or(false);
        let aplicar = move |pl: &gtk::Stack| {
            let fuera = pl.visible_child_name().as_deref() != Some("inicio");
            insp.set_visible(fuera && estado_de("inspector"));
            bib.set_visible(fuera && estado_de("biblioteca"));
            inf.set_visible(fuera && estado_de("panel"));
        };
        aplicar(&pila);
        pila.connect_visible_child_name_notify(move |pl| aplicar(pl));
    }
    {
        let (a, avisar) = (arr.clone(), avisar.clone());
        accion("tomas-todas", Box::new(move || {
            let abiertas = a.alternar_todas_las_tomas();
            avisar(if abiertas { "Tomas expandidas en todas las pistas" } else { "Tomas contraídas en todas las pistas" });
        }));
    }
    for (nombre, factor) in [("acercar", 1.4f64), ("alejar", 1.0 / 1.4)] {
        let (a, avisar) = (arr.clone(), avisar.clone());
        accion(nombre, Box::new(move || {
            a.zoom_por(factor, None);
            avisar(&format!("Zoom: {:.0} px por segundo", a.zoom.get()));
        }));
    }
    for (nombre, d) in [("tempo-mas", 1.0f32), ("tempo-menos", -1.0)] {
        let e = estado.clone();
        accion(nombre, Box::new(move || {
            e.paso(true);
            e.poner_tempo(e.bpm.get() + d);
        }));
    }
    {
        let e = estado.clone();
        eleccion("metrica", "4/4", Box::new(move |v| {
            if let Some((n, d)) = v.split_once('/').and_then(|(n, d)| Some((n.parse().ok()?, d.parse().ok()?)))
                && (n, d) != e.metrica.get()
            {
                e.paso(false);
                e.poner_metrica(n, d);
            }
        }));
    }
    {
        let v = ventana.clone();
        accion("atajos", Box::new(move || {
            let texto = "Espacio — reproducir / pausa\nInicio — ir al inicio\nL — loop    F — seguir    K — metrónomo\nV C E U P — herramientas    N — imán\nCtrl + / Ctrl − — zoom\nCtrl ↑ / Ctrl ↓ — tempo\nI D B — paneles\nCtrl+T / Ctrl+Mayús+T — pista de audio / instrumento\nF2 — cambiar nombre · Ctrl+D — duplicar · Ctrl+Supr — eliminar\nCtrl+S — guardar · Ctrl+Z / Ctrl+Y — deshacer / rehacer\nCtrl+Q — salir";
            gtk::AlertDialog::builder().modal(true).message("Atajos de teclado").detail(texto).build().show(Some(&v));
        }));
    }
    {
        let v = ventana.clone();
        accion("acerca", Box::new(move || {
            gtk::AlertDialog::builder().modal(true).message(format!("QUANTUM {}", env!("CARGO_PKG_VERSION"))).detail("Estación de trabajo de audio digital. Interfaz en GTK 4 (en construcción).").build().show(Some(&v));
        }));
    }
    for (a, teclas) in [
        ("app.reproducir", &["space"][..]),
        ("app.inicio", &["Home"]),
        ("app.final", &["End"]),
        ("app.loop", &["l"]),
        ("app.seguir", &["f"]),
        ("app.metronomo", &["k"]),
        ("app.herramienta::0", &["v"]),
        ("app.herramienta::1", &["c"]),
        ("app.herramienta::2", &["e"]),
        ("app.herramienta::3", &["u"]),
        ("app.herramienta::4", &["p"]),
        ("app.iman", &["n"]),
        ("app.inteligente", &["y"]),
        ("app.punch", &["<Shift>p"]),
        ("app.modo-edicion::libre", &["<Alt>1"]),
        ("app.modo-edicion::rejilla", &["<Alt>2"]),
        ("app.modo-edicion::shuffle", &["<Alt>3"]),
        ("app.modo-edicion::spot", &["<Alt>4"]),
        ("app.acercar", &["<Control>plus", "<Control>equal"]),
        ("app.alejar", &["<Control>minus"]),
        ("app.alto-mas", &["<Alt>plus", "<Alt>equal"]),
        ("app.alto-menos", &["<Alt>minus"]),
        ("app.alto-ajustar", &["<Alt><Shift>f"]),
        ("app.tempo-mas", &["<Control>Up"]),
        ("app.tempo-menos", &["<Control>Down"]),
        ("app.inspector", &["i"]),
        ("app.panel", &["d"]),
        ("app.biblioteca", &["b"]),
        ("app.grabar", &["<Control>r"]),
        ("app.abrir", &["<Control>o"]),
        ("app.guardar", &["<Control>s"]),
        ("app.deshacer", &["<Control>z"]),
        ("app.salir", &["<Control>q"]),
    ] {
        app.set_accels_for_action(a, teclas);
    }
    app.set_accels_for_action("app.rehacer", &["<Control><Shift>z", "<Control>y"]);
    for (a, t) in [("app.renombrar", "F2"), ("app.grabar", "<Control>r"), ("app.exportar", "<Control>e"), ("app.preferencias", "<Control>comma"), ("app.copiar", "<Control>c"), ("app.cortar", "<Control>x"), ("app.pegar", "<Control>v"), ("app.borrar", "Delete"), ("app.atras", "comma"), ("app.adelante", "period"), ("app.importar", "<Control><Shift>i"), ("app.nueva", "<Control>n"), ("app.guardar-como", "<Control><Shift>s"), ("app.nueva-audio", "<Control>t"), ("app.nueva-instrumento", "<Control><Shift>t"), ("app.duplicar", "<Control>d"), ("app.eliminar", "<Control>Delete"), ("app.agrupar", "<Control>g"), ("app.tomas-todas", "<Shift>t"), ("app.desagrupar", "<Control><Shift>g"), ("app.marcador", "m"), ("app.teclado-virtual", "<Alt>k"), ("app.cuantizar", "q"), ("app.cuantizar-todo", "<Shift>q"), ("app.crear-carpeta", "<Control><Shift>f"), ("app.guardar-preset-pista", "<Alt><Shift>p"), ("app.commit-pista", "<Alt><Shift>c"), ("app.bounce-pista", "<Alt><Shift>b")] {
        app.set_accels_for_action(a, &[t]);
    }

    // Tempo con la rueda; métrica con clic.
    {
        let rueda = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        let e = estado.clone();
        rueda.connect_scroll(move |c, _, dy| {
            let paso = if c.current_event_state().contains(gdk::ModifierType::SHIFT_MASK) { 10.0 } else { 1.0 };
            e.paso(true);
            e.poner_tempo(e.bpm.get() - dy.signum() as f32 * paso);
            glib::Propagation::Stop
        });
        caja_bpm.add_controller(rueda);
    }
    // Tempo con clic (izquierdo, doble o derecho): un recuadro para escribirlo, con ±1, ±10 y «Tap»
    // (marcar el tempo con clics). Arrastrar arriba o abajo también lo cambia.
    {
        let pop = gtk::Popover::new();
        pop.set_parent(&caja_bpm);
        pop.set_has_arrow(true);
        let caja = Caja::new(Orientation::Vertical, 6);
        caja.set_margin_top(6);
        caja.set_margin_bottom(6);
        caja.set_margin_start(6);
        caja.set_margin_end(6);
        let t = Label::new(Some("TEMPO (BPM)"));
        t.add_css_class("menu-titulo");
        t.set_xalign(0.0);
        caja.append(&t);
        let num = gtk::SpinButton::with_range(20.0, 300.0, 1.0);
        num.set_digits(0);
        num.set_width_chars(5);
        caja.append(&num);
        let fila = Caja::new(Orientation::Horizontal, 4);
        for d in [-10.0f64, -1.0, 1.0, 10.0] {
            let b = Button::with_label(&format!("{d:+}"));
            b.add_css_class("chico");
            let n = num.clone();
            b.connect_clicked(move |_| n.set_value(n.value() + d));
            fila.append(&b);
        }
        caja.append(&fila);
        let tap = Button::with_label("Tap: toca al ritmo");
        tap.set_tooltip_text(Some("Haz clic varias veces al ritmo de la canción: el tempo sale del promedio"));
        {
            let n = num.clone();
            let toques: Rc<RefCell<Vec<std::time::Instant>>> = Rc::new(RefCell::new(vec![]));
            tap.connect_clicked(move |_| {
                let ahora = std::time::Instant::now();
                let mut v = toques.borrow_mut();
                if v.last().is_some_and(|u| ahora.duration_since(*u).as_secs_f64() > 2.0) {
                    v.clear();
                }
                v.push(ahora);
                if v.len() > 8 {
                    v.remove(0);
                }
                if v.len() >= 2 {
                    let prom = v.windows(2).map(|w| w[1].duration_since(w[0]).as_secs_f64()).sum::<f64>() / (v.len() - 1) as f64;
                    n.set_value((60.0 / prom).round());
                }
            });
        }
        caja.append(&tap);
        pop.set_child(Some(&caja));
        {
            let e = estado.clone();
            num.connect_value_changed(move |n| {
                let v = n.value() as f32;
                if (v - e.bpm.get()).abs() >= 0.5 {
                    e.paso(true);
                    e.poner_tempo(v);
                    e.cambios.set(true);
                }
            });
        }
        // Si se arrastró, al soltar no se abre el recuadro.
        let movido = Rc::new(Cell::new(false));
        let clic = gtk::GestureClick::new();
        clic.set_button(0);
        {
            let (e, n, p, m) = (estado.clone(), num.clone(), pop.clone(), movido.clone());
            clic.connect_released(move |_, _, _, _| {
                if m.replace(false) {
                    return;
                }
                n.set_value(e.bpm.get() as f64);
                p.popup();
                n.grab_focus();
            });
        }
        caja_bpm.add_controller(clic);
        let arrastre = gtk::GestureDrag::new();
        let inicio = Rc::new(Cell::new(120.0f32));
        {
            let (e, i, m) = (estado.clone(), inicio.clone(), movido.clone());
            arrastre.connect_drag_begin(move |_, _, _| {
                i.set(e.bpm.get());
                m.set(false);
            });
        }
        {
            let (e, i, m) = (estado.clone(), inicio.clone(), movido.clone());
            arrastre.connect_drag_update(move |_, _, dy| {
                if dy.abs() >= 3.0 {
                    m.set(true);
                    e.poner_tempo(i.get() - (dy / 4.0) as f32);
                    e.cambios.set(true);
                }
            });
        }
        caja_bpm.add_controller(arrastre);
        caja_bpm.set_cursor_from_name(Some("ns-resize"));
        caja_bpm.set_tooltip_text(Some("Tempo: clic para escribirlo o marcarlo con «Tap» · arrastrar arriba/abajo · rueda ±1 (Mayús ±10)"));
    }
    {
        let m = gio::Menu::new();
        for t in ["2/4", "3/4", "4/4", "5/4", "6/8", "7/8"] {
            m.append(Some(t), Some(&format!("app.metrica::{t}")));
        }
        let pop = gtk::PopoverMenu::from_model(Some(&m));
        pop.set_parent(&caja_metrica);
        let clic = gtk::GestureClick::new();
        clic.connect_released(move |_, _, _, _| pop.popup());
        caja_metrica.add_controller(clic);
    }

    // ── Refresco en vivo (30 por segundo): solo se toca lo que cambió ──
    {
        let (e, tiempo, posicion, bpm, metrica, play) = (estado.clone(), tiempo.clone(), posicion.clone(), bpm.clone(), metrica.clone(), play.clone());
        let (tiempos_luz, cuenta_luz) = (tiempos_luz.clone(), cuenta_luz.clone());
        let previo = Rc::new(Cell::new((u64::MAX, false, 0f32, (0u32, 0u32))));
        let (img_play, img_pausa) = (icono("reproducir"), icono("pausa"));
        let (lista, titulo_vista, detalle, estado_txt, app, ventana, pila, arr, mix) = (lista.clone(), titulo_vista.clone(), detalle.clone(), estado_txt.clone(), app.clone(), ventana.clone(), pila.clone(), arr.clone(), mix.clone());
        let (dsp, khz, disco, loop_txt, vu, nivel_vu) = (dsp.clone(), khz.clone(), disco.clone(), loop_txt.clone(), vu.clone(), nivel_vu.clone());
        let cuadro = Cell::new(0u32);
        let medidores = Cell::new((false, false));
        let (inspector, insp_caja) = (inspector.clone(), insp_caja.clone());
        let roll = roll.clone();
        let rack = rack.clone();
        let ed_audio = ed_audio.clone();
        let patron = patron.clone();
        let mas = mas.clone();
        let mix_abajo = mix_abajo.clone();
        let abajo_pila = abajo_pila.clone();
        // Pista elegida, cantidad de pistas, región elegida y color de la pista elegida.
        let insp_previo = Cell::new((Some(usize::MAX), usize::MAX, None::<(usize, usize)>, 0u32));
        let (midi_luz, luz_midi) = (midi_luz.clone(), luz_midi.clone());
        let ultimo_midi = Cell::new(std::time::Instant::now());
        let apagar_en = Cell::new(std::time::Instant::now());
        let titulo_previo = RefCell::new(String::new());
        // QUANTUM_LATIDOS: escribe cada vez que la interfaz tardó más de 100 ms entre dos cuadros
        // (para encontrar lo que la traba).
        let latidos = std::env::var_os("QUANTUM_LATIDOS").is_some();
        let ultimo_latido = Cell::new(std::time::Instant::now());
        let (carga, carga_barra, carga_paso) = (carga.clone(), carga_barra.clone(), carga_paso.clone());
        glib::timeout_add_local(std::time::Duration::from_millis(33), move || crate::medir::tiempo("tick del programa", || {
            // Barra de avance mientras se abre una canción.
            let abriendo = e.cargando.borrow().is_some();
            if abriendo {
                let (f, paso) = nucleo::cancion::progreso::leer();
                carga_barra.set_fraction(f);
                carga_barra.set_text(Some(&format!("{:.0} %", f * 100.0)));
                if carga_paso.text() != paso {
                    carga_paso.set_text(&paso);
                }
            }
            if carga.is_visible() != abriendo {
                carga.set_visible(abriendo);
            }
            if latidos {
                let ahora = std::time::Instant::now();
                let hueco = ahora.duration_since(ultimo_latido.replace(ahora));
                if hueco.as_millis() > 100 {
                    println!("latido: {} ms sin cuadros", hueco.as_millis());
                }
            }
            // Canción leída en otro hilo: al motor y a la vista.
            let llego = e.cargando.borrow().as_ref().and_then(|rx| rx.try_recv().ok());
            if let Some((dir, r)) = llego {
                *e.cargando.borrow_mut() = None;
                match r {
                    Ok(c) => {
                        e.poner_cancion(&c);
                        *e.marcas_color.borrow_mut() = project::Project::load(&dir).map(|p| p.marker_colors).unwrap_or_default();
                        e.videos.borrow_mut().clear();
                        let rels: Vec<String> = c.pistas.iter().filter(|p| p.tipo == nucleo::pista::TipoPista::Video).filter_map(|p| p.original.as_ref().map(|o| o.video.clone())).filter(|v| !v.is_empty()).collect();
                        *e.dir.borrow_mut() = Some(dir.clone());
                        for rel in &rels {
                            e.preparar_video(rel);
                        }
                        // QUANTUM_IMPORTAR=archivo: lo importa al abrir (pruebas).
                        if let Some(a) = std::env::var_os("QUANTUM_IMPORTAR") {
                            // QUANTUM_IMPORTAR_EN=pista:segundo (desde 0), como al soltar sobre esa pista.
                            let (destino, inicio) = std::env::var("QUANTUM_IMPORTAR_EN").ok().and_then(|v| {
                                let (k, t) = v.split_once(':')?;
                                Some((k.parse().ok(), t.parse().unwrap_or(0.0)))
                            }).unwrap_or((None, 0.0));
                            let _ = e.importar(vec![PathBuf::from(a)], destino, inicio);
                        }
                        // Los botones de loop y metrónomo, como quedó la canción.
                        for (n, v) in [("loop", e.looping.get()), ("metronomo", e.metronomo.get())] {
                            if let Some(a) = app.lookup_action(n).and_downcast::<gio::SimpleAction>() {
                                a.set_state(&v.to_variant());
                            }
                        }
                        *titulo_previo.borrow_mut() = c.titulo.clone();
                        if std::env::var_os("QUANTUM_CAPTURA").is_none() {
                            nucleo::proyecto::agregar_reciente(&dir);
                        }
                        titulo_vista.set_text(&c.titulo);
                        detalle.set_text(&format!("{} pistas · {:.0} BPM · {}/{} · Espacio para escuchar", c.pistas.len(), c.bpm, c.metrica.0, c.metrica.1));
                        pila.set_visible_child_name("arreglo");
                        let n_pistas = c.pistas.len();
                        *e.pistas.borrow_mut() = c.pistas;
                        e.elegida.set((n_pistas > 0).then_some(0));
                        // QUANTUM_VISTA=1: abre en el mixer (pruebas y capturas).
                        if let Ok(v) = std::env::var("QUANTUM_VISTA") {
                            app.activate_action("vista", Some(&v.to_variant()));
                        }
                        // QUANTUM_PANEL=mixer|editor: abre el panel de abajo en esa pestaña (pruebas y capturas).
                        // QUANTUM_IMPORTAR_VIDEO=archivo: lo importa al abrir (pruebas).
                        if let Some(v) = std::env::var_os("QUANTUM_IMPORTAR_VIDEO") {
                            let t = e.importar_video(PathBuf::from(v));
                            println!("{t}");
                        }
                        // QUANTUM_PRUEBA_SEPARAR=1: abre el separador con la región de la pista 3.
                        if std::env::var_os("QUANTUM_PRUEBA_SEPARAR").is_some() {
                            separar_ui::abrir(&e, 2, 0);
                        }
                        // QUANTUM_PRUEBA_SYNC=1|igualar: abre QUANTUM Sync con la pista 3 de guía.
                        if std::env::var_os("QUANTUM_PRUEBA_SYNC").is_some() {
                            e.elegida.set(Some(2));
                            sync_ui::abrir(&e);
                        }
                        // QUANTUM_DIALOGO=exportar|preferencias|renombrar|presets-pista: abre esa ventana (capturas).
                        if let Ok(d) = std::env::var("QUANTUM_DIALOGO") {
                            app.activate_action(&d, None);
                        }
                        // QUANTUM_INSPECTOR=1: abre el inspector (capturas).
                        if std::env::var_os("QUANTUM_INSPECTOR").is_some() {
                            app.activate_action("inspector", None);
                        }
                        if let Ok(v) = std::env::var("QUANTUM_PANEL") {
                            if v == "efectos" {
                                app.activate_action("abrir-efectos", None);
                            } else {
                                abajo_pila.set_visible_child_name(&v);
                                app.activate_action("panel", None);
                            }
                        }
                        // QUANTUM_PRUEBA_AUTO: automatización de ejemplo en la pista 1 y la 2 más alta.
                        if std::env::var_os("QUANTUM_PRUEBA_AUTO").is_some() {
                            let sr = e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64);
                            let mut pistas = e.pistas.borrow_mut();
                            if let Some(p) = pistas.get_mut(0) {
                                p.auto_visible = true;
                                p.vol_auto = [(2.0, 0.8), (6.0, 0.45), (9.0, 0.9), (13.0, 0.6)].iter().map(|&(t, v)| ((t * sr) as u64, v)).collect();
                            }
                            if let Some(p) = pistas.get_mut(1) {
                                p.alto = 150.0;
                            }
                        }
                        e.region.set(None);
                        // QUANTUM_REGION=k,j: deja elegida esa región (pruebas y capturas).
                        if let Some((k, j)) = std::env::var("QUANTUM_REGION").ok().and_then(|v| {
                            let (a, b) = v.split_once(',')?;
                            Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
                        }) {
                            e.region.set(Some((k, j)));
                        }
                        // QUANTUM_PISTA=k: deja elegida esa pista (pruebas y capturas).
                        if let Some(k) = std::env::var("QUANTUM_PISTA").ok().and_then(|v| v.parse().ok()) {
                            e.elegida.set(Some(k));
                        }
                        // QUANTUM_PRUEBA_LIBRERIA=id: pista nueva con esa librería (pruebas).
                        if let Ok(id) = std::env::var("QUANTUM_PRUEBA_LIBRERIA")
                            && let Some(k) = nucleo::librerias::CATALOGO.iter().position(|p| p.id == id)
                        {
                            biblioteca::usar_libreria(&e, k, None);
                        }
                        // QUANTUM_PRUEBA_HERRAMIENTA=id: la abre como desde la biblioteca (pruebas).
                        if let Ok(id) = std::env::var("QUANTUM_PRUEBA_HERRAMIENTA") {
                            biblioteca::abrir_herramienta(&e, &id, Some(2));
                        }
                        // QUANTUM_PRUEBA_ELIMINAR=k: elimina esa pista al abrir (pruebas).
                        if let Some(k) = std::env::var("QUANTUM_PRUEBA_ELIMINAR").ok().and_then(|v| v.parse::<usize>().ok()) {
                            e.elegida.set(Some(k));
                            app.activate_action("eliminar", None);
                        }
                        // QUANTUM_PRUEBA_ROLL: pista de instrumento con acordes en el piano roll, con
                        // notas elegidas y un rectángulo de selección (capturas).
                        if std::env::var_os("QUANTUM_PRUEBA_ARREGLO").is_some() {
                            arr.prueba();
                        }
                        // QUANTUM_PRUEBA_AFINAR=1: sube dos semitonos las notas de la región elegida y aplica.
                        if std::env::var_os("QUANTUM_PRUEBA_AFINAR").is_some() {
                            afinacion.prueba();
                        }
                        if std::env::var_os("QUANTUM_PRUEBA_PATRON").is_some() {
                            patron.prueba();
                        }
                        // QUANTUM_PRUEBA_MEZCLA: carpeta con bus (pistas 1 y 2), un envío pre fader
                        // y otro apagado en la 3, y la mezcla de una reverb automatizada en la 4.
                        if std::env::var_os("QUANTUM_PRUEBA_MEZCLA").is_some() {
                            let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
                            {
                                let mut ps = e.pistas.borrow_mut();
                                let mut cs = e.carpetas.borrow_mut();
                                if ps.len() >= 4 {
                                    if let Some(c) = nucleo::pista::crear_carpeta(&mut ps, &mut cs, 0, 1) {
                                        nucleo::pista::crear_bus_de_carpeta(&mut ps, &cs, c);
                                    }
                                    let bus = ps.len() - 1;
                                    ps[2].envios = vec![(bus, 0.5), (bus, 0.3)];
                                    ps[2].envios_modo = vec![nucleo::pista::ENVIO_PRE, nucleo::pista::ENVIO_APAGADO];
                                    let rv = std::sync::Arc::new(engine::Fx::new(engine::FxKind::Reverb, sr));
                                    ps[3].fx.push(rv.clone());
                                    let i = rv.defs().iter().position(|d| d.0 == "Mezcla").unwrap_or(0);
                                    let carril = ps[3].carril_fx(&rv, i);
                                    let f = sr as f64;
                                    ps[3].puntos_auto_mut(carril).extend([(0, 0.1), ((4.0 * f) as u64, 0.8), ((8.0 * f) as u64, 0.3), ((12.0 * f) as u64, 0.9)]);
                                    ps[3].auto_param = carril;
                                    ps[3].auto_visible = true;
                                    // La pista 2, alta: sus inserts se ven en la cabecera.
                                    ps[1].alto = 190.0;
                                }
                            }
                            e.reconstruir();
                        }
                        // QUANTUM_PRUEBA_TOMAS: tres tomas en la pista 1 (la del medio, usada en un
                        // tramo) y sus carriles a la vista (capturas).
                        if std::env::var_os("QUANTUM_PRUEBA_TOMAS").is_some() {
                            let sr = e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64);
                            if let Some(p) = e.pistas.borrow_mut().get_mut(0) {
                                let base = p.clips.clone();
                                p.tomas = vec![base.clone(), base.iter().map(|c| engine::Clip { gain: 0.6, ..c.clone() }).collect(), base];
                                nucleo::tomas::usar(p, 1, (4.0 * sr) as u64, (8.0 * sr) as u64, (0.005 * sr) as u64);
                                p.tomas_visibles = true;
                            }
                            e.reconstruir();
                        }
                        if std::env::var_os("QUANTUM_PRUEBA_ROLL").is_some() {
                            roll.prueba();
                        }
                        // QUANTUM_PRUEBA_MIDIFX (con QUANTUM_PRUEBA_ROLL): arpegiador y velocidad en
                        // la pista de instrumento, elegida (capturas).
                        if std::env::var_os("QUANTUM_PRUEBA_MIDIFX").is_some() {
                            let k = e.pistas.borrow().len().saturating_sub(1);
                            if let Some(p) = e.pistas.borrow_mut().get_mut(k) {
                                p.midi_fx = vec![Arc::new(engine::midi_fx::MidiFx::new(engine::midi_fx::TipoMidiFx::Arpegiador)), Arc::new(engine::midi_fx::MidiFx::new(engine::midi_fx::TipoMidiFx::Velocidad))];
                            }
                            e.elegida.set(Some(k));
                            e.reconstruir();
                        }
                        // QUANTUM_PRUEBA_PLUGIN=nombre (con QUANTUM_PRUEBA_ROLL): ese plugin de
                        // instrumento en la pista del roll, como al elegirlo en el inspector (se abre
                        // en otro hilo si es de Windows y su ventana se abre sola).
                        if let Ok(nombre) = std::env::var("QUANTUM_PRUEBA_PLUGIN") {
                            let k = e.pistas.borrow().len().saturating_sub(1);
                            let sr = e.motor.as_ref().map_or(48_000, |m| m.motor.sample_rate);
                            let e = e.clone();
                            // Cuando termina la búsqueda de plugins.
                            glib::timeout_add_local(std::time::Duration::from_millis(200), move || {
                            if nucleo::plugins::encontrados().is_none() {
                                return glib::ControlFlow::Continue;
                            }
                            println!("prueba: búsqueda de plugins terminada");
                            if let Some(ef) = nucleo::efectos::Efecto::todos().into_iter().find(|ef| ef.es_instrumento() && ef.nombre().contains(&nombre)) {
                                biblioteca::crear_plugin(&e, ef, sr, move |e, r| match r {
                                    Ok(f) => {
                                        let clave = f.clave();
                                        let f = Arc::new(f);
                                        inspector::poner(e, k, Some(f.clone()), None, clave);
                                        inspector::abrir_si_tiene_ventana(e, &f);
                                        println!("prueba: plugin puesto en la pista {k}");
                                    }
                                    Err(t) => println!("prueba: no se pudo abrir el plugin: {t}"),
                                });
                            } else {
                                println!("prueba: no hay un instrumento «{nombre}»");
                            }
                            glib::ControlFlow::Break
                            });
                        }
                        mostrar_pistas(&lista, &e);
                        estado_txt.set_text(&if c.avisos.is_empty() { format!("«{}» abierta", c.titulo) } else { format!("«{}» abierta · {}", c.titulo, c.avisos.join(" · ")) });
                    }
                    Err(err) => estado_txt.set_text(&format!("No se pudo abrir {}: {err}", dir.display())),
                }
            }
            // Luz MIDI: encendida 150 ms después de cada llegada.
            let ahora_i = std::time::Instant::now();
            if !engine::llegadas_desde(ultimo_midi.get()).is_empty() {
                apagar_en.set(ahora_i + std::time::Duration::from_millis(150));
            }
            ultimo_midi.set(ahora_i);
            let encender = ahora_i < apagar_en.get();
            if encender != luz_midi.get() {
                luz_midi.set(encender);
                midi_luz.queue_draw();
            }
            // Barra de transporte: vúmetro (cada cuadro), rendimiento, kHz y latencia, loop (cada
            // medio segundo) y tiempo de grabación en disco (cada 3 s).
            if let Some(m) = &e.motor {
                // Plugins VST3: atenderlos desde este hilo (y sus ventanas abiertas).
                {
                    let pistas = e.pistas.borrow();
                    let en_uso: Vec<Arc<engine::Fx>> = pistas.iter().flat_map(|p| p.fx.iter().cloned().chain(p.plugin.clone())).collect();
                    drop(pistas);
                    e.ventanas.borrow_mut().atender(en_uso.iter());
                }
                e.actualizar_visor();
                // Perillas del teclado MIDI asignadas: mueven lo suyo (y se redibuja).
                // Al parar, lo que escribieron las perillas pasa al motor (y la automatización
                // vuelve a leerse).
                if !m.motor.playing.load(Relaxed) && !e.escritura.borrow().is_empty() {
                    e.escritura.borrow_mut().clear();
                    e.reconstruir();
                    arr.redibujar();
                }
                e.automatizar_paso();
                if e.atender_controles() {
                    let f = e.al_cambiar.borrow().clone();
                    if let Some(f) = f {
                        f();
                    }
                }
                let (cambio_pistas, cambio_master) = e.medir();
                medidores.set((cambio_pistas, cambio_master));
                let p = e.nivel_master.get();
                let (nivel, pico) = nivel_vu.get();
                // Debajo de −80 dB es cero: en silencio no se redibuja nada.
                let corte = |x: f32| if x < 1e-4 { 0.0 } else { x };
                let nivel = corte(p.max(nivel * 0.82));
                let pico = corte(if p >= pico { p } else { pico * 0.985 });
                if (nivel, pico) != nivel_vu.get() {
                    nivel_vu.set((nivel, pico));
                    vu.queue_draw();
                }
                let k = cuadro.get().wrapping_add(1);
                cuadro.set(k);
                // Grabación: vaciar las colas del motor y que la toma crezca en el arreglo; el botón
                // ● sigue el estado real (la cuenta previa termina y arranca sola).
                if m.motor.recording.load(Relaxed) {
                    e.grabacion.borrow_mut().vaciar(&m.motor);
                    if e.grabacion.borrow().disco_lento && k % 120 == 0 {
                        *e.aviso.borrow_mut() = Some("⚠ El disco no da abasto para escribir la grabación".into());
                    }
                    // Punch sin loop: termina sola 1 s después del rango.
                    let fin = m.motor.punch_out.load(Relaxed) + m.motor.sample_rate as u64;
                    if m.motor.punch.load(Relaxed) && !m.motor.looping.load(Relaxed) && m.motor.pos.load(Relaxed) > fin {
                        let t = e.terminar_grabacion();
                        *e.aviso.borrow_mut() = Some(t);
                    }
                    if k % 3 == 0 {
                        arr.redibujar();
                    }
                }
                // El botón de loop sigue al motor (se enciende al marcar un rango en la regla).
                let en_loop = m.motor.looping.load(Relaxed);
                if let Some(a) = app.lookup_action("loop").and_downcast::<gio::SimpleAction>()
                    && a.state().and_then(|s| s.get::<bool>()) != Some(en_loop)
                {
                    a.set_state(&en_loop.to_variant());
                    e.looping.set(en_loop);
                    arr.redibujar();
                }
                // El botón del metrónomo sigue al motor (al abrir una canción que lo tenía encendido,
                // antes el botón quedaba apagado con el clic sonando: tocarlo lo apagaba).
                let clic = m.motor.metronome.load(Relaxed);
                if let Some(a) = app.lookup_action("metronomo").and_downcast::<gio::SimpleAction>()
                    && a.state().and_then(|s| s.get::<bool>()) != Some(clic)
                {
                    a.set_state(&clic.to_variant());
                    e.metronomo.set(clic);
                }
                let grabando = e.grabando();
                if let Some(a) = app.lookup_action("grabar").and_downcast::<gio::SimpleAction>()
                    && a.state().and_then(|s| s.get::<bool>()) != Some(grabando)
                {
                    a.set_state(&grabando.to_variant());
                }
                // Autoguardado cada N minutos (Preferencias; 0 = apagado), si hay cambios y no se graba.
                if k % 90 == 0 {
                    let cada = nucleo::proyecto::Ajustes::cargar().autoguardado.unwrap_or(5);
                    if cada > 0 && e.autoguardado.get().elapsed().as_secs() >= cada as u64 * 60 {
                        e.autoguardado.set(std::time::Instant::now());
                        if e.cambios.get() && !e.grabando() && e.dir.borrow().is_some() {
                            estado_txt.set_text(&match e.guardar() {
                                Ok(_) => format!("Guardado automático ({})", glib::DateTime::now_local().ok().and_then(|d| d.format("%H:%M").ok()).unwrap_or_default()),
                                Err(t) => format!("No se pudo guardar automáticamente: {t}"),
                            });
                        }
                    }
                }
                if k % 15 == 0 {
                    dsp.set_text(&format!("DSP {:.0} %", m.motor.carga.get() * 100.0));
                    let sr = m.motor.sample_rate as f32;
                    let bloque = m.motor.bloque.load(Relaxed).max(1) as f32;
                    khz.set_text(&format!("{:.1} kHz · {:.1} ms", sr / 1000.0, bloque / sr * 1000.0));
                    let (a, b) = (m.motor.loop_start.load(Relaxed) as f64 / sr as f64, m.motor.loop_end.load(Relaxed) as f64 / sr as f64);
                    let compas_de = |t: f64| {
                        let (n, d) = e.metrica.get();
                        let tiempos = t * e.bpm.get() as f64 / 60.0 * d as f64 / 4.0;
                        format!("{}.{}", (tiempos / n as f64) as u64 + 1, (tiempos % n as f64) as u64 + 1)
                    };
                    loop_txt.set_text(&if b > a { format!("{} – {}", compas_de(a), compas_de(b)) } else { "—".into() });
                }
                if k % 90 == 1 {
                    let dir = e.dir.borrow().clone().unwrap_or_else(|| nucleo::proyecto::Ajustes::cargar().carpeta_proyectos());
                    disco.set_text(&tiempo_de_grabacion(&dir, m.motor.sample_rate).unwrap_or_else(|| "—".into()));
                }
            }
            // Audio importado: una pista nueva por archivo.
            let importado = e.importando.borrow().as_ref().and_then(|rx| rx.try_recv().ok());
            if let Some((destino, inicio, lista_imp)) = importado {
                *e.importando.borrow_mut() = None;
                e.paso(false);
                let (mut hechas, mut errores) = (0, Vec::new());
                let sr = e.motor.as_ref().map_or(48_000.0, |m| m.motor.sample_rate as f64);
                // Sobre una pista de audio: uno detrás del otro en esa pista; si no, una pista nueva
                // por archivo. Todos desde el segundo donde se soltaron.
                let mut cursor = (inicio * sr) as u64;
                for (nombre, rel, r) in lista_imp {
                    match r {
                        Ok(frames) if !frames.is_empty() => {
                            let largo = frames.len() as u64;
                            let clip = engine::Clip::audio(engine::AudioBuf::new(rel, frames), 0);
                            let mut clip = clip;
                            clip.start = if destino.is_some() { cursor } else { (inicio * sr) as u64 };
                            if let Some(k) = destino.filter(|&k| e.pistas.borrow().get(k).is_some_and(|p| p.tipo == nucleo::pista::TipoPista::Audio)) {
                                e.pistas.borrow_mut()[k].clips.push(clip);
                                cursor += largo;
                            } else {
                                let n = e.pistas.borrow().len();
                                let p = nucleo::pista::Pista::nueva(nombre, nucleo::pista::COLORES[n % nucleo::pista::COLORES.len()], nucleo::pista::TipoPista::Audio, vec![clip]);
                                e.pistas.borrow_mut().push(p);
                                e.elegida.set(Some(n));
                            }
                            hechas += 1;
                        }
                        Ok(_) => errores.push(format!("{nombre}: está vacío")),
                        Err(err) => errores.push(format!("{nombre}: {err}")),
                    }
                }
                e.reconstruir();
                mostrar_pistas(&lista, &e);
                estado_txt.set_text(&if errores.is_empty() { format!("{hechas} archivo(s) importado(s) · Ctrl+S para guardar") } else { format!("{hechas} importada(s) · {}", errores.join(" · ")) });
            }
            // Título de la ventana: la canción y un punto si hay cambios sin guardar.
            let titulo = titulo_previo.borrow();
            let nuevo = if titulo.is_empty() { "QUANTUM".to_string() } else { format!("{}{} · QUANTUM", if e.cambios.get() { "• " } else { "" }, titulo) };
            if ventana.title().as_deref() != Some(nuevo.as_str()) {
                ventana.set_title(Some(&nuevo));
            }
            drop(titulo);
            let (pos, sonando, sr) = e.motor.as_ref().map_or((0, false, 48_000), |m| (m.motor.pos.load(Relaxed), m.motor.playing.load(Relaxed), m.motor.sample_rate));
            // El cursor del arreglo se mueve solo, con cada cuadro de la pantalla (arreglo.rs).
            let _ = (pos, sr, sonando);
            // Inspector: se vuelve a llenar cuando cambia la pista elegida o la cantidad de pistas.
            if inspector.is_visible() {
                let color = e.elegida.get().and_then(|k| e.pistas.borrow().get(k).map(|p| p.color)).unwrap_or(0);
                let ahora = (e.elegida.get(), e.pistas.borrow().len(), e.region.get(), color);
                if insp_previo.replace(ahora) != ahora {
                    inspector::llenar(&e, ahora.0.filter(|&k| k < ahora.1), &insp_caja);
                }
            } else {
                insp_previo.set((Some(usize::MAX), usize::MAX, None, 0));
            }
            if pila.visible_child_name().as_deref() == Some("master") {
                mas.tick();
            }
            if let Some(t) = e.aviso.borrow_mut().take() {
                estado_txt.set_text(&t);
            }
            if rack.raiz.is_mapped() {
                rack.tick();
            }
            if ed_audio.raiz.is_mapped() {
                ed_audio.tick();
            }
            if afinacion.raiz.is_mapped() {
                crate::medir::tiempo("matizar (tick)", || afinacion.tick());
            }
            if patron.raiz.is_mapped() {
                patron.tick();
            }
            if roll.raiz.is_visible() && roll.raiz.is_mapped() {
                roll.tick();
                roll.redibujar_si_suena();
            }
            let (cambio_pistas, cambio_master) = medidores.get();
            if cambio_pistas {
                arr.medidores();
            }
            if (cambio_pistas || cambio_master) && pila.visible_child_name().as_deref() == Some("mixer") {
                mix.area.queue_draw();
            }
            if (cambio_pistas || cambio_master) && mix_abajo.raiz.is_mapped() {
                mix_abajo.area.queue_draw();
            }
            let ahora = (pos, sonando, e.bpm.get(), e.metrica.get());
            let antes = previo.replace(ahora);
            // El cursor del arreglo se sigue cuadro a cuadro solo mientras suena o si cambió.
            if sonando || ahora.0 != antes.0 {
                arr.despertar();
            }
            if ahora == antes {
                return glib::ControlFlow::Continue;
            }
            let s = pos as f64 / sr as f64;
            tiempo.set_text(&format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0));
            let (n, d) = e.metrica.get();
            let tiempos = s * e.bpm.get() as f64 / 60.0 * d as f64 / 4.0;
            posicion.set_text(&format!("{}.{}.{}", (tiempos / n as f64) as u64 + 1, (tiempos % n as f64) as u64 + 1, (tiempos.fract() * 4.0) as u64 + 1));
            let luz = (n, if sonando { (tiempos % n as f64) as i32 } else { -1 });
            let antes_luz = cuenta_luz.replace(luz);
            if antes_luz.0 != n {
                tiempos_luz.set_content_width((n.clamp(1, 16) * 9 + 2) as i32);
            }
            if antes_luz != luz {
                tiempos_luz.queue_draw();
            }
            if ahora.2 != antes.2 || ahora.3 != antes.3 {
                arr.redibujar();
            }
            if ahora.2 != antes.2 {
                bpm.set_text(&format!("{:.0}", ahora.2));
            }
            if ahora.3 != antes.3 {
                metrica.set_text(&format!("{n}/{d}"));
            }
            if sonando != antes.1 {
                if sonando { tiempo.add_css_class("sonando") } else { tiempo.remove_css_class("sonando") }
                play.set_child(Some(if sonando { &img_pausa } else { &img_play }));
                // Verde mientras suena.
                if sonando { play.add_css_class("sonando") } else { play.remove_css_class("sonando") }
            }
            glib::ControlFlow::Continue
        }));
    }

    // El inicio: un recuadro redondeado aparte. Al arrancar se muestra solo (el escritorio lo
    // centra en la pantalla) y el DAW aparece, también centrado, cuando se cierra. Si se vuelve a
    // abrir con el DAW a la vista, va encima y centrado sobre él.
    {
        let con_inicio = pila.visible_child_name().as_deref() == Some("inicio");
        // En modo captura la ventana principal tiene que estar a la vista para sacar la foto.
        let captura = std::env::var_os("QUANTUM_CAPTURA").is_some();
        if !con_inicio || captura {
            ventana.present();
        }
        medir::iniciar(ventana.upcast_ref());
        let ini = gtk::Window::builder().application(app).title("QUANTUM").decorated(false).modal(false).default_width(1040).default_height(700).build();
        if captura {
            ini.set_transient_for(Some(&ventana));
        }
        ini.add_css_class("inicio-ventana");
        let marco = Caja::new(Orientation::Vertical, 0);
        marco.add_css_class("inicio-marco");
        let cerrar = gtk::Button::from_icon_name("window-close-symbolic");
        cerrar.add_css_class("flat");
        cerrar.add_css_class("circular");
        cerrar.add_css_class("cerrar-ventana");
        cerrar.set_halign(Align::End);
        cerrar.set_margin_top(8);
        cerrar.set_margin_end(8);
        cerrar.set_tooltip_text(Some("Cerrar el inicio (Esc)"));
        marco.append(&cerrar);
        marco.append(&centro_desp_inicio);
        let asa = gtk::WindowHandle::new();
        asa.set_child(Some(&marco));
        ini.set_child(Some(&asa));
        // Cerrar el inicio deja ver el DAW.
        let (p, i, v) = (pila.clone(), ini.clone(), ventana.clone());
        let ocultar = Rc::new(move || {
            // Primero el DAW (si todavía no se ve) y después se va el inicio: la aplicación nunca
            // queda sin ventanas.
            if !v.is_visible() {
                v.present();
            }
            i.set_visible(false);
            if p.visible_child_name().as_deref() == Some("inicio") {
                p.set_visible_child_name("arreglo");
            }
        });
        let o = ocultar.clone();
        cerrar.connect_clicked(move |_| o());
        let o = ocultar.clone();
        ini.connect_close_request(move |_| {
            o();
            glib::Propagation::Stop
        });
        let teclas = gtk::EventControllerKey::new();
        let o = ocultar.clone();
        teclas.connect_key_pressed(move |_, k, _, _| {
            if k == gdk::Key::Escape {
                o();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        ini.add_controller(teclas);
        // Al empezar a abrir una canción (desde el inicio o por QUANTUM_ABRIR), el inicio se va y se
        // ve el DAW con la barra de avance: antes el inicio quedaba quieto hasta que terminaba de
        // cargar y parecía que no pasaba nada.
        {
            let (e, i, o) = (estado.clone(), ini.clone(), ocultar.clone());
            glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
                if i.is_visible() && e.cargando.borrow().is_some() {
                    o();
                }
                glib::ControlFlow::Continue
            });
        }
        // Mientras el inicio está a la vista, el DAW de atrás no responde a nada (ni atajos).
        let aj = ajustar_inicio.clone();
        ini.connect_visible_notify(move |w| aj(w.is_visible()));
        ajustar_inicio(false);
        let (i, v) = (ini.clone(), ventana.clone());
        pila.connect_visible_child_name_notify(move |p| {
            if p.visible_child_name().as_deref() == Some("inicio") {
                // Con el DAW a la vista, el inicio va pegado a él como diálogo: así el escritorio
                // lo centra encima (una ventana suelta la pondría en la esquina).
                if v.is_visible() && !i.is_visible() {
                    i.set_transient_for(Some(&v));
                    i.set_modal(true);
                }
                i.present()
            } else {
                // Abrir o crear una canción desde el inicio: primero aparece el DAW.
                if !v.is_visible() {
                    v.present();
                }
                i.set_visible(false)
            }
        });
        if con_inicio {
            ini.present();
        }
    }
    // QUANTUM_EN_LINEA=1: abre «Plugins en línea» (y la captura es de esa ventana).
    if std::env::var_os("QUANTUM_EN_LINEA").is_some() {
        let w = en_linea::abrir(Some(ventana.upcast_ref()));
        capturar_si_se_pide(app, &w);
    } else {
        capturar_si_se_pide(app, ventana.upcast_ref());
    }
}

/// La ventana sobre la que abrir un diálogo: la principal o, mientras solo se ve el inicio (la
/// principal todavía oculta), la que esté a la vista.
pub fn ventana_a_la_vista(v: &gtk::Window) -> gtk::Window {
    if v.is_visible() {
        return v.clone();
    }
    gtk::Window::list_toplevels().into_iter().filter_map(|w| w.downcast::<gtk::Window>().ok()).find(|w| w.is_visible()).unwrap_or_else(|| v.clone())
}

/// Modo captura: con `QUANTUM_CAPTURA=archivo.png` dibuja la ventana a un PNG y termina (para revisar
/// el diseño sin mirar la pantalla; sin pantalla, con `GDK_BACKEND=broadway`).
fn capturar_si_se_pide(app: &Application, ventana: &gtk::Window) {
    let Ok(ruta) = std::env::var("QUANTUM_CAPTURA") else { return };
    let (app, ventana) = (app.clone(), ventana.clone());
    let espera = std::env::var("QUANTUM_CAPTURA_ESPERA").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
    glib::timeout_add_local_once(std::time::Duration::from_millis(espera), move || {
        // La foto se saca justo después de que GTK termina de dibujar un cuadro (si no, un cambio
        // de tamaño a mitad de camino la deja vacía).
        // QUANTUM_CAPTURA_VENTANA=ultima: la última ventana abierta (un diálogo) en vez de la principal.
        let ventana = if std::env::var("QUANTUM_CAPTURA_VENTANA").as_deref() == Ok("ultima") {
            gtk::Window::list_toplevels().into_iter().filter_map(|w| w.downcast::<gtk::Window>().ok()).filter(|w| w.is_visible() && w != &ventana).last().unwrap_or(ventana)
        } else {
            ventana
        };
        let Some(reloj) = ventana.frame_clock() else { return };
        let hecho = Rc::new(Cell::new(false));
        let (v2, app2, ruta2, hecho2) = (ventana.clone(), app.clone(), ruta.clone(), hecho.clone());
        reloj.connect_after_paint(move |_| {
            if hecho2.replace(true) {
                return;
            }
            let (w, h) = (v2.width() as f64, v2.height() as f64);
            let pintable = gtk::WidgetPaintable::new(Some(&v2));
            let snapshot = gtk::Snapshot::new();
            pintable.snapshot(&snapshot, w, h);
            match (snapshot.to_node(), v2.native().and_then(|n| n.renderer())) {
                (Some(nodo), Some(r)) => match r.render_texture(&nodo, None).save_to_png(&ruta2) {
                    Ok(()) => println!("Captura guardada en {ruta2}"),
                    Err(e) => eprintln!("No se pudo guardar la captura: {e}"),
                },
                (n, r) => eprintln!("No se pudo dibujar la ventana para la captura (nodo: {}, renderizador: {})", n.is_some(), r.is_some()),
            }
            app2.quit();
        });
        ventana.queue_draw();
    });
}

/// La fuente de la interfaz (Rubik, licencia OFL: ver `assets/fonts/rubik/OFL.txt`), dentro del
/// programa. Al arrancar se escribe en la carpeta de caché y se registra en fontconfig solo para
/// QUANTUM, sin instalar nada en el sistema.
const RUBIK: &[u8] = include_bytes!("../../../assets/fonts/rubik/Rubik-Variable.ttf");

#[cfg(target_os = "linux")]
fn registrar_fuente() {
    #[link(name = "fontconfig")]
    unsafe extern "C" {
        fn FcConfigGetCurrent() -> *mut std::ffi::c_void;
        fn FcConfigAppFontAddFile(config: *mut std::ffi::c_void, file: *const std::ffi::c_char) -> i32;
    }
    let dir = glib::user_cache_dir().join("quantum");
    let ruta = dir.join("Rubik-Variable.ttf");
    // Se reescribe solo si cambió (otra versión del programa).
    if std::fs::metadata(&ruta).map(|m| m.len() as usize).ok() != Some(RUBIK.len()) {
        let _ = std::fs::create_dir_all(&dir);
        if std::fs::write(&ruta, RUBIK).is_err() {
            return;
        }
    }
    let Ok(c) = std::ffi::CString::new(ruta.to_string_lossy().as_bytes()) else { return };
    // SAFETY: fontconfig se usa antes de crear cualquier ventana; la ruta es una cadena C válida.
    unsafe {
        FcConfigAppFontAddFile(FcConfigGetCurrent(), c.as_ptr());
    }
}

#[cfg(not(target_os = "linux"))]
fn registrar_fuente() {}

fn main() -> glib::ExitCode {
    // Si este proceso se abrió solo para leer las clases de un plugin (ver `clases_aparte`), las
    // lee y termina aquí, sin abrir otra ventana de QUANTUM.
    engine::vst2::atender_escaneo();
    engine::vst3::atender_escaneo();
    registrar_fuente();
    // Cada vez que se abre QUANTUM arranca de verdad (si no, GTK le pasa el pedido a una ventana
    // vieja que siga abierta, con la versión anterior del programa).
    let flags = gio::ApplicationFlags::NON_UNIQUE;
    let app = Application::builder().application_id(ID).flags(flags).build();
    app.connect_activate(construir);
    let codigo = app.run();
    // Al cerrar, el proceso termina aunque quede vivo algún hilo (audio, plugins, análisis).
    // Sin pasar por los destructores de las bibliotecas: el de yabridge (plugins de Windows) desarma
    // su puente mientras el hilo de audio todavía lo usa, y la salida terminaba en una violación de
    // segmento. La canción ya se guardó o se descartó antes de llegar aquí.
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    // SAFETY: `_exit` termina el proceso al instante; no queda nada de Rust que dependa de seguir.
    unsafe { libc::_exit(codigo.value()) }
}
