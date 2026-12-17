//! Inicio: dashboard del espacio de trabajo con navegación lateral.
//!
//! Reúne en una pantalla el estado real de los repositorios recientes (snapshots perezosos
//! de F-19.7), las PRs e issues abiertas en GitHub (`gh`), y el estado del MCP y de la IA. La lógica de agregación vive en [`crate::dashboard`].

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use arka_contract::{
    AiSettings, AiSettingsDto, Fetch, GetSettings, GhIssues, GhPullRequests, GhStatus, IssueDto,
    McpStatus, McpStatusDto, OpenExternal, OpenSystemTerminal, ProjectSnapshotDto, Pull, PullMode,
    RecentRepositoryDto, RemoveRecent, ShowInFolder, ToggleFavorite, VcHistory, WorkspaceRecents,
};
use leptos::prelude::*;

use super::add_repo::open_folder;
use super::projects::Projects;
use super::ssh::SshScreen;
use crate::add_repo_flow::AddRepoStep;
use crate::components::ui::Empty;
use crate::dashboard::{
    self, ActivityItem, CheckState, REMOTE_QUERY_LIMIT, RepoFilter, RepoPr, Suggestion,
    SuggestionAction, TasksEmpty,
};
use crate::format::{basename, hash_color};
use crate::i18n::{t, tf, tp};
use crate::icons::Icon;
use crate::ipc::call;
use crate::project_cards::{HeaderAction, empty_actions};
use crate::store::{HomeSection, RepoView, Store};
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
    mcp: Async<McpStatusDto>,
    ai: Async<AiSettingsDto>,
    pull_rebase: Signal<bool>,
    /// Filtro de la tabla.
    filter: RwSignal<RepoFilter>,
}

impl HomeData {
    fn ordered(&self) -> Vec<RecentRepositoryDto> {
        self.recents
            .data
            .with(|r| dashboard::order_repos(r.as_deref().unwrap_or_default()))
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
            <button class="home-add" aria-label=move || t("home.add_repository") title=move || t("home.add_repository") on:click=move |_| on_add.run(())>
                <Icon name="plus" /> <span>{move || t("home.add_repository")}</span>
            </button>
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
                                let snapshot = store.snapshot_value(&path);
                                view! {
                                    <button
                                        class="home-fav"
                                        style=format!("--i: {i}")
                                        title=r.path.clone()
                                        on:click=move |_| store.open_repo(&path)
                                    >
                                        <span class="fav-initial" style=format!("--c: {}", hash_color(&r.name))>{dashboard::initial(&r.name)}</span>
                                        <span class="fav-name">
                                            <strong class="ellipsis">{r.name.clone()}</strong>
                                            {move || snapshot.with(|s| s.as_ref().and_then(|s| s.branch.clone())).map(|branch| view! {
                                                <small class="ellipsis"><Icon name="branch" /> {branch}</small>
                                            })}
                                        </span>
                                    </button>
                                }
                            })
                            .collect_view()
                            .into_any()
                    }}
                </div>
            </Show>
            <div class="grow"></div>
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
        let rebase = data.pull_rebase.get_untracked();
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
                    rebase,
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
                                if let Err(e) = call(RemoveRecent { path }).await {
                                    store.report(&e, &t("projects.remove_failed"));
                                }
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
fn HistoryPreview(repo: String) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let history = use_async(move || {
        store.project_tick().track();
        call(VcHistory {
            repo: path.get_value(),
            filter: Default::default(),
            skip: 0,
            limit: 12,
        })
    });
    view! {
        {move || {
            if history.loading.get() && history.data.with(Option::is_none) {
                return view! { <span class="dash-skeleton block"></span> }.into_any();
            }
            let Some(page) = history.data.get().filter(|p| !p.rows.is_empty()) else {
                return ().into_any();
            };
            let rows = &page.rows[..page.rows.len().min(12)];
            let lanes = rows.iter().map(|r| r.lane).max().unwrap_or_default();
            let point = |index: usize| {
                let x = 480 - index * 440 / rows.len().saturating_sub(1).max(1);
                let y = 75.0 + (rows[index].lane as f64 - lanes as f64 / 2.0) * (96.0 / lanes.max(2) as f64);
                (x, y)
            };
            let mut lines = Vec::new();
            let mut nodes = Vec::new();
            let mut visible_refs = Vec::new();
            for (i, row) in rows.iter().enumerate() {
                let (x, y) = point(i);
                for parent in &row.parents {
                    let Some(j) = rows.iter().position(|r| &r.hash == parent) else { continue };
                    let (u, v) = point(j);
                    let mid = (x + u) / 2;
                    let color = row.lane.max(rows[j].lane) % 4;
                    lines.push(view! { <path class=format!("lane-{color}") d=format!("M{x} {y} C{mid} {y} {mid} {v} {u} {v}") pathLength="1" /> });
                }
                let label = format!("{} · {}",row.short_hash,row.summary);
                let reference = row.refs.first().map(|r| r.name.chars().take(16).collect::<String>());
                visible_refs.extend(reference.iter().cloned());
                nodes.push(view! {
                    <g class=format!("lane-{}",row.lane % 4)>
                        <title>{label}</title>
                        <circle cx=x cy=y r="5" />
                        {reference.map(|name| view! {
                            <text x=x y=y-14.0 text-anchor={if x>400 {"end"} else if x<100 {"start"} else {"middle"}}>
                                {name}
                            </text>
                        })}
                    </g>
                });
            }
            let references = visible_refs.join(" ");
            view! {
                <button class="history-preview" aria-label=move || format!("{} {references}", t("home.open_graph"))
                    on:click=move |_| store.open_repo_view(&path.get_value(), RepoView::Graph)>
                    <svg viewBox="0 0 500 150" aria-hidden="true">{lines}{nodes}</svg>
                </button>
            }.into_any()
        }}
    }
}

#[component]
fn ContinueItem(repo: RecentRepositoryDto) -> impl IntoView {
    let store = Store::get();
    let snap = store.snapshot_value(&repo.path);
    let path = StoredValue::new(repo.path.clone());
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
                <span class="dash-continue-text">
                    <span class="muted">{move || t("home.continue")}</span>
                    <strong class="ellipsis">{repo.name.clone()}</strong>
                    <span class="dash-continue-branch ellipsis mono"><Icon name="branch" /> " "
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
                            {(pending.dirty > 0).then(|| badge("warn", tp("home.pending_dirty_one", "home.pending_dirty_many", pending.dirty as usize)))}
                            {(pending.behind > 0).then(|| badge("accent", tp("home.pending_behind_one", "home.pending_behind_many", pending.behind as usize)))}
                            {(pending.ahead > 0).then(|| badge("accent", tp("home.pending_ahead_one", "home.pending_ahead_many", pending.ahead as usize)))}
                        }
                            .into_any()
                    }}
                </span>
                <span class="resume-open">{move || t("home.resume_open")} <Icon name="chevron-right" /></span>
            </button>
            <HistoryPreview repo=repo.path />
        </div>
    }
}

/// Primer arranque: sin repositorios, Inicio es un estado vacío con las tres formas de empezar.
#[component]
fn FirstRun(
    #[prop(into)] on_new: Callback<AddRepoStep>,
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
                    HeaderAction::Clone => on_new.run(AddRepoStep::Clone),
                    HeaderAction::Scan => on_new.run(AddRepoStep::Scan),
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
    #[prop(into)] on_new: Callback<AddRepoStep>,
    #[prop(into)] on_open: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let section = store.home_section;
    let new_open = RwSignal::new(false);
    let done = RwSignal::new(HashSet::<String>::new());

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
            <h1 class="workspace-title">{move || t("home.nav_dashboard")}</h1>
            <section class="dash-panel dash-continue dash-in" aria-label=move || t("home.continue")>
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

            // ── Repositorios ──
            <section class="dash-panel dash-repos dash-in" style="--i: 1">
                <header class="dash-panel-head">
                    <h2>{move || t("home.recent_repos")}</h2>
                    <button class="dash-link" on:click=move |_| section.set(HomeSection::Repositories)>
                        {move || t("home.see_all")} <Icon name="chevron-right" />
                    </button>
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
                                <button role="menuitem" on:click=move |_| { new_open.set(false); on_new.run(AddRepoStep::Clone); }>
                                    <Icon name="download" /> {move || t("projects.clone")}
                                </button>
                                <button role="menuitem" on:click=move |_| { new_open.set(false); on_new.run(AddRepoStep::Init); }>
                                    <Icon name="plus" /> {move || t("projects.create")}
                                </button>
                                <button role="menuitem" on:click=move |_| { new_open.set(false); on_new.run(AddRepoStep::Scan); }>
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
                        let feed: Vec<ActivityItem> = data.snaps.with(|s| dashboard::activity_feed(s, 3));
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
                        let tasks = data.snaps.with(|s| data.prs.with(|p| dashboard::suggestions(s, p, 4)));
                        if tasks.is_empty() {
                            let repos = data.recents.data.with(|r| r.as_ref().map(Vec::len));
                            return match dashboard::tasks_empty(repos) {
                                TasksEmpty::Loading => view! { <div class="dash-skeleton block"></div> }.into_any(),
                                TasksEmpty::AllDone => view! { <p class="dash-muted-block">{move || t("home.tasks_empty")}</p> }.into_any(),
                            };
                        }
                        tasks.into_iter().enumerate().map(|(i, task)| view! { <TaskItem task=task index=i done=done /> }).collect_view().into_any()
                    }}
                </section>
            </aside>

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
fn InboxSearch(query: RwSignal<String>) -> impl IntoView {
    view! {
        <label class="inbox-search">
            <Icon name="search" />
            <input type="search" placeholder=move || t("home.inbox_search") aria-label=move || t("home.inbox_search")
                prop:value=move || query.get() on:input=move |ev| query.set(event_target_value(&ev)) />
        </label>
    }
}

#[component]
fn InboxAvatar(author: String, images: Vec<String>) -> impl IntoView {
    let enabled = Store::get().gravatar_enabled;
    let index = RwSignal::new(0usize);
    view! {
        <span class="avatar inbox-avatar" aria-hidden="true">
            {crate::format::initials(&author)}
            {move || if enabled.get() { images.get(index.get()).cloned() } else { None }.map(|url| view! {
                <img class="avatar-img" src=url alt="" loading="lazy" referrerpolicy="no-referrer"
                    on:error=move |_| index.update(|n| *n += 1) />
            })}
        </span>
    }
}

struct InboxItem {
    repo: String,
    name: String,
    number: u32,
    title: String,
    author: String,
    images: Vec<String>,
    url: String,
    updated: String,
    labels: Vec<String>,
    is_pr: bool,
}

#[component]
fn InboxDetails(repo: String, number: u32, is_pr: bool) -> impl IntoView {
    let detail = use_async(move || {
        let repo = repo.clone();
        async move {
            if is_pr {
                let d = call(arka_contract::GhPullRequest { repo, number }).await?;
                let stats = format!("{} · +{} −{}", d.changed_files, d.additions, d.deletions);
                Ok((d.body, d.pull_request.reviewers, Some(stats)))
            } else {
                let d = call(arka_contract::GhIssue { repo, number }).await?;
                Ok((d.body, d.issue.assignees, None))
            }
        }
    });
    view! {
        <div class="inbox-details" aria-live="polite">
            {move || {
                if detail.loading.get() {
                    return view! { <span class="dash-skeleton"></span> }.into_any();
                }
                if let Some(err) = detail.error.get() {
                    return view! {
                        <span>{err.message}</span>
                        <button class="btn sm" on:click=move |_| detail.reload()>{move || t("common.retry")}</button>
                    }.into_any();
                }
                let Some((body, people, stats)) = detail.data.get() else { return ().into_any() };
                let names = people.into_iter().map(|name| format!("@{name}")).collect::<Vec<_>>().join(", ");
                view! {
                    <p class="inbox-body">{if body.trim().is_empty() { t("github.no_description") } else { body }}</p>
                    <div class="inbox-facts">
                        {stats.map(|stats| view! { <span><strong>{move || t("home.files_changed")}</strong> " " {stats}</span> })}
                        {(!names.is_empty()).then(|| view! { <span><strong>{move || if is_pr {t("home.reviewers")} else {t("home.assignees")}}</strong> " " {names}</span> })}
                    </div>
                }.into_any()
            }}
        </div>
    }
}

#[component]
fn InboxRow(
    item: InboxItem,
    index: usize,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let store = Store::get();
    let expanded = RwSignal::new(false);
    let path = StoredValue::new(item.repo);
    let number = item.number;
    let is_pr = item.is_pr;
    let github = item.url.starts_with("https://github.com/");
    let open_label = move || {
        if github {
            t("home.open_github")
        } else {
            t("home.open_source")
        }
    };
    view! {
        <article class="home-list-row dash-in" class:expanded=move || expanded.get() style=format!("--i: {}", index.min(8))>
            <div class="inbox-summary">
                <button class="home-list-main" aria-expanded=move || expanded.get().to_string()
                    on:click=move |_| expanded.update(|v| *v = !*v)>
                    <InboxAvatar author=item.author.clone() images=item.images />
                    <span class="inbox-copy">
                        <strong class="inbox-title">
                            <Icon name=if is_pr { "pull-request" } else { "issue" } />
                            <span class="muted">{format!("#{number}")}</span>
                            <span>{item.title}</span>
                        </strong>
                        <span class="inbox-meta">
                            <span>{item.name}</span>
                            <span>{format!("@{}", item.author)}</span>
                            <span>{relative_time(&item.updated)}</span>
                        </span>
                        <span class="inbox-tags">
                            {children.map(|c| c())}
                            {item.labels.into_iter().map(|label| view! { <span class="badge">{label}</span> }).collect_view()}
                        </span>
                    </span>
                    <span class="inbox-toggle"><Icon name="chevron-down" /></span>
                </button>
                <button class="icon-btn" title=open_label aria-label=open_label
                    on:click=move |_| {
                        let url = item.url.clone();
                        spawn(async move { let _ = call(OpenExternal { url }).await; });
                    }>
                    <Icon name="external" />
                </button>
            </div>
            <Show when=move || expanded.get()>
                <InboxDetails repo=path.get_value() number=number is_pr=is_pr />
                <button class="dash-link inbox-repo" on:click=move |_| store.open_repo_view(&path.get_value(), RepoView::GitHub)>
                    {move || t("home.resume_open")} <Icon name="chevron-right" />
                </button>
            </Show>
        </article>
    }
}

#[component]
fn PullRequestList(data: HomeData) -> impl IntoView {
    let query = RwSignal::new(String::new());
    view! {
        <div class="home-list">
            <header class="home-list-head dash-in">
                <h1>{move || t("home.nav_prs")}</h1>
                <p class="muted">{move || t("home.prs_subtitle")}</p>
                <InboxSearch query=query />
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
                let needle = query.get().trim().to_lowercase();
                let mut prs = prs;
                if !needle.is_empty() {
                    prs.retain(|p| format!("{} #{} {} {} {} {}",p.repo_name,p.pr.number,p.pr.title,p.pr.author,p.pr.head_ref,p.pr.base_ref).to_lowercase().contains(&needle));
                    if prs.is_empty() {
                        return view! { <p class="dash-empty" role="status">{move || t("projects.empty_filtered")}</p> }.into_any();
                    }
                }
                prs.into_iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let record = p.pr;
                        let images = crate::gravatar::profile_images(&record.url, &record.author, record.author_avatar.as_deref(), record.author_email.as_deref());
                        let needs_review = dashboard::needs_review(&record);
                        let state = dashboard::check_state(&record.checks);
                        let status = move || match state {
                            CheckState::Passing => t("github.checks_ok"),
                            CheckState::Failing => t("github.checks_failed"),
                            CheckState::Pending => t("github.checks_running"),
                            CheckState::None => t("github.checks_none"),
                        };
                        let ratio = format!("{}/{}", record.checks.passed, record.checks.total);
                        let branches = format!("{} → {}", record.head_ref, record.base_ref);
                        let item = InboxItem {
                            repo: p.repo_path, name: p.repo_name, number: record.number,
                            title: record.title, author: record.author, images, url: record.url,
                            updated: record.updated_at, labels: record.labels, is_pr: true,
                        };
                        view! {
                            <InboxRow item=item index=i>
                                <span class="inbox-branches"><Icon name="branch" /> {branches}</span>
                                {record.is_draft.then(|| view! { <span class="badge">{move || t("home.draft")}</span> })}
                                {needs_review.then(|| view! { <span class="badge warn">{move || t("home.stat_review")}</span> })}
                                <span class=format!("badge inbox-check {}", state.class())>
                                    {status}
                                    {(record.checks.total > 0).then(|| format!(" {ratio}"))}
                                </span>
                            </InboxRow>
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
    let query = RwSignal::new(String::new());
    view! {
        <div class="home-list">
            <header class="home-list-head dash-in">
                <h1>{move || t("home.nav_issues")}</h1>
                <p class="muted">{move || t("home.issues_subtitle")}</p>
                <InboxSearch query=query />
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
                let needle = query.get().trim().to_lowercase();
                let mut issues = issues;
                if !needle.is_empty() {
                    issues.retain(|p| format!("{} #{} {} {} {}",p.repo_name,p.issue.number,p.issue.title,p.issue.author,p.issue.labels.join(" ")).to_lowercase().contains(&needle));
                    if issues.is_empty() {
                        return view! { <p class="dash-empty" role="status">{move || t("projects.empty_filtered")}</p> }.into_any();
                    }
                }
                issues
                    .into_iter()
                    .enumerate()
                    .map(|(i, it)| {
                        let record = it.issue;
                        let images = crate::gravatar::profile_images(&record.url, &record.author, record.author_avatar.as_deref(), record.author_email.as_deref());
                        let item = InboxItem {
                            repo: it.repo_path, name: it.repo_name, number: record.number,
                            title: record.title, author: record.author, images, url: record.url,
                            updated: record.updated_at, labels: record.labels, is_pr: false,
                        };
                        view! { <InboxRow item=item index=i /> }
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
    let recents = use_async(move || {
        // #361: recarga al terminar el flujo «Añadir repositorio».
        store.recents_tick.track();
        call(WorkspaceRecents)
    });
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
        mcp,
        ai,
        pull_rebase: Signal::derive(move || {
            settings
                .data
                .with(|s| s.as_ref().is_some_and(|s| s.pull_mode == PullMode::Rebase))
        }),
        filter: RwSignal::new(RepoFilter::All),
    };

    // PRs e issues de los repos más relevantes (favoritos primero).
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
    // #361: el modal y los wizards viven en el flujo global (`AddRepoFlow`), el mismo que abre el
    // botón + de las pestañas; Inicio solo lo pide.
    let start = move |step: AddRepoStep| {
        store.add_repo_dir.set(None);
        store.open_add_repo(step);
    };
    let open_folder_cb = Callback::new(move |()| open_folder(store));

    view! {
        <div class="home">
            <HomeNav data=data on_add=move |()| start(AddRepoStep::Menu) />
            <div class="home-content">
                {move || match store.home_section.get() {
                    HomeSection::Dashboard if first_run.get() => view! {
                        <FirstRun
                            on_new=move |kind| start(kind)
                            on_open=open_folder_cb
                        />
                    }
                        .into_any(),
                    HomeSection::Dashboard => view! {
                        <Dashboard
                            data=data
                            on_new=move |kind| start(kind)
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

        </div>
    }
}
