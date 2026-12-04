//! Dobles de prueba para la sonda de unidades.

use async_trait::async_trait;

use crate::shared::AppResult;
use crate::system::application::ports::VolumeProbe;
use crate::system::domain::Volume;

#[derive(Default)]
pub struct FakeVolumes {
    pub volumes: Vec<Volume>,
}

impl FakeVolumes {
    pub fn new(volumes: Vec<Volume>) -> Self {
        Self { volumes }
    }
}

#[async_trait]
impl VolumeProbe for FakeVolumes {
    async fn volumes(&self) -> AppResult<Vec<Volume>> {
        Ok(self.volumes.clone())
    }
}
