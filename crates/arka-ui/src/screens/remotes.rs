//! F-08: filas de remotos configurados y sus acciones (editar, borrar, force push).

use arka_contract::{RemoteDto, VcRemotes};
use leptos::prelude::*;

use crate::components::ui::Callout;
use crate::icons::Icon;
use crate::screens::wizards::force_push::ForcePushWizard;
use crate::screens::wizards::remote::{RemoteAddWizard, RemoteDeleteWizard, RemoteEditWizard};
use crate::util::use_async;

#[component]
pub fn RemoteManager(
    repo: String,
    #[prop(into)] remotes: Signal<Option<Vec<RemoteDto>>>,
    add_open: RwSignal<bool>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let path = StoredValue::new(repo);
    let edit = RwSignal::new(None::<RemoteDto>);
    let delete = RwSignal::new(None::<RemoteDto>);
    let force_open = RwSignal::new(false);
    let force_remote = RwSignal::new(None::<String>);

    // La lista de `VcBranches` puede venir de un refresco; esta query mantiene
    // las URLs frescas tras añadir/renombrar/borrar sin recargar toda la barra.
    let remote_list = use_async(move || {
        let repo = path.get_value();
        async move { crate::ipc::call(VcRemotes { repo }).await }
    });
    let reload_lists = Callback::new(move |()| {
        remote_list.reload();
        on_changed.run(());
    });
    let rows = move || {
        let list = remote_list
            .data
            .get()
            .or_else(|| remotes.get())
            .unwrap_or_default();
        if list.is_empty() {
            return view! {
                <div class="side-empty">
                    "No hay remotos configurados. Añade uno con el botón +."
                </div>
            }
            .into_any();
        }
        list.into_iter()
            .map(|remote| {
                let r1 = remote.clone();
                let r2 = remote.clone();
                let r3 = remote.clone();
                let title = format!(
                    "fetch: {}\npush: {}",
                    remote.fetch_url, remote.push_url
                );
                view! {
                    <div class="side-item remote-config" role="listitem" title=title>
                        <span class="side-ico"><Icon name="cloud" /></span>
                        <span class="remote-main">
                            <span class="remote-name ellipsis">{remote.name.clone()}</span>
                            <span class="remote-url mono ellipsis">"fetch: " {remote.fetch_url.clone()}</span>
                            <span class="remote-url mono ellipsis">"push: " {remote.push_url.clone()}</span>
                        </span>
                        <span class="actions">
                            <button
                                class="btn ghost sm"
                                title="Force push con lease…"
                                aria-label=format!("Force push con lease en el remoto {}", remote.name)
                                on:click=move |_| {
                                    force_remote.set(Some(r1.name.clone()));
                                    force_open.set(true);
                                }
                            >
                                <Icon name="rocket" />
                            </button>
                            <button
                                class="btn ghost sm"
                                title="Editar remoto"
                                aria-label=format!("Editar el remoto {}", remote.name)
                                on:click=move |_| edit.set(Some(r2.clone()))
                            >
                                <Icon name="pencil" />
                            </button>
                            <button
                                class="btn ghost sm"
                                title="Borrar remoto"
                                aria-label=format!("Borrar el remoto {}", remote.name)
                                on:click=move |_| delete.set(Some(r3.clone()))
                            >
                                <Icon name="close" />
                            </button>
                        </span>
                    </div>
                }
            })
            .collect_view()
            .into_any()
    };

    view! {
        <div class="remote-manager" role="list" aria-label="Remotos configurados">
            {rows}
            {move || {
                edit.get().map(|remote| {
                    view! {
                        <RemoteEditWizard
                            repo=path.get_value()
                            remote=remote
                            on_close=move |()| edit.set(None)
                            on_done=reload_lists
                        />
                    }
                })
            }}
            {move || {
                delete.get().map(|remote| {
                    view! {
                        <RemoteDeleteWizard
                            repo=path.get_value()
                            remote=remote
                            on_close=move |()| delete.set(None)
                            on_done=reload_lists
                        />
                    }
                })
            }}
            <Show when=move || add_open.get()>
                <RemoteAddWizard
                    repo=path.get_value()
                    on_close=move |()| add_open.set(false)
                    on_done=reload_lists
                />
            </Show>
            <Show when=move || force_open.get()>
                {move || match force_remote.get() {
                    Some(remote) => view! {
                        <ForcePushWizard
                            repo=path.get_value()
                            remote=remote
                            on_close=move |()| force_open.set(false)
                            on_done=reload_lists
                        />
                    }
                        .into_any(),
                    None => view! {
                        <ForcePushWizard
                            repo=path.get_value()
                            on_close=move |()| force_open.set(false)
                            on_done=reload_lists
                        />
                    }
                        .into_any(),
                }}
            </Show>
            {move || {
                remote_list.error.get().map(|e| {
                    view! { <Callout kind="danger">{e.message}</Callout> }
                })
            }}
        </div>
    }
}
