use std::collections::{HashMap, HashSet};

use crate::branch_reveal::{RevealMiss, RevealStep, reveal_miss, reveal_step, should_arm_reveal};
use arka_contract::{
    Checkout, CommitDetailDto, Discard, ErrorDto, ExplainCommit, FilterChipDto, FilterKey,
    GRAPH_SCALE_MAX, GRAPH_SCALE_MIN, GetSettings, GraphAuthorModeDto, GraphColumnsDto,
    GraphRowDto, HistoryFilterDto, MergeStrategyDto, MergesFilter, RefKind, SettingsPatch,
    SignatureDto, StashDto, StatusDto, Unstage, UpdateSettings, VcAuthors, VcBranches,
    VcCommitDetail, VcCommitFileDiff, VcCommitSignatures, VcHistory,
};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::branch_checkout::{checkout_targets, discard_plan};
use crate::branch_drop::{DragRef, DropOp, DropTarget, drop_options};
use crate::branch_pair::BranchRef;
use crate::branch_tree::local_branch_colors;
use crate::components::archive_wizard::ArchiveWizard;
use crate::components::changed_files::{CommitFilesPanel, WipPanel};
use crate::components::commit_graph::{CommitGraph, WipInfo};
use crate::components::commit_notes::CommitNotes;
use crate::components::file_stage_view::FileStage;
use crate::components::graph_focus_modal::GraphFocusModal;
use crate::components::improvements_panel::ImprovementsDialog;
use crate::components::model_switcher::ModelSwitcher;
use crate::components::signature::CommitSignature;
use crate::components::ui::{
    Avatar, CommandPreview, Dialog, Empty, ErrorState, PanelClose, Splitter,
};
use crate::file_tree::{commit_tree_files, wip_groups};
use crate::format::{basename, page_max_width, signature_batches};
use crate::graph_selection::{
    MultiAction, MultiEvent, MultiSelection, Rewrite, cherry_pick_order, nth_on_branch,
    revert_order,
};
use crate::graph_stashes::{graph_row_for, stash_by_commit, stash_markers};
use crate::history_filters::{active_filter_count, active_filters_label};
use crate::history_layout::{
    DRAWER_ESCAPE_IGNORE, DetailMode, Panels, drawer_escape_closes, history_layout,
};
use crate::i18n::{t, tf, tp};
use crate::icons::Icon;
use crate::ipc::{Cancel, call, stream};
use crate::panels;
use crate::screens::branch_pair_flow::{BranchPairFlow, PairMode};
use crate::screens::github::MarkdownBody;
use crate::screens::graph_multi::{MultiSelectionMenu, MultiSelectionPanel};
use crate::screens::stash_tags::{StashActionsBar, StashCreateDialog};
use crate::screens::wizards::merge::MergeWizard;
use crate::screens::wizards::patch_export::PatchExportWizard;
use crate::screens::wizards::pick_revert::{CommitAction, CommitActionWizard};
use crate::screens::wizards::rebase::RebaseWizard;
use crate::screens::wizards::reset::ResetWizard;
use crate::screens::wizards::rewrite::RewriteWizard;
use crate::store::{RepoView, Store, ToastKind};
use crate::util::{copy_to_clipboard, format_date, spawn, use_async};

/// Tamaño de página del grafo (F-02.1): suficiente para varias pantallas y barato de parsear.
const PAGE: u32 = 400;
/// F-31: commits por petición de firmas (cada firmado cuesta ~15 ms de gpg/ssh-keygen).
const SIGNATURE_BATCH: usize = 40;

fn get_text(f: &HistoryFilterDto, key: FilterKey) -> String {
    match key {
        FilterKey::Text => f.text.clone(),
        FilterKey::Author => f.author.clone(),
        FilterKey::Since => f.since.clone(),
        FilterKey::Until => f.until.clone(),
        FilterKey::Path => f.path.clone(),
        FilterKey::Hash => f.hash.clone(),
        FilterKey::Branches => f.branches.first().cloned(),
        FilterKey::Merges => None,
    }
    .unwrap_or_default()
}

fn set_text(f: &mut HistoryFilterDto, key: FilterKey, value: String) {
    let v = (!value.is_empty()).then_some(value);
    match key {
        FilterKey::Text => f.text = v,
        FilterKey::Author => f.author = v,
        FilterKey::Since => f.since = v,
        FilterKey::Until => f.until = v,
        FilterKey::Path => f.path = v,
        FilterKey::Hash => f.hash = v,
        FilterKey::Branches => f.branches = v.into_iter().collect(),
        FilterKey::Merges => {}
    }
}

fn clear(f: &mut HistoryFilterDto, key: FilterKey) {
    match key {
        FilterKey::Merges => f.merges = MergesFilter::All,
        k => set_text(f, k, String::new()),
    }
}

fn merges_value(m: MergesFilter) -> &'static str {
    match m {
        MergesFilter::All => "all",
        MergesFilter::Only => "only",
        MergesFilter::Exclude => "exclude",
    }
}

/// Chips eliminables de F-02.2. Se reutilizan en el panel y en el resumen compacto cerrado (#84).
#[component]
fn FilterChips(
    #[prop(into)] chips: Signal<Vec<FilterChipDto>>,
    #[prop(into)] on_remove: Callback<FilterKey>,
    #[prop(optional)] on_clear: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <Show when=move || !chips.with(Vec::is_empty)>
            <div class="filter-chips">
                {move || {
                    chips
                        .get()
                        .into_iter()
                        .map(|c| {
                            let key = c.key;
                            view! {
                                <span class="chip">
                                    {c.label.clone()}
                                    <button
                                        type="button"
                                        aria-label=tf("graph.remove_filter", &[("name", c.label.clone())])
                                        title=tf("graph.remove_filter", &[("name", c.label.clone())])
                                        on:click=move |_| on_remove.run(key)
                                    >
                                        <span class="icon">
                                            <Icon name="close" />
                                        </span>
                                    </button>
                                </span>
                            }
                        })
                        .collect_view()
                }}
                {on_clear
                    .map(|clear| {
                        view! {
                            <button
                                class="btn ghost sm"
                                type="button"
                                aria-label=move || t("graph.clear_all_filters")
                                on:click=move |_| clear.run(())
                            >
                                {move || t("graph.clear_filters")}
                            </button>
                        }
                    })}
            </div>
        </Show>
    }
}

/// Barra de filtros (F-02.2): los campos se aplican con Enter o al salir.
///
/// #84: el panel está cerrado por defecto para dar más espacio al grafo. Un botón con
/// `aria-expanded`/`aria-controls` lo muestra, y al cerrarlo los filtros activos quedan
/// visibles como resumen compacto con chips eliminables.
#[component]
fn FilterBar(
    repo: String,
    #[prop(into)] filter: Signal<HistoryFilterDto>,
    #[prop(into)] chips: Signal<Vec<FilterChipDto>>,
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] on_toggle: Callback<()>,
    /// Acciones de la vista (contador, expandir, columnas, panel) a la derecha de la fila.
    children: Children,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo.clone());
    let draft = RwSignal::new(filter.get_untracked());
    Effect::new(move |_| draft.set(filter.get()));
    let authors = use_async(move || {
        call(VcAuthors {
            repo: path.get_value(),
        })
    });
    let branches = use_async(move || {
        call(VcBranches {
            repo: path.get_value(),
        })
    });
    let apply = move |next: HistoryFilterDto| store.set_filter(&path.get_value(), next);
    let apply_draft = move || apply(draft.get_untracked());
    let remove = Callback::new(move |key: FilterKey| {
        let mut next = filter.get_untracked();
        clear(&mut next, key);
        apply(next);
    });
    let clear_all = Callback::new(move |()| apply(HistoryFilterDto::default()));
    let count = Signal::derive(move || active_filter_count(&filter.get()));
    let summary = Signal::derive(move || active_filters_label(count.get()));
    let panel_id = "history-filters";

    // #334: el texto se pasa como función para que siga al idioma activo.
    let input =
        move |key: FilterKey, placeholder: fn() -> String, width: u32, kind: &'static str| {
            view! {
                <input
                    class="input"
                    style=format!("width: {width}px")
                    type=kind
                    placeholder=placeholder
                    prop:value=move || draft.with(|d| get_text(d, key))
                    on:input=move |e| draft.update(|d| set_text(d, key, event_target_value(&e)))
                    on:keydown=move |e| {
                        if e.key() == "Enter" {
                            apply_draft();
                        }
                    }
                    on:blur=move |_| apply_draft()
                    aria-label=placeholder
                />
            }
        };
    let list_id = format!("authors-{repo}");

    view! {
        <div class="filter-shell">
            <div class="filter-toolbar">
                <button
                    class="btn ghost sm filter-toggle"
                    type="button"
                    aria-expanded=move || open.get().to_string()
                    aria-controls=panel_id
                    aria-label=move || {
                        let n = count.get();
                        if n == 0 {
                            t("graph.filters")
                        } else {
                            tf("graph.filters_active", &[("n", n.to_string())])
                        }
                    }
                    title=move || {
                        if open.get() { t("graph.filters_hide") } else { t("graph.filters_show") }
                    }
                    on:click=move |_| on_toggle.run(())
                >
                    <span class="icon"><Icon name="filter" /></span>
                    {move || format!(" {}", t("graph.filters"))}
                    <Show when=move || { count.get() > 0 }>
                        <span class="filter-count" aria-hidden="true">
                            {move || count.get()}
                        </span>
                    </Show>
                    <span class="icon filter-chevron" aria-hidden="true">
                        <Icon name="chevron-down" />
                    </span>
                </button>
                <Show when=move || { !open.get() && count.get() > 0 }>
                    <div class="filter-summary" aria-label=move || t("graph.filters")>
                        <span class="filter-summary-label">{move || summary.get()}</span>
                        <FilterChips chips=chips on_remove=remove />
                    </div>
                </Show>
                <span class="grow"></span>
                <div class="graph-toolbar-actions">{children()}</div>
            </div>
            <div
                class=move || if open.get() { "filter-panel open" } else { "filter-panel" }
                inert=move || (!open.get()).then_some("")
                aria-hidden=move || (!open.get()).to_string()
            >
                <div class="filter-panel-inner">
                    <div class="filterbar" id=panel_id role="region" aria-label=move || t("graph.filters_history")>
                        <span class="muted"><Icon name="menu" /></span>
                        {input(FilterKey::Text, || t("graph.filter_message"), 160, "text")}
                        <input
                            class="input"
                            style="width: 190px"
                            list=list_id.clone()
                            placeholder=move || t("graph.filter_author")
                            prop:value=move || draft.with(|d| get_text(d, FilterKey::Author))
                            on:input=move |e| draft.update(|d| set_text(d, FilterKey::Author, event_target_value(&e)))
                            on:keydown=move |e| {
                                if e.key() == "Enter" {
                                    apply_draft();
                                }
                            }
                            on:blur=move |_| apply_draft()
                            aria-label=move || t("graph.filter_author_label")
                        />
                        <datalist id=list_id>
                            {move || {
                                authors
                                    .data
                                    .get()
                                    .unwrap_or_default()
                                    .into_iter()
                                    .map(|a| view! { <option value=a.email.clone()>{format!("{} ({})", a.name, a.commits)}</option> })
                                    .collect_view()
                            }}
                        </datalist>
                        <select
                            class="input"
                            style="width: 150px"
                            on:change=move |e| {
                                let v = event_target_value(&e);
                                let mut next = draft.get_untracked();
                                next.branches = if v.is_empty() { Vec::new() } else { vec![v] };
                                apply(next);
                            }
                            aria-label=move || t("common.branch")
                        >
                            <option value="" prop:selected=move || draft.with(|d| d.branches.is_empty())>
                                {move || t("graph.filter_branch")}
                            </option>
                            {move || {
                                let b = branches.data.get().unwrap_or_default();
                                let current = draft.with(|d| d.branches.first().cloned());
                                b.local
                                    .into_iter()
                                    .map(|b| ("", b.short_name))
                                    .chain(b.remote.into_iter().map(|b| ("(remoto) ", b.short_name)))
                                    .map(|(prefix, name)| {
                                        let selected = current.as_deref() == Some(name.as_str());
                                        view! {
                                            <option value=name.clone() prop:selected=selected>
                                                {format!("{prefix}{name}")}
                                            </option>
                                        }
                                    })
                                    .collect_view()
                            }}
                        </select>
                        {input(FilterKey::Since, || t("graph.filter_from"), 130, "date")}
                        {input(FilterKey::Until, || t("graph.filter_to"), 130, "date")}
                        {input(FilterKey::Path, || t("graph.filter_path"), 150, "text")}
                        <select
                            class="input"
                            style="width: 120px"
                            on:change=move |e| {
                                let mut next = draft.get_untracked();
                                next.merges = match event_target_value(&e).as_str() {
                                    "only" => MergesFilter::Only,
                                    "exclude" => MergesFilter::Exclude,
                                    _ => MergesFilter::All,
                                };
                                apply(next);
                            }
                            aria-label="Merges"
                        >
                            {[
                                ("all", (|| t("graph.filter_merges_with")) as fn() -> String),
                                ("exclude", || t("graph.filter_merges_without")),
                                ("only", || t("graph.filter_merges_only")),
                            ]
                                .into_iter()
                                .map(|(v, l)| {
                                    view! {
                                        <option value=v prop:selected=move || draft.with(|d| merges_value(d.merges) == v)>
                                            {move || l()}
                                        </option>
                                    }
                                })
                                .collect_view()}
                        </select>
                        <FilterChips chips=chips on_remove=remove on_clear=clear_all />
                    </div>
                </div>
            </div>
        </div>
    }
}

#[component]
fn CommitDetail(
    repo: String,
    #[prop(into)] hash: Signal<String>,
    /// X de la cabecera: oculta el panel derecho del Historial.
    #[prop(into)]
    on_close: Callback<()>,
    /// #365: archivo abierto en el visor central, su diff, el padre elegido y los archivos del
    /// commit. Viven en `GraphView` porque el visor se pinta en el área central.
    file: RwSignal<Option<String>>,
    diff: RwSignal<Option<String>>,
    parent: RwSignal<Option<String>>,
    files: RwSignal<Vec<String>>,
    /// #364: contenido fijo encima del detalle, dentro del panel (barra de acciones del stash).
    #[prop(default = None)]
    top: Option<ViewFn>,
) -> impl IntoView {
    let store = Store::get();
    let detail = RwSignal::new(None::<CommitDetailDto>);
    let loading = RwSignal::new(true);
    let repo = StoredValue::new(repo);
    let explanation = RwSignal::new(None::<String>);
    let explaining = RwSignal::new(false);
    let ai_cancel = StoredValue::new(None::<Cancel>);
    let detail_seq = StoredValue::new(0u64);
    let diff_seq = StoredValue::new(0u64);
    let explain = Callback::new(move |()| {
        if explaining.get_untracked() {
            return;
        }
        explaining.set(true);
        explanation.set(Some(String::new()));
        let (fut, cancel) = stream(
            ExplainCommit {
                repo: repo.get_value(),
                hash: hash.get_untracked(),
            },
            move |chunk| {
                explanation.try_update(|text| {
                    if let Some(text) = text {
                        text.push_str(&chunk);
                    }
                });
            },
        );
        ai_cancel.set_value(Some(cancel));
        spawn(async move {
            let result = fut.await;
            explaining.try_set(false);
            ai_cancel.set_value(None);
            match result {
                Ok(text) => {
                    explanation.try_set(Some(text));
                }
                Err(e) if e.code == "ai.not-configured" => {
                    explanation.try_set(None);
                    store.set_ai_wizard(true);
                }
                Err(e) if e.code == "ai.cancelled" => {
                    if explanation
                        .with(|text| text.as_deref().unwrap_or_default().trim().is_empty())
                    {
                        explanation.try_set(None);
                    }
                }
                Err(e) => {
                    explanation.try_set(None);
                    store.report(&e, &t("graph.explain_failed"));
                }
            }
        });
    });
    // #94: al cambiar de commit se limpia la selección y el selector de padre.
    Effect::new(move |_| {
        hash.track();
        file.set(None);
        diff.set(None);
        parent.set(None);
        explanation.set(None);
    });
    // #94: el detalle se recarga al cambiar el commit o el padre elegido en un merge.
    Effect::new(move |_| {
        let selected_parent = parent.get();
        let current_hash = hash.get();
        let id = detail_seq.with_value(|n| n + 1);
        detail_seq.set_value(id);
        loading.set(true);
        let repo = repo.get_value();
        spawn(async move {
            let result = call(VcCommitDetail {
                repo,
                hash: current_hash,
                parent: selected_parent,
            })
            .await;
            if detail_seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            match result {
                Ok(d) => {
                    let mut paths: Vec<String> = d.files.iter().map(|f| f.path.clone()).collect();
                    paths.sort();
                    files.try_set(paths);
                    detail.try_set(Some(d));
                }
                Err(e) => store.report(&e, "Algo ha fallado"),
            }
            loading.try_set(false);
        });
    });
    Effect::new(move |_| {
        let selected_parent = parent.get();
        let Some(path) = file.get() else { return };
        diff.set(None);
        let id = diff_seq.with_value(|n| n + 1);
        diff_seq.set_value(id);
        let repo = repo.get_value();
        let current_hash = hash.get_untracked();
        spawn(async move {
            let result = call(VcCommitFileDiff {
                repo,
                hash: current_hash,
                path,
                parent: selected_parent,
            })
            .await;
            if diff_seq.try_with_value(|n| *n) == Some(id) {
                match result {
                    Ok(d) => {
                        diff.try_set(Some(d));
                    }
                    Err(e) => store.report(&e, "Algo ha fallado"),
                }
            }
        });
    });

    let tree_files = Memo::new(move |_| {
        detail.with(|detail| {
            detail
                .as_ref()
                .map(|detail| commit_tree_files(&detail.files))
                .unwrap_or_default()
        })
    });

    move || {
        let Some(d) = detail.get() else {
            return view! {
                <aside class="detail" aria-busy="true" aria-label=move || t("graph.detail_loading")>
                    <div class="detail-head">
                        <span class="grow"></span>
                        <PanelClose
                            label=Signal::derive(|| t("graph.panel_close"))
                            on_close=on_close
                        />
                    </div>
                    <div class="detail-skeleton" role="status">
                        <p class="muted">{move || t("graph.detail_loading")}</p>
                        <div class="file-skeleton"></div>
                        <div class="file-skeleton short"></div>
                    </div>
                </aside>
            }
            .into_any();
        };
        let adds: u32 = d.files.iter().map(|f| f.additions).sum();
        let dels: u32 = d.files.iter().map(|f| f.deletions).sum();
        let full_hash = d.hash.clone();
        let parent_nav = d
            .parents
            .iter()
            .map(|p| {
                let target = p.clone();
                view! {
                    <button
                        class="btn ghost sm mono"
                        title=move || t("graph.parent")
                        on:click=move |_| store.select_commit(&repo.get_value(), Some(target.clone()))
                    >
                        " "
                        {p.chars().take(7).collect::<String>()}
                    </button>
                }
            })
            .collect_view();
        let parent_choices = d
            .parents
            .iter()
            .enumerate()
            .map(|(index, parent_hash)| {
                let active = parent.get().as_deref() == Some(parent_hash.as_str())
                    || (parent.get().is_none() && index == 0);
                let target = parent_hash.clone();
                view! {
                    <button
                        class=if active { "btn primary sm parent-choice" } else { "btn ghost sm parent-choice" }
                        type="button"
                        aria-pressed=active.to_string()
                        title=tf("graph.compare_parent", &[("n", (index + 1).to_string())])
                        on:click=move |_| {
                            file.set(None);
                            diff.set(None);
                            parent.set(Some(target.clone()));
                        }
                    >
                        {tf("graph.vs_parent", &[("n", (index + 1).to_string())])}
                    </button>
                }
            })
            .collect_view();
        view! {
            <aside class="detail" aria-label=move || t("graph.detail_title")>
                {top.as_ref().map(|top| top.run())}
                <section>
                    <div class="detail-head">
                        <div class="detail-summary">{d.summary.clone()}</div>
                        <PanelClose
                            label=Signal::derive(|| t("graph.panel_close"))
                            on_close=on_close
                        />
                    </div>
                    {(!d.body.is_empty())
                        .then(|| {
                            view! {
                                <pre style="white-space: pre-wrap; margin: 0 0 8px; font-family: inherit; color: var(--fg-1)">
                                    {d.body.clone()}
                                </pre>
                            }
                        })}
                    <div class="row">
                        <Avatar name=d.author_name.clone() email=d.author_email.clone() size=28 />
                        <div class="col" style="gap: 0">
                            <strong>{d.author_name.clone()}</strong>
                            <span class="muted detail-author-meta">
                                {format!("{} · {}", d.author_email, format_date(&d.author_date))}
                            </span>
                        </div>
                    </div>
                    <div class="row" style="margin-top: 10px; flex-wrap: wrap">
                        <button class="btn sm mono" title=move || t("graph.copy_hash") on:click=move |_| copy_to_clipboard(&full_hash)>
                            {d.hash.chars().take(10).collect::<String>()}
                            " ⧉"
                        </button>
                        {parent_nav}
                        <span class="grow"></span>
                        <ModelSwitcher compact=true disabled=Signal::derive(move || explaining.get()) />
                        <button
                            class="btn ai sm commit-ai-trigger"
                            aria-label=move || t("graph.explain_ai")
                            title=move || t("graph.explain_ai_hint")
                            on:click=move |_| explain.run(())
                        >
                            <span class="icon"><Icon name="sparkle" /></span>
                            {move || format!(" {}", t("graph.explain_ai_button"))}
                        </button>
                    </div>
                    {(d.parents.len() > 1)
                        .then(|| {
                            view! {
                                <div
                                    class="parent-selector"
                                    role="group"
                                    aria-label=move || t("graph.compare_parent_aria")
                                >
                                    <span class="muted">{move || t("graph.merge_prefix")}</span>
                                    {parent_choices}
                                </div>
                            }
                        })}
                </section>
                <CommitSignature repo=repo.get_value() hash=hash />
                <CommitNotes repo=repo.get_value() hash=hash />
                {move || {
                    (explaining.get() || explanation.with(Option::is_some))
                        .then(|| {
                            view! {
                            <section
                                class="commit-ai"
                                aria-label=move || t("graph.explanation")
                                aria-live="polite"
                            >
                                <div class="commit-ai-head">
                                    <span class="icon"><Icon name="sparkle" /></span>
                                    <strong>{move || t("graph.explanation_title")}</strong>
                                    <span class="grow"></span>
                                    {if explaining.get() {
                                        view! {
                                            <button
                                                class="btn sm"
                                                aria-label=move || t("graph.explanation_stop")
                                                on:click=move |_| {
                                                    if let Some(cancel) = ai_cancel.get_value() {
                                                        cancel.cancel();
                                                    }
                                                }
                                            >
                                                <span class="spinner"></span>
                                                {move || format!(" {}", t("common.stop"))}
                                            </button>
                                        }
                                            .into_any()
                                    } else {
                                        view! {
                                            <button
                                                class="btn ghost sm"
                                                aria-label=move || t("graph.explanation_regenerate")
                                                on:click=move |_| explain.run(())
                                            >
                                                <span class="icon"><Icon name="refresh" /></span>
                                                {move || format!(" {}", t("common.generate"))}
                                            </button>
                                        }
                                            .into_any()
                                    }}
                                </div>
                                {move || {
                                    let text = explanation.get().unwrap_or_default();
                                    if text.trim().is_empty() {
                                        view! {
                                            <p class="muted commit-ai-note">
                                                {if explaining.get() {
                                                    t("graph.explanation_analyzing")
                                                } else {
                                                    t("graph.explanation_none")
                                                }}
                                            </p>
                                        }
                                            .into_any()
                                    } else {
                                        view! {
                                            <div class="commit-ai-body">
                                                <MarkdownBody body=text.clone() />
                                                {explaining
                                                    .get()
                                                    .then(|| {
                                                        view! {
                                                            <span class="assistant-cursor" aria-hidden="true"></span>
                                                        }
                                                    })}
                                            </div>
                                        }
                                            .into_any()
                                    }
                                }}
                            </section>
                        }
                    })
                }}
                <section class="commit-files-section">
                    <div class="row" style="margin-bottom: 6px">
                        <strong class="grow">{d.files.len()} " archivos"</strong>
                        <span style="color: var(--ok)">"+" {adds}</span>
                        <span style="color: var(--danger)">"−" {dels}</span>
                    </div>
                    <CommitFilesPanel
                        files=Signal::derive(move || tree_files.get())
                        loading=Signal::derive(move || loading.get())
                        selected=file
                    />
                </section>
            </aside>
        }
        .into_any()
    }
}

#[component]
pub fn GraphView(
    repo: String,
    /// Repo base de la pestaña: dueño de la vista activa (`RepoScreen` la lee de aquí aunque
    /// haya un worktree activo).
    request_repo: String,
    #[prop(into)] status: Signal<Option<StatusDto>>,
    #[prop(into)] on_changed: Callback<()>,
    /// #364: stashes del repositorio; se dibujan sobre su commit base.
    #[prop(optional, into)]
    stashes: Signal<Vec<StashDto>>,
) -> impl IntoView {
    let store = Store::get();
    let state = store.repo(&repo);
    let base_state = store.repo(&request_repo);
    let path = StoredValue::new(repo.clone());
    let base = StoredValue::new(request_repo);
    // #157: columnas del Historial. Se cargan al montar y cada cambio se persiste como patch.
    let columns = RwSignal::new(GraphColumnsDto::default());
    let columns_open = RwSignal::new(false);
    spawn(async move {
        match call(GetSettings).await {
            Ok(settings) => {
                columns.try_set(settings.graph_columns.sanitized());
            }
            Err(_) => {
                columns.try_set(GraphColumnsDto::default());
            }
        }
    });
    let save_columns = Callback::new(move |next: GraphColumnsDto| {
        let next = next.sanitized();
        columns.set(next.clone());
        let patch = SettingsPatch {
            graph_columns: Some(next),
            ..Default::default()
        };
        spawn(async move {
            if let Err(e) = call(UpdateSettings { patch }).await {
                store.report(&e, &t("common.error"));
            }
        });
    });
    let set_flag = move |field: fn(&mut GraphColumnsDto) -> &mut bool, value: bool| {
        let mut next = columns.get_untracked();
        *field(&mut next) = value;
        save_columns.run(next);
    };
    let set_scale = move |grow: bool| {
        let mut next = columns.get_untracked();
        next.graph_scale = crate::graph_scale::step(next.graph_scale, grow);
        save_columns.run(next);
    };
    let set_author_mode = move |mode: GraphAuthorModeDto| {
        let mut next = columns.get_untracked();
        next.author_mode = mode;
        save_columns.run(next);
    };
    let rows = RwSignal::new(Vec::<GraphRowDto>::new());
    // #364: etiquetas de stash por commit base, solo para los commits cargados.
    let stash_marks = Memo::new(move |_| {
        stashes.with(|list| {
            rows.with(|rows| stash_markers(list, rows.iter().map(|r| r.hash.as_str())))
        })
    });
    let chips = RwSignal::new(Vec::<FilterChipDto>::new());
    let has_more = RwSignal::new(false);
    let loading = RwSignal::new(true);
    // #268: si la primera página falla se muestra el error, no «sin commits».
    let load_error = RwSignal::new(None::<ErrorDto>);
    let loading_more = StoredValue::new(false);
    let seq = StoredValue::new(0u64);
    // Ancho máximo de carril de lo ya cargado, actualizado por página (no se re-escanea el
    // historial completo en cada append).
    let max_width = RwSignal::new(1u32);
    let ctx_menu = RwSignal::new(None::<(String, f64, f64)>);
    // Menú contextual de la fila «Cambios sin commit» y diálogo de stash que abre.
    let wip_menu = RwSignal::new(None::<(f64, f64)>);
    let wip_stash_open = RwSignal::new(false);
    // F-02.7: «Descartar cambios…» de la fila WIP abre una confirmación con el resumen.
    let wip_discard = RwSignal::new(None::<crate::branch_checkout::DiscardPlan>);
    let discard_busy = RwSignal::new(false);
    // F-02.5 (#173): grafo inmersivo abierto, con el centro del botón de origen.
    let focus_open = RwSignal::new(None::<(f64, f64)>);
    let expand_ref = NodeRef::<leptos::html::Button>::new();
    let open_focus = move || {
        let origin = expand_ref
            .get_untracked()
            .map(|b| {
                let r = b.get_bounding_client_rect();
                (r.left() + r.width() / 2.0, r.top() + r.height() / 2.0)
            })
            .unwrap_or((0.0, 0.0));
        focus_open.set(Some(origin));
    };
    let focus_tick = store.graph_focus_tick(&repo);
    // Desde la paleta en otra vista, el Historial se monta después de la petición: si el
    // tick ya avanzó al montarse, se abre igualmente (una sola vez).
    let last_focus_tick = StoredValue::new(store.take_graph_focus_seen(&repo));
    Effect::new(move |_| {
        let tick = focus_tick.get();
        if tick > last_focus_tick.get_value() {
            last_focus_tick.set_value(tick);
            store.mark_graph_focus_seen(&path.get_value(), tick);
            open_focus();
        }
    });
    // F-02.7: «Cambiar a la rama X» desde el menú contextual de un commit.
    let checkout_branch = move |reference: String| {
        let repo = path.get_value();
        spawn(async move {
            match call(Checkout {
                repo: repo.clone(),
                reference: reference.clone(),
            })
            .await
            {
                Ok(()) => {
                    store.success(tf("repo.switched", &[("ref", reference)]), None);
                    store.refresh(&repo);
                }
                Err(e) => store.report(&e, &tf("repo.switch_failed", &[("ref", reference)])),
            }
        });
    };
    // #367: cherry-pick y revert admiten el conjunto seleccionado (en orden de aplicación).
    let pick_commit = RwSignal::new(None::<Vec<String>>);
    // F-36.1: «Exportar como parche…» (commit y rama local que apunta a él, si la hay).
    let export_commit = RwSignal::new(None::<(String, Option<String>)>);
    let revert_commit = RwSignal::new(None::<Vec<String>>);
    let reset_commit = RwSignal::new(None::<String>);
    // F-35: wizard de bisect con este commit como «bueno».
    let bisect_good = RwSignal::new(None::<String>);
    // F-38.1: «Archivar este commit…» desde el menú contextual.
    let archive_commit = RwSignal::new(None::<String>);
    // F-41: «Analizar mejoras con IA…» de un commit desde el menú contextual.
    let improve_commit = RwSignal::new(None::<String>);
    // F-02.6: menú al soltar una rama sobre otra y los wizards que abre.
    let drop_menu = RwSignal::new(None::<(DragRef, DropTarget, f64, f64)>);
    let merge_job = RwSignal::new(None::<(String, String, MergeStrategyDto)>);
    let rebase_onto = RwSignal::new(None::<String>);
    // #367: selección múltiple del grafo, su menú contextual y el wizard de squash/fixup/drop.
    let multi = RwSignal::new(MultiSelection::default());
    let multi_menu = RwSignal::new(None::<(f64, f64)>);
    // #369: rama de la barra lateral soltada sobre la etiqueta de rama de una fila.
    let side_drop = RwSignal::new(None::<(BranchRef, BranchRef, f64, f64)>);
    let rewrite_job = RwSignal::new(None::<(Rewrite, Vec<String>, Vec<GraphRowDto>)>);
    // Tras reescribir: commits por encima del resultado y última carga antes de terminar; el
    // resultado se selecciona con la primera carga completa posterior.
    let pending_select = RwSignal::new(None::<(usize, u64)>);
    // #94: fila WIP y panel derecho plegable (se conserva el commit seleccionado).
    let wip_selected = RwSignal::new(false);
    // #173: visibilidad y ancho del panel derecho, compartidos y recordados entre sesiones.
    let panel_open = RwSignal::new(store.detail_open.get_untracked());
    Effect::new(move |prev: Option<bool>| {
        let open = panel_open.get();
        if prev.is_some() && store.detail_open.get_untracked() != open {
            store.set_detail_open(open);
        }
        open
    });
    // #269: reparto del ancho según la ventana y los paneles abiertos (asistente, barra
    // lateral y detalle). La decisión es pura: `history_layout`.
    let window_width = || {
        window()
            .inner_width()
            .ok()
            .and_then(|w| w.as_f64())
            .unwrap_or(1440.0)
    };
    let viewport = RwSignal::new(window_width());
    let resize = window_event_listener(leptos::ev::resize, move |_| {
        viewport.try_set(window_width());
    });
    on_cleanup(move || resize.remove());
    let assistant_open = store.assistant_open(&base.get_value());
    let layout = Memo::new(move |_| {
        history_layout(&Panels {
            viewport: viewport.get(),
            sidebar: store
                .sidebar_open
                .get()
                .then(|| f64::from(store.sidebar_width.get())),
            assistant: assistant_open
                .get()
                .then(|| f64::from(store.assistant_width.get())),
            detail: panel_open
                .get()
                .then(|| f64::from(store.detail_width.get())),
        })
    });
    // La X del panel y Escape en el cajón lo ocultan y devuelven el foco al historial; la
    // selección se conserva y un clic en otra fila (o Enter) lo vuelve a abrir.
    let close_panel = Callback::new(move |()| {
        panel_open.set(false);
        if let Some(el) = document().query_selector(".graph-scroll").ok().flatten()
            && let Ok(el) = el.dyn_into::<web_sys::HtmlElement>()
        {
            let _ = el.focus();
        }
    });
    let detail_drawer = move || layout.with(|l| l.detail == DetailMode::Drawer);
    let wip = Memo::new(move |_| {
        status.with(|status| status.as_ref().map(wip_groups).unwrap_or_default())
    });
    let has_wip = move || wip.with(|groups| !groups.is_empty());
    let wip_total = move || wip.with(|groups| groups.total());
    let wip_summary = move || wip.with(|groups| groups.summary());
    let open_changes = Callback::new(move |(file, staged): (String, bool)| {
        let repo = path.get_value();
        store.request_changes_focus(&repo, file, staged);
        store.set_view(&base.get_value(), RepoView::Changes);
    });
    Effect::new(move |_| {
        if !has_wip() {
            wip_selected.set(false);
        }
    });
    // Como en los clientes de escritorio: con cambios y sin commit elegido, se ve el WIP.
    // Memo: el panel WIP no se vuelve a montar (ni pierde el mensaje) al preparar archivos.
    let wip_active = Memo::new(move |_| {
        has_wip() && (wip_selected.get() || state.selected.with(Option::is_none))
    });
    // #365: visor de archivo en el área central. Se cierra si el detalle del commit desaparece
    // (panel cerrado o fila WIP elegida); el cambio de commit lo limpia el propio detalle.
    let stage_file = RwSignal::new(None::<String>);
    let stage_diff = RwSignal::new(None::<String>);
    let stage_parent = RwSignal::new(None::<String>);
    let stage_files = RwSignal::new(Vec::<String>::new());
    Effect::new(move |_| {
        if !panel_open.get() || wip_active.get() {
            stage_file.set(None);
        }
    });
    // #156: revelar una rama sigue pidiendo páginas hasta encontrar su tip (ver más abajo);
    // si una página falla, se deja de buscar.
    let reveal_pages = StoredValue::new(None::<u32>);

    // #367: una selección hecha desde fuera (barra lateral, paleta…) sustituye a la múltiple.
    Effect::new(move |_| {
        let current = state.selected.get();
        let mut next = multi.get_untracked();
        next.sync(current.as_deref());
        if next != multi.get_untracked() {
            multi.set(next);
        }
    });
    let multi_hashes = Memo::new(move |_| {
        multi.with(|m| {
            if m.is_multi() {
                rows.with(|r| m.ordered(r))
            } else {
                Vec::new()
            }
        })
    });
    let multi_hashes = Signal::from(multi_hashes);
    let on_multi = Callback::new(move |event: MultiEvent| {
        wip_selected.set(false);
        let mut next = multi.get_untracked();
        let focus = rows.with_untracked(|r| next.apply(r, &event));
        let many = next.is_multi();
        multi.set(next);
        if focus != state.selected.get_untracked() {
            store.select_commit(&path.get_value(), focus);
        }
        if many {
            panel_open.set(true);
        }
    });
    let run_multi = Callback::new(move |action: MultiAction| {
        multi_menu.set(None);
        let snapshot = rows.get_untracked();
        let hashes = multi.with_untracked(|m| m.ordered(&snapshot));
        match action {
            MultiAction::Rewrite(kind) => rewrite_job.set(Some((kind, hashes, snapshot))),
            MultiAction::CherryPick => {
                if let Ok(order) = cherry_pick_order(&snapshot, &hashes) {
                    pick_commit.set(Some(order));
                }
            }
            MultiAction::Revert => {
                if let Ok(order) = revert_order(&snapshot, &hashes) {
                    revert_commit.set(Some(order));
                }
            }
        }
    });
    // #367: tras el squash, el commit resultante se selecciona cuando llega la recarga.
    Effect::new(move |_| {
        let Some((after, load_id)) = pending_select.get() else {
            return;
        };
        rows.track();
        if loading.get() || seq.get_value() <= load_id {
            return;
        }
        pending_select.set(None);
        if let Some(hash) = rows.with(|r| nth_on_branch(r, after)) {
            store.select_commit(&path.get_value(), Some(hash));
            panel_open.set(true);
        }
    });

    let load = move |skip: u32, replace: bool| {
        let id = seq.with_value(|n| n + 1);
        seq.set_value(id);
        let msg = VcHistory {
            repo: path.get_value(),
            filter: state.filter.get_untracked(),
            skip,
            limit: PAGE,
        };
        spawn(async move {
            let r = call(msg).await;
            if seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            match r {
                Ok(page) => {
                    // #382: colores de carril de las ramas locales, para la barra lateral.
                    let colors =
                        local_branch_colors(page.rows.iter().map(|r| (r.refs.as_slice(), r.color)));
                    base_state.branch_colors.try_update(|m| {
                        if replace {
                            m.clear();
                        }
                        for (name, color) in colors {
                            m.entry(name).or_insert(color);
                        }
                    });
                    if replace {
                        load_error.try_set(None);
                        max_width.try_set(page_max_width(&page.rows));
                        rows.try_set(page.rows);
                    } else if !page.rows.is_empty() {
                        let next = page_max_width(&page.rows);
                        max_width.try_update(|w| *w = (*w).max(next));
                        rows.try_update(|rows| rows.extend(page.rows));
                    }
                    chips.try_set(page.chips);
                    has_more.try_set(page.has_more);
                }
                Err(e) => {
                    if replace {
                        rows.try_set(Vec::new());
                        has_more.try_set(false);
                        load_error.try_set(Some(e));
                    } else {
                        reveal_pages.try_set_value(None);
                        store.report(&e, &t("graph.load_failed"));
                    }
                }
            }
            if replace {
                loading.try_set(false);
            }
            loading_more.try_set_value(false);
        });
    };

    // F-31: firmas de los commits visibles, pedidas en segundo plano por lotes. El backend las
    // cachea por hash; aquí solo se recuerda qué se ha pedido para no repetir peticiones.
    let signatures = RwSignal::new(HashMap::<String, SignatureDto>::new());
    let requested = StoredValue::new(HashSet::<String>::new());
    let sig_seq = StoredValue::new(0u64);
    let on_visible = Callback::new(move |visible: Vec<String>| {
        let batches =
            requested.with_value(|known| signature_batches(&visible, known, SIGNATURE_BATCH));
        let id = sig_seq.get_value();
        for batch in batches {
            requested.update_value(|known| known.extend(batch.iter().cloned()));
            let repo = path.get_value();
            spawn(async move {
                // Sin GPG o con un error puntual, el grafo sigue igual: solo falta el badge.
                let result = call(VcCommitSignatures {
                    repo,
                    hashes: batch,
                })
                .await;
                if sig_seq.try_with_value(|n| *n) != Some(id) {
                    return;
                }
                if let Ok(found) = result {
                    signatures.try_update(|map| {
                        for item in found {
                            map.insert(item.hash, item.signature);
                        }
                    });
                }
            });
        }
    });

    Effect::new(move |_| {
        state.filter.track();
        state.tick.track();
        loading.set(true);
        loading_more.set_value(false);
        // F-31: el historial puede haber cambiado; las firmas se vuelven a pedir (el backend
        // responde desde su caché salvo que haya cambiado la configuración de confianza).
        sig_seq.update_value(|n| *n += 1);
        requested.update_value(HashSet::clear);
        signatures.set(HashMap::new());
        load(0, true);
    });

    // #156: como GitKraken, revelar una rama no filtra el grafo; si su tip aún no está
    // cargado se piden más páginas hasta encontrarlo (con un tope para no recorrer todo).
    // El último tick atendido vive en el store: si el grafo se monta tras el clic (desde
    // otra vista), la petición sigue pendiente y se atiende aquí.
    // Un clic en la barra lateral también abre el detalle, solo para peticiones nuevas: al
    // volver al Historial no se reabre un panel que el usuario cerró.
    Effect::new(move |_| {
        let tick = state.reveal_tick.get();
        let repo = path.get_value();
        if should_arm_reveal(tick, store.reveal_seen(&repo)) {
            store.mark_reveal_seen(&repo, tick);
            reveal_pages.set_value(Some(0));
            wip_selected.set(false);
            panel_open.set(true);
        }
        let Some(pages) = reveal_pages.get_value() else {
            return;
        };
        let Some(hash) = state.selected.get() else {
            reveal_pages.set_value(None);
            return;
        };
        // #364: un stash se encuentra cuando está cargada la fila de su base.
        let hash = stashes.with(|list| graph_row_for(list, &hash));
        let found = rows.with(|r| r.iter().any(|row| row.hash == hash));
        let busy = loading.get() || loading_more.get_value();
        match reveal_step(found, busy, has_more.get(), pages) {
            RevealStep::Wait => {}
            RevealStep::Stop => {
                reveal_pages.set_value(None);
                if !found {
                    let text = match state.filter.with_untracked(reveal_miss) {
                        RevealMiss::Filtered => t("graph.reveal_filtered"),
                        RevealMiss::NotFound => t("graph.reveal_not_found"),
                    };
                    store.toast(ToastKind::Info, text, None);
                }
            }
            RevealStep::LoadMore => {
                reveal_pages.set_value(Some(pages + 1));
                loading_more.set_value(true);
                load(rows.with_untracked(|r| r.len() as u32), false);
            }
        }
    });

    view! {
        <div
            class=move || {
                if detail_drawer() { "row graph-layout detail-drawer" } else { "row graph-layout" }
            }
            style=move || format!("flex: 1; min-width: 0; align-items: stretch; gap: 0; --detail-w: {}px", store.detail_width.get())
        >
            <div class="graph-wrap">
                // #365: el archivo se abre aquí, encima del grafo (que sigue montado debajo).
                <FileStage
                    repo=path.get_value()
                    hash=Signal::derive(move || state.selected.get().unwrap_or_default())
                    parent=stage_parent
                    file=stage_file
                    diff=stage_diff
                    files=Signal::derive(move || stage_files.get())
                />
                <FilterBar
                    repo=repo.clone()
                    filter=state.filter
                    chips=chips
                    open=state.filter_open
                    on_toggle=move |()| state.filter_open.update(|open| *open = !*open)
                >
                    <Show when=move || !columns.with(|c| c.show_graph)>
                        <span class="muted graph-count">{move || t("graph.graph_hidden")}</span>
                    </Show>
                    <span class="muted graph-count">{move || {
                        let more = if has_more.get() { "+" } else { "" };
                        format!("{}{more}", tp("graph.commits_one", "graph.commits_many", rows.with(Vec::len)))
                    }}</span>
                    <div class="graph-actions" role="group" aria-label=move || t("graph.columns_aria")>
                    <button
                        class="btn ghost sm graph-action graph-expand"
                        type="button"
                        aria-label=move || t("graph_focus.expand")
                        node_ref=expand_ref
                        aria-haspopup="dialog"
                        aria-keyshortcuts="G"
                        title=move || format!("{} (G)", t("graph_focus.expand"))
                        disabled=move || rows.with(Vec::is_empty)
                        on:click=move |_| open_focus()
                    >
                        <span class="icon" aria-hidden="true"><Icon name="expand" /></span>
                    </button>
                    <div style="position: relative">
                        <button
                            class="btn ghost sm graph-action"
                            type="button"
                            aria-expanded=move || columns_open.get().to_string()
                            aria-controls="history-columns"
                            aria-label=move || t("graph.columns_aria")
                            title=move || t("graph.columns_aria")
                            on:click=move |_| columns_open.update(|open| *open = !*open)
                        >
                            <span class="icon" aria-hidden="true"><Icon name="gear" /></span>
                        </button>
                        <Show when=move || columns_open.get()>
                            <div
                                class="ctx-backdrop"
                                on:click=move |_| columns_open.set(false)
                            ></div>
                            <div
                                id="history-columns"
                                role="group"
                                class="columns-popover"
                                aria-label=move || t("graph.columns_aria")
                            >
                                <strong class="columns-popover-title">{move || t("graph.columns")}</strong>
                                <span class="muted columns-popover-hint">
                                    {move || t("graph.column_show")}
                                </span>
                                <label class="row columns-option">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || columns.with(|c| c.show_graph)
                                        on:change=move |e| {
                                            set_flag(|c| &mut c.show_graph, event_target_checked(&e))
                                        }
                                    />
                                    <span>{move || t("graph.column_graph")}</span>
                                </label>
                                <div class="col columns-group">
                                    <span class="muted columns-popover-hint">
                                        {move || t("graph.column_author")}
                                    </span>
                                    <label class="row columns-option">
                                        <input
                                            type="radio"
                                            name="graph-author-mode"
                                            value="avatarName"
                                            prop:checked=move || {
                                                columns.with(|c| {
                                                    c.author_mode == GraphAuthorModeDto::AvatarName
                                                })
                                            }
                                            on:change=move |_| {
                                                set_author_mode(GraphAuthorModeDto::AvatarName)
                                            }
                                        />
                                        <span>{move || t("graph.column_author_avatar_name")}</span>
                                    </label>
                                    <label class="row columns-option">
                                        <input
                                            type="radio"
                                            name="graph-author-mode"
                                            value="avatarOnly"
                                            prop:checked=move || {
                                                columns.with(|c| {
                                                    c.author_mode == GraphAuthorModeDto::AvatarOnly
                                                })
                                            }
                                            on:change=move |_| {
                                                set_author_mode(GraphAuthorModeDto::AvatarOnly)
                                            }
                                        />
                                        <span>{move || t("graph.column_author_avatar_only")}</span>
                                    </label>
                                    <label class="row columns-option">
                                        <input
                                            type="radio"
                                            name="graph-author-mode"
                                            value="hidden"
                                            prop:checked=move || {
                                                columns.with(|c| {
                                                    c.author_mode == GraphAuthorModeDto::Hidden
                                                })
                                            }
                                            on:change=move |_| {
                                                set_author_mode(GraphAuthorModeDto::Hidden)
                                            }
                                        />
                                        <span>{move || t("graph.column_author_hidden")}</span>
                                    </label>
                                </div>
                                <label class="row columns-option">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || columns.with(|c| c.show_date)
                                        on:change=move |e| {
                                            set_flag(|c| &mut c.show_date, event_target_checked(&e))
                                        }
                                    />
                                    <span>{move || t("graph.column_date")}</span>
                                </label>
                                <label class="row columns-option nested">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || columns.with(|c| c.relative_date)
                                        on:change=move |e| {
                                            set_flag(
                                                |c| &mut c.relative_date,
                                                event_target_checked(&e),
                                            )
                                        }
                                    />
                                    <span>{move || t("graph.column_relative_date")}</span>
                                </label>
                                <label class="row columns-option">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || columns.with(|c| c.show_hash)
                                        on:change=move |e| {
                                            set_flag(|c| &mut c.show_hash, event_target_checked(&e))
                                        }
                                    />
                                    <span>{move || t("graph.column_hash")}</span>
                                </label>
                                <label class="row columns-option">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || columns.with(|c| c.show_refs)
                                        on:change=move |e| {
                                            set_flag(|c| &mut c.show_refs, event_target_checked(&e))
                                        }
                                    />
                                    <span>{move || t("graph.column_refs")}</span>
                                </label>
                                <label class="row columns-option">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || columns.with(|c| c.show_badges)
                                        on:change=move |e| {
                                            set_flag(|c| &mut c.show_badges, event_target_checked(&e))
                                        }
                                    />
                                    <span>{move || t("graph.column_badges")}</span>
                                </label>
                                // F-02.7: tamaño del grafo (carriles, nodos y avatares).
                                <div class="row columns-option graph-scale">
                                    <span class="grow">{move || t("graph.scale")}</span>
                                    <button
                                        class="btn ghost sm graph-scale-down"
                                        type="button"
                                        aria-label=move || t("graph.scale_down")
                                        title=move || t("graph.scale_down")
                                        disabled=move || columns.with(|c| c.graph_scale <= GRAPH_SCALE_MIN)
                                        on:click=move |_| set_scale(false)
                                    >
                                        "−"
                                    </button>
                                    <span class="graph-scale-value" aria-live="polite">
                                        {move || format!("{} %", columns.with(|c| c.graph_scale))}
                                    </span>
                                    <button
                                        class="btn ghost sm graph-scale-up"
                                        type="button"
                                        aria-label=move || t("graph.scale_up")
                                        title=move || t("graph.scale_up")
                                        disabled=move || columns.with(|c| c.graph_scale >= GRAPH_SCALE_MAX)
                                        on:click=move |_| set_scale(true)
                                    >
                                        "+"
                                    </button>
                                </div>
                                <button
                                    class="btn ghost sm"
                                    type="button"
                                    title=move || t("graph.column_reset_hint")
                                    on:click=move |_| {
                                        save_columns.run(GraphColumnsDto::default());
                                    }
                                >
                                    <span class="icon" aria-hidden="true"><Icon name="refresh" /></span>
                                    {move || format!(" {}", t("graph.columns_reset"))}
                                </button>
                                <div class="graph-legend">
                                    <span class="muted columns-popover-hint">{move || t("graph.legend")}</span>
                                    <span class="row graph-legend-item"><Icon name="computer" /> " " {move || t("graph.legend_local")}</span>
                                    <span class="row graph-legend-item"><Icon name="cloud" /> " " {move || t("graph.legend_remote")}</span>
                                    <span class="row graph-legend-item"><Icon name="computer" /><Icon name="cloud" /> " " {move || t("graph.legend_synced")}</span>
                                    <span class="graph-legend-unpushed">{move || t("graph.legend_unpushed")}</span>
                                    <span class="graph-legend-incoming">{move || t("graph.legend_incoming")}</span>
                                </div>
                            </div>
                        </Show>
                    </div>
                    <button
                        class="btn ghost sm graph-action panel-toggle"
                        type="button"
                        aria-expanded=move || panel_open.get().to_string()
                        aria-controls="repo-detail-panel"
                        aria-label=move || {
                            if panel_open.get() {
                                t("graph.panel_hide")
                            } else {
                                t("graph.panel_show")
                            }
                        }
                        title=move || {
                            if panel_open.get() {
                                t("graph.panel_hide")
                            } else {
                                t("graph.panel_show")
                            }
                        }
                        on:click=move |_| panel_open.update(|open| *open = !*open)
                    >
                        <span class="icon" aria-hidden="true"><Icon name="panel-right" /></span>
                    </button>
                    </div>
                </FilterBar>
                // Sin commits (repo recién creado) la fila WIP no tiene grafo donde ir.
                <Show when=move || {
                    has_wip() && !loading.get() && rows.with(Vec::is_empty)
                        && load_error.with(Option::is_none)
                }>
                    <button
                        class="wip-row"
                        type="button"
                        aria-pressed=move || wip_active.get().to_string()
                        title=move || t("graph.wip_hint")
                        on:click=move |_| {
                            wip_selected.set(true);
                            panel_open.set(true);
                        }
                    >
                        <span class="wip-node" aria-hidden="true"></span>
                        <span class="wip-label">{move || t("graph.wip")}</span>
                        <span class="badge wip-count">{move || wip_total()}</span>
                        <span class="muted wip-summary">{move || wip_summary()}</span>
                        <span class="grow"></span>
                        <span class="muted wip-hint">{move || t("graph.wip_open")}</span>
                    </button>
                </Show>
                {move || {
                    if loading.get() {
                        view! { <Empty title=move || t("graph.loading") /> }.into_any()
                    } else if let Some(error) = load_error.get() {
                        let retry = move |()| {
                            loading.set(true);
                            load(0, true);
                        };
                        view! {
                            <ErrorState
                                title=move || t("graph.load_failed")
                                error=error
                                on_retry=retry
                            />
                        }
                        .into_any()
                    } else if rows.with(Vec::is_empty) {
                        let title = if chips.with(Vec::is_empty) {
                            t("graph.empty_repo")
                        } else {
                            t("graph.empty_filter")
                        };
                        view! { <Empty title=title /> }.into_any()
                    } else {
                        ().into_any()
                    }
                }}
                <Show when=move || !loading.get() && !rows.with(Vec::is_empty)>
                    <p id="graph-help" class="sr-only">
                        {move || t("graph.list_aria")}
                    </p>
                    <CommitGraph
                        saved_scroll=store.history_scroll(&path.get_value())
                        refs_inline=Signal::derive(move || layout.with(|l| l.refs_inline))
                        signatures=signatures
                        on_visible=on_visible
                        rows=rows
                        max_width=max_width
                        columns=columns
                        on_columns=save_columns
                        selected=Signal::derive(move || {
                            if wip_active.get() {
                                None
                            } else {
                                // #364: un stash seleccionado resalta la fila de su base.
                                state.selected.get().map(|h| stashes.with(|list| graph_row_for(list, &h)))
                            }
                        })
                        on_select=move |h: String| {
                            wip_selected.set(false);
                            store.select_commit(&path.get_value(), Some(h));
                        }
                        on_open=move |h: String| {
                            wip_selected.set(false);
                            store.select_commit(&path.get_value(), Some(h));
                            panel_open.set(true);
                        }
                        stashes=stash_marks
                        on_stash=move |commit: String| {
                            wip_selected.set(false);
                            store.select_commit(&path.get_value(), Some(commit));
                            panel_open.set(true);
                        }
                        on_context=move |(h, x, y): (String, f64, f64)| {
                            wip_selected.set(false);
                            wip_menu.set(None);
                            // #367: dentro de la selección múltiple, el menú es el del conjunto.
                            if multi.with_untracked(|m| m.is_multi() && m.contains(&h)) {
                                ctx_menu.set(None);
                                multi_menu.set(Some((x, y)));
                            } else {
                                multi_menu.set(None);
                                ctx_menu.set(Some((h, x, y)));
                            }
                        }
                        multi=multi_hashes
                        on_multi=on_multi
                        on_branch_drop=move |(source, target, x, y): (String, String, f64, f64)| {
                            // La remota se reconoce por su etiqueta en el grafo (`origin/x`).
                            let source_ref = rows.with_untracked(|rows| {
                                rows.iter()
                                    .flat_map(|r| r.refs.iter())
                                    .find(|rf| rf.name == source && rf.kind == RefKind::Remote)
                                    .map(|rf| {
                                        let remote = rf.name.split('/').next().unwrap_or_default().to_string();
                                        BranchRef::remote(remote, rf.name.clone())
                                    })
                            })
                            .unwrap_or_else(|| BranchRef::local(source));
                            ctx_menu.set(None);
                            side_drop.set(Some((source_ref, BranchRef::local(target), x, y)));
                        }
                        on_ref_drop=move |drop: (DragRef, DropTarget, f64, f64)| {
                            ctx_menu.set(None);
                            drop_menu.set(Some(drop));
                        }
                        on_end_reached=move |()| {
                            if has_more.get_untracked() && !loading_more.get_value() {
                                loading_more.set_value(true);
                                load(rows.with_untracked(|r| r.len() as u32), false);
                            }
                        }
                        wip=Signal::derive(move || {
                            has_wip().then(|| WipInfo { total: wip_total(), summary: wip_summary() })
                        })
                        wip_selected=Signal::derive(move || wip_active.get())
                        on_wip=Callback::new(move |()| {
                            wip_selected.set(true);
                            panel_open.set(true);
                        })
                        on_wip_context=Callback::new(move |(x, y): (f64, f64)| {
                            ctx_menu.set(None);
                            wip_selected.set(true);
                            wip_menu.set(Some((x, y)));
                        })
                    />
                </Show>
                {move || {
                    focus_open.get().map(|origin| {
                        let repo_path = path.get_value();
                        view! {
                            <GraphFocusModal
                                repo_name=basename(&repo_path).to_string()
                                repo=repo_path
                                rows=rows
                                has_more=has_more
                                selected=state.selected
                                origin=origin
                                on_load_more=move |()| {
                                    if has_more.get_untracked() && !loading_more.get_value() {
                                        loading_more.set_value(true);
                                        load(rows.with_untracked(|r| r.len() as u32), false);
                                    }
                                }
                                on_open_detail=move |h: String| {
                                    wip_selected.set(false);
                                    store.select_commit(&path.get_value(), Some(h));
                                    panel_open.set(true);
                                    focus_open.set(None);
                                }
                                on_close=move |()| focus_open.set(None)
                            />
                        }
                    })
                }}
                <p class="sr-only multi-live" role="status" aria-live="polite">
                    {move || {
                        let n = multi_hashes.with(Vec::len);
                        if n > 1 { tp("multi.count_one", "multi.count_many", n) } else { String::new() }
                    }}
                </p>
                {move || {
                    side_drop
                        .get()
                        .map(|(source, target, x, y)| {
                            view! {
                                <BranchPairFlow
                                    repo=path.get_value()
                                    request_repo=base.get_value()
                                    source=source
                                    mode=PairMode::Menu { target, x, y }
                                    on_close=move |()| side_drop.set(None)
                                    on_done=on_changed
                                />
                            }
                        })
                }}
                {move || {
                    multi_menu
                        .get()
                        .map(|(x, y)| {
                            view! {
                                <MultiSelectionMenu
                                    rows=rows
                                    hashes=multi_hashes
                                    x=x
                                    y=y
                                    on_action=run_multi
                                    on_close=move |()| multi_menu.set(None)
                                />
                            }
                        })
                }}
                {move || {
                    rewrite_job
                        .get()
                        .map(|(action, hashes, snapshot)| {
                            view! {
                                <RewriteWizard
                                    repo=path.get_value()
                                    request_repo=base.get_value()
                                    rows=snapshot
                                    selected=hashes
                                    action=action
                                    on_close=move |()| rewrite_job.set(None)
                                    on_done=move |after: usize| {
                                        pending_select.set(Some((after, seq.get_value())));
                                        on_changed.run(());
                                    }
                                />
                            }
                        })
                }}
                {move || {
                    ctx_menu
                        .get()
                        .map(|(h, x, y)| {
                            let checkout_hash = h.clone();
                            let copy_hash = h.clone();
                            let detail_hash = h.clone();
                            let pick_hash = h.clone();
                            let revert_hash = h.clone();
                            let reset_hash = h.clone();
                            let bisect_hash = h.clone();
                            let archive_hash = h.clone();
                            let export_hash = h.clone();
                            let improve_hash = h.clone();
                            // F-02.7: las ramas del commit a las que se puede cambiar.
                            let branch_items = rows
                                .with_untracked(|rows| {
                                    rows.iter()
                                        .find(|r| r.hash == h)
                                        .map(|r| checkout_targets(&r.refs))
                                })
                                .unwrap_or_default()
                                .into_iter()
                                .map(|branch| {
                                    let label = branch.clone();
                                    view! {
                                        <button
                                            class="ctx-item graph-checkout-branch"
                                            role="menuitem"
                                            on:click=move |_| {
                                                ctx_menu.set(None);
                                                checkout_branch(branch.clone());
                                            }
                                        >
                                            <Icon name="branch" />
                                            {format!(" {}", tf("graph.checkout_branch", &[("branch", label)]))}
                                        </button>
                                    }
                                })
                                .collect_view();
                            view! {
                                <div
                                    class="ctx-backdrop"
                                    on:click=move |_| ctx_menu.set(None)
                                    on:contextmenu=move |e: web_sys::MouseEvent| {
                                        e.prevent_default();
                                        ctx_menu.set(None);
                                    }
                                ></div>
                                <div
                                    class="ctx-menu"
                                    style=format!("left: {x}px; top: {y}px")
                                    role="menu"
                                >
                                    {branch_items}
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| {
                                            let repo = path.get_value();
                                            let reference = checkout_hash.clone();
                                            ctx_menu.set(None);
                                            spawn(async move {
                                                match call(Checkout { repo: repo.clone(), reference }).await {
                                                    Ok(()) => {
                                                        store.toast(ToastKind::Success, t("graph.checkout_done"), Some(t("graph.checkout_moved")));
                                                        store.refresh(&repo);
                                                    }
                                                    Err(e) => store.report(&e, &t("graph.checkout_failed")),
                                                }
                                            });
                                        }
                                    >
                                        {move || t("graph.checkout_this")}
                                    </button>
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| {
                                            copy_to_clipboard(&copy_hash);
                                            store.toast(ToastKind::Info, t("graph.sha_copied"), None);
                                            ctx_menu.set(None);
                                        }
                                    >
                                        {move || t("graph.copy_sha")}
                                    </button>
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| {
                                            wip_selected.set(false);
                                            store.select_commit(&path.get_value(), Some(detail_hash.clone()));
                                            panel_open.set(true);
                                            ctx_menu.set(None);
                                        }
                                    >
                                        {move || t("graph.view_detail")}
                                    </button>
                                    <div class="ctx-sep" role="separator"></div>
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| {
                                            pick_commit.set(Some(vec![pick_hash.clone()]));
                                            ctx_menu.set(None);
                                        }
                                    >
                                        {move || t("graph.cherry_pick")}
                                    </button>
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| {
                                            revert_commit.set(Some(vec![revert_hash.clone()]));
                                            ctx_menu.set(None);
                                        }
                                    >
                                        {move || t("graph.revert")}
                                    </button>
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| {
                                            let branch = rows.with_untracked(|rows| {
                                                rows.iter()
                                                    .find(|r| r.hash == export_hash)
                                                    .and_then(|r| r.refs.iter().find(|rf| rf.kind == RefKind::Local))
                                                    .map(|rf| rf.name.clone())
                                            });
                                            export_commit.set(Some((export_hash.clone(), branch)));
                                            ctx_menu.set(None);
                                        }
                                    >
                                        {move || t("graph.export_patch")}
                                    </button>
                                    <button
                                        class="ctx-item danger"
                                        role="menuitem"
                                        on:click=move |_| {
                                            reset_commit.set(Some(reset_hash.clone()));
                                            ctx_menu.set(None);
                                        }
                                    >
                                        {move || t("graph.reset")}
                                    </button>
                                    <div class="ctx-sep" role="separator"></div>
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| {
                                            bisect_good.set(Some(bisect_hash.clone()));
                                            ctx_menu.set(None);
                                        }
                                    >
                                        {move || t("graph.bisect_from_here")}
                                    </button>
                                    <div class="ctx-sep" role="separator"></div>
                                    <button
                                        class="ctx-item graph-archive"
                                        role="menuitem"
                                        on:click=move |_| {
                                            archive_commit.set(Some(archive_hash.clone()));
                                            ctx_menu.set(None);
                                        }
                                    >
                                        {move || t("archive.menu_commit")}
                                    </button>
                                    <button
                                        class="ctx-item graph-improve"
                                        role="menuitem"
                                        on:click=move |_| {
                                            improve_commit.set(Some(improve_hash.clone()));
                                            ctx_menu.set(None);
                                        }
                                    >
                                        {move || t("improve.menu_commit")}
                                    </button>
                                </div>
                            }
                        })
                }}
                {move || {
                    wip_menu
                        .get()
                        .map(|(x, y)| {
                            view! {
                                <div
                                    class="ctx-backdrop"
                                    on:click=move |_| wip_menu.set(None)
                                    on:contextmenu=move |e: web_sys::MouseEvent| {
                                        e.prevent_default();
                                        wip_menu.set(None);
                                    }
                                ></div>
                                <div
                                    class="ctx-menu wip-ctx-menu"
                                    style=format!("left: {x}px; top: {y}px")
                                    role="menu"
                                >
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| {
                                            wip_selected.set(true);
                                            panel_open.set(true);
                                            wip_menu.set(None);
                                        }
                                    >
                                        {move || t("graph.wip_open")}
                                    </button>
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| {
                                            wip_menu.set(None);
                                            store.set_view(&base.get_value(), RepoView::Changes);
                                        }
                                    >
                                        {move || t("graph.wip_in_changes")}
                                    </button>
                                    <div class="ctx-sep" role="separator"></div>
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| {
                                            wip_menu.set(None);
                                            wip_stash_open.set(true);
                                        }
                                    >
                                        {move || t("graph.wip_stash")}
                                    </button>
                                    <button
                                        class="ctx-item danger graph-wip-discard"
                                        role="menuitem"
                                        on:click=move |_| {
                                            wip_menu.set(None);
                                            let plan = status.with_untracked(|s| s.as_ref().map(discard_plan));
                                            wip_discard.set(plan);
                                        }
                                    >
                                        {move || t("graph.wip_discard")}
                                    </button>
                                </div>
                            }
                        })
                }}
                {move || {
                    wip_discard
                        .get()
                        .map(|plan| {
                            let count = plan.discard.len();
                            let shown = plan
                                .discard
                                .iter()
                                .take(12)
                                .map(|file| view! { <li>{file.clone()}</li> })
                                .collect_view();
                            let more = (count > 12).then(|| {
                                view! { <li>{tf("changed_files.more", &[("n", (count - 12).to_string())])}</li> }
                            });
                            let conflicts = plan.conflicted;
                            let only_conflicts = plan.is_empty();
                            let confirm = move |_| {
                                let Some(plan) = wip_discard.get_untracked() else { return };
                                if plan.is_empty() || discard_busy.get_untracked() {
                                    return;
                                }
                                discard_busy.set(true);
                                let repo = path.get_value();
                                spawn(async move {
                                    let unstaged = if plan.unstage.is_empty() {
                                        Ok(())
                                    } else {
                                        call(Unstage { repo: repo.clone(), paths: plan.unstage }).await
                                    };
                                    let result = match unstaged {
                                        Ok(()) => call(Discard { repo: repo.clone(), paths: plan.discard }).await,
                                        Err(e) => Err(e),
                                    };
                                    match result {
                                        Ok(()) => {
                                            store.success(t("changes.discard_done"), None);
                                            wip_discard.try_set(None);
                                            store.refresh(&repo);
                                            on_changed.run(());
                                        }
                                        Err(e) => store.report(&e, &t("changed_files.discard_failed")),
                                    }
                                    discard_busy.try_set(false);
                                });
                            };
                            view! {
                                <Dialog
                                    title=move || t("graph.wip_discard_title")
                                    on_close=move |()| wip_discard.set(None)
                                    footer=Box::new(move || {
                                        view! {
                                            <button class="btn ghost" on:click=move |_| wip_discard.set(None)>
                                                {move || t("common.cancel")}
                                            </button>
                                            <button
                                                class="btn danger solid graph-wip-discard-confirm"
                                                disabled=move || only_conflicts || discard_busy.get()
                                                on:click=confirm
                                            >
                                                {tp("changed_files.discard_count_one", "changed_files.discard_count_many", count)}
                                            </button>
                                        }
                                            .into_any()
                                    })
                                >
                                    <div class="callout danger">
                                        {move || {
                                            if only_conflicts {
                                                t("graph.wip_discard_only_conflicts")
                                            } else {
                                                t("graph.wip_discard_warning")
                                            }
                                        }}
                                    </div>
                                    {(conflicts > 0 && !only_conflicts).then(|| view! {
                                        <p class="muted text-sm">
                                            {tf("graph.wip_discard_conflicts", &[("n", conflicts.to_string())])}
                                        </p>
                                    })}
                                    <ul class="summary-list mono text-sm">{shown} {more}</ul>
                                    <CommandPreview>
                                        "git reset -q HEAD -- <preparados>\ngit checkout -- <archivos>\ngit clean -f -d -- <archivos nuevos>"
                                    </CommandPreview>
                                </Dialog>
                            }
                        })
                }}
                {move || {
                    wip_stash_open
                        .get()
                        .then(|| {
                            view! {
                                <StashCreateDialog
                                    repo=path.get_value()
                                    on_close=move |()| wip_stash_open.set(false)
                                    on_done=on_changed
                                />
                            }
                        })
                }}
                {move || {
                    drop_menu
                        .get()
                        .map(|(source, target, x, y)| {
                            let current = rows.with_untracked(|rows| {
                                rows.iter()
                                    .flat_map(|r| r.refs.iter())
                                    .find(|rf| rf.is_current && rf.kind == RefKind::Local)
                                    .map(|rf| rf.name.clone())
                            });
                            let short = |s: &str| {
                                if s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit()) {
                                    s[..7].to_string()
                                } else {
                                    s.to_string()
                                }
                            };
                            let items = drop_options(&source, &target, current.as_deref())
                                .into_iter()
                                .map(|opt| {
                                    let enabled = opt.enabled();
                                    let hint = opt
                                        .needs_checkout
                                        .as_ref()
                                        .map(|b| tf("graph.drop_needs_checkout", &[("branch", b.clone())]));
                                    let (label, danger) = match &opt.op {
                                        DropOp::FastForward { branch, to } => (
                                            tf("graph.drop_ff", &[("branch", branch.clone()), ("to", to.clone())]),
                                            false,
                                        ),
                                        DropOp::Merge { source, into } => (
                                            tf("graph.drop_merge", &[("source", source.clone()), ("into", into.clone())]),
                                            false,
                                        ),
                                        DropOp::Rebase { branch, onto } => (
                                            tf("graph.drop_rebase", &[("branch", branch.clone()), ("onto", short(onto))]),
                                            false,
                                        ),
                                        DropOp::Reset { branch, .. } => (
                                            tf("graph.drop_reset", &[("branch", branch.clone())]),
                                            true,
                                        ),
                                    };
                                    let op = opt.op.clone();
                                    let title = hint.clone().unwrap_or_default();
                                    let class = match (danger, enabled) {
                                        (true, true) => "ctx-item danger",
                                        (_, false) => "ctx-item disabled",
                                        _ => "ctx-item",
                                    };
                                    view! {
                                        <button
                                            class=class
                                            role="menuitem"
                                            disabled=!enabled
                                            title=title
                                            on:click=move |_| {
                                                drop_menu.set(None);
                                                match op.clone() {
                                                    DropOp::FastForward { branch, to } => {
                                                        merge_job.set(Some((to, branch, MergeStrategyDto::FfOnly)));
                                                    }
                                                    DropOp::Merge { source, into } => {
                                                        merge_job.set(Some((source, into, MergeStrategyDto::NoFf)));
                                                    }
                                                    DropOp::Rebase { onto, .. } => rebase_onto.set(Some(onto)),
                                                    DropOp::Reset { to, .. } => reset_commit.set(Some(to)),
                                                }
                                            }
                                        >
                                            <span class="ctx-label">{label}</span>
                                            {hint.map(|h| view! { <span class="ctx-hint">{h}</span> })}
                                        </button>
                                    }
                                })
                                .collect_view();
                            view! {
                                <div class="ctx-backdrop" on:click=move |_| drop_menu.set(None)></div>
                                <div
                                    class="ctx-menu drop-menu"
                                    style=format!("left: {x}px; top: {y}px")
                                    role="menu"
                                    aria-label=move || t("graph.drop_menu_aria")
                                    on:keydown=move |e: web_sys::KeyboardEvent| {
                                        if e.key() == "Escape" {
                                            drop_menu.set(None);
                                        }
                                    }
                                >
                                    {items}
                                </div>
                            }
                        })
                }}
                {move || {
                    merge_job
                        .get()
                        .map(|(source, target, strategy)| {
                            view! {
                                <MergeWizard
                                    repo=path.get_value()
                                    source=source
                                    target=target
                                    strategy=strategy
                                    on_close=move |()| merge_job.set(None)
                                    on_done=on_changed
                                />
                            }
                        })
                }}
                {move || {
                    rebase_onto
                        .get()
                        .map(|onto| {
                            view! {
                                <RebaseWizard
                                    repo=path.get_value()
                                    upstream=onto
                                    on_close=move |()| rebase_onto.set(None)
                                    on_done=on_changed
                                />
                            }
                        })
                }}
                {move || {
                    pick_commit
                        .get()
                        .map(|hashes| {
                            view! {
                                <CommitActionWizard
                                    repo=path.get_value()
                                    hashes=hashes
                                    action=Signal::derive(|| CommitAction::CherryPick)
                                    on_close=move |()| pick_commit.set(None)
                                    on_done=on_changed
                                />
                            }
                        })
                }}
                {move || {
                    revert_commit
                        .get()
                        .map(|hashes| {
                            view! {
                                <CommitActionWizard
                                    repo=path.get_value()
                                    hashes=hashes
                                    action=Signal::derive(|| CommitAction::Revert)
                                    on_close=move |()| revert_commit.set(None)
                                    on_done=on_changed
                                />
                            }
                        })
                }}
                {move || {
                    bisect_good
                        .get()
                        .map(|hash| {
                            view! {
                                <crate::screens::bisect::BisectStartWizard
                                    repo=path.get_value()
                                    good=hash
                                    on_close=move |()| bisect_good.set(None)
                                    on_done=on_changed
                                />
                            }
                        })
                }}
                {move || {
                    export_commit
                        .get()
                        .map(|(hash, branch)| {
                            view! {
                                <PatchExportWizard
                                    repo=path.get_value()
                                    commit=hash
                                    branch=branch.unwrap_or_default()
                                    on_close=move |()| export_commit.set(None)
                                />
                            }
                        })
                }}
                {move || {
                    reset_commit
                        .get()
                        .map(|hash| {
                            view! {
                                <ResetWizard
                                    repo=path.get_value()
                                    target=hash
                                    on_close=move |()| reset_commit.set(None)
                                    on_done=on_changed
                                />
                            }
                        })
                }}
                {move || {
                    archive_commit.get().map(|hash| {
                        view! {
                            <ArchiveWizard
                                repo=path.get_value()
                                reference=hash
                                on_close=move |()| archive_commit.set(None)
                            />
                        }
                    })
                }}
                {move || {
                    improve_commit.get().map(|hash| {
                        let short = hash.chars().take(7).collect::<String>();
                        view! {
                            <ImprovementsDialog
                                repo=path.get_value()
                                target=arka_contract::ImprovementTargetDto::Commit { hash }
                                label=short
                                on_close=move |()| improve_commit.set(None)
                            />
                        }
                    })
                }}
            </div>
            <Show when=move || panel_open.get()>
                <Splitter
                    spec=panels::DETAIL
                    value=store.detail_width
                    label=Signal::derive(|| t("graph.panel_resize"))
                    on_change=move |w| store.set_detail_width(w)
                    class="detail-splitter"
                />
            </Show>
            <div
                id="repo-detail-panel"
                class="detail-panel"
                hidden=move || (!panel_open.get()).then_some("")
                // #269: el cajón superpuesto se cierra con Escape (vuelve el foco al historial).
                on:keydown=move |e: web_sys::KeyboardEvent| {
                    // Un Escape que sale de un diálogo en línea o de un campo (el mensaje del
                    // commit del panel WIP) no cierra el cajón: perdería lo escrito.
                    let from_dialog_or_field = e
                        .target()
                        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                        .and_then(|el| el.closest(DRAWER_ESCAPE_IGNORE).ok().flatten())
                        .is_some();
                    let mode = layout.with_untracked(|l| l.detail);
                    if drawer_escape_closes(&e.key(), e.default_prevented(), mode, from_dialog_or_field) {
                        e.prevent_default();
                        close_panel.run(());
                    }
                }
            >
                {move || {
                    if !panel_open.get() {
                        return ().into_any();
                    }
                    if wip_active.get() {
                        return view! {
                            <WipPanel
                                repo=path.get_value()
                                request_repo=base.get_value()
                                status=status
                                on_changed=on_changed
                                on_open_changes=open_changes
                                on_close=close_panel
                            />
                        }
                            .into_any();
                    }
                    // #367: con varios commits elegidos, el panel resume la selección.
                    if multi_hashes.with(|h| h.len() > 1) {
                        return view! {
                            <MultiSelectionPanel
                                rows=rows
                                hashes=multi_hashes
                                on_action=run_multi
                                on_clear=move |()| on_multi.run(MultiEvent::Clear)
                            />
                        }
                            .into_any();
                    }
                    state
                        .selected
                        .get()
                        .map(|hash| {
                            // #364: un stash seleccionado lleva su barra de acciones encima.
                            let stash_bar = stashes.with(|list| stash_by_commit(list, &hash).cloned()).map(|stash| {
                                let repo = path.get_value();
                                ViewFn::from(move || {
                                    view! {
                                        <StashActionsBar
                                            repo=repo.clone()
                                            stash=stash.clone()
                                            stashes=stashes
                                            on_changed=on_changed
                                        />
                                    }
                                })
                            });
                            view! {
                                <CommitDetail
                                    top=stash_bar
                                    repo=path.get_value()
                                    hash=Signal::derive(move || hash.clone())
                                    on_close=close_panel
                                    file=stage_file
                                    diff=stage_diff
                                    parent=stage_parent
                                    files=stage_files
                                />
                            }
                                .into_any()
                        })
                        .unwrap_or_else(|| ().into_any())
                }}
            </div>
        </div>
    }
}
