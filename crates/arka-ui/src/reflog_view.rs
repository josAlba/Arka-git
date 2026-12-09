//! F-25 (#228): lógica pura de la vista Reflog (filtros, búsqueda, métricas, caducidad y
//! comandos de «Recuperar estado»). Se prueba en nativo.

use arka_contract::{ReflogActionDto, ReflogEntryDto, ReflogExpiryRuleDto, ResetKindDto};

/// Píldoras de filtro de la línea de tiempo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReflogFilter {
    All,
    Commits,
    MergePull,
    Reset,
    Rebase,
    Checkout,
}

impl ReflogFilter {
    pub const ALL: [ReflogFilter; 6] = [
        ReflogFilter::All,
        ReflogFilter::Commits,
        ReflogFilter::MergePull,
        ReflogFilter::Reset,
        ReflogFilter::Rebase,
        ReflogFilter::Checkout,
    ];

    /// ¿Entra una acción en este filtro? «Todos» incluye también las acciones sin grupo.
    pub fn matches(self, action: ReflogActionDto) -> bool {
        self == ReflogFilter::All || group_of(action) == Some(self)
    }
}

/// Grupo de filtro de una acción (`None` = solo aparece en «Todos»).
pub fn group_of(action: ReflogActionDto) -> Option<ReflogFilter> {
    use ReflogActionDto::*;
    match action {
        Commit | Amend => Some(ReflogFilter::Commits),
        Merge | Pull => Some(ReflogFilter::MergePull),
        Reset => Some(ReflogFilter::Reset),
        Rebase | CherryPick | Revert => Some(ReflogFilter::Rebase),
        Checkout | Branch | Clone => Some(ReflogFilter::Checkout),
        Other => None,
    }
}

/// Clase CSS del punto de la línea de tiempo (color por tipo de operación).
pub fn dot_class(action: ReflogActionDto) -> &'static str {
    match group_of(action) {
        Some(ReflogFilter::Commits) => "reflog-dot commit",
        Some(ReflogFilter::MergePull) => "reflog-dot merge",
        Some(ReflogFilter::Reset) => "reflog-dot reset",
        Some(ReflogFilter::Rebase) => "reflog-dot rebase",
        Some(ReflogFilter::Checkout) => "reflog-dot checkout",
        _ => "reflog-dot other",
    }
}

/// Clase CSS estable del chip de la acción (mismo color que el punto).
pub fn chip_class(action: ReflogActionDto) -> &'static str {
    match group_of(action) {
        Some(ReflogFilter::Commits) => "reflog-action commit",
        Some(ReflogFilter::MergePull) => "reflog-action merge",
        Some(ReflogFilter::Reset) => "reflog-action reset",
        Some(ReflogFilter::Rebase) => "reflog-action rebase",
        Some(ReflogFilter::Checkout) => "reflog-action checkout",
        _ => "reflog-action",
    }
}

/// ¿Casa la entrada con el texto buscado? Por hash, mensaje o referencia (`HEAD@{n}`).
pub fn matches_search(entry: &ReflogEntryDto, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    entry.hash.to_lowercase().starts_with(&q)
        || entry.message.to_lowercase().contains(&q)
        || entry.selector.to_lowercase().contains(&q)
}

/// Índices de las entradas visibles con el filtro y la búsqueda.
pub fn visible_entries(
    entries: &[ReflogEntryDto],
    filter: ReflogFilter,
    query: &str,
) -> Vec<usize> {
    entries
        .iter()
        .enumerate()
        .filter(|(_, e)| filter.matches(e.action) && matches_search(e, query))
        .map(|(i, _)| i)
        .collect()
}

/// Entradas de cada filtro (para el número de cada píldora).
pub fn filter_count(entries: &[ReflogEntryDto], filter: ReflogFilter) -> usize {
    entries.iter().filter(|e| filter.matches(e.action)).count()
}

/// Métricas de la cabecera.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReflogMetrics {
    /// Movimientos de HEAD registrados.
    pub movements: usize,
    /// Hash corto del estado actual.
    pub head: Option<String>,
    /// Estados distintos del actual a los que se puede volver.
    pub previous_points: usize,
}

pub fn metrics(entries: &[ReflogEntryDto]) -> ReflogMetrics {
    let head = entries.first();
    let mut seen: Vec<&str> = Vec::new();
    for e in entries {
        if head.is_some_and(|h| h.hash == e.hash) || seen.contains(&e.hash.as_str()) {
            continue;
        }
        seen.push(&e.hash);
    }
    ReflogMetrics {
        movements: entries.len(),
        head: head.map(|h| h.short_hash.clone()),
        previous_points: seen.len(),
    }
}

/// Días que le quedan a una entrada antes de caducar (`None` si no caduca o no se sabe).
pub fn days_left(age_days: f64, rule: &ReflogExpiryRuleDto) -> Option<i64> {
    if rule.never || !age_days.is_finite() {
        return None;
    }
    let days = i64::from(rule.days?);
    Some((days - age_days.floor() as i64).max(0))
}

/// Opción `--soft|--mixed|--hard` de `git reset`.
pub fn reset_flag(kind: ResetKindDto) -> &'static str {
    match kind {
        ResetKindDto::Soft => "--soft",
        ResetKindDto::Mixed => "--mixed",
        ResetKindDto::Hard => "--hard",
    }
}

/// Comandos equivalentes de «Recuperar estado», en orden.
pub fn recover_commands(
    short_target: &str,
    kind: ResetKindDto,
    backup: Option<&str>,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(b) = backup.map(str::trim).filter(|b| !b.is_empty()) {
        out.push(format!("git branch {b} HEAD"));
    }
    out.push(format!("git reset {} {short_target}", reset_flag(kind)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(n: usize, hash: &str, action: ReflogActionDto, message: &str) -> ReflogEntryDto {
        ReflogEntryDto {
            selector: format!("HEAD@{{{n}}}"),
            hash: hash.into(),
            short_hash: hash.chars().take(7).collect(),
            action,
            message: message.into(),
            date: "2026-12-08T10:00:00+01:00".into(),
        }
    }

    fn sample() -> Vec<ReflogEntryDto> {
        vec![
            entry(0, "aaaaaaa111", ReflogActionDto::Reset, "moving to HEAD~1"),
            entry(1, "bbbbbbb222", ReflogActionDto::Commit, "feat: Panel"),
            entry(
                2,
                "ccccccc333",
                ReflogActionDto::Merge,
                "feature: Fast-forward",
            ),
            entry(
                3,
                "aaaaaaa111",
                ReflogActionDto::Checkout,
                "moving from main to dev",
            ),
            entry(4, "ddddddd444", ReflogActionDto::CherryPick, "fix: x"),
            entry(5, "eeeeeee555", ReflogActionDto::Other, "algo raro"),
        ]
    }

    #[test]
    fn f_25_los_filtros_agrupan_las_acciones() {
        let list = sample();
        assert_eq!(
            visible_entries(&list, ReflogFilter::All, ""),
            vec![0, 1, 2, 3, 4, 5]
        );
        assert_eq!(visible_entries(&list, ReflogFilter::Commits, ""), vec![1]);
        assert_eq!(visible_entries(&list, ReflogFilter::MergePull, ""), vec![2]);
        assert_eq!(visible_entries(&list, ReflogFilter::Reset, ""), vec![0]);
        assert_eq!(visible_entries(&list, ReflogFilter::Rebase, ""), vec![4]);
        assert_eq!(visible_entries(&list, ReflogFilter::Checkout, ""), vec![3]);
        assert_eq!(filter_count(&list, ReflogFilter::All), 6);
        assert!(ReflogFilter::Commits.matches(ReflogActionDto::Amend));
        assert!(ReflogFilter::MergePull.matches(ReflogActionDto::Pull));
        assert_eq!(dot_class(ReflogActionDto::Other), "reflog-dot other");
        assert_eq!(dot_class(ReflogActionDto::Revert), "reflog-dot rebase");
        assert_eq!(chip_class(ReflogActionDto::Pull), "reflog-action merge");
        assert_eq!(chip_class(ReflogActionDto::Other), "reflog-action");
    }

    #[test]
    fn f_25_busca_por_hash_mensaje_o_referencia() {
        let list = sample();
        assert_eq!(visible_entries(&list, ReflogFilter::All, "BBBB"), vec![1]);
        assert_eq!(visible_entries(&list, ReflogFilter::All, "panel"), vec![1]);
        assert_eq!(
            visible_entries(&list, ReflogFilter::All, "head@{4}"),
            vec![4]
        );
        assert_eq!(
            visible_entries(&list, ReflogFilter::Reset, "panel"),
            Vec::<usize>::new()
        );
        // El hash casa por prefijo, no en medio.
        assert!(visible_entries(&list, ReflogFilter::All, "111").is_empty());
        assert_eq!(visible_entries(&list, ReflogFilter::All, "  ").len(), 6);
    }

    #[test]
    fn f_25_metricas_de_la_cabecera() {
        let m = metrics(&sample());
        assert_eq!(m.movements, 6);
        assert_eq!(m.head.as_deref(), Some("aaaaaaa"));
        // b, c, d y e: el regreso a «a» no cuenta como un punto anterior distinto.
        assert_eq!(m.previous_points, 4);
        assert_eq!(metrics(&[]), ReflogMetrics::default());
    }

    #[test]
    fn f_25_7_dias_hasta_que_caduca_una_entrada() {
        let rule = |days: Option<u32>, never: bool| ReflogExpiryRuleDto {
            value: String::new(),
            days,
            never,
            is_default: false,
        };
        assert_eq!(days_left(10.7, &rule(Some(90), false)), Some(80));
        assert_eq!(days_left(120.0, &rule(Some(90), false)), Some(0));
        assert_eq!(days_left(1.0, &rule(None, true)), None);
        assert_eq!(days_left(1.0, &rule(None, false)), None);
        assert_eq!(days_left(f64::NAN, &rule(Some(9), false)), None);
    }

    #[test]
    fn f_25_8_comandos_de_recuperar_estado() {
        assert_eq!(
            recover_commands("abc1234", ResetKindDto::Mixed, Some("backup/main-1")),
            vec!["git branch backup/main-1 HEAD", "git reset --mixed abc1234"]
        );
        assert_eq!(
            recover_commands("abc1234", ResetKindDto::Hard, Some("  ")),
            vec!["git reset --hard abc1234"]
        );
        assert_eq!(reset_flag(ResetKindDto::Soft), "--soft");
    }
}
