//! F-21.34: traducción de una nota de commit (F-21.33) a una observación externa (Engram).
//!
//! Lógica pura: qué se publica, con qué clave estable y cuándo se reintenta. Sin E/S.

use arka_contract::CommitInsightDto;
use serde::{Deserialize, Serialize};

use super::redaction::SecretsPolicy;

/// Prefijo de las claves de las notas que publica Arka (también sirve para no releerlas).
pub const TOPIC_PREFIX: &str = "arka/commit/";
/// Destino de la bandeja de salida.
pub const ENGRAM_TARGET: &str = "engram";
/// Intentos antes de dejar una publicación como fallida.
pub const MAX_ATTEMPTS: u32 = 5;
/// Rutas que se listan como mucho en la observación.
pub const MAX_PATHS: usize = 20;
/// Longitud máxima del título (en caracteres).
pub const MAX_TITLE_CHARS: usize = 120;
/// Espera antes de cada reintento, en segundos: 1 min, 5 min, 30 min y 2 h.
const BACKOFF_SECS: [i64; 4] = [60, 300, 1_800, 7_200];

/// Observación lista para enviar. Ya está redactada.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalNote {
    pub sha: String,
    /// Clave estable: volver a publicar el mismo commit actualiza en lugar de duplicar.
    pub key: String,
    /// `decision` si la nota tiene decisiones; si no, `discovery`.
    pub kind: String,
    pub title: String,
    pub content: String,
}

/// Clave estable de un commit.
pub fn topic_key(sha: &str) -> String {
    format!("{TOPIC_PREFIX}{sha}")
}

/// `true` si la clave es de una nota publicada por Arka.
pub fn is_arka_key(key: &str) -> bool {
    key.trim().starts_with(TOPIC_PREFIX)
}

/// Traduce una nota a una observación. `None` si no hay nada que publicar
/// (commit sin cambios, sin modelo o sin resumen).
pub fn external_note(insight: &CommitInsightDto, policy: &SecretsPolicy) -> Option<ExternalNote> {
    if insight.model.trim().is_empty() || insight.summary.trim().is_empty() {
        return None;
    }
    let scrub = |text: &str| policy.scrub(text.trim()).text;
    let subject = scrub(&insight.subject);
    let title = truncate_chars(
        format!("{} {}", insight.short_sha.trim(), subject.trim()).trim(),
        MAX_TITLE_CHARS,
    );

    let mut content = String::new();
    content.push_str(&scrub(&insight.summary));
    if !insight.intent.trim().is_empty() {
        content.push_str("\n\n**Intención**: ");
        content.push_str(&scrub(&insight.intent));
    }
    push_list(&mut content, "Decisiones", &insight.decisions, &scrub);
    push_list(&mut content, "Riesgos", &insight.risks, &scrub);
    let paths: Vec<String> = insight
        .paths
        .iter()
        .filter(|p| !policy.is_denied_path(p))
        .take(MAX_PATHS)
        .cloned()
        .collect();
    if !paths.is_empty() {
        content.push_str("\n\n**Archivos**: ");
        content.push_str(
            &paths
                .iter()
                .map(|p| format!("`{p}`"))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    content.push_str(&format!(
        "\n\n---\nINFERRED · revisión automática de Arka ({}) · commit:{}",
        insight.model.trim(),
        insight.sha
    ));
    if insight.truncated || insight.partial {
        content.push_str(" · diff parcial");
    }

    Some(ExternalNote {
        sha: insight.sha.clone(),
        key: topic_key(&insight.sha),
        kind: if insight.decisions.iter().any(|d| !d.trim().is_empty()) {
            "decision".into()
        } else {
            "discovery".into()
        },
        title,
        content,
    })
}

fn push_list(content: &mut String, label: &str, items: &[String], scrub: &dyn Fn(&str) -> String) {
    let items: Vec<String> = items
        .iter()
        .filter(|i| !i.trim().is_empty())
        .map(|i| format!("- {}", scrub(i)))
        .collect();
    if items.is_empty() {
        return;
    }
    content.push_str(&format!("\n\n**{label}**:\n"));
    content.push_str(&items.join("\n"));
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut cut: String = text.chars().take(max.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// Cuándo reintentar tras `attempts` intentos fallidos (Unix, segundos).
/// `None` si ya no se reintenta: la publicación queda fallida.
pub fn next_attempt_at(attempts: u32, now: i64) -> Option<i64> {
    if attempts == 0 {
        return Some(now);
    }
    if attempts >= MAX_ATTEMPTS {
        return None;
    }
    let index = (attempts as usize - 1).min(BACKOFF_SECS.len() - 1);
    Some(now + BACKOFF_SECS[index])
}

/// Normaliza un nombre de proyecto como lo hace Engram (minúsculas, sin `--` ni `__`).
pub fn canonical_project(name: &str) -> Option<String> {
    let mut canonical = name.trim().to_lowercase();
    while canonical.contains("--") {
        canonical = canonical.replace("--", "-");
    }
    while canonical.contains("__") {
        canonical = canonical.replace("__", "_");
    }
    if canonical.is_empty() || canonical.contains('/') || canonical.contains('\\') {
        return None;
    }
    Some(canonical)
}

/// Último segmento de una URL de remoto (`git@host:o/repo.git` → `repo`), como Engram.
pub fn repo_name_from_remote(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches(".git");
    url.split(['/', ':', '\\'])
        .rfind(|part| !part.trim().is_empty())
        .and_then(canonical_project)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note() -> CommitInsightDto {
        CommitInsightDto {
            sha: "abcdef1234567890".into(),
            short_sha: "abcdef1".into(),
            subject: "feat: cola de publicación".into(),
            summary: "Añade una cola.".into(),
            intent: "Que no se pierdan notas.".into(),
            decisions: vec!["Bandeja en SQLite".into(), " ".into()],
            risks: vec!["Clave AKIAIOSFODNN7EXAMPLE en un test".into()],
            paths: vec![".env".into(), "src/a.rs".into()],
            model: "claude".into(),
            reviewed_at: "2026-12-18T10:00:00Z".into(),
            ..CommitInsightDto::default()
        }
    }

    fn policy() -> SecretsPolicy {
        SecretsPolicy::new("/home/ana")
    }

    #[test]
    fn f_21_34_traduce_la_nota_con_clave_estable_cita_e_inferred() {
        let out = external_note(&note(), &policy()).unwrap();
        assert_eq!(out.key, "arka/commit/abcdef1234567890");
        assert_eq!(out.kind, "decision");
        assert_eq!(out.title, "abcdef1 feat: cola de publicación");
        assert!(out.content.starts_with("Añade una cola."));
        assert!(
            out.content
                .contains("**Intención**: Que no se pierdan notas.")
        );
        assert!(out.content.contains("- Bandeja en SQLite"));
        assert!(out.content.contains("INFERRED"));
        assert!(out.content.contains("commit:abcdef1234567890"));
        assert!(out.content.contains("`src/a.rs`"));
    }

    #[test]
    fn f_21_34_redacta_y_quita_rutas_de_la_deny_list() {
        let out = external_note(&note(), &policy()).unwrap();
        assert!(!out.content.contains("AKIAIOSFODNN7EXAMPLE"));
        assert!(!out.content.contains(".env"));
    }

    #[test]
    fn f_21_34_sin_decisiones_es_discovery() {
        let mut n = note();
        n.decisions.clear();
        assert_eq!(external_note(&n, &policy()).unwrap().kind, "discovery");
    }

    #[test]
    fn f_21_34_las_notas_vacias_no_se_publican() {
        let mut n = note();
        n.model.clear();
        assert!(external_note(&n, &policy()).is_none());
        let mut n = note();
        n.summary = "  ".into();
        assert!(external_note(&n, &policy()).is_none());
    }

    #[test]
    fn f_21_34_el_titulo_se_recorta() {
        let mut n = note();
        n.subject = "x".repeat(300);
        let title = external_note(&n, &policy()).unwrap().title;
        assert_eq!(title.chars().count(), MAX_TITLE_CHARS);
        assert!(title.ends_with('…'));
    }

    #[test]
    fn f_21_34_reintentos_con_espera_creciente_y_tope() {
        assert_eq!(next_attempt_at(0, 100), Some(100));
        assert_eq!(next_attempt_at(1, 100), Some(160));
        assert_eq!(next_attempt_at(2, 100), Some(400));
        assert_eq!(next_attempt_at(4, 100), Some(7_300));
        assert_eq!(next_attempt_at(MAX_ATTEMPTS, 100), None);
    }

    #[test]
    fn f_21_34_reconoce_sus_propias_claves() {
        assert!(is_arka_key("arka/commit/abc"));
        assert!(!is_arka_key("architecture/auth"));
    }

    #[test]
    fn f_21_34_nombre_de_proyecto_como_engram() {
        assert_eq!(
            canonical_project(" Arka--Git ").as_deref(),
            Some("arka-git")
        );
        assert_eq!(canonical_project("a/b"), None);
        assert_eq!(
            repo_name_from_remote("git@github.com:josAlba/Arka-git.git").as_deref(),
            Some("arka-git")
        );
        assert_eq!(
            repo_name_from_remote("https://github.com/o/Repo/").as_deref(),
            Some("repo")
        );
        assert_eq!(repo_name_from_remote(""), None);
    }
}
