//! Regla de negocio de los ajustes: un parche parcial se valida y se mezcla con lo guardado.
//!
//! Tema, idioma y modo de pull son enums del contrato: los valores desconocidos se rechazan al deserializar.

use arka_contract::{
    AppSettingsDto, DEFAULT_GH_PATH, MAX_AUTO_FETCH_MINUTES, MAX_AUTO_REFRESH_MINUTES,
    SettingsPatch,
};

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
    if let Some(gh) = patch.gh_path {
        // F-13.1: vaciar el campo vuelve a `gh` del PATH.
        next.gh_path = gh
            .as_deref()
            .map(str::trim)
            .filter(|gh| !gh.is_empty())
            .unwrap_or(DEFAULT_GH_PATH)
            .to_string();
    }
    if let Some(theme) = patch.theme {
        next.theme = theme;
    }
    // F-33.9 (#394): tema del resaltado de sintaxis; ausente conserva el guardado.
    if let Some(theme) = patch.syntax_theme {
        next.syntax_theme = theme;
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
    if let Some(shell) = patch.terminal_shell {
        // F-18.5: vaciar el campo vuelve al shell del sistema ($SHELL / PowerShell).
        next.terminal_shell = normalize_optional(shell);
    }
    if let Some(app) = patch.terminal_app {
        // F-18.4: vaciar el campo vuelve a la detección automática de terminal.
        next.terminal_app = normalize_optional(app);
    }
    if let Some(minutes) = patch.auto_refresh_minutes {
        // F-19.5: 0 desactiva el refresco; se acota para no dejar intervalos absurdos.
        if minutes > MAX_AUTO_REFRESH_MINUTES {
            return fail(
                "settings.invalid-refresh",
                format!(
                    "El refresco automático debe estar entre 0 y {MAX_AUTO_REFRESH_MINUTES} minutos"
                ),
            );
        }
        next.auto_refresh_minutes = minutes;
    }
    if let Some(minutes) = patch.auto_fetch_minutes {
        // F-08.1: 0 desactiva el fetch automático; más de 2 h deja de ser «automático».
        if minutes > MAX_AUTO_FETCH_MINUTES {
            return fail(
                "settings.invalid-auto-fetch",
                format!(
                    "El fetch automático debe estar entre 0 y {MAX_AUTO_FETCH_MINUTES} minutos"
                ),
            );
        }
        next.auto_fetch_minutes = minutes;
    }
    // #169: sin este campo en el patch se conserva el consentimiento guardado.
    if let Some(enabled) = patch.gravatar_enabled {
        next.gravatar_enabled = enabled;
    }
    // #157: los anchos siempre se acotan antes de persistir.
    if let Some(columns) = patch.graph_columns {
        next.graph_columns = columns.sanitized();
    }
    // F-02.5 (#173): preferencias del grafo inmersivo; ausentes, se conservan.
    if let Some(focus) = patch.graph_focus {
        next.graph_focus = focus;
    }
    // F-28: sin el campo se conserva la preferencia guardada.
    if let Some(enabled) = patch.notifications_enabled {
        next.notifications_enabled = enabled;
    }
    // F-31: badges de firma y `GNUPGHOME`; vaciar el campo vuelve al del entorno.
    if let Some(enabled) = patch.signature_badges {
        next.signature_badges = enabled;
    }
    if let Some(home) = patch.gnupg_home {
        next.gnupg_home = normalize_optional(home);
    }
    // F-34.5: sin el campo se conserva la preferencia guardada.
    if let Some(enabled) = patch.check_updates_on_start {
        next.check_updates_on_start = enabled;
    }
    // F-42: sin el campo se conserva el comportamiento al cerrar guardado.
    if let Some(behavior) = patch.close_behavior {
        next.close_behavior = behavior;
    }
    Ok(next)
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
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
    fn f_13_1_la_ruta_de_gh_se_normaliza_y_vaciar_vuelve_al_path() {
        let next = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                gh_path: Some(Some("  /opt/gh/bin/gh  ".into())),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(next.gh_path, "/opt/gh/bin/gh");
        let cleared = apply_patch(
            &next,
            SettingsPatch {
                gh_path: Some(None),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(cleared.gh_path, DEFAULT_GH_PATH);
        let blank = apply_patch(
            &cleared,
            SettingsPatch {
                gh_path: Some(Some("   ".into())),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(blank.gh_path, DEFAULT_GH_PATH);
    }

    #[test]
    fn f_18_5_mezcla_la_configuracion_de_terminal_y_permite_volver_al_valor_por_defecto() {
        let patch = SettingsPatch {
            terminal_shell: Some(Some("  /usr/bin/fish  ".into())),
            terminal_app: Some(Some(" iTerm ".into())),
            ..Default::default()
        };
        let next = apply_patch(&AppSettingsDto::default(), patch).unwrap();
        assert_eq!(next.terminal_shell.as_deref(), Some("/usr/bin/fish"));
        assert_eq!(next.terminal_app.as_deref(), Some("iTerm"));

        let cleared = apply_patch(
            &next,
            SettingsPatch {
                terminal_shell: Some(None),
                terminal_app: Some(Some("   ".into())),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(cleared.terminal_shell, None);
        assert_eq!(cleared.terminal_app, None);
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

    #[test]
    fn f_157_las_columnas_del_historial_se_acotan_y_se_conservan() {
        use arka_contract::GraphColumnsDto;
        let columns = GraphColumnsDto {
            author_width: 10,
            ..Default::default()
        };
        let next = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                graph_columns: Some(columns),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(next.graph_columns.author_width, 48);
        let preserved = apply_patch(
            &next,
            SettingsPatch {
                theme: Some(Theme::Light),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(preserved.graph_columns, next.graph_columns);
    }

    #[test]
    fn f_02_5_los_ajustes_del_grafo_inmersivo_se_guardan_y_se_conservan() {
        use arka_contract::{GraphFocusModeDto, GraphFocusSettingsDto, GraphLayoutModeDto};
        let focus = GraphFocusSettingsDto {
            layout: GraphLayoutModeDto::Topological,
            focus: GraphFocusModeDto::Hide,
            minimap: false,
            ..Default::default()
        };
        let next = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                graph_focus: Some(focus.clone()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(next.graph_focus, focus);
        let preserved = apply_patch(
            &next,
            SettingsPatch {
                theme: Some(Theme::Light),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(preserved.graph_focus, focus);
    }

    #[test]
    fn f_31_badges_de_firma_y_gnupghome_se_mezclan_y_se_conservan() {
        let base = AppSettingsDto::default();
        let off = apply_patch(
            &base,
            SettingsPatch {
                signature_badges: Some(false),
                gnupg_home: Some(Some("  /home/ana/.gnupg-test ".into())),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!off.signature_badges);
        assert_eq!(off.gnupg_home.as_deref(), Some("/home/ana/.gnupg-test"));
        let kept = apply_patch(&off, SettingsPatch::default()).unwrap();
        assert!(!kept.signature_badges);
        assert_eq!(kept.gnupg_home, off.gnupg_home);
        let cleared = apply_patch(
            &off,
            SettingsPatch {
                gnupg_home: Some(Some("   ".into())),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(cleared.gnupg_home, None);
    }

    #[test]
    fn f_28_las_notificaciones_se_desactivan_y_se_conservan() {
        let off = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                notifications_enabled: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!off.notifications_enabled);
        let kept = apply_patch(
            &off,
            SettingsPatch {
                auto_refresh_minutes: Some(5),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            !kept.notifications_enabled,
            "un patch sin el campo no lo toca"
        );
    }

    #[test]
    fn f_169_los_avatares_de_gravatar_vienen_activados_por_defecto_y_se_mezclan() {
        assert!(
            AppSettingsDto::default().gravatar_enabled,
            "una instalación nueva arranca con Gravatar activado"
        );

        let disabled = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                gravatar_enabled: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            !disabled.gravatar_enabled,
            "un false explícito del usuario se conserva"
        );

        let absent = apply_patch(
            &disabled,
            SettingsPatch {
                theme: Some(Theme::Light),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            !absent.gravatar_enabled,
            "un patch sin el campo conserva el ajuste guardado"
        );

        let enabled = apply_patch(
            &absent,
            SettingsPatch {
                gravatar_enabled: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(enabled.gravatar_enabled);
    }

    #[test]
    fn f_19_5_el_refresco_automatico_se_puede_ajustar_y_desactivar() {
        let next = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                auto_refresh_minutes: Some(0),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(next.auto_refresh_minutes, 0, "0 significa «desactivado»");
        let custom = apply_patch(
            &next,
            SettingsPatch {
                auto_refresh_minutes: Some(30),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(custom.auto_refresh_minutes, 30);
        let max = apply_patch(
            &custom,
            SettingsPatch {
                auto_refresh_minutes: Some(MAX_AUTO_REFRESH_MINUTES),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(max.auto_refresh_minutes, MAX_AUTO_REFRESH_MINUTES);
        let e = apply_patch(
            &max,
            SettingsPatch {
                auto_refresh_minutes: Some(MAX_AUTO_REFRESH_MINUTES + 1),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "settings.invalid-refresh");
    }

    #[test]
    fn f_08_1_el_fetch_automatico_se_ajusta_desactiva_y_acota() {
        assert_eq!(AppSettingsDto::default().auto_fetch_minutes, 5);
        let off = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                auto_fetch_minutes: Some(0),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(off.auto_fetch_minutes, 0, "0 significa «desactivado»");
        assert_eq!(
            off.auto_refresh_minutes,
            AppSettingsDto::default().auto_refresh_minutes,
            "no toca el refresco de tarjetas"
        );
        for minutes in [1, 15, MAX_AUTO_FETCH_MINUTES] {
            let next = apply_patch(
                &off,
                SettingsPatch {
                    auto_fetch_minutes: Some(minutes),
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(next.auto_fetch_minutes, minutes);
        }
        let e = apply_patch(
            &off,
            SettingsPatch {
                auto_fetch_minutes: Some(MAX_AUTO_FETCH_MINUTES + 1),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "settings.invalid-auto-fetch");
        let kept = apply_patch(&off, SettingsPatch::default()).unwrap();
        assert_eq!(
            kept.auto_fetch_minutes, 0,
            "sin el campo se conserva lo guardado"
        );
    }

    #[test]
    fn f_34_5_buscar_actualizaciones_al_arrancar_se_activa_y_desactiva() {
        let off = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                check_updates_on_start: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!off.check_updates_on_start);
        let kept = apply_patch(&off, SettingsPatch::default()).unwrap();
        assert!(!kept.check_updates_on_start, "sin el campo se conserva");
        let on = apply_patch(
            &off,
            SettingsPatch {
                check_updates_on_start: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(on.check_updates_on_start);
    }

    #[test]
    fn f_42_el_comportamiento_al_cerrar_se_mezcla_y_se_conserva() {
        use arka_contract::CloseBehavior;
        let quit = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                close_behavior: Some(CloseBehavior::Quit),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(quit.close_behavior, CloseBehavior::Quit);
        let kept = apply_patch(&quit, SettingsPatch::default()).unwrap();
        assert_eq!(
            kept.close_behavior,
            CloseBehavior::Quit,
            "sin el campo se conserva"
        );
    }

    #[test]
    fn f_33_9_el_tema_de_sintaxis_se_mezcla_y_se_conserva() {
        use arka_contract::SyntaxTheme;
        let changed = apply_patch(
            &AppSettingsDto::default(),
            SettingsPatch {
                syntax_theme: Some(SyntaxTheme::Monokai),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(changed.syntax_theme, SyntaxTheme::Monokai);
        let kept = apply_patch(&changed, SettingsPatch::default()).unwrap();
        assert_eq!(kept.syntax_theme, SyntaxTheme::Monokai);
        let follow = apply_patch(
            &changed,
            SettingsPatch {
                syntax_theme: Some(SyntaxTheme::Follow),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(follow.syntax_theme, SyntaxTheme::Follow);
    }
}
