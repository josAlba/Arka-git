//! Dominio de `system`: unidades con espacio disponible.

pub mod volume;

pub use volume::{LOW_SPACE_THRESHOLD_BYTES, Volume};
