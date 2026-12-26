//! #230 / #256 / #281: barra de pestañas del repositorio.
//!
//! Las pestañas nunca se parten en varias líneas ni se muestran cortadas. La barra muestra
//! solo las principales ([`PRIMARY_VIEWS`]: Historial, Cambios, GitHub y Salud) que
//! quepan en su ancho, y el resto pasa al menú «Herramientas ▾» al final. La pestaña
//! activa siempre está a la vista: si estaba en el menú, ocupa el sitio de la última
//! visible. Un `ResizeObserver` (barra y pestañas) mide los anchos y recalcula el reparto
//! con [`fit_tabs`], que es lógica pura y probada.
//!
//! Todas las pestañas siguen en el mismo `tablist` (las desbordadas, con `hidden`), así que
//! las flechas, `Inicio` y `Fin` recorren las doce como antes (#375: salvo las ocultas, que no
//! se muestran ni en la barra ni en el menú). El botón «Herramientas» anuncia el
//! menú con `aria-haspopup`/`aria-expanded`; sus elementos son `menuitemradio` y se
//! recorren con flechas, `Inicio` y `Fin`; `Escape` lo cierra y devuelve el foco al botón.

use leptos::ev;
use leptos::html::{Button, Div};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use crate::i18n::t;
use crate::icons::Icon;
use crate::repo_bars::{PRIMARY_VIEWS, VIEW_ORDER};
use crate::store::{RepoView, ViewContext};
use crate::tab_strip::{TabFit, enabled_key_target, fit_shown_tabs, menu_key_target};

/// Una pestaña: vista, icono y nombre. El nombre llama a `t` con la clave literal para que
/// el test de claves huérfanas de i18n la encuentre.
type TabSpec = (RepoView, &'static str, fn() -> String);

/// Icono y nombre de cada vista.
const fn spec(view: RepoView) -> TabSpec {
    match view {
        RepoView::Graph => (view, "branch", || t("repo.history")),
        RepoView::Changes => (view, "file", || t("repo.changes")),
        RepoView::GitHub => (view, "pull-request", || t("repo.github")),
        RepoView::Health => (view, "health", || t("repo.health")),
        RepoView::Activity => (view, "chart", || t("repo.activity")),
        RepoView::Memory => (view, "memory", || t("repo.memory")),
        RepoView::Engram => (view, "brain-circuit", || t("repo.engram")),
        RepoView::Reflog => (view, "history", || t("repo.reflog")),
        RepoView::Submodules => (view, "package", || t("repo.submodules")),
        RepoView::Hooks => (view, "webhook", || t("repo.hooks")),
        RepoView::Compare => (view, "swap", || t("repo.compare")),
        RepoView::Review => (view, "eye", || t("repo.review")),
        RepoView::Notes => (view, "note", || t("repo.notes")),
    }
}

/// #281: pestañas en el orden de [`VIEW_ORDER`]. Las `PRIMARY_VIEWS` primeras (Historial,
/// Cambios, GitHub y Salud) van en la barra; el resto vive en el menú «Herramientas» (salvo
/// la activa, que se muestra tras ellas).
const TABS: [TabSpec; VIEW_ORDER.len()] = {
    let mut tabs = [spec(RepoView::Graph); VIEW_ORDER.len()];
    let mut i = 0;
    while i < VIEW_ORDER.len() {
        tabs[i] = spec(VIEW_ORDER[i]);
        i += 1;
    }
    tabs
};

/// Id del menú «Herramientas», para `aria-controls`.
const MENU_ID: &str = "repo-tabs-more-menu";

/// Clase que muestra temporalmente todo lo oculto para medirlo (en el mismo frame).
const MEASURING: &str = "measuring";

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

fn css_px(el: &web_sys::Element, prop: &str) -> f64 {
    window()
        .get_computed_style(el)
        .ok()
        .flatten()
        .and_then(|s| s.get_property_value(prop).ok())
        .and_then(|v| v.trim().trim_end_matches("px").parse().ok())
        .unwrap_or(0.0)
}

/// Mide la barra y decide qué pestañas caben. `None` si la barra no está en el layout.
fn measure_fit(
    bar: &web_sys::HtmlDivElement,
    list: &web_sys::HtmlDivElement,
    more: &web_sys::HtmlDivElement,
    active: usize,
    shown: &[bool],
) -> Option<TabFit> {
    if bar.client_width() == 0 {
        return None;
    }
    let classes = bar.class_list();
    let _ = classes.add_1(MEASURING);
    let widths: Vec<f64> = (0..TABS.len())
        .map(|i| tab_at(list, i).map_or(0.0, |tab| tab.get_bounding_client_rect().width()))
        .collect();
    let gap = css_px(list, "column-gap");
    let padding = css_px(list, "padding-left") + css_px(list, "padding-right");
    let more_width = more.get_bounding_client_rect().width();
    let _ = classes.remove_1(MEASURING);
    let available = f64::from(bar.client_width()) - padding;
    Some(fit_shown_tabs(
        &widths,
        shown,
        gap,
        available,
        more_width,
        active,
        PRIMARY_VIEWS,
    ))
}

/// Elementos del menú «Más», en orden.
fn menu_items(menu: &web_sys::Element) -> Vec<web_sys::HtmlElement> {
    let Ok(nodes) = menu.query_selector_all("[role='menuitemradio']") else {
        return Vec::new();
    };
    (0..nodes.length())
        .filter_map(|i| nodes.item(i))
        .filter_map(|n| n.dyn_into::<web_sys::HtmlElement>().ok())
        .collect()
}

fn focus_menu_item(last: bool) {
    let Some(menu) = document().get_element_by_id(MENU_ID) else {
        return;
    };
    let items = menu_items(&menu);
    let item = if last { items.last() } else { items.first() };
    if let Some(item) = item {
        let _ = item.focus();
    }
}

#[component]
pub fn ViewTabs(
    view: RwSignal<RepoView>,
    /// Cambios pendientes: se muestran en una insignia junto a «Cambios».
    #[prop(into)]
    changes: Signal<usize>,
    /// #288 / #375: remotos (sin ellos GitHub se deshabilita), cambios (sin ellos Cambios se
    /// oculta) y `gh` (sin él GitHub se oculta).
    #[prop(into)]
    context: Signal<ViewContext>,
) -> impl IntoView {
    let shown_tabs = move || -> Vec<bool> {
        let ctx = context.get_untracked();
        TABS.iter().map(|(v, ..)| !v.is_hidden(ctx)).collect()
    };
    let bar = NodeRef::<Div>::new();
    let list = NodeRef::<Div>::new();
    let more = NodeRef::<Div>::new();
    let more_btn = NodeRef::<Button>::new();
    let fit = RwSignal::new(TabFit::all(TABS.len()));
    let open = RwSignal::new(false);

    let recompute = move || {
        let (Some(bar), Some(list), Some(more)) = (
            bar.get_untracked(),
            list.get_untracked(),
            more.get_untracked(),
        ) else {
            return;
        };
        let active = view.try_get_untracked().map_or(0, index_of);
        let shown = shown_tabs();
        let Some(next) = measure_fit(&bar, &list, &more, active, &shown) else {
            return;
        };
        if fit.try_with_untracked(|f| *f != next) == Some(true) {
            fit.try_set(next);
        }
    };

    // El ResizeObserver cubre el redimensionado de la ventana y de los paneles laterales
    // (barra) y los cambios de ancho de una pestaña (idioma, insignia de cambios).
    let observer = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        let (Some(bar_el), Some(list_el)) = (bar.get(), list.get()) else {
            return;
        };
        if observer.with_value(Option::is_some) {
            return;
        }
        let cb = Closure::<dyn FnMut()>::new(recompute);
        if let Ok(ro) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            ro.observe(&bar_el);
            for i in 0..TABS.len() {
                if let Some(tab) = tab_at(&list_el, i) {
                    ro.observe(&tab);
                }
            }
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

    // La pestaña activa entra en la barra al cambiar (clic, flechas, atajos o paleta).
    Effect::new(move |_| {
        view.track();
        changes.track();
        context.track();
        recompute();
    });

    // Sin pestañas desbordadas no hay menú que mostrar.
    Effect::new(move |_| {
        if fit.with(|f| f.overflow.is_empty()) && open.get_untracked() {
            open.set(false);
        }
    });

    // Enfoca la pestaña `i` cuando el reparto ya la ha puesto a la vista.
    let focus_tab = move |i: usize| {
        request_animation_frame(move || {
            if let Some(tab) = list
                .try_get_untracked()
                .flatten()
                .and_then(|el| tab_at(&el, i))
            {
                let _ = tab.focus();
            }
        });
    };

    let on_keydown = move |e: ev::KeyboardEvent| {
        let current = index_of(view.get_untracked());
        let ctx = context.get_untracked();
        let enabled: Vec<bool> = TABS.iter().map(|(v, ..)| v.is_enabled(ctx)).collect();
        let Some(next) = enabled_key_target(&e.key(), current, &enabled) else {
            return;
        };
        e.prevent_default();
        view.set(TABS[next].0);
        focus_tab(next);
    };

    let open_menu = move |last: bool| {
        open.set(true);
        request_animation_frame(move || focus_menu_item(last));
    };
    let close_menu = move |refocus: bool| {
        open.set(false);
        if refocus && let Some(btn) = more_btn.get_untracked() {
            let _ = btn.focus();
        }
    };
    let select = move |i: usize| {
        // #288: un elemento con `aria-disabled` recibe el foco pero no se puede elegir
        // (ni con clic ni con Enter/Espacio, que en un botón disparan `click`).
        if !TABS[i].0.is_enabled(context.get_untracked()) {
            return;
        }
        close_menu(false);
        view.set(TABS[i].0);
        focus_tab(i);
    };

    let on_more_keydown = move |e: ev::KeyboardEvent| match e.key().as_str() {
        "ArrowDown" => {
            e.prevent_default();
            open_menu(false);
        }
        "ArrowUp" => {
            e.prevent_default();
            open_menu(true);
        }
        _ => {}
    };

    let on_menu_keydown = move |e: ev::KeyboardEvent| {
        let key = e.key();
        match key.as_str() {
            "Escape" => {
                e.prevent_default();
                e.stop_propagation();
                close_menu(true);
            }
            "Tab" => close_menu(false),
            _ => {
                let Some(menu) = document().get_element_by_id(MENU_ID) else {
                    return;
                };
                let items = menu_items(&menu);
                let focused = document().active_element();
                let current = items.iter().position(|item| {
                    focused
                        .as_ref()
                        .is_some_and(|f| f.is_same_node(Some(item.as_ref())))
                });
                if let Some(next) = menu_key_target(&key, current, items.len()) {
                    e.prevent_default();
                    let _ = items[next].focus();
                }
            }
        }
    };

    let unavailable = move |v: RepoView| {
        let ctx = context.get();
        !v.is_hidden(ctx) && !v.is_enabled(ctx)
    };
    // #375: las ocultas no están en la barra, ni en el menú, ni en el recorrido con flechas.
    let gone = move |v: RepoView| v.is_hidden(context.get());
    let tab_title = move |v: RepoView| unavailable(v).then(|| t("repo.github_no_remote"));
    // `aria-disabled` (no `disabled`) para que siga siendo enfocable, como pide el patrón
    // ARIA: así las flechas del menú «Más» no se atascan en ella y el lector la anuncia.
    let aria_disabled = move |v: RepoView| unavailable(v).then_some("true");

    let badge_for = move |v: RepoView| {
        (v == RepoView::Changes).then_some(move || {
            let n = changes.get();
            (n > 0).then(|| {
                view! {
                    <span class="viewtab-badge" aria-hidden="true">{n}</span>
                    // El nombre accesible sigue siendo «Cambios (n)».
                    <span class="sr-only">{format!(" ({n})")}</span>
                }
            })
        })
    };

    let tabs = TABS
        .iter()
        .enumerate()
        .map(|(i, &(v, icon, label))| {
            let active = move || view.get() == v;
            view! {
                <button
                    type="button"
                    role="tab"
                    id=format!("repo-tab-{i}")
                    data-tab-index=i.to_string()
                    aria-selected=move || active().to_string()
                    tabindex=move || if active() { "0" } else { "-1" }
                    class=move || if active() { "viewtab active" } else { "viewtab" }
                    hidden=move || gone(v) || fit.with(|f| f.is_overflowed(i))
                    class:viewtab-gone=move || gone(v)
                    aria-disabled=move || aria_disabled(v)
                    title=move || tab_title(v)
                    aria-description=move || tab_title(v)
                    on:click=move |_| {
                        if v.is_enabled(context.get_untracked()) {
                            view.set(v);
                        }
                    }
                >
                    <Icon name=icon />
                    <span class="viewtab-label">{move || label()}</span>
                    {badge_for(v)}
                </button>
            }
        })
        .collect_view();

    let menu_entries = move || {
        fit.with(|f| f.overflow.clone())
            .into_iter()
            .filter(|&i| !gone(TABS[i].0))
            .map(|i| {
                let (v, icon, label) = TABS[i];
                view! {
                    <button
                        type="button"
                        role="menuitemradio"
                        class="viewtabs-menu-item"
                        tabindex="-1"
                        aria-checked=move || (view.get() == v).to_string()
                        aria-disabled=move || aria_disabled(v)
                        title=move || tab_title(v)
                        aria-description=move || tab_title(v)
                        on:click=move |_| select(i)
                    >
                        <Icon name=icon />
                        <span class="viewtab-label">{move || label()}</span>
                        {badge_for(v)}
                    </button>
                }
            })
            .collect_view()
    };

    view! {
        <div class="viewtabs-bar" node_ref=bar>
            <div
                class="viewtabs"
                role="tablist"
                aria-label=move || t("repo.tabs_label")
                node_ref=list
                on:keydown=on_keydown
            >
                {tabs}
            </div>
            <div
                class="viewtabs-more"
                class:open=move || open.get()
                node_ref=more
                hidden=move || fit.with(|f| f.overflow.is_empty())
            >
                <button
                    type="button"
                    class="viewtabs-more-btn"
                    node_ref=more_btn
                    aria-haspopup="menu"
                    aria-expanded=move || open.get().to_string()
                    aria-controls=MENU_ID
                    title=move || t("repo.tabs_more_title")
                    on:click=move |_| {
                        if open.get_untracked() { close_menu(false) } else { open_menu(false) }
                    }
                    on:keydown=on_more_keydown
                >
                    <span>{move || t("repo.tabs_more")}</span>
                    <span class="caret-icon" aria-hidden="true">
                        <Icon name="chevron-down" />
                    </span>
                </button>
                <Show when=move || open.get()>
                    <div
                        class="viewtabs-menu-backdrop"
                        on:click=move |_| close_menu(false)
                        on:contextmenu=move |e: web_sys::MouseEvent| {
                            e.prevent_default();
                            close_menu(false);
                        }
                    ></div>
                    <div
                        class="viewtabs-menu"
                        role="menu"
                        id=MENU_ID
                        aria-label=move || t("repo.tabs_more_title")
                        on:keydown=on_menu_keydown
                    >
                        {menu_entries}
                    </div>
                </Show>
            </div>
        </div>
    }
}
