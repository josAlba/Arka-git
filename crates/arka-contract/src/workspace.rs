//! Workspace: recientes, apertura, clonado, grupos y escaneo (F-01, F-19).

use crate::PartialCloneFilterDto;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentRepositoryDto {
    pub path: String,
    pub name: String,
    pub last_opened_at: String,
    pub favorite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastCommitDto {
    pub summary: String,
    pub date: String,
    pub author: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSnapshotDto {
    pub path: String,
    pub name: String,
    pub exists: bool,
    pub branch: Option<String>,
    pub dirty_count: u32,
    pub ahead: u32,
    pub behind: u32,
    pub upstream: Option<String>,
    pub last_commit: Option<LastCommitDto>,
    /// 84 días, del más antiguo al más reciente.
    pub recent_activity: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectDto {
    pub is_repository: bool,
    pub root: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LicenseKind {
    #[serde(rename = "MIT")]
    Mit,
    #[serde(rename = "Apache-2.0")]
    Apache2,
    #[serde(rename = "GPL-3.0")]
    Gpl3,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UrlValidationDto {
    pub valid: bool,
    pub error: Option<String>,
    pub suggested_name: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceRecents;
message!(
    WorkspaceRecents,
    "workspace.recents",
    Query,
    Vec<RecentRepositoryDto>
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSnapshot {
    pub path: String,
}
message!(
    WorkspaceSnapshot,
    "workspace.snapshot",
    Query,
    ProjectSnapshotDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceInspect {
    pub path: String,
}
message!(WorkspaceInspect, "workspace.inspect", Query, InspectDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidateCloneUrl {
    pub url: String,
}
message!(
    ValidateCloneUrl,
    "workspace.validateCloneUrl",
    Query,
    UrlValidationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenRepository {
    pub path: String,
}
message!(
    OpenRepository,
    "workspace.open",
    Command,
    RecentRepositoryDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitRepository {
    pub parent_dir: String,
    pub name: String,
    pub initial_branch: String,
    pub gitignore_template: Option<String>,
    pub license: Option<LicenseKind>,
    pub with_readme: bool,
    #[serde(default)]
    pub author_name: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathDto {
    pub path: String,
}
message!(InitRepository, "workspace.init", Command, PathDto);

/// Streaming: emite líneas de progreso de git.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneRepository {
    pub url: String,
    pub parent_dir: String,
    pub directory_name: String,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub depth: Option<u32>,
    /// F-40.1: clonado parcial (`--filter=blob:none` / `tree:0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<PartialCloneFilterDto>,
    /// F-40.1: sparse checkout en cono con estas carpetas (`--sparse` + `sparse-checkout set`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sparse: Option<Vec<String>>,
    /// F-26.15: «Descargar objetos LFS» desactivado ⇒ `GIT_LFS_SKIP_SMUDGE=1` (solo punteros).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip_lfs: bool,
}
message!(CloneRepository, "workspace.clone", Command, PathDto);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToggleFavorite {
    pub path: String,
}
message!(ToggleFavorite, "workspace.toggleFavorite", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveRecent {
    pub path: String,
}
message!(RemoveRecent, "workspace.remove", Command, ());

// ── F-19.2: grupos de proyectos ──

/// Grupo editable de la pantalla de Proyectos («Trabajo», «Personal», «OSS»…).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGroupDto {
    pub id: String,
    pub name: String,
}

/// Asignación de un repositorio (por ruta) a un grupo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectAssignmentDto {
    pub path: String,
    pub group_id: String,
}

/// Grupos y asignaciones persistidos en `workspace-groups.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGroupsDto {
    pub groups: Vec<ProjectGroupDto>,
    /// Un repositorio pertenece a 0..1 grupo: claves únicas por ruta.
    pub assignments: Vec<ProjectAssignmentDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceGroups;
message!(WorkspaceGroups, "workspace.groups", Query, ProjectGroupsDto);

/// Crea (sin `id`) o renombra (con `id`) un grupo.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveProjectGroup {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
}
// Devuelve el id del grupo (ADR-0014); la UI relee con `WorkspaceGroups`.
message!(SaveProjectGroup, "workspace.saveGroup", Command, String);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteProjectGroup {
    pub id: String,
}
message!(DeleteProjectGroup, "workspace.deleteGroup", Command, ());

/// Asigna (`group_id = Some`) o quita de su grupo (`None`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignProjectGroup {
    pub path: String,
    #[serde(default)]
    pub group_id: Option<String>,
}
message!(AssignProjectGroup, "workspace.assignGroup", Command, ());

// ── F-19.6: escanear carpeta en busca de repositorios ──

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedRepositoryDto {
    pub path: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanFolderResultDto {
    pub root: String,
    /// Profundidad efectiva usada en el recorrido (1–6).
    pub depth: u8,
    /// Ordenados por ruta; nunca incluye `.git`, carpetas ocultas ni enlaces simbólicos.
    pub repositories: Vec<ScannedRepositoryDto>,
    /// Se alcanzó el límite de seguridad y puede haber más repositorios.
    pub truncated: bool,
}

/// F-19.6: repositorios git encontrados bajo `path` hasta `depth` niveles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanWorkspaceFolder {
    pub path: String,
    pub depth: u8,
}
message!(
    ScanWorkspaceFolder,
    "workspace.scanFolder",
    Query,
    ScanFolderResultDto
);

/// F-19.6: registra en recientes los repositorios seleccionados del escaneo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddWorkspaceRepositories {
    pub paths: Vec<String>,
}
message!(
    AddWorkspaceRepositories,
    "workspace.addRepositories",
    Command,
    ()
);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn los_campos_usan_camel_case_como_el_contrato_original() {
        let dto = UrlValidationDto {
            valid: true,
            error: None,
            suggested_name: Some("repo".into()),
        };
        assert_eq!(
            serde_json::to_string(&dto).unwrap(),
            r#"{"valid":true,"error":null,"suggestedName":"repo"}"#
        );
        let c: Checkout = serde_json::from_str(r#"{"repo":"/r","ref":"main"}"#).unwrap();
        assert_eq!(c.reference, "main");
    }

    #[test]
    fn f_19_2_los_grupos_y_asignaciones_serializan_en_camel_case() {
        let groups = ProjectGroupsDto {
            groups: vec![ProjectGroupDto {
                id: "g1".into(),
                name: "Trabajo".into(),
            }],
            assignments: vec![ProjectAssignmentDto {
                path: "/repos/app".into(),
                group_id: "g1".into(),
            }],
        };
        assert_eq!(
            serde_json::to_string(&groups).unwrap(),
            r#"{"groups":[{"id":"g1","name":"Trabajo"}],"assignments":[{"path":"/repos/app","groupId":"g1"}]}"#
        );
        let save: SaveProjectGroup = serde_json::from_str(r#"{"name":"OSS"}"#).unwrap();
        assert_eq!(save.id, None);
        let save: SaveProjectGroup =
            serde_json::from_str(r#"{"id":"g1","name":"Trabajo"}"#).unwrap();
        assert_eq!(save.id.as_deref(), Some("g1"));
        let unassign: AssignProjectGroup =
            serde_json::from_str(r#"{"path":"/repos/app","groupId":null}"#).unwrap();
        assert_eq!(unassign.group_id, None);
    }

    #[test]
    fn f_19_6_el_resultado_del_escaneo_usa_camel_case() {
        let result = ScanFolderResultDto {
            root: "/repos".into(),
            depth: 3,
            repositories: vec![ScannedRepositoryDto {
                path: "/repos/app".into(),
                name: "app".into(),
            }],
            truncated: false,
        };
        assert_eq!(
            serde_json::to_string(&result).unwrap(),
            r#"{"root":"/repos","depth":3,"repositories":[{"path":"/repos/app","name":"app"}],"truncated":false}"#
        );
        let scan: ScanWorkspaceFolder =
            serde_json::from_str(r#"{"path":"/repos","depth":2}"#).unwrap();
        assert_eq!((scan.path.as_str(), scan.depth), ("/repos", 2));
        let add: AddWorkspaceRepositories =
            serde_json::from_str(r#"{"paths":["/repos/a","/repos/b"]}"#).unwrap();
        assert_eq!(add.paths.len(), 2);
    }
}
