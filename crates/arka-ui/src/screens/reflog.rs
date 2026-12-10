//! F-25 (#228): vista Reflog con métricas, filtros, buscador, línea de tiempo vertical, panel
//! de detalle, «Recuperar estado», caducidad y commits perdidos.

use arka_contract::{
    ChatAttachmentDto, ChatAttachmentKind, LostCommitDto, RefDiffDto, ReflogActionDto,
    ReflogEntryDto, ReflogExpiryDto, VcLostCommits, VcRefDiff, VcReflog, VcReflogExpiry,
};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::repo::NewBranchDialog;
use super::wizards::recover::RecoverStateWizard;
use super::wizards::undo::RestoreRefWizard;
use crate::components::diff_view::DiffView;
use crate::components::ui::{Callout, Dialog, Empty, ViewHeader};
use crate::i18n::{t, tf, tp};
use crate::icons::Icon;
use crate::ipc::call;
use crate::reflog_view::{
    ReflogFilter, chip_class, days_left, dot_class, filter_count, metrics, visible_entries,
};
use crate::store::Store;
use crate::util::{age_days, copy_to_clipboard, format_date, relative_time, spawn, use_async};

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

fn filter_label(filter: ReflogFilter) -> String {
    match filter {
        ReflogFilter::All => t("reflog.filter_all"),
        ReflogFilter::Commits => t("reflog.filter_commits"),
        ReflogFilter::MergePull => t("reflog.filter_merge_pull"),
        ReflogFilter::Reset => t("reflog.filter_reset"),
        ReflogFilter::Rebase => t("reflog.filter_rebase"),
        ReflogFilter::Checkout => t("reflog.filter_checkout"),
    }
}

#[derive(Clone)]
enum ReflogDialog {
    Restore(ReflogEntryDto),
    Recover(ReflogEntryDto),
    Branch(String),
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

/// Lleva el foco a la fila `index` de la línea de tiempo (navegación con flechas).
fn focus_row(index: usize) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
        return;
    };
    if let Ok(Some(el)) = doc.query_selector(&format!("[data-reflog-index=\"{index}\"]"))
        && let Ok(el) = el.dyn_into::<web_sys::HtmlElement>()
    {
        let _ = el.focus();
    }
}

#[component]
pub fn RepoReflogView(
    repo: String,
    /// Repositorio de la pestaña (para «Comparar» y el asistente cuando `repo` es un worktree).
    #[prop(optional)]
    request_repo: Option<String>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let tab = StoredValue::new(request_repo.unwrap_or_else(|| repo.clone()));
    let path = StoredValue::new(repo);
    let entries = use_async(move || {
        call(VcReflog {
            repo: path.get_value(),
            reference: None,
            limit: None,
        })
    });
    let expiry = use_async(move || {
        call(VcReflogExpiry {
            repo: path.get_value(),
        })
    });
    let dialog = RwSignal::new(None::<ReflogDialog>);
    let filter = RwSignal::new(ReflogFilter::All);
    let query = RwSignal::new(String::new());
    // Selector (`HEAD@{n}`) de la entrada abierta en el panel lateral.
    let selected = RwSignal::new(None::<String>);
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

    let list = move || entries.data.get().unwrap_or_default();
    let visible = Memo::new(move |_| {
        entries.data.with(|e: &Option<Vec<ReflogEntryDto>>| {
            e.as_deref()
                .map(|l| visible_entries(l, filter.get(), &query.get()))
                .unwrap_or_default()
        })
    });
    // Por defecto se abre el estado anterior (HEAD@{1}): es al que se suele querer volver.
    Effect::new(move |_| {
        entries.data.with(|e| {
            if let Some(l) = e.as_deref() {
                let keep = selected
                    .get_untracked()
                    .is_some_and(|s| l.iter().any(|x| x.selector == s));
                if !keep {
                    selected.set(l.get(1).or_else(|| l.first()).map(|x| x.selector.clone()));
                }
            }
        })
    });
    let current = move || {
        let sel = selected.get()?;
        entries.data.with(|e| {
            e.as_deref()?
                .iter()
                .position(|x| x.selector == sel)
                .map(|i| (i, e.as_deref().unwrap()[i].clone()))
        })
    };
    let head_hash = move || {
        entries
            .data
            .with(|e| e.as_deref().and_then(|l| l.first()).map(|x| x.hash.clone()))
    };

    let metrics_view = move || {
        let m = entries
            .data
            .with(|e| metrics(e.as_deref().unwrap_or_default()));
        view! {
            <div class="reflog-metrics" role="group" aria-label=move || t("reflog.metrics")>
                <div class="metric-card">
                    <span class="metric-label">{move || t("reflog.metric_movements")}</span>
                    <strong class="metric-value">{m.movements}</strong>
                    <span class="metric-hint muted">{move || t("reflog.metric_movements_hint")}</span>
                </div>
                <div class="metric-card">
                    <span class="metric-label">{move || t("reflog.metric_current")}</span>
                    <strong class="metric-value mono ok reflog-head-hash">
                        {m.head.clone().unwrap_or_else(|| "—".into())}
                    </strong>
                    <span class="metric-hint muted">{move || t("reflog.metric_current_hint")}</span>
                </div>
                <div class="metric-card">
                    <span class="metric-label">{move || t("reflog.metric_previous")}</span>
                    <strong class="metric-value">{m.previous_points}</strong>
                    <span class="metric-hint muted">{move || t("reflog.metric_previous_hint")}</span>
                </div>
            </div>
        }
    };

    let toolbar = move || {
        view! {
            <div class="reflog-toolbar">
                <div class="reflog-pills" role="group" aria-label=move || t("reflog.filters")>
                    {ReflogFilter::ALL
                        .into_iter()
                        .map(|f| {
                            let count = move || {
                                entries.data.with(|e| filter_count(e.as_deref().unwrap_or_default(), f))
                            };
                            view! {
                                <button
                                    type="button"
                                    class=move || if filter.get() == f { "pill reflog-pill active" } else { "pill reflog-pill" }
                                    aria-pressed=move || (filter.get() == f).to_string()
                                    on:click=move |_| filter.set(f)
                                >
                                    {move || filter_label(f)}
                                    <span class="pill-count">{count}</span>
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
                <label class="reflog-search">
                    <Icon name="search" />
                    <input
                        class="input"
                        type="search"
                        placeholder=move || t("reflog.search_placeholder")
                        aria-label=move || t("reflog.search")
                        prop:value=move || query.get()
                        on:input=move |e| query.set(event_target_value(&e))
                    />
                </label>
            </div>
        }
    };

    let timeline = move || {
        let all = list();
        if entries.data.with(Option::is_none) {
            return view! { <Empty title=move || t("reflog.loading") /> }.into_any();
        }
        if all.is_empty() {
            return view! { <Empty title=move || t("reflog.empty") icon="history" /> }.into_any();
        }
        let shown = visible.get();
        if shown.is_empty() {
            return view! { <Empty title=move || t("reflog.no_matches") icon="search" /> }
                .into_any();
        }
        let order = StoredValue::new(shown.clone());
        view! {
            <ol class="reflog-list reflog-timeline" aria-label=move || t("reflog.title")>
                {shown
                    .iter()
                    .enumerate()
                    .map(|(pos, &i)| {
                        let entry = all[i].clone();
                        let is_head = i == 0;
                        let sel = entry.selector.clone();
                        let sel_click = entry.selector.clone();
                        let row_label = tf(
                            "reflog.row_label",
                            &[
                                ("selector", entry.selector.clone()),
                                ("action", action_label(entry.action)),
                            ],
                        );
                        let sel = StoredValue::new(sel);
                        let is_selected = move || sel.with_value(|s| selected.get().as_deref() == Some(s.as_str()));
                        let move_to = move |delta: isize| {
                            let order = order.get_value();
                            let next = pos as isize + delta;
                            if next >= 0
                                && let Some(&target) = order.get(next as usize)
                            {
                                entries.data.with_untracked(|e| {
                                    if let Some(x) = e.as_deref().and_then(|l| l.get(target)) {
                                        selected.set(Some(x.selector.clone()));
                                    }
                                });
                                focus_row(target);
                            }
                        };
                        view! {
                            <li
                                class=move || if is_selected() { "reflog-row selected" } else { "reflog-row" }
                                aria-label=row_label
                            >
                                <span class=dot_class(entry.action) aria-hidden="true"></span>
                                <button
                                    type="button"
                                    class="reflog-entry"
                                    data-reflog-index=i.to_string()
                                    aria-pressed=move || is_selected().to_string()
                                    aria-controls="reflog-detail"
                                    on:click=move |_| selected.set(Some(sel_click.clone()))
                                    on:keydown=move |e| match e.key().as_str() {
                                        "ArrowDown" => {
                                            e.prevent_default();
                                            move_to(1);
                                        }
                                        "ArrowUp" => {
                                            e.prevent_default();
                                            move_to(-1);
                                        }
                                        _ => {}
                                    }
                                >
                                    <span class="reflog-line1">
                                        <span class="reflog-hash mono" title=entry.hash.clone()>{entry.short_hash.clone()}</span>
                                        <span class=chip_class(entry.action)>{action_label(entry.action)}</span>
                                        {is_head.then(|| view! { <span class="badge ok reflog-head-badge">{move || t("reflog.head_badge")}</span> })}
                                        <span class="grow"></span>
                                        <span class="reflog-date muted" title=entry.date.clone()>{relative_time(&entry.date)}</span>
                                    </span>
                                    <span class="reflog-message ellipsis" title=entry.message.clone()>{entry.message.clone()}</span>
                                    <span class="reflog-selector mono muted">{entry.selector.clone()}</span>
                                </button>
                            </li>
                        }
                    })
                    .collect_view()}
            </ol>
        }
        .into_any()
    };

    let detail = move || {
        let Some((index, entry)) = current() else {
            return view! {
                <aside id="reflog-detail" class="reflog-detail empty">
                    <Empty title=move || t("reflog.detail_empty") icon="history" />
                </aside>
            }
            .into_any();
        };
        let is_head = index == 0 || head_hash().as_deref() == Some(entry.hash.as_str());
        let ex = expiry.data.get();
        let expiry_text = ex.as_ref().map(|ex: &ReflogExpiryDto| {
            if ex.reachable.never {
                t("reflog.expiry_never_entry")
            } else {
                match days_left(age_days(&entry.date), &ex.reachable) {
                    Some(0) => t("reflog.expiry_soon"),
                    Some(n) => tp("reflog.expiry_in_one", "reflog.expiry_in_many", n as usize),
                    None => t("reflog.expiry_unknown"),
                }
            }
        });
        let compare_hash = entry.hash.clone();
        let branch_hash = entry.hash.clone();
        let recover_entry = entry.clone();
        let restore_entry = entry.clone();
        let diff = (entry.hash.clone(), entry.selector.clone());
        let copy = entry.hash.clone();
        let ask_hash = entry.hash.clone();
        view! {
            <aside id="reflog-detail" class="reflog-detail" aria-labelledby="reflog-detail-title">
                <div class="reflog-detail-head">
                    <span class=dot_class(entry.action) aria-hidden="true"></span>
                    <span class="reflog-detail-op">{action_label(entry.action)}</span>
                    {is_head.then(|| view! { <span class="badge ok reflog-head-badge">{move || t("reflog.head_badge")}</span> })}
                </div>
                <h3 id="reflog-detail-title" class="reflog-detail-title">{entry.message.clone()}</h3>
                <dl class="reflog-facts">
                    <dt>{move || t("reflog.detail_ref")}</dt>
                    <dd class="mono reflog-detail-ref">{entry.selector.clone()}</dd>
                    <dt>{move || t("reflog.detail_commit")}</dt>
                    <dd class="mono">
                        <span title=entry.hash.clone()>{entry.short_hash.clone()}</span>
                        <button
                            class="btn ghost sm"
                            title=move || t("reflog.copy_hash")
                            aria-label=move || t("reflog.copy_hash")
                            on:click=move |_| copy_hash(copy.clone())
                        >
                            <Icon name="copy" />
                        </button>
                    </dd>
                    <dt>{move || t("reflog.detail_operation")}</dt>
                    <dd>{action_label(entry.action)}</dd>
                    <dt>{move || t("reflog.detail_date")}</dt>
                    <dd title=entry.date.clone()>
                        {relative_time(&entry.date)}
                        <span class="muted">{format!(" · {}", format_date(&entry.date))}</span>
                    </dd>
                    {expiry_text.map(|text| view! {
                        <dt>{move || t("reflog.detail_expiry")}</dt>
                        <dd class="reflog-detail-expiry">{text}</dd>
                    })}
                </dl>
                <div class="reflog-detail-actions">
                    <button
                        class="btn reflog-compare"
                        on:click=move |_| store.request_compare(&tab.get_value(), Some(compare_hash.clone()), Some("HEAD".into()))
                    >
                        <Icon name="swap" />
                        {move || format!(" {}", t("reflog.compare_head"))}
                    </button>
                    <button
                        class="btn reflog-branch-here"
                        on:click=move |_| dialog.set(Some(ReflogDialog::Branch(branch_hash.clone())))
                    >
                        <Icon name="branch" />
                        {move || format!(" {}", t("reflog.create_branch"))}
                    </button>
                    <button
                        class="btn primary reflog-recover-here"
                        disabled=is_head
                        title=move || if is_head { t("reflog.recover_is_head") } else { String::new() }
                        on:click=move |_| dialog.set(Some(ReflogDialog::Recover(recover_entry.clone())))
                    >
                        <Icon name="rotate-ccw" />
                        {move || format!(" {}", t("reflog.recover_here"))}
                    </button>
                </div>
                <div class="reflog-detail-more">
                    <button
                        class="btn ghost sm"
                        on:click=move |_| {
                            dialog.set(Some(ReflogDialog::Diff {
                                target: diff.0.clone(),
                                label: diff.1.clone(),
                                own: false,
                            }))
                        }
                    >
                        <Icon name="eye" />
                        {move || format!(" {}", t("reflog.view_diff"))}
                    </button>
                    <button
                        class="btn ghost sm"
                        disabled=is_head
                        on:click=move |_| dialog.set(Some(ReflogDialog::Restore(restore_entry.clone())))
                    >
                        <Icon name="history" />
                        {move || format!(" {}", t("reflog.restore"))}
                    </button>
                </div>
                <div class="reflog-ai">
                    <Icon name="sparkle" />
                    <div class="grow">
                        <strong>{move || t("reflog.ai_title")}</strong>
                        <p class="muted">{move || t("reflog.ai_hint")}</p>
                    </div>
                    <button
                        class="btn sm reflog-ask"
                        on:click=move |_| {
                            store.attach_to_assistant(
                                &path.get_value(),
                                &tab.get_value(),
                                ChatAttachmentDto {
                                    kind: ChatAttachmentKind::Commit,
                                    reference: Some(ask_hash.clone()),
                                },
                            );
                        }
                    >
                        {move || t("reflog.ai_ask")}
                    </button>
                </div>
            </aside>
        }
        .into_any()
    };

    let expiry_section = move || {
        expiry.data.get().map(|ex| {
            let rule_text = |r: &arka_contract::ReflogExpiryRuleDto| {
                if r.never {
                    t("reflog.expiry_never")
                } else {
                    match r.days {
                        Some(d) => tp("reflog.expiry_days_one", "reflog.expiry_days_many", d as usize),
                        None => r.value.clone(),
                    }
                }
            };
            let reachable = rule_text(&ex.reachable);
            let unreachable = rule_text(&ex.unreachable);
            let default = ex.reachable.is_default && ex.unreachable.is_default;
            view! {
                <section class="reflog-expiry" aria-labelledby="reflog-expiry-title">
                    <Icon name="clock" />
                    <div class="grow">
                        <h3 id="reflog-expiry-title" class="reflog-subtitle">{move || t("reflog.expiry_title")}</h3>
                        <p class="muted">
                            {tf("reflog.expiry_text", &[("reachable", reachable), ("unreachable", unreachable)])}
                            " "
                            {if default { t("reflog.expiry_default") } else { t("reflog.expiry_configured") }}
                        </p>
                    </div>
                    <button class="btn ghost sm" on:click=move |_| store.open_settings("advanced")>
                        {move || t("reflog.expiry_settings")}
                    </button>
                </section>
            }
        })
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
                                    <span class="reflog-dot lost" aria-hidden="true"></span>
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

    let recover_selected = move |_| {
        if let Some((_, e)) = current() {
            dialog.set(Some(ReflogDialog::Recover(e)));
        }
    };
    let can_recover = move || {
        current().is_some_and(|(i, e)| i != 0 && head_hash().as_deref() != Some(e.hash.as_str()))
    };

    view! {
        <div class="reflog-view">
            <ViewHeader
                title=move || t("reflog.title")
                description=Signal::derive(move || Some(t("reflog.subtitle")))
                icon="history"
                class="reflog-head"
            >
                <button
                    class="btn reflog-refresh"
                    on:click=move |_| {
                        entries.reload();
                        expiry.reload();
                    }
                    aria-label=move || t("common.refresh")
                >
                    <Icon name="refresh" />
                    {move || t("common.refresh")}
                </button>
                <button
                    class="btn primary reflog-recover"
                    disabled=move || !can_recover()
                    title=move || t("reflog.recover_hint")
                    on:click=recover_selected
                >
                    <Icon name="rotate-ccw" />
                    {move || format!(" {}", t("reflog.recover"))}
                </button>
            </ViewHeader>
            {metrics_view}
            {toolbar}
            <div class="reflog-body">
                <div class="reflog-timeline-wrap">{timeline}</div>
                {detail}
            </div>
            {expiry_section}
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
                        ReflogDialog::Recover(entry) => view! {
                            <RecoverStateWizard
                                repo=path.get_value()
                                entry=entry
                                on_close=close
                                on_done=done
                            />
                        }
                        .into_any(),
                        ReflogDialog::Branch(hash) => view! {
                            <NewBranchDialog repo=path.get_value() from=hash keep_head=true on_close=close on_done=done />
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
