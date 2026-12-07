//! F-08 / #159: lógica pura para añadir un remoto desde GitHub.
//!
//! Se prueba en nativo: nombre por defecto, normalización de URLs y detección de
//! duplicados sin depender del navegador ni del backend.

use arka_contract::RemoteDto;

/// Nombre propuesto al elegir un repositorio de GitHub.
///
/// El primer remoto se llama `origin`; si el repositorio ya tiene remotos, se usa el
/// nombre del repositorio para no pisar `origin`. Siempre queda editable.
pub fn default_remote_name(existing: &[RemoteDto], repo_name: &str) -> String {
    if existing.is_empty() {
        return "origin".to_string();
    }
    let name = repo_name.trim();
    if name.is_empty() {
        "origin".to_string()
    } else {
        name.to_string()
    }
}

/// Normaliza una URL de remoto para comparar duplicados.
///
/// Ignora el esquema (`https`, `ssh`, `git`), el usuario (`git@`), un puerto en la
/// autoridad, el sufijo `.git`, las barras finales y las mayúsculas del host. El
/// propietario y el repositorio conservan su caja porque GitHub los distingue.
pub fn normalize_remote_url(raw: &str) -> String {
    let mut value = raw.trim().trim_end_matches('/').to_string();
    value = strip_scheme(&value).to_string();

    // `git@github.com:ana/api` → `github.com:ana/api`.
    if let Some(at) = value.find('@')
        && !value[..at].contains('/')
    {
        value = value[at + 1..].to_string();
    }

    // Sintaxis scp (`host:owner/repo`) → `host/owner/repo`. Solo cuando los dos
    // puntos aparecen antes de cualquier barra, para no tocar rutas normales.
    if let Some(colon) = value.find(':')
        && !value[..colon].contains('/')
    {
        let (host, path) = value.split_at(colon);
        value = format!("{host}/{}", path.trim_start_matches(':'));
    }

    value = value.trim_end_matches('/').to_string();
    if value.len() >= 4 && value[value.len() - 4..].eq_ignore_ascii_case(".git") {
        value.truncate(value.len() - 4);
    }
    value = value.trim_end_matches('/').to_string();

    match value.split_once('/') {
        Some((host, path)) => format!("{}/{path}", host.to_lowercase()),
        None => value.to_lowercase(),
    }
}

fn strip_scheme(value: &str) -> &str {
    for scheme in ["https://", "http://", "ssh://", "git://"] {
        if value
            .get(..scheme.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(scheme))
        {
            return &value[scheme.len()..];
        }
    }
    value
}

/// Devuelve el remoto existente que ya apunta a `url` (fetch o push), si lo hay.
pub fn find_duplicate<'a>(existing: &'a [RemoteDto], url: &str) -> Option<&'a RemoteDto> {
    let target = normalize_remote_url(url);
    if target.is_empty() {
        return None;
    }
    existing.iter().find(|remote| {
        normalize_remote_url(&remote.fetch_url) == target
            || normalize_remote_url(&remote.push_url) == target
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remote(name: &str, fetch: &str, push: &str) -> RemoteDto {
        RemoteDto {
            name: name.into(),
            fetch_url: fetch.into(),
            push_url: push.into(),
        }
    }

    #[test]
    fn f_08_primer_remoto_se_llama_origin() {
        assert_eq!(default_remote_name(&[], "api"), "origin");
    }

    #[test]
    fn f_08_con_remotos_previos_usa_el_nombre_del_repositorio() {
        let existing = vec![remote("origin", "https://github.com/ana/api", "")];
        assert_eq!(default_remote_name(&existing, "web"), "web");
    }

    #[test]
    fn f_08_normaliza_esquema_sufijo_barras_y_host() {
        assert_eq!(
            normalize_remote_url("HTTPS://GitHub.COM/Ana/API.git/"),
            "github.com/Ana/API"
        );
        assert_eq!(
            normalize_remote_url("https://github.com/Ana/API/"),
            "github.com/Ana/API"
        );
    }

    #[test]
    fn f_08_https_y_ssh_del_mismo_repo_coinciden() {
        let https = normalize_remote_url("https://github.com/ana/api.git");
        let ssh = normalize_remote_url("git@github.com:ana/api.git");
        let ssh_url = normalize_remote_url("ssh://git@github.com/ana/api.git");
        assert_eq!(https, ssh);
        assert_eq!(https, ssh_url);
        assert_eq!(https, "github.com/ana/api");
    }

    #[test]
    fn f_08_find_duplicate_compara_fetch_y_push() {
        let existing = vec![
            remote(
                "origin",
                "git@github.com:ana/api.git",
                "git@github.com:ana/api.git",
            ),
            remote("upstream", "https://github.com/ana/web", ""),
        ];
        assert_eq!(
            find_duplicate(&existing, "https://github.com/ana/api/").map(|r| r.name.as_str()),
            Some("origin")
        );
        assert_eq!(
            find_duplicate(&existing, "https://GitHub.com/ana/web.git").map(|r| r.name.as_str()),
            Some("upstream")
        );
        assert!(find_duplicate(&existing, "https://github.com/ana/otro").is_none());
        assert!(find_duplicate(&existing, "  ").is_none());
    }
}
