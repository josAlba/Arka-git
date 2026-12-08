//! F-23: lógica pura de integraciones (cuentas de forjas y wizard de clonado por pasos).

use arka_contract::{ForgeAccountDto, ForgeKind};

/// Origen de los repositorios en el wizard de clonado (F-23.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloneSource {
    /// Sesión de `gh` CLI.
    Gh,
    /// Cuenta conectada en Integraciones (por id).
    Account(String),
    /// URL escrita a mano.
    Manual,
}

/// Origen preseleccionado: URL precargada → manual; si no, `gh`, luego la primera cuenta.
pub fn default_source(
    has_initial_url: bool,
    gh_ready: bool,
    accounts: &[ForgeAccountDto],
) -> CloneSource {
    if has_initial_url {
        CloneSource::Manual
    } else if gh_ready {
        CloneSource::Gh
    } else if let Some(a) = accounts.first() {
        CloneSource::Account(a.id.clone())
    } else {
        CloneSource::Manual
    }
}

pub fn kind_slug(kind: ForgeKind) -> &'static str {
    match kind {
        ForgeKind::Github => "github",
        ForgeKind::Gitlab => "gitlab",
        ForgeKind::Bitbucket => "bitbucket",
    }
}

pub fn kind_label(kind: ForgeKind) -> &'static str {
    match kind {
        ForgeKind::Github => "GitHub",
        ForgeKind::Gitlab => "GitLab",
        ForgeKind::Bitbucket => "Bitbucket",
    }
}

pub fn default_host(kind: ForgeKind) -> &'static str {
    match kind {
        ForgeKind::Github => "github.com",
        ForgeKind::Gitlab => "gitlab.com",
        ForgeKind::Bitbucket => "bitbucket.org",
    }
}

/// GitHub Enterprise y GitLab autogestionado admiten host propio; Bitbucket Cloud no.
pub fn allows_custom_host(kind: ForgeKind) -> bool {
    !matches!(kind, ForgeKind::Bitbucket)
}

/// Bitbucket pide además el email de la cuenta de Atlassian.
pub fn needs_auth_user(kind: ForgeKind) -> bool {
    matches!(kind, ForgeKind::Bitbucket)
}

fn clean_host(kind: ForgeKind, host: &str) -> String {
    let h = host
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/');
    if h.is_empty() {
        default_host(kind).into()
    } else {
        h.to_lowercase()
    }
}

/// Página donde crear el token con los permisos que necesita Arka.
pub fn token_url(kind: ForgeKind, host: &str) -> String {
    let host = clean_host(kind, host);
    match kind {
        ForgeKind::Github => {
            format!(
                "https://{host}/settings/tokens/new?scopes=repo,read:org&description=Arka%20Git"
            )
        }
        ForgeKind::Gitlab => format!(
            "https://{host}/-/user_settings/personal_access_tokens?name=Arka%20Git&scopes=read_api,read_repository,write_repository"
        ),
        ForgeKind::Bitbucket => {
            "https://id.atlassian.com/manage-profile/security/api-tokens".into()
        }
    }
}

/// Texto de la cuenta: `login · host` (el host solo si no es el público).
pub fn account_label(a: &ForgeAccountDto) -> String {
    if a.host == default_host(a.kind) {
        a.login.clone()
    } else {
        format!("{} · {}", a.login, a.host)
    }
}

/// URL HTTPS de clonado a partir de la web del repositorio (`https://github.com/a/b` → `….git`).
pub fn https_clone_url(web_url: &str) -> String {
    let base = web_url.trim().trim_end_matches('/');
    if base.ends_with(".git") {
        base.into()
    } else {
        format!("{base}.git")
    }
}

/// Con `gh`, SSH por defecto salvo que haya una cuenta de github.com conectada (token por HTTPS).
pub fn gh_prefers_ssh(accounts: &[ForgeAccountDto]) -> bool {
    !accounts
        .iter()
        .any(|a| a.kind == ForgeKind::Github && a.host == "github.com")
}

/// Fase de `git clone --progress`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClonePhase {
    Connecting,
    Counting,
    Compressing,
    Receiving,
    Resolving,
    Checkout,
}

impl ClonePhase {
    /// Tramo `[inicio, fin)` del progreso total que ocupa la fase.
    fn span(self) -> (u32, u32) {
        match self {
            Self::Connecting => (0, 2),
            Self::Counting => (2, 6),
            Self::Compressing => (6, 12),
            Self::Receiving => (12, 82),
            Self::Resolving => (82, 95),
            Self::Checkout => (95, 100),
        }
    }
}

/// Progreso total de una línea de `git clone`: fase y porcentaje global (0–100).
pub fn clone_progress(line: &str) -> Option<(ClonePhase, u32)> {
    let l = line.to_lowercase();
    let phase = if l.contains("cloning into") {
        ClonePhase::Connecting
    } else if l.contains("enumerating objects") || l.contains("counting objects") {
        ClonePhase::Counting
    } else if l.contains("compressing objects") {
        ClonePhase::Compressing
    } else if l.contains("receiving objects") {
        ClonePhase::Receiving
    } else if l.contains("resolving deltas") {
        ClonePhase::Resolving
    } else if l.contains("updating files") || l.contains("checking out files") {
        ClonePhase::Checkout
    } else {
        return None;
    };
    let pct = crate::format::progress_percent(line).unwrap_or(0).min(100);
    let (start, end) = phase.span();
    Some((phase, start + (end - start) * pct / 100))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(kind: ForgeKind, host: &str, login: &str) -> ForgeAccountDto {
        ForgeAccountDto {
            id: format!("{}:{host}:{login}", kind_slug(kind)),
            kind,
            host: host.into(),
            login: login.into(),
            name: None,
            avatar_url: None,
            auth_user: None,
        }
    }

    #[test]
    fn f_23_3_origen_por_defecto() {
        let accs = vec![account(ForgeKind::Gitlab, "gitlab.com", "ana")];
        assert_eq!(default_source(true, true, &accs), CloneSource::Manual);
        assert_eq!(default_source(false, true, &accs), CloneSource::Gh);
        assert_eq!(
            default_source(false, false, &accs),
            CloneSource::Account("gitlab:gitlab.com:ana".into())
        );
        assert_eq!(default_source(false, false, &[]), CloneSource::Manual);
    }

    #[test]
    fn f_23_1_url_para_crear_el_token() {
        assert!(
            token_url(ForgeKind::Github, "").starts_with("https://github.com/settings/tokens/new")
        );
        assert!(
            token_url(ForgeKind::Gitlab, "https://Git.Empresa.com/")
                .starts_with("https://git.empresa.com/-/user_settings/personal_access_tokens")
        );
        assert!(token_url(ForgeKind::Bitbucket, "").contains("id.atlassian.com"));
    }

    #[test]
    fn f_23_1_reglas_por_forja() {
        assert!(allows_custom_host(ForgeKind::Gitlab));
        assert!(!allows_custom_host(ForgeKind::Bitbucket));
        assert!(needs_auth_user(ForgeKind::Bitbucket));
        assert!(!needs_auth_user(ForgeKind::Github));
    }

    #[test]
    fn f_23_1_etiqueta_de_cuenta() {
        assert_eq!(
            account_label(&account(ForgeKind::Github, "github.com", "ana")),
            "ana"
        );
        assert_eq!(
            account_label(&account(ForgeKind::Gitlab, "git.acme.io", "ana")),
            "ana · git.acme.io"
        );
    }

    #[test]
    fn f_23_3_protocolo_de_clonado_con_gh() {
        assert_eq!(
            https_clone_url("https://github.com/ana/api/"),
            "https://github.com/ana/api.git"
        );
        assert_eq!(
            https_clone_url("https://github.com/ana/api.git"),
            "https://github.com/ana/api.git"
        );
        assert!(gh_prefers_ssh(&[]));
        assert!(gh_prefers_ssh(&[account(
            ForgeKind::Gitlab,
            "gitlab.com",
            "ana"
        )]));
        assert!(!gh_prefers_ssh(&[account(
            ForgeKind::Github,
            "github.com",
            "ana"
        )]));
    }

    #[test]
    fn f_23_3_progreso_global_por_fases() {
        assert_eq!(
            clone_progress("Cloning into 'arka'..."),
            Some((ClonePhase::Connecting, 0))
        );
        assert_eq!(
            clone_progress("remote: Counting objects: 100% (50/50), done."),
            Some((ClonePhase::Counting, 6))
        );
        assert_eq!(
            clone_progress("Receiving objects:  50% (120/240), 1.2 MiB | 3 MiB/s"),
            Some((ClonePhase::Receiving, 47))
        );
        assert_eq!(
            clone_progress("Resolving deltas: 100% (80/80), done."),
            Some((ClonePhase::Resolving, 95))
        );
        assert_eq!(
            clone_progress("Updating files: 100% (300/300), done."),
            Some((ClonePhase::Checkout, 100))
        );
        assert_eq!(clone_progress("warning: algo"), None);
    }

    #[test]
    fn f_23_3_el_progreso_nunca_retrocede_entre_fases() {
        let lines = [
            "remote: Enumerating objects: 100% (10/10), done.",
            "remote: Compressing objects: 100% (8/8), done.",
            "Receiving objects:   0% (0/10)",
            "Receiving objects: 100% (10/10)",
            "Resolving deltas:   0% (0/2)",
            "Updating files:   0% (0/5)",
        ];
        let values: Vec<u32> = lines
            .iter()
            .filter_map(|l| clone_progress(l))
            .map(|(_, p)| p)
            .collect();
        assert!(values.windows(2).all(|w| w[0] <= w[1]), "{values:?}");
    }
}
