//! F-06: wizard de reset con diagrama de HEAD / índice / árbol de trabajo.

use arka_contract::{Reset, ResetKindDto, StatusDto, VcStatus};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, tf, ts};
use crate::ipc::call;
use crate::store::Store;
use crate::util::{spawn, use_async};

pub(crate) fn kind_label(k: ResetKindDto) -> &'static str {
    match k {
        ResetKindDto::Soft => "Soft",
        ResetKindDto::Mixed => "Mixed",
        ResetKindDto::Hard => "Hard",
    }
}

fn kind_flag(k: ResetKindDto) -> &'static str {
    match k {
        ResetKindDto::Soft => "--soft",
        ResetKindDto::Mixed => "--mixed",
        ResetKindDto::Hard => "--hard",
    }
}

pub(crate) fn kind_help(k: ResetKindDto) -> &'static str {
    match k {
        ResetKindDto::Soft => ts("wizard.reset_soft_help"),
        ResetKindDto::Mixed => ts("wizard.reset_mixed_help"),
        ResetKindDto::Hard => ts("wizard.reset_hard_help"),
    }
}

/// Una fila del diagrama: qué pasa con HEAD, índice y working tree.
#[component]
pub(crate) fn ResetDiagram(kind: ResetKindDto) -> impl IntoView {
    let (index, worktree) = match kind {
        ResetKindDto::Soft => (ts("wizard.reset_kept_staged"), ts("wizard.reset_kept")),
        ResetKindDto::Mixed => (ts("wizard.reset_unstaged"), ts("wizard.reset_kept")),
        ResetKindDto::Hard => (ts("wizard.reset_reset"), ts("wizard.reset_discarded")),
    };
    view! {
        <div class="reset-diagram" aria-label=move || tf("wizard.reset_effect", &[("kind", kind_label(kind).to_string())])>
            <div class="reset-diagram-row">
                <span class="reset-diagram-label">"HEAD"</span>
                <span class="reset-diagram-value moved">{move || t("wizard.reset_move_head")}</span>
            </div>
            <div class="reset-diagram-row">
                <span class="reset-diagram-label">{move || t("wizard.reset_index")}</span>
                <span class=format!("reset-diagram-value {}", if kind == ResetKindDto::Soft { "kept" } else { "reset" })>
                    {index}
                </span>
            </div>
            <div class="reset-diagram-row">
                <span class="reset-diagram-label">{move || t("wizard.reset_worktree")}</span>
                <span class=format!("reset-diagram-value {}", if kind == ResetKindDto::Hard { "reset" } else { "kept" })>
                    {worktree}
                </span>
            </div>
        </div>
    }
}

#[component]
pub fn ResetWizard(
    repo: String,
    #[prop(optional)] target: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let target = RwSignal::new(target.unwrap_or_else(|| "HEAD~1".into()));
    let kind = RwSignal::new(ResetKindDto::Mixed);
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);

    let status = use_async(move || {
        call(VcStatus {
            repo: path.get_value(),
        })
    });
    let branch = move || {
        status.data.with(|s: &Option<StatusDto>| {
            s.as_ref()
                .and_then(|s| s.branch.clone())
                .unwrap_or_else(|| "HEAD".into())
        })
    };
    let hard = move || kind.get() == ResetKindDto::Hard;
    let confirm_ok =
        move || !target.get().trim().is_empty() && (!hard() || typed.get() == branch());

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let t = target.get_untracked();
        let k = kind.get_untracked();
        let hint_repo = repo.clone();
        spawn(async move {
            match call(Reset {
                repo,
                target: t.clone(),
                kind: k,
            })
            .await
            {
                Ok(out) => {
                    store.success(
                        tf(
                            "wizard.reset_done",
                            &[("flag", kind_flag(k).to_string()), ("target", t.clone())],
                        ),
                        Some(out.message),
                    );
                    if crate::format::offers_reflog_hint(crate::format::HistoryRewrite::Reset {
                        hard: k == ResetKindDto::Hard,
                    }) {
                        store.undo_hint(&hint_repo);
                    }
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => store.report(&e, &crate::i18n::t("wizard.reset_failed")),
            }
            busy.try_set(false);
        });
    };

    let command = move || {
        let t = target.get();
        let t = if t.trim().is_empty() {
            "<destino>".into()
        } else {
            t
        };
        format!("git reset {} {t}", kind_flag(kind.get()))
    };

    let first = move || {
        view! {
            <Field label=move || t("wizard.reset_target") help=move || t("wizard.reset_target_help")>
                <input
                    class="input mono"
                    prop:value=move || target.get()
                    on:input=move |e| target.set(event_target_value(&e))
                    aria-label=move || t("wizard.reset_target")
                />
            </Field>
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
                                aria-checked=move || if checked() { "true" } else { "false" }
                                on:click=move |_| kind.set(k)
                            >
                                <span class="choice-head">
                                    <span class="choice-dot" />
                                    {kind_label(k)}
                                    {(k == ResetKindDto::Hard).then(|| view! { <span class="badge danger">{move || t("wizard.reset_destructive")}</span> })}
                                </span>
                                <span class="muted">{kind_help(k)}</span>
                                <ResetDiagram kind=k />
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    let second = move || {
        view! {
            <div class="row" style="align-items: baseline">
                <strong class="grow">{kind_label(kind.get())} {move || t("wizard.reset_to")} <span class="mono">{move || target.get()}</span></strong>
                <span class="muted">{move || t("wizard.reset_current_branch")} {branch()}</span>
            </div>
            <ResetDiagram kind=kind.get() />
            <CommandPreview>{command}</CommandPreview>
            {move || {
                if hard() {
                    view! {
                        <Callout kind="danger">
                            <strong>{move || t("wizard.reset_hard_warning")}</strong>
                            {move || t("wizard.reset_hard_warning_hint")}
                        </Callout>
                        <Field label=move || tf("wizard.reset_hard_confirm", &[("branch", branch())])>
                            <input
                                class="input mono"
                                prop:value=move || typed.get()
                                on:input=move |e| typed.set(event_target_value(&e))
                                autofocus
                                aria-label=move || t("wizard.reset_hard_confirm_aria")
                            />
                        </Field>
                    }
                        .into_any()
                } else {
                    view! {
                        <Callout kind="warn">
                            {move || t("wizard.reset_soft_warning")}
                        </Callout>
                    }
                        .into_any()
                }
            }}
        }
        .into_any()
    };

    let body = move || if step.get() == 0 { first() } else { second() };

    view! {
        <Wizard
            title=move || t("wizard.reset_title")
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
            next_disabled=Signal::derive(move || {
                if step.get() == 0 {
                    target.get().trim().is_empty()
                } else {
                    !confirm_ok()
                }
            })
            next_danger=Signal::derive(move || step.get() == 1 && hard())
            next_label=Signal::derive(move || {
                Some(
                    if step.get() == 0 {
                        t("common.review")
                    } else if kind.get() == ResetKindDto::Hard {
                        "Reset --hard".to_string()
                    } else {
                        t("wizard.reset_do")
                    },
                )
            })
            busy=Signal::derive(move || busy.get())
        >
            {body}
        </Wizard>
    }
}
