//! #367 (F-06): squash, fixup o drop de una selección del grafo.
//!
//! Regla 6: primero un resumen de lo que va a pasar (commits que se combinan o desaparecen,
//! rama afectada, aviso si ya está publicada, comando equivalente y nota de Reflog); después
//! el progreso paso a paso del rebase interactivo generado, con cancelar (`rebase --abort`) y
//! enlace a los conflictos. La lógica (validación y plan) vive en `graph_selection`.

use arka_contract::{
    AbortOperation, GraphRowDto, Rebase, RebaseActionDto, RebaseCommitDto, RebasePlanStepDto,
    VcRebasePreview,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Wizard};
use crate::graph_selection::{
    Blocker, Rewrite, RewriteRange, RunEnd, StepState, combined_message, equivalent_command,
    parse_step, rewrite_plan, rewrite_range, step_states,
};
use crate::i18n::{t, tf, tp, ts};
use crate::ipc::{Cancel, call, stream};
use crate::repo_view::RepoView;
use crate::store::Store;
use crate::util::spawn;

/// Motivo legible por el que la selección no admite una acción.
pub fn blocker_text(b: Blocker) -> String {
    match b {
        Blocker::TooFew => t("multi.why_too_few"),
        Blocker::NoBranch => t("multi.why_no_branch"),
        Blocker::NotOnBranch => t("multi.why_not_on_branch"),
        Blocker::NotContiguous => t("multi.why_not_contiguous"),
        Blocker::HasMerge => t("multi.why_merge"),
        Blocker::IncludesRoot => t("multi.why_root"),
        Blocker::DropsEverything => t("multi.why_drops_everything"),
        Blocker::AlreadyOnBranch => t("multi.why_already_on_branch"),
        Blocker::Changed => t("multi.why_changed"),
    }
}

fn title_text(action: Rewrite) -> String {
    match action {
        Rewrite::Squash => t("multi.squash_title"),
        Rewrite::Fixup => t("multi.fixup_title"),
        Rewrite::Drop => t("multi.drop_title"),
    }
}

fn step_label(a: RebaseActionDto) -> &'static str {
    match a {
        RebaseActionDto::Pick => "pick",
        RebaseActionDto::Reword => "reword",
        RebaseActionDto::Squash => "squash",
        RebaseActionDto::Fixup => "fixup",
        RebaseActionDto::Drop => "drop",
    }
}

fn state_text(s: StepState) -> String {
    match s {
        StepState::Pending => t("multi.step_pending"),
        StepState::Running => t("multi.step_running"),
        StepState::Done => t("multi.step_done"),
        StepState::Conflict => t("multi.step_conflict"),
        StepState::Failed => t("multi.step_failed"),
    }
}

fn state_class(s: StepState) -> &'static str {
    match s {
        StepState::Pending => "rewrite-step pending",
        StepState::Running => "rewrite-step running",
        StepState::Done => "rewrite-step done",
        StepState::Conflict => "rewrite-step conflict",
        StepState::Failed => "rewrite-step failed",
    }
}

#[component]
pub fn RewriteWizard(
    repo: String,
    /// Repo base de la pestaña: «Resolver conflictos» abre su vista de Cambios.
    request_repo: String,
    /// Filas del grafo cuando se abrió (para validar la selección).
    rows: Vec<GraphRowDto>,
    selected: Vec<String>,
    action: Rewrite,
    #[prop(into)] on_close: Callback<()>,
    /// Terminado sin conflictos: la vista recarga; el número es cuántos commits quedan por
    /// encima del resultado, para seleccionarlo después.
    #[prop(into)]
    on_done: Callback<usize>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let base_repo = StoredValue::new(request_repo);
    let range: Result<RewriteRange, Blocker> = rewrite_range(&rows, &selected, action);
    let range = StoredValue::new(range);
    let step = RwSignal::new(0usize);
    let commits = RwSignal::new(None::<Result<Vec<RebaseCommitDto>, String>>);
    let message = RwSignal::new(String::new());
    let plan_error = RwSignal::new(None::<String>);
    let plan = RwSignal::new(Vec::<RebasePlanStepDto>::new());
    let current = RwSignal::new(None::<usize>);
    let end = RwSignal::new(RunEnd::Running);
    let outcome = RwSignal::new(None::<String>);
    let cancel = StoredValue::new(None::<Cancel>);
    let cancelled = StoredValue::new(false);
    let busy = RwSignal::new(false);

    if let Ok(r) = range.get_value() {
        let repo = path.get_value();
        spawn(async move {
            match call(VcRebasePreview {
                repo,
                upstream: r.base.clone(),
            })
            .await
            {
                Ok(p) => {
                    message.try_set(combined_message(&p.commits, &r));
                    commits.try_set(Some(Ok(p.commits)));
                }
                Err(e) => {
                    commits.try_set(Some(Err(e.message)));
                }
            }
        });
    }

    let summary_of = move |hash: &str| {
        commits.with(|c| {
            c.as_ref()
                .and_then(|c| c.as_ref().ok())
                .and_then(|list| list.iter().find(|x| x.hash == hash))
                .map(|x| (x.short_hash.clone(), x.summary.clone()))
                .unwrap_or_else(|| (hash.chars().take(7).collect(), String::new()))
        })
    };

    let abort = move || {
        let repo = path.get_value();
        spawn(async move {
            match call(AbortOperation { repo: repo.clone() }).await {
                Ok(_) => store.success(t("multi.aborted"), None),
                Err(e) => store.report(&e, &t("multi.abort_failed")),
            }
            store.refresh(&repo);
            on_close.try_run(());
        });
    };

    let run = move || {
        let Ok(r) = range.get_value() else {
            return;
        };
        let Some(Ok(list)) = commits.get_untracked() else {
            return;
        };
        let steps = match rewrite_plan(&list, &r, action, &message.get_untracked()) {
            Ok(steps) => steps,
            Err(b) => {
                plan_error.set(Some(blocker_text(b)));
                return;
            }
        };
        plan.set(steps.clone());
        step.set(1);
        busy.set(true);
        end.set(RunEnd::Running);
        let repo = path.get_value();
        let (fut, handle) = stream(
            Rebase {
                repo: repo.clone(),
                upstream: r.base.clone(),
                plan: steps,
            },
            move |chunk| {
                for line in chunk.lines() {
                    if let Some((i, _, _)) = parse_step(line) {
                        current.try_set(Some(i));
                    }
                }
            },
        );
        cancel.set_value(Some(handle));
        let after = r.after;
        spawn(async move {
            match fut.await {
                Ok(out) => {
                    outcome.try_set(Some(out.message));
                    if out.in_progress {
                        end.try_set(RunEnd::Conflict);
                        store.refresh(&repo);
                    } else {
                        end.try_set(RunEnd::Done);
                        store.undo_hint(&repo);
                        on_done.try_run(after);
                    }
                }
                Err(e) => {
                    end.try_set(RunEnd::Failed);
                    if cancelled.try_get_value() == Some(true) {
                        // Cancelado a mitad: se deshace lo aplicado (`rebase --abort`).
                        let _ = call(AbortOperation { repo: repo.clone() }).await;
                        outcome.try_set(Some(t("multi.cancelled")));
                    } else {
                        outcome.try_set(Some(e.message.clone()));
                        store.report(&e, &t("wizard.rebase_failed"));
                    }
                    store.refresh(&repo);
                }
            }
            cancel.try_set_value(None);
            busy.try_set(false);
        });
    };

    let summary = move || {
        let r = match range.get_value() {
            Ok(r) => r,
            Err(b) => {
                return view! { <Callout kind="danger">{blocker_text(b)}</Callout> }.into_any();
            }
        };
        let loaded = commits.get();
        if loaded.is_none() {
            return view! {
                <div class="row muted"><span class="spinner"></span>{move || t("wizard.rebase_loading")}</div>
            }
            .into_any();
        }
        if let Some(Err(e)) = loaded {
            return view! { <Callout kind="danger">{e}</Callout> }.into_any();
        }
        let n = r.selected.len();
        let heading = match action {
            Rewrite::Squash => tp("multi.squash_lead_one", "multi.squash_lead_many", n),
            Rewrite::Fixup => tp("multi.fixup_lead_one", "multi.fixup_lead_many", n),
            Rewrite::Drop => tp("multi.drop_lead_one", "multi.drop_lead_many", n),
        };
        let items = r
            .selected
            .iter()
            .map(|h| {
                let (short, text) = summary_of(h);
                view! {
                    <li class="rewrite-commit">
                        <span class="mono muted">{short}</span>
                        " "
                        <span>{text}</span>
                    </li>
                }
            })
            .collect_view();
        let branch = r.branch.clone();
        let after = r.after;
        let published = r.published;
        let command = equivalent_command(&r);
        view! {
            <p class="rewrite-lead"><strong>{heading}</strong></p>
            <ul class="rewrite-commits" aria-label=move || t("multi.commits_aria")>{items}</ul>
            <p class="muted">
                {tf("multi.branch", &[("branch", branch)])}
                {(after > 0).then(|| format!(" · {}", tp("multi.after_one", "multi.after_many", after)))}
            </p>
            {(published > 0).then(|| view! {
                <Callout kind="warn">
                    <span class="rewrite-published">
                        {tp("multi.published_one", "multi.published_many", published)}
                    </span>
                </Callout>
            })}
            {(action == Rewrite::Squash).then(|| view! {
                <label class="field">
                    <span>{move || t("multi.message")}</span>
                    <textarea
                        class="textarea rewrite-message"
                        rows="5"
                        prop:value=move || message.get()
                        on:input=move |e| message.set(event_target_value(&e))
                    />
                </label>
            })}
            {move || plan_error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            <CommandPreview>{command}</CommandPreview>
            <p class="muted text-sm rewrite-reflog" style="margin: 0">{move || t("multi.reflog_hint")}</p>
        }
        .into_any()
    };

    let progress = move || {
        let states = step_states(plan.with(Vec::len), current.get(), end.get());
        let items = plan
            .get()
            .into_iter()
            .zip(states)
            .map(|(s, state)| {
                let (short, text) = summary_of(&s.hash);
                view! {
                    <li class=state_class(state)>
                        <span class="rewrite-step-state">{move || state_text(state)}</span>
                        <span class="mono muted">{step_label(s.action)}</span>
                        <span class="mono">{short}</span>
                        <span class="ellipsis">{text}</span>
                    </li>
                }
            })
            .collect_view();
        let state = end.get();
        let close = (state != RunEnd::Running).then(|| {
            view! {
                <div class="row">
                    <div class="grow"></div>
                    <button type="button" class="btn rewrite-close" on:click=move |_| on_close.run(())>
                        {move || t("common.close")}
                    </button>
                </div>
            }
        });
        view! {
            <ol class="rewrite-steps" aria-label=move || t("multi.progress_aria") aria-live="polite">
                {items}
            </ol>
            {match state {
                RunEnd::Running => view! {
                    <div class="row">
                        <span class="spinner"></span>
                        <span class="grow muted">{move || t("multi.running")}</span>
                        <button
                            type="button"
                            class="btn sm danger rewrite-cancel"
                            on:click=move |_| {
                                cancelled.set_value(true);
                                if let Some(c) = cancel.get_value() {
                                    c.cancel();
                                }
                            }
                        >
                            {move || t("multi.cancel_run")}
                        </button>
                    </div>
                }
                .into_any(),
                RunEnd::Done => view! {
                    <Callout kind="success">
                        <span class="rewrite-done">{move || t("multi.done")}</span>
                        " "
                        {move || outcome.get().unwrap_or_default()}
                    </Callout>
                }
                .into_any(),
                RunEnd::Conflict => view! {
                    <Callout kind="warn">
                        <span class="rewrite-conflict">{move || t("multi.conflict")}</span>
                    </Callout>
                    <div class="row">
                        <button
                            type="button"
                            class="btn primary sm rewrite-resolve"
                            on:click=move |_| {
                                store.set_view(&base_repo.get_value(), RepoView::Changes);
                                on_close.run(());
                            }
                        >
                            {move || t("multi.resolve")}
                        </button>
                        <button type="button" class="btn danger sm rewrite-abort" on:click=move |_| abort()>
                            {move || t("multi.abort")}
                        </button>
                    </div>
                }
                .into_any(),
                RunEnd::Failed => view! {
                    <Callout kind="danger">{move || outcome.get().unwrap_or_default()}</Callout>
                }
                .into_any(),
            }}
            {close}
        }
        .into_any()
    };

    let next_label = move || {
        let n = range.with_value(|r| r.as_ref().map(|r| r.selected.len()).unwrap_or_default());
        match action {
            Rewrite::Squash => tf("multi.squash_run", &[("n", n.to_string())]),
            Rewrite::Fixup => tf("multi.fixup_run", &[("n", n.to_string())]),
            Rewrite::Drop => tp("multi.drop_run_one", "multi.drop_run_many", n),
        }
    };

    view! {
        <Wizard
            title=move || title_text(action)
            steps=vec![ts("multi.step_summary"), ts("multi.step_progress")]
            step=step
            on_close=on_close
            on_next=move |()| run()
            next_disabled=Signal::derive(move || {
                range.with_value(Result::is_err)
                    || !commits.with(|c| matches!(c, Some(Ok(_))))
                    || (action == Rewrite::Squash && message.with(|m| m.trim().is_empty()))
            })
            next_danger=Signal::derive(move || step.get() == 0 && action == Rewrite::Drop)
            next_label=Signal::derive(move || Some(next_label()))
            hide_footer=Signal::derive(move || step.get() == 1)
            busy=Signal::derive(move || busy.get())
        >
            {move || if step.get() == 0 { summary() } else { progress() }}
        </Wizard>
    }
}
