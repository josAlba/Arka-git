//! F-17.2–F-17.4: panel «Salud» del repositorio (almacén, remotos, worktrees, fsck y mantenimiento).

use arka_contract::{
    Fetch, FsckFindingDto, FsckReportDto, MaintenanceStatusDto, Message, PruneRemote,
    PruneWorktrees, RunMaintenance, StaleRemoteBranchDto, StartMaintenance, StopMaintenance,
    VcFsck, VcMaintenanceStatus, VcRepoHealth,
};
use leptos::prelude::*;

use super::wizards::optimize::OptimizeWizard;
use crate::components::ui::{Callout, CommandPreview, Dialog};
use crate::format::format_size;
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::{Cancel, call, stream};
use crate::store::Store;
use crate::util::{spawn, use_async};

/// Acción que puede pedir confirmación antes de ejecutarse.
#[derive(Clone, PartialEq, Eq)]
enum Action {
    FetchPrune,
    PruneRemote(String),
    PruneWorktrees,
    RunMaintenance,
    StartMaintenance,
    StopMaintenance,
    Fsck,
}

impl Action {
    fn id(&self) -> &'static str {
        match self {
            Action::FetchPrune => "fetch",
            Action::PruneRemote(_) => "prune",
            Action::PruneWorktrees => "worktrees",
            Action::RunMaintenance => "run",
            Action::StartMaintenance => "start",
            Action::StopMaintenance => "stop",
            Action::Fsck => "fsck",
        }
    }

    fn needs_confirmation(&self) -> bool {
        matches!(
            self,
            Action::PruneRemote(_)
                | Action::PruneWorktrees
                | Action::StartMaintenance
                | Action::StopMaintenance
        )
    }
}

fn confirmation(action: &Action) -> (String, String, String, bool, String) {
    match action {
        Action::PruneRemote(remote) => (
            tf("health.prune_remote_title", &[("remote", remote.clone())]),
            tf("health.prune_remote_hint", &[("remote", remote.clone())]),
            format!("git remote prune {remote}"),
            false,
            t("health.prune_remote_button"),
        ),
        Action::PruneWorktrees => (
            t("health.prune_worktrees_title"),
            t("health.prune_worktrees_hint"),
            "git worktree prune -v".into(),
            false,
            "Limpiar".into(),
        ),
        Action::StartMaintenance => (
            t("health.start_maintenance_title"),
            t("health.start_maintenance_hint"),
            "git maintenance start".into(),
            false,
            t("health.schedule"),
        ),
        Action::StopMaintenance => (
            t("health.stop_maintenance_title"),
            t("health.stop_maintenance_hint"),
            "git maintenance stop".into(),
            true,
            t("common.stop"),
        ),
        _ => (
            String::new(),
            String::new(),
            String::new(),
            false,
            String::new(),
        ),
    }
}

/// Lanza un mensaje en streaming con registro y toast coherentes.
#[allow(clippy::too_many_arguments)]
fn stream_action<M, F>(
    msg: M,
    id: &'static str,
    busy: RwSignal<Option<&'static str>>,
    log: RwSignal<Vec<String>>,
    error: RwSignal<Option<String>>,
    cancel: StoredValue<Option<Cancel>>,
    store: Store,
    success: &'static str,
    failure: &'static str,
    on_ok: F,
) where
    M: Message + 'static,
    M::Output: 'static,
    F: FnOnce(M::Output) + 'static,
{
    busy.set(Some(id));
    log.set(Vec::new());
    error.set(None);
    let (fut, handle) = stream(msg, move |line| {
        log.try_update(|lines| {
            lines.push(line);
            if lines.len() > 201 {
                lines.drain(..lines.len() - 201);
            }
        });
    });
    cancel.set_value(Some(handle));
    spawn(async move {
        match fut.await {
            Ok(output) => {
                store.success(t(success), None);
                on_ok(output);
            }
            Err(e) => {
                error.try_set(Some(e.message.clone()));
                store.report(&e, &t(failure));
            }
        }
        busy.try_set(None);
        cancel.set_value(None);
    });
}

#[component]
fn FindingList(title: &'static str, items: Vec<FsckFindingDto>) -> impl IntoView {
    if items.is_empty() {
        return ().into_any();
    }
    view! {
        <div class="health-sub">
            <span class="muted">{title}</span>
            <ul class="health-list" aria-label=title>
                {items
                    .into_iter()
                    .map(|f| {
                        let detail = f
                            .message
                            .clone()
                            .unwrap_or_else(|| {
                                format!(
                                    "{} {}",
                                    f.object_type.clone().unwrap_or_else(|| "objeto".into()),
                                    f.hash
                                )
                            });
                        view! {
                            <li class="health-finding">
                                <code>{f.hash}</code>
                                <span class="muted">{detail}</span>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        </div>
    }
    .into_any()
}

#[component]
fn MessageList(title: &'static str, items: Vec<String>) -> impl IntoView {
    if items.is_empty() {
        return ().into_any();
    }
    view! {
        <div class="health-sub">
            <span class="muted">{title}</span>
            <ul class="health-list" aria-label=title>
                {items
                    .into_iter()
                    .map(|m| view! { <li class="health-finding">{m}</li> })
                    .collect_view()}
            </ul>
        </div>
    }
    .into_any()
}

fn fsck_view(report: FsckReportDto) -> impl IntoView {
    let problems = report.broken.len() + report.errors.len();
    view! {
        <div
            class=if report.ok { "health-pill ok" } else { "health-pill danger" }
            role="status"
            aria-live="polite"
        >
            {if report.ok {
                t("health.integrity_ok_title")
            } else {
                tf("health.integrity_problems", &[("n", problems.to_string())])
            }}
        </div>
        {report
            .ok
            .then(|| {
                view! {
                    <p class="muted health-hint">
                        {move || t("health.integrity_ok_hint")}
                    </p>
                }
            })}
        <FindingList title=ts("health.broken_objects") items=report.broken />
        <MessageList title=ts("health.errors") items=report.errors />
        <FindingList title=ts("health.dangling") items=report.dangling />
        <MessageList title=ts("health.warnings") items=report.warnings />
    }
}

#[component]
pub fn RepoHealthView(repo: String, #[prop(into)] on_changed: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let health = use_async(move || {
        call(VcRepoHealth {
            repo: path.get_value(),
        })
    });
    let maintenance = use_async(move || {
        call(VcMaintenanceStatus {
            repo: path.get_value(),
        })
    });
    let busy = RwSignal::new(None::<&'static str>);
    let log = RwSignal::new(Vec::<String>::new());
    let error = RwSignal::new(None::<String>);
    let fsck = RwSignal::new(None::<FsckReportDto>);
    let pending = RwSignal::new(None::<Action>);
    let optimize_open = RwSignal::new(false);
    let cancel = StoredValue::new(None::<Cancel>);
    let running = Signal::derive(move || busy.get().is_some());

    let reload = move || {
        health.reload();
        maintenance.reload();
    };
    let after_change = move || {
        health.reload();
        maintenance.reload();
        on_changed.run(());
    };

    let execute = move |action: Action| {
        let id = action.id();
        match action {
            Action::FetchPrune => stream_action(
                Fetch {
                    repo: path.get_value(),
                    unattended: false,
                },
                id,
                busy,
                log,
                error,
                cancel,
                store,
                "health.remotes_updated",
                "health.remotes_update_failed",
                move |()| after_change(),
            ),
            Action::PruneRemote(remote) => stream_action(
                PruneRemote {
                    repo: path.get_value(),
                    remote,
                },
                id,
                busy,
                log,
                error,
                cancel,
                store,
                "health.pruned",
                "health.prune_failed",
                move |()| after_change(),
            ),
            Action::PruneWorktrees => stream_action(
                PruneWorktrees {
                    repo: path.get_value(),
                },
                id,
                busy,
                log,
                error,
                cancel,
                store,
                "health.worktrees_cleaned",
                "health.worktrees_clean_failed",
                move |()| after_change(),
            ),
            Action::RunMaintenance => stream_action(
                RunMaintenance {
                    repo: path.get_value(),
                },
                id,
                busy,
                log,
                error,
                cancel,
                store,
                "health.maintenance_run_done",
                "health.maintenance_run_failed",
                move |()| {
                    health.reload();
                    on_changed.run(());
                },
            ),
            Action::StartMaintenance => stream_action(
                StartMaintenance {
                    repo: path.get_value(),
                },
                id,
                busy,
                log,
                error,
                cancel,
                store,
                "health.maintenance_scheduled_done",
                "health.maintenance_schedule_failed",
                move |()| reload(),
            ),
            Action::StopMaintenance => stream_action(
                StopMaintenance {
                    repo: path.get_value(),
                },
                id,
                busy,
                log,
                error,
                cancel,
                store,
                "health.maintenance_stopped",
                "health.maintenance_stop_failed",
                move |()| reload(),
            ),
            Action::Fsck => stream_action(
                VcFsck {
                    repo: path.get_value(),
                },
                id,
                busy,
                log,
                error,
                cancel,
                store,
                "health.integrity_done",
                "health.integrity_failed",
                move |report| {
                    fsck.try_set(Some(report));
                },
            ),
        }
    };

    let start = move |action: Action| {
        if action.needs_confirmation() {
            pending.set(Some(action));
        } else {
            execute(action);
        }
    };
    let start_cb = Callback::new(move |action: Action| start(action));

    let issue_count = move || {
        health.data.with(|h| {
            h.as_ref().map_or(0, |h| {
                h.stale_remote_branches.len() + h.orphan_worktrees.len()
            })
        })
    };
    let stale_groups = Signal::derive(move || {
        health.data.with(|h| {
            let mut groups: Vec<(String, Vec<StaleRemoteBranchDto>)> = Vec::new();
            if let Some(h) = h {
                for branch in &h.stale_remote_branches {
                    match groups.iter_mut().find(|(r, _)| *r == branch.remote) {
                        Some((_, list)) => list.push(branch.clone()),
                        None => groups.push((branch.remote.clone(), vec![branch.clone()])),
                    }
                }
            }
            groups
        })
    });

    let object_card = move || {
        if let Some(e) = health.error.get() {
            return view! {
                <Callout kind="danger">
                    {move || t("health.load_failed")} {e.message}
                    <button class="btn sm" on:click=move |_| reload()>
                        {move || t("health.retry")}
                    </button>
                </Callout>
            }
            .into_any();
        }
        let Some(h) = health.data.get() else {
            return view! {
                <div class="muted row">
                    <span class="spinner"></span>
                    {move || t("health.loading")}
                </div>
            }
            .into_any();
        };
        let size = h.size;
        view! {
            <div class="health-big">{format_size(size.total_bytes)}</div>
            <div class="health-stat">
                <span class="muted">{move || t("health.loose_objects")}</span>
                <span><strong>{size.loose_objects}</strong> " · " {format_size(size.loose_size_bytes)}</span>
            </div>
            <div class="health-stat">
                <span class="muted">{move || t("health.packed_objects")}</span>
                <span>
                    <strong>{size.packed_objects}</strong>
                    " · " {size.packs} " packs · " {format_size(size.pack_size_bytes)}
                </span>
            </div>
            {(size.prune_packable + size.garbage_objects > 0)
                .then(|| {
                    view! {
                        <Callout kind="warn">
                            {move || tf("health.optimize_hint", &[("n", (size.prune_packable + size.garbage_objects).to_string())])}
                        </Callout>
                    }
                })}
            <div class="health-actions">
                <button
                    class="btn sm"
                    disabled=move || running.get()
                    on:click=move |_| optimize_open.set(true)
                    title=move || t("health.optimize_hint_aria")
                >
                    <Icon name="sparkle" /> {move || t("health.optimize")}
                </button>
            </div>
        }
            .into_any()
    };

    let remotes_card = move || {
        let Some(h) = health.data.get() else {
            return view! {
                <div class="muted row">
                    <span class="spinner"></span>
                    {move || t("health.remotes_checking")}
                </div>
            }
            .into_any();
        };
        let remotes = h.remotes.clone();
        let has_stale = !h.stale_remote_branches.is_empty();
        view! {
            <div class="health-stat">
                <span class="muted">{move || t("health.remotes_stale")}</span>
                <span>
                    <strong>{h.stale_remote_branches.len()}</strong>
                    " · "
                    {if remotes.is_empty() {
                        t("health.no_remotes")
                    } else {
                        remotes.join(", ")
                    }}
                </span>
            </div>
            {(!has_stale)
                .then(|| {
                    view! {
                        <p class="health-empty">
                            {move || t("health.remotes_none")}
                        </p>
                    }
                })}
            {move || {
                stale_groups
                    .get()
                    .into_iter()
                    .map(|(remote, branches)| {
                        let r = remote.clone();
                        let title = tf("health.prune_hint", &[("remote", r.clone())]);
                        view! {
                            <div class="health-row">
                                <div class="grow">
                                    <strong class="mono">{remote.clone()}</strong>
                                    <span class="muted">
                                        " · " {tf("health.stale_branches", &[("n", branches.len().to_string())])}
                                    </span>
                                    <ul class="health-list">
                                        {branches
                                            .into_iter()
                                            .map(|b| view! { <li class="mono ellipsis">{b.full_name}</li> })
                                            .collect_view()}
                                    </ul>
                                </div>
                                <button
                                    class="btn sm"
                                    disabled=move || running.get()
                                    on:click=move |_| start(Action::PruneRemote(r.clone()))
                                    title=title
                                >
                                    {move || {
                                        if busy.get() == Some("prune") {
                                            view! { <span class="spinner"></span> }.into_any()
                                        } else {
                                            view! { <Icon name="cloud" /> }.into_any()
                                        }
                                    }}
                                    {move || t("health.prune")}
                                </button>
                            </div>
                        }
                    })
                    .collect_view()
            }}
            <div class="health-actions">
                <button
                    class="btn sm"
                    disabled=move || running.get() || remotes.is_empty()
                    on:click=move |_| start(Action::FetchPrune)
                    title=move || t("health.fetch_prune_hint")
                >
                    {move || {
                        if busy.get() == Some("fetch") {
                            view! { <span class="spinner"></span> }.into_any()
                        } else {
                            view! { <Icon name="refresh" /> }.into_any()
                        }
                    }}
                    {move || t("health.fetch_prune")}
                </button>
            </div>
        }
            .into_any()
    };

    let worktrees_card = move || {
        let Some(h) = health.data.get() else {
            return view! {
                <div class="muted row">
                    <span class="spinner"></span>
                    {move || t("health.worktrees_checking")}
                </div>
            }
            .into_any();
        };
        let items = h.orphan_worktrees.clone();
        view! {
            <div class="health-stat">
                <span class="muted">{move || t("health.worktrees_orphans")}</span>
                <span><strong>{items.len()}</strong></span>
            </div>
            {if items.is_empty() {
                view! {
                    <p class="health-empty">
                        {move || t("health.worktrees_none")}
                    </p>
                }
                    .into_any()
            } else {
                view! {
                    <ul class="health-list">
                        {items
                            .iter()
                            .map(|w| {
                                view! {
                                    <li class="health-finding">
                                        <span class="mono ellipsis">{w.path.clone()}</span>
                                        {w
                                            .reason
                                            .clone()
                                            .map(|r| view! { <span class="muted">{r}</span> })}
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                    <div class="health-actions">
                        <button
                            class="btn sm"
                            disabled=move || running.get()
                            on:click=move |_| start(Action::PruneWorktrees)
                        >
                            {move || {
                                if busy.get() == Some("worktrees") {
                                    view! { <span class="spinner"></span> }.into_any()
                                } else {
                                    view! { <Icon name="close" /> }.into_any()
                                }
                            }}
                            {move || t("health.clean_orphans")}
                        </button>
                    </div>
                }
                    .into_any()
            }}
        }
        .into_any()
    };

    let maintenance_card = move || {
        if let Some(e) = maintenance.error.get() {
            return view! {
                <Callout kind="danger">
                    {move || t("health.maintenance_query_failed")} {e.message}
                </Callout>
            }
            .into_any();
        }
        let Some(status) = maintenance.data.get() else {
            return view! {
                <div class="muted row">
                    <span class="spinner"></span>
                    {move || t("health.maintenance_checking")}
                </div>
            }
            .into_any();
        };
        maintenance_status_view(status, start_cb, running, busy).into_any()
    };

    view! {
        <div class="health-view">
            <div class="health-head">
                <div>
                    <h2>
                        <Icon name="health" /> {move || t("health.title")}
                    </h2>
                    <p class="muted">
                        {move || t("health.subtitle")}
                    </p>
                </div>
                <div class="health-actions">
                    {move || {
                        (health.data.with(Option::is_some) && issue_count() > 0)
                            .then(|| {
                                view! {
                                    <span class="health-pill warn">
                                        {move || format!("{}{}", issue_count(), t("health.recommendations"))}
                                    </span>
                                }
                            })
                    }}
                    {move || {
                        (health.data.with(Option::is_some) && issue_count() == 0)
                            .then(|| view! { <span class="health-pill ok">{move || t("health.all_ok")}</span> })
                    }}
                    <button
                        class="btn sm"
                        disabled=move || running.get()
                        on:click=move |_| reload()
                        aria-label=move || t("health.refresh")
                    >
                        <Icon name="refresh" /> {move || t("common.refresh")}
                    </button>
                </div>
            </div>

            <div class="health-grid">
                <section class="health-card" aria-label=move || t("health.object_store")>
                    <h3><Icon name="layers" /> {move || t("health.object_store")}</h3>
                    {object_card}
                </section>
                <section class="health-card" aria-label=move || t("health.remotes_stale")>
                    <h3><Icon name="cloud" /> {move || t("health.remotes")}</h3>
                    {remotes_card}
                </section>
                <section class="health-card" aria-label=move || t("health.worktrees_orphans")>
                    <h3><Icon name="branch" /> {move || t("health.worktrees")}</h3>
                    {worktrees_card}
                </section>
                <section class="health-card" aria-label=move || t("health.maintenance")>
                    <h3><Icon name="gear" /> {move || t("health.maintenance")}</h3>
                    {maintenance_card}
                </section>
                <section class="health-card health-card-wide" aria-label=move || t("health.integrity")>
                    <h3><Icon name="health" /> {move || t("health.integrity_title")}</h3>
                    <p class="muted health-hint">
                        {move || t("health.integrity_hint")}
                    </p>
                    <div class="health-actions">
                        <button
                            class="btn sm"
                            disabled=move || running.get()
                            on:click=move |_| start(Action::Fsck)
                            aria-label=move || t("health.integrity_check_hint")
                        >
                            {move || {
                                if busy.get() == Some("fsck") {
                                    view! { <span class="spinner"></span> }.into_any()
                                } else {
                                    view! { <Icon name="health" /> }.into_any()
                                }
                            }}
                            {move || t("health.integrity_check")}
                        </button>
                    </div>
                    {move || {
                        (busy.get() == Some("fsck"))
                            .then(|| {
                                view! {
                                    <div class="muted row" role="status" aria-live="polite">
                                        <span class="spinner"></span>
                                        {move || t("health.verifying")}
                                    </div>
                                }
                            })
                    }}
                    {move || fsck.get().map(fsck_view)}
                </section>
            </div>

            {move || {
                error
                    .get()
                    .map(|e| {
                        view! {
                            <Callout kind="danger">{e}</Callout>
                        }
                    })
            }}
            <Show when=move || running.get()>
                <button
                    class="btn danger sm"
                    on:click=move |_| {
                        if let Some(handle) = cancel.get_value() {
                            handle.cancel();
                        }
                    }
                    aria-label=move || t("health.cancel_op_hint")
                >
                    {move || t("health.cancel_op")}
                </button>
            </Show>
            <Show when=move || !log.get().is_empty()>
                <details class="health-log" open=move || running.get()>
                    <summary class="muted" style="cursor: pointer">{move || t("health.log")}</summary>
                    <div class="progress-log">
                        {move || {
                            log.get()
                                .into_iter()
                                .map(|line| view! { <div>{line}</div> })
                                .collect_view()
                        }}
                    </div>
                </details>
            </Show>

            {move || {
                pending
                    .get()
                    .map(|action| {
                        let (title, description, command, danger, label) = confirmation(&action);
                        let run = action.clone();
                        view! {
                            <Dialog
                                title=title
                                on_close=move |()| pending.set(None)
                                footer=Box::new(move || {
                                    view! {
                                        <button
                                            class="btn ghost"
                                            disabled=move || running.get()
                                            on:click=move |_| pending.set(None)
                                        >
                                            {move || t("common.cancel")}
                                        </button>
                                        <div class="grow"></div>
                                        <button
                                            class=if danger { "btn danger solid" } else { "btn primary" }
                                            disabled=move || running.get()
                                            on:click=move |_| {
                                                pending.set(None);
                                                execute(run.clone());
                                            }
                                        >
                                            {label.clone()}
                                        </button>
                                    }
                                        .into_any()
                                })
                            >
                                <p>{description}</p>
                                <CommandPreview>{command}</CommandPreview>
                            </Dialog>
                        }
                    })
            }}

            {move || {
                optimize_open
                    .get()
                    .then(|| {
                        view! {
                            <OptimizeWizard
                                repo=path.get_value()
                                on_close=move |()| optimize_open.set(false)
                                on_done=move |()| after_change()
                            />
                        }
                    })
            }}
        </div>
    }
}

fn maintenance_status_view(
    status: MaintenanceStatusDto,
    start: Callback<Action>,
    running: Signal<bool>,
    busy: RwSignal<Option<&'static str>>,
) -> AnyView {
    if !status.supported {
        return view! {
            <Callout kind="warn">
                {move || t("health.maintenance_unavailable")}
                <code>"git maintenance"</code>
                {move || t("health.maintenance_unavailable_suffix")}
            </Callout>
        }
        .into_any();
    }
    view! {
        <div class=if status.enabled { "health-pill ok" } else { "health-pill warn" }>
            {if status.enabled {
                t("health.scheduled")
            } else {
                t("health.unscheduled")
            }}
        </div>
        <p class="muted health-hint">
            {move || t("health.maintenance_hint")}
        </p>
        {if status.tasks.is_empty() {
            view! {
                <p class="health-empty">
                    {move || t("health.maintenance_none")}
                </p>
            }
                .into_any()
        } else {
            view! {
                <ul class="health-list" aria-label=move || t("health.maintenance_tasks")>
                    {status
                        .tasks
                        .into_iter()
                        .map(|t| {
                            view! {
                                <li class="health-stat">
                                    <span class="mono">{t.name}</span>
                                    <span class="badge">{t.schedule}</span>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            }
                .into_any()
        }}
        <div class="health-actions">
            <button
                class="btn sm"
                disabled=move || running.get()
                on:click=move |_| start.run(Action::RunMaintenance)
                title=move || t("health.maintenance_run_hint")
            >
                {move || {
                    if busy.get() == Some("run") {
                        view! { <span class="spinner"></span> }.into_any()
                    } else {
                        view! { <Icon name="refresh" /> }.into_any()
                    }
                }}
                {move || t("health.maintenance_run")}
            </button>
            {if status.enabled {
                view! {
                    <button
                        class="btn sm danger"
                        disabled=move || running.get()
                        on:click=move |_| start.run(Action::StopMaintenance)
                    >
                        {move || t("health.maintenance_stop")}
                    </button>
                }
                    .into_any()
            } else {
                view! {
                    <button
                        class="btn sm primary"
                        disabled=move || running.get()
                        on:click=move |_| start.run(Action::StartMaintenance)
                    >
                        {move || t("health.schedule")}
                    </button>
                }
                    .into_any()
            }}
        </div>
    }
    .into_any()
}
