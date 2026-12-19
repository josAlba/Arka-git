//! F-38.4/F-38.5: pestaña «Notas» del repositorio.
//!
//! Lista los commits con nota en `refs/notes/commits` con búsqueda, permite editarlas o
//! eliminarlas (wizards de F-38.3) y avisa de que las notas no se suben con el push normal, con la
//! acción «Publicar notas» (`git push <remoto> refs/notes/*:refs/notes/*`) tras confirmar.

use arka_contract::{CommitNoteDto, PushNotes, VcBranches, VcNotes};
use leptos::prelude::*;

use crate::archive_notes::{filter_notes, push_notes_command};
use crate::components::commit_notes::{NoteEditorWizard, RemoveNoteWizard};
use crate::components::ui::{Callout, CommandPreview, Empty, ViewHeader, Wizard};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::{RepoView, Store};
use crate::util::{format_date, spawn, use_async};

#[derive(Clone)]
enum NoteAction {
    Edit(CommitNoteDto),
    Remove(CommitNoteDto),
    Publish,
}

#[component]
pub fn RepoNotesView(
    repo: String,
    /// Pestaña base: «Ver en el historial» cambia su vista.
    #[prop(into)]
    request_repo: String,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let tab = StoredValue::new(request_repo);
    let notes = use_async(move || {
        call(VcNotes {
            repo: path.get_value(),
        })
    });
    // Los remotos vienen con las ramas (misma fuente que la barra lateral).
    let branches = use_async(move || {
        call(VcBranches {
            repo: path.get_value(),
        })
    });
    let remote_names = move || {
        branches.data.with(|b| {
            b.as_ref()
                .map(|b| b.remotes.iter().map(|r| r.name.clone()).collect::<Vec<_>>())
                .unwrap_or_default()
        })
    };
    let cards = RwSignal::new(true);
    let picking = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let action = RwSignal::new(None::<NoteAction>);
    let reload = Callback::new(move |()| notes.reload());
    let has_remote = move || !remote_names().is_empty();
    let open_in_history = move |hash: String| {
        store.set_view(&tab.get_value(), RepoView::Graph);
        store.reveal_commit(&path.get_value(), hash);
    };

    let list = move || {
        notes.data.with(|n: &Option<Vec<CommitNoteDto>>| match n {
            None => view! { <Empty title=move || t("notes.loading") /> }.into_any(),
            Some(all) if all.is_empty() => view! {
                <Empty title=move || t("notes.empty_title") icon="note">
                    <p class="muted">{move || t("notes.empty_hint")}</p>
                </Empty>
            }
            .into_any(),
            Some(all) => {
                let shown = filter_notes(all, &query.get());
                if shown.is_empty() {
                    return view! {
                        <p class="muted notes-no-match" role="status">{move || t("notes.no_match")}</p>
                    }
                    .into_any();
                }
                view! {
                    <ul class="notes-list" class:cards=move ||cards.get() aria-label=move || t("notes.list_aria")>
                        {shown
                            .into_iter()
                            .map(|n| {
                                let open_hash = n.hash.clone();
                                let edit = n.clone();
                                let remove = n.clone();
                                let preview = n.note.clone();
                                view! {
                                    <li class="note-row">
                                        <span class="note-row-icon"><Icon name="note" /></span>
                                        <div class="grow note-row-main">
                                            <div class="row note-row-head">
                                                <button
                                                    class="btn ghost sm mono note-row-hash"
                                                    type="button"
                                                    title=move || t("notes.open_history")
                                                    on:click=move |_| open_in_history(open_hash.clone())
                                                >
                                                    {n.short_hash.clone()}
                                                </button>
                                                <span class="ellipsis note-row-summary">{n.summary.clone()}</span>
                                            </div>
                                            <p class="note-row-text" title=n.note.clone()>{preview}</p>
                                            <span class="muted note-row-meta">
                                                {format!("{} · {}", n.author_name, format_date(&n.date))}
                                            </span>
                                        </div>
                                        <span class="note-row-actions">
                                            <button
                                                class="btn ghost sm note-row-edit"
                                                type="button"
                                                aria-label=move || t("notes.edit")
                                                title=move || t("notes.edit")
                                                on:click=move |_| action.set(Some(NoteAction::Edit(edit.clone())))
                                            >
                                                <Icon name="pencil" />
                                            </button>
                                            <button
                                                class="btn ghost sm note-row-remove"
                                                type="button"
                                                aria-label=move || t("notes.remove")
                                                title=move || t("notes.remove")
                                                on:click=move |_| action.set(Some(NoteAction::Remove(remove.clone())))
                                            >
                                                <Icon name="trash" />
                                            </button>
                                        </span>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                .into_any()
            }
        })
    };

    view! {
        <section class="notes-view" aria-label=move || t("repo.notes")>
            <ViewHeader
                title=move || t("notes.title")
                description=Signal::derive(move || Some(t("notes.subtitle")))
                icon="note"
                class="notes-header"
            >
                <button class="btn primary notes-new" disabled=move ||notes.data.with(Option::is_none) on:click=move |_|picking.update(|v| *v = !*v)>
                    <Icon name="plus" />{move ||if picking.get(){t("common.cancel")}else{t("notes.add")}}
                </button>
                <button
                    class="btn notes-refresh"
                    type="button"
                    aria-label=move || t("common.refresh")
                    on:click=move |_| {
                        notes.reload();
                        branches.reload();
                    }
                >
                    <Icon name="refresh" />
                    {move || t("common.refresh")}
                </button>
            </ViewHeader>
            <Show when=move ||picking.get()>
                <super::commit_picker::CommitPicker repo=path.get_value() choose=move |c:super::commit_picker::Choice|{
                    let existing=notes.data.with_untracked(|list|list.as_ref()?.iter().find(|n|n.hash==c.hash).cloned());
                    picking.set(false);
                    action.set(Some(NoteAction::Edit(existing.unwrap_or_else(||CommitNoteDto{
                        short_hash:c.hash.chars().take(7).collect(), hash:c.hash, summary:c.summary,author_name:c.author,date:c.date,note:String::new()
                    }))));
                }/>
            </Show>
            <div class="callout notes-push-warning" role="note">
                <span class="icon"><Icon name="cloud" /></span>
                <div class="grow">
                    <strong>{move || t("notes.push_warning_title")}</strong>
                    <p>{move || t("notes.push_warning")}</p>
                </div>
                <button
                    class="btn notes-publish"
                    type="button"
                    disabled=move || !has_remote()
                    title=move || if has_remote() { t("notes.publish_hint") } else { t("notes.publish_no_remote") }
                    on:click=move |_| action.set(Some(NoteAction::Publish))
                >
                    <Icon name="arrow-up" />
                    {move || format!(" {}", t("notes.publish"))}
                </button>
            </div>
            <div class="notes-search">
                <span class="icon"><Icon name="search" /></span>
                <input
                    class="input notes-search-input"
                    type="search"
                    aria-label=move || t("notes.search")
                    placeholder=move || t("notes.search_placeholder")
                    prop:value=move || query.get()
                    on:input=move |e| query.set(event_target_value(&e))
                />
                <div class="segmented">
                    <button class="segmented-option" aria-pressed=move ||cards.get().to_string() on:click=move |_|cards.set(true)>{move ||t("visual.grid")}</button>
                    <button class="segmented-option" aria-pressed=move ||(!cards.get()).to_string() on:click=move |_|cards.set(false)>{move ||t("visual.list")}</button>
                </div>
                <span class="muted notes-count" aria-live="polite">
                    {move || {
                        let total = notes.data.with(|n| n.as_ref().map_or(0, Vec::len));
                        let shown = notes
                            .data
                            .with(|n| n.as_ref().map_or(0, |all| filter_notes(all, &query.get()).len()));
                        tf("notes.count", &[("shown", shown.to_string()), ("total", total.to_string())])
                    }}
                </span>
            </div>
            {list}
        </section>
        {move || {
            action.get().map(|a| match a {
                NoteAction::Edit(n) => view! {
                    <NoteEditorWizard
                        repo=path.get_value()
                        hash=n.hash.clone()
                        initial=n.note.clone()
                        on_close=move |()| action.set(None)
                        on_done=reload
                    />
                }
                .into_any(),
                NoteAction::Remove(n) => view! {
                    <RemoveNoteWizard
                        repo=path.get_value()
                        hash=n.hash.clone()
                        note=n.note.clone()
                        on_close=move |()| action.set(None)
                        on_done=reload
                    />
                }
                .into_any(),
                NoteAction::Publish => view! {
                    <PublishNotesWizard
                        repo=path.get_value()
                        remotes=untrack(remote_names)
                        count=notes.data.with_untracked(|n| n.as_ref().map_or(0, Vec::len))
                        on_close=move |()| action.set(None)
                    />
                }
                .into_any(),
            })
        }}
    }
}

/// F-38.5: «Publicar notas» en un remoto, separado del push normal y con confirmación.
#[component]
fn PublishNotesWizard(
    repo: String,
    remotes: Vec<String>,
    count: usize,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let initial = remotes
        .iter()
        .find(|r| *r == "origin")
        .or_else(|| remotes.first())
        .cloned()
        .unwrap_or_default();
    let remote = RwSignal::new(initial);
    let remotes = StoredValue::new(remotes);
    let step = RwSignal::new(0usize);
    let busy = RwSignal::new(false);
    let execute = move || {
        busy.set(true);
        let msg = PushNotes {
            repo: repo.get_value(),
            remote: remote.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(
                        tf(
                            "notes.published",
                            &[("remote", remote.try_get_untracked().unwrap_or_default())],
                        ),
                        None,
                    );
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("notes.publish_failed")),
            }
            busy.try_set(false);
        });
    };
    view! {
        <Wizard
            title=Signal::derive(|| t("notes.publish_title"))
            steps=vec![ts("wizard.step_summary"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| if step.get_untracked() == 0 { step.set(1) } else { execute() }
            next_disabled=Signal::derive(move || remote.get().is_empty())
            next_label=Signal::derive(move || (step.get() == 1).then(|| t("notes.publish_confirm")))
            busy=Signal::derive(move || busy.get())
        >
            <div class="notes-publish-wizard">
                <Show
                    when=move || step.get() == 0
                    fallback=move || {
                        view! {
                            <p>{move || tf("notes.publish_confirm_intro", &[("remote", remote.get())])}</p>
                            <CommandPreview>{move || push_notes_command(&remote.get())}</CommandPreview>
                            <Callout kind="warn">{move || t("notes.publish_warning")}</Callout>
                        }
                    }
                >
                    <p>{move || tf("notes.publish_intro", &[("n", count.to_string())])}</p>
                    <div class="choice-list" role="radiogroup" aria-label=move || t("notes.remote")>
                        {remotes
                            .get_value()
                            .into_iter()
                            .map(|name| {
                                let value = name.clone();
                                let check = name.clone();
                                view! {
                                    <button
                                        type="button"
                                        class=move || if remote.get() == check { "choice notes-remote selected" } else { "choice notes-remote" }
                                        role="radio"
                                        aria-checked={
                                            let check = name.clone();
                                            move || (remote.get() == check).to_string()
                                        }
                                        on:click=move |_| remote.set(value.clone())
                                    >
                                        <span class="choice-head">
                                            <span class="choice-dot" />
                                            <span class="mono">{name.clone()}</span>
                                        </span>
                                    </button>
                                }
                            })
                            .collect_view()}
                    </div>
                    <CommandPreview>{move || push_notes_command(&remote.get())}</CommandPreview>
                </Show>
            </div>
        </Wizard>
    }
}
