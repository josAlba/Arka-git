//! #286: organización de Ajustes → General y control segmentado del tema.
//!
//! Lógica pura (se prueba en nativo): en qué subsección vive cada ajuste y cómo se mueve la
//! selección del tema con el teclado (patrón `radiogroup` de WAI-ARIA).

use arka_contract::{SettingsPatch, Theme};

/// Subsecciones de Ajustes → General, en el orden en que se pintan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneralGroup {
    Appearance,
    Tools,
    Behavior,
    Privacy,
}

impl GeneralGroup {
    pub const ALL: [Self; 4] = [Self::Appearance, Self::Tools, Self::Behavior, Self::Privacy];

    /// Id estable del encabezado (para `aria-labelledby`).
    pub fn heading_id(self) -> &'static str {
        match self {
            Self::Appearance => "settings-group-appearance",
            Self::Tools => "settings-group-tools",
            Self::Behavior => "settings-group-behavior",
            Self::Privacy => "settings-group-privacy",
        }
    }
}

/// Ajustes de la sección General.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneralSetting {
    Theme,
    SyntaxTheme,
    Language,
    GitPath,
    GhPath,
    WorktreesBase,
    PullMode,
    AutoRefresh,
    AutoFetch,
    Notifications,
    CloseBehavior,
    LaunchAtLogin,
    Updates,
    Gravatar,
}

impl GeneralSetting {
    pub const ALL: [Self; 14] = [
        Self::Theme,
        Self::SyntaxTheme,
        Self::Language,
        Self::GitPath,
        Self::GhPath,
        Self::WorktreesBase,
        Self::PullMode,
        Self::AutoRefresh,
        Self::AutoFetch,
        Self::Notifications,
        Self::CloseBehavior,
        Self::LaunchAtLogin,
        Self::Updates,
        Self::Gravatar,
    ];

    /// Subsección en la que se muestra el ajuste.
    pub fn group(self) -> GeneralGroup {
        match self {
            Self::Theme | Self::SyntaxTheme | Self::Language => GeneralGroup::Appearance,
            Self::GitPath | Self::GhPath | Self::WorktreesBase => GeneralGroup::Tools,
            Self::PullMode
            | Self::AutoRefresh
            | Self::AutoFetch
            | Self::Notifications
            | Self::CloseBehavior
            | Self::LaunchAtLogin
            | Self::Updates => GeneralGroup::Behavior,
            Self::Gravatar => GeneralGroup::Privacy,
        }
    }
}

/// Ajustes de una subsección, en orden de pintado.
pub fn settings_in(group: GeneralGroup) -> Vec<GeneralSetting> {
    GeneralSetting::ALL
        .into_iter()
        .filter(|s| s.group() == group)
        .collect()
}

/// Opciones del control segmentado del tema, en orden visual.
pub const THEMES: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::System];

/// Tema que queda seleccionado al pulsar `key` sobre el control segmentado.
///
/// Flechas (con vuelta al principio/final), `Home` y `End`; cualquier otra tecla no mueve nada.
pub fn theme_for_key(current: &Theme, key: &str) -> Option<Theme> {
    let index = THEMES.iter().position(|t| t == current).unwrap_or(0);
    let last = THEMES.len() - 1;
    let next = match key {
        "ArrowRight" | "ArrowDown" => (index + 1) % THEMES.len(),
        "ArrowLeft" | "ArrowUp" => index.checked_sub(1).unwrap_or(last),
        "Home" => 0,
        "End" => last,
        _ => return None,
    };
    Some(THEMES[next].clone())
}

/// ¿Hay que recargar la sección tras guardar `patch`?
///
/// Un cambio que solo toca el tema no recarga: el control segmentado ya muestra la selección y,
/// si se repintara, el foco del teclado se perdería a mitad de la navegación con flechas.
pub fn reloads_section(patch: &SettingsPatch) -> bool {
    if patch.theme.is_none() && patch.syntax_theme.is_none() {
        return true;
    }
    *patch
        != SettingsPatch {
            theme: patch.theme.clone(),
            syntax_theme: patch.syntax_theme,
            ..Default::default()
        }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_286_theme_only_patch_keeps_the_section_mounted() {
        let theme = SettingsPatch {
            theme: Some(Theme::Light),
            ..Default::default()
        };
        assert!(!reloads_section(&theme));
        let syntax = SettingsPatch {
            syntax_theme: Some(arka_contract::SyntaxTheme::Monokai),
            ..Default::default()
        };
        assert!(!reloads_section(&syntax));
        let language = SettingsPatch {
            language: Some(arka_contract::Language::En),
            ..Default::default()
        };
        assert!(reloads_section(&language));
        let both = SettingsPatch {
            theme: Some(Theme::Dark),
            gravatar_enabled: Some(true),
            ..Default::default()
        };
        assert!(reloads_section(&both));
    }

    #[test]
    fn issue_286_general_has_four_groups_in_order() {
        assert_eq!(
            GeneralGroup::ALL,
            [
                GeneralGroup::Appearance,
                GeneralGroup::Tools,
                GeneralGroup::Behavior,
                GeneralGroup::Privacy
            ]
        );
    }

    #[test]
    fn issue_286_every_group_has_settings_and_each_setting_one_group() {
        for group in GeneralGroup::ALL {
            assert!(!settings_in(group).is_empty(), "{group:?} vacío");
        }
        let total: usize = GeneralGroup::ALL
            .iter()
            .map(|g| settings_in(*g).len())
            .sum();
        assert_eq!(total, GeneralSetting::ALL.len());
    }

    #[test]
    fn issue_286_groups_hold_the_expected_settings() {
        assert_eq!(
            settings_in(GeneralGroup::Appearance),
            [
                GeneralSetting::Theme,
                GeneralSetting::SyntaxTheme,
                GeneralSetting::Language
            ]
        );
        assert_eq!(
            settings_in(GeneralGroup::Tools),
            [
                GeneralSetting::GitPath,
                GeneralSetting::GhPath,
                GeneralSetting::WorktreesBase
            ]
        );
        assert_eq!(
            settings_in(GeneralGroup::Privacy),
            [GeneralSetting::Gravatar]
        );
        assert!(settings_in(GeneralGroup::Behavior).contains(&GeneralSetting::AutoFetch));
    }

    #[test]
    fn issue_286_heading_ids_are_unique() {
        let ids: std::collections::BTreeSet<_> =
            GeneralGroup::ALL.iter().map(|g| g.heading_id()).collect();
        assert_eq!(ids.len(), GeneralGroup::ALL.len());
    }

    #[test]
    fn issue_286_theme_arrows_move_and_wrap() {
        assert_eq!(
            theme_for_key(&Theme::Dark, "ArrowRight"),
            Some(Theme::Light)
        );
        assert_eq!(
            theme_for_key(&Theme::Light, "ArrowDown"),
            Some(Theme::System)
        );
        assert_eq!(
            theme_for_key(&Theme::System, "ArrowRight"),
            Some(Theme::Dark)
        );
        assert_eq!(
            theme_for_key(&Theme::Dark, "ArrowLeft"),
            Some(Theme::System)
        );
        assert_eq!(theme_for_key(&Theme::Light, "ArrowUp"), Some(Theme::Dark));
    }

    #[test]
    fn issue_286_theme_home_end_and_other_keys() {
        assert_eq!(theme_for_key(&Theme::System, "Home"), Some(Theme::Dark));
        assert_eq!(theme_for_key(&Theme::Dark, "End"), Some(Theme::System));
        assert_eq!(theme_for_key(&Theme::Dark, "Enter"), None);
        assert_eq!(theme_for_key(&Theme::Dark, "a"), None);
    }
}
