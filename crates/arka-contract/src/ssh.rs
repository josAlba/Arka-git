//! Repositorios remotos por SSH (F-24).

use crate::{PathDto, ScanFolderResultDto};
use serde::{Deserialize, Serialize};

/// F-24.1: cómo se autentica `ssh`. Arka nunca guarda contraseñas ni passphrases (ADR-0010).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SshAuthDto {
    /// Claves cargadas en ssh-agent (o las de `~/.ssh` por defecto).
    Agent,
    /// Clave privada concreta (`-i <ruta> -o IdentitiesOnly=yes`).
    Key { path: String },
    /// `host` es un alias de `~/.ssh/config`: usuario, puerto y clave salen de ahí.
    Config,
}

/// F-24.1: datos editables de una conexión (alta, edición y prueba).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshConnectionInputDto {
    pub name: String,
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub auth: SshAuthDto,
}

/// F-24.1: conexión guardada (sin secretos).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshConnectionDto {
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    pub auth: SshAuthDto,
    /// `usuario@host[:puerto]` para insignias y listas.
    pub label: String,
}

/// F-24.1: resultado de «Probar conexión».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshProbeDto {
    /// `uname -s` del servidor (`Linux`, `Darwin`…).
    pub os: String,
    /// `git version …` o `None` si git no está instalado en el servidor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_version: Option<String>,
    /// `$HOME` remoto.
    pub home: String,
}

/// F-24.2: carpeta de un listado remoto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEntryDto {
    pub name: String,
    pub path: String,
    /// Contiene `.git`.
    pub is_repository: bool,
    /// Empieza por `.`.
    pub hidden: bool,
}

/// F-24.2: listado de una carpeta remota (solo subcarpetas, ordenadas por nombre).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDirectoryDto {
    /// Ruta absoluta resuelta (`pwd` remoto).
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub entries: Vec<RemoteEntryDto>,
}

/// F-24.3: repositorio remoto añadido a Repositorios.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshRepositoryDto {
    pub connection_id: String,
    pub connection_name: String,
    /// `usuario@host[:puerto]` de la conexión (insignia).
    pub connection_label: String,
    pub path: String,
    pub name: String,
}

/// F-24.5: estado resumido de un repositorio remoto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRepoStatusDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub dirty_count: u32,
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SshConnections;
message!(
    SshConnections,
    "ssh.connections",
    Query,
    Vec<SshConnectionDto>
);

/// F-24.1: crea (sin `id`) o edita (con `id`) una conexión.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSshConnection {
    #[serde(default)]
    pub id: Option<String>,
    pub connection: SshConnectionInputDto,
}
message!(
    SaveSshConnection,
    "ssh.saveConnection",
    Command,
    SshConnectionDto
);

/// F-24.1: borra la conexión y olvida sus repositorios remotos (no toca el servidor).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteSshConnection {
    pub id: String,
}
message!(DeleteSshConnection, "ssh.deleteConnection", Command, ());

/// F-24.1: prueba una conexión (guardada o no) en modo `BatchMode`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestSshConnection {
    pub connection: SshConnectionInputDto,
}
message!(TestSshConnection, "ssh.testConnection", Query, SshProbeDto);

/// F-24.2: subcarpetas de `path` (`~` si va vacío).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshListDirectory {
    pub connection_id: String,
    #[serde(default)]
    pub path: String,
}
message!(
    SshListDirectory,
    "ssh.listDirectory",
    Query,
    RemoteDirectoryDto
);

/// F-24.3: repositorios git bajo `root` hasta `depth` niveles (1–6).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshFindRepositories {
    pub connection_id: String,
    pub root: String,
    pub depth: u8,
}
message!(
    SshFindRepositories,
    "ssh.findRepositories",
    Query,
    ScanFolderResultDto
);

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SshRepositories;
message!(
    SshRepositories,
    "ssh.repositories",
    Query,
    Vec<SshRepositoryDto>
);

/// F-24.3: añade repositorios remotos a Repositorios.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSshRepositories {
    pub connection_id: String,
    pub paths: Vec<String>,
}
message!(AddSshRepositories, "ssh.addRepositories", Command, ());

/// F-24.3: olvida un repositorio remoto (no borra nada en el servidor).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveSshRepository {
    pub connection_id: String,
    pub path: String,
}
message!(RemoveSshRepository, "ssh.removeRepository", Command, ());

/// F-24.4: clona en el servidor (streaming del progreso de git) y lo añade a los remotos.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshCloneRepository {
    pub connection_id: String,
    pub url: String,
    pub parent_dir: String,
    pub directory_name: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub depth: Option<u32>,
}
message!(SshCloneRepository, "ssh.clone", Command, PathDto);

/// F-24.5: rama y cambios de un repositorio remoto.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshRepositoryStatus {
    pub connection_id: String,
    pub path: String,
}
message!(
    SshRepositoryStatus,
    "ssh.repositoryStatus",
    Query,
    RemoteRepoStatusDto
);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_24_1_la_autenticacion_ssh_se_serializa_etiquetada_y_sin_secretos() {
        let input = SshConnectionInputDto {
            name: "dev".into(),
            host: "dev.example.com".into(),
            port: Some(2222),
            user: Some("ana".into()),
            auth: SshAuthDto::Key {
                path: "~/.ssh/id_ed25519".into(),
            },
        };
        let json = serde_json::to_value(&input).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "name": "dev",
                "host": "dev.example.com",
                "port": 2222,
                "user": "ana",
                "auth": { "kind": "key", "path": "~/.ssh/id_ed25519" }
            })
        );
        let agent: SshAuthDto =
            serde_json::from_value(serde_json::json!({ "kind": "agent" })).unwrap();
        assert_eq!(agent, SshAuthDto::Agent);
        let config: SshAuthDto =
            serde_json::from_value(serde_json::json!({ "kind": "config" })).unwrap();
        assert_eq!(config, SshAuthDto::Config);
    }
}
