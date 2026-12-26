//! F-23: adaptador HTTP de `ForgeApi` para GitHub, GitLab y Bitbucket Cloud.
//!
//! El token solo viaja en cabeceras de autenticación; nunca se registra ni forma parte de la URL.

use std::time::Duration;

use arka_core::github::domain::repository::RemoteRepository;
use std::sync::Arc;

use arka_core::assistant::application::ports::SecretStore;
use arka_core::integrations::application::host_credentials;
use arka_core::integrations::application::ports::{ForgeAccountsStore, ForgeApi, ForgeAuth};
use arka_core::integrations::domain::HostCredential;

use crate::git::runner::CredentialSource;
use arka_core::integrations::domain::{Forge, ForgeUser};
use arka_core::shared::{AppResult, DomainError};
use async_trait::async_trait;
use serde_json::Value;

const PER_PAGE: &str = "100";
/// Páginas que se leen como máximo de los repositorios propios en GitHub.
const MAX_PAGES: u32 = 20;
const SEARCH_PAGE: &str = "30";

/// A4: sin redirecciones a otro origen (`PRIVATE-TOKEN` las sobreviviría) y siempre con límites.
fn client() -> AppResult<reqwest::Client> {
    crate::http::build_client(
        |b| {
            b.connect_timeout(Duration::from_secs(15))
                .timeout(Duration::from_secs(45))
        },
        Duration::from_secs(45),
    )
}

/// Cliente HTTP de las forjas. `with_base` permite apuntar a un servidor local en tests.
#[derive(Clone)]
pub struct HttpForgeApi {
    client: AppResult<reqwest::Client>,
    base_override: Option<String>,
}

impl Default for HttpForgeApi {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpForgeApi {
    pub fn new() -> Self {
        Self {
            client: client(),
            base_override: None,
        }
    }

    pub fn with_base(base: impl Into<String>) -> Self {
        Self {
            client: client(),
            base_override: Some(base.into()),
        }
    }

    fn base(&self, forge: Forge, host: &str) -> String {
        if let Some(base) = &self.base_override {
            return base.trim_end_matches('/').to_string();
        }
        api_base(forge, host)
    }

    fn get(
        &self,
        auth: &ForgeAuth<'_>,
        path: &str,
        params: &[(&str, &str)],
    ) -> AppResult<reqwest::RequestBuilder> {
        let raw = format!("{}{path}", self.base(auth.forge, auth.host));
        let url = reqwest::Url::parse_with_params(&raw, params).map_err(|_| {
            DomainError::new("forge.invalid-host", format!("URL de API no válida: {raw}"))
        })?;
        let req = crate::http::require(&self.client)?.get(url);
        Ok(match auth.forge {
            Forge::GitHub => req
                .bearer_auth(auth.token)
                .header("Accept", "application/vnd.github+json")
                .header("X-GitHub-Api-Version", "2022-11-28"),
            Forge::GitLab => req.header("PRIVATE-TOKEN", auth.token),
            Forge::Bitbucket => {
                req.basic_auth(auth.auth_user.unwrap_or_default(), Some(auth.token))
            }
        })
    }

    async fn json(&self, auth: &ForgeAuth<'_>, req: reqwest::RequestBuilder) -> AppResult<Value> {
        let label = label(auth.forge);
        let resp = req.send().await.map_err(|e| network_error(&e, label))?;
        let status = resp.status().as_u16();
        let body = resp.text().await.map_err(|e| network_error(&e, label))?;
        if !(200..300).contains(&status) {
            return Err(http_error(status, label));
        }
        serde_json::from_str(&body).map_err(|_| {
            DomainError::new(
                "forge.invalid-response",
                format!("{label} ha devuelto una respuesta inesperada"),
            )
        })
    }
}

impl HttpForgeApi {
    /// GitHub no filtra esta lista en el servidor: se leen todas las páginas (con un tope) y la
    /// búsqueda se aplica después.
    async fn all_github_repositories(
        &self,
        auth: &ForgeAuth<'_>,
    ) -> AppResult<Vec<RemoteRepository>> {
        let mut out = Vec::new();
        for page in 1..=MAX_PAGES {
            let req = self.get(
                auth,
                "/user/repos",
                &[
                    ("per_page", PER_PAGE),
                    ("sort", "updated"),
                    ("affiliation", "owner,collaborator,organization_member"),
                    ("page", &page.to_string()),
                ],
            )?;
            let body = self.json(auth, req).await?;
            out.extend(parse_repositories(auth.forge, &body));
            let full = body
                .as_array()
                .is_some_and(|items| items.len().to_string() == PER_PAGE);
            if !full {
                break;
            }
        }
        Ok(out)
    }
}

/// URL base de la API REST según la forja y el host.
pub fn api_base(forge: Forge, host: &str) -> String {
    match forge {
        Forge::GitHub if host == "github.com" => "https://api.github.com".into(),
        Forge::GitHub => format!("https://{host}/api/v3"),
        Forge::GitLab => format!("https://{host}/api/v4"),
        Forge::Bitbucket => "https://api.bitbucket.org/2.0".into(),
    }
}

fn label(forge: Forge) -> &'static str {
    match forge {
        Forge::GitHub => "GitHub",
        Forge::GitLab => "GitLab",
        Forge::Bitbucket => "Bitbucket",
    }
}

fn network_error(e: &reqwest::Error, label: &str) -> DomainError {
    if e.is_timeout() {
        DomainError::new("forge.network", format!("{label} no responde (timeout)"))
    } else {
        DomainError::new(
            "forge.network",
            format!("No se puede conectar con {label}. Revisa la conexión y el host."),
        )
    }
}

pub fn http_error(status: u16, label: &str) -> DomainError {
    match status {
        401 => DomainError::new(
            "forge.unauthorized",
            format!("{label} rechaza el token: revisa que sea válido y no haya caducado"),
        ),
        403 => DomainError::new(
            "forge.forbidden",
            format!("El token de {label} no tiene permisos suficientes (lectura de repositorios)"),
        ),
        404 => DomainError::new(
            "forge.not-found",
            format!("{label}: no se encuentra la API en ese host"),
        ),
        429 => DomainError::new(
            "forge.rate-limited",
            format!("{label} limita las peticiones; inténtalo en unos minutos"),
        ),
        s => DomainError::new("forge.http", format!("{label}: error HTTP {s}")),
    }
}

fn s(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn at<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(v, |acc, key| acc.get(*key))
}

/// Quita `usuario@` de una URL HTTPS de clonado (Bitbucket la incluye).
pub fn strip_userinfo(url: &str) -> String {
    match url.strip_prefix("https://") {
        Some(rest) => match rest.split_once('/') {
            Some((authority, path)) => {
                let host = authority.rsplit('@').next().unwrap_or(authority);
                format!("https://{host}/{path}")
            }
            None => url.to_string(),
        },
        None => url.to_string(),
    }
}

pub fn parse_user(forge: Forge, v: &Value) -> Option<ForgeUser> {
    let (login, name, avatar) = match forge {
        Forge::GitHub => (s(v, "login"), s(v, "name"), s(v, "avatar_url")),
        Forge::GitLab => (s(v, "username"), s(v, "name"), s(v, "avatar_url")),
        Forge::Bitbucket => (
            s(v, "username").or_else(|| s(v, "nickname")),
            s(v, "display_name"),
            at(v, &["links", "avatar", "href"])
                .and_then(Value::as_str)
                .map(str::to_string),
        ),
    };
    Some(ForgeUser {
        login: login?,
        name,
        avatar_url: avatar,
    })
}

pub fn parse_repository(forge: Forge, v: &Value) -> Option<RemoteRepository> {
    match forge {
        Forge::GitHub => {
            let full = s(v, "full_name")?;
            Some(RemoteRepository {
                name: s(v, "name")?,
                owner: at(v, &["owner", "login"])
                    .and_then(Value::as_str)
                    .map_or_else(
                        || full.split('/').next().unwrap_or_default().into(),
                        str::to_string,
                    ),
                name_with_owner: full,
                description: s(v, "description"),
                url: s(v, "html_url")?,
                clone_url: s(v, "clone_url")?,
                is_private: v.get("private").and_then(Value::as_bool).unwrap_or(false),
                updated_at: s(v, "updated_at")
                    .or_else(|| s(v, "pushed_at"))
                    .unwrap_or_default(),
                language: s(v, "language"),
            })
        }
        Forge::GitLab => {
            let full = s(v, "path_with_namespace")?;
            Some(RemoteRepository {
                name: s(v, "path").or_else(|| s(v, "name"))?,
                owner: at(v, &["namespace", "full_path"])
                    .and_then(Value::as_str)
                    .map_or_else(
                        || {
                            full.rsplit_once('/')
                                .map(|(o, _)| o.to_string())
                                .unwrap_or_default()
                        },
                        str::to_string,
                    ),
                name_with_owner: full,
                description: s(v, "description"),
                url: s(v, "web_url")?,
                clone_url: s(v, "http_url_to_repo")?,
                is_private: s(v, "visibility").is_some_and(|vis| vis != "public"),
                updated_at: s(v, "last_activity_at").unwrap_or_default(),
                language: None,
            })
        }
        Forge::Bitbucket => {
            let full = s(v, "full_name")?;
            let clone = v
                .get("links")
                .and_then(|l| l.get("clone"))
                .and_then(Value::as_array)
                .and_then(|list| {
                    list.iter()
                        .find(|c| c.get("name").and_then(Value::as_str) == Some("https"))
                })
                .and_then(|c| s(c, "href"))?;
            Some(RemoteRepository {
                name: s(v, "slug").or_else(|| s(v, "name"))?,
                owner: full.split('/').next().unwrap_or_default().to_string(),
                name_with_owner: full,
                description: s(v, "description"),
                url: at(v, &["links", "html", "href"])
                    .and_then(Value::as_str)
                    .map(str::to_string)?,
                clone_url: strip_userinfo(&clone),
                is_private: v
                    .get("is_private")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                updated_at: s(v, "updated_on").unwrap_or_default(),
                language: s(v, "language"),
            })
        }
    }
}

/// Lista de repositorios de una respuesta (array directo o `items`/`values`).
pub fn parse_repositories(forge: Forge, v: &Value) -> Vec<RemoteRepository> {
    let list = v
        .as_array()
        .or_else(|| v.get("items").and_then(Value::as_array))
        .or_else(|| v.get("values").and_then(Value::as_array));
    list.map(|items| {
        items
            .iter()
            .filter_map(|item| parse_repository(forge, item))
            .collect()
    })
    .unwrap_or_default()
}

/// Escapa comillas para la sintaxis de filtros de Bitbucket (`name ~ "…"`).
fn bitbucket_filter(query: &str) -> String {
    format!("name ~ \"{}\"", query.replace(['\\', '"'], ""))
}

#[async_trait]
impl ForgeApi for HttpForgeApi {
    async fn verify(&self, auth: ForgeAuth<'_>) -> AppResult<ForgeUser> {
        let req = self.get(&auth, "/user", &[])?;
        let body = self.json(&auth, req).await?;
        parse_user(auth.forge, &body).ok_or_else(|| {
            DomainError::new(
                "forge.invalid-response",
                format!("{} no devuelve el usuario del token", label(auth.forge)),
            )
        })
    }

    async fn own_repositories(
        &self,
        auth: ForgeAuth<'_>,
        query: &str,
    ) -> AppResult<Vec<RemoteRepository>> {
        let query = query.trim();
        let filter = bitbucket_filter(query);
        let req = match auth.forge {
            Forge::GitHub => return self.all_github_repositories(&auth).await,
            Forge::GitLab => {
                let mut params = vec![
                    ("membership", "true"),
                    ("simple", "true"),
                    ("order_by", "last_activity_at"),
                    ("per_page", PER_PAGE),
                ];
                if !query.is_empty() {
                    params.push(("search", query));
                }
                self.get(&auth, "/projects", &params)?
            }
            Forge::Bitbucket => {
                let mut params = vec![
                    ("role", "member"),
                    ("pagelen", PER_PAGE),
                    ("sort", "-updated_on"),
                ];
                if !query.is_empty() {
                    params.push(("q", filter.as_str()));
                }
                self.get(&auth, "/repositories", &params)?
            }
        };
        let body = self.json(&auth, req).await?;
        Ok(parse_repositories(auth.forge, &body))
    }

    async fn search_public(
        &self,
        auth: ForgeAuth<'_>,
        query: &str,
    ) -> AppResult<Vec<RemoteRepository>> {
        let query = query.trim();
        let req = match auth.forge {
            Forge::GitHub => self.get(
                &auth,
                "/search/repositories",
                &[("q", query), ("per_page", SEARCH_PAGE)],
            )?,
            Forge::GitLab => self.get(
                &auth,
                "/projects",
                &[
                    ("search", query),
                    ("simple", "true"),
                    ("order_by", "last_activity_at"),
                    ("per_page", SEARCH_PAGE),
                ],
            )?,
            // Bitbucket Cloud no ofrece búsqueda global de repositorios.
            Forge::Bitbucket => return Ok(Vec::new()),
        };
        let body = self.json(&auth, req).await?;
        Ok(parse_repositories(auth.forge, &body))
    }
}

/// F-23.2: credenciales de las cuentas conectadas, leídas en cada comando de red.
pub struct ForgeCredentialSource {
    store: Arc<ForgeAccountsStore>,
    secrets: Arc<dyn SecretStore>,
}

impl ForgeCredentialSource {
    pub fn new(store: Arc<ForgeAccountsStore>, secrets: Arc<dyn SecretStore>) -> Self {
        Self { store, secrets }
    }
}

#[async_trait]
impl CredentialSource for ForgeCredentialSource {
    async fn credentials(&self) -> Vec<HostCredential> {
        host_credentials(self.store.as_ref(), self.secrets.as_ref()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn f_23_bases_de_api_por_forja_y_host() {
        assert_eq!(
            api_base(Forge::GitHub, "github.com"),
            "https://api.github.com"
        );
        assert_eq!(
            api_base(Forge::GitHub, "ghe.local"),
            "https://ghe.local/api/v3"
        );
        assert_eq!(
            api_base(Forge::GitLab, "git.x.com"),
            "https://git.x.com/api/v4"
        );
        assert_eq!(
            api_base(Forge::Bitbucket, "bitbucket.org"),
            "https://api.bitbucket.org/2.0"
        );
    }

    #[test]
    fn f_23_usuarios_de_cada_forja() {
        let gh = parse_user(
            Forge::GitHub,
            &json!({"login": "ana", "name": "Ana", "avatar_url": "a"}),
        )
        .unwrap();
        assert_eq!(
            (gh.login.as_str(), gh.name.as_deref()),
            ("ana", Some("Ana"))
        );
        let gl = parse_user(Forge::GitLab, &json!({"username": "leo", "name": null})).unwrap();
        assert_eq!((gl.login.as_str(), gl.name), ("leo", None));
        let bb = parse_user(
            Forge::Bitbucket,
            &json!({"nickname": "eva", "display_name": "Eva", "links": {"avatar": {"href": "x"}}}),
        )
        .unwrap();
        assert_eq!(
            (bb.login.as_str(), bb.avatar_url.as_deref()),
            ("eva", Some("x"))
        );
        assert!(parse_user(Forge::GitHub, &json!({})).is_none());
    }

    #[test]
    fn f_23_repos_de_github_desde_lista_y_busqueda() {
        let item = json!({
            "name": "api", "full_name": "ana/api", "owner": {"login": "ana"},
            "description": "API", "html_url": "https://github.com/ana/api",
            "clone_url": "https://github.com/ana/api.git", "private": true,
            "updated_at": "2026-12-01T00:00:00Z", "language": "Rust"
        });
        let list = parse_repositories(Forge::GitHub, &json!([item.clone()]));
        assert_eq!(list[0].clone_url, "https://github.com/ana/api.git");
        assert!(list[0].is_private);
        let search = parse_repositories(Forge::GitHub, &json!({"items": [item]}));
        assert_eq!(search[0].name_with_owner, "ana/api");
    }

    #[test]
    fn f_23_repos_de_gitlab_con_grupos_anidados() {
        let list = parse_repositories(
            Forge::GitLab,
            &json!([{
                "path": "web", "path_with_namespace": "org/front/web",
                "web_url": "https://gitlab.com/org/front/web",
                "http_url_to_repo": "https://gitlab.com/org/front/web.git",
                "visibility": "internal", "last_activity_at": "2026-11-01T00:00:00Z"
            }]),
        );
        assert_eq!(list[0].owner, "org/front");
        assert!(list[0].is_private);
    }

    #[test]
    fn f_23_repos_de_bitbucket_sin_usuario_en_la_url() {
        let list = parse_repositories(
            Forge::Bitbucket,
            &json!({"values": [{
                "slug": "pagos", "full_name": "equipo/pagos", "is_private": true,
                "updated_on": "2026-10-01", "language": "go",
                "links": {
                    "html": {"href": "https://bitbucket.org/equipo/pagos"},
                    "clone": [
                        {"name": "https", "href": "https://eva@bitbucket.org/equipo/pagos.git"},
                        {"name": "ssh", "href": "git@bitbucket.org:equipo/pagos.git"}
                    ]
                }
            }]}),
        );
        assert_eq!(list[0].clone_url, "https://bitbucket.org/equipo/pagos.git");
        assert_eq!(list[0].owner, "equipo");
    }

    #[test]
    fn f_23_errores_http_comprensibles() {
        assert_eq!(http_error(401, "GitHub").code, "forge.unauthorized");
        assert_eq!(http_error(403, "GitLab").code, "forge.forbidden");
        assert_eq!(http_error(500, "Bitbucket").code, "forge.http");
        assert_eq!(bitbucket_filter("a\"b"), "name ~ \"ab\"");
    }

    /// GitHub devuelve 100 por página y no busca: con más, los restantes no se encontraban.
    #[tokio::test]
    async fn f_23_3_github_recorre_todas_las_paginas() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let mut buffer = vec![0; 4096];
                let n = socket.read(&mut buffer).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&buffer[..n]).to_string();
                let (from, to) = if request.contains("page=2 ") || request.contains("page=2&") {
                    (100, 130)
                } else {
                    (0, 100)
                };
                let repos: Vec<Value> = (from..to)
                    .map(|i| {
                        json!({
                            "name": format!("r{i}"), "full_name": format!("ana/r{i}"),
                            "owner": {"login": "ana"}, "html_url": "https://github.com/ana/r",
                            "clone_url": "https://github.com/ana/r.git", "private": false,
                            "updated_at": "2026-12-01T00:00:00Z"
                        })
                    })
                    .collect();
                let body = Value::from(repos).to_string();
                let head = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all((head + &body).as_bytes()).await;
            }
        });
        let auth = ForgeAuth {
            forge: Forge::GitHub,
            host: "github.com",
            auth_user: None,
            token: "t",
        };
        let repos = HttpForgeApi::with_base(base)
            .own_repositories(auth, "r129")
            .await
            .unwrap();
        assert_eq!(repos.len(), 130);
        assert_eq!(repos[129].name, "r129");
    }
}
