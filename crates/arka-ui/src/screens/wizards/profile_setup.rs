use arka_contract::{IdentityProfileDto, SaveProfile, SigningFormat};
use leptos::prelude::*;

use crate::components::ui::{Callout, Field, Toggle, Wizard};
use crate::format::{email_looks_valid, lane_color};
use crate::i18n::{t, ts};
use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

/// F-20.1: alta guiada del primer perfil de identidad.
/// Pasos: Identidad → Firma → Resumen. Se precarga con la identidad de git si existe.
#[component]
pub fn ProfileSetupWizard(
    #[prop(optional)] prefill_name: String,
    #[prop(optional)] prefill_email: String,
    #[prop(into)] on_saved: Callback<()>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    let label = RwSignal::new(prefill_name.clone());
    let user_name = RwSignal::new(prefill_name);
    let email = RwSignal::new(prefill_email);
    let signing_key = RwSignal::new(String::new());
    let signing_format = RwSignal::new(SigningFormat::Ssh);
    let sign_by_default = RwSignal::new(false);
    let color = RwSignal::new(0u8);

    let email_valid = move || email.with(|e| email_looks_valid(e));
    let email_invalid = move || email.with(|e| !e.is_empty()) && !email_valid();
    let can_step0 = move || {
        !label.with(|s| s.trim().is_empty())
            && !user_name.with(|s| s.trim().is_empty())
            && email_valid()
    };

    let save = move || {
        busy.set(true);
        error.set(None);
        let profile = IdentityProfileDto {
            id: String::new(),
            label: label.get_untracked().trim().to_string(),
            user_name: user_name.get_untracked().trim().to_string(),
            email: email.get_untracked().trim().to_string(),
            signing_key: Some(signing_key.get_untracked().trim().to_string())
                .filter(|s| !s.is_empty()),
            signing_format: Some(signing_format.get_untracked()),
            sign_by_default: sign_by_default.get_untracked(),
            color: color.get_untracked(),
        };
        spawn(async move {
            match call(SaveProfile { profile }).await {
                Ok(_) => {
                    store.success(
                        "Perfil creado",
                        Some("Tu identidad está lista para firmar commits".into()),
                    );
                    on_saved.run(());
                    on_close.run(());
                }
                Err(e) => {
                    error.set(Some(e.message));
                    busy.set(false);
                }
            }
        });
    };

    let body = move || {
        match step.get() {
        0 => view! {
            <Field
                label="Nombre del perfil"
                help=|| "Un nombre para reconocerlo (Trabajo, Personal, Cliente X…)"
            >
                <input
                    class="input"
                    prop:value=move || label.get()
                    on:input=move |e| label.set(event_target_value(&e))
                    autofocus
                />
            </Field>
            <Field label="Nombre de autor (user.name)">
                <input
                    class="input"
                    prop:value=move || user_name.get()
                    on:input=move |e| user_name.set(event_target_value(&e))
                />
            </Field>
            <Field
                label="Email (user.email)"
                error=Signal::derive(move || {
                    email_invalid().then(|| "Introduce un email válido".to_string())
                })
                help=|| "Es lo que quedará en cada commit que hagas con este perfil"
            >
                <input
                    class=move || if email_invalid() { "input invalid" } else { "input" }
                    prop:value=move || email.get()
                    on:input=move |e| email.set(event_target_value(&e))
                />
            </Field>
        }
        .into_any(),
        1 => view! {
            <Field
                label="Clave de firma (user.signingkey)"
                help=|| "Opcional. Si la dejas vacía, los commits se firmarán con tu configuración de git."
            >
                <input
                    class="input mono"
                    prop:value=move || signing_key.get()
                    on:input=move |e| signing_key.set(event_target_value(&e))
                />
            </Field>
            <Field label="Formato de firma">
                <select
                    class="select"
                    on:change=move |e| {
                        let f = if event_target_value(&e) == "gpg" {
                            SigningFormat::Gpg
                        } else {
                            SigningFormat::Ssh
                        };
                        signing_format.set(f);
                    }
                >
                    <option value="ssh" prop:selected=move || signing_format.get() != SigningFormat::Gpg>
                        "SSH"
                    </option>
                    <option value="gpg" prop:selected=move || signing_format.get() == SigningFormat::Gpg>
                        "GPG"
                    </option>
                </select>
            </Field>
            <Toggle
                checked=Signal::derive(move || sign_by_default.get())
                on_change=move |v| sign_by_default.set(v)
                label="Firmar todos los commits por defecto"
            />
        }
        .into_any(),
        _ => view! {
            <div class="summary-list">
                <div class="row">
                    <span class="muted grow">"Perfil"</span>
                    <strong>{move || label.get()}</strong>
                </div>
                <div class="row">
                    <span class="muted grow">"Autor"</span>
                    <span>{move || format!("{} <{}>", user_name.get(), email.get())}</span>
                </div>
                <div class="row">
                    <span class="muted grow">"Firma"</span>
                    <span>
                        {move || {
                            let key = signing_key.get();
                            if key.is_empty() {
                                "Según tu configuración de git".to_string()
                            } else {
                                format!(
                                    "{} ({})",
                                    key,
                                    if signing_format.get() == SigningFormat::Gpg { "GPG" } else { "SSH" },
                                )
                            }
                        }}
                    </span>
                </div>
                <Field label="Color del perfil">
                    <div class="row">
                        {(0u8..8)
                            .map(|i| {
                                view! {
                                    <button
                                        aria-label=format!("Color {}", i + 1)
                                        on:click=move |_| color.set(i)
                                        style=move || {
                                            format!(
                                                "width: 24px; height: 24px; border-radius: 50%; background: {}; border: {}; cursor: pointer",
                                                lane_color(i64::from(i)),
                                                if color.get() == i { "3px solid var(--fg-0)" } else { "0" },
                                            )
                                        }
                                    ></button>
                                }
                            })
                            .collect_view()}
                    </div>
                </Field>
                <Callout kind="info">
                    "Podrás aplicar este perfil a un repo concreto (local) o usarlo como global desde Ajustes → Perfiles de identidad."
                </Callout>
            </div>
        }
        .into_any(),
    }
    };

    view! {
        <Wizard
            title=move || t("wizard.profile_title")
            steps=vec![ts("wizard.step_identity"), ts("wizard.step_signing"), ts("wizard.step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            busy=busy
            on_next=move |()| match step.get_untracked() {
                0 => step.set(1),
                1 => step.set(2),
                _ => save(),
            }
            next_disabled=Signal::derive(move || busy.get() || (step.get() == 0 && !can_step0()))
            next_label=Signal::derive(move || (step.get() == 2).then(|| "Crear perfil".to_string()))
        >
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            {body}
        </Wizard>
    }
}
