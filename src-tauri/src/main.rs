//! Arka Git — punto de entrada de la aplicación de escritorio (Tauri 2).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod container;
mod ipc;
mod shell;
mod smoke;

use std::path::PathBuf;
use std::sync::Arc;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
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
            smoke::smoke_report
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar Arka Git");
}
