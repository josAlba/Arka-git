//! `CommitForm` (#277): el único formulario de commit. Lo usan la vista Cambios y el pie del
//! panel WIP del Historial, con el mismo comportamiento:
//!
//! - identidad (F-20.4) y «Corregir último» (*amend*) en la cabecera;
//! - aviso de hooks `pre-commit`/`commit-msg` (F-29.4);
//! - resumen con contador «n/72» y descripción;
//! - «Generar con IA» con icono y texto (F-12.2). En un contenedor estrecho el texto pasa a
//!   `sr-only` (consulta de contenedor en `styles.css`): queda solo el icono, pero el nombre
//!   accesible sigue siendo «Generar con IA» y el `title` explica la acción o por qué no se puede;
//! - botón Commit con la acción y la rama; deshabilitado, con la pista del motivo debajo
//!   (`aria-describedby`).
//!
//! Las reglas (contador, validación, motivos) viven en [`crate::commit_form`].

use std::time::Duration;

use arka_contract::{Commit, GenerateCommitMessage, HooksDto, StatusDto, VcHooks};
use leptos::html::Input;
use leptos::prelude::*;

use crate::commit_form::{
    CommitState, ai_hint, commit_block, commit_label, is_submit_shortcut, summary_counter,
};
use crate::components::model_switcher::ModelSwitcher;
use crate::components::ui::Toggle;
use crate::format::commit_form_hooks;
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::{Cancel, call, stream};
use crate::screens::changes_view::IdentityChip;
use crate::store::{RepoView, Store};
use crate::util::{spawn, use_async};

/// Id de la pista del botón Commit. Solo hay un formulario montado a la vez (Cambios e
/// Historial son vistas excluyentes).
const HINT_ID: &str = "commit-form-hint";

/// F-29.4: aviso en el formulario de commit cuando `pre-commit` o `commit-msg` se ejecutarán.
#[component]
fn CommitHooksNotice(repo: String, tab: String) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let tab = StoredValue::new(tab);
    let hooks = use_async(move || {
        call(VcHooks {
            repo: path.get_value(),
        })
    });
    move || {
        let names = hooks.data.with(|h: &Option<HooksDto>| {
            h.as_ref()
                .map(|h| commit_form_hooks(&h.hooks))
                .unwrap_or_default()
        });
        (!names.is_empty()).then(|| {
            let list = names.join(", ");
            view! {
                <div class="callout info commit-hooks-notice" role="status">
                    <Icon name="webhook" />
                    <span class="grow">{tf("changes.hooks_notice", &[("hooks", list)])}</span>
                    <button
                        class="btn ghost sm"
                        type="button"
                        on:click=move |_| store.set_view(&tab.get_value(), RepoView::Hooks)
                    >
                        {move || t("changes.hooks_manage")}
                    </button>
                </div>
            }
        })
    }
}

/// F-04.4 / F-04.5 / F-12.2 / F-29.4: formulario de commit compartido (#277).
///
/// `tab` es la ruta base de la pestaña: dueña de la vista activa («Gestionar hooks») y de la
/// petición de foco de la paleta (F-53). `class` añade clases de colocación (p. ej. `wip-commit`).
#[component]
pub fn CommitForm(
    repo: String,
    tab: String,
    #[prop(into)] status: Signal<Option<StatusDto>>,
    /// Se llama tras un commit correcto (y la vista recarga el estado).
    #[prop(into)]
    on_committed: Callback<()>,
    #[prop(optional)] class: &'static str,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let summary = RwSignal::new(String::new());
    let body = RwSignal::new(String::new());
    let summary_ref = NodeRef::<Input>::new();
    let amend = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let ai_running = RwSignal::new(false);
    let ai_raw = RwSignal::new(String::new());
    let cancel_ai = StoredValue::new(None::<Cancel>);

    // F-12.9: una respuesta del asistente puede proponer el mensaje de commit.
    let commit_draft = store.commit_draft(&path.get_value());
    Effect::new(move |_| {
        if let Some(draft) = commit_draft.get() {
            summary.set(draft.summary);
            body.set(draft.body);
            commit_draft.set(None);
        }
    });

    // F-53: «Crear commit» desde la paleta enfoca el resumen sin inventar un mensaje.
    let commit_tick = store.commit_focus_tick(&tab);
    Effect::new(move |_| {
        if commit_tick.get() > 0 {
            commit_tick.set(0);
            set_timeout(
                move || {
                    if let Some(input) = summary_ref.get_untracked() {
                        let _ = input.focus();
                    }
                },
                Duration::from_millis(0),
            );
        }
    });

    let staged_len = move || status.with(|s| s.as_ref().map_or(0, |s| s.staged.len()));
    let conflicts = move || status.with(|s| s.as_ref().map_or(0, |s| s.conflicted.len()));
    let branch = move || status.with(|s| s.as_ref().and_then(|s| s.branch.clone()));
    let block = move || {
        summary.with(|text| {
            commit_block(CommitState {
                staged: staged_len(),
                conflicts: conflicts(),
                amend: amend.get(),
                summary: text,
            })
        })
    };

    let generate = move || {
        ai_running.set(true);
        ai_raw.set(String::new());
        let (fut, c) = stream(
            GenerateCommitMessage {
                repo: path.get_value(),
            },
            move |chunk| {
                ai_raw.try_update(|r| r.push_str(&chunk));
            },
        );
        cancel_ai.set_value(Some(c));
        spawn(async move {
            let r = fut.await;
            ai_running.try_set(false);
            ai_raw.try_set(String::new());
            match r {
                Ok(s) => {
                    summary.try_set(s.summary);
                    body.try_set(s.body);
                }
                Err(e) if e.code == "ai.not-configured" => store.set_ai_wizard(true),
                Err(e) if e.code == "ai.cancelled" => {}
                Err(e) => store.report(&e, &t("changes.ai_generating_title")),
            }
        });
    };

    // F-29.2: «Reintentar» del panel del hook repite el commit con el formulario actual.
    let retry_commit = StoredValue::new(None::<Callback<()>>);
    let commit = move || {
        if block().is_some() || busy.get_untracked() {
            return;
        }
        busy.set(true);
        let msg = Commit {
            repo: path.get_value(),
            summary: summary.get_untracked(),
            body: body.get_untracked(),
            amend: amend.get_untracked(),
        };
        let was_amend = msg.amend;
        let text = msg.summary.clone();
        spawn(async move {
            match call(msg).await {
                Ok(r) => {
                    let short: String = r.hash.chars().take(7).collect();
                    store.success(
                        if was_amend {
                            t("changes.commit_amended")
                        } else {
                            t("changes.commit_created")
                        },
                        Some(format!("{short} · {text}")),
                    );
                    summary.try_set(String::new());
                    body.try_set(String::new());
                    amend.try_set(false);
                    on_committed.run(());
                }
                Err(e) => {
                    store.report_retry(&e, &t("changes.commit_failed"), retry_commit.get_value())
                }
            }
            busy.try_set(false);
        });
    };
    retry_commit.set_value(Some(Callback::new(move |()| commit())));
    let on_key = move |e: web_sys::KeyboardEvent| {
        if is_submit_shortcut(&e.key(), e.meta_key(), e.ctrl_key()) {
            e.prevent_default();
            commit();
        }
    };

    view! {
        <section class=format!("commit-box commit-form {class}") aria-label=move || t("changes.commit")>
            <div class="commit-form-head">
                <IdentityChip repo=path.get_value() />
                <span class="grow"></span>
                <span title=move || t("changes.amend_hint")>
                    <Toggle checked=amend on_change=move |v| amend.set(v) label=move || t("changes.amend") />
                </span>
            </div>
            <CommitHooksNotice repo=path.get_value() tab=tab.clone() />
            <div class="row commit-form-summary">
                <input
                    node_ref=summary_ref
                    class="input"
                    placeholder=move || if ai_running.get() { t("changes.ai_writing") } else { t("changes.summary") }
                    prop:value=move || summary.get()
                    on:input=move |e| summary.set(event_target_value(&e))
                    on:keydown=on_key
                    aria-label=move || t("changes.summary_placeholder")
                />
                {move || {
                    let counter = summary.with(|s| summary_counter(s));
                    view! {
                        <span
                            class=if counter.over { "counter over" } else { "counter" }
                            title=move || t("changes.summary_hint")
                        >
                            {counter.text}
                        </span>
                    }
                }}
            </div>
            <textarea
                class="textarea"
                rows="3"
                placeholder=move || t("changes.body_placeholder")
                prop:value=move || if ai_running.get() { ai_raw.get() } else { body.get() }
                prop:readOnly=move || ai_running.get()
                on:input=move |e| body.set(event_target_value(&e))
                on:keydown=on_key
                aria-label=move || t("changes.body_label")
            ></textarea>
            <div class="row commit-form-actions">
                {move || {
                    if ai_running.get() {
                        view! {
                            <button
                                class="btn"
                                type="button"
                                on:click=move |_| {
                                    if let Some(c) = cancel_ai.get_value() {
                                        c.cancel();
                                    }
                                }
                            >
                                <span class="spinner"></span>
                                <span class="commit-form-ai-label">{move || t("common.stop")}</span>
                            </button>
                        }
                            .into_any()
                    } else {
                        let (enabled, hint) = ai_hint(staged_len());
                        view! {
                            <button
                                class="btn ai"
                                type="button"
                                on:click=move |_| generate()
                                disabled=!enabled
                                title=hint
                            >
                                <span class="icon">
                                    <Icon name="sparkle" />
                                </span>
                                <span class="commit-form-ai-label">{move || t("changes.generate_ai")}</span>
                            </button>
                        }
                            .into_any()
                    }
                }}
                <ModelSwitcher compact=true disabled=Signal::derive(move || ai_running.get()) />
                <div class="grow"></div>
                <button
                    class="btn primary commit-form-submit"
                    type="button"
                    disabled=move || block().is_some() || busy.get()
                    aria-describedby=move || block().is_some().then_some(HINT_ID)
                    title="Ctrl/Cmd + Enter"
                    on:click=move |_| commit()
                >
                    <Show when=move || busy.get()>
                        <span class="spinner"></span>
                    </Show>
                    <span class="commit-form-submit-label">
                        {move || commit_label(staged_len(), amend.get(), branch().as_deref())}
                    </span>
                </button>
            </div>
            <span id=HINT_ID class="muted commit-form-hint" aria-live="polite">
                {move || if busy.get() { None } else { block().map(|b| b.hint()) }}
            </span>
        </section>
    }
}
