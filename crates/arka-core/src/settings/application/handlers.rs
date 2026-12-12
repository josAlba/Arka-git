//! Casos de uso de `settings` (F-14).
//!
//! Los valores por defecto (`AppSettingsDto::default()`) los aporta el store cuando no hay documento guardado.

use std::sync::Arc;

use arka_contract::{AppSettingsDto, GetSettings, SetLaunchAtLogin, UpdateSettings};
use async_trait::async_trait;

use crate::settings::application::ports::AutostartPort;
use crate::settings::domain::apply_patch;
use crate::shared::{AppResult, Ctx, DocumentStore, DocumentStoreExt, Handler};

pub type SettingsStore = dyn DocumentStore<AppSettingsDto>;

/// F-14: ajustes actuales.
pub struct GetSettingsHandler {
    store: Arc<SettingsStore>,
}

impl GetSettingsHandler {
    pub fn new(store: Arc<SettingsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<GetSettings> for GetSettingsHandler {
    async fn handle(&self, _p: GetSettings, _ctx: &Ctx) -> AppResult<AppSettingsDto> {
        self.store.load().await
    }
}

/// F-14: actualización parcial validada.
pub struct UpdateSettingsHandler {
    store: Arc<SettingsStore>,
}

impl UpdateSettingsHandler {
    pub fn new(store: Arc<SettingsStore>) -> Self {
        Self { store }
    }
}

#[async_trait]
impl Handler<UpdateSettings> for UpdateSettingsHandler {
    async fn handle(&self, p: UpdateSettings, _ctx: &Ctx) -> AppResult<()> {
        self.store
            .modify(|current| {
                *current = apply_patch(current, p.patch)?;
                Ok(())
            })
            .await
    }
}

/// F-42.8: «Arrancar con el sistema». Primero el SO; si falla, el ajuste no cambia.
pub struct SetLaunchAtLoginHandler {
    store: Arc<SettingsStore>,
    autostart: Arc<dyn AutostartPort>,
}

impl SetLaunchAtLoginHandler {
    pub fn new(store: Arc<SettingsStore>, autostart: Arc<dyn AutostartPort>) -> Self {
        Self { store, autostart }
    }
}

#[async_trait]
impl Handler<SetLaunchAtLogin> for SetLaunchAtLoginHandler {
    async fn handle(&self, p: SetLaunchAtLogin, _ctx: &Ctx) -> AppResult<()> {
        self.autostart.set_enabled(p.enabled).await?;
        self.store
            .modify(|next| {
                next.launch_at_login = p.enabled;
                Ok(())
            })
            .await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arka_contract::{
        AppSettingsDto, GetSettings, MessageKind, SetLaunchAtLogin, SettingsPatch, Theme,
        UpdateSettings,
    };
    use futures::executor::block_on;

    use super::*;
    use crate::shared::testing::run;
    use crate::shared::{Bus, Ctx, InMemoryDocumentStore};

    fn store() -> Arc<InMemoryDocumentStore<AppSettingsDto>> {
        Arc::new(InMemoryDocumentStore::new(AppSettingsDto::default()))
    }

    #[test]
    fn f_14_mezcla_valores_por_defecto_y_actualiza_parcialmente() {
        let s = store();
        assert_eq!(
            run(&GetSettingsHandler::new(s.clone()), GetSettings).unwrap(),
            AppSettingsDto::default()
        );
        let patch = SettingsPatch {
            theme: Some(Theme::Light),
            ..Default::default()
        };
        run(
            &UpdateSettingsHandler::new(s.clone()),
            UpdateSettings { patch },
        )
        .unwrap();
        let got = run(&GetSettingsHandler::new(s), GetSettings).unwrap();
        assert_eq!(
            got,
            AppSettingsDto {
                theme: Theme::Light,
                ..Default::default()
            }
        );
    }

    #[test]
    fn f_42_el_comportamiento_al_cerrar_se_guarda_y_se_conserva() {
        use arka_contract::CloseBehavior;
        let s = store();
        assert_eq!(
            run(&GetSettingsHandler::new(s.clone()), GetSettings)
                .unwrap()
                .close_behavior,
            CloseBehavior::Background
        );
        let patch = SettingsPatch {
            close_behavior: Some(CloseBehavior::Quit),
            ..Default::default()
        };
        run(
            &UpdateSettingsHandler::new(s.clone()),
            UpdateSettings { patch },
        )
        .unwrap();
        let other = SettingsPatch {
            theme: Some(Theme::Light),
            ..Default::default()
        };
        run(
            &UpdateSettingsHandler::new(s.clone()),
            UpdateSettings { patch: other },
        )
        .unwrap();
        assert_eq!(
            run(&GetSettingsHandler::new(s), GetSettings)
                .unwrap()
                .close_behavior,
            CloseBehavior::Quit,
            "un patch sin el campo no lo toca"
        );
    }

    #[test]
    fn f_42_8_arrancar_con_el_sistema_registra_en_el_so_y_guarda_el_ajuste() {
        use crate::settings::application::fakes::FakeAutostart;
        let s = store();
        let os = Arc::new(FakeAutostart::default());
        let handler = SetLaunchAtLoginHandler::new(s.clone(), os.clone());
        run(&handler, SetLaunchAtLogin { enabled: true }).unwrap();
        assert!(block_on(s.load()).unwrap().launch_at_login);
        run(&handler, SetLaunchAtLogin { enabled: false }).unwrap();
        assert!(!block_on(s.load()).unwrap().launch_at_login);
        assert_eq!(*os.calls.lock().unwrap(), vec![true, false]);
    }

    #[test]
    fn f_42_8_si_el_so_falla_el_ajuste_no_cambia() {
        use crate::settings::application::fakes::FakeAutostart;
        use crate::shared::DomainError;
        let s = store();
        let os = Arc::new(FakeAutostart::default());
        *os.error.lock().unwrap() = Some(DomainError::new("settings.autostart", "sin permisos"));
        let e = run(
            &SetLaunchAtLoginHandler::new(s.clone(), os),
            SetLaunchAtLogin { enabled: true },
        )
        .unwrap_err();
        assert_eq!(e.code, "settings.autostart");
        assert!(!block_on(s.load()).unwrap().launch_at_login);
    }

    #[test]
    fn f_14_valida_valores() {
        let s = store();
        let bad_git = UpdateSettings {
            patch: SettingsPatch {
                git_path: Some(" ".into()),
                ..Default::default()
            },
        };
        assert_eq!(
            run(&UpdateSettingsHandler::new(s.clone()), bad_git)
                .unwrap_err()
                .code,
            "settings.invalid-git"
        );
        // Un tema desconocido ni siquiera llega al handler: el contrato tipado lo rechaza en el IPC.
        let bus = Bus::new().register::<UpdateSettings, _>(UpdateSettingsHandler::new(s));
        let payload = serde_json::json!({ "patch": { "theme": "neon" } });
        let e = block_on(bus.dispatch_json(
            MessageKind::Command,
            "settings.update",
            payload,
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(e.code, "ipc.invalid-payload");
    }
}
