//! #268: errores que enseñan. Traduce un error de la capa de aplicación (código estable +
//! mensaje/stderr de git) a un título, una causa y una acción comprensibles.
//!
//! Lógica pura: se prueba en nativo con `cargo test -p arka-ui`. El componente
//! `ErrorState` y los toasts solo la pintan.

use crate::i18n::t;

/// Tipo de error reconocido, de lo más concreto (stderr) a lo más genérico.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitErrorKind {
    NotARepository,
    BadObject,
    NoCommits,
    Locked,
    DubiousOwnership,
    PermissionDenied,
    AuthFailed,
    Network,
    NotInstalled,
    Timeout,
    Cancelled,
    LocalChanges,
    Conflict,
    PushRejected,
    NoUpstream,
    Unknown,
}

/// Explicación de un error para la persona usuaria.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorExplanation {
    /// Qué ha pasado, en una frase corta.
    pub title: String,
    /// Por qué suele pasar.
    pub cause: String,
    /// Qué hacer para arreglarlo.
    pub action: String,
}

/// Clasifica un error por su código de dominio y, si es genérico, por el texto de git.
pub fn classify_git_error(code: &str, stderr: &str) -> GitErrorKind {
    let by_code = match code {
        "git.not-a-repository" => Some(GitErrorKind::NotARepository),
        "git.auth-failed" => Some(GitErrorKind::AuthFailed),
        "git.network" => Some(GitErrorKind::Network),
        "git.not-installed" => Some(GitErrorKind::NotInstalled),
        "git.timeout" => Some(GitErrorKind::Timeout),
        "git.cancelled" => Some(GitErrorKind::Cancelled),
        "git.local-changes" => Some(GitErrorKind::LocalChanges),
        "git.conflict" => Some(GitErrorKind::Conflict),
        "git.push-rejected" => Some(GitErrorKind::PushRejected),
        "git.no-upstream" => Some(GitErrorKind::NoUpstream),
        "git.stale-lock" | "git.lock-in-use" => Some(GitErrorKind::Locked),
        _ => None,
    };
    if let Some(kind) = by_code {
        return kind;
    }
    let lower = stderr.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));
    if has(&["not a git repository"]) {
        GitErrorKind::NotARepository
    } else if has(&["does not have any commits yet"]) {
        GitErrorKind::NoCommits
    } else if has(&["dubious ownership", "safe.directory"]) {
        GitErrorKind::DubiousOwnership
    } else if has(&["index.lock", ".lock': file exists", "another git process"]) {
        GitErrorKind::Locked
    } else if has(&[
        "bad object",
        "bad revision",
        "unknown revision",
        "invalid object",
        "is corrupt",
        "corrupt loose object",
        "unable to read",
        "missing blob",
        "missing tree",
        "missing commit",
        "does not point to a valid object",
    ]) {
        GitErrorKind::BadObject
    } else if has(&["permission denied", "operation not permitted"]) {
        GitErrorKind::PermissionDenied
    } else if has(&["could not resolve host", "unable to access"]) {
        GitErrorKind::Network
    } else {
        GitErrorKind::Unknown
    }
}

/// `(título, causa, acción)` de un error de git, en el idioma activo.
///
/// `code` es el código estable de `ErrorDto` y `stderr` su mensaje (para `git.failed`, la
/// última línea de stderr). Si el error no se reconoce y no viene de git, la causa es el
/// propio mensaje de la aplicación, que ya está redactado para la persona usuaria.
pub fn explain_git_error(code: &str, stderr: &str) -> ErrorExplanation {
    let (title, cause, action) = match classify_git_error(code, stderr) {
        GitErrorKind::NotARepository => (
            t("errors.not_repo_title"),
            t("errors.not_repo_cause"),
            t("errors.not_repo_action"),
        ),
        GitErrorKind::BadObject => (
            t("errors.bad_object_title"),
            t("errors.bad_object_cause"),
            t("errors.bad_object_action"),
        ),
        GitErrorKind::NoCommits => (
            t("errors.no_commits_title"),
            t("errors.no_commits_cause"),
            t("errors.no_commits_action"),
        ),
        GitErrorKind::Locked => (
            t("errors.locked_title"),
            t("errors.locked_cause"),
            t("errors.locked_action"),
        ),
        GitErrorKind::DubiousOwnership => (
            t("errors.ownership_title"),
            t("errors.ownership_cause"),
            t("errors.ownership_action"),
        ),
        GitErrorKind::PermissionDenied => (
            t("errors.permission_title"),
            t("errors.permission_cause"),
            t("errors.permission_action"),
        ),
        GitErrorKind::AuthFailed => (
            t("errors.auth_title"),
            t("errors.auth_cause"),
            t("errors.auth_action"),
        ),
        GitErrorKind::Network => (
            t("errors.network_title"),
            t("errors.network_cause"),
            t("errors.network_action"),
        ),
        GitErrorKind::NotInstalled => (
            t("errors.not_installed_title"),
            t("errors.not_installed_cause"),
            t("errors.not_installed_action"),
        ),
        GitErrorKind::Timeout => (
            t("errors.timeout_title"),
            t("errors.timeout_cause"),
            t("errors.timeout_action"),
        ),
        GitErrorKind::Cancelled => (
            t("errors.cancelled_title"),
            t("errors.cancelled_cause"),
            t("errors.cancelled_action"),
        ),
        GitErrorKind::LocalChanges => (
            t("errors.local_changes_title"),
            t("errors.local_changes_cause"),
            t("errors.local_changes_action"),
        ),
        GitErrorKind::Conflict => (
            t("errors.conflict_title"),
            t("errors.conflict_cause"),
            t("errors.conflict_action"),
        ),
        GitErrorKind::PushRejected => (
            t("errors.push_rejected_title"),
            t("errors.push_rejected_cause"),
            t("errors.push_rejected_action"),
        ),
        GitErrorKind::NoUpstream => (
            t("errors.no_upstream_title"),
            t("errors.no_upstream_cause"),
            t("errors.no_upstream_action"),
        ),
        GitErrorKind::Unknown => {
            let message = stderr.trim();
            let cause = if code == "git.failed" || message.is_empty() {
                t("errors.unknown_cause")
            } else {
                readable_message(message)
            };
            (t("errors.unknown_title"), cause, t("errors.unknown_action"))
        }
    };
    ErrorExplanation {
        title,
        cause,
        action,
    }
}

/// Mensaje sin el JSON con el que respondió un servicio: deja lo que lo precede y el texto de
/// `error`, `error.message` o `message`. El original completo sigue en [`technical_detail`].
fn readable_message(message: &str) -> String {
    let Some((prefix, json)) = message.find('{').and_then(|start| {
        let json = serde_json::from_str::<serde_json::Value>(&message[start..]).ok()?;
        Some((message[..start].trim().trim_end_matches(':'), json))
    }) else {
        return message.to_string();
    };
    let text = ["/error", "/error/message", "/message"]
        .iter()
        .find_map(|path| json.pointer(path)?.as_str())
        .map_or("", str::trim);
    match (prefix.is_empty(), text.is_empty()) {
        (false, false) => format!("{prefix}: {text}"),
        (false, true) => prefix.to_string(),
        (true, false) => text.to_string(),
        (true, true) => message.to_string(),
    }
}

/// Texto del plegable «Detalle técnico»: código estable y mensaje original, sin traducir.
pub fn technical_detail(code: &str, stderr: &str) -> String {
    let message = stderr.trim();
    if message.is_empty() {
        code.to_string()
    } else {
        format!("{code}\n{message}")
    }
}

/// Milisegundos que un toast permanece visible; `None` si se queda hasta cerrarlo.
///
/// #268: un error no desaparece solo (puede que no se haya leído). Un aviso con enlace
/// dura más para dar tiempo a pulsarlo.
pub fn toast_lifetime_ms(is_error: bool, has_action: bool) -> Option<u64> {
    if is_error {
        None
    } else if has_action {
        Some(8000)
    } else {
        Some(4000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_268_bad_object_head_is_a_damaged_repository_not_an_empty_one() {
        let kind = classify_git_error("git.failed", "fatal: bad object HEAD");
        assert_eq!(kind, GitErrorKind::BadObject);
        let e = explain_git_error("git.failed", "fatal: bad object HEAD");
        assert_eq!(e.title, "Faltan objetos o están dañados");
        assert!(e.action.contains("git fsck"), "{}", e.action);
    }

    #[test]
    fn issue_268_domain_codes_win_over_the_text() {
        assert_eq!(
            classify_git_error("git.auth-failed", "Permission denied (publickey)."),
            GitErrorKind::AuthFailed
        );
        assert_eq!(
            classify_git_error(
                "git.not-a-repository",
                "Esta carpeta no es un repositorio git"
            ),
            GitErrorKind::NotARepository
        );
        assert_eq!(
            classify_git_error("git.timeout", "git ha tardado demasiado"),
            GitErrorKind::Timeout
        );
        assert_eq!(
            classify_git_error("git.push-rejected", ""),
            GitErrorKind::PushRejected
        );
        // #329: bloqueo huérfano y bloqueo con un git vivo.
        assert_eq!(
            classify_git_error("git.stale-lock", ""),
            GitErrorKind::Locked
        );
        assert_eq!(
            classify_git_error("git.lock-in-use", ""),
            GitErrorKind::Locked
        );
    }

    #[test]
    fn issue_268_recognises_the_most_common_git_stderr() {
        let cases = [
            (
                "fatal: Unable to create '/r/.git/index.lock': File exists.",
                GitErrorKind::Locked,
            ),
            (
                "fatal: detected dubious ownership in repository at '/r'",
                GitErrorKind::DubiousOwnership,
            ),
            (
                "fatal: your current branch 'main' does not have any commits yet",
                GitErrorKind::NoCommits,
            ),
            (
                "error: object file .git/objects/ab/cd is empty\nfatal: loose object abcd is corrupt",
                GitErrorKind::BadObject,
            ),
            (
                "fatal: ambiguous argument 'v9': unknown revision or path not in the working tree.",
                GitErrorKind::BadObject,
            ),
            (
                "error: open(\"a.txt\"): Permission denied",
                GitErrorKind::PermissionDenied,
            ),
            (
                "fatal: not a git repository (or any of the parent directories): .git",
                GitErrorKind::NotARepository,
            ),
            ("algo raro", GitErrorKind::Unknown),
        ];
        for (stderr, expected) in cases {
            assert_eq!(
                classify_git_error("git.failed", stderr),
                expected,
                "{stderr}"
            );
        }
    }

    #[test]
    fn issue_268_every_known_kind_has_title_cause_and_action() {
        for (code, stderr) in [
            ("git.not-a-repository", ""),
            ("git.failed", "fatal: bad object HEAD"),
            ("git.failed", "does not have any commits yet"),
            ("git.failed", "index.lock"),
            ("git.failed", "dubious ownership"),
            ("git.failed", "permission denied"),
            ("git.auth-failed", ""),
            ("git.network", ""),
            ("git.not-installed", ""),
            ("git.timeout", ""),
            ("git.cancelled", ""),
            ("git.local-changes", ""),
            ("git.conflict", ""),
            ("git.push-rejected", ""),
            ("git.no-upstream", ""),
        ] {
            let e = explain_git_error(code, stderr);
            assert_ne!(classify_git_error(code, stderr), GitErrorKind::Unknown);
            for text in [&e.title, &e.cause, &e.action] {
                assert!(
                    !text.is_empty() && !text.starts_with("errors."),
                    "{code}: {text}"
                );
            }
        }
    }

    #[test]
    fn issue_268_unknown_git_errors_explain_generically_and_keep_app_messages() {
        let git = explain_git_error("git.failed", "fatal: something odd");
        assert_eq!(git.title, "Algo ha fallado");
        assert_ne!(git.cause, "fatal: something odd");

        let app = explain_git_error("ssh.connection-not-found", "La conexión SSH ya no existe");
        assert_eq!(app.cause, "La conexión SSH ya no existe");
    }

    #[test]
    fn f_44_a_json_reply_is_summarised_in_the_cause_and_kept_in_the_detail() {
        let raw = r#"Engram respondió 400 Bad Request: {"code":"bad","error":"limit \"x\" is not valid"}"#;
        assert_eq!(
            explain_git_error("engram.http", raw).cause,
            r#"Engram respondió 400 Bad Request: limit "x" is not valid"#
        );
        assert!(technical_detail("engram.http", raw).contains(r#""code":"bad""#));

        let cause = |message: &str| explain_git_error("x.http", message).cause;
        assert_eq!(
            cause(r#"Falló: {"error":{"message":"sin saldo"}}"#),
            "Falló: sin saldo"
        );
        assert_eq!(cause(r#"{"message":"sin saldo"}"#), "sin saldo");
        assert_eq!(cause(r#"Falló (500): {"code":7}"#), "Falló (500)");
        // Sin nada legible o sin JSON válido, el mensaje no se toca.
        assert_eq!(cause(r#"{"code":7}"#), r#"{"code":7}"#);
        assert_eq!(
            cause("Usa stash@{0} para volver"),
            "Usa stash@{0} para volver"
        );
    }

    #[test]
    fn issue_268_technical_detail_keeps_the_raw_stderr() {
        assert_eq!(
            technical_detail("git.failed", " fatal: bad object HEAD\n"),
            "git.failed\nfatal: bad object HEAD"
        );
        assert_eq!(technical_detail("git.timeout", "  "), "git.timeout");
    }

    #[test]
    fn issue_268_error_toasts_stay_until_dismissed() {
        assert_eq!(toast_lifetime_ms(true, false), None);
        assert_eq!(toast_lifetime_ms(true, true), None);
        assert_eq!(toast_lifetime_ms(false, true), Some(8000));
        assert_eq!(toast_lifetime_ms(false, false), Some(4000));
    }
}
