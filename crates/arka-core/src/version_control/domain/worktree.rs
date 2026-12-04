//! Worktrees como agregado de lectura y sus validaciones puras (F-16.5).

use std::path::Path;

use crate::shared::{AppResult, fail};

/// Un worktree de `git worktree list --porcelain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worktree {
    pub path: String,
    pub head: String,
    pub branch: Option<String>,
    pub is_main: bool,
    pub is_locked: bool,
    pub lock_reason: Option<String>,
    pub is_prunable: bool,
    pub prunable_reason: Option<String>,
    pub is_detached: bool,
}

impl Worktree {
    pub fn display_branch(&self) -> &str {
        self.branch.as_deref().unwrap_or("HEAD desacoplado")
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WorktreePathState {
    #[default]
    Missing,
    Empty,
    Occupied,
}

impl WorktreePathState {
    pub fn is_usable(self) -> bool {
        matches!(self, Self::Missing | Self::Empty)
    }
}

/// Agregado de lectura para las reglas de F-16.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorktreeSet {
    items: Vec<Worktree>,
}

impl WorktreeSet {
    pub fn new(items: Vec<Worktree>) -> Self {
        Self { items }
    }

    pub fn items(&self) -> &[Worktree] {
        &self.items
    }

    pub fn main(&self) -> Option<&Worktree> {
        self.items.iter().find(|w| w.is_main)
    }

    pub fn find(&self, path: &str) -> Option<&Worktree> {
        self.items.iter().find(|w| w.path == path)
    }

    pub fn find_branch(&self, branch: &str) -> Option<&Worktree> {
        self.items
            .iter()
            .find(|w| w.branch.as_deref() == Some(branch))
    }

    pub fn require(&self, path: &str) -> AppResult<&Worktree> {
        self.find(path).ok_or_else(|| {
            crate::shared::DomainError::new(
                "worktree.not-found",
                format!("No se encontró el worktree {path}"),
            )
        })
    }

    pub fn prunable(&self) -> Vec<&Worktree> {
        self.items.iter().filter(|w| w.is_prunable).collect()
    }

    /// `worktree.branch-in-use` con la ruta donde ya está extraída (F-16.5).
    pub fn ensure_branch_free(&self, branch: &str) -> AppResult<()> {
        match self.find_branch(branch) {
            Some(w) => fail(
                "worktree.branch-in-use",
                format!("Esta rama ya está abierta en {}", w.path),
            ),
            None => Ok(()),
        }
    }

    /// El worktree principal no se puede eliminar ni desbloquear como si fuera otro.
    pub fn ensure_removable(&self, path: &str) -> AppResult<&Worktree> {
        let w = self.require(path)?;
        if w.is_main {
            return fail(
                "worktree.main",
                "El worktree principal no se puede eliminar",
            );
        }
        Ok(w)
    }

    /// Sugiere una carpeta hermana: `<padre>/<repo>.worktrees/<rama-con-/-como-->`.
    pub fn suggest_path(repo_path: &str, branch: &str) -> String {
        let repo = Path::new(repo_path);
        let parent = repo.parent().unwrap_or_else(|| Path::new(""));
        let name = repo
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| !n.is_empty())
            .unwrap_or("repo");
        let flat: String = branch
            .trim()
            .trim_matches('/')
            .replace('/', "-")
            .chars()
            .map(|c| if c.is_whitespace() { '-' } else { c })
            .collect();
        parent
            .join(format!("{name}.worktrees"))
            .join(flat)
            .to_string_lossy()
            .into_owned()
    }
}

/// La carpeta destino debe no existir o estar vacía (F-16.5).
pub fn ensure_destination(state: WorktreePathState, path: &str) -> AppResult<()> {
    match state {
        WorktreePathState::Missing | WorktreePathState::Empty => Ok(()),
        WorktreePathState::Occupied => fail(
            "worktree.path-occupied",
            format!("La carpeta ya existe y no está vacía: {path}"),
        ),
    }
}

/// Una ruta de worktree no vacía que no se pueda confundir con una opción de git.
pub fn validate_worktree_path(raw: &str) -> AppResult<&str> {
    let path = raw.trim();
    if path.is_empty() {
        return fail("worktree.invalid-path", "Indica la carpeta del worktree");
    }
    if path.starts_with('-') {
        return fail(
            "worktree.invalid-path",
            "La ruta del worktree no puede empezar por \"-\"",
        );
    }
    if path.contains('\0') {
        return fail("worktree.invalid-path", "La ruta del worktree no es válida");
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wt(path: &str, branch: Option<&str>, is_main: bool) -> Worktree {
        Worktree {
            path: path.into(),
            head: "abc".into(),
            branch: branch.map(str::to_string),
            is_main,
            is_locked: false,
            lock_reason: None,
            is_prunable: false,
            prunable_reason: None,
            is_detached: branch.is_none(),
        }
    }

    #[test]
    fn f_16_5_la_rama_ya_extraida_no_se_puede_reutilizar() {
        let set = WorktreeSet::new(vec![
            wt("/repo", Some("main"), true),
            wt("/repo.worktrees/develop", Some("develop"), false),
        ]);
        assert!(set.ensure_branch_free("libre").is_ok());
        let e = set.ensure_branch_free("develop").unwrap_err();
        assert_eq!(e.code, "worktree.branch-in-use");
        assert_eq!(
            e.message,
            "Esta rama ya está abierta en /repo.worktrees/develop"
        );
    }

    #[test]
    fn f_16_5_la_carpeta_destino_debe_estar_ausente_o_vacia() {
        assert!(ensure_destination(WorktreePathState::Missing, "/x").is_ok());
        assert!(ensure_destination(WorktreePathState::Empty, "/x").is_ok());
        let e = ensure_destination(WorktreePathState::Occupied, "/x").unwrap_err();
        assert_eq!(e.code, "worktree.path-occupied");
        assert!(e.message.contains("/x"));
        assert!(validate_worktree_path("  /tmp/wt  ").unwrap() == "/tmp/wt");
        assert_eq!(
            validate_worktree_path(" ").unwrap_err().code,
            "worktree.invalid-path"
        );
        assert_eq!(
            validate_worktree_path("--force").unwrap_err().code,
            "worktree.invalid-path"
        );
    }

    #[test]
    fn f_16_3_el_worktree_principal_no_se_puede_eliminar() {
        let set = WorktreeSet::new(vec![
            wt("/repo", Some("main"), true),
            wt("/repo.worktrees/x", Some("x"), false),
        ]);
        assert_eq!(
            set.ensure_removable("/repo").unwrap_err().code,
            "worktree.main"
        );
        assert_eq!(
            set.ensure_removable("/repo.worktrees/x").unwrap().path,
            "/repo.worktrees/x"
        );
        assert_eq!(
            set.ensure_removable("/no-existe").unwrap_err().code,
            "worktree.not-found"
        );
    }

    #[test]
    fn f_16_2_sugiere_carpeta_hermana_con_la_rama_aplanada() {
        // La ruta es nativa de cada SO: se compara con `Path` para no atarse a `/` vs `\`.
        let base = std::path::Path::new("/home/ana").join("app.worktrees");
        assert_eq!(
            WorktreeSet::suggest_path("/home/ana/app", "feature/login"),
            base.join("feature-login").to_string_lossy()
        );
        assert_eq!(
            WorktreeSet::suggest_path("/home/ana/app", " fix/32 bug "),
            base.join("fix-32-bug").to_string_lossy()
        );
    }

    #[test]
    fn f_16_4_solo_los_worktrees_marcados_como_prunable_se_limpian() {
        let mut gone = wt("/repo.worktrees/viejo", Some("viejo"), false);
        gone.is_prunable = true;
        gone.prunable_reason = Some("gitdir no existe".into());
        let set = WorktreeSet::new(vec![wt("/repo", Some("main"), true), gone]);
        assert_eq!(set.prunable().len(), 1);
        assert_eq!(set.prunable()[0].path, "/repo.worktrees/viejo");
        assert_eq!(set.main().unwrap().path, "/repo");
    }
}
