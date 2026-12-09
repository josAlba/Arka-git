//! F-33.1: qué se revisa (una PR o una rama frente a su base) y su clave estable de persistencia.

use arka_contract::ReviewTargetDto;

use crate::shared::{AppResult, fail};

/// Revisión validada: refs seguras para git y número de PR positivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewTarget {
    pub base: String,
    pub head: String,
    pub pr: Option<u32>,
}

/// Ref escrita por el usuario: no vacía, sin espacios, sin aspecto de opción ni de rango.
fn safe_ref(raw: &str) -> AppResult<String> {
    let r = raw.trim();
    if r.is_empty()
        || r.starts_with('-')
        || r.contains("..")
        || r.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return fail("review.invalid-ref", format!("Referencia no válida: {raw}"));
    }
    Ok(r.to_string())
}

impl ReviewTarget {
    pub fn parse(dto: &ReviewTargetDto) -> AppResult<Self> {
        if dto.pr == Some(0) {
            return fail("review.invalid-pr", "Número de PR no válido");
        }
        Ok(Self {
            base: safe_ref(&dto.base)?,
            head: safe_ref(&dto.head)?,
            pr: dto.pr,
        })
    }

    /// Clave en `review-state.json`: `pr#12` o `branch:main...feature/x`.
    pub fn key(&self) -> String {
        match self.pr {
            Some(n) => format!("pr#{n}"),
            None => format!("branch:{}...{}", self.base, self.head),
        }
    }

    pub fn to_dto(&self) -> ReviewTargetDto {
        ReviewTargetDto {
            base: self.base.clone(),
            head: self.head.clone(),
            pr: self.pr,
        }
    }
}

/// Ruta relativa de un archivo del diff: no vacía, sin `..`, absoluta ni con aspecto de opción.
pub fn safe_path(raw: &str) -> AppResult<String> {
    let p = raw.trim();
    if p.is_empty()
        || p.starts_with('-')
        || p.starts_with('/')
        || p.contains('\0')
        || p.split('/').any(|seg| seg == "..")
    {
        return fail("review.invalid-path", format!("Ruta no válida: {raw}"));
    }
    Ok(p.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dto(base: &str, head: &str, pr: Option<u32>) -> ReviewTargetDto {
        ReviewTargetDto {
            base: base.into(),
            head: head.into(),
            pr,
        }
    }

    #[test]
    fn f_33_1_la_clave_distingue_prs_y_ramas() {
        let pr = ReviewTarget::parse(&dto("origin/main", "origin/x", Some(12))).unwrap();
        assert_eq!(pr.key(), "pr#12");
        let branch = ReviewTarget::parse(&dto(" main ", "feature/x", None)).unwrap();
        assert_eq!(branch.key(), "branch:main...feature/x");
        assert_eq!(branch.to_dto(), dto("main", "feature/x", None));
    }

    #[test]
    fn f_33_1_rechaza_refs_peligrosas_y_pr_cero() {
        for bad in ["", "-x", "a b", "main..x", "a\nb"] {
            assert_eq!(
                ReviewTarget::parse(&dto(bad, "x", None)).unwrap_err().code,
                "review.invalid-ref",
                "{bad:?}"
            );
        }
        assert_eq!(
            ReviewTarget::parse(&dto("main", "x", Some(0)))
                .unwrap_err()
                .code,
            "review.invalid-pr"
        );
    }

    #[test]
    fn f_33_3_rutas_seguras() {
        assert_eq!(safe_path(" src/a.rs ").unwrap(), "src/a.rs");
        for bad in ["", "-p", "/etc/passwd", "../x", "a/../../x"] {
            assert_eq!(
                safe_path(bad).unwrap_err().code,
                "review.invalid-path",
                "{bad:?}"
            );
        }
    }
}
