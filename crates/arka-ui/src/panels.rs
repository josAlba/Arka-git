//! Paneles redimensionables (#173): barra lateral de ramas y panel de detalle del commit.
//!
//! Lógica pura del arrastre y de las preferencias guardadas en `localStorage` (son una
//! comodidad por usuario y equipo, no ajustes del repositorio).

/// Barra lateral de ramas.
pub const SIDEBAR: PanelSpec = PanelSpec {
    key: "arka.panel.sidebar",
    min: 180,
    max: 480,
    default: 250,
    invert: false,
};

/// Panel de detalle del commit (a la derecha: arrastrar a la izquierda lo ensancha).
pub const DETAIL: PanelSpec = PanelSpec {
    key: "arka.panel.detail",
    min: 280,
    max: 760,
    default: 420,
    invert: true,
};

/// Panel del asistente IA (a la derecha del repositorio).
pub const ASSISTANT: PanelSpec = PanelSpec {
    key: "arka.panel.assistant",
    min: 300,
    max: 760,
    default: 380,
    invert: true,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelSpec {
    /// Clave de `localStorage` (se le añaden `.width` y `.open`).
    pub key: &'static str,
    pub min: u32,
    pub max: u32,
    pub default: u32,
    /// El separador está en el borde izquierdo del panel.
    pub invert: bool,
}

impl PanelSpec {
    pub fn clamp(&self, w: f64) -> u32 {
        if !w.is_finite() {
            return self.default;
        }
        w.round().clamp(f64::from(self.min), f64::from(self.max)) as u32
    }

    /// Ancho tras arrastrar `delta` px desde `start`.
    pub fn dragged(&self, start: u32, delta: f64) -> u32 {
        let d = if self.invert { -delta } else { delta };
        self.clamp(f64::from(start) + d)
    }

    /// Ancho tras pulsar una flecha (`grow` = ensanchar).
    pub fn stepped(&self, current: u32, grow: bool) -> u32 {
        let step = 16.0;
        self.clamp(f64::from(current) + if grow { step } else { -step })
    }

    /// Ancho guardado; si falta o es inválido, el valor por defecto.
    pub fn parse_width(&self, raw: Option<&str>) -> u32 {
        raw.and_then(|r| r.trim().parse::<f64>().ok())
            .map_or(self.default, |w| self.clamp(w))
    }

    /// Visibilidad guardada; por defecto visible.
    pub fn parse_open(raw: Option<&str>) -> bool {
        raw.map(str::trim) != Some("false")
    }

    pub fn width_key(&self) -> String {
        format!("{}.width", self.key)
    }

    pub fn open_key(&self) -> String {
        format!("{}.open", self.key)
    }
}

/// El historial no debe quitar espacio al chat en ventanas estrechas.
pub fn compact_assistant(width: f64) -> bool {
    width <= 620.0
}

pub const FILE_HISTORY: PanelSpec = PanelSpec {
    key: "arka.panel.file-history",
    min: 216,
    max: 420,
    default: 284,
    invert: false,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_02_5_arrastrar_la_barra_lateral_ensancha_hacia_la_derecha() {
        assert_eq!(SIDEBAR.dragged(250, 40.0), 290);
        assert_eq!(SIDEBAR.dragged(250, -40.0), 210);
    }

    #[test]
    fn f_02_5_el_panel_derecho_se_ensancha_hacia_la_izquierda() {
        assert_eq!(DETAIL.dragged(420, -50.0), 470);
        assert_eq!(DETAIL.dragged(420, 50.0), 370);
    }

    #[test]
    fn f_02_5_los_anchos_respetan_los_limites() {
        assert_eq!(SIDEBAR.dragged(250, 10_000.0), SIDEBAR.max);
        assert_eq!(SIDEBAR.dragged(250, -10_000.0), SIDEBAR.min);
        assert_eq!(DETAIL.clamp(f64::NAN), DETAIL.default);
        assert_eq!(SIDEBAR.stepped(SIDEBAR.max, true), SIDEBAR.max);
        assert_eq!(SIDEBAR.stepped(250, false), 234);
    }

    #[test]
    fn f_02_5_preferencias_guardadas_tolerantes() {
        assert_eq!(SIDEBAR.parse_width(Some("300")), 300);
        assert_eq!(SIDEBAR.parse_width(Some("9999")), SIDEBAR.max);
        assert_eq!(SIDEBAR.parse_width(Some("abc")), SIDEBAR.default);
        assert_eq!(SIDEBAR.parse_width(None), SIDEBAR.default);
        assert!(PanelSpec::parse_open(None));
        assert!(PanelSpec::parse_open(Some("true")));
        assert!(!PanelSpec::parse_open(Some("false")));
        assert_eq!(DETAIL.width_key(), "arka.panel.detail.width");
    }

    #[test]
    fn f_02_5_el_asistente_se_ensancha_hacia_la_izquierda_y_respeta_limites() {
        assert_eq!(ASSISTANT.default, 380);
        assert_eq!(ASSISTANT.dragged(380, -60.0), 440);
        assert_eq!(ASSISTANT.dragged(380, 10_000.0), ASSISTANT.min);
        assert_eq!(ASSISTANT.dragged(380, -10_000.0), ASSISTANT.max);
        assert_eq!(ASSISTANT.width_key(), "arka.panel.assistant.width");
    }
}

#[test]
fn conversation_drawer_and_history_split_fit_small_windows() {
    assert!(compact_assistant(360.0));
    assert!(compact_assistant(520.0));
    assert!(compact_assistant(620.0));
    assert!(!compact_assistant(621.0));
    assert_eq!(FILE_HISTORY.parse_width(None), 284);
    assert_eq!(FILE_HISTORY.dragged(284, -300.0), 216);
    assert_eq!(FILE_HISTORY.stepped(284, true), 300);
    assert_eq!(FILE_HISTORY.parse_width(Some("9999")), 420);
}
