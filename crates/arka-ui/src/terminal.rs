//! Puente de la terminal integrada (F-18): canales Tauri, comandos de sesión y xterm vía
//! `window.arkaTerm`.
//!
//! Los eventos de xterm viajan como `CustomEvent` en el contenedor (ver `assets/terminal.js`); los
//! bytes del PTY llegan por `Channel` de Tauri. No se usan closures globales ni `eval`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use arka_contract::{ErrorDto, TerminalExitDto, TerminalOpenedDto};
use js_sys::{Function, Object, Reflect};
use leptos::prelude::GetUntracked;
use leptos::task::spawn_local;
use serde::de::DeserializeOwned;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::ipc::{self, ChannelHandle};

/// Lo que mantiene viva una pestaña, esté o no montado su panel.
struct LiveSession {
    session_id: String,
    /// Los canales deben seguir vivos después de que `terminal_open` retorne.
    _channels: (ChannelHandle, ChannelHandle),
}

thread_local! {
    /// Sesiones abiertas por id de pestaña.
    static SESSIONS: RefCell<HashMap<String, LiveSession>> = RefCell::new(HashMap::new());
    static ACKS_INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Control de flujo (#331): xterm acusa cada lote pintado; sin acuses el backend deja de leer el
/// PTY. Se escucha una vez para toda la app, no en el panel: con otra pestaña a la vista el panel
/// no existe, pero la terminal sigue recibiendo salida.
fn install_acks() {
    if ACKS_INSTALLED.replace(true) {
        return;
    }
    let Some(window) = web_sys::window() else {
        return;
    };
    let handler = Closure::<dyn Fn(web_sys::Event)>::new(|event: web_sys::Event| {
        let Some((id, bytes)) = ack_event(&event) else {
            return;
        };
        let session = SESSIONS.with(|s| s.borrow().get(&id).map(|s| s.session_id.clone()));
        if let Some(session) = session {
            spawn_local(ack(session, bytes));
        }
    });
    let _ =
        window.add_event_listener_with_callback("arka-term-ack", handler.as_ref().unchecked_ref());
    handler.forget();
}

fn set(target: &Object, key: &str, value: &JsValue) -> Result<(), ErrorDto> {
    Reflect::set(target, &JsValue::from_str(key), value)
        .map(|_| ())
        .map_err(|e| ErrorDto::new("ipc.serialize", format!("{e:?}")))
}

fn from_js<T: DeserializeOwned>(value: JsValue) -> Result<T, ErrorDto> {
    serde_wasm_bindgen::from_value(value)
        .map_err(|e| ErrorDto::new("ipc.deserialize", e.to_string()))
}

fn text_payload(value: &JsValue) -> Option<String> {
    value
        .as_string()
        .or_else(|| js_sys::JSON::stringify(value).ok().map(String::from))
}

/// Destino de una pestaña de terminal: shell local en `cwd` o sesión `ssh` (F-24.5).
pub enum SessionTarget {
    /// El shell lo decide el backend con los Ajustes (auditoría A5): la webview no lo envía.
    Local {
        cwd: String,
    },
    Ssh {
        connection_id: String,
        path: String,
    },
}

/// F-18.2 / F-24.5: abre el PTY. `on_output` recibe trozos de texto y `on_exit` el código de salida.
pub async fn open_session(
    tab_id: String,
    target: SessionTarget,
    cols: u16,
    rows: u16,
    on_output: impl Fn(String) + 'static,
    on_exit: impl Fn(TerminalExitDto) + 'static,
) -> Result<TerminalOpenedDto, ErrorDto> {
    install_acks();
    let output = ipc::channel(move |value| {
        if let Some(text) = text_payload(&value) {
            on_output(text);
        }
    })?;
    let exit = ipc::channel(move |value| {
        if let Some(raw) = value.as_string()
            && let Ok(parsed) = js_sys::JSON::parse(&raw)
            && let Ok(dto) = serde_wasm_bindgen::from_value::<TerminalExitDto>(parsed)
        {
            on_exit(dto);
        }
    })?;

    let args = Object::new();
    let command = match &target {
        SessionTarget::Local { cwd } => {
            set(&args, "cwd", &JsValue::from_str(cwd))?;
            "terminal_open"
        }
        SessionTarget::Ssh {
            connection_id,
            path,
        } => {
            // Solo viajan el id de la conexión y la ruta: el backend construye `ssh` (ADR-0010).
            set(&args, "connectionId", &JsValue::from_str(connection_id))?;
            set(&args, "path", &JsValue::from_str(path))?;
            "terminal_open_ssh"
        }
    };
    set(&args, "cols", &JsValue::from_f64(f64::from(cols)))?;
    set(&args, "rows", &JsValue::from_f64(f64::from(rows)))?;
    set(&args, "onOutput", output.value())?;
    set(&args, "onExit", exit.value())?;

    let opened: TerminalOpenedDto = from_js(ipc::invoke(command, &args).await?)?;
    SESSIONS.with(|s| {
        s.borrow_mut().insert(
            tab_id,
            LiveSession {
                session_id: opened.id.clone(),
                _channels: (output, exit),
            },
        );
    });
    Ok(opened)
}

pub async fn write(session_id: String, data: String) {
    let args = Object::new();
    if set(&args, "id", &JsValue::from_str(&session_id)).is_err()
        || set(&args, "data", &JsValue::from_str(&data)).is_err()
    {
        return;
    }
    let _ = ipc::invoke("terminal_write", &args).await;
}

/// Control de flujo (#331): xterm terminó de pintar `bytes` (UTF-8) de salida de la sesión.
async fn ack(session_id: String, bytes: usize) {
    let args = Object::new();
    if set(&args, "id", &JsValue::from_str(&session_id)).is_err()
        || set(&args, "bytes", &JsValue::from_f64(bytes as f64)).is_err()
    {
        return;
    }
    let _ = ipc::invoke("terminal_ack", &args).await;
}

pub async fn resize(session_id: String, cols: u16, rows: u16) {
    let args = Object::new();
    if set(&args, "id", &JsValue::from_str(&session_id)).is_err()
        || set(&args, "cols", &JsValue::from_f64(f64::from(cols))).is_err()
        || set(&args, "rows", &JsValue::from_f64(f64::from(rows))).is_err()
    {
        return;
    }
    let _ = ipc::invoke("terminal_resize", &args).await;
}

/// Cierra la sesión en Rust y libera los canales de la pestaña.
pub async fn close(tab_id: String, session_id: Option<String>) {
    SESSIONS.with(|s| {
        s.borrow_mut().remove(&tab_id);
    });
    let Some(session_id) = session_id else { return };
    let args = Object::new();
    if set(&args, "id", &JsValue::from_str(&session_id)).is_err() {
        return;
    }
    let _ = ipc::invoke("terminal_close", &args).await;
}

fn arka_term() -> Option<JsValue> {
    let window = web_sys::window()?;
    Reflect::get(&window, &JsValue::from_str("arkaTerm"))
        .ok()
        .filter(|value| !value.is_undefined() && !value.is_null())
}

fn call(method: &str, id: &str, element: Option<&web_sys::HtmlElement>) -> bool {
    let Some(api) = arka_term() else { return false };
    let Ok(function) = Reflect::get(&api, &JsValue::from_str(method)) else {
        return false;
    };
    let Ok(function) = function.dyn_into::<Function>() else {
        return false;
    };
    let id = JsValue::from_str(id);
    let result = match element {
        Some(element) => function.call2(&api, &id, element),
        None => function.call1(&api, &id),
    };
    result.map(|v| v.as_bool().unwrap_or(true)).unwrap_or(false)
}

/// Monta xterm en el contenedor de la pestaña (idempotente). Si la pestaña ya tenía terminal (el
/// panel se desmontó al cambiar de repositorio), lo recupera con su historial.
pub fn mount(id: &str, element: &web_sys::HtmlElement) -> bool {
    call("create", id, Some(element))
}

pub fn fit(id: &str) {
    call("fit", id, None);
}

pub fn focus(id: &str) {
    call("focus", id, None);
}

/// Pinta un lote de salida. `data.len()` (bytes UTF-8) viaja para que el acuse de xterm use la
/// misma unidad que cuenta el control de flujo en Rust.
pub fn write_output(id: &str, data: &str) {
    let Some(api) = arka_term() else { return };
    if let Ok(function) = Reflect::get(&api, &JsValue::from_str("write"))
        && let Ok(function) = function.dyn_into::<Function>()
    {
        let _ = function.call3(
            &api,
            &JsValue::from_str(id),
            &JsValue::from_str(data),
            &JsValue::from_f64(data.len() as f64),
        );
    }
}

/// El panel se desmonta pero la sesión sigue viva: xterm conserva el historial y la salida nueva.
pub fn detach(id: &str) {
    call("detach", id, None);
}

/// Destruye xterm: solo al cerrar la pestaña de terminal o su repositorio.
pub fn dispose(id: &str) {
    call("dispose", id, None);
}

pub fn refresh_theme() {
    let Some(api) = arka_term() else { return };
    if let Ok(function) = Reflect::get(&api, &JsValue::from_str("refreshTheme"))
        && let Ok(function) = function.dyn_into::<Function>()
    {
        let _ = function.call0(&api);
    }
}

/// Extrae `{ id, data }` de un `CustomEvent` de xterm.
pub fn data_event(event: &web_sys::Event) -> Option<(String, String)> {
    let detail = Reflect::get(&JsValue::from(event), &JsValue::from_str("detail")).ok()?;
    let id = Reflect::get(&detail, &JsValue::from_str("id"))
        .ok()?
        .as_string()?;
    let data = Reflect::get(&detail, &JsValue::from_str("data"))
        .ok()?
        .as_string()?;
    Some((id, data))
}

/// Extrae `{ id, bytes }` del acuse `arka-term-ack` de xterm.
fn ack_event(event: &web_sys::Event) -> Option<(String, usize)> {
    let detail = Reflect::get(&JsValue::from(event), &JsValue::from_str("detail")).ok()?;
    let id = Reflect::get(&detail, &JsValue::from_str("id"))
        .ok()?
        .as_string()?;
    let bytes = Reflect::get(&detail, &JsValue::from_str("bytes"))
        .ok()?
        .as_f64()?;
    (bytes.is_finite() && bytes > 0.0).then_some((id, bytes as usize))
}

/// Extrae `{ id, cols, rows }` de un `CustomEvent` de xterm.
pub fn resize_event(event: &web_sys::Event) -> Option<(String, u16, u16)> {
    let detail = Reflect::get(&JsValue::from(event), &JsValue::from_str("detail")).ok()?;
    let id = Reflect::get(&detail, &JsValue::from_str("id"))
        .ok()?
        .as_string()?;
    let cols = Reflect::get(&detail, &JsValue::from_str("cols"))
        .ok()?
        .as_f64()?;
    let rows = Reflect::get(&detail, &JsValue::from_str("rows"))
        .ok()?
        .as_f64()?;
    Some((
        id,
        cols.clamp(1.0, 65535.0) as u16,
        rows.clamp(1.0, 65535.0) as u16,
    ))
}

/// F-18.6: cierra todas las terminales de un worktree antes de borrarlo.
/// Espera a que el backend haya matado los PTY para que la carpeta quede libre.
/// Devuelve cuántas pestañas se han cerrado.
///
/// #400: recibe el `Store` en vez de buscarlo en el contexto: se llama desde tareas
/// `spawn_local`, que no tienen owner reactivo, y `Store::get()` hacía panic (la app se
/// quedaba con el spinner para siempre y git nunca llegaba a ejecutarse).
pub async fn close_worktree(store: crate::store::Store, repo: &str, worktree: &str) -> usize {
    let tabs = store
        .terminals(repo)
        .get_untracked()
        .into_iter()
        .filter(|tab| tab.worktree == worktree)
        .collect::<Vec<_>>();
    for tab in &tabs {
        dispose(&tab.id);
        close(tab.id.clone(), tab.session_id.clone()).await;
        store.remove_terminal(repo, &tab.id);
    }
    tabs.len()
}
