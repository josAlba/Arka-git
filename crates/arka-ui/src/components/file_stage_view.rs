//! #365: visor de un archivo en el área central del Historial (sustituye al modal de diff).
//!
//! Se pinta encima del grafo, que sigue montado debajo: al volver conserva su scroll y su selección.

use leptos::prelude::*;

use super::blob_viewer::BlobSides;
use super::commit_review_modal::ReviewButton;
use super::diff_view::DiffView;
use super::external_tool::ExternalToolButton;
use crate::binary_diff::commit_sides;
use crate::file_stage::{DiffMode, StageKey, adjacent_file, stage_key};
use crate::i18n::t;
use crate::icons::Icon;

#[component]
pub fn FileStage(
    repo: String,
    /// Commit cuyo archivo se muestra.
    #[prop(into)]
    hash: Signal<String>,
    /// Padre elegido en un merge (`None` = primer padre).
    parent: RwSignal<Option<String>>,
    /// Archivo abierto; `None` cierra el visor.
    file: RwSignal<Option<String>>,
    /// Diff del archivo, lo carga el detalle del commit.
    diff: RwSignal<Option<String>>,
    /// Archivos del commit, en el orden en que se recorren con `[` y `]`.
    #[prop(into)]
    files: Signal<Vec<String>>,
    /// F-11 (#372): abre el historial central del archivo.
    #[prop(into)]
    on_history: Callback<String>,
    mode: RwSignal<DiffMode>,
    /// Modal de revisión a pantalla completa, abierto encima del visor.
    review: RwSignal<bool>,
) -> impl IntoView {
    let repo = StoredValue::new(repo);
    let stage_ref = NodeRef::<leptos::html::Section>::new();
    // Foco al abrir y al cerrar la revisión: las teclas del visor funcionan sin hacer clic.
    Effect::new(move |_| {
        if !review.get()
            && file.with(Option::is_some)
            && let Some(el) = stage_ref.get()
        {
            let _ = el.focus();
        }
    });
    let step = move |delta: isize| step_file(file, files, delta);
    let close = move || file.set(None);
    let on_keydown = move |e: web_sys::KeyboardEvent| {
        if e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        match stage_key(&e.key()) {
            Some(StageKey::Close) => close(),
            Some(StageKey::Previous) => step(-1),
            Some(StageKey::Next) => step(1),
            Some(StageKey::ToggleMode) => mode.update(|m| *m = m.toggled()),
            None => return,
        }
        e.prevent_default();
        e.stop_propagation();
    };
    move || {
        let path = file.get()?;
        let tool_path = path.clone();
        let history_path = path.clone();
        Some(view! {
            <section
                class="file-stage"
                node_ref=stage_ref
                tabindex="-1"
                aria-label=path.clone()
                on:keydown=on_keydown
            >
                <header class="file-stage-head">
                    <button
                        class="btn ghost sm file-stage-back"
                        type="button"
                        title=move || format!("{} (Esc)", t("file_stage.back"))
                        on:click=move |_| close()
                    >
                        <Icon name="chevron-left" />
                        {move || t("file_stage.back")}
                    </button>
                    <FilePath path=path.clone() />
                    <span class="grow"></span>
                    <FileStageControls file=file files=files mode=mode />
                    <button
                        class="btn ghost sm file-stage-history"
                        type="button"
                        title=move || t("changes.file_history_hint")
                        aria-label=move || t("file_history.title")
                        on:click=move |_| on_history.run(history_path.clone())
                    >
                        <Icon name="history" />
                        <span class="file-stage-history-label">
                            {move || t("file_history.title")}
                        </span>
                    </button>
                    <ReviewButton on_open=move |()| review.set(true) />
                    <ExternalToolButton
                        repo=repo.get_value()
                        path=tool_path
                        commit=Some(hash.get_untracked())
                        parent=parent.get_untracked()
                    />
                </header>
                <div class="file-stage-body">
                    <DiffView
                        diff=diff
                        loading=Signal::derive(move || diff.with(Option::is_none))
                        repo=repo.get_value()
                        mode=mode
                        blobs=Signal::derive(move || {
                            let (old, new) = commit_sides(&hash.get(), parent.get().as_deref());
                            Some(BlobSides { repo: repo.get_value(), old, new })
                        })
                    />
                </div>
            </section>
        })
    }
}

/// Abre el archivo vecino (`delta` = ±1); en los extremos no hace nada.
pub fn step_file(file: RwSignal<Option<String>>, files: Signal<Vec<String>>, delta: isize) {
    let next = file.with_untracked(|current| {
        current
            .as_deref()
            .and_then(|c| files.with_untracked(|all| adjacent_file(all, c, delta)))
    });
    if next.is_some() {
        file.set(next);
    }
}

/// Ruta del archivo con la carpeta atenuada.
#[component]
pub fn FilePath(path: String) -> impl IntoView {
    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name.to_string()),
        None => (String::new(), path.clone()),
    };
    view! {
        <span class="file-stage-path ellipsis mono" title=path>
            <span class="file-stage-dir">{dir}</span>
            <strong>{name}</strong>
        </span>
    }
}

/// Posición «n / total», Unificado/Dividido y archivo anterior/siguiente.
#[component]
pub fn FileStageControls(
    file: RwSignal<Option<String>>,
    #[prop(into)] files: Signal<Vec<String>>,
    mode: RwSignal<DiffMode>,
) -> impl IntoView {
    let step = move |delta: isize| step_file(file, files, delta);
    let neighbour = move |delta: isize| {
        file.with(|current| {
            current
                .as_deref()
                .is_some_and(|c| files.with(|all| adjacent_file(all, c, delta).is_some()))
        })
    };
    let position = move || {
        file.with(|current| {
            let current = current.as_deref()?;
            files.with(|all| {
                let at = all.iter().position(|f| f == current)?;
                Some(format!("{} / {}", at + 1, all.len()))
            })
        })
    };
    view! {
        <span class="muted file-stage-pos">{position}</span>
        <div class="segmented" role="radiogroup" aria-label=move || t("file_stage.mode")>
            <button
                type="button"
                class="segmented-option"
                role="radio"
                aria-checked=move || (mode.get() == DiffMode::Unified).to_string()
                on:click=move |_| mode.set(DiffMode::Unified)
            >
                {move || t("file_stage.unified")}
            </button>
            <button
                type="button"
                class="segmented-option"
                role="radio"
                aria-checked=move || (mode.get() == DiffMode::Split).to_string()
                title="S"
                on:click=move |_| mode.set(DiffMode::Split)
            >
                {move || t("file_stage.split")}
            </button>
        </div>
        <button
            class="btn ghost sm icon-only"
            type="button"
            title=move || format!("{} ([)", t("file_stage.previous"))
            aria-label=move || t("file_stage.previous")
            disabled=move || !neighbour(-1)
            on:click=move |_| step(-1)
        >
            <Icon name="arrow-up" />
        </button>
        <button
            class="btn ghost sm icon-only"
            type="button"
            title=move || format!("{} (])", t("file_stage.next"))
            aria-label=move || t("file_stage.next")
            disabled=move || !neighbour(1)
            on:click=move |_| step(1)
        >
            <Icon name="arrow-down" />
        </button>
    }
}
