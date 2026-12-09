//! F-40.1: opciones de clonado parcial y sparse checkout del wizard de clonar (bloque propio).

use arka_contract::PartialCloneFilterDto;
use leptos::prelude::*;

use crate::a11y::unique_id;
use crate::i18n::t;
use crate::sparse_view::{clone_args, parse_folder_list};

/// Estado de las opciones (señales que el wizard comparte con este bloque).
#[derive(Clone, Copy)]
pub struct CloneSparseState {
    pub filter: RwSignal<Option<PartialCloneFilterDto>>,
    pub sparse: RwSignal<bool>,
    pub folders: RwSignal<String>,
}

impl Default for CloneSparseState {
    fn default() -> Self {
        Self {
            filter: RwSignal::new(None),
            sparse: RwSignal::new(false),
            folders: RwSignal::new(String::new()),
        }
    }
}

impl CloneSparseState {
    /// Carpetas para `CloneRepository::sparse` (`None` = sin sparse).
    pub fn sparse_paths(&self) -> Option<Vec<String>> {
        self.sparse
            .get_untracked()
            .then(|| parse_folder_list(&self.folders.get_untracked()))
    }

    /// Argumentos y comando posterior para la vista previa del comando.
    pub fn command_suffix(&self) -> (String, String) {
        let sparse = self.sparse.get();
        let extra = if sparse {
            let dirs = parse_folder_list(&self.folders.get());
            if dirs.is_empty() {
                String::new()
            } else {
                format!(" && git sparse-checkout set --cone -- {}", dirs.join(" "))
            }
        } else {
            String::new()
        };
        (clone_args(self.filter.get(), sparse), extra)
    }
}

fn filter_label(filter: Option<PartialCloneFilterDto>) -> String {
    match filter {
        None => t("clone.partial_none"),
        Some(PartialCloneFilterDto::BlobNone) => t("clone.partial_blob_none"),
        Some(PartialCloneFilterDto::TreeZero) => t("clone.partial_tree_zero"),
    }
}

/// Resumen del modo elegido (paso de destino, antes de clonar).
#[component]
pub fn CloneModeSummary(state: CloneSparseState) -> impl IntoView {
    let sparse = move || {
        if !state.sparse.get() {
            return t("clone.sparse_off");
        }
        let dirs = parse_folder_list(&state.folders.get());
        if dirs.is_empty() {
            t("clone.sparse_root_only")
        } else {
            dirs.join(", ")
        }
    };
    view! {
        <dl class="clone-mode-summary" aria-label=move || t("clone.mode_summary")>
            <dt>{move || t("clone.partial_title")}</dt>
            <dd>{move || filter_label(state.filter.get())}</dd>
            <dt>{move || t("clone.sparse_title")}</dt>
            <dd class="mono">{sparse}</dd>
        </dl>
    }
}

/// Opciones avanzadas: filtro parcial (radio) y sparse checkout con su lista de carpetas.
#[component]
pub fn CloneSparseOptions(state: CloneSparseState) -> impl IntoView {
    let folders_id = unique_id("clone-sparse-folders");
    let help_id = unique_id("clone-sparse-help");
    let option = move |value: Option<PartialCloneFilterDto>| {
        view! {
            <label class="clone-partial-option">
                <input
                    type="radio"
                    name="clone-partial"
                    prop:checked=move || state.filter.get() == value
                    on:change=move |_| state.filter.set(value)
                />
                " " {move || filter_label(value)}
            </label>
        }
    };
    view! {
        <fieldset class="clone-partial">
            <legend>{move || t("clone.partial_title")}</legend>
            {option(None)}
            {option(Some(PartialCloneFilterDto::BlobNone))}
            {option(Some(PartialCloneFilterDto::TreeZero))}
        </fieldset>
        <label class="toggle">
            <input
                type="checkbox"
                class="clone-sparse-toggle"
                prop:checked=move || state.sparse.get()
                on:change=move |e| state.sparse.set(event_target_checked(&e))
            />
            " " {move || t("clone.sparse_toggle")}
        </label>
        <Show when=move || state.sparse.get()>
            <label class="field clone-sparse-folders" for=folders_id.clone()>
                <span>{move || t("clone.sparse_folders")}</span>
            </label>
            <textarea
                id=folders_id.clone()
                class="input mono clone-sparse-input"
                rows="3"
                aria-describedby=help_id.clone()
                placeholder="apps/web\nlibs"
                prop:value=move || state.folders.get()
                on:input=move |e| state.folders.set(event_target_value(&e))
            ></textarea>
            <p class="muted clone-sparse-help" id=help_id.clone()>{move || t("clone.sparse_help")}</p>
        </Show>
    }
}
