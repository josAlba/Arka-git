//! Resolución de binarios externos (`git`, `gh`).
//!
//! Las apps de escritorio lanzadas desde Finder/Launchpad en macOS heredan un `PATH` mínimo
//! (`/usr/bin:/bin:/usr/sbin:/sbin`), así que un `gh` instalado con Homebrew en
//! `/opt/homebrew/bin` no se encontraría aunque exista. Aquí se busca primero en `PATH` y
//! después en ubicaciones habituales por sistema operativo.

use std::path::{Path, PathBuf};

/// Devuelve una ruta utilizable para `program`.
///
/// - Si ya es una ruta (absoluta o con separador), se respeta tal cual.
/// - Si es un nombre, se busca en `PATH` y luego en directorios habituales.
/// - Si no aparece, se devuelve el nombre original para conservar el error de `spawn`.
pub fn resolve_program(program: &str) -> String {
    let raw = program.trim();
    if raw.is_empty() {
        return program.to_string();
    }
    let path = Path::new(raw);
    if path.is_absolute() || raw.contains('/') || raw.contains('\\') {
        return raw.to_string();
    }
    if let Some(found) = find_in_paths(
        raw,
        std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()),
    ) {
        return found;
    }
    if let Some(found) = find_in_paths(raw, well_known_dirs().into_iter()) {
        return found;
    }
    raw.to_string()
}

fn find_in_paths(name: &str, dirs: impl Iterator<Item = PathBuf>) -> Option<String> {
    for dir in dirs {
        for candidate in candidates(&dir, name) {
            if candidate.is_file() {
                return Some(candidate.to_string_lossy().into_owned());
            }
        }
    }
    None
}

fn candidates(dir: &Path, name: &str) -> Vec<PathBuf> {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut out = vec![dir.join(name)];
    #[cfg(windows)]
    {
        if Path::new(name).extension().is_none() {
            for ext in ["exe", "cmd", "bat"] {
                out.push(dir.join(format!("{name}.{ext}")));
            }
        }
    }
    out
}

fn well_known_dirs() -> Vec<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        // Apple Silicon primero; Intel y MacPorts después.
        vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/opt/local/bin"),
            PathBuf::from("/usr/bin"),
        ]
    }
    #[cfg(target_os = "linux")]
    {
        vec![
            PathBuf::from("/usr/local/bin"),
            PathBuf::from("/usr/bin"),
            PathBuf::from("/snap/bin"),
            PathBuf::from("/home/linuxbrew/.linuxbrew/bin"),
        ]
    }
    #[cfg(target_os = "windows")]
    {
        let mut dirs = vec![
            PathBuf::from(r"C:\Program Files\GitHub CLI"),
            PathBuf::from(r"C:\Program Files\Git\cmd"),
            PathBuf::from(r"C:\Program Files\Git\bin"),
        ];
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let local = PathBuf::from(local);
            dirs.push(local.join(r"Programs\GitHub CLI"));
            dirs.push(local.join(r"Programs\gh\bin"));
        }
        dirs
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respeta_rutas_explicitas() {
        assert_eq!(resolve_program("/usr/bin/git"), "/usr/bin/git");
        assert_eq!(resolve_program("./mi-gh"), "./mi-gh");
        assert_eq!(resolve_program("C:\\tools\\gh.exe"), "C:\\tools\\gh.exe");
    }

    #[test]
    fn devuelve_el_nombre_si_no_existe() {
        assert_eq!(
            resolve_program("arka-binario-inexistente-123"),
            "arka-binario-inexistente-123"
        );
        assert_eq!(resolve_program("  "), "  ");
    }

    #[test]
    fn encuentra_binarios_en_directorios_sin_path() {
        let dir = tempfile::tempdir().unwrap();
        let name = if cfg!(windows) { "gh.exe" } else { "gh" };
        let file = dir.path().join(name);
        std::fs::write(&file, b"").unwrap();
        let found = find_in_paths("gh", std::iter::once(dir.path().to_path_buf()));
        assert_eq!(found.as_deref(), Some(file.to_string_lossy().as_ref()));
    }

    #[test]
    fn incluye_ubicaciones_habituales() {
        let dirs = well_known_dirs();
        if cfg!(target_os = "macos") {
            assert!(dirs.iter().any(|d| d == Path::new("/opt/homebrew/bin")));
        }
        if cfg!(target_os = "linux") {
            assert!(dirs.iter().any(|d| d == Path::new("/usr/bin")));
        }
    }
}
