//! Arka Git — punto de entrada de la aplicación de escritorio (Tauri 2).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init())
        // F-34: sin permisos para la ventana; lo invoca el adaptador `updater::TauriUpdater`.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(smoke::SmokeReport::default())
        .setup(|app| {
            // ARKA_USER_DATA permite aislar los datos (tests, modo smoke).
            let data_dir = match std::env::var_os("ARKA_USER_DATA") {
                Some(dir) => PathBuf::from(dir),
                None => app.path().app_data_dir()?,
            };
            let bus = container::build(app.handle().clone(), &data_dir);
            app.manage(Arc::new(ipc::AppState::new(bus)));
            if let Some(dir) = std::env::var_os("ARKA_SMOKE_DIR") {
                smoke::spawn(app.handle().clone(), PathBuf::from(dir));
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ipc::dispatch,
            ipc::dispatch_stream,
            ipc::cancel_stream,
            smoke::smoke_report,
            terminal::terminal_open,
            terminal::terminal_open_ssh,
            terminal::terminal_write,
            terminal::terminal_resize,
            terminal::terminal_close
        ])
        .build(tauri::generate_context!())
        .expect("no se pudo construir Arka Git");
    app.run(|handle, event| {
        // F-18.5/F-18.6: ninguna terminal debe sobrevivir al cierre de la app.
        if matches!(event, tauri::RunEvent::Exit)
            && let Some(state) = handle.try_state::<Arc<ipc::AppState>>()
        {
            state.close_all_terminals();
        }
    });
}
