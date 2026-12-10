//! B7: el icono `sparkle` significa IA. Todo botón `.btn` que lo lleve usa el estilo `btn ai`
//! (o `btn ai sm`), para que las acciones de IA se reconozcan igual en todas las vistas.
//!
//! Los elementos de menú (`role="menuitem"` o clases `*menu-item*`) no tienen estilo `.btn`:
//! si llevan `sparkle`, su texto tiene que ser de IA (el texto `es` de su clave dice «IA»).
//! Así una acción normal («Crear») no se disfraza de acción de IA.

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

/// Etiqueta de apertura (`<button …`, sin hijos) y fin del botón que contiene `at`, si `at`
/// está dentro de un `<button …>…</button>`.
fn enclosing_button(src: &str, at: usize) -> Option<(&str, usize)> {
    let before = &src[..at];
    let open = before.rfind("<button")?;
    if before[open..].contains("</button>") {
        return None;
    }
    let tag_start = open + "<button".len();
    let first_child = src[tag_start..].find('<').map_or(at, |p| tag_start + p);
    let end = src[at..].find("</button>").map_or(src.len(), |p| at + p);
    Some((&src[tag_start..first_child], end))
}

/// Clases (tokens) de una etiqueta de apertura. Solo mira la línea del atributo `class`.
fn tag_classes(tag: &str) -> Vec<String> {
    let Some(class_at) = tag.find("class=") else {
        return Vec::new();
    };
    tag[class_at + "class=".len()..]
        .lines()
        .next()
        .unwrap_or("")
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

fn is_menu_item(tag: &str) -> bool {
    tag.contains("role=\"menuitem\"")
        || tag_classes(tag)
            .iter()
            .any(|c| c.contains("menu-item") || c.contains("menuitem"))
}

/// Primera clave `t("…")` del texto del botón, entre el icono y `</button>`.
fn label_key(content: &str) -> Option<&str> {
    let start = content.find("t(\"")? + "t(\"".len();
    let len = content[start..].find('"')?;
    Some(&content[start..start + len])
}

/// Líneas con `sparkle` en un `.btn` sin `ai`, o en un elemento de menú cuyo texto
/// (`is_ai_label(clave)`) no es de IA.
fn violations(src: &str, is_ai_label: impl Fn(&str) -> bool) -> Vec<usize> {
    let mut out = Vec::new();
    for (at, _) in src.match_indices("name=\"sparkle\"") {
        let Some((tag, end)) = enclosing_button(src, at) else {
            continue;
        };
        let classes = tag_classes(tag);
        let is_btn = classes.iter().any(|c| c == "btn");
        let is_ai = classes.iter().any(|c| c == "ai");
        let bad = if is_btn {
            !is_ai
        } else if is_menu_item(tag) {
            !label_key(&src[at..end]).is_some_and(&is_ai_label)
        } else {
            false
        };
        if bad {
            out.push(src[..at].lines().count());
        }
    }
    out
}

/// El texto `es` de la clave nombra la IA.
fn is_ai_text(key: &str) -> bool {
    arka_ui::i18n::entry(key).is_some_and(|e| {
        e.es.split(|c: char| !c.is_alphanumeric())
            .any(|w| w == "IA")
    })
}

#[test]
fn b7_detecta_un_boton_con_sparkle_sin_clase_ai() {
    let none = |_: &str| false;
    let bad =
        "<button class=\"btn primary\" on:click=go>\n    <Icon name=\"sparkle\" />\n</button>";
    assert_eq!(violations(bad, none), vec![2]);
    let ghost = "<button\n    class=\"btn ghost sm x\"\n    type=\"button\"\n>\n    <span class=\"icon\"><Icon name=\"sparkle\" /></span>\n</button>";
    assert_eq!(violations(ghost, none), vec![5]);
    let ok = "<button class=\"btn ai sm\">\n    <Icon name=\"sparkle\" />\n</button>";
    assert!(violations(ok, none).is_empty());
    // Fuera de un botón (títulos, avatares) o en botones que no son `.btn` ni de menú no aplica.
    let heading = "<button class=\"btn\">x</button>\n<h3><Icon name=\"sparkle\" /></h3>";
    assert!(violations(heading, none).is_empty());
    let nav = "<button class=\"home-nav-item\">\n    <Icon name=\"sparkle\" />\n</button>";
    assert!(violations(nav, none).is_empty());
}

#[test]
fn b7_detecta_un_elemento_de_menu_con_sparkle_que_no_es_de_ia() {
    let ai = |key: &str| key == "menu.ai";
    let create = "<button role=\"menuitem\" on:click=go>\n    <Icon name=\"sparkle\" /> {move || t(\"projects.create\")}\n</button>";
    assert_eq!(violations(create, ai), vec![2]);
    let by_class = "<button\n    class=\"profile-menu-item\"\n>\n    <Icon name=\"sparkle\" /> {move || t(\"projects.create\")}\n</button>";
    assert_eq!(violations(by_class, ai), vec![4]);
    let ok = "<button role=\"menuitem\">\n    <Icon name=\"sparkle\" /> {move || t(\"menu.ai\")}\n</button>";
    assert!(violations(ok, ai).is_empty());
    // Sin texto traducible no se sabe qué hace: cuenta como fallo.
    let unlabeled = "<button role=\"menuitem\">\n    <Icon name=\"sparkle\" />\n</button>";
    assert_eq!(violations(unlabeled, ai), vec![2]);
}

#[test]
fn b7_reconoce_los_textos_de_ia_del_diccionario() {
    assert!(is_ai_text("app.profile_menu_ai"));
    assert!(!is_ai_text("projects.create"));
    assert!(!is_ai_text("clave.que.no.existe"));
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
        for line in violations(&src, is_ai_text) {
            bad.push(format!("{}:{line}", file.display()));
        }
    }
    assert!(
        bad.is_empty(),
        "icono sparkle (IA) en un botón `.btn` sin la clase `ai` (usa `btn ai` o `btn ai sm`) \
         o en un elemento de menú que no es una acción de IA (usa otro icono):\n{}",
        bad.join("\n")
    );
}
