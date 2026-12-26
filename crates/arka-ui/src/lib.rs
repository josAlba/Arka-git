//! Interfaz de Arka Git en Leptos (CSR, WASM).
//!
//! `diff` y `format` son lógica pura (se prueban en nativo con `cargo test -p arka-ui`);
//! el resto necesita el navegador y solo se compila para `wasm32`.

pub mod action_tone;
pub mod active_worktree;
pub mod add_repo_flow;
pub mod ai_setup;
pub mod archive_notes;
pub mod assistant_conversations;
pub mod assistant_findings;
pub mod assistant_state;
pub mod autofetch;
pub mod binary_diff;
pub mod bisect;
pub mod branch_checkout;
pub mod branch_drop;
pub mod branch_pair;
pub mod branch_reveal;
pub mod branch_row;
pub mod branch_selection;
pub mod branch_tree;
pub mod branch_worktree;
pub mod change_bar;
pub mod chat;
pub mod commands;
pub mod commit_form;
pub mod commit_review;
pub mod compare;
pub mod conflict_wizard;
pub mod dashboard;
pub mod dependencies;
pub mod dialog_kind;
pub mod diff;
pub mod engram_view;
pub mod entity_status;
pub mod fetch_all;
pub mod fetch_changes;
pub mod file_history_timeline;
pub mod file_list;
pub mod file_stage;
pub mod file_tree;
pub mod force_push_view;
pub mod forges;
pub mod format;
pub mod git_config;
pub mod git_errors;
pub mod graph_camera;
pub mod graph_focus;
pub mod graph_geometry;
pub mod graph_interaction;
pub mod graph_scale;
pub mod graph_selection;
pub mod graph_stashes;
pub mod gravatar;
pub mod health_dashboard;
pub mod history_filters;
pub mod history_layout;
pub mod i18n;
pub mod icon_set;
pub mod improvements;
pub mod load_gate;
pub mod markdown;
pub mod memory_graph;
pub mod metro_map;
pub mod modal_stack;
pub mod palette_query;
pub mod panels;
pub mod patches;
pub mod project_cards;
pub mod reflog_view;
pub mod remote_helpers;
pub mod repo_bars;
pub mod repo_view;
pub mod reset_view;
pub mod review;
pub mod session_state;
pub mod settings_layout;
pub mod shortcuts;
pub mod shown_file;
pub mod sidebar_search;
pub mod sparse_view;
pub mod ssh;
pub mod ssh_keys;
pub mod stash_leftovers;
pub mod stash_target;
pub mod sync_rules;
pub mod syntax;
pub mod tab_status;
pub mod tab_strip;
pub mod tag_row;
pub mod terminal_rules;
pub mod third_party_view;
pub mod updates;
pub mod wip_sections;
pub mod worktree_cleanup;
pub mod worktree_labels;
pub mod worktree_removal;

#[cfg(target_arch = "wasm32")]
mod a11y;
#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod appearance;
#[cfg(target_arch = "wasm32")]
mod components;
#[cfg(target_arch = "wasm32")]
mod icons;
#[cfg(target_arch = "wasm32")]
mod ipc;
#[cfg(target_arch = "wasm32")]
mod notify;
#[cfg(target_arch = "wasm32")]
mod push_commit;
#[cfg(target_arch = "wasm32")]
mod screens;
#[cfg(target_arch = "wasm32")]
mod store;
#[cfg(target_arch = "wasm32")]
mod terminal;
#[cfg(target_arch = "wasm32")]
mod util;

/// Punto de entrada: monta la aplicación en `<body>`.
#[cfg(target_arch = "wasm32")]
pub fn start() {
    console_error_panic_hook::set_once();
    appearance::install();
    // Ventana del asistente: la misma app, montando solo el chat del repositorio.
    let search = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default();
    match arka_contract::assistant_repo_from_query(&search) {
        Some(repo) => leptos::mount::mount_to_body(move || {
            leptos::view! { <app::DetachedAssistant repo=repo /> }
        }),
        None => leptos::mount::mount_to_body(app::App),
    }
}
