//! Servicio de dominio: asigna carriles a commits en orden topológico (hijo antes que padre) (F-02.1).

use arka_contract::{EdgeKind, GraphEdgeDto};

pub const PALETTE_SIZE: u32 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphCommitInput {
    pub hash: String,
    pub parents: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRowLayout {
    pub hash: String,
    pub lane: u32,
    pub color: u32,
    /// Carriles activos al entrar en la fila.
    pub lanes_before: u32,
    /// Carriles que llegan desde arriba y convergen en el nodo.
    pub incoming: Vec<u32>,
    pub edges: Vec<GraphEdgeDto>,
    pub width: u32,
}

/// Carriles activos: cada posición espera al commit indicado (o está libre).
type Lanes = Vec<Option<String>>;

fn first_free(active: &Lanes) -> usize {
    active
        .iter()
        .position(Option::is_none)
        .unwrap_or(active.len())
}

fn set_lane(active: &mut Lanes, i: usize, value: Option<String>) {
    if i >= active.len() {
        active.resize(i + 1, None);
    }
    active[i] = value;
}

fn trim_tail(active: &mut Lanes) {
    while matches!(active.last(), Some(None)) {
        active.pop();
    }
}

fn edge(from: usize, to: usize, kind: EdgeKind) -> GraphEdgeDto {
    GraphEdgeDto {
        from: from as u32,
        to: to as u32,
        kind,
    }
}

fn dedupe(edges: Vec<GraphEdgeDto>) -> Vec<GraphEdgeDto> {
    let mut out: Vec<GraphEdgeDto> = Vec::with_capacity(edges.len());
    for e in edges {
        if !out.contains(&e) {
            out.push(e);
        }
    }
    out
}

pub fn layout_graph(commits: &[GraphCommitInput]) -> Vec<GraphRowLayout> {
    let mut active: Lanes = Vec::new();
    let mut rows: Vec<GraphRowLayout> = Vec::with_capacity(commits.len());

    for commit in commits {
        let lanes_before = active.iter().filter(|x| x.is_some()).count() as u32;
        let incoming: Vec<usize> = active
            .iter()
            .enumerate()
            .filter(|(_, h)| h.as_deref() == Some(commit.hash.as_str()))
            .map(|(i, _)| i)
            .collect();
        let lane = incoming
            .first()
            .copied()
            .unwrap_or_else(|| first_free(&active));
        if incoming.is_empty() {
            set_lane(&mut active, lane, Some(commit.hash.clone()));
        }

        // Los carriles que convergían en este commit se liberan y su tramo anterior se curva hacia el nodo.
        for &i in incoming.iter().filter(|&&i| i != lane) {
            active[i] = None;
            if let Some(prev) = rows.last_mut() {
                for e in prev
                    .edges
                    .iter_mut()
                    .filter(|e| e.from as usize == i && e.to as usize == i)
                {
                    *e = edge(i, lane, EdgeKind::Fork);
                }
            }
        }

        // Carriles pasantes.
        let mut edges: Vec<GraphEdgeDto> = active
            .iter()
            .enumerate()
            .filter(|(i, h)| h.is_some() && *i != lane)
            .map(|(i, _)| edge(i, i, EdgeKind::Straight))
            .collect();

        match commit.parents.split_first() {
            None => active[lane] = None,
            Some((first, others)) => {
                // Varios carriles pueden esperar al mismo padre: al llegar a él, el de índice menor gana.
                active[lane] = Some(first.clone());
                edges.push(edge(lane, lane, EdgeKind::Straight));
                for p in others {
                    let target = match active.iter().position(|h| h.as_deref() == Some(p.as_str()))
                    {
                        Some(t) => t,
                        None => {
                            let t = first_free(&active);
                            set_lane(&mut active, t, Some(p.clone()));
                            t
                        }
                    };
                    edges.push(edge(lane, target, EdgeKind::Merge));
                }
            }
        }

        trim_tail(&mut active);
        let width = edges
            .iter()
            .map(|e| e.from.max(e.to) + 1)
            .fold(lane as u32 + 1, u32::max);
        rows.push(GraphRowLayout {
            hash: commit.hash.clone(),
            lane: lane as u32,
            color: lane as u32 % PALETTE_SIZE,
            lanes_before,
            incoming: incoming.iter().map(|&i| i as u32).collect(),
            edges: dedupe(edges),
            width,
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(hash: &str, parents: &[&str]) -> GraphCommitInput {
        GraphCommitInput {
            hash: hash.into(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
        }
    }

    fn e(from: u32, to: u32, kind: EdgeKind) -> GraphEdgeDto {
        GraphEdgeDto { from, to, kind }
    }

    fn lanes(rows: &[GraphRowLayout]) -> Vec<u32> {
        rows.iter().map(|r| r.lane).collect()
    }

    #[test]
    fn f_02_1_historia_lineal_en_un_unico_carril() {
        let rows = layout_graph(&[c("c", &["b"]), c("b", &["a"]), c("a", &[])]);
        assert_eq!(lanes(&rows), [0, 0, 0]);
        assert_eq!(rows[0].edges, [e(0, 0, EdgeKind::Straight)]);
        assert!(rows[2].edges.is_empty());
    }

    #[test]
    fn f_02_1_una_rama_y_su_merge_usan_dos_carriles() {
        let rows = layout_graph(&[
            c("m", &["b", "f"]),
            c("b", &["a"]),
            c("f", &["a"]),
            c("a", &[]),
        ]);
        assert_eq!(lanes(&rows), [0, 0, 1, 0]);
        assert!(rows[0].edges.contains(&e(0, 0, EdgeKind::Straight)));
        assert!(rows[0].edges.contains(&e(0, 1, EdgeKind::Merge)));
        assert!(rows[2].edges.contains(&e(1, 0, EdgeKind::Fork)));
        assert_eq!(rows[3].lanes_before, 2);
        assert_eq!(rows[3].incoming, [0, 1]);
    }

    #[test]
    fn f_02_1_la_linea_principal_sigue_en_el_carril_0_tras_integrar_una_rama() {
        let rows = layout_graph(&[
            c("p", &["M"]),
            c("M", &["fix", "t"]),
            c("t", &["l"]),
            c("l", &["base"]),
            c("fix", &["base"]),
            c("base", &[]),
        ]);
        assert_eq!(lanes(&rows), [0, 0, 1, 1, 0, 0]);
        assert!(rows[4].edges.contains(&e(1, 0, EdgeKind::Fork)));
    }

    #[test]
    fn f_02_1_dos_cabezas_independientes_ocupan_carriles_distintos() {
        let rows = layout_graph(&[c("x", &["a"]), c("y", &["a"]), c("a", &[])]);
        assert_eq!(lanes(&rows), [0, 1, 0]);
    }

    #[test]
    fn f_02_1_el_color_depende_del_carril_y_es_estable() {
        let rows = layout_graph(&[
            c("m", &["b", "f"]),
            c("b", &["a"]),
            c("f", &["a"]),
            c("a", &[]),
        ]);
        assert_eq!(rows[0].color, 0);
        assert_eq!(rows[2].color, 1);
        assert_eq!(rows[0].width, 2);
    }

    #[test]
    fn f_02_1_padres_fuera_de_la_pagina_mantienen_el_carril_abierto() {
        let rows = layout_graph(&[c("b", &["a"])]);
        assert_eq!(rows[0].edges, [e(0, 0, EdgeKind::Straight)]);
    }

    #[test]
    fn f_02_1_carriles_pasantes_se_dibujan_como_rectas() {
        let rows = layout_graph(&[c("x", &["a"]), c("y", &["a"]), c("a", &[])]);
        assert!(rows[1].edges.contains(&e(0, 0, EdgeKind::Straight)));
    }

    #[test]
    fn f_02_1_el_color_cicla_en_una_paleta_de_8() {
        let heads: Vec<GraphCommitInput> = (0..9)
            .map(|i| c(&format!("h{i}"), &[&format!("p{i}")]))
            .collect();
        let rows = layout_graph(&heads);
        assert_eq!(rows[8].lane, 8);
        assert_eq!(rows[8].color, 0);
    }
}
