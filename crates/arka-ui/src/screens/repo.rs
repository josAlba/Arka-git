use arka_contract::{
    AbortOperation, AutoApplyIdentity, BranchDto, BranchesDto, Checkout, ContinueOperation,
    CreateBranch, CreateWorktree, DeleteBranch, Fetch, GhStatus, HistoryFilterDto,
    OpenAssistantWindow, Pull, Push, RepoOperation, ShowInFolder, SkipOperation, StashDto,
    StatusDto, SystemVolumes, TagInfoDto, ValidateBranchName, VcBranches, VcLfsStatus, VcStashes,
    VcStatus, VcSubmodules, VcTags, VcValidateWorktreeCreate, VcWorktrees,
    WorktreeCreateValidationDto,
};
use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::activity_view::ActivityView;
use super::assistant::{AssistantPanel, ChatWizard};
use super::changes_view::ChangesView;
use super::compare::CompareView;
use super::github::GitHubView;
use super::graph_view::GraphView;
use super::health::RepoHealthView;
use super::hooks::RepoHooksView;
use super::memory::RepoMemoryView;
use super::notes::RepoNotesView;
use super::reflog::RepoReflogView;
use super::remotes::RemoteManager;
use super::review::ReviewView;
use super::stash_tags::{
    StashConfirmKind, StashConfirmWizard, StashCreateDialog, StashesSection, TagsSection,
};
use super::submodules::RepoSubmodulesView;
use super::wizards::branch_delete::DeleteBranchesWizard;
use super::wizards::conflicts::ConflictWizard;
use super::wizards::force_push::ForcePushWizard;
use super::wizards::merge::MergeWizard;
use super::wizards::optimize::OptimizeWizard;
use super::wizards::patch_import::PatchImportWizard;
use super::wizards::rebase::RebaseWizard;
use super::wizards::reset::ResetWizard;
use super::wizards::rules_editor::RulesEditor;
use super::wizards::undo::UndoWizard;
use crate::action_tone::Tone;
use crate::autofetch::{self, Blockers};
use crate::branch_checkout::can_switch_to;
use crate::branch_pair::{BranchRef, drop_hint};
use crate::branch_row::branch_row_label;
use crate::branch_selection;
use crate::branch_tree::{
    TreeRow, branch_hue, branch_tree, closed_in, fold_key, remote_branch_tree,
};
use crate::branch_worktree;
use crate::compare::default_base;
use crate::components::archive_wizard::ArchiveWizard;
use crate::components::audit_panel::AuditPanel;
use crate::components::file_history_view::FileHistoryView;
use crate::components::highlight::Highlighted;
use crate::components::split_tool::SplitTool;
use crate::components::terminal_panel::TerminalPanel;
use crate::components::ui::{
    Callout, CommandPreview, ConfirmDanger, Dialog, Field, Splitter, Toggle, Wizard,
};
use crate::components::view_tabs::ViewTabs;
use crate::fetch_changes::{fetch_brought_changes, refs_changed};
use crate::file_history_timeline::history_reference_label;
use crate::format::{basename, format_bytes, volume_for_path, worktree_color};
use crate::i18n::{t, tf, tp, tpf, ts};
use crate::icons::Icon;
use crate::ipc::{call, stream};
use crate::panels;
use crate::repo_bars::group_remote_branches;
use crate::review::branch_target;
use crate::screens::branch_pair_flow::{
    BranchPairFlow, PairMenuItems, PairMode, pair_blocker_text,
};
use crate::screens::worktrees::WorktreeBar;
use crate::sidebar_search;
use crate::store::{RepoCommand, RepoView, Store, ToastKind, ViewContext, fallback_view};
use crate::sync_rules::{SyncDecision, SyncRequest, SyncState, decide_sync};
use crate::tab_status::tab_dot;
use crate::util::{spawn, use_async, use_async_keyed};
use crate::worktree_labels::{branch_label, dirty_badge, dirty_title};

#[component]
pub(crate) fn NewBranchDialog(
    repo: String,
    from: String,
    /// F-25: desde el Reflog la rama se crea sin mover HEAD (checkout desactivado al abrir).
    #[prop(optional)]
    keep_head: bool,
    /// #370: ruta de la pestaña (repo base) para abrir la sub-pestaña del worktree nuevo y
    /// recordar la elección. Por defecto, `repo`.
    #[prop(optional, into)]
    tab: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let tab = StoredValue::new(tab.unwrap_or_else(|| repo.clone()));
    let name = RwSignal::new(String::new());
    let checkout = RwSignal::new(!keep_head);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    // #370: crear la rama directamente en un worktree nuevo (una sola operación).
    let in_worktree = RwSignal::new(store.branch_in_worktree_pref(&tab.get_value()));
    let open_after = RwSignal::new(true);
    let wt_path = RwSignal::new(String::new());
    let path_touched = RwSignal::new(false);
    let wt_validation = RwSignal::new(None::<WorktreeCreateValidationDto>);
    Effect::new(move |_| {
        let n = name.get();
        if n.is_empty() {
            error.set(None);
            return;
        }
        spawn(async move {
            if let Ok(v) = call(ValidateBranchName { name: n }).await {
                error.try_set(if v.valid { None } else { v.error });
            }
        });
    });
    let repo = StoredValue::new(repo);
    let from = StoredValue::new(from);
    // Worktrees y volúmenes solo se consultan si se marca la casilla.
    let worktrees = use_async(move || {
        let wanted = in_worktree.get();
        let repo = repo.get_value();
        async move {
            if wanted {
                call(VcWorktrees { repo }).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let volumes = use_async(move || {
        let wanted = in_worktree.get();
        async move {
            if wanted {
                call(SystemVolumes).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    // F-16.5: validación en vivo de la rama y de la carpeta (sugerida según F-16.7).
    Effect::new(move |_| {
        let n = name.get();
        let p = wt_path.get();
        if !in_worktree.get() || n.trim().is_empty() {
            wt_validation.set(None);
            return;
        }
        let msg = VcValidateWorktreeCreate {
            repo: repo.get_value(),
            branch: n.trim().to_string(),
            from: Some(from.get_value()),
            path: p,
            create_branch: true,
            base: None,
        };
        spawn(async move {
            if let Ok(v) = call(msg).await {
                if path_touched.try_get_untracked() == Some(false)
                    && !v.suggested_path.is_empty()
                    && wt_path
                        .try_get_untracked()
                        .is_some_and(|p| p != v.suggested_path)
                {
                    wt_path.set(v.suggested_path.clone());
                }
                wt_validation.try_set(Some(v));
            }
        });
    });
    let wt_valid = move || wt_validation.with(|v| v.as_ref().map(|v| v.valid));
    let path_error = Signal::derive(move || {
        wt_validation.with(|v| {
            v.as_ref()
                .and_then(|v| v.path_error.clone().or_else(|| v.branch_error.clone()))
        })
    });
    let next_color = move || {
        worktrees.data.with(|w| {
            let used: Vec<u8> = w
                .as_ref()
                .and_then(Option::as_ref)
                .map(|l| l.iter().map(|w| w.color).collect())
                .unwrap_or_default();
            branch_worktree::preview_color(&used)
        })
    };
    let free_space = move || {
        let path = wt_path.get();
        volumes.data.with(|v| {
            v.as_ref()
                .and_then(Option::as_ref)
                .and_then(|list| volume_for_path(list, &path).cloned())
        })
    };
    let set_in_worktree = move |value: bool| {
        in_worktree.set(value);
        store.set_branch_in_worktree_pref(&tab.get_value(), value);
    };

    let create = move || {
        busy.set(true);
        let n = name.get_untracked().trim().to_string();
        if in_worktree.get_untracked() {
            let path = wt_path.get_untracked().trim().to_string();
            let msg = CreateWorktree {
                repo: repo.get_value(),
                branch: n.clone(),
                from: Some(from.get_value()),
                path: path.clone(),
                create_branch: true,
            };
            let open = open_after.get_untracked().then(|| tab.get_value());
            spawn(async move {
                match call(msg).await {
                    Ok(()) => {
                        store.success(
                            tf("repo.branch_wt_created", &[("name", n)]),
                            Some(path.clone()),
                        );
                        if let Some(tab) = open {
                            store.set_worktree(&tab, Some(path));
                        }
                        on_done.try_run(());
                        on_close.try_run(());
                    }
                    Err(e) => store.report(&e, &t("repo.branch_wt_failed")),
                }
                busy.try_set(false);
            });
            return;
        }
        let msg = CreateBranch {
            repo: repo.get_value(),
            name: n.clone(),
            from: from.get_value(),
            checkout: checkout.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(tf("repo.branch_created", &[("name", n)]), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("repo.branch_create_failed")),
            }
            busy.try_set(false);
        });
    };
    let can_create = move || {
        branch_worktree::can_confirm(
            !name.get().is_empty() && error.get().is_none(),
            in_worktree.get(),
            wt_valid(),
        ) && !busy.get()
    };
    view! {
        <Dialog
            title=move || t("repo.new_branch")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn primary" disabled=move || !can_create() on:click=move |_| create()>
                        {move || if in_worktree.get() { t("repo.create_branch_wt") } else { t("repo.create_branch") }}
                    </button>
                }
                    .into_any()
            })
        >
            <Field label=move || t("repo.branch_name") error=error help=move || t("repo.branch_name_help")>
                <input
                    class=move || if error.get().is_some() { "input invalid" } else { "input" }
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                    autofocus
                    on:keydown=move |e| {
                        if e.key() == "Enter" && can_create() {
                            create();
                        }
                    }
                />
            </Field>
            <div class="muted">{move || t("repo.from_prefix")} <strong class="mono">{from.get_value()}</strong></div>
            <Toggle
                checked=in_worktree
                on_change=set_in_worktree
                label=move || t("repo.branch_in_worktree")
            />
            <Show
                when=move || in_worktree.get()
                fallback=move || view! {
                    <Toggle checked=checkout on_change=move |v| checkout.set(v) label=move || t("repo.checkout_new") />
                }
            >
                <div class="branch-wt-options">
                    <Field
                        label=move || t("worktrees.path_label")
                        error=path_error
                        help=move || t("repo.branch_wt_path_help")
                    >
                        <input
                            class=move || if path_error.get().is_some() { "input mono invalid" } else { "input mono" }
                            prop:value=move || wt_path.get()
                            on:input=move |e| {
                                path_touched.set(true);
                                wt_path.set(event_target_value(&e));
                            }
                        />
                    </Field>
                    <div class="branch-wt-meta">
                        <span class="branch-wt-color">
                            <span
                                class="worktree-dot"
                                style=move || format!("background: {}", worktree_color(next_color()))
                                aria-hidden="true"
                            ></span>
                            {move || t("repo.branch_wt_color")}
                        </span>
                        {move || free_space().map(|v| {
                            let low = v.is_low_space;
                            view! {
                                <span class=if low { "badge low" } else { "badge" }>
                                    {format_bytes(v.available_bytes)} " " {move || t("worktrees.free")}
                                </span>
                            }
                        })}
                    </div>
                    <Toggle
                        checked=open_after
                        on_change=move |v| open_after.set(v)
                        label=move || t("repo.branch_wt_open")
                    />
                    <Callout kind="info">
                        {move || tf(
                            "repo.branch_wt_summary",
                            &[
                                ("name", if name.get().trim().is_empty() { "…".to_string() } else { name.get().trim().to_string() }),
                                ("from", from.get_value()),
                                ("path", if wt_path.get().trim().is_empty() { "…".to_string() } else { wt_path.get().trim().to_string() }),
                            ],
                        )}
                    </Callout>
                </div>
            </Show>
            <CommandPreview>
                {move || {
                    branch_worktree::command(
                        &name.get(),
                        &from.get_value(),
                        &wt_path.get(),
                        in_worktree.get(),
                        checkout.get(),
                    )
                }}
            </CommandPreview>
        </Dialog>
    }
}

#[component]
fn DeleteBranchWizard(
    repo: String,
    branch: BranchDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let force = RwSignal::new(false);
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let short = branch.short_name.clone();
    let repo = StoredValue::new(repo);
    let short_sv = StoredValue::new(short.clone());
    let run = move || {
        busy.set(true);
        let name = short_sv.get_value();
        let msg = DeleteBranch {
            repo: repo.get_value(),
            name: name.clone(),
            force: force.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(tf("repo.branch_deleted", &[("name", name)]), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("repo.branch_delete_failed")),
            }
            busy.try_set(false);
        });
    };
    let branch = StoredValue::new(branch);
    let body = move || {
        let b = branch.get_value();
        if step.get() == 0 {
            view! {
                <ul class="summary-list">
                    <li>
                        {move || t("repo.branch_local")} <strong>{b.short_name.clone()}</strong> " (commit "
                        <span class="mono">{b.head.chars().take(7).collect::<String>()}</span> ")"
                    </li>
                    <li>
                        {match &b.upstream {
                            Some(u) => tf("repo.branch_upstream", &[("upstream", u.clone())]),
                            None => t("repo.branch_no_remote"),
                        }}
                    </li>
                    {(b.ahead > 0)
                        .then(|| view! { <li style="color: var(--warn)">{tf("repo.branch_ahead", &[("n", b.ahead.to_string())])}</li> })}
                </ul>
                <Toggle
                    checked=force
                    on_change=move |v| force.set(v)
                    label=move || t("repo.branch_force")
                />
            }
            .into_any()
        } else {
            let name = b.short_name.clone();
            let confirm_name = name.clone();
            view! {
                {move || {
                    let confirm_name = confirm_name.clone();
                    if force.get() {
                        view! {
                            <Callout kind="danger">
                                {move || t("repo.branch_force_warning")}
                            </Callout>
                            <Field label=move || tf("repo.branch_confirm_type", &[("name", confirm_name.clone())])>
                                <input
                                    class="input mono"
                                    prop:value=move || typed.get()
                                    on:input=move |e| typed.set(event_target_value(&e))
                                    autofocus
                                />
                            </Field>
                        }
                            .into_any()
                    } else {
                        view! {
                            <Callout kind="warn">
                                {move || t("repo.branch_delete_safe")}
                            </Callout>
                        }
                            .into_any()
                    }
                }}
                <CommandPreview>
                    {move || format!("git branch {} {}", if force.get() { "-D" } else { "-d" }, b.short_name)}
                </CommandPreview>
            }
            .into_any()
        }
    };
    view! {
        <Wizard
            title=move || tf("repo.branch_delete_title", &[("name", short.clone())])
            steps=vec![ts("common.review"), ts("common.confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| if step.get_untracked() == 0 { step.set(1) } else { run() }
            next_danger=Signal::derive(move || step.get() == 1)
            next_label=Signal::derive(move || (step.get() == 1).then(|| t("repo.branch_delete")))
            next_disabled=Signal::derive(move || step.get() == 1 && force.get() && typed.get() != short_sv.get_value())
            busy=busy
        >
            {body}
        </Wizard>
    }
}

#[component]
fn Sidebar(
    repo: String,
    #[prop(into)] active: Signal<Option<String>>,
    #[prop(into)] branches: Signal<Option<BranchesDto>>,
    #[prop(into)] status: Signal<Option<StatusDto>>,
    stashes: crate::util::Async<Vec<StashDto>>,
    tags: crate::util::Async<Vec<TagInfoDto>>,
    #[prop(into)] tick: Signal<u32>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let new_from = RwSignal::new(None::<String>);
    let del = RwSignal::new(None::<BranchDto>);
    // F-05 (#407): selección múltiple de ramas locales, acción de lote y menú de carpeta.
    let selected = RwSignal::new(Vec::<String>::new());
    let last_selected = RwSignal::new(None::<String>);
    let batch_delete = RwSignal::new(None::<Vec<String>>);
    let folder_menu = RwSignal::new(None::<(String, f64, f64)>);
    let open_local = RwSignal::new(true);
    let open_remote = RwSignal::new(false);
    // Stashes y tags consultan Git aunque sus secciones estén plegadas.
    let git_missing = Memo::new(move |_| {
        [stashes.error.get(), tags.error.get()]
            .into_iter()
            .flatten()
            .any(|err| err.code == "git.not-installed")
    });
    let branch_colors = store.repo(&repo).branch_colors;
    // #382 / #390: carpetas plegadas de los árboles de ramas (locales y de cada remoto, con
    // claves de `fold_key` para que el plegado no se comparta entre ámbitos).
    let closed_folders = RwSignal::new(Vec::<String>::new());
    // #384: búsqueda de la barra lateral. Mientras hay texto las carpetas con coincidencias se
    // despliegan solas; el plegado guardado no se toca, así que al limpiar vuelve tal cual.
    let query = RwSignal::new(String::new());
    let searching = move || !query.with(|q| q.trim().is_empty());
    let hit = move |name: &str| query.with(|q| sidebar_search::matches(name, q));
    let query_signal = Signal::derive(move || query.get());
    let all_local_names = Signal::derive(move || {
        branches.with(|b| {
            b.as_ref()
                .map(|b| {
                    b.local
                        .iter()
                        .map(|l| l.short_name.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    });
    let visible_local_names = move || {
        branches.with(|b| {
            b.as_ref()
                .map(|b| {
                    b.local
                        .iter()
                        .filter(|l| hit(&l.short_name))
                        .map(|l| l.short_name.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    };
    let add_remote = RwSignal::new(false);
    let base = StoredValue::new(repo);
    // #328: ruta activa reactiva; las secciones la reciben como señal y no se recrean.
    let active_repo = Memo::new(move |_| {
        crate::active_worktree::active_repo(&base.get_value(), active.get().as_deref())
    });
    let current = move || active_repo.get();
    let worktrees = use_async(move || {
        tick.track();
        call(VcWorktrees { repo: current() })
    });
    let worktrees_open = RwSignal::new(true);

    // F-29.2: si un hook (post-checkout) hace fallar el cambio, el panel ofrece «Reintentar».
    let retry_checkout = StoredValue::new(None::<Callback<String>>);
    let checkout = move |reference: String| {
        let repo = current();
        spawn(async move {
            match call(Checkout {
                repo,
                reference: reference.clone(),
            })
            .await
            {
                Ok(()) => {
                    store.success(tf("repo.switched", &[("ref", reference.clone())]), None);
                    on_changed.try_run(());
                }
                Err(e) => {
                    let retry = retry_checkout.try_get_value().flatten().map(|cb| {
                        let reference = reference.clone();
                        Callback::new(move |()| {
                            cb.try_run(reference.clone());
                        })
                    });
                    store.report_retry(&e, &tf("repo.switch_failed", &[("ref", reference)]), retry);
                }
            }
        });
    };
    retry_checkout.set_value(Some(Callback::new(checkout)));
    // La vista activa vive en el repo base (`RepoScreen` la lee de ahí); el filtro, la
    // selección y el reveal, en el worktree activo, que es el que pinta el grafo.
    let show_only = move |name: String| {
        let path = current();
        store.set_filter(
            &path,
            HistoryFilterDto {
                branches: vec![name],
                ..Default::default()
            },
        );
        store.set_view(&base.get_value(), RepoView::Graph);
    };
    // #156: un clic en una rama selecciona su tip y abre el detalle sin filtrar el grafo
    // (como GitKraken). Solo se quita un filtro de ramas activo que la dejaría fuera.
    let focus_branch = move |name: String, head: String| {
        let path = current();
        store.unfilter_branch(&path, &name);
        store.set_view(&base.get_value(), RepoView::Graph);
        store.reveal_commit(&path, head);
    };

    // F-30: menú contextual de una rama con «Comparar con…» (la rama es la comparada).
    let branch_menu = RwSignal::new(None::<(String, f64, f64)>);
    // F-38.1: «Archivar…» una rama desde su menú contextual.
    let archive_ref = RwSignal::new(None::<String>);
    let open_branch_menu = move |name: String, event: web_sys::MouseEvent| {
        event.prevent_default();
        branch_menu.set(Some((
            name,
            f64::from(event.client_x()),
            f64::from(event.client_y()),
        )));
    };
    let open_folder_menu = move |folder: String, event: web_sys::MouseEvent| {
        event.prevent_default();
        folder_menu.set(Some((
            folder,
            f64::from(event.client_x()),
            f64::from(event.client_y()),
        )));
    };
    // #369: el menú contextual también se abre con el teclado (tecla Menú o Shift+F10) y su
    // primera opción recibe el foco.
    let key_branch_menu = move |name: String, e: web_sys::KeyboardEvent| {
        let key = e.key();
        if !(key == "ContextMenu" || (key == "F10" && e.shift_key())) {
            return;
        }
        e.prevent_default();
        let (x, y) = e
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .map(|el| {
                let r = el.get_bounding_client_rect();
                (r.left() + 24.0, r.bottom())
            })
            .unwrap_or((0.0, 0.0));
        branch_menu.set(Some((name, x, y)));
        request_animation_frame(|| {
            if let Some(el) = document()
                .query_selector(".side-branch-menu .ctx-item")
                .ok()
                .flatten()
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = el.focus();
            }
        });
    };

    // #369: arrastrar una rama sobre otra abre el menú de acciones (nunca ejecuta nada).
    let drag_src = RwSignal::new(None::<BranchRef>);
    let drag_over = RwSignal::new(None::<String>);
    let drag_status = RwSignal::new(String::new());
    let pair = RwSignal::new(None::<(BranchRef, PairMode)>);
    let current_branch = move || {
        branches.with_untracked(|b| {
            b.as_ref()
                .and_then(|b| b.local.iter().find(|l| l.is_current))
                .map(|l| l.short_name.clone())
        })
    };
    let ref_of = move |name: &str| {
        branches.with_untracked(|b| {
            b.as_ref()
                .and_then(|b| b.remote.iter().find(|r| r.short_name == name))
                .map(|r| BranchRef::remote(r.remote.clone().unwrap_or_default(), name))
                .unwrap_or_else(|| BranchRef::local(name))
        })
    };
    let drag_start = move |name: String, e: web_sys::DragEvent| {
        if let Some(dt) = e.data_transfer() {
            let _ = dt.set_data("text/plain", &name);
            let _ = dt.set_data("application/x-arka-branch", &name);
            dt.set_effect_allowed("move");
        }
        drag_status.set(tf("pair.drag_start", &[("source", name.clone())]));
        drag_src.set(Some(ref_of(&name)));
    };
    let drag_end = move |_: web_sys::DragEvent| {
        drag_src.set(None);
        drag_over.set(None);
    };
    let hint_for = move |target: &str| {
        let src = drag_src.get_untracked()?;
        Some((
            src.clone(),
            drop_hint(&src, &ref_of(target), current_branch().as_deref(), false),
        ))
    };
    let drag_enter = move |target: String, e: web_sys::DragEvent| {
        let Some((src, hint)) = hint_for(&target) else {
            return;
        };
        if hint.valid {
            e.prevent_default();
            if let Some(dt) = e.data_transfer() {
                dt.set_drop_effect("move");
            }
        }
        if drag_over.get_untracked().as_deref() != Some(target.as_str()) {
            let text = match (&hint.valid, &hint.reason) {
                (true, _) => tf(
                    "pair.drag_over",
                    &[("source", src.name), ("target", target.clone())],
                ),
                (false, Some(reason)) => tf(
                    "pair.drag_invalid",
                    &[
                        ("target", target.clone()),
                        ("reason", pair_blocker_text(reason)),
                    ],
                ),
                (false, None) => String::new(),
            };
            drag_status.set(text);
            drag_over.set(Some(target));
        }
    };
    let drag_leave = move |target: String| {
        if drag_over.get_untracked().as_deref() == Some(target.as_str()) {
            drag_over.set(None);
        }
    };
    let drop_on = move |target: String, e: web_sys::DragEvent| {
        e.prevent_default();
        let hint = hint_for(&target);
        drag_over.set(None);
        let Some((src, hint)) = hint else {
            return;
        };
        drag_src.set(None);
        if hint.valid {
            pair.set(Some((
                src,
                PairMode::Menu {
                    target: ref_of(&target),
                    x: f64::from(e.client_x()),
                    y: f64::from(e.client_y()),
                },
            )));
        }
    };
    // Clase de la fila durante el arrastre: destino válido o no (con el motivo en el título).
    let row_class = move |base: &str, name: &str| {
        let over = drag_over.with(|o| o.as_deref() == Some(name));
        if !over {
            return base.to_string();
        }
        let valid = drag_src.with(|s| {
            s.as_ref().is_some_and(|src| {
                drop_hint(src, &ref_of(name), current_branch().as_deref(), false).valid
            })
        });
        format!(
            "{base} {}",
            if valid { "drop-target" } else { "drop-invalid" }
        )
    };

    let branch_row = move |b: BranchDto, label: String, depth: usize| {
        {
            let short = b.short_name.clone();
            // #382: el punto lleva el color del carril de la rama en el grafo.
            let dot_color = branch_colors
                .with(|m| m.get(&short).copied())
                .unwrap_or_else(|| branch_hue(&short));
            let current = b.is_current;
            let (s1, s2, s3, s4, s5) = (
                short.clone(),
                short.clone(),
                short.clone(),
                short.clone(),
                short.clone(),
            );
            let (s6, s7, s8, s9, s10) = (
                short.clone(),
                short.clone(),
                short.clone(),
                short.clone(),
                short.clone(),
            );
            let (d1, d2, d3, d4, d5, d6) = (
                short.clone(),
                short.clone(),
                short.clone(),
                short.clone(),
                short.clone(),
                short.clone(),
            );
            let bd = b.clone();
            let head_click = b.head.clone();
            let (ahead, behind, counterpart) = (b.ahead, b.behind, b.counterpart);
            // #390: en el árbol la fila muestra solo el final; el nombre accesible, la rama entera.
            let label_name = short.clone();
            // F-05: el nombre accesible reúne lo que la fila enseña con iconos.
            let aria = move || {
                let state = if current {
                    t("repo.branch_current")
                } else {
                    String::new()
                };
                let remote = if counterpart {
                    t("repo.branch_remote_too")
                } else {
                    t("repo.branch_local_only")
                };
                branch_row_label(&label_name, ahead, behind, &[&state, &remote])
            };
            view! {
                // F-05: la fila es un botón (teclado); las acciones son hermanas, no hijas,
                // para no anidar controles interactivos (axe `nested-interactive`).
                <div
                    class=move || {
                        let base = if current { "branch-row current" } else { "branch-row" };
                        let base = format!(
                            "{base}{}",
                            if selected.with(|s| s.iter().any(|n| n == &s9)) { " selected" } else { "" }
                        );
                        row_class(&base, &d1)
                    }
                    style=format!("--depth: {depth}")
                    data-branch=d2
                    on:dragover=move |e: web_sys::DragEvent| drag_enter(d3.clone(), e)
                    on:dragleave=move |_| drag_leave(d4.clone())
                    on:drop=move |e: web_sys::DragEvent| drop_on(d5.clone(), e)
                >
                <input
                    type="checkbox"
                    class="branch-check"
                    prop:checked=move || selected.with(|s| s.iter().any(|n| n == &s6))
                    aria-label=move || tf("repo.branch_select", &[("name", s7.clone())])
                    on:click=move |e: web_sys::MouseEvent| e.stop_propagation()
                    on:change=move |_| {
                        selected.update(|s| branch_selection::toggle(s, &s8));
                        last_selected.set(Some(s10.clone()));
                    }
                />
                <button
                    type="button"
                    class=if current { "side-item branch current" } else { "side-item branch" }
                    data-search-result=""
                    data-checkout=(!current).then(|| short.clone())
                    aria-label=aria
                    aria-describedby="side-drag-hint"
                    draggable="true"
                    on:dragstart=move |e: web_sys::DragEvent| drag_start(d6.clone(), e)
                    on:dragend=drag_end
                    on:click=move |e: web_sys::MouseEvent| {
                        let name = s4.clone();
                        if e.shift_key() {
                            let anchor = last_selected.get_untracked().unwrap_or_else(|| name.clone());
                            let visible = visible_local_names();
                            selected.update(|s| {
                                branch_selection::shift_select(s, &visible, &anchor, &name)
                            });
                            if last_selected.get_untracked().is_none() {
                                last_selected.set(Some(name));
                            }
                        } else if e.ctrl_key() || e.meta_key() {
                            selected.update(|s| branch_selection::toggle(s, &name));
                            last_selected.set(Some(name));
                        } else {
                            focus_branch(name, head_click.clone());
                        }
                    }
                    on:keydown={
                        let name = s5.clone();
                        move |e: web_sys::KeyboardEvent| key_branch_menu(name.clone(), e)
                    }
                    on:contextmenu=move |e| open_branch_menu(s5.clone(), e)
                    on:dblclick=move |_| {
                        if !current {
                            checkout(s1.clone());
                        }
                    }
                    title=move || t("repo.checkout_hint")
                >
                    <span class="side-ico">
                        {if current {
                            view! { <span class="dot current" /> }.into_any()
                        } else {
                            view! { <span class="branch-dot" style=format!("background: var(--lane-{})", dot_color % 8) /> }.into_any()
                        }}
                    </span>
                    // Los " " no se pintan (flex), pero separan las palabras del texto visible
                    // para que coincida con el nombre accesible (WCAG 2.5.3).
                    <span class="grow ellipsis" title=short.clone()>
                        <Highlighted full=short.clone() label=label query=query_signal />
                    </span>
                    " "
                    <span class="side-ico" title=move || if counterpart { t("repo.branch_remote_too") } else { t("repo.branch_local_only") }>
                        {counterpart.then(|| view! { <Icon name="cloud" /> })}
                    </span>
                    {(ahead > 0).then(|| view! { <span class="badge up">"↑" {ahead}</span> " " })}
                    {(behind > 0).then(|| view! { <span class="badge down">"↓" {behind}</span> })}
                </button>
                    <span class="actions">
                        <button type="button" class="btn ghost sm" aria-label=move || t("repo.filter_branch") title=move || t("repo.filter_branch") on:click=move |e| { e.stop_propagation(); show_only(s2.clone()) }>
                            <Icon name="target" />
                        </button>
                        <button type="button" class="btn ghost sm" aria-label=move || t("repo.branch_from_here") title=move || t("repo.branch_from_here") on:click=move |e| { e.stop_propagation(); new_from.set(Some(s3.clone())) }>
                            <Icon name="plus" />
                        </button>
                        {(!current)
                            .then(|| {
                                view! {
                                    <button type="button" class="btn ghost sm" aria-label=move || t("repo.branch_delete") title=move || t("repo.branch_delete") on:click=move |e| { e.stop_propagation(); del.set(Some(bd.clone())) }>
                                        <Icon name="close" />
                                    </button>
                                }
                            })}
                    </span>
                </div>
            }.into_any()
        }
    };

    // #382 / #390: fila de carpeta del árbol. `scope` es `None` (locales) o el remoto.
    let folder_row = move |scope: Option<String>,
                           path: String,
                           label: String,
                           depth: usize,
                           count: usize,
                           open: bool| {
        let toggle = fold_key(scope.as_deref(), &path);
        // Con búsqueda las carpetas se despliegan solas y no se pliegan (#384).
        let can_toggle = !searching();
        let title = match &scope {
            Some(remote) => format!("{remote}/{path}"),
            None => path.clone(),
        };
        let is_local = scope.is_none();
        let check_path = path.clone();
        let change_path = path.clone();
        let aria_path = path.clone();
        let menu_path = path.clone();
        let data_path = path.clone();
        let button_path = path.clone();
        view! {
            <div
                class="branch-folder-row"
                style=format!("--depth: {depth}")
                data-folder=data_path
            >
                {is_local.then(|| {
                    let check_all = check_path.clone();
                    let check_some = check_path.clone();
                    let change_path = change_path.clone();
                    let aria_path = aria_path.clone();
                    view! {
                        <input
                            type="checkbox"
                            class="branch-check"
                            prop:checked=move || {
                                branch_selection::folder_all_selected(
                                    &selected.get(),
                                    &all_local_names.get(),
                                    &check_all,
                                )
                            }
                            prop:indeterminate=move || {
                                let all = all_local_names.get();
                                let selected_names = selected.get();
                                branch_selection::folder_some_selected(
                                    &selected_names,
                                    &all,
                                    &check_some,
                                ) && !branch_selection::folder_all_selected(
                                    &selected_names,
                                    &all,
                                    &check_some,
                                )
                            }
                            aria-label=move || {
                                tf("repo.branch_select_folder", &[("folder", aria_path.clone())])
                            }
                            on:change=move |_| {
                                let folder = change_path.clone();
                                selected.update(|s| {
                                    branch_selection::toggle_folder(
                                        s,
                                        &all_local_names.get_untracked(),
                                        &folder,
                                    )
                                });
                            }
                        />
                    }
                })}
                <button
                    type="button"
                    class="side-item branch-folder"
                    data-folder=button_path
                    style=format!("--depth: {depth}")
                    aria-expanded=open.to_string()
                    aria-label=format!("{title} ({count})")
                    title=title
                    on:click=move |_| {
                        if can_toggle {
                            closed_folders.update(|c| {
                                if let Some(i) = c.iter().position(|p| p == &toggle) {
                                    c.remove(i);
                                } else {
                                    c.push(toggle.clone());
                                }
                            });
                        }
                    }
                    on:contextmenu=move |e| {
                        if is_local {
                            open_folder_menu(menu_path.clone(), e);
                        }
                    }
                >
                    <span class="side-ico folder-chevron">
                        {if open {
                            view! { <Icon name="chevron-down" /> }.into_any()
                        } else {
                            view! { <Icon name="chevron-right" /> }.into_any()
                        }}
                    </span>
                    <span class="grow ellipsis">{label}</span>
                    " "
                    <span class="folder-count">{count}</span>
                </button>
            </div>
        }
        .into_any()
    };
    // Carpetas plegadas de un ámbito; con búsqueda, ninguna (#384).
    let closed_for = move |scope: Option<&str>| {
        if searching() {
            Vec::new()
        } else {
            closed_folders.with(|keys| closed_in(scope, keys))
        }
    };
    let local_matches = move || {
        branches.with(|b| {
            b.as_ref()
                .map_or(0, |b| b.local.iter().filter(|x| hit(&x.short_name)).count())
        })
    };
    // #382: ramas locales en árbol por prefijo (`claude/…` → carpeta `claude`).
    let local = move || {
        let list: Vec<BranchDto> = branches
            .get()
            .map(|b| b.local)
            .unwrap_or_default()
            .into_iter()
            .filter(|b| hit(&b.short_name))
            .collect();
        let names: Vec<&str> = list.iter().map(|b| b.short_name.as_str()).collect();
        let rows = branch_tree(&names, &closed_for(None));
        rows.into_iter()
            .map(|row| match row {
                TreeRow::Folder {
                    path,
                    label,
                    depth,
                    count,
                    open,
                } => folder_row(None, path, label, depth, count, open),
                TreeRow::Branch {
                    index,
                    label,
                    depth,
                } => branch_row(list[index].clone(), label, depth),
            })
            .collect_view()
    };
    // #281: ramas remotas agrupadas por remoto. Las de un remoto configurado se pintan bajo
    // su fila de `RemoteManager` (nombre y URLs), así cada remoto aparece una sola vez.
    let remote_groups = move || {
        branches.with(|b| {
            let Some(b) = b.as_ref() else {
                return Vec::new();
            };
            let configured: Vec<&str> = b.remotes.iter().map(|r| r.name.as_str()).collect();
            let remote_of: Vec<&str> = b
                .remote
                .iter()
                .map(|x| x.remote.as_deref().unwrap_or("?"))
                .collect();
            group_remote_branches(&configured, &remote_of)
                .into_iter()
                .map(|g| {
                    let list = g.branches.iter().map(|&i| b.remote[i].clone()).collect();
                    (g.name, g.configured, list)
                })
                .collect::<Vec<(String, bool, Vec<BranchDto>)>>()
        })
    };
    let remote_row = move |b: BranchDto, label: String, depth: usize| {
        {
            {
                let short = b.short_name.clone();
                let (s1, s2, s3) = (short.clone(), short.clone(), short.clone());
                let s4 = short.clone();
                let (d1, d2, d3, d4, d5, d6) = (short.clone(), short.clone(), short.clone(), short.clone(), short.clone(), short.clone());
                let head_click = b.head.clone();
                let has_local = b.counterpart;
                // #390: en el árbol la fila muestra solo el final; el nombre accesible, la rama entera.
                let label_aria = short.clone();
                // F-05: el nombre accesible empieza por el texto visible (`origin/rama`).
                let aria = move || {
                    let local = if has_local { t("repo.branch_has_local") } else { String::new() };
                    branch_row_label(&label_aria, 0, 0, &[&local])
                };
                view! {
                    <div
                        class=move || row_class("branch-row", &d1)
                        style=format!("--depth: {depth}")
                        data-branch=d2
                        on:dragover=move |e: web_sys::DragEvent| drag_enter(d3.clone(), e)
                        on:dragleave=move |_| drag_leave(d4.clone())
                        on:drop=move |e: web_sys::DragEvent| drop_on(d5.clone(), e)
                    >
                    <button
                        type="button"
                        class="side-item branch remote"
                        data-search-result=""
                        data-checkout=short.clone()
                        aria-label=aria
                        aria-describedby="side-drag-hint"
                        draggable="true"
                        on:dragstart=move |e: web_sys::DragEvent| drag_start(d6.clone(), e)
                        on:dragend=drag_end
                        on:click=move |_| focus_branch(s3.clone(), head_click.clone())
                        on:keydown={
                            let name = s4.clone();
                            move |e: web_sys::KeyboardEvent| key_branch_menu(name.clone(), e)
                        }
                        on:contextmenu=move |e| open_branch_menu(s4.clone(), e)
                        on:dblclick=move |_| checkout(s1.clone())
                        title=move || t("repo.branch_tracks_remote")
                    >
                        <span class="side-ico"><Icon name="branch" /></span>
                        <span class="grow ellipsis" title=short.clone()>
                            <Highlighted full=short.clone() label=label query=query_signal />
                        </span>
                        {has_local.then(|| view! { <span class="side-ico" title=move || t("repo.branch_has_local")><Icon name="computer" /></span> })}
                    </button>
                        <span class="actions">
                            <button type="button" class="btn ghost sm" aria-label=move || t("repo.filter_branch") title=move || t("repo.filter_branch") on:click=move |e| { e.stop_propagation(); show_only(s2.clone()) }>
                                <Icon name="target" />
                            </button>
                        </span>
                    </div>
                }
            }
        }
        .into_any()
    };
    // #390: ramas de un remoto en árbol por prefijo (sin el remoto) y, con búsqueda, solo las
    // que coinciden (#384).
    let remote_items = move |remote: String, list: Vec<BranchDto>| {
        let list: Vec<BranchDto> = list.into_iter().filter(|b| hit(&b.short_name)).collect();
        let names: Vec<&str> = list.iter().map(|b| b.short_name.as_str()).collect();
        let rows = remote_branch_tree(&remote, &names, &closed_for(Some(&remote)));
        rows.into_iter()
            .map(|row| match row {
                TreeRow::Folder {
                    path,
                    label,
                    depth,
                    count,
                    open,
                } => folder_row(Some(remote.clone()), path, label, depth, count, open),
                TreeRow::Branch {
                    index,
                    label,
                    depth,
                } => remote_row(list[index].clone(), label, depth),
            })
            .collect_view()
    };
    let branches_of = Callback::new(move |remote: String| {
        let list = remote_groups()
            .into_iter()
            .find(|(name, configured, _)| *configured && *name == remote)
            .map(|(_, _, list)| list)
            .unwrap_or_default();
        remote_items(remote, list).into_any()
    });
    // Ramas de remotos que ya no están configurados: conservan su propia cabecera.
    let orphan_remotes = move || {
        remote_groups()
            .into_iter()
            .filter(|(_, configured, _)| !configured)
            .map(|(remote, _, list)| {
                view! {
                    <div class="remote-group orphan">
                        <div class="side-sub">
                            <Icon name="cloud" /> " " {remote.clone()}
                        </div>
                        {remote_items(remote, list)}
                    </div>
                }
            })
            .collect_view()
    };

    let branch_names = Signal::derive(move || {
        branches.get().map(|b| {
            b.local
                .into_iter()
                .map(|x| x.short_name)
                .collect::<Vec<String>>()
        })
    });
    let has_remote = Signal::derive(move || branches.get().is_some_and(|b| !b.remotes.is_empty()));
    // #92: sin cambios el stash no guardaría nada; el botón de crear queda deshabilitado.
    let has_changes = Signal::derive(move || {
        status.get().is_some_and(|s| {
            !s.staged.is_empty() || !s.unstaged.is_empty() || !s.conflicted.is_empty()
        })
    });
    let show_tag = Callback::new(show_only);

    // #384: coincidencias por sección (para ocultar las vacías y anunciar el total).
    let remote_matches = move || {
        branches.with(|b| {
            b.as_ref().map_or(0, |b| {
                b.remote.iter().filter(|x| hit(&x.short_name)).count()
            })
        })
    };
    let remotes_shown = Signal::derive(move || {
        searching().then(|| {
            remote_groups()
                .into_iter()
                .filter(|(_, _, list)| list.iter().any(|b| hit(&b.short_name)))
                .map(|(name, ..)| name)
                .collect::<Vec<String>>()
        })
    });
    let worktree_name = |w: &arka_contract::WorktreeDto| {
        w.branch
            .clone()
            .unwrap_or_else(|| basename(&w.path).to_string())
    };
    let worktree_matches = move || {
        worktrees.data.with(|l| {
            l.as_ref().map_or(0, |l| {
                l.iter()
                    .filter(|w| hit(&worktree_name(w)) || hit(&w.path))
                    .count()
            })
        })
    };
    let stash_matches = move || {
        stashes.data.with(|l| {
            l.as_ref().map_or(0, |l| {
                l.iter()
                    .filter(|x| hit(&x.message) || hit(&format!("stash@{{{}}}", x.index)))
                    .count()
            })
        })
    };
    let tag_matches = move || {
        tags.data.with(|l| {
            l.as_ref()
                .map_or(0, |l| l.iter().filter(|x| hit(&x.name)).count())
        })
    };
    let total_matches = move || {
        local_matches() + remote_matches() + worktree_matches() + stash_matches() + tag_matches()
    };
    let search_input = NodeRef::<leptos::html::Input>::new();
    let focus_search = move || {
        if let Some(input) = search_input.get_untracked() {
            let _ = input.focus();
        }
    };
    let clear_search = move || {
        query.set(String::new());
        focus_search();
    };
    // #384: con búsqueda, ↑/↓ recorren los resultados, Enter cambia a la rama y Esc limpia.
    // `/` con la barra enfocada lleva al buscador.
    let on_sidebar_keydown = move |e: web_sys::KeyboardEvent| {
        let key = e.key();
        let target = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlElement>().ok());
        let in_input = target
            .as_ref()
            .is_some_and(|t| matches!(t.tag_name().as_str(), "INPUT" | "TEXTAREA"));
        if key == "/" && !in_input && !e.ctrl_key() && !e.meta_key() && !e.alt_key() {
            e.prevent_default();
            focus_search();
            return;
        }
        if !searching() {
            return;
        }
        let results: Vec<web_sys::HtmlElement> = document()
            .query_selector_all("#repo-sidebar [data-search-result]")
            .ok()
            .map(|nodes| {
                (0..nodes.length())
                    .filter_map(|i| nodes.item(i))
                    .filter_map(|n| n.dyn_into::<web_sys::HtmlElement>().ok())
                    .collect()
            })
            .unwrap_or_default();
        let current = target.as_ref().and_then(|t| {
            results
                .iter()
                .position(|r| r.is_same_node(Some(t.as_ref())))
        });
        match key.as_str() {
            "Escape" => {
                e.prevent_default();
                clear_search();
            }
            "Enter" if current.is_some() => {
                if let Some(name) = target
                    .as_ref()
                    .and_then(|t| t.get_attribute("data-checkout"))
                {
                    e.prevent_default();
                    checkout(name);
                }
            }
            _ => {
                if let Some(next) = sidebar_search::result_key_target(&key, current, results.len())
                {
                    e.prevent_default();
                    let _ = results[next].focus();
                }
            }
        }
    };

    view! {
        <aside
            id="repo-sidebar"
            class="sidebar"
            class:searching=searching
            aria-label=move || t("repo.sidebar_title")
            inert=move || (!store.sidebar_open.get()).then_some("")
            on:keydown=on_sidebar_keydown
        >
            // Cabecera con la ✕ que pliega la barra (se reabre desde el carril o la barra de herramientas).
            <div class="sidebar-head">
                <span class="sidebar-head-title">{move || t("repo.sidebar_title")}</span>
                <button
                    class="sidebar-close"
                    type="button"
                    aria-controls="repo-sidebar"
                    aria-label=move || t("repo.sidebar_hide")
                    title=move || t("repo.sidebar_hide")
                    on:click=move |_| store.set_sidebar_open(false)
                >
                    <Icon name="close" />
                </button>
            </div>
            // #384: buscador fijo arriba de la barra lateral.
            <div class="sidebar-search">
                <span class="sidebar-search-icon" aria-hidden="true"><Icon name="search" /></span>
                <input
                    id="sidebar-search"
                    type="search"
                    role="searchbox"
                    class="sidebar-search-input"
                    node_ref=search_input
                    placeholder=move || t("sidebar.search_placeholder")
                    aria-label=move || t("sidebar.search_label")
                    aria-describedby="sidebar-search-status"
                    aria-keyshortcuts="Control+Shift+B Meta+Shift+B"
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
            <p id="sidebar-search-status" class="sr-only" role="status" aria-live="polite">
                {move || {
                    if searching() {
                        tpf(
                            "sidebar.search_results_one",
                            "sidebar.search_results_other",
                            total_matches(),
                            &[("n", total_matches().to_string())],
                        )
                    } else {
                        String::new()
                    }
                }}
            </p>
            <Show when=move || { searching() && total_matches() == 0 }>
                <div class="side-empty sidebar-search-empty">
                    {move || tf("sidebar.search_none", &[("query", query.get().trim().to_string())])}
                </div>
            </Show>
            <p id="side-drag-hint" class="sr-only">{move || t("pair.drag_hint")}</p>
            <p class="sr-only side-drag-status" role="status" aria-live="polite">
                {move || if drag_src.get().is_some() { drag_status.get() } else { String::new() }}
            </p>
            {move || git_missing.get().then(|| view! {
                <div class="side-error git-missing" role="alert">
                    <Icon name="warn" />
                    <div>
                        <strong>{move || t("settings.git_missing")}</strong>
                        <p>{move || t("settings.git_missing_help")}</p>
                        <button class="btn sm" on:click=move |_| store.set_active(crate::store::Active::Settings)>
                            <Icon name="gear" /> {move || t("app.settings")}
                        </button>
                    </div>
                </div>
            })}
            <StashesSection
                repo=active_repo
                stashes=stashes
                query=query_signal
                has_changes=has_changes
                on_changed=on_changed
                on_reveal=move |commit: String| {
                    store.set_view(&base.get_value(), RepoView::Graph);
                    store.reveal_commit(&current(), commit);
                }
            />
            <Show when=move || { !searching() || local_matches() > 0 }>
            <div class="side-section">
                <button
                    class="side-section-toggle"
                    aria-expanded=move || (open_local.get() || searching()).to_string()
                    on:click=move |_| open_local.update(|o| *o = !*o)
                >
                    <span class="icon chevron">
                        {move || if open_local.get() {
                            view! { <Icon name="chevron-down" /> }.into_any()
                        } else {
                            view! { <Icon name="chevron-right" /> }.into_any()
                        }}
                    </span>
                    <span class="icon"><Icon name="computer" /></span>
                    <span class="grow sec-label">{move || t("repo.local")}</span>
                    <span class="sec-count">
                        {move || if searching() { local_matches() } else { branches.get().map(|b| b.local.len()).unwrap_or(0) }}
                    </span>
                </button>
                <button
                    class="btn ghost sm sec-action"
                    title=move || t("repo.new_branch")
                    aria-label=move || t("repo.new_branch")
                    on:click=move |_| {
                        new_from.set(Some(status.with_untracked(|s| s.as_ref().and_then(|s| s.branch.clone())).unwrap_or_else(|| "HEAD".into())))
                    }
                >
                    <Icon name="plus" />
                </button>
            </div>
            <Show when=move || !selected.with(|s| s.is_empty())>
                <div class="branch-selection-bar">
                    <span class="branch-selection-count" role="status" aria-live="polite">
                        {move || tp("repo.branch_selected_one", "repo.branch_selected_count", selected.with(Vec::len))}
                    </span>
                    <button
                        type="button"
                        class="btn danger sm branch-delete-selected"
                        title=move || tf("repo.branch_delete_selected", &[("n", selected.with(Vec::len).to_string())])
                        on:click=move |_| batch_delete.set(Some(selected.get_untracked()))
                    >
                        <Icon name="trash" />
                        <span class="sr-only">{move || tf("repo.branch_delete_selected", &[("n", selected.with(Vec::len).to_string())])}</span>
                    </button>
                    <button
                        type="button"
                        class="btn ghost sm branch-clear-selection"
                        title=move || t("repo.branch_clear_selection")
                        on:click=move |_| {
                            selected.set(Vec::new());
                            last_selected.set(None);
                        }
                    >
                        <Icon name="close" /><span class="sr-only">{move || t("repo.branch_clear_selection")}</span>
                    </button>
                </div>
            </Show>
            <Show when=move || open_local.get() || searching() fallback=|| ()>
                {local}
            </Show>
            </Show>

            <Show when=move || { !searching() || remote_matches() > 0 }>
            <div class="side-section">
                <button
                    class="side-section-toggle"
                    aria-expanded=move || (open_remote.get() || searching()).to_string()
                    on:click=move |_| open_remote.update(|o| *o = !*o)
                >
                    <span class="icon chevron">
                        {move || if open_remote.get() || searching() {
                            view! { <Icon name="chevron-down" /> }.into_any()
                        } else {
                            view! { <Icon name="chevron-right" /> }.into_any()
                        }}
                    </span>
                    <span class="icon"><Icon name="cloud" /></span>
                    <span class="grow sec-label">{move || t("repo.remote")}</span>
                    <span class="sec-count">
                        {move || if searching() { remote_matches() } else { branches.get().map(|b| b.remote.len()).unwrap_or(0) }}
                    </span>
                </button>
                <button
                    class="btn ghost sm sec-action"
                    aria-label=move || t("repo.remote_add")
                    title=move || t("repo.remote_add_hint")
                    on:click=move |_| {
                        open_remote.set(true);
                        add_remote.set(true);
                    }
                >
                    <Icon name="plus" />
                </button>
            </div>
            <Show when=move || open_remote.get() || searching() fallback=|| ()>
                <RemoteManager
                    repo=current()
                    remotes=Signal::derive(move || branches.get().map(|b| b.remotes))
                    git_missing=git_missing
                    add_open=add_remote
                    branches_of=branches_of
                    shows=remotes_shown
                    on_changed=on_changed
                />
                {orphan_remotes}
            </Show>
            </Show>

            <TagsSection
                repo=active_repo
                request_repo=base.get_value()
                tags=tags
                branches=branch_names
                has_remote=has_remote
                query=query_signal
                on_show=show_tag
                on_changed=on_changed
            />
            <Show when=move || { !searching() || worktree_matches() > 0 }>
            <div class="side-section">
                <button
                    class="side-section-toggle"
                    aria-expanded=move || (worktrees_open.get() || searching()).to_string()
                    on:click=move |_| worktrees_open.update(|o| *o = !*o)
                >
                    <span class="icon chevron">
                        {move || if worktrees_open.get() {
                            view! { <Icon name="chevron-down" /> }.into_any()
                        } else {
                            view! { <Icon name="chevron-right" /> }.into_any()
                        }}
                    </span>
                    <span class="icon"><Icon name="layers" /></span>
                    <span class="grow sec-label">{move || t("repo.worktrees")}</span>
                    <span class="sec-count">
                        {move || if searching() { worktree_matches() } else { worktrees.data.with(|w| w.as_ref().map(Vec::len).unwrap_or(0)) }}
                    </span>
                </button>
            </div>
            <Show when=move || worktrees_open.get() || searching() fallback=|| ()>
                <div class="side-worktrees">
                    {move || {
                        worktrees
                            .data
                            .with(|list| {
                                list.as_ref()
                                    .map(|items| {
                                        items
                                            .iter()
                                            .filter(|w| hit(&worktree_name(w)) || hit(&w.path))
                                            .map(|w| {
                                                let path = w.path.clone();
                                                let full_label = branch_label(w.branch.as_deref());
                                                let select_path = w.path.clone();
                                                let dto = w.clone();
                                                let selected = Signal::derive(move || {
                                                    active
                                                        .get()
                                                        .as_deref()
                                                        .map_or(dto.is_main, |current| current == path)
                                                });
                                                let color = worktree_color(w.color);
                                                view! {
                                                    <button
                                                        class=move || {
                                                            if selected.get() { "side-item current worktree-row" } else { "side-item worktree-row" }
                                                        }
                                                        type="button"
                                                        data-search-result=""
                                                        title=w.path.clone()
                                                        on:click=move |_| {
                                                            store.set_worktree(&base.get_value(), Some(select_path.clone()));
                                                        }
                                                    >
                                                        <span class="worktree-dot" style=format!("background: {color}")></span>
                                                        <span class="grow ellipsis">
                                                            <Highlighted full=full_label.clone() label=full_label query=query_signal />
                                                        </span>
                                                        {w.is_main.then(|| view! { <span class="worktab-main">{move || t("worktrees.main")}</span> })}
                                                        {dirty_badge(w.dirty_count)
                                                            .map(|n| {
                                                                let title = dirty_title(w.dirty_count);
                                                                view! {
                                                                    <span class="worktab-dirty" title=title.clone()>
                                                                        <span aria-hidden="true">{n}</span>
                                                                        <span class="sr-only">{title.clone()}</span>
                                                                    </span>
                                                                }
                                                            })}
                                                        {w.is_locked.then(|| view! { <span role="img" title=move || t("worktrees.locked") aria-label=move || t("worktrees.locked")><Icon name="lock" /></span> })}
                                                        {w.is_offline.then(|| view! { <span role="img" title=move || t("worktrees.offline") aria-label=move || t("worktrees.offline")><Icon name="warn" /></span> })}
                                                    </button>
                                                }
                                            })
                                            .collect_view()
                                    })
                            })
                    }}
                </div>
            </Show>
            </Show>
            {move || {
                new_from
                    .get()
                    .map(|from| {
                        view! {
                            <NewBranchDialog
                                repo=current()
                                from=from
                                tab=base.get_value()
                                on_close=move |()| new_from.set(None)
                                on_done=on_changed
                            />
                        }
                    })
            }}
            {move || {
                folder_menu
                    .get()
                    .map(|(folder, x, y)| {
                        let select_folder = folder.clone();
                        let delete_folder = folder.clone();
                        let aria_folder = folder.clone();
                        view! {
                            <div class="ctx-backdrop" on:click=move |_| folder_menu.set(None)></div>
                            <div
                                class="ctx-menu side-folder-menu"
                                style=format!("left: {x}px; top: {y}px")
                                role="menu"
                                aria-label=aria_folder
                                on:keydown=move |e: web_sys::KeyboardEvent| {
                                    if e.key() == "Escape" {
                                        e.prevent_default();
                                        folder_menu.set(None);
                                    }
                                }
                            >
                                <button
                                    class="ctx-item side-folder-select"
                                    role="menuitem"
                                    on:click=move |_| {
                                        let f = select_folder.clone();
                                        let all = all_local_names.get_untracked();
                                        selected.update(|s| branch_selection::toggle_folder(s, &all, &f));
                                        folder_menu.set(None);
                                    }
                                >
                                    <Icon name="check" />
                                    {move || format!(" {}", t("repo.folder_select_all"))}
                                </button>
                                <button
                                    class="ctx-item danger side-folder-delete"
                                    role="menuitem"
                                    on:click=move |_| {
                                        let f = delete_folder.clone();
                                        let names = branch_selection::folder_names(
                                            &all_local_names.get_untracked(),
                                            &f,
                                        );
                                        folder_menu.set(None);
                                        if !names.is_empty() {
                                            batch_delete.set(Some(names));
                                        }
                                    }
                                >
                                    <Icon name="close" />
                                    {move || format!(" {}", t("repo.folder_delete_all"))}
                                </button>
                            </div>
                        }
                    })
            }}
            {move || {
                branch_menu
                    .get()
                    .map(|(name, x, y)| {
                        let target = name.clone();
                        let review_head = name.clone();
                        let archive_name = name.clone();
                        let pair_name = name.clone();
                        // F-02.7: cambiar a la rama (si no es la actual) y borrarla (solo locales
                        // que no son la actual; el wizard pide confirmación).
                        let (current_branch, local_branch) = branches.with_untracked(|b| {
                            let Some(b) = b.as_ref() else { return (None, None) };
                            let current = b.local.iter().find(|l| l.is_current).map(|l| l.short_name.clone());
                            let local = b.local.iter().find(|l| l.short_name == name).cloned();
                            (current, local)
                        });
                        let switch_item = can_switch_to(&name, current_branch.as_deref()).then(|| {
                            let reference = name.clone();
                            view! {
                                <button
                                    class="ctx-item side-checkout"
                                    role="menuitem"
                                    on:click=move |_| {
                                        branch_menu.set(None);
                                        checkout(reference.clone());
                                    }
                                >
                                    <Icon name="branch" />
                                    {move || format!(" {}", t("repo.checkout_branch"))}
                                </button>
                                <div class="ctx-sep" role="separator"></div>
                            }
                        });
                        let delete_item = local_branch.filter(|b| !b.is_current).map(|branch| {
                            view! {
                                <div class="ctx-sep" role="separator"></div>
                                <button
                                    class="ctx-item danger side-delete"
                                    role="menuitem"
                                    on:click=move |_| {
                                        branch_menu.set(None);
                                        del.set(Some(branch.clone()));
                                    }
                                >
                                    <Icon name="close" />
                                    {move || format!(" {}", t("repo.branch_delete_ellipsis"))}
                                </button>
                            }
                        });
                        view! {
                            <div class="ctx-backdrop" on:click=move |_| branch_menu.set(None)></div>
                            <div
                                on:keydown=move |e: web_sys::KeyboardEvent| {
                                    if e.key() == "Escape" {
                                        e.prevent_default();
                                        branch_menu.set(None);
                                    }
                                }
                                class="ctx-menu side-branch-menu"
                                style=format!("left: {x}px; top: {y}px")
                                role="menu"
                                aria-label=tf("repo.compare_with_aria", &[("name", name)])
                            >
                                {switch_item}
                                <PairMenuItems on_pick=move |action| {
                                    branch_menu.set(None);
                                    pair.set(Some((ref_of(&pair_name), PairMode::Pick(action))));
                                } />
                                <div class="ctx-sep" role="separator"></div>
                                <button
                                    class="ctx-item side-compare"
                                    role="menuitem"
                                    on:click=move |_| {
                                        branch_menu.set(None);
                                        store.request_compare(&base.get_value(), None, Some(target.clone()));
                                    }
                                >
                                    <Icon name="swap" />
                                    {move || format!(" {}", t("repo.compare_with"))}
                                </button>
                                <button
                                    class="ctx-item side-review"
                                    role="menuitem"
                                    on:click=move |_| {
                                        branch_menu.set(None);
                                        let head = review_head.clone();
                                        let base_ref = branches
                                            .with_untracked(|b| b.as_ref().and_then(default_base))
                                            .filter(|b| *b != head)
                                            .unwrap_or_else(|| "main".into());
                                        store.request_review(&base.get_value(), branch_target(&base_ref, &head));
                                    }
                                >
                                    <Icon name="eye" />
                                    {move || format!(" {}", t("repo.review_branch"))}
                                </button>
                                <button
                                    class="ctx-item side-archive"
                                    role="menuitem"
                                    on:click=move |_| {
                                        branch_menu.set(None);
                                        archive_ref.set(Some(archive_name.clone()));
                                    }
                                >
                                    <Icon name="download" />
                                    {move || format!(" {}", t("archive.menu"))}
                                </button>
                                {delete_item}
                            </div>
                        }
                    })
            }}
            {move || {
                pair.get().map(|(source, mode)| {
                    view! {
                        <BranchPairFlow
                            repo=current()
                            request_repo=base.get_value()
                            source=source
                            mode=mode
                            on_close=move |()| pair.set(None)
                            on_done=on_changed
                        />
                    }
                })
            }}
            {move || {
                archive_ref.get().map(|reference| {
                    view! {
                        <ArchiveWizard
                            repo=current()
                            reference=reference
                            on_close=move |()| archive_ref.set(None)
                        />
                    }
                })
            }}
            {move || {
                del.get()
                    .map(|b| {
                        view! {
                            <DeleteBranchWizard repo=current() branch=b on_close=move |()| del.set(None) on_done=on_changed />
                        }
                    })
            }}
            {move || {
                batch_delete
                    .get()
                    .map(|names| {
                        view! {
                            <DeleteBranchesWizard
                                repo=current()
                                names=names
                                on_close=move |()| batch_delete.set(None)
                                on_done=move |()| {
                                    selected.set(Vec::new());
                                    last_selected.set(None);
                                    on_changed.try_run(());
                                }
                            />
                        }
                    })
            }}
        </aside>
    }
}

/// Lanza el fetch y devuelve si cambió alguna referencia remota o tag (F-08.1).
/// Si no se pueden leer las referencias se asume que sí, para no dejar la vista desfasada.
async fn fetch_and_detect_changes(
    repo: String,
    unattended: bool,
) -> Result<bool, arka_contract::ErrorDto> {
    let before = call(VcBranches { repo: repo.clone() }).await.ok();
    let fetch = Fetch {
        repo: repo.clone(),
        unattended,
    };
    if unattended {
        call(fetch).await?;
    } else {
        stream(fetch, |_| {}).0.await?;
    }
    Ok(match call(VcBranches { repo }).await {
        Ok(after) => fetch_brought_changes(before.as_ref(), &after),
        Err(_) => true,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RemoteOp {
    Fetch,
    Pull,
    Push,
    Publish,
}

impl RemoteOp {
    fn label(self) -> &'static str {
        match self {
            RemoteOp::Fetch => ts("repo.fetch"),
            RemoteOp::Pull => ts("repo.pull"),
            RemoteOp::Push => ts("repo.push"),
            RemoteOp::Publish => ts("repo.publish"),
        }
    }
}

/// Tipo de pull que se ejecuta al pulsar el botón.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PullKind {
    FfIfPossible,
    FfOnly,
    Rebase,
}

impl PullKind {
    fn label(self) -> &'static str {
        match self {
            PullKind::FfIfPossible => ts("repo.pull_ff"),
            PullKind::FfOnly => ts("repo.pull_ff_only"),
            PullKind::Rebase => ts("repo.pull_rebase"),
        }
    }
    fn args(self) -> (bool, bool) {
        match self {
            PullKind::FfIfPossible => (false, false),
            PullKind::FfOnly => (false, true),
            PullKind::Rebase => (true, false),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum IntegrationOp {
    Merge,
    Rebase,
    Reset,
    /// F-36.2: aplicar un parche (`git am`/`git apply`).
    ImportPatch,
}

/// F-06/F-07.1: banner con la operación detectada, archivos en conflicto y acciones mínimas.
#[component]
fn OperationBanner(
    /// #328: ruta activa (worktree o repo base); cambiarla no recrea el banner.
    #[prop(into)]
    repo: Signal<String>,
    /// Repo base de la pestaña, dueño de la vista activa.
    request_repo: String,
    #[prop(into)] status: Signal<Option<StatusDto>>,
    #[prop(into)] on_done: Callback<()>,
    /// F-07.6: abre el Conflict Wizard.
    #[prop(into)]
    on_resolve: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let base = StoredValue::new(request_repo);
    let busy = RwSignal::new(false);
    // A7 (#412): «Abortar» (1) y «Saltar» (2) descartan trabajo: se confirman con un resumen.
    let pending = RwSignal::new(None::<u8>);

    let run = Callback::new(move |action: u8| {
        busy.set(true);
        let repo = repo.get_untracked();
        spawn(async move {
            let result = match action {
                0 => call(ContinueOperation { repo: repo.clone() })
                    .await
                    .map(|o| o.message),
                1 => call(AbortOperation { repo: repo.clone() })
                    .await
                    .map(|o| o.message),
                _ => call(SkipOperation { repo: repo.clone() })
                    .await
                    .map(|o| o.message),
            };
            match result {
                Ok(message) => store.success(t("repo.operation_updated"), Some(message)),
                Err(e) => store.report(&e, &t("repo.operation_failed")),
            }
            busy.try_set(false);
            pending.try_set(None);
            on_done.try_run(());
        });
    });

    move || {
        let s = status.get()?;
        let op = s.operation?;
        let name = operation_name(op);
        let conflicts = s.conflicted.clone();
        let confirm_files: Vec<String> = conflicts.iter().map(|f| f.path.clone()).collect();
        let count = conflicts.len();
        let can_skip = matches!(op, RepoOperation::Rebase | RepoOperation::Am);
        Some(view! {
            <div class="operation-banner" role="status" aria-live="polite">
                <div class="operation-banner-head">
                    <span class="operation-badge">{name}</span>
                    <strong class="grow">
                        {if count > 0 {
                            tpf("repo.operation_conflicts_one", "repo.operation_conflicts_many", count, &[("name", name.to_string())])
                        } else {
                            tf("repo.operation_in_progress", &[("name", name.to_string())])
                        }}
                    </strong>
                    {(!conflicts.is_empty()).then(|| view! {
                        <button
                            class="btn primary sm"
                            on:click=move |_| on_resolve.run(())
                            title=move || t("conflict_wizard.open_hint")
                        >
                            {move || t("conflict_wizard.open")}
                        </button>
                    })}
                    {(!conflicts.is_empty()).then(|| view! {
                        <button
                            class="btn sm"
                            on:click=move |_| store.set_view(&base.get_value(), RepoView::Changes)
                            title=move || t("repo.conflicts_open_hint")
                        >
                            {move || t("repo.conflicts_open")}
                        </button>
                    })}
                    <button
                        class="btn primary sm"
                        disabled=move || busy.get()
                        on:click=move |_| run.run(0)
                        title=move || t("repo.conflicts_continue_hint")
                    >
                        {move || t("repo.conflicts_continue")}
                    </button>
                    <button
                        class="btn danger sm"
                        disabled=move || busy.get()
                        on:click=move |_| pending.set(Some(1))
                        title=move || t("repo.conflicts_abort_hint")
                    >
                        {move || t("repo.conflicts_abort")}
                    </button>
                    {can_skip.then(|| view! {
                        <button
                            class="btn sm"
                            disabled=move || busy.get()
                            on:click=move |_| pending.set(Some(2))
                            title=move || t("repo.conflicts_skip_hint")
                        >
                            {move || t("repo.conflicts_skip")}
                        </button>
                    })}
                </div>
                {(!conflicts.is_empty()).then(|| view! {
                    <ul class="conflict-list" aria-label=move || t("repo.conflicts_title")>
                        {conflicts
                            .iter()
                            .map(|f| view! { <li class="mono">{f.path.clone()}</li> })
                            .collect_view()}
                    </ul>
                })}
                <div class="muted operation-hint">
                    {if count > 0 {
                        t("repo.conflicts_hint")
                    } else {
                        t("repo.conflicts_done")
                    }}
                </div>
                {move || {
                    let action = pending.get()?;
                    let skip = action == 2;
                    let args = &[("name", name.to_string())];
                    let files = confirm_files
                        .iter()
                        .map(|f| view! { <li>{f.clone()}</li> })
                        .collect_view();
                    Some(view! {
                        <ConfirmDanger
                            title=if skip {
                                tf("repo.op_skip_confirm_title", args)
                            } else {
                                tf("repo.op_abort_confirm_title", args)
                            }
                            warning=if skip {
                                tf("repo.op_skip_confirm_warning", args)
                            } else {
                                tf("repo.op_abort_confirm_warning", args)
                            }
                            confirm_label=if skip { t("repo.conflicts_skip") } else { t("repo.conflicts_abort") }
                            command=format!("git {name} {}", if skip { "--skip" } else { "--abort" })
                            busy=busy
                            on_cancel=move |()| pending.set(None)
                            on_confirm=move |()| run.run(action)
                        >
                            <ul class="summary-list mono text-sm">{files}</ul>
                        </ConfirmDanger>
                    })
                }}
            </div>
        })
    }
}

#[component]
pub fn RepoScreen(repo: String) -> impl IntoView {
    let store = Store::get();
    // F-20.3: al abrir un repo sin identidad local se aplica la regla más específica (una vez por montaje).
    {
        let path = repo.clone();
        spawn(async move {
            if let Ok(Some(applied)) = call(AutoApplyIdentity { repo: path.clone() }).await {
                store.success(
                    tf("repo.identity_applied", &[("name", applied.label)]),
                    Some(tf("repo.identity_signs", &[("email", applied.email)])),
                );
                store.touch_identity(&path);
            }
        });
    }
    let state = store.repo(&repo);
    let busy = RwSignal::new(None::<RemoteOp>);
    let pull_kind = RwSignal::new(PullKind::FfIfPossible);
    let pull_menu = RwSignal::new(false);
    let branch_from = RwSignal::new(None::<String>);
    let stash_open = RwSignal::new(false);
    let pop_open = RwSignal::new(false);
    let base = StoredValue::new(repo.clone());
    let optimize_open = RwSignal::new(false);
    // F-25.2: wizard de «Deshacer la última acción».
    let undo_open = RwSignal::new(false);
    // #375: editor de reglas de ignorado desde la paleta (la pestaña Cambios puede estar oculta).
    let rules_open = RwSignal::new(false);
    let force_push_open = RwSignal::new(false);
    let force_push_remote = RwSignal::new(None::<String>);
    let integrate_menu = RwSignal::new(false);
    let stash_menu = RwSignal::new(false);
    let integration_op = RwSignal::new(None::<IntegrationOp>);
    let integration_target = RwSignal::new(None::<String>);
    let assistant_open = store.assistant_open(&repo);
    let audit_open = store.audit_panel_open(&repo);
    let terminal_open = store.terminal_panel_open(&repo);
    let path = StoredValue::new(repo.clone());
    // #328: ruta activa (worktree o repo base) como `Memo`. Cambiar de worktree solo la cambia:
    // la pantalla, el asistente y la terminal no se recrean. Las vistas y los wizards que la
    // reciben como `String` deben leerla dentro de un cierre reactivo, nunca en el cuerpo.
    let active_repo = Memo::new(move |_| {
        crate::active_worktree::active_repo(&base.get_value(), state.worktree.get().as_deref())
    });
    let current = move || active_repo.get();
    let active_signal = Signal::derive(move || state.worktree.get());
    let reload = Callback::new(move |()| {
        store.refresh(&base.get_value());
        if let Some(worktree) = state.worktree.get_untracked() {
            store.refresh(&worktree);
        }
    });
    // F-16: ligado a la ruta. Al cambiar de worktree no se puede seguir enseñando (ni usar para
    // descartar o preparar) la lista de archivos del anterior.
    let status = use_async_keyed(current, move |repo| {
        state.tick.track();
        state.status_tick.track();
        call(VcStatus { repo })
    });
    // F-07.6: al aparecer conflictos (merge, rebase, cherry-pick, pull o stash pop fallidos)
    // se abre el Conflict Wizard; abrir un repo que ya estaba en conflicto no lo abre.
    let conflict_wizard_open = RwSignal::new(false);
    let last_conflicts = StoredValue::new(None::<(String, usize)>);
    Effect::new(move |_| {
        let Some(st) = status.data.get() else {
            return;
        };
        // Sin seguir la ruta: el estado ya llega ligado a ella (y vacío al cambiarla).
        let here = active_repo.get_untracked();
        let count = st.conflicted.len();
        let previous = last_conflicts.get_value();
        if crate::conflict_wizard::should_auto_open(
            previous.as_ref().map(|(p, n)| (p.as_str(), *n)),
            &here,
            count,
        ) {
            conflict_wizard_open.set(true);
        }
        last_conflicts.set_value(Some((here, count)));
    });
    // #361: el punto de la pestaña refleja el último estado conocido del repositorio base.
    Effect::new(move |_| {
        if let Some(st) = status.data.get() {
            store.tab_dot(&base.get_value()).set(Some(tab_dot(&st)));
        }
    });
    let branches = use_async(move || {
        state.tick.track();
        state.status_tick.track();
        call(VcBranches { repo: current() })
    });
    let stashes = use_async(move || {
        state.tick.track();
        state.status_tick.track();
        call(VcStashes { repo: current() })
    });
    let tags = use_async(move || {
        state.tick.track();
        state.status_tick.track();
        call(VcTags { repo: current() })
    });
    // S13: submódulos y LFS deciden si la pestaña «Dependencias» se muestra.
    let submodules = use_async(move || {
        state.tick.track();
        state.status_tick.track();
        call(VcSubmodules { repo: current() })
    });
    let lfs_status = use_async(move || {
        state.tick.track();
        state.status_tick.track();
        call(VcLfsStatus { repo: current() })
    });
    // El overlay de carga solo debe verse en la primera apertura, no en cada refresco.
    let initializing = RwSignal::new(true);
    Effect::new(move |_| {
        if status.data.with(Option::is_some) {
            initializing.set(false);
        }
    });

    // #332: recuperar el foco (alt-tab) solo refresca estado y ramas. El Historial conserva sus
    // páginas y su scroll; se recarga únicamente si las referencias cambiaron por fuera.
    let soft_refresh = StoredValue::new(false);
    let last_refs = StoredValue::new(None::<BranchesDto>);
    let handle = window_event_listener(ev::focus, move |_| {
        soft_refresh.set_value(true);
        store.refresh_status(&base.get_value());
    });
    on_cleanup(move || handle.remove());
    Effect::new(move |_| {
        let Some(after) = branches.data.get() else {
            return;
        };
        let changed = last_refs.with_value(|before| refs_changed(before.as_ref(), &after));
        last_refs.set_value(Some(after));
        let soft = soft_refresh.get_value();
        soft_refresh.set_value(false);
        if soft && changed {
            reload.run(());
        }
    });

    // F-53: `Ctrl/Cmd+I` lo resuelve el listener global de `App` con el registro de atajos.

    // F-08.1: último fetch y ocupación de red, por pestaña (los worktrees comparten refs).
    let fetch_state = store.fetch_state(&repo);
    // F-29.2: «Reintentar» del panel del hook (pre-push) repite la misma operación de red.
    let retry_remote = StoredValue::new(None::<Callback<RemoteOp>>);
    let remote_op = move |op: RemoteOp| {
        let tab = base.get_value();
        if !store.begin_network(&tab) {
            // Los botones ya se ven deshabilitados; atajos y paleta necesitan una explicación.
            store.toast(
                ToastKind::Info,
                t("repo.network_busy"),
                Some(t("repo.network_busy_hint")),
            );
            return;
        }
        busy.set(Some(op));
        if op == RemoteOp::Fetch {
            fetch_state.update(|s| s.started(js_sys::Date::now()));
        }
        let repo = current();
        // El future devuelve si la vista debe recargarse: un fetch sin novedades no lo hace.
        let fut: std::pin::Pin<
            Box<dyn std::future::Future<Output = Result<bool, arka_contract::ErrorDto>>>,
        > = match op {
            RemoteOp::Fetch => Box::pin(fetch_and_detect_changes(repo, false)),
            RemoteOp::Pull => {
                let (rebase, ff_only) = pull_kind.get_untracked().args();
                let pull = Pull {
                    repo,
                    rebase,
                    ff_only,
                };
                Box::pin(async move { stream(pull, |_| {}).0.await.map(|()| true) })
            }
            RemoteOp::Push | RemoteOp::Publish => {
                let push = Push {
                    repo,
                    set_upstream: op == RemoteOp::Publish,
                };
                Box::pin(async move { stream(push, |_| {}).0.await.map(|()| true) })
            }
        };
        spawn(async move {
            let result = fut.await;
            store.end_network(&tab);
            if op == RemoteOp::Fetch {
                let now = js_sys::Date::now();
                fetch_state.try_update(|s| match &result {
                    Ok(_) => s.succeeded(now),
                    Err(e) => s.failed(now, e.message.clone()),
                });
            }
            let changed = !matches!(result, Ok(false));
            match result {
                Ok(true) => {
                    store.success(tf("repo.op_done", &[("op", op.label().to_string())]), None)
                }
                Ok(false) => store.success(t("repo.fetch_up_to_date"), None),
                Err(e) => {
                    let retry = retry_remote.try_get_value().flatten().map(|cb| {
                        Callback::new(move |()| {
                            cb.try_run(op);
                        })
                    });
                    store.report_retry(
                        &e,
                        &tf("notify.remote_failed", &[("op", op.label().to_string())]),
                        retry,
                    );
                    crate::notify::notify(
                        store,
                        tf("notify.remote_failed", &[("op", op.label().to_string())]),
                        e.message.clone(),
                    );
                    // F-08: si el push normal se rechaza por no ser avance rápido,
                    // ofrecemos el wizard de force push con lease.
                    if matches!(
                        e.code.as_str(),
                        "git.push-rejected" | "git.not-fast-forward"
                    ) && matches!(op, RemoteOp::Push | RemoteOp::Publish)
                    {
                        force_push_remote.set(None);
                        force_push_open.set(true);
                    }
                }
            }
            busy.try_set(None);
            // Un fetch sin novedades no recarga estado, ramas ni grafo.
            if changed {
                reload.try_run(());
            }
        });
    };
    retry_remote.set_value(Some(Callback::new(remote_op)));

    // F-08.1: fetch automático silencioso. Comprueba cada `CHECK_PERIOD_MS` si toca; se rearma al
    // cambiar el ajuste y se limpia al cerrar o cambiar de repositorio (desmontaje de la pantalla).
    let now = RwSignal::new(js_sys::Date::now());
    let auto_fetch = move || {
        let tab = base.get_value();
        if !store.begin_network(&tab) {
            return;
        }
        fetch_state.update(|s| s.started(js_sys::Date::now()));
        let repo = current();
        spawn(async move {
            let result = fetch_and_detect_changes(repo, true).await;
            store.end_network(&tab);
            let at = js_sys::Date::now();
            now.try_set(at);
            let notify_failure = result.is_err()
                && fetch_state.try_with_untracked(autofetch::FetchState::should_notify_failure)
                    == Some(true);
            fetch_state.try_update(|s| match &result {
                Ok(_) => s.succeeded(at),
                // Sin toasts: el error queda en el tooltip del indicador.
                Err(e) => s.failed(at, e.message.clone()),
            });
            // F-28: con la ventana en segundo plano, el primer fallo seguido se avisa por el sistema.
            if let (true, Err(e)) = (notify_failure, &result) {
                crate::notify::notify(
                    store,
                    tf("notify.remote_failed", &[("op", t("repo.autofetch_op"))]),
                    e.message.clone(),
                );
            }
            // Ahead/behind, ramas remotas e Historial se recargan con el mismo tick de siempre,
            // pero solo si el fetch trajo (o podó) referencias.
            if matches!(result, Ok(true)) {
                reload.try_run(());
            }
        });
    };
    Effect::new(move |_| {
        let minutes = store.auto_fetch_minutes.get();
        let armed = js_sys::Date::now();
        let handle = set_interval_with_handle(
            move || {
                let at = js_sys::Date::now();
                now.try_set(at);
                let document_hidden = web_sys::window()
                    .and_then(|w| w.document())
                    .is_some_and(|d| d.hidden());
                // F-42: oculta en la bandeja, Arka sigue con el fetch automático.
                let hidden = autofetch::paused_by_hidden_window(
                    document_hidden,
                    store.hidden_to_tray.get_untracked(),
                );
                let no_remote = branches
                    .data
                    .with_untracked(|b| b.as_ref().is_none_or(|b| b.remotes.is_empty()));
                let blockers = Blockers {
                    network_busy: busy.get_untracked().is_some()
                        || store.network_busy(&base.get_value()),
                    hidden,
                    no_remote,
                };
                let due = fetch_state
                    .with_untracked(|s| autofetch::is_due(s, at, armed, minutes, blockers));
                if due {
                    auto_fetch();
                }
            },
            std::time::Duration::from_millis(u64::from(autofetch::CHECK_PERIOD_MS)),
        )
        .ok();
        on_cleanup(move || {
            if let Some(handle) = handle {
                handle.clear();
            }
        });
    });

    // F-53: la paleta publica una intención y aquí se ejecuta con el mismo código que los botones.
    let palette_command = store.repo_command(&repo);
    Effect::new(move |_| {
        let Some(command) = palette_command.get() else {
            return;
        };
        palette_command.set(None);
        match command {
            // #280: atajos y paleta siguen las mismas reglas que los botones de la barra.
            RepoCommand::Fetch | RepoCommand::Pull | RepoCommand::Push => {
                let request = match command {
                    RepoCommand::Fetch => SyncRequest::Fetch,
                    RepoCommand::Pull => SyncRequest::Pull,
                    _ => SyncRequest::Push,
                };
                // Mientras cargan el estado o las ramas no se decide nada (la barra tampoco).
                let Some((on_branch, has_upstream)) = status.data.with_untracked(|s| {
                    s.as_ref()
                        .map(|s| (s.branch.is_some(), s.upstream.is_some()))
                }) else {
                    return;
                };
                let Some(has_remote) = branches
                    .data
                    .with_untracked(|b| b.as_ref().map(|b| !b.remotes.is_empty()))
                else {
                    return;
                };
                let state = SyncState {
                    has_remote,
                    on_branch,
                    has_upstream,
                };
                match decide_sync(request, state) {
                    SyncDecision::Fetch => remote_op(RemoteOp::Fetch),
                    SyncDecision::Pull => remote_op(RemoteOp::Pull),
                    SyncDecision::Push => remote_op(RemoteOp::Push),
                    SyncDecision::Publish => remote_op(RemoteOp::Publish),
                    SyncDecision::Blocked(block) => {
                        store.toast(ToastKind::Info, block.title(), Some(block.hint()));
                    }
                }
            }
            RepoCommand::NewBranch => {
                let from = status
                    .data
                    .with_untracked(|s| s.as_ref().and_then(|s| s.branch.clone()))
                    .unwrap_or_else(|| "HEAD".into());
                branch_from.set(Some(from));
            }
            RepoCommand::Stash => {
                // #92: sin cambios reales no se abre un diálogo que acabaría en falso éxito.
                let dirty = status.data.with_untracked(|s| {
                    s.as_ref().is_some_and(|s| {
                        !s.staged.is_empty() || !s.unstaged.is_empty() || !s.conflicted.is_empty()
                    })
                });
                if dirty {
                    stash_open.set(true);
                } else {
                    store.toast(
                        ToastKind::Info,
                        t("repo.stash_empty"),
                        Some(t("repo.stash_no_changes_hint")),
                    );
                }
            }
            RepoCommand::StashPop => {
                let empty = stashes
                    .data
                    .with_untracked(|s| s.as_ref().is_none_or(|v| v.is_empty()));
                if empty {
                    store.toast(ToastKind::Info, t("repo.stash_pop_empty"), None);
                } else {
                    pop_open.set(true);
                }
            }
            RepoCommand::Optimize => optimize_open.set(true),
            RepoCommand::Undo => undo_open.set(true),
            RepoCommand::ForcePush => {
                force_push_remote.set(None);
                force_push_open.set(true);
            }
            RepoCommand::IgnoreRules => rules_open.set(true),
        }
    });

    let has_remote = move || {
        branches
            .data
            .with(|b| b.as_ref().is_some_and(|b| !b.remotes.is_empty()))
    };
    // #375: si `gh` está instalado (una consulta por pantalla). Con error no se sabe: la
    // pestaña GitHub sigue a la vista con su guía.
    let gh = use_async(|| call(GhStatus));
    // #288 / #375: mientras cargan las ramas, el estado o `gh` no se sabe (`None`): las
    // pestañas no parpadean ni se redirige la vista.
    let view_context = Memo::new(move |_| ViewContext {
        has_remote: branches
            .data
            .with(|b| b.as_ref().map(|b| !b.remotes.is_empty())),
        has_changes: status.data.with(|s| {
            s.as_ref()
                .map(|s| !s.staged.is_empty() || !s.unstaged.is_empty() || !s.conflicted.is_empty())
        }),
        gh_installed: gh.data.with(|g| g.as_ref().map(|g| g.installed)),
        has_dependencies: submodules.data.with(|subs| {
            lfs_status
                .data
                .with(|lfs| match (subs.as_deref(), lfs.as_ref()) {
                    (Some(list), Some(status)) => {
                        Some(crate::dependencies::has_dependencies(list, status))
                    }
                    _ => None,
                })
        }),
    });
    // Una vista que no se puede mostrar (sin remotos, sin cambios o sin `gh`; restaurada de la
    // sesión, pedida por atajo o paleta, o porque desaparecieron los cambios) vuelve al grafo.
    Effect::new(move |_| {
        if let Some(to) = fallback_view(state.view.get(), view_context.get()) {
            state.view.set(to);
        }
    });
    let st = move |f: fn(&StatusDto) -> bool| status.data.with(|s| s.as_ref().is_some_and(f));
    let changes = move || {
        status.data.with(|s| {
            s.as_ref().map_or(0, |s| {
                s.staged.len() + s.unstaged.len() + s.conflicted.len()
            })
        })
    };
    // #92: el botón de stash solo tiene sentido con cambios, y Pop con stashes.
    let has_changes = move || changes() > 0;
    let no_stashes = move || {
        stashes
            .data
            .with(|s| s.as_ref().is_none_or(|v| v.is_empty()))
    };
    // F-08.1: un fetch automático en curso bloquea también fetch/pull/push manuales.
    let network_busy = store.network_busy_signal(&base.get_value());
    let net_busy =
        move || network_busy.get() || busy.get().is_some() || fetch_state.with(|s| s.running);
    let spinner_or = move |ops: &'static [RemoteOp], icon: &'static str, tone: Tone| {
        move || {
            let auto = ops.contains(&RemoteOp::Fetch) && fetch_state.with(|s| s.running);
            if auto || busy.get().is_some_and(|b| ops.contains(&b)) {
                view! { <span class="spinner"></span> }.into_any()
            } else {
                view! { <Icon name=icon tone=tone /> }.into_any()
            }
        }
    };
    // A8 (#412): `Memo` para que un refresco con el mismo estado no despierte a los efectos
    // (que vaciaban la selección de hunks y las resoluciones de conflicto) ni clone los DTO.
    let status_signal = Memo::new(move |_| status.data.get());
    let branches_signal = Memo::new(move |_| branches.data.get());
    let file_history_target = store.file_history(&base.get_value());

    view! {
        <div
            class=move || {
                format!(
                    "repo{}{}",
                    if assistant_open.get() { " assistant-open" } else { "" },
                    if store.sidebar_open.get() { "" } else { " sidebar-hidden" },
                )
            }
            style=move || {
                let shadow = state
                    .worktree_color
                    .get()
                    .map(|color| {
                        format!("box-shadow: inset 0 3px 0 {};", worktree_color(color))
                    })
                    .unwrap_or_default();
                format!(
                    "{shadow} --sidebar-w: {}px; --assistant-w: {}px",
                    store.sidebar_width.get(),
                    store.assistant_width.get(),
                )
            }
        >
            {move || {
                (initializing.get() && status.loading.get())
                    .then(|| {
                        view! {
                            <div class="loading-overlay" role="status" aria-live="polite">
                                <div class="loading-card">
                                    <img class="loading-logo" src="/logo.png" alt="" />
                                    <div class="loading-title">{move || t("repo.opening")}</div>
                                    <div class="loading-bar"><span></span></div>
                                </div>
                            </div>
                        }
                    })
            }}
            <div class="toolbar">
                <button
                    class="tool icon-tool"
                    type="button"
                    aria-pressed=move || store.sidebar_open.get().to_string()
                    aria-controls="repo-sidebar"
                    aria-label=move || if store.sidebar_open.get() { t("repo.sidebar_hide") } else { t("repo.sidebar_show") }
                    title=move || if store.sidebar_open.get() { t("repo.sidebar_hide") } else { t("repo.sidebar_show") }
                    on:click=move |_| store.set_sidebar_open(!store.sidebar_open.get_untracked())
                >
                    <span class="ico"><Icon name="panel-left" /></span>
                </button>
                <strong style="margin-right: 8px" title=repo.clone()>{basename(&repo).to_string()}</strong>
                // #281: la rama actual y el selector de worktrees comparten control en la
                // barra del repositorio (antes, una barra de worktrees propia).
                <WorktreeBar
                    repo=repo.clone()
                    active=active_signal
                    branch=Signal::derive(move || {
                        status
                            .data
                            .with(|s| match s {
                                Some(s) => s.branch.clone().unwrap_or_else(|| if s.detached { t("repo.branch_detached") } else { "…".into() }),
                                None => "…".into(),
                            })
                    })
                    on_select=move |path| store.set_worktree(&base.get_value(), Some(path))
                    on_changed=reload
                />
                {move || {
                    status
                        .data
                        .with(|s| {
                            let s = s.as_ref()?;
                            Some(match &s.upstream {
                                Some(u) => view! { <span class="muted text-sm" title=u.clone()><Icon name="swap" /> " " {u.clone()}</span> }.into_any(),
                                None if s.branch.is_some() => {
                                    view! { <span class="badge" title=move || t("repo.branch_unpublished")><Icon name="computer" /> " " {move || t("projects.card_local_only")}</span> }.into_any()
                                }
                                None => ().into_any(),
                            })
                        })
                }}
                <div class="grow"></div>
                // F-08.1: indicador discreto del último fetch y aviso de commits por traer.
                {move || {
                    if !fetch_state.with(|s| s.last_success_ms.is_some()) {
                        return None;
                    }
                    status
                        .data
                        .with(|s| {
                            s.as_ref()
                                .and_then(|s| autofetch::incoming_label(s.behind, s.upstream.as_deref()))
                        })
                        .map(|label| {
                            view! {
                                <span class="badge down autofetch-incoming" title=move || t("repo.autofetch_incoming_hint")>
                                    {label}
                                </span>
                            }
                        })
                }}
                {move || {
                    has_remote()
                        .then(|| {
                            let tooltip = move || {
                                fetch_state.with(|s| autofetch::status_tooltip(s, store.auto_fetch_minutes.get()))
                            };
                            view! {
                                <span
                                    class="autofetch-status muted"
                                    class:error=move || fetch_state.with(|s| s.error.is_some())
                                    role="status"
                                    title=tooltip
                                    aria-label=tooltip
                                >
                                    {move || fetch_state.with(|s| s.error.is_some()).then(|| view! { <Icon name="warn" /> })}
                                    {move || fetch_state.with(|s| autofetch::status_label(s, now.get()))}
                                </span>
                            }
                        })
                }}
                <button
                    class="tool undo-tool"
                    disabled=move || busy.get().is_some()
                    on:click=move |_| undo_open.set(true)
                    title=move || t("undo.hint")
                >
                    <span class="ico"><Icon name="undo" tone=Tone::Undo /></span>
                    {move || t("undo.button")}
                </button>
                <span class="sep"></span>
                // #281: grupos de acciones (Sincronizar · Rama · Stash · Integrar · Paneles).
                <div class="tool-group" role="group" aria-label=move || t("repo.sync_group")>
                    <button
                        class="tool"
                        disabled=move || net_busy() || !has_remote()
                        on:click=move |_| remote_op(RemoteOp::Fetch)
                        title=move || t("repo.fetch_hint")
                    >
                        <span class="ico">{spinner_or(&[RemoteOp::Fetch], "fetch", Tone::Fetch)}</span>
                        {move || t("repo.fetch")}
                    </button>
                    <SplitTool
                        open=pull_menu
                        menu_id="pull-kind-menu"
                        caret_label=Signal::derive(|| t("repo.pull_kind"))
                        caret_title=Signal::derive(|| t("repo.pull_kind_hint"))
                        menu=move || {
                            view! {
                                <div class="tool-menu-head">{move || t("repo.pull_kind_hint")}</div>
                                {[PullKind::FfIfPossible, PullKind::FfOnly, PullKind::Rebase]
                                    .into_iter()
                                    .map(|k| {
                                        let selected = move || pull_kind.get() == k;
                                        view! {
                                            <button
                                                class="tool-menu-item"
                                                class:active=selected
                                                role="menuitemradio"
                                                aria-checked=move || if selected() { "true" } else { "false" }
                                                on:click=move |_| {
                                                    pull_kind.set(k);
                                                    pull_menu.set(false);
                                                }
                                            >
                                                <span class="check">
                                                    {move || selected().then(|| view! { <Icon name="check" /> })}
                                                </span>
                                                {k.label()}
                                            </button>
                                        }
                                    })
                                    .collect_view()}
                            }
                        }
                    >
                        <button
                            class="tool"
                            disabled=move || net_busy() || !st(|s| s.upstream.is_some())
                            on:click=move |_| remote_op(RemoteOp::Pull)
                            title=move || tf("repo.pull_title", &[("kind", pull_kind.get().label().to_string())])
                        >
                            <span class="ico">{spinner_or(&[RemoteOp::Pull], "pull", Tone::Pull)}</span>
                            {move || t("repo.pull")}
                            {move || {
                                let n = status.data.with(|s| s.as_ref().map_or(0, |s| s.behind));
                                (n > 0).then(|| view! { <span class="badge down">{n}</span> })
                            }}
                        </button>
                    </SplitTool>
                    <button
                        class="tool"
                        disabled=move || net_busy() || !has_remote() || !st(|s| s.branch.is_some())
                        on:click=move |_| remote_op(if st(|s| s.upstream.is_some()) { RemoteOp::Push } else { RemoteOp::Publish })
                        title=move || if st(|s| s.upstream.is_some()) { t("repo.push_hint") } else { t("repo.publish_hint") }
                    >
                        <span class="ico">{spinner_or(&[RemoteOp::Push, RemoteOp::Publish], "push", Tone::Push)}</span>
                        {move || if st(|s| s.upstream.is_some()) { t("repo.push") } else { t("repo.publish") }}
                        {move || {
                            let n = status.data.with(|s| s.as_ref().map_or(0, |s| s.ahead));
                            (n > 0).then(|| view! { <span class="badge up">{n}</span> })
                        }}
                    </button>
                </div>
                <span class="sep"></span>
                <button
                    class="tool"
                    title=move || t("repo.new_branch_hint")
                    on:click=move |_| {
                        let b = status
                            .data
                            .with_untracked(|s| s.as_ref().and_then(|s| s.branch.clone()))
                            .unwrap_or_else(|| "HEAD".into());
                        branch_from.set(Some(b));
                    }
                >
                    <span class="ico"><Icon name="branch-plus" tone=Tone::Branch /></span>
                    {move || t("common.branch")}
                </button>
                // #281: guardar y recuperar el stash, en un único botón dividido.
                <SplitTool
                    open=stash_menu
                    menu_id="stash-menu"
                    caret_label=Signal::derive(|| t("repo.stash_actions"))
                    caret_title=Signal::derive(|| t("repo.stash_actions"))
                    caret_disabled=Signal::derive(move || busy.get().is_some())
                    menu=move || {
                        view! {
                            <div class="tool-menu-head">{move || t("repo.stash_actions")}</div>
                            <button
                                class="tool-menu-item"
                                role="menuitem"
                                disabled=move || !has_changes()
                                title=move || if has_changes() { t("repo.stash_hint") } else { t("repo.stash_empty") }
                                on:click=move |_| {
                                    stash_menu.set(false);
                                    stash_open.set(true);
                                }
                            >
                                <span class="check"><Icon name="stash-save" tone=Tone::Stash /></span>
                                {move || t("repo.stash_save")}
                            </button>
                            <button
                                class="tool-menu-item"
                                role="menuitem"
                                disabled=no_stashes
                                title=move || if no_stashes() { t("repo.stash_pop_empty") } else { t("repo.stash_pop_hint") }
                                on:click=move |_| {
                                    stash_menu.set(false);
                                    pop_open.set(true);
                                }
                            >
                                <span class="check"><Icon name="stash-pop" tone=Tone::Stash /></span>
                                {move || t("repo.stash_pop")}
                            </button>
                        }
                    }
                >
                    <button
                        class="tool"
                        disabled=move || busy.get().is_some() || !has_changes()
                        title=move || if has_changes() {
                            t("repo.stash_hint")
                        } else {
                            t("repo.stash_empty")
                        }
                        on:click=move |_| stash_open.set(true)
                    >
                        <span class="ico"><Icon name="stash-save" tone=Tone::Stash /></span>
                        {move || t("repo.stash")}
                    </button>
                </SplitTool>
                <SplitTool
                    open=integrate_menu
                    menu_id="integrate-menu"
                    caret_label=Signal::derive(|| t("repo.integrate_actions"))
                    caret_title=Signal::derive(|| t("repo.integrate_hint"))
                    caret_disabled=Signal::derive(move || busy.get().is_some())
                    menu=move || {
                        view! {
                            <div class="tool-menu-head">{move || t("repo.integration")}</div>
                            <button
                                class="tool-menu-item"
                                role="menuitem"
                                on:click=move |_| {
                                    integration_op.set(Some(IntegrationOp::Merge));
                                    integrate_menu.set(false);
                                }
                            >
                                <span class="check"><Icon name="merge" tone=Tone::Integrate /></span>
                                {move || t("repo.merge")}
                            </button>
                            <button
                                class="tool-menu-item"
                                role="menuitem"
                                on:click=move |_| {
                                    integration_op.set(Some(IntegrationOp::Rebase));
                                    integrate_menu.set(false);
                                }
                            >
                                <span class="check"><Icon name="list" tone=Tone::Integrate /></span>
                                {move || t("repo.rebase")}
                            </button>
                            <button
                                class="tool-menu-item"
                                role="menuitem"
                                on:click=move |_| {
                                    integration_target.set(None);
                                    integration_op.set(Some(IntegrationOp::Reset));
                                    integrate_menu.set(false);
                                }
                            >
                                <span class="check"><Icon name="rotate-ccw" tone=Tone::Danger /></span>
                                {move || t("repo.reset")}
                            </button>
                            <button
                                class="tool-menu-item"
                                role="menuitem"
                                on:click=move |_| {
                                    integration_op.set(Some(IntegrationOp::ImportPatch));
                                    integrate_menu.set(false);
                                }
                            >
                                <span class="check"><Icon name="file-text" tone=Tone::Integrate /></span>
                                {move || t("repo.import_patch")}
                            </button>
                        }
                    }
                >
                    <button
                        class="tool"
                        disabled=move || busy.get().is_some()
                        aria-haspopup="menu"
                        aria-expanded=move || integrate_menu.get().to_string()
                        aria-controls="integrate-menu"
                        on:click=move |_| integrate_menu.update(|o| *o = !*o)
                        title=move || t("repo.integrate_hint")
                    >
                        <span class="ico"><Icon name="merge" tone=Tone::Integrate /></span>
                        {move || t("repo.integrate")}
                    </button>
                </SplitTool>
                <span class="sep"></span>
                // #281: paneles como iconos; el nombre va en texto oculto (lector y tooltip).
                <div class="tool-group panels-group" role="group" aria-label=move || t("repo.panels_group")>
                    <button
                        class=move || if assistant_open.get() { "tool icon-tool active" } else { "tool icon-tool" }
                        on:click=move |_| store.toggle_assistant(&base.get_value())
                        title=move || t("repo.assistant_hint")
                        aria-pressed=move || if assistant_open.get() { "true" } else { "false" }
                    >
                        <span class="ico"><Icon name="sparkle" tone=Tone::Ai /></span>
                        <span class="sr-only">{move || t("repo.assistant")}</span>
                    </button>
                    <button
                        class=move || if audit_open.get() { "tool icon-tool active" } else { "tool icon-tool" }
                        on:click=move |_| store.toggle_audit_panel(&base.get_value())
                        title=move || t("repo.audit_hint")
                        aria-pressed=move || if audit_open.get() { "true" } else { "false" }
                    >
                        <span class="ico"><Icon name="list" /></span>
                        <span class="sr-only">{move || t("repo.audit")}</span>
                    </button>
                    <button
                        class=move || if terminal_open.get() { "tool icon-tool active" } else { "tool icon-tool" }
                        on:click=move |_| store.toggle_terminal_panel(&base.get_value())
                        title=move || t("repo.terminal_hint")
                        aria-pressed=move || terminal_open.get().to_string()
                        aria-controls="terminal-panel"
                    >
                        <span class="ico"><Icon name="terminal" /></span>
                        <span class="sr-only">{move || t("terminal.title")}</span>
                    </button>
                    <button
                        class="tool icon-tool"
                        on:click=move |_| {
                            let p = current();
                            spawn(async move {
                                let _ = call(ShowInFolder { path: p }).await;
                            });
                        }
                        title=move || t("repo.folder_hint")
                    >
                        <span class="ico"><Icon name="folder" /></span>
                        <span class="sr-only">{move || t("repo.folder")}</span>
                    </button>
                </div>
            </div>
            <Sidebar
                repo=repo.clone()
                active=active_signal
                branches=branches_signal
                status=status_signal
                stashes=stashes
                tags=tags
                tick=Signal::derive(move || {
                    state.tick.get().wrapping_add(state.status_tick.get())
                })
                on_changed=reload
            />
            <Show when=move || store.sidebar_open.get()>
                <Splitter
                    spec=panels::SIDEBAR
                    value=store.sidebar_width
                    label=Signal::derive(|| t("repo.sidebar_resize"))
                    on_change=move |w| store.set_sidebar_width(w)
                    class="sidebar-splitter"
                />
            </Show>
            // Barra lateral plegada: carril estrecho con accesos a cada sección.
            <Show when=move || !store.sidebar_open.get()>
                <nav class="sidebar-rail" aria-label=move || t("repo.sidebar_title")>
                    {[
                        ("computer", (|| t("repo.local")) as fn() -> String),
                        ("cloud", || t("repo.remote")),
                        ("stash", || t("stashes.title")),
                        ("tag", || "Tags".to_string()),
                        ("layers", || t("repo.worktrees")),
                    ]
                        .into_iter()
                        .map(|(icon, label)| {
                            view! {
                                <button
                                    class="sidebar-rail-item"
                                    type="button"
                                    title=label
                                    aria-label=label
                                    on:click=move |_| store.set_sidebar_open(true)
                                >
                                    <Icon name=icon />
                                </button>
                            }
                        })
                        .collect_view()}
                </nav>
            </Show>
            <Show when=move || assistant_open.get()>
                <Splitter
                    spec=panels::ASSISTANT
                    value=store.assistant_width
                    label=Signal::derive(|| t("repo.assistant_resize"))
                    on_change=move |w| store.set_assistant_width(w)
                    class="assistant-splitter"
                />
            </Show>
            <div class="main">
                <OperationBanner
                    repo=active_repo
                    request_repo=base.get_value()
                    status=status_signal
                    on_done=reload
                    on_resolve=move |()| conflict_wizard_open.set(true)
                />
                // F-35: bisect en curso (detectado al abrir el repo, como merge/rebase).
                <super::bisect::BisectPanel repo=active_repo request_repo=base.get_value() on_changed=reload />
                <ViewTabs
                    view=state.view
                    changes=Signal::derive(changes)
                    context=view_context
                />
                <div class="content">
                    // #328: solo la vista central se vuelve a montar al cambiar de worktree (su
                    // estado —filtros, selección, scroll del grafo— vive en el store por ruta);
                    // la pantalla, la barra lateral, el asistente y la terminal se conservan.
                    {move || match state.view.get() {
                        RepoView::Graph => {
                            view! {
                                <GraphView
                                    repo=current()
                                    request_repo=base.get_value()
                                    status=status_signal
                                    on_changed=reload
                                    stashes=Signal::derive(move || stashes.data.get().unwrap_or_default())
                                />
                            }
                                .into_any()
                        }
                        RepoView::Changes => {
                            view! {
                                <ChangesView
                                    repo=current()
                                    request_repo=base.get_value()
                                    status=status_signal
                                    on_changed=reload
                                />
                            }
                                .into_any()
                        }
                        RepoView::Activity => view! { <ActivityView repo=current() /> }.into_any(),
                        RepoView::GitHub => {
                            view! { <GitHubView repo=current() request_repo=base.get_value() on_changed=reload /> }
                                .into_any()
                        }
                        RepoView::Memory => {
                            view! { <RepoMemoryView repo=current() /> }.into_any()
                        }
                        RepoView::Engram => {
                            view! { <super::engram::RepoEngramView repo=current() /> }.into_any()
                        }
                        RepoView::Health => {
                            view! { <RepoHealthView repo=current() request_repo=base.get_value() on_changed=reload /> }.into_any()
                        }
                        RepoView::Reflog => {
                            view! { <RepoReflogView repo=current() request_repo=base.get_value() on_changed=reload /> }.into_any()
                        }
                        RepoView::Submodules => {
                            view! { <RepoSubmodulesView repo=current() on_changed=reload /> }
                                .into_any()
                        }
                        RepoView::Hooks => view! { <RepoHooksView repo=current() request_repo=base.get_value() /> }.into_any(),
                        RepoView::Compare => {
                            view! {
                                <CompareView
                                    repo=current()
                                    request_repo=base.get_value()
                                    on_changed=reload
                                />
                            }
                                .into_any()
                        }
                        RepoView::Review => {
                            view! { <ReviewView repo=current() request_repo=base.get_value() /> }
                                .into_any()
                        }
                        RepoView::Notes => {
                            view! { <RepoNotesView repo=current() request_repo=base.get_value() /> }
                                .into_any()
                        }
                    }}
                    <For
                        each=move || { file_history_target.get().into_iter().collect::<Vec<_>>() }
                        key=|target| (target.repo.clone(), target.path.clone())
                        children=move |target| {
                            let reference = Signal::derive(move || {
                                status_signal
                                    .with(|status| {
                                        status
                                            .as_ref()
                                            .map(|s| {
                                                history_reference_label(
                                                    s.branch.as_deref(),
                                                    s.detached,
                                                    s.head.as_deref(),
                                                )
                                            })
                                            .unwrap_or_else(|| "HEAD".to_string())
                                    })
                            });
                            let query_repo = target.repo.clone();
                            let query_path = target.path.clone();
                            let open_worktree = target.repo.clone();
                            view! {
                                <div class="file-history-layer">
                                    <FileHistoryView
                                        repo=query_repo
                                        path=query_path
                                        reference=reference
                                        on_close=Callback::new(move |()| store.close_file_history(&base.get_value()))
                                        on_open_commit=Callback::new(move |hash: String| {
                                            let tab = base.get_value();
                                            store.close_file_history(&tab);
                                            store.select_commit(&open_worktree, Some(hash));
                                            store.set_view(&tab, RepoView::Graph);
                                        })
                                    />
                                </div>
                            }
                        }
                    />
                </div>
            </div>
            <AssistantPanel
                repo=repo.clone()
                active_worktree=active_signal
                open=Signal::derive(move || assistant_open.get())
                on_close=move |()| store.set_assistant_open(&base.get_value(), false)
                on_changed=reload
                on_wizard=Callback::new(move |wizard| {
                    let (op, target) = match wizard {
                        ChatWizard::Merge => (IntegrationOp::Merge, None),
                        ChatWizard::Rebase => (IntegrationOp::Rebase, None),
                        ChatWizard::Reset(target) => (IntegrationOp::Reset, target),
                    };
                    integration_target.set(target);
                    integration_op.set(Some(op));
                })
                on_detach=Callback::new(move |()| {
                    let repo = current();
                    let base_repo = base.get_value();
                    spawn(async move {
                        match call(OpenAssistantWindow { repo }).await {
                            Ok(()) => store.set_assistant_open(&base_repo, false),
                            Err(e) => store.report(&e, &t("assistant.detach_failed")),
                        }
                    });
                })
            />
            <TerminalPanel repo=repo.clone() active_worktree=active_signal />
            <Show when=move || rules_open.get()>
                {move || {
                    view! {
                        <RulesEditor
                            repo=current()
                            on_close=move |()| rules_open.set(false)
                            on_changed=reload
                        />
                    }
                }}
            </Show>
            <AuditPanel repo=repo.clone() />
            {move || {
                branch_from
                    .get()
                    .map(|from| {
                        view! {
                            <NewBranchDialog
                                repo=current()
                                from=from
                                tab=base.get_value()
                                on_close=move |()| branch_from.set(None)
                                on_done=reload
                            />
                        }
                    })
            }}
            {move || {
                stash_open
                    .get()
                    .then(|| {
                        view! {
                            <StashCreateDialog
                                repo=current()
                                on_close=move |()| stash_open.set(false)
                                on_done=reload
                            />
                        }
                    })
            }}
            {move || {
                pop_open
                    .get()
                    .then(|| {
                        view! {
                            <StashConfirmWizard
                                repo=current()
                                label=t("repo.last_stash")
                                kind=StashConfirmKind::Pop
                                on_close=move |()| pop_open.set(false)
                                on_done=reload
                            />
                        }
                    })
            }}
            {move || {
                optimize_open
                    .get()
                    .then(|| {
                        view! {
                            <OptimizeWizard
                                repo=path.get_value()
                                on_close=move |()| optimize_open.set(false)
                                on_done=reload
                            />
                        }
                    })
            }}
            {move || {
                conflict_wizard_open
                    .get()
                    .then(|| {
                        view! {
                            <ConflictWizard
                                repo=current()
                                on_close=move |()| conflict_wizard_open.set(false)
                                on_done=reload
                            />
                        }
                    })
            }}
            {move || {
                undo_open
                    .get()
                    .then(|| {
                        view! {
                            <UndoWizard
                                repo=current()
                                on_close=move |()| undo_open.set(false)
                                on_done=reload
                            />
                        }
                    })
            }}
            <Show when=move || force_push_open.get()>
                {move || match force_push_remote.get() {
                    Some(remote) => view! {
                        <ForcePushWizard
                            repo=current()
                            remote=remote
                            on_close=move |()| force_push_open.set(false)
                            on_done=reload
                        />
                    }
                        .into_any(),
                    None => view! {
                        <ForcePushWizard
                            repo=current()
                            on_close=move |()| force_push_open.set(false)
                            on_done=reload
                        />
                    }
                        .into_any(),
                }}
            </Show>
            {move || {
                integration_op
                    .get()
                    .map(|op| match op {
                        IntegrationOp::Merge => view! {
                            <MergeWizard
                                repo=current()
                                on_close=move |()| integration_op.set(None)
                                on_done=reload
                            />
                        }
                            .into_any(),
                        IntegrationOp::Rebase => view! {
                            <RebaseWizard
                                repo=current()
                                on_close=move |()| integration_op.set(None)
                                on_done=reload
                            />
                        }
                            .into_any(),
                        IntegrationOp::ImportPatch => view! {
                            <PatchImportWizard
                                repo=current()
                                on_close=move |()| integration_op.set(None)
                                on_done=reload
                            />
                        }
                            .into_any(),
                        IntegrationOp::Reset => {
                            let close = Callback::new(move |()| {
                                integration_op.set(None);
                                integration_target.set(None);
                            });
                            match integration_target.get() {
                                Some(target) => view! {
                                    <ResetWizard
                                        repo=current()
                                        target=target
                                        on_close=close
                                        on_done=reload
                                    />
                                }
                                    .into_any(),
                                None => view! {
                                    <ResetWizard
                                        repo=current()
                                        on_close=close
                                        on_done=reload
                                    />
                                }
                                    .into_any(),
                            }
                        }
                    })
            }}
        </div>
    }
}

fn operation_name(op: RepoOperation) -> &'static str {
    match op {
        RepoOperation::Merge => "merge",
        RepoOperation::Rebase => "rebase",
        RepoOperation::CherryPick => "cherry-pick",
        RepoOperation::Revert => "revert",
        RepoOperation::Am => "am",
    }
}
