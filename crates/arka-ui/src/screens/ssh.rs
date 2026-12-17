//! F-24: «Remotos SSH» — conexiones, explorador, búsqueda, clonado y terminal remota.

use std::collections::HashSet;

use arka_contract::{
    AddSshRepositories, DeleteSshConnection, RemoveSshRepository, ScanFolderResultDto,
    SshConnectionDto, SshConnections, SshFindRepositories, SshRepositories, SshRepositoryDto,
    SshRepositoryStatus,
};
use leptos::prelude::*;

use crate::components::remote_explorer::RemoteExplorer;
use crate::components::terminal_panel::TerminalPanel;
use crate::components::ui::{Callout, Dialog, Empty, Wizard};
use crate::i18n::{t, tf, tp, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::screens::wizards::ssh_clone::SshCloneWizard;
use crate::screens::wizards::ssh_connection::SshConnectionWizard;
use crate::ssh::RemoteTarget;
use crate::store::{Store, ToastKind};
use crate::util::{spawn, use_async};

fn target_of(repo: &SshRepositoryDto) -> RemoteTarget {
    RemoteTarget {
        connection_id: repo.connection_id.clone(),
        path: repo.path.clone(),
    }
}

/// F-24.5: rama y cambios de un repositorio remoto (se consulta al montar la fila).
#[component]
fn RemoteStatus(connection_id: String, path: String) -> impl IntoView {
    let status = use_async(move || {
        call(SshRepositoryStatus {
            connection_id: connection_id.clone(),
            path: path.clone(),
        })
    });
    move || {
        if let Some(s) = status.data.get() {
            let changes = (s.dirty_count > 0).then(|| {
                view! {
                    <span class="badge warn">{tp("ssh.changes_one", "ssh.changes_many", s.dirty_count as usize)}</span>
                }
            });
            let sync = (s.ahead > 0 || s.behind > 0)
                .then(|| view! { <span class="muted mono">{format!("↑{} ↓{}", s.ahead, s.behind)}</span> });
            return view! {
                <span class="remote-status">
                    <span class="badge"><Icon name="branch" />{format!(" {}", s.branch.unwrap_or_else(|| "HEAD".into()))}</span>
                    {changes}
                    {sync}
                </span>
            }
            .into_any();
        }
        if status.error.get().is_some() {
            return view! {
                <span class="remote-status muted" title=move || status.error.get().map(|e| e.message).unwrap_or_default()>
                    <Icon name="warn" />{move || format!(" {}", t("ssh.status_unavailable"))}
                </span>
            }
            .into_any();
        }
        view! { <span class="remote-status"><span class="spinner"></span></span> }.into_any()
    }
}

/// Fila de un repositorio remoto con su conexión, estado y acciones (Repositorios y Remotos SSH).
#[component]
fn RemoteRepoRow(repo: SshRepositoryDto, #[prop(into)] on_removed: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let target = target_of(&repo);
    let key = target.key();
    let is_selected = {
        let target = target.clone();
        move || store.ssh_selected.get().as_ref() == Some(&target)
    };
    let open_terminal = {
        let target = target.clone();
        let name = repo.name.clone();
        move |_| store.open_remote_terminal(target.clone(), &name)
    };
    let remove = {
        let connection_id = repo.connection_id.clone();
        let path = repo.path.clone();
        let target = target.clone();
        move |_| {
            let connection_id = connection_id.clone();
            let path = path.clone();
            let target = target.clone();
            spawn(async move {
                match call(RemoveSshRepository {
                    connection_id,
                    path,
                })
                .await
                {
                    Ok(()) => {
                        if store.ssh_selected.try_get_untracked().flatten().as_ref()
                            == Some(&target)
                        {
                            store.ssh_selected.set(None);
                        }
                        on_removed.try_run(());
                    }
                    Err(e) => store.report(&e, &t("ssh.remove_failed")),
                }
            });
        }
    };
    view! {
        <div class=move || if is_selected() { "remote-repo current" } else { "remote-repo" } data-key=key>
            <span class="remote-repo-icon"><Icon name="server" /></span>
            <span class="grow remote-repo-main">
                <strong class="ellipsis">{repo.name.clone()}</strong>
                <span class="muted mono ellipsis" title=repo.path.clone()>{repo.path.clone()}</span>
            </span>
            <span class="badge remote-conn" title=repo.connection_name.clone()>
                <Icon name="server" />{format!(" {}", repo.connection_label)}
            </span>
            <RemoteStatus connection_id=repo.connection_id.clone() path=repo.path.clone() />
            <button class="btn sm remote-terminal" on:click=open_terminal title=move || t("ssh.open_terminal")>
                <Icon name="terminal" />{move || format!(" {}", t("ssh.terminal"))}
            </button>
            <button
                class="btn ghost sm"
                title=move || t("ssh.remove_repo")
                aria-label=move || t("ssh.remove_repo")
                on:click=remove
            >
                <Icon name="close" />
            </button>
        </div>
    }
}

/// F-24.3: repositorios remotos en la pantalla Repositorios (con la insignia de su conexión).
#[component]
pub fn RemoteRepositoriesSection() -> impl IntoView {
    let store = Store::get();
    let repos = use_async(|| call(SshRepositories));
    let reload = Callback::new(move |()| repos.reload());
    move || {
        let list = repos.data.get().unwrap_or_default();
        if list.is_empty() {
            return ().into_any();
        }
        let count = list.len();
        view! {
            <section class="remote-section" aria-label=move || t("ssh.remote_repos")>
                <header class="row remote-section-head">
                    <h2 class="grow">
                        <Icon name="server" />{move || format!(" {}", t("ssh.remote_repos"))}
                        <span class="home-nav-count">{count}</span>
                    </h2>
                    <button class="btn ghost sm" on:click=move |_| store.home_section.set(crate::store::HomeSection::Ssh)>
                        {move || t("ssh.manage")}
                    </button>
                </header>
                <div class="remote-list">
                    {list
                        .into_iter()
                        .map(|repo| view! { <RemoteRepoRow repo=repo on_removed=reload /> })
                        .collect_view()}
                </div>
            </section>
        }
        .into_any()
    }
}

/// F-24.3: buscar repositorios bajo una carpeta remota y añadirlos.
#[component]
fn FindRemoteReposWizard(
    connection: SshConnectionDto,
    #[prop(optional)] initial_root: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_added: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let conn = StoredValue::new(connection);
    let step = RwSignal::new(0usize);
    let root = RwSignal::new(initial_root.unwrap_or_else(|| "~".to_string()));
    let depth = RwSignal::new(3u8);
    let exploring = RwSignal::new(false);
    let searching = RwSignal::new(false);
    let adding = RwSignal::new(false);
    let result = RwSignal::new(None::<ScanFolderResultDto>);
    let selected = RwSignal::new(HashSet::<String>::new());
    let error = RwSignal::new(None::<String>);

    let search = move || {
        searching.set(true);
        error.set(None);
        result.set(None);
        let msg = SshFindRepositories {
            connection_id: conn.with_value(|c| c.id.clone()),
            root: root.get_untracked(),
            depth: depth.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(found) => {
                    selected.try_set(found.repositories.iter().map(|r| r.path.clone()).collect());
                    result.try_set(Some(found));
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
            searching.try_set(false);
        });
    };
    let add = move || {
        let paths: Vec<String> = selected.get_untracked().into_iter().collect();
        if paths.is_empty() {
            return;
        }
        adding.set(true);
        let count = paths.len();
        let connection_id = conn.with_value(|c| c.id.clone());
        spawn(async move {
            match call(AddSshRepositories {
                connection_id,
                paths,
            })
            .await
            {
                Ok(()) => {
                    store.success(
                        t("ssh.added_title"),
                        Some(tp(
                            "common.repositories_one",
                            "common.repositories_many",
                            count,
                        )),
                    );
                    on_added.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
            adding.try_set(false);
        });
    };

    let root_step = move || {
        view! {
            <p class="muted">{move || tf("ssh.find_hint", &[("conn", conn.with_value(|c| c.label.clone()))])}</p>
            <div class="row">
                <input
                    class="input mono"
                    aria-label=move || t("ssh.find_root")
                    prop:value=move || root.get()
                    on:input=move |e| root.set(event_target_value(&e))
                    spellcheck="false"
                />
                <button class="btn ssh-browse" on:click=move |_| exploring.set(true)>
                    <Icon name="folder" />{move || format!(" {}", t("ssh.browse"))}
                </button>
            </div>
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
            <div class="muted">{move || t("ssh.find_ignore")}</div>
        }
    };

    let results_step = move || {
        view! {
            {move || {
                if searching.get() {
                    return view! {
                        <div class="muted row"><span class="spinner"></span>{move || t("projects.scan_searching")}</div>
                    }
                        .into_any();
                }
                if let Some(e) = error.get() {
                    return view! { <Callout kind="danger">{e}</Callout> }.into_any();
                }
                let Some(found) = result.get() else {
                    return ().into_any();
                };
                if found.repositories.is_empty() {
                    return view! {
                        <Empty icon="folder" title=move || t("projects.scan_none")>
                            <span>{move || t("ssh.find_none_hint")}</span>
                        </Empty>
                    }
                        .into_any();
                }
                let truncated = found.truncated;
                let rows = found
                    .repositories
                    .into_iter()
                    .map(|r| {
                        let path = r.path.clone();
                        let checked = selected.get().contains(&path);
                        view! {
                            <label class="scan-row">
                                <input
                                    type="checkbox"
                                    prop:checked=checked
                                    on:change=move |_| {
                                        selected.update(|set| {
                                            if !set.remove(&path) {
                                                set.insert(path.clone());
                                            }
                                        });
                                    }
                                />
                                <span class="icon"><Icon name="folder" /></span>
                                <span class="grow ellipsis">{r.name.clone()}</span>
                                <span class="muted mono ellipsis scan-sub" title=r.path.clone()>{r.path.clone()}</span>
                            </label>
                        }
                    })
                    .collect_view();
                view! {
                    {truncated.then(|| view! { <Callout kind="warn">{move || t("ssh.find_truncated")}</Callout> })}
                    <div class="scan-list">{rows}</div>
                }
                    .into_any()
            }}
        }
    };

    move || {
        if exploring.get() {
            return view! {
                <RemoteExplorer
                    connection_id=conn.with_value(|c| c.id.clone())
                    initial=root.get_untracked()
                    on_close=move |()| exploring.set(false)
                    on_pick=move |p: String| root.set(p)
                />
            }
            .into_any();
        }
        view! {
            <Wizard
                title=move || t("ssh.find_title")
                steps=vec![ts("ssh.step_folder"), ts("ssh.step_results")]
                step=step
                on_close=on_close
                on_back=move |()| step.set(0)
                on_next=move |()| {
                    if step.get_untracked() == 0 {
                        step.set(1);
                        search();
                    } else {
                        add();
                    }
                }
                next_disabled=Signal::derive(move || {
                    if step.get() == 0 {
                        root.get().trim().is_empty()
                    } else {
                        searching.get() || selected.with(HashSet::is_empty)
                    }
                })
                next_label=Signal::derive(move || {
                    (step.get() == 0)
                        .then(|| t("ssh.find_button"))
                        .or_else(|| Some(tf("ssh.add_selected", &[("n", selected.with(HashSet::len).to_string())])))
                })
                busy=Signal::derive(move || adding.get())
            >
                {move || if step.get() == 0 { root_step().into_any() } else { results_step().into_any() }}
            </Wizard>
        }
        .into_any()
    }
}

/// F-24.1: borrar una conexión (resumen y confirmación; no toca el servidor).
#[component]
fn DeleteConnectionDialog(
    connection: SshConnectionDto,
    repo_count: usize,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_deleted: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let id = StoredValue::new(connection.id.clone());
    let label = connection.label.clone();
    let remove = move |_| {
        busy.set(true);
        spawn(async move {
            let id = id.get_value();
            match call(DeleteSshConnection { id: id.clone() }).await {
                Ok(()) => {
                    store.toast(ToastKind::Info, t("ssh.deleted"), None);
                    if store
                        .ssh_selected
                        .try_get_untracked()
                        .flatten()
                        .is_some_and(|s| s.connection_id == id)
                    {
                        store.ssh_selected.set(None);
                    }
                    on_deleted.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
            busy.try_set(false);
        });
    };
    view! {
        <Dialog
            title=Signal::derive(|| t("ssh.delete_title"))
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn danger solid ssh-delete-confirm" disabled=move || busy.get() on:click=remove>
                        {move || t("ssh.delete_button")}
                    </button>
                }
                    .into_any()
            })
        >
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            <div class="summary">
                <div class="summary-row">
                    <span class="muted">{move || t("ssh.connection")}</span>
                    <strong>{connection.name.clone()}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">{move || t("ssh.host")}</span>
                    <strong class="mono">{label}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">{move || t("ssh.delete_repos")}</span>
                    <strong>{tp("common.repositories_one", "common.repositories_many", repo_count)}</strong>
                </div>
            </div>
            <p class="muted">{move || t("ssh.delete_hint")}</p>
        </Dialog>
    }
}

fn auth_text(c: &SshConnectionDto) -> String {
    match &c.auth {
        arka_contract::SshAuthDto::Agent => t("ssh.auth_agent"),
        arka_contract::SshAuthDto::Key { .. } => t("ssh.auth_key"),
        arka_contract::SshAuthDto::Config => t("ssh.auth_config"),
    }
}

/// Inicio → Remotos SSH.
#[component]
pub fn SshScreen() -> impl IntoView {
    let store = Store::get();
    let connections = use_async(|| call(SshConnections));
    let repos = use_async(|| call(SshRepositories));
    // `Some(None)` = nueva conexión.
    let editing = RwSignal::new(None::<Option<SshConnectionDto>>);
    let deleting = RwSignal::new(None::<SshConnectionDto>);
    let exploring = RwSignal::new(None::<SshConnectionDto>);
    let finding = RwSignal::new(None::<(SshConnectionDto, Option<String>)>);
    let cloning = RwSignal::new(None::<Option<String>>);
    let reload_all = Callback::new(move |()| {
        connections.reload();
        repos.reload();
    });
    let has_connections = move || {
        connections
            .data
            .with(|c| c.as_ref().is_some_and(|c| !c.is_empty()))
    };

    let query = RwSignal::new(String::new());
    let connection_cards = move || {
        let list = connections.data.get().unwrap_or_default();
        if list.is_empty() {
            return view! {
                <Empty icon="server" title=move || t("ssh.no_connections")>
                    <span class="muted">{move || t("ssh.no_connections_hint")}</span>
                </Empty>
            }
            .into_any();
        }
        let needle = query.get().trim().to_lowercase();
        let mut list = list;
        if !needle.is_empty() {
            list.retain(|c| {
                format!("{} {}", c.name, c.label)
                    .to_lowercase()
                    .contains(&needle)
            });
            if list.is_empty() {
                return view! { <p class="muted" role="status">{move || t("projects.empty_filtered")}</p> }.into_any();
            }
        }
        list.into_iter()
            .map(|c| {
                let count = repos
                    .data
                    .with(|r| r.as_ref().map_or(0, |r| r.iter().filter(|x| x.connection_id == c.id).count()));
                let (c1, c2, c3, c4, c5) = (c.clone(), c.clone(), c.clone(), c.clone(), c.clone());
                view! {
                    <article class="ssh-card" data-connection=c.id.clone()>
                        <header class="row">
                            <span class="remote-repo-icon"><Icon name="server" /></span>
                            <span class="grow ssh-card-title">
                                <strong class="ellipsis">{c.name.clone()}</strong>
                                <span class="muted mono ellipsis">{c.label.clone()}</span>
                            </span>
                            <span class="badge">{auth_text(&c)}</span>
                        </header>
                        <p class="muted ssh-card-count">
                            {tp("common.repositories_one", "common.repositories_many", count)}
                        </p>
                        <div class="row ssh-card-actions">
                            <button class="btn sm ssh-explore" on:click=move |_| exploring.set(Some(c1.clone()))>
                                <Icon name="folder" />{move || format!(" {}", t("ssh.explore"))}
                            </button>
                            <button class="btn sm ssh-find" on:click=move |_| finding.set(Some((c2.clone(), None)))>
                                <Icon name="search" />{move || format!(" {}", t("ssh.find"))}
                            </button>
                            <button class="btn sm ssh-clone" on:click=move |_| cloning.set(Some(Some(c3.id.clone())))>
                                <Icon name="download" />{move || format!(" {}", t("ssh.clone"))}
                            </button>
                            <span class="grow"></span>
                            <button
                                class="btn ghost sm"
                                title=move || t("common.edit")
                                aria-label=move || t("common.edit")
                                on:click=move |_| editing.set(Some(Some(c4.clone())))
                            >
                                <Icon name="pencil" />
                            </button>
                            <button
                                class="btn ghost sm ssh-delete"
                                title=move || t("ssh.delete_title")
                                aria-label=move || t("ssh.delete_title")
                                on:click=move |_| deleting.set(Some(c5.clone()))
                            >
                                <Icon name="close" />
                            </button>
                        </div>
                    </article>
                }
            })
            .collect_view()
            .into_any()
    };

    let repo_list = move || {
        let list = repos.data.get().unwrap_or_default();
        if list.is_empty() {
            return view! { <p class="muted">{move || t("ssh.no_remote_repos")}</p> }.into_any();
        }
        list.into_iter()
            .map(|repo| view! { <RemoteRepoRow repo=repo on_removed=reload_all /> })
            .collect_view()
            .into_any()
    };

    view! {
        <div class="projects ssh-screen">
            <header class="projects-head">
                <div class="projects-title">
                    <h1>{move || t("ssh.title")}</h1>
                    <p class="muted">{move || t("ssh.subtitle")}</p>
                </div>
                <div class="row">
                    <button
                        class="btn"
                        disabled=move || !has_connections()
                        on:click=move |_| cloning.set(Some(None))
                    >
                        <Icon name="download" />{move || format!(" {}", t("ssh.clone_remote"))}
                    </button>
                    <button class="btn primary ssh-new" on:click=move |_| editing.set(Some(None))>
                        <Icon name="plus" />{move || format!(" {}", t("ssh.new_connection"))}
                    </button>
                </div>
            </header>
            {move || connections.error.get().map(|e| view! { <Callout kind="danger">{e.message}</Callout> })}
            <section class="ssh-section" aria-label=move || t("ssh.connections")>
                <h2>{move || t("ssh.connections")}</h2>
                <Show when=has_connections>
                    <label class="inbox-search">
                        <Icon name="search" />
                        <input type="search" placeholder=move || t("ssh.search_connections")
                            aria-label=move || t("ssh.search_connections") prop:value=move || query.get()
                            on:input=move |ev| query.set(event_target_value(&ev)) />
                    </label>
                </Show>
                <div class="ssh-grid">{connection_cards}</div>
            </section>
            <section class="ssh-section" aria-label=move || t("ssh.remote_repos")>
                <h2>{move || t("ssh.remote_repos")}</h2>
                <div class="remote-list">{repo_list}</div>
            </section>
            {move || {
                store
                    .ssh_selected
                    .get()
                    .map(|target| {
                        let key = target.key();
                        view! {
                            <div class="ssh-terminal">
                                <TerminalPanel
                                    repo=key
                                    active_worktree=Signal::derive(|| None::<String>)
                                    remote=target
                                />
                            </div>
                        }
                    })
            }}

            {move || {
                editing
                    .get()
                    .map(|existing| {
                        let on_close = move |()| editing.set(None);
                        match existing {
                            Some(c) => view! {
                                <SshConnectionWizard existing=c on_close=on_close on_saved=move |_| reload_all.run(()) />
                            }
                                .into_any(),
                            None => view! {
                                <SshConnectionWizard on_close=on_close on_saved=move |_| reload_all.run(()) />
                            }
                                .into_any(),
                        }
                    })
            }}
            {move || {
                deleting
                    .get()
                    .map(|c| {
                        let count = repos
                            .data
                            .with_untracked(|r| r.as_ref().map_or(0, |r| r.iter().filter(|x| x.connection_id == c.id).count()));
                        view! {
                            <DeleteConnectionDialog
                                connection=c
                                repo_count=count
                                on_close=move |()| deleting.set(None)
                                on_deleted=reload_all
                            />
                        }
                    })
            }}
            {move || {
                exploring
                    .get()
                    .map(|c| {
                        let id = c.id.clone();
                        view! {
                            <RemoteExplorer
                                connection_id=id
                                on_close=move |()| exploring.set(None)
                                on_pick=move |path: String| finding.set(Some((c.clone(), Some(path))))
                            />
                        }
                    })
            }}
            {move || {
                finding
                    .get()
                    .map(|(c, root)| {
                        match root {
                            Some(root) => view! {
                                <FindRemoteReposWizard
                                    connection=c
                                    initial_root=root
                                    on_close=move |()| finding.set(None)
                                    on_added=reload_all
                                />
                            }
                                .into_any(),
                            None => view! {
                                <FindRemoteReposWizard
                                    connection=c
                                    on_close=move |()| finding.set(None)
                                    on_added=reload_all
                                />
                            }
                                .into_any(),
                        }
                    })
            }}
            {move || {
                cloning
                    .get()
                    .map(|initial| {
                        let list = connections.data.get_untracked().unwrap_or_default();
                        let on_done = move |(connection_id, path): (String, String)| {
                            reload_all.run(());
                            store.ssh_selected.set(Some(RemoteTarget { connection_id, path }));
                        };
                        match initial {
                            Some(id) => view! {
                                <SshCloneWizard
                                    connections=list
                                    initial_connection=id
                                    on_close=move |()| cloning.set(None)
                                    on_done=on_done
                                />
                            }
                                .into_any(),
                            None => view! {
                                <SshCloneWizard
                                    connections=list
                                    on_close=move |()| cloning.set(None)
                                    on_done=on_done
                                />
                            }
                                .into_any(),
                        }
                    })
            }}
        </div>
    }
}
