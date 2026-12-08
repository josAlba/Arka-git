//! Test de integración real del PTY (F-18.2). Solo Unix: usa `/bin/sh` para no depender del
//! shell del usuario. Todos los pasos tienen timeout para que el test nunca se quede colgado.

#![cfg(unix)]

use std::io::Read;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use arka_infra::terminal::{PtyOptions, PtySession};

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
    session.kill();
    let started = Instant::now();
    while session.try_wait().expect("try_wait").is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "kill debe terminar el shell"
        );
        thread::sleep(Duration::from_millis(20));
    }
}
