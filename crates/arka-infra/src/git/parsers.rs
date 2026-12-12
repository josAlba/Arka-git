//! Parsers de formatos estables de git (`--format` con `%x1f`/`%x1e`, `--porcelain=v2 -z`, `-z`).

use arka_contract::{
    BranchDto, BranchKind, CommitFileDto, FileChangeDto, FileState, SubmoduleChangeDto, TagDto,
};
use arka_core::version_control::application::ports::{LogEntry, RepoStatus};

/// Formato de `git log` para [`parse_log`].
pub const LOG_FORMAT: &str = "%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%D%x1f%s%x1e";

/// Formato de `git for-each-ref` para [`parse_refs`].
pub const BRANCH_FORMAT: &str =
    "%(refname)%1f%(objectname)%1f%(upstream:short)%1f%(upstream:track,nobracket)%1f%(HEAD)";

/// Formato de `git show -s` para el detalle de un commit.
pub const DETAIL_FORMAT: &str = "%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%cn%x1f%cI%x1f%s%x1f%b";

/// F-09: formato de `git stash list` para `parse_stash_list`.
pub const STASH_LIST_FORMAT: &str = "%gd%x1f%H%x1f%ci%x1f%gs";

/// F-10: formato de `git for-each-ref refs/tags` para `parse_tag_list`.
pub const TAG_LIST_FORMAT: &str = "%(refname:short)%1f%(objecttype)%1f%(objectname)%1f%(*objectname)%1f%(creatordate:iso-strict)%1f%(contents:subject)";

const US: char = '\x1f';
const RS: char = '\x1e';

fn field(parts: &[&str], i: usize) -> String {
    parts.get(i).copied().unwrap_or_default().to_string()
}

fn split_words(s: &str) -> Vec<String> {
    s.split(' ')
        .filter(|x| !x.is_empty())
        .map(str::to_string)
        .collect()
}

/// Registros separados por `\x1e`, campos por `\x1f`.
pub fn parse_log(stdout: &str) -> Vec<LogEntry> {
    stdout
        .split(RS)
        .map(|r| {
            r.strip_prefix("\r\n")
                .or_else(|| r.strip_prefix('\n'))
                .unwrap_or(r)
        })
        .filter(|r| !r.trim().is_empty())
        .map(|record| {
            let p: Vec<&str> = record.split(US).collect();
            LogEntry {
                hash: field(&p, 0),
                parents: split_words(&field(&p, 1)),
                author_name: field(&p, 2),
                author_email: field(&p, 3),
                date: field(&p, 4),
                decoration: field(&p, 5),
                summary: field(&p, 6),
            }
        })
        .collect()
}

fn xy(c: Option<char>) -> FileState {
    match c {
        Some('M') => FileState::Modified,
        Some('T') => FileState::Typechange,
        Some('A') => FileState::Added,
        Some('D') => FileState::Deleted,
        Some('R') => FileState::Renamed,
        Some('C') => FileState::Copied,
        Some('U') => FileState::Conflicted,
        _ => FileState::Unmodified,
    }
}

/// Une los campos desde `from` (las rutas pueden contener espacios).
fn tail(parts: &[&str], from: usize) -> String {
    parts.get(from..).map(|p| p.join(" ")).unwrap_or_default()
}

/// Parser de `git status --porcelain=v2 -z --branch --untracked-files=all`.
/// Devuelve `operation: None`: la operación en curso la detecta el adaptador.
pub fn parse_status_v2(stdout: &str) -> RepoStatus {
    let mut r = RepoStatus::default();
    let tokens: Vec<&str> = stdout.split('\0').collect();
    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i];
        i += 1;
        if t.is_empty() {
            continue;
        }
        if let Some(header) = t.strip_prefix("# ") {
            let (key, value) = header.split_once(' ').unwrap_or((header, ""));
            match key {
                "branch.oid" => r.head = (value != "(initial)").then(|| value.to_string()),
                "branch.head" => r.branch = (value != "(detached)").then(|| value.to_string()),
                "branch.upstream" => r.upstream = Some(value.to_string()),
                "branch.ab" => {
                    let mut it = value.split(' ');
                    let ahead = it
                        .next()
                        .and_then(|a| a.strip_prefix('+'))
                        .and_then(|a| a.parse().ok());
                    let behind = it
                        .next()
                        .and_then(|b| b.strip_prefix('-'))
                        .and_then(|b| b.parse().ok());
                    if let (Some(a), Some(b)) = (ahead, behind) {
                        r.ahead = a;
                        r.behind = b;
                    }
                }
                _ => {}
            }
            continue;
        }
        let parts: Vec<&str> = t.split(' ').collect();
        let mut code = parts.get(1).copied().unwrap_or_default().chars();
        let (x, y) = (code.next(), code.next());
        // F-26.1: el tercer campo es `N...` o `S<c><m><u>` si la entrada es un submódulo.
        if matches!(t.as_bytes()[0], b'1' | b'2')
            && let Some(sub) = parts.get(2).and_then(|s| s.strip_prefix('S'))
        {
            let flags: Vec<char> = sub.chars().collect();
            let path = if t.as_bytes()[0] == b'1' {
                tail(&parts, 8)
            } else {
                tail(&parts, 9)
            };
            r.submodules.push(SubmoduleChangeDto {
                path,
                commit_changed: flags.first() == Some(&'C'),
                modified: flags.get(1) == Some(&'M'),
                untracked: flags.get(2) == Some(&'U'),
            });
        }
        match t.as_bytes()[0] {
            b'?' => r.files.push(FileChangeDto {
                path: t.get(2..).unwrap_or_default().to_string(),
                original_path: None,
                index: FileState::Untracked,
                worktree: FileState::Untracked,
            }),
            b'1' => r.files.push(FileChangeDto {
                path: tail(&parts, 8),
                original_path: None,
                index: xy(x),
                worktree: xy(y),
            }),
            b'2' => {
                let original = tokens.get(i).map(|s| s.to_string());
                i += 1;
                r.files.push(FileChangeDto {
                    path: tail(&parts, 9),
                    original_path: original,
                    index: xy(x),
                    worktree: xy(y),
                });
            }
            b'u' => r.files.push(FileChangeDto {
                path: tail(&parts, 10),
                original_path: None,
                index: FileState::Conflicted,
                worktree: FileState::Conflicted,
            }),
            _ => {} // '!' (ignorados) y líneas desconocidas
        }
    }
    r
}

fn track_count(track: &str, word: &str) -> u32 {
    track
        .split(',')
        .map(str::trim)
        .find_map(|p| p.strip_prefix(word).and_then(|n| n.trim().parse().ok()))
        .unwrap_or(0)
}

/// Ramas locales, remotas y tags de `git for-each-ref --format=BRANCH_FORMAT`.
pub fn parse_refs(
    stdout: &str,
    remotes: &[String],
) -> (Vec<BranchDto>, Vec<BranchDto>, Vec<TagDto>) {
    let mut local = Vec::new();
    let mut remote = Vec::new();
    let mut tags = Vec::new();
    for line in stdout.lines().filter(|l| !l.is_empty()) {
        let p: Vec<&str> = line.split(US).collect();
        let (reference, head, upstream, track, star) = (
            field(&p, 0),
            field(&p, 1),
            field(&p, 2),
            field(&p, 3),
            field(&p, 4),
        );
        if let Some(short) = reference.strip_prefix("refs/heads/") {
            local.push(BranchDto {
                short_name: short.to_string(),
                name: reference.clone(),
                kind: BranchKind::Local,
                remote: None,
                head,
                is_current: star == "*",
                upstream: (!upstream.is_empty()).then_some(upstream),
                ahead: track_count(&track, "ahead "),
                behind: track_count(&track, "behind "),
                counterpart: false,
            });
        } else if let Some(short) = reference.strip_prefix("refs/remotes/") {
            if short.ends_with("/HEAD") {
                continue;
            }
            let r = remotes
                .iter()
                .find(|x| short.starts_with(&format!("{x}/")))
                .cloned()
                .unwrap_or_else(|| short.split('/').next().unwrap_or_default().to_string());
            remote.push(BranchDto {
                short_name: short.to_string(),
                name: reference.clone(),
                kind: BranchKind::Remote,
                remote: Some(r),
                head,
                is_current: false,
                upstream: None,
                ahead: 0,
                behind: 0,
                counterpart: false,
            });
        } else if let Some(name) = reference.strip_prefix("refs/tags/") {
            tags.push(TagDto {
                name: name.to_string(),
                head,
            });
        }
    }
    let upstreams: Vec<String> = local.iter().filter_map(|l| l.upstream.clone()).collect();
    for l in &mut local {
        l.counterpart = l
            .upstream
            .as_ref()
            .is_some_and(|u| remote.iter().any(|r| &r.short_name == u));
    }
    for r in &mut remote {
        r.counterpart = upstreams.contains(&r.short_name);
    }
    (local, remote, tags)
}

/// Une `diff-tree --name-status -z` y `--numstat -z`.
pub fn parse_commit_files(name_status: &str, numstat: &str) -> Vec<CommitFileDto> {
    let mut files = Vec::new();
    let t: Vec<&str> = name_status.split('\0').filter(|x| !x.is_empty()).collect();
    let mut i = 0;
    while i < t.len() {
        let status = t[i].chars().next().map(String::from).unwrap_or_default();
        if status == "R" || status == "C" {
            files.push(CommitFileDto {
                status,
                original_path: t.get(i + 1).map(|s| s.to_string()),
                path: t.get(i + 2).copied().unwrap_or_default().to_string(),
                additions: 0,
                deletions: 0,
            });
            i += 3;
        } else {
            files.push(CommitFileDto {
                status,
                original_path: None,
                path: t.get(i + 1).copied().unwrap_or_default().to_string(),
                additions: 0,
                deletions: 0,
            });
            i += 2;
        }
    }

    let n: Vec<&str> = numstat.split('\0').collect();
    let mut stats: Vec<(String, (u32, u32))> = Vec::new();
    let mut i = 0;
    while i < n.len() {
        let rec = n[i];
        i += 1;
        if rec.trim().is_empty() {
            continue;
        }
        let mut cols = rec.splitn(3, '\t');
        let num = |s: Option<&str>| s.and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0);
        let add = num(cols.next());
        let del = num(cols.next());
        let path = cols.next().unwrap_or_default();
        if path.is_empty() {
            // renombrado: los dos tokens siguientes son origen y destino
            let dest = n.get(i + 1).copied().unwrap_or_default();
            stats.push((dest.to_string(), (add, del)));
            i += 2;
        } else {
            let path = path.strip_prefix('\n').unwrap_or(path);
            stats.push((path.to_string(), (add, del)));
        }
    }
    for f in &mut files {
        if let Some((_, (a, d))) = stats.iter().rev().find(|(p, _)| p == &f.path) {
            f.additions = *a;
            f.deletions = *d;
        }
    }
    files
}

/// Resultado de una referencia en `git push --porcelain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushedRef {
    /// Referencia destino en el remoto (`refs/tags/v1.0.0`).
    pub dst: String,
    /// `false` si git la rechazó (`!`).
    pub ok: bool,
    /// Resumen de git (`[new tag]`, `[rejected] (already exists)`, `[up to date]`…).
    pub summary: String,
}

/// `git push --porcelain`: una línea `<flag>\t<src>:<dst>\t<resumen>` por referencia.
/// Ignora `To <url>`, `Done` y cualquier otra línea.
pub fn parse_push_porcelain(out: &str) -> Vec<PushedRef> {
    out.lines()
        .filter_map(|line| {
            let mut cols = line.splitn(3, '\t');
            let flag = cols.next()?;
            let refs = cols.next()?;
            let summary = cols.next().unwrap_or_default();
            if flag.chars().count() != 1 || !" +-*!=".contains(flag) {
                return None;
            }
            let dst = refs.rsplit_once(':').map_or(refs, |(_, d)| d);
            Some(PushedRef {
                dst: dst.to_string(),
                ok: flag != "!",
                summary: summary.trim().to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_10_push_porcelain_da_un_resultado_por_referencia() {
        let out = include_str!("../../tests/fixtures/push-porcelain-tags.txt");
        let refs = parse_push_porcelain(out);
        let r = |dst: &str| refs.iter().find(|r| r.dst == dst).cloned().unwrap();
        assert_eq!(refs.len(), 3, "{refs:?}");
        assert!(!r("refs/tags/v1.0.0").ok);
        assert!(r("refs/tags/v1.0.0").summary.contains("rejected"));
        assert!(r("refs/tags/v2.0.0").ok);
        assert!(r("refs/tags/versión-ñ").ok);
        assert!(parse_push_porcelain("To x\nDone\n").is_empty());
    }

    #[test]
    fn f_26_status_marca_las_entradas_que_son_submodulos() {
        let out = "1 .M S.M. 160000 160000 160000 aaa bbb vendor/lib\0\
                   1 M. SC.. 160000 160000 160000 aaa ccc docs/theme\0\
                   1 .M N... 100644 100644 100644 aaa bbb README.md\0";
        let s = parse_status_v2(out);
        assert_eq!(s.files.len(), 3);
        assert_eq!(
            s.submodules,
            vec![
                SubmoduleChangeDto {
                    path: "vendor/lib".into(),
                    commit_changed: false,
                    modified: true,
                    untracked: false,
                },
                SubmoduleChangeDto {
                    path: "docs/theme".into(),
                    commit_changed: true,
                    modified: false,
                    untracked: false,
                },
            ]
        );
    }

    fn fc(
        path: &str,
        original: Option<&str>,
        index: FileState,
        worktree: FileState,
    ) -> FileChangeDto {
        FileChangeDto {
            path: path.into(),
            original_path: original.map(Into::into),
            index,
            worktree,
        }
    }

    #[test]
    fn parse_log_registros_separados_por_rs() {
        let out = "a1\x1fp1 p2\x1fAna\x1fana@x.com\x1f2026-11-01T10:00:00+01:00\x1fHEAD -> main, origin/main\x1fMerge x\x1e\nb2\x1f\x1fLuis\x1fl@y.com\x1f2026-10-01T10:00:00Z\x1f\x1finicial\x1e\n";
        assert_eq!(
            parse_log(out),
            vec![
                LogEntry {
                    hash: "a1".into(),
                    parents: vec!["p1".into(), "p2".into()],
                    author_name: "Ana".into(),
                    author_email: "ana@x.com".into(),
                    date: "2026-11-01T10:00:00+01:00".into(),
                    decoration: "HEAD -> main, origin/main".into(),
                    summary: "Merge x".into(),
                },
                LogEntry {
                    hash: "b2".into(),
                    parents: vec![],
                    author_name: "Luis".into(),
                    author_email: "l@y.com".into(),
                    date: "2026-10-01T10:00:00Z".into(),
                    decoration: String::new(),
                    summary: "inicial".into(),
                },
            ]
        );
    }

    #[test]
    fn parse_log_admite_unicode() {
        let out = "c3\x1f\x1fJosé Ñúñez\x1fj@x.com\x1f2026-01-01T00:00:00Z\x1ftag: v1.0\x1ffeat: añade ✨ emojis\x1e\n";
        let e = &parse_log(out)[0];
        assert_eq!(e.author_name, "José Ñúñez");
        assert_eq!(e.summary, "feat: añade ✨ emojis");
    }

    #[test]
    fn parse_status_cabeceras_renombrados_conflictos_y_untracked_con_espacios() {
        let out = [
            "# branch.oid abc123",
            "# branch.head main",
            "# branch.upstream origin/main",
            "# branch.ab +2 -1",
            "1 M. N... 100644 100644 100644 h1 h2 src/a b.ts",
            "1 .M N... 100644 100644 100644 h1 h2 c.ts",
            "2 R. N... 100644 100644 100644 h1 h2 R100 nuevo.ts",
            "viejo.ts",
            "u UU N... 100644 100644 100644 100644 h1 h2 h3 conflicto.ts",
            "? nuevo archivo.txt",
            "",
        ]
        .join("\0");
        let s = parse_status_v2(&out);
        assert_eq!(s.head.as_deref(), Some("abc123"));
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert_eq!(s.upstream.as_deref(), Some("origin/main"));
        assert_eq!((s.ahead, s.behind), (2, 1));
        assert_eq!(
            s.files,
            vec![
                fc(
                    "src/a b.ts",
                    None,
                    FileState::Modified,
                    FileState::Unmodified
                ),
                fc("c.ts", None, FileState::Unmodified, FileState::Modified),
                fc(
                    "nuevo.ts",
                    Some("viejo.ts"),
                    FileState::Renamed,
                    FileState::Unmodified
                ),
                fc(
                    "conflicto.ts",
                    None,
                    FileState::Conflicted,
                    FileState::Conflicted
                ),
                fc(
                    "nuevo archivo.txt",
                    None,
                    FileState::Untracked,
                    FileState::Untracked
                ),
            ]
        );
    }

    #[test]
    fn parse_status_repo_recien_creado_y_head_desacoplado() {
        let s = parse_status_v2("# branch.oid (initial)\0# branch.head main\0");
        assert_eq!((s.head, s.branch.as_deref()), (None, Some("main")));
        assert_eq!(
            parse_status_v2("# branch.oid abc\0# branch.head (detached)\0").branch,
            None
        );
    }

    #[test]
    fn parse_status_ignora_ignorados() {
        assert!(parse_status_v2("! build/\0").files.is_empty());
    }

    #[test]
    fn parse_refs_clasifica_locales_remotas_y_tags() {
        let out = [
            "refs/heads/main\x1fa1\x1forigin/main\x1fahead 2, behind 1\x1f*",
            "refs/heads/solo-local\x1fb1\x1f\x1f\x1f ",
            "refs/remotes/origin/HEAD\x1fa1\x1f\x1f\x1f ",
            "refs/remotes/origin/main\x1fa0\x1f\x1f\x1f ",
            "refs/remotes/origin/feature/x\x1fc1\x1f\x1f\x1f ",
            "refs/tags/v1.0\x1fd1\x1f\x1f\x1f ",
        ]
        .join("\n");
        let (local, remote, tags) = parse_refs(&out, &["origin".to_string()]);
        let l: Vec<_> = local
            .iter()
            .map(|b| {
                (
                    b.short_name.as_str(),
                    b.is_current,
                    b.ahead,
                    b.behind,
                    b.counterpart,
                )
            })
            .collect();
        assert_eq!(
            l,
            vec![
                ("main", true, 2, 1, true),
                ("solo-local", false, 0, 0, false)
            ]
        );
        let r: Vec<_> = remote
            .iter()
            .map(|b| (b.short_name.as_str(), b.remote.as_deref(), b.counterpart))
            .collect();
        assert_eq!(
            r,
            vec![
                ("origin/main", Some("origin"), true),
                ("origin/feature/x", Some("origin"), false)
            ]
        );
        assert_eq!(
            tags,
            vec![TagDto {
                name: "v1.0".into(),
                head: "d1".into()
            }]
        );
    }

    #[test]
    fn parse_refs_solo_ahead_o_behind() {
        let out = "refs/heads/a\x1fh\x1forigin/a\x1fbehind 3\x1f \nrefs/heads/b\x1fh\x1forigin/b\x1fgone\x1f ";
        let (local, _, _) = parse_refs(out, &[]);
        assert_eq!((local[0].ahead, local[0].behind), (0, 3));
        assert_eq!((local[1].ahead, local[1].behind), (0, 0));
    }

    #[test]
    fn parse_commit_files_combina_estado_y_lineas() {
        let ns = ["M", "a.ts", "R090", "old.ts", "new.ts", "A", "img.png", ""].join("\0");
        let num = [
            "3\t1\ta.ts",
            "1\t1\t",
            "old.ts",
            "new.ts",
            "-\t-\timg.png",
            "",
        ]
        .join("\0");
        assert_eq!(
            parse_commit_files(&ns, &num),
            vec![
                CommitFileDto {
                    status: "M".into(),
                    original_path: None,
                    path: "a.ts".into(),
                    additions: 3,
                    deletions: 1
                },
                CommitFileDto {
                    status: "R".into(),
                    original_path: Some("old.ts".into()),
                    path: "new.ts".into(),
                    additions: 1,
                    deletions: 1
                },
                CommitFileDto {
                    status: "A".into(),
                    original_path: None,
                    path: "img.png".into(),
                    additions: 0,
                    deletions: 0
                },
            ]
        );
    }

    // ── Fixtures capturadas de git real (tests/fixtures/), con espacios, unicode y renombrados ──

    #[test]
    fn fixture_real_status_v2() {
        let out = include_str!("../../tests/fixtures/status-v2.z");
        let s = parse_status_v2(out);
        assert_eq!(s.branch.as_deref(), Some("main"));
        assert!(s.head.is_some());
        assert_eq!(
            (s.upstream.as_deref(), s.ahead, s.behind),
            (Some("origin/main"), 2, 0)
        );
        assert_eq!(
            s.files,
            vec![
                fc(
                    "renombrado ✨.txt",
                    Some("original.txt"),
                    FileState::Renamed,
                    FileState::Unmodified
                ),
                fc(
                    "sucio.txt",
                    None,
                    FileState::Unmodified,
                    FileState::Modified
                ),
                fc(
                    "ñandú con espacios.txt",
                    None,
                    FileState::Modified,
                    FileState::Unmodified
                ),
                fc(
                    "nuevo 日本.txt",
                    None,
                    FileState::Untracked,
                    FileState::Untracked
                ),
            ]
        );
    }

    #[test]
    fn fixture_real_diff_tree() {
        let ns = include_str!("../../tests/fixtures/diff-tree-name-status.z");
        let num = include_str!("../../tests/fixtures/diff-tree-numstat.z");
        assert_eq!(
            parse_commit_files(ns, num),
            vec![
                CommitFileDto {
                    status: "R".into(),
                    original_path: Some("original.txt".into()),
                    path: "renombrado ✨.txt".into(),
                    additions: 0,
                    deletions: 0,
                },
                CommitFileDto {
                    status: "M".into(),
                    original_path: None,
                    path: "ñandú con espacios.txt".into(),
                    additions: 1,
                    deletions: 1
                },
            ]
        );
    }

    #[test]
    fn fixture_real_log() {
        let out = include_str!("../../tests/fixtures/log.txt");
        let log = parse_log(out);
        let s: Vec<_> = log
            .iter()
            .map(|e| (e.summary.as_str(), e.author_name.as_str(), e.parents.len()))
            .collect();
        assert_eq!(
            s,
            vec![
                ("feat: renombra y cambia ✨", "José Ñúñez", 1),
                ("chore: inicial", "José Ñúñez", 0)
            ]
        );
        assert!(log[0].decoration.contains("HEAD -> main"));
        assert!(log[0].decoration.contains("tag: v1.0"));
    }

    #[test]
    fn fixture_real_for_each_ref() {
        let out = include_str!("../../tests/fixtures/for-each-ref.txt");
        let (local, remote, tags) = parse_refs(out, &["origin".to_string()]);
        let l: Vec<_> = local
            .iter()
            .map(|b| (b.short_name.as_str(), b.is_current, b.ahead, b.counterpart))
            .collect();
        assert_eq!(
            l,
            vec![("feature/ñ", false, 0, false), ("main", true, 1, true)]
        );
        assert_eq!(
            remote
                .iter()
                .map(|b| b.short_name.as_str())
                .collect::<Vec<_>>(),
            vec!["origin/main"]
        );
        assert_eq!(
            tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            vec!["v1.0"]
        );
    }
}
