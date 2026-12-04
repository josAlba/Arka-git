//! Colores estables por worktree (F-16.6).
//!
//! La paleta de 8 colores vive en el sistema de diseño (`--lane-0..7`). Aquí solo se guarda el
//! índice estable por ruta de worktree y las reglas puras de asignación y normalización.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Número de colores de la paleta compartida con los carriles del grafo.
pub const WORKTREE_PALETTE_SIZE: u8 = 8;

/// Normaliza cualquier índice al rango `0..WORKTREE_PALETTE_SIZE` (también negativos).
pub fn normalize_color(index: i64) -> u8 {
    index.rem_euclid(i64::from(WORKTREE_PALETTE_SIZE)) as u8
}

/// Primer color de la paleta sin usar. Si todos están ocupados, reutiliza el menos usado
/// (empate: el índice más bajo) para que la asignación siga siendo determinista.
pub fn first_free_color(used: &[u8]) -> u8 {
    let used: Vec<u8> = used
        .iter()
        .map(|i| normalize_color(i64::from(*i)))
        .collect();
    (0..WORKTREE_PALETTE_SIZE)
        .find(|candidate| !used.contains(candidate))
        .unwrap_or_else(|| {
            (0..WORKTREE_PALETTE_SIZE)
                .min_by_key(|candidate| used.iter().filter(|c| *c == candidate).count())
                .unwrap_or(0)
        })
}

/// Asignaciones persistentes `ruta de worktree → índice de color`.
///
/// Se guarda el índice como `i64` para poder normalizar documentos antiguos o corruptos sin
/// perder el resto de asignaciones. La lectura pública siempre devuelve `0..8`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WorktreeColors {
    assignments: BTreeMap<String, i64>,
}

/// Color resuelto para una ruta y si ya estaba persistido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedColor {
    pub color: u8,
    pub persisted: bool,
}

impl WorktreeColors {
    /// Color persistido para una ruta (normalizado de forma segura).
    pub fn color_of(&self, path: &str) -> Option<u8> {
        self.assignments
            .get(path)
            .map(|index| normalize_color(*index))
    }

    /// Asigna un color editable a una ruta y devuelve el índice ya normalizado.
    pub fn set(&mut self, path: &str, color: i64) -> u8 {
        let color = normalize_color(color);
        self.assignments.insert(path.to_string(), i64::from(color));
        color
    }

    /// Resuelve, sin guardar, el color de cada ruta en orden. Las rutas sin color reciben el
    /// primer índice libre teniendo en cuenta las asignaciones persistidas y las anteriores de
    /// esta misma lista.
    pub fn resolve(&self, paths: &[String]) -> Vec<ResolvedColor> {
        let mut used: Vec<u8> = self
            .assignments
            .values()
            .map(|index| normalize_color(*index))
            .collect();
        paths
            .iter()
            .map(|path| match self.color_of(path) {
                Some(color) => ResolvedColor {
                    color,
                    persisted: true,
                },
                None => {
                    let color = first_free_color(&used);
                    used.push(color);
                    ResolvedColor {
                        color,
                        persisted: false,
                    }
                }
            })
            .collect()
    }

    /// Persiste de forma idempotente los colores que falten, en el orden recibido.
    /// Devuelve `true` si hubo algún cambio que guardar.
    pub fn assign_defaults(&mut self, paths: &[String]) -> bool {
        let mut changed = false;
        let mut used: Vec<u8> = Vec::with_capacity(self.assignments.len());
        for index in self.assignments.values_mut() {
            let normalized = normalize_color(*index);
            if *index != i64::from(normalized) {
                *index = i64::from(normalized);
                changed = true;
            }
            used.push(normalized);
        }
        for path in paths {
            if self.assignments.contains_key(path) {
                continue;
            }
            let color = first_free_color(&used);
            self.assignments.insert(path.clone(), i64::from(color));
            used.push(color);
            changed = true;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|p| (*p).to_string()).collect()
    }

    #[test]
    fn f_16_6_normaliza_indices_fuera_de_rango() {
        assert_eq!(normalize_color(0), 0);
        assert_eq!(normalize_color(7), 7);
        assert_eq!(normalize_color(8), 0);
        assert_eq!(normalize_color(9), 1);
        assert_eq!(normalize_color(255), 7);
        assert_eq!(normalize_color(-1), 7);
    }

    #[test]
    fn f_16_6_primer_libre_por_orden_y_estable_al_repetir() {
        let colors = WorktreeColors::default();
        let list = paths(&["/repo", "/repo-wt", "/repo-wt-2"]);
        assert_eq!(
            colors.resolve(&list),
            vec![
                ResolvedColor {
                    color: 0,
                    persisted: false
                },
                ResolvedColor {
                    color: 1,
                    persisted: false
                },
                ResolvedColor {
                    color: 2,
                    persisted: false
                }
            ]
        );
        // Resolver es idempotente y no muta el documento.
        assert_eq!(colors.resolve(&list), colors.resolve(&list));
        assert_eq!(colors.color_of("/repo"), None);
    }

    #[test]
    fn f_16_6_persiste_el_default_y_lo_mantiene_al_reiniciar() {
        let mut colors = WorktreeColors::default();
        let list = paths(&["/repo", "/repo-wt"]);
        assert!(colors.assign_defaults(&list));
        assert!(
            !colors.assign_defaults(&list),
            "la segunda vez no cambia nada"
        );
        assert_eq!(colors.color_of("/repo"), Some(0));
        assert_eq!(colors.color_of("/repo-wt"), Some(1));
        // Simula el reinicio: el documento guardado se vuelve a cargar.
        let reloaded: WorktreeColors =
            serde_json::from_str(&serde_json::to_string(&colors).unwrap()).unwrap();
        assert_eq!(reloaded, colors);
        assert_eq!(
            reloaded.resolve(&list),
            vec![
                ResolvedColor {
                    color: 0,
                    persisted: true
                },
                ResolvedColor {
                    color: 1,
                    persisted: true
                }
            ]
        );
    }

    #[test]
    fn f_16_6_un_color_editado_no_se_pisa_al_asignar_defaults() {
        let mut colors = WorktreeColors::default();
        colors.set("/repo", 5);
        colors.assign_defaults(&paths(&["/repo", "/repo-wt"]));
        assert_eq!(colors.color_of("/repo"), Some(5));
        assert_eq!(colors.color_of("/repo-wt"), Some(0), "el 0 sigue libre");
        assert_eq!(
            colors.set("/repo-wt", 5),
            5,
            "el selector puede repetir color"
        );
        assert_eq!(colors.color_of("/repo-wt"), Some(5));
    }

    #[test]
    fn f_16_6_con_mas_de_ocho_worktrees_reutiliza_el_menos_usado() {
        let mut colors = WorktreeColors::default();
        let list = paths(&[
            "/w0", "/w1", "/w2", "/w3", "/w4", "/w5", "/w6", "/w7", "/w8",
        ]);
        colors.assign_defaults(&list);
        let used: Vec<u8> = list.iter().filter_map(|p| colors.color_of(p)).collect();
        assert_eq!(used.len(), 9);
        assert!(used.iter().all(|c| *c < WORKTREE_PALETTE_SIZE));
        assert_eq!(used[8], 0, "el menos usado es el primero");
        assert_eq!(first_free_color(&[0, 1, 2, 3, 4, 5, 6, 7]), 0);
    }

    #[test]
    fn f_16_6_normaliza_valores_antiguos_al_asignar() {
        let mut colors: WorktreeColors = serde_json::from_str(r#"{"/repo": 42}"#).unwrap();
        assert_eq!(colors.color_of("/repo"), Some(2));
        assert!(colors.assign_defaults(&paths(&["/repo"])));
        assert_eq!(colors.color_of("/repo"), Some(2));
        let json = serde_json::to_value(&colors).unwrap();
        assert_eq!(json["/repo"], 2);
    }
}
