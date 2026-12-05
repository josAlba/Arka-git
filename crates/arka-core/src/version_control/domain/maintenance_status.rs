//! F-17.4: estado del mantenimiento programado de git, sin E/S.
//!
//! `git maintenance` existe desde git 2.30. El adaptador consulta `git version`, el registro
//! global (`maintenance.repo`) y las tareas configuradas (`maintenance.<tarea>.schedule`).

/// Una tarea programada de `git maintenance` con su frecuencia declarada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaintenanceTask {
    pub name: String,
    pub schedule: String,
}

/// Estado que la UI presenta en la tarjeta «Mantenimiento programado».
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaintenanceStatus {
    /// La versión de git soporta `git maintenance`.
    pub supported: bool,
    /// Este repositorio está registrado en el planificador del sistema.
    pub enabled: bool,
    pub tasks: Vec<MaintenanceTask>,
}

/// `git maintenance` apareció en git 2.30; versiones anteriores no tienen el subcomando.
pub fn supports_maintenance(git_version: &str) -> bool {
    let version = git_version
        .trim()
        .strip_prefix("git version ")
        .unwrap_or(git_version.trim());
    let core = version.split_whitespace().next().unwrap_or_default();
    let mut parts = core.split('.');
    let Some(major) = parts.next().and_then(|p| p.parse::<u32>().ok()) else {
        return false;
    };
    let Some(minor) = parts.next().and_then(|p| p.parse::<u32>().ok()) else {
        return false;
    };
    major > 2 || (major == 2 && minor >= 30)
}

/// Interpreta `git config --get-regexp '^maintenance\.'` y extrae las tareas con frecuencia.
///
/// Ejemplos aceptados:
/// `maintenance.gc.schedule hourly`
/// `maintenance.commit-graph.schedule daily`
pub fn parse_maintenance_tasks(config: &str) -> Vec<MaintenanceTask> {
    let mut tasks = Vec::new();
    for line in config.lines() {
        let mut parts = line.split_whitespace();
        let Some(key) = parts.next() else {
            continue;
        };
        let Some(schedule) = parts.next() else {
            continue;
        };
        let Some(task) = key
            .strip_prefix("maintenance.")
            .and_then(|k| k.strip_suffix(".schedule"))
        else {
            continue;
        };
        if task.is_empty() || task == "repo" || task == "auto" {
            continue;
        }
        let item = MaintenanceTask {
            name: task.to_string(),
            schedule: schedule.to_string(),
        };
        if !tasks.contains(&item) {
            tasks.push(item);
        }
    }
    tasks
}

fn normalize_path(path: &str) -> String {
    path.trim().trim_end_matches(['/', '\\']).replace('\\', "/")
}

/// Si `repo` figura en la lista global `maintenance.repo` (registrado con `start`/`register`).
pub fn repo_is_registered(config: &str, repo: &str) -> bool {
    let wanted = normalize_path(repo);
    config.lines().any(|line| {
        let Some(rest) = line.strip_prefix("maintenance.repo") else {
            return false;
        };
        // La clave termina aquí: `maintenance.repository` no cuenta.
        if !(rest.starts_with(' ') || rest.starts_with('\t')) {
            return false;
        }
        let value = rest.trim().trim_matches('"');
        !value.is_empty() && normalize_path(value) == wanted
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_17_4_detecta_la_version_minima_de_git() {
        assert!(supports_maintenance("git version 2.39.5 (Apple Git-154)"));
        assert!(supports_maintenance("git version 2.30.0"));
        assert!(supports_maintenance("git version 3.0.0"));
        assert!(!supports_maintenance("git version 2.29.3"));
        assert!(!supports_maintenance("git version 1.8.3.1"));
        assert!(!supports_maintenance("algo raro"));
        assert!(!supports_maintenance(""));
    }

    #[test]
    fn f_17_4_interpreta_las_tareas_programadas() {
        let config = "\
maintenance.repo /home/ana/app
maintenance.gc.schedule hourly
maintenance.commit-graph.schedule daily
maintenance.loose-objects.schedule never
maintenance.auto false
";
        let tasks = parse_maintenance_tasks(config);
        assert_eq!(
            tasks,
            vec![
                MaintenanceTask {
                    name: "gc".into(),
                    schedule: "hourly".into()
                },
                MaintenanceTask {
                    name: "commit-graph".into(),
                    schedule: "daily".into()
                },
                MaintenanceTask {
                    name: "loose-objects".into(),
                    schedule: "never".into()
                },
            ]
        );
    }

    #[test]
    fn f_17_4_el_registro_del_repositorio_ignora_barras_finales() {
        let config = "\
maintenance.repo /home/ana/app
maintenance.repo /home/ana/otro
";
        assert!(repo_is_registered(config, "/home/ana/app"));
        assert!(repo_is_registered(config, "/home/ana/app/"));
        assert!(!repo_is_registered(config, "/home/ana"));
        assert!(!repo_is_registered("", "/home/ana/app"));
        assert!(!repo_is_registered(
            "maintenance.repo /home/ana/app-old",
            "/home/ana/app"
        ));
        assert!(repo_is_registered(
            "maintenance.repo /home/ana/con espacios/app",
            "/home/ana/con espacios/app"
        ));
        assert!(!repo_is_registered(
            "maintenance.repository /home/ana/app",
            "/home/ana/app"
        ));
    }

    #[test]
    fn f_17_4_config_vacia_no_falla() {
        assert!(parse_maintenance_tasks("").is_empty());
        assert!(parse_maintenance_tasks("maintenance.auto false\n").is_empty());
    }
}
