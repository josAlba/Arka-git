//! Terminal integrada (F-18): PTY nativo y apertura en la terminal del sistema.
//!
//! - **PTY** con [`portable_pty`]: el proceso hijo es un shell real (no una cadena de shell) y el
//!   llamador recibe un lector, un escritor y el control de tamaño/ciclo de vida. La UI habla con
//!   este módulo a través de los comandos Tauri de `src-tauri/src/terminal.rs`.
//! - **Terminal del sistema** (F-18.4): los candidatos por SO se calculan con una función pura
//!   ([`system_terminal_candidates`]) y se ejecutan con argumentos en array y `current_dir`, nunca
//!   concatenando una shell string con la ruta (constitución VII).

pub mod stream;

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

use arka_core::shared::{AppResult, DomainError, fail};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

pub use stream::OutputEvent;
use stream::{FlowControl, OutputPump, PumpConfig, discard_output, spawn_output_pump};

/// Tamaño inicial de la terminal (80×24 es el valor seguro de xterm).
pub const DEFAULT_COLS: u16 = 80;
pub const DEFAULT_ROWS: u16 = 24;

/// Opciones de apertura de un PTY.
#[derive(Debug, Clone)]
pub struct PtyOptions {
    /// Programa del shell (ruta o nombre en `PATH`).
    pub shell: String,
    /// Argumentos del programa (vacío para un shell; `ssh -t …` en la terminal remota, F-24.5).
    pub args: Vec<String>,
    /// Directorio de trabajo; debe existir y ser un directorio.
    pub cwd: PathBuf,
    pub cols: u16,
    pub rows: u16,
    /// Variables extra (además de `TERM` y `COLORTERM`).
    pub env: Vec<(String, String)>,
}

/// Entradas pendientes de escribir en el PTY. Si el programa no lee y la cola se llena, la
/// escritura se rechaza en lugar de bloquear al llamador.
const INPUT_QUEUE: usize = 256;

/// Salida agrupada hacia la UI: un lote cada ~16 ms o cada 64 KiB, lo que llegue antes.
pub const OUTPUT_BATCH_BYTES: usize = 64 * 1024;
pub const OUTPUT_BATCH_DELAY: Duration = Duration::from_millis(16);
/// Bytes enviados a xterm sin acuse a partir de los cuales se deja de leer el PTY.
pub const OUTPUT_HIGH_WATER: usize = 1024 * 1024;
/// Si xterm no acusa en este plazo se reanuda igualmente (pestaña destruida, acuse perdido).
pub const OUTPUT_STALL: Duration = Duration::from_secs(10);
const READ_SIZE: usize = 8192;
/// Margen entre `SIGHUP` y `SIGKILL` al cerrar: los programas guardan lo que necesiten.
#[cfg(unix)]
const HANGUP_GRACE: Duration = Duration::from_millis(500);
#[cfg(unix)]
const HANGUP_POLL: Duration = Duration::from_millis(20);

/// Sesión PTY con interior mutabilidad para poder compartirla entre los comandos Tauri.
///
/// La E/S nunca bloquea al llamador: la entrada va a un hilo escritor con cola acotada y la salida
/// la bombean dos hilos ([`stream::spawn_output_pump`]) con control de flujo.
pub struct PtySession {
    master: Mutex<Box<dyn MasterPty + Send>>,
    child: SharedChild,
    reader: Mutex<Option<Box<dyn Read + Send>>>,
    input: Mutex<Option<SyncSender<Vec<u8>>>>,
    writer_thread: JoinHandle<()>,
    pump: Mutex<Option<OutputPump>>,
    flow: Arc<FlowControl>,
    closed: AtomicBool,
}

type SharedChild = Arc<Mutex<Box<dyn Child + Send + Sync>>>;

impl std::fmt::Debug for PtySession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PtySession").finish_non_exhaustive()
    }
}

impl PtySession {
    /// Abre el PTY y lanza el shell. El `cwd` se valida antes de tocar el sistema operativo.
    pub fn spawn(opts: PtyOptions) -> AppResult<Self> {
        if opts.shell.trim().is_empty() {
            return fail("terminal.invalid-shell", "Indica el shell de la terminal");
        }
        validate_cwd(&opts.cwd)?;

        let pair = native_pty_system()
            .openpty(pty_size(opts.cols, opts.rows))
            .map_err(|e| pty_error("No se pudo abrir el PTY", e))?;

        let mut command = CommandBuilder::new(opts.shell.trim());
        command.args(&opts.args);
        command.cwd(&opts.cwd);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        for (key, value) in &opts.env {
            command.env(key, value);
        }

        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|e| pty_error("No se pudo lanzar el shell", e))?;
        // El extremo esclavo debe cerrarse en el padre; si no, el lector nunca vería EOF.
        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| pty_error("No se pudo leer del PTY", e))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| pty_error("No se pudo escribir en el PTY", e))?;
        let (input, writer_thread) = spawn_writer(writer);

        Ok(Self {
            master: Mutex::new(pair.master),
            child: Arc::new(Mutex::new(child)),
            reader: Mutex::new(Some(reader)),
            input: Mutex::new(Some(input)),
            writer_thread,
            pump: Mutex::new(None),
            flow: Arc::new(FlowControl::new(OUTPUT_HIGH_WATER, OUTPUT_STALL)),
            closed: AtomicBool::new(false),
        })
    }

    /// Entrega el lector (solo una vez) a quien quiera leer el PTY a mano.
    ///
    /// Es excluyente con [`PtySession::start_output`].
    pub fn take_reader(&self) -> Option<Box<dyn Read + Send>> {
        self.reader.lock().ok().and_then(|mut r| r.take())
    }

    /// Arranca el bombeo de salida hacia `sink` (lotes UTF-8 completos y un `End` final).
    pub fn start_output(
        &self,
        sink: impl FnMut(OutputEvent) -> bool + Send + 'static,
    ) -> AppResult<()> {
        let reader = self
            .take_reader()
            .ok_or_else(|| DomainError::new("terminal.reader", "No se pudo leer de la terminal"))?;
        let pump = spawn_output_pump(
            reader,
            Arc::clone(&self.flow),
            PumpConfig {
                read_size: READ_SIZE,
                batch_bytes: OUTPUT_BATCH_BYTES,
                batch_delay: OUTPUT_BATCH_DELAY,
            },
            sink,
        );
        *self.pump.lock().map_err(|_| lock_error())? = Some(pump);
        Ok(())
    }

    /// xterm terminó de pintar `bytes` de salida (`term.write(data, callback)`).
    pub fn ack_output(&self, bytes: usize) {
        self.flow.ack(bytes);
    }

    /// Encola `data` para el PTY sin bloquear. Falla si la sesión está cerrada o si el programa
    /// lleva tanto sin leer que la cola está llena.
    pub fn write(&self, data: &[u8]) -> AppResult<()> {
        let input = self.input.lock().map_err(|_| lock_error())?;
        let Some(input) = input.as_ref() else {
            return fail("terminal.closed", "La terminal está cerrada");
        };
        match input.try_send(data.to_vec()) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => fail(
                "terminal.busy",
                "La terminal no acepta más entrada: el programa no está leyendo",
            ),
            Err(TrySendError::Disconnected(_)) => {
                fail("terminal.closed", "La terminal está cerrada")
            }
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) -> AppResult<()> {
        let master = self.master.lock().map_err(|_| lock_error())?;
        master.resize(pty_size(cols, rows)).map_err(|e| {
            DomainError::new("terminal.resize", format!("No se pudo redimensionar: {e}"))
        })
    }

    /// Código de salida si el shell ya terminó.
    pub fn try_wait(&self) -> AppResult<Option<u32>> {
        let mut child = self.child.lock().map_err(|_| lock_error())?;
        child
            .try_wait()
            .map(|status| status.map(|s| s.exit_code()))
            .map_err(|e| {
                DomainError::new("terminal.wait", format!("No se pudo esperar al shell: {e}"))
            })
    }

    /// Cierra la sesión (pestaña): deja de aceptar entrada, libera el bombeo y termina los
    /// procesos sin bloquear al llamador.
    ///
    /// En Unix envía `SIGHUP` al shell, al primer plano y a los trabajos en segundo plano,
    /// como al cerrar cualquier terminal, y, pasado [`HANGUP_GRACE`], un hilo mata lo que siga vivo del grupo del
    /// shell y del programa en primer plano, para que el lector reciba EOF.
    pub fn close(&self) {
        if let Some(hangup) = self.hang_up() {
            thread::spawn(move || hangup.finish());
        }
    }

    /// Cierra varias sesiones y espera a que terminen (al salir de la app: los hilos de Arka no
    /// sobreviven al proceso). El margen es común a todas.
    pub fn close_all_and_wait(sessions: &[Arc<PtySession>]) {
        let hangups: Vec<_> = sessions.iter().filter_map(|s| s.hang_up()).collect();
        for hangup in hangups {
            hangup.finish();
        }
    }

    /// Primera fase del cierre. `None` si ya se había cerrado.
    fn hang_up(&self) -> Option<Hangup> {
        if self.closed.swap(true, Ordering::SeqCst) {
            return None;
        }
        self.flow.close();
        if let Ok(mut input) = self.input.lock() {
            input.take();
        }
        // Sin bombeo nadie vaciaría la salida pendiente.
        if let Some(reader) = self.take_reader() {
            thread::spawn(move || discard_output(reader));
        }
        let foreground = self
            .master
            .lock()
            .ok()
            .and_then(|m| foreground_process_group(m.as_ref()));
        Some(Hangup::start(self.pid(), foreground, self.child.clone()))
    }

    /// `true` cuando los hilos de escritura y de salida ya terminaron.
    pub fn io_finished(&self) -> bool {
        let pump_done = self
            .pump
            .lock()
            .map(|p| p.as_ref().is_none_or(OutputPump::is_finished))
            .unwrap_or(true);
        pump_done && self.writer_thread.is_finished()
    }

    pub fn pid(&self) -> Option<u32> {
        self.child.lock().ok().and_then(|c| c.process_id())
    }
}

impl Drop for PtySession {
    fn drop(&mut self) {
        self.close();
    }
}

/// Hilo escritor: vacía la cola en el PTY. Si el programa no lee, solo se bloquea este hilo; al
/// cerrarse la sesión la cola se suelta y la escritura en curso falla al morir los procesos.
fn spawn_writer(mut writer: Box<dyn Write + Send>) -> (SyncSender<Vec<u8>>, JoinHandle<()>) {
    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(INPUT_QUEUE);
    let handle = thread::spawn(move || {
        for data in rx {
            if writer
                .write_all(&data)
                .and_then(|()| writer.flush())
                .is_err()
            {
                break;
            }
        }
    });
    (tx, handle)
}

fn lock_error() -> DomainError {
    DomainError::new("terminal.lock", "La terminal no está disponible")
}

#[cfg(unix)]
fn foreground_process_group(master: &(dyn MasterPty + Send)) -> Option<i32> {
    master.process_group_leader()
}

#[cfg(not(unix))]
fn foreground_process_group(_master: &(dyn MasterPty + Send)) -> Option<i32> {
    None
}

/// Cierre en curso: ya se ha avisado a los procesos y falta comprobar que terminan.
#[cfg(unix)]
struct Hangup {
    /// Grupos por terminar: el del shell (es líder de sesión: `pgid == pid`) y el del primer plano
    /// (con control de trabajos cada orden tiene su grupo).
    groups: Vec<nix::unistd::Pid>,
    /// PID del shell, que es también el id de la sesión de todos sus trabajos.
    session: Option<u32>,
    child: SharedChild,
    deadline: Instant,
}

#[cfg(unix)]
impl Hangup {
    fn start(shell: Option<u32>, foreground: Option<i32>, child: SharedChild) -> Self {
        use nix::sys::signal::{Signal, killpg};

        let mut groups: Vec<_> = [shell.and_then(|pid| i32::try_from(pid).ok()), foreground]
            .into_iter()
            .flatten()
            .filter(|pgid| *pgid > 1)
            .map(nix::unistd::Pid::from_raw)
            .collect();
        groups.dedup();
        for group in &groups {
            let _ = killpg(*group, Signal::SIGHUP);
            // Un proceso detenido (Ctrl+Z) no atiende `SIGHUP` hasta que continúa.
            let _ = killpg(*group, Signal::SIGCONT);
        }
        Self {
            groups,
            session: shell,
            child,
            deadline: Instant::now() + HANGUP_GRACE,
        }
    }

    /// Espera a que los grupos desaparezcan y mata los que agoten el margen. Un grupo que ya no
    /// existe se olvida: su número podría reutilizarse.
    fn finish(mut self) {
        use nix::sys::signal::{Signal, killpg};

        self.hang_up_background_jobs();
        loop {
            // Recoge el shell: un zombi mantendría vivo su grupo.
            self.reap();
            self.groups.retain(|group| killpg(*group, None).is_ok());
            if self.groups.is_empty() {
                return;
            }
            if Instant::now() >= self.deadline {
                break;
            }
            thread::sleep(HANGUP_POLL);
        }
        for group in &self.groups {
            let _ = killpg(*group, Signal::SIGKILL);
        }
        // Tras `SIGKILL` el shell termina enseguida; se recoge para no dejar un zombi.
        let limit = Instant::now() + HANGUP_GRACE;
        while !self.reap() && Instant::now() < limit {
            thread::sleep(HANGUP_POLL);
        }
    }

    /// Avisa a los trabajos en segundo plano: cada uno tiene su grupo, y no todos los shells les
    /// reenvían `SIGHUP` (`dash` no lo hace; `bash` puede morir antes). Solo se les avisa: lo
    /// lanzado con `nohup` sobrevive, como en cualquier terminal.
    fn hang_up_background_jobs(&self) {
        use nix::sys::signal::{Signal, kill};
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

        let Some(session) = self.session.map(sysinfo::Pid::from_u32) else {
            return;
        };
        let Ok(mut system) = System::new() else {
            return;
        };
        system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        for (pid, process) in system.processes() {
            if process.session_id() != Some(session) || *pid == session {
                continue;
            }
            if let Ok(pid) = i32::try_from(pid.as_u32()) {
                let pid = nix::unistd::Pid::from_raw(pid);
                let _ = kill(pid, Signal::SIGHUP);
                let _ = kill(pid, Signal::SIGCONT);
            }
        }
    }

    /// `true` si el shell ya terminó.
    fn reap(&self) -> bool {
        self.child
            .lock()
            .map(|mut child| !matches!(child.try_wait(), Ok(None)))
            .unwrap_or(true)
    }
}

/// Windows: no hay señales; se termina el shell y ConPTY cierra a los clientes de la consola.
#[cfg(not(unix))]
struct Hangup;

#[cfg(not(unix))]
impl Hangup {
    fn start(_shell: Option<u32>, _foreground: Option<i32>, child: SharedChild) -> Self {
        if let Ok(mut child) = child.lock() {
            let _ = child.kill();
        }
        Self
    }

    fn finish(self) {}
}

fn validate_cwd(cwd: &Path) -> AppResult<()> {
    if cwd.as_os_str().is_empty() {
        return fail("terminal.invalid-cwd", "Falta la carpeta del worktree");
    }
    if !cwd.is_dir() {
        return fail(
            "terminal.invalid-cwd",
            format!("La carpeta de la terminal no existe: {}", cwd.display()),
        );
    }
    Ok(())
}

fn pty_size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.max(1),
        cols: cols.max(1),
        pixel_width: 0,
        pixel_height: 0,
    }
}

fn pty_error(context: &str, error: impl std::fmt::Display) -> DomainError {
    DomainError::new("terminal.pty", format!("{context}: {error}"))
}

/// Shell por defecto: `$SHELL` en Unix y PowerShell en Windows (F-18.5).
///
/// La configuración explícita del usuario siempre gana. La función es pura para poder probarla
/// sin depender del entorno real (el llamador pasa `$SHELL`).
pub fn resolve_shell(platform: &str, configured: Option<&str>, env_shell: Option<&str>) -> String {
    if let Some(shell) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        return shell.to_string();
    }
    if platform == "windows" {
        return "powershell.exe".to_string();
    }
    env_shell
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("/bin/sh")
        .to_string()
}

/// Título inicial de una pestaña: `<carpeta> · <shell>` (la UI lo sustituye por la rama).
pub fn terminal_title(cwd: &str, shell: &str) -> String {
    let folder = Path::new(cwd)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| cwd.to_string());
    format!("{folder} · {}", shell_name(shell))
}

fn shell_name(shell: &str) -> String {
    Path::new(shell)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| shell.to_string())
}

/// Candidato de terminal del sistema, ya materializado para una ruta concreta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemTerminalCommand {
    /// Etiqueta legible (para mensajes y tests).
    pub label: String,
    pub program: String,
    /// Argumentos separados; la ruta viaja siempre como un argumento propio, nunca interpolada.
    pub args: Vec<String>,
}

/// Candidatos por SO (F-18.4). El primero que arranque gana.
///
/// `configured` (Ajustes → Terminal) siempre tiene prioridad. Si es un nombre de aplicación en
/// macOS se abre con `open -a`; en el resto de sistemas se ejecuta como programa con
/// `current_dir = cwd`.
pub fn system_terminal_candidates(
    platform: &str,
    configured: Option<&str>,
    cwd: &str,
) -> Vec<SystemTerminalCommand> {
    if let Some(app) = configured.map(str::trim).filter(|s| !s.is_empty()) {
        return match platform {
            "macos" => vec![SystemTerminalCommand {
                label: app.to_string(),
                program: "open".to_string(),
                args: vec!["-a".to_string(), app.to_string(), cwd.to_string()],
            }],
            "windows" => vec![SystemTerminalCommand {
                label: app.to_string(),
                program: app.to_string(),
                // Windows Terminal acepta `-d`; el resto hereda `current_dir`.
                args: Vec::new(),
            }],
            _ => vec![SystemTerminalCommand {
                label: app.to_string(),
                program: app.to_string(),
                args: Vec::new(),
            }],
        };
    }

    match platform {
        "macos" => vec![
            SystemTerminalCommand {
                label: "Terminal".into(),
                program: "open".into(),
                args: vec!["-a".into(), "Terminal".into(), cwd.into()],
            },
            SystemTerminalCommand {
                label: "iTerm".into(),
                program: "open".into(),
                args: vec!["-a".into(), "iTerm".into(), cwd.into()],
            },
        ],
        "windows" => vec![
            SystemTerminalCommand {
                label: "Windows Terminal".into(),
                program: "wt.exe".into(),
                args: vec!["-d".into(), cwd.into()],
            },
            SystemTerminalCommand {
                label: "PowerShell".into(),
                program: "powershell.exe".into(),
                // Sin `-Command`: el cwd se hereda y no se construye ninguna shell string.
                args: vec!["-NoExit".into()],
            },
            SystemTerminalCommand {
                label: "Símbolo del sistema".into(),
                program: "cmd.exe".into(),
                args: Vec::new(),
            },
        ],
        _ => vec![
            SystemTerminalCommand {
                label: "Emulador de terminal".into(),
                program: "x-terminal-emulator".into(),
                args: Vec::new(),
            },
            SystemTerminalCommand {
                label: "GNOME Terminal".into(),
                program: "gnome-terminal".into(),
                args: vec![format!("--working-directory={cwd}")],
            },
            SystemTerminalCommand {
                label: "Konsole".into(),
                program: "konsole".into(),
                args: vec!["--workdir".into(), cwd.into()],
            },
            SystemTerminalCommand {
                label: "Xfce Terminal".into(),
                program: "xfce4-terminal".into(),
                args: vec![format!("--working-directory={cwd}")],
            },
            SystemTerminalCommand {
                label: "xterm".into(),
                program: "xterm".into(),
                args: vec!["-cd".into(), cwd.into()],
            },
        ],
    }
}

/// Abre la terminal del sistema en `cwd` (F-18.4). Devuelve la etiqueta del candidato usado.
///
/// Se prueba en orden; un binario ausente (`ENOENT`) pasa al siguiente. El proceso se espera en
/// segundo plano para no dejar zombis, pero la ventana de terminal sigue viva.
pub async fn open_system_terminal(
    platform: &str,
    configured: Option<&str>,
    cwd: &str,
) -> AppResult<String> {
    if cwd.trim().is_empty() || !Path::new(cwd).is_dir() {
        return fail(
            "terminal.invalid-cwd",
            format!("La carpeta de la terminal no existe: {cwd}"),
        );
    }
    let mut last_error = None;
    for candidate in system_terminal_candidates(platform, configured, cwd) {
        let mut command = tokio::process::Command::new(&candidate.program);
        command
            .args(&candidate.args)
            .current_dir(cwd)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        match command.spawn() {
            Ok(mut child) => {
                tokio::spawn(async move {
                    let _ = child.wait().await;
                });
                return Ok(candidate.label);
            }
            Err(e) => last_error = Some(format!("{}: {e}", candidate.program)),
        }
    }
    fail(
        "terminal.no-terminal",
        format!(
            "No se encontró una terminal del sistema{}",
            last_error.map(|e| format!(" ({e})")).unwrap_or_default()
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_18_5_el_shell_configurado_gana_y_por_defecto_usa_la_variable_shell() {
        assert_eq!(
            resolve_shell("linux", Some(" /usr/bin/fish "), Some("/bin/zsh")),
            "/usr/bin/fish"
        );
        assert_eq!(resolve_shell("linux", None, Some("/bin/zsh")), "/bin/zsh");
        assert_eq!(resolve_shell("linux", Some("   "), None), "/bin/sh");
        assert_eq!(resolve_shell("macos", None, None), "/bin/sh");
        assert_eq!(
            resolve_shell("windows", None, Some("/bin/zsh")),
            "powershell.exe"
        );
    }

    #[test]
    fn f_18_1_el_titulo_combina_carpeta_y_shell() {
        assert_eq!(
            terminal_title("/repos/app.worktrees/feature-login", "/bin/zsh"),
            "feature-login · zsh"
        );
        assert_eq!(
            terminal_title("/tmp", "powershell.exe"),
            "tmp · powershell.exe"
        );
    }

    #[test]
    fn f_18_4_los_candidatos_de_linux_incluyen_los_emuladores_habituales() {
        let c = system_terminal_candidates("linux", None, "/work/app");
        let programs: Vec<_> = c.iter().map(|c| c.program.as_str()).collect();
        assert_eq!(
            programs,
            [
                "x-terminal-emulator",
                "gnome-terminal",
                "konsole",
                "xfce4-terminal",
                "xterm"
            ]
        );
        assert!(
            c[1].args
                .contains(&"--working-directory=/work/app".to_string()),
            "{:?}",
            c[1].args
        );
        assert_eq!(c[2].args, ["--workdir", "/work/app"]);
        assert_eq!(c[4].args, ["-cd", "/work/app"]);
    }

    #[test]
    fn f_18_4_los_candidatos_de_macos_y_windows_no_interpolan_la_ruta() {
        let mac = system_terminal_candidates("macos", None, "/work/app");
        assert_eq!(mac[0].program, "open");
        assert_eq!(mac[0].args, ["-a", "Terminal", "/work/app"]);
        assert_eq!(mac[1].args, ["-a", "iTerm", "/work/app"]);

        let win = system_terminal_candidates("windows", None, r"C:\work\app");
        assert_eq!(win[0].program, "wt.exe");
        assert_eq!(win[0].args, ["-d", r"C:\work\app"]);
        assert_eq!(win[1].program, "powershell.exe");
        assert!(
            win[1].args.iter().all(|a| !a.contains(r"C:\work\app")),
            "PowerShell hereda el cwd en lugar de recibir la ruta en una shell string"
        );
    }

    #[test]
    fn f_18_4_la_terminal_configurada_tiene_prioridad() {
        let linux = system_terminal_candidates("linux", Some("kgx"), "/w");
        assert_eq!(linux.len(), 1);
        assert_eq!(linux[0].program, "kgx");

        let mac = system_terminal_candidates("macos", Some("iTerm"), "/w");
        assert_eq!(mac.len(), 1);
        assert_eq!(mac[0].program, "open");
        assert_eq!(mac[0].args, ["-a", "iTerm", "/w"]);
    }

    #[test]
    fn f_18_2_un_cwd_inexistente_se_rechaza_antes_de_abrir_el_pty() {
        let e = PtySession::spawn(PtyOptions {
            shell: "/bin/sh".into(),
            args: Vec::new(),
            cwd: PathBuf::from("/arka/no/existe/este/worktree"),
            cols: DEFAULT_COLS,
            rows: DEFAULT_ROWS,
            env: Vec::new(),
        })
        .unwrap_err();
        assert_eq!(e.code, "terminal.invalid-cwd");
    }

    #[tokio::test]
    async fn f_18_4_abrir_en_una_carpeta_inexistente_no_lanza_procesos() {
        let e = open_system_terminal("linux", None, "/arka/no/existe").await;
        assert_eq!(e.unwrap_err().code, "terminal.invalid-cwd");
    }
}
