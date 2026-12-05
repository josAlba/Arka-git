//! F-08: wizards de gestión de remotos (añadir, editar y borrar).

use arka_contract::{
    AddRemote, RemoteDto, RemoteValidationDto, RemoveRemote, RenameRemote, SetRemoteUrl,
    ValidateRemote,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, tf, ts};
use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

fn remote_validation(
    name: RwSignal<String>,
    url: RwSignal<String>,
    push: RwSignal<String>,
) -> (RwSignal<RemoteValidationDto>, RwSignal<Option<String>>) {
    let validation = RwSignal::new(RemoteValidationDto::default());
    let push_error = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        let n = name.get();
        let u = url.get();
        let p = push.get();
        if n.trim().is_empty() || u.trim().is_empty() {
            validation.set(RemoteValidationDto::default());
            push_error.set(None);
            return;
        }
        spawn(async move {
            if let Ok(v) = call(ValidateRemote {
                name: n.clone(),
                url: u.clone(),
            })
            .await
            {
                validation.try_set(v);
            }
            let p = p.trim().to_string();
            if p.is_empty() || p == u.trim() {
                push_error.try_set(None);
            } else if let Ok(v) = call(ValidateRemote {
                name: "origin".into(),
                url: p,
            })
            .await
            {
                push_error.try_set(v.url_error);
            }
        });
    });
    (validation, push_error)
}

fn command_add(name: &str, url: &str, push: &str) -> String {
    let mut out = format!("git remote add {name} {url}");
    let push = push.trim();
    if !push.is_empty() && push != url.trim() {
        out.push_str(&format!("\ngit remote set-url --push {name} {push}"));
    }
    out
}

/// Añadir un remoto: nombre + URL(s) → resumen con comando equivalente.
#[component]
pub fn RemoteAddWizard(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let name = RwSignal::new(String::new());
    let url = RwSignal::new(String::new());
    let push = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let (validation, push_error) = remote_validation(name, url, push);

    let command = move || command_add(&name.get(), &url.get(), &push.get());
    let can_next = move || {
        step.get() == 1
            || (validation.get().valid
                && push_error.get().is_none()
                && !name.get().trim().is_empty()
                && !url.get().trim().is_empty())
    };

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let n = name.get_untracked().trim().to_string();
        let u = url.get_untracked().trim().to_string();
        let p = push.get_untracked().trim().to_string();
        spawn(async move {
            match call(AddRemote {
                repo,
                name: n.clone(),
                url: u,
                push_url: (!p.is_empty()).then_some(p),
            })
            .await
            {
                Ok(()) => {
                    store.success(tf("wizard.remote_added", &[("name", n.clone())]), None);
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => store.report(&e, &t("wizard.remote_add_failed")),
            }
            busy.try_set(false);
        });
    };

    let first = move || {
        view! {
            <Field
                label=move || t("wizard.remote_name")
                help=move || t("wizard.remote_name_help")
                error=Signal::derive(move || validation.get().name_error)
            >
                <input
                    class="input mono"
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                    placeholder="origin"
                    autofocus
                    aria-label=move || t("wizard.remote_name")
                />
            </Field>
            <Field
                label=move || t("wizard.remote_fetch_url")
                help=move || t("wizard.remote_fetch_help")
                error=Signal::derive(move || validation.get().url_error)
            >
                <input
                    class="input mono"
                    prop:value=move || url.get()
                    on:input=move |e| url.set(event_target_value(&e))
                    placeholder="https://github.com/usuario/repo.git"
                    aria-label=move || t("wizard.remote_fetch_url")
                />
            </Field>
            <Field
                label=move || t("wizard.remote_push_url")
                help=move || t("wizard.remote_push_help")
                error=push_error
            >
                <input
                    class="input mono"
                    prop:value=move || push.get()
                    on:input=move |e| push.set(event_target_value(&e))
                    placeholder="git@github.com:usuario/repo.git"
                    aria-label=move || t("wizard.remote_push_url")
                />
            </Field>
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    let second = move || {
        view! {
            <ul class="summary-list">
                <li>{move || t("wizard.remote_summary_name")} <span class="mono">{move || name.get()}</span></li>
                <li>{move || t("wizard.remote_summary_fetch")} <span class="mono">{move || url.get()}</span></li>
                <li>
                    {move || t("wizard.remote_summary_push")}
                    <span class="mono">
                        {move || {
                            let p = push.get();
                            if p.trim().is_empty() { url.get() } else { p }
                        }}
                    </span>
                </li>
            </ul>
            <Callout kind="info">
                {move || t("wizard.remote_save_hint")}
            </Callout>
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    view! {
        <Wizard
            title=move || t("wizard.remote_title")
            steps=vec![ts("wizard.step_data"), ts("wizard.step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    step.set(1);
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || !can_next())
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("wizard.review") } else { t("wizard.remote_title") })
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || if step.get() == 0 { first() } else { second() }}
        </Wizard>
    }
}

/// Editar nombre y URLs de un remoto existente.
#[component]
pub fn RemoteEditWizard(
    repo: String,
    remote: RemoteDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let original = StoredValue::new(remote);
    let step = RwSignal::new(0usize);
    let name = RwSignal::new(original.get_value().name.clone());
    let url = RwSignal::new(original.get_value().fetch_url.clone());
    let push = RwSignal::new(original.get_value().push_url.clone());
    let busy = RwSignal::new(false);
    let (validation, push_error) = remote_validation(name, url, push);

    let changed = move || {
        let o = original.get_value();
        name.get().trim() != o.name
            || url.get().trim() != o.fetch_url
            || push.get().trim() != o.push_url
    };
    let command = move || {
        let o = original.get_value();
        let mut lines = Vec::new();
        if name.get().trim() != o.name {
            lines.push(format!(
                "git remote rename {} {}",
                o.name,
                name.get().trim()
            ));
        }
        if url.get().trim() != o.fetch_url || push.get().trim() != o.push_url {
            lines.push(format!(
                "git remote set-url {} {}",
                name.get().trim(),
                url.get().trim()
            ));
            let p = push.get().trim().to_string();
            if p.is_empty() || p != url.get().trim() {
                let target = if p.is_empty() {
                    url.get().trim().to_string()
                } else {
                    p
                };
                lines.push(format!(
                    "git remote set-url --push {} {}",
                    name.get().trim(),
                    target
                ));
            }
        }
        if lines.is_empty() {
            "git remote -v".into()
        } else {
            lines.join("\n")
        }
    };
    let can_next = move || {
        step.get() == 1
            || (validation.get().valid
                && push_error.get().is_none()
                && changed()
                && !name.get().trim().is_empty()
                && !url.get().trim().is_empty())
    };

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let o = original.get_value();
        let n = name.get_untracked().trim().to_string();
        let u = url.get_untracked().trim().to_string();
        let p = push.get_untracked().trim().to_string();
        spawn(async move {
            let renamed = n != o.name;
            if renamed
                && let Err(e) = call(RenameRemote {
                    repo: repo.clone(),
                    from: o.name.clone(),
                    to: n.clone(),
                })
                .await
            {
                store.report(&e, &t("wizard.remote_rename_failed"));
                busy.try_set(false);
                return;
            }
            if (u != o.fetch_url || p != o.push_url)
                && let Err(e) = call(SetRemoteUrl {
                    repo,
                    name: n.clone(),
                    fetch_url: u,
                    push_url: (!p.is_empty()).then_some(p),
                })
                .await
            {
                store.report(&e, &t("wizard.remote_url_failed"));
                busy.try_set(false);
                return;
            }
            store.success(tf("wizard.remote_updated", &[("name", n.clone())]), None);
            on_done.run(());
            on_close.run(());
            busy.try_set(false);
        });
    };

    let first = move || {
        view! {
            <Field
                label=move || t("wizard.remote_name")
                error=Signal::derive(move || validation.get().name_error)
            >
                <input
                    class="input mono"
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                    aria-label=move || t("wizard.remote_name")
                />
            </Field>
            <Field
                label=move || t("wizard.remote_fetch_url")
                error=Signal::derive(move || validation.get().url_error)
            >
                <input
                    class="input mono"
                    prop:value=move || url.get()
                    on:input=move |e| url.set(event_target_value(&e))
                    aria-label=move || t("wizard.remote_fetch_url")
                />
            </Field>
            <Field
                label=move || t("wizard.remote_edit_push")
                help=move || t("wizard.remote_edit_push_help")
                error=push_error
            >
                <input
                    class="input mono"
                    prop:value=move || push.get()
                    on:input=move |e| push.set(event_target_value(&e))
                    aria-label=move || t("wizard.remote_push_url")
                />
            </Field>
            {move || (!changed()).then(|| view! {
                <Callout kind="info">{move || t("wizard.remote_nothing_changed")}</Callout>
            })}
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    let second = move || {
        view! {
            <ul class="summary-list">
                <li>{move || t("wizard.remote_summary_name")} <span class="mono">{move || name.get()}</span></li>
                <li>{move || t("wizard.remote_summary_fetch")} <span class="mono">{move || url.get()}</span></li>
                <li>{move || t("wizard.remote_summary_push")} <span class="mono">{move || push.get()}</span></li>
            </ul>
            <Callout kind="info">
                {move || t("wizard.remote_rename_hint")}
            </Callout>
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    view! {
        <Wizard
            title=move || tf("wizard.remote_edit_title", &[("name", original.get_value().name)])
            steps=vec![ts("wizard.step_data"), ts("wizard.step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    step.set(1);
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || !can_next())
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("wizard.review") } else { t("wizard.remote_save_changes") })
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || if step.get() == 0 { first() } else { second() }}
        </Wizard>
    }
}

/// Borrar un remoto: aviso de qué desaparece y confirmación escribiendo su nombre.
#[component]
pub fn RemoteDeleteWizard(
    repo: String,
    remote: RemoteDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let remote = StoredValue::new(remote);
    let step = RwSignal::new(0usize);
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);

    let name = move || remote.get_value().name.clone();
    let confirm_ok = move || typed.get().trim() == name();
    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let n = name();
        spawn(async move {
            match call(RemoveRemote {
                repo,
                name: n.clone(),
            })
            .await
            {
                Ok(()) => {
                    store.success(tf("wizard.remote_deleted", &[("name", n.clone())]), None);
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => store.report(&e, &t("wizard.remote_delete_failed")),
            }
            busy.try_set(false);
        });
    };

    let first = move || {
        view! {
            <ul class="summary-list">
                <li>{move || t("wizard.remote_summary_remote")} <strong>{name()}</strong></li>
                <li>{move || t("wizard.remote_summary_fetch")} <span class="mono">{remote.get_value().fetch_url}</span></li>
                <li>{move || t("wizard.remote_summary_push")} <span class="mono">{remote.get_value().push_url}</span></li>
            </ul>
            <Callout kind="danger">
                <strong>{move || t("wizard.remote_delete_config")}</strong>
                {move || t("wizard.remote_delete_config_hint")}
            </Callout>
            <CommandPreview>{format!("git remote remove {}", name())}</CommandPreview>
        }
        .into_any()
    };

    let second = move || {
        view! {
            <Callout kind="danger">
                {move || t("wizard.remote_delete_undo")}
            </Callout>
            <CommandPreview>{format!("git remote remove {}", name())}</CommandPreview>
            <Field label=move || tf("wizard.remote_delete_confirm", &[("name", name())])>
                <input
                    class="input mono"
                    prop:value=move || typed.get()
                    on:input=move |e| typed.set(event_target_value(&e))
                    autofocus
                    aria-label=move || t("wizard.remote_delete_confirm_aria")
                />
            </Field>
        }
        .into_any()
    };

    view! {
        <Wizard
            title=move || tf("wizard.remote_delete_title", &[("name", name())])
            steps=vec![ts("wizard.step_review"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    step.set(1);
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || step.get() == 1 && !confirm_ok())
            next_danger=Signal::derive(move || step.get() == 1)
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("wizard.review") } else { t("wizard.remote_delete_action") })
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || if step.get() == 0 { first() } else { second() }}
        </Wizard>
    }
}
