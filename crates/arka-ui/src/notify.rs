//! F-28: servicio de notificaciones del sistema.
//!
//! Solo avisa si el ajuste está activo y la ventana no tiene el foco: con la ventana delante,
//! el toast ya basta. Cualquier pantalla (o el futuro autofetch) llama a [`notify`].

use arka_contract::NotifySystem;
use leptos::prelude::GetUntracked;

use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

/// ¿La ventana tiene el foco? Sin `document` (o si falla) se asume que sí: no se molesta.
fn window_focused() -> bool {
    web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.has_focus().ok())
        .unwrap_or(true)
}

/// Envía una notificación del sistema si procede. Los fallos se ignoran: es un aviso extra.
pub fn notify(store: Store, title: impl Into<String>, body: impl Into<String>) {
    if !crate::format::should_notify(
        store.notifications_enabled.get_untracked(),
        // F-42: oculta en la bandeja nunca cuenta como «delante», aunque el webview diga que sí.
        window_focused() && !store.hidden_to_tray.get_untracked(),
    ) {
        return;
    }
    let msg = NotifySystem {
        title: title.into(),
        body: body.into(),
    };
    spawn(async move {
        let _ = call(msg).await;
    });
}
