//! Comandos Tauri de la terminal integrada (F-18.1–F-18.3).
//!
//! **Por qué no va por el bus CQRS**: esto no es un caso de uso del dominio, es transporte
//! bidireccional de bytes de un PTY con una vida útil propia (mientras la pestaña siga abierta).
//! El bus despacha mensajes con un resultado único; aquí el resultado inicial es `{ id, title }`
//! y después llegan flujos por `Channel` y comandos sueltos (`write`, `resize`, `close`). Por eso
//! vive en la capa de composición, junto al resto de comandos de infraestructura de la ventana.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use arka_contract::{
    ErrorDto, GetSettings, SshConnectionInputDto, SshConnections, TerminalExitDto,
    TerminalOpenedDto,
};
use arka_core::shared::{AppResult, Bus, Ctx};
use arka_core::ssh::domain::{RemotePath, SshConnection};
use arka_infra::SshCli;
use arka_infra::terminal::{
    DEFAULT_COLS, DEFAULT_ROWS, OutputEvent, PtyOptions, PtySession, resolve_shell, terminal_title,
};
use tauri::State;

/// #338: cada cuánto mira el hilo vigía si el shell ha terminado. El aviso de salida no
/// necesita más precisión y así no se despierta 40 veces por segundo por pestaña.
const EXIT_POLL: Duration = Duration::from_millis(200);
use tauri::ipc::Channel;

use tauri::webview::PageLoadEvent;

use crate::background::MAIN_WINDOW;
use crate::ipc::AppState;

/// Sesiones PTY vivas, compartidas por todos los comandos de terminal.
#[derive(Default)]
pub struct TerminalSessions {
    sessions: Mutex<HashMap<String, Arc<PtySession>>>,
}

impl TerminalSessions {
    pub fn new() -> Self {
        Self::default()
    }

    fn put(&self, id: String, session: Arc<PtySession>) -> AppResult<()> {
        let mut sessions = self.sessions.lock().map_err(|_| {
            arka_core::shared::DomainError::new("terminal.lock", "Terminal no disponible")
        })?;
        sessions.insert(id, session);
        Ok(())
    }

    fn get(&self, id: &str) -> AppResult<Arc<PtySession>> {
        self.sessions
            .lock()
            .map_err(|_| {
                arka_core::shared::DomainError::new("terminal.lock", "Terminal no disponible")
            })?
            .get(id)
            .cloned()
            .ok_or_else(|| {
                arka_core::shared::DomainError::new(
                    "terminal.not-found",
                    "La terminal ya no está abierta",
                )
            })
    }

    /// Encola la entrada; nunca bloquea (la escribe el hilo escritor de la sesión).
    pub fn write(&self, id: &str, data: &str) -> AppResult<()> {
        self.get(id)?.write(data.as_bytes())
    }

    /// xterm pintó `bytes` de salida: libera el control de flujo.
    pub fn ack(&self, id: &str, bytes: usize) -> AppResult<()> {
        self.get(id)?.ack_output(bytes);
        Ok(())
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> AppResult<()> {
        self.get(id)?.resize(cols, rows)
    }

    /// Cierra una sesión: la quita del mapa y termina los procesos del PTY (`SIGHUP` y, tras
    /// un margen, `SIGKILL`) sin bloquear.
    pub fn close(&self, id: &str) {
        let session = self
            .sessions
            .lock()
            .ok()
            .and_then(|mut sessions| sessions.remove(id));
        if let Some(session) = session {
            session.close();
        }
    }

    /// Saca del mapa todas las sesiones para cerrarlas.
    fn drain(&self) -> Vec<Arc<PtySession>> {
        self.sessions
            .lock()
            .map(|mut sessions| sessions.drain().map(|(_, s)| s).collect())
            .unwrap_or_default()
    }

    /// Cierra todas las terminales sin bloquear: la página que las mostraba ya no existe.
    pub fn close_all(&self) {
        for session in self.drain() {
            session.close();
        }
    }

    /// Cierra todas las terminales y espera a que terminen (al salir de la app).
    pub fn close_all_and_wait(&self) {
        PtySession::close_all_and_wait(&self.drain());
    }

    fn remove_finished(&self, id: &str) {
        if let Ok(mut sessions) = self.sessions.lock() {
            sessions.remove(id);
        }
    }

    /// Abre el PTY, guarda la sesión y lanza los hilos de salida/espera.
    fn open(
        self: &Arc<Self>,
        id: String,
        opts: PtyOptions,
        on_output: Channel<String>,
        on_exit: Channel<String>,
    ) -> AppResult<()> {
        let session = Arc::new(PtySession::spawn(opts)?);
        self.put(id.clone(), session.clone())?;

        // Lotes UTF-8 completos (~16 ms / 64 KiB) con control de flujo: la UI acusa cada lote con
        // `terminal_ack` cuando xterm lo ha pintado.
        let started = session.start_output(move |event| match event {
            OutputEvent::Data(text) => on_output.send(text).is_ok(),
            OutputEvent::End => true,
        });
        if let Err(e) = started {
            self.close(&id);
            return Err(e);
        }

        // La espera va en su propio hilo: el lector puede bloquearse si un nieto mantiene el PTY
        // abierto, pero el evento de salida del shell debe llegar en cuanto el shell termina.
        let waiter_sessions = Arc::clone(self);
        let waiter_session = session;
        let exit_id = id.clone();
        thread::spawn(move || {
            let code = loop {
                match waiter_session.try_wait() {
                    Ok(Some(code)) => break Some(code),
                    Ok(None) => thread::sleep(EXIT_POLL),
                    Err(_) => break None,
                }
            };
            if let Ok(payload) = serde_json::to_string(&TerminalExitDto {
                id: exit_id.clone(),
                code,
            }) {
                let _ = on_exit.send(payload);
            }
            waiter_sessions.remove_finished(&exit_id);
        });

        Ok(())
    }
}

/// ¿Esta carga deja sin dueño las terminales abiertas? Solo la ventana principal las tiene; en la
/// primera carga aún no hay ninguna.
pub fn page_load_orphans_terminals(window: &str, event: PageLoadEvent) -> bool {
    window == MAIN_WINDOW && event == PageLoadEvent::Started
}

/// Auditoría A5 (#413): el shell local sale de Ajustes, leídos en el lado Rust por el bus. La
/// webview no puede elegir el programa (un XSS lanzaría cualquier binario).
async fn configured_shell(bus: &Bus) -> Option<String> {
    bus.dispatch(GetSettings, &Ctx::default())
        .await
        .ok()
        .and_then(|s| s.terminal_shell)
}

/// Abre una pestaña de terminal en `cwd` (F-18.2).
///
/// El shell es el de Ajustes; si falta se usa `$SHELL` (Unix) o PowerShell (Windows).
/// Los datos llegan por `on_output` y el código de salida por `on_exit` aunque este comando ya
/// haya retornado.
#[tauri::command]
pub async fn terminal_open(
    state: State<'_, Arc<AppState>>,
    cwd: String,
    cols: u16,
    rows: u16,
    on_output: Channel<String>,
    on_exit: Channel<String>,
) -> Result<TerminalOpenedDto, ErrorDto> {
    let platform = std::env::consts::OS;
    let env_shell = std::env::var("SHELL").ok();
    let configured = configured_shell(&state.bus).await;
    let shell = resolve_shell(platform, configured.as_deref(), env_shell.as_deref());
    let title = terminal_title(&cwd, &shell);
    let id = uuid::Uuid::new_v4().to_string();
    let opts = PtyOptions {
        shell: shell.clone(),
        args: Vec::new(),
        cwd: std::path::PathBuf::from(&cwd),
        cols: if cols == 0 { DEFAULT_COLS } else { cols },
        rows: if rows == 0 { DEFAULT_ROWS } else { rows },
        env: Vec::new(),
    };
    state
        .terminals
        .open(id.clone(), opts, on_output, on_exit)
        .map_err(ErrorDto::from)?;
    Ok(TerminalOpenedDto { id, title })
}

/// Envía texto al PTY (teclado y pegado de xterm).
///
/// Es `async` para que Tauri no lo ejecute en el hilo principal, y además solo encola: la escritura
/// real la hace el hilo escritor de la sesión, aunque el programa no esté leyendo.
#[tauri::command]
pub async fn terminal_write(
    state: State<'_, Arc<AppState>>,
    id: String,
    data: String,
) -> Result<(), ErrorDto> {
    state.terminals.write(&id, &data).map_err(ErrorDto::from)
}

/// Acuse de xterm: ha terminado de pintar `bytes` (UTF-8) de un lote de salida.
#[tauri::command]
pub async fn terminal_ack(
    state: State<'_, Arc<AppState>>,
    id: String,
    bytes: usize,
) -> Result<(), ErrorDto> {
    state.terminals.ack(&id, bytes).map_err(ErrorDto::from)
}

/// Redimensiona el PTY cuando cambia el panel (SIGWINCH a los programas TUI).
#[tauri::command]
pub fn terminal_resize(
    state: State<'_, Arc<AppState>>,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), ErrorDto> {
    state
        .terminals
        .resize(&id, cols, rows)
        .map_err(ErrorDto::from)
}

/// Cierra la sesión y mata el shell.
#[tauri::command]
pub fn terminal_close(state: State<'_, Arc<AppState>>, id: String) -> Result<(), ErrorDto> {
    state.terminals.close(&id);
    Ok(())
}

/// F-24.5: abre una terminal remota (`ssh -t … 'cd <ruta> && exec "$SHELL" -l'`) en el PTY.
///
/// La UI solo envía el id de la conexión guardada y la ruta remota: el programa y sus argumentos se
/// construyen aquí con los value objects del dominio (ADR-0010). No usa `BatchMode`: si `ssh`
/// necesita una passphrase o contraseña la pide dentro de la terminal y Arka nunca la ve.
#[tauri::command]
pub async fn terminal_open_ssh(
    state: State<'_, Arc<AppState>>,
    connection_id: String,
    path: String,
    cols: u16,
    rows: u16,
    on_output: Channel<String>,
    on_exit: Channel<String>,
) -> Result<TerminalOpenedDto, ErrorDto> {
    let saved = state
        .bus
        .dispatch(SshConnections, &Ctx::default())
        .await
        .map_err(ErrorDto::from)?
        .into_iter()
        .find(|c| c.id == connection_id)
        .ok_or_else(|| ErrorDto::new("ssh.connection-not-found", "La conexión SSH ya no existe"))?;
    // Se vuelve a validar: lo que llega al PTY pasa siempre por el dominio.
    let connection = SshConnection::from_input(
        saved.id.clone(),
        &SshConnectionInputDto {
            name: saved.name,
            host: saved.host,
            port: saved.port,
            user: saved.user,
            auth: saved.auth,
        },
    )
    .map_err(ErrorDto::from)?;
    let remote = RemotePath::parse(&path).map_err(ErrorDto::from)?;
    let cwd = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let id = uuid::Uuid::new_v4().to_string();
    let opts = PtyOptions {
        shell: SshCli::new().program(),
        args: arka_infra::ssh::terminal_args(&connection, &remote),
        cwd,
        cols: if cols == 0 { DEFAULT_COLS } else { cols },
        rows: if rows == 0 { DEFAULT_ROWS } else { rows },
        env: Vec::new(),
    };
    state
        .terminals
        .open(id.clone(), opts, on_output, on_exit)
        .map_err(ErrorDto::from)?;
    Ok(TerminalOpenedDto {
        id,
        title: format!("{} · ssh", connection.label()),
    })
}

#[cfg(test)]
mod exit_poll_tests {
    use super::*;

    #[test]
    fn issue_338_el_vigia_de_salida_no_sondea_en_bucle_corto() {
        let poll = EXIT_POLL.as_millis();
        assert!((200..=250).contains(&poll), "{poll} ms");
    }
}

#[cfg(test)]
mod tests {
    use arka_contract::AppSettingsDto;
    use arka_core::shared::Handler;
    use async_trait::async_trait;

    use super::*;

    struct FixedSettings(Option<String>);

    #[async_trait]
    impl Handler<GetSettings> for FixedSettings {
        async fn handle(&self, _msg: GetSettings, _ctx: &Ctx) -> AppResult<AppSettingsDto> {
            Ok(AppSettingsDto {
                terminal_shell: self.0.clone(),
                ..AppSettingsDto::default()
            })
        }
    }

    #[test]
    fn f_18_recargar_la_ventana_principal_deja_huerfanas_sus_terminales() {
        assert!(page_load_orphans_terminals("main", PageLoadEvent::Started));
        assert!(!page_load_orphans_terminals(
            "main",
            PageLoadEvent::Finished
        ));
        assert!(
            !page_load_orphans_terminals("assistant-0", PageLoadEvent::Started),
            "abrir el asistente en su ventana no cierra terminales"
        );
    }

    #[tokio::test]
    async fn audit_a5_el_shell_local_sale_de_los_ajustes() {
        let bus = Bus::new().register::<GetSettings, _>(FixedSettings(Some("/bin/zsh".into())));
        assert_eq!(configured_shell(&bus).await.as_deref(), Some("/bin/zsh"));
        // Sin ajustes legibles se usa el shell por defecto del sistema, nunca uno del IPC.
        assert_eq!(configured_shell(&Bus::new()).await, None);
    }
}
