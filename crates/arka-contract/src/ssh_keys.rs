//! Claves SSH (F-32).

use crate::ForgeKind;
use serde::{Deserialize, Serialize};

/// F-32.1: clave pública de `~/.ssh`. Nunca incluye la clave privada.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyDto {
    /// Nombre de archivo sin `.pub` (`id_ed25519`).
    pub name: String,
    /// Ruta de la clave pública (`…/id_ed25519.pub`).
    pub public_path: String,
    /// Ruta de la clave privada si existe el archivo (nunca se lee su contenido).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private_path: Option<String>,
    /// Tipo de `ssh-keygen -lf` (`ED25519`, `RSA`, `ECDSA`…) o el algoritmo de la `.pub`.
    pub key_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<u32>,
    #[serde(default)]
    pub comment: String,
    /// `SHA256:…`; `None` si `ssh-keygen` no pudo leer la clave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// Su huella aparece en `ssh-add -l`.
    #[serde(default)]
    pub loaded: bool,
}

/// F-32.1: estado de ssh-agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshAgentDto {
    pub available: bool,
    /// Explicación legible si no está disponible.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// F-32.1: claves de `~/.ssh`, estado del agente y valores sugeridos para generar una nueva.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeysDto {
    /// Carpeta de claves (`~/.ssh` expandida).
    pub directory: String,
    pub keys: Vec<SshKeyDto>,
    pub agent: SshAgentDto,
    /// Email global de git (comentario por defecto de una clave nueva).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_comment: Option<String>,
    /// Nombre de archivo libre para una clave Ed25519 nueva.
    #[serde(default)]
    pub suggested_name: String,
}

/// F-32.2: tipo de clave que se puede generar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SshKeyTypeDto {
    #[default]
    Ed25519,
    /// RSA de 4096 bits (servidores antiguos).
    Rsa,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SshKeys;
message!(SshKeys, "sshKeys.list", Query, SshKeysDto);

/// F-32.2: genera una clave nueva con `ssh-keygen` sin sobrescribir nada.
/// La passphrase solo viaja al proceso: no se registra ni aparece en `Debug`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateSshKey {
    #[serde(default)]
    pub key_type: SshKeyTypeDto,
    pub name: String,
    #[serde(default)]
    pub comment: String,
    /// Vacía = sin passphrase.
    #[serde(default)]
    pub passphrase: String,
}
message!(GenerateSshKey, "sshKeys.generate", Command, SshKeyDto);

impl std::fmt::Debug for GenerateSshKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let passphrase = if self.passphrase.is_empty() {
            ""
        } else {
            "***"
        };
        f.debug_struct("GenerateSshKey")
            .field("key_type", &self.key_type)
            .field("name", &self.name)
            .field("comment", &self.comment)
            .field("passphrase", &passphrase)
            .finish()
    }
}

/// F-32.3: contenido de la clave pública `<name>.pub` (para copiarla).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshPublicKey {
    pub name: String,
}
message!(SshPublicKey, "sshKeys.publicKey", Query, String);

/// F-32.3/F-32.6: `ssh-add <clave privada>`. Si la clave está protegida, la passphrase viaja al
/// ayudante `SSH_ASKPASS` por el entorno; nunca a la línea de órdenes ni al `Debug`.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct AddSshKeyToAgent {
    pub name: String,
    /// Vacía = intentar sin passphrase.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub passphrase: String,
}
message!(AddSshKeyToAgent, "sshKeys.addToAgent", Command, ());

impl std::fmt::Debug for AddSshKeyToAgent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let passphrase = if self.passphrase.is_empty() {
            ""
        } else {
            "***"
        };
        f.debug_struct("AddSshKeyToAgent")
            .field("name", &self.name)
            .field("passphrase", &passphrase)
            .finish()
    }
}

/// F-32.7: copia una clave (privada + `.pub`) a `~/.ssh` con permisos 0600/0644, sin sobrescribir.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSshKey {
    /// Ruta absoluta de la clave privada (o de su `.pub`).
    pub path: String,
    /// Nombre en `~/.ssh`; vacío = el del archivo.
    #[serde(default)]
    pub name: String,
}
message!(ImportSshKey, "sshKeys.import", Command, SshKeyDto);

/// F-32.8: borra la privada y la `.pub` de `~/.ssh` tras escribir el nombre de la clave.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteSshKey {
    pub name: String,
    /// Lo que escribió el usuario; debe coincidir con `name`.
    pub confirmation: String,
}
message!(DeleteSshKey, "sshKeys.delete", Command, ());

/// F-32.3: resultado interpretado de `ssh -T git@<host>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SshKeyTestStatus {
    /// La forja reconoce la clave.
    Authenticated,
    /// `Permission denied (publickey)`: la forja no conoce la clave o no está cargada.
    Denied,
    /// La clave del servidor no coincide con `known_hosts`.
    HostKeyChanged,
    /// No se resuelve el host o no hay conexión.
    Unreachable,
    TimedOut,
    Failed,
}

/// F-32.3: «Probar conexión».
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyTestDto {
    pub host: String,
    pub status: SshKeyTestStatus,
    /// Usuario de la forja si el saludo lo incluye.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// Última línea útil de la salida de `ssh` (sin secretos).
    #[serde(default)]
    pub message: String,
}

/// F-32.3: prueba `ssh -T git@<host>` con el agente o con una clave concreta.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSshKey {
    pub forge: ForgeKind,
    /// Clave a usar (`-i … -o IdentitiesOnly=yes`); `None` = las del agente.
    #[serde(default)]
    pub name: Option<String>,
}
message!(TestSshKey, "sshKeys.test", Query, SshKeyTestDto);

/// F-32.3: `gh ssh-key add <pub> --title <título>` (requiere `gh` autenticado).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadSshKeyToGitHub {
    pub name: String,
    pub title: String,
}
message!(UploadSshKeyToGitHub, "sshKeys.uploadToGitHub", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_32_generar_clave_nunca_muestra_la_passphrase_en_debug() {
        let msg: GenerateSshKey = serde_json::from_str(
            r#"{"keyType":"ed25519","name":"id_ed25519","comment":"ana@ejemplo.com","passphrase":"s3creta-larga"}"#,
        )
        .unwrap();
        assert_eq!(msg.key_type, SshKeyTypeDto::Ed25519);
        let debug = format!("{msg:?}");
        assert!(!debug.contains("s3creta-larga"));
        assert!(debug.contains("***"));
        assert_eq!(GenerateSshKey::TYPE, "sshKeys.generate");
        assert_eq!(GenerateSshKey::KIND, MessageKind::Command);
    }

    #[test]
    fn f_32_6_cargar_en_el_agente_nunca_muestra_la_passphrase() {
        let msg: AddSshKeyToAgent =
            serde_json::from_str(r#"{"name":"id","passphrase":"s3creta-larga"}"#).unwrap();
        assert!(!format!("{msg:?}").contains("s3creta-larga"));
        // Sin passphrase el mensaje sigue siendo `{"name": …}`.
        let plain: AddSshKeyToAgent = serde_json::from_str(r#"{"name":"id"}"#).unwrap();
        assert_eq!(
            serde_json::to_value(&plain).unwrap(),
            serde_json::json!({"name": "id"})
        );
        assert_eq!(ImportSshKey::TYPE, "sshKeys.import");
        assert_eq!(DeleteSshKey::KIND, MessageKind::Command);
    }

    #[test]
    fn f_32_claves_ssh_serializan_en_camel_case_sin_privada() {
        let key = SshKeyDto {
            name: "id_ed25519".into(),
            public_path: "/home/ana/.ssh/id_ed25519.pub".into(),
            key_type: "ED25519".into(),
            bits: Some(256),
            fingerprint: Some("SHA256:abc".into()),
            loaded: true,
            ..SshKeyDto::default()
        };
        let json = serde_json::to_value(&key).unwrap();
        assert_eq!(json["publicPath"], "/home/ana/.ssh/id_ed25519.pub");
        assert_eq!(json["keyType"], "ED25519");
        assert!(json.get("privatePath").is_none());
        assert_eq!(
            serde_json::to_value(SshKeyTestStatus::HostKeyChanged).unwrap(),
            "host-key-changed"
        );
        let q: TestSshKey = serde_json::from_str(r#"{"forge":"gitlab"}"#).unwrap();
        assert_eq!(q.forge, ForgeKind::Gitlab);
        assert_eq!(q.name, None);
    }
}
