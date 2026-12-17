//! F-36.2/F-36.3: wizard «Aplicar parche…» (archivos o portapapeles, vista previa y confirmación).

use arka_contract::{
    PatchApplyModeDto, PatchCommitDto, PatchFileDto, PatchPreviewDto, PatchSourceDto,
    PickPatchFiles, VcApplyPatch, VcPreviewPatch,
};
use leptos::prelude::*;

use super::patch_export::radio_choice;
use crate::components::ui::{Callout, CommandPreview, Wizard};
use crate::i18n::{t, tf, tp, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::patches::{
    default_mode, file_name, import_command, merge_paths, mode_available, source_ready, totals,
};
use crate::store::{RepoView, Store, ToastKind};
use crate::util::{spawn, use_async};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceKind {
    Files,
    Paste,
}

#[component]
pub fn PatchImportWizard(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let kind = RwSignal::new(SourceKind::Files);
    let paths = RwSignal::new(Vec::<String>::new());
    let text = RwSignal::new(String::new());
    let mode = RwSignal::new(PatchApplyModeDto::Am);
    let busy = RwSignal::new(false);

    let source = Memo::new(move |_| match kind.get() {
        SourceKind::Files => PatchSourceDto::Files { paths: paths.get() },
        SourceKind::Paste => PatchSourceDto::Text {
            content: text.get(),
        },
    });
    // La vista previa solo se pide al entrar en «Revisar» (y se repite si cambia el origen).
    let reviewing = Memo::new(move |_| step.get() >= 1);
    let preview = use_async(move || {
        let repo = path.get_value();
        let wanted = reviewing.get();
        let source = source.get();
        async move {
            if !wanted || !source_ready(&source) {
                return Ok(None);
            }
            call(VcPreviewPatch { repo, source }).await.map(Some)
        }
    });
    let current = move || preview.data.get().flatten();
    Effect::new(move |_| {
        if let Some(p) = current() {
            mode.set(default_mode(&p));
        }
    });
    let can_apply = move || current().is_some_and(|p| mode_available(&p, mode.get()));
    let command = move || import_command(mode.get(), &source.get());

    let pick_files = move |_| {
        spawn(async move {
            match call(PickPatchFiles {
                title: Some(t("patch.import_pick")),
            })
            .await
            {
                Ok(picked) => paths.update(|p| merge_paths(p, picked)),
                Err(e) => store.report(&e, &t("patch.import_pick_failed")),
            }
        });
    };

    let paste = move |_| {
        spawn(async move {
            match read_clipboard().await {
                Some(content) if !content.trim().is_empty() => text.set(content),
                _ => store.toast(ToastKind::Info, t("patch.clipboard_empty"), None),
            }
        });
    };

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let msg = VcApplyPatch {
            repo: repo.clone(),
            source: source.get_untracked(),
            mode: mode.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(out) if out.in_progress => {
                    store.toast(
                        ToastKind::Error,
                        t("patch.import_conflicts"),
                        Some(out.message),
                    );
                    store.set_view(&repo, RepoView::Changes);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Ok(out) => {
                    store.success(t("patch.import_done"), Some(out.message));
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("patch.import_failed")),
            }
            busy.try_set(false);
        });
    };

    let origin = move || {
        view! {
            <div class="choice-list" role="radiogroup" aria-label=move || t("patch.import_source")>
                {radio_choice(kind, SourceKind::Files, || t("patch.source_files"), || t("patch.source_files_help"))}
                {radio_choice(kind, SourceKind::Paste, || t("patch.source_paste"), || t("patch.source_paste_help"))}
            </div>
            {move || match kind.get() {
                SourceKind::Files => view! {
                    <div class="patch-files">
                        <button type="button" class="btn sm patch-pick" on:click=pick_files>
                            <Icon name="file-text" />
                            {move || t("patch.import_pick")}
                        </button>
                        {move || {
                            let list = paths.get();
                            if list.is_empty() {
                                view! { <div class="muted">{move || t("patch.import_no_files")}</div> }.into_any()
                            } else {
                                view! {
                                    <ul class="patch-file-picks" aria-label=move || t("patch.import_selected")>
                                        {list
                                            .into_iter()
                                            .map(|p| {
                                                let remove = p.clone();
                                                let name = file_name(&p).to_string();
                                                view! {
                                                    <li class="row">
                                                        <Icon name="file" />
                                                        <span class="mono grow ellipsis" title=p.clone()>{name.clone()}</span>
                                                        <button
                                                            type="button"
                                                            class="btn ghost sm"
                                                            aria-label=tf("patch.import_remove", &[("name", name)])
                                                            on:click=move |_| paths.update(|l| l.retain(|x| x != &remove))
                                                        >
                                                            <Icon name="close" />
                                                        </button>
                                                    </li>
                                                }
                                            })
                                            .collect_view()}
                                    </ul>
                                }
                                    .into_any()
                            }
                        }}
                    </div>
                }
                    .into_any(),
                SourceKind::Paste => view! {
                    <div class="patch-paste">
                        <div class="row">
                            <label class="grow" for="patch-paste-text">{move || t("patch.paste_label")}</label>
                            <button type="button" class="btn sm" on:click=paste>
                                <Icon name="paperclip" />
                                {move || t("patch.paste_button")}
                            </button>
                        </div>
                        <textarea
                            id="patch-paste-text"
                            class="input mono patch-textarea"
                            rows="10"
                            spellcheck="false"
                            placeholder="From 1a2b3c… / diff --git a/… b/…"
                            prop:value=move || text.get()
                            on:input=move |e| text.set(event_target_value(&e))
                        ></textarea>
                    </div>
                }
                    .into_any(),
            }}
        }
        .into_any()
    };

    let review = move || {
        view! {
            {move || match (preview.loading.get(), preview.data.get(), preview.error.get()) {
                (_, _, Some(e)) => view! { <Callout kind="danger">{e.message}</Callout> }.into_any(),
                (_, Some(Some(p)), None) => preview_view(p, mode).into_any(),
                _ => view! {
                    <div class="row muted"><span class="spinner"></span>{move || t("patch.loading")}</div>
                }
                    .into_any(),
            }}
        }
        .into_any()
    };

    let confirm = move || {
        let (files, add, del) = current().map(|p| totals(&p)).unwrap_or_default();
        let commits = current().map_or(0, |p| p.commits.len());
        view! {
            <ul class="summary-list patch-summary">
                <li>
                    {move || t("patch.import_mode")} " "
                    <strong>{move || mode_label(mode.get())}</strong>
                </li>
                {(mode.get_untracked() == PatchApplyModeDto::Am).then(|| view! {
                    <li>{move || t("patch.import_commits")} " " <strong>{commits}</strong></li>
                })}
                <li>
                    {move || t("patch.import_files")} " " <strong>{files}</strong> " "
                    <span class="patch-add">{format!("+{add}")}</span> " "
                    <span class="patch-del">{format!("−{del}")}</span>
                </li>
            </ul>
            <CommandPreview>{command}</CommandPreview>
            <Callout kind="warn">
                {move || match mode.get() {
                    PatchApplyModeDto::Am => t("patch.confirm_am"),
                    PatchApplyModeDto::Apply => t("patch.confirm_apply"),
                }}
            </Callout>
        }
        .into_any()
    };

    let body = move || match step.get() {
        0 => origin(),
        1 => review(),
        _ => confirm(),
    };
    let next_disabled = Signal::derive(move || {
        busy.get()
            || match step.get() {
                0 => !source_ready(&source.get()),
                1 => !can_apply(),
                _ => false,
            }
    });

    view! {
        <Wizard
            title=move || t("patch.import_title")
            steps=vec![ts("patch.step_source"), ts("wizard.step_review"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| {
                if step.get_untracked() < 2 {
                    step.update(|s| *s += 1);
                } else {
                    execute();
                }
            }
            next_disabled=next_disabled
            next_danger=Signal::derive(move || step.get() == 2)
            next_label=Signal::derive(move || {
                Some(if step.get() < 2 { t("common.next") } else { t("patch.import_button") })
            })
            busy=Signal::derive(move || busy.get())
        >
            <div class="patch-wizard">{body}</div>
        </Wizard>
    }
}

fn mode_label(mode: PatchApplyModeDto) -> String {
    match mode {
        PatchApplyModeDto::Am => t("patch.mode_am"),
        PatchApplyModeDto::Apply => t("patch.mode_apply"),
    }
}

fn preview_view(p: PatchPreviewDto, mode: RwSignal<PatchApplyModeDto>) -> impl IntoView {
    let check = if p.applies {
        view! { <Callout kind="patch-ok">{move || t("patch.check_ok")}</Callout> }.into_any()
    } else {
        let files = p.conflicting_files.join(", ");
        let detail = p.check_message.clone().unwrap_or_default();
        view! {
            <Callout kind="warn">
                <strong>{move || t("patch.check_conflicts")}</strong>
                {(!files.is_empty()).then(|| view! { <div class="mono patch-conflicts">{files.clone()}</div> })}
                <details class="patch-check-detail">
                    <summary>{move || t("patch.check_detail")}</summary>
                    <pre class="mono">{detail}</pre>
                </details>
            </Callout>
        }
        .into_any()
    };
    let am_ok = mode_available(&p, PatchApplyModeDto::Am);
    let apply_ok = mode_available(&p, PatchApplyModeDto::Apply);
    let commits = p.commits.clone();
    let files = p.files.clone();
    view! {
        {check}
        {(!commits.is_empty()).then(|| view! {
            <div class="preview-block">
                <div class="preview-title">
                    {move || t("patch.import_commits")}
                    <span class="badge">{commits.len()}</span>
                </div>
                <ul class="patch-commit-list">{commits.into_iter().map(commit_row).collect_view()}</ul>
            </div>
        })}
        <div class="preview-block">
            <div class="preview-title">
                {move || t("patch.import_files")}
                <span class="badge">{files.len()}</span>
            </div>
            <ul class="patch-file-stats">{files.into_iter().map(file_row).collect_view()}</ul>
        </div>
        <div class="choice-list" role="radiogroup" aria-label=move || t("patch.import_mode")>
            <ModeChoice mode=mode value=PatchApplyModeDto::Am enabled=am_ok />
            <ModeChoice mode=mode value=PatchApplyModeDto::Apply enabled=apply_ok />
        </div>
    }
}

#[component]
fn ModeChoice(
    mode: RwSignal<PatchApplyModeDto>,
    value: PatchApplyModeDto,
    enabled: bool,
) -> impl IntoView {
    let checked = move || mode.get() == value;
    let help = move || match (value, enabled) {
        (PatchApplyModeDto::Am, true) => t("patch.mode_am_help"),
        (PatchApplyModeDto::Am, false) => t("patch.mode_am_disabled"),
        (PatchApplyModeDto::Apply, true) => t("patch.mode_apply_help"),
        (PatchApplyModeDto::Apply, false) => t("patch.mode_apply_disabled"),
    };
    view! {
        <button
            type="button"
            class=move || if checked() { "choice selected" } else { "choice" }
            role="radio"
            aria-checked=move || if checked() { "true" } else { "false" }
            aria-disabled=if enabled { "false" } else { "true" }
            disabled=!enabled
            on:click=move |_| mode.set(value)
        >
            <span class="choice-head"><span class="choice-dot" />{move || mode_label(value)}</span>
            <span class="muted">{help}</span>
        </button>
    }
}

fn commit_row(c: PatchCommitDto) -> impl IntoView {
    view! {
        <li class="patch-commit">
            <div class="row">
                <strong class="grow ellipsis">{c.subject.clone()}</strong>
                <span class="muted">{tp("patch.files_count_one", "patch.files_count_many", c.files.len())}</span>
            </div>
            <div class="muted patch-author">
                {c.author_name.clone()} " <" {c.author_email.clone()} ">"
                {(!c.date.is_empty()).then(|| format!(" · {}", c.date))}
            </div>
        </li>
    }
}

fn file_row(f: PatchFileDto) -> impl IntoView {
    view! {
        <li class="row">
            <span class="mono grow ellipsis" title=f.path.clone()>{f.path.clone()}</span>
            {if f.binary {
                view! { <span class="badge">{move || t("patch.binary")}</span> }.into_any()
            } else {
                view! {
                    <span class="patch-add">{format!("+{}", f.additions)}</span>
                    <span class="patch-del">{format!("−{}", f.deletions)}</span>
                }
                    .into_any()
            }}
        </li>
    }
}

/// Texto del portapapeles (puede no estar permitido; entonces `None`).
async fn read_clipboard() -> Option<String> {
    let window = web_sys::window()?;
    let promise = window.navigator().clipboard().read_text();
    wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .ok()?
        .as_string()
}
