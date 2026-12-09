//! F-21: pestaña «Memoria» del repositorio (índice de contexto y servidor MCP).

use std::time::Duration;

use arka_contract::{
    ConfidenceDto, ContextEvalReportDto, DoctorSeverityDto, McpClientConfigDto, McpConfigureClient,
    McpRevokeClient, McpStart, McpStatus, McpStatusDto, McpStop, MemoryConsumerDto,
    MemoryConsumers, MemoryDelete, MemoryDeletePreview, MemoryDeletePreviewDto, MemoryDoctor,
    MemoryDoctorDto, MemoryEval, MemoryGc, MemoryIndexNow, MemoryPause, MemoryPhaseDto,
    MemoryRepoMap, MemoryResume, MemorySearch, MemorySearchDto, MemorySetEnabled, MemoryStatus,
    MemorySymbol, MemorySymbolDto, Message, RepoMapSymbolDto,
};
use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use crate::components::ui::{Callout, Dialog, Field, Wizard};
use crate::format::format_size;
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::memory_graph;
use crate::store::Store;
use crate::util::{format_date, spawn, use_async};

use super::memory_stage::{MemoryFeed, MemoryStage, Timeline, drive};

/// Pestañas de la columna derecha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AsideTab {
    Activity,
    Symbols,
    Map,
    Mcp,
}

/// Nombre corto del repositorio (última parte de la ruta).
fn repo_name(path: &str) -> String {
    path.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_string()
}

/// Lanza un command y refresca lo que indique `on_ok`, con toast de éxito y error.
fn run_command<M, F>(
    msg: M,
    id: &'static str,
    busy: RwSignal<Option<&'static str>>,
    store: Store,
    success: String,
    failure: String,
    on_ok: F,
) where
    M: Message + 'static,
    M::Output: 'static,
    F: FnOnce(M::Output) + 'static,
{
    busy.set(Some(id));
    spawn(async move {
        match call(msg).await {
            Ok(output) => {
                store.success(success, None);
                on_ok(output);
            }
            Err(e) => store.report(&e, &failure),
        }
        busy.try_set(None);
    });
}

fn phase_label(phase: MemoryPhaseDto) -> String {
    match phase {
        MemoryPhaseDto::Idle => t("memory.phase.idle"),
        MemoryPhaseDto::Scanning => t("memory.phase.scanning"),
        MemoryPhaseDto::Extracting => t("memory.phase.extracting"),
        MemoryPhaseDto::Linking => t("memory.phase.linking"),
        MemoryPhaseDto::Persisting => t("memory.phase.persisting"),
        MemoryPhaseDto::Paused => t("memory.phase.paused"),
        MemoryPhaseDto::Disabled => t("memory.phase.disabled"),
        MemoryPhaseDto::Error => t("memory.phase.error"),
    }
}

fn confidence_label(confidence: ConfidenceDto) -> String {
    match confidence {
        ConfidenceDto::Extracted => t("memory.confidence.extracted"),
        ConfidenceDto::Inferred => t("memory.confidence.inferred"),
        ConfidenceDto::Ambiguous => t("memory.confidence.ambiguous"),
    }
}

fn confidence_class(confidence: ConfidenceDto) -> &'static str {
    match confidence {
        ConfidenceDto::Extracted => "memory-badge extracted",
        ConfidenceDto::Inferred => "memory-badge inferred",
        ConfidenceDto::Ambiguous => "memory-badge ambiguous",
    }
}

fn severity_label(severity: DoctorSeverityDto) -> String {
    match severity {
        DoctorSeverityDto::Ok => t("memory.severity.ok"),
        DoctorSeverityDto::Info => t("memory.severity.info"),
        DoctorSeverityDto::Warning => t("memory.severity.warning"),
        DoctorSeverityDto::Error => t("memory.severity.error"),
    }
}

fn severity_class(severity: DoctorSeverityDto) -> &'static str {
    match severity {
        DoctorSeverityDto::Ok => "health-pill ok",
        DoctorSeverityDto::Info => "health-pill",
        DoctorSeverityDto::Warning => "health-pill warn",
        DoctorSeverityDto::Error => "health-pill danger",
    }
}

fn short_rev(rev: Option<String>) -> String {
    rev.map(|r| r.chars().take(10).collect())
        .unwrap_or_else(|| "—".into())
}

fn symbol_section(title: String, empty: String, items: Vec<RepoMapSymbolDto>) -> AnyView {
    if items.is_empty() {
        return view! {
            <div class="memory-section">
                <span class="muted">{title}</span>
                <p class="health-empty">{empty}</p>
            </div>
        }
        .into_any();
    }
    view! {
        <div class="memory-section">
            <span class="muted">{title}</span>
            <ul class="health-list">
                {items
                    .into_iter()
                    .map(|item| {
                        view! {
                            <li class="health-finding">
                                <code>{item.name.clone()}</code>
                                <span class="muted">
                                    {item.kind.clone()} " · " {item.path.clone()} ":" {item.line}
                                    " · "
                                    {tf("memory.test_count", &[("n", item.tests.to_string())])}
                                </span>
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
        </div>
    }
    .into_any()
}

/// F-21.6: diálogo con vista previa y escritura de la configuración MCP de un cliente.
#[component]
fn McpConfigureDialog(
    repo: String,
    client: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let name = RwSignal::new(client);
    let preview = RwSignal::new(None::<McpClientConfigDto>);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    let request = move |write: bool| {
        let client = name.get_untracked();
        if client.trim().is_empty() {
            return;
        }
        let repo = repo.get_value();
        let repo = (!repo.is_empty()).then_some(repo);
        busy.set(true);
        error.set(None);
        spawn(async move {
            match call(McpConfigureClient {
                client,
                repo,
                write,
            })
            .await
            {
                Ok(config) => {
                    if write {
                        store.success(t("memory.mcp_written"), Some(config.path.clone()));
                        on_done.run(());
                    }
                    preview.try_set(Some(config));
                }
                Err(e) => {
                    error.try_set(Some(e.message.clone()));
                    if write {
                        store.report(&e, &t("memory.mcp_write_failed"));
                    } else {
                        store.report(&e, &t("memory.mcp_config_failed"));
                    }
                }
            }
            busy.try_set(false);
        });
    };
    // La vista previa se pide al abrir para que el usuario vea qué se escribiría.
    request(false);

    view! {
        <Dialog
            title=move || t("memory.mcp_configure_title")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                    <div class="grow"></div>
                    <button
                        class="btn primary"
                        disabled=move || busy.get() || preview.with(Option::is_none)
                        on:click=move |_| request(true)
                    >
                        <Show when=move || busy.get()>
                            <span class="spinner"></span>
                        </Show>
                        {move || t("memory.mcp_write")}
                    </button>
                }
                    .into_any()
            })
        >
            <Field label=move || t("memory.mcp_client_id")>
                <input
                    class="input mono"
                    prop:value=move || name.get()
                    on:input=move |e| {
                        name.set(event_target_value(&e));
                        preview.set(None);
                    }
                    autofocus
                />
            </Field>
            <div class="health-actions">
                <button
                    class="btn sm"
                    disabled=move || busy.get()
                    on:click=move |_| request(false)
                >
                    <Icon name="refresh" /> {move || t("memory.mcp_preview")}
                </button>
            </div>
            {move || {
                error
                    .get()
                    .map(|message| view! { <Callout kind="danger">{message}</Callout> })
            }}
            {move || {
                preview
                    .get()
                    .map(|config| {
                        view! {
                            <div class="memory-section">
                                <div class="health-stat">
                                    <span class="muted">{move || t("memory.mcp_path")}</span>
                                    <span class="mono ellipsis">{config.path.clone()}</span>
                                </div>
                                {config
                                    .backup
                                    .clone()
                                    .map(|backup| {
                                        view! {
                                            <div class="health-stat">
                                                <span class="muted">{move || t("memory.mcp_backup")}</span>
                                                <span class="mono ellipsis">{backup}</span>
                                            </div>
                                        }
                                    })}
                                {config
                                    .written
                                    .then(|| {
                                        view! {
                                            <span class="health-pill ok">
                                                {move || t("memory.mcp_written")}
                                            </span>
                                        }
                                    })}
                                <span class="muted">{move || t("memory.mcp_guidance")}</span>
                                <p class="health-hint">{config.guidance.clone()}</p>
                                <pre class="memory-config">{config.content.clone()}</pre>
                            </div>
                        }
                    })
            }}
        </Dialog>
    }
}

#[component]
pub fn RepoMemoryView(repo: String) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);

    let status = use_async(move || {
        call(MemoryStatus {
            repo: path.get_value(),
        })
    });
    let repo_map = use_async(move || {
        call(MemoryRepoMap {
            repo: path.get_value(),
            budget_bytes: 0,
            cursor: None,
            client: None,
        })
    });
    let mcp = use_async(move || call(McpStatus));

    let action_busy = RwSignal::new(None::<&'static str>);
    let mcp_busy = RwSignal::new(None::<&'static str>);

    // ───────── Escenario animado ─────────
    let status_signal = Signal::derive(move || status.data.get());
    let graph = Memo::new(move |_| {
        let current = status.data.get().unwrap_or_default();
        repo_map
            .data
            .with(|map| memory_graph::build(&current, map.as_ref(), &repo_name(&path.get_value())))
    });
    let timeline = Timeline::new();
    drive(timeline, status_signal);
    let aside_tab = RwSignal::new(AsideTab::Activity);
    // Al terminar una indexación el repo map cambia: recárgalo para que el grafo crezca.
    let running = Memo::new(move |_| status.data.with(|s| s.as_ref().is_some_and(|s| s.running)));
    Effect::new(move |previous: Option<bool>| {
        let now = running.get();
        if previous == Some(true) && !now {
            repo_map.reload();
            crate::notify::notify(
                store,
                t("notify.memory_indexed"),
                repo_name(&path.get_value()),
            );
        }
        now
    });

    // La indexación corre en segundo plano: refresca mientras haya trabajo.
    Effect::new(move |_| {
        let handle = set_interval_with_handle(
            move || {
                if status.data.with(|s| s.as_ref().is_some_and(|s| s.running)) {
                    status.reload();
                }
            },
            // Refresco ágil para que el escenario siga al indexador en directo.
            Duration::from_millis(700),
        )
        .ok();
        on_cleanup(move || {
            if let Some(handle) = handle {
                handle.clear();
            }
        });
    });

    // ───────── Búsqueda y detalle de símbolos ─────────
    let query = RwSignal::new(String::new());
    let search = RwSignal::new(None::<MemorySearchDto>);
    let search_busy = RwSignal::new(false);
    let search_error = RwSignal::new(None::<String>);
    let detail = RwSignal::new(None::<MemorySymbolDto>);
    let consumers = RwSignal::new(Vec::<MemoryConsumerDto>::new());
    let detail_busy = RwSignal::new(false);

    let run_search = move || {
        let value = query.get_untracked();
        if value.trim().is_empty() {
            search.set(None);
            search_error.set(None);
            return;
        }
        search_busy.set(true);
        search_error.set(None);
        let repo = path.get_value();
        spawn(async move {
            match call(MemorySearch {
                repo,
                query: value,
                limit: 30,
                cursor: None,
            })
            .await
            {
                Ok(result) => {
                    search.try_set(Some(result));
                }
                Err(e) => {
                    search_error.try_set(Some(e.message.clone()));
                    store.report(&e, &t("memory.search_failed"));
                }
            }
            search_busy.try_set(false);
        });
    };

    let open_symbol = move |id: String| {
        detail_busy.set(true);
        detail.set(None);
        consumers.set(Vec::new());
        let repo = path.get_value();
        spawn(async move {
            match call(MemorySymbol {
                repo: repo.clone(),
                id: id.clone(),
            })
            .await
            {
                Ok(symbol) => {
                    detail.try_set(Some(symbol));
                }
                Err(e) => store.report(&e, &t("memory.detail_failed")),
            }
            if let Ok(list) = call(MemoryConsumers { repo, id }).await {
                consumers.try_set(list);
            }
            detail_busy.try_set(false);
        });
    };

    let select_symbol = Callback::new(move |id: String| {
        aside_tab.set(AsideTab::Symbols);
        open_symbol(id);
    });
    // Un módulo del grafo lleva al repo map, donde se ve su peso y sus símbolos.
    let select_module = Callback::new(move |_path: String| aside_tab.set(AsideTab::Map));
    let index_first = Callback::new(move |()| {
        timeline.t.set(0.0);
        run_command(
            MemoryIndexNow {
                repo: path.get_value(),
                incremental: false,
            },
            "index",
            action_busy,
            store,
            t("memory.index_started"),
            t("memory.index_failed"),
            move |()| {
                status.reload();
                repo_map.reload();
            },
        );
    });

    // ───────── Diagnóstico y evaluación ─────────
    let doctor = RwSignal::new(None::<MemoryDoctorDto>);
    let doctor_busy = RwSignal::new(false);
    let run_doctor = move || {
        doctor_busy.set(true);
        let repo = path.get_value();
        spawn(async move {
            match call(MemoryDoctor { repo: Some(repo) }).await {
                Ok(report) => {
                    doctor.try_set(Some(report));
                }
                Err(e) => store.report(&e, &t("memory.doctor_failed")),
            }
            doctor_busy.try_set(false);
        });
    };

    let eval = RwSignal::new(None::<ContextEvalReportDto>);
    let eval_busy = RwSignal::new(false);
    let run_eval = move || {
        eval_busy.set(true);
        let repo = path.get_value();
        spawn(async move {
            match call(MemoryEval {
                repo,
                offline: false,
            })
            .await
            {
                Ok(report) => {
                    eval.try_set(Some(report));
                }
                Err(e) => store.report(&e, &t("memory.eval_failed")),
            }
            eval_busy.try_set(false);
        });
    };

    // ───────── Borrado guiado ─────────
    let delete_open = RwSignal::new(false);
    let delete_step = RwSignal::new(0usize);
    let delete_typed = RwSignal::new(String::new());
    let delete_preview = RwSignal::new(None::<MemoryDeletePreviewDto>);
    let delete_error = RwSignal::new(None::<String>);
    let delete_busy = RwSignal::new(false);

    let open_delete = move || {
        delete_step.set(0);
        delete_typed.set(String::new());
        delete_preview.set(None);
        delete_error.set(None);
        delete_open.set(true);
        let repo = path.get_value();
        spawn(async move {
            match call(MemoryDeletePreview { repo }).await {
                Ok(preview) => {
                    delete_preview.try_set(Some(preview));
                }
                Err(e) => {
                    delete_error.try_set(Some(e.message.clone()));
                    store.report(&e, &t("memory.delete_preview_failed"));
                }
            }
        });
    };

    let run_delete = move || {
        let Some(preview) = delete_preview.get_untracked() else {
            return;
        };
        let confirm = delete_typed.get_untracked();
        if confirm != preview.confirm_with {
            return;
        }
        delete_busy.set(true);
        let msg = MemoryDelete {
            repo: path.get_value(),
            confirm,
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("memory.deleted"), None);
                    delete_open.set(false);
                    status.reload();
                    repo_map.reload();
                }
                Err(e) => store.report(&e, &t("memory.delete_failed")),
            }
            delete_busy.try_set(false);
        });
    };

    let delete_next = move || {
        if delete_step.get_untracked() == 0 {
            delete_step.set(1);
        } else {
            run_delete();
        }
    };
    let delete_close = Callback::new(move |()| delete_open.set(false));

    // ───────── MCP: configuración y revocación ─────────
    let configure_open = RwSignal::new(None::<String>);
    let configure_close = Callback::new(move |()| configure_open.set(None));
    let revoke = RwSignal::new(None::<String>);
    let revoke_close = Callback::new(move |()| revoke.set(None));

    // Cifras grandes de la cabecera (como el resumen de un escaneo).
    let summary = move || {
        let s = status.data.get()?;
        let phase_class = match s.phase {
            MemoryPhaseDto::Error => "memory-figure phase danger",
            MemoryPhaseDto::Paused | MemoryPhaseDto::Disabled => "memory-figure phase warn",
            _ if s.running => "memory-figure phase live",
            _ => "memory-figure phase",
        };
        Some(view! {
            <div class="memory-figures">
                <div class=phase_class>
                    <strong>{phase_label(s.phase)}</strong>
                    <span>
                        {s.last_indexed_at
                            .as_deref()
                            .map(format_date)
                            .unwrap_or_else(|| t("memory.never"))}
                    </span>
                </div>
                <div class="memory-figure">
                    <strong>{s.files}</strong>
                    <span>{move || t("memory.files")}</span>
                </div>
                <div class="memory-figure">
                    <strong>{s.symbols}</strong>
                    <span>{move || t("memory.symbols")}</span>
                </div>
                <div class="memory-figure">
                    <strong>{s.edges}</strong>
                    <span>{move || t("memory.edges")}</span>
                </div>
                <div class="memory-figure">
                    <strong>{s.tests}</strong>
                    <span>{move || t("memory.tests")}</span>
                </div>
                <div class="memory-figure">
                    <strong>{format_size(s.size_bytes)}</strong>
                    <span>{move || t("memory.size")}</span>
                </div>
            </div>
        })
    };

    let status_card = move || {
        if let Some(e) = status.error.get() {
            return view! {
                <Callout kind="danger">
                    {move || t("memory.load_failed")} {e.message}
                    <button class="btn sm" on:click=move |_| status.reload()>
                        {move || t("common.retry")}
                    </button>
                </Callout>
            }
            .into_any();
        }
        let Some(s) = status.data.get() else {
            return view! {
                <div class="muted row">
                    <span class="spinner"></span>
                    {move || t("memory.loading")}
                </div>
            }
            .into_any();
        };
        let indexed = s.indexed_rev.is_some();
        let paused = s.phase == MemoryPhaseDto::Paused;
        let progress = if s.running {
            s.progress.unwrap_or(0)
        } else if indexed {
            100
        } else {
            0
        };
        view! {
            <section class="health-card memory-status" aria-label=move || t("memory.status")>
                <div class="row memory-status-head">
                    <h3>
                        <Icon name="memory" /> {move || t("memory.status")}
                    </h3>
                    <div class="grow"></div>
                    <span class=if s.stale { "health-pill warn" } else { "health-pill ok" }>
                        {if s.stale {
                            t("memory.stale")
                        } else {
                            t("memory.up_to_date")
                        }}
                    </span>
                    <span class=if s.dirty { "health-pill warn" } else { "health-pill" }>
                        {if s.dirty { t("memory.dirty") } else { t("memory.clean") }}
                    </span>
                </div>

                <div class="health-stat">
                    <span class="muted">{move || t("memory.phase")}</span>
                    <span>
                        {phase_label(s.phase)} " · "
                        {tf("memory.progress", &[("n", progress.to_string())])}
                    </span>
                </div>
                <div
                    class=if s.running { "memory-progress live" } else { "memory-progress" }
                    role="progressbar"
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-valuenow=progress.to_string()
                >
                    <span style=format!("width: {progress}%")></span>
                </div>
                {s.running
                    .then(|| s.message.clone())
                    .flatten()
                    .map(|message| {
                        view! {
                            <div class="memory-current">
                                <span class="spinner"></span>
                                <span class="mono ellipsis">{message}</span>
                            </div>
                        }
                    })}
                <div class="memory-revs">
                    <div class="health-stat">
                        <span class="muted">{move || t("memory.indexed_rev")}</span>
                        <span class="mono">{short_rev(s.indexed_rev.clone())}</span>
                    </div>
                    <div class="health-stat">
                        <span class="muted">{move || t("memory.head_rev")}</span>
                        <span class="mono">{short_rev(s.head_rev.clone())}</span>
                    </div>
                    <div class="health-stat">
                        <span class="muted">{move || t("memory.last_indexed")}</span>
                        <span>
                            {s.last_indexed_at
                                .as_deref()
                                .map(format_date)
                                .unwrap_or_else(|| t("memory.never"))}
                        </span>
                    </div>
                </div>

                {(!s.enabled)
                    .then(|| {
                        view! {
                            <Callout kind="warn">
                                {move || t("memory.disabled")}
                                <span class="muted">" " {move || t("memory.disabled_hint")}</span>
                                <button
                                    class="btn sm primary"
                                    on:click=move |_| {
                                        run_command(
                                            MemorySetEnabled {
                                                repo: path.get_value(),
                                                enabled: true,
                                            },
                                            "enable",
                                            action_busy,
                                            store,
                                            t("memory.enabled_done"),
                                            t("memory.enable_failed"),
                                            move |()| status.reload(),
                                        );
                                    }
                                >
                                    {move || t("memory.enable")}
                                </button>
                            </Callout>
                        }
                    })}
            </section>

            <section class="health-card memory-actions" aria-label=move || t("memory.actions")>
                <h3>
                    <Icon name="sparkle" /> {move || t("memory.actions")}
                </h3>
                <button
                    class="btn primary memory-action"
                    disabled=move || action_busy.get().is_some() || !s.enabled || s.running
                    on:click=move |_| {
                        timeline.t.set(0.0);
                        run_command(
                            MemoryIndexNow {
                                repo: path.get_value(),
                                incremental: indexed,
                            },
                            "index",
                            action_busy,
                            store,
                            t("memory.index_started"),
                            t("memory.index_failed"),
                            move |()| {
                                status.reload();
                                repo_map.reload();
                            },
                        );
                    }
                >
                    <Icon name="refresh" />
                    <span class="memory-action-text">
                        <strong>
                            {if indexed { t("memory.reindex") } else { t("memory.create") }}
                        </strong>
                        <span>{move || t("memory.reindex_hint")}</span>
                    </span>
                </button>
                <div class="memory-action-grid">
                    {if paused {
                        view! {
                            <button
                                class="btn sm"
                                disabled=move || action_busy.get().is_some()
                                on:click=move |_| {
                                    run_command(
                                        MemoryResume { repo: path.get_value() },
                                        "resume",
                                        action_busy,
                                        store,
                                        t("memory.resume_done"),
                                        t("memory.resume_failed"),
                                        move |()| status.reload(),
                                    );
                                }
                            >
                                <Icon name="play" /> {move || t("memory.resume")}
                            </button>
                        }
                            .into_any()
                    } else {
                        view! {
                            <button
                                class="btn sm"
                                disabled=move || action_busy.get().is_some() || !s.running
                                on:click=move |_| {
                                    run_command(
                                        MemoryPause { repo: path.get_value() },
                                        "pause",
                                        action_busy,
                                        store,
                                        t("memory.pause_done"),
                                        t("memory.pause_failed"),
                                        move |()| status.reload(),
                                    );
                                }
                            >
                                <Icon name="pause" /> {move || t("memory.pause")}
                            </button>
                        }
                            .into_any()
                    }}
                    <button
                        class="btn sm"
                        disabled=move || doctor_busy.get()
                        on:click=move |_| run_doctor()
                    >
                        {move || {
                            if doctor_busy.get() {
                                view! { <span class="spinner"></span> }.into_any()
                            } else {
                                view! { <Icon name="health" /> }.into_any()
                            }
                        }}
                        {move || t("memory.doctor")}
                    </button>
                    <button
                        class="btn sm"
                        disabled=move || action_busy.get().is_some()
                        on:click=move |_| {
                            run_command(
                                MemoryGc { repo: path.get_value() },
                                "gc",
                                action_busy,
                                store,
                                t("memory.gc_done"),
                                t("memory.gc_failed"),
                                move |()| {
                                    status.reload();
                                    repo_map.reload();
                                },
                            );
                        }
                    >
                        <Icon name="sparkle" /> {move || t("memory.gc")}
                    </button>
                    <button
                        class="btn sm"
                        disabled=move || eval_busy.get()
                        on:click=move |_| run_eval()
                    >
                        {move || {
                            if eval_busy.get() {
                                view! { <span class="spinner"></span> }.into_any()
                            } else {
                                view! { <Icon name="chart" /> }.into_any()
                            }
                        }}
                        {move || t("memory.eval")}
                    </button>
                </div>
                <div class="memory-danger-zone">
                    {s.enabled
                        .then(|| {
                            view! {
                                <button
                                    class="btn sm ghost"
                                    disabled=move || action_busy.get().is_some()
                                    on:click=move |_| {
                                        run_command(
                                            MemorySetEnabled {
                                                repo: path.get_value(),
                                                enabled: false,
                                            },
                                            "disable",
                                            action_busy,
                                            store,
                                            t("memory.disabled_done"),
                                            t("memory.enable_failed"),
                                            move |()| status.reload(),
                                        );
                                    }
                                >
                                    {move || t("memory.disable")}
                                </button>
                            }
                        })}
                    <div class="grow"></div>
                    <button class="btn sm danger" on:click=move |_| open_delete()>
                        {move || t("memory.delete")}
                    </button>
                </div>
            </section>
        }
        .into_any()
    };

    let search_card = move || {
        view! {
            <div class="memory-search-box" aria-label=move || t("memory.search_title")>
                <form
                    class="memory-search"
                    on:submit=move |e| {
                        e.prevent_default();
                        run_search();
                    }
                >
                    <input
                        class="input"
                        type="search"
                        placeholder=move || t("memory.search_placeholder")
                        prop:value=move || query.get()
                        on:input=move |e| query.set(event_target_value(&e))
                        aria-label=move || t("memory.search_placeholder")
                    />
                    <button
                        class="btn primary sm"
                        type="submit"
                        disabled=move || search_busy.get()
                    >
                        {move || {
                            if search_busy.get() {
                                view! { <span class="spinner"></span> }.into_any()
                            } else {
                                view! { <Icon name="search" /> }.into_any()
                            }
                        }}
                        {move || t("memory.search")}
                    </button>
                </form>
                {move || {
                    search_error
                        .get()
                        .map(|message| view! { <Callout kind="danger">{message}</Callout> })
                }}
                {move || {
                    let Some(result) = search.get() else {
                        return view! {
                            <p class="health-empty">{move || t("memory.search_hint")}</p>
                        }
                        .into_any();
                    };
                    if result.results.is_empty() {
                        return view! {
                            <p class="health-empty">{move || t("memory.search_empty")}</p>
                        }
                        .into_any();
                    }
                    let total = result.total;
                    let truncated = result.truncated;
                    let selected_id = detail.get().map(|d| d.id);
                    view! {
                        <div class="muted memory-count">
                            {tf("memory.results", &[("n", total.to_string())])}
                        </div>
                        {truncated
                            .then(|| {
                                view! {
                                    <p class="health-hint muted">{move || t("memory.truncated")}</p>
                                }
                            })}
                        <ul class="memory-results">
                            {result
                                .results
                                .into_iter()
                                .map(|symbol| {
                                    let id = symbol.id.clone();
                                    let click_id = symbol.id.clone();
                                    let selected = selected_id.as_deref() == Some(id.as_str());
                                    view! {
                                        <li>
                                            <button
                                                class=if selected {
                                                    "memory-result selected"
                                                } else {
                                                    "memory-result"
                                                }
                                                on:click=move |_| open_symbol(click_id.clone())
                                            >
                                                <span class="memory-result-name">
                                                    <strong>{symbol.name.clone()}</strong>
                                                    <span class=confidence_class(symbol.confidence)>
                                                        {confidence_label(symbol.confidence)}
                                                    </span>
                                                </span>
                                                <span class="memory-result-path mono ellipsis">
                                                    {symbol.kind.clone()} " · " {symbol.path.clone()}
                                                    ":" {symbol.start_line}
                                                </span>
                                                <span class="memory-meta">
                                                    <span>{move || t("memory.consumers")} " " {symbol.consumers}</span>
                                                    <span>
                                                        {tf("memory.test_count", &[("n", symbol.tests.to_string())])}
                                                    </span>
                                                </span>
                                            </button>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }}
            </div>
        }
    };

    let detail_card = move || {
        if detail_busy.get() {
            return view! {
                <div class="muted row">
                    <span class="spinner"></span>
                    {move || t("memory.loading")}
                </div>
            }
            .into_any();
        }
        let Some(symbol) = detail.get() else {
            return view! {
                <p class="health-empty">{move || t("memory.select_hint")}</p>
            }
            .into_any();
        };
        let list = consumers.get();
        view! {
            <div class="memory-detail">
                <div class="memory-detail-head">
                    <strong>{symbol.name.clone()}</strong>
                    <span class=confidence_class(symbol.confidence)>
                        {confidence_label(symbol.confidence)}
                    </span>
                </div>
                <div class="health-stat">
                    <span class="muted">{move || t("memory.kind")}</span>
                    <span class="mono">{symbol.kind.clone()}</span>
                </div>
                <div class="health-stat">
                    <span class="muted">{move || t("memory.location")}</span>
                    <span class="mono ellipsis">
                        {symbol.path.clone()} ":" {symbol.start_line} "-" {symbol.end_line}
                    </span>
                </div>
                <div class="health-stat">
                    <span class="muted">{move || t("memory.rev")}</span>
                    <span class="mono">{short_rev(Some(symbol.rev.clone()))}</span>
                </div>
                {symbol
                    .module
                    .clone()
                    .map(|module| {
                        view! {
                            <div class="health-stat">
                                <span class="muted">{move || t("memory.module")}</span>
                                <span class="mono">{module}</span>
                            </div>
                        }
                    })}
                <div class="health-stat">
                    <span class="muted">{move || t("memory.tokens")}</span>
                    <span>
                        {tf("memory.token_estimate", &[("n", symbol.token_estimate.to_string())])}
                    </span>
                </div>
                <div class="health-stat">
                    <span class="muted">{move || t("memory.tests")}</span>
                    <span>{symbol.tests}</span>
                </div>
                <div class="health-sub">
                    <span class="muted">{move || t("memory.consumers")}</span>
                    {if list.is_empty() {
                        view! {
                            <p class="health-empty">{move || t("memory.consumers_empty")}</p>
                        }
                            .into_any()
                    } else {
                        view! {
                            <ul class="health-list">
                                {list
                                    .into_iter()
                                    .map(|consumer| {
                                        view! {
                                            <li class="health-finding">
                                                <code>{consumer.name.clone()}</code>
                                                <span class="muted ellipsis">
                                                    {consumer.path.clone()} ":" {consumer.line}
                                                </span>
                                                <span class=confidence_class(consumer.confidence)>
                                                    {confidence_label(consumer.confidence)}
                                                </span>
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ul>
                        }
                            .into_any()
                    }}
                </div>
            </div>
        }
        .into_any()
    };

    let map_card = move || {
        if let Some(e) = repo_map.error.get() {
            return view! {
                <Callout kind="danger">
                    {move || t("memory.map_failed")} {e.message}
                    <button class="btn sm" on:click=move |_| repo_map.reload()>
                        {move || t("common.retry")}
                    </button>
                </Callout>
            }
            .into_any();
        }
        let Some(map) = repo_map.data.get() else {
            return view! {
                <div class="muted row">
                    <span class="spinner"></span>
                    {move || t("memory.loading")}
                </div>
            }
            .into_any();
        };
        if map.modules.is_empty()
            && map.central_symbols.is_empty()
            && map.entry_points.is_empty()
            && map.tests.is_empty()
            && map.negative_facts.is_empty()
        {
            return view! {
                <p class="health-empty">{move || t("memory.repo_map_empty")}</p>
            }
            .into_any();
        }
        let budget = if map.budget_bytes == 0 {
            "∞".to_string()
        } else {
            format_size(map.budget_bytes)
        };
        view! {
            <div class="health-actions">
                <span class=if map.stale { "health-pill warn" } else { "health-pill ok" }>
                    {if map.stale {
                        t("memory.stale")
                    } else {
                        t("memory.up_to_date")
                    }}
                </span>
                <span class=if map.dirty { "health-pill warn" } else { "health-pill" }>
                    {if map.dirty { t("memory.dirty") } else { t("memory.clean") }}
                </span>
                <span class="health-pill">
                    {tf(
                        "memory.used_budget",
                        &[
                            ("used", format_size(map.used_bytes)),
                            ("budget", budget),
                        ],
                    )}
                </span>
                <span class="muted mono">
                    {short_rev(map.indexed_rev.clone())} " → " {short_rev(map.head_rev.clone())}
                </span>
            </div>
            {map.truncated
                .then(|| view! { <p class="health-hint muted">{move || t("memory.map_truncated")}</p> })}
            <div class="memory-section">
                <span class="muted">{move || t("memory.modules")}</span>
                {if map.modules.is_empty() {
                    view! {
                        <p class="health-empty">{move || t("memory.no_modules")}</p>
                    }
                        .into_any()
                } else {
                    view! {
                        <div class="memory-module-grid">
                            {map
                                .modules
                                .into_iter()
                                .map(|module| {
                                    view! {
                                        <div class="memory-module">
                                            <strong>{module.name.clone()}</strong>
                                            <span class="mono ellipsis">{module.path.clone()}</span>
                                            <span class="memory-meta">
                                                {module.symbols} " " {move || t("memory.symbols")}
                                                " · " {module.tests} " " {move || t("memory.tests")}
                                            </span>
                                        </div>
                                    }
                                })
                                .collect_view()}
                        </div>
                    }
                        .into_any()
                }}
            </div>
            {symbol_section(
                t("memory.central_symbols"),
                t("memory.no_central"),
                map.central_symbols,
            )}
            {symbol_section(
                t("memory.entry_points"),
                t("memory.no_entries"),
                map.entry_points,
            )}
            {symbol_section(t("memory.tests_section"), t("memory.no_tests"), map.tests)}
            <div class="memory-section">
                <span class="muted">{move || t("memory.negative_facts")}</span>
                {if map.negative_facts.is_empty() {
                    view! {
                        <p class="health-empty">{move || t("memory.no_negative")}</p>
                    }
                        .into_any()
                } else {
                    view! {
                        <ul class="health-list">
                            {map
                                .negative_facts
                                .into_iter()
                                .map(|fact| {
                                    view! {
                                        <li class="health-finding">
                                            <Icon name="warn" /> <span>{fact}</span>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }}
            </div>
        }
        .into_any()
    };

    let doctor_card = move || {
        doctor.get().map(|report| {
            let issues = report
                .checks
                .iter()
                .filter(|check| check.severity >= DoctorSeverityDto::Warning)
                .count();
            view! {
                <section class="health-card health-card-wide" aria-label=move || t("memory.doctor_title")>
                    <div class="row">
                        <h3>
                            <Icon name="health" /> {move || t("memory.doctor_title")}
                        </h3>
                        <div class="grow"></div>
                        {if issues == 0 {
                            view! {
                                <span class="health-pill ok">{move || t("memory.doctor_ok")}</span>
                            }
                                .into_any()
                        } else {
                            view! {
                                <span class="health-pill warn">
                                    {tf("memory.doctor_issues", &[("n", issues.to_string())])}
                                </span>
                            }
                                .into_any()
                        }}
                        <button class="btn ghost sm" on:click=move |_| doctor.set(None)>
                            {move || t("common.close")}
                        </button>
                    </div>
                    <ul class="health-list">
                        {report
                            .checks
                            .into_iter()
                            .map(|check| {
                                view! {
                                    <li class="health-finding">
                                        <span class=severity_class(check.severity)>
                                            {severity_label(check.severity)}
                                        </span>
                                        <span class="col">
                                            <strong>{check.title.clone()}</strong>
                                            <span class="muted">{check.detail.clone()}</span>
                                            {check
                                                .hint
                                                .map(|hint| {
                                                    view! {
                                                        <span class="muted">
                                                            {format!(
                                                                "{}: {}",
                                                                t("memory.doctor_hint"),
                                                                hint,
                                                            )}
                                                        </span>
                                                    }
                                                })}
                                        </span>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                    <span class="muted">
                        {tf("memory.doctor_exit", &[("n", report.exit_code.to_string())])}
                    </span>
                </section>
            }
        })
    };

    let eval_card = move || {
        eval.get().map(|report| {
            view! {
                <section class="health-card health-card-wide" aria-label=move || t("memory.eval_title")>
                    <div class="row">
                        <h3>
                            <Icon name="chart" /> {move || t("memory.eval_title")}
                        </h3>
                        <div class="grow"></div>
                        {if report.passed {
                            view! {
                                <span class="health-pill ok">{move || t("memory.eval_passed")}</span>
                            }
                                .into_any()
                        } else {
                            view! {
                                <span class="health-pill warn">
                                    {move || t("memory.eval_not_passed")}
                                </span>
                            }
                                .into_any()
                        }}
                        <button class="btn ghost sm" on:click=move |_| eval.set(None)>
                            {move || t("common.close")}
                        </button>
                    </div>
                    <div class="memory-metrics">
                        <div class="memory-metric">
                            <span class="muted">{move || t("memory.eval_tokens")}</span>
                            <strong>{format!("{:.1} %", report.median_token_saving_percent)}</strong>
                        </div>
                        <div class="memory-metric">
                            <span class="muted">{move || t("memory.eval_time")}</span>
                            <strong>{format!("{:.1} %", report.median_time_saving_percent)}</strong>
                        </div>
                        <div class="memory-metric">
                            <span class="muted">{move || t("memory.eval_reads")}</span>
                            <strong>{format!("{:.1} %", report.median_reads_saving_percent)}</strong>
                        </div>
                        <div class="memory-metric">
                            <span class="muted">{move || t("memory.eval_evidence")}</span>
                            <strong>
                                {if report.evidence_preserved {
                                    view! { <Icon name="check" /> }.into_any()
                                } else {
                                    view! { <Icon name="close" /> }.into_any()
                                }}
                            </strong>
                        </div>
                    </div>
                    <p class="health-hint muted">
                        {tf("memory.eval_threshold", &[("n", format!("{:.1}", report.threshold_percent))])}
                        " · " {move || t("memory.eval_cases")} " " {report.cases.len()}
                        " · " {move || t("memory.eval_mode")} ": " <span class="mono">{report.mode.clone()}</span>
                    </p>
                </section>
            }
        })
    };

    let mcp_card = move || {
        if let Some(e) = mcp.error.get() {
            return view! {
                <Callout kind="danger">
                    {move || t("memory.mcp_load_failed")} {e.message}
                    <button class="btn sm" on:click=move |_| mcp.reload()>
                        {move || t("common.retry")}
                    </button>
                </Callout>
            }
            .into_any();
        }
        let Some(status) = mcp.data.get() else {
            return view! {
                <div class="muted row">
                    <span class="spinner"></span>
                    {move || t("memory.loading")}
                </div>
            }
            .into_any();
        };
        let McpStatusDto {
            enabled,
            running,
            host,
            port,
            endpoint,
            clients,
            token_hint,
            message,
        } = status;
        view! {
            <div class="row">
                <span class=if running { "health-pill ok" } else { "health-pill" }>
                    {if running {
                        t("memory.mcp_running")
                    } else {
                        t("memory.mcp_stopped")
                    }}
                </span>
                {(!enabled)
                    .then(|| {
                        view! {
                            <span class="health-pill warn">
                                {move || t("memory.mcp_disabled_cfg")}
                            </span>
                        }
                    })}
                <div class="grow"></div>
                <button
                    class="btn sm primary"
                    disabled=move || !enabled || running || mcp_busy.get().is_some()
                    on:click=move |_| {
                        run_command(
                            McpStart,
                            "mcp-start",
                            mcp_busy,
                            store,
                            t("memory.mcp_started"),
                            t("memory.mcp_action_failed"),
                            move |()| mcp.reload(),
                        );
                    }
                >
                    {move || t("memory.mcp_start")}
                </button>
                <button
                    class="btn sm danger"
                    disabled=move || !running || mcp_busy.get().is_some()
                    on:click=move |_| {
                        run_command(
                            McpStop,
                            "mcp-stop",
                            mcp_busy,
                            store,
                            t("memory.mcp_stopped_done"),
                            t("memory.mcp_action_failed"),
                            move |()| mcp.reload(),
                        );
                    }
                >
                    {move || t("memory.mcp_stop")}
                </button>
            </div>
            <div class="health-stat">
                <span class="muted">{move || t("memory.mcp_host")}</span>
                <span class="mono">{host}</span>
            </div>
            <div class="health-stat">
                <span class="muted">{move || t("memory.mcp_port")}</span>
                <span class="mono">
                    {port
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "—".into())}
                </span>
            </div>
            <div class="health-stat">
                <span class="muted">{move || t("memory.mcp_endpoint")}</span>
                <span class="mono ellipsis">
                    {endpoint.unwrap_or_else(|| "—".into())}
                </span>
            </div>
            <div class="health-stat">
                <span class="muted">{move || t("memory.mcp_token")}</span>
                <span class="mono">
                    {token_hint.unwrap_or_else(|| "—".into())}
                </span>
            </div>
            {message
                .map(|message| view! { <p class="health-hint muted">{message}</p> })}
            <div class="health-sub">
                <span class="muted">{move || t("memory.mcp_clients")}</span>
                {if clients.is_empty() {
                    view! {
                        <p class="health-empty">{move || t("memory.mcp_no_clients")}</p>
                    }
                        .into_any()
                } else {
                    view! {
                        <ul class="health-list">
                            {clients
                                .into_iter()
                                .map(|client| {
                                    let configure_id = client.id.clone();
                                    let revoke_id = client.id.clone();
                                    view! {
                                        <li class="memory-client">
                                            <div class="row">
                                                <strong>{client.name.clone()}</strong>
                                                <span class="muted mono">{client.id.clone()}</span>
                                                <span class=if client.connected {
                                                    "health-pill ok"
                                                } else {
                                                    "health-pill"
                                                }>
                                                    {if client.connected {
                                                        t("memory.mcp_connected")
                                                    } else {
                                                        t("memory.mcp_disconnected")
                                                    }}
                                                </span>
                                                <span class=if client.authorized {
                                                    "health-pill ok"
                                                } else {
                                                    "health-pill warn"
                                                }>
                                                    {if client.authorized {
                                                        t("memory.mcp_authorized")
                                                    } else {
                                                        t("memory.mcp_not_authorized")
                                                    }}
                                                </span>
                                            </div>
                                            <div class="row memory-client-meta">
                                                {client
                                                    .config_path
                                                    .clone()
                                                    .map(|config_path| {
                                                        view! {
                                                            <span class="mono ellipsis">{config_path}</span>
                                                        }
                                                    })}
                                                {client
                                                    .last_seen
                                                    .as_deref()
                                                    .map(format_date)
                                                    .map(|seen| {
                                                        view! {
                                                            <span class="muted">
                                                                {t("memory.mcp_last_seen")} ": " {seen}
                                                            </span>
                                                        }
                                                    })}
                                                <div class="grow"></div>
                                                <button
                                                    class="btn ghost sm"
                                                    on:click=move |_| configure_open.set(Some(configure_id.clone()))
                                                >
                                                    {move || t("memory.mcp_configure")}
                                                </button>
                                                <button
                                                    class="btn ghost sm danger"
                                                    on:click=move |_| revoke.set(Some(revoke_id.clone()))
                                                >
                                                    {move || t("memory.mcp_revoke")}
                                                </button>
                                            </div>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }}
            </div>
            <div class="health-actions">
                <button
                    class="btn sm"
                    on:click=move |_| configure_open.set(Some("claude".into()))
                >
                    <Icon name="gear" /> {move || t("memory.mcp_configure")}
                </button>
            </div>
        }
        .into_any()
    };

    let tab_button = move |tab: AsideTab, icon: &'static str, label: fn() -> String| {
        view! {
            <button
                class=move || if aside_tab.get() == tab { "memory-tab active" } else { "memory-tab" }
                role="tab"
                aria-selected=move || (aside_tab.get() == tab).to_string()
                on:click=move |_| aside_tab.set(tab)
            >
                <Icon name=icon /> {move || label()}
            </button>
        }
    };

    // La vista se apila según su propio ancho: con el asistente o el terminal abiertos la
    // ventana sigue siendo ancha pero la vista no, y un `@media` no lo detecta. No se usa
    // `@container` porque la contención rompería el escenario «ver en grande» (fixed).
    let view_ref = NodeRef::<Div>::new();
    let compact = RwSignal::new(false);
    let observer = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        let Some(el) = view_ref.get() else {
            return;
        };
        if observer.with_value(Option::is_some) {
            return;
        }
        let measured = el.clone();
        let cb = Closure::<dyn FnMut()>::new(move || {
            let next = memory_graph::is_compact(measured.get_bounding_client_rect().width());
            if compact.try_get_untracked() != Some(next) {
                compact.try_set(next);
            }
        });
        if let Ok(ro) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            ro.observe(&el);
            observer.set_value(Some((ro, cb)));
        }
    });
    on_cleanup(move || {
        observer.try_with_value(|o| {
            if let Some((ro, _)) = o {
                ro.disconnect();
            }
        });
    });

    view! {
        <div
            node_ref=view_ref
            class=move || {
                if compact.get() { "health-view memory-view compact" } else { "health-view memory-view" }
            }
        >
            <div class="memory-head">
                <div class="memory-title">
                    <h2>
                        <Icon name="memory" /> {move || t("memory.title")}
                    </h2>
                    <p class="muted">{move || t("memory.subtitle")}</p>
                </div>
                {summary}
                <button
                    class="btn sm"
                    on:click=move |_| {
                        status.reload();
                        repo_map.reload();
                        mcp.reload();
                    }
                    aria-label=move || t("memory.refresh")
                >
                    <Icon name="refresh" /> {move || t("common.refresh")}
                </button>
            </div>

            <div class="memory-body">
                <MemoryStage
                    graph=graph
                    timeline=timeline
                    status=status_signal
                    on_select=select_symbol
                    on_module=select_module
                    on_index=index_first
                />

                <aside class="memory-aside">
                    {status_card}
                    {doctor_card}
                    {eval_card}

                    <section class="health-card memory-tabs-card">
                        <div class="memory-tabs" role="tablist">
                            {tab_button(AsideTab::Activity, "chart", || t("memory.tab_activity"))}
                            {tab_button(AsideTab::Symbols, "search", || t("memory.tab_symbols"))}
                            {tab_button(AsideTab::Map, "layers", || t("memory.tab_map"))}
                            {tab_button(AsideTab::Mcp, "cloud", || t("memory.tab_mcp"))}
                        </div>
                        {move || match aside_tab.get() {
                            AsideTab::Activity => {
                                view! {
                                    <MemoryFeed graph=graph timeline=timeline on_select=select_symbol />
                                }
                                    .into_any()
                            }
                            AsideTab::Symbols => {
                                view! {
                                    {search_card}
                                    <div class="memory-section">
                                        <span class="muted">{move || t("memory.detail")}</span>
                                        {detail_card}
                                    </div>
                                }
                                    .into_any()
                            }
                            AsideTab::Map => {
                                view! {
                                    <div class="memory-panel" role="tabpanel" aria-label=move || t("memory.repo_map")>
                                        <p class="muted health-hint">{move || t("memory.repo_map_hint")}</p>
                                        {map_card}
                                    </div>
                                }
                                    .into_any()
                            }
                            AsideTab::Mcp => {
                                view! {
                                    <div class="memory-panel" role="tabpanel" aria-label=move || t("memory.mcp_title")>
                                        <p class="muted health-hint">{move || t("memory.mcp_subtitle")}</p>
                                        {mcp_card}
                                    </div>
                                }
                                    .into_any()
                            }
                        }}
                    </section>
                </aside>
            </div>

            {move || {
                delete_open
                    .get()
                    .then(|| {
                        view! {
                            <Wizard
                                title=move || t("memory.delete_title")
                                steps=vec![ts("common.review"), ts("common.confirm")]
                                step=delete_step
                                on_close=delete_close
                                on_back=move |()| delete_step.set(0)
                                on_next=Callback::new(move |()| delete_next())
                                next_danger=Signal::derive(move || delete_step.get() == 1)
                                next_label=Signal::derive(move || {
                                    (delete_step.get() == 1).then(|| t("memory.delete_button"))
                                })
                                next_disabled=Signal::derive(move || {
                                    if delete_step.get() == 0 {
                                        delete_preview.with(Option::is_none) || delete_busy.get()
                                    } else {
                                        delete_preview
                                            .with(|preview| {
                                                preview
                                                    .as_ref()
                                                    .is_none_or(|preview| {
                                                        delete_typed.get() != preview.confirm_with
                                                    })
                                            }) || delete_busy.get()
                                    }
                                })
                                busy=Signal::derive(move || delete_busy.get())
                            >
                                {move || {
                                    let Some(preview) = delete_preview.get() else {
                                        if let Some(message) = delete_error.get() {
                                            return view! {
                                                <Callout kind="danger">{message}</Callout>
                                            }
                                                .into_any();
                                        }
                                        return view! {
                                            <div class="muted row">
                                                <span class="spinner"></span>
                                                {move || t("memory.loading")}
                                            </div>
                                        }
                                            .into_any();
                                    };
                                    if delete_step.get() == 0 {
                                        view! {
                                            <p>{move || t("memory.delete_hint")}</p>
                                            <div class="health-stat">
                                                <span class="muted">{move || t("memory.size")}</span>
                                                <strong>{format_size(preview.size_bytes)}</strong>
                                            </div>
                                            {preview
                                                .running
                                                .then(|| {
                                                    view! {
                                                        <Callout kind="warn">
                                                            {move || t("memory.delete_running")}
                                                        </Callout>
                                                    }
                                                })}
                                        }
                                            .into_any()
                                    } else {
                                        let confirm_name = preview.confirm_with.clone();
                                        let label_name = confirm_name.clone();
                                        let check_name = confirm_name.clone();
                                        view! {
                                            <Callout kind="danger">
                                                {move || t("memory.delete_hint")}
                                            </Callout>
                                            <Field
                                                label=move || {
                                                    tf(
                                                        "memory.delete_confirm",
                                                        &[("name", label_name.clone())],
                                                    )
                                                }
                                                error=Signal::derive(move || {
                                                    (delete_typed.get() != check_name
                                                        && !delete_typed.get().is_empty())
                                                        .then(|| t("memory.delete_mismatch"))
                                                })
                                            >
                                                <input
                                                    class="input mono"
                                                    prop:value=move || delete_typed.get()
                                                    on:input=move |e| delete_typed.set(event_target_value(&e))
                                                    autofocus
                                                />
                                            </Field>
                                        }
                                            .into_any()
                                    }
                                }}
                            </Wizard>
                        }
                    })
            }}

            {move || {
                configure_open
                    .get()
                    .map(|client| {
                        view! {
                            <McpConfigureDialog
                                repo=path.get_value()
                                client=client
                                on_close=configure_close
                                on_done=move |()| mcp.reload()
                            />
                        }
                    })
            }}

            {move || {
                revoke
                    .get()
                    .map(|client| {
                        let label = client.clone();
                        view! {
                            <Dialog
                                title=move || t("memory.mcp_revoke_title")
                                on_close=revoke_close
                                footer=Box::new(move || {
                                    view! {
                                        <button class="btn ghost" on:click=move |_| revoke.set(None)>
                                            {move || t("common.cancel")}
                                        </button>
                                        <div class="grow"></div>
                                        <button
                                            class="btn danger solid"
                                            on:click=move |_| {
                                                let client = client.clone();
                                                revoke.set(None);
                                                run_command(
                                                    McpRevokeClient { client },
                                                    "mcp-revoke",
                                                    mcp_busy,
                                                    store,
                                                    t("memory.mcp_revoked"),
                                                    t("memory.mcp_revoke_failed"),
                                                    move |()| mcp.reload(),
                                                );
                                            }
                                        >
                                            {move || t("memory.mcp_revoke")}
                                        </button>
                                    }
                                        .into_any()
                                })
                            >
                                <Callout kind="warn">{move || t("memory.mcp_revoke_hint")}</Callout>
                                <p class="mono">{label}</p>
                            </Dialog>
                        }
                    })
            }}
        </div>
    }
}
