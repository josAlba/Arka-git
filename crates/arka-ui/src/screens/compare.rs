//! F-30: vista «Comparar» dos ramas, tags o commits.
//!
//! Reutiliza el árbol de archivos (`FilesToolbar`/`FilesPanel`) y el visor de diff (`DiffView`)
//! del detalle de commit, el wizard de PR (F-13.3) y los de merge/rebase (F-06).

use std::collections::HashSet;

use arka_contract::{
    ChatAttachmentDto, ChatAttachmentKind, CompareCommitDto, GhStatus, RefsComparisonDto,
    VcBranches, VcCompareFileDiff, VcCompareRefs, VcTags,
};
use leptos::prelude::*;

use super::github::CreatePullRequestWizard;
use super::wizards::merge::MergeWizard;
use super::wizards::rebase::RebaseWizard;
use crate::binary_diff::compare_sides;
use crate::compare::{
    assistant_reference, authors, decode_recent, default_base, default_compared, encode_recent,
    filter_commits, filter_files, merge_preset, pr_branches, push_recent, ref_suggestions,
    state_class, state_label,
};
use crate::components::blob_viewer::BlobSides;
use crate::components::changed_files::{FilesPanel, FilesToolbar};
use crate::components::diff_view::DiffView;
use crate::components::improvements_panel::ImprovementsDialog;
use crate::components::ui::{Callout, Empty, ViewHeader};
use crate::file_tree::commit_tree_files;
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::{RepoView, Store};
use crate::util::{relative_time, spawn, use_async, use_async_keyed};

const RECENT_PREFIX: &str = "arka.compare.recent:";

fn load_recent(repo: &str) -> Vec<(String, String)> {
    web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(&format!("{RECENT_PREFIX}{repo}")).ok().flatten())
        .map(|raw| decode_recent(&raw))
        .unwrap_or_default()
}

fn save_recent(repo: &str, list: &[(String, String)]) {
    if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(&format!("{RECENT_PREFIX}{repo}"), &encode_recent(list));
    }
}

#[derive(Clone)]
enum CompareDialog {
    Merge,
    Rebase,
    PullRequest(String, String),
}

/// Lista de commits exclusivos de un lado; un clic abre el detalle en el Historial.
fn commit_list(
    title: String,
    side: &'static str,
    commits: Vec<CompareCommitDto>,
    total: u32,
    on_open: Callback<String>,
) -> impl IntoView {
    let count = commits.len();
    let aria = title.clone();
    view! {
        <section class=format!("compare-side {side}") aria-label=aria>
            <h3 class="compare-side-title">
                <span class="grow ellipsis">{title}</span>
                <span class="sec-count" title=move || tf("compare.shown_of", &[("n", count.to_string()), ("total", total.to_string())])>
                    {count}
                </span>
            </h3>
            {if commits.is_empty() {
                view! { <p class="muted compare-side-empty">{move || t("compare.no_commits")}</p> }.into_any()
            } else {
                view! {
                    <ul class="compare-commits">
                        {commits
                            .into_iter()
                            .map(|c| {
                                let hash = c.hash.clone();
                                let label = tf("compare.open_commit", &[("hash", c.short_hash.clone())]);
                                view! {
                                    <li>
                                        <button
                                            class="compare-commit"
                                            type="button"
                                            title=label.clone()
                                            aria-label=label
                                            on:click=move |_| on_open.run(hash.clone())
                                        >
                                            <span class="compare-commit-hash mono">{c.short_hash.clone()}</span>
                                            <span class="compare-commit-summary grow ellipsis" title=c.summary.clone()>{c.summary.clone()}</span>
                                            <span class="compare-commit-author ellipsis" title=c.author_email.clone()>{c.author_name.clone()}</span>
                                            <span class="compare-commit-date muted" title=c.date.clone()>{relative_time(&c.date)}</span>
                                        </button>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                    .into_any()
            }}
        </section>
    }
}

#[component]
pub fn CompareView(
    repo: String,
    /// Pestaña del repositorio (para cambiar de vista y abrir el asistente).
    request_repo: String,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let tab = StoredValue::new(request_repo);
    let base = RwSignal::new(String::new());
    let compared = RwSignal::new(String::new());
    let result = RwSignal::new(None::<RefsComparisonDto>);
    let error = RwSignal::new(None::<String>);
    let loading = RwSignal::new(false);
    let recent = RwSignal::new(load_recent(&path.get_value()));
    let seq = StoredValue::new(0u64);
    // Filtros: la ruta la comparten el árbol de archivos y las listas de commits.
    let path_filter = RwSignal::new(String::new());
    let author = RwSignal::new(String::new());
    let both_sides = RwSignal::new(false);
    let collapsed = RwSignal::new(HashSet::<String>::new());
    let selected = RwSignal::new(None::<String>);
    let dialog = RwSignal::new(None::<CompareDialog>);
    // F-41: mejoras con IA de la comparación (base…comparada).
    let improving = RwSignal::new(false);

    let branches = use_async(move || {
        call(VcBranches {
            repo: path.get_value(),
        })
    });
    let tags = use_async(move || {
        call(VcTags {
            repo: path.get_value(),
        })
    });
    let gh = use_async(|| call(GhStatus));
    let gh_ready = move || {
        gh.data
            .with(|s| s.as_ref().is_some_and(|s| s.installed && s.authenticated))
    };
    let suggestions = Memo::new(move |_| {
        branches.data.with(|b| {
            tags.data
                .with(|tags| ref_suggestions(b.as_ref(), tags.as_deref().unwrap_or_default()))
        })
    });

    let run = Callback::new(move |()| {
        let b = base.get_untracked().trim().to_string();
        let c = compared.get_untracked().trim().to_string();
        if b.is_empty() || c.is_empty() {
            error.set(Some(t("compare.refs_required")));
            return;
        }
        let id = seq.with_value(|n| n + 1);
        seq.set_value(id);
        loading.set(true);
        error.set(None);
        selected.set(None);
        let repo = path.get_value();
        spawn(async move {
            let r = call(VcCompareRefs {
                repo: repo.clone(),
                base: b.clone(),
                compared: c.clone(),
            })
            .await;
            if seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            loading.try_set(false);
            match r {
                Ok(dto) => {
                    // El autor elegido puede no existir en la nueva comparación.
                    if !authors(&dto).contains(&author.try_get_untracked().unwrap_or_default()) {
                        author.try_set(String::new());
                    }
                    result.try_set(Some(dto));
                    let Some(list) = recent.try_with_untracked(|r| push_recent(r, &b, &c)) else {
                        return;
                    };
                    save_recent(&repo, &list);
                    recent.try_set(list);
                }
                Err(e) => {
                    result.try_set(None);
                    error.try_set(Some(e.message));
                }
            }
        });
    });

    // Petición de la barra lateral o la paleta; si no hay, la rama actual contra main.
    let request = store.compare_request(&tab.get_value());
    Effect::new(move |_| {
        let Some(data) = branches.data.get() else {
            return;
        };
        let pending = request.get();
        if pending.is_some() {
            request.set(None);
        }
        let pending = pending.unwrap_or_default();
        let from_request = pending.base.is_some() || pending.compared.is_some();
        if !from_request && !base.get_untracked().is_empty() {
            return;
        }
        let mut b = pending
            .base
            .or_else(|| default_base(&data))
            .unwrap_or_default();
        let c = pending
            .compared
            .or_else(|| default_compared(&data, &b))
            .unwrap_or_default();
        // «Comparar con…» sobre la propia rama base: se compara con la actual u otra.
        if b == c
            && let Some(other) = default_compared(&data, &c)
        {
            b = other;
        }
        base.set(b);
        compared.set(c);
        if !base.get_untracked().is_empty()
            && !compared.get_untracked().is_empty()
            && base.get_untracked() != compared.get_untracked()
        {
            run.run(());
        }
    });

    let author_filter = move || {
        let a = author.get();
        (!a.is_empty()).then_some(a)
    };
    let files = Signal::derive(move || {
        result.with(|r| {
            r.as_ref()
                .map(|dto| {
                    commit_tree_files(&filter_files(
                        dto,
                        author_filter().as_deref(),
                        both_sides.get(),
                    ))
                })
                .unwrap_or_default()
        })
    });
    let diff = use_async_keyed(
        move || selected.get(),
        move |file| {
            let current = result.with_untracked(|r| {
                r.as_ref()
                    .map(|d| (d.base_hash.clone(), d.compared_hash.clone()))
            });
            async move {
                match (file, current) {
                    (Some(file), Some((b, c))) => call(VcCompareFileDiff {
                        repo: path.get_value(),
                        base: b,
                        compared: c,
                        path: file,
                    })
                    .await
                    .map(Some),
                    _ => Ok(None),
                }
            }
        },
    );

    let open_commit = Callback::new(move |hash: String| {
        store.set_view(&tab.get_value(), RepoView::Graph);
        store.reveal_commit(&path.get_value(), hash);
    });
    let swap = move |_| {
        let b = base.get_untracked();
        base.set(compared.get_untracked());
        compared.set(b);
        if result.with_untracked(Option::is_some) {
            run.run(());
        }
    };
    let ask_assistant = move |_| {
        if let Some(dto) = result.get_untracked() {
            store.attach_to_assistant(
                &path.get_value(),
                &tab.get_value(),
                ChatAttachmentDto {
                    kind: ChatAttachmentKind::Branch,
                    reference: Some(assistant_reference(&dto)),
                },
            );
        }
    };
    let pr_target = move || {
        result.with(|r| {
            branches.data.with(|b| match (r, b) {
                (Some(dto), Some(b)) => pr_branches(dto, b),
                _ => None,
            })
        })
    };
    let done = Callback::new(move |()| {
        on_changed.run(());
        run.run(());
    });
    let datalist_id = "compare-refs";

    let invalidate = move || {
        seq.update_value(|n| *n += 1);
        result.set(None);
        loading.set(false);
        error.set(None);
    };
    let picker = move |label: fn() -> String, class: &'static str, value: RwSignal<String>| {
        view! {
            <div class=format!("compare-picker {class}")>
                <div class="ref-heading">
                    <Icon name="branch" />
                <span class="compare-picker-label">{label}</span>
                    {move || result.with(|r|r.as_ref().map(|d|{
                        let n=if class=="compare-base"{d.behind}else{d.ahead};
                        view!{<span class="ref-count">{crate::i18n::tp("visual.single","visual.unique",n as usize)}</span>}
                    }))}
                </div>
                <div class="ref-field">
                <input
                    class="input mono"
                    title=move || value.get()
                    type="text"
                    list=datalist_id
                    autocomplete="off"
                    spellcheck="false"
                    placeholder=move || t("compare.ref_placeholder")
                    aria-label=label
                    prop:value=move || value.get()
                    on:input=move |e| {
                        value.set(event_target_value(&e));
                        invalidate();
                    }
                />
                <select class="select ref-select" aria-label=move ||format!("{} · {}",t("visual.refs"),label())
                    on:change=move |e|{
                        let name=event_target_value(&e);
                        if !name.is_empty(){value.set(name);invalidate();}
                        event_target::<web_sys::HtmlSelectElement>(&e).set_selected_index(0);
                    }>
                    <option value="">{move ||t("visual.refs")}</option>
                    {move ||suggestions.get().into_iter().map(|name|view!{<option value=name.clone()>{name.clone()}</option>}).collect_view()}
                </select>
                </div>
            </div>
        }
    };

    view! {
        <div class="compare-view">
            <ViewHeader
                title=move || t("compare.title")
                description=Signal::derive(move || Some(t("compare.subtitle")))
                icon="swap"
                class="compare-head"
            />
                <form
                    class="compare-pickers"
                    on:submit=move |e| {
                        e.prevent_default();
                        run.run(());
                    }
                >
                    {picker(|| t("compare.base"), "compare-base", base)}
                    <button
                        class="btn ghost compare-swap"
                        type="button"
                        title=move || t("compare.swap")
                        aria-label=move || t("compare.swap")
                        on:click=swap
                    >
                        <Icon name="swap" />
                    </button>
                    {picker(|| t("compare.compared"), "compare-compared", compared)}
                    <button class="btn primary compare-run" type="submit" disabled=move || loading.get()>
                        <Icon name="search" />
                        {move || format!(" {}", t("compare.run"))}
                    </button>
                </form>

            <datalist id=datalist_id>
                {move || {
                    suggestions
                        .get()
                        .into_iter()
                        .map(|name| view! { <option value=name></option> })
                        .collect_view()
                }}
            </datalist>
            <Show when=move || recent.with(|r| !r.is_empty())>
                <div class="compare-recent" role="group" aria-label=move || t("compare.recent")>
                    <span class="muted compare-recent-label">
                        <Icon name="clock" />
                        {move || format!(" {}", t("compare.recent"))}
                    </span>
                    {move || {
                        recent
                            .get()
                            .into_iter()
                            .map(|(b, c)| {
                                let label = format!("{b} ↔ {c}");
                                view! {
                                    <button
                                        class="chip compare-recent-item mono"
                                        type="button"
                                        on:click=move |_| {
                                            base.set(b.clone());
                                            compared.set(c.clone());
                                            run.run(());
                                        }
                                    >
                                        {label}
                                    </button>
                                }
                            })
                            .collect_view()
                    }}
                </div>
            </Show>

            {move || error.get().map(|message| view! { <Callout kind="danger">{message}</Callout> })}

            {move || {
                if loading.get() && result.with(Option::is_none) {
                    return view! { <Empty title=move || t("compare.loading") /> }.into_any();
                }
                let Some(dto) = result.get() else {
                    return view! { <Empty title=move || t("compare.empty") icon="swap" /> }.into_any();
                };
                let state = dto.state;
                let preset = merge_preset(&dto);
                let merge_label = match preset.as_ref().map(|p| p.2) {
                    Some(arka_contract::MergeStrategyDto::FfOnly) => t("compare.merge_ff"),
                    _ => t("compare.merge"),
                };
                let merge_base = dto.merge_base.clone();
                let truncated = dto.truncated;
                let identical = state == arka_contract::CompareStateDto::Identical;
                view! {
                    <div class="compare-summary" aria-live="polite">
                        <span class=format!("compare-state {}", state_class(state))>{state_label(state)}</span>
                        <span class="compare-counts">
                            <span class="badge up" title=move || t("compare.ahead_hint")>"↑" {dto.ahead}</span>
                            <span class="badge down" title=move || t("compare.behind_hint")>"↓" {dto.behind}</span>
                        </span>
                        <span class="compare-merge-base">
                            <span class="muted">{move || t("compare.merge_base")} " "</span>
                            {match merge_base {
                                Some(hash) => {
                                    let short = hash.chars().take(7).collect::<String>();
                                    let open = hash.clone();
                                    view! {
                                        <button
                                            class="link mono"
                                            type="button"
                                            title=hash
                                            on:click=move |_| open_commit.run(open.clone())
                                        >
                                            {short}
                                        </button>
                                    }
                                        .into_any()
                                }
                                None => view! { <span class="muted">{move || t("compare.no_merge_base")}</span> }.into_any(),
                            }}
                        </span>
                        <span class="grow"></span>
                        <div class="compare-actions" role="toolbar" aria-label=move || t("compare.actions")>
                            <Show when=move || gh_ready() && pr_target().is_some()>
                                <button
                                    class="btn sm compare-pr"
                                    type="button"
                                    on:click=move |_| {
                                        if let Some((b, h)) = pr_target() {
                                            dialog.set(Some(CompareDialog::PullRequest(b, h)));
                                        }
                                    }
                                >
                                    <Icon name="pull-request" />
                                    {move || format!(" {}", t("compare.create_pr"))}
                                </button>
                            </Show>
                            <button class="btn ai sm compare-assistant" type="button" disabled=identical on:click=ask_assistant>
                                <Icon name="sparkle" />
                                {move || format!(" {}", t("compare.ask_assistant"))}
                            </button>
                            <button
                                class="btn sm compare-improve"
                                type="button"
                                disabled=identical
                                on:click=move |_| improving.set(true)
                            >
                                <Icon name="lightbulb" />
                                {move || format!(" {}", t("improve.open"))}
                            </button>
                            {preset
                                .is_some()
                                .then(|| {
                                    view! {
                                        <button
                                            class="btn sm compare-merge"
                                            type="button"
                                            on:click=move |_| dialog.set(Some(CompareDialog::Merge))
                                        >
                                            <Icon name="swap" />
                                            {format!(" {merge_label}")}
                                        </button>
                                    }
                                })}
                            <button
                                class="btn sm compare-rebase"
                                type="button"
                                disabled=identical
                                on:click=move |_| dialog.set(Some(CompareDialog::Rebase))
                            >
                                <Icon name="list" />
                                {move || format!(" {}", t("compare.rebase"))}
                            </button>
                        </div>
                    </div>
                    {truncated.then(|| view! { <Callout kind="warn">{move || t("compare.truncated")}</Callout> })}
                }
                    .into_any()
            }}

            <Show when=move || result.with(Option::is_some)>
                <div class="compare-filters" role="group" aria-label=move || t("compare.filters")>
                    <label class="compare-filter">
                        <span class="muted"><Icon name="user" /></span>
                        <select
                            class="select compare-author"
                            aria-label=move || t("compare.author")
                            prop:value=move || author.get()
                            on:change=move |e| author.set(event_target_value(&e))
                        >
                            <option value="">{move || t("compare.all_authors")}</option>
                            {move || {
                                result
                                    .with(|r| r.as_ref().map(authors).unwrap_or_default())
                                    .into_iter()
                                    .map(|a| view! { <option value=a.clone()>{a.clone()}</option> })
                                    .collect_view()
                            }}
                        </select>
                    </label>
                    <label class="compare-filter compare-both">
                        <input
                            type="checkbox"
                            prop:checked=move || both_sides.get()
                            on:change=move |e| both_sides.set(event_target_checked(&e))
                        />
                        <span>{move || t("compare.both_sides")}</span>
                    </label>
                </div>
                <div class="compare-body">
                    <div class="compare-columns">
                        {move || {
                            result
                                .get()
                                .map(|dto| {
                                    let query = path_filter.get();
                                    let who = author_filter();
                                    let ahead = filter_commits(&dto.ahead_commits, &query, who.as_deref());
                                    let behind = filter_commits(&dto.behind_commits, &query, who.as_deref());
                                    view! {
                                        {commit_list(
                                            tf("compare.only_in", &[("ref", dto.compared.clone())]),
                                            "ahead",
                                            ahead,
                                            dto.ahead,
                                            open_commit,
                                        )}
                                        {commit_list(
                                            tf("compare.only_in", &[("ref", dto.base.clone())]),
                                            "behind",
                                            behind,
                                            dto.behind,
                                            open_commit,
                                        )}
                                    }
                                })
                        }}
                    </div>
                    <section class="compare-files commit-files" aria-label=move || t("compare.files")>
                        <h3 class="compare-side-title">
                            <span class="grow">{move || t("compare.files")}</span>
                            <span class="sec-count">{move || files.with(Vec::len)}</span>
                        </h3>
                        <FilesToolbar files=files filter=path_filter collapsed=collapsed />
                        <FilesPanel
                            files=files
                            filter=Signal::derive(move || path_filter.get())
                            collapsed=collapsed
                            selected=Signal::derive(move || selected.get())
                            on_open=Callback::new(move |p: String| selected.set(Some(p)))
                            id="compare-files"
                            empty_label=t("compare.no_files")
                        />
                    </section>
                    <section class="compare-diff" aria-label=move || t("compare.diff")>
                        <DiffView
                            diff=Signal::derive(move || diff.data.get().flatten())
                            loading=Signal::derive(move || diff.loading.get() && selected.with(Option::is_some))
                            blobs=Signal::derive(move || {
                                result
                                    .with(|r| {
                                        r.as_ref()
                                            .map(|d| {
                                                compare_sides(&d.base_hash, &d.compared_hash, d.merge_base.as_deref())
                                            })
                                    })
                                    .map(|(old, new)| BlobSides { repo: path.get_value(), old, new })
                            })
                        />
                    </section>
                </div>
            </Show>

            {move || {
                let close = Callback::new(move |()| dialog.set(None));
                let dto = result.get_untracked();
                dialog
                    .get()
                    .and_then(|d| match d {
                        CompareDialog::Merge => {
                            let (source, target, strategy) = dto.as_ref().and_then(merge_preset)?;
                            Some(
                                view! {
                                    <MergeWizard
                                        repo=path.get_value()
                                        source=source
                                        target=target
                                        strategy=strategy
                                        on_close=close
                                        on_done=done
                                    />
                                }
                                    .into_any(),
                            )
                        }
                        CompareDialog::Rebase => {
                            let upstream = dto.as_ref()?.base.clone();
                            Some(
                                view! {
                                    <RebaseWizard
                                        repo=path.get_value()
                                        upstream=upstream
                                        on_close=close
                                        on_done=done
                                    />
                                }
                                    .into_any(),
                            )
                        }
                        CompareDialog::PullRequest(b, h) => Some(
                            view! {
                                <CreatePullRequestWizard
                                    repo=path.get_value()
                                    branches=Signal::derive(move || branches.data.get())
                                    initial_base=b
                                    initial_head=h
                                    on_close=close
                                    on_done=Callback::new(move |()| dialog.set(None))
                                />
                            }
                                .into_any(),
                        ),
                    })
            }}
            {move || {
                if !improving.get() {
                    return None;
                }
                let dto = result.get_untracked()?;
                let label = format!("{}…{}", dto.base, dto.compared);
                Some(view! {
                    <ImprovementsDialog
                        repo=path.get_value()
                        target=arka_contract::ImprovementTargetDto::Range(arka_contract::ReviewTargetDto {
                            base: dto.base,
                            head: dto.compared,
                            pr: None,
                        })
                        label=label
                        on_close=move |()| improving.set(false)
                    />
                })
            }}
        </div>
    }
}
