//! Preferencias persistidas del asistente (sin claves: viven en el `SecretStore`).

use std::collections::BTreeMap;

use arka_contract::{AiProviderKind, Language};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettingsState {
    pub active_provider: Option<AiProviderKind>,
    pub models: BTreeMap<AiProviderKind, String>,
    pub language: Language,
    pub conventional_commits: bool,
}

impl Default for AiSettingsState {
    fn default() -> Self {
        Self {
            active_provider: None,
            models: BTreeMap::new(),
            language: Language::Es,
            conventional_commits: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_12_1_valores_por_defecto() {
        let s = AiSettingsState::default();
        assert_eq!(
            (s.active_provider, s.language, s.conventional_commits),
            (None, Language::Es, true)
        );
        assert_eq!(serde_json::from_str::<AiSettingsState>("{}").unwrap(), s);
    }

    #[test]
    fn f_12_1_se_serializa_en_camel_case_con_modelos_por_proveedor() {
        let mut s = AiSettingsState {
            active_provider: Some(AiProviderKind::Openrouter),
            ..Default::default()
        };
        s.models
            .insert(AiProviderKind::Openrouter, "x/model".into());
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(
            json,
            r#"{"activeProvider":"openrouter","models":{"openrouter":"x/model"},"language":"es","conventionalCommits":true}"#
        );
        assert_eq!(serde_json::from_str::<AiSettingsState>(&json).unwrap(), s);
    }
}
