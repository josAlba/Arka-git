//! F-25.1: vista Reflog del repositorio con restaurar, crear rama y «Deshacer».

use arka_contract::{ReflogActionDto, ReflogEntryDto, VcReflog};
use leptos::prelude::*;

use super::repo::NewBranchDialog;
use super::wizards::undo::{RestoreRefWizard, UndoWizard};
use crate::components::ui::Empty;
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::util::{relative_time, use_async};

pub fn action_label(action: ReflogActionDto) -> String {
    match action {
        ReflogActionDto::Commit => t("reflog.action_commit"),
        ReflogActionDto::Amend => t("reflog.action_amend"),
        ReflogActionDto::Checkout => t("reflog.action_checkout"),
        ReflogActionDto::Reset => t("reflog.action_reset"),
        ReflogActionDto::Rebase => t("reflog.action_rebase"),
        ReflogActionDto::Merge => t("reflog.action_merge"),
        ReflogActionDto::Pull => t("reflog.action_pull"),
        ReflogActionDto::CherryPick => t("reflog.action_cherry_pick"),
        ReflogActionDto::Revert => t("reflog.action_revert"),
        ReflogActionDto::Branch => t("reflog.action_branch"),
        ReflogActionDto::Clone => t("reflog.action_clone"),
        ReflogActionDto::Other => t("reflog.action_other"),
    }
}

/// Clase CSS estable por acción (color del chip).
fn action_class(action: ReflogActionDto) -> &'static str {
    match action {
        ReflogActionDto::Commit | ReflogActionDto::Amend => "reflog-action commit",
        ReflogActionDto::Checkout | ReflogActionDto::Branch | ReflogActionDto::Clone => {
            "reflog-action checkout"
        }
        ReflogActionDto::Reset => "reflog-action reset",
        ReflogActionDto::Rebase | ReflogActionDto::CherryPick | ReflogActionDto::Revert => {
            "reflog-action rebase"
        }
        ReflogActionDto::Merge | ReflogActionDto::Pull => "reflog-action merge",
        ReflogActionDto::Other => "reflog-action",
    }
}

#[derive(Clone)]
enum ReflogDialog {
    Restore(ReflogEntryDto),
    Branch(String),
    Undo,
}

#[component]
pub fn RepoReflogView(repo: String, #[prop(into)] on_changed: Callback<()>) -> impl IntoView {
    let path = StoredValue::new(repo);
    let entries = use_async(move || {
        call(VcReflog {
            repo: path.get_value(),
            reference: None,
            limit: None,
        })
    });
    let dialog = RwSignal::new(None::<ReflogDialog>);
    let done = Callback::new(move |()| {
        entries.reload();
        on_changed.run(());
    });

    view! {
        <div class="reflog-view">
            <div class="reflog-head">
                <div class="grow">
                    <h2 class="reflog-title">{move || t("reflog.title")}</h2>
                    <div class="muted">{move || t("reflog.subtitle")}</div>
                </div>
                <button class="btn" on:click=move |_| entries.reload() title=move || t("common.refresh")>
                    <Icon name="refresh" />
                </button>
                <button class="btn primary reflog-undo" on:click=move |_| dialog.set(Some(ReflogDialog::Undo))>
                    <Icon name="undo" />
                    {move || format!(" {}", t("undo.button"))}
                </button>
            </div>
            {move || {
                entries
                    .data
                    .with(|e: &Option<Vec<ReflogEntryDto>>| match e {
                        None => view! { <Empty title=move || t("reflog.loading") /> }.into_any(),
                        Some(list) if list.is_empty() => {
                            view! { <Empty title=move || t("reflog.empty") icon="history" /> }.into_any()
                        }
                        Some(list) => {
                            view! {
                                <ol class="reflog-list" aria-label=move || t("reflog.title")>
                                    {list
                                        .iter()
                                        .map(|entry| {
                                            let restore = entry.clone();
                                            let entry = entry.clone();
                                            let hash = entry.hash.clone();
                                            let row_label = tf(
                                                "reflog.row_label",
                                                &[
                                                    ("selector", entry.selector.clone()),
                                                    ("action", action_label(entry.action)),
                                                ],
                                            );
                                            view! {
                                                <li class="reflog-row" aria-label=row_label>
                                                    <span class="reflog-selector mono muted">{entry.selector.clone()}</span>
                                                    <span class="reflog-hash mono" title=entry.hash.clone()>{entry.short_hash.clone()}</span>
                                                    <span class=action_class(entry.action)>{action_label(entry.action)}</span>
                                                    <span class="reflog-message grow ellipsis" title=entry.message.clone()>{entry.message.clone()}</span>
                                                    <span class="reflog-date muted" title=entry.date.clone()>{relative_time(&entry.date)}</span>
                                                    <span class="reflog-actions">
                                                        <button
                                                            class="btn ghost sm"
                                                            title=move || t("reflog.restore")
                                                            aria-label=move || t("reflog.restore")
                                                            on:click=move |_| dialog.set(Some(ReflogDialog::Restore(restore.clone())))
                                                        >
                                                            <Icon name="rotate-ccw" />
                                                        </button>
                                                        <button
                                                            class="btn ghost sm"
                                                            title=move || t("reflog.create_branch")
                                                            aria-label=move || t("reflog.create_branch")
                                                            on:click=move |_| dialog.set(Some(ReflogDialog::Branch(hash.clone())))
                                                        >
                                                            <Icon name="branch" />
                                                        </button>
                                                    </span>
                                                </li>
                                            }
                                        })
                                        .collect_view()}
                                </ol>
                            }
                                .into_any()
                        }
                    })
            }}
            {move || {
                let close = Callback::new(move |()| dialog.set(None));
                dialog
                    .get()
                    .map(|d| match d {
                        ReflogDialog::Restore(entry) => view! {
                            <RestoreRefWizard
                                repo=path.get_value()
                                target=entry.hash.clone()
                                selector=entry.selector.clone()
                                on_close=close
                                on_done=done
                            />
                        }
                        .into_any(),
                        ReflogDialog::Branch(hash) => view! {
                            <NewBranchDialog repo=path.get_value() from=hash on_close=close on_done=done />
                        }
                        .into_any(),
                        ReflogDialog::Undo => view! {
                            <UndoWizard repo=path.get_value() on_close=close on_done=done />
                        }
                        .into_any(),
                    })
            }}
        </div>
    }
}
