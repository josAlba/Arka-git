//! F-32.5: ayudante `SSH_ASKPASS` independiente. La app usa su propio binario
//! (`src-tauri/src/main.rs`); este existe para los tests de integración con OpenSSH real.

fn main() {
    std::process::exit(arka_infra::askpass::run_if_requested().unwrap_or(1));
}
