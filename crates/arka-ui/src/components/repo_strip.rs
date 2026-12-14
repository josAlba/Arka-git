//! #396: pestañas de repositorio de la barra superior con desbordamiento.
//!
//! Las pestañas nunca se cortan ni empujan el buscador fuera de la ventana: la barra muestra
//! las que caben enteras y, si sobran, aparece un botón «›» (con cuántas hay ocultas) que
//! despliega hacia abajo un listado con el resto, con la misma píldora que las pestañas
//! (punto de estado, nombre y aspa). La pestaña activa siempre queda a la vista. Un
//! `ResizeObserver` mide los anchos y el reparto lo decide [`fit_repo_tabs`], lógica pura y
//! probada.
//!
//! El botón anuncia el listado con `aria-haspopup`/`aria-expanded`; sus elementos son
//! `menuitemradio` y se recorren con flechas, `Inicio` y `Fin`; `Escape` lo cierra y devuelve
//! el foco al botón.

use leptos::ev;
use leptos::html::{Button, Div};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;

use crate::app::tab_dot_label;
use crate::format::basename;
use crate::i18n::t;
use crate::icons::Icon;
use crate::store::{Active, Store};
use crate::tab_status::TabDot;
use crate::tab_strip::{TabFit, fit_repo_tabs, menu_key_target};

/// Id del listado, para `aria-controls`.
const MENU_ID: &str = "repo-strip-menu";

/// Clase que muestra temporalmente todo lo oculto para medirlo (en el mismo frame).
const MEASURING: &str = "measuring";

fn css_px(el: &web_sys::Element, prop: &str) -> f64 {
    window()
        .get_computed_style(el)
        .ok()
        .flatten()
        .and_then(|s| s.get_property_value(prop).ok())
        .and_then(|v| v.trim().trim_end_matches("px").parse().ok())
        .unwrap_or(0.0)
}

/// Ancho que ocupa `el` en la fila, márgenes incluidos.
fn outer_width(el: &web_sys::Element) -> f64 {
    el.get_bounding_client_rect().width() + css_px(el, "margin-left") + css_px(el, "margin-right")
}

/// Pestañas de repositorio de la barra, en orden.
fn tab_elements(list: &web_sys::HtmlDivElement) -> Vec<web_sys::Element> {
    let Ok(nodes) = list.query_selector_all("[data-repo-tab]") else {
        return Vec::new();
    };
    (0..nodes.length())
        .filter_map(|i| nodes.item(i))
        .filter_map(|n| n.dyn_into::<web_sys::Element>().ok())
        .collect()
}

/// Mide la barra y decide qué pestañas caben. `None` si no está en el layout o el DOM aún
/// no refleja la lista de repositorios.
fn measure_fit(
    bar: &web_sys::HtmlDivElement,
    list: &web_sys::HtmlDivElement,
    more: &web_sys::HtmlDivElement,
    tail: &web_sys::HtmlDivElement,
    len: usize,
    active: Option<usize>,
) -> Option<TabFit> {
    if bar.client_width() == 0 {
        return None;
    }
    let classes = bar.class_list();
    let _ = classes.add_1(MEASURING);
    let tabs = tab_elements(list);
    let widths: Vec<f64> = tabs.iter().map(outer_width).collect();
    let more_width = outer_width(more);
    let tail_width = outer_width(tail);
    let _ = classes.remove_1(MEASURING);
    if widths.len() != len {
        return None;
    }
    let available = f64::from(bar.client_width()) - tail_width;
    Some(fit_repo_tabs(&widths, 0.0, available, more_width, active))
}

/// Elementos del listado, en orden.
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

/// #361: punto de estado (último conocido) de una pestaña, con su texto para lectores.
fn status_dot(dot: RwSignal<Option<TabDot>>) -> impl IntoView {
    move || {
        let (class, label) = match dot.get() {
            Some(d) => (d.class(), tab_dot_label(d)),
            None => ("tab-dot unknown", String::new()),
        };
        view! {
            <span class=class title=label.clone() aria-hidden="true"></span>
            <span class="sr-only">{label}</span>
        }
    }
}

/// Pestañas de los repositorios abiertos, botón «›» con las que no caben y lo que vaya
/// detrás (`children`, el botón «+»).
#[component]
pub fn RepoStrip(children: Children) -> impl IntoView {
    let store = Store::get();
    let bar = NodeRef::<Div>::new();
    let list = NodeRef::<Div>::new();
    let more = NodeRef::<Div>::new();
    let tail = NodeRef::<Div>::new();
    let more_btn = NodeRef::<Button>::new();
    // Rutas que no caben en la barra (van al listado), en orden.
    let hidden = RwSignal::new(Vec::<String>::new());
    let open = RwSignal::new(false);

    let is_active = move |p: &str| {
        store
            .active
            .with(|a| matches!(a, Active::Repo(x) if x == p))
    };

    let recompute = move || {
        let (Some(bar), Some(list), Some(more), Some(tail)) = (
            bar.get_untracked(),
            list.get_untracked(),
            more.get_untracked(),
            tail.get_untracked(),
        ) else {
            return;
        };
        let Some(repos) = store.open_repos.try_get_untracked() else {
            return;
        };
        let active = store.active.try_with_untracked(|a| match a {
            Active::Repo(p) => repos.iter().position(|r| r == p),
            _ => None,
        });
        let Some(fit) = measure_fit(&bar, &list, &more, &tail, repos.len(), active.flatten())
        else {
            return;
        };
        let next: Vec<String> = fit.overflow.iter().map(|&i| repos[i].clone()).collect();
        if hidden.try_with_untracked(|h| *h != next) == Some(true) {
            hidden.try_set(next);
        }
    };

    // Ventana, paneles y cambios de ancho de la lista (pestaña nueva, idioma).
    let observer = StoredValue::new_local(None::<(web_sys::ResizeObserver, Closure<dyn FnMut()>)>);
    Effect::new(move |_| {
        let (Some(bar_el), Some(list_el), Some(tail_el)) = (bar.get(), list.get(), tail.get())
        else {
            return;
        };
        if observer.with_value(Option::is_some) {
            return;
        }
        let cb = Closure::<dyn FnMut()>::new(recompute);
        if let Ok(ro) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
            ro.observe(&bar_el);
            ro.observe(&list_el);
            ro.observe(&tail_el);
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

    // Al abrir, cerrar o activar un repositorio (clic, atajos, paleta, listado), una vez
    // pintado el cambio.
    Effect::new(move |_| {
        store.open_repos.track();
        store.active.track();
        request_animation_frame(recompute);
    });

    // Sin pestañas ocultas no hay listado que mostrar.
    Effect::new(move |_| {
        if hidden.with(Vec::is_empty) && open.get_untracked() {
            open.set(false);
        }
    });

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

    let menu_entries = move || {
        hidden
            .get()
            .into_iter()
            .map(|p| {
                let (p1, p2, p3) = (p.clone(), p.clone(), p.clone());
                view! {
                    <div class="repo-strip-item" role="none" title=p.clone()>
                        <button
                            type="button"
                            role="menuitemradio"
                            class="repo-strip-item-main"
                            tabindex="-1"
                            aria-checked=move || is_active(&p1).to_string()
                            on:click=move |_| {
                                close_menu(false);
                                store.set_active(Active::Repo(p2.clone()));
                            }
                        >
                            {status_dot(store.tab_dot(&p))}
                            <span class="ellipsis tab-label">{basename(&p).to_string()}</span>
                        </button>
                        <button
                            type="button"
                            class="close"
                            tabindex="-1"
                            aria-label=move || t("app.close_tab")
                            on:click=move |e| {
                                e.stop_propagation();
                                store.close_repo(&p3);
                            }
                        >
                            <Icon name="close" />
                        </button>
                    </div>
                }
            })
            .collect_view()
    };

    view! {
        <div class="repo-strip" node_ref=bar data-tauri-drag-region>
            <div class="repo-strip-list" node_ref=list data-tauri-drag-region>
                <For
                    each=move || store.open_repos.get()
                    key=String::clone
                    children=move |p| {
                        let (p1, p2, p3, p4) = (p.clone(), p.clone(), p.clone(), p.clone());
                        let (pa, pb, pc, pd) = (p.clone(), p.clone(), p.clone(), p.clone());
                        // #361: punto de estado (último conocido) y cierre con el botón central.
                        let dot = store.tab_dot(&p);
                        view! {
                            <div
                                class=move || if is_active(&pa) { "tab repo-tab active" } else { "tab repo-tab" }
                                role="presentation"
                                data-repo-tab=""
                                title=p.clone()
                                hidden=move || hidden.with(|h| h.contains(&pd))
                                on:auxclick=move |e: web_sys::MouseEvent| {
                                    if e.button() == 1 {
                                        e.prevent_default();
                                        store.close_repo(&p4);
                                    }
                                }
                            >
                                <button
                                    class="tab-main"
                                    aria-current=move || if is_active(&pb) { "page" } else { "false" }
                                    tabindex=move || if is_active(&pc) { "0" } else { "-1" }
                                    on:click=move |_| store.set_active(Active::Repo(p1.clone()))
                                    on:keydown=move |e| {
                                        if e.key() == "Enter" || e.key() == " " {
                                            e.prevent_default();
                                            store.set_active(Active::Repo(p3.clone()));
                                        }
                                    }
                                >
                                    {status_dot(dot)}
                                    <span class="ellipsis tab-label">{basename(&p).to_string()}</span>
                                </button>
                                <button
                                    class="close"
                                    aria-label=move || t("app.close_tab")
                                    on:click=move |e| {
                                        e.stop_propagation();
                                        store.close_repo(&p2);
                                    }
                                >
                                    <Icon name="close" />
                                </button>
                            </div>
                        }
                    }
                />
            </div>
            <div
                class="repo-strip-more"
                class:open=move || open.get()
                node_ref=more
                hidden=move || hidden.with(Vec::is_empty)
            >
                <button
                    type="button"
                    class="repo-strip-more-btn"
                    node_ref=more_btn
                    aria-haspopup="menu"
                    aria-expanded=move || open.get().to_string()
                    aria-controls=MENU_ID
                    aria-label=move || t("app.tabs_more")
                    title=move || t("app.tabs_more")
                    on:click=move |_| {
                        if open.get_untracked() { close_menu(false) } else { open_menu(false) }
                    }
                    on:keydown=on_more_keydown
                >
                    <span class="caret-icon" aria-hidden="true">
                        <Icon name="chevron-right" />
                    </span>
                    <span class="repo-strip-count" aria-hidden="true">
                        {move || hidden.with(Vec::len)}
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
                        class="repo-strip-menu"
                        role="menu"
                        id=MENU_ID
                        aria-label=move || t("app.tabs_more")
                        on:keydown=on_menu_keydown
                    >
                        {menu_entries}
                    </div>
                </Show>
            </div>
            <div class="repo-strip-tail" node_ref=tail>
                {children()}
            </div>
            <div class="grow" data-tauri-drag-region></div>
        </div>
    }
}
