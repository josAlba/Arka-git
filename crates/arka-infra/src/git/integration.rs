//! F-06: adaptador de integración de ramas sobre la CLI de git.
//!
//! El rebase interactivo se ejecuta como una secuencia de `git cherry-pick` sobre un HEAD
//! desacoplado; nunca se abre el editor de git. El plan y el progreso se guardan en
//! `.git/arka-rebase.json` para poder continuar, saltar o abortar tras un conflicto.

use std::collections::HashMap;
use std::path::PathBuf;

use arka_contract::{MergeCommitDto, RebaseActionDto, RebaseCommitDto, RepoOperation};
use arka_core::shared::{AppResult, DomainError, GitRevision, Progress, fail};
use arka_core::version_control::application::ports::{
    CancelToken, IntegrationReader, IntegrationWriter, MergePreviewData, OperationContext,
    OperationOutcome,
};
use arka_core::version_control::domain::{
    MergeStrategy, MergeTreePreview, OperationStep, RebasePlan, ResetKind, branch_from_head_name,
    merge_source_from_message,
};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use super::runner::{GitOptions, GitRunner, check};
use super::version_control::{absolute_git_dir, detect_operation};
use crate::git_args;

/// Fichero de estado del rebase de Arka dentro de `.git` (lo usa también el detector de operación).
pub(crate) const REBASE_STATE_FILE: &str = "arka-rebase.json";

#[derive(Clone)]
pub struct GitIntegration {
    git: GitRunner,
}

impl GitIntegration {
    pub fn new(git: GitRunner) -> Self {
        Self { git }
    }

    fn run_opts(progress: Option<Progress>, cancel: Option<CancelToken>) -> GitOptions {
        GitOptions {
            progress,
            cancel,
            ..Default::default()
        }
    }

    async fn operation(&self, repo: &str) -> Option<RepoOperation> {
        detect_operation(&self.git, repo).await
    }

    async fn conflicted_files(&self, repo: &str) -> Vec<String> {
        let out = self
            .git
            .try_exec(
                repo,
                &git_args!["diff", "--name-only", "--diff-filter=U", "-z"],
            )
            .await
            .unwrap_or_default();
        let mut files: Vec<String> = Vec::new();
        for f in out.split('\0').map(str::trim).filter(|f| !f.is_empty()) {
            if !files.iter().any(|x| x == f) {
                files.push(f.to_string());
            }
        }
        files
    }

    async fn in_progress(&self, repo: &str) -> OperationOutcome {
        let operation = self.operation(repo).await;
        let conflicted_files = self.conflicted_files(repo).await;
        let n = conflicted_files.len();
        OperationOutcome {
            operation,
            in_progress: true,
            conflicted_files,
            message: if n == 0 {
                "La operación sigue en curso. Contínuala o abórtala.".to_string()
            } else {
                format!("Conflicto en {n} archivo(s). Resuélvelos y pulsa Continuar, o Aborta.")
            },
        }
    }

    /// Resultado final a partir de los marcadores que hayan quedado en `.git`.
    async fn outcome(&self, repo: &str, done: impl Into<String>) -> OperationOutcome {
        let operation = self.operation(repo).await;
        let conflicted_files = self.conflicted_files(repo).await;
        if operation.is_some() || !conflicted_files.is_empty() {
            return self.in_progress(repo).await;
        }
        OperationOutcome::done(done)
    }

    async fn has_conflict(&self, repo: &str) -> bool {
        self.operation(repo).await.is_some() || !self.conflicted_files(repo).await.is_empty()
    }

    async fn full_message(&self, repo: &str, rev: &str) -> AppResult<String> {
        let out = self
            .git
            .exec(repo, &git_args!["show", "-s", "--format=%B", rev, "--"])
            .await?;
        Ok(out.trim_end().to_string())
    }

    async fn current_branch(&self, repo: &str) -> Option<String> {
        let out = self
            .git
            .try_exec(repo, &git_args!["branch", "--show-current"])
            .await
            .unwrap_or_default();
        let branch = out.trim();
        (!branch.is_empty()).then(|| branch.to_string())
    }

    // ─────────────── Contexto del Conflict Wizard (F-07.6) ───────────────

    /// `<hash corto> <asunto>` de una revisión, o `None` si no existe.
    async fn short_and_summary(&self, repo: &str, rev: &str) -> Option<(String, String)> {
        let out = self
            .git
            .try_exec(
                repo,
                &git_args!["show", "-s", "--format=%h%x1f%s", rev, "--"],
            )
            .await?;
        let (short, summary) = out.trim().split_once('\x1f')?;
        (!short.is_empty()).then(|| (short.to_string(), summary.to_string()))
    }

    async fn short_hash(&self, repo: &str, rev: &str) -> Option<String> {
        self.short_and_summary(repo, rev).await.map(|(h, _)| h)
    }

    /// Paso y rama de un rebase/am nativo de git (`rebase-merge` o `rebase-apply`).
    async fn native_sequence(
        git_dir: &std::path::Path,
    ) -> (Option<OperationStep>, Option<String>, Option<String>) {
        let read = |dir: &str, name: &str| {
            let p = git_dir.join(dir).join(name);
            async move { tokio::fs::read_to_string(p).await.ok() }
        };
        for (dir, current, total) in [
            ("rebase-merge", "msgnum", "end"),
            ("rebase-apply", "next", "last"),
        ] {
            let (Some(c), Some(t)) = (read(dir, current).await, read(dir, total).await) else {
                continue;
            };
            let branch = read(dir, "head-name")
                .await
                .and_then(|h| branch_from_head_name(&h));
            let onto = read(dir, "onto").await.map(|o| o.trim().to_string());
            return (OperationStep::parse(&c, &t), branch, onto);
        }
        (None, None, None)
    }

    async fn context(&self, repo: &str) -> AppResult<OperationContext> {
        let operation = self.operation(repo).await;
        let conflicted_files = self.conflicted_files(repo).await;
        let current = self.current_branch(repo).await;
        let mut ctx = OperationContext {
            operation,
            branch: current.clone(),
            ours: current.clone(),
            conflicted_files,
            ..Default::default()
        };
        let Some(operation) = operation else {
            return Ok(ctx);
        };
        let git_dir = absolute_git_dir(&self.git, repo).await;
        match operation {
            RepoOperation::Merge => {
                let message = match &git_dir {
                    Some(dir) => tokio::fs::read_to_string(dir.join("MERGE_MSG"))
                        .await
                        .unwrap_or_default(),
                    None => String::new(),
                };
                ctx.theirs = match merge_source_from_message(&message) {
                    Some(source) => Some(source),
                    None => self.short_hash(repo, "MERGE_HEAD").await,
                };
            }
            RepoOperation::CherryPick | RepoOperation::Revert => {
                let head = if operation == RepoOperation::CherryPick {
                    "CHERRY_PICK_HEAD"
                } else {
                    "REVERT_HEAD"
                };
                if let Some((short, summary)) = self.short_and_summary(repo, head).await {
                    ctx.theirs = Some(short);
                    ctx.commit_summary = Some(summary);
                }
            }
            RepoOperation::Rebase => {
                ctx.ours = self.short_hash(repo, "HEAD").await;
                if let Some(state) = self.load_state(repo).await? {
                    // Rebase de Arka: el plan guarda el paso actual (cherry-pick en curso).
                    ctx.branch = Some(state.branch.clone());
                    ctx.step = OperationStep::new(state.index as u32 + 1, state.steps.len() as u32);
                    if let Some(step) = state.steps.get(state.index) {
                        ctx.theirs = self.short_hash(repo, &step.hash).await;
                        ctx.commit_summary = step.original.lines().next().map(str::to_string);
                    }
                } else if let Some(dir) = &git_dir {
                    let (step, branch, onto) = Self::native_sequence(dir).await;
                    ctx.step = step;
                    ctx.branch = branch.or(ctx.branch);
                    if let Some(onto) = onto {
                        ctx.ours = self.short_hash(repo, &onto).await.or(ctx.ours);
                    }
                    if let Some((short, summary)) =
                        self.short_and_summary(repo, "REBASE_HEAD").await
                    {
                        ctx.theirs = Some(short);
                        ctx.commit_summary = Some(summary);
                    }
                }
            }
            RepoOperation::Am => {
                if let Some(dir) = &git_dir {
                    let (step, _, _) = Self::native_sequence(dir).await;
                    ctx.step = step;
                    let subject = tokio::fs::read_to_string(dir.join("rebase-apply/final-commit"))
                        .await
                        .ok()
                        .and_then(|m| m.lines().next().map(str::to_string))
                        .filter(|s| !s.trim().is_empty());
                    ctx.commit_summary = subject;
                }
            }
        }
        Ok(ctx)
    }

    // ─────────────── Estado del rebase de Arka ───────────────

    async fn state_path(&self, repo: &str) -> AppResult<PathBuf> {
        let dir = absolute_git_dir(&self.git, repo).await.ok_or_else(|| {
            DomainError::new(
                "git.not-a-repository",
                "Esta carpeta no es un repositorio git",
            )
        })?;
        Ok(dir.join(REBASE_STATE_FILE))
    }

    /// #329: un estado ilegible (p. ej. truncado por un cierre a mitad de escritura) no bloquea
    /// continuar/abortar: se aparta a `*.corrupt` y se trata como «sin estado de Arka», de
    /// modo que la operación de git que quedara en curso se gestiona con sus comandos normales.
    async fn load_state(&self, repo: &str) -> AppResult<Option<RebaseState>> {
        let path = self.state_path(repo).await?;
        match tokio::fs::read_to_string(&path).await {
            Ok(raw) => match serde_json::from_str(&raw) {
                Ok(state) => Ok(Some(state)),
                Err(_) => {
                    let mut aside = path.clone().into_os_string();
                    aside.push(".corrupt");
                    if tokio::fs::rename(&path, &aside).await.is_err() {
                        let _ = tokio::fs::remove_file(&path).await;
                    }
                    Ok(None)
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(DomainError::new(
                "rebase.state-io",
                format!("No se pudo leer el estado del rebase: {e}"),
            )),
        }
    }

    async fn save_state(&self, repo: &str, state: &RebaseState) -> AppResult<()> {
        let path = self.state_path(repo).await?;
        let raw = serde_json::to_string(state).map_err(|e| {
            DomainError::new(
                "rebase.state-io",
                format!("No se pudo guardar el estado del rebase: {e}"),
            )
        })?;
        // #329: temporal + rename (atómico en el mismo directorio): nunca queda un JSON a medias.
        let mut tmp = path.clone().into_os_string();
        tmp.push(format!(".{}.tmp", std::process::id()));
        let tmp = PathBuf::from(tmp);
        let io = |e: std::io::Error| {
            DomainError::new(
                "rebase.state-io",
                format!("No se pudo guardar el estado del rebase: {e}"),
            )
        };
        if let Err(e) = tokio::fs::write(&tmp, raw).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(io(e));
        }
        if let Err(e) = tokio::fs::rename(&tmp, &path).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(io(e));
        }
        Ok(())
    }

    async fn clear_state(&self, repo: &str) -> AppResult<()> {
        let path = self.state_path(repo).await?;
        match tokio::fs::remove_file(path).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(DomainError::new(
                "rebase.state-io",
                format!("No se pudo limpiar el estado del rebase: {e}"),
            )),
        }
    }

    /// Aplica los pasos pendientes del estado y mueve la rama al final.
    async fn apply_state(
        &self,
        repo: &str,
        mut state: RebaseState,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        let announce = progress.clone();
        let opts = Self::run_opts(progress, cancel);
        let total = state.steps.len();
        while state.index < total {
            let step = state.steps[state.index].clone();
            if step.action == RebaseActionDto::Drop {
                state.advance();
                self.save_state(repo, &state).await?;
                continue;
            }
            // #367: cada paso aplicado se anuncia para que la UI marque su estado.
            if let Some(p) = &announce {
                p(format!(
                    "rebase-step {}/{total} {}",
                    state.index + 1,
                    step.hash
                ));
            }
            if step.action == RebaseActionDto::Squash {
                let previous = self.full_message(repo, "HEAD").await?;
                let combined = format!("{}\n\n{}", previous.trim_end(), step.original.trim());
                state.steps[state.index].amend_message = Some(combined);
            }
            state.base = Some(self.head(repo).await?);
            state.applied = Some(false);
            self.save_state(repo, &state).await?;

            let mut args = git_args!["cherry-pick", "--allow-empty"];
            if matches!(
                step.action,
                RebaseActionDto::Squash | RebaseActionDto::Fixup
            ) {
                args.push("--no-commit".into());
            }
            args.push(step.hash.clone());
            let out = self.git.run_raw(Some(repo), &args, &opts).await;
            if out.code != 0 {
                if out.interrupted.is_some() {
                    return check(out, &[0]).map(|_| OperationOutcome::default());
                }
                if !self.conflicted_files(repo).await.is_empty() {
                    state.applied = Some(true);
                    self.save_state(repo, &state).await?;
                    return Ok(self.in_progress(repo).await);
                }
                if self.drop_if_empty(repo).await? {
                    state.omit_current();
                    self.save_state(repo, &state).await?;
                    continue;
                }
                // Sin conflicto que resolver: se enseña el error real, no «en curso».
                check(out, &[0])?;
            }
            state.applied = Some(true);
            self.save_state(repo, &state).await?;
            self.finish_step(repo, &state.steps[state.index], &opts)
                .await?;
            state.advance();
            self.save_state(repo, &state).await?;
        }
        self.move_branch(repo, &state).await?;
        self.clear_state(repo).await?;
        Ok(OperationOutcome::done(format!(
            "Rebase completado: «{}» reescrita con los commits elegidos.",
            state.branch
        )))
    }

    /// Lleva la rama del rebase al resultado (HEAD desacoplado) y la vuelve a activar.
    ///
    /// #415: compare-and-swap con la punta original; si la rama se movió durante el rebase
    /// (otro worktree, un fetch con `--update-head-ok`, otra herramienta…) no se pisa: el
    /// resultado queda en HEAD y se explica cómo recuperarlo.
    async fn move_branch(&self, repo: &str, state: &RebaseState) -> AppResult<()> {
        let Some(expected) = state.original_tip.as_deref() else {
            return self
                .git
                .exec(repo, &git_args!["switch", "-C", state.branch.as_str()])
                .await
                .map(drop);
        };
        let new_tip = self
            .git
            .exec(repo, &git_args!["rev-parse", "--verify", "HEAD^{commit}"])
            .await?
            .trim()
            .to_string();
        let refname = format!("refs/heads/{}", state.branch);
        let moved = self
            .git
            .exec(
                repo,
                &git_args![
                    "update-ref",
                    "-m",
                    format!("rebase (Arka): {}", state.branch),
                    refname,
                    new_tip.as_str(),
                    expected
                ],
            )
            .await;
        if moved.is_err() {
            self.clear_state(repo).await?;
            let short = &new_tip[..new_tip.len().min(12)];
            return fail(
                "rebase.branch-moved",
                format!(
                    "La rama «{}» cambió mientras se hacía el rebase y no se ha tocado. \
                     El resultado está en HEAD (commit {short}, sin rama): créale una rama \
                     para conservarlo o cambia a «{}» para descartarlo.",
                    state.branch, state.branch
                ),
            );
        }
        self.git
            .exec(repo, &git_args!["switch", state.branch.as_str()])
            .await
            .map(drop)
    }

    /// Mensajes completos de los commits del plan en una sola llamada a git (antes, un
    /// `git show` por paso). `None` si la salida no casa con lo pedido.
    async fn plan_messages(
        &self,
        repo: &str,
        hashes: &[&str],
    ) -> AppResult<Option<HashMap<String, String>>> {
        if hashes.is_empty() {
            return Ok(Some(HashMap::new()));
        }
        let mut args = git_args!["log", "--no-walk=unsorted", "--format=%H%x1f%B%x1e"];
        for h in hashes {
            let h = GitRevision::parse(h, "vc.invalid-ref", format!("Referencia no válida: {h}"))?;
            args.push(h.into_inner());
        }
        args.push("--".into());
        let out = self.git.exec(repo, &args).await?;
        let records: Vec<(&str, &str)> = out
            .split('\x1e')
            .map(|r| r.trim_start_matches('\n'))
            .filter(|r| !r.is_empty())
            .filter_map(|r| r.split_once('\x1f'))
            .collect();
        if records.len() != hashes.len() {
            return Ok(None);
        }
        // `--no-walk=unsorted` respeta el orden de los argumentos (sin duplicados).
        Ok(Some(
            hashes
                .iter()
                .zip(records)
                .map(|(h, (_, body))| (h.to_string(), body.trim_end().to_string()))
                .collect(),
        ))
    }

    /// Efecto posterior al cherry-pick de un paso (reword/squash/fixup).
    async fn finish_step(&self, repo: &str, step: &SavedStep, opts: &GitOptions) -> AppResult<()> {
        let message = match step.action {
            RebaseActionDto::Reword => Some(
                step.message
                    .clone()
                    .unwrap_or_else(|| step.original.clone()),
            ),
            RebaseActionDto::Squash => step.amend_message.clone(),
            _ => None,
        };
        // `--allow-empty`: un commit vacío a propósito, o que queda vacío al fundir el siguiente,
        // se conserva en vez de bloquear el rebase.
        let args = match step.action {
            RebaseActionDto::Pick | RebaseActionDto::Drop => return Ok(()),
            // Mensaje nuevo: se ejecutan los hooks (`pre-commit`, `commit-msg`), como hace
            // `git rebase -i` en reword/squash. Si fallan, el error se propaga y el paso se puede
            // reintentar con «continuar».
            RebaseActionDto::Reword | RebaseActionDto::Squash => {
                git_args!["commit", "--amend", "--allow-empty", "-F", "-"]
            }
            // Amend intermedio que conserva el mensaje ya validado: el secuenciador de git
            // también lo hace sin hooks (`-n`), y ejecutarlos aquí bloquearía el rebase por un
            // commit que no cambia de mensaje.
            RebaseActionDto::Fixup => {
                git_args![
                    "commit",
                    "--amend",
                    "--allow-empty",
                    "--no-verify",
                    "--no-edit"
                ]
            }
        };
        let mut opts = opts.clone();
        if message.is_some() {
            opts.input = message;
        }
        self.git.exec_with(Some(repo), &args, &opts).await.map(drop)
    }

    /// Continúa el paso que se detuvo (conflicto, hook, cancelación) y aplica el resto del plan.
    async fn resume_state(
        &self,
        repo: &str,
        mut state: RebaseState,
    ) -> AppResult<OperationOutcome> {
        if !self.conflicted_files(repo).await.is_empty() {
            return Ok(self.in_progress(repo).await);
        }
        let Some(step) = state.steps.get(state.index).cloned() else {
            // Todos los pasos aplicados: solo faltaba mover la rama.
            return self.apply_state(repo, state, None, None).await;
        };
        let editor = GitOptions {
            env: vec![("GIT_EDITOR".into(), "true".into())],
            ..Default::default()
        };
        if self.cherry_pick_open(repo).await {
            if self.drop_if_empty(repo).await? {
                state.omit_current();
                self.save_state(repo, &state).await?;
                return self.apply_state(repo, state, None, None).await;
            }
            self.git
                .exec_with(Some(repo), &git_args!["cherry-pick", "--continue"], &editor)
                .await?;
        } else {
            let committed = match state.base.as_deref() {
                Some(base) => self.head(repo).await? != base,
                None => true,
            };
            if step.is_group_head() && !committed && state.applied == Some(true) {
                // Se omitió fuera de Arka: `finish_step` cambiaría el mensaje del commit anterior.
                state.omit_current();
                self.save_state(repo, &state).await?;
                return self.apply_state(repo, state, None, None).await;
            }
            let applied = state.applied.unwrap_or(true) || (step.is_group_head() && committed);
            if !applied {
                return self.apply_state(repo, state, None, None).await;
            }
        }
        state.applied = Some(true);
        self.save_state(repo, &state).await?;
        self.finish_step(repo, &step, &editor).await?;
        state.advance();
        self.save_state(repo, &state).await?;
        self.apply_state(repo, state, None, None).await
    }

    async fn head(&self, repo: &str) -> AppResult<String> {
        let out = self
            .git
            .exec(repo, &git_args!["rev-parse", "--verify", "HEAD^{commit}"])
            .await?;
        Ok(out.trim().to_string())
    }

    async fn cherry_pick_open(&self, repo: &str) -> bool {
        self.git
            .try_exec(
                repo,
                &git_args!["rev-parse", "--verify", "--quiet", "CHERRY_PICK_HEAD"],
            )
            .await
            .is_some()
    }

    /// Un cherry-pick detenido sin nada preparado ya está en la base (o se resolvió sin cambios):
    /// `--continue` fallaría siempre, así que se omite, como hace `git rebase`.
    async fn drop_if_empty(&self, repo: &str) -> AppResult<bool> {
        let empty = self.cherry_pick_open(repo).await
            && self
                .git
                .try_exec(repo, &git_args!["diff", "--cached", "--quiet"])
                .await
                .is_some();
        if empty {
            self.git
                .exec(repo, &git_args!["cherry-pick", "--skip"])
                .await?;
        }
        Ok(empty)
    }

    /// Vuelve al último commit aplicado, como `git rebase --skip`/`--abort`. Los `--skip` y
    /// `--abort` de cherry-pick no sirven: squash y fixup se aplican con `--no-commit`, sin
    /// `CHERRY_PICK_HEAD`. El árbol estaba limpio al empezar.
    async fn discard_current_step(&self, repo: &str) -> AppResult<()> {
        self.git
            .exec(repo, &git_args!["reset", "--hard", "HEAD"])
            .await
            .map(drop)
    }

    /// Un merge no se puede reaplicar con cherry-pick: se rechaza antes de tocar nada.
    async fn reject_merges(&self, repo: &str, hashes: &[&str]) -> AppResult<()> {
        if hashes.is_empty() {
            return Ok(());
        }
        let mut args = git_args!["rev-list", "--no-walk", "--merges"];
        for h in hashes {
            let h = GitRevision::parse(h, "vc.invalid-ref", format!("Referencia no válida: {h}"))?;
            args.push(h.into_inner());
        }
        args.push("--".into());
        let out = self.git.exec(repo, &args).await?;
        match out.lines().next() {
            None => Ok(()),
            Some(hash) => fail(
                "rebase.merge-commit",
                format!(
                    "El commit {} es un merge y el rebase no puede volver a aplicarlo. Quítalo del plan.",
                    &hash[..hash.len().min(7)]
                ),
            ),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedStep {
    hash: String,
    original: String,
    action: RebaseActionDto,
    message: Option<String>,
    amend_message: Option<String>,
}

impl SavedStep {
    /// Crea un commit propio; squash y fixup se funden en el anterior.
    fn is_group_head(&self) -> bool {
        matches!(self.action, RebaseActionDto::Pick | RebaseActionDto::Reword)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RebaseState {
    branch: String,
    index: usize,
    steps: Vec<SavedStep>,
    /// #415: punta de la rama al empezar. Al terminar, la rama solo se mueve si sigue ahí
    /// (`update-ref` con valor esperado); `None` en estados guardados por versiones anteriores.
    #[serde(default)]
    original_tip: Option<String>,
    /// HEAD antes del paso actual.
    #[serde(default)]
    base: Option<String>,
    /// El paso actual ya está aplicado (o en conflicto) y solo falta rematarlo; `Some(false)`: hay
    /// que aplicarlo; `None` en estados de versiones anteriores, que siempre lo remataban.
    #[serde(default)]
    applied: Option<bool>,
}

impl RebaseState {
    fn advance(&mut self) {
        self.index += 1;
        self.base = None;
        self.applied = Some(false);
    }

    /// Pasa al siguiente sin que el actual haya dejado commit. Si el siguiente iba a fundirse en
    /// él, se aplica como pick: si no, reescribiría un commit ajeno al grupo (quizá de la base).
    fn omit_current(&mut self) {
        let head = self
            .steps
            .get(self.index)
            .is_some_and(SavedStep::is_group_head);
        self.advance();
        if head
            && let Some(next) = self.steps[self.index..]
                .iter_mut()
                .find(|s| s.action != RebaseActionDto::Drop)
            && !next.is_group_head()
        {
            next.action = RebaseActionDto::Pick;
        }
    }
}

fn parse_merge_commits(output: &str) -> Vec<MergeCommitDto> {
    output
        .lines()
        .filter(|l| !l.is_empty())
        .filter_map(|l| {
            let mut p = l.split('\x1f');
            let hash = p.next()?.to_string();
            let short_hash = p.next().unwrap_or_default().to_string();
            let author_name = p.next().unwrap_or_default().to_string();
            let summary = p.next().unwrap_or_default().to_string();
            Some(MergeCommitDto {
                hash,
                short_hash,
                author_name,
                summary,
            })
        })
        .collect()
}

fn parse_rebase_commits(output: &str) -> Vec<RebaseCommitDto> {
    output
        .split('\x1e')
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .filter_map(|record| {
            let mut p = record.split('\x1f');
            let hash = p.next()?.to_string();
            let short_hash = p.next().unwrap_or_default().to_string();
            let author_name = p.next().unwrap_or_default().to_string();
            let author_email = p.next().unwrap_or_default().to_string();
            let date = p.next().unwrap_or_default().to_string();
            let summary = p.next().unwrap_or_default().to_string();
            let message = p.collect::<Vec<_>>().join("\x1f").trim().to_string();
            Some(RebaseCommitDto {
                hash,
                short_hash,
                author_name,
                author_email,
                date,
                summary,
                message,
            })
        })
        .collect()
}

#[async_trait]
impl IntegrationReader for GitIntegration {
    async fn merge_preview(
        &self,
        repo: &str,
        source: &str,
        target: &str,
    ) -> AppResult<MergePreviewData> {
        let source = GitRevision::parse(
            source,
            "vc.invalid-ref",
            format!("Referencia no válida: {source}"),
        )?;
        let target = GitRevision::parse(
            target,
            "vc.invalid-ref",
            format!("Referencia no válida: {target}"),
        )?;
        let out = self
            .git
            .exec(
                repo,
                &git_args![
                    "log",
                    "--format=%H%x1f%h%x1f%an%x1f%s",
                    "--max-count=500",
                    format!("{}..{}", target.value(), source.value()),
                    "--"
                ],
            )
            .await?;
        let commits = parse_merge_commits(&out);
        let fast_forward = self
            .git
            .try_exec(
                repo,
                &git_args![
                    "merge-base",
                    "--is-ancestor",
                    target.value(),
                    source.value()
                ],
            )
            .await
            .is_some();
        let already_up_to_date = self
            .git
            .try_exec(
                repo,
                &git_args![
                    "merge-base",
                    "--is-ancestor",
                    source.value(),
                    target.value()
                ],
            )
            .await
            .is_some();
        // `git merge-tree --write-tree` (git ≥ 2.38) prevé los conflictos sin tocar el índice.
        let opts = GitOptions {
            ok_codes: Some(vec![0, 1]),
            ..Default::default()
        };
        let tree = self
            .git
            .run_raw(
                Some(repo),
                &git_args![
                    "merge-tree",
                    "--write-tree",
                    "--name-only",
                    "-z",
                    "--no-messages",
                    target.value(),
                    source.value()
                ],
                &opts,
            )
            .await;
        let conflicted_files = if tree.code <= 1
            && tree
                .stdout
                .split(['\0', '\n'])
                .next()
                .is_some_and(|l| l.len() >= 40 && l.chars().all(|c| c.is_ascii_hexdigit()))
        {
            MergeTreePreview::parse(&tree.stdout).conflicted_files
        } else {
            Vec::new()
        };
        Ok(MergePreviewData {
            commits,
            conflicted_files,
            fast_forward,
            already_up_to_date,
        })
    }

    async fn rebase_preview(&self, repo: &str, upstream: &str) -> AppResult<Vec<RebaseCommitDto>> {
        let upstream = GitRevision::parse(
            upstream,
            "vc.invalid-ref",
            format!("Referencia no válida: {upstream}"),
        )?;
        let out = self
            .git
            .exec(
                repo,
                &git_args![
                    "log",
                    "--reverse",
                    // Como `git rebase`: sin merges y cada rama seguida, no por fecha.
                    "--topo-order",
                    "--no-merges",
                    "--format=%H%x1f%h%x1f%an%x1f%ae%x1f%aI%x1f%s%x1f%B%x1e",
                    format!("{}..HEAD", upstream.value()),
                    "--"
                ],
            )
            .await?;
        Ok(parse_rebase_commits(&out))
    }

    async fn operation_context(&self, repo: &str) -> AppResult<OperationContext> {
        self.context(repo).await
    }
}

#[async_trait]
impl IntegrationWriter for GitIntegration {
    async fn merge(
        &self,
        repo: &str,
        source: &str,
        target: &str,
        strategy: MergeStrategy,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        let source = GitRevision::parse(
            source,
            "vc.invalid-ref",
            format!("Referencia no válida: {source}"),
        )?;
        let _target = GitRevision::parse(
            target,
            "vc.invalid-ref",
            format!("Referencia no válida: {target}"),
        )?;
        let mut args = git_args!["merge", strategy.flag(), "--no-edit"];
        args.push(source.value().to_string());
        let opts = Self::run_opts(progress, cancel);
        let out = self.git.run_raw(Some(repo), &args, &opts).await;
        if out.code != 0 {
            if out.interrupted.is_some() {
                return check(out, &[0]).map(|_| OperationOutcome::default());
            }
            if self.has_conflict(repo).await {
                return Ok(self.in_progress(repo).await);
            }
            check(out, &[0])?;
        }
        let done = match strategy {
            MergeStrategy::Squash => {
                "Merge squash aplicado: revisa los cambios y crea el commit.".to_string()
            }
            _ => format!("{} integrada en {}", source.value(), _target.value()),
        };
        Ok(self.outcome(repo, done).await)
    }

    async fn rebase(
        &self,
        repo: &str,
        upstream: &str,
        plan: &RebasePlan,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        let upstream = GitRevision::parse(
            upstream,
            "vc.invalid-ref",
            format!("Referencia no válida: {upstream}"),
        )?;
        let branch = self.current_branch(repo).await.ok_or_else(|| {
            DomainError::new(
                "rebase.detached",
                "El rebase necesita una rama. Cambia a una rama antes de continuar.",
            )
        })?;
        let original_tip = self
            .git
            .exec(
                repo,
                &git_args![
                    "rev-parse",
                    "--verify",
                    format!("refs/heads/{branch}^{{commit}}")
                ],
            )
            .await?
            .trim()
            .to_string();
        let mut wanted: Vec<&str> = Vec::new();
        for step in plan.steps().iter().filter(|s| !s.action.is_drop()) {
            if !wanted.contains(&step.hash.as_str()) {
                wanted.push(step.hash.as_str());
            }
        }
        self.reject_merges(repo, &wanted).await?;
        let messages = self.plan_messages(repo, &wanted).await?;
        let mut steps = Vec::with_capacity(plan.steps().len());
        for step in plan.steps() {
            let original = if step.action.is_drop() {
                String::new()
            } else if let Some(message) = messages.as_ref().and_then(|m| m.get(&step.hash)) {
                message.clone()
            } else {
                self.full_message(repo, &step.hash).await?
            };
            steps.push(SavedStep {
                hash: step.hash.clone(),
                original,
                action: step.action.to_dto(),
                message: step.message.clone(),
                amend_message: None,
            });
        }
        let state = RebaseState {
            branch,
            index: 0,
            steps,
            original_tip: Some(original_tip),
            base: None,
            applied: Some(false),
        };
        self.save_state(repo, &state).await?;
        if let Err(e) = self
            .git
            .exec(repo, &git_args!["switch", "--detach", upstream.value()])
            .await
        {
            let _ = self.clear_state(repo).await;
            return Err(e);
        }
        self.apply_state(repo, state, progress, cancel).await
    }

    async fn cherry_pick(
        &self,
        repo: &str,
        hashes: &[String],
        no_commit: bool,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        if hashes.is_empty() {
            return fail(
                "integration.no-commits",
                "Selecciona al menos un commit para cherry-pick.",
            );
        }
        let mut args = git_args!["cherry-pick", "--allow-empty"];
        if no_commit {
            args.push("--no-commit".into());
        }
        for h in hashes {
            let h = GitRevision::parse(h, "vc.invalid-ref", format!("Referencia no válida: {h}"))?;
            args.push(h.into_inner());
        }
        let opts = Self::run_opts(progress, cancel);
        let out = self.git.run_raw(Some(repo), &args, &opts).await;
        if out.code != 0 {
            if out.interrupted.is_some() {
                return check(out, &[0]).map(|_| OperationOutcome::default());
            }
            if self.has_conflict(repo).await {
                return Ok(self.in_progress(repo).await);
            }
            check(out, &[0])?;
        }
        if no_commit {
            // Deja los cambios en el índice, pero sin una operación abierta que bloquee lo siguiente.
            let _ = self
                .git
                .try_exec(repo, &git_args!["cherry-pick", "--quit"])
                .await;
        }
        let done = if no_commit {
            "Commits aplicados sin commit: revisa el índice."
        } else {
            "Cherry-pick completado."
        };
        Ok(self.outcome(repo, done).await)
    }

    async fn revert(
        &self,
        repo: &str,
        hashes: &[String],
        no_commit: bool,
        message: Option<&str>,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        if hashes.is_empty() {
            return fail(
                "integration.no-commits",
                "Selecciona al menos un commit para revert.",
            );
        }
        let opts = Self::run_opts(progress, cancel);
        let mut custom = message;
        let mut args = git_args!["revert"];
        if no_commit || custom.is_some() {
            args.push("--no-commit".into());
        }
        if !no_commit && custom.is_none() {
            args.push("--no-edit".into());
        }
        for h in hashes {
            let h = GitRevision::parse(h, "vc.invalid-ref", format!("Referencia no válida: {h}"))?;
            args.push(h.into_inner());
        }
        let out = self.git.run_raw(Some(repo), &args, &opts).await;
        if out.code != 0 {
            if out.interrupted.is_some() {
                return check(out, &[0]).map(|_| OperationOutcome::default());
            }
            if self.has_conflict(repo).await {
                return Ok(self.in_progress(repo).await);
            }
            check(out, &[0])?;
        }
        if !no_commit {
            if let Some(m) = custom.take().map(str::trim).filter(|m| !m.is_empty()) {
                let mut commit = opts.clone();
                commit.input = Some(m.to_string());
                self.git
                    .exec_with(Some(repo), &git_args!["commit", "-F", "-"], &commit)
                    .await?;
            }
        } else {
            // Sin commit: conserva los cambios preparados y cierra la operación abierta.
            let _ = self
                .git
                .try_exec(repo, &git_args!["revert", "--quit"])
                .await;
        }
        let done = if no_commit {
            "Revert aplicado sin commit: revisa el índice."
        } else {
            "Revert completado."
        };
        Ok(self.outcome(repo, done).await)
    }

    async fn reset(
        &self,
        repo: &str,
        target: &str,
        kind: ResetKind,
        progress: Option<Progress>,
        cancel: Option<CancelToken>,
    ) -> AppResult<OperationOutcome> {
        let target = GitRevision::parse(
            target,
            "vc.invalid-ref",
            format!("Referencia no válida: {target}"),
        )?;
        let opts = Self::run_opts(progress, cancel);
        self.git
            .exec_with(
                Some(repo),
                &git_args!["reset", kind.flag(), target.value()],
                &opts,
            )
            .await?;
        Ok(self
            .outcome(
                repo,
                format!("Reset {} aplicado sobre {}", kind.flag(), target.value()),
            )
            .await)
    }

    async fn continue_operation(&self, repo: &str) -> AppResult<OperationOutcome> {
        if let Some(state) = self.load_state(repo).await? {
            return self.resume_state(repo, state).await;
        }
        let editor = GitOptions {
            env: vec![("GIT_EDITOR".into(), "true".into())],
            ..Default::default()
        };
        let args = match self.operation(repo).await {
            Some(RepoOperation::Rebase) => git_args!["rebase", "--continue"],
            Some(RepoOperation::Merge) => git_args!["merge", "--continue"],
            Some(RepoOperation::CherryPick) => git_args!["cherry-pick", "--continue"],
            Some(RepoOperation::Revert) => git_args!["revert", "--continue"],
            Some(RepoOperation::Am) => git_args!["am", "--continue"],
            None => {
                return fail(
                    "integration.no-operation",
                    "No hay ninguna operación en curso que continuar.",
                );
            }
        };
        let out = self.git.run_raw(Some(repo), &args, &editor).await;
        if out.code != 0 {
            if out.interrupted.is_some() {
                return check(out, &[0]).map(|_| OperationOutcome::default());
            }
            if self.has_conflict(repo).await {
                return Ok(self.in_progress(repo).await);
            }
            check(out, &[0])?;
        }
        Ok(self.outcome(repo, "Operación continuada.").await)
    }

    async fn abort_operation(&self, repo: &str) -> AppResult<OperationOutcome> {
        if let Some(state) = self.load_state(repo).await? {
            self.discard_current_step(repo).await?;
            self.git
                .exec(repo, &git_args!["switch", state.branch.as_str()])
                .await?;
            self.clear_state(repo).await?;
            return Ok(OperationOutcome::done(format!(
                "Rebase abortado: estás de vuelta en «{}».",
                state.branch
            )));
        }
        let args = match self.operation(repo).await {
            Some(RepoOperation::Rebase) => git_args!["rebase", "--abort"],
            Some(RepoOperation::Merge) => git_args!["merge", "--abort"],
            Some(RepoOperation::CherryPick) => git_args!["cherry-pick", "--abort"],
            Some(RepoOperation::Revert) => git_args!["revert", "--abort"],
            Some(RepoOperation::Am) => git_args!["am", "--abort"],
            None => {
                return fail(
                    "integration.no-operation",
                    "No hay ninguna operación en curso que abortar.",
                );
            }
        };
        self.git.exec(repo, &args).await?;
        Ok(self.outcome(repo, "Operación abortada.").await)
    }

    async fn skip_operation(&self, repo: &str) -> AppResult<OperationOutcome> {
        if let Some(mut state) = self.load_state(repo).await? {
            self.discard_current_step(repo).await?;
            if state.base == Some(self.head(repo).await?) {
                state.omit_current();
            } else {
                state.advance();
            }
            self.save_state(repo, &state).await?;
            return self.apply_state(repo, state, None, None).await;
        }
        let args = match self.operation(repo).await {
            Some(RepoOperation::Rebase) => git_args!["rebase", "--skip"],
            Some(RepoOperation::CherryPick) => git_args!["cherry-pick", "--skip"],
            Some(RepoOperation::Revert) => git_args!["revert", "--skip"],
            Some(RepoOperation::Am) => git_args!["am", "--skip"],
            Some(RepoOperation::Merge) => {
                return fail(
                    "integration.skip-unsupported",
                    "Un merge no se puede saltar: resuelve los conflictos o aborta.",
                );
            }
            None => {
                return fail(
                    "integration.no-operation",
                    "No hay ninguna operación en curso que saltar.",
                );
            }
        };
        if let Err(e) = self.git.exec(repo, &args).await {
            // F-36: al saltar, el siguiente parche de `git am` puede volver a chocar.
            if self.has_conflict(repo).await {
                return Ok(self.in_progress(repo).await);
            }
            return Err(e);
        }
        Ok(self.outcome(repo, "Commit actual saltado.").await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_commits_entrantes_del_merge() {
        let out = "aaaa\x1faaa\x1fAna\x1funo\nbbbb\x1fbbb\x1fLuis\x1fdos\n";
        let commits = parse_merge_commits(out);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[1].summary, "dos");
        assert_eq!(commits[0].author_name, "Ana");
    }

    #[test]
    fn parsea_commits_del_rebase_con_mensaje_multilinea() {
        let out = "aaaa\x1faaa\x1fAna\x1fa@x\x1f2026-01-01T00:00:00Z\x1funo\x1funo\n\ncuerpo\x1e\nbbbb\x1fbbb\x1fLuis\x1fl@x\x1f2026-01-02T00:00:00Z\x1fdos\x1fdos\x1e\n";
        let commits = parse_rebase_commits(out);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].message, "uno\n\ncuerpo");
        assert_eq!(commits[1].summary, "dos");
    }

    #[test]
    fn el_estado_del_rebase_sobrevive_a_json() {
        let state = RebaseState {
            branch: "feature/x".into(),
            index: 1,
            steps: vec![SavedStep {
                hash: "abc".into(),
                original: "uno".into(),
                action: RebaseActionDto::Squash,
                message: None,
                amend_message: Some("uno\n\ndos".into()),
            }],
            original_tip: Some("abc".into()),
            base: Some("def".into()),
            applied: Some(true),
        };
        let raw = serde_json::to_string(&state).unwrap();
        let back: RebaseState = serde_json::from_str(&raw).unwrap();
        assert_eq!(back.branch, "feature/x");
        assert_eq!(back.steps[0].action, RebaseActionDto::Squash);
        assert_eq!(back.original_tip.as_deref(), Some("abc"));
        // Un estado guardado por una versión anterior (sin punta original) sigue leyéndose.
        let old: RebaseState =
            serde_json::from_str(r#"{"branch":"b","index":0,"steps":[]}"#).unwrap();
        assert_eq!(old.original_tip, None);
        assert_eq!(old.applied, None);
    }
}
