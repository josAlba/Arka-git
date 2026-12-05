//! VOs de F-17.2: ramas remotas obsoletas detectadas con `git remote prune --dry-run`.

/// Rama remota que ya no existe en el remoto pero conserva su referencia local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaleRemoteBranch {
    /// Remoto al que pertenece (`origin`).
    pub remote: String,
    /// Nombre completo de la referencia local (`origin/feature/vieja`).
    pub full_name: String,
    /// Nombre corto de la rama (`feature/vieja`).
    pub branch: String,
}

impl StaleRemoteBranch {
    /// Texto que se puede pasar a `git remote prune <remoto>` sin perder información.
    pub fn command_hint(&self) -> String {
        format!("git remote prune {}", self.remote)
    }
}

/// Interpreta la salida combinada (stdout + stderr) de `git remote prune --dry-run <remoto>`.
///
/// Git la imprime en stdout con la forma ` * [would prune] origin/rama` (LC_ALL=C); también
/// se aceptan líneas sueltas para no depender del formato exacto de la versión.
pub fn parse_remote_prune(output: &str, remote: &str) -> Vec<StaleRemoteBranch> {
    let prefix = format!("{remote}/");
    let mut out = Vec::new();
    for line in output.lines() {
        let Some((_, after)) = line.split_once("[would prune]") else {
            continue;
        };
        let full_name = after.trim().trim_matches('"').trim();
        let Some(branch) = full_name.strip_prefix(&prefix) else {
            continue;
        };
        let branch = branch.to_string();
        let item = StaleRemoteBranch {
            remote: remote.to_string(),
            full_name: full_name.to_string(),
            branch,
        };
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRY_RUN: &str = "\
Pruning origin
URL: ../remoto.git
 * [would prune] origin/feature/vieja
 * [would prune] origin/fix/123-bug
 * [would prune] origin/feature/vieja
";

    #[test]
    fn f_17_2_interpreta_la_salida_real_de_remote_prune_dry_run() {
        let list = parse_remote_prune(DRY_RUN, "origin");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].remote, "origin");
        assert_eq!(list[0].full_name, "origin/feature/vieja");
        assert_eq!(list[0].branch, "feature/vieja");
        assert_eq!(list[1].branch, "fix/123-bug");
        assert_eq!(list[0].command_hint(), "git remote prune origin");
    }

    #[test]
    fn f_17_2_ignora_cabeceras_y_ramas_que_no_son_del_remoto() {
        let output = " * [would prune] otro/rama\nnada que recortar\n";
        assert!(parse_remote_prune(output, "origin").is_empty());
        assert!(parse_remote_prune("", "origin").is_empty());
    }

    #[test]
    fn f_17_2_admite_nombres_de_remoto_con_barra() {
        let list = parse_remote_prune(" * [would prune] equipo/origin/rama\n", "equipo/origin");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].branch, "rama");
        assert_eq!(list[0].full_name, "equipo/origin/rama");
    }
}
