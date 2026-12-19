//! F-12: selector rápido de proveedor y modelo de IA donde se usa la IA (mejoras, asistente…).
//!
//! Cambia el modelo del proveedor (y lo activa) con `ConfigureProvider` sin tocar la clave, así que el
//! cambio vale para toda la app, igual que en Ajustes → IA.

use arka_contract::{AiModelDto, AiProviderKind, AiSettings, ConfigureProvider, ListModels};
use leptos::prelude::*;

use crate::ai_setup::{
    PopPlacement, SwitchableProvider, custom_model, filter_models, is_free_model,
    switchable_providers, switcher_placement,
};
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

/// Evento de ventana con el que los selectores abiertos se enteran de un cambio de modelo.
const MODEL_CHANGED: &str = "arka-ai-model-changed";

fn announce_model_changed() {
    if let Some(win) = web_sys::window()
        && let Ok(event) = web_sys::Event::new(MODEL_CHANGED)
    {
        let _ = win.dispatch_event(&event);
    }
}

#[component]
pub fn ModelSwitcher(
    /// Tras cambiar de proveedor o modelo (para recalcular estimaciones, etiquetas…).
    #[prop(optional, into)]
    on_change: Option<Callback<()>>,
    /// Desactiva el cambio (p. ej. con un análisis en curso).
    #[prop(optional, into)]
    disabled: Signal<bool>,
    /// Para barras estrechas: solo el modelo (el proveedor va en el tooltip) y oculto sin IA.
    #[prop(optional)]
    compact: bool,
) -> impl IntoView {
    let store = Store::get();
    let providers = RwSignal::new(Vec::<SwitchableProvider>::new());
    let open = RwSignal::new(false);
    let kind = RwSignal::new(None::<AiProviderKind>);
    let models = RwSignal::new(Vec::<AiModelDto>::new());
    let loading = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let chip = NodeRef::<leptos::html::Button>::new();
    let placement = RwSignal::new(None::<PopPlacement>);

    // Posición fija junto al chip: así no lo recorta el cuerpo con scroll de un diálogo o panel.
    let place = move || {
        let Some(el) = chip.get_untracked() else {
            return;
        };
        let r = el.get_bounding_client_rect();
        let Some(win) = web_sys::window() else {
            return;
        };
        let size =
            |v: Result<wasm_bindgen::JsValue, _>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
        let viewport = (size(win.inner_width()), size(win.inner_height()));
        placement.set(Some(switcher_placement(
            (r.left(), r.top(), r.bottom()),
            viewport,
        )));
    };
    let pop_style = move || {
        placement.get().map_or_else(String::new, |p| {
            let edge = match (p.top, p.bottom) {
                (Some(top), _) => format!("top: {top}px"),
                (None, Some(bottom)) => format!("bottom: {bottom}px"),
                (None, None) => String::new(),
            };
            format!("left: {}px; {edge}; max-height: {}px", p.left, p.max_height)
        })
    };

    let reload = move || {
        spawn(async move {
            if let Ok(s) = call(AiSettings).await {
                let list = switchable_providers(&s);
                kind.try_set(list.iter().find(|p| p.active).map(|p| p.kind));
                providers.try_set(list);
            }
        });
    };
    reload();

    // Si otro selector cambia el modelo, este se pone al día (y avisa a quien lo use).
    let sync = window_event_listener_untyped(MODEL_CHANGED, move |_| {
        reload();
        if let Some(cb) = on_change {
            cb.run(());
        }
    });
    on_cleanup(move || sync.remove());

    let load_models = move |k: AiProviderKind| {
        loading.set(true);
        models.set(Vec::new());
        spawn(async move {
            let list = call(ListModels { kind: k }).await.unwrap_or_default();
            if kind.try_get_untracked().flatten() == Some(k) {
                models.try_set(list);
            }
            loading.try_set(false);
        });
    };

    let current = move || {
        providers.with(|l| {
            kind.get()
                .and_then(|k| l.iter().find(|p| p.kind == k).cloned())
        })
    };
    let active = move || providers.with(|l| l.iter().find(|p| p.active).cloned());

    let toggle = move |_| {
        if open.get_untracked() {
            open.set(false);
            return;
        }
        let Some(a) = active() else {
            store.open_settings("ai");
            return;
        };
        query.set(String::new());
        kind.set(Some(a.kind));
        load_models(a.kind);
        place();
        open.set(true);
    };

    let choose = move |model: String| {
        let Some(k) = kind.get_untracked() else {
            return;
        };
        busy.set(true);
        spawn(async move {
            let r = call(ConfigureProvider {
                kind: k,
                model: model.clone(),
                api_key: None,
                activate: true,
            })
            .await;
            busy.try_set(false);
            match r {
                Ok(()) => {
                    open.try_set(false);
                    store.success(tf("model_switch.changed", &[("model", model)]), None);
                    // Todos los selectores (este incluido) recargan y avisan a su pantalla.
                    announce_model_changed();
                }
                Err(e) => store.report(&e, &t("model_switch.failed")),
            }
        });
    };

    let full_label = move || {
        active().map_or_else(
            || t("model_switch.none"),
            |p| format!("{} · {}", p.label, p.model),
        )
    };
    let chip_label = move || {
        if compact {
            active().map_or_else(|| t("model_switch.none"), |p| p.model)
        } else {
            full_label()
        }
    };

    let list = move || {
        let selected = current().map(|p| p.model).unwrap_or_default();
        let shown = models.with(|m| filter_models(m, &query.get(), &selected));
        if loading.get() {
            return view! {
                <p class="model-switch-empty muted" role="status">
                    <span class="spinner"></span>
                    {move || format!(" {}", t("model_switch.loading"))}
                </p>
            }
            .into_any();
        }
        if shown.is_empty() {
            return view! { <p class="model-switch-empty muted">{move || t("model_switch.no_match")}</p> }
                .into_any();
        }
        shown
            .into_iter()
            .map(|m| {
                let is_current = m.id == selected;
                let free = is_free_model(&m.id);
                let id = m.id.clone();
                let same_name = m.name == m.id;
                view! {
                    <li role="option" aria-selected=is_current.to_string()>
                        <button
                            class=if is_current { "model-switch-item current" } else { "model-switch-item" }
                            type="button"
                            disabled=move || busy.get()
                            on:click=move |_| choose(id.clone())
                        >
                            <span class="model-switch-check" aria-hidden="true">
                                {is_current.then(|| view! { <Icon name="check" /> })}
                            </span>
                            <span class="model-switch-names">
                                <span class="model-switch-name">{m.name.clone()}</span>
                                {(!same_name).then(|| view! { <span class="model-switch-id mono">{m.id.clone()}</span> })}
                            </span>
                            {free.then(|| view! { <span class="badge model-switch-free">{move || t("model_switch.free")}</span> })}
                        </button>
                    </li>
                }
            })
            .collect_view()
            .into_any()
    };

    let custom = move || models.with(|m| custom_model(m, &query.get()));

    view! {
        <div
            class=if compact { "model-switch compact" } else { "model-switch" }
            hidden=move || compact && providers.with(Vec::is_empty)
            on:keydown=move |e| {
                if e.key() == "Escape" && open.get_untracked() {
                    e.stop_propagation();
                    open.set(false);
                }
            }
        >
            <button
                class="model-switch-chip"
                node_ref=chip
                type="button"
                aria-haspopup="dialog"
                aria-expanded=move || open.get().to_string()
                title=move || format!("{} · {}", t("model_switch.title"), full_label())
                disabled=move || disabled.get()
                on:click=toggle
            >
                <Icon name="sparkle" />
                <span class="model-switch-label ellipsis">{chip_label}</span>
                <Icon name="chevron-down" />
            </button>
            <Show when=move || open.get()>
                <div class="model-switch-backdrop" on:click=move |_| open.set(false)></div>
                <div class="model-switch-pop" role="dialog" aria-label=move || t("model_switch.title") style=pop_style>
                    <Show when=move || providers.with(|l| l.len() > 1)>
                        <div class="model-switch-providers" role="group" aria-label=move || t("model_switch.provider")>
                            {move || {
                                providers
                                    .get()
                                    .into_iter()
                                    .map(|p| {
                                        let k = p.kind;
                                        view! {
                                            <button
                                                class=move || if kind.get() == Some(k) { "btn sm active" } else { "btn sm ghost" }
                                                type="button"
                                                aria-pressed=move || (kind.get() == Some(k)).to_string()
                                                on:click=move |_| {
                                                    kind.set(Some(k));
                                                    load_models(k);
                                                }
                                            >
                                                {p.label.clone()}
                                            </button>
                                        }
                                    })
                                    .collect_view()
                            }}
                        </div>
                    </Show>
                    <input
                        class="input model-switch-search"
                        type="search"
                        placeholder=move || t("model_switch.search")
                        aria-label=move || t("model_switch.search")
                        prop:value=move || query.get()
                        on:input=move |e| query.set(event_target_value(&e))
                        on:keydown=move |e| {
                            if e.key() == "Enter" && let Some(id) = custom() {
                                choose(id);
                            }
                        }
                        autofocus
                    />
                    <ul class="model-switch-list" role="listbox" aria-label=move || t("model_switch.models")>
                        {list}
                    </ul>
                    {move || custom().map(|id| {
                        let use_id = id.clone();
                        view! {
                            <button
                                class="btn sm model-switch-custom"
                                type="button"
                                disabled=move || busy.get()
                                on:click=move |_| choose(use_id.clone())
                            >
                                <Icon name="plus" />
                                {tf("model_switch.use_custom", &[("model", id)])}
                            </button>
                        }
                    })}
                    <p class="model-switch-foot muted">
                        <span>{move || t("model_switch.global")}</span>
                        <button
                            class="model-switch-link"
                            type="button"
                            on:click=move |_| {
                                open.set(false);
                                store.open_settings("ai");
                            }
                        >
                            {move || t("model_switch.settings")}
                        </button>
                    </p>
                </div>
            </Show>
        </div>
    }
}
