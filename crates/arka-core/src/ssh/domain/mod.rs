//! F-24: modelo de conexiones SSH y rutas remotas (ADR-0010).
//!
//! Todo lo que acaba en la línea de órdenes de `ssh` o en el comando remoto pasa antes por estos value
//! objects: rechazan `-` inicial (inyección de opciones), espacios, saltos de línea y NUL.

pub mod keys;
pub mod remote_shell;

use arka_contract::{SshAuthDto, SshConnectionDto, SshConnectionInputDto, SshRepositoryDto};
use serde::{Deserialize, Serialize};

use crate::shared::{AppResult, fail};

pub use remote_shell::{RemotePath, shell_quote};

/// F-24.3: profundidad de búsqueda por defecto, mínima y máxima.
pub const DEFAULT_SCAN_DEPTH: u8 = 3;
pub const MAX_SCAN_DEPTH: u8 = 6;
/// F-24.3: límite de seguridad de repositorios por búsqueda.
pub const SCAN_LIMIT: usize = 500;
const MAX_NAME_LEN: usize = 60;

/// Autenticación de la conexión. Nunca contiene secretos.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SshAuth {
    Agent,
    Key { path: String },
    Config,
}

impl From<SshAuth> for SshAuthDto {
    fn from(a: SshAuth) -> Self {
        match a {
            SshAuth::Agent => Self::Agent,
            SshAuth::Key { path } => Self::Key { path },
            SshAuth::Config => Self::Config,
        }
    }
}

/// Conexión SSH guardada en `ssh-connections.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshConnection {
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub auth: SshAuth,
}

fn has_control(s: &str) -> bool {
    s.chars().any(char::is_control)
}

/// Host o alias: letras, dígitos, `.`, `-`, `_` y `:` (IPv6), sin `-` inicial.
pub fn validate_host(raw: &str) -> AppResult<String> {
    let host = raw.trim();
    let ok = !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'));
    if ok {
        Ok(host.to_string())
    } else {
        fail(
            "ssh.invalid-host",
            "Host no válido: usa un nombre, una IP o un alias de ~/.ssh/config",
        )
    }
}

/// Usuario remoto: letras, dígitos, `.`, `_` y `-`, sin `-` inicial.
pub fn validate_user(raw: &str) -> AppResult<Option<String>> {
    let user = raw.trim();
    if user.is_empty() {
        return Ok(None);
    }
    let ok = user.len() <= 64
        && !user.starts_with('-')
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if ok {
        Ok(Some(user.to_string()))
    } else {
        fail("ssh.invalid-user", "Usuario no válido")
    }
}

fn validate_auth(auth: &SshAuthDto) -> AppResult<SshAuth> {
    Ok(match auth {
        SshAuthDto::Agent => SshAuth::Agent,
        SshAuthDto::Config => SshAuth::Config,
        SshAuthDto::Key { path } => {
            let path = path.trim();
            if path.is_empty() || path.starts_with('-') || has_control(path) {
                return fail("ssh.invalid-key", "Indica la ruta de la clave privada");
            }
            SshAuth::Key { path: path.into() }
        }
    })
}

impl SshConnection {
    /// Valida los datos del wizard (F-24.1). El nombre vacío toma el host.
    pub fn from_input(id: impl Into<String>, input: &SshConnectionInputDto) -> AppResult<Self> {
        let host = validate_host(&input.host)?;
        let user = validate_user(input.user.as_deref().unwrap_or_default())?;
        if input.port == Some(0) {
            return fail("ssh.invalid-port", "El puerto debe estar entre 1 y 65535");
        }
        let auth = validate_auth(&input.auth)?;
        let name = match input.name.trim() {
            "" => host.clone(),
            n if n.chars().count() > MAX_NAME_LEN || has_control(n) => {
                return fail("ssh.invalid-name", "Nombre de conexión no válido");
            }
            n => n.to_string(),
        };
        Ok(Self {
            id: id.into(),
            name,
            host,
            port: input.port,
            user,
            auth,
        })
    }

    /// Destino para `ssh`: `usuario@host` o solo `host`.
    pub fn destination(&self) -> String {
        match &self.user {
            Some(u) => format!("{u}@{}", self.host),
            None => self.host.clone(),
        }
    }

    /// `usuario@host[:puerto]` para la interfaz.
    pub fn label(&self) -> String {
        match self.port {
            Some(p) if p != 22 => format!("{}:{p}", self.destination()),
            _ => self.destination(),
        }
    }
}

impl From<SshConnection> for SshConnectionDto {
    fn from(c: SshConnection) -> Self {
        let label = c.label();
        Self {
            id: c.id,
            name: c.name,
            host: c.host,
            port: c.port,
            user: c.user,
            auth: c.auth.into(),
            label,
        }
    }
}

/// Repositorio remoto conocido (F-24.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshRepository {
    pub connection_id: String,
    pub path: String,
}

impl SshRepository {
    pub fn to_dto(&self, connection: &SshConnection) -> SshRepositoryDto {
        SshRepositoryDto {
            connection_id: self.connection_id.clone(),
            connection_name: connection.name.clone(),
            connection_label: connection.label(),
            path: self.path.clone(),
            name: remote_shell::basename(&self.path).to_string(),
        }
    }
}

/// Añade repositorios sin duplicar (misma conexión y ruta).
pub fn add_repositories(
    mut list: Vec<SshRepository>,
    connection_id: &str,
    paths: &[RemotePath],
) -> Vec<SshRepository> {
    for p in paths {
        let exists = list
            .iter()
            .any(|r| r.connection_id == connection_id && r.path == p.as_str());
        if !exists {
            list.push(SshRepository {
                connection_id: connection_id.to_string(),
                path: p.as_str().to_string(),
            });
        }
    }
    list
}

/// Profundidad de búsqueda acotada a 1–6.
pub fn clamp_depth(depth: u8) -> u8 {
    depth.clamp(1, MAX_SCAN_DEPTH)
}

/// Nombre de carpeta para clonar: sin `/`, `.`/`..`, `-` inicial ni caracteres de control.
pub fn validate_dir_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    let ok = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.starts_with('-')
        && !name.contains('/')
        && !has_control(name);
    if ok {
        Ok(name.to_string())
    } else {
        fail("workspace.invalid-name", "Nombre de carpeta no válido")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(host: &str) -> SshConnectionInputDto {
        SshConnectionInputDto {
            name: String::new(),
            host: host.into(),
            port: None,
            user: Some("ana".into()),
            auth: SshAuthDto::Agent,
        }
    }

    #[test]
    fn f_24_1_una_conexion_valida_toma_el_host_como_nombre_y_compone_el_destino() {
        let c = SshConnection::from_input("c1", &input(" dev.example.com ")).unwrap();
        assert_eq!(c.name, "dev.example.com");
        assert_eq!(c.destination(), "ana@dev.example.com");
        assert_eq!(c.label(), "ana@dev.example.com");
        let mut i = input("10.0.0.2");
        i.port = Some(2222);
        i.user = None;
        let c = SshConnection::from_input("c2", &i).unwrap();
        assert_eq!(c.destination(), "10.0.0.2");
        assert_eq!(c.label(), "10.0.0.2:2222");
    }

    #[test]
    fn f_24_1_rechaza_hosts_que_inyectarian_opciones_o_comandos() {
        for bad in [
            "",
            "-oProxyCommand=evil",
            "host name",
            "host;rm",
            "a$(id)",
            "h\nx",
            "user@host",
        ] {
            let e = SshConnection::from_input("x", &input(bad)).unwrap_err();
            assert_eq!(e.code, "ssh.invalid-host", "{bad:?}");
        }
        assert!(SshConnection::from_input("x", &input("fe80::1")).is_ok());
        assert!(SshConnection::from_input("x", &input("mi_alias")).is_ok());
    }

    #[test]
    fn f_24_1_valida_usuario_puerto_clave_y_nombre() {
        let mut i = input("h");
        i.user = Some("-l root".into());
        assert_eq!(
            SshConnection::from_input("x", &i).unwrap_err().code,
            "ssh.invalid-user"
        );
        let mut i = input("h");
        i.port = Some(0);
        assert_eq!(
            SshConnection::from_input("x", &i).unwrap_err().code,
            "ssh.invalid-port"
        );
        let mut i = input("h");
        i.auth = SshAuthDto::Key { path: "  ".into() };
        assert_eq!(
            SshConnection::from_input("x", &i).unwrap_err().code,
            "ssh.invalid-key"
        );
        let mut i = input("h");
        i.auth = SshAuthDto::Key {
            path: "-oX=y".into(),
        };
        assert!(SshConnection::from_input("x", &i).is_err());
        let mut i = input("h");
        i.name = "x".repeat(61);
        assert_eq!(
            SshConnection::from_input("x", &i).unwrap_err().code,
            "ssh.invalid-name"
        );
        let mut i = input("h");
        i.user = Some("  ".into());
        assert_eq!(SshConnection::from_input("x", &i).unwrap().user, None);
    }

    #[test]
    fn f_24_1_el_json_persistido_no_contiene_secretos_y_conserva_la_autenticacion() {
        let mut i = input("h");
        i.auth = SshAuthDto::Key {
            path: "~/.ssh/id".into(),
        };
        let c = SshConnection::from_input("c", &i).unwrap();
        let json = serde_json::to_value(&c).unwrap();
        assert_eq!(
            json["auth"],
            serde_json::json!({"kind": "key", "path": "~/.ssh/id"})
        );
        let back: SshConnection = serde_json::from_value(json).unwrap();
        assert_eq!(back, c);
    }

    #[test]
    fn f_24_3_anadir_repositorios_no_duplica() {
        let p = |s: &str| RemotePath::parse(s).unwrap();
        let list = add_repositories(Vec::new(), "c1", &[p("~/a"), p("~/b")]);
        let list = add_repositories(list, "c1", &[p("~/a"), p("/srv/c")]);
        let list = add_repositories(list, "c2", &[p("~/a")]);
        let got: Vec<_> = list
            .iter()
            .map(|r| (r.connection_id.as_str(), r.path.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("c1", "~/a"),
                ("c1", "~/b"),
                ("c1", "/srv/c"),
                ("c2", "~/a")
            ]
        );
    }

    #[test]
    fn f_24_3_y_f_24_4_profundidad_y_nombre_de_carpeta() {
        assert_eq!(clamp_depth(0), 1);
        assert_eq!(clamp_depth(9), 6);
        assert_eq!(clamp_depth(3), 3);
        assert_eq!(validate_dir_name(" api ").unwrap(), "api");
        for bad in ["", ".", "..", "-x", "a/b", "a\nb"] {
            assert!(validate_dir_name(bad).is_err(), "{bad:?}");
        }
    }
}
