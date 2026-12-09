//! #280: `Kbd` pinta una combinación de teclas como en el sistema: `⌘⇧K` en macOS y
//! `Ctrl+Shift+K` en Windows/Linux. La escritura sale de `shortcuts::display_canonical`
//! (lógica pura con tests), así que la paleta, la ayuda y la barra superior coinciden.

use leptos::prelude::*;

use crate::shortcuts::{self, Platform};

/// Plataforma del navegador (`navigator.platform` + `userAgent`), resuelta una sola vez.
pub fn detect_platform() -> Platform {
    thread_local! {
        static PLATFORM: Platform = {
            let name = web_sys::window()
                .map(|window| {
                    let navigator = window.navigator();
                    let platform = navigator.platform().unwrap_or_default();
                    let agent = navigator.user_agent().unwrap_or_default();
                    format!("{platform} {agent}")
                })
                .unwrap_or_default();
            Platform::from_platform(&name)
        };
    }
    PLATFORM.with(|platform| *platform)
}

/// Combinación en sintaxis canónica (`Mod+K`, `Mod+Shift+F`, `Esc`, `Up`…).
#[component]
pub fn Kbd(#[prop(into)] chord: String, #[prop(optional)] class: &'static str) -> impl IntoView {
    let platform = detect_platform();
    let visible = shortcuts::display_canonical(&chord, platform);
    let spoken = shortcuts::spoken_canonical(&chord, platform);
    let class = if class.is_empty() {
        "kbd-key".to_string()
    } else {
        format!("kbd-key {class}")
    };
    // Los símbolos (⌘, ⇧, ↩…) no se leen bien: el lector de pantalla recibe los nombres.
    if spoken == visible {
        view! { <kbd class=class>{visible}</kbd> }.into_any()
    } else {
        view! {
            <kbd class=class>
                <span aria-hidden="true">{visible}</span>
                <span class="sr-only">{spoken}</span>
            </kbd>
        }
        .into_any()
    }
}
