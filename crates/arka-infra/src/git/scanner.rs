//! F-19.6: recorrido de una carpeta en busca de repositorios git.
//!
//! Reglas de seguridad y rendimiento:
//! - profundidad acotada por el llamador (1–6) y por el núcleo;
//! - nunca entra en `.git` ni en carpetas ocultas;
//! - no sigue enlaces simbólicos (`DirEntry::file_type` no los resuelve);
//! - ignora errores de permisos y entradas que desaparecen mientras se recorre;
//! - al encontrar un repositorio no desciende dentro de él (evita worktrees anidados).

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use arka_contract::{ScanFolderResultDto, ScannedRepositoryDto};
use arka_core::shared::{AppResult, DomainError, fail};
use arka_core::workspace::application::ports::RepositoryScanner;
use async_trait::async_trait;

/// Límite de seguridad para no bloquear la UI con carpetas gigantes.
pub const MAX_SCANNED_REPOSITORIES: usize = 500;

/// Escáner real basado en `tokio::fs` (sin dependencias nuevas).
#[derive(Debug, Clone, Copy, Default)]
pub struct GitRepositoryScanner;

impl GitRepositoryScanner {
    pub fn new() -> Self {
        Self
    }
}

fn scan_failed(message: impl Into<String>) -> DomainError {
    DomainError::new("workspace.scan-failed", message)
}

fn repository_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// Un directorio es repositorio si tiene `.git` (carpeta normal o fichero de worktree).
async fn is_repository(dir: &Path) -> bool {
    tokio::fs::symlink_metadata(dir.join(".git")).await.is_ok()
}

#[async_trait]
impl RepositoryScanner for GitRepositoryScanner {
    async fn scan(&self, root: &str, depth: u8) -> AppResult<ScanFolderResultDto> {
        let root_path = PathBuf::from(root);
        let metadata = tokio::fs::metadata(&root_path)
            .await
            .map_err(|e| scan_failed(format!("No se pudo abrir la carpeta: {e}")))?;
        if !metadata.is_dir() {
            return fail(
                "workspace.scan-not-a-folder",
                "La ruta indicada no es una carpeta",
            );
        }

        let mut found: Vec<PathBuf> = Vec::new();
        let mut queue = VecDeque::from([(root_path.clone(), 0u8)]);
        let mut truncated = false;

        'walk: while let Some((dir, level)) = queue.pop_front() {
            if is_repository(&dir).await {
                if found.len() >= MAX_SCANNED_REPOSITORIES {
                    truncated = true;
                    break;
                }
                found.push(dir);
                continue;
            }
            if level >= depth {
                continue;
            }
            let Ok(mut entries) = tokio::fs::read_dir(&dir).await else {
                continue; // permisos / carrera: se ignora esta rama
            };
            while let Ok(Some(entry)) = entries.next_entry().await {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with('.') {
                    continue; // ocultos y `.git`
                }
                let Ok(file_type) = entry.file_type().await else {
                    continue;
                };
                // `file_type` no sigue symlinks: solo descendemos en carpetas reales.
                if !file_type.is_dir() {
                    continue;
                }
                if found.len() >= MAX_SCANNED_REPOSITORIES {
                    truncated = true;
                    break 'walk;
                }
                queue.push_back((entry.path(), level + 1));
            }
        }

        found.sort_by(|a, b| {
            a.to_string_lossy()
                .to_lowercase()
                .cmp(&b.to_string_lossy().to_lowercase())
        });
        found.dedup();
        Ok(ScanFolderResultDto {
            root: root_path.to_string_lossy().into_owned(),
            depth,
            repositories: found
                .into_iter()
                .map(|path| ScannedRepositoryDto {
                    name: repository_name(&path),
                    path: path.to_string_lossy().into_owned(),
                })
                .collect(),
            truncated,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn repo(root: &Path, rel: &str) -> PathBuf {
        let dir = root.join(rel);
        fs::create_dir_all(dir.join(".git")).unwrap();
        dir
    }

    #[tokio::test]
    async fn f_19_6_encuentra_repos_hasta_la_profundidad_y_ordena() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        repo(root, "zeta");
        repo(root, "grupo/alfa");
        repo(root, "a/b/c/demasiado");
        repo(root, "grupo/alfa/anidado");
        let result = GitRepositoryScanner::new()
            .scan(&root.to_string_lossy(), 2)
            .await
            .unwrap();
        let paths: Vec<_> = result
            .repositories
            .iter()
            .map(|r| r.path.replace('\\', "/"))
            .collect();
        let root_s = root.to_string_lossy().replace('\\', "/");
        assert_eq!(
            paths,
            [format!("{root_s}/grupo/alfa"), format!("{root_s}/zeta"),],
            "no desciende dentro de un repo encontrado ni pasa de la profundidad"
        );
        assert_eq!(result.repositories[0].name, "alfa");
        assert_eq!(result.depth, 2);
        assert!(!result.truncated);
    }

    #[tokio::test]
    async fn f_19_6_ignora_ocultos_git_y_archivos() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        repo(root, ".oculto/repo");
        repo(root, "visible");
        fs::create_dir_all(root.join("carpeta/.git/objects")).unwrap();
        fs::write(root.join("nota.txt"), "x").unwrap();
        let result = GitRepositoryScanner::new()
            .scan(&root.to_string_lossy(), 4)
            .await
            .unwrap();
        assert_eq!(result.repositories.len(), 2);
        // La carpeta que contiene `.git` es un repo por sí misma, no se baja a objects.
        assert!(result.repositories.iter().any(|r| r.name == "carpeta"));
        assert!(result.repositories.iter().any(|r| r.name == "visible"));
        assert!(
            !result
                .repositories
                .iter()
                .any(|r| r.path.contains(".oculto"))
        );
    }

    #[tokio::test]
    async fn f_19_6_la_raiz_tambien_puede_ser_un_repositorio() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        fs::create_dir_all(root.join(".git")).unwrap();
        let result = GitRepositoryScanner::new()
            .scan(&root.to_string_lossy(), 3)
            .await
            .unwrap();
        assert_eq!(result.repositories.len(), 1);
        assert_eq!(
            PathBuf::from(&result.repositories[0].path),
            root.to_path_buf()
        );
    }

    #[tokio::test]
    async fn f_19_6_ruta_inexistente_o_archivo_da_error_claro() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("archivo.txt");
        fs::write(&file, "x").unwrap();
        let e = GitRepositoryScanner::new()
            .scan(&tmp.path().join("no-existe").to_string_lossy(), 3)
            .await
            .unwrap_err();
        assert_eq!(e.code, "workspace.scan-failed");
        let e = GitRepositoryScanner::new()
            .scan(&file.to_string_lossy(), 3)
            .await
            .unwrap_err();
        assert_eq!(e.code, "workspace.scan-not-a-folder");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn f_19_6_no_sigue_enlaces_simbolicos() {
        use std::os::unix::fs::symlink;

        let tmp = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        repo(outside.path(), "externo");
        let root = tmp.path();
        fs::create_dir_all(root).unwrap();
        symlink(outside.path(), root.join("atajo")).unwrap();
        let result = GitRepositoryScanner::new()
            .scan(&root.to_string_lossy(), 6)
            .await
            .unwrap();
        assert!(result.repositories.is_empty(), "{result:?}");
    }
}
