//! Catálogo de proveedores de IA y configuración validada (F-12.1).

use arka_contract::AiProviderKind;

use crate::shared::{AppResult, fail};

/// Longitud mínima razonable de una clave API.
const MIN_KEY_LEN: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AiProviderInfo {
    pub kind: AiProviderKind,
    pub label: &'static str,
    pub recommended: bool,
    pub default_model: &'static str,
    pub key_url: &'static str,
    pub key_prefix: &'static str,
    pub description: &'static str,
}

pub fn provider_info(kind: AiProviderKind) -> AiProviderInfo {
    match kind {
        AiProviderKind::Openrouter => AiProviderInfo {
            kind,
            label: "OpenRouter",
            recommended: true,
            default_model: "anthropic/claude-opus-5.5",
            key_url: "https://openrouter.ai/keys",
            key_prefix: "sk-or-",
            description: "Una sola clave para cientos de modelos (Claude, GPT, Gemini, Llama…).",
        },
        AiProviderKind::Anthropic => AiProviderInfo {
            kind,
            label: "Anthropic (Claude)",
            recommended: false,
            default_model: "claude-opus-5-5",
            key_url: "https://console.anthropic.com/settings/keys",
            key_prefix: "sk-ant-",
            description: "Modelos Claude directamente desde Anthropic.",
        },
        AiProviderKind::Openai => AiProviderInfo {
            kind,
            label: "OpenAI (GPT)",
            recommended: false,
            default_model: "gpt-5",
            key_url: "https://platform.openai.com/api-keys",
            key_prefix: "sk-",
            description: "Modelos GPT de OpenAI.",
        },
    }
}

/// Todos los proveedores en orden de presentación (OpenRouter primero, recomendado).
pub fn providers() -> impl Iterator<Item = AiProviderInfo> {
    AiProviderKind::ALL.into_iter().map(provider_info)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiProviderConfig {
    pub kind: AiProviderKind,
    pub model: String,
    pub base_url: Option<String>,
}

impl AiProviderConfig {
    pub fn new(kind: AiProviderKind, model: &str, base_url: Option<&str>) -> AppResult<Self> {
        let model = model.trim();
        if model.is_empty() {
            return fail("ai.model-required", "Elige un modelo");
        }
        let base_url = base_url.filter(|u| !u.is_empty());
        if let Some(url) = base_url {
            let rest = url.strip_prefix("https://").unwrap_or_default();
            if rest.is_empty() || rest.chars().any(char::is_whitespace) {
                return fail(
                    "ai.invalid-base-url",
                    "La URL base debe empezar por https://",
                );
            }
        }
        Ok(Self {
            kind,
            model: model.to_string(),
            base_url: base_url.map(str::to_string),
        })
    }

    /// Comprobación de forma (no de validez): longitud, sin espacios y prefijo del proveedor.
    pub fn looks_like_api_key(kind: AiProviderKind, key: &str) -> bool {
        let k = key.trim();
        k.chars().count() >= MIN_KEY_LEN
            && !k.chars().any(char::is_whitespace)
            && k.starts_with(provider_info(kind).key_prefix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use AiProviderKind::*;

    #[test]
    fn f_12_1_openrouter_es_el_proveedor_recomendado_y_esta_disponible() {
        let or = provider_info(Openrouter);
        assert!(or.recommended);
        assert_eq!(or.default_model, "anthropic/claude-opus-5.5");
        assert_eq!(
            (or.key_prefix, or.key_url),
            ("sk-or-", "https://openrouter.ai/keys")
        );
        assert_eq!(
            or.description,
            "Una sola clave para cientos de modelos (Claude, GPT, Gemini, Llama…)."
        );
        let an = provider_info(Anthropic);
        assert_eq!(
            (an.label, an.default_model, an.key_prefix),
            ("Anthropic (Claude)", "claude-opus-5-5", "sk-ant-")
        );
        assert_eq!(an.key_url, "https://console.anthropic.com/settings/keys");
        let oa = provider_info(Openai);
        assert_eq!(
            (oa.label, oa.default_model, oa.key_prefix),
            ("OpenAI (GPT)", "gpt-5", "sk-")
        );
        assert_eq!(oa.key_url, "https://platform.openai.com/api-keys");
        assert_eq!(providers().filter(|p| p.recommended).count(), 1);
        assert_eq!(
            providers().map(|p| p.kind).collect::<Vec<_>>(),
            [Openrouter, Anthropic, Openai]
        );
    }

    #[test]
    fn f_12_1_requiere_modelo() {
        assert_eq!(
            AiProviderConfig::new(Openrouter, " ", None)
                .unwrap_err()
                .code,
            "ai.model-required"
        );
        assert_eq!(
            AiProviderConfig::new(Openrouter, " m ", None)
                .unwrap()
                .model,
            "m"
        );
    }

    #[test]
    fn f_12_1_rechaza_proveedor_desconocido() {
        // El tipo lo impide en el dominio; en el IPC lo rechaza la deserialización.
        assert!(serde_json::from_str::<AiProviderKind>("\"nope\"").is_err());
    }

    #[test]
    fn f_12_1_base_url_opcional_solo_https() {
        assert_eq!(
            AiProviderConfig::new(Openai, "m", Some("http://x.com"))
                .unwrap_err()
                .code,
            "ai.invalid-base-url"
        );
        assert_eq!(
            AiProviderConfig::new(Openai, "m", Some("https://x.com/v1"))
                .unwrap()
                .base_url
                .as_deref(),
            Some("https://x.com/v1")
        );
        assert!(AiProviderConfig::new(Openai, "m", Some("https://")).is_err());
        assert_eq!(
            AiProviderConfig::new(Openai, "m", Some(""))
                .unwrap()
                .base_url,
            None
        );
    }

    #[test]
    fn f_12_1_valida_formato_basico_de_la_clave_por_proveedor() {
        assert!(AiProviderConfig::looks_like_api_key(
            Openrouter,
            "sk-or-v1-abc123456789"
        ));
        assert!(AiProviderConfig::looks_like_api_key(
            Anthropic,
            "sk-ant-abc123456789"
        ));
        assert!(!AiProviderConfig::looks_like_api_key(Openai, "hola"));
        assert!(!AiProviderConfig::looks_like_api_key(
            Anthropic,
            "sk-or-v1-abc123456789"
        ));
        assert!(!AiProviderConfig::looks_like_api_key(
            Openai,
            "sk-abc 123456789012"
        ));
    }
}
