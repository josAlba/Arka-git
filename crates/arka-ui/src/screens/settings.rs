use arka_contract::{
    AiSettings, DeleteProfile, DeleteRule, GetSettings, IdentityProfileDto, Language, ListProfiles,
    PickDirectory, ProfileRuleDto, PullMode, RuleKind, SaveProfile, SaveRule, SettingsPatch,
    SigningFormat, SystemEnvironment, Theme, UpdateAiPreferences, UpdateSettings,
};
use leptos::prelude::*;

use crate::components::ui::{Avatar, Callout, Dialog, Field, Toggle};
use crate::format::{email_looks_valid, lane_color};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::{apply_theme, spawn, use_async};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    General,
    Terminal,
    Ai,
    Profiles,
}

#[component]
fn General() -> impl IntoView {
    let store = Store::get();
    let data = use_async(|| call(GetSettings));
    let env = use_async(|| call(SystemEnvironment));
    let update = move |patch: SettingsPatch| {
        spawn(async move {
            let theme = patch.theme.clone();
            match call(UpdateSettings { patch }).await {
                Ok(()) => {
                    if let Some(t) = theme {
                        apply_theme(&t);
                        crate::terminal::refresh_theme();
                    }
                    data.reload();
                }
                Err(e) => store.report(&e, "Algo ha fallado"),
            }
        });
    };
    move || {
        let d = data.data.get()?;
        let git_path = d.git_path.clone();
        let gh_path = d.gh_path.clone();
        let theme = d.theme.clone();
        let pull = d.pull_mode;
        let worktrees_base = d.worktrees_base_dir.clone().unwrap_or_default();
        Some(view! {
            <div class="col" style="gap: 18px">
                <h2>"General"</h2>
                <Field label="Tema">
                    <select
                        class="select"
                        on:change=move |e| {
                            let t = match event_target_value(&e).as_str() {
                                "light" => Theme::Light,
                                "system" => Theme::System,
                                _ => Theme::Dark,
                            };
                            update(SettingsPatch { theme: Some(t), ..Default::default() });
                        }
                    >
                        <option value="dark" selected=theme == Theme::Dark>"Oscuro"</option>
                        <option value="light" selected=theme == Theme::Light>"Claro"</option>
                        <option value="system" selected=theme == Theme::System>"Según el sistema"</option>
                    </select>
                </Field>
                <Field
                    label="Ruta del binario git"
                    help=move || {
                        env.data
                            .with(|e| e.as_ref().and_then(|e| e.git_version.clone()))
                            .map_or_else(|| "No se ha encontrado git".to_string(), |v| format!("Detectado git {v}"))
                    }
                    error=Signal::derive(move || {
                        env.data
                            .with(|e| e.as_ref().is_some_and(|e| e.git_version.is_none()))
                            .then(|| "Instala git o indica su ruta".to_string())
                    })
                >
                    <input
                        class="input mono"
                        value=git_path.clone()
                        on:blur=move |e| {
                            let v = event_target_value(&e);
                            if v != git_path {
                                update(SettingsPatch { git_path: Some(v), ..Default::default() });
                            }
                        }
                    />
                </Field>
                <Field
                    label="Ruta del binario GitHub CLI (gh)"
                    help=move || {
                        env.data
                            .with(|e| e.as_ref().and_then(|e| e.gh_version.clone()))
                            .map_or_else(
                                || "No se ha encontrado gh; GitHub quedará desactivado".to_string(),
                                |v| format!("Detectado gh {v}"),
                            )
                    }
                >
                    <input
                        class="input mono"
                        aria-label="Ruta del binario GitHub CLI"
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
                <Field label="Al hacer pull">
                    <select
                        class="select"
                        on:change=move |e| {
                            let m = if event_target_value(&e) == "rebase" { PullMode::Rebase } else { PullMode::Merge };
                            update(SettingsPatch { pull_mode: Some(m), ..Default::default() });
                        }
                    >
                        <option value="merge" selected=pull == PullMode::Merge>"Merge (por defecto)"</option>
                        <option value="rebase" selected=pull == PullMode::Rebase>"Rebase"</option>
                    </select>
                </Field>
                <Toggle
                    checked=d.gravatar_enabled
                    on_change=move |enabled| {
                        store.set_gravatar_enabled(enabled);
                        update(SettingsPatch {
                            gravatar_enabled: Some(enabled),
                            ..Default::default()
                        });
                    }
                    label="Usar avatares de Gravatar (envía el hash del email a gravatar.com)"
                />
                <p class="muted" style="margin: -10px 0 0">
                    "Opcional y desactivado por defecto. Arka no envía el email: solo el hash MD5 que Gravatar usa para buscar la foto. Si no hay cuenta, se muestran las iniciales."
                </p>
                <Field
                    label="Refresco automático de Proyectos"
                    help=|| "Actualiza en segundo plano el estado de las tarjetas visibles. No ejecuta fetch de red."
                >
                    <select
                        class="select"
                        aria-label="Refresco automático de Proyectos"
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
                                    <option value=m.to_string() selected=d.auto_refresh_minutes == m>
                                        {if m == 0 { "Desactivado".to_string() } else { format!("Cada {m} min") }}
                                    </option>
                                }
                            })
                            .collect_view()}
                    </select>
                </Field>
                <Field
                    label="Carpeta base de los worktrees"
                    help=|| "Se usa para todos los repositorios salvo que uno tenga su propia carpeta. Por defecto, junto al repositorio."
                >
                    <div class="row">
                        <input
                            class="input mono"
                            aria-label="Carpeta base de los worktrees"
                            value=worktrees_base.clone()
                            placeholder="Por defecto: junto al repositorio"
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
                                        title: Some("Carpeta base para los worktrees".into()),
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
                            "Elegir carpeta…"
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
                            "Quitar"
                        </button>
                    </div>
                </Field>
                <Callout>
                    "GitHub CLI (" <code>"gh"</code> "): "
                    {move || {
                        env.data
                            .with(|e| {
                                let gh = match e.as_ref().and_then(|e| e.gh_version.clone()) {
                                    Some(v) => format!("instalado ({v}) — la integración de PRs e issues llega en la oleada 4"),
                                    None => "no instalado (opcional)".to_string(),
                                };
                                let app = e.as_ref().map(|e| e.app_version.clone()).unwrap_or_default();
                                format!("{gh} · Arka {app}")
                            })
                    }}
                </Callout>
            </div>
        })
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
                Err(e) => store.report(&e, "Algo ha fallado"),
            }
        });
    };
    move || {
        let d = data.data.get()?;
        let shell = d.terminal_shell.clone().unwrap_or_default();
        let app = d.terminal_app.clone().unwrap_or_default();
        Some(view! {
            <div class="col" style="gap: 18px">
                <h2>"Terminal"</h2>
                <p class="muted" style="margin: 0">
                    "Terminales integradas por worktree. Abre el panel con "
                    <kbd>"Ctrl/Cmd+J"</kbd>
                    " o con el botón " <code>"＞_"</code> " de cada sub-pestaña."
                </p>
                <Field
                    label="Shell de la terminal integrada"
                    help=|| "Vacío = $SHELL en macOS/Linux y PowerShell en Windows."
                >
                    <input
                        class="input mono"
                        aria-label="Shell de la terminal integrada"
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
                    label="Terminal del sistema"
                    help=|| {
                        "Vacío = detección automática: Terminal/iTerm en macOS, Windows Terminal/PowerShell en Windows y x-terminal-emulator/GNOME Terminal/Konsole/xfce4-terminal/xterm en Linux."
                    }
                >
                    <input
                        class="input mono"
                        aria-label="Terminal del sistema"
                        value=app.clone()
                        placeholder="Automático"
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
                    "Al eliminar un worktree, Arka avisa y cierra antes sus terminales para que ningún proceso se quede usando la carpeta. "
                    "Las terminales se ejecutan con un PTY local y nunca interpretan la ruta como una shell string."
                </Callout>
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
                store.report(&e, "Algo ha fallado");
            }
            data.reload();
        });
    };
    move || {
        let d = data.data.get()?;
        let providers = d
            .providers
            .iter()
            .map(|p| {
                let active = d.active_provider == Some(p.kind);
                view! {
                    <div class="provider-card">
                        <div class="grow">
                            <div class="row">
                                <strong>{p.label.clone()}</strong>
                                {p.recommended.then(|| view! { <span class="badge up">"Recomendado"</span> })}
                                {active.then(|| view! { <span class="badge" style="color: var(--ok)">"● Activo"</span> })}
                            </div>
                            <div class="muted">
                                {if p.configured {
                                    format!("Modelo: {}", p.model.clone().unwrap_or_else(|| p.default_model.clone()))
                                } else {
                                    p.description.clone()
                                }}
                            </div>
                        </div>
                        <span class="muted"><Icon name="key" />{if p.configured { " clave guardada" } else { " Sin configurar" }}</span>
                    </div>
                }
            })
            .collect_view();
        let lang = d.language;
        Some(view! {
            <div class="col" style="gap: 18px">
                <div class="row">
                    <h2 class="grow">"Asistente de IA"</h2>
                    <button class="btn ai" on:click=move |_| store.set_ai_wizard(true)>
                        <span class="icon sparkle">
                            <Icon name="sparkle" />
                        </span>
                        " Conectar proveedor"
                    </button>
                </div>
                {providers}
                <Field label="Idioma de los mensajes generados">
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
                    label="Usar Conventional Commits (feat:, fix:, docs:…)"
                />
            </div>
        })
    }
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
                    on_saved.run(());
                    on_close.run(());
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
            title=if is_new { "Nuevo perfil de identidad" } else { "Editar perfil" }
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        "Cancelar"
                    </button>
                    <button class="btn primary" disabled=move || !can_save() on:click=move |_| save()>
                        "Guardar"
                    </button>
                }
                    .into_any()
            })
        >
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            <Field label="Nombre del perfil" help=|| "Por ejemplo: Trabajo, Personal, Cliente X">
                <input
                    class="input"
                    prop:value=move || p.with(|p| p.label.clone())
                    on:input=move |e| p.update(|p| p.label = event_target_value(&e))
                    autofocus
                />
            </Field>
            <Field label="Nombre de autor (user.name)">
                <input
                    class="input"
                    prop:value=move || p.with(|p| p.user_name.clone())
                    on:input=move |e| p.update(|p| p.user_name = event_target_value(&e))
                />
            </Field>
            <Field
                label="Email (user.email)"
                error=Signal::derive(move || email_invalid().then(|| "Introduce un email válido".to_string()))
            >
                <input
                    class=move || if email_invalid() { "input invalid" } else { "input" }
                    prop:value=move || p.with(|p| p.email.clone())
                    on:input=move |e| p.update(|p| p.email = event_target_value(&e))
                />
            </Field>
            <details>
                <summary class="muted" style="cursor: pointer">
                    "Firma de commits (opcional)"
                </summary>
                <div class="col" style="margin-top: 10px">
                    <Field label="Clave de firma (user.signingkey)">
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
                    <Field label="Formato">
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
                        label="Firmar todos los commits"
                    />
                </div>
            </details>
            <Field label="Color">
                <div class="row">
                    {(0u8..8)
                        .map(|i| {
                            view! {
                                <button
                                    aria-label=format!("Color {}", i + 1)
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
fn Profiles() -> impl IntoView {
    let store = Store::get();
    let data = use_async(|| call(ListProfiles));
    let editing = RwSignal::new(None::<IdentityProfileDto>);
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
                Err(e) => store.report(&e, "Algo ha fallado"),
            }
        });
    };
    let on_saved = Callback::new(move |()| data.reload());

    let content = move || {
        let d = data.data.get()?;
        let profiles = d
            .profiles
            .iter()
            .map(|p| {
                let edit = p.clone();
                let id = p.id.clone();
                let label = p.label.clone();
                let signing = p.signing_key.is_some().then(|| {
                    view! {
                        <span class="signature-chip" title="Firma los commits con esta clave">
                            <Icon name="key" />
                            {if p.signing_format == Some(SigningFormat::Gpg) { "GPG" } else { "SSH" }}
                        </span>
                    }
                });
                view! {
                    <div class="profile-card">
                        <Avatar
                            name=p.user_name.clone()
                            email=p.email.clone()
                            size=36
                            color=Some(p.color)
                        />
                        <div class="profile-card-main grow">
                            <div class="row" style="gap: 6px">
                                <strong>{label.clone()}</strong>
                                {signing}
                            </div>
                            <span class="muted ellipsis" title=format!("{} <{}>", p.user_name, p.email)>
                                {format!("{} · {}", p.user_name, p.email)}
                            </span>
                        </div>
                        <button
                            class="btn sm"
                            on:click=move |_| editing.set(Some(edit.clone()))
                            aria-label=format!("Editar el perfil {label}")
                        >
                            "Editar"
                        </button>
                        <button
                            class="btn ghost sm"
                            title="Eliminar perfil"
                            aria-label=format!("Eliminar el perfil {label}")
                            on:click=move |_| {
                                let id = id.clone();
                                spawn(async move {
                                    let _ = call(DeleteProfile { id }).await;
                                    data.reload();
                                });
                            }
                        >
                            <Icon name="close" />
                        </button>
                    </div>
                }
            })
            .collect_view();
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
                                {if r.kind == RuleKind::Path { "Carpeta" } else { "Remoto" }}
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
                                title="Eliminar regla"
                                aria-label=format!("Eliminar la regla {pattern_label}")
                                on:click=move |_| {
                                    let pattern = pattern.clone();
                                    spawn(async move {
                                        let _ = call(DeleteRule { kind, pattern }).await;
                                        data.reload();
                                    });
                                }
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
                <h3 style="margin-bottom: 0">"Reglas automáticas"</h3>
                <p class="muted" style="margin: 0">
                    "Al abrir un repo sin identidad local se aplica la regla más específica. Admite "
                    <code>"~/trabajo/**"</code> " para tu carpeta personal y "
                    <code>"github.com/mi-empresa/*"</code> " para remotos."
                </p>
                <div class="rule-list">
                    {rules}
                    {d.rules
                        .is_empty()
                        .then(|| {
                            view! {
                                <div class="muted" style="font-size: 12px; padding: 2px 2px 4px">
                                    "Todavía no hay reglas. Crea la primera debajo."
                                </div>
                            }
                        })}
                </div>
                <div class="rule-form">
                    <select
                        class="select"
                        style="width: 130px"
                        aria-label="Tipo de regla"
                        on:change=move |e| {
                            let k = if event_target_value(&e) == "remote" { RuleKind::Remote } else { RuleKind::Path };
                            rule.update(|r| r.kind = k);
                        }
                    >
                        <option value="path" prop:selected=move || rule.with(|r| r.kind == RuleKind::Path)>
                            "Carpeta"
                        </option>
                        <option value="remote" prop:selected=move || rule.with(|r| r.kind == RuleKind::Remote)>
                            "Remoto"
                        </option>
                    </select>
                    <input
                        class="input grow"
                        aria-label="Patrón de la regla"
                        placeholder=move || {
                            if rule.with(|r| r.kind == RuleKind::Path) { "~/trabajo/**" } else { "github.com/mi-empresa/*" }
                        }
                        prop:value=move || rule.with(|r| r.pattern.clone())
                        on:input=move |e| rule.update(|r| r.pattern = event_target_value(&e))
                    />
                    <select
                        class="select"
                        style="width: 170px"
                        aria-label="Perfil de la regla"
                        on:change=move |e| rule.update(|r| r.profile_id = event_target_value(&e))
                    >
                        <option value="" prop:selected=move || rule.with(|r| r.profile_id.is_empty())>
                            "Perfil…"
                        </option>
                        {options}
                    </select>
                    <button
                        class="btn"
                        disabled=move || rule.with(|r| r.pattern.is_empty() || r.profile_id.is_empty())
                        on:click=move |_| add_rule()
                    >
                        "Añadir regla"
                    </button>
                </div>
            }
        });
        let empty = d.profiles.is_empty();
        Some(view! {
            <div class="col" style="gap: 18px">
                <div class="row">
                    <h2 class="grow">"Perfiles de identidad"</h2>
                    <button class="btn primary" on:click=move |_| editing.set(Some(empty_profile()))>
                        "+ Nuevo perfil"
                    </button>
                </div>
                <p class="muted" style="margin: 0">
                    "Define quién firma tus commits y cámbialo por repositorio desde la vista de Cambios. Las reglas se aplican solas al abrir un repo sin identidad local."
                </p>
                {empty
                    .then(|| {
                        view! { <Callout>"Aún no tienes perfiles. Crea uno para «Trabajo» y otro para «Personal»; las reglas decidirán cuál usar."</Callout> }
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
    }
}

#[component]
pub fn Settings() -> impl IntoView {
    let section = RwSignal::new(Section::General);
    let items = [
        (Section::General, ("gear", "General")),
        (Section::Terminal, ("computer", "Terminal")),
        (Section::Ai, ("sparkle", "Inteligencia artificial")),
        (Section::Profiles, ("user", "Perfiles de identidad")),
    ];
    view! {
        <div class="settings">
            <nav>
                {items
                    .into_iter()
                    .map(|(id, label)| {
                        view! {
                            <button
                                class=move || if section.get() == id { "side-item current" } else { "side-item " }
                                on:click=move |_| section.set(id)
                            >
                                <span class="icon">
                                    <Icon name=label.0 />
                                </span>
                                {label.1}
                            </button>
                        }
                    })
                    .collect_view()}
            </nav>
            <div class="pane">
                {move || match section.get() {
                    Section::General => view! { <General /> }.into_any(),
                    Section::Terminal => view! { <TerminalSection /> }.into_any(),
                    Section::Ai => view! { <AiSection /> }.into_any(),
                    Section::Profiles => view! { <Profiles /> }.into_any(),
                }}
            </div>
        </div>
    }
}
