//! F-25.8 (#228): wizard «Recuperar estado».
//!
//! Tres pasos: qué cambiaría (archivos, commits que salen y vuelven, cambios sin commit), el tipo
//! de reset con la rama de seguridad (activada por defecto) y el resumen con los comandos.

use arka_contract::{
    RecoverCommitDto, RecoverPreviewDto, RecoverState, ReflogEntryDto, ResetKindDto,
    ValidateBranchName, VcRecoverPreview,
};
use leptos::prelude::*;

use super::reset::{ResetDiagram, kind_help, kind_label};
use crate::components::ui::{Callout, CommandPreview, Field, Toggle, Wizard};
use crate::i18n::{t, tf, tp, ts};
use crate::ipc::call;
use crate::reflog_view::recover_commands;
use crate::store::Store;
use crate::util::{relative_time, spawn, use_async};

pub(super) fn commit_list(
    commits: Vec<RecoverCommitDto>,
    more: bool,
    class: &'static str,
) -> impl IntoView {
    view! {
        <ul class=format!("recover-commits {class}")>
            {commits
                .into_iter()
                .map(|c| {
                    view! {
                        <li>
                            <span class="mono recover-hash" title=c.hash.clone()>{c.short_hash}</span>
                            <span class="grow ellipsis" title=c.summary.clone()>{c.summary.clone()}</span>
                            <span class="muted ellipsis">{c.author_name}</span>
                            <span class="muted">{relative_time(&c.date)}</span>
                        </li>
                    }
                })
                .collect_view()}
            {more.then(|| view! { <li class="muted">{move || t("recover.more")}</li> })}
        </ul>
    }
}

#[component]
pub fn RecoverStateWizard(
    repo: String,
    entry: ReflogEntryDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let entry = StoredValue::new(entry);
    let step = RwSignal::new(0usize);
    let kind = RwSignal::new(ResetKindDto::Mixed);
    let backup_on = RwSignal::new(true);
    let backup = RwSignal::new(String::new());
    let backup_error = RwSignal::new(None::<String>);
    let ack = RwSignal::new(false);
    let busy = RwSignal::new(false);

    let preview = use_async(move || {
        call(VcRecoverPreview {
            repo: path.get_value(),
            target: entry.with_value(|e| e.hash.clone()),
        })
    });
    // La rama de seguridad se propone libre desde el backend.
    Effect::new(move |_| {
        if let Some(p) = preview.data.get()
            && backup.get_untracked().is_empty()
        {
            backup.set(p.suggested_backup.clone());
        }
    });
    // Validación en vivo con la regla del dominio (query `vc.validateBranchName`).
    Effect::new(move |_| {
        let name = backup.get();
        if !backup_on.get() || name.trim().is_empty() {
            backup_error.set(None);
            return;
        }
        spawn(async move {
            if let Ok(v) = call(ValidateBranchName { name }).await {
                backup_error.try_set(if v.valid { None } else { v.error });
            }
        });
    });

    let data = move || preview.data.get();
    let dirty_count = move || data().map_or(0, |p| p.dirty.len());
    let blocked = move || data().is_none_or(|p| p.same_as_head || p.in_progress);
    let hard = move || kind.get() == ResetKindDto::Hard;
    let needs_ack = move || hard() && dirty_count() > 0;
    let backup_name = move || {
        let b = backup.get();
        (backup_on.get() && !b.trim().is_empty()).then(|| b.trim().to_string())
    };
    let commands = move || {
        let short = data().map(|p| p.short_target).unwrap_or_default();
        recover_commands(&short, kind.get(), backup_name().as_deref())
    };

    let execute = move || {
        busy.set(true);
        let msg = RecoverState {
            repo: path.get_value(),
            target: entry.with_value(|e| e.hash.clone()),
            kind: kind.get_untracked(),
            backup_branch: backup_name(),
        };
        let short = data().map(|p| p.short_target).unwrap_or_default();
        let was_hard = msg.kind == ResetKindDto::Hard;
        let backup = msg.backup_branch.clone();
        let repo = msg.repo.clone();
        spawn(async move {
            match call(msg).await {
                Ok(_) => {
                    let detail = backup.map(|b| tf("recover.done_backup", &[("branch", b)]));
                    store.success(tf("recover.done", &[("hash", short)]), detail);
                    if crate::format::offers_reflog_hint(crate::format::HistoryRewrite::Reset {
                        hard: was_hard,
                    }) {
                        store.undo_hint(&repo);
                    }
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("recover.failed")),
            }
            busy.try_set(false);
        });
    };

    let header = move || {
        entry.with_value(|e| {
            view! {
                <div class="recover-target">
                    <span class="badge mono">{e.selector.clone()}</span>
                    <strong class="mono">{e.short_hash.clone()}</strong>
                    <span class="grow ellipsis" title=e.message.clone()>{e.message.clone()}</span>
                </div>
            }
        })
    };

    // Paso 1: qué cambiaría.
    let changes = move || {
        let Some(p) = data() else {
            return match preview.error.get() {
                Some(e) => view! { <Callout kind="danger">{e.message}</Callout> }.into_any(),
                None => {
                    view! { <div class="muted">{move || t("recover.loading")}</div> }.into_any()
                }
            };
        };
        let RecoverPreviewDto {
            files,
            files_more,
            leaving,
            leaving_more,
            returning,
            returning_more,
            dirty,
            same_as_head,
            in_progress,
            ..
        } = p;
        let n_files = files.len();
        let n_leaving = leaving.len();
        let n_returning = returning.len();
        view! {
            {header}
            {same_as_head.then(|| view! { <Callout kind="info">{move || t("recover.same_as_head")}</Callout> })}
            {in_progress.then(|| view! { <Callout kind="danger">{move || t("recover.in_progress")}</Callout> })}
            {if dirty.is_empty() {
                view! { <Callout kind="info">{move || t("recover.clean")}</Callout> }.into_any()
            } else {
                let n = dirty.len();
                view! {
                    <Callout kind="warn">
                        <strong>{tp("recover.dirty_one", "recover.dirty_many", n)}</strong>
                        " "
                        {move || t("recover.dirty_hint")}
                        <ul class="recover-dirty mono">
                            {dirty.into_iter().take(20).map(|d| view! { <li>{d}</li> }).collect_view()}
                        </ul>
                    </Callout>
                }
                .into_any()
            }}
            <section class="recover-section" aria-labelledby="recover-leaving">
                <h3 id="recover-leaving">{tp("recover.leaving_one", "recover.leaving_many", n_leaving)}</h3>
                {if n_leaving == 0 {
                    view! { <p class="muted">{move || t("recover.leaving_none")}</p> }.into_any()
                } else {
                    view! {
                        <p class="muted">{move || t("recover.leaving_hint")}</p>
                        {commit_list(leaving, leaving_more, "leaving")}
                    }
                    .into_any()
                }}
            </section>
            {(n_returning > 0).then(|| view! {
                <section class="recover-section" aria-labelledby="recover-returning">
                    <h3 id="recover-returning">{tp("recover.returning_one", "recover.returning_many", n_returning)}</h3>
                    {commit_list(returning, returning_more, "returning")}
                </section>
            })}
            <section class="recover-section" aria-labelledby="recover-files">
                <h3 id="recover-files">{tp("recover.files_one", "recover.files_many", n_files)}</h3>
                <ul class="recover-files">
                    {files
                        .into_iter()
                        .map(|f| {
                            view! {
                                <li>
                                    <span class=format!("recover-status s-{}", f.status.to_lowercase())>{f.status.clone()}</span>
                                    <span class="mono grow ellipsis" title=f.path.clone()>{f.path.clone()}</span>
                                    <span class="recover-add mono">{format!("+{}", f.additions)}</span>
                                    <span class="recover-del mono">{format!("−{}", f.deletions)}</span>
                                </li>
                            }
                        })
                        .collect_view()}
                    {files_more.then(|| view! { <li class="muted">{move || t("recover.more")}</li> })}
                </ul>
            </section>
        }
        .into_any()
    };

    // Paso 2: tipo de reset y rama de seguridad.
    let options = move || {
        view! {
            {header}
            <div class="choice-list" role="radiogroup" aria-label=move || t("wizard.reset_kind")>
                {[ResetKindDto::Soft, ResetKindDto::Mixed, ResetKindDto::Hard]
                    .into_iter()
                    .map(|k| {
                        let checked = move || kind.get() == k;
                        view! {
                            <button
                                type="button"
                                class=move || {
                                    let mut c = String::from("choice reset-choice");
                                    if checked() {
                                        c.push_str(" selected");
                                    }
                                    if k == ResetKindDto::Hard {
                                        c.push_str(" danger");
                                    }
                                    c
                                }
                                role="radio"
                                aria-checked=move || checked().to_string()
                                on:click=move |_| kind.set(k)
                            >
                                <span class="choice-head">
                                    <span class="choice-dot" />
                                    {kind_label(k)}
                                    {(k == ResetKindDto::Mixed).then(|| view! { <span class="badge">{move || t("recover.recommended")}</span> })}
                                    {(k == ResetKindDto::Hard).then(|| view! { <span class="badge danger">{move || t("wizard.reset_destructive")}</span> })}
                                </span>
                                <span class="muted">{kind_help(k)}</span>
                                <ResetDiagram kind=k />
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <div class="recover-backup">
                <Toggle
                    checked=Signal::derive(move || backup_on.get())
                    on_change=Callback::new(move |v| backup_on.set(v))
                    label=Signal::derive(move || t("recover.backup"))
                />
                <p class="muted">{move || t("recover.backup_hint")}</p>
            </div>
            <Show when=move || backup_on.get()>
                <Field label=move || t("recover.backup_name") error=Signal::derive(move || backup_error.get())>
                    <input
                        class="input mono"
                        aria-label=move || t("recover.backup_name")
                        prop:value=move || backup.get()
                        on:input=move |e| backup.set(event_target_value(&e))
                    />
                </Field>
            </Show>
            <Show when=move || !backup_on.get() && data().is_some_and(|p| !p.leaving.is_empty())>
                <Callout kind="warn">{move || t("recover.no_backup_warning")}</Callout>
            </Show>
        }
        .into_any()
    };

    // Paso 3: resumen y confirmación.
    let summary = move || {
        let p = data().unwrap_or_default();
        view! {
            {header}
            <dl class="recover-summary">
                <dt>{move || t("recover.summary_kind")}</dt>
                <dd><strong>{move || kind_label(kind.get())}</strong></dd>
                <dt>{move || t("recover.summary_leaving")}</dt>
                <dd>{p.leaving.len()}</dd>
                <dt>{move || t("recover.summary_files")}</dt>
                <dd>{p.files.len()}</dd>
                <dt>{move || t("recover.summary_backup")}</dt>
                <dd class="mono">{move || backup_name().unwrap_or_else(|| t("recover.summary_no_backup"))}</dd>
            </dl>
            <ResetDiagram kind=kind.get() />
            {move || commands().into_iter().map(|c| view! { <CommandPreview>{c}</CommandPreview> }).collect_view()}
            {move || {
                if hard() {
                    view! {
                        <Callout kind="danger">
                            <strong>{move || t("wizard.reset_hard_warning")}</strong>
                            {move || t("wizard.reset_hard_warning_hint")}
                        </Callout>
                    }
                        .into_any()
                } else {
                    view! { <Callout kind="info">{move || t("recover.keeps_changes")}</Callout> }.into_any()
                }
            }}
            <Show when=needs_ack>
                <div class="recover-ack">
                    <Toggle
                        checked=Signal::derive(move || ack.get())
                        on_change=Callback::new(move |v| ack.set(v))
                        label=Signal::derive(move || tp("recover.ack_one", "recover.ack_many", dirty_count()))
                    />
                </div>
            </Show>
            <div class="muted">{move || t("recover.undo_hint")}</div>
        }
        .into_any()
    };

    view! {
        <Wizard
            title=move || t("recover.title")
            steps=vec![ts("recover.step_changes"), ts("recover.step_kind"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| {
                match step.get_untracked() {
                    0 => step.set(1),
                    1 => step.set(2),
                    _ => execute(),
                }
            }
            next_disabled=Signal::derive(move || {
                blocked()
                    || (step.get() >= 1 && backup_on.get() && (backup.get().trim().is_empty() || backup_error.get().is_some()))
                    || (step.get() == 2 && needs_ack() && !ack.get())
            })
            next_danger=Signal::derive(move || step.get() == 2)
            next_label=Signal::derive(move || {
                Some(match step.get() {
                    0 => t("common.next"),
                    1 => t("common.review"),
                    _ => t("recover.confirm"),
                })
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || match step.get() {
                0 => changes(),
                1 => options(),
                _ => summary(),
            }}
        </Wizard>
    }
}
