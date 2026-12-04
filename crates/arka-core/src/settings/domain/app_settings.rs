//! Regla de negocio de los ajustes: un parche parcial se valida y se mezcla con lo guardado.
//!
//! Tema, idioma y modo de pull son enums del contrato: los valores desconocidos se rechazan al deserializar.

use arka_contract::{AppSettingsDto, SettingsPatch};

use crate::shared::{AppResult, fail};

pub fn apply_patch(current: &AppSettingsDto, patch: SettingsPatch) -> AppResult<AppSettingsDto> {
    let mut next = current.clone();
    if let Some(git) = patch.git_path {
        let git = git.trim();
        if git.is_empty() {
            return fail("settings.invalid-git", "Indica la ruta de git");
        }
        next.git_path = git.to_string();
    }
    if let Some(theme) = patch.theme {
        next.theme = theme;
    }
    if let Some(language) = patch.language {
        next.language = language;
    }
    if let Some(pull_mode) = patch.pull_mode {
        next.pull_mode = pull_mode;
    }
    if let Some(dir) = patch.worktrees_base_dir {
        // F-16.7: vaciar el campo equivale a volver a la carpeta por defecto (padre del repo).
        next.worktrees_base_dir = dir
            .as_deref()
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
            .map(str::to_string);
    }
    Ok(next)
}

#[cfg(test)]
mod tests {
    use arka_contract::{Language, PullMode, Theme};

    use super::*;

    #[test]
    fn f_14_aplica_solo_los_campos_presentes() {
        let patch = SettingsPatch {
            theme: Some(Theme::Light),
            pull_mode: Some(PullMode::Rebase),
            ..Default::default()
        };
        let next = apply_patch(&AppSettingsDto::default(), patch).unwrap();
        assert_eq!(
            next,
            AppSettingsDto {
                theme: Theme::Light,
                pull_mode: PullMode::Rebase,
                ..Default::default()
            }
        );
    }

    #[test]
    fn f_14_actualiza_idioma_ruta_de_git_y_carpeta_de_worktrees() {
        let patch = SettingsPatch {
            language: Some(Language::En),
            git_path: Some(" /usr/bin/git ".into()),
            worktrees_base_dir: Some(Some("/Volumes/X".into())),
            ..Default::default()
        };
        let next = apply_patch(&AppSettingsDto::default(), patch).unwrap();
        assert_eq!(next.language, Language::En);
        assert_eq!(next.git_path, "/usr/bin/git");
        assert_eq!(next.worktrees_base_dir.as_deref(), Some("/Volumes/X"));
        let cleared = apply_patch(
            &next,
            SettingsPatch {
                worktrees_base_dir: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(cleared.worktrees_base_dir, None);
        let trimmed = apply_patch(
            &next,
            SettingsPatch {
                worktrees_base_dir: Some(Some("  /Volumes/Y  ".into())),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(trimmed.worktrees_base_dir.as_deref(), Some("/Volumes/Y"));
        let blank = apply_patch(
            &trimmed,
            SettingsPatch {
                worktrees_base_dir: Some(Some("   ".into())),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            blank.worktrees_base_dir, None,
            "vaciar el campo vuelve al padre del repositorio"
        );
    }

    #[test]
    fn f_14_rechaza_ruta_de_git_vacia() {
        let e = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                git_path: Some("  ".into()),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "settings.invalid-git");
        assert_eq!(e.message, "Indica la ruta de git");
    }
}
