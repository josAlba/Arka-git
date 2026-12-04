use arka_contract::{EnvironmentDto, GetSettings, OpenExternal, SystemEnvironment};
use leptos::prelude::*;

use crate::components::ui::Toasts;
use crate::format::basename;
use crate::icons::Icon;
use crate::ipc::call;
use crate::screens::projects::Projects;
use crate::screens::repo::RepoScreen;
use crate::screens::settings::Settings;
use crate::screens::wizards::ai_setup::AiSetupWizard;
use crate::store::{Active, Store};
use crate::util::{apply_platform, apply_theme, spawn};

#[component]
pub fn App() -> impl IntoView {
    let store = Store::new();
    provide_context(store);
    let env = RwSignal::new(None::<EnvironmentDto>);

    // Tema y plataforma en <html> al arrancar.
    spawn(async move {
        if let Ok(e) = call(SystemEnvironment).await {
            apply_platform(&e.platform);
            env.set(Some(e));
        }
        if let Ok(s) = call(GetSettings).await {
            apply_theme(&s.theme);
        }
    });

    let is_active = move |a: &Active| store.active.with(|x| x == a);

    view! {
        <div class="app">
            <div class="titlebar" role="tablist" aria-label="Pestañas" data-tauri-drag-region>
                <button
                    class=move || if is_active(&Active::Projects) { "tab active" } else { "tab " }
                    on:click=move |_| store.set_active(Active::Projects)
                    role="tab"
                    aria-selected=move || if is_active(&Active::Projects) { "true" } else { "false" }
                >
                    <span class="icon folder">
                        <Icon name="folder" />
                        Proyectos
                    </span>
                </button>
                <For
                    each=move || store.open_repos.get()
                    key=String::clone
                    children=move |p| {
                        let me = Active::Repo(p.clone());
                        let me2 = me.clone();
                        let (p1, p2) = (p.clone(), p.clone());
                        view! {
                            <div
                                class=move || if is_active(&me) { "tab active" } else { "tab " }
                                role="tab"
                                aria-selected=move || if is_active(&me2) { "true" } else { "false" }
                                on:click=move |_| store.set_active(Active::Repo(p1.clone()))
                                title=p.clone()
                            >
                                <span class="ellipsis">
                                    <Icon name="menu" /> {basename(&p).to_string()}
                                </span>
                                <button
                                    class="close"
                                    aria-label="Cerrar pestaña"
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
                <div class="grow" data-tauri-drag-region></div>
                <button
                    class=move || if is_active(&Active::Settings) { "tab active" } else { "tab " }
                    on:click=move |_| store.set_active(Active::Settings)
                    aria-label="Ajustes"
                    title="Ajustes"
                >
                    <span class="icon gear">
                        <Icon name="gear" />
                    </span>
                </button>
            </div>
            <main style="min-height: 0; overflow: hidden">
                {move || match store.active.get() {
                    Active::Projects => view! { <Projects /> }.into_any(),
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
                            None => "git no encontrado".to_string(),
                        })
                    }}
                </span>
                {move || env.with(|e| e.as_ref().and_then(|e| e.gh_version.clone())).map(|v| view! { <span>"gh " {v}</span> })}
                <span class="grow"></span>
                <span>"Arka Git " {move || env.with(|e| e.as_ref().map(|e| e.app_version.clone()).unwrap_or_default())}</span>
            </footer>
            {move || {
                env.with(|e| e.as_ref().is_some_and(|e| e.git_version.is_none()))
                    .then(|| {
                        view! {
                            <div class="overlay">
                                <div class="dialog">
                                    <header>
                                        <h2>"Arka necesita git"</h2>
                                    </header>
                                    <div class="body">
                                        <p>"No se ha encontrado el programa " <code>"git"</code> " en tu sistema."</p>
                                        <button
                                            class="btn primary"
                                            on:click=move |_| {
                                                spawn(async {
                                                    let _ = call(OpenExternal { url: "https://git-scm.com/downloads".into() }).await;
                                                });
                                            }
                                        >
                                            "Descargar git"
                                        </button>
                                        <button class="btn" on:click=move |_| store.set_active(Active::Settings)>
                                            "Indicar la ruta en Ajustes"
                                        </button>
                                    </div>
                                </div>
                            </div>
                        }
                    })
            }}
            {move || store.ai_wizard_open.get().then(|| view! { <AiSetupWizard on_close=move |()| store.set_ai_wizard(false) /> })}
            <Toasts />
        </div>
    }
}
