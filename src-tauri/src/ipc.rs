//! Router IPC (ADR-0003/0008): un único punto de entrada hacia los buses CQRS.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use arka_contract::{ErrorDto, MessageKind};
use arka_core::shared::{Bus, Ctx};
use serde_json::Value;
use tauri::State;
use tauri::ipc::Channel;

pub struct AppState {
    pub bus: Bus,
    pub streams: Mutex<HashMap<String, Ctx>>,
}

impl AppState {
    pub fn new(bus: Bus) -> Self {
        Self {
            bus,
            streams: Mutex::new(HashMap::new()),
        }
    }
}

/// Query o command sin streaming.
#[tauri::command]
pub async fn dispatch(
    state: State<'_, Arc<AppState>>,
    kind: MessageKind,
    message_type: String,
    payload: Value,
) -> Result<Value, ErrorDto> {
    state
        .bus
        .dispatch_json(kind, &message_type, payload, &Ctx::default())
        .await
        .map_err(Into::into)
}

/// Query o command con streaming: los fragmentos (texto de la IA, progreso de git) llegan por `on_chunk`.
#[tauri::command]
pub async fn dispatch_stream(
    state: State<'_, Arc<AppState>>,
    id: String,
    kind: MessageKind,
    message_type: String,
    payload: Value,
    on_chunk: Channel<String>,
) -> Result<Value, ErrorDto> {
    let ctx = Ctx::with_sink(Arc::new(move |chunk| {
        let _ = on_chunk.send(chunk);
    }));
    state
        .streams
        .lock()
        .map_err(lock_error)?
        .insert(id.clone(), ctx.clone());
    let result = state
        .bus
        .dispatch_json(kind, &message_type, payload, &ctx)
        .await;
    state.streams.lock().map_err(lock_error)?.remove(&id);
    result.map_err(Into::into)
}

/// Cancela un streaming en curso (cancelación cooperativa).
#[tauri::command]
pub fn cancel_stream(state: State<'_, Arc<AppState>>, id: String) -> Result<(), ErrorDto> {
    if let Some(ctx) = state.streams.lock().map_err(lock_error)?.get(&id) {
        ctx.cancel();
    }
    Ok(())
}

fn lock_error<T>(_: T) -> ErrorDto {
    ErrorDto {
        code: "ipc.lock".into(),
        message: "Estado interno no disponible".into(),
    }
}
