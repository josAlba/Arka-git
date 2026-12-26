//! Doble de prueba del updater.

use std::sync::Mutex;

use async_trait::async_trait;

use crate::shared::{AppResult, DomainError};
use crate::updates::application::ports::{ProgressFn, RemoteRelease, UpdaterGateway};
use crate::updates::domain::{InstallKind, UpdaterSetup};

pub struct FakeUpdater {
    pub setup: UpdaterSetup,
    pub latest: Option<RemoteRelease>,
    /// Trozos que «descarga» `download_and_install` (bytes, total).
    pub chunks: Vec<(u64, Option<u64>)>,
    pub install_error: Option<DomainError>,
    pub operations_running: usize,
    pub checks: Mutex<u32>,
    pub installed: Mutex<Vec<String>>,
    pub restarts: Mutex<u32>,
}

impl FakeUpdater {
    pub fn new(pubkey: &str, install: InstallKind) -> Self {
        Self {
            setup: UpdaterSetup {
                current_version: "0.12.0".into(),
                pubkey: pubkey.into(),
                install,
            },
            latest: None,
            chunks: Vec::new(),
            install_error: None,
            operations_running: 0,
            checks: Mutex::new(0),
            installed: Mutex::new(Vec::new()),
            restarts: Mutex::new(0),
        }
    }

    pub fn with_latest(mut self, version: &str) -> Self {
        self.latest = Some(RemoteRelease {
            version: version.into(),
            notes: Some("- Mejoras".into()),
            date: Some("2026-12-09T10:00:00Z".into()),
        });
        self
    }
}

#[async_trait]
impl UpdaterGateway for FakeUpdater {
    fn setup(&self) -> UpdaterSetup {
        self.setup.clone()
    }

    async fn latest(&self) -> AppResult<Option<RemoteRelease>> {
        *self.checks.lock().unwrap() += 1;
        Ok(self.latest.clone())
    }

    async fn download_and_install(&self, version: &str, on_chunk: ProgressFn<'_>) -> AppResult<()> {
        for (bytes, total) in &self.chunks {
            on_chunk(*bytes, *total);
        }
        if let Some(e) = &self.install_error {
            return Err(e.clone());
        }
        self.installed.lock().unwrap().push(version.to_string());
        Ok(())
    }

    fn operations_running(&self) -> usize {
        self.operations_running
    }

    fn restart(&self) -> AppResult<()> {
        *self.restarts.lock().unwrap() += 1;
        Ok(())
    }
}
