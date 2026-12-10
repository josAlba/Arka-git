//! Lógica pura de la pantalla de Inicio (dashboard): filtros de la tabla de repositorios,
//! feed de actividad, estado de PRs, tareas sugeridas y cobertura de memoria.
//!
//! Sin E/S ni navegador: se prueba en nativo con `cargo test -p arka-ui`.

use arka_contract::{
    MemoryStatusDto, ProjectSnapshotDto, PullRequestChecksDto, PullRequestDto, RecentRepositoryDto,
};

use crate::repo_view::RepoView;

/// Días sin commits a partir de los cuales un repositorio se considera inactivo.
pub const INACTIVE_DAYS: usize = 30;

/// Repositorios que el dashboard consulta en GitHub/memoria (favoritos primero).
pub const REMOTE_QUERY_LIMIT: usize = 8;

/// Filtro rápido de la tabla de repositorios del dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepoFilter {
    All,
    Favorites,
    Dirty,
    Inactive,
}

/// Inactivo = existe en disco y no tiene commits en los últimos [`INACTIVE_DAYS`] días.
pub fn is_inactive(snap: &ProjectSnapshotDto) -> bool {
    if !snap.exists {
        return false;
    }
    let days = &snap.recent_activity;
    let start = days.len().saturating_sub(INACTIVE_DAYS);
    days[start..].iter().all(|&c| c == 0)
}

/// ¿Entra la fila en el filtro? Sin snapshot solo pasan los filtros que no lo necesitan.
pub fn matches_filter(
    filter: RepoFilter,
    favorite: bool,
    snap: Option<&ProjectSnapshotDto>,
) -> bool {
    match filter {
        RepoFilter::All => true,
        RepoFilter::Favorites => favorite,
        RepoFilter::Dirty => snap.is_some_and(|s| s.exists && s.dirty_count > 0),
        RepoFilter::Inactive => snap.is_some_and(is_inactive),
    }
}

/// Favoritos arriba sin romper el orden de recientes (orden estable).
pub fn order_repos(repos: &[RecentRepositoryDto]) -> Vec<RecentRepositoryDto> {
    let mut list = repos.to_vec();
    list.sort_by_key(|r| std::cmp::Reverse(r.favorite));
    list
}

/// Los `n` últimos días de actividad (para la mini barra de la tabla).
pub fn last_days(activity: &[u32], n: usize) -> Vec<u32> {
    activity[activity.len().saturating_sub(n)..].to_vec()
}

/// Estado agregado de los checks de una PR.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    Passing,
    Failing,
    Pending,
    None,
}

impl CheckState {
    pub fn class(self) -> &'static str {
        match self {
            Self::Passing => "ok",
            Self::Failing => "danger",
            Self::Pending => "pending",
            Self::None => "none",
        }
    }
}

pub fn check_state(checks: &PullRequestChecksDto) -> CheckState {
    if checks.failed > 0 || checks.state == "failure" {
        CheckState::Failing
    } else if checks.pending > 0 || checks.state == "pending" {
        CheckState::Pending
    } else if checks.total > 0 || checks.state == "success" {
        CheckState::Passing
    } else {
        CheckState::None
    }
}

/// PR abierta de un repositorio del espacio de trabajo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoPr {
    pub repo_path: String,
    pub repo_name: String,
    pub pr: PullRequestDto,
}

/// Pendiente de revisión: no es borrador y GitHub pide revisión.
pub fn needs_review(pr: &PullRequestDto) -> bool {
    !pr.is_draft && pr.review_decision.as_deref() == Some("REVIEW_REQUIRED")
}

/// PRs de varios repositorios, de la más reciente a la más antigua.
pub fn sort_prs(mut prs: Vec<RepoPr>) -> Vec<RepoPr> {
    prs.sort_by(|a, b| b.pr.updated_at.cmp(&a.pr.updated_at));
    prs
}

/// Entrada del feed «Actividad reciente».
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityItem {
    pub repo_path: String,
    pub repo_name: String,
    pub summary: String,
    pub author: String,
    pub date: String,
}

/// Último commit de cada repositorio, del más reciente al más antiguo.
pub fn activity_feed(snaps: &[ProjectSnapshotDto], limit: usize) -> Vec<ActivityItem> {
    let mut items: Vec<ActivityItem> = snaps
        .iter()
        .filter(|s| s.exists)
        .filter_map(|s| {
            s.last_commit.as_ref().map(|c| ActivityItem {
                repo_path: s.path.clone(),
                repo_name: s.name.clone(),
                summary: c.summary.clone(),
                author: c.author.clone(),
                date: c.date.clone(),
            })
        })
        .collect();
    items.sort_by(|a, b| b.date.cmp(&a.date));
    items.truncate(limit);
    items
}

/// Tarea sugerida a partir del estado real de los repositorios.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Suggestion {
    ReviewPr {
        repo_path: String,
        repo_name: String,
        number: u32,
    },
    Commit {
        repo_path: String,
        repo_name: String,
        files: u32,
    },
    Pull {
        repo_path: String,
        repo_name: String,
        behind: u32,
        branch: Option<String>,
        upstream: Option<String>,
    },
    Push {
        repo_path: String,
        repo_name: String,
        ahead: u32,
        branch: Option<String>,
        upstream: Option<String>,
    },
    IndexMemory {
        repo_path: String,
        repo_name: String,
    },
}

impl Suggestion {
    pub fn repo_path(&self) -> &str {
        match self {
            Self::ReviewPr { repo_path, .. }
            | Self::Commit { repo_path, .. }
            | Self::Pull { repo_path, .. }
            | Self::Push { repo_path, .. }
            | Self::IndexMemory { repo_path, .. } => repo_path,
        }
    }

    /// Clave estable para recordar las tareas marcadas.
    pub fn key(&self) -> String {
        match self {
            Self::ReviewPr {
                repo_path, number, ..
            } => format!("pr:{repo_path}:{number}"),
            Self::Commit { repo_path, .. } => format!("commit:{repo_path}"),
            Self::Pull { repo_path, .. } => format!("pull:{repo_path}"),
            Self::Push { repo_path, .. } => format!("push:{repo_path}"),
            Self::IndexMemory { repo_path, .. } => format!("memory:{repo_path}"),
        }
    }

    /// #272: motivo real de la sugerencia (salen de reglas, no de la IA).
    pub fn reason(&self) -> SuggestionReason {
        match self {
            Self::ReviewPr { .. } => SuggestionReason::Review,
            Self::Commit { .. } => SuggestionReason::Dirty,
            Self::Pull { .. } => SuggestionReason::Behind,
            Self::Push { .. } => SuggestionReason::Ahead,
            Self::IndexMemory { .. } => SuggestionReason::Memory,
        }
    }

    /// #272: qué abre la tarea. Nunca ejecuta pull ni push: primero se ven los commits.
    pub fn action(&self) -> SuggestionAction {
        let compare = |base: Option<&String>, compared: Option<&String>| match (base, compared) {
            (Some(base), Some(compared)) => SuggestionAction::Compare {
                base: base.clone(),
                compared: compared.clone(),
            },
            _ => SuggestionAction::Open(RepoView::Graph),
        };
        let head = |branch: &Option<String>| Some(branch.clone().unwrap_or_else(|| "HEAD".into()));
        match self {
            Self::ReviewPr { .. } => SuggestionAction::Open(RepoView::GitHub),
            Self::Commit { .. } => SuggestionAction::Open(RepoView::Changes),
            // Commits que llegarían: los del upstream que no están en la rama.
            Self::Pull {
                branch, upstream, ..
            } => compare(head(branch).as_ref(), upstream.as_ref()),
            // Commits que se publicarían: los de la rama que no están en el upstream.
            Self::Push {
                branch, upstream, ..
            } => compare(upstream.as_ref(), head(branch).as_ref()),
            Self::IndexMemory { .. } => SuggestionAction::Open(RepoView::Memory),
        }
    }
}

/// #272: motivo visible de una tarea sugerida (icono + color con significado).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionReason {
    Review,
    /// ↓ commits remotos por traer.
    Behind,
    /// ● cambios sin commitear.
    Dirty,
    /// ↑ commits locales por publicar.
    Ahead,
    Memory,
}

impl SuggestionReason {
    pub fn icon(self) -> &'static str {
        match self {
            Self::Review => "pull-request",
            Self::Behind => "arrow-down",
            Self::Dirty => "commit",
            Self::Ahead => "arrow-up",
            Self::Memory => "memory",
        }
    }

    /// Modificador CSS de `.dash-task-icon`.
    pub fn class(self) -> &'static str {
        match self {
            Self::Review => "review",
            Self::Behind => "behind",
            Self::Dirty => "dirty",
            Self::Ahead => "ahead",
            Self::Memory => "memory",
        }
    }
}

/// #272: destino de una tarea sugerida al pulsarla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuggestionAction {
    /// Abre el repositorio en una vista.
    Open(RepoView),
    /// Abre «Comparar» con los commits que entrarían o saldrían (vista previa de pull/push).
    Compare { base: String, compared: String },
}

/// #272: qué enseña el panel «Tareas sugeridas» cuando no hay ninguna.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TasksEmpty {
    /// Aún se cargan los repositorios.
    Loading,
    /// No queda nada pendiente.
    AllDone,
}

/// `repo_count` es `None` mientras se cargan los repositorios recientes.
///
/// Con 0 repositorios Inicio muestra la bienvenida ([`is_first_run`]), no este panel.
pub fn tasks_empty(repo_count: Option<usize>) -> TasksEmpty {
    match repo_count {
        None => TasksEmpty::Loading,
        Some(_) => TasksEmpty::AllDone,
    }
}

/// Prioridad: revisar PRs → integrar cambios remotos → commitear → publicar → indexar memoria.
pub fn suggestions(
    snaps: &[ProjectSnapshotDto],
    prs: &[RepoPr],
    unindexed: &[(String, String)],
    limit: usize,
) -> Vec<Suggestion> {
    let mut out = Vec::new();
    out.extend(
        prs.iter()
            .filter(|p| needs_review(&p.pr))
            .map(|p| Suggestion::ReviewPr {
                repo_path: p.repo_path.clone(),
                repo_name: p.repo_name.clone(),
                number: p.pr.number,
            }),
    );
    let live = || snaps.iter().filter(|s| s.exists);
    out.extend(live().filter(|s| s.behind > 0).map(|s| Suggestion::Pull {
        repo_path: s.path.clone(),
        repo_name: s.name.clone(),
        behind: s.behind,
        branch: s.branch.clone(),
        upstream: s.upstream.clone(),
    }));
    out.extend(
        live()
            .filter(|s| s.dirty_count > 0)
            .map(|s| Suggestion::Commit {
                repo_path: s.path.clone(),
                repo_name: s.name.clone(),
                files: s.dirty_count,
            }),
    );
    out.extend(live().filter(|s| s.ahead > 0).map(|s| Suggestion::Push {
        repo_path: s.path.clone(),
        repo_name: s.name.clone(),
        ahead: s.ahead,
        branch: s.branch.clone(),
        upstream: s.upstream.clone(),
    }));
    out.extend(
        unindexed
            .iter()
            .map(|(path, name)| Suggestion::IndexMemory {
                repo_path: path.clone(),
                repo_name: name.clone(),
            }),
    );
    out.truncate(limit);
    out
}

/// Memoria lista: activada, indexada alguna vez y al día con `HEAD`.
pub fn memory_ready(status: &MemoryStatusDto) -> bool {
    status.enabled && status.indexed_rev.is_some() && !status.stale
}

/// Porcentaje entero 0..=100; `0` si no hay nada que medir.
pub fn coverage_percent(ready: usize, total: usize) -> u8 {
    if total == 0 {
        return 0;
    }
    let pct = ready.min(total) * 100 / total;
    u8::try_from(pct).unwrap_or(100)
}

/// Valor intermedio del contador animado (ease-out cúbico) en el paso `step` de `steps`.
pub fn count_up(target: u32, step: u32, steps: u32) -> u32 {
    if steps == 0 || step >= steps {
        return target;
    }
    let t = f64::from(step) / f64::from(steps);
    let eased = 1.0 - (1.0 - t).powi(3);
    let value = (f64::from(target) * eased).round();
    // `value` está en 0..=target, así que cabe en u32.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let value = value as u32;
    value.min(target)
}

/// #275: repositorios que enseña «Continuar».
pub const CONTINUE_LIMIT: usize = 4;

/// #275: los últimos repositorios abiertos (el más reciente primero, sin subir los favoritos) que siguen en disco.
/// Los que aún no tienen snapshot se incluyen: su estado llega después.
pub fn continue_repos(
    repos: &[RecentRepositoryDto],
    snaps: &[ProjectSnapshotDto],
    limit: usize,
) -> Vec<RecentRepositoryDto> {
    let mut list: Vec<RecentRepositoryDto> = repos
        .iter()
        .filter(|r| !snaps.iter().any(|s| s.path == r.path && !s.exists))
        .cloned()
        .collect();
    list.sort_by(|a, b| b.last_opened_at.cmp(&a.last_opened_at));
    list.truncate(limit);
    list
}

/// #275: trabajo pendiente de un repositorio.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pending {
    /// Ficheros sin commitear.
    pub dirty: u32,
    /// Commits por publicar.
    pub ahead: u32,
    /// Commits por traer.
    pub behind: u32,
}

impl Pending {
    pub fn of(snap: &ProjectSnapshotDto) -> Self {
        Self {
            dirty: snap.dirty_count,
            ahead: snap.ahead,
            behind: snap.behind,
        }
    }

    pub fn is_clean(self) -> bool {
        self == Self::default()
    }
}

/// #275: primer arranque = la lista de recientes ya cargó y está vacía.
pub fn is_first_run(repo_count: Option<usize>) -> bool {
    repo_count == Some(0)
}

/// Inicial para el avatar de la tabla.
pub fn initial(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::LastCommitDto;

    fn snap(name: &str) -> ProjectSnapshotDto {
        ProjectSnapshotDto {
            path: format!("/r/{name}"),
            name: name.into(),
            exists: true,
            branch: Some("main".into()),
            dirty_count: 0,
            ahead: 0,
            behind: 0,
            upstream: Some("origin/main".into()),
            last_commit: None,
            recent_activity: vec![0; 84],
        }
    }

    fn repo(name: &str, favorite: bool) -> RecentRepositoryDto {
        RecentRepositoryDto {
            path: format!("/r/{name}"),
            name: name.into(),
            last_opened_at: String::new(),
            favorite,
        }
    }

    fn pr(number: u32, updated: &str, decision: Option<&str>, draft: bool) -> PullRequestDto {
        PullRequestDto {
            number,
            title: format!("PR {number}"),
            author: "ana".into(),
            head_ref: "feat".into(),
            base_ref: "main".into(),
            is_draft: draft,
            url: String::new(),
            labels: vec![],
            reviewers: vec![],
            review_decision: decision.map(Into::into),
            updated_at: updated.into(),
            checks: PullRequestChecksDto::default(),
        }
    }

    fn repo_pr(name: &str, pr: PullRequestDto) -> RepoPr {
        RepoPr {
            repo_path: format!("/r/{name}"),
            repo_name: name.into(),
            pr,
        }
    }

    #[test]
    fn inactive_means_no_commits_in_the_last_thirty_days() {
        let mut s = snap("a");
        s.recent_activity[0] = 5; // hace 84 días: no cuenta
        assert!(is_inactive(&s));
        s.recent_activity[83] = 1;
        assert!(!is_inactive(&s));
        let mut missing = snap("b");
        missing.exists = false;
        assert!(!is_inactive(&missing), "un repo ausente no es «inactivo»");
    }

    #[test]
    fn filters_need_the_snapshot_except_all_and_favorites() {
        let mut dirty = snap("a");
        dirty.dirty_count = 2;
        dirty.recent_activity[83] = 1;
        assert!(matches_filter(RepoFilter::All, false, None));
        assert!(matches_filter(RepoFilter::Favorites, true, None));
        assert!(!matches_filter(RepoFilter::Favorites, false, Some(&dirty)));
        assert!(matches_filter(RepoFilter::Dirty, false, Some(&dirty)));
        assert!(!matches_filter(RepoFilter::Dirty, false, None));
        assert!(!matches_filter(RepoFilter::Inactive, false, Some(&dirty)));
        assert!(matches_filter(
            RepoFilter::Inactive,
            false,
            Some(&snap("b"))
        ));
    }

    #[test]
    fn favorites_go_first_keeping_recent_order() {
        let list = order_repos(&[
            repo("a", false),
            repo("b", true),
            repo("c", false),
            repo("d", true),
        ]);
        let names: Vec<_> = list.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["b", "d", "a", "c"]);
    }

    #[test]
    fn last_days_takes_the_tail() {
        assert_eq!(last_days(&[1, 2, 3, 4], 2), vec![3, 4]);
        assert_eq!(last_days(&[1], 5), vec![1]);
    }

    #[test]
    fn check_state_prioritises_failures_then_pending() {
        let mut c = PullRequestChecksDto::default();
        assert_eq!(check_state(&c), CheckState::None);
        c.total = 3;
        c.passed = 3;
        c.state = "success".into();
        assert_eq!(check_state(&c), CheckState::Passing);
        c.pending = 1;
        assert_eq!(check_state(&c), CheckState::Pending);
        c.failed = 1;
        assert_eq!(check_state(&c), CheckState::Failing);
    }

    #[test]
    fn review_needed_excludes_drafts_and_approved() {
        assert!(needs_review(&pr(1, "", Some("REVIEW_REQUIRED"), false)));
        assert!(!needs_review(&pr(2, "", Some("REVIEW_REQUIRED"), true)));
        assert!(!needs_review(&pr(3, "", Some("APPROVED"), false)));
        assert!(!needs_review(&pr(4, "", None, false)));
    }

    #[test]
    fn prs_are_sorted_newest_first() {
        let sorted = sort_prs(vec![
            repo_pr("a", pr(1, "2026-01-01T00:00:00Z", None, false)),
            repo_pr("b", pr(2, "2026-03-01T00:00:00Z", None, false)),
        ]);
        assert_eq!(sorted[0].pr.number, 2);
    }

    #[test]
    fn activity_feed_sorts_by_date_and_skips_missing_repos() {
        let mut a = snap("a");
        a.last_commit = Some(LastCommitDto {
            summary: "old".into(),
            date: "2026-01-01T00:00:00Z".into(),
            author: "ana".into(),
        });
        let mut b = snap("b");
        b.last_commit = Some(LastCommitDto {
            summary: "new".into(),
            date: "2026-02-01T00:00:00Z".into(),
            author: "leo".into(),
        });
        let mut gone = b.clone();
        gone.exists = false;
        let feed = activity_feed(&[a, b, gone, snap("c")], 5);
        let summaries: Vec<_> = feed.iter().map(|i| i.summary.as_str()).collect();
        assert_eq!(summaries, ["new", "old"]);
        assert_eq!(activity_feed(&feed_snaps(), 1).len(), 1);
    }

    fn feed_snaps() -> Vec<ProjectSnapshotDto> {
        ["x", "y"]
            .iter()
            .map(|n| {
                let mut s = snap(n);
                s.last_commit = Some(LastCommitDto {
                    summary: (*n).into(),
                    date: "2026-01-01".into(),
                    author: String::new(),
                });
                s
            })
            .collect()
    }

    #[test]
    fn suggestions_follow_priority_and_limit() {
        let mut behind = snap("behind");
        behind.behind = 3;
        let mut dirty = snap("dirty");
        dirty.dirty_count = 4;
        let mut ahead = snap("ahead");
        ahead.ahead = 1;
        let prs = vec![repo_pr("web", pr(280, "", Some("REVIEW_REQUIRED"), false))];
        let unindexed = vec![("/r/mem".to_string(), "mem".to_string())];
        let all = suggestions(
            &[ahead.clone(), dirty.clone(), behind.clone()],
            &prs,
            &unindexed,
            10,
        );
        assert_eq!(
            all,
            vec![
                Suggestion::ReviewPr {
                    repo_path: "/r/web".into(),
                    repo_name: "web".into(),
                    number: 280
                },
                Suggestion::Pull {
                    repo_path: "/r/behind".into(),
                    repo_name: "behind".into(),
                    behind: 3,
                    branch: Some("main".into()),
                    upstream: Some("origin/main".into()),
                },
                Suggestion::Commit {
                    repo_path: "/r/dirty".into(),
                    repo_name: "dirty".into(),
                    files: 4
                },
                Suggestion::Push {
                    repo_path: "/r/ahead".into(),
                    repo_name: "ahead".into(),
                    ahead: 1,
                    branch: Some("main".into()),
                    upstream: Some("origin/main".into()),
                },
                Suggestion::IndexMemory {
                    repo_path: "/r/mem".into(),
                    repo_name: "mem".into()
                },
            ]
        );
        assert_eq!(
            suggestions(&[ahead, dirty, behind], &prs, &unindexed, 2).len(),
            2
        );
        assert_eq!(all[0].key(), "pr:/r/web:280");
        assert_eq!(all[2].repo_path(), "/r/dirty");
    }

    #[test]
    fn issue_272_tasks_show_the_rule_reason_not_an_ai_chip() {
        let mut s = snap("r");
        s.behind = 1;
        s.ahead = 1;
        s.dirty_count = 1;
        let icons: Vec<&str> = suggestions(&[s], &[], &[], 10)
            .iter()
            .map(|t| t.reason().icon())
            .collect();
        assert_eq!(icons, vec!["arrow-down", "commit", "arrow-up"]);
        assert_eq!(SuggestionReason::Behind.class(), "behind");
        assert_eq!(SuggestionReason::Ahead.class(), "ahead");
        assert_eq!(SuggestionReason::Dirty.class(), "dirty");
    }

    #[test]
    fn issue_272_pull_and_push_open_a_preview_instead_of_running() {
        let mut s = snap("r");
        s.behind = 2;
        s.ahead = 1;
        let tasks = suggestions(&[s], &[], &[], 10);
        // Pull: commits del upstream que no están en la rama.
        assert_eq!(
            tasks[0].action(),
            SuggestionAction::Compare {
                base: "main".into(),
                compared: "origin/main".into()
            }
        );
        // Push: commits de la rama que no están en el upstream.
        assert_eq!(
            tasks[1].action(),
            SuggestionAction::Compare {
                base: "origin/main".into(),
                compared: "main".into()
            }
        );
    }

    #[test]
    fn issue_272_preview_falls_back_to_head_or_history() {
        let mut detached = snap("d");
        detached.branch = None;
        detached.ahead = 1;
        assert_eq!(
            suggestions(&[detached], &[], &[], 10)[0].action(),
            SuggestionAction::Compare {
                base: "origin/main".into(),
                compared: "HEAD".into()
            }
        );
        let mut no_upstream = snap("n");
        no_upstream.upstream = None;
        no_upstream.behind = 1;
        assert_eq!(
            suggestions(&[no_upstream], &[], &[], 10)[0].action(),
            SuggestionAction::Open(RepoView::Graph)
        );
    }

    #[test]
    fn issue_272_other_tasks_open_their_view() {
        let mut s = snap("r");
        s.dirty_count = 1;
        let prs = vec![repo_pr("web", pr(1, "", Some("REVIEW_REQUIRED"), false))];
        let unindexed = vec![("/r/m".to_string(), "m".to_string())];
        let actions: Vec<SuggestionAction> = suggestions(&[s], &prs, &unindexed, 10)
            .iter()
            .map(Suggestion::action)
            .collect();
        assert_eq!(
            actions,
            vec![
                SuggestionAction::Open(RepoView::GitHub),
                SuggestionAction::Open(RepoView::Changes),
                SuggestionAction::Open(RepoView::Memory),
            ]
        );
    }

    #[test]
    fn issue_272_empty_tasks_wait_for_the_repositories() {
        // Sin repositorios no se llega al panel: Inicio enseña la bienvenida.
        assert!(is_first_run(Some(0)));
        assert_eq!(tasks_empty(None), TasksEmpty::Loading);
        assert_eq!(tasks_empty(Some(3)), TasksEmpty::AllDone);
    }

    #[test]
    fn memory_ready_needs_an_up_to_date_index() {
        let mut s = MemoryStatusDto {
            enabled: true,
            indexed_rev: Some("abc".into()),
            ..MemoryStatusDto::default()
        };
        assert!(memory_ready(&s));
        s.stale = true;
        assert!(!memory_ready(&s));
        s.stale = false;
        s.enabled = false;
        assert!(!memory_ready(&s));
    }

    #[test]
    fn coverage_is_a_bounded_percentage() {
        assert_eq!(coverage_percent(0, 0), 0);
        assert_eq!(coverage_percent(7, 9), 77);
        assert_eq!(coverage_percent(12, 9), 100);
    }

    #[test]
    fn count_up_eases_to_the_target() {
        assert_eq!(count_up(10, 0, 20), 0);
        assert_eq!(count_up(10, 20, 20), 10);
        assert_eq!(count_up(10, 0, 0), 10);
        let mid = count_up(100, 10, 20);
        assert!(
            mid > 50 && mid < 100,
            "ease-out avanza rápido al principio: {mid}"
        );
    }

    #[test]
    fn initial_is_uppercase_first_alphanumeric() {
        assert_eq!(initial("arka-git"), "A");
        assert_eq!(initial("_sage50"), "S");
        assert_eq!(initial(""), "?");
    }

    fn opened(name: &str, at: &str, favorite: bool) -> RecentRepositoryDto {
        RecentRepositoryDto {
            last_opened_at: at.into(),
            ..repo(name, favorite)
        }
    }

    #[test]
    fn i275_continue_lists_the_last_opened_repos_without_favorites_first() {
        let repos = vec![
            opened("viejo", "2026-01-01T00:00:00Z", true),
            opened("nuevo", "2026-03-01T00:00:00Z", false),
            opened("medio", "2026-02-01T00:00:00Z", false),
        ];
        let names: Vec<String> = continue_repos(&repos, &[], 2)
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, ["nuevo", "medio"]);
    }

    #[test]
    fn i275_continue_skips_repos_missing_on_disk_but_keeps_loading_ones() {
        let repos = vec![
            opened("borrado", "2026-03-01T00:00:00Z", false),
            opened("cargando", "2026-02-01T00:00:00Z", false),
        ];
        let gone = ProjectSnapshotDto {
            exists: false,
            ..snap("borrado")
        };
        let names: Vec<String> = continue_repos(&repos, &[gone], 4)
            .into_iter()
            .map(|r| r.name)
            .collect();
        assert_eq!(names, ["cargando"]);
    }

    #[test]
    fn i275_pending_sums_up_what_is_left_to_do() {
        let busy = ProjectSnapshotDto {
            dirty_count: 3,
            ahead: 2,
            behind: 1,
            ..snap("a")
        };
        assert_eq!(
            Pending::of(&busy),
            Pending {
                dirty: 3,
                ahead: 2,
                behind: 1
            }
        );
        assert!(!Pending::of(&busy).is_clean());
        assert!(Pending::of(&snap("b")).is_clean());
    }

    #[test]
    fn i275_first_run_only_when_the_loaded_list_is_empty() {
        assert!(!is_first_run(None));
        assert!(is_first_run(Some(0)));
        assert!(!is_first_run(Some(2)));
    }
}
