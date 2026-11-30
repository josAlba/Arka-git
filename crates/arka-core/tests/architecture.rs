//! Test de arquitectura (constitución III): `arka-core` no hace E/S.
//!
//! - El manifiesto no puede depender de runtimes, red, llavero, Tauri ni de la infraestructura.
//! - Ningún fichero de `src/` puede usar `std::fs`, `std::process` ni `std::net`.

use std::path::{Path, PathBuf};

const FORBIDDEN_CRATES: [&str; 5] = ["tokio", "reqwest", "keyring", "tauri", "arka-infra"];
const FORBIDDEN_MODULES: [&str; 3] = ["fs", "process", "net"];

/// Dependencias (de cualquier sección `*dependencies*`) que incumplen la regla.
fn forbidden_dependencies(manifest: &str) -> Vec<String> {
    let mut in_deps = false;
    let mut found = Vec::new();
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            let section = line.trim_matches(|c| c == '[' || c == ']');
            in_deps = section.contains("dependencies");
            // `[dependencies.tokio]`
            if let Some(name) = section
                .rsplit('.')
                .next()
                .filter(|_| in_deps && section.contains("dependencies."))
            {
                found.extend(check_name(name));
            }
            continue;
        }
        if !in_deps || line.starts_with('#') || line.is_empty() {
            continue;
        }
        let name = line
            .split(['=', '.'])
            .next()
            .unwrap_or_default()
            .trim()
            .trim_matches('"');
        found.extend(check_name(name));
        // `foo = { package = "tokio" }`
        if let Some(pkg) = line.split("package").nth(1) {
            found.extend(check_name(
                pkg.trim_start_matches([' ', '='])
                    .split('"')
                    .nth(1)
                    .unwrap_or_default(),
            ));
        }
    }
    found
}

fn check_name(name: &str) -> Option<String> {
    FORBIDDEN_CRATES
        .iter()
        .any(|f| {
            name == *f || name.starts_with(&format!("{f}-")) || name.starts_with(&format!("{f}_"))
        })
        .then(|| name.to_string())
}

/// Líneas de código (no comentarios) que usan módulos de E/S de `std`.
fn io_usages(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut in_std_group = false;
    for (n, raw) in source.lines().enumerate() {
        let line = raw.split("//").next().unwrap_or_default().trim();
        if line.is_empty() {
            continue;
        }
        let direct = FORBIDDEN_MODULES
            .iter()
            .any(|m| line.contains(&format!("std::{m}")));
        if line.contains("std::{") {
            in_std_group = true;
        }
        let grouped = in_std_group
            && line
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .any(|tok| FORBIDDEN_MODULES.contains(&tok));
        if in_std_group && line.contains("};") {
            in_std_group = false;
        }
        if direct || grouped {
            found.push(format!("{}: {}", n + 1, raw.trim()));
        }
    }
    found
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).expect("directorio legible") {
        let path = entry.expect("entrada").path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
    files
}

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn el_manifiesto_no_tiene_dependencias_de_e_s() {
    let manifest = std::fs::read_to_string(crate_dir().join("Cargo.toml")).expect("Cargo.toml");
    assert_eq!(
        forbidden_dependencies(&manifest),
        Vec::<String>::new(),
        "arka-core no puede depender de E/S"
    );
}

#[test]
fn ningun_fichero_de_src_usa_fs_process_ni_net() {
    let files = rust_files(&crate_dir().join("src"));
    assert!(files.len() > 20, "se esperaban los ficheros de src/");
    let violations: Vec<String> = files
        .iter()
        .flat_map(|f| {
            let source = std::fs::read_to_string(f).expect("fichero legible");
            io_usages(&source)
                .into_iter()
                .map(move |v| format!("{}:{v}", f.display()))
        })
        .collect();
    assert!(
        violations.is_empty(),
        "uso de E/S en arka-core:\n{}",
        violations.join("\n")
    );
}

#[test]
fn el_escaner_de_dependencias_detecta_violaciones() {
    let manifest = r#"
[package]
name = "tokio-like-name-in-package-is-fine"

[dependencies]
serde.workspace = true
tokio = { version = "1" }
arka-infra.workspace = true
rt = { package = "tokio", version = "1" }

[dev-dependencies]
tauri-build = "2"

[dependencies.reqwest]
version = "0.13"
"#;
    assert_eq!(
        forbidden_dependencies(manifest),
        ["tokio", "arka-infra", "tokio", "tauri-build", "reqwest"]
    );
}

#[test]
fn el_escaner_de_codigo_detecta_violaciones_e_ignora_comentarios() {
    let source = "//! No usa `std::fs`\nuse std::fs::read;\nuse std::{collections::HashMap, process};\nuse std::{\n    net::TcpStream,\n    sync::Arc,\n};\nlet x = 1; // std::net en comentario\nuse std::sync::Arc;\n";
    let found = io_usages(source);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found[0].starts_with("2:") && found[1].starts_with("3:") && found[2].starts_with("5:"));
}
