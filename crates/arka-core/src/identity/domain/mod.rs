//! Dominio de `identity`: perfiles de autor y reglas automáticas (F-20).

pub mod identity_profiles;
pub mod matching;

pub use identity_profiles::{EmailAddress, IdentityProfile, IdentityProfiles, ProfilesSnapshot};
pub use matching::{glob_match, normalize_remote};
