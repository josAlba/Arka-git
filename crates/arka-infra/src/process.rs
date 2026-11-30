//! Ejecución de procesos **sin shell** y con argumentos en array (constitución VII).
//!
//! Lee stdout y stderr en paralelo (evita bloqueos por tuberías llenas), reenvía cada línea de
//! stderr a un callback (git escribe ahí el progreso) y admite timeout y cancelación cooperativa:
//! si el flag de cancelación se activa, el proceso se mata.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use arka_core::shared::Progress;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

/// Cada cuánto se consulta el flag de cancelación y el timeout.
const POLL: Duration = Duration::from_millis(50);
/// Margen para vaciar las tuberías tras matar el proceso (algún nieto puede mantenerlas abiertas).
const DRAIN_GRACE: Duration = Duration::from_secs(1);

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
    /// Recibe cada línea no vacía de stderr (separadas por `\r` o `\n`).
    pub on_stderr_line: Option<Progress>,
    /// Si se activa, el proceso se mata (normalmente `Ctx::cancelled`).
    pub cancel: Option<Arc<AtomicBool>>,
}

/// Ejecuta `program args…` y espera a que termine. Nunca usa shell.
pub async fn run(program: &str, args: &[String], opts: RunOptions) -> ProcessOutput {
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

    if opts
        .cancel
        .as_ref()
        .is_some_and(|c| c.load(Ordering::SeqCst))
    {
        return interrupted_output(Interrupted::Cancelled);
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
            return ProcessOutput {
                code: -1,
                stdout: String::new(),
                stderr,
                interrupted: None,
            };
        }
    };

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
    let out_reader = tokio::spawn(async move {
        let mut buf = Vec::new();
        if let Some(mut s) = stdout {
            let _ = s.read_to_end(&mut buf).await;
        }
        buf
    });

    let stderr = child.stderr.take();
    let on_line = opts.on_stderr_line.clone();
    let err_reader = tokio::spawn(async move {
        let mut all = Vec::new();
        let mut pending = String::new();
        if let Some(mut s) = stderr {
            let mut chunk = [0u8; 4096];
            loop {
                match s.read(&mut chunk).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        all.extend_from_slice(&chunk[..n]);
                        if let Some(cb) = &on_line {
                            pending.push_str(&String::from_utf8_lossy(&chunk[..n]));
                            emit_complete_lines(&mut pending, cb);
                        }
                    }
                }
            }
        }
        if let Some(cb) = &on_line
            && !pending.trim().is_empty()
        {
            cb(pending);
        }
        all
    });

    let started = Instant::now();
    let mut interrupted = None;
    let status = loop {
        tokio::select! {
            status = child.wait() => break status.ok(),
            () = tokio::time::sleep(POLL) => {
                let reason = if opts.cancel.as_ref().is_some_and(|c| c.load(Ordering::SeqCst)) {
                    Some(Interrupted::Cancelled)
                } else if opts.timeout.is_some_and(|t| started.elapsed() >= t) {
                    Some(Interrupted::TimedOut)
                } else {
                    None
                };
                if let Some(reason) = reason {
                    interrupted = Some(reason);
                    let _ = child.kill().await;
                    break None;
                }
            }
        }
    };

    let _ = writer.await;
    let (stdout, stderr) = if interrupted.is_some() {
        let out = tokio::time::timeout(DRAIN_GRACE, out_reader)
            .await
            .ok()
            .and_then(Result::ok);
        let err = tokio::time::timeout(DRAIN_GRACE, err_reader)
            .await
            .ok()
            .and_then(Result::ok);
        (out.unwrap_or_default(), err.unwrap_or_default())
    } else {
        (
            out_reader.await.unwrap_or_default(),
            err_reader.await.unwrap_or_default(),
        )
    };

    ProcessOutput {
        code: status.and_then(|s| s.code()).unwrap_or(-1),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        interrupted,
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
fn emit_complete_lines(pending: &mut String, cb: &Progress) {
    while let Some(pos) = pending.find(['\r', '\n']) {
        let line: String = pending.drain(..=pos).collect();
        let line = line.trim_end_matches(['\r', '\n']);
        if !line.trim().is_empty() {
            cb(line.to_string());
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
        let mut pending = String::from("Receiving 10%\rReceiving 20%\r\nDone\n\npar");
        emit_complete_lines(&mut pending, &cb);
        assert_eq!(
            *seen.lock().unwrap(),
            vec!["Receiving 10%", "Receiving 20%", "Done"]
        );
        assert_eq!(pending, "par");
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

    /// Proceso que no termina por sí solo durante el test (sin shell en ninguna plataforma).
    async fn run_hanging(opts: RunOptions) -> ProcessOutput {
        #[cfg(windows)]
        let (program, args) = ("ping", ["-n", "30", "127.0.0.1"].map(String::from).to_vec());
        #[cfg(not(windows))]
        let (program, args) = ("sleep", vec!["30".to_string()]);
        run(program, &args, opts).await
    }
}
