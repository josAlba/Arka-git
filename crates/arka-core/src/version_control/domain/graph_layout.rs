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

/// Carril libre más cercano a `near` (a igual distancia, el de la izquierda); si no hay
/// ninguno libre, uno nuevo al final (#374: reutiliza sin cruzar media pantalla).
fn nearest_free(active: &Lanes, near: usize) -> usize {
    active
        .iter()
        .enumerate()
        .filter(|(_, h)| h.is_none())
        .map(|(i, _)| i)
        .min_by_key(|&i| (i.abs_diff(near), i))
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

/// Estado incremental del layout: conserva los carriles activos y las filas ya calculadas.
///
/// Permite añadir una página nueva sin volver a recorrer el historial anterior (F-02.1,
/// NFR de fluidez con 50 000 commits). `layout_graph` es un envoltorio sobre este estado.
#[derive(Debug, Default)]
pub struct GraphLayout {
    active: Lanes,
    rows: Vec<GraphRowLayout>,
}

impl GraphLayout {
    pub fn new() -> Self {
        Self::default()
    }

    /// Añade un commit (debe ser posterior en orden topológico a los ya añadidos).
    pub fn push(&mut self, commit: &GraphCommitInput) {
        push_row(&mut self.active, &mut self.rows, commit);
    }

    /// Añade una página de commits conservando el estado anterior.
    pub fn extend<'a>(&mut self, commits: impl IntoIterator<Item = &'a GraphCommitInput>) {
        for commit in commits {
            self.push(commit);
        }
    }

    pub fn rows(&self) -> &[GraphRowLayout] {
        &self.rows
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

fn push_row(active: &mut Lanes, rows: &mut Vec<GraphRowLayout>, commit: &GraphCommitInput) {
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
        .unwrap_or_else(|| first_free(active));
    if incoming.is_empty() {
        set_lane(active, lane, Some(commit.hash.clone()));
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
            // #374: si otro carril ya espera al mismo padre, las dos líneas se unen aquí, en la
            // fila del nodo, en vez de bajar en paralelo hasta el padre. Gana el índice menor.
            match active
                .iter()
                .position(|h| h.as_deref() == Some(first.as_str()))
            {
                Some(t) if t < lane => {
                    active[lane] = None;
                    edges.push(edge(lane, t, EdgeKind::Fork));
                }
                Some(t) => {
                    active[t] = None;
                    edges.retain(|e| !(e.from as usize == t && e.to as usize == t));
                    active[lane] = Some(first.clone());
                    edges.push(edge(lane, lane, EdgeKind::Straight));
                    edges.push(edge(t, lane, EdgeKind::Fork));
                }
                None => {
                    active[lane] = Some(first.clone());
                    edges.push(edge(lane, lane, EdgeKind::Straight));
                }
            }
            for p in others {
                let target = match active.iter().position(|h| h.as_deref() == Some(p.as_str())) {
                    Some(t) => t,
                    None => {
                        let t = nearest_free(active, lane);
                        set_lane(active, t, Some(p.clone()));
                        t
                    }
                };
                edges.push(edge(lane, target, EdgeKind::Merge));
            }
        }
    }

    trim_tail(active);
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

pub fn layout_graph(commits: &[GraphCommitInput]) -> Vec<GraphRowLayout> {
    let mut state = GraphLayout::new();
    state.extend(commits);
    state.rows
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
        // #374: la rama se une al carril que ya espera a `a` en su propia fila.
        assert_eq!(rows[3].lanes_before, 1);
        assert_eq!(rows[3].incoming, [0]);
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

    #[test]
    fn f_02_1_layout_incremental_por_paginas_equivale_al_completo() {
        let commits = [
            c("m", &["b", "f"]),
            c("x", &["a"]),
            c("b", &["a"]),
            c("f", &["a"]),
            c("y", &["a"]),
            c("a", &[]),
        ];
        let full = layout_graph(&commits);
        let mut state = GraphLayout::new();
        for chunk in commits.chunks(2) {
            state.extend(chunk);
        }
        assert_eq!(state.rows(), full.as_slice());
        assert_eq!(state.len(), commits.len());
    }

    #[test]
    fn f_02_1_layout_incremental_solo_calcula_lo_nuevo() {
        let mut state = GraphLayout::new();
        for i in 0..10 {
            state.push(&c(&format!("c{i}"), &[&format!("c{}", i + 1)]));
        }
        let seen = state.rows().len();
        let mut page = Vec::new();
        for i in 10..13 {
            let commit = c(&format!("c{i}"), &[&format!("c{}", i + 1)]);
            state.push(&commit);
            page.push(commit);
        }
        // El estado conserva el prefijo y solo añade las filas de la página.
        assert_eq!(state.len(), 13);
        assert_eq!(state.rows().len(), seen + page.len());
        assert_eq!(state.rows()[12].hash, "c12");
    }

    /// Escenario de la issue #374: `n` ramas creadas desde `a` y fusionadas una tras otra en
    /// la línea principal (orden topológico de `git log --topo-order`).
    fn ramas_desde_un_commit(n: usize) -> Vec<GraphCommitInput> {
        let mut commits = Vec::new();
        for k in (1..=n).rev() {
            let prev = if k == 1 {
                "a".to_string()
            } else {
                format!("m{}", k - 1)
            };
            let branch = format!("b{k}");
            commits.push(c(&format!("m{k}"), &[&prev, &branch]));
            commits.push(c(&branch, &["a"]));
        }
        commits.push(c("a", &[]));
        commits
    }

    #[test]
    fn i374_ocho_ramas_desde_un_commit_no_abren_un_abanico() {
        let rows = layout_graph(&ramas_desde_un_commit(8));
        let max_width = rows.iter().map(|r| r.width).max().unwrap();
        assert!(max_width <= 3, "ancho {max_width}: {rows:#?}");
        // La línea principal se queda en el carril 0.
        assert!(
            rows.iter()
                .filter(|r| r.hash.starts_with('m') || r.hash == "a")
                .all(|r| r.lane == 0)
        );
    }

    #[test]
    fn i374_una_rama_cuyo_padre_ya_tiene_carril_se_une_a_el_en_su_fila() {
        let rows = layout_graph(&[c("x", &["a"]), c("y", &["a"]), c("a", &[])]);
        assert_eq!(lanes(&rows), [0, 1, 0]);
        assert_eq!(
            rows[1].edges,
            [e(0, 0, EdgeKind::Straight), e(1, 0, EdgeKind::Fork)]
        );
        // Al llegar al padre ya solo queda un carril esperándolo.
        assert_eq!(rows[2].incoming, [0]);
        assert_eq!(rows[2].lanes_before, 1);
    }

    #[test]
    fn i374_si_el_carril_existente_esta_a_la_derecha_se_curva_hacia_el_nodo() {
        // `y` (carril 1) espera a `a`; `x` aparece después en el carril 0 con el mismo padre:
        // el carril de la derecha se une al de `x` y la línea sigue por el de índice menor.
        let rows = layout_graph(&[
            c("t", &["x", "y"]),
            c("y", &["a"]),
            c("x", &["a"]),
            c("a", &[]),
        ]);
        assert_eq!(lanes(&rows), [0, 1, 0, 0]);
        assert_eq!(
            rows[2].edges,
            [e(0, 0, EdgeKind::Straight), e(1, 0, EdgeKind::Fork)]
        );
        assert_eq!(rows[3].width, 1);
    }

    #[test]
    fn i374_el_padre_de_un_merge_usa_el_carril_libre_mas_cercano() {
        // Carriles: 0 = p0, 1 libre, 2 = p2, 3 libre (por `p1` y `p3`), 4 = nodo de merge.
        let rows = layout_graph(&[
            c("h0", &["p0"]),
            c("h1", &["p1"]),
            c("h2", &["p2"]),
            c("h3", &["p3"]),
            c("h4", &["p4"]),
            c("p1", &[]),
            c("p3", &[]),
            c("p4", &["q", "r"]),
        ]);
        assert_eq!(rows[7].lane, 4);
        assert!(
            rows[7].edges.contains(&e(4, 3, EdgeKind::Merge)),
            "{:?}",
            rows[7].edges
        );
    }

    #[test]
    fn i374_el_layout_compacto_por_paginas_equivale_al_completo() {
        let commits = ramas_desde_un_commit(8);
        let full = layout_graph(&commits);
        for size in [1, 3, 5] {
            let mut state = GraphLayout::new();
            for chunk in commits.chunks(size) {
                state.extend(chunk);
            }
            assert_eq!(state.rows(), full.as_slice(), "páginas de {size}");
        }
    }
}
