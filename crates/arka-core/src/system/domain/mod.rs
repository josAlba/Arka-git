//! Dominio de `system`: unidades con espacio disponible y software de terceros.

pub mod third_party;
pub mod volume;

pub use third_party::{InstallMethod, Os, ToolSpec};
pub use volume::{LOW_SPACE_THRESHOLD_BYTES, Volume};
