//! F-02.5 (#173): filtros del grafo inmersivo que atenúan en vez de eliminar.
//!
//! `focus_state` decide cómo se pinta cada estación según si coincide con el filtro,
//! si está en la ruta resaltada y el modo de enfoque elegido (`Contexto`, `Atenuado`
//! u `Ocultar`). Lógica pura y sin DOM.

use arka_contract::{GraphFocusModeDto, GraphRowDto, RefKind};

/// Cómo se pinta una estación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusLevel {
    /// Sin filtro activo, o modo Contexto para lo que no coincide.
    Normal,
    /// Coincide con el filtro activo: color pleno y halo.
    Match,
    /// En la ruta del commit seleccionado: se resalta aunque no coincida.
    Route,
    /// No coincide: gris desaturado y transparente.
    Dim,
    /// No coincide y el modo es Ocultar.
    Hidden,
}

impl FocusLevel {
    /// Clase CSS de la estación o la vía.
    pub fn class(self) -> &'static str {
        match self {
            Self::Normal => "is-normal",
            Self::Match => "is-match",
            Self::Route => "is-route",
            Self::Dim => "is-dim",
            Self::Hidden => "is-hidden",
        }
    }
}

/// Filtros rápidos de mapa.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuickFilters {
    /// Solo commits alcanzables desde HEAD.
    pub mine: bool,
    pub unpushed: bool,
    pub remote: bool,
    pub worktree: bool,
    pub tag: bool,
}

/// Filtro del mapa (todos los criterios se combinan con «y»).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapFilter {
    /// Mensaje, hash o nombre de rama/tag.
    pub text: String,
    /// Nombre o email del autor.
    pub author: String,
    pub merges_only: bool,
    pub quick: QuickFilters,
    /// Línea aislada (fila del tip).
    pub isolate: Option<usize>,
}

/// Identificador de un chip de filtro activo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipKey {
    Text,
    Author,
    Merges,
    Mine,
    Unpushed,
    Remote,
    Worktree,
    Tag,
    Isolate,
}

impl MapFilter {
    pub fn is_active(&self) -> bool {
        !self.chips().is_empty()
    }

    /// Chips de los criterios activos con su valor (si lo tiene).
    pub fn chips(&self) -> Vec<(ChipKey, String)> {
        let mut out = Vec::new();
        if !self.text.trim().is_empty() {
            out.push((ChipKey::Text, self.text.trim().to_string()));
        }
        if !self.author.trim().is_empty() {
            out.push((ChipKey::Author, self.author.trim().to_string()));
        }
        if self.merges_only {
            out.push((ChipKey::Merges, String::new()));
        }
        let q = &self.quick;
        for (on, key) in [
            (q.mine, ChipKey::Mine),
            (q.unpushed, ChipKey::Unpushed),
            (q.remote, ChipKey::Remote),
            (q.worktree, ChipKey::Worktree),
            (q.tag, ChipKey::Tag),
        ] {
            if on {
                out.push((key, String::new()));
            }
        }
        if self.isolate.is_some() {
            out.push((ChipKey::Isolate, String::new()));
        }
        out
    }

    /// Copia sin el criterio indicado.
    pub fn without(&self, key: ChipKey) -> Self {
        let mut f = self.clone();
        match key {
            ChipKey::Text => f.text.clear(),
            ChipKey::Author => f.author.clear(),
            ChipKey::Merges => f.merges_only = false,
            ChipKey::Mine => f.quick.mine = false,
            ChipKey::Unpushed => f.quick.unpushed = false,
            ChipKey::Remote => f.quick.remote = false,
            ChipKey::Worktree => f.quick.worktree = false,
            ChipKey::Tag => f.quick.tag = false,
            ChipKey::Isolate => f.isolate = None,
        }
        f
    }

    /// Filtro vacío.
    pub fn cleared(&self) -> Self {
        Self::default()
    }
}

/// Datos precalculados que necesitan algunos filtros.
#[derive(Debug, Clone, Copy, Default)]
pub struct MatchCtx<'a> {
    /// Filas alcanzables desde HEAD («Solo mi rama»).
    pub mine: Option<&'a [bool]>,
    /// Filas de la línea aislada.
    pub line: Option<&'a [bool]>,
}

fn contains_ci(haystack: &str, needle_lower: &str) -> bool {
    haystack.to_lowercase().contains(needle_lower)
}

/// ¿Coincide la fila `i` con el filtro?
pub fn row_matches(row: &GraphRowDto, i: usize, f: &MapFilter, ctx: &MatchCtx) -> bool {
    let text = f.text.trim().to_lowercase();
    if !text.is_empty() {
        let hit = contains_ci(&row.summary, &text)
            || row.hash.starts_with(&text)
            || contains_ci(&row.short_hash, &text)
            || row.refs.iter().any(|r| contains_ci(&r.name, &text));
        if !hit {
            return false;
        }
    }
    let author = f.author.trim().to_lowercase();
    if !author.is_empty()
        && !contains_ci(&row.author_name, &author)
        && !contains_ci(&row.author_email, &author)
    {
        return false;
    }
    if f.merges_only && row.parents.len() < 2 {
        return false;
    }
    let q = &f.quick;
    let flag = |set: Option<&[bool]>| set.and_then(|s| s.get(i).copied()).unwrap_or(false);
    if q.mine && !flag(ctx.mine) {
        return false;
    }
    if q.unpushed && !row.unpushed {
        return false;
    }
    if q.remote && !row.remote_only {
        return false;
    }
    if q.worktree && row.worktrees.is_empty() {
        return false;
    }
    if q.tag && !row.refs.iter().any(|r| r.kind == RefKind::Tag) {
        return false;
    }
    if f.isolate.is_some() && !flag(ctx.line) {
        return false;
    }
    true
}

/// Coincidencias de todas las filas.
pub fn match_list(rows: &[GraphRowDto], f: &MapFilter, ctx: &MatchCtx) -> Vec<bool> {
    if !f.is_active() {
        return vec![true; rows.len()];
    }
    rows.iter()
        .enumerate()
        .map(|(i, r)| row_matches(r, i, f, ctx))
        .collect()
}

/// Nivel de enfoque de una estación.
pub fn focus_state(
    matches: bool,
    filter_active: bool,
    on_route: bool,
    mode: GraphFocusModeDto,
) -> FocusLevel {
    if on_route {
        return FocusLevel::Route;
    }
    if !filter_active {
        return FocusLevel::Normal;
    }
    if matches {
        return FocusLevel::Match;
    }
    match mode {
        GraphFocusModeDto::Context => FocusLevel::Normal,
        GraphFocusModeDto::Dimmed => FocusLevel::Dim,
        GraphFocusModeDto::Hide => FocusLevel::Hidden,
    }
}

/// Siguiente (o anterior) coincidencia, en ciclo.
pub fn next_match(matches: &[bool], from: Option<usize>, forward: bool) -> Option<usize> {
    let n = matches.len();
    if n == 0 {
        return None;
    }
    let start = match (from, forward) {
        (Some(i), true) => i + 1,
        (Some(i), false) => i + n - 1,
        (None, true) => 0,
        (None, false) => n - 1,
    };
    (0..n)
        .map(|k| {
            if forward {
                (start + k) % n
            } else {
                (start + n - k) % n
            }
        })
        .find(|&i| matches[i])
}

/// #338: el detalle que llega tarde solo se aplica si el commit fijado sigue siendo el
/// que se pidió (otro clic o un historial recargado lo invalidan).
pub fn is_current_pin(rows: &[GraphRowDto], pinned: Option<usize>, requested: &str) -> bool {
    pinned
        .and_then(|i| rows.get(i))
        .is_some_and(|row| row.hash == requested)
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::{GraphFocusModeDto, GraphRowDto, RefKind, RefLabelDto, WorktreeChipDto};

    fn row(hash: &str, summary: &str, author: &str, email: &str) -> GraphRowDto {
        GraphRowDto {
            hash: hash.into(),
            short_hash: hash.chars().take(7).collect(),
            parents: vec![],
            summary: summary.into(),
            author_name: author.into(),
            author_email: email.into(),
            date: "2026-12-01T10:00:00Z".into(),
            refs: vec![],
            lane: 0,
            color: 0,
            edges: vec![],
            width: 1,
            worktrees: vec![],
            unpushed: false,
            remote_only: false,
        }
    }

    #[test]
    fn issue_338_detail_only_applies_to_the_commit_still_pinned() {
        let rows = vec![row("aaa", "a", "Ana", "a@x"), row("bbb", "b", "Bea", "b@x")];
        assert!(is_current_pin(&rows, Some(0), "aaa"));
        assert!(!is_current_pin(&rows, Some(1), "aaa"));
        assert!(!is_current_pin(&rows, None, "aaa"));
        assert!(!is_current_pin(&rows, Some(5), "aaa"));
    }

    fn rows() -> Vec<GraphRowDto> {
        let mut a = row("aaa1111", "feat: mapa de metro", "Ana", "ana@x.com");
        a.unpushed = true;
        let mut b = row("bbb2222", "fix: zoom del grafo", "Luis", "luis@y.com");
        b.remote_only = true;
        b.refs = vec![RefLabelDto {
            name: "v2.0".into(),
            kind: RefKind::Tag,
            location: None,
            is_current: false,
        }];
        let mut c = row("ccc3333", "Merge branch 'develop'", "Ana", "ana@x.com");
        c.parents = vec!["x".into(), "y".into()];
        c.worktrees = vec![WorktreeChipDto {
            path: "/r/wt".into(),
            branch: Some("develop".into()),
            is_main: false,
            color: 2,
        }];
        c.refs = vec![RefLabelDto {
            name: "develop".into(),
            kind: RefKind::Local,
            location: None,
            is_current: false,
        }];
        vec![a, b, c]
    }

    fn matches_of(f: &MapFilter, ctx: &MatchCtx) -> Vec<bool> {
        match_list(&rows(), f, ctx)
    }

    #[test]
    fn f_02_5_sin_filtro_todo_coincide_y_no_esta_activo() {
        let f = MapFilter::default();
        assert!(!f.is_active());
        assert_eq!(matches_of(&f, &MatchCtx::default()), vec![true, true, true]);
    }

    #[test]
    fn f_02_5_texto_busca_en_mensaje_hash_y_ramas_sin_mayusculas() {
        let f = MapFilter {
            text: "ZOOM".into(),
            ..Default::default()
        };
        assert!(f.is_active());
        assert_eq!(
            matches_of(&f, &MatchCtx::default()),
            vec![false, true, false]
        );
        let f = MapFilter {
            text: "ccc33".into(),
            ..Default::default()
        };
        assert_eq!(
            matches_of(&f, &MatchCtx::default()),
            vec![false, false, true]
        );
        let f = MapFilter {
            text: "develop".into(),
            ..Default::default()
        };
        assert_eq!(
            matches_of(&f, &MatchCtx::default()),
            vec![false, false, true]
        );
    }

    #[test]
    fn f_02_5_autor_por_nombre_o_email() {
        let f = MapFilter {
            author: "ana@x.com".into(),
            ..Default::default()
        };
        assert_eq!(
            matches_of(&f, &MatchCtx::default()),
            vec![true, false, true]
        );
        let f = MapFilter {
            author: "luis".into(),
            ..Default::default()
        };
        assert_eq!(
            matches_of(&f, &MatchCtx::default()),
            vec![false, true, false]
        );
    }

    #[test]
    fn f_02_5_filtros_rapidos_de_mapa() {
        let quick = |q: QuickFilters| MapFilter {
            quick: q,
            ..Default::default()
        };
        let ctx = MatchCtx::default();
        assert_eq!(
            matches_of(
                &quick(QuickFilters {
                    unpushed: true,
                    ..Default::default()
                }),
                &ctx
            ),
            vec![true, false, false]
        );
        assert_eq!(
            matches_of(
                &quick(QuickFilters {
                    remote: true,
                    ..Default::default()
                }),
                &ctx
            ),
            vec![false, true, false]
        );
        assert_eq!(
            matches_of(
                &quick(QuickFilters {
                    tag: true,
                    ..Default::default()
                }),
                &ctx
            ),
            vec![false, true, false]
        );
        assert_eq!(
            matches_of(
                &quick(QuickFilters {
                    worktree: true,
                    ..Default::default()
                }),
                &ctx
            ),
            vec![false, false, true]
        );
        let mine = [true, false, true];
        assert_eq!(
            matches_of(
                &quick(QuickFilters {
                    mine: true,
                    ..Default::default()
                }),
                &MatchCtx {
                    mine: Some(&mine),
                    ..Default::default()
                }
            ),
            vec![true, false, true]
        );
        let f = MapFilter {
            merges_only: true,
            ..Default::default()
        };
        assert_eq!(matches_of(&f, &ctx), vec![false, false, true]);
    }

    #[test]
    fn f_02_5_los_criterios_se_combinan_con_y() {
        let f = MapFilter {
            author: "ana".into(),
            text: "merge".into(),
            ..Default::default()
        };
        assert_eq!(
            matches_of(&f, &MatchCtx::default()),
            vec![false, false, true]
        );
    }

    #[test]
    fn f_02_5_aislar_una_linea_es_un_filtro() {
        let line = [false, true, true];
        let f = MapFilter {
            isolate: Some(1),
            ..Default::default()
        };
        assert!(f.is_active());
        let ctx = MatchCtx {
            line: Some(&line),
            ..Default::default()
        };
        assert_eq!(matches_of(&f, &ctx), vec![false, true, true]);
    }

    #[test]
    fn f_02_5_enfoque_atenuado_por_defecto() {
        use GraphFocusModeDto::*;
        // Sin filtro activo todo se ve normal.
        assert_eq!(focus_state(false, false, false, Dimmed), FocusLevel::Normal);
        // Atenuado: coincidencias con halo, el resto en gris.
        assert_eq!(focus_state(true, true, false, Dimmed), FocusLevel::Match);
        assert_eq!(focus_state(false, true, false, Dimmed), FocusLevel::Dim);
        // Contexto: el resto sigue visible con normalidad.
        assert_eq!(focus_state(false, true, false, Context), FocusLevel::Normal);
        assert_eq!(focus_state(true, true, false, Context), FocusLevel::Match);
        // Ocultar: solo coincidencias.
        assert_eq!(focus_state(false, true, false, Hide), FocusLevel::Hidden);
    }

    #[test]
    fn f_02_5_la_ruta_resaltada_gana_aunque_no_coincida() {
        use GraphFocusModeDto::*;
        assert_eq!(focus_state(false, true, true, Dimmed), FocusLevel::Route);
        assert_eq!(focus_state(false, true, true, Hide), FocusLevel::Route);
        assert_eq!(focus_state(false, false, true, Dimmed), FocusLevel::Route);
    }

    #[test]
    fn f_02_5_saltar_entre_coincidencias_en_ciclo() {
        let m = [false, true, false, true];
        assert_eq!(next_match(&m, None, true), Some(1));
        assert_eq!(next_match(&m, Some(1), true), Some(3));
        assert_eq!(next_match(&m, Some(3), true), Some(1));
        assert_eq!(next_match(&m, Some(1), false), Some(3));
        assert_eq!(next_match(&m, None, false), Some(3));
        assert_eq!(next_match(&[false, false], None, true), None);
    }

    #[test]
    fn f_02_5_chips_de_filtros_activos() {
        let f = MapFilter {
            text: "zoom".into(),
            quick: QuickFilters {
                tag: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let keys: Vec<_> = f.chips().into_iter().map(|c| c.0).collect();
        assert_eq!(keys, vec![ChipKey::Text, ChipKey::Tag]);
        let cleared = f.without(ChipKey::Text);
        assert!(cleared.text.is_empty() && cleared.quick.tag);
        assert!(!f.cleared().is_active());
    }
}
