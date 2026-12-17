//! F-06: wizard de reset con diagrama de HEAD / índice / árbol de trabajo.
//!
//! #279 «ver antes de hacer»: el destino se resuelve a hash y mensaje (`vc.resetPreview`), el
//! paso 1 muestra una sola tabla de efectos con el tipo elegido resaltado y el resumen lista los
//! commits que salen y, con `--hard`, los cambios que se pierden.

use arka_contract::{Reset, ResetKindDto, ResetPreviewDto, VcResetPreview};
use leptos::prelude::*;

use super::recover::commit_list;
use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, tf, tp, ts};
use crate::ipc::call;
use crate::reset_view::{
    LeavingFate, RESET_KINDS, ResetEffect, can_confirm, leaving_fate, lost_changes, reset_effects,
    target_label,
};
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

fn effect_text(effect: ResetEffect) -> String {
    match effect {
        ResetEffect::MovesHead => t("wizard.reset_move_head"),
        ResetEffect::Kept => t("wizard.reset_kept"),
        ResetEffect::KeptStaged => t("wizard.reset_kept_staged"),
        ResetEffect::Unstaged => t("wizard.reset_unstaged"),
        ResetEffect::Reset => t("wizard.reset_reset"),
        ResetEffect::Discarded => t("wizard.reset_discarded"),
    }
}

fn effect_pill(effect: ResetEffect) -> impl IntoView {
    view! {
        <span class=format!("reset-diagram-value {}", effect.tone())>{move || effect_text(effect)}</span>
    }
}

fn area_label(row: usize) -> String {
    match row {
        0 => "HEAD".to_string(),
        1 => t("wizard.reset_index"),
        _ => t("wizard.reset_worktree"),
    }
}

/// Una fila del diagrama: qué pasa con HEAD, índice y working tree.
#[component]
pub(crate) fn ResetDiagram(kind: ResetKindDto) -> impl IntoView {
    view! {
        <div class="reset-diagram" aria-label=move || tf("wizard.reset_effect", &[("kind", kind_label(kind).to_string())])>
            {reset_effects(kind)
                .into_iter()
                .enumerate()
                .map(|(row, effect)| {
                    view! {
                        <div class="reset-diagram-row">
                            <span class="reset-diagram-label">{move || area_label(row)}</span>
                            {effect_pill(effect)}
                        </div>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// #279: una sola tabla de efectos (zonas × tipos) con la columna del tipo elegido resaltada.
#[component]
fn ResetEffectsTable(#[prop(into)] selected: Signal<ResetKindDto>) -> impl IntoView {
    let col = move |k: ResetKindDto| {
        move || {
            if selected.get() == k { "selected" } else { "" }
        }
    };
    view! {
        <table class="reset-effects">
            <caption class="muted">{move || t("wizard.reset_effects")}</caption>
            <thead>
                <tr>
                    <th scope="col">{move || t("wizard.reset_area")}</th>
                    {RESET_KINDS
                        .into_iter()
                        .map(|k| {
                            view! {
                                <th scope="col" class=col(k) aria-current=move || (selected.get() == k).then_some("true")>
                                    {kind_label(k)}
                                </th>
                            }
                        })
                        .collect_view()}
                </tr>
            </thead>
            <tbody>
                {(0..3usize)
                    .map(|row| {
                        view! {
                            <tr>
                                <th scope="row">{move || area_label(row)}</th>
                                {RESET_KINDS
                                    .into_iter()
                                    .map(|k| view! { <td class=col(k)>{effect_pill(reset_effects(k)[row])}</td> })
                                    .collect_view()}
                            </tr>
                        }
                    })
                    .collect_view()}
            </tbody>
        </table>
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

    // #279: se recalcula al cambiar el destino.
    let preview = use_async(move || {
        call(VcResetPreview {
            repo: path.get_value(),
            target: target.get(),
        })
    });
    // `use_async` conserva el último dato tras un error: el error manda.
    let resolved = move || {
        if preview.error.with(Option::is_some) || preview.loading.get() {
            None
        } else {
            preview.data.get()
        }
    };
    let branch = move || {
        resolved()
            .and_then(|p| p.branch)
            .unwrap_or_else(|| "HEAD".into())
    };
    let hard = move || kind.get() == ResetKindDto::Hard;
    let confirm_ok = move || {
        let p = resolved();
        can_confirm(kind.get(), p.as_ref(), &typed.get(), &branch())
    };

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let t = target.get_untracked();
        let k = kind.get_untracked();
        // Auditoría #414: el reset solo procede si HEAD sigue siendo el que mostró la vista previa.
        let expected_head = preview
            .data
            .get_untracked()
            .map(|p| p.head)
            .filter(|h| !h.is_empty());
        let hint_repo = repo.clone();
        spawn(async move {
            match call(Reset {
                repo,
                target: t.clone(),
                kind: k,
                expected_head,
            })
            .await
            {
                Ok(out) => {
                    store.success(
                        tf(
                            "wizard.reset_done",
                            &[("kind", kind_label(k).to_string()), ("target", t.clone())],
                        ),
                        Some(out.message),
                    );
                    if crate::format::offers_reflog_hint(crate::format::HistoryRewrite::Reset {
                        hard: k == ResetKindDto::Hard,
                    }) {
                        store.undo_hint(&hint_repo);
                    }
                    on_done.try_run(());
                    on_close.try_run(());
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

    // Destino resuelto (o el error) bajo el campo.
    let resolved_target = move || {
        if target.get().trim().is_empty() {
            return None;
        }
        if let Some(e) = preview.error.get() {
            return Some(view! { <Callout kind="danger">{e.message}</Callout> }.into_any());
        }
        Some(match resolved() {
            Some(p) => view! {
                <div class="recover-target reset-target">
                    <strong class="mono">{p.short_target.clone()}</strong>
                    <span class="grow ellipsis" title=p.target_summary.clone()>{p.target_summary.clone()}</span>
                </div>
            }
            .into_any(),
            None => view! { <div class="muted">{move || t("wizard.reset_resolving")}</div> }.into_any(),
        })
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
            {resolved_target}
            <div class="choice-list" role="radiogroup" aria-label=move || t("wizard.reset_kind")>
                {RESET_KINDS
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
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <ResetEffectsTable selected=kind />
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    // #279: commits que salen/entran y cambios que se pierden.
    let consequences = move |p: ResetPreviewDto| {
        let k = kind.get();
        let lost = lost_changes(k, &p).map(<[String]>::to_vec);
        let ResetPreviewDto {
            leaving,
            leaving_more,
            entering,
            entering_more,
            same_as_head,
            in_progress,
            ..
        } = p;
        let n_leaving = leaving.len();
        let n_entering = entering.len();
        let fate = match leaving_fate(k) {
            LeavingFate::Staged => t("wizard.reset_leaving_staged"),
            LeavingFate::Unstaged => t("wizard.reset_leaving_unstaged"),
            LeavingFate::Discarded => t("wizard.reset_leaving_discarded"),
        };
        view! {
            {in_progress.then(|| view! { <Callout kind="danger">{move || t("wizard.reset_in_progress")}</Callout> })}
            {same_as_head.then(|| view! { <Callout kind="info">{move || t("wizard.reset_same_as_head")}</Callout> })}
            {(!same_as_head).then(|| view! {
                <section class="recover-section" aria-labelledby="reset-leaving">
                    <h3 id="reset-leaving">{tp("wizard.reset_leaving_one", "wizard.reset_leaving_many", n_leaving)}</h3>
                    {if n_leaving == 0 {
                        view! { <p class="muted">{move || t("wizard.reset_leaving_none")}</p> }.into_any()
                    } else {
                        view! {
                            <p class="muted">{fate}</p>
                            {commit_list(leaving, leaving_more, "leaving")}
                        }
                        .into_any()
                    }}
                </section>
            })}
            {(n_entering > 0).then(|| view! {
                <section class="recover-section" aria-labelledby="reset-entering">
                    <h3 id="reset-entering">{tp("wizard.reset_entering_one", "wizard.reset_entering_many", n_entering)}</h3>
                    {commit_list(entering, entering_more, "returning")}
                </section>
            })}
            {lost.map(|lost| {
                let n = lost.len();
                view! {
                    <section class="recover-section" aria-labelledby="reset-lost">
                        {if n == 0 {
                            view! { <p id="reset-lost" class="muted">{move || t("wizard.reset_lost_none")}</p> }.into_any()
                        } else {
                            view! {
                                <h3 id="reset-lost">{tp("wizard.reset_lost_one", "wizard.reset_lost_many", n)}</h3>
                                <p class="muted">{move || t("wizard.reset_lost_hint")}</p>
                                <ul class="recover-dirty reset-lost mono">
                                    {lost.into_iter().map(|d| view! { <li>{d}</li> }).collect_view()}
                                </ul>
                            }
                            .into_any()
                        }}
                    </section>
                }
            })}
        }
        .into_any()
    };

    let second = move || {
        let p = resolved();
        let head = p
            .as_ref()
            .map(|p| p.head.get(..7).unwrap_or(&p.head).to_string())
            .unwrap_or_default();
        view! {
            <div class="row" style="align-items: baseline">
                <strong class="grow">
                    {kind_label(kind.get())} {move || t("wizard.reset_to")}
                    <span class="mono">
                        {p.as_ref().map_or_else(|| target.get(), target_label)}
                    </span>
                </strong>
                <span class="muted">{move || t("wizard.reset_current_branch")} {branch()}</span>
            </div>
            <ResetDiagram kind=kind.get() />
            <CommandPreview>{command}</CommandPreview>
            {match p {
                Some(p) => consequences(p),
                None => view! { <div class="muted">{move || t("wizard.reset_resolving")}</div> }.into_any(),
            }}
            <Callout kind="info">{move || tf("wizard.reset_reflog_hint", &[("head", head.clone())])}</Callout>
            {move || {
                hard().then(|| {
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
                })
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
                    target.get().trim().is_empty() || resolved().is_none()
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
                        t("wizard.reset_hard_do")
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
