//! F-29: pestaña «Hooks» del repositorio.
//!
//! Lista los hooks de la carpeta efectiva (`.git/hooks` o `core.hooksPath`) con su estado, quién
//! los gestiona y su última salida. Toda acción pide confirmación: activar/desactivar (renombrado
//! reversible), «Ejecutar ahora» e instalar el hook de ejemplo. El contenido se ve en solo lectura.

use arka_contract::{
    HookContentDto, HookDto, HookManagerDto, HookRunDto, HooksDto, InstallSampleHook, RunHook,
    SetHookEnabled, VcHookContent, VcHooks,
};
use leptos::prelude::*;

use crate::components::hook_output::HookOutput;
use crate::components::ui::{Callout, CommandPreview, Dialog, Empty, ViewHeader, Wizard};
use crate::entity_status::{HookStatus, hook_status};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::{copy_to_clipboard, relative_time, spawn, use_async};

/// Hooks que reciben un archivo con el mensaje de commit (se pide un mensaje de prueba).
const MESSAGE_HOOKS: [&str; 3] = ["commit-msg", "prepare-commit-msg", "applypatch-msg"];

pub fn manager_label(m: HookManagerDto) -> &'static str {
    match m {
        HookManagerDto::Husky => "husky",
        HookManagerDto::Lefthook => "lefthook",
        HookManagerDto::PreCommit => "pre-commit",
        HookManagerDto::Arka => "Arka",
    }
}

/// Acción pendiente de confirmar.
#[derive(Clone)]
enum HookAction {
    Toggle(HookDto),
    Run(HookDto),
    Install,
    LastRun(HookRunDto),
}

#[component]
pub fn RepoHooksView(
    repo: String,
    /// Repositorio de la pestaña (lleva los avisos de cambio; `repo` puede ser un worktree).
    request_repo: String,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let state = store.repo(&request_repo);
    let hooks = use_async(move || {
        // Un checkout, un pull o un cambio hecho fuera de Arka puede traer o quitar hooks.
        state.tick.track();
        state.status_tick.track();
        call(VcHooks {
            repo: path.get_value(),
        })
    });
    let action = RwSignal::new(None::<HookAction>);
    let content = RwSignal::new(None::<HookContentDto>);

    let open_content = move |name: String| {
        spawn(async move {
            match call(VcHookContent {
                repo: path.get_value(),
                name,
            })
            .await
            {
                Ok(c) => {
                    content.try_set(Some(c));
                }
                Err(e) => store.report(&e, &t("hooks.content_failed")),
            }
        });
    };

    let has_commit_msg = move || {
        hooks.data.with(|h| {
            h.as_ref()
                .is_some_and(|h| h.hooks.iter().any(|x| x.name == "commit-msg"))
        })
    };
    let install = move || {
        view! {
                        <button
                            class="btn primary hooks-install"
                            disabled=has_commit_msg
                            title=move || if has_commit_msg() { t("hooks.install_exists") } else { t("hooks.install_hint") }
                            on:click=move |_| action.set(Some(HookAction::Install))
                        >
                            <Icon name="plus" />
                            {move || format!(" {}", t("hooks.install"))}
                        </button>
        }
    };

    let rows = move || {
        hooks.data.with(|h: &Option<HooksDto>| match h {
            // El error ya se explica encima de la lista.
            None if hooks.error.with(Option::is_some) => ().into_any(),
            None => view! { <Empty title=move || t("hooks.loading") /> }.into_any(),
            Some(h) if h.hooks.is_empty() => view! {
                <li class="hooks-empty">
                    <div class="hooks-preview" aria-hidden="true">
                        <Icon name="terminal" /><Icon name="webhook" /><Icon name="commit" />
                    </div>
                    <h3>{move || t("hooks.empty")}</h3>
                    {h.dir_missing.then(|| h.hooks_path.clone()).flatten().map(|p| view! {
                        <p class="hooks-dir-missing">{move || tf("hooks.dir_missing", &[("path", p.clone())])}</p>
                    })}
                    <p>{move || t("hooks.example_description")}</p>
                    <code class="hooks-example"><Icon name="check" />{move || t("hooks.example_message")}</code>
                    {install()}
                </li>
            }
            .into_any(),
            Some(h) => h
                .hooks
                .iter()
                .map(|hook| {
                    let name = hook.name.clone();
                    let for_content = name.clone();
                    let for_copy = hook.path.clone();
                    let for_toggle = hook.clone();
                    let for_run = hook.clone();
                    let last = hook.last_run.clone();
                    let active = hook.active;
                    let runnable = hook.active && hook.executable;
                    view! {
                        <li class=if active { "hook-row" } else { "hook-row inactive" } aria-label=name.clone()>
                            <Icon name="webhook" />
                            <div class="grow hook-main">
                                <strong class="mono">{name.clone()}</strong>
                                <span class="muted mono ellipsis hook-path" title=hook.path.clone()>{hook.path.clone()}</span>
                            </div>
                            {hook.manager.map(|m| view! { <span class="badge hook-manager">{manager_label(m)}</span> })}
                            {match hook_status(active, hook.executable) {
                                HookStatus::NotExecutable => view! {
                                    <span
                                        class=HookStatus::NotExecutable.class()
                                        title=move || t("hooks.not_executable_hint")
                                    >
                                        {move || t("hooks.not_executable")}
                                    </span>
                                }
                                    .into_any(),
                                status => view! {
                                    <span class=status.class()>
                                        {if status == HookStatus::Active {
                                            t("hooks.active")
                                        } else {
                                            t("hooks.inactive")
                                        }}
                                    </span>
                                }
                                    .into_any(),
                            }}
                            {last
                                .map(|run| {
                                    let ok = run.exit_code == 0;
                                    let label = tf(
                                        "hooks.last_run",
                                        &[
                                            ("code", run.exit_code.to_string()),
                                            ("when", relative_time(&run.at)),
                                        ],
                                    );
                                    view! {
                                        <button
                                            class=if ok { "btn ghost sm hook-last ok" } else { "btn ghost sm hook-last failed" }
                                            title=move || t("hooks.last_run_hint")
                                            on:click=move |_| action.set(Some(HookAction::LastRun(run.clone())))
                                        >
                                            {label}
                                        </button>
                                    }
                                })}
                            <span class="hook-actions">
                                <button
                                    class="btn ghost sm hook-view"
                                    title=move || t("hooks.view_content")
                                    aria-label=move || t("hooks.view_content")
                                    on:click=move |_| open_content(for_content.clone())
                                >
                                    <Icon name="eye" />
                                </button>
                                <button
                                    class="btn ghost sm hook-copy"
                                    title=move || t("hooks.copy_path")
                                    aria-label=move || t("hooks.copy_path")
                                    on:click=move |_| {
                                        copy_to_clipboard(&for_copy);
                                        store.success(t("hooks.path_copied"), None);
                                    }
                                >
                                    <Icon name="copy" />
                                </button>
                                <button
                                    class="btn ghost sm hook-run"
                                    disabled=!runnable
                                    title=move || t("hooks.run_now")
                                    aria-label=move || t("hooks.run_now")
                                    on:click=move |_| action.set(Some(HookAction::Run(for_run.clone())))
                                >
                                    <Icon name="play" />
                                </button>
                                <button
                                    class="btn sm hook-toggle"
                                    on:click=move |_| action.set(Some(HookAction::Toggle(for_toggle.clone())))
                                >
                                    {if active { t("hooks.disable") } else { t("hooks.enable") }}
                                </button>
                            </span>
                        </li>
                    }
                })
                .collect_view()
                .into_any(),
        })
    };

    let header = move || {
        hooks.data.with(|h: &Option<HooksDto>| {
            h.clone().map(|h| {
                let old_git = !h.git_hook_run;
                let shadowed = h.shadowed.join(", ");
                // Con hooks a la vista, un README o un script auxiliar al lado es lo normal.
                let unrecognized = if h.hooks.is_empty() { h.unrecognized.join(", ") } else { String::new() };
                view! {
                    <div class="hooks-meta">
                        <Icon name="folder" />
                        <span class="muted">{move || t("hooks.dir")}</span>
                        <code class="hooks-dir" title=h.dir.clone()>{h.dir.clone()}</code>
                        <button class="icon-btn hooks-copy" title=move || t("hooks.copy_path")
                            aria-label=move || t("hooks.copy_path") on:click=move |_| {
                                copy_to_clipboard(&h.dir);
                                store.success(t("hooks.path_copied"), None);
                            }><Icon name="copy" /></button>
                        {h.hooks_path
                            .clone()
                            .map(|p| view! { <span class="badge" title=move || t("hooks.hooks_path_hint")>{format!("core.hooksPath = {p}")}</span> })}
                        {h.managers
                            .iter()
                            .map(|m| view! { <span class="badge hook-manager">{manager_label(*m)}</span> })
                            .collect_view()}
                    </div>
                    {(!shadowed.is_empty()).then(|| view! {
                        <Callout kind="warn">{move || tf("hooks.shadowed", &[("names", shadowed.clone())])}</Callout>
                    })}
                    {(!unrecognized.is_empty()).then(|| view! {
                        <Callout kind="info">{move || tf("hooks.unrecognized", &[("names", unrecognized.clone())])}</Callout>
                    })}
                    {old_git.then(|| view! { <Callout kind="info">{move || t("hooks.no_git_hook_run")}</Callout> })}
                }
            })
        })
    };

    let dialogs = move || {
        let close = Callback::new(move |()| action.set(None));
        let done = Callback::new(move |()| hooks.reload());
        action.get().map(|a| match a {
            HookAction::Toggle(hook) => view! { <ToggleHookWizard repo=path.get_value() hook=hook on_close=close on_done=done /> }.into_any(),
            HookAction::Run(hook) => {
                let git_hook_run = hooks.data.with_untracked(|h| h.as_ref().is_some_and(|h| h.git_hook_run));
                view! { <RunHookWizard repo=path.get_value() hook=hook git_hook_run=git_hook_run on_close=close on_done=done /> }.into_any()
            }
            HookAction::Install => {
                let dir = hooks.data.with_untracked(|h| h.as_ref().map(|h| h.dir.clone()).unwrap_or_default());
                view! { <InstallSampleWizard repo=path.get_value() dir=dir on_close=close on_done=done /> }.into_any()
            }
            HookAction::LastRun(run) => {
                let title = tf("hooks.last_run_title", &[("hook", run.hook.clone())]);
                view! {
                    <Dialog title=title on_close=close width=640>
                        <p class="muted">{relative_time(&run.at)}</p>
                        <HookOutput exit_code=run.exit_code duration_ms=run.duration_ms stdout=run.stdout stderr=run.stderr />
                    </Dialog>
                }
                .into_any()
            }
        })
    };

    let content_dialog = move || {
        content.get().map(|c| {
            let copy_path = c.path.clone();
            view! {
                <Dialog
                    title=tf("hooks.content_title", &[("hook", c.name.clone())])
                    on_close=move |()| content.set(None)
                    width=760
                    footer=Box::new(move || {
                        view! {
                            <button class="btn" on:click=move |_| {
                                copy_to_clipboard(&copy_path);
                                store.success(t("hooks.path_copied"), None);
                            }>
                                <Icon name="copy" />
                                {move || format!(" {}", t("hooks.copy_path"))}
                            </button>
                            <div class="grow"></div>
                            <button class="btn primary" on:click=move |_| content.set(None)>{move || t("common.close")}</button>
                        }
                            .into_any()
                    })
                >
                    <p class="muted mono hook-content-path">{c.path.clone()}</p>
                    <p class="muted">{move || t("hooks.read_only")}</p>
                    {c.truncated.then(|| view! { <Callout kind="info">{move || t("hooks.truncated")}</Callout> })}
                    <pre class="hook-content" aria-readonly="true">{c.content.clone()}</pre>
                </Dialog>
            }
        })
    };

    view! {
        <div class="hooks-view">
            <section class="hooks-section" aria-labelledby="hooks-title">
                <ViewHeader
                    title=move || t("hooks.title")
                    description=Signal::derive(move || Some(t("hooks.intro")))
                    icon="webhook"
                    class="hooks-head"
                    title_id="hooks-title"
                >
                    <button
                        class="btn hooks-refresh"
                        aria-label=move || t("common.refresh")
                        on:click=move |_| hooks.reload()
                    >
                        <Icon name="refresh" />
                        {move || t("common.refresh")}
                    </button>
                    <Show when=move || hooks.data.with(|data| data.as_ref().is_some_and(|h| !h.hooks.is_empty()))>
                        {install()}
                    </Show>
                </ViewHeader>
                {move || hooks.error.get().map(|e| view! { <Callout kind="danger">{e.message}</Callout> })}
                {header}
                <ul class="hook-list">{rows}</ul>
            </section>
            {dialogs}
            {content_dialog}
        </div>
    }
}

/// Confirmación de activar/desactivar (renombrado reversible `<hook>` ↔ `<hook>.disabled`).
#[component]
fn ToggleHookWizard(
    repo: String,
    hook: HookDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let enable = !hook.active;
    let name = hook.name.clone();
    let (from, to) = if enable {
        (format!("{name}.disabled"), name.clone())
    } else {
        (name.clone(), format!("{name}.disabled"))
    };
    let repo = StoredValue::new(repo);
    let name = StoredValue::new(name);
    let execute = move || {
        busy.set(true);
        let msg = SetHookEnabled {
            repo: repo.get_value(),
            name: name.get_value(),
            enabled: enable,
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(
                        if enable {
                            t("hooks.enabled_done")
                        } else {
                            t("hooks.disabled_done")
                        },
                        name.try_get_value(),
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("hooks.toggle_failed")),
            }
            busy.try_set(false);
        });
    };
    let title = if enable {
        tf("hooks.enable_title", &[("hook", name.get_value())])
    } else {
        tf("hooks.disable_title", &[("hook", name.get_value())])
    };
    view! {
        <Wizard
            title=title
            steps=vec![ts("wizard.step_confirm")]
            step=Signal::derive(|| 0usize)
            on_close=on_close
            on_next=move |()| execute()
            next_danger=Signal::derive(move || !enable)
            next_label=Signal::derive(move || Some(if enable { t("hooks.enable") } else { t("hooks.disable") }))
            busy=Signal::derive(move || busy.get())
        >
            <div class="hook-summary">
                <p>{if enable { t("hooks.enable_summary") } else { t("hooks.disable_summary") }}</p>
                <CommandPreview>{format!("{from} → {to}")}</CommandPreview>
                <p class="muted">{move || t("hooks.reversible")}</p>
            </div>
        </Wizard>
    }
}

/// «Ejecutar ahora»: confirma, ejecuta sin lanzar la operación git y muestra el resultado.
#[component]
fn RunHookWizard(
    repo: String,
    hook: HookDto,
    git_hook_run: bool,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let busy = RwSignal::new(false);
    let result = RwSignal::new(None::<HookRunDto>);
    let needs_message = MESSAGE_HOOKS.contains(&hook.name.as_str());
    let message = RwSignal::new(String::from("chore: prueba de hook desde Arka"));
    let repo = StoredValue::new(repo);
    let name = StoredValue::new(hook.name.clone());
    let command = if git_hook_run {
        if needs_message {
            format!("git hook run {} -- <mensaje>", hook.name)
        } else {
            format!("git hook run {}", hook.name)
        }
    } else {
        hook.path.clone()
    };
    let command = StoredValue::new(command);
    let execute = move || {
        if step.get_untracked() == 1 {
            on_close.run(());
            return;
        }
        busy.set(true);
        let msg = RunHook {
            repo: repo.get_value(),
            name: name.get_value(),
            message: needs_message.then(|| message.get_untracked()),
        };
        spawn(async move {
            match call(msg).await {
                Ok(run) => {
                    result.try_set(Some(run));
                    step.try_set(1);
                    on_done.try_run(());
                }
                Err(e) => store.report(&e, &t("hooks.run_failed")),
            }
            busy.try_set(false);
        });
    };
    view! {
        <Wizard
            title=tf("hooks.run_title", &[("hook", name.get_value())])
            steps=vec![ts("wizard.step_confirm"), ts("hooks.step_result")]
            step=step
            on_close=on_close
            on_next=move |()| execute()
            next_label=Signal::derive(move || {
                Some(if step.get() == 1 { t("common.close") } else { t("hooks.run_now") })
            })
            busy=Signal::derive(move || busy.get())
        >
            <Show
                when=move || step.get() == 0
                fallback=move || {
                    result
                        .get()
                        .map(|r| {
                            view! {
                                <div class="hook-run-result">
                                    <HookOutput exit_code=r.exit_code duration_ms=r.duration_ms stdout=r.stdout stderr=r.stderr />
                                </div>
                            }
                        })
                }
            >
                <div class="hook-summary">
                    <p>{move || t("hooks.run_summary")}</p>
                    <CommandPreview>{command.get_value()}</CommandPreview>
                    {(!git_hook_run).then(|| view! { <p class="muted">{move || t("hooks.run_direct")}</p> })}
                    {needs_message
                        .then(|| {
                            view! {
                                <label class="field">
                                    <span>{move || t("hooks.test_message")}</span>
                                    <input
                                        class="input hook-message"
                                        prop:value=move || message.get()
                                        on:input=move |e| message.set(event_target_value(&e))
                                    />
                                </label>
                            }
                        })}
                    <Callout kind="warn">{move || t("hooks.run_warning")}</Callout>
                </div>
            </Show>
        </Wizard>
    }
}

/// Instala el `commit-msg` de ejemplo (Conventional Commits) tras confirmar; nunca sobrescribe.
#[component]
fn InstallSampleWizard(
    repo: String,
    dir: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let repo = StoredValue::new(repo);
    let execute = move || {
        busy.set(true);
        spawn(async move {
            match call(InstallSampleHook {
                repo: repo.get_value(),
            })
            .await
            {
                Ok(()) => {
                    store.success(t("hooks.installed"), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("hooks.install_failed")),
            }
            busy.try_set(false);
        });
    };
    let sep = if dir.contains('\\') { '\\' } else { '/' };
    let target = format!("{}{sep}commit-msg", dir.trim_end_matches(['/', '\\']));
    view! {
        <Wizard
            title=move || t("hooks.install_title")
            steps=vec![ts("wizard.step_confirm")]
            step=Signal::derive(|| 0usize)
            on_close=on_close
            on_next=move |()| execute()
            next_label=Signal::derive(move || Some(t("hooks.install")))
            busy=Signal::derive(move || busy.get())
        >
            <div class="hook-summary">
                <p>{move || t("hooks.install_summary")}</p>
                <CommandPreview>{target}</CommandPreview>
                <p class="muted">{move || t("hooks.install_never_overwrites")}</p>
            </div>
        </Wizard>
    }
}
