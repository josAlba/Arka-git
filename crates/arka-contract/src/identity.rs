//! Identity: perfiles y reglas de identidad (F-20).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SigningFormat {
    Gpg,
    Ssh,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IdentityProfileDto {
    /// Vacío al crear: el backend asigna uno.
    pub id: String,
    pub label: String,
    pub user_name: String,
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_format: Option<SigningFormat>,
    pub sign_by_default: bool,
    pub color: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleKind {
    Path,
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRuleDto {
    pub profile_id: String,
    pub kind: RuleKind,
    pub pattern: String,
}

/// F-20.1: identidad global leída de `.gitconfig` (sin secretos de la clave, solo su id).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalIdentityDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_format: Option<SigningFormat>,
    #[serde(default)]
    pub sign_by_default: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesDto {
    pub profiles: Vec<IdentityProfileDto>,
    pub rules: Vec<ProfileRuleDto>,
    /// F-20.1: perfil que Arka considera activo para la identidad global.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile_id: Option<String>,
    /// Identidad actual de git global; `None` si no se pudo leer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global: Option<GlobalIdentityDto>,
    /// Perfil con el mismo email que la identidad global (destino de una sincronización).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_profile_id: Option<String>,
    /// `true` cuando la identidad global no coincide exactamente con el perfil activo.
    #[serde(default)]
    pub global_differs: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IdentityScope {
    Local,
    Global,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentIdentityDto {
    pub user_name: Option<String>,
    pub email: Option<String>,
    pub scope: IdentityScope,
    pub profile_id: Option<String>,
    pub suggested_profile_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdDto {
    pub id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListProfiles;
message!(ListProfiles, "identity.profiles", Query, ProfilesDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrentIdentity {
    pub repo: String,
}
message!(
    CurrentIdentity,
    "identity.current",
    Query,
    CurrentIdentityDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveProfile {
    pub profile: IdentityProfileDto,
}
message!(SaveProfile, "identity.saveProfile", Command, IdDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteProfile {
    pub id: String,
}
message!(DeleteProfile, "identity.deleteProfile", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveRule {
    pub rule: ProfileRuleDto,
}
message!(SaveRule, "identity.saveRule", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteRule {
    pub kind: RuleKind,
    pub pattern: String,
}
message!(DeleteRule, "identity.deleteRule", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyProfile {
    pub repo: String,
    pub profile_id: String,
}
message!(ApplyProfile, "identity.apply", Command, ());

/// F-20.3: perfil aplicado automáticamente a un repositorio.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppliedRuleDto {
    pub profile_id: String,
    pub label: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoApplyIdentity {
    pub repo: String,
}
message!(
    AutoApplyIdentity,
    "identity.autoApply",
    Command,
    Option<AppliedRuleDto>
);

/// F-20.6: importa `user.name`/`user.email` globales como primer perfil.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportGlobalIdentity;
message!(
    ImportGlobalIdentity,
    "identity.importGlobal",
    Command,
    Option<IdentityProfileDto>
);

/// F-20.1: escribe la identidad del perfil en `git config --global` y lo marca como activo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetGlobalProfile {
    pub profile_id: String,
}
// No devuelve nada (ADR-0014); la UI relee con `ListProfiles`.
message!(SetGlobalProfile, "identity.setGlobal", Command, ());

/// F-20.3: resultado de importar/actualizar un perfil desde la identidad global.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncGlobalResultDto {
    pub profile: IdentityProfileDto,
    pub created: bool,
    pub updated: bool,
    pub active_profile_id: String,
}

/// F-20.3: crea o actualiza (sin duplicar) un perfil con la identidad global actual.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncGlobalIdentity;
message!(
    SyncGlobalIdentity,
    "identity.syncGlobal",
    Command,
    SyncGlobalResultDto
);
