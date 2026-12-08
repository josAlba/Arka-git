//! F-24: lógica pura de la interfaz de repositorios remotos por SSH (se prueba en nativo).
//!
//! La validación que manda está en el dominio (`arka-core::ssh`); aquí solo hay ayudas de
//! presentación y comprobaciones tempranas para deshabilitar botones.

use arka_contract::{SshAuthDto, SshConnectionInputDto};

/// Repositorio remoto al que se ata un panel de terminal (F-24.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteTarget {
    pub connection_id: String,
    pub path: String,
}

impl RemoteTarget {
    /// Clave estable para el estado por repositorio del `Store` (pestañas de terminal).
    pub fn key(&self) -> String {
        format!("ssh:{}:{}", self.connection_id, self.path)
    }
}

/// Clave de autenticación para radios y resúmenes.
pub fn auth_kind(auth: &SshAuthDto) -> &'static str {
    match auth {
        SshAuthDto::Agent => "agent",
        SshAuthDto::Key { .. } => "key",
        SshAuthDto::Config => "config",
    }
}

/// Puerto fuera de 1–65535 o no numérico.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPort;

/// Puerto opcional: vacío = `None`; 1–65535 = `Some`; resto = error.
pub fn parse_port(raw: &str) -> Result<Option<u16>, InvalidPort> {
    let v = raw.trim();
    if v.is_empty() {
        return Ok(None);
    }
    match v.parse::<u16>() {
        Ok(0) | Err(_) => Err(InvalidPort),
        Ok(p) => Ok(Some(p)),
    }
}

/// Comprobación temprana del host (la regla completa vive en el dominio).
pub fn host_looks_valid(raw: &str) -> bool {
    let h = raw.trim();
    !h.is_empty()
        && !h.starts_with('-')
        && h.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
}

/// Comando `ssh` equivalente, para el resumen del wizard (solo informativo).
pub fn ssh_preview(input: &SshConnectionInputDto) -> String {
    let mut parts = vec!["ssh".to_string()];
    if let Some(port) = input.port {
        parts.push(format!("-p {port}"));
    }
    if let SshAuthDto::Key { path } = &input.auth {
        parts.push(format!("-i {}", path.trim()));
    }
    let host = input.host.trim();
    parts.push(match input.user.as_deref().map(str::trim) {
        Some(u) if !u.is_empty() => format!("{u}@{host}"),
        _ => host.to_string(),
    });
    parts.join(" ")
}

/// Une una carpeta remota y un nombre (`~` + `x` → `~/x`, `/` + `x` → `/x`).
pub fn join_remote(parent: &str, name: &str) -> String {
    let parent = parent.trim();
    let name = name.trim();
    if parent.is_empty() {
        return format!("~/{name}");
    }
    format!("{}/{name}", parent.trim_end_matches('/'))
}

/// Migas de pan de una ruta remota: `(etiqueta, ruta)`.
pub fn breadcrumbs(path: &str) -> Vec<(String, String)> {
    let path = path.trim();
    let (root, rest) = if let Some(rest) = path.strip_prefix('~') {
        ("~", rest)
    } else {
        ("/", path)
    };
    let mut out = vec![(root.to_string(), root.to_string())];
    let mut current = root.to_string();
    for seg in rest.split('/').filter(|s| !s.is_empty()) {
        current = if current == "/" {
            format!("/{seg}")
        } else {
            format!("{current}/{seg}")
        };
        out.push((seg.to_string(), current.clone()));
    }
    out
}

/// Vista previa del clonado remoto (F-24.4).
pub fn remote_clone_preview(
    url: &str,
    parent: &str,
    name: &str,
    branch: &str,
    shallow: bool,
) -> String {
    let mut cmd = String::from("git clone");
    if !branch.trim().is_empty() {
        cmd.push_str(&format!(" --branch {}", branch.trim()));
    }
    if shallow {
        cmd.push_str(" --depth 1");
    }
    let url = if url.trim().is_empty() {
        "<url>"
    } else {
        url.trim()
    };
    cmd.push_str(&format!(" {url} {}", join_remote(parent, name)));
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(auth: SshAuthDto) -> SshConnectionInputDto {
        SshConnectionInputDto {
            name: "dev".into(),
            host: " dev.example.com ".into(),
            port: Some(2222),
            user: Some("ana".into()),
            auth,
        }
    }

    #[test]
    fn f_24_5_la_clave_del_terminal_remoto_es_estable_y_distinta_de_una_ruta_local() {
        let t = RemoteTarget {
            connection_id: "c1".into(),
            path: "~/api".into(),
        };
        assert_eq!(t.key(), "ssh:c1:~/api");
        assert!(!t.key().starts_with('/'));
    }

    #[test]
    fn f_24_1_puerto_host_y_vista_previa() {
        assert_eq!(parse_port(""), Ok(None));
        assert_eq!(parse_port(" 22 "), Ok(Some(22)));
        assert_eq!(parse_port("0"), Err(InvalidPort));
        assert_eq!(parse_port("70000"), Err(InvalidPort));
        assert_eq!(parse_port("x"), Err(InvalidPort));
        assert!(host_looks_valid("dev.example.com"));
        assert!(!host_looks_valid("-oProxyCommand=x"));
        assert!(!host_looks_valid("a b"));
        assert_eq!(
            ssh_preview(&input(SshAuthDto::Key {
                path: "~/.ssh/id".into()
            })),
            "ssh -p 2222 -i ~/.ssh/id ana@dev.example.com"
        );
        assert_eq!(auth_kind(&SshAuthDto::Config), "config");
    }

    #[test]
    fn f_24_2_migas_de_pan_y_union_de_rutas() {
        let labels = |p: &str| {
            breadcrumbs(p)
                .into_iter()
                .map(|(l, p)| format!("{l}={p}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(labels("/home/ana"), ["/=/", "home=/home", "ana=/home/ana"]);
        assert_eq!(labels("~/src/api"), ["~=~", "src=~/src", "api=~/src/api"]);
        assert_eq!(labels("/"), ["/=/"]);
        assert_eq!(join_remote("~", "x"), "~/x");
        assert_eq!(join_remote("/srv/", "x"), "/srv/x");
        assert_eq!(join_remote("", "x"), "~/x");
    }

    #[test]
    fn f_24_4_vista_previa_del_clonado_remoto() {
        assert_eq!(
            remote_clone_preview("https://h/a.git", "~/src", "a", "main", true),
            "git clone --branch main --depth 1 https://h/a.git ~/src/a"
        );
        assert_eq!(
            remote_clone_preview("", "/srv", "x", "", false),
            "git clone <url> /srv/x"
        );
    }
}
