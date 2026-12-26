//! Router IPC (ADR-0003/0008): un único punto de entrada hacia los buses CQRS.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use arka_contract::{ErrorDto, Message, MessageKind, RestartApp};
use arka_core::shared::{Bus, Ctx};
use serde_json::Value;
use tauri::ipc::Channel;
use tauri::{AppHandle, State};

use crate::terminal::TerminalSessions;

/// #337: streams en curso por id. Rechaza ids duplicados, se recupera de un mutex envenenado y
/// cada registro se libera con su [`StreamGuard`] (también si el futuro se abandona).
#[derive(Clone, Default)]
pub struct StreamRegistry {
    inner: Arc<Mutex<HashMap<String, Ctx>>>,
}

impl StreamRegistry {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Ctx>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Registra un stream; un id ya en uso es un error y no toca el stream existente.
    pub fn register(&self, id: &str, ctx: Ctx) -> Result<StreamGuard, ErrorDto> {
        let mut streams = self.lock();
        if streams.contains_key(id) {
            return Err(ErrorDto::new(
                "ipc.stream-duplicate",
                "Ya hay una operación en curso con ese identificador",
            ));
        }
        streams.insert(id.to_string(), ctx);
        Ok(StreamGuard {
            registry: self.clone(),
            id: id.to_string(),
            on_release: None,
        })
    }

    /// Cancelación cooperativa; devuelve si el stream existía.
    pub fn cancel(&self, id: &str) -> bool {
        self.lock().get(id).map(Ctx::cancel).is_some()
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }
}

/// Quita el stream del registro al soltarse y avisa a `on_release`.
pub struct StreamGuard {
    registry: StreamRegistry,
    id: String,
    on_release: Option<Box<dyn FnOnce() + Send>>,
}

impl StreamGuard {
    pub fn on_release(mut self, f: impl FnOnce() + Send + 'static) -> Self {
        self.on_release = Some(Box::new(f));
        self
    }
}

impl Drop for StreamGuard {
    fn drop(&mut self) {
        self.registry.lock().remove(&self.id);
        if let Some(f) = self.on_release.take() {
            f();
        }
    }
}

/// F-42.3: commands sin streaming en curso (commit, merge, rebase…). Cuentan como trabajo en curso
/// al salir; las queries no, porque interrumpirlas no deja nada a medias.
#[derive(Clone, Default)]
pub struct RunningCommands {
    running: Arc<AtomicUsize>,
}

impl RunningCommands {
    /// Cuenta el mensaje hasta que se suelte el guard. `None` si no es trabajo que proteger: una
    /// query o el propio reinicio, que se bloquearía a sí mismo.
    pub fn begin(&self, kind: MessageKind, message_type: &str) -> Option<CommandGuard> {
        if kind != MessageKind::Command || message_type == RestartApp::TYPE {
            return None;
        }
        self.running.fetch_add(1, Ordering::SeqCst);
        Some(CommandGuard(self.running.clone()))
    }

    pub fn len(&self) -> usize {
        self.running.load(Ordering::SeqCst)
    }
}

/// Descuenta el command al soltarse, también si el futuro se abandona.
pub struct CommandGuard(Arc<AtomicUsize>);

impl Drop for CommandGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct AppState {
    pub bus: Bus,
    pub streams: StreamRegistry,
    pub commands: RunningCommands,
    /// F-18: sesiones PTY vivas de la ventana (transporte, no dominio).
    pub terminals: Arc<TerminalSessions>,
}

impl AppState {
    pub fn new(bus: Bus) -> Self {
        Self {
            bus,
            streams: StreamRegistry::default(),
            commands: RunningCommands::default(),
            terminals: Arc::new(TerminalSessions::new()),
        }
    }

    /// F-42.3: operaciones que se interrumpirían al salir o reiniciar.
    pub fn operations_running(&self) -> usize {
        self.streams.len() + self.commands.len()
    }

    /// F-18.5/F-18.6: cierra todas las terminales al salir de la app (espera, como mucho, el margen de cierre).
    pub fn close_all_terminals(&self) {
        self.terminals.close_all_and_wait();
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
    let _guard = state.commands.begin(kind, &message_type);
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
    let guard = state.streams.register(&id, ctx.clone())?;
    // F-42: la bandeja muestra cuántas operaciones hay en curso; también al abandonar el futuro.
    crate::background::refresh_status(&app);
    let _guard = guard.on_release(move || crate::background::refresh_status(&app));
    state
        .bus
        .dispatch_json(kind, &message_type, payload, &ctx)
        .await
        .map_err(Into::into)
}

/// Cancela un streaming en curso (cancelación cooperativa).
#[tauri::command]
pub fn cancel_stream(state: State<'_, Arc<AppState>>, id: String) -> Result<(), ErrorDto> {
    state.streams.cancel(&id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::{GetSettings, UpdateSettings};
    use std::sync::atomic::AtomicBool;

    #[test]
    fn f_42_3_los_commands_cuentan_como_trabajo_en_curso_y_las_queries_no() {
        let state = AppState::new(Bus::new());
        assert_eq!(state.operations_running(), 0);

        let query = state.commands.begin(GetSettings::KIND, GetSettings::TYPE);
        assert!(query.is_none());
        let command = state
            .commands
            .begin(UpdateSettings::KIND, UpdateSettings::TYPE);
        assert_eq!(state.operations_running(), 1);
        let stream = state.streams.register("s1", Ctx::default()).unwrap();
        assert_eq!(state.operations_running(), 2);

        drop(command);
        drop(stream);
        assert_eq!(state.operations_running(), 0);
    }

    #[test]
    fn f_34_3_el_reinicio_no_se_cuenta_a_si_mismo() {
        let commands = RunningCommands::default();
        let _restart = commands.begin(RestartApp::KIND, RestartApp::TYPE);
        assert_eq!(commands.len(), 0);
    }

    #[tokio::test]
    async fn f_42_3_un_command_abandonado_deja_de_contar() {
        let commands = RunningCommands::default();
        let inner = commands.clone();
        let task = tokio::spawn(async move {
            let _guard = inner.begin(UpdateSettings::KIND, UpdateSettings::TYPE);
            std::future::pending::<()>().await;
        });
        while commands.len() == 0 {
            tokio::task::yield_now().await;
        }

        task.abort();
        let _ = task.await;

        assert_eq!(commands.len(), 0);
    }

    #[test]
    fn un_id_duplicado_se_rechaza_sin_tocar_el_stream_original() {
        let streams = StreamRegistry::default();
        let original = Ctx::default();
        let _first = streams.register("s1", original.clone()).unwrap();

        let duplicate = streams.register("s1", Ctx::default());

        assert_eq!(duplicate.err().unwrap().code, "ipc.stream-duplicate");
        assert!(streams.cancel("s1"));
        assert!(original.is_cancelled(), "sigue registrado el primer stream");
        assert_eq!(streams.len(), 1);
    }

    #[test]
    fn soltar_el_guard_libera_el_stream_y_avisa() {
        let streams = StreamRegistry::default();
        let released = Arc::new(AtomicBool::new(false));
        let flag = released.clone();
        let guard = streams
            .register("s1", Ctx::default())
            .unwrap()
            .on_release(move || flag.store(true, Ordering::SeqCst));

        drop(guard);

        assert_eq!(streams.len(), 0);
        assert!(released.load(Ordering::SeqCst));
        assert!(!streams.cancel("s1"));
        assert!(streams.register("s1", Ctx::default()).is_ok());
    }

    #[tokio::test]
    async fn un_futuro_abandonado_no_deja_el_stream_registrado() {
        let streams = StreamRegistry::default();
        let registry = streams.clone();
        let task = tokio::spawn(async move {
            let _guard = registry.register("s1", Ctx::default()).unwrap();
            std::future::pending::<()>().await;
        });
        while streams.len() == 0 {
            tokio::task::yield_now().await;
        }

        task.abort();
        let _ = task.await;

        assert_eq!(streams.len(), 0);
    }

    #[test]
    fn un_mutex_envenenado_se_recupera() {
        let streams = StreamRegistry::default();
        let _guard = streams.register("s1", Ctx::default()).unwrap();
        let inner = streams.inner.clone();
        let _ = std::thread::spawn(move || {
            let _lock = inner.lock().unwrap();
            panic!("envenena el mutex");
        })
        .join();

        assert!(streams.inner.is_poisoned());
        assert_eq!(streams.len(), 1);
        assert!(streams.cancel("s1"));
        assert!(streams.register("s2", Ctx::default()).is_ok());
    }
}
