//! F-09/F-10: secciones de Stashes y Tags de la barra lateral, con sus diálogos.

use arka_contract::{
    CreateTag, DeleteTag, OperationOutcomeDto, PushTags, Stash, StashApply, StashDrop, StashDto,
    StashPop, TagInfoDto, TagPushResultDto, VcStashDiff,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Dialog, Field, Toggle, Wizard};
use crate::i18n::{t, ts};
use crate::icons::Icon;
use crate::ipc::{call, stream};
use crate::store::Store;
use crate::util::{Async, spawn, use_async};

/// Fecha `AAAA-MM-DD` a partir de una marca ISO o de `git` (`2026-12-01 10:00:00 +0100`).
fn short_date(raw: &str) -> String {
    raw.get(..10).unwrap_or(raw).to_string()
}

fn short_hash(raw: &str) -> String {
    raw.chars().take(7).collect()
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
        spawn(async move {
            match call(Stash {
                repo: path.get_value(),
                message: (!msg.trim().is_empty()).then(|| msg.clone()),
                include_untracked: include,
            })
            .await
            {
                Ok(()) => {
                    store.success(t("stashes.saved"), Some(msg));
                    on_done.run(());
                    on_close.run(());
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
                        "Cancelar"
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
            StashConfirmKind::Pop => "Aplicar y borrar stash",
            StashConfirmKind::Drop => "Borrar stash",
        }
    }
    fn verb(self) -> &'static str {
        match self {
            StashConfirmKind::Pop => "Aplicar y borrar",
            StashConfirmKind::Drop => "Borrar stash",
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
#[component]
pub fn StashConfirmWizard(
    repo: String,
    #[prop(optional)] index: Option<u32>,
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

    let execute = move || {
        if step.get_untracked() == 0 {
            step.set(1);
            return;
        }
        busy.set(true);
        let repo = path.get_value();
        let index = index_sv.get_value();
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
                    Some(format!(
                        "{} archivo(s) en conflicto. Resuélvelos antes de continuar.",
                        out.conflicted_files.len()
                    )),
                ),
                Ok(Some(out)) => store.success("Stash aplicado y borrado", Some(out.message)),
                Ok(None) => store.success("Stash borrado", None),
                Err(e) => store.report(&e, "No se pudo completar la operación"),
            }
            busy.try_set(false);
            on_done.run(());
            on_close.run(());
        });
    };

    let body = move || {
        if step.get() == 0 {
            view! {
                <ul class="summary-list">
                    <li>
                        "Stash " <strong class="mono">{format!("stash@{{{}}}", index_sv.get_value().unwrap_or(0))}</strong>
                        " · " {label.get_value()}
                    </li>
                    <li>
                        {match kind {
                            StashConfirmKind::Pop => "Se aplican los cambios y el stash se elimina de la pila.",
                            StashConfirmKind::Drop => "Se elimina el stash de la pila sin aplicar sus cambios. No se puede deshacer.",
                        }}
                    </li>
                    {(kind == StashConfirmKind::Drop)
                        .then(|| view! {
                            <li style="color: var(--warn)">"Los cambios guardados solo existen en este stash."</li>
                        })}
                </ul>
                <CommandPreview>{kind.command(index_sv.get_value())}</CommandPreview>
            }
            .into_any()
        } else {
            view! {
                <Callout kind=if kind == StashConfirmKind::Drop { "danger" } else { "warn" }>
                    {if kind == StashConfirmKind::Drop {
                        "Última confirmación: el stash se borrará definitivamente."
                    } else {
                        "Si hay conflictos, el stash se conservará en la pila para que no pierdas nada."
                    }}
                </Callout>
                <p class="muted">"Revisa el resumen antes de continuar."</p>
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
    let title = format!("Stash@{{{index}}} · {}", stash.message);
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
                    <button class="btn" on:click=move |_| on_close.run(())>"Cerrar"</button>
                }
                    .into_any()
            })
        >
            {move || {
                if diff.loading.get() && diff.data.with(Option::is_none) {
                    view! { <div class="row"><span class="spinner"></span> "Cargando diff…"</div> }.into_any()
                } else if let Some(e) = diff.error.get() {
                    view! { <Callout kind="danger">{e.message}</Callout> }.into_any()
                } else if diff.data.with(|d| d.as_ref().is_some_and(String::is_empty)) {
                    view! { <p class="muted">{move || t("stashes.no_changes")}</p> }.into_any()
                } else {
                    view! { <div class="diff raw-diff">{lines}</div> }.into_any()
                }
            }}
        </Dialog>
    }
}

/// Fila compacta de un stash con acciones contextuales.
#[component]
fn StashRow(
    repo: String,
    stash: StashDto,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let diff_stash = RwSignal::new(None::<StashDto>);
    let confirm = RwSignal::new(None::<StashConfirmKind>);
    let stash = StoredValue::new(stash);
    let idx = stash.get_value().index;
    let label = stash.get_value().message.clone();
    let branch = stash
        .get_value()
        .branch
        .clone()
        .unwrap_or_else(|| "sin rama".into());
    let date = short_date(&stash.get_value().date);
    let commit = short_hash(&stash.get_value().commit);
    let title = format!("{label} · {branch} · {date}");
    let branch_meta = branch.clone();
    let date_meta = date.clone();

    let apply = move || {
        spawn(async move {
            match call(StashApply {
                repo: path.get_value(),
                index: idx,
            })
            .await
            {
                Ok(out) if out.in_progress => store.success(
                    t("stashes.applied_conflicts"),
                    Some(format!(
                        "{} archivo(s) en conflicto. Revísalos en Cambios.",
                        out.conflicted_files.len()
                    )),
                ),
                Ok(out) => store.success(t("stashes.applied"), Some(out.message)),
                Err(e) => store.report(&e, &t("stashes.operation_failed")),
            }
            on_changed.run(());
        });
    };

    view! {
        <div class="side-item stash" title=title>
            <span class="side-ico"><Icon name="stash" /></span>
            <span class="stash-main">
                <span class="ellipsis stash-msg">{label.clone()}</span>
                <span class="stash-meta">
                    <span class="mono" title=move || t("stashes.origin")>{branch_meta}</span>
                    " · " {date_meta} " · " <span class="mono">{commit}</span>
                </span>
            </span>
            <span class="actions">
                <button
                    class="btn ghost sm"
                    aria-label=format!("Ver diff del stash {}", label)
                    title=move || t("stashes.diff")
                    on:click=move |_| diff_stash.set(Some(stash.get_value()))
                >
                    <Icon name="eye" />
                </button>
                <button
                    class="btn ghost sm"
                    aria-label=format!("Aplicar el stash {}", label)
                    title=move || t("stashes.apply")
                    on:click=move |_| apply()
                >
                    <Icon name="arrow-down" />
                </button>
                <button
                    class="btn ghost sm"
                    aria-label=format!("Aplicar y borrar el stash {}", label)
                    title=move || t("stashes.pop")
                    on:click=move |_| confirm.set(Some(StashConfirmKind::Pop))
                >
                    <Icon name="pop" />
                </button>
                <button
                    class="btn ghost sm"
                    aria-label=format!("Borrar el stash {}", label)
                    title=move || t("stashes.drop")
                    on:click=move |_| confirm.set(Some(StashConfirmKind::Drop))
                >
                    <Icon name="close" />
                </button>
            </span>
        </div>
        {move || {
            diff_stash
                .get()
                .map(|s| {
                    view! {
                        <StashDiffDialog
                            repo=path.get_value()
                            stash=s
                            on_close=move |()| diff_stash.set(None)
                        />
                    }
                })
        }}
        {move || {
            confirm
                .get()
                .map(|kind| {
                    view! {
                        <StashConfirmWizard
                            repo=path.get_value()
                            index=idx
                            label=label.clone()
                            kind=kind
                            on_close=move |()| confirm.set(None)
                            on_done=on_changed
                        />
                    }
                })
        }}
    }
}

/// Sección «Stashes» con contador, estados vacío/carga/error y creación.
#[component]
pub fn StashesSection(
    repo: String,
    stashes: Async<Vec<StashDto>>,
    #[prop(into)] has_changes: Signal<bool>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let path = StoredValue::new(repo);
    let open = RwSignal::new(true);
    let create_open = RwSignal::new(false);
    let count = move || stashes.data.with(|s| s.as_ref().map_or(0, Vec::len));

    view! {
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
                <span class="icon"><Icon name="stash" /></span>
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
        <Show when=move || open.get() fallback=|| ()>
            {move || {
                if stashes.loading.get() && stashes.data.with(Option::is_none) {
                    view! {
                        <div class="side-empty" role="status">
                            <span class="spinner"></span> " " {move || t("stashes.loading")}
                        </div>
                    }
                        .into_any()
                } else if let Some(e) = stashes.error.get() {
                    view! {
                        <div class="side-error" role="alert">
                            <Icon name="warn" /> " " {e.message}
                        </div>
                    }
                        .into_any()
                } else if count() == 0 {
                    view! {
                        <div class="side-empty">
                            {move || t("stashes.empty")}
                        </div>
                    }
                        .into_any()
                } else {
                    stashes
                        .data
                        .with(|s| {
                            s.as_ref()
                                .map(|list| {
                                    list.iter()
                                        .map(|stash| {
                                            view! {
                                                <StashRow
                                                    repo=path.get_value()
                                                    stash=stash.clone()
                                                    on_changed=on_changed
                                                />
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
        {move || {
            create_open
                .get()
                .then(|| {
                    view! {
                        <StashCreateDialog
                            repo=path.get_value()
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
                    store.success(format!("Tag {tag} creado"), Some(format!("Sobre {t}")));
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => store.report(&e, "No se pudo crear el tag"),
            }
            busy.try_set(false);
        });
    };

    view! {
        <Dialog
            title="Nuevo tag"
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(()) disabled=move || busy.get()>
                        "Cancelar"
                    </button>
                    <button
                        class="btn primary"
                        on:click=move |_| create()
                        disabled=move || busy.get() || name.get().trim().is_empty() || target.get().trim().is_empty()
                    >
                        <Show when=move || busy.get()><span class="spinner"></span></Show>
                        "Crear tag"
                    </button>
                }
                    .into_any()
            })
        >
            <Field label="Nombre" help=|| "Ejemplos: v1.0.0, release/2026-12">
                <input
                    class="input mono"
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                    placeholder="v1.0.0"
                    autofocus
                />
            </Field>
            <Field label="Destino" help=|| "HEAD, una rama local o un commit">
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
            <Field label="Mensaje (opcional)" help=|| "Si escribes un mensaje, el tag será anotado">
                <textarea
                    class="input"
                    rows="3"
                    prop:value=move || message.get()
                    on:input=move |e| message.set(event_target_value(&e))
                    placeholder="Versión 1.0.0"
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
                        format!("Tag {name} borrado"),
                        remote.then(|| "También se eliminó del remoto".to_string()),
                    );
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => store.report(&e, "No se pudo borrar el tag"),
            }
            busy.try_set(false);
        });
    };

    view! {
        <Dialog
            title="Borrar tag"
            on_close=on_close
            footer=Box::new(move || {
                view! {
                    <button class="btn ghost" on:click=move |_| on_close.run(()) disabled=move || busy.get()>
                        "Cancelar"
                    </button>
                    <button class="btn danger solid" on:click=move |_| delete() disabled=move || busy.get()>
                        <Show when=move || busy.get()><span class="spinner"></span></Show>
                        "Borrar tag"
                    </button>
                }
                    .into_any()
            })
        >
            <Callout kind="warn">
                "El tag " <strong class="mono">{display_name}</strong> " se borrará de este repositorio local."
            </Callout>
            <label class="toggle">
                <input
                    type="checkbox"
                    prop:checked=move || remote.get()
                    disabled=move || !has_remote.get()
                    on:change=move |e| remote.set(event_target_checked(&e))
                />
                "Borrar también en el remoto"
            </label>
            <Show when=move || !has_remote.get()>
                <p class="muted">"No hay remoto configurado: solo se puede borrar el tag local."</p>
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
                            "Tags publicados",
                            Some(format!("{} tag(s) enviados al remoto", list.len())),
                        );
                    } else {
                        store.success(
                            "Push de tags con errores",
                            Some(format!("{failed} de {} tag(s) fallaron", list.len())),
                        );
                    }
                    results.set(Some(list));
                }
                Err(e) => store.report(&e, "No se pudieron publicar los tags"),
            }
            busy.try_set(false);
            on_done.run(());
        });
    };

    view! {
        <Dialog
            title="Publicar tags"
            on_close=on_close
            footer=Box::new(move || {
                if started.get() {
                    view! {
                        <button class="btn" on:click=move |_| on_close.run(()) disabled=move || busy.get()>
                            "Cerrar"
                        </button>
                    }
                        .into_any()
                } else {
                    view! {
                        <button class="btn ghost" on:click=move |_| on_close.run(())>"Cancelar"</button>
                        <button class="btn primary" on:click=move |_| run()>"Publicar"</button>
                    }
                        .into_any()
                }
            })
        >
            <p class="muted">
                "Se enviarán " {names.get_value().len()} " tag(s) al remoto con "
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
    repo: String,
    /// Ruta de la pestaña base: la petición de la paleta se publica con esta clave.
    #[prop(into)]
    request_repo: String,
    tags: Async<Vec<TagInfoDto>>,
    #[prop(into)] branches: Signal<Option<Vec<String>>>,
    #[prop(into)] has_remote: Signal<bool>,
    #[prop(into)] on_show: Callback<String>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let path = StoredValue::new(repo);
    let open = RwSignal::new(true);
    let create_open = RwSignal::new(false);
    let delete_tag = RwSignal::new(None::<TagInfoDto>);
    let push_names = RwSignal::new(None::<Vec<String>>);
    let store = Store::get();

    // F-53: «Nuevo tag» desde la paleta abre el mismo diálogo que el botón «+».
    let create_tick = store.create_tag_tick(&request_repo);
    Effect::new(move |_| {
        if create_tick.get() > 0 {
            create_tick.set(0);
            create_open.set(true);
        }
    });

    let count = move || tags.data.with(|s| s.as_ref().map_or(0, Vec::len));
    let all_names = move || {
        tags.data
            .with(|s| {
                s.as_ref()
                    .map(|l| l.iter().map(|t| t.name.clone()).collect())
            })
            .unwrap_or_default()
    };

    view! {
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
                <span class="icon"><Icon name="tag" /></span>
                <span class="grow sec-label">"Tags"</span>
                <span class="sec-count">{count}</span>
            </button>
            <button
                class="btn ghost sm sec-action"
                aria-label="Publicar todos los tags"
                title=move || if !has_remote.get() {
                    "No hay remoto configurado".to_string()
                } else if count() == 0 {
                    "No hay tags que publicar".to_string()
                } else {
                    format!("Publicar los {} tags en el remoto", count())
                }
                disabled=move || !has_remote.get() || count() == 0
                on:click=move |_| push_names.set(Some(all_names()))
            >
                <Icon name="arrow-up" />
            </button>
            <button
                class="btn ghost sm sec-action"
                aria-label="Crear tag"
                title="Crear un tag sobre HEAD, una rama o un commit"
                on:click=move |_| create_open.set(true)
            >
                <Icon name="plus" />
            </button>
        </div>
        <Show when=move || open.get() fallback=|| ()>
            {move || {
                if tags.loading.get() && tags.data.with(Option::is_none) {
                    view! {
                        <div class="side-empty" role="status">
                            <span class="spinner"></span> "Cargando tags…"
                        </div>
                    }
                        .into_any()
                } else if let Some(e) = tags.error.get() {
                    view! {
                        <div class="side-error" role="alert">
                            <Icon name="warn" /> " " {e.message}
                        </div>
                    }
                        .into_any()
                } else if count() == 0 {
                    view! {
                        <div class="side-empty">
                            "No hay tags. Crea uno con el botón +."
                        </div>
                    }
                        .into_any()
                } else {
                    tags.data
                        .with(|s| {
                            s.as_ref()
                                .map(|list| {
                                    list.iter()
                                        .map(|tag| {
                                            let t = tag.clone();
                                            let name = t.name.clone();
                                            let delete = t.clone();
                                            let push_name = t.name.clone();
                                            let published = t.published;
                                            let show = name.clone();
                                            view! {
                                                <div
                                                    class="side-item tag"
                                                    title="Doble clic para ver solo este tag en el historial"
                                                    on:dblclick=move |_| on_show.run(show.clone())
                                                >
                                                    <span class="side-ico"><Icon name="tag" /></span>
                                                    <span class="grow ellipsis">{name.clone()}</span>
                                                    {(t.annotated)
                                                        .then(|| view! {
                                                            <span class="tag-badge" title="Tag anotado con mensaje">"anotado"</span>
                                                        })}
                                                    <span class="muted side-date">{short_date(&t.date)}</span>
                                                    <span title=if t.published { "Publicado en el remoto" } else { "Solo local" }>
                                                        {t.published.then(|| view! { <Icon name="cloud" /> })}
                                                    </span>
                                                    <span class="actions">
                                                        <Show when=move || has_remote.get() && !published>
                                                            <button
                                                                class="btn ghost sm"
                                                                aria-label=format!("Publicar el tag {}", push_name)
                                                                title="Publicar en el remoto"
                                                                on:click={
                                                                    let name = push_name.clone();
                                                                    move |_| push_names.set(Some(vec![name.clone()]))
                                                                }
                                                            >
                                                                <Icon name="arrow-up" />
                                                            </button>
                                                        </Show>
                                                        <button
                                                            class="btn ghost sm"
                                                            aria-label=format!("Borrar el tag {}", delete.name)
                                                            title="Borrar tag"
                                                            on:click=move |_| delete_tag.set(Some(delete.clone()))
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
        {move || {
            create_open
                .get()
                .then(|| {
                    view! {
                        <TagCreateDialog
                            repo=path.get_value()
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
                            repo=path.get_value()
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
                            repo=path.get_value()
                            names=names
                            on_close=move |()| push_names.set(None)
                            on_done=on_changed
                        />
                    }
                })
        }}
    }
}
