//! F-08: filas de remotos configurados y sus acciones (editar, borrar, force push).

use arka_contract::{RemoteDto, VcRemotes};
use leptos::prelude::*;

use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::screens::wizards::force_push::ForcePushWizard;
use crate::screens::wizards::remote::{RemoteAddWizard, RemoteDeleteWizard, RemoteEditWizard};
use crate::util::use_async;

#[component]
pub fn RemoteManager(
    repo: String,
    #[prop(into)] remotes: Signal<Option<Vec<RemoteDto>>>,
    add_open: RwSignal<bool>,
    git_missing: Memo<bool>,
    /// #281: ramas de cada remoto, que se pintan bajo su fila (así el nombre del remoto
    /// aparece una sola vez en la barra lateral).
    #[prop(optional)]
    branches_of: Option<Callback<String, AnyView>>,
    /// #384: con la búsqueda de la barra lateral, solo se muestran los remotos con ramas que
    /// coinciden (`None` = todos).
    #[prop(optional, into)]
    shows: Option<Signal<Option<Vec<String>>>>,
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
    let add_remotes = Signal::derive(move || {
        remote_list
            .data
            .get()
            .or_else(|| remotes.get())
            .unwrap_or_default()
    });
    let edit_existing = Callback::new(move |remote: RemoteDto| edit.set(Some(remote)));
    let rows = move || {
        let list = remote_list
            .data
            .get()
            .or_else(|| remotes.get())
            .unwrap_or_default();
        if list.is_empty() && (remote_list.loading.get() || remote_list.error.with(Option::is_some))
        {
            return ().into_any();
        }
        if list.is_empty() {
            return view! {
                <div class="side-empty">
                    {move || t("remotes.empty")}
                </div>
            }
            .into_any();
        }
        let shown = shows.and_then(|s| s.get());
        list.into_iter()
            .filter(|remote| shown.as_ref().is_none_or(|names| names.contains(&remote.name)))
            .map(|remote| {
                let r1 = remote.clone();
                let r2 = remote.clone();
                let r3 = remote.clone();
                let name_force = remote.name.clone();
                let name_edit = remote.name.clone();
                let name_delete = remote.name.clone();
                let name_branches = remote.name.clone();
                let title = format!(
                    "fetch: {}\npush: {}",
                    remote.fetch_url, remote.push_url
                );
                view! {
                    <div class="remote-group" role="listitem">
                        <div class="side-item remote-config" title=title>
                            <span class="side-ico"><Icon name="cloud" /></span>
                            <span class="remote-main">
                                <span class="remote-name ellipsis">{remote.name.clone()}</span>
                                <span class="remote-url mono ellipsis">"fetch: " {remote.fetch_url.clone()}</span>
                                <span class="remote-url mono ellipsis">"push: " {remote.push_url.clone()}</span>
                            </span>
                            <span class="actions">
                                <button
                                    class="btn ghost sm"
                                    title=move || t("remotes.force_push")
                                    aria-label=move || tf("remotes.force_push_aria", &[("name", name_force.clone())])
                                    on:click=move |_| {
                                        force_remote.set(Some(r1.name.clone()));
                                        force_open.set(true);
                                    }
                                >
                                    <Icon name="rocket" />
                                </button>
                                <button
                                    class="btn ghost sm"
                                    title=move || t("remotes.edit")
                                    aria-label=move || tf("remotes.edit_aria", &[("name", name_edit.clone())])
                                    on:click=move |_| edit.set(Some(r2.clone()))
                                >
                                    <Icon name="pencil" />
                                </button>
                                <button
                                    class="btn ghost sm"
                                    title=move || t("remotes.delete")
                                    aria-label=move || tf("remotes.delete_aria", &[("name", name_delete.clone())])
                                    on:click=move |_| delete.set(Some(r3.clone()))
                                >
                                    <Icon name="close" />
                                </button>
                            </span>
                        </div>
                        {move || branches_of.map(|f| f.run(name_branches.clone()))}
                    </div>
                }
            })
            .collect_view()
            .into_any()
    };

    view! {
        <div class="remote-manager" role="list" aria-label=move || t("remotes.configured_aria")>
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
                    remotes=add_remotes
                    on_edit=edit_existing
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
                remote_list.error.get().filter(|e| e.code != "git.not-installed" || !git_missing.get()).map(|e| {
                    view! { <div class="side-error" role="alert"><Icon name="warn" /> {e.message}</div> }
                })
            }}
        </div>
    }
}
