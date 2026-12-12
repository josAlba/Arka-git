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

/// #332: huella de todo lo que pinta el Historial además de los commits: ramas locales
/// (con la actual), remotas y tags.
pub fn refs_fingerprint(branches: &BranchesDto) -> Vec<(String, String)> {
    let mut refs = fetch_fingerprint(branches);
    refs.extend(branches.local.iter().map(|b| {
        let mark = if b.is_current { "*" } else { "" };
        (format!("{}{mark}", b.name), b.head.clone())
    }));
    refs.sort();
    refs
}

/// #332: tras un refresco ligero (foco de ventana), `true` si las referencias cambiaron por
/// fuera (commit o checkout en una terminal) y el Historial debe recargarse. Sin huella previa
/// no hay nada que comparar: la carga inicial ya lo pintó.
pub fn refs_changed(before: Option<&BranchesDto>, after: &BranchesDto) -> bool {
    before.is_some_and(|before| refs_fingerprint(before) != refs_fingerprint(after))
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

    fn local(name: &str, head: &str, current: bool) -> BranchDto {
        BranchDto {
            name: format!("refs/heads/{name}"),
            short_name: name.into(),
            kind: BranchKind::Local,
            remote: None,
            head: head.into(),
            is_current: current,
            upstream: None,
            ahead: 0,
            behind: 0,
            counterpart: false,
        }
    }

    fn with_local(local: Vec<BranchDto>) -> BranchesDto {
        BranchesDto {
            local,
            ..refs(vec![], vec![])
        }
    }

    #[test]
    fn f_02_1_recuperar_el_foco_sin_cambios_en_refs_no_recarga_el_historial() {
        let before = with_local(vec![local("main", "a1", true)]);
        let after = with_local(vec![local("main", "a1", true)]);
        assert!(!refs_changed(Some(&before), &after));
    }

    #[test]
    fn f_02_1_un_commit_externo_en_la_rama_local_recarga_el_historial() {
        let before = with_local(vec![local("main", "a1", true)]);
        let after = with_local(vec![local("main", "a2", true)]);
        assert!(refs_changed(Some(&before), &after));
    }

    #[test]
    fn f_02_1_un_checkout_externo_recarga_el_historial() {
        let before = with_local(vec![local("main", "a1", true), local("dev", "b1", false)]);
        let after = with_local(vec![local("main", "a1", false), local("dev", "b1", true)]);
        assert!(refs_changed(Some(&before), &after));
    }

    #[test]
    fn f_02_1_remotas_y_tags_tambien_cuentan_y_sin_huella_previa_no_se_recarga() {
        let before = refs(vec![remote("origin/main", "a1")], vec![]);
        let after = refs(vec![remote("origin/main", "a1")], vec![tag("v1", "a1")]);
        assert!(refs_changed(Some(&before), &after));
        // Sin datos previos no hay con qué comparar: el historial ya se cargó al montar.
        assert!(!refs_changed(None, &after));
    }
}
