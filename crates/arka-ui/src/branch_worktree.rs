//! #370: «Crear en un worktree nuevo» del diálogo Crear rama (F-05 + F-16.2).
//!
//! Lógica pura: preferencia recordada por repositorio, color que recibirá el worktree
//! (F-16.6), comando equivalente y si se puede confirmar.

/// Colores de la paleta de worktrees (`--lane-0..7`), como en el dominio (F-16.6).
const PALETTE: u8 = 8;

/// Clave de `localStorage` con la última elección de la casilla para `repo`.
pub fn pref_key(repo: &str) -> String {
    format!("arka.newBranch.inWorktree.{repo}")
}

/// Valor guardado → casilla marcada. Por defecto, desmarcada.
pub fn parse_pref(raw: Option<&str>) -> bool {
    raw.is_some_and(|v| v.trim() == "true")
}

/// Color que recibirá el worktree nuevo: el primero libre de la paleta o, si están todos,
/// el menos usado (empate: el más bajo). Es la misma regla que aplica el backend al
/// asignar el color (`first_free_color`), para que la vista previa coincida.
pub fn preview_color(used: &[u8]) -> u8 {
    let used: Vec<u8> = used.iter().map(|c| c % PALETTE).collect();
    (0..PALETTE).find(|c| !used.contains(c)).unwrap_or_else(|| {
        (0..PALETTE)
            .min_by_key(|c| used.iter().filter(|u| *u == c).count())
            .unwrap_or(0)
    })
}

/// Comando git equivalente que muestra el diálogo.
pub fn command(name: &str, from: &str, path: &str, in_worktree: bool, checkout: bool) -> String {
    let name = if name.trim().is_empty() {
        "<nombre>"
    } else {
        name.trim()
    };
    if in_worktree {
        let path = if path.trim().is_empty() {
            "<carpeta>"
        } else {
            path.trim()
        };
        format!("git worktree add -b {name} {path} {from}")
    } else if checkout {
        format!("git switch -c {name} {from}")
    } else {
        format!("git branch {name} {from}")
    }
}

/// Si se puede confirmar. Con worktree hace falta además la validación de F-16.5 (`Some(true)`);
/// mientras se valida (`None`) o si la carpeta no sirve (`Some(false)`), no.
pub fn can_confirm(name_ok: bool, in_worktree: bool, worktree_valid: Option<bool>) -> bool {
    name_ok && (!in_worktree || worktree_valid == Some(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i370_la_casilla_esta_desmarcada_por_defecto_y_se_recuerda_por_repo() {
        assert!(!parse_pref(None));
        assert!(!parse_pref(Some("false")));
        assert!(parse_pref(Some("true")));
        assert_ne!(pref_key("/a"), pref_key("/b"));
    }

    #[test]
    fn i370_el_color_previsto_es_el_primero_libre() {
        assert_eq!(preview_color(&[]), 0);
        assert_eq!(preview_color(&[0, 1, 3]), 2);
        // Todos usados: el menos usado (empate, el más bajo).
        assert_eq!(preview_color(&[0, 1, 2, 3, 4, 5, 6, 7, 0, 2]), 1);
    }

    #[test]
    fn i370_el_comando_es_una_sola_operacion_de_worktree() {
        assert_eq!(
            command("feature/x", "develop", "/w/feature-x", true, true),
            "git worktree add -b feature/x /w/feature-x develop"
        );
        assert_eq!(
            command("feature/x", "develop", "", false, true),
            "git switch -c feature/x develop"
        );
        assert_eq!(
            command("", "develop", "", false, false),
            "git branch <nombre> develop"
        );
        assert_eq!(
            command("x", "main", " ", true, false),
            "git worktree add -b x <carpeta> main"
        );
    }

    #[test]
    fn i370_carpeta_ocupada_no_deja_confirmar() {
        assert!(can_confirm(true, false, None));
        assert!(!can_confirm(true, true, None));
        assert!(!can_confirm(true, true, Some(false)));
        assert!(can_confirm(true, true, Some(true)));
        assert!(!can_confirm(false, true, Some(true)));
    }
}
