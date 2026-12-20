//! F-11 (#372): vista central «Historial del archivo» con línea de vida, lista paginada y diff
//! del commit seleccionado. Reutiliza `vc.fileHistory`, `vc.commitFileDiff` y `DiffView`.

use arka_contract::{FileHistoryEntryDto, VcCommitFileDiff, VcFileHistory};
use leptos::prelude::*;
use wasm_bindgen::{JsCast, closure::Closure};

use super::blob_viewer::BlobSides;
use super::diff_view::DiffView;
use super::external_tool::ExternalToolButton;
use super::ui::{Avatar, Empty, Splitter};
use crate::binary_diff::commit_sides;
use crate::file_history_timeline::{
    AxisUnit, HistoryKey, TIMELINE_MIN_GAP, TIMELINE_WIDTH, axis_ticks_for, history_key,
    initial_selection, row_path_label, selected_point, should_load_more, step_selection,
    timeline_points,
};
use crate::file_stage::DiffMode;
use crate::file_tree::ChangeStatus;
use crate::format::{initials, month_short};
use crate::i18n::{t, tf, tp};
use crate::icons::Icon;
use crate::ipc::call;
use crate::panels::FILE_HISTORY;
use crate::store::Store;
use crate::util::{format_date, spawn};

/// Commits por página del historial.
const PAGE: u32 = 30;

fn status_of(entry: &FileHistoryEntryDto) -> ChangeStatus {
    ChangeStatus::from_commit_code(&entry.status)
}

fn diff_path_for(entry: &FileHistoryEntryDto, current: &str) -> String {
    if entry.path.is_empty() {
        current.to_string()
    } else {
        entry.path.clone()
    }
}

#[component]
pub fn FileHistoryView(
    repo: String,
    path: String,
    #[prop(into)] reference: Signal<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_open_commit: Callback<String>,
) -> impl IntoView {
    let store = Store::get();
    let list_width = RwSignal::new(
        FILE_HISTORY.parse_width(crate::store::load_pref(&FILE_HISTORY.width_key()).as_deref()),
    );
    let repo = StoredValue::new(repo);
    let path = StoredValue::new(path);
    let rows = RwSignal::new(Vec::<FileHistoryEntryDto>::new());
    let has_more = RwSignal::new(false);
    let loading = RwSignal::new(true);
    let loading_more = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let selected = RwSignal::new(None::<usize>);
    let diff = RwSignal::new(None::<String>);
    let diff_loading = RwSignal::new(false);
    let diff_error = RwSignal::new(None::<String>);
    let mode = RwSignal::new(DiffMode::Unified);
    let seq = StoredValue::new(0u64);
    let diff_seq = StoredValue::new(0u64);
    let root_ref = NodeRef::<leptos::html::Section>::new();

    // Foco al abrir: Escape y las flechas funcionan sin hacer clic.
    Effect::new(move |_| {
        if let Some(el) = root_ref.get() {
            let _ = el.focus();
        }
    });

    let load = move |reset: bool, notify: bool| {
        if !reset && (loading_more.get_untracked() || !has_more.get_untracked()) {
            return;
        }
        let skip = if reset {
            0
        } else {
            rows.with_untracked(Vec::len) as u32
        };
        let id = seq.with_value(|n| n + 1);
        seq.set_value(id);
        if reset {
            loading.set(true);
            error.set(None);
        } else {
            loading_more.set(true);
        }
        let query_repo = repo.get_value();
        let query_path = path.get_value();
        spawn(async move {
            let result = call(VcFileHistory {
                repo: query_repo,
                path: query_path,
                skip,
                limit: PAGE,
            })
            .await;
            if seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            match result {
                Ok(page) => {
                    let (new_rows, more) = (page.rows, page.has_more);
                    if reset {
                        let len = new_rows.len();
                        if rows.try_set(new_rows).is_some() {
                            return;
                        }
                        selected.try_set(initial_selection(len));
                    } else {
                        rows.try_update(|list| list.extend(new_rows));
                    }
                    has_more.try_set(more);
                }
                Err(e) => {
                    if reset {
                        rows.try_set(Vec::new());
                        selected.try_set(None);
                        error.try_set(Some(e.message.clone()));
                    }
                    if notify {
                        store.report(&e, &t("file_history.load_failed"));
                    }
                }
            }
            loading.try_set(false);
            loading_more.try_set(false);
        });
    };

    Effect::new(move |_| {
        load(true, true);
    });

    // Al llegar al final de la página se pide la siguiente (también desde la línea de vida).
    Effect::new(move |_| {
        let selected_now = selected.get();
        let loaded = rows.with(Vec::len);
        let more = has_more.get();
        if should_load_more(selected_now, loaded, more) && !loading.get() && !loading_more.get() {
            load(false, true);
        }
    });

    // Diff del commit seleccionado, con la ruta que tenía el archivo en ese commit.
    Effect::new(move |_| {
        let index = selected.get();
        let entry = index.and_then(|i| rows.with_untracked(|rows| rows.get(i).cloned()));
        let id = diff_seq.with_value(|n| n + 1);
        diff_seq.set_value(id);
        diff.set(None);
        diff_error.set(None);
        let Some(entry) = entry else {
            diff_loading.set(false);
            return;
        };
        diff_loading.set(true);
        let query_repo = repo.get_value();
        let query_path = diff_path_for(&entry, &path.get_value());
        let hash = entry.hash;
        spawn(async move {
            let result = call(VcCommitFileDiff {
                repo: query_repo,
                hash,
                path: query_path,
                parent: None,
            })
            .await;
            if diff_seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            match result {
                Ok(data) => {
                    diff.try_set(Some(data));
                }
                Err(e) => {
                    diff_error.try_set(Some(e.message));
                }
            }
            diff_loading.try_set(false);
        });
    });

    let navigate = move |delta| {
        let len = rows.with_untracked(Vec::len);
        let next = step_selection(selected.get_untracked(), len, delta);
        selected.set(next);
        if delta > 0
            && should_load_more(next, len, has_more.get_untracked())
            && !loading_more.get_untracked()
        {
            load(false, true);
        }
    };
    let on_keydown = move |e: web_sys::KeyboardEvent| {
        if e.default_prevented() || e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        match history_key(&e.key()) {
            Some(HistoryKey::Close) => on_close.run(()),
            Some(HistoryKey::Older) => navigate(1),
            Some(HistoryKey::Newer) => navigate(-1),
            Some(HistoryKey::First) => {
                let len = rows.with_untracked(Vec::len);
                selected.set(initial_selection(len));
            }
            Some(HistoryKey::Last) => {
                let len = rows.with_untracked(Vec::len);
                selected.set((len > 0).then_some(len - 1));
            }
            None => return,
        }
        e.prevent_default();
        e.stop_propagation();
    };

    // El panel cambia de ancho incluso sin redimensionar la ventana (laterales).
    let track = NodeRef::<leptos::html::Div>::new();
    let track_width = RwSignal::new(TIMELINE_WIDTH);
    Effect::new(move |_| {
        let Some(el) = track.get() else { return };
        let target = el.clone();
        let measure = move || {
            let width = f64::from(target.client_width());
            if width > 0.0 && track_width.get_untracked() != width {
                track_width.set(width);
            }
        };
        measure();
        let cb = Closure::<dyn FnMut()>::new(measure);
        if let Ok(observer) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            observer.observe(&el);
            let handle = StoredValue::new_local((observer, cb));
            on_cleanup(move || handle.with_value(|(observer, _)| observer.disconnect()));
        }
    });
    let points = Memo::new(move |_| {
        rows.with(|rows| timeline_points(rows, track_width.get(), TIMELINE_MIN_GAP))
    });
    let ticks = Memo::new(move |_| rows.with(|rows| axis_ticks_for(rows)));
    let active_point =
        Memo::new(move |_| points.with(|points| selected_point(points, selected.get())));

    let current_path = path.get_value();
    let current_path_for_list = current_path.clone();
    let current_path_for_title = current_path.clone();

    view! {
        <section
            class="file-history-view"
            node_ref=root_ref
            tabindex="-1"
            aria-label=move || t("file_history.title")
            on:keydown=on_keydown
        >
            <header class="file-history-head">
                <button
                    class="btn ghost sm fh-close"
                    type="button"
                    title=move || format!("{} (Esc)", t("file_history.title"))
                    aria-label=move || tf("file_history.close", &[("title", t("file_history.title"))])
                    on:click=move |_| on_close.run(())
                >
                    <Icon name="chevron-left" />
                </button>
                <span class="fh-title-icon"><Icon name="history" /></span>
                <strong class="file-history-title">{move || t("repo.history")}</strong>
                <span class="file-history-path mono ellipsis" title=current_path_for_title.clone()>
                    {current_path.clone()}
                </span>
                <span class="grow"></span>
                <span class="file-history-ref mono ellipsis" title=move || reference.get()>
                    <Icon name="branch" />
                    {move || reference.get()}
                </span>
                <button
                    class="btn ghost sm icon-only"
                    type="button"
                    title=move || tf("file_history.close", &[("title", t("file_history.title"))])
                    aria-label=move || tf("file_history.close", &[("title", t("file_history.title"))])
                    on:click=move |_| on_close.run(())
                >
                    <Icon name="close" />
                </button>
            </header>

            <div class="file-history-lifeline">
                <div class="fh-journey">
                    <span class="fh-count"><Icon name="commit" />
                        {move || tp("graph.commits_one", "graph.commits_many", rows.with(Vec::len))}
                    </span>
                    <span class="fh-date-range">{move || rows.with(|all| {
                        let date = |row: &FileHistoryEntryDto| format_date(&row.date).split(',').next().unwrap_or_default().to_owned();
                        match (all.last(), all.first()) {
                            (Some(first), Some(last)) if date(first) != date(last) => format!("{} – {}", date(first), date(last)),
                            (Some(first), _) => date(first),
                            _ => String::new(),
                        }
                    })}</span>
                    <span class="grow"></span>
                    <button class="icon-btn fh-older" type="button" on:click=move |_| navigate(1)
                        disabled=move || selected.get().is_none_or(|i| i + 1 >= rows.with(Vec::len) && !has_more.get())
                        title=move || t("file_history.older") aria-label=move || t("file_history.older")>
                        <Icon name="chevron-left" />
                    </button>
                    <span class="fh-index">{move || format!("{} / {}", selected.get().map_or(0, |i| rows.with(Vec::len).saturating_sub(i)), rows.with(Vec::len))}</span>
                    <button class="icon-btn fh-newer" type="button" on:click=move |_| navigate(-1)
                        disabled=move || selected.get().unwrap_or_default() == 0
                        title=move || t("file_history.newer") aria-label=move || t("file_history.newer")>
                        <Icon name="chevron-right" />
                    </button>
                </div>
                <div class="fh-axis" aria-hidden="true">
                    {move || {
                        let ticks_now = ticks.get();
                        let show_months = ticks_now.len() as f64 * 46.0 < track_width.get();
                        let mut last_label = -60.0;
                        ticks_now
                            .into_iter()
                            .map(|tick| {
                                let x = tick.ratio * track_width.get();
                                let mut label = match tick.unit {
                                    AxisUnit::Year => tick.year.to_string(),
                                    AxisUnit::Month if show_months => month_short(tick.month).to_string(),
                                    AxisUnit::Month => String::new(),
                                };
                                if x - last_label < 46.0 {
                                    label.clear();
                                } else if !label.is_empty() {
                                    last_label = x;
                                }
                                let class = match tick.unit {
                                    AxisUnit::Year => "fh-tick year",
                                    AxisUnit::Month => "fh-tick month",
                                };
                                view! {
                                    <span class=class style=format!("left: {:.4}%", tick.ratio * 100.0)>
                                        <span class="fh-tick-label">{label}</span>
                                    </span>
                                }
                            })
                            .collect_view()
                    }}
                </div>
                <div
                    class="fh-track" node_ref=track
                    style=move || {
                        let ratio = active_point.get().and_then(|i| points.with(|items| items.get(i).map(|p| p.ratio))).unwrap_or(0.0);
                        format!("--progress: {:.4}%", ratio * 100.0)
                    }
                    role="listbox"
                    tabindex="0"
                    aria-label=move || t("file_history.lifeline_aria")
                    aria-activedescendant=move || {
                        let active = active_point.get();
                        active
                            .and_then(|i| {
                                points.with(|points| {
                                    points.get(i).map(|p| format!("fh-point-{}", p.primary))
                                })
                            })
                            .unwrap_or_default()
                    }
                >
                    {move || {
                        let active = active_point.get();
                        points
                            .get()
                            .into_iter()
                            .enumerate()
                            .map(|(point_index, point)| {
                                let visible = selected.get().filter(|i| point.contains(*i)).unwrap_or(point.primary);
                                let entry = rows.with_untracked(|rows| rows.get(visible).cloned());
                                let Some(entry) = entry else {
                                    return ().into_any();
                                };
                                let primary = point.primary;
                                let count = point.count();
                                let author = entry.author_name.clone();
                                let email = entry.author_email.clone();
                                let date = format_date(&entry.date);
                                let hash = entry.short_hash.clone();
                                let summary = entry.summary.clone();
                                let label_args = [
                                    ("summary", summary.clone()),
                                    ("author", author.clone()),
                                    ("date", date.clone()),
                                    ("hash", hash.clone()),
                                ];
                                let aria = if count > 1 {
                                    let mut args = label_args.to_vec();
                                    args.push(("n", count.to_string()));
                                    tf("file_history.point_group_aria", &args)
                                } else {
                                    tf("file_history.point_aria", &label_args)
                                };
                                let active_now = active == Some(point_index);
                                let class = if active_now {
                                    "fh-point selected"
                                } else {
                                    "fh-point"
                                };
                                let spoken = format!("{} · {}", initials(&author), aria);
                                view! {
                                    <button
                                        id=format!("fh-point-{primary}")
                                        data-hash=rows.with_untracked(|all| all[primary].hash.clone())
                                        type="button"
                                        role="option"
                                        aria-selected=active_now.to_string()
                                        title=aria
                                        class=class
                                        style=format!("left: {:.4}%", point.ratio * 100.0)
                                        on:click=move |_| selected.set(Some(primary))
                                    >
                                        <span class="sr-only">{spoken}</span>
                                        <Avatar name=author email=email size=26 />
                                        {active_now
                                            .then(|| {
                                                view! {
                                                    <span class="fh-point-indicator" aria-hidden="true"></span>
                                                }
                                            })}
                                        {(count > 1)
                                            .then(|| {
                                                view! {
                                                    <span class="fh-point-count" aria-hidden="true">
                                                        {count}
                                                    </span>
                                                }
                                            })}
                                    </button>
                                }
                                .into_any()
                            })
                            .collect_view()
                    }}
                </div>
            </div>

            <div class="file-history-columns" style=move || format!("--list-width: {}px", list_width.get())>
                <aside class="fh-list-pane">
                    {move || {
                        let current_path_for_list = current_path_for_list.clone();
                        if loading.get() && rows.with(Vec::is_empty) {
                            return view! { <Empty title=move || t("file_history.loading") /> }
                                .into_any();
                        }
                        if let Some(message) = error.get() {
                            return view! {
                                <div class="callout danger fh-error" role="alert">
                                    <div>
                                        <strong>{move || t("file_history.load_failed")}</strong>
                                        <div class="muted">{message}</div>
                                    </div>
                                </div>
                            }
                            .into_any();
                        }
                        if rows.with(Vec::is_empty) {
                            return view! {
                                <Empty icon="list" title=move || t("file_history.no_commits")>
                                    <span class="muted">
                                        {move || t("file_history.no_commits_hint")}
                                    </span>
                                </Empty>
                            }
                            .into_any();
                        }
                        view! {
                            <div
                                class="fh-list"
                                role="listbox"
                                aria-label=move || t("file_history.list_aria")
                            >
                                {move || {
                                    rows.get()
                                        .into_iter()
                                        .enumerate()
                                        .map(|(index, row)| {
                                            let change = status_of(&row);
                                            let selected_now = selected.get() == Some(index);
                                            let date = format_date(&row.date);
                                            let aria = tf(
                                                "file_history.row_aria",
                                                &[
                                                    ("summary", row.summary.clone()),
                                                    ("author", row.author_name.clone()),
                                                    ("date", date.clone()),
                                                    ("hash", row.short_hash.clone()),
                                                    ("status", change.label().to_string()),
                                                ],
                                            );
                                            let path_label = row_path_label(&row, &current_path_for_list)
                                                .map(str::to_string);
                                            let previous_path =
                                                row.previous_path.clone().filter(|p| !p.is_empty());
                                            view! {
                                                <button
                                                    id=format!("fh-row-{index}")
                                                    data-hash=row.hash.clone()
                                                    type="button"
                                                    role="option"
                                                    aria-selected=selected_now.to_string()
                                                    title=aria.clone()
                                                    class=if selected_now { "fh-row selected" } else { "fh-row" }
                                                    on:click=move |_| selected.set(Some(index))
                                                >
                                                    <span class="sr-only">
                                                        {format!(
                                                            "{} · {} · {}",
                                                            initials(&row.author_name),
                                                            aria,
                                                            change.code(),
                                                        )}
                                                    </span>
                                                    <Avatar
                                                        name=row.author_name.clone()
                                                        email=row.author_email.clone()
                                                        size=28
                                                    />
                                                    <span class="fh-row-text">
                                                        <span class="fh-row-summary ellipsis">
                                                            {row.summary.clone()}
                                                        </span>
                                                        <span class="fh-row-meta">
                                                            <span class="ellipsis">{row.author_name.clone()}</span>
                                                            <span class="mono">{row.short_hash.clone()}</span>
                                                            <span class="fh-row-date">{date.clone()}</span>
                                                        </span>
                                                        {path_label
                                                            .map(|path| {
                                                                view! {
                                                                    <span class="fh-row-path mono" title=path.clone()>
                                                                        {path.clone()}
                                                                    </span>
                                                                }
                                                            })}
                                                        {previous_path
                                                            .map(|path| {
                                                                view! {
                                                                    <span class="fh-row-rename">
                                                                        <Icon name="swap" />
                                                                        {tf(
                                                                            "file_history.renamed_from",
                                                                            &[("path", path.clone())],
                                                                        )}
                                                                    </span>
                                                                }
                                                            })}
                                                    </span>
                                                    <span
                                                        class=format!("st {}", change.css())
                                                        title=change.label().to_string()
                                                    >
                                                        {change.code()}
                                                    </span>
                                                </button>
                                            }
                                        })
                                        .collect_view()
                                }}
                            </div>
                            <Show when=move || has_more.get()>
                                <div class="fh-load-more">
                                    <button
                                        class="btn sm fh-load-more-btn"
                                        type="button"
                                        disabled=move || loading_more.get()
                                        on:click=move |_| load(false, true)
                                    >
                                        <Show when=move || loading_more.get()>
                                            <span class="spinner"></span>
                                        </Show>
                                        {move || t("file_history.load_more")}
                                    </button>
                                </div>
                            </Show>
                        }
                        .into_any()
                    }}
                </aside>

                <Splitter
                    spec=FILE_HISTORY value=list_width class="fh-splitter"
                    label=move || t("file_history.resize")
                    on_change=move |width: u32| {
                        list_width.set(width);
                        crate::store::save_pref(&FILE_HISTORY.width_key(), &width.to_string());
                    }
                />
                <section class="fh-diff-pane" aria-label=move || t("file_history.diff_aria")>
                    {move || {
                        let Some(index) = selected.get() else {
                            return view! { <Empty title=move || t("diff_view.select_file") /> }
                                .into_any();
                        };
                        let Some(entry) = rows.with(|rows| rows.get(index).cloned()) else {
                            return view! { <Empty title=move || t("diff_view.select_file") /> }
                                .into_any();
                        };
                        let change = status_of(&entry);
                        let title = entry.summary.clone();
                        let meta = format!(
                            "{} · {} · {}",
                            entry.author_name,
                            format_date(&entry.date),
                            entry.short_hash
                        );
                        let tool_path = diff_path_for(&entry, &current_path);
                        let open_hash = entry.hash.clone();
                        let blob_hash = entry.hash.clone();
                        view! {
                            <div class="fh-diff-head">
                                <div class="fh-diff-meta">
                                    <span class="row" style="gap: 6px">
                                        <span
                                            class=format!("st {}", change.css())
                                            title=change.label().to_string()
                                        >
                                            {change.code()}
                                        </span>
                                        <strong class="ellipsis">{title}</strong>
                                    </span>
                                    <span class="muted ellipsis">{meta}</span>
                                </div>
                                <div class="fh-diff-tools">
                                    <div
                                        class="segmented"
                                        role="radiogroup"
                                        aria-label=move || t("file_stage.mode")
                                    >
                                        <button
                                            type="button"
                                            class="segmented-option"
                                            role="radio"
                                            aria-checked=move || (mode.get() == DiffMode::Unified).to_string()
                                            on:click=move |_| mode.set(DiffMode::Unified)
                                        >
                                            {move || t("file_stage.unified")}
                                        </button>
                                        <button
                                            type="button"
                                            class="segmented-option"
                                            role="radio"
                                            aria-checked=move || (mode.get() == DiffMode::Split).to_string()
                                            title="S"
                                            on:click=move |_| mode.set(DiffMode::Split)
                                        >
                                            {move || t("file_stage.split")}
                                        </button>
                                    </div>
                                    <ExternalToolButton
                                        repo=repo.get_value()
                                        path=tool_path
                                        commit=Some(entry.hash.clone())
                                        parent=None
                                    />
                                    <button
                                        class="btn ghost sm fh-open-commit"
                                        aria-label=move || t("file_history.view_in_history")
                                        type="button"
                                        title=move || t("file_history.view_in_history")
                                        on:click=move |_| on_open_commit.run(open_hash.clone())
                                    >
                                        <span class="icon"><Icon name="branch" /></span>
                                        <span class="fh-open-label">{move || t("file_history.view_in_history")}</span>
                                    </button>
                                </div>
                            </div>
                            {move || {
                                diff_error
                                    .get()
                                    .map(|message| {
                                        view! {
                                            <div class="callout danger fh-diff-error" role="alert">
                                                <div>
                                                    <strong>{move || t("file_history.diff_failed")}</strong>
                                                    <div class="muted">{message}</div>
                                                </div>
                                            </div>
                                        }
                                    })
                            }}
                            <div class="fh-diff-body">
                                <DiffView
                                    diff=diff
                                    loading=Signal::derive(move || diff_loading.get())
                                    repo=repo.get_value()
                                    mode=mode
                                    blobs=Signal::derive(move || {
                                        let (old, new) = commit_sides(&blob_hash, None);
                                        Some(BlobSides {
                                            repo: repo.get_value(),
                                            old,
                                            new,
                                        })
                                    })
                                />
                            </div>
                        }
                        .into_any()
                    }}
                </section>
            </div>
        </section>
    }
}
