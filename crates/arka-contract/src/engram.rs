//! Memoria de agentes: Engram (F-44).

use serde::{Deserialize, Serialize};

/// F-44.1: estado de Engram en esta máquina y proyecto que resuelve para el repositorio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramStatusDto {
    /// El binario `engram` está instalado.
    pub installed: bool,
    /// El servicio HTTP local responde.
    pub running: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Base del servicio HTTP (`http://127.0.0.1:7437`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    /// Proyecto de Engram para el repositorio pedido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

/// F-44.1: estado de Engram para un repositorio (opcional).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramStatus {
    #[serde(default)]
    pub repo: Option<String>,
}
message!(EngramStatus, "engram.status", Query, EngramStatusDto);

/// F-44.1: una observación de Engram.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramObservationDto {
    pub id: i64,
    /// `decision`, `bugfix`, `discovery`, `session_summary`…
    pub kind: String,
    pub title: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic_key: Option<String>,
    pub revision_count: u32,
    /// `AAAA-MM-DD HH:MM:SS` tal como lo da Engram.
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
}

/// F-44.1: observaciones recientes o que coinciden con `query`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngramObservations {
    /// Repositorio cuyo proyecto se consulta (ignorado con `all_projects`).
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub all_projects: bool,
    /// Búsqueda de texto; vacía = las más recientes.
    #[serde(default)]
    pub query: Option<String>,
    /// 0 = valor por defecto.
    #[serde(default)]
    pub limit: u32,
}
message!(
    EngramObservations,
    "engram.observations",
    Query,
    Vec<EngramObservationDto>
);

/// F-44.1: arranca el servicio local de Engram (`engram run -d`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EngramStart;
message!(EngramStart, "engram.start", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_44_observaciones_de_engram_con_valores_por_defecto() {
        let query: EngramObservations = serde_json::from_str("{}").unwrap();
        assert!(!query.all_projects);
        assert_eq!(query.limit, 0);
        let query: EngramObservations =
            serde_json::from_str(r#"{"repo":"/r","allProjects":true,"query":"x","limit":5}"#)
                .unwrap();
        assert!(query.all_projects);
        assert_eq!(query.repo.as_deref(), Some("/r"));
        let dto = EngramObservationDto {
            id: 7,
            kind: "decision".into(),
            topic_key: Some("a/b".into()),
            revision_count: 2,
            ..Default::default()
        };
        let json = serde_json::to_string(&dto).unwrap();
        assert!(json.contains(r#""topicKey":"a/b""#));
        assert!(json.contains(r#""revisionCount":2"#));
        assert_eq!(EngramStart::KIND, MessageKind::Command);
    }
}
