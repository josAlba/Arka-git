//! Tamaño, salud, fsck y mantenimiento del repositorio (F-17).

use crate::PrunableWorktreeDto;
use serde::{Deserialize, Serialize};

/// Tamaño del repositorio según `git count-objects -v` (F-17.1).
///
/// Los tamaños viajan en bytes (git los da en KiB) para que la UI no tenga que
/// conocer la unidad ni repetir la conversión.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSizeDto {
    pub loose_objects: u64,
    pub packed_objects: u64,
    pub packs: u32,
    pub loose_size_bytes: u64,
    pub pack_size_bytes: u64,
    pub prune_packable: u64,
    pub garbage_objects: u64,
    pub garbage_size_bytes: u64,
    pub total_bytes: u64,
    /// Ahorro frente a `VcRepoSize::baseline_bytes` (solo si se pidió).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_bytes: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_percent: Option<u32>,
}

/// Rama remota que ya no existe en el remoto pero sigue en `refs/remotes` (F-17.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StaleRemoteBranchDto {
    pub remote: String,
    /// Referencia local completa (`origin/feature/vieja`).
    pub full_name: String,
    /// Nombre corto de la rama (`feature/vieja`).
    pub branch: String,
}

/// Panel «Salud del repo» (F-17.2): almacén, ramas obsoletas y worktrees huérfanos.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoHealthDto {
    pub size: RepoSizeDto,
    #[serde(default)]
    pub remotes: Vec<String>,
    #[serde(default)]
    pub stale_remote_branches: Vec<StaleRemoteBranchDto>,
    #[serde(default)]
    pub orphan_worktrees: Vec<PrunableWorktreeDto>,
}

/// Muestra diaria del tamaño del repositorio para la gráfica «Evolución» (F-17.2).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSizeSampleDto {
    /// Día local de la muestra en ISO (`2026-12-08`).
    pub day: String,
    pub total_bytes: u64,
    #[serde(default)]
    pub loose_bytes: u64,
    #[serde(default)]
    pub pack_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FsckFindingKindDto {
    Dangling,
    Broken,
}

/// Objeto señalado por `git fsck` (F-17.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsckFindingDto {
    pub kind: FsckFindingKindDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_type: Option<String>,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Resultado legible de `git fsck` (F-17.3).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FsckReportDto {
    /// `false` solo cuando hay objetos rotos o errores; un dangling no invalida el repo.
    pub ok: bool,
    #[serde(default)]
    pub dangling: Vec<FsckFindingDto>,
    #[serde(default)]
    pub broken: Vec<FsckFindingDto>,
    #[serde(default)]
    pub warnings: Vec<String>,
    #[serde(default)]
    pub errors: Vec<String>,
}

/// Tarea de `git maintenance` con su frecuencia declarada (F-17.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceTaskDto {
    pub name: String,
    pub schedule: String,
}

/// Estado del mantenimiento programado del repositorio (F-17.4).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceStatusDto {
    /// La versión de git instalada soporta `git maintenance` (>= 2.30).
    pub supported: bool,
    /// El repositorio está registrado en el planificador del sistema.
    pub enabled: bool,
    #[serde(default)]
    pub tasks: Vec<MaintenanceTaskDto>,
}

/// F-17.1: tamaño actual del repositorio (`git count-objects -v`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcRepoSize {
    pub repo: String,
    /// Total previo en bytes: si se indica, el DTO incluye el ahorro logrado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline_bytes: Option<u64>,
}
message!(VcRepoSize, "vc.repoSize", Query, RepoSizeDto);

/// F-17.1: `git gc --prune=now` con progreso en streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizeRepository {
    pub repo: String,
    /// `--aggressive`: reempaqueta con ventanas mayores (más lento, más compacto).
    #[serde(default)]
    pub aggressive: bool,
}
message!(OptimizeRepository, "vc.optimizeRepository", Command, ());

/// F-17.2: panel «Salud del repo» (tamaño, remotos obsoletos y worktrees huérfanos).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcRepoHealth {
    pub repo: String,
}
message!(VcRepoHealth, "vc.repoHealth", Query, RepoHealthDto);

/// F-17.2: histórico de tamaño (una muestra por día) de los últimos `days` días, del más antiguo
/// al más reciente.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcRepoSizeHistory {
    pub repo: String,
    pub days: u32,
}
message!(
    VcRepoSizeHistory,
    "vc.repoSizeHistory",
    Query,
    Vec<RepoSizeSampleDto>
);

/// F-17.2: mide el tamaño actual y guarda la muestra de hoy (como máximo una por día).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordRepoSizeSample {
    pub repo: String,
}
message!(
    RecordRepoSizeSample,
    "vc.repoSizeSample.record",
    Command,
    ()
);

/// F-17.3: verificación de integridad con progreso en streaming.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcFsck {
    pub repo: String,
}
message!(VcFsck, "vc.fsck", Query, FsckReportDto);

/// F-17.4: estado del mantenimiento programado (`git maintenance`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VcMaintenanceStatus {
    pub repo: String,
}
message!(
    VcMaintenanceStatus,
    "vc.maintenanceStatus",
    Query,
    MaintenanceStatusDto
);

/// F-17.2: `git remote prune <remoto>` tras confirmar las ramas que se borrarán.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PruneRemote {
    pub repo: String,
    pub remote: String,
}
message!(PruneRemote, "vc.pruneRemote", Command, ());

/// F-17.2: ejecuta las tareas de `git maintenance run` una vez.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunMaintenance {
    pub repo: String,
}
message!(RunMaintenance, "vc.maintenanceRun", Command, ());

/// F-17.4: `git maintenance start` (registra el repo y programa tareas).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartMaintenance {
    pub repo: String,
}
message!(StartMaintenance, "vc.maintenanceStart", Command, ());

/// F-17.4: `git maintenance stop` (desregistra y detiene la programación).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StopMaintenance {
    pub repo: String,
}
message!(StopMaintenance, "vc.maintenanceStop", Command, ());

/// #329: borra un `index.lock` huérfano (p. ej. tras cancelar una operación) solo si no hay
/// ningún git vivo en el repositorio; si lo hay, falla con `git.lock-in-use`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearStaleLock {
    pub repo: String,
}
message!(ClearStaleLock, "vc.clearStaleLock", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn el_tamano_del_repo_usa_camel_case_y_omite_el_ahorro_sin_baseline() {
        let size = RepoSizeDto {
            loose_objects: 3,
            packed_objects: 40,
            packs: 2,
            loose_size_bytes: 4096,
            pack_size_bytes: 8192,
            prune_packable: 1,
            garbage_objects: 0,
            garbage_size_bytes: 0,
            total_bytes: 12288,
            saved_bytes: None,
            saved_percent: None,
        };
        assert_eq!(
            serde_json::to_string(&size).unwrap(),
            r#"{"looseObjects":3,"packedObjects":40,"packs":2,"looseSizeBytes":4096,"packSizeBytes":8192,"prunePackable":1,"garbageObjects":0,"garbageSizeBytes":0,"totalBytes":12288}"#
        );
        let q: VcRepoSize = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(q.baseline_bytes, None);
        let q: VcRepoSize = serde_json::from_str(r#"{"repo":"/r","baselineBytes":12288}"#).unwrap();
        assert_eq!(q.baseline_bytes, Some(12288));
    }

    #[test]
    fn f_17_2_historico_de_tamano_serializa_en_camel_case() {
        let sample = RepoSizeSampleDto {
            day: "2026-12-08".into(),
            total_bytes: 6_600_000,
            loose_bytes: 1_700_000,
            pack_bytes: 4_900_000,
        };
        let json = serde_json::to_string(&sample).unwrap();
        assert!(json.contains(r#""totalBytes":6600000"#), "{json}");
        assert!(json.contains(r#""looseBytes""#), "{json}");
        assert!(json.contains(r#""packBytes""#), "{json}");
        let q: VcRepoSizeHistory = serde_json::from_str(r#"{"repo":"/r","days":7}"#).unwrap();
        assert_eq!(q.days, 7);
        assert_eq!(VcRepoSizeHistory::TYPE, "vc.repoSizeHistory");
        assert_eq!(RecordRepoSizeSample::TYPE, "vc.repoSizeSample.record");
        assert_eq!(RecordRepoSizeSample::KIND, MessageKind::Command);
    }

    #[test]
    fn f_17_2_f_17_4_salud_fsck_y_mantenimiento_serializan_en_camel_case() {
        let health = RepoHealthDto {
            size: RepoSizeDto::default(),
            remotes: vec!["origin".into()],
            stale_remote_branches: vec![StaleRemoteBranchDto {
                remote: "origin".into(),
                full_name: "origin/vieja".into(),
                branch: "vieja".into(),
            }],
            orphan_worktrees: vec![PrunableWorktreeDto {
                path: "/repo-viejo".into(),
                reason: Some("gitdir no existe".into()),
            }],
        };
        let json = serde_json::to_string(&health).unwrap();
        assert!(json.contains(r#""staleRemoteBranches""#), "{json}");
        assert!(json.contains(r#""orphanWorktrees""#), "{json}");
        assert!(json.contains(r#""fullName":"origin/vieja""#), "{json}");

        let report: FsckReportDto = serde_json::from_str(
            r#"{"ok":false,"dangling":[],"broken":[{"kind":"broken","objectType":"blob","hash":"abc","message":"missing blob abc"}],"warnings":[],"errors":["fatal: corrupto"]}"#,
        )
        .unwrap();
        assert!(!report.ok);
        assert_eq!(report.broken[0].kind, FsckFindingKindDto::Broken);
        assert_eq!(report.broken[0].object_type.as_deref(), Some("blob"));

        let status = MaintenanceStatusDto {
            supported: true,
            enabled: true,
            tasks: vec![MaintenanceTaskDto {
                name: "gc".into(),
                schedule: "hourly".into(),
            }],
        };
        assert!(
            serde_json::to_string(&status)
                .unwrap()
                .contains(r#""tasks""#)
        );

        let prune: PruneRemote =
            serde_json::from_str(r#"{"repo":"/r","remote":"origin"}"#).unwrap();
        assert_eq!(prune.remote, "origin");
        let fsck: VcFsck = serde_json::from_str(r#"{"repo":"/r"}"#).unwrap();
        assert_eq!(fsck.repo, "/r");
        assert_eq!(
            serde_json::to_string(&RunMaintenance { repo: "/r".into() }).unwrap(),
            r#"{"repo":"/r"}"#
        );
    }
}
