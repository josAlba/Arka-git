//! Dominio de `workspace`: URL de clonado y agregado de repositorios recientes (F-01).

pub mod clone_url;
pub mod project_groups;
pub mod recent_repositories;

pub use clone_url::CloneUrl;
pub use project_groups::{
    MAX_GROUP_NAME_CHARS, MAX_GROUPS, ProjectAssignment, ProjectGroup, ProjectGroups,
};
pub use recent_repositories::{MAX_RECENTS, RecentRepositories, RecentRepository};
