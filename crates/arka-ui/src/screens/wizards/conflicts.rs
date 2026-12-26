//! F-07.6: Conflict Wizard (resumen → archivo a archivo → revisión → continuar).
//!
//! Reutiliza el editor de 3 paneles (F-07.2) y la IA (F-07.3): el wizard solo ordena el
//! recorrido. Marcar resuelto, continuar, saltar y abortar pasan por los comandos existentes.

use arka_contract::{
    AbortOperation, AiSettings, ConflictFileDto, ConflictSessionDto, ConflictSuggestionDto,
    ContinueOperation, MarkConflictResolved, OperationStepDto, SkipOperation, VcConflictFile,
    VcConflictResultDiff, VcConflictSession,
};
use leptos::prelude::*;

use crate::components::conflict_editor::ConflictEditor;
use crate::components::diff_view::DiffView;
use crate::components::ui::{Callout, Wizard};
use crate::conflict_wizard::{
    STEP_FILES, STEP_FINISH, STEP_REVIEW, STEP_SUMMARY, can_finish, continue_label,
    next_with_markers, operation_name, pick_file, progress, sides_text, step_label, total_blocks,
    track_files,
};
use crate::i18n::{t, tf, tp, ts};
use crate::ipc::call;
use crate::load_gate::LoadGate;
use crate::store::Store;
use crate::util::spawn;

#[component]
pub fn ConflictWizard(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(STEP_SUMMARY);
    let session = RwSignal::new(None::<ConflictSessionDto>);
    let load_error = RwSignal::new(None::<String>);
    let known = StoredValue::new(Vec::<String>::new());
    let last_step = StoredValue::new(None::<OperationStepDto>);
    let selected = RwSignal::new(None::<String>);
    let conflict_file = RwSignal::new(None::<ConflictFileDto>);
    // `Memo`: recargar el mismo archivo no recrea el editor (guarda dentro lo que no se ha guardado).
    let conflict_loaded = Memo::new(move |_| conflict_file.with(Option::is_some));
    let conflict_error = RwSignal::new(None::<String>);
    let reload_file = RwSignal::new(0u32);
    let file_gate = StoredValue::new(LoadGate::<String>::default());
    let busy = RwSignal::new(false);
    let confirm_abort = RwSignal::new(false);
    let ai_available = RwSignal::new(false);
    let pending_ai = RwSignal::new(None::<ConflictSuggestionDto>);

    let load = move || {
        let repo = path.get_value();
        spawn(async move {
            match call(VcConflictSession { repo }).await {
                Ok(s) => {
                    // A6 (#412): el asistente pudo cerrarse durante la llamada.
                    let (Some(previous), Some(step), Some(current)) = (
                        known.try_get_value(),
                        last_step.try_get_value(),
                        selected.try_get_untracked(),
                    ) else {
                        return;
                    };
                    known.set_value(track_files(&previous, step, &s));
                    last_step.set_value(s.step);
                    selected.try_set(pick_file(&s.files, current.as_deref()));
                    load_error.try_set(None);
                    session.try_set(Some(s));
                    reload_file.try_update(|n| *n += 1);
                }
                Err(e) => {
                    load_error.try_set(Some(e.message));
                }
            }
        });
    };
    load();

    spawn(async move {
        if let Ok(settings) = call(AiSettings).await {
            ai_available.try_set(settings.providers.iter().any(|p| p.configured));
        }
    });

    // Archivo del editor: se recarga al elegir otro o tras guardar.
    Effect::new(move |_| {
        reload_file.track();
        let Some(p) = selected.get() else {
            file_gate.update_value(LoadGate::cancel);
            conflict_file.set(None);
            return;
        };
        // Sin notificar en balde: el aviso recrearía el editor.
        if conflict_error.with_untracked(Option::is_some) {
            conflict_error.set(None);
        }
        let Some(ticket) = file_gate.try_update_value(|g| g.begin(p.clone())) else {
            return;
        };
        if ticket.clear {
            conflict_file.set(None);
        }
        let repo = path.get_value();
        spawn(async move {
            let result = call(VcConflictFile { repo, path: p }).await;
            // Se eligió otro archivo mientras tanto: su editor no puede mostrar este.
            if file_gate.try_with_value(|g| g.accepts(ticket.id)) != Some(true) {
                return;
            }
            match result {
                Ok(file) => {
                    conflict_file.try_set(Some(file));
                }
                Err(e) => {
                    conflict_error.try_set(Some(e.message));
                }
            }
        });
    });

    let changed = Callback::new(move |()| {
        on_done.run(());
        load();
    });

    let mark = move |file: String| {
        busy.set(true);
        let repo = path.get_value();
        spawn(async move {
            match call(MarkConflictResolved { repo, path: file }).await {
                Ok(()) => {
                    store.success(t("conflict.resolved"), Some(t("conflict.resolved_hint")));
                    changed.try_run(());
                }
                Err(e) => store.report(&e, &t("conflict.mark_failed")),
            }
            busy.try_set(false);
        });
    };

    // Continuar / saltar: si el siguiente commit del rebase vuelve a chocar, el wizard sigue.
    let advance = move |skip: bool| {
        busy.set(true);
        let repo = path.get_value();
        spawn(async move {
            let result = if skip {
                call(SkipOperation { repo }).await
            } else {
                call(ContinueOperation { repo }).await
            };
            busy.try_set(false);
            match result {
                Ok(outcome) if outcome.in_progress && !outcome.conflicted_files.is_empty() => {
                    store.success(t("conflict_wizard.next_commit"), Some(outcome.message));
                    selected.try_set(None);
                    step.try_set(STEP_SUMMARY);
                    changed.try_run(());
                }
                Ok(outcome) => {
                    store.success(t("repo.operation_updated"), Some(outcome.message));
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("repo.operation_failed")),
            }
        });
    };

    let abort = move || {
        busy.set(true);
        let repo = path.get_value();
        spawn(async move {
            match call(AbortOperation { repo }).await {
                Ok(outcome) => {
                    store.success(t("conflict_wizard.aborted"), Some(outcome.message));
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("repo.operation_failed")),
            }
            busy.try_set(false);
        });
    };

    let op = move || session.with(|s| s.as_ref().and_then(|s| s.operation));
    let has_operation = move || op().is_some();
    let finished = move || session.with(|s| s.as_ref().is_some_and(can_finish));

    let header = move || {
        let s = session.get()?;
        let name = operation_name(s.operation);
        let label = step_label(s.step);
        let files = s.files.clone();
        let (done, total) = progress(&known.get_value(), &files);
        Some(view! {
            <div class="conflict-wizard-head">
                <span class="operation-badge">{name}</span>
                {label.map(|l| view! { <span class="badge mono">{l}</span> })}
                {s.branch.clone().map(|b| view! { <span class="mono ellipsis">{b}</span> })}
                <div class="grow"></div>
                <span class="muted">
                    {tf("conflict_wizard.progress", &[("done", done.to_string()), ("total", total.to_string())])}
                </span>
                <progress class="conflict-progress" max=total.max(1).to_string() value=done.to_string()></progress>
            </div>
        })
    };

    let summary = move || {
        let Some(s) = session.get() else {
            return view! { <div class="row muted"><span class="spinner"></span>{move || t("conflict_wizard.loading")}</div> }.into_any();
        };
        let (operation_kind, swapped) = (s.operation, s.sides_swapped);
        let ours = s.ours.clone().unwrap_or_else(|| "HEAD".into());
        let theirs = s.theirs.clone().unwrap_or_else(|| "—".into());
        let blocks = total_blocks(&s.files) as usize;
        let files = s.files.len();
        let commit = s.commit_summary.clone();
        let skip = s.can_skip;
        let operation = s.operation.is_some();
        view! {
            <div class="col conflict-summary">
                <div class="conflict-sides">
                    <div class="conflict-side-card ours">
                        <strong>{move || t("conflict.ours")}</strong>
                        <span class="mono">{ours.clone()}</span>
                        <span class="muted">{move || sides_text(operation_kind, swapped).0}</span>
                    </div>
                    <div class="conflict-side-card theirs">
                        <strong>{move || t("conflict.theirs")}</strong>
                        <span class="mono">{theirs.clone()}</span>
                        <span class="muted">{move || sides_text(operation_kind, swapped).1}</span>
                    </div>
                </div>
                {commit.map(|c| view! {
                    <p>{move || t("conflict_wizard.applying")} " " <strong>{c.clone()}</strong></p>
                })}
                {s.sides_swapped.then(|| view! {
                    <Callout kind="warn">{move || t("conflict_wizard.rebase_swapped")}</Callout>
                })}
                <p>
                    <strong>{tp("conflict_wizard.files_one", "conflict_wizard.files_many", files)}</strong>
                    " · "
                    {tp("conflict.blocks_one", "conflict.blocks_many", blocks)}
                </p>
                <div class="preview-block">
                    <div class="preview-title">{move || t("conflict_wizard.options")}</div>
                    <ul class="conflict-options">
                        <li>{move || t("conflict_wizard.option_resolve")}</li>
                        {operation.then(|| view! { <li>{move || t("conflict_wizard.option_abort")}</li> })}
                        {skip.then(|| view! { <li>{move || t("conflict_wizard.option_skip")}</li> })}
                    </ul>
                </div>
                {skip.then(|| view! {
                    <div class="row">
                        <button
                            class="btn"
                            disabled=move || busy.get()
                            on:click=move |_| advance(true)
                            title=move || t("repo.conflicts_skip_hint")
                        >
                            {move || t("conflict_wizard.skip_commit")}
                        </button>
                    </div>
                })}
            </div>
        }
        .into_any()
    };

    let files_step = move || {
        let files = session.with(|s| s.as_ref().map(|s| s.files.clone()).unwrap_or_default());
        if files.is_empty() {
            return view! { <Callout kind="info">{move || t("conflict_wizard.no_pending")}</Callout> }.into_any();
        }
        let list = files
            .iter()
            .map(|f| {
                let p = f.path.clone();
                let p2 = p.clone();
                let ready = !f.has_markers;
                let blocks = f.blocks as usize;
                view! {
                    <li>
                        <button
                            class=move || if selected.with(|s| s.as_deref() == Some(p.as_str())) { "conflict-file active" } else { "conflict-file" }
                            on:click=move |_| selected.set(Some(p2.clone()))
                        >
                            <span class="mono ellipsis grow">{f.path.clone()}</span>
                            {if ready {
                                view! { <span class="conflict-state resolved">{move || t("conflict_wizard.ready")}</span> }.into_any()
                            } else {
                                view! { <span class="badge">{tp("conflict.blocks_one", "conflict.blocks_many", blocks)}</span> }.into_any()
                            }}
                        </button>
                    </li>
                }
            })
            .collect_view();
        view! {
            <div class="conflict-wizard-files">
                <ul class="conflict-file-list" aria-label=move || t("repo.conflicts_title")>{list}</ul>
                <div class="conflict-wizard-editor">
                    <div class="row">
                        <div class="grow"></div>
                        <button
                            class="btn sm"
                            on:click=move |_| {
                                let files = session.with(|s| s.as_ref().map(|s| s.files.clone()).unwrap_or_default());
                                if let Some(next) = next_with_markers(&files, selected.get_untracked().as_deref()) {
                                    selected.set(Some(next));
                                }
                            }
                        >
                            {move || t("conflict_wizard.next_file")}
                        </button>
                    </div>
                    {move || {
                        if let Some(e) = conflict_error.get() {
                            return view! { <Callout kind="danger">{e}</Callout> }.into_any();
                        }
                        if !conflict_loaded.get() {
                            return view! { <div class="row muted"><span class="spinner"></span>{move || t("changes.loading_conflict")}</div> }.into_any();
                        }
                        view! {
                            <ConflictEditor
                                repo=path.get_value()
                                file=Signal::derive(move || conflict_file.get())
                                ai_available=Signal::derive(move || ai_available.get())
                                pending_ai=Signal::derive(move || pending_ai.get())
                                on_clear_pending=move |()| pending_ai.set(None)
                                on_changed=changed
                                hide_mark=true
                            />
                        }
                        .into_any()
                    }}
                </div>
            </div>
        }
        .into_any()
    };

    let review_step = move || {
        let files = session.with(|s| s.as_ref().map(|s| s.files.clone()).unwrap_or_default());
        if files.is_empty() {
            return view! { <Callout kind="success">{move || t("conflict_wizard.all_marked")}</Callout> }.into_any();
        }
        let items = files
            .into_iter()
            .map(|f| {
                let file = f.path.clone();
                let edit = f.path.clone();
                let header = view! { <div class="preview-title mono">{f.path.clone()}</div> };
                if f.has_markers {
                    view! {
                        <div class="preview-block conflict-review">
                            {header}
                            <Callout kind="warn">
                                {move || t("conflict.still_markers")} " "
                                <button class="btn sm" on:click=move |_| {
                                    selected.set(Some(edit.clone()));
                                    step.set(STEP_FILES);
                                }>{move || t("conflict_wizard.edit_file")}</button>
                            </Callout>
                        </div>
                    }
                    .into_any()
                } else {
                    view! {
                        <div class="preview-block conflict-review">
                            {header}
                            <ResultDiff repo=path.get_value() path=f.path.clone() />
                            <div class="row">
                                <div class="grow"></div>
                                <button
                                    class="btn primary sm"
                                    disabled=move || busy.get()
                                    on:click=move |_| mark(file.clone())
                                    title=move || t("conflict.add_to_index")
                                >
                                    {move || t("conflict.mark_resolved")}
                                </button>
                            </div>
                        </div>
                    }
                    .into_any()
                }
            })
            .collect_view();
        view! {
            <div class="col">
                <p class="muted">{move || t("conflict_wizard.review_hint")}</p>
                {items}
            </div>
        }
        .into_any()
    };

    let finish_step = move || {
        let s = session.get()?;
        let (done, _) = progress(&known.get_value(), &s.files);
        let label = step_label(s.step);
        Some(view! {
            <div class="col">
                <p>{tp("conflict_wizard.marked_one", "conflict_wizard.marked_many", done)}</p>
                {label.map(|l| view! { <p class="muted">{tf("conflict_wizard.finish_step", &[("step", l)])}</p> })}
                <Callout kind="info">
                    {if s.operation.is_some() {
                        t("conflict_wizard.finish_hint")
                    } else {
                        t("conflict_wizard.finish_hint_stash")
                    }}
                </Callout>
            </div>
        })
    };

    let abort_view = move || {
        let s = session.get();
        let name = operation_name(s.as_ref().and_then(|s| s.operation));
        let branch = s
            .as_ref()
            .and_then(|s| s.branch.clone())
            .unwrap_or_else(|| "HEAD".into());
        let files = s.as_ref().map_or(0, |s| s.files.len());
        let (done, _) = s
            .as_ref()
            .map_or((0, 0), |s| progress(&known.get_value(), &s.files));
        view! {
            <div class="col">
                <Callout kind="danger">
                    <strong>{tf("conflict_wizard.abort_title", &[("name", name.to_string())])}</strong>
                    <ul>
                        <li>{tf("conflict_wizard.abort_back", &[("branch", branch)])}</li>
                        <li>{tf("conflict_wizard.abort_discard", &[("done", done.to_string()), ("pending", files.to_string())])}</li>
                    </ul>
                </Callout>
                <div class="row">
                    <button class="btn" disabled=move || busy.get() on:click=move |_| confirm_abort.set(false)>
                        {move || t("common.back")}
                    </button>
                    <div class="grow"></div>
                    <button class="btn danger solid" disabled=move || busy.get() on:click=move |_| abort()>
                        {tf("conflict_wizard.abort_do", &[("name", name.to_string())])}
                    </button>
                </div>
            </div>
        }
    };

    let body = move || {
        if let Some(e) = load_error.get() {
            return view! { <Callout kind="danger">{e}</Callout> }.into_any();
        }
        if confirm_abort.get() {
            return abort_view().into_any();
        }
        let content = match step.get() {
            STEP_SUMMARY => summary().into_any(),
            STEP_FILES => files_step().into_any(),
            STEP_REVIEW => review_step().into_any(),
            _ => finish_step().into_any(),
        };
        view! {
            {header}
            {content}
            <Show when=has_operation>
                <div class="row conflict-wizard-abort">
                    <div class="grow"></div>
                    <button class="btn ghost danger sm" disabled=move || busy.get() on:click=move |_| confirm_abort.set(true)>
                        {move || tf("conflict_wizard.abort_open", &[("name", operation_name(op()).to_string())])}
                    </button>
                </div>
            </Show>
        }
        .into_any()
    };

    view! {
        <Wizard
            title=move || t("conflict_wizard.title")
            steps=vec![
                ts("conflict_wizard.step_summary"),
                ts("conflict_wizard.step_files"),
                ts("conflict_wizard.step_review"),
                ts("conflict_wizard.step_finish"),
            ]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| match step.get_untracked() {
                STEP_FINISH => {
                    if has_operation() {
                        advance(false);
                    } else {
                        on_done.run(());
                        on_close.run(());
                    }
                }
                s => step.set(s + 1),
            }
            next_disabled=Signal::derive(move || {
                session.with(Option::is_none)
                    || (step.get() >= STEP_REVIEW && !finished())
            })
            next_label=Signal::derive(move || {
                Some(match step.get() {
                    STEP_SUMMARY => t("conflict_wizard.start"),
                    STEP_FILES => t("conflict_wizard.step_review"),
                    STEP_REVIEW => t("common.next"),
                    _ => continue_label(op()).to_string(),
                })
            })
            busy=Signal::derive(move || busy.get())
            hide_footer=Signal::derive(move || confirm_abort.get())
        >
            {body}
        </Wizard>
    }
}

/// F-07.6: diff de `HEAD` al resultado de un archivo, para revisarlo antes de marcarlo.
#[component]
fn ResultDiff(repo: String, path: String) -> impl IntoView {
    let diff = RwSignal::new(None::<String>);
    let error = RwSignal::new(None::<String>);
    spawn(async move {
        match call(VcConflictResultDiff { repo, path }).await {
            Ok(d) => {
                diff.try_set(Some(d));
            }
            Err(e) => {
                error.try_set(Some(e.message));
            }
        }
    });
    move || match error.get() {
        Some(e) => view! { <Callout kind="danger">{e}</Callout> }.into_any(),
        None => view! {
            <DiffView diff=diff loading=Signal::derive(move || diff.with(Option::is_none)) />
        }
        .into_any(),
    }
}
