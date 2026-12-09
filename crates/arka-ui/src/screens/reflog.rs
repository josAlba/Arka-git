//! F-25: vista Reflog del repositorio con restaurar, crear rama, diff, copiar hash,
//! commits perdidos y «Deshacer».

use arka_contract::{
    LostCommitDto, RefDiffDto, ReflogActionDto, ReflogEntryDto, VcLostCommits, VcRefDiff, VcReflog,
};
use leptos::prelude::*;

use super::repo::NewBranchDialog;
use super::wizards::undo::{RestoreRefWizard, UndoWizard};
use crate::components::diff_view::DiffView;
use crate::components::ui::{Callout, Dialog, Empty};
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::{copy_to_clipboard, relative_time, spawn, use_async};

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
    /// F-25.3: diff de HEAD a la entrada (`own = false`) o del propio commit (`own = true`).
    Diff {
        target: String,
        label: String,
        own: bool,
    },
}

/// F-25.3: diálogo con el diff de una entrada del reflog o de un commit perdido.
#[component]
fn RefDiffDialog(
    repo: String,
    target: String,
    label: String,
    own: bool,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let repo = StoredValue::new(repo);
    let target = StoredValue::new(target);
    let diff = use_async(move || {
        call(VcRefDiff {
            repo: repo.get_value(),
            target: target.get_value(),
            own_changes: own,
        })
    });
    let patch = Signal::derive(move || {
        diff.data
            .with(|d: &Option<RefDiffDto>| d.as_ref().map(|d| d.patch.clone()))
    });
    let truncated = move || diff.data.with(|d| d.as_ref().is_some_and(|d| d.truncated));
    let empty = move || {
        diff.data
            .with(|d| d.as_ref().is_some_and(|d| d.patch.trim().is_empty()))
    };
    let title = if own {
        tf("reflog.diff_own_title", &[("target", label)])
    } else {
        tf("reflog.diff_title", &[("target", label)])
    };
    view! {
        <Dialog
            title=title
            on_close=on_close
            width=1100
            footer=Box::new(move || {
                view! {
                    <button class="btn primary" on:click=move |_| on_close.run(())>
                        {move || t("common.close")}
                    </button>
                }
                    .into_any()
            })
        >
            <div class="reflog-diff">
                <p class="muted">
                    {move || if own { t("reflog.diff_own_hint") } else { t("reflog.diff_hint") }}
                </p>
                {move || diff.error.get().map(|e| view! { <Callout kind="danger">{e.message}</Callout> })}
                <Show when=truncated>
                    <Callout kind="warn">{move || t("reflog.diff_truncated")}</Callout>
                </Show>
                <Show
                    when=move || !empty()
                    fallback=move || view! { <Empty title=move || t("reflog.diff_empty") /> }
                >
                    <DiffView diff=patch loading=Signal::derive(move || diff.data.with(Option::is_none)) />
                </Show>
            </div>
        </Dialog>
    }
}

#[component]
pub fn RepoReflogView(repo: String, #[prop(into)] on_changed: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let entries = use_async(move || {
        call(VcReflog {
            repo: path.get_value(),
            reference: None,
            limit: None,
        })
    });
    let dialog = RwSignal::new(None::<ReflogDialog>);
    // F-25.4: `git fsck` puede tardar en repos grandes: solo se lanza al pedirlo.
    let lost = RwSignal::new(None::<Vec<LostCommitDto>>);
    let lost_busy = RwSignal::new(false);
    let search_lost = move || {
        lost_busy.set(true);
        let msg = VcLostCommits {
            repo: path.get_value(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(list) => {
                    lost.try_set(Some(list));
                }
                Err(e) => store.report(&e, &t("reflog.lost_failed")),
            }
            lost_busy.try_set(false);
        });
    };
    let done = Callback::new(move |()| {
        entries.reload();
        if lost.get_untracked().is_some() {
            search_lost();
        }
        on_changed.run(());
    });
    let copy_hash = move |hash: String| {
        copy_to_clipboard(&hash);
        store.success(tf("reflog.hash_copied", &[("hash", hash)]), None);
    };

    let lost_section = move || {
        let body = match lost.get() {
            None => view! {
                <p class="muted">{move || t("reflog.lost_hint")}</p>
            }
            .into_any(),
            Some(list) if list.is_empty() => view! {
                <div class="muted reflog-lost-empty">{move || t("reflog.lost_empty")}</div>
            }
            .into_any(),
            Some(list) => view! {
                <ul class="reflog-lost-list" aria-label=move || t("reflog.lost_title")>
                    {list
                        .into_iter()
                        .map(|c| {
                            let inspect = (c.hash.clone(), c.short_hash.clone());
                            let branch_from = c.hash.clone();
                            let copy = c.hash.clone();
                            view! {
                                <li class="reflog-lost-row" aria-label=c.short_hash.clone()>
                                    <span class="reflog-hash mono" title=c.hash.clone()>{c.short_hash.clone()}</span>
                                    <span class="reflog-message grow ellipsis" title=c.summary.clone()>{c.summary.clone()}</span>
                                    <span class="muted ellipsis">{c.author_name.clone()}</span>
                                    <span class="reflog-date muted" title=c.date.clone()>{relative_time(&c.date)}</span>
                                    <span class="reflog-actions">
                                        <button
                                            class="btn ghost sm"
                                            title=move || t("reflog.lost_inspect")
                                            aria-label=move || t("reflog.lost_inspect")
                                            on:click=move |_| {
                                                dialog.set(Some(ReflogDialog::Diff {
                                                    target: inspect.0.clone(),
                                                    label: inspect.1.clone(),
                                                    own: true,
                                                }))
                                            }
                                        >
                                            <Icon name="eye" />
                                        </button>
                                        <button
                                            class="btn ghost sm"
                                            title=move || t("reflog.copy_hash")
                                            aria-label=move || t("reflog.copy_hash")
                                            on:click=move |_| copy_hash(copy.clone())
                                        >
                                            <Icon name="copy" />
                                        </button>
                                        <button
                                            class="btn ghost sm"
                                            title=move || t("reflog.lost_recover")
                                            aria-label=move || t("reflog.lost_recover")
                                            on:click=move |_| dialog.set(Some(ReflogDialog::Branch(branch_from.clone())))
                                        >
                                            <Icon name="branch" />
                                        </button>
                                    </span>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            }
            .into_any(),
        };
        view! {
            <section class="reflog-lost" aria-labelledby="reflog-lost-title">
                <div class="reflog-head">
                    <div class="grow">
                        <h3 id="reflog-lost-title" class="reflog-subtitle">{move || t("reflog.lost_title")}</h3>
                    </div>
                    <button
                        class="btn reflog-lost-search"
                        disabled=move || lost_busy.get()
                        on:click=move |_| search_lost()
                    >
                        <Show when=move || lost_busy.get() fallback=|| view! { <Icon name="search" /> }>
                            <span class="spinner"></span>
                        </Show>
                        {move || format!(" {}", t("reflog.lost_search"))}
                    </button>
                </div>
                {body}
            </section>
        }
    };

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
                                            let copy = entry.hash.clone();
                                            let diff = (entry.hash.clone(), entry.selector.clone());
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
                                                            title=move || t("reflog.view_diff")
                                                            aria-label=move || t("reflog.view_diff")
                                                            on:click=move |_| {
                                                                dialog.set(Some(ReflogDialog::Diff {
                                                                    target: diff.0.clone(),
                                                                    label: diff.1.clone(),
                                                                    own: false,
                                                                }))
                                                            }
                                                        >
                                                            <Icon name="eye" />
                                                        </button>
                                                        <button
                                                            class="btn ghost sm"
                                                            title=move || t("reflog.copy_hash")
                                                            aria-label=move || t("reflog.copy_hash")
                                                            on:click=move |_| copy_hash(copy.clone())
                                                        >
                                                            <Icon name="copy" />
                                                        </button>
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
            {lost_section}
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
                            <NewBranchDialog repo=path.get_value() from=hash keep_head=true on_close=close on_done=done />
                        }
                        .into_any(),
                        ReflogDialog::Undo => view! {
                            <UndoWizard repo=path.get_value() on_close=close on_done=done />
                        }
                        .into_any(),
                        ReflogDialog::Diff { target, label, own } => view! {
                            <RefDiffDialog repo=path.get_value() target=target label=label own=own on_close=close />
                        }
                        .into_any(),
                    })
            }}
        </div>
    }
}
