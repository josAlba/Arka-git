//! Panel «Asistente» (F-12.7): chat en streaming, contexto, prompts, historial y
//! acciones seguras sobre las respuestas (F-12.9).

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

use arka_contract::{
    AgentModeDto, AgentProgressDto, AgentRun, AgentStepDto, AgentStepStatusDto, AiSettings,
    AssistantWindowFullscreen, Chat, ChatAttachmentDto, ChatAttachmentKind, ChatContextPreview,
    ChatConversationSummaryDto, ChatHistoryArchive, ChatHistoryDelete, ChatHistoryGet,
    ChatHistoryList, ChatHistoryRename, ChatHistorySave, ChatIntentDto, ChatMessageDto,
    ChatPreviewDto, ChatPromptDto, ChatPrompts, ChatRole, Checkout, CurrentIdentity,
    DeleteChatPrompt, ErrorDto, Fetch, FindingKindDto, MemoryStatus, Pull, Push, RenderChatPrompt,
    SaveChatPrompt, SaveMarkdown, Stash, VcBranches,
};
use leptos::html::{Div, Textarea};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::ai_setup::active_provider_label;
use crate::assistant_conversations::{
    ContextAge, ConversationGroup, archived_conversations, archived_count, context_age,
    group_conversations, shows_late_reply,
};
use crate::assistant_findings::{
    FINDINGS_WIDTH_KEY, FINDINGS_WIDTH_MAX, FINDINGS_WIDTH_MIN, clamp_width, group_findings,
    kind_style, latest_findings, location, parse_width, regenerate_from, rewind_to, visible_answer,
};
use crate::assistant_state::{
    ComposerMode, LivePhase, LiveRun, ModelCapability, StepKind, Suggestion, UsageLevel,
    context_usage, format_cost, format_elapsed, format_tokens, model_capabilities, short_target,
    status_class, step_files, summarize,
};
use crate::chat::{
    ChatCommand, ChatSegment, CommandKind, ComposerKey, FlushPlan, StreamThrottle, chat_user,
    commands_in_block, commit_proposal, composer_sends, context_limit_for_model, estimate_tokens,
    parse_markdown, pull_request_proposal,
};
use crate::components::model_switcher::ModelSwitcher;
use crate::components::ui::{Avatar, Callout, CommandPreview, ConfirmDanger, Dialog, Empty};
use crate::format::basename;
use crate::i18n::{t, tf, tp};
use crate::icons::Icon;
use crate::ipc::{Cancel, call, stream};
use crate::markdown::{Block, parse_blocks};
use crate::screens::github::inline_nodes;
use crate::store::{CommitDraft, PrDraft, Store, ToastKind};
use crate::util::{copy_to_clipboard, format_date, spawn, use_async};

/// Wizard existente que se abre desde una propuesta del asistente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatWizard {
    Merge,
    Rebase,
    Reset(Option<String>),
}

/// Acción elegida en el contenido de una respuesta.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MessageAction {
    Command(String),
    Commit(String, String),
    Pr(String, String),
}

fn attachment_label(a: &ChatAttachmentDto) -> String {
    match a.kind {
        ChatAttachmentKind::Staged => t("assistant.staged_attachment"),
        ChatAttachmentKind::Unstaged => t("assistant.unstaged_attachment"),
        ChatAttachmentKind::Commit => tf(
            "assistant.commit_attachment",
            &[("ref", a.reference.as_deref().unwrap_or("HEAD").to_string())],
        ),
        ChatAttachmentKind::Branch => tf(
            "assistant.branch_attachment",
            &[("ref", a.reference.as_deref().unwrap_or("…").to_string())],
        ),
        ChatAttachmentKind::File => tf(
            "assistant.file_attachment",
            &[("ref", a.reference.as_deref().unwrap_or("…").to_string())],
        ),
        ChatAttachmentKind::PullRequest => match a.reference.as_deref() {
            Some(n) if !n.trim().is_empty() => format!("PR #{n}"),
            _ => t("assistant.current_pr_attachment"),
        },
        ChatAttachmentKind::Conflicts => t("assistant.conflicts_attachment"),
        ChatAttachmentKind::Memory => t("assistant.memory_attachment"),
    }
}

fn attachment_icon(kind: &ChatAttachmentKind) -> &'static str {
    match kind {
        ChatAttachmentKind::Staged | ChatAttachmentKind::Unstaged => "pencil",
        ChatAttachmentKind::Commit => "commit",
        ChatAttachmentKind::Branch => "branch",
        ChatAttachmentKind::File => "file",
        ChatAttachmentKind::PullRequest => "pull-request",
        ChatAttachmentKind::Conflicts => "warn",
        ChatAttachmentKind::Memory => "memory",
    }
}

fn same_attachment(a: &ChatAttachmentDto, b: &ChatAttachmentDto) -> bool {
    a.kind == b.kind && a.reference == b.reference
}

/// Bloque de Markdown de una respuesta (sin HTML: todo son nodos de texto seguros).
fn md_block(block: Block) -> AnyView {
    match block {
        Block::Heading { level, text } => match level {
            1 | 2 => view! { <h3 class="assistant-md-h">{inline_nodes(&text)}</h3> }.into_any(),
            _ => view! { <h4 class="assistant-md-h">{inline_nodes(&text)}</h4> }.into_any(),
        },
        Block::Paragraph(text) => view! { <p>{inline_nodes(&text)}</p> }.into_any(),
        Block::List(items) => view! {
            <ul>{items.into_iter().map(|i| view! { <li>{inline_nodes(&i)}</li> }).collect_view()}</ul>
        }
        .into_any(),
        Block::Quote(text) => view! { <blockquote>{inline_nodes(&text)}</blockquote> }.into_any(),
        Block::Code { language, text } => {
            let lang = language
                .as_deref()
                .map(crate::syntax::Language::from_fence)
                .unwrap_or(crate::syntax::Language::PlainText);
            view! {
                <pre class="assistant-md-pre">
                    <code>{crate::components::syntax_code::code_view(lang, &text)}</code>
                </pre>
            }
            .into_any()
        }
        Block::Table {
            header,
            align,
            rows,
        } => super::github::table_view(header, align, rows),
        Block::Rule => view! { <hr class="md-rule" /> }.into_any(),
    }
}

#[component]
fn MessageContent(
    text: String,
    #[prop(into)] on_action: Callback<MessageAction>,
    /// Las respuestas se maquetan como Markdown; lo que escribe el usuario se muestra tal cual.
    #[prop(optional)]
    markdown: bool,
) -> impl IntoView {
    let store = Store::get();
    parse_markdown(&text)
        .into_iter()
        .map(|segment| match segment {
            ChatSegment::Text(t) if markdown => view! {
                <div class="assistant-text assistant-md">
                    {parse_blocks(&t).into_iter().map(md_block).collect_view()}
                </div>
            }
            .into_any(),
            ChatSegment::Text(t) => view! { <div class="assistant-text plain">{t}</div> }.into_any(),
            ChatSegment::Code { lang, body } => {
                let copy = body.clone();
                let copy_click = move |_| {
                    copy_to_clipboard(&copy);
                    store.toast(ToastKind::Info, t("assistant.copied"), None);
                };
                let action = match lang.as_str() {
                    "commit" | "commitmsg" => {
                        let (title, rest) = commit_proposal(&body);
                        let can = !title.is_empty();
                        let act = on_action;
                        Some(view! {
                            <button
                                class="btn ai sm"
                                disabled=!can
                                title=move || t("assistant.commit_message_hint")
                                on:click=move |_| act.run(MessageAction::Commit(title.clone(), rest.clone()))
                            >
                                {move || t("assistant.use_commit_message")}
                            </button>
                        })
                        .map(|v| v.into_any())
                    }
                    "pr" | "pull-request" | "pullrequest" => {
                        let (title, rest) = pull_request_proposal(&body);
                        let can = !title.is_empty();
                        let act = on_action;
                        Some(view! {
                            <button
                                class="btn ai sm"
                                disabled=!can
                                title=move || t("assistant.pr_message_hint")
                                on:click=move |_| act.run(MessageAction::Pr(title.clone(), rest.clone()))
                            >
                                {move || t("assistant.use_commit_message")}
                            </button>
                        })
                        .map(|v| v.into_any())
                    }
                    "bash" | "sh" | "shell" | "zsh" | "console" => {
                        let content = body.clone();
                        let act = on_action;
                        Some(view! {
                            <button
                                class="btn sm"
                                title=move || t("assistant.command_review_hint")
                                on:click=move |_| act.run(MessageAction::Command(content.clone()))
                            >
                                <Icon name="play" /> " " {move || t("assistant.run_wizard_button")}
                            </button>
                        })
                        .map(|v| v.into_any())
                    }
                    _ => None,
                };
                view! {
                    <div class="assistant-code">
                        <div class="assistant-code-head">
                            <span class="assistant-lang">
                                <Icon name="terminal" />
                                {if lang.is_empty() {
                                t("assistant.code")
                            } else {
                                lang.clone()
                            }}
                            </span>
                            <div class="assistant-code-actions">
                                {action}
                                <button class="btn ghost sm assistant-copy" on:click=copy_click>
                                    <Icon name="copy" /> " " {move || t("assistant.copy")}
                                </button>
                            </div>
                        </div>
                        <pre><code>{crate::components::syntax_code::code_view(
                            crate::syntax::Language::from_fence(&lang),
                            &body,
                        )}</code></pre>
                    </div>
                }
                .into_any()
            }
        })
        .collect_view()
}

// ───────────────────────── Resumen de la investigación (#225) ─────────────────────────

fn step_kind_label(kind: StepKind) -> String {
    match kind {
        StepKind::Search => t("assistant.step_search"),
        StepKind::RepoMap => t("assistant.step_repo_map"),
        StepKind::ReadFile => t("assistant.step_read_file"),
        StepKind::Context => t("assistant.step_context"),
        StepKind::Git => t("assistant.step_git"),
        StepKind::History => t("assistant.step_history"),
        StepKind::Other => t("assistant.step_other"),
    }
}

fn step_status_label(status: AgentStepStatusDto) -> String {
    match status {
        AgentStepStatusDto::Ok => t("assistant.step_ok"),
        AgentStepStatusDto::Empty => t("assistant.step_empty"),
        AgentStepStatusDto::Error => t("assistant.step_error"),
    }
}

thread_local! {
    static NEXT_TRACE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Bloque plegable con los pasos de la investigación: icono por tipo, estado y archivos.
#[component]
fn AgentTrace(
    steps: Vec<AgentStepDto>,
    #[prop(into)] on_open_file: Callback<String>,
) -> impl IntoView {
    let summary = summarize(&steps);
    let open = RwSignal::new(false);
    let id = NEXT_TRACE.with(|n| {
        n.set(n.get() + 1);
        format!("assistant-trace-{}", n.get())
    });
    let steps = StoredValue::new(steps);
    let list = move || {
        steps
            .get_value()
            .into_iter()
            .map(|step| {
                let kind = StepKind::from_tool(&step.tool);
                let status = step.status;
                let files = step_files(&step);
                let target = step.target.clone().filter(|t| !t.trim().is_empty());
                let detail = step.detail.clone();
                view! {
                    <li class=format!("assistant-step {}", status_class(status))>
                        <span class=format!("assistant-step-icon {}", kind.class()) aria-hidden="true">
                            <Icon name=kind.icon() />
                        </span>
                        <div class="assistant-step-body">
                            <div class="assistant-step-head">
                                <span class="assistant-step-kind">{step_kind_label(kind)}</span>
                                {target.map(|t| {
                                    let full = t.clone();
                                    view! { <code class="assistant-step-target" title=full>{short_target(&t, 60)}</code> }
                                })}
                                <span class=format!("assistant-step-status {}", status_class(status))>
                                    {step_status_label(status)}
                                </span>
                            </div>
                            <div class="assistant-step-detail">{detail}</div>
                            {(!files.is_empty()).then(|| {
                                view! {
                                    <div class="assistant-step-files">
                                        {files
                                            .into_iter()
                                            .map(|path| {
                                                let open_path = path.clone();
                                                let label = tf("assistant.open_file_aria", &[("path", path.clone())]);
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="assistant-step-file"
                                                        title=move || t("assistant.open_file_hint")
                                                        aria-label=label
                                                        on:click=move |_| on_open_file.run(open_path.clone())
                                                    >
                                                        <Icon name="file" />
                                                        <span class="mono ellipsis">{path}</span>
                                                    </button>
                                                }
                                            })
                                            .collect_view()}
                                    </div>
                                }
                            })}
                        </div>
                    </li>
                }
            })
            .collect_view()
    };
    let list_id = id.clone();
    view! {
        <div class=move || if open.get() { "assistant-trace open" } else { "assistant-trace" }>
            <button
                type="button"
                class="assistant-trace-toggle"
                aria-expanded=move || open.get().to_string()
                aria-controls=id
                on:click=move |_| open.update(|o| *o = !*o)
            >
                <span class="assistant-trace-icon" aria-hidden="true"><Icon name="search" /></span>
                <span class="assistant-trace-text">
                    <span class="assistant-trace-title">{move || t("assistant.trace_title")}</span>
                    <span class="assistant-trace-summary">
                        <span>
                            {move || tp("assistant.trace_steps_one", "assistant.trace_steps_many", summary.steps)}
                        </span>
                        {(summary.files_read > 0).then(|| view! {
                            <span>
                                {move || tp("assistant.trace_files_one", "assistant.trace_files_many", summary.files_read)}
                            </span>
                        })}
                        {(summary.empty > 0).then(|| view! {
                            <span class="no-results">
                                {move || tp("assistant.trace_empty_one", "assistant.trace_empty_many", summary.empty)}
                            </span>
                        })}
                        {(summary.errors > 0).then(|| view! {
                            <span class="error">
                                {move || tp("assistant.trace_errors_one", "assistant.trace_errors_many", summary.errors)}
                            </span>
                        })}
                    </span>
                </span>
                <span class="assistant-trace-chevron" aria-hidden="true"><Icon name="chevron-down" /></span>
            </button>
            <Show when=move || open.get()>
                <ol class="assistant-trace-steps" id=list_id.clone()>{list}</ol>
            </Show>
        </div>
    }
}

#[component]
fn Bubble(
    role: ChatRole,
    /// #335: señal para que el streaming repinte el contenido sin reconstruir la burbuja.
    #[prop(into)]
    content: Signal<String>,
    #[prop(optional)] streaming: bool,
    #[prop(into)] on_action: Callback<MessageAction>,
    /// Identidad git del usuario para su avatar (Gravatar o iniciales).
    #[prop(default = None)]
    me: Option<(String, Option<String>)>,
    /// #222: modelo que generó la respuesta.
    #[prop(default = None)]
    model: Option<String>,
    /// #225: pasos de la investigación que produjo la respuesta.
    #[prop(default = Vec::new())]
    steps: Vec<AgentStepDto>,
    #[prop(optional, into)] on_open_file: Option<Callback<String>>,
    /// #392: volver a este punto de la conversación.
    #[prop(default = None)]
    on_rewind: Option<Callback<()>>,
    /// #392: regenerar esta respuesta.
    #[prop(default = None)]
    on_regenerate: Option<Callback<()>>,
    /// #392: tokens estimados de entrada y salida (el proveedor no informa del uso real).
    #[prop(default = None)]
    tokens: Option<(u64, u64)>,
) -> impl IntoView {
    let user = role == ChatRole::User;
    let store = Store::get();
    let model_meta = model.clone();
    let avatar = if user {
        let (name, email) = me.unwrap_or_else(|| (t("assistant.you"), None));
        view! { <Avatar name=name email=email.unwrap_or_default() size=24 /> }.into_any()
    } else {
        view! { <span class="assistant-avatar-ai" aria-hidden="true"><Icon name="branch" /></span> }
            .into_any()
    };
    view! {
        <div class=if user { "assistant-msg user" } else { "assistant-msg" }>
            {avatar}
            <div class="assistant-bubble">
                <div class="assistant-author">
                    {if user { t("assistant.you") } else { t("assistant.arka") }}
                    {(!user)
                        .then_some(model)
                        .flatten()
                        .map(|m| {
                            let title = tf("assistant.answered_by", &[("model", m.clone())]);
                            view! { <span class="assistant-model mono" title=title>{m}</span> }
                        })}
                </div>
                {(!steps.is_empty())
                    .then(|| {
                        let open_file = on_open_file.unwrap_or_else(|| Callback::new(|_: String| {}));
                        view! { <AgentTrace steps=steps on_open_file=open_file /> }
                    })}
                {move || {
                    // #392: el bloque de hallazgos (JSON) nunca se pinta, ni durante el streaming.
                    let text = content.with(|c| {
                        if user { c.clone() } else { visible_answer(c).to_string() }
                    });
                    view! { <MessageContent text=text on_action=on_action markdown=!user /> }
                }}
                {streaming.then(|| view! { <span class="assistant-cursor" aria-hidden="true"></span> })}
                {(!user && !streaming)
                    .then(|| {
                        view! {
                            <div class="assistant-msg-actions">
                                <button
                                    type="button"
                                    class="icon-btn"
                                    aria-label=move || t("assistant.copy_answer")
                                    title=move || t("assistant.copy_answer")
                                    on:click=move |_| {
                                        copy_to_clipboard(&content.get_untracked());
                                        store.toast(ToastKind::Info, t("assistant.copied"), None);
                                    }
                                >
                                    <Icon name="copy" />
                                </button>
                                {on_rewind.map(|cb| view! {
                                    <button
                                        type="button"
                                        class="icon-btn"
                                        aria-label=move || t("assistant.rewind")
                                        title=move || t("assistant.rewind_hint")
                                        on:click=move |_| cb.run(())
                                    >
                                        <Icon name="rotate-ccw" />
                                    </button>
                                })}
                                {on_regenerate.map(|cb| view! {
                                    <button
                                        type="button"
                                        class="icon-btn"
                                        aria-label=move || t("assistant.regenerate")
                                        title=move || t("assistant.regenerate")
                                        on:click=move |_| cb.run(())
                                    >
                                        <Icon name="refresh" />
                                    </button>
                                })}
                                <span class="assistant-msg-meta">
                                    {model_meta.clone().map(|m| view! { <span class="mono">{m}</span> })}
                                    {tokens.map(|(i, o)| {
                                        let label = tf(
                                            "assistant.tokens_estimate",
                                            &[("in", format_tokens(i)), ("out", format_tokens(o))],
                                        );
                                        view! {
                                            <span title=move || t("assistant.tokens_estimate_hint")>{label}</span>
                                        }
                                    })}
                                    {model_meta.clone().and_then(|m| {
                                        let (i, o) = tokens?;
                                        let cost = format_cost(&m, i, o)?;
                                        Some(view! {
                                            <span class="assistant-msg-cost" title=move || t("assistant.cost_estimate_hint")>{cost}</span>
                                        })
                                    })}
                                </span>
                            </div>
                        }
                    })}
            </div>
        </div>
    }
}

// ───────────────────────── Modos del composer (#227) ─────────────────────────

/// #392: título traducido de cada grupo de fecha de conversaciones.
fn group_label(group: ConversationGroup) -> String {
    match group {
        ConversationGroup::Today => t("assistant.group_today"),
        ConversationGroup::Last7Days => t("assistant.group_last7"),
        ConversationGroup::Older => t("assistant.group_older"),
    }
}

/// #392: etiqueta traducida de cada capacidad del modelo.
fn capability_label(cap: ModelCapability) -> String {
    match cap {
        ModelCapability::Vision => t("assistant.capability_vision"),
    }
}

/// #392: título de cada categoría de hallazgos.
fn finding_kind_label(kind: FindingKindDto) -> String {
    match kind {
        FindingKindDto::Bug => t("assistant.findings_bugs"),
        FindingKindDto::Risk => t("assistant.findings_risks"),
        FindingKindDto::Strength => t("assistant.findings_strengths"),
        FindingKindDto::Suggestion => t("assistant.findings_suggestions"),
    }
}

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window().and_then(|w| w.local_storage().ok().flatten())
}

/// #392: fecha local de hoy `(año, mes, día)` para agrupar conversaciones y edades.
fn today_ymd() -> (i32, u32, u32) {
    let d = js_sys::Date::new_0();
    (d.get_full_year() as i32, d.get_month() + 1, d.get_date())
}

fn mode_label(mode: ComposerMode) -> String {
    match mode {
        ComposerMode::Context => t("assistant.context"),
        ComposerMode::Investigate => t("assistant.agent"),
        ComposerMode::Plan => t("assistant.plan"),
    }
}

fn mode_hint(mode: ComposerMode) -> String {
    match mode {
        ComposerMode::Context => t("assistant.context_hint"),
        ComposerMode::Investigate => t("assistant.agent_hint"),
        ComposerMode::Plan => t("assistant.plan_hint"),
    }
}

fn send_label(mode: ComposerMode) -> String {
    match mode {
        ComposerMode::Context => t("assistant.send"),
        ComposerMode::Investigate => t("assistant.send_investigate"),
        ComposerMode::Plan => t("assistant.send_plan"),
    }
}

// ───────────────────────── Indicador «investigando» (#224) ─────────────────────────

/// #335: intervalo mínimo entre repintados del texto en streaming.
const STREAM_FLUSH_MS: u64 = 50;

/// `Date.now()` en milisegundos.
fn now_ms() -> u64 {
    js_sys::Date::now().max(0.0) as u64
}

/// Fragmento del stream del agente: progreso JSON (`AgentProgressDto`).
fn parse_progress(chunk: &str) -> Option<AgentProgressDto> {
    let value = js_sys::JSON::parse(chunk).ok()?;
    serde_wasm_bindgen::from_value(value).ok()
}

/// Verbo de la fase actual (el objetivo se pinta aparte, en monoespaciada).
fn live_verb(phase: &LivePhase) -> String {
    match phase {
        LivePhase::Thinking => t("assistant.live_thinking"),
        LivePhase::Analyzing => t("assistant.live_analyzing"),
        LivePhase::Answering => t("assistant.live_answering"),
        LivePhase::Waiting => t("assistant.live_waiting"),
        LivePhase::Writing => t("assistant.live_writing"),
        LivePhase::Running { kind, .. } => match kind {
            StepKind::Search => t("assistant.live_search"),
            StepKind::RepoMap => t("assistant.live_repo_map"),
            StepKind::ReadFile => t("assistant.live_read_file"),
            StepKind::Context => t("assistant.live_context"),
            StepKind::Git => t("assistant.live_git"),
            StepKind::History => t("assistant.live_history"),
            StepKind::Other => t("assistant.live_other"),
        },
    }
}

/// Estado vivo mientras el asistente investiga o responde: icono animado, paso actual y
/// tiempo transcurrido. Respeta `prefers-reduced-motion` (solo CSS).
#[component]
fn LiveIndicator(
    #[prop(into)] run: Signal<Option<LiveRun>>,
    #[prop(into)] now: Signal<u64>,
    #[prop(into)] on_stop: Callback<()>,
) -> impl IntoView {
    let phase = Memo::new(move |_| run.with(|r| r.as_ref().map(|r| r.phase.clone())));
    let done = Memo::new(move |_| {
        run.with(|r| {
            r.as_ref()
                .map(|r| {
                    r.steps
                        .iter()
                        .map(|s| StepKind::from_tool(&s.tool))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    });
    let elapsed = move || {
        run.with(|r| {
            r.as_ref()
                .map(|r| format_elapsed(r.elapsed_ms(now.get())))
                .unwrap_or_default()
        })
    };
    let phase_class = move || {
        phase.with(|p| match p {
            Some(LivePhase::Running { kind, .. }) => format!("assistant-live-orb {}", kind.class()),
            Some(LivePhase::Answering | LivePhase::Writing) => "assistant-live-orb writing".into(),
            _ => "assistant-live-orb".into(),
        })
    };
    view! {
        <Show when=move || phase.with(Option::is_some)>
            <div class="assistant-live">
                <span class=phase_class aria-hidden="true">
                    {move || phase.get().map(|p| view! { <Icon name=p.icon() /> })}
                </span>
                <div class="assistant-live-body">
                    <div class="assistant-live-label" role="status" aria-live="polite">
                        {move || {
                            phase
                                .get()
                                .map(|p| {
                                    let target = match &p {
                                        LivePhase::Running { target, .. } => target.clone(),
                                        _ => None,
                                    };
                                    view! {
                                        <span class="assistant-thinking">{t("assistant.live_thinking")}</span>
                                        {(!matches!(p, LivePhase::Thinking | LivePhase::Waiting)).then(|| format!(" · {} ", live_verb(&p)))}
                                        {target
                                            .map(|t| {
                                                let full = t.clone();
                                                view! {
                                                    " "
                                                    <code class="assistant-live-target" title=full>
                                                        {short_target(&t, 48)}
                                                    </code>
                                                }
                                            })}
                                        <span class="assistant-live-dots">"…"</span>
                                    }
                                })
                        }}
                    </div>
                    <div class="assistant-live-meta">
                        <span class="assistant-live-time" title=move || t("assistant.live_elapsed")>
                            <Icon name="clock" />
                            <span class="assistant-live-clock">{elapsed}</span>
                        </span>
                        <Show when=move || done.with(|d| !d.is_empty())>
                            <span class="assistant-live-steps">
                                {move || {
                                    tp(
                                        "assistant.live_steps_one",
                                        "assistant.live_steps_many",
                                        done.with(Vec::len),
                                    )
                                }}
                            </span>
                            <span class="assistant-live-trail" aria-hidden="true">
                                {move || {
                                    done.get()
                                        .into_iter()
                                        .map(|k| {
                                            view! {
                                                <span class=format!("assistant-live-step {}", k.class())>
                                                    <Icon name=k.icon() />
                                                </span>
                                            }
                                        })
                                        .collect_view()
                                }}
                            </span>
                        </Show>
                    </div>
                </div>
                <button
                    class="btn ghost sm assistant-live-stop"
                    title=move || t("assistant.live_stop_hint")
                    on:click=move |_| on_stop.run(())
                >
                    {move || t("common.stop")}
                </button>
            </div>
        </Show>
    }
}

// ───────────────────────── Diálogo de comandos (F-12.9) ─────────────────────────

#[component]
fn CommandDialog(
    repo: String,
    block: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_changed: Callback<()>,
    #[prop(into)] on_wizard: Callback<ChatWizard>,
) -> impl IntoView {
    let store = Store::get();
    let commands = commands_in_block(&block);
    let chosen = RwSignal::new(None::<ChatCommand>);
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let block_sv = StoredValue::new(block.clone());

    let execute = {
        let repo = repo.clone();
        Callback::new(move |()| {
            let Some(cmd) = chosen.get_untracked() else {
                return;
            };
            let repo = repo.clone();
            busy.set(true);
            error.set(None);
            let kind = cmd.kind.clone();
            spawn(async move {
                let fut: Pin<Box<dyn Future<Output = Result<(), ErrorDto>>>> = match kind {
                    CommandKind::Fetch => Box::pin(
                        stream(
                            Fetch {
                                repo,
                                unattended: false,
                            },
                            |_| {},
                        )
                        .0,
                    ),
                    CommandKind::Pull { rebase } => Box::pin(
                        stream(
                            Pull {
                                repo,
                                rebase,
                                ff_only: false,
                            },
                            |_| {},
                        )
                        .0,
                    ),
                    CommandKind::Push { set_upstream } => {
                        Box::pin(stream(Push { repo, set_upstream }, |_| {}).0)
                    }
                    CommandKind::Checkout { reference } => {
                        Box::pin(async move { call(Checkout { repo, reference }).await })
                    }
                    CommandKind::Stash { include_untracked } => Box::pin(async move {
                        call(Stash {
                            repo,
                            message: None,
                            include_untracked,
                        })
                        .await
                    }),
                    _ => Box::pin(async { Ok(()) }),
                };
                match fut.await {
                    Ok(()) => {
                        store.success(t("assistant.command_done"), None);
                        on_changed.try_run(());
                        on_close.try_run(());
                    }
                    Err(e) => error.set(Some(e.message)),
                }
                busy.try_set(false);
            });
        })
    };

    let run_wizard = Callback::new(move |cmd: ChatCommand| {
        let target = match &cmd.kind {
            CommandKind::Reset { target } => target.clone(),
            _ => None,
        };
        let wizard = match &cmd.kind {
            CommandKind::Merge => ChatWizard::Merge,
            CommandKind::Rebase => ChatWizard::Rebase,
            _ => ChatWizard::Reset(target),
        };
        on_wizard.run(wizard);
        on_close.run(());
    });

    let has_commands = !commands.is_empty();
    let rows = commands
        .into_iter()
        .map(|cmd| {
            let label = cmd.label().to_string();
            let raw = cmd.raw.clone();
            let for_wizard = cmd.clone();
            let for_confirm = cmd.clone();
            let has_wizard = cmd.has_wizard();
            view! {
                <div class="assistant-cmd-row">
                    <div class="grow">
                        <span class="badge">{label}</span>
                        <code class="mono">{raw}</code>
                    </div>
                    {if has_wizard {
                        view! {
                            <button class="btn sm" on:click=move |_| run_wizard.run(for_wizard.clone())>
                                {move || t("assistant.open_wizard")}
                            </button>
                        }
                            .into_any()
                    } else {
                        view! {
                            <button class="btn sm" on:click=move |_| chosen.set(Some(for_confirm.clone()))>
                                {move || t("assistant.review")}
                            </button>
                        }
                            .into_any()
                    }}
                </div>
            }
        })
        .collect_view();

    let confirm = move || {
        chosen.get().map(|cmd| {
            let raw = cmd.raw.clone();
            let other = matches!(cmd.kind, CommandKind::Other | CommandKind::Merge | CommandKind::Rebase | CommandKind::Reset { .. });
            let copy = raw.clone();
            view! {
                <div class="assistant-cmd-confirm">
                    <CommandPreview>{raw.clone()}</CommandPreview>
                    {if other {
                        view! {
                            <Callout kind="warn">
                                {move || t("assistant.no_safe_command")}
                            </Callout>
                        }
                            .into_any()
                    } else {
                        view! {
                            <Callout kind="info">
                                {move || t("assistant.confirm_before_run")}
                            </Callout>
                        }
                            .into_any()
                    }}
                    {move || {
                        error
                            .get()
                            .map(|e| view! { <div class="error">{e}</div> })
                    }}
                    <div class="row">
                        <button class="btn ghost" on:click=move |_| {
                            copy_to_clipboard(&copy);
                            store.toast(ToastKind::Info, t("assistant.copied"), None);
                        }>{move || t("assistant.copy")}</button>
                        <div class="grow"></div>
                        {(!other).then(|| view! {
                            <button class="btn primary" disabled=move || busy.get() on:click=move |_| execute.run(())>
                                <Show when=move || busy.get()>
                                    <span class="spinner"></span>
                                </Show>
                                {move || t("assistant.run")}
                            </button>
                        })}
                    </div>
                </div>
            }
        })
    };

    view! {
        <Dialog
            title=move || t("assistant.run_wizard_button")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.cancel")}
                    </button>
                }
                    .into_any()
            })
        >
            <Callout kind="info">
                {move || t("assistant.never_auto")}
            </Callout>
            <div class="assistant-cmd-list">{rows}</div>
            {(!has_commands).then(|| {
                view! {
                    <div class="assistant-code">
                        <pre><code>{block_sv.get_value()}</code></pre>
                    </div>
                    <Callout kind="warn">
                        {move || t("assistant.no_commands")}
                    </Callout>
                }
            })}
            {move || confirm()}
        </Dialog>
    }
}

// ───────────────────────── Biblioteca de prompts (F-12.8) ─────────────────────────

#[component]
fn PromptsDialog(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_insert: Callback<String>,
) -> impl IntoView {
    let store = Store::get();
    let prompts = use_async(|| call(ChatPrompts));
    let form_open = RwSignal::new(false);
    let editing_id = RwSignal::new(None::<String>);
    let name = RwSignal::new(String::new());
    let body = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let pending_delete = RwSignal::new(None::<String>);

    let start_new = Callback::new(move |()| {
        editing_id.set(None);
        name.set(String::new());
        body.set(String::new());
        error.set(None);
        form_open.set(true);
    });
    let start_edit = Callback::new(move |p: ChatPromptDto| {
        editing_id.set(Some(p.id));
        name.set(p.name);
        body.set(p.body);
        error.set(None);
        form_open.set(true);
    });
    let save = move || {
        busy.set(true);
        let msg = SaveChatPrompt {
            id: editing_id.get_untracked(),
            name: name.get_untracked(),
            body: body.get_untracked(),
        };
        // ADR-0014: el command solo devuelve el id; la lista se relee con la query `ChatPrompts`.
        let saved_name = msg.name.trim().to_string();
        spawn(async move {
            match call(msg).await {
                Ok(_id) => {
                    store.success(tf("assistant.prompt_saved", &[("name", saved_name)]), None);
                    form_open.try_set(false);
                    prompts.reload();
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
            busy.try_set(false);
        });
    };
    let remove = Callback::new(move |id: String| {
        spawn(async move {
            match call(DeleteChatPrompt { id }).await {
                Ok(()) => {
                    pending_delete.try_set(None);
                    prompts.reload();
                }
                Err(e) => store.report(&e, &t("assistant.prompt_delete_failed")),
            }
        });
    });
    let insert = Callback::new(move |p: ChatPromptDto| {
        busy.set(true);
        let repo = repo.clone();
        spawn(async move {
            match call(RenderChatPrompt { repo, body: p.body }).await {
                Ok(text) => {
                    on_insert.try_run(text);
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("assistant.prompt_prepare_failed")),
            }
            busy.try_set(false);
        });
    });

    let list = move || {
        let Some(data) = prompts.data.get() else {
            return view! { <div class="muted">{move || t("assistant.prompts_loading")}</div> }
                .into_any();
        };
        if data.prompts.is_empty() {
            return view! {
                <Empty title=move || t("assistant.prompts_empty") icon="note">
                    <p class="muted">{move || t("assistant.prompts_empty_hint")}</p>
                </Empty>
            }
            .into_any();
        }
        data.prompts
            .into_iter()
            .map(|p| {
                let builtin = p.builtin;
                let vars = ["diff", "branch", "commits"]
                    .into_iter()
                    .filter(|v| p.body.contains(&format!("{{{{{v}}}}}"))
                        || p.body.contains(&format!("{{{{ {v} }}}}")))
                    .collect::<Vec<_>>();
                let preview = p.body.lines().next().unwrap_or_default().to_string();
                let use_p = p.clone();
                let edit_p = p.clone();
                let del_id = p.id.clone();
                let delete_name = p.name.clone();
                let pending_id = del_id.clone();
                let is_pending = move || pending_delete.get().as_deref() == Some(pending_id.as_str());
                view! {
                    <div class="assistant-prompt-row">
                        <div class="grow">
                            <div class="row">
                                <strong>{p.name.clone()}</strong>
                                {(builtin).then(|| view! { <span class="badge">{move || t("assistant.prompt_builtin")}</span> })}
                                {vars
                                    .into_iter()
                                    .map(|v| view! { <span class="assistant-var">{format!("{{{{{v}}}}}")}</span> })
                                    .collect_view()}
                            </div>
                            <div class="muted ellipsis">{preview}</div>
                        </div>
                        <button
                            class="btn ai sm"
                            disabled=move || busy.get()
                            on:click=move |_| insert.run(use_p.clone())
                        >
                            {move || t("assistant.prompt_use")}
                        </button>
                        <button
                            class="btn ghost sm"
                            aria-label=move || tf("assistant.prompt_edit_aria", &[("name", p.name.clone())])
                            on:click=move |_| start_edit.run(edit_p.clone())
                        >
                            <Icon name="pencil" />
                        </button>
                        {move || {
                            let delete_name = delete_name.clone();
                            if is_pending() {
                                let id = del_id.clone();
                                view! {
                                    <button class="btn danger sm" on:click=move |_| remove.run(id.clone())>
                                        {move || t("common.remove")}
                                    </button>
                                    <button class="btn ghost sm" on:click=move |_| pending_delete.set(None)>
                                        {move || t("assistant.delete_no")}
                                    </button>
                                }
                                    .into_any()
                            } else {
                                let id = p.id.clone();
                                view! {
                                    <button
                                        class="btn ghost sm"
                                        aria-label=move || tf("assistant.prompt_delete_aria", &[("name", delete_name.clone())])
                                        on:click=move |_| pending_delete.set(Some(id.clone()))
                                    >
                                        <Icon name="close" />
                                    </button>
                                }
                                    .into_any()
                            }
                        }}
                    </div>
                }
            })
            .collect_view()
            .into_any()
    };

    view! {
        <Dialog
            title=move || t("assistant.prompt_library")
            on_close=on_close
            width=760
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(())>
                        {move || t("common.close")}
                    </button>
                }
                    .into_any()
            })
        >
            <div class="assistant-prompt-head">
                <p class="muted">
                    {move || t("assistant.prompt_variables")}
                    <span class="assistant-var">"{{diff}}"</span> {move || t("assistant.prompt_variables_diff")}
                    <span class="assistant-var">"{{branch}}"</span> {move || t("assistant.prompt_variables_branch")}
                    <span class="assistant-var">"{{commits}}"</span> {move || t("assistant.prompt_variables_commits")}
                </p>
                <button class="btn primary sm" on:click=move |_| start_new.run(())>
                    <Icon name="plus" /> " " {move || t("assistant.prompt_new")}
                </button>
            </div>
            <Show when=move || form_open.get() fallback=|| ()>
                <div class="assistant-prompt-form">
                    <label class="field">
                        <span>{move || t("assistant.prompt_name")}</span>
                        <input
                            class="input"
                            aria-label=move || t("assistant.prompt_name_aria")
                            prop:value=move || name.get()
                            on:input=move |e| name.set(event_target_value(&e))
                            placeholder=move || t("assistant.prompt_name_placeholder")
                        />
                    </label>
                    <label class="field">
                        <span>{move || t("assistant.prompt_label")}</span>
                        <textarea
                            class="textarea"
                            aria-label=move || t("assistant.prompt_text_aria")
                            prop:value=move || body.get()
                            on:input=move |e| body.set(event_target_value(&e))
                            placeholder=move || t("assistant.prompt_placeholder")
                        ></textarea>
                    </label>
                    {move || error.get().map(|e| view! { <div class="error">{e}</div> })}
                    <div class="row">
                        <button class="btn ghost" on:click=move |_| form_open.set(false)>
                            {move || t("common.cancel")}
                        </button>
                        <div class="grow"></div>
                        <button class="btn primary" disabled=move || busy.get() on:click=move |_| save()>
                            <Show when=move || busy.get()>
                                <span class="spinner"></span>
                            </Show>
                            {move || t("common.save")}
                        </button>
                    </div>
                </div>
            </Show>
            {move || prompts.error.get().map(|e| view! { <Callout kind="danger">{e.message}</Callout> })}
            <div class="assistant-prompt-list">{list}</div>
        </Dialog>
    }
}

// ───────────────────────── Panel principal ─────────────────────────

/// F-12.10: conversación a la que pertenece una petición en curso.
struct ChatOrigin {
    repo: String,
    id: Option<String>,
    title: Option<String>,
}

/// F-12.10: la respuesta llegó con el panel desmontado (otra pestaña a la vista). Se guarda en el
/// historial y se abrirá al volver; si falló, la pregunta vuelve al borrador.
async fn finish_without_panel(
    store: Store,
    origin: ChatOrigin,
    mut messages: Vec<ChatMessageDto>,
    attachments: Vec<ChatAttachmentDto>,
    answer: Result<ChatMessageDto, arka_contract::ErrorDto>,
) {
    let name = basename(&origin.repo).to_string();
    match answer {
        Ok(answer) => {
            messages.push(answer);
            let saved = call(ChatHistorySave {
                repo: origin.repo.clone(),
                id: origin.id,
                title: origin.title,
                messages,
                attachments,
            })
            .await;
            match saved {
                Ok(saved) => {
                    store.deliver_late_reply(&origin.repo, saved.id);
                    store.success(t("assistant.late_reply"), Some(name));
                }
                Err(e) => store.report(&e, &t("assistant.save_failed")),
            }
        }
        Err(e) => {
            if let Some(question) = messages.pop() {
                store.restore_question(&origin.repo, question.content);
            }
            if e.code != "ai.cancelled" && e.code != "agent.cancelled" {
                store.report(&e, &name);
            }
        }
    }
}

#[component]
pub fn AssistantPanel(
    /// Repo base de la pestaña: clave del borrador, la conversación y el historial (#328).
    repo: String,
    /// #328: worktree activo de la pestaña. Los comandos git del chat se ejecutan en él y
    /// cambiarlo no recrea el panel (no se pierde la respuesta en curso ni la conversación).
    #[prop(optional, into)]
    active_worktree: Option<Signal<Option<String>>>,
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_changed: Callback<()>,
    #[prop(into)] on_wizard: Callback<ChatWizard>,
    /// Abre el asistente en una ventana aparte (solo en el panel acoplado).
    #[prop(optional, into)]
    on_detach: Option<Callback<()>>,
    /// #392: ventana independiente (columna izquierda de conversaciones y pantalla completa).
    #[prop(optional)]
    window_mode: bool,
) -> impl IntoView {
    let store = Store::get();
    let repo_sv = StoredValue::new(repo.clone());
    let repo_label = basename(&repo).to_string();
    // #328: ruta sobre la que trabaja el chat (worktree activo o repo base).
    let git_repo = Memo::new(move |_| {
        let worktree = active_worktree.and_then(|w| w.get());
        crate::active_worktree::active_repo(&repo_sv.get_value(), worktree.as_deref())
    });
    // Identidad git efectiva del repositorio para el avatar del usuario (Gravatar o iniciales).
    let me = RwSignal::new(None::<(String, Option<String>)>);
    {
        let repo = repo.clone();
        spawn(async move {
            if let Ok(id) = call(CurrentIdentity { repo }).await {
                me.try_set(Some(chat_user(
                    id.user_name.as_deref(),
                    id.email.as_deref(),
                    &t("assistant.you"),
                )));
            }
        });
    }
    let messages = RwSignal::new(Vec::<ChatMessageDto>::new());
    // #335: texto pintado del streaming; solo cambia al repintar (≤ 1 vez cada STREAM_FLUSH_MS).
    let streaming = RwSignal::new(None::<String>);
    let stream_buffer = StoredValue::new(StreamThrottle::new(STREAM_FLUSH_MS));
    let stream_text = Memo::new(move |_| streaming.get().unwrap_or_default());
    let error = RwSignal::new(None::<String>);
    // F-42.7: el borrador vive en el store (por repositorio) y se restaura al relanzar.
    let draft = store.assistant_draft(&repo);
    let attachments = RwSignal::new(Vec::<ChatAttachmentDto>::new());
    let preview = RwSignal::new(None::<ChatPreviewDto>);
    let preview_seq = StoredValue::new(0u64);
    let running = RwSignal::new(false);
    // F-22.1/F-22.2: agente interno de solo lectura y último plan exportable.
    let agent_running = RwSignal::new(false);
    // #224: paso actual y tiempo transcurrido mientras investiga o responde.
    let live = RwSignal::new(None::<LiveRun>);
    let now = RwSignal::new(now_ms());
    let ticker = StoredValue::new(None::<IntervalHandle>);
    let last_plan = RwSignal::new(None::<String>);
    let conversation_id = RwSignal::new(None::<String>);
    let conversation_title = RwSignal::new(None::<String>);
    let history = RwSignal::new(Vec::<ChatConversationSummaryDto>::new());
    let tabs = RwSignal::new(Vec::<(String, String)>::new());
    let switching = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let busy = move || running.get() || agent_running.get() || switching.get() || saving.get();
    let drafts = StoredValue::new(std::collections::HashMap::<
        Option<String>,
        (String, ComposerMode, Option<String>, Vec<ChatAttachmentDto>),
    >::new());
    Effect::new(move |_| {
        if let (Some(id), Some(title)) = (conversation_id.get(), conversation_title.get()) {
            tabs.update(|items| {
                if let Some(tab) = items.iter_mut().find(|tab| tab.0 == id) {
                    tab.1 = title;
                } else {
                    items.push((id, title));
                }
            });
        }
    });
    let history_open = RwSignal::new(false);
    // La preferencia de escritorio es independiente de la apertura temporal en compacto.
    let narrow = || {
        crate::panels::compact_assistant(
            window()
                .inner_width()
                .ok()
                .and_then(|w| w.as_f64())
                .unwrap_or(520.0),
        )
    };
    let compact = RwSignal::new(window_mode && narrow());
    let pinned = RwSignal::new(true);
    let drawer = RwSignal::new(false);
    let sidebar_visible = move || {
        if compact.get() {
            drawer.get()
        } else {
            pinned.get()
        }
    };
    let history_button = NodeRef::<leptos::html::Button>::new();
    if window_mode {
        let resize = window_event_listener(leptos::ev::resize, move |_| {
            let next = narrow();
            if compact.get_untracked() != next {
                drawer.set(false);
                compact.set(next);
            }
        });
        on_cleanup(move || resize.remove());
    }
    // #392: columna izquierda de conversaciones (solo en ventana aparte).
    let show_archived = RwSignal::new(false);
    let open_menu = RwSignal::new(None::<String>);
    let renaming = RwSignal::new(None::<(String, String)>);
    let rename_draft = RwSignal::new(String::new());
    let fullscreen = RwSignal::new(false);
    let prompts_open = RwSignal::new(false);
    let attach_open = RwSignal::new(false);
    let ai_ready = RwSignal::new(None::<bool>);
    // #222: «Proveedor · modelo» activo en la cabecera.
    let provider_label = RwSignal::new(None::<String>);
    let active_model = RwSignal::new(None::<String>);
    // #392: antigüedad del contexto indexado («Memoria · hace 2 d»).
    let context_age_iso = RwSignal::new(None::<String>);
    // #130: anillo de contexto. La ventana se estima por familia de modelo; el uso incluye
    // conversación, borrador y adjuntos automáticos (memoria) vía la vista previa.
    let context_limit = RwSignal::new(128_000u64);
    let cancel = StoredValue::new(None::<Cancel>);
    let scroller = NodeRef::<Div>::new();
    let commit_ref = RwSignal::new("HEAD".to_string());
    let file_ref = RwSignal::new(String::new());
    let pr_ref = RwSignal::new(String::new());
    let branch_base = RwSignal::new("main".to_string());
    let branch_head = RwSignal::new(String::new());
    let command_block = RwSignal::new(None::<String>);
    // #227: modo del composer (chat con contexto, investigar o plan).
    let mode = RwSignal::new(ComposerMode::default());
    let input_ref = NodeRef::<Textarea>::new();
    let sparks = crate::appearance::Sparks::new();

    let branches = use_async(move || {
        call(VcBranches {
            repo: git_repo.get(),
        })
    });
    Effect::new(move |_| {
        let Some(data) = branches.data.get() else {
            return;
        };
        if branch_head.with_untracked(String::is_empty)
            && let Some(current) = data.local.iter().find(|b| b.is_current)
        {
            branch_head.set(current.short_name.clone());
        }
        if branch_base.with_untracked(|b| b.is_empty() || b == "main")
            && !data.local.iter().any(|b| b.short_name == "main")
        {
            let preferred = ["develop", "master"]
                .into_iter()
                .find(|n| data.local.iter().any(|b| b.short_name == *n))
                .map(str::to_string)
                .or_else(|| {
                    data.local
                        .iter()
                        .find(|b| b.short_name != branch_head.get_untracked())
                        .map(|b| b.short_name.clone())
                });
            if let Some(name) = preferred {
                branch_base.set(name);
            }
        }
    });

    // F-12.7: si la IA está lista, con qué proveedor y modelo (también tras cambiarlo aquí).
    let refresh_ai = move || {
        spawn(async move {
            if let Ok(settings) = call(AiSettings).await {
                let active = settings
                    .active_provider
                    .and_then(|kind| settings.providers.iter().find(|p| p.kind == kind).cloned());
                let ready = active.as_ref().is_some_and(|p| p.configured);
                let model = active
                    .and_then(|p| p.model.or(Some(p.default_model)))
                    .unwrap_or_default();
                context_limit.try_set(context_limit_for_model(&model));
                ai_ready.try_set(Some(ready));
                active_model.try_set(Some(model));
                provider_label.try_set(active_provider_label(&settings));
            }
        });
    };

    // F-12.7: al abrir, comprobar si la IA está lista y refrescar el historial del repo.
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        let repo = repo_sv.get_value();
        refresh_ai();
        let age_repo = repo.clone();
        spawn(async move {
            if let Ok(list) = call(ChatHistoryList { repo }).await {
                history.try_set(list);
            }
        });
        spawn(async move {
            if let Ok(status) = call(MemoryStatus { repo: age_repo }).await {
                context_age_iso.try_set(status.last_indexed_at);
            }
        });
    });

    let refresh_history = Callback::new(move |()| {
        let repo = repo_sv.get_value();
        spawn(async move {
            if let Ok(list) = call(ChatHistoryList { repo }).await {
                history.try_set(list);
            }
        });
    });

    // F-12.10: se guarda localmente tras cada respuesta; nunca contiene claves.
    let persist = Callback::new(
        move |(msgs, atts): (Vec<ChatMessageDto>, Vec<ChatAttachmentDto>)| {
            let repo = repo_sv.get_value();
            let id = conversation_id.get_untracked();
            let title = conversation_title.get_untracked();
            saving.set(true);
            let repo_saved = repo.clone();
            spawn(async move {
                let result = call(ChatHistorySave {
                    repo,
                    id,
                    title,
                    messages: msgs,
                    attachments: atts,
                })
                .await;
                let unmounted = saving.try_set(false).is_some();
                match result {
                    Ok(saved) if unmounted => store.deliver_late_reply(&repo_saved, saved.id),
                    Ok(saved) => {
                        conversation_id.try_set(Some(saved.id));
                        conversation_title.try_set(Some(saved.title));
                        refresh_history.try_run(());
                    }
                    Err(e) => store.report(&e, &t("assistant.save_failed")),
                }
            });
        },
    );

    // F-12.10: a qué conversación pertenece lo que se pide, por si el panel desaparece antes.
    let chat_origin = move || ChatOrigin {
        repo: repo_sv.get_value(),
        id: conversation_id.get_untracked(),
        title: conversation_title.get_untracked(),
    };

    // Vista previa con retardo: evita resolver el diff en cada tecla.
    Effect::new(move |_| {
        let text = draft.get();
        let atts = attachments.get();
        let _ = open.get();
        let id = preview_seq.with_value(|n| n + 1);
        preview_seq.set_value(id);
        if text.trim().is_empty() {
            preview.set(None);
            return;
        }
        let repo = git_repo.get_untracked();
        set_timeout(
            move || {
                if preview_seq.try_with_value(|n| *n) != Some(id) {
                    return;
                }
                spawn(async move {
                    if let Ok(p) = call(ChatContextPreview {
                        repo: Some(repo),
                        text,
                        attachments: atts,
                    })
                    .await
                    {
                        preview.try_set(Some(p));
                    }
                });
            },
            Duration::from_millis(450),
        );
    });

    // #224: el reloj solo late mientras hay algo en curso.
    Effect::new(move |_| {
        let active = live.with(Option::is_some);
        if let Some(h) = ticker.get_value() {
            h.clear();
            ticker.set_value(None);
        }
        if active {
            now.set(now_ms());
            let h = set_interval_with_handle(
                move || {
                    now.try_set(now_ms());
                },
                Duration::from_millis(1000),
            )
            .ok();
            ticker.set_value(h);
        }
    });
    on_cleanup(move || {
        if let Some(h) = ticker.try_get_value().flatten() {
            h.clear();
        }
    });

    // Mantiene el hilo al final mientras llega el streaming; #335: un solo scroll por frame.
    let scroll_pending = StoredValue::new(false);
    Effect::new(move |_| {
        messages.track();
        streaming.track();
        let _ = live.with(Option::is_some);
        if scroller.get().is_none() || scroll_pending.get_value() {
            return;
        }
        scroll_pending.set_value(true);
        request_animation_frame(move || {
            scroll_pending.try_set_value(false);
            if let Some(el) = scroller.try_get_untracked().flatten() {
                el.set_scroll_top(el.scroll_height());
            }
        });
    });

    // #335: pinta lo acumulado si cambió; tras terminar el stream no hace nada.
    let flush_stream = move || {
        let Some(Some(text)) = stream_buffer.try_update_value(|b| b.flush(now_ms())) else {
            return;
        };
        streaming.try_update(|s| {
            if s.is_some() {
                *s = Some(text);
            }
        });
    };

    // #392: envía `base` (la conversación con la pregunta al final) con una intención opcional.
    let send_messages = move |next: Vec<ChatMessageDto>, intent: Option<ChatIntentDto>| {
        let atts = attachments.get_untracked();
        messages.set(next.clone());
        preview.set(None);
        error.set(None);
        running.set(true);
        stream_buffer.update_value(|b| {
            b.finish();
        });
        streaming.set(Some(String::new()));
        live.set(Some(LiveRun::chat(now_ms())));
        let repo = git_repo.get_untracked();
        let (fut, c) = stream(
            Chat {
                intent,
                repo: Some(repo),
                messages: next.clone(),
                attachments: atts.clone(),
            },
            move |chunk| {
                match stream_buffer.try_update_value(|b| b.push(&chunk, now_ms())) {
                    Some(FlushPlan::Now) => flush_stream(),
                    Some(FlushPlan::After(ms)) => {
                        set_timeout(flush_stream, Duration::from_millis(ms));
                    }
                    Some(FlushPlan::Wait) | None => {}
                }
                if live.try_with_untracked(|r| {
                    r.as_ref().is_some_and(|r| r.phase == LivePhase::Waiting)
                }) == Some(true)
                {
                    live.try_update(|r| {
                        if let Some(r) = r {
                            r.writing();
                        }
                    });
                }
            },
        );
        cancel.set_value(Some(c));
        let origin = chat_origin();
        spawn(async move {
            let result = fut.await;
            if running.try_set(false).is_some() {
                let answer = result.map(|reply| ChatMessageDto {
                    findings: reply.findings,
                    role: ChatRole::Assistant,
                    content: reply.text,
                    model: Some(reply.model).filter(|m| !m.is_empty()),
                    steps: Vec::new(),
                });
                finish_without_panel(store, origin, next, atts, answer).await;
                return;
            }
            live.try_set(None);
            cancel.set_value(None);
            match result {
                Ok(reply) => {
                    let partial = stream_buffer
                        .try_update_value(StreamThrottle::finish)
                        .unwrap_or_default();
                    streaming.set(None);
                    let text = if reply.text.trim().is_empty() {
                        partial
                    } else {
                        reply.text
                    };
                    let mut all = next.clone();
                    all.push(ChatMessageDto {
                        findings: reply.findings,
                        role: ChatRole::Assistant,
                        content: text,
                        // #222: el modelo que respondió (el concreto si se pidió un router)
                        model: Some(reply.model).filter(|m| !m.is_empty()),
                        steps: Vec::new(),
                    });
                    messages.set(all.clone());
                    persist.try_run((all, atts));
                }
                Err(e) => {
                    streaming.set(None);
                    if e.code == "ai.not-configured" {
                        store.set_ai_wizard(true);
                    }
                    if e.code == "ai.cancelled" {
                        store.toast(ToastKind::Info, t("assistant.response_cancelled"), None);
                    } else {
                        error.set(Some(e.message));
                    }
                }
            }
        });
    };

    let send = move || {
        if running.get_untracked() {
            return;
        }
        let content = draft.get_untracked().trim().to_string();
        if content.is_empty() {
            return;
        }
        let mut next = messages.get_untracked();
        next.push(ChatMessageDto {
            findings: Vec::new(),
            role: ChatRole::User,
            content,
            model: None,
            steps: Vec::new(),
        });
        draft.set(String::new());
        send_messages(next, None);
    };

    // #392: «Explicar con IA» desde el detalle del commit: abre el asistente, adjunta el commit
    // y envía sola una petición legible (no el prompt interno). Se puede seguir preguntando.
    Effect::new(move |_| {
        let pending = store.assistant_explain(&git_repo.get());
        let Some(hash) = pending.get() else {
            return;
        };
        if running.get_untracked() || agent_running.get_untracked() {
            return;
        }
        pending.set(None);
        let short: String = hash.chars().take(7).collect();
        attachments.update(|list| {
            let a = ChatAttachmentDto {
                kind: ChatAttachmentKind::Commit,
                reference: Some(hash.clone()),
            };
            if !list.iter().any(|x| same_attachment(x, &a)) {
                list.push(a);
            }
        });
        mode.set(ComposerMode::Context);
        let mut next = messages.get_untracked();
        next.push(ChatMessageDto {
            findings: Vec::new(),
            role: ChatRole::User,
            content: tf("assistant.explain_commit_request", &[("hash", short)]),
            model: None,
            steps: Vec::new(),
        });
        send_messages(next, Some(ChatIntentDto::ExplainCommit { hash }));
    });

    let run_agent = move |mode: AgentModeDto| {
        if running.get_untracked() || agent_running.get_untracked() {
            return;
        }
        let task = draft.get_untracked().trim().to_string();
        if task.is_empty() {
            store.toast(ToastKind::Info, t("assistant.agent_empty_task"), None);
            return;
        }
        let repo = git_repo.get_untracked();
        let mut next = messages.get_untracked();
        next.push(ChatMessageDto {
            findings: Vec::new(),
            role: ChatRole::User,
            content: task.clone(),
            model: None,
            steps: Vec::new(),
        });
        let atts = attachments.get_untracked();
        messages.set(next.clone());
        draft.set(String::new());
        preview.set(None);
        error.set(None);
        agent_running.set(true);
        live.set(Some(LiveRun::agent(now_ms())));
        let (fut, c) = stream(
            AgentRun {
                repo,
                task,
                mode,
                max_steps: 8,
                budget_bytes: 24_000,
            },
            move |chunk| {
                if let Some(progress) = parse_progress(&chunk) {
                    live.try_update(|r| {
                        if let Some(r) = r {
                            r.apply(progress);
                        }
                    });
                }
            },
        );
        cancel.set_value(Some(c));
        let origin = chat_origin();
        spawn(async move {
            let result = fut.await;
            if live.try_set(None).is_some() {
                let answer = result.map(|result| ChatMessageDto {
                    findings: Vec::new(),
                    role: ChatRole::Assistant,
                    content: result.answer,
                    model: None,
                    steps: result.steps,
                });
                finish_without_panel(store, origin, next, atts, answer).await;
                return;
            }
            cancel.set_value(None);
            match result {
                Ok(result) => {
                    if let Some(plan) = result.plan_markdown.clone() {
                        last_plan.set(Some(plan));
                    }
                    let mut all = next;
                    all.push(ChatMessageDto {
                        findings: Vec::new(),
                        role: ChatRole::Assistant,
                        content: result.answer,
                        model: None,
                        steps: result.steps,
                    });
                    messages.set(all.clone());
                    persist.try_run((all, atts));
                }
                Err(e) => {
                    if e.code == "ai.not-configured" {
                        store.set_ai_wizard(true);
                    }
                    if e.code == "agent.cancelled" || e.code == "ai.cancelled" {
                        store.toast(ToastKind::Info, t("assistant.agent_cancelled"), None);
                    } else {
                        error.set(Some(e.message));
                    }
                }
            }
            agent_running.try_set(false);
        });
    };

    let plan_repo = repo_label.clone();
    let download_plan = StoredValue::new(move || {
        let Some(plan) = last_plan.get_untracked() else {
            return;
        };
        let stamp = js_sys::Date::new_0()
            .to_iso_string()
            .as_string()
            .unwrap_or_else(|| "plan".into())
            .replace([':', '.', 'T', 'Z'], "-");
        let slug = plan_repo
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .trim_matches('-')
            .to_string();
        let name = format!("plan-{slug}-{stamp}");
        spawn(async move {
            match call(SaveMarkdown {
                suggested_name: name,
                content: plan,
            })
            .await
            {
                Ok(Some(path)) => {
                    store.toast(ToastKind::Success, t("assistant.agent_saved"), Some(path))
                }
                Ok(None) => {}
                Err(e) => store.report(&e, &t("assistant.agent_save_failed")),
            }
        });
    });

    let cancel_run = move || {
        cancel.with_value(|c| {
            if let Some(c) = c {
                c.cancel();
            }
        });
    };

    // Cada pestaña conserva su propio borrador, adjuntos, modo y plan.
    let activate = move |id: Option<String>,
                         title: Option<String>,
                         msgs: Vec<ChatMessageDto>,
                         atts: Vec<ChatAttachmentDto>| {
        let previous = conversation_id.get_untracked();
        drafts.update_value(|items| {
            items.insert(
                previous,
                (
                    draft.get_untracked(),
                    mode.get_untracked(),
                    last_plan.get_untracked(),
                    attachments.get_untracked(),
                ),
            );
        });
        let (text, selected, plan, context) = drafts
            .try_update_value(|items| items.remove(&id))
            .flatten()
            .unwrap_or_else(|| (String::new(), ComposerMode::default(), None, atts));
        messages.set(msgs);
        attachments.set(context);
        draft.set(text);
        mode.set(selected);
        last_plan.set(plan);
        streaming.set(None);
        error.set(None);
        conversation_id.set(id);
        conversation_title.set(title);
        preview.set(None);
        attach_open.set(false);
        history_open.set(false);
    };
    let reset = move || {
        if conversation_id.get_untracked().is_some() {
            activate(None, None, Vec::new(), Vec::new());
        }
        history_open.set(false);
    };
    let load_conversation = Callback::new(move |id: String| {
        if conversation_id.get_untracked().as_ref() == Some(&id) {
            history_open.set(false);
            return;
        }
        switching.set(true);
        let repo = repo_sv.get_value();
        spawn(async move {
            let result = call(ChatHistoryGet { repo, id }).await;
            if switching.try_set(false).is_some() {
                return;
            }
            match result {
                Ok(Some(c)) => activate(Some(c.id), Some(c.title), c.messages, c.attachments),
                Ok(None) => {
                    store.toast(ToastKind::Error, t("assistant.conversation_missing"), None)
                }
                Err(e) => store.report(&e, &t("assistant.conversation_load_failed")),
            }
        });
    });
    let close_tab = Callback::new(move |id: String| {
        let active = conversation_id.get_untracked().as_ref() == Some(&id);
        tabs.update(|items| items.retain(|tab| tab.0 != id));
        if active {
            reset();
            if let Some(next) = tabs.with_untracked(|items| items.last().map(|tab| tab.0.clone())) {
                load_conversation.run(next);
            }
        }
    });

    // F-42.5: la conversación abierta se recuerda (y se recupera al relanzar Arka).
    let saved_conversation = store.assistant_conversation(&repo_sv.get_value());
    let late_reply = store.assistant_late_reply(&repo_sv.get_value());
    // Lo que llegó sin panel ya está en la conversación que se restaura aquí debajo.
    late_reply.set(None);
    if let Some(id) = saved_conversation.get_untracked() {
        switching.set(true);
        let repo = repo_sv.get_value();
        spawn(async move {
            let restored = call(ChatHistoryGet { repo, id }).await;
            switching.try_set(false);
            match restored {
                Ok(Some(c)) if messages.try_with_untracked(Vec::is_empty) == Some(true) => {
                    messages.try_set(c.messages);
                    attachments.try_set(c.attachments);
                    conversation_id.try_set(Some(c.id));
                    conversation_title.try_set(Some(c.title));
                }
                // Borrada mientras tanto: se olvida sin avisar.
                Ok(None) => {
                    saved_conversation.try_set(None);
                }
                _ => {}
            }
        });
    }
    // F-12.10: la respuesta llegó cuando el panel ya se había vuelto a montar: se recarga la
    // conversación si es la abierta (o no hay ninguna empezada). Si no, queda en el historial.
    Effect::new(move |_| {
        let Some(id) = late_reply.get() else {
            return;
        };
        if busy() {
            return;
        }
        late_reply.set(None);
        refresh_history.run(());
        let empty = messages.with_untracked(Vec::is_empty);
        if !shows_late_reply(conversation_id.get_untracked().as_deref(), empty, &id) {
            return;
        }
        switching.set(true);
        let repo = repo_sv.get_value();
        spawn(async move {
            let updated = call(ChatHistoryGet { repo, id }).await;
            if switching.try_set(false).is_some() {
                return;
            }
            if let Ok(Some(c)) = updated {
                messages.set(c.messages);
                attachments.set(c.attachments);
                conversation_id.set(Some(c.id));
                conversation_title.set(Some(c.title));
            }
        });
    });
    Effect::new(move |first: Option<()>| {
        let id = conversation_id.get();
        if first.is_some() && saved_conversation.get_untracked() != id {
            saved_conversation.set(id);
        }
    });

    // Regla 6 (#412): borrar una conversación se confirma antes: `(id, título)`.
    let pending_conversation_delete = RwSignal::new(None::<(String, String)>);
    let delete_conversation = Callback::new(move |id: String| {
        pending_conversation_delete.set(None);
        let repo = repo_sv.get_value();
        switching.set(true);
        spawn(async move {
            let result = call(ChatHistoryDelete {
                repo,
                id: id.clone(),
            })
            .await;
            if switching.try_set(false).is_some() {
                return;
            }
            match result {
                Ok(()) => {
                    close_tab.try_run(id.clone());
                    drafts.update_value(|items| {
                        items.remove(&Some(id));
                    });
                    refresh_history.try_run(());
                }
                Err(e) => store.report(&e, &t("assistant.conversation_delete_failed")),
            }
        });
    });

    let rename_conversation = Callback::new(move |(id, title): (String, String)| {
        let repo = repo_sv.get_value();
        saving.set(true);
        spawn(async move {
            let result = call(ChatHistoryRename {
                repo,
                id: id.clone(),
                title: title.clone(),
            })
            .await;
            saving.try_set(false);
            match result {
                Ok(()) => {
                    renaming.try_set(None);
                    open_menu.try_set(None);
                    if conversation_id.try_with_untracked(|c| c.as_deref() == Some(id.as_str()))
                        == Some(true)
                    {
                        conversation_title.try_set(Some(title));
                    }
                    refresh_history.try_run(());
                }
                Err(e) => store.report(&e, &t("assistant.conversation_rename_failed")),
            }
        });
    });
    let archive_conversation = Callback::new(move |(id, archived): (String, bool)| {
        let repo = repo_sv.get_value();
        saving.set(true);
        spawn(async move {
            let result = call(ChatHistoryArchive {
                repo,
                id: id.clone(),
                archived,
            })
            .await;
            saving.try_set(false);
            open_menu.try_set(None);
            match result {
                Ok(()) => {
                    refresh_history.try_run(());
                }
                Err(e) => store.report(&e, &t("assistant.conversation_archive_failed")),
            }
        });
    });

    let add_attachment = Callback::new(move |a: ChatAttachmentDto| {
        attachments.update(|list| {
            if !list.iter().any(|x| same_attachment(x, &a)) {
                list.push(a);
            }
        });
        attach_open.set(false);
    });
    // F-30: otra vista (Comparar) pide adjuntar su contexto al abrir el asistente.
    // #328: las vistas lo publican con la ruta activa, que puede cambiar sin recrear el panel.
    Effect::new(move |_| {
        let pending_attachment = store.assistant_attachment(&git_repo.get());
        if let Some(attachment) = pending_attachment.get() {
            pending_attachment.set(None);
            add_attachment.run(attachment);
        }
    });

    let on_action = Callback::new(move |action: MessageAction| match action {
        MessageAction::Command(block) => command_block.set(Some(block)),
        MessageAction::Commit(summary, body) => {
            store.set_commit_draft(&git_repo.get_untracked(), CommitDraft { summary, body });
            store.set_view(&repo_sv.get_value(), crate::store::RepoView::Changes);
            store.toast(
                ToastKind::Success,
                t("assistant.commit_prepared"),
                Some(t("assistant.commit_prepared_hint")),
            );
        }
        MessageAction::Pr(title, body) => {
            store.set_pr_draft(&git_repo.get_untracked(), PrDraft { title, body });
            store.set_view(&repo_sv.get_value(), crate::store::RepoView::GitHub);
            store.toast(
                ToastKind::Success,
                t("assistant.pr_prepared"),
                Some(t("assistant.pr_prepared_hint")),
            );
        }
    });

    let open_file = Callback::new(move |path: String| {
        // Cambios vive en el worktree activo; la vista seleccionada, en el repo base (#328).
        store.request_changes_focus(&git_repo.get_untracked(), path, false);
        store.set_view(&repo_sv.get_value(), crate::store::RepoView::Changes);
    });

    let can_send = move || !draft.with(|t| t.trim().is_empty()) && !busy();
    let submit = move || match mode.get_untracked() {
        ComposerMode::Context => send(),
        ComposerMode::Investigate => run_agent(AgentModeDto::Investigate),
        ComposerMode::Plan => run_agent(AgentModeDto::Plan),
    };
    let use_suggestion = move |s: Suggestion| {
        let text = match s {
            Suggestion::Overview => t("assistant.suggest_overview"),
            Suggestion::Changes => t("assistant.suggest_changes"),
            Suggestion::Release => t("assistant.suggest_release"),
            Suggestion::Plan => t("assistant.suggest_plan"),
        };
        draft.set(text);
        mode.set(s.mode());
        if s.attaches_changes() {
            add_attachment.run(ChatAttachmentDto {
                kind: ChatAttachmentKind::Unstaged,
                reference: None,
            });
        }
        if let Some(el) = input_ref.get_untracked() {
            let _ = el.focus();
        }
    };
    let branch_names = move || {
        let mut names = Vec::new();
        branches.data.with(|b| {
            let Some(b) = b else { return };
            for branch in &b.local {
                names.push(branch.short_name.clone());
            }
            for branch in &b.remote {
                names.push(branch.short_name.clone());
            }
        });
        names.sort();
        names.dedup();
        names
    };

    let chips = move || {
        attachments.with(|list| {
            list.iter()
                .map(|a| {
                    let label = attachment_label(a);
                    let remove = a.clone();
                    let icon = attachment_icon(&a.kind);
                    view! {
                        <span class="chip assistant-chip">
                            <Icon name=icon />
                            <span class="ellipsis">{label}</span>
                            <button
                                aria-label=move || t("assistant.remove_context")
                                title=move || t("assistant.remove_context_hint")
                                on:click=move |_| {
                                    attachments
                                        .update(|list| list.retain(|x| !same_attachment(x, &remove)));
                                }
                            >
                                <Icon name="close" />
                            </button>
                        </span>
                    }
                })
                .collect_view()
        })
    };

    // Detalle de lo que se enviará (adjuntos y su tamaño) para el tooltip del medidor.
    let preview_details = move || {
        preview.with(|p| {
            p.as_ref()
                .map(|p| {
                    p.attachments
                        .iter()
                        .map(|a| format!("{}: {} car.", a.label, a.characters))
                        .collect::<Vec<_>>()
                        .join(" · ")
                })
                .unwrap_or_default()
        })
    };

    // #130: uso del contexto para el anillo. Los tokens del historial se estiman localmente;
    // la vista previa ya incluye borrador, adjuntos manuales y la memoria automática.
    let context_usage = Memo::new(move |_| {
        let history = messages.with(|list| {
            list.iter()
                .map(|m| estimate_tokens(&m.content))
                .sum::<u64>()
        });
        let draft = preview.get().map(|p| p.estimated_tokens).unwrap_or(0);
        context_usage(history + draft, context_limit.get())
    });

    // #392: columna derecha con los hallazgos de la última respuesta que los tenga. Sin datos
    // no se abre; se puede cerrar, expandir a todo el ancho y redimensionar (ancho recordado).
    let findings = Memo::new(move |_| messages.with(|l| latest_findings(l)));
    let has_findings = move || findings.with(|f| !f.is_empty());
    let findings_open = RwSignal::new(true);
    let findings_expanded = RwSignal::new(false);
    let findings_width = RwSignal::new(parse_width(
        local_storage()
            .and_then(|s| s.get_item(FINDINGS_WIDTH_KEY).ok().flatten())
            .as_deref(),
    ));
    let selected_finding = RwSignal::new(None::<usize>);
    // Hallazgos nuevos: la columna se vuelve a abrir.
    Effect::new(move |_| {
        if findings.with(|f| !f.is_empty()) {
            findings_open.set(true);
            selected_finding.set(None);
        }
    });
    let set_findings_width = move |w: f64| {
        let w = clamp_width(w);
        findings_width.set(w);
        if let Some(s) = local_storage() {
            let _ = s.set_item(FINDINGS_WIDTH_KEY, &w.to_string());
        }
    };
    let resize_from = StoredValue::new(None::<(f64, f64)>);
    let findings_view = move || {
        let groups = group_findings(&findings.get());
        let total: usize = groups.iter().map(|(_, l)| l.len()).sum();
        let mut index = 0usize;
        let sections = groups
            .into_iter()
            .map(|(kind, items)| {
                let (icon, class) = kind_style(kind);
                let count = items.len();
                let title = finding_kind_label(kind);
                let rows = items
                    .into_iter()
                    .map(|f| {
                        let i = index;
                        index += 1;
                        let place = location(&f);
                        let detail = f.detail.clone();
                        let file_path = f.file.clone();
                        view! {
                            <li class="finding-item">
                                <button
                                    type="button"
                                    class="finding-title"
                                    aria-expanded=move || (selected_finding.get() == Some(i)).to_string()
                                    on:click=move |_| selected_finding.update(|s| {
                                        *s = if *s == Some(i) { None } else { Some(i) };
                                    })
                                >
                                    <span class="grow">{f.title.clone()}</span>
                                    {place.clone().map(|p| view! { <span class="finding-place mono ellipsis">{p}</span> })}
                                </button>
                                <Show when=move || selected_finding.get() == Some(i)>
                                    <div class="finding-detail">
                                        <p>{detail.clone()}</p>
                                        {place.clone().map(|p| {
                                            let target = file_path.clone().unwrap_or_else(|| p.clone());
                                            let aria = tf("assistant.open_file_aria", &[("path", p.clone())]);
                                            view! {
                                                <button
                                                    type="button"
                                                    class="btn ghost sm finding-open"
                                                    aria-label=aria
                                                    title=move || t("assistant.open_file_hint")
                                                    on:click=move |_| open_file.run(target.clone())
                                                >
                                                    <Icon name="file" /> " " <span class="mono">{p}</span>
                                                </button>
                                            }
                                        })}
                                    </div>
                                </Show>
                            </li>
                        }
                    })
                    .collect_view();
                view! {
                    <section class=format!("finding-group {class}")>
                        <h4 class="finding-group-head">
                            <span class="finding-icon" aria-hidden="true"><Icon name=icon /></span>
                            <span class="grow">{title}</span>
                            <span class="finding-count" aria-label=move || tf("assistant.findings_count", &[("n", count.to_string())])>{count}</span>
                        </h4>
                        <ul class="finding-list">{rows}</ul>
                    </section>
                }
            })
            .collect_view();
        view! {
            <header class="assistant-findings-head">
                <strong class="grow">{move || t("assistant.findings_title")}</strong>
                <span class="finding-count">{total}</span>
                <button
                    type="button"
                    class="icon-btn"
                    aria-pressed=move || findings_expanded.get().to_string()
                    aria-label=move || if findings_expanded.get() { t("assistant.findings_restore") } else { t("assistant.findings_expand") }
                    title=move || if findings_expanded.get() { t("assistant.findings_restore") } else { t("assistant.findings_expand") }
                    on:click=move |_| findings_expanded.update(|e| *e = !*e)
                >
                    {move || if findings_expanded.get() {
                        view! { <Icon name="fullscreen-exit" /> }.into_any()
                    } else {
                        view! { <Icon name="fullscreen" /> }.into_any()
                    }}
                </button>
                <button
                    type="button"
                    class="icon-btn"
                    aria-label=move || t("assistant.findings_close")
                    title=move || t("assistant.findings_close")
                    on:click=move |_| {
                        findings_open.set(false);
                        findings_expanded.set(false);
                    }
                >
                    <Icon name="close" />
                </button>
            </header>
            <div class="assistant-findings-body">{sections}</div>
        }
    };

    let history_items = move || {
        let list = history.get();
        if list.is_empty() {
            return view! {
                <div class="assistant-history-empty">{move || t("assistant.no_conversations")}</div>
            }
            .into_any();
        }
        list.into_iter()
            .map(|c| {
                let load_id = c.id.clone();
                let delete_target = (c.id.clone(), c.title.clone());
                view! {
                    <div class="assistant-history-item">
                        <button class="assistant-history-load" disabled=busy on:click=move |_| load_conversation.run(load_id.clone())>
                            <span class="grow ellipsis">{c.title.clone()}</span>
                            <span class="muted">{format_date(&c.updated_at)}</span>
                            <span class="badge">{c.message_count}</span>
                        </button>
                        <button
                            class="btn ghost sm"
                            aria-label=move || tf("assistant.delete_conversation_aria", &[("name", c.title.clone())])
                            title=move || t("assistant.delete_conversation_hint")
                            disabled=busy on:click=move |_| pending_conversation_delete.set(Some(delete_target.clone()))
                        >
                            <Icon name="trash" />
                        </button>
                    </div>
                }
            })
            .collect_view()
            .into_any()
    };

    // #392: fila de conversación de la columna izquierda (ventana aparte), con menú «…».
    let conversation_row = move |c: ChatConversationSummaryDto| -> AnyView {
        let id = StoredValue::new(c.id.clone());
        let title = StoredValue::new(c.title.clone());
        let date = StoredValue::new(format_date(&c.updated_at));
        let archived = c.archived;
        let active = conversation_id.with(|cur| cur.as_ref() == Some(&c.id));
        let menu_label = StoredValue::new(tf(
            "assistant.conversation_menu",
            &[("title", c.title.clone())],
        ));
        let archived_label = StoredValue::new(if archived {
            t("assistant.unarchive")
        } else {
            t("assistant.archive")
        });
        let delete_target = StoredValue::new((c.id.clone(), c.title.clone()));
        let archive_pressed = !archived;
        view! {
            <div
                class="assistant-history-item"
                class:active=active
                class:archived=archived
            >
                <button
                    class="assistant-history-load"
                    disabled=busy
                    title=move || title.get_value()
                    on:click=move |_| {
                        open_menu.set(None);
                        drawer.set(false);
                        load_conversation.run(id.get_value());
                    }
                >
                    <span class="grow ellipsis">{move || title.get_value()}</span>
                    <span class="muted">{move || date.get_value()}</span>
                </button>
                <button
                    type="button"
                    class="icon-btn assistant-item-menu-btn"
                    aria-label=move || menu_label.get_value()
                    aria-haspopup="menu"
                    aria-expanded=move || open_menu.with(|m| m.as_deref() == Some(id.get_value().as_str())).to_string()
                    disabled=busy
                    on:click=move |_| {
                        let row_id = id.get_value();
                        open_menu.update(|m| {
                            *m = if m.as_deref() == Some(row_id.as_str()) {
                                None
                            } else {
                                Some(row_id)
                            };
                        });
                    }
                >
                    <Icon name="more" />
                </button>
                <Show when=move || open_menu.with(|m| m.as_deref() == Some(id.get_value().as_str()))>
                    <div class="assistant-item-menu" role="menu">
                        <button
                            type="button"
                            role="menuitem"
                            on:click=move |_| {
                                let name = title.get_value();
                                renaming.set(Some((id.get_value(), name.clone())));
                                rename_draft.set(name);
                                open_menu.set(None);
                            }
                        >
                            <Icon name="pencil" /> {move || t("assistant.rename")}
                        </button>
                        <button
                            type="button"
                            role="menuitem"
                            on:click=move |_| {
                                archive_conversation.run((id.get_value(), archive_pressed));
                            }
                        >
                            <Icon name="folder" /> {move || archived_label.get_value()}
                        </button>
                        <button
                            type="button"
                            role="menuitem"
                            class="danger"
                            on:click=move |_| {
                                open_menu.set(None);
                                pending_conversation_delete.set(Some(delete_target.get_value()));
                            }
                        >
                            <Icon name="trash" /> {move || t("common.remove")}
                        </button>
                    </div>
                </Show>
                <Show when=move || renaming.with(|r| r.as_ref().is_some_and(|(rid, _)| *rid == id.get_value()))>
                    <div class="assistant-rename-form">
                        <input
                            class="input assistant-rename-input"
                            aria-label=move || t("assistant.rename_conversation")
                            prop:value=move || rename_draft.get()
                            on:input=move |e| rename_draft.set(event_target_value(&e))
                            on:keydown=move |e| match e.key().as_str() {
                                "Enter" => {
                                    e.prevent_default();
                                    let value = rename_draft.get_untracked();
                                    rename_conversation.run((id.get_value(), value));
                                }
                                "Escape" => {
                                    e.prevent_default();
                                    renaming.set(None);
                                }
                                _ => {}
                            }
                        />
                        <button
                            type="button"
                            class="btn ai sm"
                            disabled=busy
                            on:click=move |_| {
                                let value = rename_draft.get_untracked();
                                rename_conversation.run((id.get_value(), value));
                            }
                        >
                            {move || t("common.save")}
                        </button>
                        <button
                            type="button"
                            class="btn ghost sm"
                            on:click=move |_| renaming.set(None)
                        >
                            {move || t("common.cancel")}
                        </button>
                    </div>
                </Show>
            </div>
        }
        .into_any()
    };

    view! {
        <aside
            class=move || if open.get() { "assistant-panel open" } else { "assistant-panel closed" }
            aria-label=move || t("assistant.title")
            on:keydown=move |e: web_sys::KeyboardEvent| {
                if e.key() == "Escape" && drawer.get_untracked() && !e.default_prevented() {
                    e.prevent_default();
                    e.stop_propagation();
                    drawer.set(false);
                    if let Some(button) = history_button.get() {
                        let _ = button.focus();
                    }
                }
            }
        >
            <header class="assistant-head">
                <Show when=move || window_mode>
                    <button
                        type="button" node_ref=history_button class="icon-btn assistant-history-toggle"
                        aria-expanded=move || sidebar_visible().to_string()
                        aria-label=move || t("assistant.history_aria")
                        title=move || t("assistant.history_aria")
                        on:click=move |_| {
                            let state = if compact.get_untracked() { drawer } else { pinned };
                            state.update(|visible| *visible = !*visible);
                        }
                    >
                        <Icon name="panel-left" />
                    </button>
                </Show>
                <Show when=move || !window_mode fallback=|| ()>
                    <button
                        class="icon-btn assistant-history-toggle" aria-expanded=move || history_open.get().to_string()
                        aria-label=move || t("assistant.history_aria")
                        title=move || t("assistant.history_aria")
                        on:click=move |_| history_open.update(|o| *o = !*o)
                    >
                        <Icon name="list" />
                    </button>
                </Show>
                <span class="assistant-mark"><Icon name="branch" /></span>
                <div class="grow">
                    <div class="assistant-head-title">{move || t("assistant.panel_title")}</div>
                    <div class="assistant-head-sub ellipsis">{repo_label.clone()}</div>
                </div>
                <Show when=move || has_findings() && !findings_open.get()>
                    <button
                        type="button"
                        class="btn ghost sm assistant-findings-reopen"
                        title=move || tf("assistant.findings_show", &[("n", findings.with(Vec::len).to_string())])
                        on:click=move |_| findings_open.set(true)
                    >
                        <Icon name="list" /> " "
                        {move || tf("assistant.findings_show", &[("n", findings.with(Vec::len).to_string())])}
                    </button>
                </Show>
                <button
                    class="icon-btn"
                    aria-label=move || t("assistant.prompt_library")
                    title=move || t("assistant.prompt_library")
                    on:click=move |_| prompts_open.set(true)
                >
                    <Icon name="note" />
                </button>
                {on_detach
                    .map(|detach| {
                        view! {
                            <button
                                class="icon-btn assistant-detach"
                                aria-label=move || t("assistant.detach")
                                title=move || t("assistant.detach")
                                on:click=move |_| detach.run(())
                            >
                                <Icon name="external" />
                            </button>
                        }
                    })}
                <Show when=move || window_mode fallback=|| ()>
                    <button
                        type="button"
                        class="icon-btn assistant-fullscreen"
                        aria-pressed=move || fullscreen.get().to_string()
                        aria-label=move || if fullscreen.get() { t("assistant.exit_fullscreen") } else { t("assistant.fullscreen") }
                        title=move || if fullscreen.get() { t("assistant.exit_fullscreen") } else { t("assistant.fullscreen") }
                        on:click=move |_| {
                            let next = !fullscreen.get_untracked();
                            let repo = repo_sv.get_value();
                            fullscreen.set(next);
                            spawn(async move {
                                if let Err(e) = call(AssistantWindowFullscreen { repo, fullscreen: next }).await {
                                    fullscreen.try_set(!next);
                                    store.report(&e, &t("assistant.fullscreen_failed"));
                                }
                            });
                        }
                    >
                        {move || if fullscreen.get() {
                            view! { <Icon name="fullscreen-exit" /> }.into_any()
                        } else {
                            view! { <Icon name="fullscreen" /> }.into_any()
                        }}
                    </button>
                </Show>
                <button class="icon-btn" aria-label=move || t("assistant.close") title=move || t("assistant.close_hint") on:click=move |_| on_close.run(())>
                    <Icon name="close" />
                </button>
            </header>

            <div class="assistant-workspace">
            <Show when=move || window_mode fallback=|| ()>
                <Show when=move || drawer.get()>
                    <div class="assistant-scrim" aria-hidden="true" on:click=move |_| drawer.set(false)></div>
                </Show>
                <aside class="assistant-sidebar" class:collapsed=move || !sidebar_visible()
                    inert=move || (!sidebar_visible()).then_some("") role="navigation" aria-label=move || t("assistant.conversations")>
                    <div class="assistant-sidebar-head">
                        <button
                            type="button"
                            class="btn ghost sm assistant-sidebar-new"
                            disabled=busy
                            on:click=move |_| {
                                show_archived.set(false);
                                open_menu.set(None);
                                drawer.set(false);
                                reset();
                            }
                        >
                            <Icon name="pencil" /> " " {move || t("assistant.new_conversation")}
                        </button>
                    </div>
                    <div class="assistant-sidebar-list">
                        {move || {
                            let list = history.get();
                            if show_archived.get() {
                                let items = archived_conversations(&list);
                                if items.is_empty() {
                                    return view! {
                                        <div class="assistant-history-empty">{move || t("assistant.no_archived")}</div>
                                    }
                                    .into_any();
                                }
                                return view! {
                                    <div class="assistant-group">
                                        <div class="assistant-group-head">{move || t("assistant.archived")}</div>
                                        {items.into_iter().map(conversation_row).collect_view()}
                                    </div>
                                }
                                .into_any();
                            }
                            let groups = group_conversations(&list, today_ymd());
                            if groups.is_empty() {
                                return view! {
                                    <div class="assistant-history-empty">{move || t("assistant.no_conversations")}</div>
                                }
                                .into_any();
                            }
                            view! {
                                {groups
                                    .into_iter()
                                    .map(|(group, items)| {
                                        view! {
                                            <div class="assistant-group" data-group=group.label_key()>
                                                <div class="assistant-group-head">{group_label(group)}</div>
                                                {items.into_iter().map(conversation_row).collect_view()}
                                            </div>
                                        }
                                    })
                                    .collect_view()}
                            }
                            .into_any()
                        }}
                    </div>
                    <button
                        type="button"
                        class="assistant-archived-toggle"
                        aria-pressed=move || show_archived.get().to_string()
                        on:click=move |_| {
                            show_archived.update(|v| *v = !*v);
                            open_menu.set(None);
                        }
                    >
                        <Icon name="folder" />
                        <span class="grow">{move || tf("assistant.archived_with_count", &[("n", archived_count(&history.get()).to_string())])}</span>
                    </button>
                </aside>
            </Show>
            <Show when=move || history_open.get() && !window_mode fallback=|| ()>
                <div class="assistant-history" role="navigation" aria-label=move || t("assistant.saved")>
                    <div class="assistant-history-head">
                        <strong>{move || t("assistant.history")}</strong>
                        <button class="btn ghost sm" disabled=busy on:click=move |_| reset()>
                            <Icon name="plus" /> " " {move || t("assistant.new")}
                        </button>
                    </div>
                    <div class="assistant-history-list">{history_items}</div>
                </div>
            </Show>

            <div class="assistant-content" inert=move || drawer.get().then_some("")>
                <nav class="assistant-tabs" aria-label=move || t("app.tabs")>
                    {move || tabs.get().into_iter().map(|(id, title)| {
                        let select = id.clone();
                        let close = id.clone();
                        view! {
                            <div class="assistant-tab" class:active=move || conversation_id.with(|current| current.as_ref() == Some(&id))>
                                <button class="ellipsis" disabled=busy title=title.clone() on:click=move |_| load_conversation.run(select.clone())>{title.clone()}</button>
                                <button class="icon-btn" disabled=busy aria-label=move || t("app.close_tab") on:click=move |_| close_tab.run(close.clone())><Icon name="close" /></button>
                            </div>
                        }
                    }).collect_view()}
                    <button class="icon-btn assistant-new" disabled=busy
                        aria-label=move || t("assistant.new_conversation") title=move || t("assistant.new_conversation")
                        on:click=move |_| reset()><Icon name="plus" />
                        <Show when=move || conversation_id.get().is_none()>{move || t("assistant.new")}</Show>
                    </button>
                </nav>
            <div
                class="assistant-body"
                class:findings-expanded=move || findings_expanded.get() && has_findings() && findings_open.get()
                style=move || format!("--findings-w: {}px", findings_width.get())
            >
            <div class="assistant-main">
            <div class="assistant-thread" node_ref=scroller aria-live="polite">
                <Show when=move || messages.with(Vec::is_empty) && streaming.get().is_none() fallback=|| ()>
                    <div class="assistant-empty">
                        <div class="assistant-empty-mark" aria-hidden="true"><Icon name="terminal" /></div>
                        <h3 class="assistant-empty-title">{move || t("assistant.ask")}</h3>
                        <p class="assistant-empty-hint">{move || t("assistant.ask_hint")}</p>
                        {move || {
                            (ai_ready.get() == Some(false))
                                .then(|| {
                                    view! {
                                        <button class="btn ai" on:click=move |_| store.set_ai_wizard(true)>
                                            <Icon name="sparkle" /> " " {move || t("assistant.configure_ai")}
                                        </button>
                                    }
                                })
                        }}
                        <div class="assistant-suggestions" role="group" aria-label=move || t("assistant.suggestions")>
                            {Suggestion::ALL
                                .into_iter()
                                .map(|sug| {
                                    let text = move || match sug {
                                        Suggestion::Overview => t("assistant.suggest_overview"),
                                        Suggestion::Changes => t("assistant.suggest_changes"),
                                        Suggestion::Release => t("assistant.suggest_release"),
                                        Suggestion::Plan => t("assistant.suggest_plan"),
                                    };
                                    let mode_class = format!("assistant-suggestion-mode {}", sug.mode().class());
                                    view! {
                                        <button
                                            type="button"
                                            class="assistant-suggestion"
                                            on:click=move |_| use_suggestion(sug)
                                        >
                                            <span class="assistant-suggestion-icon" aria-hidden="true">
                                                <Icon name=sug.icon() />
                                            </span>
                                            <span class="assistant-suggestion-text">{text}</span>
                                            <span class=mode_class>{move || mode_label(sug.mode())}</span>
                                        </button>
                                    }
                                })
                                .collect_view()}
                        </div>
                    </div>
                </Show>
                {move || {
                    let list = messages.get();
                    let mut spent = 0u64;
                    list.iter()
                        .cloned()
                        .enumerate()
                        .map(|(i, m)| {
                            let own = estimate_tokens(&m.content);
                            let tokens = (m.role == ChatRole::Assistant).then_some((spent, own));
                            spent += own;
                            let assistant = m.role == ChatRole::Assistant;
                            // #392: rebobinar a esta respuesta y rehacerla (con la misma pregunta).
                            let rewind = assistant.then(|| Callback::new(move |()| {
                                if busy() {
                                    return;
                                }
                                messages.update(|l| *l = rewind_to(l, i));
                            }));
                            let regenerate = assistant.then(|| Callback::new(move |()| {
                                if busy() {
                                    return;
                                }
                                if let Some(base) = messages.with_untracked(|l| regenerate_from(l, i)) {
                                    send_messages(base, None);
                                }
                            }));
                            view! {
                                <Bubble
                                    role=m.role
                                    content=m.content
                                    model=m.model
                                    steps=m.steps
                                    on_action=on_action
                                    on_open_file=open_file
                                    me=me.get()
                                    on_rewind=rewind
                                    on_regenerate=regenerate
                                    tokens=tokens
                                />
                            }
                        })
                        .collect_view()
                }}
                // #335: la burbuja se crea una vez y recibe el texto por señal.
                <Show when=move || stream_text.with(|text| !text.is_empty()) fallback=|| ()>
                    <Bubble role=ChatRole::Assistant content=stream_text streaming=true on_action=on_action />
                </Show>
                <LiveIndicator run=live now=now on_stop=move |()| cancel_run() />
                {move || {
                    error
                        .get()
                        .map(|e| view! { <Callout kind="danger">{e}</Callout> })
                }}
            </div>

            <div class="assistant-composer">
                <Show when=move || attach_open.get() fallback=|| ()>
                    <div class="assistant-attach" role="dialog" aria-label=move || t("assistant.attach_context")>
                        <div class="assistant-attach-row">
                            <button class="btn sm" on:click=move |_| {
                                add_attachment.run(ChatAttachmentDto {
                                    kind: ChatAttachmentKind::Staged,
                                    reference: None,
                                })
                            }>{move || t("assistant.staged")}</button>
                            <button class="btn sm" on:click=move |_| {
                                add_attachment.run(ChatAttachmentDto {
                                    kind: ChatAttachmentKind::Unstaged,
                                    reference: None,
                                })
                            }>{move || t("changes.unstaged")}</button>
                            <button class="btn sm" on:click=move |_| {
                                add_attachment.run(ChatAttachmentDto {
                                    kind: ChatAttachmentKind::Conflicts,
                                    reference: None,
                                })
                            }>{move || t("assistant.conflicts")}</button>
                            <button class="btn sm" on:click=move |_| {
                                add_attachment.run(ChatAttachmentDto {
                                    kind: ChatAttachmentKind::PullRequest,
                                    reference: None,
                                })
                            }>{move || t("assistant.current_pr")}</button>
                        </div>
                        <div class="assistant-attach-form">
                            <label>{move || t("assistant.commit_label")}</label>
                            <input
                                class="input mono"
                                aria-label=move || t("assistant.commit_to_attach")
                                placeholder=move || t("assistant.commit_placeholder")
                                prop:value=move || commit_ref.get()
                                on:input=move |e| commit_ref.set(event_target_value(&e))
                            />
                            <button class="btn sm" on:click=move |_| {
                                let reference = commit_ref.get_untracked().trim().to_string();
                                add_attachment.run(ChatAttachmentDto {
                                    kind: ChatAttachmentKind::Commit,
                                    reference: Some(if reference.is_empty() { "HEAD".into() } else { reference }),
                                })
                            }>{move || t("common.add")}</button>
                        </div>
                        <div class="assistant-attach-form">
                            <label>{move || t("assistant.file_label")}</label>
                            <input
                                class="input mono"
                                aria-label=move || t("assistant.file_to_attach")
                                placeholder="src/main.rs"
                                prop:value=move || file_ref.get()
                                on:input=move |e| file_ref.set(event_target_value(&e))
                            />
                            <button
                                class="btn sm"
                                disabled=move || file_ref.with(|f| f.trim().is_empty())
                                on:click=move |_| {
                                    add_attachment.run(ChatAttachmentDto {
                                        kind: ChatAttachmentKind::File,
                                        reference: Some(file_ref.get_untracked().trim().to_string()),
                                    })
                                }
                            >{move || t("common.add")}</button>
                        </div>
                        <div class="assistant-attach-form">
                            <label>{move || t("assistant.branch_label")}</label>
                            <select
                                class="select"
                                aria-label=move || t("assistant.branch_base")
                                prop:value=move || branch_base.get()
                                on:change=move |e| branch_base.set(event_target_value(&e))
                            >
                                {move || branch_names().into_iter().map(|n| view! { <option value=n.clone()>{n.clone()}</option> }).collect_view()}
                            </select>
                            <span class="muted">{move || t("assistant.vs")}</span>
                            <select
                                class="select"
                                aria-label=move || t("assistant.branch_compare")
                                prop:value=move || branch_head.get()
                                on:change=move |e| branch_head.set(event_target_value(&e))
                            >
                                {move || branch_names().into_iter().map(|n| view! { <option value=n.clone()>{n.clone()}</option> }).collect_view()}
                            </select>
                            <button
                                class="btn sm"
                                disabled=move || branch_head.with(|h| h.trim().is_empty()) || branch_base.with(|b| b.trim().is_empty())
                                on:click=move |_| {
                                    add_attachment.run(ChatAttachmentDto {
                                        kind: ChatAttachmentKind::Branch,
                                        reference: Some(format!(
                                            "{}...{}",
                                            branch_base.get_untracked(),
                                            branch_head.get_untracked()
                                        )),
                                    })
                                }
                            >{move || t("common.add")}</button>
                        </div>
                        <div class="assistant-attach-form">
                            <label>"PR"</label>
                            <input
                                class="input mono"
                                aria-label=move || t("assistant.pr_number")
                                placeholder=move || t("assistant.pr_number_placeholder")
                                prop:value=move || pr_ref.get()
                                on:input=move |e| pr_ref.set(event_target_value(&e))
                            />
                            <button class="btn sm" on:click=move |_| {
                                let reference = pr_ref.get_untracked().trim().to_string();
                                add_attachment.run(ChatAttachmentDto {
                                    kind: ChatAttachmentKind::PullRequest,
                                    reference: (!reference.is_empty()).then_some(reference),
                                })
                            }>{move || t("common.add")}</button>
                        </div>
                    </div>
                </Show>
                <div
                    class="assistant-modes"
                    role="radiogroup"
                    aria-label=move || t("assistant.mode_label")
                >
                    {ComposerMode::ALL
                        .into_iter()
                        .map(|m| {
                            view! {
                                <button
                                    type="button"
                                    role="radio"
                                    class=move || {
                                        format!(
                                            "assistant-mode {}{}",
                                            m.class(),
                                            if mode.get() == m { " active" } else { "" },
                                        )
                                    }
                                    aria-checked=move || (mode.get() == m).to_string()
                                    tabindex=move || if mode.get() == m { "0" } else { "-1" }
                                    aria-label=move || mode_label(m)
                                    title=move || mode_hint(m)
                                    on:click=move |_| mode.set(m)
                                    on:keydown=move |e| {
                                        let forward = match e.key().as_str() {
                                            "ArrowRight" | "ArrowDown" => true,
                                            "ArrowLeft" | "ArrowUp" => false,
                                            _ => return,
                                        };
                                        e.prevent_default();
                                        let next = m.cycle(forward);
                                        mode.set(next);
                                        let target = e
                                            .current_target()
                                            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                                            .and_then(|el| el.parent_element())
                                            .and_then(|group| {
                                                group.query_selector(&format!(".assistant-mode.{}", next.class())).ok().flatten()
                                            })
                                            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok());
                                        if let Some(el) = target {
                                            let _ = el.focus();
                                        }
                                    }
                                >
                                    <Icon name=m.icon() />
                                    <span aria-hidden="true">{move || mode_label(m)}</span>
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
                <div class="assistant-box">
                    {sparks.layer()}
                    <div class="assistant-chips">{chips}</div>
                    <textarea
                        class="textarea assistant-input" disabled=move || switching.get()
                        node_ref=input_ref
                        aria-label=move || t("assistant.message_label")
                        aria-describedby="assistant-mode-hint"
                        placeholder=move || match mode.get() {
                            ComposerMode::Context => t("assistant.message_placeholder"),
                            ComposerMode::Investigate => t("assistant.placeholder_investigate"),
                            ComposerMode::Plan => t("assistant.placeholder_plan"),
                        }
                        prop:value=move || draft.get()
                        on:input=move |e| {
                            if wasm_bindgen::JsCast::dyn_ref::<web_sys::InputEvent>(&e).is_some_and(|input| input.input_type().starts_with("insert") && !input.is_composing()) {
                                sparks.emit();
                            }
                            draft.set(event_target_value(&e));
                        }
                        on:keydown=move |e| {
                            let key = e.key();
                            let pressed = ComposerKey {
                                key: &key,
                                shift: e.shift_key(),
                                composing: e.is_composing(),
                            };
                            if key == "Enter" && !e.shift_key() {
                                // Enter nunca inserta un salto: envía (si se puede) o no hace nada
                                if !e.is_composing() {
                                    e.prevent_default();
                                }
                                if composer_sends(pressed, can_send()) {
                                    submit();
                                }
                            }
                        }
                    ></textarea>
                    <div class="assistant-actions">
                        <button
                            class=move || if attach_open.get() { "icon-btn assistant-attach-btn active" } else { "icon-btn assistant-attach-btn" }
                            aria-label=move || t("assistant.attach_context")
                            aria-expanded=move || attach_open.get().to_string()
                            title=move || t("assistant.attach_context_hint")
                            on:click=move |_| attach_open.update(|o| *o = !*o)
                        >
                            <Icon name="paperclip" />
                        </button>
                        <Show when=move || last_plan.get().is_some()>
                            <button
                                class="icon-btn"
                                aria-label=move || t("assistant.plan_download")
                                title=move || t("assistant.plan_download")
                                on:click=move |_| download_plan.get_value()()
                            >
                                <Icon name="download" />
                            </button>
                        </Show>
                        // #392: selector de proveedor/modelo junto al campo de texto.
                        <Show when=move || provider_label.with(Option::is_some)>
                            <div class="assistant-provider">
                                <ModelSwitcher
                                    compact=true
                                    on_change=Callback::new(move |()| refresh_ai())
                                    disabled=Signal::derive(move || live.with(Option::is_some))
                                />
                            </div>
                        </Show>
                        // #392: indicador de capacidades del modelo (p. ej. visión).
                        {move || {
                            active_model
                                .with(|m| m.as_deref().map(model_capabilities).unwrap_or_default())
                                .into_iter()
                                .map(|cap| {
                                    let label = capability_label(cap);
                                    let title = label.clone();
                                    view! {
                                        <span class="assistant-capability" title=title>
                                            <Icon name=cap.icon() /> " " <span>{label}</span>
                                        </span>
                                    }
                                })
                                .collect_view()
                        }}
                        // #392: contexto usado y su antigüedad («Memoria · hace 2 d»).
                        {move || {
                            context_age_iso.get().and_then(|iso| {
                                let age = context_age(&iso, today_ymd())?;
                                let age_text = match age {
                                    ContextAge::Today => t("assistant.age_today"),
                                    ContextAge::Days(n) => tf("assistant.age_days", &[("n", n.to_string())]),
                                };
                                let label = tf(
                                    "assistant.context_age_label",
                                    &[
                                        ("label", t("assistant.memory_label")),
                                        ("age", age_text),
                                    ],
                                );
                                Some(view! {
                                    <span class="assistant-context-age" title=move || t("assistant.context_age_hint")>
                                        <Icon name="memory" /> " " <span>{label}</span>
                                    </span>
                                })
                            })
                        }}
                        <span class="grow"></span>
                        <div
                            class=move || {
                                let level = match context_usage.get().level {
                                    UsageLevel::Normal => "",
                                    UsageLevel::Warning => " warning",
                                    UsageLevel::Danger => " danger",
                                };
                                format!("assistant-context-meter{level}")
                            }
                            role="img"
                            title=move || {
                                let u = context_usage.get();
                                let mut hint = tf(
                                    "assistant.context_usage_hint",
                                    &[
                                        ("used", u.used.to_string()),
                                        ("limit", u.limit.to_string()),
                                        ("percent", u.percent.to_string()),
                                    ],
                                );
                                let details = preview_details();
                                if !details.is_empty() {
                                    hint.push('\n');
                                    hint.push_str(&details);
                                }
                                hint
                            }
                            aria-label=move || {
                                let u = context_usage.get();
                                tf(
                                    "assistant.context_usage_aria",
                                    &[
                                        ("used", u.used.to_string()),
                                        ("limit", u.limit.to_string()),
                                        ("percent", u.percent.to_string()),
                                    ],
                                )
                            }
                        >
                            <span class="assistant-context-ring" aria-hidden="true"
                                style=move || format!("--usage: {}%", context_usage.get().percent)>
                                <span>{move || format!("{}%", context_usage.get().percent)}</span>
                            </span>
                            <span class="assistant-context-text" aria-hidden="true">
                                {move || {
                                    let u = context_usage.get();
                                    tf(
                                        "assistant.context_usage_label",
                                        &[
                                            ("percent", u.percent.to_string()),
                                            ("tokens", format_tokens(u.used)),
                                        ],
                                    )
                                }}
                            </span>
                        </div>
                        {move || {
                            if busy() {
                                view! {
                                    <button
                                        class="assistant-send stop"
                                        aria-label=move || t("common.stop")
                                        title=move || t("assistant.live_stop_hint")
                                        on:click=move |_| cancel_run()
                                    >
                                        <span class="assistant-stop-square" aria-hidden="true"></span>
                                    </button>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <button
                                        class=move || format!("assistant-send {}", mode.get().class())
                                        disabled=move || !can_send()
                                        aria-label=move || send_label(mode.get())
                                        title=move || send_label(mode.get())
                                        on:click=move |_| submit()
                                    >
                                        <Icon name="send" />
                                    </button>
                                }
                                    .into_any()
                            }
                        }}
                    </div>
                </div>
                <div class="assistant-mode-hint" id="assistant-mode-hint">
                    <span class="assistant-mentions">{move || t("assistant.mentions_hint")}</span>
                    <span class="assistant-keys">{move || t("assistant.keys_hint")}</span>
                    <span class="assistant-disclaimer">{move || t("assistant.may_be_wrong")}</span>
                </div>
            </div>
            </div>
            <Show when=move || has_findings() && findings_open.get()>
                <div
                    class="assistant-findings-resize"
                    role="separator"
                    aria-orientation="vertical"
                    tabindex="0"
                    aria-label=move || t("assistant.findings_resize")
                    aria-valuemin=FINDINGS_WIDTH_MIN.to_string()
                    aria-valuemax=FINDINGS_WIDTH_MAX.to_string()
                    aria-valuenow=move || findings_width.get().round().to_string()
                    on:pointerdown=move |e: web_sys::PointerEvent| {
                        if let Some(el) = e.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                            let _ = el.set_pointer_capture(e.pointer_id());
                        }
                        resize_from.set_value(Some((f64::from(e.client_x()), findings_width.get_untracked())));
                    }
                    on:pointermove=move |e: web_sys::PointerEvent| {
                        if let Some((x0, w0)) = resize_from.get_value() {
                            // La columna está a la derecha: arrastrar a la izquierda la ensancha.
                            set_findings_width(w0 + x0 - f64::from(e.client_x()));
                        }
                    }
                    on:pointerup=move |_| resize_from.set_value(None)
                    on:pointercancel=move |_| resize_from.set_value(None)
                    on:keydown=move |e: web_sys::KeyboardEvent| {
                        let step = match e.key().as_str() {
                            "ArrowLeft" => 16.0,
                            "ArrowRight" => -16.0,
                            _ => return,
                        };
                        e.prevent_default();
                        set_findings_width(findings_width.get_untracked() + step);
                    }
                ></div>
                <aside class="assistant-findings" aria-label=move || t("assistant.findings_title")>
                    {findings_view}
                </aside>
            </Show>
            </div>

            </div>
            </div>
            {move || {
                command_block
                    .get()
                    .map(|block| {
                        view! {
                            <CommandDialog
                                repo=git_repo.get_untracked()
                                block=block
                                on_close=move |()| command_block.set(None)
                                on_changed=on_changed
                                on_wizard=on_wizard
                            />
                        }
                    })
            }}
            {move || {
                prompts_open
                    .get()
                    .then(|| {
                        view! {
                            <PromptsDialog
                                repo=git_repo.get_untracked()
                                on_close=move |()| prompts_open.set(false)
                                on_insert=move |text: String| {
                                    draft.update(|d| {
                                        if !d.trim().is_empty() {
                                            d.push_str("\n\n");
                                        }
                                        d.push_str(&text);
                                    });
                                }
                            />
                        }
                    })
            }}
            {move || {
                pending_conversation_delete
                    .get()
                    .map(|(id, title)| {
                        view! {
                            <ConfirmDanger
                                title=t("assistant.delete_conversation_confirm_title")
                                warning=tf("assistant.delete_conversation_confirm_warning", &[("name", title)])
                                confirm_label=t("common.remove")
                                on_cancel=move |()| pending_conversation_delete.set(None)
                                on_confirm=move |()| delete_conversation.run(id.clone())
                            />
                        }
                    })
            }}
        </aside>
    }
}
