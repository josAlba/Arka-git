//! F-06: rebase interactivo visual sin editor de git.
//!
//! La lista se puede reordenar arrastrando o con los botones subir/bajar; cada commit elige
//! pick/reword/squash/fixup/drop. El backend aplica el plan con una secuencia de cherry-picks.

use std::collections::HashMap;

use arka_contract::{
    BranchesDto, OperationOutcomeDto, Rebase, RebaseActionDto, RebaseCommitDto, RebasePlanStepDto,
    VcBranches, VcRebasePreview, VcStatus, VcValidateRebasePlan,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Wizard};
use crate::i18n::{t, tf, ts};
use crate::ipc::call;
use crate::store::{Store, ToastKind};
use crate::util::{spawn, use_async};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    hash: String,
    short: String,
    summary: String,
    author: String,
    message: String,
    action: RebaseActionDto,
}

fn action_label(a: RebaseActionDto) -> &'static str {
    match a {
        RebaseActionDto::Pick => "Pick",
        RebaseActionDto::Reword => "Reword",
        RebaseActionDto::Squash => "Squash",
        RebaseActionDto::Fixup => "Fixup",
        RebaseActionDto::Drop => "Drop",
    }
}

fn action_value(a: RebaseActionDto) -> &'static str {
    match a {
        RebaseActionDto::Pick => "pick",
        RebaseActionDto::Reword => "reword",
        RebaseActionDto::Squash => "squash",
        RebaseActionDto::Fixup => "fixup",
        RebaseActionDto::Drop => "drop",
    }
}

fn action_from_value(v: &str) -> RebaseActionDto {
    match v {
        "reword" => RebaseActionDto::Reword,
        "squash" => RebaseActionDto::Squash,
        "fixup" => RebaseActionDto::Fixup,
        "drop" => RebaseActionDto::Drop,
        _ => RebaseActionDto::Pick,
    }
}

fn from_commit(c: RebaseCommitDto) -> Row {
    Row {
        hash: c.hash,
        short: c.short_hash,
        summary: c.summary,
        author: c.author_name,
        message: c.message,
        action: RebaseActionDto::Pick,
    }
}

fn to_plan(rows: &[Row], messages: Option<&HashMap<String, String>>) -> Vec<RebasePlanStepDto> {
    rows.iter()
        .map(|r| RebasePlanStepDto {
            hash: r.hash.clone(),
            action: r.action,
            message: (r.action == RebaseActionDto::Reword)
                .then(|| {
                    messages
                        .and_then(|m| m.get(&r.hash).cloned())
                        .unwrap_or_else(|| r.message.clone())
                })
                .filter(|m| !m.trim().is_empty()),
        })
        .collect()
}

fn branch_options(branches: Option<BranchesDto>) -> Vec<(String, String)> {
    let Some(b) = branches else {
        return Vec::new();
    };
    b.local
        .into_iter()
        .map(|x| (x.short_name.clone(), x.short_name))
        .chain(b.remote.into_iter().map(|x| {
            (
                x.short_name.clone(),
                format!("{} {}", x.short_name, t("common.remote_tag")),
            )
        }))
        .collect()
}

fn move_row(rows: &mut Vec<Row>, from: usize, to: usize) {
    if from == to || from >= rows.len() || to >= rows.len() {
        return;
    }
    let row = rows.remove(from);
    rows.insert(to, row);
}

#[component]
pub fn RebaseWizard(
    repo: String,
    /// F-02.6: base precargada al soltar la rama actual sobre otra en el grafo.
    #[prop(optional)]
    upstream: Option<String>,
    /// #369: «Rebase interactivo…» al soltar una rama: con la base ya elegida, empieza en el plan.
    #[prop(optional)]
    interactive: bool,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let upstream = RwSignal::new(upstream.unwrap_or_default());
    let rows = RwSignal::new(Vec::<Row>::new());
    // Mensajes de reword en un signal aparte: escribir no reconstruye la lista ni pierde el foco.
    let drafts = RwSignal::new(HashMap::<String, String>::new());
    let loading = RwSignal::new(false);
    let load_error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let drag = RwSignal::new(None::<usize>);
    let over = RwSignal::new(None::<usize>);

    let branches = use_async(move || {
        call(VcBranches {
            repo: path.get_value(),
        })
    });
    let status = use_async(move || {
        call(VcStatus {
            repo: path.get_value(),
        })
    });
    Effect::new(move |_| {
        if !upstream.with_untracked(String::is_empty) {
            return;
        }
        if let Some(s) = status.data.get() {
            let value = s
                .upstream
                .clone()
                .or(s.branch.clone())
                .unwrap_or_else(|| "main".into());
            upstream.set(value);
        }
    });

    let validation = use_async(move || {
        let plan = to_plan(&rows.get(), None);
        async move { call(VcValidateRebasePlan { plan }).await }
    });

    let load = move || {
        let repo = path.get_value();
        let base = upstream.get_untracked();
        if base.is_empty() {
            return;
        }
        loading.set(true);
        load_error.set(None);
        rows.set(Vec::new());
        drafts.set(HashMap::new());
        spawn(async move {
            match call(VcRebasePreview {
                repo,
                upstream: base,
            })
            .await
            {
                Ok(preview) => {
                    let messages = preview
                        .commits
                        .iter()
                        .map(|c| (c.hash.clone(), c.message.clone()))
                        .collect::<HashMap<_, _>>();
                    drafts.try_set(messages);
                    rows.try_set(preview.commits.into_iter().map(from_commit).collect());
                }
                Err(e) => {
                    load_error.try_set(Some(e.message));
                }
            }
            loading.try_set(false);
        });
    };

    if interactive && !upstream.with_untracked(String::is_empty) {
        step.set(1);
        load();
    }

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let base = upstream.get_untracked();
        let plan = to_plan(&rows.get_untracked(), Some(&drafts.get_untracked()));
        let hint_repo = repo.clone();
        spawn(async move {
            match call(Rebase {
                repo,
                upstream: base.clone(),
                plan,
            })
            .await
            {
                Ok(out) => {
                    if crate::format::offers_reflog_hint(crate::format::HistoryRewrite::Rebase {
                        in_progress: out.in_progress,
                    }) {
                        store.undo_hint(&hint_repo);
                    }
                    finish(&store, out, &base, &on_done, &on_close)
                }
                Err(e) => store.report(&e, &t("wizard.rebase_failed")),
            }
            busy.try_set(false);
        });
    };

    let valid = move || {
        validation
            .data
            .with(|v| v.as_ref().is_some_and(|v| v.valid))
    };
    let validation_error = move || {
        validation
            .data
            .with(|v| v.as_ref().and_then(|v| v.error.clone()))
    };

    let total = move || {
        rows.with(|r| {
            r.iter()
                .filter(|x| x.action != RebaseActionDto::Drop)
                .count()
        })
    };

    let list = move || {
        if loading.get() {
            return view! {
                <div class="row muted"><span class="spinner"></span>{move || t("wizard.rebase_loading")}</div>
            }
            .into_any();
        }
        if let Some(e) = load_error.get() {
            return view! { <Callout kind="danger">{e}</Callout> }.into_any();
        }
        if rows.with(Vec::is_empty) {
            return view! {
                <Callout kind="info">
                    {move || t("wizard.rebase_none")}
                </Callout>
            }
            .into_any();
        }
        view! {
            <div class="rebase-list" role="list" aria-label=move || t("wizard.rebase_plan")>
                {move || {
                    let len = rows.with(Vec::len);
                    rows.get()
                        .into_iter()
                        .enumerate()
                        .map(|(i, row)| {
                            let is_drag = move || drag.get() == Some(i);
                            let is_over = move || over.get() == Some(i) && drag.get() != Some(i);
                            let action = row.action;
                            let row_class = move || {
                                let mut c = String::from("rebase-row");
                                if is_drag() {
                                    c.push_str(" dragging");
                                }
                                if is_over() {
                                    c.push_str(" drop-target");
                                }
                                if action == RebaseActionDto::Drop {
                                    c.push_str(" dropped");
                                }
                                c
                            };
                            let summary = row.summary.clone();
                            let short = row.short.clone();
                            let short_label = short.clone();
                            let short_action = short.clone();
                            let short_up = short.clone();
                            let short_down = short.clone();
                            let short_message = short_label.clone();
                            let hash = row.hash.clone();
                            let initial_message = row.message.clone();
                            let author = row.author.clone();
                            let reword = move || rows.with(|r| r[i].action == RebaseActionDto::Reword);
                            view! {
                                <div
                                    class=row_class
                                    role="listitem"
                                    tabindex="0"
                                    draggable="true"
                                    aria-label=format!("{short} {summary}")
                                    on:dragstart=move |_| drag.set(Some(i))
                                    on:dragover=move |e| {
                                        e.prevent_default();
                                        over.set(Some(i));
                                    }
                                    on:dragleave=move |_| {
                                        if over.get() == Some(i) {
                                            over.set(None);
                                        }
                                    }
                                    on:drop=move |e| {
                                        e.prevent_default();
                                        if let Some(from) = drag.get_untracked() {
                                            rows.update(|r| move_row(r, from, i));
                                        }
                                        drag.set(None);
                                        over.set(None);
                                    }
                                    on:dragend=move |_| {
                                        drag.set(None);
                                        over.set(None);
                                    }
                                >
                                    <span class="drag-handle" title=move || t("wizard.rebase_drag") aria-hidden="true">
                                        <crate::icons::Icon name="list" />
                                    </span>
                                    <span class="mono muted">{short.clone()}</span>
                                    <span class="grow rebase-summary">
                                        <span class="ellipsis">{summary.clone()}</span>
                                        <span class="muted rebase-author">{author.clone()}</span>
                                    </span>
                                    <select
                                        class="input rebase-action"
                                        aria-label=move || tf("wizard.rebase_action_aria", &[("short", short_action.clone())])
                                        on:change=move |e| {
                                            let value = action_from_value(&event_target_value(&e));
                                            rows.update(|r| {
                                                if let Some(row) = r.get_mut(i) {
                                                    row.action = value;
                                                }
                                            });
                                        }
                                    >
                                        {[RebaseActionDto::Pick, RebaseActionDto::Reword, RebaseActionDto::Squash, RebaseActionDto::Fixup, RebaseActionDto::Drop]
                                            .into_iter()
                                            .map(|a| {
                                                view! {
                                                    <option value=action_value(a) prop:selected=action == a>
                                                        {action_label(a)}
                                                    </option>
                                                }
                                            })
                                            .collect_view()}
                                    </select>
                                    <span class="rebase-move">
                                        <button
                                            type="button"
                                            class="btn ghost sm"
                                            aria-label=move || tf("wizard.rebase_up", &[("short", short_up.clone())])
                                            disabled=i == 0
                                            on:click=move |_| rows.update(|r| move_row(r, i, i.saturating_sub(1)))
                                        >
                                            <crate::icons::Icon name="arrow-up" />
                                        </button>
                                        <button
                                            type="button"
                                            class="btn ghost sm"
                                            aria-label=move || tf("wizard.rebase_down", &[("short", short_down.clone())])
                                            disabled=i + 1 == len
                                            on:click=move |_| rows.update(|r| move_row(r, i, (i + 1).min(len.saturating_sub(1))))
                                        >
                                            <crate::icons::Icon name="arrow-down" />
                                        </button>
                                    </span>
                                    {move || {
                                        reword()
                                            .then(|| {
                                                let hash_value = hash.clone();
                                                let hash_input = hash.clone();
                                                let initial = initial_message.clone();
                                                let short_label = short_message.clone();
                                                view! {
                                                    <textarea
                                                        class="textarea rebase-message"
                                                        aria-label=move || tf("wizard.rebase_message_aria", &[("short", short_label.clone())])
                                                        prop:value=move || {
                                                            let h = hash_value.clone();
                                                            drafts.with(|m| {
                                                                m.get(&h).cloned().unwrap_or_else(|| initial.clone())
                                                            })
                                                        }
                                                        on:input=move |e| {
                                                            let v = event_target_value(&e);
                                                            drafts.update(|m| {
                                                                m.insert(hash_input.clone(), v);
                                                            });
                                                        }
                                                    />
                                                }
                                            })
                                    }}
                                </div>
                            }
                        })
                        .collect_view()
                }}
            </div>
            <Callout kind="info">
                {move || t("wizard.rebase_help")}
            </Callout>
        }
        .into_any()
    };

    let base_view = move || {
        view! {
            <label class="field">
                <span>{move || t("wizard.rebase_on")}</span>
                <select
                    class="input"
                    aria-label=move || t("wizard.rebase_base")
                    on:change=move |e| upstream.set(event_target_value(&e))
                >
                    <option value="" prop:selected=move || upstream.get().is_empty()>
                        {move || t("wizard.choose_base")}
                    </option>
                    {move || {
                        branch_options(branches.data.get())
                            .into_iter()
                            .map(|(value, label)| {
                                let selected = upstream.get() == value;
                                view! {
                                    <option value=value prop:selected=selected>
                                        {label}
                                    </option>
                                }
                            })
                            .collect_view()
                    }}
                </select>
            </label>
            <Callout kind="info">
                {move || t("wizard.rebase_rewrite_hint")}
            </Callout>
            <CommandPreview>
                {move || {
                    let base = upstream.get();
                    format!("git rebase -i {}", if base.is_empty() { "<base>".to_string() } else { base })
                }}
            </CommandPreview>
        }
        .into_any()
    };

    let plan_view = move || {
        view! {
            <div class="row" style="align-items: baseline">
                <strong class="grow">
                    {move || t("wizard.rebase_apply")} {total()} {move || t("wizard.rebase_apply_suffix")}
                    <span class="mono">{move || upstream.get()}</span>
                </strong>
                <span class="muted text-sm">{move || t("wizard.rebase_order")}</span>
            </div>
            {list}
            {move || {
                (!rows.with(Vec::is_empty))
                    .then(validation_error)
                    .flatten()
                    .map(|e| view! { <Callout kind="danger">{e}</Callout> })
            }}
            <CommandPreview>
                {move || format!("git rebase -i {}", upstream.get())}
            </CommandPreview>
            <p class="muted text-sm" style="margin: 0">
                {move || t("wizard.rebase_reference")}
            </p>
        }
        .into_any()
    };

    let body = move || {
        if step.get() == 0 {
            base_view()
        } else {
            plan_view()
        }
    };

    view! {
        <Wizard
            title=move || t("wizard.rebase_title")
            steps=vec![ts("wizard.step_base"), ts("wizard.step_plan")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    step.set(1);
                    load();
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || {
                if step.get() == 0 {
                    upstream.get().is_empty()
                } else {
                    rows.with(Vec::is_empty) || !valid() || busy.get()
                }
            })
            next_label=Signal::derive(move || {
                Some(
                    if step.get() == 0 {
                        t("wizard.rebase_load_plan")
                    } else {
                        tf("wizard.rebase_run_count", &[("n", total().to_string())])
                    },
                )
            })
            busy=Signal::derive(move || busy.get())
        >
            {body}
        </Wizard>
    }
}

fn finish(
    store: &Store,
    out: OperationOutcomeDto,
    base: &str,
    on_done: &Callback<()>,
    on_close: &Callback<()>,
) {
    if out.in_progress {
        crate::notify::notify(*store, t("wizard.rebase_conflicts"), out.message.clone());
        store.toast(
            ToastKind::Error,
            t("wizard.rebase_conflicts"),
            Some(out.message),
        );
    } else {
        crate::notify::notify(
            *store,
            tf("wizard.rebase_done", &[("base", base.to_string())]),
            out.message.clone(),
        );
        store.success(
            tf("wizard.rebase_done", &[("base", base.to_string())]),
            Some(out.message),
        );
    }
    // Se llama al terminar la operación: el wizard puede no existir ya.
    on_done.try_run(());
    on_close.try_run(());
}
