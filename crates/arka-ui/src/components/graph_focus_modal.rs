//! F-02.5 (#173): grafo inmersivo estilo plano de metro.
//!
//! Modal que enseña solo el grafo: líneas (ramas), estaciones (commits) con avatar,
//! transbordos y terminales. Zoom centrado en el cursor, paneo con inercia, minimapa,
//! tarjeta al pasar o fijar, filtros que atenúan y navegación completa por teclado.
//!
//! Toda la lógica vive en módulos puros (`metro_map`, `graph_camera`, `graph_focus`,
//! `graph_interaction`); aquí solo se pinta y se conectan los eventos.

use std::cell::RefCell;
use std::rc::Rc;

use arka_contract::{
    Checkout, CommitDetailDto, GetSettings, GraphFocusModeDto, GraphFocusSettingsDto,
    GraphLabelDensityDto, GraphLayoutModeDto, GraphRowDto, SettingsPatch, UpdateSettings,
    VcCommitDetail,
};
use leptos::html::{Div, Input};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;

use crate::a11y;
use crate::components::ui::Avatar;
use crate::format::lane_color;
use crate::graph_camera::{
    Camera, MAX_ZOOM, MIN_ZOOM, Point, Rect, fit, fly_to, inertia_step, wheel_factor,
};
use crate::graph_focus::{
    ChipKey, FocusLevel, MapFilter, MatchCtx, focus_state, is_current_pin, match_list, next_match,
};
use crate::graph_interaction::{
    Lod, line_tip_of, minimap_to_world, nav_target, place_card, sample_stride, station_label,
    wants_more, world_to_minimap,
};
use crate::gravatar::gravatar_url;
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::metro_map::{
    self, MapStyle, StationKind, ancestors, first_parent_children, index_by_hash, initials,
    line_rows, route_with, visible_rows,
};
use crate::store::{Store, ToastKind};
use crate::util::{copy_to_clipboard, format_date, relative_time, spawn};

/// Tamaño estimado de la tarjeta flotante (para colocarla sin medir el DOM).
const CARD_W: f64 = 340.0;
const CARD_H: f64 = 300.0;
/// Ancho del minimapa.
const MINI_W: f64 = 150.0;
const MINI_H: f64 = 190.0;
/// Máximo de estaciones pintadas en el minimapa.
const MINI_POINTS: usize = 1800;
/// Duración del vuelo de cámara.
const FLY_MS: f64 = 360.0;
/// Por debajo de este ancho la tarjeta es un bottom sheet.
const NARROW: f64 = 760.0;

fn reduced_motion() -> bool {
    web_sys::window()
        .and_then(|w| {
            w.match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
        })
        .is_some_and(|m| m.matches())
}

fn now() -> f64 {
    js_sys::Date::now()
}

type RafCell = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

/// Bucle `requestAnimationFrame` mientras `step` devuelva `true`.
fn raf_loop(mut step: impl FnMut() -> bool + 'static) {
    let cell: RafCell = Rc::new(RefCell::new(None));
    let again = cell.clone();
    *cell.borrow_mut() = Some(Closure::new(move || {
        if !step() {
            again.borrow_mut().take();
            return;
        }
        if let (Some(w), Some(cb)) = (web_sys::window(), again.borrow().as_ref()) {
            let _ = w.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));
    if let (Some(w), Some(cb)) = (web_sys::window(), cell.borrow().as_ref()) {
        let _ = w.request_animation_frame(cb.as_ref().unchecked_ref());
    }
}

/// Nombre visible de un criterio de filtro (chips y botones rápidos).
fn chip_name(key: ChipKey) -> String {
    match key {
        ChipKey::Text => t("graph_focus.chip_text"),
        ChipKey::Author => t("graph_focus.chip_author"),
        ChipKey::Merges => t("graph_focus.quick_merges"),
        ChipKey::Mine => t("graph_focus.quick_mine"),
        ChipKey::Unpushed => t("graph_focus.quick_unpushed"),
        ChipKey::Remote => t("graph_focus.quick_remote"),
        ChipKey::Worktree => t("graph_focus.quick_worktree"),
        ChipKey::Tag => t("graph_focus.quick_tag"),
        ChipKey::Isolate => t("graph_focus.chip_line"),
    }
}

fn level_of(
    i: usize,
    matches: &[bool],
    active: bool,
    route: &[bool],
    mode: GraphFocusModeDto,
) -> FocusLevel {
    focus_state(
        matches.get(i).copied().unwrap_or(true),
        active,
        route.get(i).copied().unwrap_or(false),
        mode,
    )
}

#[component]
pub fn GraphFocusModal(
    /// Nombre corto del repositorio para la cabecera.
    #[prop(into)]
    repo_name: String,
    #[prop(into)] repo: String,
    #[prop(into)] rows: Signal<Vec<GraphRowDto>>,
    #[prop(into)] has_more: Signal<bool>,
    /// Commit seleccionado en el Historial: la cámara arranca sobre él.
    #[prop(into)]
    selected: Signal<Option<String>>,
    #[prop(into)] on_load_more: Callback<()>,
    /// «Abrir detalle»: el padre selecciona el commit, abre el panel y cierra el modal.
    #[prop(into)]
    on_open_detail: Callback<String>,
    #[prop(into)] on_close: Callback<()>,
    /// Centro del botón de origen (transición de apertura).
    #[prop(optional)]
    origin: Option<(f64, f64)>,
) -> impl IntoView {
    let store = Store::get();
    let gravatar_enabled = store.gravatar_enabled;
    let repo = StoredValue::new(repo);
    let title_id = a11y::unique_id("gf-title");
    let desc_id = a11y::unique_id("gf-desc");
    let previous = a11y::active_element();
    let modal = a11y::open_modal();
    let reduce = reduced_motion();

    // ── Ajustes persistentes ──
    let settings = RwSignal::new(GraphFocusSettingsDto::default());
    spawn(async move {
        if let Ok(s) = call(GetSettings).await {
            settings.try_set(s.graph_focus);
        }
    });
    let save = move |next: GraphFocusSettingsDto| {
        settings.set(next.clone());
        let patch = SettingsPatch {
            graph_focus: Some(next),
            ..Default::default()
        };
        spawn(async move {
            if let Err(e) = call(UpdateSettings { patch }).await {
                store.report(&e, &t("common.error"));
            }
        });
    };

    // ── Datos derivados ──
    let style = Memo::new(move |_| match settings.with(|s| s.layout) {
        GraphLayoutModeDto::Metro => MapStyle::Metro,
        GraphLayoutModeDto::Topological => MapStyle::Topological,
    });
    let map = Memo::new(move |_| {
        let st = style.get();
        rows.with(|r| metro_map::build(r, st))
    });
    let idx = Memo::new(move |_| rows.with(|r| index_by_hash(r)));

    let filter = RwSignal::new(MapFilter::default());
    let filter_open = RwSignal::new(false);
    let view_menu = RwSignal::new(false);
    let head_row = Memo::new(move |_| map.with(|m| m.stations.iter().position(|s| s.is_head)));
    let mine = Memo::new(move |_| {
        if !filter.with(|f| f.quick.mine) {
            return Vec::new();
        }
        let Some(h) = head_row.get() else {
            return Vec::new();
        };
        rows.with(|r| idx.with(|ix| ancestors(r, ix, h)))
    });
    let line = Memo::new(move |_| {
        let Some(tip) = filter.with(|f| f.isolate) else {
            return Vec::new();
        };
        rows.with(|r| idx.with(|ix| line_rows(r, ix, tip)))
    });
    let matches = Memo::new(move |_| {
        let f = filter.get();
        mine.with(|mine| {
            line.with(|line| {
                let ctx = MatchCtx {
                    mine: (!mine.is_empty()).then_some(mine.as_slice()),
                    line: (!line.is_empty()).then_some(line.as_slice()),
                };
                rows.with(|r| match_list(r, &f, &ctx))
            })
        })
    });
    let filter_active = Memo::new(move |_| filter.with(MapFilter::is_active));
    let match_count = Memo::new(move |_| matches.with(|m| m.iter().filter(|x| **x).count()));

    // ── Selección ──
    let hover = RwSignal::new(None::<usize>);
    let pinned = RwSignal::new(None::<usize>);
    let focused = RwSignal::new(None::<usize>);
    // #338: con un commit fijado el hover no cambia `route_from` (el Memo no notifica) y
    // el índice de hijos por primer padre se calcula una vez por historial.
    let route_from = Memo::new(move |_| pinned.get().or(hover.get()));
    let fp_children =
        Memo::new(move |_| rows.with(|r| idx.with(|ix| first_parent_children(r, ix))));
    let route = Memo::new(move |_| match route_from.get() {
        Some(i) => rows.with(|r| idx.with(|ix| fp_children.with(|fp| route_with(r, ix, fp, i)))),
        None => Vec::new(),
    });
    let announce = RwSignal::new(String::new());

    // ── Cámara ──
    let viewport = NodeRef::<Div>::new();
    let size = RwSignal::new((1000.0f64, 700.0f64));
    let camera = RwSignal::new(Camera::default());
    let anim = StoredValue::new(0u64);
    let fullscreen = RwSignal::new(false);
    let intro = RwSignal::new(!reduce);

    let stop_anim = move || anim.update_value(|n| *n += 1);
    let animate_to = move |to: Camera| {
        stop_anim();
        if reduce {
            camera.set(to);
            return;
        }
        let id = anim.get_value();
        let from = camera.get_untracked();
        let start = now();
        raf_loop(move || {
            if anim.try_get_value() != Some(id) {
                return false;
            }
            let t = ((now() - start) / FLY_MS).min(1.0);
            camera.try_set(fly_to(from, to, t));
            t < 1.0
        });
    };
    let viewport_rect = move || {
        let (w, h) = size.get_untracked();
        Rect::new(0.0, 0.0, w, h)
    };
    let fit_camera = move || {
        let m = map.with_untracked(|m| (m.width, m.height));
        fit(Rect::new(0.0, 0.0, m.0, m.1), viewport_rect(), 24.0)
    };
    let focus_on = move |i: usize, zoom_in: bool| {
        let Some(p) = map.with_untracked(|m| m.stations.get(i).map(|s| s.pos)) else {
            return;
        };
        let cam = camera.get_untracked();
        let (w, h) = size.get_untracked();
        let screen = cam.world_to_screen(p);
        let inside =
            screen.x > 40.0 && screen.y > 40.0 && screen.x < w - 40.0 && screen.y < h - 40.0;
        if inside && !zoom_in {
            return;
        }
        let k = if zoom_in {
            cam.k.max(1.6)
        } else {
            cam.k.max(0.8)
        };
        animate_to(Camera::centered_on(p, k, viewport_rect()));
    };

    // Tamaño del viewport.
    let observer = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        let Some(el) = viewport.get() else { return };
        if observer.with_value(Option::is_some) {
            return;
        }
        size.set((f64::from(el.client_width()), f64::from(el.client_height())));
        let target = el.clone();
        let cb = Closure::<dyn FnMut()>::new(move || {
            size.try_set((
                f64::from(target.client_width()),
                f64::from(target.client_height()),
            ));
        });
        if let Ok(ro) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            ro.observe(&el);
            observer.set_value(Some((ro, cb)));
        }
        let _ = el.focus();
    });

    // Al abrir: encuadre completo o el commit seleccionado. No se persiste zoom ni paneo.
    let framed = StoredValue::new(false);
    Effect::new(move |_| {
        let n = map.with(|m| m.stations.len());
        size.track();
        if framed.get_value() || n == 0 || viewport.get().is_none() {
            return;
        }
        framed.set_value(true);
        let sel = selected
            .get_untracked()
            .and_then(|h| idx.with_untracked(|ix| ix.get(&h).copied()));
        match sel {
            Some(i) => {
                // Mismo encuadre horizontal que «ajustar», con el commit a un tercio de altura.
                focused.set(Some(i));
                let p = map.with_untracked(|m| m.stations[i].pos);
                let base = fit_camera();
                let (_, h) = size.get_untracked();
                camera.set(Camera {
                    // Sin hueco vacío por encima del primer commit.
                    y: (h / 3.0 - p.y * base.k).min(base.y),
                    ..base
                });
            }
            None => camera.set(fit_camera()),
        }
        if intro.get_untracked() {
            set_timeout(
                move || {
                    intro.try_set(false);
                },
                std::time::Duration::from_millis(520),
            );
        }
    });

    // Rango visible por bloques: el paneo no re-renderiza hasta cruzar un bloque.
    let range = Memo::new(move |_| {
        let cam = camera.get();
        let (w, h) = size.get();
        let vis = cam.visible_world(w, h);
        let len = map.with(|m| m.stations.len());
        visible_rows(vis.y, vis.y + vis.h, len)
    });
    let lod = Memo::new(move |_| Lod::for_zoom(camera.with(|c| c.k)));
    // Páginas al vuelo cuando la vista se acerca al final de lo cargado.
    // Una sola petición por longitud: mientras la página no llega, cruzar bloques no
    // vuelve a pedir la misma página.
    // La clave incluye el primer commit: si el historial se recarga con la misma longitud
    // (refresco o filtro), se vuelve a poder pedir.
    let requested_at = StoredValue::new(None::<(usize, Option<String>)>);
    Effect::new(move |_| {
        let (_, last) = range.get();
        let key = rows.with(|r| (r.len(), r.first().map(|r| r.hash.clone())));
        if has_more.get_untracked()
            && requested_at.with_value(|k| k.as_ref() != Some(&key))
            && wants_more(last, key.0)
        {
            requested_at.set_value(Some(key));
            on_load_more.run(());
        }
    });

    // Anuncios accesibles.
    Effect::new(move |prev: Option<bool>| {
        let active = filter_active.get();
        let n = match_count.get();
        if prev.is_some() {
            announce.set(if active {
                tf("graph_focus.matches", &[("n", n.to_string())])
            } else {
                t("graph_focus.filters_cleared")
            });
        }
        active
    });

    // ── Detalle del commit fijado (archivos) ──
    let detail = RwSignal::new(None::<CommitDetailDto>);
    Effect::new(move |_| {
        let Some(i) = pinned.get() else {
            detail.set(None);
            return;
        };
        let Some(hash) = rows.with_untracked(|r| r.get(i).map(|r| r.hash.clone())) else {
            return;
        };
        detail.set(None);
        let repo = repo.get_value();
        spawn(async move {
            if let Ok(d) = call(VcCommitDetail {
                repo,
                hash: hash.clone(),
                parent: None,
            })
            .await
                && rows
                    .try_with_untracked(|r| {
                        is_current_pin(r, pinned.try_get_untracked().flatten(), &hash)
                    })
                    .unwrap_or(false)
            {
                detail.try_set(Some(d));
            }
        });
    });

    let pin = move |i: usize| {
        pinned.set(Some(i));
        focused.set(Some(i));
        if let Some(summary) = rows.with_untracked(|r| r.get(i).map(|r| r.summary.clone())) {
            announce.set(tf("graph_focus.pinned", &[("commit", summary)]));
        }
    };

    let close = move || {
        on_close.run(());
    };
    on_cleanup(move || {
        anim.try_update_value(|n| *n += 1);
        observer.try_with_value(|o| {
            if let Some((ro, _)) = o {
                ro.disconnect();
            }
        });
        a11y::close_modal(modal);
        a11y::restore_focus(previous.clone());
    });

    let search_ref = NodeRef::<Input>::new();
    let modal_ref = NodeRef::<Div>::new();

    let zoom_center = move |factor: f64| {
        stop_anim();
        let (w, h) = size.get_untracked();
        camera.update(|c| *c = c.zoom_at(Point::new(w / 2.0, h / 2.0), factor));
    };

    // ── Teclado ──
    let on_key = move |e: web_sys::KeyboardEvent| {
        let key = e.key();
        let typing = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| crate::shortcuts::is_typing_target(&el.tag_name(), false));
        let modifier = e.ctrl_key() || e.meta_key();
        if modifier && !e.shift_key() && key.eq_ignore_ascii_case("f") {
            e.prevent_default();
            filter_open.set(true);
            if let Some(input) = search_ref.get_untracked() {
                let _ = input.focus();
                input.select();
            }
            return;
        }
        if key == "Escape" {
            e.prevent_default();
            e.stop_propagation();
            if view_menu.get_untracked() {
                view_menu.set(false);
            } else if typing {
                if let Some(el) = viewport.get_untracked() {
                    let _ = el.focus();
                }
            } else if pinned.get_untracked().is_some() {
                pinned.set(None);
                announce.set(t("graph_focus.unpinned"));
            } else {
                close();
            }
            return;
        }
        if typing || modifier || e.alt_key() {
            if key == "Tab"
                && let Some(el) = modal_ref
                    .get_untracked()
                    .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
            {
                a11y::trap_tab(&e, &el);
            }
            return;
        }
        let on_canvas = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| el.class_list().contains("gf-viewport"));
        match key.as_str() {
            "+" | "=" => zoom_center(1.25),
            "-" | "_" => zoom_center(0.8),
            "0" => animate_to(fit_camera()),
            "f" | "F" => fullscreen.update(|f| *f = !*f),
            "Enter" | " " if on_canvas => {
                if let Some(i) = focused.get_untracked() {
                    pin(i);
                }
            }
            "Tab" if !(on_canvas && focused.get_untracked().is_some()) => {
                if let Some(el) = modal_ref
                    .get_untracked()
                    .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    a11y::trap_tab(&e, &el);
                }
                return;
            }
            "ArrowDown" | "ArrowUp" | "ArrowLeft" | "ArrowRight" | "Home" | "End" | "Tab"
                if on_canvas =>
            {
                let cur = focused.get_untracked();
                let target = rows.with_untracked(|r| {
                    idx.with_untracked(|ix| {
                        map.with_untracked(|m| {
                            route.with_untracked(|rt| {
                                nav_target(&key, e.shift_key(), cur, r, ix, m, rt)
                            })
                        })
                    })
                });
                if let Some(i) = target {
                    focused.set(Some(i));
                    hover.set(None);
                    focus_on(i, false);
                    if let Some(text) = rows.with_untracked(|r| {
                        r.get(i).map(|r| {
                            let lines = map.with_untracked(|m| m.stations[i].branches.join(", "));
                            format!("{} · {} · {}", r.summary, r.author_name, lines)
                        })
                    }) {
                        announce.set(text);
                    }
                }
            }
            _ => return,
        }
        e.prevent_default();
    };

    // ── Ratón: paneo con inercia, rueda y doble clic ──
    let drag = StoredValue::new(None::<(f64, f64, f64, f64, f64)>); // x, y, vx, vy, t
    let moved = StoredValue::new(false);
    let local_point = move |cx: f64, cy: f64| -> Point {
        viewport
            .get_untracked()
            .map(|el| {
                let r = el.get_bounding_client_rect();
                Point::new(cx - r.left(), cy - r.top())
            })
            .unwrap_or(Point::new(cx, cy))
    };
    let on_down = move |e: web_sys::PointerEvent| {
        if e.button() != 0 {
            return;
        }
        stop_anim();
        moved.set_value(false);
        drag.set_value(Some((
            f64::from(e.client_x()),
            f64::from(e.client_y()),
            0.0,
            0.0,
            now(),
        )));
    };
    let on_move = move |e: web_sys::PointerEvent| {
        let Some((x, y, _, _, t0)) = drag.get_value() else {
            return;
        };
        let (nx, ny) = (f64::from(e.client_x()), f64::from(e.client_y()));
        let (dx, dy) = (nx - x, ny - y);
        if !moved.get_value() && dx.hypot(dy) > 2.0 {
            moved.set_value(true);
            // La captura empieza con el arrastre: si se hiciera al pulsar, el clic sobre
            // una estación llegaría al lienzo en vez de a la estación.
            if let Some(el) = e
                .current_target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            {
                let _ = el.set_pointer_capture(e.pointer_id());
            }
        }
        let dt = (now() - t0).max(1.0);
        camera.update(|c| *c = c.pan(dx, dy));
        drag.set_value(Some((nx, ny, dx / dt * 16.0, dy / dt * 16.0, now())));
    };
    let on_up = move |e: web_sys::PointerEvent| {
        if let Some(el) = e
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        {
            let _ = el.release_pointer_capture(e.pointer_id());
        }
        let Some((_, _, vx, vy, t0)) = drag.get_value() else {
            return;
        };
        drag.set_value(None);
        if reduce || now() - t0 > 80.0 || !moved.get_value() {
            return;
        }
        stop_anim();
        let id = anim.get_value();
        let mut v = (vx, vy);
        raf_loop(move || {
            if anim.try_get_value() != Some(id) {
                return false;
            }
            match inertia_step(v.0, v.1, 0.92) {
                Some(next) => {
                    v = next;
                    camera.try_update(|c| *c = c.pan(next.0, next.1));
                    true
                }
                None => false,
            }
        });
    };
    let on_wheel = move |e: web_sys::WheelEvent| {
        e.prevent_default();
        stop_anim();
        let p = local_point(f64::from(e.client_x()), f64::from(e.client_y()));
        if !e.ctrl_key() && e.delta_x().abs() > 0.0 {
            camera.update(|c| *c = c.pan(-e.delta_x(), -e.delta_y()));
        } else {
            camera.update(|c| *c = c.zoom_at(p, wheel_factor(e.delta_y())));
        }
    };

    // ── Pintado del mapa ──
    let tracks = move || {
        let (first, last) = range.get();
        let topo = style.get() == MapStyle::Topological;
        map.with(|m| {
            let a = m.track_start.get(first).copied().unwrap_or(m.tracks.len());
            let b = m.track_start.get(last).copied().unwrap_or(m.tracks.len());
            m.tracks[a..b]
                .iter()
                .map(|tr| {
                    let child = tr.child;
                    let parent = tr.parent.clone();
                    let color = lane_color(i64::from(tr.color));
                    let delay = if intro.get_untracked() {
                        format!("animation-delay: {}ms", (tr.row.min(40) * 9))
                    } else {
                        String::new()
                    };
                    let class = move || {
                        let parent_on = parent
                            .as_ref()
                            .and_then(|p| idx.with(|ix| ix.get(p).copied()))
                            .is_some_and(|pi| route.with(|r| r.get(pi).copied().unwrap_or(false)));
                        let on_route =
                            parent_on && route.with(|r| r.get(child).copied().unwrap_or(false));
                        let level = focus_state(
                            matches.with(|m| m.get(child).copied().unwrap_or(true)),
                            filter_active.get(),
                            on_route,
                            settings.with(|s| s.focus),
                        );
                        format!(
                            "gf-track {}{}",
                            level.class(),
                            if topo { " topo" } else { "" }
                        )
                    };
                    view! {
                        <path
                            class=class
                            d=tr.d.clone()
                            pathLength="1"
                            style=format!("--c: {color}; {delay}")
                            on:click=move |e: web_sys::MouseEvent| {
                                e.stop_propagation();
                                if moved.get_value() {
                                    return;
                                }
                                let tip = rows.with_untracked(|r| {
                                    idx.with_untracked(|ix| line_tip_of(r, ix, child))
                                });
                                filter.update(|f| f.isolate = Some(tip));
                            }
                        />
                    }
                })
                .collect_view()
        })
    };

    let stations = move || {
        let (first, last) = range.get();
        let lod_now = lod.get();
        let density = settings.with(|s| s.labels);
        let avatars = settings.with(|s| s.avatars) && gravatar_enabled.get() && lod_now != Lod::Low;
        let rail_x = map.with(|m| m.rail_x);
        let compact = density == GraphLabelDensityDto::Compact;
        rows.with(|rows| {
            map.with(|m| {
                (first..last)
                    .filter_map(|i| {
                        let s = m.stations.get(i)?;
                        let r = rows.get(i)?;
                        let (x, y) = (s.pos.x, s.pos.y);
                        let rad = s.radius();
                        let color = lane_color(i64::from(s.color));
                        let label = station_label(r, s.kind, &s.branches, lod_now, density, false);
                        let kind = match s.kind {
                            StationKind::Stop => "stop",
                            StationKind::Interchange => "interchange",
                            StationKind::Terminal => "terminal",
                        };
                        let class = move || {
                            let level = matches.with(|mm| {
                                route.with(|rt| {
                                    level_of(i, mm, filter_active.get(), rt, settings.with(|s| s.focus))
                                })
                            });
                            format!(
                                "gf-station {kind} {}{}{}{}",
                                level.class(),
                                if pinned.get() == Some(i) { " is-pinned" } else { "" },
                                if focused.get() == Some(i) { " is-focused" } else { "" },
                                if hover.get() == Some(i) { " is-hover" } else { "" },
                            )
                        };
                        let delay = if intro.get_untracked() {
                            format!("animation-delay: {}ms", 120 + i.min(40) * 8)
                        } else {
                            String::new()
                        };
                        let avatar = avatars
                            .then(|| gravatar_url(&r.author_email, 48))
                            .flatten()
                            .map(|url| {
                                let d = rad * 2.0 - 4.0;
                                view! {
                                    <image
                                        href=url
                                        x=-d / 2.0
                                        y=-d / 2.0
                                        width=d
                                        height=d
                                        clip-path="url(#gf-avatar-clip)"
                                        preserveAspectRatio="xMidYMid slice"
                                        on:error=move |e: web_sys::ErrorEvent| {
                                            if let Some(el) = e
                                                .target()
                                                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                                            {
                                                let _ = el.set_attribute("visibility", "hidden");
                                            }
                                        }
                                    />
                                }
                            });
                        let ini = initials(&r.author_name);
                        let badges = s.badges.clone();
                        let tags = !s.tags.is_empty();
                        let head = s.is_head;
                        let unpushed = r.unpushed;
                        let label_view = label.map(|text| {
                            let lx = if compact { x + rad + 8.0 } else { rail_x };
                            let guide = (!compact).then(|| {
                                view! {
                                    <line class="gf-guide" x1=x + rad + 4.0 y1=y x2=rail_x - 6.0 y2=y />
                                }
                            });
                            let mut bx = lx;
                            let badge_views = badges
                                .iter()
                                .map(|b| {
                                    let w = 10.0 + b.len() as f64 * 7.0;
                                    let v = view! {
                                        <g class="gf-badge" transform=format!("translate({bx} {})", y - 9.0)>
                                            <rect width=w height="18" rx="9" style=format!("fill: {color}") />
                                            <text x=w / 2.0 y="13" text-anchor="middle">{b.clone()}</text>
                                        </g>
                                    };
                                    bx += w + 5.0;
                                    v
                                })
                                .collect_view();
                            view! {
                                <g class="gf-label">
                                    {guide}
                                    {badge_views}
                                    <text class="gf-label-text" x=bx + 2.0 y=y + 4.0>{text}</text>
                                </g>
                            }
                        });
                        Some(view! {
                            <g class=class style=delay>
                                {label_view}
                                <g
                                    class="gf-node"
                                    transform=format!("translate({x} {y})")
                                    on:pointerenter=move |_| hover.set(Some(i))
                                    on:pointerleave=move |_| hover.set(None)
                                    on:click=move |e: web_sys::MouseEvent| {
                                        e.stop_propagation();
                                        if !moved.get_value() {
                                            pin(i);
                                        }
                                    }
                                    on:dblclick=move |e: web_sys::MouseEvent| {
                                        e.stop_propagation();
                                        focus_on(i, true);
                                    }
                                >
                                    {head.then(|| view! { <circle class="gf-here" r=rad + 7.0 /> })}
                                    <circle class="gf-pulse" r=rad + 3.0 style=format!("--c: {color}") />
                                    {(kind == "interchange").then(|| view! {
                                        <circle class="gf-ring-outer" r=rad + 3.5 style=format!("--c: {color}") />
                                    })}
                                    <circle
                                        class=if unpushed { "gf-dot unpushed" } else { "gf-dot" }
                                        r=rad
                                        style=format!("--c: {color}")
                                    />
                                    <text class="gf-initials" y="4" text-anchor="middle">{ini}</text>
                                    {avatar}
                                    {tags.then(|| view! {
                                        <rect class="gf-tag" x=rad - 3.0 y=-rad - 3.0 width="8" height="8" transform=format!("rotate(45 {} {})", rad + 1.0, -rad + 1.0) />
                                    })}
                                </g>
                            </g>
                        })
                    })
                    .collect_view()
            })
        })
    };

    let world_transform = move || {
        let c = camera.get();
        format!("translate({} {}) scale({})", c.x, c.y, c.k)
    };

    // ── Tarjeta ──
    let card = move || {
        let i = pinned.get().or(hover.get())?;
        let is_pinned = pinned.get() == Some(i);
        let (pos, rad, branches, kind, badges) = map.with(|m| {
            m.stations.get(i).map(|s| {
                (
                    s.pos,
                    s.radius(),
                    s.branches.clone(),
                    s.kind,
                    s.badges.clone(),
                )
            })
        })?;
        let r = rows.with(|r| r.get(i).cloned())?;
        // Solo la posición sigue a la cámara: el contenido de la tarjeta no se vuelve a
        // construir en cada fotograma de paneo o zoom.
        let placement = move || {
            let cam = camera.get();
            let (w, h) = size.get();
            let anchor = cam.world_to_screen(pos);
            let (p, side) = place_card(anchor, rad * cam.k, (CARD_W, CARD_H), (w, h));
            (p, side, w < NARROW)
        };
        let card_class = move || {
            let (_, side, narrow) = placement();
            format!(
                "gf-card {}{}{}",
                side.class(),
                if narrow { " sheet" } else { "" },
                if is_pinned { " pinned" } else { "" },
            )
        };
        let style = move || {
            let (p, _, narrow) = placement();
            if narrow {
                String::new()
            } else {
                format!("left: {}px; top: {}px", p.x, p.y)
            }
        };
        let color = lane_color(i64::from(r.color));
        let hash = r.hash.clone();
        let hash_copy = r.hash.clone();
        let hash_open = r.hash.clone();
        let hash_checkout = r.hash.clone();
        let parents = r.parents.clone();
        let interchange = kind == StationKind::Interchange;
        let body = detail.with(|d| {
            d.as_ref()
                .filter(|d| d.hash == hash)
                .map(|d| d.body.clone())
        });
        let files = detail.with(|d| {
            d.as_ref()
                .filter(|d| d.hash == hash)
                .map(|d| d.files.clone())
        });
        Some(view! {
            <div
                class=card_class
                style=style
                role=if is_pinned { "dialog" } else { "tooltip" }
                aria-label=move || t("graph_focus.card_aria")
                on:pointerdown=|e: web_sys::PointerEvent| e.stop_propagation()
                on:wheel=|e: web_sys::WheelEvent| e.stop_propagation()
            >
                <div class="gf-card-head">
                    <span class="gf-card-avatar" style=format!("--c: {color}")>
                        <Avatar name=r.author_name.clone() email=r.author_email.clone() size=36 />
                    </span>
                    <div class="gf-card-who">
                        <strong>{r.author_name.clone()}</strong>
                        <span class="muted">{r.author_email.clone()}</span>
                        <span class="muted" title=format_date(&r.date)>
                            {format!("{} · {}", relative_time(&r.date), format_date(&r.date))}
                        </span>
                    </div>
                    {is_pinned.then(|| view! {
                        <button
                            class="btn ghost sm icon-only"
                            type="button"
                            aria-label=move || t("graph_focus.unpin")
                            title=move || t("graph_focus.unpin")
                            on:click=move |_| pinned.set(None)
                        >
                            <Icon name="close" />
                        </button>
                    })}
                </div>
                <p class="gf-card-msg">{r.summary.clone()}</p>
                {body.filter(|b| !b.trim().is_empty()).map(|b| view! { <pre class="gf-card-body">{b}</pre> })}
                <div class="gf-card-chips">
                    <button
                        class="gf-hash mono"
                        type="button"
                        title=move || t("graph.copy_hash")
                        on:click=move |_| {
                            copy_to_clipboard(&hash_copy);
                            store.toast(ToastKind::Success, t("graph_focus.hash_copied"), None);
                        }
                    >
                        <Icon name="copy" />
                        {r.short_hash.clone()}
                    </button>
                    {interchange.then(|| view! { <span class="gf-chip interchange">{move || t("graph_focus.interchange")}</span> })}
                    {badges.into_iter().zip(branches.iter().cloned()).map(|(b, name)| view! {
                        <span class="gf-chip line" style=format!("--c: {color}")><b>{b}</b>{name}</span>
                    }).collect_view()}
                    {branches.iter().skip(1).filter(|_| kind == StationKind::Stop).cloned().map(|name| view! {
                        <span class="gf-chip">{name}</span>
                    }).collect_view()}
                </div>
                {(parents.len() > 1).then(|| {
                    let list = parents.clone();
                    view! {
                        <div class="gf-card-parents">
                            <span class="muted">{move || t("graph_focus.parents")}</span>
                            {list.into_iter().map(|p| {
                                let short: String = p.chars().take(7).collect();
                                let target = p.clone();
                                view! {
                                    <button
                                        class="gf-hash mono"
                                        type="button"
                                        on:click=move |_| {
                                            if let Some(pi) = idx.with_untracked(|ix| ix.get(&target).copied()) {
                                                pin(pi);
                                                focus_on(pi, false);
                                            }
                                        }
                                    >
                                        {short}
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    }
                })}
                {is_pinned.then(|| match files.clone() {
                    None => view! { <p class="muted gf-card-files">{move || t("graph_focus.loading_files")}</p> }.into_any(),
                    Some(files) => {
                        let total = files.len();
                        view! {
                            <ul class="gf-card-files">
                                {files.into_iter().take(6).map(|f| view! {
                                    <li>
                                        <span class=format!("gf-file-status s-{}", f.status.to_lowercase())>{f.status.clone()}</span>
                                        <span class="ellipsis mono">{f.path.clone()}</span>
                                        <span class="gf-add">{format!("+{}", f.additions)}</span>
                                        <span class="gf-del">{format!("−{}", f.deletions)}</span>
                                    </li>
                                }).collect_view()}
                                {(total > 6).then(|| view! {
                                    <li class="muted">{tf("graph_focus.more_files", &[("n", (total - 6).to_string())])}</li>
                                })}
                            </ul>
                        }.into_any()
                    }
                })}
                {(!is_pinned).then(|| view! { <p class="gf-card-hint muted">{move || t("graph_focus.click_to_pin")}</p> })}
                {is_pinned.then(|| view! {
                    <div class="gf-card-actions">
                        <button class="btn sm primary" type="button" on:click=move |_| on_open_detail.run(hash_open.clone())>
                            {move || t("graph_focus.open_detail")}
                        </button>
                        <button
                            class="btn sm"
                            type="button"
                            on:click=move |_| filter.update(|f| f.isolate = Some(i))
                        >
                            {move || t("graph_focus.follow_route")}
                        </button>
                        <button
                            class="btn sm"
                            type="button"
                            on:click=move |_| {
                                let repo = repo.get_value();
                                let reference = hash_checkout.clone();
                                spawn(async move {
                                    match call(Checkout { repo: repo.clone(), reference }).await {
                                        Ok(()) => {
                                            store.toast(ToastKind::Success, t("graph.checkout_done"), Some(t("graph.checkout_moved")));
                                            store.refresh(&repo);
                                        }
                                        Err(e) => store.report(&e, &t("graph.checkout_failed")),
                                    }
                                });
                            }
                        >
                            {move || t("graph_focus.checkout")}
                        </button>
                    </div>
                })}
            </div>
        })
    };

    // ── Minimapa ──
    let mini_scale = Memo::new(move |_| map.with(|m| (m.width.max(1.0), m.height.max(1.0))));
    let mini_paths = Memo::new(move |_| {
        map.with(|m| {
            let stride = sample_stride(m.stations.len(), MINI_POINTS);
            let mut by_color: Vec<String> = vec![String::new(); 8];
            for s in m.stations.iter().step_by(stride) {
                let c = (s.color % 8) as usize;
                by_color[c].push_str(&format!("M{:.0} {:.0}h0", s.pos.x, s.pos.y));
            }
            by_color
        })
    });
    // Caja fija: el historial es mucho más alto que ancho y con su proporción real el
    // minimapa sería una franja; se escala cada eje por separado.
    let mini_dims = Memo::new(move |_| {
        let (w, h) = mini_scale.get();
        let natural = MINI_W * h / w;
        (MINI_W, natural.clamp(60.0, MINI_H))
    });
    let mini_rect = move || {
        let cam = camera.get();
        let (w, h) = size.get();
        world_to_minimap(cam.visible_world(w, h), mini_dims.get(), mini_scale.get())
    };
    let mini_drag = StoredValue::new(false);
    let mini_jump = move |e: &web_sys::PointerEvent| {
        let Some(el) = e
            .current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        else {
            return;
        };
        let r = el.get_bounding_client_rect();
        let p = Point::new(
            f64::from(e.client_x()) - r.left(),
            f64::from(e.client_y()) - r.top(),
        );
        let world = minimap_to_world(p, mini_dims.get_untracked(), mini_scale.get_untracked());
        stop_anim();
        let k = camera.get_untracked().k;
        camera.set(Camera::centered_on(world, k, viewport_rect()));
    };
    let mini_key = move |e: web_sys::KeyboardEvent| {
        let (w, h) = size.get_untracked();
        let (dx, dy) = match e.key().as_str() {
            "ArrowUp" => (0.0, h * 0.2),
            "ArrowDown" => (0.0, -h * 0.2),
            "ArrowLeft" => (w * 0.2, 0.0),
            "ArrowRight" => (-w * 0.2, 0.0),
            _ => return,
        };
        e.prevent_default();
        e.stop_propagation();
        camera.update(|c| *c = c.pan(dx, dy));
    };

    // ── Barra superior ──
    let current_branch = Memo::new(move |_| {
        head_row
            .get()
            .and_then(|h| map.with(|m| m.stations.get(h).and_then(|s| s.branches.first().cloned())))
    });
    let zoom_pct = move || format!("{:.0}%", camera.with(|c| c.k) * 100.0);
    let jump_match = move |forward: bool| {
        let from = focused.get_untracked();
        if let Some(i) = matches.with_untracked(|m| next_match(m, from, forward)) {
            focused.set(Some(i));
            focus_on(i, false);
        }
    };
    let quick = move |key: ChipKey| {
        let get: fn(&MapFilter) -> bool = match key {
            ChipKey::Mine => |f| f.quick.mine,
            ChipKey::Unpushed => |f| f.quick.unpushed,
            ChipKey::Remote => |f| f.quick.remote,
            ChipKey::Worktree => |f| f.quick.worktree,
            ChipKey::Tag => |f| f.quick.tag,
            _ => |f| f.merges_only,
        };
        view! {
            <button
                class="gf-toggle"
                type="button"
                aria-pressed=move || filter.with(get).to_string()
                on:click=move |_| {
                    filter.update(|f| match key {
                        ChipKey::Mine => f.quick.mine = !f.quick.mine,
                        ChipKey::Unpushed => f.quick.unpushed = !f.quick.unpushed,
                        ChipKey::Remote => f.quick.remote = !f.quick.remote,
                        ChipKey::Worktree => f.quick.worktree = !f.quick.worktree,
                        ChipKey::Tag => f.quick.tag = !f.quick.tag,
                        _ => f.merges_only = !f.merges_only,
                    })
                }
            >
                {move || chip_name(key)}
            </button>
        }
    };
    let chip_label = move |key: ChipKey, value: String| -> String {
        let name = chip_name(key);
        if value.is_empty() {
            name
        } else {
            format!("{name}: {value}")
        }
    };

    let mode_button = move |mode: GraphFocusModeDto, label: fn() -> String| {
        view! {
            <button
                class="gf-seg"
                type="button"
                role="radio"
                aria-checked=move || (settings.with(|s| s.focus) == mode).to_string()
                on:click=move |_| {
                    let mut next = settings.get_untracked();
                    next.focus = mode;
                    save(next);
                }
            >
                {move || label()}
            </button>
        }
    };

    let origin_style = origin
        .map(|(x, y)| format!("--gf-origin-x: {x}px; --gf-origin-y: {y}px;"))
        .unwrap_or_default();
    let used_lines =
        Memo::new(move |_| map.with(|m| m.lines.iter().take(24).cloned().collect::<Vec<_>>()));
    let visible_list = move || {
        let (first, last) = range.get();
        rows.with(|rows| {
            rows[first.min(rows.len())..last.min(rows.len())]
                .iter()
                .enumerate()
                .map(|(k, r)| {
                    let i = first + k;
                    let text = format!(
                        "{} · {} · {}",
                        r.summary,
                        r.author_name,
                        relative_time(&r.date)
                    );
                    view! {
                        <div
                            id=format!("gf-st-{i}")
                            role="option"
                            aria-selected=move || (pinned.get() == Some(i)).to_string()
                        >
                            {text}
                        </div>
                    }
                })
                .collect_view()
        })
    };

    view! {
        <div
            class="gf-overlay"
            on:mousedown=move |e| {
                if e.target().is_some() && e.target() == e.current_target() {
                    close();
                }
            }
        >
            <div
                class=move || format!(
                    "gf-modal {}{} {}",
                    if fullscreen.get() { "is-fullscreen" } else { "" },
                    if intro.get() { " gf-intro" } else { "" },
                    lod.get().class(),
                )
                style=origin_style
                role="dialog"
                aria-modal="true"
                aria-labelledby=title_id.clone()
                aria-describedby=desc_id.clone()
                node_ref=modal_ref
                on:keydown=on_key
            >
                <header class="gf-top">
                    <div class="gf-title">
                        <span class="icon" aria-hidden="true"><Icon name="branch" /></span>
                        <h2 id=title_id.clone()>{move || t("graph_focus.title")}</h2>
                        <span class="gf-repo">{repo_name.clone()}</span>
                        {move || current_branch.get().map(|b| view! { <span class="gf-current">{b}</span> })}
                    </div>
                    <p id=desc_id.clone() class="sr-only">{move || t("graph_focus.description")}</p>
                    <div class="gf-search">
                        <span class="icon" aria-hidden="true"><Icon name="search" /></span>
                        <input
                            node_ref=search_ref
                            type="search"
                            placeholder=move || t("graph_focus.search")
                            aria-label=move || t("graph_focus.search")
                            prop:value=move || filter.with(|f| f.text.clone())
                            on:input=move |e| {
                                let v = event_target_value(&e);
                                filter.update(|f| f.text = v);
                            }
                            on:keydown=move |e: web_sys::KeyboardEvent| {
                                if e.key() == "Enter" {
                                    e.prevent_default();
                                    jump_match(!e.shift_key());
                                }
                            }
                        />
                        <Show when=move || filter_active.get()>
                            <span class="gf-count" aria-hidden="true">
                                {move || tf("graph_focus.matches", &[("n", match_count.get().to_string())])}
                            </span>
                        </Show>
                    </div>
                    <button
                        class="btn ghost sm"
                        type="button"
                        aria-expanded=move || filter_open.get().to_string()
                        aria-controls="gf-filters"
                        on:click=move |_| filter_open.update(|o| *o = !*o)
                    >
                        <span class="icon" aria-hidden="true"><Icon name="filter" /></span>
                        {move || format!(" {}", t("graph_focus.filters"))}
                    </button>
                    <div class="gf-menu-wrap">
                        <button
                            class="btn ghost sm"
                            type="button"
                            aria-expanded=move || view_menu.get().to_string()
                            aria-controls="gf-view-menu"
                            on:click=move |_| view_menu.update(|o| *o = !*o)
                        >
                            <span class="icon" aria-hidden="true"><Icon name="layers" /></span>
                            {move || format!(" {}", t("graph_focus.view"))}
                        </button>
                        <Show when=move || view_menu.get()>
                            <div id="gf-view-menu" class="gf-menu" role="group" aria-label=move || t("graph_focus.view")>
                                <label class="gf-menu-row">
                                    <span>{move || t("graph_focus.layout")}</span>
                                    <select
                                        on:change=move |e| {
                                            let mut next = settings.get_untracked();
                                            next.layout = if event_target_value(&e) == "topological" {
                                                GraphLayoutModeDto::Topological
                                            } else {
                                                GraphLayoutModeDto::Metro
                                            };
                                            save(next);
                                        }
                                    >
                                        <option value="metro" selected=move || settings.with(|s| s.layout == GraphLayoutModeDto::Metro)>
                                            {move || t("graph_focus.layout_metro")}
                                        </option>
                                        <option value="topological" selected=move || settings.with(|s| s.layout == GraphLayoutModeDto::Topological)>
                                            {move || t("graph_focus.layout_topological")}
                                        </option>
                                    </select>
                                </label>
                                <label class="gf-menu-row">
                                    <span>{move || t("graph_focus.labels")}</span>
                                    <select
                                        on:change=move |e| {
                                            let mut next = settings.get_untracked();
                                            next.labels = match event_target_value(&e).as_str() {
                                                "compact" => GraphLabelDensityDto::Compact,
                                                "hidden" => GraphLabelDensityDto::Hidden,
                                                _ => GraphLabelDensityDto::Full,
                                            };
                                            save(next);
                                        }
                                    >
                                        <option value="full" selected=move || settings.with(|s| s.labels == GraphLabelDensityDto::Full)>
                                            {move || t("graph_focus.labels_full")}
                                        </option>
                                        <option value="compact" selected=move || settings.with(|s| s.labels == GraphLabelDensityDto::Compact)>
                                            {move || t("graph_focus.labels_compact")}
                                        </option>
                                        <option value="hidden" selected=move || settings.with(|s| s.labels == GraphLabelDensityDto::Hidden)>
                                            {move || t("graph_focus.labels_hidden")}
                                        </option>
                                    </select>
                                </label>
                                <label class="gf-menu-row check">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || settings.with(|s| s.avatars)
                                        on:change=move |e| {
                                            let mut next = settings.get_untracked();
                                            next.avatars = event_target_checked(&e);
                                            save(next);
                                        }
                                    />
                                    <span>{move || t("graph_focus.avatars")}</span>
                                </label>
                                <label class="gf-menu-row check">
                                    <input
                                        type="checkbox"
                                        prop:checked=move || settings.with(|s| s.minimap)
                                        on:change=move |e| {
                                            let mut next = settings.get_untracked();
                                            next.minimap = event_target_checked(&e);
                                            save(next);
                                        }
                                    />
                                    <span>{move || t("graph_focus.minimap")}</span>
                                </label>
                            </div>
                        </Show>
                    </div>
                    <div class="gf-zoom" role="group" aria-label=move || t("graph_focus.zoom")>
                        <button class="btn ghost sm icon-only" type="button" aria-label=move || t("graph_focus.zoom_out") title=move || t("graph_focus.zoom_out") on:click=move |_| zoom_center(0.8)>
                            <Icon name="minus" />
                        </button>
                        <output
                            class="gf-zoom-value mono"
                            aria-label=move || t("graph_focus.zoom")
                            aria-live="off"
                            title=format!("{:.0}%–{:.0}%", MIN_ZOOM * 100.0, MAX_ZOOM * 100.0)
                        >
                            {zoom_pct}
                        </output>
                        <button class="btn ghost sm icon-only" type="button" aria-label=move || t("graph_focus.zoom_in") title=move || t("graph_focus.zoom_in") on:click=move |_| zoom_center(1.25)>
                            <Icon name="plus" />
                        </button>
                        <button class="btn ghost sm icon-only" type="button" aria-label=move || t("graph_focus.fit") title=move || t("graph_focus.fit") on:click=move |_| animate_to(fit_camera())>
                            <Icon name="fit" />
                        </button>
                    </div>
                    <button
                        class="btn ghost sm icon-only gf-fullscreen"
                        type="button"
                        aria-pressed=move || fullscreen.get().to_string()
                        aria-label=move || if fullscreen.get() { t("graph_focus.exit_fullscreen") } else { t("graph_focus.fullscreen") }
                        title=move || if fullscreen.get() { t("graph_focus.exit_fullscreen") } else { t("graph_focus.fullscreen") }
                        on:click=move |_| fullscreen.update(|f| *f = !*f)
                    >
                        {move || if fullscreen.get() {
                            view! { <Icon name="fullscreen-exit" /> }.into_any()
                        } else {
                            view! { <Icon name="fullscreen" /> }.into_any()
                        }}
                    </button>
                    <button
                        class="btn ghost sm icon-only gf-close"
                        type="button"
                        aria-label=move || t("common.close")
                        title=move || t("common.close")
                        on:click=move |_| close()
                    >
                        <Icon name="close" />
                    </button>
                </header>
                <Show when=move || filter_open.get() || filter_active.get()>
                    <div id="gf-filters" class="gf-filters" role="group" aria-label=move || t("graph_focus.filters")>
                        <Show when=move || filter_open.get()>
                            <div class="gf-filter-row">
                                <input
                                    class="gf-author"
                                    type="text"
                                    placeholder=move || t("graph_focus.author")
                                    aria-label=move || t("graph_focus.author")
                                    prop:value=move || filter.with(|f| f.author.clone())
                                    on:input=move |e| {
                                        let v = event_target_value(&e);
                                        filter.update(|f| f.author = v);
                                    }
                                />
                                {quick(ChipKey::Mine)}
                                {quick(ChipKey::Unpushed)}
                                {quick(ChipKey::Remote)}
                                {quick(ChipKey::Worktree)}
                                {quick(ChipKey::Tag)}
                                {quick(ChipKey::Merges)}
                                <span class="grow"></span>
                                <span class="muted gf-focus-label">{move || t("graph_focus.focus")}</span>
                                <div class="gf-segmented" role="radiogroup" aria-label=move || t("graph_focus.focus")>
                                    {mode_button(GraphFocusModeDto::Context, || t("graph_focus.focus_context"))}
                                    {mode_button(GraphFocusModeDto::Dimmed, || t("graph_focus.focus_dimmed"))}
                                    {mode_button(GraphFocusModeDto::Hide, || t("graph_focus.focus_hide"))}
                                </div>
                            </div>
                        </Show>
                        <Show when=move || filter_active.get()>
                            <div class="gf-chips">
                                {move || filter.with(MapFilter::chips).into_iter().map(|(key, value)| {
                                    let label = chip_label(key, value);
                                    let aria = tf("graph_focus.remove_filter", &[("filter", label.clone())]);
                                    view! {
                                        <span class="gf-chip active">
                                            {label}
                                            <button
                                                type="button"
                                                class="gf-chip-x"
                                                aria-label=aria
                                                on:click=move |_| filter.update(|f| *f = f.without(key))
                                            >
                                                "×"
                                            </button>
                                        </span>
                                    }
                                }).collect_view()}
                                <span class="gf-count">{move || tf("graph_focus.matches", &[("n", match_count.get().to_string())])}</span>
                                <button class="btn ghost sm" type="button" on:click=move |_| filter.update(|f| *f = f.cleared())>
                                    {move || t("graph_focus.clear_filters")}
                                </button>
                            </div>
                        </Show>
                    </div>
                </Show>
                <div
                    class=move || format!("gf-viewport{}", if drag.with_value(Option::is_some) { " dragging" } else { "" })
                    node_ref=viewport
                    tabindex="0"
                    role="listbox"
                    aria-label=move || t("graph_focus.canvas_aria")
                    aria-describedby=desc_id.clone()
                    aria-activedescendant=move || focused.get().map(|i| format!("gf-st-{i}")).unwrap_or_default()
                    on:pointerdown=on_down
                    on:pointermove=on_move
                    on:pointerup=on_up
                    on:pointercancel=on_up
                    on:wheel=on_wheel
                    on:dblclick=move |_| animate_to(fit_camera())
                    on:click=move |_| {
                        if !moved.get_value() {
                            hover.set(None);
                        }
                    }
                >
                    <svg class="gf-svg" width="100%" height="100%" aria-hidden="true">
                        <defs>
                            <clipPath id="gf-avatar-clip" clipPathUnits="objectBoundingBox">
                                <circle cx="0.5" cy="0.5" r="0.5" />
                            </clipPath>
                        </defs>
                        <g transform=world_transform>
                            <g class="gf-tracks">{tracks}</g>
                            <g class="gf-stations">{stations}</g>
                        </g>
                    </svg>
                    <div class="sr-only">{visible_list}</div>
                    {card}
                    <Show when=move || settings.with(|s| s.minimap)>
                        <div
                            class="gf-minimap"
                            tabindex="0"
                            role="group"
                            aria-label=move || t("graph_focus.minimap_aria")
                            style=move || {
                                let (w, h) = mini_dims.get();
                                format!("width: {w}px; height: {h}px")
                            }
                            on:pointerdown=move |e: web_sys::PointerEvent| {
                                e.stop_propagation();
                                if let Some(el) = e.current_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                                    let _ = el.set_pointer_capture(e.pointer_id());
                                }
                                mini_drag.set_value(true);
                                mini_jump(&e);
                            }
                            on:pointermove=move |e: web_sys::PointerEvent| {
                                if mini_drag.get_value() {
                                    mini_jump(&e);
                                }
                            }
                            on:pointerup=move |_| mini_drag.set_value(false)
                            on:pointercancel=move |_| mini_drag.set_value(false)
                            on:wheel=|e: web_sys::WheelEvent| e.stop_propagation()
                            on:dblclick=|e: web_sys::MouseEvent| e.stop_propagation()
                            on:keydown=mini_key
                        >
                            <svg
                                width="100%"
                                height="100%"
                                viewBox=move || {
                                    let (w, h) = mini_scale.get();
                                    format!("0 0 {w} {h}")
                                }
                                preserveAspectRatio="none"
                                aria-hidden="true"
                            >
                                {move || mini_paths.get().into_iter().enumerate().filter(|(_, d)| !d.is_empty()).map(|(c, d)| {
                                    view! {
                                        <path d=d class="gf-mini-dots" style=format!("--c: {}", lane_color(c as i64)) />
                                    }
                                }).collect_view()}
                            </svg>
                            <div
                                class="gf-mini-view"
                                style=move || {
                                    let r = mini_rect();
                                    format!("left: {}px; top: {}px; width: {}px; height: {}px", r.x, r.y, r.w.max(4.0), r.h.max(4.0))
                                }
                            ></div>
                        </div>
                    </Show>
                </div>
                <footer class="gf-bottom">
                    <div class="gf-legend" role="group" aria-label=move || t("graph_focus.legend")>
                        {move || used_lines.get().into_iter().map(|l| {
                            let color = lane_color(i64::from(l.color));
                            let tip = l.tip;
                            view! {
                                <button
                                    class="gf-line"
                                    type="button"
                                    aria-pressed=move || (filter.with(|f| f.isolate) == Some(tip)).to_string()
                                    title=move || t("graph_focus.isolate_line")
                                    on:click=move |_| {
                                        filter.update(|f| {
                                            f.isolate = if f.isolate == Some(tip) { None } else { Some(tip) };
                                        });
                                        focused.set(Some(tip));
                                        focus_on(tip, false);
                                    }
                                >
                                    <b style=format!("background: {color}")>{l.badge.clone()}</b>
                                    <span class="ellipsis">{l.name.clone()}</span>
                                </button>
                            }
                        }).collect_view()}
                    </div>
                    <Show when=move || has_more.get()>
                        <button class="btn ghost sm" type="button" on:click=move |_| on_load_more.run(())>
                            {move || t("graph_focus.load_more")}
                        </button>
                    </Show>
                    <span class="gf-keys muted">{move || t("graph_focus.keys")}</span>
                </footer>
                <div class="sr-only" aria-live="polite" role="status">{move || announce.get()}</div>
            </div>
        </div>
    }
}
