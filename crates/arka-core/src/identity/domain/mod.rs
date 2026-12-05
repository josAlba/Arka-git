//! Dominio de `identity`: perfiles de autor y reglas automáticas (F-20).

pub mod identity_profiles;
pub mod matching;

pub use identity_profiles::{
    EmailAddress, IdentityProfile, IdentityProfiles, ProfilesSnapshot, stable_profile_color,
};
pub use matching::{expand_home, glob_match, normalize_remote};
