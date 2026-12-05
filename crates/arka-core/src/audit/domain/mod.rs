//! Modelo de lectura de la auditoría de comandos (F-15).
//!
//! El registro vive en infraestructura; este modelo describe lo que la aplicación puede consultar
//! sin conocer cómo se guarda ni cómo se ejecutan los procesos.

use std::time::Duration;

use chrono::{DateTime, Utc};

/// Herramienta que produjo la ejecución.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AuditOrigin {
    Git,
    Gh,
}

impl AuditOrigin {
    /// Nombre estable que también usa el contrato IPC.
    pub fn as_str(self) -> &'static str {
        match self {
            AuditOrigin::Git => "git",
            AuditOrigin::Gh => "gh",
        }
    }
}

/// Ejecución tal como llega al puerto de auditoría. Las cadenas aún pueden contener secretos:
/// el adaptador que guarda es el responsable de redactarlas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandAuditEvent {
    pub origin: AuditOrigin,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub code: i32,
    pub duration: Duration,
    pub stdout: String,
    pub stderr: String,
}

/// Entrada ya almacenada y saneada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    pub id: u64,
    pub at: DateTime<Utc>,
    pub origin: AuditOrigin,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub code: i32,
    pub duration: Duration,
    pub summary: String,
    pub output: String,
    pub output_truncated: bool,
}

/// Filtro de la query `audit.entries`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditFilter {
    pub origin: Option<AuditOrigin>,
    /// Ruta base del repositorio: coincide con el `cwd` o con cualquier ruta hija.
    pub repo: Option<String>,
    pub text: Option<String>,
}

impl AuditFilter {
    pub fn matches(&self, entry: &AuditEntry) -> bool {
        if self.origin.is_some_and(|origin| origin != entry.origin) {
            return false;
        }
        if let Some(repo) = self
            .repo
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
            && !cwd_under(entry.cwd.as_deref(), repo)
        {
            return false;
        }
        if let Some(text) = self
            .text
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            let needle = text.to_lowercase();
            let haystack = format!(
                "{} {}\n{}\n{}",
                entry.command,
                entry.args.join(" "),
                entry.summary,
                entry.output
            )
            .to_lowercase();
            if !haystack.contains(&needle) {
                return false;
            }
        }
        true
    }
}

/// `cwd` es el repo o está dentro de él (soporta separadores de Windows).
fn cwd_under(cwd: Option<&str>, repo: &str) -> bool {
    let Some(cwd) = cwd else {
        return false;
    };
    let cwd = cwd.replace('\\', "/");
    let repo = repo.trim_end_matches(['/', '\\']).replace('\\', "/");
    cwd == repo
        || cwd
            .strip_prefix(&repo)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(origin: AuditOrigin, cwd: Option<&str>, args: &[&str]) -> AuditEntry {
        AuditEntry {
            id: 1,
            at: DateTime::UNIX_EPOCH,
            origin,
            command: origin.as_str().into(),
            args: args.iter().map(|a| (*a).into()).collect(),
            cwd: cwd.map(str::to_string),
            code: 0,
            duration: Duration::from_millis(12),
            summary: "ok".into(),
            output: "todo bien".into(),
            output_truncated: false,
        }
    }

    #[test]
    fn f_15_el_filtro_combina_origen_repo_y_texto() {
        let git = entry(
            AuditOrigin::Git,
            Some("/repos/arka/.git-worktrees/x"),
            &["status", "--porcelain"],
        );
        let gh = entry(AuditOrigin::Gh, Some("/repos/arka"), &["pr", "list"]);
        let other = entry(AuditOrigin::Git, Some("/repos/otro"), &["fetch"]);

        let by_origin = AuditFilter {
            origin: Some(AuditOrigin::Gh),
            ..Default::default()
        };
        assert!(by_origin.matches(&gh));
        assert!(!by_origin.matches(&git));

        let by_repo = AuditFilter {
            repo: Some("/repos/arka".into()),
            ..Default::default()
        };
        assert!(by_repo.matches(&git));
        assert!(by_repo.matches(&gh));
        assert!(!by_repo.matches(&other));

        let by_text = AuditFilter {
            text: Some("PORCELAIN".into()),
            ..Default::default()
        };
        assert!(by_text.matches(&git));
        assert!(!by_text.matches(&gh));

        let empty = AuditFilter::default();
        assert!(empty.matches(&git) && empty.matches(&gh) && empty.matches(&other));
    }

    #[test]
    fn f_15_el_filtro_por_repo_no_confunde_prefijos() {
        let entry = entry(AuditOrigin::Git, Some("/repos/arka-git"), &["status"]);
        let filter = AuditFilter {
            repo: Some("/repos/arka".into()),
            ..Default::default()
        };
        assert!(!filter.matches(&entry));
    }
}
