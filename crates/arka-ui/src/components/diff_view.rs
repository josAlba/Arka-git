use leptos::prelude::*;

use super::blob_viewer::{BinaryPreviews, BlobSides};
use super::ui::Empty;
use crate::binary_diff::preview_files;
use crate::diff::{DiffKind, DiffLine, SplitRow, parse_unified_diff, render_cut, split_rows};
use crate::file_stage::DiffMode;
use crate::format::{LfsPointer, format_size, lfs_pointer_fallback, submodule_pointer_change};
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::store::{RepoView, Store};

/// Visor de diff con numeración vieja/nueva. `diff = None` ⇒ nada seleccionado.
#[component]
pub fn DiffView(
    #[prop(into)] diff: Signal<Option<String>>,
    #[prop(optional, into)] loading: Signal<bool>,
    /// F-26.7: con el repositorio, un cambio de puntero de submódulo enlaza a su pestaña.
    #[prop(optional)]
    repo: Option<String>,
    /// F-37: lados del diff; con ellos, las imágenes y binarios se previsualizan.
    #[prop(optional, into)]
    blobs: Signal<Option<BlobSides>>,
    /// #365: unificado (por defecto) o dividido.
    #[prop(optional, into)]
    mode: Signal<DiffMode>,
) -> impl IntoView {
    let lines = Memo::new(move |_| diff.with(|d| parse_unified_diff(d.as_deref().unwrap_or(""))));
    // Audit-P2: la vista dividida se calcula una vez por diff, no en cada render.
    let split = Memo::new(move |_| {
        if mode.get() == DiffMode::Split {
            lines.with(|l| split_rows(l))
        } else {
            Vec::new()
        }
    });
    // Audit-P2: un diff enorme se pinta hasta `DIFF_RENDER_LIMIT` filas salvo que se pida todo.
    let show_all = RwSignal::new(false);
    Effect::new(move |_| {
        diff.track();
        show_all.set(false);
    });
    let show_all_button = move |hidden: usize| {
        (hidden > 0).then(|| {
            view! {
                <button
                    class="btn sm diff-show-all"
                    type="button"
                    on:click=move |_| show_all.set(true)
                >
                    {tf("diff_view.show_all", &[("n", hidden.to_string())])}
                </button>
            }
        })
    };
    let repo = StoredValue::new(repo);
    let pointer = move || {
        repo.get_value()?;
        diff.with(|d| d.as_deref().and_then(submodule_pointer_change))
    };
    let banner = move || {
        pointer().map(|(old, new)| {
            let short = |h: Option<String>| {
                h.map(|h| h.chars().take(7).collect::<String>())
                    .unwrap_or_else(|| "—".into())
            };
            let text = tf(
                "submodules.pointer_change",
                &[("from", short(old)), ("to", short(new))],
            );
            view! {
                <div class="callout info submodule-pointer" role="note">
                    <Icon name="package" />
                    <span class="grow">{text}</span>
                    <button
                        class="btn sm submodule-pointer-link"
                        type="button"
                        on:click=move |_| {
                            if let Some(r) = repo.get_value() {
                                Store::get().set_view(&r, RepoView::Submodules);
                            }
                        }
                    >
                        {move || t("submodules.view_link")}
                    </button>
                </div>
            }
        })
    };
    // F-37: hay imágenes, binarios o punteros LFS que se muestran con el visor.
    let has_previews = Memo::new(move |_| {
        blobs.with(Option::is_some)
            && diff.with(|d| d.as_deref().is_some_and(|d| !preview_files(d).is_empty()))
    });
    let previews = move || {
        (!loading.get() && has_previews.get())
            .then(|| view! { <BinaryPreviews patch=diff sides=blobs /> })
    };
    let body = move || {
        if loading.get() {
            return view! { <Empty title=move || t("diff_view.loading") /> }.into_any();
        }
        if diff.with(|d| d.as_deref().is_none_or(str::is_empty)) {
            return view! { <Empty title=move || t("diff_view.select_file") /> }.into_any();
        }
        // F-26.12: un puntero de Git LFS se muestra como metadatos, no como texto, salvo que el
        // visor de F-37 ya lo previsualice (OID y tamaño) con los lados del blob.
        let viewer = has_previews.get();
        if let Some((old, new)) =
            diff.with(|d| d.as_deref().and_then(|d| lfs_pointer_fallback(d, viewer)))
        {
            return view! { <LfsPointerDiff old=old new=new /> }.into_any();
        }
        if !lines.with(|l| l.iter().any(|l| l.kind != DiffKind::Meta)) {
            if has_previews.get() {
                return ().into_any();
            }
            return view! { <Empty title=move || t("diff_view.no_text") /> }.into_any();
        }
        if mode.get() == DiffMode::Split {
            let (rows, hidden) = split.with(|rows| {
                let (shown, hidden) = render_cut(rows.len(), show_all.get());
                (
                    rows[..shown].iter().cloned().map(split_row).collect_view(),
                    hidden,
                )
            });
            return view! {
                <div class="diff diff-split" role="table" aria-label=move || t("diff_view.differences")>
                    {rows}
                </div>
                {show_all_button(hidden)}
            }
            .into_any();
        }
        let (rows, hidden) = lines.with(|lines| {
            let (shown, hidden) = render_cut(lines.len(), show_all.get());
            let rows = lines[..shown]
                .iter()
                .map(|l| {
                    view! {
                        <div class=format!("ln {}", l.kind.class())>
                            <span class="no">{l.old_no.map(|n| n.to_string()).unwrap_or_default()}</span>
                            <span class="no">{l.new_no.map(|n| n.to_string()).unwrap_or_default()}</span>
                            <span>{format!("{}{}", l.kind.prefix(), l.text)}</span>
                        </div>
                    }
                })
                .collect_view();
            (rows, hidden)
        });
        view! {
            <div class="diff" role="table" aria-label=move || t("diff_view.differences")>
                {rows}
            </div>
            {show_all_button(hidden)}
        }
        .into_any()
    };
    view! { {banner} {previews} {body} }
}

/// #365: una fila de la vista dividida.
fn split_row(row: SplitRow) -> impl IntoView {
    let cell = |line: Option<DiffLine>, old: bool| match line {
        Some(l) => {
            let no = if old { l.old_no } else { l.new_no };
            view! {
                <span class=format!("sno {}", l.kind.class())>{no.map(|n| n.to_string()).unwrap_or_default()}</span>
                <span class=format!("stxt {}", l.kind.class())>{format!("{}{}", l.kind.prefix(), l.text)}</span>
            }
            .into_any()
        }
        None => view! {
            <span class="sno empty"></span>
            <span class="stxt empty"></span>
        }
        .into_any(),
    };
    match row {
        SplitRow::Full(l) => view! {
            <div class=format!("ln split-full {}", l.kind.class())>
                <span>{l.text}</span>
            </div>
        }
        .into_any(),
        SplitRow::Pair { left, right } => view! {
            <div class="ln split-pair" role="row">
                {cell(left, true)}
                {cell(right, false)}
            </div>
        }
        .into_any(),
    }
}

/// F-26.12: bloque legible para un cambio de puntero de Git LFS (OID y tamaño, antes y después).
#[component]
fn LfsPointerDiff(old: Option<LfsPointer>, new: Option<LfsPointer>) -> impl IntoView {
    let side = |label: String, p: Option<LfsPointer>, class: &'static str| {
        let (oid, short, size) = match p {
            Some(p) => (
                p.oid.clone(),
                p.oid.chars().take(12).collect::<String>(),
                p.size.map(format_size).unwrap_or_else(|| "—".into()),
            ),
            None => (String::new(), "—".into(), "—".into()),
        };
        view! {
            <div class=format!("lfs-pointer-side {class}")>
                <dt>{label}</dt>
                <dd>
                    <code class="mono lfs-pointer-oid" title=oid>{short}</code>
                    <span class="lfs-pointer-size">{size}</span>
                </dd>
            </div>
        }
    };
    view! {
        <section class="lfs-pointer-diff" aria-labelledby="lfs-pointer-diff-title">
            <div class="lfs-pointer-head">
                <Icon name="layers" />
                <strong id="lfs-pointer-diff-title">{move || t("lfs.pointer_diff_title")}</strong>
            </div>
            <p class="muted">{move || t("lfs.pointer_diff_hint")}</p>
            <dl class="lfs-pointer-grid">
                {side(t("lfs.pointer_diff_before"), old, "old")}
                {side(t("lfs.pointer_diff_after"), new, "new")}
            </dl>
        </section>
    }
}
