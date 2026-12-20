use arka_contract::{
    AiProviderKind, AiSettings, ApplyProfile, CloseBehavior, ConfigureProvider,
    DEFAULT_AUTO_FETCH_MINUTES, DeleteProfile, DeleteRule, GetSettings, GlobalIdentityDto,
    IdentityProfileDto, Language, ListProfiles, PickDirectory, ProfileRuleDto, PullMode,
    RemoveProviderKey, RuleKind, SaveProfile, SaveRule, SetGlobalProfile, SetLaunchAtLogin,
    SettingsPatch, SigningFormat, SyncGlobalIdentity, SystemEnvironment, Theme, TrustedKeyDto,
    UpdateAiPreferences, UpdateSettings, VcTrustedKeys,
};
use leptos::prelude::*;

use super::git_config::GitConfigSection;
use super::integrations::IntegrationsSection;
use super::ssh_keys::SshKeysSection;
use super::updates_card::UpdatesCard;
use crate::ai_setup::card_actions;
use crate::autofetch::AUTO_FETCH_OPTIONS;
use crate::components::syntax_theme::{SyntaxPreview, SyntaxThemeSelect};
use crate::components::ui::{Avatar, Callout, ConfirmDanger, Dialog, Field, Toggle, ViewHeader};
use crate::format::{email_looks_valid, lane_color};
use crate::i18n::{set_language, t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::settings_layout::{
    GeneralGroup, GeneralSetting, THEMES, reloads_section, settings_in, theme_for_key,
};
use crate::store::{Active, Store, ToastKind};
use crate::util::{apply_syntax_theme, apply_theme, spawn, use_async};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    General,
    Terminal,
    Ai,
    Profiles,
    Integrations,
    SshKeys,
    /// F-39: configuración de git y herramientas externas.
    GitConfig,
    Signatures,
    /// F-43: software de terceros (git, gh, engram).
    ThirdParty,
    /// F-25.5: operaciones avanzadas (limpieza del reflog).
    Advanced,
}

#[component]
fn General() -> impl IntoView {
    let store = Store::get();
    let data = use_async(|| call(GetSettings));
    let env = use_async(|| call(SystemEnvironment));
    // F-42.2: ¿hay bandeja del sistema? (sin ella, «segundo plano» cae a «salir»).
    let tray = RwSignal::new(None::<bool>);
    spawn(async move {
        let info = crate::components::background::background_info().await;
        tray.try_set(Some(info.tray_available));
    });
    let update = move |patch: SettingsPatch| {
        spawn(async move {
            let theme = patch.theme.clone();
            let language = patch.language;
            let auto_fetch = patch.auto_fetch_minutes;
            // #286: el tema no recarga la sección (el control segmentado conserva el foco).
            let reload = reloads_section(&patch);
            match call(UpdateSettings { patch }).await {
                Ok(()) => {
                    // F-08.1: el temporizador del repositorio se rearma con el nuevo intervalo.
                    if let Some(minutes) = auto_fetch {
                        store.auto_fetch_minutes.set(minutes);
                    }
                    if let Some(t) = theme {
                        apply_theme(&t);
                        if let Some(st) = store.syntax_theme.try_get_untracked() {
                            apply_syntax_theme(&st);
                        }
                        crate::terminal::refresh_theme();
                    }
                    // F-14: el idioma cambia al instante, sin recargar la aplicación.
                    if let Some(language) = language {
                        set_language(language);
                    }
                    if reload {
                        data.reload();
                    }
                }
                Err(e) => {
                    store.report(&e, &t("common.error"));
                    data.reload();
                }
            }
        });
    };
    move || {
        let d = data.data.get()?;
        let close_behavior = d.close_behavior;
        // #286: cada ajuste se pinta en su subsección (ver `settings_layout`).
        let row = |setting: GeneralSetting| -> AnyView {
            match setting {
                GeneralSetting::Theme => {
                    let theme = d.theme.clone();
                    view! {
                        <Field label=move || t("settings.theme")>
                            <ThemeSegmented
                                initial=theme
                                on_change=move |theme| update(SettingsPatch { theme: Some(theme), ..Default::default() })
                            />
                        </Field>
                    }
                    .into_any()
                }
                GeneralSetting::SyntaxTheme => {
                    let store = Store::get();
                    let theme = store.syntax_theme;
                    view! {
                        <Field
                            label=move || t("settings.syntax_theme")
                            help=move || t("settings.syntax_theme_help")
                        >
                            <div class="syntax-theme-field">
                                <SyntaxThemeSelect />
                                <SyntaxPreview theme=Signal::derive(move || theme.get()) />
                            </div>
                        </Field>
                    }
                    .into_any()
                }
                GeneralSetting::Language => {
                    let language = d.language;
                    view! {
                        <Field
                            label=move || t("settings.language")
                            help=move || t("settings.language_help")
                        >
                            <select
                                class="select"
                                aria-label=move || t("settings.language")
                                on:change=move |e| {
                                    let language = if event_target_value(&e) == "en" { Language::En } else { Language::Es };
                                    update(SettingsPatch { language: Some(language), ..Default::default() });
                                }
                            >
                                <option value="es" selected=language == Language::Es>"Español"</option>
                                <option value="en" selected=language == Language::En>"English"</option>
                            </select>
                        </Field>
                    }
                    .into_any()
                }
                GeneralSetting::GitPath => {
                    let git_path = d.git_path.clone();
                    view! {
                        <Field
                            label=move || t("settings.git_path")
                            help=move || {
                                env.data
                                    .with(|e| e.as_ref().and_then(|e| e.git_version.clone()))
                                    .map_or_else(|| t("settings.git_missing"), |v| tf("settings.git_detected", &[("version", v)]))
                            }
                            error=Signal::derive(move || {
                                env.data
                                    .with(|e| e.as_ref().is_some_and(|e| e.git_version.is_none()))
                                    .then(|| t("settings.git_missing_help"))
                            })
                        >
                            <input
                                class="input mono"
                                aria-label=move || t("settings.git_path")
                                value=git_path.clone()
                                on:blur=move |e| {
                                    let v = event_target_value(&e);
                                    if v != git_path {
                                        update(SettingsPatch { git_path: Some(v), ..Default::default() });
                                    }
                                }
                            />
                        </Field>
                    }
                    .into_any()
                }
                GeneralSetting::GhPath => {
                    let gh_path = d.gh_path.clone();
                    view! {
                        <Field
                            label=move || t("settings.gh_path")
                            help=move || {
                                env.data
                                    .with(|e| e.as_ref().and_then(|e| e.gh_version.clone()))
                                    .map_or_else(
                                        || t("settings.gh_missing"),
                                        |v| tf("settings.gh_detected", &[("version", v)]),
                                    )
                            }
                        >
                            <input
                                class="input mono"
                                aria-label=move || t("settings.gh_path")
                                value=gh_path.clone()
                                placeholder="gh"
                                on:blur=move |e| {
                                    let v = event_target_value(&e);
                                    if v != gh_path {
                                        update(SettingsPatch {
                                            gh_path: Some((!v.trim().is_empty()).then_some(v)),
                                            ..Default::default()
                                        });
                                    }
                                }
                            />
                        </Field>
                        <Callout>
                            "GitHub CLI (" <code>"gh"</code> "): "
                            {move || {
                                env.data
                                    .with(|e| {
                                        let gh = match e.as_ref().and_then(|e| e.gh_version.clone()) {
                                            Some(v) => tf("settings.gh_status_installed", &[("version", v)]),
                                            None => t("settings.gh_status_missing"),
                                        };
                                        let app = e.as_ref().map(|e| e.app_version.clone()).unwrap_or_default();
                                        format!("{gh} · Arka {app}")
                                    })
                            }}
                        </Callout>
                    }
                    .into_any()
                }
                GeneralSetting::WorktreesBase => {
                    let worktrees_base = d.worktrees_base_dir.clone().unwrap_or_default();
                    view! {
                        <Field
                            label=move || t("settings.worktrees_base")
                            help=move || t("settings.worktrees_base_help")
                        >
                            <div class="row">
                                <input
                                    class="input mono"
                                    aria-label=move || t("settings.worktrees_base")
                                    value=worktrees_base.clone()
                                    placeholder=move || t("settings.worktrees_base_placeholder")
                                    on:blur=move |e| {
                                        let v = event_target_value(&e);
                                        update(SettingsPatch {
                                            worktrees_base_dir: Some((!v.trim().is_empty()).then_some(v)),
                                            ..Default::default()
                                        });
                                    }
                                />
                                <button
                                    class="btn"
                                    on:click=move |_| {
                                        spawn(async move {
                                            if let Ok(Some(dir)) = call(PickDirectory {
                                                title: Some(t("settings.worktrees_base_pick")),
                                            })
                                            .await
                                            {
                                                update(SettingsPatch {
                                                    worktrees_base_dir: Some(Some(dir)),
                                                    ..Default::default()
                                                });
                                            }
                                        });
                                    }
                                >
                                    <Icon name="folder" />
                                    {move || t("settings.pick_folder")}
                                </button>
                                <button
                                    class="btn ghost"
                                    disabled=move || worktrees_base.is_empty()
                                    on:click=move |_| {
                                        update(SettingsPatch {
                                            worktrees_base_dir: Some(None),
                                            ..Default::default()
                                        });
                                    }
                                >
                                    {move || t("common.remove")}
                                </button>
                            </div>
                        </Field>
                    }
                    .into_any()
                }
                GeneralSetting::PullMode => {
                    let pull = d.pull_mode;
                    view! {
                        <Field label=move || t("settings.pull_mode")>
                            <select
                                class="select"
                                aria-label=move || t("settings.pull_mode")
                                on:change=move |e| {
                                    let m = if event_target_value(&e) == "rebase" { PullMode::Rebase } else { PullMode::Merge };
                                    update(SettingsPatch { pull_mode: Some(m), ..Default::default() });
                                }
                            >
                                <option value="merge" selected=pull == PullMode::Merge>{move || t("settings.pull_merge")}</option>
                                <option value="rebase" selected=pull == PullMode::Rebase>{move || t("settings.pull_rebase")}</option>
                            </select>
                        </Field>
                    }
                    .into_any()
                }
                GeneralSetting::AutoRefresh => {
                    let current = d.auto_refresh_minutes;
                    view! {
                        <Field
                            label=move || t("settings.auto_refresh")
                            help=move || t("settings.auto_refresh_help")
                        >
                            <select
                                class="select"
                                aria-label=move || t("settings.auto_refresh")
                                on:change=move |e| {
                                    let minutes = event_target_value(&e).parse::<u32>().unwrap_or(10);
                                    update(SettingsPatch {
                                        auto_refresh_minutes: Some(minutes),
                                        ..Default::default()
                                    });
                                }
                            >
                                {[0u32, 1, 5, 10, 15, 30, 60]
                                    .into_iter()
                                    .map(|m| {
                                        view! {
                                            <option value=m.to_string() selected=current == m>
                                                {if m == 0 { t("settings.auto_refresh_off") } else { tf("settings.auto_refresh_every", &[("n", m.to_string())]) }}
                                            </option>
                                        }
                                    })
                                    .collect_view()}
                            </select>
                        </Field>
                    }
                    .into_any()
                }
                GeneralSetting::AutoFetch => {
                    let current = d.auto_fetch_minutes;
                    view! {
                        <Field
                            label=move || t("settings.auto_fetch")
                            help=move || t("settings.auto_fetch_help")
                        >
                            <select
                                class="select"
                                aria-label=move || t("settings.auto_fetch")
                                on:change=move |e| {
                                    let minutes = event_target_value(&e)
                                        .parse::<u32>()
                                        .unwrap_or(DEFAULT_AUTO_FETCH_MINUTES);
                                    update(SettingsPatch {
                                        auto_fetch_minutes: Some(minutes),
                                        ..Default::default()
                                    });
                                }
                            >
                                {AUTO_FETCH_OPTIONS
                                    .into_iter()
                                    .map(|m| {
                                        view! {
                                            <option value=m.to_string() selected=current == m>
                                                {if m == 0 { t("settings.auto_refresh_off") } else { tf("settings.auto_refresh_every", &[("n", m.to_string())]) }}
                                            </option>
                                        }
                                    })
                                    .collect_view()}
                            </select>
                        </Field>
                    }
                    .into_any()
                }
                GeneralSetting::Notifications => view! {
                    <div class="settings-toggle">
                        <div class="settings-notifications">
                            <Toggle
                                checked=d.notifications_enabled
                                on_change=move |enabled| {
                                    store.notifications_enabled.set(enabled);
                                    update(SettingsPatch {
                                        notifications_enabled: Some(enabled),
                                        ..Default::default()
                                    });
                                }
                                label=move || t("settings.notifications")
                            />
                        </div>
                        <p class="muted settings-help">{move || t("settings.notifications_help")}</p>
                    </div>
                }
                .into_any(),
                // F-42.1: qué hace el botón de cerrar la ventana.
                GeneralSetting::CloseBehavior => view! {
                    <Field
                        label=move || t("background.close_label")
                        help=move || t("background.close_help")
                    >
                        <select
                            class="select close-behavior-select"
                            aria-label=move || t("background.close_label")
                            on:change=move |e| {
                                let behavior = if event_target_value(&e) == "quit" {
                                    CloseBehavior::Quit
                                } else {
                                    CloseBehavior::Background
                                };
                                update(SettingsPatch {
                                    close_behavior: Some(behavior),
                                    ..Default::default()
                                });
                            }
                        >
                            <option value="background" selected=close_behavior == CloseBehavior::Background>
                                {move || t("background.close_background")}
                            </option>
                            <option value="quit" selected=close_behavior == CloseBehavior::Quit>
                                {move || t("background.close_quit")}
                            </option>
                        </select>
                    </Field>
                    {move || {
                        (close_behavior == CloseBehavior::Background
                            && tray.get().is_some_and(|tray| !tray))
                            .then(|| {
                                view! {
                                    <div class="close-behavior-no-tray">
                                        <Callout kind="warn">{move || t("background.no_tray_setting")}</Callout>
                                    </div>
                                }
                            })
                    }}
                }
                .into_any(),
                // F-42.8: arrancar con el sistema (oculto en la bandeja si la hay).
                GeneralSetting::LaunchAtLogin => view! {
                    <div class="settings-toggle">
                        <div class="launch-at-login">
                            <Toggle
                                checked=d.launch_at_login
                                on_change=move |enabled| {
                                    spawn(async move {
                                        match call(SetLaunchAtLogin { enabled }).await {
                                            Ok(()) => data.reload(),
                                            Err(e) => {
                                                store.report(&e, &t("background.launch_at_login_failed"));
                                                data.reload();
                                            }
                                        }
                                    });
                                }
                                label=move || t("background.launch_at_login")
                            />
                        </div>
                        <p class="muted settings-help">
                            {move || {
                                if tray.get() == Some(false) {
                                    t("background.launch_at_login_no_tray")
                                } else {
                                    t("background.launch_at_login_help")
                                }
                            }}
                        </p>
                    </div>
                }
                .into_any(),
                GeneralSetting::Updates => view! {
                    <UpdatesCard
                        check_on_start=d.check_updates_on_start
                        on_toggle=move |enabled| {
                            update(SettingsPatch {
                                check_updates_on_start: Some(enabled),
                                ..Default::default()
                            });
                        }
                    />
                }
                .into_any(),
                GeneralSetting::Gravatar => view! {
                    <div class="settings-toggle">
                        <Toggle
                            checked=d.gravatar_enabled
                            on_change=move |enabled| {
                                store.set_gravatar_enabled(enabled);
                                update(SettingsPatch {
                                    gravatar_enabled: Some(enabled),
                                    ..Default::default()
                                });
                            }
                            label=move || t("settings.gravatar")
                        />
                        <p class="muted settings-help">{move || t("settings.gravatar_help")}</p>
                    </div>
                }
                .into_any(),
            }
        };
        let groups = GeneralGroup::ALL
            .into_iter()
            .map(|group| {
                let title = move || match group {
                    GeneralGroup::Appearance => t("settings.group_appearance"),
                    GeneralGroup::Tools => t("settings.group_tools"),
                    GeneralGroup::Behavior => t("settings.group_behavior"),
                    GeneralGroup::Privacy => t("settings.group_privacy"),
                };
                view! {
                    <section class="settings-group" aria-labelledby=group.heading_id()>
                        <h3 id=group.heading_id()>{title}</h3>
                        {settings_in(group).into_iter().map(&row).collect_view()}
                        {(group == GeneralGroup::Appearance).then(|| view! { <crate::appearance::VisualSettings /> })}
                    </section>
                }
            })
            .collect_view();
        Some(view! {
            <div class="col settings-general">
                <ViewHeader icon="gear" title=move || t("settings.general") />
                {groups}
            </div>
        })
    }
}

/// #286: tema como control segmentado (`radiogroup`): clic o flechas, `Inicio` y `Fin`.
/// Lleva su propia selección para no perder el foco mientras se guarda el ajuste.
#[component]
fn ThemeSegmented(initial: Theme, #[prop(into)] on_change: Callback<Theme>) -> impl IntoView {
    let selected = RwSignal::new(initial);
    let refs: [NodeRef<leptos::html::Button>; 3] = Default::default();
    let choose = move |theme: Theme| {
        if selected.get_untracked() != theme {
            selected.set(theme.clone());
            on_change.run(theme);
        }
    };
    let options = THEMES
        .into_iter()
        .enumerate()
        .map(|(i, theme)| {
            let node = refs[i];
            let checked = {
                let theme = theme.clone();
                move || selected.with(|s| *s == theme)
            };
            let label = {
                let theme = theme.clone();
                move || match theme {
                    Theme::Dark => t("settings.theme_dark"),
                    Theme::Light => t("settings.theme_light"),
                    Theme::System => t("settings.theme_system"),
                }
            };
            let checked_tab = checked.clone();
            view! {
                <button
                    type="button"
                    role="radio"
                    class="segmented-option"
                    node_ref=node
                    aria-checked=move || if checked() { "true" } else { "false" }
                    tabindex=move || if checked_tab() { "0" } else { "-1" }
                    on:click=move |_| choose(theme.clone())
                    on:keydown=move |e| {
                        let current = selected.get_untracked();
                        if let Some(next) = theme_for_key(&current, &e.key()) {
                            e.prevent_default();
                            let index = THEMES.iter().position(|t| *t == next).unwrap_or(0);
                            choose(next);
                            if let Some(button) = refs[index].get() {
                                let _ = button.focus();
                            }
                        }
                    }
                >
                    {label}
                </button>
            }
        })
        .collect_view();
    view! {
        <div class="segmented settings-theme" role="radiogroup" aria-label=move || t("settings.theme")>
            {options}
        </div>
    }
}

#[component]
fn TerminalSection() -> impl IntoView {
    let store = Store::get();
    let data = use_async(|| call(GetSettings));
    let update = move |patch: SettingsPatch| {
        spawn(async move {
            match call(UpdateSettings { patch }).await {
                Ok(()) => data.reload(),
                Err(e) => store.report(&e, &t("common.error")),
            }
        });
    };
    move || {
        let d = data.data.get()?;
        let shell = d.terminal_shell.clone().unwrap_or_default();
        let app = d.terminal_app.clone().unwrap_or_default();
        Some(view! {
            <div class="col" style="gap: 18px">
                <ViewHeader icon="terminal" title=move || t("settings.terminal") />
                <p class="muted" style="margin: 0">
                    {move || t("settings.terminal_intro")}
                    <kbd>"Ctrl/Cmd+J"</kbd>
                    {move || t("settings.terminal_intro_suffix")} <span class="terminal-prompt inline" role="img" aria-label=move || t("terminal.title")><Icon name="terminal" /></span> {move || t("settings.terminal_button_suffix")}
                </p>
                <Field
                    label=move || t("settings.terminal_shell")
                    help=move || t("settings.terminal_shell_help")
                >
                    <input
                        class="input mono"
                        aria-label=move || t("settings.terminal_shell")
                        value=shell.clone()
                        placeholder="$SHELL / PowerShell"
                        on:blur=move |e| {
                            let value = event_target_value(&e);
                            if value != shell {
                                update(SettingsPatch {
                                    terminal_shell: Some((!value.trim().is_empty()).then_some(value)),
                                    ..Default::default()
                                });
                            }
                        }
                    />
                </Field>
                <Field
                    label=move || t("settings.terminal_app")
                    help=move || t("settings.terminal_app_help")
                >
                    <input
                        class="input mono"
                        aria-label=move || t("settings.terminal_app")
                        value=app.clone()
                        placeholder=move || t("settings.terminal_auto")
                        on:blur=move |e| {
                            let value = event_target_value(&e);
                            if value != app {
                                update(SettingsPatch {
                                    terminal_app: Some((!value.trim().is_empty()).then_some(value)),
                                    ..Default::default()
                                });
                            }
                        }
                    />
                </Field>
                <Callout>
                    {move || t("settings.terminal_note")}
                </Callout>
            </div>
        })
    }
}

/// F-31: fila de solo lectura de una clave de confianza.
fn trusted_key_row(key: TrustedKeyDto) -> impl IntoView {
    let who = if key.user_ids.is_empty() {
        "—".to_string()
    } else {
        key.user_ids.join(", ")
    };
    let meta = [
        key.validity
            .as_deref()
            .map(crate::format::signature_trust_label),
        key.expires.as_deref().map(crate::util::format_date),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    view! {
        <li class="trusted-key">
            <span class="icon"><Icon name="key" /></span>
            <div class="col" style="gap: 2px; min-width: 0">
                <strong class="ellipsis">{who}</strong>
                <span class="mono muted ellipsis">{crate::format::group_fingerprint(&key.id)}</span>
            </div>
            <span class="grow"></span>
            {(!meta.is_empty()).then(|| view! { <span class="muted trusted-key-meta">{meta}</span> })}
        </li>
    }
}

/// F-31: badges de firma, `GNUPGHOME` y claves de confianza conocidas (solo lectura).
#[component]
fn SignaturesSection() -> impl IntoView {
    let store = Store::get();
    let data = use_async(|| call(GetSettings));
    let keys = use_async(move || {
        call(VcTrustedKeys {
            repo: action_repo(store),
        })
    });
    let update = move |patch: SettingsPatch| {
        spawn(async move {
            match call(UpdateSettings { patch }).await {
                Ok(()) => {
                    data.reload();
                    keys.reload();
                }
                Err(e) => store.report(&e, &t("common.error")),
            }
        });
    };
    let key_list = move || {
        if keys.loading.get() && keys.data.with(Option::is_none) {
            return view! {
                <p class="muted" role="status"><span class="spinner"></span> " " {move || t("settings.trusted_keys_loading")}</p>
            }
            .into_any();
        }
        if let Some(e) = keys.error.get() {
            return view! { <p class="side-error" role="alert">{e.message}</p> }.into_any();
        }
        let Some(k) = keys.data.get() else {
            return ().into_any();
        };
        let gpg = if !k.gpg_available {
            view! { <p class="muted">{move || t("settings.gpg_missing")}</p> }.into_any()
        } else if k.gpg_keys.is_empty() {
            view! { <p class="muted">{move || t("settings.gpg_no_keys")}</p> }.into_any()
        } else {
            view! {
                <ul class="trusted-keys">
                    {k.gpg_keys.into_iter().map(trusted_key_row).collect_view()}
                </ul>
            }
            .into_any()
        };
        let ssh = match k.allowed_signers_file.clone() {
            None => {
                view! { <p class="muted">{move || t("settings.ssh_no_allowed")}</p> }.into_any()
            }
            Some(_) if k.ssh_keys.is_empty() => {
                view! { <p class="muted">{move || t("settings.ssh_no_keys")}</p> }.into_any()
            }
            Some(_) => view! {
                <ul class="trusted-keys">
                    {k.ssh_keys.into_iter().map(trusted_key_row).collect_view()}
                </ul>
            }
            .into_any(),
        };
        let home = k.gnupg_home.clone().unwrap_or_default();
        let allowed = k.allowed_signers_file.clone().unwrap_or_default();
        view! {
            <div class="trusted-keys-group">
                <h3>{move || t("settings.gpg_keys")}</h3>
                {(!home.is_empty()).then(|| view! { <p class="muted mono trusted-keys-path">{home}</p> })}
                {gpg}
            </div>
            <div class="trusted-keys-group">
                <h3>{move || t("settings.ssh_keys")}</h3>
                {(!allowed.is_empty()).then(|| view! { <p class="muted mono trusted-keys-path">{allowed}</p> })}
                {ssh}
            </div>
        }
        .into_any()
    };
    move || {
        let d = data.data.get()?;
        let home = d.gnupg_home.clone().unwrap_or_default();
        Some(view! {
            <div class="col settings-signatures" style="gap: 18px">
                <ViewHeader
                    icon="shield-check" title=move || t("settings.signatures")
                    description=Signal::derive(move || Some(t("settings.signatures_intro")))
                />
                <Toggle
                    checked=d.signature_badges
                    on_change=move |enabled| {
                        store.signature_badges.set(enabled);
                        update(SettingsPatch {
                            signature_badges: Some(enabled),
                            ..Default::default()
                        });
                    }
                    label=move || t("settings.signature_badges")
                />
                <p class="muted" style="margin: -10px 0 0">
                    {move || t("settings.signature_badges_help")}
                </p>
                <Field
                    label=move || t("settings.gnupg_home")
                    help=move || t("settings.gnupg_home_help")
                >
                    <input
                        class="input mono"
                        aria-label=move || t("settings.gnupg_home")
                        value=home.clone()
                        placeholder="~/.gnupg"
                        on:blur=move |e| {
                            let value = event_target_value(&e);
                            if value != home {
                                update(SettingsPatch {
                                    gnupg_home: Some((!value.trim().is_empty()).then_some(value)),
                                    ..Default::default()
                                });
                            }
                        }
                    />
                </Field>
                <section class="trusted-keys-section" aria-label=move || t("settings.trusted_keys")>
                    <div class="row">
                        <strong class="grow">{move || t("settings.trusted_keys")}</strong>
                        <button
                            class="btn ghost sm"
                            aria-label=move || t("common.refresh")
                            title=move || t("common.refresh")
                            on:click=move |_| keys.reload()
                        >
                            <Icon name="refresh" />
                        </button>
                    </div>
                    {key_list}
                </section>
                <Callout>{move || t("settings.signatures_note")}</Callout>
            </div>
        })
    }
}

#[component]
fn AiSection() -> impl IntoView {
    let store = Store::get();
    let data = use_async(move || {
        store.ai_wizard_open.track();
        call(AiSettings)
    });
    let prefs = move |language: Option<Language>, conventional: Option<bool>| {
        let Some(d) = data.data.get_untracked() else {
            return;
        };
        let msg = UpdateAiPreferences {
            language: language.unwrap_or(d.language),
            conventional_commits: conventional.unwrap_or(d.conventional_commits),
        };
        spawn(async move {
            if let Err(e) = call(msg).await {
                store.report(&e, &t("common.error"));
            }
            data.reload();
        });
    };
    let removing = RwSignal::new(None::<(AiProviderKind, String)>);
    let activate = move |kind: AiProviderKind, model: String| {
        spawn(async move {
            let r = call(ConfigureProvider {
                kind,
                model,
                api_key: None,
                activate: true,
            })
            .await;
            if let Err(e) = r {
                store.report(&e, &t("common.error"));
            }
            data.reload();
        });
    };
    let dialog = move || {
        removing.get().map(|(kind, label)| {
            view! {
                <RemoveAiKeyDialog
                    kind=kind
                    label=label
                    on_close=move |()| removing.set(None)
                    on_removed=move |()| data.reload()
                />
            }
        })
    };
    let cards = move || {
        let d = data.data.get()?;
        let providers = d
            .providers
            .iter()
            .map(|p| {
                let active = d.active_provider == Some(p.kind);
                let actions = card_actions(&d, p.kind);
                let kind = p.kind;
                let label = p.label.clone();
                let model = p.model.clone().unwrap_or_else(|| p.default_model.clone());
                // Toda la tarjeta abre el asistente con este proveedor; el botón «Editar»/«Conectar» da el
                // acceso por teclado (sin anidar controles interactivos).
                let open = move || store.edit_ai_provider(kind);
                let label_aria = label.clone();
                let label_remove = label.clone();
                let model_activate = model.clone();
                view! {
                    <div class="provider-card clickable" on:click=move |_| open()>
                        <div class="grow">
                            <div class="row">
                                <strong>{p.label.clone()}</strong>
                                {p.recommended.then(|| view! { <span class="badge up">{move || t("settings.ai_recommended")}</span> })}
                                {active.then(|| view! { <span class="badge" style="color: var(--ok)">"● " {move || t("settings.ai_active")}</span> })}
                            </div>
                            <div class="muted">
                                {if p.configured {
                                    tf("settings.ai_model", &[("model", p.model.clone().unwrap_or_else(|| p.default_model.clone()))])
                                } else {
                                    p.description.clone()
                                }}
                            </div>
                        </div>
                        <span class="muted"><Icon name="key" />{if p.configured { format!(" {}", t("settings.ai_key_saved")) } else { format!(" {}", t("settings.ai_not_configured")) }}</span>
                        <div class="row provider-actions" on:click=|e| e.stop_propagation()>
                            {actions.can_activate.then(|| {
                                let model = model_activate.clone();
                                view! {
                                    <button class="btn sm" on:click=move |_| activate(kind, model.clone())>
                                        {move || t("settings.ai_activate")}
                                    </button>
                                }
                            })}
                            <button
                                class="btn sm"
                                aria-label=move || {
                                    let provider = [("provider", label_aria.clone())];
                                    if actions.configured {
                                        tf("settings.ai_edit_aria", &provider)
                                    } else {
                                        tf("settings.ai_connect_aria", &provider)
                                    }
                                }
                                on:click=move |_| open()
                            >
                                {move || if actions.configured { t("settings.ai_edit") } else { t("settings.ai_connect_one") }}
                            </button>
                            {actions.can_remove_key.then(|| {
                                let label = label_remove.clone();
                                view! {
                                    <button class="btn sm danger" on:click=move |_| removing.set(Some((kind, label.clone())))>
                                        {move || t("settings.ai_remove_key")}
                                    </button>
                                }
                            })}
                        </div>
                    </div>
                }
            })
            .collect_view();
        let lang = d.language;
        Some(view! {
            <div class="col" style="gap: 18px">
                <ViewHeader icon="sparkle" title=move || t("settings.ai_title")>
                    <button class="btn ai" on:click=move |_| store.set_ai_wizard(true)>
                        <span class="icon sparkle">
                            <Icon name="sparkle" />
                        </span>
                        {move || format!(" {}", t("settings.ai_connect"))}
                    </button>
                </ViewHeader>
                {providers}
                <Field label=move || t("settings.ai_language")>
                    <select
                        class="select"
                        on:change=move |e| {
                            let l = if event_target_value(&e) == "en" { Language::En } else { Language::Es };
                            prefs(Some(l), None);
                        }
                    >
                        <option value="es" selected=lang == Language::Es>"Español"</option>
                        <option value="en" selected=lang == Language::En>"English"</option>
                    </select>
                </Field>
                <Toggle
                    checked=d.conventional_commits
                    on_change=move |v| prefs(None, Some(v))
                    label=move || t("settings.ai_conventional")
                />
            </div>
        })
    };
    view! {
        {cards}
        {dialog}
    }
}

/// F-12.1: quitar la clave de un proveedor del llavero (acción destructiva → confirmación).
#[component]
fn RemoveAiKeyDialog(
    kind: AiProviderKind,
    label: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_removed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let label = StoredValue::new(label);
    let confirm = move || {
        busy.set(true);
        spawn(async move {
            match call(RemoveProviderKey { kind }).await {
                Ok(()) => {
                    store.success(
                        tf(
                            "settings.ai_key_removed",
                            &[("provider", label.try_get_value().unwrap_or_default())],
                        ),
                        None,
                    );
                    on_removed.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    store.report(&e, &t("common.error"));
                    busy.set(false);
                }
            }
        });
    };
    view! {
        <Dialog
            title=move || t("settings.ai_remove_key_title")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" disabled=move || busy.get() on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn danger" disabled=move || busy.get() on:click=move |_| confirm()>
                        {move || t("settings.ai_remove_key")}
                    </button>
                }
                    .into_any()
            })
        >
            <Callout kind="danger">
                {move || tf("settings.ai_remove_key_warning", &[("provider", label.get_value())])}
            </Callout>
        </Dialog>
    }
}

/// F-20.2: repositorio sobre el que actúan las acciones rápidas de un perfil.
fn action_repo(store: Store) -> Option<String> {
    store.active.with(|active| match active {
        Active::Repo(path) => Some(path.clone()),
        _ => store.open_repos.with(|repos| repos.first().cloned()),
    })
}

fn empty_profile() -> IdentityProfileDto {
    IdentityProfileDto {
        id: String::new(),
        label: String::new(),
        user_name: String::new(),
        email: String::new(),
        signing_key: None,
        signing_format: None,
        sign_by_default: false,
        color: 0,
    }
}

#[component]
fn ProfileEditor(
    initial: IdentityProfileDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_saved: Callback<()>,
) -> impl IntoView {
    let is_new = initial.id.is_empty();
    let p = RwSignal::new(initial);
    let error = RwSignal::new(None::<String>);
    let email_ok = move || p.with(|p| email_looks_valid(&p.email));
    let save = move || {
        let profile = p.get_untracked();
        spawn(async move {
            match call(SaveProfile { profile }).await {
                Ok(_) => {
                    on_saved.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
        });
    };
    let can_save = move || {
        p.with(|p| !p.label.trim().is_empty() && !p.user_name.trim().is_empty()) && email_ok()
    };
    let email_invalid = move || p.with(|p| !p.email.is_empty()) && !email_ok();
    view! {
        <Dialog
            title=move || if is_new { t("settings.profile_new_title") } else { t("settings.profile_edit_title") }
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn primary" disabled=move || !can_save() on:click=move |_| save()>
                        {move || t("common.save")}
                    </button>
                }
                    .into_any()
            })
        >
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            <Field label=move || t("settings.profile_name") help=move || t("settings.profile_name_help")>
                <input
                    class="input"
                    prop:value=move || p.with(|p| p.label.clone())
                    on:input=move |e| p.update(|p| p.label = event_target_value(&e))
                    autofocus
                />
            </Field>
            <Field label=move || t("settings.profile_author")>
                <input
                    class="input"
                    prop:value=move || p.with(|p| p.user_name.clone())
                    on:input=move |e| p.update(|p| p.user_name = event_target_value(&e))
                />
            </Field>
            <Field
                label=move || t("settings.profile_email")
                error=Signal::derive(move || email_invalid().then(|| t("settings.profile_email_invalid")))
            >
                <input
                    class=move || if email_invalid() { "input invalid" } else { "input" }
                    prop:value=move || p.with(|p| p.email.clone())
                    on:input=move |e| p.update(|p| p.email = event_target_value(&e))
                />
            </Field>
            <details>
                <summary class="muted" style="cursor: pointer">
                    {move || t("settings.profile_signing")}
                </summary>
                <div class="col" style="margin-top: 10px">
                    <Field label=move || t("settings.profile_signing_key")>
                        <input
                            class="input mono"
                            prop:value=move || p.with(|p| p.signing_key.clone().unwrap_or_default())
                            on:input=move |e| {
                                let v = event_target_value(&e);
                                p.update(|p| {
                                    p.signing_key = (!v.is_empty()).then_some(v);
                                    p.signing_format.get_or_insert(SigningFormat::Ssh);
                                });
                            }
                        />
                    </Field>
                    <Field label=move || t("settings.profile_format")>
                        <select
                            class="select"
                            on:change=move |e| {
                                let f = if event_target_value(&e) == "gpg" { SigningFormat::Gpg } else { SigningFormat::Ssh };
                                p.update(|p| p.signing_format = Some(f));
                            }
                        >
                            <option value="ssh" prop:selected=move || p.with(|p| p.signing_format != Some(SigningFormat::Gpg))>
                                "SSH"
                            </option>
                            <option value="gpg" prop:selected=move || p.with(|p| p.signing_format == Some(SigningFormat::Gpg))>
                                "GPG"
                            </option>
                        </select>
                    </Field>
                    <Toggle
                        checked=Signal::derive(move || p.with(|p| p.sign_by_default))
                        on_change=move |v| p.update(|p| p.sign_by_default = v)
                        label=move || t("settings.profile_sign_all")
                    />
                </div>
            </details>
            <Field label=move || t("settings.profile_color")>
                <div class="row">
                    {(0u8..8)
                        .map(|i| {
                            view! {
                                <button
                                    aria-label=move || tf("settings.profile_color_aria", &[("n", (i + 1).to_string())])
                                    on:click=move |_| p.update(|p| p.color = i)
                                    style=move || {
                                        format!(
                                            "width: 24px; height: 24px; border-radius: 50%; background: {}; border: {}; cursor: pointer",
                                            lane_color(i64::from(i)),
                                            if p.with(|p| p.color == i) { "3px solid var(--fg-0)" } else { "0" },
                                        )
                                    }
                                ></button>
                            }
                        })
                        .collect_view()}
                </div>
            </Field>
        </Dialog>
    }
}

#[component]
fn DeleteProfileDialog(
    profile: IdentityProfileDto,
    is_active: bool,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_deleted: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let id = StoredValue::new(profile.id.clone());
    let label = StoredValue::new(profile.label.clone());
    let email = StoredValue::new(profile.email.clone());
    let confirm = move || {
        busy.set(true);
        let id = id.get_value();
        let label = label.get_value();
        spawn(async move {
            match call(DeleteProfile { id }).await {
                Ok(()) => {
                    store.success(t("settings.profile_deleted"), Some(label));
                    on_deleted.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    store.report(&e, &t("settings.profile_delete_failed"));
                    busy.set(false);
                }
            }
        });
    };
    view! {
        <Dialog
            title=move || t("settings.profile_delete_title")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" disabled=move || busy.get() on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn danger" disabled=move || busy.get() on:click=move |_| confirm()>
                        {move || t("settings.profile_delete_title")}
                    </button>
                }
                    .into_any()
            })
        >
            <Callout kind="danger">
                {move || tf("settings.profile_delete_warning", &[("name", label.get_value()), ("email", email.get_value())])}
            </Callout>
            {is_active
                .then(|| {
                    view! {
                        <p class="muted" style="margin: 0">
                            {move || t("settings.profile_delete_active")}
                        </p>
                    }
                })}
        </Dialog>
    }
}

#[component]
fn SyncGlobalDialog(
    global: Option<GlobalIdentityDto>,
    target_label: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_synced: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let has_global = global.as_ref().is_some_and(|g| {
        g.user_name.as_deref().is_some_and(|v| !v.trim().is_empty())
            && g.email.as_deref().is_some_and(|v| !v.trim().is_empty())
    });
    let user_name = global
        .as_ref()
        .and_then(|g| g.user_name.clone())
        .unwrap_or_else(|| t("settings.identity_no_name"));
    let email = global
        .as_ref()
        .and_then(|g| g.email.clone())
        .unwrap_or_else(|| t("settings.identity_no_email"));
    let action = target_label.map_or_else(
        || t("settings.sync_new"),
        |label| tf("settings.sync_update", &[("name", label)]),
    );
    let sync = move || {
        busy.set(true);
        spawn(async move {
            match call(SyncGlobalIdentity).await {
                Ok(result) => {
                    let title = if result.created {
                        t("settings.sync_done_created")
                    } else if result.updated {
                        t("settings.sync_done_updated")
                    } else {
                        t("settings.sync_done_same")
                    };
                    store.success(
                        title,
                        Some(format!(
                            "«{}» · {}",
                            result.profile.label, result.profile.email
                        )),
                    );
                    on_synced.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    store.report(&e, &t("settings.sync_failed"));
                    busy.set(false);
                }
            }
        });
    };
    view! {
        <Dialog
            title=move || t("settings.sync_title")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" disabled=move || busy.get() on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button
                        class="btn primary"
                        disabled=move || busy.get() || !has_global
                        on:click=move |_| sync()
                    >
                        {move || t("settings.profile_sync")}
                    </button>
                }
                    .into_any()
            })
        >
            {(!has_global)
                .then(|| {
                    view! {
                        <Callout kind="warn">
                            {move || t("settings.sync_missing")}
                        </Callout>
                    }
                })}
            <div class="summary-list">
                <div class="row">
                    <span class="muted grow">{move || t("settings.sync_global_name")}</span>
                    <strong>{user_name.clone()}</strong>
                </div>
                <div class="row">
                    <span class="muted grow">{move || t("settings.sync_global_email")}</span>
                    <span>{email.clone()}</span>
                </div>
                <div class="row">
                    <span class="muted grow">{move || t("settings.sync_action")}</span>
                    <span>{action.clone()}</span>
                </div>
            </div>
            <Callout kind="info">
                {move || t("settings.sync_note")}
            </Callout>
        </Dialog>
    }
}

#[component]
fn Profiles() -> impl IntoView {
    let store = Store::get();
    let data = use_async(|| call(ListProfiles));
    let editing = RwSignal::new(None::<IdentityProfileDto>);
    let deleting = RwSignal::new(None::<IdentityProfileDto>);
    let sync_open = RwSignal::new(false);
    let rule = RwSignal::new(ProfileRuleDto {
        profile_id: String::new(),
        kind: RuleKind::Path,
        pattern: String::new(),
    });
    let add_rule = move || {
        let r = rule.get_untracked();
        spawn(async move {
            match call(SaveRule { rule: r }).await {
                Ok(()) => {
                    rule.try_update(|r| r.pattern.clear());
                    data.reload();
                }
                Err(e) => store.report(&e, &t("common.error")),
            }
        });
    };
    let on_saved = Callback::new(move |()| data.reload());
    // Regla 6 (#412): borrar una regla se confirma antes y el error se avisa: `(tipo, patrón)`.
    let pending_rule_delete = RwSignal::new(None::<(RuleKind, String)>);
    let delete_rule = Callback::new(move |(kind, pattern): (RuleKind, String)| {
        pending_rule_delete.set(None);
        spawn(async move {
            match call(DeleteRule { kind, pattern }).await {
                Ok(()) => data.reload(),
                Err(e) => store.report(&e, &t("settings.rules_delete_failed")),
            }
        });
    });
    let apply = Callback::new(move |profile_id: String| {
        let Some(repo) = action_repo(store) else {
            store.toast(
                ToastKind::Info,
                t("app.repo_required_title"),
                Some(t("settings.profile_apply_repo_hint")),
            );
            return;
        };
        spawn(async move {
            match call(ApplyProfile {
                repo: repo.clone(),
                profile_id,
            })
            .await
            {
                Ok(()) => {
                    store.success(t("settings.profile_applied"), None);
                    store.touch_identity(&repo);
                    data.reload();
                }
                Err(e) => store.report(&e, &t("settings.profile_apply_failed")),
            }
        });
    });
    let use_global = Callback::new(move |profile_id: String| {
        spawn(async move {
            match call(SetGlobalProfile { profile_id }).await {
                Ok(_) => {
                    store.success(
                        t("settings.profile_global_updated"),
                        Some(t("settings.profile_global_updated_hint")),
                    );
                    store.open_repos.try_with_untracked(|repos| {
                        for repo in repos {
                            store.touch_identity(repo);
                        }
                    });
                    data.reload();
                }
                Err(e) => store.report(&e, &t("settings.profile_global_failed")),
            }
        });
    });
    let duplicate = Callback::new(move |profile: IdentityProfileDto| {
        let existing = data
            .data
            .get_untracked()
            .map(|d| d.profiles)
            .unwrap_or_default();
        let base = format!("{}{}", profile.label, t("settings.profile_copy_suffix"));
        let mut label = base.clone();
        let mut n = 2;
        while existing
            .iter()
            .any(|p| p.label.eq_ignore_ascii_case(&label))
        {
            label = format!("{base} {n}");
            n += 1;
        }
        let copy = IdentityProfileDto {
            id: String::new(),
            label,
            ..profile
        };
        spawn(async move {
            match call(SaveProfile { profile: copy }).await {
                Ok(_) => {
                    store.success(t("settings.profile_duplicated"), None);
                    data.reload();
                }
                Err(e) => store.report(&e, &t("settings.profile_duplicate_failed")),
            }
        });
    });

    let content = move || {
        let d = data.data.get()?;
        let active_id = d.active_profile_id.clone();
        let profiles = d
            .profiles
            .iter()
            .map(|p| {
                let edit = p.clone();
                let remove = p.clone();
                let duplicating = p.clone();
                let apply_id = p.id.clone();
                let global_id = p.id.clone();
                let label = p.label.clone();
                let label_apply = label.clone();
                let label_global = label.clone();
                let label_edit = label.clone();
                let label_duplicate = label.clone();
                let label_remove = label.clone();
                let is_active = active_id.as_deref() == Some(p.id.as_str());
                let rule_count = d.rules.iter().filter(|r| r.profile_id == p.id).count();
                let signing = p.signing_key.is_some().then(|| {
                    view! {
                        <span class="signature-chip" title=move || t("settings.profile_sign_hint")>
                            <Icon name="key" />
                            {if p.signing_format == Some(SigningFormat::Gpg) { "GPG" } else { "SSH" }}
                        </span>
                    }
                });
                let card_class = if is_active {
                    "profile-card active-profile"
                } else {
                    "profile-card"
                };
                let apply_title = action_repo(store).map_or_else(
                    || t("settings.profile_no_repo"),
                    |repo| tf("settings.profile_apply_title", &[("repo", repo)]),
                );
                view! {
                    <div class=card_class>
                        <Avatar
                            name=p.user_name.clone()
                            email=p.email.clone()
                            size=36
                            color=Some(p.color)
                        />
                        <div class="profile-card-main grow">
                            <div class="row" style="gap: 6px; flex-wrap: wrap">
                                <strong>{label.clone()}</strong>
                                {is_active
                                    .then(|| {
                                        view! {
                                            <span class="identity-state global" title=move || t("settings.profile_active_global_hint")>
                                                {move || t("settings.profile_active_global")}
                                            </span>
                                        }
                                    })}
                                {signing}
                                {(rule_count > 0)
                                    .then(|| {
                                        view! {
                                            <span class="profile-rule-count" title=move || t("settings.profile_rule_count_hint")>
                                                <Icon name="filter" />
                                                {rule_count}
                                            </span>
                                        }
                                    })}
                            </div>
                            <span class="muted ellipsis" title=format!("{} <{}>", p.user_name, p.email)>
                                {format!("{} · {}", p.user_name, p.email)}
                            </span>
                        </div>
                        <div class="profile-actions">
                            <button
                                class="btn sm"
                                title=apply_title
                                aria-label=move || tf("settings.profile_use_repo_hint", &[("name", label_apply.clone())])
                                on:click=move |_| apply.run(apply_id.clone())
                            >
                                <Icon name="target" />
                                {move || t("settings.profile_use_repo")}
                            </button>
                            <button
                                class="btn sm"
                                title=move || t("settings.profile_use_global_title")
                                aria-label=move || tf("settings.profile_use_global_hint", &[("name", label_global.clone())])
                                on:click=move |_| use_global.run(global_id.clone())
                            >
                                <Icon name="star" />
                                {move || t("settings.profile_use_global")}
                            </button>
                            <button
                                class="btn ghost sm"
                                title=move || t("common.edit")
                                aria-label=move || tf("settings.profile_edit_hint", &[("name", label_edit.clone())])
                                on:click=move |_| editing.set(Some(edit.clone()))
                            >
                                <Icon name="pencil" />
                            </button>
                            <button
                                class="btn ghost sm"
                                title=move || t("settings.profile_duplicate")
                                aria-label=move || tf("settings.profile_duplicate_hint", &[("name", label_duplicate.clone())])
                                on:click=move |_| duplicate.run(duplicating.clone())
                            >
                                <Icon name="layers" />
                            </button>
                            <button
                                class="btn ghost sm"
                                title=move || t("settings.profile_delete_title")
                                aria-label=move || tf("settings.profile_delete_hint", &[("name", label_remove.clone())])
                                on:click=move |_| deleting.set(Some(remove.clone()))
                            >
                                <Icon name="close" />
                            </button>
                        </div>
                    </div>
                }
            })
            .collect_view();
        let global_section = match d.global.as_ref() {
            Some(g) => {
                let name = g
                    .user_name
                    .clone()
                    .unwrap_or_else(|| t("settings.identity_no_name"));
                let email = g
                    .email
                    .clone()
                    .unwrap_or_else(|| t("settings.identity_no_email"));
                let target = d
                    .global_profile_id
                    .as_ref()
                    .and_then(|id| d.profiles.iter().find(|p| &p.id == id))
                    .map(|p| p.label.clone());
                let differs = d.global_differs;
                view! {
                    <div class=if differs { "global-identity-card differs" } else { "global-identity-card" }>
                        <div class="row" style="gap: 10px; align-items: flex-start">
                            <span class="global-identity-icon"><Icon name="computer" /></span>
                            <div class="grow">
                                <div class="row" style="gap: 6px; flex-wrap: wrap">
                                    <strong>{move || t("settings.profile_global_card")}</strong>
                                    {differs
                                        .then(|| {
                                            view! {
                                                <span class="identity-state none" title=move || t("settings.profile_global_changed")>
                                                    {move || t("settings.profile_global_differs")}
                                                </span>
                                            }
                                        })}
                                </div>
                                <span class="muted ellipsis" title=format!("{name} <{email}>")>
                                    {format!("{name} · {email}")}
                                </span>
                                {target
                                    .map(|label| {
                                        // #271: separador para que el correo y el aviso no salgan pegados.
                                        view! {
                                            <span class="muted" aria-hidden="true">" · "</span>
                                            <span class="muted" style="font-size: var(--font-xs)">
                                                {tf("settings.profile_global_target", &[("name", label)])}
                                            </span>
                                        }
                                    })}
                            </div>
                            <button
                                class="btn sm"
                                aria-label=move || t("settings.profile_sync_hint")
                                on:click=move |_| sync_open.set(true)
                            >
                                <Icon name="refresh" />
                                {move || t("settings.profile_sync")}
                            </button>
                        </div>
                        {differs
                            .then(|| {
                                view! {
                                    <p class="muted" style="margin: 6px 0 0">
                                        {move || t("settings.profile_global_changed")}
                                    </p>
                                }
                            })}
                    </div>
                }
                    .into_any()
            }
            None => view! {
                <Callout kind="warn">
                    {move || t("settings.profile_global_unreadable")}
                </Callout>
            }
            .into_any(),
        };
        let rules_section = (!d.profiles.is_empty()).then(|| {
            let rules = d
                .rules
                .iter()
                .map(|r| {
                    let (kind, pattern) = (r.kind, r.pattern.clone());
                    let target = d.profiles.iter().find(|p| p.id == r.profile_id);
                    let label = target.map(|p| p.label.clone()).unwrap_or_default();
                    let color = target
                        .map(|p| lane_color(i64::from(p.color)))
                        .unwrap_or_else(|| "var(--fg-2)".to_string());
                    let pattern_label = pattern.clone();
                    view! {
                        <div class="rule-row">
                            <span class="rule-kind">
                                <Icon name=if r.kind == RuleKind::Path { "folder" } else { "cloud" } />
                                {if r.kind == RuleKind::Path { t("settings.rules_folder") } else { t("settings.rules_remote") }}
                            </span>
                            <code class="rule-pattern grow ellipsis" title=pattern.clone()>
                                {pattern.clone()}
                            </code>
                            <span class="identity-target" title=format!("Perfil {label}")>
                                <span class="color-dot" style=format!("background: {color}")></span>
                                {label.clone()}
                            </span>
                            <button
                                class="btn ghost sm"
                                title=move || t("settings.rules_delete")
                                aria-label=move || tf("settings.rules_delete_hint", &[("pattern", pattern_label.clone())])
                                on:click=move |_| pending_rule_delete.set(Some((kind, pattern.clone())))
                            >
                                <Icon name="close" />
                            </button>
                        </div>
                    }
                })
                .collect_view();
            let options = d
                .profiles
                .iter()
                .map(|p| {
                    let id = p.id.clone();
                    view! {
                        <option value=p.id.clone() prop:selected=move || rule.with(|r| r.profile_id == id)>
                            {p.label.clone()}
                        </option>
                    }
                })
                .collect_view();
            view! {
                <h3 style="margin-bottom: 0">{move || t("settings.rules")}</h3>
                <p class="muted" style="margin: 0">
                    {move || t("settings.rules_help")}
                    <code>"~/trabajo/**"</code>
                    {move || t("settings.rules_personal")}
                    <code>"github.com/mi-empresa/*"</code>
                    {move || t("settings.rules_help_suffix")}
                </p>
                <div class="rule-list">
                    {rules}
                    {d.rules
                        .is_empty()
                        .then(|| {
                            view! {
                                <div class="muted text-sm" style="padding: 2px 2px 4px">
                                    {move || t("settings.rules_empty")}
                                </div>
                            }
                        })}
                </div>
                <div class="rule-form">
                    <select
                        class="select"
                        style="width: 130px"
                        aria-label=move || t("settings.rules_kind")
                        on:change=move |e| {
                            let k = if event_target_value(&e) == "remote" { RuleKind::Remote } else { RuleKind::Path };
                            rule.update(|r| r.kind = k);
                        }
                    >
                        <option value="path" prop:selected=move || rule.with(|r| r.kind == RuleKind::Path)>
                            {move || t("settings.rules_folder")}
                        </option>
                        <option value="remote" prop:selected=move || rule.with(|r| r.kind == RuleKind::Remote)>
                            {move || t("settings.rules_remote")}
                        </option>
                    </select>
                    <input
                        class="input grow"
                        aria-label=move || t("settings.rules_pattern")
                        placeholder=move || {
                            if rule.with(|r| r.kind == RuleKind::Path) { "~/trabajo/**" } else { "github.com/mi-empresa/*" }
                        }
                        prop:value=move || rule.with(|r| r.pattern.clone())
                        on:input=move |e| rule.update(|r| r.pattern = event_target_value(&e))
                    />
                    <select
                        class="select"
                        style="width: 170px"
                        aria-label=move || t("settings.rules_profile")
                        on:change=move |e| rule.update(|r| r.profile_id = event_target_value(&e))
                    >
                        <option value="" prop:selected=move || rule.with(|r| r.profile_id.is_empty())>
                            {move || t("settings.profile_rules_profile_placeholder")}
                        </option>
                        {options}
                    </select>
                    <button
                        class="btn primary"
                        disabled=move || rule.with(|r| r.pattern.is_empty() || r.profile_id.is_empty())
                        on:click=move |_| add_rule()
                    >
                        <Icon name="plus" />
                        {move || t("settings.rules_add")}
                    </button>
                </div>
            }
        });
        let empty = d.profiles.is_empty();
        Some(view! {
            <div class="col" style="gap: 18px">
                <ViewHeader icon="user" title=move || t("settings.profiles_title")>
                    <button class="btn primary" on:click=move |_| editing.set(Some(empty_profile()))>
                        <Icon name="plus" />
                        {move || t("settings.profile_new")}
                    </button>
                </ViewHeader>
                <p class="muted" style="margin: 0">
                    {move || t("settings.profiles_intro")}
                </p>
                {global_section}
                {empty
                    .then(|| {
                        view! { <Callout>{move || t("settings.no_profiles")}</Callout> }
                    })}
                {profiles}
                {rules_section}
            </div>
        })
    };

    view! {
        {content}
        {move || {
            editing
                .get()
                .map(|p| view! { <ProfileEditor initial=p on_close=move |()| editing.set(None) on_saved=on_saved /> })
        }}
        {move || {
            deleting
                .get()
                .map(|profile| {
                    let id = profile.id.clone();
                    let is_active = data
                        .data
                        .get_untracked()
                        .and_then(|d| d.active_profile_id)
                        .as_deref()
                        == Some(id.as_str());
                    view! {
                        <DeleteProfileDialog
                            profile=profile
                            is_active=is_active
                            on_close=move |()| deleting.set(None)
                            on_deleted=on_saved
                        />
                    }
                })
        }}
        {move || {
            if !sync_open.get() {
                return None;
            }
            let d = data.data.get()?;
            let target_label = d
                .global_profile_id
                .as_ref()
                .and_then(|id| d.profiles.iter().find(|p| &p.id == id))
                .map(|p| p.label.clone());
            Some(view! {
                <SyncGlobalDialog
                    global=d.global.clone()
                    target_label=target_label
                    on_close=move |()| sync_open.set(false)
                    on_synced=on_saved
                />
            })
        }}
        {move || {
            pending_rule_delete
                .get()
                .map(|(kind, pattern)| {
                    let shown = pattern.clone();
                    view! {
                        <ConfirmDanger
                            title=t("settings.rules_delete_confirm_title")
                            warning=tf("settings.rules_delete_confirm_warning", &[("pattern", shown)])
                            confirm_label=t("settings.rules_delete")
                            on_cancel=move |()| pending_rule_delete.set(None)
                            on_confirm=move |()| delete_rule.run((kind, pattern.clone()))
                        />
                    }
                })
        }}
    }
}

/// F-25.5: Ajustes avanzados. La limpieza del reflog vive aquí (y no en la vista Reflog) para
/// que no se pulse por accidente; siempre pasa por un wizard con confirmación escrita.
#[component]
fn AdvancedSection() -> impl IntoView {
    let store = Store::get();
    let repos = move || store.open_repos.get();
    let repo = RwSignal::new(None::<String>);
    let selected = move || {
        let list = repos();
        repo.get()
            .filter(|r| list.contains(r))
            .or_else(|| list.first().cloned())
    };
    let days = RwSignal::new(90u32);
    let wizard = RwSignal::new(false);
    view! {
        <div class="col settings-advanced" style="gap: 18px">
            <ViewHeader
                icon="warn" title=move || t("settings.advanced")
                description=Signal::derive(move || Some(t("settings.advanced_intro")))
            />
            <section class="settings-card reflog-expire-card" aria-labelledby="reflog-expire-title">
                <h3 id="reflog-expire-title">{move || t("reflog.expire_title")}</h3>
                <p class="muted">{move || t("reflog.expire_intro")}</p>
                <Show
                    when=move || !repos().is_empty()
                    fallback=move || view! { <Callout kind="info">{move || t("reflog.expire_no_repo")}</Callout> }
                >
                    <Field label=move || t("reflog.expire_repo_label")>
                        <select
                            class="select reflog-expire-repo"
                            aria-label=move || t("reflog.expire_repo_label")
                            on:change=move |e| repo.set(Some(event_target_value(&e)))
                        >
                            {move || {
                                repos()
                                    .into_iter()
                                    .map(|p| {
                                        let is_selected = selected().as_deref() == Some(p.as_str());
                                        view! { <option value=p.clone() selected=is_selected>{p.clone()}</option> }
                                    })
                                    .collect_view()
                            }}
                        </select>
                    </Field>
                    <Field label=move || t("reflog.expire_days")>
                        <select
                            class="select reflog-expire-days"
                            aria-label=move || t("reflog.expire_days")
                            on:change=move |e| days.set(event_target_value(&e).parse().unwrap_or(90))
                        >
                            {[0u32, 30, 90, 180]
                                .into_iter()
                                .map(|d| {
                                    let label = if d == 0 {
                                        t("reflog.expire_days_all")
                                    } else {
                                        tf("reflog.expire_days_n", &[("days", d.to_string())])
                                    };
                                    view! { <option value=d.to_string() selected=move || days.get() == d>{label}</option> }
                                })
                                .collect_view()}
                        </select>
                    </Field>
                    <div>
                        <button
                            class="btn danger reflog-expire-open"
                            disabled=move || selected().is_none()
                            on:click=move |_| wizard.set(true)
                        >
                            <Icon name="history" />
                            {move || format!(" {}", t("reflog.expire_open"))}
                        </button>
                    </div>
                </Show>
            </section>
            {move || {
                (wizard.get())
                    .then(selected)
                    .flatten()
                    .map(|r| {
                        view! {
                            <super::wizards::reflog_expire::ReflogExpireWizard
                                repo=r
                                days=days.get_untracked()
                                on_close=move |()| wizard.set(false)
                            />
                        }
                    })
            }}
        </div>
    }
}

#[component]
pub fn Settings() -> impl IntoView {
    let store = Store::get();
    let section = RwSignal::new(Section::General);
    Effect::new(move |_| {
        if let Some(target) = store.settings_target.get() {
            section.set(match target.as_str() {
                "terminal" => Section::Terminal,
                "ai" => Section::Ai,
                "profiles" => Section::Profiles,
                "integrations" => Section::Integrations,
                "ssh-keys" => Section::SshKeys,
                "git-config" => Section::GitConfig,
                "signatures" => Section::Signatures,
                "third-party" => Section::ThirdParty,
                "advanced" => Section::Advanced,
                _ => Section::General,
            });
            store.settings_target.set(None);
        }
    });
    let items = [
        (Section::General, "gear"),
        (Section::Terminal, "computer"),
        (Section::Ai, "sparkle"),
        (Section::Profiles, "user"),
        (Section::Integrations, "plug"),
        (Section::SshKeys, "key"),
        (Section::GitConfig, "file-text"),
        (Section::Signatures, "shield-check"),
        (Section::ThirdParty, "package"),
        (Section::Advanced, "warn"),
    ];
    view! {
        <div class="settings">
            <nav aria-label=move || t("app.settings")>
                <strong class="settings-label">{move || t("app.settings")}</strong>
                {items
                    .into_iter()
                    .map(|(id, icon)| {
                        view! {
                            <button
                                class=move || if section.get() == id { "side-item current" } else { "side-item " }
                                aria-current=move || (section.get() == id).then_some("page")
                                on:click=move |_| section.set(id)
                            >
                                <span class="icon">
                                    <Icon name=icon />
                                </span>
                                {move || match id {
                                    Section::General => t("settings.general"),
                                    Section::Terminal => t("settings.terminal"),
                                    Section::Ai => t("settings.ai"),
                                    Section::Profiles => t("settings.profiles"),
                                    Section::Integrations => t("settings.integrations"),
                                    Section::SshKeys => t("settings.ssh_keys_section"),
                                    Section::GitConfig => t("settings.git_config_section"),
                                    Section::Signatures => t("settings.signatures"),
                                    Section::ThirdParty => t("settings.third_party"),
                                    Section::Advanced => t("settings.advanced"),
                                }}
                            </button>
                        }
                    })
                    .collect_view()}
            </nav>
            <div class="pane">
                // #373: el límite de lectura va dentro; el panel con scroll ocupa todo el ancho.
                <div class="settings-content">
                {move || match section.get() {
                    Section::General => view! { <General /> }.into_any(),
                    Section::Terminal => view! { <TerminalSection /> }.into_any(),
                    Section::Ai => view! { <AiSection /> }.into_any(),
                    Section::Profiles => view! { <Profiles /> }.into_any(),
                    Section::Integrations => view! { <IntegrationsSection /> }.into_any(),
                    Section::SshKeys => view! { <SshKeysSection /> }.into_any(),
                    Section::GitConfig => view! { <GitConfigSection /> }.into_any(),
                    Section::Signatures => view! { <SignaturesSection /> }.into_any(),
                    Section::ThirdParty => {
                        view! { <super::third_party::ThirdPartySection /> }.into_any()
                    }
                    Section::Advanced => view! { <AdvancedSection /> }.into_any(),
                }}
                </div>
            </div>
        </div>
    }
}
