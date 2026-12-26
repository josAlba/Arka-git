//! F-27.3–F-27.5: editor de `.gitignore` / `.gitattributes`, archivos con seguimiento que ya se
//! ignoran (con asistente para dejar de seguirlos) y enlace a la documentación de patrones.

use std::collections::HashMap;

use arka_contract::{
    OpenExternal, RulePreviewDto, SaveRulesFile, TrackedIgnoredDto, UntrackPaths, VcRulesFile,
    VcRulesPreview, VcTrackedIgnored,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Dialog, Wizard};
use crate::format::{is_gitattributes, rule_line_class, untrack_command};
use crate::i18n::{t, tf, tp, tpf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::load_gate::LoadGate;
use crate::store::Store;
use crate::util::{spawn, use_async};

/// Documentación oficial del formato de patrones.
pub const GITIGNORE_DOCS_URL: &str = "https://git-scm.com/docs/gitignore#_pattern_format";
const GITATTRIBUTES_DOCS_URL: &str = "https://git-scm.com/docs/gitattributes";

/// F-27.5: enlace a la documentación de patrones (se abre en el navegador del sistema).
#[component]
pub fn DocsLink(#[prop(optional)] attributes: bool) -> impl IntoView {
    let url = if attributes {
        GITATTRIBUTES_DOCS_URL
    } else {
        GITIGNORE_DOCS_URL
    };
    view! {
        <button
            type="button"
            class="btn ghost sm rules-docs-link"
            title=url
            on:click=move |_| {
                spawn(async move {
                    let _ = call(OpenExternal { url: url.into() }).await;
                });
            }
        >
            <Icon name="external" />
            {move || format!(" {}", t("rules.docs"))}
        </button>
    }
}

/// F-27.3/F-27.4: editor de reglas con vista previa y archivos con seguimiento ignorados.
#[component]
pub fn RulesEditor(
    repo: String,
    #[prop(optional, into)] file: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let file_input = RwSignal::new(file.unwrap_or_else(|| ".gitignore".into()));
    let file = RwSignal::new(file_input.get_untracked());
    let content = RwSignal::new(String::new());
    let saved = RwSignal::new(None::<String>);
    let exists = RwSignal::new(true);
    let busy = RwSignal::new(false);
    let load_error = RwSignal::new(None::<String>);
    // Hasta que llega el archivo elegido, el texto a la vista es de otro: no se puede guardar.
    let loaded = RwSignal::new(false);
    let gate = StoredValue::new(LoadGate::<String>::default());
    let preview = RwSignal::new(None::<Vec<RulePreviewDto>>);
    let previewing = RwSignal::new(false);
    let untrack = RwSignal::new(None::<Vec<String>>);
    let selected = RwSignal::new(Vec::<String>::new());

    // Carga el archivo elegido (o lo deja vacío si no existe: guardarlo lo crea).
    Effect::new(move |_| {
        let target = file.get();
        load_error.set(None);
        preview.set(None);
        let Some(ticket) = gate.try_update_value(|g| g.begin(target.clone())) else {
            return;
        };
        loaded.set(false);
        if ticket.clear {
            content.set(String::new());
            saved.set(None);
        }
        spawn(async move {
            let result = call(VcRulesFile {
                repo: repo.get_value(),
                file: target,
            })
            .await;
            if gate.try_with_value(|g| g.accepts(ticket.id)) != Some(true) {
                return;
            }
            match result {
                Ok(f) => {
                    loaded.try_set(true);
                    content.try_set(f.content.clone());
                    saved.try_set(Some(f.content));
                    exists.try_set(f.exists);
                    file_input.try_set(f.file);
                }
                Err(e) => {
                    load_error.try_set(Some(e.message));
                    saved.try_set(None);
                }
            }
        });
    });

    let tracked = use_async(move || {
        call(VcTrackedIgnored {
            repo: repo.get_value(),
        })
    });
    Effect::new(move |_| {
        if let Some(t) = tracked.data.get() {
            selected.set(t.paths.clone());
        }
    });

    let dirty = move || saved.with(|s| s.as_deref() != Some(content.get().as_str()));
    let attributes = move || is_gitattributes(&file.get());

    let open = move |name: String| {
        file_input.set(name.clone());
        file.set(name);
    };

    let run_preview = move || {
        previewing.set(true);
        let msg = VcRulesPreview {
            repo: repo.get_value(),
            file: file.get_untracked(),
            content: content.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(p) => {
                    preview.try_set(Some(p));
                }
                Err(e) => store.report(&e, &t("rules.preview_failed")),
            }
            previewing.try_set(false);
        });
    };

    let save = move || {
        busy.set(true);
        let target = file.get_untracked();
        let text = content.get_untracked();
        let msg = SaveRulesFile {
            repo: repo.get_value(),
            file: target.clone(),
            content: text.clone(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(tf("rules.saved", &[("file", target)]), None);
                    saved.try_set(Some(text));
                    exists.try_set(true);
                    tracked.reload();
                    on_changed.try_run(());
                }
                Err(e) => store.report(&e, &t("rules.save_failed")),
            }
            busy.try_set(false);
        });
    };

    // Resaltado simple línea a línea con las coincidencias de la última vista previa.
    let highlighted = move || {
        let attrs = attributes();
        let by_line: HashMap<u32, RulePreviewDto> = preview
            .get()
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.line, r))
            .collect();
        content.with(|text| {
            text.lines()
                .enumerate()
                .map(|(i, line)| {
                    let number = (i + 1) as u32;
                    let class = format!("rules-line {}", rule_line_class(line, attrs));
                    let matches = by_line.get(&number).cloned().map(|r| {
                        let count = if r.more {
                            format!("{}+", r.matches.len())
                        } else {
                            r.matches.len().to_string()
                        };
                        let label = tpf(
                            "rules.matches_one",
                            "rules.matches_many",
                            r.matches.len(),
                            &[("count", count)],
                        );
                        let files = r.matches.clone();
                        view! {
                            <details class="rules-matches">
                                <summary class="badge">{label}</summary>
                                <ul>
                                    {files
                                        .into_iter()
                                        .map(|f| view! { <li class="mono ellipsis">{f}</li> })
                                        .collect_view()}
                                </ul>
                            </details>
                        }
                    });
                    view! {
                        <li class=class>
                            <span class="rules-num">{number}</span>
                            <span class="rules-text mono">{line.to_string()}</span>
                            {matches}
                        </li>
                    }
                })
                .collect_view()
        })
    };

    let tracked_section = move || {
        let error = tracked
            .error
            .get()
            .map(|e| view! { <Callout kind="danger">{e.message}</Callout> });
        let body = tracked.data.get().map(|TrackedIgnoredDto { paths, more }| {
            if paths.is_empty() {
                return view! { <p class="muted rules-tracked-empty">{move || t("rules.tracked_none")}</p> }
                    .into_any();
            }
            let count = paths.len();
            view! {
                <Callout kind="warn">{tp("rules.tracked_found_one", "rules.tracked_found_many", count)}</Callout>
                <ul class="rules-tracked-list">
                    {paths
                        .into_iter()
                        .map(|p| {
                            let key = p.clone();
                            let key2 = p.clone();
                            view! {
                                <li>
                                    <label class="toggle">
                                        <input
                                            type="checkbox"
                                            prop:checked=move || selected.with(|s| s.contains(&key))
                                            on:change=move |e| {
                                                let on = event_target_checked(&e);
                                                selected.update(|s| {
                                                    s.retain(|x| x != &key2);
                                                    if on {
                                                        s.push(key2.clone());
                                                    }
                                                });
                                            }
                                        />
                                        <span class="mono ellipsis">{p}</span>
                                    </label>
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
                {more.then(|| view! { <p class="muted">{move || t("rules.tracked_more")}</p> })}
                <div class="row">
                    <button
                        type="button"
                        class="btn danger sm rules-untrack"
                        disabled=move || selected.with(Vec::is_empty)
                        on:click=move |_| untrack.set(Some(selected.get_untracked()))
                    >
                        {move || t("rules.untrack")}
                    </button>
                </div>
            }
            .into_any()
        });
        view! { {error} {body} }
    };

    let title = Signal::derive(move || tf("rules.title", &[("file", file.get())]));

    view! {
        <Dialog title=title on_close=on_close width=980>
            <div class="rules-editor">
                <div class="rules-file-row">
                    <button
                        type="button"
                        class="btn sm"
                        class:active=move || file.get() == ".gitignore"
                        on:click=move |_| open(".gitignore".into())
                    >
                        ".gitignore"
                    </button>
                    <button
                        type="button"
                        class="btn sm"
                        class:active=move || file.get() == ".gitattributes"
                        on:click=move |_| open(".gitattributes".into())
                    >
                        ".gitattributes"
                    </button>
                    <input
                        class="input mono grow rules-file-input"
                        aria-label=move || t("rules.file")
                        prop:value=move || file_input.get()
                        on:input=move |e| file_input.set(event_target_value(&e))
                        on:keydown=move |e| {
                            if e.key() == "Enter" {
                                file.set(file_input.get_untracked());
                            }
                        }
                    />
                    <button type="button" class="btn sm" on:click=move |_| file.set(file_input.get_untracked())>
                        {move || t("rules.open")}
                    </button>
                </div>
                {move || load_error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
                <Show when=move || !exists.get() && load_error.get().is_none()>
                    <div class="rules-new">
                        <Callout kind="info">{move || t("rules.new_file")}</Callout>
                    </div>
                </Show>
                <div class="rules-panes">
                    <textarea
                        class="input mono rules-textarea"
                        spellcheck="false"
                        aria-label=move || t("rules.content")
                        prop:value=move || content.get()
                        readonly=move || !loaded.get()
                        on:input=move |e| content.set(event_target_value(&e))
                    ></textarea>
                    <ol class="rules-highlight" aria-label=move || t("rules.highlight")>
                        {highlighted}
                    </ol>
                </div>
                <p class="muted rules-hint">{move || t("rules.exact_hint")}</p>
                <div class="row rules-actions">
                    <button
                        type="button"
                        class="btn sm rules-preview-btn"
                        disabled=move || previewing.get() || !loaded.get()
                        on:click=move |_| run_preview()
                    >
                        {move || t("rules.preview")}
                    </button>
                    {move || view! { <DocsLink attributes=attributes() /> }}
                    <div class="grow"></div>
                    <button
                        type="button"
                        class="btn primary rules-save"
                        disabled=move || busy.get() || !loaded.get() || (!dirty() && exists.get())
                        on:click=move |_| save()
                    >
                        {move || t("rules.save")}
                    </button>
                </div>
                <section class="rules-tracked" aria-labelledby="rules-tracked-title">
                    <h3 id="rules-tracked-title">{move || t("rules.tracked_title")}</h3>
                    {tracked_section}
                </section>
            </div>
        </Dialog>
        {move || {
            untrack
                .get()
                .map(|paths| {
                    view! {
                        <UntrackWizard
                            repo=repo.get_value()
                            paths=paths
                            on_close=move |()| untrack.set(None)
                            on_done=move |()| {
                                tracked.reload();
                                on_changed.run(());
                            }
                        />
                    }
                })
        }}
    }
}

/// F-27.4: deja de seguir los archivos elegidos (`git rm --cached`) tras resumen y confirmación.
#[component]
pub fn UntrackWizard(
    repo: String,
    paths: Vec<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let command = untrack_command(&paths);
    let count = paths.len();
    let repo = StoredValue::new(repo);
    let paths = StoredValue::new(paths);

    let execute = move || {
        busy.set(true);
        let msg = UntrackPaths {
            repo: repo.get_value(),
            paths: paths.get_value(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(
                        tp("rules.untracked_one", "rules.untracked_many", count),
                        None,
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("rules.untrack_failed")),
            }
            busy.try_set(false);
        });
    };

    view! {
        <Wizard
            title=Signal::derive(|| t("rules.untrack_title"))
            steps=vec![ts("wizard.step_confirm")]
            step=Signal::derive(|| 0usize)
            on_close=on_close
            on_next=move |()| execute()
            next_danger=Signal::derive(|| true)
            next_disabled=Signal::derive(move || busy.get())
            next_label=Signal::derive(|| Some(t("rules.untrack_confirm")))
            busy=Signal::derive(move || busy.get())
        >
            <div class="rules-untrack-summary">
                <p>{tp("rules.untrack_summary_one", "rules.untrack_summary_many", count)}</p>
                <ul class="rules-tracked-list">
                    {paths.get_value().into_iter().map(|p| view! { <li class="mono ellipsis">{p}</li> }).collect_view()}
                </ul>
                <CommandPreview>{command}</CommandPreview>
                <Callout kind="info">{move || t("rules.untrack_hint")}</Callout>
            </div>
        </Wizard>
    }
}
