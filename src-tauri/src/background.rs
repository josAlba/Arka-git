//! F-42 (#258): Arka en segundo plano. Icono de la bandeja, cierre a la bandeja, «Salir» con
//! confirmación si hay trabajo en curso y reapertura de la ventana existente.
//!
//! Capa fina sobre Tauri: la decisión (ocultar / salir / confirmar) es la función pura
//! `arka_core::settings::domain::decide_close`. Lo que vive aquí (eventos de ventana, bandeja)
//! no se puede probar en Playwright; solo se prueban sus funciones puras.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use arka_contract::{AppSettingsDto, CloseBehavior, GetSettings, Language};
use arka_core::settings::application::AutostartPort;
use arka_core::settings::domain::{
    CloseContext, CloseDecision, CloseTrigger, decide_close, starts_hidden,
};
use arka_core::shared::Ctx;
use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, MenuItemKind, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime, State, WindowEvent, Wry};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_notification::NotificationExt;

use crate::ipc::AppState;

/// Ventana principal (las del asistente, `assistant-*`, se cierran como siempre).
pub const MAIN_WINDOW: &str = "main";
/// La UI muestra el diálogo «Hay operaciones en curso, ¿salir igualmente?».
pub const QUIT_REQUESTED_EVENT: &str = "arka://quit-requested";
/// `true` al ocultarse a la bandeja, `false` al volver: el fetch automático no se pausa.
pub const BACKGROUND_EVENT: &str = "arka://background";

const NOTICE_MARKER: &str = "background-notice-shown";
const NO_TRAY_MARKER: &str = "background-no-tray-warned";

/// Estado del modo segundo plano (transporte, no dominio).
pub struct BackgroundState {
    data_dir: PathBuf,
    tray_available: AtomicBool,
    /// La salida ya está decidida (o confirmada): `ExitRequested` no vuelve a preguntar.
    exit_allowed: AtomicBool,
    /// «Abrir Arka», estado y «Salir»: se reetiquetan al cambiar el idioma (F-42.9).
    tray_items: Mutex<Option<TrayItems>>,
    /// macOS: «Salir de Arka Git» del menú de la app (F-42.3).
    app_quit_item: Mutex<Option<MenuItem<Wry>>>,
    language: Mutex<Language>,
}

impl BackgroundState {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
            tray_available: AtomicBool::new(false),
            exit_allowed: AtomicBool::new(false),
            tray_items: Mutex::new(None),
            app_quit_item: Mutex::new(None),
            language: Mutex::new(Language::Es),
        }
    }

    pub fn tray_available(&self) -> bool {
        self.tray_available.load(Ordering::SeqCst)
    }

    fn allow_exit(&self) {
        self.exit_allowed.store(true, Ordering::SeqCst);
    }

    pub fn exit_allowed(&self) -> bool {
        self.exit_allowed.load(Ordering::SeqCst)
    }

    fn language(&self) -> Language {
        self.language.lock().map_or(Language::Es, |l| *l)
    }

    /// Marca un aviso de una sola vez; `true` si es la primera.
    fn first_time(&self, marker: &str) -> bool {
        let path = self.data_dir.join(marker);
        if path.exists() {
            return false;
        }
        let _ = std::fs::create_dir_all(&self.data_dir);
        let _ = std::fs::write(path, b"1");
        true
    }
}

/// Entradas del menú de la bandeja que cambian de texto.
struct TrayItems {
    open: MenuItem<Wry>,
    status: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

/// F-42.8: argumento con el que el sistema lanza Arka al iniciar sesión.
pub const AUTOSTART_ARG: &str = "--autostart";

/// Lo que la UI necesita saber (Ajustes → General y aviso de «sin bandeja»).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundInfo {
    pub tray_available: bool,
    /// Primera vez que se arranca sin bandeja con «segundo plano»: la UI avisa una vez.
    pub warn_no_tray: bool,
    /// La ventana está oculta en la bandeja (p. ej. al arrancar con el sistema).
    pub hidden: bool,
}

/// Textos de la bandeja por idioma (la bandeja no pasa por el i18n del WASM).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayTexts {
    pub open: &'static str,
    pub quit: &'static str,
    /// Entrada del menú de la app en macOS.
    pub app_quit: &'static str,
    pub tooltip: &'static str,
    pub notice_title: &'static str,
    pub notice_body: &'static str,
}

pub fn tray_texts(language: Language) -> TrayTexts {
    match language {
        Language::Es => TrayTexts {
            open: "Abrir Arka",
            quit: "Salir",
            app_quit: "Salir de Arka Git",
            tooltip: "Arka Git",
            notice_title: "Arka sigue en segundo plano",
            notice_body: "Arka sigue trayendo cambios de los remotos; la memoria y las terminales siguen activas. \
                          Ábrelo desde el icono de la bandeja; «Salir» lo cierra del todo.",
        },
        Language::En => TrayTexts {
            open: "Open Arka",
            quit: "Quit",
            app_quit: "Quit Arka Git",
            tooltip: "Arka Git",
            notice_title: "Arka is still running in the background",
            notice_body: "Auto-fetch, memory and terminals keep running. Open it from the \
                          tray icon; «Quit» closes it completely.",
        },
    }
}

/// Línea de estado del menú de la bandeja.
pub fn status_text(language: Language, running: usize) -> String {
    match (language, running) {
        (Language::Es, 0) => "Sin tareas en curso".into(),
        (Language::Es, 1) => "1 tarea en curso".into(),
        (Language::Es, n) => format!("{n} tareas en curso"),
        (Language::En, 0) => "No tasks running".into(),
        (Language::En, 1) => "1 task running".into(),
        (Language::En, n) => format!("{n} tasks running"),
    }
}

/// Trabajo que se interrumpiría al salir: streams (push, clone, indexación, IA…) y commands
/// (commit, merge, rebase…).
pub fn operations_running<R: Runtime>(app: &AppHandle<R>) -> usize {
    app.try_state::<Arc<AppState>>()
        .map(|state| state.operations_running())
        .unwrap_or(0)
}

/// Lo que cuenta la bandeja: solo los streams. Los commands suelen durar milisegundos y refrescar
/// el menú con cada uno costaría una vuelta al hilo principal.
fn tasks_running<R: Runtime>(app: &AppHandle<R>) -> usize {
    app.try_state::<Arc<AppState>>()
        .map(|state| state.streams.len())
        .unwrap_or(0)
}

fn settings<R: Runtime>(app: &AppHandle<R>) -> AppSettingsDto {
    let Some(state) = app.try_state::<Arc<AppState>>() else {
        return AppSettingsDto::default();
    };
    let bus = state.inner().clone();
    tauri::async_runtime::block_on(
        async move { bus.bus.dispatch(GetSettings, &Ctx::default()).await },
    )
    .unwrap_or_default()
}

fn background<R: Runtime>(app: &AppHandle<R>) -> Option<State<'_, BackgroundState>> {
    app.try_state::<BackgroundState>()
}

/// Muestra y enfoca la ventana principal (bandeja, Dock, segunda instancia).
pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.emit(BACKGROUND_EVENT, false);
    }
}

fn hide_main<R: Runtime>(app: &AppHandle<R>) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let _ = window.emit(BACKGROUND_EVENT, true);
    let _ = window.hide();
    let Some(bg) = background(app) else { return };
    if bg.first_time(NOTICE_MARKER) {
        let texts = tray_texts(bg.language());
        let _ = app
            .notification()
            .builder()
            .title(texts.notice_title)
            .body(texts.notice_body)
            .show();
    }
}

fn confirm_quit<R: Runtime>(app: &AppHandle<R>, running: usize) {
    show_main(app);
    let _ = app.emit_to(MAIN_WINDOW, QUIT_REQUESTED_EVENT, running);
}

fn context<R: Runtime>(app: &AppHandle<R>, trigger: CloseTrigger) -> CloseContext {
    let settings = settings(app);
    if let Some(bg) = background(app)
        && let Ok(mut language) = bg.language.lock()
    {
        *language = settings.language;
    }
    CloseContext {
        trigger,
        behavior: settings.close_behavior,
        tray_available: background(app).is_some_and(|bg| bg.tray_available()),
        operations_running: operations_running(app),
    }
}

/// «Salir» de verdad (bandeja o Cmd/Ctrl+Q desde la UI).
pub fn request_quit<R: Runtime>(app: &AppHandle<R>) {
    let ctx = context(app, CloseTrigger::Quit);
    match decide_close(ctx) {
        CloseDecision::ConfirmQuit => confirm_quit(app, ctx.operations_running),
        CloseDecision::Quit | CloseDecision::Hide => quit_now(app),
    }
}

fn quit_now<R: Runtime>(app: &AppHandle<R>) {
    exit_without_asking(app, 0);
}

/// Sale con `code` sin volver a preguntar.
pub fn exit_without_asking<R: Runtime>(app: &AppHandle<R>, code: i32) {
    allow_exit(app);
    app.exit(code);
}

/// La salida (o el reinicio) ya está decidida: `ExitRequested` no vuelve a preguntar.
pub fn allow_exit<R: Runtime>(app: &AppHandle<R>) {
    if let Some(bg) = background(app) {
        bg.allow_exit();
    }
}

/// `WindowEvent` de la ventana principal: cerrar oculta, sale o pide confirmación.
pub fn on_window_event<R: Runtime>(window: &tauri::Window<R>, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    if window.label() != MAIN_WINDOW {
        return;
    }
    let app = window.app_handle();
    let ctx = context(app, CloseTrigger::CloseButton);
    // Nunca se deja que se cierre sola: Tauri solo termina al cerrarse la última ventana, y con una
    // del asistente abierta Arka seguiría viva sin ventana principal ni forma de recuperarla.
    api.prevent_close();
    match decide_close(ctx) {
        CloseDecision::Hide => hide_main(app),
        CloseDecision::ConfirmQuit => confirm_quit(app, ctx.operations_running),
        CloseDecision::Quit => quit_now(app),
    }
}

/// `RunEvent::ExitRequested` sin decisión previa: si hay
/// trabajo en curso, se pide confirmación en lugar de salir.
pub fn should_prevent_exit<R: Runtime>(app: &AppHandle<R>) -> bool {
    if background(app).is_none_or(|bg| bg.exit_allowed()) {
        return false;
    }
    let ctx = context(app, CloseTrigger::Quit);
    if decide_close(ctx) == CloseDecision::ConfirmQuit {
        confirm_quit(app, ctx.operations_running);
        return true;
    }
    false
}

/// Icono de la bandeja y si es una plantilla. En macOS es la silueta del logo: el sistema solo usa
/// su transparencia y la pinta en blanco o negro según la barra de menús, como el resto.
fn tray_icon(macos: bool, app_icon: Option<&Image<'_>>) -> Option<(Image<'static>, bool)> {
    if macos {
        return Some((tauri::include_image!("icons/tray-template.png"), true));
    }
    app_icon.map(|icon| (icon.clone().to_owned(), false))
}

/// Crea el icono de la bandeja si el sistema tiene una. Devuelve si quedó disponible.
pub fn setup_tray(app: &AppHandle<Wry>) -> bool {
    let language = settings(app).language;
    if let Some(bg) = background(app)
        && let Ok(mut current) = bg.language.lock()
    {
        *current = language;
    }
    if !tray_supported() {
        return false;
    }
    let texts = tray_texts(language);
    let built = (|| -> tauri::Result<TrayItems> {
        let open = MenuItem::with_id(app, "arka-open", texts.open, true, None::<&str>)?;
        let status = MenuItem::with_id(
            app,
            "arka-status",
            status_text(language, 0),
            false,
            None::<&str>,
        )?;
        let quit = MenuItem::with_id(app, "arka-quit", texts.quit, true, None::<&str>)?;
        let separator = PredefinedMenuItem::separator(app)?;
        let menu = Menu::with_items(app, &[&open, &status, &separator, &quit])?;
        let mut builder = TrayIconBuilder::with_id("arka")
            .tooltip(texts.tooltip)
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| match event.id().as_ref() {
                "arka-open" => show_main(app),
                "arka-quit" => request_quit(app),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_main(tray.app_handle());
                }
            });
        if let Some((icon, template)) =
            tray_icon(cfg!(target_os = "macos"), app.default_window_icon())
        {
            builder = builder.icon(icon).icon_as_template(template);
        }
        builder.build(app)?;
        Ok(TrayItems { open, status, quit })
    })();
    match built {
        Ok(items) => {
            if let Some(bg) = background(app)
                && let Ok(mut current) = bg.tray_items.lock()
            {
                *current = Some(items);
            }
            true
        }
        Err(e) => {
            eprintln!("[arka] sin bandeja del sistema: {e}");
            false
        }
    }
}

/// Id propio: Tauri entrega cada evento de menú a todos los oyentes, también al de la bandeja.
const APP_QUIT_ID: &str = "arka-app-quit";

/// macOS: el «Salir» del menú por defecto termina el proceso sin emitir `ExitRequested`, así que
/// no se podría confirmar. Se sustituye por una entrada propia que pasa por [`request_quit`].
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn setup_app_menu(app: &AppHandle<Wry>) -> tauri::Result<()> {
    let menu = Menu::default(app)?;
    // El menú de la app es el primero y «Salir» su última entrada (`tauri::menu::Menu::default`).
    let Some(MenuItemKind::Submenu(app_menu)) = menu.items()?.into_iter().next() else {
        return Ok(());
    };
    let Some(last) = app_menu.items()?.len().checked_sub(1) else {
        return Ok(());
    };
    let language = background(app).map_or(Language::Es, |bg| bg.language());
    let quit = MenuItem::with_id(
        app,
        APP_QUIT_ID,
        tray_texts(language).app_quit,
        true,
        Some("CmdOrCtrl+Q"),
    )?;
    app_menu.remove_at(last)?;
    app_menu.append(&quit)?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id().as_ref() == APP_QUIT_ID {
            request_quit(app);
        }
    });
    if let Some(bg) = background(app)
        && let Ok(mut current) = bg.app_quit_item.lock()
    {
        *current = Some(quit);
    }
    Ok(())
}

/// Refresca la línea «N tareas en curso» del menú de la bandeja.
pub fn refresh_status<R: Runtime>(app: &AppHandle<R>) {
    let Some(bg) = background(app) else { return };
    let text = status_text(bg.language(), tasks_running(app));
    if let Ok(items) = bg.tray_items.lock()
        && let Some(items) = items.as_ref()
    {
        let _ = items.status.set_text(text);
    }
}

/// F-42.9: tras guardar los ajustes, la bandeja cambia de idioma al momento.
pub fn apply_language<R: Runtime>(app: &AppHandle<R>, language: Language) {
    let Some(bg) = background(app) else { return };
    if let Ok(mut current) = bg.language.lock() {
        *current = language;
    }
    let texts = tray_texts(language);
    if let Ok(item) = bg.app_quit_item.lock()
        && let Some(item) = item.as_ref()
    {
        let _ = item.set_text(texts.app_quit);
    }
    if let Ok(items) = bg.tray_items.lock()
        && let Some(items) = items.as_ref()
    {
        let _ = items.open.set_text(texts.open);
        let _ = items.quit.set_text(texts.quit);
        let _ = items
            .status
            .set_text(status_text(language, tasks_running(app)));
    }
}

/// F-42.8: al arrancar, la ventana (creada oculta) se muestra salvo que la haya lanzado el
/// sistema con «Arrancar con el sistema» activo y haya bandeja.
pub fn show_on_startup(app: &AppHandle<Wry>, args: &[String]) {
    let launched_at_login = args.iter().any(|a| a == AUTOSTART_ARG);
    let settings = settings(app);
    let tray = background(app).is_some_and(|bg| bg.tray_available());
    if !starts_hidden(launched_at_login, settings.launch_at_login, tray)
        && let Some(window) = app.get_webview_window(MAIN_WINDOW)
    {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// F-42.8: adaptador de `AutostartPort` sobre `tauri-plugin-autostart`.
pub struct TauriAutostart<R: Runtime>(pub AppHandle<R>);

#[async_trait::async_trait]
impl<R: Runtime> AutostartPort for TauriAutostart<R> {
    async fn set_enabled(&self, enabled: bool) -> arka_core::shared::AppResult<()> {
        let manager = self.0.autolaunch();
        let result = if enabled {
            manager.enable()
        } else {
            manager.disable()
        };
        result.map_err(|e| arka_core::shared::DomainError::new("settings.autostart", e.to_string()))
    }
}

pub fn set_tray_available<R: Runtime>(app: &AppHandle<R>, available: bool) {
    if let Some(bg) = background(app) {
        bg.tray_available.store(available, Ordering::SeqCst);
    }
}

/// F-42.1: la UI pregunta si hay bandeja (Ajustes) y si debe avisar de que no la hay.
#[tauri::command]
pub fn app_background_info(app: AppHandle) -> BackgroundInfo {
    let tray_available = background(&app).is_some_and(|bg| bg.tray_available());
    let warn_no_tray = !tray_available
        && settings(&app).close_behavior == CloseBehavior::Background
        && background(&app).is_some_and(|bg| bg.first_time(NO_TRAY_MARKER));
    let hidden = app
        .get_webview_window(MAIN_WINDOW)
        .is_some_and(|w| !w.is_visible().unwrap_or(true));
    BackgroundInfo {
        tray_available,
        warn_no_tray,
        hidden,
    }
}

/// F-42.3: «Salir» pedido desde la UI (Cmd/Ctrl+Q). `force` = ya confirmado en el diálogo.
#[tauri::command]
pub fn app_quit(app: AppHandle, force: bool) {
    if force {
        quit_now(&app);
    } else {
        request_quit(&app);
    }
}

// ───────── Disponibilidad de la bandeja ─────────

/// `ARKA_NO_TRAY=1` fuerza el modo sin bandeja (pruebas y sistemas raros).
fn tray_supported() -> bool {
    if std::env::var_os("ARKA_NO_TRAY").is_some_and(|v| v != "0") {
        return false;
    }
    platform_tray_supported()
}

#[cfg(not(target_os = "linux"))]
fn platform_tray_supported() -> bool {
    true
}

/// Linux: hace falta la librería de AppIndicator (la carga `tray-icon` en tiempo de ejecución y
/// aborta si no está) y un host StatusNotifier en el bus de sesión (GNOME sin extensión no
/// tiene).
#[cfg(target_os = "linux")]
fn platform_tray_supported() -> bool {
    let dirs = library_dirs(
        std::env::var("LD_LIBRARY_PATH").ok().as_deref(),
        std::env::var("APPDIR").ok().as_deref(),
    );
    if !appindicator_present(&dirs, |p| p.exists()) {
        return false;
    }
    tauri::async_runtime::block_on(status_notifier_host()).unwrap_or(true)
}

#[cfg(target_os = "linux")]
async fn status_notifier_host() -> Option<bool> {
    let output = tokio::time::timeout(
        std::time::Duration::from_millis(1500),
        tokio::process::Command::new("dbus-send")
            .args([
                "--session",
                "--print-reply",
                "--dest=org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus.NameHasOwner",
                "string:org.kde.StatusNotifierWatcher",
            ])
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_name_has_owner(&String::from_utf8_lossy(&output.stdout))
}

/// Solo se usan en Linux; son puras y se prueban en todas las plataformas.
///
/// Respuesta de `dbus-send --print-reply … NameHasOwner`: `boolean true|false`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn parse_name_has_owner(stdout: &str) -> Option<bool> {
    stdout
        .split_whitespace()
        .skip_while(|w| *w != "boolean")
        .nth(1)
        .and_then(|v| match v {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        })
}

/// Librerías que `tray-icon` intenta cargar (por orden).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const APPINDICATOR_LIBS: [&str; 2] = ["libayatana-appindicator3.so.1", "libappindicator3.so.1"];

/// Carpetas donde buscarlas: `LD_LIBRARY_PATH`, el AppImage y las del sistema.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn library_dirs(ld_library_path: Option<&str>, appdir: Option<&str>) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = ld_library_path
        .unwrap_or_default()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .collect();
    if let Some(appdir) = appdir.filter(|d| !d.is_empty()) {
        dirs.push(Path::new(appdir).join("usr/lib"));
    }
    for dir in [
        "/usr/lib",
        "/usr/lib64",
        "/usr/local/lib",
        "/lib",
        "/lib64",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/lib/x86_64-linux-gnu",
        "/lib/aarch64-linux-gnu",
    ] {
        dirs.push(PathBuf::from(dir));
    }
    dirs
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn appindicator_present(dirs: &[PathBuf], exists: impl Fn(&Path) -> bool) -> bool {
    dirs.iter()
        .any(|dir| APPINDICATOR_LIBS.iter().any(|lib| exists(&dir.join(lib))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_42_2_la_respuesta_de_dbus_dice_si_hay_host_de_bandeja() {
        let yes = "method return time=1 sender=org.freedesktop.DBus -> destination=:1.9 serial=3 reply_serial=2\n   boolean true\n";
        assert_eq!(parse_name_has_owner(yes), Some(true));
        assert_eq!(
            parse_name_has_owner("method return …\n   boolean false\n"),
            Some(false)
        );
        assert_eq!(parse_name_has_owner("Error org.freedesktop.DBus"), None);
    }

    #[test]
    fn f_42_2_busca_appindicator_en_ld_library_path_appimage_y_sistema() {
        let dirs = library_dirs(Some("/opt/a::/opt/b"), Some("/tmp/.mount_arka"));
        assert_eq!(dirs[0], PathBuf::from("/opt/a"));
        assert_eq!(dirs[1], PathBuf::from("/opt/b"));
        assert_eq!(dirs[2], PathBuf::from("/tmp/.mount_arka/usr/lib"));
        assert!(dirs.contains(&PathBuf::from("/usr/lib/x86_64-linux-gnu")));
        let found = appindicator_present(&dirs, |p| {
            p == Path::new("/tmp/.mount_arka/usr/lib/libayatana-appindicator3.so.1")
        });
        assert!(found);
        assert!(!appindicator_present(&dirs, |_| false));
        assert!(appindicator_present(&dirs, |p| {
            p == Path::new("/usr/lib/libappindicator3.so.1")
        }));
    }

    #[test]
    fn f_42_2_el_icono_de_la_barra_de_menus_de_macos_es_una_plantilla_monocroma() {
        let (icon, template) = tray_icon(true, None).expect("icono de macOS");
        assert!(template);
        let pixels = icon.rgba().as_chunks::<4>().0;
        assert!(pixels.iter().all(|p| p[..3] == [0, 0, 0]), "sin colores");
        assert!(pixels.iter().any(|p| p[3] == 255), "hay dibujo");
        assert_eq!(pixels[0][3], 0, "fondo transparente");
    }

    #[test]
    fn f_42_2_fuera_de_macos_la_bandeja_usa_el_icono_de_la_app() {
        let app_icon = Image::new_owned(vec![1, 2, 3, 255], 1, 1);
        let (icon, template) = tray_icon(false, Some(&app_icon)).expect("icono de la app");
        assert!(!template);
        assert_eq!(icon.rgba(), app_icon.rgba());
        assert!(tray_icon(false, None).is_none());
    }

    #[test]
    fn f_42_2_textos_de_la_bandeja_en_los_dos_idiomas() {
        assert_eq!(tray_texts(Language::Es).open, "Abrir Arka");
        assert_eq!(tray_texts(Language::En).quit, "Quit");
        assert_eq!(tray_texts(Language::Es).app_quit, "Salir de Arka Git");
        assert_eq!(status_text(Language::Es, 0), "Sin tareas en curso");
        assert_eq!(status_text(Language::Es, 3), "3 tareas en curso");
        assert_eq!(status_text(Language::En, 1), "1 task running");
    }

    #[test]
    fn f_42_1_el_aviso_de_una_sola_vez_se_recuerda() {
        let dir = std::env::temp_dir().join(format!("arka-bg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bg = BackgroundState::new(&dir);
        assert!(bg.first_time("marca"));
        assert!(!bg.first_time("marca"));
        assert!(BackgroundState::new(&dir).first_time("otra"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
