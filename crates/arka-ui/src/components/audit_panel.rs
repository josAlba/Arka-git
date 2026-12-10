//! F-15: panel inferior de auditoría de comandos git/gh.
//!
//! Muestra las últimas ejecuciones que registra el backend, con origen, comando, cwd, duración,
//! código de salida y una salida resumida/redactada. Los filtros son locales (máx. 500 entradas),
//! de modo que escribir no dispara una consulta por tecla.

use arka_contract::{AuditEntryDto, AuditLogEntries, AuditOriginDto, ClearAuditLog};
use leptos::prelude::*;

use crate::format::command_line;
use crate::i18n::{t, tf, tp, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::{copy_to_clipboard, locale_string, relative_time, spawn, use_async};

fn origin_label(origin: AuditOriginDto) -> &'static str {
    match origin {
        AuditOriginDto::Git => "git",
        AuditOriginDto::Gh => "gh",
    }
}

fn origin_class(origin: AuditOriginDto) -> &'static str {
    match origin {
        AuditOriginDto::Git => "audit-origin git",
        AuditOriginDto::Gh => "audit-origin gh",
    }
}

fn duration_label(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms} ms")
    } else {
        format!("{:.1} s", ms as f64 / 1_000.0)
    }
}

fn origin_button(
    value: Option<AuditOriginDto>,
    label: &'static str,
    selected: RwSignal<Option<AuditOriginDto>>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class=move || if selected.get() == value { "active" } else { "" }
            aria-pressed=move || if selected.get() == value { "true" } else { "false" }
            on:click=move |_| selected.set(value)
        >
            {label}
        </button>
    }
}

#[component]
fn AuditRow(entry: AuditEntryDto) -> impl IntoView {
    let expanded = RwSignal::new(false);
    let id = entry.id;
    let output_id = format!("audit-output-{id}");
    let command = command_line(&entry.command, &entry.args);
    let copy = command.clone();
    let title = command.clone();
    let cwd = entry.cwd.clone().unwrap_or_default();
    let summary = if entry.summary.trim().is_empty() {
        t("audit.no_output")
    } else {
        entry.summary.clone()
    };
    let output = entry.output.clone();
    let has_output = !output.trim().is_empty();
    let at_title = locale_string(&entry.at);
    let at = entry.at.clone();
    let when = relative_time(&entry.at);
    let duration = duration_label(entry.duration_ms);
    let code = entry.code;
    let code_class = if code == 0 {
        "audit-code ok"
    } else {
        "audit-code error"
    };
    view! {
        <li class="audit-row">
            <div class="audit-meta">
                <span class=origin_class(entry.origin)>{origin_label(entry.origin)}</span>
                <time class="muted" datetime=at title=at_title>{when}</time>
                <span class="audit-duration">{duration}</span>
                <span class=code_class title=move || t("audit.exit_code")>{format!("exit {code}")}</span>
                <span class="grow"></span>
                {(!cwd.is_empty()).then(|| {
                    view! {
                        <span class="audit-cwd mono ellipsis" title=cwd.clone()>
                            {cwd.clone()}
                        </span>
                    }
                })}
            </div>
            <div class="audit-command">
                <code class="ellipsis" title=title>{command.clone()}</code>
                <span class="grow"></span>
                <button
                    type="button"
                    class="btn ghost sm"
                    aria-label=move || t("audit.copy")
                    title=move || t("audit.copy")
                    on:click=move |_| copy_to_clipboard(&copy)
                >
                    <Icon name="note" />
                </button>
                {has_output.then(|| {
                    view! {
                        <button
                            type="button"
                            class=move || {
                                if expanded.get() {
                                    "btn ghost sm active"
                                } else {
                                    "btn ghost sm"
                                }
                            }
                            aria-label=move || t("audit.toggle_output")
                            aria-expanded=move || if expanded.get() { "true" } else { "false" }
                            aria-controls=output_id.clone()
                            title=move || t("audit.view_output")
                            on:click=move |_| expanded.update(|open| *open = !*open)
                        >
                            <Icon name="chevron-down" />
                        </button>
                    }
                })}
            </div>
            <div class="audit-summary muted ellipsis" title=output.clone()>
                {summary}
            </div>
            {move || {
                expanded
                    .get()
                    .then(|| {
                        view! {
                            <pre id=output_id.clone() class="audit-output" aria-label=move || t("audit.output_aria")>
                                {output.clone()}
                            </pre>
                        }
                    })
            }}
        </li>
    }
}

/// Panel inferior con las ejecuciones más recientes de git y gh.
#[component]
pub fn AuditPanel(#[prop(into)] repo: String) -> impl IntoView {
    let store = Store::get();
    let base = StoredValue::new(repo.clone());
    let open = store.audit_panel_open(&repo);
    let state = store.repo(&repo);
    let entries = use_async(move || {
        state.tick.track();
        call(AuditLogEntries::default())
    });

    let filter_origin = RwSignal::new(None::<AuditOriginDto>);
    let filter_text = RwSignal::new(String::new());
    let clearing = RwSignal::new(false);

    let filtered = Memo::new(move |_| {
        let origin = filter_origin.get();
        let needle = filter_text.get().trim().to_lowercase();
        entries.data.with(|data| {
            data.as_ref()
                .map(|items| {
                    items
                        .iter()
                        .filter(|entry| origin.is_none_or(|wanted| entry.origin == wanted))
                        .filter(|entry| {
                            needle.is_empty()
                                || entry.command.to_lowercase().contains(&needle)
                                || entry.args.join(" ").to_lowercase().contains(&needle)
                                || entry.summary.to_lowercase().contains(&needle)
                                || entry.output.to_lowercase().contains(&needle)
                                || entry
                                    .cwd
                                    .as_deref()
                                    .is_some_and(|cwd| cwd.to_lowercase().contains(&needle))
                        })
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    });

    let total = move || entries.data.with(|data| data.as_ref().map_or(0, Vec::len));
    let shown = move || filtered.with(Vec::len);

    let clear = move || {
        if clearing.get_untracked() {
            return;
        }
        clearing.set(true);
        spawn(async move {
            match call(ClearAuditLog).await {
                Ok(()) => {
                    entries.reload();
                    store.success(t("audit.cleared"), None);
                }
                Err(e) => store.report(&e, &t("audit.clear_failed")),
            }
            clearing.try_set(false);
        });
    };

    view! {
        <section
            class=move || if open.get() { "audit-panel open" } else { "audit-panel collapsed" }
            aria-label=move || t("audit.title")
            aria-hidden=move || if open.get() { "false" } else { "true" }
        >
            <header class="audit-head">
                <button
                    type="button"
                    class="audit-title"
                    title=move || t("audit.title")
                    aria-expanded=move || if open.get() { "true" } else { "false" }
                    on:click=move |_| store.toggle_audit_panel(&base.get_value())
                >
                    <Icon name="list" />
                    {move || t("repo.audit")}
                    <span class="terminal-count">{total}</span>
                </button>

                <div class="audit-filters">
                    <div class="audit-seg" role="group" aria-label=move || t("audit.filter_origin")>
                        {origin_button(None, ts("audit.all"), filter_origin)}
                        {origin_button(Some(AuditOriginDto::Git), "git", filter_origin)}
                        {origin_button(Some(AuditOriginDto::Gh), "gh", filter_origin)}
                    </div>
                    <input
                        class="input audit-search"
                        type="search"
                        placeholder=move || t("audit.filter_placeholder")
                        aria-label=move || t("audit.filter_text")
                        prop:value=move || filter_text.get()
                        on:input=move |event| filter_text.set(event_target_value(&event))
                    />
                </div>

                <span class="grow"></span>
                <span class="muted audit-count" aria-live="polite">
                    {move || {
                        let n = shown();
                        let all = total();
                        if n == all { tp("audit.count_one", "audit.count_many", all) } else { tf("audit.count_filtered", &[("n", n.to_string()), ("all", all.to_string())]) }
                    }}
                </span>
                <button
                    type="button"
                    class="btn ghost sm"
                    aria-label=move || t("audit.refresh")
                    title=move || t("common.refresh")
                    on:click=move |_| entries.reload()
                >
                    <Icon name="refresh" />
                </button>
                <button
                    type="button"
                    class="btn ghost sm"
                    aria-label=move || t("audit.clear_log")
                    title=move || t("audit.clear")
                    disabled=move || clearing.get() || total() == 0
                    on:click=move |_| clear()
                >
                    <Icon name="close" />
                    {move || t("changes.clear")}
                </button>
                <button
                    type="button"
                    class="btn ghost sm"
                    aria-label=move || t("audit.collapse")
                    title=move || t("audit.collapse")
                    on:click=move |_| store.toggle_audit_panel(&base.get_value())
                >
                    <Icon name="chevron-down" />
                </button>
            </header>

            <div class="audit-body">
                {move || {
                    if entries.loading.get() && entries.data.get().is_none() {
                        view! {
                            <div class="audit-empty muted" role="status">
                                {move || t("audit.loading")}
                            </div>
                        }
                            .into_any()
                    } else if let Some(error) = entries.error.get() {
                        view! {
                            <div class="audit-empty" role="alert">
                                <strong>{move || t("audit.load_failed")}</strong>
                                <div class="muted">{error.message}</div>
                            </div>
                        }
                            .into_any()
                    } else if total() == 0 {
                        view! {
                            <div class="audit-empty">
                                <strong>{move || t("audit.empty_title")}</strong>
                                <div class="muted">
                                    {move || t("audit.empty_hint")}
                                </div>
                            </div>
                        }
                            .into_any()
                    } else if shown() == 0 {
                        view! {
                            <div class="audit-empty muted">
                                {move || t("audit.no_match")}
                            </div>
                        }
                            .into_any()
                    } else {
                        view! {
                            <ul class="audit-list" role="list">
                                {filtered
                                    .get()
                                    .into_iter()
                                    .map(|entry| view! { <AuditRow entry=entry /> })
                                    .collect_view()}
                            </ul>
                        }
                            .into_any()
                    }
                }}
            </div>
        </section>
    }
}
