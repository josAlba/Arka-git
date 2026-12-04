use arka_contract::{
    OpenRepository, PickDirectory, ProjectSnapshotDto, RecentRepositoryDto, RemoveRecent,
    ToggleFavorite, WorkspaceRecents, WorkspaceSnapshot,
};
use leptos::prelude::*;

use super::wizards::{clone::CloneWizard, init::InitWizard};
use crate::components::heatmap::MiniHeat;
use crate::components::ui::Empty;
use crate::format::parent_dir;
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::{Store, ToastKind};
use crate::util::{relative_time, spawn, use_async};

#[component]
fn ProjectCard(repo: RecentRepositoryDto, #[prop(into)] on_changed: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let snap = RwSignal::new(None::<ProjectSnapshotDto>);
    {
        let path = repo.path.clone();
        spawn(async move {
            if let Ok(s) = call(WorkspaceSnapshot { path }).await {
                snap.try_set(Some(s));
            }
        });
    }
    let missing = move || snap.with(|s| s.as_ref().is_some_and(|s| !s.exists));
    let path = StoredValue::new(repo.path.clone());
    let open = move || {
        if !missing() {
            store.open_repo(&path.get_value());
        }
    };
    let favorite = repo.favorite;
    view! {
        <div
            class="card"
            on:click=move |_| open()
            role="button"
            tabindex="0"
            on:keydown=move |e| {
                if e.key() == "Enter" {
                    store.open_repo(&path.get_value());
                }
            }
        >
            <div class="row">
                <h3 class="grow ellipsis">{repo.name.clone()}</h3>
                <button
                    class="btn ghost sm"
                    title=if favorite { "Quitar de favoritos" } else { "Marcar como favorito" }
                    on:click=move |e| {
                        e.stop_propagation();
                        let path = path.get_value();
                        spawn(async move {
                            let _ = call(ToggleFavorite { path }).await;
                            on_changed.run(());
                        });
                    }
                >
                    <span class=if favorite { "icon star on" } else { "icon star" }>
                        <Icon name="star" />
                    </span>
                </button>
                <button
                    class="btn ghost sm"
                    title="Quitar de la lista (no borra nada del disco)"
                    on:click=move |e| {
                        e.stop_propagation();
                        let path = path.get_value();
                        spawn(async move {
                            let _ = call(RemoveRecent { path }).await;
                            on_changed.run(());
                        });
                    }
                >
                    <Icon name="close" />
                </button>
            </div>
            <div class="path ellipsis mono" title=repo.path.clone()>
                {repo.path.clone()}
            </div>
            {move || {
                if missing() {
                    return view! { <div class="callout warn">" No encontrado en el disco"</div> }.into_any();
                }
                let s = snap.get();
                let badges = s
                    .as_ref()
                    .map(|s| {
                        view! {
                            {(s.dirty_count > 0)
                                .then(|| view! { <span class="badge down">"● " {s.dirty_count} " cambios"</span> })}
                            {(s.ahead > 0)
                                .then(|| view! { <span class="badge up" title="Commits sin subir">"↑" {s.ahead}</span> })}
                            {(s.behind > 0)
                                .then(|| {
                                    view! { <span class="badge down" title="Commits por bajar">"↓" {s.behind}</span> }
                                })}
                            {(s.upstream.is_none() && s.branch.is_some())
                                .then(|| {
                                    view! {
                                        <span class="badge" title="La rama no está publicada">
                                            " solo local"
                                        </span>
                                    }
                                })}
                        }
                    });
                let branch = s.as_ref().and_then(|s| s.branch.clone()).unwrap_or_else(|| "…".into());
                let last = s
                    .as_ref()
                    .and_then(|s| s.last_commit.as_ref())
                    .map_or_else(|| "Sin commits todavía".to_string(), |c| format!("{} · {}", c.summary, relative_time(&c.date)));
                let heat = s.map(|s| view! { <MiniHeat days=s.recent_activity /> });
                view! {
                    <div class="row" style="flex-wrap: wrap">
                        <span class="badge"><Icon name="branch" /> " " {branch}</span>
                        {badges}
                    </div>
                    <div class="muted ellipsis" style="font-size: 12px">
                        {last}
                    </div>
                    {heat}
                }
                    .into_any()
            }}
        </div>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WizardKind {
    Init,
    Clone,
}

/// F-19.1 Vista de proyectos + F-01 abrir/crear/clonar.
#[component]
pub fn Projects() -> impl IntoView {
    let store = Store::get();
    let recents = use_async(|| call(WorkspaceRecents));
    let wizard = RwSignal::new(None::<WizardKind>);
    let init_dir = RwSignal::new(None::<String>);
    let filter = RwSignal::new(String::new());

    let open = move |_| {
        spawn(async move {
            let Ok(Some(dir)) = call(PickDirectory {
                title: Some("Abrir repositorio".into()),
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
                        "Esa carpeta no es un repositorio git",
                        Some("Te ayudo a inicializarla.".into()),
                    );
                    init_dir.set(Some(parent_dir(&dir)));
                    wizard.set(Some(WizardKind::Init));
                }
                Err(e) => store.report(&e, "No se pudo abrir"),
            }
        });
    };

    let list = move || {
        let f = filter.get().to_lowercase();
        recents.data.with(|r| {
            r.as_deref()
                .unwrap_or_default()
                .iter()
                .filter(|r| {
                    f.is_empty() || format!("{} {}", r.name, r.path).to_lowercase().contains(&f)
                })
                .cloned()
                .collect::<Vec<_>>()
        })
    };
    let reload = Callback::new(move |()| recents.reload());
    let close_wizard = Callback::new(move |()| {
        wizard.set(None);
        recents.reload();
    });

    view! {
        <div class="projects">
            <h1>"Proyectos"</h1>
            <div class="hero-actions">
                <button class="hero-action" on:click=open>
                    <span class="icon folder">
                        <Icon name="folder" />
                    </span>
                    <span>
                        <strong>"Abrir repositorio"</strong>
                        <div class="muted">"Una carpeta que ya usa git"</div>
                    </span>
                </button>
                <button class="hero-action" on:click=move |_| wizard.set(Some(WizardKind::Clone))>
                    <span class="icon download">
                        <Icon name="download" />
                    </span>
                    <span>
                        <strong>"Clonar"</strong>
                        <div class="muted">"Desde GitHub, GitLab o cualquier URL"</div>
                    </span>
                </button>
                <button
                    class="hero-action"
                    on:click=move |_| {
                        init_dir.set(None);
                        wizard.set(Some(WizardKind::Init));
                    }
                >
                    <span class="icon sparkle">
                        <Icon name="sparkle" />
                    </span>
                    <span>
                        <strong>"Crear nuevo"</strong>
                        <div class="muted">"Inicializa un repositorio paso a paso"</div>
                    </span>
                </button>
            </div>
            <div class="row" style="margin-bottom: 12px">
                <h3 style="margin: 0" class="grow">
                    "Recientes"
                </h3>
                <input
                    class="input"
                    style="width: 260px"
                    placeholder="Buscar proyecto…"
                    prop:value=move || filter.get()
                    on:input=move |e| filter.set(event_target_value(&e))
                />
            </div>
            {move || {
                let empty = list().is_empty();
                let any = recents.data.with(|r| r.as_ref().is_some_and(|r| !r.is_empty()));
                empty
                    .then(|| {
                        view! {
                            <Empty icon="folder" title=if any { "Ningún proyecto coincide" } else { "Aún no hay proyectos" }>
                                <span>"Abre, clona o crea un repositorio para empezar."</span>
                            </Empty>
                        }
                    })
            }}
            <Show when=move || !list().is_empty()>
                <div class="cards">
                    <For
                        each=list
                        key=|r| (r.path.clone(), r.favorite, r.name.clone())
                        children=move |r| view! { <ProjectCard repo=r on_changed=reload /> }
                    />
                </div>
            </Show>
            {move || match wizard.get() {
                Some(WizardKind::Init) => {
                    view! { <InitWizard initial_dir=init_dir.get_untracked().unwrap_or_default() on_close=close_wizard /> }.into_any()
                }
                Some(WizardKind::Clone) => view! { <CloneWizard on_close=close_wizard /> }.into_any(),
                None => ().into_any(),
            }}
        </div>
    }
}
