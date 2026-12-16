//! F-44.1: Herramientas → Engram. Memoria de agentes de IA del proyecto (solo lectura).
//!
//! Buscador (Enter), «Este proyecto / Todos los proyectos», lista de observaciones y detalle con
//! las secciones Qué / Por qué / Dónde / Aprendido. Sin Engram explica qué es y lleva a Ajustes →
//! Software de terceros; con Engram parado ofrece iniciarlo.

use arka_contract::{
    EngramObservationDto, EngramObservations, EngramStart, EngramStatus, EngramStatusDto,
    OpenExternal,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, Empty, ErrorState, ViewHeader};
use crate::engram_view::{content_sections, keep_selection, kind_tone, short_date};
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::screens::github::MarkdownBody;
use crate::store::{Store, ToastKind};
use crate::util::{spawn, use_async};

const ENGRAM_URL: &str = "https://github.com/Gentleman-Programming/engram";

#[component]
pub fn RepoEngramView(repo: String) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let status = use_async(move || {
        call(EngramStatus {
            repo: Some(path.get_value()),
        })
    });
    let all_projects = RwSignal::new(false);
    let draft = RwSignal::new(String::new());
    let query = RwSignal::new(String::new());
    let selected = RwSignal::new(None::<i64>);
    let starting = RwSignal::new(false);

    let running = move || status.data.with(|s| s.as_ref().map(|s| s.running));
    let observations = use_async(move || {
        // Se repite al cambiar el estado (p. ej. tras iniciar Engram), el ámbito o la búsqueda.
        let ready = running() == Some(true);
        let request = EngramObservations {
            repo: Some(path.get_value()),
            all_projects: all_projects.get(),
            query: Some(query.get()),
            limit: 0,
        };
        async move {
            if !ready {
                return Ok(Vec::new());
            }
            call(request).await
        }
    });
    Effect::new(move |_| {
        observations.data.with(|list| {
            if let Some(list) = list {
                selected.set(keep_selection(selected.get_untracked(), list));
            }
        });
    });

    let refresh = move |_| {
        status.reload();
        observations.reload();
    };
    let start = move |_| {
        starting.set(true);
        spawn(async move {
            match call(EngramStart).await {
                Ok(()) => status.reload(),
                Err(e) => store.toast(ToastKind::Error, t("engram.start_failed"), Some(e.message)),
            }
            starting.set(false);
        });
    };
    let open_docs = move |_| {
        spawn(async move {
            let _ = call(OpenExternal {
                url: ENGRAM_URL.into(),
            })
            .await;
        });
    };

    let status_chip = move || {
        status.data.with(|s| {
            s.as_ref().map(|s| {
                let (tone, label) = status_label(s);
                view! { <span class=format!("health-pill {tone} engram-status")>{label}</span> }
            })
        })
    };

    let body = move || {
        if let Some(error) = status.error.get() {
            return view! {
                <ErrorState
                    title=move || t("engram.status_failed")
                    error=error
                    on_retry=move |()| status.reload()
                />
            }
            .into_any();
        }
        let Some(current) = status.data.get() else {
            return view! { <Empty title=move || t("engram.loading") /> }.into_any();
        };
        if !current.installed {
            return view! {
                <Empty title=move || t("engram.not_installed_title") icon="brain-circuit">
                    <p class="muted engram-explain">{move || t("engram.not_installed_hint")}</p>
                    <div class="row engram-empty-actions">
                        <button
                            class="btn primary engram-open-third-party"
                            type="button"
                            on:click=move |_| store.open_settings("third-party")
                        >
                            <Icon name="package" />
                            {move || t("engram.open_third_party")}
                        </button>
                        <button class="btn ghost" type="button" on:click=open_docs>
                            <Icon name="external" />
                            {move || t("engram.docs")}
                        </button>
                    </div>
                </Empty>
            }
            .into_any();
        }
        if !current.running {
            return view! {
                <div class="engram-stopped">
                    <Callout kind="warn">
                        <strong>{move || t("engram.stopped_title")}</strong>
                        " "
                        {move || t("engram.stopped_hint")}
                    </Callout>
                    <button
                        class="btn primary engram-start"
                        type="button"
                        disabled=move || starting.get()
                        on:click=start
                    >
                        <Icon name="play" />
                        {move || if starting.get() { t("engram.starting") } else { t("engram.start") }}
                    </button>
                </div>
            }
            .into_any();
        }
        view! {
            <div class="engram-toolbar">
                <label class="engram-search">
                    <span class="engram-search-icon" aria-hidden="true"><Icon name="search" /></span>
                    <input
                        class="input engram-search-input"
                        type="search"
                        placeholder=move || t("engram.search_placeholder")
                        aria-label=move || t("engram.search_placeholder")
                        prop:value=move || draft.get()
                        on:input=move |e| draft.set(event_target_value(&e))
                        on:keydown=move |e: web_sys::KeyboardEvent| {
                            if e.key() == "Enter" {
                                e.prevent_default();
                                query.set(draft.get_untracked().trim().to_string());
                            } else if e.key() == "Escape" && !draft.get_untracked().is_empty() {
                                draft.set(String::new());
                                query.set(String::new());
                            }
                        }
                    />
                </label>
                <div class="segmented engram-scope" role="radiogroup" aria-label=move || t("engram.scope")>
                    <ScopeOption all=false current=all_projects label=move || t("engram.scope_project") />
                    <ScopeOption all=true current=all_projects label=move || t("engram.scope_all") />
                </div>
            </div>
            <div class="engram-split">
                <ObservationList list=observations.data error=observations.error selected=selected all=all_projects on_retry=move |()| observations.reload() />
                <ObservationDetail
                    selected=Signal::derive(move || {
                        let id = selected.get()?;
                        observations.data.with(|l| l.as_ref()?.iter().find(|o| o.id == id).cloned())
                    })
                />
            </div>
        }
        .into_any()
    };

    view! {
        <div class="engram-view">
            <ViewHeader
                title=move || t("engram.title")
                description=Signal::derive(move || {
                    Some(match status.data.get().and_then(|s| s.project) {
                        Some(project) => tf("engram.description_project", &[("project", project)]),
                        None => t("engram.description"),
                    })
                })
                icon="brain-circuit"
                class="engram-head"
                status=ViewFn::from(status_chip)
            >
                <button
                    class="btn ghost sm engram-refresh"
                    type="button"
                    aria-label=move || t("common.refresh")
                    title=move || t("common.refresh")
                    on:click=refresh
                >
                    <Icon name="refresh" />
                </button>
            </ViewHeader>
            {body}
        </div>
    }
}

/// Chip de estado de la cabecera.
fn status_label(s: &EngramStatusDto) -> (&'static str, String) {
    match (s.installed, s.running) {
        (false, _) => ("warn", t("engram.chip_missing")),
        (true, false) => ("warn", t("engram.chip_stopped")),
        (true, true) => (
            "ok",
            match &s.version {
                Some(v) if !v.is_empty() => {
                    tf("engram.chip_running_version", &[("version", v.clone())])
                }
                _ => t("engram.chip_running"),
            },
        ),
    }
}

#[component]
fn ScopeOption(
    all: bool,
    current: RwSignal<bool>,
    #[prop(into)] label: Signal<String>,
) -> impl IntoView {
    view! {
        <button
            class="segmented-option"
            type="button"
            role="radio"
            aria-checked=move || (current.get() == all).to_string()
            on:click=move |_| current.set(all)
        >
            {move || label.get()}
        </button>
    }
}

#[component]
fn ObservationList(
    list: RwSignal<Option<Vec<EngramObservationDto>>>,
    error: RwSignal<Option<arka_contract::ErrorDto>>,
    selected: RwSignal<Option<i64>>,
    all: RwSignal<bool>,
    #[prop(into)] on_retry: Callback<()>,
) -> impl IntoView {
    view! {
        <div class="engram-list-pane">
            {move || {
                if let Some(error) = error.get() {
                    return view! {
                        <ErrorState title=move || t("engram.list_failed") error=error on_retry=on_retry compact=true />
                    }
                    .into_any();
                }
                list.with(|l| match l {
                    None => view! { <Empty title=move || t("engram.loading") /> }.into_any(),
                    Some(items) if items.is_empty() => view! {
                        <Empty title=move || t("engram.empty_title") icon="brain-circuit">
                            <p class="muted">{move || t("engram.empty_hint")}</p>
                        </Empty>
                    }
                    .into_any(),
                    Some(items) => view! {
                        <ul class="engram-list" aria-label=move || t("engram.list_aria")>
                            {items
                                .iter()
                                .map(|o| {
                                    let id = o.id;
                                    let kind = o.kind.clone();
                                    let project = o.project.clone().filter(|_| all.get_untracked());
                                    view! {
                                        <li>
                                            <button
                                                class="engram-row"
                                                class:current=move || selected.get() == Some(id)
                                                type="button"
                                                aria-current=move || (selected.get() == Some(id)).then_some("true")
                                                on:click=move |_| selected.set(Some(id))
                                            >
                                                <span class="engram-row-head">
                                                    <span class=format!("engram-kind {}", kind_tone(&kind))>{kind.clone()}</span>
                                                    <span class="engram-row-title ellipsis" title=o.title.clone()>{o.title.clone()}</span>
                                                </span>
                                                <span class="engram-row-meta muted mono">
                                                    {short_date(&o.created_at)}
                                                    {project.map(|p| format!(" · {p}"))}
                                                </span>
                                            </button>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                    .into_any(),
                })
            }}
        </div>
    }
}

#[component]
fn ObservationDetail(
    #[prop(into)] selected: Signal<Option<EngramObservationDto>>,
) -> impl IntoView {
    view! {
        <article class="engram-detail" aria-live="polite">
            {move || match selected.get() {
                None => view! { <Empty title=move || t("engram.pick") /> }.into_any(),
                Some(o) => {
                    let sections = content_sections(&o.content);
                    let revisions = o.revision_count;
                    view! {
                        <h3 class="engram-detail-title">{o.title.clone()}</h3>
                        <div class="engram-tags">
                            <span class="engram-tag mono">{format!("#{}", o.id)}</span>
                            <span class=format!("engram-kind {}", kind_tone(&o.kind))>{o.kind.clone()}</span>
                            {o.scope.clone().map(|s| view! { <span class="engram-tag scope">{s}</span> })}
                            {o.topic_key.clone().map(|k| view! { <span class="engram-tag topic mono">{k}</span> })}
                            {o.project.clone().map(|p| view! { <span class="engram-tag">{p}</span> })}
                            <span class="engram-tag">
                                {move || tf("engram.revisions", &[("n", revisions.to_string())])}
                            </span>
                            <span class="engram-tag muted">{short_date(&o.created_at)}</span>
                        </div>
                        <div class="engram-content">
                            {if sections.is_empty() {
                                view! { <p class="muted">{move || t("engram.no_content")}</p> }.into_any()
                            } else {
                                sections
                                    .into_iter()
                                    .map(|s| {
                                        let label = s.label;
                                        view! {
                                            <section class="engram-section">
                                                {label.map(|key| view! {
                                                    <span class=format!("engram-section-label {}", key.trim_start_matches("engram.section_"))>
                                                        {move || t(key)}
                                                    </span>
                                                })}
                                                <MarkdownBody body=s.body />
                                            </section>
                                        }
                                    })
                                    .collect_view()
                                    .into_any()
                            }}
                        </div>
                    }
                    .into_any()
                }
            }}
        </article>
    }
}
