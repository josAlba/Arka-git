//! Configuración de git y herramientas externas (F-39).

use serde::{Deserialize, Serialize};

/// F-39.1: ámbito editable de la configuración de git.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitConfigScope {
    #[default]
    Global,
    Local,
}

/// F-39.1: entrada de `git config --list --show-origin`. Un valor sensible llega redactado.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigEntryDto {
    pub key: String,
    /// Valor tal cual o redactado si `sensitive`.
    #[serde(default)]
    pub value: String,
    /// Archivo de origen (`/home/ana/.gitconfig`).
    #[serde(default)]
    pub origin: String,
    pub scope: GitConfigScope,
    /// El valor se ha redactado: editarlo exige escribir uno nuevo.
    #[serde(default)]
    pub sensitive: bool,
    /// No se puede editar ni borrar desde Arka (`credential.helper`, claves con credenciales).
    #[serde(default)]
    pub read_only: bool,
    /// Es el valor que usa git (no lo anula otro ámbito ni una aparición posterior).
    #[serde(default)]
    pub effective: bool,
}

/// F-39.4: valor efectivo de una clave y el ámbito que lo aporta (`system`, `global`, `local`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigEffectiveDto {
    pub key: String,
    pub value: String,
    pub scope: String,
    #[serde(default)]
    pub sensitive: bool,
}

/// F-39.4: clave definida en global y en local con valores distintos (gana local).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigConflictDto {
    pub key: String,
    pub global_value: String,
    pub local_value: String,
}

/// F-39.1: configuración global y, si hay repositorio, local.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitConfigDto {
    pub global: Vec<GitConfigEntryDto>,
    #[serde(default)]
    pub local: Vec<GitConfigEntryDto>,
    /// Se ha leído la configuración local de un repositorio.
    #[serde(default)]
    pub has_local: bool,
    #[serde(default)]
    pub effective: Vec<GitConfigEffectiveDto>,
    #[serde(default)]
    pub conflicts: Vec<GitConfigConflictDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GitConfig {
    /// Repositorio para la pestaña local; `None` = solo global.
    #[serde(default)]
    pub repo: Option<String>,
}
message!(GitConfig, "gitConfig.list", Query, GitConfigDto);

/// F-39.2: `git config --global|--local <clave> <valor>`. El valor nunca aparece en `Debug`.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetGitConfig {
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub scope: GitConfigScope,
    pub key: String,
    #[serde(default)]
    pub value: String,
}
message!(SetGitConfig, "gitConfig.set", Command, ());

impl std::fmt::Debug for SetGitConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetGitConfig")
            .field("repo", &self.repo)
            .field("scope", &self.scope)
            .field("key", &self.key)
            .field("value", &"***")
            .finish()
    }
}

/// F-39.2: `git config --global|--local --unset-all <clave>` (tras confirmación en la UI).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsetGitConfig {
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub scope: GitConfigScope,
    pub key: String,
}
message!(UnsetGitConfig, "gitConfig.unset", Command, ());

/// F-39.5: herramienta de `git difftool|mergetool --tool-help`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalToolDto {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Instalada (git la puede lanzar).
    #[serde(default)]
    pub available: bool,
    /// Definida por el usuario con `difftool.<nombre>.cmd` / `mergetool.<nombre>.cmd`.
    #[serde(default)]
    pub user_defined: bool,
}

/// F-39.5: herramientas detectadas y las preferidas (`diff.tool` / `merge.tool` efectivos).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalToolsDto {
    pub diff_tools: Vec<ExternalToolDto>,
    pub merge_tools: Vec<ExternalToolDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge_tool: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExternalTools {
    #[serde(default)]
    pub repo: Option<String>,
}
message!(
    ExternalTools,
    "gitConfig.externalTools",
    Query,
    ExternalToolsDto
);

/// F-39.6: abre el diff de un archivo en la herramienta externa (`git difftool`, proceso aparte).
/// Sin `commit`: cambios del árbol de trabajo (`staged` = preparados). Con `commit`: ese commit
/// contra `parent` (o su primer padre).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenDiffTool {
    pub repo: String,
    pub path: String,
    #[serde(default)]
    pub staged: bool,
    #[serde(default)]
    pub commit: Option<String>,
    #[serde(default)]
    pub parent: Option<String>,
}
message!(OpenDiffTool, "gitConfig.openDiffTool", Command, ());

/// F-39.6: abre un archivo en conflicto en la herramienta externa (`git mergetool`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenMergeTool {
    pub repo: String,
    pub path: String,
}
message!(OpenMergeTool, "gitConfig.openMergeTool", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_39_set_git_config_nunca_muestra_el_valor_en_debug() {
        let msg: SetGitConfig = serde_json::from_str(
            r#"{"scope":"local","repo":"/r","key":"github.token","value":"ghp_secreto"}"#,
        )
        .unwrap();
        assert_eq!(msg.scope, GitConfigScope::Local);
        let debug = format!("{msg:?}");
        assert!(!debug.contains("ghp_secreto"));
        assert!(debug.contains("github.token"));
        assert_eq!(SetGitConfig::KIND, MessageKind::Command);
        assert_eq!(GitConfig::KIND, MessageKind::Query);
    }

    #[test]
    fn f_39_configuracion_serializa_en_camel_case() {
        let entry = GitConfigEntryDto {
            key: "pull.rebase".into(),
            value: "true".into(),
            origin: "/home/ana/.gitconfig".into(),
            scope: GitConfigScope::Global,
            read_only: true,
            ..GitConfigEntryDto::default()
        };
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["scope"], "global");
        assert_eq!(json["readOnly"], true);
        let q: GitConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(q.repo, None);
        let open: OpenDiffTool =
            serde_json::from_str(r#"{"repo":"/r","path":"a.rs","staged":true}"#).unwrap();
        assert!(open.staged);
        assert_eq!(open.commit, None);
        let tools = ExternalToolsDto::default();
        assert!(
            serde_json::to_value(tools)
                .unwrap()
                .get("diffTool")
                .is_none()
        );
    }
}
