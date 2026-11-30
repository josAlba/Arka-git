//! Agregado inmutable `RecentRepositories` (F-01.5).

use serde::{Deserialize, Serialize};

pub const MAX_RECENTS: usize = 20;

/// Entrada persistida de recientes (JSON camelCase, compatible con la versión TypeScript).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentRepository {
    pub path: String,
    pub name: String,
    pub last_opened_at: String,
    #[serde(default)]
    pub favorite: bool,
}

/// Favoritos primero, luego por último acceso; como máximo `MAX_RECENTS` no favoritos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecentRepositories {
    items: Vec<RecentRepository>,
}

impl RecentRepositories {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn from_snapshot(items: Vec<RecentRepository>) -> Self {
        Self::normalized(items)
    }

    pub fn touch(&self, path: &str, name: &str, at: &str) -> Self {
        let favorite = self.find(path).is_some_and(|i| i.favorite);
        let mut items: Vec<_> = self
            .items
            .iter()
            .filter(|i| i.path != path)
            .cloned()
            .collect();
        items.push(RecentRepository {
            path: path.to_string(),
            name: name.to_string(),
            last_opened_at: at.to_string(),
            favorite,
        });
        Self::normalized(items)
    }

    pub fn toggle_favorite(&self, path: &str) -> Self {
        let items = self
            .items
            .iter()
            .map(|i| {
                if i.path == path {
                    RecentRepository {
                        favorite: !i.favorite,
                        ..i.clone()
                    }
                } else {
                    i.clone()
                }
            })
            .collect();
        Self::normalized(items)
    }

    pub fn remove(&self, path: &str) -> Self {
        Self {
            items: self
                .items
                .iter()
                .filter(|i| i.path != path)
                .cloned()
                .collect(),
        }
    }

    pub fn has(&self, path: &str) -> bool {
        self.find(path).is_some()
    }

    pub fn find(&self, path: &str) -> Option<&RecentRepository> {
        self.items.iter().find(|i| i.path == path)
    }

    pub fn list(&self) -> &[RecentRepository] {
        &self.items
    }

    pub fn to_snapshot(&self) -> Vec<RecentRepository> {
        self.items.clone()
    }

    fn normalized(mut items: Vec<RecentRepository>) -> Self {
        items.sort_by(|a, b| {
            b.favorite
                .cmp(&a.favorite)
                .then_with(|| b.last_opened_at.cmp(&a.last_opened_at))
        });
        let (favorites, others): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| i.favorite);
        Self {
            items: favorites
                .into_iter()
                .chain(others.into_iter().take(MAX_RECENTS))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(d: u32) -> String {
        format!("2026-01-{d:02}T00:00:00.000Z")
    }

    fn paths(r: &RecentRepositories) -> Vec<&str> {
        r.list().iter().map(|x| x.path.as_str()).collect()
    }

    #[test]
    fn f_01_5_anade_y_ordena_por_ultimo_acceso() {
        let r = RecentRepositories::empty()
            .touch("/a", "a", &at(1))
            .touch("/b", "b", &at(2));
        assert_eq!(paths(&r), ["/b", "/a"]);
        assert!(r.has("/a") && !r.has("/z"));
    }

    #[test]
    fn f_01_5_no_duplica_rutas_actualiza_la_fecha() {
        let r = RecentRepositories::empty()
            .touch("/a", "a", &at(1))
            .touch("/b", "b", &at(2))
            .touch("/a", "a", &at(3));
        assert_eq!(paths(&r), ["/a", "/b"]);
        assert_eq!(r.find("/a").unwrap().last_opened_at, at(3));
    }

    #[test]
    fn f_01_5_favoritos_primero_y_se_conservan_al_volver_a_abrir() {
        let r = RecentRepositories::empty()
            .touch("/a", "a", &at(1))
            .touch("/b", "b", &at(2))
            .toggle_favorite("/a");
        assert_eq!(paths(&r), ["/a", "/b"]);
        assert!(r.list()[0].favorite);
        assert!(r.touch("/a", "a", &at(5)).find("/a").unwrap().favorite);
    }

    #[test]
    fn f_01_5_maximo_20_no_favoritos_y_los_favoritos_no_se_expulsan() {
        let mut r = RecentRepositories::empty()
            .touch("/fav", "fav", &at(1))
            .toggle_favorite("/fav");
        for i in 1..=25 {
            r = r.touch(
                &format!("/r{i}"),
                &format!("r{i}"),
                &format!("2026-02-{i:02}"),
            );
        }
        assert_eq!(r.list().iter().filter(|x| !x.favorite).count(), 20);
        assert!(r.has("/fav"));
        assert!(!r.has("/r1"));
    }

    #[test]
    fn f_01_5_remove_quita_la_entrada() {
        assert!(
            RecentRepositories::empty()
                .touch("/a", "a", &at(1))
                .remove("/a")
                .list()
                .is_empty()
        );
    }

    #[test]
    fn f_01_5_se_reconstruye_desde_un_snapshot() {
        let snap = RecentRepositories::empty()
            .touch("/a", "a", &at(1))
            .touch("/b", "b", &at(2))
            .to_snapshot();
        let reversed: Vec<_> = snap.into_iter().rev().collect();
        assert_eq!(
            paths(&RecentRepositories::from_snapshot(reversed)),
            ["/b", "/a"]
        );
    }

    #[test]
    fn f_01_5_el_snapshot_se_serializa_en_camel_case() {
        let json = serde_json::to_string(
            &RecentRepositories::empty()
                .touch("/a", "a", &at(1))
                .to_snapshot(),
        )
        .unwrap();
        assert_eq!(
            json,
            r#"[{"path":"/a","name":"a","lastOpenedAt":"2026-01-01T00:00:00.000Z","favorite":false}]"#
        );
    }
}
