//! F-13: pestaña GitHub de la vista del repositorio.
//!
//! Estado de `gh`, PRs abiertas con checks, detalle, wizard de creación y checkout con
//! confirmación. F-13.5 añade issues con filtros, detalle seguro, creación y rama desde issue.

use std::collections::BTreeSet;

use arka_contract::{
    BranchDto, BranchesDto, GeneratePullRequest, GhCheckoutPullRequest, GhCreateIssue,
    GhCreateIssueBranch, GhCreatePullRequest, GhIssue, GhIssues, GhMarkAllNotificationsRead,
    GhMarkNotificationRead, GhNotificationDto, GhNotifications, GhPullRequest, GhPullRequests,
    GhStatus, GhStatusDto, IssueDto, OpenExternal, PullRequestDto, Stash, StatusDto, VcBranches,
    VcStatus,
};
use leptos::prelude::*;

use crate::components::model_switcher::ModelSwitcher;
use crate::components::syntax_code::code_view;
use crate::components::ui::{
    Avatar, Callout, CommandPreview, Dialog, Empty, Field, Toggle, ViewHeader, Wizard,
};
use crate::entity_status::{GhGate, gh_gate};
use crate::format::{basename, branch_name_problem, issue_branch_name};
use crate::i18n::{t, tf, tp, tpf, ts};
use crate::icons::Icon;
use crate::ipc::{Cancel, call, stream};
use crate::markdown::{Align, Block, Inline, parse_blocks, parse_inline};
use crate::review::pr_target;
use crate::store::Store;
use crate::syntax::Language;
use crate::util::{
    copy_to_clipboard, format_date, relative_time, spawn, use_async, use_async_keyed,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum GhTab {
    PullRequests,
    Issues,
    Notifications,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NotificationFilter {
    All,
    Unread,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PrFilter {
    All,
    Mine,
    Review,
}

impl PrFilter {
    fn label(self) -> &'static str {
        match self {
            PrFilter::All => ts("github.all"),
            PrFilter::Mine => ts("github.mine"),
            PrFilter::Review => ts("github.review"),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum IssueFilter {
    All,
    Mine,
    Label(String),
}

fn check_icon(state: &str) -> &'static str {
    match state {
        "success" => "check",
        "failure" => "close",
        "pending" => "refresh",
        "skipped" | "neutral" => "menu",
        _ => "swap",
    }
}

fn check_text(state: &str) -> &'static str {
    match state {
        "success" => ts("github.checks_ok"),
        "failure" => ts("github.checks_failed"),
        "pending" => ts("github.checks_running"),
        "skipped" => ts("github.checks_skipped"),
        "neutral" => ts("github.checks_unknown"),
        _ => ts("github.checks_none"),
    }
}

fn notification_icon(item_type: &str) -> &'static str {
    match item_type {
        "PullRequest" => "pull-request",
        "Issue" => "list",
        "Discussion" => "note",
        "Release" => "tag",
        "Commit" => "branch",
        "CheckSuite" => "check",
        _ => "bell",
    }
}

fn notification_type_label(item_type: &str) -> &'static str {
    match item_type {
        "PullRequest" => ts("github.prs"),
        "Issue" => ts("github.issues"),
        "Discussion" => ts("github.discussion"),
        "Release" => "Release",
        "Commit" => ts("common.commit"),
        "CheckSuite" => ts("github.checks"),
        _ => ts("github.activity"),
    }
}

fn notification_reason_label(reason: &str) -> &'static str {
    match reason {
        "review_requested" => ts("github.review_requested"),
        "approval_requested" => ts("github.approval_requested"),
        "mention" | "team_mention" => ts("github.mention"),
        "assign" => ts("github.assigned"),
        "author" => ts("github.your_activity"),
        "comment" => ts("github.comment"),
        "ci_activity" => "CI",
        "state_change" => ts("github.state_change"),
        "security_alert" => ts("github.security"),
        "invitation" => ts("github.invitation"),
        "subscribed" => ts("github.subscribed"),
        "manual" => ts("github.manual"),
        _ => ts("github.notification"),
    }
}

fn split_list(raw: &str) -> Vec<String> {
    raw.split([',', ';', ' '])
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .collect()
}

fn dirty_count(status: &StatusDto) -> usize {
    status.staged.len() + status.unstaged.len() + status.conflicted.len()
}

fn current_user(status: &Option<GhStatusDto>) -> String {
    status
        .as_ref()
        .and_then(|s| s.user.clone())
        .unwrap_or_default()
}

fn open_url(url: String) {
    if url.is_empty() {
        return;
    }
    spawn(async move {
        let _ = call(OpenExternal { url }).await;
    });
}

// ─────────────── Markdown seguro (F-13.5) ───────────────

/// Fragmentos en línea (código, énfasis, enlaces) como nodos seguros; también los usa el asistente.
pub(crate) fn inline_nodes(text: &str) -> AnyView {
    let parts: Vec<AnyView> = parse_inline(text)
        .into_iter()
        .map(|part| match part {
            Inline::Text(text) => view! { <span>{text}</span> }.into_any(),
            Inline::Code(text) => view! { <code class="gh-md-code">{text}</code> }.into_any(),
            Inline::Strong(text) => view! { <strong>{text}</strong> }.into_any(),
            Inline::Emphasis(text) => view! { <em>{text}</em> }.into_any(),
            Inline::Break => view! { <br /> }.into_any(),
            Inline::Link { text, url } => {
                let title = url.clone();
                view! {
                    <button
                        type="button"
                        class="gh-md-link"
                        title=title
                        on:click=move |_| open_url(url.clone())
                    >
                        {text}
                    </button>
                }
                .into_any()
            }
        })
        .collect();
    parts.into_any()
}

/// #392: tabla Markdown con scroll horizontal propio (no estira el panel que la contiene).
pub(crate) fn table_view(
    header: Vec<String>,
    align: Vec<Align>,
    rows: Vec<Vec<String>>,
) -> AnyView {
    let style = move |i: usize| match align.get(i).copied().unwrap_or(Align::None) {
        Align::None => None,
        Align::Left => Some("text-align: left"),
        Align::Center => Some("text-align: center"),
        Align::Right => Some("text-align: right"),
    };
    let head: Vec<AnyView> = header
        .iter()
        .enumerate()
        .map(|(i, cell)| {
            view! { <th scope="col" style=style(i)>{inline_nodes(cell)}</th> }.into_any()
        })
        .collect();
    let body: Vec<AnyView> = rows
        .iter()
        .map(|row| {
            let cells: Vec<AnyView> = row
                .iter()
                .enumerate()
                .map(|(i, cell)| view! { <td style=style(i)>{inline_nodes(cell)}</td> }.into_any())
                .collect();
            view! { <tr>{cells}</tr> }.into_any()
        })
        .collect();
    view! {
        <div class="md-table-wrap" tabindex="0">
            <table class="md-table">
                <thead><tr>{head}</tr></thead>
                <tbody>{body}</tbody>
            </table>
        </div>
    }
    .into_any()
}

fn block_view(block: Block) -> AnyView {
    match block {
        Block::Heading { level, text } => match level {
            1 | 2 => view! { <h3 class="gh-md-h">{inline_nodes(&text)}</h3> }.into_any(),
            3 | 4 => view! { <h4 class="gh-md-h">{inline_nodes(&text)}</h4> }.into_any(),
            _ => view! { <h5 class="gh-md-h">{inline_nodes(&text)}</h5> }.into_any(),
        },
        Block::Paragraph(text) => view! { <p class="gh-md-p">{inline_nodes(&text)}</p> }.into_any(),
        Block::Code { language, text } => {
            let label = language.clone();
            let lang = language
                .as_deref()
                .map(Language::from_fence)
                .unwrap_or(Language::PlainText);
            view! {
                <pre class="gh-md-pre">
                    {label.map(|language| view! { <span class="gh-md-lang">{language}</span> })}
                    <code>{code_view(lang, &text)}</code>
                </pre>
            }
            .into_any()
        }
        Block::List(items) => {
            let rows: Vec<AnyView> = items
                .into_iter()
                .map(|item| view! { <li>{inline_nodes(&item)}</li> }.into_any())
                .collect();
            view! { <ul class="gh-md-list">{rows}</ul> }.into_any()
        }
        Block::Quote(text) => {
            view! { <blockquote class="gh-md-quote">{inline_nodes(&text)}</blockquote> }.into_any()
        }
        Block::Table {
            header,
            align,
            rows,
        } => table_view(header, align, rows),
        Block::Rule => view! { <hr class="md-rule" /> }.into_any(),
    }
}

/// Pinta el cuerpo sin `inner_html`: todo el Markdown se convierte en nodos de texto seguros.
#[component]
pub(crate) fn MarkdownBody(body: String) -> impl IntoView {
    view! {
        <div class="gh-md">
            {if body.trim().is_empty() {
                view! { <p class="muted">{move || t("github.no_description")}</p> }.into_any()
            } else {
                parse_blocks(&body)
                    .into_iter()
                    .map(block_view)
                    .collect_view()
                    .into_any()
            }}
        </div>
    }
}

// ─────────────── Estado de gh (F-13.1) ───────────────

#[component]
pub(crate) fn GhStatusCard(
    #[prop(into)] status: Signal<Option<GhStatusDto>>,
    #[prop(into)] error: Signal<Option<String>>,
    #[prop(into)] on_retry: Callback<()>,
    /// #276: la vista que ya tiene «Actualizar» en su cabecera no repite el botón.
    #[prop(optional)]
    hide_refresh: bool,
) -> impl IntoView {
    let store = Store::get();
    view! {
        {move || {
            if let Some(message) = error.get() {
                return view! {
                    <div class="gh-guide">
                        <Callout kind="danger">{message}</Callout>
                        <button class="btn" on:click=move |_| on_retry.run(())>
                            <Icon name="refresh" /> " " {move || t("github.recheck")}
                        </button>
                    </div>
                }
                    .into_any();
            }
            let Some(s) = status.get() else {
                return view! {
                    <div class="gh-guide" aria-live="polite">
                        <div class="gh-guide-icon"><span class="spinner"></span></div>
                        <div>
                            <strong>{move || t("github.checking")}</strong>
                            <p class="muted">{move || t("github.detecting")}</p>
                        </div>
                    </div>
                }
                    .into_any();
            };
            if !s.installed {
                return view! {
                    <div class="gh-guide">
                        <div class="gh-guide-icon"><Icon name="cloud" /></div>
                        <div class="grow">
                            <strong>{move || t("github.missing_title")}</strong>
                            <p class="muted">
                                {s.detail.clone().unwrap_or_else(|| {
                                    t("github.missing_hint")
                                })}
                            </p>
                            <div class="row">
                                <button
                                    class="btn primary"
                                    on:click=move |_| open_url("https://cli.github.com".into())
                                >
                                    <Icon name="download" /> " " {move || t("github.install")}
                                </button>
                                <button class="btn ghost" on:click=move |_| on_retry.run(())>
                                    <Icon name="refresh" /> " " {move || t("github.recheck")}
                                </button>
                            </div>
                        </div>
                    </div>
                }
                    .into_any();
            }
            if !s.authenticated {
                return view! {
                    <div class="gh-guide">
                        <div class="gh-guide-icon"><Icon name="key" /></div>
                        <div class="grow">
                            <strong>{move || t("github.no_session_title")}</strong>
                            <p class="muted">
                                {s.detail.clone().unwrap_or_else(|| {
                                    t("github.no_session_hint")
                                })}
                            </p>
                            <CommandPreview>"gh auth login"</CommandPreview>
                            <div class="row">
                                <button
                                    class="btn primary"
                                    on:click=move |_| {
                                        copy_to_clipboard("gh auth login");
                                        store.success(t("github.command_copied"), Some(t("github.paste_terminal")));
                                    }
                                >
                                    <Icon name="note" /> " " {move || t("github.copy_command")}
                                </button>
                                <button class="btn ghost" on:click=move |_| on_retry.run(())>
                                    <Icon name="refresh" /> " " {move || t("github.recheck")}
                                </button>
                            </div>
                        </div>
                    </div>
                }
                    .into_any();
            }
            view! {
                <div class="gh-account">
                    <Avatar name=s.user.clone().unwrap_or_else(|| "gh".into()) size=22 />
                    <div class="gh-account-name">
                        <strong>
                            "@" {s.user.clone().unwrap_or_else(|| t("github.user_fallback"))}
                        </strong>
                        <span class="muted">
                            {s.host.clone().unwrap_or_else(|| "github.com".into())}
                        </span>
                    </div>
                    <span class="gh-dot" title=move || t("github.ready")></span>
                    <span class="badge" title=move || t("github.version_title")>
                        "gh " {s.version.clone().unwrap_or_else(|| t("github.installed"))}
                    </span>
                    <div class="grow"></div>
                    {(!hide_refresh)
                        .then(|| {
                            view! {
                                <button
                                    class="btn ghost sm"
                                    on:click=move |_| on_retry.run(())
                                    title=move || t("github.refresh_title")
                                >
                                    <Icon name="refresh" /> " " {move || t("common.refresh")}
                                </button>
                            }
                        })}
                </div>
            }
                .into_any()
        }}
    }
}

/// #278: GitHub sin `gh` listo: un único estado vacío con la acción para continuar.
#[component]
fn GhBlocked(
    gate: GhGate,
    detail: Option<String>,
    #[prop(into)] on_retry: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let (title, icon, hint) = match gate {
        GhGate::Missing => (t("github.missing_title"), "cloud", t("github.missing_hint")),
        GhGate::Failed => (t("github.status_failed"), "warn", String::new()),
        _ => (
            t("github.no_session_title"),
            "key",
            t("github.no_session_hint"),
        ),
    };
    let hint = detail.filter(|d| !d.is_empty()).unwrap_or(hint);
    let recheck = move || {
        view! {
            <button class="btn" on:click=move |_| on_retry.run(())>
                <Icon name="refresh" /> " " {move || t("github.recheck")}
            </button>
        }
    };
    let actions = match gate {
        GhGate::Missing => view! {
            <div class="row gh-blocked-actions">
                <button class="btn primary" on:click=move |_| open_url("https://cli.github.com".into())>
                    <Icon name="download" /> " " {move || t("github.install")}
                </button>
                {recheck()}
            </div>
        }
        .into_any(),
        GhGate::SignedOut => view! {
            <CommandPreview>"gh auth login"</CommandPreview>
            <div class="row gh-blocked-actions">
                <button
                    class="btn primary"
                    on:click=move |_| {
                        copy_to_clipboard("gh auth login");
                        store.success(t("github.command_copied"), Some(t("github.paste_terminal")));
                    }
                >
                    <Icon name="note" /> " " {move || t("github.copy_command")}
                </button>
                {recheck()}
            </div>
        }
        .into_any(),
        _ => recheck().into_any(),
    };
    view! {
        <div class="gh-placeholder gh-blocked">
            <Empty title=title icon=icon>
                {(!hint.is_empty()).then(|| view! { <p class="muted">{hint}</p> })}
                {actions}
                <p class="muted gh-session-note">{move || t("github.session_note")}</p>
            </Empty>
        </div>
    }
}

// ─────────────── Crear PR (F-13.3) ───────────────

#[component]
pub(crate) fn CreatePullRequestWizard(
    repo: String,
    #[prop(into)] branches: Signal<Option<BranchesDto>>,
    /// F-12.9: propuesta del asistente para el título/cuerpo.
    #[prop(optional, into)]
    initial_title: Option<String>,
    #[prop(optional, into)] initial_body: Option<String>,
    /// F-30: ramas precargadas desde la vista «Comparar».
    #[prop(optional, into)]
    initial_base: Option<String>,
    #[prop(optional, into)] initial_head: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let base = RwSignal::new(initial_base.unwrap_or_default());
    let head = RwSignal::new(initial_head.unwrap_or_default());
    let title = RwSignal::new(initial_title.unwrap_or_default());
    let body = RwSignal::new(initial_body.unwrap_or_default());
    let draft = RwSignal::new(false);
    let reviewers = RwSignal::new(String::new());
    let labels = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    // F-12.4: propuesta de título/descripción en streaming; el usuario la edita y confirma.
    let ai_running = RwSignal::new(false);
    let ai_streaming = RwSignal::new(String::new());
    let ai_error = RwSignal::new(None::<String>);
    let cancel_ai = StoredValue::new(None::<Cancel>);

    let locals = move || branches.get().map(|b| b.local).unwrap_or_default();
    let find = move |name: &str| locals().into_iter().find(|b| b.short_name == name);
    let published = move |b: &Option<BranchDto>| {
        b.as_ref()
            .is_some_and(|b| b.upstream.is_some() || b.counterpart)
    };

    // Rama base por defecto: main, develop o la primera; head: la actual (distinta de base).
    Effect::new(move |_| {
        let Some(list) = branches.get() else {
            return;
        };
        if base.get_untracked().is_empty() {
            let preferred = ["main", "master", "develop"]
                .into_iter()
                .find(|n| list.local.iter().any(|b| b.short_name == *n))
                .map(str::to_string)
                .or_else(|| list.local.first().map(|b| b.short_name.clone()));
            if let Some(name) = preferred {
                base.set(name);
            }
        }
        if head.get_untracked().is_empty() {
            let selected_base = base.get_untracked();
            let current = list
                .local
                .iter()
                .find(|b| b.is_current && b.short_name != selected_base)
                .or_else(|| list.local.iter().find(|b| b.short_name != selected_base))
                .map(|b| b.short_name.clone());
            if let Some(name) = current {
                head.set(name);
            }
        }
    });

    let head_branch = move || find(&head.get());
    let head_published = move || published(&head_branch());
    let same = move || !base.get().is_empty() && base.get() == head.get();
    let ai_blocked = Signal::derive(move || {
        base.get().trim().is_empty() || head.get().trim().is_empty() || same() || !head_published()
    });
    let generate = Callback::new(move |()| {
        if ai_running.get_untracked() || ai_blocked.get_untracked() {
            return;
        }
        ai_running.set(true);
        ai_error.set(None);
        ai_streaming.set(String::new());
        let (fut, cancel) = stream(
            GeneratePullRequest {
                repo: path.get_value(),
                base: base.get_untracked(),
                head: head.get_untracked(),
            },
            move |chunk| {
                ai_streaming.try_update(|text| text.push_str(&chunk));
            },
        );
        cancel_ai.set_value(Some(cancel));
        spawn(async move {
            let result = fut.await;
            ai_running.try_set(false);
            cancel_ai.set_value(None);
            match result {
                Ok(suggestion) => {
                    title.try_set(suggestion.title);
                    body.try_set(suggestion.body);
                    ai_streaming.try_set(String::new());
                }
                Err(e) if e.code == "ai.not-configured" => {
                    ai_streaming.try_set(String::new());
                    store.set_ai_wizard(true);
                }
                Err(e) if e.code == "ai.cancelled" => {
                    ai_streaming.try_set(String::new());
                }
                Err(e) => {
                    ai_streaming.try_set(String::new());
                    ai_error.try_set(Some(e.message));
                }
            }
        });
    });
    let step_problem = move || {
        if step.get() == 0 {
            if base.get().is_empty() {
                Some(t("github.pr_base_required"))
            } else if head.get().is_empty() {
                Some(t("github.pr_head_required"))
            } else if same() {
                Some(t("github.pr_branches_differ"))
            } else if !head_published() {
                Some(tf("github.pr_head_unpublished", &[("name", head.get())]))
            } else {
                None
            }
        } else if step.get() == 1 && title.get().trim().is_empty() {
            Some(t("github.pr_title_required"))
        } else {
            None
        }
    };
    let command = move || {
        let base_value = base.get();
        let head_value = head.get();
        let mut command = format!(
            "gh pr create --base {} --head {} --title \"{}\" --body-file -",
            if base_value.is_empty() {
                "<base>".to_string()
            } else {
                base_value
            },
            if head_value.is_empty() {
                "<head>".to_string()
            } else {
                head_value
            },
            title.get().replace('"', "\\\"")
        );
        if draft.get() {
            command.push_str(" --draft");
        }
        for reviewer in split_list(&reviewers.get()) {
            command.push_str(&format!(" --reviewer {reviewer}"));
        }
        for label in split_list(&labels.get()) {
            command.push_str(&format!(" --label {label}"));
        }
        command
    };

    let create = move || {
        if busy.get_untracked() || step_problem().is_some() {
            return;
        }
        busy.set(true);
        let msg = GhCreatePullRequest {
            repo: path.get_value(),
            base: base.get_untracked(),
            head: head.get_untracked(),
            title: title.get_untracked().trim().to_string(),
            body: body.get_untracked(),
            draft: draft.get_untracked(),
            reviewers: split_list(&reviewers.get_untracked()),
            labels: split_list(&labels.get_untracked()),
        };
        spawn(async move {
            match call(msg).await {
                Ok(created) => {
                    store.success(
                        tf(
                            "github.pr_created",
                            &[("number", created.number.to_string())],
                        ),
                        Some(if created.url.is_empty() {
                            t("github.pr_created_hint")
                        } else {
                            created.url.clone()
                        }),
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("github.pr_create_failed")),
            }
            busy.try_set(false);
        });
    };

    let body_step = move || {
        let list = locals();
        match step.get() {
            0 => {
                let base_list = list.clone();
                view! {
                    <div class="wizard-grid">
                        <Field
                            label=move || t("github.pr_base_label")
                            help=move || t("github.pr_base_help")
                        >
                            <select
                                class="select"
                                aria-label=move || t("github.pr_base_label")
                                on:change=move |e| base.set(event_target_value(&e))
                            >
                                {base_list
                                    .into_iter()
                                    .map(|b| {
                                        let name = b.short_name.clone();
                                        let selected = move || base.get() == name;
                                        view! {
                                            <option value=b.short_name.clone() selected=selected>
                                                {b.short_name.clone()}
                                            </option>
                                        }
                                    })
                                    .collect_view()}
                            </select>
                        </Field>
                        <Field
                            label=move || t("github.pr_head_label")
                            help=move || t("github.pr_head_help")
                        >
                            <select
                                class="select"
                                aria-label=move || t("github.pr_head_label")
                                on:change=move |e| head.set(event_target_value(&e))
                            >
                                {list
                                    .into_iter()
                                    .map(|b| {
                                        let name = b.short_name.clone();
                                        let selected = move || head.get() == name;
                                        let unpublished = !(b.upstream.is_some() || b.counterpart);
                                        view! {
                                            <option value=b.short_name.clone() selected=selected>
                                                {b.short_name.clone()}
                                                {unpublished.then_some(t("github.pr_unpublished_suffix"))}
                                            </option>
                                        }
                                    })
                                    .collect_view()}
                            </select>
                        </Field>
                    </div>
                    <div class="gh-branch-flow">
                        <span class="badge">
                            <Icon name="branch" /> " " {move || head.get()}
                        </span>
                        <span class="muted">"→"</span>
                        <span class="badge">
                            <Icon name="branch" /> " " {move || base.get()}
                        </span>
                    </div>
                    {move || {
                        (!head_published() && !head.get().is_empty())
                            .then(|| {
                                view! {
                                    <Callout kind="warn">
                                        {move || t("github.pr_unpublished_prefix")} <strong>{head.get()}</strong>
                                        {move || t("github.pr_unpublished_hint")}
                                    </Callout>
                                }
                            })
                    }}
                    <CommandPreview>{command}</CommandPreview>
                }
                    .into_any()
            }
            1 => view! {
                <Field label=move || t("github.pr_title_label")>
                    <input
                        class="input"
                        aria-label=move || t("github.pr_title_aria")
                        prop:value=move || title.get()
                        on:input=move |e| title.set(event_target_value(&e))
                        placeholder=move || t("github.pr_title_hint")
                        autofocus
                    />
                </Field>
                <Field label=move || t("github.pr_desc_label") help=move || t("github.pr_desc_help")>
                    <textarea
                        class="textarea"
                        aria-label=move || t("github.pr_desc_aria")
                        rows="8"
                        prop:value=move || body.get()
                        on:input=move |e| body.set(event_target_value(&e))
                        placeholder=move || t("github.pr_body_placeholder")
                    ></textarea>
                </Field>
                <div class="pr-ai" aria-label=move || t("github.pr_ai_label")>
                    <div class="pr-ai-head">
                        <span class="icon"><Icon name="sparkle" /></span>
                        <div class="grow">
                            <strong>{move || t("github.pr_ai_title")}</strong>
                            <div class="muted">
                                {move || t("github.pr_ai_hint")}
                            </div>
                            <div class="pr-ai-model">
                                <ModelSwitcher disabled=Signal::derive(move || ai_running.get()) />
                            </div>
                        </div>
                        {move || {
                            if ai_running.get() {
                                view! {
                                    <button
                                        class="btn sm"
                                        aria-label=move || t("github.pr_ai_stop_aria")
                                        on:click=move |_| {
                                            if let Some(cancel) = cancel_ai.get_value() {
                                                cancel.cancel();
                                            }
                                        }
                                    >
                                        <span class="spinner"></span>
                                        {move || format!(" {}", t("common.stop"))}
                                    </button>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <button
                                        class="btn ai sm"
                                        aria-label=move || t("github.pr_ai_generate_aria")
                                        title=move || t("github.pr_ai_generate_hint")
                                        disabled=move || ai_blocked.get()
                                        on:click=move |_| generate.run(())
                                    >
                                        <span class="icon"><Icon name="sparkle" /></span>
                                        {move || format!(" {}", t("changes.generate_ai"))}
                                    </button>
                                }
                                    .into_any()
                            }
                        }}
                    </div>
                    {move || {
                        let text = ai_streaming.get();
                        (ai_running.get() && !text.trim().is_empty())
                            .then(|| {
                                view! {
                                    <pre class="pr-ai-stream" aria-live="polite">
                                        {text}
                                    </pre>
                                }
                            })
                    }}
                    {move || {
                        ai_error
                            .get()
                            .map(|message| view! { <Callout kind="warn">{message}</Callout> })
                    }}
                    {move || {
                        (!head_published() && !head.get().is_empty())
                            .then(|| {
                                view! {
                                    <p class="muted pr-ai-note">
                                        {move || t("github.pr_ai_unpublished")}
                                    </p>
                                }
                            })
                    }}
                </div>
                <CommandPreview>{command}</CommandPreview>
            }
                .into_any(),
            2 => view! {
                <Toggle
                    checked=draft
                    on_change=move |v| draft.set(v)
                    label=move || t("github.pr_draft")
                />
                <Field
                    label=move || t("github.pr_reviewers_label")
                    help=move || t("github.pr_reviewers_help")
                >
                    <input
                        class="input"
                        aria-label=move || t("github.pr_reviewers_label")
                        prop:value=move || reviewers.get()
                        on:input=move |e| reviewers.set(event_target_value(&e))
                        placeholder="hubot, monalisa"
                    />
                </Field>
                <Field label=move || t("github.pr_labels_label") help=move || t("github.pr_labels_help")>
                    <input
                        class="input"
                        aria-label=move || t("github.pr_labels_label")
                        prop:value=move || labels.get()
                        on:input=move |e| labels.set(event_target_value(&e))
                        placeholder="bug, ui"
                    />
                </Field>
                <CommandPreview>{command}</CommandPreview>
            }
                .into_any(),
            _ => view! {
                <div class="summary">
                    <div class="summary-row">
                        <span class="muted">{move || t("github.pr_summary_branches")}</span>
                        <strong class="mono">{move || format!("{} → {}", head.get(), base.get())}</strong>
                    </div>
                    <div class="summary-row">
                        <span class="muted">{move || t("github.pr_summary_title")}</span>
                        <strong>{move || title.get()}</strong>
                    </div>
                    <div class="summary-row">
                        <span class="muted">{move || t("github.pr_summary_type")}</span>
                        <strong>{move || if draft.get() { t("github.draft_badge") } else { t("github.pr_ready_review") }}</strong>
                    </div>
                    {(!reviewers.get().trim().is_empty())
                        .then(|| {
                            let r = reviewers.get();
                            view! {
                                <div class="summary-row">
                                    <span class="muted">{move || t("github.pr_summary_reviewers")}</span>
                                    <strong>{r}</strong>
                                </div>
                            }
                        })}
                    {(!labels.get().trim().is_empty())
                        .then(|| {
                            let l = labels.get();
                            view! {
                                <div class="summary-row">
                                    <span class="muted">{move || t("github.pr_summary_labels")}</span>
                                    <strong>{l}</strong>
                                </div>
                            }
                        })}
                    {(!body.get().trim().is_empty())
                        .then(|| {
                            let b = body.get();
                            view! {
                                <div class="gh-summary-body">
                                    <span class="muted">{move || t("github.pr_summary_desc")}</span>
                                    <pre>{b}</pre>
                                </div>
                            }
                        })}
                    {step_problem()
                        .map(|problem| view! { <Callout kind="warn">{problem}</Callout> })}
                    <Callout kind="info">
                        {move || t("github.pr_exists_note")}
                    </Callout>
                    <CommandPreview>{command}</CommandPreview>
                </div>
            }
                .into_any(),
        }
    };

    view! {
        <Wizard
            title=move || t("github.pr_new_title")
            steps=vec![ts("github.pr_step_branches"), ts("github.pr_step_title_body"), ts("github.pr_step_options"), ts("github.pr_step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| {
                if step.get_untracked() < 3 {
                    if step_problem().is_none() {
                        step.update(|s| *s += 1);
                    }
                } else {
                    create();
                }
            }
            next_label=Signal::derive(move || {
                (step.get() == 3).then(|| t("github.pr_create_button"))
            })
            next_disabled=Signal::derive(move || step_problem().is_some())
            busy=busy
        >
            {body_step}
        </Wizard>
    }
}

// ─────────────── Crear issue (F-13.5) ───────────────

#[component]
fn CreateIssueWizard(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let title = RwSignal::new(String::new());
    let body = RwSignal::new(String::new());
    let labels = RwSignal::new(String::new());
    let assignees = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let can_create = move || !title.get().trim().is_empty() && !busy.get();
    let step_problem = move || {
        (step.get() == 0 && title.get().trim().is_empty()).then(|| t("github.issue_title_required"))
    };
    let command = move || {
        let mut c = format!(
            "gh issue create --title \"{}\" --body-file -",
            title.get().replace('"', "\\\"")
        );
        for label in split_list(&labels.get()) {
            c.push_str(&format!(" --label {label}"));
        }
        for assignee in split_list(&assignees.get()) {
            c.push_str(&format!(" --assignee {assignee}"));
        }
        c
    };
    let create = move || {
        if !can_create() || step_problem().is_some() {
            return;
        }
        busy.set(true);
        let msg = GhCreateIssue {
            repo: path.get_value(),
            title: title.get_untracked().trim().to_string(),
            body: body.get_untracked(),
            labels: split_list(&labels.get_untracked()),
            assignees: split_list(&assignees.get_untracked()),
        };
        spawn(async move {
            match call(msg).await {
                Ok(created) => {
                    store.success(
                        tf(
                            "github.issue_created",
                            &[("number", created.number.to_string())],
                        ),
                        Some(created.url.clone()),
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("github.issue_create_failed")),
            }
            busy.try_set(false);
        });
    };

    let body_step = move || {
        match step.get() {
        0 => view! {
            <Field label=move || t("github.issue_title_label")>
                <input
                    class="input"
                    aria-label=move || t("github.issue_title_aria")
                    prop:value=move || title.get()
                    on:input=move |e| title.set(event_target_value(&e))
                    placeholder=move || t("github.issue_title_hint")
                    autofocus
                />
            </Field>
            <Field label=move || t("github.issue_desc_label") help=move || t("github.issue_desc_help")>
                <textarea
                    class="textarea"
                    aria-label=move || t("github.issue_desc_aria")
                    rows="9"
                    prop:value=move || body.get()
                    on:input=move |e| body.set(event_target_value(&e))
                    placeholder=move || t("github.issue_body_placeholder")
                ></textarea>
            </Field>
            <CommandPreview>{command}</CommandPreview>
        }
            .into_any(),
        1 => view! {
            <div class="wizard-grid">
                <Field label=move || t("github.issue_labels_label") help=move || t("github.issue_labels_help")>
                    <input
                        class="input"
                        aria-label=move || t("github.issue_labels_aria")
                        prop:value=move || labels.get()
                        on:input=move |e| labels.set(event_target_value(&e))
                        placeholder="bug, ui"
                    />
                </Field>
                <Field label=move || t("github.issue_assignees_label") help=move || t("github.issue_assignees_help")>
                    <input
                        class="input"
                        aria-label=move || t("github.issue_assignees_aria")
                        prop:value=move || assignees.get()
                        on:input=move |e| assignees.set(event_target_value(&e))
                        placeholder="hubot, monalisa"
                    />
                </Field>
            </div>
            <Callout kind="info">
                {move || t("github.issue_assignee_note")}
            </Callout>
            <CommandPreview>{command}</CommandPreview>
        }
            .into_any(),
        _ => view! {
            <div class="summary">
                <div class="summary-row">
                    <span class="muted">{move || t("github.pr_summary_title")}</span>
                    <strong>{move || title.get()}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">{move || t("github.pr_summary_labels")}</span>
                    <strong>{move || {
                        let v = split_list(&labels.get());
                        if v.is_empty() { t("github.issue_no_labels") } else { v.join(", ") }
                    }}</strong>
                </div>
                <div class="summary-row">
                    <span class="muted">"Asignados"</span>
                    <strong>{move || {
                        let v = split_list(&assignees.get());
                        if v.is_empty() { t("github.issue_no_assignees") } else { v.join(", ") }
                    }}</strong>
                </div>
                {(!body.get().trim().is_empty())
                    .then(|| {
                        let b = body.get();
                        view! {
                            <div class="gh-summary-body">
                                <span class="muted">{move || t("github.pr_summary_desc")}</span>
                                <pre>{b}</pre>
                            </div>
                        }
                    })}
                {step_problem().map(|problem| view! { <Callout kind="warn">{problem}</Callout> })}
                <Callout kind="info">
                    {move || t("github.issue_created_note")}
                </Callout>
                <CommandPreview>{command}</CommandPreview>
            </div>
        }
            .into_any(),
    }
    };

    view! {
        <Wizard
            title=move || t("github.issue_new_title")
            steps=vec![ts("github.issue_step_title_body"), ts("github.issue_step_labels"), ts("github.issue_step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| {
                if step.get_untracked() < 2 {
                    if step_problem().is_none() {
                        step.update(|s| *s += 1);
                    }
                } else {
                    create();
                }
            }
            next_label=Signal::derive(move || {
                (step.get() == 2).then(|| t("github.issue_create_button"))
            })
            next_disabled=Signal::derive(move || step_problem().is_some() || !can_create())
            busy=busy
        >
            {body_step}
        </Wizard>
    }
}

// ─────────────── Rama desde issue (F-13.5) ───────────────

#[component]
fn CreateIssueBranchWizard(
    repo: String,
    issue: IssueDto,
    #[prop(into)] branches: Signal<Option<BranchesDto>>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let issue_number = issue.number;
    let issue_title = issue.title;
    let step = RwSignal::new(0usize);
    let branch = RwSignal::new(issue_branch_name(issue_number, &issue_title, "feature"));
    let base = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let status = use_async(move || {
        call(VcStatus {
            repo: path.get_value(),
        })
    });
    let locals = move || branches.get().map(|b| b.local).unwrap_or_default();
    let dirty = move || {
        status
            .data
            .with(|s| s.as_ref().map(dirty_count).unwrap_or(0))
    };
    let base_ready = move || status.data.with(Option::is_some);

    Effect::new(move |_| {
        let Some(list) = branches.get() else {
            return;
        };
        if base.get_untracked().is_empty() {
            let preferred = ["develop", "main", "master"]
                .into_iter()
                .find(|n| list.local.iter().any(|b| b.short_name == *n))
                .map(str::to_string)
                .or_else(|| list.local.first().map(|b| b.short_name.clone()));
            if let Some(name) = preferred {
                base.set(name);
            }
        }
    });

    let problem = move || {
        if let Some(problem) = branch_name_problem(&branch.get()) {
            return Some(problem.to_string());
        }
        if branch.get().trim() == base.get().trim() {
            return Some(t("github.issue_branch_differ"));
        }
        if locals().iter().any(|b| b.short_name == branch.get().trim()) {
            return Some(t("github.issue_branch_exists"));
        }
        if step.get() == 1 && base.get().trim().is_empty() {
            return Some(t("github.issue_branch_base_required"));
        }
        if step.get() == 2 {
            if !base_ready() {
                return Some(t("github.issue_branch_checking"));
            }
            if dirty() > 0 {
                return Some(t("github.issue_branch_dirty"));
            }
        }
        None
    };
    let command = move || {
        format!(
            "gh issue develop {} --name {} --base {} --checkout",
            issue_number,
            if branch.get().trim().is_empty() {
                "<rama>".to_string()
            } else {
                branch.get()
            },
            if base.get().trim().is_empty() {
                "<base>".to_string()
            } else {
                base.get()
            }
        )
    };
    let create = move || {
        if busy.get_untracked() || problem().is_some() {
            return;
        }
        busy.set(true);
        let msg = GhCreateIssueBranch {
            repo: path.get_value(),
            number: issue_number,
            branch: branch.get_untracked().trim().to_string(),
            base: base.get_untracked().trim().to_string(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(
                        tf(
                            "github.issue_branch_created",
                            &[("name", branch.try_get_untracked().unwrap_or_default())],
                        ),
                        Some(tf(
                            "github.issue_branch_created_hint",
                            &[("number", issue_number.to_string())],
                        )),
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("github.issue_branch_failed")),
            }
            busy.try_set(false);
        });
    };
    let slug_title = StoredValue::new(issue_title.clone());
    let set_prefix = move |prefix: &'static str| {
        branch.set(issue_branch_name(
            issue_number,
            slug_title.get_value().as_str(),
            prefix,
        ));
    };

    let body_step = move || {
        let list = locals();
        match step.get() {
            0 => view! {
                <Field
                    label=move || t("github.issue_branch_name")
                    help=move || t("github.issue_branch_name_help")
                >
                    <input
                        class="input mono"
                        aria-label=move || t("github.issue_branch_name")
                        prop:value=move || branch.get()
                        on:input=move |e| branch.set(event_target_value(&e))
                        autofocus
                    />
                </Field>
                <div class="gh-branch-flow">
                    <span class="muted">{move || t("github.issue_branch_prefix")}</span>
                    <button class="chip" on:click=move |_| set_prefix("feature")>
                        "feature/"
                    </button>
                    <button class="chip" on:click=move |_| set_prefix("fix")>
                        "fix/"
                    </button>
                    <span class="grow"></span>
                    <span class="badge">
                        <Icon name="list" /> " Issue #" {issue_number}
                    </span>
                </div>
                {problem()
                    .map(|p| view! { <Callout kind="warn">{p}</Callout> })}
                <CommandPreview>{command}</CommandPreview>
            }
                .into_any(),
            1 => view! {
                <Field
                    label=move || t("github.issue_branch_base")
                    help=move || t("github.issue_branch_base_help")
                >
                    <select
                        class="select"
                        aria-label=move || t("github.issue_branch_base_aria")
                        on:change=move |e| base.set(event_target_value(&e))
                    >
                        {list
                            .into_iter()
                            .map(|b| {
                                let name = b.short_name.clone();
                                let selected = move || base.get() == name;
                                view! {
                                    <option value=b.short_name.clone() selected=selected>
                                        {b.short_name.clone()}
                                    </option>
                                }
                            })
                            .collect_view()}
                    </select>
                </Field>
                {move || {
                    if let Some(e) = status.error.get() {
                        return view! { <Callout kind="danger">{e.message}</Callout> }.into_any();
                    }
                    if !base_ready() {
                        return view! {
                            <Callout kind="info">{move || t("github.issue_branch_clean_check")}</Callout>
                        }
                            .into_any();
                    }
                    if dirty() > 0 {
                        view! {
                            <Callout kind="warn">
                                {move || t("github.issue_branch_dirty_prefix")} <strong>{dirty()}</strong>
                                {move || t("github.issue_branch_dirty_suffix")}
                            </Callout>
                        }
                            .into_any()
                    } else {
                        view! {
                            <Callout kind="info">
                                {move || t("github.issue_branch_clean")}
                            </Callout>
                        }
                            .into_any()
                    }
                }}
                {problem()
                    .filter(|_| !base.get().trim().is_empty())
                    .map(|p| view! { <Callout kind="warn">{p}</Callout> })}
                <CommandPreview>{command}</CommandPreview>
            }
                .into_any(),
            _ => view! {
                <div class="summary">
                    <div class="summary-row">
                        <span class="muted">{move || t("github.issue_branch_summary_issue")}</span>
                        <strong>{format!("#{} · {}", issue_number, issue_title)}</strong>
                    </div>
                    <div class="summary-row">
                        <span class="muted">{move || t("github.issue_branch_summary_new")}</span>
                        <strong class="mono">{move || branch.get()}</strong>
                    </div>
                    <div class="summary-row">
                        <span class="muted">{move || t("github.issue_branch_summary_base")}</span>
                        <strong class="mono">{move || base.get()}</strong>
                    </div>
                    <div class="summary-row">
                        <span class="muted">{move || t("github.issue_branch_summary_worktree")}</span>
                        <strong>{move || {
                            if !base_ready() { t("github.issue_branch_checking_short") }
                            else if dirty() > 0 { tp("github.issue_branch_dirty_count_one", "github.issue_branch_dirty_count_many", dirty()) }
                            else { t("github.issue_branch_clean_short") }
                        }}</strong>
                    </div>
                </div>
                {problem().map(|p| view! { <Callout kind="warn">{p}</Callout> })}
                <Callout kind="info">
                    {move || t("github.issue_branch_note")}
                </Callout>
                <CommandPreview>{command}</CommandPreview>
            }
                .into_any(),
        }
    };

    view! {
        <Wizard
            title=move || tf("github.issue_branch_title", &[("number", issue_number.to_string())])
            steps=vec![ts("github.issue_branch_step_name"), ts("github.issue_branch_step_base"), ts("github.issue_branch_step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| {
                if step.get_untracked() < 2 {
                    if problem().is_none() {
                        step.update(|s| *s += 1);
                    }
                } else {
                    create();
                }
            }
            next_label=Signal::derive(move || {
                (step.get() == 2).then(|| t("github.issue_branch_create_checkout"))
            })
            next_disabled=Signal::derive(move || problem().is_some())
            busy=busy
        >
            {body_step}
        </Wizard>
    }
}

// ─────────────── Vista principal ───────────────

#[derive(Clone, PartialEq, Eq)]
struct CheckoutTarget {
    number: u32,
    title: String,
    head: String,
    dirty: usize,
}

#[component]
pub fn GitHubView(
    repo: String,
    /// F-33: pestaña del repositorio a la que se envía «Revisar» (por defecto, `repo`).
    #[prop(optional)]
    request_repo: Option<String>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let review_tab = StoredValue::new(request_repo.unwrap_or_else(|| repo.clone()));
    let review_pr = move |pr: &PullRequestDto| {
        store.request_review(&review_tab.get_value(), pr_target(pr));
    };
    let path = StoredValue::new(repo.clone());
    let tick = RwSignal::new(0u32);
    let tab = RwSignal::new(GhTab::PullRequests);
    let filter = RwSignal::new(PrFilter::All);
    let search = RwSignal::new(String::new());
    let selected = RwSignal::new(None::<u32>);
    let selected_issue = RwSignal::new(None::<u32>);
    let issue_filter = RwSignal::new(IssueFilter::All);
    let notification_filter = RwSignal::new(NotificationFilter::All);
    let marking_notifications = RwSignal::new(false);
    let pr_wizard = RwSignal::new(false);
    let wizard_title = RwSignal::new(String::new());
    let wizard_body = RwSignal::new(String::new());
    let issue_dialog = RwSignal::new(false);
    let issue_branch = RwSignal::new(None::<IssueDto>);

    // F-12.9: «Usar como mensaje» del chat rellena el wizard de PR y lo abre.
    let pr_draft = store.pr_draft(&path.get_value());
    Effect::new(move |_| {
        if let Some(draft) = pr_draft.get() {
            wizard_title.set(draft.title);
            wizard_body.set(draft.body);
            pr_draft.set(None);
            pr_wizard.set(true);
        }
    });
    let checkout = RwSignal::new(None::<CheckoutTarget>);
    let busy_checkout = RwSignal::new(false);

    let status = use_async(move || {
        tick.track();
        call(GhStatus)
    });
    let prs = use_async(move || {
        tick.track();
        call(GhPullRequests {
            repo: path.get_value(),
        })
    });
    let issues = use_async(move || {
        tick.track();
        call(GhIssues {
            repo: path.get_value(),
        })
    });
    // El centro muestra también leídas (`all = true`) para poder filtrar; el badge
    // solo cuenta las que siguen sin leer.
    let notifications = use_async(move || {
        tick.track();
        call(GhNotifications { all: true })
    });
    let branches = use_async(move || {
        tick.track();
        call(VcBranches {
            repo: path.get_value(),
        })
    });
    let detail = use_async_keyed(
        move || selected.get(),
        move |number| async move {
            match number {
                Some(number) => call(GhPullRequest {
                    repo: path.get_value(),
                    number,
                })
                .await
                .map(|detail| {
                    if let Some(repo) = path.try_get_value() {
                        for c in &detail.commits {
                            crate::store::save_pref(
                                &format!("arka.review.pr:{repo}:{}", c.oid),
                                &number.to_string(),
                            );
                        }
                    }
                    Some(detail)
                }),
                None => Ok(None),
            }
        },
    );
    let issue_detail = use_async_keyed(
        move || selected_issue.get(),
        move |number| async move {
            match number {
                Some(number) => call(GhIssue {
                    repo: path.get_value(),
                    number,
                })
                .await
                .map(Some),
                None => Ok(None),
            }
        },
    );

    let refresh = move || {
        tick.update(|t| *t += 1);
    };
    let refresh_repo = move || {
        tick.update(|t| *t += 1);
        on_changed.try_run(());
    };
    // Memo: la tarjeta de estado solo se rehace cuando cambia la puerta, no en cada recarga.
    let gate = Memo::new(move |_| {
        let failed = status.error.with(Option::is_some);
        status.data.with(|s| gh_gate(s.as_ref(), failed))
    });
    let ready = move || gate.get().shows_workspace();
    let user = move || current_user(&status.data.get());

    Effect::new(move |_| {
        let list = prs.data.get();
        if selected.get_untracked().is_none()
            && let Some(first) = list.as_ref().and_then(|l| l.first())
        {
            selected.set(Some(first.number));
        }
    });
    Effect::new(move |_| {
        let list = issues.data.get();
        if selected_issue.get_untracked().is_none()
            && let Some(first) = list.as_ref().and_then(|l| l.first())
        {
            selected_issue.set(Some(first.number));
        }
    });

    let rfc = move |pr: PullRequestDto| {
        let repo = path.get_value();
        let title = pr.title.clone();
        let head = pr.head_ref.clone();
        spawn(async move {
            match call(VcStatus { repo }).await {
                Ok(status) => checkout.set(Some(CheckoutTarget {
                    number: pr.number,
                    title,
                    head,
                    dirty: dirty_count(&status),
                })),
                Err(e) => store.report(&e, &t("github.status_check_failed")),
            }
        });
    };

    let confirm_checkout = move |stash: bool| {
        let Some(target) = checkout.get_untracked() else {
            return;
        };
        busy_checkout.set(true);
        let repo = path.get_value();
        let number = target.number;
        spawn(async move {
            if stash
                && let Err(e) = call(Stash {
                    repo: repo.clone(),
                    message: Some(tf(
                        "github.checkout_stash_message",
                        &[("number", number.to_string())],
                    )),
                    include_untracked: true,
                })
                .await
            {
                store.report(&e, &t("github.checkout_save_failed"));
                busy_checkout.try_set(false);
                return;
            }
            match call(GhCheckoutPullRequest {
                repo: repo.clone(),
                number,
            })
            .await
            {
                Ok(()) => {
                    store.success(
                        tf(
                            "github.checkout_done_title",
                            &[("number", number.to_string())],
                        ),
                        Some(if stash {
                            t("github.checkout_stashed")
                        } else {
                            t("github.branch_updated")
                        }),
                    );
                    checkout.set(None);
                    refresh_repo();
                }
                Err(e) => store.report(&e, &t("github.checkout_pr_failed")),
            }
            busy_checkout.try_set(false);
        });
    };

    let filtered_prs = move || {
        let needle = search.get().to_lowercase();
        let me = user();
        let current_filter = filter.get();
        prs.data.with(|list| {
            list.as_ref()
                .map(|list| {
                    list.iter()
                        .filter(|pr| match current_filter {
                            PrFilter::All => true,
                            PrFilter::Mine => pr.author.eq_ignore_ascii_case(&me),
                            PrFilter::Review => {
                                pr.reviewers.iter().any(|r| r.eq_ignore_ascii_case(&me))
                            }
                        })
                        .filter(|pr| {
                            needle.is_empty()
                                || pr.title.to_lowercase().contains(&needle)
                                || pr.author.to_lowercase().contains(&needle)
                                || pr.head_ref.to_lowercase().contains(&needle)
                                || format!("#{}", pr.number).contains(&needle)
                        })
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    };
    let filtered_issues = move || {
        let needle = search.get().to_lowercase();
        let me = user();
        let current = issue_filter.get();
        issues.data.with(|list| {
            list.as_ref()
                .map(|list| {
                    list.iter()
                        .filter(|issue| match &current {
                            IssueFilter::All => true,
                            IssueFilter::Mine => {
                                !me.is_empty()
                                    && issue.assignees.iter().any(|a| a.eq_ignore_ascii_case(&me))
                            }
                            IssueFilter::Label(label) => {
                                issue.labels.iter().any(|l| l.eq_ignore_ascii_case(label))
                            }
                        })
                        .filter(|issue| {
                            needle.is_empty()
                                || issue.title.to_lowercase().contains(&needle)
                                || format!("#{}", issue.number).contains(&needle)
                                || issue
                                    .labels
                                    .iter()
                                    .any(|l| l.to_lowercase().contains(&needle))
                        })
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    };
    let issue_labels = move || {
        let labels: BTreeSet<String> = issues.data.with(|list| {
            list.as_ref()
                .map(|list| list.iter().flat_map(|i| i.labels.iter().cloned()).collect())
                .unwrap_or_default()
        });
        labels.into_iter().collect::<Vec<_>>()
    };
    let issue_filter_active = move |filter: &IssueFilter| issue_filter.get() == *filter;

    let unread_count = move || {
        notifications.data.with(|list| {
            list.as_ref()
                .map(|list| list.iter().filter(|n| n.unread).count())
                .unwrap_or(0)
        })
    };
    let filtered_notifications = move || {
        let needle = search.get().to_lowercase();
        let unread_only = notification_filter.get() == NotificationFilter::Unread;
        notifications.data.with(|list| {
            list.as_ref()
                .map(|list| {
                    list.iter()
                        .filter(|notification| !unread_only || notification.unread)
                        .filter(|notification| {
                            needle.is_empty()
                                || notification.title.to_lowercase().contains(&needle)
                                || notification.repository.to_lowercase().contains(&needle)
                                || notification.reason.to_lowercase().contains(&needle)
                                || notification.item_type.to_lowercase().contains(&needle)
                        })
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    };
    let notification_filter_active =
        move |filter: &NotificationFilter| notification_filter.get() == *filter;
    let mark_notification_read = move |id: String| {
        spawn(async move {
            match call(GhMarkNotificationRead { id }).await {
                Ok(()) => notifications.reload(),
                Err(e) => store.report(&e, &t("github.mark_read_failed")),
            }
        });
    };
    let mark_all_notifications = move || {
        marking_notifications.set(true);
        spawn(async move {
            match call(GhMarkAllNotificationsRead).await {
                Ok(()) => {
                    store.success(
                        t("github.mark_all_read_done"),
                        Some(t("github.mark_all_read_hint")),
                    );
                    notifications.reload();
                }
                Err(e) => store.report(&e, &t("github.mark_all_read_failed")),
            }
            marking_notifications.try_set(false);
        });
    };

    let pr_subtitle = move || {
        let n = filtered_prs().len();
        tp("github.open_count_one", "github.open_count_many", n)
    };
    let issue_subtitle = move || {
        let n = filtered_issues().len();
        tp("github.open_count_one", "github.open_count_many", n)
    };

    view! {
        <section class="gh-view" aria-label=move || t("github.title")>
            <ViewHeader
                title=move || t("github.title")
                description=basename(&path.get_value()).to_string()
                icon="pull-request"
                class="gh-header"
            >
                {move || {
                    ready()
                        .then(|| {
                            let count = unread_count();
                            view! {
                                <button
                                    class="btn ghost gh-notif-button"
                                    aria-label=if count == 0 {
                                        t("github.notifications_aria")
                                    } else {
                                        tf("github.notifications_unread_aria", &[("n", count.to_string())])
                                    }
                                    title=move || t("github.open_notifications_center")
                                    on:click=move |_| {
                                        tab.set(GhTab::Notifications);
                                        notifications.reload();
                                    }
                                >
                                    <Icon name="bell" />
                                    {(count > 0)
                                        .then(|| view! { <span class="gh-notif-badge">{count}</span> })}
                                </button>
                            }
                        })
                }}
                <button
                    class="btn ghost"
                    on:click=move |_| refresh()
                    title=move || t("github.refresh_hint")
                >
                    <Icon name="refresh" /> " " {move || t("common.refresh")}
                </button>
                {move || {
                    (ready() && tab.get() == GhTab::PullRequests)
                        .then(|| {
                            view! {
                                <button
                                    class="btn primary"
                                    on:click=move |_| pr_wizard.set(true)
                                    disabled=move || branches.data.with(Option::is_none)
                                >
                                    <Icon name="plus" /> " " {move || t("github.new_pr")}
                                </button>
                            }
                        })
                }}
                {move || {
                    (ready() && tab.get() == GhTab::Issues)
                        .then(|| {
                            view! {
                                <button class="btn primary" on:click=move |_| issue_dialog.set(true)>
                                    <Icon name="plus" /> " " {move || t("github.new_issue")}
                                </button>
                            }
                        })
                }}
            </ViewHeader>

            // #278: sin gh listo, un único estado vacío (sin pestañas ni contadores).
            {move || match gate.get() {
                GhGate::Checking | GhGate::Ready => view! {
                    <GhStatusCard
                        status=Signal::derive(move || status.data.get())
                        error=Signal::derive(move || status.error.get().map(|e| e.message))
                        on_retry=Callback::new(move |()| refresh())
                        hide_refresh=true
                    />
                }
                .into_any(),
                blocked => view! {
                    <GhBlocked
                        gate=blocked
                        detail=status
                            .error
                            .get()
                            .map(|e| e.message)
                            .or_else(|| status.data.get().and_then(|s| s.detail))
                        on_retry=Callback::new(move |()| refresh())
                    />
                }
                .into_any(),
            }}

            <Show when=ready>
            <div class="gh-tabs" role="tablist" aria-label=move || t("github.sections")>
                <button
                    role="tab"
                    aria-selected=move || if tab.get() == GhTab::PullRequests { "true" } else { "false" }
                    class=move || if tab.get() == GhTab::PullRequests { "gh-tab active" } else { "gh-tab" }
                    on:click=move |_| tab.set(GhTab::PullRequests)
                >
                    <Icon name="pull-request" /> " " {move || t("github.prs")}
                    <span class="gh-tab-count">{pr_subtitle}</span>
                </button>
                <button
                    role="tab"
                    aria-selected=move || if tab.get() == GhTab::Issues { "true" } else { "false" }
                    class=move || if tab.get() == GhTab::Issues { "gh-tab active" } else { "gh-tab" }
                    on:click=move |_| tab.set(GhTab::Issues)
                >
                    <Icon name="list" /> " " {move || t("github.issues")}
                    <span class="gh-tab-count">{issue_subtitle}</span>
                </button>
                <button
                    role="tab"
                    aria-selected=move || if tab.get() == GhTab::Notifications { "true" } else { "false" }
                    class=move || if tab.get() == GhTab::Notifications { "gh-tab active" } else { "gh-tab" }
                    on:click=move |_| {
                        tab.set(GhTab::Notifications);
                        notifications.reload();
                    }
                >
                    <Icon name="bell" /> " " {move || t("github.notifications")}
                    <Show when=move || { unread_count() > 0 }>
                        <span class="gh-tab-count unread">{unread_count}</span>
                    </Show>
                </button>
                <div class="grow"></div>
                <label class="gh-search">
                    <Icon name="search" />
                    <input
                        class="input"
                        aria-label=move || t("github.search")
                        placeholder=move || t("github.search_placeholder")
                        prop:value=move || search.get()
                        on:input=move |e| search.set(event_target_value(&e))
                    />
                </label>
            </div>
            </Show>

            {move || {
                (tab.get() == GhTab::PullRequests && ready())
                    .then(|| {
                        view! {
                            <div class="gh-filters" role="group" aria-label=move || t("github.filter_prs")>
                                {[PrFilter::All, PrFilter::Mine, PrFilter::Review]
                                    .into_iter()
                                    .map(|f| {
                                        view! {
                                            <button
                                                class=move || if filter.get() == f { "chip active" } else { "chip" }
                                                aria-pressed=move || if filter.get() == f { "true" } else { "false" }
                                                on:click=move |_| filter.set(f)
                                            >
                                                {f.label()}
                                            </button>
                                        }
                                    })
                                    .collect_view()}
                                <span class="grow"></span>
                                {move || {
                                    let user = user();
                                    (!user.is_empty())
                                        .then(|| view! { <span class="muted">{move || t("github.session")} {user}</span> })
                                }}
                            </div>
                        }
                    })
            }}

            {move || {
                (tab.get() == GhTab::Issues && ready())
                    .then(|| {
                        view! {
                            <div class="gh-filters" role="group" aria-label=move || t("github.filter_issues")>
                                <button
                                    class=move || {
                                        if issue_filter_active(&IssueFilter::All) { "chip active" } else { "chip" }
                                    }
                                    aria-pressed=move || if issue_filter_active(&IssueFilter::All) { "true" } else { "false" }
                                    on:click=move |_| issue_filter.set(IssueFilter::All)
                                >
                                    {move || t("github.all")}
                                </button>
                                <button
                                    class=move || {
                                        if issue_filter_active(&IssueFilter::Mine) { "chip active" } else { "chip" }
                                    }
                                    aria-pressed=move || if issue_filter_active(&IssueFilter::Mine) { "true" } else { "false" }
                                    on:click=move |_| issue_filter.set(IssueFilter::Mine)
                                >
                                    {move || t("github.assigned_to_me")}
                                </button>
                                {issue_labels()
                                    .into_iter()
                                    .map(|label| {
                                        let filter = IssueFilter::Label(label.clone());
                                        let class_filter = filter.clone();
                                        let aria_filter = filter.clone();
                                        let click_filter = filter;
                                        view! {
                                            <button
                                                class=move || {
                                                    if issue_filter_active(&class_filter) { "chip active" } else { "chip" }
                                                }
                                                aria-pressed=move || if issue_filter_active(&aria_filter) { "true" } else { "false" }
                                                on:click=move |_| issue_filter.set(click_filter.clone())
                                            >
                                                {label}
                                            </button>
                                        }
                                    })
                                    .collect_view()}
                                <span class="grow"></span>
                                {move || {
                                    let user = user();
                                    (!user.is_empty())
                                        .then(|| view! { <span class="muted">{move || t("github.session")} {user}</span> })
                                }}
                            </div>
                        }
                    })
            }}

            {move || {
                (tab.get() == GhTab::Notifications && ready())
                    .then(|| {
                        view! {
                            <div class="gh-filters" role="group" aria-label=move || t("github.filter_notifications")>
                                <button
                                    class=move || {
                                        if notification_filter_active(&NotificationFilter::All) { "chip active" } else { "chip" }
                                    }
                                    aria-pressed=move || {
                                        if notification_filter_active(&NotificationFilter::All) { "true" } else { "false" }
                                    }
                                    on:click=move |_| notification_filter.set(NotificationFilter::All)
                                >
                                    {move || t("github.all")}
                                </button>
                                <button
                                    class=move || {
                                        if notification_filter_active(&NotificationFilter::Unread) { "chip active" } else { "chip" }
                                    }
                                    aria-pressed=move || {
                                        if notification_filter_active(&NotificationFilter::Unread) { "true" } else { "false" }
                                    }
                                    on:click=move |_| notification_filter.set(NotificationFilter::Unread)
                                >
                                    {move || t("github.unread")}
                                </button>
                                <span class="grow"></span>
                                <span class="muted gh-notif-summary">
                                    {move || {
                                        let unread = unread_count();
                                        if unread == 0 {
                                            t("github.caught_up")
                                        } else {
                                            tf("github.unread_count", &[("n", unread.to_string())])
                                        }
                                    }}
                                </span>
                                <button
                                    class="btn ghost sm"
                                    disabled=move || {
                                        marking_notifications.get() || unread_count() == 0
                                    }
                                    on:click=move |_| mark_all_notifications()
                                >
                                    <Show when=move || marking_notifications.get()>
                                        <span class="spinner"></span>
                                    </Show>
                                    <Icon name="check" /> " " {move || t("github.mark_all")}
                                </button>
                            </div>
                        }
                    })
            }}

            <div class="gh-body">
                {move || {
                    if !ready() {
                        return ().into_any();
                    }
                    match tab.get() {
                        GhTab::PullRequests => view! {
                            <div class="gh-split">
                                <div class="gh-list" aria-label=move || t("github.prs_aria")>
                                    {move || {
                                        if let Some(e) = prs.error.get() {
                                            return view! { <Callout kind="danger">{e.message}</Callout> }
                                                .into_any();
                                        }
                                        if prs.loading.get() && prs.data.with(Option::is_none) {
                                            return view! {
                                                <div class="gh-skeleton-list">
                                                    {(0..4).map(|_| view! { <div class="gh-skeleton"></div> }).collect_view()}
                                                </div>
                                            }
                                                .into_any();
                                        }
                                        let list = filtered_prs();
                                        if list.is_empty() {
                                            let message = if search.get().is_empty() && filter.get() == PrFilter::All {
                                                t("github.no_open_prs")
                                            } else {
                                                t("github.no_pr_filter")
                                            };
                                            return view! {
                                                <Empty title=message icon="pull-request">
                                                    <p class="muted">{move || t("github.create_pr_hint")}</p>
                                                </Empty>
                                            }
                                                .into_any();
                                        }
                                        view! {
                                            <For
                                                each=move || filtered_prs()
                                                key=|pr| pr.number
                                                children=move |pr| {
                                                    let number = pr.number;
                                                    let check_pr = pr.clone();
                                                    let checkout_pr = pr.clone();
                                                    let review_row = pr.clone();
                                                    let open = pr.url.clone();
                                                    view! {
                                                        <article
                                                            class=move || {
                                                                if selected.get() == Some(number) { "gh-pr active" } else { "gh-pr" }
                                                            }
                                                            role="button"
                                                            tabindex="0"
                                                            aria-label=format!("PR #{}: {}", pr.number, pr.title)
                                                            on:click=move |_| selected.set(Some(number))
                                                            on:keydown=move |e| {
                                                                if e.key() == "Enter" || e.key() == " " {
                                                                    selected.set(Some(number));
                                                                }
                                                            }
                                                        >
                                                            <div class="gh-pr-main">
                                                                <span
                                                                    class=format!("gh-check {}", check_pr.checks.state)
                                                                    title=check_text(&check_pr.checks.state)
                                                                >
                                                                    <Icon name=check_icon(&check_pr.checks.state) />
                                                                    {(check_pr.checks.total > 0)
                                                                        .then(|| view! {
                                                                            <span class="gh-check-count">
                                                                                {check_pr.checks.passed}
                                                                                "/"
                                                                                {check_pr.checks.total}
                                                                            </span>
                                                                        })}
                                                                </span>
                                                                <div class="gh-pr-text">
                                                                    <div class="gh-pr-line">
                                                                        <span class="gh-number">"#" {pr.number}</span>
                                                                        <strong class="gh-pr-title ellipsis">{pr.title.clone()}</strong>
                                                                        {pr.is_draft.then(|| view! { <span class="badge draft">{move || t("github.draft_badge")}</span> })}
                                                                        {pr.review_decision.clone().map(|d| view! {
                                                                            <span class=format!("badge review {}", d.to_lowercase())>{review_label(&d)}</span>
                                                                        })}
                                                                    </div>
                                                                    <div class="gh-pr-meta">
                                                                        <span class="gh-branch">
                                                                            <Icon name="branch" /> " " {pr.head_ref.clone()}
                                                                            <span class="muted">"→"</span>
                                                                            {pr.base_ref.clone()}
                                                                        </span>
                                                                        <span class="gh-by">
                                                                            <Avatar name=pr.author.clone() size=15 />
                                                                            {pr.author.clone()}
                                                                        </span>
                                                                        <span title=format_date(&pr.updated_at)>
                                                                            {tf("github.updated", &[("when", relative_time(&pr.updated_at))])}
                                                                        </span>
                                                                        {(!pr.reviewers.is_empty())
                                                                            .then(|| {
                                                                                let reviewers = pr.reviewers.join(", ");
                                                                                view! {
                                                                                    <span class="gh-reviewers" title=reviewers.clone()>
                                                                                        <Icon name="user" /> " " {reviewers.clone()}
                                                                                    </span>
                                                                                }
                                                                            })}
                                                                    </div>
                                                                    {(!pr.labels.is_empty())
                                                                        .then(|| {
                                                                            view! {
                                                                                <div class="gh-labels">
                                                                                    {pr.labels
                                                                                        .iter()
                                                                                        .take(4)
                                                                                        .map(|l| view! { <span class="gh-label">{l.clone()}</span> })
                                                                                        .collect_view()}
                                                                                </div>
                                                                            }
                                                                        })}
                                                                </div>
                                                            </div>
                                                            <div class="gh-pr-actions">
                                                                <button
                                                                    class="btn ghost sm gh-pr-review"
                                                                    title=move || t("github.review_pr")
                                                                    aria-label=move || t("github.review_pr")
                                                                    on:click=move |e: web_sys::MouseEvent| {
                                                                        e.stop_propagation();
                                                                        review_pr(&review_row);
                                                                    }
                                                                >
                                                                    <Icon name="eye" />
                                                                </button>
                                                                <button
                                                                    class="btn ghost sm"
                                                                    title=move || t("github.open_github")
                                                                    on:click=move |e: web_sys::MouseEvent| {
                                                                        e.stop_propagation();
                                                                        open_url(open.clone());
                                                                    }
                                                                >
                                                                    <Icon name="cloud" />
                                                                </button>
                                                                <button
                                                                    class="btn ghost sm"
                                                                    title=move || t("github.checkout_pr")
                                                                    on:click=move |e: web_sys::MouseEvent| {
                                                                        e.stop_propagation();
                                                                        rfc(checkout_pr.clone());
                                                                    }
                                                                >
                                                                    <Icon name="download" />
                                                                </button>
                                                            </div>
                                                        </article>
                                                    }
                                                }
                                            />
                                        }
                                            .into_any()
                                    }}
                                </div>
                                <aside class="gh-detail" aria-label=move || t("github.detail_pr")>
                                    {move || {
                                        if selected.get().is_none() {
                                            return view! {
                                                <Empty title=move || t("github.select_pr") icon="pull-request" />
                                            }
                                                .into_any();
                                        }
                                        if detail.loading.get() && detail.data.with(Option::is_none) {
                                            return view! {
                                                <div class="gh-skeleton-detail">
                                                    <div class="gh-skeleton"></div>
                                                    <div class="gh-skeleton"></div>
                                                    <div class="gh-skeleton"></div>
                                                </div>
                                            }
                                                .into_any();
                                        }
                                        if let Some(e) = detail.error.get() {
                                            return view! {
                                                <Callout kind="danger">{e.message}</Callout>
                                            }
                                                .into_any();
                                        }
                                        match detail.data.get().flatten() {
                                            Some(detail) => {
                                                let pr = detail.pull_request.clone();
                                                let url = pr.url.clone();
                                                let checkout_pr = pr.clone();
                                                let review_detail = pr.clone();
                                                view! {
                                                    <div class="gh-detail-inner">
                                                        <div class="gh-detail-head">
                                                            <span class="gh-number">"#" {pr.number}</span>
                                                            <strong>{pr.title.clone()}</strong>
                                                        </div>
                                                        <div class="gh-detail-meta">
                                                            <Avatar name=pr.author.clone() size=18 />
                                                            <span>{pr.author.clone()}</span>
                                                            <span class="muted">{move || t("github.wants_merge")}</span>
                                                            <span class="badge">
                                                                <Icon name="branch" /> " " {pr.head_ref.clone()}
                                                            </span>
                                                            <span class="muted">{move || t("github.into")}</span>
                                                            <span class="badge">{pr.base_ref.clone()}</span>
                                                        </div>
                                                        <div class="gh-detail-actions">
                                                            <button class="btn" on:click=move |_| open_url(url.clone())>
                                                                <Icon name="cloud" /> " " {move || t("github.open_github")}
                                                            </button>
                                                            <button
                                                                class="btn gh-detail-review"
                                                                on:click=move |_| review_pr(&review_detail)
                                                            >
                                                                <Icon name="eye" /> " " {move || t("github.review_pr")}
                                                            </button>
                                                            <button
                                                                class="btn primary"
                                                                on:click=move |_| rfc(checkout_pr.clone())
                                                            >
                                                                <Icon name="download" /> " " {move || t("github.checkout_continue")}
                                                            </button>
                                                            <span class="grow"></span>
                                                            <span class="muted">
                                                                {tpf("github.files_count_one", "github.files_count_many", detail.changed_files as usize, &[("added", detail.additions.to_string()), ("removed", detail.deletions.to_string())])}
                                                            </span>
                                                        </div>
                                                        {pr.is_draft.then(|| view! { <span class="badge draft">{move || t("github.draft_badge")}</span> })}
                                                        {detail.mergeable.clone().map(|m| view! {
                                                            <span class=format!("badge merge {}", m.to_lowercase())>{merge_label(&m)}</span>
                                                        })}
                                                        <section class="gh-detail-section">
                                                            <h3>{move || t("common.description")}</h3>
                                                            {if detail.body.trim().is_empty() {
                                                                view! { <p class="muted">{move || t("github.no_description")}</p> }.into_any()
                                                            } else {
                                                                view! { <pre class="gh-body-text">{detail.body.clone()}</pre> }.into_any()
                                                            }}
                                                        </section>
                                                        <section class="gh-detail-section">
                                                            <h3>{move || t("github.checks")}</h3>
                                                            {if detail.checks.is_empty() {
                                                                view! { <p class="muted">{move || t("github.no_checks")}</p> }.into_any()
                                                            } else {
                                                                view! {
                                                                    <ul class="gh-check-list">
                                                                        {detail.checks
                                                                            .iter()
                                                                            .map(|check| {
                                                                                let name = check.name.clone();
                                                                                let chip = check.state.clone();
                                                                                let label = check_text(&check.state).to_string();
                                                                                let url = check.url.clone();
                                                                                view! {
                                                                                    <li>
                                                                                        <span class=format!("gh-check {}", check.state)>
                                                                                            <Icon name=check_icon(&check.state) />
                                                                                        </span>
                                                                                        <span class="grow ellipsis">{name}</span>
                                                                                        <span class=format!("gh-check-tag {}", chip)>{label}</span>
                                                                                        {url.map(|url| view! {
                                                                                            <button class="btn ghost sm" on:click=move |_| open_url(url.clone()) title=move || t("github.open_check")>
                                                                                                <Icon name="arrow-up" />
                                                                                            </button>
                                                                                        })}
                                                                                    </li>
                                                                                }
                                                                            })
                                                                            .collect_view()}
                                                                    </ul>
                                                                }
                                                                    .into_any()
                                                            }}
                                                        </section>
                                                        <section class="gh-detail-section">
                                                            <h3>{move || t("github.commits")}</h3>
                                                            {if detail.commits.is_empty() {
                                                                view! { <p class="muted">{move || t("github.no_commits")}</p> }.into_any()
                                                            } else {
                                                                view! {
                                                                    <ul class="gh-commit-list">
                                                                        {detail.commits
                                                                            .iter()
                                                                            .map(|commit| {
                                                                                view! {
                                                                                    <li>
                                                                                        <span class="mono gh-oid">{commit.oid.chars().take(7).collect::<String>()}</span>
                                                                                        <span class="grow ellipsis">{commit.message.clone()}</span>
                                                                                        <span class="muted">{commit.author.clone()}</span>
                                                                                        <span class="muted" title=format_date(&commit.date)>
                                                                                            {relative_time(&commit.date)}
                                                                                        </span>
                                                                                    </li>
                                                                                }
                                                                            })
                                                                            .collect_view()}
                                                                    </ul>
                                                                }
                                                                    .into_any()
                                                            }}
                                                        </section>
                                                    </div>
                                                }
                                                    .into_any()
                                            }
                                            None => view! {
                                                <Empty title=move || t("github.select_pr") icon="pull-request" />
                                            }
                                                .into_any(),
                                        }
                                    }}
                                </aside>
                            </div>
                        }
                            .into_any(),
                        GhTab::Issues => view! {
                            <div class="gh-split">
                                <div class="gh-list" aria-label=move || t("github.issues_aria")>
                                    {move || {
                                        if issues.loading.get() && issues.data.with(Option::is_none) {
                                            return view! {
                                                <div class="gh-skeleton-list">
                                                    {(0..4).map(|_| view! { <div class="gh-skeleton"></div> }).collect_view()}
                                                </div>
                                            }
                                                .into_any();
                                        }
                                        if let Some(e) = issues.error.get() {
                                            return view! { <Callout kind="danger">{e.message}</Callout> }.into_any();
                                        }
                                        let list = filtered_issues();
                                        if list.is_empty() {
                                            let filtered = !matches!(issue_filter.get(), IssueFilter::All)
                                                || !search.get().is_empty();
                                            let message = if filtered {
                                                t("github.no_issue_filter")
                                            } else {
                                                t("github.no_open_issues")
                                            };
                                            return view! {
                                                <Empty title=message icon="list">
                                                    <p class="muted">{move || t("github.create_issue_hint")}</p>
                                                </Empty>
                                            }
                                                .into_any();
                                        }
                                        view! {
                                            <For
                                                each=move || filtered_issues()
                                                key=|issue| issue.number
                                                children=move |issue| {
                                                    let number = issue.number;
                                                    let url = issue.url.clone();
                                                    let branch_issue = issue.clone();
                                                    view! {
                                                        <article
                                                            class=move || {
                                                                if selected_issue.get() == Some(number) { "gh-pr gh-issue active" } else { "gh-pr gh-issue" }
                                                            }
                                                            role="button"
                                                            tabindex="0"
                                                            aria-label=format!("Issue #{}: {}", issue.number, issue.title)
                                                            on:click=move |_| selected_issue.set(Some(number))
                                                            on:keydown=move |e| {
                                                                if e.key() == "Enter" || e.key() == " " {
                                                                    selected_issue.set(Some(number));
                                                                }
                                                            }
                                                        >
                                                            <span class="gh-issue-icon"><Icon name="list" /></span>
                                                            <div class="gh-pr-text">
                                                                <div class="gh-pr-line">
                                                                    <span class="gh-number">"#" {issue.number}</span>
                                                                    <strong class="gh-pr-title ellipsis">{issue.title.clone()}</strong>
                                                                </div>
                                                                <div class="gh-pr-meta">
                                                                    <span class="gh-by">
                                                                        <Avatar name=issue.author.clone() size=15 />
                                                                        {issue.author.clone()}
                                                                    </span>
                                                                    <span title=format_date(&issue.updated_at)>
                                                                        {move || t("github.updated_prefix")} {relative_time(&issue.updated_at)}
                                                                    </span>
                                                                    {(!issue.assignees.is_empty())
                                                                        .then(|| {
                                                                            let a = issue.assignees.join(", ");
                                                                            view! { <span><Icon name="user" /> " " {a}</span> }
                                                                        })}
                                                                </div>
                                                                {(!issue.labels.is_empty())
                                                                    .then(|| {
                                                                        view! {
                                                                            <div class="gh-labels">
                                                                                {issue.labels
                                                                                    .iter()
                                                                                    .take(5)
                                                                                    .map(|l| view! { <span class="gh-label">{l.clone()}</span> })
                                                                                    .collect_view()}
                                                                            </div>
                                                                        }
                                                                    })}
                                                            </div>
                                                            <div class="gh-pr-actions">
                                                                <button
                                                                    class="btn ghost sm"
                                                                    title=move || t("github.open_github")
                                                                    on:click=move |e: web_sys::MouseEvent| {
                                                                        e.stop_propagation();
                                                                        open_url(url.clone());
                                                                    }
                                                                >
                                                                    <Icon name="cloud" />
                                                                </button>
                                                                <button
                                                                    class="btn ghost sm"
                                                                    title=move || t("github.create_branch_issue")
                                                                    on:click=move |e: web_sys::MouseEvent| {
                                                                        e.stop_propagation();
                                                                        issue_branch.set(Some(branch_issue.clone()));
                                                                    }
                                                                >
                                                                    <Icon name="branch" />
                                                                </button>
                                                            </div>
                                                        </article>
                                                    }
                                                }
                                            />
                                        }
                                            .into_any()
                                    }}
                                </div>
                                <aside class="gh-detail" aria-label=move || t("github.detail_issue")>
                                    {move || {
                                        if selected_issue.get().is_none() {
                                            return view! {
                                                <Empty title=move || t("github.select_issue") icon="list" />
                                            }
                                                .into_any();
                                        }
                                        if issue_detail.loading.get() && issue_detail.data.with(Option::is_none) {
                                            return view! {
                                                <div class="gh-skeleton-detail">
                                                    <div class="gh-skeleton"></div>
                                                    <div class="gh-skeleton"></div>
                                                    <div class="gh-skeleton"></div>
                                                </div>
                                            }
                                                .into_any();
                                        }
                                        if let Some(e) = issue_detail.error.get() {
                                            return view! {
                                                <Callout kind="danger">{e.message}</Callout>
                                            }
                                                .into_any();
                                        }
                                        match issue_detail.data.get().flatten() {
                                            Some(detail) => {
                                                let issue = detail.issue;
                                                let url = issue.url.clone();
                                                let branch_issue = issue.clone();
                                                let labels = issue.labels.clone();
                                                let assignees = issue.assignees.clone();
                                                view! {
                                                    <div class="gh-detail-inner">
                                                        <div class="gh-detail-head">
                                                            <span class="gh-number">"#" {issue.number}</span>
                                                            <strong>{issue.title.clone()}</strong>
                                                        </div>
                                                        <div class="gh-detail-meta">
                                                            <Avatar name=issue.author.clone() size=18 />
                                                            <span>{issue.author.clone()}</span>
                                                            <span class="muted">{move || t("github.opened_issue")}</span>
                                                            <span title=format_date(&issue.updated_at)>
                                                                {move || t("github.updated_prefix")} {relative_time(&issue.updated_at)}
                                                            </span>
                                                        </div>
                                                        {(!labels.is_empty())
                                                            .then(|| {
                                                                view! {
                                                                    <div class="gh-labels">
                                                                        {labels
                                                                            .iter()
                                                                            .map(|l| view! { <span class="gh-label">{l.clone()}</span> })
                                                                            .collect_view()}
                                                                    </div>
                                                                }
                                                            })}
                                                        {(!assignees.is_empty())
                                                            .then(|| {
                                                                view! {
                                                                    <div class="gh-detail-meta">
                                                                        <span class="muted">"Asignada a"</span>
                                                                        {assignees
                                                                            .iter()
                                                                            .map(|a| {
                                                                                view! {
                                                                                    <span class="badge">
                                                                                        <Icon name="user" /> " " {a.clone()}
                                                                                    </span>
                                                                                }
                                                                            })
                                                                            .collect_view()}
                                                                    </div>
                                                                }
                                                            })}
                                                        <div class="gh-detail-actions">
                                                            <button class="btn" on:click=move |_| open_url(url.clone())>
                                                                <Icon name="cloud" /> " " {move || t("github.open_github")}
                                                            </button>
                                                            <button
                                                                class="btn primary"
                                                                on:click=move |_| issue_branch.set(Some(branch_issue.clone()))
                                                            >
                                                                <Icon name="branch" /> " " {move || t("github.create_branch")}
                                                            </button>
                                                            <span class="grow"></span>
                                                            <span class="muted gh-issue-url ellipsis" title=issue.url.clone()>
                                                                {issue.url.clone()}
                                                            </span>
                                                        </div>
                                                        <section class="gh-detail-section">
                                                            <h3>{move || t("common.description")}</h3>
                                                            <MarkdownBody body=detail.body />
                                                        </section>
                                                    </div>
                                                }
                                                    .into_any()
                                            }
                                            None => view! {
                                                <Empty title=move || t("github.select_issue") icon="list" />
                                            }
                                                .into_any(),
                                        }
                                    }}
                                </aside>
                            </div>
                        }
                            .into_any(),
                        GhTab::Notifications => view! {
                            <div class="gh-notifications" aria-label=move || t("github.notifications_center")>
                                {move || {
                                    if let Some(e) = notifications.error.get() {
                                        let forbidden = e.code == "gh.notifications-forbidden";
                                        let message = e.message.clone();
                                        return view! {
                                            <div class="gh-notification-error">
                                                <Callout kind="danger">{message}</Callout>
                                                {forbidden
                                                    .then(|| {
                                                        view! {
                                                            <div class="gh-scope-help">
                                                                <p class="muted">
                                                                    {move || t("github.notifications_permission")}
                                                                    <code>"notifications"</code>
                                                                    {move || t("github.notifications_permission_suffix")}
                                                                </p>
                                                                <CommandPreview>"gh auth refresh -s notifications"</CommandPreview>
                                                                <button
                                                                    class="btn ghost sm"
                                                                    on:click=move |_| {
                                                                        copy_to_clipboard("gh auth refresh -s notifications");
                                                                        store.success(
                                                                            "Comando copiado",
                                                                            Some(t("github.paste_retry")),
                                                                        );
                                                                    }
                                                                >
                                                                    <Icon name="note" /> " " {move || t("github.copy_command")}
                                                                </button>
                                                            </div>
                                                        }
                                                    })}
                                                <button class="btn" on:click=move |_| notifications.reload()>
                                                    <Icon name="refresh" /> " Reintentar"
                                                </button>
                                            </div>
                                        }
                                            .into_any();
                                    }
                                    if notifications.loading.get()
                                        && notifications.data.with(Option::is_none)
                                    {
                                        return view! {
                                            <div class="gh-skeleton-list">
                                                {(0..4)
                                                    .map(|_| view! { <div class="gh-skeleton"></div> })
                                                    .collect_view()}
                                            </div>
                                        }
                                            .into_any();
                                    }
                                    let list = filtered_notifications();
                                    if list.is_empty() {
                                        let filtered = notification_filter.get()
                                            == NotificationFilter::Unread
                                            || !search.get().is_empty();
                                        let message = if filtered {
                                            t("github.no_notification_filter")
                                        } else {
                                            t("github.no_notifications")
                                        };
                                        return view! {
                                            <Empty title=message icon="bell">
                                                <p class="muted">
                                                    {move || t("github.notifications_empty")}
                                                </p>
                                            </Empty>
                                        }
                                            .into_any();
                                    }
                                    view! {
                                        <div class="gh-notification-list">
                                            <For
                                                each=move || filtered_notifications()
                                                key=|notification| notification.id.clone()
                                                children=move |notification: GhNotificationDto| {
                                                    let unread = notification.unread;
                                                    let url = notification.url.clone();
                                                    let title = notification.title.clone();
                                                    let open_url_value = url.clone();
                                                    let read_id = notification.id.clone();
                                                    let read_id_value = read_id.clone();
                                                    let reason = notification_reason_label(&notification.reason)
                                                        .to_string();
                                                    let item_type = notification_type_label(&notification.item_type)
                                                        .to_string();
                                                    let icon = notification_icon(&notification.item_type);
                                                    let repository = if notification.repository.is_empty() {
                                                        "GitHub".to_string()
                                                    } else {
                                                        notification.repository.clone()
                                                    };
                                                    let updated = notification.updated_at.clone();
                                                    let open_label = tf("github.open_notification_aria", &[("title", title.clone())]);
                                                    let read_label = tf("github.mark_read_aria", &[("title", title.clone())]);
                                                    view! {
                                                        <article
                                                            class=if unread {
                                                                "gh-notification unread"
                                                            } else {
                                                                "gh-notification"
                                                            }
                                                        >
                                                            <span class="gh-notification-state" aria-hidden="true">
                                                                {unread
                                                                    .then(|| view! { <span class="gh-unread-dot"></span> })}
                                                            </span>
                                                            <div class="gh-notification-main">
                                                                <div class="gh-notification-line">
                                                                    <span
                                                                        class="gh-notification-type"
                                                                        title=item_type.clone()
                                                                    >
                                                                        <Icon name=icon />
                                                                    </span>
                                                                    <button
                                                                        type="button"
                                                                        class="gh-notification-title"
                                                                        title=open_label.clone()
                                                                        aria-label=open_label.clone()
                                                                        on:click=move |_| {
                                                                            open_url(open_url_value.clone())
                                                                        }
                                                                    >
                                                                        {title.clone()}
                                                                    </button>
                                                                    <span class="gh-notification-reason">{reason}</span>
                                                                </div>
                                                                <div class="gh-notification-meta">
                                                                    <span>
                                                                        <Icon name="folder" /> " " {repository}
                                                                    </span>
                                                                    <span>{item_type}</span>
                                                                    <span title=format_date(&updated)>
                                                                        {move || t("github.updated_prefix")} {relative_time(&updated)}
                                                                    </span>
                                                                </div>
                                                            </div>
                                                            <div class="gh-notification-actions">
                                                                <button
                                                                    type="button"
                                                                    class="btn ghost sm"
                                                                    title=move || t("github.open_github")
                                                                    aria-label=open_label
                                                                    on:click=move |_| open_url(url.clone())
                                                                >
                                                                    <Icon name="external" />
                                                                </button>
                                                                {unread
                                                                    .then(|| {
                                                                        view! {
                                                                            <button
                                                                                type="button"
                                                                                class="btn ghost sm"
                                                                                title=move || t("github.mark_read")
                                                                                aria-label=read_label
                                                                                on:click=move |_| {
                                                                                    mark_notification_read(read_id_value.clone())
                                                                                }
                                                                            >
                                                                                <Icon name="check" />
                                                                            </button>
                                                                        }
                                                                    })}
                                                            </div>
                                                        </article>
                                                    }
                                                }
                                            />
                                        </div>
                                    }
                                        .into_any()
                                }}
                            </div>
                        }
                            .into_any(),
                    }
                }}
            </div>

            {move || {
                pr_wizard
                    .get()
                    .then(|| {
                        view! {
                            <CreatePullRequestWizard
                                repo=path.get_value()
                                branches=Signal::derive(move || branches.data.get())
                                initial_title=wizard_title.get()
                                initial_body=wizard_body.get()
                                on_close=move |()| {
                                    pr_wizard.set(false);
                                    wizard_title.set(String::new());
                                    wizard_body.set(String::new());
                                }
                                on_done=refresh_repo
                            />
                        }
                    })
            }}
            {move || {
                issue_dialog
                    .get()
                    .then(|| {
                        view! {
                            <CreateIssueWizard
                                repo=path.get_value()
                                on_close=move |()| issue_dialog.set(false)
                                on_done=refresh_repo
                            />
                        }
                    })
            }}
            {move || {
                issue_branch
                    .get()
                    .map(|issue| {
                        view! {
                            <CreateIssueBranchWizard
                                repo=path.get_value()
                                issue=issue
                                branches=Signal::derive(move || branches.data.get())
                                on_close=move |()| issue_branch.set(None)
                                on_done=refresh_repo
                            />
                        }
                    })
            }}
            {move || {
                checkout
                    .get()
                    .map(|target| {
                        let stash = target.dirty > 0;
                        view! {
                            <Dialog
                                title=tf("github.checkout_title", &[("number", target.number.to_string())])
                                on_close=move |()| checkout.set(None)
                                footer=Box::new(move || {
                                    view! {
                                        <button
                                            class="btn ghost"
                                            on:click=move |_| checkout.set(None)
                                            disabled=move || busy_checkout.get()
                                        >
                                            {move || t("common.cancel")}
                                        </button>
                                        <div class="grow"></div>
                                        <button
                                            class="btn primary"
                                            disabled=move || busy_checkout.get()
                                            on:click=move |_| confirm_checkout(stash)
                                        >
                                            <Show when=move || busy_checkout.get()>
                                                <span class="spinner"></span>
                                            </Show>
                                            {if stash { t("github.checkout_stash") } else { t("github.checkout_continue") }}
                                        </button>
                                    }
                                        .into_any()
                                })
                            >
                                <div class="summary">
                                    <div class="summary-row">
                                        <span class="muted">"PR"</span>
                                        <strong>
                                            "#" {target.number} " · " {target.title.clone()}
                                        </strong>
                                    </div>
                                    <div class="summary-row">
                                        <span class="muted">"Rama"</span>
                                        <strong class="mono">{target.head.clone()}</strong>
                                    </div>
                                </div>
                                {if stash {
                                    view! {
                                        <Callout kind="warn">
                                            {move || t("github.checkout_dirty_prefix")} <strong>{target.dirty}</strong>
                                            {move || t("github.checkout_dirty_suffix")}
                                        </Callout>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <Callout kind="info">
                                            {move || t("github.checkout_clean")}
                                        </Callout>
                                    }
                                        .into_any()
                                }}
                                <CommandPreview>
                                    {format!(
                                        "{}gh pr checkout {}",
                                        if stash { "git stash push -u && " } else { "" },
                                        target.number
                                    )}
                                </CommandPreview>
                            </Dialog>
                        }
                    })
            }}
        </section>
    }
}

fn review_label(decision: &str) -> &'static str {
    match decision.to_ascii_uppercase().as_str() {
        "APPROVED" => ts("github.review_approved"),
        "CHANGES_REQUESTED" => ts("github.review_changes"),
        "REVIEW_REQUIRED" => ts("github.review_pending"),
        _ => ts("github.review_done"),
    }
}

fn merge_label(state: &str) -> &'static str {
    match state.to_ascii_uppercase().as_str() {
        "MERGEABLE" => ts("github.mergeable"),
        "CONFLICTING" => ts("github.conflicting"),
        "UNKNOWN" => ts("github.merge_unknown"),
        _ => ts("github.mergeable_fallback"),
    }
}
