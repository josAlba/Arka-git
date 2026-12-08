//! F-24.2: explorador de carpetas de una máquina remota (por SSH) para elegir una ruta.

use arka_contract::SshListDirectory;
use leptos::prelude::*;

use crate::a11y::unique_id;
use crate::components::ui::{Callout, Dialog};
use crate::i18n::t;
use crate::icons::Icon;
use crate::ipc::call;
use crate::ssh::breadcrumbs;
use crate::util::use_async;

#[component]
pub fn RemoteExplorer(
    connection_id: String,
    /// Carpeta inicial (`~` por defecto).
    #[prop(optional)]
    initial: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_pick: Callback<String>,
) -> impl IntoView {
    let conn = StoredValue::new(connection_id);
    let start = initial
        .filter(|p| !p.trim().is_empty())
        .unwrap_or_else(|| "~".to_string());
    let path = RwSignal::new(start.clone());
    let draft = RwSignal::new(start);
    let show_hidden = RwSignal::new(false);
    let path_id = StoredValue::new(unique_id("remote-path"));
    let listing = use_async(move || {
        let p = path.get();
        call(SshListDirectory {
            connection_id: conn.get_value(),
            path: p,
        })
    });
    // La ruta resuelta (`pwd` remoto) sustituye a `~` y a lo escrito a mano.
    Effect::new(move |_| {
        if let Some(d) = listing.data.get() {
            draft.set(d.path);
        }
    });
    let current = move || {
        listing
            .data
            .get()
            .map(|d| d.path)
            .unwrap_or_else(|| path.get())
    };
    let go = move |p: String| {
        if path.get_untracked() == p {
            listing.reload();
        } else {
            path.set(p);
        }
    };

    let entries = move || {
        if listing.loading.get() && listing.data.with(Option::is_none) {
            return view! {
                <div class="clone-repo-empty"><span class="spinner"></span></div>
            }
            .into_any();
        }
        let Some(dir) = listing.data.get() else {
            return ().into_any();
        };
        let hidden = show_hidden.get();
        let items: Vec<_> = dir
            .entries
            .into_iter()
            .filter(|e| hidden || !e.hidden)
            .collect();
        if items.is_empty() {
            return view! { <p class="muted clone-repo-empty">{move || t("ssh.explorer_empty")}</p> }
                .into_any();
        }
        items
            .into_iter()
            .map(|e| {
                let target = e.path.clone();
                view! {
                    <button
                        class="remote-entry"
                        title=e.path.clone()
                        on:click=move |_| go(target.clone())
                    >
                        <span class="icon"><Icon name="folder" /></span>
                        <span class="grow ellipsis">{e.name.clone()}</span>
                        {e.is_repository.then(|| view! {
                            <span class="badge remote-git">{move || t("ssh.explorer_git")}</span>
                        })}
                        <Icon name="chevron-right" />
                    </button>
                }
            })
            .collect_view()
            .into_any()
    };

    view! {
        <Dialog
            title=Signal::derive(|| t("ssh.explorer_title"))
            on_close=on_close
            width=620
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <div class="grow"></div>
                    <button
                        class="btn primary remote-pick"
                        disabled=move || listing.data.with(Option::is_none) || listing.loading.get()
                        on:click=move |_| {
                            on_pick.run(current());
                            on_close.run(());
                        }
                    >
                        {move || t("ssh.explorer_pick")}
                    </button>
                }
                    .into_any()
            })
        >
            <form
                class="row remote-path"
                on:submit=move |e| {
                    e.prevent_default();
                    go(draft.get_untracked().trim().to_string());
                }
            >
                <button
                    type="button"
                    class="btn ghost sm"
                    title=move || t("ssh.explorer_up")
                    aria-label=move || t("ssh.explorer_up")
                    disabled=move || listing.data.with(|d| d.as_ref().and_then(|d| d.parent.as_ref()).is_none())
                    on:click=move |_| {
                        if let Some(parent) = listing.data.with_untracked(|d| d.as_ref().and_then(|d| d.parent.clone())) {
                            go(parent);
                        }
                    }
                >
                    <Icon name="arrow-up" />
                </button>
                <input
                    id=path_id.get_value()
                    class="input mono grow"
                    aria-label=move || t("ssh.explorer_path")
                    prop:value=move || draft.get()
                    on:input=move |e| draft.set(event_target_value(&e))
                    spellcheck="false"
                />
                <button type="submit" class="btn sm">{move || t("ssh.explorer_go")}</button>
                <button
                    type="button"
                    class="btn ghost sm"
                    title=move || t("common.refresh")
                    aria-label=move || t("common.refresh")
                    on:click=move |_| listing.reload()
                >
                    <Icon name="refresh" />
                </button>
            </form>
            <nav class="remote-crumbs" aria-label=move || t("ssh.explorer_crumbs")>
                {move || {
                    breadcrumbs(&current())
                        .into_iter()
                        .map(|(label, target)| {
                            view! {
                                <button class="btn ghost sm" on:click=move |_| go(target.clone())>
                                    {label}
                                </button>
                            }
                        })
                        .collect_view()
                }}
                <span class="grow"></span>
                <label class="toggle">
                    <input
                        type="checkbox"
                        prop:checked=move || show_hidden.get()
                        on:change=move |e| show_hidden.set(event_target_checked(&e))
                    />
                    " " {move || t("ssh.explorer_hidden")}
                </label>
            </nav>
            {move || listing.error.get().map(|e| view! { <Callout kind="danger">{e.message}</Callout> })}
            <div class="remote-entries" aria-busy=move || listing.loading.get().to_string()>
                {entries}
            </div>
        </Dialog>
    }
}
