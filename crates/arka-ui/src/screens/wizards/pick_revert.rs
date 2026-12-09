//! F-06: wizards de cherry-pick y revert sobre uno o varios commits.

use arka_contract::{CherryPick, CommitDetailDto, Revert, VcCommitDetail};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Toggle, Wizard};
use crate::i18n::{t, tf, tp, ts};
use crate::ipc::call;
use crate::store::{Store, ToastKind};
use crate::util::{spawn, use_async};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CommitAction {
    CherryPick,
    Revert,
}

impl CommitAction {
    fn label(self) -> &'static str {
        match self {
            Self::CherryPick => "Cherry-pick",
            Self::Revert => "Revert",
        }
    }
    fn verb(self) -> &'static str {
        match self {
            Self::CherryPick => ts("wizard.pick_verb"),
            Self::Revert => ts("wizard.revert_verb"),
        }
    }
}

#[component]
pub fn CommitActionWizard(
    repo: String,
    hashes: Vec<String>,
    #[prop(into)] action: Signal<CommitAction>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let selected = RwSignal::new(hashes);
    let extra = RwSignal::new(String::new());
    let step = RwSignal::new(0usize);
    let no_commit = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let message_touched = RwSignal::new(false);
    let busy = RwSignal::new(false);

    let details = use_async(move || {
        let repo = path.get_value();
        let list = selected.get();
        async move {
            let mut out = Vec::with_capacity(list.len());
            for hash in list {
                out.push(
                    call(VcCommitDetail {
                        repo: repo.clone(),
                        hash,
                        parent: None,
                    })
                    .await?,
                );
            }
            Ok(out)
        }
    });
    Effect::new(move |_| {
        if action.get() != CommitAction::Revert || message_touched.get_untracked() {
            return;
        }
        if message.with_untracked(String::is_empty)
            && let Some(d) = details
                .data
                .with(|d| d.as_ref().and_then(|v| v.first()).cloned())
        {
            message.set(format!("Revert \"{}\"", d.summary));
        }
    });

    let command = move || {
        let list: Vec<String> = selected.with(|h| {
            h.iter()
                .map(|h| h.chars().take(7).collect::<String>())
                .collect()
        });
        let flag = if no_commit.get() { " --no-commit" } else { "" };
        match action.get() {
            CommitAction::CherryPick => {
                format!("git cherry-pick{flag} {}", list.join(" "))
            }
            CommitAction::Revert => {
                if no_commit.get() {
                    format!("git revert --no-commit {}", list.join(" "))
                } else {
                    format!("git revert {}", list.join(" "))
                }
            }
        }
    };

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let list = selected.get_untracked();
        let nc = no_commit.get_untracked();
        let msg = message.get_untracked();
        let act = action.get_untracked();
        spawn(async move {
            let result = match act {
                CommitAction::CherryPick => {
                    call(CherryPick {
                        repo,
                        hashes: list,
                        no_commit: nc,
                    })
                    .await
                }
                CommitAction::Revert => {
                    call(Revert {
                        repo,
                        hashes: list,
                        no_commit: nc,
                        message: (!nc && !msg.trim().is_empty()).then_some(msg),
                    })
                    .await
                }
            };
            match result {
                Ok(out) => {
                    if out.in_progress {
                        store.toast(
                            ToastKind::Error,
                            tf(
                                "wizard.pick_conflicts",
                                &[("action", act.label().to_string())],
                            ),
                            Some(out.message),
                        );
                    } else {
                        store.success(act.label(), Some(out.message));
                    }
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => store.report(
                    &e,
                    &tf("wizard.pick_failed", &[("action", act.label().to_string())]),
                ),
            }
            busy.try_set(false);
        });
    };

    let review = move || {
        view! {
            <div class="preview-block">
                <div class="preview-title">
                    {move || action.get().verb()}
                    <span class="badge">{selected.with(Vec::len)}</span>
                </div>
                {move || match details.data.get() {
                    Some(list) => list
                        .into_iter()
                        .map(commit_row)
                        .collect_view()
                        .into_any(),
                    None => match details.error.get() {
                        Some(e) => view! { <Callout kind="danger">{e.message}</Callout> }.into_any(),
                        None => view! {
                            <div class="row muted"><span class="spinner"></span>{move || t("wizard.pick_loading")}</div>
                        }
                            .into_any(),
                    },
                }}
            </div>
            <div class="row" style="gap: 6px; align-items: center">
                <input
                    class="input mono grow"
                    placeholder=move || t("wizard.pick_add_placeholder")
                    prop:value=move || extra.get()
                    on:input=move |e| extra.set(event_target_value(&e))
                    on:keydown=move |e| {
                        if e.key() == "Enter" {
                            add_hashes(selected, extra);
                        }
                    }
                    aria-label=move || t("wizard.pick_add_aria")
                />
                <button
                    type="button"
                    class="btn sm"
                    disabled=move || extra.with(|x| x.trim().is_empty())
                    on:click=move |_| add_hashes(selected, extra)
                >
                    {move || t("common.add")}
                </button>
            </div>
            <Toggle
                checked=no_commit
                on_change=move |v| no_commit.set(v)
                label=move || t("wizard.pick_no_commit")
            />
            {move || {
                (action.get() == CommitAction::Revert && !no_commit.get())
                    .then(|| {
                        view! {
                            <label class="field">
                                <span>{move || t("wizard.pick_revert_message")}</span>
                                <input
                                    class="input"
                                    prop:value=move || message.get()
                                    on:input=move |e| {
                                        message_touched.set(true);
                                        message.set(event_target_value(&e));
                                    }
                                    aria-label=move || t("wizard.pick_revert_message")
                                />
                            </label>
                        }
                    })
            }}
            <Callout kind=if action.get() == CommitAction::Revert { "warn" } else { "info" }>
                {move || match action.get() {
                    CommitAction::CherryPick => t("wizard.pick_cherry_help"),
                    CommitAction::Revert => t("wizard.pick_revert_help"),
                }}
            </Callout>
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    let confirm = move || {
        view! {
            <ul class="summary-list">
                <li>
                    {move || t("wizard.pick_action")} <strong>{move || action.get().label()}</strong>
                </li>
                <li>
                    {move || t("wizard.pick_commits")} <strong>{selected.with(Vec::len)}</strong>
                </li>
                <li>
                    {move || if no_commit.get() {
                        t("wizard.pick_no_commit_result")
                    } else {
                        t("wizard.pick_commit_result")
                    }}
                </li>
            </ul>
            <CommandPreview>{command}</CommandPreview>
            <Callout kind="warn">
                {move || t("wizard.pick_no_touch")}
            </Callout>
        }
        .into_any()
    };

    let body = move || if step.get() == 0 { review() } else { confirm() };

    view! {
        <Wizard
            title=move || action.get().label().to_string()
            steps=vec![ts("wizard.step_review"), ts("wizard.step_confirm")]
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
            next_disabled=Signal::derive(move || details.data.with(Option::is_none) || busy.get())
            next_danger=Signal::derive(move || action.get() == CommitAction::Revert && step.get() == 1)
            next_label=Signal::derive(move || {
                Some(
                    if step.get() == 0 {
                        t("common.next")
                    } else {
                        action.get().label().to_string()
                    },
                )
            })
            busy=Signal::derive(move || busy.get())
        >
            {body}
        </Wizard>
    }
}

/// Añade hashes separados por espacios, comas o saltos de línea (cherry-pick/revert múltiple).
fn add_hashes(selected: RwSignal<Vec<String>>, extra: RwSignal<String>) {
    let raw = extra.get_untracked();
    let parts: Vec<String> = raw
        .split(|c: char| c.is_whitespace() || c == ',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    if parts.is_empty() {
        return;
    }
    selected.update(|list| {
        for p in parts {
            if !list.iter().any(|h| h == &p) {
                list.push(p);
            }
        }
    });
    extra.set(String::new());
}

fn commit_row(d: CommitDetailDto) -> impl IntoView {
    let full = d.hash.clone();
    view! {
        <div class="pick-commit">
            <div class="row" style="align-items: baseline; gap: 8px">
                <span class="mono muted" title=full>{d.hash.chars().take(7).collect::<String>()}</span>
                <strong class="grow ellipsis">{d.summary.clone()}</strong>
                <span class="muted">{d.author_name.clone()}</span>
            </div>
            <div class="muted" style="font-size: 12px">
                {tp("wizard.pick_files_one", "wizard.pick_files_many", d.files.len())} {crate::util::format_date(&d.author_date)}
            </div>
        </div>
    }
}
