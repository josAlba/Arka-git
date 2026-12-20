//! F-39: Ajustes → Configuración de git.
//!
//! Pestañas global / local (si hay repositorio), atajos para las claves comunes, herramientas
//! externas de diff y merge, lista buscable con origen, edición, alta y borrado con confirmación.
//! Los valores sensibles llegan redactados del backend y editarlos exige escribir uno nuevo.

use arka_contract::{
    ExternalToolDto, ExternalTools, GitConfig, GitConfigEntryDto, GitConfigScope, SetGitConfig,
    UnsetGitConfig,
};
use leptos::prelude::*;

use crate::a11y::unique_id;
use crate::components::ui::{Callout, CommandPreview, Dialog, Empty, Field, ViewHeader, Wizard};
use crate::git_config::{
    SHORTCUTS, ShortcutControl, effective_for, filter_entries, key_looks_valid, scope_entries,
    scope_value, unset_command,
};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::{Active, Store};
use crate::util::{spawn, use_async};

/// Repositorio de la pestaña local: el activo o el primero abierto.
fn current_repo(store: Store) -> Option<String> {
    store.active.with(|active| match active {
        Active::Repo(path) => Some(path.clone()),
        _ => store.open_repos.with(|repos| repos.first().cloned()),
    })
}

fn scope_label(scope: GitConfigScope) -> String {
    match scope {
        GitConfigScope::Global => t("git_config.global"),
        GitConfigScope::Local => t("git_config.local"),
    }
}

fn scope_name_label(scope: &str) -> String {
    match scope {
        "local" => t("git_config.local"),
        "global" => t("git_config.global"),
        _ => t("git_config.system"),
    }
}

fn folder_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_string()
}

#[component]
pub(crate) fn GitConfigSection() -> impl IntoView {
    let store = Store::get();
    let repo = Memo::new(move |_| current_repo(store));
    let scope = RwSignal::new(GitConfigScope::Global);
    let data = use_async(move || {
        let repo = repo.get();
        call(GitConfig { repo })
    });
    let tools = use_async(move || {
        let repo = repo.get();
        call(ExternalTools { repo })
    });
    let query = RwSignal::new(String::new());
    let adding = RwSignal::new(false);
    let deleting = RwSignal::new(None::<GitConfigEntryDto>);
    // Índice de la entrada en edición dentro del ámbito y su valor nuevo.
    let editing = RwSignal::new(None::<usize>);
    let edit_value = RwSignal::new(String::new());
    let saving = RwSignal::new(false);

    Effect::new(move |_| {
        if repo.get().is_none() && scope.get_untracked() == GitConfigScope::Local {
            scope.set(GitConfigScope::Global);
        }
    });
    Effect::new(move |_| {
        scope.track();
        editing.set(None);
    });

    let reload = move || {
        data.reload();
        tools.reload();
    };
    let write = move |key: String, value: String, after: Option<Callback<()>>| {
        saving.set(true);
        let msg = SetGitConfig {
            repo: repo.get_untracked(),
            scope: scope.get_untracked(),
            key: key.clone(),
            value,
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("git_config.saved"), Some(key));
                    if let Some(after) = after {
                        after.try_run(());
                    }
                    reload();
                }
                Err(e) => store.report(&e, &t("git_config.save_failed")),
            }
            saving.try_set(false);
        });
    };

    let tab_global = unique_id("git-config-tab");
    let tab_local = unique_id("git-config-tab");
    let panel_id = unique_id("git-config-panel");
    let tab_panel = panel_id.clone();
    let tab = move |s: GitConfigScope, id: String| {
        let panel = tab_panel.clone();
        view! {
            <button
                id=id
                role="tab"
                class=move || if scope.get() == s { "git-config-tab active" } else { "git-config-tab" }
                data-scope=move || if s == GitConfigScope::Global { "global" } else { "local" }
                aria-selected=move || (scope.get() == s).to_string()
                aria-controls=panel
                tabindex=move || if scope.get() == s { "0" } else { "-1" }
                disabled=move || { s == GitConfigScope::Local && repo.get().is_none() }
                on:click=move |_| scope.set(s)
            >
                <span class="icon">
                    <Icon name=if s == GitConfigScope::Global { "user" } else { "folder" } />
                </span>
                {move || scope_label(s)}
                {move || {
                    (s == GitConfigScope::Local)
                        .then(|| repo.get())
                        .flatten()
                        .map(|r| view! { <span class="mono git-config-tab-repo">{folder_name(&r)}</span> })
                }}
            </button>
        }
    };
    let on_tabs_key = move |e: leptos::ev::KeyboardEvent| {
        if !matches!(
            e.key().as_str(),
            "ArrowLeft" | "ArrowRight" | "Home" | "End"
        ) {
            return;
        }
        if repo.get_untracked().is_none() {
            return;
        }
        e.prevent_default();
        let next = match (e.key().as_str(), scope.get_untracked()) {
            ("Home", _) => GitConfigScope::Global,
            ("End", _) => GitConfigScope::Local,
            (_, GitConfigScope::Global) => GitConfigScope::Local,
            (_, GitConfigScope::Local) => GitConfigScope::Global,
        };
        scope.set(next);
        let id = if next == GitConfigScope::Global {
            "global"
        } else {
            "local"
        };
        if let Some(el) = document()
            .query_selector(&format!(".git-config-tab[data-scope='{id}']"))
            .ok()
            .flatten()
            .and_then(|el| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(el).ok())
        {
            let _ = el.focus();
        }
    };

    let conflicts = move || {
        let d = data.data.get()?;
        if d.conflicts.is_empty() {
            return None;
        }
        Some(view! {
            <div class="git-config-conflicts">
                <Callout kind="warn">
                    <strong>{move || t("git_config.conflicts_title")}</strong>
                    <ul class="git-config-conflict-list">
                        {d.conflicts
                            .into_iter()
                            .map(|c| {
                                view! {
                                    <li data-key=c.key.clone()>
                                        <span class="mono">{c.key.clone()}</span>
                                        ": "
                                        {tf(
                                            "git_config.conflict_line",
                                            &[("global", c.global_value.clone()), ("local", c.local_value.clone())],
                                        )}
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                </Callout>
            </div>
        })
    };

    let tool_options = move |key: &'static str| -> Vec<ExternalToolDto> {
        tools
            .data
            .with(|d| {
                d.as_ref().map(|d| {
                    if key == "diff.tool" {
                        d.diff_tools.clone()
                    } else {
                        d.merge_tools.clone()
                    }
                })
            })
            .unwrap_or_default()
    };

    let shortcut_row = move |key: &'static str, control: ShortcutControl| {
        let id = unique_id("git-config-shortcut");
        let current = move || {
            data.data
                .with(|d| d.as_ref().and_then(|d| scope_value(d, scope.get(), key)))
        };
        let effective = move || {
            data.data.with(|d| {
                d.as_ref().and_then(|d| effective_for(d, key)).map(|e| {
                    tf(
                        "git_config.effective_value",
                        &[
                            ("value", e.value.clone()),
                            ("scope", scope_name_label(&e.scope)),
                        ],
                    )
                })
            })
        };
        let on_select = move |e: leptos::ev::Event| {
            let value = event_target_value(&e);
            if !value.is_empty() && current().as_deref() != Some(value.as_str()) {
                write(key.to_string(), value, None);
            }
        };
        let placeholder = move || {
            view! {
                <option value="" disabled=true selected=move || current().is_none()>
                    {move || t("git_config.not_set_here")}
                </option>
            }
        };
        let control_view = match control {
            ShortcutControl::Choice(values) => view! {
                <select
                    id=id.clone()
                    class="select git-config-shortcut-input"
                    disabled=move || saving.get()
                    on:change=on_select
                >
                    {placeholder}
                    {values
                        .iter()
                        .map(|v| {
                            let v = *v;
                            view! { <option value=v selected=move || current().as_deref() == Some(v)>{v}</option> }
                        })
                        .collect_view()}
                </select>
            }
            .into_any(),
            ShortcutControl::Tool => view! {
                <select
                    id=id.clone()
                    class="select git-config-shortcut-input"
                    disabled=move || saving.get()
                    on:change=on_select
                >
                    {placeholder}
                    {move || {
                        let mut list = tool_options(key);
                        if let Some(cur) = current().filter(|c| !list.iter().any(|t| &t.name == c)) {
                            list.insert(0, ExternalToolDto { name: cur, ..Default::default() });
                        }
                        list.sort_by_key(|t| !t.available);
                        list.into_iter()
                            .map(|tool| {
                                let name = tool.name.clone();
                                let selected = current().as_deref() == Some(name.as_str());
                                let label = if tool.available {
                                    name.clone()
                                } else {
                                    tf("git_config.tool_not_installed", &[("tool", name.clone())])
                                };
                                view! { <option value=name selected=selected>{label}</option> }
                            })
                            .collect_view()
                    }}
                </select>
            }
            .into_any(),
            ShortcutControl::Text => {
                let draft = RwSignal::new(String::new());
                Effect::new(move |_| draft.set(current().unwrap_or_default()));
                let save = move || {
                    let value = draft.get_untracked();
                    if !value.trim().is_empty() && current().as_deref() != Some(value.as_str()) {
                        write(key.to_string(), value, None);
                    }
                };
                view! {
                    <div class="row git-config-text">
                        <input
                            id=id.clone()
                            class="input mono git-config-shortcut-input"
                            prop:value=move || draft.get()
                            placeholder=move || t("git_config.not_set_here")
                            on:input=move |e| draft.set(event_target_value(&e))
                            on:keydown=move |e| {
                                if e.key() == "Enter" {
                                    save();
                                }
                            }
                        />
                        <button
                            class="btn sm git-config-shortcut-save"
                            aria-label=tf("git_config.save_key_aria", &[("key", key.to_string())])
                            disabled=move || {
                                saving.get() || draft.get().trim().is_empty()
                                    || current().as_deref() == Some(draft.get().as_str())
                            }
                            on:click=move |_| save()
                        >
                            {move || t("common.save")}
                        </button>
                    </div>
                }
                .into_any()
            }
        };
        view! {
            <div class="git-config-shortcut" data-key=key>
                <label class="mono git-config-shortcut-key" for=id>{key}</label>
                {control_view}
                <span class="muted git-config-effective">
                    {move || effective().unwrap_or_else(|| t("git_config.not_set"))}
                </span>
            </div>
        }
    };

    let no_tools = move || {
        tools.data.with(|d| {
            d.as_ref().is_some_and(|d| {
                !d.diff_tools.iter().any(|t| t.available)
                    && !d.merge_tools.iter().any(|t| t.available)
            })
        })
    };

    let entry_row = move |(index, entry): (usize, GitConfigEntryDto)| {
        let key = StoredValue::new(entry.key.clone());
        let stored = StoredValue::new(entry.clone());
        let is_editing = move || editing.get() == Some(index);
        let sensitive = entry.sensitive;
        let start_edit = move |_| {
            edit_value.set(if sensitive {
                String::new()
            } else {
                stored.with_value(|e| e.value.clone())
            });
            editing.set(Some(index));
        };
        let save_edit = move || {
            let value = edit_value.get_untracked();
            if sensitive && value.is_empty() {
                return;
            }
            write(
                key.get_value(),
                value,
                Some(Callback::new(move |()| {
                    editing.set(None);
                })),
            );
        };
        let value_id = unique_id("git-config-value");
        view! {
            <li
                class=if entry.effective { "git-config-entry" } else { "git-config-entry overridden" }
                data-key=entry.key.clone()
            >
                <div class="git-config-entry-head">
                    <span class="mono git-config-key">{entry.key.clone()}</span>
                    {entry.sensitive.then(|| view! {
                        <span class="badge git-config-redacted">
                            <span class="icon"><Icon name="lock" /></span>
                            {move || t("git_config.redacted")}
                        </span>
                    })}
                    {entry.read_only.then(|| view! {
                        <span class="badge git-config-read-only">{move || t("git_config.read_only")}</span>
                    })}
                    {(!entry.effective).then(|| view! {
                        <span class="badge git-config-overridden" title=move || t("git_config.overridden_hint")>
                            {move || t("git_config.overridden")}
                        </span>
                    })}
                </div>
                <Show
                    when=is_editing
                    fallback=move || {
                        view! {
                            <span class="mono git-config-value">
                                {stored.with_value(|e| {
                                    if e.value.is_empty() { t("git_config.empty_value") } else { e.value.clone() }
                                })}
                            </span>
                        }
                    }
                >
                    <div class="row git-config-edit">
                        <label class="sr-only" for=value_id.clone()>
                            {tf("git_config.new_value_for", &[("key", key.get_value())])}
                        </label>
                        <input
                            id=value_id.clone()
                            class="input mono git-config-edit-input"
                            type=if sensitive { "password" } else { "text" }
                            autocomplete="off"
                            placeholder=move || if sensitive { t("git_config.new_secret_placeholder") } else { String::new() }
                            prop:value=move || edit_value.get()
                            on:input=move |e| edit_value.set(event_target_value(&e))
                            on:keydown=move |e| match e.key().as_str() {
                                "Enter" => save_edit(),
                                "Escape" => editing.set(None),
                                _ => {}
                            }
                        />
                        <button
                            class="btn sm primary git-config-edit-save"
                            disabled=move || { saving.get() || (sensitive && edit_value.get().is_empty()) }
                            on:click=move |_| save_edit()
                        >
                            {move || t("common.save")}
                        </button>
                        <button class="btn sm ghost" on:click=move |_| editing.set(None)>
                            {move || t("common.cancel")}
                        </button>
                    </div>
                    {sensitive.then(|| view! {
                        <span class="muted git-config-secret-hint">{move || t("git_config.secret_hint")}</span>
                    })}
                </Show>
                <span class="muted ellipsis git-config-origin" title=entry.origin.clone()>
                    {entry.origin.clone()}
                </span>
                {(!entry.read_only).then(|| view! {
                    <div class="row git-config-actions">
                        <button
                            class="btn ghost sm git-config-edit-btn"
                            aria-label=tf("git_config.edit_aria", &[("key", key.get_value())])
                            title=move || t("git_config.edit")
                            on:click=start_edit
                        >
                            <span class="icon"><Icon name="pencil" /></span>
                        </button>
                        <button
                            class="btn ghost sm git-config-delete-btn"
                            aria-label=tf("git_config.delete_aria", &[("key", key.get_value())])
                            title=move || t("git_config.delete")
                            on:click=move |_| deleting.set(Some(stored.get_value()))
                        >
                            <span class="icon"><Icon name="trash" /></span>
                        </button>
                    </div>
                })}
            </li>
        }
    };

    let entries = move || {
        let list = data.data.with(|d| {
            d.as_ref()
                .map(|d| filter_entries(scope_entries(d, scope.get()), &query.get()))
                .unwrap_or_default()
        });
        if list.is_empty() {
            let title = if query.with(|q| q.trim().is_empty()) {
                t("git_config.empty")
            } else {
                t("git_config.no_matches")
            };
            return view! { <Empty title=title icon="gear" /> }.into_any();
        }
        view! {
            <ul class="git-config-list" aria-label=move || t("git_config.entries")>
                {list.into_iter().enumerate().map(entry_row).collect_view()}
            </ul>
        }
        .into_any()
    };

    view! {
        <div class="col git-config" style="gap: 18px">
            <ViewHeader
                icon="file-text" title=move || t("settings.git_config_section")
                description=Signal::derive(move || Some(t("git_config.intro")))
            />
            <div class="row git-config-scope">
                <div
                    class="git-config-tabs"
                    role="tablist"
                    aria-label=move || t("git_config.scope_aria")
                    on:keydown=on_tabs_key
                >
                    {tab(GitConfigScope::Global, tab_global.clone())}
                    {tab(GitConfigScope::Local, tab_local.clone())}
                </div>
                <Show when=move || repo.get().is_none()>
                    <span class="muted git-config-no-repo">{move || t("git_config.no_repo")}</span>
                </Show>
            </div>
            <div
                id=panel_id.clone()
                class="col git-config-panel"
                role="tabpanel"
                aria-labelledby=move || if scope.get() == GitConfigScope::Global { tab_global.clone() } else { tab_local.clone() }
            >
                {move || data.error.get().map(|e| view! { <Callout kind="danger">{e.message}</Callout> })}
                {conflicts}
                <section class="git-config-card git-config-shortcuts" aria-labelledby="git-config-shortcuts-title">
                    <h3 id="git-config-shortcuts-title">{move || t("git_config.shortcuts")}</h3>
                    <p class="muted">
                        {move || tf("git_config.shortcuts_hint", &[("scope", scope_label(scope.get()))])}
                    </p>
                    <div class="git-config-shortcut-grid">
                        {SHORTCUTS
                            .into_iter()
                            .map(|(key, control)| shortcut_row(key, control))
                            .collect_view()}
                    </div>
                    <Show when=no_tools>
                        <Callout kind="info">{move || t("git_config.no_tools")}</Callout>
                    </Show>
                </section>
                <section class="git-config-card" aria-labelledby="git-config-entries-title">
                    <div class="row git-config-toolbar">
                        <h3 id="git-config-entries-title" class="grow">{move || t("git_config.entries")}</h3>
                        <input
                            type="search"
                            class="input git-config-search"
                            placeholder=move || t("git_config.search")
                            aria-label=move || t("git_config.search")
                            prop:value=move || query.get()
                            on:input=move |e| query.set(event_target_value(&e))
                        />
                        <button class="btn primary sm git-config-add" on:click=move |_| adding.set(true)>
                            <span class="icon"><Icon name="plus" /></span>
                            {move || format!(" {}", t("git_config.add"))}
                        </button>
                    </div>
                    {entries}
                </section>
            </div>
            {move || {
                adding.get().then(|| view! {
                    <AddKeyDialog
                        repo=repo.get_untracked()
                        scope=scope.get_untracked()
                        on_close=move |()| adding.set(false)
                        on_done=move |()| {
                            adding.set(false);
                            reload();
                        }
                    />
                })
            }}
            {move || {
                deleting.get().map(|entry| view! {
                    <DeleteKeyWizard
                        repo=repo.get_untracked()
                        scope=scope.get_untracked()
                        entry=entry
                        on_close=move |()| deleting.set(None)
                        on_done=move |()| {
                            deleting.set(None);
                            reload();
                        }
                    />
                })
            }}
        </div>
    }
}

/// F-39.2: alta de una clave en el ámbito actual con validación de sintaxis.
#[component]
fn AddKeyDialog(
    repo: Option<String>,
    scope: GitConfigScope,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let key = RwSignal::new(String::new());
    let value = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let repo = StoredValue::new(repo);
    let key_id = unique_id("git-config-new-key");
    let value_id = unique_id("git-config-new-value");
    let key_error = move || {
        let k = key.get();
        (!k.trim().is_empty() && !key_looks_valid(&k)).then(|| t("git_config.invalid_key"))
    };
    let can_save = move || key_looks_valid(&key.get()) && !busy.get();
    let save = move || {
        if !can_save() {
            return;
        }
        busy.set(true);
        let msg = SetGitConfig {
            repo: repo.get_value(),
            scope,
            key: key.get_untracked().trim().to_string(),
            value: value.get_untracked(),
        };
        let name = msg.key.clone();
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("git_config.added"), Some(name));
                    on_done.try_run(());
                }
                Err(e) => store.report(&e, &t("git_config.save_failed")),
            }
            busy.try_set(false);
        });
    };
    view! {
        <Dialog
            title=Signal::derive(move || t("git_config.add_title"))
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn" on:click=move |_| on_close.run(())>{move || t("common.cancel")}</button>
                    <button class="btn primary git-config-add-confirm" disabled=move || !can_save() on:click=move |_| save()>
                        {move || t("git_config.add")}
                    </button>
                }
                .into_any()
            })
        >
            <div class="col git-config-add-form" style="gap: 12px">
                <p class="muted">{tf("git_config.add_scope", &[("scope", scope_label(scope))])}</p>
                <Field
                    label=move || t("git_config.key")
                    html_for=key_id.clone()
                    error=Signal::derive(key_error)
                    help=move || t("git_config.key_help")
                >
                    <input
                        id=key_id.clone()
                        class="input mono git-config-new-key"
                        class:invalid=move || key_error().is_some()
                        aria-invalid=move || key_error().is_some().to_string()
                        placeholder="pull.rebase"
                        autocomplete="off"
                        prop:value=move || key.get()
                        on:input=move |e| key.set(event_target_value(&e))
                    />
                </Field>
                <Field label=move || t("git_config.value") html_for=value_id.clone()>
                    <input
                        id=value_id.clone()
                        class="input mono git-config-new-value"
                        autocomplete="off"
                        prop:value=move || value.get()
                        on:input=move |e| value.set(event_target_value(&e))
                        on:keydown=move |e| {
                            if e.key() == "Enter" {
                                save();
                            }
                        }
                    />
                </Field>
            </div>
        </Dialog>
    }
}

/// F-39.2: borrado con resumen (clave, ámbito, archivo y comando) y confirmación.
#[component]
fn DeleteKeyWizard(
    repo: Option<String>,
    scope: GitConfigScope,
    entry: GitConfigEntryDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let key = StoredValue::new(entry.key.clone());
    let repo = StoredValue::new(repo);
    let execute = move || {
        busy.set(true);
        let msg = UnsetGitConfig {
            repo: repo.get_value(),
            scope,
            key: key.get_value(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("git_config.deleted"), key.try_get_value());
                    on_done.try_run(());
                }
                Err(e) => store.report(&e, &t("git_config.delete_failed")),
            }
            busy.try_set(false);
        });
    };
    view! {
        <Wizard
            title=tf("git_config.delete_title", &[("key", entry.key.clone())])
            steps=vec![ts("wizard.step_confirm")]
            step=Signal::derive(|| 0usize)
            on_close=on_close
            on_next=move |()| execute()
            next_danger=Signal::derive(|| true)
            next_label=Signal::derive(move || Some(t("git_config.delete")))
            busy=Signal::derive(move || busy.get())
        >
            <div class="col git-config-delete-summary" style="gap: 10px">
                <p>{move || t("git_config.delete_summary")}</p>
                <dl class="git-config-summary">
                    <dt>{move || t("git_config.key")}</dt>
                    <dd class="mono">{entry.key.clone()}</dd>
                    <dt>{move || t("git_config.scope")}</dt>
                    <dd>{scope_label(scope)}</dd>
                    <dt>{move || t("git_config.origin")}</dt>
                    <dd class="mono">{entry.origin.clone()}</dd>
                </dl>
                <CommandPreview>{unset_command(scope, &entry.key)}</CommandPreview>
                <Callout kind="warn">{move || t("git_config.delete_warning")}</Callout>
            </div>
        </Wizard>
    }
}
