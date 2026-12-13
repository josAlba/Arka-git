//! #361: flujo global «Añadir repositorio». Lo abren el botón + de las pestañas, `Ctrl/Cmd+T`, la
//! paleta e Inicio. Cada opción sigue en su wizard paso a paso (abrir, clonar, crear o escanear).

use arka_contract::{OpenRepository, PickDirectory, RecentRepositoryDto, WorkspaceRecents};
use leptos::prelude::*;

use super::projects::ScanFolderWizard;
use super::wizards::{clone::CloneWizard, init::InitWizard};
use crate::action_tone::Tone;
use crate::add_repo_flow::AddRepoStep;
use crate::components::ui::Dialog;
use crate::format::{basename, parent_dir};
use crate::i18n::t;
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::{HomeSection, Store, ToastKind};
use crate::util::{relative_time, spawn, use_async};

/// Abre una carpeta: si es repo lo abre; si no, ofrece inicializarlo (wizard con esa carpeta).
pub fn open_folder(store: Store) {
    spawn(async move {
        let Ok(Some(dir)) = call(PickDirectory {
            title: Some(t("projects.open_pick_title")),
        })
        .await
        else {
            return;
        };
        match call(OpenRepository { path: dir.clone() }).await {
            Ok(r) => {
                store.open_repo(&r.path);
                store.recents_tick.update(|n| *n += 1);
            }
            Err(e) if e.code == "workspace.not-a-repository" => {
                store.toast(
                    ToastKind::Info,
                    t("projects.not_repo_title"),
                    Some(t("projects.not_repo_body")),
                );
                store.add_repo_dir.set(Some(parent_dir(&dir)));
                store.open_add_repo(AddRepoStep::Init);
            }
            Err(e) => store.report(&e, &t("projects.open_failed")),
        }
    });
}

/// Monta el modal o el wizard del paso actual. Se coloca una vez en la raíz de la app.
#[component]
pub fn AddRepoFlow() -> impl IntoView {
    let store = Store::get();
    let finish = move || {
        store.add_repo.set(None);
        store.add_repo_dir.set(None);
        store.recents_tick.update(|n| *n += 1);
    };
    move || match store.add_repo.get() {
        None => ().into_any(),
        Some(AddRepoStep::Menu) => view! {
            <AddRepoDialog on_close=move |()| store.add_repo.set(None) />
        }
        .into_any(),
        Some(AddRepoStep::Init) => view! {
            <InitWizard
                initial_dir=store.add_repo_dir.get_untracked().unwrap_or_default()
                on_close=move |()| finish()
            />
        }
        .into_any(),
        Some(AddRepoStep::Clone) => {
            view! { <CloneWizard on_close=move |()| finish() /> }.into_any()
        }
        Some(AddRepoStep::Scan) => view! {
            <ScanFolderWizard
                on_close=move |()| finish()
                on_added=move |_| store.recents_tick.update(|n| *n += 1)
            />
        }
        .into_any(),
    }
}

/// Modal de «Añadir repositorio»: opciones grandes con icono de color y, debajo, los recientes
/// que no están abiertos para reabrirlos con un clic.
#[component]
fn AddRepoDialog(#[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let recents = use_async(|| call(WorkspaceRecents));
    let closed_recents = move || {
        let open = store.open_repos.get();
        recents.data.with(|r| {
            r.as_deref()
                .unwrap_or_default()
                .iter()
                .filter(|r| !open.contains(&r.path))
                .take(5)
                .cloned()
                .collect::<Vec<RecentRepositoryDto>>()
        })
    };
    let option = move |slug: &'static str,
                       icon: &'static str,
                       tone: Tone,
                       title: fn() -> String,
                       desc: fn() -> String,
                       action: Callback<()>| {
        view! {
            <button
                class=format!("add-repo-option {slug}")
                type="button"
                style=format!("--tone: var(--tone-{}-to)", tone.key())
                on:click=move |_| action.run(())
            >
                <span class="add-repo-icon"><Icon name=icon tone=tone /></span>
                <span class="add-repo-text">
                    <strong>{move || title()}</strong>
                    <span class="muted">{move || desc()}</span>
                </span>
                <Icon name="chevron-right" />
            </button>
        }
    };
    let go = move |step: AddRepoStep| {
        Callback::new(move |()| {
            store.add_repo_dir.set(None);
            store.open_add_repo(step);
        })
    };
    let open_cb = Callback::new(move |()| {
        on_close.run(());
        open_folder(store);
    });
    let ssh_cb = Callback::new(move |()| {
        on_close.run(());
        store.home_section.set(HomeSection::Ssh);
        store.set_active(crate::store::Active::Projects);
    });
    view! {
        <Dialog
            title=Signal::derive(|| t("home.add_repository"))
            subtitle=Box::new(|| view! { <p class="muted">{move || t("home.add_subtitle")}</p> }.into_any())
            on_close=on_close
            width=560
        >
            <div class="add-repo-options">
                {option("t-open", "folder", Tone::Fetch, || t("projects.open"), || t("home.add_open_desc"), open_cb)}
                {option("t-clone", "download", Tone::Branch, || t("projects.clone"), || t("home.add_clone_desc"), go(AddRepoStep::Clone))}
                {option("t-create", "plus", Tone::Commit, || t("projects.create"), || t("home.add_create_desc"), go(AddRepoStep::Init))}
                {option("t-scan", "search", Tone::Pull, || t("projects.scan_folder_ellipsis"), || t("home.add_scan_desc"), go(AddRepoStep::Scan))}
                {option("t-ssh", "server", Tone::Stash, || t("ssh.add_option"), || t("ssh.add_option_desc"), ssh_cb)}
            </div>
            {move || {
                let list = closed_recents();
                (!list.is_empty())
                    .then(|| {
                        view! {
                            <div class="add-repo-recents">
                                <div class="add-repo-recents-head">{move || t("add_repo.recents")}</div>
                                {list
                                    .into_iter()
                                    .map(|repo| {
                                        let path = repo.path.clone();
                                        let when = relative_time(&repo.last_opened_at);
                                        view! {
                                            <button
                                                class="add-repo-recent"
                                                type="button"
                                                title=repo.path.clone()
                                                on:click=move |_| {
                                                    on_close.run(());
                                                    store.open_repo(&path);
                                                }
                                            >
                                                <Icon name="branch" tone=Tone::Branch />
                                                <span class="grow ellipsis">
                                                    <strong>
                                                        {if repo.name.is_empty() {
                                                            basename(&repo.path).to_string()
                                                        } else {
                                                            repo.name.clone()
                                                        }}
                                                    </strong>
                                                    <span class="muted mono add-repo-recent-path">" " {repo.path.clone()}</span>
                                                </span>
                                                <span class="muted add-repo-recent-when">{when}</span>
                                            </button>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                        }
                    })
            }}
        </Dialog>
    }
}
