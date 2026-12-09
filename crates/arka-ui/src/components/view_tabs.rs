//! #230: barra de pestañas del repositorio.
//!
//! Las pestañas nunca se parten en varias líneas. Si no caben (p. ej. con el asistente
//! abierto), la barra se desplaza en horizontal: un `ResizeObserver` detecta el desborde,
//! los bordes ocultos muestran un degradado y un botón, y la pestaña activa se revela
//! siempre. Todas siguen en el mismo `tablist`, así que el patrón ARIA *tabs* (flechas,
//! `Inicio`/`Fin`, tabindex itinerante) funciona igual con o sin desborde.

use leptos::ev;
use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use crate::i18n::t;
use crate::icons::Icon;
use crate::store::RepoView;
use crate::tab_strip::{EDGE_PAD, key_target, overflow_edges, page_step, reveal_offset};

/// Una pestaña: vista, icono y nombre. El nombre llama a `t` con la clave literal para que
/// el test de claves huérfanas de i18n la encuentre.
type TabSpec = (RepoView, &'static str, fn() -> String);

const TABS: [TabSpec; 12] = [
    (RepoView::Graph, "branch", || t("repo.history")),
    (RepoView::Changes, "file", || t("repo.changes")),
    (RepoView::Activity, "chart", || t("repo.activity")),
    (RepoView::GitHub, "pull-request", || t("repo.github")),
    (RepoView::Memory, "memory", || t("repo.memory")),
    (RepoView::Health, "health", || t("repo.health")),
    (RepoView::Reflog, "history", || t("repo.reflog")),
    (RepoView::Submodules, "package", || t("repo.submodules")),
    (RepoView::Hooks, "webhook", || t("repo.hooks")),
    (RepoView::Compare, "swap", || t("repo.compare")),
    (RepoView::Review, "eye", || t("repo.review")),
    (RepoView::Notes, "note", || t("repo.notes")),
];

fn index_of(view: RepoView) -> usize {
    TABS.iter().position(|(v, ..)| *v == view).unwrap_or(0)
}

/// Pestaña `i` dentro de la barra (por atributo, sin depender de la clase `active`).
fn tab_at(list: &web_sys::HtmlDivElement, i: usize) -> Option<web_sys::HtmlElement> {
    list.query_selector(&format!("[data-tab-index='{i}']"))
        .ok()
        .flatten()
        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
}

fn sync_edges(list: &web_sys::HtmlDivElement, edges: RwSignal<(bool, bool)>) {
    let next = overflow_edges(
        list.scroll_left().into(),
        list.client_width().into(),
        list.scroll_width().into(),
    );
    if edges.try_get_untracked() != Some(next) {
        edges.try_set(next);
    }
}

/// Desplaza la barra lo justo para que la pestaña `i` quede entera a la vista.
fn reveal(list: &web_sys::HtmlDivElement, i: usize) {
    let Some(tab) = tab_at(list, i) else { return };
    let start = f64::from(tab.offset_left());
    let end = start + f64::from(tab.offset_width());
    if let Some(left) = reveal_offset(
        start,
        end,
        list.scroll_left().into(),
        list.client_width().into(),
        list.scroll_width().into(),
        EDGE_PAD,
    ) {
        list.set_scroll_left(left.round() as i32);
    }
}

#[component]
pub fn ViewTabs(
    view: RwSignal<RepoView>,
    /// Cambios pendientes: se muestran en una insignia junto a «Cambios».
    #[prop(into)]
    changes: Signal<usize>,
) -> impl IntoView {
    let list = NodeRef::<Div>::new();
    let edges = RwSignal::new((false, false));

    // El ResizeObserver cubre el redimensionado de la ventana y de los paneles laterales.
    let observer = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        let Some(el) = list.get() else { return };
        if observer.with_value(Option::is_some) {
            return;
        }
        let target = el.clone();
        let cb = Closure::<dyn FnMut()>::new(move || {
            sync_edges(&target, edges);
            if let Some(v) = view.try_get_untracked() {
                reveal(&target, index_of(v));
            }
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

    // La pestaña activa se revela al cambiar (clic, flechas, atajos o paleta) y cuando la
    // insignia de cambios altera el ancho del contenido.
    Effect::new(move |_| {
        let i = index_of(view.get());
        changes.track();
        let Some(el) = list.get() else { return };
        reveal(&el, i);
        sync_edges(&el, edges);
    });

    let on_keydown = move |e: ev::KeyboardEvent| {
        let current = index_of(view.get_untracked());
        let Some(next) = key_target(&e.key(), current, TABS.len()) else {
            return;
        };
        e.prevent_default();
        view.set(TABS[next].0);
        if let Some(tab) = list.get_untracked().and_then(|el| tab_at(&el, next)) {
            let _ = tab.focus();
        }
    };

    // Rueda vertical → desplazamiento horizontal, solo si hay algo oculto.
    let on_wheel = move |e: ev::WheelEvent| {
        let (left, right) = edges.get_untracked();
        if !(left || right) || e.delta_x().abs() > e.delta_y().abs() {
            return;
        }
        let Some(el) = list.get_untracked() else {
            return;
        };
        e.prevent_default();
        el.set_scroll_left(el.scroll_left() + e.delta_y().round() as i32);
    };

    let step = move |dir: i32| {
        let Some(el) = list.get_untracked() else {
            return;
        };
        let delta = page_step(el.client_width().into()).round() as i32;
        el.set_scroll_left(el.scroll_left() + dir * delta);
    };

    let tabs = TABS
        .iter()
        .enumerate()
        .map(|(i, &(v, icon, label))| {
            let active = move || view.get() == v;
            let badge = (v == RepoView::Changes).then_some(move || {
                let n = changes.get();
                (n > 0).then(|| {
                    view! {
                        <span class="viewtab-badge" aria-hidden="true">{n}</span>
                        // El nombre accesible sigue siendo «Cambios (n)».
                        <span class="sr-only">{format!(" ({n})")}</span>
                    }
                })
            });
            view! {
                <button
                    type="button"
                    role="tab"
                    id=format!("repo-tab-{i}")
                    data-tab-index=i.to_string()
                    aria-selected=move || active().to_string()
                    tabindex=move || if active() { "0" } else { "-1" }
                    class=move || if active() { "viewtab active" } else { "viewtab" }
                    on:click=move |_| view.set(v)
                >
                    <Icon name=icon />
                    <span class="viewtab-label">{move || label()}</span>
                    {badge}
                </button>
            }
        })
        .collect_view();

    view! {
        <div
            class="viewtabs-bar"
            class:overflow-left=move || edges.get().0
            class:overflow-right=move || edges.get().1
        >
            <button
                type="button"
                class="viewtabs-scroll left"
                tabindex="-1"
                aria-hidden="true"
                title=move || t("repo.tabs_scroll_left")
                on:click=move |_| step(-1)
            >
                <Icon name="chevron-left" />
            </button>
            <div
                class="viewtabs"
                role="tablist"
                aria-label=move || t("repo.tabs_label")
                node_ref=list
                on:keydown=on_keydown
                on:wheel=on_wheel
                on:scroll=move |_| {
                    if let Some(el) = list.get_untracked() {
                        sync_edges(&el, edges);
                    }
                }
            >
                {tabs}
            </div>
            <button
                type="button"
                class="viewtabs-scroll right"
                tabindex="-1"
                aria-hidden="true"
                title=move || t("repo.tabs_scroll_right")
                on:click=move |_| step(1)
            >
                <Icon name="chevron-right" />
            </button>
        </div>
    }
}
