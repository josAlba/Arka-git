//! Test de integración real del PTY (F-18.2). Solo Unix: usa `/bin/sh` para no depender del
//! shell del usuario. Todos los pasos tienen timeout para que el test nunca se quede colgado.

#![cfg(unix)]

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use arka_infra::terminal::{OutputEvent, PtyOptions, PtySession};

#[test]
fn f_18_2_el_pty_lanza_un_shell_lee_su_salida_y_devuelve_el_codigo_de_salida() {
    let dir = std::env::temp_dir();
    let session = PtySession::spawn(PtyOptions {
        shell: "/bin/sh".into(),
        args: Vec::new(),
        cwd: dir,
        cols: 80,
        rows: 24,
        env: Vec::new(),
    })
    .expect("el PTY debe abrirse");
    let mut reader = session.take_reader().expect("lector disponible");
    let (tx, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        let mut buf = [0u8; 4096];
        let mut out = String::new();
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => out.push_str(&String::from_utf8_lossy(&buf[..n])),
            }
        }
        let _ = tx.send(out);
    });

    session
        .write(b"printf 'arka-pty-ok\\n'; exit 7\n")
        .expect("se puede escribir en el PTY");

    let started = Instant::now();
    let code = loop {
        match session.try_wait().expect("try_wait no falla") {
            Some(code) => break code,
            None if started.elapsed() > Duration::from_secs(5) => panic!("el shell no terminó"),
            None => thread::sleep(Duration::from_millis(20)),
        }
    };
    assert_eq!(code, 7, "el código de salida del shell se propaga");

    let output = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("el lector termina al cerrarse el PTY");
    assert!(
        output.contains("arka-pty-ok"),
        "salida inesperada: {output:?}"
    );
}

fn wait_until(what: &str, timeout: Duration, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < timeout, "{what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn process_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[test]
fn f_18_2_pegar_mas_de_64_kib_y_cerrar_con_un_hijo_vivo_no_deja_hilos_ni_procesos() {
    let session = PtySession::spawn(PtyOptions {
        shell: "/bin/sh".into(),
        args: Vec::new(),
        cwd: std::env::temp_dir(),
        cols: 80,
        rows: 24,
        env: Vec::new(),
    })
    .expect("el PTY debe abrirse");
    let output = Arc::new(Mutex::new(String::new()));
    let eof = Arc::new(AtomicBool::new(false));
    {
        let output = Arc::clone(&output);
        let eof = Arc::clone(&eof);
        session
            .start_output(move |event| {
                match event {
                    OutputEvent::Data(text) => output.lock().unwrap().push_str(&text),
                    OutputEvent::End => eof.store(true, Ordering::SeqCst),
                }
                true
            })
            .expect("el bombeo arranca");
    }

    // Un hijo en primer plano, en su propio grupo (control de trabajos), que ignora SIGHUP y no lee
    // stdin: el pegado llena la cola del TTY y solo matar su grupo lo termina.
    session
        .write(b"sh -c 'trap \"\" HUP; echo hijo:$$; exec sleep 60'\n")
        .expect("escritura encolada");
    let pid_re = regex::Regex::new(r"hijo:(\d+)").unwrap();
    let mut child_pid = None;
    wait_until("el hijo arranca", Duration::from_secs(5), || {
        child_pid = pid_re
            .captures(&output.lock().unwrap())
            .and_then(|c| c[1].parse::<u32>().ok());
        child_pid.is_some()
    });
    let child_pid = child_pid.unwrap();
    assert!(process_alive(child_pid));

    let paste = "x".repeat(100 * 1024);
    let started = Instant::now();
    session
        .write(paste.as_bytes())
        .expect("el pegado se encola sin bloquear");
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "escribir no debe bloquear al llamador aunque el PTY no drene"
    );

    session.close();

    wait_until(
        "el lector recibe EOF al cerrar",
        Duration::from_secs(5),
        || eof.load(Ordering::SeqCst),
    );
    wait_until("los hilos de E/S terminan", Duration::from_secs(5), || {
        session.io_finished()
    });
    wait_until(
        "cerrar mata también al hijo en primer plano",
        Duration::from_secs(5),
        || !process_alive(child_pid),
    );
    assert!(session.try_wait().expect("try_wait").is_some());
    assert_eq!(
        session.write(b"tarde").unwrap_err().code,
        "terminal.closed",
        "una sesión cerrada no acepta más entrada"
    );
}

#[test]
fn f_18_2_redimensionar_y_matar_una_sesion_viva() {
    let session = PtySession::spawn(PtyOptions {
        shell: "/bin/sh".into(),
        args: Vec::new(),
        cwd: std::env::temp_dir(),
        cols: 80,
        rows: 24,
        env: Vec::new(),
    })
    .expect("el PTY debe abrirse");

    session.resize(120, 40).expect("resize válido");
    session.close();
    let started = Instant::now();
    while session.try_wait().expect("try_wait").is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "kill debe terminar el shell"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

/// En macOS un proceso no termina mientras quede salida suya sin leer en el PTY: aunque nadie la
/// estuviera leyendo, cerrar tiene que vaciarla.
#[test]
fn f_18_2_cerrar_termina_un_shell_con_salida_que_nadie_leyo() {
    let session = PtySession::spawn(PtyOptions {
        shell: "/bin/sh".into(),
        args: Vec::new(),
        cwd: std::env::temp_dir(),
        cols: 80,
        rows: 24,
        env: Vec::new(),
    })
    .expect("el PTY debe abrirse");
    session
        .write(b"echo salida-sin-leer\n")
        .expect("escritura encolada");
    thread::sleep(Duration::from_millis(300));

    session.close();
    wait_until("el shell termina", Duration::from_secs(5), || {
        session.try_wait().expect("try_wait").is_some()
    });
}

/// Lanza un shell que deja `job &` en segundo plano (con su propio grupo de procesos) y devuelve la
/// sesión y el PID de ese trabajo.
fn session_with_background_job(shell: &str, args: &[&str], job: &str) -> (PtySession, u32) {
    let session = PtySession::spawn(PtyOptions {
        shell: shell.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        cwd: std::env::temp_dir(),
        cols: 80,
        rows: 24,
        env: Vec::new(),
    })
    .expect("el PTY debe abrirse");
    let output = Arc::new(Mutex::new(String::new()));
    let sink = Arc::clone(&output);
    session
        .start_output(move |event| {
            if let OutputEvent::Data(text) = event {
                sink.lock().unwrap().push_str(&text);
            }
            true
        })
        .expect("el bombeo arranca");
    session
        .write(format!("{job} & echo trabajo:$!\n").as_bytes())
        .expect("escritura encolada");
    let pid_re = regex::Regex::new(r"trabajo:(\d+)").unwrap();
    let mut pid = None;
    wait_until("el trabajo arranca", Duration::from_secs(5), || {
        pid = pid_re
            .captures(&output.lock().unwrap())
            .and_then(|c| c[1].parse::<u32>().ok());
        pid.is_some()
    });
    (session, pid.unwrap())
}

#[test]
fn f_18_2_cerrar_termina_los_trabajos_en_segundo_plano_sin_bloquear() {
    let (session, job) =
        session_with_background_job("/bin/bash", &["--norc", "--noprofile"], "sleep 60");
    assert!(process_alive(job));

    let started = Instant::now();
    session.close();
    assert!(
        started.elapsed() < Duration::from_millis(100),
        "cerrar no espera al margen: {:?}",
        started.elapsed()
    );

    wait_until("los trabajos terminan", Duration::from_secs(5), || {
        !process_alive(job)
    });
}

#[test]
fn f_18_6_al_salir_se_espera_a_que_terminen_todas_las_terminales() {
    let (a, job_a) =
        session_with_background_job("/bin/bash", &["--norc", "--noprofile"], "sleep 60");
    let (b, job_b) =
        session_with_background_job("/bin/bash", &["--norc", "--noprofile"], "sleep 60");
    let shells = [a.pid().unwrap(), b.pid().unwrap()];

    let started = Instant::now();
    PtySession::close_all_and_wait(&[Arc::new(a), Arc::new(b)]);

    assert!(
        started.elapsed() < Duration::from_secs(2),
        "el margen es común, no por terminal"
    );
    // Al volver, el proceso de Arka puede terminar: ningún shell depende ya de sus hilos.
    assert!(shells.iter().all(|pid| !process_alive(*pid)));
    wait_until("los trabajos terminan", Duration::from_secs(2), || {
        !process_alive(job_a) && !process_alive(job_b)
    });
}

/// `dash` (el `/bin/sh` de Debian y Ubuntu) no reenvía `SIGHUP` a sus trabajos.
#[test]
fn f_18_2_cerrar_termina_los_trabajos_aunque_el_shell_no_los_avise() {
    let (session, job) = session_with_background_job("/bin/sh", &[], "sleep 60");
    assert!(process_alive(job));

    session.close();

    wait_until("Arka avisa a los trabajos", Duration::from_secs(5), || {
        !process_alive(job)
    });
}

#[test]
fn f_18_2_un_trabajo_lanzado_con_nohup_sobrevive_al_cierre() {
    // El shell da el PID antes de que `nohup` llegue a ignorar `SIGHUP`. El marcador lo crea la
    // orden que `nohup` ejecuta, así que cuando existe el trabajo ya está protegido.
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("protegido");
    let job = format!(
        "nohup sh -c ': >\"$0\"; exec sleep 60' '{}' >/dev/null 2>&1",
        marker.display()
    );
    let (session, job) = session_with_background_job("/bin/sh", &[], &job);
    let shell = session.pid().unwrap();
    wait_until("`nohup` protege al trabajo", Duration::from_secs(5), || {
        marker.exists()
    });

    session.close();

    wait_until("el shell termina", Duration::from_secs(5), || {
        !process_alive(shell)
    });
    thread::sleep(Duration::from_millis(700));
    let survived = process_alive(job);
    let _ = std::process::Command::new("kill")
        .arg(job.to_string())
        .status();
    assert!(
        survived,
        "`nohup` protege al trabajo, como en cualquier terminal"
    );
}
