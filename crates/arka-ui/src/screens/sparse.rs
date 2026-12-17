//! F-40: «Rutas del worktree» (sparse checkout en cono) como tarjeta del panel «Salud» y modo
//! del worktree en la barra de estado.
//!
//! Añadir una carpeta no quita nada y se aplica directamente; quitar una carpeta, activar o
//! desactivar sparse pasan por un wizard con la vista previa de las carpetas de primer nivel que
//! aparecen o desaparecen y, si hay cambios sin commit que quedarían fuera, confirmación explícita.

use arka_contract::{
    AddSparsePaths, CheckoutModeDto, SetSparseEnabled, SetSparsePaths, SparseCheckoutDto,
    SparsePreviewDto, VcSparseCheckout, VcSparsePreview,
};
use leptos::prelude::*;

use crate::a11y::unique_id;
use crate::components::ui::{Callout, CommandPreview, Wizard};
use crate::i18n::{t, tf, tp, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::sparse_view::{mode_class, parse_folder_list, set_command, without};
use crate::store::{Active, Store};
use crate::util::{spawn, use_async};

/// Cambio que necesita vista previa y confirmación.
#[derive(Clone, PartialEq, Eq)]
enum Change {
    Remove(String),
    Enable,
    Disable,
}

/// Nombre del modo del worktree.
pub fn mode_label(mode: CheckoutModeDto) -> String {
    match mode {
        CheckoutModeDto::Full => t("sparse.mode_full"),
        CheckoutModeDto::Partial => t("sparse.mode_partial"),
        CheckoutModeDto::Sparse => t("sparse.mode_sparse"),
        CheckoutModeDto::PartialSparse => t("sparse.mode_partial_sparse"),
    }
}

/// Píldora con el modo del worktree (completo, parcial, sparse o ambos).
fn mode_pill(dto: SparseCheckoutDto) -> impl IntoView {
    let mode = dto.mode;
    let filter = dto.partial_filter;
    view! {
        <span class=format!("sparse-mode {}", mode_class(mode)) role="status">
            <Icon name=if mode == CheckoutModeDto::Full { "check" } else { "filter" } />
            {move || mode_label(mode)}
            {filter.map(|f| view! { <code>{f}</code> })}
        </span>
    }
}

/// F-40.2: tarjeta «Rutas del worktree» dentro del panel «Salud».
#[component]
pub fn RepoSparseSection(repo: String, #[prop(into)] on_changed: Callback<()>) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let state = use_async(move || {
        call(VcSparseCheckout {
            repo: path.get_value(),
        })
    });
    let new_paths = RwSignal::new(String::new());
    let adding = RwSignal::new(false);
    let change = RwSignal::new(None::<Change>);
    let input_id = StoredValue::new(unique_id("sparse-add"));
    let done = Callback::new(move |()| {
        state.reload();
        store.refresh(&path.get_value());
        on_changed.run(());
    });

    let add = move || {
        let paths = parse_folder_list(&new_paths.get_untracked());
        if paths.is_empty() {
            return;
        }
        adding.set(true);
        spawn(async move {
            match call(AddSparsePaths {
                repo: path.get_value(),
                paths: paths.clone(),
            })
            .await
            {
                Ok(()) => {
                    new_paths.try_set(String::new());
                    store.success(t("sparse.added"), Some(paths.join(", ")));
                    done.try_run(());
                }
                Err(e) => store.report(&e, &t("sparse.add_failed")),
            }
            adding.try_set(false);
        });
    };

    let body = move || {
        if let Some(e) = state.error.get() {
            return view! { <Callout kind="danger">{e.message}</Callout> }.into_any();
        }
        let Some(dto) = state.data.get() else {
            return view! { <div class="health-skeleton"></div> }.into_any();
        };
        let top = dto.top_level.clone();
        let included = dto.paths.clone();
        let folders = top
            .iter()
            .map(|dir| {
                let present = !dto.sparse
                    || included
                        .iter()
                        .any(|p| p.split('/').next() == Some(dir.as_str()));
                let label = if present {
                    tf("sparse.folder_present", &[("dir", dir.clone())])
                } else {
                    tf("sparse.folder_absent", &[("dir", dir.clone())])
                };
                view! {
                    <li class="sparse-folder" class:absent=!present title=label.clone() aria-label=label>
                        <Icon name=if present { "folder" } else { "eye-off" } />
                        {dir.clone()}
                    </li>
                }
            })
            .collect_view();
        let folders = (!top.is_empty()).then(|| {
            view! {
                <div class="sparse-sub">
                    <h4>{move || t("sparse.top_level")}</h4>
                    <ul class="sparse-folders" aria-label=move || t("sparse.top_level")>{folders}</ul>
                </div>
            }
        });
        let content = if !dto.sparse {
            view! {
                <p class="muted">{move || t("sparse.full_hint")}</p>
                <div class="health-actions">
                    <button class="btn sparse-enable" on:click=move |_| change.set(Some(Change::Enable))>
                        <Icon name="filter" />
                        {move || t("sparse.enable")}
                    </button>
                </div>
            }
            .into_any()
        } else if !dto.cone {
            view! {
                <Callout kind="warn">{move || t("sparse.non_cone")}</Callout>
                <div class="health-actions">
                    <button class="btn sparse-disable" on:click=move |_| change.set(Some(Change::Disable))>
                        {move || t("sparse.disable")}
                    </button>
                </div>
            }
            .into_any()
        } else {
            let rows = if included.is_empty() {
                view! { <li class="sparse-path empty muted">{move || t("sparse.root_only")}</li> }
                    .into_any()
            } else {
                included
                    .iter()
                    .map(|p| {
                        let p2 = p.clone();
                        let aria = tf("sparse.remove_aria", &[("path", p.clone())]);
                        view! {
                            <li class="sparse-path">
                                <Icon name="folder" />
                                <code class="grow">{p.clone()}</code>
                                <button
                                    class="btn ghost sm sparse-remove"
                                    aria-label=aria
                                    on:click=move |_| change.set(Some(Change::Remove(p2.clone())))
                                >
                                    <Icon name="minus" />
                                    {move || t("sparse.remove")}
                                </button>
                            </li>
                        }
                    })
                    .collect_view()
                    .into_any()
            };
            view! {
                <div class="sparse-sub">
                    <h4>{move || t("sparse.included")}</h4>
                    <ul class="sparse-paths" aria-label=move || t("sparse.included")>{rows}</ul>
                </div>
                <form
                    class="sparse-add"
                    on:submit=move |ev| {
                        ev.prevent_default();
                        add();
                    }
                >
                    <label class="sr-only" for=input_id.get_value()>{move || t("sparse.add_label")}</label>
                    <input
                        id=input_id.get_value()
                        class="input mono"
                        placeholder=move || t("sparse.add_placeholder")
                        prop:value=move || new_paths.get()
                        on:input=move |e| new_paths.set(event_target_value(&e))
                    />
                    <button
                        type="submit"
                        class="btn"
                        disabled=move || { adding.get() || parse_folder_list(&new_paths.get()).is_empty() }
                    >
                        <Show when=move || adding.get()>
                            <span class="spinner"></span>
                        </Show>
                        <Icon name="plus" />
                        {move || t("sparse.add")}
                    </button>
                </form>
                <div class="health-actions">
                    <button class="btn ghost sparse-disable" on:click=move |_| change.set(Some(Change::Disable))>
                        {move || t("sparse.disable")}
                    </button>
                </div>
            }
            .into_any()
        };
        view! {
            {content}
            {folders}
        }
        .into_any()
    };

    let wizard = move || {
        let c = change.get()?;
        let dto = state.data.get_untracked()?;
        Some(view! {
            <SparseChangeWizard
                repo=path.get_value()
                change=c
                current=dto.paths
                on_close=move |()| change.set(None)
                on_done=done
            />
        })
    };

    view! {
        <section class="health-card sparse-card" style="--i: 8" aria-labelledby="sparse-card-title">
            <div class="health-card-head">
                <h3 id="sparse-card-title">
                    <span class="health-h3-icon"><Icon name="layers" /></span>
                    {move || t("sparse.title")}
                </h3>
                {move || state.data.get().map(mode_pill)}
            </div>
            {body}
        </section>
        {wizard}
    }
}

/// Wizard de quitar una carpeta, activar o desactivar: vista previa → confirmación.
#[component]
fn SparseChangeWizard(
    repo: String,
    change: Change,
    current: Vec<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let busy = RwSignal::new(false);
    let ack = RwSignal::new(false);
    let repo = StoredValue::new(repo);
    let change = StoredValue::new(change);
    let next: Option<Vec<String>> = match change.get_value() {
        Change::Remove(p) => Some(without(&current, &p)),
        Change::Enable => Some(Vec::new()),
        Change::Disable => None,
    };
    let next = StoredValue::new(next);
    let preview = use_async(move || {
        call(VcSparsePreview {
            repo: repo.get_value(),
            paths: next.get_value(),
        })
    });
    let at_risk = move || {
        preview
            .data
            .with(|p| p.as_ref().is_some_and(|p| !p.at_risk.is_empty()))
    };
    let destructive = !matches!(change.get_value(), Change::Disable);

    let execute = move || {
        busy.set(true);
        let confirmed = ack.get_untracked();
        let repo = repo.get_value();
        spawn(async move {
            let result = match (change.get_value(), next.get_value()) {
                (Change::Remove(_), Some(paths)) => {
                    call(SetSparsePaths {
                        repo,
                        paths,
                        confirmed,
                    })
                    .await
                }
                (Change::Enable, _) => {
                    call(SetSparseEnabled {
                        repo,
                        enabled: true,
                        confirmed,
                    })
                    .await
                }
                _ => {
                    call(SetSparseEnabled {
                        repo,
                        enabled: false,
                        confirmed,
                    })
                    .await
                }
            };
            match result {
                Ok(()) => {
                    store.success(t("sparse.applied"), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("sparse.apply_failed")),
            }
            busy.try_set(false);
        });
    };

    let (title, summary, command, button) = match change.get_value() {
        Change::Remove(p) => (
            tf("sparse.remove_title", &[("path", p.clone())]),
            t("sparse.remove_summary"),
            set_command(&next.get_value().unwrap_or_default()),
            t("sparse.remove"),
        ),
        Change::Enable => (
            t("sparse.enable_title"),
            t("sparse.enable_summary"),
            set_command(&[]),
            t("sparse.enable"),
        ),
        Change::Disable => (
            t("sparse.disable_title"),
            t("sparse.disable_summary"),
            "git sparse-checkout disable".to_string(),
            t("sparse.disable"),
        ),
    };

    let preview_view = move || {
        if let Some(e) = preview.error.get() {
            return view! { <Callout kind="danger">{e.message}</Callout> }.into_any();
        }
        let Some(p) = preview.data.get() else {
            return view! { <div class="health-skeleton"></div> }.into_any();
        };
        preview_lists(p).into_any()
    };

    view! {
        <Wizard
            title=title
            steps=vec![ts("wizard.step_confirm")]
            step=Signal::derive(|| 0usize)
            on_close=on_close
            on_next=move |()| execute()
            next_danger=Signal::derive(move || destructive && at_risk())
            next_label=Signal::derive(move || Some(button.clone()))
            next_disabled=Signal::derive(move || {
                preview.data.get().is_none() || (at_risk() && !ack.get())
            })
            busy=Signal::derive(move || busy.get())
        >
            <div class="sparse-wizard">
                <p>{summary}</p>
                {preview_view}
                <Show when=at_risk>
                    <label class="toggle sparse-ack">
                        <input
                            type="checkbox"
                            prop:checked=move || ack.get()
                            on:change=move |e| ack.set(event_target_checked(&e))
                        />
                        " " {move || t("sparse.ack")}
                    </label>
                </Show>
                <CommandPreview>{command}</CommandPreview>
            </div>
        </Wizard>
    }
}

/// Carpetas que aparecen/desaparecen y archivos con cambios que quedarían fuera.
fn preview_lists(p: SparsePreviewDto) -> impl IntoView {
    let chips = |items: Vec<String>, class: &'static str, icon: &'static str| {
        items
            .into_iter()
            .map(|d| {
                view! {
                    <li class=format!("sparse-chip {class}")>
                        <Icon name=icon />
                        {d}
                    </li>
                }
            })
            .collect_view()
    };
    let nothing = p.appear.is_empty() && p.disappear.is_empty();
    let risk = (!p.at_risk.is_empty()).then(|| {
        let n = p.at_risk.len();
        view! {
            <Callout kind="danger">
                <strong>{tp("sparse.at_risk_one", "sparse.at_risk_many", n)}</strong>
                <ul class="sparse-risk" aria-label=move || t("sparse.at_risk_aria")>
                    {p.at_risk.into_iter().map(|f| view! { <li><code>{f}</code></li> }).collect_view()}
                </ul>
            </Callout>
        }
    });
    view! {
        <div class="sparse-preview">
            {nothing.then(|| view! { <p class="muted">{move || t("sparse.no_folder_change")}</p> })}
            {(!p.appear.is_empty()).then(|| view! {
                <div class="sparse-sub">
                    <h4>{move || t("sparse.appear")}</h4>
                    <ul class="sparse-chips" aria-label=move || t("sparse.appear")>{chips(p.appear.clone(), "appear", "plus")}</ul>
                </div>
            })}
            {(!p.disappear.is_empty()).then(|| view! {
                <div class="sparse-sub">
                    <h4>{move || t("sparse.disappear")}</h4>
                    <ul class="sparse-chips" aria-label=move || t("sparse.disappear")>{chips(p.disappear.clone(), "disappear", "minus")}</ul>
                </div>
            })}
        </div>
        {risk}
    }
}

/// F-40.2: modo del worktree activo en la barra de estado (oculto si es completo).
#[component]
pub fn SparseModeChip() -> impl IntoView {
    let store = Store::get();
    let mode = use_async(move || {
        let repo = match store.active.get() {
            Active::Repo(path) => {
                let state = store.repo(&path);
                state.tick.track();
                Some(state.worktree.get().unwrap_or(path))
            }
            _ => None,
        };
        async move {
            match repo {
                Some(repo) => call(VcSparseCheckout { repo }).await.map(Some),
                None => Ok(None),
            }
        }
    });
    move || {
        let dto = mode.data.get().flatten()?;
        (dto.mode != CheckoutModeDto::Full).then(|| {
            let m = dto.mode;
            view! {
                <span
                    class=format!("statusbar-sparse {}", mode_class(m))
                    title=move || t("sparse.statusbar_title")
                >
                    <Icon name="filter" />
                    {move || mode_label(m)}
                </span>
            }
        })
    }
}
