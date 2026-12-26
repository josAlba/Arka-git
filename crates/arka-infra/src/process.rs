//! Ejecución de procesos **sin shell** y con argumentos en array (constitución VII).
//!
//! Lee stdout y stderr en paralelo (evita bloqueos por tuberías llenas), reenvía cada línea de
//! stderr a un callback (git escribe ahí el progreso) y admite timeout (total o por inactividad)
//! y cancelación cooperativa: si el flag de cancelación se activa, se mata el **grupo** de
//! procesos (hooks, `ssh`, `git-remote-https`… incluidos), no solo el hijo directo (#329).

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use arka_core::shared::Progress;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

/// Cada cuánto se consulta el flag de cancelación y el timeout.
const POLL: Duration = Duration::from_millis(50);
/// Margen para vaciar las tuberías tras matar el proceso (algún nieto puede mantenerlas abiertas).
const DRAIN_GRACE: Duration = Duration::from_secs(1);

/// Margen para que un proceso interrumpido limpie (SIGTERM) antes de matarlo (SIGKILL).
const TERM_GRACE: Duration = Duration::from_secs(2);

/// Motivo por el que se interrumpió un proceso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interrupted {
    Cancelled,
    TimedOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutput {
    /// Código de salida; `-1` si no llegó a arrancar o terminó por señal.
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    pub interrupted: Option<Interrupted>,
}

#[derive(Clone, Default)]
pub struct RunOptions {
    pub cwd: Option<PathBuf>,
    pub input: Option<String>,
    pub env: Vec<(String, String)>,
    pub timeout: Option<Duration>,
    /// Corta el proceso si pasa este tiempo sin escribir nada en stdout ni stderr (un remoto
    /// colgado), sin limitar la duración de una operación que sigue avanzando.
    pub idle_timeout: Option<Duration>,
    /// Recibe cada línea no vacía de stderr (separadas por `\r` o `\n`).
    pub on_stderr_line: Option<Progress>,
    /// Si se activa, el proceso se mata (normalmente `Ctx::cancelled`).
    pub cancel: Option<Arc<AtomicBool>>,
}

/// Ejecuta `program args…` y espera a que termine. Nunca usa shell.
pub async fn run(program: &str, args: &[String], opts: RunOptions) -> ProcessOutput {
    run_utf8(program, args, opts).await.0
}

/// Como [`run`], e indica además si stdout era UTF-8 válido (`false`: `stdout` lleva `U+FFFD` en
/// lugar de los bytes originales y no se puede volver a escribir sin corromperlos).
pub async fn run_utf8(program: &str, args: &[String], opts: RunOptions) -> (ProcessOutput, bool) {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(cwd) = &opts.cwd {
        cmd.current_dir(cwd);
    }
    for (k, v) in &opts.env {
        cmd.env(k, v);
    }
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    // Grupo de procesos propio: al cancelar se matan también los nietos (hooks, ssh…).
    #[cfg(unix)]
    cmd.process_group(0);

    if opts
        .cancel
        .as_ref()
        .is_some_and(|c| c.load(Ordering::SeqCst))
    {
        return (interrupted_output(Interrupted::Cancelled), true);
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            // Mismo texto que Node (`spawn git ENOENT`) para que el mapeo de errores lo reconozca.
            let stderr = if e.kind() == std::io::ErrorKind::NotFound {
                format!("spawn {program} ENOENT: {e}")
            } else {
                format!("spawn {program}: {e}")
            };
            let failed = ProcessOutput {
                code: -1,
                stdout: String::new(),
                stderr,
                interrupted: None,
            };
            return (failed, true);
        }
    };

    // Si este future se descarta a medias (p. ej. se cierra la ventana), el guardián mata el
    // árbol entero; `kill_on_drop` solo alcanzaría al hijo directo.
    let pid = child.id();
    let mut guard = TreeGuard(pid);
    let started = Instant::now();
    let activity = Arc::new(AtomicU64::new(0));

    let stdin = child.stdin.take();
    let input = opts.input.clone();
    let writer = tokio::spawn(async move {
        if let Some(mut stdin) = stdin {
            if let Some(input) = input {
                let _ = stdin.write_all(input.as_bytes()).await;
            }
            let _ = stdin.shutdown().await;
        }
    });

    let stdout = child.stdout.take();
    let out_activity = activity.clone();
    // Búferes compartidos: si el drenaje vence (#415), se devuelve lo leído hasta entonces.
    let out_buf = SharedBuf::default();
    let out_shared = out_buf.clone();
    let out_reader = tokio::spawn(async move {
        if let Some(mut s) = stdout {
            let mut chunk = [0u8; 8192];
            loop {
                match s.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        touch(&out_activity, started);
                        out_shared.append(&chunk[..n]);
                    }
                }
            }
        }
    });

    let stderr = child.stderr.take();
    let on_line = opts.on_stderr_line.clone();
    let err_activity = activity.clone();
    let err_buf = SharedBuf::default();
    let err_shared = err_buf.clone();
    let err_reader = tokio::spawn(async move {
        // #415: se acumulan bytes y se decodifica por línea completa; decodificar cada trozo
        // partiría un carácter multibyte que caiga entre dos lecturas.
        let mut pending = Vec::new();
        if let Some(mut s) = stderr {
            let mut chunk = [0u8; 4096];
            loop {
                match s.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        touch(&err_activity, started);
                        err_shared.append(&chunk[..n]);
                        if let Some(cb) = &on_line {
                            pending.extend_from_slice(&chunk[..n]);
                            emit_complete_lines(&mut pending, cb);
                        }
                    }
                }
            }
        }
        if let Some(cb) = &on_line {
            let rest = String::from_utf8_lossy(&pending);
            if !rest.trim().is_empty() {
                cb(rest.into_owned());
            }
        }
    });

    let mut interrupted = None;
    let status = loop {
        tokio::select! {
            status = child.wait() => break status.ok(),
            () = tokio::time::sleep(POLL) => {
                let reason = if opts.cancel.as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                    Some(Interrupted::Cancelled)
                } else if opts.timeout.is_some_and(|t| started.elapsed() >= t)
                    || opts.idle_timeout.is_some_and(|t| {
                        let last = Duration::from_millis(activity.load(Ordering::Relaxed));
                        started.elapsed().saturating_sub(last) >= t
                    })
                {
                    Some(Interrupted::TimedOut)
                } else {
                    None
                };
                if let Some(reason) = reason {
                    interrupted = Some(reason);
                    guard.disarm();
                    if let Some(pid) = pid {
                        // Primero SIGTERM: git borra sus `*.lock` al recibirlo; con SIGKILL
                        // `index.lock` se quedaría y bloquearía el repositorio.
                        if terminate_tree(pid) {
                            let _ = tokio::time::timeout(TERM_GRACE, child.wait()).await;
                        }
                        kill_tree(pid);
                    }
                    let _ = child.kill().await;
                    break None;
                }
            }
        }
    };

    // Terminó (o ya se mató): el pid puede reutilizarse, el guardián ya no debe actuar.
    guard.disarm();
    let _ = writer.await;
    // #415: el hijo ya terminó, pero un nieto que heredó stdout/stderr (un `cmd &` de un hook,
    // un agente de credenciales…) puede mantener las tuberías abiertas indefinidamente. El
    // drenaje tiene un margen: si vence, se mata el grupo (lo que cierra las tuberías) y se
    // devuelve lo leído hasta entonces.
    // Matar el grupo tras la salida es seguro: mientras quede un miembro vivo (el nieto que
    // retiene la tubería), su id de grupo no puede reutilizarse.
    let aborts = [out_reader.abort_handle(), err_reader.abort_handle()];
    let readers = async {
        let _ = out_reader.await;
        let _ = err_reader.await;
    };
    let mut readers = std::pin::pin!(readers);
    if tokio::time::timeout(DRAIN_GRACE, &mut readers)
        .await
        .is_err()
    {
        if interrupted.is_none()
            && let Some(pid) = pid
        {
            kill_tree(pid);
        }
        if tokio::time::timeout(DRAIN_GRACE, &mut readers)
            .await
            .is_err()
        {
            // Alguien fuera del grupo retiene la tubería: se deja de leer.
            aborts.iter().for_each(tokio::task::AbortHandle::abort);
        }
    }
    let (stdout, stderr) = (out_buf.take(), err_buf.take());

    let valid = std::str::from_utf8(&stdout).is_ok();
    let out = ProcessOutput {
        code: status.and_then(|s| s.code()).unwrap_or(-1),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        interrupted,
    };
    (out, valid)
}

/// Bytes leídos de una tubería, compartidos con la tarea lectora.
#[derive(Clone, Default)]
struct SharedBuf(Arc<std::sync::Mutex<Vec<u8>>>);

impl SharedBuf {
    fn append(&self, bytes: &[u8]) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend_from_slice(bytes);
    }

    fn take(&self) -> Vec<u8> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Apunta el último momento con salida (ms desde el arranque) para el timeout por inactividad.
fn touch(activity: &AtomicU64, started: Instant) {
    let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    activity.store(ms, Ordering::Relaxed);
}

/// Mata el árbol de procesos de `pid` al descartarse, salvo que se desarme antes.
struct TreeGuard(Option<u32>);

impl TreeGuard {
    fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for TreeGuard {
    fn drop(&mut self) {
        if let Some(pid) = self.0.take() {
            kill_tree(pid);
        }
    }
}

/// Pide al grupo de `pid` que termine. `false` si no se pudo pedir (o en Windows, donde no hay
/// equivalente para procesos sin consola): no merece la pena esperar.
#[cfg(unix)]
fn terminate_tree(pid: u32) -> bool {
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::Pid;
    i32::try_from(pid).is_ok_and(|pid| killpg(Pid::from_raw(pid), Signal::SIGTERM).is_ok())
}

#[cfg(not(unix))]
fn terminate_tree(_pid: u32) -> bool {
    false
}

/// Mata el grupo de procesos de `pid` con `killpg` (sin `unsafe` ni procesos auxiliares):
/// no bloquea el worker de tokio (#415).
#[cfg(unix)]
fn kill_tree(pid: u32) {
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::Pid;
    if let Ok(pid) = i32::try_from(pid) {
        let _ = killpg(Pid::from_raw(pid), Signal::SIGKILL);
    }
}

/// Mata el árbol de `pid` con `taskkill` (args en array, sin shell). Dentro de un runtime se
/// espera en segundo plano para no bloquear el worker de tokio (#415); fuera de él (apagado)
/// se espera de forma síncrona, que ya no bloquea a nadie.
#[cfg(windows)]
fn kill_tree(pid: u32) {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("taskkill");
    cmd.args(["/T", "/F", "/PID", &pid.to_string()])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match tokio::runtime::Handle::try_current() {
        Ok(runtime) => {
            runtime.spawn(async move {
                let _ = cmd.status().await;
            });
        }
        Err(_) => {
            let _ = futures::executor::block_on(cmd.status());
        }
    }
}

fn interrupted_output(reason: Interrupted) -> ProcessOutput {
    ProcessOutput {
        code: -1,
        stdout: String::new(),
        stderr: String::new(),
        interrupted: Some(reason),
    }
}

/// Emite las líneas completas de `pending` (separadas por `\r` o `\n`) y deja el resto.
///
/// Trabaja con bytes: cada línea se decodifica entera, así un carácter multibyte partido entre
/// dos lecturas no se convierte en `�` (#415).
fn emit_complete_lines(pending: &mut Vec<u8>, cb: &Progress) {
    while let Some(pos) = pending.iter().position(|b| matches!(b, b'\r' | b'\n')) {
        let line: Vec<u8> = pending.drain(..=pos).collect();
        let line = String::from_utf8_lossy(&line[..line.len() - 1]);
        if !line.trim().is_empty() {
            cb(line.into_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[test]
    fn separa_lineas_de_progreso_por_retorno_de_carro_y_salto() {
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let s = seen.clone();
        let cb: Progress = Arc::new(move |l| s.lock().unwrap().push(l));
        let mut pending = b"Receiving 10%\rReceiving 20%\r\nDone\n\npar".to_vec();
        emit_complete_lines(&mut pending, &cb);
        assert_eq!(
            *seen.lock().unwrap(),
            vec!["Receiving 10%", "Receiving 20%", "Done"]
        );
        assert_eq!(pending, b"par");
    }

    /// #415 (auditoría, hallazgo 3): un carácter multibyte partido entre dos lecturas de
    /// stderr llega entero en la línea de progreso.
    #[test]
    fn audit_415_un_multibyte_partido_entre_trozos_no_se_corrompe() {
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let s = seen.clone();
        let cb: Progress = Arc::new(move |l| s.lock().unwrap().push(l));
        let text = "Resolviendo deltas: 100% (3/3), compresión ñ\n".as_bytes();
        let cut = text.iter().position(|b| *b == 0xC3).unwrap() + 1;
        let mut pending = text[..cut].to_vec();
        emit_complete_lines(&mut pending, &cb);
        assert!(seen.lock().unwrap().is_empty());
        pending.extend_from_slice(&text[cut..]);
        emit_complete_lines(&mut pending, &cb);
        assert_eq!(
            *seen.lock().unwrap(),
            vec!["Resolviendo deltas: 100% (3/3), compresión ñ"]
        );
        assert!(pending.is_empty());
    }

    #[tokio::test]
    async fn un_binario_inexistente_devuelve_enoent() {
        let out = run("arka-no-existe-este-binario", &[], RunOptions::default()).await;
        assert_eq!(out.code, -1);
        assert!(out.stderr.contains("ENOENT"), "{}", out.stderr);
    }

    #[tokio::test]
    async fn pasa_stdin_y_lee_stdout_y_codigo() {
        // `git hash-object --stdin` existe en todas las plataformas donde corren los tests.
        let args = vec!["hash-object".to_string(), "--stdin".to_string()];
        let out = run(
            "git",
            &args,
            RunOptions {
                input: Some("hola\n".into()),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(
            out.stdout.trim(),
            "5c1b14949828006ed75a3e8858957f86a2f7e2eb"
        );
    }

    #[tokio::test]
    async fn la_cancelacion_previa_no_lanza_el_proceso() {
        let cancel = Arc::new(AtomicBool::new(true));
        let out = run(
            "git",
            &["--version".to_string()],
            RunOptions {
                cancel: Some(cancel),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(out.interrupted, Some(Interrupted::Cancelled));
    }

    #[tokio::test]
    async fn cancelar_mata_un_proceso_en_curso() {
        // `git cat-file --batch` espera en stdin indefinidamente: sirve de proceso «colgado» portable.
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(200)).await;
            c.store(true, Ordering::SeqCst);
        });
        let started = Instant::now();
        let out = run_hanging(RunOptions {
            cancel: Some(cancel),
            ..Default::default()
        })
        .await;
        assert_eq!(out.interrupted, Some(Interrupted::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn el_timeout_mata_el_proceso() {
        let out = run_hanging(RunOptions {
            timeout: Some(Duration::from_millis(200)),
            ..Default::default()
        })
        .await;
        assert_eq!(out.interrupted, Some(Interrupted::TimedOut));
    }

    #[tokio::test]
    async fn el_timeout_por_inactividad_corta_un_proceso_mudo() {
        let started = Instant::now();
        let out = run_hanging(RunOptions {
            idle_timeout: Some(Duration::from_millis(300)),
            ..Default::default()
        })
        .await;
        assert_eq!(out.interrupted, Some(Interrupted::TimedOut));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// Script ejecutable de prueba (el código de producción nunca pasa por un shell).
    #[cfg(unix)]
    ///
    /// Como en #257: el ejecutable lo crea `install` en su propio proceso para que ningún
    /// `fork` paralelo de la suite herede un descriptor de escritura (`ETXTBSY`).
    fn script(dir: &std::path::Path, name: &str, body: &str) -> String {
        let path = dir.join(name);
        let source = dir.join(format!(".{name}.src"));
        std::fs::write(&source, format!("#!/bin/sh\n{body}")).unwrap();
        let status = std::process::Command::new("install")
            .args(["-m", "755"])
            .arg(&source)
            .arg(&path)
            .status()
            .expect("install");
        assert!(status.success(), "install {}", path.display());
        path.to_string_lossy().into_owned()
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn el_timeout_por_inactividad_no_corta_un_proceso_que_avanza() {
        let dir = tempfile::tempdir().unwrap();
        let program = script(
            dir.path(),
            "progreso",
            "for i in 1 2 3 4 5 6 7 8 9 10 11 12; do echo \"$i%\" >&2; sleep 0.25; done\n",
        );
        let out = run(
            &program,
            &[],
            RunOptions {
                // Dura ~3 s en total, más que el límite: solo sobrevive si cuenta la inactividad.
                idle_timeout: Some(Duration::from_millis(1500)),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(out.interrupted, None, "{}", out.stderr);
        assert_eq!(out.code, 0);
    }

    #[cfg(unix)]
    fn alive(pid: &str) -> bool {
        std::process::Command::new("kill")
            .args(["-0", pid])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Cancelar mata también a los nietos (p. ej. un hook o `ssh` lanzados por git).
    #[cfg(unix)]
    #[tokio::test]
    async fn cancelar_mata_el_grupo_de_procesos() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("nieto.pid");
        let program = script(dir.path(), "padre", "sleep 30 &\necho $! > \"$1\"\nwait\n");
        let cancel = Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        let p = pidfile.clone();
        tokio::spawn(async move {
            while !p.exists() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            c.store(true, Ordering::SeqCst);
        });
        let out = run(
            &program,
            &[pidfile.to_string_lossy().into_owned()],
            RunOptions {
                cancel: Some(cancel),
                ..Default::default()
            },
        )
        .await;
        assert_eq!(out.interrupted, Some(Interrupted::Cancelled));
        let pid = std::fs::read_to_string(&pidfile).unwrap();
        let pid = pid.trim();
        let deadline = Instant::now() + Duration::from_secs(3);
        while alive(pid) && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!alive(pid), "el nieto {pid} sigue vivo");
    }

    /// #415 (auditoría, hallazgo 1): un nieto en segundo plano que hereda stdout no deja
    /// `run` colgado tras terminar el hijo: se drena con margen, se mata el grupo y se
    /// devuelve lo leído.
    #[cfg(unix)]
    #[tokio::test]
    async fn audit_415_un_nieto_con_stdout_heredado_no_cuelga_el_drenaje() {
        let dir = tempfile::tempdir().unwrap();
        let pidfile = dir.path().join("nieto.pid");
        let program = script(
            dir.path(),
            "padre",
            "echo hola\nsleep 30 &\necho $! > \"$1\"\nexit 0\n",
        );
        let started = Instant::now();
        let out = run(
            &program,
            &[pidfile.to_string_lossy().into_owned()],
            RunOptions::default(),
        )
        .await;
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "el drenaje esperó al nieto: {:?}",
            started.elapsed()
        );
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert_eq!(out.interrupted, None);
        assert_eq!(out.stdout.trim(), "hola");
        let pid = std::fs::read_to_string(&pidfile).unwrap();
        let pid = pid.trim();
        let deadline = Instant::now() + Duration::from_secs(3);
        while alive(pid) && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!alive(pid), "el nieto {pid} sigue vivo");
    }

    /// Proceso que no termina por sí solo durante el test (sin shell en ninguna plataforma).
    async fn run_hanging(opts: RunOptions) -> ProcessOutput {
        #[cfg(windows)]
        let (program, args) = ("ping", ["-n", "30", "127.0.0.1"].map(String::from).to_vec());
        #[cfg(not(windows))]
        let (program, args) = ("sleep", vec!["30".to_string()]);
        run(program, &args, opts).await
    }
}
