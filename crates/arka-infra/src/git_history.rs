//! F-21.8/F-21.9: historia de símbolos y evidencia de decisiones con git local.
//!
//! Sin `gh` ni red: las consultas degradan a `git log --follow` y a la documentación del
//! repositorio. La incertidumbre se hace explícita con [`ConfidenceDto::Ambiguous`].

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use arka_contract::{ConfidenceDto, DecisionEvidenceDto, SymbolEvolutionStepDto};
use arka_core::memory::application::ports::HistorySource;
use arka_core::shared::AppResult;
use async_trait::async_trait;

use crate::git::GitRunner;
use crate::git_args;

/// Máximo de evidencias que devuelve una consulta de decisiones.
const MAX_EVIDENCE: usize = 20;
/// Límite de archivos de documentación que se leen para no bloquear la UI.
const MAX_DOC_FILES: usize = 200;
/// Límite de carpetas recorridas bajo `docs/`.
const MAX_DOC_DIRS: usize = 500;
/// Recorte de los textos de evidencia.
const TEXT_LIMIT: usize = 700;

/// Marcadores que indican que un commit explica el *porqué* de un cambio.
const REASON_MARKERS: &[&str] = &[
    "because",
    "porque",
    "ya que",
    "debido a",
    "motivo",
    "razón",
    "razon",
    "reason",
    "decision",
    "decisión",
    "decided",
    "to avoid",
    "para evitar",
    "due to",
];

/// Adaptador de historia local: `git log` acotado por archivo/símbolo y evidencia documental.
#[derive(Clone)]
pub struct GitHistorySource {
    runner: GitRunner,
}

impl GitHistorySource {
    pub fn new(runner: GitRunner) -> Self {
        Self { runner }
    }

    /// Commits que tocaron `path`, con detección de renombrados (`--follow -M`).
    async fn follow_steps(
        &self,
        repo: &str,
        path: &str,
        limit: usize,
    ) -> Vec<SymbolEvolutionStepDto> {
        let args = git_args![
            "log",
            "--follow",
            "-M",
            "--date=short",
            "--format=%x1e%H%x1f%h%x1f%s%x1f%ad%x1f%p",
            "--name-status",
            "-z",
            format!("--max-count={limit}"),
            "--",
            path
        ];
        let Some(out) = self.runner.try_exec(repo, &args).await else {
            return Vec::new();
        };
        parse_follow(&out, path)
    }

    /// Hashes que `git log -L :símbolo:path` considera del símbolo.
    ///
    /// Si `-L` no puede resolver el símbolo (lenguaje no soportado, símbolo inexistente…)
    /// devuelve `None` para que el llamador use el historial del archivo como aproximación.
    async fn symbol_hashes(&self, repo: &str, path: &str, symbol: &str) -> Option<HashSet<String>> {
        let symbol = symbol.trim();
        if symbol.is_empty() || symbol.contains(['\n', '\r', ':']) || path.contains('\n') {
            return None;
        }
        let spec = format!("-L:{symbol}:{path}");
        let args = git_args!["log", "--no-patch", "--format=%H", spec];
        let out = self.runner.try_exec(repo, &args).await?;
        let hashes: HashSet<String> = out
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect();
        (!hashes.is_empty()).then_some(hashes)
    }

    async fn adr_evidence(&self, repo: &str, topic: &str) -> Vec<DecisionEvidenceDto> {
        let mut files = Vec::new();
        collect_markdown(&Path::new(repo).join("docs").join("adr"), &mut files).await;
        self.evidence_from_files(repo, files, topic, "adr", true)
            .await
    }

    async fn doc_evidence(&self, repo: &str, topic: &str) -> Vec<DecisionEvidenceDto> {
        let root = Path::new(repo);
        let mut files = Vec::new();
        if let Ok(mut entries) = tokio::fs::read_dir(root).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.starts_with("readme") && entry.file_type().await.is_ok_and(|t| t.is_file())
                {
                    files.push(entry.path());
                }
            }
        }
        collect_markdown(&root.join("docs"), &mut files).await;
        files.sort();
        files.dedup();
        // Los ADR ya entran como evidencia documentada con su propia fuente.
        files.retain(|path| !relative_path(repo, path).starts_with("docs/adr/"));
        self.evidence_from_files(repo, files, topic, "doc", false)
            .await
    }

    async fn evidence_from_files(
        &self,
        repo: &str,
        files: Vec<PathBuf>,
        topic: &str,
        source: &str,
        documented: bool,
    ) -> Vec<DecisionEvidenceDto> {
        let topic_lower = topic.to_lowercase();
        let mut evidence = Vec::new();
        for path in files {
            if evidence.len() >= MAX_EVIDENCE {
                break;
            }
            let Ok(content) = tokio::fs::read_to_string(&path).await else {
                continue;
            };
            let relative = relative_path(repo, &path);
            let name = path.file_name().map_or("", |n| n.to_str().unwrap_or(""));
            let matches = name.to_lowercase().contains(&topic_lower)
                || content.to_lowercase().contains(&topic_lower);
            if !matches {
                continue;
            }
            evidence.push(DecisionEvidenceDto {
                source: source.into(),
                reference: relative,
                text: excerpt_for(&content, topic, TEXT_LIMIT),
                documented,
            });
        }
        evidence
    }

    async fn commit_evidence(&self, repo: &str, topic: &str) -> Vec<DecisionEvidenceDto> {
        let args = git_args![
            "log",
            "--all",
            "-i",
            "--fixed-strings",
            format!("--grep={topic}"),
            "--date=short",
            "--max-count=15",
            "--format=%H%x1f%s%x1f%b%x1e"
        ];
        let Some(out) = self.runner.try_exec(repo, &args).await else {
            return Vec::new();
        };
        parse_commit_evidence(&out)
    }
}

#[async_trait]
impl HistorySource for GitHistorySource {
    async fn symbol_steps(
        &self,
        repo: &str,
        path: &str,
        symbol: &str,
        limit: u32,
    ) -> AppResult<Vec<SymbolEvolutionStepDto>> {
        let limit = limit.clamp(1, 100) as usize;
        let mut steps = self.follow_steps(repo, path, limit).await;
        if steps.is_empty() {
            return Ok(steps);
        }

        match self.symbol_hashes(repo, path, symbol).await {
            Some(hashes) => {
                // `-L` acota a los commits que tocan el símbolo, pero no lista el commit
                // que solo renombra el archivo: se conserva para no perder `previous_path`.
                steps.retain(|step| hashes.contains(&step.hash) || step.previous_path.is_some());
                for step in &mut steps {
                    step.confidence = ConfidenceDto::Extracted;
                }
            }
            None => {
                for step in &mut steps {
                    step.confidence = ConfidenceDto::Ambiguous;
                }
            }
        }
        steps.truncate(limit);
        Ok(steps)
    }

    async fn decision_evidence(
        &self,
        repo: &str,
        topic: &str,
    ) -> AppResult<Vec<DecisionEvidenceDto>> {
        let topic = topic.trim();
        if topic.is_empty() {
            return Ok(Vec::new());
        }
        let mut evidence = self.adr_evidence(repo, topic).await;
        evidence.extend(self.commit_evidence(repo, topic).await);
        evidence.extend(self.doc_evidence(repo, topic).await);
        evidence.truncate(MAX_EVIDENCE);
        Ok(evidence)
    }
}

/// Interpreta la salida de `git log --follow --name-status -z` con registros que empiezan
/// por `0x1e`.
///
/// El historial llega del más reciente al más antiguo. Cuando un commit renombra el archivo,
/// se anota `previous_path` y el resto de commits anteriores se asocian a la ruta antigua.
/// Con `-z` (#415) las rutas llegan tal cual (espacios, comillas, tildes o saltos de línea).
fn parse_follow(output: &str, requested_path: &str) -> Vec<SymbolEvolutionStepDto> {
    let mut steps: Vec<SymbolEvolutionStepDto> = Vec::new();
    let mut current_path = requested_path.replace('\\', "/");

    for record in output.split('\x1e') {
        let (header, rest) = record.split_once('\0').unwrap_or((record, ""));
        let mut parts = header.trim_end_matches('\n').splitn(5, '\x1f');
        let hash = parts.next().unwrap_or_default().trim();
        if hash.is_empty() {
            continue;
        }
        let short_hash = parts.next().unwrap_or_default().trim();
        let summary = parts.next().unwrap_or_default().trim();
        let date = parts.next().unwrap_or_default().trim();
        let mut step = SymbolEvolutionStepDto {
            hash: hash.into(),
            short_hash: short_hash.into(),
            summary: summary.into(),
            date: date.into(),
            path: current_path.clone(),
            confidence: ConfidenceDto::Ambiguous,
            previous_path: None,
        };
        if let Some((old, new)) = find_rename(rest.strip_prefix('\n').unwrap_or(rest)) {
            step.path = new;
            step.previous_path = Some(old.clone());
            current_path = old;
        }
        steps.push(step);
    }
    steps
}

/// Busca un renombrado (`R100\0viejo\0nuevo\0`) entre las entradas `-z` de `--name-status`.
fn find_rename(entries: &str) -> Option<(String, String)> {
    let mut tokens = entries.split('\0');
    while let Some(status) = tokens.next() {
        if status.is_empty() {
            continue;
        }
        // Renombrados y copias llevan dos rutas; el resto, una.
        let first = tokens.next()?;
        if status.starts_with(['R', 'C']) {
            let second = tokens.next()?;
            if status.starts_with('R') && !first.is_empty() && !second.is_empty() {
                return Some((first.to_string(), second.to_string()));
            }
        }
    }
    None
}

/// Interpreta los registros de `git log --format=%H%x1f%s%x1f%b%x1e`.
fn parse_commit_evidence(output: &str) -> Vec<DecisionEvidenceDto> {
    output
        .split('\x1e')
        .filter_map(|record| {
            let record = record.trim();
            if record.is_empty() {
                return None;
            }
            let mut parts = record.splitn(3, '\x1f');
            let hash = parts.next()?.trim();
            if hash.is_empty() {
                return None;
            }
            let subject = parts.next().unwrap_or_default().trim();
            let body = parts.next().unwrap_or_default().trim();
            let text = if body.is_empty() {
                subject.to_string()
            } else {
                format!("{subject}\n\n{body}")
            };
            Some(DecisionEvidenceDto {
                source: "commit".into(),
                reference: hash.into(),
                text: truncate(&text, TEXT_LIMIT),
                documented: has_explicit_reason(subject, body),
            })
        })
        .collect()
}

/// Un commit documenta el motivo si tiene cuerpo y usa un marcador causal explícito.
fn has_explicit_reason(subject: &str, body: &str) -> bool {
    if body.trim().is_empty() {
        return false;
    }
    let text = format!("{subject}\n{body}").to_lowercase();
    REASON_MARKERS.iter().any(|marker| text.contains(marker))
}

/// Recorre `root` (solo `.md`) sin entrar en carpetas de artefactos ni ocultos.
async fn collect_markdown(root: &Path, files: &mut Vec<PathBuf>) {
    let mut dirs = vec![root.to_path_buf()];
    let mut visited = 0usize;
    while let Some(dir) = dirs.pop() {
        visited += 1;
        if visited > MAX_DOC_DIRS || files.len() >= MAX_DOC_FILES {
            return;
        }
        let Ok(mut entries) = tokio::fs::read_dir(&dir).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let Ok(kind) = entry.file_type().await else {
                continue;
            };
            if kind.is_dir() {
                if !is_skipped_dir(&entry.file_name()) {
                    dirs.push(entry.path());
                }
            } else if kind.is_file() && is_markdown(&entry.path()) {
                files.push(entry.path());
                if files.len() >= MAX_DOC_FILES {
                    return;
                }
            }
        }
    }
}

fn is_skipped_dir(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy().to_ascii_lowercase();
    name.starts_with('.')
        || matches!(
            name.as_str(),
            "target" | "node_modules" | "dist" | "build" | ".venv" | "vendor"
        )
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md") || ext.eq_ignore_ascii_case("markdown"))
}

fn relative_path(repo: &str, path: &Path) -> String {
    path.strip_prefix(Path::new(repo))
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Extracto legible alrededor de la primera línea que menciona el tema.
fn excerpt_for(content: &str, topic: &str, max: usize) -> String {
    let topic = topic.to_lowercase();
    let lines: Vec<&str> = content.lines().collect();
    if let Some(start) = lines
        .iter()
        .position(|line| line.to_lowercase().contains(&topic))
    {
        let mut out = String::new();
        for line in lines[start..].iter().take(8) {
            let line = line.trim();
            if line.is_empty() {
                if out.is_empty() {
                    continue;
                }
                break;
            }
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(line);
            if out.chars().count() >= max {
                break;
            }
        }
        return truncate(out.trim(), max);
    }
    let fallback = lines
        .iter()
        .map(|line| line.trim())
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    truncate(fallback, max)
}

fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runner() -> GitRunner {
        GitRunner::new()
            .with_env("GIT_AUTHOR_NAME", "Arka Test")
            .with_env("GIT_AUTHOR_EMAIL", "test@arka.local")
            .with_env("GIT_COMMITTER_NAME", "Arka Test")
            .with_env("GIT_COMMITTER_EMAIL", "test@arka.local")
    }

    async fn init_repo(dir: &Path, runner: &GitRunner) -> String {
        let repo = dir.to_str().unwrap().to_string();
        runner.exec(&repo, &git_args!["init", "-q"]).await.unwrap();
        repo
    }

    async fn commit_all(repo: &str, runner: &GitRunner, message: &str) {
        runner.exec(repo, &git_args!["add", "-A"]).await.unwrap();
        runner
            .exec(repo, &git_args!["commit", "-q", "-m", message])
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn f_21_8_historial_de_archivo_con_commits_reales() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = runner();
        let repo = init_repo(tmp.path(), &runner).await;
        let file = tmp.path().join("lib.rs");

        tokio::fs::write(&file, "fn parser() {\n    let a = 1;\n}\n")
            .await
            .unwrap();
        commit_all(&repo, &runner, "feat: primer parser").await;
        tokio::fs::write(&file, "fn parser() {\n    let a = 2;\n}\n")
            .await
            .unwrap();
        commit_all(&repo, &runner, "fix: corrige parser").await;

        let steps = GitHistorySource::new(runner)
            .symbol_steps(&repo, "lib.rs", "parser", 10)
            .await
            .unwrap();

        assert_eq!(steps.len(), 2);
        assert!(steps.iter().any(|s| s.summary == "fix: corrige parser"));
        assert!(steps.iter().any(|s| s.summary == "feat: primer parser"));
        assert!(steps.iter().all(|s| {
            !s.hash.is_empty()
                && !s.short_hash.is_empty()
                && !s.date.is_empty()
                && s.path == "lib.rs"
                && s.confidence == ConfidenceDto::Extracted
        }));
    }

    #[tokio::test]
    async fn f_21_8_un_renombrado_conserva_la_ruta_anterior() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = runner();
        let repo = init_repo(tmp.path(), &runner).await;

        tokio::fs::write(
            tmp.path().join("lib.rs"),
            "fn parser() {\n    let a = 1;\n}\n",
        )
        .await
        .unwrap();
        commit_all(&repo, &runner, "feat: primer parser").await;
        runner
            .exec(&repo, &git_args!["mv", "lib.rs", "src.rs"])
            .await
            .unwrap();
        commit_all(&repo, &runner, "refactor: mueve parser").await;
        tokio::fs::write(
            tmp.path().join("src.rs"),
            "fn parser() {\n    let a = 2;\n}\n",
        )
        .await
        .unwrap();
        commit_all(&repo, &runner, "fix: ajusta parser").await;

        let steps = GitHistorySource::new(runner)
            .symbol_steps(&repo, "src.rs", "parser", 10)
            .await
            .unwrap();

        let rename = steps
            .iter()
            .find(|s| s.summary == "refactor: mueve parser")
            .expect("el commit de renombrado debe aparecer");
        assert_eq!(rename.path, "src.rs");
        assert_eq!(rename.previous_path.as_deref(), Some("lib.rs"));
        assert!(steps.iter().any(|s| s.path == "lib.rs"));
    }

    /// #415 (auditoría, hallazgo 4): renombrados con rutas raras (espacios, comillas, tildes y
    /// salto de línea) se siguen sin comillas ni recortes.
    #[cfg(unix)]
    #[tokio::test]
    async fn audit_415_un_renombrado_con_rutas_raras_conserva_las_rutas_exactas() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = runner();
        let repo = init_repo(tmp.path(), &runner).await;
        let old = " viejo \"ñ\".rs";
        let new = "nuevo\nsalto é .rs";
        tokio::fs::write(
            tmp.path().join(old),
            "fn parser() {\n    let a = 1;\n    let b = 2;\n}\n",
        )
        .await
        .unwrap();
        commit_all(&repo, &runner, "feat: primer parser").await;
        runner
            .exec(&repo, &git_args!["mv", "--", old, new])
            .await
            .unwrap();
        commit_all(&repo, &runner, "refactor: mueve parser").await;

        let steps = GitHistorySource::new(runner)
            .follow_steps(&repo, new, 10)
            .await;
        assert_eq!(steps.len(), 2, "{steps:?}");
        assert_eq!(steps[0].summary, "refactor: mueve parser");
        assert_eq!(steps[0].path, new);
        assert_eq!(steps[0].previous_path.as_deref(), Some(old));
        assert_eq!(steps[1].path, old);
    }

    #[test]
    fn audit_415_parsea_follow_con_z() {
        let out = "\x1eaaaa\x1faa\x1fdos\x1f2026-01-02\x1fbbbb\0\nM\0otro.rs\0R090\0 a b \0c\nd\0\x1ebbbb\x1fbb\x1funo\x1f2026-01-01\x1f\0\nA\0 a b \0";
        let steps = parse_follow(out, "c\nd");
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].path, "c\nd");
        assert_eq!(steps[0].previous_path.as_deref(), Some(" a b "));
        assert_eq!(steps[1].path, " a b ");
        assert_eq!(steps[1].summary, "uno");
    }

    #[tokio::test]
    async fn f_21_9_evidencia_en_adr_y_commit() {
        let tmp = tempfile::tempdir().unwrap();
        let runner = runner();
        let repo = init_repo(tmp.path(), &runner).await;

        tokio::fs::write(tmp.path().join("lib.rs"), "fn parser() {}\n")
            .await
            .unwrap();
        commit_all(&repo, &runner, "feat: parser estable").await;

        tokio::fs::create_dir_all(tmp.path().join("docs/adr"))
            .await
            .unwrap();
        tokio::fs::write(
            tmp.path().join("docs/adr/0001-parser-propio.md"),
            "# Decisión: parser propio\n\nElegimos un parser propio porque el externo no cubre F-21.\n",
        )
        .await
        .unwrap();
        commit_all(
            &repo,
            &runner,
            "docs: registra la decisión del parser\n\nPorque el parser externo no cubre el caso.",
        )
        .await;

        let evidence = GitHistorySource::new(runner)
            .decision_evidence(&repo, "parser")
            .await
            .unwrap();

        let adr = evidence
            .iter()
            .find(|e| e.source == "adr")
            .expect("debe encontrar el ADR");
        assert!(adr.documented);
        assert_eq!(adr.reference, "docs/adr/0001-parser-propio.md");
        assert!(adr.text.contains("parser"));

        let commit = evidence
            .iter()
            .find(|e| e.source == "commit" && e.documented)
            .expect("debe encontrar el commit con motivo");
        assert!(!commit.reference.is_empty());
        assert!(commit.text.contains("parser"));

        // El commit que solo menciona el tema en el asunto es evidencia débil.
        assert!(
            evidence
                .iter()
                .any(|e| e.source == "commit" && !e.documented)
        );

        let none = GitHistorySource::new(GitRunner::new())
            .decision_evidence(&repo, "tema-que-no-existe-xyz")
            .await
            .unwrap();
        assert!(none.is_empty());
    }
}
