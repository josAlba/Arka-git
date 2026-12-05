use std::collections::HashSet;

use arka_contract::{
    EdgeKind, GraphAuthorModeDto, GraphColumnsDto, GraphEdgeDto, GraphRowDto, RefKind, RefLabelDto,
    RefLocation,
};
use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use super::ui::Avatar;
use crate::format::{basename, lane_color, worktree_color};
use crate::gravatar::{
    avatar_cache_key, graph_node_avatar_size, graph_node_avatar_visible, gravatar_url,
};
use crate::i18n::{t, tf, ts};
use crate::store::Store;
use crate::util::{format_date, locale_string, relative_time};

const ROW: f64 = 30.0;
const LANE: f64 = 16.0;
const PAD: f64 = 12.0;
const OVERSCAN: usize = 12;
/// Filas antes del final en las que se pide la página siguiente (prefetch suave).
const PREFETCH_ROWS: f64 = 30.0;

/// #157: ancho total de la columna del grafo. `extra` se suma al calculado por carriles;
/// con el grafo oculto no se reserva nada.
fn graph_column_width(show_graph: bool, auto_width: f64, extra: u32) -> f64 {
    if show_graph {
        auto_width + f64::from(extra)
    } else {
        0.0
    }
}

/// #157: la columna de autor no existe en modo oculto.
fn author_column_visible(mode: GraphAuthorModeDto) -> bool {
    mode != GraphAuthorModeDto::Hidden
}

fn x(lane: u32) -> f64 {
    PAD + f64::from(lane) * LANE
}

fn edge_color(e: &GraphEdgeDto) -> String {
    lane_color(i64::from(if e.kind == EdgeKind::Merge {
        e.to
    } else {
        e.from
    }))
}

fn edge_path(e: &GraphEdgeDto, y1: f64, y2: f64) -> String {
    if e.from == e.to {
        format!("M{} {y1} L{} {y2}", x(e.from), x(e.to))
    } else {
        format!(
            "M{} {y1} C{} {}, {} {}, {} {y2}",
            x(e.from),
            x(e.from),
            y1 + ROW * 0.6,
            x(e.to),
            y2 - ROW * 0.6,
            x(e.to)
        )
    }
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
) -> impl IntoView {
    let scroller = NodeRef::<Div>::new();
    let scroll_top = RwSignal::new(0.0f64);
    let height = RwSignal::new(600.0f64);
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
        let target = el.clone();
        let cb = Closure::<dyn FnMut()>::new(move || {
            height.try_set(f64::from(target.client_height()));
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
    Effect::new(move |_| {
        let Some(hash) = selected.get() else {
            return;
        };
        let Some(el) = scroller.get() else {
            return;
        };
        let Some(idx) = rows.with(|rows| rows.iter().position(|r| r.hash == hash)) else {
            return;
        };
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
    let auto_graph_width = Memo::new(move |_| PAD * 2.0 + f64::from(max_width.get().max(1)) * LANE);
    let graph_width = Memo::new(move |_| {
        let columns = columns.get();
        graph_column_width(
            columns.show_graph,
            auto_graph_width.get(),
            columns.graph_width,
        )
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

    let on_scroll = move |_| {
        let Some(el) = scroller.get_untracked() else {
            return;
        };
        let st = f64::from(el.scroll_top());
        scroll_top.set(st);
        if st + f64::from(el.client_height()) > f64::from(el.scroll_height()) - ROW * PREFETCH_ROWS
        {
            on_end_reached.run(());
        }
    };

    let on_key = move |e: web_sys::KeyboardEvent| {
        let key = e.key();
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
            if matches!(key.as_str(), "Enter" | " ") {
                on_open.run(hash.clone());
            }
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

    let svg = move || {
        if !columns.with(|c| c.show_graph) {
            return ().into_any();
        }
        let (first, last) = range.get();
        let gw = graph_width.get();
        rows.with(|rows| {
            let visible = &rows[first..last];
            let mut edges = Vec::new();
            for (i, r) in visible.iter().enumerate() {
                let y1 = i as f64 * ROW + ROW / 2.0;
                let y2 = y1 + ROW;
                let opacity = if r.remote_only { "0.5" } else { "1" };
                for e in &r.edges {
                    edges.push(view! {
                        <path d=edge_path(e, y1, y2) stroke=edge_color(e) stroke-width="2" fill="none" opacity=opacity />
                    });
                }
            }
            if first > 0 {
                let y2 = ROW / 2.0;
                let y1 = y2 - ROW;
                for e in &rows[first - 1].edges {
                    edges.push(view! {
                        <path d=edge_path(e, y1, y2) stroke=edge_color(e) stroke-width="2" fill="none" opacity="1" />
                    });
                }
            }
            let nodes = visible
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let cy = i as f64 * ROW + ROW / 2.0;
                    let color = lane_color(i64::from(r.color));
                    let cx = x(r.lane);
                    if r.unpushed {
                        view! {
                            <circle
                                cx=cx
                                cy=cy
                                r="6"
                                fill="var(--bg-0)"
                                stroke=color
                                stroke-width="2.5"
                                stroke-dasharray="3 2"
                                opacity="1"
                            />
                        }
                        .into_any()
                    } else {
                        let radius = if r.parents.len() > 1 { "4" } else { "6" };
                        let opacity = if r.remote_only { "0.55" } else { "1" };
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
            view! {
                <svg
                    width=gw
                    height=(last - first + 1) as f64 * ROW
                    style=format!("position: absolute; top: {}px; left: 0; pointer-events: none; z-index: 1", first as f64 * ROW)
                    aria-hidden="true"
                >
                    {edges}
                    {nodes}
                </svg>
            }
            .into_any()
        })
    };

    let visible_rows = move || {
        let (first, last) = range.get();
        rows.with(|rows| {
            rows[first..last]
                .iter()
                .cloned()
                .enumerate()
                .map(|(i, r)| (first + i, r))
                .collect::<Vec<_>>()
        })
    };

    // #157: cabecera fija, fuera del scroller, con los mismos anchos que las filas.
    let header = move || {
        let c = columns.get();
        let label_style = "display: flex; align-items: center; color: var(--fg-2); font-size: 10px; text-transform: uppercase; letter-spacing: 0.04em; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;";
        view! {
            <div
                class="graph-columns-header"
                style="display: flex; align-items: stretch; flex: none; height: 26px; gap: 0; padding-right: 12px; border-bottom: 1px solid var(--border); background: var(--bg-1); user-select: none; position: relative; z-index: 2;"
            >
                {if c.show_graph {
                    let graph_label = label_style.to_string();
                    view! {
                        <div
                            style=format!(
                                "position: relative; flex: none; width: {}px; padding-left: 8px; {}",
                                graph_width.get(),
                                graph_label,
                            )
                        >
                            {t("graph.column_graph")}
                            <ColumnResizer
                                value=graph_value
                                min=0
                                max=600
                                default_value=GraphColumnsDto::default().graph_width
                                label=graph_resize_label
                                on_change=set_graph_width
                            />
                        </div>
                    }
                        .into_any()
                } else {
                    ().into_any()
                }}
                <div
                    style=format!(
                        "flex: 1; min-width: 0; padding-left: 8px; {}",
                        label_style,
                    )
                >
                    {t("graph.column_message")}
                </div>
                {if author_column_visible(c.author_mode) {
                    let author_label = label_style.to_string();
                    view! {
                        <div
                            style=format!(
                                "position: relative; flex: none; width: {}px; padding-left: 7px; {}",
                                c.author_width,
                                author_label,
                            )
                        >
                            {t("graph.column_author")}
                            <ColumnResizer
                                value=author_value
                                min=48
                                max=320
                                default_value=GraphColumnsDto::default().author_width
                                label=author_resize_label
                                on_change=set_author_width
                            />
                        </div>
                    }
                        .into_any()
                } else {
                    ().into_any()
                }}
                {if c.show_date {
                    let date_label = label_style.to_string();
                    view! {
                        <div
                            style=format!(
                                "position: relative; flex: none; width: {}px; padding-left: 7px; justify-content: flex-end; {}",
                                c.date_width,
                                date_label,
                            )
                        >
                            {t("graph.column_date")}
                            <ColumnResizer
                                value=date_value
                                min=64
                                max=240
                                default_value=GraphColumnsDto::default().date_width
                                label=date_resize_label
                                on_change=set_date_width
                            />
                        </div>
                    }
                        .into_any()
                } else {
                    ().into_any()
                }}
                {if c.show_hash {
                    let hash_label = label_style.to_string();
                    view! {
                        <div
                            style=format!(
                                "position: relative; flex: none; width: {}px; padding-left: 7px; {}",
                                c.hash_width,
                                hash_label,
                            )
                        >
                            {t("graph.column_hash")}
                            <ColumnResizer
                                value=hash_value
                                min=48
                                max=140
                                default_value=GraphColumnsDto::default().hash_width
                                label=hash_resize_label
                                on_change=set_hash_width
                            />
                        </div>
                    }
                        .into_any()
                } else {
                    ().into_any()
                }}
            </div>
        }
    };

    view! {
        <div style="flex: 1; min-height: 0; min-width: 0; display: flex; flex-direction: column">
            {header}
            <div
                class="graph-scroll"
                node_ref=scroller
                on:scroll=on_scroll
                tabindex="0"
                on:keydown=on_key
                role="listbox"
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
                    <For
                        each=visible_rows
                        key=|(i, r)| (*i, r.hash.clone())
                        children=move |(idx, r)| {
                            let hash = r.hash.clone();
                            let hash_sel = r.hash.clone();
                            let hash_aria = r.hash.clone();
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
                            let avatar_size = graph_node_avatar_size(r.parents.len());
                            let avatar_left = x(r.lane) - f64::from(avatar_size) / 2.0;
                            let avatar_top = ROW / 2.0 - f64::from(avatar_size) / 2.0;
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
                                let url = gravatar_url(&avatar_email, avatar_size)?;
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
                            view! {
                                <div
                                    id=row_id
                                    role="option"
                                    aria-selected=move || {
                                        if selected.with(|s| s.as_deref() == Some(hash_aria.as_str())) {
                                            "true"
                                        } else {
                                            "false"
                                        }
                                    }
                                    class=move || {
                                        let sel = selected.with(|s| s.as_deref() == Some(hash_sel.as_str()));
                                        format!(
                                            "graph-row {} {}",
                                            if sel { "selected" } else { "" },
                                            if remote_only { "remote-only" } else { "" },
                                        )
                                    }
                                    style=move || {
                                        format!(
                                            "top: {}px; padding-left: {}px; gap: 0",
                                            idx as f64 * ROW,
                                            graph_width.get(),
                                        )
                                    }
                                    on:click=move |_| {
                                        on_select.run(hash.clone());
                                        on_open.run(hash.clone());
                                    }
                                    on:contextmenu=move |e: web_sys::MouseEvent| {
                                        e.prevent_default();
                                        on_select.run(hash_ctx.clone());
                                        on_context.run((
                                            hash_ctx.clone(),
                                            f64::from(e.client_x()),
                                            f64::from(e.client_y()),
                                        ));
                                    }
                                >
                                    <span class="summary ellipsis">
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
                                        {move || {
                                            columns
                                                .with(|c| c.show_refs)
                                                .then(|| {
                                                    view! {
                                                        {row_refs
                                                            .iter()
                                                            .map(|rf| ref_chip(rf, &refs_color))
                                                            .collect_view()}
                                                        {row_worktrees
                                                            .iter()
                                                            .map(|w| {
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
                                                                        <span
                                                                            class="worktree-dot"
                                                                            style=format!("background: {color}")
                                                                        ></span>
                                                                        {if w.is_main { "⌂ " } else { "" }}
                                                                        {label}
                                                                    </span>
                                                                }
                                                            })
                                                            .collect_view()}
                                                    }
                                                })
                                        }}
                                        {summary}
                                    </span>
                                    {move || {
                                        let c = columns.get();
                                        if !author_column_visible(c.author_mode) {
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
                                        if !c.show_date {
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
                                        if !c.show_hash {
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
                        }
                    />
                </div>
            </div>
        </div>
    }
}
