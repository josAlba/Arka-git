//! F-43: Ajustes → Software de terceros. Qué herramientas externas hay, su versión y cómo
//! instalar las que faltan (botón «Instalar» solo para métodos automáticos, tras confirmar).

use arka_contract::{
    InstallMethodDto, InstallThirdPartyTool, OpenExternal, ThirdPartyToolDto, ThirdPartyTools,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Dialog, Empty, ErrorState, ViewHeader};
use crate::dialog_kind::DialogKind;
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::{Store, ToastKind};
use crate::third_party_view::{missing, shows_install, status_tone, tool_slug};
use crate::util::{copy_to_clipboard, spawn, use_async};

/// Instalación pendiente de confirmar.
#[derive(Clone)]
struct PendingInstall {
    tool: ThirdPartyToolDto,
    method: InstallMethodDto,
}

#[component]
pub fn ThirdPartySection() -> impl IntoView {
    let tools = use_async(|| call(ThirdPartyTools));
    let pending = RwSignal::new(None::<PendingInstall>);

    let summary = move || {
        tools.data.with(|list| {
            list.as_ref().map(|list| {
                let n = missing(list);
                if n == 0 {
                    view! { <span class="health-pill ok">{move || t("third_party.all_installed")}</span> }
                        .into_any()
                } else {
                    view! {
                        <span class="health-pill warn">
                            {move || tf("third_party.missing", &[("n", n.to_string())])}
                        </span>
                    }
                    .into_any()
                }
            })
        })
    };

    view! {
        <div class="col third-party" style="gap: 18px">
            <ViewHeader
                icon="package" title=move || t("settings.third_party")
                description=Signal::derive(move || Some(t("third_party.intro")))
                status=ViewFn::from(summary)
            >
                <button
                    class="btn ghost sm third-party-refresh"
                    type="button"
                    aria-label=move || t("common.refresh")
                    title=move || t("common.refresh")
                    on:click=move |_| tools.reload()
                >
                    <Icon name="refresh" />
                </button>
            </ViewHeader>
            {move || {
                if let Some(error) = tools.error.get() {
                    return view! {
                        <ErrorState
                            title=move || t("third_party.failed")
                            error=error
                            on_retry=move |()| tools.reload()
                        />
                    }
                    .into_any();
                }
                match tools.data.get() {
                    None => view! { <Empty title=move || t("third_party.loading") /> }.into_any(),
                    Some(list) => list
                        .into_iter()
                        .map(|tool| view! { <ToolCard tool=tool pending=pending /> })
                        .collect_view()
                        .into_any(),
                }
            }}
            {move || {
                pending
                    .get()
                    .map(|p| {
                        view! {
                            <InstallDialog
                                pending=p
                                on_close=move |()| pending.set(None)
                                on_done=move |()| {
                                    pending.set(None);
                                    tools.reload();
                                }
                            />
                        }
                    })
            }}
        </div>
    }
}

#[component]
fn ToolCard(tool: ThirdPartyToolDto, pending: RwSignal<Option<PendingInstall>>) -> impl IntoView {
    let store = Store::get();
    let slug = tool_slug(tool.id);
    let tone = status_tone(&tool);
    let title_id = format!("third-party-{slug}-title");
    let docs = tool.docs_url.clone();
    let open_docs = move |_| {
        let url = docs.clone();
        spawn(async move {
            let _ = call(OpenExternal { url }).await;
        });
    };
    let status = if tool.installed {
        match &tool.version {
            Some(v) => tf("third_party.installed_version", &[("version", v.clone())]),
            None => t("third_party.installed"),
        }
    } else {
        t("third_party.not_installed")
    };
    let methods = shows_install(&tool).then(|| {
        let tool_for_rows = tool.clone();
        view! {
            <div class="third-party-install">
                <h4>{move || t("third_party.how_to_install")}</h4>
                <ul class="third-party-methods">
                    {tool_for_rows
                        .install_methods
                        .clone()
                        .into_iter()
                        .map(|method| {
                            let command = method.command.clone();
                            let automatic = method.automatic;
                            let request = PendingInstall {
                                tool: tool_for_rows.clone(),
                                method: method.clone(),
                            };
                            view! {
                                <li class=format!("third-party-method {}", method.id)>
                                    <div class="row third-party-method-head">
                                        <strong>{method.label.clone()}</strong>
                                        {(!automatic)
                                            .then(|| view! { <span class="badge">{move || t("third_party.manual")}</span> })}
                                    </div>
                                    <div class="row third-party-method-cmd">
                                        <CommandPreview>{method.command.clone()}</CommandPreview>
                                        <button
                                            class="btn ghost sm third-party-copy"
                                            type="button"
                                            aria-label=move || t("third_party.copy")
                                            title=move || t("third_party.copy")
                                            on:click=move |_| {
                                                copy_to_clipboard(&command);
                                                store.toast(ToastKind::Success, t("third_party.copied"), None);
                                            }
                                        >
                                            <Icon name="copy" />
                                        </button>
                                        {automatic
                                            .then(|| {
                                                view! {
                                                    <button
                                                        class="btn primary sm third-party-install-btn"
                                                        type="button"
                                                        on:click=move |_| pending.set(Some(request.clone()))
                                                    >
                                                        <Icon name="download" />
                                                        {move || t("third_party.install")}
                                                    </button>
                                                }
                                            })}
                                    </div>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            </div>
        }
    });
    let labelled_by = title_id.clone();
    let path = tool.path.clone().map(|p| {
        let title = p.clone();
        view! { <p class="mono muted third-party-path" title=title>{p}</p> }
    });
    view! {
        <section class=format!("settings-card third-party-card {slug}") aria-labelledby=labelled_by>
            <div class="row third-party-card-head">
                <div class="grow">
                    <h3 id=title_id>
                        {tool.name.clone()}
                        " "
                        <span class="badge">
                            {move || if tool.required { t("third_party.required") } else { t("third_party.optional") }}
                        </span>
                    </h3>
                    <p class="muted">{tool.purpose.clone()}</p>
                </div>
                <span class=format!("health-pill {tone} third-party-status")>
                    <Icon name=if tool.installed { "check" } else { "warn" } />
                    {status}
                </span>
            </div>
            {path}
            {methods}
            <div class="row third-party-links">
                <button class="btn ghost sm third-party-docs" type="button" on:click=open_docs>
                    <Icon name="external" />
                    {move || t("third_party.docs")}
                </button>
            </div>
        </section>
    }
}

#[component]
fn InstallDialog(
    pending: PendingInstall,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    // El contexto no existe dentro del `spawn` tras un `await`: el store se toma aquí.
    let store = Store::get();
    let running = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let name = pending.tool.name.clone();
    let request = InstallThirdPartyTool {
        tool: pending.tool.id,
        method: pending.method.id.clone(),
    };
    let toast_name = name.clone();
    let install = move |_| {
        running.set(true);
        error.set(None);
        let request = request.clone();
        let toast_name = toast_name.clone();
        spawn(async move {
            match call(request).await {
                Ok(()) => {
                    store.toast(
                        ToastKind::Success,
                        tf("third_party.install_done", &[("name", toast_name)]),
                        None,
                    );
                    // Al cerrar se desmonta el diálogo: sus señales dejan de existir.
                    on_done.try_run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                    running.try_set(false);
                }
            }
        });
    };
    let title = tf("third_party.install_title", &[("name", name)]);
    view! {
        <Dialog
            title=title
            on_close=move |()| {
                if !running.get_untracked() {
                    on_close.run(());
                }
            }
            kind=DialogKind::Confirm
            icon="download"
            width=560
            footer=Box::new(move || {
                view! {
                    <button class="btn" type="button" disabled=move || running.get() on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn primary third-party-confirm" type="button" disabled=move || running.get() on:click=install.clone()>
                        {move || if running.get() { t("third_party.installing") } else { t("third_party.install") }}
                    </button>
                }
                .into_any()
            })
        >
            <p>{move || t("third_party.install_confirm")}</p>
            <CommandPreview>{pending.method.command.clone()}</CommandPreview>
            {move || {
                error
                    .get()
                    .map(|message| {
                        view! {
                            <Callout kind="danger">
                                <strong>{move || t("third_party.install_failed")}</strong>
                                <pre class="mono third-party-error">{message}</pre>
                            </Callout>
                        }
                    })
            }}
        </Dialog>
    }
}
