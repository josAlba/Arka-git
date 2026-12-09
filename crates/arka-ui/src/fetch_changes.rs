//! F-08.1: un `git fetch` solo cambia referencias remotas y tags. Si las referencias
//! son las mismas antes y después, no hay nada nuevo y la vista no necesita recargarse.

use arka_contract::BranchesDto;

/// Huella ordenada de lo que un fetch puede modificar: ramas remotas y tags.
pub fn fetch_fingerprint(branches: &BranchesDto) -> Vec<(String, String)> {
    let mut refs: Vec<(String, String)> = branches
        .remote
        .iter()
        .map(|b| (b.name.clone(), b.head.clone()))
        .chain(
            branches
                .tags
                .iter()
                .map(|t| (format!("refs/tags/{}", t.name), t.head.clone())),
        )
        .collect();
    refs.sort();
    refs
}

/// `true` si el fetch trajo (o podó) algo. Sin huella previa se asume que sí.
pub fn fetch_brought_changes(before: Option<&BranchesDto>, after: &BranchesDto) -> bool {
    before.is_none_or(|before| fetch_fingerprint(before) != fetch_fingerprint(after))
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::{BranchDto, BranchKind, TagDto};

    fn remote(name: &str, head: &str) -> BranchDto {
        BranchDto {
            name: format!("refs/remotes/{name}"),
            short_name: name.into(),
            kind: BranchKind::Remote,
            remote: Some("origin".into()),
            head: head.into(),
            is_current: false,
            upstream: None,
            ahead: 0,
            behind: 0,
            counterpart: false,
        }
    }

    fn tag(name: &str, head: &str) -> TagDto {
        TagDto {
            name: name.into(),
            head: head.into(),
        }
    }

    fn refs(remote: Vec<BranchDto>, tags: Vec<TagDto>) -> BranchesDto {
        BranchesDto {
            local: vec![],
            remote,
            tags,
            remotes: vec![],
        }
    }

    #[test]
    fn f08_1_sin_cambios_no_hay_que_recargar() {
        let before = refs(vec![remote("origin/main", "a1")], vec![tag("v1", "a0")]);
        let after = refs(vec![remote("origin/main", "a1")], vec![tag("v1", "a0")]);
        assert!(!fetch_brought_changes(Some(&before), &after));
    }

    #[test]
    fn f08_1_el_orden_no_importa() {
        let before = refs(
            vec![remote("origin/main", "a1"), remote("origin/dev", "b1")],
            vec![],
        );
        let after = refs(
            vec![remote("origin/dev", "b1"), remote("origin/main", "a1")],
            vec![],
        );
        assert!(!fetch_brought_changes(Some(&before), &after));
    }

    #[test]
    fn f08_1_una_rama_remota_que_avanza_es_un_cambio() {
        let before = refs(vec![remote("origin/main", "a1")], vec![]);
        let after = refs(vec![remote("origin/main", "a2")], vec![]);
        assert!(fetch_brought_changes(Some(&before), &after));
    }

    #[test]
    fn f08_1_ramas_nuevas_o_podadas_son_cambios() {
        let before = refs(vec![remote("origin/main", "a1")], vec![]);
        let after = refs(
            vec![remote("origin/main", "a1"), remote("origin/x", "c1")],
            vec![],
        );
        assert!(fetch_brought_changes(Some(&before), &after));
        assert!(fetch_brought_changes(Some(&after), &before));
    }

    #[test]
    fn f08_1_un_tag_nuevo_es_un_cambio() {
        let before = refs(vec![], vec![]);
        let after = refs(vec![], vec![tag("v2", "d1")]);
        assert!(fetch_brought_changes(Some(&before), &after));
    }

    #[test]
    fn f08_1_sin_huella_previa_se_recarga() {
        let after = refs(vec![], vec![]);
        assert!(fetch_brought_changes(None, &after));
    }
}
