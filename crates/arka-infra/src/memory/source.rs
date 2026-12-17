//! F-21.3: lectura del worktree con exclusiones y deny-list antes de leer.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use arka_core::memory::application::ports::{RepoSource, SourceFile};
use arka_core::memory::domain::redaction::SecretsPolicy;
use arka_core::shared::{AppResult, DomainError};
use async_trait::async_trait;

use super::super::git::GitRunner;

/// Tamaño máximo de archivo que entra en el índice.
const MAX_FILE_BYTES: u64 = 2_000_000;

/// Fuente local: worktree + Git. Nunca escribe en el repositorio.
#[derive(Clone)]
pub struct MemoryRepoSource {
    git: GitRunner,
    policy: SecretsPolicy,
}

impl MemoryRepoSource {
    pub fn new(git: GitRunner, home: impl Into<String>) -> Self {
        Self {
            git,
            policy: SecretsPolicy::new(home),
        }
    }

    fn relevant(path: &Path) -> Option<&'static str> {
        match path.extension().and_then(|e| e.to_str()) {
            Some("rs") => Some("rust"),
            Some("md") | Some("markdown") => Some("markdown"),
            _ => None,
        }
    }
}

/// Carpetas que nunca entran en el índice (dependencias, compilados, metadatos de editores).
const EXCLUDED_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    "dist",
    "vendor",
    ".venv",
    "__pycache__",
    ".idea",
    ".vscode",
];

/// F-21.3: la ruta relativa (con `/`) cae dentro de una carpeta excluida del índice: las de
/// [`EXCLUDED_DIRS`] o cualquier carpeta oculta. El vigía usa la misma regla (#415).
pub(crate) fn in_excluded_dir(rel: &str) -> bool {
    let mut parts = rel.split('/').filter(|p| !p.is_empty()).peekable();
    while let Some(part) = parts.next() {
        let is_last = parts.peek().is_none();
        if EXCLUDED_DIRS.contains(&part) || (!is_last && part.starts_with('.') && part.len() > 1) {
            return true;
        }
    }
    false
}

/// Archivo opcional con exclusiones propias de Arka (sintaxis de `.gitignore`, en la raíz).
const ARKAIGNORE: &str = ".arkaignore";

fn io(context: &str, e: impl std::fmt::Display) -> DomainError {
    DomainError::new("memory.source", format!("{context}: {e}"))
}

#[async_trait]
impl RepoSource for MemoryRepoSource {
    async fn head_rev(&self, repo: &str) -> AppResult<String> {
        let out = self
            .git
            .exec(repo, &["rev-parse".into(), "HEAD".into()])
            .await?;
        Ok(out.trim().to_string())
    }

    async fn branch(&self, repo: &str) -> AppResult<String> {
        let out = self
            .git
            .exec(
                repo,
                &["rev-parse".into(), "--abbrev-ref".into(), "HEAD".into()],
            )
            .await?;
        Ok(out.trim().to_string())
    }

    async fn is_dirty(&self, repo: &str) -> AppResult<bool> {
        let out = self
            .git
            .exec(repo, &["status".into(), "--porcelain".into()])
            .await?;
        Ok(!out.trim().is_empty())
    }

    async fn is_shallow(&self, repo: &str) -> AppResult<bool> {
        if let Ok(out) = self
            .git
            .exec(
                repo,
                &["rev-parse".into(), "--is-shallow-repository".into()],
            )
            .await
        {
            return Ok(out.trim() == "true");
        }
        Ok(Path::new(repo).join(".git/shallow").exists())
    }

    /// #415: la lista sale de `git ls-files` (seguidos + no seguidos no ignorados), que aplica
    /// todas las reglas de git (`.gitignore` anidados, `info/exclude`, `core.excludesFile`) en
    /// una sola llamada. `.arkaignore` (raíz) excluye además lo que indique, seguido o no.
    async fn list_files(&self, repo: &str) -> AppResult<Vec<SourceFile>> {
        let root = PathBuf::from(repo);
        if !root.exists() {
            return Err(io("repositorio inexistente", repo));
        }
        let arkaignore = root.join(ARKAIGNORE).is_file();
        let exclude_from = format!("--exclude-from={ARKAIGNORE}");
        let mut args = vec![
            "ls-files".to_string(),
            "-z".into(),
            "-co".into(),
            "--exclude-standard".into(),
        ];
        if arkaignore {
            args.push(exclude_from.clone());
        }
        let listed = self.git.exec(repo, &args).await?;
        // `--exclude-from` solo filtra los no seguidos: los seguidos que casan se piden aparte.
        let arka_ignored: HashSet<String> = if arkaignore {
            let args = vec![
                "ls-files".to_string(),
                "-z".into(),
                "-ci".into(),
                exclude_from,
            ];
            self.git
                .exec(repo, &args)
                .await?
                .split('\0')
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect()
        } else {
            HashSet::new()
        };
        let mut files = Vec::new();
        for rel in listed.split('\0').filter(|p| !p.is_empty()) {
            if arka_ignored.contains(rel) || in_excluded_dir(rel) {
                continue;
            }
            let Some(language) = Self::relevant(Path::new(rel)) else {
                continue;
            };
            if self.policy.is_denied_path(rel) {
                continue;
            }
            // Sin seguir enlaces: un enlace podría apuntar fuera del repositorio.
            let Ok(meta) = fs::symlink_metadata(root.join(rel)) else {
                continue;
            };
            if !meta.file_type().is_file() || meta.len() > MAX_FILE_BYTES {
                continue;
            }
            let modified_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            // Solo metadatos: el contenido se lee una vez, al parsear (#324).
            files.push(SourceFile {
                path: rel.to_string(),
                size: meta.len(),
                modified_ms,
                hash: String::new(),
                language: language.into(),
            });
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        files.dedup_by(|a, b| a.path == b.path);
        Ok(files)
    }

    async fn read_text(&self, repo: &str, path: &str) -> AppResult<String> {
        if self.policy.is_denied_path(path) {
            return Err(DomainError::new(
                "memory.denied-path",
                "Ruta excluida por la política de secretos",
            ));
        }
        let full = Path::new(repo).join(path);
        let meta = fs::metadata(&full).map_err(|e| io("leer archivo", e))?;
        if meta.len() > MAX_FILE_BYTES {
            return Err(DomainError::new(
                "memory.file-too-large",
                "Archivo demasiado grande para el índice",
            ));
        }
        fs::read_to_string(&full).map_err(|e| io("leer archivo", e))
    }

    async fn changed_paths(&self, repo: &str, staged: bool) -> AppResult<Vec<String>> {
        // #415: `-z` para no recibir rutas entrecomilladas ni recortarlas.
        let mut args = vec!["diff".to_string(), "--name-only".into(), "-z".into()];
        if staged {
            args.push("--cached".into());
        }
        let out = self.git.exec(repo, &args).await?;
        Ok(out
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect())
    }
}

/// Política expuesta para que el indexador aplique exactamente la misma deny-list.
pub fn policy(home: impl Into<String>) -> SecretsPolicy {
    SecretsPolicy::new(home)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    async fn git_init(dir: &Path) {
        let out = GitRunner::new()
            .exec(dir.to_str().unwrap(), &["init".into(), "-q".into()])
            .await;
        out.unwrap();
    }

    async fn list(root: &Path) -> Vec<String> {
        let source = MemoryRepoSource::new(GitRunner::new(), "/home/ana");
        source
            .list_files(root.to_str().unwrap())
            .await
            .unwrap()
            .into_iter()
            .map(|f| f.path)
            .collect()
    }

    #[tokio::test]
    async fn f_21_3_exclusiones_por_nombre_y_extension() {
        let root = tempdir().unwrap();
        git_init(root.path()).await;
        fs::create_dir_all(root.path().join("target")).unwrap();
        fs::write(root.path().join("target/x.rs"), "fn x(){}").unwrap();
        fs::create_dir_all(root.path().join(".github")).unwrap();
        fs::write(root.path().join(".github/x.md"), "# x").unwrap();
        fs::create_dir_all(root.path().join("src")).unwrap();
        fs::write(root.path().join("src/a.rs"), "fn a(){}").unwrap();
        fs::write(root.path().join("README.md"), "# Hola").unwrap();
        fs::write(root.path().join("logo.png"), "no").unwrap();
        let paths = list(root.path()).await;
        assert_eq!(paths, ["README.md", "src/a.rs"]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn f_21_3_lista_un_repo_abierto_por_enlace_sin_seguir_los_interiores() {
        use std::os::unix::fs::symlink;
        let real = tempdir().unwrap();
        let outside = tempdir().unwrap();
        git_init(real.path()).await;
        fs::write(real.path().join("a.rs"), "fn a(){}").unwrap();
        fs::write(outside.path().join("fuera.rs"), "fn f(){}").unwrap();
        symlink(outside.path(), real.path().join("enlace")).unwrap();
        symlink(outside.path().join("fuera.rs"), real.path().join("b.rs")).unwrap();
        let links = tempdir().unwrap();
        let root = links.path().join("repo");
        symlink(real.path(), &root).unwrap();
        assert_eq!(list(&root).await, ["a.rs"]);
    }

    #[tokio::test]
    async fn f_21_30_no_lee_env_ni_claves() {
        let root = tempdir().unwrap();
        git_init(root.path()).await;
        fs::write(root.path().join(".env"), "TOKEN=secreto").unwrap();
        fs::write(root.path().join("id.pem"), "key").unwrap();
        assert!(list(root.path()).await.is_empty());
    }

    #[tokio::test]
    async fn f_21_3_respeta_arkaignore_tambien_en_archivos_seguidos() {
        let root = tempdir().unwrap();
        git_init(root.path()).await;
        fs::write(root.path().join(".arkaignore"), "generated/\n").unwrap();
        fs::create_dir_all(root.path().join("generated")).unwrap();
        fs::write(root.path().join("generated/x.rs"), "fn x(){}").unwrap();
        fs::write(root.path().join("generated/y.rs"), "fn y(){}").unwrap();
        fs::write(root.path().join("keep.rs"), "fn k(){}").unwrap();
        GitRunner::new()
            .exec(
                root.path().to_str().unwrap(),
                &["add".into(), "--".into(), "generated/y.rs".into()],
            )
            .await
            .unwrap();
        assert_eq!(list(root.path()).await, ["keep.rs"]);
    }

    #[tokio::test]
    async fn f_21_3_lista_sin_leer_contenido_y_respeta_negacion() {
        let root = tempdir().unwrap();
        git_init(root.path()).await;
        fs::write(root.path().join(".gitignore"), "src/*.rs\n!src/keep.rs\n").unwrap();
        fs::create_dir_all(root.path().join("src")).unwrap();
        fs::write(root.path().join("src/a.rs"), "fn a(){}").unwrap();
        fs::write(root.path().join("src/keep.rs"), "fn k(){}").unwrap();
        let source = MemoryRepoSource::new(GitRunner::new(), "/home/ana");
        let files = source
            .list_files(root.path().to_str().unwrap())
            .await
            .unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["src/keep.rs"]);
        // El hash se calcula al leer para parsear (una sola lectura por archivo).
        assert!(files[0].hash.is_empty());
        assert_eq!(files[0].size, 8);
        assert!(files[0].modified_ms > 0);
    }

    /// #415 (auditoría, hallazgo 6): un `.gitignore` anidado excluye sus archivos (antes solo
    /// se leía el de la raíz y se indexaban secretos ignorados en subcarpetas).
    #[tokio::test]
    async fn audit_415_un_gitignore_anidado_excluye_secret_env_y_sus_reglas() {
        let root = tempdir().unwrap();
        git_init(root.path()).await;
        fs::create_dir_all(root.path().join("config/local")).unwrap();
        fs::write(
            root.path().join("config/.gitignore"),
            "secret.env\nlocal/\n*.gen.md\n",
        )
        .unwrap();
        fs::write(root.path().join("config/secret.env"), "TOKEN=x").unwrap();
        fs::write(root.path().join("config/local/notas.md"), "# privado").unwrap();
        fs::write(root.path().join("config/api.gen.md"), "# generado").unwrap();
        fs::write(root.path().join("config/guia.md"), "# guía").unwrap();
        let source = MemoryRepoSource::new(GitRunner::new(), "/home/ana");
        let listed = source
            .git
            .exec(
                root.path().to_str().unwrap(),
                &["ls-files".into(), "-co".into(), "--exclude-standard".into()],
            )
            .await
            .unwrap();
        assert!(!listed.contains("secret.env"), "{listed}");
        assert_eq!(list(root.path()).await, ["config/guia.md"]);
    }

    #[test]
    fn audit_415_carpetas_excluidas_del_indice_y_del_vigia() {
        for excluded in [
            ".git/index.lock",
            "target/debug/x.rs",
            "a/node_modules/b.md",
            ".github/workflows/ci.md",
            "vendor",
        ] {
            assert!(in_excluded_dir(excluded), "{excluded}");
        }
        for kept in ["src/a.rs", ".gitignore", "docs/.nota.md", "README.md"] {
            assert!(!in_excluded_dir(kept), "{kept}");
        }
    }
}
