//! Worktrees (F-16).

use crate::FileChangeDto;
use serde::{Deserialize, Serialize};

/// Un worktree tal y como lo devuelve `git worktree list --porcelain`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeDto {
    pub path: String,
    pub head: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub is_main: bool,
    pub is_locked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock_reason: Option<String>,
    pub is_prunable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prunable_reason: Option<String>,
    pub is_detached: bool,
    /// Archivos con cambios sin commit en ese worktree (indicador ● de F-16.1).
    pub dirty_count: u32,
    /// No se pudo leer `git status` (F-16.3/F-16.8): `dirty_count` no es fiable y el
    /// borrado exige forzar.
    #[serde(default)]
    pub status_unknown: bool,
    /// La carpeta no existe (p. ej. unidad desmontada, F-16.7): no se borra, se ofrece «Limpiar».
    #[serde(default)]
    pub is_offline: bool,
    /// Índice `0..8` de la paleta estable de worktrees (F-16.6).
    pub color: u8,
    /// `false` si el color se ha resuelto como default y aún no está guardado.
    pub color_persisted: bool,
}

/// Chip de color de un worktree en el grafo (el commit HEAD de cada worktree, F-16.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeChipDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub is_main: bool,
    /// Índice `0..8` de la paleta estable de worktrees.
    pub color: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorktreePathStateDto {
    Missing,
    Empty,
    Occupied,
}

/// Validación en vivo del wizard de creación (F-16.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeCreateValidationDto {
    pub valid: bool,
    pub branch_valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_error: Option<String>,
    pub path_valid: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_error: Option<String>,
    /// Ruta del worktree que ya tiene extraída la rama, para «Ir a ese worktree».
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_in_use_path: Option<String>,
    pub suggested_path: String,
}

/// Datos que el wizard de borrado muestra antes de confirmar (F-16.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeDeletePreviewDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub dirty_files: Vec<FileChangeDto>,
    /// No se pudo leer `git status`: `dirty_files` puede estar incompleto y hay que forzar.
    #[serde(default)]
    pub status_unknown: bool,
    /// La rama está mergeada en el HEAD del worktree principal.
    pub branch_merged: bool,
    pub is_locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrunableWorktreeDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcWorktrees {
    pub repo: String,
}
message!(VcWorktrees, "vc.worktrees", Query, Vec<WorktreeDto>);

/// Carpeta base efectiva de los worktrees de un repositorio (F-16.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeLocationDto {
    /// Base configurada en Ajustes para todos los repositorios.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_base: Option<String>,
    /// Override guardado solo para este repositorio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_base: Option<String>,
    /// Base que se usa para sugerir la carpeta.
    pub effective_base: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcWorktreeLocation {
    pub repo: String,
}
message!(
    VcWorktreeLocation,
    "vc.worktree.location",
    Query,
    WorktreeLocationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcWorktreeSuggestedPath {
    pub repo: String,
    pub branch: String,
    /// F-16.7: base elegida en el wizard; si falta, se resuelve la efectiva.
    #[serde(default)]
    pub base: Option<String>,
}
message!(
    VcWorktreeSuggestedPath,
    "vc.worktree.suggestPath",
    Query,
    String
);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcValidateWorktreeCreate {
    pub repo: String,
    pub branch: String,
    #[serde(default)]
    pub from: Option<String>,
    pub path: String,
    pub create_branch: bool,
    /// F-16.7: base elegida en el wizard; si falta, se resuelve la efectiva.
    #[serde(default)]
    pub base: Option<String>,
}
message!(
    VcValidateWorktreeCreate,
    "vc.worktree.validateCreate",
    Query,
    WorktreeCreateValidationDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcWorktreeDeletePreview {
    pub repo: String,
    pub path: String,
}
message!(
    VcWorktreeDeletePreview,
    "vc.worktree.deletePreview",
    Query,
    WorktreeDeletePreviewDto
);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcWorktreePrunePreview {
    pub repo: String,
}
message!(
    VcWorktreePrunePreview,
    "vc.worktree.prunePreview",
    Query,
    Vec<PrunableWorktreeDto>
);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateWorktree {
    pub repo: String,
    pub branch: String,
    #[serde(default)]
    pub from: Option<String>,
    pub path: String,
    pub create_branch: bool,
}
message!(CreateWorktree, "vc.worktree.create", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveWorktree {
    pub repo: String,
    pub path: String,
    pub force: bool,
    pub delete_branch: bool,
}
message!(RemoveWorktree, "vc.worktree.remove", Command, ());

/// F-16.8: elimina de una vez los worktrees secundarios confirmados (nunca el principal ni
/// el worktree `repo` desde el que se invoca). `paths` son las rutas que se mostraron en el resumen:
/// solo se borran esas y únicamente si siguen existiendo. Los bloqueados, los desconectados, los
/// que no dejan leer su estado y, sin `force`, los que tienen cambios sin commit se omiten;
/// las ramas se conservan. Emite una línea por worktree para el registro de la UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoveAllWorktrees {
    pub repo: String,
    pub paths: Vec<String>,
    pub force: bool,
}
message!(RemoveAllWorktrees, "vc.worktree.removeAll", Command, ());

/// Fases que `RemoveWorktree` emite por streaming (F-16.3), para que la UI diga qué está haciendo:
/// borrar una carpeta con `vendor/` o `node_modules/` puede tardar minutos.
pub mod remove_worktree_phase {
    pub const CHECK: &str = "phase:check";
    pub const STATUS: &str = "phase:status";
    pub const MERGED: &str = "phase:merged";
    pub const REMOVE: &str = "phase:remove";
    pub const BRANCH: &str = "phase:branch";
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockWorktree {
    pub repo: String,
    pub path: String,
    #[serde(default)]
    pub reason: Option<String>,
}
message!(LockWorktree, "vc.worktree.lock", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnlockWorktree {
    pub repo: String,
    pub path: String,
}
message!(UnlockWorktree, "vc.worktree.unlock", Command, ());

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneWorktrees {
    pub repo: String,
}
message!(PruneWorktrees, "vc.worktree.prune", Command, ());

/// F-16.7: guarda (o quita) la carpeta base solo para un repositorio.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetWorktreeRepoBase {
    pub repo: String,
    /// `None` o vacío elimina el override y vuelve a la base global.
    #[serde(default)]
    pub base_dir: Option<String>,
}
message!(SetWorktreeRepoBase, "vc.worktree.setRepoBase", Command, ());

/// F-16.6: el usuario elige un color de la paleta para un worktree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetWorktreeColor {
    pub repo: String,
    pub path: String,
    /// Índice de la paleta; el dominio lo normaliza de forma segura.
    pub color: u8,
}
message!(SetWorktreeColor, "vc.worktree.setColor", Command, ());

/// F-16.6: persiste el primer color libre de los worktrees que aún no tienen uno.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnsureWorktreeColors {
    pub repo: String,
}
message!(
    EnsureWorktreeColors,
    "vc.worktree.ensureColors",
    Command,
    ()
);

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn los_worktrees_serializan_en_camel_case() {
        let wt = WorktreeDto {
            path: "/r/wt".into(),
            head: "abc".into(),
            branch: Some("feature/x".into()),
            is_main: false,
            is_locked: true,
            lock_reason: Some("en uso".into()),
            is_prunable: false,
            prunable_reason: None,
            is_detached: false,
            dirty_count: 2,
            status_unknown: false,
            is_offline: true,
            color: 3,
            color_persisted: true,
        };
        let json = serde_json::to_string(&wt).unwrap();
        assert!(json.contains(r#""isMain":false"#), "{json}");
        assert!(json.contains(r#""lockReason":"en uso""#), "{json}");
        assert!(json.contains(r#""dirtyCount":2"#), "{json}");
        assert!(json.contains(r#""isOffline":true"#), "{json}");
        assert!(json.contains(r#""color":3"#), "{json}");
        assert!(json.contains(r#""colorPersisted":true"#), "{json}");
        let volume = VolumeDto {
            name: "Externo".into(),
            mount_point: "/Volumes/Externo".into(),
            total_bytes: 2_000_000_000_000,
            available_bytes: 4_000_000_000,
            is_low_space: true,
        };
        let volume_json = serde_json::to_string(&volume).unwrap();
        assert!(volume_json.contains(r#""mountPoint":"/Volumes/Externo""#));
        assert!(volume_json.contains(r#""availableBytes":4000000000"#));
        let location: WorktreeLocationDto =
            serde_json::from_str(r#"{"repoBase":"/Volumes/X","effectiveBase":"/Volumes/X"}"#)
                .unwrap();
        assert_eq!(location.global_base, None);
        assert_eq!(location.repo_base.as_deref(), Some("/Volumes/X"));
        let set: SetWorktreeRepoBase =
            serde_json::from_str(r#"{"repo":"/r","baseDir":"/Volumes/X"}"#).unwrap();
        assert_eq!(set.base_dir.as_deref(), Some("/Volumes/X"));
        let v: VcValidateWorktreeCreate =
            serde_json::from_str(r#"{"repo":"/r","branch":"x","path":"/p","createBranch":true}"#)
                .unwrap();
        assert!(v.create_branch && v.from.is_none());
        assert_eq!(
            serde_json::to_string(&WorktreePathStateDto::Occupied).unwrap(),
            r#""occupied""#
        );
        let set: SetWorktreeColor =
            serde_json::from_str(r#"{"repo":"/r","path":"/r/wt","color":9}"#).unwrap();
        assert_eq!(set.color, 9);
        let ensure: EnsureWorktreeColors = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(ensure.repo, "/r");
    }
}
