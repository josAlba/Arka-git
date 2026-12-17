//! F-19: vista de proyectos — grupos, filtros, acciones rápidas, fetch global, escaneo y
//! estado perezoso con concurrencia limitada (F-19.1 a F-19.7).

use std::collections::HashSet;
use std::time::Duration;

use arka_contract::{
    AddWorkspaceRepositories, AssignProjectGroup, DeleteProjectGroup, Fetch, GetSettings,
    OpenRepository, OpenSystemTerminal, PickDirectory, ProjectGroupDto, ProjectGroupsDto,
    ProjectSnapshotDto, Pull, RecentRepositoryDto, RemoveRecent, SaveProjectGroup,
    ScanFolderResultDto, ScanWorkspaceFolder, ShowInFolder, ToggleFavorite, WorkspaceGroups,
    WorkspaceRecents,
};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use super::github_repos::GitHubRepos;
use super::wizards::{clone::CloneWizard, init::InitWizard, optimize::OptimizeWizard};
use crate::a11y::unique_id;
use crate::components::heatmap::MiniHeat;
use crate::components::ui::{Avatar, Callout, Dialog, Empty, Wizard};
use crate::format::{basename, parent_dir};
use crate::i18n::{t, tf, tp, ts};
use crate::icons::Icon;
use crate::ipc::{call, stream};
use crate::project_cards::{
    CardMenuAction, EmptyState, HeaderAction, card_menu_actions, empty_actions, empty_state,
    header_actions, header_primary,
};
use crate::store::{Store, ToastKind};
use crate::tab_strip::menu_key_target;
use crate::util::{relative_time, spawn, use_async};

// ───────────────────────────── Filtros y ámbitos ─────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuickFilter {
    Dirty,
    Behind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Scope {
    All,
    Favorites,
    Group(String),
    Ungrouped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum DropTarget {
    Group(String),
    Ungrouped,
}

fn group_id_of<'a>(groups: &'a ProjectGroupsDto, path: &str) -> Option<&'a str> {
    groups
        .assignments
        .iter()
        .find(|a| a.path == path)
        .map(|a| a.group_id.as_str())
}

fn group_of<'a>(groups: &'a ProjectGroupsDto, path: &str) -> Option<&'a ProjectGroupDto> {
    let id = group_id_of(groups, path)?;
    groups.groups.iter().find(|g| g.id == id)
}

fn in_scope(scope: &Scope, repo: &RecentRepositoryDto, groups: &ProjectGroupsDto) -> bool {
    match scope {
        Scope::All => true,
        Scope::Favorites => repo.favorite,
        Scope::Group(id) => group_id_of(groups, &repo.path) == Some(id.as_str()),
        Scope::Ungrouped => group_id_of(groups, &repo.path).is_none(),
    }
}

fn matches_quick(quick: Option<QuickFilter>, snap: Option<&ProjectSnapshotDto>) -> bool {
    match quick {
        None => true,
        // Mientras llega el snapshot la tarjeta no se muestra; la cola global la carga.
        Some(QuickFilter::Dirty) => snap.is_some_and(|s| s.dirty_count > 0),
        Some(QuickFilter::Behind) => snap.is_some_and(|s| s.behind > 0),
    }
}

// ───────────────────────────── Tarjeta de proyecto ─────────────────────────────

/// F-19.1 + F-19.4 + F-19.7: tarjeta con estado perezoso y acciones rápidas.
#[component]
fn ProjectCard(
    repo: RecentRepositoryDto,
    group: Option<ProjectGroupDto>,
    #[prop(into)] on_changed: Callback<()>,
    #[prop(into)] on_move: Callback<(String, String, Option<String>)>,
    #[prop(into)] on_optimize: Callback<String>,
    pull_rebase: Signal<bool>,
    drag_path: RwSignal<Option<String>>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo.path.clone());
    let missing = move || {
        store
            .snapshot_value(&path.get_value())
            .with(|s| s.as_ref().is_some_and(|s| !s.exists))
    };
    let open = move || {
        if !missing() {
            store.open_repo(&path.get_value());
        }
    };

    // F-19.7: solo se consulta el estado cuando la tarjeta entra en pantalla.
    let card_ref = NodeRef::<leptos::html::Div>::new();
    let visible = RwSignal::new(false);
    // #338: el observador y su callback viven lo que la tarjeta (antes `forget()` filtraba
    // un closure por tarjeta montada).
    type Watch = (
        web_sys::IntersectionObserver,
        Closure<dyn FnMut(js_sys::Array)>,
    );
    let observer = StoredValue::new_local(None::<Watch>);
    Effect::new(move |_| {
        let Some(el) = card_ref.get() else {
            return;
        };
        if observer.with_value(Option::is_some) {
            return;
        }
        let callback = Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
            let is_visible = entries
                .get(0)
                .dyn_into::<web_sys::IntersectionObserverEntry>()
                .ok()
                .is_some_and(|entry| entry.is_intersecting());
            // Se actualiza en cada intersección: al salir de pantalla deja de refrescarse.
            visible.set(is_visible);
        });
        let init = web_sys::IntersectionObserverInit::new();
        init.set_root_margin("120px");
        init.set_threshold_f64(0.01);
        match web_sys::IntersectionObserver::new_with_options(
            callback.as_ref().unchecked_ref::<js_sys::Function>(),
            &init,
        ) {
            Ok(obs) => {
                obs.observe(&el);
                observer.set_value(Some((obs, callback)));
            }
            Err(_) => {
                // WebView antiguo sin IntersectionObserver: se carga al momento.
                visible.set(true);
            }
        }
    });
    on_cleanup(move || {
        if let Some((obs, _callback)) = observer.try_update_value(Option::take).flatten() {
            obs.disconnect();
        }
    });

    let snap_path = repo.path.clone();
    Effect::new(move |_| {
        let _tick = store.project_tick().get();
        if visible.get() {
            store.ensure_snapshot(&snap_path);
        }
    });

    let snap = store.snapshot_value(&repo.path);
    let loading = store.snapshot_loading(&repo.path);
    let favorite = repo.favorite;

    // Acciones de red: progreso por stream y toast final comprensible.
    let busy = RwSignal::new(None::<&'static str>);
    let progress = RwSignal::new(None::<String>);
    let run_network = move |action: &'static str| {
        if busy.get_untracked().is_some() {
            return;
        }
        busy.set(Some(action));
        progress.set(None);
        let store = store;
        let target = path.get_value();
        let on_changed = on_changed;
        spawn(async move {
            let result = match action {
                "fetch" => {
                    let (fut, _cancel) = stream(
                        Fetch {
                            repo: target.clone(),
                            unattended: false,
                        },
                        move |line| {
                            progress.try_set(Some(line));
                        },
                    );
                    fut.await
                }
                _ => {
                    let (fut, _cancel) = stream(
                        Pull {
                            repo: target.clone(),
                            rebase: pull_rebase.get_untracked(),
                            ff_only: false,
                        },
                        move |line| {
                            progress.try_set(Some(line));
                        },
                    );
                    fut.await
                }
            };
            match result {
                Ok(()) => {
                    store.success(
                        if action == "fetch" {
                            t("projects.fetch_done")
                        } else {
                            t("projects.pull_done")
                        },
                        Some(basename(&target).to_string()),
                    );
                    store.request_snapshot(&target, true);
                    on_changed.run(());
                }
                Err(e) => store.report(
                    &e,
                    &if action == "fetch" {
                        t("projects.fetch_failed")
                    } else {
                        t("projects.pull_failed")
                    },
                ),
            }
            busy.set(None);
            progress.set(None);
        });
    };

    let move_name = StoredValue::new(repo.name.clone());
    let move_group = StoredValue::new(group.as_ref().map(|g| g.id.clone()));
    let dragging_path = repo.path.clone();
    let group_badge = group.clone();

    // #282: Abrir y Terminal a la vista; el resto de F-19.4 en el menú «⋯» (patrón ARIA
    // *menu button*: flechas, Inicio/Fin, Escape devuelve el foco y un clic fuera lo cierra).
    let menu_open = RwSignal::new(false);
    let menu_id = StoredValue::new(unique_id("project-menu"));
    let more_btn = NodeRef::<leptos::html::Button>::new();
    let menu_ref = NodeRef::<leptos::html::Div>::new();
    let focus_menu_item = move |last: bool| {
        request_animation_frame(move || {
            let Some(menu) = menu_ref.get_untracked() else {
                return;
            };
            let items = menu_items(&menu);
            let item = if last { items.last() } else { items.first() };
            if let Some(item) = item {
                let _ = item.focus();
            }
        });
    };
    let open_menu = move |last: bool| {
        menu_open.set(true);
        focus_menu_item(last);
    };
    let close_menu = move |refocus: bool| {
        menu_open.set(false);
        if refocus && let Some(btn) = more_btn.get_untracked() {
            let _ = btn.focus();
        }
    };
    let on_more_keydown = move |e: leptos::ev::KeyboardEvent| match e.key().as_str() {
        "ArrowDown" => {
            e.prevent_default();
            open_menu(false);
        }
        "ArrowUp" => {
            e.prevent_default();
            open_menu(true);
        }
        _ => {}
    };
    let on_menu_keydown = move |e: leptos::ev::KeyboardEvent| {
        let key = e.key();
        match key.as_str() {
            "Escape" => {
                e.prevent_default();
                e.stop_propagation();
                close_menu(true);
            }
            "Tab" => close_menu(false),
            _ => {
                let Some(menu) = menu_ref.get_untracked() else {
                    return;
                };
                let items = menu_items(&menu);
                let focused = crate::a11y::active_element();
                let current = items.iter().position(|item| focused.as_ref() == Some(item));
                if let Some(next) = menu_key_target(&key, current, items.len()) {
                    e.prevent_default();
                    let _ = items[next].focus();
                }
            }
        }
    };
    let open_terminal = move || {
        let cwd = path.get_value();
        spawn(async move {
            if let Err(e) = call(OpenSystemTerminal { cwd }).await {
                store.report(&e, &t("projects.terminal_failed"));
            }
        });
    };
    let run_menu_action = move |action: CardMenuAction| {
        close_menu(true);
        match action {
            CardMenuAction::Fetch => run_network("fetch"),
            CardMenuAction::Pull => run_network("pull"),
            CardMenuAction::Explorer => {
                let path = path.get_value();
                spawn(async move {
                    if let Err(e) = call(ShowInFolder { path }).await {
                        store.report(&e, &t("projects.folder_failed"));
                    }
                });
            }
            CardMenuAction::Optimize => on_optimize.run(path.get_value()),
            CardMenuAction::MoveToGroup => on_move.run((
                path.get_value(),
                move_name.get_value(),
                move_group.get_value(),
            )),
            CardMenuAction::Remove => {
                let path = path.get_value();
                spawn(async move {
                    if let Err(e) = call(RemoveRecent { path }).await {
                        store.report(&e, &t("projects.remove_failed"));
                    }
                    on_changed.run(());
                });
            }
        }
    };
    let menu_entry = move |action: CardMenuAction| {
        let (icon, label, hint) = card_menu_text(action);
        view! {
            {action
                .is_danger()
                .then(|| view! { <div class="card-menu-sep" role="separator"></div> })}
            <button
                type="button"
                role="menuitem"
                tabindex="-1"
                class=if action.is_danger() { "card-menu-item danger" } else { "card-menu-item" }
                title=hint
                disabled=move || action.is_network() && busy.get().is_some()
                on:click=move |_| run_menu_action(action)
            >
                <Icon name=icon />
                <span>{label}</span>
            </button>
        }
    };
    let card_name = repo.name.clone();

    view! {
        <div
            node_ref=card_ref
            class=move || {
                let mut classes = String::from("card project-card");
                if missing() {
                    classes.push_str(" missing");
                }
                if drag_path.get().as_deref() == Some(path.get_value().as_str()) {
                    classes.push_str(" dragging");
                }
                classes
            }
            on:click=move |_| open()
            role="group"
            draggable="true"
            on:dragstart=move |e| {
                if let Some(dt) = e.data_transfer() {
                    let _ = dt.set_data("text/plain", &dragging_path);
                    dt.set_effect_allowed("move");
                }
                drag_path.set(Some(dragging_path.clone()));
            }
            on:dragend=move |_| drag_path.set(None)
            aria-label=move || tf("projects.card_aria", &[("name", repo.name.clone())])
        >
            <div class="card-head">
                <Avatar name=repo.name.clone() size=30 />
                <div class="grow card-title">
                    <h2 class="ellipsis">{repo.name.clone()}</h2>
                    <div class="path ellipsis mono" title=repo.path.clone()>
                        {repo.path.clone()}
                    </div>
                </div>
                <button
                    class="icon-btn project-action"
                    aria-label=move || if favorite { t("projects.card_favorite_remove") } else { t("projects.card_favorite_add") }
                    title=move || if favorite { t("projects.card_favorite_remove") } else { t("projects.card_favorite_add") }
                    on:click=move |e| {
                        e.stop_propagation();
                        let path = path.get_value();
                        spawn(async move {
                            let _ = call(ToggleFavorite { path }).await;
                            on_changed.run(());
                        });
                    }
                >
                    <span class=if favorite { "icon star on" } else { "icon star" }>
                        <Icon name="star" />
                    </span>
                </button>
            </div>

            {move || {
                if missing() {
                    return view! {
                        <div class="callout warn">{move || t("projects.card_missing")}</div>
                    }
                        .into_any();
                }
                if !visible.get() && snap.get().is_none() && !loading.get() {
                    return view! { <div class="card-skeleton"></div> }.into_any();
                }
                let current = snap.get();
                if current.is_none() && !loading.get() {
                    return view! { <div class="muted card-status">{move || t("projects.card_unavailable")}</div> }
                        .into_any();
                }
                let branch = current
                    .as_ref()
                    .and_then(|s| s.branch.clone())
                    .unwrap_or_else(|| "…".into());
                let last = current
                    .as_ref()
                    .and_then(|s| s.last_commit.as_ref())
                    .map_or_else(
                        || t("projects.card_no_commits"),
                        |c| format!("{} · {}", c.summary, relative_time(&c.date)),
                    );
                view! {
                    <div class="card-badges" style="flex-wrap: wrap">
                        <span class="badge">
                            <Icon name="branch" /> " " {branch}
                        </span>
                        {current
                            .as_ref()
                            .is_some_and(|s| s.dirty_count > 0)
                            .then(|| {
                                let n = current.as_ref().map_or(0, |s| s.dirty_count);
                                view! {
                                    <span class="badge down" title=move || t("projects.card_dirty")>
                                        <span class="dot"></span> {move || tp("projects.card_changes_badge_one", "projects.card_changes_badge_many", n as usize)}
                                    </span>
                                }
                            })}
                        {current
                            .as_ref()
                            .is_some_and(|s| s.ahead > 0)
                            .then(|| {
                                let n = current.as_ref().map_or(0, |s| s.ahead);
                                view! { <span class="badge up" title=move || t("projects.card_ahead")>"↑" {n}</span> }
                            })}
                        {current
                            .as_ref()
                            .is_some_and(|s| s.behind > 0)
                            .then(|| {
                                let n = current.as_ref().map_or(0, |s| s.behind);
                                view! { <span class="badge down" title=move || t("projects.card_behind")>"↓" {n}</span> }
                            })}
                        {current
                            .as_ref()
                            .is_some_and(|s| s.upstream.is_none() && s.branch.is_some())
                            .then(|| {
                                view! { <span class="badge" title=move || t("repo.branch_unpublished")>{move || t("projects.card_local_only")}</span> }
                            })}
                        {group_badge
                            .clone()
                            .map(|g| {
                                view! {
                                    <span class="badge group-badge" title=move || t("projects.card_group")>
                                        <Icon name="layers" /> " " {g.name}
                                    </span>
                                }
                            })}
                    </div>
                    <div class="muted ellipsis card-commit" title=last.clone()>
                        {last.clone()}
                    </div>
                    {current.map(|s| view! { <MiniHeat days=s.recent_activity /> })}
                }
                    .into_any()
            }}

            <div class="card-actions" role="group" aria-label=move || t("projects.card_actions")>
                <Show when=move || progress.get().is_some() && busy.get().is_some()>
                    <div class="card-progress ellipsis">{move || progress.get().unwrap_or_default()}</div>
                </Show>
                <button
                    type="button"
                    class="btn sm ghost card-action"
                    title=move || if missing() { t("projects.card_missing") } else { t("projects.card_open") }
                    aria-label=move || t("projects.card_open")
                    disabled=missing
                    on:click=move |e| {
                        e.stop_propagation();
                        store.open_repo(&path.get_value());
                    }
                >
                    <Icon name="branch" />
                    <span>{move || t("projects.open")}</span>
                </button>
                <button
                    type="button"
                    class="btn sm ghost card-action"
                    title=move || if missing() { t("projects.card_missing") } else { t("projects.card_terminal") }
                    aria-label=move || t("projects.card_terminal")
                    disabled=missing
                    on:click=move |e| {
                        e.stop_propagation();
                        open_terminal();
                    }
                >
                    <Icon name="computer" />
                    <span>{move || t("projects.card_terminal_short")}</span>
                </button>
                <div class="card-more" on:click=move |e| e.stop_propagation()>
                    <button
                        type="button"
                        class="icon-btn project-action card-more-btn"
                        node_ref=more_btn
                        aria-haspopup="menu"
                        aria-expanded=move || menu_open.get().to_string()
                        aria-controls=menu_id.get_value()
                        aria-label=move || t("projects.card_more")
                        title=move || t("projects.card_more")
                        on:click=move |_| {
                            if menu_open.get_untracked() { close_menu(false) } else { open_menu(false) }
                        }
                        on:keydown=on_more_keydown
                    >
                        {move || {
                            if busy.get().is_some() {
                                view! { <span class="spinner"></span> }.into_any()
                            } else {
                                view! { <Icon name="more" /> }.into_any()
                            }
                        }}
                    </button>
                    <Show when=move || menu_open.get()>
                        <div class="card-menu-backdrop" on:click=move |_| close_menu(false)></div>
                        <div
                            class="card-menu"
                            role="menu"
                            id=menu_id.get_value()
                            node_ref=menu_ref
                            aria-label=tf("projects.card_more_menu", &[("name", card_name.clone())])
                            on:keydown=on_menu_keydown
                        >
                            {move || {
                                card_menu_actions(missing()).into_iter().map(menu_entry).collect_view()
                            }}
                        </div>
                    </Show>
                </div>
            </div>
        </div>
    }
}

/// Elementos activos del menú «⋯» de una tarjeta, en orden.
fn menu_items(menu: &web_sys::Element) -> Vec<web_sys::HtmlElement> {
    let Ok(nodes) = menu.query_selector_all("[role='menuitem']:not([disabled])") else {
        return Vec::new();
    };
    (0..nodes.length())
        .filter_map(|i| nodes.item(i))
        .filter_map(|n| n.dyn_into::<web_sys::HtmlElement>().ok())
        .collect()
}

/// Icono, texto y ayuda de cada acción del menú «⋯».
fn card_menu_text(action: CardMenuAction) -> (&'static str, String, String) {
    match action {
        CardMenuAction::Fetch => (
            "refresh",
            t("projects.card_fetch"),
            t("projects.card_fetch"),
        ),
        CardMenuAction::Pull => (
            "arrow-down",
            t("projects.card_pull"),
            t("projects.card_pull"),
        ),
        CardMenuAction::Explorer => (
            "folder",
            t("projects.card_explorer"),
            t("projects.card_explorer"),
        ),
        CardMenuAction::Optimize => (
            "sparkle",
            t("projects.card_optimize"),
            t("projects.card_optimize"),
        ),
        CardMenuAction::MoveToGroup => (
            "swap",
            t("projects.card_move_ellipsis"),
            t("projects.card_move"),
        ),
        CardMenuAction::Remove => (
            "close",
            t("projects.card_remove"),
            t("projects.card_remove_hint"),
        ),
    }
}

// ───────────────────────────── Diálogos de grupos ─────────────────────────────

#[component]
fn GroupEditor(
    group: Option<ProjectGroupDto>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_saved: Callback<()>,
) -> impl IntoView {
    let current_id = group.as_ref().map(|g| g.id.clone());
    let is_editing = current_id.is_some();
    let name = RwSignal::new(group.map(|g| g.name).unwrap_or_default());
    let error = RwSignal::new(None::<String>);
    let saving = RwSignal::new(false);
    let save = Callback::new(move |()| {
        let value = name.get_untracked().trim().to_string();
        if value.is_empty() {
            error.set(Some(t("projects.group_name_required")));
            return;
        }
        saving.set(true);
        error.set(None);
        let id = current_id.clone();
        let on_saved = on_saved;
        spawn(async move {
            match call(SaveProjectGroup { id, name: value }).await {
                Ok(_) => {
                    on_saved.run(());
                    on_close.run(());
                }
                Err(e) => error.set(Some(e.message)),
            }
            saving.set(false);
        });
    });
    view! {
        <Dialog
            title=move || {
                if is_editing { t("projects.group_rename") } else { t("projects.group_new_title") }
            }
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button
                        class="btn primary"
                        disabled=move || saving.get()
                        on:click=move |_| save.run(())
                    >
                        {move || if saving.get() { t("common.saving") } else { t("common.save") }}
                    </button>
                }
                    .into_any()
            })
        >
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            <label class="field">
                <span>{move || t("projects.group_name")}</span>
                <input
                    class="input"
                    autofocus
                    placeholder=move || t("projects.group_name_placeholder")
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                    on:keydown=move |e| {
                        if e.key() == "Enter" {
                            save.run(());
                        }
                    }
                />
            </label>
            <p class="muted" style="margin: 0">
                {move || t("projects.group_drag_hint")}
            </p>
        </Dialog>
    }
}

#[component]
fn DeleteGroup(
    group: ProjectGroupDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_deleted: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let id = group.id.clone();
    let name = group.name.clone();
    let remove = Callback::new(move |()| {
        busy.set(true);
        error.set(None);
        let id = id.clone();
        let on_deleted = on_deleted;
        let toast_name = name.clone();
        spawn(async move {
            match call(DeleteProjectGroup { id }).await {
                Ok(()) => {
                    store.toast(
                        ToastKind::Info,
                        t("projects.group_deleted"),
                        Some(toast_name.clone()),
                    );
                    on_deleted.run(());
                    on_close.run(());
                }
                Err(e) => error.set(Some(e.message)),
            }
            busy.set(false);
        });
    });
    view! {
        <Dialog
            title=move || t("projects.group_delete_title")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn danger solid" disabled=move || busy.get() on:click=move |_| remove.run(())>
                        {move || t("projects.group_delete")}
                    </button>
                }
                    .into_any()
            })
        >
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            <p>
                {move || t("projects.group_delete_confirm")} <strong>{group.name.clone()}</strong> "?"
            </p>
            <p class="muted" style="margin: 0">
                {move || t("projects.group_delete_hint")}
            </p>
        </Dialog>
    }
}

#[component]
fn MoveToGroup(
    path: String,
    name: String,
    groups: Vec<ProjectGroupDto>,
    current: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_moved: Callback<()>,
) -> impl IntoView {
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let target_path = StoredValue::new(path);
    let assign = move |group_id: Option<String>| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set(None);
        let path = target_path.get_value();
        let on_moved = on_moved;
        spawn(async move {
            match call(AssignProjectGroup { path, group_id }).await {
                Ok(()) => {
                    on_moved.run(());
                    on_close.run(());
                }
                Err(e) => error.set(Some(e.message)),
            }
            busy.set(false);
        });
    };
    let current = current.clone();
    let current_none = current.is_none();
    let groups_view = groups
        .into_iter()
        .map(|g| {
            let id = g.id.clone();
            let selected = current.as_deref() == Some(g.id.as_str());
            view! {
                <button
                    class=if selected { "choice selected" } else { "choice" }
                    disabled=move || busy.get()
                    on:click=move |_| assign(Some(id.clone()))
                >
                    <span class="icon"><Icon name="layers" /></span>
                    <span class="grow">{g.name.clone()}</span>
                    {selected.then(|| view! { <Icon name="check" /> })}
                </button>
            }
        })
        .collect_view();
    view! {
        <Dialog
            title=move || tf("projects.move_title", &[("name", name.clone())])
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                }
                    .into_any()
            })
        >
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            <div class="col move-list">
                <button
                    class=if current_none { "choice selected" } else { "choice" }
                    disabled=move || busy.get()
                    on:click=move |_| assign(None)
                >
                    <span class="icon"><Icon name="layers" /></span>
                    <span class="grow">{move || t("projects.ungrouped")}</span>
                    {current_none.then(|| view! { <Icon name="check" /> })}
                </button>
                {groups_view}
            </div>
        </Dialog>
    }
}

/// Texto traducido y reactivo al idioma.
type Text = fn() -> String;

/// #282: botón del estado vacío sin repositorios (Abrir, Clonar o Escanear carpeta…).
fn empty_action_button(
    action: HeaderAction,
    primary: bool,
    open: Callback<()>,
    wizard: RwSignal<Option<WizardKind>>,
    scan_open: RwSignal<bool>,
) -> impl IntoView {
    let class = if primary { "btn primary" } else { "btn" };
    let (icon, label, title): (&'static str, Text, Text) = match action {
        HeaderAction::Clone => (
            "download",
            || t("projects.clone"),
            || t("projects.clone_title"),
        ),
        HeaderAction::Scan => (
            "search",
            || t("projects.scan_folder_ellipsis"),
            || t("projects.scan_folder_title"),
        ),
        _ => ("folder", || t("projects.open"), || t("projects.open_title")),
    };
    view! {
        <button
            type="button"
            class=class
            title=title
            on:click=move |_| match action {
                HeaderAction::Clone => wizard.set(Some(WizardKind::Clone)),
                HeaderAction::Scan => scan_open.set(true),
                _ => open.run(()),
            }
        >
            <span class="icon"><Icon name=icon /></span>
            {label}
        </button>
    }
}

// ───────────────────────────── Wizard: escanear carpeta ─────────────────────────────

/// F-19.6: elegir carpeta, profundidad y añadir en bloque los repositorios encontrados.
#[component]
pub(crate) fn ScanFolderWizard(
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_added: Callback<usize>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let folder = RwSignal::new(None::<String>);
    let depth = RwSignal::new(3u8);
    let scanning = RwSignal::new(false);
    let adding = RwSignal::new(false);
    let result = RwSignal::new(None::<ScanFolderResultDto>);
    let selected = RwSignal::new(HashSet::<String>::new());
    let error = RwSignal::new(None::<String>);

    let scan = move || {
        let Some(path) = folder.get_untracked() else {
            return;
        };
        scanning.set(true);
        error.set(None);
        result.set(None);
        selected.set(HashSet::new());
        let d = depth.get_untracked();
        spawn(async move {
            match call(ScanWorkspaceFolder { path, depth: d }).await {
                Ok(found) => {
                    selected.try_set(
                        found
                            .repositories
                            .iter()
                            .map(|r| r.path.clone())
                            .collect::<HashSet<_>>(),
                    );
                    result.try_set(Some(found));
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
            scanning.try_set(false);
        });
    };

    let add = move || {
        let paths: Vec<String> = selected.get_untracked().into_iter().collect();
        if paths.is_empty() {
            return;
        }
        adding.set(true);
        error.set(None);
        let count = paths.len();
        let on_added = on_added;
        spawn(async move {
            match call(AddWorkspaceRepositories { paths }).await {
                Ok(()) => {
                    store.success(
                        t("projects.scan_added_title"),
                        Some(tf(
                            "projects.scan_added_body",
                            &[(
                                "n",
                                tp("common.repositories_one", "common.repositories_many", count),
                            )],
                        )),
                    );
                    on_added.run(count);
                    on_close.run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
            adding.try_set(false);
        });
    };

    let next = move || match step.get_untracked() {
        0 => step.set(1),
        1 => {
            step.set(2);
            scan();
        }
        _ => add(),
    };
    let back = move || {
        if step.get_untracked() > 0 {
            step.update(|s| *s -= 1);
        }
    };

    let body = move || {
        match step.get() {
        0 => {
            let current = folder.get();
            view! {
                <p class="muted">{move || t("projects.scan_hint")}</p>
                <button
                    class="btn primary"
                    on:click=move |_| {
                        spawn(async move {
                            if let Ok(Some(dir)) = call(PickDirectory {
                                title: Some(t("projects.scan_title")),
                            })
                            .await
                            {
                                folder.set(Some(dir));
                            }
                        });
                    }
                >
                    <span class="icon"><Icon name="folder" /></span>
                    {move || t("projects.scan_pick")}
                </button>
                {current
                    .map(|dir| {
                        view! {
                            <div class="scan-path mono ellipsis" title=dir.clone()>
                                {dir.clone()}
                            </div>
                        }
                    })}
            }
                .into_any()
        }
        1 => {
            view! {
                <p class="muted">{move || t("projects.scan_depth")}</p>
                <div class="row">
                    <input
                        type="range"
                        min="1"
                        max="6"
                        step="1"
                        aria-label=move || t("projects.scan_depth_label")
                        prop:value=move || depth.get().to_string()
                        on:input=move |e| {
                            if let Ok(v) = event_target_value(&e).parse::<u8>() {
                                depth.set(v.clamp(1, 6));
                            }
                        }
                    />
                    <span class="badge">{move || tf("projects.scan_levels", &[("n", depth.get().to_string())])}</span>
                </div>
                <div class="muted">{move || t("projects.scan_ignore")}</div>
            }
                .into_any()
        }
        _ => {
            view! {
                {move || {
                    let current = result.get();
                    if scanning.get() {
                        return view! {
                            <div class="muted row">
                                <span class="spinner"></span>
                                {move || t("projects.scan_searching")}
                            </div>
                        }
                            .into_any();
                    }
                    if let Some(e) = error.get() {
                        return view! { <Callout kind="danger">{e}</Callout> }.into_any();
                    }
                    let Some(found) = current else {
                        return ().into_any();
                    };
                    if found.repositories.is_empty() {
                        return view! {
                            <Empty icon="folder" title=move || t("projects.scan_none")>
                                <span>{move || t("projects.scan_none_hint")}</span>
                            </Empty>
                        }
                            .into_any();
                    }
                    let all_selected = !found.repositories.is_empty()
                        && found.repositories.iter().all(|r| selected.get().contains(&r.path));
                    let found_count = found.repositories.len();
                    let rows = found
                        .repositories
                        .iter()
                        .map(|r| {
                            let path = r.path.clone();
                            let checked = selected.get().contains(&path);
                            let toggle = {
                                let path = path.clone();
                                move |_| {
                                    selected.update(|set| {
                                        if !set.remove(&path) {
                                            set.insert(path.clone());
                                        }
                                    });
                                }
                            };
                            view! {
                                <label class="scan-row">
                                    <input type="checkbox" prop:checked=checked on:change=toggle />
                                    <span class="icon"><Icon name="folder" /></span>
                                    <span class="grow ellipsis">{r.name.clone()}</span>
                                    <span class="muted mono ellipsis scan-sub" title=r.path.clone()>
                                        {r.path.clone()}
                                    </span>
                                </label>
                            }
                        })
                        .collect_view();
                    view! {
                        <div class="row scan-toolbar">
                            <span class="grow muted">
                                {tp("projects.scan_found_one", "projects.scan_found_many", found_count)}
                            </span>
                            <button
                                class="btn ghost sm"
                                on:click=move |_| {
                                    if all_selected {
                                        selected.set(HashSet::new());
                                    } else {
                                        selected.set(
                                            found
                                                .repositories
                                                .iter()
                                                .map(|r| r.path.clone())
                                                .collect(),
                                        );
                                    }
                                }
                            >
                                {if all_selected { t("projects.scan_clear_selection") } else { t("projects.scan_select_all") }}
                            </button>
                        </div>
                        {found
                            .truncated
                            .then(|| {
                                view! {
                                    <Callout kind="warn">
                                        {move || t("projects.scan_limit")}
                                    </Callout>
                                }
                            })}
                        <div class="scan-list">{rows}</div>
                    }
                        .into_any()
                }}
            }
                .into_any()
        }
    }
    };

    view! {
        <Wizard
            title=move || t("projects.scan_title")
            steps=vec![
                ts("projects.scan_step_folder"),
                ts("projects.scan_step_depth"),
                ts("projects.scan_step_results"),
            ]
            step=step
            on_close=on_close
            on_back=Callback::new(move |()| back())
            on_next=Callback::new(move |()| next())
            next_disabled=Signal::derive(move || {
                match step.get() {
                    0 => folder.get().is_none(),
                    1 => scanning.get(),
                    _ => scanning.get()
                        || adding.get()
                        || selected.get().is_empty()
                        || result.get().is_none(),
                }
            })
            next_label=Signal::derive(move || {
                if step.get() == 2 {
                    Some(tf(
                        "projects.scan_add",
                        &[(
                            "n",
                            tp(
                                "projects.scan_selected_one",
                                "projects.scan_selected_many",
                                selected.get().len(),
                            ),
                        )],
                    ))
                } else {
                    Some(t("common.next"))
                }
            })
            busy=Signal::derive(move || adding.get())
        >
            {body}
        </Wizard>
    }
}

// ───────────────────────────── Pantalla ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq)]
enum WizardKind {
    Init,
    Clone,
}

/// F-19.1–F-19.7: vista general de repositorios.
#[component]
pub fn Projects() -> impl IntoView {
    let store = Store::get();
    // Al volver a Proyectos, las tarjetas visibles releen su estado (aunque el intervalo
    // automático solo viva mientras la pantalla está montada).
    store.refresh_project_snapshots();
    let recents = use_async(|| call(WorkspaceRecents));
    let groups = use_async(|| call(WorkspaceGroups));
    let settings = use_async(|| call(GetSettings));

    let wizard = RwSignal::new(None::<WizardKind>);
    let compact = RwSignal::new(false);
    let github = RwSignal::new(false);
    let init_dir = RwSignal::new(None::<String>);
    let search = RwSignal::new(String::new());
    let quick = RwSignal::new(None::<QuickFilter>);
    let scope = RwSignal::new(Scope::All);
    let drag_path = RwSignal::new(None::<String>);
    let drag_over = RwSignal::new(None::<DropTarget>);
    let editing_group = RwSignal::new(None::<Option<ProjectGroupDto>>);
    let deleting_group = RwSignal::new(None::<ProjectGroupDto>);
    let moving = RwSignal::new(None::<(String, String, Option<String>)>);
    let optimize_repo = RwSignal::new(None::<String>);
    let scan_open = RwSignal::new(false);

    let fetching = RwSignal::new(false);
    let fetch_finished = RwSignal::new(false);
    let fetch_total = RwSignal::new(0usize);
    let fetch_done = RwSignal::new(0usize);
    let fetch_ok = RwSignal::new(0usize);
    let fetch_errors = RwSignal::new(Vec::<(String, String)>::new());
    let fetch_guard = RwSignal::new(false);

    let groups_dto = move || groups.data.get().unwrap_or_default();
    let reload = Callback::new(move |()| {
        recents.reload();
        groups.reload();
    });

    let open = Callback::new(move |()| {
        spawn(async move {
            let Ok(Some(dir)) = call(PickDirectory {
                title: Some(t("projects.open_pick_title")),
            })
            .await
            else {
                return;
            };
            match call(OpenRepository { path: dir.clone() }).await {
                Ok(r) => store.open_repo(&r.path),
                Err(e) if e.code == "workspace.not-a-repository" => {
                    store.toast(
                        ToastKind::Info,
                        t("projects.not_repo_title"),
                        Some(t("projects.not_repo_body")),
                    );
                    init_dir.set(Some(parent_dir(&dir)));
                    wizard.set(Some(WizardKind::Init));
                }
                Err(e) => store.report(&e, &t("projects.open_failed")),
            }
        });
    });

    let assign_group = Callback::new(move |(path, group_id): (String, Option<String>)| {
        spawn(async move {
            match call(AssignProjectGroup { path, group_id }).await {
                Ok(()) => groups.reload(),
                Err(e) => store.report(&e, &t("projects.move_failed")),
            }
        });
    });

    let start_fetch_all = Callback::new(move |()| {
        if fetching.get_untracked() {
            return;
        }
        let paths: Vec<String> = recents.data.with(|r| {
            r.as_deref()
                .unwrap_or_default()
                .iter()
                .map(|repo| repo.path.clone())
                .collect()
        });
        if paths.is_empty() {
            store.toast(ToastKind::Info, t("projects.no_projects"), None);
            return;
        }
        let total = paths.len();
        fetching.set(true);
        fetch_finished.set(false);
        fetch_total.set(total);
        fetch_done.set(0);
        fetch_ok.set(0);
        fetch_errors.set(Vec::new());
        fetch_guard.set(false);
        let next = RwSignal::new(0usize);
        for _ in 0..4.min(total) {
            let paths = paths.clone();
            spawn(async move {
                loop {
                    let index = next.get_untracked();
                    if index >= paths.len() {
                        break;
                    }
                    next.set(index + 1);
                    let path = paths[index].clone();
                    match call(Fetch {
                        repo: path.clone(),
                        unattended: false,
                    })
                    .await
                    {
                        Ok(()) => fetch_ok.update(|n| *n += 1),
                        Err(e) => {
                            fetch_errors
                                .update(|v| v.push((basename(&path).to_string(), e.message)));
                        }
                    }
                    fetch_done.update(|n| *n += 1);
                }
                let complete = fetch_done.get_untracked() >= paths.len();
                if complete && !fetch_guard.get_untracked() {
                    fetch_guard.set(true);
                    fetching.set(false);
                    fetch_finished.set(true);
                    store.refresh_project_snapshots();
                    let errors = fetch_errors.get_untracked();
                    if errors.is_empty() {
                        store.success(
                            t("projects.fetch_all_done"),
                            Some(tp(
                                "projects.fetch_repo_one",
                                "projects.fetch_repo_many",
                                fetch_ok.get_untracked(),
                            )),
                        );
                    } else {
                        store.toast(
                            ToastKind::Error,
                            tp(
                                "projects.fetch_partial_title_one",
                                "projects.fetch_partial_title_many",
                                errors.len(),
                            ),
                            Some(t("projects.fetch_errors_hint")),
                        );
                    }
                }
            });
        }
    });

    // F-19.5: refresco periódico de las tarjetas visibles (configurable en Ajustes).
    Effect::new(move |_| {
        let minutes = settings
            .data
            .with(|s| s.as_ref().map_or(10, |s| s.auto_refresh_minutes));
        let handle = if minutes == 0 {
            None
        } else {
            set_interval_with_handle(
                move || store.refresh_project_snapshots(),
                Duration::from_secs(u64::from(minutes) * 60),
            )
            .ok()
        };
        on_cleanup(move || {
            if let Some(handle) = handle {
                handle.clear();
            }
        });
    });

    // F-19.3: los filtros por estado necesitan el snapshot de todos; la cola limita a 4.
    Effect::new(move |_| {
        if quick.get().is_some() {
            let paths = recents.data.with(|r| {
                r.as_deref()
                    .unwrap_or_default()
                    .iter()
                    .map(|repo| repo.path.clone())
                    .collect::<Vec<_>>()
            });
            for path in paths {
                store.ensure_snapshot(&path);
            }
        }
    });

    let list = move || {
        let groups = groups_dto();
        let scope_now = scope.get();
        let quick_now = quick.get();
        let needle = search.get().trim().to_lowercase();
        let mut rows: Vec<(RecentRepositoryDto, Option<ProjectGroupDto>)> = recents
            .data
            .with(|r| -> Vec<RecentRepositoryDto> {
                r.as_deref()
                    .unwrap_or_default()
                    .iter()
                    .filter(|repo| in_scope(&scope_now, repo, &groups))
                    .filter(|repo| {
                        needle.is_empty()
                            || format!("{} {}", repo.name, repo.path)
                                .to_lowercase()
                                .contains(&needle)
                    })
                    .filter(|repo| {
                        let snap = store.cached_snapshot(&repo.path);
                        matches_quick(quick_now, snap.as_ref())
                    })
                    .cloned()
                    .collect()
            })
            .into_iter()
            .map(|repo| {
                let group = group_of(&groups, &repo.path).cloned();
                (repo, group)
            })
            .collect();
        // Favoritos arriba sin romper el orden de recientes (sort estable).
        rows.sort_by_key(|row| std::cmp::Reverse(row.0.favorite));
        rows
    };

    let any_recents = move || {
        recents
            .data
            .with(|r| r.as_ref().is_some_and(|r| !r.is_empty()))
    };
    let filters_active = move || {
        !search.get().trim().is_empty() || quick.get().is_some() || scope.get() != Scope::All
    };
    let pull_rebase = move || {
        settings.data.with(|s| {
            s.as_ref()
                .is_some_and(|s| s.pull_mode == arka_contract::PullMode::Rebase)
        })
    };

    let count_scope = move |target: Scope| {
        let groups = groups_dto();
        recents.data.with(|r| {
            r.as_deref()
                .unwrap_or_default()
                .iter()
                .filter(|repo| in_scope(&target, repo, &groups))
                .count()
        })
    };
    let count_all = move || count_scope(Scope::All);
    let count_favorites = move || count_scope(Scope::Favorites);
    let count_ungrouped = move || count_scope(Scope::Ungrouped);
    let count_group = move |id: String| count_scope(Scope::Group(id));

    let group_drop = move |target: DropTarget, e: &web_sys::DragEvent| {
        e.prevent_default();
        let from_data = e
            .data_transfer()
            .and_then(|dt| dt.get_data("text/plain").ok())
            .filter(|s| !s.is_empty());
        let path = from_data.or_else(|| drag_path.get_untracked());
        if let Some(path) = path {
            let group_id = match &target {
                DropTarget::Group(id) => Some(id.clone()),
                DropTarget::Ungrouped => None,
            };
            assign_group.run((path, group_id));
        }
        drag_over.set(None);
        drag_path.set(None);
    };

    // Grupos como chips de la barra de filtros: clic filtra (otro clic lo quita) y se puede
    // soltar una tarjeta encima para moverla de grupo.
    let scope_chip = move |target: Scope,
                           icon: &'static str,
                           label: &'static str,
                           count: Memo<usize>| {
        let current_class = target.clone();
        let current_aria = target.clone();
        view! {
            <button
                class=move || {
                    if scope.get() == current_class { "filter-chip scope-chip active" } else { "filter-chip scope-chip" }
                }
                on:click=move |_| {
                    let next = if scope.get_untracked() == target { Scope::All } else { target.clone() };
                    scope.set(next);
                }
                aria-pressed=move || (scope.get() == current_aria).to_string()
            >
                <Icon name=icon />
                {label}
                <span class="group-count">{move || count.get()}</span>
            </button>
        }
    };

    let with_prs_hint_id = unique_id("with-prs-hint");

    let fetch_pct = move || {
        let total = fetch_total.get();
        fetch_done
            .get()
            .checked_mul(100)
            .and_then(|done| done.checked_div(total))
            .unwrap_or(0)
            .min(100)
    };

    view! {
        <div class="projects">
            <header class="projects-head">
                <div class="projects-title">
                    <div class="row projects-title-row">
                        <h1>{move || t("projects.title")}</h1>
                        <div class="projects-switch" role="tablist" aria-label=move || t("projects.view_aria")>
                            <button
                                class=move || if github.get() { "projects-switch-btn" } else { "projects-switch-btn active" }
                                role="tab"
                                aria-selected=move || (!github.get()).to_string()
                                on:click=move |_| github.set(false)
                            >
                                <span class="icon"><Icon name="layers" /></span>
                                {move || t("projects.local")}
                            </button>
                            <button
                                class=move || if github.get() { "projects-switch-btn active" } else { "projects-switch-btn" }
                                role="tab"
                                aria-selected=move || github.get().to_string()
                                on:click=move |_| github.set(true)
                            >
                                <span class="icon"><Icon name="cloud" /></span>
                                {move || t("projects.cloud")}
                            </button>
                        </div>
                    </div>
                    <p class="muted">
                        {move || {
                            if github.get() {
                                t("projects.subtitle_cloud")
                            } else {
                                tf(
                                    "projects.subtitle_count",
                                    &[
                                        (
                                            "repos",
                                            tp(
                                                "common.repositories_one",
                                                "common.repositories_many",
                                                count_all(),
                                            ),
                                        ),
                                        (
                                            "dirty",
                                            recents
                                                .data
                                                .with(|r| {
                                                    r.as_deref()
                                                        .unwrap_or_default()
                                                        .iter()
                                                        .filter(|repo| {
                                                            store
                                                                .cached_snapshot(&repo.path)
                                                                .is_some_and(|s| s.dirty_count > 0)
                                                        })
                                                        .count()
                                                        .to_string()
                                                }),
                                        ),
                                    ],
                                )
                            }
                        }}
                    </p>
                </div>
                <div class="project-actions">
                    <Show when=move || !github.get()>
                    <button
                        class=move || {
                            if header_primary(count_all()) == HeaderAction::Open { "btn primary" } else { "btn" }
                        }
                        on:click=move |_| open.run(())
                        title=move || t("projects.open_title")
                    >
                        <span class="icon"><Icon name="folder" /></span>
                        {move || t("projects.open")}
                    </button>
                    <button
                        class="btn"
                        on:click=move |_| wizard.set(Some(WizardKind::Clone))
                        title=move || t("projects.clone_title")
                    >
                        <span class="icon"><Icon name="download" /></span>
                        {move || t("projects.clone")}
                    </button>
                    <button
                        class="btn"
                        on:click=move |_| {
                            init_dir.set(None);
                            wizard.set(Some(WizardKind::Init));
                        }
                        title=move || t("projects.create_title")
                    >
                        <span class="icon"><Icon name="plus" /></span>
                        {move || t("projects.create")}
                    </button>
                    <button
                        class="btn"
                        on:click=move |_| scan_open.set(true)
                        title=move || t("projects.scan_folder_title")
                    >
                        <span class="icon"><Icon name="search" /></span>
                        {move || t("projects.scan_folder_ellipsis")}
                    </button>
                    // #282: sin repositorios no hay nada que traer.
                    <Show when=move || header_actions(count_all()).contains(&HeaderAction::FetchAll)>
                        <button
                            class=move || {
                                if header_primary(count_all()) == HeaderAction::FetchAll { "btn primary" } else { "btn" }
                            }
                            disabled=move || fetching.get()
                            on:click=move |_| start_fetch_all.run(())
                            title=move || t("projects.fetch_all_title")
                        >
                            <span class="icon"><Icon name="refresh" /></span>
                            {move || if fetching.get() { t("projects.updating") } else { t("projects.fetch_all") }}
                        </button>
                    </Show>
                    </Show>
                    <Show when=move || github.get()>
                        <button
                            class="btn"
                            on:click=move |_| {
                                init_dir.set(None);
                                wizard.set(Some(WizardKind::Init));
                            }
                            title=move || t("projects.create_repo_title")
                        >
                            <span class="icon"><Icon name="plus" /></span>
                            {move || t("projects.create_repo")}
                        </button>
                        <button
                            class="btn"
                            on:click=move |_| wizard.set(Some(WizardKind::Clone))
                            title=move || t("projects.clone_url_title")
                        >
                            <span class="icon"><Icon name="download" /></span>
                            {move || t("projects.clone_url")}
                        </button>
                    </Show>
                </div>
            </header>

            <Show when=move || github.get()>
                <GitHubRepos on_changed=reload />
            </Show>

            <div
                class=move || if github.get() { "projects-layout hidden" } else { "projects-layout" }
                aria-hidden=move || github.get().to_string()
                inert=move || github.get().then_some("")
            >
                <section class="projects-main">
                    <div class="project-filters">
                        <button class="btn view-toggle" aria-pressed=move || compact.get().to_string()
                            on:click=move |_| compact.update(|v| *v = !*v)>
                            {move || if compact.get() {
                                view! { <Icon name="layers" /> {t("home.grid_view")} }.into_any()
                            } else {
                                view! { <Icon name="list" /> {t("home.list_view")} }.into_any()
                            }}
                        </button>
                        <label class="project-search">
                            <span class="icon"><Icon name="search" /></span>
                            <input
                                class="input"
                                aria-label=move || t("projects.search_label")
                                placeholder=move || t("projects.search_placeholder_short")
                                prop:value=move || search.get()
                                on:input=move |e| search.set(event_target_value(&e))
                            />
                            <Show when=move || !search.get().is_empty()>
                                <button
                                    class="icon-btn"
                                    aria-label=move || t("projects.clear_search")
                                    on:click=move |_| search.set(String::new())
                                >
                                    <Icon name="close" />
                                </button>
                            </Show>
                        </label>
                        <div class="filter-chips" role="group" aria-label=move || t("projects.quick_filters_aria")>
                            <button
                                class=move || {
                                    if quick.get().is_none() && scope.get() == Scope::All {
                                        "filter-chip active"
                                    } else {
                                        "filter-chip"
                                    }
                                }
                                aria-pressed=move || (quick.get().is_none() && scope.get() == Scope::All).to_string()
                                on:click=move |_| {
                                    quick.set(None);
                                    scope.set(Scope::All);
                                }
                            >
                                {move || t("projects.quick_all")}
                                <span class="group-count">{move || count_all()}</span>
                            </button>
                            <button
                                class=move || {
                                    if quick.get() == Some(QuickFilter::Dirty) {
                                        "filter-chip active"
                                    } else {
                                        "filter-chip"
                                    }
                                }
                                aria-pressed=move || (quick.get() == Some(QuickFilter::Dirty)).to_string()
                                on:click=move |_| {
                                    quick.set(
                                        if quick.get_untracked() == Some(QuickFilter::Dirty) {
                                            None
                                        } else {
                                            Some(QuickFilter::Dirty)
                                        },
                                    );
                                }
                            >
                                <span class="dot"></span>
                                {move || t("projects.quick_dirty")}
                            </button>
                            <button
                                class=move || {
                                    if quick.get() == Some(QuickFilter::Behind) {
                                        "filter-chip active"
                                    } else {
                                        "filter-chip"
                                    }
                                }
                                aria-pressed=move || (quick.get() == Some(QuickFilter::Behind)).to_string()
                                on:click=move |_| {
                                    quick.set(
                                        if quick.get_untracked() == Some(QuickFilter::Behind) {
                                            None
                                        } else {
                                            Some(QuickFilter::Behind)
                                        },
                                    );
                                }
                            >
                                <Icon name="arrow-down" />
                                {move || t("projects.behind")}
                            </button>
                            // #282: deshabilitado pero enfocable, con el motivo a la vista y para
                            // lectores de pantalla (un `disabled` nativo no enseña su tooltip).
                            <button
                                class="filter-chip chip-unavailable"
                                aria-disabled="true"
                                aria-describedby=with_prs_hint_id.clone()
                                title=move || t("projects.with_prs_hint")
                                on:click=move |e| e.prevent_default()
                            >
                                {move || t("projects.with_prs")}
                                <span class="chip-reason" aria-hidden="true">
                                    {move || t("projects.with_prs_reason")}
                                </span>
                            </button>
                            <span id=with_prs_hint_id.clone() class="sr-only">
                                {move || t("projects.with_prs_hint")}
                            </span>
                        </div>
                        <div
                            class="filter-chips group-chips"
                            role="group"
                            aria-label=move || t("projects.groups_aria")
                            title=move || t("projects.group_hint")
                        >
                            <span class="chips-sep" aria-hidden="true"></span>
                            {scope_chip(Scope::Favorites, "star", ts("projects.favorites"), Memo::new(move |_| count_favorites()))}
                            {move || {
                                groups_dto()
                                    .groups
                                    .into_iter()
                                    .map(|group| {
                                        let id = group.id.clone();
                                        let target = DropTarget::Group(id.clone());
                                        let target_class = target.clone();
                                        let target_drop = target.clone();
                                        let target_leave = target.clone();
                                        let group_scope = Scope::Group(id.clone());
                                        let toggle_scope = group_scope.clone();
                                        let current_class = group_scope.clone();
                                        let current_aria = group_scope.clone();
                                        let count_id = id.clone();
                                        let edit = group.clone();
                                        let delete = group.clone();
                                        view! {
                                            <div
                                                class=move || {
                                                    let mut classes = String::from("filter-chip group-chip");
                                                    if scope.get() == current_class {
                                                        classes.push_str(" active");
                                                    }
                                                    if drag_over.get().as_ref() == Some(&target_class) {
                                                        classes.push_str(" drop-target");
                                                    }
                                                    classes
                                                }
                                                on:dragover=move |e| {
                                                    e.prevent_default();
                                                    if let Some(dt) = e.data_transfer() {
                                                        dt.set_drop_effect("move");
                                                    }
                                                    drag_over.set(Some(target_drop.clone()));
                                                }
                                                on:dragleave=move |_| {
                                                    if drag_over.get_untracked().as_ref() == Some(&target_leave) {
                                                        drag_over.set(None);
                                                    }
                                                }
                                                on:drop=move |e| group_drop(target.clone(), &e)
                                            >
                                                <button
                                                    class="group-chip-main"
                                                    on:click=move |_| {
                                                        let next = if scope.get_untracked() == toggle_scope {
                                                            Scope::All
                                                        } else {
                                                            group_scope.clone()
                                                        };
                                                        scope.set(next);
                                                    }
                                                    aria-pressed=move || (scope.get() == current_aria).to_string()
                                                >
                                                    <Icon name="layers" />
                                                    <span class="ellipsis">{group.name.clone()}</span>
                                                    <span class="group-count">{move || count_group(count_id.clone())}</span>
                                                </button>
                                                <span class="group-actions">
                                                    <button
                                                        class="icon-btn"
                                                        title=move || t("projects.group_rename")
                                                        aria-label=move || t("projects.group_rename")
                                                        on:click=move |e| {
                                                            e.stop_propagation();
                                                            editing_group.set(Some(Some(edit.clone())));
                                                        }
                                                    >
                                                        <Icon name="pencil" />
                                                    </button>
                                                    <button
                                                        class="icon-btn danger"
                                                        title=move || t("projects.group_delete")
                                                        aria-label=move || t("projects.group_delete")
                                                        on:click=move |e| {
                                                            e.stop_propagation();
                                                            deleting_group.set(Some(delete.clone()));
                                                        }
                                                    >
                                                        <Icon name="close" />
                                                    </button>
                                                </span>
                                            </div>
                                        }
                                    })
                                    .collect_view()
                            }}
                            <button
                                class=move || {
                                    let mut classes = String::from("filter-chip scope-chip");
                                    if scope.get() == Scope::Ungrouped {
                                        classes.push_str(" active");
                                    }
                                    if drag_over.get() == Some(DropTarget::Ungrouped) {
                                        classes.push_str(" drop-target");
                                    }
                                    classes
                                }
                                aria-pressed=move || (scope.get() == Scope::Ungrouped).to_string()
                                on:click=move |_| {
                                    let next = if scope.get_untracked() == Scope::Ungrouped { Scope::All } else { Scope::Ungrouped };
                                    scope.set(next);
                                }
                                on:dragover=move |e| {
                                    e.prevent_default();
                                    if let Some(dt) = e.data_transfer() {
                                        dt.set_drop_effect("move");
                                    }
                                    drag_over.set(Some(DropTarget::Ungrouped));
                                }
                                on:dragleave=move |_| {
                                    if drag_over.get_untracked() == Some(DropTarget::Ungrouped) {
                                        drag_over.set(None);
                                    }
                                }
                                on:drop=move |e| group_drop(DropTarget::Ungrouped, &e)
                            >
                                <Icon name="swap" />
                                {move || t("projects.ungrouped")}
                                <span class="group-count">{move || count_ungrouped()}</span>
                            </button>
                            <button
                                class="filter-chip add-group-chip"
                                title=move || t("projects.group_hint")
                                on:click=move |_| editing_group.set(Some(None))
                            >
                                <Icon name="plus" />
                                {move || t("projects.group_new")}
                            </button>
                        </div>
                        <span class="result-count muted">
                            {move || tp("projects.count_one", "projects.count_many", list().len())}
                        </span>
                        <Show when=move || filters_active()>
                            <button
                                class="btn ghost sm"
                                on:click=move |_| {
                                    search.set(String::new());
                                    quick.set(None);
                                    scope.set(Scope::All);
                                }
                            >
                                {move || t("graph.clear_filters")}
                            </button>
                        </Show>
                    </div>

                    <Show when=move || fetching.get() || fetch_finished.get()>
                        <div class="fetch-status" role="status" aria-live="polite">
                            <div class="row">
                                <span class="grow">
                                    {move || {
                                        if fetching.get() {
                                            tf(
                                                "projects.fetch_progress",
                                                &[
                                                    ("done", fetch_done.get().to_string()),
                                                    ("total", fetch_total.get().to_string()),
                                                ],
                                            )
                                        } else {
                                            tf(
                                                "projects.fetch_finished",
                                                &[
                                                    ("ok", fetch_ok.get().to_string()),
                                                    (
                                                        "errors",
                                                        fetch_errors.get().len().to_string(),
                                                    ),
                                                ],
                                            )
                                        }
                                    }}
                                </span>
                                <span class="muted">
                                    {move || {
                                        if fetching.get() {
                                            t("projects.fetch_max_four")
                                        } else {
                                            tf(
                                                "projects.fetch_updated",
                                                &[
                                                    ("ok", fetch_ok.get().to_string()),
                                                    ("total", fetch_total.get().to_string()),
                                                ],
                                            )
                                        }
                                    }}
                                </span>
                                <button
                                    class="icon-btn"
                                    aria-label=move || t("projects.fetch_close")
                                    title=move || t("common.close")
                                    disabled=move || fetching.get()
                                    on:click=move |_| {
                                        fetch_finished.set(false);
                                        fetch_errors.set(Vec::new());
                                    }
                                >
                                    <Icon name="close" />
                                </button>
                            </div>
                            <div class="fetch-bar">
                                <span style=move || format!("width: {}%", fetch_pct())></span>
                            </div>
                            {move || {
                                let errors = fetch_errors.get();
                                (!errors.is_empty())
                                    .then(|| {
                                        view! {
                                            <details>
                                                <summary class="muted">
                                                    {tp("projects.fetch_errors_one", "projects.fetch_errors_many", errors.len())}
                                                </summary>
                                                <ul class="fetch-errors">
                                                    {errors
                                                        .into_iter()
                                                        .map(|(name, message)| {
                                                            view! { <li><strong>{name}</strong> " — " {message}</li> }
                                                        })
                                                        .collect_view()}
                                                </ul>
                                            </details>
                                        }
                                    })
                            }}
                        </div>
                    </Show>

                    {move || {
                        list()
                            .is_empty()
                            .then(|| {
                                let state = empty_state(filters_active(), any_recents());
                                let title = move || match state {
                                    EmptyState::NoRepositories => t("projects.empty_title"),
                                    _ => t("projects.empty_filtered"),
                                };
                                view! {
                                    <Empty icon="folder" title=title>
                                        {match state {
                                            EmptyState::Filtered => {
                                                view! {
                                                    <button
                                                        class="btn"
                                                        on:click=move |_| {
                                                            search.set(String::new());
                                                            quick.set(None);
                                                            scope.set(Scope::All);
                                                        }
                                                    >
                                                        {move || t("projects.clear_filters")}
                                                    </button>
                                                }
                                                    .into_any()
                                            }
                                            EmptyState::OtherGroup => {
                                                view! { <span>{move || t("projects.try_other_group")}</span> }
                                                    .into_any()
                                            }
                                            EmptyState::NoRepositories => {
                                                view! {
                                                    <span>{move || t("projects.empty_body")}</span>
                                                    <div class="row empty-actions">
                                                        {empty_actions()
                                                            .into_iter()
                                                            .enumerate()
                                                            .map(|(i, action)| {
                                                                empty_action_button(
                                                                    action,
                                                                    i == 0,
                                                                    open,
                                                                    wizard,
                                                                    scan_open,
                                                                )
                                                            })
                                                            .collect_view()}
                                                    </div>
                                                }
                                                    .into_any()
                                            }
                                        }}
                                    </Empty>
                                }
                            })
                    }}

                    <Show when=move || !list().is_empty()>
                        <div class="cards project-cards" class:compact=move || compact.get()>
                            <For
                                each=list
                                key=|(repo, group)| {
                                    (
                                        repo.path.clone(),
                                        repo.favorite,
                                        repo.name.clone(),
                                        group.as_ref().map(|g| g.id.clone()),
                                    )
                                }
                                children=move |(repo, group)| {
                                    view! {
                                        <ProjectCard
                                            repo=repo
                                            group=group
                                            on_changed=reload
                                            on_move=move |(path, name, current)| {
                                                moving.set(Some((path, name, current)));
                                            }
                                            on_optimize=move |path| optimize_repo.set(Some(path))
                                            pull_rebase=Signal::derive(pull_rebase)
                                            drag_path=drag_path
                                        />
                                    }
                                }
                            />
                        </div>
                    </Show>
                </section>
                <Show when=move || !github.get()>
                    <crate::screens::ssh::RemoteRepositoriesSection />
                </Show>
            </div>

            {move || match wizard.get() {
                Some(WizardKind::Init) => {
                    view! {
                        <InitWizard
                            initial_dir=init_dir.get_untracked().unwrap_or_default()
                            on_close=move |()| {
                                wizard.set(None);
                                reload.run(());
                            }
                        />
                    }
                        .into_any()
                }
                Some(WizardKind::Clone) => {
                    view! {
                        <CloneWizard
                            on_close=move |()| {
                                wizard.set(None);
                                reload.run(());
                            }
                        />
                    }
                        .into_any()
                }
                None => ().into_any(),
            }}

            {move || {
                scan_open
                    .get()
                    .then(|| {
                        view! {
                            <ScanFolderWizard
                                on_close=move |()| scan_open.set(false)
                                on_added=move |_| reload.run(())
                            />
                        }
                    })
            }}

            {move || {
                editing_group
                    .get()
                    .map(|group| {
                        view! {
                            <GroupEditor
                                group=group
                                on_close=move |()| editing_group.set(None)
                                on_saved=move |()| groups.reload()
                            />
                        }
                    })
            }}
            {move || {
                deleting_group
                    .get()
                    .map(|group| {
                        view! {
                            <DeleteGroup
                                group=group
                                on_close=move |()| deleting_group.set(None)
                                on_deleted=move |()| groups.reload()
                            />
                        }
                    })
            }}
            {move || {
                moving
                    .get()
                    .map(|(path, name, current)| {
                        view! {
                            <MoveToGroup
                                path=path
                                name=name
                                groups=groups_dto().groups
                                current=current
                                on_close=move |()| moving.set(None)
                                on_moved=move |()| groups.reload()
                            />
                        }
                    })
            }}
            {move || {
                optimize_repo
                    .get()
                    .map(|repo| {
                        view! {
                            <OptimizeWizard
                                repo=repo
                                on_close=move |()| optimize_repo.set(None)
                                on_done=move |()| store.refresh_project_snapshots()
                            />
                        }
                    })
            }}
        </div>
    }
}
