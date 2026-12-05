use arka_contract::{
    AiModelDto, AiProviderInfoDto, AiProviderKind, AiSettings, AiSettingsDto, ConfigureProvider,
    ListModels, OpenExternal, TestConnection,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, Field, Wizard};
use crate::i18n::{t, ts};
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

/// F-12.1 Configurar IA: Proveedor → Clave → Modelo → Probar.
#[component]
pub fn AiSetupWizard(#[prop(into)] on_close: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let settings = RwSignal::new(None::<AiSettingsDto>);
    let step = RwSignal::new(0usize);
    let kind = RwSignal::new(AiProviderKind::Openrouter);
    let key = RwSignal::new(String::new());
    let models = RwSignal::new(Vec::<AiModelDto>::new());
    let model = RwSignal::new(String::new());
    let search = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let test = RwSignal::new(None::<(bool, String)>);

    spawn(async move {
        match call(AiSettings).await {
            Ok(s) => {
                if let Some(k) = s.active_provider {
                    kind.try_set(k);
                }
                settings.try_set(Some(s));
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
    let key_ok = Signal::derive(move || {
        let k = key.get();
        let k = k.trim();
        k.starts_with(prefix(kind.get())) && k.len() >= 16
    });
    let can_skip_key = Signal::derive(move || {
        info.with(|i| i.as_ref().is_some_and(|i| i.configured)) && key.with(String::is_empty)
    });
    let current_model = move |i: &Option<AiProviderInfoDto>| {
        i.as_ref()
            .map(|i| i.model.clone().unwrap_or_else(|| i.default_model.clone()))
    };

    let save_key_and_load_models = move || {
        busy.set(true);
        let k = kind.get_untracked();
        let i = info.get_untracked();
        let api_key = Some(key.get_untracked()).filter(|k| !k.is_empty());
        spawn(async move {
            let model_id = current_model(&i).unwrap_or_else(|| "default".into());
            match call(ConfigureProvider {
                kind: k,
                model: model_id,
                api_key,
                activate: true,
            })
            .await
            {
                Ok(()) => {
                    let list = call(ListModels { kind: k }).await.unwrap_or_default();
                    let m = current_model(&i)
                        .or_else(|| list.first().map(|m| m.id.clone()))
                        .unwrap_or_default();
                    models.try_set(list);
                    model.try_set(m);
                    step.try_set(2);
                }
                Err(e) => store.report(&e, "No se pudo guardar la clave"),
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
                activate: true,
            })
            .await
            {
                Ok(()) => call(TestConnection { kind: k }).await,
                Err(e) => Err(e),
            };
            test.try_set(Some(match r {
                Ok(l) => (true, format!("Conexión correcta en {} ms", l.latency_ms)),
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
                        <input type="radio" name="provider" prop:checked=move || kind.get() == pk on:change=move |_| kind.set(pk) />
                        <div class="grow">
                            <div class="row">
                                <strong>{p.label.clone()}</strong>
                                {p.recommended.then(|| view! { <span class="badge up">"Recomendado"</span> })}
                                {p.configured.then(|| view! { <span class="badge">" configurado"</span> })}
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
                    "Consíguela en "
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
                    ". Se guarda cifrada en el llavero de tu sistema y nunca se muestra."
                }
            });
            view! {
                <Field
                    label=format!("Clave API de {}", label())
                    error=Signal::derive(move || {
                        (!key.get().is_empty() && !key_ok.get())
                            .then(|| format!("Las claves de {} empiezan por \"{}\"", label(), prefix(kind.get())))
                    })
                    help=help
                >
                    <input
                        class="input mono"
                        type="password"
                        prop:value=move || key.get()
                        on:input=move |e| key.set(event_target_value(&e))
                        placeholder=move || {
                            if info.with(|i| i.as_ref().is_some_and(|i| i.configured)) {
                                "•••••••• (ya guardada, déjalo vacío para mantenerla)".to_string()
                            } else {
                                format!("{}…", prefix(kind.get()))
                            }
                        }
                        autofocus
                    />
                </Field>
                <Callout kind="info">
                    "Arka solo envía datos a la IA cuando tú lo pides (por ejemplo, al pulsar «Generar con IA»). Los archivos sensibles como "
                    <code>".env"</code>
                    " o claves privadas se excluyen siempre."
                </Callout>
            }
            .into_any()
        }
        2 => view! {
            <Field
                label="Modelo"
                help=move || {
                    let n = models.with(Vec::len);
                    if n > 0 { format!("{n} modelos disponibles") } else { "Escribe el identificador del modelo".to_string() }
                }
            >
                <input class="input mono" prop:value=move || model.get() on:input=move |e| model.set(event_target_value(&e)) />
            </Field>
            <Show when=move || !models.with(Vec::is_empty)>
                <input
                    class="input"
                    placeholder="Buscar modelo… (claude, gpt, gemini, llama)"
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
                                    <span class="muted mono" style="font-size: 11px">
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
                        " Probando conexión con "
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

    view! {
        <Wizard
            title=move || t("wizard.ai_setup_title")
            steps=vec![ts("wizard.step_provider"), ts("wizard.step_api_key"), ts("wizard.step_model"), ts("wizard.step_test")]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            busy=busy
            on_next=move |()| match step.get_untracked() {
                0 => step.set(1),
                1 => save_key_and_load_models(),
                2 => {
                    step.set(3);
                    run_test();
                }
                _ => {
                    store.success(format!("IA conectada: {}", label()), Some(model.get_untracked()));
                    on_close.run(());
                }
            }
            next_disabled=Signal::derive(move || match step.get() {
                1 => !key_ok.get() && !can_skip_key.get(),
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
