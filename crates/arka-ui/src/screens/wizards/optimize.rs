//! F-17.1: wizard «Optimizar repositorio» con tamaño antes/después y progreso en vivo.

use arka_contract::{OptimizeRepository, RepoSizeDto, VcRepoSize};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Toggle, Wizard};
use crate::format::{format_savings, format_size};
use crate::i18n::{t, ts};
use crate::ipc::{Cancel, call, stream};
use crate::store::Store;
use crate::util::{spawn, use_async};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Idle,
    Running,
    Done,
    Error,
}

#[component]
pub fn OptimizeWizard(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let aggressive = RwSignal::new(false);
    let status = RwSignal::new(Status::Idle);
    let log = RwSignal::new(Vec::<String>::new());
    let after = RwSignal::new(None::<RepoSizeDto>);
    let error = RwSignal::new(None::<String>);
    let cancel = StoredValue::new(None::<Cancel>);

    let before = use_async(move || {
        call(VcRepoSize {
            repo: path.get_value(),
            baseline_bytes: None,
        })
    });

    let start = move || {
        let Some(base) = before.data.get_untracked() else {
            return;
        };
        step.set(1);
        status.set(Status::Running);
        log.set(Vec::new());
        after.set(None);
        error.set(None);
        let msg = OptimizeRepository {
            repo: path.get_value(),
            aggressive: aggressive.get_untracked(),
        };
        let (fut, c) = stream(msg, move |line| {
            log.try_update(|l| {
                l.push(line);
                if l.len() > 201 {
                    l.drain(..l.len() - 201);
                }
            });
        });
        cancel.set_value(Some(c));
        spawn(async move {
            match fut.await {
                Ok(()) => {
                    let size = call(VcRepoSize {
                        repo: path.get_value(),
                        baseline_bytes: Some(base.total_bytes),
                    })
                    .await;
                    match size {
                        Ok(s) => {
                            let saved = format_savings(
                                base.total_bytes,
                                s.total_bytes,
                                s.saved_percent.unwrap_or(0),
                            );
                            store.success("Repositorio optimizado", Some(saved));
                            after.try_set(Some(s));
                            status.try_set(Status::Done);
                            on_done.run(());
                        }
                        Err(e) => {
                            error.try_set(Some(format!(
                                "La optimización terminó, pero no se pudo medir el resultado: {}",
                                e.message
                            )));
                            status.try_set(Status::Done);
                            on_done.run(());
                        }
                    }
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                    status.try_set(Status::Error);
                }
            }
        });
    };

    let do_cancel = move || {
        if let Some(c) = cancel.get_value() {
            c.cancel();
        }
    };
    let command = move || {
        format!(
            "git gc --prune=now{}",
            if aggressive.get() {
                " --aggressive"
            } else {
                ""
            }
        )
    };
    let can_start = move || before.data.with(Option::is_some);

    let review = move || {
        view! {
            {move || {
                if let Some(e) = before.error.get() {
                    return view! {
                        <Callout kind="danger">
                            "No se pudo leer el tamaño del repositorio: " {e.message}
                        </Callout>
                        <button class="btn" on:click=move |_| before.reload()>
                            "Reintentar"
                        </button>
                    }
                        .into_any();
                }
                let Some(size) = before.data.get() else {
                    return view! {
                        <div class="muted row">
                            <span class="spinner"></span>
                            "Calculando tamaño actual…"
                        </div>
                    }
                        .into_any();
                };
                view! {
                    <div class="size-summary">
                        <div class="size-total">
                            <span class="size-value">{format_size(size.total_bytes)}</span>
                            <span class="muted">"tamaño actual del repositorio"</span>
                        </div>
                        <div class="size-grid">
                            <div class="size-stat">
                                <span class="muted">"Objetos sueltos"</span>
                                <strong>{size.loose_objects}</strong>
                                <span class="muted">{format_size(size.loose_size_bytes)}</span>
                            </div>
                            <div class="size-stat">
                                <span class="muted">"Empaquetados"</span>
                                <strong>{size.packed_objects}</strong>
                                <span class="muted">
                                    {size.packs} " packs · " {format_size(size.pack_size_bytes)}
                                </span>
                            </div>
                            {(size.prune_packable > 0 || size.garbage_objects > 0)
                                .then(|| {
                                    view! {
                                        <div class="size-stat">
                                            <span class="muted">"Recuperables"</span>
                                            <strong>{size.prune_packable + size.garbage_objects}</strong>
                                            <span class="muted">{format_size(size.garbage_size_bytes)}</span>
                                        </div>
                                    }
                                })}
                        </div>
                    </div>
                    <Callout kind="info">
                        "git gc consolida los objetos sueltos en packs y elimina los que ya no se usan. "
                        "No borra commits alcanzables ni toca tus archivos de trabajo."
                    </Callout>
                    <Toggle
                        checked=aggressive
                        on_change=move |v| aggressive.set(v)
                        label="Modo avanzado (--aggressive): reempaqueta con ventanas mayores; tarda más pero puede ahorrar más"
                    />
                    <CommandPreview>{command}</CommandPreview>
                }
                    .into_any()
            }}
        }
        .into_any()
    };

    let result = move || {
        view! {
            {move || {
                (status.get() == Status::Running)
                    .then(|| {
                        view! {
                            <div class="muted row">
                                <span class="spinner"></span>
                                "Optimizando el repositorio…"
                            </div>
                        }
                    })
            }}
            {move || {
                error
                    .get()
                    .map(|e| {
                        view! {
                            <Callout kind="danger">{e}</Callout>
                        }
                    })
            }}
            {move || {
                after
                    .get()
                    .map(|size| {
                        view! {
                            <div class="size-result">
                                {format_savings(
                                    before.data.with(|b| b.as_ref().map_or(0, |b| b.total_bytes)),
                                    size.total_bytes,
                                    size.saved_percent.unwrap_or(0),
                                )}
                            </div>
                            <ul class="summary-list">
                                <li>
                                    "Objetos empaquetados: " <strong>{size.packed_objects}</strong>
                                    " en " {size.packs} " packs ("
                                    {format_size(size.pack_size_bytes)} ")"
                                </li>
                                <li>
                                    "Objetos sueltos restantes: " <strong>{size.loose_objects}</strong>
                                    " (" {format_size(size.loose_size_bytes)} ")"
                                </li>
                                <li>
                                    "Tamaño final: " <strong>{format_size(size.total_bytes)}</strong>
                                </li>
                            </ul>
                        }
                    })
            }}
            <details open=move || status.get() != Status::Running>
                <summary class="muted" style="cursor: pointer">
                    "Registro del proceso"
                </summary>
                <div class="progress-log">
                    {move || log.get().into_iter().map(|l| view! { <div>{l}</div> }).collect_view()}
                </div>
            </details>
            <Show when=move || status.get() == Status::Running>
                <button class="btn danger" on:click=move |_| do_cancel()>
                    "Cancelar optimización"
                </button>
            </Show>
            <Show when=move || status.get() == Status::Error>
                <button class="btn" on:click=move |_| start()>
                    "Volver a intentar"
                </button>
            </Show>
        }
        .into_any()
    };

    let body = move || {
        if step.get() == 0 { review() } else { result() }
    };

    view! {
        <Wizard
            title=move || t("wizard.optimize_title")
            steps=vec![ts("wizard.step_review"), ts("wizard.step_optimize")]
            step=step
            on_close=move |()| {
                if status.get_untracked() == Status::Running {
                    do_cancel();
                }
                on_close.run(());
            }
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    start();
                } else {
                    on_close.run(());
                }
            }
            next_disabled=Signal::derive(move || {
                step.get() == 0 && (!can_start() || before.loading.get())
            })
            next_label=Signal::derive(move || {
                if step.get() == 0 {
                    Some("Optimizar".to_string())
                } else {
                    Some("Cerrar".to_string())
                }
            })
            busy=Signal::derive(move || status.get() == Status::Running)
            hide_footer=Signal::derive(move || {
                step.get() == 1 && status.get() == Status::Running
            })
        >
            {body}
        </Wizard>
    }
}
