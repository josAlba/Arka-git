use leptos::prelude::*;

use super::ui::Empty;
use crate::diff::{DiffKind, parse_unified_diff};

/// Visor de diff con numeración vieja/nueva. `diff = None` ⇒ nada seleccionado.
#[component]
pub fn DiffView(
    #[prop(into)] diff: Signal<Option<String>>,
    #[prop(optional, into)] loading: Signal<bool>,
) -> impl IntoView {
    let lines = Memo::new(move |_| diff.with(|d| parse_unified_diff(d.as_deref().unwrap_or(""))));
    move || {
        if loading.get() {
            return view! { <Empty icon="⏳" title="Cargando diff…" /> }.into_any();
        }
        if diff.with(|d| d.as_deref().is_none_or(str::is_empty)) {
            return view! { <Empty icon="📄" title="Selecciona un archivo para ver sus cambios" /> }.into_any();
        }
        if !lines.with(|l| l.iter().any(|l| l.kind != DiffKind::Meta)) {
            return view! { <Empty icon="🗂" title="Sin cambios de texto (binario o modo)" /> }
                .into_any();
        }
        let rows = lines
            .get()
            .into_iter()
            .map(|l| {
                view! {
                    <div class=format!("ln {}", l.kind.class())>
                        <span class="no">{l.old_no.map(|n| n.to_string()).unwrap_or_default()}</span>
                        <span class="no">{l.new_no.map(|n| n.to_string()).unwrap_or_default()}</span>
                        <span>{format!("{}{}", l.kind.prefix(), l.text)}</span>
                    </div>
                }
            })
            .collect_view();
        view! {
            <div class="diff" role="table" aria-label="Diferencias">
                {rows}
            </div>
        }
        .into_any()
    }
}
