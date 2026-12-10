//! B7: el icono `sparkle` significa IA. Todo botón `.btn` que lo lleve usa el estilo `btn ai`
//! (o `btn ai sm`), para que las acciones de IA se reconozcan igual en todas las vistas.

use std::fs;
use std::path::{Path, PathBuf};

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

/// Clases (tokens) del botón que contiene `at`, si `at` está dentro de un `<button …>…</button>`.
/// Solo mira el atributo `class` de la etiqueta de apertura (antes del primer hijo).
fn enclosing_button_classes(src: &str, at: usize) -> Option<Vec<String>> {
    let before = &src[..at];
    let open = before.rfind("<button")?;
    if before[open..].contains("</button>") {
        return None;
    }
    let tag_start = open + "<button".len();
    let first_child = src[tag_start..].find('<').map_or(at, |p| tag_start + p);
    let tag = &src[tag_start..first_child];
    let Some(class_at) = tag.find("class=") else {
        return Some(Vec::new());
    };
    let value = tag[class_at + "class=".len()..]
        .lines()
        .next()
        .unwrap_or("");
    Some(
        value
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

fn violations(src: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for (at, _) in src.match_indices("name=\"sparkle\"") {
        let Some(classes) = enclosing_button_classes(src, at) else {
            continue;
        };
        let is_btn = classes.iter().any(|c| c == "btn");
        let is_ai = classes.iter().any(|c| c == "ai");
        if is_btn && !is_ai {
            out.push(src[..at].lines().count());
        }
    }
    out
}

#[test]
fn b7_detecta_un_boton_con_sparkle_sin_clase_ai() {
    let bad =
        "<button class=\"btn primary\" on:click=go>\n    <Icon name=\"sparkle\" />\n</button>";
    assert_eq!(violations(bad), vec![2]);
    let ghost = "<button\n    class=\"btn ghost sm x\"\n    type=\"button\"\n>\n    <span class=\"icon\"><Icon name=\"sparkle\" /></span>\n</button>";
    assert_eq!(violations(ghost), vec![5]);
    let ok = "<button class=\"btn ai sm\">\n    <Icon name=\"sparkle\" />\n</button>";
    assert!(violations(ok).is_empty());
    // Fuera de un botón (títulos, avatares) o en botones que no son `.btn` no aplica.
    let heading = "<button class=\"btn\">x</button>\n<h3><Icon name=\"sparkle\" /></h3>";
    assert!(violations(heading).is_empty());
    let item = "<button role=\"menuitem\">\n    <span class=\"btn\"><Icon name=\"sparkle\" /></span>\n</button>";
    assert!(violations(item).is_empty());
}

#[test]
fn b7_los_botones_con_sparkle_usan_btn_ai() {
    let mut files = Vec::new();
    rust_sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut bad = Vec::new();
    for file in files {
        let src = fs::read_to_string(&file).expect("fuente legible");
        for line in violations(&src) {
            bad.push(format!("{}:{line}", file.display()));
        }
    }
    assert!(
        bad.is_empty(),
        "botones con el icono sparkle (IA) sin la clase `ai`; usa `btn ai` o `btn ai sm`:\n{}",
        bad.join("\n")
    );
}
