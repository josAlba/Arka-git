//! F-34 (#56): «Buscar actualizaciones» en Ajustes → General y wizard de instalación.
//!
//! La lógica de estados vive en `crate::updates` (pura); aquí solo se pinta y se llama al bus.

use arka_contract::{
    CheckForUpdates, InstallUpdate, RestartApp, SystemEnvironment, UpdateUnsupportedReason,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, Toggle, Wizard};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::{call, stream};
use crate::store::{Store, ToastKind};
use crate::updates::{UpdateEvent, UpdatePhase, parse_progress, progress_text, progress_width};
use crate::util::{spawn, use_async};

#[component]
pub fn UpdatesCard(
    /// F-34.5: valor guardado de «Comprobar al iniciar».
    check_on_start: bool,
    #[prop(into)] on_toggle: Callback<bool>,
) -> impl IntoView {
    let store = Store::get();
    let phase = RwSignal::new(UpdatePhase::Idle);
    let open = RwSignal::new(false);
    let env = use_async(|| call(SystemEnvironment));
    let send = move |event: UpdateEvent| phase.update(|p| *p = std::mem::take(p).next(event));

    let check = move || {
        send(UpdateEvent::CheckStarted);
        open.set(true);
        spawn(async move {
            match call(CheckForUpdates).await {
                Ok(dto) => send(UpdateEvent::Checked(dto)),
                Err(e) => send(UpdateEvent::CheckFailed(e.message)),
            }
        });
    };

    let install = move || {
        let Some(version) = phase.with_untracked(|p| p.release().map(|r| r.version.clone())) else {
            return;
        };
        send(UpdateEvent::Confirm);
        spawn(async move {
            let (fut, _cancel) = stream(InstallUpdate { version }, move |chunk| {
                if let Some(progress) = parse_progress(&chunk) {
                    send(UpdateEvent::Progress(progress));
                }
            });
            match fut.await {
                Ok(()) => send(UpdateEvent::Installed),
                Err(e) => send(UpdateEvent::InstallFailed(e.message)),
            }
        });
    };

    let restart = move || {
        send(UpdateEvent::Restart);
        spawn(async move {
            if let Err(e) = call(RestartApp).await {
                send(UpdateEvent::RestartFailed);
                store.toast(
                    ToastKind::Error,
                    t("updates.restart_failed"),
                    Some(e.message),
                );
            }
        });
    };

    let status = move || {
        let text = match phase.get() {
            UpdatePhase::Idle => return None,
            UpdatePhase::Checking => t("updates.checking"),
            UpdatePhase::NotConfigured => t("updates.not_configured"),
            UpdatePhase::Unsupported(UpdateUnsupportedReason::PackageManager) => {
                t("updates.unsupported_package")
            }
            UpdatePhase::Unsupported(UpdateUnsupportedReason::Development) => {
                t("updates.unsupported_dev")
            }
            UpdatePhase::UpToDate => t("updates.up_to_date"),
            UpdatePhase::Available(r) | UpdatePhase::Confirming(r) => {
                tf("updates.available", &[("version", r.version)])
            }
            UpdatePhase::Downloading { release, .. } => {
                tf("updates.downloading", &[("version", release.version)])
            }
            UpdatePhase::Ready(r) => tf("updates.installed_restart", &[("version", r.version)]),
            UpdatePhase::Restarting(_) => t("updates.restarting"),
            UpdatePhase::Failed { message, .. } => tf("updates.failed", &[("error", message)]),
        };
        let kind = match phase.get() {
            UpdatePhase::Failed { .. } => "danger",
            UpdatePhase::Available(_) | UpdatePhase::Ready(_) => "success",
            _ => "info",
        };
        Some(view! { <Callout kind=kind><span class="update-status">{text}</span></Callout> })
    };

    // Memos: el wizard solo se vuelve a montar al cambiar de paso, no con cada trozo descargado.
    let step_memo = Memo::new(move |_| phase.with(UpdatePhase::wizard_step));
    let release_memo = Memo::new(move |_| phase.with(|p| p.release().cloned()));
    let wizard = move || {
        let step = step_memo.get()?;
        open.get().then_some(())?;
        let release = release_memo.get()?;
        let notes = release.notes.clone();
        let busy = Signal::derive(move || phase.with(UpdatePhase::is_busy));
        let failed =
            Signal::derive(move || phase.with(|p| matches!(p, UpdatePhase::Failed { .. })));
        Some(view! {
            <Wizard
                title=Signal::derive(|| t("updates.wizard_title"))
                steps=vec![
                    ts("updates.step_version"),
                    ts("updates.step_confirm"),
                    ts("updates.step_download"),
                    ts("updates.step_restart"),
                ]
                step=Signal::derive(move || step_memo.get().unwrap_or(0))
                on_close=move |()| {
                    send(UpdateEvent::Dismiss);
                    open.set(false);
                }
                on_back=move |()| send(UpdateEvent::Back)
                on_next=move |()| match phase.get_untracked() {
                    UpdatePhase::Available(_) => send(UpdateEvent::Review),
                    UpdatePhase::Confirming(_) | UpdatePhase::Failed { .. } => install(),
                    UpdatePhase::Ready(_) => restart(),
                    _ => {}
                }
                next_label=Signal::derive(move || match phase.get() {
                    UpdatePhase::Confirming(_) => Some(t("updates.install")),
                    UpdatePhase::Failed { .. } => Some(t("common.retry")),
                    UpdatePhase::Downloading { .. } => Some(t("updates.install")),
                    UpdatePhase::Ready(_) | UpdatePhase::Restarting(_) => Some(t("updates.restart")),
                    _ => None,
                })
                busy=busy
            >
                <div class="update-wizard">
                    {match step {
                        0 => view! {
                            <p class="update-versions">
                                {tf(
                                    "updates.current_new",
                                    &[("current", release.current.clone()), ("version", release.version.clone())],
                                )}
                            </p>
                            <h4>{move || t("updates.notes")}</h4>
                            <div class="update-notes">
                                {notes.clone().unwrap_or_else(|| t("updates.no_notes"))}
                            </div>
                        }
                            .into_any(),
                        1 => view! {
                            <p>{tf("updates.confirm_body", &[("version", release.version.clone())])}</p>
                            <Callout kind="info">{move || t("updates.confirm_signature")}</Callout>
                            <Callout kind="warn">{move || t("updates.confirm_restart")}</Callout>
                        }
                            .into_any(),
                        2 => view! {
                            <Show
                                when=move || !failed.get()
                                fallback=move || {
                                    view! {
                                        <Callout kind="danger">
                                            {move || match phase.get() {
                                                UpdatePhase::Failed { message, .. } => message,
                                                _ => String::new(),
                                            }}
                                        </Callout>
                                        <p class="muted">{move || t("updates.failed_kept")}</p>
                                    }
                                }
                            >
                                <div
                                    class="dash-progress update-progress"
                                    role="progressbar"
                                    aria-valuemin="0"
                                    aria-valuemax="100"
                                    aria-valuenow=move || {
                                        phase.with(|p| match p {
                                            UpdatePhase::Downloading { progress, .. } => {
                                                progress_width(progress.as_ref())
                                            }
                                            _ => 0,
                                        })
                                    }
                                >
                                    <span style=move || {
                                        let width = phase.with(|p| match p {
                                            UpdatePhase::Downloading { progress, .. } => {
                                                progress_width(progress.as_ref())
                                            }
                                            _ => 0,
                                        });
                                        format!("width: {width}%")
                                    }></span>
                                </div>
                                <p class="muted update-progress-text">
                                    {move || {
                                        phase.with(|p| match p {
                                            UpdatePhase::Downloading { progress: Some(progress), .. } => {
                                                progress_text(progress)
                                            }
                                            _ => t("updates.starting_download"),
                                        })
                                    }}
                                </p>
                            </Show>
                        }
                            .into_any(),
                        _ => view! {
                            <Callout kind="success">
                                {tf("updates.ready_body", &[("version", release.version.clone())])}
                            </Callout>
                        }
                            .into_any(),
                    }}
                </div>
            </Wizard>
        })
    };

    view! {
        <section class="settings-card updates-card" aria-labelledby="updates-title">
            <h3 id="updates-title">{move || t("updates.title")}</h3>
            <p class="muted">
                {move || {
                    let version = env.data.with(|e| e.as_ref().map(|e| e.app_version.clone())).unwrap_or_default();
                    tf("updates.installed_version", &[("version", version)])
                }}
            </p>
            <div class="row">
                <button
                    class="btn update-check"
                    disabled=move || phase.with(UpdatePhase::is_busy)
                    on:click=move |_| check()
                >
                    <Icon name="refresh" />
                    {move || format!(" {}", t("updates.check"))}
                </button>
                <Show when=move || phase.with(|p| p.wizard_step().is_some()) && !open.get()>
                    <button class="btn primary update-open" on:click=move |_| open.set(true)>
                        {move || t("updates.open")}
                    </button>
                </Show>
            </div>
            {status}
            <Toggle
                checked=check_on_start
                on_change=move |enabled| on_toggle.run(enabled)
                label=move || t("updates.check_on_start")
            />
            <p class="muted" style="margin: 0">{move || t("updates.check_on_start_help")}</p>
            {wizard}
        </section>
    }
}
