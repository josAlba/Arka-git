//! F-11: panel de historial de archivo y panel de blame.

use arka_contract::{BlameDto, FileHistoryEntryDto, VcBlame, VcFileHistory};
use leptos::prelude::*;

use super::ui::{Avatar, Empty, StatusIcon};
use crate::format::hash_color;
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::{Store, ToastKind};
use crate::util::{copy_to_clipboard, format_date, spawn};

const HISTORY_PAGE: u32 = 30;

fn panel_header(
    title: &'static str,
    icon: &'static str,
    file: Signal<String>,
    on_close: Callback<()>,
) -> impl IntoView {
    view! {
        <div class="file-panel-head">
            <span class="icon"><Icon name=icon /></span>
            <strong>{title}</strong>
            <span class="muted mono ellipsis grow" title=move || file.get()>
                {move || file.get()}
            </span>
            <button
                class="btn ghost sm"
                aria-label=move || tf("file_history.close", &[("title", title.to_string())])
                title=move || t("file_history.back")
                on:click=move |_| on_close.run(())
            >
                <span class="icon"><Icon name="close" /></span>
            </button>
        </div>
    }
}

/// F-11: commits que tocaron el archivo, siguiendo renombrados.
#[component]
pub fn FileHistoryPanel(
    repo: String,
    #[prop(into)] file: Signal<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_open_commit: Callback<String>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let rows = RwSignal::new(Vec::<FileHistoryEntryDto>::new());
    let has_more = RwSignal::new(false);
    let loading = RwSignal::new(true);
    let error = RwSignal::new(None::<String>);
    let seq = StoredValue::new(0u64);

    let load = move |reset: bool, notify: bool| {
        let skip = if reset {
            0
        } else {
            rows.with_untracked(Vec::len) as u32
        };
        let id = seq.with_value(|n| n + 1);
        seq.set_value(id);
        loading.set(true);
        error.set(None);
        let path = file.get_untracked();
        let repo = repo.get_value();
        spawn(async move {
            let result = call(VcFileHistory {
                repo,
                path,
                skip,
                limit: HISTORY_PAGE,
            })
            .await;
            if seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            match result {
                Ok(page) => {
                    if reset {
                        rows.set(page.rows);
                    } else {
                        rows.update(|rows| rows.extend(page.rows));
                    }
                    has_more.set(page.has_more);
                }
                Err(e) => {
                    if reset {
                        rows.set(Vec::new());
                    }
                    error.set(Some(e.message.clone()));
                    if notify {
                        store.report(&e, &t("file_history.load_failed_toast"));
                    }
                }
            }
            loading.set(false);
        });
    };

    Effect::new(move |_| {
        let _ = file.get();
        has_more.set(false);
        load(true, true);
    });

    move || {
        let body = if loading.get() && rows.with(Vec::is_empty) {
            view! { <Empty title=move || t("file_history.loading") /> }.into_any()
        } else if let Some(message) = error.get() {
            view! {
                <div class="callout danger file-panel-error" role="alert">
                    <div>
                        <strong>{move || t("file_history.load_failed")}</strong>
                        <div class="muted">{message}</div>
                    </div>
                </div>
            }
            .into_any()
        } else if rows.with(Vec::is_empty) {
            view! {
                <Empty icon="list" title=move || t("file_history.no_commits")>
                    <span class="muted">
                        {move || t("file_history.no_commits_hint")}
                    </span>
                </Empty>
            }
            .into_any()
        } else {
            view! {
                <div class="file-history-list" role="list">
                    <For
                        each=move || rows.get()
                        key=|row| row.hash.clone()
                        children=move |row| {
                            let hash_for_open = row.hash.clone();
                            let hash_for_copy = row.hash.clone();
                            let author = row.author_name.clone();
                            let email = row.author_email.clone();
                            let summary = row.summary.clone();
                            let previous_path = StoredValue::new(
                                row.previous_path.clone().unwrap_or_default(),
                            );
                            let has_previous_path = !previous_path.get_value().is_empty();
                            let aria = format!(
                                "Abrir el commit {}: {}",
                                row.short_hash, row.summary
                            );
                            view! {
                                <div class="file-history-row" role="listitem">
                                    <button
                                        class="file-history-main"
                                        aria-label=aria
                                        title=format!("{} · {}", row.summary, row.short_hash)
                                        on:click=move |_| on_open_commit.run(hash_for_open.clone())
                                    >
                                        <Avatar name=author email=email size=24 />
                                        <span class="file-history-text">
                                            <span class="summary ellipsis">{summary}</span>
                                            <span class="file-history-meta">
                                                <span>{row.author_name.clone()}</span>
                                                <span>{format_date(&row.date)}</span>
                                                <Show when=move || has_previous_path>
                                                    <span class="file-history-rename">
                                                        <Icon name="swap" />
                                                        {move || previous_path.get_value()}
                                                    </span>
                                                </Show>
                                            </span>
                                        </span>
                                        <StatusIcon status=row.status.clone() />
                                        <span class="mono muted file-history-hash">
                                            {row.short_hash.clone()}
                                        </span>
                                    </button>
                                    <button
                                        class="btn ghost sm"
                                        title="Copiar hash"
                                        aria-label=format!("Copiar el hash {}", row.short_hash)
                                        on:click=move |_| {
                                            copy_to_clipboard(&hash_for_copy);
                                            store.toast(ToastKind::Info, t("graph.copy_hash"), None);
                                        }
                                    >
                                        "⧉"
                                    </button>
                                </div>
                            }
                        }
                    />
                    <Show when=move || has_more.get()>
                        <div class="file-panel-more">
                            <button
                                class="btn sm"
                                disabled=move || loading.get()
                                on:click=move |_| load(false, true)
                            >
                                <Show when=move || loading.get()>
                                    <span class="spinner"></span>
                                </Show>
                                {move || t("file_history.load_more")}
                            </button>
                        </div>
                    </Show>
                </div>
            }
            .into_any()
        };
        view! {
            <section class="file-panel" aria-label=move || t("file_history.title")>
                {panel_header(ts("repo.history"), "list", file, on_close)}
                {body}
            </section>
        }
        .into_any()
    }
}

/// F-11: blame agrupado por commit, con metadatos y código en dos columnas.
#[component]
pub fn BlamePanel(
    repo: String,
    #[prop(into)] file: Signal<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_open_commit: Callback<String>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let report = RwSignal::new(None::<BlameDto>);
    let loading = RwSignal::new(true);
    let error = RwSignal::new(None::<String>);
    let seq = StoredValue::new(0u64);

    let load = move || {
        let id = seq.with_value(|n| n + 1);
        seq.set_value(id);
        loading.set(true);
        error.set(None);
        let path = file.get_untracked();
        let repo = repo.get_value();
        spawn(async move {
            let result = call(VcBlame { repo, path }).await;
            if seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            match result {
                Ok(data) => report.set(Some(data)),
                Err(e) => {
                    report.set(None);
                    error.set(Some(e.message));
                }
            }
            loading.set(false);
        });
    };

    Effect::new(move |_| {
        let _ = file.get();
        load();
    });

    move || {
        let body = if loading.get() && report.with(Option::is_none) {
            view! { <Empty title=move || t("file_history.blame_loading") /> }.into_any()
        } else if let Some(message) = error.get() {
            view! {
                <div class="callout danger file-panel-error" role="alert">
                    <div>
                        <strong>{move || t("file_history.blame_failed")}</strong>
                        <div class="muted">{message}</div>
                    </div>
                </div>
            }
            .into_any()
        } else if let Some(data) = report.get() {
            if data.binary {
                view! {
                    <Empty icon="file" title=move || t("file_history.binary")>
                        <span class="muted">
                            "git no puede atribuir líneas de un archivo binario."
                        </span>
                    </Empty>
                }
                .into_any()
            } else if data.groups.is_empty() {
                view! {
                    <Empty icon="file" title=move || t("file_history.empty_file")>
                        <span class="muted">{move || t("file_history.no_lines")}</span>
                    </Empty>
                }
                .into_any()
            } else {
                let groups = data
                    .groups
                    .into_iter()
                    .map(|group| {
                        let color = hash_color(if group.author_email.is_empty() {
                            &group.author_name
                        } else {
                            &group.author_email
                        });
                        let open_hash = group.hash.clone();
                        let copy_hash = group.hash.clone();
                        let aria = format!(
                            "Commit {} de {}, {} líneas",
                            group.short_hash,
                            group.author_name,
                            group.lines.len()
                        );
                        let lines = group
                            .lines
                            .into_iter()
                            .map(|line| {
                                let text = line.text.clone();
                                view! {
                                    <div class="blame-line">
                                        <span class="no" aria-hidden="true">
                                            {line.line_no}
                                        </span>
                                        <span class="text">{line.text.clone()}</span>
                                        <button
                                            class="btn ghost sm blame-copy"
                                            title=format!("Copiar la línea {}", line.line_no)
                                            aria-label=format!("Copiar la línea {}", line.line_no)
                                            on:click=move |_| {
                                                copy_to_clipboard(&text);
                                                store.toast(ToastKind::Info, "Línea copiada", None);
                                            }
                                        >
                                            "⧉"
                                        </button>
                                    </div>
                                }
                            })
                            .collect_view();
                        view! {
                            <section
                                class=if group.uncommitted {
                                    "blame-group uncommitted"
                                } else {
                                    "blame-group"
                                }
                                style=format!("--blame-color: {color}")
                                aria-label=aria
                                role="listitem"
                            >
                                <div class="blame-meta">
                                    <div class="row blame-author">
                                        <Avatar
                                            name=group.author_name.clone()
                                            email=group.author_email.clone()
                                            size=26
                                        />
                                        <span class="col blame-author-text">
                                            <strong class="ellipsis">
                                                {if group.uncommitted {
                                                    "Sin commit".to_string()
                                                } else {
                                                    group.author_name.clone()
                                                }}
                                            </strong>
                                            <span class="muted ellipsis">
                                                {group.author_email.clone()}
                                            </span>
                                        </span>
                                    </div>
                                    <div class="blame-info">
                                        <span>{format_date(&group.date)}</span>
                                        <span class="mono">{group.short_hash.clone()}</span>
                                    </div>
                                    <div class="row blame-actions">
                                        <button
                                            class="btn ghost sm"
                                            title="Abrir el commit en el historial"
                                            aria-label=format!(
                                                "Abrir el commit {} en el historial",
                                                group.short_hash,
                                            )
                                            disabled=group.uncommitted
                                            on:click=move |_| on_open_commit.run(open_hash.clone())
                                        >
                                            <span class="icon"><Icon name="branch" /></span>
                                            "Ver commit"
                                        </button>
                                        <button
                                            class="btn ghost sm"
                                            title="Copiar hash"
                                            aria-label=format!("Copiar el hash {}", group.short_hash)
                                            disabled=group.uncommitted
                                            on:click=move |_| {
                                                copy_to_clipboard(&copy_hash);
                                                store.toast(ToastKind::Info, t("graph.copy_hash"), None);
                                            }
                                        >
                                            "⧉"
                                        </button>
                                    </div>
                                </div>
                                <div class="blame-code">{lines}</div>
                            </section>
                        }
                    })
                    .collect_view();
                view! {
                    <div class="blame" role="list" aria-label=move || t("file_history.blame_aria")>
                        {groups}
                    </div>
                }
                .into_any()
            }
        } else {
            view! { <Empty title=move || t("file_history.no_blame") /> }.into_any()
        };
        view! {
            <section class="file-panel" aria-label=move || t("file_history.blame_panel")>
                {panel_header(ts("changes.blame"), "user", file, on_close)}
                {body}
            </section>
        }
        .into_any()
    }
}
