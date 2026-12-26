//! F-34 (#56): adaptador del puerto `UpdaterGateway` sobre `tauri-plugin-updater`.
//!
//! El plugin se usa solo desde Rust, a través del bus CQRS: la ventana no recibe permisos
//! `updater:*` ni `process:*` (la capability no cambia). La clave pública y el endpoint vienen de
//! `plugins.updater` en `tauri.conf.json`; mientras la clave esté vacía, el núcleo responde
//! «no configurado» sin llegar a llamar a este adaptador.

use std::sync::{Arc, Mutex as StdMutex, PoisonError};

use arka_core::shared::{AppResult, DomainError};
use arka_core::updates::application::ports::{ProgressFn, RemoteRelease, UpdaterGateway};
use arka_core::updates::domain::{InstallKind, UpdaterSetup};
use async_trait::async_trait;
use serde_json::Value;
use tauri::utils::config::BundleType;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_updater::{Error as UpdaterError, Update, UpdaterExt};
use tokio::sync::Mutex;

use crate::ipc::AppState;

pub struct TauriUpdater<R: Runtime> {
    app: AppHandle<R>,
    /// Última actualización encontrada: el wizard instala exactamente la que mostró.
    pending: Mutex<Option<Update>>,
    /// Windows: descargada y verificada, a la espera de «Reiniciar» (ver [`installs_on_restart`]).
    staged: StdMutex<Option<(Update, Vec<u8>)>>,
}

/// En Windows el plugin termina el proceso al lanzar el instalador, así que se instala al pulsar
/// «Reiniciar» y no al acabar la descarga (F-34.2).
pub fn installs_on_restart(platform: &str) -> bool {
    platform == "windows"
}

/// El plugin responde `ReleaseNotFound` a cualquier respuesta HTTP fallida. Solo un 404 significa
/// que la última release no trae `latest.json`; el resto es un error y no «estás al día».
pub fn manifest_missing(status: AppResult<u16>) -> AppResult<()> {
    let detail = match status {
        Ok(404) => return Ok(()),
        Ok(status) => format!("HTTP {status}"),
        Err(e) => e.message,
    };
    Err(DomainError::new(
        "updates.network",
        format!("No se pudo comprobar si hay actualizaciones. Inténtalo más tarde. ({detail})"),
    ))
}

impl<R: Runtime> TauriUpdater<R> {
    pub fn new(app: AppHandle<R>) -> Self {
        Self {
            app,
            pending: Mutex::new(None),
            staged: StdMutex::new(None),
        }
    }

    async fn check(&self) -> AppResult<Option<Update>> {
        let app = self.app.clone();
        let updater = self
            .app
            .updater_builder()
            // Solo Windows: el instalador termina el proceso sin pasar por `RunEvent::Exit`.
            .on_before_exit(move || {
                if let Some(state) = app.try_state::<Arc<AppState>>() {
                    state.close_all_terminals();
                }
                app.cleanup_before_exit();
            })
            .build()
            .map_err(error)?;
        match updater.check().await {
            Ok(update) => Ok(update),
            Err(UpdaterError::ReleaseNotFound) => {
                let endpoint = configured_endpoint(self.app.config().plugins.0.get("updater"));
                manifest_missing(arka_infra::http::status_of(&endpoint).await).map(|()| None)
            }
            Err(e) => Err(error(e)),
        }
    }
}

/// `plugins.updater.pubkey` de la configuración compilada (vacía si no existe).
pub fn configured_pubkey(updater: Option<&Value>) -> String {
    updater
        .and_then(|u| u.get("pubkey"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Primer `plugins.updater.endpoints` de la configuración compilada (vacío si no existe).
pub fn configured_endpoint(updater: Option<&Value>) -> String {
    updater
        .and_then(|u| u.pointer("/endpoints/0"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Tipo de instalación según el bundle con el que se empaquetó este binario.
pub fn install_kind(bundle: Option<BundleType>) -> InstallKind {
    match bundle {
        Some(BundleType::App | BundleType::Dmg) => InstallKind::MacApp,
        Some(BundleType::Nsis) => InstallKind::WindowsNsis,
        Some(BundleType::AppImage) => InstallKind::AppImage,
        Some(BundleType::Deb | BundleType::Rpm) => InstallKind::LinuxPackage,
        // No se publica MSI: sin artefacto para él, se trata como no empaquetado.
        Some(BundleType::Msi) | None => InstallKind::Development,
    }
}

/// Traduce los errores del plugin a códigos estables y mensajes comprensibles.
pub fn error(e: UpdaterError) -> DomainError {
    let detail = e.to_string();
    let (code, message) = match e {
        UpdaterError::Minisign(_)
        | UpdaterError::Base64(_)
        | UpdaterError::SignatureUtf8(_)
        | UpdaterError::SignedVersionMismatch { .. }
        | UpdaterError::MissingSignedVersion => (
            "updates.signature",
            "La firma de la actualización no es válida. No se ha instalado nada y sigues en la \
             versión actual.",
        ),
        UpdaterError::Reqwest(_) | UpdaterError::Network(_) | UpdaterError::Http(_) => (
            "updates.network",
            "No se pudo contactar con GitHub Releases. Revisa la conexión e inténtalo de nuevo.",
        ),
        UpdaterError::TargetNotFound(_)
        | UpdaterError::TargetsNotFound(_)
        | UpdaterError::UnsupportedArch
        | UpdaterError::UnsupportedOs => (
            "updates.platform",
            "La última versión no incluye actualización para este sistema o arquitectura.",
        ),
        UpdaterError::Semver(_) | UpdaterError::Serialization(_) | UpdaterError::UrlParse(_) => (
            "updates.manifest",
            "El manifiesto de actualizaciones (latest.json) no es válido.",
        ),
        UpdaterError::EmptyEndpoints | UpdaterError::InsecureTransportProtocol => (
            "updates.not-configured",
            "El endpoint de actualizaciones no está configurado correctamente.",
        ),
        _ => ("updates.install", "No se pudo instalar la actualización."),
    };
    DomainError::new(code, format!("{message} ({detail})"))
}

fn release(update: &Update) -> RemoteRelease {
    RemoteRelease {
        version: update.version.clone(),
        notes: update.body.clone(),
        date: update
            .date
            .and_then(|d| chrono::DateTime::from_timestamp(d.unix_timestamp(), 0))
            .map(|d| d.to_rfc3339()),
    }
}

fn same_version(a: &str, b: &str) -> bool {
    a.trim().trim_start_matches('v') == b.trim().trim_start_matches('v')
}

#[async_trait]
impl<R: Runtime> UpdaterGateway for TauriUpdater<R> {
    fn setup(&self) -> UpdaterSetup {
        UpdaterSetup {
            current_version: self.app.package_info().version.to_string(),
            pubkey: configured_pubkey(self.app.config().plugins.0.get("updater")),
            install: install_kind(tauri::utils::platform::bundle_type()),
        }
    }

    async fn latest(&self) -> AppResult<Option<RemoteRelease>> {
        let update = self.check().await?;
        let found = update.as_ref().map(release);
        *self.pending.lock().await = update;
        Ok(found)
    }

    async fn download_and_install(&self, version: &str, on_chunk: ProgressFn<'_>) -> AppResult<()> {
        let mut pending = self.pending.lock().await;
        let reuse = pending
            .as_ref()
            .is_some_and(|u| same_version(&u.version, version));
        if !reuse {
            *pending = self.check().await?;
        }
        let Some(update) = pending
            .as_ref()
            .filter(|u| same_version(&u.version, version))
        else {
            return Err(DomainError::new(
                "updates.stale",
                format!(
                    "La versión {version} ya no está disponible. Vuelve a buscar actualizaciones."
                ),
            ));
        };
        // `download` verifica la firma.
        let bytes = update
            .download(|chunk, total| on_chunk(chunk as u64, total), || {})
            .await
            .map_err(error)?;
        if installs_on_restart(std::env::consts::OS) {
            *self.staged.lock().unwrap_or_else(PoisonError::into_inner) =
                Some((update.clone(), bytes));
        } else {
            update.install(&bytes).map_err(error)?;
        }
        *pending = None;
        Ok(())
    }

    fn operations_running(&self) -> usize {
        crate::background::operations_running(&self.app)
    }

    fn restart(&self) -> AppResult<()> {
        let staged = self.staged.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((update, bytes)) = staged.as_ref() {
            // Si funciona no vuelve: el instalador cierra Arka, la sustituye y la abre de nuevo.
            return update.install(bytes).map_err(error);
        }
        // Reinicio ordenado: deja que el bucle de eventos cierre terminales y ventanas.
        crate::background::allow_exit(&self.app);
        self.app.request_restart();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_34_4_lee_la_clave_publica_de_la_configuracion_del_plugin() {
        let updater = serde_json::json!({
            "pubkey": "dW50cnVzdGVk",
            "endpoints": ["https://example.invalid/latest.json"]
        });
        assert_eq!(configured_pubkey(Some(&updater)), "dW50cnVzdGVk");
        assert_eq!(
            configured_pubkey(Some(&serde_json::json!({ "pubkey": "" }))),
            ""
        );
        assert_eq!(configured_pubkey(None), "");
    }

    #[test]
    fn f_34_1_solo_un_404_significa_que_no_hay_manifiesto() {
        assert!(manifest_missing(Ok(404)).is_ok());
        for status in [403, 429, 500, 503] {
            let e = manifest_missing(Ok(status)).unwrap_err();
            assert_eq!(e.code, "updates.network");
            assert!(e.message.contains(&status.to_string()), "{}", e.message);
        }
        let e = manifest_missing(Err(DomainError::new("http.request", "sin red"))).unwrap_err();
        assert_eq!(e.code, "updates.network");
    }

    #[test]
    fn f_34_1_el_endpoint_sale_de_la_configuracion_publicada() {
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert!(configured_endpoint(conf.pointer("/plugins/updater")).ends_with("/latest.json"));
        assert_eq!(configured_endpoint(None), "");
    }

    #[test]
    fn f_34_2_en_windows_se_instala_al_reiniciar() {
        assert!(installs_on_restart("windows"));
        assert!(!installs_on_restart("macos"));
        assert!(!installs_on_restart("linux"));
    }

    #[test]
    fn f_34_4_la_configuracion_publicada_incluye_una_clave_publica_valida() {
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let pubkey = configured_pubkey(conf.pointer("/plugins/updater"));
        assert!(
            arka_core::updates::domain::is_configured_pubkey(&pubkey),
            "plugins.updater.pubkey debe ser la clave minisign del updater (docs/release/firma-y-actualizaciones.md)"
        );
    }

    #[test]
    fn f_34_4_el_tipo_de_bundle_decide_si_se_autoactualiza() {
        assert_eq!(install_kind(Some(BundleType::App)), InstallKind::MacApp);
        assert_eq!(install_kind(Some(BundleType::Dmg)), InstallKind::MacApp);
        assert_eq!(
            install_kind(Some(BundleType::Nsis)),
            InstallKind::WindowsNsis
        );
        assert_eq!(
            install_kind(Some(BundleType::AppImage)),
            InstallKind::AppImage
        );
        assert_eq!(
            install_kind(Some(BundleType::Deb)),
            InstallKind::LinuxPackage
        );
        assert_eq!(
            install_kind(Some(BundleType::Rpm)),
            InstallKind::LinuxPackage
        );
        assert_eq!(install_kind(None), InstallKind::Development);
    }

    #[test]
    fn f_34_2_los_errores_del_plugin_tienen_codigos_estables() {
        assert_eq!(
            error(UpdaterError::MissingSignedVersion).code,
            "updates.signature"
        );
        assert_eq!(
            error(UpdaterError::Network("x".into())).code,
            "updates.network"
        );
        assert_eq!(
            error(UpdaterError::TargetsNotFound(vec!["linux-x86_64".into()])).code,
            "updates.platform"
        );
        assert_eq!(
            error(UpdaterError::EmptyEndpoints).code,
            "updates.not-configured"
        );
        assert_eq!(
            error(UpdaterError::DebInstallFailed).code,
            "updates.install"
        );
    }

    #[test]
    fn f_34_2_compara_versiones_con_o_sin_prefijo() {
        assert!(same_version("0.13.0", "v0.13.0"));
        assert!(!same_version("0.13.0", "0.13.1"));
    }
}
