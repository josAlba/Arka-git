//! F-53: paleta de comandos `Ctrl/Cmd+K`.
//!
//! El componente solo pinta el catálogo y traduce la selección a acciones ya existentes
//! (store, wizards y vistas). La búsqueda/ranking son lógica pura en `commands`.
//! #280: además busca ramas, commits ya cargados y archivos con cambios, con queries que
//! ya existían (`VcBranches`, `VcHistory`, `VcStatus`).

use std::time::Duration;

use arka_contract::{
    GetSettings, SettingsPatch, Theme, UpdateSettings, VcBranches, VcHistory, VcStatus,
};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::action_tone::tone_for_command;
use crate::commands::{self, CommandContext, CommandId, CommandSpec, CommandTarget};
use crate::components::kbd::Kbd;
use crate::format::basename;
use crate::i18n::{t, tf, tp, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::palette_query::{self, Chip};
use crate::shortcuts;
use crate::store::{Active, FileHistoryTarget, RepoCommand, RepoView, Store, ToastKind};
use crate::util::{apply_theme, spawn};

/// Commits que se ofrecen en la paleta: la primera página del grafo con su filtro.
const PALETTE_COMMITS: u32 = 200;

#[derive(Clone, PartialEq)]
enum Row {
    Section(&'static str),
    Command { index: usize, spec: CommandSpec },
}

fn icon_for(id: CommandId) -> &'static str {
    match id {
        CommandId::Shortcuts => "key",
        CommandId::Settings => "gear",
        CommandId::ToggleTheme => "eye",
        CommandId::Projects => "folder",
        CommandId::OpenRepo => "branch",
        CommandId::CloseRepo => "close",
        CommandId::ViewHistory => "branch",
        CommandId::GraphFocus => "expand",
        CommandId::ViewChanges => "file",
        CommandId::ViewActivity => "chart",
        CommandId::ViewGitHub => "pull-request",
        CommandId::ViewHealth => "health",
        CommandId::ToggleTerminal => "computer",
        CommandId::ToggleAudit => "list",
        CommandId::ToggleAssistant => "sparkle",
        CommandId::Fetch => "fetch",
        CommandId::Pull => "pull",
        CommandId::Push => "push",
        CommandId::Commit => "commit",
        CommandId::NewBranch => "branch-plus",
        CommandId::Stash => "stash-save",
        CommandId::StashPop => "stash-pop",
        CommandId::NewTag => "tag",
        CommandId::NewWorktree => "layers",
        CommandId::Optimize => "sparkle",
        CommandId::Undo => "undo",
        CommandId::ViewReflog => "history",
        CommandId::CompareRefs => "swap",
        CommandId::RevealBranch => "branch",
        CommandId::RevealCommit => "commit",
        CommandId::OpenFile => "file",
        CommandId::FileHistory => "history",
        CommandId::AddRepository => "plus",
        CommandId::ShowInGraph => "filter",
        CommandId::IgnoreRules => "eye-off",
    }
}

fn active_repo(store: &Store) -> Option<String> {
    match store.active.get_untracked() {
        Active::Repo(path) => Some(path),
        _ => None,
    }
}

fn execute_command(store: Store, spec: CommandSpec) {
    let active = active_repo(&store);
    let target = spec.repo.clone().or(active);
    match spec.id {
        CommandId::Shortcuts => {
            store.shortcuts_open.set(true);
        }
        CommandId::Settings => store.set_active(Active::Settings),
        CommandId::ToggleTheme => toggle_theme(store),
        CommandId::Projects => store.set_active(Active::Projects),
        CommandId::OpenRepo => {
            if let Some(path) = spec.repo {
                store.open_repo(&path);
            }
        }
        CommandId::CloseRepo => {
            if let Some(path) = spec.repo {
                store.close_repo(&path);
            }
        }
        CommandId::ViewHistory => set_view(store, target, RepoView::Graph),
        CommandId::GraphFocus => {
            if let Some(repo) = require_repo(store, target) {
                store.request_graph_focus(&repo);
            }
        }
        CommandId::ViewChanges => set_view(store, target, RepoView::Changes),
        CommandId::ViewActivity => set_view(store, target, RepoView::Activity),
        CommandId::ViewGitHub => set_view(store, target, RepoView::GitHub),
        CommandId::ViewHealth => set_view(store, target, RepoView::Health),
        CommandId::ViewReflog => set_view(store, target, RepoView::Reflog),
        CommandId::CompareRefs => {
            if let Some(repo) = require_repo(store, target) {
                store.set_active(Active::Repo(repo.clone()));
                store.request_compare(&repo, None, None);
            }
        }
        CommandId::Undo => send(store, target, RepoCommand::Undo),
        CommandId::IgnoreRules => send(store, target, RepoCommand::IgnoreRules),
        CommandId::Optimize => {
            if let Some(repo) = require_repo(store, target) {
                store.send_repo_command(&repo, RepoCommand::Optimize);
            }
        }
        CommandId::ToggleTerminal => {
            if let Some(repo) = require_repo(store, target) {
                store.toggle_terminal_panel(&repo);
            }
        }
        CommandId::ToggleAudit => {
            if let Some(repo) = require_repo(store, target) {
                store.toggle_audit_panel(&repo);
            }
        }
        CommandId::ToggleAssistant => {
            if let Some(repo) = require_repo(store, target) {
                store.toggle_assistant(&repo);
            }
        }
        CommandId::Fetch => send(store, target, RepoCommand::Fetch),
        CommandId::Pull => send(store, target, RepoCommand::Pull),
        CommandId::Push => send(store, target, RepoCommand::Push),
        CommandId::Commit => {
            if let Some(repo) = require_repo(store, target) {
                store.set_view(&repo, RepoView::Changes);
                store.request_commit_focus(&repo);
            }
        }
        CommandId::NewBranch => send(store, target, RepoCommand::NewBranch),
        CommandId::Stash => send(store, target, RepoCommand::Stash),
        CommandId::StashPop => send(store, target, RepoCommand::StashPop),
        CommandId::NewTag => {
            if let Some(repo) = require_repo(store, target) {
                store.request_create_tag(&repo);
            }
        }
        CommandId::NewWorktree => {
            if let Some(repo) = require_repo(store, target) {
                store.request_create_worktree(&repo);
            }
        }
        CommandId::ShowInGraph => {
            if let (Some(repo), Some(CommandTarget::Filter(filter))) =
                (require_repo(store, target), spec.target)
            {
                // El filtro es del worktree visible, como el de la barra del Historial.
                let wt = active_worktree(store, &repo);
                store.repo(&wt).filter.set(filter);
                store.set_view(&repo, RepoView::Graph);
            }
        }
        CommandId::AddRepository => {
            store.add_repo_dir.set(None);
            store.open_add_repo(crate::add_repo_flow::AddRepoStep::Menu);
        }
        CommandId::RevealBranch
        | CommandId::RevealCommit
        | CommandId::OpenFile
        | CommandId::FileHistory => {
            if let (Some(repo), Some(goal)) = (require_repo(store, target), spec.target) {
                open_target(store, &repo, goal);
            }
        }
    }
}

/// #280: lleva a la rama, al commit o al archivo elegido con las acciones ya existentes.
///
/// La vista y la pestaña van con la ruta de la pestaña; el filtro, la selección y el foco de
/// Cambios, con el worktree activo, que es donde escuchan `GraphView` y `ChangesView`.
fn open_target(store: Store, repo: &str, goal: CommandTarget) {
    let wt = active_worktree(store, repo);
    store.set_active(Active::Repo(repo.to_string()));
    match goal {
        CommandTarget::Branch { name, head } => {
            store.unfilter_branch(&wt, &name);
            store.set_view(repo, RepoView::Graph);
            store.reveal_commit(&wt, head);
        }
        CommandTarget::Commit { hash } => {
            store.set_view(repo, RepoView::Graph);
            store.reveal_commit(&wt, hash);
        }
        // #363: se aplica en `execute_command` (no abre un destino concreto).
        CommandTarget::Filter(_) => {}
        CommandTarget::File { path, staged } => {
            store.set_view(repo, RepoView::Changes);
            store.request_changes_focus(&wt, path, staged);
        }
        CommandTarget::FileHistory { path } => {
            store.open_file_history(repo, FileHistoryTarget { repo: wt, path });
        }
    }
}

/// Worktree activo de la pestaña `repo` (la propia ruta si no hay ninguno elegido).
fn active_worktree(store: Store, repo: &str) -> String {
    store
        .repo(repo)
        .worktree
        .get_untracked()
        .unwrap_or_else(|| repo.to_string())
}

fn require_repo(store: Store, repo: Option<String>) -> Option<String> {
    if repo.is_none() {
        store.toast(
            ToastKind::Info,
            t("app.repo_required_title"),
            Some(t("app.repo_required_body")),
        );
    }
    repo
}

fn send(store: Store, repo: Option<String>, command: RepoCommand) {
    if let Some(repo) = require_repo(store, repo) {
        store.send_repo_command(&repo, command);
    }
}

fn set_view(store: Store, repo: Option<String>, view: RepoView) {
    if let Some(repo) = require_repo(store, repo) {
        store.set_active(Active::Repo(repo.clone()));
        store.set_view(&repo, view);
    }
}

fn toggle_theme(store: Store) {
    spawn(async move {
        let Ok(settings) = call(GetSettings).await else {
            return;
        };
        let next = match settings.theme {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
            Theme::System => Theme::Light,
        };
        let label = if next == Theme::Light {
            t("settings.theme_light").to_lowercase()
        } else {
            t("settings.theme_dark").to_lowercase()
        };
        let patch = SettingsPatch {
            theme: Some(next.clone()),
            ..Default::default()
        };
        match call(UpdateSettings { patch }).await {
            Ok(()) => {
                apply_theme(&next);
                crate::terminal::refresh_theme();
                store.success(tf("palette.theme_changed", &[("theme", label)]), None);
            }
            Err(e) => store.report(&e, &t("palette.theme_failed")),
        }
    });
}

#[component]
pub fn CommandPalette() -> impl IntoView {
    let store = Store::get();
    let open = store.palette_open;
    let query = RwSignal::new(String::new());
    let selected = RwSignal::new(0usize);
    let staged = RwSignal::new(false);
    // #280: resultados de los proveedores (ramas, commits y archivos) del repo activo.
    let branch_items = RwSignal::new(Vec::<CommandSpec>::new());
    let commit_items = RwSignal::new(Vec::<CommandSpec>::new());
    let file_items = RwSignal::new(Vec::<CommandSpec>::new());
    // #363: chips de filtro (`author:mei`…) y commits que cumplen su filtro.
    let chips = RwSignal::new(Vec::<Chip>::new());
    let chip_items = RwSignal::new(None::<Vec<CommandSpec>>);
    let input_ref = NodeRef::<leptos::html::Input>::new();
    let previous_focus: StoredValue<Option<web_sys::HtmlElement>> = StoredValue::new(None);
    let was_open = StoredValue::new(false);
    // Ejecutar un comando puede abrir otro diálogo: en ese caso no devolvemos el foco.
    let restore_focus = StoredValue::new(true);

    // Foco: al abrir se captura el elemento anterior y se enfoca la búsqueda; al cerrar se devuelve.
    Effect::new(move |_| {
        let is_open = open.get();
        if is_open && !was_open.get_value() {
            let previous = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.active_element())
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok());
            previous_focus.set_value(previous);
            restore_focus.set_value(true);
            query.set(String::new());
            chips.set(Vec::new());
            selected.set(0);
            let input = input_ref;
            set_timeout(
                move || {
                    if open.try_get_untracked() == Some(true)
                        && let Some(el) = input.try_get_untracked().flatten()
                    {
                        let _ = el.focus();
                    }
                },
                Duration::from_millis(0),
            );
        } else if !is_open
            && was_open.get_value()
            && restore_focus.get_value()
            && let Some(el) = previous_focus.get_value()
        {
            set_timeout(
                move || {
                    let _ = el.focus();
                },
                Duration::from_millis(0),
            );
        }
        was_open.set_value(is_open);
    });

    // Saber si hay cambios preparados para ofrecer «Crear commit» y cargar los proveedores.
    // Cada apertura es una generación: una respuesta de una apertura anterior se descarta.
    let generation = StoredValue::new(0u32);
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        generation.update_value(|g| *g = g.wrapping_add(1));
        let current = generation.get_value();
        let fresh = move || generation.try_get_value() == Some(current);
        staged.set(false);
        branch_items.set(Vec::new());
        commit_items.set(Vec::new());
        file_items.set(Vec::new());
        let Active::Repo(repo) = store.active.get() else {
            return;
        };
        let with_repo = move |items: Vec<CommandSpec>, repo: &str| {
            items
                .into_iter()
                .map(|spec| spec.with_repo(repo))
                .collect::<Vec<_>>()
        };
        // Las consultas van contra el worktree activo (lo que se ve en Historial y Cambios); los
        // comandos se etiquetan con la pestaña, y `open_target` vuelve a resolver el worktree.
        let wt = active_worktree(store, &repo);
        let (status_repo, status_wt) = (repo.clone(), wt.clone());
        spawn(async move {
            if let Ok(status) = call(VcStatus { repo: status_wt }).await
                && fresh()
            {
                staged.try_set(!status.staged.is_empty());
                let mut items = commands::file_commands(&status);
                items.extend(commands::file_history_commands(&status));
                file_items.try_set(with_repo(items, &status_repo));
            }
        });
        let (branches_repo, branches_wt) = (repo.clone(), wt.clone());
        spawn(async move {
            if let Ok(branches) = call(VcBranches { repo: branches_wt }).await
                && fresh()
            {
                let mut all = branches.local;
                all.extend(branches.remote);
                branch_items.try_set(with_repo(commands::branch_commands(&all), &branches_repo));
            }
        });
        let filter = store.repo(&wt).filter.get_untracked();
        spawn(async move {
            if let Ok(page) = call(VcHistory {
                repo: wt,
                filter,
                skip: 0,
                limit: PALETTE_COMMITS,
            })
            .await
                && fresh()
            {
                commit_items.try_set(with_repo(commands::commit_commands(&page.rows), &repo));
            }
        });
    });

    // #363: filtro del historial que equivale a los chips (también al que se sigue escribiendo).
    let chip_filter = Memo::new(move |_| {
        if !matches!(store.active.get(), Active::Repo(_)) {
            return None;
        }
        let (all, rest) = palette_query::all_chips(&chips.get(), &query.get());
        palette_query::history_filter(&all, &rest)
    });
    let chip_generation = StoredValue::new(0u32);
    Effect::new(move |_| {
        let filter = chip_filter.get();
        chip_generation.update_value(|g| *g = g.wrapping_add(1));
        let current = chip_generation.get_value();
        chip_items.set(None);
        let (Some(filter), Active::Repo(repo)) = (filter, store.active.get_untracked()) else {
            return;
        };
        // Breve espera para no lanzar una consulta por tecla.
        set_timeout(
            move || {
                if chip_generation.try_get_value() != Some(current) {
                    return;
                }
                let wt = active_worktree(store, &repo);
                spawn(async move {
                    let page = call(VcHistory {
                        repo: wt,
                        filter: filter.clone(),
                        skip: 0,
                        limit: PALETTE_COMMITS,
                    })
                    .await;
                    if chip_generation.try_get_value() != Some(current) {
                        return;
                    }
                    let rows = page.map(|p| p.rows).unwrap_or_default();
                    let mut items: Vec<CommandSpec> = commands::commit_commands(&rows)
                        .into_iter()
                        .map(|spec| spec.with_repo(&repo))
                        .collect();
                    if !rows.is_empty() {
                        items.push(
                            commands::show_in_graph_command(
                                filter,
                                rows.len(),
                                PALETTE_COMMITS as usize,
                            )
                            .with_repo(&repo),
                        );
                    }
                    chip_items.try_set(Some(items));
                });
            },
            Duration::from_millis(180),
        );
    });

    let commands = Memo::new(move |_| {
        let has_repo = matches!(store.active.get(), Active::Repo(_));
        let mut list = commands::available_commands(&CommandContext {
            has_repo,
            has_staged: staged.get(),
        });
        for path in store.open_repos.get() {
            let name = basename(&path).to_string();
            list.push(
                CommandSpec::new(
                    CommandId::OpenRepo,
                    tf("commands.open_repo", &[("name", name.clone())]),
                    ts("commands.section_open_repos"),
                    &[
                        "pestaña",
                        "repositorio",
                        "abrir",
                        "cambiar",
                        "tab",
                        "repository",
                        "open",
                        "switch",
                    ],
                )
                .with_repo(path.clone()),
            );
            list.push(
                CommandSpec::new(
                    CommandId::CloseRepo,
                    tf("commands.close_repo", &[("name", name.clone())]),
                    ts("commands.section_open_repos"),
                    &[
                        "pestaña",
                        "repositorio",
                        "cerrar",
                        "tab",
                        "repository",
                        "close",
                    ],
                )
                .with_repo(path),
            );
        }
        list.extend(branch_items.get());
        list.extend(commit_items.get());
        list.extend(file_items.get());
        list
    });

    let matches = Memo::new(move |_| {
        if chip_filter.get().is_some() {
            // Con chips la paleta lista los commits del filtro tal cual llegan del historial.
            return chip_items
                .get()
                .unwrap_or_default()
                .into_iter()
                .map(|spec| commands::CommandMatch { spec, score: 0 })
                .collect();
        }
        commands::rank_palette(&commands.get(), &query.get(), commands::DYNAMIC_LIMIT)
    });

    let rows = Memo::new(move |_| {
        let mut rows = Vec::new();
        let mut index = 0usize;
        for group in commands::group_matches(matches.get()) {
            rows.push(Row::Section(group.section));
            for item in group.items {
                rows.push(Row::Command {
                    index,
                    spec: item.spec,
                });
                index += 1;
            }
        }
        rows
    });

    let count = Memo::new(move |_| {
        rows.get()
            .iter()
            .filter(|row| matches!(row, Row::Command { .. }))
            .count()
    });

    Effect::new(move |_| {
        let total = count.get();
        let current = selected.get();
        if total == 0 && current != 0 {
            selected.set(0);
        } else if total > 0 && current >= total {
            selected.set(total - 1);
        }
    });

    // Mantén visible la opción activa al navegar con ↑/↓.
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        let index = selected.get();
        if let Some(document) = web_sys::window().and_then(|window| window.document())
            && let Some(option) = document.get_element_by_id(&format!("cmdk-option-{index}"))
        {
            option.scroll_into_view();
        }
    });

    let run_selected = move || {
        let current = selected.get_untracked();
        let spec = rows.get_untracked().into_iter().find_map(|row| match row {
            Row::Command { index, spec } if index == current => Some(spec),
            _ => None,
        });
        if let Some(spec) = spec {
            restore_focus.set_value(false);
            store.palette_open.set(false);
            execute_command(store, spec);
        }
    };

    let on_keydown = move |event: web_sys::KeyboardEvent| {
        let total = count.get_untracked();
        let key = event.key();
        if matches!(
            key.as_str(),
            "ArrowDown" | "ArrowUp" | "Home" | "End" | "Enter" | "Escape" | "Tab"
        ) {
            // Evita que un diálogo abierto debajo reaccione al mismo Escape/Enter.
            event.stop_propagation();
        }
        match key.as_str() {
            "ArrowDown" => {
                event.prevent_default();
                if total > 0 {
                    selected.update(|index| *index = (*index + 1) % total);
                }
            }
            "ArrowUp" => {
                event.prevent_default();
                if total > 0 {
                    selected.update(|index| {
                        *index = if *index == 0 { total - 1 } else { *index - 1 };
                    });
                }
            }
            "Home" => {
                event.prevent_default();
                selected.set(0);
            }
            "End" => {
                event.prevent_default();
                selected.set(total.saturating_sub(1));
            }
            "Enter" => {
                event.prevent_default();
                run_selected();
            }
            "Escape" => {
                event.prevent_default();
                restore_focus.set_value(true);
                store.palette_open.set(false);
            }
            "Tab" => {
                // Foco atrapado: la paleta no deja escapar el tabulador al resto de la app.
                event.prevent_default();
                if let Some(el) = input_ref.get_untracked() {
                    let _ = el.focus();
                }
            }
            _ => {}
        }
    };

    // El foco llega a la búsqueda un instante después de pintarla: un `Escape` en ese hueco no pasa
    // por la paleta y se perdería. Los que sí pasan no llegan aquí (`stop_propagation`).
    let outside_escape = window_event_listener(leptos::ev::keydown, move |event| {
        if event.key() == "Escape"
            && !event.default_prevented()
            && open.try_get_untracked() == Some(true)
        {
            event.prevent_default();
            restore_focus.set_value(true);
            store.palette_open.set(false);
        }
    });
    on_cleanup(move || outside_escape.remove());

    let run = move |spec: CommandSpec| {
        restore_focus.set_value(false);
        store.palette_open.set(false);
        execute_command(store, spec);
    };

    view! {
        {move || {
            open.get()
                .then(|| {
                    view! {
                        <div
                            class="cmdk-overlay"
                            role="presentation"
                            on:mousedown=move |event| {
                                if event.target().is_some()
                                    && event.target() == event.current_target()
                                {
                                    restore_focus.set_value(true);
                                    store.palette_open.set(false);
                                }
                            }
                            on:keydown=on_keydown
                        >
                            <div
                                class="cmdk"
                                role="dialog"
                                aria-modal="true"
                                aria-label=move || t("palette.title")
                            >
                                <div class="cmdk-search">
                                    <span class="icon"><Icon name="search" /></span>
                                    {move || {
                                        chips
                                            .get()
                                            .into_iter()
                                            .enumerate()
                                            .map(|(i, chip)| {
                                                let label = chip.label();
                                                let edit_label = label.clone();
                                                let remove_label = label.clone();
                                                let token = format!("{}:{}", chip.kind.prefix(), chip.value);
                                                view! {
                                                    <span class="cmdk-chip">
                                                        <button
                                                            class="cmdk-chip-main"
                                                            type="button"
                                                            aria-label=move || tf("palette.chip_edit", &[("label", edit_label.clone())])
                                                            on:click=move |_| {
                                                                // Editable: vuelve al campo como texto.
                                                                chips.update(|c| { c.remove(i); });
                                                                query.update(|q| *q = format!("{token} {q}").trim_end().to_string());
                                                                if let Some(el) = input_ref.get_untracked() {
                                                                    let _ = el.focus();
                                                                }
                                                            }
                                                        >
                                                            <Icon name=chip.kind.icon() />
                                                            <span>{label}</span>
                                                        </button>
                                                        <button
                                                            class="cmdk-chip-remove"
                                                            type="button"
                                                            aria-label=move || tf("palette.chip_remove", &[("label", remove_label.clone())])
                                                            on:click=move |_| {
                                                                chips.update(|c| { c.remove(i); });
                                                                if let Some(el) = input_ref.get_untracked() {
                                                                    let _ = el.focus();
                                                                }
                                                            }
                                                        >
                                                            <Icon name="close" />
                                                        </button>
                                                    </span>
                                                }
                                            })
                                            .collect_view()
                                    }}
                                    <input
                                        node_ref=input_ref
                                        class="cmdk-input"
                                        placeholder=move || t("palette.placeholder")
                                        aria-label=move || t("palette.search")
                                        role="combobox"
                                        aria-haspopup="listbox"
                                        aria-expanded="true"
                                        aria-controls="cmdk-list"
                                        aria-autocomplete="list"
                                        aria-activedescendant=move || {
                                            if count.get() > 0 {
                                                format!("cmdk-option-{}", selected.get())
                                            } else {
                                                String::new()
                                            }
                                        }
                                        prop:value=move || query.get()
                                        on:input=move |event| {
                                            let value = event_target_value(&event);
                                            let (absorbed, rest) = palette_query::absorb_chips(&value);
                                            if absorbed.is_empty() {
                                                query.set(value);
                                            } else {
                                                chips.update(|c| c.extend(absorbed));
                                                query.set(rest);
                                            }
                                            selected.set(0);
                                        }
                                        on:keydown=move |event: web_sys::KeyboardEvent| {
                                            // Retroceso con el campo vacío quita el último chip.
                                            if event.key() == "Backspace"
                                                && query.get_untracked().is_empty()
                                                && !chips.with_untracked(Vec::is_empty)
                                            {
                                                event.prevent_default();
                                                chips.update(|c| { c.pop(); });
                                            }
                                        }
                                    />
                                    <span class="cmdk-count" aria-live="polite">
                                        {move || {
                                            if chip_filter.get().is_some() {
                                                match chip_items.get() {
                                                    None => t("palette.searching"),
                                                    Some(items) => {
                                                        let n = items
                                                            .iter()
                                                            .filter(|s| s.id == CommandId::RevealCommit)
                                                            .count();
                                                        tp("palette.commits_found_one", "palette.commits_found_many", n)
                                                    }
                                                }
                                            } else {
                                                tp("palette.results_one", "palette.results_many", count.get())
                                            }
                                        }}
                                    </span>
                                    <button
                                        class="btn ghost sm cmdk-close"
                                        aria-label=move || t("palette.close")
                                        title=move || t("palette.close_hint")
                                        on:click=move |_| {
                                            restore_focus.set_value(true);
                                            store.palette_open.set(false);
                                        }
                                    >
                                        <Icon name="close" />
                                    </button>
                                </div>
                                <div
                                    id="cmdk-list"
                                    class="cmdk-list"
                                    role="listbox"
                                    aria-label=move || t("palette.available")
                                >
                                    {move || {
                                        if count.get() == 0 {
                                            view! {
                                                <div class="cmdk-empty" role="status">
                                                    <span class="icon"><Icon name="search" /></span>
                                                    <strong>{move || t("palette.empty_title")}</strong>
                                                    <span>
                                                        {move || t("palette.empty_hint")}
                                                    </span>
                                                </div>
                                            }
                                                .into_any()
                                        } else {
                                            rows.get()
                                                .into_iter()
                                                .map(|row| match row {
                                                    Row::Section(section) => {
                                                        view! {
                                                            <div class="cmdk-section" role="presentation">
                                                                {section}
                                                            </div>
                                                        }
                                                            .into_any()
                                                    }
                                                    Row::Command { index, spec } => {
                                                        let selected_now = move || selected.get() == index;
                                                        let spec_click = spec.clone();
                                                        let shortcut = spec
                                                            .shortcut
                                                            .and_then(shortcuts::chord_for);
                                                        let detail = spec.detail.clone();
                                                        view! {
                                                            <button
                                                                id=format!("cmdk-option-{index}")
                                                                class=move || {
                                                                    if selected_now() {
                                                                        "cmdk-item active"
                                                                    } else {
                                                                        "cmdk-item"
                                                                    }
                                                                }
                                                                role="option"
                                                                aria-selected=move || {
                                                                    if selected_now() { "true" } else { "false" }
                                                                }
                                                                on:mouseenter=move |_| {
                                                                    selected.set(index);
                                                                }
                                                                on:click=move |_| run(spec_click.clone())
                                                            >
                                                                <span class="cmdk-icon">
                                                                    <Icon name=icon_for(spec.id) tone=tone_for_command(spec.id) />
                                                                </span>
                                                                <span class="grow ellipsis">{spec.title.clone()}</span>
                                                                {detail
                                                                    .map(|detail| {
                                                                        view! {
                                                                            <span class="cmdk-detail ellipsis">{detail}</span>
                                                                        }
                                                                    })}
                                                                {shortcut
                                                                    .map(|chord| {
                                                                        view! { <Kbd chord=chord class="cmdk-kbd" /> }
                                                                    })}
                                                            </button>
                                                        }
                                                            .into_any()
                                                    }
                                                })
                                                .collect_view()
                                                .into_any()
                                        }
                                    }}
                                </div>
                                <div class="cmdk-footer">
                                    <span>
                                        <Kbd chord="Up" />
                                        <Kbd chord="Down" />
                                        " " {move || t("palette.navigate")}
                                    </span>
                                    <span>
                                        <Kbd chord="Enter" />
                                        " " {move || t("palette.run")}
                                    </span>
                                    <span>
                                        <Kbd chord="Esc" />
                                        " " {move || t("palette.close_keys")}
                                    </span>
                                    <span class="cmdk-footer-hint mono">{move || t("palette.chips_hint")}</span>
                                </div>
                            </div>
                        </div>
                    }
                })
        }}
    }
}
