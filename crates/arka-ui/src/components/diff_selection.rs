//! Diff con selección por hunk y por línea (F-04.2/F-04.3).

use std::collections::HashSet;

use arka_contract::{DiffHunkDto, DiffLineDto, DiffLineKindDto, FileDiffDto};
use leptos::prelude::*;

use super::blob_viewer::{BlobCompare, BlobSides};
use super::syntax_code::tokens_view;
use super::syntax_theme::SyntaxThemeSelect;
use super::ui::Empty;
use crate::binary_diff::file_diff_preview;
use crate::i18n::{t, tf};
use crate::syntax::{
    Language, LexState, MAX_HIGHLIGHT_LINES, Token, detect_language, highlight_allowed,
    tokenize_line,
};

pub fn line_class(kind: DiffLineKindDto) -> &'static str {
    match kind {
        DiffLineKindDto::Context => "ctx",
        DiffLineKindDto::Add => "add",
        DiffLineKindDto::Remove => "del",
    }
}

pub fn line_prefix(kind: DiffLineKindDto) -> &'static str {
    match kind {
        DiffLineKindDto::Context => "  ",
        DiffLineKindDto::Add => "+ ",
        DiffLineKindDto::Remove => "- ",
    }
}

/// Marca/desmarca una línea cambiada. `(hunk, línea)` identifica la selección en el DTO.
fn toggle_line(selection: RwSignal<HashSet<(u32, u32)>>, hunk: u32, line: u32) {
    selection.update(|set| {
        if !set.remove(&(hunk, line)) {
            set.insert((hunk, line));
        }
    });
}

fn changed_lines(hunk: &DiffHunkDto) -> Vec<u32> {
    hunk.lines
        .iter()
        .filter(|l| l.kind != DiffLineKindDto::Context)
        .map(|l| l.index)
        .collect()
}

#[component]
pub fn SelectableDiff(
    #[prop(into)] diff: Signal<Option<FileDiffDto>>,
    selection: RwSignal<HashSet<(u32, u32)>>,
    /// F-37: lados del diff; con ellos, las imágenes y binarios se previsualizan.
    #[prop(optional, into)]
    blobs: Signal<Option<BlobSides>>,
) -> impl IntoView {
    let preview = move || {
        let sides = blobs.get()?;
        let file = diff.with(|d| d.as_ref().and_then(file_diff_preview))?;
        Some(view! { <BlobCompare file=file sides=sides /> })
    };
    let body = move || match diff.get() {
        None => ().into_any(),
        Some(file) if file.binary && blobs.with(Option::is_some) => ().into_any(),
        Some(file) if file.binary => view! {
            <Empty title=move || t("diff_selection.binary") icon="file">
                <span class="muted">{move || t("diff_selection.no_lines")}</span>
            </Empty>
        }
        .into_any(),
        Some(file) if file.hunks.is_empty() => view! {
            <Empty title=move || t("diff_selection.no_text")>
                <span class="muted">{move || t("diff_selection.metadata_only")}</span>
            </Empty>
        }
        .into_any(),
        Some(file) => {
            let lang = detect_language(&file.path);
            let total: usize = file.hunks.iter().map(|h| h.lines.len()).sum();
            let highlight = lang != Language::PlainText && highlight_allowed(total);
            let limit_note =
                (lang != Language::PlainText && total > MAX_HIGHLIGHT_LINES).then(|| {
                    view! {
                        <span class="syntax-limit-note" role="status">
                            {tf(
                                "syntax.limit_notice",
                                &[
                                    ("n", total.to_string()),
                                    ("max", MAX_HIGHLIGHT_LINES.to_string()),
                                ],
                            )}
                        </span>
                    }
                });
            let mut state = LexState::default();
            let token_rows: Vec<Vec<Option<Vec<Token>>>> = file
                .hunks
                .iter()
                .map(|h| {
                    h.lines
                        .iter()
                        .map(|line| highlight.then(|| tokenize_line(lang, &line.text, &mut state)))
                        .collect()
                })
                .collect();
            let rows = file
                .hunks
                .into_iter()
                .zip(token_rows)
                .map(|(h, tokens)| hunk_view(h, selection, tokens))
                .collect_view();
            view! {
                <div class="diff-syntax-bar">
                    <span class="muted">{move || t("syntax.theme_quick")}</span>
                    <SyntaxThemeSelect compact=true />
                </div>
                <div class="diff selectable" role="table" aria-label="Diferencias">
                    {rows}
                </div>
                {limit_note}
            }
            .into_any()
        }
    };
    view! { {preview} {body} }
}

fn hunk_view(
    hunk: DiffHunkDto,
    selection: RwSignal<HashSet<(u32, u32)>>,
    tokens: Vec<Option<Vec<Token>>>,
) -> impl IntoView {
    let hunk_index = hunk.index;
    let changed = StoredValue::new(changed_lines(&hunk));
    let header = format!(
        "@@ -{},{} +{},{} @@{}",
        hunk.old_start, hunk.old_count, hunk.new_start, hunk.new_count, hunk.section
    );
    let all_checked = move || {
        let set = selection.get();
        changed.with_value(|lines| {
            !lines.is_empty() && lines.iter().all(|line| set.contains(&(hunk_index, *line)))
        })
    };
    let some_checked = move || {
        let set = selection.get();
        changed.with_value(|lines| lines.iter().any(|line| set.contains(&(hunk_index, *line))))
    };
    let toggle_hunk = move |_| {
        let select_all = !all_checked();
        selection.update(|set| {
            changed.with_value(|lines| {
                for line in lines {
                    if select_all {
                        set.insert((hunk_index, *line));
                    } else {
                        set.remove(&(hunk_index, *line));
                    }
                }
            });
        });
    };
    let aria = tf(
        "diff_selection.select_hunk_aria",
        &[("header", header.clone())],
    );
    let rows = hunk
        .lines
        .into_iter()
        .zip(tokens)
        .map(|(line, tokens)| line_view(hunk_index, line, selection, tokens))
        .collect_view();
    view! {
        <div class=move || {
            if all_checked() { "ln hunk checked" } else { "ln hunk" }
        }>
            <label class="pick" title=move || t("diff_selection.select_hunk")>
                <input
                    type="checkbox"
                    prop:checked=all_checked
                    prop:indeterminate=move || some_checked() && !all_checked()
                    on:change=toggle_hunk
                    aria-label=aria
                />
            </label>
            <span class="hunk-text">{header}</span>
        </div>
        {rows}
    }
}

fn line_content(kind: DiffLineKindDto, text: &str, tokens: Option<&[Token]>) -> AnyView {
    let prefix = line_prefix(kind);
    match tokens {
        Some(tokens) => view! {
            <span>
                <span class="diff-prefix">{prefix}</span>
                {tokens_view(tokens)}
            </span>
        }
        .into_any(),
        None => format!("{prefix}{text}").into_any(),
    }
}

fn line_view(
    hunk: u32,
    line: DiffLineDto,
    selection: RwSignal<HashSet<(u32, u32)>>,
    tokens: Option<Vec<Token>>,
) -> impl IntoView {
    let class = line_class(line.kind);
    let old_no = line.old_no.map(|n| n.to_string()).unwrap_or_default();
    let new_no = line.new_no.map(|n| n.to_string()).unwrap_or_default();
    let marker = line.no_newline.then(|| {
        view! {
            <div class="ln meta no-newline">
                <span class="pick"></span>
                <span class="no"></span>
                <span class="no"></span>
                <span>"\\ No newline at end of file"</span>
            </div>
        }
    });
    if line.kind == DiffLineKindDto::Context {
        return view! {
            <>
                <div class=format!("ln {class}")>
                    <span class="pick"></span>
                    <span class="no">{old_no}</span>
                    <span class="no">{new_no}</span>
                    <span>{line_content(line.kind, &line.text, tokens.as_deref())}</span>
                </div>
                {marker}
            </>
        }
        .into_any();
    }

    let index = line.index;
    let checked = move || selection.with(|set| set.contains(&(hunk, index)));
    let change = move |_| toggle_line(selection, hunk, index);
    let number = line.new_no.or(line.old_no).unwrap_or(index + 1);
    let action = if line.kind == DiffLineKindDto::Add {
        t("diff_selection.addition")
    } else {
        t("diff_selection.deletion")
    };
    let aria = tf(
        "diff_selection.select_line",
        &[("action", action), ("number", number.to_string())],
    );
    view! {
        <>
            <label class=move || {
                if checked() {
                    format!("ln {class} selectable picked")
                } else {
                    format!("ln {class} selectable")
                }
            }>
                <span class="pick">
                    <input
                        type="checkbox"
                        prop:checked=checked
                        on:change=change
                        aria-label=aria
                    />
                </span>
                <span class="no">{old_no}</span>
                <span class="no">{new_no}</span>
                <span>{line_content(line.kind, &line.text, tokens.as_deref())}</span>
            </label>
            {marker}
        </>
    }
    .into_any()
}
