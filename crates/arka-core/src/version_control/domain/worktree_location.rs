//! Carpeta base de los worktrees, global y por repositorio (F-16.7).
//!
//! Reglas puras: la base efectiva se resuelve en cascada `override del repo → global → padre del
//! repo`; la carpeta sugerida siempre es `<base>/<repo>.worktrees/<rama-aplanada>`.
//! El documento [`WorktreeLocations`] persiste solo los overrides por ruta de repositorio.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::shared::{AppResult, fail};

/// Normaliza una carpeta base escrita por el usuario. Vacía o solo espacios equivale a «sin base».
pub fn normalize_base(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Valida la carpeta base de un override. `None` (o vacío) significa «quitar el override».
pub fn validate_base_dir(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(base) = normalize_base(raw) else {
        return Ok(None);
    };
    if base.contains('\0') {
        return fail(
            "worktree.invalid-base",
            "La carpeta base de los worktrees no es válida",
        );
    }
    Ok(Some(base))
}

/// Padre del repositorio (base por defecto cuando no hay nada configurado).
pub fn repo_parent(repo_path: &str) -> String {
    let repo = Path::new(repo_path.trim());
    repo.parent()
        .unwrap_or_else(|| Path::new(""))
        .to_string_lossy()
        .into_owned()
}

/// Base efectiva: el override del repositorio gana al global y, si no hay ninguno, se usa el
/// padre del repositorio (comportamiento histórico de F-16.2).
pub fn effective_base(
    global: Option<&str>,
    repo_override: Option<&str>,
    repo_path: &str,
) -> String {
    normalize_base(repo_override)
        .or_else(|| normalize_base(global))
        .unwrap_or_else(|| repo_parent(repo_path))
}

fn flatten_branch(branch: &str) -> String {
    branch
        .trim()
        .trim_matches('/')
        .replace('/', "-")
        .chars()
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .collect()
}

/// `<base>/<repo>.worktrees/<rama-aplanada>`.
pub fn suggest_path_with_base(base: &str, repo_path: &str, branch: &str) -> String {
    let repo = Path::new(repo_path.trim());
    let name = repo
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("repo");
    Path::new(base.trim())
        .join(format!("{name}.worktrees"))
        .join(flatten_branch(branch))
        .to_string_lossy()
        .into_owned()
}

/// Overrides persistentes `ruta de repositorio → carpeta base`.
///
/// Las claves son la ruta con la que se abrió el repositorio (normalizada solo en espacios), igual
/// que los colores de worktree de F-16.6.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WorktreeLocations {
    bases: BTreeMap<String, String>,
}

impl WorktreeLocations {
    fn key(repo: &str) -> String {
        repo.trim().to_string()
    }

    /// Override guardado para un repositorio.
    pub fn override_for(&self, repo: &str) -> Option<&str> {
        self.bases.get(&Self::key(repo)).map(String::as_str)
    }

    /// Guarda el override de un repositorio. Devuelve `true` si cambió el documento.
    pub fn set(&mut self, repo: &str, base: &str) -> bool {
        let Some(base) = normalize_base(Some(base)) else {
            return self.clear(repo);
        };
        let repo = Self::key(repo);
        if !repo.is_empty() && self.bases.get(&repo) != Some(&base) {
            self.bases.insert(repo, base);
            return true;
        }
        false
    }

    /// Elimina el override de un repositorio. Devuelve `true` si cambió el documento.
    pub fn clear(&mut self, repo: &str) -> bool {
        self.bases.remove(&Self::key(repo)).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_16_7_la_base_efectiva_cae_en_cascada() {
        assert_eq!(
            effective_base(
                Some("/Volumes/Grande"),
                Some("/Volumes/Rapido"),
                "/home/ana/app"
            ),
            "/Volumes/Rapido"
        );
        assert_eq!(
            effective_base(Some("/Volumes/Grande"), None, "/home/ana/app"),
            "/Volumes/Grande"
        );
        assert_eq!(
            effective_base(None, Some("  /Volumes/Rapido  "), "/home/ana/app"),
            "/Volumes/Rapido"
        );
        assert_eq!(
            effective_base(None, None, "/home/ana/app"),
            "/home/ana",
            "sin configuración se conserva el comportamiento de F-16.2"
        );
        assert_eq!(
            effective_base(Some("  "), None, "/home/ana/app"),
            "/home/ana",
            "una base vacía no cuenta"
        );
    }

    #[test]
    fn f_16_7_la_ruta_sugerida_cuelga_de_la_base() {
        // Se comparan rutas, no cadenas: Windows acepta `/` y `\` como separadores.
        let expected = |branch: &str| {
            std::path::Path::new("/Volumes/Externo")
                .join("app.worktrees")
                .join(branch)
        };
        let suggested = |base: &str, branch: &str| {
            std::path::PathBuf::from(suggest_path_with_base(base, "/home/ana/app", branch))
        };
        assert_eq!(
            suggested("/Volumes/Externo", "feature/login"),
            expected("feature-login")
        );
        assert_eq!(
            suggested("/Volumes/Externo/", " fix/32 bug "),
            expected("fix-32-bug")
        );
        assert_eq!(
            std::path::PathBuf::from(suggest_path_with_base("", "app", "main")),
            std::path::Path::new("app.worktrees").join("main"),
            "sin base relativa se mantiene la carpeta hermana"
        );
    }

    #[test]
    fn f_16_7_los_overrides_se_guardan_por_repositorio() {
        let mut locations = WorktreeLocations::default();
        assert!(locations.set("/home/ana/app", " /Volumes/Rapido "));
        assert_eq!(
            locations.override_for("/home/ana/app"),
            Some("/Volumes/Rapido")
        );
        assert_eq!(locations.override_for("/home/ana/otro"), None);
        assert!(
            !locations.set("/home/ana/app", "/Volumes/Rapido"),
            "idempotente"
        );
        assert!(locations.clear("/home/ana/app"));
        assert_eq!(locations.override_for("/home/ana/app"), None);
        assert!(!locations.clear("/home/ana/app"));
    }

    #[test]
    fn f_16_7_un_override_vacio_lo_elimina_y_el_json_es_un_mapa() {
        let mut locations = WorktreeLocations::default();
        locations.set("/repo", "/Volumes/X");
        assert!(locations.set("/repo", "   "));
        assert_eq!(locations.override_for("/repo"), None);

        let reloaded: WorktreeLocations =
            serde_json::from_str(r#"{"/repo":"/Volumes/X"}"#).unwrap();
        assert_eq!(reloaded.override_for("/repo"), Some("/Volumes/X"));
        assert_eq!(
            serde_json::to_value(&reloaded).unwrap(),
            serde_json::json!({"/repo": "/Volumes/X"})
        );
    }

    #[test]
    fn f_16_7_valida_la_carpeta_base() {
        assert_eq!(validate_base_dir(None).unwrap(), None);
        assert_eq!(validate_base_dir(Some("  ")).unwrap(), None);
        assert_eq!(
            validate_base_dir(Some(" /Volumes/X ")).unwrap().as_deref(),
            Some("/Volumes/X")
        );
        assert_eq!(
            validate_base_dir(Some("mal\0o")).unwrap_err().code,
            "worktree.invalid-base"
        );
    }
}
