use arka_contract::{
    CheckForUpdates, CurrentIdentity, EnvironmentDto, GetSettings, ImportGlobalIdentity,
    ListProfiles, OpenExternal, OpenSystemTerminal, RecentRepositoryDto, SystemEnvironment,
    VcStatus, WorkspaceRecents,
};
use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::action_tone::Tone;
use crate::add_repo_flow::AddRepoStep;
use crate::components::background::BackgroundMode;
use crate::components::command_palette::CommandPalette;
use crate::components::hook_output::HookFailurePanel;
use crate::components::kbd::{Kbd, detect_platform};
use crate::components::shortcut_help::ShortcutHelp;
use crate::components::ui::{Avatar, Toasts};
use crate::format::{basename, worktree_color};
use crate::i18n::{init_language, set_language, t, tf};
use crate::icons::{Icon, ToneDefs};
use crate::ipc::call;
use crate::screens::add_repo::AddRepoFlow;
use crate::screens::home::Home;
use crate::screens::repo::RepoScreen;
use crate::screens::settings::Settings;
use crate::screens::sparse::SparseModeChip;
use crate::screens::wizards::ai_setup::AiSetupWizard;
use crate::screens::wizards::profile_setup::ProfileSetupWizard;
use crate::shortcuts::{self, ShortcutAction};
use crate::store::{Active, RepoCommand, RepoView, Store, ToastKind};
use crate::tab_status::TabDot;
use crate::util::{apply_platform, apply_theme, spawn};

/// #361: texto del punto de estado de una pestaña (tooltip y lector de pantalla).
fn tab_dot_label(dot: TabDot) -> String {
    match dot {
        TabDot::Attention => t("tab_status.attention"),
        TabDot::Behind(n) => crate::i18n::tp(
            "tab_status.behind_one",
            "tab_status.behind_many",
            n as usize,
        ),
        TabDot::Ahead(n) => {
            crate::i18n::tp("tab_status.ahead_one", "tab_status.ahead_many", n as usize)
        }
        TabDot::Dirty => t("tab_status.dirty"),
        TabDot::Clean => t("tab_status.clean"),
    }
}

fn repo_required(store: Store) {
    store.toast(
        ToastKind::Info,
        t("app.repo_required_title"),
        Some(t("app.repo_required_body")),
    );
}

#[component]
pub fn App() -> impl IntoView {
    // F-14: la señal del idioma nace en el owner raíz; así sobrevive a tareas y vistas.
    init_language();
    let store = Store::new();
    provide_context(store);

    // F-14 + #90: idioma de la interfaz y avatares se cargan una vez al arrancar.
    spawn(async move {
        if let Ok(settings) = call(GetSettings).await {
            set_language(settings.language);
            store.set_gravatar_enabled(settings.gravatar_enabled);
            store.auto_fetch_minutes.set(settings.auto_fetch_minutes);
            store
                .notifications_enabled
                .set(settings.notifications_enabled);
            store.signature_badges.set(settings.signature_badges);
            // F-34.5: sin clave pública el backend responde «no configurado» sin tocar la red, y
            // solo se avisa si hay una versión nueva; los errores de red se callan al arrancar.
            if settings.check_updates_on_start
                && let Ok(found) = call(CheckForUpdates).await
                && let Some(version) = crate::updates::startup_notice(&found)
            {
                store.toast(
                    ToastKind::Info,
                    tf("updates.startup_title", &[("version", version)]),
                    Some(t("updates.startup_body")),
                );
            }
        }
    });

    // F-53: un único listener global resuelve los atajos con el registro central.
    let shortcut_handle =
        window_event_listener(ev::keydown, move |event: web_sys::KeyboardEvent| {
            let typing = event
                .target()
                .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|element| {
                    let editable = element
                        .get_attribute("contenteditable")
                        .is_some_and(|value| value != "false");
                    shortcuts::is_typing_target(&element.tag_name(), editable)
                });
            let info = shortcuts::KeyEventInfo {
                key: event.key(),
                ctrl: event.ctrl_key(),
                meta: event.meta_key(),
                alt: event.alt_key(),
                shift: event.shift_key(),
            };
            let Some(action) = shortcuts::resolve(&info, typing) else {
                return;
            };
            event.prevent_default();
            let active_repo = || match store.active.get_untracked() {
                Active::Repo(path) => Some(path),
                _ => None,
            };
            match action {
                // F-42.3: salir de verdad (con confirmación si hay operaciones en curso).
                ShortcutAction::Quit => crate::components::background::quit(false),
                ShortcutAction::Palette => {
                    let opening = !store.palette_open.get_untracked();
                    if opening {
                        store.shortcuts_open.set(false);
                    }
                    store.palette_open.set(opening);
                }
                ShortcutAction::Help => {
                    let opening = !store.shortcuts_open.get_untracked();
                    if opening {
                        store.palette_open.set(false);
                    }
                    store.shortcuts_open.set(opening);
                }
                ShortcutAction::Settings => {
                    store.palette_open.set(false);
                    store.shortcuts_open.set(false);
                    store.set_active(Active::Settings);
                }
                ShortcutAction::Terminal => {
                    if let Some(repo) = active_repo() {
                        store.toggle_terminal_panel(&repo);
                    } else {
                        repo_required(store);
                    }
                }
                ShortcutAction::Assistant => {
                    if let Some(repo) = active_repo() {
                        store.toggle_assistant(&repo);
                    } else {
                        repo_required(store);
                    }
                }
                ShortcutAction::Commit => {
                    if let Some(repo) = active_repo() {
                        store.set_view(&repo, RepoView::Changes);
                        store.request_commit_focus(&repo);
                    } else {
                        repo_required(store);
                    }
                }
                ShortcutAction::ViewHistory => {
                    if let Some(repo) = active_repo() {
                        store.set_view(&repo, RepoView::Graph);
                    } else {
                        repo_required(store);
                    }
                }
                ShortcutAction::ViewChanges => {
                    if let Some(repo) = active_repo() {
                        store.set_view(&repo, RepoView::Changes);
                    } else {
                        repo_required(store);
                    }
                }
                ShortcutAction::ViewActivity => {
                    if let Some(repo) = active_repo() {
                        store.set_view(&repo, RepoView::Activity);
                    } else {
                        repo_required(store);
                    }
                }
                ShortcutAction::ViewGitHub => {
                    if let Some(repo) = active_repo() {
                        store.set_view(&repo, RepoView::GitHub);
                    } else {
                        repo_required(store);
                    }
                }
                ShortcutAction::GraphFocus => {
                    if let Some(repo) = active_repo()
                        && store.repo(&repo).view.get_untracked() == RepoView::Graph
                    {
                        store.request_graph_focus(&repo);
                    }
                }
                ShortcutAction::ViewHealth => {
                    if let Some(repo) = active_repo() {
                        store.set_view(&repo, RepoView::Health);
                    } else {
                        repo_required(store);
                    }
                }
                ShortcutAction::AddRepository => {
                    store.add_repo_dir.set(None);
                    store.open_add_repo(AddRepoStep::Menu);
                }
                // #384: abre la barra lateral (si estaba plegada) y enfoca su buscador.
                ShortcutAction::SidebarSearch => {
                    if active_repo().is_some() {
                        store.set_sidebar_open(true);
                        request_animation_frame(|| {
                            if let Some(input) = document()
                                .get_element_by_id("sidebar-search")
                                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
                            {
                                let _ = input.focus();
                            }
                        });
                    } else {
                        repo_required(store);
                    }
                }
                // #280: las mismas órdenes que los botones de la barra y la paleta.
                ShortcutAction::Fetch | ShortcutAction::Pull | ShortcutAction::Push => {
                    let command = match action {
                        ShortcutAction::Fetch => RepoCommand::Fetch,
                        ShortcutAction::Pull => RepoCommand::Pull,
                        _ => RepoCommand::Push,
                    };
                    if let Some(repo) = active_repo() {
                        store.palette_open.set(false);
                        store.send_repo_command(&repo, command);
                    } else {
                        repo_required(store);
                    }
                }
            }
        });
    on_cleanup(move || shortcut_handle.remove());

    let env = RwSignal::new(None::<EnvironmentDto>);
    let profile_name = RwSignal::new(None::<String>);
    let profile_email = RwSignal::new(None::<String>);
    let profile_color = RwSignal::new(None::<u8>);
    let prefill_name = RwSignal::new(None::<String>);
    let prefill_email = RwSignal::new(None::<String>);
    let profile_setup_open = RwSignal::new(false);
    let profile_menu_open = RwSignal::new(false);
    let notif_open = RwSignal::new(false);
    let terminal_open = RwSignal::new(false);
    let terminal_repos = RwSignal::new(Vec::<RecentRepositoryDto>::new());
    // Terminal: con un repo activo despliega su panel integrado; en Inicio deja elegir repo.
    let toggle_terminal = move || match store.active.get_untracked() {
        Active::Repo(path) => store.toggle_terminal_panel(&path),
        _ => {
            let opening = !terminal_open.get_untracked();
            terminal_open.set(opening);
            if opening {
                spawn(async move {
                    if let Ok(list) = call(WorkspaceRecents).await {
                        terminal_repos.try_set(crate::dashboard::order_repos(&list));
                    }
                });
            }
        }
    };
    let terminal_active = move || match store.active.get() {
        Active::Repo(path) => store.terminal_panel_open(&path).get(),
        _ => terminal_open.get(),
    };

    // Tema y plataforma en <html> al arrancar.
    spawn(async move {
        if let Ok(e) = call(SystemEnvironment).await {
            apply_platform(&e.platform);
            env.set(Some(e));
        }
        if let Ok(s) = call(GetSettings).await {
            apply_theme(&s.theme);
        }
        // F-20.6: importa la identidad global una única vez, antes de listar perfiles.
        if let Ok(Some(imported)) = call(ImportGlobalIdentity).await {
            store.toast(
                ToastKind::Info,
                t("app.identity_imported"),
                Some(tf("app.identity_ready", &[("name", imported.label)])),
            );
        }
        if let Ok(p) = call(ListProfiles).await
            && let Some(first) = p
                .active_profile_id
                .as_ref()
                .and_then(|id| p.profiles.iter().find(|profile| &profile.id == id))
                .or_else(|| p.profiles.first())
        {
            profile_name.set(Some(first.user_name.clone()));
            profile_email.set(Some(first.email.clone()));
            profile_color.set(Some(first.color));
        }
    });

    // Precarga la identidad desde git (repo abierto) para el wizard de perfil.
    let load_identity_prefill = move || {
        if let Some(repo) = store.open_repos.with_untracked(|r| r.first().cloned()) {
            spawn(async move {
                if let Ok(ci) = call(CurrentIdentity { repo }).await {
                    if let Some(n) = ci.user_name {
                        prefill_name.set(Some(n));
                    }
                    if let Some(e) = ci.email {
                        prefill_email.set(Some(e));
                    }
                }
            });
        }
    };

    let is_active = move |a: &Active| store.active.with(|x| x == a);

    // F-16.6: color del worktree activo para la barra de estado.
    // #361: las pestañas en segundo plano refrescan su punto cada 5 min con `git status` (local,
    // sin red): «para traer» refleja el último fetch conocido de ese repositorio.
    let refresh_tab_dots = move || {
        let active = match store.active.get_untracked() {
            Active::Repo(path) => Some(path),
            _ => None,
        };
        for repo in store.open_repos.get_untracked() {
            if active.as_deref() == Some(repo.as_str()) {
                continue;
            }
            spawn(async move {
                if let Ok(st) = call(VcStatus { repo: repo.clone() }).await {
                    store
                        .tab_dot(&repo)
                        .try_set(Some(crate::tab_status::tab_dot(&st)));
                }
            });
        }
    };
    refresh_tab_dots();
    if let Ok(handle) =
        set_interval_with_handle(refresh_tab_dots, std::time::Duration::from_secs(300))
    {
        on_cleanup(move || handle.clear());
    }
    let active_worktree_color = Memo::new(move |_| match store.active.get() {
        Active::Repo(path) => store.worktree_color(&path).get(),
        _ => None,
    });

    view! {
        <div class="app">
            <ToneDefs />
            <a class="skip-link" href="#main">{move || t("app.skip_link")}</a>
            <div class="titlebar" data-tauri-drag-region>
                <div class="titlebar-tabs" role="navigation" aria-label=move || t("app.tabs")>
                // #361: Inicio con el mismo aspecto de píldora que las pestañas y una casa en degradado.
                <button
                    class=move || {
                        if is_active(&Active::Projects) { "tab repo-tab home-tab active" } else { "tab repo-tab home-tab" }
                    }
                    on:click=move |_| store.set_active(Active::Projects)
                    aria-current=move || if is_active(&Active::Projects) { "page" } else { "false" }
                    tabindex=move || if is_active(&Active::Projects) { "0" } else { "-1" }
                >
                    <Icon name="home" tone=Tone::Fetch />
                    <span class="tab-label">{move || t("app.home")}</span>
                </button>
                <For
                    each=move || store.open_repos.get()
                    key=String::clone
                    children=move |p| {
                        let me = Active::Repo(p.clone());
                        let me2 = me.clone();
                        let me3 = me.clone();
                        let (p1, p2) = (p.clone(), p.clone());
                        let p3 = p.clone();
                        // #361: punto de estado (último conocido) y cierre con el botón central.
                        let dot = store.tab_dot(&p);
                        let p_mid = p.clone();
                        view! {
                            <div
                                class=move || if is_active(&me) { "tab repo-tab active" } else { "tab repo-tab" }
                                role="presentation"
                                title=p.clone()
                                on:auxclick=move |e: web_sys::MouseEvent| {
                                    if e.button() == 1 {
                                        e.prevent_default();
                                        store.close_repo(&p_mid);
                                    }
                                }
                            >
                                <button
                                    class="tab-main"
                                    aria-current=move || if is_active(&me2) { "page" } else { "false" }
                                    tabindex=move || if is_active(&me3) { "0" } else { "-1" }
                                    on:click=move |_| store.set_active(Active::Repo(p1.clone()))
                                    on:keydown=move |e| {
                                        if e.key() == "Enter" || e.key() == " " {
                                            e.prevent_default();
                                            store.set_active(Active::Repo(p3.clone()));
                                        }
                                    }
                                >
                                    {move || {
                                        let state = dot.get();
                                        let (class, label) = match state {
                                            Some(d) => (d.class(), tab_dot_label(d)),
                                            None => ("tab-dot unknown", String::new()),
                                        };
                                        view! {
                                            <span class=class title=label.clone() aria-hidden="true"></span>
                                            <span class="sr-only">{label}</span>
                                        }
                                    }}
                                    <span class="ellipsis tab-label">{basename(&p).to_string()}</span>
                                </button>
                                <button
                                    class="close"
                                    aria-label=move || t("app.close_tab")
                                    on:click=move |e| {
                                        e.stop_propagation();
                                        store.close_repo(&p2);
                                    }
                                >
                                    <Icon name="close" />
                                </button>
                            </div>
                        }
                    }
                />
                // #361: abrir, clonar o crear un repositorio sin pasar por Inicio.
                <button
                    class="tab-add"
                    type="button"
                    aria-label=move || t("app.add_repository")
                    title=move || format!("{} ({})", t("app.add_repository"), shortcuts::display_canonical("Mod+T", detect_platform()))
                    on:click=move |_| {
                        store.add_repo_dir.set(None);
                        store.open_add_repo(AddRepoStep::Menu);
                    }
                >
                    <Icon name="plus" />
                </button>
                </div>
                <div class="grow" data-tauri-drag-region></div>
                <button
                    class="titlebar-search"
                    aria-keyshortcuts="Control+K Meta+K"
                    on:click=move |_| {
                        store.shortcuts_open.set(false);
                        store.palette_open.set(true);
                    }
                >
                    <span class="icon"><Icon name="search" /></span>
                    <span class="titlebar-search-text ellipsis">{move || t("app.search_placeholder")}</span>
                    <Kbd chord="Mod+K" />
                </button>
                <div class="grow" data-tauri-drag-region></div>
                <div class="topbar-actions">
                    <div class="notif-wrap">
                        <button
                            class=move || if terminal_active() { "icon-btn active" } else { "icon-btn " }
                            on:click=move |_| toggle_terminal()
                            aria-label=move || t("app.terminal")
                            title=move || t("app.terminal")
                            aria-expanded=move || terminal_active().to_string()
                        >
                            <span class="icon"><Icon name="terminal" /></span>
                        </button>
                        <Show when=move || terminal_open.get() fallback=|| ()>
                            <div class="profile-menu-backdrop" on:click=move |_| terminal_open.set(false)></div>
                            <div class="popover terminal-popover" role="dialog" aria-label=move || t("app.terminal")>
                                <div class="popover-head">{move || t("app.terminal_pick")}</div>
                                {move || {
                                    let list = terminal_repos.get();
                                    if list.is_empty() {
                                        return view! { <div class="popover-empty">{move || t("projects.empty_body")}</div> }.into_any();
                                    }
                                    list.into_iter()
                                        .take(10)
                                        .map(|repo| {
                                            let (p1, p2) = (repo.path.clone(), repo.path.clone());
                                            view! {
                                                <div class="terminal-pick">
                                                    <button
                                                        class="terminal-pick-main"
                                                        title=move || t("home.terminal_integrated")
                                                        on:click=move |_| {
                                                            terminal_open.set(false);
                                                            store.open_repo_terminal(&p1);
                                                        }
                                                    >
                                                        <Icon name="terminal" />
                                                        <span class="grow ellipsis">{repo.name.clone()}</span>
                                                    </button>
                                                    <button
                                                        class="icon-btn"
                                                        title=move || t("projects.card_terminal")
                                                        aria-label=move || t("projects.card_terminal")
                                                        on:click=move |_| {
                                                            terminal_open.set(false);
                                                            let cwd = p2.clone();
                                                            spawn(async move {
                                                                if let Err(e) = call(OpenSystemTerminal { cwd }).await {
                                                                    store.report(&e, &t("projects.terminal_failed"));
                                                                }
                                                            });
                                                        }
                                                    >
                                                        <Icon name="computer" />
                                                    </button>
                                                </div>
                                            }
                                        })
                                        .collect_view()
                                        .into_any()
                                }}
                            </div>
                        </Show>
                    </div>
                    <div class="notif-wrap">
                        <button
                            class=move || if notif_open.get() { "icon-btn active" } else { "icon-btn " }
                            on:click=move |_| notif_open.update(|o| *o = !*o)
                            aria-label=move || t("app.notifications")
                            title=move || t("app.notifications")
                        >
                            <span class="icon"><Icon name="bell" /></span>
                            {move || {
                                let n = store.toasts.with(Vec::len);
                                (n > 0).then(|| view! { <span class="notif-badge">{n}</span> })
                            }}
                        </button>
                        <Show when=move || notif_open.get() fallback=|| ()>
                            <div class="popover" role="dialog" aria-label=move || t("app.notifications")>
                                <div class="popover-head">{move || t("app.notifications")}</div>
                                {move || {
                                    let list = store.toasts.get();
                                    if list.is_empty() {
                                        view! { <div class="popover-empty">{move || t("app.no_notifications")}</div> }.into_any()
                                    } else {
                                        list
                                            .into_iter()
                                            .map(|toast| {
                                                let id = toast.id;
                                                view! {
                                                    <div class="notif-item">
                                                        <span class=format!("notif-dot {}", toast.kind.class())></span>
                                                        <div class="grow">
                                                            <strong>{toast.title}</strong>
                                                            {toast.message.clone().map(|m| view! { <div class="muted">{m}</div> })}
                                                        </div>
                                                        <button
                                                            class="btn ghost sm"
                                                            aria-label=move || t("app.dismiss_notification")
                                                            on:click=move |_| store.dismiss(id)
                                                        >
                                                            <Icon name="close" />
                                                        </button>
                                                    </div>
                                                }
                                            })
                                            .collect_view()
                                            .into_any()
                                    }
                                }}
                            </div>
                        </Show>
                    </div>
                    <button
                        class=move || if is_active(&Active::Settings) { "tab active" } else { "tab " }
                        on:click=move |_| store.set_active(Active::Settings)
                        aria-label=move || t("app.settings")
                        title=move || t("app.settings")
                    >
                        <span class="icon gear">
                            <Icon name="gear" />
                        </span>
                    </button>
                    <div class="profile-wrap">
                        <button
                            class="profile-btn"
                            aria-haspopup="menu"
                            aria-expanded=move || profile_menu_open.get().to_string()
                            on:click=move |_| {
                                if profile_name.with(Option::is_none) {
                                    load_identity_prefill();
                                    profile_setup_open.set(true);
                                } else {
                                    profile_menu_open.update(|open| *open = !*open);
                                }
                            }
                            title=move || t("app.profile")
                        >
                            {move || {
                                view! {
                                    <Avatar
                                        name=profile_name
                                            .get()
                                            .unwrap_or_else(|| t("app.configure_profile"))
                                        email=profile_email.get().unwrap_or_default()
                                        size=24
                                        color=profile_color.get()
                                    />
                                }
                            }}
                            <span class="profile-name">
                                {move || profile_name.get().unwrap_or_else(|| t("app.configure_profile"))}
                            </span>
                            <span class="icon"><Icon name="chevron-down" /></span>
                        </button>
                        <Show when=move || profile_menu_open.get() fallback=|| ()>
                            <div
                                class="profile-menu-backdrop"
                                on:click=move |_| profile_menu_open.set(false)
                            ></div>
                            <div class="profile-menu" role="menu" aria-label=move || t("app.profile")>
                                <div class="profile-menu-head">
                                    {move || {
                                        view! {
                                            <Avatar
                                                name=profile_name.get().unwrap_or_else(|| t("app.configure_profile"))
                                                email=profile_email.get().unwrap_or_default()
                                                size=32
                                                color=profile_color.get()
                                            />
                                        }
                                    }}
                                    <div class="grow">
                                        <strong>{move || profile_name.get().unwrap_or_else(|| t("app.configure_profile"))}</strong>
                                        <div class="muted ellipsis">
                                            {move || profile_email.get().unwrap_or_default()}
                                        </div>
                                    </div>
                                </div>
                                <button
                                    class="profile-menu-item"
                                    role="menuitem"
                                    on:click=move |_| {
                                        profile_menu_open.set(false);
                                        load_identity_prefill();
                                        profile_setup_open.set(true);
                                    }
                                >
                                    <Icon name="user" /> {move || t("app.profile_menu_edit")}
                                </button>
                                <button
                                    class="profile-menu-item"
                                    role="menuitem"
                                    on:click=move |_| {
                                        profile_menu_open.set(false);
                                        store.open_settings("profiles");
                                    }
                                >
                                    <Icon name="user" /> {move || t("app.profile_menu_manage")}
                                </button>
                                <button
                                    class="profile-menu-item"
                                    role="menuitem"
                                    on:click=move |_| {
                                        profile_menu_open.set(false);
                                        store.open_settings("ai");
                                    }
                                >
                                    <Icon name="sparkle" /> {move || t("app.profile_menu_ai")}
                                </button>
                                <button
                                    class="profile-menu-item"
                                    role="menuitem"
                                    on:click=move |_| {
                                        profile_menu_open.set(false);
                                        store.open_settings("general");
                                    }
                                >
                                    <Icon name="gear" /> {move || t("app.settings")}
                                </button>
                            </div>
                        </Show>
                    </div>
                </div>
            </div>
            <main id="main" tabindex="-1" style="min-height: 0; overflow: hidden">
                {move || match store.active.get() {
                    Active::Projects => view! { <Home /> }.into_any(),
                    Active::Settings => view! { <Settings /> }.into_any(),
                    Active::Repo(p) => {
                        if store.open_repos.with_untracked(|r| r.contains(&p)) {
                            view! { <RepoScreen repo=p /> }.into_any()
                        } else {
                            ().into_any()
                        }
                    }
                }}
            </main>
            <footer class="statusbar">
                <span>
                    {move || {
                        env.with(|e| match e.as_ref().and_then(|e| e.git_version.as_ref()) {
                            Some(v) => format!("git {v}"),
                            None => t("app.git_not_found"),
                        })
                    }}
                </span>
                {move || env.with(|e| e.as_ref().and_then(|e| e.gh_version.clone())).map(|v| view! { <span>"gh " {v}</span> })}
                {move || {
                    active_worktree_color
                        .get()
                        .map(|color| {
                            view! {
                                <span class="statusbar-worktree" title=move || t("app.worktree_color")>
                                    <span
                                        class="worktree-dot"
                                        style=format!("background: {}", worktree_color(color))
                                    ></span>
                                    "worktree"
                                </span>
                            }
                        })
                }}
                // F-40: modo del worktree (parcial / sparse).
                <SparseModeChip />
                <span class="grow"></span>
                <span class="statusbar-brand">
                    <img class="statusbar-logo" src="/logo.png" alt="" />
                    "Arka Git " {move || env.with(|e| e.as_ref().map(|e| e.app_version.clone()).unwrap_or_default())}
                </span>
            </footer>
            {move || {
                env.with(|e| e.as_ref().is_some_and(|e| e.git_version.is_none()))
                    .then(|| {
                        view! {
                            <div class="overlay">
                                <div class="dialog">
                                    <header>
                                        <h2>{move || t("app.git_required_title")}</h2>
                                    </header>
                                    <div class="body">
                                        <p>{move || t("app.git_required_body")} <code>"git"</code> {move || t("app.git_required_body_suffix")}</p>
                                        <button
                                            class="btn primary"
                                            on:click=move |_| {
                                                spawn(async {
                                                    let _ = call(OpenExternal { url: "https://git-scm.com/downloads".into() }).await;
                                                });
                                            }
                                        >
                                            {move || t("app.download_git")}
                                        </button>
                                        <button class="btn" on:click=move |_| store.set_active(Active::Settings)>
                                            {move || t("app.set_git_path")}
                                        </button>
                                    </div>
                                </div>
                            </div>
                        }
                    })
            }}
            {move || store.ai_wizard_open.get().then(|| view! { <AiSetupWizard on_close=move |()| store.set_ai_wizard(false) /> })}
            {move || {
                profile_setup_open
                    .get()
                    .then(|| {
                        view! {
                            <ProfileSetupWizard
                                prefill_name=prefill_name.get().unwrap_or_default()
                                prefill_email=prefill_email.get().unwrap_or_default()
                                on_saved=move |()| {
                                    spawn(async move {
                                        if let Ok(p) = call(ListProfiles).await
                                            && let Some(f) = p
                                                .active_profile_id
                                                .as_ref()
                                                .and_then(|id| {
                                                    p.profiles.iter().find(|profile| &profile.id == id)
                                                })
                                                .or_else(|| p.profiles.first())
                                        {
                                            profile_name.set(Some(f.user_name.clone()));
                                            profile_email.set(Some(f.email.clone()));
                                            profile_color.set(Some(f.color));
                                        }
                                    });
                                }
                                on_close=move |()| profile_setup_open.set(false)
                            />
                        }
                    })
            }}
            <CommandPalette />
            <AddRepoFlow />
            <ShortcutHelp />
            <HookFailurePanel />
            // F-42: estado de la sesión, bandeja y «Salir» con confirmación.
            <BackgroundMode />
            <Toasts />
        </div>
    }
}

/// Asistente en ventana propia (`index.html?assistant=<repo>`): solo el chat del repositorio.
///
/// Las acciones destructivas que propone el chat (merge, rebase, reset) siguen en su wizard de
/// la ventana principal; aquí solo se avisa.
#[component]
pub fn DetachedAssistant(repo: String) -> impl IntoView {
    use crate::screens::assistant::AssistantPanel;

    init_language();
    let store = Store::new();
    provide_context(store);
    spawn(async move {
        if let Ok(e) = call(SystemEnvironment).await {
            apply_platform(&e.platform);
        }
        if let Ok(settings) = call(GetSettings).await {
            apply_theme(&settings.theme);
            set_language(settings.language);
            store.set_gravatar_enabled(settings.gravatar_enabled);
            store.auto_fetch_minutes.set(settings.auto_fetch_minutes);
            store
                .notifications_enabled
                .set(settings.notifications_enabled);
            store.signature_badges.set(settings.signature_badges);
        }
    });
    let close_window = move |()| {
        if let Some(w) = web_sys::window() {
            let _ = w.close();
        }
    };
    view! {
        <div class="detached-assistant">
            <AssistantPanel
                repo=repo
                open=Signal::derive(|| true)
                on_close=close_window
                on_changed=move |()| {}
                on_wizard=move |_| {
                    store.toast(ToastKind::Info, t("assistant.detached_wizard"), None);
                }
            />
            {move || store.ai_wizard_open.get().then(|| view! { <AiSetupWizard on_close=move |()| store.set_ai_wizard(false) /> })}
            <HookFailurePanel />
            <Toasts />
        </div>
    }
}
