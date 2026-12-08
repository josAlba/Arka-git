//! F-29: hooks de git visibles y gestionables (consultas y acciones; un handler por mensaje).
//!
//! Ninguna acción se lanza sola ni salta un hook: activar, desactivar, ejecutar e instalar los
//! pide el usuario (con confirmación en la UI).

use std::sync::Arc;

use arka_contract::{
    HookContentDto, HookRunDto, HooksDto, InstallSampleHook, RunHook, SetHookEnabled,
    VcHookContent, VcHooks,
};
use async_trait::async_trait;

use super::ports::HookGateway;
use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::version_control::domain::{
    DEFAULT_TEST_MESSAGE, DISABLED_SUFFIX, SAMPLE_COMMIT_MSG_HOOK, SAMPLE_HOOK, build_hooks,
    find_hook_file, supports_hook_run, takes_message, validate_hook_name,
};

/// Tamaño máximo que se muestra del contenido de un hook.
pub const HOOK_CONTENT_LIMIT: usize = 256 * 1024;

/// F-29.1: hooks del repositorio con su estado y última salida conocida.
pub struct HooksQueryHandler {
    hooks: Arc<dyn HookGateway>,
}

impl HooksQueryHandler {
    pub fn new(hooks: Arc<dyn HookGateway>) -> Self {
        Self { hooks }
    }
}

#[async_trait]
impl Handler<VcHooks> for HooksQueryHandler {
    async fn handle(&self, p: VcHooks, _ctx: &Ctx) -> AppResult<HooksDto> {
        Ok(build_hooks(&self.hooks.snapshot(&p.repo).await?))
    }
}

/// F-29.3: contenido de un hook (activo o desactivado) en solo lectura.
pub struct HookContentQueryHandler {
    hooks: Arc<dyn HookGateway>,
}

impl HookContentQueryHandler {
    pub fn new(hooks: Arc<dyn HookGateway>) -> Self {
        Self { hooks }
    }
}

#[async_trait]
impl Handler<VcHookContent> for HookContentQueryHandler {
    async fn handle(&self, p: VcHookContent, _ctx: &Ctx) -> AppResult<HookContentDto> {
        let name = validate_hook_name(&p.name)?;
        let snapshot = self.hooks.snapshot(&p.repo).await?;
        let Some(file) = find_hook_file(&snapshot, name, true)
            .or_else(|| find_hook_file(&snapshot, name, false))
        else {
            return fail("hook.not-found", format!("No hay ningún hook «{name}»"));
        };
        let (content, truncated) = self
            .hooks
            .read(&p.repo, &file.file_name, HOOK_CONTENT_LIMIT)
            .await?;
        Ok(HookContentDto {
            name: name.to_string(),
            path: file.path.clone(),
            content,
            truncated,
        })
    }
}

/// F-29.3: activa o desactiva un hook renombrándolo (`<hook>` ↔ `<hook>.disabled`).
pub struct SetHookEnabledHandler {
    hooks: Arc<dyn HookGateway>,
}

impl SetHookEnabledHandler {
    pub fn new(hooks: Arc<dyn HookGateway>) -> Self {
        Self { hooks }
    }
}

#[async_trait]
impl Handler<SetHookEnabled> for SetHookEnabledHandler {
    async fn handle(&self, p: SetHookEnabled, _ctx: &Ctx) -> AppResult<()> {
        let name = validate_hook_name(&p.name)?;
        let snapshot = self.hooks.snapshot(&p.repo).await?;
        let active = find_hook_file(&snapshot, name, true);
        let disabled = find_hook_file(&snapshot, name, false);
        let disabled_name = format!("{name}{DISABLED_SUFFIX}");
        match (p.enabled, active, disabled) {
            (true, Some(_), _) => fail("hook.already-enabled", format!("«{name}» ya está activo")),
            (true, None, Some(_)) => self.hooks.rename(&p.repo, &disabled_name, name).await,
            (false, Some(_), Some(_)) => fail(
                "hook.exists",
                format!("Ya existe «{disabled_name}»: renómbralo o bórralo antes de desactivar"),
            ),
            (false, Some(_), None) => self.hooks.rename(&p.repo, name, &disabled_name).await,
            (false, None, Some(_)) => fail(
                "hook.already-disabled",
                format!("«{name}» ya está desactivado"),
            ),
            (_, None, None) => fail("hook.not-found", format!("No hay ningún hook «{name}»")),
        }
    }
}

/// F-29.3: «Ejecutar ahora» sin lanzar la operación git que lo contiene.
pub struct RunHookHandler {
    hooks: Arc<dyn HookGateway>,
}

impl RunHookHandler {
    pub fn new(hooks: Arc<dyn HookGateway>) -> Self {
        Self { hooks }
    }
}

#[async_trait]
impl Handler<RunHook> for RunHookHandler {
    async fn handle(&self, p: RunHook, _ctx: &Ctx) -> AppResult<HookRunDto> {
        let name = validate_hook_name(&p.name)?;
        let snapshot = self.hooks.snapshot(&p.repo).await?;
        let Some(file) = find_hook_file(&snapshot, name, true) else {
            return if find_hook_file(&snapshot, name, false).is_some() {
                fail(
                    "hook.disabled",
                    format!("«{name}» está desactivado. Actívalo para ejecutarlo."),
                )
            } else {
                fail("hook.not-found", format!("No hay ningún hook «{name}»"))
            };
        };
        if !file.executable {
            return fail(
                "hook.not-executable",
                format!(
                    "«{name}» no es ejecutable y git lo ignora. Dale permiso de ejecución (chmod +x)."
                ),
            );
        }
        let message = takes_message(name).then(|| {
            p.message
                .as_deref()
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .unwrap_or(DEFAULT_TEST_MESSAGE)
        });
        let via_git = supports_hook_run(snapshot.git_version.as_deref());
        self.hooks.run(&p.repo, name, message, via_git).await
    }
}

/// F-29.3: instala el hook de ejemplo de Arka sin pisar uno existente.
pub struct InstallSampleHookHandler {
    hooks: Arc<dyn HookGateway>,
}

impl InstallSampleHookHandler {
    pub fn new(hooks: Arc<dyn HookGateway>) -> Self {
        Self { hooks }
    }
}

#[async_trait]
impl Handler<InstallSampleHook> for InstallSampleHookHandler {
    async fn handle(&self, p: InstallSampleHook, _ctx: &Ctx) -> AppResult<()> {
        let snapshot = self.hooks.snapshot(&p.repo).await?;
        if find_hook_file(&snapshot, SAMPLE_HOOK, true).is_some()
            || find_hook_file(&snapshot, SAMPLE_HOOK, false).is_some()
        {
            return fail(
                "hook.exists",
                format!("Ya hay un hook «{SAMPLE_HOOK}»; Arka no lo sobrescribe"),
            );
        }
        self.hooks
            .install(&p.repo, SAMPLE_HOOK, SAMPLE_COMMIT_MSG_HOOK)
            .await
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeHooks;
    use crate::version_control::domain::{HookFile, HookSnapshot};

    fn file(name: &str, executable: bool) -> HookFile {
        HookFile {
            file_name: name.into(),
            path: format!("/r/.git/hooks/{name}"),
            executable,
            head: String::new(),
        }
    }

    fn fake(files: Vec<HookFile>, git: &str) -> Arc<FakeHooks> {
        Arc::new(FakeHooks::with(HookSnapshot {
            dir: "/r/.git/hooks".into(),
            files,
            git_version: Some(git.into()),
            ..Default::default()
        }))
    }

    fn set(fake: &Arc<FakeHooks>, name: &str, enabled: bool) -> AppResult<()> {
        run(
            &SetHookEnabledHandler::new(fake.clone()),
            SetHookEnabled {
                repo: "/r".into(),
                name: name.into(),
                enabled,
            },
        )
    }

    #[test]
    fn f_29_lista_los_hooks() {
        let fake = fake(
            vec![file("pre-commit", true), file("pre-commit.sample", true)],
            "git version 2.40.0",
        );
        let out = run(&HooksQueryHandler::new(fake), VcHooks { repo: "/r".into() }).unwrap();
        assert_eq!(out.hooks.len(), 1);
        assert!(out.git_hook_run);
    }

    #[test]
    fn f_29_desactivar_y_reactivar_es_reversible() {
        let fake = fake(vec![file("pre-commit", true)], "git version 2.40.0");
        set(&fake, "pre-commit", false).unwrap();
        assert_eq!(
            set(&fake, "pre-commit", false).unwrap_err().code,
            "hook.already-disabled"
        );
        set(&fake, "pre-commit", true).unwrap();
        assert_eq!(
            set(&fake, "pre-commit", true).unwrap_err().code,
            "hook.already-enabled"
        );
        assert_eq!(
            fake.calls(),
            vec![
                "rename:pre-commit->pre-commit.disabled",
                "rename:pre-commit.disabled->pre-commit"
            ]
        );
    }

    #[test]
    fn f_29_desactivar_no_pisa_un_disabled_existente_ni_acepta_rutas() {
        let fake = fake(
            vec![file("pre-commit", true), file("pre-commit.disabled", true)],
            "git version 2.40.0",
        );
        assert_eq!(
            set(&fake, "pre-commit", false).unwrap_err().code,
            "hook.exists"
        );
        assert_eq!(
            set(&fake, "../../etc/passwd", false).unwrap_err().code,
            "hook.unknown"
        );
        assert_eq!(
            set(&fake, "pre-push", false).unwrap_err().code,
            "hook.not-found"
        );
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn f_29_ejecutar_usa_git_hook_run_o_el_script_segun_la_version() {
        let nuevo = fake(vec![file("pre-commit", true)], "git version 2.36.0");
        let out = run(
            &RunHookHandler::new(nuevo.clone()),
            RunHook {
                repo: "/r".into(),
                name: "pre-commit".into(),
                message: Some("ignorado".into()),
            },
        )
        .unwrap();
        assert!(out.via_git);
        assert_eq!(nuevo.calls(), vec!["run:pre-commit:-:git"]);

        let viejo = fake(vec![file("commit-msg", true)], "git version 2.30.1");
        run(
            &RunHookHandler::new(viejo.clone()),
            RunHook {
                repo: "/r".into(),
                name: "commit-msg".into(),
                message: None,
            },
        )
        .unwrap();
        assert_eq!(
            viejo.calls(),
            vec![format!("run:commit-msg:{DEFAULT_TEST_MESSAGE}:direct")]
        );
    }

    #[test]
    fn f_29_no_ejecuta_hooks_desactivados_inexistentes_ni_no_ejecutables() {
        let fake = fake(
            vec![file("pre-push.disabled", true), file("pre-commit", false)],
            "git version 2.40.0",
        );
        let try_run = |name: &str| {
            run(
                &RunHookHandler::new(fake.clone()),
                RunHook {
                    repo: "/r".into(),
                    name: name.into(),
                    message: None,
                },
            )
            .unwrap_err()
            .code
        };
        assert_eq!(try_run("pre-push"), "hook.disabled");
        assert_eq!(try_run("commit-msg"), "hook.not-found");
        assert_eq!(try_run("pre-commit"), "hook.not-executable");
        assert!(fake.calls().is_empty());
    }

    #[test]
    fn f_29_instalar_el_ejemplo_no_pisa_uno_existente() {
        let vacio = fake(vec![], "git version 2.40.0");
        run(
            &InstallSampleHookHandler::new(vacio.clone()),
            InstallSampleHook { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(vacio.calls(), vec!["install:commit-msg"]);
        for existing in ["commit-msg", "commit-msg.disabled"] {
            let ocupado = fake(vec![file(existing, true)], "git version 2.40.0");
            let e = run(
                &InstallSampleHookHandler::new(ocupado.clone()),
                InstallSampleHook { repo: "/r".into() },
            )
            .unwrap_err();
            assert_eq!(e.code, "hook.exists", "{existing}");
            assert!(ocupado.calls().is_empty());
        }
    }

    #[test]
    fn f_29_el_contenido_se_lee_del_archivo_activo_o_desactivado() {
        let mut hooks = FakeHooks::with(HookSnapshot {
            files: vec![file("pre-push.disabled", true)],
            ..Default::default()
        });
        hooks
            .contents
            .insert("pre-push.disabled".into(), "#!/bin/sh\nexit 0\n".into());
        let out = run(
            &HookContentQueryHandler::new(Arc::new(hooks)),
            VcHookContent {
                repo: "/r".into(),
                name: "pre-push".into(),
            },
        )
        .unwrap();
        assert_eq!(out.path, "/r/.git/hooks/pre-push.disabled");
        assert!(out.content.contains("exit 0") && !out.truncated);
    }
}
