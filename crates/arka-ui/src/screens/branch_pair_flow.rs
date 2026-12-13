//! #369 (F-05/F-06): menú al soltar una rama sobre otra y alternativa con teclado
//! («Fusionar en… / Rebase sobre…» con selector de rama).
//!
//! Nada se ejecuta aquí: cada acción abre su wizard existente ya rellenado (merge, rebase,
//! PR) o la vista «Comparar» (F-30). Qué acciones admite el par lo decide `branch_pair`.

use arka_contract::{BranchesDto, GhStatus, VcBranches};
use leptos::prelude::*;

use crate::branch_pair::{BranchRef, PairAction, PairBlocker, check, pair_actions, source_blocker};
use crate::components::ui::Dialog;
use crate::i18n::{t, tf};
use crate::icons::Icon;
use crate::ipc::call;
use crate::screens::github::CreatePullRequestWizard;
use crate::screens::wizards::merge::MergeWizard;
use crate::screens::wizards::rebase::RebaseWizard;
use crate::store::Store;
use crate::util::use_async;

/// Cómo se abre el flujo: al soltar sobre un destino (menú) o eligiendo el destino.
#[derive(Debug, Clone, PartialEq)]
pub enum PairMode {
    Menu { target: BranchRef, x: f64, y: f64 },
    Pick(PairAction),
}

/// Motivo legible por el que una acción no admite el par.
pub fn pair_blocker_text(b: &PairBlocker) -> String {
    match b {
        PairBlocker::SameBranch => t("pair.why_same"),
        PairBlocker::RemoteTarget => t("pair.why_remote_target"),
        PairBlocker::RemoteSource => t("pair.why_remote_source"),
        PairBlocker::NeedsCheckout(branch) => {
            tf("pair.why_checkout", &[("branch", branch.clone())])
        }
        PairBlocker::NoForge => t("pair.why_no_forge"),
    }
}

fn action_text(a: PairAction, source: &str, target: &str) -> String {
    let args = [
        ("source", source.to_string()),
        ("target", target.to_string()),
    ];
    match a {
        PairAction::Merge => tf("pair.merge", &args),
        PairAction::Rebase => tf("pair.rebase", &args),
        PairAction::InteractiveRebase => tf("pair.rebase_interactive", &args),
        PairAction::CreatePr => tf("pair.create_pr", &args),
        PairAction::Compare => tf("pair.compare", &args),
    }
}

fn action_class(a: PairAction) -> &'static str {
    match a {
        PairAction::Merge => "ctx-item pair-merge",
        PairAction::Rebase => "ctx-item pair-rebase",
        PairAction::InteractiveRebase => "ctx-item pair-rebase-interactive",
        PairAction::CreatePr => "ctx-item pair-pr",
        PairAction::Compare => "ctx-item pair-compare",
    }
}

/// Todas las ramas (locales y remotas) como destino posible.
pub fn branch_refs(b: &BranchesDto) -> Vec<BranchRef> {
    b.local
        .iter()
        .map(|l| BranchRef::local(l.short_name.clone()))
        .chain(b.remote.iter().map(|r| BranchRef {
            name: r.short_name.clone(),
            remote: Some(r.remote.clone().unwrap_or_default()),
        }))
        .collect()
}

#[component]
pub fn BranchPairFlow(
    repo: String,
    /// Repo base de la pestaña (la vista «Comparar» vive en él).
    request_repo: String,
    source: BranchRef,
    mode: PairMode,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let base = StoredValue::new(request_repo);
    let source = StoredValue::new(source);
    let branches = use_async(move || {
        call(VcBranches {
            repo: path.get_value(),
        })
    });
    let gh = use_async(|| call(GhStatus));
    let forge = move || {
        gh.data
            .with(|s| s.as_ref().is_some_and(|s| s.installed && s.authenticated))
    };
    let current = move || {
        branches.data.with(|b| {
            b.as_ref()
                .and_then(|b| b.local.iter().find(|l| l.is_current))
                .map(|l| l.short_name.clone())
        })
    };
    let (initial_target, menu_at, pick) = match mode {
        PairMode::Menu { target, x, y } => (Some(target), Some((x, y)), None),
        PairMode::Pick(action) => (None, None, Some(action)),
    };
    let target = RwSignal::new(initial_target);
    let open = RwSignal::new(None::<PairAction>);

    let choose = move |action: PairAction| {
        let Some(t) = target.get_untracked() else {
            return;
        };
        if action == PairAction::Compare {
            let src = source.with_value(|s| s.name.clone());
            store.request_compare(&base.get_value(), Some(t.name), Some(src));
            on_close.run(());
        } else {
            open.set(Some(action));
        }
    };

    let wizard = move |action: PairAction| {
        let src = source.get_value();
        let dst = target.get_untracked().unwrap_or_else(|| src.clone());
        match action {
            PairAction::Merge => view! {
                <MergeWizard
                    repo=path.get_value()
                    source=src.name.clone()
                    target=dst.name.clone()
                    on_close=on_close
                    on_done=on_done
                />
            }
            .into_any(),
            PairAction::Rebase | PairAction::InteractiveRebase => view! {
                <RebaseWizard
                    repo=path.get_value()
                    upstream=dst.name.clone()
                    interactive=action == PairAction::InteractiveRebase
                    on_close=on_close
                    on_done=on_done
                />
            }
            .into_any(),
            PairAction::CreatePr => view! {
                <CreatePullRequestWizard
                    repo=path.get_value()
                    branches=Signal::derive(move || branches.data.get())
                    initial_base=dst.plain_name().to_string()
                    initial_head=src.plain_name().to_string()
                    on_close=on_close
                    on_done=on_done
                />
            }
            .into_any(),
            PairAction::Compare => ().into_any(),
        }
    };

    // El menú al soltar se cierra con Esc aunque el foco siga en la barra lateral, y su
    // primera opción disponible recibe el foco para seguir con el teclado.
    if menu_at.is_some() {
        let esc = window_event_listener(leptos::ev::keydown, move |e| {
            if e.key() == "Escape" && open.get_untracked().is_none() {
                e.prevent_default();
                on_close.run(());
            }
        });
        on_cleanup(move || esc.remove());
        request_animation_frame(|| {
            if let Some(el) = document()
                .query_selector(".pair-menu .ctx-item:not([disabled])")
                .ok()
                .flatten()
                .and_then(|el| wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(el).ok())
            {
                let _ = el.focus();
            }
        });
    }

    let menu = move |x: f64, y: f64| {
        let items = move || {
            let src = source.get_value();
            let Some(dst) = target.get() else {
                return ().into_any();
            };
            pair_actions(&src, &dst, current().as_deref(), forge())
                .into_iter()
                .map(|(action, blocker)| {
                    let reason = blocker.as_ref().map(pair_blocker_text);
                    let blocked = reason.is_some();
                    let title = reason.clone().unwrap_or_default();
                    let label = action_text(action, &src.name, &dst.name);
                    view! {
                        <button
                            type="button"
                            class=action_class(action)
                            role="menuitem"
                            disabled=blocked
                            aria-disabled=blocked.then_some("true")
                            title=title
                            on:click=move |_| choose(action)
                        >
                            <span>{label}</span>
                            {reason.map(|r| view! { <span class="pair-why muted text-sm">{r}</span> })}
                        </button>
                    }
                })
                .collect_view()
                .into_any()
        };
        let heading = move || {
            let src = source.with_value(|s| s.name.clone());
            let dst = target.with(|t| t.as_ref().map(|t| t.name.clone()).unwrap_or_default());
            tf("pair.menu_title", &[("source", src), ("target", dst)])
        };
        view! {
            <div
                class="ctx-backdrop"
                on:click=move |_| on_close.run(())
                on:contextmenu=move |e: web_sys::MouseEvent| {
                    e.prevent_default();
                    on_close.run(());
                }
            ></div>
            <div
                class="ctx-menu pair-menu"
                style=format!("left: {x}px; top: {y}px")
                role="menu"
                aria-label=heading
            >
                <div class="ctx-title muted text-sm" aria-hidden="true">{heading}</div>
                {items}
            </div>
        }
        .into_any()
    };

    let picker = move |action: PairAction| {
        let draft = RwSignal::new(String::new());
        let src_name = source.with_value(|s| s.name.clone());
        let title = {
            let name = src_name.clone();
            move || match action {
                PairAction::Merge => tf("pair.pick_merge_title", &[("source", name.clone())]),
                _ => tf("pair.pick_rebase_title", &[("source", name.clone())]),
            }
        };
        let options = move || {
            let src = source.get_value();
            let cur = current();
            let refs = branches
                .data
                .with(|b| b.as_ref().map(branch_refs).unwrap_or_default());
            refs.into_iter()
                .filter(|r| r.name != src.name)
                .map(|r| {
                    let reason = check(action, &src, &r, cur.as_deref(), forge());
                    let label = match &reason {
                        Some(b) => format!("{} — {}", r.name, pair_blocker_text(b)),
                        None => r.name.clone(),
                    };
                    view! {
                        <option value=r.name.clone() disabled=reason.is_some()>
                            {label}
                        </option>
                    }
                })
                .collect_view()
        };
        let chosen = move || {
            let name = draft.get();
            if name.is_empty() {
                return None;
            }
            branches.data.with(|b| {
                b.as_ref()
                    .map(branch_refs)
                    .unwrap_or_default()
                    .into_iter()
                    .find(|r| r.name == name)
            })
        };
        let blocker = move || {
            let src = source.get_value();
            chosen().and_then(|r| check(action, &src, &r, current().as_deref(), forge()))
        };
        // Lo que depende solo del origen (p. ej. rebase de otra rama) se explica antes de elegir.
        let source_reason = move || {
            let src = source.get_value();
            source_blocker(action, &src, current().as_deref()).map(|b| pair_blocker_text(&b))
        };
        let confirm = move || {
            if let Some(r) = chosen()
                && blocker().is_none()
            {
                target.set(Some(r));
                open.set(Some(action));
            }
        };
        view! {
            <Dialog
                title=Signal::derive(title)
                on_close=on_close
                footer=Box::new(move || {
                    view! {
                        <button type="button" class="btn ghost dialog-cancel" on:click=move |_| on_close.run(())>
                            {move || t("common.cancel")}
                        </button>
                        <div class="grow"></div>
                        <button
                            type="button"
                            class="btn primary pair-pick-confirm"
                            disabled=move || chosen().is_none() || blocker().is_some()
                            on:click=move |_| confirm()
                        >
                            {move || t("common.next")}
                        </button>
                    }
                    .into_any()
                })
            >
                {move || source_reason().map(|r| view! { <p class="pair-why muted">{r}</p> })}
                <label class="field">
                    <span>
                        {move || match action {
                            PairAction::Merge => t("pair.pick_merge_label"),
                            _ => t("pair.pick_rebase_label"),
                        }}
                    </span>
                    <select
                        class="input pair-pick-select"
                        on:change=move |e| draft.set(event_target_value(&e))
                    >
                        <option value="" prop:selected=move || draft.with(String::is_empty)>
                            {move || t("pair.pick_choose")}
                        </option>
                        {options}
                    </select>
                </label>
                {move || blocker().map(|b| view! { <p class="pair-why muted" role="status">{pair_blocker_text(&b)}</p> })}
            </Dialog>
        }
        .into_any()
    };

    move || {
        if let Some(action) = open.get() {
            return wizard(action);
        }
        if let Some((x, y)) = menu_at {
            return menu(x, y);
        }
        match pick {
            Some(action) => picker(action),
            None => ().into_any(),
        }
    }
}

/// Elementos del menú contextual de una rama para la alternativa con teclado.
#[component]
pub fn PairMenuItems(#[prop(into)] on_pick: Callback<PairAction>) -> impl IntoView {
    view! {
        <button
            class="ctx-item side-merge-into"
            role="menuitem"
            on:click=move |_| on_pick.run(PairAction::Merge)
        >
            <Icon name="merge" />
            {move || format!(" {}", t("pair.merge_into"))}
        </button>
        <button
            class="ctx-item side-rebase-onto"
            role="menuitem"
            on:click=move |_| on_pick.run(PairAction::Rebase)
        >
            <Icon name="branch" />
            {move || format!(" {}", t("pair.rebase_onto"))}
        </button>
    }
}
