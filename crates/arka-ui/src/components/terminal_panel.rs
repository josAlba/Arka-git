//! F-18.1–F-18.3: panel inferior de terminales con pestañas por worktree.
//! F-24.5: con `remote`, las pestañas abren `ssh -t` en un repositorio remoto.
//!
//! El panel siempre está montado (oculto con CSS) para no perder el estado de xterm ni la salida
//! del PTY al plegarlo. Los eventos de teclado/tamaño de xterm llegan como `CustomEvent` que
//! burbujean hasta `window`; los bytes del PTY llegan por los canales de `terminal_open`.

use arka_contract::{GetSettings, OpenSystemTerminal, TerminalExitDto, VcWorktrees, WorktreeDto};
use leptos::ev;
use leptos::html::Div;
use leptos::prelude::*;

use crate::format::{basename, worktree_color};
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::ssh::RemoteTarget;
use crate::store::{Store, TerminalRequest, TerminalTab, ToastKind};
use crate::terminal::{self, SessionTarget};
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
    /// F-24.5: repositorio remoto (sin worktrees locales ni terminal del sistema).
    #[prop(optional)]
    remote: Option<RemoteTarget>,
) -> impl IntoView {
    let remote = StoredValue::new(remote);
    let is_remote = remote.with_value(Option::is_some);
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
        async move {
            if is_remote {
                return Ok(Vec::new());
            }
            call(VcWorktrees {
                repo: base.get_value(),
            })
            .await
        }
    });

    let active_path = move || {
        if let Some(target) = remote.get_value() {
            return target.path;
        }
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
            let next = list.first().map(|t| t.id.clone());
            // Sin esta guarda, escribir `None` cuando ya era `None` renotifica la señal y
            // vuelve a ejecutar el efecto sin fin (bucle reactivo al abrir el repositorio).
            if selected.get_untracked() != next {
                selected.set(next);
            }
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
                shell: if is_remote {
                    "ssh".to_string()
                } else {
                    shell_label(shell.as_deref())
                },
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
            let target = match remote.get_value() {
                Some(r) => SessionTarget::Ssh {
                    connection_id: r.connection_id,
                    path: cwd,
                },
                None => SessionTarget::Local { cwd, shell },
            };
            let result = terminal::open_session(
                tab_id.clone(),
                target,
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
                    let still_open = terminals
                        .try_with_untracked(|list| list.iter().any(|t| t.id == tab_id))
                        == Some(true);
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
                    store.report(&e, &t("terminal.open_failed"));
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

    // F-42.5: tras relanzar Arka, las terminales de la sesión anterior se reabren con el mismo
    // `cwd` y un shell nuevo (los procesos no sobreviven a salir del todo). Se espera al ajuste
    // del shell para usar el configurado.
    let restore = store.restore_terminals(&repo);
    Effect::new(move |_| {
        let ready = !is_remote && (settings.data.with(Option::is_some) || !settings.loading.get());
        if !ready || restore.with_untracked(Vec::is_empty) {
            return;
        }
        let pending = restore.get_untracked();
        restore.set(Vec::new());
        let count = pending.len();
        for req in pending {
            open_terminal.run(req);
        }
        store.toast(
            ToastKind::Info,
            tf("background.terminals_restored", &[("n", count.to_string())]),
            Some(t("background.terminals_restored_body")),
        );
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

    // F-18: al desplegar el panel en un repositorio sin terminales, abre una directamente.
    Effect::new(move |was_open: Option<bool>| {
        let is_open = open.get();
        let autostart = crate::terminal_rules::should_autostart(
            was_open.unwrap_or(false),
            is_open,
            visible.with_untracked(Vec::len),
            request.with_untracked(Option::is_some)
                || restore.with_untracked(|pending| !pending.is_empty()),
        );
        if autostart {
            open_active.run(());
        }
        is_open
    });

    let open_system = Callback::new(move |()| {
        let cwd = active_path();
        spawn(async move {
            match call(OpenSystemTerminal { cwd }).await {
                Ok(()) => store.success(t("terminal.system_opened"), None),
                Err(e) => store.report(&e, &t("terminal.system_failed")),
            }
        });
    });

    // F-53: `Ctrl/Cmd+J` lo resuelve el listener global de `App`; aquí solo se pinta el panel.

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

    // #331: xterm acusa cada lote pintado; sin acuses el backend deja de leer el PTY.
    let ack_ev = ev::Custom::new("arka-term-ack");
    let ack_listener = window_event_listener(ack_ev, move |event: web_sys::Event| {
        if let Some((id, bytes)) = terminal::ack_event(&event) {
            let session = terminals.with_untracked(|list| {
                list.iter()
                    .find(|t| t.id == id)
                    .and_then(|t| t.session_id.clone())
            });
            if let Some(session) = session {
                spawn(terminal::ack(session, bytes));
            }
        }
    });
    on_cleanup(move || ack_listener.remove());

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
            id="terminal-panel"
            class=move || {
                if open.get() {
                    "terminal-panel open"
                } else {
                    "terminal-panel collapsed"
                }
            }
            aria-label=move || t("terminal.title")
            aria-hidden=move || if open.get() { "false" } else { "true" }
        >
            <header class="terminal-head">
                <button
                    class="terminal-title"
                    title=move || t("terminal.title_hint")
                    aria-expanded=move || if open.get() { "true" } else { "false" }
                    on:click=move |_| store.toggle_terminal_panel(&base.get_value())
                >
                    <span class="terminal-prompt" aria-hidden="true"><Icon name="terminal" /></span>
                    {move || t("terminal.title")}
                    <span class="terminal-count">{move || {
                        let n = visible.with(Vec::len);
                        let total = total();
                        if total > n { format!("{n}/{total}") } else { format!("{n}") }
                    }}</span>
                </button>
                <div class="terminal-tabs" role="tablist" aria-label=move || t("terminal.tabs_aria")>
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
                                                    <span class="terminal-exit" title=move || t("terminal.exited")>
                                                        "⚠"
                                                    </span>
                                                }
                                            })}
                                        <button
                                            class="btn ghost sm terminal-close"
                                            aria-label=move || t("terminal.close")
                                            title=move || t("terminal.close")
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
                <span class="terminal-context muted" title=move || t("terminal.active_worktree")>
                    {active_worktree_label}
                </span>
                <label class="terminal-showall" title=move || t("terminal.show_all_hint")>
                    <input
                        type="checkbox"
                        prop:checked=move || show_all.get()
                        on:change=move |event| {
                            show_all.set(event_target_checked(&event));
                        }
                    />
                    {move || t("terminal.show_all")}
                </label>
                <button
                    class="btn ghost sm"
                    title=move || t("terminal.open_here")
                    aria-label=move || t("terminal.open_here")
                    on:click=move |_| open_active.run(())
                >
                    <span class="terminal-prompt" aria-hidden="true"><Icon name="terminal" /></span>
                </button>
                <Show when=move || !is_remote>
                    <button
                        class="btn ghost sm"
                        title=move || t("terminal.open_system")
                        aria-label=move || t("terminal.open_system")
                        on:click=move |_| open_system.run(())
                    >
                        "↗"
                    </button>
                </Show>
                <button
                    class="btn ghost sm"
                    title=move || t("terminal.collapse_hint")
                    aria-label=move || t("terminal.collapse")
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
                                    {move || t("terminal.none")} <span class="terminal-prompt inline" role="img" aria-label=move || t("terminal.title")><Icon name="terminal" /></span>
                                    {move || t("terminal.none_suffix")}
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
