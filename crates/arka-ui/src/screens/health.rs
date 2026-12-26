//! F-17.2–F-17.4: panel «Salud» del repositorio como dashboard a todo el ancho.
//!
//! Puntuación con anillo animado y comprobaciones, recomendaciones, almacén de objetos con
//! barra apilada, evolución diaria del tamaño, ramas remotas, worktrees, integridad (`git fsck`)
//! y mantenimiento programado. Toda la lógica de presentación vive en
//! [`crate::health_dashboard`]; aquí solo se pinta y se lanzan las acciones.

use arka_contract::{
    ClearStaleLock, Fetch, FsckFindingDto, FsckReportDto, MaintenanceStatusDto, Message,
    PruneRemote, PruneWorktrees, RecordRepoSizeSample, RepoHealthDto, RepoSizeSampleDto,
    RunMaintenance, StaleRemoteBranchDto, StartMaintenance, StopMaintenance, VcFsck,
    VcMaintenanceStatus, VcRepoHealth, VcRepoSizeHistory, VcWorktrees,
};
use leptos::prelude::*;

use super::home::CountUp;
use super::sparse::RepoSparseSection;
use super::wizards::optimize::OptimizeWizard;
use super::wizards::remove_all_worktrees::RemoveAllWorktreesWizard;
use crate::components::ui::{Callout, CommandPreview, Dialog, ErrorState, ViewHeader};
use crate::format::format_size;
use crate::health_dashboard::{
    self as hd, ChartBox, CheckKind, CheckState, HealthInput, HealthLevel, MaintenanceFrequency,
    RANGE_OPTIONS, Recommendation,
};
use crate::i18n::{t, tf, tp};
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
    ClearStaleLock,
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
            Action::ClearStaleLock => "lock",
        }
    }

    fn needs_confirmation(&self) -> bool {
        matches!(
            self,
            Action::PruneRemote(_)
                | Action::PruneWorktrees
                | Action::StartMaintenance
                | Action::StopMaintenance
                | Action::ClearStaleLock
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
            t("health.clean_orphans"),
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
        Action::ClearStaleLock => (
            t("health.clear_lock_title"),
            t("health.clear_lock_hint"),
            "rm \"$(git rev-parse --git-path index.lock)\"".into(),
            true,
            t("health.clear_lock"),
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

/// Claves i18n del aviso de éxito y de error de una acción de Salud.
///
/// Se declaran como literales en los campos para que el test de i18n las encuentre.
#[derive(Clone, Copy)]
struct ToastKeys {
    success_key: &'static str,
    failure_key: &'static str,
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
    toast: ToastKeys,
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
                store.success(t(toast.success_key), None);
                on_ok(output);
            }
            Err(e) => {
                error.try_set(Some(e.message.clone()));
                store.report(&e, &t(toast.failure_key));
            }
        }
        busy.try_set(None);
        cancel.set_value(None);
    });
}

#[component]
fn FindingList(#[prop(into)] title: Signal<String>, items: Vec<FsckFindingDto>) -> impl IntoView {
    if items.is_empty() {
        return ().into_any();
    }
    view! {
        <div class="health-sub">
            <span class="muted">{move || title.get()}</span>
            <ul class="health-list" aria-label=move || title.get()>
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
fn MessageList(#[prop(into)] title: Signal<String>, items: Vec<String>) -> impl IntoView {
    if items.is_empty() {
        return ().into_any();
    }
    view! {
        <div class="health-sub">
            <span class="muted">{move || title.get()}</span>
            <ul class="health-list" aria-label=move || title.get()>
                {items
                    .into_iter()
                    .map(|m| view! { <li class="health-finding">{m}</li> })
                    .collect_view()}
            </ul>
        </div>
    }
    .into_any()
}

fn fsck_details(report: FsckReportDto) -> impl IntoView {
    view! {
        <FindingList title=move || t("health.broken_objects") items=report.broken />
        <MessageList title=move || t("health.errors") items=report.errors />
        <FindingList title=move || t("health.dangling") items=report.dangling />
        <MessageList title=move || t("health.warnings") items=report.warnings />
    }
}

/// Icono de estado de una comprobación (con «pop» al aparecer).
fn state_icon(state: CheckState) -> impl IntoView {
    let icon = match state {
        CheckState::Ok => "check",
        CheckState::Warn | CheckState::Danger => "warn",
        CheckState::Unknown => "minus",
    };
    view! {
        <span class=format!("health-check-icon {}", state.class()) aria-hidden="true">
            <Icon name=icon />
        </span>
    }
}

fn check_label(kind: CheckKind) -> String {
    match kind {
        CheckKind::Integrity => t("health.check_integrity"),
        CheckKind::Remotes => t("health.check_remotes"),
        CheckKind::Worktrees => t("health.check_worktrees"),
        CheckKind::Maintenance => t("health.check_maintenance"),
    }
}

fn check_detail(kind: CheckKind, state: CheckState, count: u64) -> String {
    let n = count as usize;
    match (kind, state) {
        (CheckKind::Integrity, CheckState::Unknown) => t("health.integrity_unverified"),
        (CheckKind::Integrity, CheckState::Ok) => t("health.integrity_verified"),
        (CheckKind::Integrity, _) => tp(
            "health.integrity_problems_one",
            "health.integrity_problems_many",
            n,
        ),
        (CheckKind::Remotes, CheckState::Ok) => t("health.check_remotes_ok"),
        (CheckKind::Remotes, _) => tp("health.stale_branches_one", "health.stale_branches_many", n),
        (CheckKind::Worktrees, CheckState::Ok) => t("health.check_worktrees_ok"),
        (CheckKind::Worktrees, _) => tp(
            "health.check_worktrees_warn_one",
            "health.check_worktrees_warn_many",
            n,
        ),
        (CheckKind::Maintenance, CheckState::Ok) => t("health.check_maintenance_ok"),
        (CheckKind::Maintenance, _) => tp(
            "health.check_maintenance_warn_one",
            "health.check_maintenance_warn_many",
            n,
        ),
    }
}

fn recommendation_text(rec: Recommendation) -> String {
    match rec {
        Recommendation::BrokenObjects(n) => tp(
            "health.reco_broken_one",
            "health.reco_broken_many",
            n as usize,
        ),
        Recommendation::StaleBranches(n) => tp(
            "health.reco_stale_one",
            "health.reco_stale_many",
            n as usize,
        ),
        Recommendation::OrphanWorktrees(n) => tp(
            "health.reco_orphans_one",
            "health.reco_orphans_many",
            n as usize,
        ),
        Recommendation::Garbage(n) => tp(
            "health.reco_garbage_one",
            "health.reco_garbage_many",
            n as usize,
        ),
        Recommendation::LooseObjects(n) => tp(
            "health.reco_loose_one",
            "health.reco_loose_many",
            n as usize,
        ),
        Recommendation::ScheduleMaintenance => t("health.reco_schedule"),
        Recommendation::VerifyIntegrity => t("health.reco_verify"),
        Recommendation::AllGood => t("health.reco_all_good"),
    }
}

fn level_label(level: HealthLevel) -> String {
    match level {
        HealthLevel::Healthy => t("health.level_healthy"),
        HealthLevel::Attention => t("health.level_attention"),
        HealthLevel::Critical => t("health.level_critical"),
    }
}

/// Anillo de puntuación: se llena desde 0 y el número cuenta hacia arriba.
#[component]
fn ScoreRing(score: u8, level: HealthLevel) -> impl IntoView {
    let c = hd::ring_circumference();
    let style = format!(
        "--ring-c: {c:.2}; --ring-offset: {:.2}",
        hd::ring_offset(score)
    );
    let r = hd::RING_RADIUS.to_string();
    view! {
        <div
            class=format!("health-ring {}", level.class())
            style=style
            role="img"
            aria-label=tf("health.score_aria", &[("n", score.to_string())])
        >
            <svg viewBox="0 0 120 120" aria-hidden="true">
                <circle class="health-ring-track" cx="60" cy="60" r=r.clone() />
                <circle class="health-ring-value" cx="60" cy="60" r=r />
            </svg>
            <div class="health-ring-label">
                <strong>
                    <CountUp value=Signal::derive(move || u32::from(score)) /> " %"
                </strong>
                <span>{move || t("health.score")}</span>
            </div>
        </div>
    }
}

/// Gráfica de evolución del tamaño (o estado vacío si no hay al menos dos días).
fn trend_chart(samples: Vec<RepoSizeSampleDto>) -> AnyView {
    let frame = ChartBox::default();
    let Some(chart) = hd::size_chart(&samples, frame) else {
        let today = samples.last().map(|s| format_size(s.total_bytes));
        return view! {
            <div class="health-trend-empty">
                <Icon name="chart" />
                <strong>{move || t("health.trend_empty_title")}</strong>
                <p class="muted">{move || t("health.trend_empty_hint")}</p>
                {today
                    .map(|size| {
                        view! {
                            <span class="health-chip">
                                {move || tf("health.trend_today", &[("size", size.clone())])}
                            </span>
                        }
                    })}
            </div>
        }
        .into_any();
    };
    let delta = chart.delta_bytes;
    let delta_text = if delta >= 0 {
        format!("+{}", format_size(delta.unsigned_abs()))
    } else {
        format!("−{}", format_size(delta.unsigned_abs()))
    };
    let delta_class = if delta > 0 {
        "health-delta up"
    } else {
        "health-delta down"
    };
    let n = chart.points.len();
    // Etiquetas del eje X: todas si caben; si no, unas cinco repartidas.
    let every = n.div_ceil(6).max(1);
    let base = frame.height - frame.bottom;
    let right = (frame.width - frame.right).to_string();
    let left = frame.left.to_string();
    view! {
        <div class="health-trend-meta">
            <span class=delta_class>{delta_text}</span>
            <span class="muted">{move || tp("health.trend_samples_one", "health.trend_samples_many", n)}</span>
        </div>
        <svg
            class="health-chart"
            viewBox=format!("0 0 {} {}", frame.width, frame.height)
            role="img"
            aria-label=move || t("health.trend_title")
        >
            <defs>
                <linearGradient id="health-area-fill" x1="0" y1="0" x2="0" y2="1">
                    <stop offset="0%" class="health-area-stop-top" />
                    <stop offset="100%" class="health-area-stop-bottom" />
                </linearGradient>
            </defs>
            {chart
                .y_ticks
                .iter()
                .map(|(y, bytes)| {
                    let y = y.to_string();
                    view! {
                        <g class="health-chart-tick">
                            <line x1=left.clone() x2=right.clone() y1=y.clone() y2=y.clone() />
                            <text x=(frame.left - 8.0).to_string() y=y text-anchor="end" dy="0.32em">
                                {format_size(*bytes)}
                            </text>
                        </g>
                    }
                })
                .collect_view()}
            <path class="health-chart-area" d=chart.area.clone() />
            <path class="health-chart-line" d=chart.line.clone() pathLength="1" />
            {chart
                .points
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let label = (i % every == 0 || i + 1 == n)
                        .then(|| {
                            view! {
                                <text
                                    class="health-chart-x"
                                    x=p.x.to_string()
                                    y=(base + 18.0).to_string()
                                    text-anchor=if i == 0 {
                                        "start"
                                    } else if i + 1 == n {
                                        "end"
                                    } else {
                                        "middle"
                                    }
                                >
                                    {hd::short_day(&p.day)}
                                </text>
                            }
                        });
                    view! {
                        <circle
                            class="health-chart-dot"
                            cx=p.x.to_string()
                            cy=p.y.to_string()
                            r="3.5"
                            style=format!("--i: {i}")
                        >
                            <title>{format!("{} · {}", hd::short_day(&p.day), format_size(p.bytes))}</title>
                        </circle>
                        {label}
                    }
                })
                .collect_view()}
            <line class="health-chart-base" x1=left x2=right y1=base.to_string() y2=base.to_string() />
        </svg>
    }
    .into_any()
}

#[component]
pub fn RepoHealthView(
    repo: String,
    /// Repositorio base (worktree principal): F-16.8 lista y borra los worktrees desde él.
    request_repo: String,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let base = StoredValue::new(request_repo);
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
    let range = RwSignal::new(RANGE_OPTIONS[0]);
    let history = use_async(move || {
        call(VcRepoSizeHistory {
            repo: path.get_value(),
            days: range.get(),
        })
    });
    let busy = RwSignal::new(None::<&'static str>);
    let log = RwSignal::new(Vec::<String>::new());
    let error = RwSignal::new(None::<String>);
    let fsck = RwSignal::new(None::<FsckReportDto>);
    let pending = RwSignal::new(None::<Action>);
    let optimize_open = RwSignal::new(false);
    let remove_all_open = RwSignal::new(false);
    // F-16.8: cuántos worktrees secundarios hay, para ofrecer «Borrar todos».
    let worktrees = use_async(move || {
        call(VcWorktrees {
            repo: base.get_value(),
        })
    });
    let secondary_count = Signal::derive(move || {
        worktrees.data.with(|w| {
            w.as_ref()
                .map_or(0, |w| w.iter().filter(|w| !w.is_main).count())
        })
    });
    let cancel = StoredValue::new(None::<Cancel>);
    let running = Signal::derive(move || busy.get().is_some());
    let reco_open = RwSignal::new(false);
    let remotes_open = RwSignal::new(false);
    let worktrees_open = RwSignal::new(false);
    let integrity_open = RwSignal::new(false);

    // F-17.2: una muestra de tamaño al día alimenta la gráfica de evolución.
    let sample = move || {
        let Some(repo) = path.try_get_value() else {
            return;
        };
        spawn(async move {
            let _ = call(RecordRepoSizeSample { repo }).await;
            history.reload();
        });
    };
    sample();

    let reload = move || {
        health.reload();
        maintenance.reload();
        sample();
        worktrees.reload();
    };
    let after_change = move || {
        reload();
        on_changed.try_run(());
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
                ToastKeys {
                    success_key: "health.remotes_updated",
                    failure_key: "health.remotes_update_failed",
                },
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
                ToastKeys {
                    success_key: "health.pruned",
                    failure_key: "health.prune_failed",
                },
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
                ToastKeys {
                    success_key: "health.worktrees_cleaned",
                    failure_key: "health.worktrees_clean_failed",
                },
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
                ToastKeys {
                    success_key: "health.maintenance_run_done",
                    failure_key: "health.maintenance_run_failed",
                },
                move |()| after_change(),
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
                ToastKeys {
                    success_key: "health.maintenance_scheduled_done",
                    failure_key: "health.maintenance_schedule_failed",
                },
                move |()| maintenance.reload(),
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
                ToastKeys {
                    success_key: "health.maintenance_stopped",
                    failure_key: "health.maintenance_stop_failed",
                },
                move |()| maintenance.reload(),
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
                ToastKeys {
                    success_key: "health.integrity_done",
                    failure_key: "health.integrity_failed",
                },
                move |report| {
                    fsck.try_set(Some(report));
                },
            ),
            Action::ClearStaleLock => {
                busy.set(Some(id));
                error.set(None);
                let repo = path.get_value();
                spawn(async move {
                    match call(ClearStaleLock { repo }).await {
                        Ok(()) => {
                            store.success(t("health.clear_lock_done"), None);
                            after_change();
                        }
                        Err(e) => {
                            error.try_set(Some(e.message.clone()));
                            store.report(&e, &t("health.clear_lock_failed"));
                        }
                    }
                    busy.try_set(None);
                });
            }
        }
    };

    let start = move |action: Action| {
        if action.needs_confirmation() {
            pending.set(Some(action));
        } else {
            execute(action);
        }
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

    // Resumen derivado de los datos reales (puntuación, estado, comprobaciones y consejos).
    let summary = Memo::new(move |_| {
        health.data.with(|h| {
            h.as_ref().map(|h| {
                fsck.with(|f| {
                    maintenance.data.with(|m| {
                        let input = HealthInput {
                            health: h,
                            fsck: f.as_ref(),
                            maintenance: m.as_ref(),
                        };
                        (
                            hd::health_score(&input),
                            hd::health_level(&input),
                            hd::checks(&input),
                            hd::recommendations(&input),
                        )
                    })
                })
            })
        })
    });
    let refreshing = move || {
        busy.get().is_some()
            || (health.loading.get() && health.data.with(Option::is_some))
            || optimize_open.get()
    };

    let busy_icon = move |id: &'static str, icon: &'static str| {
        move || {
            if busy.get() == Some(id) {
                view! { <span class="spinner"></span> }.into_any()
            } else {
                view! { <Icon name=icon /> }.into_any()
            }
        }
    };

    // #268: mientras carga, skeleton; si el análisis ha fallado, un aviso (el error se
    // explica una sola vez arriba) en lugar de un skeleton eterno.
    let placeholder = move || {
        if health.error.with(Option::is_some) {
            view! { <p class="health-card-unavailable">{move || t("health.card_unavailable")}</p> }
                .into_any()
        } else {
            view! { <div class="health-skeleton"></div> }.into_any()
        }
    };

    // ───────── Fila 1: puntuación y recomendaciones ─────────
    let score_card = move || {
        let Some((score, level, checks, _)) = summary.get() else {
            return placeholder();
        };
        view! {
            <div class="health-score">
                <ScoreRing score=score level=level />
                <ul class="health-checks" aria-label=move || t("health.checks")>
                    {checks
                        .into_iter()
                        .enumerate()
                        .map(|(i, c)| {
                            view! {
                                <li class=format!("health-check {}", c.state.class()) style=format!("--i: {i}")>
                                    {state_icon(c.state)}
                                    <span class="health-check-label">{check_label(c.kind)}</span>
                                    <span class="health-check-detail">{check_detail(c.kind, c.state, c.count)}</span>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            </div>
        }
        .into_any()
    };

    let secondary_action = move |rec: Recommendation| -> Option<(Action, String)> {
        match rec {
            Recommendation::StaleBranches(_) => stale_groups
                .get()
                .first()
                .map(|(remote, _)| (Action::PruneRemote(remote.clone()), t("health.prune"))),
            Recommendation::OrphanWorktrees(_) => {
                Some((Action::PruneWorktrees, t("health.clean_orphans")))
            }
            Recommendation::ScheduleMaintenance => {
                Some((Action::StartMaintenance, t("health.schedule")))
            }
            Recommendation::VerifyIntegrity | Recommendation::BrokenObjects(_) => {
                Some((Action::Fsck, t("health.integrity_check")))
            }
            _ => None,
        }
    };

    let reco_card = move || {
        let Some((_, _, _, recs)) = summary.get() else {
            return placeholder();
        };
        let top = recs.first().copied().unwrap_or(Recommendation::AllGood);
        let rest: Vec<Recommendation> = recs.iter().skip(1).copied().collect();
        let has_rest = !rest.is_empty();
        let secondary = secondary_action(top);
        view! {
            <p class="health-reco-text">{recommendation_text(top)}</p>
            <div class="health-actions">
                <button
                    class="btn primary"
                    disabled=move || running.get()
                    on:click=move |_| optimize_open.set(true)
                    title=move || t("health.optimize_hint_aria")
                >
                    <Icon name="rocket" />
                    {move || t("health.optimize")}
                </button>
                {secondary
                    .map(|(action, label)| {
                        let id = action.id();
                        view! {
                            <button
                                class="btn"
                                disabled=move || running.get()
                                on:click=move |_| start(action.clone())
                            >
                                {busy_icon(id, "target")}
                                {label}
                            </button>
                        }
                    })}
                <div class="grow"></div>
                {has_rest
                    .then(|| {
                        view! {
                            <button
                                class="btn ghost icon-only health-chevron"
                                class:open=move || reco_open.get()
                                aria-expanded=move || reco_open.get().to_string()
                                aria-label=move || t("health.more_recommendations")
                                on:click=move |_| reco_open.update(|o| *o = !*o)
                            >
                                <Icon name="chevron-down" />
                            </button>
                        }
                    })}
            </div>
            <Show when=move || reco_open.get() && has_rest>
                <ul class="health-reco-list">
                    {rest
                        .iter()
                        .map(|r| {
                            view! {
                                <li>
                                    <Icon name="lightbulb" />
                                    <span>{recommendation_text(*r)}</span>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            </Show>
        }
        .into_any()
    };

    // ───────── Fila 2: almacén y evolución ─────────
    let store_card = move || {
        let Some(h) = health.data.get() else {
            return placeholder();
        };
        let RepoHealthDto { size, .. } = h;
        let (loose_pct, pack_pct) = hd::stacked_bar(size.loose_size_bytes, size.pack_size_bytes);
        view! {
            <div class="health-big">{format_size(size.total_bytes)}</div>
            <span class="muted health-big-label">{move || t("health.repo_size")}</span>
            <div
                class="health-bar"
                role="img"
                aria-label=move || t("health.bar_aria")
            >
                <span class="health-bar-seg loose" style=format!("--w: {loose_pct}%")></span>
                <span class="health-bar-seg packed" style=format!("--w: {pack_pct}%")></span>
            </div>
            <ul class="health-legend">
                <li>
                    <span class="health-dot loose"></span>
                    <span class="muted">{move || t("health.loose_objects")}</span>
                    <span class="health-legend-value">
                        <strong>{size.loose_objects}</strong>
                        " · "
                        {format_size(size.loose_size_bytes)}
                    </span>
                </li>
                <li>
                    <span class="health-dot packed"></span>
                    <span class="muted">{move || t("health.packed_objects")}</span>
                    <span class="health-legend-value">
                        <strong>{size.packed_objects}</strong>
                        " · "
                        {tp("health.packs_one", "health.packs_many", size.packs as usize)}
                        " · "
                        {format_size(size.pack_size_bytes)}
                    </span>
                </li>
            </ul>
        }
        .into_any()
    };

    let trend_card = move || {
        if let Some(e) = history.error.get() {
            return view! {
                <ErrorState
                    title=move || t("health.trend_failed")
                    error=e
                    on_retry=move |()| history.reload()
                    compact=true
                />
            }
            .into_any();
        }
        match history.data.get() {
            Some(samples) => trend_chart(samples),
            None => view! { <div class="health-skeleton"></div> }.into_any(),
        }
    };

    // ───────── Fila 3: ramas remotas, worktrees e integridad ─────────
    let remotes_card = move || {
        let Some(h) = health.data.get() else {
            return placeholder();
        };
        let stale = h.stale_remote_branches.len();
        let remotes = h.remotes.clone();
        let no_remotes = remotes.is_empty();
        view! {
            <div class="health-mini-figure">
                <strong>{stale}</strong>
                <span class="muted">{move || t("health.stale_label")}</span>
            </div>
            {chip(stale == 0)}
            <Show when=move || remotes_open.get()>
                <div class="health-mini-detail">
                    <div class="health-stat">
                        <span class="muted">{move || t("health.remotes")}</span>
                        <span class="mono">
                            {if no_remotes { t("health.no_remotes") } else { remotes.join(", ") }}
                        </span>
                    </div>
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
                                                " · " {tp("health.stale_branches_one", "health.stale_branches_many", branches.len())}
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
                                            {busy_icon("prune", "cloud")}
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
                            disabled=move || running.get() || no_remotes
                            on:click=move |_| start(Action::FetchPrune)
                            title=move || t("health.fetch_prune_hint")
                        >
                            {busy_icon("fetch", "refresh")}
                            {move || t("health.fetch_prune")}
                        </button>
                    </div>
                </div>
            </Show>
        }
        .into_any()
    };

    let worktrees_card = move || {
        let Some(h) = health.data.get() else {
            return placeholder();
        };
        let items = h.orphan_worktrees.clone();
        let count = items.len();
        view! {
            <div class="health-mini-figure">
                <strong>{count}</strong>
                <span class="muted">{move || t("health.orphans_label")}</span>
            </div>
            {chip(count == 0)}
            <div class="health-mini-figure">
                <strong>{move || secondary_count.get()}</strong>
                <span class="muted">{move || t("health.worktrees_secondary")}</span>
            </div>
            <div class="health-actions">
                <button
                    class="btn sm danger health-remove-all-worktrees"
                    disabled=move || running.get() || secondary_count.get() == 0
                    on:click=move |_| remove_all_open.set(true)
                    aria-label=move || t("health.remove_all_aria")
                >
                    <Icon name="close" /> {move || t("health.remove_all")}
                </button>
            </div>
            <Show when=move || worktrees_open.get()>
                <div class="health-mini-detail">
                    {if items.is_empty() {
                        view! { <p class="health-empty">{move || t("health.worktrees_none")}</p> }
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
                                                {w.reason.clone().map(|r| view! { <span class="muted">{r}</span> })}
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
                                    {busy_icon("worktrees", "close")}
                                    {move || t("health.clean_orphans")}
                                </button>
                            </div>
                        }
                            .into_any()
                    }}
                </div>
            </Show>
        }
        .into_any()
    };

    let integrity_card = move || {
        let report = fsck.get();
        let (state_class, title) = match &report {
            None => ("unknown", t("health.integrity_unverified")),
            Some(r) if r.ok => ("ok", t("health.integrity_verified")),
            Some(r) => (
                "danger",
                tp(
                    "health.integrity_problems_one",
                    "health.integrity_problems_many",
                    (r.broken.len() + r.errors.len()).max(1),
                ),
            ),
        };
        let hint = match &report {
            Some(r) if r.ok => t("health.integrity_ok_hint"),
            _ => t("health.integrity_hint"),
        };
        view! {
            <div class=format!("health-mini-figure integrity {state_class}") role="status" aria-live="polite">
                <strong>{title}</strong>
            </div>
            <p class="muted health-hint">{hint}</p>
            {move || {
                (busy.get() == Some("fsck"))
                    .then(|| {
                        view! {
                            <div class="muted row">
                                <span class="spinner"></span>
                                {move || t("health.verifying")}
                            </div>
                        }
                    })
            }}
            <div class="health-actions">
                <button
                    class="btn sm"
                    disabled=move || running.get()
                    on:click=move |_| start(Action::Fsck)
                    aria-label=move || t("health.integrity_check_hint")
                >
                    {busy_icon("fsck", "shield-check")}
                    {move || t("health.integrity_check")}
                </button>
                <button
                    class="btn sm"
                    disabled=move || running.get()
                    on:click=move |_| start(Action::ClearStaleLock)
                    title=move || t("health.clear_lock_hint")
                >
                    {busy_icon("lock", "lock")}
                    {move || t("health.clear_lock")}
                </button>
            </div>
            <Show when=move || integrity_open.get()>
                <div class="health-mini-detail">
                    {move || match fsck.get() {
                        Some(r) => fsck_details(r).into_any(),
                        None => view! { <p class="health-empty">{move || t("health.integrity_not_run")}</p> }.into_any(),
                    }}
                </div>
            </Show>
        }
        .into_any()
    };

    // ───────── Fila 4: mantenimiento programado ─────────
    let maintenance_card = move || {
        if let Some(e) = maintenance.error.get() {
            return view! {
                <ErrorState
                    title=move || t("health.maintenance_query_failed")
                    error=e
                    on_retry=move |()| maintenance.reload()
                    compact=true
                />
            }
            .into_any();
        }
        let Some(status) = maintenance.data.get() else {
            return view! { <div class="health-skeleton"></div> }.into_any();
        };
        maintenance_view(status, Callback::new(start), running, busy).into_any()
    };

    view! {
        <div class="health-view" class:refreshing=refreshing>
            <ViewHeader
                title=move || t("health.title")
                description=Signal::derive(move || Some(t("health.subtitle")))
                icon="health"
                class="health-head"
                status=move || {
                    summary
                        .get()
                        .map(|(_, level, _, _)| {
                            let icon = if level == HealthLevel::Healthy { "check" } else { "warn" };
                            view! {
                                <span class=format!("health-pill {}", level.class()) role="status">
                                    <Icon name=icon />
                                    {level_label(level)}
                                </span>
                            }
                        })
                }
            >
                <button
                    class="btn"
                    disabled=move || running.get()
                    on:click=move |_| reload()
                    aria-label=move || t("health.refresh")
                >
                    <span class="health-refresh-icon" class:spin=move || health.loading.get()>
                        <Icon name="refresh" />
                    </span>
                    {move || t("common.refresh")}
                </button>
            </ViewHeader>

            {move || {
                health
                    .error
                    .get()
                    .map(|e| {
                        view! {
                            <ErrorState
                                title=move || t("health.load_failed")
                                error=e
                                on_retry=move |()| reload()
                                compact=true
                            />
                        }
                    })
            }}

            <div class="health-dash">
                <section class="health-card health-card-score" style="--i: 0" aria-label=move || t("health.score")>
                    {score_card}
                </section>
                <section class="health-card health-card-reco" style="--i: 1" aria-label=move || t("health.recommendations")>
                    <h3>
                        <span class="health-h3-icon reco"><Icon name="lightbulb" /></span>
                        {move || t("health.recommendations")}
                    </h3>
                    {reco_card}
                </section>

                <section class="health-card health-card-store" style="--i: 2" aria-label=move || t("health.object_store")>
                    <h3>
                        <span class="health-h3-icon"><Icon name="layers" /></span>
                        {move || t("health.object_store")}
                    </h3>
                    {store_card}
                </section>
                <section class="health-card health-card-trend" style="--i: 3" aria-label=move || t("health.trend_title")>
                    <div class="health-card-head">
                        <h3>
                            <span class="health-h3-icon"><Icon name="chart" /></span>
                            {move || t("health.trend_title")}
                        </h3>
                        <select
                            class="health-range"
                            aria-label=move || t("health.trend_range")
                            on:change=move |ev| {
                                if let Ok(days) = event_target_value(&ev).parse::<u32>() {
                                    range.set(days);
                                }
                            }
                        >
                            {RANGE_OPTIONS
                                .iter()
                                .map(|d| {
                                    let d = *d;
                                    view! {
                                        <option value=d.to_string() selected=move || range.get() == d>
                                            {move || tf("health.trend_last_days", &[("n", d.to_string())])}
                                        </option>
                                    }
                                })
                                .collect_view()}
                        </select>
                    </div>
                    {trend_card}
                </section>

                <section class="health-card health-card-mini" style="--i: 4" aria-label=move || t("health.remotes_stale")>
                    {mini_head("cloud", || t("health.remotes_title"), remotes_open)}
                    {remotes_card}
                </section>
                <section class="health-card health-card-mini" style="--i: 5" aria-label=move || t("health.worktrees_orphans")>
                    {mini_head("branch", || t("health.worktrees"), worktrees_open)}
                    {worktrees_card}
                </section>
                <section
                    class="health-card health-card-mini"
                    class:working=move || busy.get() == Some("fsck")
                    style="--i: 6"
                    aria-label=move || t("health.integrity")
                >
                    {mini_head("shield-check", || t("health.integrity_title"), integrity_open)}
                    {integrity_card}
                </section>

                <section
                    class="health-card health-card-maint"
                    class:working=move || matches!(busy.get(), Some("run" | "start" | "stop"))
                    style="--i: 7"
                    aria-label=move || t("health.maintenance")
                >
                    <h3>
                        <span class="health-h3-icon"><Icon name="clock" /></span>
                        {move || t("health.maintenance")}
                    </h3>
                    {maintenance_card}
                </section>
                // F-40: «Rutas del worktree» (sparse checkout y clonado parcial).
                <RepoSparseSection repo=path.get_value() on_changed=move |()| on_changed.run(()) />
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
                    class="btn danger sm health-cancel"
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
            {move || {
                remove_all_open
                    .get()
                    .then(|| {
                        view! {
                            <RemoveAllWorktreesWizard
                                repo=base.get_value()
                                on_close=move |()| remove_all_open.set(false)
                                on_done=move |()| after_change()
                            />
                        }
                    })
            }}
        </div>
    }
}

/// Cabecera de las tarjetas pequeñas con su chevron para desplegar el detalle.
fn mini_head(
    icon: &'static str,
    title: impl Fn() -> String + Send + Sync + 'static,
    open: RwSignal<bool>,
) -> impl IntoView {
    view! {
        <div class="health-card-head">
            <h3>
                <span class="health-h3-icon"><Icon name=icon /></span>
                {title}
            </h3>
            <button
                class="btn ghost icon-only health-chevron"
                class:open=move || open.get()
                aria-expanded=move || open.get().to_string()
                aria-label=move || t("health.details")
                on:click=move |_| open.update(|o| *o = !*o)
            >
                <Icon name="chevron-right" />
            </button>
        </div>
    }
}

/// Chip «Sin incidencias» / «Requiere acción».
fn chip(ok: bool) -> impl IntoView {
    view! {
        <span class=if ok { "health-chip ok" } else { "health-chip warn" }>
            {if ok { t("health.no_issues") } else { t("health.needs_action") }}
        </span>
    }
}

fn maintenance_view(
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
    let frequency = hd::maintenance_frequency(&status);
    let (freq, next) = match (status.enabled, frequency) {
        (true, Some(MaintenanceFrequency::Hourly)) => {
            (t("health.freq_hourly"), t("health.next_hour"))
        }
        (true, Some(MaintenanceFrequency::Daily)) => (t("health.freq_daily"), t("health.next_day")),
        (true, Some(MaintenanceFrequency::Weekly)) => {
            (t("health.freq_weekly"), t("health.next_week"))
        }
        _ => ("—".to_string(), "—".to_string()),
    };
    let enabled = status.enabled;
    let busy_icon = move |id: &'static str, icon: &'static str| {
        move || {
            if busy.get() == Some(id) {
                view! { <span class="spinner"></span> }.into_any()
            } else {
                view! { <Icon name=icon /> }.into_any()
            }
        }
    };
    view! {
        <div class="health-maint">
            <p class="muted health-hint health-maint-desc">{move || t("health.maintenance_hint")}</p>
            <dl class="health-maint-stats">
                <div>
                    <dt class="muted">{move || t("health.maintenance_state")}</dt>
                    <dd>
                        <span class=if enabled { "health-chip ok" } else { "health-chip" }>
                            {if enabled { t("health.scheduled") } else { t("health.unscheduled") }}
                        </span>
                    </dd>
                </div>
                <div>
                    <dt class="muted">{move || t("health.maintenance_frequency")}</dt>
                    <dd>{freq}</dd>
                </div>
                <div>
                    <dt class="muted">{move || t("health.maintenance_next")}</dt>
                    <dd>{next}</dd>
                </div>
            </dl>
            <div class="health-actions health-maint-actions">
                <button
                    class="btn"
                    disabled=move || running.get()
                    on:click=move |_| start.run(Action::RunMaintenance)
                    title=move || t("health.maintenance_run_hint")
                >
                    {busy_icon("run", "play")}
                    {move || t("health.maintenance_run")}
                </button>
                {if enabled {
                    view! {
                        <button
                            class="btn danger"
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
                            class="btn primary"
                            disabled=move || running.get()
                            on:click=move |_| start.run(Action::StartMaintenance)
                        >
                            {busy_icon("start", "clock")}
                            {move || t("health.schedule")}
                        </button>
                    }
                        .into_any()
                }}
            </div>
        </div>
        {(!status.tasks.is_empty())
            .then(|| {
                view! {
                    <ul class="health-tasks" aria-label=move || t("health.maintenance_tasks")>
                        {status
                            .tasks
                            .into_iter()
                            .map(|task| {
                                view! {
                                    <li>
                                        <span class="mono">{task.name}</span>
                                        <span class="badge">{task.schedule}</span>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
            })}
    }
    .into_any()
}
