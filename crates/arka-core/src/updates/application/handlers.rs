//! Casos de uso de actualizaciones (F-34).
//!
//! - `updates.check` (Query): sin clave pública o en una instalación que no se autoactualiza no
//!   toca la red; si no, consulta el manifiesto y compara versiones.
//! - `updates.install` (Command, streaming): descarga con progreso, verifica la firma e instala la
//!   versión que el usuario confirmó en el wizard.
//! - `updates.restart` (Command): reinicia para aplicarla.

use std::sync::{Arc, Mutex};

use arka_contract::{CheckForUpdates, InstallUpdate, RestartApp, UpdateCheckDto};
use async_trait::async_trait;

use crate::shared::{AppResult, Ctx, Handler, fail};
use crate::updates::application::ports::UpdaterGateway;
use crate::updates::domain::{AppVersion, DownloadProgress, UpdateAvailability};

fn not_ready(availability: UpdateAvailability) -> AppResult<()> {
    match availability {
        UpdateAvailability::Ready => Ok(()),
        UpdateAvailability::NotConfigured => fail(
            "updates.not-configured",
            "Las actualizaciones automáticas no están configuradas en esta compilación",
        ),
        UpdateAvailability::Unsupported(_) => fail(
            "updates.unsupported",
            "Esta instalación no se puede actualizar desde la aplicación",
        ),
    }
}

/// F-34.1: buscar actualizaciones.
pub struct CheckForUpdatesHandler {
    updater: Arc<dyn UpdaterGateway>,
}

impl CheckForUpdatesHandler {
    pub fn new(updater: Arc<dyn UpdaterGateway>) -> Self {
        Self { updater }
    }
}

#[async_trait]
impl Handler<CheckForUpdates> for CheckForUpdatesHandler {
    async fn handle(&self, _msg: CheckForUpdates, _ctx: &Ctx) -> AppResult<UpdateCheckDto> {
        let setup = self.updater.setup();
        let current = setup.current_version.clone();
        match setup.availability() {
            UpdateAvailability::NotConfigured => {
                return Ok(UpdateCheckDto::NotConfigured { current });
            }
            UpdateAvailability::Unsupported(reason) => {
                return Ok(UpdateCheckDto::Unsupported { current, reason });
            }
            UpdateAvailability::Ready => {}
        }
        let installed = AppVersion::parse(&current)?;
        let Some(release) = self.updater.latest().await? else {
            return Ok(UpdateCheckDto::UpToDate { current });
        };
        // El plugin ya filtra, pero el núcleo no se fía de un manifiesto que anuncie una versión
        // igual o anterior (evita «actualizar» a una release más vieja).
        let remote = AppVersion::parse(&release.version)?;
        if !remote.is_newer_than(&installed) {
            return Ok(UpdateCheckDto::UpToDate { current });
        }
        Ok(UpdateCheckDto::Available {
            current,
            version: remote.to_string(),
            notes: release
                .notes
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty()),
            date: release.date,
        })
    }
}

/// F-34.2: descargar e instalar la versión confirmada.
pub struct InstallUpdateHandler {
    updater: Arc<dyn UpdaterGateway>,
}

impl InstallUpdateHandler {
    pub fn new(updater: Arc<dyn UpdaterGateway>) -> Self {
        Self { updater }
    }
}

#[async_trait]
impl Handler<InstallUpdate> for InstallUpdateHandler {
    async fn handle(&self, msg: InstallUpdate, ctx: &Ctx) -> AppResult<()> {
        let setup = self.updater.setup();
        not_ready(setup.availability())?;
        let target = AppVersion::parse(&msg.version)?;
        if !target.is_newer_than(&AppVersion::parse(&setup.current_version)?) {
            return fail(
                "updates.not-newer",
                format!(
                    "La versión {target} no es posterior a la instalada ({})",
                    setup.current_version
                ),
            );
        }
        let progress = Mutex::new(DownloadProgress::new());
        let emit = |report: arka_contract::UpdateProgressDto| {
            if let Ok(json) = serde_json::to_string(&report) {
                ctx.emit(json);
            }
        };
        let on_chunk = |bytes: u64, total: Option<u64>| {
            let report = progress
                .lock()
                .ok()
                .and_then(|mut p| p.advance(bytes, total));
            if let Some(report) = report {
                emit(report);
            }
        };
        self.updater
            .download_and_install(&target.to_string(), &on_chunk)
            .await?;
        if let Ok(mut p) = progress.lock() {
            emit(p.finish());
        }
        Ok(())
    }
}

/// F-34.3: reiniciar para aplicar la actualización, si no hay nada en curso que se interrumpa.
pub struct RestartAppHandler {
    updater: Arc<dyn UpdaterGateway>,
}

impl RestartAppHandler {
    pub fn new(updater: Arc<dyn UpdaterGateway>) -> Self {
        Self { updater }
    }
}

#[async_trait]
impl Handler<RestartApp> for RestartAppHandler {
    async fn handle(&self, _msg: RestartApp, _ctx: &Ctx) -> AppResult<()> {
        // Tauri no deja cancelar un reinicio: se comprueba antes de pedirlo.
        let running = self.updater.operations_running();
        if running > 0 {
            return fail(
                "updates.busy",
                format!(
                    "Operaciones en curso: {running}. Espera a que terminen o cancélalas y vuelve a \
                     pulsar «Reiniciar»"
                ),
            );
        }
        self.updater.restart()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arka_contract::{UpdateProgressDto, UpdateUnsupportedReason};

    use super::*;
    use crate::shared::DomainError;
    use crate::shared::testing::{capturing_ctx, run, run_with};
    use crate::updates::application::fakes::FakeUpdater;
    use crate::updates::domain::InstallKind;
    use crate::updates::domain::setup::SAMPLE_PUBKEY;

    fn ready() -> FakeUpdater {
        FakeUpdater::new(SAMPLE_PUBKEY, InstallKind::MacApp)
    }

    fn check(fake: FakeUpdater) -> (UpdateCheckDto, u32) {
        let fake = Arc::new(fake);
        let out = run(&CheckForUpdatesHandler::new(fake.clone()), CheckForUpdates).unwrap();
        let checks = *fake.checks.lock().unwrap();
        (out, checks)
    }

    #[test]
    fn f_34_4_sin_clave_publica_no_consulta_la_red() {
        let (out, checks) = check(FakeUpdater::new("", InstallKind::MacApp).with_latest("9.0.0"));
        assert_eq!(
            out,
            UpdateCheckDto::NotConfigured {
                current: "0.12.0".into()
            }
        );
        assert_eq!(checks, 0);
    }

    #[test]
    fn f_34_4_un_paquete_del_sistema_no_se_autoactualiza() {
        let (out, checks) =
            check(FakeUpdater::new(SAMPLE_PUBKEY, InstallKind::LinuxPackage).with_latest("9.0.0"));
        assert_eq!(
            out,
            UpdateCheckDto::Unsupported {
                current: "0.12.0".into(),
                reason: UpdateUnsupportedReason::PackageManager
            }
        );
        assert_eq!(checks, 0);
    }

    #[test]
    fn f_34_1_anuncia_la_version_nueva_con_sus_notas() {
        let (out, checks) = check(ready().with_latest("v0.13.0"));
        assert_eq!(
            out,
            UpdateCheckDto::Available {
                current: "0.12.0".into(),
                version: "0.13.0".into(),
                notes: Some("- Mejoras".into()),
                date: Some("2026-12-09T10:00:00Z".into()),
            }
        );
        assert_eq!(checks, 1);
    }

    #[test]
    fn f_34_1_sin_release_o_con_una_igual_o_anterior_esta_al_dia() {
        let up_to_date = UpdateCheckDto::UpToDate {
            current: "0.12.0".into(),
        };
        assert_eq!(check(ready()).0, up_to_date);
        assert_eq!(check(ready().with_latest("0.12.0")).0, up_to_date);
        assert_eq!(check(ready().with_latest("0.11.5")).0, up_to_date);
    }

    #[test]
    fn f_34_1_un_manifiesto_con_version_invalida_es_un_error() {
        let fake = Arc::new(ready().with_latest("latest"));
        let e = run(&CheckForUpdatesHandler::new(fake), CheckForUpdates).unwrap_err();
        assert_eq!(e.code, "updates.invalid-version");
    }

    #[test]
    fn f_34_2_instala_con_progreso_y_cierra_al_cien() {
        let mut fake = ready();
        fake.chunks = vec![(400, Some(1000)), (1, Some(1000)), (599, Some(1000))];
        let fake = Arc::new(fake);
        let (ctx, chunks) = capturing_ctx();
        run_with(
            &InstallUpdateHandler::new(fake.clone()),
            InstallUpdate {
                version: "v0.13.0".into(),
            },
            &ctx,
        )
        .unwrap();
        assert_eq!(*fake.installed.lock().unwrap(), vec!["0.13.0".to_string()]);
        let reports: Vec<UpdateProgressDto> = chunks
            .lock()
            .unwrap()
            .iter()
            .map(|c| serde_json::from_str(c).unwrap())
            .collect();
        let percents: Vec<_> = reports.iter().map(|r| r.percent).collect();
        assert_eq!(percents, vec![Some(40), Some(100), Some(100)]);
        assert_eq!(reports.last().unwrap().downloaded, 1000);
    }

    #[test]
    fn f_34_2_no_instala_sin_configurar_ni_versiones_no_posteriores() {
        let not_configured = Arc::new(FakeUpdater::new("", InstallKind::AppImage));
        let e = run(
            &InstallUpdateHandler::new(not_configured.clone()),
            InstallUpdate {
                version: "0.13.0".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "updates.not-configured");
        assert!(not_configured.installed.lock().unwrap().is_empty());

        let dev = Arc::new(FakeUpdater::new(SAMPLE_PUBKEY, InstallKind::Development));
        let e = run(
            &InstallUpdateHandler::new(dev),
            InstallUpdate {
                version: "0.13.0".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "updates.unsupported");

        let fake = Arc::new(ready());
        for old in ["0.12.0", "0.11.0", "0.12.0-rc.1"] {
            let e = run(
                &InstallUpdateHandler::new(fake.clone()),
                InstallUpdate {
                    version: old.into(),
                },
            )
            .unwrap_err();
            assert_eq!(e.code, "updates.not-newer", "{old}");
        }
        assert!(fake.installed.lock().unwrap().is_empty());
    }

    #[test]
    fn f_34_2_una_firma_invalida_se_propaga_sin_instalar() {
        let mut fake = ready();
        fake.chunks = vec![(10, Some(10))];
        fake.install_error = Some(DomainError::new(
            "updates.signature",
            "La firma de la actualización no es válida",
        ));
        let fake = Arc::new(fake);
        let e = run(
            &InstallUpdateHandler::new(fake.clone()),
            InstallUpdate {
                version: "0.13.0".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "updates.signature");
        assert!(fake.installed.lock().unwrap().is_empty());
    }

    #[test]
    fn f_34_3_reinicia_a_traves_del_puerto() {
        let fake = Arc::new(ready());
        run(&RestartAppHandler::new(fake.clone()), RestartApp).unwrap();
        assert_eq!(*fake.restarts.lock().unwrap(), 1);
    }

    #[test]
    fn f_34_3_no_reinicia_con_operaciones_en_curso() {
        let mut fake = ready();
        fake.operations_running = 2;
        let fake = Arc::new(fake);
        let e = run(&RestartAppHandler::new(fake.clone()), RestartApp).unwrap_err();
        assert_eq!(e.code, "updates.busy");
        assert!(e.message.contains('2'), "{}", e.message);
        assert_eq!(*fake.restarts.lock().unwrap(), 0);
    }
}
