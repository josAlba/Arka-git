//! A6 (#412): tras un `.await` el componente que lanzó la tarea puede haberse desmontado (cambio
//! de pestaña, diálogo cerrado con Escape…). En Leptos 0.8 `Callback::run`, `get_value`,
//! `with_value`, `get_untracked` y `with_untracked` hacen `panic!` si su owner ya no existe, y la
//! app queda inservible. Después de un `.await`, dentro de un `spawn(async move { … })`, hay que
//! usar las variantes `try_*` y salir si devuelven `None`.
//!
//! Heurística por bloque (no es un análisis de tipos): en el cuerpo de cada
//! `spawn(async move {`/`spawn_local(async move {`, todo lo que va tras el primer `.await` debe
//! usar `try_*`. Los `.set(…)`/`.update(…)` no hacen `panic!` y no se miran.

use std::fs;
use std::path::{Path, PathBuf};

const PANICKING: [&str; 5] = [
    ".run(",
    ".get_value()",
    ".with_value(",
    ".get_untracked()",
    ".with_untracked(",
];

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("carpeta legible") {
        let path = entry.expect("entrada legible").path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// Cuerpos (offset de inicio y texto) de cada `spawn(async move {…})` del código.
fn spawned_blocks(src: &str) -> Vec<(usize, &str)> {
    let mut blocks = Vec::new();
    for opener in ["spawn(async move {", "spawn_local(async move {"] {
        let mut from = 0;
        while let Some(pos) = src[from..].find(opener) {
            let start = from + pos + opener.len();
            let mut depth = 1usize;
            let mut end = start;
            for (i, c) in src[start..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    end = start + i;
                    break;
                }
            }
            blocks.push((start, &src[start..end]));
            from = start;
        }
    }
    blocks
}

/// Llamadas que pueden hacer `panic!` después del primer `.await` de `src`: `(línea, llamada)`.
fn violations(src: &str) -> Vec<(usize, &'static str)> {
    let code = src.find("#[cfg(test)]").map_or(src, |cut| &src[..cut]);
    let mut found = Vec::new();
    for (start, body) in spawned_blocks(code) {
        let Some(first_await) = body.find(".await") else {
            continue;
        };
        for call in PANICKING {
            let mut from = first_await;
            while let Some(pos) = body[from..].find(call) {
                let at = start + from + pos;
                found.push((code[..at].matches('\n').count() + 1, call));
                from += pos + call.len();
            }
        }
    }
    found.sort_unstable();
    found
}

#[test]
fn audit_a6_la_heuristica_detecta_llamadas_que_paniquean_tras_await() {
    let src = "fn f() {\n    spawn(async move {\n        let a = cb.get_value();\n        x().await;\n        on_done.run(());\n        on_done.try_run(());\n        let Some(v) = s.try_get_untracked() else { return; };\n        s.get_untracked();\n    });\n}\n";
    assert_eq!(violations(src), vec![(5, ".run("), (8, ".get_untracked()")]);
}

#[test]
fn audit_a6_tras_un_await_solo_se_usan_variantes_try() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_sources(&root, &mut files);
    let mut problems = Vec::new();
    for file in files {
        let src = fs::read_to_string(&file).expect("archivo legible");
        for (line, call) in violations(&src) {
            let rel = file.strip_prefix(&root).unwrap_or(&file).display();
            problems.push(format!(
                "{rel}:{line}: `{call}` tras `.await` (usa `try_*`)"
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "{} llamadas pueden hacer panic! si el componente se desmonta:\n{}",
        problems.len(),
        problems.join("\n")
    );
}
