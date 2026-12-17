//! F-34 · Actualizaciones (#56).

use serde::{Deserialize, Serialize};

/// F-34.4: por qué esta instalación no puede actualizarse sola.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateUnsupportedReason {
    /// Instalada con `.deb`/`.rpm`: la actualiza el gestor de paquetes del sistema.
    PackageManager,
    /// Ejecución de desarrollo (`cargo tauri dev`) o binario sin empaquetar.
    Development,
}

/// F-34.1: resultado de buscar actualizaciones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum UpdateCheckDto {
    /// No hay clave pública del updater en esta compilación: no se consulta la red.
    #[serde(rename_all = "camelCase")]
    NotConfigured { current: String },
    #[serde(rename_all = "camelCase")]
    Unsupported {
        current: String,
        reason: UpdateUnsupportedReason,
    },
    #[serde(rename_all = "camelCase")]
    UpToDate { current: String },
    #[serde(rename_all = "camelCase")]
    Available {
        current: String,
        version: String,
        /// Notas de la versión (Markdown) tal como vienen en `latest.json`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        notes: Option<String>,
        /// Fecha de publicación (RFC 3339) si el manifiesto la incluye.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        date: Option<String>,
    },
}

/// F-34.1: consulta el manifiesto `latest.json` de GitHub Releases. No descarga nada.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CheckForUpdates;
message!(CheckForUpdates, "updates.check", Query, UpdateCheckDto);

/// F-34.2: descarga, verifica la firma e instala la versión confirmada en el wizard.
///
/// En streaming emite [`UpdateProgressDto`] serializado como JSON.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallUpdate {
    pub version: String,
}
message!(InstallUpdate, "updates.install", Command, ());

/// F-34.2: progreso de la descarga (fragmento del streaming de `updates.install`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressDto {
    pub downloaded: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    /// 0–100 si se conoce el tamaño total.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u8>,
}

/// F-34.3: reinicia la aplicación para terminar de aplicar la actualización.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RestartApp;
message!(RestartApp, "updates.restart", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_34_el_resultado_de_buscar_actualizaciones_se_etiqueta_por_estado() {
        let available = UpdateCheckDto::Available {
            current: "0.12.0".into(),
            version: "0.13.0".into(),
            notes: Some("- Nuevo".into()),
            date: None,
        };
        assert_eq!(
            serde_json::to_value(&available).unwrap(),
            serde_json::json!({"status":"available","current":"0.12.0","version":"0.13.0","notes":"- Nuevo"})
        );
        let unsupported = UpdateCheckDto::Unsupported {
            current: "0.12.0".into(),
            reason: UpdateUnsupportedReason::PackageManager,
        };
        assert_eq!(
            serde_json::to_value(&unsupported).unwrap(),
            serde_json::json!({"status":"unsupported","current":"0.12.0","reason":"packageManager"})
        );
        let back: UpdateCheckDto =
            serde_json::from_str(r#"{"status":"notConfigured","current":"0.12.0"}"#).unwrap();
        assert_eq!(
            back,
            UpdateCheckDto::NotConfigured {
                current: "0.12.0".into()
            }
        );
        let progress = UpdateProgressDto {
            downloaded: 10,
            total: Some(100),
            percent: Some(10),
        };
        assert_eq!(
            serde_json::to_string(&progress).unwrap(),
            r#"{"downloaded":10,"total":100,"percent":10}"#
        );
        assert_eq!(CheckForUpdates::TYPE, "updates.check");
        assert_eq!(InstallUpdate::KIND, MessageKind::Command);
    }
}
