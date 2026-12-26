//! F-54 / NFR-5: utilidades de accesibilidad compartidas por la UI.
//!
//! Centraliza el foco de los diálogos modales (inicial, atrapado con `Tab` y devuelto al
//! cerrar) y la generación de ids estables para `aria-labelledby`/`aria-describedby`.

use std::cell::{Cell, RefCell};

use wasm_bindgen::JsCast;

use crate::modal_stack::ModalStack;

thread_local! {
    static SEQ: Cell<u32> = const { Cell::new(0) };
    static MODALS: RefCell<ModalStack> = const { RefCell::new(ModalStack::new()) };
}

/// Registra un diálogo modal al montarlo. Hay que quitarlo con [`close_modal`] al desmontarlo.
pub fn open_modal() -> u32 {
    MODALS.with(|m| m.borrow_mut().push())
}

pub fn close_modal(id: u32) {
    MODALS.with(|m| m.borrow_mut().remove(id));
}

/// ¿Hay algún diálogo modal abierto?
pub fn any_modal_open() -> bool {
    MODALS.with(|m| !m.borrow().is_empty())
}

fn is_top_modal(id: u32) -> bool {
    MODALS.with(|m| m.borrow().is_top(id))
}

/// Id único dentro del documento (los ids no se reutilizan al desmontar).
pub fn unique_id(prefix: &str) -> String {
    let n = SEQ.with(|seq| {
        let value = seq.get() + 1;
        seq.set(value);
        value
    });
    format!("{prefix}-{n}")
}

fn document() -> Option<web_sys::Document> {
    web_sys::window().and_then(|window| window.document())
}

/// Elemento que tiene el foco ahora mismo.
pub fn active_element() -> Option<web_sys::HtmlElement> {
    document()?
        .active_element()?
        .dyn_into::<web_sys::HtmlElement>()
        .ok()
}

const FOCUSABLE: &str = "a[href], button:not([disabled]):not([hidden]), \
input:not([disabled]):not([hidden]):not([type='hidden']), select:not([disabled]):not([hidden]), \
textarea:not([disabled]):not([hidden]), [tabindex]:not([tabindex='-1']):not([hidden])";

/// Elementos enfocables visibles dentro de un contenedor.
pub fn focusable(container: &web_sys::Element) -> Vec<web_sys::HtmlElement> {
    let Ok(list) = container.query_selector_all(FOCUSABLE) else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|i| list.item(i))
        .filter_map(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
        .filter(|el| !el.has_attribute("inert"))
        .collect()
}

/// Enfoca el primer control marcado con `autofocus` o, si no hay, el primer enfocable.
/// Si el diálogo no contiene controles, se enfoca el propio contenedor (`tabindex="-1"`).
pub fn focus_initial(container: &web_sys::HtmlElement) {
    let target = container
        .query_selector("[autofocus]")
        .ok()
        .flatten()
        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        .or_else(|| focusable(container).into_iter().next());
    match target {
        Some(el) => {
            let _ = el.focus();
        }
        None => {
            let _ = container.focus();
        }
    }
}

/// Atrapa `Tab`/`Shift+Tab` dentro del contenedor del diálogo.
/// Devuelve `true` si ha consumido el evento.
pub fn trap_tab(event: &web_sys::KeyboardEvent, container: &web_sys::HtmlElement) -> bool {
    if event.key() != "Tab" {
        return false;
    }
    let items = focusable(container);
    if items.is_empty() {
        event.prevent_default();
        let _ = container.focus();
        return true;
    }
    let active = active_element();
    let first = items.first();
    let last = items.last();
    let inside = active
        .as_ref()
        .and_then(|el| el.dyn_ref::<web_sys::Node>())
        .is_some_and(|node| {
            container
                .dyn_ref::<web_sys::Node>()
                .is_some_and(|root| root.contains(Some(node)))
        });
    if event.shift_key() {
        if !inside || active.as_ref() == first {
            event.prevent_default();
            if let Some(last) = last {
                let _ = last.focus();
            }
            return true;
        }
    } else if !inside || active.as_ref() == last {
        event.prevent_default();
        if let Some(first) = first {
            let _ = first.focus();
        }
        return true;
    }
    false
}

/// Gestiona `Escape` y el foco atrapado de un diálogo modal. Solo responde el que está encima, y a un
/// `Escape` que nadie haya usado ya (p. ej. para cerrar un menú de dentro).
pub fn dialog_keydown(
    modal: u32,
    event: &web_sys::KeyboardEvent,
    container: Option<web_sys::HtmlElement>,
    on_close: &impl Fn(),
) {
    if !is_top_modal(modal) {
        return;
    }
    if event.key() == "Escape" {
        if event.default_prevented() {
            return;
        }
        event.prevent_default();
        on_close();
        return;
    }
    if let Some(container) = container {
        trap_tab(event, &container);
    }
}

/// Devuelve el foco al elemento que lo tenía antes de abrir el diálogo.
pub fn restore_focus(previous: Option<web_sys::HtmlElement>) {
    if let Some(el) = previous {
        let _ = el.focus();
    }
}
