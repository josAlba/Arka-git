//! Medición reproducible del historial con 50 000 commits (issue #57, NFR de fluidez).
//!
//! Los umbrales son **amplios y documentados**: no miden una máquina concreta, solo detectan
//! una regresión algorítmica (volver a recalcular el prefijo completo en cada página).
//!
//! Referencia en debug sobre esta máquina (Ryzen/Apple-class, `cargo test`):
//! - antes: 125 páginas recalculando el prefijo con `layout_graph` = 2,49 s.
//! - antes: `layout_graph` completo de 50 000 = 34 ms.
//! - después: 125 páginas incrementales ≈ 15-40 ms (una sola pasada sobre 50 000 filas).

use std::time::{Duration, Instant};

use arka_contract::GraphEdgeDto;
use arka_core::version_control::domain::{GraphCommitInput, GraphLayout, layout_graph};

const N: usize = 50_000;
const PAGE: usize = 400;
/// Umbral amplio: el trabajo real ronda decenas de ms; esto solo caza O(n²).
const BUDGET: Duration = Duration::from_secs(2);

fn hash(i: usize) -> String {
    format!("{i:040x}")
}

/// Historial sintético con una rama lateral cada 50 commits para ejercitar varios carriles.
fn history(n: usize) -> Vec<GraphCommitInput> {
    (0..n)
        .map(|i| {
            let mut parents = if i + 1 < n {
                vec![hash(i + 1)]
            } else {
                Vec::new()
            };
            if i % 50 == 0 && i + 10 < n {
                parents.push(hash(i + 10));
            }
            GraphCommitInput {
                hash: hash(i),
                parents,
            }
        })
        .collect()
}

fn lanes(
    rows: &[arka_core::version_control::domain::GraphRowLayout],
) -> Vec<(u32, u32, Vec<GraphEdgeDto>, u32)> {
    rows.iter()
        .map(|r| (r.lane, r.color, r.edges.clone(), r.width))
        .collect()
}

#[test]
fn f_02_1_incremental_50k_pagina_sin_recalcular_el_prefijo() {
    let commits = history(N);
    let mut state = GraphLayout::new();
    let started = Instant::now();
    let mut pages = 0;
    for page in commits.chunks(PAGE) {
        state.extend(page.iter());
        pages += 1;
    }
    let elapsed = started.elapsed();
    eprintln!("incremental {pages} páginas / {N} commits: {elapsed:?}");
    assert_eq!(state.len(), N);
    assert!(
        elapsed < BUDGET,
        "el layout incremental tardó {elapsed:?} (presupuesto {BUDGET:?})"
    );
}

#[test]
fn f_02_1_incremental_50k_coincide_con_el_layout_completo() {
    let commits = history(N);
    let started = Instant::now();
    let full = layout_graph(&commits);
    eprintln!("layout completo {N}: {:?}", started.elapsed());
    assert!(
        started.elapsed() < BUDGET,
        "el layout completo tardó demasiado"
    );

    let mut state = GraphLayout::new();
    for page in commits.chunks(PAGE) {
        state.extend(page.iter());
    }
    assert_eq!(state.rows(), full.as_slice());

    // Una página profunda conserva exactamente los carriles y aristas del cálculo completo.
    let skip = 40_000;
    assert_eq!(
        lanes(&state.rows()[skip..skip + PAGE]),
        lanes(&full[skip..skip + PAGE])
    );
}
