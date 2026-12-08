//! F-29.2: salida de un hook (resumen con «Ver salida completa») y panel de detalle cuando un
//! hook hace fallar una operación (commit, push, checkout…). Nunca se salta el hook: solo se
//! ofrece «Reintentar» la misma operación.

use leptos::prelude::*;

use crate::components::ui::{Callout, Dialog};
use crate::format::{format_duration_ms, hook_output};
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::store::Store;
use crate::util::copy_to_clipboard;

/// Líneas que se muestran antes de «Ver salida completa».
const TAIL_LINES: usize = 12;

/// Código, duración y salida de un hook, con «Ver salida completa» si es larga.
#[component]
pub fn HookOutput(
    exit_code: i32,
    duration_ms: u64,
    stdout: String,
    stderr: String,
) -> impl IntoView {
    let full = RwSignal::new(false);
    let (tail, cut) = hook_output(&stdout, &stderr, TAIL_LINES);
    let (all, _) = hook_output(&stdout, &stderr, usize::MAX);
    let empty = all.is_empty();
    let copy_text = StoredValue::new(all.clone());
    let tail = StoredValue::new(tail);
    let ok = exit_code == 0;
    let stdout = StoredValue::new(stdout);
    let stderr = StoredValue::new(stderr);
    view! {
        <div class="hook-output">
            <div class="hook-output-meta">
                <span class=if ok { "hook-code ok" } else { "hook-code failed" }>
                    {tf("hooks.exit_code", &[("code", exit_code.to_string())])}
                </span>
                <span class="muted hook-duration">
                    <Icon name="clock" />
                    {format!(" {}", format_duration_ms(duration_ms))}
                </span>
                <div class="grow"></div>
                <button
                    class="btn ghost sm"
                    disabled=empty
                    title=move || t("hooks.copy_output")
                    aria-label=move || t("hooks.copy_output")
                    on:click=move |_| copy_to_clipboard(&copy_text.get_value())
                >
                    <Icon name="copy" />
                </button>
            </div>
            {if empty {
                view! { <div class="muted hook-output-empty">{move || t("hooks.no_output")}</div> }.into_any()
            } else {
                view! {
                    <Show
                        when=move || full.get()
                        fallback=move || view! { <pre class="hook-output-text">{tail.get_value()}</pre> }
                    >
                        {(!stdout.get_value().trim().is_empty())
                            .then(|| {
                                view! {
                                    <div class="muted hook-stream">"stdout"</div>
                                    <pre class="hook-output-text full">{stdout.get_value()}</pre>
                                }
                            })}
                        {(!stderr.get_value().trim().is_empty())
                            .then(|| {
                                view! {
                                    <div class="muted hook-stream">"stderr"</div>
                                    <pre class="hook-output-text full">{stderr.get_value()}</pre>
                                }
                            })}
                    </Show>
                    {cut
                        .then(|| {
                            view! {
                                <button class="btn ghost sm hook-output-toggle" on:click=move |_| full.update(|f| *f = !*f)>
                                    {move || if full.get() { t("hooks.show_less") } else { t("hooks.show_full") }}
                                </button>
                            }
                        })}
                }
                    .into_any()
            }}
        </div>
    }
}

/// Panel global: aparece cuando `Store::report` recibe un error con detalle de hook.
#[component]
pub fn HookFailurePanel() -> impl IntoView {
    let store = Store::get();
    let close = Callback::new(move |()| store.hook_failure.set(None));
    move || {
        store.hook_failure.get().map(|v| {
            let hook = v.failure.hook.clone();
            let retry = v.retry;
            let title = tf("hooks.failure_title", &[("hook", hook.clone())]);
            view! {
                <Dialog
                    title=title
                    on_close=close
                    width=640
                    subtitle=Box::new(move || view! { <p class="muted hook-failure-op">{v.title.clone()}</p> }.into_any())
                    footer=Box::new(move || {
                        view! {
                            <button class="btn ghost" on:click=move |_| close.run(())>{move || t("common.close")}</button>
                            <div class="grow"></div>
                            {retry
                                .map(|retry| {
                                    view! {
                                        <button
                                            class="btn primary hook-retry"
                                            on:click=move |_| {
                                                close.run(());
                                                retry.run(());
                                            }
                                        >
                                            <Icon name="refresh" />
                                            {move || format!(" {}", t("hooks.retry"))}
                                        </button>
                                    }
                                })}
                        }
                            .into_any()
                    })
                >
                    <div class="hook-failure">
                        <Callout kind="danger">
                            {tf("hooks.failure_hint", &[("hook", hook.clone())])}
                        </Callout>
                        <HookOutput
                            exit_code=v.failure.exit_code
                            duration_ms=v.failure.duration_ms
                            stdout=v.failure.stdout.clone()
                            stderr=v.failure.stderr.clone()
                        />
                        <p class="muted hook-failure-never">{move || t("hooks.never_skipped")}</p>
                    </div>
                </Dialog>
            }
        })
    }
}
