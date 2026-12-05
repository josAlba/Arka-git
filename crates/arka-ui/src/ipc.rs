//! Puente IPC con el backend Tauri (ADR-0008).
//!
//! Usa `window.__TAURI__.core` (`app.withGlobalTauri: true`):
//! - `invoke("dispatch", { kind, messageType, payload })` → `M::Output` o rechazo `{ code, message }`.
//! - `invoke("dispatch_stream", { id, kind, messageType, payload, onChunk: Channel })` → igual, con fragmentos por el canal.
//! - `invoke("cancel_stream", { id })`.

use std::cell::Cell;
use std::future::Future;

use arka_contract::{ErrorDto, Message, MessageKind};
use js_sys::{Array, Function, Object, Promise, Reflect};
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

fn err(code: &str, message: impl Into<String>) -> ErrorDto {
    ErrorDto {
        code: code.into(),
        message: message.into(),
    }
}

/// Convierte un rechazo de JS en `ErrorDto` (acepta `{ code, message }`, `Error` o texto).
fn js_error(value: JsValue) -> ErrorDto {
    if let Ok(e) = serde_wasm_bindgen::from_value::<ErrorDto>(value.clone()) {
        return e;
    }
    if let Some(s) = value.as_string() {
        return err("ipc.error", s);
    }
    if let Some(e) = value.dyn_ref::<js_sys::Error>() {
        return err("ipc.error", String::from(e.message()));
    }
    err("ipc.error", format!("{value:?}"))
}

fn get(target: &JsValue, key: &str) -> Result<JsValue, ErrorDto> {
    Reflect::get(target, &JsValue::from_str(key)).map_err(js_error)
}

fn set(target: &Object, key: &str, value: &JsValue) -> Result<(), ErrorDto> {
    Reflect::set(target, &JsValue::from_str(key), value)
        .map(|_| ())
        .map_err(js_error)
}

/// `window.__TAURI__.core`.
fn tauri_core() -> Result<JsValue, ErrorDto> {
    let tauri = get(&js_sys::global(), "__TAURI__")?;
    if tauri.is_undefined() || tauri.is_null() {
        return Err(err(
            "ipc.unavailable",
            "La API de Tauri no está disponible (window.__TAURI__).",
        ));
    }
    get(&tauri, "core")
}

fn to_js<T: Serialize + ?Sized>(value: &T) -> Result<JsValue, ErrorDto> {
    value
        .serialize(&serde_wasm_bindgen::Serializer::json_compatible())
        .map_err(|e| err("ipc.serialize", e.to_string()))
}

fn from_js<T: DeserializeOwned>(value: JsValue) -> Result<T, ErrorDto> {
    serde_wasm_bindgen::from_value(value).map_err(|e| err("ipc.deserialize", e.to_string()))
}

fn kind_str(kind: MessageKind) -> &'static str {
    match kind {
        MessageKind::Query => "query",
        MessageKind::Command => "command",
    }
}

/// `{ kind, messageType, payload }` para un mensaje del contrato.
fn message_args<M: Message>(msg: &M) -> Result<Object, ErrorDto> {
    let args = Object::new();
    set(&args, "kind", &JsValue::from_str(kind_str(M::KIND)))?;
    set(&args, "messageType", &JsValue::from_str(M::TYPE))?;
    set(&args, "payload", &to_js(msg)?)?;
    Ok(args)
}

pub(crate) async fn invoke(cmd: &str, args: &JsValue) -> Result<JsValue, ErrorDto> {
    let core = tauri_core()?;
    let invoke: Function = get(&core, "invoke")?
        .dyn_into()
        .map_err(|_| err("ipc.unavailable", "__TAURI__.core.invoke no es una función"))?;
    let promise: Promise = invoke
        .call2(&core, &JsValue::from_str(cmd), args)
        .map_err(js_error)?
        .dyn_into()
        .map_err(js_error)?;
    JsFuture::from(promise).await.map_err(js_error)
}

/// Canal Tauri vivo mientras dure la suscripción (terminal, F-18). Al soltarlo, JS deja de
/// entregar mensajes.
pub struct ChannelHandle {
    channel: JsValue,
    _handler: Closure<dyn FnMut(JsValue)>,
}

impl ChannelHandle {
    pub fn value(&self) -> &JsValue {
        &self.channel
    }
}

/// Crea un `Channel` de Tauri y retiene su `onmessage` en Rust.
pub fn channel(mut on_message: impl FnMut(JsValue) + 'static) -> Result<ChannelHandle, ErrorDto> {
    let core = tauri_core()?;
    let ctor: Function = get(&core, "Channel")?
        .dyn_into()
        .map_err(|_| err("ipc.unavailable", "__TAURI__.core.Channel no disponible"))?;
    let channel = Reflect::construct(&ctor, &Array::new()).map_err(js_error)?;
    let handler = Closure::<dyn FnMut(JsValue)>::new(move |value: JsValue| on_message(value));
    Reflect::set(&channel, &JsValue::from_str("onmessage"), handler.as_ref()).map_err(js_error)?;
    Ok(ChannelHandle {
        channel,
        _handler: handler,
    })
}

/// Envía una query o un command y espera su resultado tipado.
pub async fn call<M: Message>(msg: M) -> Result<M::Output, ErrorDto> {
    let args = message_args(&msg)?;
    let value = invoke("dispatch", &args).await?;
    from_js(value)
}

/// Cancela un stream en curso (`cancel_stream`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cancel {
    id: String,
}

impl Cancel {
    pub fn cancel(&self) {
        let id = self.id.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let args = Object::new();
            if set(&args, "id", &JsValue::from_str(&id)).is_ok() {
                let _ = invoke("cancel_stream", &args).await;
            }
        });
    }
}

thread_local! {
    static NEXT_STREAM: Cell<u64> = const { Cell::new(0) };
    /// Manejador vacío compartido (sin `new Function`, compatible con la CSP).
    static NOOP: JsValue = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {}).into_js_value();
}

fn next_stream_id() -> String {
    let n = NEXT_STREAM.with(|c| {
        let v = c.get() + 1;
        c.set(v);
        v
    });
    format!("s{}-{n}", js_sys::Date::now() as u64)
}

/// Lanza un mensaje en streaming: `on_chunk` recibe los fragmentos de texto antes del resultado.
pub fn stream<M: Message>(
    msg: M,
    on_chunk: impl Fn(String) + 'static,
) -> (impl Future<Output = Result<M::Output, ErrorDto>>, Cancel) {
    let id = next_stream_id();
    let cancel = Cancel { id: id.clone() };
    let fut = async move {
        let args = message_args(&msg)?;
        let core = tauri_core()?;
        let ctor: Function = get(&core, "Channel")?
            .dyn_into()
            .map_err(|_| err("ipc.unavailable", "__TAURI__.core.Channel no disponible"))?;
        let channel = Reflect::construct(&ctor, &Array::new()).map_err(js_error)?;
        let handler = Closure::<dyn FnMut(JsValue)>::new(move |chunk: JsValue| {
            let text = chunk.as_string().unwrap_or_else(|| {
                js_sys::JSON::stringify(&chunk)
                    .map(String::from)
                    .unwrap_or_default()
            });
            on_chunk(text);
        });
        Reflect::set(&channel, &JsValue::from_str("onmessage"), handler.as_ref())
            .map_err(js_error)?;
        set(&args, "id", &JsValue::from_str(&id))?;
        set(&args, "onChunk", &channel)?;
        let result = invoke("dispatch_stream", &args).await;
        // Se sustituye por un no-op (llegadas tardías) antes de soltar el manejador de Rust.
        let _ = Reflect::set(
            &channel,
            &JsValue::from_str("onmessage"),
            &NOOP.with(Clone::clone),
        );
        drop(handler);
        from_js(result?)
    };
    (fut, cancel)
}
