//! #367 (F-02/F-06): panel derecho y menú contextual de la selección múltiple del grafo.
//!
//! Las acciones que no admite la selección se muestran deshabilitadas con el motivo (visible
//! y como descripción accesible). Ninguna ejecuta nada: abren su wizard con resumen.

use arka_contract::GraphRowDto;
use leptos::prelude::*;

use crate::components::ui::Avatar;
use crate::graph_selection::{MultiAction, Rewrite, availability};
use crate::i18n::{t, tp};
use crate::icons::Icon;
use crate::screens::wizards::rewrite::blocker_text;

fn action_text(a: MultiAction) -> String {
    match a {
        MultiAction::Rewrite(Rewrite::Squash) => t("multi.action_squash"),
        MultiAction::Rewrite(Rewrite::Fixup) => t("multi.action_fixup"),
        MultiAction::Rewrite(Rewrite::Drop) => t("multi.action_drop"),
        MultiAction::CherryPick => t("multi.action_cherry_pick"),
        MultiAction::Revert => t("multi.action_revert"),
    }
}

fn action_class(a: MultiAction) -> &'static str {
    match a {
        MultiAction::Rewrite(Rewrite::Squash) => "multi-squash",
        MultiAction::Rewrite(Rewrite::Fixup) => "multi-fixup",
        MultiAction::Rewrite(Rewrite::Drop) => "multi-drop",
        MultiAction::CherryPick => "multi-cherry-pick",
        MultiAction::Revert => "multi-revert",
    }
}

/// Botones de las acciones; `menu` los pinta como elementos de un menú contextual.
fn action_items(
    rows: Signal<Vec<GraphRowDto>>,
    hashes: Signal<Vec<String>>,
    menu: bool,
    on_action: Callback<MultiAction>,
) -> impl IntoView {
    move || {
        let list = rows.with(|r| hashes.with(|h| availability(r, h)));
        list.into_iter()
            .map(|(action, blocker)| {
                let reason = blocker.map(blocker_text);
                let id = format!("multi-why-{}", action_class(action));
                let danger = matches!(action, MultiAction::Rewrite(Rewrite::Drop));
                let class = match (menu, danger) {
                    (true, true) => format!("ctx-item danger {}", action_class(action)),
                    (true, false) => format!("ctx-item {}", action_class(action)),
                    (false, true) => format!("btn sm danger {}", action_class(action)),
                    (false, false) => format!("btn sm {}", action_class(action)),
                };
                let described = reason.as_ref().map(|_| id.clone());
                let blocked = reason.is_some();
                let title = reason.clone().unwrap_or_default();
                let icon = match action {
                    MultiAction::Rewrite(Rewrite::Squash) => "layers",
                    MultiAction::Rewrite(Rewrite::Fixup) => "merge",
                    MultiAction::Rewrite(Rewrite::Drop) => "trash",
                    MultiAction::CherryPick => "branch-plus",
                    MultiAction::Revert => "rotate-ccw",
                };
                view! {
                    <button
                        type="button"
                        class=class
                        role=menu.then_some("menuitem")
                        disabled=blocked
                        aria-disabled=blocked.then_some("true")
                        aria-describedby=described
                        title=title
                        on:click=move |_| on_action.run(action)
                    >
                        <span class="multi-action-label"><Icon name=icon />{move || action_text(action)}</span>
                        {reason.map(|r| view! { <span id=id class="multi-why muted text-sm">{r}</span> })}
                    </button>
                }
            })
            .collect_view()
    }
}

/// Panel derecho con «N commits seleccionados», la lista y las acciones.
#[component]
pub fn MultiSelectionPanel(
    #[prop(into)] rows: Signal<Vec<GraphRowDto>>,
    #[prop(into)] hashes: Signal<Vec<String>>,
    #[prop(into)] on_action: Callback<MultiAction>,
    #[prop(into)] on_clear: Callback<()>,
) -> impl IntoView {
    let picked = move || {
        rows.with(|r| {
            hashes.with(|h| {
                r.iter()
                    .filter(|row| h.contains(&row.hash))
                    .map(|row| {
                        (
                            row.short_hash.clone(),
                            row.summary.clone(),
                            row.author_name.clone(),
                            row.author_email.clone(),
                        )
                    })
                    .collect::<Vec<_>>()
            })
        })
    };
    view! {
        <aside class="detail multi-panel" aria-label=move || t("multi.panel_aria")>
            <div class="row multi-panel-head">
                <Icon name="layers" />
                <h2 class="grow multi-count">
                    {move || tp("multi.count_one", "multi.count_many", hashes.with(Vec::len))}
                </h2>
                <button type="button" class="icon-btn multi-clear" title=move || t("multi.clear") aria-label=move || t("multi.clear") on:click=move |_| on_clear.run(())>
                    <Icon name="close" />
                </button>
            </div>
            <ul class="multi-list">
                {move || {
                    picked()
                        .into_iter()
                        .map(|(short, summary, author, email)| {
                            view! {
                                <li title=summary>
                                    <Avatar name=author.clone() email=email size=26 />
                                    <div class="multi-commit-text">
                                        <strong class="ellipsis">{summary.clone()}</strong>
                                        <span class="multi-commit-meta"><span class="mono">{short}</span><span class="ellipsis">{author}</span></span>
                                    </div>
                                </li>
                            }
                        })
                        .collect_view()
                }}
            </ul>
            <h3 class="multi-actions-title">{move || t("multi.actions_aria")}</h3>
            <div class="multi-actions" role="group" aria-label=move || t("multi.actions_aria")>
                {action_items(rows, hashes, false, on_action)}
            </div>
            <p class="multi-help muted text-sm">{move || t("multi.hint")}</p>
        </aside>
    }
}

/// Menú contextual de la selección múltiple.
#[component]
pub fn MultiSelectionMenu(
    #[prop(into)] rows: Signal<Vec<GraphRowDto>>,
    #[prop(into)] hashes: Signal<Vec<String>>,
    x: f64,
    y: f64,
    #[prop(into)] on_action: Callback<MultiAction>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    view! {
        <div
            class="ctx-backdrop"
            on:click=move |_| on_close.run(())
            on:contextmenu=move |e: web_sys::MouseEvent| {
                e.prevent_default();
                on_close.run(());
            }
        ></div>
        <div class="ctx-menu multi-ctx-menu" style=format!("left: {x}px; top: {y}px") role="menu">
            <div class="ctx-title muted text-sm">
                {move || tp("multi.count_one", "multi.count_many", hashes.with(Vec::len))}
            </div>
            {action_items(rows, hashes, true, on_action)}
        </div>
    }
}
