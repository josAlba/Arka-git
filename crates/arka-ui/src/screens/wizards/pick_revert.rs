//! F-06: wizards de cherry-pick y revert sobre uno o varios commits.

use arka_contract::{CherryPick, CommitDetailDto, Revert, VcCommitDetail};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Toggle, Wizard};
use crate::i18n::ts;
use crate::ipc::call;
use crate::store::{Store, ToastKind};
use crate::util::{spawn, use_async};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CommitAction {
    CherryPick,
    Revert,
}

impl CommitAction {
    fn label(self) -> &'static str {
        match self {
            Self::CherryPick => "Cherry-pick",
            Self::Revert => "Revert",
        }
    }
    fn verb(self) -> &'static str {
        match self {
            Self::CherryPick => "Aplicar commits",
            Self::Revert => "Revertir commits",
        }
    }
}

#[component]
pub fn CommitActionWizard(
    repo: String,
    hashes: Vec<String>,
    #[prop(into)] action: Signal<CommitAction>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let selected = RwSignal::new(hashes);
    let extra = RwSignal::new(String::new());
    let step = RwSignal::new(0usize);
    let no_commit = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let message_touched = RwSignal::new(false);
    let busy = RwSignal::new(false);

    let details = use_async(move || {
        let repo = path.get_value();
        let list = selected.get();
        async move {
            let mut out = Vec::with_capacity(list.len());
            for hash in list {
                out.push(
                    call(VcCommitDetail {
                        repo: repo.clone(),
                        hash,
                        parent: None,
                    })
                    .await?,
                );
            }
            Ok(out)
        }
    });
    Effect::new(move |_| {
        if action.get() != CommitAction::Revert || message_touched.get_untracked() {
            return;
        }
        if message.with_untracked(String::is_empty)
            && let Some(d) = details
                .data
                .with(|d| d.as_ref().and_then(|v| v.first()).cloned())
        {
            message.set(format!("Revert \"{}\"", d.summary));
        }
    });

    let command = move || {
        let list: Vec<String> = selected.with(|h| {
            h.iter()
                .map(|h| h.chars().take(7).collect::<String>())
                .collect()
        });
        let flag = if no_commit.get() { " --no-commit" } else { "" };
        match action.get() {
            CommitAction::CherryPick => {
                format!("git cherry-pick{flag} {}", list.join(" "))
            }
            CommitAction::Revert => {
                if no_commit.get() {
                    format!("git revert --no-commit {}", list.join(" "))
                } else {
                    format!("git revert {}", list.join(" "))
                }
            }
        }
    };

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let list = selected.get_untracked();
        let nc = no_commit.get_untracked();
        let msg = message.get_untracked();
        let act = action.get_untracked();
        spawn(async move {
            let result = match act {
                CommitAction::CherryPick => {
                    call(CherryPick {
                        repo,
                        hashes: list,
                        no_commit: nc,
                    })
                    .await
                }
                CommitAction::Revert => {
                    call(Revert {
                        repo,
                        hashes: list,
                        no_commit: nc,
                        message: (!nc && !msg.trim().is_empty()).then_some(msg),
                    })
                    .await
                }
            };
            match result {
                Ok(out) => {
                    if out.in_progress {
                        store.toast(
                            ToastKind::Error,
                            format!("{} con conflictos", act.label()),
                            Some(out.message),
                        );
                    } else {
                        store.success(act.label(), Some(out.message));
                    }
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => store.report(&e, &format!("No se pudo ejecutar {}", act.label())),
            }
            busy.try_set(false);
        });
    };

    let review = move || {
        view! {
            <div class="preview-block">
                <div class="preview-title">
                    {move || action.get().verb()}
                    <span class="badge">{selected.with(Vec::len)}</span>
                </div>
                {move || match details.data.get() {
                    Some(list) => list
                        .into_iter()
                        .map(commit_row)
                        .collect_view()
                        .into_any(),
                    None => match details.error.get() {
                        Some(e) => view! { <Callout kind="danger">{e.message}</Callout> }.into_any(),
                        None => view! {
                            <div class="row muted"><span class="spinner"></span>"Cargando commits…"</div>
                        }
                            .into_any(),
                    },
                }}
            </div>
            <div class="row" style="gap: 6px; align-items: center">
                <input
                    class="input mono grow"
                    placeholder="Añadir otro commit (hash)…"
                    prop:value=move || extra.get()
                    on:input=move |e| extra.set(event_target_value(&e))
                    on:keydown=move |e| {
                        if e.key() == "Enter" {
                            add_hashes(selected, extra);
                        }
                    }
                    aria-label="Añadir commits por hash"
                />
                <button
                    type="button"
                    class="btn sm"
                    disabled=move || extra.with(|x| x.trim().is_empty())
                    on:click=move |_| add_hashes(selected, extra)
                >
                    "Añadir"
                </button>
            </div>
            <Toggle
                checked=no_commit
                on_change=move |v| no_commit.set(v)
                label="Aplicar sin crear commit (deja los cambios en el índice)"
            />
            {move || {
                (action.get() == CommitAction::Revert && !no_commit.get())
                    .then(|| {
                        view! {
                            <label class="field">
                                <span>"Mensaje del revert"</span>
                                <input
                                    class="input"
                                    prop:value=move || message.get()
                                    on:input=move |e| {
                                        message_touched.set(true);
                                        message.set(event_target_value(&e));
                                    }
                                    aria-label="Mensaje del revert"
                                />
                            </label>
                        }
                    })
            }}
            <Callout kind=if action.get() == CommitAction::Revert { "warn" } else { "info" }>
                {move || match action.get() {
                    CommitAction::CherryPick => "Se aplicarán los cambios de los commits seleccionados sobre la rama actual. Si hay conflictos, la operación quedará en curso.",
                    CommitAction::Revert => "Se crearán commits que deshacen los cambios seleccionados. Si hay conflictos, la operación quedará en curso.",
                }}
            </Callout>
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    let confirm = move || {
        view! {
            <ul class="summary-list">
                <li>
                    "Acción: " <strong>{move || action.get().label()}</strong>
                </li>
                <li>
                    "Commits: " <strong>{selected.with(Vec::len)}</strong>
                </li>
                <li>
                    {move || if no_commit.get() {
                        "Se aplicarán los cambios sin commit".to_string()
                    } else {
                        "Se crearán commits en la rama actual".to_string()
                    }}
                </li>
            </ul>
            <CommandPreview>{command}</CommandPreview>
            <Callout kind="warn">
                "El wizard no toca commits existentes: cherry-pick crea copias y revert crea commits nuevos."
            </Callout>
        }
        .into_any()
    };

    let body = move || if step.get() == 0 { review() } else { confirm() };

    view! {
        <Wizard
            title=move || action.get().label().to_string()
            steps=vec![ts("wizard.step_review"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    step.set(1);
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || details.data.with(Option::is_none) || busy.get())
            next_danger=Signal::derive(move || action.get() == CommitAction::Revert && step.get() == 1)
            next_label=Signal::derive(move || {
                Some(
                    if step.get() == 0 {
                        "Siguiente →".to_string()
                    } else {
                        action.get().label().to_string()
                    },
                )
            })
            busy=Signal::derive(move || busy.get())
        >
            {body}
        </Wizard>
    }
}

/// Añade hashes separados por espacios, comas o saltos de línea (cherry-pick/revert múltiple).
fn add_hashes(selected: RwSignal<Vec<String>>, extra: RwSignal<String>) {
    let raw = extra.get_untracked();
    let parts: Vec<String> = raw
        .split(|c: char| c.is_whitespace() || c == ',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect();
    if parts.is_empty() {
        return;
    }
    selected.update(|list| {
        for p in parts {
            if !list.iter().any(|h| h == &p) {
                list.push(p);
            }
        }
    });
    extra.set(String::new());
}

fn commit_row(d: CommitDetailDto) -> impl IntoView {
    let full = d.hash.clone();
    view! {
        <div class="pick-commit">
            <div class="row" style="align-items: baseline; gap: 8px">
                <span class="mono muted" title=full>{d.hash.chars().take(7).collect::<String>()}</span>
                <strong class="grow ellipsis">{d.summary.clone()}</strong>
                <span class="muted">{d.author_name.clone()}</span>
            </div>
            <div class="muted" style="font-size: 12px">
                {d.files.len()} " archivo(s) · " {crate::util::format_date(&d.author_date)}
            </div>
        </div>
    }
}
