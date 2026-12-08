//! F-27: ignorar un archivo o carpeta desde Cambios con vista previa y confirmación.

use arka_contract::{
    IgnoreKindDto, IgnorePath, IgnorePreviewDto, IgnoreTargetDto, VcIgnorePreview,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Toggle, Wizard};
use crate::i18n::{t, tf, ts};
use crate::ipc::call;
use crate::store::Store;
use crate::util::{spawn, use_async};

/// Opción elegida en el menú contextual de Cambios.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IgnoreChoice {
    pub kind: IgnoreKindDto,
    pub target: IgnoreTargetDto,
}

#[component]
pub fn IgnoreWizard(
    repo: String,
    path: String,
    choice: IgnoreChoice,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let path = StoredValue::new(path);
    let busy = RwSignal::new(false);
    let untrack = RwSignal::new(false);
    let preview = use_async(move || {
        call(VcIgnorePreview {
            repo: repo.get_value(),
            path: path.get_value(),
            kind: choice.kind,
            target: choice.target,
        })
    });
    let nothing_to_do = move || {
        preview.data.with(|p: &Option<IgnorePreviewDto>| {
            p.as_ref()
                .is_none_or(|p| p.already_present && !(p.tracked && untrack.get()))
        })
    };

    let execute = move || {
        busy.set(true);
        let msg = IgnorePath {
            repo: repo.get_value(),
            path: path.get_value(),
            kind: choice.kind,
            target: choice.target,
            untrack: untrack.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("ignore.done"), None);
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => store.report(&e, &t("ignore.failed")),
            }
            busy.try_set(false);
        });
    };

    let summary = move || {
        let error = preview
            .error
            .get()
            .map(|e| view! { <Callout kind="danger">{e.message}</Callout> });
        let body = preview.data.with(|p| {
            let Some(p) = p.clone() else {
                return view! { <div class="muted">{move || t("ignore.loading")}</div> }.into_any();
            };
            let file = p.file.clone();
            let affected = p.affected.clone();
            view! {
                <div class="ignore-summary">
                    <div class="ignore-target">
                        <span class="muted">{move || t("ignore.target")}</span>
                        <code class="ignore-file">{file}</code>
                    </div>
                    <span class="muted">{move || t("ignore.line")}</span>
                    <CommandPreview>{p.pattern.clone()}</CommandPreview>
                    {p.already_present
                        .then(|| view! { <Callout kind="info">{move || t("ignore.already_present")}</Callout> })}
                    {p.tracked
                        .then(|| {
                            let cmd = StoredValue::new(format!("git rm --cached -r -- {affected}"));
                            view! {
                                <Callout kind="warn">{move || t("ignore.tracked")}</Callout>
                                <Toggle
                                    checked=untrack
                                    on_change=move |v| untrack.set(v)
                                    label=move || t("ignore.untrack")
                                />
                                <Show when=move || untrack.get()>
                                    <CommandPreview>{cmd.get_value()}</CommandPreview>
                                    <div class="muted ignore-untrack-hint">{move || t("ignore.untrack_hint")}</div>
                                </Show>
                            }
                        })}
                </div>
            }
            .into_any()
        });
        view! { {error} {body} }
    };

    let title = move || match (choice.kind, choice.target) {
        (_, IgnoreTargetDto::Exclude) => t("ignore.title_exclude"),
        (IgnoreKindDto::Extension, _) => t("ignore.title_extension"),
        (IgnoreKindDto::Folder, _) => t("ignore.title_folder"),
        (IgnoreKindDto::File, _) => t("ignore.title_file"),
    };

    view! {
        <Wizard
            title=title
            steps=vec![ts("wizard.step_confirm")]
            step=Signal::derive(|| 0usize)
            on_close=on_close
            on_next=move |()| execute()
            next_disabled=Signal::derive(move || nothing_to_do() || busy.get())
            next_danger=Signal::derive(move || untrack.get())
            next_label=Signal::derive(move || {
                Some(if untrack.get() { t("ignore.confirm_untrack") } else { t("ignore.confirm") })
            })
            busy=Signal::derive(move || busy.get())
        >
            <p class="muted ignore-path">{move || tf("ignore.for_path", &[("path", path.get_value())])}</p>
            {summary}
        </Wizard>
    }
}
