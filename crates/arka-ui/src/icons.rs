use leptos::prelude::*;

use crate::action_tone::Tone;
use crate::icon_set;

/// Render an icon by name. Each icon is a Lucide SVG (stroke=currentColor,
/// fill=none) placed inline; the table lives in `icon_set.rs`.
/// #360: con `tone` el trazo se pinta con el degradado de esa acción.
#[component]
pub fn Icon(name: &'static str, #[prop(default = None, into)] tone: Option<Tone>) -> impl IntoView {
    let svg = icon_set::svg(name).unwrap_or_else(|| panic!("unknown icon name: {name}"));
    let class = tone.map_or("icon", Tone::class);
    view! {
        <span class=class inner_html={svg}></span>
    }
}

/// #360: degradados de los tonos de acción. Se monta una vez en la raíz de la app; los colores
/// salen de las variables `--tone-*-from/to`, así que cambian solos con el tema claro/oscuro.
/// `userSpaceOnUse` sobre la caja 24×24 de Lucide: con `objectBoundingBox` las líneas rectas
/// (caja de ancho o alto 0) se quedarían sin trazo.
#[component]
pub fn ToneDefs() -> impl IntoView {
    let gradients = Tone::ALL
        .iter()
        .map(|tone| {
            let key = tone.key();
            format!(
                "<linearGradient id=\"{id}\" gradientUnits=\"userSpaceOnUse\" x1=\"2\" y1=\"2\" x2=\"22\" y2=\"22\">\
                 <stop offset=\"0\" style=\"stop-color:var(--tone-{key}-from)\"/>\
                 <stop offset=\"1\" style=\"stop-color:var(--tone-{key}-to)\"/></linearGradient>",
                id = tone.gradient_id()
            )
        })
        .collect::<String>();
    view! {
        <svg class="tone-defs" width="0" height="0" aria-hidden="true" focusable="false" inner_html=format!("<defs>{gradients}</defs>")></svg>
    }
}
