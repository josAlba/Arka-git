//! F-42 (#258): la interfaz en segundo plano.
//!
//! - Guarda el estado de la sesión (pestañas, vistas, asistente, terminales) al cambiar.
//! - Escucha a la bandeja: ventana oculta (el fetch automático sigue) y «Salir» con trabajo en
//!   curso (diálogo de confirmación).
//! - `Cmd/Ctrl+Q` pide salir de verdad.
//!
//! Los eventos de ventana y la bandeja viven en `src-tauri/src/background.rs`; aquí solo se
//! reacciona a ellos. Sin `__TAURI__.event` (navegador, mock E2E) no se escucha nada.

use js_sys::{Function, Object, Reflect};
use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::components::ui::{Callout, Dialog};
use crate::i18n::{t, tf};
use crate::ipc::invoke;
use crate::shortcuts::{KeyEventInfo, parse_chord};
use crate::store::{Store, ToastKind};
use crate::util::spawn;

const QUIT_REQUESTED_EVENT: &str = "arka://quit-requested";
const BACKGROUND_EVENT: &str = "arka://background";

/// Qué sabe el shell de la bandeja (`app_background_info`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BackgroundInfo {
    pub tray_available: bool,
    pub warn_no_tray: bool,
}

/// Sin backend (o con uno antiguo) se asume que hay bandeja y no se avisa.
pub async fn background_info() -> BackgroundInfo {
    match invoke("app_background_info", &Object::new()).await {
        Ok(value) if !value.is_null() && !value.is_undefined() => {
            serde_wasm_bindgen::from_value(value).unwrap_or(BackgroundInfo {
                tray_available: true,
                warn_no_tray: false,
            })
        }
        _ => BackgroundInfo {
            tray_available: true,
            warn_no_tray: false,
        },
    }
}

/// `force = true`: el usuario ya confirmó en el diálogo.
fn quit(force: bool) {
    spawn(async move {
        let args = Object::new();
        let _ = Reflect::set(&args, &"force".into(), &JsValue::from_bool(force));
        let _ = invoke("app_quit", &args).await;
    });
}

/// `__TAURI__.event.listen(name, handler)`; el manejador vive lo que la app.
fn listen(name: &str, mut handler: impl FnMut(JsValue) + 'static) {
    let Ok(tauri) = Reflect::get(&js_sys::global(), &"__TAURI__".into()) else {
        return;
    };
    let Some(listen) = Reflect::get(&tauri, &"event".into())
        .ok()
        .filter(|e| e.is_object())
        .and_then(|event| {
            Reflect::get(&event, &"listen".into())
                .ok()
                .and_then(|f| f.dyn_into::<Function>().ok())
                .map(|f| (event, f))
        })
    else {
        return;
    };
    let closure = Closure::<dyn FnMut(JsValue)>::new(move |event: JsValue| {
        let payload = Reflect::get(&event, &"payload".into()).unwrap_or(JsValue::NULL);
        handler(payload);
    });
    let _ = listen
        .1
        .call2(&listen.0, &JsValue::from_str(name), closure.as_ref());
    closure.forget();
}

#[component]
pub fn BackgroundMode() -> impl IntoView {
    let store = Store::get();

    // F-42.5: el estado se guarda al cambiar (pestañas, vista, worktree, asistente, terminales).
    Effect::new(move |_| {
        let state = store.session_state();
        Store::persist_session(&state);
    });

    listen(BACKGROUND_EVENT, move |payload| {
        store.hidden_to_tray.set(payload.as_bool().unwrap_or(false));
    });
    listen(QUIT_REQUESTED_EVENT, move |payload| {
        let running = payload.as_f64().map_or(1, |n| n.max(1.0) as u32);
        store.quit_confirm.set(Some(running));
    });

    // F-42.3: Cmd/Ctrl+Q sale de verdad (con confirmación si hay trabajo en curso).
    let quit_chord = parse_chord("Mod+Q").ok();
    let keys = window_event_listener(ev::keydown, move |event: web_sys::KeyboardEvent| {
        let info = KeyEventInfo {
            key: event.key(),
            ctrl: event.ctrl_key(),
            meta: event.meta_key(),
            alt: event.alt_key(),
            shift: event.shift_key(),
        };
        if quit_chord.as_ref().is_some_and(|c| c.matches(&info)) {
            event.prevent_default();
            quit(false);
        }
    });
    on_cleanup(move || keys.remove());

    // F-42.2: sin bandeja (Linux sin StatusNotifier) «segundo plano» cae a «salir»; se avisa
    // una sola vez.
    spawn(async move {
        if background_info().await.warn_no_tray {
            store.toast(
                ToastKind::Info,
                t("background.no_tray_title"),
                Some(t("background.no_tray_body")),
            );
        }
    });

    move || {
        store.quit_confirm.get().map(|running| {
            let close = Callback::new(move |()| store.quit_confirm.set(None));
            view! {
                <Dialog
                    title=Signal::derive(move || t("background.quit_title"))
                    on_close=close
                    width=460
                    footer=Box::new(move || {
                        view! {
                            <button class="btn ghost" on:click=move |_| close.run(())>
                                {move || t("background.quit_cancel")}
                            </button>
                            <button
                                class="btn danger quit-confirm-btn"
                                on:click=move |_| {
                                    store.quit_confirm.set(None);
                                    quit(true);
                                }
                            >
                                {move || t("background.quit_confirm")}
                            </button>
                        }
                        .into_any()
                    })
                >
                    <Callout kind="warn">
                        {move || tf("background.quit_body", &[("n", running.to_string())])}
                    </Callout>
                </Dialog>
            }
        })
    }
}
