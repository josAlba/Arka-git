//! F-21.33: historial para la revisión de commits (git CLI, solo lectura).

use arka_core::memory::application::ports::{CommitInfo, CommitLog};
use arka_core::shared::AppResult;
use async_trait::async_trait;

use crate::git::GitRunner;
use crate::git_args;

const RECORD: char = '\u{1e}';
const FIELD: char = '\u{1f}';
const END_HEADER: char = '\u{1d}';
/// `%H %P %an %aI %ct %s %b`, separados por 0x1f y con la cabecera cerrada por 0x1d.
const FORMAT: &str = "--format=%x1e%H%x1f%P%x1f%an%x1f%aI%x1f%ct%x1f%s%x1f%b%x1d";

/// Adaptador de `CommitLog` sobre `git log`/`git show`.
pub struct GitCommitLog {
    git: GitRunner,
}

impl GitCommitLog {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    async fn ref_exists(&self, repo: &str, reference: &str) -> bool {
        self.git
            .try_exec(
                repo,
                &git_args!["rev-parse", "--verify", "--quiet", reference],
            )
            .await
            .is_some_and(|out| !out.trim().is_empty())
    }

    async fn log(&self, repo: &str, extra: Vec<String>) -> AppResult<Vec<CommitInfo>> {
        let mut args = git_args![
            "log",
            "--no-color",
            "--no-renames",
            "--diff-merges=first-parent",
            "--numstat",
            FORMAT
        ];
        args.extend(extra);
        let out = self.git.exec(repo, &args).await?;
        Ok(parse_log(&out))
    }
}

fn is_sha(s: &str) -> bool {
    (7..=64).contains(&s.len()) && s.chars().all(|c| c.is_ascii_hexdigit())
}

/// Interpreta la salida de `git log` con `FORMAT` y `--numstat`.
pub fn parse_log(out: &str) -> Vec<CommitInfo> {
    out.split(RECORD)
        .filter(|r| !r.trim().is_empty())
        .filter_map(|record| {
            let (header, stats) = record.split_once(END_HEADER)?;
            let fields: Vec<&str> = header.splitn(7, FIELD).collect();
            if fields.len() < 7 {
                return None;
            }
            let mut commit = CommitInfo {
                sha: fields[0].trim().to_string(),
                parents: fields[1].split_whitespace().count() as u32,
                author: fields[2].to_string(),
                date: fields[3].to_string(),
                timestamp: fields[4].trim().parse().unwrap_or(0),
                subject: fields[5].to_string(),
                body: fields[6].trim().to_string(),
                ..CommitInfo::default()
            };
            for line in stats.lines() {
                let mut parts = line.splitn(3, '\t');
                let (Some(ins), Some(del), Some(path)) = (parts.next(), parts.next(), parts.next())
                else {
                    continue;
                };
                commit.insertions += ins.parse::<u32>().unwrap_or(0);
                commit.deletions += del.parse::<u32>().unwrap_or(0);
                commit.paths.push(path.trim_matches('"').to_string());
            }
            Some(commit)
        })
        .collect()
}

#[async_trait]
impl CommitLog for GitCommitLog {
    async fn main_branch(&self, repo: &str) -> AppResult<Option<String>> {
        let remote_head = self
            .git
            .try_exec(
                repo,
                &git_args![
                    "symbolic-ref",
                    "--quiet",
                    "--short",
                    "refs/remotes/origin/HEAD"
                ],
            )
            .await
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(remote) = remote_head {
            let name = remote.trim_start_matches("origin/").to_string();
            if self.ref_exists(repo, &format!("refs/heads/{name}")).await {
                return Ok(Some(name));
            }
            return Ok(Some(remote));
        }
        for name in ["main", "master", "trunk"] {
            if self.ref_exists(repo, &format!("refs/heads/{name}")).await {
                return Ok(Some(name.to_string()));
            }
        }
        Ok(None)
    }

    async fn first_parent(&self, repo: &str, rev: &str, limit: u32) -> AppResult<Vec<CommitInfo>> {
        // `--end-of-options` impide que una rama con nombre raro se lea como opción.
        self.log(
            repo,
            git_args![
                "--first-parent",
                format!("--max-count={}", limit.max(1)),
                "--end-of-options",
                rev
            ],
        )
        .await
    }

    async fn commits(&self, repo: &str, shas: &[String]) -> AppResult<Vec<CommitInfo>> {
        let shas: Vec<String> = shas.iter().filter(|s| is_sha(s)).cloned().collect();
        if shas.is_empty() {
            return Ok(Vec::new());
        }
        let mut extra = git_args!["--no-walk=unsorted", "--end-of-options"];
        extra.extend(shas);
        self.log(repo, extra).await
    }

    async fn diff(&self, repo: &str, sha: &str, max_bytes: usize) -> AppResult<String> {
        if !is_sha(sha) {
            return Ok(String::new());
        }
        let mut out = self
            .git
            .exec(
                repo,
                &git_args![
                    "show",
                    "--format=",
                    "--no-color",
                    "--no-ext-diff",
                    "--no-renames",
                    "--diff-merges=first-parent",
                    "--end-of-options",
                    sha
                ],
            )
            .await?;
        if out.len() > max_bytes {
            let mut end = max_bytes;
            while !out.is_char_boundary(end) {
                end -= 1;
            }
            out.truncate(end);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use tempfile::tempdir;

    fn git(repo: &std::path::Path, args: &[&str]) {
        let status = Command::new("git")
            .current_dir(repo)
            .args([
                "-c",
                "user.name=Arka Test",
                "-c",
                "user.email=test@arka.invalid",
            ])
            .args(args)
            .status()
            .expect("git disponible");
        assert!(status.success(), "git {args:?}");
    }

    #[test]
    fn f_21_33_interpreta_log_con_numstat_y_cuerpo_multilinea() {
        let out = format!(
            "{RECORD}aaa{FIELD}p1 p2{FIELD}Ana{FIELD}2026-12-10T10:00:00+01:00{FIELD}1765357200{FIELD}Merge feature{FIELD}línea 1\nlínea 2{END_HEADER}\n\n3\t1\tsrc/a.rs\n-\t-\timg.png\n{RECORD}bbb{FIELD}p0{FIELD}Luis{FIELD}2026-12-09T10:00:00+01:00{FIELD}1765270800{FIELD}fix{FIELD}{END_HEADER}\n"
        );
        let commits = parse_log(&out);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].sha, "aaa");
        assert!(commits[0].is_merge());
        assert_eq!(commits[0].body, "línea 1\nlínea 2");
        assert_eq!(commits[0].paths, vec!["src/a.rs", "img.png"]);
        assert_eq!((commits[0].insertions, commits[0].deletions), (3, 1));
        assert_eq!(commits[1].parents, 1);
        assert!(commits[1].paths.is_empty());
        assert_eq!(commits[1].timestamp, 1_765_270_800);
    }

    #[tokio::test]
    async fn f_21_33_lee_la_rama_principal_por_primer_padre_y_el_diff_del_merge() {
        let dir = tempdir().unwrap();
        let repo = dir.path();
        git(repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("a.rs"), "fn a() {}\n").unwrap();
        git(repo, &["add", "."]);
        git(repo, &["commit", "-qm", "inicio"]);
        git(repo, &["checkout", "-qb", "feature"]);
        std::fs::write(repo.join("b.rs"), "fn b() {}\n").unwrap();
        git(repo, &["add", "."]);
        git(repo, &["commit", "-qm", "feat: b"]);
        git(repo, &["checkout", "-q", "main"]);
        git(
            repo,
            &["merge", "-q", "--no-ff", "-m", "Merge feature", "feature"],
        );

        let log = GitCommitLog::new(GitRunner::new());
        let path = repo.to_string_lossy().to_string();
        assert_eq!(
            log.main_branch(&path).await.unwrap().as_deref(),
            Some("main")
        );
        let commits = log.first_parent(&path, "main", 10).await.unwrap();
        assert_eq!(
            commits
                .iter()
                .map(|c| c.subject.as_str())
                .collect::<Vec<_>>(),
            ["Merge feature", "inicio"],
            "el commit de la rama no aparece: el merge lo representa"
        );
        assert!(commits[0].is_merge());
        assert_eq!(commits[0].paths, vec!["b.rs"]);
        let diff = log.diff(&path, &commits[0].sha, 10_000).await.unwrap();
        assert!(diff.contains("+fn b() {}"));
        let again = log
            .commits(&path, &[commits[1].sha.clone(), "--all".into()])
            .await
            .unwrap();
        assert_eq!(again.len(), 1);
        assert_eq!(log.diff(&path, "--output=x", 100).await.unwrap(), "");
    }
}
