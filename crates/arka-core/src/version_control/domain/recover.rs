//! F-25.7 y F-25.8: caducidad del reflog y «Recuperar estado» (lógica pura).
//!
//! El adaptador entrega los valores crudos de `git config` y los datos de la comparación;
//! aquí se interpretan y se decide qué ve el usuario antes de confirmar.

use arka_contract::{
    CommitFileDto, CompareCommitDto, FileChangeDto, FileState, RecoverCommitDto, RecoverPreviewDto,
    ReflogExpiryDto, ReflogExpiryRuleDto, ResetPreviewDto,
};

use super::BranchName;
use super::compare::CompareLog;

/// F-25.7: `gc.reflogExpire` por defecto en git (entradas alcanzables).
pub const REFLOG_EXPIRE_DEFAULT_DAYS: u32 = 90;
/// F-25.7: `gc.reflogExpireUnreachable` por defecto en git.
pub const REFLOG_EXPIRE_UNREACHABLE_DEFAULT_DAYS: u32 = 30;
/// F-25.8: máximo de archivos que se listan en la vista previa.
pub const RECOVER_FILES_LIMIT: usize = 200;
/// F-25.8: máximo de commits por lado en la vista previa.
pub const RECOVER_COMMITS_LIMIT: usize = 50;

/// Días de un valor de caducidad de git (`90.days`, `2 weeks ago`, `never`…).
///
/// Devuelve `(días, nunca)`: `(None, true)` si no caduca y `(None, false)` si no se entiende.
pub fn parse_expiry_days(raw: &str) -> (Option<u32>, bool) {
    let value = raw.trim().to_ascii_lowercase();
    match value.as_str() {
        "never" | "false" => return (None, true),
        "now" | "all" => return (Some(0), false),
        _ => {}
    }
    let words: Vec<&str> = value
        .split(|c: char| c == '.' || c.is_whitespace())
        .filter(|w| !w.is_empty() && *w != "ago")
        .collect();
    let [number, unit] = words.as_slice() else {
        return (None, false);
    };
    let Ok(n) = number.parse::<u32>() else {
        return (None, false);
    };
    let per_unit = match unit.trim_end_matches('s') {
        "second" | "sec" | "minute" | "min" | "hour" => 0,
        "day" => 1,
        "week" => 7,
        "month" => 30,
        "year" => 365,
        _ => return (None, false),
    };
    (Some(n.saturating_mul(per_unit)), false)
}

/// F-25.7: regla efectiva a partir del valor configurado (o el por defecto de git).
pub fn expiry_rule(configured: Option<&str>, default_days: u32) -> ReflogExpiryRuleDto {
    match configured.map(str::trim).filter(|v| !v.is_empty()) {
        None => ReflogExpiryRuleDto {
            value: format!("{default_days}.days"),
            days: Some(default_days),
            never: false,
            is_default: true,
        },
        Some(v) => {
            let (days, never) = parse_expiry_days(v);
            ReflogExpiryRuleDto {
                value: v.to_string(),
                days,
                never,
                is_default: false,
            }
        }
    }
}

/// F-25.7: política completa a partir de `gc.reflogExpire` y `gc.reflogExpireUnreachable`.
pub fn reflog_expiry(reachable: Option<&str>, unreachable: Option<&str>) -> ReflogExpiryDto {
    ReflogExpiryDto {
        reachable: expiry_rule(reachable, REFLOG_EXPIRE_DEFAULT_DAYS),
        unreachable: expiry_rule(unreachable, REFLOG_EXPIRE_UNREACHABLE_DEFAULT_DAYS),
    }
}

/// F-25.8: nombre libre para la rama de seguridad (`backup/<rama>-<fecha>`, con sufijo si existe).
///
/// `stamp` es la fecha compacta (`20261209-1530`). Con HEAD separado se usa `head`.
pub fn suggest_backup_branch(branch: Option<&str>, stamp: &str, existing: &[String]) -> String {
    let base = branch
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .map(|b| format!("backup/{b}-{stamp}"))
        .filter(|name| BranchName::new(name).is_ok())
        .unwrap_or_else(|| format!("backup/head-{stamp}"));
    if !existing.iter().any(|e| e == &base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|candidate| !existing.iter().any(|e| e == candidate))
        .unwrap_or(base)
}

/// F-25.8: rutas con cambios sin commit que un reset podría tocar (sin los archivos nuevos
/// sin seguimiento ni los ignorados, que git no toca).
pub fn uncommitted_paths(files: &[FileChangeDto]) -> Vec<String> {
    let changed = |s: FileState| {
        !matches!(
            s,
            FileState::Unmodified | FileState::Untracked | FileState::Ignored
        )
    };
    files
        .iter()
        .filter(|f| changed(f.index) || changed(f.worktree))
        .map(|f| f.path.clone())
        .collect()
}

/// Datos ya leídos de git para la vista previa de «Recuperar estado».
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoverParts {
    pub target_hash: String,
    pub head_hash: String,
    pub branch: Option<String>,
    /// Archivos que cambian de HEAD al estado recuperado.
    pub files: Vec<CommitFileDto>,
    /// `base_only` = commits del estado que vuelven; `compared_only` = commits de HEAD que salen.
    pub log: CompareLog,
    pub dirty: Vec<String>,
    pub in_progress: bool,
    pub suggested_backup: String,
}

fn commit_dto(c: CompareCommitDto) -> RecoverCommitDto {
    RecoverCommitDto {
        hash: c.hash,
        short_hash: c.short_hash,
        summary: c.summary,
        author_name: c.author_name,
        date: c.date,
    }
}

fn limited<T>(mut items: Vec<T>, limit: usize) -> (Vec<T>, bool) {
    let more = items.len() > limit;
    items.truncate(limit);
    (items, more)
}

/// F-25.8: resumen que ve el usuario antes de confirmar «Recuperar estado».
pub fn build_recover_preview(parts: RecoverParts) -> RecoverPreviewDto {
    let same_as_head = parts.target_hash == parts.head_hash;
    let (files, files_more) = limited(parts.files, RECOVER_FILES_LIMIT);
    let leaving = parts
        .log
        .compared_only
        .into_iter()
        .map(commit_dto)
        .collect();
    let returning = parts.log.base_only.into_iter().map(commit_dto).collect();
    let (leaving, leaving_more) = limited(leaving, RECOVER_COMMITS_LIMIT);
    let (returning, returning_more) = limited(returning, RECOVER_COMMITS_LIMIT);
    let mut dirty = parts.dirty;
    dirty.sort();
    dirty.dedup();
    RecoverPreviewDto {
        short_target: parts
            .target_hash
            .get(..7)
            .unwrap_or(&parts.target_hash)
            .to_string(),
        target: parts.target_hash,
        head: parts.head_hash,
        branch: parts.branch,
        same_as_head,
        files: if same_as_head { Vec::new() } else { files },
        files_more: files_more && !same_as_head,
        leaving: if same_as_head { Vec::new() } else { leaving },
        leaving_more: leaving_more && !same_as_head,
        returning: if same_as_head { Vec::new() } else { returning },
        returning_more: returning_more && !same_as_head,
        dirty,
        in_progress: parts.in_progress,
        suggested_backup: parts.suggested_backup,
    }
}

/// Datos ya leídos de git para la vista previa del wizard de reset (F-06, #279).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResetParts {
    pub target_hash: String,
    pub target_summary: String,
    pub head_hash: String,
    pub branch: Option<String>,
    /// `base_only` = commits del destino que entran; `compared_only` = commits de HEAD que salen.
    pub log: CompareLog,
    pub uncommitted: Vec<String>,
    pub in_progress: bool,
}

/// F-06 (#279): lo que el usuario ve antes de confirmar un reset.
pub fn build_reset_preview(parts: ResetParts) -> ResetPreviewDto {
    let same_as_head = parts.target_hash == parts.head_hash;
    let side = |commits: Vec<CompareCommitDto>| {
        if same_as_head {
            (Vec::new(), false)
        } else {
            limited(
                commits.into_iter().map(commit_dto).collect(),
                RECOVER_COMMITS_LIMIT,
            )
        }
    };
    let (leaving, leaving_more) = side(parts.log.compared_only);
    let (entering, entering_more) = side(parts.log.base_only);
    let mut uncommitted = parts.uncommitted;
    uncommitted.sort();
    uncommitted.dedup();
    ResetPreviewDto {
        short_target: parts
            .target_hash
            .get(..7)
            .unwrap_or(&parts.target_hash)
            .to_string(),
        target: parts.target_hash,
        target_summary: parts.target_summary,
        head: parts.head_hash,
        branch: parts.branch,
        same_as_head,
        leaving,
        leaving_more,
        entering,
        entering_more,
        uncommitted,
        in_progress: parts.in_progress,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(hash: &str) -> CompareCommitDto {
        CompareCommitDto {
            hash: hash.into(),
            short_hash: hash.get(..7).unwrap_or(hash).into(),
            summary: format!("s {hash}"),
            author_name: "Ana".into(),
            author_email: "ana@x".into(),
            date: "2026-12-08T10:00:00+01:00".into(),
            files: vec!["a.rs".into()],
        }
    }

    fn file(path: &str) -> CommitFileDto {
        CommitFileDto {
            path: path.into(),
            original_path: None,
            status: "M".into(),
            additions: 1,
            deletions: 2,
        }
    }

    #[test]
    fn f_25_7_interpreta_los_valores_de_caducidad_de_git() {
        assert_eq!(parse_expiry_days("90.days"), (Some(90), false));
        assert_eq!(parse_expiry_days("90.days.ago"), (Some(90), false));
        assert_eq!(parse_expiry_days("2 weeks ago"), (Some(14), false));
        assert_eq!(parse_expiry_days("3.months"), (Some(90), false));
        assert_eq!(parse_expiry_days("1.year"), (Some(365), false));
        assert_eq!(parse_expiry_days("12.hours"), (Some(0), false));
        assert_eq!(parse_expiry_days("Never"), (None, true));
        assert_eq!(parse_expiry_days("false"), (None, true));
        assert_eq!(parse_expiry_days("now"), (Some(0), false));
        assert_eq!(parse_expiry_days("2026-01-01"), (None, false));
        assert_eq!(parse_expiry_days("muchos.días"), (None, false));
    }

    #[test]
    fn f_25_7_sin_configuracion_usa_los_valores_por_defecto_de_git() {
        let policy = reflog_expiry(None, Some(" never "));
        assert_eq!(policy.reachable.days, Some(90));
        assert!(policy.reachable.is_default);
        assert_eq!(policy.reachable.value, "90.days");
        assert!(policy.unreachable.never);
        assert!(!policy.unreachable.is_default);
        assert_eq!(policy.unreachable.value, "never");
        let policy = reflog_expiry(Some("30.days"), Some(""));
        assert_eq!(policy.reachable.days, Some(30));
        assert_eq!(policy.unreachable.days, Some(30));
        assert!(policy.unreachable.is_default);
    }

    #[test]
    fn f_25_8_propone_una_rama_de_seguridad_libre() {
        assert_eq!(
            suggest_backup_branch(Some("main"), "20261209-1530", &[]),
            "backup/main-20261209-1530"
        );
        assert_eq!(
            suggest_backup_branch(None, "20261209-1530", &[]),
            "backup/head-20261209-1530"
        );
        let taken = vec![
            "backup/main-20261209-1530".to_string(),
            "backup/main-20261209-1530-2".to_string(),
        ];
        assert_eq!(
            suggest_backup_branch(Some("main"), "20261209-1530", &taken),
            "backup/main-20261209-1530-3"
        );
        assert_eq!(
            suggest_backup_branch(Some("feature/x"), "1", &[]),
            "backup/feature/x-1"
        );
    }

    #[test]
    fn f_25_8_cambios_sin_commit_sin_contar_los_nuevos_sin_seguimiento() {
        let change = |path: &str, index: FileState, worktree: FileState| FileChangeDto {
            path: path.into(),
            original_path: None,
            index,
            worktree,
        };
        let files = vec![
            change("a.rs", FileState::Modified, FileState::Unmodified),
            change("b.rs", FileState::Unmodified, FileState::Deleted),
            change("nuevo.txt", FileState::Untracked, FileState::Untracked),
            change("c.rs", FileState::Conflicted, FileState::Conflicted),
        ];
        assert_eq!(uncommitted_paths(&files), vec!["a.rs", "b.rs", "c.rs"]);
        assert!(uncommitted_paths(&[]).is_empty());
    }

    #[test]
    fn f_25_8_la_vista_previa_separa_commits_que_salen_y_que_vuelven() {
        let preview = build_recover_preview(RecoverParts {
            target_hash: "1111111aaaa".into(),
            head_hash: "2222222bbbb".into(),
            branch: Some("main".into()),
            files: vec![file("a.rs")],
            log: CompareLog {
                base_only: vec![commit("1111111aaaa")],
                compared_only: vec![commit("2222222bbbb"), commit("3333333cccc")],
            },
            dirty: vec!["b.rs".into(), "a.rs".into(), "b.rs".into()],
            in_progress: false,
            suggested_backup: "backup/main-1".into(),
        });
        assert_eq!(preview.short_target, "1111111");
        assert!(!preview.same_as_head);
        assert_eq!(preview.leaving.len(), 2);
        assert_eq!(preview.leaving[0].short_hash, "2222222");
        assert_eq!(preview.returning[0].hash, "1111111aaaa");
        assert_eq!(preview.files[0].path, "a.rs");
        assert_eq!(preview.dirty, vec!["a.rs", "b.rs"]);
        assert_eq!(preview.suggested_backup, "backup/main-1");
    }

    #[test]
    fn f_25_8_recorta_listas_largas_y_el_estado_actual_no_cambia_nada() {
        let many = (0..RECOVER_COMMITS_LIMIT + 5)
            .map(|i| commit(&format!("{i:07}x")))
            .collect();
        let files = (0..RECOVER_FILES_LIMIT + 1)
            .map(|i| file(&format!("f{i}")))
            .collect();
        let preview = build_recover_preview(RecoverParts {
            target_hash: "a".into(),
            head_hash: "b".into(),
            files,
            log: CompareLog {
                base_only: Vec::new(),
                compared_only: many,
            },
            ..Default::default()
        });
        assert_eq!(preview.leaving.len(), RECOVER_COMMITS_LIMIT);
        assert!(preview.leaving_more);
        assert_eq!(preview.files.len(), RECOVER_FILES_LIMIT);
        assert!(preview.files_more);
        let same = build_recover_preview(RecoverParts {
            target_hash: "a".into(),
            head_hash: "a".into(),
            files: vec![file("x")],
            ..Default::default()
        });
        assert!(same.same_as_head);
        assert!(same.files.is_empty());
    }

    #[test]
    fn f_06_279_la_vista_previa_del_reset_resuelve_el_destino_y_lista_lo_que_sale() {
        let preview = build_reset_preview(ResetParts {
            target_hash: "1111111aaaa".into(),
            target_summary: "feat: base".into(),
            head_hash: "2222222bbbb".into(),
            branch: Some("main".into()),
            log: CompareLog {
                base_only: Vec::new(),
                compared_only: vec![commit("2222222bbbb")],
            },
            uncommitted: vec!["b.rs".into(), "a.rs".into(), "a.rs".into()],
            in_progress: false,
        });
        assert_eq!(preview.target, "1111111aaaa");
        assert_eq!(preview.short_target, "1111111");
        assert_eq!(preview.target_summary, "feat: base");
        assert_eq!(preview.head, "2222222bbbb");
        assert_eq!(preview.branch.as_deref(), Some("main"));
        assert!(!preview.same_as_head);
        assert_eq!(preview.leaving.len(), 1);
        assert_eq!(preview.leaving[0].short_hash, "2222222");
        assert!(preview.entering.is_empty());
        assert_eq!(preview.uncommitted, vec!["a.rs", "b.rs"]);
    }

    #[test]
    fn f_06_279_el_reset_a_head_no_saca_commits_y_recorta_listas_largas() {
        let many: Vec<_> = (0..RECOVER_COMMITS_LIMIT + 3)
            .map(|i| commit(&format!("{i:07}x")))
            .collect();
        let preview = build_reset_preview(ResetParts {
            target_hash: "a".into(),
            head_hash: "b".into(),
            log: CompareLog {
                base_only: many.clone(),
                compared_only: many.clone(),
            },
            ..Default::default()
        });
        assert_eq!(preview.leaving.len(), RECOVER_COMMITS_LIMIT);
        assert!(preview.leaving_more);
        assert_eq!(preview.entering.len(), RECOVER_COMMITS_LIMIT);
        assert!(preview.entering_more);
        let same = build_reset_preview(ResetParts {
            target_hash: "a".into(),
            head_hash: "a".into(),
            uncommitted: vec!["x".into()],
            log: CompareLog {
                base_only: Vec::new(),
                compared_only: many,
            },
            ..Default::default()
        });
        assert!(same.same_as_head);
        assert!(same.leaving.is_empty() && !same.leaving_more);
        assert_eq!(same.uncommitted, vec!["x"]);
    }
}
