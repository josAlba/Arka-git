//! F-37: visor de imágenes y binarios en el diff (detalle de commit, Cambios, stash y Comparar).
//!
//! Las imágenes se muestran con `<img src="data:…">` (también el SVG: nunca se inserta en el
//! DOM, así que sus scripts no se ejecutan). Los binarios desconocidos solo muestran metadatos.
//! Cada visor carga sus dos lados cuando entra en pantalla (perezoso).

use arka_contract::{BlobDto, BlobKindDto, BlobSideDto, ErrorDto, OpenBlob, VcBlob};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use crate::binary_diff::{
    PreviewFile, curtain_clip, data_url, meta_label, preview_files, size_delta,
};
use crate::format::format_size;
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

/// Lados de un diff para pedir cada versión de un archivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobSides {
    pub repo: String,
    pub old: BlobSideDto,
    pub new: BlobSideDto,
}

/// Previsualiza los binarios, imágenes y punteros LFS de un patch (uno o varios archivos).
#[component]
pub fn BinaryPreviews(
    #[prop(into)] patch: Signal<Option<String>>,
    #[prop(into)] sides: Signal<Option<BlobSides>>,
) -> impl IntoView {
    let files =
        Memo::new(move |_| patch.with(|p| p.as_deref().map(preview_files).unwrap_or_default()));
    move || {
        let Some(sides) = sides.get() else {
            return ().into_any();
        };
        files
            .get()
            .into_iter()
            .map(|file| view! { <BlobCompare file=file sides=sides.clone() /> })
            .collect_view()
            .into_any()
    }
}

/// Estado de carga de los dos lados.
#[derive(Clone, PartialEq)]
enum Load {
    Idle,
    Loading,
    Ready(Box<(Option<BlobDto>, Option<BlobDto>)>),
    Failed(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    SideBySide,
    Curtain,
}

/// Pide un lado; `None` si el archivo no existe en ese lado según el patch.
async fn fetch_side(
    repo: String,
    path: Option<String>,
    side: BlobSideDto,
) -> Result<Option<BlobDto>, ErrorDto> {
    match path {
        Some(path) => call(VcBlob { repo, path, side }).await.map(Some),
        None => Ok(None),
    }
}

fn open_blob(repo: String, path: String, side: BlobSideDto) {
    spawn(async move {
        if let Err(e) = call(OpenBlob { repo, path, side }).await {
            Store::get().report(&e, &t("blob_viewer.open_failed"));
        }
    });
}

/// Lado existente (`exists`) de un resultado.
fn present(blob: &Option<BlobDto>) -> Option<&BlobDto> {
    blob.as_ref().filter(|b| b.exists)
}

/// Visor de un archivo: antes/después de una imagen, metadatos de un binario o de un puntero LFS.
#[component]
pub fn BlobCompare(file: PreviewFile, sides: BlobSides) -> impl IntoView {
    let state = RwSignal::new(Load::Idle);
    let mode = RwSignal::new(Mode::SideBySide);
    let curtain = RwSignal::new(50u32);
    let root = NodeRef::<leptos::html::Section>::new();
    // Audit-P11: el observador y su callback viven lo que el visor (antes `forget()` filtraba
    // un closure por montaje), como en las tarjetas de proyectos (#338).
    type Watch = (
        web_sys::IntersectionObserver,
        Closure<dyn FnMut(js_sys::Array)>,
    );
    let observer = StoredValue::new_local(None::<Watch>);
    let file = StoredValue::new(file);
    let sides = StoredValue::new(sides);

    let load = move || {
        // `try_*`: el observador puede disparar justo cuando el visor se desmonta.
        if state.try_get_untracked() != Some(Load::Idle) {
            return;
        }
        state.try_set(Load::Loading);
        let f = file.get_value();
        let s = sides.get_value();
        spawn(async move {
            // Audit-P11: los dos lados se piden a la vez.
            let (old, new) = futures::join!(
                fetch_side(s.repo.clone(), f.old_path.clone(), s.old.clone()),
                fetch_side(s.repo.clone(), f.new_path.clone(), s.new.clone()),
            );
            let next = match (old, new) {
                (Ok(o), Ok(n)) => Load::Ready(Box::new((o, n))),
                (Err(e), _) | (_, Err(e)) => Load::Failed(e.message),
            };
            state.try_set(next);
        });
    };

    // Perezoso: solo se piden los lados cuando el visor entra en pantalla.
    Effect::new(move |_| {
        let Some(el) = root.get() else {
            return;
        };
        if observer.with_value(Option::is_some) {
            return;
        }
        let callback = Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
            let visible = entries
                .get(0)
                .dyn_into::<web_sys::IntersectionObserverEntry>()
                .ok()
                .is_some_and(|entry| entry.is_intersecting());
            if visible {
                load();
            }
        });
        let init = web_sys::IntersectionObserverInit::new();
        init.set_root_margin("200px");
        match web_sys::IntersectionObserver::new_with_options(
            callback.as_ref().unchecked_ref::<js_sys::Function>(),
            &init,
        ) {
            Ok(obs) => {
                obs.observe(&el);
                observer.set_value(Some((obs, callback)));
            }
            // WebView sin IntersectionObserver: se carga al momento.
            Err(_) => load(),
        }
    });
    on_cleanup(move || {
        if let Some((obs, _callback)) = observer.try_update_value(Option::take).flatten() {
            obs.disconnect();
        }
    });

    let path = file.with_value(|f| f.path().to_string());
    let body = move || match state.get() {
        Load::Idle | Load::Loading => view! {
            <div class="blob-loading" role="status">
                <span class="spinner"></span>
                {move || t("blob_viewer.loading")}
            </div>
        }
        .into_any(),
        Load::Failed(message) => view! {
            <div class="callout danger" role="alert">
                <div class="grow">
                    <strong>{move || t("blob_viewer.load_failed")}</strong>
                    <div class="muted">{message}</div>
                </div>
            </div>
        }
        .into_any(),
        Load::Ready(pair) => {
            let (old, new) = *pair;
            render_ready(old, new, file, sides, mode, curtain)
        }
    };

    view! {
        <section
            class="blob-viewer"
            node_ref=root
            aria-label=tf("blob_viewer.aria", &[("path", path.clone())])
        >
            <header class="blob-viewer-head">
                <Icon name="file" />
                <span class="blob-viewer-path grow" title=path.clone()>{path.clone()}</span>
                {move || {
                    let both_images = matches!(
                        state.get(),
                        Load::Ready(ref pair)
                            if present(&pair.0).is_some_and(|b| b.data.is_some())
                                && present(&pair.1).is_some_and(|b| b.data.is_some())
                    );
                    both_images
                        .then(|| {
                            view! {
                                <div class="blob-mode" role="group" aria-label=move || t("blob_viewer.mode")>
                                    <button
                                        type="button"
                                        class="btn sm"
                                        class:active=move || mode.get() == Mode::SideBySide
                                        aria-pressed=move || (mode.get() == Mode::SideBySide).to_string()
                                        on:click=move |_| mode.set(Mode::SideBySide)
                                    >
                                        {move || t("blob_viewer.side_by_side")}
                                    </button>
                                    <button
                                        type="button"
                                        class="btn sm"
                                        class:active=move || mode.get() == Mode::Curtain
                                        aria-pressed=move || (mode.get() == Mode::Curtain).to_string()
                                        on:click=move |_| mode.set(Mode::Curtain)
                                    >
                                        {move || t("blob_viewer.curtain")}
                                    </button>
                                </div>
                            }
                        })
                }}
            </header>
            {body}
        </section>
    }
}

fn render_ready(
    old: Option<BlobDto>,
    new: Option<BlobDto>,
    file: StoredValue<PreviewFile>,
    sides: StoredValue<BlobSides>,
    mode: RwSignal<Mode>,
    curtain: RwSignal<u32>,
) -> AnyView {
    let lfs = [&old, &new]
        .iter()
        .any(|b| present(b).is_some_and(|b| b.kind == BlobKindDto::LfsPointer));
    if lfs {
        return view! {
            <div class="blob-sides">
                {lfs_card(old, true)}
                {lfs_card(new, false)}
            </div>
            <p class="blob-note muted">{move || t("blob_viewer.lfs_note")}</p>
        }
        .into_any();
    }
    let is_image = |b: &Option<BlobDto>| present(b).is_none_or(|b| b.kind == BlobKindDto::Image);
    let any_present = present(&old).is_some() || present(&new).is_some();
    if any_present && is_image(&old) && is_image(&new) {
        let too_large = [&old, &new]
            .iter()
            .any(|b| present(b).is_some_and(|b| b.too_large));
        let warning = too_large.then(|| too_large_warning(file, sides, &old, &new));
        let both = present(&old).is_some_and(|b| b.data.is_some())
            && present(&new).is_some_and(|b| b.data.is_some());
        let old_v = old.clone();
        let new_v = new.clone();
        let images = move || {
            if both && mode.get() == Mode::Curtain {
                curtain_view(old_v.clone(), new_v.clone(), curtain)
            } else {
                view! {
                    <div class="blob-sides">
                        {image_panel(old_v.clone(), true, file, sides)}
                        {image_panel(new_v.clone(), false, file, sides)}
                    </div>
                }
                .into_any()
            }
        };
        return view! { {warning} {images} }.into_any();
    }
    binary_card(old, new, file, sides)
}

fn side_label(before: bool) -> String {
    if before {
        t("blob_viewer.before")
    } else {
        t("blob_viewer.after")
    }
}

/// Placeholder de un lado que no existe (añadido o borrado).
fn missing_panel(before: bool) -> AnyView {
    let text = if before {
        t("blob_viewer.missing_before")
    } else {
        t("blob_viewer.missing_after")
    };
    view! {
        <figure class="blob-side missing">
            <figcaption class="blob-side-label">{side_label(before)}</figcaption>
            <div class="blob-placeholder">
                <Icon name="file" />
                <span>{text}</span>
            </div>
        </figure>
    }
    .into_any()
}

fn image_panel(
    blob: Option<BlobDto>,
    before: bool,
    file: StoredValue<PreviewFile>,
    sides: StoredValue<BlobSides>,
) -> AnyView {
    let Some(blob) = blob.filter(|b| b.exists) else {
        return missing_panel(before);
    };
    let failed = RwSignal::new(false);
    let meta = meta_label(&blob);
    let hash = blob.short_hash.clone().unwrap_or_default();
    let alt = format!("{} ({})", blob.path, side_label(before));
    let url = data_url(&blob);
    let canvas = move || match (url.clone(), failed.get()) {
        (Some(src), false) => view! {
            <img
                class="blob-image"
                src=src
                alt=alt.clone()
                loading="lazy"
                decoding="async"
                on:error=move |_| failed.set(true)
            />
        }
        .into_any(),
        (Some(_), true) => view! {
            <div class="blob-placeholder">
                <Icon name="eye-off" />
                <span>{move || t("blob_viewer.unsupported")}</span>
                {open_button(file, sides, before)}
            </div>
        }
        .into_any(),
        (None, _) => view! {
            <div class="blob-placeholder">
                <Icon name="eye-off" />
                <span>{move || t("blob_viewer.not_loaded")}</span>
            </div>
        }
        .into_any(),
    };
    view! {
        <figure class="blob-side">
            <figcaption class="blob-side-label">{side_label(before)}</figcaption>
            <div class="blob-canvas">{canvas}</div>
            <div class="blob-meta">
                <span>{meta}</span>
                <code class="blob-hash">{hash}</code>
            </div>
        </figure>
    }
    .into_any()
}

fn curtain_view(old: Option<BlobDto>, new: Option<BlobDto>, curtain: RwSignal<u32>) -> AnyView {
    let (Some(old), Some(new)) = (old, new) else {
        return ().into_any();
    };
    let old_src = data_url(&old).unwrap_or_default();
    let new_src = data_url(&new).unwrap_or_default();
    let old_alt = format!("{} ({})", old.path, side_label(true));
    let new_alt = format!("{} ({})", new.path, side_label(false));
    view! {
        <div class="blob-curtain">
            <div class="blob-curtain-stage">
                <img class="blob-image" src=old_src alt=old_alt decoding="async" />
                <img
                    class="blob-image blob-curtain-after"
                    src=new_src
                    alt=new_alt
                    decoding="async"
                    style=move || curtain_clip(curtain.get())
                />
                <div
                    class="blob-curtain-line"
                    aria-hidden="true"
                    style=move || format!("left: {}%", curtain.get())
                ></div>
            </div>
            <div class="blob-curtain-legend">
                <span>{side_label(true)} " · " {meta_label(&old)}</span>
                <input
                    type="range"
                    min="0"
                    max="100"
                    class="blob-curtain-range"
                    aria-label=move || t("blob_viewer.curtain_position")
                    prop:value=move || curtain.get().to_string()
                    on:input=move |ev| {
                        if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                            curtain.set(v.min(100));
                        }
                    }
                />
                <span>{side_label(false)} " · " {meta_label(&new)}</span>
            </div>
        </div>
    }
    .into_any()
}

/// Botón «Abrir en el visor del sistema» para un lado (el nuevo si `before` es falso).
fn open_button(
    file: StoredValue<PreviewFile>,
    sides: StoredValue<BlobSides>,
    before: bool,
) -> impl IntoView {
    let label = side_label(before);
    view! {
        <button
            type="button"
            class="btn sm blob-open"
            aria-label=tf("blob_viewer.open_side_aria", &[("side", label)])
            on:click=move |_| {
                let f = file.get_value();
                let s = sides.get_value();
                let (path, side) = if before {
                    (f.old_path.clone(), s.old.clone())
                } else {
                    (f.new_path.clone(), s.new.clone())
                };
                if let Some(path) = path {
                    open_blob(s.repo.clone(), path, side);
                }
            }
        >
            <Icon name="external" />
            {move || t("blob_viewer.open")}
        </button>
    }
}

fn too_large_warning(
    file: StoredValue<PreviewFile>,
    sides: StoredValue<BlobSides>,
    old: &Option<BlobDto>,
    new: &Option<BlobDto>,
) -> AnyView {
    let limit = format_size(arka_contract::BLOB_PREVIEW_LIMIT);
    // Se abre el lado nuevo si existe; si no, el anterior.
    let before = present(new).is_none() && present(old).is_some();
    view! {
        <div class="callout warn blob-too-large" role="note">
            <Icon name="warn" />
            <span class="grow">{tf("blob_viewer.too_large", &[("limit", limit)])}</span>
            {open_button(file, sides, before)}
        </div>
    }
    .into_any()
}

fn binary_card(
    old: Option<BlobDto>,
    new: Option<BlobDto>,
    file: StoredValue<PreviewFile>,
    sides: StoredValue<BlobSides>,
) -> AnyView {
    let size = |b: &Option<BlobDto>| {
        present(b)
            .map(|b| format_size(b.size))
            .unwrap_or_else(|| "—".into())
    };
    let hash = |b: &Option<BlobDto>| {
        present(b)
            .and_then(|b| b.short_hash.clone())
            .unwrap_or_else(|| "—".into())
    };
    let delta = match (present(&old), present(&new)) {
        (Some(o), Some(n)) => Some(size_delta(o.size, n.size)),
        _ => None,
    };
    let mime = present(&new)
        .or(present(&old))
        .map(|b| b.mime.clone())
        .unwrap_or_default();
    let before = present(&new).is_none() && present(&old).is_some();
    let can_open = present(&new).or(present(&old)).is_some();
    view! {
        <div class="blob-binary">
            <table class="blob-binary-table">
                <thead>
                    <tr>
                        <th scope="col"></th>
                        <th scope="col">{side_label(true)}</th>
                        <th scope="col">{side_label(false)}</th>
                    </tr>
                </thead>
                <tbody>
                    <tr>
                        <th scope="row">{move || t("blob_viewer.size")}</th>
                        <td>{size(&old)}</td>
                        <td>
                            {size(&new)}
                            {delta.map(|d| view! { <span class="blob-delta muted">" (" {d} ")"</span> })}
                        </td>
                    </tr>
                    <tr>
                        <th scope="row">{move || t("blob_viewer.hash")}</th>
                        <td><code>{hash(&old)}</code></td>
                        <td><code>{hash(&new)}</code></td>
                    </tr>
                    <tr>
                        <th scope="row">{move || t("blob_viewer.mime")}</th>
                        <td colspan="2"><code>{mime}</code></td>
                    </tr>
                </tbody>
            </table>
            <div class="blob-note row">
                <Icon name="eye-off" />
                <span class="grow muted">{move || t("blob_viewer.binary_note")}</span>
                {can_open.then(|| open_button(file, sides, before))}
            </div>
        </div>
    }
    .into_any()
}

fn lfs_card(blob: Option<BlobDto>, before: bool) -> AnyView {
    let Some(blob) = blob.filter(|b| b.exists) else {
        return missing_panel(before);
    };
    let (oid, size) = match &blob.lfs {
        Some(p) => (p.oid.clone(), format_size(p.size)),
        None => (
            blob.short_hash.clone().unwrap_or_default(),
            format_size(blob.size),
        ),
    };
    view! {
        <figure class="blob-side blob-lfs">
            <figcaption class="blob-side-label">{side_label(before)}</figcaption>
            <dl class="blob-lfs-meta">
                <dt>{move || t("blob_viewer.lfs_oid")}</dt>
                <dd><code>{oid}</code></dd>
                <dt>{move || t("blob_viewer.size")}</dt>
                <dd>{size}</dd>
            </dl>
        </figure>
    }
    .into_any()
}
