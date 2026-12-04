//! F-18.1–F-18.3: panel inferior de terminales con pestañas por worktree.
//!
//! El panel siempre está montado (oculto con CSS) para no perder el estado de xterm ni la salida
//! del PTY al plegarlo. Los eventos de teclado/tamaño de xterm llegan como `CustomEvent` que
//! burbujean hasta `window`; los bytes del PTY llegan por los canales de `terminal_open`.

use arka_contract::{GetSettings, OpenSystemTerminal, TerminalExitDto, VcWorktrees, WorktreeDto};
use leptos::ev;
use leptos::html::Div;
use leptos::prelude::*;

use crate::format::{basename, worktree_color};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::{Store, TerminalRequest, TerminalTab};
use crate::terminal;
use crate::util::{spawn, use_async};

fn branch_label(worktree: &WorktreeDto) -> String {
    worktree
        .branch
        .clone()
        .unwrap_or_else(|| basename(&worktree.path).to_string())
}

fn shell_label(shell: Option<&str>) -> String {
    shell
        .map(|s| basename(s).to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "shell".to_string())
}

#[component]
pub fn TerminalPanel(
    repo: String,
    #[prop(into)] active_worktree: Signal<Option<String>>,
) -> impl IntoView {
    let store = Store::get();
    let base = StoredValue::new(repo.clone());
    let terminals = store.terminals(&repo);
    let open = store.terminal_panel_open(&repo);
    let show_all = store.terminal_show_all(&repo);
    let request = store.terminal_request(&repo);
    let selected = RwSignal::new(None::<String>);

    let settings = use_async(|| call(GetSettings));
    let state = store.repo(&repo);
    let worktrees = use_async(move || {
        state.tick.track();
        call(VcWorktrees {
            repo: base.get_value(),
        })
    });

    let active_path = move || {
        active_worktree.get().unwrap_or_else(|| {
            worktrees
                .data
                .with(|list| {
                    list.as_ref()
                        .and_then(|items| items.iter().find(|w| w.is_main).map(|w| w.path.clone()))
                })
                .unwrap_or_else(|| base.get_value())
        })
    };
    let visible = Memo::new(move |_| {
        let all = terminals.get();
        if show_all.get() {
            all
        } else {
            let path = active_path();
            all.into_iter().filter(|t| t.worktree == path).collect()
        }
    });

    // Mantén seleccionada una pestaña visible al filtrar o al cambiar de worktree.
    Effect::new(move |_| {
        let list = visible.get();
        let current = selected.get();
        if !list.iter().any(|t| Some(&t.id) == current.as_ref()) {
            selected.set(list.first().map(|t| t.id.clone()));
        }
    });

    let open_terminal = Callback::new(move |req: TerminalRequest| {
        let repo = base.get_value();
        let shell = settings
            .data
            .get_untracked()
            .and_then(|s| s.terminal_shell.clone());
        let id = store.next_terminal_id();
        store.add_terminal(
            &repo,
            TerminalTab {
                id: id.clone(),
                session_id: None,
                worktree: req.worktree.clone(),
                branch: req.branch.clone(),
                shell: shell_label(shell.as_deref()),
                color: req.color,
                alive: true,
                exit_code: None,
            },
        );
        selected.set(Some(id.clone()));

        let tab_id = id.clone();
        let cwd = req.worktree.clone();
        let output_id = id.clone();
        let repo_exit = repo.clone();
        spawn(async move {
            let result = terminal::open_session(
                tab_id.clone(),
                cwd,
                shell,
                80,
                24,
                {
                    let id = output_id.clone();
                    move |data| {
                        let known =
                            terminals.with_untracked(|list| list.iter().any(|t| t.id == id));
                        if known {
                            terminal::write_output(&id, &data);
                        }
                    }
                },
                {
                    let id = tab_id.clone();
                    move |exit: TerminalExitDto| {
                        store.update_terminal(&repo_exit, &id, |tab| {
                            tab.alive = false;
                            tab.exit_code = exit.code;
                        });
                    }
                },
            )
            .await;
            match result {
                Ok(opened) => {
                    // La pestaña pudo cerrarse mientras se abría el PTY: no dejes la sesión viva.
                    let still_open =
                        terminals.with_untracked(|list| list.iter().any(|t| t.id == tab_id));
                    if !still_open {
                        terminal::dispose(&tab_id);
                        spawn(terminal::close(tab_id, Some(opened.id)));
                        return;
                    }
                    let shell = opened
                        .title
                        .rsplit(" · ")
                        .next()
                        .unwrap_or("shell")
                        .to_string();
                    store.update_terminal(&repo, &tab_id, |tab| {
                        tab.session_id = Some(opened.id);
                        tab.shell = shell;
                    });
                    terminal::fit(&tab_id);
                }
                Err(e) => {
                    terminal::dispose(&tab_id);
                    store.remove_terminal(&repo, &tab_id);
                    store.report(&e, "No se pudo abrir la terminal");
                }
            }
        });
    });

    // F-18.2: petición lanzada desde la sub-pestaña del worktree.
    Effect::new(move |_| {
        if let Some(req) = request.get() {
            request.set(None);
            open_terminal.run(req);
        }
    });

    let close_tab = Callback::new(move |id: String| {
        let repo = base.get_value();
        terminal::dispose(&id);
        let session = terminals.with_untracked(|list| {
            list.iter()
                .find(|t| t.id == id)
                .and_then(|t| t.session_id.clone())
        });
        store.remove_terminal(&repo, &id);
        spawn(terminal::close(id, session));
    });

    let open_active = Callback::new(move |()| {
        let path = active_path();
        let info = worktrees.data.with_untracked(|list| {
            list.as_ref()
                .and_then(|items| items.iter().find(|w| w.path == path).cloned())
        });
        let branch = info
            .as_ref()
            .map(branch_label)
            .unwrap_or_else(|| basename(&path).to_string());
        let color = info.as_ref().map_or(0, |w| w.color);
        open_terminal.run(TerminalRequest {
            worktree: path,
            branch,
            color,
        });
    });

    let open_system = Callback::new(move |()| {
        let cwd = active_path();
        spawn(async move {
            match call(OpenSystemTerminal { cwd }).await {
                Ok(()) => store.success("Abierto en la terminal del sistema", None),
                Err(e) => store.report(&e, "No se pudo abrir la terminal del sistema"),
            }
        });
    });

    // F-18.1: Ctrl/Cmd+J pliega/despliega el panel.
    let shortcut = window_event_listener(ev::keydown, move |event: web_sys::KeyboardEvent| {
        let modifier = event.ctrl_key() || event.meta_key();
        if modifier && !event.alt_key() && event.key().eq_ignore_ascii_case("j") {
            event.prevent_default();
            store.toggle_terminal_panel(&base.get_value());
        }
    });
    on_cleanup(move || shortcut.remove());

    let data_ev = ev::Custom::new("arka-term-data");
    let data_listener = window_event_listener(data_ev, move |event: web_sys::Event| {
        if let Some((id, data)) = terminal::data_event(&event) {
            let session = terminals.with_untracked(|list| {
                list.iter()
                    .find(|t| t.id == id)
                    .and_then(|t| t.session_id.clone())
            });
            if let Some(session) = session {
                spawn(terminal::write(session, data));
            }
        }
    });
    on_cleanup(move || data_listener.remove());

    let resize_ev = ev::Custom::new("arka-term-resize");
    let resize_listener = window_event_listener(resize_ev, move |event: web_sys::Event| {
        if let Some((id, cols, rows)) = terminal::resize_event(&event) {
            let session = terminals.with_untracked(|list| {
                list.iter()
                    .find(|t| t.id == id)
                    .and_then(|t| t.session_id.clone())
            });
            if let Some(session) = session {
                spawn(terminal::resize(session, cols, rows));
            }
        }
    });
    on_cleanup(move || resize_listener.remove());

    let total = move || terminals.with(Vec::len);
    let active_worktree_label = move || {
        worktrees
            .data
            .with(|list| {
                list.as_ref()
                    .and_then(|items| items.iter().find(|w| w.path == active_path()))
                    .map(branch_label)
            })
            .unwrap_or_else(|| basename(&active_path()).to_string())
    };

    view! {
        <section
            class=move || {
                if open.get() {
                    "terminal-panel open"
                } else {
                    "terminal-panel collapsed"
                }
            }
            aria-label="Terminal"
            aria-hidden=move || if open.get() { "false" } else { "true" }
        >
            <header class="terminal-head">
                <button
                    class="terminal-title"
                    title="Terminal (Ctrl/Cmd+J)"
                    aria-expanded=move || if open.get() { "true" } else { "false" }
                    on:click=move |_| store.toggle_terminal_panel(&base.get_value())
                >
                    <span class="terminal-prompt">"＞_"</span>
                    "Terminal"
                    <span class="terminal-count">{move || {
                        let n = visible.with(Vec::len);
                        let total = total();
                        if total > n { format!("{n}/{total}") } else { format!("{n}") }
                    }}</span>
                </button>
                <div class="terminal-tabs" role="tablist" aria-label="Terminales del worktree">
                    {move || {
                        let items = visible.get();
                        items
                            .into_iter()
                            .map(|tab| {
                                let id = tab.id.clone();
                                let id_select = id.clone();
                                let id_close = id.clone();
                                let is_selected = {
                                    let id = id.clone();
                                    Signal::derive(move || {
                                        selected.get().as_deref() == Some(id.as_str())
                                    })
                                };
                                let color = worktree_color(tab.color);
                                let title = tab.title();
                                let alive = tab.alive;
                                view! {
                                    <div
                                        class=move || {
                                            if is_selected.get() {
                                                "terminal-tab active"
                                            } else {
                                                "terminal-tab"
                                            }
                                        }
                                        role="tab"
                                        aria-selected=move || if is_selected.get() { "true" } else { "false" }
                                        title=title.clone()
                                        style=format!("--worktree-color: {color};")
                                        on:click=move |_| {
                                            selected.set(Some(id_select.clone()));
                                            terminal::focus(&id_select);
                                        }
                                    >
                                        <span class="worktree-dot" style=format!("background: {color}")></span>
                                        <span class="ellipsis">{title.clone()}</span>
                                        {(!alive)
                                            .then(|| {
                                                view! {
                                                    <span class="terminal-exit" title="El shell terminó">
                                                        "⚠"
                                                    </span>
                                                }
                                            })}
                                        <button
                                            class="btn ghost sm terminal-close"
                                            aria-label="Cerrar terminal"
                                            title="Cerrar terminal"
                                            on:click=move |event| {
                                                event.stop_propagation();
                                                close_tab.run(id_close.clone());
                                            }
                                        >
                                            <Icon name="close" />
                                        </button>
                                    </div>
                                }
                            })
                            .collect_view()
                    }}
                </div>
                <span class="grow"></span>
                <span class="terminal-context muted" title="Worktree activo">
                    {active_worktree_label}
                </span>
                <label class="terminal-showall" title="Ver terminales de todos los worktrees">
                    <input
                        type="checkbox"
                        prop:checked=move || show_all.get()
                        on:change=move |event| {
                            show_all.set(event_target_checked(&event));
                        }
                    />
                    "Mostrar todas"
                </label>
                <button
                    class="btn ghost sm"
                    title="Abrir una terminal en este worktree"
                    aria-label="Abrir terminal en el worktree activo"
                    on:click=move |_| open_active.run(())
                >
                    <span class="terminal-prompt">"＞_"</span>
                </button>
                <button
                    class="btn ghost sm"
                    title="Abrir en la terminal del sistema"
                    aria-label="Abrir en la terminal del sistema"
                    on:click=move |_| open_system.run(())
                >
                    "↗"
                </button>
                <button
                    class="btn ghost sm"
                    title="Plegar terminal (Ctrl/Cmd+J)"
                    aria-label="Plegar terminal"
                    on:click=move |_| store.toggle_terminal_panel(&base.get_value())
                >
                    <Icon name="chevron-down" />
                </button>
            </header>
            <div class="terminal-body">
                {move || {
                    terminals
                        .with(Vec::is_empty)
                        .then(|| {
                            view! {
                                <div class="terminal-empty muted">
                                    "No hay terminales abiertas. Pulsa " <code>"＞_"</code>
                                    " en una sub-pestaña de worktree o el botón + para empezar."
                                </div>
                            }
                        })
                }}
                <For
                    each=move || terminals.get()
                    key=|tab| tab.id.clone()
                    children=move |tab| {
                        let id = tab.id.clone();
                        let id_for_show = id.clone();
                        let host: NodeRef<Div> = NodeRef::new();
                        let id_mount = id.clone();
                        Effect::new(move |_| {
                            if let Some(element) = host.get() {
                                terminal::mount(&id_mount, &element);
                            }
                        });
                        on_cleanup(move || terminal::dispose(&id));
                        let shown = move || {
                            visible.with(|list| list.iter().any(|t| t.id == id_for_show))
                        };
                        let selected_now = {
                            let id = tab.id.clone();
                            move || selected.get().as_deref() == Some(id.as_str())
                        };
                        view! {
                            <div
                                class=move || {
                                    let mut class = String::from("terminal-host");
                                    if selected_now() {
                                        class.push_str(" active");
                                    }
                                    if !shown() {
                                        class.push_str(" filtered");
                                    }
                                    class
                                }
                                data-terminal=tab.id.clone()
                                node_ref=host
                            ></div>
                        }
                    }
                />
            </div>
        </section>
    }
}
