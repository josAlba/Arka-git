//! F-41: «Mejoras con IA» de un commit, una PR, una rama o una comparación.
//!
//! Fases: estimación (archivos, líneas, tokens, proveedor y modelo) → análisis cancelable →
//! resultados agrupados por severidad con filtros y acciones por hallazgo. «Aplicar diff» es un
//! wizard de dos pasos (vista previa con `git apply --check` y confirmación); nunca se aplica solo.

use arka_contract::{
    AiCodeEstimateDto, AiLikelihoodDto, AiSignalSourceDto, AnalyzeImprovements,
    ApplySuggestedPatch, CheckSuggestedPatch, FindingBasisDto, ImprovementCategoryDto,
    ImprovementFindingDto, ImprovementSeverityDto, ImprovementTargetDto, ImprovementsPlanDto,
    ImprovementsReportDto, PlanImprovements, ReviewSideDto, SaveReviewDraft,
    SuggestedPatchCheckDto,
};
use std::time::Duration;

use leptos::prelude::*;

use crate::assistant_state::format_elapsed;
use crate::components::model_switcher::ModelSwitcher;
use crate::components::ui::{Callout, Dialog, Toggle};
use crate::i18n::{t, tf, tp, tpf};
use crate::icons::Icon;
use crate::improvements::{
    CATEGORIES, FindingFilter, RunStep, SEVERITIES, StepState, StreamScan, careful_files,
    category_from_value, category_value, diff_line_class, estimate_for, estimate_location,
    finding_markdown, format_tokens, group_by_severity, location, output_tokens, run_steps,
    severity_counts, severity_index, severity_value, slow_start, tokens_per_second,
    visible_findings,
};
use crate::ipc::{Cancel, call, stream};
use crate::store::Store;
use crate::util::{copy_to_clipboard, spawn};

/// `Date.now()` en milisegundos.
fn now_ms() -> u64 {
    js_sys::Date::now().max(0.0) as u64
}

/// Icono propio de cada paso del análisis.
fn step_icon(step: RunStep) -> &'static str {
    match step {
        RunStep::Prepared => "file-text",
        RunStep::Waiting => "send",
        RunStep::Findings => "lightbulb",
        RunStep::AiEstimate => "eye",
    }
}

fn step_class(state: StepState) -> &'static str {
    match state {
        StepState::Done => "done",
        StepState::Active => "active",
        StepState::Pending => "pending",
    }
}

fn severity_label(s: ImprovementSeverityDto) -> String {
    match s {
        ImprovementSeverityDto::Important => t("improve.sev_important"),
        ImprovementSeverityDto::Minor => t("improve.sev_minor"),
        ImprovementSeverityDto::Nit => t("improve.sev_nit"),
    }
}

fn category_label(c: ImprovementCategoryDto) -> String {
    match c {
        ImprovementCategoryDto::Simplification => t("improve.cat_simplification"),
        ImprovementCategoryDto::Readability => t("improve.cat_readability"),
        ImprovementCategoryDto::Performance => t("improve.cat_performance"),
        ImprovementCategoryDto::Errors => t("improve.cat_errors"),
        ImprovementCategoryDto::Security => t("improve.cat_security"),
        ImprovementCategoryDto::Tests => t("improve.cat_tests"),
        ImprovementCategoryDto::Architecture => t("improve.cat_architecture"),
    }
}

fn likelihood_label(e: &AiCodeEstimateDto) -> String {
    match (e.likelihood, e.source) {
        (AiLikelihoodDto::High, AiSignalSourceDto::Metadata) => t("improve.ai_high_metadata"),
        (AiLikelihoodDto::High, _) => t("improve.ai_high"),
        (AiLikelihoodDto::Medium, _) => t("improve.ai_medium"),
        (AiLikelihoodDto::Low, _) => t("improve.ai_low"),
    }
}

fn likelihood_class(l: AiLikelihoodDto) -> &'static str {
    match l {
        AiLikelihoodDto::High => "high",
        AiLikelihoodDto::Medium => "medium",
        AiLikelihoodDto::Low => "low",
    }
}

fn diff_block(diff: String) -> impl IntoView {
    view! {
        <pre class="improve-diff mono" tabindex="0">
            {diff
                .lines()
                .map(|l| {
                    let class = format!("improve-diff-line {}", diff_line_class(l));
                    view! { <span class=class>{l.to_string()}"\n"</span> }
                })
                .collect_view()}
        </pre>
    }
}

/// Fase del diálogo.
#[derive(Clone, PartialEq)]
enum Phase {
    Plan,
    Running,
    Results,
    /// Wizard «Aplicar diff»: hallazgo y paso (0 = vista previa, 1 = confirmación).
    Apply(Box<ImprovementFindingDto>, usize),
}

#[component]
pub fn ImprovementsDialog(
    repo: String,
    target: ImprovementTargetDto,
    /// Qué se analiza, para el título (`abc1234`, `main…feature/x`, `PR #7`).
    label: String,
    #[prop(into)] on_close: Callback<()>,
    /// F-33: tras guardar un hallazgo como borrador (solo PR o rama).
    #[prop(optional, into)]
    on_drafted: Option<Callback<()>>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let target = StoredValue::new(target);
    let label = StoredValue::new(label);
    let phase = RwSignal::new(Phase::Plan);
    let plan = RwSignal::new(None::<ImprovementsPlanDto>);
    let plan_error = RwSignal::new(None::<String>);
    let detect_ai = RwSignal::new(true);
    let scan = RwSignal::new(StreamScan::default());
    let started_ms = RwSignal::new(0u64);
    let now = RwSignal::new(0u64);
    let ticker = StoredValue::new(None::<IntervalHandle>);
    let cancel = StoredValue::new(None::<Cancel>);
    let report = RwSignal::new(None::<ImprovementsReportDto>);
    let discarded = RwSignal::new(Vec::<String>::new());
    let drafted = RwSignal::new(Vec::<String>::new());
    let applied = RwSignal::new(Vec::<String>::new());
    let filter = RwSignal::new(FindingFilter::default());
    let check = RwSignal::new(None::<Result<SuggestedPatchCheckDto, String>>);
    let applying = RwSignal::new(false);
    let can_draft = matches!(target.get_value(), ImprovementTargetDto::Range(_));

    // F-41.2: estimación; se repite al cambiar de modelo (proveedor, modelo y tokens).
    let load_plan = move || {
        spawn(async move {
            match call(PlanImprovements {
                repo: repo.get_value(),
                target: target.get_value(),
            })
            .await
            {
                Ok(p) => {
                    plan_error.try_set(None);
                    plan.try_set(Some(p));
                }
                Err(e) if e.code == "ai.not-configured" => {
                    store.set_ai_wizard(true);
                    on_close.try_run(());
                }
                Err(e) => {
                    plan_error.try_set(Some(e.message));
                }
            }
        });
    };
    load_plan();

    let run = move || {
        scan.set(StreamScan::default());
        started_ms.set(now_ms());
        now.set(now_ms());
        phase.set(Phase::Running);
        let (fut, handle) = stream(
            AnalyzeImprovements {
                repo: repo.get_value(),
                target: target.get_value(),
                detect_ai: detect_ai.get_untracked(),
            },
            move |chunk| {
                scan.try_update(|s| s.apply(&chunk));
            },
        );
        cancel.set_value(Some(handle));
        spawn(async move {
            let result = fut.await;
            cancel.try_set_value(None);
            match result {
                Ok(r) => {
                    report.try_set(Some(r));
                    phase.try_set(Phase::Results);
                }
                Err(e) if e.code == "ai.cancelled" => {
                    phase.try_set(Phase::Plan);
                }
                Err(e) if e.code == "ai.not-configured" => {
                    store.set_ai_wizard(true);
                    on_close.try_run(());
                }
                Err(e) => {
                    store.report(&e, &t("improve.failed"));
                    phase.try_set(Phase::Plan);
                }
            }
        });
    };
    // El reloj del análisis solo late mientras está en curso.
    Effect::new(move |_| {
        let running = phase.with(|p| *p == Phase::Running);
        if let Some(h) = ticker.get_value() {
            h.clear();
            ticker.set_value(None);
        }
        if running {
            let h = set_interval_with_handle(
                move || {
                    now.try_set(now_ms());
                },
                Duration::from_millis(500),
            )
            .ok();
            ticker.set_value(h);
        }
    });
    on_cleanup(move || {
        if let Some(h) = ticker.try_get_value().flatten() {
            h.clear();
        }
    });

    let stop = move || {
        if let Some(c) = cancel.get_value() {
            c.cancel();
        }
    };
    let close = Callback::new(move |()| {
        if phase.get_untracked() == Phase::Running {
            stop();
        }
        on_close.run(());
    });

    let start_apply = move |f: ImprovementFindingDto| {
        let Some(patch) = f.suggested_diff.clone() else {
            return;
        };
        check.set(None);
        phase.set(Phase::Apply(Box::new(f), 0));
        spawn(async move {
            let r = call(CheckSuggestedPatch {
                repo: repo.get_value(),
                patch,
            })
            .await;
            check.try_set(Some(r.map_err(|e| e.message)));
        });
    };
    let confirm_apply = move |f: ImprovementFindingDto| {
        let Some(patch) = f.suggested_diff.clone() else {
            return;
        };
        applying.set(true);
        spawn(async move {
            let r = call(ApplySuggestedPatch {
                repo: repo.get_value(),
                patch,
            })
            .await;
            applying.try_set(false);
            match r {
                Ok(()) => {
                    applied.update(|l| l.push(f.id.clone()));
                    store.success(t("improve.applied"), Some(location(&f)));
                    if let Some(repo) = repo.try_get_value() {
                        store.refresh(&repo);
                    }
                    phase.try_set(Phase::Results);
                }
                Err(e) => store.report(&e, &t("improve.apply_failed")),
            }
        });
    };
    let to_draft = move |f: ImprovementFindingDto| {
        let ImprovementTargetDto::Range(review_target) = target.get_value() else {
            return;
        };
        let Some(head) = report.with_untracked(|r| r.as_ref().map(|r| r.head_hash.clone())) else {
            return;
        };
        spawn(async move {
            let r = call(SaveReviewDraft {
                repo: repo.get_value(),
                target: review_target,
                id: None,
                path: f.path.clone(),
                line: f.start_line,
                side: ReviewSideDto::Right,
                body: crate::improvements::draft_body(&f),
                commit: head,
            })
            .await;
            match r {
                Ok(_) => {
                    drafted.update(|l| l.push(f.id.clone()));
                    store.success(t("improve.drafted"), Some(location(&f)));
                    if let Some(cb) = on_drafted {
                        cb.try_run(());
                    }
                }
                Err(e) => store.report(&e, &t("review.draft_failed")),
            }
        });
    };

    let plan_view = move || {
        if let Some(message) = plan_error.get() {
            return view! { <Callout kind="danger">{message}</Callout> }.into_any();
        }
        let Some(p) = plan.get() else {
            return view! {
                <p class="muted improve-loading" role="status">
                    <span class="spinner"></span>
                    {move || format!(" {}", t("improve.estimating"))}
                </p>
            }
            .into_any();
        };
        let nothing = p.files.is_empty();
        let omitted = p.omitted.clone();
        let truncated = p.truncated.clone();
        view! {
            <div class="improve-plan">
                <p class="muted">{move || t("improve.plan_intro")}</p>
                <dl class="improve-estimate" aria-label=move || t("improve.estimate")>
                    <div><dt>{move || t("improve.files")}</dt><dd class="improve-files-count">{p.files.len()}</dd></div>
                    <div><dt>{move || t("improve.lines")}</dt><dd>{p.lines}</dd></div>
                    <div><dt>{move || t("improve.tokens")}</dt><dd class="improve-tokens">{format!("≈ {}", format_tokens(p.tokens))}</dd></div>
                    <div class="improve-model">
                        <dt>{move || t("improve.provider")}</dt>
                        <dd class="improve-provider" title=format!("{} · {}", p.provider, p.model)>
                            <ModelSwitcher on_change=Callback::new(move |()| load_plan()) />
                        </dd>
                    </div>
                </dl>
                <p class="muted improve-memory">
                    {move || if p.memory { t("improve.memory_on") } else { t("improve.memory_off") }}
                </p>
                {(!omitted.is_empty()).then(|| view! {
                    <Callout kind="info">
                        {tf("improve.omitted", &[("files", omitted.join(", "))])}
                    </Callout>
                })}
                {(!truncated.is_empty()).then(|| view! {
                    <Callout kind="warn">
                        {tf("improve.truncated", &[("files", truncated.join(", "))])}
                    </Callout>
                })}
                {nothing.then(|| view! { <Callout kind="warn">{move || t("improve.nothing_to_send")}</Callout> })}
                <div class="improve-ai-toggle">
                    <Toggle
                        checked=Signal::derive(move || detect_ai.get())
                        on_change=Callback::new(move |v| detect_ai.set(v))
                        label=Signal::derive(move || t("improve.detect_ai"))
                    />
                    <p class="muted improve-hint">{move || t("improve.detect_ai_hint")}</p>
                </div>
            </div>
        }
            .into_any()
    };

    let running_view = move || {
        let elapsed = move || now.get().saturating_sub(started_ms.get());
        let (provider, model, files, input) = plan.with_untracked(|p| {
            p.as_ref().map_or_else(Default::default, |p| {
                (p.provider.clone(), p.model.clone(), p.files.len(), p.tokens)
            })
        });
        let provider = StoredValue::new(provider);
        let model = StoredValue::new(model);
        let ai = detect_ai.get_untracked();
        let step_text = move |step: RunStep, state: StepState| -> (String, String) {
            scan.with(|s| match step {
                RunStep::Prepared => (
                    t("improve.step_prepared"),
                    tpf(
                        "improve.step_prepared_one",
                        "improve.step_prepared_many",
                        files,
                        &[("tokens", format_tokens(input))],
                    ),
                ),
                RunStep::Waiting => {
                    let p = [("provider", provider.get_value())];
                    if s.is_thinking() {
                        return (
                            tf("improve.step_thinking", &p),
                            tf(
                                "improve.step_thinking_detail",
                                &[
                                    ("tokens", format_tokens(output_tokens(s.thinking))),
                                    ("model", model.get_value()),
                                ],
                            ),
                        );
                    }
                    let title = if state == StepState::Done {
                        tf("improve.step_answering", &p)
                    } else {
                        tf("improve.step_waiting", &p)
                    };
                    (title, model.get_value())
                }
                RunStep::Findings => {
                    let detail = match state {
                        StepState::Pending => String::new(),
                        _ if s.findings == 0 => t("improve.step_findings_reading"),
                        _ => tp(
                            "improve.step_findings_one",
                            "improve.step_findings_many",
                            s.findings,
                        ),
                    };
                    let detail = match (&s.last_path, state, s.in_estimates) {
                        (Some(path), StepState::Active, false) => {
                            format!(
                                "{detail} · {}",
                                tf("improve.step_file", &[("path", path.clone())])
                            )
                        }
                        _ => detail,
                    };
                    (t("improve.step_findings"), detail)
                }
                RunStep::AiEstimate => {
                    let detail = if state == StepState::Pending {
                        t("improve.step_ai_pending")
                    } else {
                        tp("improve.step_ai_one", "improve.step_ai_many", s.estimates)
                    };
                    (t("improve.step_ai"), detail)
                }
            })
        };
        let steps = move || {
            scan.with(|s| run_steps(s, ai))
                .into_iter()
                .map(|(step, state)| {
                    let (title, detail) = step_text(step, state);
                    let thinking = step == RunStep::Waiting && scan.with(StreamScan::is_thinking);
                    view! {
                        <li
                            class=format!("improve-run-step {}", step_class(state))
                            aria-current=(state == StepState::Active).then_some("step")
                        >
                            <span class="improve-run-mark" aria-hidden="true">
                                {match state {
                                    StepState::Done => view! { <Icon name="check" /> }.into_any(),
                                    _ if thinking => view! { <Icon name="sparkle" /> }.into_any(),
                                    _ => view! { <Icon name=step_icon(step) /> }.into_any(),
                                }}
                            </span>
                            <div class="improve-run-text">
                                <span class="improve-run-label">{title}</span>
                                {(!detail.is_empty()).then(|| view! { <span class="improve-run-detail">{detail}</span> })}
                            </div>
                            {(state == StepState::Active).then(|| view! { <span class="spinner" aria-hidden="true"></span> })}
                        </li>
                    }
                })
                .collect_view()
        };
        let chars = move || scan.with(|s| s.chars);
        let long_thinking = move || scan.with(StreamScan::is_thinking) && elapsed() >= 30_000;
        view! {
            <div class="improve-running">
                <div class="improve-run-head">
                    <span class="improve-run-orb" aria-hidden="true"><Icon name="sparkle" /></span>
                    <div class="improve-run-title">
                        <strong>{move || t("improve.running")}</strong>
                        <span class="muted">{move || format!("{} · {}", provider.get_value(), model.get_value())}</span>
                    </div>
                </div>
                <div class="improve-run-bar" aria-hidden="true"><span></span></div>
                <ol class="improve-run-steps" role="status" aria-live="polite" aria-label=move || t("ui.progress")>
                    {steps}
                </ol>
                <Show when=move || scan.with(|s| slow_start(s, elapsed()))>
                    <p class="improve-run-slow">
                        <Icon name="clock" />
                        <span>{move || t("improve.slow")}</span>
                    </p>
                </Show>
                <Show when=long_thinking>
                    <p class="improve-run-slow thinking">
                        <Icon name="sparkle" />
                        <span>{move || t("improve.thinking_long")}</span>
                    </p>
                </Show>
                <section class="improve-usage" aria-label=move || t("improve.usage")>
                    <dl class="improve-usage-grid">
                        <div>
                            <dt><Icon name="arrow-up" />{move || format!(" {}", t("improve.usage_input"))}</dt>
                            <dd class="improve-usage-input">{format!("≈ {}", format_tokens(input))}</dd>
                        </div>
                        <div>
                            <dt><Icon name="arrow-down" />{move || format!(" {}", t("improve.usage_output"))}</dt>
                            <dd class="improve-usage-output">{move || format!("≈ {}", format_tokens(output_tokens(chars())))}</dd>
                        </div>
                        <div>
                            <dt><Icon name="sparkle" />{move || format!(" {}", t("improve.usage_thinking"))}</dt>
                            <dd class="improve-usage-thinking">{move || format!("≈ {}", format_tokens(output_tokens(scan.with(|s| s.thinking))))}</dd>
                        </div>
                        <div>
                            <dt><Icon name="layers" />{move || format!(" {}", t("improve.usage_total"))}</dt>
                            <dd class="improve-usage-total">{move || format!(
                                "≈ {}",
                                format_tokens(input + output_tokens(chars()) + output_tokens(scan.with(|s| s.thinking))),
                            )}</dd>
                        </div>
                        <div>
                            <dt><Icon name="rocket" />{move || format!(" {}", t("improve.usage_speed"))}</dt>
                            <dd>{move || tokens_per_second(chars(), elapsed()).map_or_else(
                                || "—".to_string(),
                                |n| tf("improve.usage_speed_value", &[("n", n.to_string())]),
                            )}</dd>
                        </div>
                        <div>
                            <dt><Icon name="clock" />{move || format!(" {}", t("improve.usage_elapsed"))}</dt>
                            <dd class="improve-usage-elapsed">{move || format_elapsed(elapsed())}</dd>
                        </div>
                    </dl>
                    <p class="improve-usage-note">
                        {move || format!(
                            "{} · {}",
                            tf("improve.received", &[("n", chars().to_string())]),
                            t("improve.usage_note"),
                        )}
                    </p>
                </section>
            </div>
        }
    };

    let finding_card = move |f: ImprovementFindingDto, estimates: Vec<AiCodeEstimateDto>| {
        let sev = severity_label(f.severity);
        let cat = category_label(f.category);
        let badge = estimate_for(&f, &estimates).cloned();
        let id = f.id.clone();
        let id_draft = f.id.clone();
        let id_applied = f.id.clone();
        let copy = f.clone();
        let discard = f.id.clone();
        let draft = f.clone();
        let apply = f.clone();
        let has_diff = f.suggested_diff.is_some();
        let card_label = format!("{} · {} · {}", sev, cat, location(&f));
        view! {
            <li class=format!("improve-finding sev-{}", severity_value(f.severity)) data-id=id aria-label=card_label>
                <header class="improve-finding-head">
                    <span class=format!("badge improve-sev {}", severity_value(f.severity))>{sev.clone()}</span>
                    <span class=format!("badge improve-cat {}", category_value(f.category))>{cat.clone()}</span>
                    <span class=format!(
                        "badge improve-basis {}",
                        if f.basis == FindingBasisDto::Evidence { "evidence" } else { "inference" },
                    )>
                        {if f.basis == FindingBasisDto::Evidence { t("improve.evidence") } else { t("improve.inference") }}
                    </span>
                    {badge.map(|e| {
                        let title = e.signals.join(" · ");
                        view! {
                            <span class=format!("badge improve-ai-badge {}", likelihood_class(e.likelihood)) title=title>
                                {likelihood_label(&e)}
                            </span>
                        }
                    })}
                    <span class="mono improve-loc">{location(&f)}</span>
                </header>
                <p class="improve-message">{f.message.clone()}</p>
                {f.suggested_diff.clone().map(|d| view! {
                    <details class="improve-suggested">
                        <summary>{move || t("improve.suggested_diff")}</summary>
                        {diff_block(d)}
                    </details>
                })}
                <div class="improve-actions">
                    <button
                        class="btn sm ghost improve-copy"
                        type="button"
                        on:click=move |_| {
                            copy_to_clipboard(&finding_markdown(&copy, &severity_label(copy.severity), &category_label(copy.category)));
                            store.success(t("improve.copied"), None);
                        }
                    >
                        <Icon name="copy" />
                        {move || format!(" {}", t("improve.copy"))}
                    </button>
                    {can_draft.then(|| view! {
                        <button
                            class="btn sm ghost improve-draft"
                            type="button"
                            disabled=move || drafted.with(|l| l.contains(&id_draft))
                            on:click=move |_| to_draft(draft.clone())
                        >
                            <Icon name="pencil" />
                            {move || format!(" {}", t("improve.to_draft"))}
                        </button>
                    })}
                    {has_diff.then(|| view! {
                        <button
                            class="btn sm improve-apply"
                            type="button"
                            disabled=move || applied.with(|l| l.contains(&id_applied))
                            on:click=move |_| start_apply(apply.clone())
                        >
                            <Icon name="check" />
                            {move || format!(" {}", t("improve.apply"))}
                        </button>
                    })}
                    <span class="grow"></span>
                    <button
                        class="btn sm ghost improve-discard"
                        type="button"
                        on:click=move |_| discarded.update(|l| l.push(discard.clone()))
                    >
                        <Icon name="close" />
                        {move || format!(" {}", t("review.discard"))}
                    </button>
                </div>
            </li>
        }
    };

    let results_view = move || {
        let Some(r) = report.get() else {
            return ().into_any();
        };
        let counts = severity_counts(&r.findings, &discarded.get());
        let list = visible_findings(
            &r.findings,
            &discarded.get(),
            &filter.get(),
            &r.ai_estimates,
        );
        let groups = group_by_severity(&list);
        let careful = careful_files(&r.ai_estimates);
        let estimates = r.ai_estimates.clone();
        let detection = r.ai_detection;
        let total = counts.iter().sum::<usize>();
        let nothing_found = r.findings.is_empty();
        let sev_toggle = move |s: ImprovementSeverityDto| {
            let i = severity_index(s);
            view! {
                <button
                    class=move || format!(
                        "btn sm improve-filter-sev {}{}",
                        severity_value(s),
                        if filter.with(|f| f.severities[i]) { " active" } else { "" },
                    )
                    type="button"
                    aria-pressed=move || filter.with(|f| f.severities[i]).to_string()
                    on:click=move |_| filter.update(|f| f.severities[i] = !f.severities[i])
                >
                    {format!("{} ({})", severity_label(s), counts[i])}
                </button>
            }
        };
        view! {
            <div class="improve-results">
                <p class="improve-summary" role="status">
                    {tpf("improve.summary_one", "improve.summary_many", total, &[("files", r.analyzed.len().to_string())])}
                </p>
                {(!r.truncated.is_empty()).then(|| view! {
                    <Callout kind="warn">{tf("improve.truncated", &[("files", r.truncated.join(", "))])}</Callout>
                })}
                {r.incomplete.then(|| view! {
                    <Callout kind="warn">{move || t("review.ai_incomplete")}</Callout>
                })}
                {detection.then(|| view! {
                    <div class="improve-disclaimer" role="note">
                        <Icon name="warn" />
                        <span>{move || t("improve.ai_disclaimer")}</span>
                    </div>
                })}
                <div class="improve-filters" role="group" aria-label=move || t("improve.filters")>
                    {SEVERITIES.into_iter().map(sev_toggle).collect_view()}
                    <select
                        class="select improve-filter-cat"
                        aria-label=move || t("improve.category")
                        prop:value=move || filter.with(|f| f.category.map(category_value).unwrap_or_default().to_string())
                        on:change=move |e| {
                            let v = event_target_value(&e);
                            filter.update(|f| f.category = category_from_value(&v));
                        }
                    >
                        <option value="">{move || t("improve.all_categories")}</option>
                        {CATEGORIES
                            .into_iter()
                            .map(|c| view! { <option value=category_value(c)>{category_label(c)}</option> })
                            .collect_view()}
                    </select>
                    {detection.then(|| view! {
                        <button
                            class=move || format!("btn sm improve-filter-careful{}", if filter.with(|f| f.careful) { " active" } else { "" })
                            type="button"
                            aria-pressed=move || filter.with(|f| f.careful).to_string()
                            on:click=move |_| filter.update(|f| f.careful = !f.careful)
                        >
                            <Icon name="eye" />
                            {format!(" {} ({})", t("improve.careful"), careful.len())}
                        </button>
                    })}
                </div>
                {if nothing_found && r.incomplete {
                    ().into_any()
                } else if nothing_found {
                    view! { <p class="muted improve-empty">{move || t("improve.nothing_found")}</p> }.into_any()
                } else if groups.is_empty() {
                    view! { <p class="muted improve-empty">{move || t("improve.no_match")}</p> }.into_any()
                } else {
                    groups
                        .into_iter()
                        .map(|(s, items)| {
                            let estimates = estimates.clone();
                            view! {
                                <section class="improve-group" aria-label=severity_label(s)>
                                    <h3 class="improve-group-title">
                                        <span class="grow">{severity_label(s)}</span>
                                        <span class="sec-count">{items.len()}</span>
                                    </h3>
                                    <ul class="improve-list">
                                        {items.into_iter().map(|f| finding_card(f, estimates.clone())).collect_view()}
                                    </ul>
                                </section>
                            }
                        })
                        .collect_view()
                        .into_any()
                }}
                {(detection && !r.ai_estimates.is_empty()).then(|| view! {
                    <details class="improve-ai-section">
                        <summary>{move || t("improve.ai_section")}</summary>
                        <ul class="improve-ai-list">
                            {r.ai_estimates
                                .iter()
                                .map(|e| view! {
                                    <li class="improve-ai-item">
                                        <span class=format!("badge improve-ai-badge {}", likelihood_class(e.likelihood))>{likelihood_label(e)}</span>
                                        <span class="mono">{estimate_location(e)}</span>
                                        <span class="muted">{e.signals.join(" · ")}</span>
                                    </li>
                                })
                                .collect_view()}
                        </ul>
                    </details>
                })}
            </div>
        }
            .into_any()
    };

    let apply_view = move |f: ImprovementFindingDto, step: usize| {
        let diff = f.suggested_diff.clone().unwrap_or_default();
        let steps = view! {
            <ol class="steps improve-apply-steps" aria-label=move || t("ui.progress")>
                <li class=if step == 0 { "step active" } else { "step done" } aria-current=(step == 0).then_some("step")>
                    <span class="num">"1"</span>{move || t("improve.step_preview")}
                </li>
                <li class=if step == 1 { "step active" } else { "step" } aria-current=(step == 1).then_some("step")>
                    <span class="num">"2"</span>{move || t("wizard.step_summary")}
                </li>
            </ol>
        };
        let body = if step == 0 {
            view! {
                <p class="muted">{tf("improve.apply_intro", &[("loc", location(&f))])}</p>
                {diff_block(diff)}
                {move || match check.get() {
                    None => view! {
                        <p class="muted" role="status"><span class="spinner"></span>{move || format!(" {}", t("improve.checking"))}</p>
                    }.into_any(),
                    Some(Ok(c)) if c.ok => view! {
                        <Callout kind="info">{tf("improve.check_ok", &[("files", c.files.join(", "))])}</Callout>
                    }.into_any(),
                    Some(Ok(c)) => view! {
                        <div class="improve-check-failed">
                            <Callout kind="danger">{t("improve.check_failed")}</Callout>
                            <pre class="mono improve-check-message">{c.message.unwrap_or_default()}</pre>
                        </div>
                    }.into_any(),
                    Some(Err(m)) => view! { <Callout kind="danger">{m}</Callout> }.into_any(),
                }}
            }
                .into_any()
        } else {
            let files = check
                .get_untracked()
                .and_then(Result::ok)
                .map(|c| c.files)
                .unwrap_or_default();
            view! {
                <ul class="summary-list improve-apply-summary">
                    <li>{tf("improve.summary_files", &[("files", files.join(", "))])}</li>
                    <li>{move || t("improve.summary_no_commit")}</li>
                    <li>{move || t("improve.summary_undo")}</li>
                </ul>
            }
            .into_any()
        };
        view! { {steps} <div class="improve-apply-body">{body}</div> }
    };

    let footer = move || {
        match phase.get() {
            Phase::Plan => {
                let ready = plan.with(|p| p.as_ref().is_some_and(|p| !p.files.is_empty()));
                let tokens = plan.with(|p| p.as_ref().map_or(0, |p| p.tokens));
                view! {
                    <button class="btn ghost" type="button" on:click=move |_| close.run(())>{move || t("common.cancel")}</button>
                    <div class="grow"></div>
                    <button class="btn ai improve-run" type="button" disabled=!ready on:click=move |_| run()>
                        <Icon name="sparkle" />
                        {format!(" {}", tf("improve.run", &[("tokens", format_tokens(tokens))]))}
                    </button>
                }
                    .into_any()
            }
            Phase::Running => view! {
                <div class="grow"></div>
                <button class="btn improve-cancel" type="button" on:click=move |_| stop()>
                    {move || t("improve.cancel")}
                </button>
            }
                .into_any(),
            Phase::Results => view! {
                <div class="grow"></div>
                <button class="btn primary" type="button" on:click=move |_| close.run(())>{move || t("common.close")}</button>
            }
                .into_any(),
            Phase::Apply(f, step) => {
                let ok = check.with(|c| matches!(c, Some(Ok(c)) if c.ok));
                let f2 = (*f).clone();
                view! {
                    <button
                        class="btn ghost"
                        type="button"
                        disabled=move || applying.get()
                        on:click=move |_| phase.set(Phase::Results)
                    >
                        {move || t("common.cancel")}
                    </button>
                    <div class="grow"></div>
                    {(step == 1).then(|| {
                        let back = f2.clone();
                        view! {
                            <button
                                class="btn"
                                type="button"
                                disabled=move || applying.get()
                                on:click=move |_| phase.set(Phase::Apply(Box::new(back.clone()), 0))
                            >
                                <Icon name="chevron-left" />
                                {move || t("common.back")}
                            </button>
                        }
                    })}
                    {if step == 0 {
                        let next = f2.clone();
                        view! {
                            <button
                                class="btn primary improve-next"
                                type="button"
                                disabled=!ok
                                on:click=move |_| phase.set(Phase::Apply(Box::new(next.clone()), 1))
                            >
                                {move || t("common.next")}
                            </button>
                        }
                            .into_any()
                    } else {
                        let go = f2.clone();
                        view! {
                            <button
                                class="btn primary improve-confirm-apply"
                                type="button"
                                disabled=move || applying.get()
                                on:click=move |_| confirm_apply(go.clone())
                            >
                                <Show when=move || applying.get()><span class="spinner"></span></Show>
                                {move || t("improve.confirm_apply")}
                            </button>
                        }
                            .into_any()
                    }}
                }
                    .into_any()
            }
        }
    };

    view! {
        <Dialog
            title=Signal::derive(move || tf("improve.title", &[("target", label.get_value())]))
            on_close=close
            width=860
            footer=Box::new(move || view! { {footer} }.into_any())
        >
            <div class="improve-dialog">
                {move || match phase.get() {
                    Phase::Plan => plan_view().into_any(),
                    Phase::Running => running_view().into_any(),
                    Phase::Results => results_view(),
                    Phase::Apply(f, step) => apply_view(*f, step).into_any(),
                }}
            </div>
        </Dialog>
    }
}
