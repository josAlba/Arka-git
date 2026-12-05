//! Puertos de `system` (los implementa `arka-infra`).

use async_trait::async_trait;

use crate::shared::AppResult;
use crate::system::domain::Volume;

#[async_trait]
pub trait VolumeProbe: Send + Sync {
    /// Unidades y puntos de montaje visibles. Una lista vacía es válida (sistemas sin unidades).
    async fn volumes(&self) -> AppResult<Vec<Volume>>;
}
