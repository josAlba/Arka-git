//! F-06: wizard de reset con diagrama de HEAD / índice / árbol de trabajo.

use arka_contract::{Reset, ResetKindDto, StatusDto, VcStatus};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, ts};
use crate::ipc::call;
use crate::store::Store;
use crate::util::{spawn, use_async};

fn kind_label(k: ResetKindDto) -> &'static str {
    match k {
        ResetKindDto::Soft => "Soft",
        ResetKindDto::Mixed => "Mixed",
        ResetKindDto::Hard => "Hard",
    }
}

fn kind_flag(k: ResetKindDto) -> &'static str {
    match k {
        ResetKindDto::Soft => "--soft",
        ResetKindDto::Mixed => "--mixed",
        ResetKindDto::Hard => "--hard",
    }
}

fn kind_help(k: ResetKindDto) -> &'static str {
    match k {
        ResetKindDto::Soft => "Mueve HEAD y deja todos los cambios en el índice (staged).",
        ResetKindDto::Mixed => {
            "Mueve HEAD y deja los cambios sin preparar (unestaged). Es el modo por defecto."
        }
        ResetKindDto::Hard => {
            "Mueve HEAD y descarta el índice y los cambios del árbol de trabajo. Irreversible."
        }
    }
}

/// Una fila del diagrama: qué pasa con HEAD, índice y working tree.
#[component]
fn ResetDiagram(kind: ResetKindDto) -> impl IntoView {
    let (index, worktree) = match kind {
        ResetKindDto::Soft => ("se conserva (staged)", "se conserva"),
        ResetKindDto::Mixed => ("se reinicia (unestaged)", "se conserva"),
        ResetKindDto::Hard => ("se reinicia", "se descarta"),
    };
    view! {
        <div class="reset-diagram" aria-label=format!("Efecto del reset {}", kind_label(kind))>
            <div class="reset-diagram-row">
                <span class="reset-diagram-label">"HEAD"</span>
                <span class="reset-diagram-value moved">"se mueve al destino"</span>
            </div>
            <div class="reset-diagram-row">
                <span class="reset-diagram-label">"Índice (staged)"</span>
                <span class=format!("reset-diagram-value {}", if kind == ResetKindDto::Soft { "kept" } else { "reset" })>
                    {index}
                </span>
            </div>
            <div class="reset-diagram-row">
                <span class="reset-diagram-label">"Árbol de trabajo"</span>
                <span class=format!("reset-diagram-value {}", if kind == ResetKindDto::Hard { "reset" } else { "kept" })>
                    {worktree}
                </span>
            </div>
        </div>
    }
}

#[component]
pub fn ResetWizard(
    repo: String,
    #[prop(optional)] target: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let target = RwSignal::new(target.unwrap_or_else(|| "HEAD~1".into()));
    let kind = RwSignal::new(ResetKindDto::Mixed);
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);

    let status = use_async(move || {
        call(VcStatus {
            repo: path.get_value(),
        })
    });
    let branch = move || {
        status.data.with(|s: &Option<StatusDto>| {
            s.as_ref()
                .and_then(|s| s.branch.clone())
                .unwrap_or_else(|| "HEAD".into())
        })
    };
    let hard = move || kind.get() == ResetKindDto::Hard;
    let confirm_ok =
        move || !target.get().trim().is_empty() && (!hard() || typed.get() == branch());

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let t = target.get_untracked();
        let k = kind.get_untracked();
        spawn(async move {
            match call(Reset {
                repo,
                target: t.clone(),
                kind: k,
            })
            .await
            {
                Ok(out) => {
                    store.success(format!("Reset {} a {t}", kind_flag(k)), Some(out.message));
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => store.report(&e, "No se pudo hacer el reset"),
            }
            busy.try_set(false);
        });
    };

    let command = move || {
        let t = target.get();
        let t = if t.trim().is_empty() {
            "<destino>".into()
        } else {
            t
        };
        format!("git reset {} {t}", kind_flag(kind.get()))
    };

    let first = move || {
        view! {
            <Field label="Destino del reset" help=|| "Commit, rama o referencia: HEAD~1, main, a1b2c3d…">
                <input
                    class="input mono"
                    prop:value=move || target.get()
                    on:input=move |e| target.set(event_target_value(&e))
                    aria-label="Destino del reset"
                />
            </Field>
            <div class="choice-list" role="radiogroup" aria-label="Tipo de reset">
                {[ResetKindDto::Soft, ResetKindDto::Mixed, ResetKindDto::Hard]
                    .into_iter()
                    .map(|k| {
                        let checked = move || kind.get() == k;
                        view! {
                            <button
                                type="button"
                                class=move || {
                                    let mut c = String::from("choice reset-choice");
                                    if checked() {
                                        c.push_str(" selected");
                                    }
                                    if k == ResetKindDto::Hard {
                                        c.push_str(" danger");
                                    }
                                    c
                                }
                                role="radio"
                                aria-checked=move || if checked() { "true" } else { "false" }
                                on:click=move |_| kind.set(k)
                            >
                                <span class="choice-head">
                                    <span class="choice-dot" />
                                    {kind_label(k)}
                                    {(k == ResetKindDto::Hard).then(|| view! { <span class="badge danger">"destructivo"</span> })}
                                </span>
                                <span class="muted">{kind_help(k)}</span>
                                <ResetDiagram kind=k />
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    let second = move || {
        view! {
            <div class="row" style="align-items: baseline">
                <strong class="grow">{kind_label(kind.get())} " a " <span class="mono">{move || target.get()}</span></strong>
                <span class="muted">"rama actual: " {branch()}</span>
            </div>
            <ResetDiagram kind=kind.get() />
            <CommandPreview>{command}</CommandPreview>
            {move || {
                if hard() {
                    view! {
                        <Callout kind="danger">
                            <strong>"Reset --hard es irreversible."</strong>
                            " Se descartarán los cambios del índice y del árbol de trabajo. Escribe el nombre de la rama actual para confirmar."
                        </Callout>
                        <Field label=format!("Escribe \"{}\" para confirmar", branch())>
                            <input
                                class="input mono"
                                prop:value=move || typed.get()
                                on:input=move |e| typed.set(event_target_value(&e))
                                autofocus
                                aria-label="Confirmación del reset hard"
                            />
                        </Field>
                    }
                        .into_any()
                } else {
                    view! {
                        <Callout kind="warn">
                            "Se moverá HEAD; los cambios se conservan según el diagrama. Puedes recuperar el commit anterior con reflog."
                        </Callout>
                    }
                        .into_any()
                }
            }}
        }
        .into_any()
    };

    let body = move || if step.get() == 0 { first() } else { second() };

    view! {
        <Wizard
            title=move || t("wizard.reset_title")
            steps=vec![ts("wizard.step_target_type"), ts("wizard.step_confirm")]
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
            next_disabled=Signal::derive(move || {
                if step.get() == 0 {
                    target.get().trim().is_empty()
                } else {
                    !confirm_ok()
                }
            })
            next_danger=Signal::derive(move || step.get() == 1 && hard())
            next_label=Signal::derive(move || {
                Some(
                    if step.get() == 0 {
                        "Revisar".to_string()
                    } else if kind.get() == ResetKindDto::Hard {
                        "Reset --hard".to_string()
                    } else {
                        "Hacer reset".to_string()
                    },
                )
            })
            busy=Signal::derive(move || busy.get())
        >
            {body}
        </Wizard>
    }
}
