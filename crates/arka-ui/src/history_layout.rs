//! #269: reparto del espacio del Historial según el ancho de la ventana y los paneles abiertos.
//!
//! Lógica pura (sin DOM): la vista mide y pasa los anchos; aquí se decide
//! - si el detalle del commit va acoplado o en un cajón superpuesto,
//! - si la columna «Rama / Tag» se convierte en chips dentro del mensaje,
//! - qué columnas de metadatos caben sin dejar el mensaje por debajo de su mínimo,
//! - y si la cabecera del grafo muestra su icono o nada.

/// Ancho mínimo de la columna del mensaje (también en `styles.css`, `.graph-row .summary`).
pub const MESSAGE_MIN: f64 = 240.0;
/// Por debajo de este ancho de ventana, la columna «Rama / Tag» pasa a chips en el mensaje.
pub const REFS_INLINE_BELOW: f64 = 1366.0;
/// Ancho mínimo del historial con el detalle acoplado y el asistente abierto. Si no llega,
/// el detalle pasa a un cajón superpuesto.
pub const DOCKED_HISTORY_MIN: f64 = 560.0;
/// Ancho de la barra lateral plegada (carril de iconos, `--rail-w` en `styles.css`).
pub const RAIL_WIDTH: f64 = 44.0;
/// Ancho mínimo de la columna del grafo para que su icono de cabecera quepa sin cortarse.
pub const GRAPH_HEADER_ICON_MIN: f64 = 30.0;

/// Paneles del repositorio que compiten con el historial por el ancho.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Panels {
    /// Ancho de la ventana (`window.innerWidth`).
    pub viewport: f64,
    /// Ancho de la barra lateral si está abierta; `None` si está plegada en el carril.
    pub sidebar: Option<f64>,
    /// Ancho del asistente si está abierto.
    pub assistant: Option<f64>,
    /// Ancho del detalle del commit si está abierto.
    pub detail: Option<f64>,
}

/// Dónde se pinta el detalle del commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetailMode {
    Hidden,
    /// Columna a la derecha del historial (comportamiento normal).
    Docked,
    /// Cajón superpuesto a la derecha: el historial conserva todo el ancho.
    Drawer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryLayout {
    pub detail: DetailMode,
    /// La columna «Rama / Tag» pasa a chips dentro del mensaje.
    pub refs_inline: bool,
}

/// Decide el reparto del Historial.
///
/// Prioridad entre paneles: el asistente manda. Si con él abierto el historial acoplado se
/// quedaría por debajo de [`DOCKED_HISTORY_MIN`], el detalle pasa a cajón. Sin asistente el
/// detalle sigue acoplado (las columnas de metadatos ceden antes, ver [`fit_meta_columns`]).
pub fn history_layout(p: &Panels) -> HistoryLayout {
    let refs_inline = p.viewport < REFS_INLINE_BELOW;
    let detail = match (p.detail, p.assistant) {
        (None, _) => DetailMode::Hidden,
        (Some(_), None) => DetailMode::Docked,
        (Some(detail), Some(assistant)) => {
            let sidebar = p.sidebar.unwrap_or(RAIL_WIDTH);
            let docked = p.viewport - sidebar - assistant - detail;
            if docked < DOCKED_HISTORY_MIN {
                DetailMode::Drawer
            } else {
                DetailMode::Docked
            }
        }
    };
    HistoryLayout {
        detail,
        refs_inline,
    }
}

/// Columnas del historial que ocupan ancho fijo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColumnWidths {
    /// Lo que va antes del mensaje (Rama / Tag y grafo) más el margen derecho de la fila.
    pub fixed: f64,
    /// Ancho de cada columna de metadatos activada en «Columnas»; `None` si está desactivada.
    pub author: Option<f64>,
    pub date: Option<f64>,
    pub hash: Option<f64>,
}

/// Columnas de metadatos que se pintan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleMeta {
    pub author: bool,
    pub date: bool,
    pub hash: bool,
}

/// Quita columnas de metadatos hasta que el mensaje tenga al menos [`MESSAGE_MIN`].
///
/// Orden: primero el autor (la más ancha; el avatar sigue en el nodo del grafo), después el
/// hash y por último la fecha. Con `available <= 0` (aún sin medir) se respeta la elección.
pub fn fit_meta_columns(available: f64, c: &ColumnWidths) -> VisibleMeta {
    let mut v = VisibleMeta {
        author: c.author.is_some(),
        date: c.date.is_some(),
        hash: c.hash.is_some(),
    };
    if !available.is_finite() || available <= 0.0 {
        return v;
    }
    let used = |v: &VisibleMeta| {
        c.fixed
            + if v.author {
                c.author.unwrap_or(0.0)
            } else {
                0.0
            }
            + if v.date { c.date.unwrap_or(0.0) } else { 0.0 }
            + if v.hash { c.hash.unwrap_or(0.0) } else { 0.0 }
    };
    let fits = |v: &VisibleMeta| available - used(v) >= MESSAGE_MIN;
    if !fits(&v) {
        v.author = false;
    }
    if !fits(&v) {
        v.hash = false;
    }
    if !fits(&v) {
        v.date = false;
    }
    v
}

/// La cabecera del grafo muestra un icono si cabe entero; si no, nada (nunca «GRA…»).
pub fn graph_header_icon(graph_width: f64) -> bool {
    graph_width >= GRAPH_HEADER_ICON_MIN
}

/// Elementos dentro del cajón cuyo `Escape` no debe cerrarlo: diálogos pintados en línea
/// (escuchan en `window`, así que el cajón vería el evento antes) y campos de texto (perder el
/// mensaje de un commit a medio escribir no es aceptable).
pub const DRAWER_ESCAPE_IGNORE: &str =
    ".overlay, [role=dialog], input, textarea, select, [contenteditable]";

/// ¿Un `keydown` que llega al cajón del detalle debe cerrarlo?
///
/// Solo `Escape`, solo si nadie lo ha consumido, solo en modo cajón y nunca si sale de un
/// diálogo o de un campo editable ([`DRAWER_ESCAPE_IGNORE`]).
pub fn drawer_escape_closes(
    key: &str,
    default_prevented: bool,
    mode: DetailMode,
    from_dialog_or_field: bool,
) -> bool {
    key == "Escape" && !default_prevented && mode == DetailMode::Drawer && !from_dialog_or_field
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panels(viewport: f64, assistant: bool, detail: bool) -> Panels {
        Panels {
            viewport,
            sidebar: Some(250.0),
            assistant: assistant.then_some(380.0),
            detail: detail.then_some(420.0),
        }
    }

    #[test]
    fn issue_269_con_el_asistente_abierto_a_1280_el_detalle_pasa_a_cajon() {
        let l = history_layout(&panels(1280.0, true, true));
        assert_eq!(l.detail, DetailMode::Drawer);
        let l = history_layout(&panels(1440.0, true, true));
        assert_eq!(l.detail, DetailMode::Drawer);
    }

    #[test]
    fn issue_269_con_espacio_de_sobra_el_detalle_sigue_acoplado() {
        assert_eq!(
            history_layout(&panels(1920.0, true, true)).detail,
            DetailMode::Docked
        );
        // Sin asistente el detalle no se superpone nunca.
        assert_eq!(
            history_layout(&panels(1024.0, false, true)).detail,
            DetailMode::Docked
        );
        assert_eq!(
            history_layout(&panels(1280.0, true, false)).detail,
            DetailMode::Hidden
        );
    }

    #[test]
    fn issue_269_la_barra_plegada_cuenta_como_carril() {
        // 1700 - 250 - 380 - 420 = 650: acoplado. 1600 - 250 - … = 550: cajón,
        // pero con la barra plegada (44 px) vuelve a caber.
        let mut p = panels(1600.0, true, true);
        assert_eq!(history_layout(&p).detail, DetailMode::Drawer);
        p.sidebar = None;
        assert_eq!(history_layout(&p).detail, DetailMode::Docked);
    }

    #[test]
    fn issue_269_rama_tag_pasa_a_chips_por_debajo_de_1366() {
        assert!(history_layout(&panels(1280.0, false, true)).refs_inline);
        assert!(history_layout(&panels(1365.0, false, false)).refs_inline);
        assert!(!history_layout(&panels(1366.0, false, true)).refs_inline);
        assert!(!history_layout(&panels(1920.0, true, true)).refs_inline);
    }

    fn cols() -> ColumnWidths {
        ColumnWidths {
            fixed: 80.0,
            author: Some(120.0),
            date: Some(96.0),
            hash: Some(60.0),
        }
    }

    #[test]
    fn issue_269_con_espacio_se_ven_todas_las_columnas() {
        let all = VisibleMeta {
            author: true,
            date: true,
            hash: true,
        };
        // 80 + 120 + 96 + 60 + 240 = 596.
        assert_eq!(fit_meta_columns(596.0, &cols()), all);
        // Aún sin medir, se respeta la elección del usuario.
        assert_eq!(fit_meta_columns(0.0, &cols()), all);
    }

    #[test]
    fn issue_269_el_mensaje_conserva_240_px_quitando_autor_hash_y_fecha() {
        let v = fit_meta_columns(595.0, &cols());
        assert_eq!((v.author, v.hash, v.date), (false, true, true));
        // 80 + 96 + 60 + 240 = 476.
        let v = fit_meta_columns(475.0, &cols());
        assert_eq!((v.author, v.hash, v.date), (false, false, true));
        // 80 + 96 + 240 = 416.
        let v = fit_meta_columns(415.0, &cols());
        assert_eq!((v.author, v.hash, v.date), (false, false, false));
    }

    #[test]
    fn issue_269_las_columnas_desactivadas_siguen_ocultas() {
        let c = ColumnWidths {
            author: None,
            ..cols()
        };
        let v = fit_meta_columns(2000.0, &c);
        assert!(!v.author && v.date && v.hash);
    }

    #[test]
    fn issue_269_la_cabecera_del_grafo_muestra_icono_o_nada() {
        assert!(graph_header_icon(72.0));
        assert!(graph_header_icon(GRAPH_HEADER_ICON_MIN));
        assert!(!graph_header_icon(20.0));
        assert!(!graph_header_icon(0.0));
    }

    #[test]
    fn issue_269_escape_cierra_el_cajon_solo_fuera_de_dialogos_y_campos() {
        assert!(drawer_escape_closes(
            "Escape",
            false,
            DetailMode::Drawer,
            false
        ));
        // Escribiendo el mensaje del commit o dentro de un diálogo en línea: no se cierra.
        assert!(!drawer_escape_closes(
            "Escape",
            false,
            DetailMode::Drawer,
            true
        ));
        assert!(!drawer_escape_closes(
            "Escape",
            true,
            DetailMode::Drawer,
            false
        ));
        assert!(!drawer_escape_closes(
            "Escape",
            false,
            DetailMode::Docked,
            false
        ));
        assert!(!drawer_escape_closes(
            "Enter",
            false,
            DetailMode::Drawer,
            false
        ));
        for sel in [
            ".overlay",
            "[role=dialog]",
            "input",
            "textarea",
            "select",
            "[contenteditable]",
        ] {
            assert!(DRAWER_ESCAPE_IGNORE.contains(sel), "{sel}");
        }
    }
}
