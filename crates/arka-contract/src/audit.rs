//! Auditoría de comandos (F-15).

use serde::{Deserialize, Serialize};

/// Origen de una ejecución auditada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AuditOriginDto {
    Git,
    Gh,
}

/// Una ejecución de `git`/`gh` tal como la muestra el panel de auditoría.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditEntryDto {
    pub id: u64,
    /// Fecha y hora RFC 3339 con milisegundos.
    pub at: String,
    pub origin: AuditOriginDto,
    /// Binario ejecutado (`git` o `gh`).
    pub command: String,
    /// Argumentos exactos, después de quitar secretos.
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub duration_ms: u64,
    pub code: i32,
    /// Primera línea útil de la salida (corta).
    pub summary: String,
    /// Salida resumida y redactada.
    pub output: String,
    pub output_truncated: bool,
}

/// `audit.entries`: consulta el registro de comandos ejecutados (más reciente primero).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogEntries {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<AuditOriginDto>,
    /// Ruta base del repositorio; también incluye comandos ejecutados en sus worktrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}
message!(AuditLogEntries, "audit.entries", Query, Vec<AuditEntryDto>);

/// `audit.clear`: vacía el registro en memoria.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ClearAuditLog;
message!(ClearAuditLog, "audit.clear", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_15_la_auditoria_serializa_en_camel_case() {
        let entry = AuditEntryDto {
            id: 7,
            at: "2026-12-05T10:00:00.000Z".into(),
            origin: AuditOriginDto::Gh,
            command: "gh".into(),
            args: vec!["pr".into(), "list".into()],
            cwd: Some("/repos/arka".into()),
            duration_ms: 120,
            code: 0,
            summary: "42 feat: login".into(),
            output: "42 feat: login".into(),
            output_truncated: false,
        };
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["durationMs"], 120);
        assert_eq!(json["outputTruncated"], false);
        assert_eq!(json["origin"], "gh");
        assert_eq!(
            serde_json::to_string(&AuditLogEntries::default()).unwrap(),
            "{}"
        );
    }

    #[test]
    fn f_157_las_columnas_del_historial_son_compatibles_y_se_acotan() {
        let defaults = GraphColumnsDto::default();
        assert_eq!(defaults.author_width, 120);
        assert!(defaults.show_graph && defaults.show_refs && defaults.show_badges);
        let legacy: AppSettingsDto = serde_json::from_str(
            r#"{"theme":"dark","language":"es","gitPath":"git","pullMode":"merge"}"#,
        )
        .unwrap();
        assert_eq!(legacy.graph_columns, GraphColumnsDto::default());
        let custom = GraphColumnsDto {
            author_width: 5,
            date_width: 999,
            hash_width: 0,
            graph_width: 999,
            author_mode: GraphAuthorModeDto::AvatarOnly,
            show_date: false,
            ..Default::default()
        }
        .sanitized();
        assert_eq!(
            (custom.author_width, custom.date_width, custom.hash_width),
            (48, 240, 48)
        );
        assert_eq!(custom.graph_width, 600);
        assert_eq!(custom.author_mode, GraphAuthorModeDto::AvatarOnly);
        assert!(!custom.show_date);
        let json = serde_json::to_value(&defaults).unwrap();
        assert_eq!(json["authorMode"], serde_json::json!("avatarName"));
    }
}
