//! F-25: reflog, foto de referencias y movimientos seguros de HEAD/ramas sobre la CLI de git.

use arka_contract::ReflogActionDto;
use arka_core::shared::{AppResult, GitRevision};
use arka_core::version_control::application::ports::{RefGateway, RestoreMode};
use arka_core::version_control::domain::{RefSnapshot, ReflogEntry, UnreachableCommit};
use async_trait::async_trait;

use super::runner::{GitOptions, GitRunner};
use crate::git_args;

/// `%H␟%gd␟%gs`: hash, selector con fecha (`--date=iso-strict`) y asunto del reflog.
pub const REFLOG_FORMAT: &str = "%H%x1f%gd%x1f%gs";

/// Deduce la acción y el mensaje a partir del asunto del reflog (`commit (amend): …`).
pub fn classify_reflog_subject(subject: &str) -> (ReflogActionDto, String) {
    let (head, rest) = match subject.split_once(": ") {
        Some((h, r)) => (h.trim(), r.trim().to_string()),
        None => (subject.trim(), String::new()),
    };
    let word = head.split([' ', '(']).next().unwrap_or_default();
    let action = match word {
        "commit" if head.contains("(amend)") => ReflogActionDto::Amend,
        "commit" if head.contains("(merge)") => ReflogActionDto::Merge,
        "commit" => ReflogActionDto::Commit,
        "checkout" | "switch" => ReflogActionDto::Checkout,
        "reset" => ReflogActionDto::Reset,
        "rebase" => ReflogActionDto::Rebase,
        "merge" => ReflogActionDto::Merge,
        "pull" => ReflogActionDto::Pull,
        "cherry-pick" => ReflogActionDto::CherryPick,
        "revert" => ReflogActionDto::Revert,
        "branch" => ReflogActionDto::Branch,
        "clone" => ReflogActionDto::Clone,
        _ => ReflogActionDto::Other,
    };
    let message = match action {
        // `merge feature: Fast-forward` → `feature: Fast-forward`.
        ReflogActionDto::Merge if word == "merge" => {
            let source = head.strip_prefix("merge").unwrap_or_default().trim();
            if source.is_empty() {
                rest
            } else {
                format!("{source}: {rest}")
            }
        }
        ReflogActionDto::Other if rest.is_empty() => head.to_string(),
        ReflogActionDto::Other => subject.trim().to_string(),
        _ => rest,
    };
    (action, message)
}

/// Interpreta `git reflog show --date=iso-strict --format=REFLOG_FORMAT <ref>`.
///
/// Con `--date`, git pone la fecha en el selector (`HEAD@{2026-…}`), así que el índice
/// `@{n}` se reconstruye por posición.
pub fn parse_reflog(stdout: &str, reference: &str) -> Vec<ReflogEntry> {
    stdout
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\u{1f}');
            let hash = parts.next()?.trim().to_string();
            let selector = parts.next().unwrap_or_default();
            let subject = parts.next().unwrap_or_default();
            if hash.is_empty() {
                return None;
            }
            let date = selector
                .split_once("@{")
                .and_then(|(_, rest)| rest.strip_suffix('}'))
                .unwrap_or_default()
                .to_string();
            let (action, message) = classify_reflog_subject(subject);
            Some((hash, date, action, message))
        })
        .enumerate()
        .map(|(i, (hash, date, action, message))| ReflogEntry {
            selector: format!("{reference}@{{{i}}}"),
            hash,
            action,
            message,
            date,
        })
        .collect()
}

/// `%H␟%s␟%an␟%aI`: hash, asunto, autor y fecha de un commit perdido.
pub const LOST_COMMIT_FORMAT: &str = "%H%x1f%s%x1f%an%x1f%aI";
/// Como mucho se inspeccionan estos commits colgantes (el dominio muestra menos).
const MAX_DANGLING: usize = 500;

/// Hashes de `dangling commit <hash>` en la salida de `git fsck`.
pub fn parse_dangling_commits(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .filter_map(|l| l.trim().strip_prefix("dangling commit "))
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()))
        .collect()
}

/// Interpreta `git show -s --format=LOST_COMMIT_FORMAT <hashes…>`.
pub fn parse_lost_commits(stdout: &str) -> Vec<UnreachableCommit> {
    stdout
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(4, '\u{1f}');
            let hash = parts.next()?.trim();
            if hash.is_empty() {
                return None;
            }
            Some(UnreachableCommit {
                hash: hash.to_string(),
                summary: parts.next().unwrap_or_default().to_string(),
                author: parts.next().unwrap_or_default().to_string(),
                date: parts.next().unwrap_or_default().trim().to_string(),
            })
        })
        .collect()
}

#[derive(Clone)]
pub struct GitRefs {
    git: GitRunner,
}

impl GitRefs {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    async fn optional(&self, repo: &str, args: &[String]) -> Option<String> {
        self.git
            .try_exec(repo, args)
            .await
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

#[async_trait]
impl RefGateway for GitRefs {
    async fn snapshot(&self, repo: &str, tracked: Option<&str>) -> AppResult<RefSnapshot> {
        let branch = self
            .optional(
                repo,
                &git_args!["symbolic-ref", "--quiet", "--short", "HEAD"],
            )
            .await;
        let head = self
            .optional(repo, &git_args!["rev-parse", "--verify", "--quiet", "HEAD"])
            .await;
        let tracked = match tracked {
            Some(name) => {
                let name = GitRevision::parse(
                    name,
                    "vc.invalid-ref",
                    format!("Referencia no válida: {name}"),
                )?;
                self.optional(
                    repo,
                    &git_args![
                        "rev-parse",
                        "--verify",
                        "--quiet",
                        format!("refs/heads/{}", name.value())
                    ],
                )
                .await
            }
            None => None,
        };
        Ok(RefSnapshot {
            branch,
            head,
            tracked,
            tracked_branches: Vec::new(),
        })
    }

    async fn reflog(&self, repo: &str, reference: &str, limit: u32) -> AppResult<Vec<ReflogEntry>> {
        let reference = GitRevision::parse(
            reference,
            "vc.invalid-ref",
            format!("Referencia no válida: {reference}"),
        )?;
        // Un repo sin commits no tiene reflog: lista vacía en vez de error.
        let out = self
            .git
            .try_exec(
                repo,
                &git_args![
                    "reflog",
                    "show",
                    "--date=iso-strict",
                    format!("--format={REFLOG_FORMAT}"),
                    "-n",
                    limit.to_string(),
                    reference.value(),
                    "--"
                ],
            )
            .await
            .unwrap_or_default();
        Ok(parse_reflog(&out, reference.value()))
    }

    async fn reset_to(&self, repo: &str, target: &str, mode: RestoreMode) -> AppResult<()> {
        let target = GitRevision::parse(
            target,
            "vc.invalid-ref",
            format!("Referencia no válida: {target}"),
        )?;
        let flag = match mode {
            RestoreMode::Soft => "--soft",
            RestoreMode::Mixed => "--mixed",
            RestoreMode::Keep => "--keep",
        };
        self.git
            .exec(repo, &git_args!["reset", flag, target.value(), "--"])
            .await
            .map(drop)
    }

    async fn move_branch(&self, repo: &str, branch: &str, target: &str) -> AppResult<()> {
        let branch = GitRevision::parse(
            branch,
            "vc.invalid-ref",
            format!("Referencia no válida: {branch}"),
        )?;
        let target = GitRevision::parse(
            target,
            "vc.invalid-ref",
            format!("Referencia no válida: {target}"),
        )?;
        self.git
            .exec(
                repo,
                &git_args!["branch", "-f", branch.value(), target.value()],
            )
            .await
            .map(drop)
    }

    async fn diff_to(&self, repo: &str, target: &str, own_changes: bool) -> AppResult<String> {
        let target = GitRevision::parse(
            target,
            "vc.invalid-ref",
            format!("Referencia no válida: {target}"),
        )?;
        let args = if own_changes {
            git_args![
                "show",
                "--format=",
                "--no-ext-diff",
                "--no-color",
                target.value(),
                "--"
            ]
        } else {
            git_args![
                "diff",
                "--no-ext-diff",
                "--no-color",
                "HEAD",
                target.value(),
                "--"
            ]
        };
        self.git.exec(repo, &args).await
    }

    async fn lost_commits(&self, repo: &str) -> AppResult<Vec<UnreachableCommit>> {
        // `--no-reflogs`: un commit que solo sostiene el reflog cuenta como perdido.
        // fsck devuelve otro código si además encuentra problemas; la lista sigue valiendo.
        let out = self
            .git
            .exec_with(
                Some(repo),
                &git_args!["fsck", "--no-reflogs", "--no-progress"],
                &GitOptions {
                    ok_codes: Some(vec![0, 1, 2]),
                    ..Default::default()
                },
            )
            .await?;
        let hashes = parse_dangling_commits(&out);
        if hashes.is_empty() {
            return Ok(Vec::new());
        }
        let mut args = git_args!["show", "-s", format!("--format={LOST_COMMIT_FORMAT}")];
        args.extend(hashes.into_iter().take(MAX_DANGLING));
        args.push("--".into());
        let out = self.git.exec(repo, &args).await?;
        Ok(parse_lost_commits(&out))
    }

    async fn expire_reflog(&self, repo: &str, expire: &str) -> AppResult<()> {
        self.git
            .exec(
                repo,
                &git_args![
                    "reflog",
                    "expire",
                    format!("--expire={expire}"),
                    format!("--expire-unreachable={expire}"),
                    "--all"
                ],
            )
            .await
            .map(drop)
    }

    async fn expiry_config(&self, repo: &str) -> AppResult<(Option<String>, Option<String>)> {
        // `git config --get` sale con código 1 si la clave no existe: no es un error.
        let reachable = self
            .optional(repo, &expiry_args(EXPIRE_REACHABLE_KEY))
            .await;
        let unreachable = self
            .optional(repo, &expiry_args(EXPIRE_UNREACHABLE_KEY))
            .await;
        Ok((reachable, unreachable))
    }
}

/// F-25.7: claves de caducidad del reflog.
pub const EXPIRE_REACHABLE_KEY: &str = "gc.reflogExpire";
pub const EXPIRE_UNREACHABLE_KEY: &str = "gc.reflogExpireUnreachable";

/// F-25.7: `git config --get <clave>` (valor efectivo: local, global o del sistema).
pub fn expiry_args(key: &str) -> Vec<String> {
    git_args!["config", "--get", key]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_25_7_lee_la_caducidad_con_config_get() {
        assert_eq!(
            expiry_args(EXPIRE_REACHABLE_KEY),
            git_args!["config", "--get", "gc.reflogExpire"]
        );
        assert_eq!(
            expiry_args(EXPIRE_UNREACHABLE_KEY)
                .last()
                .map(String::as_str),
            Some("gc.reflogExpireUnreachable")
        );
    }

    #[test]
    fn f_25_clasifica_los_asuntos_del_reflog() {
        let cases = [
            (
                "commit: feat: login",
                ReflogActionDto::Commit,
                "feat: login",
            ),
            ("commit (initial): first", ReflogActionDto::Commit, "first"),
            ("commit (amend): amended", ReflogActionDto::Amend, "amended"),
            ("commit (merge): Merge x", ReflogActionDto::Merge, "Merge x"),
            (
                "checkout: moving from main to dev",
                ReflogActionDto::Checkout,
                "moving from main to dev",
            ),
            (
                "reset: moving to HEAD~1",
                ReflogActionDto::Reset,
                "moving to HEAD~1",
            ),
            (
                "rebase (finish): returning to refs/heads/dev",
                ReflogActionDto::Rebase,
                "returning to refs/heads/dev",
            ),
            (
                "rebase -i (start): checkout main",
                ReflogActionDto::Rebase,
                "checkout main",
            ),
            (
                "merge dev: Fast-forward",
                ReflogActionDto::Merge,
                "dev: Fast-forward",
            ),
            ("pull: Fast-forward", ReflogActionDto::Pull, "Fast-forward"),
            ("cherry-pick: fix: x", ReflogActionDto::CherryPick, "fix: x"),
            (
                "revert: Revert \"x\"",
                ReflogActionDto::Revert,
                "Revert \"x\"",
            ),
            (
                "branch: Created from HEAD",
                ReflogActionDto::Branch,
                "Created from HEAD",
            ),
            (
                "clone: from https://x/y.git",
                ReflogActionDto::Clone,
                "from https://x/y.git",
            ),
            ("update by push", ReflogActionDto::Other, "update by push"),
        ];
        for (subject, action, message) in cases {
            assert_eq!(
                classify_reflog_subject(subject),
                (action, message.to_string()),
                "{subject}"
            );
        }
    }

    #[test]
    fn f_25_parsea_el_reflog_con_fecha_y_reconstruye_el_selector() {
        let out = "aca7817\u{1f}HEAD@{2026-12-08T18:32:54+01:00}\u{1f}commit (amend): amended\n\
                   1bb7ce9\u{1f}HEAD@{2026-12-08T18:30:00+01:00}\u{1f}reset: moving to HEAD~1\n\n";
        let entries = parse_reflog(out, "HEAD");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].selector, "HEAD@{0}");
        assert_eq!(entries[0].hash, "aca7817");
        assert_eq!(entries[0].action, ReflogActionDto::Amend);
        assert_eq!(entries[0].date, "2026-12-08T18:32:54+01:00");
        assert_eq!(entries[1].selector, "HEAD@{1}");
        assert_eq!(entries[1].message, "moving to HEAD~1");
    }

    #[test]
    fn f_25_4_parsea_los_commits_colgantes_de_fsck() {
        let out = "Checking object directories\n\
                   dangling blob 1111111111111111111111111111111111111111\n\
                   dangling commit 2222222222222222222222222222222222222222\n\
                   unreachable tree 3333333333333333333333333333333333333333\n\
                   dangling commit 4444444444444444444444444444444444444444\n\
                   dangling commit -x\n";
        assert_eq!(
            parse_dangling_commits(out),
            vec![
                "2222222222222222222222222222222222222222",
                "4444444444444444444444444444444444444444"
            ]
        );
        let shown = "2222\u{1f}wip: algo\u{1f}Ana\u{1f}2026-12-08T10:00:00+01:00\n\
                     4444\u{1f}\u{1f}\u{1f}\n";
        let lost = parse_lost_commits(shown);
        assert_eq!(lost.len(), 2);
        assert_eq!(lost[0].summary, "wip: algo");
        assert_eq!(lost[0].date, "2026-12-08T10:00:00+01:00");
        assert_eq!(lost[1].author, "");
    }

    #[test]
    fn f_25_el_reflog_vacio_o_incompleto_no_falla() {
        assert!(parse_reflog("", "HEAD").is_empty());
        let e = parse_reflog("abc\u{1f}main@{x}", "main");
        assert_eq!(e[0].selector, "main@{0}");
        assert_eq!(e[0].action, ReflogActionDto::Other);
    }
}
