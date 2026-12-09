//! Router IPC (ADR-0003/0008): un único punto de entrada hacia los buses CQRS.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use arka_contract::{ErrorDto, MessageKind};
use arka_core::shared::{Bus, Ctx};
use serde_json::Value;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use crate::terminal::TerminalSessions;

pub struct AppState {
    pub bus: Bus,
    pub streams: Mutex<HashMap<String, Ctx>>,
    /// F-18: sesiones PTY vivas de la ventana (transporte, no dominio).
    pub terminals: Arc<TerminalSessions>,
}

impl AppState {
    pub fn new(bus: Bus) -> Self {
        Self {
            bus,
            streams: Mutex::new(HashMap::new()),
            terminals: Arc::new(TerminalSessions::new()),
        }
    }

    /// F-18.5/F-18.6: cierra todas las terminales al salir de la app.
    pub fn close_all_terminals(&self) {
        self.terminals.close_all();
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
    app: AppHandle,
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
    // F-42: la bandeja muestra cuántas operaciones hay en curso.
    crate::background::refresh_status(&app);
    let result = state
        .bus
        .dispatch_json(kind, &message_type, payload, &ctx)
        .await;
    state.streams.lock().map_err(lock_error)?.remove(&id);
    crate::background::refresh_status(&app);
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
    ErrorDto::new("ipc.lock", "Estado interno no disponible")
}
