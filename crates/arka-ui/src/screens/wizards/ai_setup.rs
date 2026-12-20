use arka_contract::{
    AiModelDto, AiProviderInfoDto, AiProviderKind, AiSettings, AiSettingsDto, ConfigureProvider,
    ListModels, OpenExternal, TestConnection,
};
use leptos::prelude::*;

use crate::ai_setup::{STEP_KEY, wizard_start};
use crate::components::ui::{Callout, Field, Wizard};
use crate::i18n::{t, tf, tp, ts};
use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

fn prefix(kind: AiProviderKind) -> &'static str {
    match kind {
        AiProviderKind::Openrouter => "sk-or-",
        AiProviderKind::Anthropic => "sk-ant-",
        AiProviderKind::Openai => "sk-",
    }
}

/// Lo único que la interfaz recuerda de la clave sin retenerla: `(vacía, válida para el proveedor)`.
fn key_flags(kind: AiProviderKind, raw: &str) -> (bool, bool) {
    let k = raw.trim();
    (raw.is_empty(), k.starts_with(prefix(kind)) && k.len() >= 16)
}

/// F-12.1 Configurar IA: Proveedor → Clave → Modelo → Probar.
#[component]
pub fn AiSetupWizard(#[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let settings = RwSignal::new(None::<AiSettingsDto>);
    let step = RwSignal::new(0usize);
    let kind = RwSignal::new(AiProviderKind::Openrouter);
    // #413: la clave no vive en ninguna señal reactiva: se lee del <input> solo al guardar y se
    // borra en cuanto se guarda o se cierra. De ella solo se recuerda si está vacía o es válida.
    let key_input = NodeRef::<leptos::html::Input>::new();
    let key_empty = RwSignal::new(true);
    let key_ok = RwSignal::new(false);
    let reset_key = move || {
        if let Some(Some(input)) = key_input.try_get_untracked() {
            input.set_value("");
        }
        key_empty.try_set(true);
        key_ok.try_set(false);
    };
    let models = RwSignal::new(Vec::<AiModelDto>::new());
    let model = RwSignal::new(String::new());
    let search = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let test = RwSignal::new(None::<(bool, String)>);
    // Editar un proveedor no lo activa si ya hay otro activo (F-12.1).
    let activate = RwSignal::new(true);
    let edit = store.ai_wizard_edit.get_untracked();
    // La clave solo vive en el <input> mientras se teclea: se borra al guardarla y al cerrar.
    on_cleanup(reset_key);

    spawn(async move {
        match call(AiSettings).await {
            Ok(s) => {
                let start = wizard_start(&s, edit);
                kind.try_set(start.kind);
                activate.try_set(start.activate);
                settings.try_set(Some(s));
                step.try_set(start.step);
            }
            Err(e) => store.report(&e, &t("common.error")),
        }
    });

    let info = Memo::new(move |_| {
        let k = kind.get();
        settings.with(|s| {
            s.as_ref()
                .and_then(|s| s.providers.iter().find(|p| p.kind == k).cloned())
        })
    });
    let label = move || info.with(|i| i.as_ref().map(|i| i.label.clone()).unwrap_or_default());
    let key_error = Signal::derive(move || !key_empty.get() && !key_ok.get());
    let can_skip_key = Signal::derive(move || {
        info.with(|i| i.as_ref().is_some_and(|i| i.configured)) && key_empty.get()
    });
    let current_model = move |i: &Option<AiProviderInfoDto>| {
        i.as_ref()
            .map(|i| i.model.clone().unwrap_or_else(|| i.default_model.clone()))
    };

    let save_key_and_load_models = move || {
        busy.set(true);
        let k = kind.get_untracked();
        let i = info.get_untracked();
        let api_key = key_input
            .get_untracked()
            .map(|input| input.value())
            .filter(|k| !k.is_empty());
        spawn(async move {
            let model_id = current_model(&i).unwrap_or_else(|| "default".into());
            match call(ConfigureProvider {
                kind: k,
                model: model_id,
                api_key,
                activate: activate.get_untracked(),
            })
            .await
            {
                Ok(()) => {
                    // Ya está en el llavero: se borra del <input> y no se guarda en la interfaz.
                    reset_key();
                    settings.try_update(|s| {
                        if let Some(p) = s
                            .as_mut()
                            .and_then(|s| s.providers.iter_mut().find(|p| p.kind == k))
                        {
                            p.configured = true;
                        }
                    });
                    let list = match call(ListModels { kind: k }).await {
                        Ok(list) => list,
                        Err(e) => {
                            store.report(&e, &t("wizard.ai_models_failed"));
                            Vec::new()
                        }
                    };
                    let m = current_model(&i)
                        .or_else(|| list.first().map(|m| m.id.clone()))
                        .unwrap_or_default();
                    models.try_set(list);
                    model.try_set(m);
                    step.try_set(2);
                }
                Err(e) => store.report(&e, &t("wizard.ai_save_failed")),
            }
            busy.try_set(false);
        });
    };

    let run_test = move || {
        busy.set(true);
        test.set(None);
        let k = kind.get_untracked();
        let m = model.get_untracked();
        spawn(async move {
            let r = match call(ConfigureProvider {
                kind: k,
                model: m,
                api_key: None,
                activate: activate.get_untracked(),
            })
            .await
            {
                Ok(()) => call(TestConnection { kind: k }).await,
                Err(e) => Err(e),
            };
            test.try_set(Some(match r {
                Ok(l) => (
                    true,
                    tf(
                        "wizard.ai_connection_ok",
                        &[("ms", l.latency_ms.to_string())],
                    ),
                ),
                Err(e) => (false, e.message),
            }));
            busy.try_set(false);
        });
    };

    let filtered = move || {
        let s = search.get().to_lowercase();
        models.with(|m| {
            m.iter()
                .filter(|m| {
                    s.is_empty() || format!("{} {}", m.id, m.name).to_lowercase().contains(&s)
                })
                .take(200)
                .cloned()
                .collect::<Vec<_>>()
        })
    };

    let providers_step = move || {
        settings
            .get()
            .map(|s| s.providers)
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                let pk = p.kind;
                view! {
                    <label class=move || if kind.get() == pk { "choice selected" } else { "choice" }>
                        <input type="radio" name="provider" prop:checked=move || kind.get() == pk on:change=move |_| {
                            kind.set(pk);
                            activate.set(true);
                            reset_key();
                        } />
                        <div class="grow">
                            <div class="row">
                                <strong>{p.label.clone()}</strong>
                                {p.recommended.then(|| view! { <span class="badge up">{move || t("settings.ai_recommended")}</span> })}
                                {p.configured.then(|| view! { <span class="badge">" " {move || t("wizard.ai_configured")}</span> })}
                            </div>
                            <div class="muted">{p.description.clone()}</div>
                        </div>
                    </label>
                }
            })
            .collect_view()
    };

    let body = move || {
        match step.get() {
        0 => view! { <div class="col">{providers_step}</div> }.into_any(),
        1 => {
            let help = ViewFn::from(move || {
                let url = info.with(|i| i.as_ref().map(|i| i.key_url.clone()).unwrap_or_default());
                let target = url.clone();
                view! {
                    {move || t("wizard.ai_key_help")}
                    <a
                        href="#"
                        on:click=move |e| {
                            e.prevent_default();
                            let url = target.clone();
                            if !url.is_empty() {
                                spawn(async move {
                                    let _ = call(OpenExternal { url }).await;
                                });
                            }
                        }
                    >
                        {url}
                    </a>
                    {move || t("wizard.ai_key_help_suffix")}
                }
            });
            view! {
                <Field
                    label=move || tf("wizard.ai_key_label", &[("provider", label())])
                    error=Signal::derive(move || {
                        key_error
                            .get()
                            .then(|| tf("wizard.ai_key_prefix", &[("provider", label()), ("prefix", prefix(kind.get()).to_string())]))
                    })
                    help=help
                >
                    <input
                        node_ref=key_input
                        class="input mono"
                        type="password"
                        on:input=move |e| {
                            let (empty, ok) = key_flags(kind.get_untracked(), &event_target_value(&e));
                            key_empty.set(empty);
                            key_ok.set(ok);
                        }
                        placeholder=move || {
                            if info.with(|i| i.as_ref().is_some_and(|i| i.configured)) {
                                t("wizard.ai_key_saved_placeholder")
                            } else {
                                format!("{}…", prefix(kind.get()))
                            }
                        }
                        autofocus
                    />
                </Field>
                <Callout kind="info">
                    {move || t("wizard.ai_privacy")}
                    <code>".env"</code>
                    {move || t("wizard.ai_privacy_suffix")}
                </Callout>
            }
            .into_any()
        }
        2 => view! {
            <Field
                label=move || t("settings.ai_model_label")
                help=move || {
                    let n = models.with(Vec::len);
                    if n > 0 { tp("wizard.ai_models_one", "wizard.ai_models_many", n) } else { t("wizard.ai_model_placeholder") }
                }
            >
                <input class="input mono" prop:value=move || model.get() on:input=move |e| model.set(event_target_value(&e)) />
            </Field>
            <Show when=move || !models.with(Vec::is_empty)>
                <input
                    class="input"
                    placeholder=move || t("wizard.ai_model_search")
                    prop:value=move || search.get()
                    on:input=move |e| search.set(event_target_value(&e))
                />
                <div style="max-height: 240px; overflow: auto; border: 1px solid var(--border); border-radius: 6px">
                    <For
                        each=filtered
                        key=|m| m.id.clone()
                        children=move |m| {
                            let id = m.id.clone();
                            let id_sel = m.id.clone();
                            view! {
                                <div
                                    class=move || if model.with(|x| *x == id_sel) { "file-row selected" } else { "file-row" }
                                    on:click=move |_| model.set(id.clone())
                                >
                                    <span class="grow ellipsis">{m.name.clone()}</span>
                                    <span class="muted mono text-xs">
                                        {m.id.clone()}
                                    </span>
                                </div>
                            }
                        }
                    />
                </div>
            </Show>
        }
        .into_any(),
        _ => view! {
            <div class="col">
                <Show when=move || busy.get()>
                    <div class="row">
                        <span class="spinner"></span>
                        {move || t("wizard.ai_testing")}
                        {label}
                        "…"
                    </div>
                </Show>
                {move || {
                    test.get()
                        .map(|(ok, text)| {
                            view! {
                                <Callout kind=if ok { "info" } else { "danger" }>
                                    {text}
                                </Callout>
                                {(!ok)
                                    .then(|| {
                                        view! {
                                            <button class="btn" on:click=move |_| run_test()>
                                                "Reintentar"
                                            </button>
                                        }
                                    })}
                            }
                        })
                }}
            </div>
        }
        .into_any(),
    }
    };

    let close = Callback::new(move |()| {
        reset_key();
        on_close.run(());
    });

    view! {
        <Wizard
            title=move || t("wizard.ai_setup_title")
            steps=vec![ts("wizard.step_provider"), ts("wizard.step_api_key"), ts("wizard.step_model"), ts("wizard.step_test")]
            step=step
            on_close=close
            on_back=move |()| {
                if step.get_untracked() == STEP_KEY {
                    reset_key();
                }
                step.update(|s| *s = s.saturating_sub(1))
            }
            busy=busy
            on_next=move |()| match step.get_untracked() {
                0 => step.set(STEP_KEY),
                STEP_KEY => save_key_and_load_models(),
                2 => {
                    step.set(3);
                    run_test();
                }
                _ => {
                    store.success(tf("wizard.ai_connected", &[("provider", label())]), Some(model.get_untracked()));
                    close.run(());
                }
            }
            next_disabled=Signal::derive(move || match step.get() {
                STEP_KEY => !key_ok.get() && !can_skip_key.get(),
                2 => model.get().trim().is_empty(),
                3 => !test.get().is_some_and(|t| t.0),
                _ => false,
            })
            next_label=Signal::derive(move || (step.get() == 3).then(|| t("wizard.finish")))
        >
            {body}
        </Wizard>
    }
}
