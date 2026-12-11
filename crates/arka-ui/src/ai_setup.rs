//! F-12.1: lógica pura del asistente «Conectar un asistente de IA» y de las tarjetas de Ajustes → IA
//! (se prueba en nativo).

use arka_contract::{AiModelDto, AiProviderKind, AiSettingsDto};

/// Paso del asistente en el que se pide la clave.
pub const STEP_KEY: usize = 1;

/// Estado inicial del asistente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WizardStart {
    pub kind: AiProviderKind,
    pub step: usize,
    /// Si al guardar el proveedor pasa a ser el activo.
    pub activate: bool,
}

/// Abre el asistente para conectar (`edit = None`) o para editar un proveedor concreto.
///
/// Al editar se salta la elección de proveedor y se va a la clave: con la clave ya guardada «Siguiente»
/// la conserva y lleva al modelo. Editar un proveedor que no es el activo no lo activa.
pub fn wizard_start(settings: &AiSettingsDto, edit: Option<AiProviderKind>) -> WizardStart {
    match edit {
        Some(kind) => WizardStart {
            kind,
            step: STEP_KEY,
            activate: settings.active_provider.is_none_or(|a| a == kind),
        },
        None => WizardStart {
            kind: settings
                .active_provider
                .unwrap_or(AiProviderKind::Openrouter),
            step: 0,
            activate: true,
        },
    }
}

/// Acciones de la tarjeta de un proveedor en Ajustes → IA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardActions {
    /// Tiene clave: se edita (si no, se conecta).
    pub configured: bool,
    /// Configurado y no activo: se puede activar.
    pub can_activate: bool,
    /// Configurado: se puede quitar la clave (con confirmación).
    pub can_remove_key: bool,
}

pub fn card_actions(settings: &AiSettingsDto, kind: AiProviderKind) -> CardActions {
    let configured = settings
        .providers
        .iter()
        .any(|p| p.kind == kind && p.configured);
    CardActions {
        configured,
        can_activate: configured && settings.active_provider != Some(kind),
        can_remove_key: configured,
    }
}

/// Proveedor que se puede elegir en el selector rápido de modelo (tiene clave).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwitchableProvider {
    pub kind: AiProviderKind,
    pub label: String,
    /// Modelo configurado (o el de serie).
    pub model: String,
    pub active: bool,
}

/// Proveedores con clave, en el orden de Ajustes, con su modelo actual.
pub fn switchable_providers(settings: &AiSettingsDto) -> Vec<SwitchableProvider> {
    settings
        .providers
        .iter()
        .filter(|p| p.configured)
        .map(|p| SwitchableProvider {
            kind: p.kind,
            label: p.label.clone(),
            model: p.model.clone().unwrap_or_else(|| p.default_model.clone()),
            active: settings.active_provider == Some(p.kind),
        })
        .collect()
}

/// Máximo de modelos que se pintan a la vez (OpenRouter tiene cientos).
const MAX_MODELS_SHOWN: usize = 200;

/// Modelos que casan con todas las palabras de `query` (id o nombre, sin mayúsculas), con el actual
/// primero.
pub fn filter_models(models: &[AiModelDto], query: &str, current: &str) -> Vec<AiModelDto> {
    let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut out: Vec<AiModelDto> = models
        .iter()
        .filter(|m| {
            let hay = format!("{} {}", m.id, m.name).to_lowercase();
            terms.iter().all(|t| hay.contains(t))
        })
        .cloned()
        .collect();
    if let Some(i) = out.iter().position(|m| m.id == current) {
        let m = out.remove(i);
        out.insert(0, m);
    }
    out.truncate(MAX_MODELS_SHOWN);
    out
}

/// Id escrito a mano que se puede usar tal cual (no está en la lista y parece un id, sin espacios).
pub fn custom_model(models: &[AiModelDto], query: &str) -> Option<String> {
    let id = query.trim();
    (!id.is_empty() && !id.contains(char::is_whitespace) && !models.iter().any(|m| m.id == id))
        .then(|| id.to_string())
}

/// Modelo gratuito de OpenRouter (`openrouter/free` o sufijo `:free`).
pub fn is_free_model(id: &str) -> bool {
    id == "openrouter/free" || id.ends_with(":free")
}

/// Dónde se pinta el popover del selector (posición fija, en píxeles de la ventana).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PopPlacement {
    pub left: f64,
    /// Abierto hacia abajo: distancia desde arriba.
    pub top: Option<f64>,
    /// Abierto hacia arriba: distancia desde abajo.
    pub bottom: Option<f64>,
    pub max_height: f64,
}

const POP_WIDTH: f64 = 380.0;
const POP_MARGIN: f64 = 16.0;
const POP_GAP: f64 = 6.0;
/// Alto mínimo cómodo; si no cabe debajo y arriba hay más sitio, se abre hacia arriba.
const POP_MIN_HEIGHT: f64 = 320.0;

/// Coloca el popover junto al chip (`left`, `top`, `bottom` del chip) sin salirse de la ventana `(w, h)`.
/// Es `position: fixed` para que no lo recorte el cuerpo con scroll de un diálogo o panel.
pub fn switcher_placement(anchor: (f64, f64, f64), viewport: (f64, f64)) -> PopPlacement {
    let (left, top, bottom) = anchor;
    let (w, h) = viewport;
    let left = left.min(w - POP_WIDTH - POP_MARGIN).max(POP_MARGIN);
    let below = h - bottom - POP_GAP - POP_MARGIN;
    let above = top - POP_GAP - POP_MARGIN;
    if below < POP_MIN_HEIGHT && above > below {
        PopPlacement {
            left,
            top: None,
            bottom: Some(h - top + POP_GAP),
            max_height: above,
        }
    } else {
        PopPlacement {
            left,
            top: Some(bottom + POP_GAP),
            bottom: None,
            max_height: below,
        }
    }
}

/// #222: «Proveedor · modelo» del proveedor activo para la cabecera del chat (`None` si no hay ninguno listo).
pub fn active_provider_label(settings: &AiSettingsDto) -> Option<String> {
    let kind = settings.active_provider?;
    let p = settings
        .providers
        .iter()
        .find(|p| p.kind == kind && p.configured)?;
    let model = p.model.as_deref().unwrap_or(&p.default_model);
    Some(format!("{} · {model}", p.label))
}

#[cfg(test)]
mod tests {
    use arka_contract::{AiProviderInfoDto, Language};

    use super::*;

    fn provider(kind: AiProviderKind, configured: bool) -> AiProviderInfoDto {
        AiProviderInfoDto {
            kind,
            label: format!("{kind:?}"),
            recommended: false,
            default_model: "d".into(),
            key_url: String::new(),
            key_prefix: String::new(),
            description: String::new(),
            configured,
            model: configured.then(|| "openrouter/free".into()),
        }
    }

    fn settings(active: Option<AiProviderKind>, configured: &[AiProviderKind]) -> AiSettingsDto {
        AiSettingsDto {
            active_provider: active,
            providers: [
                AiProviderKind::Openrouter,
                AiProviderKind::Anthropic,
                AiProviderKind::Openai,
            ]
            .into_iter()
            .map(|k| provider(k, configured.contains(&k)))
            .collect(),
            language: Language::Es,
            conventional_commits: true,
        }
    }

    #[test]
    fn f_12_1_conectar_empieza_en_el_proveedor_activo_o_en_openrouter() {
        let none = settings(None, &[]);
        assert_eq!(
            wizard_start(&none, None),
            WizardStart {
                kind: AiProviderKind::Openrouter,
                step: 0,
                activate: true
            }
        );
        let s = settings(Some(AiProviderKind::Openai), &[AiProviderKind::Openai]);
        assert_eq!(wizard_start(&s, None).kind, AiProviderKind::Openai);
    }

    #[test]
    fn f_12_1_editar_va_a_la_clave_del_proveedor_y_mantiene_el_activo() {
        let s = settings(
            Some(AiProviderKind::Openrouter),
            &[AiProviderKind::Openrouter, AiProviderKind::Anthropic],
        );
        assert_eq!(
            wizard_start(&s, Some(AiProviderKind::Openrouter)),
            WizardStart {
                kind: AiProviderKind::Openrouter,
                step: STEP_KEY,
                activate: true
            }
        );
        // editar el que no es el activo no lo activa
        assert_eq!(
            wizard_start(&s, Some(AiProviderKind::Anthropic)),
            WizardStart {
                kind: AiProviderKind::Anthropic,
                step: STEP_KEY,
                activate: false
            }
        );
        // sin activo, el que se edita pasa a serlo
        let s = settings(None, &[AiProviderKind::Openai]);
        assert!(wizard_start(&s, Some(AiProviderKind::Openai)).activate);
    }

    #[test]
    fn f_12_7_cabecera_del_chat_con_proveedor_y_modelo_activos() {
        let s = settings(
            Some(AiProviderKind::Openrouter),
            &[AiProviderKind::Openrouter],
        );
        assert_eq!(
            active_provider_label(&s).as_deref(),
            Some("Openrouter · openrouter/free")
        );
        assert_eq!(active_provider_label(&settings(None, &[])), None);
        // activo pero sin clave: no se presume que esté listo
        let s = settings(Some(AiProviderKind::Openai), &[]);
        assert_eq!(active_provider_label(&s), None);
    }

    #[test]
    fn f_12_1_acciones_de_la_tarjeta_segun_clave_y_activo() {
        let s = settings(
            Some(AiProviderKind::Openrouter),
            &[AiProviderKind::Openrouter, AiProviderKind::Openai],
        );
        assert_eq!(
            card_actions(&s, AiProviderKind::Openrouter),
            CardActions {
                configured: true,
                can_activate: false,
                can_remove_key: true
            }
        );
        assert_eq!(
            card_actions(&s, AiProviderKind::Openai),
            CardActions {
                configured: true,
                can_activate: true,
                can_remove_key: true
            }
        );
        assert_eq!(
            card_actions(&s, AiProviderKind::Anthropic),
            CardActions {
                configured: false,
                can_activate: false,
                can_remove_key: false
            }
        );
    }

    // ── Selector rápido de modelo (mejoras, asistente…) ──

    fn model(id: &str, name: &str) -> AiModelDto {
        AiModelDto {
            id: id.into(),
            name: name.into(),
            context_length: None,
        }
    }

    #[test]
    fn f_12_selector_lista_solo_proveedores_con_clave_y_su_modelo() {
        let mut s = settings(
            Some(AiProviderKind::Anthropic),
            &[AiProviderKind::Openrouter, AiProviderKind::Anthropic],
        );
        s.providers[1].model = None;
        let list = switchable_providers(&s);
        assert_eq!(
            list,
            vec![
                SwitchableProvider {
                    kind: AiProviderKind::Openrouter,
                    label: "Openrouter".into(),
                    model: "openrouter/free".into(),
                    active: false,
                },
                SwitchableProvider {
                    kind: AiProviderKind::Anthropic,
                    label: "Anthropic".into(),
                    model: "d".into(),
                    active: true,
                },
            ]
        );
        assert!(switchable_providers(&settings(None, &[])).is_empty());
    }

    #[test]
    fn f_12_selector_filtra_por_id_o_nombre_con_el_actual_primero() {
        let models = vec![
            model("openai/gpt-5", "GPT-5"),
            model("openrouter/free", "Free router"),
            model("google/gemma-3-27b-it:free", "Gemma 3 (free)"),
        ];
        let ids = |v: Vec<AiModelDto>| v.into_iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(
            ids(filter_models(&models, "", "openrouter/free")),
            vec![
                "openrouter/free",
                "openai/gpt-5",
                "google/gemma-3-27b-it:free"
            ]
        );
        assert_eq!(
            ids(filter_models(&models, "  FREE ", "openai/gpt-5")),
            vec!["openrouter/free", "google/gemma-3-27b-it:free"]
        );
        assert_eq!(
            ids(filter_models(&models, "gpt 5", "")),
            vec!["openai/gpt-5"]
        );
        assert!(filter_models(&models, "nada", "").is_empty());
    }

    #[test]
    fn f_12_selector_permite_un_id_escrito_a_mano_si_no_esta_en_la_lista() {
        let models = vec![model("openrouter/free", "Free router")];
        assert_eq!(
            custom_model(&models, "  mi/modelo  ").as_deref(),
            Some("mi/modelo")
        );
        assert_eq!(custom_model(&models, "openrouter/free"), None);
        assert_eq!(custom_model(&models, "   "), None);
        // Con espacios no es un id de modelo: es una búsqueda.
        assert_eq!(custom_model(&models, "gpt 5"), None);
    }

    #[test]
    fn f_12_selector_marca_los_modelos_gratuitos() {
        assert!(is_free_model("openrouter/free"));
        assert!(is_free_model("google/gemma-3-27b-it:free"));
        assert!(!is_free_model("openai/gpt-5"));
    }

    #[test]
    fn f_12_selector_se_coloca_dentro_de_la_ventana() {
        // Debajo del chip, alineado a su izquierda.
        let p = switcher_placement((100.0, 200.0, 230.0), (1440.0, 900.0));
        assert_eq!(
            p,
            PopPlacement {
                left: 100.0,
                top: Some(236.0),
                bottom: None,
                max_height: 648.0
            }
        );
        // Pegado al borde derecho: se desplaza para no salirse (380 de ancho + 16 de margen).
        let p = switcher_placement((1300.0, 200.0, 230.0), (1440.0, 900.0));
        assert_eq!(p.left, 1440.0 - 380.0 - 16.0);
        // Sin sitio debajo: se abre hacia arriba.
        let p = switcher_placement((100.0, 760.0, 790.0), (1440.0, 900.0));
        assert_eq!(
            p,
            PopPlacement {
                left: 100.0,
                top: None,
                bottom: Some(146.0),
                max_height: 738.0
            }
        );
        // Ventana estrecha: nunca a la izquierda del margen.
        assert_eq!(
            switcher_placement((5.0, 10.0, 40.0), (300.0, 900.0)).left,
            16.0
        );
    }
}
