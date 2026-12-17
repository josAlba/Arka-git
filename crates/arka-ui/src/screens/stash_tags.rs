//! F-09/F-10: secciones de Stashes y Tags de la barra lateral, con sus diálogos.

use std::collections::HashMap;

use arka_contract::{
    CreateTag, DeleteTag, OperationOutcomeDto, PushTags, SignatureDto, Stash, StashApply,
    StashDrop, StashDto, StashPop, TagInfoDto, TagPushResultDto, VcStashDiff, VcStatus,
    VcTagSignatures,
};
use leptos::prelude::*;

use crate::action_tone::Tone;
use crate::binary_diff::stash_sides;
use crate::components::archive_wizard::ArchiveWizard;
use crate::components::blob_viewer::{BinaryPreviews, BlobSides};
use crate::components::highlight::Highlighted;
use crate::components::signature::{SignatureBadge, SignatureDetails};
use crate::components::ui::{Callout, CommandPreview, Dialog, Field, Toggle, Wizard};
use crate::i18n::{t, tf, tp, ts};
use crate::icons::Icon;
use crate::ipc::{call, stream};
use crate::sidebar_search;
use crate::stash_leftovers::{leftovers_summary, stash_leftovers};
use crate::stash_target::current_stash_index;
use crate::store::{Store, ToastKind};
use crate::tag_row::tag_row_label;
use crate::util::{Async, spawn, use_async};

/// Fecha `AAAA-MM-DD` a partir de una marca ISO o de `git` (`2026-12-01 10:00:00 +0100`).
fn short_date(raw: &str) -> String {
    raw.get(..10).unwrap_or(raw).to_string()
}

fn short_hash(raw: &str) -> String {
    raw.chars().take(7).collect()
}

/// F-09.1: `git stash -u` no guarda repositorios/worktrees anidados; si quedan cambios, lo explica.
async fn warn_leftovers(store: Store, repo: String, include_untracked: bool) {
    let Ok(status) = call(VcStatus { repo }).await else {
        return;
    };
    let leftovers = stash_leftovers(&status, include_untracked);
    let Some(list) = leftovers_summary(&leftovers) else {
        return;
    };
    store.toast(
        ToastKind::Info,
        t("stashes.leftovers_title"),
        Some(tf("stashes.leftovers_body", &[("paths", list)])),
    );
}

/// Diálogo para crear un stash con mensaje y opción de incluir untracked.
#[component]
pub fn StashCreateDialog(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let message = RwSignal::new(String::new());
    let untracked = RwSignal::new(true);
    let busy = RwSignal::new(false);

    let create = move || {
        busy.set(true);
        let msg = message.get_untracked();
        let include = untracked.get_untracked();
        let repo = path.get_value();
        spawn(async move {
            match call(Stash {
                repo: repo.clone(),
                message: (!msg.trim().is_empty()).then(|| msg.clone()),
                include_untracked: include,
            })
            .await
            {
                Ok(()) => {
                    store.success(t("stashes.saved"), Some(msg));
                    // Cerrar antes de recargar: la recarga puede desmontar al dueño del diálogo.
                    on_close.try_run(());
                    on_done.try_run(());
                    warn_leftovers(store, repo, include).await;
                }
                Err(e) => store.report(&e, &t("stashes.save_failed")),
            }
            busy.try_set(false);
        });
    };

    view! {
        <Dialog
            title=move || t("stashes.save_title")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(()) disabled=move || busy.get()>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn primary" on:click=move |_| create() disabled=move || busy.get()>
                        <Show when=move || busy.get()><span class="spinner"></span></Show>
                        {move || t("stashes.save")}
                    </button>
                }
                    .into_any()
            })
        >
            <Field
                label=move || t("stashes.message")
                help=move || t("stashes.message_help")
            >
                <input
                    class="input"
                    prop:value=move || message.get()
                    on:input=move |e| message.set(event_target_value(&e))
                    placeholder=move || t("stashes.message_placeholder")
                    autofocus
                    on:keydown=move |e| {
                        if e.key() == "Enter" && !busy.get() {
                            create();
                        }
                    }
                />
            </Field>
            <Toggle
                checked=untracked
                on_change=move |v| untracked.set(v)
                label=move || t("stashes.include_untracked")
            />
            <CommandPreview>
                {move || {
                    let mut cmd = "git stash push".to_string();
                    if untracked.get() {
                        cmd.push_str(" -u");
                    }
                    if !message.get().trim().is_empty() {
                        cmd.push_str(&format!(" -m \"{}\"", message.get().trim()));
                    }
                    cmd
                }}
            </CommandPreview>
        </Dialog>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StashConfirmKind {
    Pop,
    Drop,
}

impl StashConfirmKind {
    fn title(self) -> &'static str {
        match self {
            StashConfirmKind::Pop => ts("stashes.confirm_pop"),
            StashConfirmKind::Drop => ts("stashes.confirm_drop"),
        }
    }
    fn verb(self) -> &'static str {
        match self {
            StashConfirmKind::Pop => ts("stashes.verb_pop"),
            StashConfirmKind::Drop => ts("stashes.verb_drop"),
        }
    }
    fn command(self, index: Option<u32>) -> String {
        let index = index.map_or_else(|| "0".to_string(), |i| i.to_string());
        match self {
            StashConfirmKind::Pop => format!("git stash pop stash@{{{index}}}"),
            StashConfirmKind::Drop => format!("git stash drop stash@{{{index}}}"),
        }
    }
}

/// Confirmación en dos pasos para `pop` y `drop` (la UI destructiva siempre avisa).
///
/// Con `resolve`, el índice no se fija al abrir: la pila puede renumerarse mientras el wizard sigue
/// abierto, así que se busca el índice vigente (por commit) justo antes de ejecutar. Si el stash ya
/// no está, no se hace nada y se avisa.
#[component]
pub fn StashConfirmWizard(
    repo: String,
    #[prop(optional)] index: Option<u32>,
    #[prop(optional)] resolve: Option<Callback<(), Option<u32>>>,
    #[prop(into)] label: String,
    kind: StashConfirmKind,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let busy = RwSignal::new(false);
    let index_sv = StoredValue::new(index);
    let label = StoredValue::new(label);
    // Índice a mostrar: el vigente si se puede resolver, si no el capturado al abrir.
    let shown_index = move || {
        resolve
            .and_then(|r| r.run(()))
            .or(index_sv.get_value())
            .unwrap_or(0)
    };

    let execute = move || {
        if step.get_untracked() == 0 {
            step.set(1);
            return;
        }
        let index = match resolve {
            Some(r) => match r.run(()) {
                Some(current) => Some(current),
                None => {
                    store.toast(ToastKind::Error, t("stashes.gone"), None);
                    on_close.run(());
                    on_done.run(());
                    return;
                }
            },
            None => index_sv.get_value(),
        };
        busy.set(true);
        let repo = path.get_value();
        let kind = kind;
        spawn(async move {
            let result = match kind {
                StashConfirmKind::Pop => call(StashPop { repo, index })
                    .await
                    .map(|out: OperationOutcomeDto| Some(out)),
                StashConfirmKind::Drop => call(StashDrop {
                    repo,
                    index: index.unwrap_or(0),
                })
                .await
                .map(|()| None),
            };
            match result {
                Ok(Some(out)) if out.in_progress => store.success(
                    t("stashes.applied_conflicts"),
                    Some(tp(
                        "stashes.conflicts_before_one",
                        "stashes.conflicts_before_many",
                        out.conflicted_files.len(),
                    )),
                ),
                Ok(Some(out)) => store.success(t("stashes.applied_dropped"), Some(out.message)),
                Ok(None) => store.success(t("stashes.dropped"), None),
                Err(e) => store.report(&e, &t("stashes.operation_failed")),
            }
            busy.try_set(false);
            // Cerrar antes de recargar y sin pánico si el dueño ya se desmontó.
            on_close.try_run(());
            on_done.try_run(());
        });
    };

    let body = move || {
        if step.get() == 0 {
            view! {
                <ul class="summary-list">
                    <li>
                        "Stash " <strong class="mono">{move || format!("stash@{{{}}}", shown_index())}</strong>
                        " · " {label.get_value()}
                    </li>
                    <li>
                        {match kind {
                            StashConfirmKind::Pop => t("stashes.pop_hint"),
                            StashConfirmKind::Drop => t("stashes.drop_hint"),
                        }}
                    </li>
                    {(kind == StashConfirmKind::Drop)
                        .then(|| view! {
                            <li style="color: var(--warn)">{move || t("stashes.only_copy")}</li>
                        })}
                </ul>
                <CommandPreview>{move || kind.command(Some(shown_index()))}</CommandPreview>
            }
            .into_any()
        } else {
            view! {
                <Callout kind=if kind == StashConfirmKind::Drop { "danger" } else { "warn" }>
                    {if kind == StashConfirmKind::Drop {
                        t("stashes.drop_final")
                    } else {
                        t("stashes.pop_safe")
                    }}
                </Callout>
                <p class="muted">{move || t("stashes.review_summary")}</p>
            }
            .into_any()
        }
    };

    view! {
        <Wizard
            title=kind.title()
            steps=vec![ts("wizard.step_summary"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_next=Callback::new(move |()| execute())
            on_back=Callback::new(move |()| step.set(step.get_untracked().saturating_sub(1)))
            next_label=Signal::derive(move || Some(kind.verb().to_string()))
            next_danger=Signal::derive(move || kind == StashConfirmKind::Drop)
            busy=busy
        >
            {body}
        </Wizard>
    }
}

/// Diff de un stash con colores por tipo de línea.
#[component]
pub fn StashDiffDialog(
    repo: String,
    stash: StashDto,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let path = StoredValue::new(repo);
    let index = stash.index;
    let title = tf(
        "stashes.diff_title",
        &[
            ("index", index.to_string()),
            ("message", stash.message.clone()),
        ],
    );
    let diff = use_async(move || {
        call(VcStashDiff {
            repo: path.get_value(),
            index,
        })
    });
    let lines = move || {
        diff.data.with(|d| {
            d.as_ref().map(|text| {
                text.lines()
                    .map(|line| {
                        let class = if line.starts_with("+++")
                            || line.starts_with("---")
                            || line.starts_with("diff ")
                            || line.starts_with("index ")
                        {
                            "meta"
                        } else if line.starts_with("@@") {
                            "hunk"
                        } else if line.starts_with('+') {
                            "add"
                        } else if line.starts_with('-') {
                            "del"
                        } else {
                            ""
                        };
                        view! { <div class=format!("ln {class}")>{line.to_string()}</div> }
                    })
                    .collect_view()
            })
        })
    };

    view! {
        <Dialog
            title=title
            width=920
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn" on:click=move |_| on_close.run(())>{move || t("common.close")}</button>
                }
                    .into_any()
            })
        >
            {move || {
                if diff.loading.get() && diff.data.with(Option::is_none) {
                    view! { <div class="row"><span class="spinner"></span> " " {move || t("stashes.diff_loading")}</div> }.into_any()
                } else if let Some(e) = diff.error.get() {
                    view! { <Callout kind="danger">{e.message}</Callout> }.into_any()
                } else if diff.data.with(|d| d.as_ref().is_some_and(String::is_empty)) {
                    view! { <p class="muted">{move || t("stashes.no_changes")}</p> }.into_any()
                } else {
                    view! {
                        <BinaryPreviews
                            patch=Signal::derive(move || diff.data.get())
                            sides=Signal::derive(move || {
                                let (old, new) = stash_sides(index);
                                Some(BlobSides { repo: path.get_value(), old, new })
                            })
                        />
                        <div class="diff raw-diff">{lines}</div>
                    }
                        .into_any()
                }
            }}
        </Dialog>
    }
}

/// Fila compacta de un stash con acciones contextuales.
///
/// Los diálogos (diff y confirmación) viven en la sección, no en la fila: así una recarga de la
/// lista no deja un wizard colgado de una fila ya desechada.
/// F-09: aplica el stash `index` y avisa (con conflictos, cuántos archivos revisar).
fn apply_stash(store: Store, repo: String, index: u32, on_changed: Callback<()>) {
    spawn(async move {
        match call(StashApply { repo, index }).await {
            Ok(out) if out.in_progress => store.success(
                t("stashes.applied_conflicts"),
                Some(tp(
                    "stashes.conflicts_review_one",
                    "stashes.conflicts_review_many",
                    out.conflicted_files.len(),
                )),
            ),
            Ok(out) => store.success(t("stashes.applied"), Some(out.message)),
            Err(e) => store.report(&e, &t("stashes.operation_failed")),
        }
        on_changed.try_run(());
    });
}

/// #364: barra del stash seleccionado en el grafo (encima de sus archivos): Aplicar, Pop y Borrar.
/// Pop y Borrar pasan por el mismo wizard de confirmación que la barra lateral y buscan el índice
/// vigente por commit antes de ejecutar.
#[component]
pub fn StashActionsBar(
    repo: String,
    stash: StashDto,
    /// Lista vigente de stashes (la pila se renumera).
    #[prop(into)]
    stashes: Signal<Vec<StashDto>>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let stash = StoredValue::new(stash);
    let confirm = RwSignal::new(None::<StashConfirmKind>);
    let current = move || {
        let commit = stash.with_value(|s| s.commit.clone());
        stashes.with(|list| current_stash_index(list, &commit))
    };
    let label = move || {
        let index = current().unwrap_or_else(|| stash.with_value(|s| s.index));
        format!("stash@{{{index}}}")
    };
    view! {
        <section class="stash-bar" aria-label=move || t("stashes.title")>
            <div class="stash-bar-head">
                <span class="stash-bar-icon" aria-hidden="true"><Icon name="stash-save" tone=Tone::Stash /></span>
                <div class="col stash-bar-text">
                    <strong class="mono">{label}</strong>
                    <span class="muted ellipsis">{stash.with_value(|s| s.message.clone())}</span>
                </div>
            </div>
            <div class="row stash-bar-actions">
                <button
                    class="btn sm"
                    type="button"
                    title=move || t("stashes.apply")
                    disabled=move || current().is_none()
                    on:click=move |_| {
                        if let Some(index) = current() {
                            apply_stash(store, path.get_value(), index, on_changed);
                        }
                    }
                >
                    <Icon name="arrow-down" tone=Tone::Stash />
                    {move || t("stash_bar.apply")}
                </button>
                <button
                    class="btn sm"
                    type="button"
                    title=move || t("stashes.pop")
                    disabled=move || current().is_none()
                    on:click=move |_| confirm.set(Some(StashConfirmKind::Pop))
                >
                    <Icon name="stash-pop" tone=Tone::Stash />
                    {move || t("stash_bar.pop")}
                </button>
                <button
                    class="btn sm danger-ghost"
                    type="button"
                    title=move || t("stashes.drop")
                    disabled=move || current().is_none()
                    on:click=move |_| confirm.set(Some(StashConfirmKind::Drop))
                >
                    <Icon name="trash" tone=Tone::Danger />
                    {move || t("stash_bar.drop")}
                </button>
            </div>
            {move || {
                confirm
                    .get()
                    .map(|kind| {
                        view! {
                            <StashConfirmWizard
                                repo=path.get_value()
                                index=stash.with_value(|s| s.index)
                                resolve=Callback::new(move |()| current())
                                label=stash.with_value(|s| s.message.clone())
                                kind=kind
                                on_close=move |()| confirm.set(None)
                                on_done=on_changed
                            />
                        }
                    })
            }}
        </section>
    }
}

#[component]
fn StashRow(
    /// #328: ruta activa; la fila sigue válida al cambiar de worktree.
    #[prop(into)]
    repo: Signal<String>,
    stash: StashDto,
    #[prop(into)] on_changed: Callback<()>,
    #[prop(into)] on_diff: Callback<StashDto>,
    #[prop(into)] on_confirm: Callback<(StashDto, StashConfirmKind)>,
    #[prop(default = None)] on_reveal: Option<Callback<String>>,
    /// #384: búsqueda de la barra lateral, para resaltar el mensaje.
    #[prop(into)]
    query: Signal<String>,
) -> impl IntoView {
    let store = Store::get();
    let path = repo;
    let stash = StoredValue::new(stash);
    let idx = stash.get_value().index;
    let label = stash.get_value().message.clone();
    let branch = stash
        .get_value()
        .branch
        .clone()
        .unwrap_or_else(|| t("stashes.no_branch"));
    let date = short_date(&stash.get_value().date);
    let commit = short_hash(&stash.get_value().commit);
    let title = format!("{label} · {branch} · {date}");
    let branch_meta = branch.clone();
    let date_meta = date.clone();
    let label_diff = label.clone();
    let label_apply = label.clone();
    let label_pop = label.clone();
    let label_drop = label.clone();

    let apply = move || apply_stash(store, path.get_untracked(), idx, on_changed);

    view! {
        <div class="side-item stash" title=title>
            <span class="side-ico"><Icon name="stash-save" tone=Tone::Stash /></span>
            <button
                type="button"
                class="stash-main"
                data-search-result=""
                title=move || t("stashes.reveal")
                on:click=move |_| {
                    if let Some(cb) = on_reveal {
                        cb.run(stash.get_value().commit);
                    }
                }
            >
                <span class="ellipsis stash-msg">
                    <Highlighted full=label.clone() label=label.clone() query=query />
                </span>
                <span class="stash-meta">
                    <span class="mono" title=move || t("stashes.origin")>{branch_meta}</span>
                    " · " {date_meta} " · " <span class="mono">{commit}</span>
                </span>
            </button>
            <span class="actions">
                <button
                    class="btn ghost sm"
                    aria-label=move || tf("stashes.diff_aria", &[("label", label_diff.clone())])
                    title=move || t("stashes.diff")
                    on:click=move |_| on_diff.run(stash.get_value())
                >
                    <Icon name="eye" />
                </button>
                <button
                    class="btn ghost sm"
                    aria-label=move || tf("stashes.apply_aria", &[("label", label_apply.clone())])
                    title=move || t("stashes.apply")
                    on:click=move |_| apply()
                >
                    <Icon name="arrow-down" tone=Tone::Stash />
                </button>
                <button
                    class="btn ghost sm"
                    aria-label=move || tf("stashes.pop_aria", &[("label", label_pop.clone())])
                    title=move || t("stashes.pop")
                    on:click=move |_| on_confirm.run((stash.get_value(), StashConfirmKind::Pop))
                >
                    <Icon name="stash-pop" tone=Tone::Stash />
                </button>
                <button
                    class="btn ghost sm"
                    aria-label=move || tf("stashes.drop_aria", &[("label", label_drop.clone())])
                    title=move || t("stashes.drop")
                    on:click=move |_| on_confirm.run((stash.get_value(), StashConfirmKind::Drop))
                >
                    <Icon name="close" tone=Tone::Danger />
                </button>
            </span>
        </div>
    }
}

/// Sección «Stashes» con contador, estados vacío/carga/error y creación.
#[component]
pub fn StashesSection(
    /// #328: ruta activa (worktree o repo base); cambiarla no recrea la sección.
    #[prop(into)]
    repo: Signal<String>,
    stashes: Async<Vec<StashDto>>,
    #[prop(into)] has_changes: Signal<bool>,
    #[prop(into)] on_changed: Callback<()>,
    /// #364: clic en un stash: lo revela en el grafo (commit del stash).
    #[prop(optional, into)]
    on_reveal: Option<Callback<String>>,
    /// #384: búsqueda de la barra lateral (por mensaje o `stash@{n}`).
    #[prop(optional, into)]
    query: Option<Signal<String>>,
) -> impl IntoView {
    let path = repo;
    let open = RwSignal::new(true);
    let create_open = RwSignal::new(false);
    let diff_stash = RwSignal::new(None::<StashDto>);
    let confirm = RwSignal::new(None::<(StashDto, StashConfirmKind)>);
    let query = query.unwrap_or_else(|| Signal::derive(String::new));
    let searching = move || !query.with(|q| q.trim().is_empty());
    let keep = move |s: &StashDto| {
        query.with(|q| {
            sidebar_search::matches(&s.message, q)
                || sidebar_search::matches(&format!("stash@{{{}}}", s.index), q)
        })
    };
    let count = move || {
        stashes.data.with(|s| {
            s.as_ref()
                .map_or(0, |l| l.iter().filter(|x| keep(x)).count())
        })
    };

    view! {
        <Show when=move || { !searching() || count() > 0 }>
        <div class="side-section">
            <button
                class="side-section-toggle"
                on:click=move |_| open.update(|o| *o = !*o)
                aria-expanded=move || if open.get() { "true" } else { "false" }
            >
                <span class="icon chevron">
                    {move || if open.get() {
                        view! { <Icon name="chevron-down" /> }.into_any()
                    } else {
                        view! { <Icon name="chevron-right" /> }.into_any()
                    }}
                </span>
                <span class="icon"><Icon name="stash-save" tone=Tone::Stash /></span>
                <span class="grow sec-label">{move || t("stashes.title")}</span>
                <span class="sec-count">{count}</span>
            </button>
            <button
                class="btn ghost sm sec-action"
                aria-label=move || t("stashes.create")
                disabled=move || !has_changes.get()
                title=move || if has_changes.get() {
                    {move || t("repo.stash_hint")}
                } else {
                    {move || t("repo.stash_empty")}
                }
                on:click=move |_| create_open.set(true)
            >
                <Icon name="plus" />
            </button>
        </div>
        <Show when=move || open.get() || searching() fallback=|| ()>
            {move || {
                if stashes.loading.get() && stashes.data.with(Option::is_none) {
                    Some(view! {
                        <div class="side-empty" role="status">
                            <span class="spinner"></span> " " {move || t("stashes.loading")}
                        </div>
                    }
                        .into_any())
                } else if let Some(e) = stashes.error.get() {
                    if e.code == "git.not-installed" {
                        return None;
                    }
                    Some(view! {
                        <div class="side-error" role="alert">
                            <Icon name="warn" /> " " {e.message}
                        </div>
                    }
                        .into_any())
                } else if count() == 0 {
                    Some(view! {
                        <div class="side-empty">
                            {move || t("stashes.empty")}
                        </div>
                    }
                        .into_any())
                } else {
                    None
                }
            }}
            // Filas con clave: una recarga solo cambia las que cambian, sin reconstruir la lista.
            // Con error de recarga no se pintan filas viejas accionables junto al aviso.
            <For
                each=move || {
                    if stashes.error.with(Option::is_some) {
                        Vec::new()
                    } else {
                        stashes
                            .data
                            .get()
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|x| keep(x))
                            .collect()
                    }
                }
                key=|s| (s.index, s.commit.clone())
                let:stash
            >
                <StashRow
                    repo=path
                    stash=stash
                    on_changed=on_changed
                    on_diff=move |s| diff_stash.set(Some(s))
                    on_confirm=move |(s, kind)| confirm.set(Some((s, kind)))
                    on_reveal=on_reveal
                    query=query
                />
            </For>
        </Show>
        </Show>
        {move || {
            diff_stash
                .get()
                .map(|s| {
                    view! {
                        <StashDiffDialog
                            repo=path.get_untracked()
                            stash=s
                            on_close=move |()| diff_stash.set(None)
                        />
                    }
                })
        }}
        {move || {
            confirm
                .get()
                .map(|(s, kind)| {
                    view! {
                        <StashConfirmWizard
                            repo=path.get_untracked()
                            index=s.index
                            resolve=Callback::new(move |()| {
                                // Lista no fiable (error de recarga): mejor no actuar.
                                if stashes.error.with_untracked(Option::is_some) {
                                    return None;
                                }
                                stashes.data.with_untracked(|list| {
                                    list.as_deref()
                                        .and_then(|list| current_stash_index(list, &s.commit))
                                })
                            })
                            label=s.message.clone()
                            kind=kind
                            on_close=move |()| confirm.set(None)
                            on_done=on_changed
                        />
                    }
                })
        }}
        {move || {
            create_open
                .get()
                .then(|| {
                    view! {
                        <StashCreateDialog
                            repo=path.get_untracked()
                            on_close=move |()| create_open.set(false)
                            on_done=on_changed
                        />
                    }
                })
        }}
    }
}

/// Diálogo para crear un tag ligero o anotado sobre HEAD, rama o commit.
#[component]
pub fn TagCreateDialog(
    repo: String,
    #[prop(into)] branches: Signal<Option<Vec<String>>>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let name = RwSignal::new(String::new());
    let target = RwSignal::new("HEAD".to_string());
    let message = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let annotated = move || !message.get().trim().is_empty();
    let candidates = move || branches.get().unwrap_or_default();

    let create = move || {
        busy.set(true);
        let tag = name.get_untracked().trim().to_string();
        let t = target.get_untracked().trim().to_string();
        let msg = message.get_untracked();
        spawn(async move {
            match call(CreateTag {
                repo: path.get_value(),
                name: tag.clone(),
                target: t.clone(),
                message: (!msg.trim().is_empty()).then(|| msg.clone()),
            })
            .await
            {
                Ok(()) => {
                    store.success(
                        tf("tags.created", &[("name", tag.clone())]),
                        Some(tf("tags.on", &[("target", t.clone())])),
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &crate::i18n::t("tags.create_failed")),
            }
            busy.try_set(false);
        });
    };

    view! {
        <Dialog
            title=move || t("tags.new")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(()) disabled=move || busy.get()>
                        {move || t("common.cancel")}
                    </button>
                    <button
                        class="btn primary"
                        on:click=move |_| create()
                        disabled=move || busy.get() || name.get().trim().is_empty() || target.get().trim().is_empty()
                    >
                        <Show when=move || busy.get()><span class="spinner"></span></Show>
                        {move || t("tags.create")}
                    </button>
                }
                    .into_any()
            })
        >
            <Field label=move || t("common.name") help=move || t("tags.name_help")>
                <input
                    class="input mono"
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                    placeholder="v1.0.0"
                    autofocus
                />
            </Field>
            <Field label=move || t("tags.target") help=move || t("tags.target_help")>
                <input
                    class="input mono"
                    list="tag-target-candidates"
                    prop:value=move || target.get()
                    on:input=move |e| target.set(event_target_value(&e))
                />
                <datalist id="tag-target-candidates">
                    {move || {
                        candidates()
                            .into_iter()
                            .map(|b| view! { <option value=b></option> })
                            .collect_view()
                    }}
                </datalist>
            </Field>
            <Field label=move || t("tags.message_optional") help=move || t("tags.message_help")>
                <textarea
                    class="input"
                    rows="3"
                    prop:value=move || message.get()
                    on:input=move |e| message.set(event_target_value(&e))
                    placeholder=move || t("tags.message_placeholder")
                ></textarea>
            </Field>
            <CommandPreview>
                {move || {
                    let n = name.get();
                    let n = if n.trim().is_empty() { "<nombre>".to_string() } else { n.trim().to_string() };
                    let t = target.get();
                    let t = if t.trim().is_empty() { "HEAD".to_string() } else { t.trim().to_string() };
                    if annotated() {
                        format!("git tag -a {n} -m \"{}\" {t}", message.get().trim())
                    } else {
                        format!("git tag {n} {t}")
                    }
                }}
            </CommandPreview>
        </Dialog>
    }
}

/// Diálogo de borrado de tag con opción de eliminar también en el remoto.
#[component]
pub fn DeleteTagDialog(
    repo: String,
    tag: TagInfoDto,
    #[prop(into)] has_remote: Signal<bool>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let remote = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let tag = StoredValue::new(tag);
    let name = tag.get_value().name.clone();
    let delete_name = name.clone();
    let display_name = name.clone();
    let command_name = name.clone();

    let delete = move || {
        busy.set(true);
        let remote = remote.get_untracked();
        let name = delete_name.clone();
        spawn(async move {
            match call(DeleteTag {
                repo: path.get_value(),
                name: name.clone(),
                remote,
            })
            .await
            {
                Ok(()) => {
                    store.success(
                        tf("tags.deleted", &[("name", name.clone())]),
                        remote.then(|| t("tags.deleted_remote")),
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("tags.delete_failed")),
            }
            busy.try_set(false);
        });
    };

    view! {
        <Dialog
            title=move || crate::i18n::t("tags.delete_title")
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(()) disabled=move || busy.get()>
                        {move || t("common.cancel")}
                    </button>
                    <button class="btn danger solid" on:click=move |_| delete() disabled=move || busy.get()>
                        <Show when=move || busy.get()><span class="spinner"></span></Show>
                        {move || t("tags.delete_title")}
                    </button>
                }
                    .into_any()
            })
        >
            <Callout kind="warn">
                {move || t("tags.delete_warning")} <strong class="mono">{display_name}</strong> {move || t("tags.delete_warning_suffix")}
            </Callout>
            <label class="toggle">
                <input
                    type="checkbox"
                    prop:checked=move || remote.get()
                    disabled=move || !has_remote.get()
                    on:change=move |e| remote.set(event_target_checked(&e))
                />
                {move || t("tags.delete_remote")}
            </label>
            <Show when=move || !has_remote.get()>
                <p class="muted">{move || t("tags.no_remote_delete")}</p>
            </Show>
            <CommandPreview>
                {move || {
                    let local = format!("git tag -d {command_name}");
                    if remote.get() {
                        format!("{local}\ngit push origin :refs/tags/{command_name}")
                    } else {
                        local
                    }
                }}
            </CommandPreview>
        </Dialog>
    }
}

/// Publica uno o varios tags mostrando el progreso de git y el resultado por tag.
#[component]
pub fn PushTagsDialog(
    repo: String,
    names: Vec<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let names = StoredValue::new(names);
    let busy = RwSignal::new(false);
    let started = RwSignal::new(false);
    let log = RwSignal::new(Vec::<String>::new());
    let results = RwSignal::new(None::<Vec<TagPushResultDto>>);

    let run = move || {
        if started.get_untracked() {
            return;
        }
        started.set(true);
        busy.set(true);
        log.set(Vec::new());
        results.set(None);
        let (fut, _cancel) = stream(
            PushTags {
                repo: path.get_value(),
                names: names.get_value(),
            },
            move |line| {
                log.try_update(|l| {
                    l.push(line);
                    if l.len() > 200 {
                        l.drain(..l.len() - 200);
                    }
                });
            },
        );
        spawn(async move {
            match fut.await {
                Ok(list) => {
                    let failed = list.iter().filter(|r| !r.ok).count();
                    if failed == 0 {
                        store.success(
                            t("tags.published"),
                            Some(tp(
                                "tags.published_count_one",
                                "tags.published_count_many",
                                list.len(),
                            )),
                        );
                    } else {
                        store.success(
                            t("tags.publish_errors"),
                            Some(tf(
                                "tags.publish_failed_count",
                                &[
                                    ("failed", failed.to_string()),
                                    ("total", list.len().to_string()),
                                ],
                            )),
                        );
                    }
                    results.set(Some(list));
                }
                Err(e) => store.report(&e, &t("tags.publish_failed")),
            }
            busy.try_set(false);
            on_done.try_run(());
        });
    };

    view! {
        <Dialog
            title=move || t("tags.publish_title")
            on_close=on_close
            footer=Box::new(move || {
                if started.get() {
                    view! {
                        <button class="btn" on:click=move |_| on_close.run(()) disabled=move || busy.get()>
                            {move || t("common.close")}
                        </button>
                    }
                        .into_any()
                } else {
                    view! {
                        <button class="btn ghost" on:click=move |_| on_close.run(())>{move || t("common.cancel")}</button>
                        <button class="btn primary" on:click=move |_| run()>{move || t("tags.publish")}</button>
                    }
                        .into_any()
                }
            })
        >
            <p class="muted">
                {move || tp("tags.publish_send_one", "tags.publish_send_many", names.get_value().len())} {names.get_value().len()} {move || tp("tags.publish_send_suffix_one", "tags.publish_send_suffix_many", names.get_value().len())}
                <span class="mono">"git push origin refs/tags/…"</span> "."
            </p>
            <ul class="summary-list">
                {names
                    .get_value()
                    .into_iter()
                    .map(|n| view! { <li class="mono">{n}</li> })
                    .collect_view()}
            </ul>
            <Show when=move || !log.get().is_empty() || busy.get()>
                <pre class="push-log" aria-live="polite">
                    {move || log.get().join("\n")}
                </pre>
            </Show>
            {move || {
                results
                    .get()
                    .map(|list| {
                        view! {
                            <ul class="push-results">
                                {list
                                    .into_iter()
                                    .map(|r| {
                                        view! {
                                            <li class=if r.ok { "ok" } else { "fail" }>
                                                {if r.ok {
                                                    view! { <Icon name="check" /> }.into_any()
                                                } else {
                                                    view! { <Icon name="warn" /> }.into_any()
                                                }}
                                                <span class="mono">{r.name}</span>
                                                {r.message.map(|m| view! { <span class="muted">{m}</span> })}
                                            </li>
                                        }
                                    })
                                    .collect_view()}
                            </ul>
                        }
                    })
            }}
        </Dialog>
    }
}

/// Sección «Tags» con publicación individual o masiva.
#[component]
pub fn TagsSection(
    /// #328: ruta activa (worktree o repo base); cambiarla no recrea la sección.
    #[prop(into)]
    repo: Signal<String>,
    /// Ruta de la pestaña base: la petición de la paleta se publica con esta clave.
    #[prop(into)]
    request_repo: String,
    tags: Async<Vec<TagInfoDto>>,
    #[prop(into)] branches: Signal<Option<Vec<String>>>,
    #[prop(into)] has_remote: Signal<bool>,
    #[prop(into)] on_show: Callback<String>,
    #[prop(into)] on_changed: Callback<()>,
    /// #384: búsqueda de la barra lateral (por nombre).
    #[prop(optional, into)]
    query: Option<Signal<String>>,
) -> impl IntoView {
    let path = repo;
    let open = RwSignal::new(false);
    let query = query.unwrap_or_else(|| Signal::derive(String::new));
    let searching = move || !query.with(|q| q.trim().is_empty());
    let create_open = RwSignal::new(false);
    let delete_tag = RwSignal::new(None::<TagInfoDto>);
    let push_names = RwSignal::new(None::<Vec<String>>);
    // F-38.1: menú contextual del tag con «Archivar…».
    let tag_menu = RwSignal::new(None::<(String, f64, f64)>);
    let archive_tag = RwSignal::new(None::<String>);
    let store = Store::get();

    // F-53: «Nuevo tag» desde la paleta abre el mismo diálogo que el botón «+».
    let create_tick = store.create_tag_tick(&request_repo);
    Effect::new(move |_| {
        if create_tick.get() > 0 {
            create_tick.set(0);
            create_open.set(true);
        }
    });

    let consult_remote = RwSignal::new(false);
    Effect::new(move |_| {
        tags.data.track();
        consult_remote.set(false);
    });
    let published_tags = use_async(move || {
        let requested = consult_remote.get();
        let repo = path.get_untracked();
        async move {
            if requested {
                call(arka_contract::VcPublishedTags { repo })
                    .await
                    .map(Some)
            } else {
                Ok(None)
            }
        }
    });
    // F-31: firma de los tags anotados, en segundo plano (solo se verifican los firmados).
    let tag_sigs = RwSignal::new(HashMap::<String, SignatureDto>::new());
    let sig_open = RwSignal::new(None::<(String, SignatureDto)>);
    Effect::new(move |_| {
        let annotated = tags
            .data
            .with(|d| d.as_ref().is_some_and(|l| l.iter().any(|t| t.annotated)));
        if !annotated {
            return;
        }
        let repo = path.get_untracked();
        spawn(async move {
            if let Ok(list) = call(VcTagSignatures { repo }).await {
                tag_sigs.try_set(list.into_iter().map(|t| (t.name, t.signature)).collect());
            }
        });
    });

    let count = move || tags.data.with(|s| s.as_ref().map_or(0, Vec::len));
    let shown_count = move || {
        tags.data.with(|s| {
            s.as_ref().map_or(0, |l| {
                l.iter()
                    .filter(|x| query.with(|q| sidebar_search::matches(&x.name, q)))
                    .count()
            })
        })
    };
    let all_names = move || {
        tags.data
            .with(|s| {
                s.as_ref()
                    .map(|l| l.iter().map(|t| t.name.clone()).collect())
            })
            .unwrap_or_default()
    };

    view! {
        <Show when=move || { !searching() || shown_count() > 0 }>
        <div class="side-section">
            <button
                class="side-section-toggle"
                on:click=move |_| open.update(|o| *o = !*o)
                aria-expanded=move || if open.get() || searching() { "true" } else { "false" }
            >
                <span class="icon chevron">
                    {move || if open.get() || searching() {
                        view! { <Icon name="chevron-down" /> }.into_any()
                    } else {
                        view! { <Icon name="chevron-right" /> }.into_any()
                    }}
                </span>
                <span class="icon"><Icon name="tag" tone=Tone::Tag /></span>
                <span class="grow sec-label">"Tags"</span>
                <span class="sec-count">{shown_count}</span>
            </button>
            <button class="btn ghost sm sec-action"
                aria-label=move || t("tags.check_remote") title=move || t("tags.check_remote")
                disabled=move || !has_remote.get() || count() == 0 || published_tags.loading.get()
                on:click=move |_| { consult_remote.set(true); published_tags.reload(); }>
                <Icon name="cloud" />
            </button>
            <button
                class="btn ghost sm sec-action"
                aria-label=move || t("tags.publish_all")
                title=move || if !has_remote.get() {
                    t("tags.no_remote")
                } else if count() == 0 {
                    t("tags.nothing_to_publish")
                } else {
                    tf("tags.publish_all_remote", &[("n", count().to_string())])
                }
                disabled=move || !has_remote.get() || count() == 0
                on:click=move |_| push_names.set(Some(all_names()))
            >
                <Icon name="arrow-up" />
            </button>
            <button
                class="btn ghost sm sec-action"
                aria-label=move || t("tags.create")
                title=move || t("tags.create_hint")
                on:click=move |_| create_open.set(true)
            >
                <Icon name="plus" />
            </button>
        </div>
        {move || published_tags.error.get().filter(|e| e.code != "git.not-installed" || !tags.error.with(|err| err.as_ref().is_some_and(|err| err.code == e.code))).map(|e| view! { <div class="side-error" role="alert"><Icon name="warn" /> {e.message}</div> })}
        <Show when=move || open.get() || searching() fallback=|| ()>
            {move || {
                if tags.loading.get() && tags.data.with(Option::is_none) {
                    view! {
                        <div class="side-empty" role="status">
                            <span class="spinner"></span> " " {move || t("tags.loading")}
                        </div>
                    }
                        .into_any()
                } else if let Some(e) = tags.error.get() {
                    if e.code == "git.not-installed" {
                        return ().into_any();
                    }
                    view! {
                        <div class="side-error" role="alert">
                            <Icon name="warn" /> " " {e.message}
                        </div>
                    }
                        .into_any()
                } else if count() == 0 {
                    view! {
                        <div class="side-empty">
                            {move || t("tags.empty")}
                        </div>
                    }
                        .into_any()
                } else {
                    tags.data
                        .with(|s| {
                            s.as_ref()
                                .map(|list| {
                                    list.iter()
                                        .filter(|tag| query.with(|q| sidebar_search::matches(&tag.name, q)))
                                        .map(|tag| {
                                            let t = tag.clone();
                                            let name = t.name.clone();
                                            let delete = t.clone();
                                            let push_name = t.name.clone();
                                            let push_click = push_name.clone();
                                            let published = if consult_remote.get() && !published_tags.loading.get() && published_tags.error.with(Option::is_none) {
                                                published_tags.data.with(|data| data.as_ref().and_then(Option::as_ref).map(|names| names.contains(&name)))
                                            } else { None };
                                            let status_text = match published {
                                                Some(true) => crate::i18n::t("tags.published_remote"),
                                                Some(false) => crate::i18n::t("tags.local_only"),
                                                None => crate::i18n::t("tags.unchecked"),
                                            };
                                            let show = name.clone();
                                            let show_dbl = name.clone();
                                            let menu_name = name.clone();
                                            let date = short_date(&t.date);
                                            let annotated = t.annotated;
                                            let label_name = name.clone();
                                            let label_date = date.clone();
                                            let label_status = status_text.clone();
                                            // #270: el nombre accesible reúne lo que la fila enseña con iconos.
                                            let aria = move || {
                                                tag_row_label(
                                                    &label_name,
                                                    annotated.then(|| crate::i18n::t("tags.annotated")).as_deref(),
                                                    &label_date,
                                                    &label_status,
                                                )
                                            };
                                            view! {
                                                // #270: la fila es un botón (teclado); la firma y las acciones son
                                                // hermanos, no hijos, para no anidar controles interactivos.
                                                <div class="tag-row">
                                                <button
                                                    type="button"
                                                    class="side-item tag"
                                                    data-search-result=""
                                                    title=crate::i18n::t("tags.show_only")
                                                    aria-label=aria
                                                    on:click=move |_| on_show.run(show.clone())
                                                    on:dblclick=move |_| on_show.run(show_dbl.clone())
                                                    on:contextmenu=move |e: web_sys::MouseEvent| {
                                                        e.prevent_default();
                                                        tag_menu.set(Some((
                                                            menu_name.clone(),
                                                            f64::from(e.client_x()),
                                                            f64::from(e.client_y()),
                                                        )));
                                                    }
                                                >
                                                    // Los " " no se pintan (flex), pero separan las palabras del texto
                                                    // visible para que coincida con el nombre accesible (WCAG 2.5.3).
                                                    <span class="side-ico"><Icon name="tag" tone=Tone::Tag /></span>
                                                    <span class="tag-name ellipsis">
                                                        <Highlighted full=name.clone() label=name.clone() query=query />
                                                    </span>
                                                    " "
                                                    {annotated
                                                        .then(|| view! {
                                                            <span class="tag-badge" title=move || crate::i18n::t("tags.annotated_hint")>{move || crate::i18n::t("tags.annotated")}</span>
                                                        })}
                                                    " "
                                                    <span class="tag-remote" title=move || status_text.clone()>
                                                        {(published == Some(true)).then(|| view! { <Icon name="cloud" /> })}
                                                    </span>
                                                    " "
                                                    // Última: si no cabe, pasa a una segunda línea que no se ve.
                                                    <span class="muted side-date">{date}</span>
                                                </button>
                                                    {
                                                        let sig_name = name.clone();
                                                        move || {
                                                            let open_name = sig_name.clone();
                                                            tag_sigs
                                                                .with(|m| m.get(&sig_name).cloned())
                                                                .map(|sig| {
                                                                    let detail = sig.clone();
                                                                    view! {
                                                                        <SignatureBadge
                                                                            signature=sig
                                                                            on_click=Callback::new(move |()| {
                                                                                sig_open.set(Some((open_name.clone(), detail.clone())));
                                                                            })
                                                                        />
                                                                    }
                                                                })
                                                        }
                                                    }
                                                    <span class="actions">
                                                        <Show when=move || has_remote.get() && published != Some(true)>
                                                            <button
                                                                class="btn ghost sm"
                                                                aria-label=crate::i18n::t("tags.publish_remote")
                                                                title=move || crate::i18n::t("tags.publish_remote")
                                                                on:click={
                                                                    let name = push_click.clone();
                                                                    move |e| {
                                                                        e.stop_propagation();
                                                                        push_names.set(Some(vec![name.clone()]));
                                                                    }
                                                                }
                                                            >
                                                                <Icon name="arrow-up" />
                                                            </button>
                                                        </Show>
                                                        <button
                                                            class="btn ghost sm"
                                                            aria-label=crate::i18n::t("tags.delete_title")
                                                            title=move || crate::i18n::t("tags.delete_title")
                                                            on:click=move |e| {
                                                                e.stop_propagation();
                                                                delete_tag.set(Some(delete.clone()));
                                                            }
                                                        >
                                                            <Icon name="close" />
                                                        </button>
                                                    </span>
                                                </div>
                                            }
                                        })
                                        .collect_view()
                                        .into_any()
                                })
                                .unwrap_or_else(|| ().into_any())
                        })
                        .into_any()
                }
            }}
        </Show>
        </Show>
        {move || {
            tag_menu.get().map(|(name, x, y)| {
                let target = name.clone();
                view! {
                    <div class="ctx-backdrop" on:click=move |_| tag_menu.set(None)></div>
                    <div
                        class="ctx-menu side-tag-menu"
                        style=format!("left: {x}px; top: {y}px")
                        role="menu"
                        aria-label=tf("archive.tag_menu_aria", &[("name", name)])
                    >
                        <button
                            class="ctx-item side-archive"
                            role="menuitem"
                            on:click=move |_| {
                                tag_menu.set(None);
                                archive_tag.set(Some(target.clone()));
                            }
                        >
                            <Icon name="download" />
                            {move || format!(" {}", t("archive.menu"))}
                        </button>
                    </div>
                }
            })
        }}
        {move || {
            archive_tag.get().map(|reference| {
                view! {
                    <ArchiveWizard
                        repo=path.get_untracked()
                        reference=reference
                        on_close=move |()| archive_tag.set(None)
                    />
                }
            })
        }}
        {move || {
            sig_open
                .get()
                .map(|(name, sig)| {
                    view! {
                        <Dialog
                            title=tf("signature.tag_title", &[("name", name)])
                            on_close=move |()| sig_open.set(None)
                            footer=Box::new(move || {
                                view! {
                                    <button class="btn primary" on:click=move |_| sig_open.set(None)>
                                        {move || t("common.close")}
                                    </button>
                                }
                                    .into_any()
                            })
                        >
                            <SignatureDetails signature=sig />
                        </Dialog>
                    }
                })
        }}
        {move || {
            create_open
                .get()
                .then(|| {
                    view! {
                        <TagCreateDialog
                            repo=path.get_untracked()
                            branches=branches
                            on_close=move |()| create_open.set(false)
                            on_done=on_changed
                        />
                    }
                })
        }}
        {move || {
            delete_tag
                .get()
                .map(|tag| {
                    view! {
                        <DeleteTagDialog
                            repo=path.get_untracked()
                            tag=tag
                            has_remote=has_remote
                            on_close=move |()| delete_tag.set(None)
                            on_done=on_changed
                        />
                    }
                })
        }}
        {move || {
            push_names
                .get()
                .map(|names| {
                    view! {
                        <PushTagsDialog
                            repo=path.get_untracked()
                            names=names
                            on_close=move |()| push_names.set(None)
                            on_done=on_changed
                        />
                    }
                })
        }}
    }
}
