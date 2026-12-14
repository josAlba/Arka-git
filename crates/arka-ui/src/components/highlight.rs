//! #384: texto con las coincidencias de la búsqueda de la barra lateral resaltadas.

use leptos::prelude::*;

use crate::sidebar_search::highlight;

/// Pinta `label` (el final visible de `full`) con `<mark>` en lo que coincide con `query`.
#[component]
pub fn Highlighted(
    #[prop(into)] full: String,
    #[prop(into)] label: String,
    #[prop(into)] query: Signal<String>,
) -> impl IntoView {
    move || {
        highlight(&full, &label, &query.get())
            .into_iter()
            .map(|(text, hit)| {
                if hit {
                    view! { <mark class="search-hit">{text}</mark> }.into_any()
                } else {
                    text.into_any()
                }
            })
            .collect_view()
    }
}
