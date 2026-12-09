//! F-40: sparse checkout en cono y clonado parcial (lógica pura).
//!
//! Solo se gestionan patrones *cone* (carpetas): cada carpeta incluye todo su contenido y los
//! archivos sueltos de sus carpetas padre; los archivos de la raíz siempre están presentes.
//! Los adaptadores se limitan a invocar `git sparse-checkout`, `git config` y `git status`.

use std::collections::BTreeSet;

use arka_contract::{CheckoutModeDto, SparseCheckoutDto, SparsePreviewDto};

use crate::shared::{AppResult, DomainError};

/// Máximo de archivos en riesgo que se devuelven en la vista previa.
pub const SPARSE_AT_RISK_LIMIT: usize = 200;

/// Estado leído del repositorio (config + `git sparse-checkout list`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SparseState {
    /// `core.sparseCheckout`.
    pub sparse: bool,
    /// `core.sparseCheckoutCone`.
    pub cone: bool,
    /// `(remoto, filtro)` de `remote.<r>.partialclonefilter`.
    pub partial: Option<(String, String)>,
    /// Carpetas del conjunto (solo en modo cono).
    pub paths: Vec<String>,
}

fn invalid(raw: &str, why: &str) -> DomainError {
    DomainError::new(
        "sparse.invalid-path",
        format!("«{raw}» no es una carpeta válida para sparse checkout: {why}"),
    )
}

/// Normaliza una carpeta del conjunto cono (`apps/web/` → `apps/web`).
///
/// Rechaza vacíos, rutas absolutas, `.`/`..`, comodines y negaciones (patrones no cono, fuera de
/// alcance) y nombres que git podría tomar por opciones.
pub fn validate_cone_dir(raw: &str) -> AppResult<String> {
    let value = raw.trim().replace('\\', "/");
    let value = value.trim_end_matches('/');
    if value.is_empty() {
        return Err(invalid(raw, "está vacía"));
    }
    if value.starts_with('/') || value.as_bytes().get(1) == Some(&b':') {
        return Err(invalid(raw, "debe ser relativa a la raíz del repositorio"));
    }
    if value.starts_with('-') {
        return Err(invalid(raw, "no puede empezar por «-»"));
    }
    if value
        .chars()
        .any(|c| matches!(c, '*' | '?' | '[' | ']' | '!' | '\n' | '\r' | '\0'))
        || value.starts_with('#')
    {
        return Err(invalid(raw, "los patrones no cono no están soportados"));
    }
    if value
        .split('/')
        .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err(invalid(raw, "contiene segmentos vacíos, «.» o «..»"));
    }
    Ok(value.to_string())
}

/// Valida, normaliza y deduplica un conjunto de carpetas (en orden alfabético).
pub fn validate_cone_dirs(raw: &[String]) -> AppResult<Vec<String>> {
    let mut out = BTreeSet::new();
    for r in raw {
        out.insert(validate_cone_dir(r)?);
    }
    Ok(out.into_iter().collect())
}

/// Salida de `git sparse-checkout list` (una carpeta por línea).
pub fn parse_sparse_list(out: &str) -> Vec<String> {
    out.lines()
        .map(|l| l.trim().trim_end_matches('/').to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Primer `remote.<r>.partialclonefilter <filtro>` de `git config --get-regexp`.
pub fn parse_partial_filter(out: &str) -> Option<(String, String)> {
    out.lines().find_map(|line| {
        let (key, value) = line.trim().split_once(char::is_whitespace)?;
        let remote = key
            .strip_prefix("remote.")?
            .strip_suffix(".partialclonefilter")?;
        let value = value.trim();
        (!remote.is_empty() && !value.is_empty()).then(|| (remote.to_string(), value.to_string()))
    })
}

/// Rutas de `git status --porcelain=v1 -z` (en los renombrados, el destino).
pub fn parse_status_z_paths(out: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut parts = out.split('\0');
    while let Some(entry) = parts.next() {
        if entry.len() < 4 {
            continue;
        }
        let (code, path) = entry.split_at(3);
        paths.push(path.to_string());
        if code.starts_with('R') || code.starts_with('C') {
            parts.next();
        }
    }
    paths
}

/// Modo del working tree para la barra de estado y la salud del repositorio.
pub fn checkout_mode(partial: bool, sparse: bool) -> CheckoutModeDto {
    match (partial, sparse) {
        (false, false) => CheckoutModeDto::Full,
        (true, false) => CheckoutModeDto::Partial,
        (false, true) => CheckoutModeDto::Sparse,
        (true, true) => CheckoutModeDto::PartialSparse,
    }
}

/// DTO de la vista «Rutas del worktree».
pub fn build_sparse_dto(state: SparseState, top_level: Vec<String>) -> SparseCheckoutDto {
    let (partial_remote, partial_filter) = match state.partial {
        Some((r, f)) => (Some(r), Some(f)),
        None => (None, None),
    };
    SparseCheckoutDto {
        mode: checkout_mode(partial_filter.is_some(), state.sparse),
        sparse: state.sparse,
        cone: state.cone,
        partial_filter,
        partial_remote,
        paths: if state.sparse {
            state.paths
        } else {
            Vec::new()
        },
        top_level,
    }
}

/// ¿El archivo `file` está presente con el conjunto cono `dirs`? (`None` = sin sparse: todo).
pub fn cone_covers(dirs: Option<&[String]>, file: &str) -> bool {
    let Some(dirs) = dirs else {
        return true;
    };
    let Some((parent, _)) = file.rsplit_once('/') else {
        return true;
    };
    dirs.iter().any(|d| {
        file.starts_with(&format!("{d}/")) || d.starts_with(&format!("{parent}/")) || d == parent
    })
}

/// Carpetas de primer nivel visibles con el conjunto `dirs` (`None` = todas).
fn visible_top_level(dirs: Option<&[String]>, top_level: &[String]) -> BTreeSet<String> {
    top_level
        .iter()
        .filter(|t| match dirs {
            None => true,
            Some(dirs) => dirs.iter().any(|d| d.split('/').next() == Some(t.as_str())),
        })
        .cloned()
        .collect()
}

/// Qué carpetas de primer nivel aparecen o desaparecen y qué cambios sin commit quedan fuera al
/// pasar del conjunto `current` al `next` (`None` = sin sparse).
pub fn plan_sparse_change(
    current: Option<&[String]>,
    next: Option<&[String]>,
    top_level: &[String],
    dirty: &[String],
) -> SparsePreviewDto {
    let before = visible_top_level(current, top_level);
    let after = visible_top_level(next, top_level);
    let mut at_risk: Vec<String> = dirty
        .iter()
        .filter(|f| cone_covers(current, f) && !cone_covers(next, f))
        .cloned()
        .collect();
    at_risk.sort();
    at_risk.dedup();
    at_risk.truncate(SPARSE_AT_RISK_LIMIT);
    SparsePreviewDto {
        appear: after.difference(&before).cloned().collect(),
        disappear: before.difference(&after).cloned().collect(),
        at_risk,
    }
}

/// Conjunto actual a efectos de la vista previa (`None` si el worktree no es sparse).
pub fn current_dirs(state: &SparseState) -> Option<&[String]> {
    state.sparse.then_some(state.paths.as_slice())
}

/// Error cuando el cambio deja fuera archivos con cambios y no se ha confirmado.
pub fn check_sparse_confirmation(preview: &SparsePreviewDto, confirmed: bool) -> AppResult<()> {
    if preview.at_risk.is_empty() || confirmed {
        return Ok(());
    }
    let n = preview.at_risk.len();
    let sample = preview
        .at_risk
        .iter()
        .take(3)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    Err(DomainError::new(
        "sparse.dirty-paths",
        format!(
            "Hay {n} archivo(s) con cambios sin commit fuera del nuevo conjunto ({sample}). \
             Confirma para continuar: git los dejará en disco."
        ),
    ))
}

/// Solo se gestionan conjuntos cono: un sparse con patrones libres se rechaza.
pub fn ensure_cone(state: &SparseState) -> AppResult<()> {
    if state.sparse && !state.cone {
        return Err(DomainError::new(
            "sparse.non-cone",
            "Este worktree usa patrones sparse no cono; Arka solo gestiona carpetas (modo cono)",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn f_40_valida_y_normaliza_carpetas_cono() {
        assert_eq!(validate_cone_dir(" apps/web/ ").unwrap(), "apps/web");
        assert_eq!(validate_cone_dir("apps\\api").unwrap(), "apps/api");
        for bad in [
            "", "/", "/abs", "C:/x", "-x", "a/*", "!a", "#a", "a/../b", "./a", "a//b", "a?",
        ] {
            let e = validate_cone_dir(bad).unwrap_err();
            assert_eq!(e.code, "sparse.invalid-path", "{bad}");
        }
        assert_eq!(
            validate_cone_dirs(&v(&["libs", "apps/web/", "libs"])).unwrap(),
            v(&["apps/web", "libs"])
        );
    }

    #[test]
    fn f_40_parsea_lista_filtro_y_status() {
        assert_eq!(
            parse_sparse_list("apps/web\nlibs/\n\n"),
            v(&["apps/web", "libs"])
        );
        assert_eq!(
            parse_partial_filter("remote.origin.partialclonefilter blob:none\n"),
            Some(("origin".into(), "blob:none".into()))
        );
        assert_eq!(
            parse_partial_filter("remote.up.stream.partialclonefilter tree:0"),
            Some(("up.stream".into(), "tree:0".into()))
        );
        assert_eq!(parse_partial_filter(""), None);
        assert_eq!(
            parse_status_z_paths(" M libs/c\0R  new/x\0old/x\0?? docs/n.md\0"),
            v(&["libs/c", "new/x", "docs/n.md"])
        );
    }

    #[test]
    fn f_40_modo_del_worktree() {
        assert_eq!(checkout_mode(false, false), CheckoutModeDto::Full);
        assert_eq!(checkout_mode(true, false), CheckoutModeDto::Partial);
        assert_eq!(checkout_mode(false, true), CheckoutModeDto::Sparse);
        assert_eq!(checkout_mode(true, true), CheckoutModeDto::PartialSparse);
        let dto = build_sparse_dto(
            SparseState {
                sparse: false,
                cone: false,
                partial: Some(("origin".into(), "blob:none".into())),
                paths: v(&["ignorado"]),
            },
            v(&["apps"]),
        );
        assert_eq!(dto.mode, CheckoutModeDto::Partial);
        assert_eq!(dto.partial_remote.as_deref(), Some("origin"));
        assert!(dto.paths.is_empty());
    }

    #[test]
    fn f_40_cobertura_cono_incluye_raiz_y_padres() {
        let dirs = v(&["apps/web"]);
        let d = Some(dirs.as_slice());
        assert!(cone_covers(d, "README.md"));
        assert!(cone_covers(d, "apps/web/src/main.rs"));
        assert!(cone_covers(d, "apps/top.txt"), "archivos sueltos del padre");
        assert!(!cone_covers(d, "apps/api/x"));
        assert!(!cone_covers(d, "libs/c"));
        assert!(!cone_covers(d, "apps/webapp/x"));
        assert!(cone_covers(None, "libs/c"));
    }

    #[test]
    fn f_40_vista_previa_de_quitar_una_ruta_con_cambios() {
        let top = v(&["apps", "docs", "libs"]);
        let current = v(&["apps/web", "libs"]);
        let next = v(&["apps/web"]);
        let p = plan_sparse_change(
            Some(&current),
            Some(&next),
            &top,
            &v(&["libs/c", "apps/web/a", "docs/fuera"]),
        );
        assert_eq!(p.disappear, v(&["libs"]));
        assert!(p.appear.is_empty());
        assert_eq!(p.at_risk, v(&["libs/c"]));
        assert_eq!(
            check_sparse_confirmation(&p, false).unwrap_err().code,
            "sparse.dirty-paths"
        );
        assert!(check_sparse_confirmation(&p, true).is_ok());
    }

    #[test]
    fn f_40_vista_previa_de_activar_y_desactivar() {
        let top = v(&["apps", "libs"]);
        let empty: Vec<String> = Vec::new();
        let enable = plan_sparse_change(None, Some(&empty), &top, &v(&["README", "libs/c"]));
        assert_eq!(enable.disappear, top);
        assert_eq!(enable.at_risk, v(&["libs/c"]));
        let current = v(&["apps"]);
        let disable = plan_sparse_change(Some(&current), None, &top, &v(&["libs/c"]));
        assert_eq!(disable.appear, v(&["libs"]));
        assert!(disable.at_risk.is_empty());
        assert!(check_sparse_confirmation(&disable, false).is_ok());
    }

    #[test]
    fn f_40_rechaza_patrones_no_cono() {
        let state = SparseState {
            sparse: true,
            cone: false,
            ..Default::default()
        };
        assert_eq!(ensure_cone(&state).unwrap_err().code, "sparse.non-cone");
        assert!(ensure_cone(&SparseState::default()).is_ok());
        assert_eq!(current_dirs(&SparseState::default()), None);
    }
}
