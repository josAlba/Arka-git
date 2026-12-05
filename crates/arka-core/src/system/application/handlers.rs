//! Consulta de unidades disponibles con su espacio libre (F-16.7).

use std::sync::Arc;

use arka_contract::{SystemVolumes, VolumeDto};
use async_trait::async_trait;

use crate::shared::{AppResult, Ctx, Handler};
use crate::system::application::ports::VolumeProbe;

/// `system.volumes`: una query que no muta nada y degrada a lista vacía si el sistema no expone
/// unidades (el adaptador se encarga de no provocar pánicos).
pub struct VolumesQueryHandler {
    probe: Arc<dyn VolumeProbe>,
}

impl VolumesQueryHandler {
    pub fn new(probe: Arc<dyn VolumeProbe>) -> Self {
        Self { probe }
    }
}

#[async_trait]
impl Handler<SystemVolumes> for VolumesQueryHandler {
    async fn handle(&self, _p: SystemVolumes, _ctx: &Ctx) -> AppResult<Vec<VolumeDto>> {
        let mut volumes: Vec<VolumeDto> = self
            .probe
            .volumes()
            .await?
            .into_iter()
            .map(|volume| {
                let is_low_space = volume.is_low_space();
                VolumeDto {
                    name: volume.name,
                    mount_point: volume.mount_point,
                    total_bytes: volume.total_bytes,
                    available_bytes: volume.available_bytes,
                    is_low_space,
                }
            })
            .collect();
        volumes.sort_by(|a, b| a.mount_point.cmp(&b.mount_point));
        Ok(volumes)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arka_contract::SystemVolumes;

    use super::*;
    use crate::shared::testing::run;
    use crate::system::application::fakes::FakeVolumes;

    #[test]
    fn f_16_7_devuelve_unidades_ordenadas_con_su_espacio_y_aviso() {
        let probe = Arc::new(FakeVolumes::new(vec![
            crate::system::domain::Volume {
                name: "Externo".into(),
                mount_point: "/Volumes/Z".into(),
                total_bytes: 2_000_000_000_000,
                available_bytes: 1_000_000_000,
            },
            crate::system::domain::Volume {
                name: "Sistema".into(),
                mount_point: "/".into(),
                total_bytes: 500_000_000_000,
                available_bytes: 100_000_000_000,
            },
        ]));
        let list = run(&VolumesQueryHandler::new(probe), SystemVolumes).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].mount_point, "/");
        assert!(!list[0].is_low_space);
        assert_eq!(list[1].mount_point, "/Volumes/Z");
        assert_eq!(list[1].available_bytes, 1_000_000_000);
        assert!(list[1].is_low_space);
    }

    #[test]
    fn f_16_7_una_lista_vacia_es_valida() {
        let list = run(
            &VolumesQueryHandler::new(Arc::new(FakeVolumes::default())),
            SystemVolumes,
        )
        .unwrap();
        assert!(list.is_empty());
    }
}
