//! F-08: force push con lease en dos pasos, con previsualización y streaming.

use arka_contract::{Fetch, ForcePush, ForcePushPreviewDto, VcForcePushPreview};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, ts};
use crate::icons::Icon;
use crate::ipc::{Cancel, call, stream};
use crate::store::Store;
use crate::util::{spawn, use_async};

fn command(preview: &ForcePushPreviewDto) -> String {
    let lease = match preview.remote_hash.as_deref().filter(|h| !h.is_empty()) {
        Some(hash) => format!("--force-with-lease={}:{}", preview.remote_ref, hash),
        None => format!("--force-with-lease={}", preview.remote_ref),
    };
    format!("git push {lease} {} {}", preview.remote, preview.branch)
}

fn short(hash: &str) -> String {
    hash.chars().take(9).collect()
}

/// F-08: actualiza el remoto, enseña qué se perdería y exige escribir `force`.
#[component]
pub fn ForcePushWizard(
    repo: String,
    #[prop(optional)] remote: Option<String>,
    #[prop(optional)] branch: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let remote_sv = StoredValue::new(remote);
    let branch_sv = StoredValue::new(branch);
    let step = RwSignal::new(0usize);
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let log = RwSignal::new(Vec::<String>::new());
    let run_error = RwSignal::new(None::<String>);
    let cancel = RwSignal::new(None::<Cancel>);
    let refresh = RwSignal::new(0u32);

    // Un fetch previo hace que la lista de commits que se perderían sea la real;
    // si falla (sin red, auth) seguimos con la referencia de seguimiento y ls-remote.
    let preview = use_async(move || {
        refresh.track();
        let repo = path.get_value();
        let remote = remote_sv.get_value();
        let branch = branch_sv.get_value();
        async move {
            let _ = stream(Fetch { repo: repo.clone() }, |_| {}).0.await;
            call(VcForcePushPreview {
                repo,
                remote,
                branch,
            })
            .await
        }
    });

    let snapshot = move || preview.data.get();
    let can_review = move || {
        snapshot().is_some_and(|p| !p.fast_forward)
            && !preview.loading.get()
            && preview.error.get().is_none()
    };
    let can_confirm = move || can_review() && typed.get().trim() == "force";
    let preview_command = move || snapshot().map(|p| command(&p)).unwrap_or_default();

    let execute = move || {
        let Some(p) = snapshot() else {
            return;
        };
        busy.set(true);
        log.set(Vec::new());
        run_error.set(None);
        let repo = path.get_value();
        let log_signal = log;
        let (fut, handle) = stream(
            ForcePush {
                repo,
                remote: p.remote.clone(),
                branch: p.branch.clone(),
                expected_remote: p.remote_hash.clone(),
            },
            move |chunk| log_signal.update(|lines| lines.push(chunk)),
        );
        cancel.set(Some(handle));
        spawn(async move {
            match fut.await {
                Ok(()) => {
                    store.success(
                        format!("Force push con lease en {}/{}", p.remote, p.branch),
                        Some(
                            "El remoto se actualizó cuando aún estaba en el commit esperado."
                                .into(),
                        ),
                    );
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => {
                    store.report(&e, &t("wizard.force_push_title"));
                    run_error.set(Some(e.message));
                    if e.code == "git.lease-failed" {
                        preview.reload();
                    }
                }
            }
            cancel.try_set(None);
            busy.try_set(false);
        });
    };

    let close = move || {
        if let Some(c) = cancel.get_untracked() {
            c.cancel();
        }
        on_close.run(());
    };

    let first = move || {
        if preview.loading.get() && snapshot().is_none() {
            return view! {
                <div class="row muted" role="status">
                    <span class="spinner"></span>"Actualizando el remoto y calculando qué se perdería…"
                </div>
            }
            .into_any();
        }
        if let Some(e) = preview.error.get() {
            return view! {
                <Callout kind="danger">
                    <strong>"No se pudo preparar el force push."</strong> " " {e.message}
                </Callout>
                <button class="btn" on:click=move |_| preview.reload()>
                    <Icon name="refresh" /> " Reintentar"
                </button>
            }
            .into_any();
        }
        let Some(p) = snapshot() else {
            return ().into_any();
        };
        if p.fast_forward {
            return view! {
                <Callout kind="info">
                    <strong>"No hace falta forzar."</strong>
                    " El remoto está detrás de tu rama: un push normal publicará tus commits sin sobrescribir nada."
                </Callout>
                <p class="mono muted">{p.remote.clone()} " · " {p.branch.clone()}</p>
            }
            .into_any();
        }
        let lost = if p.lost_commits.is_empty() {
            view! {
                <Callout kind="warn">
                    "No se pudieron leer los commits del remoto que se perderían. Revisa el hash remoto antes de continuar."
                </Callout>
            }
            .into_any()
        } else {
            view! {
                <div class="preview-block">
                    <div class="preview-title">
                        "Commits del remoto que se perderían "
                        <span class="badge danger">{p.lost_commits.len()}</span>
                    </div>
                    <ul class="commit-list">
                        {p.lost_commits
                            .iter()
                            .take(50)
                            .map(|c| {
                                view! {
                                    <li>
                                        <span class="mono muted">{short(&c.hash)}</span>
                                        <span class="grow ellipsis">{c.summary.clone()}</span>
                                        <span class="muted">{c.author_name.clone()}</span>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                </div>
            }
            .into_any()
        };
        view! {
            <div class="force-push-head">
                <span class="badge"><Icon name="cloud" /> " " {p.remote.clone()}</span>
                <span class="badge"><Icon name="branch" /> " " {p.branch.clone()}</span>
                <span class="muted mono">"refs/heads/" {p.branch.clone()}</span>
            </div>
            <div class="force-push-hashes">
                <div>
                    <span class="muted">"Commit local"</span>
                    <span class="mono">{short(&p.local_hash)}</span>
                </div>
                <div>
                    <span class="muted">"Commit remoto actual"</span>
                    <span class="mono">
                        {p.remote_hash.as_deref().map(short).unwrap_or_else(|| "no existe".into())}
                    </span>
                </div>
            </div>
            <Callout kind="danger">
                <strong>"Un force push reescribe la historia del remoto."</strong>
                " Los commits remotos de la lista desaparecerán de esa rama para quien no los tenga."
            </Callout>
            {lost}
            <Callout kind="info">
                <strong>"Solo con lease."</strong>
                " Arka usará --force-with-lease con el hash remoto actual. Si alguien sube algo entre la previsualización y la confirmación, git abortará sin sobrescribir nada."
            </Callout>
            <CommandPreview>{move || preview_command()}</CommandPreview>
        }
        .into_any()
    };

    let second = move || {
        let Some(p) = snapshot() else {
            return ().into_any();
        };
        view! {
            <div class="force-push-head">
                <span class="badge danger"><Icon name="rocket" /> " " {p.remote.clone()} "/" {p.branch.clone()}</span>
                <span class="muted mono">{short(&p.local_hash)}</span>
            </div>
            <Callout kind="danger">
                <strong>"Última confirmación."</strong>
                " Escribe "
                <span class="mono">"force"</span>
                " para habilitar el botón. El lease protege de un remoto que haya cambiado, pero no de perder commits que conozcas."
            </Callout>
            <CommandPreview>{move || preview_command()}</CommandPreview>
            <Field label="Escribe \"force\" para confirmar">
                <input
                    class="input mono"
                    prop:value=move || typed.get()
                    on:input=move |e| typed.set(event_target_value(&e))
                    autofocus
                    aria-label="Confirmación del force push"
                />
            </Field>
            <Show when=move || !log.get().is_empty() || busy.get()>
                <div class="progress-log" aria-label="Progreso del force push">
                    {move || log.get().into_iter().map(|l| view! { <div>{l}</div> }).collect_view()}
                </div>
            </Show>
            {move || run_error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
            <Show when=move || busy.get()>
                <button
                    class="btn danger"
                    on:click=move |_| {
                        if let Some(c) = cancel.get_untracked() {
                            c.cancel();
                        }
                    }
                >
                    "Cancelar force push"
                </button>
            </Show>
        }
        .into_any()
    };

    view! {
        <Wizard
            title=move || t("wizard.force_push_title")
            steps=vec![ts("wizard.step_review"), ts("wizard.step_confirm")]
            step=step
            on_close=close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    step.set(1);
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || {
                if step.get() == 0 { !can_review() } else { !can_confirm() }
            })
            next_danger=Signal::derive(move || step.get() == 1)
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("wizard.understood") } else { t("wizard.force_push_action") })
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || if step.get() == 0 { first() } else { second() }}
        </Wizard>
    }
}
