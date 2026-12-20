//! F-23.1: Ajustes → Integraciones. Cuentas de GitHub, GitLab y Bitbucket con token en el llavero.

use arka_contract::{
    ConnectForge, DisconnectForge, ForgeAccountDto, ForgeAccounts, ForgeKind, GhStatus,
    OpenExternal,
};
use leptos::prelude::*;

use crate::a11y::unique_id;
use crate::components::ui::{Avatar, Callout, Dialog, Field, ViewHeader};
use crate::forges::{
    account_label, allows_custom_host, default_host, kind_label, kind_slug, needs_auth_user,
    token_url,
};
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::{spawn, use_async};

const KINDS: [ForgeKind; 3] = [ForgeKind::Github, ForgeKind::Gitlab, ForgeKind::Bitbucket];

/// Logotipo simplificado de la forja (decorativo).
#[component]
pub(crate) fn ForgeLogo(kind: ForgeKind) -> impl IntoView {
    let path = match kind {
        ForgeKind::Github => {
            "M12 2a10 10 0 0 0-3.2 19.5c.5.1.7-.2.7-.5v-1.7c-2.8.6-3.4-1.3-3.4-1.3-.5-1.2-1.1-1.5-1.1-1.5-.9-.6.1-.6.1-.6 1 .1 1.5 1 1.5 1 .9 1.5 2.3 1.1 2.9.8.1-.6.3-1.1.6-1.3-2.2-.3-4.6-1.1-4.6-5 0-1.1.4-2 1-2.7-.1-.3-.4-1.3.1-2.7 0 0 .8-.3 2.8 1a9.6 9.6 0 0 1 5 0c1.9-1.3 2.8-1 2.8-1 .5 1.4.2 2.4.1 2.7.6.7 1 1.6 1 2.7 0 3.9-2.4 4.7-4.6 5 .4.3.7.9.7 1.9V21c0 .3.2.6.7.5A10 10 0 0 0 12 2Z"
        }
        ForgeKind::Gitlab => "M12 21 3.5 14.6 5.6 3.5l2.6 7.6h7.6l2.6-7.6 2.1 11.1Z",
        ForgeKind::Bitbucket => {
            "M3.2 3.5a.7.7 0 0 0-.7.8l2.7 16.3c.1.4.4.7.8.7h12.2a.6.6 0 0 0 .6-.5l2.7-16.5a.7.7 0 0 0-.7-.8Zm11 11.6h-4.4l-1.1-6h6.6Z"
        }
    };
    view! {
        <span class=format!("forge-logo {}", kind_slug(kind)) aria-hidden="true">
            <svg viewBox="0 0 24 24" width="18" height="18">
                <path d=path fill="currentColor" />
            </svg>
        </span>
    }
}

fn kind_hint(kind: ForgeKind) -> String {
    match kind {
        ForgeKind::Github => t("integrations.github_hint"),
        ForgeKind::Gitlab => t("integrations.gitlab_hint"),
        ForgeKind::Bitbucket => t("integrations.bitbucket_hint"),
    }
}

#[component]
pub(crate) fn IntegrationsSection() -> impl IntoView {
    let accounts = use_async(|| call(ForgeAccounts));
    let gh = use_async(|| call(GhStatus));
    let connecting = RwSignal::new(None::<ForgeKind>);
    let removing = RwSignal::new(None::<ForgeAccountDto>);

    let gh_row = move || {
        let s = gh.data.get();
        let (state, text) = match &s {
            None => ("", t("github.checking")),
            Some(s) if s.authenticated => (
                "ok",
                tf(
                    "integrations.gh_ready",
                    &[("user", s.user.clone().unwrap_or_default())],
                ),
            ),
            Some(s) if s.installed => ("warn", t("integrations.gh_login")),
            Some(_) => ("warn", t("integrations.gh_missing")),
        };
        view! {
            <div class="integration-gh">
                <span class="icon"><Icon name="terminal" /></span>
                <div class="grow">
                    <strong>"GitHub CLI (gh)"</strong>
                    <div class="muted">{move || t("integrations.gh_hint")}</div>
                </div>
                <span class=format!("integration-state {state}")>{text}</span>
            </div>
        }
    };

    let cards = move || {
        let list = accounts.data.get().unwrap_or_default();
        KINDS
            .into_iter()
            .map(|kind| {
                let count = list.iter().filter(|a| a.kind == kind).count();
                view! {
                    <div class=format!("forge-card {}", kind_slug(kind))>
                        <div class="row">
                            <ForgeLogo kind=kind />
                            <strong class="grow">{kind_label(kind)}</strong>
                            {(count > 0).then(|| view! {
                                <span class="badge up">{tf("integrations.connected_n", &[("n", count.to_string())])}</span>
                            })}
                        </div>
                        <p class="muted">{kind_hint(kind)}</p>
                        <button
                            class="btn"
                            aria-label=tf("integrations.connect_aria", &[("forge", kind_label(kind).into())])
                            on:click=move |_| connecting.set(Some(kind))
                        >
                            <Icon name="plug" />
                            {move || format!(" {}", t("integrations.connect"))}
                        </button>
                    </div>
                }
            })
            .collect_view()
    };

    let list = move || {
        let list = accounts.data.get().unwrap_or_default();
        if list.is_empty() {
            return view! { <p class="muted integrations-empty">{move || t("integrations.none")}</p> }.into_any();
        }
        list.into_iter()
            .map(|a| {
                let label = account_label(&a);
                let display = a.name.clone().unwrap_or_else(|| a.login.clone());
                let aria = tf("integrations.disconnect_aria", &[("account", label.clone())]);
                let kind = a.kind;
                let acc = StoredValue::new(a);
                view! {
                    <div class="forge-account">
                        <Avatar name=display.clone() size=32 />
                        <div class="grow">
                            <strong>{display}</strong>
                            <div class="muted mono">{label}</div>
                        </div>
                        <span class=format!("forge-chip {}", kind_slug(kind))>
                            <ForgeLogo kind=kind />
                            {kind_label(kind)}
                        </span>
                        <button class="btn ghost" aria-label=aria on:click=move |_| removing.set(Some(acc.get_value()))>
                            {move || t("integrations.disconnect")}
                        </button>
                    </div>
                }
            })
            .collect_view()
            .into_any()
    };

    view! {
        <div class="col integrations" style="gap: 18px">
            <ViewHeader
                icon="plug" title=move || t("settings.integrations")
                description=Signal::derive(move || Some(t("integrations.intro")))
            />
            {gh_row}
            <div class="forge-grid">{cards}</div>
            <h3>{move || t("integrations.accounts")}</h3>
            <div class="col forge-accounts">{list}</div>
            <Callout>
                <Icon name="lock" />
                {move || format!(" {}", t("integrations.security"))}
            </Callout>
        </div>
        {move || connecting.get().map(|kind| view! {
            <ConnectForgeDialog
                kind=kind
                on_close=move |()| connecting.set(None)
                on_connected=move |()| accounts.reload()
            />
        })}
        {move || removing.get().map(|account| view! {
            <DisconnectDialog
                account=account
                on_close=move |()| removing.set(None)
                on_done=move |()| accounts.reload()
            />
        })}
    }
}

#[component]
fn ConnectForgeDialog(
    kind: ForgeKind,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_connected: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let host = RwSignal::new(String::new());
    let user = RwSignal::new(String::new());
    let token = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let host_id = unique_id("forge-host");
    let user_id = unique_id("forge-user");
    let token_id = unique_id("forge-token");
    let can = move || {
        !busy.get()
            && !token.get().trim().is_empty()
            && (!needs_auth_user(kind) || user.get().contains('@'))
    };
    let submit = move || {
        if !can() {
            return;
        }
        busy.set(true);
        error.set(None);
        let msg = ConnectForge {
            kind,
            host: Some(host.get_untracked()).filter(|h| !h.trim().is_empty()),
            auth_user: Some(user.get_untracked()).filter(|u| !u.trim().is_empty()),
            token: token.get_untracked().trim().to_string(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(a) => {
                    token.try_set(String::new());
                    store.success(
                        tf(
                            "integrations.connected",
                            &[("forge", kind_label(kind).into())],
                        ),
                        Some(account_label(&a)),
                    );
                    on_connected.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    busy.try_set(false);
                    error.try_set(Some(e.message));
                }
            }
        });
    };
    let open_token_page = move |_| {
        let url = token_url(kind, &host.get_untracked());
        spawn(async move {
            let _ = call(OpenExternal { url }).await;
        });
    };
    view! {
        <Dialog
            title=move || tf("integrations.connect_title", &[("forge", kind_label(kind).into())])
            on_close=on_close
            width=520
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" disabled=move || busy.get() on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn primary forge-connect-submit" disabled=move || !can() on:click=move |_| submit()>
                        {move || if busy.get() { t("integrations.verifying") } else { t("integrations.connect") }}
                    </button>
                }
                    .into_any()
            })
        >
            <form class="col" style="gap: 14px" on:submit=move |e| { e.prevent_default(); submit(); }>
                {allows_custom_host(kind).then(|| view! {
                    <Field label=move || t("integrations.host") help=move || t("integrations.host_help") html_for=host_id.clone()>
                        <input
                            id=host_id.clone()
                            class="input mono"
                            prop:value=move || host.get()
                            on:input=move |e| host.set(event_target_value(&e))
                            placeholder=default_host(kind)
                            autocomplete="off"
                        />
                    </Field>
                })}
                {needs_auth_user(kind).then(|| view! {
                    <Field label=move || t("integrations.email") help=move || t("integrations.email_help") html_for=user_id.clone()>
                        <input
                            id=user_id.clone()
                            class="input"
                            type="email"
                            prop:value=move || user.get()
                            on:input=move |e| user.set(event_target_value(&e))
                            placeholder="ana@empresa.com"
                            autocomplete="email"
                        />
                    </Field>
                })}
                <Field label=move || t("integrations.token") help=move || match kind {
                    ForgeKind::Github => t("integrations.token_help_github"),
                    ForgeKind::Gitlab => t("integrations.token_help_gitlab"),
                    ForgeKind::Bitbucket => t("integrations.token_help_bitbucket"),
                } html_for=token_id.clone()>
                    <input
                        id=token_id
                        class="input mono forge-token"
                        type="password"
                        prop:value=move || token.get()
                        on:input=move |e| token.set(event_target_value(&e))
                        autocomplete="off"
                        spellcheck="false"
                        autofocus
                    />
                </Field>
                <button type="button" class="btn ghost forge-token-link" on:click=open_token_page>
                    <Icon name="external" />
                    {move || format!(" {}", t("integrations.create_token"))}
                </button>
                <Show when=move || error.get().is_some()>
                    <Callout kind="danger">{move || error.get().unwrap_or_default()}</Callout>
                </Show>
            </form>
        </Dialog>
    }
}

#[component]
fn DisconnectDialog(
    account: ForgeAccountDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let label = StoredValue::new(format!(
        "{} ({})",
        account_label(&account),
        kind_label(account.kind)
    ));
    let id = StoredValue::new(account.id);
    let confirm = move || {
        busy.set(true);
        let id = id.get_value();
        spawn(async move {
            match call(DisconnectForge { id }).await {
                Ok(()) => {
                    store.success(t("integrations.disconnected"), label.try_get_value());
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    store.report(&e, &t("common.error"));
                    busy.try_set(false);
                }
            }
        });
    };
    view! {
        <Dialog
            title=move || t("integrations.disconnect_title")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" disabled=move || busy.get() on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn danger" disabled=move || busy.get() on:click=move |_| confirm()>
                        {move || t("integrations.disconnect")}
                    </button>
                }
                    .into_any()
            })
        >
            <Callout kind="warn">
                {move || tf("integrations.disconnect_warning", &[("account", label.get_value())])}
            </Callout>
        </Dialog>
    }
}
