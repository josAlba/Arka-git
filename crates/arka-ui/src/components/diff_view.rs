use leptos::prelude::*;

use super::ui::Empty;
use crate::diff::{DiffKind, parse_unified_diff};
use crate::format::submodule_pointer_change;
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::store::{RepoView, Store};

/// Visor de diff con numeración vieja/nueva. `diff = None` ⇒ nada seleccionado.
#[component]
pub fn DiffView(
    #[prop(into)] diff: Signal<Option<String>>,
    #[prop(optional, into)] loading: Signal<bool>,
    /// F-26.7: con el repositorio, un cambio de puntero de submódulo enlaza a su pestaña.
    #[prop(optional)]
    repo: Option<String>,
) -> impl IntoView {
    let lines = Memo::new(move |_| diff.with(|d| parse_unified_diff(d.as_deref().unwrap_or(""))));
    let repo = StoredValue::new(repo);
    let pointer = move || {
        repo.get_value()?;
        diff.with(|d| d.as_deref().and_then(submodule_pointer_change))
    };
    let banner = move || {
        pointer().map(|(old, new)| {
            let short = |h: Option<String>| {
                h.map(|h| h.chars().take(7).collect::<String>())
                    .unwrap_or_else(|| "—".into())
            };
            let text = tf(
                "submodules.pointer_change",
                &[("from", short(old)), ("to", short(new))],
            );
            view! {
                <div class="callout info submodule-pointer" role="note">
                    <Icon name="package" />
                    <span class="grow">{text}</span>
                    <button
                        class="btn sm submodule-pointer-link"
                        type="button"
                        on:click=move |_| {
                            if let Some(r) = repo.get_value() {
                                Store::get().set_view(&r, RepoView::Submodules);
                            }
                        }
                    >
                        {move || t("submodules.view_link")}
                    </button>
                </div>
            }
        })
    };
    let body = move || {
        if loading.get() {
            return view! { <Empty title=move || t("diff_view.loading") /> }.into_any();
        }
        if diff.with(|d| d.as_deref().is_none_or(str::is_empty)) {
            return view! { <Empty title=move || t("diff_view.select_file") /> }.into_any();
        }
        if !lines.with(|l| l.iter().any(|l| l.kind != DiffKind::Meta)) {
            return view! { <Empty title=move || t("diff_view.no_text") /> }.into_any();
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
            <div class="diff" role="table" aria-label=move || t("diff_view.differences")>
                {rows}
            </div>
        }
        .into_any()
    };
    view! { {banner} {body} }
}
