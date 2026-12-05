//! Grupos de proyectos y asignación repo → grupo (F-19.2).
//!
//! Dominio puro: no conoce el disco ni el contrato. Un repositorio pertenece como máximo a un
//! grupo; los grupos se guardan en su propio documento (`workspace-groups.json`).

use serde::{Deserialize, Serialize};

use crate::shared::{AppResult, fail};

/// Longitud máxima del nombre de un grupo (caracteres, no bytes).
pub const MAX_GROUP_NAME_CHARS: usize = 40;
/// Cota razonable para mantener la barra lateral usable.
pub const MAX_GROUPS: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGroup {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectAssignment {
    pub path: String,
    pub group_id: String,
}

/// Grupos + asignaciones (por ruta de repositorio), tal y como se persisten.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectGroups {
    #[serde(default)]
    groups: Vec<ProjectGroup>,
    #[serde(default)]
    assignments: Vec<ProjectAssignment>,
}

impl ProjectGroups {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Reconstruye desde lo guardado y sanea datos incoherentes (grupos borrados, rutas repetidas).
    pub fn from_snapshot(groups: Vec<ProjectGroup>, assignments: Vec<ProjectAssignment>) -> Self {
        let mut clean_groups = Vec::new();
        for group in groups {
            let id = group.id.trim();
            if id.is_empty() || clean_groups.iter().any(|g: &ProjectGroup| g.id == id) {
                continue;
            }
            if clean_groups.len() >= MAX_GROUPS {
                break;
            }
            clean_groups.push(ProjectGroup {
                id: id.to_string(),
                name: group.name.trim().to_string(),
            });
        }
        let mut clean_assignments: Vec<ProjectAssignment> = Vec::new();
        for assignment in assignments {
            let path = assignment.path.trim();
            if path.is_empty() || !clean_groups.iter().any(|g| g.id == assignment.group_id) {
                continue;
            }
            match clean_assignments.iter_mut().find(|a| a.path == path) {
                Some(existing) => existing.group_id = assignment.group_id,
                None => clean_assignments.push(ProjectAssignment {
                    path: path.to_string(),
                    group_id: assignment.group_id,
                }),
            }
        }
        Self {
            groups: clean_groups,
            assignments: clean_assignments,
        }
    }

    pub fn groups(&self) -> &[ProjectGroup] {
        &self.groups
    }

    pub fn assignments(&self) -> &[ProjectAssignment] {
        &self.assignments
    }

    /// Crea un grupo con un id ya generado por el puerto de aplicación.
    pub fn add(&self, id: &str, name: &str) -> AppResult<Self> {
        let id = id.trim();
        if id.is_empty() {
            return invalid_group();
        }
        if self.groups.len() >= MAX_GROUPS {
            return fail(
                "workspace.too-many-groups",
                format!("Puedes crear como máximo {MAX_GROUPS} grupos"),
            );
        }
        if self.groups.iter().any(|g| g.id == id) {
            return fail("workspace.duplicate-group-id", "Ese grupo ya existe");
        }
        let name = valid_name(name)?;
        if self.has_name(&name) {
            return duplicate_name(&name);
        }
        let mut next = self.clone();
        next.groups.push(ProjectGroup {
            id: id.to_string(),
            name,
        });
        Ok(next)
    }

    pub fn rename(&self, id: &str, name: &str) -> AppResult<Self> {
        let Some(current) = self.groups.iter().find(|g| g.id == id) else {
            return unknown_group();
        };
        let name = valid_name(name)?;
        if same_name(&current.name, &name) {
            return Ok(self.clone());
        }
        if self
            .groups
            .iter()
            .any(|g| g.id != id && same_name(&g.name, &name))
        {
            return duplicate_name(&name);
        }
        let mut next = self.clone();
        if let Some(group) = next.groups.iter_mut().find(|g| g.id == id) {
            group.name = name;
        }
        Ok(next)
    }

    /// Borra el grupo y todas sus asignaciones. Los repositorios no se tocan.
    pub fn delete(&self, id: &str) -> Self {
        let mut next = self.clone();
        next.groups.retain(|g| g.id != id);
        next.assignments.retain(|a| a.group_id != id);
        next
    }

    /// Asigna el repo a un grupo existente o lo deja sin grupo con `None`.
    pub fn assign(&self, path: &str, group_id: Option<&str>) -> AppResult<Self> {
        let path = path.trim();
        if path.is_empty() {
            return fail(
                "workspace.invalid-path",
                "La ruta del repositorio no puede estar vacía",
            );
        }
        let group_id = group_id.map(str::trim).filter(|id| !id.is_empty());
        if let Some(id) = group_id
            && !self.groups.iter().any(|g| g.id == id)
        {
            return unknown_group();
        }
        let mut next = self.clone();
        match group_id {
            Some(id) => match next.assignments.iter_mut().find(|a| a.path == path) {
                Some(existing) => existing.group_id = id.to_string(),
                None => next.assignments.push(ProjectAssignment {
                    path: path.to_string(),
                    group_id: id.to_string(),
                }),
            },
            None => next.assignments.retain(|a| a.path != path),
        }
        Ok(next)
    }

    pub fn group_of(&self, path: &str) -> Option<&ProjectGroup> {
        let assignment = self.assignments.iter().find(|a| a.path == path)?;
        self.groups.iter().find(|g| g.id == assignment.group_id)
    }

    pub fn find(&self, id: &str) -> Option<&ProjectGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    fn has_name(&self, name: &str) -> bool {
        self.groups.iter().any(|g| same_name(&g.name, name))
    }
}

fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn valid_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() {
        return fail(
            "workspace.invalid-group",
            "El nombre del grupo no puede estar vacío",
        );
    }
    if name.chars().count() > MAX_GROUP_NAME_CHARS {
        return fail(
            "workspace.invalid-group",
            format!("El nombre del grupo no puede superar {MAX_GROUP_NAME_CHARS} caracteres"),
        );
    }
    if name.chars().any(char::is_control) {
        return fail(
            "workspace.invalid-group",
            "El nombre del grupo no puede contener saltos de línea",
        );
    }
    Ok(name.to_string())
}

fn duplicate_name(name: &str) -> AppResult<ProjectGroups> {
    fail(
        "workspace.duplicate-group",
        format!("Ya existe un grupo llamado «{name}»"),
    )
}

fn invalid_group<T>() -> AppResult<T> {
    fail(
        "workspace.invalid-group",
        "El identificador del grupo no es válido",
    )
}

fn unknown_group<T>() -> AppResult<T> {
    fail("workspace.unknown-group", "Ese grupo ya no existe")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> ProjectGroups {
        ProjectGroups::empty()
            .add("g1", "Trabajo")
            .unwrap()
            .add("g2", "Personal")
            .unwrap()
    }

    #[test]
    fn f_19_2_crea_grupos_y_valida_nombre_duplicado_y_longitud() {
        let g = sample();
        assert_eq!(g.groups().len(), 2);
        assert_eq!(
            g.add("g3", "  ").unwrap_err().code,
            "workspace.invalid-group"
        );
        assert_eq!(
            g.add("g3", "trabajo").unwrap_err().code,
            "workspace.duplicate-group"
        );
        let long = "x".repeat(MAX_GROUP_NAME_CHARS + 1);
        assert_eq!(
            g.add("g3", &long).unwrap_err().code,
            "workspace.invalid-group"
        );
        assert_eq!(
            g.add("g1", "OSS").unwrap_err().code,
            "workspace.duplicate-group-id"
        );
    }

    #[test]
    fn f_19_2_renombra_sin_romper_asignaciones() {
        let g = sample().assign("/r/app", Some("g1")).unwrap();
        let renamed = g.rename("g1", "  Cliente X ").unwrap();
        assert_eq!(renamed.find("g1").unwrap().name, "Cliente X");
        assert_eq!(renamed.group_of("/r/app").unwrap().id, "g1");
        assert_eq!(
            renamed.rename("g1", "personal").unwrap_err().code,
            "workspace.duplicate-group"
        );
        assert_eq!(
            renamed.rename("nope", "x").unwrap_err().code,
            "workspace.unknown-group"
        );
    }

    #[test]
    fn f_19_2_un_repo_esta_en_0_o_1_grupo() {
        let g = sample()
            .assign("/r/app", Some("g1"))
            .unwrap()
            .assign("/r/app", Some("g2"))
            .unwrap();
        assert_eq!(g.assignments().len(), 1);
        assert_eq!(g.group_of("/r/app").unwrap().id, "g2");
        let ungrouped = g.assign("/r/app", None).unwrap();
        assert!(ungrouped.assignments().is_empty());
        assert!(ungrouped.group_of("/r/app").is_none());
        assert_eq!(
            g.assign("/r/app", Some("nope")).unwrap_err().code,
            "workspace.unknown-group"
        );
    }

    #[test]
    fn f_19_2_borrar_grupo_limpia_sus_asignaciones() {
        let g = sample()
            .assign("/r/a", Some("g1"))
            .unwrap()
            .assign("/r/b", Some("g2"))
            .unwrap()
            .delete("g1");
        assert_eq!(g.groups().len(), 1);
        assert!(g.group_of("/r/a").is_none());
        assert_eq!(g.group_of("/r/b").unwrap().id, "g2");
    }

    #[test]
    fn f_19_2_el_snapshot_sanea_grupos_huerfanos_y_rutas_repetidas() {
        let restored = ProjectGroups::from_snapshot(
            vec![
                ProjectGroup {
                    id: "g1".into(),
                    name: " Trabajo ".into(),
                },
                ProjectGroup {
                    id: "g1".into(),
                    name: "Duplicado".into(),
                },
            ],
            vec![
                ProjectAssignment {
                    path: "/r/a".into(),
                    group_id: "g1".into(),
                },
                ProjectAssignment {
                    path: "/r/a".into(),
                    group_id: "g2".into(),
                },
                ProjectAssignment {
                    path: "/r/b".into(),
                    group_id: "g2".into(),
                },
            ],
        );
        assert_eq!(restored.groups().len(), 1);
        assert_eq!(restored.find("g1").unwrap().name, "Trabajo");
        assert_eq!(restored.assignments().len(), 1);
        assert_eq!(restored.group_of("/r/a").unwrap().id, "g1");
    }

    #[test]
    fn f_19_2_se_serializa_en_camel_case_para_workspace_groups_json() {
        let json = serde_json::to_string(&sample().assign("/r/app", Some("g1")).unwrap()).unwrap();
        assert_eq!(
            json,
            r#"{"groups":[{"id":"g1","name":"Trabajo"},{"id":"g2","name":"Personal"}],"assignments":[{"path":"/r/app","groupId":"g1"}]}"#
        );
    }
}
