//! Remotos, sincronización y force push (F-08).

use serde::{Deserialize, Serialize};

/// F-08: remoto configurado con su URL de fetch y de push.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteDto {
    pub name: String,
    pub fetch_url: String,
    pub push_url: String,
}

/// Streaming: progreso de git.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fetch {
    pub repo: String,
    /// F-08.1: fetch automático en segundo plano. Nunca pide credenciales de forma interactiva
    /// (ni terminal, ni askpass, ni ventanas del gestor de credenciales) y tiene tiempo límite.
    #[serde(default)]
    pub unattended: bool,
}
message!(Fetch, "vc.fetch", Command, ());

/// Streaming: progreso de git.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pull {
    pub repo: String,
    pub rebase: bool,
    /// `git pull --ff-only` (solo avance rápido).
    #[serde(default)]
    pub ff_only: bool,
}
message!(Pull, "vc.pull", Command, ());

/// Streaming: progreso de git.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Push {
    pub repo: String,
    pub set_upstream: bool,
}
message!(Push, "vc.push", Command, ());

/// F-08: remotos configurados con sus URLs de fetch/push.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcRemotes {
    pub repo: String,
}
message!(VcRemotes, "vc.remotes", Query, Vec<RemoteDto>);

/// F-08: validación en vivo del nombre y la URL de un remoto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteValidationDto {
    pub valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateRemote {
    pub name: String,
    pub url: String,
}
message!(
    ValidateRemote,
    "vc.validateRemote",
    Query,
    RemoteValidationDto
);

/// F-08: commit del remoto que se perdería con un force push.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LostCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    /// ISO 8601.
    pub date: String,
}

/// F-08: estado previo al force push con lease.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForcePushPreviewDto {
    pub remote: String,
    pub branch: String,
    /// Referencia completa en el remoto, p. ej. `refs/heads/main`.
    pub remote_ref: String,
    pub local_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_hash: Option<String>,
    /// `false` cuando el push normal se rechazaría por no ser avance rápido.
    pub fast_forward: bool,
    /// Commits del remoto que no están en local y se perderían.
    #[serde(default)]
    pub lost_commits: Vec<LostCommitDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcForcePushPreview {
    pub repo: String,
    #[serde(default)]
    pub remote: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
}
message!(
    VcForcePushPreview,
    "vc.forcePushPreview",
    Query,
    ForcePushPreviewDto
);

/// F-08: fuerza el push solo con `--force-with-lease` y el hash remoto esperado.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForcePush {
    pub repo: String,
    pub remote: String,
    pub branch: String,
    /// Hash que debe seguir teniendo la rama remota; si cambió, git aborta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_remote: Option<String>,
}
message!(ForcePush, "vc.forcePush", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddRemote {
    pub repo: String,
    pub name: String,
    pub url: String,
    /// URL de push distinta de la de fetch; si falta, se usa `url`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_url: Option<String>,
}
message!(AddRemote, "vc.remote.add", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameRemote {
    pub repo: String,
    pub from: String,
    pub to: String,
}
message!(RenameRemote, "vc.remote.rename", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetRemoteUrl {
    pub repo: String,
    pub name: String,
    pub fetch_url: String,
    /// URL de push; si falta, se iguala a la de fetch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push_url: Option<String>,
}
message!(SetRemoteUrl, "vc.remote.setUrl", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveRemote {
    pub repo: String,
    pub name: String,
}
message!(RemoveRemote, "vc.remote.remove", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_08_1_el_fetch_manual_no_es_desatendido_por_defecto() {
        let manual: Fetch = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert!(!manual.unattended);
        let auto: Fetch = serde_json::from_str(r#"{"repo":"/r","unattended":true}"#).unwrap();
        assert!(auto.unattended);
    }
}
