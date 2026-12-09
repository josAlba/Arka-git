//! ¿Puede esta instalación actualizarse sola? (F-33.4)
//!
//! Sin clave pública del updater en `tauri.conf.json` (o con un marcador) no hay nada con qué
//! verificar la firma: la búsqueda no toca la red y la UI muestra «actualizaciones no configuradas».

use arka_contract::UpdateUnsupportedReason;

/// Cómo se instaló la app (lo detecta el adaptador a partir del binario empaquetado).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// `.app`/DMG en macOS.
    MacApp,
    /// Instalador NSIS en Windows.
    WindowsNsis,
    /// AppImage en Linux: se reemplaza a sí misma.
    AppImage,
    /// `.deb`/`.rpm`: la actualiza el gestor de paquetes (#56: solo AppImage se autoactualiza).
    LinuxPackage,
    /// `cargo tauri dev` o binario sin empaquetar.
    Development,
}

/// Lo que el adaptador sabe de esta compilación, sin tocar la red.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdaterSetup {
    pub current_version: String,
    /// `plugins.updater.pubkey` de `tauri.conf.json` (vacía mientras no haya claves).
    pub pubkey: String,
    pub install: InstallKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateAvailability {
    Ready,
    NotConfigured,
    Unsupported(UpdateUnsupportedReason),
}

/// `untrusted comment:` en base64: así empieza siempre la clave pública que escribe
/// `cargo tauri signer generate` (un archivo minisign codificado en base64).
const MINISIGN_PREFIX: &str = "dW50cnVzdGVkIGNvbW1lbnQ6";

/// Longitud mínima de esa clave en base64 (las reales tienen unos 150 caracteres).
const MIN_PUBKEY_LEN: usize = 100;

/// ¿Es una clave pública de `cargo tauri signer generate` (minisign en base64)?
///
/// No se descodifica aquí (lo hace el plugin al verificar la firma): basta con descartar la clave
/// vacía y cualquier marcador o texto de ejemplo, que nunca empieza como una clave real.
pub fn is_configured_pubkey(pubkey: &str) -> bool {
    let key = pubkey.trim();
    key.len() >= MIN_PUBKEY_LEN
        && key.starts_with(MINISIGN_PREFIX)
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
}

impl UpdaterSetup {
    pub fn availability(&self) -> UpdateAvailability {
        if !is_configured_pubkey(&self.pubkey) {
            return UpdateAvailability::NotConfigured;
        }
        match self.install {
            InstallKind::MacApp | InstallKind::WindowsNsis | InstallKind::AppImage => {
                UpdateAvailability::Ready
            }
            InstallKind::LinuxPackage => {
                UpdateAvailability::Unsupported(UpdateUnsupportedReason::PackageManager)
            }
            InstallKind::Development => {
                UpdateAvailability::Unsupported(UpdateUnsupportedReason::Development)
            }
        }
    }
}

/// Clave pública con el formato real de `cargo tauri signer generate` (de prueba, no es de Arka).
#[cfg(test)]
pub const SAMPLE_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDU0RUEyMjI4RTM1QTY0QzAKUldUQVpGcmpLQ0xxVk9JV2tDV3BaVmpXYWllUENsVHJjNTVzL0VqTUI0ZTdHRXV2MVQ4WS9IUkUK";

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(pubkey: &str, install: InstallKind) -> UpdaterSetup {
        UpdaterSetup {
            current_version: "0.12.0".into(),
            pubkey: pubkey.into(),
            install,
        }
    }

    #[test]
    fn f_33_4_sin_clave_publica_no_esta_configurado() {
        for key in [
            "",
            "   ",
            "REEMPLAZAR_CON_LA_CLAVE_PUBLICA_DEL_UPDATER_GENERADA_POR_TAURI",
            "PLACEHOLDERPUBKEYPLACEHOLDERPUBKEYPLACEHOLDER",
            "corta",
            "esto no es base64 aunque sea bastante larga, con espacios",
            // Prefijo correcto pero recortada o con caracteres que no son base64.
            &SAMPLE_PUBKEY[..60],
            SAMPLE_PUBKEY.replace('K', " ").as_str(),
            // Otra clave base64 larga que no es minisign.
            "QUJDRA==".repeat(20).as_str(),
        ] {
            assert!(!is_configured_pubkey(key), "{key:?}");
            assert_eq!(
                setup(key, InstallKind::MacApp).availability(),
                UpdateAvailability::NotConfigured
            );
        }
        assert!(is_configured_pubkey(SAMPLE_PUBKEY));
        assert!(is_configured_pubkey(&format!("  {SAMPLE_PUBKEY}\n")));
    }

    #[test]
    fn f_33_4_solo_app_nsis_y_appimage_se_actualizan_solas() {
        for install in [
            InstallKind::MacApp,
            InstallKind::WindowsNsis,
            InstallKind::AppImage,
        ] {
            assert_eq!(
                setup(SAMPLE_PUBKEY, install).availability(),
                UpdateAvailability::Ready
            );
        }
        assert_eq!(
            setup(SAMPLE_PUBKEY, InstallKind::LinuxPackage).availability(),
            UpdateAvailability::Unsupported(UpdateUnsupportedReason::PackageManager)
        );
        assert_eq!(
            setup(SAMPLE_PUBKEY, InstallKind::Development).availability(),
            UpdateAvailability::Unsupported(UpdateUnsupportedReason::Development)
        );
    }

    #[test]
    fn f_33_4_sin_clave_gana_no_configurado_aunque_sea_un_paquete() {
        assert_eq!(
            setup("", InstallKind::LinuxPackage).availability(),
            UpdateAvailability::NotConfigured
        );
    }
}
