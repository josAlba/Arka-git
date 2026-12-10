//! #231: botón dividido de la barra de acciones (acción principal + chevron con menú).
//!
//! La acción principal (`children`, un `button.tool`) y el chevron forman un único control:
//! misma altura, separador sutil y hover/foco compartidos. El chevron anuncia el menú con
//! `aria-haspopup`/`aria-expanded`/`aria-controls` y gira al abrirlo. `Escape` o un clic
//! fuera lo cierran; `Escape` devuelve el foco al chevron. Se conservan `.tool-wrap`, `.tool-caret` y `.tool-menu`
//! (los usa el modo smoke).

use leptos::ev;
use leptos::html::Button;
use leptos::prelude::*;

use crate::icons::Icon;

#[component]
pub fn SplitTool(
    /// Menú abierto.
    open: RwSignal<bool>,
    /// Id del menú, para `aria-controls`.
    menu_id: &'static str,
    /// Nombre accesible del chevron.
    #[prop(into)]
    caret_label: Signal<String>,
    #[prop(into)] caret_title: Signal<String>,
    #[prop(optional, into)] caret_disabled: Signal<bool>,
    /// Contenido del menú (`role="menu"`), sin el contenedor.
    #[prop(into)]
    menu: ViewFn,
    /// La acción principal: un `button.tool`.
    children: Children,
) -> impl IntoView {
    let caret = NodeRef::<Button>::new();
    let on_keydown = move |e: ev::KeyboardEvent| {
        if e.key() == "Escape" && open.get_untracked() {
            e.stop_propagation();
            open.set(false);
            if let Some(el) = caret.get_untracked() {
                let _ = el.focus();
            }
        }
    };
    view! {
        <div class="tool-wrap split-tool" class:open=move || open.get() on:keydown=on_keydown>
            {children()}
            <button
                type="button"
                class="tool-caret"
                node_ref=caret
                disabled=move || caret_disabled.get()
                aria-haspopup="menu"
                aria-expanded=move || open.get().to_string()
                aria-controls=menu_id
                aria-label=move || caret_label.get()
                title=move || caret_title.get()
                on:click=move |_| open.update(|o| *o = !*o)
            >
                <span class="caret-icon" aria-hidden="true">
                    <Icon name="chevron-down" />
                </span>
            </button>
            <Show when=move || open.get()>
                // Capa transparente: un clic fuera del menú lo cierra (y no activa lo de debajo).
                <div
                    class="tool-menu-backdrop"
                    on:click=move |_| open.set(false)
                    on:contextmenu=move |e: web_sys::MouseEvent| {
                        e.prevent_default();
                        open.set(false);
                    }
                ></div>
                <div class="tool-menu" role="menu" id=menu_id>
                    {menu.run()}
                </div>
            </Show>
        </div>
    }
}
