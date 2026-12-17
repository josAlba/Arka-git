//! F-24.1: wizard de alta/edición de una conexión SSH (Servidor → Autenticación → Probar → Resumen).

use arka_contract::{
    SaveSshConnection, SshAuthDto, SshConnectionDto, SshConnectionInputDto, SshProbeDto,
    TestSshConnection,
};
use leptos::prelude::*;

use crate::a11y::unique_id;
use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::ssh::{auth_kind, host_looks_valid, parse_port, ssh_preview};
use crate::store::Store;
use crate::util::spawn;

const STEP_SERVER: usize = 0;
const STEP_AUTH: usize = 1;
const STEP_TEST: usize = 2;
const STEP_SUMMARY: usize = 3;
const DEFAULT_KEY: &str = "~/.ssh/id_ed25519";

/// Pista según el código de error de `ssh` (ver `arka-infra::ssh::map_ssh_error`).
fn error_hint(code: &str) -> Option<String> {
    match code {
        "ssh.auth-failed" => Some(t("ssh.hint_auth")),
        "ssh.host-key" => Some(t("ssh.hint_host_key")),
        "ssh.unreachable" | "ssh.unresolved-host" | "ssh.timeout" => Some(t("ssh.hint_network")),
        "ssh.missing" => Some(t("ssh.hint_missing")),
        _ => None,
    }
}

fn auth_label(kind: &str) -> String {
    match kind {
        "key" => t("ssh.auth_key"),
        "config" => t("ssh.auth_config"),
        _ => t("ssh.auth_agent"),
    }
}

#[component]
pub fn SshConnectionWizard(
    /// Conexión a editar; `None` = alta.
    #[prop(optional)]
    existing: Option<SshConnectionDto>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_saved: Callback<SshConnectionDto>,
) -> impl IntoView {
    let store = Store::get();
    let editing_id = StoredValue::new(existing.as_ref().map(|c| c.id.clone()));
    let editing = existing.is_some();
    let step = RwSignal::new(STEP_SERVER);
    let name = RwSignal::new(
        existing
            .as_ref()
            .map(|c| c.name.clone())
            .unwrap_or_default(),
    );
    let host = RwSignal::new(
        existing
            .as_ref()
            .map(|c| c.host.clone())
            .unwrap_or_default(),
    );
    let port = RwSignal::new(
        existing
            .as_ref()
            .and_then(|c| c.port)
            .map(|p| p.to_string())
            .unwrap_or_default(),
    );
    let user = RwSignal::new(
        existing
            .as_ref()
            .and_then(|c| c.user.clone())
            .unwrap_or_default(),
    );
    let kind = RwSignal::new(
        existing
            .as_ref()
            .map_or("agent", |c| auth_kind(&c.auth))
            .to_string(),
    );
    let key_path = RwSignal::new(match existing.as_ref().map(|c| &c.auth) {
        Some(SshAuthDto::Key { path }) => path.clone(),
        _ => DEFAULT_KEY.to_string(),
    });
    let probe = RwSignal::new(None::<SshProbeDto>);
    let probe_error = RwSignal::new(None::<(String, String)>);
    let testing = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let save_error = RwSignal::new(None::<String>);
    let host_id = StoredValue::new(unique_id("ssh-host"));
    let user_id = StoredValue::new(unique_id("ssh-user"));
    let port_id = StoredValue::new(unique_id("ssh-port"));
    let name_id = StoredValue::new(unique_id("ssh-name"));
    let key_id = StoredValue::new(unique_id("ssh-key"));

    let input = move || SshConnectionInputDto {
        name: name.get(),
        host: host.get().trim().to_string(),
        port: parse_port(&port.get()).ok().flatten(),
        user: Some(user.get().trim().to_string()).filter(|u| !u.is_empty()),
        auth: match kind.get().as_str() {
            "key" => SshAuthDto::Key {
                path: key_path.get().trim().to_string(),
            },
            "config" => SshAuthDto::Config,
            _ => SshAuthDto::Agent,
        },
    };

    let run_test = move || {
        testing.set(true);
        probe.set(None);
        probe_error.set(None);
        let connection = untrack(input);
        spawn(async move {
            match call(TestSshConnection { connection }).await {
                Ok(p) => {
                    probe.try_set(Some(p));
                }
                Err(e) => {
                    probe_error.try_set(Some((e.code, e.message)));
                }
            }
            testing.try_set(false);
        });
    };

    let save = move || {
        saving.set(true);
        save_error.set(None);
        let connection = untrack(input);
        let id = editing_id.get_value();
        spawn(async move {
            match call(SaveSshConnection { id, connection }).await {
                Ok(dto) => {
                    store.success(t("ssh.saved"), Some(dto.label.clone()));
                    on_saved.try_run(dto);
                    on_close.try_run(());
                }
                Err(e) => {
                    save_error.try_set(Some(e.message));
                }
            }
            saving.try_set(false);
        });
    };

    let host_error = Signal::derive(move || {
        let h = host.get();
        (!h.trim().is_empty() && !host_looks_valid(&h)).then(|| t("ssh.host_invalid"))
    });
    let port_error = Signal::derive(move || {
        parse_port(&port.get())
            .is_err()
            .then(|| t("ssh.port_invalid"))
    });

    let server_step = move || {
        view! {
            <Field
                label=move || t("ssh.host")
                error=host_error
                help=move || t("ssh.host_help")
                html_for=host_id.get_value()
            >
                <input
                    id=host_id.get_value()
                    class=move || if host_error.get().is_some() { "input mono invalid" } else { "input mono" }
                    placeholder="dev.example.com"
                    prop:value=move || host.get()
                    on:input=move |e| host.set(event_target_value(&e))
                    autofocus
                    spellcheck="false"
                    autocomplete="off"
                />
            </Field>
            <div class="ssh-fields">
                <Field label=move || t("ssh.user") html_for=user_id.get_value()>
                    <input
                        id=user_id.get_value()
                        class="input mono"
                        placeholder=move || t("ssh.user_placeholder")
                        prop:value=move || user.get()
                        on:input=move |e| user.set(event_target_value(&e))
                        spellcheck="false"
                        autocomplete="off"
                    />
                </Field>
                <Field label=move || t("ssh.port") error=port_error html_for=port_id.get_value()>
                    <input
                        id=port_id.get_value()
                        class="input mono"
                        inputmode="numeric"
                        placeholder="22"
                        prop:value=move || port.get()
                        on:input=move |e| port.set(event_target_value(&e))
                    />
                </Field>
            </div>
            <Field
                label=move || t("ssh.name")
                help=move || t("ssh.name_help")
                html_for=name_id.get_value()
            >
                <input
                    id=name_id.get_value()
                    class="input"
                    placeholder=move || host.get()
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                />
            </Field>
        }
    };

    let option = move |value: &'static str,
                       icon: &'static str,
                       title: fn() -> String,
                       hint: fn() -> String| {
        let active = move || kind.get() == value;
        view! {
            <button
                class=move || if active() { "clone-source current" } else { "clone-source" }
                role="radio"
                aria-checked=move || active().to_string()
                data-auth=value
                on:click=move |_| kind.set(value.to_string())
            >
                <span class="clone-source-icon"><Icon name=icon /></span>
                <span class="grow">
                    <strong>{move || title()}</strong>
                    <span class="muted">{move || hint()}</span>
                </span>
            </button>
        }
    };

    let auth_step = move || {
        view! {
            <div class="clone-sources" role="radiogroup" aria-label=move || t("ssh.auth_aria")>
                {option("agent", "key", || t("ssh.auth_agent"), || t("ssh.auth_agent_hint"))}
                {option("key", "lock", || t("ssh.auth_key"), || t("ssh.auth_key_hint"))}
                {option("config", "file", || t("ssh.auth_config"), || t("ssh.auth_config_hint"))}
            </div>
            <Show when=move || kind.get() == "key">
                <Field label=move || t("ssh.key_path") html_for=key_id.get_value()>
                    <input
                        id=key_id.get_value()
                        class="input mono"
                        placeholder=DEFAULT_KEY
                        prop:value=move || key_path.get()
                        on:input=move |e| key_path.set(event_target_value(&e))
                        spellcheck="false"
                    />
                </Field>
            </Show>
            <Callout kind="info">{move || t("ssh.no_passwords")}</Callout>
        }
    };

    let test_step = move || {
        view! {
            <div class="ssh-test" aria-live="polite">
                {move || {
                    if testing.get() {
                        return view! {
                            <div class="muted row">
                                <span class="spinner"></span>
                                {move || t("ssh.testing")}
                            </div>
                        }
                            .into_any();
                    }
                    if let Some((code, message)) = probe_error.get() {
                        let hint = error_hint(&code);
                        return view! {
                            <Callout kind="danger">
                                <strong>{move || t("ssh.test_failed")}</strong>
                                " " {message}
                                {hint.map(|h| view! { <p class="ssh-hint">{h}</p> })}
                            </Callout>
                        }
                            .into_any();
                    }
                    match probe.get() {
                        Some(p) => view! {
                            <Callout kind="info">
                                <strong class="ssh-test-ok">{move || t("ssh.test_ok")}</strong>
                            </Callout>
                            <div class="summary">
                                <div class="summary-row">
                                    <span class="muted">{move || t("ssh.probe_os")}</span>
                                    <strong>{p.os.clone()}</strong>
                                </div>
                                <div class="summary-row">
                                    <span class="muted">{move || t("ssh.probe_git")}</span>
                                    <strong>{p.git_version.clone().unwrap_or_else(|| t("ssh.probe_no_git"))}</strong>
                                </div>
                                <div class="summary-row">
                                    <span class="muted">{move || t("ssh.probe_home")}</span>
                                    <strong class="mono">{p.home.clone()}</strong>
                                </div>
                            </div>
                        }
                            .into_any(),
                        None => ().into_any(),
                    }
                }}
                <div class="row">
                    <button class="btn" disabled=move || testing.get() on:click=move |_| run_test()>
                        <Icon name="refresh" />
                        {move || format!(" {}", t("ssh.test_again"))}
                    </button>
                    <span class="muted">{move || t("ssh.test_optional")}</span>
                </div>
            </div>
        }
    };

    let summary_step = move || {
        let i = input();
        let label = ssh_preview(&i);
        let display_name = if i.name.trim().is_empty() {
            i.host.clone()
        } else {
            i.name.trim().to_string()
        };
        view! {
            <div class="summary">
                <div class="summary-row">
                    <span class="muted">{move || t("ssh.name")}</span>
                    <strong>{display_name}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">{move || t("ssh.host")}</span>
                    <strong class="mono">{i.host.clone()}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">{move || t("ssh.auth")}</span>
                    <strong>{auth_label(auth_kind(&i.auth))}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">{move || t("ssh.step_test")}</span>
                    <strong>
                        {move || if probe.get().is_some() { t("ssh.test_ok") } else { t("ssh.test_skipped") }}
                    </strong>
                </div>
            </div>
            <CommandPreview>{label}</CommandPreview>
            {move || save_error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
        }
    };

    let body = move || match step.get() {
        STEP_SERVER => server_step().into_any(),
        STEP_AUTH => auth_step().into_any(),
        STEP_TEST => test_step().into_any(),
        _ => summary_step().into_any(),
    };

    view! {
        <Wizard
            title=move || if editing { t("ssh.edit_title") } else { t("ssh.new_title") }
            steps=vec![
                ts("ssh.step_server"),
                ts("ssh.step_auth"),
                ts("ssh.step_test"),
                ts("ssh.step_summary"),
            ]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| match step.get_untracked() {
                STEP_SERVER => step.set(STEP_AUTH),
                STEP_AUTH => {
                    step.set(STEP_TEST);
                    run_test();
                }
                STEP_TEST => step.set(STEP_SUMMARY),
                _ => save(),
            }
            next_disabled=Signal::derive(move || match step.get() {
                STEP_SERVER => {
                    !host_looks_valid(&host.get()) || parse_port(&port.get()).is_err()
                }
                STEP_AUTH => kind.get() == "key" && key_path.get().trim().is_empty(),
                STEP_TEST => testing.get(),
                _ => saving.get(),
            })
            next_label=Signal::derive(move || match step.get() {
                STEP_SUMMARY => Some(t("ssh.save_connection")),
                _ => None,
            })
            busy=Signal::derive(move || saving.get())
        >
            {body}
        </Wizard>
    }
}
