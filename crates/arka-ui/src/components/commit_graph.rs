use arka_contract::{EdgeKind, GraphEdgeDto, GraphRowDto, RefKind, RefLabelDto, RefLocation};
use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use super::ui::Avatar;
use crate::format::{basename, lane_color, worktree_color};
use crate::i18n::{t, tf, ts};
use crate::util::{locale_string, relative_time};

const ROW: f64 = 30.0;
const LANE: f64 = 16.0;
const PAD: f64 = 12.0;
const OVERSCAN: usize = 12;
/// Filas antes del final en las que se pide la página siguiente (prefetch suave).
const PREFETCH_ROWS: f64 = 30.0;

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

/// Grafo virtualizado (F-02.1): una capa SVG para el tramo visible + filas HTML.
#[component]
pub fn CommitGraph(
    #[prop(into)] rows: Signal<Vec<GraphRowDto>>,
    /// Máximo de carriles de lo cargado; lo mantiene la vista al anexar páginas.
    #[prop(into)]
    max_width: Signal<u32>,
    #[prop(into)] selected: Signal<Option<String>>,
    #[prop(into)] on_select: Callback<String>,
    #[prop(into)] on_context: Callback<(String, f64, f64)>,
    #[prop(into)] on_end_reached: Callback<()>,
) -> impl IntoView {
    let scroller = NodeRef::<Div>::new();
    let scroll_top = RwSignal::new(0.0f64);
    let height = RwSignal::new(600.0f64);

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

    // O(1) por página: la vista acumula el ancho máximo, no se re-escanea el historial.
    let graph_width = Memo::new(move |_| PAD * 2.0 + f64::from(max_width.get().max(1)) * LANE);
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
            on_select.run(hash);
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

    let svg = move || {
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

    view! {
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
                        let refs = r.refs.iter().map(|rf| ref_chip(rf, &color)).collect_view();
                        let worktrees = r
                            .worktrees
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
                            .collect_view();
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
                                    format!("top: {}px; padding-left: {}px", idx as f64 * ROW, graph_width.get())
                                }
                                on:click=move |_| on_select.run(hash.clone())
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
                                    {r
                                        .unpushed
                                        .then(|| {
                                            view! {
                                                <span
                                                    class="pill-unpushed"
                                                    title=move || t("commit_graph.unpushed_hint")
                                                >
                                                    {move || t("commit_graph.unpushed")}
                                                </span>
                                            }
                                        })}
                                    {r
                                        .remote_only
                                        .then(|| {
                                            view! {
                                                <span
                                                    class="pill-remote"
                                                    title=move || t("commit_graph.remote_only_hint")
                                                >
                                                    {move || t("commit_graph.remote_only")}
                                                </span>
                                            }
                                        })}
                                    {refs}
                                    {worktrees}
                                    {r.summary.clone()}
                                </span>
                                <Avatar name=r.author_name.clone() email=r.author_email.clone() />
                                <span class="meta ellipsis author-name" style="width: 120px">
                                    {r.author_name.clone()}
                                </span>
                                <span class="meta" style="width: 96px; text-align: right" title=locale_string(&r.date)>
                                    {relative_time(&r.date)}
                                </span>
                                <span class="meta mono hash" style="width: 60px">
                                    {r.short_hash.clone()}
                                </span>
                            </div>
                        }
                    }
                />
            </div>
        </div>
    }
}
