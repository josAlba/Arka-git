//! Worktrees como sub-pestañas y sus wizards (F-16).

use arka_contract::{
    BranchesDto, CreateWorktree, EnsureWorktreeColors, LockWorktree, PickDirectory, PruneWorktrees,
    RemoveWorktree, SetWorktreeColor, SetWorktreeRepoBase, SystemVolumes, UnlockWorktree,
    VcBranches, VcValidateWorktreeCreate, VcWorktreeDeletePreview, VcWorktreeLocation,
    VcWorktreePrunePreview, VcWorktrees, WorktreeCreateValidationDto, WorktreeDto,
};
use leptos::prelude::*;

use crate::components::highlight::Highlighted;
use crate::components::ui::{Callout, CommandPreview, Dialog, Field, Toggle, Wizard};
use crate::components::worktree_removals::{RemovalProgress, start_removal};
use crate::format::{basename, format_bytes, volume_for_path, worktree_color};
use crate::i18n::{t, tf, tp, tpf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::repo_bars::{active_worktree_index, is_active_worktree};
use crate::sidebar_search::result_key_target;
use crate::store::{Store, TerminalRequest, ToastKind};
use crate::util::{spawn, use_async};
use crate::worktree_labels::{
    branch_label, dirty_badge, dirty_title, lock_action_label, split_folder, switch_name_suffix,
    worktree_matches,
};
use crate::worktree_removal::short_name;

/// F-16.6: selector de color editable y accesible de un worktree.
#[component]
fn WorktreeColorPicker(
    repo: String,
    worktree: WorktreeDto,
    #[prop(into)] on_changed: Callback<()>,
    /// Se llama con la ruta del worktree al guardar un color, antes de recargar la lista.
    #[prop(into)]
    on_picked: Callback<String>,
) -> impl IntoView {
    let store = Store::get();
    let open = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let current = RwSignal::new(worktree.color);
    let path = StoredValue::new(worktree.path);
    let repo = StoredValue::new(repo);

    let select = Callback::new(move |color: u8| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let msg = SetWorktreeColor {
            repo: repo.get_value(),
            path: path.get_value(),
            color,
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    current.try_set(color);
                    open.try_set(false);
                    if let Some(path) = path.try_get_value() {
                        on_picked.try_run(path);
                    }
                    on_changed.try_run(());
                }
                Err(e) => store.report(&e, &t("worktrees.color_failed")),
            }
            busy.try_set(false);
        });
    });

    view! {
        <span class="worktree-color" on:click=move |e| e.stop_propagation()>
            <button
                class="btn ghost sm worktree-color-btn"
                type="button"
                data-worktree-path=path.get_value()
                aria-label=move || t("worktrees.change_color")
                aria-haspopup="listbox"
                aria-expanded=move || if open.get() { "true" } else { "false" }
                title=move || t("worktrees.color")
                disabled=move || busy.get()
                on:click=move |e| {
                    e.stop_propagation();
                    open.update(|o| *o = !*o);
                }
            >
                // D10: muestra cuadrada con flecha, para no confundirla con el punto de color.
                <span
                    class="worktree-color-chip"
                    style=move || format!("background: {}", worktree_color(current.get()))
                    data-worktree-color=move || worktree_color(current.get())
                ></span>
                <span class="caret-icon" aria-hidden="true"><Icon name="chevron-down" /></span>
            </button>
            {move || {
                open.get()
                    .then(|| {
                        view! {
                            <div
                                class="color-backdrop"
                                on:click=move |_| open.set(false)
                            ></div>
                            <div class="color-pop" role="listbox" aria-label=move || t("worktrees.color")>
                                {(0u8..8)
                                    .map(|i| {
                                        let selected = move || current.get() == i;
                                        view! {
                                            <button
                                                type="button"
                                                class=move || {
                                                    if selected() { "color-swatch selected" } else { "color-swatch" }
                                                }
                                                style=format!("background: {}", worktree_color(i))
                                                role="option"
                                                aria-selected=move || if selected() { "true" } else { "false" }
                                                aria-label=format!("Color {}", i + 1)
                                                title=format!("Color {}", i + 1)
                                                on:click=move |e| {
                                                    e.stop_propagation();
                                                    select.run(i);
                                                }
                                            >
                                                {move || {
                                                    selected()
                                                        .then(|| view! { <Icon name="check" /> })
                                                }}
                                            </button>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                        }
                    })
            }}
        </span>
    }
}

#[component]
pub fn WorktreeBar(
    repo: String,
    #[prop(into)] active: Signal<Option<String>>,
    /// #281: rama del worktree activo, que muestra el botón del selector.
    #[prop(into)]
    branch: Signal<String>,
    #[prop(into)] on_select: Callback<String>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    // #281: el selector vive en la barra del repositorio; la lista se abre en un panel.
    let open = RwSignal::new(false);
    // F-16.1: buscador del panel, por rama o carpeta. Se vacía cada vez que se abre.
    let query = RwSignal::new(String::new());
    let search_input = NodeRef::<leptos::html::Input>::new();
    let searching = move || query.with(|q| !q.trim().is_empty());
    let trigger = NodeRef::<leptos::html::Button>::new();
    let close = move |refocus: bool| {
        open.set(false);
        if refocus && let Some(el) = trigger.get_untracked() {
            let _ = el.focus();
        }
    };
    // Al elegir un worktree, el panel se desmonta: el foco vuelve al botón del selector.
    let on_select = Callback::new(move |path: String| {
        close(true);
        on_select.run(path);
    });
    // Tras cerrar un diálogo abierto desde el panel, el foco vuelve al selector (el nodo que lo
    // abrió ya no existe: la lista se recarga).
    let refocus_trigger = move || {
        request_animation_frame(move || {
            if let Some(el) = trigger.try_get_untracked().flatten() {
                let _ = el.focus();
            }
        });
    };
    // F-16.6: al elegir un color, la lista se recarga y desmonta el botón que tenía el foco.
    // Cuando llegan los datos nuevos, el foco vuelve al botón de color de esa misma fila
    // (por su `data-worktree-path`) o, si ya no está, al disparador del selector.
    let color_focus = StoredValue::new(None::<String>);
    let refocus_color = move |path: String| {
        request_animation_frame(move || {
            let button = document()
                .query_selector_all("#worktree-popover .worktree-color-btn")
                .ok()
                .and_then(|nodes| {
                    (0..nodes.length())
                        .filter_map(|i| nodes.item(i))
                        .filter_map(|n| {
                            wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(n).ok()
                        })
                        .find(|el| {
                            el.get_attribute("data-worktree-path").as_deref() == Some(path.as_str())
                        })
                });
            match button {
                Some(el) => {
                    let _ = el.focus();
                }
                None => {
                    if let Some(el) = trigger.try_get_untracked().flatten() {
                        let _ = el.focus();
                    }
                }
            }
        });
    };
    let base = StoredValue::new(repo.clone());
    let state = store.repo(&repo);
    let list = use_async(move || {
        state.tick.track();
        call(VcWorktrees {
            repo: base.get_value(),
        })
    });

    // F-16.6: si algún worktree no tiene color persistido, el command asigna el primero libre.
    // Es idempotente: tras guardar, `color_persisted` pasa a `true` y el efecto se detiene.
    let ensuring = StoredValue::new(false);
    Effect::new(move |_| {
        let missing = list.data.with(|data| {
            data.as_ref()
                .is_some_and(|items| items.iter().any(|w| !w.color_persisted))
        });
        if !missing || ensuring.get_value() {
            return;
        }
        ensuring.set_value(true);
        let repo = base.get_value();
        spawn(async move {
            let result = call(EnsureWorktreeColors { repo }).await;
            ensuring.set_value(false);
            match result {
                Ok(()) => {
                    on_changed.try_run(());
                }
                Err(e) => store.report(&e, &t("worktrees.colors_failed")),
            }
        });
    });

    // Publica el color del worktree activo para el borde superior y la barra de estado.
    Effect::new(move |_| {
        let selected = active.get();
        let color = list.data.with(|data| {
            data.as_ref().and_then(|items| {
                items
                    .iter()
                    .find(|w| match selected.as_deref() {
                        Some(path) => w.path == path,
                        None => w.is_main,
                    })
                    .map(|w| w.color)
            })
        });
        store.set_worktree_color(&base.get_value(), color);
    });

    let create_open = RwSignal::new(false);
    let delete_target = RwSignal::new(None::<WorktreeDto>);
    let lock_target = RwSignal::new(None::<WorktreeDto>);
    let prune_open = RwSignal::new(false);

    // F-53: «Nuevo worktree» desde la paleta abre el mismo wizard que el botón «+ Worktree».
    let create_tick = store.create_worktree_tick(&repo);
    Effect::new(move |_| {
        if create_tick.get() > 0 {
            create_tick.set(0);
            create_open.set(true);
        }
    });

    Effect::new(move |_| {
        list.data.track();
        list.error.track();
        if let Some(path) = color_focus.get_value() {
            color_focus.set_value(None);
            refocus_color(path);
        }
    });

    let main_path = move || {
        list.data.with(|d| {
            d.as_ref()
                .and_then(|v| v.iter().find(|w| w.is_main).map(|w| w.path.clone()))
        })
    };

    let tabs = move || {
        let items = list.data.get().unwrap_or_default();
        items
            .into_iter()
            .filter(|w| query.with(|q| worktree_matches(w.branch.as_deref(), &w.path, q)))
            .map(|w| {
                let path = w.path.clone();
                let (parent, folder) = split_folder(&path);
                let (parent, folder) = (parent.to_string(), folder.to_string());
                let branch = branch_label(w.branch.as_deref());
                let label = branch.clone();
                let is_main = w.is_main;
                let locked = w.is_locked;
                let dirty = w.dirty_count;
                let is_offline = w.is_offline;
                let color = w.color;
                let color_dto = w.clone();
                let dirty_title = dirty_title(dirty);
                let dirty_text = dirty_badge(dirty);
                let select = path.clone();
                let keyboard_select = path.clone();
                let lock_target_dto = w.clone();
                let delete_target_dto = w.clone();
                let tab_title = path.clone();
                let selected_path = path.clone();
                let tab_color = worktree_color(color);
                let terminal_path = path.clone();
                let terminal_select = path.clone();
                let terminal_branch = branch.clone();
                let terminal_title = tf("worktrees.open_terminal", &[("branch", branch.clone())]);
                let selected = Signal::derive(move || {
                    is_active_worktree(active.get().as_deref(), &selected_path, is_main)
                });
                view! {
                    <div
                        class=move || if selected.get() { "worktab active" } else { "worktab" }
                        role="presentation"
                        title=tab_title
                        style=format!("--worktree-color: {tab_color};")
                        data-worktree-color=tab_color.clone()
                    >
                        <button
                            class="worktab-tab"
                            aria-pressed=move || if selected.get() { "true" } else { "false" }
                            tabindex="0"
                            on:click=move |_| on_select.run(select.clone())
                            on:keydown=move |e| {
                                if e.key() == "Enter" || e.key() == " " {
                                    e.prevent_default();
                                    on_select.run(keyboard_select.clone());
                                }
                            }
                        >
                            <span class="worktree-dot" style=format!("background: {tab_color}")></span>
                            <Icon name="branch" />
                            <span class="worktab-location">
                                <strong class="ellipsis">
                                    <Highlighted full=label.clone() label=label query=query />
                                </strong>
                                <span class="worktab-path ellipsis" dir="rtl" aria-hidden="true">
                                    <bdi dir="ltr">{parent}<Highlighted full=folder.clone() label=folder query=query /></bdi>
                                </span>
                            </span>
                            {is_main.then(|| view! { <span class="worktab-main">{move || t("worktrees.main")}</span> })}
                            {is_offline
                                .then(|| {
                                    view! {
                                        <span
                                            class="worktab-offline"
                                            title=move || t("worktrees.missing")
                                        >
                                            <Icon name="warn" />
                                            {move || t("worktrees.offline")}
                                        </span>
                                    }
                                })}
                            {dirty_text
                                .filter(|_| !is_offline)
                                .map(|n| {
                                    view! {
                                        <span class="worktab-dirty" title=dirty_title.clone()>
                                            <span aria-hidden="true">{n}</span>
                                            <span class="sr-only">{dirty_title.clone()}</span>
                                        </span>
                                    }
                                })}
                        </button>
                        <button
                            class="btn ghost sm worktab-terminal"
                            title=terminal_title.clone()
                            aria-label=terminal_title
                            on:click=move |e| {
                                e.stop_propagation();
                                on_select.run(terminal_select.clone());
                                store.request_terminal(
                                    &base.get_value(),
                                    TerminalRequest {
                                        worktree: terminal_path.clone(),
                                        branch: terminal_branch.clone(),
                                        color,
                                    },
                                );
                            }
                        >
                            <span class="terminal-prompt" aria-hidden="true"><Icon name="terminal" /></span>
                        </button>
                        <WorktreeColorPicker
                            repo=base.get_value()
                            worktree=color_dto
                            on_changed=on_changed
                            on_picked=Callback::new(move |path: String| color_focus.set_value(Some(path)))
                        />
                        {is_offline
                            .then(|| {
                                view! {
                                    <span class="actions always">
                                        <button
                                            class="btn ghost sm"
                                            title=move || t("worktrees.retry")
                                            aria-label=move || t("worktrees.retry")
                                            on:click=move |e| {
                                                e.stop_propagation();
                                                list.reload();
                                                on_changed.run(());
                                            }
                                        >
                                            <Icon name="refresh" />
                                        </button>
                                        <button
                                            class="btn ghost sm"
                                            title=move || t("worktrees.prune_hint")
                                            aria-label=move || t("worktrees.prune")
                                            on:click=move |e| {
                                                e.stop_propagation();
                                                close(true);
                                                prune_open.set(true);
                                            }
                                        >
                                            <Icon name="close" />
                                        </button>
                                    </span>
                                }
                            })}
                        {(!is_main && !is_offline)
                            .then(|| {
                                view! {
                                    <span class="actions">
                                        <button
                                            class="btn ghost sm"
                                            title=move || lock_action_label(locked)
                                            aria-label=move || lock_action_label(locked)
                                            on:click=move |e| {
                                                e.stop_propagation();
                                                close(true);
                                                lock_target.set(Some(lock_target_dto.clone()));
                                            }
                                        >
                                            <Icon name="lock" />
                                        </button>
                                        <button
                                            class="btn ghost sm"
                                            title=move || t("worktrees.delete")
                                            aria-label=move || t("worktrees.delete")
                                            on:click=move |e| {
                                                e.stop_propagation();
                                                close(true);
                                                delete_target.set(Some(delete_target_dto.clone()));
                                            }
                                        >
                                            <Icon name="trash" />
                                        </button>
                                    </span>
                                }
                            })}
                    </div>
                }
            })
            .collect_view()
    };

    let empty = move || {
        (!list.loading.get() && list.data.with(|d| d.as_ref().is_some_and(Vec::is_empty))).then(
            || view! { <span class="muted worktabs-empty">{move || t("worktrees.none")}</span> },
        )
    };

    // Color y número de worktrees para el botón del selector.
    let active_color = move || {
        list.data.with(|data| {
            let items = data.as_ref()?;
            let pairs: Vec<(&str, bool)> =
                items.iter().map(|w| (w.path.as_str(), w.is_main)).collect();
            active_worktree_index(active.get().as_deref(), &pairs)
                .map(|i| worktree_color(items[i].color))
        })
    };
    let count = move || list.data.with(|d| d.as_ref().map_or(0, Vec::len));
    let matching = move || {
        list.data.with(|d| {
            d.as_ref().map_or(0, |items| {
                query.with(|q| {
                    items
                        .iter()
                        .filter(|w| worktree_matches(w.branch.as_deref(), &w.path, q))
                        .count()
                })
            })
        })
    };
    let clear_search = move || {
        query.set(String::new());
        if let Some(el) = search_input.get_untracked() {
            let _ = el.focus();
        }
    };
    let open_popover = move || {
        query.set(String::new());
        open.set(true);
        request_animation_frame(move || {
            // Con varios worktrees se empieza a escribir directamente en el buscador.
            if let Some(el) = search_input.try_get_untracked().flatten() {
                let _ = el.focus();
                return;
            }
            let target = document()
                .query_selector("#worktree-popover .worktab.active .worktab-tab")
                .ok()
                .flatten()
                .or_else(|| {
                    document()
                        .query_selector("#worktree-popover button")
                        .ok()
                        .flatten()
                });
            if let Some(el) = target
                .and_then(|el| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(el).ok())
            {
                let _ = el.focus();
            }
        });
    };
    let on_popover_keydown = move |e: leptos::ev::KeyboardEvent| {
        if e.is_composing() {
            return;
        }
        let key = e.key();
        if key == "Escape" {
            e.prevent_default();
            e.stop_propagation();
            // El primer Escape limpia la búsqueda; el siguiente cierra el panel.
            if query.with_untracked(|q| !q.is_empty()) {
                clear_search();
            } else {
                close(true);
            }
            return;
        }
        // Flechas y Enter solo desde el buscador o desde una fila, no desde sus acciones.
        let Some(target) = e
            .target()
            .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(t).ok())
        else {
            return;
        };
        let from_input = target.class_list().contains("sidebar-search-input");
        if !from_input && !target.class_list().contains("worktab-tab") {
            return;
        }
        let rows: Vec<web_sys::HtmlElement> = document()
            .query_selector_all("#worktree-popover .worktab-tab")
            .ok()
            .map(|nodes| {
                (0..nodes.length())
                    .filter_map(|i| nodes.item(i))
                    .filter_map(|n| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(n).ok())
                    .collect()
            })
            .unwrap_or_default();
        if from_input && key == "Enter" {
            e.prevent_default();
            // Enter elige el primer resultado, solo si se ha buscado algo.
            if query.with_untracked(|q| !q.trim().is_empty())
                && let Some(first) = rows.first()
            {
                first.click();
            }
            return;
        }
        let current = rows.iter().position(|r| r.is_same_node(Some(&target)));
        if let Some(next) = result_key_target(&key, current, rows.len()) {
            e.prevent_default();
            let _ = rows[next].focus();
        }
    };

    view! {
        <div class="worktree-switch-wrap" class:open=move || open.get()>
            <button
                type="button"
                class="worktree-switch"
                node_ref=trigger
                aria-haspopup="dialog"
                aria-expanded=move || open.get().to_string()
                aria-controls="worktree-popover"
                title=move || t("worktrees.switch_title")
                on:click=move |_| if open.get_untracked() { close(false) } else { open_popover() }
                on:keydown=move |e: leptos::ev::KeyboardEvent| {
                    if e.key() == "ArrowDown" && !open.get_untracked() {
                        e.prevent_default();
                        open_popover();
                    }
                }
            >
                <span
                    class="worktree-dot"
                    style=move || active_color().map(|c| format!("background: {c}")).unwrap_or_default()
                ></span>
                // D10: icono de worktrees (el de la barra lateral), no de rama.
                <Icon name="layers" />
                <span class="ellipsis worktree-switch-branch" title=move || t("repo.branch_current")>
                    {move || branch.get()}
                </span>
                // El nombre accesible empieza por el texto visible (la rama) y sigue con este texto oculto.
                <span class="sr-only">{move || switch_name_suffix(count())}</span>
                {move || {
                    let n = count();
                    (n > 1).then(|| view! { <span class="worktree-switch-count" aria-hidden="true">{n}</span> })
                }}
                <span class="caret-icon" aria-hidden="true"><Icon name="chevron-down" /></span>
            </button>
            <Show when=move || open.get()>
                <div
                    class="worktree-popover-backdrop"
                    on:click=move |_| close(false)
                    on:contextmenu=move |e: web_sys::MouseEvent| {
                        e.prevent_default();
                        close(false);
                    }
                ></div>
                <div
                    class="worktabs worktree-popover"
                    id="worktree-popover"
                    role="dialog"
                    aria-label=move || t("worktrees.group")
                    on:keydown=on_popover_keydown
                >
                    <div class="worktabs-heading">
                        <Icon name="layers" />
                        {move || t("worktrees.group")}
                        <span class="worktree-switch-count">{count}</span>
                    </div>
                    <Show when=move || { count() > 1 }>
                        <div class="sidebar-search worktabs-search">
                            <span class="sidebar-search-icon" aria-hidden="true"><Icon name="search" /></span>
                            <input
                                type="search"
                                role="searchbox"
                                class="sidebar-search-input"
                                node_ref=search_input
                                placeholder=move || t("worktrees.search_placeholder")
                                aria-label=move || t("worktrees.search_label")
                                aria-describedby="worktree-search-status"
                                autocomplete="off"
                                spellcheck="false"
                                prop:value=move || query.get()
                                on:input=move |e| query.set(event_target_value(&e))
                            />
                            <Show when=searching>
                                <button
                                    type="button"
                                    class="sidebar-search-clear"
                                    aria-label=move || t("sidebar.search_clear")
                                    title=move || t("sidebar.search_clear")
                                    on:click=move |_| clear_search()
                                >
                                    <Icon name="close" />
                                </button>
                            </Show>
                        </div>
                    </Show>
                    <p id="worktree-search-status" class="sr-only" role="status" aria-live="polite">
                        {move || {
                            if searching() {
                                tpf("sidebar.search_results_one", "sidebar.search_results_other", matching(), &[])
                            } else {
                                String::new()
                            }
                        }}
                    </p>
                    <div class="worktabs-list" role="group" aria-label=move || t("worktrees.group")>
                        {tabs}
                    </div>
                    <Show when=move || { searching() && matching() == 0 }>
                        <div class="side-empty worktabs-search-empty">
                            {move || tf("sidebar.search_none", &[("query", query.get().trim().to_string())])}
                        </div>
                    </Show>
                    {empty()}
                    <div class="worktabs-actions">
                        <button
                            class="btn ghost sm worktabs-action"
                            title=move || t("worktrees.create")
                            on:click=move |_| {
                                close(true);
                                create_open.set(true);
                            }
                        >
                            <Icon name="plus" />
                            {move || t("worktrees.new_short")}
                        </button>
                        <button
                            class="btn ghost sm worktabs-action"
                            title=move || t("worktrees.prune")
                            on:click=move |_| {
                                close(true);
                                prune_open.set(true);
                            }
                        >
                            {move || t("worktrees.clean_orphans")}
                        </button>
                    </div>
                </div>
            </Show>
        </div>
        {move || {
            create_open
                .get()
                .then(|| {
                    view! {
                        <CreateWorktreeWizard
                            repo=base.get_value()
                            on_close=move |()| {
                                create_open.set(false);
                                refocus_trigger();
                            }
                            on_done=move |path| {
                                on_select.run(path);
                                on_changed.run(());
                            }
                        />
                    }
                })
        }}
        {move || {
            delete_target
                .get()
                .map(|w| {
                    view! {
                        <DeleteWorktreeWizard
                            repo=base.get_value()
                            worktree=w
                            on_close=move |()| {
                                delete_target.set(None);
                                refocus_trigger();
                            }
                            on_done=move |path: String| {
                                if active.get_untracked().as_deref() == Some(path.as_str())
                                    && let Some(main) = main_path()
                                {
                                    on_select.run(main);
                                }
                                on_changed.run(());
                                refocus_trigger();
                            }
                        />
                    }
                })
        }}
        {move || {
            lock_target
                .get()
                .map(|w| {
                    view! {
                        <LockWorktreeDialog
                            repo=base.get_value()
                            worktree=w
                            on_close=move |()| {
                                lock_target.set(None);
                                refocus_trigger();
                            }
                            on_done=move |()| {
                                on_changed.run(());
                                refocus_trigger();
                            }
                        />
                    }
                })
        }}
        {move || {
            prune_open
                .get()
                .then(|| {
                    view! {
                        <PruneWorktreesDialog
                            repo=base.get_value()
                            on_close=move |()| {
                                prune_open.set(false);
                                refocus_trigger();
                            }
                            on_done=move |()| {
                                on_changed.run(());
                                refocus_trigger();
                            }
                        />
                    }
                })
        }}
    }
}

fn command_for(branch: &str, from: &str, path: &str, create_branch: bool) -> String {
    let branch = branch.trim();
    let path = path.trim();
    let reference = if create_branch { from.trim() } else { branch };
    let path = if path.is_empty() {
        "<ruta>".to_string()
    } else {
        path.to_string()
    };
    let reference = if reference.is_empty() {
        "<ref>".to_string()
    } else {
        reference.to_string()
    };
    if create_branch {
        format!("git worktree add -b {branch} {path} {reference}")
    } else {
        format!("git worktree add {path} {reference}")
    }
}

#[component]
fn CreateWorktreeWizard(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<String>,
) -> impl IntoView {
    let store = Store::get();
    let base = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let create_new = RwSignal::new(true);
    let branch = RwSignal::new(String::new());
    let from = RwSignal::new(String::new());
    let path = RwSignal::new(String::new());
    let path_touched = RwSignal::new(false);
    let base_dir = RwSignal::new(String::new());
    let remember_base = RwSignal::new(false);
    let validation = RwSignal::new(None::<WorktreeCreateValidationDto>);
    let busy = RwSignal::new(false);

    let branches = use_async(move || {
        call(VcBranches {
            repo: base.get_value(),
        })
    });
    let location = use_async(move || {
        call(VcWorktreeLocation {
            repo: base.get_value(),
        })
    });
    let volumes = use_async(|| call(SystemVolumes));

    // Rama de partida por defecto: la actual del worktree principal.
    Effect::new(move |_| {
        if from.get_untracked().is_empty()
            && let Some(current) = branches.data.with(|d| {
                d.as_ref()
                    .and_then(|b| b.local.iter().find(|b| b.is_current))
                    .map(|b| b.short_name.clone())
            })
        {
            from.set(current);
        }
    });

    // F-16.7: la base efectiva (global → override del repo → padre) llega del backend.
    Effect::new(move |_| {
        if let Some(location) = location.data.get()
            && base_dir.get_untracked().is_empty()
        {
            base_dir.set(location.effective_base);
            remember_base.set(location.repo_base.is_some());
        }
    });

    Effect::new(move |_| {
        let b = branch.get();
        let p = path.get();
        let n = create_new.get();
        let f = from.get();
        let chosen_base = base_dir.get();
        if b.trim().is_empty() {
            validation.set(None);
            return;
        }
        let repo = base.get_value();
        spawn(async move {
            if let Ok(v) = call(VcValidateWorktreeCreate {
                repo,
                branch: b,
                from: n.then_some(f),
                path: p,
                create_branch: n,
                base: Some(chosen_base).filter(|b| !b.trim().is_empty()),
            })
            .await
            {
                if path_touched.try_get_untracked() == Some(false)
                    && !v.suggested_path.is_empty()
                    && path
                        .try_get_untracked()
                        .is_some_and(|p| p != v.suggested_path)
                {
                    path.set(v.suggested_path.clone());
                }
                validation.try_set(Some(v));
            }
        });
    });

    let branch_ok = move || validation.with(|v| v.as_ref().is_some_and(|v| v.branch_valid));
    let path_ok = move || validation.with(|v| v.as_ref().is_some_and(|v| v.path_valid));
    let branch_error = Signal::derive(move || {
        validation.with(|v| v.as_ref().and_then(|v| v.branch_error.clone()))
    });
    let path_error =
        Signal::derive(move || validation.with(|v| v.as_ref().and_then(|v| v.path_error.clone())));
    let in_use = Signal::derive(move || {
        validation.with(|v| v.as_ref().and_then(|v| v.branch_in_use_path.clone()))
    });
    let suggested = Signal::derive(move || {
        validation.with(|v| {
            v.as_ref()
                .map(|v| v.suggested_path.clone())
                .unwrap_or_default()
        })
    });

    // Al cambiar la base se recalcula la ruta sugerida (salvo que el usuario la haya fijado).
    let set_base = move |value: String| {
        base_dir.set(value);
        path_touched.set(false);
    };

    let pick_base = move |_| {
        spawn(async move {
            if let Ok(Some(parent)) = call(PickDirectory {
                title: Some(t("worktrees.base_folder")),
            })
            .await
            {
                set_base(parent);
            }
        });
    };

    let selected_volume = Signal::derive(move || {
        volumes.data.with(|data| {
            data.as_ref()
                .and_then(|list| volume_for_path(list, &base_dir.get()).cloned())
        })
    });

    let create = move || {
        busy.set(true);
        let repo = base.get_value();
        let base = base_dir.get_untracked().trim().to_string();
        let remember = remember_base.get_untracked() && !base.is_empty();
        let repo_base = location
            .data
            .with_untracked(|data| data.as_ref().and_then(|data| data.repo_base.clone()));
        let override_to_save = remember.then_some(base);
        let msg = CreateWorktree {
            repo: repo.clone(),
            branch: branch.get_untracked().trim().to_string(),
            from: create_new
                .get_untracked()
                .then(|| from.get_untracked().trim().to_string()),
            path: path.get_untracked().trim().to_string(),
            create_branch: create_new.get_untracked(),
        };
        let created = msg.path.clone();
        let branch_name = msg.branch.clone();
        spawn(async move {
            if override_to_save != repo_base
                && let Err(e) = call(SetWorktreeRepoBase {
                    repo: repo.clone(),
                    base_dir: override_to_save,
                })
                .await
            {
                store.report(&e, &t("worktrees.remember_failed"));
                busy.try_set(false);
                return;
            }
            match call(msg).await {
                Ok(()) => {
                    store.success(
                        tf("worktrees.created", &[("name", branch_name.clone())]),
                        Some(created.clone()),
                    );
                    on_done.try_run(created);
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("worktrees.create_failed")),
            }
            busy.try_set(false);
        });
    };

    let step0 = move || {
        view! {
            <div class="col">
                <div class="row" role="radiogroup" aria-label=move || t("worktrees.branch_type")>
                    <label class="toggle">
                        <input
                            type="radio"
                            name="wt-branch-mode"
                            prop:checked=move || !create_new.get()
                            on:change=move |_| create_new.set(false)
                        />
                        {move || t("worktrees.existing_branch")}
                    </label>
                    <label class="toggle">
                        <input
                            type="radio"
                            name="wt-branch-mode"
                            prop:checked=move || create_new.get()
                            on:change=move |_| create_new.set(true)
                        />
                        {move || t("worktrees.new_branch_exists")}
                    </label>
                </div>
                {move || {
                    if create_new.get() {
                        view! {
                            <Field
                                label=move || t("worktrees.branch_new_name")
                                error=branch_error
                                help=move || t("worktrees.branch_name_help")
                            >
                                <input
                                    class=move || if branch_error.get().is_some() { "input invalid" } else { "input" }
                                    prop:value=move || branch.get()
                                    on:input=move |e| branch.set(event_target_value(&e))
                                    placeholder="feature/login"
                                    autofocus
                                />
                            </Field>
                            <Field label=move || t("worktrees.from") help=move || t("worktrees.from_help")>
                                <select
                                    class="input"
                                    prop:value=move || from.get()
                                    on:change=move |e| from.set(event_target_value(&e))
                                >
                                    {move || local_branches(branches.data.get(), from.get())}
                                </select>
                            </Field>
                        }
                            .into_any()
                    } else {
                        view! {
                            <Field
                                label=move || t("worktrees.existing_branch")
                                error=branch_error
                                help=move || t("worktrees.existing_help")
                            >
                                <select
                                    class="input"
                                    prop:value=move || branch.get()
                                    on:change=move |e| branch.set(event_target_value(&e))
                                >
                                    <option value="">{move || t("worktrees.choose_branch")}</option>
                                    {move || local_branches(branches.data.get(), branch.get())}
                                </select>
                            </Field>
                        }
                            .into_any()
                    }
                }}
                {move || {
                    in_use
                        .get()
                        .map(|target| {
                            view! {
                                <Callout kind="warn">
                                    <div>
                                        {move || t("worktrees.branch_in_use")} <span class="mono">{target.clone()}</span>
                                    </div>
                                    <button
                                        class="btn sm"
                                        on:click=move |_| {
                                            on_done.run(target.clone());
                                            on_close.run(());
                                        }
                                    >
                                        {move || t("worktrees.go_to")}
                                    </button>
                                </Callout>
                            }
                        })
                }}
                <CommandPreview>
                    {move || {
                        command_for(
                            &branch.get(),
                            &from.get(),
                            &path.get(),
                            create_new.get(),
                        )
                    }}
                </CommandPreview>
            </div>
        }
    };

    let step1 = move || {
        view! {
            <div class="col">
                <Field
                    label=move || t("worktrees.base_folder")
                    help=move || t("worktrees.base_folder_help")
                >
                    <div class="row">
                        <input
                            class="input mono"
                            aria-label=move || t("worktrees.base_folder")
                            prop:value=move || base_dir.get()
                            on:input=move |e| set_base(event_target_value(&e))
                            placeholder="/Volumes/Externo"
                        />
                        <button class="btn" on:click=pick_base>
                            {move || t("worktrees.choose_folder")}
                        </button>
                    </div>
                </Field>
                <Toggle
                    checked=remember_base
                    on_change=move |v| remember_base.set(v)
                    label=move || t("worktrees.remember_base")
                />
                <div class="col" style="gap: 6px">
                    <span class="muted">{move || t("worktrees.volumes_free")}</span>
                    <div class="volume-list" role="group" aria-label=move || t("worktrees.volumes")>
                        {move || {
                            volumes
                                .data
                                .get()
                                .unwrap_or_default()
                                .into_iter()
                                .map(|volume| {
                                    let mount = volume.mount_point.clone();
                                    let class_mount = mount.clone();
                                    let aria_mount = mount.clone();
                                    let click_mount = mount.clone();
                                    let label_mount = mount.clone();
                                    let name = volume.name.clone();
                                    let title = tf("worktrees.use_volume", &[("name", name.clone())]);
                                    let low = volume.is_low_space;
                                    view! {
                                        <button
                                            type="button"
                                            class=move || {
                                                let selected = base_dir.get().trim() == class_mount.trim();
                                                let base = if selected { "volume-item selected" } else { "volume-item" };
                                                if low { format!("{base} low") } else { base.to_string() }
                                            }
                                            aria-pressed=move || {
                                                if base_dir.get().trim() == aria_mount.trim() { "true" } else { "false" }
                                            }
                                            title=title
                                            on:click=move |_| set_base(click_mount.clone())
                                        >
                                            <Icon name="computer" />
                                            <span class="grow volume-label">
                                                <strong>{name.clone()}</strong>
                                                <span class="muted mono">{label_mount}</span>
                                            </span>
                                            <span class=move || if low { "badge low" } else { "badge" }>
                                                {format_bytes(volume.available_bytes)} " " {move || t("worktrees.free")}
                                            </span>
                                        </button>
                                    }
                                })
                                .collect_view()
                        }}
                    </div>
                    {move || {
                        (volumes.loading.get() && volumes.data.with(Option::is_none))
                            .then(|| view! { <span class="muted">{move || t("worktrees.searching_volumes")}</span> })
                    }}
                    {move || {
                        volumes
                            .data
                            .with(|data| data.as_ref().is_some_and(Vec::is_empty))
                            .then(|| {
                                view! {
                                    <span class="muted">
                                        {move || t("worktrees.no_volumes")}
                                    </span>
                                }
                            })
                    }}
                </div>
                {move || {
                    selected_volume
                        .get()
                        .filter(|volume| volume.is_low_space)
                        .map(|volume| {
                            view! {
                                <Callout kind="warn">
                                    {move || t("worktrees.low_space_prefix")} <strong>{format_bytes(volume.available_bytes)}</strong>
                                    {move || t("worktrees.low_space_mid")} <strong>{volume.name}</strong>
                                    {move || t("worktrees.low_space_suffix")}
                                </Callout>
                            }
                        })
                }}
                <Field
                    label=move || t("worktrees.path_label")
                    error=path_error
                    help=move || t("worktrees.path_help")
                >
                    <input
                        class="input mono"
                        prop:value=move || path.get()
                        on:input=move |e| {
                            path_touched.set(true);
                            path.set(event_target_value(&e));
                        }
                        placeholder=move || t("worktrees.path_placeholder")
                    />
                </Field>
                <div class="row">
                    <button
                        class="btn ghost sm"
                        on:click=move |_| {
                            path_touched.set(false);
                            let s = suggested.get_untracked();
                            if !s.is_empty() {
                                path.set(s);
                            }
                        }
                    >
                        {move || t("worktrees.use_suggested")}
                    </button>
                </div>
                <Callout kind="info">
                    {move || t("worktrees.suggested")} <span class="mono">{move || suggested.get()}</span>
                </Callout>
                <CommandPreview>
                    {move || {
                        command_for(
                            &branch.get(),
                            &from.get(),
                            &path.get(),
                            create_new.get(),
                        )
                    }}
                </CommandPreview>
            </div>
        }
    };

    let step2 = move || {
        view! {
            <ul class="summary-list">
                <li>
                    {move || if create_new.get() { t("worktrees.summary_new") } else { t("worktrees.summary_existing") }}
                    <strong class="mono">{move || branch.get()}</strong>
                    {move || {
                        create_new
                            .get()
                            .then(|| tf("worktrees.summary_from", &[("from", from.get())]))
                    }}
                </li>
                <li>{move || t("worktrees.summary_folder")} <span class="mono">{move || path.get()}</span></li>
                <li>
                    {move || t("worktrees.summary_base")} <span class="mono">{move || base_dir.get()}</span>
                    {move || {
                        remember_base
                            .get()
                            .then_some(t("worktrees.summary_remembered"))
                    }}
                </li>
                <li>{move || t("worktrees.summary_new_tab")}</li>
            </ul>
            <CommandPreview>
                {move || {
                    command_for(
                        &branch.get(),
                        &from.get(),
                        &path.get(),
                        create_new.get(),
                    )
                }}
            </CommandPreview>
        }
    };

    let body = move || match step.get() {
        0 => step0().into_any(),
        1 => step1().into_any(),
        _ => step2().into_any(),
    };

    view! {
        <Wizard
            title=move || t("worktrees.create_title")
            steps=vec![ts("worktrees.step_branch"), ts("worktrees.step_folder"), ts("worktrees.step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| {
                match step.get_untracked() {
                    0 => step.set(1),
                    1 => step.set(2),
                    _ => create(),
                }
            }
            next_disabled=Signal::derive(move || match step.get() {
                0 => !branch_ok(),
                1 => !path_ok(),
                _ => !branch_ok() || !path_ok(),
            })
            next_label=Signal::derive(move || {
                (step.get() == 2).then(|| t("worktrees.create_button"))
            })
            busy=busy
        >
            {body}
        </Wizard>
    }
}

fn local_branches(branches: Option<BranchesDto>, selected: String) -> impl IntoView {
    let list = branches.map(|b| b.local).unwrap_or_default();
    list.into_iter()
        .map(|b| {
            let name = b.short_name.clone();
            let label = if b.is_current {
                format!("{}{}", b.short_name, t("worktrees.current_suffix"))
            } else {
                b.short_name
            };
            let is_selected = name == selected;
            view! {
                <option value=name.clone() selected=is_selected>
                    {label}
                </option>
            }
        })
        .collect_view()
}

fn worktree_title(w: &WorktreeDto) -> String {
    w.branch
        .clone()
        .unwrap_or_else(|| basename(&w.path).to_string())
}

#[component]
fn DeleteWorktreeWizard(
    repo: String,
    worktree: WorktreeDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<String>,
) -> impl IntoView {
    let store = Store::get();
    let base = StoredValue::new(repo);
    let target = StoredValue::new(worktree);
    let step = RwSignal::new(0usize);
    let force = RwSignal::new(false);
    let delete_branch = RwSignal::new(false);
    let typed = RwSignal::new(String::new());
    // #400: el borrado vive en el Store; el wizard solo lo sigue (y puede soltarlo).
    let current = RwSignal::new(None::<u64>);
    let busy = Signal::derive(move || {
        current.get().is_some_and(|id| {
            store
                .worktree_removals
                .with(|r| r.get(id).is_some_and(|x| x.is_running()))
        })
    });
    let already_removing = Signal::derive(move || {
        current.get().is_none()
            && store
                .worktree_removals
                .with(|r| target.with_value(|w| r.is_removing(&w.path)))
    });
    on_cleanup(move || {
        if let Some(id) = current.try_get_untracked().flatten() {
            store.worktree_removals.try_update(|r| r.detach(id));
        }
    });

    let path = target.with_value(|w| w.path.clone());
    let path_sv = StoredValue::new(path.clone());
    let terminals = store.terminals(&base.get_value());
    let live_terminals = move || {
        terminals.with(|list| {
            list.iter()
                .filter(|t| t.worktree == path_sv.get_value() && t.alive)
                .count()
        })
    };
    let preview_path = path.clone();
    let preview = use_async(move || {
        call(VcWorktreeDeletePreview {
            repo: base.get_value(),
            path: preview_path.clone(),
        })
    });

    let dirty = move || {
        preview
            .data
            .with(|p| p.as_ref().map_or(0, |p| p.dirty_files.len()))
    };
    let branch = move || {
        preview
            .data
            .with(|p| p.as_ref().and_then(|p| p.branch.clone()))
            .or_else(|| target.with_value(|w| w.branch.clone()))
    };
    let confirm_name = move || {
        branch().unwrap_or_else(|| basename(&target.with_value(|w| w.path.clone())).to_string())
    };
    let merged = move || {
        preview
            .data
            .with(|p| p.as_ref().is_some_and(|p| p.branch_merged))
    };
    // F-16.3: si `git status` no se pudo leer, el backend exige forzar aunque no haya cambios.
    let status_unknown = move || {
        preview
            .data
            .with(|p| p.as_ref().is_some_and(|p| p.status_unknown))
    };
    let force_required = move || dirty() > 0 || status_unknown();

    let remove = move || {
        let msg = RemoveWorktree {
            repo: base.get_value(),
            path: path_sv.get_value(),
            force: force_required() && force.get_untracked(),
            delete_branch: delete_branch.get_untracked() && merged(),
        };
        let name = short_name(&base.get_value(), &path_sv.get_value(), branch().as_deref());
        if let Some(id) = start_removal(store, msg, name) {
            current.set(Some(id));
        }
    };
    // Con el wizard abierto, el final se avisa aquí (en segundo plano lo hace el footer).
    Effect::new(move |_| {
        let Some(id) = current.get() else { return };
        let Some(entry) = store.worktree_removals.with(|r| r.get(id).cloned()) else {
            return;
        };
        if entry.is_running() || entry.background {
            return;
        }
        current.set(None);
        store.worktree_removals.update(|r| r.dismiss(id));
        match entry.error() {
            None => {
                store.success(t("worktrees.deleted"), Some(entry.path.clone()));
                on_done.run(entry.path);
                on_close.run(());
            }
            Some(msg) => store.toast(
                ToastKind::Error,
                t("worktrees.delete_failed"),
                Some(msg.to_string()),
            ),
        }
    });
    let background = Callback::new(move |()| {
        if let Some(id) = current.get_untracked() {
            store.worktree_removals.update(|r| r.detach(id));
            current.set(None);
        }
        on_close.run(());
    });

    let step0 = Callback::new(move |()| {
        view! {
            <ul class="summary-list">
                <li>{move || t("worktrees.summary_folder")} <span class="mono">{path_sv.get_value()}</span></li>
                <li>
                    {move || t("worktrees.step_branch")} ":"
                    <strong class="mono">
                        {move || branch().unwrap_or_else(|| t("repo.branch_detached"))}
                    </strong>
                </li>
            </ul>
            {move || {
                (live_terminals() > 0)
                    .then(|| {
                        let n = live_terminals();
                        view! {
                            <Callout kind="warn">
                                {move || t("worktrees.delete_terminal_prefix")} <strong>{n}</strong>
                                {move || tp("worktrees.delete_terminal_suffix_one", "worktrees.delete_terminal_suffix_many", n)}
                            </Callout>
                        }
                    })
            }}
            {move || {
                preview
                    .error
                    .get()
                    .map(|e| {
                        view! {
                            <Callout kind="danger">{e.message}</Callout>
                        }
                    })
            }}
            {(dirty() > 0)
                .then(|| {
                    let files = preview
                        .data
                        .with(|p| p.as_ref().map(|p| p.dirty_files.clone()).unwrap_or_default());
                    let shown = files.iter().take(12).cloned().collect::<Vec<_>>();
                    let hidden = files.len().saturating_sub(shown.len());
                    view! {
                        <Callout kind="warn">
                            <div>
                                {move || t("worktrees.delete_dirty_prefix")} <strong>{files.len()}</strong>
                                {move || t("worktrees.delete_dirty_suffix")}
                            </div>
                            <ul class="summary-list">
                                {shown
                                    .into_iter()
                                    .map(|f| view! { <li class="mono">{f.path}</li> })
                                    .collect_view()}
                                {(hidden > 0).then(|| view! { <li>{tf("worktrees.delete_more", &[("n", hidden.to_string())])}</li> })}
                            </ul>
                        </Callout>
                    }
                })}
            {status_unknown()
                .then(|| {
                    view! {
                        <Callout kind="warn">{move || t("worktrees.delete_status_unknown")}</Callout>
                    }
                })}
            {force_required()
                .then(|| {
                    view! {
                        <Toggle
                            checked=force
                            on_change=move |v| force.set(v)
                            label=move || t("worktrees.delete_force")
                        />
                    }
                })}
            {move || {
                (force_required() && !force.get())
                    .then(|| {
                        view! {
                            <Callout kind="warn">
                                {move || t("worktrees.delete_force_hint")}
                            </Callout>
                        }
                    })
            }}
            {move || {
                merged()
                    .then(|| {
                        view! {
                            <Toggle
                                checked=delete_branch
                                on_change=move |v| delete_branch.set(v)
                                label=tf("worktrees.delete_branch", &[("branch", branch().unwrap_or_default())])
                            />
                        }
                    })
            }}
            <CommandPreview>
                {move || {
                    let path = path_sv.get_value();
                    let mut cmd = if force.get() {
                        format!("git worktree remove --force {path}")
                    } else {
                        format!("git worktree remove {path}")
                    };
                    if delete_branch.get() && merged() {
                        cmd.push_str(&format!(
                            "\ngit branch -d {}",
                            branch().unwrap_or_default()
                        ));
                    }
                    cmd
                }}
            </CommandPreview>
        }
        .into_any()
    });

    let step1 = Callback::new(move |()| {
        view! {
            {(live_terminals() > 0)
                .then(|| {
                    let n = live_terminals();
                    view! {
                        <Callout kind="warn">
                            {move || tp("worktrees.delete_terminals_prefix_one", "worktrees.delete_terminals_prefix_many", n)} <strong>{n}</strong>
                            {move || tp("worktrees.delete_terminals_suffix_one", "worktrees.delete_terminals_suffix_many", n)}
                        </Callout>
                    }
                })}
            {force_required()
                .then(|| {
                    view! {
                        <Callout kind="danger">
                            {move || t("worktrees.delete_force_warning")}
                        </Callout>
                    }
                })}
            {(force_required() && force.get())
                .then(|| {
                    view! {
                        <Field label=move || tf("worktrees.delete_confirm", &[("name", confirm_name())])>
                            <input
                                class="input mono"
                                prop:value=move || typed.get()
                                on:input=move |e| typed.set(event_target_value(&e))
                                autofocus
                            />
                        </Field>
                    }
                })}
            {move || {
                already_removing
                    .get()
                    .then(|| view! { <Callout kind="info">{move || t("worktrees.removal_running")}</Callout> })
            }}
            {move || current.get().map(|id| view! { <RemovalProgress id=id /> })}
            <CommandPreview>
                {move || {
                    let path = path_sv.get_value();
                    let mut cmd = if force.get() {
                        format!("git worktree remove --force {path}")
                    } else {
                        format!("git worktree remove {path}")
                    };
                    if delete_branch.get() && merged() {
                        cmd.push_str(&format!(
                            "\ngit branch -d {}",
                            branch().unwrap_or_default()
                        ));
                    }
                    cmd
                }}
            </CommandPreview>
        }
        .into_any()
    });

    let body = move || {
        if step.get() == 0 {
            step0.run(())
        } else {
            step1.run(())
        }
    };

    view! {
        <Wizard
            title=move || tf("worktrees.delete_title_full", &[("name", target.with_value(worktree_title))])
            steps=vec!["Revisar", "Confirmar"]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 { step.set(1) } else { remove() }
            }
            next_danger=Signal::derive(move || step.get() == 1)
            next_label=Signal::derive(move || {
                (step.get() == 1).then(|| t("worktrees.delete"))
            })
            next_disabled=Signal::derive(move || {
                if step.get() == 0 {
                    preview.data.with(Option::is_none) || (dirty() > 0 && !force.get())
                } else {
                    already_removing.get()
                        || (force_required() && (!force.get() || typed.get() != confirm_name()))
                }
            })
            busy=busy
            on_background=background
        >
            {body}
        </Wizard>
    }
}

#[component]
fn LockWorktreeDialog(
    repo: String,
    worktree: WorktreeDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let base = StoredValue::new(repo);
    let target = StoredValue::new(worktree);
    let locked = target.with_value(|w| w.is_locked);
    let reason = RwSignal::new(target.with_value(|w| w.lock_reason.clone().unwrap_or_default()));
    let busy = RwSignal::new(false);

    let run = move || {
        busy.set(true);
        let path = target.with_value(|w| w.path.clone());
        let repo = base.get_value();
        spawn(async move {
            let result = if locked {
                call(UnlockWorktree {
                    repo,
                    path: path.clone(),
                })
                .await
            } else {
                call(LockWorktree {
                    repo,
                    path: path.clone(),
                    reason: reason.try_get_untracked().filter(|r| !r.trim().is_empty()),
                })
                .await
            };
            match result {
                Ok(()) => {
                    store.success(
                        if locked {
                            t("worktrees.unlocked")
                        } else {
                            t("worktrees.blocked")
                        },
                        Some(path),
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("worktrees.lock_failed")),
            }
            busy.try_set(false);
        });
    };

    let command = move || {
        let path = target.with_value(|w| w.path.clone());
        if locked {
            format!("git worktree unlock {path}")
        } else {
            let r = reason.get();
            if r.trim().is_empty() {
                format!("git worktree lock {path}")
            } else {
                format!("git worktree lock --reason \"{}\" {path}", r.trim())
            }
        }
    };

    let body = move || {
        if locked {
            view! {
                <Callout kind="info">
                    {move || t("worktrees.locked")}
                    {target
                        .with_value(|w| w.lock_reason.clone())
                        .map(|r| format!(": {r}"))}
                    {move || t("worktrees.locked_suffix")}
                </Callout>
            }
            .into_any()
        } else {
            view! {
                <Field
                    label=move || t("worktrees.lock_reason")
                    help=move || t("worktrees.lock_reason_help")
                >
                    <input
                        class="input"
                        prop:value=move || reason.get()
                        on:input=move |e| reason.set(event_target_value(&e))
                        placeholder=move || t("worktrees.lock_reason_placeholder")
                        autofocus
                    />
                </Field>
            }
            .into_any()
        }
    };

    view! {
        <Dialog
            title=move || if locked { t("worktrees.unlock_title") } else { t("worktrees.lock_title") }
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(()) disabled=move || busy.get()>
                        {move || t("common.cancel")}
                    </button>
                    <div class="grow"></div>
                    <button
                        class=if locked { "btn primary" } else { "btn" }
                        on:click=move |_| run()
                        disabled=move || busy.get()
                    >
                        {move || if locked { t("worktrees.unlock") } else { t("worktrees.block") }}
                    </button>
                }
                    .into_any()
            })
        >
            {body}
            <CommandPreview>{command}</CommandPreview>
        </Dialog>
    }
}

#[component]
fn PruneWorktreesDialog(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let base = StoredValue::new(repo);
    let busy = RwSignal::new(false);
    let preview = use_async(move || {
        call(VcWorktreePrunePreview {
            repo: base.get_value(),
        })
    });
    let count = move || preview.data.with(|p| p.as_ref().map_or(0, Vec::len));
    let run = move || {
        busy.set(true);
        spawn(async move {
            match call(PruneWorktrees {
                repo: base.get_value(),
            })
            .await
            {
                Ok(()) => {
                    store.success(t("worktrees.pruned"), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("worktrees.prune_failed")),
            }
            busy.try_set(false);
        });
    };

    view! {
        <Dialog
            title=move || t("worktrees.prune")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(()) disabled=move || busy.get()>
                        {move || t("common.cancel")}
                    </button>
                    <div class="grow"></div>
                    <button
                        class="btn danger solid"
                        on:click=move |_| run()
                        disabled=move || busy.get() || count() == 0
                    >
                        "Limpiar"
                    </button>
                }
                    .into_any()
            })
        >
            {move || {
                if preview.loading.get() {
                    view! { <Callout kind="info">{move || t("worktrees.prune_searching")}</Callout> }
                        .into_any()
                } else if let Some(e) = preview.error.get() {
                    view! { <Callout kind="danger">{e.message}</Callout> }.into_any()
                } else if count() == 0 {
                    view! {
                        <Callout kind="info">{move || t("worktrees.prune_none")}</Callout>
                    }
                        .into_any()
                } else {
                    view! {
                        <p class="muted">
                            {move || t("worktrees.prune_reference")}
                        </p>
                        <ul class="summary-list">
                            {preview
                                .data
                                .get()
                                .unwrap_or_default()
                                .into_iter()
                                .map(|p| {
                                    view! {
                                        <li>
                                            <span class="mono">{p.path}</span>
                                            {p.reason.map(|r| view! { <span class="muted"> " — " {r}</span> })}
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }
            }}
            <CommandPreview>"git worktree prune"</CommandPreview>
        </Dialog>
    }
}
