//! F-03 / F-04: modal de revisión a pantalla completa.
//!
//! - [`CommitReviewModal`] se abre desde el visor del Historial: diff grande a la izquierda y, a la
//!   derecha, los archivos del commit. La vista «Cambios pendientes» es [`ChangesView`] tal cual.
//! - La vista Cambios se amplía en el sitio (no se vuelve a montar, así no se pierde el mensaje a
//!   medio escribir) y comparte botón, cabecera y teclado con este modal.
//!
//! Las reglas (teclas, archivos vistos, qué pendiente se muestra) viven en [`crate::commit_review`].

use std::collections::HashSet;

use arka_contract::{CommitDetailDto, StatusDto};
use leptos::ev;
use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use super::blob_viewer::BlobSides;
use super::changed_files::{FilesPanel, FilesToolbar};
use super::diff_view::DiffView;
use super::external_tool::ExternalToolButton;
use super::file_stage_view::{FilePath, FileStageControls, step_file};
use super::ui::Avatar;
use crate::a11y;
use crate::binary_diff::commit_sides;
use crate::commit_review::{
    ReviewKey, ReviewTab, next_unviewed, pending_count, review_key, viewed_count,
};
use crate::file_stage::DiffMode;
use crate::file_tree::commit_tree_files;
use crate::i18n::{t, tf, tp};
use crate::icons::Icon;
use crate::screens::changes_view::ChangesView;
use crate::util::{copy_to_clipboard, format_date};

/// Archivos vistos: (hash del commit, ruta). Dura lo que el Historial abierto.
pub type ViewedFiles = HashSet<(String, String)>;

/// Botón de pantalla completa, a la izquierda de «Abrir en herramienta externa».
#[component]
pub fn ReviewButton(#[prop(into)] on_open: Callback<()>) -> impl IntoView {
    view! {
        <button
            class="btn ghost sm icon-only commit-review-open"
            type="button"
            aria-haspopup="dialog"
            aria-label=move || t("commit_review.open")
            title=move || t("commit_review.open")
            on:click=move |_| on_open.run(())
        >
            <Icon name="fullscreen" />
        </button>
    }
}

/// Cabecera del modal: título, controles propios (`children`) y cerrar.
#[component]
pub fn ReviewHead(
    #[prop(into)] title: Signal<String>,
    id: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <header class="commit-review-head">
            <span class="icon" aria-hidden="true"><Icon name="eye" /></span>
            <h2 id=id>{move || title.get()}</h2>
            {children.map(|c| c())}
            <span class="grow"></span>
            <button
                class="btn ghost sm icon-only commit-review-close"
                type="button"
                aria-label=move || t("common.close")
                title=move || format!("{} (Esc)", t("common.close"))
                on:click=move |_| on_close.run(())
            >
                <Icon name="close" />
            </button>
        </header>
    }
}

/// Hay otro modal por encima de `container` (confirmación, wizard, paleta): manda su teclado.
fn covered_by_other_modal(container: &web_sys::Element) -> bool {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return false;
    };
    let Ok(modals) = document.query_selector_all("[aria-modal='true']") else {
        return false;
    };
    (0..modals.length())
        .filter_map(|i| modals.item(i))
        .any(|node| !container.is_same_node(Some(&node)))
}

/// Teclado y foco del modal mientras `active`: foco inicial, `Tab` atrapado y atajos.
pub fn use_review_keys(
    container: NodeRef<Div>,
    active: Signal<bool>,
    tab: Signal<ReviewTab>,
    on_key: Callback<ReviewKey>,
) {
    let element = move || {
        container
            .try_get_untracked()
            .flatten()
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
    };
    Effect::new(move |_| {
        if active.get()
            && let Some(el) = container.get()
        {
            let _ = el.focus();
        }
    });
    let handle = window_event_listener(ev::keydown, move |e| {
        if !active.try_get_untracked().unwrap_or(false) || e.default_prevented() {
            return;
        }
        let Some(root) = element() else { return };
        if covered_by_other_modal(&root) {
            return;
        }
        let in_field = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|el| {
                el.closest("input, textarea, select, [contenteditable]")
                    .ok()
                    .flatten()
            })
            .is_some();
        let modifier = e.ctrl_key() || e.meta_key() || e.alt_key();
        match review_key(&e.key(), tab.get_untracked(), in_field, modifier) {
            Some(ReviewKey::LeaveField) => {
                let _ = root.focus();
            }
            Some(action) => on_key.run(action),
            None => {
                a11y::trap_tab(&e, &root);
                return;
            }
        }
        e.prevent_default();
    });
    on_cleanup(move || handle.remove());
}

#[component]
pub fn CommitReviewModal(
    repo: String,
    /// Ruta base de la pestaña (la usa la vista de cambios pendientes).
    request_repo: String,
    #[prop(into)] hash: Signal<String>,
    parent: RwSignal<Option<String>>,
    #[prop(into)] detail: Signal<Option<CommitDetailDto>>,
    /// Archivo abierto; es el mismo que el del visor, que sigue debajo.
    file: RwSignal<Option<String>>,
    #[prop(into)] diff: Signal<Option<String>>,
    /// Rutas del commit en el orden de `[` y `]`.
    #[prop(into)]
    files: Signal<Vec<String>>,
    mode: RwSignal<DiffMode>,
    viewed: RwSignal<ViewedFiles>,
    #[prop(into)] status: Signal<Option<StatusDto>>,
    #[prop(into)] on_changed: Callback<()>,
    #[prop(into)] on_history: Callback<String>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let repo = StoredValue::new(repo);
    let request_repo = StoredValue::new(request_repo);
    let tab = RwSignal::new(ReviewTab::Commit);
    let modal_ref = NodeRef::<Div>::new();
    let title_id = a11y::unique_id("commit-review-title");
    let seen = Memo::new(move |_| {
        let hash = hash.get();
        viewed.with(|all| {
            all.iter()
                .filter(|(h, _)| *h == hash)
                .map(|(_, path)| path.clone())
                .collect::<HashSet<_>>()
        })
    });
    let is_seen = move || {
        file.with(|f| {
            f.as_ref()
                .is_some_and(|f| seen.with(|seen| seen.contains(f)))
        })
    };
    let toggle_viewed = move || {
        let Some(path) = file.get_untracked() else {
            return;
        };
        let key = (hash.get_untracked(), path.clone());
        if viewed.with_untracked(|v| v.contains(&key)) {
            viewed.update(|v| {
                v.remove(&key);
            });
            return;
        }
        viewed.update(|v| {
            v.insert(key);
        });
        let next = seen
            .with_untracked(|seen| files.with_untracked(|files| next_unviewed(files, &path, seen)));
        if next.is_some() {
            file.set(next);
        }
    };
    use_review_keys(
        modal_ref,
        Signal::derive(|| true),
        tab.into(),
        Callback::new(move |key| match key {
            ReviewKey::Close => on_close.run(()),
            ReviewKey::LeaveField => {}
            ReviewKey::Previous => step_file(file, files, -1),
            ReviewKey::Next => step_file(file, files, 1),
            ReviewKey::ToggleMode => mode.update(|m| *m = m.toggled()),
            ReviewKey::ToggleViewed => toggle_viewed(),
        }),
    );
    let history = Callback::new(move |path: String| {
        on_close.run(());
        on_history.run(path);
    });
    let pending = move || status.with(|s| s.as_ref().map_or(0, pending_count));
    let progress = move || {
        files.with(|files| {
            tf(
                "commit_review.progress",
                &[
                    ("n", seen.with(|s| viewed_count(files, s)).to_string()),
                    ("total", files.len().to_string()),
                ],
            )
        })
    };
    let filter = RwSignal::new(String::new());
    let collapsed = RwSignal::new(HashSet::<String>::new());
    let tree = Memo::new(move |_| {
        detail.with(|d| {
            d.as_ref()
                .map(|d| commit_tree_files(&d.files))
                .unwrap_or_default()
        })
    });
    let tab_button =
        move |value: ReviewTab, label: Signal<String>, count: Option<Signal<usize>>| {
            view! {
                <button
                    type="button"
                    class="segmented-option"
                    role="radio"
                    aria-checked=move || (tab.get() == value).to_string()
                    on:click=move |_| tab.set(value)
                >
                    {move || label.get()}
                    {count.map(|n| view! { <span class="badge">{move || n.get()}</span> })}
                </button>
            }
        };
    let commit_label = Signal::derive(move || {
        let short = hash.with(|h| h.chars().take(7).collect::<String>());
        tf("commit_review.tab_commit", &[("hash", short)])
    });

    view! {
        <div
            class="commit-review-overlay"
            on:mousedown=move |e| {
                if e.target().is_some() && e.target() == e.current_target() {
                    on_close.run(());
                }
            }
        >
            <div
                class="commit-review-modal"
                role="dialog"
                aria-modal="true"
                aria-labelledby=title_id.clone()
                tabindex="-1"
                node_ref=modal_ref
            >
                <ReviewHead title=Signal::derive(|| t("commit_review.title")) id=title_id.clone() on_close=on_close>
                    <div
                        class="segmented commit-review-tabs"
                        role="radiogroup"
                        aria-label=move || t("commit_review.tabs")
                    >
                        {tab_button(ReviewTab::Commit, commit_label, None)}
                        {tab_button(
                            ReviewTab::Pending,
                            Signal::derive(|| t("commit_review.tab_pending")),
                            Some(Signal::derive(pending)),
                        )}
                    </div>
                </ReviewHead>
                // `hidden` y no desmontar: al volver se conservan scroll, filtro y carpetas.
                <div class="commit-review-body" hidden=move || tab.get() != ReviewTab::Commit>
                    <div class="commit-review-main">
                        <div class="commit-review-tools">
                            {move || file.get().map(|path| view! { <FilePath path=path /> })}
                            <span class="grow"></span>
                            <FileStageControls file=file files=files mode=mode />
                            <button
                                class="btn ghost sm commit-review-viewed"
                                type="button"
                                aria-pressed=move || is_seen().to_string()
                                title=move || format!("{} (V)", t("commit_review.mark_viewed"))
                                on:click=move |_| toggle_viewed()
                            >
                                <Icon name="check" />
                                {move || t("commit_review.mark_viewed")}
                            </button>
                            {move || {
                                file.get()
                                    .map(|path| {
                                        let history_path = path.clone();
                                        view! {
                                            <button
                                                class="btn ghost sm icon-only"
                                                type="button"
                                                title=move || t("changes.file_history_hint")
                                                aria-label=move || t("file_history.title")
                                                on:click=move |_| history.run(history_path.clone())
                                            >
                                                <Icon name="history" />
                                            </button>
                                            <ExternalToolButton
                                                repo=repo.get_value()
                                                path=path
                                                commit=Some(hash.get_untracked())
                                                parent=parent.get_untracked()
                                            />
                                        }
                                    })
                            }}
                        </div>
                        <div class="commit-review-diff">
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
                    </div>
                    <aside class="commit-review-side" aria-label=move || t("commit_review.side")>
                        {move || detail.get().map(|d| view! { <CommitSummary detail=d /> })}
                        <div class="commit-review-progress" role="status">{progress}</div>
                        <FilesToolbar files=tree filter=filter collapsed=collapsed />
                        <FilesPanel
                            files=tree
                            filter=filter
                            collapsed=collapsed
                            selected=file
                            on_open=Callback::new(move |path: String| file.set(Some(path)))
                            viewed=seen
                            id="commit-review-files"
                        />
                    </aside>
                </div>
                <Show when=move || tab.get() == ReviewTab::Pending>
                    <ChangesView
                        repo=repo.get_value()
                        request_repo=request_repo.get_value()
                        status=status
                        on_changed=on_changed
                        on_leave=on_close
                    />
                </Show>
            </div>
        </div>
    }
}

/// Mensaje, autor y totales del commit.
#[component]
fn CommitSummary(detail: CommitDetailDto) -> impl IntoView {
    let adds: u32 = detail.files.iter().map(|f| f.additions).sum();
    let dels: u32 = detail.files.iter().map(|f| f.deletions).sum();
    let short = detail.hash.chars().take(10).collect::<String>();
    let full = detail.hash.clone();
    let count = detail.files.len();
    view! {
        <section class="commit-review-summary">
            <strong class="commit-review-subject">{detail.summary}</strong>
            {(!detail.body.is_empty()).then(|| view! { <pre tabindex="0">{detail.body}</pre> })}
            <div class="row">
                <Avatar name=detail.author_name.clone() email=detail.author_email size=28 />
                <div class="grow">
                    <strong>{detail.author_name}</strong>
                    <div class="muted text-sm">{format_date(&detail.author_date)}</div>
                </div>
                <button
                    class="btn sm mono"
                    type="button"
                    title=move || t("graph.copy_hash")
                    on:click=move |_| copy_to_clipboard(&full)
                >
                    {short}
                </button>
            </div>
            <div class="row">
                <strong class="grow">
                    {move || tp("graph.files_count_one", "graph.files_count_many", count)}
                </strong>
                <span class="commit-stat commit-stat-added">"+" {adds}</span>
                <span class="commit-stat commit-stat-removed">"−" {dels}</span>
            </div>
        </section>
    }
}
