//! F-39: lógica pura de Ajustes → Configuración de git (se prueba en nativo).
//!
//! La validación que manda está en el dominio (`arka-core::settings::domain::git_config`); aquí
//! solo hay comprobaciones tempranas para habilitar botones y ayudas de presentación.

use arka_contract::{GitConfigDto, GitConfigEffectiveDto, GitConfigEntryDto, GitConfigScope};

/// Control de un atajo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutControl {
    /// Lista cerrada de valores.
    Choice(&'static [&'static str]),
    /// Texto libre (editor, pager).
    Text,
    /// Herramienta de diff o merge detectada.
    Tool,
}

/// F-39.3: atajos para las claves más comunes, con su control.
pub const SHORTCUTS: [(&str, ShortcutControl); 7] = [
    (
        "core.autocrlf",
        ShortcutControl::Choice(&["true", "false", "input"]),
    ),
    ("core.editor", ShortcutControl::Text),
    ("core.pager", ShortcutControl::Text),
    (
        "pull.rebase",
        ShortcutControl::Choice(&["false", "true", "merges", "interactive"]),
    ),
    ("fetch.prune", ShortcutControl::Choice(&["true", "false"])),
    ("diff.tool", ShortcutControl::Tool),
    ("merge.tool", ShortcutControl::Tool),
];

/// Igual que el dominio: `sección[.subsección].nombre` (sección alfanumérica o `-`, nombre que
/// empieza por letra).
pub fn key_looks_valid(raw: &str) -> bool {
    let key = raw.trim();
    if key.starts_with('-') || key.contains(['\n', '\r', '\0']) {
        return false;
    }
    let Some((section, rest)) = key.split_once('.') else {
        return false;
    };
    let (sub, name) = match rest.rsplit_once('.') {
        Some((sub, name)) => (Some(sub), name),
        None => (None, rest),
    };
    let section_ok = !section.is_empty()
        && section
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-');
    let name_ok = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    section_ok && name_ok && !sub.is_some_and(str::is_empty)
}

/// Entradas del ámbito que contienen el texto buscado en la clave, el valor o el origen
/// (sin distinguir mayúsculas).
pub fn filter_entries(entries: &[GitConfigEntryDto], query: &str) -> Vec<GitConfigEntryDto> {
    let q = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|e| {
            q.is_empty()
                || e.key.to_lowercase().contains(&q)
                || (!e.sensitive && e.value.to_lowercase().contains(&q))
                || e.origin.to_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

/// Entradas del ámbito elegido.
pub fn scope_entries(dto: &GitConfigDto, scope: GitConfigScope) -> &[GitConfigEntryDto] {
    match scope {
        GitConfigScope::Global => &dto.global,
        GitConfigScope::Local => &dto.local,
    }
}

/// Valor efectivo de una clave (sin distinguir mayúsculas en sección y nombre).
pub fn effective_for<'a>(dto: &'a GitConfigDto, key: &str) -> Option<&'a GitConfigEffectiveDto> {
    dto.effective
        .iter()
        .find(|e| e.key.eq_ignore_ascii_case(key))
}

/// Valor de la clave en el ámbito (última aparición), si lo define.
pub fn scope_value(dto: &GitConfigDto, scope: GitConfigScope, key: &str) -> Option<String> {
    scope_entries(dto, scope)
        .iter()
        .rev()
        .find(|e| e.key.eq_ignore_ascii_case(key))
        .map(|e| e.value.clone())
}

/// Error de herramienta externa que se explica con un mensaje de fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolIssue {
    /// No hay `diff.tool` / `merge.tool`.
    NotConfigured,
    /// La herramienta elegida no está instalada.
    NotFound,
}

/// Interpreta el código de error del backend.
pub fn tool_issue(code: &str) -> Option<ToolIssue> {
    match code {
        "external-tool.not-configured" => Some(ToolIssue::NotConfigured),
        "external-tool.not-found" => Some(ToolIssue::NotFound),
        _ => None,
    }
}

/// Comando que se mostrará en la confirmación de borrado.
pub fn unset_command(scope: GitConfigScope, key: &str) -> String {
    let flag = match scope {
        GitConfigScope::Global => "--global",
        GitConfigScope::Local => "--local",
    };
    format!("git config {flag} --unset-all {key}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, value: &str, sensitive: bool) -> GitConfigEntryDto {
        GitConfigEntryDto {
            key: key.into(),
            value: value.into(),
            origin: "/home/ana/.gitconfig".into(),
            sensitive,
            ..Default::default()
        }
    }

    #[test]
    fn f_39_valida_la_clave_antes_de_enviarla() {
        assert!(key_looks_valid("pull.rebase"));
        assert!(key_looks_valid(" remote.origin.url "));
        assert!(key_looks_valid("url.https://x/.insteadOf"));
        for bad in [
            "",
            "pull",
            "pull.",
            ".x",
            "a..b",
            "core.auto_crlf",
            "-c.x",
            "a.1b",
        ] {
            assert!(!key_looks_valid(bad), "{bad}");
        }
    }

    #[test]
    fn f_39_busca_por_clave_valor_u_origen_sin_mirar_secretos() {
        let entries = vec![
            entry("pull.rebase", "true", false),
            entry("core.editor", "code --wait", false),
            entry("github.token", "••••••", true),
        ];
        assert_eq!(filter_entries(&entries, "").len(), 3);
        assert_eq!(filter_entries(&entries, "EDITOR")[0].key, "core.editor");
        assert_eq!(filter_entries(&entries, "wait").len(), 1);
        assert_eq!(filter_entries(&entries, "••").len(), 0);
        assert_eq!(filter_entries(&entries, "gitconfig").len(), 3);
    }

    #[test]
    fn f_39_valores_por_ambito_y_efectivos() {
        let dto = GitConfigDto {
            global: vec![entry("pull.rebase", "false", false)],
            local: vec![entry("pull.rebase", "true", false)],
            has_local: true,
            effective: vec![GitConfigEffectiveDto {
                key: "pull.rebase".into(),
                value: "true".into(),
                scope: "local".into(),
                sensitive: false,
            }],
            conflicts: Vec::new(),
        };
        assert_eq!(
            scope_value(&dto, GitConfigScope::Global, "Pull.Rebase").as_deref(),
            Some("false")
        );
        assert_eq!(effective_for(&dto, "pull.rebase").unwrap().scope, "local");
        assert!(effective_for(&dto, "core.pager").is_none());
        assert_eq!(scope_entries(&dto, GitConfigScope::Local).len(), 1);
    }

    #[test]
    fn f_39_atajos_y_mensajes_de_fallback() {
        assert_eq!(SHORTCUTS.len(), 7);
        assert!(SHORTCUTS.iter().all(|(k, _)| key_looks_valid(k)));
        assert_eq!(
            tool_issue("external-tool.not-found"),
            Some(ToolIssue::NotFound)
        );
        assert_eq!(
            tool_issue("external-tool.not-configured"),
            Some(ToolIssue::NotConfigured)
        );
        assert_eq!(tool_issue("otro.error"), None);
        assert_eq!(
            unset_command(GitConfigScope::Local, "pull.rebase"),
            "git config --local --unset-all pull.rebase"
        );
    }
}
