//! F-26 (#229): pestaña «Dependencias» del repositorio: métricas, estructura de submódulos,
//! tabla con acciones, Git LFS (barra por tipo, patrones y descargas) y detector de archivos
//! grandes.
//!
//! Vista propia: no toca la pantalla de Salud ni sus estilos.

use arka_contract::{
    LargeFilesDto, LfsCategoryDto, LfsFetch, LfsFsckDto, LfsPull, LfsStatusDto, OpenExternal,
    SubmoduleChangeDto, SubmoduleDto, SubmoduleStateDto, SyncSubmodules, UpdateSubmodules,
    VcLargeFiles, VcLfsFsck, VcLfsStatus, VcSubmodules,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, Empty, ViewHeader};
use crate::dependencies::{
    LfsObjectState, SubmoduleNode, category_class, lfs_missing, lfs_object_state, lfs_segments,
    relative_path, short_oid, status_tone, submodule_tree, summary,
};
use crate::entity_status::{SubmoduleStatus, submodule_status, tracking_label};
use crate::format::{basename, format_size, join_target};
use crate::i18n::{t, tf, tp};
use crate::icons::Icon;
use crate::ipc::{call, stream};
use crate::store::{Store, TerminalRequest};
use crate::util::{spawn, use_async};

use super::wizards::lfs::ConfigureLfsWizard;
use super::wizards::submodule::{AddSubmoduleWizard, RemoveSubmoduleWizard, SubmoduleRemoteWizard};

/// Diálogo abierto en la pestaña de dependencias.
#[derive(Clone)]
enum DepsDialog {
    Add,
    Remove(String),
    Remote(String),
    /// F-26.11: «Configurar LFS» con patrones a añadir y a quitar.
    Lfs {
        install: bool,
        track: Vec<String>,
        untrack: Vec<String>,
    },
}

/// #278: texto del único chip de estado de la fila.
fn status_label(status: SubmoduleStatus) -> String {
    match status {
        SubmoduleStatus::Conflict => t("submodules.state_conflict"),
        SubmoduleStatus::Uninitialized => t("submodules.state_uninitialized"),
        SubmoduleStatus::LocalChanges => t("submodules.dirty"),
        SubmoduleStatus::CommitDiffers => t("submodules.state_commit_differs"),
        SubmoduleStatus::UpdateAvailable => t("submodules.state_update_available"),
        SubmoduleStatus::UpToDate => t("submodules.state_up_to_date"),
    }
}

fn status_class(status: SubmoduleStatus) -> &'static str {
    match status {
        SubmoduleStatus::Uninitialized => "submodule-state uninitialized",
        SubmoduleStatus::UpToDate => "submodule-state ok",
        SubmoduleStatus::LocalChanges => "submodule-state modified submodule-dirty",
        SubmoduleStatus::CommitDiffers => "submodule-state differs",
        SubmoduleStatus::UpdateAvailable => "submodule-state behind",
        SubmoduleStatus::Conflict => "submodule-state conflict",
    }
}

/// F-26.12: página de instalación de git-lfs (se abre en el navegador del sistema).
const LFS_INSTALL_URL: &str = "https://git-lfs.com";

fn object_state_label(state: LfsObjectState) -> String {
    match state {
        LfsObjectState::Downloaded => t("lfs.downloaded"),
        LfsObjectState::Cached => t("lfs.cached"),
        LfsObjectState::Pointer => t("lfs.pointer"),
    }
}

fn category_label(category: LfsCategoryDto) -> String {
    match category {
        LfsCategoryDto::Images => t("lfs.category_images"),
        LfsCategoryDto::Media => t("lfs.category_media"),
        LfsCategoryDto::Binaries => t("lfs.category_binaries"),
        LfsCategoryDto::Other => t("lfs.category_other"),
    }
}

/// Texto corto para una fila de Cambios que es un submódulo (F-26.1).
pub fn change_label(change: &SubmoduleChangeDto) -> String {
    if change.commit_changed {
        t("submodules.change_commit")
    } else if change.modified {
        t("submodules.change_modified")
    } else {
        t("submodules.change_untracked")
    }
}

fn short(hash: &Option<String>) -> String {
    hash.as_deref()
        .map(|h| h.chars().take(7).collect())
        .unwrap_or_else(|| "—".into())
}

/// Ilustración del estado vacío (decorativa).
#[component]
fn DepsIllustration() -> impl IntoView {
    view! {
        <svg class="deps-illustration" viewBox="0 0 160 96" aria-hidden="true">
            <rect class="node main" x="56" y="6" width="48" height="26" rx="6" />
            <path class="edge" d="M80 32 V48 M80 48 H30 V62 M80 48 H130 V62 M80 48 V62" />
            <rect class="node" x="10" y="62" width="40" height="26" rx="6" />
            <rect class="node" x="60" y="62" width="40" height="26" rx="6" />
            <rect class="node ghost" x="110" y="62" width="40" height="26" rx="6" />
            <path class="plus" d="M130 69 V81 M124 75 H136" />
        </svg>
    }
}

#[component]
pub fn RepoSubmodulesView(repo: String, #[prop(into)] on_changed: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let subs = use_async(move || {
        call(VcSubmodules {
            repo: path.get_value(),
        })
    });
    let lfs = use_async(move || {
        call(VcLfsStatus {
            repo: path.get_value(),
        })
    });
    let busy = RwSignal::new(false);
    let progress = RwSignal::new(String::new());
    let dialog = RwSignal::new(None::<DepsDialog>);
    let menu = RwSignal::new(None::<String>);
    // F-26.10: el detector recorre el árbol: solo se lanza al pedirlo.
    let large = RwSignal::new(None::<LargeFilesDto>);
    let large_busy = RwSignal::new(false);
    let reload = move || {
        subs.reload();
        lfs.reload();
        on_changed.try_run(());
    };

    let update = move |target: Option<String>| {
        busy.set(true);
        progress.set(String::new());
        let msg = UpdateSubmodules {
            repo: path.get_value(),
            path: target,
        };
        spawn(async move {
            let (fut, _cancel) = stream(msg, move |line| {
                progress.try_set(line);
            });
            match fut.await {
                Ok(()) => store.success(t("submodules.updated"), None),
                Err(e) => store.report(&e, &t("submodules.update_failed")),
            }
            busy.try_set(false);
            reload();
        });
    };
    let sync = move |target: Option<String>| {
        busy.set(true);
        let msg = SyncSubmodules {
            repo: path.get_value(),
            path: target,
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => store.success(t("submodules.synced"), None),
                Err(e) => store.report(&e, &t("submodules.sync_failed")),
            }
            busy.try_set(false);
            reload();
        });
    };
    let lfs_pull = move |include: Option<String>| {
        busy.set(true);
        progress.set(String::new());
        let msg = LfsPull {
            repo: path.get_value(),
            include,
        };
        spawn(async move {
            let (fut, _cancel) = stream(msg, move |line| {
                progress.try_set(line);
            });
            match fut.await {
                Ok(()) => store.success(t("lfs.pulled"), None),
                Err(e) => store.report(&e, &t("lfs.pull_failed")),
            }
            busy.try_set(false);
            reload();
        });
    };
    // F-26.13: `git lfs fetch` (todo o una ruta) con progreso.
    let lfs_fetch = move |include: Option<String>| {
        busy.set(true);
        progress.set(String::new());
        let msg = LfsFetch {
            repo: path.get_value(),
            include,
        };
        spawn(async move {
            let (fut, _cancel) = stream(msg, move |line| {
                progress.try_set(line);
            });
            match fut.await {
                Ok(()) => store.success(t("lfs.fetched"), None),
                Err(e) => store.report(&e, &t("lfs.fetch_failed")),
            }
            busy.try_set(false);
            reload();
        });
    };
    // F-26.14: comprobación de integridad (no mueve nada).
    let fsck = RwSignal::new(None::<LfsFsckDto>);
    let fsck_busy = RwSignal::new(false);
    let run_fsck = move || {
        fsck_busy.set(true);
        let msg = VcLfsFsck {
            repo: path.get_value(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(r) => {
                    fsck.try_set(Some(r));
                }
                Err(e) => store.report(&e, &t("lfs.fsck_failed")),
            }
            fsck_busy.try_set(false);
        });
    };
    let open_install = move || {
        spawn(async move {
            let _ = call(OpenExternal {
                url: LFS_INSTALL_URL.into(),
            })
            .await;
        });
    };
    let scan_large = move || {
        large_busy.set(true);
        let msg = VcLargeFiles {
            repo: path.get_value(),
            threshold_mb: None,
        };
        spawn(async move {
            match call(msg).await {
                Ok(r) => {
                    large.try_set(Some(r));
                }
                Err(e) => store.report(&e, &t("lfs.large_failed")),
            }
            large_busy.try_set(false);
        });
    };
    let open_terminal = move |dir: String, label: String| {
        let repo = path.get_value();
        store.request_terminal(
            &repo,
            TerminalRequest {
                worktree: dir,
                branch: label,
                color: 0,
            },
        );
        // La carpeta del submódulo no es un worktree: sin «Mostrar todas», su pestaña
        // quedaría oculta.
        store.terminal_show_all(&repo).set(true);
    };
    let uses_lfs = move || lfs.data.with(|l| l.as_ref().is_some_and(|l| l.uses_lfs));

    let metrics = move || {
        let s = subs
            .data
            .with(|d: &Option<Vec<SubmoduleDto>>| summary(d.as_deref().unwrap_or_default()));
        let nested = subs.data.with(|d| {
            d.as_deref()
                .map_or(0, |l| l.iter().filter(|x| x.depth > 0).count())
        });
        let lfs_info = lfs.data.with(|l: &Option<LfsStatusDto>| {
            l.as_ref()
                .map(|l| (l.uses_lfs, l.total_bytes, l.files.len()))
        });
        view! {
            <div class="deps-metrics" role="group" aria-label=move || t("deps.metrics")>
                <div class="metric-card">
                    <span class="metric-label">{move || t("deps.metric_submodules")}</span>
                    <strong class="metric-value deps-count">{s.total}</strong>
                    <span class="metric-hint muted">
                        {if s.dirty > 0 {
                            tp("deps.metric_dirty_one", "deps.metric_dirty_many", s.dirty)
                        } else if nested > 0 {
                            tp("deps.metric_nested_one", "deps.metric_nested_many", nested)
                        } else {
                            t("deps.metric_submodules_hint")
                        }}
                    </span>
                </div>
                <div class="metric-card">
                    <span class="metric-label">{move || t("deps.metric_sync")}</span>
                    <strong class=if s.synced == s.total { "metric-value ok deps-sync" } else { "metric-value warn deps-sync" }>
                        {format!("{} / {}", s.synced, s.total)}
                    </strong>
                    <span class="metric-hint muted deps-updates">
                        {if s.updates > 0 {
                            tp("deps.metric_updates_one", "deps.metric_updates_many", s.updates)
                        } else {
                            t("deps.metric_no_updates")
                        }}
                    </span>
                </div>
                <div class="metric-card">
                    <span class="metric-label">{move || t("deps.metric_lfs")}</span>
                    {match lfs_info {
                        Some((true, bytes, files)) => view! {
                            <strong class="metric-value deps-lfs-size">{format_size(bytes)}</strong>
                            <span class="metric-hint muted">{tp("deps.metric_lfs_files_one", "deps.metric_lfs_files_many", files)}</span>
                        }
                        .into_any(),
                        Some((false, _, _)) => view! {
                            <strong class="metric-value muted deps-lfs-size">"—"</strong>
                            <span class="metric-hint muted">{move || t("deps.metric_lfs_off")}</span>
                        }
                        .into_any(),
                        None => view! { <strong class="metric-value muted">"…"</strong> }.into_any(),
                    }}
                </div>
            </div>
        }
    };

    // «Estructura del repositorio»: el repositorio y sus submódulos (anidados dentro).
    let graph = move || {
        let list = subs.data.get().unwrap_or_default();
        if list.is_empty() {
            return None;
        }
        let tree = submodule_tree(&list);
        fn node_view(list: &[SubmoduleDto], node: &SubmoduleNode, parent: Option<&str>) -> AnyView {
            let s = &list[node.index];
            let children: Vec<AnyView> = node
                .children
                .iter()
                .map(|c| node_view(list, c, Some(s.path.as_str())))
                .collect();
            let has_children = !children.is_empty();
            view! {
                <li class="deps-node">
                    <div class="deps-card" title=s.url.clone().unwrap_or_default()>
                        <span class=format!("deps-dot {}", status_tone(s)) aria-hidden="true"></span>
                        <div class="deps-card-main">
                            <strong class="mono ellipsis">{relative_path(&s.path, parent).to_string()}</strong>
                            <span class="mono muted">{short(&s.expected_commit)}</span>
                        </div>
                        <span class="sr-only">{status_label(submodule_status(s))}</span>
                    </div>
                    {has_children.then(|| view! { <ul class="deps-children">{children}</ul> })}
                </li>
            }
            .into_any()
        }
        let repo_name = basename(&path.get_value()).to_string();
        Some(view! {
            <section class="deps-section deps-graph" aria-labelledby="deps-graph-title">
                <h3 id="deps-graph-title" class="deps-subtitle">{move || t("deps.structure")}</h3>
                <div class="deps-root">
                    <Icon name="folder" />
                    <strong>{repo_name}</strong>
                    <span class="muted">{move || t("deps.main_repo")}</span>
                </div>
                <ul class="deps-children deps-level-0">
                    {tree.iter().map(|n| node_view(&list, n, None)).collect_view()}
                </ul>
            </section>
        })
    };

    let submodule_rows = move || {
        subs.data.with(|s: &Option<Vec<SubmoduleDto>>| match s {
            None => view! { <Empty title=move || t("submodules.loading") /> }.into_any(),
            Some(list) if list.is_empty() => view! {
                <div class="deps-empty submodules-empty">
                    <DepsIllustration />
                    <h3>{move || t("deps.empty_title")}</h3>
                    <p class="muted">{move || t("deps.empty_hint")}</p>
                    <button
                        class="btn primary deps-empty-add"
                        disabled=move || busy.get()
                        on:click=move |_| dialog.set(Some(DepsDialog::Add))
                    >
                        <Icon name="plus" />
                        {move || format!(" {}", t("submodules.add_short"))}
                    </button>
                </div>
            }
            .into_any(),
            Some(list) => {
                let rows = list
                    .iter()
                    .map(|s| {
                        let p_update = s.path.clone();
                        let p_sync = s.path.clone();
                        let open_path = join_target(&path.get_value(), &s.path);
                        let term_path = open_path.clone();
                        let term_label = s.path.clone();
                        let p_remote = s.path.clone();
                        let p_compare = s.path.clone();
                        let p_remove = s.path.clone();
                        let p_menu = s.path.clone();
                        let p_menu_open = s.path.clone();
                        let initialized = s.state != SubmoduleStateDto::Uninitialized;
                        let indent = format!("padding-left: calc(var(--space-3) + {}px)", s.depth * 20);
                        let behind = s.behind.unwrap_or(0);
                        let compare = behind > 0 && initialized;
                        let tracking = tracking_label(s, compare);
                        let status = submodule_status(s);
                        let differs = s.current_commit.is_some() && s.current_commit != s.expected_commit;
                        let p_menu_open = StoredValue::new(p_menu_open);
                        let menu_open = move || p_menu_open.with_value(|p| menu.get().as_deref() == Some(p.as_str()));
                        let close_menu = move || menu.set(None);
                        view! {
                            <tr class="submodule-row" aria-label=s.path.clone()>
                                <td class="submodule-repo" style=indent>
                                    <div class="submodule-main">
                                        <span class="submodule-name">
                                            <Icon name="package" />
                                            <strong class="mono ellipsis">{s.path.clone()}</strong>
                                            {(s.depth > 0)
                                                .then(|| view! { <span class="badge submodule-nested">{move || t("submodules.nested")}</span> })}
                                            {s.branch
                                                .clone()
                                                .map(|b| {
                                                    view! {
                                                        <span class="badge submodule-branch" title=move || t("submodules.branch_hint")>
                                                            <Icon name="branch" />
                                                            {format!(" {b}")}
                                                        </span>
                                                    }
                                                })}
                                        </span>
                                        <span class="muted ellipsis" title=s.url.clone().unwrap_or_default()>
                                            {s.url.clone().unwrap_or_default()}
                                        </span>
                                    </div>
                                </td>
                                <td class="submodule-commits mono" title=move || t("submodules.commits_hint")>
                                    {short(&s.expected_commit)}
                                    {differs.then(|| view! { <span class="muted">{format!(" → {}", short(&s.current_commit))}</span> })}
                                </td>
                                <td class="submodule-status">
                                    <span class=format!("deps-dot {}", status_tone(s)) aria-hidden="true"></span>
                                    <span
                                        class=status_class(status)
                                        title=(status == SubmoduleStatus::LocalChanges).then(|| t("submodules.dirty_hint"))
                                    >
                                        {status_label(status)}
                                    </span>
                                    {tracking
                                        .map(|label| {
                                            view! {
                                                <span class="submodule-tracking mono" title=move || t("submodules.tracking_hint")>
                                                    {label}
                                                </span>
                                            }
                                        })}
                                    {compare.then(|| view! {
                                        <button
                                            class="btn link sm submodule-compare"
                                            on:click=move |_| dialog.set(Some(DepsDialog::Remote(p_compare.clone())))
                                        >
                                            {tp("submodules.new_commits_one", "submodules.new_commits_many", behind as usize)}
                                        </button>
                                    })}
                                </td>
                                <td class="submodule-actions">
                                    <button
                                        class="btn sm submodule-open"
                                        disabled=!initialized
                                        title=move || t("submodules.open")
                                        aria-label=move || t("submodules.open")
                                        on:click=move |_| store.open_repo(&open_path)
                                    >
                                        <Icon name="external" />
                                        {move || format!(" {}", t("submodules.open_short"))}
                                    </button>
                                    <button
                                        class="btn ghost sm"
                                        disabled=move || busy.get()
                                        title=move || t("submodules.update_one")
                                        aria-label=move || t("submodules.update_one")
                                        on:click=move |_| update(Some(p_update.clone()))
                                    >
                                        <Icon name="download" />
                                    </button>
                                    <span class="deps-menu-anchor">
                                        <button
                                            class="btn ghost sm"
                                            aria-haspopup="menu"
                                            aria-expanded=move || menu_open().to_string()
                                            title=move || t("submodules.more")
                                            aria-label=move || t("submodules.more")
                                            on:click=move |_| {
                                                let me = p_menu.clone();
                                                menu.update(|m| *m = if m.as_deref() == Some(me.as_str()) { None } else { Some(me) });
                                            }
                                        >
                                            <Icon name="more" />
                                        </button>
                                        <Show when=menu_open>
                                            <div class="dash-menu-backdrop" on:click=move |_| close_menu()></div>
                                            <div
                                                class="dash-menu deps-menu"
                                                role="menu"
                                                on:keydown=move |e| {
                                                    if e.key() == "Escape" {
                                                        close_menu();
                                                    }
                                                }
                                            >
                                                <button
                                                    role="menuitem"
                                                    disabled=move || busy.get()
                                                    on:click={
                                                        let p = p_sync.clone();
                                                        move |_| {
                                                            close_menu();
                                                            sync(Some(p.clone()));
                                                        }
                                                    }
                                                >
                                                    <Icon name="refresh" />
                                                    {move || format!(" {}", t("submodules.sync_one"))}
                                                </button>
                                                <button
                                                    role="menuitem"
                                                    disabled=move || busy.get() || !initialized
                                                    on:click={
                                                        let p = p_remote.clone();
                                                        move |_| {
                                                            close_menu();
                                                            dialog.set(Some(DepsDialog::Remote(p.clone())));
                                                        }
                                                    }
                                                >
                                                    <Icon name="arrow-up" />
                                                    {move || format!(" {}", t("submodules.remote_one"))}
                                                </button>
                                                <button
                                                    role="menuitem"
                                                    disabled=!initialized
                                                    on:click={
                                                        let (dir, label) = (term_path.clone(), term_label.clone());
                                                        move |_| {
                                                            close_menu();
                                                            open_terminal(dir.clone(), label.clone());
                                                        }
                                                    }
                                                >
                                                    <Icon name="terminal" />
                                                    {move || format!(" {}", t("submodules.open_terminal"))}
                                                </button>
                                                <div class="dash-menu-sep"></div>
                                                <button
                                                    role="menuitem"
                                                    class="danger"
                                                    disabled=move || busy.get()
                                                    on:click={
                                                        let p = p_remove.clone();
                                                        move |_| {
                                                            close_menu();
                                                            dialog.set(Some(DepsDialog::Remove(p.clone())));
                                                        }
                                                    }
                                                >
                                                    <Icon name="trash" />
                                                    {move || format!(" {}", t("submodules.remove_one"))}
                                                </button>
                                            </div>
                                        </Show>
                                    </span>
                                </td>
                            </tr>
                        }
                    })
                    .collect_view();
                view! {
                    <table class="submodule-table submodule-list">
                        <thead>
                            <tr>
                                <th scope="col">{move || t("deps.col_repository")}</th>
                                <th scope="col">{move || t("deps.col_commit")}</th>
                                <th scope="col">{move || t("deps.col_status")}</th>
                                <th scope="col"><span class="sr-only">{move || t("deps.col_actions")}</span></th>
                            </tr>
                        </thead>
                        <tbody>{rows}</tbody>
                    </table>
                }
                .into_any()
            }
        })
    };

    let lfs_section = move || {
        lfs.data.with(|l: &Option<LfsStatusDto>| {
            let Some(l) = l.clone() else {
                return view! { <Empty title=move || t("lfs.loading") /> }.into_any();
            };
            if !l.uses_lfs {
                return view! {
                    <div class="deps-lfs-empty">
                        <Icon name="layers" />
                        <div class="grow">
                            <strong>{move || t("lfs.empty_title")}</strong>
                            <p class="muted submodules-empty">{move || t("lfs.not_used")}</p>
                        </div>
                        <button
                            class="btn primary lfs-configure"
                            on:click=move |_| dialog.set(Some(DepsDialog::Lfs { install: true, track: Vec::new(), untrack: Vec::new() }))
                        >
                            <Icon name="gear" />
                            {move || format!(" {}", t("lfs.configure"))}
                        </button>
                    </div>
                }
                .into_any();
            }
            let pointers = lfs_missing(&l.files);
            let installed = l.installed;
            let hooks_installed = l.hooks_installed;
            let tool_hint = move || if installed { String::new() } else { t("lfs.missing_title") };
            let segments = lfs_segments(&l.breakdown);
            let breakdown = l.breakdown.clone();
            view! {
                <Show when=move || !installed>
                    <Callout kind="warn">
                        <strong>{move || t("lfs.missing_title")}</strong>
                        " "
                        {move || t("lfs.missing_hint")}
                        " "
                        <button class="btn ghost sm lfs-install-link" type="button" on:click=move |_| open_install()>
                            <Icon name="external" />
                            {move || format!(" {}", t("lfs.install_link"))}
                        </button>
                    </Callout>
                </Show>
                // F-26.14: la herramienta está, pero este repositorio no tiene los hooks.
                <Show when=move || installed && !hooks_installed>
                    <Callout kind="warn">
                        <div class="lfs-hooks">
                            <span class="grow">
                                <strong>{move || t("lfs.hooks_title")}</strong>
                                " "
                                {move || t("lfs.hooks_hint")}
                            </span>
                            <button
                                class="btn sm lfs-install-hooks"
                                type="button"
                                disabled=move || busy.get()
                                on:click=move |_| dialog.set(Some(DepsDialog::Lfs { install: true, track: Vec::new(), untrack: Vec::new() }))
                            >
                                {move || t("lfs.hooks_install")}
                            </button>
                        </div>
                    </Callout>
                </Show>
                {(!segments.is_empty()).then(|| view! {
                    <div class="lfs-usage">
                        <div class="lfs-usage-head">
                            <strong>{format_size(l.total_bytes)}</strong>
                            <span class="muted">{tp("deps.metric_lfs_files_one", "deps.metric_lfs_files_many", l.files.len())}</span>
                        </div>
                        <div class="lfs-bar" role="img" aria-label=move || t("lfs.breakdown")>
                            {segments
                                .iter()
                                .map(|s| view! {
                                    <span
                                        class=format!("lfs-seg {}", category_class(s.category))
                                        style=format!("width: {:.2}%", s.percent)
                                    ></span>
                                })
                                .collect_view()}
                        </div>
                        <ul class="lfs-legend">
                            {breakdown
                                .into_iter()
                                .map(|b| view! {
                                    <li>
                                        <span class=format!("lfs-swatch {}", category_class(b.category)) aria-hidden="true"></span>
                                        <span>{category_label(b.category)}</span>
                                        <span class="muted">{format!("{} · {}", format_size(b.bytes), b.files)}</span>
                                    </li>
                                })
                                .collect_view()}
                        </ul>
                    </div>
                })}
                <div class="lfs-summary">
                    <span class="muted">{move || t("lfs.patterns")}</span>
                    {l.patterns
                        .iter()
                        .map(|p| {
                            let untrack = p.clone();
                            let label = format!("{} {p}", t("lfs.remove_pattern"));
                            view! {
                                <span class="lfs-pattern-chip">
                                    <code class="lfs-pattern">{p.clone()}</code>
                                    <button
                                        class="btn ghost sm"
                                        aria-label=label.clone()
                                        title=label
                                        on:click=move |_| dialog.set(Some(DepsDialog::Lfs { install: false, track: Vec::new(), untrack: vec![untrack.clone()] }))
                                    >
                                        <Icon name="close" />
                                    </button>
                                </span>
                            }
                        })
                        .collect_view()}
                    <button
                        class="btn ghost sm lfs-add-pattern"
                        on:click=move |_| dialog.set(Some(DepsDialog::Lfs { install: false, track: Vec::new(), untrack: Vec::new() }))
                    >
                        <Icon name="plus" />
                        {move || format!(" {}", t("lfs.add_pattern"))}
                    </button>
                    <div class="grow"></div>
                    {l.version.clone().map(|v| view! { <span class="muted lfs-version">{v}</span> })}
                    <button
                        class="btn sm lfs-fsck"
                        disabled=move || fsck_busy.get() || !installed
                        on:click=move |_| run_fsck()
                        title=move || if installed { t("lfs.fsck_hint") } else { tool_hint() }
                    >
                        <Show when=move || fsck_busy.get() fallback=|| view! { <Icon name="shield-check" /> }>
                            <span class="spinner"></span>
                        </Show>
                        {move || format!(" {}", t("lfs.fsck"))}
                    </button>
                    <button
                        class="btn sm lfs-fetch"
                        disabled=move || busy.get() || !installed
                        on:click=move |_| lfs_fetch(None)
                        title=move || if installed { t("lfs.fetch_hint") } else { tool_hint() }
                    >
                        <Icon name="refresh" />
                        {move || format!(" {}", t("lfs.fetch"))}
                    </button>
                    <button
                        class="btn primary sm lfs-pull"
                        disabled=move || busy.get() || !installed
                        on:click=move |_| lfs_pull(None)
                        title=move || if installed { t("lfs.pull_hint") } else { tool_hint() }
                    >
                        <Icon name="download" />
                        {move || format!(" {}", t("lfs.pull"))}
                    </button>
                </div>
                {move || fsck.get().map(|r| {
                    let issues = r.issues.clone();
                    view! {
                        <div class=if r.ok { "lfs-fsck-result ok" } else { "lfs-fsck-result bad" } role="status">
                            <Icon name=if r.ok { "shield-check" } else { "shield-x" } />
                            <div class="grow">
                                <strong>{if r.ok { t("lfs.fsck_ok") } else { tp("lfs.fsck_issues_one", "lfs.fsck_issues_many", issues.len().max(1)) }}</strong>
                                {(!issues.is_empty()).then(|| view! {
                                    <ul class="lfs-fsck-issues">
                                        {issues
                                            .into_iter()
                                            .map(|i| view! {
                                                <li><code>{format!("{}: {}", i.scope, i.kind)}</code>" "<span class="mono">{i.detail}</span></li>
                                            })
                                            .collect_view()}
                                    </ul>
                                })}
                                {(!r.ok && r.issues.is_empty()).then(|| view! { <pre class="mono lfs-fsck-output">{r.output.clone()}</pre> })}
                            </div>
                            <button class="btn ghost sm" type="button" aria-label=move || t("common.close") on:click=move |_| fsck.set(None)>
                                <Icon name="close" />
                            </button>
                        </div>
                    }
                })}
                {(pointers > 0)
                    .then(|| view! { <Callout kind="info">{tf("lfs.pointers", &[("n", pointers.to_string())])}</Callout> })}
                // F-26.12: objetos con OID, tamaño y estado; acciones por ruta (F-26.13).
                {(!l.files.is_empty()).then(|| view! {
                    <div class="table-wrap lfs-objects-wrap">
                        <table class="submodule-table lfs-objects">
                            <caption class="sr-only">{move || t("lfs.objects_title")}</caption>
                            <thead>
                                <tr>
                                    <th scope="col">{move || t("lfs.col_path")}</th>
                                    <th scope="col">{move || t("lfs.col_oid")}</th>
                                    <th scope="col" class="num">{move || t("lfs.col_size")}</th>
                                    <th scope="col">{move || t("lfs.col_state")}</th>
                                    <th scope="col"><span class="sr-only">{move || t("deps.col_actions")}</span></th>
                                </tr>
                            </thead>
                            <tbody>
                                {l.files
                                    .iter()
                                    .map(|f| {
                                        let state = lfs_object_state(f);
                                        let row = if f.downloaded { "lfs-file".to_string() } else { format!("lfs-file {}", state.class()) };
                                        let pull_path = f.path.clone();
                                        let fetch_path = f.path.clone();
                                        let pull_label = tf("lfs.pull_one", &[("path", f.path.clone())]);
                                        let fetch_label = tf("lfs.fetch_one", &[("path", f.path.clone())]);
                                        view! {
                                            <tr class=row>
                                                <td class="mono ellipsis lfs-path" title=f.path.clone()>{f.path.clone()}</td>
                                                <td><code class="mono lfs-oid" title=f.oid.clone()>{short_oid(&f.oid)}</code></td>
                                                <td class="num muted lfs-size">{f.size.map(format_size).unwrap_or_else(|| "—".into())}</td>
                                                <td>
                                                    <span class=format!("badge lfs-state {}", state.class())>{object_state_label(state)}</span>
                                                </td>
                                                <td class="lfs-row-actions">
                                                    {(state != LfsObjectState::Downloaded).then(|| view! {
                                                        <button
                                                            class="btn ghost sm lfs-pull-one"
                                                            type="button"
                                                            disabled=move || busy.get() || !installed
                                                            aria-label=pull_label.clone()
                                                            title=pull_label
                                                            on:click=move |_| lfs_pull(Some(pull_path.clone()))
                                                        >
                                                            <Icon name="download" />
                                                        </button>
                                                    })}
                                                    {(state == LfsObjectState::Pointer).then(|| view! {
                                                        <button
                                                            class="btn ghost sm lfs-fetch-one"
                                                            type="button"
                                                            disabled=move || busy.get() || !installed
                                                            aria-label=fetch_label.clone()
                                                            title=fetch_label
                                                            on:click=move |_| lfs_fetch(Some(fetch_path.clone()))
                                                        >
                                                            <Icon name="refresh" />
                                                        </button>
                                                    })}
                                                </td>
                                            </tr>
                                        }
                                    })
                                    .collect_view()}
                            </tbody>
                        </table>
                    </div>
                })}
            }
            .into_any()
        })
    };

    let large_section = move || {
        let body = match large.get() {
            None => view! { <p class="muted">{move || t("lfs.large_hint")}</p> }.into_any(),
            Some(r) if r.files.is_empty() => view! {
                <p class="muted lfs-large-empty">
                    {tf("lfs.large_none", &[("size", format_size(r.threshold_bytes))])}
                </p>
            }
            .into_any(),
            Some(r) => {
                let patterns: Vec<String> =
                    r.suggestions.iter().map(|s| s.pattern.clone()).collect();
                let all = patterns.clone();
                let any_tracked = r.files.iter().any(|f| f.tracked);
                view! {
                    <div class="lfs-suggestions">
                        <span class="muted">{move || t("lfs.large_suggested")}</span>
                        {r.suggestions
                            .iter()
                            .map(|s| view! {
                                <span class="lfs-suggestion">
                                    <code>{s.pattern.clone()}</code>
                                    <span class="muted">{format!("{} · {}", s.files, format_size(s.bytes))}</span>
                                </span>
                            })
                            .collect_view()}
                        <div class="grow"></div>
                        <button
                            class="btn primary sm lfs-large-track"
                            on:click=move |_| dialog.set(Some(DepsDialog::Lfs { install: !uses_lfs(), track: all.clone(), untrack: Vec::new() }))
                        >
                            {move || t("lfs.large_track_all")}
                        </button>
                    </div>
                    <ul class="lfs-large-list">
                        {r.files
                            .into_iter()
                            .map(|f| {
                                let pattern = f.pattern.clone();
                                view! {
                                    <li class="lfs-large-row">
                                        <span class="mono ellipsis grow" title=f.path.clone()>{f.path.clone()}</span>
                                        <span class=if f.tracked { "badge" } else { "badge warn" }>
                                            {if f.tracked { t("lfs.large_tracked") } else { t("lfs.large_new") }}
                                        </span>
                                        <span class="mono lfs-size">{format_size(f.size)}</span>
                                        <button
                                            class="btn ghost sm"
                                            on:click=move |_| dialog.set(Some(DepsDialog::Lfs { install: !uses_lfs(), track: vec![pattern.clone()], untrack: Vec::new() }))
                                        >
                                            {tf("lfs.large_track", &[("pattern", f.pattern.clone())])}
                                        </button>
                                    </li>
                                }
                            })
                            .collect_view()}
                        {r.more.then(|| view! { <li class="muted">{move || t("recover.more")}</li> })}
                    </ul>
                    {(!patterns.is_empty() && any_tracked).then(|| view! {
                        <Callout kind="info">{move || t("lfs.large_migrate")}</Callout>
                    })}
                }
                .into_any()
            }
        };
        view! {
            <section class="deps-section lfs-large" aria-labelledby="lfs-large-title">
                <div class="submodules-head">
                    <h3 id="lfs-large-title" class="grow deps-subtitle">{move || t("lfs.large_title")}</h3>
                    <button class="btn sm lfs-large-scan" disabled=move || large_busy.get() on:click=move |_| scan_large()>
                        <Show when=move || large_busy.get() fallback=|| view! { <Icon name="search" /> }>
                            <span class="spinner"></span>
                        </Show>
                        {move || format!(" {}", t("lfs.large_scan"))}
                    </button>
                </div>
                {body}
            </section>
        }
    };

    view! {
        <div class="submodules-view deps-view">
            <ViewHeader
                title=move || t("deps.title")
                description=Signal::derive(move || Some(t("deps.subtitle")))
                icon="package"
                class="deps-head"
                title_id="submodules-title"
            >
                <button
                    class="btn submodules-add"
                    disabled=move || busy.get()
                    on:click=move |_| dialog.set(Some(DepsDialog::Add))
                >
                    <Icon name="plus" />
                    {move || format!(" {}", t("submodules.add"))}
                </button>
                <button class="btn" disabled=move || busy.get() on:click=move |_| sync(None)>
                    <Icon name="refresh" />
                    {move || format!(" {}", t("submodules.sync_all"))}
                </button>
                <button class="btn primary submodules-update" disabled=move || busy.get() on:click=move |_| update(None)>
                    <Icon name="download" />
                    {move || format!(" {}", t("submodules.update_all"))}
                </button>
            </ViewHeader>
            <Show when=move || busy.get() && !progress.get().is_empty()>
                <div class="muted mono submodules-progress" role="status">{move || progress.get()}</div>
            </Show>
            {metrics}
            {graph}
            <section class="deps-section submodules-section" aria-labelledby="deps-table-title">
                <h3 id="deps-table-title" class="deps-subtitle">{move || t("submodules.title")}</h3>
                {submodule_rows}
            </section>
            <section class="deps-section submodules-section" aria-labelledby="lfs-title">
                <div class="submodules-head">
                    <h3 id="lfs-title" class="grow deps-subtitle">{move || t("lfs.title")}</h3>
                    <Show when=uses_lfs>
                        <button
                            class="btn sm lfs-configure"
                            on:click=move |_| dialog.set(Some(DepsDialog::Lfs { install: false, track: Vec::new(), untrack: Vec::new() }))
                        >
                            <Icon name="gear" />
                            {move || format!(" {}", t("lfs.manage"))}
                        </button>
                    </Show>
                </div>
                {lfs_section}
            </section>
            {large_section}
            {move || {
                let close = Callback::new(move |()| dialog.set(None));
                let done = Callback::new(move |()| {
                    reload();
                    if large.get_untracked().is_some() {
                        scan_large();
                    }
                });
                dialog
                    .get()
                    .map(|d| match d {
                        DepsDialog::Add => view! {
                            <AddSubmoduleWizard repo=path.get_value() on_close=close on_done=done />
                        }
                        .into_any(),
                        DepsDialog::Remove(p) => view! {
                            <RemoveSubmoduleWizard repo=path.get_value() path=p on_close=close on_done=done />
                        }
                        .into_any(),
                        DepsDialog::Remote(p) => view! {
                            <SubmoduleRemoteWizard repo=path.get_value() path=p on_close=close on_done=done />
                        }
                        .into_any(),
                        DepsDialog::Lfs { install, track, untrack } => {
                            let suggestions = large
                                .get_untracked()
                                .map(|r| r.suggestions.into_iter().map(|s| s.pattern).collect())
                                .unwrap_or_default();
                            view! {
                                <ConfigureLfsWizard
                                    repo=path.get_value()
                                    install=install
                                    track=track
                                    untrack=untrack
                                    suggestions=suggestions
                                    on_close=close
                                    on_done=done
                                />
                            }
                            .into_any()
                        }
                    })
            }}
        </div>
    }
}
