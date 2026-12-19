//! F-43: software de terceros — estado detectado e instalación automática.

use std::collections::HashMap;
use std::sync::Arc;

use arka_contract::{InstallMethodDto, InstallThirdPartyTool, ThirdPartyToolDto, ThirdPartyTools};
use async_trait::async_trait;

use crate::shared::{AppResult, Ctx, DomainError, Handler};
use crate::system::application::ports::{ToolInstaller, ToolProbe};
use crate::system::domain::third_party::{self, parse_version};

/// `system.thirdPartyTools`: estado de cada herramienta del catálogo. No muta nada.
pub struct ThirdPartyToolsHandler {
    probe: Arc<dyn ToolProbe>,
}

impl ThirdPartyToolsHandler {
    pub fn new(probe: Arc<dyn ToolProbe>) -> Self {
        Self { probe }
    }
}

#[async_trait]
impl Handler<ThirdPartyTools> for ThirdPartyToolsHandler {
    async fn handle(&self, _q: ThirdPartyTools, _ctx: &Ctx) -> AppResult<Vec<ThirdPartyToolDto>> {
        let catalog = third_party::catalog(self.probe.os());
        // Cada instalador se busca una sola vez aunque lo usen varias herramientas.
        let mut installers: HashMap<&str, bool> = HashMap::new();
        let mut out = Vec::with_capacity(catalog.len());
        for tool in catalog {
            let path = self.probe.locate(tool.binary).await;
            let version = match &path {
                Some(path) => self
                    .probe
                    .output(path, tool.version_args)
                    .await
                    .as_deref()
                    .and_then(parse_version),
                None => None,
            };
            let mut methods = Vec::with_capacity(tool.methods.len());
            for method in &tool.methods {
                let available = match installers.get(method.program) {
                    Some(found) => *found,
                    None => {
                        let found = self.probe.locate(method.program).await.is_some();
                        installers.insert(method.program, found);
                        found
                    }
                };
                methods.push(InstallMethodDto {
                    id: method.id.into(),
                    label: method.label.into(),
                    command: method.command(),
                    automatic: available && !method.privileged,
                });
            }
            out.push(ThirdPartyToolDto {
                id: tool.id,
                name: tool.name.into(),
                purpose: tool.purpose.into(),
                required: tool.required,
                installed: path.is_some(),
                version,
                path,
                docs_url: tool.docs_url.into(),
                install_methods: methods,
            });
        }
        Ok(out)
    }
}

/// `system.installThirdPartyTool`: ejecuta un método automático del catálogo.
pub struct InstallThirdPartyToolHandler {
    probe: Arc<dyn ToolProbe>,
    installer: Arc<dyn ToolInstaller>,
}

impl InstallThirdPartyToolHandler {
    pub fn new(probe: Arc<dyn ToolProbe>, installer: Arc<dyn ToolInstaller>) -> Self {
        Self { probe, installer }
    }
}

#[async_trait]
impl Handler<InstallThirdPartyTool> for InstallThirdPartyToolHandler {
    async fn handle(&self, c: InstallThirdPartyTool, _ctx: &Ctx) -> AppResult<()> {
        let tool = third_party::find(self.probe.os(), c.tool).ok_or_else(|| {
            DomainError::new("system.install.unknown-tool", "Herramienta desconocida")
        })?;
        let method = tool.method(&c.method).ok_or_else(|| {
            DomainError::new(
                "system.install.unknown-method",
                format!(
                    "{} no se puede instalar con «{}» en este sistema",
                    tool.name, c.method
                ),
            )
        })?;
        if method.privileged {
            return Err(DomainError::new(
                "system.install.privileged",
                format!(
                    "Este método necesita privilegios de administrador. Ejecuta en una terminal: {}",
                    method.command()
                ),
            ));
        }
        let program = self.probe.locate(method.program).await.ok_or_else(|| {
            DomainError::new(
                "system.install.missing-installer",
                format!("No se encuentra «{}» en este equipo", method.program),
            )
        })?;
        let args: Vec<String> = method.args.iter().map(|a| a.to_string()).collect();
        self.installer.install(&program, &args).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arka_contract::ThirdPartyToolId;

    use super::*;
    use crate::shared::testing::run;
    use crate::system::application::fakes::{FakeInstaller, FakeTools};
    use crate::system::domain::Os;

    #[test]
    fn f_43_detecta_instaladas_con_version_y_ruta() {
        let probe = FakeTools::new(Os::MacOs)
            .with("git", "/usr/bin/git", "git version 2.43.0")
            .with(
                "gh",
                "/opt/homebrew/bin/gh",
                "gh version 2.45.0 (2024-03-04)",
            )
            .with("brew", "/opt/homebrew/bin/brew", "");
        let tools = run(
            &ThirdPartyToolsHandler::new(Arc::new(probe)),
            ThirdPartyTools,
        )
        .unwrap();
        assert_eq!(tools.len(), 3);
        let gh = &tools[1];
        assert!(gh.installed);
        assert_eq!(gh.version.as_deref(), Some("2.45.0"));
        assert_eq!(gh.path.as_deref(), Some("/opt/homebrew/bin/gh"));
        let engram = &tools[2];
        assert_eq!(engram.id, ThirdPartyToolId::Engram);
        assert!(!engram.installed);
        assert!(engram.version.is_none());
        let brew = engram
            .install_methods
            .iter()
            .find(|m| m.id == "brew")
            .unwrap();
        assert!(brew.automatic, "brew está disponible");
        let go = engram
            .install_methods
            .iter()
            .find(|m| m.id == "go")
            .unwrap();
        assert!(!go.automatic, "go no está instalado");
    }

    #[test]
    fn f_43_los_metodos_con_sudo_nunca_son_automaticos() {
        let probe = FakeTools::new(Os::Linux).with("apt", "/usr/bin/apt", "");
        let tools = run(
            &ThirdPartyToolsHandler::new(Arc::new(probe)),
            ThirdPartyTools,
        )
        .unwrap();
        let apt = tools[0]
            .install_methods
            .iter()
            .find(|m| m.id == "apt")
            .unwrap();
        assert!(!apt.automatic);
        assert_eq!(apt.command, "sudo apt install git");
    }

    #[test]
    fn f_43_instala_con_el_programa_resuelto_y_args_en_array() {
        let probe = Arc::new(FakeTools::new(Os::MacOs).with("brew", "/opt/homebrew/bin/brew", ""));
        let installer = Arc::new(FakeInstaller::default());
        let handler = InstallThirdPartyToolHandler::new(probe, installer.clone());
        run(
            &handler,
            InstallThirdPartyTool {
                tool: ThirdPartyToolId::Engram,
                method: "brew".into(),
            },
        )
        .unwrap();
        let calls = installer.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "/opt/homebrew/bin/brew");
        assert_eq!(calls[0].1, ["install", "gentleman-programming/tap/engram"]);
    }

    #[test]
    fn f_43_rechaza_metodos_desconocidos_privilegiados_o_sin_instalador() {
        let probe = Arc::new(FakeTools::new(Os::Linux).with("apt", "/usr/bin/apt", ""));
        let installer = Arc::new(FakeInstaller::default());
        let handler = InstallThirdPartyToolHandler::new(probe, installer.clone());
        let install = |tool, method: &str| {
            run(
                &handler,
                InstallThirdPartyTool {
                    tool,
                    method: method.into(),
                },
            )
            .unwrap_err()
            .code
        };
        assert_eq!(
            install(ThirdPartyToolId::Engram, "winget"),
            "system.install.unknown-method"
        );
        assert_eq!(
            install(ThirdPartyToolId::Git, "apt"),
            "system.install.privileged"
        );
        assert_eq!(
            install(ThirdPartyToolId::Engram, "brew"),
            "system.install.missing-installer"
        );
        assert!(installer.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn f_43_el_error_del_instalador_se_propaga() {
        let probe = Arc::new(FakeTools::new(Os::MacOs).with("brew", "/b/brew", ""));
        let installer = Arc::new(FakeInstaller {
            fail: Some("Error: No available formula".into()),
            ..Default::default()
        });
        let err = run(
            &InstallThirdPartyToolHandler::new(probe, installer),
            InstallThirdPartyTool {
                tool: ThirdPartyToolId::Gh,
                method: "brew".into(),
            },
        )
        .unwrap_err();
        assert_eq!(err.code, "system.install.failed");
        assert!(err.message.contains("No available formula"));
    }
}
