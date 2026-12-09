//! F-39: casos de uso de la configuración de git y de las herramientas externas.
//!
//! Un handler por mensaje. Los valores sensibles se redactan aquí, antes de salir hacia la UI;
//! las escrituras pasan siempre por `git config` (nunca se editan los `.gitconfig` a mano).

use std::sync::Arc;

use arka_contract::{
    ExternalTools, ExternalToolsDto, GitConfig, GitConfigDto, GitConfigScope, OpenDiffTool,
    OpenMergeTool, SetGitConfig, UnsetGitConfig,
};
use async_trait::async_trait;

use super::ports::GitConfigGateway;
use crate::settings::domain::git_config::{
    ConfigKey, ConfigLevel, DiffTarget, ToolKind, build_entries, canonical_key, config_conflicts,
    difftool_args, effective_values, ensure_tool_available, has_userinfo, is_read_only_key,
    mergetool_args, parse_config_list, parse_tool_help, validate_config_key, validate_revision,
    validate_tool_name, validate_tool_path,
};
use crate::shared::{AppResult, Ctx, Handler, fail};

/// Repositorio para el ámbito local (obligatorio) o `None` para el global.
fn scope_repo(scope: GitConfigScope, repo: Option<&str>) -> AppResult<Option<&str>> {
    let repo = repo.map(str::trim).filter(|r| !r.is_empty());
    match (scope, repo) {
        (GitConfigScope::Local, None) => fail(
            "git-config.no-repo",
            "La configuración local necesita un repositorio abierto",
        ),
        (GitConfigScope::Local, Some(r)) => Ok(Some(r)),
        (GitConfigScope::Global, _) => Ok(None),
    }
}

/// Clave válida y editable desde Arka.
fn editable_key(key: &str) -> AppResult<ConfigKey> {
    let key = validate_config_key(key)?;
    if is_read_only_key(key.as_str()) || has_userinfo(key.as_str()) {
        return fail(
            "git-config.read-only",
            format!(
                "«{}» es de solo lectura en Arka: gestiona las credenciales desde Integraciones",
                key.as_str()
            ),
        );
    }
    Ok(key)
}

/// F-39.1/F-39.4: configuración global y local (redactada), valores efectivos y conflictos.
pub struct GitConfigHandler {
    git: Arc<dyn GitConfigGateway>,
}

impl GitConfigHandler {
    pub fn new(git: Arc<dyn GitConfigGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<GitConfig> for GitConfigHandler {
    async fn handle(&self, q: GitConfig, _ctx: &Ctx) -> AppResult<GitConfigDto> {
        let repo = q.repo.as_deref().map(str::trim).filter(|r| !r.is_empty());
        let system = self
            .git
            .list(ConfigLevel::System, repo)
            .await
            .map(|o| parse_config_list(&o))
            .unwrap_or_default();
        let global = parse_config_list(&self.git.list(ConfigLevel::Global, None).await?);
        let local = match repo {
            Some(r) => parse_config_list(&self.git.list(ConfigLevel::Local, Some(r)).await?),
            None => Vec::new(),
        };
        let local_keys: Vec<String> = local.iter().map(|e| canonical_key(&e.key)).collect();
        Ok(GitConfigDto {
            global: build_entries(&global, GitConfigScope::Global, &|k| {
                local_keys.iter().any(|l| l == k)
            }),
            local: build_entries(&local, GitConfigScope::Local, &|_| false),
            has_local: repo.is_some(),
            effective: effective_values(&system, &global, &local),
            conflicts: config_conflicts(&global, &local),
        })
    }
}

/// F-39.2: escribe una clave con `git config --global|--local`.
pub struct SetGitConfigHandler {
    git: Arc<dyn GitConfigGateway>,
}

impl SetGitConfigHandler {
    pub fn new(git: Arc<dyn GitConfigGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<SetGitConfig> for SetGitConfigHandler {
    async fn handle(&self, c: SetGitConfig, _ctx: &Ctx) -> AppResult<()> {
        let key = editable_key(&c.key)?;
        let repo = scope_repo(c.scope, c.repo.as_deref())?;
        if c.value.contains('\0') {
            return fail("git-config.invalid-value", "El valor no puede contener NUL");
        }
        if matches!(
            canonical_key(key.as_str()).as_str(),
            "diff.tool" | "merge.tool"
        ) && !c.value.is_empty()
        {
            validate_tool_name(c.value.trim())?;
        }
        self.git.set(c.scope.into(), repo, &key, &c.value).await
    }
}

/// F-39.2: borra una clave (todas sus apariciones) del ámbito elegido.
pub struct UnsetGitConfigHandler {
    git: Arc<dyn GitConfigGateway>,
}

impl UnsetGitConfigHandler {
    pub fn new(git: Arc<dyn GitConfigGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<UnsetGitConfig> for UnsetGitConfigHandler {
    async fn handle(&self, c: UnsetGitConfig, _ctx: &Ctx) -> AppResult<()> {
        let key = editable_key(&c.key)?;
        let repo = scope_repo(c.scope, c.repo.as_deref())?;
        self.git.unset(c.scope.into(), repo, &key).await
    }
}

/// F-39.5: herramientas de diff y merge detectadas y las preferidas.
pub struct ExternalToolsHandler {
    git: Arc<dyn GitConfigGateway>,
}

impl ExternalToolsHandler {
    pub fn new(git: Arc<dyn GitConfigGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<ExternalTools> for ExternalToolsHandler {
    async fn handle(&self, q: ExternalTools, _ctx: &Ctx) -> AppResult<ExternalToolsDto> {
        let repo = q.repo.as_deref().map(str::trim).filter(|r| !r.is_empty());
        let help = |kind| async move {
            self.git
                .tool_help(kind, repo)
                .await
                .map(|o| parse_tool_help(&o))
                .unwrap_or_default()
        };
        let get = |key: &'static str| async move {
            self.git
                .get(repo, key)
                .await
                .ok()
                .flatten()
                .filter(|v| !v.trim().is_empty())
        };
        Ok(ExternalToolsDto {
            diff_tools: help(ToolKind::Diff).await,
            merge_tools: help(ToolKind::Merge).await,
            diff_tool: get("diff.tool").await,
            merge_tool: get("merge.tool").await,
        })
    }
}

/// Herramienta preferida para `kind` lista para lanzarse o el error de fallback.
async fn resolve_tool(git: &dyn GitConfigGateway, repo: &str, kind: ToolKind) -> AppResult<String> {
    let mut tool = git.get(Some(repo), kind.config_key()).await?;
    if tool.as_deref().is_none_or(|t| t.trim().is_empty()) && kind == ToolKind::Diff {
        // git difftool usa merge.tool si no hay diff.tool.
        tool = git.get(Some(repo), ToolKind::Merge.config_key()).await?;
    }
    let tool = tool.map(|t| t.trim().to_string());
    let custom = match tool.as_deref().filter(|t| !t.is_empty()) {
        Some(t) => {
            let name = validate_tool_name(t)?;
            git.get(Some(repo), &format!("{}.{name}.cmd", kind.command()))
                .await?
                .is_some_and(|c| !c.trim().is_empty())
        }
        None => false,
    };
    let detected = parse_tool_help(&git.tool_help(kind, Some(repo)).await.unwrap_or_default());
    ensure_tool_available(kind, tool.as_deref(), &detected, custom)
}

/// F-39.6: «Abrir en herramienta externa» sobre el diff de un archivo.
pub struct OpenDiffToolHandler {
    git: Arc<dyn GitConfigGateway>,
}

impl OpenDiffToolHandler {
    pub fn new(git: Arc<dyn GitConfigGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<OpenDiffTool> for OpenDiffToolHandler {
    async fn handle(&self, c: OpenDiffTool, _ctx: &Ctx) -> AppResult<()> {
        let path = validate_tool_path(&c.path)?;
        let tool = resolve_tool(self.git.as_ref(), &c.repo, ToolKind::Diff).await?;
        let target = match c.commit.as_deref() {
            Some(commit) => {
                let to = validate_revision(commit)?.to_string();
                let from = match c.parent.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
                    Some(p) => validate_revision(p)?.to_string(),
                    None => self.git.parent_of(&c.repo, &to).await?,
                };
                DiffTarget::Commit { from, to }
            }
            None => DiffTarget::WorkingTree { staged: c.staged },
        };
        self.git
            .launch(&c.repo, &difftool_args(&tool, &target, path))
            .await
    }
}

/// F-39.6: «Abrir en herramienta externa» sobre un archivo en conflicto.
pub struct OpenMergeToolHandler {
    git: Arc<dyn GitConfigGateway>,
}

impl OpenMergeToolHandler {
    pub fn new(git: Arc<dyn GitConfigGateway>) -> Self {
        Self { git }
    }
}

#[async_trait]
impl Handler<OpenMergeTool> for OpenMergeToolHandler {
    async fn handle(&self, c: OpenMergeTool, _ctx: &Ctx) -> AppResult<()> {
        let path = validate_tool_path(&c.path)?;
        let tool = resolve_tool(self.git.as_ref(), &c.repo, ToolKind::Merge).await?;
        self.git.launch(&c.repo, &mergetool_args(&tool, path)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::application::fakes::FakeGitConfig;
    use crate::settings::domain::git_config::REDACTED;
    use crate::shared::testing::run;

    const HELP: &str = "'git difftool --tool=<tool>' may be set to one of the following:\n\
\t\tmeld             Use Meld\n\
\n\
The following tools are valid, but not currently available:\n\
\t\tbc               Use Beyond Compare\n";

    fn fake() -> Arc<FakeGitConfig> {
        Arc::new(
            FakeGitConfig::default()
                .with_list(
                    ConfigLevel::Global,
                    "file:/h/.gitconfig\0pull.rebase\nfalse\0file:/h/.gitconfig\0github.token\nghp_global\0file:/h/.gitconfig\0credential.helper\nstore\0",
                )
                .with_list(
                    ConfigLevel::Local,
                    "file:.git/config\0pull.rebase\ntrue\0file:.git/config\0remote.origin.url\nhttps://ana:ghp_url@h/r.git\0",
                )
                .with_list(ConfigLevel::System, "file:/etc/gitconfig\0core.pager\nless\0")
                .with_help(ToolKind::Diff, HELP)
                .with_help(ToolKind::Merge, HELP),
        )
    }

    #[test]
    fn f_39_lista_global_y_local_redactada_con_conflictos() {
        let git = fake();
        let dto = run(
            &GitConfigHandler::new(git),
            GitConfig {
                repo: Some("/r".into()),
            },
        )
        .unwrap();
        assert!(dto.has_local);
        assert_eq!(dto.global.len(), 3);
        assert_eq!(dto.global[0].origin, "/h/.gitconfig");
        assert!(!dto.global[0].effective, "la anula local");
        assert!(dto.local[0].effective);
        assert_eq!(dto.global[1].value, REDACTED);
        assert!(dto.global[2].read_only);
        assert_eq!(dto.conflicts.len(), 1);
        assert_eq!(dto.conflicts[0].key, "pull.rebase");
        assert!(dto.effective.iter().any(|e| e.scope == "system"));
        let json = serde_json::to_string(&dto).unwrap();
        assert!(
            !json.contains("ghp_"),
            "ningún secreto viaja a la UI: {json}"
        );
    }

    #[test]
    fn f_39_sin_repo_solo_global() {
        let dto = run(&GitConfigHandler::new(fake()), GitConfig { repo: None }).unwrap();
        assert!(!dto.has_local);
        assert!(dto.local.is_empty());
        assert!(dto.conflicts.is_empty());
        assert!(dto.global.iter().all(|e| e.scope == GitConfigScope::Global));
    }

    #[test]
    fn f_39_escribe_con_el_ambito_elegido() {
        let git = fake();
        let h = SetGitConfigHandler::new(git.clone());
        run(
            &h,
            SetGitConfig {
                repo: Some("/r".into()),
                scope: GitConfigScope::Local,
                key: "pull.rebase".into(),
                value: "true".into(),
            },
        )
        .unwrap();
        run(
            &h,
            SetGitConfig {
                repo: Some("/r".into()),
                scope: GitConfigScope::Global,
                key: "fetch.prune".into(),
                value: "true".into(),
            },
        )
        .unwrap();
        let sets = git.sets.lock().unwrap().clone();
        assert_eq!(
            sets[0],
            (
                ConfigLevel::Local,
                Some("/r".into()),
                "pull.rebase".into(),
                "true".into()
            )
        );
        assert_eq!(sets[1].0, ConfigLevel::Global);
        assert_eq!(sets[1].1, None, "global no depende del repositorio");
    }

    #[test]
    fn f_39_rechaza_clave_invalida_solo_lectura_o_local_sin_repo() {
        let git = fake();
        let h = SetGitConfigHandler::new(git.clone());
        let set = |key: &str, scope, repo: Option<&str>| {
            run(
                &h,
                SetGitConfig {
                    repo: repo.map(str::to_string),
                    scope,
                    key: key.into(),
                    value: "x".into(),
                },
            )
            .unwrap_err()
            .code
        };
        assert_eq!(
            set("pull", GitConfigScope::Global, None),
            "git-config.invalid-key"
        );
        assert_eq!(
            set("credential.helper", GitConfigScope::Global, None),
            "git-config.read-only"
        );
        assert_eq!(
            set("pull.rebase", GitConfigScope::Local, None),
            "git-config.no-repo"
        );
        let bad_tool = run(
            &h,
            SetGitConfig {
                repo: None,
                scope: GitConfigScope::Global,
                key: "diff.tool".into(),
                value: "--extcmd=rm".into(),
            },
        )
        .unwrap_err();
        assert_eq!(bad_tool.code, "external-tool.invalid");
        assert!(git.sets.lock().unwrap().is_empty(), "nada se escribe");
    }

    #[test]
    fn f_39_borra_todas_las_apariciones_del_ambito() {
        let git = fake();
        let h = UnsetGitConfigHandler::new(git.clone());
        run(
            &h,
            UnsetGitConfig {
                repo: Some("/r".into()),
                scope: GitConfigScope::Local,
                key: "pull.rebase".into(),
            },
        )
        .unwrap();
        let err = run(
            &h,
            UnsetGitConfig {
                repo: None,
                scope: GitConfigScope::Global,
                key: "credential.helper".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "git-config.read-only");
        assert_eq!(
            git.unsets.lock().unwrap().clone(),
            vec![(ConfigLevel::Local, Some("/r".into()), "pull.rebase".into())]
        );
    }

    #[test]
    fn f_39_detecta_herramientas_y_preferidas() {
        let git = Arc::new(
            FakeGitConfig::default()
                .with_help(ToolKind::Diff, HELP)
                .with_value("merge.tool", "meld"),
        );
        let dto = run(
            &ExternalToolsHandler::new(git),
            ExternalTools { repo: None },
        )
        .unwrap();
        assert_eq!(dto.diff_tools.len(), 2);
        assert!(dto.diff_tools[0].available);
        assert!(dto.merge_tools.is_empty());
        assert_eq!(dto.diff_tool, None);
        assert_eq!(dto.merge_tool.as_deref(), Some("meld"));
    }

    #[test]
    fn f_39_abre_difftool_como_proceso_aparte() {
        let git = Arc::new(
            FakeGitConfig::default()
                .with_help(ToolKind::Diff, HELP)
                .with_value("diff.tool", "meld"),
        );
        let h = OpenDiffToolHandler::new(git.clone());
        run(
            &h,
            OpenDiffTool {
                repo: "/r".into(),
                path: "src/a.rs".into(),
                staged: true,
                ..Default::default()
            },
        )
        .unwrap();
        run(
            &h,
            OpenDiffTool {
                repo: "/r".into(),
                path: "a.rs".into(),
                commit: Some("abc".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let launched = git.launched.lock().unwrap().clone();
        assert_eq!(launched[0].0, "/r");
        assert_eq!(
            launched[0].1,
            [
                "difftool",
                "--no-prompt",
                "-t",
                "meld",
                "--cached",
                "--",
                "src/a.rs"
            ]
        );
        assert_eq!(
            launched[1].1,
            [
                "difftool",
                "--no-prompt",
                "-t",
                "meld",
                "abc^",
                "abc",
                "--",
                "a.rs"
            ]
        );
    }

    #[test]
    fn f_39_difftool_usa_merge_tool_y_ordenes_propias() {
        let git = Arc::new(
            FakeGitConfig::default()
                .with_help(ToolKind::Diff, HELP)
                .with_value("merge.tool", "mio")
                .with_value("difftool.mio.cmd", "mio $LOCAL $REMOTE"),
        );
        run(
            &OpenDiffToolHandler::new(git.clone()),
            OpenDiffTool {
                repo: "/r".into(),
                path: "a".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(git.launched.lock().unwrap()[0].1[3], "mio");
    }

    #[test]
    fn f_39_fallback_sin_herramienta_o_no_instalada() {
        let none = Arc::new(FakeGitConfig::default().with_help(ToolKind::Merge, HELP));
        let err = run(
            &OpenMergeToolHandler::new(none.clone()),
            OpenMergeTool {
                repo: "/r".into(),
                path: "a".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "external-tool.not-configured");
        let missing = Arc::new(
            FakeGitConfig::default()
                .with_help(ToolKind::Merge, HELP)
                .with_value("merge.tool", "bc"),
        );
        let err = run(
            &OpenMergeToolHandler::new(missing.clone()),
            OpenMergeTool {
                repo: "/r".into(),
                path: "a".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "external-tool.not-found");
        assert!(missing.launched.lock().unwrap().is_empty());
        assert!(none.launched.lock().unwrap().is_empty());
    }

    #[test]
    fn f_39_abre_mergetool_con_args_en_array() {
        let git = Arc::new(
            FakeGitConfig::default()
                .with_help(ToolKind::Merge, HELP)
                .with_value("merge.tool", "meld"),
        );
        run(
            &OpenMergeToolHandler::new(git.clone()),
            OpenMergeTool {
                repo: "/r".into(),
                path: "conflicto.txt".into(),
            },
        )
        .unwrap();
        assert_eq!(
            git.launched.lock().unwrap()[0].1,
            [
                "mergetool",
                "--no-prompt",
                "-t",
                "meld",
                "--",
                "conflicto.txt"
            ]
        );
    }
}
