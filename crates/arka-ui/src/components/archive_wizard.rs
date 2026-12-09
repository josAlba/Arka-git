//! F-38.1: wizard «Archivar…» de una rama, tag o commit (`git archive` a ZIP o tar.gz).
//!
//! Paso 1: formato, carpeta de destino (diálogo nativo), nombre, prefijo y exclusiones.
//! Paso 2: resumen con el comando equivalente y confirmación. Al terminar muestra la ruta y el
//! tamaño resultante con «Mostrar en la carpeta». El comprimido nunca incluye `.git`.

use arka_contract::{ArchiveFormatDto, ArchiveRef, ArchiveResultDto, PickDirectory, ShowInFolder};
use leptos::prelude::*;

use crate::archive_notes::{
    archive_command, join_path, parse_excludes, rename_for_format, suggest_archive_name,
};
use crate::components::ui::{Callout, CommandPreview, Field, Toggle, Wizard};
use crate::format::{basename, format_size};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

fn format_label(f: ArchiveFormatDto) -> &'static str {
    match f {
        ArchiveFormatDto::Zip => "ZIP",
        ArchiveFormatDto::TarGz => "tar.gz",
    }
}

#[component]
pub fn ArchiveWizard(
    repo: String,
    /// Rama, tag o commit a archivar.
    reference: String,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let repo_name = basename(repo.trim_end_matches(['/', '\\'])).to_string();
    let display_ref = if reference.len() == 40 && reference.chars().all(|c| c.is_ascii_hexdigit()) {
        reference.chars().take(7).collect::<String>()
    } else {
        reference.clone()
    };
    let repo = StoredValue::new(repo);
    let reference = StoredValue::new(reference);
    let display_ref = StoredValue::new(display_ref);
    let step = RwSignal::new(0usize);
    let format = RwSignal::new(ArchiveFormatDto::Zip);
    let directory = RwSignal::new(String::new());
    let file_name = RwSignal::new(suggest_archive_name(
        &repo_name,
        &display_ref.get_value(),
        ArchiveFormatDto::Zip,
    ));
    let prefix = RwSignal::new(String::new());
    let excludes_text = RwSignal::new(String::new());
    let overwrite = RwSignal::new(false);
    let exists = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let result = RwSignal::new(None::<ArchiveResultDto>);

    let set_format = move |f: ArchiveFormatDto| {
        format.set(f);
        file_name.update(|n| *n = rename_for_format(n, f));
    };
    let pick = move |_| {
        spawn(async move {
            if let Ok(Some(dir)) = call(PickDirectory {
                title: Some(t("archive.pick_title")),
            })
            .await
            {
                directory.try_set(dir);
                exists.try_set(false);
            }
        });
    };
    let name_ok = move || {
        let n = file_name.get();
        let n = n.trim();
        !n.is_empty() && !n.contains(['/', '\\']) && !n.starts_with('-')
    };
    let can_continue = move || !directory.get().trim().is_empty() && name_ok();
    let output = move || join_path(&directory.get(), file_name.get().trim());
    let command = move || {
        archive_command(
            &display_ref.get_value(),
            format.get(),
            &prefix.get(),
            &output(),
            &parse_excludes(&excludes_text.get()),
        )
    };

    let execute = move || {
        busy.set(true);
        let msg = ArchiveRef {
            repo: repo.get_value(),
            reference: reference.get_value(),
            format: format.get_untracked(),
            prefix: prefix.get_untracked(),
            directory: directory.get_untracked(),
            file_name: file_name.get_untracked().trim().to_string(),
            excludes: parse_excludes(&excludes_text.get_untracked()),
            overwrite: overwrite.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(out) => {
                    store.success(
                        t("archive.done"),
                        Some(tf(
                            "archive.done_detail",
                            &[("size", format_size(out.size_bytes))],
                        )),
                    );
                    result.try_set(Some(out));
                    step.try_set(2);
                }
                Err(e) if e.code == "archive.exists" => {
                    exists.try_set(true);
                }
                Err(e) => store.report(&e, &t("archive.failed")),
            }
            busy.try_set(false);
        });
    };

    let options = move || {
        view! {
            <p class="muted archive-intro">
                {move || tf("archive.intro", &[("ref", display_ref.get_value())])}
            </p>
            <div class="choice-list archive-formats" role="radiogroup" aria-label=move || t("archive.format")>
                {[ArchiveFormatDto::Zip, ArchiveFormatDto::TarGz]
                    .into_iter()
                    .map(|f| {
                        let checked = move || format.get() == f;
                        view! {
                            <button
                                type="button"
                                class=move || if checked() { "choice archive-format selected" } else { "choice archive-format" }
                                role="radio"
                                aria-checked=move || checked().to_string()
                                on:click=move |_| set_format(f)
                            >
                                <span class="choice-head">
                                    <span class="choice-dot" />
                                    {format_label(f)}
                                </span>
                                <span class="muted">
                                    {move || match f {
                                        ArchiveFormatDto::Zip => t("archive.zip_hint"),
                                        ArchiveFormatDto::TarGz => t("archive.targz_hint"),
                                    }}
                                </span>
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <Field label=move || t("archive.destination")>
                <div class="row archive-destination">
                    <input
                        class="input mono grow"
                        readonly=true
                        aria-label=move || t("archive.destination")
                        placeholder=move || t("archive.destination_placeholder")
                        prop:value=move || directory.get()
                    />
                    <button class="btn archive-pick" type="button" on:click=pick>
                        <Icon name="folder" />
                        {move || format!(" {}", t("archive.pick"))}
                    </button>
                </div>
            </Field>
            <Field
                label=move || t("archive.file_name")
                error=Signal::derive(move || (!name_ok()).then(|| t("archive.file_name_invalid")))
            >
                <input
                    class="input mono archive-name"
                    aria-label=move || t("archive.file_name")
                    prop:value=move || file_name.get()
                    on:input=move |e| {
                        file_name.set(event_target_value(&e));
                        exists.set(false);
                    }
                />
            </Field>
            <Field
                label=move || t("archive.prefix")
                help=move || t("archive.prefix_hint")
            >
                <input
                    class="input mono archive-prefix"
                    aria-label=move || t("archive.prefix")
                    placeholder=move || format!("{}/", basename(&repo.get_value()))
                    prop:value=move || prefix.get()
                    on:input=move |e| prefix.set(event_target_value(&e))
                />
            </Field>
            <Field
                label=move || t("archive.excludes")
                help=move || t("archive.excludes_hint")
            >
                <textarea
                    class="textarea mono archive-excludes"
                    rows="3"
                    aria-label=move || t("archive.excludes")
                    placeholder="target/\n*.log"
                    prop:value=move || excludes_text.get()
                    on:input=move |e| excludes_text.set(event_target_value(&e))
                ></textarea>
            </Field>
        }
    };

    let summary = move || {
        let excludes = parse_excludes(&excludes_text.get());
        view! {
            <ul class="summary-list archive-summary">
                <li>{move || tf("archive.summary_ref", &[("ref", display_ref.get_value())])}</li>
                <li>{move || tf("archive.summary_format", &[("format", format_label(format.get()).to_string())])}</li>
                <li class="mono archive-output">{output()}</li>
                <li>
                    {move || {
                        let p = prefix.get();
                        let p = p.trim().trim_matches('/');
                        if p.is_empty() { t("archive.summary_no_prefix") } else { tf("archive.summary_prefix", &[("prefix", format!("{p}/"))]) }
                    }}
                </li>
                <li>
                    {if excludes.is_empty() {
                        t("archive.summary_no_excludes")
                    } else {
                        tf("archive.summary_excludes", &[("list", excludes.join(", "))])
                    }}
                </li>
            </ul>
            <CommandPreview>{command()}</CommandPreview>
            <Callout kind="info">{move || t("archive.no_git")}</Callout>
            <Show when=move || exists.get()>
                <div class="archive-exists">
                    <Callout kind="warn">{move || t("archive.exists")}</Callout>
                    <Toggle
                        checked=Signal::derive(move || overwrite.get())
                        on_change=Callback::new(move |v| overwrite.set(v))
                        label=Signal::derive(move || t("archive.overwrite"))
                    />
                </div>
            </Show>
        }
    };

    let done = move || {
        result.get().map(|out| {
            let path = out.path.clone();
            view! {
                <div class="archive-result" role="status">
                    <span class="archive-result-icon"><Icon name="check" /></span>
                    <div class="grow">
                        <strong>{move || t("archive.done")}</strong>
                        <div class="mono archive-result-path">{out.path.clone()}</div>
                        <div class="archive-size">
                            {tf("archive.size", &[("size", format_size(out.size_bytes))])}
                        </div>
                    </div>
                </div>
                <div class="row archive-result-actions">
                    <button
                        class="btn archive-reveal"
                        type="button"
                        on:click=move |_| {
                            let path = path.clone();
                            spawn(async move {
                                if let Err(e) = call(ShowInFolder { path }).await {
                                    store.report(&e, &t("archive.reveal_failed"));
                                }
                            });
                        }
                    >
                        <Icon name="folder" />
                        {move || format!(" {}", t("archive.reveal"))}
                    </button>
                    <span class="grow"></span>
                    <button class="btn primary" type="button" on:click=move |_| on_close.run(())>
                        {move || t("common.close")}
                    </button>
                </div>
            }
        })
    };

    view! {
        <Wizard
            title=Signal::derive(move || tf("archive.title", &[("ref", display_ref.get_value())]))
            steps=vec![ts("archive.step_options"), ts("wizard.step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| if step.get_untracked() == 0 { step.set(1) } else { execute() }
            next_disabled=Signal::derive(move || {
                (step.get() == 0 && !can_continue()) || (step.get() == 1 && exists.get() && !overwrite.get())
            })
            next_label=Signal::derive(move || (step.get() == 1).then(|| t("archive.confirm")))
            busy=Signal::derive(move || busy.get())
            hide_footer=Signal::derive(move || step.get() == 2)
        >
            <div class="archive-wizard">
                {move || match step.get() {
                    0 => options().into_any(),
                    1 => summary().into_any(),
                    _ => done().into_any(),
                }}
            </div>
        </Wizard>
    }
}
