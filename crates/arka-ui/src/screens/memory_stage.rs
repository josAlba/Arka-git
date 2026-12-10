//! F-21.4: escenario animado de la memoria. Pinta el grafo de `memory_graph` y lo mueve
//! con una línea de tiempo: en directo sigue el progreso real del indexador y, en reposo,
//! permite repetir la indexación con reproducción, velocidad y arrastre.

use std::time::Duration;

use arka_contract::MemoryStatusDto;
use leptos::prelude::*;

use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::memory_graph::{
    self, GUTTER, GraphNode, Lane, MemoryGraph, NodeKind, NodeState, RIGHT_PAD, Viewport, WIDTH,
};

/// Paso del reloj de animación.
const TICK_MS: u64 = 33;
const SPEEDS: [f64; 3] = [1.0, 2.0, 4.0];

fn reduced_motion() -> bool {
    web_sys::window()
        .and_then(|w| {
            w.match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
        })
        .is_some_and(|m| m.matches())
}

/// Estado compartido de la línea de tiempo (el feed de actividad lo lee también).
#[derive(Clone, Copy)]
pub struct Timeline {
    pub t: RwSignal<f64>,
    pub playing: RwSignal<bool>,
    pub speed: RwSignal<usize>,
}

impl Timeline {
    pub fn new() -> Self {
        let reduced = reduced_motion();
        Self {
            // Al entrar se repite la indexación una vez (salvo movimiento reducido).
            t: RwSignal::new(if reduced { 1.0 } else { 0.0 }),
            playing: RwSignal::new(!reduced),
            speed: RwSignal::new(1),
        }
    }
}

/// Avanza la línea de tiempo: en directo persigue el progreso, en repetición avanza
/// según la velocidad.
pub fn drive(timeline: Timeline, status: Signal<Option<MemoryStatusDto>>) {
    let was_running = StoredValue::new(false);
    Effect::new(move |_| {
        let handle = set_interval_with_handle(
            move || {
                let dt = TICK_MS as f64 / 1000.0;
                let running = status.with_untracked(|s| s.as_ref().is_some_and(|s| s.running));
                if running {
                    was_running.set_value(true);
                    timeline.playing.set(false);
                    let target =
                        status.with_untracked(|s| s.as_ref().map_or(1.0, memory_graph::live_t));
                    let now = timeline.t.get_untracked();
                    let next = memory_graph::ease_towards(now, target, dt);
                    if (next - now).abs() > 1e-5 {
                        timeline.t.set(next);
                    }
                    return;
                }
                if was_running.get_value() {
                    // Terminó en directo: completa lo que falte con una repetición rápida.
                    was_running.set_value(false);
                    timeline.speed.set(2);
                    timeline.playing.set(true);
                }
                if timeline.playing.get_untracked() {
                    let speed = SPEEDS[timeline.speed.get_untracked().min(SPEEDS.len() - 1)];
                    let next =
                        timeline.t.get_untracked() + dt * speed / memory_graph::REPLAY_SECONDS;
                    if next >= 1.0 {
                        timeline.t.set(1.0);
                        timeline.playing.set(false);
                    } else {
                        timeline.t.set(next);
                    }
                }
            },
            Duration::from_millis(TICK_MS),
        )
        .ok();
        on_cleanup(move || {
            if let Some(handle) = handle {
                handle.clear();
            }
        });
    });
}

fn short(label: &str, max: usize) -> String {
    if label.chars().count() <= max {
        label.to_string()
    } else {
        let cut: String = label.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

fn lane_label(lane: Lane) -> String {
    match lane {
        Lane::Orchestrate => t("memory.lane.orchestrate"),
        Lane::Scan => t("memory.lane.scan"),
        Lane::Extract => t("memory.lane.extract"),
        Lane::Link => t("memory.lane.link"),
        Lane::Test => t("memory.lane.test"),
        Lane::Persist => t("memory.lane.persist"),
    }
}

fn kind_label(kind: NodeKind) -> String {
    match kind {
        NodeKind::Root => t("memory.kind.root"),
        NodeKind::Module => t("memory.kind.module"),
        NodeKind::Symbol => t("memory.kind.symbol"),
        NodeKind::Hub => t("memory.kind.hub"),
        NodeKind::Test => t("memory.kind.test"),
        NodeKind::Store => t("memory.kind.store"),
        NodeKind::Mcp => t("memory.kind.mcp"),
    }
}

/// Forma del nodo según su tipo.
fn shape(node: &GraphNode) -> AnyView {
    match node.kind {
        NodeKind::Root => view! { <circle class="mg-shape" r="9"></circle> }.into_any(),
        NodeKind::Module => view! { <circle class="mg-shape" r="5.5"></circle> }.into_any(),
        NodeKind::Symbol => view! { <circle class="mg-shape" r="3.2"></circle> }.into_any(),
        NodeKind::Test => view! { <circle class="mg-shape" r="3.6"></circle> }.into_any(),
        NodeKind::Hub => {
            // Rombo como polígono centrado: un `transform` CSS en `.mg-shape` anularía un rotate().
            view! { <polygon class="mg-shape" points="0,-8 8,0 0,8 -8,0"></polygon> }.into_any()
        }
        NodeKind::Store => {
            view! { <rect class="mg-shape" x="-16" y="-9" width="32" height="18" rx="5"></rect> }
                .into_any()
        }
        NodeKind::Mcp => {
            view! { <rect class="mg-shape" x="-11" y="-11" width="22" height="22" rx="11"></rect> }
                .into_any()
        }
    }
}

/// Etiqueta visible junto al nodo (solo para los tipos que la llevan).
/// `stagger` baja la etiqueta una línea para que no choque con la del vecino.
fn caption(node: &GraphNode, stagger: bool) -> Option<AnyView> {
    let label = node.label.clone()?;
    let (text, x, y, anchor) = match node.kind {
        NodeKind::Root => (short(&label, 32), 16.0, 4.0, "start"),
        NodeKind::Module => (short(&label, 12), 0.0, -12.0, "middle"),
        NodeKind::Hub => (
            short(&label, 14),
            0.0,
            if stagger { 34.0 } else { 22.0 },
            "middle",
        ),
        NodeKind::Store => (label, 0.0, 26.0, "middle"),
        NodeKind::Mcp => (label, 0.0, 26.0, "middle"),
        NodeKind::Symbol | NodeKind::Test => return None,
    };
    Some(
        view! {
            <text class="mg-caption" x=x y=y text-anchor=anchor>
                {text}
            </text>
        }
        .into_any(),
    )
}

/// Tamaño en píxeles del dibujo dentro del SVG (`meet` deja bandas a los lados).
fn content_size(e: &web_sys::MouseEvent, view: Viewport) -> Option<(f64, f64)> {
    use wasm_bindgen::JsCast;
    let el = e.current_target()?.dyn_into::<web_sys::Element>().ok()?;
    let rect = el.get_bounding_client_rect();
    let (vw, vh) = view.size();
    let scale = (rect.width() / vw).min(rect.height() / vh);
    (scale > 0.0).then_some((vw * scale, vh * scale))
}

/// Posición del cursor como fracción (0..=1) del dibujo visible.
fn canvas_fraction(e: &web_sys::MouseEvent, view: Viewport) -> Option<(f64, f64)> {
    use wasm_bindgen::JsCast;
    let el = e.current_target()?.dyn_into::<web_sys::Element>().ok()?;
    let rect = el.get_bounding_client_rect();
    let (w, h) = content_size(e, view)?;
    let left = rect.left() + (rect.width() - w) / 2.0;
    let top = rect.top() + (rect.height() - h) / 2.0;
    Some((
        ((f64::from(e.client_x()) - left) / w).clamp(0.0, 1.0),
        ((f64::from(e.client_y()) - top) / h).clamp(0.0, 1.0),
    ))
}

#[component]
pub fn MemoryStage(
    graph: Memo<MemoryGraph>,
    timeline: Timeline,
    status: Signal<Option<MemoryStatusDto>>,
    #[prop(into)] on_select: Callback<String>,
    /// Pulsar un módulo: muestra su sitio en el repo map.
    #[prop(into)]
    on_module: Callback<String>,
    /// Estado vacío: lanza la primera indexación.
    #[prop(into)]
    on_index: Callback<()>,
) -> impl IntoView {
    let t_sig = timeline.t;
    let selected = RwSignal::new(None::<usize>);
    // Zoom y desplazamiento del lienzo, y modo «en grande» (modal a pantalla completa).
    let viewport = RwSignal::new(Viewport::default());
    let expanded = RwSignal::new(false);
    // Último punto del arrastre y si hubo movimiento (para no tomarlo como clic en un nodo).
    let drag = StoredValue::new(None::<(f64, f64)>);
    let dragged = StoredValue::new(false);
    let escape = window_event_listener(leptos::ev::keydown, move |e: web_sys::KeyboardEvent| {
        if e.key() == "Escape" && expanded.get_untracked() {
            expanded.set(false);
        }
    });
    on_cleanup(move || escape.remove());
    let running = Memo::new(move |_| status.with(|s| s.as_ref().is_some_and(|s| s.running)));
    let current_file = Memo::new(move |_| {
        status.with(|s| {
            s.as_ref()
                .filter(|s| s.running)
                .and_then(|s| s.message.clone())
        })
    });
    // Módulo en el que está entrando el indexador ahora mismo.
    let focus = Memo::new(move |_| {
        let file = current_file.get()?;
        graph.with(|g| memory_graph::module_for_file(g, &file))
    });
    let lane_now = Memo::new(move |_| {
        let t = t_sig.get();
        (t < 1.0).then(|| memory_graph::current_lane(t))
    });

    let toggle = move |_| {
        if running.get_untracked() {
            return;
        }
        if timeline.playing.get_untracked() {
            timeline.playing.set(false);
        } else {
            if t_sig.get_untracked() >= 1.0 {
                t_sig.set(0.0);
            }
            timeline.playing.set(true);
        }
    };
    let restart = move |_| {
        if running.get_untracked() {
            return;
        }
        t_sig.set(0.0);
        timeline.playing.set(true);
    };
    let cycle_speed = move |_| timeline.speed.update(|s| *s = (*s + 1) % SPEEDS.len());

    let counters = move || {
        let t = t_sig.get();
        let (active, done) = graph.with(|g| memory_graph::activity(g, t));
        let (linked, _) = graph.with(|g| memory_graph::lane_count(g, Lane::Link, t));
        tf(
            "memory.stage_counters",
            &[
                ("active", active.to_string()),
                ("done", done.to_string()),
                ("edges", linked.to_string()),
            ],
        )
    };

    let lanes = move || {
        Lane::ALL
            .into_iter()
            .map(|lane| {
                let y = lane.y();
                let count = move || {
                    let (done, total) =
                        graph.with(|g| memory_graph::lane_count(g, lane, t_sig.get()));
                    format!("{done} / {total}")
                };
                let class = move || {
                    let t = t_sig.get();
                    let (start, _) = lane.window();
                    if lane_now.get() == Some(lane) {
                        "mg-lane current"
                    } else if t >= start {
                        "mg-lane reached"
                    } else {
                        "mg-lane"
                    }
                };
                view! {
                    <g class=class>
                        <rect
                            class="mg-band"
                            x="0"
                            y=y - 30.0
                            width=WIDTH
                            height="60"
                            rx="8"
                        ></rect>
                        <line class="mg-rail" x1=GUTTER - 8.0 x2=WIDTH - RIGHT_PAD y1=y y2=y></line>
                        <text class="mg-lane-name" x="10" y=y - 4.0>
                            {format!("{:02} ", lane.index())}
                            {move || lane_label(lane)}
                        </text>
                        <text class="mg-lane-count" x="10" y=y + 12.0>
                            {count}
                        </text>
                    </g>
                }
            })
            .collect_view()
    };

    let links = move || {
        let g = graph.get();
        g.links
            .iter()
            .map(|link| {
                let d = memory_graph::link_path(&g, link);
                let appear = link.appear;
                let state = Memo::new(move |_| memory_graph::node_state(appear, t_sig.get()));
                let comet_path = format!("path('{d}')");
                view! {
                    <path
                        class=move || format!("mg-link tree {}", state.get().class())
                        d=d
                        pathLength="1"
                    ></path>
                    <circle
                        class=move || {
                            if state.get() == NodeState::Active { "mg-comet on" } else { "mg-comet" }
                        }
                        r="2.6"
                        style=format!("offset-path: {comet_path}")
                    ></circle>
                }
            })
            .collect_view()
    };

    let nodes = move || {
        let g = graph.get();
        let mut hubs_seen = 0usize;
        g.nodes
            .iter()
            .enumerate()
            .map(|(i, node)| {
                let stagger = node.kind == NodeKind::Hub && {
                    hubs_seen += 1;
                    hubs_seen.is_multiple_of(2)
                };
                let appear = node.appear;
                let state = Memo::new(move |_| memory_graph::node_state(appear, t_sig.get()));
                let kind = node.kind;
                let symbol = node.symbol_id.clone();
                let module = (kind == NodeKind::Module)
                    .then(|| node.path.clone())
                    .flatten();
                let clickable = symbol.is_some() || module.is_some();
                let title = match (&node.label, &node.path) {
                    (Some(label), Some(path)) => {
                        format!("{} · {label}\n{path}", kind_label(kind))
                    }
                    (Some(label), None) => format!("{} · {label}", kind_label(kind)),
                    _ => kind_label(kind),
                };
                let class = move || {
                    let mut class = format!("mg-node {} {}", kind.class(), state.get().class());
                    if focus.get() == Some(i) {
                        class.push_str(" focus");
                    }
                    if clickable {
                        class.push_str(" clickable");
                    }
                    if selected.get() == Some(i) {
                        class.push_str(" selected");
                    }
                    class
                };
                let activate = move || {
                    if dragged.get_value() {
                        return;
                    }
                    if let Some(id) = symbol.clone() {
                        selected.set(Some(i));
                        on_select.run(id);
                    } else if let Some(path) = module.clone() {
                        selected.set(Some(i));
                        on_module.run(path);
                    }
                };
                let activate_key = activate.clone();
                let aria = clickable.then(|| title.clone());
                view! {
                    <g
                        class=class
                        transform=format!("translate({:.1} {:.1})", node.x, node.y)
                        role=clickable.then_some("button")
                        tabindex=clickable.then_some("0")
                        aria-label=aria
                        on:click=move |_| activate()
                        on:keydown=move |e| {
                            if e.key() == "Enter" || e.key() == " " {
                                e.prevent_default();
                                activate_key();
                            }
                        }
                    >
                        <title>{title}</title>
                        <circle class="mg-halo" r="14"></circle>
                        {shape(node)}
                        {caption(node, stagger)}
                    </g>
                }
            })
            .collect_view()
    };

    // Conector del último hallazgo con el borde derecho (hacia el feed de actividad).
    let exit = move || {
        let t = t_sig.get();
        graph.with(|g| {
            let last = memory_graph::feed(g, t, 1).into_iter().next()?;
            let node = &g.nodes[last];
            if memory_graph::node_state(node.appear, t) != NodeState::Active {
                return None;
            }
            let d = format!(
                "M{:.1} {:.1} C{:.1} {:.1} {:.1} {:.1} {:.1} {:.1}",
                node.x,
                node.y,
                node.x + 160.0,
                node.y,
                WIDTH - 140.0,
                12.0,
                WIDTH,
                12.0
            );
            Some(view! { <path class="mg-exit" d=d pathLength="1"></path> })
        })
    };

    let markers = move || {
        graph
            .get()
            .lanes
            .iter()
            .map(|row| row.lane.window().0)
            .skip(1)
            .map(|at| {
                view! { <span class="mg-tick lane" style=format!("left: {:.2}%", at * 100.0)></span> }
            })
            .chain(memory_graph::markers(&graph.get()).into_iter().map(|at| {
                view! { <span class="mg-tick" style=format!("left: {:.2}%", at * 100.0)></span> }
            }))
            .collect_view()
    };

    let empty = Memo::new(move |_| graph.with(MemoryGraph::is_empty));
    let empty_view = move || {
        let progress = status.with(|s| {
            s.as_ref()
                .filter(|s| s.running)
                .map(|s| s.progress.unwrap_or(0))
        });
        // Hay índice pero aún no ha llegado su repo map: no es «sin indexar».
        let indexed = status.with(|s| s.as_ref().is_some_and(|s| s.indexed_rev.is_some()));
        view! {
            <section class="memory-stage mg-empty" aria-label=move || t("memory.stage_title")>
                <div class="mg-empty-body">
                    <span class="mg-empty-icon">
                        <Icon name="memory" />
                    </span>
                    {match progress {
                        Some(p) => {
                            view! {
                                <h3>{move || t("memory.graph_indexing")}</h3>
                                <p class="muted">{move || t("memory.graph_indexing_hint")}</p>
                                <strong class="mg-empty-progress mono">{format!("{p} %")}</strong>
                            }
                                .into_any()
                        }
                        None if indexed => {
                            view! {
                                <h3>{move || t("memory.graph_loading")}</h3>
                                <p class="muted">{move || t("memory.graph_loading_hint")}</p>
                            }
                                .into_any()
                        }
                        None => {
                            view! {
                                <h3>{move || t("memory.graph_empty")}</h3>
                                <p class="muted">{move || t("memory.graph_empty_hint")}</p>
                                <button class="btn primary" on:click=move |_| on_index.run(())>
                                    <Icon name="refresh" />
                                    {move || t("memory.index_now")}
                                </button>
                            }
                                .into_any()
                        }
                    }}
                </div>
            </section>
        }
    };

    view! {
        <Show when=move || !empty.get() fallback=empty_view>
        {move || expanded.get().then(|| view! { <div class="mg-backdrop" on:click=move |_| expanded.set(false)></div> })}
        <section
            class=move || { if expanded.get() { "memory-stage expanded" } else { "memory-stage" } }
            aria-label=move || t("memory.stage_title")
            role=move || expanded.get().then_some("dialog")
            aria-modal=move || expanded.get().then_some("true")
        >
            <div class="mg-bar">
                <button
                    class="btn sm icon-only"
                    on:click=toggle
                    disabled=move || running.get()
                    aria-label=move || {
                        if timeline.playing.get() { t("memory.pause_replay") } else { t("memory.play_replay") }
                    }
                    title=move || {
                        if timeline.playing.get() { t("memory.pause_replay") } else { t("memory.play_replay") }
                    }
                >
                    {move || {
                        if timeline.playing.get() {
                            view! { <Icon name="pause" /> }.into_any()
                        } else {
                            view! { <Icon name="play" /> }.into_any()
                        }
                    }}
                </button>
                <div class="mg-scrub">
                    <div class="mg-track">
                        <span
                            class="mg-fill"
                            style=move || format!("width: {:.2}%", t_sig.get() * 100.0)
                        ></span>
                        {markers}
                        <span
                            class="mg-knob"
                            style=move || format!("left: {:.2}%", t_sig.get() * 100.0)
                        ></span>
                    </div>
                    <input
                        type="range"
                        min="0"
                        max="1000"
                        step="1"
                        aria-label=move || t("memory.timeline")
                        disabled=move || running.get()
                        prop:value=move || (t_sig.get() * 1000.0).round().to_string()
                        on:input=move |e| {
                            if let Ok(v) = event_target_value(&e).parse::<f64>() {
                                timeline.playing.set(false);
                                t_sig.set((v / 1000.0).clamp(0.0, 1.0));
                            }
                        }
                    />
                </div>
                <button
                    class="btn sm mg-speed"
                    on:click=cycle_speed
                    disabled=move || running.get()
                    title=move || t("memory.speed")
                >
                    {move || format!("{}×", SPEEDS[timeline.speed.get()])}
                </button>
                <button
                    class="btn sm icon-only"
                    on:click=restart
                    disabled=move || running.get()
                    aria-label=move || t("memory.restart_replay")
                    title=move || t("memory.restart_replay")
                >
                    <Icon name="rotate-ccw" />
                </button>
                <div class="mg-clock">
                    {move || {
                        if running.get() {
                            view! {
                                <span class="mg-live">
                                    <span class="mg-live-dot"></span>
                                    {move || t("memory.live")}
                                    <span class="mono">
                                        {move || format!("{:.0} %", t_sig.get() * 100.0)}
                                    </span>
                                </span>
                            }
                                .into_any()
                        } else {
                            view! {
                                <span class="mono">
                                    {move || {
                                        format!(
                                            "{} / {}",
                                            memory_graph::clock(t_sig.get()),
                                            memory_graph::clock(1.0),
                                        )
                                    }}
                                </span>
                            }
                                .into_any()
                        }
                    }}
                    <span class="muted">{counters}</span>
                </div>
            </div>

            <div class="mg-now" aria-live="polite">
                {move || {
                    let lane = lane_now.get();
                    match (current_file.get(), lane) {
                        (Some(file), _) => {
                            view! {
                                <span class="mg-now-lane">{move || t("memory.entering")}</span>
                                <span class="mono ellipsis">{file}</span>
                            }
                                .into_any()
                        }
                        (None, Some(lane)) => {
                            view! {
                                <span class="mg-now-lane">{move || lane_label(lane)}</span>
                                <span class="muted">{move || t("memory.replaying")}</span>
                            }
                                .into_any()
                        }
                        (None, None) => {
                            view! {
                                <span class="mg-now-lane done">{move || t("memory.stage_done")}</span>
                                <span class="muted">{move || t("memory.stage_hint")}</span>
                            }
                                .into_any()
                        }
                    }
                }}
            </div>

            <div class="mg-canvas">
                <div class="mg-zoom" role="toolbar" aria-label=move || t("memory.zoom")>
                    <button
                        class="btn sm icon-only"
                        on:click=move |_| viewport.update(|v| *v = v.zoom_at(1.4, 0.5, 0.5))
                        disabled=move || { viewport.get().zoom >= memory_graph::MAX_ZOOM }
                        aria-label=move || t("memory.zoom_in")
                        title=move || t("memory.zoom_in")
                    >
                        <Icon name="plus" />
                    </button>
                    <button
                        class="btn sm icon-only"
                        on:click=move |_| viewport.update(|v| *v = v.zoom_at(1.0 / 1.4, 0.5, 0.5))
                        disabled=move || { viewport.get().zoom <= 1.0 }
                        aria-label=move || t("memory.zoom_out")
                        title=move || t("memory.zoom_out")
                    >
                        <Icon name="minus" />
                    </button>
                    <button
                        class="btn sm mg-zoom-level"
                        on:click=move |_| viewport.set(Viewport::default())
                        aria-label=move || t("memory.zoom_fit")
                        title=move || t("memory.zoom_fit")
                    >
                        {move || format!("{:.0} %", viewport.get().zoom * 100.0)}
                    </button>
                    <button
                        class="btn sm icon-only mg-expand"
                        on:click=move |_| expanded.update(|e| *e = !*e)
                        aria-pressed=move || expanded.get().to_string()
                        aria-label=move || { if expanded.get() { t("memory.collapse") } else { t("memory.expand") } }
                        title=move || { if expanded.get() { t("memory.collapse") } else { t("memory.expand") } }
                    >
                        {move || {
                            if expanded.get() {
                                view! { <Icon name="fullscreen-exit" /> }.into_any()
                            } else {
                                view! { <Icon name="fullscreen" /> }.into_any()
                            }
                        }}
                    </button>
                </div>
                // C15: el dibujo tiene una escala mínima y se desplaza; los controles quedan fuera.
                <div class="mg-scroll">
                    <svg
                        class=move || { if viewport.get().zoom > 1.0 { "mg-svg zoomed" } else { "mg-svg" } }
                        viewBox=move || viewport.get().view_box()
                        preserveAspectRatio="xMidYMid meet"
                        role="img"
                        aria-label=move || t("memory.stage_title")
                        on:wheel=move |e: web_sys::WheelEvent| {
                            let Some((fx, fy)) = canvas_fraction(&e, viewport.get_untracked()) else {
                                return;
                            };
                            e.prevent_default();
                            let factor = (-e.delta_y() * 0.0015).exp();
                            viewport.update(|v| *v = v.zoom_at(factor, fx, fy));
                        }
                        on:pointerdown=move |e: web_sys::PointerEvent| {
                            if e.button() == 0 {
                                drag.set_value(Some((f64::from(e.client_x()), f64::from(e.client_y()))));
                                dragged.set_value(false);
                            }
                        }
                        on:pointermove=move |e: web_sys::PointerEvent| {
                            let Some((lx, ly)) = drag.get_value() else {
                                return;
                            };
                            let (cx, cy) = (f64::from(e.client_x()), f64::from(e.client_y()));
                            if !dragged.get_value() && (cx - lx).hypot(cy - ly) < 4.0 {
                                return;
                            }
                            dragged.set_value(true);
                            if let Some((w, h)) = content_size(&e, viewport.get_untracked()) {
                                viewport.update(|v| *v = v.pan_by((cx - lx) / w, (cy - ly) / h));
                            }
                            drag.set_value(Some((cx, cy)));
                        }
                        on:pointerup=move |_| drag.set_value(None)
                        on:pointerleave=move |_| {
                            drag.set_value(None);
                            dragged.set_value(false);
                        }
                        on:dblclick=move |_| viewport.set(Viewport::default())
                    >
                        <g class="mg-lanes">{lanes}</g>
                        <g class="mg-links">{links}</g>
                        <g class="mg-exits">{exit}</g>
                        <g class="mg-nodes">{nodes}</g>
                    </svg>
                </div>
            </div>

            <div class="mg-legend">
                {[
                    NodeKind::Root,
                    NodeKind::Module,
                    NodeKind::Symbol,
                    NodeKind::Hub,
                    NodeKind::Test,
                    NodeKind::Store,
                    NodeKind::Mcp,
                ]
                    .into_iter()
                    .map(|kind| {
                        view! {
                            <span class="mg-legend-item">
                                <span class=format!("mg-swatch {}", kind.class())></span>
                                {move || kind_label(kind)}
                            </span>
                        }
                    })
                    .collect_view()}
            </div>
        </section>
        </Show>
    }
}

/// Feed de actividad sincronizado con la línea de tiempo.
#[component]
pub fn MemoryFeed(
    graph: Memo<MemoryGraph>,
    timeline: Timeline,
    #[prop(into)] on_select: Callback<String>,
) -> impl IntoView {
    let t_sig = timeline.t;
    let items = Memo::new(move |_| graph.with(|g| memory_graph::feed(g, t_sig.get(), 40)));
    let total = Memo::new(move |_| graph.with(|g| memory_graph::feed(g, 1.0, 400).len()));
    view! {
        <div class="mg-feed">
            <div class="mg-feed-head">
                <strong class="mg-feed-count">{move || items.with(Vec::len).min(total.get())}</strong>
                <span class="muted">{move || tf("memory.feed_of", &[("n", total.get().to_string())])}</span>
            </div>
            {move || {
                if items.with(Vec::is_empty) {
                    return view! {
                        <p class="health-empty">{move || t("memory.feed_waiting")}</p>
                    }
                        .into_any();
                }
                let g = graph.get();
                view! {
                    <ul class="mg-feed-list">
                        {items
                            .get()
                            .into_iter()
                            .enumerate()
                            .map(|(pos, i)| {
                                let node = g.nodes[i].clone();
                                let appear = node.appear;
                                let latest = move || {
                                    pos == 0
                                        && memory_graph::node_state(appear, t_sig.get())
                                            == NodeState::Active
                                };
                                let symbol = node.symbol_id.clone();
                                let clickable = symbol.is_some();
                                view! {
                                    <li class=move || if latest() { "mg-event latest" } else { "mg-event" }>
                                        <button
                                            class="mg-event-btn"
                                            disabled=!clickable
                                            on:click=move |_| {
                                                if let Some(id) = symbol.clone() {
                                                    on_select.run(id);
                                                }
                                            }
                                        >
                                            <span class=format!("mg-swatch {}", node.kind.class())></span>
                                            <span class="mg-event-body">
                                                <strong class="ellipsis">
                                                    {node.label.clone().unwrap_or_else(|| kind_label(node.kind))}
                                                </strong>
                                                <span class="muted ellipsis">
                                                    {kind_label(node.kind)}
                                                    {node.path.clone().map(|p| format!(" · {p}"))}
                                                </span>
                                            </span>
                                            <span class="mg-event-time mono">{memory_graph::clock(node.appear)}</span>
                                        </button>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                }
                    .into_any()
            }}
        </div>
    }
}
