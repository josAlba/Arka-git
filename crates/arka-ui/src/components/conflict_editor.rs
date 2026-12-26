//! F-07.2/F-07.3: editor visual de conflictos con tres paneles, navegación y propuestas de IA.
//!
//! El componente nunca escribe por su cuenta: cada guardado pasa por los comandos del contrato y
//! el botón «Marcar como resuelto» solo se habilita cuando el backend confirma que no hay marcadores.

use std::collections::HashMap;

use arka_contract::{
    ConflictBlockDto, ConflictBlockResolutionDto, ConflictChoiceDto, ConflictChoiceKindDto,
    ConflictConfidenceDto, ConflictFileDto, ConflictSegmentKindDto, ConflictSuggestionDto,
    MarkConflictResolved, SaveConflictResolution, SuggestConflictResolution,
};
use leptos::prelude::*;

use crate::components::kbd::Kbd;
use crate::components::model_switcher::ModelSwitcher;
use crate::components::syntax_code::{code_view, tokens_view};
use crate::components::ui::Callout;
use crate::conflict_wizard::{EDITOR_SHORTCUTS, EditorKey, editor_key};
use crate::i18n::{t, tf, tp, ts};
use crate::ipc::{Cancel, call, stream};
use crate::store::Store;
use crate::syntax::{Language, detect_language, highlight_allowed, highlight_diff};
use crate::util::spawn;

fn choice_content(block: &ConflictBlockDto, choice: &ConflictChoiceDto) -> String {
    match choice.kind {
        ConflictChoiceKindDto::Ours => block.ours.clone(),
        ConflictChoiceKindDto::Theirs => block.theirs.clone(),
        ConflictChoiceKindDto::BothOursFirst => {
            let mut out = block.ours.clone();
            if !out.ends_with('\n') && !block.theirs.is_empty() {
                out.push('\n');
            }
            out.push_str(&block.theirs);
            out
        }
        ConflictChoiceKindDto::BothTheirsFirst => {
            let mut out = block.theirs.clone();
            if !out.ends_with('\n') && !block.ours.is_empty() {
                out.push('\n');
            }
            out.push_str(&block.ours);
            out
        }
        ConflictChoiceKindDto::Custom => choice.content.clone().unwrap_or_default(),
    }
}

fn block_result(
    file: &ConflictFileDto,
    resolutions: &HashMap<u32, ConflictChoiceDto>,
    index: u32,
) -> String {
    let Some(block) = file.blocks.iter().find(|b| b.index == index) else {
        return String::new();
    };
    resolutions
        .get(&index)
        .map(|choice| choice_content(block, choice))
        .unwrap_or_default()
}

fn current_content(
    file: &ConflictFileDto,
    resolutions: &HashMap<u32, ConflictChoiceDto>,
) -> String {
    let mut out = String::new();
    for segment in &file.segments {
        match segment.kind {
            ConflictSegmentKindDto::Text => {
                out.push_str(segment.text.as_deref().unwrap_or_default());
            }
            ConflictSegmentKindDto::Conflict => {
                let index = segment.block.unwrap_or_default();
                let resolved = file
                    .blocks
                    .iter()
                    .find(|b| b.index == index)
                    .map(|block| {
                        resolutions
                            .get(&index)
                            .map(|choice| choice_content(block, choice))
                            .unwrap_or_else(|| block.raw.clone())
                    })
                    .unwrap_or_default();
                out.push_str(&resolved);
            }
        }
    }
    out
}

fn confidence_label(confidence: ConflictConfidenceDto) -> &'static str {
    match confidence {
        ConflictConfidenceDto::High => ts("conflict.confidence_high"),
        ConflictConfidenceDto::Medium => ts("conflict.confidence_medium"),
        ConflictConfidenceDto::Low => ts("conflict.confidence_low"),
    }
}

fn confidence_class(confidence: ConflictConfidenceDto) -> &'static str {
    match confidence {
        ConflictConfidenceDto::High => "confidence high",
        ConflictConfidenceDto::Medium => "confidence medium",
        ConflictConfidenceDto::Low => "confidence low",
    }
}

fn set_choice(
    resolutions: RwSignal<HashMap<u32, ConflictChoiceDto>>,
    block: u32,
    choice: ConflictChoiceDto,
) {
    resolutions.update(|map| {
        map.insert(block, choice);
    });
}

#[component]
fn ConflictCard(
    block: ConflictBlockDto,
    language: Language,
    active: RwSignal<u32>,
    resolutions: RwSignal<HashMap<u32, ConflictChoiceDto>>,
    #[prop(into)] ai_available: Signal<bool>,
    #[prop(into)] on_ai: Callback<u32>,
) -> impl IntoView {
    let index = block.index;
    let resolved = Memo::new(move |_| resolutions.with(|map| map.get(&index).cloned()));
    let block_for_result = block.clone();
    let result = Memo::new(move |_| {
        resolved.with(|choice| {
            choice
                .as_ref()
                .map(|choice| choice_content(&block_for_result, choice))
                .unwrap_or_default()
        })
    });
    let is_active = move || active.get() == index;
    let status = move || {
        if resolved.with(Option::is_some) {
            t("conflict.block_resolved")
        } else {
            t("conflict.block_pending")
        }
    };
    let base = block.base.clone();
    let ai_index = block.index;
    view! {
        <section
            class=move || if is_active() { "conflict-block active" } else { "conflict-block" }
            on:focusin=move |_| active.set(index)
            on:click=move |_| active.set(index)
            aria-label=tf("conflict.block_aria", &[("n", (index + 1).to_string()), ("a", block.start_line.to_string()), ("b", block.end_line.to_string())])
        >
            <header class="conflict-block-head">
                <span class="conflict-index">{tf("conflict.block_index", &[("n", (index + 1).to_string())])}</span>
                <span class="muted">
                    {tf("conflict.lines_range", &[("a", block.start_line.to_string()), ("b", block.end_line.to_string())])}
                </span>
                <span class=move || if resolved.with(Option::is_some) { "conflict-state resolved" } else { "conflict-state" }>
                    {status}
                </span>
                <div class="grow"></div>
                {move || {
                    ai_available
                        .get()
                        .then(|| {
                            view! {
                                <button
                                    class="btn ai sm"
                                    on:click=move |e| {
                                        e.stop_propagation();
                                        on_ai.run(ai_index);
                                    }
                                    aria-label=tf("conflict.resolve_block_ai", &[("n", (index + 1).to_string())])
                                    title=move || t("conflict.block_ai_hint")
                                >
                                    <span class="icon"><crate::icons::Icon name="sparkle" /></span>
                                    " IA"
                                </button>
                            }
                        })
                }}
            </header>
            <div class=if block.base.is_some() { "conflict-grid diff3" } else { "conflict-grid" }>
                <div class="conflict-side ours">
                    <div class="conflict-side-head">
                        <span>{move || t("conflict.ours")}</span>
                        <span class="muted ellipsis">{block.ours_label.clone()}</span>
                    </div>
                    <pre class="conflict-code">{code_view(language, &block.ours)}</pre>
                    <button
                        class="btn ghost sm"
                        on:click=move |_| set_choice(resolutions, index, ConflictChoiceDto {
                            kind: ConflictChoiceKindDto::Ours,
                            content: None,
                        })
                    >
                        {move || t("conflict.accept_ours")}
                    </button>
                </div>
                {base.map(|base| view! {
                    <div class="conflict-side base">
                        <div class="conflict-side-head">
                            <span>{move || t("conflict.base_side")}</span>
                            <span class="muted ellipsis">{block.base_label.clone().unwrap_or_default()}</span>
                        </div>
                        <pre class="conflict-code">{code_view(language, &base)}</pre>
                    </div>
                })}
                <div class="conflict-side result">
                    <div class="conflict-side-head">
                        <span>{move || t("conflict.result_side")}</span>
                        <span class="muted">{move || t("conflict.editable")}</span>
                    </div>
                    <textarea
                        class="textarea conflict-result"
                        prop:value=move || result.get()
                        placeholder=move || t("conflict.result_placeholder")
                        aria-label=tf("conflict.result_aria", &[("n", (index + 1).to_string())])
                        on:input=move |e| set_choice(resolutions, index, ConflictChoiceDto {
                            kind: ConflictChoiceKindDto::Custom,
                            content: Some(event_target_value(&e)),
                        })
                    ></textarea>
                    <div class="conflict-result-actions">
                        <button
                            class="btn ghost sm"
                            on:click=move |_| set_choice(resolutions, index, ConflictChoiceDto {
                                kind: ConflictChoiceKindDto::BothOursFirst,
                                content: None,
                            })
                        >
                            {move || t("conflict.both_ours")}
                        </button>
                        <button
                            class="btn ghost sm"
                            on:click=move |_| set_choice(resolutions, index, ConflictChoiceDto {
                                kind: ConflictChoiceKindDto::BothTheirsFirst,
                                content: None,
                            })
                        >
                            {move || t("conflict.both_theirs")}
                        </button>
                        <button
                            class="btn ghost sm"
                            on:click=move |_| resolutions.update(|map| {
                                map.remove(&index);
                            })
                            disabled=move || resolved.with(Option::is_none)
                        >
                            {move || t("conflict.reset")}
                        </button>
                    </div>
                </div>
                <div class="conflict-side theirs">
                    <div class="conflict-side-head">
                        <span>{move || t("conflict.theirs")}</span>
                        <span class="muted ellipsis">{block.theirs_label.clone()}</span>
                    </div>
                    <pre class="conflict-code">{code_view(language, &block.theirs)}</pre>
                    <button
                        class="btn ghost sm"
                        on:click=move |_| set_choice(resolutions, index, ConflictChoiceDto {
                            kind: ConflictChoiceKindDto::Theirs,
                            content: None,
                        })
                    >
                        {move || t("conflict.accept_theirs")}
                    </button>
                </div>
            </div>
        </section>
    }
}

/// Editor completo de un archivo en conflicto.
#[component]
pub fn ConflictEditor(
    repo: String,
    #[prop(into)] file: Signal<Option<ConflictFileDto>>,
    #[prop(into)] ai_available: Signal<bool>,
    #[prop(into)] pending_ai: Signal<Option<ConflictSuggestionDto>>,
    #[prop(into)] on_clear_pending: Callback<()>,
    #[prop(into)] on_changed: Callback<()>,
    /// F-07.6: en el Conflict Wizard se marca en el paso de Revisión, no aquí.
    #[prop(optional)]
    hide_mark: bool,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let resolutions = RwSignal::new(HashMap::<u32, ConflictChoiceDto>::new());
    let active = RwSignal::new(0u32);
    let saving = RwSignal::new(false);
    let ai_running = RwSignal::new(false);
    let ai_stream = RwSignal::new(String::new());
    let proposal = RwSignal::new(None::<ConflictSuggestionDto>);
    let proposal_text = RwSignal::new(String::new());
    let cancel_ai = StoredValue::new(None::<Cancel>);
    let last_fingerprint = StoredValue::new(String::new());
    let show_proposal = RwSignal::new(true);

    Effect::new(move |_| {
        let fingerprint = file.with(|f| {
            f.as_ref()
                .map(|f| f.fingerprint.clone())
                .unwrap_or_default()
        });
        if fingerprint != last_fingerprint.get_value() {
            last_fingerprint.set_value(fingerprint);
            resolutions.set(HashMap::new());
            proposal.set(None);
            proposal_text.set(String::new());
            active.set(0);
        }
    });

    Effect::new(move |_| {
        if let Some(suggestion) = pending_ai.get()
            && file.with(|f| f.as_ref().is_some_and(|f| f.path == suggestion.path))
        {
            proposal_text.set(suggestion.proposal.clone());
            proposal.set(Some(suggestion));
            show_proposal.set(true);
            on_clear_pending.run(());
        }
    });

    let block_count = move || file.with(|f| f.as_ref().map_or(0u32, |f| f.blocks.len() as u32));
    let has_markers = move || file.with(|f| f.as_ref().is_none_or(|f| f.has_markers));
    let current_path =
        move || file.with(|f| f.as_ref().map(|f| f.path.clone()).unwrap_or_default());
    let current_fingerprint = move || {
        file.with(|f| {
            f.as_ref()
                .map(|f| f.fingerprint.clone())
                .unwrap_or_default()
        })
    };

    let save = move |fingerprint: String,
                     resolutions: Vec<ConflictBlockResolutionDto>,
                     full: Option<String>| {
        saving.set(true);
        let repo = repo.get_value();
        let path = current_path();
        spawn(async move {
            match call(SaveConflictResolution {
                repo,
                path,
                fingerprint,
                resolutions,
                full_content: full,
            })
            .await
            {
                Ok(()) => {
                    store.success(
                        t("conflict.file_updated"),
                        Some(t("conflict.file_updated_hint")),
                    );
                    on_changed.try_run(());
                }
                Err(e) => store.report(&e, &t("conflict.save_failed")),
            }
            saving.try_set(false);
        });
    };

    let save_blocks = move || {
        let list: Vec<ConflictBlockResolutionDto> = resolutions
            .get_untracked()
            .into_iter()
            .map(|(block, choice)| ConflictBlockResolutionDto { block, choice })
            .collect();
        if list.is_empty() {
            return;
        }
        save(current_fingerprint(), list, None);
    };

    let mark_resolved = move || {
        if has_markers() {
            return;
        }
        saving.set(true);
        let repo = repo.get_value();
        let path = current_path();
        spawn(async move {
            match call(MarkConflictResolved { repo, path }).await {
                Ok(()) => {
                    store.success(t("conflict.resolved"), Some(t("conflict.resolved_hint")));
                    on_changed.try_run(());
                }
                Err(e) => store.report(&e, &t("conflict.mark_failed")),
            }
            saving.try_set(false);
        });
    };

    let ask_ai = move |block: Option<u32>| {
        if !ai_available.get_untracked() {
            store.set_ai_wizard(true);
            return;
        }
        ai_running.set(true);
        ai_stream.set(String::new());
        proposal.set(None);
        show_proposal.set(true);
        let repo = repo.get_value();
        let path = current_path();
        let (fut, cancel) = stream(
            SuggestConflictResolution { repo, path, block },
            move |chunk| ai_stream.update(|text| text.push_str(&chunk)),
        );
        cancel_ai.set_value(Some(cancel));
        spawn(async move {
            match fut.await {
                Ok(suggestion) => {
                    proposal_text.set(suggestion.proposal.clone());
                    proposal.set(Some(suggestion));
                }
                Err(e) if e.code == "ai.cancelled" => {}
                Err(e) if e.code == "ai.not-configured" => store.set_ai_wizard(true),
                Err(e) => store.report(&e, &t("conflict.ai_failed")),
            }
            ai_running.try_set(false);
            ai_stream.try_set(String::new());
        });
    };

    let accepted = move || {
        let Some(suggestion) = proposal.get_untracked() else {
            return;
        };
        let text = proposal_text.get_untracked();
        match suggestion.block {
            Some(index) => {
                set_choice(
                    resolutions,
                    index,
                    ConflictChoiceDto {
                        kind: ConflictChoiceKindDto::Custom,
                        content: Some(text),
                    },
                );
                proposal.set(None);
                on_clear_pending.run(());
            }
            None => {
                save(current_fingerprint(), Vec::new(), Some(text));
                proposal.set(None);
                on_clear_pending.run(());
            }
        }
    };

    let discard = move || {
        proposal.set(None);
        proposal_text.set(String::new());
        on_clear_pending.run(());
    };

    let proposal_before = move || {
        let Some(file) = file.get() else {
            return String::new();
        };
        let Some(suggestion) = proposal.get() else {
            return String::new();
        };
        let resolutions = resolutions.get();
        match suggestion.block {
            Some(index) => block_result(&file, &resolutions, index),
            None => current_content(&file, &resolutions),
        }
    };

    let proposal_diff = Memo::new(move |_| {
        if proposal.get().is_none() {
            return Vec::new();
        }
        crate::diff::diff_lines(&proposal_before(), &proposal_text.get())
    });

    let active_block = move || active.get().min(block_count().saturating_sub(1));

    // F-07.6: atajos con el foco en el editor (nunca mientras se escribe en el resultado).
    let on_key = move |e: leptos::ev::KeyboardEvent| {
        use wasm_bindgen::JsCast;
        let typing = e
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| {
                let editable = el
                    .get_attribute("contenteditable")
                    .is_some_and(|v| v != "false");
                crate::shortcuts::is_typing_target(&el.tag_name(), editable)
            });
        let Some(action) = editor_key(&e.key(), typing, e.ctrl_key(), e.meta_key(), e.alt_key())
        else {
            return;
        };
        let n = block_count();
        if n == 0 {
            return;
        }
        e.prevent_default();
        let current = active_block();
        let kind = match action {
            EditorKey::Next => {
                active.set((current + 1).min(n - 1));
                return;
            }
            EditorKey::Previous => {
                active.set(current.saturating_sub(1));
                return;
            }
            EditorKey::Ours => ConflictChoiceKindDto::Ours,
            EditorKey::Theirs => ConflictChoiceKindDto::Theirs,
            EditorKey::BothOursFirst => ConflictChoiceKindDto::BothOursFirst,
            EditorKey::BothTheirsFirst => ConflictChoiceKindDto::BothTheirsFirst,
        };
        set_choice(
            resolutions,
            current,
            ConflictChoiceDto {
                kind,
                content: None,
            },
        );
    };
    let at_first = move || block_count() == 0 || active_block() == 0;
    let at_last = move || block_count() == 0 || active_block() + 1 == block_count();

    view! {
        <div
            class="conflict-editor"
            tabindex="-1"
            aria-keyshortcuts="O T B Shift+B N P"
            on:keydown=on_key
        >
            <div class="conflict-toolbar" role="toolbar" aria-label=move || t("conflict.toolbar")>
                <span class="badge">
                    {move || tp("conflict.blocks_one", "conflict.blocks_many", block_count() as usize)}
                </span>
                <button
                    class="btn ghost sm"
                    on:click=move |_| active.set(active_block().saturating_sub(1))
                    disabled=at_first
                    aria-label=move || t("conflict.previous")
                    title=move || t("conflict.previous")
                >
                    {move || t("conflict.previous")}
                </button>
                <button
                    class="btn ghost sm"
                    on:click=move |_| active.set((active_block() + 1).min(block_count().saturating_sub(1)))
                    disabled=at_last
                    aria-label=move || t("conflict.next")
                    title=move || t("conflict.next")
                >
                    {move || t("conflict.next")}
                </button>
                <span class="muted" aria-live="polite">
                    {move || {
                        let n = block_count();
                        if n == 0 {
                            t("conflict.none")
                        } else {
                            tf("conflict.block_of", &[("n", (active_block() + 1).to_string()), ("total", n.to_string())])
                        }
                    }}
                </span>
                <div class="grow"></div>
                <Show when=move || ai_available.get()>
                    <ModelSwitcher
                        compact=true
                        disabled=Signal::derive(move || ai_running.get() || saving.get())
                    />
                </Show>
                {move || {
                    ai_available
                        .get()
                        .then(|| {
                            view! {
                                <button
                                    class="btn ai"
                                    on:click=move |_| ask_ai(None)
                                    disabled=move || ai_running.get() || saving.get()
                                    aria-label=move || t("conflict.resolve_file_ai")
                                    title=move || t("conflict.resolve_file_ai_hint")
                                >
                                    <span class="icon"><crate::icons::Icon name="sparkle" /></span>
                                    {move || format!(" {}", t("conflict.resolve_ai"))}
                                </button>
                            }
                        })
                }}
                <button
                    class="btn primary"
                    on:click=move |_| save_blocks()
                    disabled=move || resolutions.with(HashMap::is_empty) || saving.get()
                    aria-label=move || t("conflict.save_aria")
                    title=move || t("conflict.save_hint")
                >
                    <Show when=move || saving.get()>
                        <span class="spinner"></span>
                    </Show>
                    {move || t("conflict.save")}
                </button>
                {(!hide_mark).then(|| view! {
                <button
                    class="btn"
                    on:click=move |_| mark_resolved()
                    disabled=move || has_markers() || saving.get()
                    aria-label=move || t("conflict.mark_resolved_aria")
                    title=move || {
                        if has_markers() {
                            t("conflict.markers_remain")
                        } else {
                            t("conflict.add_to_index")
                        }
                    }
                >
                    {move || t("conflict.mark_resolved")}
                </button>
                })}
            </div>

            {move || {
                has_markers()
                    .then(|| {
                        view! {
                            <Callout kind="warn">
                                <strong>{move || t("conflict.still_markers")}</strong>
                                " " {move || t("conflict.still_markers_hint")}
                            </Callout>
                        }
                    })
            }}

            {move || {
                if ai_running.get() {
                    view! {
                        <div class="conflict-ai streaming" aria-live="polite">
                            <div class="row">
                                <span class="spinner"></span>
                                <strong>{move || t("conflict.ai_writing")}</strong>
                                <div class="grow"></div>
                                <button
                                    class="btn ghost sm"
                                    on:click=move |_| {
                                        if let Some(cancel) = cancel_ai.get_value() {
                                            cancel.cancel();
                                        }
                                    }
                                >
                                    {move || t("common.stop")}
                                </button>
                            </div>
                            <pre class="conflict-code">{move || ai_stream.get()}</pre>
                        </div>
                    }
                        .into_any()
                } else {
                    ().into_any()
                }
            }}

            {move || {
                let suggestion = proposal.get()?;
                if !show_proposal.get() {
                    return None;
                }
                let lang = detect_language(&current_path());
                let diff_lines = proposal_diff.get();
                let highlight = lang != Language::PlainText && highlight_allowed(diff_lines.len());
                let all_tokens = highlight.then(|| highlight_diff(lang, &diff_lines));
                let rows = diff_lines
                    .into_iter()
                    .enumerate()
                    .map(|(idx, line)| {
                        let tokens = all_tokens
                            .as_ref()
                            .and_then(|all| all.get(idx))
                            .map(Vec::as_slice);
                        let content = match tokens {
                            Some(tokens)
                                if line.kind != crate::diff::DiffKind::Meta
                                    && line.kind != crate::diff::DiffKind::Hunk =>
                            {
                                view! {
                                    <span>
                                        <span class="diff-prefix">{line.kind.prefix()}</span>
                                        {tokens_view(tokens)}
                                    </span>
                                }
                                .into_any()
                            }
                            _ => format!("{}{}", line.kind.prefix(), line.text).into_any(),
                        };
                        view! {
                            <div class=format!("ln {}", line.kind.class())>
                                <span class="no">{line.old_no.map(|n| n.to_string()).unwrap_or_default()}</span>
                                <span class="no">{line.new_no.map(|n| n.to_string()).unwrap_or_default()}</span>
                                <span>{content}</span>
                            </div>
                        }
                    })
                    .collect_view();
                Some(view! {
                    <div class="conflict-ai" role="region" aria-label=move || t("conflict.proposal")>
                        <div class="conflict-ai-head">
                            <strong>{move || t("conflict.proposal")}</strong>
                            <span class=confidence_class(suggestion.confidence)>
                                {confidence_label(suggestion.confidence)}
                            </span>
                            <span class="muted">
                                {suggestion.block.map(|i| tf("conflict.block", &[("n", (i + 1).to_string())])).unwrap_or_else(|| t("conflict.whole_file"))}
                            </span>
                            <div class="grow"></div>
                            <button class="btn ghost sm" on:click=move |_| discard()>
                                {move || t("conflict.discard")}
                            </button>
                        </div>
                        {(!suggestion.explanation.is_empty()).then(|| view! {
                            <p class="conflict-ai-explanation">{suggestion.explanation.clone()}</p>
                        })}
                        <div class="conflict-ai-diff-label muted">
                            {move || t("conflict.ai_diff_hint")}
                        </div>
                        <div class="diff conflict-ai-diff" role="region" aria-label=move || t("conflict.ai_diff_aria")>
                            {rows}
                        </div>
                        <textarea
                            class="textarea conflict-ai-edit"
                            prop:value=move || proposal_text.get()
                            on:input=move |e| proposal_text.set(event_target_value(&e))
                            aria-label=move || t("conflict.ai_edit_aria")
                            rows="8"
                        ></textarea>
                        <div class="row">
                            <span class="muted">
                                {move || t("conflict.ai_unapplied")}
                            </span>
                            <div class="grow"></div>
                            <button class="btn ghost" on:click=move |_| discard()>
                                {move || t("conflict.discard")}
                            </button>
                            <button class="btn primary" on:click=move |_| accepted() disabled=move || saving.get()>
                                {if suggestion.block.is_some() {
                                    {move || t("conflict.accept_block")}
                                } else {
                                    {move || t("conflict.accept_file")}
                                }}
                            </button>
                        </div>
                    </div>
                })
            }}

            <div class="conflict-shortcuts muted" aria-hidden="true">
                {EDITOR_SHORTCUTS
                    .iter()
                    .map(|(chord, key)| view! {
                        <span class="conflict-shortcut">
                            <Kbd chord=chord.to_string() />
                            " "
                            {move || t(key)}
                        </span>
                    })
                    .collect_view()}
            </div>

            <div class="conflict-body">
                {move || {
                    let Some(file) = file.get() else {
                        return view! { <Callout kind="warn">{move || t("conflict.select_file")}</Callout> }.into_any();
                    };
                    if file.blocks.is_empty() {
                        return view! {
                            <Callout kind="info">
                                {move || t("conflict.no_blocks")}
                            </Callout>
                        }
                            .into_any();
                    }
                    let lang = detect_language(&file.path);
                    let cards = file
                        .segments
                        .iter()
                        .map(|segment| {
                            match segment.kind {
                                ConflictSegmentKindDto::Text => {
                                    let text = segment.text.clone().unwrap_or_default();
                                    view! {
                                        <pre class="conflict-context">
                                            {code_view(lang, &text)}
                                        </pre>
                                    }
                                        .into_any()
                                }
                                ConflictSegmentKindDto::Conflict => {
                                    let index = segment.block.unwrap_or_default();
                                    match file.blocks.iter().find(|b| b.index == index) {
                                        Some(block) => view! {
                                            <ConflictCard
                                                block=block.clone()
                                                language=lang
                                                active=active
                                                resolutions=resolutions
                                                ai_available=ai_available
                                                on_ai=Callback::new(move |index| ask_ai(Some(index)))
                                            />
                                        }
                                            .into_any(),
                                        None => ().into_any(),
                                    }
                                }
                            }
                        })
                        .collect_view();
                    view! { <div class="conflict-blocks">{cards}</div> }.into_any()
                }}
            </div>
        </div>
    }
}
