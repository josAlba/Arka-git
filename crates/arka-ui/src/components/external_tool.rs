//! F-39.6: botón «Abrir en herramienta externa» para el diff de un archivo o un conflicto.
//!
//! Lanza `git difftool` / `git mergetool` como proceso aparte; si no hay herramienta configurada
//! o no está instalada, muestra un aviso que lleva a Ajustes → Configuración de git.

use arka_contract::{OpenDiffTool, OpenMergeTool};
use leptos::prelude::*;

use crate::git_config::{ToolIssue, tool_issue};
use crate::i18n::t;
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::{Store, ToastKind};
use crate::util::spawn;

#[component]
pub fn ExternalToolButton(
    #[prop(into)] repo: String,
    #[prop(into)] path: String,
    /// Diff de los cambios preparados (`--cached`).
    #[prop(optional)]
    staged: bool,
    /// Archivo en conflicto: abre `git mergetool`.
    #[prop(optional)]
    conflict: bool,
    /// Diff de un commit (contra `parent` o su primer padre).
    #[prop(default = None)]
    commit: Option<String>,
    #[prop(default = None)] parent: Option<String>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let open = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let (repo, path, commit, parent) =
            (repo.clone(), path.clone(), commit.clone(), parent.clone());
        spawn(async move {
            let result = if conflict {
                call(OpenMergeTool {
                    repo,
                    path: path.clone(),
                })
                .await
            } else {
                call(OpenDiffTool {
                    repo,
                    path: path.clone(),
                    staged,
                    commit,
                    parent,
                })
                .await
            };
            match result {
                Ok(()) => store.success(t("git_config.tool_opened"), Some(path)),
                Err(e) => match tool_issue(&e.code) {
                    Some(issue) => {
                        let reason = match issue {
                            ToolIssue::NotConfigured => t("git_config.tool_not_configured"),
                            ToolIssue::NotFound => t("git_config.tool_not_found"),
                        };
                        store.toast(
                            ToastKind::Error,
                            t("git_config.tool_unavailable"),
                            Some(format!("{reason} {}", t("git_config.tool_fallback_hint"))),
                        );
                    }
                    None => store.report(&e, &t("git_config.tool_failed")),
                },
            }
            busy.try_set(false);
        });
    };
    let label = move || {
        if conflict {
            t("git_config.open_merge_tool")
        } else {
            t("git_config.open_diff_tool")
        }
    };
    view! {
        <button
            class="btn ghost sm external-tool-open"
            aria-label=label
            title=label
            disabled=move || busy.get()
            on:click=open
        >
            <span class="icon"><Icon name="external" /></span>
            <span class="external-tool-label">{label}</span>
        </button>
    }
}
