//! Sonda de unidades y espacio libre con `sysinfo` (F-16.7).
//!
//! Es multiplataforma (Linux, macOS y Windows) y solo activa el feature `disk`. La consulta
//! degrada a una lista vacía si el sistema no expone unidades o si `sysinfo` falla: nunca debe
//! impedir el arranque ni la creación de worktrees.

use std::panic::{AssertUnwindSafe, catch_unwind};

use arka_core::shared::AppResult;
use arka_core::system::application::ports::VolumeProbe;
use arka_core::system::domain::Volume;
use async_trait::async_trait;

#[derive(Debug, Clone, Copy, Default)]
pub struct SystemVolumesProbe;

#[async_trait]
impl VolumeProbe for SystemVolumesProbe {
    async fn volumes(&self) -> AppResult<Vec<Volume>> {
        // `sysinfo` recorre el sistema de ficheros de forma bloqueante y puede tardar en unidades
        // de red; se aísla del runtime asíncrono.
        Ok(tokio::task::spawn_blocking(collect_volumes)
            .await
            .unwrap_or_default())
    }
}

fn collect_volumes() -> Vec<Volume> {
    catch_unwind(AssertUnwindSafe(read_volumes)).unwrap_or_default()
}

fn read_volumes() -> Vec<Volume> {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return Vec::new();
    };
    let mut volumes = Vec::new();
    for disk in &disks {
        let mount_point = disk.mount_point().to_string_lossy().trim().to_string();
        if mount_point.is_empty() {
            continue;
        }
        let raw_name = disk.name().to_string_lossy().trim().to_string();
        let name = if raw_name.is_empty() {
            mount_point.clone()
        } else {
            raw_name
        };
        volumes.push(Volume {
            name,
            mount_point,
            total_bytes: disk.total_space(),
            available_bytes: disk.available_space(),
        });
    }
    // Un mismo punto de montaje puede aparecer varias veces (bind mounts): nos quedamos con el
    // de mayor capacidad, que es el dato útil para decidir dónde crear worktrees.
    volumes.sort_by(|a, b| {
        a.mount_point
            .cmp(&b.mount_point)
            .then_with(|| b.total_bytes.cmp(&a.total_bytes))
    });
    volumes.dedup_by(|a, b| a.mount_point == b.mount_point);
    volumes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn f_16_7_las_unidades_expuestas_son_coherentes() {
        let volumes = SystemVolumesProbe.volumes().await.unwrap();
        for volume in volumes {
            assert!(!volume.mount_point.is_empty());
            assert!(!volume.name.is_empty());
            assert!(
                volume.available_bytes <= volume.total_bytes,
                "{}: disponible > total",
                volume.mount_point
            );
        }
    }
}
