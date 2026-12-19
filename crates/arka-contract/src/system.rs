//! Sistema: entorno, volúmenes y software de terceros (F-43).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentDto {
    pub git_version: Option<String>,
    pub gh_version: Option<String>,
    pub platform: String,
    pub app_version: String,
    pub home_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemEnvironment;
message!(
    SystemEnvironment,
    "system.environment",
    Query,
    EnvironmentDto
);

/// Unidad o punto de montaje con espacio disponible (F-16.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeDto {
    /// Nombre legible de la unidad (p. ej. «Macintosh HD», «C:» o el dispositivo).
    pub name: String,
    /// Punto de montaje normalizado por el sistema.
    pub mount_point: String,
    pub total_bytes: u64,
    pub available_bytes: u64,
    /// `available_bytes` por debajo del umbral de poco espacio (5 GB).
    pub is_low_space: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SystemVolumes;
message!(SystemVolumes, "system.volumes", Query, Vec<VolumeDto>);

/// Herramientas externas de las que depende Arka.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThirdPartyToolId {
    Git,
    Gh,
    Engram,
}

/// Una forma de instalar una herramienta en el sistema actual.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallMethodDto {
    /// Id estable dentro de la herramienta (`brew`, `go`, `winget`…).
    pub id: String,
    /// Nombre legible («Homebrew»).
    pub label: String,
    /// Comando copiable tal cual (solo para mostrar).
    pub command: String,
    /// El instalador está disponible y no necesita privilegios: Arka puede ejecutarlo.
    pub automatic: bool,
}

/// Estado de una herramienta externa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThirdPartyToolDto {
    pub id: ThirdPartyToolId,
    pub name: String,
    /// Para qué la usa Arka.
    pub purpose: String,
    pub required: bool,
    pub installed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Documentación oficial de instalación.
    pub docs_url: String,
    #[serde(default)]
    pub install_methods: Vec<InstallMethodDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThirdPartyTools;
message!(
    ThirdPartyTools,
    "system.thirdPartyTools",
    Query,
    Vec<ThirdPartyToolDto>
);

/// Ejecuta un método de instalación automático. Si falla, el error lleva la salida del instalador.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallThirdPartyTool {
    pub tool: ThirdPartyToolId,
    pub method: String,
}
message!(
    InstallThirdPartyTool,
    "system.installThirdPartyTool",
    Command,
    ()
);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_43_herramientas_de_terceros_en_camel_case() {
        let dto = ThirdPartyToolDto {
            id: ThirdPartyToolId::Engram,
            name: "Engram".into(),
            purpose: "Memoria".into(),
            required: false,
            installed: false,
            version: None,
            path: None,
            docs_url: "https://example.com".into(),
            install_methods: vec![InstallMethodDto {
                id: "brew".into(),
                label: "Homebrew".into(),
                command: "brew install x".into(),
                automatic: true,
            }],
        };
        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains(r#""id":"engram""#));
        assert!(json.contains(r#""docsUrl":"https://example.com""#));
        assert!(json.contains(r#""installMethods":[{"#));
        assert!(!json.contains("version"));
        let install: InstallThirdPartyTool =
            serde_json::from_str(r#"{"tool":"gh","method":"brew"}"#).unwrap();
        assert_eq!(install.tool, ThirdPartyToolId::Gh);
        assert_eq!(InstallThirdPartyTool::KIND, MessageKind::Command);
        assert_eq!(ThirdPartyTools::KIND, MessageKind::Query);
    }
}
