//! F-21.4 / F-21.33: vistas centrales de la pestaña «Memoria».
//!
//! - **Mapa** (por defecto): treemap de módulos con su salud y sus dependencias.
//! - **Historia**: línea de tiempo de la rama principal con las notas de la IA.
//! - Barra de progreso por fase de la indexación, encima de las dos vistas.
//!
//! La disposición, los colores y los filtros salen de `crate::memory_graph` (lógica pura);
//! aquí solo se pinta.

use arka_contract::{
    CommitInsightDto, CommitReviewStatusDto, CommitTimelineDto, CommitTimelineItemDto,
    MemoryCommitNotes, MemoryPhaseDto, MemoryReviewCommits, MemoryStatusDto, ModuleMapDto,
    ModuleNodeDto,
};
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::components::ui::Callout;
use crate::i18n::{t, tf, tp};
use crate::icons::Icon;
use crate::ipc::call;
use crate::memory_graph::{
    self, AMBIENT_LINKS, HEIGHT, Health, LinkRole, MapFilter, StepState, WIDTH,
};
use crate::store::Store;
use crate::util::{Async, format_date, spawn};

/// Vista central activa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CenterTab {
    Map,
    History,
}

/// Estado compartido por las vistas de la memoria de un repositorio.
#[derive(Clone, Copy)]
pub struct MemoryCtx {
    pub repo: StoredValue<String>,
    pub status: Async<MemoryStatusDto>,
    pub module_map: Async<ModuleMapDto>,
    pub timeline: Async<CommitTimelineDto>,
    pub timeline_limit: RwSignal<u32>,
    pub review: Async<CommitReviewStatusDto>,
    pub notes: Async<Vec<CommitInsightDto>>,
    /// Módulo seleccionado en el mapa (su `id`).
    pub selected: RwSignal<Option<String>>,
    pub center: RwSignal<Option<CenterTab>>,
    /// Abre el asistente «Revisar historial de la rama principal».
    pub review_wizard: RwSignal<bool>,
}

impl MemoryCtx {
    /// ¿Hay una revisión de commits en curso?
    pub fn reviewing(self) -> bool {
        self.review
            .data
            .with(|r| r.as_ref().is_some_and(|r| r.running))
    }
}

/// F-21.33: revisa con IA los commits indicados (uno o varios, para reintentar).
pub fn review_shas(ctx: MemoryCtx, store: Store, shas: Vec<String>) {
    let msg = MemoryReviewCommits {
        repo: ctx.repo.get_value(),
        limit: u32::try_from(shas.len()).unwrap_or(u32::MAX).max(1),
        shas,
    };
    spawn(async move {
        match call(msg).await {
            Ok(()) => {
                store.success(t("memory.review.started"), None);
                ctx.review.reload();
            }
            Err(e) if e.code == "ai.not-configured" => store.set_ai_wizard(true),
            Err(e) => store.report(&e, &t("memory.review.failed")),
        }
    });
}

pub fn phase_label(phase: MemoryPhaseDto) -> String {
    match phase {
        MemoryPhaseDto::Idle => t("memory.phase.idle"),
        MemoryPhaseDto::Scanning => t("memory.phase.scanning"),
        MemoryPhaseDto::Extracting => t("memory.phase.extracting"),
        MemoryPhaseDto::Linking => t("memory.phase.linking"),
        MemoryPhaseDto::Persisting => t("memory.phase.persisting"),
        MemoryPhaseDto::Paused => t("memory.phase.paused"),
        MemoryPhaseDto::Disabled => t("memory.phase.disabled"),
        MemoryPhaseDto::Error => t("memory.phase.error"),
    }
}

/// Nombre corto de una fase para la barra de progreso.
fn step_label(phase: MemoryPhaseDto) -> String {
    match phase {
        MemoryPhaseDto::Scanning => t("memory.step.scan"),
        MemoryPhaseDto::Extracting => t("memory.step.extract"),
        MemoryPhaseDto::Linking => t("memory.step.link"),
        _ => t("memory.step.persist"),
    }
}

fn health_label(h: Health) -> String {
    match h {
        Health::Good => t("memory.health.good"),
        Health::Fair => t("memory.health.fair"),
        Health::Weak => t("memory.health.weak"),
        Health::Risky => t("memory.health.risky"),
        Health::Unknown => t("memory.health.unknown"),
    }
}

fn filter_label(f: MapFilter) -> String {
    match f {
        MapFilter::All => t("memory.map.filter_all"),
        MapFilter::Risks => t("memory.map.filter_risks"),
        MapFilter::Untested => t("memory.map.filter_untested"),
    }
}

/// F-21.4: barra de progreso por fase encima de las vistas (solo con trabajo en curso o en pausa).
#[component]
fn PhaseBar(ctx: MemoryCtx) -> impl IntoView {
    move || {
        let status = ctx.status.data.get()?;
        let steps = memory_graph::phase_steps(&status)?;
        let progress = status.progress.unwrap_or(0).min(100);
        let paused = status.phase == MemoryPhaseDto::Paused;
        let current = steps
            .iter()
            .find(|s| s.state == StepState::Current)
            .map(|s| step_label(s.phase))
            .unwrap_or_default();
        let value_text = if paused {
            format!("{} · {progress} %", t("memory.phase.paused"))
        } else {
            format!("{current} · {progress} %")
        };
        Some(view! {
            <div
                class=if paused { "mm-phasebar paused" } else { "mm-phasebar" }
                role="progressbar"
                aria-label=move || t("memory.progress_title")
                aria-valuemin="0"
                aria-valuemax="100"
                aria-valuenow=progress.to_string()
                aria-valuetext=value_text
            >
                <ol class="mm-phases">
                    {steps
                        .into_iter()
                        .map(|step| {
                            view! {
                                <li class=format!("mm-phase {}", step.state.class())>
                                    <span class="mm-phase-name">{step_label(step.phase)}</span>
                                    <span class="mm-phase-track">
                                        <span
                                            class="mm-phase-fill"
                                            style=format!("width: {:.1}%", step.fill * 100.0)
                                        ></span>
                                    </span>
                                </li>
                            }
                        })
                        .collect_view()}
                </ol>
                <div class="mm-phase-foot">
                    <span class="mm-phase-pct mono">{format!("{progress} %")}</span>
                    {paused.then(|| view! { <span class="health-pill warn">{move || t("memory.phase.paused")}</span> })}
                    {status
                        .message
                        .clone()
                        .map(|m| {
                            let title = m.clone();
                            view! { <span class="mm-phase-msg mono ellipsis" title=title>{m}</span> }
                        })}
                </div>
            </div>
        })
    }
}

/// Nota de la IA sobre un commit: resumen, intención, decisiones y riesgos.
pub fn note_view(note: &CommitInsightDto) -> impl IntoView + use<> {
    let intent = note.intent.trim().to_string();
    let decisions = note.decisions.clone();
    let risks = note.risks.clone();
    view! {
        <div class="mh-note">
            <p class="mh-summary">{note.summary.clone()}</p>
            {(!intent.is_empty())
                .then(|| {
                    view! {
                        <p class="mh-intent">
                            <span class="mh-label">{move || t("memory.note.intent")}</span>
                            " "
                            {intent}
                        </p>
                    }
                })}
            {(!decisions.is_empty())
                .then(|| {
                    view! {
                        <div class="mh-block">
                            <span class="mh-label">{move || t("memory.note.decisions")}</span>
                            <ul>{decisions.into_iter().map(|d| view! { <li>{d}</li> }).collect_view()}</ul>
                        </div>
                    }
                })}
            {(!risks.is_empty())
                .then(|| {
                    view! {
                        <div class="mh-block mh-risks" role="note">
                            <span class="mh-label">
                                <Icon name="warn" />
                                {move || t("memory.note.risks")}
                            </span>
                            <ul>{risks.into_iter().map(|r| view! { <li>{r}</li> }).collect_view()}</ul>
                        </div>
                    }
                })}
            <div class="mh-note-meta">
                <span class="memory-badge inferred" title=move || t("memory.note.inferred_hint")>
                    {move || t("memory.confidence.inferred")}
                </span>
                {note
                    .truncated
                    .then(|| {
                        view! {
                            <span class="memory-badge ambiguous" title=move || t("memory.note.truncated_hint")>
                                {move || t("memory.note.truncated")}
                            </span>
                        }
                    })}
                {note
                    .partial
                    .then(|| {
                        view! {
                            <span class="memory-badge" title=move || t("memory.note.partial_hint")>
                                {move || t("memory.note.partial")}
                            </span>
                        }
                    })}
                {(!note.model.is_empty())
                    .then(|| view! { <span class="muted mono ellipsis">{note.model.clone()}</span> })}
            </div>
        </div>
    }
}

/// Cabecera breve de una nota en listas (asunto, SHA y fecha).
pub fn note_head(note: &CommitInsightDto) -> impl IntoView + use<> {
    view! {
        <div class="mh-note-head">
            <strong class="ellipsis" title=note.subject.clone()>{note.subject.clone()}</strong>
            <span class="muted mono">{note.short_sha.clone()}</span>
            <span class="muted">{format_date(&note.date)}</span>
        </div>
    }
}

/// Línea de tiempo: con las flechas, el foco pasa a la tarjeta (`.mh-card`) del commit
/// siguiente o anterior.
fn focus_sibling(e: &web_sys::KeyboardEvent, forward: bool) {
    let Some(target) = e
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    let Ok(Some(item)) = target.closest(".mh-item") else {
        return;
    };
    let next = if forward {
        item.next_element_sibling()
    } else {
        item.previous_element_sibling()
    };
    if let Some(card) = next
        .and_then(|el| el.query_selector(".mh-card").ok().flatten())
        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
    {
        e.prevent_default();
        let _ = card.focus();
    }
}

/// F-21.4: vista «Mapa»: un bloque por módulo, agrupado por crate o carpeta.
#[component]
fn ModuleMapView(
    ctx: MemoryCtx,
    #[prop(into)] on_index: Callback<()>,
    #[prop(into)] on_symbol: Callback<String>,
) -> impl IntoView {
    let filter = RwSignal::new(MapFilter::All);
    let zoom = RwSignal::new(1.0_f64);
    let hovered = RwSignal::new(None::<usize>);
    let map = ctx.module_map.data;

    let layout =
        Memo::new(move |_| map.with(|m| m.as_ref().map(memory_graph::layout).unwrap_or_default()));
    let selected_idx = Memo::new(move |_| {
        let id = ctx.selected.get()?;
        map.with(|m| m.as_ref()?.modules.iter().position(|x| x.id == id))
    });
    let focus = Memo::new(move |_| hovered.get().or(selected_idx.get()));
    let links = Memo::new(move |_| {
        map.with(|m| {
            m.as_ref()
                .map(|m| memory_graph::visible_links(m, focus.get(), AMBIENT_LINKS))
                .unwrap_or_default()
        })
    });

    // Últimas notas de commits que tocan el módulo seleccionado.
    let module_notes = RwSignal::new(None::<(String, Result<Vec<CommitInsightDto>, String>)>);
    Effect::new(move |_| {
        ctx.notes.data.track();
        let Some(i) = selected_idx.get() else {
            return;
        };
        let Some((id, path)) = map.with_untracked(|m| {
            m.as_ref()
                .and_then(|m| m.modules.get(i))
                .map(|m| (m.id.clone(), m.path.clone()))
        }) else {
            return;
        };
        let repo = ctx.repo.get_value();
        spawn(async move {
            let result = call(MemoryCommitNotes {
                repo,
                limit: 5,
                path: (!path.is_empty()).then_some(path),
            })
            .await
            .map_err(|e| e.message);
            module_notes.try_set(Some((id, result)));
        });
    });

    let select = move |i: usize| {
        let id = map.with_untracked(|m| {
            m.as_ref()
                .and_then(|m| m.modules.get(i))
                .map(|m| m.id.clone())
        });
        if id.is_some() && id == ctx.selected.get_untracked() {
            ctx.selected.set(None);
        } else {
            ctx.selected.set(id);
        }
    };

    let filters = move || {
        let counts: Vec<usize> = map.with(|m| {
            MapFilter::ALL
                .iter()
                .map(|f| m.as_ref().map_or(0, |m| memory_graph::filter_count(m, *f)))
                .collect()
        });
        MapFilter::ALL
            .into_iter()
            .zip(counts)
            .map(|(f, n)| {
                view! {
                    <button
                        class=move || if filter.get() == f { "mm-filter active" } else { "mm-filter" }
                        aria-pressed=move || (filter.get() == f).to_string()
                        on:click=move |_| filter.set(f)
                    >
                        {move || filter_label(f)}
                        <span class="mm-filter-count">{n}</span>
                    </button>
                }
            })
            .collect_view()
    };

    let legend = move || {
        view! {
            <div class="mm-legend" aria-label=move || t("memory.map.legend")>
                <span class="mm-legend-size muted">{move || t("memory.map.legend_size")}</span>
                {Health::LEGEND
                    .into_iter()
                    .map(|h| {
                        view! {
                            <span class="mm-legend-item">
                                <span class=format!("mm-swatch mm-h-{}", h.class())></span>
                                {move || health_label(h)}
                            </span>
                        }
                    })
                    .collect_view()}
                <span class="mm-legend-item">
                    <span class="mm-swatch-line out"></span>
                    {move || t("memory.map.legend_out")}
                </span>
                <span class="mm-legend-item">
                    <span class="mm-swatch-line in"></span>
                    {move || t("memory.map.legend_in")}
                </span>
            </div>
        }
    };

    let zoom_bar = move || {
        view! {
            <div class="mg-zoom" role="toolbar" aria-label=move || t("memory.zoom")>
                <button
                    class="btn sm icon-only"
                    on:click=move |_| zoom.update(|z| *z = memory_graph::zoom_step(*z, false))
                    disabled=move || zoom.get() <= 1.0
                    aria-label=move || t("memory.zoom_out")
                    title=move || t("memory.zoom_out")
                >
                    <Icon name="minus" />
                </button>
                <button
                    class="btn sm mg-zoom-level"
                    on:click=move |_| zoom.set(1.0)
                    aria-label=move || t("memory.zoom_fit")
                    title=move || t("memory.zoom_fit")
                >
                    {move || format!("{:.0} %", zoom.get() * 100.0)}
                </button>
                <button
                    class="btn sm icon-only"
                    on:click=move |_| zoom.update(|z| *z = memory_graph::zoom_step(*z, true))
                    disabled=move || {
                        zoom.get() >= memory_graph::ZOOM_LEVELS[memory_graph::ZOOM_LEVELS.len() - 1]
                    }
                    aria-label=move || t("memory.zoom_in")
                    title=move || t("memory.zoom_in")
                >
                    <Icon name="plus" />
                </button>
            </div>
        }
    };

    // Bloques, cabeceras de grupo y flechas.
    let canvas = move || {
        let m = map.get()?;
        let l = layout.get();
        let groups = l
            .groups
            .iter()
            .map(|g| {
                view! {
                    <div class="mm-group" style=g.rect.style() aria-hidden="true">
                        {g.header.then(|| view! { <span class="mm-group-name ellipsis">{g.name.clone()}</span> })}
                    </div>
                }
            })
            .collect_view();
        let blocks = l
            .reading_order()
            .into_iter()
            .map(|i| {
                let module: ModuleNodeDto = m.modules[i].clone();
                let rect = l.modules[i];
                let h = memory_graph::health(&module);
                let aria = tf(
                    "memory.map.module_aria",
                    &[
                        ("name", module.label.clone()),
                        ("group", module.group.clone()),
                        ("symbols", module.symbols.to_string()),
                        ("tests", module.tests.to_string()),
                        ("health", health_label(h)),
                    ],
                );
                let id = module.id.clone();
                let filtered = module.clone();
                let class = move || {
                    let mut c = format!("mm-module mm-h-{}", h.class());
                    if ctx.selected.with(|s| s.as_deref() == Some(id.as_str())) {
                        c.push_str(" selected");
                    }
                    if !memory_graph::matches(&filtered, filter.get()) {
                        c.push_str(" dim");
                    }
                    if let Some(f) = focus.get()
                        && f != i
                        && links.with(|ls| ls.iter().any(|x| x.from == i || x.to == i))
                    {
                        c.push_str(" related");
                    }
                    c
                };
                let sel_id = module.id.clone();
                view! {
                    <button
                        class=class
                        style=rect.style()
                        aria-label=aria
                        aria-pressed=move || {
                            ctx.selected.with(|s| s.as_deref() == Some(sel_id.as_str())).to_string()
                        }
                        title=module.path.clone()
                        on:click=move |_| select(i)
                        on:mouseenter=move |_| hovered.set(Some(i))
                        on:mouseleave=move |_| hovered.set(None)
                        on:focus=move |_| hovered.set(Some(i))
                        on:blur=move |_| hovered.set(None)
                    >
                        <span class="mm-module-name">{module.label.clone()}</span>
                        <span class="mm-module-meta">
                            {tp("memory.map.symbols_one", "memory.map.symbols_many", module.symbols as usize)}
                            {(module.risks > 0)
                                .then(|| {
                                    view! {
                                        <span class="mm-module-risk">
                                            <Icon name="warn" />
                                            {module.risks}
                                        </span>
                                    }
                                })}
                        </span>
                    </button>
                }
            })
            .collect_view();
        let arrows = move || {
            let l = layout.get();
            links
                .get()
                .into_iter()
                .map(|link| {
                    let d = memory_graph::link_path(l.modules[link.from], l.modules[link.to]);
                    let role = link.role.class();
                    let marker = format!("url(#mm-arrow-{role})");
                    view! {
                        <path
                            class=format!("mm-link {role}")
                            d=d
                            stroke-width=format!("{:.2}", link.width)
                            marker-end=marker
                        ></path>
                    }
                })
                .collect_view()
        };
        Some(view! {
            {groups}
            {blocks}
            <svg
                class="mm-links"
                viewBox=format!("0 0 {WIDTH} {HEIGHT}")
                preserveAspectRatio="none"
                aria-hidden="true"
            >
                <defs>
                    {[LinkRole::Outgoing, LinkRole::Incoming, LinkRole::Ambient]
                        .into_iter()
                        .map(|role| {
                            view! {
                                <marker
                                    id=format!("mm-arrow-{}", role.class())
                                    class=format!("mm-arrow {}", role.class())
                                    viewBox="0 0 10 10"
                                    refX="9"
                                    refY="5"
                                    markerWidth="4"
                                    markerHeight="4"
                                    orient="auto-start-reverse"
                                >
                                    <path d="M0 0 L10 5 L0 10 z"></path>
                                </marker>
                            }
                        })
                        .collect_view()}
                </defs>
                {arrows}
            </svg>
        })
    };

    let detail = move || {
        let Some(i) = selected_idx.get() else {
            return view! {
                <div class="mm-detail mm-detail-empty">
                    <Icon name="map" />
                    <p class="muted">{move || t("memory.map.detail_hint")}</p>
                </div>
            }
            .into_any();
        };
        let Some((module, outgoing, incoming)) = map.with(|m| {
            let m = m.as_ref()?;
            let module = m.modules.get(i)?.clone();
            let name = |id: &str| {
                m.modules
                    .iter()
                    .position(|x| x.id == id)
                    .map(|k| (k, m.modules[k].label.clone()))
            };
            let mut outgoing: Vec<(usize, String, u32)> = m
                .links
                .iter()
                .filter(|l| l.from == module.id && l.to != module.id)
                .filter_map(|l| name(&l.to).map(|(k, n)| (k, n, l.weight)))
                .collect();
            let mut incoming: Vec<(usize, String, u32)> = m
                .links
                .iter()
                .filter(|l| l.to == module.id && l.from != module.id)
                .filter_map(|l| name(&l.from).map(|(k, n)| (k, n, l.weight)))
                .collect();
            outgoing.sort_by_key(|a| std::cmp::Reverse(a.2));
            incoming.sort_by_key(|a| std::cmp::Reverse(a.2));
            Some((module, outgoing, incoming))
        }) else {
            return ().into_any();
        };
        let h = memory_graph::health(&module);
        let untested_pct = (memory_graph::untested_ratio(&module) * 100.0).round() as u32;
        let id = module.id.clone();
        let dep_list = move |title: String, items: Vec<(usize, String, u32)>| {
            (!items.is_empty()).then(|| {
                view! {
                    <div class="mm-detail-section">
                        <span class="mh-label">{title}</span>
                        <ul class="mm-deps">
                            {items
                                .into_iter()
                                .take(8)
                                .map(|(k, name, weight)| {
                                    view! {
                                        <li>
                                            <button class="mm-dep" on:click=move |_| select(k)>
                                                <span class="ellipsis">{name}</span>
                                                <span class="muted mono">{weight}</span>
                                            </button>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    </div>
                }
            })
        };
        let stat = |label: String, value: String| {
            view! {
                <div class="mm-stat">
                    <strong>{value}</strong>
                    <span class="muted">{label}</span>
                </div>
            }
        };
        view! {
            <div class="mm-detail" aria-live="polite">
                <div class="mm-detail-head">
                    <span class=format!("mm-swatch mm-h-{}", h.class())></span>
                    <div class="col">
                        <strong class="ellipsis">{module.label.clone()}</strong>
                        <span class="muted mono ellipsis" title=module.path.clone()>{module.path.clone()}</span>
                    </div>
                    <button
                        class="btn ghost sm icon-only"
                        on:click=move |_| ctx.selected.set(None)
                        aria-label=move || t("common.close")
                        title=move || t("common.close")
                    >
                        <Icon name="close" />
                    </button>
                </div>
                <span class=format!("mm-health-pill mm-h-{}", h.class())>{health_label(h)}</span>
                <div class="mm-stats">
                    {stat(t("memory.files"), module.files.to_string())}
                    {stat(t("memory.symbols"), module.symbols.to_string())}
                    {stat(t("memory.tests"), module.tests.to_string())}
                    {stat(t("memory.map.untested"), format!("{} · {untested_pct} %", module.untested))}
                    {(module.ambiguous > 0).then(|| stat(t("memory.map.ambiguous"), module.ambiguous.to_string()))}
                    {(module.risks > 0).then(|| stat(t("memory.map.risks"), module.risks.to_string()))}
                </div>
                {module
                    .last_change
                    .clone()
                    .map(|at| {
                        view! {
                            <span class="muted">
                                {move || t("memory.map.last_change")} ": " {format_date(&at)}
                            </span>
                        }
                    })}
                {(!module.central.is_empty())
                    .then(|| {
                        view! {
                            <div class="mm-detail-section">
                                <span class="mh-label">{move || t("memory.central_symbols")}</span>
                                <div class="mm-symbols">
                                    {module
                                        .central
                                        .clone()
                                        .into_iter()
                                        .map(|name| {
                                            let query = name.clone();
                                            view! {
                                                <button
                                                    class="mm-symbol mono"
                                                    title=move || t("memory.map.symbol_hint")
                                                    on:click=move |_| on_symbol.run(query.clone())
                                                >
                                                    {name}
                                                </button>
                                            }
                                        })
                                        .collect_view()}
                                </div>
                            </div>
                        }
                    })}
                {dep_list(t("memory.map.depends_on"), outgoing)}
                {dep_list(t("memory.map.used_by"), incoming)}
                <div class="mm-detail-section">
                    <span class="mh-label">
                        {move || t("memory.map.notes")}
                        {(module.commits > 0).then(|| format!(" · {}", module.commits))}
                    </span>
                    {move || {
                        match module_notes.get() {
                            Some((nid, Ok(list))) if nid == id => {
                                if list.is_empty() {
                                    view! { <p class="health-empty">{move || t("memory.map.no_notes")}</p> }
                                        .into_any()
                                } else {
                                    view! {
                                        <ul class="mm-notes">
                                            {list
                                                .iter()
                                                .map(|note| {
                                                    view! {
                                                        <li class="mm-note">{note_head(note)} {note_view(note)}</li>
                                                    }
                                                })
                                                .collect_view()}
                                        </ul>
                                    }
                                        .into_any()
                                }
                            }
                            Some((nid, Err(message))) if nid == id => {
                                view! { <p class="health-empty">{message}</p> }.into_any()
                            }
                            _ => {
                                view! {
                                    <div class="muted row">
                                        <span class="spinner"></span>
                                        {move || t("memory.loading")}
                                    </div>
                                }
                                    .into_any()
                            }
                        }
                    }}
                </div>
            </div>
        }
        .into_any()
    };

    let body = move || {
        if let Some(e) = ctx.module_map.error.get()
            && map.with(Option::is_none)
        {
            return view! {
                <Callout kind="danger">
                    {move || t("memory.map_failed")} " " {e.message}
                    <button class="btn sm" on:click=move |_| ctx.module_map.reload()>
                        {move || t("common.retry")}
                    </button>
                </Callout>
            }
            .into_any();
        }
        let Some(count) = map.with(|m| m.as_ref().map(|m| m.modules.len())) else {
            return view! {
                <div class="muted row mm-loading">
                    <span class="spinner"></span>
                    {move || t("memory.loading")}
                </div>
            }
            .into_any();
        };
        if count == 0 {
            let (running, indexed) = ctx.status.data.with(|s| {
                s.as_ref()
                    .map_or((false, false), |s| (s.running, s.indexed_rev.is_some()))
            });
            return view! {
                <div class="mg-empty">
                    <span class="mg-empty-icon">
                        <Icon name="memory" />
                    </span>
                    {if running {
                        view! {
                            <h3>{move || t("memory.graph_indexing")}</h3>
                            <p class="muted">{move || t("memory.graph_indexing_hint")}</p>
                        }
                            .into_any()
                    } else if indexed {
                        view! {
                            <h3>{move || t("memory.map.empty")}</h3>
                            <p class="muted">{move || t("memory.map.empty_hint")}</p>
                        }
                            .into_any()
                    } else {
                        view! {
                            <h3>{move || t("memory.graph_empty")}</h3>
                            <p class="muted">{move || t("memory.graph_empty_hint")}</p>
                            <button class="btn primary" on:click=move |_| on_index.run(())>
                                <Icon name="refresh" />
                                {move || t("memory.index_now")}
                            </button>
                        }
                            .into_any()
                    }}
                </div>
            }
            .into_any();
        }
        let (omitted, stale) =
            map.with(|m| m.as_ref().map_or((0, false), |m| (m.omitted, m.stale)));
        view! {
            <div class="mm-toolbar">
                <div class="mm-filters" role="group" aria-label=move || t("memory.map.filter")>
                    {filters}
                </div>
                <span class="muted mm-count">
                    {tp("memory.map.modules_one", "memory.map.modules_many", count)}
                    {(omitted > 0)
                        .then(|| format!(" · {}", tf("memory.map.omitted", &[("n", omitted.to_string())])))}
                </span>
                {stale.then(|| view! { <span class="health-pill warn">{move || t("memory.stale")}</span> })}
            </div>
            <div class="mm-toolbar">
                {legend}
                <div class="grow"></div>
                {zoom_bar}
            </div>
            <div class="mm-body">
                <div class="mm-scroll">
                    <div
                        class="mm-canvas"
                        role="group"
                        aria-label=move || t("memory.map.title")
                        style=move || format!("width: {:.0}%", zoom.get() * 100.0)
                        on:keydown=move |e: web_sys::KeyboardEvent| {
                            if e.key() == "Escape" && ctx.selected.with_untracked(Option::is_some) {
                                e.prevent_default();
                                ctx.selected.set(None);
                            }
                        }
                    >
                        {canvas}
                    </div>
                </div>
                {detail}
            </div>
        }
        .into_any()
    };

    view! {
        <div class="mm-map" role="tabpanel" id="memory-panel-map" aria-labelledby="memory-tab-map">
            {body}
        </div>
    }
}

/// Un commit de la línea de tiempo.
fn timeline_item(
    ctx: MemoryCtx,
    store: Store,
    item: CommitTimelineItemDto,
    map: Option<ModuleMapDto>,
) -> impl IntoView {
    let CommitTimelineItemDto {
        commit,
        note,
        modules,
    } = item;
    let noted = note.is_some();
    let merge = commit.is_merge;
    let class = format!(
        "mh-item {} {}",
        if merge { "merge" } else { "direct" },
        if noted { "noted" } else { "dim" }
    );
    let sha = commit.sha.clone();
    let chips = modules
        .into_iter()
        .map(|key| {
            let found = map.as_ref().and_then(|m| {
                memory_graph::module_index(m, &key).map(|i| {
                    let module = &m.modules[i];
                    (
                        module.id.clone(),
                        module.label.clone(),
                        memory_graph::health(module),
                    )
                })
            });
            match found {
                Some((id, label, h)) => view! {
                    <button
                        class=format!("mm-chip mm-h-{}", h.class())
                        title=move || t("memory.history.open_module")
                        on:click=move |_| {
                            ctx.selected.set(Some(id.clone()));
                            ctx.center.set(Some(CenterTab::Map));
                        }
                    >
                        {label}
                    </button>
                }
                .into_any(),
                None => view! { <span class="mm-chip mm-h-unknown">{key}</span> }.into_any(),
            }
        })
        .collect_view();
    let stats = format!("+{} −{}", commit.insertions, commit.deletions);
    view! {
        <li class=class>
            <span class="mh-rail" aria-hidden="true">
                <span class="mh-dot"></span>
            </span>
            <article class="mh-card" tabindex="0" aria-label=commit.subject.clone()>
                <div class="mh-head">
                    <strong class="mh-subject">{commit.subject.clone()}</strong>
                    <span class=if merge { "mh-kind merge" } else { "mh-kind" }>
                        {if merge { t("memory.history.merge") } else { t("memory.history.direct") }}
                    </span>
                </div>
                <div class="mh-meta">
                    <time datetime=commit.date.clone()>{format_date(&commit.date)}</time>
                    <span>{commit.author.clone()}</span>
                    <span class="mono">{commit.short_sha.clone()}</span>
                    <span class="mono muted">{stats}</span>
                </div>
                <div class="mh-chips">{chips}</div>
                {match note {
                    Some(note) => note_view(&note).into_any(),
                    None => {
                        view! {
                            <div class="mh-pending">
                                <span class="muted">{move || t("memory.history.no_note")}</span>
                                <button
                                    class="btn ai sm"
                                    disabled=move || ctx.reviewing()
                                    on:click=move |_| review_shas(ctx, store, vec![sha.clone()])
                                >
                                    <Icon name="sparkle" />
                                    {move || t("memory.history.review_one")}
                                </button>
                            </div>
                        }
                            .into_any()
                    }
                }}
            </article>
        </li>
    }
}

/// F-21.33: vista «Historia»: línea de tiempo de la rama principal.
#[component]
fn HistoryView(ctx: MemoryCtx) -> impl IntoView {
    let store = Store::get();
    let body = move || {
        if let Some(e) = ctx.timeline.error.get()
            && ctx.timeline.data.with(Option::is_none)
        {
            return view! {
                <Callout kind="danger">
                    {move || t("memory.history.failed")} " " {e.message}
                    <button class="btn sm" on:click=move |_| ctx.timeline.reload()>
                        {move || t("common.retry")}
                    </button>
                </Callout>
            }
            .into_any();
        }
        let Some(timeline) = ctx.timeline.data.get() else {
            return view! {
                <div class="muted row mm-loading">
                    <span class="spinner"></span>
                    {move || t("memory.loading")}
                </div>
            }
            .into_any();
        };
        let total = timeline.items.len();
        let noted = timeline.items.iter().filter(|i| i.note.is_some()).count();
        let more = u32::try_from(total).unwrap_or(u32::MAX) >= ctx.timeline_limit.get_untracked();
        let map = ctx.module_map.data.get();
        let branch = timeline.branch.clone();
        view! {
            <div class="mm-toolbar">
                {(!branch.is_empty())
                    .then(|| {
                        view! {
                            <span class="mh-branch">
                                <Icon name="branch" />
                                <span class="mono">{branch}</span>
                            </span>
                        }
                    })}
                <span class="muted">
                    {tp("memory.history.commits_one", "memory.history.commits_many", total)} " · "
                    {tp("memory.history.noted_one", "memory.history.noted_many", noted)}
                </span>
                <div class="grow"></div>
                <button
                    class="btn ai sm"
                    disabled=move || ctx.reviewing()
                    on:click=move |_| ctx.review_wizard.set(true)
                >
                    <Icon name="sparkle" />
                    {move || t("memory.review.open")}
                </button>
            </div>
            {if total == 0 {
                view! { <p class="health-empty">{move || t("memory.history.empty")}</p> }.into_any()
            } else {
                view! {
                    <ol
                        class="mh-list"
                        aria-label=move || t("memory.history.title")
                        on:keydown=move |e: web_sys::KeyboardEvent| {
                            match e.key().as_str() {
                                "ArrowDown" | "j" => focus_sibling(&e, true),
                                "ArrowUp" | "k" => focus_sibling(&e, false),
                                _ => {}
                            }
                        }
                    >
                        {timeline
                            .items
                            .into_iter()
                            .map(|item| timeline_item(ctx, store, item, map.clone()))
                            .collect_view()}
                    </ol>
                }
                    .into_any()
            }}
            {more
                .then(|| {
                    view! {
                        <button
                            class="btn sm mh-more"
                            on:click=move |_| ctx.timeline_limit.update(|n| *n = n.saturating_add(100).min(1000))
                        >
                            {move || t("memory.history.more")}
                        </button>
                    }
                })}
        }
        .into_any()
    };
    view! {
        <div class="mm-history" role="tabpanel" id="memory-panel-history" aria-labelledby="memory-tab-history">
            {body}
        </div>
    }
}

/// Centro de la pestaña: progreso por fase y las vistas «Mapa» e «Historia».
#[component]
pub fn MemoryCenter(
    ctx: MemoryCtx,
    #[prop(into)] on_index: Callback<()>,
    #[prop(into)] on_symbol: Callback<String>,
) -> impl IntoView {
    let active = move || ctx.center.get().unwrap_or(CenterTab::Map);
    let tab = move |which: CenterTab,
                    id: &'static str,
                    panel: &'static str,
                    icon: &'static str,
                    label: fn() -> String| {
        view! {
            <button
                class=move || if active() == which { "mm-viewtab active" } else { "mm-viewtab" }
                role="tab"
                id=id
                aria-controls=panel
                aria-selected=move || (active() == which).to_string()
                tabindex=move || if active() == which { "0" } else { "-1" }
                on:click=move |_| ctx.center.set(Some(which))
            >
                <Icon name=icon />
                {move || label()}
            </button>
        }
    };
    view! {
        <section class="memory-stage" aria-label=move || t("memory.stage_title")>
            <PhaseBar ctx=ctx />
            <div
                class="mm-viewtabs"
                role="tablist"
                aria-label=move || t("memory.views")
                on:keydown=move |e: web_sys::KeyboardEvent| {
                    let next = match e.key().as_str() {
                        "ArrowRight" | "ArrowLeft" | "Home" | "End" => {
                            match (e.key().as_str(), ctx.center.get_untracked().unwrap_or(CenterTab::Map)) {
                                ("Home", _) => CenterTab::Map,
                                ("End", _) => CenterTab::History,
                                (_, CenterTab::Map) => CenterTab::History,
                                (_, CenterTab::History) => CenterTab::Map,
                            }
                        }
                        _ => return,
                    };
                    e.prevent_default();
                    ctx.center.set(Some(next));
                    let id = match next {
                        CenterTab::Map => "memory-tab-map",
                        CenterTab::History => "memory-tab-history",
                    };
                    if let Some(el) = document()
                        .get_element_by_id(id)
                        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
                    {
                        let _ = el.focus();
                    }
                }
            >
                {tab(CenterTab::Map, "memory-tab-map", "memory-panel-map", "map", || t("memory.view_map"))}
                {tab(CenterTab::History, "memory-tab-history", "memory-panel-history", "history", || t("memory.view_history"))}
            </div>
            {move || match active() {
                CenterTab::Map => view! { <ModuleMapView ctx=ctx on_index=on_index on_symbol=on_symbol /> }.into_any(),
                CenterTab::History => view! { <HistoryView ctx=ctx /> }.into_any(),
            }}
        </section>
    }
}
