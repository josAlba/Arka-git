//! Inicio: dashboard del espacio de trabajo con navegación lateral.
//!
//! Reúne en una pantalla el estado real de los repositorios recientes (snapshots perezosos
//! de F-19.7), las PRs e issues abiertas en GitHub (`gh`), la cobertura de la memoria (F-21)
//! y el estado del MCP y de la IA. La lógica de agregación vive en [`crate::dashboard`].

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use arka_contract::{
    AiSettings, AiSettingsDto, Fetch, GetSettings, GhIssues, GhPullRequests, GhStatus, IssueDto,
    McpStatus, McpStatusDto, MemoryStatus, MemoryStatusDto, OpenExternal, OpenRepository,
    OpenSystemTerminal, PickDirectory, ProjectSnapshotDto, Pull, PullMode, RecentRepositoryDto,
    RemoveRecent, ShowInFolder, ToggleFavorite, WorkspaceRecents,
};
use leptos::prelude::*;

use super::projects::{Projects, ScanFolderWizard};
use super::ssh::SshScreen;
use super::wizards::{clone::CloneWizard, init::InitWizard};
use crate::components::ui::{Dialog, Empty};
use crate::dashboard::{
    self, ActivityItem, CheckState, REMOTE_QUERY_LIMIT, RepoFilter, RepoPr, Suggestion,
    SuggestionAction, TasksEmpty,
};
use crate::format::{basename, hash_color, parent_dir};
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::project_cards::{HeaderAction, empty_actions};
use crate::store::{HomeSection, RepoView, Store, ToastKind};
use crate::util::{Async, relative_time, spawn, use_async};

/// Issue abierta de un repositorio del espacio de trabajo.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RepoIssue {
    repo_path: String,
    repo_name: String,
    issue: IssueDto,
}

/// Datos compartidos entre la barra lateral, el dashboard y las listas de PRs/issues.
#[derive(Clone, Copy)]
struct HomeData {
    recents: Async<Vec<RecentRepositoryDto>>,
    snaps: Memo<Vec<ProjectSnapshotDto>>,
    gh_ready: RwSignal<Option<bool>>,
    prs: RwSignal<Vec<RepoPr>>,
    issues: RwSignal<Vec<RepoIssue>>,
    remote_loading: RwSignal<bool>,
    memory: RwSignal<Vec<(String, String, MemoryStatusDto)>>,
    memory_loading: RwSignal<bool>,
    mcp: Async<McpStatusDto>,
    ai: Async<AiSettingsDto>,
    pull_rebase: Signal<bool>,
    /// Filtro de la tabla (lo cambian también las tarjetas de métricas).
    filter: RwSignal<RepoFilter>,
}

impl HomeData {
    fn ordered(&self) -> Vec<RecentRepositoryDto> {
        self.recents
            .data
            .with(|r| dashboard::order_repos(r.as_deref().unwrap_or_default()))
    }

    /// Repositorio «principal» para los accesos directos: el primer favorito o el más reciente.
    fn primary(&self) -> Option<String> {
        self.ordered().first().map(|r| r.path.clone())
    }
}

fn reduced_motion() -> bool {
    web_sys::window()
        .and_then(|w| {
            w.match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
        })
        .is_some_and(|m| m.matches())
}

/// Número que cuenta hacia su valor con un ease-out al cambiar.
#[component]
pub(crate) fn CountUp(#[prop(into)] value: Signal<u32>) -> impl IntoView {
    const STEPS: u32 = 24;
    let shown = RwSignal::new(0u32);
    let handle = StoredValue::new(None::<IntervalHandle>);
    Effect::new(move |_| {
        let target = value.get();
        if let Some(h) = handle.get_value() {
            h.clear();
        }
        let from = shown.get_untracked();
        if reduced_motion() || target <= from {
            shown.set(target);
            return;
        }
        let step = Rc::new(Cell::new(0u32));
        let h = set_interval_with_handle(
            move || {
                let n = step.get() + 1;
                step.set(n);
                shown.try_set(from + dashboard::count_up(target - from, n, STEPS));
                if n >= STEPS
                    && let Some(h) = handle.try_get_value().flatten()
                {
                    h.clear();
                }
            },
            Duration::from_millis(28),
        )
        .ok();
        handle.set_value(h);
    });
    on_cleanup(move || {
        if let Some(h) = handle.try_get_value().flatten() {
            h.clear();
        }
    });
    view! { <span class="count-up">{move || shown.get()}</span> }
}

/// Barras de actividad de los últimos días (crecen al aparecer).
#[component]
fn ActivityBars(days: Vec<u32>) -> impl IntoView {
    let max = days.iter().copied().max().unwrap_or(0).max(1);
    view! {
        <div class="dash-bars" aria-hidden="true">
            {days
                .into_iter()
                .enumerate()
                .map(|(i, c)| {
                    let pct = if c == 0 { 8 } else { 20 + c * 80 / max };
                    let level = if c == 0 { 0 } else { 1 + (c * 3 / max).min(3) };
                    view! {
                        <span
                            class=format!("dash-bar l{level}")
                            style=format!("--h: {pct}%; --i: {i}")
                        ></span>
                    }
                })
                .collect_view()}
        </div>
    }
}

fn require_repo(store: Store, repo: Option<String>) -> Option<String> {
    if repo.is_none() {
        store.toast(
            ToastKind::Info,
            t("app.repo_required_title"),
            Some(t("home.need_repo")),
        );
    }
    repo
}

/// Abre una carpeta: si es repo lo abre; si no, ofrece inicializarlo.
fn open_folder(store: Store, on_not_repo: Callback<String>) {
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
                on_not_repo.run(parent_dir(&dir));
            }
            Err(e) => store.report(&e, &t("projects.open_failed")),
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NewKind {
    Init,
    Clone,
    Scan,
}

/// Modal de «Añadir repositorio»: elige si abrir uno existente, clonar, crear o escanear.
#[component]
fn AddRepoDialog(
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_open: Callback<()>,
    #[prop(into)] on_new: Callback<NewKind>,
    /// F-24: ir a «Remotos SSH».
    #[prop(into)]
    on_ssh: Callback<()>,
) -> impl IntoView {
    let option = move |icon: &'static str,
                       tone: &'static str,
                       title: fn() -> String,
                       desc: fn() -> String,
                       action: Callback<()>| {
        view! {
            <button
                class=format!("add-repo-option {tone}")
                on:click=move |_| {
                    on_close.run(());
                    action.run(());
                }
            >
                <span class="add-repo-icon"><Icon name=icon /></span>
                <span class="add-repo-text">
                    <strong>{move || title()}</strong>
                    <span class="muted">{move || desc()}</span>
                </span>
                <Icon name="chevron-right" />
            </button>
        }
    };
    let new_cb = move |kind: NewKind| Callback::new(move |()| on_new.run(kind));
    view! {
        <Dialog
            title=Signal::derive(|| t("home.add_repository"))
            subtitle=Box::new(|| view! { <p class="muted">{move || t("home.add_subtitle")}</p> }.into_any())
            on_close=on_close
            width=520
        >
            <div class="add-repo-options">
                {option("folder", "t-open", || t("projects.open"), || t("home.add_open_desc"), on_open)}
                {option("download", "t-clone", || t("projects.clone"), || t("home.add_clone_desc"), new_cb(NewKind::Clone))}
                {option("sparkle", "t-create", || t("projects.create"), || t("home.add_create_desc"), new_cb(NewKind::Init))}
                {option("search", "t-scan", || t("projects.scan_folder_ellipsis"), || t("home.add_scan_desc"), new_cb(NewKind::Scan))}
                {option("server", "t-ssh", || t("ssh.add_option"), || t("ssh.add_option_desc"), on_ssh)}
            </div>
        </Dialog>
    }
}

// ───────────────────────────── Barra lateral ─────────────────────────────

#[component]
fn HomeNav(data: HomeData, #[prop(into)] on_add: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let section = store.home_section;
    let favorites_open = RwSignal::new(true);
    let item = move |target: HomeSection,
                     icon: &'static str,
                     label: String,
                     count: Option<Signal<usize>>| {
        let label_title = label.clone();
        view! {
            <button
                class=move || if section.get() == target { "home-nav-item current" } else { "home-nav-item" }
                aria-current=move || if section.get() == target { "page" } else { "false" }
                title=label_title
                on:click=move |_| section.set(target)
            >
                <span class="home-nav-icon"><Icon name=icon /></span>
                <span class="grow ellipsis">{label}</span>
                {count.map(|c| view! {
                    <Show when=move || { c.get() > 0 }>
                        <span class="home-nav-count">{move || c.get()}</span>
                    </Show>
                })}
            </button>
        }
    };
    let repo_count =
        Signal::derive(move || data.recents.data.with(|r| r.as_ref().map_or(0, Vec::len)));
    let pr_count = Signal::derive(move || data.prs.with(Vec::len));
    let issue_count = Signal::derive(move || data.issues.with(Vec::len));
    let favorites = move || {
        data.recents.data.with(|r| {
            r.as_deref()
                .unwrap_or_default()
                .iter()
                .filter(|r| r.favorite)
                .cloned()
                .collect::<Vec<_>>()
        })
    };
    view! {
        <aside class="home-nav" aria-label=move || t("home.nav_aria")>
            <div class="home-brand">
                <img class="home-brand-logo" src="/logo.png" alt="" />
                <span class="home-brand-name">"Arka " <span class="home-brand-accent">"Git"</span></span>
            </div>
            <nav class="home-nav-list">
                {move || item(HomeSection::Dashboard, "home", t("home.nav_dashboard"), None)}
                {move || item(HomeSection::Repositories, "layers", t("home.nav_repositories"), Some(repo_count))}
                {move || item(HomeSection::PullRequests, "pull-request", t("home.nav_prs"), Some(pr_count))}
                {move || item(HomeSection::Issues, "issue", t("home.nav_issues"), Some(issue_count))}
                {move || item(HomeSection::Ssh, "server", t("ssh.nav"), None)}
                <button class="home-nav-item" on:click=move |_| store.open_settings("ai")>
                    <span class="home-nav-icon"><Icon name="sparkle" /></span>
                    <span class="grow ellipsis">{move || t("home.nav_ai")}</span>
                </button>
            </nav>
            <div class="home-nav-sep"></div>
            <button
                class="home-nav-group"
                aria-expanded=move || favorites_open.get().to_string()
                on:click=move |_| favorites_open.update(|o| *o = !*o)
            >
                <span class="home-nav-icon"><Icon name="star" /></span>
                <span class="grow">{move || t("projects.favorites")}</span>
                <span class=move || if favorites_open.get() { "chev open" } else { "chev" }>
                    <Icon name="chevron-down" />
                </span>
            </button>
            <Show when=move || favorites_open.get()>
                <div class="home-favs">
                    {move || {
                        let favs = favorites();
                        if favs.is_empty() {
                            return view! { <p class="home-favs-empty">{move || t("home.no_favorites")}</p> }.into_any();
                        }
                        favs.into_iter()
                            .enumerate()
                            .map(|(i, r)| {
                                let path = r.path.clone();
                                view! {
                                    <button
                                        class="home-fav"
                                        style=format!("--i: {i}")
                                        title=r.path.clone()
                                        on:click=move |_| store.open_repo(&path)
                                    >
                                        <span class="home-fav-dot" style=format!("background: {}", hash_color(&r.name))></span>
                                        <span class="ellipsis">{r.name.clone()}</span>
                                    </button>
                                }
                            })
                            .collect_view()
                            .into_any()
                    }}
                </div>
            </Show>
            <div class="grow"></div>
            <button class="home-add" on:click=move |_| on_add.run(())>
                <Icon name="plus" /> {move || t("home.add_repository")}
            </button>
            <div class="home-status">
                {move || {
                    let running = data.mcp.data.with(|m| m.as_ref().is_some_and(|m| m.running));
                    view! {
                        <div class=if running { "home-status-row on" } else { "home-status-row" } title=move || t("home.mcp_hint")>
                            <span class="home-status-dot"></span>
                            <Icon name="plug" />
                            <span>{if running { t("home.mcp_on") } else { t("home.mcp_off") }}</span>
                        </div>
                    }
                }}
                <button class="home-ai" on:click=move |_| store.open_settings("ai") title=move || t("app.profile_menu_ai")>
                    <span class="home-ai-badge">"IA"</span>
                    <span class="grow ellipsis">
                        {move || {
                            data.ai.data.with(|ai| {
                                let active = ai.as_ref().and_then(|ai| {
                                    let kind = ai.active_provider?;
                                    ai.providers.iter().find(|p| p.kind == kind)
                                });
                                match active {
                                    Some(p) => format!(
                                        "{} · {}",
                                        p.label,
                                        p.model.clone().unwrap_or_else(|| p.default_model.clone())
                                    ),
                                    None => t("home.ai_not_configured"),
                                }
                            })
                        }}
                    </span>
                    <Icon name="chevron-right" />
                </button>
            </div>
        </aside>
    }
}

// ───────────────────────────── Tabla de repositorios ─────────────────────────────

#[component]
fn RepoRow(repo: RecentRepositoryDto, index: usize, data: HomeData) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo.path.clone());
    let snap = store.snapshot_value(&repo.path);
    let loading = store.snapshot_loading(&repo.path);
    let missing = move || snap.with(|s| s.as_ref().is_some_and(|s| !s.exists));
    let menu_open = RwSignal::new(false);
    let busy = RwSignal::new(None::<&'static str>);
    let favorite = repo.favorite;
    let open = move || {
        if !missing() {
            store.open_repo(&path.get_value());
        }
    };
    let run_network = move |action: &'static str| {
        menu_open.set(false);
        if busy.get_untracked().is_some() {
            return;
        }
        busy.set(Some(action));
        let target = path.get_value();
        spawn(async move {
            let result = if action == "fetch" {
                call(Fetch {
                    repo: target.clone(),
                    unattended: false,
                })
                .await
            } else {
                call(Pull {
                    repo: target.clone(),
                    rebase: data.pull_rebase.get_untracked(),
                    ff_only: false,
                })
                .await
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
            busy.try_set(None);
        });
    };
    let name = repo.name.clone();
    let initial = dashboard::initial(&repo.name);
    let color = hash_color(&repo.name);
    view! {
        <div
            class=move || {
                let mut c = String::from("home-repo-row");
                if missing() {
                    c.push_str(" missing");
                }
                if menu_open.get() {
                    c.push_str(" menu-open");
                }
                c
            }
            role="row"
            style=format!("--i: {}", index.min(12))
            on:click=move |_| open()
        >
            <span role="cell" class="dash-cell-star">
                <button
                    class=if favorite { "dash-star on" } else { "dash-star" }
                    aria-label=move || if favorite { t("projects.card_favorite_remove") } else { t("projects.card_favorite_add") }
                    title=move || if favorite { t("projects.card_favorite_remove") } else { t("projects.card_favorite_add") }
                    on:click=move |e| {
                        e.stop_propagation();
                        let path = path.get_value();
                        spawn(async move {
                            let _ = call(ToggleFavorite { path }).await;
                            data.recents.reload();
                        });
                    }
                >
                    <Icon name="star" />
                </button>
            </span>
            <span role="cell" class="dash-cell-repo">
                <span class="dash-avatar" style=format!("--c: {color}")>{initial}</span>
                <span class="dash-repo-text">
                    <button
                        class="dash-repo-name ellipsis"
                        aria-label=move || tf("projects.card_aria", &[("name", name.clone())])
                        on:click=move |e| {
                            e.stop_propagation();
                            open();
                        }
                    >
                        {repo.name.clone()}
                    </button>
                    <span class="dash-repo-path ellipsis mono" title=repo.path.clone()>{repo.path.clone()}</span>
                </span>
            </span>
            <span role="cell" class="dash-cell-branch">
                {move || {
                    let branch = snap.with(|s| s.as_ref().and_then(|s| s.branch.clone()));
                    let dirty = snap.with(|s| s.as_ref().map_or(0, |s| s.dirty_count));
                    branch.map(|b| view! {
                        <span class="dash-branch">
                            <Icon name="branch" /> <span class="ellipsis" title=b.clone()>{b.clone()}</span>
                            {(dirty > 0).then(|| view! { <span class="dash-dirty" title=move || t("projects.card_dirty")>{dirty}</span> })}
                        </span>
                    })
                }}
            </span>
            <span role="cell" class="dash-cell-last">
                {move || {
                    if missing() {
                        return view! { <span class="dash-missing">{move || t("home.missing")}</span> }.into_any();
                    }
                    let current = snap.get();
                    if current.is_none() && loading.get() {
                        return view! { <span class="dash-skeleton"></span> }.into_any();
                    }
                    match current.and_then(|s| s.last_commit) {
                        Some(c) => view! {
                            <span class="dash-last">
                                <span class="ellipsis" title=c.summary.clone()>{c.summary.clone()}</span>
                                <span class="muted">{relative_time(&c.date)}</span>
                            </span>
                        }
                            .into_any(),
                        None => view! { <span class="muted">{move || t("projects.card_no_commits")}</span> }.into_any(),
                    }
                }}
            </span>
            <span role="cell" class="dash-cell-state">
                {move || {
                    if missing() {
                        return view! { <span class="muted">"—"</span> }.into_any();
                    }
                    snap.with(|s| s.as_ref().map(|s| dashboard::last_days(&s.recent_activity, 14)))
                        .map_or_else(
                            || view! { <span class="dash-skeleton short"></span> }.into_any(),
                            |days| view! { <ActivityBars days=days /> }.into_any(),
                        )
                }}
            </span>
            <span role="cell" class="dash-cell-menu">
                <button
                    class=move || if menu_open.get() { "icon-btn active" } else { "icon-btn" }
                    aria-haspopup="menu"
                    aria-expanded=move || menu_open.get().to_string()
                    aria-label=move || t("projects.card_actions")
                    title=move || t("projects.card_actions")
                    on:click=move |e| {
                        e.stop_propagation();
                        menu_open.update(|o| *o = !*o);
                    }
                >
                    {move || if busy.get().is_some() {
                        view! { <span class="spinner"></span> }.into_any()
                    } else {
                        view! { <Icon name="more" /> }.into_any()
                    }}
                </button>
                <Show when=move || menu_open.get()>
                    <div class="dash-menu-backdrop" on:click=move |e| {
                        e.stop_propagation();
                        menu_open.set(false);
                    }></div>
                    <div class="dash-menu" role="menu" on:click=move |e| e.stop_propagation()>
                        <button role="menuitem" disabled=missing on:click=move |_| {
                            menu_open.set(false);
                            open();
                        }>
                            <Icon name="branch" /> {move || t("projects.card_open")}
                        </button>
                        <button role="menuitem" disabled=missing on:click=move |_| run_network("fetch")>
                            <Icon name="refresh" /> {move || t("projects.card_fetch")}
                        </button>
                        <button role="menuitem" disabled=missing on:click=move |_| run_network("pull")>
                            <Icon name="arrow-down" /> {move || t("projects.card_pull")}
                        </button>
                        <button role="menuitem" disabled=missing on:click=move |_| {
                            menu_open.set(false);
                            store.open_repo_terminal(&path.get_value());
                        }>
                            <Icon name="terminal" /> {move || t("home.terminal_integrated")}
                        </button>
                        <button role="menuitem" disabled=missing on:click=move |_| {
                            menu_open.set(false);
                            let cwd = path.get_value();
                            spawn(async move {
                                if let Err(e) = call(OpenSystemTerminal { cwd }).await {
                                    store.report(&e, &t("projects.terminal_failed"));
                                }
                            });
                        }>
                            <Icon name="computer" /> {move || t("projects.card_terminal")}
                        </button>
                        <button role="menuitem" disabled=missing on:click=move |_| {
                            menu_open.set(false);
                            let path = path.get_value();
                            spawn(async move {
                                if let Err(e) = call(ShowInFolder { path }).await {
                                    store.report(&e, &t("projects.folder_failed"));
                                }
                            });
                        }>
                            <Icon name="folder" /> {move || t("projects.card_explorer")}
                        </button>
                        <div class="dash-menu-sep"></div>
                        <button role="menuitem" class="danger" on:click=move |_| {
                            menu_open.set(false);
                            let path = path.get_value();
                            spawn(async move {
                                let _ = call(RemoveRecent { path }).await;
                                data.recents.reload();
                            });
                        }>
                            <Icon name="close" /> {move || t("projects.card_remove")}
                        </button>
                    </div>
                </Show>
            </span>
        </div>
    }
}

// ───────────────────────────── Continuar y primer arranque (#275) ─────────────────────────────

/// Un repositorio reciente con su rama y lo que tiene pendiente.
#[component]
fn ContinueItem(repo: RecentRepositoryDto) -> impl IntoView {
    let store = Store::get();
    let snap = store.snapshot_value(&repo.path);
    let path = StoredValue::new(repo.path.clone());
    let color = hash_color(&repo.name);
    let initial = dashboard::initial(&repo.name);
    let badge = |class: &'static str, text: String| {
        view! { <span class=format!("dash-pending {class}")>{text}</span> }
    };
    view! {
        <div role="listitem" class="dash-continue-cell">
            <button
                class="dash-continue-item"
                title=repo.path.clone()
                on:click=move |_| store.open_repo(&path.get_value())
            >
                <span class="dash-avatar" style=format!("--c: {color}") aria-hidden="true">{initial}</span>
                <span class="dash-continue-text">
                    <strong class="ellipsis">{repo.name.clone()}</strong>
                    <span class="dash-continue-branch ellipsis mono">
                        {move || snap.with(|s| s.as_ref().and_then(|s| s.branch.clone())).unwrap_or_default()}
                    </span>
                </span>
                <span class="dash-continue-pending">
                    {move || {
                        let Some(pending) = snap.with(|s| s.as_ref().map(dashboard::Pending::of)) else {
                            return view! { <span class="dash-skeleton short"></span> }.into_any();
                        };
                        if pending.is_clean() {
                            return badge("ok", t("home.pending_clean")).into_any();
                        }
                        view! {
                            {(pending.dirty > 0).then(|| badge("warn", tf("home.pending_dirty", &[("n", pending.dirty.to_string())])))}
                            {(pending.behind > 0).then(|| badge("accent", tf("home.pending_behind", &[("n", pending.behind.to_string())])))}
                            {(pending.ahead > 0).then(|| badge("accent", tf("home.pending_ahead", &[("n", pending.ahead.to_string())])))}
                        }
                            .into_any()
                    }}
                </span>
            </button>
        </div>
    }
}

/// Primer arranque: sin repositorios, Inicio es un estado vacío con las tres formas de empezar.
#[component]
fn FirstRun(
    #[prop(into)] on_new: Callback<NewKind>,
    #[prop(into)] on_open: Callback<()>,
) -> impl IntoView {
    let button = move |action: HeaderAction, primary: bool| {
        let (icon, label): (&'static str, fn() -> String) = match action {
            HeaderAction::Clone => ("download", || t("projects.clone")),
            HeaderAction::Scan => ("search", || t("projects.scan_folder_ellipsis")),
            _ => ("folder", || t("projects.open")),
        };
        view! {
            <button
                class=if primary { "btn primary" } else { "btn" }
                on:click=move |_| match action {
                    HeaderAction::Clone => on_new.run(NewKind::Clone),
                    HeaderAction::Scan => on_new.run(NewKind::Scan),
                    _ => on_open.run(()),
                }
            >
                <Icon name=icon /> {move || label()}
            </button>
        }
    };
    view! {
        <div class="home-first-run">
            <h1 class="sr-only">{move || t("home.nav_dashboard")}</h1>
            <Empty icon="folder" title=Signal::derive(|| t("projects.empty_title"))>
                <span>{move || t("projects.empty_body")}</span>
                <div class="row empty-actions">
                    {empty_actions()
                        .into_iter()
                        .enumerate()
                        .map(|(i, action)| button(action, i == 0))
                        .collect_view()}
                </div>
            </Empty>
        </div>
    }
}

// ───────────────────────────── Dashboard ─────────────────────────────

#[component]
fn Dashboard(
    data: HomeData,
    #[prop(into)] on_new: Callback<NewKind>,
    #[prop(into)] on_open: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let section = store.home_section;
    let new_open = RwSignal::new(false);
    let done = RwSignal::new(HashSet::<String>::new());

    let count_dirty = Signal::derive(move || {
        data.snaps
            .with(|s| s.iter().filter(|s| s.exists && s.dirty_count > 0).count() as u32)
    });
    let count_repos = Signal::derive(move || {
        data.recents
            .data
            .with(|r| r.as_ref().map_or(0, Vec::len) as u32)
    });
    let count_prs = Signal::derive(move || data.prs.with(Vec::len) as u32);
    let count_issues = Signal::derive(move || data.issues.with(Vec::len) as u32);
    let count_review = Signal::derive(move || {
        data.prs
            .with(|p| p.iter().filter(|p| dashboard::needs_review(&p.pr)).count() as u32)
    });
    let gh_ok = move || data.gh_ready.get() == Some(true);

    let rows = move || {
        let filter = data.filter.get();
        data.ordered()
            .into_iter()
            .filter(|r| {
                let snap = store.snapshot_value(&r.path).get();
                dashboard::matches_filter(filter, r.favorite, snap.as_ref())
            })
            .collect::<Vec<_>>()
    };

    // Solo cambia cuando cambia la lista, no con cada snapshot que llega.
    let continue_list = Memo::new(move |_| {
        data.recents.data.with(|r| {
            data.snaps.with(|s| {
                dashboard::continue_repos(
                    r.as_deref().unwrap_or_default(),
                    s,
                    dashboard::CONTINUE_LIMIT,
                )
            })
        })
    });

    let memory_pct = Signal::derive(move || {
        data.memory.with(|m| {
            let ready = m
                .iter()
                .filter(|(_, _, s)| dashboard::memory_ready(s))
                .count();
            dashboard::coverage_percent(ready, m.len())
        })
    });

    let filter_chip = move |target: RepoFilter, label: String, dot: Option<&'static str>| {
        view! {
            <button
                class=move || if data.filter.get() == target { "dash-chip active" } else { "dash-chip" }
                aria-pressed=move || (data.filter.get() == target).to_string()
                on:click=move |_| data.filter.set(target)
            >
                {dot.map(|d| view! { <span class=format!("dash-chip-dot {d}")></span> })}
                {label}
            </button>
        }
    };

    view! {
        <div class="home-dash">
            <h1 class="sr-only">{move || t("home.nav_dashboard")}</h1>

            // ── Continuar (#275): los últimos repositorios y lo que tienen pendiente ──
            <section class="dash-panel dash-continue dash-in" style="--i: 0" aria-labelledby="dash-continue-title">
                <header class="dash-panel-head">
                    <h2 id="dash-continue-title">{move || t("home.continue")}</h2>
                </header>
                <div class="dash-continue-list" role="list">
                    {move || {
                        continue_list
                            .get()
                            .into_iter()
                            .map(|r| view! { <ContinueItem repo=r /> })
                            .collect_view()
                    }}
                </div>
            </section>

            // ── Estadísticas en una fila ──
            <div class="dash-stats dash-in" style="--i: 1" role="group" aria-label=move || t("home.stats_aria")>
                <button class="dash-stat" on:click=move |_| section.set(HomeSection::Repositories)>
                    <span class="dash-stat-icon"><Icon name="layers" /></span>
                    <strong><CountUp value=count_repos /></strong>
                    <span class="dash-stat-label">{move || t("home.stat_repos")}</span>
                </button>
                <button class="dash-stat" on:click=move |_| section.set(HomeSection::PullRequests)
                    title=move || if gh_ok() { String::new() } else { t("home.gh_needed") }>
                    <span class="dash-stat-icon"><Icon name="pull-request" /></span>
                    <strong>{move || if gh_ok() { view! { <CountUp value=count_prs /> }.into_any() } else { view! { <span>"—"</span> }.into_any() }}</strong>
                    <span class="dash-stat-label">{move || t("home.nav_prs")}</span>
                </button>
                <button class="dash-stat" on:click=move |_| section.set(HomeSection::Issues)
                    title=move || if gh_ok() { String::new() } else { t("home.gh_needed") }>
                    <span class="dash-stat-icon"><Icon name="issue" /></span>
                    <strong>{move || if gh_ok() { view! { <CountUp value=count_issues /> }.into_any() } else { view! { <span>"—"</span> }.into_any() }}</strong>
                    <span class="dash-stat-label">{move || t("home.stat_issues")}</span>
                </button>
                <button class="dash-stat warn" on:click=move |_| data.filter.set(RepoFilter::Dirty)>
                    <span class="dash-stat-icon"><Icon name="refresh" /></span>
                    <strong><CountUp value=count_dirty /></strong>
                    <span class="dash-stat-label">{move || t("home.stat_dirty")}</span>
                </button>
                <button class="dash-stat" on:click=move |_| section.set(HomeSection::PullRequests)>
                    <span class="dash-stat-icon"><Icon name="rocket" /></span>
                    <strong>{move || if gh_ok() { view! { <CountUp value=count_review /> }.into_any() } else { view! { <span>"—"</span> }.into_any() }}</strong>
                    <span class="dash-stat-label">{move || t("home.stat_review")}</span>
                </button>
            </div>

            // ── Repositorios ──
            <section class="dash-panel dash-repos dash-in" style="--i: 6">
                <header class="dash-panel-head">
                    <h2>{move || t("home.nav_repositories")}</h2>
                    <div class="dash-chips" role="group" aria-label=move || t("projects.quick_filters_aria")>
                        {move || filter_chip(RepoFilter::All, t("projects.quick_all"), None)}
                        {move || filter_chip(RepoFilter::Favorites, t("projects.favorites"), None)}
                        {move || filter_chip(RepoFilter::Dirty, t("home.filter_dirty"), Some("warn"))}
                        {move || filter_chip(RepoFilter::Inactive, t("home.filter_inactive"), Some("idle"))}
                    </div>
                    <div class="grow"></div>
                    <div class="dash-new-wrap">
                        <button class="btn primary dash-new" aria-haspopup="menu" aria-expanded=move || new_open.get().to_string()
                            on:click=move |_| new_open.update(|o| *o = !*o)>
                            <Icon name="plus" /> {move || t("home.new")}
                        </button>
                        <Show when=move || new_open.get()>
                            <div class="dash-menu-backdrop" on:click=move |_| new_open.set(false)></div>
                            <div class="dash-menu right" role="menu">
                                <button role="menuitem" on:click=move |_| { new_open.set(false); on_open.run(()); }>
                                    <Icon name="folder" /> {move || t("projects.open")}
                                </button>
                                <button role="menuitem" on:click=move |_| { new_open.set(false); on_new.run(NewKind::Clone); }>
                                    <Icon name="download" /> {move || t("projects.clone")}
                                </button>
                                <button role="menuitem" on:click=move |_| { new_open.set(false); on_new.run(NewKind::Init); }>
                                    <Icon name="sparkle" /> {move || t("projects.create")}
                                </button>
                                <button role="menuitem" on:click=move |_| { new_open.set(false); on_new.run(NewKind::Scan); }>
                                    <Icon name="search" /> {move || t("projects.scan_folder_ellipsis")}
                                </button>
                            </div>
                        </Show>
                    </div>
                </header>
                <div class="dash-table" role="table" aria-label=move || t("home.nav_repositories")>
                    <div class="dash-table-head" role="row">
                        <span role="columnheader"></span>
                        <span role="columnheader">{move || t("home.col_repo")}</span>
                        <span role="columnheader">{move || t("common.branch")}</span>
                        <span role="columnheader">{move || t("home.col_last")}</span>
                        <span role="columnheader">{move || t("home.col_state")}</span>
                        <span role="columnheader"></span>
                    </div>
                    {move || {
                        let list = rows();
                        if list.is_empty() {
                            let none = data.recents.data.with(|r| r.as_ref().is_none_or(Vec::is_empty));
                            return view! {
                                <div class="dash-empty">
                                    <Icon name="folder" />
                                    <span>{if none { t("projects.empty_body") } else { t("projects.empty_filtered") }}</span>
                                </div>
                            }
                                .into_any();
                        }
                        list.into_iter()
                            .enumerate()
                            .map(|(i, r)| view! { <RepoRow repo=r index=i data=data /> })
                            .collect_view()
                            .into_any()
                    }}
                </div>
            </section>

            // ── Columna derecha ──
            <aside class="dash-side">
                <section class="dash-panel dash-in" style="--i: 2">
                    <header class="dash-panel-head">
                        <h2>{move || t("home.activity")}</h2>
                    </header>
                    {move || {
                        let feed: Vec<ActivityItem> = data.snaps.with(|s| dashboard::activity_feed(s, 5));
                        if feed.is_empty() {
                            return view! { <p class="dash-muted-block">{move || t("home.activity_empty")}</p> }.into_any();
                        }
                        feed.into_iter()
                            .enumerate()
                            .map(|(i, item)| {
                                let path = item.repo_path.clone();
                                view! {
                                    <button class="dash-feed-item" style=format!("--i: {i}") on:click=move |_| store.open_repo(&path)>
                                        <span class="dash-feed-icon"><Icon name="commit" /></span>
                                        <span class="dash-feed-text">
                                            <strong class="ellipsis">{tf("home.commit_in", &[("repo", item.repo_name.clone())])}</strong>
                                            <span class="muted ellipsis" title=item.summary.clone()>{item.summary.clone()}</span>
                                        </span>
                                        <span class="dash-feed-time">{relative_time(&item.date)}</span>
                                    </button>
                                }
                            })
                            .collect_view()
                            .into_any()
                    }}
                </section>

                <section class="dash-panel dash-in" style="--i: 3">
                    <header class="dash-panel-head">
                        <h2>{move || t("home.nav_prs")}</h2>
                        <div class="grow"></div>
                        <button class="dash-link" on:click=move |_| section.set(HomeSection::PullRequests)>
                            {move || t("home.see_all")} <Icon name="chevron-right" />
                        </button>
                    </header>
                    {move || {
                        if data.gh_ready.get() == Some(false) {
                            return view! { <p class="dash-muted-block">{move || t("home.gh_needed")}</p> }.into_any();
                        }
                        let prs = data.prs.get();
                        if prs.is_empty() {
                            return if data.remote_loading.get() {
                                view! { <div class="dash-skeleton block"></div> }.into_any()
                            } else {
                                view! { <p class="dash-muted-block">{move || t("home.no_prs")}</p> }.into_any()
                            };
                        }
                        prs.into_iter().take(3).enumerate().map(|(i, p)| view! { <PrItem item=p index=i /> }).collect_view().into_any()
                    }}
                </section>

                <section class="dash-panel dash-in" style="--i: 4">
                    <header class="dash-panel-head">
                        <h2 class="dash-ai-title"><Icon name="lightbulb" /> {move || t("home.tasks")}</h2>
                    </header>
                    {move || {
                        let unindexed: Vec<(String, String)> = data.memory.with(|m| {
                            m.iter()
                                .filter(|(_, _, s)| s.enabled && s.indexed_rev.is_none())
                                .map(|(p, n, _)| (p.clone(), n.clone()))
                                .collect()
                        });
                        let tasks = data.snaps.with(|s| data.prs.with(|p| dashboard::suggestions(s, p, &unindexed, 5)));
                        if tasks.is_empty() {
                            let repos = data.recents.data.with(|r| r.as_ref().map(Vec::len));
                            return match dashboard::tasks_empty(repos) {
                                TasksEmpty::Loading => view! { <div class="dash-skeleton block"></div> }.into_any(),
                                TasksEmpty::NoRepos => view! {
                                    <p class="dash-muted-block">
                                        <button class="dash-link" on:click=move |_| on_open.run(())>
                                            <Icon name="plus" /> {move || t("home.tasks_no_repos")}
                                        </button>
                                    </p>
                                }
                                    .into_any(),
                                TasksEmpty::AllDone => view! { <p class="dash-muted-block">{move || t("home.tasks_empty")}</p> }.into_any(),
                            };
                        }
                        tasks.into_iter().enumerate().map(|(i, task)| view! { <TaskItem task=task index=i done=done /> }).collect_view().into_any()
                    }}
                </section>
            </aside>

            // ── Memoria ──
            <section class="dash-panel dash-memory dash-in" style="--i: 7">
                <span class="dash-memory-icon"><Icon name="memory" /></span>
                <div class="dash-memory-text">
                    <h2>{move || t("home.memory_title")}</h2>
                    <p class="muted">{move || t("home.memory_subtitle")}</p>
                </div>
                <div class="dash-memory-progress">
                    <div class="row">
                        <span class="muted">{move || t("home.memory_global")}</span>
                        <strong>{move || format!("{} %", memory_pct.get())}</strong>
                        <span class="grow"></span>
                        <span class="muted">
                            {move || {
                                data.memory.with(|m| {
                                    let ready = m.iter().filter(|(_, _, s)| dashboard::memory_ready(s)).count();
                                    tf("home.memory_ready", &[("ready", ready.to_string()), ("total", m.len().to_string())])
                                })
                            }}
                        </span>
                    </div>
                    <div class=move || if data.memory_loading.get() { "dash-progress loading" } else { "dash-progress" }>
                        <span style=move || format!("width: {}%", memory_pct.get())></span>
                    </div>
                </div>
                <button
                    class="btn dash-memory-btn"
                    on:click=move |_| {
                        let target = data.memory.with(|m| {
                            m.iter()
                                .find(|(_, _, s)| !dashboard::memory_ready(s))
                                .or_else(|| m.first())
                                .map(|(p, _, _)| p.clone())
                        });
                        if let Some(repo) = require_repo(store, target.or_else(|| data.primary())) {
                            store.open_repo_view(&repo, RepoView::Memory);
                        }
                    }
                >
                    {move || t("home.memory_open")} <Icon name="chevron-right" />
                </button>
            </section>
        </div>
    }
}

#[component]
fn PrItem(item: RepoPr, index: usize) -> impl IntoView {
    let store = Store::get();
    let state = dashboard::check_state(&item.pr.checks);
    let path = item.repo_path.clone();
    let icon = match state {
        CheckState::Passing => "check",
        CheckState::Failing => "close",
        CheckState::Pending => "eye",
        CheckState::None => "minus",
    };
    view! {
        <button class="dash-pr" style=format!("--i: {index}") on:click=move |_| store.open_repo_view(&path, RepoView::GitHub)>
            <span class="dash-pr-icon"><Icon name="pull-request" /></span>
            <strong class="dash-pr-num">{format!("#{}", item.pr.number)}</strong>
            <span class="dash-pr-text">
                <span class="ellipsis">{item.repo_name.clone()}</span>
                <span class="muted ellipsis" title=item.pr.title.clone()>{item.pr.title.clone()}</span>
            </span>
            <span class=format!("dash-check {}", state.class())><Icon name=icon /></span>
            <Icon name="chevron-right" />
        </button>
    }
}

#[component]
fn TaskItem(task: Suggestion, index: usize, done: RwSignal<HashSet<String>>) -> impl IntoView {
    let store = Store::get();
    let key = task.key();
    let key_check = key.clone();
    let is_done = Signal::derive(move || done.with(|d| d.contains(&key_check)));
    let label = match &task {
        Suggestion::ReviewPr {
            repo_name, number, ..
        } => tf(
            "home.task_review_pr",
            &[("n", number.to_string()), ("repo", repo_name.clone())],
        ),
        Suggestion::Commit {
            repo_name, files, ..
        } => tf(
            "home.task_commit",
            &[("n", files.to_string()), ("repo", repo_name.clone())],
        ),
        Suggestion::Pull {
            repo_name, behind, ..
        } => tf(
            "home.task_pull",
            &[("n", behind.to_string()), ("repo", repo_name.clone())],
        ),
        Suggestion::Push {
            repo_name, ahead, ..
        } => tf(
            "home.task_push",
            &[("n", ahead.to_string()), ("repo", repo_name.clone())],
        ),
        Suggestion::IndexMemory { repo_name, .. } => {
            tf("home.task_memory", &[("repo", repo_name.clone())])
        }
    };
    // #272: pull y push no se ejecutan desde aquí: se abre la vista previa de sus commits.
    let act = {
        let repo = task.repo_path().to_string();
        let action = task.action();
        move || match action.clone() {
            SuggestionAction::Open(view) => store.open_repo_view(&repo, view),
            SuggestionAction::Compare { base, compared } => {
                store.open_repo(&repo);
                store.request_compare(&repo, Some(base), Some(compared));
            }
        }
    };
    let reason = task.reason();
    let label_title = label.clone();
    view! {
        <div class=move || if is_done.get() { "dash-task done" } else { "dash-task" } style=format!("--i: {index}")>
            <input
                type="checkbox"
                aria-label=label_title.clone()
                prop:checked=is_done
                on:change=move |_| {
                    let key = key.clone();
                    done.update(|d| {
                        if !d.remove(&key) {
                            d.insert(key);
                        }
                    });
                }
            />
            <span class=format!("dash-task-icon {}", reason.class()) aria-hidden="true"><Icon name=reason.icon() /></span>
            <button class="dash-task-text ellipsis" title=label_title on:click=move |_| act()>{label}</button>
        </div>
    }
}

// ───────────────────────────── Listas de PRs e issues ─────────────────────────────

#[component]
fn PullRequestList(data: HomeData) -> impl IntoView {
    let store = Store::get();
    view! {
        <div class="home-list">
            <header class="home-list-head dash-in">
                <h1>{move || t("home.nav_prs")}</h1>
                <p class="muted">{move || t("home.prs_subtitle")}</p>
            </header>
            {move || {
                if data.gh_ready.get() == Some(false) {
                    return view! { <div class="dash-empty"><Icon name="cloud" /><span>{move || t("home.gh_needed")}</span></div> }.into_any();
                }
                let prs = data.prs.get();
                if prs.is_empty() {
                    return if data.remote_loading.get() {
                        view! { <div class="dash-empty"><span class="spinner"></span><span>{move || t("home.loading_remote")}</span></div> }.into_any()
                    } else {
                        view! { <div class="dash-empty"><Icon name="pull-request" /><span>{move || t("home.no_prs")}</span></div> }.into_any()
                    };
                }
                prs.into_iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let path = p.repo_path.clone();
                        let url = p.pr.url.clone();
                        let state = dashboard::check_state(&p.pr.checks);
                        view! {
                            <div class="home-list-row dash-in" style=format!("--i: {}", i.min(12))>
                                <span class="dash-pr-icon"><Icon name="pull-request" /></span>
                                <button class="home-list-main" on:click=move |_| store.open_repo_view(&path, RepoView::GitHub)>
                                    <strong class="ellipsis">{format!("#{} · {}", p.pr.number, p.pr.title)}</strong>
                                    <span class="muted ellipsis">
                                        {format!("{} · {} → {} · @{} · {}", p.repo_name, p.pr.head_ref, p.pr.base_ref, p.pr.author, relative_time(&p.pr.updated_at))}
                                    </span>
                                </button>
                                {p.pr.is_draft.then(|| view! { <span class="badge">{move || t("home.draft")}</span> })}
                                {dashboard::needs_review(&p.pr).then(|| view! { <span class="badge warn">{move || t("home.stat_review")}</span> })}
                                <span class=format!("dash-check {}", state.class())>
                                    {match state {
                                        CheckState::Passing => view! { <Icon name="check" /> }.into_any(),
                                        CheckState::Failing => view! { <Icon name="close" /> }.into_any(),
                                        CheckState::Pending => view! { <Icon name="eye" /> }.into_any(),
                                        CheckState::None => view! { <Icon name="minus" /> }.into_any(),
                                    }}
                                </span>
                                <button class="icon-btn" title=move || t("home.open_github") aria-label=move || t("home.open_github")
                                    on:click=move |_| {
                                        let url = url.clone();
                                        spawn(async move { let _ = call(OpenExternal { url }).await; });
                                    }>
                                    <Icon name="external" />
                                </button>
                            </div>
                        }
                    })
                    .collect_view()
                    .into_any()
            }}
        </div>
    }
}

#[component]
fn IssueList(data: HomeData) -> impl IntoView {
    let store = Store::get();
    view! {
        <div class="home-list">
            <header class="home-list-head dash-in">
                <h1>{move || t("home.nav_issues")}</h1>
                <p class="muted">{move || t("home.issues_subtitle")}</p>
            </header>
            {move || {
                if data.gh_ready.get() == Some(false) {
                    return view! { <div class="dash-empty"><Icon name="cloud" /><span>{move || t("home.gh_needed")}</span></div> }.into_any();
                }
                let issues = data.issues.get();
                if issues.is_empty() {
                    return if data.remote_loading.get() {
                        view! { <div class="dash-empty"><span class="spinner"></span><span>{move || t("home.loading_remote")}</span></div> }.into_any()
                    } else {
                        view! { <div class="dash-empty"><Icon name="issue" /><span>{move || t("home.no_issues")}</span></div> }.into_any()
                    };
                }
                issues
                    .into_iter()
                    .enumerate()
                    .map(|(i, it)| {
                        let path = it.repo_path.clone();
                        let url = it.issue.url.clone();
                        view! {
                            <div class="home-list-row dash-in" style=format!("--i: {}", i.min(12))>
                                <span class="dash-issue-icon"><Icon name="issue" /></span>
                                <button class="home-list-main" on:click=move |_| store.open_repo_view(&path, RepoView::GitHub)>
                                    <strong class="ellipsis">{format!("#{} · {}", it.issue.number, it.issue.title)}</strong>
                                    <span class="muted ellipsis">
                                        {format!("{} · @{} · {}", it.repo_name, it.issue.author, relative_time(&it.issue.updated_at))}
                                    </span>
                                </button>
                                {it.issue.labels.iter().take(3).map(|l| view! { <span class="badge">{l.clone()}</span> }).collect_view()}
                                <button class="icon-btn" title=move || t("home.open_github") aria-label=move || t("home.open_github")
                                    on:click=move |_| {
                                        let url = url.clone();
                                        spawn(async move { let _ = call(OpenExternal { url }).await; });
                                    }>
                                    <Icon name="external" />
                                </button>
                            </div>
                        }
                    })
                    .collect_view()
                    .into_any()
            }}
        </div>
    }
}

// ───────────────────────────── Pantalla ─────────────────────────────

#[component]
pub fn Home() -> impl IntoView {
    let store = Store::get();
    store.refresh_project_snapshots();
    let recents = use_async(|| call(WorkspaceRecents));
    let settings = use_async(|| call(GetSettings));
    let mcp = use_async(|| call(McpStatus));
    let ai = use_async(|| call(AiSettings));

    // Snapshots de todos los recientes (la cola del store limita a 4 procesos git).
    Effect::new(move |_| {
        store.project_tick().track();
        recents.data.with(|r| {
            for repo in r.as_deref().unwrap_or_default() {
                store.ensure_snapshot(&repo.path);
            }
        });
    });
    let snaps = Memo::new(move |_| {
        recents.data.with(|r| {
            r.as_deref()
                .unwrap_or_default()
                .iter()
                .filter_map(|repo| store.snapshot_value(&repo.path).get())
                .collect::<Vec<_>>()
        })
    });

    let data = HomeData {
        recents,
        snaps,
        gh_ready: RwSignal::new(None),
        prs: RwSignal::new(Vec::new()),
        issues: RwSignal::new(Vec::new()),
        remote_loading: RwSignal::new(false),
        memory: RwSignal::new(Vec::new()),
        memory_loading: RwSignal::new(false),
        mcp,
        ai,
        pull_rebase: Signal::derive(move || {
            settings
                .data
                .with(|s| s.as_ref().is_some_and(|s| s.pull_mode == PullMode::Rebase))
        }),
        filter: RwSignal::new(RepoFilter::All),
    };

    // PRs, issues y memoria de los repos más relevantes (favoritos primero).
    let generation = StoredValue::new(0u64);
    let targets_key = Memo::new(move |_| {
        data.ordered()
            .into_iter()
            .take(REMOTE_QUERY_LIMIT)
            .map(|r| (r.path, r.name))
            .collect::<Vec<_>>()
    });
    Effect::new(move |_| {
        let targets = targets_key.get();
        if data.recents.data.with(Option::is_none) {
            return;
        }
        let id = generation.with_value(|g| g + 1);
        generation.set_value(id);
        let current = move || generation.try_with_value(|g| *g) == Some(id);

        let memory_targets = targets.clone();
        data.memory_loading.set(true);
        spawn(async move {
            let mut out = Vec::new();
            for (path, name) in memory_targets {
                if let Ok(status) = call(MemoryStatus { repo: path.clone() }).await {
                    out.push((path, name, status));
                }
            }
            if current() {
                data.memory.try_set(out);
                data.memory_loading.try_set(false);
            }
        });

        data.remote_loading.set(true);
        spawn(async move {
            let ready = call(GhStatus)
                .await
                .is_ok_and(|s| s.installed && s.authenticated);
            if !current() {
                return;
            }
            data.gh_ready.try_set(Some(ready));
            if !ready {
                data.prs.try_set(Vec::new());
                data.issues.try_set(Vec::new());
                data.remote_loading.try_set(false);
                return;
            }
            let mut prs = Vec::new();
            let mut issues = Vec::new();
            for (path, name) in targets {
                if let Ok(list) = call(GhPullRequests { repo: path.clone() }).await {
                    prs.extend(list.into_iter().map(|pr| RepoPr {
                        repo_path: path.clone(),
                        repo_name: name.clone(),
                        pr,
                    }));
                }
                if let Ok(list) = call(GhIssues { repo: path.clone() }).await {
                    issues.extend(list.into_iter().map(|issue| RepoIssue {
                        repo_path: path.clone(),
                        repo_name: name.clone(),
                        issue,
                    }));
                }
                if !current() {
                    return;
                }
                // Resultados parciales: el dashboard se llena a medida que llegan.
                data.prs.try_set(dashboard::sort_prs(prs.clone()));
            }
            issues.sort_by(|a, b| b.issue.updated_at.cmp(&a.issue.updated_at));
            data.issues.try_set(issues);
            data.remote_loading.try_set(false);
        });
    });

    // Memo: el dashboard no se vuelve a montar con cada recarga de los recientes.
    let first_run = Memo::new(move |_| {
        dashboard::is_first_run(recents.data.with(|r| r.as_ref().map(Vec::len)))
    });
    let new_kind = RwSignal::new(None::<NewKind>);
    let init_dir = RwSignal::new(None::<String>);
    let add_open = RwSignal::new(false);
    let open_folder_cb = Callback::new(move |()| {
        open_folder(
            store,
            Callback::new(move |dir: String| {
                init_dir.set(Some(dir));
                new_kind.set(Some(NewKind::Init));
            }),
        );
    });

    view! {
        <div class="home">
            <HomeNav data=data on_add=move |()| add_open.set(true) />
            <div class="home-content">
                {move || match store.home_section.get() {
                    HomeSection::Dashboard if first_run.get() => view! {
                        <FirstRun
                            on_new=move |kind| {
                                init_dir.set(None);
                                new_kind.set(Some(kind));
                            }
                            on_open=open_folder_cb
                        />
                    }
                        .into_any(),
                    HomeSection::Dashboard => view! {
                        <Dashboard
                            data=data
                            on_new=move |kind| {
                                init_dir.set(None);
                                new_kind.set(Some(kind));
                            }
                            on_open=open_folder_cb
                        />
                    }
                        .into_any(),
                    HomeSection::Repositories => view! { <Projects /> }.into_any(),
                    HomeSection::PullRequests => view! { <PullRequestList data=data /> }.into_any(),
                    HomeSection::Issues => view! { <IssueList data=data /> }.into_any(),
                    HomeSection::Ssh => view! { <SshScreen /> }.into_any(),
                }}
            </div>
            <Show when=move || add_open.get()>
                <AddRepoDialog
                    on_close=move |()| add_open.set(false)
                    on_open=open_folder_cb
                    on_new=move |kind| {
                        init_dir.set(None);
                        new_kind.set(Some(kind));
                    }
                    on_ssh=move |()| store.home_section.set(HomeSection::Ssh)
                />
            </Show>
            {move || match new_kind.get() {
                Some(NewKind::Init) => view! {
                    <InitWizard
                        initial_dir=init_dir.get_untracked().unwrap_or_default()
                        on_close=move |()| {
                            new_kind.set(None);
                            recents.reload();
                        }
                    />
                }
                    .into_any(),
                Some(NewKind::Clone) => view! {
                    <CloneWizard on_close=move |()| {
                        new_kind.set(None);
                        recents.reload();
                    } />
                }
                    .into_any(),
                Some(NewKind::Scan) => view! {
                    <ScanFolderWizard
                        on_close=move |()| new_kind.set(None)
                        on_added=move |_| recents.reload()
                    />
                }
                    .into_any(),
                None => ().into_any(),
            }}
        </div>
    }
}
