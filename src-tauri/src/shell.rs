//! Handlers de entrega que necesitan la ventana o el sistema (diálogos, abrir enlaces).

use arka_contract::{OpenExternal, PickDirectory, ShowInFolder};
use arka_core::shared::{AppResult, Ctx, DomainError, Handler};
use async_trait::async_trait;
use tauri::{AppHandle, Runtime};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

pub struct PickDirectoryHandler<R: Runtime>(pub AppHandle<R>);

#[async_trait]
impl<R: Runtime> Handler<PickDirectory> for PickDirectoryHandler<R> {
    async fn handle(&self, msg: PickDirectory, _ctx: &Ctx) -> AppResult<Option<String>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut dialog = self.0.dialog().file();
        if let Some(title) = msg.title {
            dialog = dialog.set_title(title);
        }
        dialog.pick_folder(move |p| {
            let _ = tx.send(
                p.and_then(|p| p.into_path().ok())
                    .map(|p| p.to_string_lossy().into_owned()),
            );
        });
        rx.await.map_err(|_| {
            DomainError::new("shell.dialog", "No se pudo abrir el selector de carpetas")
        })
    }
}

pub struct OpenExternalHandler<R: Runtime>(pub AppHandle<R>);

#[async_trait]
impl<R: Runtime> Handler<OpenExternal> for OpenExternalHandler<R> {
    async fn handle(&self, msg: OpenExternal, _ctx: &Ctx) -> AppResult<()> {
        // Solo enlaces https (constitución VII).
        if !msg.url.starts_with("https://") {
            return Err(DomainError::new(
                "shell.invalid-url",
                "Solo se pueden abrir enlaces https://",
            ));
        }
        self.0
            .opener()
            .open_url(msg.url, None::<&str>)
            .map_err(|e| DomainError::new("shell.open", e.to_string()))
    }
}

pub struct ShowInFolderHandler<R: Runtime>(pub AppHandle<R>);

#[async_trait]
impl<R: Runtime> Handler<ShowInFolder> for ShowInFolderHandler<R> {
    async fn handle(&self, msg: ShowInFolder, _ctx: &Ctx) -> AppResult<()> {
        self.0
            .opener()
            .reveal_item_in_dir(&msg.path)
            .map_err(|e| DomainError::new("shell.reveal", e.to_string()))
    }
}
