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
use crate::components::heatmap::MiniHeat;
use crate::components::ui::{Avatar, Callout, Dialog, Empty, Wizard};
use crate::format::{basename, parent_dir};
use crate::icons::Icon;
use crate::ipc::{call, stream};
use crate::store::{Store, ToastKind};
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

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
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
    let observer = StoredValue::new(None::<web_sys::IntersectionObserver>);
    Effect::new(move |_| {
        let Some(el) = card_ref.get() else {
            return;
        };
        if observer.get_value().is_some() {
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
                callback.forget();
                observer.set_value(Some(obs));
            }
            Err(_) => {
                // WebView antiguo sin IntersectionObserver: se carga al momento.
                visible.set(true);
            }
        }
    });
    on_cleanup(move || {
        if let Some(obs) = observer.get_value() {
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
                            "Fetch completado"
                        } else {
                            "Pull completado"
                        },
                        Some(basename(&target).to_string()),
                    );
                    store.request_snapshot(&target, true);
                    on_changed.run(());
                }
                Err(e) => store.report(
                    &e,
                    if action == "fetch" {
                        "No se pudo hacer fetch"
                    } else {
                        "No se pudo hacer pull"
                    },
                ),
            }
            busy.set(None);
            progress.set(None);
        });
    };

    let path_terminal = path.get_value();
    let path_explorer = path.get_value();
    let path_remove = path.get_value();
    let path_optimize = path.get_value();
    let move_path = repo.path.clone();
    let move_name = repo.name.clone();
    let move_group = group.as_ref().map(|g| g.id.clone());
    let dragging_path = repo.path.clone();
    let group_badge = group.clone();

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
            aria-label=format!("Proyecto {}", repo.name)
        >
            <div class="card-head">
                <Avatar name=repo.name.clone() size=30 />
                <div class="grow card-title">
                    <h3 class="ellipsis">{repo.name.clone()}</h3>
                    <div class="path ellipsis mono" title=repo.path.clone()>
                        {repo.path.clone()}
                    </div>
                </div>
                <button
                    class="icon-btn project-action"
                    aria-label=if favorite { "Quitar de favoritos" } else { "Marcar como favorito" }
                    title=if favorite { "Quitar de favoritos" } else { "Marcar como favorito" }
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
                        <div class="callout warn">"No encontrado en el disco"</div>
                    }
                        .into_any();
                }
                if !visible.get() && snap.get().is_none() && !loading.get() {
                    return view! { <div class="card-skeleton"></div> }.into_any();
                }
                let current = snap.get();
                if current.is_none() && !loading.get() {
                    return view! { <div class="muted card-status">"Estado no disponible"</div> }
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
                        || "Sin commits todavía".to_string(),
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
                                    <span class="badge down" title="Cambios sin commit">
                                        <span class="dot"></span> {n} " cambios"
                                    </span>
                                }
                            })}
                        {current
                            .as_ref()
                            .is_some_and(|s| s.ahead > 0)
                            .then(|| {
                                let n = current.as_ref().map_or(0, |s| s.ahead);
                                view! { <span class="badge up" title="Commits sin subir">"↑" {n}</span> }
                            })}
                        {current
                            .as_ref()
                            .is_some_and(|s| s.behind > 0)
                            .then(|| {
                                let n = current.as_ref().map_or(0, |s| s.behind);
                                view! { <span class="badge down" title="Commits por bajar">"↓" {n}</span> }
                            })}
                        {current
                            .as_ref()
                            .is_some_and(|s| s.upstream.is_none() && s.branch.is_some())
                            .then(|| {
                                view! { <span class="badge" title="La rama no está publicada">"solo local"</span> }
                            })}
                        {group_badge
                            .clone()
                            .map(|g| {
                                view! {
                                    <span class="badge group-badge" title="Grupo del proyecto">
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

            <div class="card-actions" role="group" aria-label="Acciones rápidas">
                <Show when=move || progress.get().is_some() && busy.get().is_some()>
                    <div class="card-progress ellipsis">{move || progress.get().unwrap_or_default()}</div>
                </Show>
                <button
                    class="icon-btn project-action"
                    title="Abrir proyecto"
                    aria-label="Abrir proyecto"
                    on:click=move |e| {
                        e.stop_propagation();
                        store.open_repo(&path.get_value());
                    }
                >
                    <Icon name="branch" />
                </button>
                <button
                    class="icon-btn project-action"
                    title="Fetch"
                    aria-label="Fetch"
                    disabled=move || busy.get().is_some()
                    on:click=move |e| {
                        e.stop_propagation();
                        run_network("fetch");
                    }
                >
                    {move || {
                        if busy.get() == Some("fetch") {
                            view! { <span class="spinner"></span> }.into_any()
                        } else {
                            view! { <Icon name="refresh" /> }.into_any()
                        }
                    }}
                </button>
                <button
                    class="icon-btn project-action"
                    title="Pull"
                    aria-label="Pull"
                    disabled=move || busy.get().is_some()
                    on:click=move |e| {
                        e.stop_propagation();
                        run_network("pull");
                    }
                >
                    {move || {
                        if busy.get() == Some("pull") {
                            view! { <span class="spinner"></span> }.into_any()
                        } else {
                            view! { <Icon name="arrow-down" /> }.into_any()
                        }
                    }}
                </button>
                <button
                    class="icon-btn project-action"
                    title="Abrir terminal en el repositorio"
                    aria-label="Abrir terminal en el repositorio"
                    on:click=move |e| {
                        e.stop_propagation();
                        let cwd = path_terminal.clone();
                        spawn(async move {
                            if let Err(e) = call(OpenSystemTerminal { cwd }).await {
                                store.report(&e, "No se pudo abrir la terminal");
                            }
                        });
                    }
                >
                    <Icon name="computer" />
                </button>
                <button
                    class="icon-btn project-action"
                    title="Abrir en el explorador"
                    aria-label="Abrir en el explorador"
                    on:click=move |e| {
                        e.stop_propagation();
                        let path = path_explorer.clone();
                        spawn(async move {
                            if let Err(e) = call(ShowInFolder { path }).await {
                                store.report(&e, "No se pudo abrir la carpeta");
                            }
                        });
                    }
                >
                    <Icon name="folder" />
                </button>
                <button
                    class="icon-btn project-action"
                    title="Optimizar repositorio"
                    aria-label="Optimizar repositorio"
                    on:click=move |e| {
                        e.stop_propagation();
                        on_optimize.run(path_optimize.clone());
                    }
                >
                    <Icon name="sparkle" />
                </button>
                <button
                    class="icon-btn project-action"
                    title="Mover a grupo…"
                    aria-label="Mover a grupo"
                    on:click=move |e| {
                        e.stop_propagation();
                        on_move.run((move_path.clone(), move_name.clone(), move_group.clone()));
                    }
                >
                    <Icon name="swap" />
                </button>
                <button
                    class="icon-btn project-action danger"
                    title="Quitar de la lista (no borra nada del disco)"
                    aria-label="Quitar de la lista"
                    on:click=move |e| {
                        e.stop_propagation();
                        let path = path_remove.clone();
                        spawn(async move {
                            let _ = call(RemoveRecent { path }).await;
                            on_changed.run(());
                        });
                    }
                >
                    <Icon name="close" />
                </button>
            </div>
        </div>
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
            error.set(Some("El nombre del grupo no puede estar vacío".into()));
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
    let title = if is_editing {
        "Renombrar grupo"
    } else {
        "Nuevo grupo"
    };
    view! {
        <Dialog
            title=title
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        "Cancelar"
                    </button>
                    <button
                        class="btn primary"
                        disabled=move || saving.get()
                        on:click=move |_| save.run(())
                    >
                        {move || if saving.get() { "Guardando…" } else { "Guardar" }}
                    </button>
                }
                    .into_any()
            })
        >
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            <label class="field">
                <span>"Nombre del grupo"</span>
                <input
                    class="input"
                    autofocus
                    placeholder="Trabajo, Personal, OSS…"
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
                "Arrastra tarjetas a un grupo o usa «Mover a grupo…» desde la tarjeta. Un repositorio pertenece como máximo a un grupo."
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
                    store.toast(ToastKind::Info, "Grupo eliminado", Some(toast_name.clone()));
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
            title="Borrar grupo"
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        "Cancelar"
                    </button>
                    <button class="btn danger solid" disabled=move || busy.get() on:click=move |_| remove.run(())>
                        "Borrar grupo"
                    </button>
                }
                    .into_any()
            })
        >
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            <p>
                "¿Borrar el grupo " <strong>{group.name.clone()}</strong> "?"
            </p>
            <p class="muted" style="margin: 0">
                "Los repositorios seguirán en la lista de proyectos y no se borrará nada del disco."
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
            title=format!("Mover «{name}» a un grupo")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        "Cancelar"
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
                    <span class="grow">"Sin grupo"</span>
                    {current_none.then(|| view! { <Icon name="check" /> })}
                </button>
                {groups_view}
            </div>
        </Dialog>
    }
}

// ───────────────────────────── Wizard: escanear carpeta ─────────────────────────────

/// F-19.6: elegir carpeta, profundidad y añadir en bloque los repositorios encontrados.
#[component]
fn ScanFolderWizard(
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
                        "Repositorios añadidos",
                        Some(format!(
                            "{} en la lista de proyectos",
                            plural(count, "repositorio", "repositorios")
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
                <p class="muted">"Arka buscará repositorios git en las subcarpetas, sin salir de esa carpeta."</p>
                <button
                    class="btn primary"
                    on:click=move |_| {
                        spawn(async move {
                            if let Ok(Some(dir)) = call(PickDirectory {
                                title: Some("Escanear carpeta".into()),
                            })
                            .await
                            {
                                folder.set(Some(dir));
                            }
                        });
                    }
                >
                    <span class="icon"><Icon name="folder" /></span>
                    "Elegir carpeta…"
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
                <p class="muted">"Profundidad de búsqueda (1 = solo las carpetas de dentro)."</p>
                <div class="row">
                    <input
                        type="range"
                        min="1"
                        max="6"
                        step="1"
                        aria-label="Profundidad de escaneo"
                        prop:value=move || depth.get().to_string()
                        on:input=move |e| {
                            if let Ok(v) = event_target_value(&e).parse::<u8>() {
                                depth.set(v.clamp(1, 6));
                            }
                        }
                    />
                    <span class="badge">{move || format!("{} niveles", depth.get())}</span>
                </div>
                <div class="muted">"Ignora carpetas ocultas, .git interno y enlaces simbólicos."</div>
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
                                "Buscando repositorios…"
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
                            <Empty icon="folder" title="No se encontraron repositorios">
                                <span>"Prueba con otra carpeta o más profundidad."</span>
                            </Empty>
                        }
                            .into_any();
                    }
                    let all_selected = !found.repositories.is_empty()
                        && found.repositories.iter().all(|r| selected.get().contains(&r.path));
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
                                {format!("{} encontrados", found.repositories.len())}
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
                                {if all_selected { "Quitar selección" } else { "Seleccionar todos" }}
                            </button>
                        </div>
                        {found
                            .truncated
                            .then(|| {
                                view! {
                                    <Callout kind="warn">
                                        "Se alcanzó el límite de seguridad; puede haber más repositorios. Reduce la profundidad o elige una subcarpeta."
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
            title="Escanear carpeta"
            steps=vec!["Carpeta", "Profundidad", "Resultados"]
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
                    Some(format!(
                        "Añadir {}",
                        plural(selected.get().len(), "seleccionado", "seleccionados")
                    ))
                } else {
                    Some("Siguiente →".into())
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

/// F-19.1–F-19.7: vista general de proyectos.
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
                title: Some("Abrir repositorio".into()),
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
                        "Esa carpeta no es un repositorio git",
                        Some("Te ayudo a inicializarla.".into()),
                    );
                    init_dir.set(Some(parent_dir(&dir)));
                    wizard.set(Some(WizardKind::Init));
                }
                Err(e) => store.report(&e, "No se pudo abrir"),
            }
        });
    });

    let assign_group = Callback::new(move |(path, group_id): (String, Option<String>)| {
        spawn(async move {
            match call(AssignProjectGroup { path, group_id }).await {
                Ok(()) => groups.reload(),
                Err(e) => store.report(&e, "No se pudo mover el proyecto"),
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
            store.toast(ToastKind::Info, "No hay proyectos para actualizar", None);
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
                    match call(Fetch { repo: path.clone() }).await {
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
                            "Fetch de todos completado",
                            Some(plural(
                                fetch_ok.get_untracked(),
                                "repositorio actualizado",
                                "repositorios actualizados",
                            )),
                        );
                    } else {
                        store.toast(
                            ToastKind::Error,
                            format!("Fetch terminado con {} error(es)", errors.len()),
                            Some("Revisa la lista de errores en Proyectos.".into()),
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
    let filters_active = move || !search.get().trim().is_empty() || quick.get().is_some();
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

    let scope_button = move |target: Scope,
                             icon: &'static str,
                             label: &'static str,
                             count: Memo<usize>| {
        let current_class = target.clone();
        let current_aria = target.clone();
        view! {
            <button
                class=move || {
                    if scope.get() == current_class { "group-item current" } else { "group-item" }
                }
                on:click=move |_| scope.set(target.clone())
                aria-pressed=move || (scope.get() == current_aria).to_string()
            >
                <span class="icon"><Icon name=icon /></span>
                <span class="grow ellipsis">{label}</span>
                <span class="group-count">{move || count.get()}</span>
            </button>
        }
    };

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
                        <h1>"Proyectos"</h1>
                        <div class="projects-switch" role="tablist" aria-label="Vista de proyectos">
                            <button
                                class=move || if github.get() { "projects-switch-btn" } else { "projects-switch-btn active" }
                                role="tab"
                                aria-selected=move || (!github.get()).to_string()
                                on:click=move |_| github.set(false)
                            >
                                <span class="icon"><Icon name="layers" /></span>
                                "Locales"
                            </button>
                            <button
                                class=move || if github.get() { "projects-switch-btn active" } else { "projects-switch-btn" }
                                role="tab"
                                aria-selected=move || github.get().to_string()
                                on:click=move |_| github.set(true)
                            >
                                <span class="icon"><Icon name="cloud" /></span>
                                "Mis repos"
                            </button>
                        </div>
                    </div>
                    <p class="muted">
                        {move || {
                            if github.get() {
                                "Repositorios de tu cuenta y organizaciones · clona con un clic".to_string()
                            } else {
                                format!(
                                    "{} · {} con cambios",
                                    plural(count_all(), "repositorio", "repositorios"),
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
                                        }),
                                )
                            }
                        }}
                    </p>
                </div>
                <div class="project-actions">
                    <Show when=move || !github.get()>
                    <button class="btn" on:click=move |_| open.run(()) title="Abrir una carpeta que ya usa git">
                        <span class="icon"><Icon name="folder" /></span>
                        "Abrir"
                    </button>
                    <button
                        class="btn"
                        on:click=move |_| wizard.set(Some(WizardKind::Clone))
                        title="Clonar desde GitHub, GitLab o cualquier URL"
                    >
                        <span class="icon"><Icon name="download" /></span>
                        "Clonar"
                    </button>
                    <button
                        class="btn"
                        on:click=move |_| {
                            init_dir.set(None);
                            wizard.set(Some(WizardKind::Init));
                        }
                        title="Inicializar un repositorio paso a paso"
                    >
                        <span class="icon"><Icon name="sparkle" /></span>
                        "Crear"
                    </button>
                    <button
                        class="btn"
                        on:click=move |_| scan_open.set(true)
                        title="Buscar repositorios en una carpeta"
                    >
                        <span class="icon"><Icon name="search" /></span>
                        "Escanear carpeta…"
                    </button>
                    <button
                        class="btn primary"
                        disabled=move || fetching.get()
                        on:click=move |_| start_fetch_all.run(())
                        title="Ejecutar git fetch en todos los proyectos (máximo 4 a la vez)"
                    >
                        <span class="icon"><Icon name="refresh" /></span>
                        {move || if fetching.get() { "Actualizando…" } else { "Fetch de todos" }}
                    </button>
                    </Show>
                    <Show when=move || github.get()>
                        <button
                            class="btn"
                            on:click=move |_| {
                                init_dir.set(None);
                                wizard.set(Some(WizardKind::Init));
                            }
                            title="Crear un repositorio local o en GitHub"
                        >
                            <span class="icon"><Icon name="sparkle" /></span>
                            "Crear repositorio"
                        </button>
                        <button
                            class="btn"
                            on:click=move |_| wizard.set(Some(WizardKind::Clone))
                            title="Clonar desde cualquier URL"
                        >
                            <span class="icon"><Icon name="download" /></span>
                            "Clonar por URL"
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
                <aside class="project-groups" aria-label="Grupos de proyectos">
                    <div class="group-head">
                        <span>"Grupos"</span>
                        <button
                            class="icon-btn"
                            title="Nuevo grupo"
                            aria-label="Nuevo grupo"
                            on:click=move |_| editing_group.set(Some(None))
                        >
                            <Icon name="plus" />
                        </button>
                    </div>
                    {scope_button(Scope::All, "layers", "Todos", Memo::new(move |_| count_all()))}
                    {scope_button(Scope::Favorites, "star", "Favoritos", Memo::new(move |_| count_favorites()))}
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
                                let current_class = group_scope.clone();
                                let current_aria = group_scope.clone();
                                let count_id = id.clone();
                                let edit = group.clone();
                                let delete = group.clone();
                                view! {
                                    <div
                                        class=move || {
                                            let mut classes = String::from("group-item project-group");
                                            if scope.get() == current_class {
                                                classes.push_str(" current");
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
                                            class="group-main"
                                            on:click=move |_| scope.set(group_scope.clone())
                                            aria-pressed=move || (scope.get() == current_aria).to_string()
                                        >
                                            <span class="icon"><Icon name="layers" /></span>
                                            <span class="grow ellipsis">{group.name.clone()}</span>
                                            <span class="group-count">{move || count_group(count_id.clone())}</span>
                                        </button>
                                        <span class="group-actions">
                                            <button
                                                class="icon-btn"
                                                title="Renombrar grupo"
                                                aria-label="Renombrar grupo"
                                                on:click=move |e| {
                                                    e.stop_propagation();
                                                    editing_group.set(Some(Some(edit.clone())));
                                                }
                                            >
                                                <Icon name="pencil" />
                                            </button>
                                            <button
                                                class="icon-btn danger"
                                                title="Borrar grupo"
                                                aria-label="Borrar grupo"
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
                    <div
                        class=move || {
                            if drag_over.get() == Some(DropTarget::Ungrouped) {
                                "group-item ungrouped drop-target"
                            } else {
                                "group-item ungrouped"
                            }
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
                        <button
                            class=move || {
                                if scope.get() == Scope::Ungrouped {
                                    "group-main current"
                                } else {
                                    "group-main"
                                }
                            }
                            on:click=move |_| scope.set(Scope::Ungrouped)
                        >
                            <span class="icon"><Icon name="swap" /></span>
                            <span class="grow ellipsis">"Sin grupo"</span>
                            <span class="group-count">{move || count_ungrouped()}</span>
                        </button>
                    </div>
                    <p class="group-hint">
                        "Arrastra una tarjeta a un grupo o usa «Mover a grupo…» en sus acciones."
                    </p>
                </aside>

                <section class="projects-main">
                    <div class="project-filters">
                        <label class="project-search">
                            <span class="icon"><Icon name="search" /></span>
                            <input
                                class="input"
                                aria-label="Buscar proyecto por nombre o ruta"
                                placeholder="Buscar por nombre o ruta…"
                                prop:value=move || search.get()
                                on:input=move |e| search.set(event_target_value(&e))
                            />
                            <Show when=move || !search.get().is_empty()>
                                <button
                                    class="icon-btn"
                                    aria-label="Limpiar búsqueda"
                                    on:click=move |_| search.set(String::new())
                                >
                                    <Icon name="close" />
                                </button>
                            </Show>
                        </label>
                        <div class="filter-chips" role="group" aria-label="Filtros rápidos">
                            <button
                                class=move || {
                                    if quick.get().is_none() { "filter-chip active" } else { "filter-chip" }
                                }
                                aria-pressed=move || (quick.get().is_none()).to_string()
                                on:click=move |_| quick.set(None)
                            >
                                "Todos"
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
                                "Con cambios"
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
                                "Por detrás"
                            </button>
                            <button
                                class="filter-chip"
                                disabled
                                aria-disabled="true"
                                title="Disponible con la integración de GitHub"
                            >
                                "Con PRs abiertas"
                            </button>
                        </div>
                        <span class="result-count muted">
                            {move || plural(list().len(), "proyecto", "proyectos")}
                        </span>
                        <Show when=move || filters_active()>
                            <button
                                class="btn ghost sm"
                                on:click=move |_| {
                                    search.set(String::new());
                                    quick.set(None);
                                }
                            >
                                "Limpiar filtros"
                            </button>
                        </Show>
                    </div>

                    <Show when=move || fetching.get() || fetch_finished.get()>
                        <div class="fetch-status" role="status" aria-live="polite">
                            <div class="row">
                                <span class="grow">
                                    {move || {
                                        if fetching.get() {
                                            format!(
                                                "Fetch de todos: {}/{}",
                                                fetch_done.get(),
                                                fetch_total.get()
                                            )
                                        } else {
                                            format!(
                                                "Fetch terminado: {} correctos, {} con error",
                                                fetch_ok.get(),
                                                fetch_errors.get().len()
                                            )
                                        }
                                    }}
                                </span>
                                <span class="muted">
                                    {move || {
                                        if fetching.get() {
                                            "máx. 4 a la vez".to_string()
                                        } else {
                                            format!("{}/{} actualizados", fetch_ok.get(), fetch_total.get())
                                        }
                                    }}
                                </span>
                                <button
                                    class="icon-btn"
                                    aria-label="Cerrar resumen de fetch"
                                    title="Cerrar"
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
                                                    {format!("{} errores", errors.len())}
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
                        let empty = list().is_empty();
                        let any = any_recents();
                        empty
                            .then(|| {
                                let filtered = filters_active()
                                    || scope.get() != Scope::All;
                                view! {
                                    <Empty
                                        icon="folder"
                                        title=if filtered { "Ningún proyecto coincide" } else { "Aún no hay proyectos" }
                                    >
                                        {if filtered {
                                            view! {
                                                <button
                                                    class="btn"
                                                    on:click=move |_| {
                                                        search.set(String::new());
                                                        quick.set(None);
                                                        scope.set(Scope::All);
                                                    }
                                                >
                                                    "Quitar filtros"
                                                </button>
                                            }
                                                .into_any()
                                        } else if any {
                                            view! { <span>"Prueba con otro grupo o limpia los filtros."</span> }
                                                .into_any()
                                        } else {
                                            view! { <span>"Abre, clona, crea o escanea una carpeta para empezar."</span> }
                                                .into_any()
                                        }}
                                    </Empty>
                                }
                            })
                    }}

                    <Show when=move || !list().is_empty()>
                        <div class="cards project-cards">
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
