//! Auditoría A3 (#413): qué hosts HTTPS toca un comando de red de git.
//!
//! Solo se exporta al proceso de git el token de las cuentas cuyo host coincide con el remoto de
//! la operación, para que los hooks (husky, npm…) no hereden los tokens de todas las forjas.
//! Si no se puede determinar el host, no se exporta ninguno.

use arka_core::integrations::domain::HostCredential;

/// URL configurada en el repositorio (`remote.<n>.url`, `remote.<n>.pushurl`, `submodule.<n>.url`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfiguredUrl {
    pub key: String,
    pub url: String,
}

/// Patrón de `git config --get-regexp` con las URLs que interesan.
pub const URL_KEYS_PATTERN: &str = r"^(remote\..*\.(push)?url|submodule\..*\.url)$";

/// Interpreta la salida de `git config --get-regexp` (`clave valor` por línea).
pub fn parse_config_urls(out: &str) -> Vec<ConfiguredUrl> {
    out.lines()
        .filter_map(|l| {
            let (key, url) = l.trim().split_once(' ')?;
            Some(ConfiguredUrl {
                key: key.to_string(),
                url: url.trim().to_string(),
            })
        })
        .collect()
}

/// Host (sin usuario ni puerto, en minúsculas) de una URL `https://` o `http://`. Las URL SSH no
/// usan el helper de credenciales, así que devuelven `None`.
pub fn https_host(url: &str) -> Option<String> {
    let lower = url.trim().to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = if let Some(v6) = host_port.strip_prefix('[') {
        v6.split(']').next()?
    } else {
        host_port.split(':').next()?
    };
    (!host.is_empty()).then(|| host.to_string())
}

fn host_of(cred_host: &str) -> String {
    https_host(&format!("https://{cred_host}")).unwrap_or_else(|| cred_host.to_ascii_lowercase())
}

fn remote_name(key: &str) -> Option<&str> {
    let rest = key.strip_prefix("remote.")?;
    rest.strip_suffix(".pushurl")
        .or_else(|| rest.strip_suffix(".url"))
}

/// Primer argumento posicional tras el subcomando (y tras `prune`/`update`/`pull`/`fetch` en
/// `remote`, `submodule` y `lfs`).
fn first_positional(args: &[String]) -> Option<&str> {
    let skip = match args.first().map(String::as_str) {
        Some("remote" | "submodule" | "lfs") => 2,
        _ => 1,
    };
    args.iter()
        .skip(skip)
        .map(String::as_str)
        .find(|a| !a.starts_with('-'))
}

fn push_unique(hosts: &mut Vec<String>, host: Option<String>) {
    if let Some(h) = host
        && !hosts.contains(&h)
    {
        hosts.push(h);
    }
}

/// Hosts HTTPS a los que habla el comando de red `args` en un repositorio con estas URLs.
///
/// - `clone`: el host de la URL que se clona.
/// - Con un remoto explícito (URL o nombre configurado): solo su host.
/// - Sin remoto explícito (`fetch --all`, `pull`, `push` sin argumentos): los hosts de los remotos
///   del repositorio; `submodule update` añade los de los submódulos.
/// - Un nombre que no es ni URL ni remoto conocido: ninguno.
pub fn operation_hosts(args: &[String], urls: &[ConfiguredUrl]) -> Vec<String> {
    let mut hosts = Vec::new();
    let sub = args.first().map(String::as_str);
    if sub == Some("clone") {
        // La URL es el primer argumento que lo parece (las opciones con valor van antes).
        let url = args.iter().skip(1).find_map(|a| https_host(a));
        push_unique(&mut hosts, url);
        return hosts;
    }
    let explicit = (sub != Some("submodule"))
        .then(|| first_positional(args))
        .flatten();
    match explicit {
        Some(target) if target.contains("://") => push_unique(&mut hosts, https_host(target)),
        Some(name) => {
            for u in urls {
                if remote_name(&u.key) == Some(name) {
                    push_unique(&mut hosts, https_host(&u.url));
                }
            }
        }
        None => {
            let submodules = sub == Some("submodule");
            for u in urls {
                if remote_name(&u.key).is_some() || (submodules && u.key.starts_with("submodule."))
                {
                    push_unique(&mut hosts, https_host(&u.url));
                }
            }
        }
    }
    hosts
}

/// Credenciales de las cuentas cuyo host está en `hosts`.
pub fn credentials_for_hosts(creds: Vec<HostCredential>, hosts: &[String]) -> Vec<HostCredential> {
    creds
        .into_iter()
        .filter(|c| hosts.contains(&host_of(&c.host)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_string()).collect()
    }

    fn urls() -> Vec<ConfiguredUrl> {
        parse_config_urls(
            "remote.origin.url https://github.com/a/b.git\n\
             remote.origin.pushurl https://ana@github.com:443/a/b.git\n\
             remote.lab.url https://gitlab.com/a/b.git\n\
             remote.ssh.url git@bitbucket.org:a/b.git\n\
             submodule.vendor/lib.url https://codeberg.org/x/lib.git\n",
        )
    }

    fn cred(host: &str, token: &str) -> HostCredential {
        HostCredential {
            host: host.into(),
            username: "u".into(),
            token: token.into(),
        }
    }

    #[test]
    fn audit_a3_extrae_el_host_de_urls_https() {
        assert_eq!(
            https_host("https://github.com/a/b").as_deref(),
            Some("github.com")
        );
        assert_eq!(
            https_host("HTTPS://ana:pw@GitLab.example.com:8443/a").as_deref(),
            Some("gitlab.example.com")
        );
        assert_eq!(https_host("http://[::1]:3000/x").as_deref(), Some("::1"));
        assert_eq!(https_host("git@github.com:a/b.git"), None);
        assert_eq!(https_host("ssh://git@github.com/a/b"), None);
        assert_eq!(https_host("origin"), None);
        assert_eq!(https_host("https:///x"), None);
    }

    #[test]
    fn audit_a3_con_remoto_explicito_solo_su_host() {
        let u = urls();
        assert_eq!(
            operation_hosts(&a(&["push", "--progress", "--", "origin", "main"]), &u),
            ["github.com"]
        );
        assert_eq!(
            operation_hosts(&a(&["ls-remote", "--tags", "--", "lab"]), &u),
            ["gitlab.com"]
        );
        assert_eq!(
            operation_hosts(&a(&["remote", "prune", "lab"]), &u),
            ["gitlab.com"]
        );
        assert_eq!(
            operation_hosts(&a(&["fetch", "https://gitea.io/x.git"]), &u),
            ["gitea.io"]
        );
    }

    #[test]
    fn audit_a3_sin_host_determinable_ninguno() {
        let u = urls();
        assert!(operation_hosts(&a(&["push", "desconocido"]), &u).is_empty());
        assert!(operation_hosts(&a(&["push", "ssh"]), &u).is_empty());
        assert!(operation_hosts(&a(&["fetch", "--all"]), &[]).is_empty());
        assert!(operation_hosts(&a(&["clone", "--", "git@github.com:a/b", "d"]), &u).is_empty());
    }

    #[test]
    fn audit_a3_sin_remoto_explicito_los_remotos_del_repo() {
        let u = urls();
        assert_eq!(
            operation_hosts(&a(&["fetch", "--all", "--prune", "--progress"]), &u),
            ["github.com", "gitlab.com"]
        );
        assert_eq!(
            operation_hosts(
                &a(&["submodule", "update", "--init", "--recursive", "--progress"]),
                &u
            ),
            ["github.com", "gitlab.com", "codeberg.org"]
        );
    }

    #[test]
    fn audit_a3_clone_usa_el_host_de_la_url() {
        assert_eq!(
            operation_hosts(
                &a(&[
                    "clone",
                    "--progress",
                    "--branch",
                    "main",
                    "--",
                    "https://gitlab.com/a/b",
                    "/tmp/b"
                ]),
                &[]
            ),
            ["gitlab.com"]
        );
    }

    #[test]
    fn audit_a3_solo_pasan_las_credenciales_del_host_de_la_operacion() {
        let creds = vec![
            cred("github.com", "tok-github"),
            cred("GitLab.com", "tok-gitlab"),
            cred("git.example.com:8443", "tok-self"),
        ];
        let picked = credentials_for_hosts(creds.clone(), &["gitlab.com".into()]);
        assert_eq!(picked, vec![cred("GitLab.com", "tok-gitlab")]);
        let picked = credentials_for_hosts(creds.clone(), &["git.example.com".into()]);
        assert_eq!(picked, vec![cred("git.example.com:8443", "tok-self")]);
        assert!(credentials_for_hosts(creds, &[]).is_empty());
    }
}
