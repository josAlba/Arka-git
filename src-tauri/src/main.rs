//! Arka Git — punto de entrada de la aplicación de escritorio (Tauri 2).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod background;
mod container;
mod doctor;
mod ipc;
mod shell;
mod smoke;
mod terminal;
mod updater;

use std::path::PathBuf;
use std::sync::Arc;

use tauri::Manager;
use tauri_plugin_window_state::StateFlags;

fn main() {
    // F-32.5: ssh-keygen/ssh-add lanzan este mismo binario como `SSH_ASKPASS` para pedir la
    // passphrase; responde y termina antes de abrir ninguna ventana.
    if let Some(code) = arka_infra::askpass::run_if_requested() {
        std::process::exit(code);
    }
    // F-21.26: modo CLI de diagnóstico, sin arrancar la interfaz.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--doctor") {
        let filtered = args
            .into_iter()
            .filter(|a| a != "--doctor")
            .collect::<Vec<_>>();
        std::process::exit(doctor::run(&filtered));
    }
    let startup_args: Vec<String> = std::env::args().skip(1).collect();
    let app = tauri::Builder::default()
        // F-42: una sola instancia; abrir Arka otra vez muestra la ventana existente. Debe ser
        // el primer plugin.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            background::show_main(app);
        }))
        // F-42: posición y tamaño de la ventana principal (nunca su visibilidad: si se sale
        // con la ventana oculta en la bandeja, al relanzar debe verse).
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .with_filter(|label| label == background::MAIN_WINDOW)
                .build(),
        )
        // F-42.8: «Arrancar con el sistema»; el SO lanza Arka con `--autostart`.
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(background::AUTOSTART_ARG)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        // F-34: sin permisos para la ventana; lo invoca el adaptador `updater::TauriUpdater`.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(smoke::SmokeReport::default())
        .setup(move |app| {
            // ARKA_USER_DATA permite aislar los datos (tests, modo smoke).
            let data_dir = match std::env::var_os("ARKA_USER_DATA") {
                Some(dir) => PathBuf::from(dir),
                None => app.path().app_data_dir()?,
            };
            let bus = container::build(app.handle().clone(), &data_dir);
            app.manage(Arc::new(ipc::AppState::new(bus)));
            // F-42: bandeja del sistema (en Linux puede no haberla: se cae a «salir»).
            app.manage(background::BackgroundState::new(&data_dir));
            let tray = background::setup_tray(app.handle());
            background::set_tray_available(app.handle(), tray);
            #[cfg(target_os = "macos")]
            if let Err(e) = background::setup_app_menu(app.handle()) {
                eprintln!("[arka] menú de la app: {e}");
            }
            // F-42.8: la ventana nace oculta y se muestra salvo arranque con el sistema.
            background::show_on_startup(app.handle(), &startup_args);
            if let Some(dir) = std::env::var_os("ARKA_SMOKE_DIR") {
                smoke::spawn(app.handle().clone(), PathBuf::from(dir));
            }
            Ok(())
        })
        .on_window_event(background::on_window_event)
        // F-18: al recargar la ventana (F5 en Windows) nadie podría cerrar ya las terminales de la
        // página anterior; la interfaz reabre las suyas (F-42.5).
        .on_page_load(|webview, payload| {
            if terminal::page_load_orphans_terminals(webview.label(), payload.event())
                && let Some(state) = webview.try_state::<Arc<ipc::AppState>>()
            {
                state.terminals.close_all();
            }
        })
        .invoke_handler(tauri::generate_handler![
            background::app_background_info,
            background::app_quit,
            ipc::dispatch,
            ipc::dispatch_stream,
            ipc::cancel_stream,
            smoke::smoke_report,
            terminal::terminal_open,
            terminal::terminal_open_ssh,
            terminal::terminal_write,
            terminal::terminal_ack,
            terminal::terminal_resize,
            terminal::terminal_close
        ])
        .build(tauri::generate_context!())
        .expect("no se pudo construir Arka Git");
    app.run(|handle, event| match event {
        // F-42.3: una salida sin decidir confirma si hay trabajo en curso.
        tauri::RunEvent::ExitRequested { api, .. } => {
            if background::should_prevent_exit(handle) {
                api.prevent_exit();
            }
        }
        // F-42: el icono del Dock de macOS vuelve a mostrar la ventana oculta.
        #[cfg(target_os = "macos")]
        tauri::RunEvent::Reopen { .. } => background::show_main(handle),
        // F-18.5/F-18.6: ninguna terminal debe sobrevivir al cierre de la app (ocultar a la
        // bandeja no es cerrar: los PTY siguen vivos).
        tauri::RunEvent::Exit => {
            if let Some(state) = handle.try_state::<Arc<ipc::AppState>>() {
                state.close_all_terminals();
            }
        }
        _ => {}
    });
}
