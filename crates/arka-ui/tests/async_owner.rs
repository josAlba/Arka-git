//! A6 (#412): tras un `.await` el componente que lanzó la tarea puede haberse desmontado (cambio
//! de pestaña, diálogo cerrado con Escape…). En Leptos 0.8 `Callback::run`, `get_value`,
//! `with_value`, `get_untracked` y `with_untracked` hacen `panic!` si su owner ya no existe, y la
//! app queda inservible. Después de un `.await`, dentro de un `spawn(async move { … })`, hay que
//! usar las variantes `try_*` y salir si devuelven `None`.
//!
//! Lo mismo pasa con lo que se ejecuta más tarde sin `.await`: temporizadores, frames de animación y
//! los fragmentos de un `stream`. Y con los cierres locales (`let reload = move || …`) que se
//! llaman tras un `.await`: el `panic!` está dentro del cierre, no en la tarea.
//!
//! Los intervalos no se miran: se limpian en `on_cleanup`.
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

/// Texto entre `src[start..]` y el cierre que equilibra `open`/`close` (ya abierto en `start`).
fn balanced(src: &str, start: usize, open: char, close: char) -> &str {
    let mut depth = 1usize;
    for (i, c) in src[start..].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
        }
        if depth == 0 {
            return &src[start..start + i];
        }
    }
    &src[start..]
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Apariciones de `needle` que no son la cola de otro identificador, un método o una ruta.
fn calls_of(src: &str, needle: &str) -> Vec<usize> {
    src.match_indices(needle)
        .map(|(at, _)| at)
        .filter(|at| {
            !src[..*at]
                .chars()
                .next_back()
                .is_some_and(|c| is_ident(c) || c == '.' || c == ':')
        })
        .collect()
}

fn line_of(src: &str, at: usize) -> usize {
    src[..at].matches('\n').count() + 1
}

/// Cierres locales `let nombre = move |…| {…}`: `(inicio, nombre, puede hacer panic!)`.
fn local_closures(code: &str) -> Vec<(usize, &str, bool)> {
    let mut found = Vec::new();
    for (at, _) in code.match_indices("let ") {
        let rest = &code[at + 4..];
        let name_len = rest.find(|c| !is_ident(c)).unwrap_or(0);
        let Some(args) = rest[name_len..].strip_prefix(" = move |") else {
            continue;
        };
        let Some(end) = args.find('|') else { continue };
        if !args[end + 1..].starts_with(" {") {
            continue;
        }
        let body_at = code.len() - args.len() + end + 3;
        let body = balanced(code, body_at, '{', '}');
        found.push((
            at,
            &rest[..name_len],
            PANICKING.iter().any(|call| body.contains(call)),
        ));
    }
    found
}

/// `if señal.try_set(x).is_some() { return; }`: si el componente ya no existe, la tarea termina ahí.
fn leaves_if_disposed(code: &str) -> bool {
    let compact: String = code.split_whitespace().collect();
    compact.contains(".is_some(){return;}")
}

/// Cierres locales que pueden hacer `panic!` y se llaman tras un `.await`: `(línea, nombre)`.
fn closure_violations(src: &str) -> Vec<(usize, String)> {
    let code = src.find("#[cfg(test)]").map_or(src, |cut| &src[..cut]);
    let closures = local_closures(code);
    let mut names: Vec<&str> = closures.iter().map(|(_, name, _)| *name).collect();
    names.sort_unstable();
    names.dedup();
    let mut found = Vec::new();
    for (start, body) in spawned_blocks(code) {
        let Some(first_await) = body.find(".await") else {
            continue;
        };
        for name in &names {
            // Con nombres repetidos en el archivo cuenta la definición anterior más cercana.
            let panics = closures
                .iter()
                .rfind(|(at, n, _)| n == name && *at < start)
                .is_some_and(|(_, _, panics)| *panics);
            if !panics {
                continue;
            }
            for at in calls_of(&body[first_await..], &format!("{name}(")) {
                if leaves_if_disposed(&body[first_await..first_await + at]) {
                    continue;
                }
                found.push((line_of(code, start + first_await + at), (*name).to_string()));
            }
        }
    }
    found.sort_unstable();
    found
}

/// Llamadas que pueden hacer `panic!` en código diferido: `(línea, llamada)`.
fn deferred_violations(src: &str) -> Vec<(usize, &'static str)> {
    let code = src.find("#[cfg(test)]").map_or(src, |cut| &src[..cut]);
    let mut bodies = Vec::new();
    for opener in ["set_timeout(", "request_animation_frame("] {
        for at in calls_of(code, opener) {
            let start = at + opener.len();
            bodies.push((start, balanced(code, start, '(', ')')));
        }
    }
    // En un `stream(mensaje, move |fragmento| …)` el mensaje se evalúa en el acto: solo cuenta
    // lo que va tras los argumentos del cierre.
    for at in calls_of(code, "stream(") {
        let start = at + "stream(".len();
        let args = balanced(code, start, '(', ')');
        if let Some(open) = args.find("move |")
            && let Some(close) = args[open + 6..].find('|')
        {
            let from = open + 6 + close + 1;
            bodies.push((start + from, &args[from..]));
        }
    }
    let mut found = Vec::new();
    for (start, body) in bodies {
        for call in PANICKING {
            for (at, _) in body.match_indices(call) {
                found.push((line_of(code, start + at), call));
            }
        }
    }
    found.sort_unstable();
    found
}

/// Aplica `check` a todo el código de la UI y devuelve `archivo:línea: detalle`.
fn scan<T: std::fmt::Display>(check: impl Fn(&str) -> Vec<(usize, T)>) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_sources(&root, &mut files);
    files.sort();
    let mut problems = Vec::new();
    for file in files {
        let src = fs::read_to_string(&file).expect("archivo legible");
        let rel = file.strip_prefix(&root).unwrap_or(&file).display();
        for (line, what) in check(&src) {
            problems.push(format!("{rel}:{line}: `{what}`"));
        }
    }
    problems
}

#[test]
fn audit_a6_detecta_cierres_que_paniquean_llamados_tras_await() {
    let src = "fn f() {\n    let reload = move || {\n        on_changed.run(());\n    };\n    let safe = move || {\n        on_changed.try_run(());\n    };\n    spawn(async move {\n        reload();\n        x().await;\n        safe();\n        list.reload();\n        reload();\n    });\n}\n";
    assert_eq!(closure_violations(src), vec![(13, "reload".to_string())]);
}

#[test]
fn audit_a6_salir_si_el_componente_no_existe_protege_lo_que_sigue() {
    let src = "fn f() {\n    let open = move || {\n        id.get_untracked();\n    };\n    spawn(async move {\n        x().await;\n        if busy.try_set(false).is_some() {\n            return;\n        }\n        open();\n    });\n}\n";
    assert_eq!(closure_violations(src), Vec::new());
}

#[test]
fn audit_a6_detecta_lecturas_en_temporizadores_y_fragmentos() {
    let src = "fn f() {\n    set_timeout(\n        move || {\n            a.get_untracked();\n        },\n        ms,\n    );\n    let (fut, c) = stream(\n        Chat { repo: p.get_value() },\n        move |chunk| {\n            live.with_untracked(|l| l.x);\n            live.try_update(|l| l.push(chunk));\n        },\n    );\n}\n";
    assert_eq!(
        deferred_violations(src),
        vec![(4, ".get_untracked()"), (11, ".with_untracked(")]
    );
}

#[test]
fn audit_a6_los_cierres_llamados_tras_un_await_no_paniquean() {
    let problems = scan(closure_violations);
    assert!(
        problems.is_empty(),
        "cierres que pueden hacer panic! si el componente se desmonta (usa `try_*` dentro):\n{}",
        problems.join("\n")
    );
}

#[test]
fn audit_a6_temporizadores_y_fragmentos_usan_variantes_try() {
    let problems = scan(deferred_violations);
    assert!(
        problems.is_empty(),
        "código diferido que puede hacer panic! si el componente se desmonta (usa `try_*`):\n{}",
        problems.join("\n")
    );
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
