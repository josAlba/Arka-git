//! F-25: wizards de «Deshacer la última acción» y «Restaurar a una entrada del reflog».
//!
//! Ambos son destructivos para el historial (mueven HEAD o una rama): muestran un resumen,
//! el comando equivalente y los avisos antes de confirmar. Nunca usan `--hard`.

use arka_contract::{
    JournalOperationDto, RestoreRef, StatusDto, UndoActionDto, UndoBlockDto, UndoLastOperation,
    UndoPlanDto, UndoWarningDto, VcBranches, VcStatus, VcUndoPreview,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, tf, ts};
use crate::ipc::call;
use crate::store::Store;
use crate::util::{relative_time, spawn, use_async};

pub fn operation_label(op: JournalOperationDto) -> String {
    match op {
        JournalOperationDto::Commit => t("undo.op_commit"),
        JournalOperationDto::Amend => t("undo.op_amend"),
        JournalOperationDto::Reset => t("undo.op_reset"),
        JournalOperationDto::Rebase => t("undo.op_rebase"),
        JournalOperationDto::Merge => t("undo.op_merge"),
        JournalOperationDto::Checkout => t("undo.op_checkout"),
        JournalOperationDto::DeleteBranch => t("undo.op_delete_branch"),
        JournalOperationDto::Restore => t("undo.op_restore"),
    }
}

fn action_label(action: UndoActionDto) -> String {
    match action {
        UndoActionDto::ResetSoft => t("undo.action_reset_soft"),
        UndoActionDto::ResetKeep => t("undo.action_reset_keep"),
        UndoActionDto::Checkout => t("undo.action_checkout"),
        UndoActionDto::RecreateBranch => t("undo.action_recreate_branch"),
        UndoActionDto::RecreateBranches => t("undo.action_recreate_branches"),
        UndoActionDto::MoveBranch => t("undo.action_move_branch"),
    }
}

fn blocked_label(reason: UndoBlockDto) -> String {
    match reason {
        UndoBlockDto::NothingToUndo => t("undo.blocked_nothing"),
        UndoBlockDto::OperationInProgress => t("undo.blocked_in_progress"),
        UndoBlockDto::Conflicts => t("undo.blocked_conflicts"),
        UndoBlockDto::HeadMoved => t("undo.blocked_head_moved"),
        UndoBlockDto::BranchExists => t("undo.blocked_branch_exists"),
        UndoBlockDto::InitialCommit => t("undo.blocked_initial_commit"),
    }
}

fn warning_label(warning: UndoWarningDto) -> String {
    match warning {
        UndoWarningDto::DirtyTree => t("undo.warning_dirty"),
        UndoWarningDto::BranchSwitchKept => t("undo.warning_branch_switch"),
    }
}

fn short(hash: &str) -> String {
    hash.chars().take(7).collect()
}

/// F-25.2: resumen de la última operación de Arka y confirmación para deshacerla.
#[component]
pub fn UndoWizard(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let busy = RwSignal::new(false);
    let plan = use_async(move || {
        call(VcUndoPreview {
            repo: path.get_value(),
        })
    });
    let blocked = move || {
        plan.data
            .with(|p: &Option<UndoPlanDto>| p.as_ref().is_none_or(|p| p.blocked.is_some()))
    };

    let execute = move || {
        let Some(id) = plan
            .data
            .with_untracked(|p| p.as_ref().and_then(|p| p.entry.as_ref().map(|e| e.id)))
        else {
            return;
        };
        busy.set(true);
        spawn(async move {
            match call(UndoLastOperation {
                repo: path.get_value(),
                entry_id: id,
            })
            .await
            {
                Ok(()) => {
                    store.success(t("undo.done"), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    store.report(&e, &t("undo.failed"));
                    plan.reload();
                }
            }
            busy.try_set(false);
        });
    };

    let summary = move || {
        plan.data.with(|p| {
            let Some(p) = p.as_ref() else {
                return view! { <div class="muted">{move || t("undo.loading")}</div> }.into_any();
            };
            let entry = p.entry.clone();
            let blocked = p.blocked;
            let warnings = p.warnings.clone();
            let action = p.action;
            let command = p.command.clone().unwrap_or_default();
            let target = p.target.clone().unwrap_or_default();
            view! {
                <div class="undo-summary">
                    {entry
                        .map(|e| {
                            let before = e.before.as_deref().map(short).unwrap_or_else(|| "—".into());
                            let after = e.after.as_deref().map(short).unwrap_or_else(|| "—".into());
                            view! {
                                <div class="undo-entry">
                                    <span class="badge undo-op">{operation_label(e.operation)}</span>
                                    <strong class="grow ellipsis mono" title=e.description.clone()>{e.description.clone()}</strong>
                                    <span class="muted">{relative_time(&e.at)}</span>
                                </div>
                                {(!e.branch.is_none() || e.before.is_some() || e.after.is_some()).then(|| view! {
                                    <div class="undo-refs mono">
                                        {e.branch.clone().map(|b| view! { <span class="badge">{b}</span> })}
                                        <span class="undo-hash">{after}</span>
                                        " → "
                                        <span class="undo-hash target">{before}</span>
                                    </div>
                                })}
                            }
                        })}
                    {action
                        .map(|a| {
                            view! {
                                <div class="undo-action">
                                    <strong>{action_label(a)}</strong>
                                    {(!target.is_empty()).then(|| view! {
                                        <span class="muted mono">{short(&target)}</span>
                                    })}
                                </div>
                                <CommandPreview>{command.clone()}</CommandPreview>
                            }
                        })}
                    {warnings
                        .into_iter()
                        .map(|w| view! { <Callout kind="warn">{warning_label(w)}</Callout> })
                        .collect_view()}
                    {blocked.map(|b| view! { <Callout kind="danger">{blocked_label(b)}</Callout> })}
                </div>
            }
            .into_any()
        })
    };

    view! {
        <Wizard
            title=move || t("undo.title")
            steps=vec![ts("wizard.step_confirm")]
            step=Signal::derive(|| 0usize)
            on_close=on_close
            on_next=move |()| execute()
            next_disabled=Signal::derive(move || blocked() || busy.get())
            next_danger=Signal::derive(|| true)
            next_label=Signal::derive(|| Some(t("undo.confirm")))
            busy=Signal::derive(move || busy.get())
        >
            {summary}
        </Wizard>
    }
}

/// F-25.1: restaura HEAD o una rama a una entrada del reflog.
#[component]
pub fn RestoreRefWizard(
    repo: String,
    target: String,
    selector: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let target = StoredValue::new(target);
    let step = RwSignal::new(0usize);
    let busy = RwSignal::new(false);
    let branch = RwSignal::new(None::<String>);
    let status = use_async(move || {
        call(VcStatus {
            repo: path.get_value(),
        })
    });
    let branches = use_async(move || {
        call(VcBranches {
            repo: path.get_value(),
        })
    });
    let current = move || {
        status
            .data
            .with(|s: &Option<StatusDto>| s.as_ref().and_then(|s| s.branch.clone()))
    };
    let dirty = move || {
        status.data.with(|s| {
            s.as_ref()
                .is_some_and(|s| !s.staged.is_empty() || !s.unstaged.is_empty())
        })
    };
    // `None` = HEAD (la rama actual).
    let moves_head = move || {
        let b = branch.get();
        b.is_none() || b == current()
    };
    let command = move || {
        let hash = short(&target.get_value());
        match branch.get() {
            Some(b) if Some(b.clone()) != current() => format!("git branch -f {b} {hash}"),
            _ => format!("git reset --keep {hash}"),
        }
    };

    let execute = move || {
        busy.set(true);
        let msg = RestoreRef {
            repo: path.get_value(),
            target: target.get_value(),
            branch: branch.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(
                        tf(
                            "reflog.restored",
                            &[("hash", short(&target.try_get_value().unwrap_or_default()))],
                        ),
                        None,
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("reflog.restore_failed")),
            }
            busy.try_set(false);
        });
    };

    let first = move || {
        view! {
            <div class="row" style="align-items: baseline">
                <span class="badge mono">{selector.clone()}</span>
                <strong class="mono">{short(&target.get_value())}</strong>
            </div>
            <Field label=move || t("reflog.restore_what") help=move || t("reflog.restore_what_help")>
                <select
                    class="input"
                    aria-label=move || t("reflog.restore_what")
                    on:change=move |e| {
                        let v = event_target_value(&e);
                        branch.set(if v.is_empty() { None } else { Some(v) });
                    }
                >
                    <option value="" selected=move || branch.get().is_none()>
                        {move || tf("reflog.restore_head", &[("branch", current().unwrap_or_else(|| "HEAD".into()))])}
                    </option>
                    {move || {
                        let me = current();
                        branches
                            .data
                            .with(|b| {
                                b.as_ref()
                                    .map(|b| {
                                        b.local
                                            .iter()
                                            .filter(|x| Some(x.short_name.clone()) != me)
                                            .map(|x| x.short_name.clone())
                                            .collect::<Vec<_>>()
                                    })
                                    .unwrap_or_default()
                            })
                            .into_iter()
                            .map(|name| {
                                let label = tf("reflog.restore_branch", &[("branch", name.clone())]);
                                view! { <option value=name>{label}</option> }
                            })
                            .collect_view()
                    }}
                </select>
            </Field>
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    let second = move || {
        view! {
            <CommandPreview>{command}</CommandPreview>
            {move || {
                if moves_head() {
                    view! { <Callout kind="warn">{move || t("reflog.restore_keep_hint")}</Callout> }.into_any()
                } else {
                    view! { <Callout kind="warn">{move || t("reflog.restore_branch_hint")}</Callout> }.into_any()
                }
            }}
            <Show when=move || dirty() && moves_head()>
                <Callout kind="warn">{move || t("undo.warning_dirty")}</Callout>
            </Show>
            <div class="muted">{move || t("reflog.restore_undo_hint")}</div>
        }
        .into_any()
    };

    view! {
        <Wizard
            title=move || t("reflog.restore_title")
            steps=vec![ts("wizard.step_target_type"), ts("wizard.step_confirm")]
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
            next_danger=Signal::derive(move || step.get() == 1)
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("common.review") } else { t("reflog.restore_confirm") })
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || if step.get() == 0 { first() } else { second() }}
        </Wizard>
    }
}
