//! F-12.1: lógica pura del asistente «Conectar un asistente de IA» y de las tarjetas de Ajustes → IA
//! (se prueba en nativo).

use arka_contract::{AiProviderKind, AiSettingsDto};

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
}
