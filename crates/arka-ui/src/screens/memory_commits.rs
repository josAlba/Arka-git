//! F-21.33: pestaña «Commits» de la memoria (revisión con IA) y asistente
//! «Revisar historial de la rama principal».

use arka_contract::{
    CommitReviewPlanDto, CommitReviewStatusDto, EngramPublishStatusDto, MemoryCancelCommitReview,
    MemoryCommitReviewPlan, MemoryEngramPublishStatus, MemoryPublishCommitNotes,
    MemoryReviewCommits, MemorySetCommitReview, MemorySetEngramPublish,
};
use leptos::prelude::*;

use crate::components::model_switcher::ModelSwitcher;
use crate::components::ui::{Callout, CommandPreview, Field, Toggle, Wizard};
use crate::format::format_size;
use crate::i18n::{t, tf, tp, tpf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::memory_graph::{self, DEFAULT_REVIEW_LIMIT, LimitError};
use crate::store::Store;
use crate::util::{format_date, spawn, use_async};

use super::memory_views::{MemoryCtx, note_head, note_view, review_shas};

fn limit_message(e: LimitError) -> String {
    match e {
        LimitError::NotANumber => t("memory.review.limit_nan"),
        LimitError::TooSmall => t("memory.review.limit_small"),
        LimitError::TooLarge => t("memory.review.limit_large"),
    }
}

/// Guarda la revisión automática y su tope diario.
fn save_review(ctx: MemoryCtx, store: Store, auto: bool, daily_limit: u32, busy: RwSignal<bool>) {
    busy.set(true);
    let msg = MemorySetCommitReview {
        repo: ctx.repo.get_value(),
        auto,
        daily_limit: Some(daily_limit),
    };
    spawn(async move {
        match call(msg).await {
            Ok(()) => {
                store.success(
                    if auto {
                        t("memory.review.auto_on")
                    } else {
                        t("memory.review.auto_off")
                    },
                    None,
                );
                ctx.review.reload();
            }
            Err(e) if e.code == "ai.not-configured" => store.set_ai_wizard(true),
            Err(e) => store.report(&e, &t("memory.review.save_failed")),
        }
        busy.try_set(false);
    });
}

fn status_body(ctx: MemoryCtx, store: Store, s: CommitReviewStatusDto) -> impl IntoView {
    let busy = RwSignal::new(false);
    let limit_text = RwSignal::new(s.daily_limit.to_string());
    let limit_error = Memo::new(move |_| {
        memory_graph::review_limit(&limit_text.get())
            .err()
            .map(limit_message)
    });
    let auto = s.auto_enabled;
    let daily = s.daily_limit;
    let used_pct = memory_graph::percent(s.used_today, s.daily_limit);
    let run_pct = memory_graph::percent(s.done, s.total);
    let usage_class = if used_pct >= 100 {
        "memory-progress full"
    } else {
        "memory-progress"
    };
    let failures = s.failures.clone();
    let retry_all: Vec<String> = failures.iter().map(|f| f.sha.clone()).collect();
    let running = s.running;
    view! {
        {(!s.ai_configured)
            .then(|| {
                view! {
                    <Callout kind="warn">
                        <strong>{move || t("memory.review.no_ai")}</strong>
                        " "
                        <span class="muted">{move || t("memory.review.no_ai_hint")}</span>
                        <div class="health-actions">
                            <button class="btn sm primary" on:click=move |_| store.set_ai_wizard(true)>
                                <Icon name="gear" />
                                {move || t("memory.review.configure_ai")}
                            </button>
                        </div>
                    </Callout>
                }
            })}

        <div class="mc-auto">
            <Toggle
                checked=Signal::derive(move || auto)
                on_change=Callback::new(move |on: bool| {
                    if !busy.get_untracked() {
                        save_review(ctx, store, on, daily, busy);
                    }
                })
                label=Signal::derive(move || t("memory.review.auto"))
            />
            <p class="health-hint muted">
                {match (auto, s.enabled_at.clone()) {
                    (true, Some(at)) => tf("memory.review.auto_since", &[("date", format_date(&at))]),
                    _ => t("memory.review.auto_hint"),
                }}
            </p>
        </div>

        <div class="mc-usage">
            <div class="health-stat">
                <span class="muted">{move || t("memory.review.today")}</span>
                <span class="mono">
                    {tf(
                        "memory.review.usage",
                        &[("used", s.used_today.to_string()), ("limit", s.daily_limit.to_string())],
                    )}
                </span>
            </div>
            <div
                class=usage_class
                role="meter"
                aria-label=move || t("memory.review.today")
                aria-valuemin="0"
                aria-valuemax=s.daily_limit.to_string()
                aria-valuenow=s.used_today.min(s.daily_limit).to_string()
            >
                <span style=format!("width: {used_pct}%")></span>
            </div>
            <form
                class="mc-limit"
                on:submit=move |e| {
                    e.prevent_default();
                    if let Ok(n) = memory_graph::review_limit(&limit_text.get_untracked()) {
                        save_review(ctx, store, auto, n, busy);
                    }
                }
            >
                <Field
                    label=move || t("memory.review.daily_limit")
                    html_for="memory-review-daily-limit".to_string()
                    error=Signal::derive(move || limit_error.get())
                >
                    <input
                        id="memory-review-daily-limit"
                        class="input mono"
                        type="number"
                        min="1"
                        max=memory_graph::MAX_REVIEW_LIMIT.to_string()
                        prop:value=move || limit_text.get()
                        on:input=move |e| limit_text.set(event_target_value(&e))
                    />
                </Field>
                <button
                    class="btn sm"
                    type="submit"
                    disabled=move || {
                        busy.get() || limit_error.with(Option::is_some)
                            || limit_text.with(|v| v.trim() == daily.to_string())
                    }
                >
                    {move || t("common.save")}
                </button>
            </form>
        </div>

        <div class="memory-revs">
            {s.main_branch
                .clone()
                .map(|branch| {
                    view! {
                        <div class="health-stat">
                            <span class="muted">{move || t("memory.review.main_branch")}</span>
                            <span class="mono">{branch}</span>
                        </div>
                    }
                })}
            <div class="health-stat">
                <span class="muted">{move || t("memory.review.notes")}</span>
                <span>{s.notes}</span>
            </div>
        </div>

        {running
            .then(|| {
                view! {
                    <div class="mc-running" aria-live="polite">
                        <div class="row">
                            <span class="spinner"></span>
                            <strong>
                                {tf(
                                    "memory.review.progress",
                                    &[("done", s.done.to_string()), ("total", s.total.to_string())],
                                )}
                            </strong>
                            <div class="grow"></div>
                            <button
                                class="btn sm"
                                on:click=move |_| {
                                    let repo = ctx.repo.get_value();
                                    spawn(async move {
                                        match call(MemoryCancelCommitReview { repo }).await {
                                            Ok(()) => {
                                                store.success(t("memory.review.cancelled"), None);
                                                ctx.review.reload();
                                            }
                                            Err(e) => store.report(&e, &t("memory.review.cancel_failed")),
                                        }
                                    });
                                }
                            >
                                {move || t("common.cancel")}
                            </button>
                        </div>
                        <div
                            class="memory-progress live"
                            role="progressbar"
                            aria-label=move || t("memory.review.progress_label")
                            aria-valuemin="0"
                            aria-valuemax="100"
                            aria-valuenow=run_pct.to_string()
                        >
                            <span style=format!("width: {run_pct}%")></span>
                        </div>
                        {s.current
                            .clone()
                            .map(|c| {
                                let title = c.clone();
                                view! { <span class="mono ellipsis muted" title=title>{c}</span> }
                            })}
                    </div>
                }
            })}

        {s.message.clone().map(|m| view! { <Callout kind="info">{m}</Callout> })}

        {(!failures.is_empty())
            .then(|| {
                view! {
                    <div class="memory-section">
                        <div class="row">
                            <span class="muted">
                                {tp("memory.review.failures_one", "memory.review.failures_many", failures.len())}
                            </span>
                            <div class="grow"></div>
                            {(failures.len() > 1)
                                .then(|| {
                                    let shas = retry_all.clone();
                                    view! {
                                        <button
                                            class="btn sm"
                                            disabled=running
                                            on:click=move |_| review_shas(ctx, store, shas.clone())
                                        >
                                            <Icon name="refresh" />
                                            {move || t("memory.review.retry_all")}
                                        </button>
                                    }
                                })}
                        </div>
                        <ul class="health-list">
                            {failures
                                .iter()
                                .map(|f| {
                                    let sha = f.sha.clone();
                                    view! {
                                        <li class="health-finding mc-failure">
                                            <span class="col">
                                                <strong class="ellipsis">{f.subject.clone()}</strong>
                                                <span class="muted">{f.reason.clone()}</span>
                                            </span>
                                            <button
                                                class="btn sm"
                                                disabled=running
                                                on:click=move |_| review_shas(ctx, store, vec![sha.clone()])
                                            >
                                                {move || t("common.retry")}
                                            </button>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    </div>
                }
            })}

        <button
            class="btn ai memory-action"
            disabled=running
            on:click=move |_| ctx.review_wizard.set(true)
        >
            <Icon name="sparkle" />
            <span class="memory-action-text">
                <strong>{move || t("memory.review.open")}</strong>
                <span>{move || t("memory.review.open_hint")}</span>
            </span>
        </button>
    }
}

/// F-21.33: pestaña «Commits» de la columna derecha.
#[component]
pub fn CommitsPanel(ctx: MemoryCtx) -> impl IntoView {
    let store = Store::get();
    let status = move || {
        if let Some(e) = ctx.review.error.get()
            && ctx.review.data.with(Option::is_none)
        {
            return view! {
                <Callout kind="danger">
                    {move || t("memory.review.load_failed")} " " {e.message}
                    <button class="btn sm" on:click=move |_| ctx.review.reload()>
                        {move || t("common.retry")}
                    </button>
                </Callout>
            }
            .into_any();
        }
        match ctx.review.data.get() {
            Some(s) => status_body(ctx, store, s).into_any(),
            None => view! {
                <div class="muted row">
                    <span class="spinner"></span>
                    {move || t("memory.loading")}
                </div>
            }
            .into_any(),
        }
    };
    let notes = move || {
        let list = ctx.notes.data.get().unwrap_or_default();
        if list.is_empty() {
            return view! { <p class="health-empty">{move || t("memory.review.no_notes")}</p> }
                .into_any();
        }
        view! {
            <ul class="mm-notes">
                {list
                    .iter()
                    .map(|note| view! { <li class="mm-note">{note_head(note)} {note_view(note)}</li> })
                    .collect_view()}
            </ul>
        }
        .into_any()
    };
    view! {
        <div class="memory-panel" role="tabpanel" aria-label=move || t("memory.tab_commits")>
            <p class="muted health-hint">{move || t("memory.review.subtitle")}</p>
            {status}
            <EngramSection ctx=ctx />
            <div class="memory-section">
                <span class="muted">{move || t("memory.review.latest")}</span>
                {notes}
            </div>
        </div>
    }
}

/// F-21.34: activa o desactiva la publicación en Engram.
fn set_engram(
    repo: String,
    store: Store,
    enabled: bool,
    busy: RwSignal<bool>,
    engram: crate::util::Async<EngramPublishStatusDto>,
) {
    busy.set(true);
    spawn(async move {
        match call(MemorySetEngramPublish { repo, enabled }).await {
            Ok(()) => store.success(
                if enabled {
                    t("memory.engram.on")
                } else {
                    t("memory.engram.off")
                },
                None,
            ),
            Err(e) => store.report(&e, &t("memory.engram.save_failed")),
        }
        engram.reload();
        busy.try_set(false);
    });
}

/// F-21.34: publica las notas existentes y/o reintenta las fallidas.
fn publish_notes(
    repo: String,
    store: Store,
    retry_failed: bool,
    busy: RwSignal<bool>,
    engram: crate::util::Async<EngramPublishStatusDto>,
) {
    busy.set(true);
    spawn(async move {
        match call(MemoryPublishCommitNotes { repo, retry_failed }).await {
            Ok(()) => store.success(t("memory.engram.queued"), None),
            Err(e) => store.report(&e, &t("memory.engram.save_failed")),
        }
        engram.reload();
        busy.try_set(false);
    });
}

fn engram_body(
    repo: String,
    store: Store,
    s: EngramPublishStatusDto,
    engram: crate::util::Async<EngramPublishStatusDto>,
) -> impl IntoView {
    let busy = RwSignal::new(false);
    let confirm = RwSignal::new(false);
    let available = s.state == "available";
    let publishing = s.publishing;
    let host = s
        .endpoint_host
        .clone()
        .unwrap_or_else(|| "127.0.0.1".into());
    let state_line = match s.state.as_str() {
        "available" => view! {
            <p class="health-hint muted mc-engram-state">
                <span class="mc-engram-dot ok" aria-hidden="true"></span>
                {tf("memory.engram.available", &[("host", host.clone())])}
            </p>
        }
        .into_any(),
        "unreachable" => view! {
            <Callout kind="warn">
                {tf(
                    "memory.engram.unreachable",
                    &[("host", host.clone()), ("reason", s.reason.clone().unwrap_or_default())],
                )}
            </Callout>
        }
        .into_any(),
        _ => view! {
            <p class="health-hint muted mc-engram-state">
                {move || t("memory.engram.not_detected")} " "
                {move || t("memory.engram.not_detected_hint")}
            </p>
        }
        .into_any(),
    };
    let toggle_repo = repo.clone();
    // Sin Engram el interruptor no se muestra (salvo para poder desactivarlo).
    let toggle = (available || publishing).then(|| {
        view! {
            <Toggle
                checked=Signal::derive(move || publishing)
                on_change=Callback::new(move |on: bool| {
                    if !busy.get_untracked() {
                        set_engram(toggle_repo.clone(), store, on, busy, engram);
                    }
                })
                label=Signal::derive(move || t("memory.engram.publish"))
            />
        }
    });
    let waiting = (publishing && !available)
        .then(|| view! { <p class="health-hint muted">{move || t("memory.engram.waiting")}</p> });
    let counts = (publishing || s.published > 0 || s.failed > 0).then(|| {
        view! {
            <p class="health-hint muted mono">
                {tf(
                    "memory.engram.counts",
                    &[
                        ("published", s.published.to_string()),
                        ("pending", s.pending.to_string()),
                        ("failed", s.failed.to_string()),
                    ],
                )}
            </p>
        }
    });
    let last_error = s
        .last_error
        .clone()
        .map(|e| view! { <p class="health-hint muted">{tf("memory.engram.last_error", &[("error", e)])}</p> });
    let unpublished = s.unpublished as usize;
    let confirm_repo = repo.clone();
    let existing = (publishing && available && unpublished > 0).then(move || {
        view! {
            <div class="mc-engram-existing">
                {move || {
                    if confirm.get() {
                        let repo = confirm_repo.clone();
                        view! {
                            <Callout kind="info">
                                {tf("memory.engram.existing_confirm", &[("n", unpublished.to_string())])}
                                <div class="health-actions">
                                    <button class="btn sm" on:click=move |_| confirm.set(false)>
                                        {move || t("common.cancel")}
                                    </button>
                                    <button
                                        class="btn sm primary"
                                        disabled=move || busy.get()
                                        on:click=move |_| {
                                            confirm.set(false);
                                            publish_notes(repo.clone(), store, false, busy, engram);
                                        }
                                    >
                                        {move || t("common.confirm")}
                                    </button>
                                </div>
                            </Callout>
                        }
                        .into_any()
                    } else {
                        view! {
                            <button class="btn sm" on:click=move |_| confirm.set(true)>
                                <Icon name="refresh" />
                                {tpf(
                                    "memory.engram.existing_one",
                                    "memory.engram.existing_many",
                                    unpublished,
                                    &[],
                                )}
                            </button>
                        }
                        .into_any()
                    }
                }}
            </div>
        }
    });
    let retry_repo = repo.clone();
    let retry = (publishing && available && s.failed > 0).then(move || {
        view! {
            <button
                class="btn sm"
                disabled=move || busy.get()
                on:click=move |_| publish_notes(retry_repo.clone(), store, true, busy, engram)
            >
                {move || t("memory.engram.retry_failed")}
            </button>
        }
    });
    view! {
        {state_line}
        {toggle}
        {waiting}
        {counts}
        {last_error}
        {existing}
        {retry}
    }
}

/// F-21.34: sección «Engram» de la pestaña Commits. Sin Engram solo muestra una línea.
#[component]
fn EngramSection(ctx: MemoryCtx) -> impl IntoView {
    let store = Store::get();
    let engram = use_async(move || {
        let repo = ctx.repo.get_value();
        async move { call(MemoryEngramPublishStatus { repo }).await }
    });
    let body = move || {
        if let Some(e) = engram.error.get()
            && engram.data.with(Option::is_none)
        {
            return view! {
                <p class="health-hint muted">{move || t("memory.engram.load_failed")} " " {e.message}</p>
            }
            .into_any();
        }
        match engram.data.get() {
            Some(s) => engram_body(ctx.repo.get_value(), store, s, engram).into_any(),
            None => view! { <span class="spinner"></span> }.into_any(),
        }
    };
    view! {
        <section class="memory-section mc-engram" aria-label=move || t("memory.engram.title")>
            <strong>{move || t("memory.engram.title")}</strong>
            <p class="health-hint muted">{move || t("memory.engram.hint")}</p>
            {body}
        </section>
    }
}

/// F-21.33: asistente «Revisar historial de la rama principal»: alcance → resumen con coste → confirmar.
#[component]
pub fn ReviewWizard(ctx: MemoryCtx) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let limit_text = RwSignal::new(DEFAULT_REVIEW_LIMIT.to_string());
    let plan = RwSignal::new(None::<CommitReviewPlanDto>);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let limit = Memo::new(move |_| memory_graph::review_limit(&limit_text.get()));
    let close = Callback::new(move |()| ctx.review_wizard.set(false));

    let load_plan = move || {
        let Ok(n) = limit.get_untracked() else {
            return;
        };
        busy.set(true);
        error.set(None);
        let repo = ctx.repo.get_value();
        spawn(async move {
            match call(MemoryCommitReviewPlan { repo, limit: n }).await {
                Ok(p) => {
                    plan.try_set(Some(p));
                    step.try_set(1);
                }
                Err(e) if e.code == "ai.not-configured" => {
                    store.set_ai_wizard(true);
                    ctx.review_wizard.try_set(false);
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
            busy.try_set(false);
        });
    };

    let start = move || {
        let Some(p) = plan.get_untracked() else {
            return;
        };
        let Ok(n) = limit.get_untracked() else {
            return;
        };
        busy.set(true);
        let msg = MemoryReviewCommits {
            repo: ctx.repo.get_value(),
            limit: n,
            shas: Vec::new(),
        };
        let count = p.commits.len();
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(
                        tp(
                            "memory.review.started_one",
                            "memory.review.started_many",
                            count,
                        ),
                        None,
                    );
                    ctx.review.reload();
                    ctx.review_wizard.try_set(false);
                }
                Err(e) if e.code == "ai.not-configured" => {
                    store.set_ai_wizard(true);
                    ctx.review_wizard.try_set(false);
                }
                Err(e) => store.report(&e, &t("memory.review.failed")),
            }
            busy.try_set(false);
        });
    };

    let branch = move || {
        ctx.review
            .data
            .with(|r| r.as_ref().and_then(|r| r.main_branch.clone()))
            .unwrap_or_else(|| "main".into())
    };

    view! {
        <Wizard
            title=move || t("memory.review.title")
            steps=vec![ts("memory.review.step_scope"), ts("memory.review.step_summary")]
            step=step
            on_close=close
            on_back=move |()| step.set(0)
            on_next=Callback::new(move |()| {
                if step.get_untracked() == 0 {
                    load_plan();
                } else {
                    start();
                }
            })
            next_label=Signal::derive(move || {
                (step.get() == 1)
                    .then(|| {
                        let n = plan.with(|p| p.as_ref().map_or(0, |p| p.commits.len()));
                        tp("memory.review.confirm_one", "memory.review.confirm_many", n)
                    })
            })
            next_disabled=Signal::derive(move || {
                busy.get()
                    || if step.get() == 0 {
                        limit.with(Result::is_err)
                    } else {
                        plan.with(|p| p.as_ref().is_none_or(|p| p.commits.is_empty()))
                    }
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || {
                if step.get() == 0 {
                    view! {
                        <p>{move || tf("memory.review.scope_hint", &[("branch", branch())])}</p>
                        <Field
                            label=move || t("memory.review.limit")
                            html_for="memory-review-limit".to_string()
                            error=Signal::derive(move || limit.get().err().map(limit_message))
                        >
                            <input
                                id="memory-review-limit"
                                class="input mono"
                                type="number"
                                min="1"
                                max=memory_graph::MAX_REVIEW_LIMIT.to_string()
                                prop:value=move || limit_text.get()
                                on:input=move |e| limit_text.set(event_target_value(&e))
                                autofocus
                            />
                        </Field>
                        <p class="health-hint muted">{move || t("memory.review.cost_hint")}</p>
                        {move || error.get().map(|m| view! { <Callout kind="danger">{m}</Callout> })}
                    }
                        .into_any()
                } else {
                    let Some(p) = plan.get() else {
                        return ().into_any();
                    };
                    let n = p.commits.len();
                    let provider = match (p.provider.clone(), p.model.clone()) {
                        (Some(pr), Some(m)) => format!("{pr} · {m}"),
                        (Some(pr), None) => pr,
                        (None, Some(m)) => m,
                        (None, None) => "—".into(),
                    };
                    let command = format!(
                        "git log --first-parent -n {} {}",
                        limit.get_untracked().unwrap_or(DEFAULT_REVIEW_LIMIT),
                        p.branch
                    );
                    let rest = n.saturating_sub(8);
                    view! {
                        {if n == 0 {
                            view! {
                                <Callout kind="info">{move || t("memory.review.nothing")}</Callout>
                            }
                                .into_any()
                        } else {
                            view! {
                                <p>
                                    {tp("memory.review.summary_one", "memory.review.summary_many", n)}
                                </p>
                            }
                                .into_any()
                        }}
                        <div class="mc-plan">
                            <div class="health-stat">
                                <span class="muted">{move || t("memory.review.main_branch")}</span>
                                <span class="mono">{p.branch.clone()}</span>
                            </div>
                            <div class="health-stat">
                                <span class="muted">{move || t("memory.review.to_review")}</span>
                                <strong>{n}</strong>
                            </div>
                            <div class="health-stat">
                                <span class="muted">{move || t("memory.review.already")}</span>
                                <span>{p.already_reviewed}</span>
                            </div>
                            <div class="health-stat">
                                <span class="muted">{move || t("memory.review.estimate")}</span>
                                <span>
                                    {format_size(p.estimated_bytes)} " · "
                                    {tf("memory.token_estimate", &[("n", p.estimated_tokens.to_string())])}
                                </span>
                            </div>
                            <div class="health-stat">
                                <span class="muted">{move || t("memory.review.provider")}</span>
                                <span class="mc-plan-model" title=provider>
                                    <ModelSwitcher on_change=Callback::new(move |()| load_plan()) />
                                </span>
                            </div>
                        </div>
                        {(n > 0)
                            .then(|| {
                                view! {
                                    <ul class="mc-plan-list">
                                        {p
                                            .commits
                                            .iter()
                                            .take(8)
                                            .map(|c| {
                                                view! {
                                                    <li>
                                                        <span class="mono muted">{c.short_sha.clone()}</span>
                                                        <span class="ellipsis">{c.subject.clone()}</span>
                                                    </li>
                                                }
                                            })
                                            .collect_view()}
                                        {(rest > 0)
                                            .then(|| {
                                                view! {
                                                    <li class="muted">
                                                        {tf("memory.review.and_more", &[("n", rest.to_string())])}
                                                    </li>
                                                }
                                            })}
                                    </ul>
                                }
                            })}
                        <Callout kind="warn">{move || t("memory.review.privacy")}</Callout>
                        <CommandPreview>{command}</CommandPreview>
                    }
                        .into_any()
                }
            }}
        </Wizard>
    }
}
