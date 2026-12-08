//! F-23: cuentas de forjas (GitHub, GitLab, Bitbucket) y reglas puras de búsqueda y credenciales.

use serde::{Deserialize, Serialize};

use crate::github::domain::repository::RemoteRepository;
use crate::shared::{AppResult, fail};

/// Forja soportada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Forge {
    GitHub,
    GitLab,
    Bitbucket,
}

impl Forge {
    pub fn slug(self) -> &'static str {
        match self {
            Self::GitHub => "github",
            Self::GitLab => "gitlab",
            Self::Bitbucket => "bitbucket",
        }
    }

    pub fn default_host(self) -> &'static str {
        match self {
            Self::GitHub => "github.com",
            Self::GitLab => "gitlab.com",
            Self::Bitbucket => "bitbucket.org",
        }
    }

    /// Admite host propio (GitHub Enterprise, GitLab autogestionado); Bitbucket Cloud no.
    pub fn allows_custom_host(self) -> bool {
        !matches!(self, Self::Bitbucket)
    }

    /// Usuario que git debe enviar junto al token por HTTPS.
    pub fn git_username(self) -> &'static str {
        match self {
            Self::GitHub => "x-access-token",
            Self::GitLab => "oauth2",
            Self::Bitbucket => "x-bitbucket-api-token-auth",
        }
    }

    /// Bitbucket autentica la API con el email de Atlassian + API token.
    pub fn needs_auth_user(self) -> bool {
        matches!(self, Self::Bitbucket)
    }
}

/// Normaliza el host: sin esquema, sin barra final, en minúsculas. Vacío = host por defecto.
pub fn normalize_host(forge: Forge, raw: Option<&str>) -> AppResult<String> {
    let trimmed = raw.map(str::trim).unwrap_or_default();
    let host = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed)
        .trim_end_matches('/')
        .to_lowercase();
    if host.is_empty() {
        return Ok(forge.default_host().into());
    }
    if host.contains(char::is_whitespace) || host.contains('/') || host.contains('@') {
        return fail("forge.invalid-host", format!("Host no válido: «{trimmed}»"));
    }
    if host != forge.default_host() && !forge.allows_custom_host() {
        return fail(
            "forge.invalid-host",
            format!("{} solo admite {}", forge.slug(), forge.default_host()),
        );
    }
    Ok(host)
}

/// Identificador estable de una cuenta: `forja:host:login`.
pub fn account_id(forge: Forge, host: &str, login: &str) -> String {
    format!("{}:{host}:{login}", forge.slug())
}

/// Clave del token en el llavero del sistema (nunca en JSON ni en logs).
pub fn secret_key(id: &str) -> String {
    format!("forge.{id}.token")
}

/// Usuario autenticado que devuelve la API de la forja al verificar el token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgeUser {
    pub login: String,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
}

/// Cuenta conectada (sin secretos).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgeAccount {
    pub id: String,
    pub forge: Forge,
    pub host: String,
    pub login: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    /// Usuario para la API (email de Atlassian en Bitbucket); no es secreto.
    #[serde(default)]
    pub auth_user: Option<String>,
}

/// Credenciales que git necesita para un host (se pasan por entorno, nunca por argumentos).
#[derive(Clone, PartialEq, Eq)]
pub struct HostCredential {
    pub host: String,
    pub username: String,
    pub token: String,
}

impl std::fmt::Debug for HostCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostCredential")
            .field("host", &self.host)
            .field("username", &self.username)
            .field("token", &"***")
            .finish()
    }
}

/// Host de una URL de remoto HTTPS (`https://user@host:443/a/b.git` → `host`). SSH no aplica.
pub fn https_host(url: &str) -> Option<String> {
    let rest = url.trim().strip_prefix("https://")?;
    let authority = rest.split('/').next()?;
    let host = authority.rsplit('@').next()?.split(':').next()?;
    (!host.is_empty()).then(|| host.to_lowercase())
}

/// Filtra por nombre/propietario/descripción y ordena: primero los que empiezan por la búsqueda.
pub fn filter_repositories(repos: Vec<RemoteRepository>, query: &str) -> Vec<RemoteRepository> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return repos;
    }
    let mut hits: Vec<(bool, RemoteRepository)> = repos
        .into_iter()
        .filter(|r| {
            format!(
                "{} {} {}",
                r.name_with_owner,
                r.name,
                r.description.as_deref().unwrap_or_default()
            )
            .to_lowercase()
            .contains(&needle)
        })
        .map(|r| (r.name.to_lowercase().starts_with(&needle), r))
        .collect();
    hits.sort_by_key(|(prefix, _)| !*prefix);
    hits.into_iter().map(|(_, r)| r).collect()
}

/// Añade los resultados públicos que no estén ya entre los propios (por `name_with_owner`).
pub fn merge_unique(
    mut own: Vec<RemoteRepository>,
    public: Vec<RemoteRepository>,
    limit: usize,
) -> Vec<RemoteRepository> {
    for repo in public {
        if !own.iter().any(|r| {
            r.name_with_owner
                .eq_ignore_ascii_case(&repo.name_with_owner)
        }) {
            own.push(repo);
        }
    }
    own.truncate(limit);
    own
}

/// Las búsquedas públicas solo se lanzan con consultas de al menos 3 caracteres.
pub const PUBLIC_SEARCH_MIN: usize = 3;

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(owner: &str, name: &str, description: Option<&str>) -> RemoteRepository {
        RemoteRepository {
            name: name.into(),
            name_with_owner: format!("{owner}/{name}"),
            owner: owner.into(),
            description: description.map(Into::into),
            url: format!("https://x/{owner}/{name}"),
            clone_url: format!("https://x/{owner}/{name}.git"),
            is_private: false,
            updated_at: String::new(),
            language: None,
        }
    }

    #[test]
    fn f_23_1_el_host_se_normaliza_y_valida() {
        assert_eq!(normalize_host(Forge::GitLab, None).unwrap(), "gitlab.com");
        assert_eq!(
            normalize_host(Forge::GitLab, Some(" https://Git.Empresa.com/ ")).unwrap(),
            "git.empresa.com"
        );
        assert_eq!(
            normalize_host(Forge::Bitbucket, Some("https://bitbucket.org")).unwrap(),
            "bitbucket.org"
        );
        assert_eq!(
            normalize_host(Forge::Bitbucket, Some("bb.empresa.com"))
                .unwrap_err()
                .code,
            "forge.invalid-host"
        );
        assert_eq!(
            normalize_host(Forge::GitHub, Some("ghe.local/api"))
                .unwrap_err()
                .code,
            "forge.invalid-host"
        );
    }

    #[test]
    fn f_23_1_ids_y_claves_del_llavero_son_estables() {
        let id = account_id(Forge::GitHub, "github.com", "ana");
        assert_eq!(id, "github:github.com:ana");
        assert_eq!(secret_key(&id), "forge.github:github.com:ana.token");
    }

    #[test]
    fn f_23_2_usuario_git_segun_la_forja() {
        assert_eq!(Forge::GitHub.git_username(), "x-access-token");
        assert_eq!(Forge::GitLab.git_username(), "oauth2");
        assert_eq!(
            Forge::Bitbucket.git_username(),
            "x-bitbucket-api-token-auth"
        );
        assert!(Forge::Bitbucket.needs_auth_user() && !Forge::GitLab.needs_auth_user());
    }

    #[test]
    fn f_23_2_host_de_remotos_https() {
        assert_eq!(
            https_host("https://github.com/a/b.git").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            https_host("https://ana@Bitbucket.org:443/a/b.git").as_deref(),
            Some("bitbucket.org")
        );
        assert_eq!(https_host("git@github.com:a/b.git"), None);
    }

    #[test]
    fn f_23_2_el_token_no_aparece_en_debug() {
        let c = HostCredential {
            host: "github.com".into(),
            username: "x".into(),
            token: "ghp_secreto".into(),
        };
        assert!(!format!("{c:?}").contains("secreto"));
    }

    #[test]
    fn f_23_3_filtra_y_prioriza_por_prefijo() {
        let repos = vec![
            repo("ana", "web-api", None),
            repo("ana", "api", None),
            repo("org", "tienda", Some("API de pagos")),
            repo("org", "docs", None),
        ];
        let names: Vec<_> = filter_repositories(repos.clone(), "API")
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, ["api", "web-api", "tienda"]);
        assert_eq!(filter_repositories(repos, " ").len(), 4);
    }

    #[test]
    fn f_23_3_mezcla_sin_duplicados_y_con_limite() {
        let own = vec![repo("ana", "api", None)];
        let public = vec![
            repo("ANA", "api", None),
            repo("x", "api", None),
            repo("y", "api", None),
        ];
        let merged = merge_unique(own, public, 2);
        let names: Vec<_> = merged.iter().map(|r| r.name_with_owner.as_str()).collect();
        assert_eq!(names, ["ana/api", "x/api"]);
    }
}
