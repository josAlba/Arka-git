//! #382: ramas agrupadas en carpetas por prefijo (`claude/x`, `claude/y` → carpeta `claude`).
//!
//! Lógica pura: la barra lateral recibe filas ya ordenadas (carpetas primero, después ramas
//! sueltas) con su nivel de sangría. Una carpeta con una sola rama no se crea (no aporta).

use arka_contract::{RefKind, RefLabelDto};

/// Una fila del árbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeRow {
    /// Carpeta `path` (p. ej. `feature/ui`) con `count` ramas debajo, en el nivel `depth`.
    Folder {
        path: String,
        label: String,
        depth: usize,
        count: usize,
        open: bool,
    },
    /// Rama `index` de la lista original, mostrada como `label` en el nivel `depth`.
    Branch {
        index: usize,
        label: String,
        depth: usize,
    },
}

/// Construye las filas visibles. `closed` son las rutas de carpeta plegadas.
pub fn branch_tree(names: &[&str], closed: &[String]) -> Vec<TreeRow> {
    let items: Vec<(usize, Vec<&str>)> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (i, n.split('/').collect()))
        .collect();
    let mut out = Vec::new();
    push_level(&items, 0, "", closed, &mut out);
    out
}

/// Pinta un nivel: `items` comparten el prefijo `parent` (sus primeros `depth` segmentos).
fn push_level(
    items: &[(usize, Vec<&str>)],
    depth: usize,
    parent: &str,
    closed: &[String],
    out: &mut Vec<TreeRow>,
) {
    // Carpetas candidatas en orden de primera aparición, ordenadas por nombre.
    let mut folders: Vec<&str> = Vec::new();
    for (_, segs) in items {
        if segs.len() > depth + 1 && !folders.contains(&segs[depth]) {
            folders.push(segs[depth]);
        }
    }
    folders.sort_unstable();
    let mut loose: Vec<&(usize, Vec<&str>)> = items
        .iter()
        .filter(|(_, segs)| segs.len() == depth + 1)
        .collect();
    for name in folders {
        let inside: Vec<(usize, Vec<&str>)> = items
            .iter()
            .filter(|(_, segs)| segs.len() > depth + 1 && segs[depth] == name)
            .cloned()
            .collect();
        if inside.len() < 2 {
            // Una sola rama: va suelta con su nombre completo desde este nivel.
            loose.extend(
                items
                    .iter()
                    .filter(|(_, segs)| segs.len() > depth + 1 && segs[depth] == name),
            );
            continue;
        }
        let path = if parent.is_empty() {
            name.to_string()
        } else {
            format!("{parent}/{name}")
        };
        let open = !closed.contains(&path);
        out.push(TreeRow::Folder {
            path: path.clone(),
            label: name.to_string(),
            depth,
            count: inside.len(),
            open,
        });
        if open {
            push_level(&inside, depth + 1, &path, closed, out);
        }
    }
    loose.sort_by_key(|(_, segs)| segs[depth..].join("/").to_lowercase());
    for (index, segs) in loose {
        out.push(TreeRow::Branch {
            index: *index,
            label: segs[depth..].join("/"),
            depth,
        });
    }
}

/// #390: árbol de las ramas de un remoto. El prefijo se calcula sin el remoto
/// (`origin/codex/x` → carpeta `codex`); `closed` son las carpetas plegadas de ese remoto,
/// independientes de las locales y de las de otros remotos.
pub fn remote_branch_tree(remote: &str, short_names: &[&str], closed: &[String]) -> Vec<TreeRow> {
    let labels: Vec<&str> = short_names
        .iter()
        .map(|n| crate::repo_bars::remote_branch_label(remote, n))
        .collect();
    branch_tree(&labels, closed)
}

/// #390: clave de plegado de una carpeta de un ámbito (`None` = ramas locales, `Some(remoto)`).
/// Así plegar `codex` en LOCAL no pliega `codex` en `origin`.
pub fn fold_key(scope: Option<&str>, path: &str) -> String {
    match scope {
        None => path.to_string(),
        Some(remote) => format!("{remote}\u{1f}{path}"),
    }
}

/// #390: carpetas plegadas de un ámbito, a partir de todas las claves guardadas.
pub fn closed_in(scope: Option<&str>, keys: &[String]) -> Vec<String> {
    keys.iter()
        .filter_map(|k| match (scope, k.split_once('\u{1f}')) {
            (None, None) => Some(k.clone()),
            (Some(remote), Some((r, path))) if r == remote => Some(path.to_string()),
            _ => None,
        })
        .collect()
}

/// Color de carril de cada rama local en el grafo (`GraphRowDto.color` de la fila de su
/// cabeza), para pintar su punto igual en la barra lateral.
pub fn local_branch_colors<'a>(
    rows: impl IntoIterator<Item = (&'a [RefLabelDto], u32)>,
) -> Vec<(String, u32)> {
    rows.into_iter()
        .flat_map(|(refs, color)| {
            refs.iter()
                .filter(|r| r.kind == RefKind::Local)
                .map(move |r| (r.name.clone(), color))
        })
        .collect()
}

/// Color de respaldo (rama aún no cargada en el grafo): estable por nombre (índice de `--lane-N`), para su punto en el árbol.
pub fn branch_hue(name: &str) -> u32 {
    name.bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)))
        % 8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &str, depth: usize, count: usize, open: bool) -> TreeRow {
        TreeRow::Folder {
            path: path.into(),
            label: path.rsplit('/').next().unwrap().into(),
            depth,
            count,
            open,
        }
    }
    fn branch(index: usize, label: &str, depth: usize) -> TreeRow {
        TreeRow::Branch {
            index,
            label: label.into(),
            depth,
        }
    }

    #[test]
    fn i390_las_remotas_se_agrupan_sin_el_prefijo_del_remoto() {
        let names = ["origin/main", "origin/codex/x", "origin/codex/y"];
        assert_eq!(
            remote_branch_tree("origin", &names, &[]),
            vec![
                folder("codex", 0, 2, true),
                branch(1, "x", 1),
                branch(2, "y", 1),
                branch(0, "main", 0),
            ]
        );
    }

    #[test]
    fn i390_el_plegado_no_se_comparte_entre_locales_y_remotos() {
        let keys = vec![
            fold_key(None, "codex"),
            fold_key(Some("origin"), "claude"),
            fold_key(Some("upstream"), "codex"),
        ];
        assert_eq!(closed_in(None, &keys), vec!["codex".to_string()]);
        assert_eq!(closed_in(Some("origin"), &keys), vec!["claude".to_string()]);
        assert_eq!(
            closed_in(Some("upstream"), &keys),
            vec!["codex".to_string()]
        );
        let names = ["origin/codex/x", "origin/codex/y"];
        let rows = remote_branch_tree("origin", &names, &closed_in(Some("origin"), &keys));
        assert_eq!(rows[0], folder("codex", 0, 2, true));
    }

    #[test]
    fn i382_agrupa_por_prefijo_y_deja_sueltas_las_ramas_sin_barra() {
        let names = ["main", "claude/a", "codex/x", "claude/b", "codex/y"];
        assert_eq!(
            branch_tree(&names, &[]),
            vec![
                folder("claude", 0, 2, true),
                branch(1, "a", 1),
                branch(3, "b", 1),
                folder("codex", 0, 2, true),
                branch(2, "x", 1),
                branch(4, "y", 1),
                branch(0, "main", 0),
            ]
        );
    }

    #[test]
    fn i382_una_carpeta_con_una_sola_rama_no_se_crea() {
        let names = ["main", "fix/solo"];
        assert_eq!(
            branch_tree(&names, &[]),
            vec![branch(1, "fix/solo", 0), branch(0, "main", 0)]
        );
    }

    #[test]
    fn i382_carpetas_anidadas_y_cuenta_total() {
        let names = ["feature/ui/a", "feature/ui/b", "feature/api"];
        assert_eq!(
            branch_tree(&names, &[]),
            vec![
                folder("feature", 0, 3, true),
                folder("feature/ui", 1, 2, true),
                branch(0, "a", 2),
                branch(1, "b", 2),
                branch(2, "api", 1),
            ]
        );
    }

    #[test]
    fn i382_una_carpeta_plegada_oculta_su_contenido() {
        let names = ["claude/a", "claude/b", "main"];
        assert_eq!(
            branch_tree(&names, &["claude".to_string()]),
            vec![folder("claude", 0, 2, false), branch(2, "main", 0)]
        );
    }

    #[test]
    fn i382_una_rama_y_una_carpeta_con_el_mismo_nombre_conviven() {
        let names = ["claude", "claude/a", "claude/b"];
        assert_eq!(
            branch_tree(&names, &[]),
            vec![
                folder("claude", 0, 2, true),
                branch(1, "a", 1),
                branch(2, "b", 1),
                branch(0, "claude", 0),
            ]
        );
    }

    #[test]
    fn i382_el_color_de_una_rama_es_estable_y_de_la_paleta() {
        assert_eq!(branch_hue("main"), branch_hue("main"));
        assert!(branch_hue("claude/a") < 8);
        assert_ne!(branch_hue("feature/a"), branch_hue("feature/b"));
    }

    #[test]
    fn i382_el_punto_usa_el_color_del_carril_de_la_rama_en_el_grafo() {
        let r = |name: &str, kind: RefKind| RefLabelDto {
            name: name.into(),
            kind,
            location: None,
            is_current: false,
        };
        let a = [r("main", RefKind::Local), r("origin/main", RefKind::Remote)];
        let b = [r("claude/x", RefKind::Local), r("v1", RefKind::Tag)];
        assert_eq!(
            local_branch_colors([(&a[..], 0), (&b[..], 3)]),
            vec![("main".to_string(), 0), ("claude/x".to_string(), 3)]
        );
    }
}
