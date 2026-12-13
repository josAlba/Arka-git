//! #364: stashes en el grafo. Cada stash se dibuja como una etiqueta en la fila de su commit base.

use std::collections::HashMap;

use arka_contract::StashDto;

/// Stashes por commit base, solo para los commits cargados en el grafo, del más reciente
/// (`stash@{0}`) al más antiguo. Un stash sin base o con la base fuera de las páginas cargadas no
/// se dibuja (no se fuerza la paginación).
pub fn stash_markers<'a>(
    stashes: &[StashDto],
    loaded: impl IntoIterator<Item = &'a str>,
) -> HashMap<String, Vec<StashDto>> {
    let loaded: std::collections::HashSet<&str> = loaded.into_iter().collect();
    let mut out: HashMap<String, Vec<StashDto>> = HashMap::new();
    for stash in stashes {
        if let Some(base) = stash.base.as_deref().filter(|b| loaded.contains(b)) {
            out.entry(base.to_string()).or_default().push(stash.clone());
        }
    }
    for list in out.values_mut() {
        list.sort_by_key(|s| s.index);
    }
    out
}

/// Stash cuyo commit es `hash` (para mostrar sus acciones al seleccionarlo).
pub fn stash_by_commit<'a>(stashes: &'a [StashDto], hash: &str) -> Option<&'a StashDto> {
    stashes.iter().find(|s| s.commit == hash)
}

/// Fila del grafo que representa `hash`: la base si `hash` es el commit de un stash (el stash
/// no tiene fila propia), si no el propio `hash`.
pub fn graph_row_for(stashes: &[StashDto], hash: &str) -> String {
    stash_by_commit(stashes, hash)
        .and_then(|s| s.base.clone())
        .unwrap_or_else(|| hash.to_string())
}

/// Rótulo de la etiqueta: `stash@{n}`.
pub fn stash_ref(stash: &StashDto) -> String {
    format!("stash@{{{}}}", stash.index)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stash(index: u32, commit: &str, base: Option<&str>) -> StashDto {
        StashDto {
            index,
            commit: commit.into(),
            message: format!("wip {index}"),
            branch: Some("main".into()),
            date: "2026-12-13T10:00:00Z".into(),
            base: base.map(str::to_string),
        }
    }

    #[test]
    fn i364_stashes_land_on_their_loaded_base_commit() {
        let stashes = vec![
            stash(1, "s1", Some("b")),
            stash(0, "s0", Some("b")),
            stash(2, "s2", Some("a")),
        ];
        let got = stash_markers(&stashes, ["a", "b", "c"]);
        let on_b: Vec<u32> = got["b"].iter().map(|s| s.index).collect();
        assert_eq!(on_b, vec![0, 1], "del más reciente al más antiguo");
        assert_eq!(got["a"][0].commit, "s2");
        assert!(!got.contains_key("c"));
    }

    #[test]
    fn i364_without_base_or_with_base_not_loaded_nothing_is_drawn() {
        let stashes = vec![stash(0, "s0", None), stash(1, "s1", Some("lejos"))];
        assert!(stash_markers(&stashes, ["a"]).is_empty());
    }

    #[test]
    fn i364_find_stash_by_its_commit() {
        let stashes = vec![stash(0, "s0", Some("a")), stash(1, "s1", Some("a"))];
        assert_eq!(stash_by_commit(&stashes, "s1").map(|s| s.index), Some(1));
        assert!(stash_by_commit(&stashes, "a").is_none());
    }

    #[test]
    fn i364_a_selected_stash_highlights_its_base_row() {
        let stashes = vec![stash(0, "s0", Some("base")), stash(1, "s1", None)];
        assert_eq!(graph_row_for(&stashes, "s0"), "base");
        assert_eq!(
            graph_row_for(&stashes, "s1"),
            "s1",
            "sin base se queda como está"
        );
        assert_eq!(graph_row_for(&stashes, "otro"), "otro");
    }

    #[test]
    fn i364_ref_label() {
        assert_eq!(stash_ref(&stash(3, "x", None)), "stash@{3}");
    }
}
