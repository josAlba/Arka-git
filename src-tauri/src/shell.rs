//! Handlers de entrega que necesitan la ventana o el sistema (diálogos, abrir enlaces).

use arka_contract::{
    AppSettingsDto, AssistantWindowFullscreen, NotifySystem, OpenAssistantWindow, OpenBlob,
    OpenExternal, OpenSystemTerminal, PickDirectory, PickPatchFiles, SaveMarkdown, ShowInFolder,
    assistant_window_label, assistant_window_url,
};
use arka_core::shared::{AppResult, Ctx, DocumentStore, DomainError, Handler};
use arka_core::version_control::application::{BlobGateway, validated_side};
use arka_core::version_control::domain::blob::opens_as_program;
use async_trait::async_trait;
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_notification::NotificationExt;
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

/// F-36.2: elige uno o varios parches con el diálogo nativo (vacío si se cancela).
pub struct PickPatchFilesHandler<R: Runtime>(pub AppHandle<R>);

#[async_trait]
impl<R: Runtime> Handler<PickPatchFiles> for PickPatchFilesHandler<R> {
    async fn handle(&self, msg: PickPatchFiles, _ctx: &Ctx) -> AppResult<Vec<String>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut dialog = self
            .0
            .dialog()
            .file()
            .add_filter("Patch", &["patch", "mbox", "diff", "eml"]);
        if let Some(title) = msg.title {
            dialog = dialog.set_title(title);
        }
        dialog.pick_files(move |paths| {
            let _ = tx.send(
                paths
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|p| p.into_path().ok())
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect(),
            );
        });
        rx.await.map_err(|_| {
            DomainError::new("shell.dialog", "No se pudo abrir el selector de archivos")
        })
    }
}

/// F-22.2: guarda un Markdown con el diálogo nativo. No permite rutas arbitrarias desde la UI.
pub struct SaveMarkdownHandler<R: Runtime>(pub AppHandle<R>);

#[async_trait]
impl<R: Runtime> Handler<SaveMarkdown> for SaveMarkdownHandler<R> {
    async fn handle(&self, msg: SaveMarkdown, _ctx: &Ctx) -> AppResult<Option<String>> {
        let suggested = msg
            .suggested_name
            .trim()
            .replace(['/', '\\'], "-")
            .trim_end_matches(".md")
            .to_string();
        let name = if suggested.is_empty() {
            "plan.md".to_string()
        } else {
            format!("{suggested}.md")
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.0
            .dialog()
            .file()
            .set_file_name(&name)
            .add_filter("Markdown", &["md"])
            .save_file(move |p| {
                let _ = tx.send(
                    p.and_then(|p| p.into_path().ok())
                        .map(|p| p.to_string_lossy().into_owned()),
                );
            });
        let Some(path) = rx.await.map_err(|_| {
            DomainError::new("shell.dialog", "No se pudo abrir el diálogo de guardado")
        })?
        else {
            return Ok(None);
        };
        std::fs::write(&path, msg.content).map_err(|e| {
            DomainError::new("shell.write", format!("No se pudo guardar {path}: {e}"))
        })?;
        Ok(Some(path))
    }
}

/// F-28: recorta el texto de una notificación (una línea de título, cuerpo breve).
pub fn notification_text(text: &str, max: usize) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() && c != '\n' { ' ' } else { c })
        .collect();
    let clean = clean.trim();
    if clean.chars().count() <= max {
        return clean.to_string();
    }
    let mut out: String = clean.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// F-28: notificación del sistema. La UI decide cuándo (sin foco y con el ajuste activo).
pub struct NotifySystemHandler<R: Runtime>(pub AppHandle<R>);

#[async_trait]
impl<R: Runtime> Handler<NotifySystem> for NotifySystemHandler<R> {
    async fn handle(&self, msg: NotifySystem, _ctx: &Ctx) -> AppResult<()> {
        self.0
            .notification()
            .builder()
            .title(notification_text(&msg.title, 80))
            .body(notification_text(&msg.body, 240))
            .show()
            .map_err(|e| DomainError::new("shell.notify", e.to_string()))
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

/// F-37.4: abre un lado de un archivo con la aplicación predeterminada del sistema. Una revisión
/// se copia antes a un temporal; el árbol de trabajo se abre en su sitio.
pub struct OpenBlobHandler<R: Runtime> {
    pub app: AppHandle<R>,
    pub blobs: Arc<dyn BlobGateway>,
}

#[async_trait]
impl<R: Runtime> Handler<OpenBlob> for OpenBlobHandler<R> {
    async fn handle(&self, msg: OpenBlob, _ctx: &Ctx) -> AppResult<()> {
        let (path, side) = validated_side(&msg.path, &msg.side)?;
        let file = self.blobs.materialize(&msg.repo, path, &side).await?;
        // Auditoría #413: un ejecutable (o instalador, script, acceso directo…) no se abre: se
        // muestra en su carpeta para que la persona decida.
        if opens_as_program(&file) {
            return self
                .app
                .opener()
                .reveal_item_in_dir(&file)
                .map_err(|e| DomainError::new("shell.reveal", e.to_string()));
        }
        self.app
            .opener()
            .open_path(file, None::<&str>)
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

/// Asistente en ventana propia: una por repositorio; si ya existe, se trae al frente.
pub struct OpenAssistantWindowHandler<R: Runtime>(pub AppHandle<R>);

#[async_trait]
impl<R: Runtime> Handler<OpenAssistantWindow> for OpenAssistantWindowHandler<R> {
    async fn handle(&self, msg: OpenAssistantWindow, _ctx: &Ctx) -> AppResult<()> {
        let error = |e: tauri::Error| DomainError::new("shell.window", e.to_string());
        let label = assistant_window_label(&msg.repo);
        if let Some(window) = self.0.get_webview_window(&label) {
            let _ = window.unminimize();
            return window.set_focus().map_err(error);
        }
        let name = std::path::Path::new(&msg.repo)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| msg.repo.clone());
        let url = WebviewUrl::App(assistant_window_url(&msg.repo).into());
        WebviewWindowBuilder::new(&self.0, label, url)
            .title(format!("Asistente · {name} — Arka Git"))
            .transparent(true)
            .effects(
                tauri::window::EffectsBuilder::new()
                    .effect(tauri::window::Effect::Sidebar)
                    .build(),
            )
            .inner_size(520.0, 780.0)
            .min_inner_size(360.0, 420.0)
            .build()
            .map(|_| ())
            .map_err(error)
    }
}

/// #392: pone en pantalla completa (o la restaura) la ventana del asistente del repositorio.
pub struct AssistantWindowFullscreenHandler<R: Runtime>(pub AppHandle<R>);

#[async_trait]
impl<R: Runtime> Handler<AssistantWindowFullscreen> for AssistantWindowFullscreenHandler<R> {
    async fn handle(&self, msg: AssistantWindowFullscreen, _ctx: &Ctx) -> AppResult<()> {
        let error = |e: tauri::Error| DomainError::new("shell.window", e.to_string());
        let label = assistant_window_label(&msg.repo);
        let window = self.0.get_webview_window(&label).ok_or_else(|| {
            DomainError::new("shell.window", "La ventana del asistente no está abierta")
        })?;
        window.set_fullscreen(msg.fullscreen).map_err(error)
    }
}

/// F-18.4: abre la terminal del sistema en la carpeta del worktree.
///
/// La detección pura por SO vive en `arka-infra::terminal`; aquí solo se aplica la preferencia de
/// Ajustes (`terminal_app`) y se ejecuta con `current_dir` y argumentos en array.
pub struct OpenSystemTerminalHandler {
    settings: Arc<dyn DocumentStore<AppSettingsDto>>,
}

impl OpenSystemTerminalHandler {
    pub fn new(settings: Arc<dyn DocumentStore<AppSettingsDto>>) -> Self {
        Self { settings }
    }
}

#[async_trait]
impl Handler<OpenSystemTerminal> for OpenSystemTerminalHandler {
    async fn handle(&self, msg: OpenSystemTerminal, _ctx: &Ctx) -> AppResult<()> {
        let settings = self.settings.load().await?;
        arka_infra::terminal::open_system_terminal(
            std::env::consts::OS,
            settings.terminal_app.as_deref(),
            &msg.cwd,
        )
        .await
        .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::notification_text;

    #[test]
    fn f_28_el_texto_de_la_notificacion_se_limpia_y_recorta() {
        assert_eq!(notification_text("  Clonado\u{7} ", 80), "Clonado");
        assert_eq!(notification_text("abcdef", 4), "abc…");
        assert_eq!(
            notification_text("línea 1\nlínea 2", 80),
            "línea 1\nlínea 2"
        );
    }
}
