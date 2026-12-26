//! F-35: bisect guiado.
//!
//! - `BisectStartWizard`: elige el commit bueno y el malo (HEAD por defecto), valida que el
//!   bueno sea ancestro del malo y muestra la estimación antes de ejecutar `git bisect start`.
//! - `BisectPanel`: panel persistente sobre las pestañas del repositorio mientras hay un bisect
//!   en curso (lo detecta al abrir el repo, igual que merge/rebase): candidato con sus cambios,
//!   «Bueno / Malo / Saltar», rango pendiente, registro de decisiones y, al terminar, el primer
//!   commit malo con sus acciones. «Abortar» siempre visible, con confirmación.

use arka_contract::{
    BisectCheckDto, BisectCommitDto, BisectStateDto, BisectVerdictDto, ChatAttachmentDto,
    ChatAttachmentKind, MarkBisect, ResetBisect, StartBisect, VcBisectCheck, VcBisectState,
    VcCommitDetail,
};
use leptos::prelude::*;

use crate::bisect::{finished, progress, short, verdict_class, verdict_key};
use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, tf, tp, tpf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::screens::repo::NewBranchDialog;
use crate::screens::wizards::pick_revert::{CommitAction, CommitActionWizard};
use crate::store::{RepoView, Store};
use crate::util::{relative_time, spawn, use_async};

/// F-35.1: wizard para empezar el bisect.
#[component]
pub fn BisectStartWizard(
    repo: String,
    #[prop(optional)] good: Option<String>,
    #[prop(optional)] bad: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let good = RwSignal::new(good.unwrap_or_default());
    let bad = RwSignal::new(bad.unwrap_or_else(|| "HEAD".to_string()));
    let busy = RwSignal::new(false);
    let check = RwSignal::new(None::<Result<BisectCheckDto, String>>);
    let seq = StoredValue::new(0u32);
    Effect::new(move |_| {
        let (g, b) = (good.get().trim().to_string(), bad.get().trim().to_string());
        let id = seq.get_value() + 1;
        seq.set_value(id);
        if g.is_empty() || b.is_empty() {
            check.set(None);
            return;
        }
        spawn(async move {
            let result = call(VcBisectCheck {
                repo: path.get_value(),
                good: g,
                bad: b,
            })
            .await
            .map_err(|e| e.message);
            if seq.try_get_value() == Some(id) {
                check.try_set(Some(result));
            }
        });
    });
    let valid = move || {
        check.with(|c| matches!(c, Some(Ok(dto)) if dto.good_is_ancestor && dto.candidates > 0))
    };
    let error = move || {
        check.with(|c| match c {
            Some(Err(message)) => Some(message.clone()),
            Some(Ok(dto)) if !dto.good_is_ancestor => Some(t("bisect.not_ancestor")),
            Some(Ok(dto)) if dto.candidates == 0 => Some(t("bisect.no_candidates")),
            _ => None,
        })
    };
    let estimate = move || {
        check.with(|c| match c {
            Some(Ok(dto)) if dto.good_is_ancestor && dto.candidates > 0 => Some(tpf(
                "bisect.estimate_one",
                "bisect.estimate_many",
                dto.candidates as usize,
                &[("steps", dto.steps.to_string())],
            )),
            _ => None,
        })
    };

    let execute = move || {
        busy.set(true);
        spawn(async move {
            match call(StartBisect {
                repo: path.get_value(),
                good: good.get_untracked().trim().to_string(),
                bad: bad.get_untracked().trim().to_string(),
            })
            .await
            {
                Ok(()) => {
                    store.success(t("bisect.started"), Some(t("bisect.started_hint")));
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("bisect.start_failed")),
            }
            busy.try_set(false);
        });
    };

    view! {
        <Wizard
            title=move || t("bisect.title")
            steps=vec![ts("bisect.step_commits"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    step.set(1);
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || !valid() || busy.get())
            next_label=Signal::derive(move || {
                (step.get() == 1).then(|| t("bisect.start"))
            })
            busy=Signal::derive(move || busy.get())
        >
            <div class="bisect-wizard">
                <Show when=move || { step.get() == 0 }>
                    <p class="muted">{move || t("bisect.intro")}</p>
                    <Field
                        label=Signal::derive(|| t("bisect.good_label"))
                        html_for="bisect-good".to_string()
                        help=ViewFn::from(|| t("bisect.good_help"))
                    >
                        <input
                            id="bisect-good"
                            class="input mono"
                            placeholder=move || t("bisect.good_placeholder")
                            prop:value=move || good.get()
                            on:input=move |e| good.set(event_target_value(&e))
                        />
                    </Field>
                    <Field
                        label=Signal::derive(|| t("bisect.bad_label"))
                        html_for="bisect-bad".to_string()
                        help=ViewFn::from(|| t("bisect.bad_help"))
                    >
                        <input
                            id="bisect-bad"
                            class="input mono"
                            prop:value=move || bad.get()
                            on:input=move |e| bad.set(event_target_value(&e))
                        />
                    </Field>
                    {move || error().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
                    {move || {
                        estimate()
                            .map(|e| {
                                view! {
                                    <div class="bisect-estimate" role="status">
                                        <Icon name="target" />
                                        <span>{e}</span>
                                    </div>
                                }
                            })
                    }}
                </Show>
                <Show when=move || { step.get() == 1 }>
                    {move || {
                        check
                            .get()
                            .and_then(Result::ok)
                            .map(|dto| {
                                view! {
                                    <div class="bisect-summary">
                                        <div class="bisect-summary-row">
                                            <span class="bisect-chip good">{move || t("bisect.verdict_good")}</span>
                                            <span class="mono">{short(&dto.good_hash)}</span>
                                            <span class="muted ellipsis">{good.get_untracked()}</span>
                                        </div>
                                        <div class="bisect-summary-row">
                                            <span class="bisect-chip bad">{move || t("bisect.verdict_bad")}</span>
                                            <span class="mono">{short(&dto.bad_hash)}</span>
                                            <span class="muted ellipsis">{bad.get_untracked()}</span>
                                        </div>
                                        <div class="bisect-estimate">
                                            <Icon name="target" />
                                            <span>
                                                {tpf(
                                                    "bisect.estimate_one",
                                                    "bisect.estimate_many",
                                                    dto.candidates as usize,
                                                    &[("steps", dto.steps.to_string())],
                                                )}
                                            </span>
                                        </div>
                                        <CommandPreview>
                                            {format!("git bisect start {} {}", short(&dto.bad_hash), short(&dto.good_hash))}
                                        </CommandPreview>
                                        <Callout kind="warn">{move || t("bisect.detached_warning")}</Callout>
                                    </div>
                                }
                            })
                    }}
                </Show>
            </div>
        </Wizard>
    }
}

/// F-35.5: confirmación de «Abortar bisect» (vuelve al HEAD previo y descarta las decisiones).
#[component]
fn BisectAbortWizard(
    repo: String,
    original_head: Option<String>,
    decisions: usize,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let busy = RwSignal::new(false);
    let target = original_head.unwrap_or_else(|| "HEAD".into());
    let execute = move || {
        busy.set(true);
        spawn(async move {
            match call(ResetBisect {
                repo: path.get_value(),
            })
            .await
            {
                Ok(()) => {
                    store.success(t("bisect.aborted"), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("bisect.reset_failed")),
            }
            busy.try_set(false);
        });
    };
    view! {
        <Wizard
            title=move || t("bisect.abort_title")
            steps=vec![ts("wizard.step_confirm")]
            step=Signal::derive(|| 0usize)
            on_close=on_close
            on_next=move |()| execute()
            next_danger=Signal::derive(|| true)
            next_label=Signal::derive(|| Some(t("bisect.abort")))
            busy=Signal::derive(move || busy.get())
        >
            <div class="bisect-summary">
                <p>{tf("bisect.abort_summary", &[("ref", target.clone())])}</p>
                <p class="muted">{tp("bisect.abort_decisions_one", "bisect.abort_decisions_many", decisions)}</p>
                <CommandPreview>"git bisect reset"</CommandPreview>
            </div>
        </Wizard>
    }
}

fn commit_line(c: &BisectCommitDto) -> impl IntoView + use<> {
    view! {
        <span class="mono bisect-hash">{c.short_hash.clone()}</span>
        <span class="grow ellipsis" title=c.summary.clone()>{c.summary.clone()}</span>
    }
}

/// F-35.2: cambios del candidato (archivos del commit con `+/−`).
#[component]
fn CandidateChanges(repo: String, hash: String) -> impl IntoView {
    let path = StoredValue::new(repo);
    let hash = StoredValue::new(hash);
    let detail = use_async(move || {
        call(VcCommitDetail {
            repo: path.get_value(),
            hash: hash.get_value(),
            parent: None,
        })
    });
    move || {
        detail.data.with(|d| match d {
            None => view! { <div class="muted">{move || t("bisect.loading")}</div> }.into_any(),
            Some(d) if d.files.is_empty() => {
                view! { <div class="muted">{move || t("bisect.no_files")}</div> }.into_any()
            }
            Some(d) => view! {
                <ul class="bisect-files" aria-label=move || t("bisect.changes")>
                    {d
                        .files
                        .iter()
                        .map(|f| {
                            let status = f.status.clone();
                            view! {
                                <li>
                                    <span class=format!("bisect-file-status s-{}", status.to_lowercase())>{status.clone()}</span>
                                    <span class="mono ellipsis grow" title=f.path.clone()>{f.path.clone()}</span>
                                    <span class="bisect-add">{format!("+{}", f.additions)}</span>
                                    <span class="bisect-del">{format!("−{}", f.deletions)}</span>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            }
            .into_any(),
        })
    }
}

/// F-35: panel del bisect en curso (no se muestra si no hay ninguno).
#[component]
pub fn BisectPanel(
    /// #328: ruta activa (worktree o repo base); cambiarla recarga el estado sin recrear el panel.
    #[prop(into)]
    repo: Signal<String>,
    request_repo: String,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = repo;
    let tab = StoredValue::new(request_repo.clone());
    let tick = store.repo(&request_repo).tick;
    let state = use_async(move || {
        let repo = path.get();
        tick.track();
        store.repo(&repo).tick.track();
        call(VcBisectState { repo })
    });
    let expanded = RwSignal::new(true);
    let busy = RwSignal::new(false);
    let abort_open = RwSignal::new(false);
    let branch_from = RwSignal::new(None::<String>);
    let revert_hash = RwSignal::new(None::<String>);

    let refresh = move || {
        state.reload();
        on_changed.try_run(());
    };
    let mark = move |verdict: BisectVerdictDto| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        spawn(async move {
            match call(MarkBisect {
                repo: path.get_untracked(),
                verdict,
            })
            .await
            {
                Ok(()) => {}
                Err(e) => store.report(&e, &t("bisect.mark_failed")),
            }
            busy.try_set(false);
            refresh();
        });
    };
    // Al terminar: `git bisect reset` y, si se pide, abre el revert del culpable.
    let finish = move |then_revert: Option<String>| {
        busy.set(true);
        spawn(async move {
            match call(ResetBisect {
                repo: path.get_untracked(),
            })
            .await
            {
                Ok(()) => {
                    store.success(t("bisect.finished_done"), None);
                    revert_hash.try_set(then_revert);
                }
                Err(e) => store.report(&e, &t("bisect.reset_failed")),
            }
            busy.try_set(false);
            refresh();
        });
    };
    let view_detail = move |hash: String| {
        store.set_view(&tab.get_value(), RepoView::Graph);
        store.reveal_commit(&path.get_untracked(), hash);
    };
    let ask_assistant = move |hash: String| {
        store.attach_to_assistant(
            &path.get_untracked(),
            &tab.get_value(),
            ChatAttachmentDto {
                kind: ChatAttachmentKind::Commit,
                reference: Some(hash),
            },
        );
    };

    let body = move || {
        let s: BisectStateDto = state.data.get().filter(|s| s.active)?;
        let done = finished(&s);
        let (step_done, step_total, percent) = progress(&s);
        let original = s.original_head.clone();
        let current = s.current.clone();
        let first_bad = s.first_bad.clone();
        let possible = s.possible_first_bad.clone();
        let pending = s.pending.clone();
        let log = s.log.clone();
        let remaining = s.remaining;
        let steps = s.steps;
        let truncated = s.truncated;
        let headline = if let Some(c) = &first_bad {
            tf("bisect.found", &[("hash", c.short_hash.clone())])
        } else if done {
            t("bisect.only_skipped")
        } else {
            tf(
                "bisect.progress",
                &[
                    ("done", step_done.to_string()),
                    ("total", step_total.to_string()),
                ],
            )
        };
        Some(view! {
            <section
                class="bisect-panel"
                class:finished=done
                aria-labelledby="bisect-panel-title"
            >
                <div class="bisect-head">
                    <span class="bisect-badge"><Icon name="target" />{move || t("bisect.badge")}</span>
                    <strong id="bisect-panel-title" class="grow" role="status" aria-live="polite">
                        {headline}
                    </strong>
                    <button
                        class="btn ghost sm"
                        aria-expanded=move || expanded.get().to_string()
                        aria-controls="bisect-panel-details"
                        on:click=move |_| expanded.update(|e| *e = !*e)
                    >
                        {move || {
                            let icon = if expanded.get() { "chevron-down" } else { "chevron-right" };
                            view! { <Icon name=icon /> }
                        }}
                        {move || if expanded.get() { t("bisect.hide_details") } else { t("bisect.show_details") }}
                    </button>
                    {(!done).then(|| view! {
                        <button
                            class="btn danger sm bisect-abort"
                            disabled=move || busy.get()
                            on:click=move |_| abort_open.set(true)
                        >
                            {move || t("bisect.abort")}
                        </button>
                    })}
                </div>
                <div
                    class="bisect-progress"
                    role="progressbar"
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-valuenow=percent.to_string()
                    aria-label=move || t("bisect.progress_label")
                >
                    <span style=format!("width: {percent}%")></span>
                </div>
                {current.clone().map(|c| {
                    view! {
                        <div class="bisect-candidate">
                            <div class="bisect-candidate-info">
                                <span class="muted bisect-label">{move || t("bisect.candidate")}</span>
                                <div class="bisect-candidate-line">{commit_line(&c)}</div>
                                <span class="muted bisect-meta">
                                    {format!("{} · {}", c.author_name, relative_time(&c.date))}
                                    " · "
                                    {tpf("bisect.remaining_one", "bisect.remaining_many", remaining as usize, &[("steps", steps.to_string())])}
                                </span>
                            </div>
                            <div class="bisect-actions" role="group" aria-label=move || t("bisect.verdict_group")>
                                <button
                                    class="btn sm bisect-mark good"
                                    disabled=move || busy.get()
                                    title=move || t("bisect.good_hint")
                                    on:click=move |_| mark(BisectVerdictDto::Good)
                                >
                                    <Icon name="check" />
                                    {move || t("bisect.verdict_good")}
                                </button>
                                <button
                                    class="btn sm bisect-mark bad"
                                    disabled=move || busy.get()
                                    title=move || t("bisect.bad_hint")
                                    on:click=move |_| mark(BisectVerdictDto::Bad)
                                >
                                    <Icon name="bug" />
                                    {move || t("bisect.verdict_bad")}
                                </button>
                                <button
                                    class="btn sm bisect-mark skip"
                                    disabled=move || busy.get()
                                    title=move || t("bisect.skip_hint")
                                    on:click=move |_| mark(BisectVerdictDto::Skip)
                                >
                                    <Icon name="chevron-right" />
                                    {move || t("bisect.verdict_skip")}
                                </button>
                            </div>
                        </div>
                    }
                })}
                {first_bad.clone().map(|c| {
                    let (h1, h2, h3, h4) = (c.hash.clone(), c.hash.clone(), c.hash.clone(), c.hash.clone());
                    view! {
                        <div class="bisect-culprit">
                            <div class="bisect-candidate-info">
                                <span class="bisect-chip bad">{move || t("bisect.first_bad")}</span>
                                <div class="bisect-candidate-line">{commit_line(&c)}</div>
                                <span class="muted bisect-meta">
                                    {format!("{} · {}", c.author_name, relative_time(&c.date))}
                                </span>
                            </div>
                            <div class="bisect-actions" role="group" aria-label=move || t("bisect.culprit_actions")>
                                <button class="btn sm" on:click=move |_| view_detail(h1.clone())>
                                    <Icon name="eye" />
                                    {move || t("bisect.view_detail")}
                                </button>
                                <button class="btn sm" on:click=move |_| branch_from.set(Some(h2.clone()))>
                                    <Icon name="branch" />
                                    {move || t("bisect.create_branch")}
                                </button>
                                <button
                                    class="btn sm"
                                    disabled=move || busy.get()
                                    title=move || t("bisect.revert_hint")
                                    on:click=move |_| finish(Some(h3.clone()))
                                >
                                    <Icon name="undo" />
                                    {move || t("bisect.revert")}
                                </button>
                                <button class="btn ai sm" on:click=move |_| ask_assistant(h4.clone())>
                                    <Icon name="sparkle" />
                                    {move || t("bisect.ask_assistant")}
                                </button>
                            </div>
                        </div>
                    }
                })}
                {(!possible.is_empty()).then(|| view! {
                    <Callout kind="warn">
                        {t("bisect.only_skipped_hint")}
                        <ul class="bisect-possible mono">
                            {possible.iter().map(|h| view! { <li>{short(h)}</li> }).collect_view()}
                        </ul>
                    </Callout>
                })}
                {done.then(|| view! {
                    <div class="bisect-finish">
                        <span class="muted grow">
                            {tf("bisect.finish_hint", &[("ref", original.clone().unwrap_or_else(|| "HEAD".into()))])}
                        </span>
                        <button
                            class="btn primary sm"
                            disabled=move || busy.get()
                            on:click=move |_| finish(None)
                        >
                            {move || t("bisect.finish")}
                        </button>
                    </div>
                })}
                <Show when=move || expanded.get()>
                    <div class="bisect-details" id="bisect-panel-details">
                        {current.clone().map(|c| view! {
                            <div class="bisect-col">
                                <h3>{move || t("bisect.changes")}</h3>
                                <CandidateChanges repo=path.get_untracked() hash=c.hash.clone() />
                            </div>
                        })}
                        {(!done).then(|| {
                            let pending = pending.clone();
                            view! {
                                <div class="bisect-col">
                                    <h3>{tf("bisect.pending", &[("n", remaining.to_string())])}</h3>
                                    <ol class="bisect-list" aria-label=move || t("bisect.pending_aria")>
                                        {pending
                                            .iter()
                                            .map(|c| view! { <li>{commit_line(c)}</li> })
                                            .collect_view()}
                                    </ol>
                                    {truncated.then(|| view! { <span class="muted">{move || t("bisect.truncated")}</span> })}
                                </div>
                            }
                        })}
                        <div class="bisect-col">
                            <h3>{move || t("bisect.log")}</h3>
                            <ol class="bisect-list bisect-log" aria-label=move || t("bisect.log")>
                                {log
                                    .iter()
                                    .map(|e| {
                                        let key = verdict_key(e.verdict);
                                        view! {
                                            <li>
                                                <span class=format!("bisect-chip {}", verdict_class(e.verdict))>{move || t(key)}</span>
                                                <span class="mono bisect-hash">{short(&e.hash)}</span>
                                                <span class="grow ellipsis" title=e.summary.clone()>{e.summary.clone()}</span>
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ol>
                        </div>
                    </div>
                </Show>
            </section>
        })
    };

    view! {
        {body}
        {move || {
            abort_open
                .get()
                .then(|| {
                    let (original, decisions) = state
                        .data
                        .with_untracked(|s| {
                            s.as_ref()
                                .map(|s| (s.original_head.clone(), s.log.len()))
                                .unwrap_or_default()
                        });
                    view! {
                        <BisectAbortWizard
                            repo=path.get_untracked()
                            original_head=original
                            decisions=decisions
                            on_close=move |()| abort_open.set(false)
                            on_done=move |()| refresh()
                        />
                    }
                })
        }}
        {move || {
            branch_from
                .get()
                .map(|from| {
                    view! {
                        <NewBranchDialog
                            repo=path.get_untracked()
                            from=from
                            keep_head=true
                            on_close=move |()| branch_from.set(None)
                            on_done=move |()| on_changed.run(())
                        />
                    }
                })
        }}
        {move || {
            revert_hash
                .get()
                .map(|hash| {
                    view! {
                        <CommitActionWizard
                            repo=path.get_untracked()
                            hashes=vec![hash]
                            action=Signal::derive(|| CommitAction::Revert)
                            on_close=move |()| revert_hash.set(None)
                            on_done=move |()| on_changed.run(())
                        />
                    }
                })
        }}
    }
}
