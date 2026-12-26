//! F-33: vista «Revisión» de una PR o una rama.
//!
//! Reutiliza la comparación de F-30 (`vc.compareFileDiff`) y el parser de diff. El estado
//! «Revisado» y los borradores viven en el backend (`review-state.json`); nada sale hacia GitHub
//! sin el wizard de publicación.

use arka_contract::{
    DeleteReviewDraft, FixStatusDto, MarkReviewFile, PublishReview, ReviewCommentDto, ReviewDto,
    ReviewFileDto, ReviewFileStateDto, ReviewOpen, ReviewPrComments, ReviewSeverityDto,
    ReviewSideDto, ReviewSuggestionDto, ReviewTargetDto, ReviewWithAi, SaveReviewDraft, VcBranches,
    VcCompareFileDiff,
};
use leptos::prelude::*;

use super::commit_picker::{Choice, CommitPicker, record};
use crate::compare::ref_suggestions;
use crate::components::improvements_panel::ImprovementsDialog;
use crate::components::model_switcher::ModelSwitcher;
use crate::components::syntax_code::tokens_view;
use crate::components::syntax_theme::SyntaxThemeSelect;
use crate::components::ui::{Callout, CommandPreview, ConfirmDanger, Empty, ViewHeader, Wizard};
use crate::diff::{DiffKind, parse_unified_diff};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::review::{
    AiReviewNote, ReviewFilter, ai_review_notes, apply_mark, branch_target, comments_at,
    filter_files, fix_class, line_anchor, progress_percent, suggestion_body, target_label,
};
use crate::store::Store;
use crate::syntax::{
    Language, MAX_HIGHLIGHT_LINES, Token, detect_language, highlight_allowed, highlight_diff,
};
use crate::util::{relative_time, spawn, use_async, use_async_keyed};

/// Comentario que se está escribiendo o editando en una línea del diff.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Composer {
    id: Option<String>,
    path: String,
    side: ReviewSideDto,
    line: u32,
    body: String,
}

fn side_label(side: ReviewSideDto) -> String {
    match side {
        ReviewSideDto::Left => t("review.side_left"),
        ReviewSideDto::Right => t("review.side_right"),
    }
}

fn fix_badge(status: FixStatusDto) -> Option<impl IntoView> {
    let class = fix_class(status)?;
    let label = match status {
        FixStatusDto::PossiblyFixed => t("review.fix_fixed"),
        _ => t("review.fix_pending"),
    };
    let hint = match status {
        FixStatusDto::PossiblyFixed => t("review.fix_fixed_hint"),
        _ => t("review.fix_pending_hint"),
    };
    Some(view! { <span class=format!("badge review-fix {class}") title=hint>{label}</span> })
}

fn severity_label(s: ReviewSeverityDto) -> (&'static str, String) {
    match s {
        ReviewSeverityDto::Error => ("sev-error", t("review.severity_error")),
        ReviewSeverityDto::Warning => ("sev-warning", t("review.severity_warning")),
        ReviewSeverityDto::Info => ("sev-info", t("review.severity_info")),
    }
}

fn file_state_class(f: &ReviewFileDto) -> &'static str {
    match f.state {
        ReviewFileStateDto::Reviewed => "reviewed",
        ReviewFileStateDto::Changed => "changed",
        ReviewFileStateDto::Pending => "pending",
    }
}

/// Tarjeta de un comentario (borrador o publicado).
fn comment_card(
    c: ReviewCommentDto,
    on_edit: Option<Callback<ReviewCommentDto>>,
    on_delete: Option<Callback<String>>,
    on_open: Option<Callback<ReviewCommentDto>>,
) -> impl IntoView {
    let who = if c.draft {
        t("review.draft_badge")
    } else {
        c.author.clone().unwrap_or_default()
    };
    let location = format!("{}:{}", c.path, c.line);
    let side = (c.side == ReviewSideDto::Left).then(|| side_label(c.side));
    let edit_c = c.clone();
    let open_c = c.clone();
    let delete_id = c.id.clone();
    let url = c.url.clone();
    view! {
        <article class=if c.draft { "review-comment draft" } else { "review-comment published" }>
            <header class="review-comment-head">
                <span class=if c.draft { "badge review-who draft" } else { "badge review-who" }>{who}</span>
                {match on_open {
                    Some(open) => view! {
                        <button class="link mono review-comment-loc" type="button" on:click=move |_| open.run(open_c.clone())>
                            {location.clone()}
                        </button>
                    }
                        .into_any(),
                    None => view! { <span class="mono muted review-comment-loc">{location.clone()}</span> }.into_any(),
                }}
                {side.map(|s| view! { <span class="muted">{s}</span> })}
                {fix_badge(c.fix_status)}
                <span class="grow"></span>
                {(!c.created_at.is_empty()).then(|| view! { <span class="muted review-comment-date">{relative_time(&c.created_at)}</span> })}
            </header>
            <p class="review-comment-body">{c.body.clone()}</p>
            <div class="review-comment-actions">
                {on_edit.map(|edit| view! {
                    <button class="btn ghost sm review-edit" type="button" on:click=move |_| edit.run(edit_c.clone())>
                        <Icon name="pencil" />
                        {move || format!(" {}", t("common.edit"))}
                    </button>
                })}
                {on_delete.map(|delete| view! {
                    <button class="btn ghost sm review-delete" type="button" on:click=move |_| delete.run(delete_id.clone())>
                        <Icon name="trash" />
                        {move || format!(" {}", t("review.delete_draft"))}
                    </button>
                })}
                {url.map(|u| view! {
                    <a class="btn ghost sm" href=u target="_blank" rel="noreferrer">
                        <Icon name="external" />
                        {move || format!(" {}", t("review.open_on_github"))}
                    </a>
                })}
            </div>
        </article>
    }
}

/// Editor de un borrador anclado a una línea del diff.
#[component]
fn DraftEditor(
    initial: Composer,
    #[prop(into)] on_save: Callback<Composer>,
    #[prop(into)] on_cancel: Callback<()>,
) -> impl IntoView {
    let body = RwSignal::new(initial.body.clone());
    let base = StoredValue::new(initial);
    let label = base.with_value(|c| tf("review.comment_on", &[("line", c.line.to_string())]));
    let editing = base.with_value(|c| c.id.is_some());
    view! {
        <form
            class="review-editor"
            on:submit=move |e| {
                e.prevent_default();
                let text = body.get_untracked();
                if text.trim().is_empty() {
                    return;
                }
                let mut c = base.get_value();
                c.body = text;
                on_save.run(c);
            }
        >
            <label class="review-editor-label">
                <span class="muted">{label.clone()}</span>
                <textarea
                    class="input review-editor-text"
                    rows="3"
                    aria-label=label
                    placeholder=move || t("review.comment_placeholder")
                    prop:value=move || body.get()
                    on:input=move |e| body.set(event_target_value(&e))
                ></textarea>
            </label>
            <div class="review-editor-actions">
                <button class="btn ghost sm" type="button" on:click=move |_| on_cancel.run(())>
                    {move || t("common.cancel")}
                </button>
                <button class="btn primary sm review-save" type="submit" disabled=move || body.with(|b| b.trim().is_empty())>
                    {move || if editing { t("review.save_draft") } else { t("review.add_draft") }}
                </button>
            </div>
        </form>
    }
}

/// F-33.4: wizard «Publicar revisión»: resumen y confirmación (acción hacia fuera).
#[component]
fn PublishReviewWizard(
    repo: String,
    target: ReviewTargetDto,
    drafts: Vec<ReviewCommentDto>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let body = RwSignal::new(String::new());
    let number = target.pr.unwrap_or_default();
    let count = drafts.len();
    let repo = StoredValue::new(repo);
    let target = StoredValue::new(target);
    let next = Callback::new(move |()| {
        if step.get_untracked() == 0 {
            step.set(1);
            return;
        }
        busy.set(true);
        error.set(None);
        spawn(async move {
            let r = call(PublishReview {
                repo: repo.get_value(),
                target: target.get_value(),
                body: body.get_untracked(),
            })
            .await;
            busy.try_set(false);
            match r {
                Ok(()) => {
                    store.success(
                        tf(
                            "review.published",
                            &[("n", count.to_string()), ("number", number.to_string())],
                        ),
                        None,
                    );
                    on_done.try_run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
        });
    });
    let summary = drafts
        .into_iter()
        .map(|d| {
            view! {
                <li class="review-publish-item">
                    <span class="mono">{format!("{}:{}", d.path, d.line)}</span>
                    <span class="ellipsis">{d.body.clone()}</span>
                </li>
            }
        })
        .collect_view();
    view! {
        <Wizard
            title=Signal::derive(move || tf("review.publish_title", &[("number", number.to_string())]))
            steps=vec![ts("wizard.step_summary"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_next=next
            on_back=Callback::new(move |()| step.set(0))
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("common.next") } else { t("review.publish_confirm") })
            })
            busy=busy
        >
            <div class="review-publish">
                <Show
                    when=move || step.get() == 0
                    fallback=move || {
                        view! {
                            <Callout kind="warn">
                                {tf("review.publish_warning", &[("n", count.to_string()), ("number", number.to_string())])}
                            </Callout>
                            <CommandPreview>
                                {format!("gh api -X POST repos/{{owner}}/{{repo}}/pulls/{number}/reviews --input -")}
                            </CommandPreview>
                        }
                    }
                >
                    <p>{tf("review.publish_summary", &[("n", count.to_string()), ("number", number.to_string())])}</p>
                    <label class="review-publish-body">
                        <span>{move || t("review.publish_body")}</span>
                        <textarea
                            class="input"
                            rows="3"
                            aria-label=move || t("review.publish_body")
                            prop:value=move || body.get()
                            on:input=move |e| body.set(event_target_value(&e))
                        ></textarea>
                    </label>
                </Show>
                <ul class="review-publish-list">{summary}</ul>
                {move || error.get().map(|m| view! { <Callout kind="danger">{m}</Callout> })}
            </div>
        </Wizard>
    }
}

#[component]
pub fn ReviewView(
    repo: String,
    /// Pestaña del repositorio (donde llegan las peticiones de revisión).
    request_repo: String,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let tab = StoredValue::new(request_repo);
    let target = RwSignal::new(None::<ReviewTargetDto>);
    let commit = RwSignal::new(None::<Choice>);
    let marking = RwSignal::new(0u32);
    let review = RwSignal::new(None::<ReviewDto>);
    let error = RwSignal::new(None::<String>);
    let loading = RwSignal::new(false);
    let published = RwSignal::new(Vec::<ReviewCommentDto>::new());
    // La respuesta de la IA solo vale para la revisión que la pidió: aceptar una sugerencia guarda
    // el borrador en la que está abierta.
    let ai_run = StoredValue::new(0u64);
    let published_error = RwSignal::new(None::<String>);
    let suggestions = RwSignal::new(Vec::<ReviewSuggestionDto>::new());
    let ai_busy = RwSignal::new(false);
    let ai_notes = RwSignal::new(Vec::<AiReviewNote>::new());
    let filter = RwSignal::new(ReviewFilter::All);
    let selected = RwSignal::new(None::<String>);
    let composer = RwSignal::new(None::<Composer>);
    let publishing = RwSignal::new(false);
    // F-41: análisis de mejoras con IA de la PR o rama abierta.
    let improving = RwSignal::new(false);
    let base_input = RwSignal::new(String::new());
    let head_input = RwSignal::new(String::new());
    let seq = StoredValue::new(0u64);

    let load = Callback::new(move |()| {
        let Some(tgt) = target.get_untracked() else {
            return;
        };
        let id = seq.with_value(|n| n + 1);
        seq.set_value(id);
        loading.set(true);
        error.set(None);
        let repo = path.get_value();
        spawn(async move {
            let r = call(ReviewOpen {
                repo: repo.clone(),
                target: tgt.clone(),
            })
            .await;
            if seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            loading.try_set(false);
            match r {
                Ok(dto) => {
                    let keep = selected
                        .try_get_untracked()
                        .flatten()
                        .filter(|p| dto.files.iter().any(|f| &f.path == p));
                    selected.try_set(keep.or_else(|| dto.files.first().map(|f| f.path.clone())));
                    if let Some(c) = commit.try_get_untracked().flatten() {
                        record(&repo, &c, dto.total > 0 && dto.total == dto.reviewed);
                    }
                    review.try_set(Some(dto));
                }
                Err(e) => {
                    review.try_set(None);
                    error.try_set(Some(e.message));
                    return;
                }
            }
            if tgt.pr.is_none() {
                published.try_set(Vec::new());
                published_error.try_set(None);
                return;
            }
            let comments = call(ReviewPrComments { repo, target: tgt }).await;
            if seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            match comments {
                Ok(list) => {
                    published.try_set(list);
                    published_error.try_set(None);
                }
                Err(e) => {
                    published.try_set(Vec::new());
                    published_error.try_set(Some(e.message));
                }
            }
        });
    });

    let open_target = Callback::new(move |tgt: ReviewTargetDto| {
        review.set(None);
        published.set(Vec::new());
        published_error.set(None);
        filter.set(ReviewFilter::All);
        ai_run.update_value(|n| *n += 1);
        ai_busy.set(false);
        base_input.set(tgt.base.clone());
        head_input.set(tgt.head.clone());
        suggestions.set(Vec::new());
        ai_notes.set(Vec::new());
        composer.set(None);
        selected.set(None);
        target.set(Some(tgt));
        load.run(());
    });

    // Mantener las entradas explícitas desde GitHub y la barra lateral.
    let branches = use_async(move || {
        call(VcBranches {
            repo: path.get_value(),
        })
    });
    // Ramas locales, remotas y tags como sugerencias; el campo sigue aceptando cualquier ref.
    let ref_options = Memo::new(move |_| branches.data.with(|b| ref_suggestions(b.as_ref(), &[])));
    let request = store.review_request(&tab.get_value());
    Effect::new(move |_| {
        if let Some(pending) = request.get() {
            request.set(None);
            commit.set(None);
            open_target.run(pending);
        }
    });
    let choose = Callback::new(move |c: Choice| {
        let Some(parent) = &c.parent else {
            return;
        };
        let tgt = branch_target(parent, &c.hash);
        commit.set(Some(c));
        open_target.run(tgt);
    });
    let back = move |_: web_sys::MouseEvent| {
        seq.update_value(|n| *n += 1);
        target.set(None);
        review.set(None);
        error.set(None);
        selected.set(None);
        loading.set(false);
        commit.set(None);
        composer.set(None);
    };

    let hashes = Memo::new(move |_| {
        review.with(|r| {
            r.as_ref()
                .map(|d| (d.base_hash.clone(), d.head_hash.clone()))
        })
    });
    // Un comentario se ancla al archivo elegido: nunca sobre el diff del anterior.
    let diff = use_async_keyed(
        move || (selected.get(), hashes.get()),
        move |(file, current)| async move {
            match (file, current) {
                (Some(file), Some((base, head))) => call(VcCompareFileDiff {
                    repo: path.get_value(),
                    base,
                    compared: head,
                    path: file,
                })
                .await
                .map(Some),
                _ => Ok(None),
            }
        },
    );

    let drafts = Memo::new(move |_| {
        review.with(|r| r.as_ref().map(|r| r.drafts.clone()).unwrap_or_default())
    });
    let all_comments = Memo::new(move |_| {
        let mut list = drafts.get();
        list.extend(published.get());
        list
    });
    let is_pr = Memo::new(move |_| target.with(|t| t.as_ref().is_some_and(|t| t.pr.is_some())));

    let mark = move |file: String, blob: String, reviewed: bool| {
        let Some(tgt) = target.get_untracked() else {
            return;
        };
        review.update(|r| {
            if let Some(r) = r {
                r.reviewed = apply_mark(&mut r.files, &file, reviewed);
            }
        });
        marking.update(|n| *n += 1);
        let id = seq.get_value();
        spawn(async move {
            let r = call(MarkReviewFile {
                repo: path.get_value(),
                target: tgt,
                path: file,
                blob,
                reviewed,
            })
            .await;
            marking.try_update(|n| *n -= 1);
            if seq.try_get_value() != Some(id) {
                return;
            }
            if let Err(e) = r {
                store.report(&e, &t("review.mark_failed"));
                load.try_run(());
            } else if marking.try_get_untracked() == Some(0)
                && let Some(c) = commit.try_get_untracked().flatten()
                && let Some(repo) = path.try_get_value()
                && let Some(done) = review.try_with_untracked(|r| {
                    r.as_ref()
                        .is_some_and(|d| d.total > 0 && d.total == d.reviewed)
                })
            {
                record(&repo, &c, done);
            }
        });
    };

    let save_draft = Callback::new(move |c: Composer| {
        let Some(tgt) = target.get_untracked() else {
            return;
        };
        let Some(head) = review.with_untracked(|r| r.as_ref().map(|r| r.head_hash.clone())) else {
            return;
        };
        spawn(async move {
            let r = call(SaveReviewDraft {
                repo: path.get_value(),
                target: tgt,
                id: c.id,
                path: c.path,
                line: c.line,
                side: c.side,
                body: c.body,
                commit: head,
            })
            .await;
            match r {
                Ok(_) => {
                    composer.try_set(None);
                    load.try_run(());
                }
                Err(e) => store.report(&e, &t("review.draft_failed")),
            }
        });
    });
    // Regla 6 (#412): borrar un borrador se confirma antes.
    let pending_draft_delete = RwSignal::new(None::<String>);
    let request_delete_draft = Callback::new(move |id: String| {
        pending_draft_delete.set(Some(id));
    });
    let delete_draft = Callback::new(move |id: String| {
        pending_draft_delete.set(None);
        let Some(tgt) = target.get_untracked() else {
            return;
        };
        spawn(async move {
            let r = call(DeleteReviewDraft {
                repo: path.get_value(),
                target: tgt,
                id,
            })
            .await;
            match r {
                Ok(()) => {
                    load.try_run(());
                }
                Err(e) => store.report(&e, &t("review.draft_failed")),
            }
        });
    });
    let edit_comment = Callback::new(move |c: ReviewCommentDto| {
        selected.set(Some(c.path.clone()));
        composer.set(Some(Composer {
            id: Some(c.id),
            path: c.path,
            side: c.side,
            line: c.line,
            body: c.body,
        }));
    });
    let open_comment = Callback::new(move |c: ReviewCommentDto| {
        selected.set(Some(c.path));
    });

    let run_ai = Callback::new(move |file: Option<String>| {
        let Some(tgt) = target.get_untracked() else {
            return;
        };
        let Some(run) = ai_run.try_update_value(|n| {
            *n += 1;
            *n
        }) else {
            return;
        };
        ai_busy.set(true);
        ai_notes.set(Vec::new());
        spawn(async move {
            let r = call(ReviewWithAi {
                repo: path.get_value(),
                target: tgt,
                path: file,
            })
            .await;
            if ai_run.try_get_value() != Some(run) {
                return;
            }
            ai_busy.try_set(false);
            match r {
                Ok(report) => {
                    ai_notes.try_set(ai_review_notes(&report));
                    suggestions.try_set(report.suggestions);
                }
                Err(e) => store.report(&e, &t("review.ai_failed")),
            }
        });
    });
    let take_suggestion = move |s: &ReviewSuggestionDto| {
        suggestions.update(|list| list.retain(|x| x != s));
    };

    let submit_branch = move |e: leptos::ev::SubmitEvent| {
        e.prevent_default();
        let (b, h) = (base_input.get_untracked(), head_input.get_untracked());
        if b.trim().is_empty() || h.trim().is_empty() {
            error.set(Some(t("review.refs_required")));
            return;
        }
        open_target.run(branch_target(b.trim(), h.trim()));
    };

    let header = move || {
        let tgt = target.get()?;
        if let Some(c) = commit.get() {
            return Some(
                view! {<div class="review-target">
                    <Icon name="commit" /><code>{c.hash.chars().take(7).collect::<String>()}</code>
                    <span class="ellipsis" title=c.summary.clone()>{c.summary.clone()}</span>
                    {c.pr.map(|n|view!{<span class="badge">{format!("PR #{n}")}</span>})}
                </div>}
                .into_any(),
            );
        }
        Some(match tgt.pr {
            Some(n) => view! {
                <div class="review-target">
                    <span class="badge review-pr"><Icon name="pull-request" />{format!(" #{n}")}</span>
                    <span class="mono">{target_label(&tgt)}</span>
                </div>
            }
                .into_any(),
            None => view! {
                <form class="review-target review-branch-form" on:submit=submit_branch>
                    <label class="review-picker">
                        <span class="muted">{move || t("review.base")}</span>
                        <input
                            class="input mono"
                            type="text"
                            list="review-refs"
                            autocomplete="off"
                            spellcheck="false"
                            aria-label=move || t("review.base")
                            prop:value=move || base_input.get()
                            on:input=move |e| base_input.set(event_target_value(&e))
                        />
                    </label>
                    <button
                        class="btn ghost review-swap"
                        type="button"
                        title=move || t("review.swap")
                        aria-label=move || t("review.swap")
                        on:click=move |_| {
                            let b = base_input.get_untracked();
                            base_input.set(head_input.get_untracked());
                            head_input.set(b);
                        }
                    >
                        <Icon name="swap" />
                    </button>
                    <label class="review-picker">
                        <span class="muted">{move || t("review.head")}</span>
                        <input
                            class="input mono"
                            type="text"
                            list="review-refs"
                            autocomplete="off"
                            spellcheck="false"
                            aria-label=move || t("review.head")
                            prop:value=move || head_input.get()
                            on:input=move |e| head_input.set(event_target_value(&e))
                        />
                    </label>
                    <datalist id="review-refs">
                        {move || {
                            ref_options
                                .get()
                                .into_iter()
                                .map(|name| view! { <option value=name></option> })
                                .collect_view()
                        }}
                    </datalist>
                    <button class="btn primary review-run" type="submit">
                        <Icon name="search" />
                        {move || format!(" {}", t("review.open"))}
                    </button>
                </form>
            }
                .into_any(),
        })
    };

    let file_list = move || {
        let Some(dto) = review.get() else {
            return ().into_any();
        };
        let files = filter_files(&dto.files, filter.get());
        if files.is_empty() {
            let label = if dto.files.is_empty() {
                t("review.no_files")
            } else {
                t("review.no_files_filter")
            };
            return view! { <p class="muted review-files-empty">{label}</p> }.into_any();
        }
        view! {
            <ul class="review-files">
                {files
                    .into_iter()
                    .map(|f| {
                        let reviewed = f.state == ReviewFileStateDto::Reviewed;
                        let changed = f.state == ReviewFileStateDto::Changed;
                        let check_path = f.path.clone();
                        let blob = f.blob.clone();
                        let open_path = f.path.clone();
                        let current = f.path.clone();
                        let state = file_state_class(&f);
                        let aria = tf("review.reviewed_aria", &[("path", f.path.clone())]);
                        view! {
                            <li class=move || {
                                let active = selected.with(|s| s.as_deref() == Some(current.as_str()));
                                format!("review-file-row {state}{}", if active { " active" } else { "" })
                            }>
                                <label class="review-check" title=move || t("review.reviewed")>
                                    <input
                                        type="checkbox"
                                        prop:checked=reviewed
                                        aria-label=aria
                                        on:change=move |e| mark(check_path.clone(), blob.clone(), event_target_checked(&e))
                                    />
                                </label>
                                <button
                                    class="review-file"
                                    type="button"
                                    title=f.path.clone()
                                    on:click=move |_| {
                                        composer.set(None);
                                        selected.set(Some(open_path.clone()));
                                    }
                                >
                                    <span class=format!("review-status st-{}", f.status.to_lowercase())>{f.status.clone()}</span>
                                    <span class="grow ellipsis review-file-path">{f.path.clone()}</span>
                                    <span class="review-stat add">{format!("+{}", f.additions)}</span>
                                    <span class="review-stat del">{format!("−{}", f.deletions)}</span>
                                </button>
                                {changed.then(|| view! {
                                    <span class="badge review-changed" title=move || t("review.changed_hint")>
                                        {move || t("review.changed_since")}
                                    </span>
                                })}
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        }
            .into_any()
    };

    let diff_body = move || {
        let Some(file) = selected.get() else {
            return view! { <Empty title=move || t("review.select_file") /> }.into_any();
        };
        if diff.loading.get() && diff.data.with(Option::is_none) {
            return view! { <Empty title=move || t("diff_view.loading") /> }.into_any();
        }
        let text = diff.data.get().flatten().unwrap_or_default();
        let lines = parse_unified_diff(&text);
        if !lines.iter().any(|l| l.kind != DiffKind::Meta) {
            return view! { <Empty title=move || t("diff_view.no_text") /> }.into_any();
        }
        let lang = detect_language(&file);
        let highlight = lang != Language::PlainText && highlight_allowed(lines.len());
        let all_tokens = highlight.then(|| highlight_diff(lang, &lines));
        let limit_note =
            (lang != Language::PlainText && lines.len() > MAX_HIGHLIGHT_LINES).then(|| {
                view! {
                    <span class="syntax-limit-note" role="status">
                        {tf(
                            "syntax.limit_notice",
                            &[
                                ("n", lines.len().to_string()),
                                ("max", MAX_HIGHLIGHT_LINES.to_string()),
                            ],
                        )}
                    </span>
                }
            });
        let comments = all_comments.get();
        let editing = composer.get();
        let rows = lines
            .into_iter()
            .enumerate()
            .filter(|(_, l)| l.kind != DiffKind::Meta)
            .map(|(idx, l)| {
                let tokens: Option<&[Token]> = all_tokens
                    .as_ref()
                    .and_then(|all| all.get(idx))
                    .map(Vec::as_slice);
                let content = match tokens {
                    Some(tokens) if l.kind != DiffKind::Hunk => view! {
                        <span>
                            <span class="diff-prefix">{l.kind.prefix()}</span>
                            {tokens_view(tokens)}
                        </span>
                    }
                    .into_any(),
                    _ => format!("{}{}", l.kind.prefix(), l.text).into_any(),
                };
                let anchor = line_anchor(&l);
                let thread: Vec<ReviewCommentDto> = anchor
                    .map(|a| comments_at(&comments, &file, a).into_iter().cloned().collect())
                    .unwrap_or_default();
                let editor = anchor.and_then(|(side, line)| {
                    editing
                        .clone()
                        .filter(|c| c.path == file && c.side == side && c.line == line)
                });
                let button = anchor.map(|(side, line)| {
                    let path = file.clone();
                    let label = tf("review.comment_line", &[("line", line.to_string())]);
                    view! {
                        <button
                            class="review-line-btn"
                            type="button"
                            title=label.clone()
                            aria-label=label
                            on:click=move |_| composer.set(Some(Composer {
                                id: None,
                                path: path.clone(),
                                side,
                                line,
                                body: String::new(),
                            }))
                        >
                            "+"
                        </button>
                    }
                });
                let has_thread = !thread.is_empty() || editor.is_some();
                view! {
                    <div class=format!("ln {} review-ln", l.kind.class())>
                        <span class="review-gutter">{button}</span>
                        <span class="no">{l.old_no.map(|n| n.to_string()).unwrap_or_default()}</span>
                        <span class="no">{l.new_no.map(|n| n.to_string()).unwrap_or_default()}</span>
                        <span>{content}</span>
                    </div>
                    {has_thread.then(|| view! {
                        <div class="review-thread">
                            {thread
                                .into_iter()
                                .map(|c| {
                                    let draft = c.draft;
                                    comment_card(
                                        c,
                                        draft.then_some(edit_comment),
                                        draft.then_some(request_delete_draft),
                                        None,
                                    )
                                })
                                .collect_view()}
                            {editor.map(|c| view! {
                                <DraftEditor
                                    initial=c
                                    on_save=save_draft
                                    on_cancel=Callback::new(move |()| composer.set(None))
                                />
                            })}
                        </div>
                    })}
                }
            })
            .collect_view();
        view! {
            <div class="diff review-diff-lines" role="group" aria-label=move || t("diff_view.differences")>
                {rows}
            </div>
            {limit_note}
        }
            .into_any()
    };

    let suggestion_list = move || {
        let list = suggestions.get();
        if list.is_empty() {
            return ().into_any();
        }
        view! {
            <ul class="review-suggestions">
                {list
                    .into_iter()
                    .map(|s| {
                        let (class, sev) = severity_label(s.severity);
                        let location = format!("{}:{}", s.path, s.line);
                        let accept = s.clone();
                        let edit = s.clone();
                        let discard = s.clone();
                        let open_path = s.path.clone();
                        view! {
                            <li class="review-suggestion">
                                <header class="review-comment-head">
                                    <span class=format!("badge review-sev {class}")>{sev}</span>
                                    <button
                                        class="link mono review-comment-loc"
                                        type="button"
                                        on:click=move |_| selected.set(Some(open_path.clone()))
                                    >
                                        {location}
                                    </button>
                                </header>
                                <p class="review-comment-body">{s.message.clone()}</p>
                                {s.suggestion.clone().map(|fix| view! {
                                    <p class="review-suggestion-fix">
                                        <strong>{move || t("review.suggestion_label")}</strong>
                                        " "
                                        {fix}
                                    </p>
                                })}
                                <div class="review-comment-actions">
                                    <button
                                        class="btn sm primary review-accept"
                                        type="button"
                                        on:click=move |_| {
                                            take_suggestion(&accept);
                                            save_draft.run(Composer {
                                                id: None,
                                                path: accept.path.clone(),
                                                side: accept.side,
                                                line: accept.line,
                                                body: suggestion_body(&accept, &t("review.suggestion_label")),
                                            });
                                        }
                                    >
                                        <Icon name="check" />
                                        {move || format!(" {}", t("review.accept"))}
                                    </button>
                                    <button
                                        class="btn sm ghost review-edit-suggestion"
                                        type="button"
                                        on:click=move |_| {
                                            take_suggestion(&edit);
                                            selected.set(Some(edit.path.clone()));
                                            composer.set(Some(Composer {
                                                id: None,
                                                path: edit.path.clone(),
                                                side: edit.side,
                                                line: edit.line,
                                                body: suggestion_body(&edit, &t("review.suggestion_label")),
                                            }));
                                        }
                                    >
                                        <Icon name="pencil" />
                                        {move || format!(" {}", t("common.edit"))}
                                    </button>
                                    <button
                                        class="btn sm ghost review-discard"
                                        type="button"
                                        on:click=move |_| take_suggestion(&discard)
                                    >
                                        <Icon name="close" />
                                        {move || format!(" {}", t("review.discard"))}
                                    </button>
                                </div>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        }
            .into_any()
    };

    let filter_button = move |value: ReviewFilter, label: fn() -> String, class: &'static str| {
        view! {
            <button
                class=move || format!("btn sm review-filter {class}{}", if filter.get() == value { " active" } else { "" })
                type="button"
                aria-pressed=move || (filter.get() == value).to_string()
                on:click=move |_| filter.set(value)
            >
                {move || label()}
            </button>
        }
    };

    view! {
        <div class="review-view">
            <ViewHeader
                title=move || t("review.title")
                description=Signal::derive(move || Some(t("review.subtitle")))
                icon="eye"
                class="review-head"
            >
                {header}
                <Show when=move ||target.with(Option::is_some)>
                    <button class="btn review-back" disabled=move || { marking.get() > 0 || ai_busy.get() } on:click=back>
                        <Icon name="commit" />{move ||t("visual.choose")}
                    </button>
                </Show>
            </ViewHeader>

            {move || error.get().map(|message| view! { <Callout kind="danger">{message}</Callout> })}

            {move || {
                (loading.get() && review.with(Option::is_none))
                    .then(|| view! { <Empty title=move || t("review.loading") /> })
            }}
            {move || {
                (!loading.get() && review.with(Option::is_none) && error.with(Option::is_none) && target.with(Option::is_none))
                    .then(|| view! { <CommitPicker repo=path.get_value() reviewing=true choose=choose /> })
            }}

            <Show when=move || review.with(Option::is_some)>
                <div class="review-toolbar">
                    {move || {
                        review
                            .with(|r| r.as_ref().map(|r| (r.reviewed, r.total)))
                            .map(|(done, total)| {
                                let pct = progress_percent(done, total);
                                let text = tf("review.progress", &[("n", done.to_string()), ("total", total.to_string())]);
                                view! {
                                    <div class="review-progress-wrap">
                                        <div
                                            class="review-progress"
                                            role="progressbar"
                                            aria-valuemin="0"
                                            aria-valuemax=total.to_string()
                                            aria-valuenow=done.to_string()
                                            aria-valuetext=text.clone()
                                            aria-label=move || t("review.progress_label")
                                        >
                                            <div class="review-progress-bar" style=format!("width: {pct}%")></div>
                                        </div>
                                        <span class="review-progress-text">{text}</span>
                                    </div>
                                }
                            })
                    }}
                    <div class="review-filters" role="group" aria-label=move || t("review.filter")>
                        {filter_button(ReviewFilter::All, || t("review.filter_all"), "all")}
                        {filter_button(ReviewFilter::Pending, || t("review.filter_pending"), "pending")}
                        {filter_button(ReviewFilter::Reviewed, || t("review.filter_reviewed"), "reviewed")}
                    </div>
                    <span class="grow"></span>
                    <ModelSwitcher compact=true disabled=Signal::derive(move || ai_busy.get()) />
                    <button
                        class="btn ai sm review-ai"
                        type="button"
                        disabled=move || ai_busy.get()
                        on:click=move |_| run_ai.run(None)
                    >
                        <Show when=move || ai_busy.get() fallback=|| view! { <Icon name="sparkle" /> }>
                            <span class="spinner"></span>
                        </Show>
                        {move || format!(" {}", t("review.ai_all"))}
                    </button>
                    <button
                        class="btn sm review-improve"
                        type="button"
                        on:click=move |_| improving.set(true)
                    >
                        <Icon name="lightbulb" />
                        {move || format!(" {}", t("improve.open"))}
                    </button>
                    <Show when=move || is_pr.get()>
                        <button
                            class="btn sm primary review-publish"
                            type="button"
                            disabled=move || drafts.with(Vec::is_empty)
                            on:click=move |_| publishing.set(true)
                        >
                            <Icon name="pull-request" />
                            {move || format!(" {}", tf("review.publish", &[("n", drafts.with(Vec::len).to_string())]))}
                        </button>
                    </Show>
                </div>

                <div class="review-body">
                    <section class="review-files-pane" aria-label=move || t("review.files")>
                        <h3 class="review-pane-title">
                            <span class="grow">{move || t("review.files")}</span>
                            <span class="sec-count">{move || review.with(|r| r.as_ref().map_or(0, |r| r.total))}</span>
                        </h3>
                        {file_list}
                    </section>
                    <section class="review-diff" aria-label=move || t("review.diff")>
                        <div class="review-diff-head">
                            <span class="mono grow ellipsis">{move || selected.get().unwrap_or_default()}</span>
                            <span class="muted">{move || t("syntax.theme_quick")}</span>
                            <SyntaxThemeSelect compact=true />
                            <Show when=move || selected.with(Option::is_some)>
                                <button
                                    class="btn ai sm review-ai-file"
                                    type="button"
                                    disabled=move || ai_busy.get()
                                    on:click=move |_| run_ai.run(selected.get_untracked())
                                >
                                    <Icon name="sparkle" />
                                    {move || format!(" {}", t("review.ai_file"))}
                                </button>
                            </Show>
                        </div>
                        {diff_body}
                    </section>
                    <aside class="review-side" aria-label=move || t("review.comments")>
                        <section class="review-side-section review-drafts">
                            <h3 class="review-pane-title">
                                <span class="grow">{move || t("review.drafts")}</span>
                                <span class="sec-count">{move || drafts.with(Vec::len)}</span>
                            </h3>
                            {move || {
                                let list = drafts.get();
                                if list.is_empty() {
                                    return view! { <p class="muted">{move || t("review.no_drafts")}</p> }.into_any();
                                }
                                list.into_iter()
                                    .map(|c| comment_card(c, Some(edit_comment), Some(request_delete_draft), Some(open_comment)))
                                    .collect_view()
                                    .into_any()
                            }}
                        </section>
                        <section class="review-side-section review-ai-section">
                            <h3 class="review-pane-title">
                                <span class="grow">{move || t("review.ai_suggestions")}</span>
                                <span class="sec-count">{move || suggestions.with(Vec::len)}</span>
                            </h3>
                            <p class="muted review-ai-hint">{move || t("review.ai_hint")}</p>
                            {move || ai_notes
                                .get()
                                .into_iter()
                                .map(|note| {
                                    let text = match note {
                                        AiReviewNote::Omitted(files) => tf("improve.omitted", &[("files", files)]),
                                        AiReviewNote::Truncated(files) => tf("improve.truncated", &[("files", files)]),
                                        AiReviewNote::Incomplete => t("review.ai_incomplete"),
                                        AiReviewNote::Nothing => t("review.ai_nothing"),
                                    };
                                    view! { <p class="muted review-ai-note">{text}</p> }
                                })
                                .collect_view()}
                            {suggestion_list}
                        </section>
                        <Show when=move || is_pr.get()>
                            <section class="review-side-section review-published">
                                <h3 class="review-pane-title">
                                    <span class="grow">{move || t("review.published_comments")}</span>
                                    <span class="sec-count">{move || published.with(Vec::len)}</span>
                                </h3>
                                {move || published_error.get().map(|m| view! { <Callout kind="warn">{m}</Callout> })}
                                {move || {
                                    let list = published.get();
                                    if list.is_empty() {
                                        return view! { <p class="muted">{move || t("review.no_published")}</p> }.into_any();
                                    }
                                    list.into_iter()
                                        .map(|c| comment_card(c, None, None, Some(open_comment)))
                                        .collect_view()
                                        .into_any()
                                }}
                            </section>
                        </Show>
                    </aside>
                </div>
            </Show>

            {move || {
                if !improving.get() {
                    return None;
                }
                let tgt = target.get_untracked()?;
                let label = match tgt.pr {
                    Some(n) => format!("PR #{n}"),
                    None => target_label(&tgt),
                };
                Some(view! {
                    <ImprovementsDialog
                        repo=path.get_value()
                        target=arka_contract::ImprovementTargetDto::Range(tgt)
                        label=label
                        on_close=move |()| improving.set(false)
                        on_drafted=move |()| load.run(())
                    />
                })
            }}
            {move || {
                if !publishing.get() {
                    return None;
                }
                let tgt = target.get_untracked()?;
                let list = drafts.get_untracked();
                Some(view! {
                    <PublishReviewWizard
                        repo=path.get_value()
                        target=tgt
                        drafts=list
                        on_close=Callback::new(move |()| publishing.set(false))
                        on_done=Callback::new(move |()| {
                            publishing.set(false);
                            load.run(());
                        })
                    />
                })
            }}
            {move || {
                pending_draft_delete
                    .get()
                    .map(|id| {
                        view! {
                            <ConfirmDanger
                                title=t("review.delete_draft_confirm_title")
                                warning=t("review.delete_draft_confirm_warning")
                                confirm_label=t("review.delete_draft")
                                on_cancel=move |()| pending_draft_delete.set(None)
                                on_confirm=move |()| delete_draft.run(id.clone())
                            />
                        }
                    })
            }}
        </div>
    }
}
