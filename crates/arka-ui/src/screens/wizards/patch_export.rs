//! F-36.1: wizard «Exportar como parche…» (commit, rango o rama con `git format-patch`).

use arka_contract::{PatchCommitDto, PickDirectory, VcExportPatches, VcPatchExportPreview};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, tf, tp, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::patches::{ExportScope, export_command, export_range};
use crate::store::Store;
use crate::util::{spawn, use_async};

/// Commits que se listan en la vista previa antes de resumir «y N más».
const PREVIEW_ROWS: usize = 20;

#[component]
pub fn PatchExportWizard(
    repo: String,
    /// Commit sobre el que se abrió el menú contextual.
    commit: String,
    /// Rama local que apunta a ese commit, si la hay (se propone para «Rama»).
    #[prop(optional)]
    branch: Option<String>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let scope = RwSignal::new(ExportScope::Commit);
    let commit = RwSignal::new(commit);
    let from = RwSignal::new(String::new());
    let branch = RwSignal::new(branch.unwrap_or_default());
    let base = RwSignal::new("main".to_string());
    let single = RwSignal::new(true);
    let out_dir = RwSignal::new(String::new());
    let file_name = RwSignal::new(String::new());
    let busy = RwSignal::new(false);

    let range = Memo::new(move |_| {
        export_range(
            scope.get(),
            &commit.get(),
            &from.get(),
            &branch.get(),
            &base.get(),
        )
    });
    let preview = use_async(move || {
        let repo = path.get_value();
        let range = range.get();
        async move {
            match range {
                Some(range) => call(VcPatchExportPreview { repo, range }).await,
                None => Ok(Vec::new()),
            }
        }
    });
    let count = move || preview.data.with(|d| d.as_ref().map_or(0, Vec::len));
    let command = move || export_command(range.get().as_ref(), single.get(), &out_dir.get());

    let pick_dir = move |_| {
        spawn(async move {
            if let Ok(Some(dir)) = call(PickDirectory {
                title: Some(t("patch.export_pick_dir")),
            })
            .await
            {
                out_dir.set(dir);
            }
        });
    };

    let execute = move || {
        let Some(range) = range.get_untracked() else {
            return;
        };
        busy.set(true);
        let repo = path.get_value();
        let name = file_name.get_untracked();
        let msg = VcExportPatches {
            repo,
            range,
            out_dir: out_dir.get_untracked(),
            single_file: single.get_untracked(),
            file_name: (!name.trim().is_empty()).then_some(name),
        };
        spawn(async move {
            match call(msg).await {
                Ok(out) => {
                    let detail = match out.files.as_slice() {
                        [one] => one.clone(),
                        files => tf("patch.export_files", &[("n", files.len().to_string())]),
                    };
                    store.success(
                        tp(
                            "patch.export_done_one",
                            "patch.export_done_many",
                            out.commits as usize,
                        ),
                        Some(detail),
                    );
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("patch.export_failed")),
            }
            busy.try_set(false);
        });
    };

    let what = move || {
        view! {
            <div class="choice-list" role="radiogroup" aria-label=move || t("patch.export_scope")>
                {radio_choice(scope, ExportScope::Commit, || t("patch.scope_commit"), || t("patch.scope_commit_help"))}
                {radio_choice(scope, ExportScope::Range, || t("patch.scope_range"), || t("patch.scope_range_help"))}
                {radio_choice(scope, ExportScope::Branch, || t("patch.scope_branch"), || t("patch.scope_branch_help"))}
            </div>
            {move || match scope.get() {
                ExportScope::Commit => ().into_any(),
                ExportScope::Range => view! {
                    <div class="patch-range-fields">
                        <Field label=move || t("patch.range_from") help=move || t("patch.range_from_help")>
                            <input
                                class="input mono"
                                prop:value=move || from.get()
                                on:input=move |e| from.set(event_target_value(&e))
                                aria-label=move || t("patch.range_from")
                                placeholder="v1.0"
                            />
                        </Field>
                        <Field label=move || t("patch.range_to")>
                            <input
                                class="input mono"
                                prop:value=move || commit.get()
                                on:input=move |e| commit.set(event_target_value(&e))
                                aria-label=move || t("patch.range_to")
                            />
                        </Field>
                    </div>
                }
                    .into_any(),
                ExportScope::Branch => view! {
                    <div class="patch-range-fields">
                        <Field label=move || t("patch.branch_name")>
                            <input
                                class="input mono"
                                prop:value=move || branch.get()
                                on:input=move |e| branch.set(event_target_value(&e))
                                aria-label=move || t("patch.branch_name")
                                placeholder="feature/x"
                            />
                        </Field>
                        <Field label=move || t("patch.branch_base") help=move || t("patch.branch_base_help")>
                            <input
                                class="input mono"
                                prop:value=move || base.get()
                                on:input=move |e| base.set(event_target_value(&e))
                                aria-label=move || t("patch.branch_base")
                            />
                        </Field>
                    </div>
                }
                    .into_any(),
            }}
            <div class="preview-block patch-commits" aria-live="polite">
                <div class="preview-title">
                    {move || t("patch.export_commits")}
                    <span class="badge">{count}</span>
                </div>
                {move || match (preview.data.get(), preview.error.get()) {
                    (_, Some(e)) => view! { <Callout kind="danger">{e.message}</Callout> }.into_any(),
                    (Some(list), None) if list.is_empty() => view! {
                        <div class="muted">{move || t("patch.export_empty")}</div>
                    }
                        .into_any(),
                    (Some(list), None) => commit_rows(list),
                    (None, None) => view! {
                        <div class="row muted"><span class="spinner"></span>{move || t("patch.loading")}</div>
                    }
                        .into_any(),
                }}
            </div>
        }
        .into_any()
    };

    let destination = move || {
        view! {
            <div class="choice-list" role="radiogroup" aria-label=move || t("patch.export_format")>
                {radio_choice(single, true, || t("patch.format_single"), || t("patch.format_single_help"))}
                {radio_choice(single, false, || t("patch.format_series"), || t("patch.format_series_help"))}
            </div>
            <Field label=move || t("patch.export_dir")>
                <div class="row patch-dir">
                    <input
                        class="input mono grow"
                        readonly=true
                        prop:value=move || out_dir.get()
                        placeholder=move || t("patch.export_dir_empty")
                        aria-label=move || t("patch.export_dir")
                    />
                    <button type="button" class="btn sm" on:click=pick_dir>
                        <Icon name="folder" />
                        {move || t("patch.export_pick_dir")}
                    </button>
                </div>
            </Field>
            {move || {
                single.get().then(|| view! {
                    <Field label=move || t("patch.export_name") help=move || t("patch.export_name_help")>
                        <input
                            class="input mono"
                            prop:value=move || file_name.get()
                            on:input=move |e| file_name.set(event_target_value(&e))
                            placeholder=move || t("patch.export_name_auto")
                            aria-label=move || t("patch.export_name")
                        />
                    </Field>
                })
            }}
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    let confirm = move || {
        view! {
            <ul class="summary-list patch-summary">
                <li>{move || t("patch.export_commits")} " " <strong>{count}</strong></li>
                <li>
                    {move || t("patch.export_format")} " "
                    <strong>{move || if single.get() { t("patch.format_single") } else { t("patch.format_series") }}</strong>
                </li>
                <li>{move || t("patch.export_dir")} " " <strong class="mono">{move || out_dir.get()}</strong></li>
            </ul>
            <CommandPreview>{command}</CommandPreview>
            <Callout kind="info">{move || t("patch.export_safe")}</Callout>
        }
        .into_any()
    };

    let body = move || match step.get() {
        0 => what(),
        1 => destination(),
        _ => confirm(),
    };
    let next_disabled = Signal::derive(move || {
        busy.get()
            || match step.get() {
                0 => range.get().is_none() || count() == 0,
                1 => out_dir.with(|d| d.trim().is_empty()),
                _ => false,
            }
    });

    view! {
        <Wizard
            title=move || t("patch.export_title")
            steps=vec![ts("patch.step_what"), ts("patch.step_destination"), ts("wizard.step_confirm")]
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
            next_label=Signal::derive(move || {
                Some(if step.get() < 2 { t("common.next") } else { t("patch.export_button") })
            })
            busy=Signal::derive(move || busy.get())
        >
            <div class="patch-wizard">{body}</div>
        </Wizard>
    }
}

/// Opción de un `radiogroup` con el estilo `choice` del sistema de diseño.
pub(crate) fn radio_choice<T>(
    selected: RwSignal<T>,
    value: T,
    label: fn() -> String,
    help: fn() -> String,
) -> impl IntoView
where
    T: PartialEq + Copy + Send + Sync + 'static,
{
    let checked = move || selected.get() == value;
    view! {
        <button
            type="button"
            class=move || if checked() { "choice selected" } else { "choice" }
            role="radio"
            aria-checked=move || if checked() { "true" } else { "false" }
            on:click=move |_| selected.set(value)
        >
            <span class="choice-head"><span class="choice-dot" />{label}</span>
            <span class="muted">{help}</span>
        </button>
    }
}

fn commit_rows(list: Vec<PatchCommitDto>) -> AnyView {
    let extra = list.len().saturating_sub(PREVIEW_ROWS);
    view! {
        <ul class="patch-commit-list">
            {list
                .into_iter()
                .take(PREVIEW_ROWS)
                .map(|c| {
                    let hash = c.hash.clone().unwrap_or_default();
                    view! {
                        <li class="patch-commit">
                            <span class="mono muted" title=hash.clone()>{hash.chars().take(7).collect::<String>()}</span>
                            <strong class="grow ellipsis">{c.subject.clone()}</strong>
                            <span class="muted">{c.author_name.clone()}</span>
                        </li>
                    }
                })
                .collect_view()}
        </ul>
        {(extra > 0).then(|| view! {
            <div class="muted">{tf("patch.more_commits", &[("n", extra.to_string())])}</div>
        })}
    }
    .into_any()
}
