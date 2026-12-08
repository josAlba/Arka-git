//! F-26: pestaña «Submódulos» del repositorio (submódulos y Git LFS).
//!
//! Vista propia: no toca la pantalla de Salud ni sus estilos.

use arka_contract::{
    LfsPull, LfsStatusDto, SubmoduleChangeDto, SubmoduleDto, SubmoduleStateDto, SyncSubmodules,
    UpdateSubmodules, VcLfsStatus, VcSubmodules,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, Empty};
use crate::format::join_target;
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::{call, stream};
use crate::store::{Store, TerminalRequest};
use crate::util::{spawn, use_async};

use super::wizards::submodule::{AddSubmoduleWizard, RemoveSubmoduleWizard, SubmoduleRemoteWizard};

/// Diálogo abierto en la pestaña de submódulos.
#[derive(Clone)]
enum SubmoduleDialog {
    Add,
    Remove(String),
    Remote(String),
}

/// F-26.3: texto `↑a ↓b` frente a la rama remota (vacío si no se conoce).
fn tracking_label(s: &SubmoduleDto) -> Option<String> {
    match (s.ahead, s.behind) {
        (Some(a), Some(b)) => Some(format!("↑{a} ↓{b}")),
        _ => None,
    }
}

pub fn state_label(state: SubmoduleStateDto) -> String {
    match state {
        SubmoduleStateDto::Uninitialized => t("submodules.state_uninitialized"),
        SubmoduleStateDto::UpToDate => t("submodules.state_up_to_date"),
        SubmoduleStateDto::Modified => t("submodules.state_modified"),
        SubmoduleStateDto::CommitDiffers => t("submodules.state_commit_differs"),
        SubmoduleStateDto::Conflict => t("submodules.state_conflict"),
    }
}

fn state_class(state: SubmoduleStateDto) -> &'static str {
    match state {
        SubmoduleStateDto::Uninitialized => "submodule-state uninitialized",
        SubmoduleStateDto::UpToDate => "submodule-state ok",
        SubmoduleStateDto::Modified => "submodule-state modified",
        SubmoduleStateDto::CommitDiffers => "submodule-state differs",
        SubmoduleStateDto::Conflict => "submodule-state conflict",
    }
}

/// Texto corto para una fila de Cambios que es un submódulo (F-26.1).
pub fn change_label(change: &SubmoduleChangeDto) -> String {
    if change.commit_changed {
        t("submodules.change_commit")
    } else if change.modified {
        t("submodules.change_modified")
    } else {
        t("submodules.change_untracked")
    }
}

fn short(hash: &Option<String>) -> String {
    hash.as_deref()
        .map(|h| h.chars().take(7).collect())
        .unwrap_or_else(|| "—".into())
}

#[component]
pub fn RepoSubmodulesView(repo: String, #[prop(into)] on_changed: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let subs = use_async(move || {
        call(VcSubmodules {
            repo: path.get_value(),
        })
    });
    let lfs = use_async(move || {
        call(VcLfsStatus {
            repo: path.get_value(),
        })
    });
    let busy = RwSignal::new(false);
    let progress = RwSignal::new(String::new());
    let dialog = RwSignal::new(None::<SubmoduleDialog>);
    let reload = move || {
        subs.reload();
        lfs.reload();
        on_changed.run(());
    };

    let update = move |target: Option<String>| {
        busy.set(true);
        progress.set(String::new());
        let msg = UpdateSubmodules {
            repo: path.get_value(),
            path: target,
        };
        spawn(async move {
            let (fut, _cancel) = stream(msg, move |line| {
                progress.try_set(line);
            });
            match fut.await {
                Ok(()) => store.success(t("submodules.updated"), None),
                Err(e) => store.report(&e, &t("submodules.update_failed")),
            }
            busy.try_set(false);
            reload();
        });
    };
    let sync = move |target: Option<String>| {
        busy.set(true);
        let msg = SyncSubmodules {
            repo: path.get_value(),
            path: target,
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => store.success(t("submodules.synced"), None),
                Err(e) => store.report(&e, &t("submodules.sync_failed")),
            }
            busy.try_set(false);
            reload();
        });
    };
    let lfs_pull = move || {
        busy.set(true);
        progress.set(String::new());
        let msg = LfsPull {
            repo: path.get_value(),
        };
        spawn(async move {
            let (fut, _cancel) = stream(msg, move |line| {
                progress.try_set(line);
            });
            match fut.await {
                Ok(()) => store.success(t("lfs.pulled"), None),
                Err(e) => store.report(&e, &t("lfs.pull_failed")),
            }
            busy.try_set(false);
            reload();
        });
    };

    let submodule_rows = move || {
        subs.data.with(|s: &Option<Vec<SubmoduleDto>>| match s {
            None => view! { <Empty title=move || t("submodules.loading") /> }.into_any(),
            Some(list) if list.is_empty() => {
                view! { <div class="muted submodules-empty">{move || t("submodules.empty")}</div> }.into_any()
            }
            Some(list) => list
                .iter()
                .map(|s| {
                    let p_update = s.path.clone();
                    let p_sync = s.path.clone();
                    let open_path = join_target(&path.get_value(), &s.path);
                    let term_path = open_path.clone();
                    let term_label = s.path.clone();
                    let p_remote = s.path.clone();
                    let p_remove = s.path.clone();
                    let initialized = s.state != SubmoduleStateDto::Uninitialized;
                    let indent = format!("padding-left: calc(var(--space-3) + {}px)", s.depth * 20);
                    let tracking = tracking_label(s);
                    view! {
                        <li class="submodule-row" aria-label=s.path.clone() style=indent>
                            <Icon name="package" />
                            <div class="grow submodule-main">
                                <strong class="mono ellipsis">{s.path.clone()}</strong>
                                <span class="muted ellipsis" title=s.url.clone().unwrap_or_default()>
                                    {s.url.clone().unwrap_or_default()}
                                </span>
                            </div>
                            {(s.depth > 0)
                                .then(|| view! { <span class="badge submodule-nested">{move || t("submodules.nested")}</span> })}
                            {s.branch
                                .clone()
                                .map(|b| {
                                    view! {
                                        <span class="badge submodule-branch" title=move || t("submodules.branch_hint")>
                                            <Icon name="branch" />
                                            {format!(" {b}")}
                                        </span>
                                    }
                                })}
                            {tracking
                                .map(|label| {
                                    view! {
                                        <span class="submodule-tracking mono" title=move || t("submodules.tracking_hint")>
                                            {label}
                                        </span>
                                    }
                                })}
                            <span class="submodule-commits mono" title=move || t("submodules.commits_hint")>
                                {short(&s.expected_commit)} " / " {short(&s.current_commit)}
                            </span>
                            <span class=state_class(s.state)>{state_label(s.state)}</span>
                            <span class="submodule-actions">
                                <button
                                    class="btn ghost sm"
                                    disabled=move || busy.get()
                                    title=move || t("submodules.update_one")
                                    aria-label=move || t("submodules.update_one")
                                    on:click=move |_| update(Some(p_update.clone()))
                                >
                                    <Icon name="download" />
                                </button>
                                <button
                                    class="btn ghost sm"
                                    disabled=move || busy.get()
                                    title=move || t("submodules.sync_one")
                                    aria-label=move || t("submodules.sync_one")
                                    on:click=move |_| sync(Some(p_sync.clone()))
                                >
                                    <Icon name="refresh" />
                                </button>
                                <button
                                    class="btn ghost sm"
                                    disabled=move || busy.get() || !initialized
                                    title=move || t("submodules.remote_one")
                                    aria-label=move || t("submodules.remote_one")
                                    on:click=move |_| dialog.set(Some(SubmoduleDialog::Remote(p_remote.clone())))
                                >
                                    <Icon name="arrow-up" />
                                </button>
                                <button
                                    class="btn ghost sm"
                                    disabled=!initialized
                                    title=move || t("submodules.open")
                                    aria-label=move || t("submodules.open")
                                    on:click=move |_| store.open_repo(&open_path)
                                >
                                    <Icon name="external" />
                                </button>
                                <button
                                    class="btn ghost sm"
                                    disabled=!initialized
                                    title=move || t("submodules.open_terminal")
                                    aria-label=move || t("submodules.open_terminal")
                                    on:click=move |_| {
                                        let repo = path.get_value();
                                        store.request_terminal(
                                            &repo,
                                            TerminalRequest {
                                                worktree: term_path.clone(),
                                                branch: term_label.clone(),
                                                color: 0,
                                            },
                                        );
                                        // La carpeta del submódulo no es un worktree: sin «Mostrar
                                        // todas», su pestaña quedaría oculta.
                                        store.terminal_show_all(&repo).set(true);
                                    }
                                >
                                    <Icon name="terminal" />
                                </button>
                                <button
                                    class="btn ghost sm danger"
                                    disabled=move || busy.get()
                                    title=move || t("submodules.remove_one")
                                    aria-label=move || t("submodules.remove_one")
                                    on:click=move |_| dialog.set(Some(SubmoduleDialog::Remove(p_remove.clone())))
                                >
                                    <Icon name="trash" />
                                </button>
                            </span>
                        </li>
                    }
                })
                .collect_view()
                .into_any(),
        })
    };

    let lfs_section = move || {
        lfs.data.with(|l: &Option<LfsStatusDto>| {
            let Some(l) = l.clone() else {
                return view! { <Empty title=move || t("lfs.loading") /> }.into_any();
            };
            if !l.uses_lfs {
                return view! { <div class="muted submodules-empty">{move || t("lfs.not_used")}</div> }.into_any();
            }
            let pointers = l.files.iter().filter(|f| !f.downloaded).count();
            let installed = l.installed;
            view! {
                <Show when=move || !installed>
                    <Callout kind="warn">
                        <strong>{move || t("lfs.missing_title")}</strong>
                        " "
                        {move || t("lfs.missing_hint")}
                    </Callout>
                </Show>
                <div class="lfs-summary">
                    <span class="muted">{move || t("lfs.patterns")}</span>
                    {l.patterns.iter().map(|p| view! { <code class="lfs-pattern">{p.clone()}</code> }).collect_view()}
                    <div class="grow"></div>
                    {l.version.clone().map(|v| view! { <span class="muted lfs-version">{v}</span> })}
                    <button
                        class="btn primary sm lfs-pull"
                        disabled=move || busy.get() || !installed
                        on:click=move |_| lfs_pull()
                        title=move || t("lfs.pull_hint")
                    >
                        <Icon name="download" />
                        {move || format!(" {}", t("lfs.pull"))}
                    </button>
                </div>
                {(pointers > 0)
                    .then(|| view! { <Callout kind="info">{tf("lfs.pointers", &[("n", pointers.to_string())])}</Callout> })}
                <ul class="lfs-files">
                    {l.files
                        .iter()
                        .map(|f| {
                            view! {
                                <li class=if f.downloaded { "lfs-file" } else { "lfs-file pointer" }>
                                    <span class="mono ellipsis grow">{f.path.clone()}</span>
                                    <span class="mono muted">{f.oid.clone()}</span>
                                    <span class="badge">
                                        {if f.downloaded { t("lfs.downloaded") } else { t("lfs.pointer") }}
                                    </span>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            }
            .into_any()
        })
    };

    view! {
        <div class="submodules-view">
            <section class="submodules-section" aria-labelledby="submodules-title">
                <div class="submodules-head">
                    <h2 id="submodules-title" class="grow">{move || t("submodules.title")}</h2>
                    <button
                        class="btn submodules-add"
                        disabled=move || busy.get()
                        on:click=move |_| dialog.set(Some(SubmoduleDialog::Add))
                    >
                        <Icon name="plus" />
                        {move || format!(" {}", t("submodules.add"))}
                    </button>
                    <button class="btn" disabled=move || busy.get() on:click=move |_| sync(None)>
                        <Icon name="refresh" />
                        {move || format!(" {}", t("submodules.sync_all"))}
                    </button>
                    <button class="btn primary submodules-update" disabled=move || busy.get() on:click=move |_| update(None)>
                        <Icon name="download" />
                        {move || format!(" {}", t("submodules.update_all"))}
                    </button>
                </div>
                <Show when=move || busy.get() && !progress.get().is_empty()>
                    <div class="muted mono submodules-progress" role="status">{move || progress.get()}</div>
                </Show>
                <ul class="submodule-list">{submodule_rows}</ul>
            </section>
            <section class="submodules-section" aria-labelledby="lfs-title">
                <div class="submodules-head">
                    <h2 id="lfs-title" class="grow">{move || t("lfs.title")}</h2>
                </div>
                {lfs_section}
            </section>
            {move || {
                let close = Callback::new(move |()| dialog.set(None));
                let done = Callback::new(move |()| reload());
                dialog
                    .get()
                    .map(|d| match d {
                        SubmoduleDialog::Add => view! {
                            <AddSubmoduleWizard repo=path.get_value() on_close=close on_done=done />
                        }
                        .into_any(),
                        SubmoduleDialog::Remove(p) => view! {
                            <RemoveSubmoduleWizard repo=path.get_value() path=p on_close=close on_done=done />
                        }
                        .into_any(),
                        SubmoduleDialog::Remote(p) => view! {
                            <SubmoduleRemoteWizard repo=path.get_value() path=p on_close=close on_done=done />
                        }
                        .into_any(),
                    })
            }}
        </div>
    }
}
