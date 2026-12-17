use std::collections::{HashMap, HashSet};

use arka_contract::{
    EdgeKind, GraphAuthorModeDto, GraphColumnsDto, GraphEdgeDto, GraphRowDto, RefKind, RefLabelDto,
    RefLocation, SignatureDto, StashDto,
};
use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use super::signature::SignatureBadge;
use super::ui::Avatar;
use crate::action_tone::Tone;
use crate::branch_drop::{DragRef, DropTarget, drop_options};
use crate::branch_reveal::{restore_saved_scroll, should_reveal_selection};
use crate::format::{
    basename, graph_row_fingerprint, head_anchor, lane_color, wip_connector_end, worktree_color,
};
use crate::graph_geometry::{edge_path, is_ring_node};
use crate::graph_scale::{
    avatar_size, clamp_pan, column_width, lane_in_view, lane_x, lanes_width, max_pan, node_size,
    pan_to_show, scale_factor, wheel_pan,
};
use crate::graph_selection::{ClickMode, MultiEvent};
use crate::graph_stashes::stash_ref;
use crate::gravatar::{
    avatar_cache_key, graph_node_avatar_size, graph_node_avatar_visible, gravatar_url,
};
use crate::history_layout::{ColumnWidths, fit_meta_columns, graph_header_icon};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::store::Store;
use crate::util::{format_date, locale_string, relative_time};

const ROW: f64 = 30.0;
const OVERSCAN: usize = 12;
/// Filas antes del final en las que se pide la página siguiente (prefetch suave).
const PREFETCH_ROWS: f64 = 30.0;

/// Cambios sin commit que el grafo pinta como primera fila (WIP), enlazada con HEAD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WipInfo {
    pub total: usize,
    pub summary: String,
}

/// #157: ancho total de la columna del grafo. `extra` se suma al calculado por carriles;
/// con el grafo oculto no se reserva nada.
fn graph_column_width(show_graph: bool, auto_width: f64, extra: u32) -> f64 {
    if show_graph {
        column_width(auto_width, extra)
    } else {
        0.0
    }
}

/// #157: la columna de autor no existe en modo oculto.
fn author_column_visible(mode: GraphAuthorModeDto) -> bool {
    mode != GraphAuthorModeDto::Hidden
}

fn x(lane: u32, scale: f64) -> f64 {
    lane_x(lane, scale)
}

fn edge_color(e: &GraphEdgeDto) -> String {
    lane_color(i64::from(if e.kind == EdgeKind::Merge {
        e.to
    } else {
        e.from
    }))
}

fn ref_chip(r: &RefLabelDto, color: &str) -> AnyView {
    match r.kind {
        RefKind::Tag => {
            view! { <span class="ref tag" title="Etiqueta">" " {r.name.clone()}</span> }.into_any()
        }
        RefKind::Head => {
            view! { <span class="ref" style="color: var(--fg-1)">"HEAD"</span> }.into_any()
        }
        _ => {
            let (icon, title) = match r.location {
                Some(RefLocation::Both) => ("", ts("commit_graph.synced")),
                Some(RefLocation::Remote) => ("", ts("commit_graph.remote_only_ref")),
                _ => ("", ts("commit_graph.local_only_ref")),
            };
            view! {
                <span
                    class=if r.is_current { "ref current" } else { "ref " }
                    style=format!("color: {color}; border-color: {color}")
                    title=title
                >
                    {icon}
                    " "
                    {r.name.clone()}
                </span>
            }
            .into_any()
        }
    }
}

/// Columnas de metadatos de la cabecera (para marcar la última visible).
#[derive(Clone, Copy, PartialEq, Eq)]
enum MetaColumn {
    Author,
    Date,
    Hash,
}

/// #157: separador arrastrable de una columna.
///
/// Un `div` con captura de puntero permite arrastrar en horizontal; las flechas del
/// teclado ajustan el ancho y doble clic restaura el valor por defecto.
#[component]
fn ColumnResizer(
    #[prop(into)] value: Signal<u32>,
    min: u32,
    max: u32,
    default_value: u32,
    #[prop(into)] label: Signal<String>,
    #[prop(into)] on_change: Callback<u32>,
) -> impl IntoView {
    let drag = RwSignal::new(None::<(f64, u32)>);
    let title = label;
    let start_drag = move |e: web_sys::PointerEvent| {
        e.prevent_default();
        if let Some(target) = e
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        {
            let _ = target.set_pointer_capture(e.pointer_id());
        }
        drag.set(Some((f64::from(e.client_x()), value.get_untracked())));
    };
    let move_drag = move |e: web_sys::PointerEvent| {
        if let Some((start_x, start_width)) = drag.get_untracked() {
            let delta = f64::from(e.client_x()) - start_x;
            let next = (f64::from(start_width) + delta)
                .round()
                .clamp(min as f64, max as f64);
            on_change.run(next as u32);
        }
    };
    let end_drag = move |e: web_sys::PointerEvent| {
        if let Some(target) = e
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        {
            let _ = target.release_pointer_capture(e.pointer_id());
        }
        drag.set(None);
    };
    let on_key = move |e: web_sys::KeyboardEvent| {
        let delta = match e.key().as_str() {
            "ArrowLeft" => -8,
            "ArrowRight" => 8,
            "Home" => return on_change.run(min),
            "End" => return on_change.run(max),
            _ => return,
        };
        e.prevent_default();
        let next = (i64::from(value.get_untracked()) + delta).clamp(min as i64, max as i64);
        on_change.run(next as u32);
    };
    view! {
        <div
            class="graph-column-resizer"
            role="separator"
            tabindex="0"
            aria-orientation="vertical"
            aria-valuemin=min.to_string()
            aria-valuemax=max.to_string()
            aria-valuenow=move || value.get().to_string()
            aria-label=move || label.get()
            title=move || title.get()
            on:pointerdown=start_drag
            on:pointermove=move_drag
            on:pointerup=end_drag
            on:pointercancel=end_drag
            on:dblclick=move |_| on_change.run(default_value)
            on:keydown=on_key
        ></div>
    }
}

/// F-02.6: píxeles que hay que mover el puntero para que el clic pase a ser arrastre.
const DRAG_THRESHOLD: f64 = 4.0;

/// F-02.6: estado del arrastre de una etiqueta de rama.
#[derive(Debug, Clone, PartialEq)]
struct RefDrag {
    source: DragRef,
    color: String,
    start: (f64, f64),
    pos: (f64, f64),
    active: bool,
    over: Option<DropTarget>,
}

/// F-02.6: fila del grafo bajo el puntero (`data-hash` / `data-branch` de `.graph-row`).
fn drop_target_at(x: f64, y: f64) -> Option<DropTarget> {
    let doc = web_sys::window()?.document()?;
    let el = doc.element_from_point(x as f32, y as f32)?;
    let row = el.closest(".graph-row[data-hash]").ok()??;
    let hash = row.get_attribute("data-hash")?;
    let branch = row.get_attribute("data-branch").filter(|b| !b.is_empty());
    Some(DropTarget { hash, branch })
}

/// Grafo virtualizado (F-02.1): una capa SVG para el tramo visible + filas HTML.
#[component]
pub fn CommitGraph(
    #[prop(into)] rows: Signal<Vec<GraphRowDto>>,
    /// Máximo de carriles de lo cargado; lo mantiene la vista al anexar páginas.
    #[prop(into)]
    max_width: Signal<u32>,
    /// #157: anchos y visibilidad de las columnas, persistidos por la vista.
    #[prop(into)]
    columns: Signal<GraphColumnsDto>,
    /// #157: cambios de columnas; el padre los guarda y actualiza la señal.
    #[prop(into)]
    on_columns: Callback<GraphColumnsDto>,
    #[prop(into)] selected: Signal<Option<String>>,
    #[prop(into)] on_select: Callback<String>,
    /// #154: clic explícito o Enter; las flechas solo seleccionan.
    #[prop(into)]
    on_open: Callback<String>,
    #[prop(into)] on_context: Callback<(String, f64, f64)>,
    #[prop(into)] on_end_reached: Callback<()>,
    /// Fila WIP opcional encima del primer commit.
    #[prop(optional, into)]
    wip: Option<Signal<Option<WipInfo>>>,
    #[prop(optional, into)] wip_selected: Option<Signal<bool>>,
    #[prop(optional, into)] on_wip: Option<Callback<()>>,
    /// Clic derecho en la fila WIP: posición del puntero para su menú contextual.
    #[prop(optional, into)]
    on_wip_context: Option<Callback<(f64, f64)>>,
    /// F-02.6: una rama se ha soltado sobre otra fila (origen, destino y posición del puntero).
    #[prop(optional, into)]
    on_ref_drop: Option<Callback<(DragRef, DropTarget, f64, f64)>>,
    /// F-31: firmas ya conocidas por hash (se pintan como badge discreto).
    #[prop(optional, into)]
    signatures: Option<Signal<HashMap<String, SignatureDto>>>,
    /// F-31: hashes visibles, para que la vista pida sus firmas en segundo plano.
    #[prop(optional, into)]
    on_visible: Option<Callback<Vec<String>>>,
    /// F-42.6: desplazamiento guardado del Historial; se restaura al montar y se actualiza al
    /// desplazarse.
    #[prop(optional)]
    saved_scroll: Option<RwSignal<f64>>,
    /// #269: la columna «Rama / Tag» se pinta como chips al inicio del mensaje.
    #[prop(optional, into)]
    refs_inline: Option<Signal<bool>>,
    /// #364: stashes por commit base; se pintan como etiqueta al principio del mensaje.
    #[prop(optional, into)]
    stashes: Option<Signal<HashMap<String, Vec<StashDto>>>>,
    /// #364: clic en la etiqueta de un stash (commit del stash).
    #[prop(optional, into)]
    on_stash: Option<Callback<String>>,
    /// #367: commits de la selección múltiple (el foco sigue siendo `selected`).
    #[prop(optional, into)]
    multi: Option<Signal<Vec<String>>>,
    /// #367: `Shift/Ctrl/Cmd+clic`, `Shift+↑/↓` y `Esc` sobre la selección múltiple.
    #[prop(optional, into)]
    on_multi: Option<Callback<MultiEvent>>,
    /// #369: una rama de la barra lateral se ha soltado sobre la rama local de una fila
    /// (origen, destino y posición del puntero).
    #[prop(optional, into)]
    on_branch_drop: Option<Callback<(String, String, f64, f64)>>,
) -> impl IntoView {
    // #369: fila con rama sobre la que se arrastra una rama de la barra lateral.
    let side_over = RwSignal::new(None::<String>);
    let carries_branch = |e: &web_sys::DragEvent| {
        e.data_transfer().is_some_and(|dt| {
            dt.types()
                .iter()
                .any(|t| t.as_string().as_deref() == Some("application/x-arka-branch"))
        })
    };
    let multi = multi.unwrap_or_else(|| Signal::derive(Vec::new));
    let in_multi = move |hash: &str| multi.with(|m| m.len() > 1 && m.iter().any(|h| h == hash));
    let refs_inline = refs_inline.unwrap_or_else(|| Signal::derive(|| false));
    let stashes = stashes.unwrap_or_else(|| Signal::derive(HashMap::new));
    let signatures = signatures.unwrap_or_else(|| Signal::derive(HashMap::new));
    let ref_drag = RwSignal::new(None::<RefDrag>);
    // Tras soltar, el navegador emite un `click` que no debe abrir el commit de origen.
    let swallow_click = StoredValue::new(false);
    let drop_hash = Memo::new(move |_| {
        ref_drag.with(|d| {
            d.as_ref()
                .filter(|d| d.active)
                .and_then(|d| d.over.as_ref().map(|o| o.hash.clone()))
        })
    });
    let wip = wip.unwrap_or_else(|| Signal::derive(|| None));
    let wip_selected = wip_selected.unwrap_or_else(|| Signal::derive(|| false));
    let head = Memo::new(move |_| rows.with(|rows| head_anchor(rows)));
    let scroller = NodeRef::<Div>::new();
    let scroll_top = RwSignal::new(0.0f64);
    let height = RwSignal::new(600.0f64);
    let scrollbar = RwSignal::new(0.0f64);
    // #269: ancho útil del historial (sin la barra de scroll), para repartir las columnas.
    let width = RwSignal::new(0.0f64);
    // #162: los fallos de Gravatar se recuerdan por hash de email durante la sesión del grafo.
    // Así el scroll no vuelve a pedir una foto que ya respondió 404.
    let failed_avatars = StoredValue::new_local(HashSet::<String>::new());
    let store = Store::get();
    let gravatar_enabled = store.gravatar_enabled;

    // Altura del contenedor con ResizeObserver.
    let observer = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        let Some(el) = scroller.get() else { return };
        if observer.with_value(Option::is_some) {
            return;
        }
        height.set(f64::from(el.client_height()));
        width.set(f64::from(el.client_width()));
        scrollbar.set(f64::from(el.offset_width() - el.client_width()).max(0.0));
        let target = el.clone();
        let cb = Closure::<dyn FnMut()>::new(move || {
            height.try_set(f64::from(target.client_height()));
            width.try_set(f64::from(target.client_width()));
            // La cabecera vive fuera del scroller: compensa el ancho de la barra de scroll
            // para que sus columnas queden alineadas con las filas.
            scrollbar.try_set(f64::from(target.offset_width() - target.client_width()).max(0.0));
        });
        if let Ok(ro) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            ro.observe(&el);
            observer.set_value(Some((ro, cb)));
        }
    });
    on_cleanup(move || {
        observer.try_with_value(|o| {
            if let Some((ro, _)) = o {
                ro.disconnect();
            }
        });
    });

    // #156: si una selección externa (rama) queda fuera del viewport, se revela sin
    // interrumpir al usuario cuando ya está visible.
    // #332: solo cuando la selección cambia. Anexar una página (`rows` crece) no mueve el
    // scroll; si la fila aún no está cargada, se revela cuando llegue su página.
    let revealed = StoredValue::new(None::<String>);
    Effect::new(move |_| {
        let selected = selected.get();
        let Some(el) = scroller.get() else {
            return;
        };
        let idx = selected
            .as_deref()
            .and_then(|hash| rows.with(|rows| rows.iter().position(|r| r.hash == hash)));
        let should = revealed.with_value(|last| {
            should_reveal_selection(selected.as_deref(), last.as_deref(), idx.is_some())
        });
        if selected.is_none() {
            revealed.set_value(None);
        }
        let (true, Some(idx)) = (should, idx) else {
            return;
        };
        revealed.set_value(selected);
        let top = idx as f64 * ROW;
        let st = f64::from(el.scroll_top());
        let h = f64::from(el.client_height()).max(ROW);
        if top < st {
            el.set_scroll_top(top as i32);
        } else if top + ROW > st + h {
            el.set_scroll_top((top + ROW - h) as i32);
        }
    });

    // O(1) por página: la vista acumula el ancho máximo, no se re-escanea el historial.
    // F-02.7: tamaño del grafo elegido en el menú Columnas.
    let scale = Memo::new(move |_| columns.with(|c| scale_factor(c.graph_scale)));
    let auto_graph_width = Memo::new(move |_| lanes_width(max_width.get(), scale.get()));
    let graph_width = Memo::new(move |_| {
        let columns = columns.get();
        graph_column_width(
            columns.show_graph,
            auto_graph_width.get(),
            columns.graph_width,
        )
    });
    // #381: con muchas ramas la columna no crece: se recorta y se desplaza por dentro.
    let pan = RwSignal::new(0.0f64);
    let pan_offset =
        Memo::new(move |_| clamp_pan(pan.get(), auto_graph_width.get(), graph_width.get()));
    let overflow = Memo::new(move |_| max_pan(auto_graph_width.get(), graph_width.get()) > 0.0);
    // La columna sigue al commit seleccionado (solo al cambiar la selección o los anchos).
    Effect::new(move |_| {
        let (width, content, s) = (graph_width.get(), auto_graph_width.get(), scale.get());
        let lane = selected.with(|sel| {
            sel.as_ref()
                .and_then(|h| rows.with(|r| r.iter().find(|r| &r.hash == h).map(|r| r.lane)))
        });
        if let Some(lane) = lane {
            let current = pan.get_untracked();
            let next = pan_to_show(current, x(lane, s), content, width);
            if next != current {
                pan.set(next);
            }
        }
    });
    // #173: columna «Rama / Tag» a la izquierda del grafo (como en los clientes de escritorio).
    let refs_width = Memo::new(move |_| {
        columns.with(|c| {
            if c.show_refs && !refs_inline.get() {
                f64::from(c.refs_width)
            } else {
                0.0
            }
        })
    });
    // #269: chips de rama dentro del mensaje (ventanas estrechas).
    let refs_chips = Memo::new(move |_| refs_inline.get() && columns.with(|c| c.show_refs));
    // #269: columnas de metadatos que caben dejando al mensaje su mínimo.
    let meta = Memo::new(move |_| {
        let fixed = refs_width.get() + graph_width.get() + 12.0;
        columns.with(|c| {
            fit_meta_columns(
                width.get(),
                &ColumnWidths {
                    fixed,
                    author: author_column_visible(c.author_mode)
                        .then_some(f64::from(c.author_width)),
                    date: c.show_date.then_some(f64::from(c.date_width)),
                    hash: c.show_hash.then_some(f64::from(c.hash_width)),
                },
            )
        })
    });
    let range = Memo::new(move |_| {
        let len = rows.with(Vec::len);
        let st = scroll_top.get();
        let first = ((st / ROW).floor() as usize)
            .saturating_sub(OVERSCAN)
            .min(len);
        let last = (((st + height.get()) / ROW).ceil() as usize + OVERSCAN).min(len);
        (first, last.max(first))
    });

    // F-31: al cambiar el tramo visible (o activar los badges) se avisa a la vista con sus
    // hashes; ella decide qué pedir. El render nunca espera a la verificación.
    if let Some(on_visible) = on_visible {
        Effect::new(move |_| {
            if !store.signature_badges.get() {
                return;
            }
            let (first, last) = range.get();
            let hashes = rows.with(|rows| {
                rows[first..last]
                    .iter()
                    .map(|r| r.hash.clone())
                    .collect::<Vec<_>>()
            });
            if !hashes.is_empty() {
                on_visible.run(hashes);
            }
        });
    }

    // F-42.6: al montar con filas, vuelve al desplazamiento guardado (una sola vez).
    let scroll_restored = StoredValue::new(false);
    Effect::new(move |_| {
        let Some(saved) = saved_scroll else { return };
        if scroll_restored.get_value() || rows.with(Vec::is_empty) {
            return;
        }
        let Some(el) = scroller.get() else { return };
        scroll_restored.set_value(true);
        let top = saved.get_untracked();
        // #156: si hay una selección (rama revelada) que no se vería con el scroll guardado,
        // gana la selección: el efecto de reveal ya la ha llevado a la vista.
        let selected_row = selected.with_untracked(|hash| {
            hash.as_ref()
                .and_then(|h| rows.with_untracked(|rows| rows.iter().position(|r| &r.hash == h)))
        });
        let viewport = f64::from(el.client_height());
        if restore_saved_scroll(top, selected_row, ROW, viewport) {
            el.set_scroll_top(top as i32);
            scroll_top.set(f64::from(el.scroll_top()));
        }
    });

    let on_scroll = move |_| {
        let Some(el) = scroller.get_untracked() else {
            return;
        };
        let st = f64::from(el.scroll_top());
        scroll_top.set(st);
        if let Some(saved) = saved_scroll
            && scroll_restored.get_value()
            && saved.get_untracked() != st
        {
            saved.set(st);
        }
        if st + f64::from(el.client_height()) > f64::from(el.scroll_height()) - ROW * PREFETCH_ROWS
        {
            on_end_reached.run(());
        }
    };

    let scroll_to = move |idx: usize| {
        if let Some(el) = scroller.get_untracked() {
            let top = idx as f64 * ROW;
            let st = f64::from(el.scroll_top());
            let h = f64::from(el.client_height());
            if top < st {
                el.set_scroll_top(top as i32);
            } else if top + ROW > st + h {
                el.set_scroll_top((top + ROW - h) as i32);
            }
        }
    };
    let on_key = move |e: web_sys::KeyboardEvent| {
        let key = e.key();
        // #367: Shift+↑/↓ amplía la selección y Esc vuelve a un único commit.
        if let Some(cb) = on_multi {
            let extend = e.shift_key() && matches!(key.as_str(), "ArrowDown" | "ArrowUp");
            if extend {
                e.prevent_default();
                let down = key == "ArrowDown";
                let sel = selected.get_untracked();
                let target = rows.with_untracked(|rows| {
                    let idx = sel
                        .as_ref()
                        .and_then(|h| rows.iter().position(|r| &r.hash == h))?;
                    Some(if down {
                        (idx + 1).min(rows.len().saturating_sub(1))
                    } else {
                        idx.saturating_sub(1)
                    })
                });
                cb.run(MultiEvent::Extend { down });
                if let Some(idx) = target {
                    scroll_to(idx);
                }
                return;
            }
            if key == "Escape" && multi.with_untracked(|m| m.len() > 1) {
                e.prevent_default();
                e.stop_propagation();
                cb.run(MultiEvent::Clear);
                return;
            }
        }
        if !matches!(
            key.as_str(),
            "ArrowDown" | "ArrowUp" | "Home" | "End" | "Enter" | " "
        ) {
            return;
        }
        e.prevent_default();
        let sel = selected.get_untracked();
        let next = rows.with_untracked(|rows| {
            if rows.is_empty() {
                return None;
            }
            let idx = sel
                .as_ref()
                .and_then(|h| rows.iter().position(|r| &r.hash == h));
            let target = match key.as_str() {
                "Home" => 0,
                "End" => rows.len() - 1,
                "Enter" | " " => idx.unwrap_or(0),
                "ArrowDown" => match idx {
                    Some(i) => (i + 1).min(rows.len() - 1),
                    None => 0,
                },
                _ => match idx {
                    Some(i) => i.saturating_sub(1),
                    None => 0,
                },
            };
            Some((target, rows[target].hash.clone()))
        });
        if let Some((idx, hash)) = next {
            on_select.run(hash.clone());
            if let Some(cb) = on_multi {
                cb.run(MultiEvent::Click(hash.clone(), ClickMode::Replace));
            }
            if matches!(key.as_str(), "Enter" | " ") {
                on_open.run(hash.clone());
            }
            scroll_to(idx);
            // Al bajar con el teclado cerca del final, pide la página siguiente con antelación.
            let near_end = rows.with_untracked(|rows| idx + 8 >= rows.len());
            if near_end {
                on_end_reached.run(());
            }
        }
    };

    // #157: cada cambio de ancho se delega al padre, que persiste y actualiza `columns`.
    let set_graph_width = Callback::new(move |v: u32| {
        let mut next = columns.get_untracked();
        next.graph_width = v;
        on_columns.run(next.sanitized());
    });
    let set_author_width = Callback::new(move |v: u32| {
        let mut next = columns.get_untracked();
        next.author_width = v;
        on_columns.run(next.sanitized());
    });
    let set_date_width = Callback::new(move |v: u32| {
        let mut next = columns.get_untracked();
        next.date_width = v;
        on_columns.run(next.sanitized());
    });
    let set_hash_width = Callback::new(move |v: u32| {
        let mut next = columns.get_untracked();
        next.hash_width = v;
        on_columns.run(next.sanitized());
    });

    let set_refs_width = Callback::new(move |v: u32| {
        let mut next = columns.get_untracked();
        next.refs_width = v;
        on_columns.run(next.sanitized());
    });
    let refs_value = Signal::derive(move || columns.with(|c| c.refs_width));
    let refs_resize_label = Signal::derive(move || {
        tf(
            "graph.column_width_aria",
            &[("column", t("graph.column_refs_title"))],
        )
    });
    let graph_value = Signal::derive(move || columns.with(|c| c.graph_width));
    let author_value = Signal::derive(move || columns.with(|c| c.author_width));
    let date_value = Signal::derive(move || columns.with(|c| c.date_width));
    let hash_value = Signal::derive(move || columns.with(|c| c.hash_width));

    let graph_resize_label = Signal::derive(move || {
        tf(
            "graph.column_width_aria",
            &[("column", t("graph.column_graph"))],
        )
    });
    let author_resize_label = Signal::derive(move || {
        tf(
            "graph.column_width_aria",
            &[("column", t("graph.column_author"))],
        )
    });
    let date_resize_label = Signal::derive(move || {
        tf(
            "graph.column_width_aria",
            &[("column", t("graph.column_date"))],
        )
    });
    let hash_resize_label = Signal::derive(move || {
        tf(
            "graph.column_width_aria",
            &[("column", t("graph.column_hash"))],
        )
    });

    let on_wheel = move |e: web_sys::WheelEvent| {
        if !overflow.get_untracked() {
            return;
        }
        let Some(el) = scroller.get_untracked() else {
            return;
        };
        let left = el.get_bounding_client_rect().left() + refs_width.get_untracked();
        let at = f64::from(e.client_x()) - left;
        if at < 0.0 || at > graph_width.get_untracked() {
            return;
        }
        if let Some(delta) = wheel_pan(e.delta_x(), e.delta_y(), e.shift_key()) {
            pan.set(clamp_pan(
                pan_offset.get_untracked() + delta,
                auto_graph_width.get_untracked(),
                graph_width.get_untracked(),
            ));
        }
    };
    let svg = move || {
        if !columns.with(|c| c.show_graph) {
            return ().into_any();
        }
        let (first, last) = range.get();
        let gw = graph_width.get();
        let shift = pan_offset.get();
        let s = scale.get();
        let stroke_w = format!("{:.2}", 2.0 * s.max(0.75));
        rows.with(|rows| {
            let visible = &rows[first..last];
            let mut edges = Vec::new();
            for (i, r) in visible.iter().enumerate() {
                let y1 = i as f64 * ROW + ROW / 2.0;
                let y2 = y1 + ROW;
                let opacity = if r.remote_only { "0.5" } else { "1" };
                for e in &r.edges {
                    edges.push(view! {
                        <path d=edge_path(e, y1, y2, s) stroke=edge_color(e) stroke-width=stroke_w.clone() stroke-linecap="round" stroke-linejoin="round" fill="none" opacity=opacity />
                    });
                }
            }
            // WIP: línea discontinua desde la fila de cambios hasta el nodo de HEAD.
            let mut wip_line = None;
            if wip.with(Option::is_some)
                && let Some((idx, lane, color)) = head.get()
                && let Some(y_end) = wip_connector_end(idx, first, last, ROW)
            {
                let cx = x(lane, s);
                wip_line = Some(view! {
                    <path
                        d=format!("M{cx} 0 L{cx} {y_end}")
                        stroke=lane_color(color)
                        stroke-width="2"
                        fill="none"
                        opacity="0.8"
                        stroke-dasharray="4 3"
                    />
                });
            }
            if first > 0 {
                let y2 = ROW / 2.0;
                let y1 = y2 - ROW;
                for e in &rows[first - 1].edges {
                    edges.push(view! {
                        <path d=edge_path(e, y1, y2, s) stroke=edge_color(e) stroke-width=stroke_w.clone() stroke-linecap="round" stroke-linejoin="round" fill="none" opacity="1" />
                    });
                }
            }
            let nodes = visible
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let cy = i as f64 * ROW + ROW / 2.0;
                    let color = lane_color(i64::from(r.color));
                    let cx = x(r.lane, s);
                    if r.unpushed {
                        view! {
                            <circle
                                cx=cx
                                cy=cy
                                r=node_size(6.0, s, ROW)
                                fill="var(--bg-0)"
                                stroke=color
                                stroke-width="2.5"
                                stroke-dasharray="3 2"
                                opacity="1"
                            />
                        }
                        .into_any()
                    } else {
                        let opacity = if r.remote_only { "0.55" } else { "1" };
                        // #374: los merges son anillos huecos; los commits normales, macizos.
                        if is_ring_node(r.parents.len()) {
                            return view! {
                                <circle
                                    class="graph-node-merge"
                                    cx=cx
                                    cy=cy
                                    r=node_size(5.0, s, ROW)
                                    fill="var(--bg-0)"
                                    stroke=color
                                    stroke-width=format!("{:.2}", 2.0 * s.max(0.75))
                                    stroke-dasharray="none"
                                    opacity=opacity
                                />
                            }
                            .into_any();
                        }
                        let radius = node_size(6.0, s, ROW);
                        view! {
                            <circle
                                cx=cx
                                cy=cy
                                r=radius
                                fill=color
                                stroke="var(--bg-0)"
                                stroke-width="2"
                                stroke-dasharray="none"
                                opacity=opacity
                            />
                        }
                        .into_any()
                    }
                })
                .collect_view();
            // #173: guía desde la etiqueta de rama hasta su nodo.
            let connectors = (refs_width.get() > 0.0)
                .then(|| {
                    visible
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| !r.refs.is_empty() || !r.worktrees.is_empty())
                        .map(|(i, r)| {
                            let cy = i as f64 * ROW + ROW / 2.0;
                            view! {
                                <line
                                    class="graph-ref-connector"
                                    x1=shift
                                    y1=cy
                                    x2=x(r.lane, s)
                                    y2=cy
                                    stroke=lane_color(i64::from(r.color))
                                />
                            }
                        })
                        .collect_view()
                });
            // #173: anillo del commit seleccionado (con una entrada breve, sin bucles).
            let ring = selected.with(|sel| {
                sel.as_ref().and_then(|h| {
                    visible.iter().position(|r| &r.hash == h).map(|i| {
                        let r = &visible[i];
                        view! {
                            <circle
                                class="graph-node-ring"
                                cx=x(r.lane, s)
                                cy=i as f64 * ROW + ROW / 2.0
                                r=node_size(9.5, s, ROW)
                                fill="none"
                                stroke=lane_color(i64::from(r.color))
                                stroke-width="2"
                            />
                        }
                    })
                })
            });
            view! {
                <svg
                    width=gw
                    height=(last - first + 1) as f64 * ROW
                    style=format!("position: absolute; top: {}px; left: {}px; pointer-events: none; z-index: 1", first as f64 * ROW, refs_width.get())
                    aria-hidden="true"
                >
                    <g transform=format!("translate({} 0)", -shift)>
                        {connectors}
                        {wip_line}
                        {edges}
                        {ring}
                        {nodes}
                    </g>
                </svg>
            }
            .into_any()
        })
    };

    let visible_rows = move || {
        let (first, last) = range.get();
        rows.with(|rows| {
            // #338: solo hash y huella; la fila se clona al crear su hijo, no en cada scroll.
            // Audit-P3: sin el índice en la clave, una recarga que desplaza las filas (commit
            // nuevo arriba) las reutiliza; la posición llega por el índice reactivo.
            rows[first..last]
                .iter()
                .map(|r| (r.hash.clone(), graph_row_fingerprint(r)))
                .collect::<Vec<_>>()
        })
    };

    // #157: cabecera fija, fuera del scroller, con los mismos anchos que las filas.
    // Su estructura solo depende de las columnas que eligió el usuario: los anchos son
    // estilos reactivos y las columnas que quita el ajuste (#269, `meta`) se ocultan con
    // `hidden`. Así el separador que se está arrastrando (o que tiene el foco) no se vuelve
    // a crear en cada `pointermove`, aunque el ajuste esconda otra columna por el camino.
    let visibility = Memo::new(move |_| {
        columns.with(|c| {
            (
                c.show_graph,
                author_column_visible(c.author_mode),
                c.show_date,
                c.show_hash,
                c.show_refs && !refs_inline.get(),
            )
        })
    });
    // Última columna de metadatos visible: su separador no sobresale por la derecha.
    let last_meta = move || {
        let m = meta.get();
        if m.hash {
            Some(MetaColumn::Hash)
        } else if m.date {
            Some(MetaColumn::Date)
        } else if m.author {
            Some(MetaColumn::Author)
        } else {
            None
        }
    };
    let header = move || {
        let (show_graph, show_author, show_date, show_hash, show_refs) = visibility.get();
        view! {
            <div
                class="graph-columns-header"
                style=move || format!("padding-right: {}px", 12.0 + scrollbar.get())
            >
                {show_refs.then(|| view! {
                    <div
                        class="graph-col"
                        style=move || format!("width: {}px; padding-left: 10px", refs_width.get())
                    >
                        <span class="graph-col-label">{move || t("graph.column_refs_title")}</span>
                        <ColumnResizer
                            value=refs_value
                            min=80
                            max=360
                            default_value=GraphColumnsDto::default().refs_width
                            label=refs_resize_label
                            on_change=set_refs_width
                        />
                    </div>
                })}
                {show_graph.then(|| view! {
                    <div
                        class="graph-col"
                        style=move || format!("width: {}px; padding-left: 8px", graph_width.get())
                    >
                        // #269: un icono si cabe entero o nada; nunca «GRA…» cortado.
                        {move || graph_header_icon(graph_width.get()).then(|| view! {
                            <span
                                class="graph-col-icon"
                                role="img"
                                aria-label=move || t("graph.column_graph")
                                title=move || t("graph.column_graph")
                            >
                                <Icon name="branch" />
                            </span>
                        })}
                        {move || overflow.get().then(|| view! {
                            <input
                                type="range"
                                class="graph-pan"
                                min="0"
                                max=move || {
                                    max_pan(auto_graph_width.get(), graph_width.get()).to_string()
                                }
                                prop:value=move || pan_offset.get().to_string()
                                aria-label=move || t("graph.pan_aria")
                                title=move || t("graph.pan_hint")
                                on:input=move |e| {
                                    if let Ok(v) = event_target_value(&e).parse::<f64>() {
                                        pan.set(v);
                                    }
                                }
                            />
                        })}
                        <ColumnResizer
                            value=graph_value
                            min=0
                            max=600
                            default_value=GraphColumnsDto::default().graph_width
                            label=graph_resize_label
                            on_change=set_graph_width
                        />
                    </div>
                })}
                <div class="graph-col grow" style="padding-left: 8px">
                    <span class="graph-col-label">{move || t("graph.column_message")}</span>
                </div>
                {show_author.then(|| view! {
                    <div
                        class="graph-col"
                        class:trailing=move || last_meta() == Some(MetaColumn::Author)
                        hidden=move || (!meta.get().author).then_some("")
                        style=move || format!("width: {}px; padding-left: 7px", columns.with(|c| c.author_width))
                    >
                        <span class="graph-col-label">{move || t("graph.column_author")}</span>
                        <ColumnResizer
                            value=author_value
                            min=48
                            max=320
                            default_value=GraphColumnsDto::default().author_width
                            label=author_resize_label
                            on_change=set_author_width
                        />
                    </div>
                })}
                {show_date.then(|| view! {
                    <div
                        class="graph-col end"
                        class:trailing=move || last_meta() == Some(MetaColumn::Date)
                        hidden=move || (!meta.get().date).then_some("")
                        style=move || format!("width: {}px; padding-left: 7px", columns.with(|c| c.date_width))
                    >
                        <span class="graph-col-label">{move || t("graph.column_date")}</span>
                        <ColumnResizer
                            value=date_value
                            min=64
                            max=240
                            default_value=GraphColumnsDto::default().date_width
                            label=date_resize_label
                            on_change=set_date_width
                        />
                    </div>
                })}
                {show_hash.then(|| view! {
                    <div
                        class="graph-col"
                        class:trailing=move || last_meta() == Some(MetaColumn::Hash)
                        hidden=move || (!meta.get().hash).then_some("")
                        style=move || format!("width: {}px; padding-left: 7px", columns.with(|c| c.hash_width))
                    >
                        <span class="graph-col-label">{move || t("graph.column_hash")}</span>
                        <ColumnResizer
                            value=hash_value
                            min=48
                            max=140
                            default_value=GraphColumnsDto::default().hash_width
                            label=hash_resize_label
                            on_change=set_hash_width
                        />
                    </div>
                })}
            </div>
        }
    };

    let wip_row = move || {
        let info = wip.get()?;
        let show_graph = columns.with(|c| c.show_graph);
        let (lane, color) = head.get().map_or((0, 0), |(_, lane, color)| (lane, color));
        let stroke = lane_color(color);
        let s = scale.get();
        let cx = x(lane, s);
        Some(view! {
            <button
                class="wip-row graph-wip-row"
                type="button"
                aria-pressed=move || wip_selected.get().to_string()
                title=move || t("graph.wip_hint")
                style=move || format!("padding-right: {}px", 12.0 + scrollbar.get())
                on:click=move |_| {
                    if let Some(cb) = on_wip {
                        cb.run(());
                    }
                }
                on:contextmenu=move |e: web_sys::MouseEvent| {
                    e.prevent_default();
                    if let Some(cb) = on_wip_context {
                        cb.run((f64::from(e.client_x()), f64::from(e.client_y())));
                    }
                }
            >
                <span class="graph-wip-refs" style=move || format!("width: {}px", refs_width.get())></span>
                <span class="graph-wip-lane" style=move || format!("width: {}px", graph_width.get())>
                    {show_graph.then(|| view! {
                        <svg width=move || graph_width.get() height=ROW aria-hidden="true">
                            <g transform=move || format!("translate({} 0)", -pan_offset.get())>
                            <path
                                d=format!("M{cx} {} L{cx} {ROW}", ROW / 2.0 + node_size(7.0, s, ROW))
                                stroke=stroke.clone()
                                stroke-width="2"
                                stroke-dasharray="4 3"
                                opacity="0.8"
                            />
                            <circle
                                cx=cx
                                cy=ROW / 2.0
                                r=node_size(7.0, s, ROW)
                                fill="var(--bg-0)"
                                stroke=stroke.clone()
                                stroke-width="2"
                                stroke-dasharray="3 2"
                            />
                            </g>
                        </svg>
                    })}
                </span>
                <span class="wip-label">{move || t("graph.wip")}</span>
                <span class="badge wip-count">{info.total}</span>
                <span class="muted wip-summary ellipsis">{info.summary.clone()}</span>
                <span class="grow"></span>
                <span class="muted wip-hint">{move || t("graph.wip_open")}</span>
            </button>
        })
    };

    // F-02.6: copia de la etiqueta que sigue al puntero mientras se arrastra.
    let ghost = move || {
        ref_drag.with(|d| {
            let d = d.as_ref().filter(|d| d.active)?;
            let valid = d
                .over
                .as_ref()
                .is_some_and(|t| !drop_options(&d.source, t, None).is_empty());
            Some(view! {
                <div
                    class=if valid { "graph-ref-ghost valid" } else { "graph-ref-ghost" }
                    style=format!(
                        "left: {}px; top: {}px; color: {c}; border-color: {c}",
                        d.pos.0 + 8.0,
                        d.pos.1 - 12.0,
                        c = d.color,
                    )
                    aria-hidden="true"
                >
                    {d.source.name.clone()}
                    {valid.then(|| view! { <span class="graph-ref-ghost-plus">"+"</span> })}
                </div>
            })
        })
    };

    view! {
        // El grafo es una superficie de la app: el menú nativo del texto (Buscar, Traducir…)
        // nunca aparece; las filas y la fila WIP abren el suyo propio.
        <div
            class="commit-graph"
            on:contextmenu=|e: web_sys::MouseEvent| e.prevent_default()
            class:ref-dragging=move || drop_hash.with(Option::is_some) || ref_drag.with(|d| d.as_ref().is_some_and(|d| d.active))>
            {ghost}
            {header}
            {wip_row}
            <div
                class="graph-scroll"
                node_ref=scroller
                on:scroll=on_scroll
                on:wheel=on_wheel
                tabindex="0"
                on:keydown=on_key
                role="listbox"
                aria-multiselectable=on_multi.is_some().then_some("true")
                aria-label=move || t("commit_graph.aria")
                aria-describedby="graph-help"
                aria-activedescendant=move || {
                    selected
                        .get()
                        .map(|hash| format!("graph-row-{hash}"))
                        .unwrap_or_default()
                }
            >
                <div style=move || format!("height: {}px; position: relative", rows.with(Vec::len) as f64 * ROW)>
                    {svg}
                    <ForEnumerate
                        each=visible_rows
                        key=|item| item.clone()
                        children=move |index, (hash, _)| {
                            // Posición absoluta: primera fila visible + índice dentro de la ventana.
                            let idx = move || range.get().0 + index.get();
                            let Some(r) = rows.with_untracked(|rows| {
                                let at = range.get_untracked().0 + index.get_untracked();
                                rows.get(at).filter(|r| r.hash == hash).cloned()
                            }) else {
                                return ().into_any();
                            };
                            let hash = r.hash.clone();
                            let hash_sel = r.hash.clone();
                            let hash_aria = r.hash.clone();
                            let hash_sig = r.hash.clone();
                            let hash_stash = r.hash.clone();
                            let hash_ctx = r.hash.clone();
                            let row_id = format!("graph-row-{}", r.hash);
                            let remote_only = r.remote_only;
                            let color = lane_color(i64::from(r.color));
                            let summary = r.summary.clone();
                            let author_name = r.author_name.clone();
                            let author_email = r.author_email.clone();
                            let row_refs = r.refs.clone();
                            let row_worktrees = r.worktrees.clone();
                            let row_unpushed = r.unpushed;
                            let row_remote = r.remote_only;
                            let date = r.date.clone();
                            let date_relative = relative_time(&date);
                            let date_absolute = format_date(&date);
                            let date_title = locale_string(&date);
                            let short_hash = r.short_hash.clone();
                            // #162: foto de Gravatar dentro del nodo. El SVG pinta el círculo de
                            // fallback; la imagen solo se superpone cuando el ajuste está activo,
                            // el email es válido y la carga funciona.
                            let avatar_base = graph_node_avatar_size(r.parents.len());
                            let avatar_lane = r.lane;
                            let avatar_email = r.author_email.clone();
                            let avatar_key = avatar_cache_key(&avatar_email);
                            let avatar_color = color.clone();
                            let avatar_failed = RwSignal::new(false);
                            let avatar_class = match (r.unpushed, r.parents.len() > 1) {
                                (true, _) => "graph-node-avatar unpushed",
                                (false, true) => "graph-node-avatar merge",
                                _ => "graph-node-avatar",
                            };
                            let avatar = move || {
                                if !columns.with(|c| c.show_graph) {
                                    return None;
                                }
                                if !graph_node_avatar_visible(
                                    gravatar_enabled.get(),
                                    &avatar_email,
                                    avatar_failed.get(),
                                ) {
                                    return None;
                                }
                                if avatar_key.as_ref().is_some_and(|key| {
                                    failed_avatars.with_value(|failed| failed.contains(key))
                                }) {
                                    return None;
                                }
                                let s = scale.get();
                                let avatar_size = avatar_size(avatar_base, s, ROW);
                                let half = f64::from(avatar_size) / 2.0;
                                let avatar_top = ROW / 2.0 - half;
                                let url = gravatar_url(&avatar_email, avatar_size)?;
                                let shift = pan_offset.get();
                                if !lane_in_view(x(avatar_lane, s), shift, graph_width.get()) {
                                    return None;
                                }
                                let avatar_left =
                                    x(avatar_lane, s) - shift - half + refs_width.get();
                                let cache_key = avatar_key.clone();
                                let opacity = if remote_only { "opacity: 0.55;" } else { "" };
                                Some(
                                    view! {
                                        <img
                                            class=avatar_class
                                            src=url
                                            alt=""
                                            aria-hidden="true"
                                            loading="lazy"
                                            decoding="async"
                                            referrerpolicy="no-referrer"
                                            style=format!(
                                                "left: {avatar_left}px; top: {avatar_top}px; width: {avatar_size}px; height: {avatar_size}px; border-color: {avatar_color}; {opacity}",
                                            )
                                            on:error=move |_| {
                                                avatar_failed.set(true);
                                                if let Some(key) = cache_key.clone() {
                                                    failed_avatars.update_value(|failed| {
                                                        failed.insert(key);
                                                    });
                                                }
                                            }
                                        />
                                    }
                                    .into_any(),
                                )
                            };
                            let refs_color = color.clone();
                            let row_hash = r.hash.clone();
                            let row_branch = r
                                .refs
                                .iter()
                                .find(|rf| rf.kind == RefKind::Local)
                                .map(|rf| rf.name.clone())
                                .unwrap_or_default();
                            // F-02.6: la rama que se arrastra desde esta fila (local antes que remota).
                            let drag_source = r
                                .refs
                                .iter()
                                .find(|rf| rf.kind == RefKind::Local)
                                .or_else(|| r.refs.iter().find(|rf| rf.kind == RefKind::Remote))
                                .map(|rf| DragRef {
                                    name: rf.name.clone(),
                                    hash: r.hash.clone(),
                                    remote: rf.kind == RefKind::Remote,
                                });
                            let drag_color = color.clone();
                            view! {
                                <div
                                    id=row_id
                                    data-hash=row_hash.clone()
                                    data-branch=row_branch.clone()
                                    role="option"
                                    aria-selected=move || {
                                        if selected.with(|s| s.as_deref() == Some(hash_aria.as_str()))
                                            || in_multi(&hash_aria)
                                        {
                                            "true"
                                        } else {
                                            "false"
                                        }
                                    }
                                    class=move || {
                                        let sel = selected.with(|s| s.as_deref() == Some(hash_sel.as_str()));
                                        let target = drop_hash.with(|h| h.as_deref() == Some(hash_sel.as_str()))
                                            || side_over.with(|h| h.as_deref() == Some(hash_sel.as_str()));
                                        let many = in_multi(&hash_sel);
                                        format!(
                                            "graph-row {} {} {} {}",
                                            if sel { "selected" } else { "" },
                                            if many { "multi-selected" } else { "" },
                                            if remote_only { "remote-only" } else { "" },
                                            if target { "drop-target" } else { "" },
                                        )
                                    }
                                    style=move || {
                                        format!(
                                            "top: {}px; padding-left: {}px; gap: 0",
                                            idx() as f64 * ROW,
                                            refs_width.get() + graph_width.get(),
                                        )
                                    }
                                    on:dragover={
                                        let hash = row_hash.clone();
                                        let has_branch = !row_branch.is_empty();
                                        move |e: web_sys::DragEvent| {
                                            if on_branch_drop.is_some() && has_branch && carries_branch(&e) {
                                                e.prevent_default();
                                                if side_over.get_untracked().as_deref() != Some(hash.as_str()) {
                                                    side_over.set(Some(hash.clone()));
                                                }
                                            }
                                        }
                                    }
                                    on:dragleave=move |_| side_over.set(None)
                                    on:drop={
                                        let target = row_branch.clone();
                                        move |e: web_sys::DragEvent| {
                                            side_over.set(None);
                                            let (Some(cb), false) = (on_branch_drop, target.is_empty()) else {
                                                return;
                                            };
                                            let source = e
                                                .data_transfer()
                                                .and_then(|dt| dt.get_data("application/x-arka-branch").ok())
                                                .unwrap_or_default();
                                            if !source.is_empty() {
                                                e.prevent_default();
                                                cb.run((source, target.clone(), f64::from(e.client_x()), f64::from(e.client_y())));
                                            }
                                        }
                                    }
                                    on:mousedown=move |e: web_sys::MouseEvent| {
                                        // #367: Shift+clic no selecciona texto de las filas.
                                        if e.shift_key() && on_multi.is_some() {
                                            e.prevent_default();
                                        }
                                    }
                                    on:click=move |e: web_sys::MouseEvent| {
                                        let mode = ClickMode::from_modifiers(e.shift_key(), e.ctrl_key(), e.meta_key());
                                        if let Some(cb) = on_multi {
                                            cb.run(MultiEvent::Click(hash.clone(), mode));
                                            if mode != ClickMode::Replace {
                                                return;
                                            }
                                        }
                                        on_select.run(hash.clone());
                                        on_open.run(hash.clone());
                                    }
                                    on:contextmenu=move |e: web_sys::MouseEvent| {
                                        e.prevent_default();
                                        // #367: el clic derecho dentro de la selección múltiple la conserva.
                                        if !in_multi(&hash_ctx) {
                                            on_select.run(hash_ctx.clone());
                                        }
                                        on_context.run((
                                            hash_ctx.clone(),
                                            f64::from(e.client_x()),
                                            f64::from(e.client_y()),
                                        ));
                                    }
                                >
                                    {move || {
                                        let w = refs_width.get();
                                        // #269: en ventanas estrechas, chips al inicio del mensaje.
                                        let inline = refs_chips.get()
                                            && (row_refs.iter().any(|rf| rf.kind != RefKind::Head)
                                                || !row_worktrees.is_empty());
                                        (w > 0.0 || inline).then(|| {
                                            let mut chips: Vec<AnyView> = row_refs
                                                .iter()
                                                .filter(|rf| rf.kind != RefKind::Head)
                                                .map(|rf| ref_chip(rf, &refs_color))
                                                .collect();
                                            chips.extend(row_worktrees.iter().map(|w| {
                                                let color = worktree_color(w.color);
                                                let label = w
                                                    .branch
                                                    .clone()
                                                    .unwrap_or_else(|| basename(&w.path).to_string());
                                                view! {
                                                    <span
                                                        class="ref worktree"
                                                        style=format!("color: {color}; border-color: {color}")
                                                        title=tf("commit_graph.worktree", &[("path", w.path.clone())])
                                                    >
                                                        <span class="worktree-dot" style=format!("background: {color}")></span>
                                                        {if w.is_main { "⌂ " } else { "" }}
                                                        {label}
                                                    </span>
                                                }
                                                .into_any()
                                            }));
                                            let total = chips.len();
                                            let all = row_refs
                                                .iter()
                                                .map(|r| r.name.clone())
                                                .chain(row_worktrees.iter().filter_map(|w| w.branch.clone()))
                                                .collect::<Vec<_>>()
                                                .join(", ");
                                            let first = chips.into_iter().next();
                                            let source = drag_source.clone();
                                            let color = drag_color.clone();
                                            let draggable = source.is_some() && on_ref_drop.is_some();
                                            let start = move |e: web_sys::PointerEvent| {
                                                if e.button() != 0 {
                                                    return;
                                                }
                                                let Some(source) = source.clone() else { return };
                                                if on_ref_drop.is_none() {
                                                    return;
                                                }
                                                if let Some(el) = e
                                                    .current_target()
                                                    .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                                                {
                                                    let _ = el.set_pointer_capture(e.pointer_id());
                                                }
                                                let p = (f64::from(e.client_x()), f64::from(e.client_y()));
                                                ref_drag.set(Some(RefDrag {
                                                    source,
                                                    color: color.clone(),
                                                    start: p,
                                                    pos: p,
                                                    active: false,
                                                    over: None,
                                                }));
                                            };
                                            let drag_move = move |e: web_sys::PointerEvent| {
                                                if ref_drag.with_untracked(Option::is_none) {
                                                    return;
                                                }
                                                let p = (f64::from(e.client_x()), f64::from(e.client_y()));
                                                ref_drag.update(|d| {
                                                    let Some(d) = d else { return };
                                                    d.pos = p;
                                                    if !d.active
                                                        && (p.0 - d.start.0).hypot(p.1 - d.start.1) >= DRAG_THRESHOLD
                                                    {
                                                        d.active = true;
                                                    }
                                                    if d.active {
                                                        d.over = drop_target_at(p.0, p.1);
                                                    }
                                                });
                                            };
                                            let finish = move |e: web_sys::PointerEvent, commit: bool| {
                                                if let Some(el) = e
                                                    .current_target()
                                                    .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                                                {
                                                    let _ = el.release_pointer_capture(e.pointer_id());
                                                }
                                                let Some(d) = ref_drag.get_untracked() else { return };
                                                ref_drag.set(None);
                                                if !d.active {
                                                    return;
                                                }
                                                swallow_click.set_value(true);
                                                if !commit {
                                                    return;
                                                }
                                                if let (Some(target), Some(cb)) = (d.over, on_ref_drop)
                                                    && !drop_options(&d.source, &target, None).is_empty()
                                                {
                                                    cb.run((d.source, target, d.pos.0, d.pos.1));
                                                }
                                            };
                                            view! {
                                                <div
                                                    class=match (draggable, inline) {
                                                        (true, true) => "graph-refs-cell inline draggable",
                                                        (true, false) => "graph-refs-cell draggable",
                                                        (false, true) => "graph-refs-cell inline",
                                                        (false, false) => "graph-refs-cell",
                                                    }
                                                    style=if inline { String::new() } else { format!("width: {w}px") }
                                                    title=if draggable {
                                                        format!("{all}\n{}", t("graph.drag_ref_hint"))
                                                    } else {
                                                        all
                                                    }
                                                    on:pointerdown=start
                                                    on:pointermove=drag_move
                                                    on:pointerup=move |e| finish(e, true)
                                                    on:pointercancel=move |e| finish(e, false)
                                                    on:click=move |e: web_sys::MouseEvent| {
                                                        if swallow_click.get_value() {
                                                            swallow_click.set_value(false);
                                                            e.stop_propagation();
                                                            e.prevent_default();
                                                        }
                                                    }
                                                >
                                                    {first}
                                                    {(total > 1).then(|| view! {
                                                        <span class="ref-more">{format!("+{}", total - 1)}</span>
                                                    })}
                                                    {(total > 0 && !inline).then(|| view! {
                                                        <span class="graph-ref-line" style=format!("background: {refs_color}")></span>
                                                    })}
                                                </div>
                                            }
                                        })
                                    }}
                                    <span class="summary ellipsis">
                                        // #364: stashes creados sobre este commit.
                                        {move || {
                                            stashes.with(|m| m.get(&hash_stash).cloned()).map(|list| {
                                                list.into_iter()
                                                    .map(|stash| {
                                                        let commit = stash.commit.clone();
                                                        let label = stash_ref(&stash);
                                                        let title = format!("{label} · {}", stash.message);
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class="graph-stash-chip"
                                                                title=title.clone()
                                                                aria-label=title
                                                                on:click=move |e: web_sys::MouseEvent| {
                                                                    e.stop_propagation();
                                                                    if let Some(cb) = on_stash {
                                                                        cb.run(commit.clone());
                                                                    }
                                                                }
                                                            >
                                                                <Icon name="stash-save" tone=Tone::Stash />
                                                                <span class="mono">{label}</span>
                                                            </button>
                                                        }
                                                    })
                                                    .collect_view()
                                            })
                                        }}
                                        {
                                            let sig_hash = hash_sig;
                                            move || {
                                                if !store.signature_badges.get() {
                                                    return None;
                                                }
                                                signatures
                                                    .with(|m| m.get(&sig_hash).cloned())
                                                    .map(|sig| view! { <SignatureBadge signature=sig /> })
                                            }
                                        }
                                        {move || {
                                            (row_unpushed && columns.with(|c| c.show_badges))
                                                .then(|| {
                                                    view! {
                                                        <span
                                                            class="pill-unpushed"
                                                            title=move || t("commit_graph.unpushed_hint")
                                                        >
                                                            {move || t("commit_graph.unpushed")}
                                                        </span>
                                                    }
                                                })
                                        }}
                                        {move || {
                                            (row_remote && columns.with(|c| c.show_badges))
                                                .then(|| {
                                                    view! {
                                                        <span
                                                            class="pill-remote"
                                                            title=move || t("commit_graph.remote_only_hint")
                                                        >
                                                            {move || t("commit_graph.remote_only")}
                                                        </span>
                                                    }
                                                })
                                        }}
                                        {summary}
                                    </span>
                                    {move || {
                                        let c = columns.get();
                                        if !meta.get().author {
                                            return ().into_any();
                                        }
                                        let content = match c.author_mode {
                                            GraphAuthorModeDto::AvatarOnly => {
                                                view! {
                                                    <Avatar
                                                        name=author_name.clone()
                                                        email=author_email.clone()
                                                    />
                                                }
                                                    .into_any()
                                            }
                                            _ => {
                                                view! {
                                                    <Avatar
                                                        name=author_name.clone()
                                                        email=author_email.clone()
                                                    />
                                                    <span
                                                        class="meta ellipsis author-name"
                                                        style="flex: 1; min-width: 0"
                                                    >
                                                        {author_name.clone()}
                                                    </span>
                                                }
                                                    .into_any()
                                            }
                                        };
                                        view! {
                                            <div
                                                style=format!(
                                                    "flex: none; width: {}px; min-width: 0; display: flex; align-items: center; gap: 6px; padding-left: 7px; overflow: hidden;",
                                                    c.author_width,
                                                )
                                            >
                                                {content}
                                            </div>
                                        }
                                            .into_any()
                                    }}
                                    {move || {
                                        let c = columns.get();
                                        if !meta.get().date {
                                            return ().into_any();
                                        }
                                        let text = if c.relative_date {
                                            date_relative.clone()
                                        } else {
                                            date_absolute.clone()
                                        };
                                        view! {
                                            <span
                                                class="meta"
                                                style=format!(
                                                    "flex: none; width: {}px; padding-left: 7px; text-align: right",
                                                    c.date_width,
                                                )
                                                title=date_title.clone()
                                            >
                                                {text}
                                            </span>
                                        }
                                            .into_any()
                                    }}
                                    {move || {
                                        let c = columns.get();
                                        if !meta.get().hash {
                                            return ().into_any();
                                        }
                                        view! {
                                            <span
                                                class="meta mono hash"
                                                style=format!(
                                                    "flex: none; width: {}px; padding-left: 7px",
                                                    c.hash_width,
                                                )
                                            >
                                                {short_hash.clone()}
                                            </span>
                                        }
                                            .into_any()
                                    }}
                                    {avatar}
                                </div>
                            }
                            .into_any()
                        }
                    />
                </div>
            </div>
        </div>
    }
}
