//! Panel de archivos cambiados (#94): árbol reutilizable para commits y working tree.
//!
//! La lógica de agrupación vive en [`crate::file_tree`]; este módulo solo pinta el árbol,
//! el filtro, los estados vacíos y las acciones de staging/descarte.

use std::collections::HashSet;

use arka_contract::{Discard, Stage, StatusDto, Unstage};
use leptos::attr::any_attribute::IntoAnyAttribute;
use leptos::prelude::*;
use leptos::tachys::html::attribute::custom::custom_attribute;

use crate::action_tone::Tone;
use crate::components::commit_form::CommitForm;
use crate::components::ui::{CommandPreview, Dialog, PanelClose};
use crate::dialog_kind::DialogKind;
use crate::file_tree::{ChangeStatus, FileTree, TreeFile, TreeRow, wip_groups};
use crate::i18n::{t, tf, tp};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::{copy_to_clipboard, spawn};
use crate::wip_sections::WipSection as WipKind;

fn sanitize_id(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

fn reveal(dom_id: &str) {
    if let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(dom_id))
    {
        element.scroll_into_view_with_bool(false);
    }
}

fn focus_row(focus: RwSignal<Option<String>>, prefix: &str, key: &str) {
    focus.set(Some(key.to_string()));
    reveal(&format!("{prefix}-{}", sanitize_id(key)));
}

fn toggle_dir(collapsed: RwSignal<HashSet<String>>, path: &str) {
    collapsed.update(|set| {
        if !set.remove(path) {
            set.insert(path.to_string());
        }
    });
}

/// Barra de filtro y expandir/contraer compartida por commits y WIP.
#[component]
pub fn FilesToolbar(
    #[prop(into)] files: Signal<Vec<TreeFile>>,
    filter: RwSignal<String>,
    collapsed: RwSignal<HashSet<String>>,
    /// #338: otros estados de carpetas que expanden/contraen a la vez (secciones del WIP).
    #[prop(optional)]
    also: Vec<RwSignal<HashSet<String>>>,
) -> impl IntoView {
    let tree = Memo::new(move |_| FileTree::build(files.get()));
    let targets = StoredValue::new(std::iter::once(collapsed).chain(also).collect::<Vec<_>>());
    let expand_all = move |_| {
        targets.with_value(|targets| targets.iter().for_each(|set| set.set(HashSet::new())));
    };
    let collapse_all = move |_| {
        let keys: HashSet<String> = tree.with(|tree| tree.dir_keys().into_iter().collect());
        targets.with_value(|targets| targets.iter().for_each(|set| set.set(keys.clone())));
    };
    view! {
        <div class="files-toolbar" role="toolbar" aria-label=move || t("changed_files.tools_aria")>
            <span class="icon files-toolbar-icon" aria-hidden="true"><Icon name="search" /></span>
            <input
                class="input files-filter"
                type="search"
                placeholder=move || t("changed_files.filter_placeholder")
                aria-label=move || t("changed_files.filter_aria")
                prop:value=move || filter.get()
                on:input=move |event| filter.set(event_target_value(&event))
            />
            <span class="grow"></span>
            <button
                class="btn ghost sm"
                type="button"
                title=move || t("changed_files.expand_all")
                aria-label=move || t("changed_files.expand_all")
                on:click=expand_all
            >
                <span class="icon" aria-hidden="true"><Icon name="chevron-down" /></span>
            </button>
            <button
                class="btn ghost sm"
                type="button"
                title=move || t("changed_files.collapse_all")
                aria-label=move || t("changed_files.collapse_all")
                on:click=collapse_all
            >
                <span class="icon" aria-hidden="true"><Icon name="chevron-right" /></span>
            </button>
        </div>
    }
}

/// Árbol de archivos con navegación por teclado (`role="tree"`).
#[component]
pub fn FilesPanel(
    #[prop(into)] files: Signal<Vec<TreeFile>>,
    #[prop(into)] filter: Signal<String>,
    collapsed: RwSignal<HashSet<String>>,
    #[prop(into)] selected: Signal<Option<String>>,
    #[prop(into)] on_open: Callback<String>,
    #[prop(optional, into)] on_context: Option<Callback<(String, f64, f64)>>,
    #[prop(optional, into)] on_toggle: Option<Callback<String>>,
    #[prop(optional, into)] on_discard: Option<Callback<String>>,
    /// Archivos ya revisados (modal de revisión): se atenúan y llevan un ✓.
    #[prop(optional, into)]
    viewed: Signal<HashSet<String>>,
    #[prop(into)] id: String,
    #[prop(optional, into)] empty_label: Option<String>,
) -> impl IntoView {
    let tree = Memo::new(move |_| FileTree::build(files.get()));
    let rows = Memo::new(move |_| tree.with(|tree| tree.rows(&collapsed.get(), &filter.get())));
    let focus = RwSignal::new(None::<String>);
    let row_prefix = id.clone();
    let key_prefix = row_prefix.clone();
    let help_id = format!("{id}-help");
    let active_id = {
        let row_prefix = row_prefix.clone();
        Memo::new(move |_| {
            let rows = rows.get();
            let key = focus
                .get()
                .filter(|key| rows.iter().any(|row| &row.key == key))
                .or_else(|| {
                    selected.get().and_then(|path| {
                        rows.iter()
                            .find(|row| row.file.as_ref().is_some_and(|file| file.path == path))
                            .map(|row| row.key.clone())
                    })
                })
                .or_else(|| rows.first().map(|row| row.key.clone()));
            key.map(|key| format!("{row_prefix}-{}", sanitize_id(&key)))
        })
    };
    let default_empty = empty_label.unwrap_or_else(|| t("changed_files.no_files"));
    let empty_text = Callback::new(move |()| {
        if filter.get().trim().is_empty() {
            default_empty.clone()
        } else {
            t("changed_files.no_match")
        }
    });
    let on_key = move |event: web_sys::KeyboardEvent| {
        let key = event.key();
        if !matches!(
            key.as_str(),
            "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight" | "Home" | "End" | "Enter" | " "
        ) {
            return;
        }
        let visible = rows.get_untracked();
        if visible.is_empty() {
            return;
        }
        event.prevent_default();
        let current = focus
            .get_untracked()
            .and_then(|key| visible.iter().position(|row| row.key == key))
            .or_else(|| {
                selected.get_untracked().and_then(|path| {
                    visible
                        .iter()
                        .position(|row| row.file.as_ref().is_some_and(|file| file.path == path))
                })
            })
            .unwrap_or(0);
        let row = &visible[current];
        match key.as_str() {
            "ArrowDown" => {
                let next = (current + 1).min(visible.len() - 1);
                focus_row(focus, &key_prefix, &visible[next].key);
            }
            "ArrowUp" => {
                focus_row(focus, &key_prefix, &visible[current.saturating_sub(1)].key);
            }
            "Home" => focus_row(focus, &key_prefix, &visible[0].key),
            "End" => focus_row(focus, &key_prefix, &visible[visible.len() - 1].key),
            "ArrowRight" if row.is_dir() => {
                if !row.expanded {
                    toggle_dir(collapsed, &row.path);
                } else if let Some(child) = visible
                    .get(current + 1)
                    .filter(|child| child.depth == row.depth + 1)
                {
                    focus_row(focus, &key_prefix, &child.key);
                }
            }
            "ArrowLeft" if row.is_dir() && row.expanded => {
                toggle_dir(collapsed, &row.path);
            }
            "ArrowLeft" => {
                if row.depth > 0
                    && let Some(parent) = visible[..current]
                        .iter()
                        .rposition(|candidate| candidate.depth + 1 == row.depth)
                {
                    focus_row(focus, &key_prefix, &visible[parent].key);
                }
            }
            "Enter" if row.is_dir() => toggle_dir(collapsed, &row.path),
            "Enter" => {
                if let Some(file) = &row.file {
                    on_open.run(file.path.clone());
                }
            }
            " " if row.is_dir() => toggle_dir(collapsed, &row.path),
            " " => {
                if let Some(file) = &row.file {
                    match on_toggle {
                        Some(toggle) => toggle.run(file.path.clone()),
                        None => on_open.run(file.path.clone()),
                    }
                }
            }
            _ => {}
        }
    };

    view! {
        <div
            class="file-tree"
            role="tree"
            tabindex="0"
            aria-label=move || t("changed_files.tree_aria")
            aria-describedby=help_id.clone()
            aria-activedescendant=move || active_id.get().unwrap_or_default()
            on:keydown=on_key
        >
            <p id=help_id.clone() class="sr-only">
                {move || t("changed_files.tree_help")}
            </p>
            <Show when=move || rows.with(Vec::is_empty)>
                <p class="file-tree-empty muted">{move || empty_text.run(())}</p>
            </Show>
            <For
                each=move || rows.get()
                key=|row| row.key.clone()
                children=move |row| row_view(row, row_prefix.clone(), focus, selected, on_open, on_context, on_toggle, on_discard, viewed, collapsed)
            />
        </div>
    }
}

#[allow(clippy::too_many_arguments)]
fn row_view(
    row: TreeRow,
    prefix: String,
    focus: RwSignal<Option<String>>,
    selected: Signal<Option<String>>,
    on_open: Callback<String>,
    on_context: Option<Callback<(String, f64, f64)>>,
    on_toggle: Option<Callback<String>>,
    on_discard: Option<Callback<String>>,
    viewed: Signal<HashSet<String>>,
    collapsed: RwSignal<HashSet<String>>,
) -> AnyView {
    let key = row.key.clone();
    let dom_id = format!("{prefix}-{}", sanitize_id(&key));
    let depth = row.depth;
    let display_path = row.path.clone();
    let is_dir = row.is_dir();
    let class = {
        let key = key.clone();
        let display_path = display_path.clone();
        move || {
            let focused = focus.with(|current| current.as_deref() == Some(key.as_str()));
            let is_selected =
                selected.with(|selected| selected.as_deref() == Some(display_path.as_str()));
            format!(
                "file-tree-row {}{}",
                if is_dir { "dir " } else { "" },
                if focused {
                    "focused"
                } else if is_selected {
                    "selected"
                } else {
                    ""
                }
            )
        }
    };
    if is_dir {
        let expanded = row.expanded;
        let name = row.name.clone();
        let files = row.files;
        let additions = row.additions;
        let deletions = row.deletions;
        let toggle_key = key.clone();
        let toggle_path = display_path.clone();
        let click_prefix = prefix.clone();
        let context_key = key.clone();
        let context_path = display_path.clone();
        let context_prefix = prefix.clone();
        return view! {
            <div
                id=dom_id
                role="treeitem"
                {..custom_attribute("aria-level", (depth + 1).to_string()).into_any_attr()}
                aria-expanded=expanded.to_string()
                class=class
                style=format!("padding-left: {}px", 8 + depth * 14)
                on:click=move |_| {
                    focus_row(focus, &click_prefix, &toggle_key);
                    toggle_dir(collapsed, &toggle_path);
                }
                on:contextmenu=move |event: web_sys::MouseEvent| {
                    if let Some(context) = on_context {
                        event.prevent_default();
                        focus_row(focus, &context_prefix, &context_key);
                        context.run((
                            context_path.clone(),
                            f64::from(event.client_x()),
                            f64::from(event.client_y()),
                        ));
                    }
                }
            >
                <span class="file-tree-twisty" aria-hidden="true">
                    <Icon name=if expanded { "chevron-down" } else { "chevron-right" } />
                </span>
                <span class="file-tree-folder" aria-hidden="true"><Icon name="folder" /></span>
                <span class="file-tree-name ellipsis" title=display_path>{name}</span>
                <span class="grow"></span>
                <span class="muted file-tree-count" title=move || t("changed_files.folder_count")>{files}</span>
                <Show when=move || { additions > 0 }>
                    <span class="file-tree-added">"+" {additions}</span>
                </Show>
                <Show when=move || { deletions > 0 }>
                    <span class="file-tree-removed">"−" {deletions}</span>
                </Show>
            </div>
        }
        .into_any();
    }

    let file = row
        .file
        .clone()
        .unwrap_or_else(|| TreeFile::new(row.path.clone(), ChangeStatus::Modified));
    let status = file.status;
    let title = match &file.original_path {
        Some(original) => format!("{original} → {}", file.path),
        None => file.path.clone(),
    };
    let label = file.display_name();
    let additions = file.additions;
    let deletions = file.deletions;
    let staged = file.staged;
    let click_key = key.clone();
    let click_path = display_path.clone();
    let click_prefix = prefix.clone();
    let context_key = key.clone();
    let context_path = display_path.clone();
    let context_prefix = prefix.clone();
    let toggle_path = display_path.clone();
    let discard_path = display_path.clone();
    let selected_path = display_path.clone();
    let viewed_path = display_path.clone();
    let is_viewed = Memo::new(move |_| viewed.with(|viewed| viewed.contains(&viewed_path)));
    let is_selected =
        move || selected.with(|selected| selected.as_deref() == Some(selected_path.as_str()));
    let toggle_icon = if staged == Some(true) {
        "arrow-down"
    } else {
        "plus"
    };
    let toggle_label = if staged == Some(true) {
        t("changed_files.unstage_file")
    } else {
        t("changed_files.stage_file")
    };
    view! {
        <div
            id=dom_id
            role="treeitem"
            {..custom_attribute("aria-level", (depth + 1).to_string()).into_any_attr()}
            aria-selected=move || is_selected().to_string()
            class=class
            class:viewed=is_viewed
            style=format!("padding-left: {}px", 8 + depth * 14)
            on:click=move |_| {
                focus_row(focus, &click_prefix, &click_key);
                on_open.run(click_path.clone());
            }
            on:contextmenu=move |event: web_sys::MouseEvent| {
                if let Some(context) = on_context {
                    event.prevent_default();
                    focus_row(focus, &context_prefix, &context_key);
                    context.run((
                        context_path.clone(),
                        f64::from(event.client_x()),
                        f64::from(event.client_y()),
                    ));
                }
            }
        >
            <span class="file-tree-twisty" aria-hidden="true"></span>
            <span
                class=format!("st {}", status.css())
                title=move || status.label()
                aria-hidden="true"
            >
                {status.code()}
            </span>
            <span class="file-tree-name mono ellipsis" title=title.clone()>{label}</span>
            <span class="sr-only">
                {
                    let path = row.path.clone();
                    move || tf("changed_files.file_status", &[("status", status.label().to_string()), ("path", path.clone())])
                }
            </span>
            <span class="grow"></span>
            <Show when=move || is_viewed.get()>
                <span class="file-tree-viewed" title=move || t("commit_review.viewed")>
                    <Icon name="check" />
                    <span class="sr-only">{move || t("commit_review.viewed")}</span>
                </span>
            </Show>
            <Show when=move || { additions > 0 }>
                <span class="file-tree-added" title=move || t("changed_files.added_lines")>"+" {additions}</span>
            </Show>
            <Show when=move || { deletions > 0 }>
                <span class="file-tree-removed" title=move || t("changed_files.removed_lines")>"−" {deletions}</span>
            </Show>
            {on_toggle
                .map(|toggle| {
                    let path = toggle_path.clone();
                    view! {
                        <button
                            class="btn ghost sm file-tree-action"
                            type="button"
                            title=toggle_label
                            aria-label=tf("changed_files.file_status", &[("status", t("changed_files.stage_file")), ("path", path.clone())])
                            on:click=move |event| {
                                event.stop_propagation();
                                toggle.run(path.clone());
                            }
                        >
                            <span class="icon" aria-hidden="true"><Icon name=toggle_icon /></span>
                        </button>
                    }
                })}
            {on_discard
                .filter(|_| staged != Some(true))
                .map(|discard| {
                    let path = discard_path.clone();
                    view! {
                        <button
                            class="btn ghost sm file-tree-action danger"
                            type="button"
                            title=move || t("changed_files.discard")
                            aria-label=tf("changed_files.discard_aria", &[("path", path.clone())])
                            on:click=move |event| {
                                event.stop_propagation();
                                discard.run(path.clone());
                            }
                        >
                            <span class="icon" aria-hidden="true"><Icon name="swap" /></span>
                        </button>
                    }
                })}
        </div>
    }
    .into_any()
}

/// Panel de archivos del commit seleccionado en el Historial.
#[component]
pub fn CommitFilesPanel(
    #[prop(into)] files: Signal<Vec<TreeFile>>,
    #[prop(into)] loading: Signal<bool>,
    selected: RwSignal<Option<String>>,
    #[prop(into)] on_history: Callback<String>,
) -> impl IntoView {
    let store = Store::get();
    let filter = RwSignal::new(String::new());
    let collapsed = RwSignal::new(HashSet::<String>::new());
    let menu = RwSignal::new(None::<(String, f64, f64)>);
    let open = Callback::new(move |path: String| selected.set(Some(path)));
    let on_context =
        Callback::new(move |(path, x, y): (String, f64, f64)| menu.set(Some((path, x, y))));
    let empty = move || files.with(Vec::is_empty) && !loading.get();
    view! {
        <section class="commit-files" aria-label=move || t("changed_files.commit_files_aria")>
            <Show when=move || !loading.get() && !empty()>
                <FilesToolbar files=files filter=filter collapsed=collapsed />
                <FilesPanel
                    files=files
                    filter=Signal::derive(move || filter.get())
                    collapsed=collapsed
                    selected=Signal::derive(move || selected.get())
                    on_open=open
                    on_context=on_context
                    id="commit-files"
                    empty_label=t("changed_files.commit_empty")
                />
            </Show>
            <Show when=move || empty()>
                <p class="files-empty muted" role="status">
                    <span class="icon" aria-hidden="true"><Icon name="file" /></span>
                    " " {move || t("changed_files.commit_empty")}
                </p>
            </Show>
            <Show when=move || loading.get()>
                <div class="file-skeleton-list" role="status" aria-label=move || t("changed_files.commit_loading")>
                    <div class="file-skeleton"></div>
                    <div class="file-skeleton"></div>
                    <div class="file-skeleton short"></div>
                </div>
            </Show>
            {move || {
                menu.get()
                    .map(|(path, x, y)| {
                        let copy = path.clone();
                        let view = path.clone();
                        let history = path.clone();
                        view! {
                            <div class="ctx-backdrop" on:click=move |_| menu.set(None)></div>
                            <div
                                class="ctx-menu"
                                style=format!("left: {x}px; top: {y}px")
                                role="menu"
                                aria-label=move || tf("changed_files.actions_aria", &[("path", path.clone())])
                            >
                                <button
                                    class="ctx-item"
                                    role="menuitem"
                                    on:click=move |_| {
                                        selected.set(Some(view.clone()));
                                        menu.set(None);
                                    }
                                >
                                    {move || t("changed_files.view_diff")}
                                </button>
                                <button
                                    class="ctx-item"
                                    role="menuitem"
                                    on:click=move |_| {
                                        on_history.run(history.clone());
                                        menu.set(None);
                                    }
                                >
                                    {move || t("file_history.title")}
                                </button>
                                <button
                                    class="ctx-item"
                                    role="menuitem"
                                    on:click=move |_| {
                                        copy_to_clipboard(&copy);
                                        store.toast(crate::store::ToastKind::Info, t("changed_files.path_copied"), None);
                                        menu.set(None);
                                    }
                                >
                                    {move || t("changed_files.copy_path")}
                                </button>
                            </div>
                        }
                    })
            }}
        </section>
    }
}

/// Panel de cambios pendientes (fila WIP del Historial).
#[component]
pub fn WipPanel(
    repo: String,
    /// Ruta base de la pestaña (vista activa y foco de la paleta del formulario de commit).
    request_repo: String,
    #[prop(into)] status: Signal<Option<StatusDto>>,
    #[prop(into)] on_changed: Callback<()>,
    #[prop(into)] on_open_changes: Callback<(String, bool)>,
    /// X de la cabecera: oculta el panel derecho del Historial.
    #[prop(optional, into)]
    on_close: Option<Callback<()>>,
    /// F-11 (#372): abre el historial central de una ruta del árbol.
    #[prop(into)]
    on_file_history: Callback<String>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let request_repo = StoredValue::new(request_repo);
    let groups = Memo::new(move |_| {
        status.with(|status| status.as_ref().map(wip_groups).unwrap_or_default())
    });
    let filter = RwSignal::new(String::new());
    // #338: cada sección contrae sus carpetas por separado (antes un set compartido
    // contraía `src/` en todas a la vez).
    let collapsed: [RwSignal<HashSet<String>>; 4] =
        std::array::from_fn(|_| RwSignal::new(HashSet::new()));
    let selected = RwSignal::new(None::<String>);
    let menu = RwSignal::new(None::<(String, bool, bool, f64, f64)>);
    let pending_discard = RwSignal::new(None::<Vec<String>>);
    let busy = RwSignal::new(false);
    let open_conflicts = RwSignal::new(true);
    let open_unstaged = RwSignal::new(true);
    let open_untracked = RwSignal::new(true);
    let open_staged = RwSignal::new(true);

    let conflicted = Signal::derive(move || groups.with(|groups| groups.conflicted.clone()));
    let unstaged = Signal::derive(move || groups.with(|groups| groups.unstaged.clone()));
    let untracked = Signal::derive(move || groups.with(|groups| groups.untracked.clone()));
    let staged = Signal::derive(move || groups.with(|groups| groups.staged.clone()));

    let stage = Callback::new(move |paths: Vec<String>| {
        if paths.is_empty() || busy.get_untracked() {
            return;
        }
        busy.set(true);
        let repo = path.get_value();
        spawn(async move {
            match call(Stage { repo, paths }).await {
                Ok(()) => {
                    store.success(t("changed_files.staged_ok"), None);
                    on_changed.try_run(());
                }
                Err(error) => store.report(&error, &t("changed_files.stage_failed")),
            }
            busy.try_set(false);
        });
    });
    let unstage = Callback::new(move |paths: Vec<String>| {
        if paths.is_empty() || busy.get_untracked() {
            return;
        }
        busy.set(true);
        let repo = path.get_value();
        spawn(async move {
            match call(Unstage { repo, paths }).await {
                Ok(()) => {
                    store.success(t("changed_files.unstaged_ok"), None);
                    on_changed.try_run(());
                }
                Err(error) => store.report(&error, &t("changed_files.unstage_failed")),
            }
            busy.try_set(false);
        });
    });
    let request_discard = Callback::new(move |paths: Vec<String>| {
        if !paths.is_empty() {
            pending_discard.set(Some(paths));
        }
    });
    let confirm_discard = Callback::new(move |()| {
        let Some(paths) = pending_discard.get_untracked() else {
            return;
        };
        if paths.is_empty() || busy.get_untracked() {
            return;
        }
        pending_discard.set(None);
        busy.set(true);
        let repo = path.get_value();
        spawn(async move {
            match call(Discard { repo, paths }).await {
                Ok(()) => {
                    store.success(t("changes.discard_done"), None);
                    selected.try_set(None);
                    on_changed.try_run(());
                }
                Err(error) => store.report(&error, &t("changed_files.discard_failed")),
            }
            busy.try_set(false);
        });
    });
    let open_in_changes = Callback::new(move |(file, staged): (String, bool)| {
        selected.set(Some(file.clone()));
        on_open_changes.run((file, staged));
    });
    let on_context = Callback::new(move |(file, staged, conflicted, x, y)| {
        menu.set(Some((file, staged, conflicted, x, y)));
    });
    let summary = move || groups.with(|groups| groups.summary());
    let total = move || groups.with(|groups| groups.total());
    let branch = move || {
        status.with(|status| {
            status
                .as_ref()
                .and_then(|status| status.branch.clone())
                .unwrap_or_else(|| t("changed_files.detached"))
        })
    };
    let open_changes = Callback::new(move |(file, staged): (String, bool)| {
        open_in_changes.run((file, staged));
    });
    let menu_stage = Callback::new(move |paths: Vec<String>| stage.run(paths));
    let menu_unstage = Callback::new(move |paths: Vec<String>| unstage.run(paths));
    let menu_discard = Callback::new(move |paths: Vec<String>| request_discard.run(paths));
    let copy_path = Callback::new(move |file: String| {
        copy_to_clipboard(&file);
        store.toast(
            crate::store::ToastKind::Info,
            t("changed_files.path_copied"),
            None,
        );
    });

    view! {
        <aside class="detail wip-panel" aria-label=move || t("changed_files.pending_aria")>
            // #362: cabecera de una línea: título, recuento y rama; el resumen va a lectores.
            <section class="wip-head">
                <div class="row wip-head-row">
                    <strong class="wip-head-title">{move || t("changed_files.pending_title")}</strong>
                    <span class="muted wip-head-count" aria-live="polite">
                        {move || tp("changed_files.changed_one", "changed_files.changed_many", total())}
                    </span>
                    <span class="grow"></span>
                    <span class="muted text-sm wip-head-branch ellipsis">
                        <Icon name="branch" tone=Tone::Branch /> " " {branch}
                    </span>
                    {on_close.map(|on_close| {
                        view! {
                            <PanelClose
                                label=Signal::derive(|| t("graph.panel_close"))
                                on_close=on_close
                            />
                        }
                    })}
                </div>
                <p class="sr-only wip-summary">{summary}</p>
            </section>
            <div class="wip-tools">
                <FilesToolbar
                    files=Signal::derive(move || {
                        groups.with(|groups| {
                            groups
                                .conflicted
                                .iter()
                                .chain(groups.unstaged.iter())
                                .chain(groups.untracked.iter())
                                .chain(groups.staged.iter())
                                .cloned()
                                .collect()
                        })
                    })
                    filter=filter
                    collapsed=collapsed[0]
                    also=collapsed[1..].to_vec()
                />

            </div>
            // C2: los archivos tienen scroll propio; el formulario de commit no los tapa.
            <div class="wip-files">
                <Show when=move || groups.with(|groups| groups.is_empty())>
                    <p class="files-empty muted" role="status">
                        <span class="icon" aria-hidden="true"><Icon name="check" /></span>
                        " " {move || t("changed_files.no_pending")}
                    </p>
                </Show>
                // D11: sin conflictos no se muestra «En conflicto 0».
                <Show when=move || groups.with(|g| !g.conflicted.is_empty())>
                    <WipSection
                        section=WipKind::Conflicted
                        files=conflicted
                        filter=Signal::derive(move || filter.get())
                        collapsed=collapsed[WipKind::Conflicted.index()]
                        selected=selected
                        open=open_conflicts
                        on_open_changes=open_changes
                        on_context=on_context
                        on_stage=stage
                        on_unstage=unstage
                        on_discard=request_discard
                    />
                </Show>
                <WipSection
                    section=WipKind::Unstaged
                    files=unstaged
                    filter=Signal::derive(move || filter.get())
                    collapsed=collapsed[WipKind::Unstaged.index()]
                    selected=selected
                    open=open_unstaged
                    on_open_changes=open_changes
                    on_context=on_context
                    on_stage=stage
                    on_unstage=unstage
                    on_discard=request_discard
                />
                <WipSection
                    section=WipKind::Untracked
                    files=untracked
                    filter=Signal::derive(move || filter.get())
                    collapsed=collapsed[WipKind::Untracked.index()]
                    selected=selected
                    open=open_untracked
                    on_open_changes=open_changes
                    on_context=on_context
                    on_stage=stage
                    on_unstage=unstage
                    on_discard=request_discard
                />
                <WipSection
                    section=WipKind::Staged
                    files=staged
                    filter=Signal::derive(move || filter.get())
                    collapsed=collapsed[WipKind::Staged.index()]
                    selected=selected
                    open=open_staged
                    on_open_changes=open_changes
                    on_context=on_context
                    on_stage=stage
                    on_unstage=unstage
                    on_discard=request_discard
                />
            </div>
            <CommitForm
                repo=path.get_value()
                tab=request_repo.get_value()
                status=status
                on_committed=on_changed
                class="wip-commit"
            />
            {move || {
                menu.get()
                    .map(|(file, staged, conflicted, x, y)| {
                        let stage_file = file.clone();
                        let unstage_file = file.clone();
                        let discard_file = file.clone();
                        let open_file = file.clone();
                        let history_file = file.clone();
                        let copy_file = file.clone();
                        let menu_file = file.clone();
                        view! {
                            <div class="ctx-backdrop" on:click=move |_| menu.set(None)></div>
                            <div
                                class="ctx-menu"
                                style=format!("left: {x}px; top: {y}px")
                                role="menu"
                                aria-label=tf("changed_files.actions_aria", &[("path", file.clone())])
                            >
                                {(!staged && !conflicted)
                                    .then(|| {
                                        view! {
                                            <button
                                                class="ctx-item"
                                                role="menuitem"
                                                on:click=move |_| {
                                                    menu_stage.run(vec![stage_file.clone()]);
                                                    menu.set(None);
                                                }
                                            >
                                                {move || t("changed_files.stage_action")}
                                            </button>
                                        }
                                    })}
                                {staged
                                    .then(|| {
                                        view! {
                                            <button
                                                class="ctx-item"
                                                role="menuitem"
                                                on:click=move |_| {
                                                    menu_unstage.run(vec![unstage_file.clone()]);
                                                    menu.set(None);
                                                }
                                            >
                                                {move || t("changed_files.unstage_action")}
                                            </button>
                                        }
                                    })}
                                {(!staged && !conflicted)
                                    .then(|| {
                                        view! {
                                            <button
                                                class="ctx-item danger"
                                                role="menuitem"
                                                on:click=move |_| {
                                                    menu_discard.run(vec![discard_file.clone()]);
                                                    menu.set(None);
                                                }
                                            >
                                                {move || t("changed_files.discard_ellipsis")}
                                            </button>
                                        }
                                    })}
                                <div class="ctx-sep" role="separator"></div>
                                <button
                                    class="ctx-item"
                                    role="menuitem"
                                    on:click=move |_| {
                                        open_changes.run((open_file.clone(), staged));
                                        menu.set(None);
                                    }
                                >
                                    {move || t("changed_files.open_in_changes")}
                                </button>
                                <button
                                    class="ctx-item"
                                    role="menuitem"
                                    on:click=move |_| {
                                        on_file_history.run(history_file.clone());
                                        menu.set(None);
                                    }
                                >
                                    {move || t("file_history.title")}
                                </button>
                                <button
                                    class="ctx-item"
                                    role="menuitem"
                                    on:click=move |_| {
                                        copy_path.run(copy_file.clone());
                                        menu.set(None);
                                    }
                                >
                                    {move || t("changed_files.copy_path")}
                                </button>
                                <span class="sr-only">{tf("changed_files.actions_aria", &[("path", menu_file.clone())])}</span>
                            </div>
                        }
                    })
            }}
            {move || {
                pending_discard
                    .get()
                    .map(|paths| {
                        let count = paths.len();
                        let shown = paths
                            .iter()
                            .take(12)
                            .map(|file| view! { <li>{file.clone()}</li> })
                            .collect_view();
                        let more = (count > 12)
                            .then(|| view! { <li>{tf("changed_files.more", &[("n", (count - 12).to_string())])}</li> });
                        view! {
                            <Dialog
                                title=move || t("changed_files.discard_title")
                                on_close=move |()| pending_discard.set(None)
                                kind=DialogKind::Danger
                                footer=Box::new(move || {
                                    view! {
                                        <button class="btn ghost dialog-cancel" on:click=move |_| pending_discard.set(None)>
                                            {move || t("common.cancel")}
                                        </button>
                                        <button
                                            class="btn danger solid"
                                            on:click=move |_| confirm_discard.run(())
                                        >
                                            {tp("changed_files.discard_count_one", "changed_files.discard_count_many", count)}
                                        </button>
                                    }
                                        .into_any()
                                })
                            >
                                <div class="callout danger">
                                    {move || t("changed_files.discard_warning")}
                                </div>
                                <ul class="summary-list mono text-sm">
                                    {shown}
                                    {more}
                                </ul>
                                <CommandPreview>
                                    "git checkout -- <archivos>\ngit clean -f -- <archivos nuevos>"
                                </CommandPreview>
                            </Dialog>
                        }
                    })
            }}
        </aside>
    }
}

#[allow(clippy::too_many_arguments)]
#[component]
fn WipSection(
    section: WipKind,
    #[prop(into)] files: Signal<Vec<TreeFile>>,
    #[prop(into)] filter: Signal<String>,
    collapsed: RwSignal<HashSet<String>>,
    selected: RwSignal<Option<String>>,
    open: RwSignal<bool>,
    #[prop(into)] on_open_changes: Callback<(String, bool)>,
    #[prop(into)] on_context: Callback<(String, bool, bool, f64, f64)>,
    #[prop(into)] on_stage: Callback<Vec<String>>,
    #[prop(into)] on_unstage: Callback<Vec<String>>,
    #[prop(into)] on_discard: Callback<Vec<String>>,
) -> impl IntoView {
    let staged = section.is_staged();
    let conflicted = section.is_conflicted();
    let count = move || files.with(Vec::len);
    let all_paths = move || {
        files.with(|files| {
            files
                .iter()
                .map(|file| file.path.clone())
                .collect::<Vec<_>>()
        })
    };
    let toggle = Callback::new(move |file: String| {
        if staged {
            on_unstage.run(vec![file]);
        } else {
            on_stage.run(vec![file]);
        }
    });
    let discard = Callback::new(move |file: String| on_discard.run(vec![file]));
    let context = Callback::new(move |(file, x, y): (String, f64, f64)| {
        on_context.run((file, staged, conflicted, x, y));
    });
    let open_file = Callback::new(move |file: String| on_open_changes.run((file, staged)));
    // #334: id estable en todos los idiomas (antes salía del título traducido).
    let id = section.dom_id().to_string();
    let body_id = format!("{id}-body");
    view! {
        <section class="wip-section">
            <div class="wip-section-head">
                <button
                    class="wip-section-toggle"
                    type="button"
                    aria-expanded=move || open.get().to_string()
                    // Solo apunta al cuerpo cuando existe (axe: aria-valid-attr-value).
                    aria-controls={
                        let body_id = body_id.clone();
                        move || {
                            (open.get() && !files.with(Vec::is_empty)).then(|| body_id.clone())
                        }
                    }
                    on:click=move |_| open.update(|value| *value = !*value)
                >
                    <span class="icon file-tree-twisty" aria-hidden="true">
                        {move || {
                            if open.get() {
                                view! { <Icon name="chevron-down" /> }.into_any()
                            } else {
                                view! { <Icon name="chevron-right" /> }.into_any()
                            }
                        }}
                    </span>
                    <strong>{move || section.title()}</strong>
                    <span class="badge">{move || count()}</span>
                </button>
                // #362: acciones de texto con color (preparar = verde, descartar = rojo).
                <span class="wip-section-rule" aria-hidden="true"></span>
                <div class="wip-section-actions">
                    <Show when=move || !staged && !conflicted && count() != 0>
                        <button
                            class="link-action ok"
                            type="button"
                            on:click=move |_| on_stage.run(all_paths())
                        >
                            {move || t("changed_files.prepare_all")}
                        </button>
                        <button
                            class="link-action danger"
                            type="button"
                            on:click=move |_| on_discard.run(all_paths())
                        >
                            {move || t("changed_files.discard_all")}
                        </button>
                    </Show>
                    <Show when=move || staged && count() != 0>
                        <button
                            class="link-action ok"
                            type="button"
                            on:click=move |_| on_unstage.run(all_paths())
                        >
                            {move || t("changed_files.unstage_all")}
                        </button>
                    </Show>
                </div>
            </div>
            <Show when=move || open.get() && !files.with(Vec::is_empty)>
                <div id=body_id.clone()>
                    {if conflicted {
                        view! {
                            <FilesPanel
                                files=files
                                filter=filter
                                collapsed=collapsed
                                selected=Signal::derive(move || selected.get())
                                on_open=open_file
                                on_context=context
                                id=id.clone()
                                empty_label=t("changed_files.section_empty")
                            />
                        }
                            .into_any()
                    } else if staged {
                        view! {
                            <FilesPanel
                                files=files
                                filter=filter
                                collapsed=collapsed
                                selected=Signal::derive(move || selected.get())
                                on_open=open_file
                                on_context=context
                                on_toggle=toggle
                                id=id.clone()
                                empty_label=t("changed_files.section_empty")
                            />
                        }
                            .into_any()
                    } else {
                        view! {
                            <FilesPanel
                                files=files
                                filter=filter
                                collapsed=collapsed
                                selected=Signal::derive(move || selected.get())
                                on_open=open_file
                                on_context=context
                                on_toggle=toggle
                                on_discard=discard
                                id=id.clone()
                                empty_label=t("changed_files.section_empty")
                            />
                        }
                            .into_any()
                    }}
                </div>
            </Show>
        </section>
    }
}
