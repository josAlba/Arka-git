//! F-38.2/F-38.3: nota del commit en el detalle del Historial y wizards para añadir, editar o
//! eliminar notas (`refs/notes/commits`). Las notas no crean commits en la rama y no se suben con
//! el push normal: se avisa en cada edición.

use arka_contract::{RemoveCommitNote, SetCommitNote, VcCommitNote};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

fn short(hash: &str) -> String {
    hash.chars().take(7).collect()
}

/// Sección «Nota» del detalle de commit (indicador, contenido y acciones).
#[component]
pub fn CommitNotes(repo: String, #[prop(into)] hash: Signal<String>) -> impl IntoView {
    let repo = StoredValue::new(repo);
    let note = RwSignal::new(None::<String>);
    let loaded = RwSignal::new(false);
    let editing = RwSignal::new(false);
    let removing = RwSignal::new(false);
    let tick = RwSignal::new(0u32);
    let seq = StoredValue::new(0u64);
    Effect::new(move |_| {
        tick.track();
        let current = hash.get();
        let id = seq.with_value(|n| n + 1);
        seq.set_value(id);
        loaded.set(false);
        let repo = repo.get_value();
        spawn(async move {
            let result = call(VcCommitNote {
                repo,
                hash: current,
            })
            .await;
            if seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            // Sin notas o con error de lectura, la sección ofrece «Añadir nota».
            note.try_set(result.ok().flatten());
            loaded.try_set(true);
        });
    });
    let reload = Callback::new(move |()| tick.update(|n| *n += 1));

    view! {
        <section class="commit-note" aria-label=move || t("notes.section")>
            <div class="commit-note-head">
                <span class="icon"><Icon name="note" /></span>
                <strong>{move || t("notes.section")}</strong>
                {move || {
                    note.with(Option::is_some)
                        .then(|| view! { <span class="badge commit-note-badge">{move || t("notes.has_note")}</span> })
                }}
                <span class="grow"></span>
                {move || {
                    let has = note.with(Option::is_some);
                    loaded.get().then(|| {
                        view! {
                            <button
                                class="btn ghost sm commit-note-edit"
                                type="button"
                                on:click=move |_| editing.set(true)
                            >
                                <Icon name=if has { "pencil" } else { "plus" } />
                                {move || format!(" {}", if has { t("notes.edit") } else { t("notes.add") })}
                            </button>
                            {has.then(|| view! {
                                <button
                                    class="btn ghost sm commit-note-remove"
                                    type="button"
                                    aria-label=move || t("notes.remove")
                                    title=move || t("notes.remove")
                                    on:click=move |_| removing.set(true)
                                >
                                    <Icon name="trash" />
                                </button>
                            })}
                        }
                    })
                }}
            </div>
            {move || match note.get() {
                Some(text) => view! { <pre class="commit-note-body">{text}</pre> }.into_any(),
                None => view! {
                    <p class="muted commit-note-empty">
                        {move || if loaded.get() { t("notes.none") } else { t("notes.loading") }}
                    </p>
                }
                .into_any(),
            }}
        </section>
        {move || {
            editing.get().then(|| {
                view! {
                    <NoteEditorWizard
                        repo=repo.get_value()
                        hash=hash.get_untracked()
                        initial=note.get_untracked().unwrap_or_default()
                        on_close=move |()| editing.set(false)
                        on_done=reload
                    />
                }
            })
        }}
        {move || {
            removing.get().then(|| {
                view! {
                    <RemoveNoteWizard
                        repo=repo.get_value()
                        hash=hash.get_untracked()
                        note=note.get_untracked().unwrap_or_default()
                        on_close=move |()| removing.set(false)
                        on_done=reload
                    />
                }
            })
        }}
    }
}

/// F-38.3: añadir o editar la nota de un commit con confirmación.
#[component]
pub fn NoteEditorWizard(
    repo: String,
    hash: String,
    #[prop(into)] initial: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let editing = !initial.trim().is_empty();
    let repo = StoredValue::new(repo);
    let hash = StoredValue::new(hash);
    let text = RwSignal::new(initial);
    let step = RwSignal::new(0usize);
    let busy = RwSignal::new(false);
    let valid = move || !text.get().trim().is_empty();

    let execute = move || {
        busy.set(true);
        let msg = SetCommitNote {
            repo: repo.get_value(),
            hash: hash.get_value(),
            text: text.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("notes.saved"), Some(t("notes.not_pushed")));
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("notes.save_failed")),
            }
            busy.try_set(false);
        });
    };

    view! {
        <Wizard
            title=Signal::derive(move || {
                let args = [("hash", short(&hash.get_value()))];
                if editing { tf("notes.edit_title", &args) } else { tf("notes.add_title", &args) }
            })
            steps=vec![ts("notes.step_write"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| if step.get_untracked() == 0 { step.set(1) } else { execute() }
            next_disabled=Signal::derive(move || !valid())
            next_label=Signal::derive(move || (step.get() == 1).then(|| t("notes.save")))
            busy=Signal::derive(move || busy.get())
        >
            <div class="note-editor">
                <Show
                    when=move || step.get() == 0
                    fallback=move || {
                        view! {
                            <p>{move || tf("notes.confirm_intro", &[("hash", short(&hash.get_value()))])}</p>
                            <pre class="commit-note-body note-preview">{move || text.get().trim_end().to_string()}</pre>
                            <CommandPreview>
                                {move || format!("git notes add -f -F - {}", short(&hash.get_value()))}
                            </CommandPreview>
                            <Callout kind="info">{move || t("notes.no_commit")}</Callout>
                            <Callout kind="warn">{move || t("notes.not_pushed")}</Callout>
                        }
                    }
                >
                    <Field
                        label=move || t("notes.text")
                        error=Signal::derive(move || (!valid()).then(|| t("notes.empty")))
                    >
                        <textarea
                            class="textarea note-text"
                            rows="8"
                            aria-label=move || t("notes.text")
                            placeholder=move || t("notes.placeholder")
                            prop:value=move || text.get()
                            on:input=move |e| text.set(event_target_value(&e))
                        ></textarea>
                    </Field>
                </Show>
            </div>
        </Wizard>
    }
}

/// F-38.3: eliminar la nota de un commit con resumen y confirmación.
#[component]
pub fn RemoveNoteWizard(
    repo: String,
    hash: String,
    #[prop(into)] note: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let hash = StoredValue::new(hash);
    let step = RwSignal::new(0usize);
    let busy = RwSignal::new(false);
    let execute = move || {
        busy.set(true);
        let msg = RemoveCommitNote {
            repo: repo.get_value(),
            hash: hash.get_value(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("notes.removed"), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("notes.remove_failed")),
            }
            busy.try_set(false);
        });
    };
    view! {
        <Wizard
            title=Signal::derive(move || tf("notes.remove_title", &[("hash", short(&hash.get_value()))]))
            steps=vec![ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_next=move |()| execute()
            next_label=Signal::derive(move || Some(t("notes.remove_confirm")))
            next_danger=Signal::derive(|| true)
            busy=Signal::derive(move || busy.get())
        >
            <div class="note-remove">
                <p>{move || tf("notes.remove_intro", &[("hash", short(&hash.get_value()))])}</p>
                <pre class="commit-note-body note-preview">{note.clone()}</pre>
                <CommandPreview>
                    {move || format!("git notes remove {}", short(&hash.get_value()))}
                </CommandPreview>
                <Callout kind="warn">{move || t("notes.remove_warning")}</Callout>
            </div>
        </Wizard>
    }
}
