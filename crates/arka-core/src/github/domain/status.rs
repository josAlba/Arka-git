//! F-13.1: estado de la integración con GitHub mediante `gh`.

/// Resultado de comprobar instalación y sesión de `gh`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ForgeStatus {
    pub installed: bool,
    pub authenticated: bool,
    pub version: Option<String>,
    pub user: Option<String>,
    pub host: Option<String>,
    /// Texto de guía cuando falta `gh` o la sesión.
    pub detail: Option<String>,
}

impl ForgeStatus {
    pub fn missing() -> Self {
        Self {
            installed: false,
            authenticated: false,
            detail: Some(
                "No se encuentra GitHub CLI. Instálalo desde https://cli.github.com y vuelve a comprobarlo."
                    .into(),
            ),
            ..Default::default()
        }
    }

    pub fn unauthenticated(version: Option<String>) -> Self {
        Self {
            installed: true,
            authenticated: false,
            version,
            detail: Some(
                "GitHub CLI está instalado, pero no hay una sesión iniciada. Ejecuta `gh auth login` en una terminal."
                    .into(),
            ),
            ..Default::default()
        }
    }

    pub fn ready(&self) -> bool {
        self.installed && self.authenticated
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_13_1_la_guia_distingue_falta_de_instalacion_y_falta_de_sesion() {
        let missing = ForgeStatus::missing();
        assert!(!missing.ready());
        assert!(
            missing
                .detail
                .as_deref()
                .unwrap()
                .contains("cli.github.com")
        );

        let anon = ForgeStatus::unauthenticated(Some("2.60.1".into()));
        assert!(anon.installed && !anon.authenticated);
        assert!(anon.detail.as_deref().unwrap().contains("gh auth login"));

        let ready = ForgeStatus {
            installed: true,
            authenticated: true,
            ..Default::default()
        };
        assert!(ready.ready());
    }
}
