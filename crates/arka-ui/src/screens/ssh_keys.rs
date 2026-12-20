//! F-32: Ajustes → Claves SSH. Listar, generar (wizard), copiar la pública, añadir al agente
//! (pidiendo la passphrase si hace falta), importar, borrar con confirmación escrita, probar la
//! conexión con la forja, abrir su página de claves y subir la clave a GitHub con `gh`.
//!
//! Nunca se muestra una clave privada y la passphrase se borra del estado en cuanto termina la
//! generación (con éxito o con error).

use arka_contract::{
    AddSshKeyToAgent, DeleteSshKey, ForgeKind, GenerateSshKey, GhStatus, ImportSshKey,
    OpenExternal, SshKeyDto, SshKeyTestDto, SshKeyTestStatus, SshKeyTypeDto, SshKeys, SshPublicKey,
    TestSshKey, UploadSshKeyToGitHub,
};
use leptos::prelude::*;

use super::integrations::ForgeLogo;
use crate::a11y::unique_id;
use crate::components::ui::{Callout, CommandPreview, Dialog, Field, ViewHeader, Wizard};
use crate::forges::kind_label;
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::ssh_keys::{
    PassphraseIssue, default_upload_title, deletion_confirmed, forge_keys_url,
    import_name_from_path, key_kind_label, key_name_looks_valid, passphrase_issue,
    test_status_slug,
};
use crate::store::Store;
use crate::util::{copy_to_clipboard, spawn, use_async};

const FORGES: [ForgeKind; 3] = [ForgeKind::Github, ForgeKind::Gitlab, ForgeKind::Bitbucket];

fn forge_host(kind: ForgeKind) -> &'static str {
    match kind {
        ForgeKind::Github => "github.com",
        ForgeKind::Gitlab => "gitlab.com",
        ForgeKind::Bitbucket => "bitbucket.org",
    }
}

/// Copia la clave pública al portapapeles (nunca la privada).
fn copy_public_key(store: Store, name: String) {
    spawn(async move {
        match call(SshPublicKey { name: name.clone() }).await {
            Ok(public_key) => {
                copy_to_clipboard(&public_key);
                store.success(t("ssh_keys.copied"), Some(name));
            }
            Err(e) => store.report(&e, &t("ssh_keys.copy_failed")),
        }
    });
}

#[component]
pub(crate) fn SshKeysSection() -> impl IntoView {
    let store = Store::get();
    let data = use_async(|| call(SshKeys));
    let gh = use_async(|| call(GhStatus));
    let generating = RwSignal::new(false);
    // `Some(None)` = probar con las claves del agente; `Some(Some(clave))` = con una clave.
    let testing = RwSignal::new(None::<Option<SshKeyDto>>);
    let uploading = RwSignal::new(None::<SshKeyDto>);
    let adding = RwSignal::new(None::<String>);
    // F-32.6: clave protegida cuya passphrase se pide en un diálogo.
    let unlocking = RwSignal::new(None::<String>);
    let importing = RwSignal::new(false);
    let deleting = RwSignal::new(None::<SshKeyDto>);
    let gh_ready = move || gh.data.get().is_some_and(|s| s.authenticated);

    let add_to_agent = move |name: String| {
        adding.set(Some(name.clone()));
        spawn(async move {
            let msg = AddSshKeyToAgent {
                name: name.clone(),
                ..AddSshKeyToAgent::default()
            };
            match call(msg).await {
                Ok(()) => {
                    store.success(t("ssh_keys.agent_added"), Some(name));
                    data.reload();
                }
                Err(e) if e.code == "ssh-key.passphrase-required" => {
                    unlocking.try_set(Some(name));
                }
                Err(e) => store.report(&e, &t("ssh_keys.agent_add_failed")),
            }
            adding.try_set(None);
        });
    };

    let agent_row = move || {
        let d = data.data.get()?;
        let (state, text) = if d.agent.available {
            let loaded = d.keys.iter().filter(|k| k.loaded).count();
            (
                "ok",
                tf("ssh_keys.agent_ready", &[("n", loaded.to_string())]),
            )
        } else {
            ("warn", t("ssh_keys.agent_unavailable"))
        };
        let detail = d.agent.detail.clone();
        Some(view! {
            <div class="ssh-keys-agent">
                <span class="icon"><Icon name="key" /></span>
                <div class="grow">
                    <strong>"ssh-agent"</strong>
                    <div class="muted">
                        {detail.unwrap_or_else(|| t("ssh_keys.agent_hint"))}
                    </div>
                </div>
                <span class=format!("integration-state {state}")>{text}</span>
            </div>
        })
    };

    let key_card = move |key: SshKeyDto| {
        let name = key.name.clone();
        let stored = StoredValue::new(key.clone());
        let can_add = key.private_path.is_some() && !key.loaded;
        let copy_name = name.clone();
        let add_name = name.clone();
        let busy_name = name.clone();
        let agent_available = data
            .data
            .with_untracked(|d| d.as_ref().is_some_and(|d| d.agent.available));
        view! {
            <li class="ssh-key-card" data-key=name.clone()>
                <div class="row ssh-key-head">
                    <span class="icon"><Icon name="key" /></span>
                    <strong class="grow ellipsis mono">{name.clone()}</strong>
                    <span class="badge ssh-key-type">{key_kind_label(&key)}</span>
                    {key.loaded.then(|| view! {
                        <span class="badge up ssh-key-loaded">{move || t("ssh_keys.loaded")}</span>
                    })}
                    {key.private_path.is_none().then(|| view! {
                        <span class="badge ssh-key-public-only">{move || t("ssh_keys.public_only")}</span>
                    })}
                </div>
                <div class="ssh-key-meta">
                    <span class="muted ellipsis">
                        {if key.comment.is_empty() { t("ssh_keys.no_comment") } else { key.comment.clone() }}
                    </span>
                    <span class="mono muted ellipsis ssh-key-fingerprint">
                        {key.fingerprint.clone().unwrap_or_else(|| t("ssh_keys.no_fingerprint"))}
                    </span>
                </div>
                <div class="row ssh-key-actions">
                    <button
                        class="btn sm ssh-key-copy"
                        aria-label=tf("ssh_keys.copy_aria", &[("key", name.clone())])
                        on:click=move |_| copy_public_key(store, copy_name.clone())
                    >
                        <Icon name="copy" />
                        {move || format!(" {}", t("ssh_keys.copy"))}
                    </button>
                    {(can_add && agent_available).then(|| {
                        let busy_name = busy_name.clone();
                        view! {
                            <button
                                class="btn sm ssh-key-agent-add"
                                disabled=move || adding.get().as_deref() == Some(busy_name.as_str())
                                on:click=move |_| add_to_agent(add_name.clone())
                            >
                                <Icon name="plus" />
                                {move || format!(" {}", t("ssh_keys.add_to_agent"))}
                            </button>
                        }
                    })}
                    <button
                        class="btn sm ssh-key-test"
                        on:click=move |_| testing.set(Some(Some(stored.get_value())))
                    >
                        <Icon name="plug" />
                        {move || format!(" {}", t("ssh_keys.test"))}
                    </button>
                    <Show when=gh_ready>
                        <button
                            class="btn sm ssh-key-upload"
                            on:click=move |_| uploading.set(Some(stored.get_value()))
                        >
                            <Icon name="arrow-up" />
                            {move || format!(" {}", t("ssh_keys.upload_github"))}
                        </button>
                    </Show>
                    <span class="grow"></span>
                    <button
                        class="btn sm ghost danger ssh-key-delete"
                        aria-label=tf("ssh_keys.delete_aria", &[("key", name.clone())])
                        title=move || t("ssh_keys.delete")
                        on:click=move |_| deleting.set(Some(stored.get_value()))
                    >
                        <Icon name="trash" />
                    </button>
                </div>
            </li>
        }
    };

    let list = move || {
        if data.loading.get() && data.data.with(Option::is_none) {
            return view! {
                <p class="muted" role="status"><span class="spinner"></span> " " {move || t("ssh_keys.loading")}</p>
            }
            .into_any();
        }
        if let Some(e) = data.error.get() {
            return view! { <Callout kind="danger">{e.message}</Callout> }.into_any();
        }
        let keys = data.data.get().map(|d| d.keys).unwrap_or_default();
        if keys.is_empty() {
            return view! { <p class="muted ssh-keys-empty">{move || t("ssh_keys.none")}</p> }
                .into_any();
        }
        view! { <ul class="ssh-key-list">{keys.into_iter().map(key_card).collect_view()}</ul> }
            .into_any()
    };

    view! {
        <div class="col ssh-keys" style="gap: 18px">
            <ViewHeader
                icon="key" title=move || t("settings.ssh_keys_section")
                description=Signal::derive(move || Some(t("ssh_keys.intro")))
            >
                <button
                    class="btn ssh-keys-refresh"
                    aria-label=move || t("common.refresh")
                    on:click=move |_| data.reload()
                >
                    <Icon name="refresh" />
                    {move || t("common.refresh")}
                </button>
            </ViewHeader>
            {agent_row}
            <div class="row ssh-keys-toolbar">
                <span class="muted mono grow ellipsis">
                    {move || data.data.get().map(|d| d.directory).unwrap_or_default()}
                </span>
                <button class="btn ssh-keys-import" on:click=move |_| importing.set(true)>
                    <Icon name="download" />
                    {move || format!(" {}", t("ssh_keys.import"))}
                </button>
                <button class="btn ssh-keys-test-agent" on:click=move |_| testing.set(Some(None))>
                    <Icon name="plug" />
                    {move || format!(" {}", t("ssh_keys.test_agent"))}
                </button>
                <button class="btn primary ssh-keys-generate" on:click=move |_| generating.set(true)>
                    <Icon name="plus" />
                    {move || format!(" {}", t("ssh_keys.generate"))}
                </button>
            </div>
            {list}
            <div class="ssh-keys-forges" role="group" aria-label=move || t("ssh_keys.forge_pages")>
                <span class="muted">{move || t("ssh_keys.forge_pages")}</span>
                {FORGES
                    .into_iter()
                    .map(|kind| {
                        view! {
                            <button
                                class="btn sm ghost ssh-keys-forge-page"
                                data-forge=forge_host(kind)
                                aria-label=tf("ssh_keys.forge_page_aria", &[("forge", kind_label(kind).to_string())])
                                on:click=move |_| {
                                    spawn(async move {
                                        let msg = OpenExternal { url: forge_keys_url(kind).to_string() };
                                        if let Err(e) = call(msg).await {
                                            store.report(&e, &t("ssh_keys.forge_page_failed"));
                                        }
                                    });
                                }
                            >
                                <ForgeLogo kind=kind />
                                <span>{kind_label(kind)}</span>
                                <Icon name="external" />
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <Callout>
                <Icon name="lock" />
                {move || format!(" {}", t("ssh_keys.security"))}
            </Callout>
        </div>
        {move || unlocking.get().map(|name| view! {
            <UnlockSshKeyDialog
                name=name
                on_close=move |()| unlocking.set(None)
                on_loaded=move |()| data.reload()
            />
        })}
        {move || importing.get().then(|| view! {
            <ImportSshKeyWizard
                on_close=move |()| importing.set(false)
                on_imported=move |()| data.reload()
            />
        })}
        {move || deleting.get().map(|key| view! {
            <DeleteSshKeyWizard
                key=key
                on_close=move |()| deleting.set(None)
                on_deleted=move |()| data.reload()
            />
        })}
        {move || generating.get().then(|| {
            let d = data.data.get_untracked().unwrap_or_default();
            view! {
                <GenerateSshKeyWizard
                    suggested_name=d.suggested_name
                    suggested_comment=d.suggested_comment.unwrap_or_default()
                    on_close=move |()| generating.set(false)
                    on_generated=move |()| data.reload()
                />
            }
        })}
        {move || testing.get().map(|key| view! {
            <TestSshKeyDialog key=key on_close=move |()| testing.set(None) />
        })}
        {move || uploading.get().map(|key| {
            let user = gh.data.get_untracked().and_then(|s| s.user).unwrap_or_default();
            view! {
                <UploadSshKeyDialog key=key user=user on_close=move |()| uploading.set(None) />
            }
        })}
    }
}

const STEP_TYPE: usize = 0;
const STEP_DETAILS: usize = 1;
const STEP_SUMMARY: usize = 2;
const STEP_DONE: usize = 3;

/// F-32.2: Tipo y nombre → Comentario y passphrase → Resumen → clave creada.
#[component]
fn GenerateSshKeyWizard(
    suggested_name: String,
    suggested_comment: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_generated: Callback<()>,
) -> impl IntoView {
    let step = RwSignal::new(STEP_TYPE);
    let key_type = RwSignal::new(SshKeyTypeDto::Ed25519);
    let name = RwSignal::new(if suggested_name.is_empty() {
        "id_ed25519".to_string()
    } else {
        suggested_name
    });
    let comment = RwSignal::new(suggested_comment);
    let passphrase = RwSignal::new(String::new());
    let confirmation = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let created = RwSignal::new(None::<SshKeyDto>);
    let public_key = RwSignal::new(None::<String>);
    let name_id = StoredValue::new(unique_id("ssh-key-name"));
    let comment_id = StoredValue::new(unique_id("ssh-key-comment"));
    let pass_id = StoredValue::new(unique_id("ssh-key-pass"));
    let confirm_id = StoredValue::new(unique_id("ssh-key-confirm"));
    let had_passphrase = RwSignal::new(false);

    let forget_passphrase = move || {
        passphrase.try_set(String::new());
        confirmation.try_set(String::new());
    };
    on_cleanup(forget_passphrase);

    let generate = move || {
        busy.set(true);
        error.set(None);
        let with_passphrase = !passphrase.get_untracked().is_empty();
        had_passphrase.set(with_passphrase);
        let msg = GenerateSshKey {
            key_type: key_type.get_untracked(),
            name: name.get_untracked().trim().to_string(),
            comment: comment.get_untracked().trim().to_string(),
            passphrase: passphrase.get_untracked(),
        };
        spawn(async move {
            let result = call(msg).await;
            // La passphrase no sobrevive a la operación, salga bien o mal.
            forget_passphrase();
            match result {
                Ok(key) => {
                    let key_name = key.name.clone();
                    created.try_set(Some(key));
                    step.try_set(STEP_DONE);
                    on_generated.try_run(());
                    if let Ok(public) = call(SshPublicKey { name: key_name }).await {
                        public_key.try_set(Some(public));
                    }
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                    if with_passphrase {
                        // Hay que volver a escribirla: se lleva al paso donde se introduce.
                        step.try_set(STEP_DETAILS);
                    }
                }
            }
            busy.try_set(false);
        });
    };

    let pass_issue = move || passphrase_issue(&passphrase.get(), &confirmation.get());
    let pass_error = Signal::derive(move || match pass_issue() {
        Some(PassphraseIssue::TooShort) if !passphrase.get().is_empty() => {
            Some(t("ssh_keys.passphrase_short"))
        }
        Some(PassphraseIssue::Mismatch) if !confirmation.get().is_empty() => {
            Some(t("ssh_keys.passphrase_mismatch"))
        }
        _ => None,
    });
    let name_error = Signal::derive(move || {
        let n = name.get();
        (!n.trim().is_empty() && !key_name_looks_valid(&n)).then(|| t("ssh_keys.name_invalid"))
    });

    let type_option = move |value: SshKeyTypeDto, title: fn() -> String, hint: fn() -> String| {
        let active = move || key_type.get() == value;
        view! {
            <button
                class=move || if active() { "clone-source current" } else { "clone-source" }
                role="radio"
                aria-checked=move || active().to_string()
                on:click=move |_| {
                    key_type.set(value);
                    let default_name = match value {
                        SshKeyTypeDto::Ed25519 => "id_ed25519",
                        SshKeyTypeDto::Rsa => "id_rsa",
                    };
                    if name.get_untracked().starts_with("id_") {
                        name.set(default_name.to_string());
                    }
                }
            >
                <span class="clone-source-icon"><Icon name="key" /></span>
                <span class="grow">
                    <strong>{move || title()}</strong>
                    <span class="muted">{move || hint()}</span>
                </span>
            </button>
        }
    };

    let type_step = move || {
        view! {
            <div class="clone-sources" role="radiogroup" aria-label=move || t("ssh_keys.type")>
                {type_option(SshKeyTypeDto::Ed25519, || t("ssh_keys.type_ed25519"), || t("ssh_keys.type_ed25519_hint"))}
                {type_option(SshKeyTypeDto::Rsa, || t("ssh_keys.type_rsa"), || t("ssh_keys.type_rsa_hint"))}
            </div>
            <Field
                label=move || t("ssh_keys.file_name")
                help=move || t("ssh_keys.file_name_help")
                error=name_error
                html_for=name_id.get_value()
            >
                <input
                    id=name_id.get_value()
                    class=move || if name_error.get().is_some() { "input mono invalid" } else { "input mono" }
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                    spellcheck="false"
                    autocomplete="off"
                />
            </Field>
        }
    };

    let details_step = move || {
        view! {
            <Field
                label=move || t("ssh_keys.comment")
                help=move || t("ssh_keys.comment_help")
                html_for=comment_id.get_value()
            >
                <input
                    id=comment_id.get_value()
                    class="input"
                    prop:value=move || comment.get()
                    on:input=move |e| comment.set(event_target_value(&e))
                    placeholder="ana@ejemplo.com"
                    autocomplete="off"
                />
            </Field>
            <Field
                label=move || t("ssh_keys.passphrase")
                help=move || t("ssh_keys.passphrase_help")
                html_for=pass_id.get_value()
            >
                <input
                    id=pass_id.get_value()
                    class="input ssh-key-passphrase"
                    type="password"
                    prop:value=move || passphrase.get()
                    on:input=move |e| passphrase.set(event_target_value(&e))
                    autocomplete="new-password"
                    spellcheck="false"
                />
            </Field>
            <Field
                label=move || t("ssh_keys.passphrase_confirm")
                error=pass_error
                html_for=confirm_id.get_value()
            >
                <input
                    id=confirm_id.get_value()
                    class="input ssh-key-passphrase-confirm"
                    type="password"
                    prop:value=move || confirmation.get()
                    on:input=move |e| confirmation.set(event_target_value(&e))
                    autocomplete="new-password"
                    spellcheck="false"
                />
            </Field>
            <Show when=move || had_passphrase.get() && error.get().is_some()>
                <p class="muted">{move || t("ssh_keys.passphrase_retype")}</p>
            </Show>
        }
    };

    let summary_step = move || {
        let file = name.get().trim().to_string();
        let kind = match key_type.get() {
            SshKeyTypeDto::Ed25519 => t("ssh_keys.type_ed25519"),
            SshKeyTypeDto::Rsa => t("ssh_keys.type_rsa"),
        };
        let comment_text = comment.get().trim().to_string();
        let protected = !passphrase.get().is_empty();
        // F-32.5: con passphrase no hay `-N`; OpenSSH la pide a Arka por SSH_ASKPASS.
        let preview = format!(
            "{}ssh-keygen -t {} -C \"{}\"{} -f ~/.ssh/{file}",
            if protected {
                "SSH_ASKPASS=arka-git "
            } else {
                ""
            },
            match key_type.get() {
                SshKeyTypeDto::Ed25519 => "ed25519",
                SshKeyTypeDto::Rsa => "rsa -b 4096",
            },
            comment_text,
            if protected { "" } else { " -N \"\"" },
        );
        view! {
            <div class="summary">
                <div class="summary-row">
                    <span class="muted">{move || t("ssh_keys.type")}</span>
                    <strong>{kind}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">{move || t("ssh_keys.file_name")}</span>
                    <strong class="mono">{format!("~/.ssh/{file}")}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">{move || t("ssh_keys.comment")}</span>
                    <strong>{if comment_text.is_empty() { t("ssh_keys.no_comment") } else { comment_text.clone() }}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">{move || t("ssh_keys.passphrase")}</span>
                    <strong>{if protected { t("ssh_keys.passphrase_yes") } else { t("ssh_keys.passphrase_no") }}</strong>
                </div>
            </div>
            <CommandPreview>{preview}</CommandPreview>
            <Callout kind="info">{move || t("ssh_keys.never_overwrite")}</Callout>
        }
    };

    let done_step = move || {
        let key = created.get()?;
        Some(view! {
            <Callout kind="info">
                <strong class="ssh-keygen-done">{move || t("ssh_keys.generated")}</strong>
            </Callout>
            <div class="summary">
                <div class="summary-row">
                    <span class="muted">{move || t("ssh_keys.fingerprint")}</span>
                    <strong class="mono ssh-key-fingerprint">{key.fingerprint.clone().unwrap_or_default()}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">{move || t("ssh_keys.public_path")}</span>
                    <strong class="mono">{key.public_path.clone()}</strong>
                </div>
            </div>
            <label class="muted">{move || t("ssh_keys.public_key")}</label>
            <pre class="ssh-public-key mono">{move || public_key.get().unwrap_or_default()}</pre>
            <div class="row">
                <button
                    class="btn ssh-keygen-copy"
                    on:click=move |_| copy_public_key(Store::get(), key.name.clone())
                >
                    <Icon name="copy" />
                    {move || format!(" {}", t("ssh_keys.copy"))}
                </button>
                <span class="grow"></span>
                <button class="btn primary" on:click=move |_| on_close.run(())>
                    {move || t("common.close")}
                </button>
            </div>
        })
    };

    let body = move || match step.get() {
        STEP_TYPE => type_step().into_any(),
        STEP_DETAILS => details_step().into_any(),
        STEP_SUMMARY => summary_step().into_any(),
        _ => done_step().into_any(),
    };

    view! {
        <Wizard
            title=move || t("ssh_keys.generate_title")
            steps=vec![
                ts("ssh_keys.step_type"),
                ts("ssh_keys.step_details"),
                ts("ssh_keys.step_summary"),
            ]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| match step.get_untracked() {
                STEP_TYPE => step.set(STEP_DETAILS),
                STEP_DETAILS => step.set(STEP_SUMMARY),
                STEP_SUMMARY => generate(),
                _ => on_close.run(()),
            }
            next_disabled=Signal::derive(move || match step.get() {
                STEP_TYPE => !key_name_looks_valid(&name.get()),
                STEP_DETAILS => pass_issue().is_some(),
                _ => false,
            })
            next_label=Signal::derive(move || (step.get() == STEP_SUMMARY).then(|| t("ssh_keys.generate_confirm")))
            busy=Signal::derive(move || busy.get())
            hide_footer=Signal::derive(move || step.get() == STEP_DONE)
        >
            {body}
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
        </Wizard>
    }
}

fn status_title(r: &SshKeyTestDto) -> String {
    match r.status {
        SshKeyTestStatus::Authenticated => match &r.user {
            Some(user) => tf("ssh_keys.test_ok_user", &[("user", user.clone())]),
            None => t("ssh_keys.test_ok"),
        },
        SshKeyTestStatus::Denied => t("ssh_keys.test_denied"),
        SshKeyTestStatus::HostKeyChanged => t("ssh_keys.test_host_key"),
        SshKeyTestStatus::Unreachable => t("ssh_keys.test_unreachable"),
        SshKeyTestStatus::TimedOut => t("ssh_keys.test_timeout"),
        SshKeyTestStatus::Failed => t("ssh_keys.test_failed"),
    }
}

fn status_hint(status: SshKeyTestStatus) -> Option<String> {
    match status {
        SshKeyTestStatus::Denied => Some(t("ssh_keys.hint_denied")),
        SshKeyTestStatus::HostKeyChanged => Some(t("ssh_keys.hint_host_key")),
        SshKeyTestStatus::Unreachable | SshKeyTestStatus::TimedOut => {
            Some(t("ssh_keys.hint_network"))
        }
        _ => None,
    }
}

/// F-32.3: elige la forja, revisa el comando y prueba `ssh -T git@<host>`.
#[component]
fn TestSshKeyDialog(key: Option<SshKeyDto>, #[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let forge = RwSignal::new(ForgeKind::Github);
    let running = RwSignal::new(false);
    let result = RwSignal::new(None::<Result<SshKeyTestDto, String>>);
    let key_name = StoredValue::new(key.as_ref().map(|k| k.name.clone()));
    let key_label = key
        .as_ref()
        .map_or_else(|| t("ssh_keys.agent_keys"), |k| k.name.clone());
    let run = move || {
        running.set(true);
        result.set(None);
        let msg = TestSshKey {
            forge: forge.get_untracked(),
            name: key_name.get_value(),
        };
        spawn(async move {
            let r = call(msg).await.map_err(|e| e.message);
            result.try_set(Some(r));
            running.try_set(false);
        });
    };
    let preview = move || {
        let identity = key_name
            .get_value()
            .map(|n| format!(" -i ~/.ssh/{n} -o IdentitiesOnly=yes"))
            .unwrap_or_default();
        format!(
            "ssh -T -o BatchMode=yes -o StrictHostKeyChecking=accept-new{identity} git@{}",
            forge_host(forge.get())
        )
    };
    view! {
        <Dialog
            title=move || t("ssh_keys.test_title")
            on_close=on_close
            width=560
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.close")}
                    </button>
                    <button class="btn primary ssh-key-test-run" disabled=move || running.get() on:click=move |_| run()>
                        <Show when=move || running.get()>
                            <span class="spinner"></span>
                        </Show>
                        {move || t("ssh_keys.test_run")}
                    </button>
                }
                    .into_any()
            })
        >
            <div class="col" style="gap: 14px">
                <div class="summary">
                    <div class="summary-row">
                        <span class="muted">{move || t("ssh_keys.key")}</span>
                        <strong class="mono">{key_label}</strong>
                    </div>
                </div>
                <div class="ssh-forge-picker" role="radiogroup" aria-label=move || t("ssh_keys.forge")>
                    {FORGES
                        .into_iter()
                        .map(|kind| {
                            let active = move || forge.get() == kind;
                            view! {
                                <button
                                    class=move || if active() { "ssh-forge current" } else { "ssh-forge" }
                                    role="radio"
                                    aria-checked=move || active().to_string()
                                    on:click=move |_| {
                                        forge.set(kind);
                                        result.set(None);
                                    }
                                >
                                    <ForgeLogo kind=kind />
                                    <span>{kind_label(kind)}</span>
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
                <CommandPreview>{preview}</CommandPreview>
                <p class="muted">{move || t("ssh_keys.test_note")}</p>
                <div aria-live="polite">
                    {move || result.get().map(|r| match r {
                        Ok(r) => {
                            let kind = if r.status == SshKeyTestStatus::Authenticated { "info" } else { "danger" };
                            let title = status_title(&r);
                            let hint = status_hint(r.status);
                            view! {
                                <div class=format!("ssh-test-result {}", test_status_slug(r.status))>
                                    <Callout kind=kind>
                                        <strong>{title}</strong>
                                        {(!r.message.is_empty()).then(|| view! { <p class="mono ssh-test-output">{r.message.clone()}</p> })}
                                        {hint.map(|h| view! { <p class="ssh-hint">{h}</p> })}
                                    </Callout>
                                </div>
                            }
                                .into_any()
                        }
                        Err(message) => view! {
                            <div class="ssh-test-result failed">
                                <Callout kind="danger">{message}</Callout>
                            </div>
                        }
                            .into_any(),
                    })}
                </div>
            </div>
        </Dialog>
    }
}

/// F-32.3: resumen y confirmación antes de `gh ssh-key add`.
#[component]
fn UploadSshKeyDialog(
    key: SshKeyDto,
    user: String,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let title = RwSignal::new(default_upload_title(&key));
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let title_id = unique_id("ssh-upload-title");
    let name = StoredValue::new(key.name.clone());
    let can = move || !busy.get() && !title.get().trim().is_empty();
    let confirm = move || {
        if !can() {
            return;
        }
        busy.set(true);
        error.set(None);
        let msg = UploadSshKeyToGitHub {
            name: name.get_value(),
            title: title.get_untracked().trim().to_string(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("ssh_keys.uploaded"), name.try_get_value());
                    on_close.try_run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                    busy.try_set(false);
                }
            }
        });
    };
    view! {
        <Dialog
            title=move || t("ssh_keys.upload_title")
            on_close=on_close
            width=540
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" disabled=move || busy.get() on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn primary ssh-key-upload-confirm" disabled=move || !can() on:click=move |_| confirm()>
                        <Show when=move || busy.get()>
                            <span class="spinner"></span>
                        </Show>
                        {move || t("ssh_keys.upload_github")}
                    </button>
                }
                    .into_any()
            })
        >
            <div class="col" style="gap: 14px">
                <div class="summary">
                    <div class="summary-row">
                        <span class="muted">{move || t("ssh_keys.key")}</span>
                        <strong class="mono">{key.name.clone()}</strong>
                    </div>
                    <div class="summary-row">
                        <span class="muted">{move || t("ssh_keys.fingerprint")}</span>
                        <strong class="mono">{key.fingerprint.clone().unwrap_or_default()}</strong>
                    </div>
                    <div class="summary-row">
                        <span class="muted">{move || t("ssh_keys.account")}</span>
                        <strong>{format!("{user} · github.com")}</strong>
                    </div>
                </div>
                <Field label=move || t("ssh_keys.upload_name") html_for=title_id.clone()>
                    <input
                        id=title_id.clone()
                        class="input ssh-upload-title"
                        prop:value=move || title.get()
                        on:input=move |e| title.set(event_target_value(&e))
                        autocomplete="off"
                    />
                </Field>
                <CommandPreview>{move || format!("gh ssh-key add ~/.ssh/{}.pub --title \"{}\"", name.get_value(), title.get().trim())}</CommandPreview>
                <Callout kind="warn">{move || t("ssh_keys.upload_warning")}</Callout>
                {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            </div>
        </Dialog>
    }
}

/// F-32.6: pide la passphrase de una clave protegida y la carga en el agente. La passphrase solo
/// vive en el campo mientras el diálogo está abierto y se borra tras cada intento.
#[component]
fn UnlockSshKeyDialog(
    name: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_loaded: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let passphrase = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let pass_id = unique_id("ssh-unlock-pass");
    let key_name = StoredValue::new(name.clone());
    on_cleanup(move || {
        passphrase.try_set(String::new());
    });
    let can = move || !busy.get() && !passphrase.get().is_empty();
    let submit = move || {
        if busy.get_untracked() || passphrase.with_untracked(String::is_empty) {
            return;
        }
        busy.set(true);
        error.set(None);
        let msg = AddSshKeyToAgent {
            name: key_name.get_value(),
            passphrase: passphrase.get_untracked(),
        };
        spawn(async move {
            let result = call(msg).await;
            passphrase.try_set(String::new());
            match result {
                Ok(()) => {
                    store.success(t("ssh_keys.agent_added"), key_name.try_get_value());
                    on_loaded.try_run(());
                    on_close.try_run(());
                }
                Err(e) if e.code == "ssh-key.wrong-passphrase" => {
                    error.try_set(Some(t("ssh_keys.unlock_wrong")));
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
            busy.try_set(false);
        });
    };
    view! {
        <Dialog
            title=move || t("ssh_keys.unlock_title")
            on_close=on_close
            width=500
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" disabled=move || busy.get() on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn primary ssh-unlock-confirm" disabled=move || !can() on:click=move |_| submit()>
                        <Show when=move || busy.get()>
                            <span class="spinner"></span>
                        </Show>
                        {move || t("ssh_keys.unlock_confirm")}
                    </button>
                }
                    .into_any()
            })
        >
            <form
                class="col ssh-unlock"
                style="gap: 14px"
                on:submit=move |ev| {
                    ev.prevent_default();
                    submit();
                }
            >
                <p>{tf("ssh_keys.unlock_intro", &[("key", name)])}</p>
                <Field
                    label=move || t("ssh_keys.unlock_passphrase")
                    error=Signal::derive(move || error.get())
                    html_for=pass_id.clone()
                >
                    <input
                        id=pass_id.clone()
                        class="input ssh-unlock-passphrase"
                        type="password"
                        prop:value=move || passphrase.get()
                        on:input=move |e| passphrase.set(event_target_value(&e))
                        autocomplete="current-password"
                        spellcheck="false"
                        autofocus
                    />
                </Field>
                <Callout kind="info">{move || t("ssh_keys.unlock_note")}</Callout>
            </form>
        </Dialog>
    }
}

/// F-32.7: Origen → Resumen y confirmación → `sshKeys.import`.
#[component]
fn ImportSshKeyWizard(
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_imported: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let path = RwSignal::new(String::new());
    let name = RwSignal::new(String::new());
    let name_touched = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let path_id = StoredValue::new(unique_id("ssh-import-path"));
    let name_id = StoredValue::new(unique_id("ssh-import-name"));
    let source = move || {
        let p = path.get();
        let p = p.trim();
        p.strip_suffix(".pub").unwrap_or(p).to_string()
    };
    let name_error = Signal::derive(move || {
        let n = name.get();
        (!n.trim().is_empty() && !key_name_looks_valid(&n)).then(|| t("ssh_keys.name_invalid"))
    });
    let run = move || {
        busy.set(true);
        error.set(None);
        let msg = ImportSshKey {
            path: path.get_untracked().trim().to_string(),
            name: name.get_untracked().trim().to_string(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(key) => {
                    store.success(t("ssh_keys.imported"), Some(key.name));
                    on_imported.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                    busy.try_set(false);
                }
            }
        });
    };
    let body = move || {
        if step.get() == 0 {
            view! {
                <Field
                    label=move || t("ssh_keys.import_path")
                    help=move || t("ssh_keys.import_path_help")
                    html_for=path_id.get_value()
                >
                    <input
                        id=path_id.get_value()
                        class="input mono ssh-import-path"
                        prop:value=move || path.get()
                        on:input=move |e| {
                            let value = event_target_value(&e);
                            if !name_touched.get_untracked() {
                                name.set(import_name_from_path(&value));
                            }
                            path.set(value);
                        }
                        placeholder="/home/ana/Descargas/id_ed25519"
                        spellcheck="false"
                        autocomplete="off"
                    />
                </Field>
                <Field
                    label=move || t("ssh_keys.file_name")
                    help=move || t("ssh_keys.file_name_help")
                    error=name_error
                    html_for=name_id.get_value()
                >
                    <input
                        id=name_id.get_value()
                        class=move || if name_error.get().is_some() { "input mono invalid ssh-import-name" } else { "input mono ssh-import-name" }
                        prop:value=move || name.get()
                        on:input=move |e| {
                            name_touched.set(true);
                            name.set(event_target_value(&e));
                        }
                        spellcheck="false"
                        autocomplete="off"
                    />
                </Field>
            }
            .into_any()
        } else {
            let target = name.get().trim().to_string();
            let from = source();
            view! {
                <div class="summary">
                    <div class="summary-row">
                        <span class="muted">{move || t("ssh_keys.import_from")}</span>
                        <strong class="mono ellipsis">{format!("{from} · {from}.pub")}</strong>
                    </div>
                    <div class="summary-row">
                        <span class="muted">{move || t("ssh_keys.import_to")}</span>
                        <strong class="mono">{format!("~/.ssh/{target} (0600) · ~/.ssh/{target}.pub (0644)")}</strong>
                    </div>
                </div>
                <Callout kind="info">{move || t("ssh_keys.import_note")}</Callout>
            }
            .into_any()
        }
    };
    view! {
        <Wizard
            title=move || t("ssh_keys.import_title")
            steps=vec![ts("ssh_keys.import_step_source"), ts("common.confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| if step.get_untracked() == 0 { step.set(1) } else { run() }
            next_label=Signal::derive(move || (step.get() == 1).then(|| t("ssh_keys.import_confirm")))
            next_disabled=Signal::derive(move || {
                path.get().trim().is_empty() || !key_name_looks_valid(&name.get())
            })
            busy=Signal::derive(move || busy.get())
        >
            {body}
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
        </Wizard>
    }
}

/// F-32.8: Resumen → escribir el nombre de la clave → `sshKeys.delete`.
#[component]
fn DeleteSshKeyWizard(
    key: SshKeyDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_deleted: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let confirm_id = StoredValue::new(unique_id("ssh-delete-confirm"));
    let key = StoredValue::new(key);
    let name = move || key.with_value(|k| k.name.clone());
    let run = move || {
        busy.set(true);
        error.set(None);
        let msg = DeleteSshKey {
            name: name(),
            confirmation: typed.get_untracked().trim().to_string(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("ssh_keys.deleted"), Some(name()));
                    on_deleted.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                    busy.try_set(false);
                }
            }
        });
    };
    let body = move || {
        let k = key.get_value();
        if step.get() == 0 {
            view! {
                <ul class="summary-list ssh-delete-summary">
                    {k.private_path.clone().map(|p| view! { <li class="mono">{p}</li> })}
                    <li class="mono">{k.public_path.clone()}</li>
                    <li class="mono">{k.fingerprint.clone().unwrap_or_else(|| t("ssh_keys.no_fingerprint"))}</li>
                    {k.loaded.then(|| view! { <li>{move || t("ssh_keys.delete_agent")}</li> })}
                </ul>
                <Callout kind="warn">{move || t("ssh_keys.delete_warning")}</Callout>
            }
            .into_any()
        } else {
            let label_name = k.name.clone();
            view! {
                <Callout kind="danger">{move || t("ssh_keys.delete_irreversible")}</Callout>
                <Field
                    label=move || tf("ssh_keys.delete_type", &[("name", label_name.clone())])
                    html_for=confirm_id.get_value()
                >
                    <input
                        id=confirm_id.get_value()
                        class="input mono ssh-delete-confirm"
                        prop:value=move || typed.get()
                        on:input=move |e| typed.set(event_target_value(&e))
                        spellcheck="false"
                        autocomplete="off"
                        autofocus
                    />
                </Field>
            }
            .into_any()
        }
    };
    view! {
        <Wizard
            title=move || tf("ssh_keys.delete_title", &[("name", name())])
            steps=vec![ts("common.review"), ts("common.confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| if step.get_untracked() == 0 { step.set(1) } else { run() }
            next_danger=Signal::derive(move || step.get() == 1)
            next_label=Signal::derive(move || (step.get() == 1).then(|| t("ssh_keys.delete")))
            next_disabled=Signal::derive(move || step.get() == 1 && !deletion_confirmed(&name(), &typed.get()))
            busy=Signal::derive(move || busy.get())
        >
            {body}
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
        </Wizard>
    }
}
