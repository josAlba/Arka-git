//! F-05 (#407): wizard de borrado en lote de ramas locales.
//!
//! Resume cada rama (actual, worktree, fusionada, sin fusionar, commits sin subir), pide
//! confirmación con opción explícita de forzar y muestra el resultado por rama.

use arka_contract::{
    BranchDeletePreviewEntryDto, BranchDeleteResultDto, BranchDeleteSkipDto, BranchDeleteStatusDto,
    DeleteBranches, ErrorDto, VcBranchDeletePreview,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Toggle, Wizard};
use crate::i18n::{t, tf, ts};
use crate::ipc::call;
use crate::store::Store;
use crate::util::{spawn, use_async};

fn skip_reason_label(entry: &BranchDeletePreviewEntryDto) -> Option<String> {
    match entry.skip {
        Some(BranchDeleteSkipDto::Current) => Some(t("repo.branch_delete_will_skip")),
        Some(BranchDeleteSkipDto::Worktree) => Some(t("repo.branch_delete_will_skip")),
        Some(BranchDeleteSkipDto::NotFound) => Some(t("repo.branch_delete_missing")),
        None => None,
    }
}

fn result_label(result: &BranchDeleteResultDto) -> String {
    match result.status {
        BranchDeleteStatusDto::Deleted => t("repo.branch_delete_result_deleted"),
        BranchDeleteStatusDto::Skipped => match result.code.as_deref() {
            Some("branch.delete-current") => t("repo.branch_delete_result_skipped_current"),
            Some("branch.delete-worktree") => tf(
                "repo.branch_delete_result_skipped_worktree",
                &[("paths", result.worktree_paths.join(", "))],
            ),
            Some("branch.not-found") => t("repo.branch_delete_result_missing"),
            _ => result
                .message
                .clone()
                .unwrap_or_else(|| t("repo.branch_delete_will_skip")),
        },
        BranchDeleteStatusDto::Failed => match result.code.as_deref() {
            Some("git.branch-not-merged") => t("repo.branch_delete_result_not_merged"),
            Some("branch.invalid-name") => result
                .message
                .clone()
                .unwrap_or_else(|| t("repo.branch_delete_result_failed")),
            _ => result
                .message
                .clone()
                .unwrap_or_else(|| t("repo.branch_delete_result_failed")),
        },
    }
}

fn result_class(result: &BranchDeleteResultDto) -> &'static str {
    match result.status {
        BranchDeleteStatusDto::Deleted => "branch-result deleted",
        BranchDeleteStatusDto::Skipped => "branch-result skipped",
        BranchDeleteStatusDto::Failed => "branch-result failed",
    }
}

fn result_status_key(result: &BranchDeleteResultDto) -> &'static str {
    match result.status {
        BranchDeleteStatusDto::Deleted => "deleted",
        BranchDeleteStatusDto::Skipped => "skipped",
        BranchDeleteStatusDto::Failed => "failed",
    }
}

#[component]
pub fn DeleteBranchesWizard(
    repo: String,
    names: Vec<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let requested = StoredValue::new(names);
    let step = RwSignal::new(0usize);
    let force = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let finished = RwSignal::new(false);
    let results = RwSignal::new(None::<Vec<BranchDeleteResultDto>>);
    let error = RwSignal::new(None::<String>);

    let preview = use_async(move || {
        let repo = path.get_value();
        let names = requested.get_value();
        async move { call(VcBranchDeletePreview { repo, names }).await }
    });
    let entries = move || {
        preview
            .data
            .with(|d| d.as_ref().map(|p| p.entries.clone()).unwrap_or_default())
    };
    let deletable = move || entries().iter().filter(|e| e.skip.is_none()).count();
    let needs_force = move || entries().iter().any(|e| e.needs_force);
    let any_skipped = move || entries().iter().any(|e| e.skip.is_some());
    let total = move || entries().len();

    let run = move || {
        busy.set(true);
        error.set(None);
        let repo = path.get_value();
        let names = requested.get_value();
        let f = force.get_untracked();
        spawn(async move {
            match call(DeleteBranches {
                repo,
                names,
                force: f,
            })
            .await
            {
                Ok(outcome) => {
                    let list = outcome.branch_results;
                    let deleted = list
                        .iter()
                        .filter(|r| r.status == BranchDeleteStatusDto::Deleted)
                        .count();
                    let failed = list
                        .iter()
                        .filter(|r| r.status == BranchDeleteStatusDto::Failed)
                        .count();
                    results.try_set(Some(list));
                    finished.try_set(true);
                    if failed > 0 {
                        let title = t("repo.branch_delete_some_failed");
                        store.report(
                            &ErrorDto::new("branch.delete-partial", title.clone()),
                            &title,
                        );
                    } else if deleted > 0 {
                        store.success(
                            tf(
                                "repo.branch_delete_done_batch",
                                &[("n", deleted.to_string())],
                            ),
                            None,
                        );
                    }
                    on_done.try_run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message.clone()));
                    store.report(&e, &t("repo.branch_delete_failed"));
                }
            }
            busy.try_set(false);
        });
    };

    let next = Callback::new(move |()| {
        if step.get_untracked() == 0 {
            step.set(1);
        } else if finished.get_untracked() {
            on_close.run(());
        } else {
            run();
        }
    });
    let on_back = Callback::new(move |()| {
        if finished.get_untracked() {
            on_close.run(());
        } else {
            step.set(0);
        }
    });
    let next_disabled = Signal::derive(move || {
        if step.get() == 0 {
            preview.loading.get()
                || preview.error.get().is_some()
                || preview.data.with(Option::is_none)
                || deletable() == 0
        } else if finished.get() {
            false
        } else {
            busy.get()
        }
    });
    let next_label = Signal::derive(move || {
        if finished.get() {
            Some(t("common.close"))
        } else if step.get() == 1 {
            Some(t("repo.branch_delete_confirm_button"))
        } else {
            None
        }
    });

    let review = move || {
        if let Some(e) = preview.error.get() {
            return view! { <Callout kind="danger">{e.message}</Callout> }.into_any();
        }
        if preview.loading.get() && preview.data.with(Option::is_none) {
            return view! {
                <div class="muted row"><span class="spinner"></span></div>
            }
            .into_any();
        }
        let list = entries();
        let force_enabled = needs_force();
        let no_deletable = deletable() == 0;
        view! {
            <p>{move || tf("repo.branch_delete_many_confirm", &[("n", total().to_string())])}</p>
            {any_skipped().then(|| view! {
                <Callout kind="warn">{move || t("repo.branch_delete_skipped_notice")}</Callout>
            })}
            {no_deletable.then(|| view! {
                <Callout kind="warn">{move || t("repo.branch_delete_none_deletable")}</Callout>
            })}
            <ul class="summary-list branch-delete-list" aria-label=move || t("repo.branch_delete_many_title")>
                {list
                    .into_iter()
                    .map(|entry| {
                        let name = entry.name.clone();
                        let skip = skip_reason_label(&entry);
                        let worktree_paths = entry.worktree_paths.join(", ");
                        view! {
                            <li class=if entry.skip.is_some() { "muted" } else { "" } data-branch-delete-entry=name.clone()>
                                <strong class="mono">{name.clone()}</strong>
                                {(!entry.head.is_empty()).then(|| view! {
                                    <span
                                        class="mono muted branch-tip"
                                        data-branch-tip=entry.head.clone()
                                        title=entry.head.clone()
                                    >
                                        {entry.head.clone()}
                                    </span>
                                })}
                                {entry.is_current.then(|| view! { <span class="badge">{move || t("repo.branch_current")}</span> })}
                                {(!entry.worktree_paths.is_empty())
                                    .then(|| view! {
                                        <span class="badge">
                                            {move || tf("repo.branch_delete_in_worktree", &[("paths", worktree_paths.clone())])}
                                        </span>
                                    })}
                                {(!entry.exists).then(|| view! { <span class="badge">{move || t("repo.branch_delete_missing")}</span> })}
                                {(entry.exists && entry.skip.is_none() && entry.merged)
                                    .then(|| view! { <span class="badge">{move || t("repo.branch_delete_merged")}</span> })}
                                {(entry.exists && entry.skip.is_none() && !entry.merged)
                                    .then(|| view! { <span class="badge warn">{move || t("repo.branch_delete_unmerged")}</span> })}
                                {(entry.ahead > 0)
                                    .then(|| view! {
                                        <span class="badge warn">
                                            {move || tf("repo.branch_ahead", &[("n", entry.ahead.to_string())])}
                                        </span>
                                    })}
                                {skip.map(|s| view! { <span class="badge">{s}</span> })}
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
            {force_enabled.then(|| view! {
                <Toggle
                    checked=force
                    on_change=move |v| force.set(v)
                    label=move || t("repo.branch_force_batch")
                />
            })}
            {move || force.get().then(|| view! {
                <Callout kind="danger">{move || t("repo.branch_force_warning")}</Callout>
            })}
        }
        .into_any()
    };

    let confirm = move || {
        let list = entries()
            .into_iter()
            .filter(|e| e.skip.is_none())
            .map(|e| e.name)
            .collect::<Vec<_>>();
        view! {
            {move || {
                if force.get() {
                    view! {
                        <Callout kind="danger">{move || t("repo.branch_force_warning")}</Callout>
                    }
                    .into_any()
                } else {
                    view! {
                        <Callout kind="warn">{move || t("repo.branch_delete_safe")}</Callout>
                    }
                    .into_any()
                }
            }}
            <CommandPreview>
                {move || {
                    let flag = if force.get() { "-D" } else { "-d" };
                    format!("git branch {flag} {}", list.join(" "))
                }}
            </CommandPreview>
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
        }
        .into_any()
    };

    let results_view = move || {
        let list = results.get().unwrap_or_default();
        view! {
            <ul class="summary-list branch-delete-results" aria-label=move || t("repo.branch_delete_results_title")>
                {list
                    .into_iter()
                    .map(|result| {
                        let name = result.name.clone();
                        let label = result_label(&result);
                        let class = result_class(&result);
                        let status = result_status_key(&result);
                        view! {
                            <li class=class data-branch-result=name.clone() data-result-status=status>
                                <strong class="mono">{name.clone()}</strong>
                                " "
                                <span>{label}</span>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
        }
        .into_any()
    };

    let body = move || {
        if step.get() == 0 {
            review()
        } else if finished.get() {
            results_view()
        } else {
            confirm()
        }
    };

    view! {
        <Wizard
            title=Signal::derive(move || tf("repo.branch_delete_many_title", &[("n", total().to_string())]))
            steps=vec![ts("common.review"), ts("common.confirm")]
            step=step
            on_close=on_close
            on_next=next
            on_back=on_back
            next_label=next_label
            next_disabled=next_disabled
            next_danger=Signal::derive(move || step.get() == 1 && !finished.get())
            busy=busy
        >
            {body}
        </Wizard>
    }
}
