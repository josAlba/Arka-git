//! Dobles de prueba para la sonda de unidades.

use async_trait::async_trait;

use crate::shared::AppResult;
use crate::system::application::ports::VolumeProbe;
use crate::system::domain::Volume;

#[derive(Default)]
pub struct FakeVolumes {
    pub volumes: Vec<Volume>,
}

impl FakeVolumes {
    pub fn new(volumes: Vec<Volume>) -> Self {
        Self { volumes }
    }
}

#[async_trait]
impl VolumeProbe for FakeVolumes {
    async fn volumes(&self) -> AppResult<Vec<Volume>> {
        Ok(self.volumes.clone())
    }
}

/// F-43: sonda de herramientas con binarios y salidas fijados.
pub struct FakeTools {
    pub os: crate::system::domain::Os,
    /// `binario → ruta`.
    pub binaries: std::collections::HashMap<String, String>,
    /// `ruta → salida de versión`.
    pub outputs: std::collections::HashMap<String, String>,
}

impl FakeTools {
    pub fn new(os: crate::system::domain::Os) -> Self {
        Self {
            os,
            binaries: Default::default(),
            outputs: Default::default(),
        }
    }

    pub fn with(mut self, binary: &str, path: &str, output: &str) -> Self {
        self.binaries.insert(binary.into(), path.into());
        if !output.is_empty() {
            self.outputs.insert(path.into(), output.into());
        }
        self
    }
}

#[async_trait]
impl crate::system::application::ports::ToolProbe for FakeTools {
    fn os(&self) -> crate::system::domain::Os {
        self.os
    }
    async fn locate(&self, binary: &str) -> Option<String> {
        self.binaries.get(binary).cloned()
    }
    async fn output(&self, path: &str, _args: &[&str]) -> Option<String> {
        self.outputs.get(path).cloned()
    }
}

/// F-43: instalador que registra lo que se le pide.
#[derive(Default)]
pub struct FakeInstaller {
    pub calls: std::sync::Mutex<Vec<(String, Vec<String>)>>,
    pub fail: Option<String>,
}

#[async_trait]
impl crate::system::application::ports::ToolInstaller for FakeInstaller {
    async fn install(&self, program: &str, args: &[String]) -> AppResult<()> {
        self.calls
            .lock()
            .unwrap()
            .push((program.to_string(), args.to_vec()));
        match &self.fail {
            Some(message) => Err(crate::shared::DomainError::new(
                "system.install.failed",
                message.clone(),
            )),
            None => Ok(()),
        }
    }
}
