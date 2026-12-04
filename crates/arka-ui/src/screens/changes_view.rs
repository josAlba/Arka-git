use arka_contract::{
    ApplyProfile, Commit, CurrentIdentity, CurrentIdentityDto, Discard, FileChangeDto, FileState,
    GenerateCommitMessage, IdentityProfileDto, IdentityScope, ListProfiles, SigningFormat, Stage,
    StatusDto, Unstage, VcDiff,
};
use leptos::prelude::*;

use crate::components::diff_view::DiffView;
use crate::components::ui::{Avatar, CommandPreview, Dialog, Empty, StatusIcon, Toggle};
use crate::format::{IdentityWarning, identity_warning};
use crate::icons::Icon;
use crate::ipc::{Cancel, call, stream};
use crate::store::{Active, Store};
use crate::util::spawn;

/// Archivo seleccionado: (ruta, preparado).
type Sel = Option<(String, bool)>;

pub fn file_state_str(s: FileState) -> &'static str {
    match s {
        FileState::Unmodified => "unmodified",
        FileState::Modified => "modified",
        FileState::Added => "added",
        FileState::Deleted => "deleted",
        FileState::Renamed => "renamed",
        FileState::Copied => "copied",
        FileState::Typechange => "typechange",
        FileState::Untracked => "untracked",
        FileState::Ignored => "ignored",
        FileState::Conflicted => "conflicted",
    }
}

#[component]
fn FileList(
    title: &'static str,
    #[prop(into)] files: Signal<Vec<FileChangeDto>>,
    staged: bool,
    sel: RwSignal<Sel>,
    #[prop(into)] on_action: Callback<Vec<String>>,
    action_label: &'static str,
    #[prop(optional, into)] on_discard: Option<Callback<Vec<String>>>,
) -> impl IntoView {
    let all = move || files.with(|f| f.iter().map(|f| f.path.clone()).collect::<Vec<_>>());
    view! {
        <div class="list-header">
            <span>{title} " " <span class="badge">{move || files.with(Vec::len)}</span></span>
            <Show when=move || !files.with(Vec::is_empty)>
                <span class="row" style="gap: 4px">
                    {on_discard
                        .map(|d| {
                            view! {
                                <button class="btn ghost sm" title="Descartar todos" on:click=move |_| d.run(all())>
                                    <span class="icon">
                                        <Icon name="swap" />
                                    </span>
                                </button>
                            }
                        })}
                    <button class="btn sm" on:click=move |_| on_action.run(all())>
                        {action_label}
                        " todo"
                    </button>
                </span>
            </Show>
        </div>
        <div class="list">
            <Show when=move || files.with(Vec::is_empty)>
                <div class="muted" style="padding: 10px; font-size: 12px">
                    {if staged { "Nada preparado. Pulsa + en un archivo." } else { "No hay cambios sin preparar." }}
                </div>
            </Show>
            <For
                each=move || files.get()
                key=|f| (f.path.clone(), file_state_str(f.index), file_state_str(f.worktree))
                children=move |f| {
                    let st = file_state_str(if staged { f.index } else { f.worktree });
                    let (p1, p2, p3, p4) = (f.path.clone(), f.path.clone(), f.path.clone(), f.path.clone());
                    view! {
                        <div
                            class=move || {
                                let selected = sel.with(|s| s.as_ref().is_some_and(|(p, s)| *p == p1 && *s == staged));
                                if selected { "file-row selected" } else { "file-row " }
                            }
                            on:click=move |_| sel.set(Some((p2.clone(), staged)))
                        >
                            <StatusIcon status=st />
                            <span class="grow ellipsis mono" style="font-size: 12px" title=f.path.clone()>
                                {f.path.clone()}
                            </span>
                            {on_discard
                                .map(|d| {
                                    view! {
                                        <button
                                            class="btn ghost sm"
                                            title="Descartar cambios"
                                            on:click=move |e| {
                                                e.stop_propagation();
                                                d.run(vec![p3.clone()]);
                                            }
                                        >
                                            <span class="icon">
                                                <Icon name="swap" />
                                            </span>
                                        </button>
                                    }
                                })}
                            <button
                                class="btn ghost sm"
                                title=action_label
                                on:click=move |e| {
                                    e.stop_propagation();
                                    on_action.run(vec![p4.clone()]);
                                }
                            >
                                {if staged { "−" } else { "+" }}
                            </button>
                        </div>
                    }
                }
            />
        </div>
    }
}

#[component]
fn IdentityChip(repo: String) -> impl IntoView {
    let store = Store::get();
    let current = RwSignal::new(None::<CurrentIdentityDto>);
    let profiles = RwSignal::new(Vec::<IdentityProfileDto>::new());
    let tick = store.identity_tick(&repo);
    let repo = StoredValue::new(repo);
    let load = move || {
        spawn(async move {
            if let Ok(c) = call(CurrentIdentity {
                repo: repo.get_value(),
            })
            .await
            {
                current.try_set(Some(c));
            }
            if let Ok(p) = call(ListProfiles).await {
                profiles.try_set(p.profiles);
            }
        });
    };
    // Se recarga al montar y cuando F-20.3 auto-aplica una regla (sin bucles de refresco).
    Effect::new(move |_| {
        let _ = tick.get();
        load();
    });
    let apply = move |profile_id: String| {
        if profile_id == "__manage" {
            store.set_active(Active::Settings);
            return;
        }
        if profile_id.is_empty() {
            return;
        }
        spawn(async move {
            let repo = repo.get_value();
            match call(ApplyProfile {
                repo: repo.clone(),
                profile_id,
            })
            .await
            {
                Ok(()) => {
                    store.success("Perfil aplicado a este repositorio", None);
                    store.touch_identity(&repo);
                    load();
                }
                Err(e) => store.report(&e, "Algo ha fallado"),
            }
        });
    };
    let suggested = move || {
        let sid = current.with(|c| c.as_ref().and_then(|c| c.suggested_profile_id.clone()))?;
        profiles.with(|p| p.iter().find(|p| p.id == sid).cloned())
    };
    let current_profile = move || {
        let id = current.with(|c| c.as_ref().and_then(|c| c.profile_id.clone()))?;
        profiles.with(|p| p.iter().find(|p| p.id == id).cloned())
    };
    view! {
        <div class="col" style="gap: 6px">
            <div class="identity-chip identity-card">
                {move || match current.get() {
                    Some(CurrentIdentityDto { email: Some(email), user_name, scope, .. }) => {
                        let name = user_name.unwrap_or_default();
                        let profile = current_profile();
                        let signing = profile.as_ref().and_then(|p| {
                            p.signing_key.as_ref().map(|_| p.signing_format)
                        });
                        let (state_class, state_label) = match scope {
                            IdentityScope::Local => ("local", "Este repo"),
                            IdentityScope::Global => ("global", "Global"),
                            IdentityScope::None => ("none", "Sin identidad"),
                        };
                        view! {
                            <Avatar
                                name=name.clone()
                                email=email.clone()
                                size=30
                                color=profile.as_ref().map(|p| p.color)
                            />
                            <div class="identity-chip-main">
                                <div class="identity-chip-line">
                                    <strong>{name}</strong>
                                    <span class=format!("identity-state {state_class}")>{state_label}</span>
                                    {signing
                                        .map(|f| {
                                            let format = if f == Some(SigningFormat::Gpg) { "GPG" } else { "SSH" };
                                            view! {
                                                <span class="signature-chip" title="Firma los commits con esta clave">
                                                    <Icon name="key" /> {format}
                                                </span>
                                            }
                                        })}
                                </div>
                                <span class="muted ellipsis" title=email.clone()>{email.clone()}</span>
                            </div>
                        }
                            .into_any()
                    }
                    _ => {
                        view! {
                            <span class="identity-avatar-empty"><Icon name="user" /></span>
                            <div class="identity-chip-main">
                                <div class="identity-chip-line">
                                    <strong>"Sin identidad configurada"</strong>
                                </div>
                                <span class="muted">
                                    "Elige un perfil para firmar los commits de este repositorio."
                                </span>
                            </div>
                        }
                            .into_any()
                    }
                }}
                <select
                    class="select identity-select"
                    on:change=move |e| apply(event_target_value(&e))
                    aria-label="Perfil de identidad"
                    title="Cambiar el perfil de este repositorio"
                >
                    <option
                        value=""
                        disabled
                        prop:selected=move || current.with(|c| c.as_ref().and_then(|c| c.profile_id.as_ref()).is_none())
                    >
                        "Elegir perfil…"
                    </option>
                    {move || {
                        let cur = current.with(|c| c.as_ref().and_then(|c| c.profile_id.clone()));
                        profiles
                            .get()
                            .into_iter()
                            .map(|p| {
                                let selected = cur.as_deref() == Some(p.id.as_str());
                                view! {
                                    <option value=p.id.clone() prop:selected=selected>
                                        {format!("{} — {}", p.label, p.email)}
                                    </option>
                                }
                            })
                            .collect_view()
                    }}
                    <option value="__manage">"Gestionar perfiles…"</option>
                </select>
            </div>
            {move || {
                let c = current.get()?;
                let suggested = suggested();
                let warning = identity_warning(
                    c.scope != IdentityScope::None && c.email.is_some(),
                    c.profile_id.as_deref(),
                    suggested.as_ref().map(|p| p.id.as_str()),
                );
                match warning {
                    IdentityWarning::None => None,
                    IdentityWarning::Missing => {
                        let action = match suggested {
                            Some(s) => {
                                let id = s.id.clone();
                                let label = s.label.clone();
                                view! {
                                    <button
                                        class="btn sm"
                                        on:click=move |_| apply(id.clone())
                                        aria-label=format!("Aplicar el perfil {label}")
                                    >
                                        "Usar «" {label.clone()} "»"
                                    </button>
                                }
                                    .into_any()
                            }
                            None => {
                                view! {
                                    <button
                                        class="btn sm"
                                        on:click=move |_| store.set_active(Active::Settings)
                                    >
                                        "Configurar perfil"
                                    </button>
                                }
                                    .into_any()
                            }
                        };
                        Some(view! {
                            <div class="callout warn identity-warning" role="status">
                                <span class="identity-warning-icon"><Icon name="warn" /></span>
                                <div class="grow">
                                    <strong>"Aún no hay identidad configurada"</strong>
                                    <div class="muted">
                                        "Git usará la identidad global si existe. Aplica un perfil para no commitear con el email equivocado."
                                    </div>
                                </div>
                                {action}
                            </div>
                        }
                            .into_any())
                    }
                    IdentityWarning::Suggested => {
                        let s = suggested?;
                        let email = c.email.clone().unwrap_or_default();
                        let id = s.id.clone();
                        let label = s.label.clone();
                        Some(view! {
                            <div class="callout warn identity-warning" role="status">
                                <span class="identity-warning-icon"><Icon name="warn" /></span>
                                <div class="grow">
                                    <strong>{format!("Vas a commitear como {email}")}</strong>
                                    <div class="muted">
                                        {format!("La regla sugiere «{label}» para este repositorio.")}
                                    </div>
                                </div>
                                <button
                                    class="btn sm"
                                    on:click=move |_| apply(id.clone())
                                    aria-label=format!("Aplicar el perfil {label}")
                                >
                                    "Usar «" {label.clone()} "»"
                                </button>
                            </div>
                        }
                            .into_any())
                    }
                }
            }}
        </div>
    }
}

/// F-04 Cambios, staging y commit + F-12.2 IA genera título y descripción + F-20.4 selector de perfil.
#[component]
pub fn ChangesView(
    repo: String,
    #[prop(into)] status: Signal<Option<StatusDto>>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo.clone());
    let sel = RwSignal::new(None::<(String, bool)>);
    let diff = RwSignal::new(None::<String>);
    let summary = RwSignal::new(String::new());
    let body = RwSignal::new(String::new());
    let amend = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let ai_running = RwSignal::new(false);
    let ai_raw = RwSignal::new(String::new());
    let discard = RwSignal::new(None::<Vec<String>>);
    let cancel_ai = StoredValue::new(None::<Cancel>);
    let diff_seq = StoredValue::new(0u64);

    Effect::new(move |_| {
        status.track();
        let Some((p, staged)) = sel.get() else {
            diff.set(None);
            return;
        };
        diff.set(None);
        let id = diff_seq.with_value(|n| n + 1);
        diff_seq.set_value(id);
        spawn(async move {
            let r = call(VcDiff {
                repo: path.get_value(),
                path: p,
                staged,
            })
            .await;
            if diff_seq.try_with_value(|n| *n) == Some(id) {
                diff.try_set(Some(r.unwrap_or_default()));
            }
        });
    });

    let act = move |staged: bool, paths: Vec<String>| {
        let repo = path.get_value();
        spawn(async move {
            let r = if staged {
                call(Stage { repo, paths }).await
            } else {
                call(Unstage { repo, paths }).await
            };
            match r {
                Ok(()) => on_changed.run(()),
                Err(e) => store.report(&e, "Algo ha fallado"),
            }
        });
    };

    let generate = move || {
        ai_running.set(true);
        ai_raw.set(String::new());
        let (fut, c) = stream(
            GenerateCommitMessage {
                repo: path.get_value(),
            },
            move |chunk| {
                ai_raw.try_update(|r| r.push_str(&chunk));
            },
        );
        cancel_ai.set_value(Some(c));
        spawn(async move {
            let r = fut.await;
            ai_running.try_set(false);
            ai_raw.try_set(String::new());
            match r {
                Ok(s) => {
                    summary.try_set(s.summary);
                    body.try_set(s.body);
                }
                Err(e) if e.code == "ai.not-configured" => store.set_ai_wizard(true),
                Err(e) if e.code == "ai.cancelled" => {}
                Err(e) => store.report(&e, "La IA no pudo generar el mensaje"),
            }
        });
    };

    let staged_len = move || status.with(|s| s.as_ref().map_or(0, |s| s.staged.len()));
    let conflicts = move || status.with(|s| s.as_ref().map_or(0, |s| s.conflicted.len()));
    let can_commit = move || {
        (staged_len() > 0 || amend.get())
            && !summary.with(|s| s.trim().is_empty())
            && conflicts() == 0
    };

    let commit = move || {
        busy.set(true);
        let msg = Commit {
            repo: path.get_value(),
            summary: summary.get_untracked(),
            body: body.get_untracked(),
            amend: amend.get_untracked(),
        };
        let was_amend = msg.amend;
        let s = msg.summary.clone();
        spawn(async move {
            match call(msg).await {
                Ok(r) => {
                    let short: String = r.hash.chars().take(7).collect();
                    store.success(
                        if was_amend {
                            "Commit corregido"
                        } else {
                            "Commit creado"
                        },
                        Some(format!("{short} · {s}")),
                    );
                    summary.try_set(String::new());
                    body.try_set(String::new());
                    amend.try_set(false);
                    sel.try_set(None);
                    on_changed.run(());
                }
                Err(e) => store.report(&e, "No se pudo hacer commit"),
            }
            busy.try_set(false);
        });
    };

    let confirm_discard = move || {
        let paths = discard.get_untracked().unwrap_or_default();
        spawn(async move {
            match call(Discard {
                repo: path.get_value(),
                paths,
            })
            .await
            {
                Ok(()) => {
                    store.success("Cambios descartados", None);
                    discard.try_set(None);
                    sel.try_set(None);
                    on_changed.run(());
                }
                Err(e) => store.report(&e, "No se pudieron descartar"),
            }
        });
    };

    let list_of = move |f: fn(&StatusDto) -> &Vec<FileChangeDto>| {
        Signal::derive(move || status.with(|s| s.as_ref().map(f).cloned().unwrap_or_default()))
    };
    let conflicted = list_of(|s| &s.conflicted);
    let unstaged = list_of(|s| &s.unstaged);
    let staged = list_of(|s| &s.staged);
    let has_status = move || status.with(Option::is_some);

    view! {
        <Show when=has_status fallback=|| view! { <Empty title="Cargando cambios…" /> }>
            <div class="changes">
                <div class="lists">
                    <Show when=move || { conflicts() > 0 }>
                        <FileList
                            title="En conflicto"
                            files=conflicted
                            staged=false
                            sel=sel
                            on_action=move |p| act(true, p)
                            action_label="Marcar resuelto"
                        />
                    </Show>
                    <FileList
                        title="Sin preparar"
                        files=unstaged
                        staged=false
                        sel=sel
                        on_action=move |p| act(true, p)
                        action_label="Preparar"
                        on_discard=move |p| discard.set(Some(p))
                    />
                    <FileList
                        title="Preparados (staged)"
                        files=staged
                        staged=true
                        sel=sel
                        on_action=move |p| act(false, p)
                        action_label="Quitar"
                    />
                    <div class="commit-box">
                        <IdentityChip repo=path.get_value() />
                        <div class="row">
                            <input
                                class="input"
                                placeholder=move || if ai_running.get() { "La IA está escribiendo…" } else { "Resumen (obligatorio)" }
                                prop:value=move || summary.get()
                                on:input=move |e| summary.set(event_target_value(&e))
                                aria-label="Resumen del commit"
                                on:keydown=move |e| {
                                    if e.key() == "Enter" && (e.meta_key() || e.ctrl_key()) && can_commit() {
                                        commit();
                                    }
                                }
                            />
                            <span
                                class=move || if summary.with(|s| s.chars().count() > 72) { "counter over" } else { "counter " }
                                title="Recomendado: 72 caracteres como máximo"
                            >
                                {move || format!("{}/72", summary.with(|s| s.chars().count()))}
                            </span>
                        </div>
                        <textarea
                            class="textarea"
                            placeholder="Descripción (opcional): qué cambia y por qué"
                            prop:value=move || if ai_running.get() { ai_raw.get() } else { body.get() }
                            on:input=move |e| body.set(event_target_value(&e))
                            rows="4"
                            aria-label="Descripción del commit"
                            prop:readOnly=move || ai_running.get()
                        ></textarea>
                        <div class="row" style="flex-wrap: wrap">
                            {move || {
                                if ai_running.get() {
                                    view! {
                                        <button
                                            class="btn"
                                            on:click=move |_| {
                                                if let Some(c) = cancel_ai.get_value() {
                                                    c.cancel();
                                                }
                                            }
                                        >
                                            <span class="spinner"></span>
                                            " Detener"
                                        </button>
                                    }
                                        .into_any()
                                } else {
                                    let none = staged_len() == 0;
                                    view! {
                                        <button
                                            class="btn ai"
                                            on:click=move |_| generate()
                                            disabled=none
                                            title=if none {
                                                "Prepara algún archivo primero"
                                            } else {
                                                "Generar título y descripción a partir de los cambios preparados"
                                            }
                                        >
                                            <span class="icon">
                                                <Icon name="sparkle" />
                                            </span>
                                            " Generar con IA"
                                        </button>
                                    }
                                        .into_any()
                                }
                            }}
                            <span title="Corregir el último commit (git commit --amend)">
                                <Toggle checked=amend on_change=move |v| amend.set(v) label="Corregir último" />
                            </span>
                            <div class="grow"></div>
                            <button
                                class="btn primary"
                                disabled=move || !can_commit() || busy.get()
                                on:click=move |_| commit()
                                title="Ctrl/Cmd + Enter"
                            >
                                <Show when=move || busy.get()>
                                    <span class="spinner"></span>
                                </Show>
                                {move || {
                                    let n = staged_len();
                                    if n > 0 { format!(" Commit ({n})") } else { " Commit".to_string() }
                                }}
                            </button>
                        </div>
                        {move || {
                            (!can_commit() && !busy.get())
                                .then(|| {
                                    let hint = if conflicts() > 0 {
                                        "Resuelve los conflictos primero"
                                    } else if staged_len() == 0 && !amend.get() {
                                        "Prepara al menos un archivo"
                                    } else if summary.with(|s| s.trim().is_empty()) {
                                        "Escribe un resumen"
                                    } else {
                                        ""
                                    };
                                    view! {
                                        <span class="muted" style="font-size: 12px">
                                            {hint}
                                        </span>
                                    }
                                })
                        }}
                    </div>
                </div>
                <div style="display: flex; flex-direction: column; min-width: 0">
                    {move || {
                        sel.get()
                            .map(|(p, staged)| {
                                view! {
                                    <div class="list-header">
                                        <span class="mono ellipsis">{p}</span>
                                        <span class="muted">{if staged { "preparado" } else { "sin preparar" }}</span>
                                    </div>
                                }
                            })
                    }}
                    <DiffView
                        diff=Signal::derive(move || if sel.with(Option::is_some) { diff.get() } else { None })
                        loading=Signal::derive(move || sel.with(Option::is_some) && diff.with(Option::is_none))
                    />
                </div>
                {move || {
                    discard
                        .get()
                        .map(|paths| {
                            let n = paths.len();
                            let shown = paths.iter().take(12).map(|p| view! { <li>{p.clone()}</li> }).collect_view();
                            let more = (n > 12).then(|| view! { <li>{format!("… y {} más", n - 12)}</li> });
                            view! {
                                <Dialog
                                    title="¿Descartar cambios?"
                                    on_close=move |()| discard.set(None)
                                    footer=Box::new(move || {
                                        view! {
                                            <button class="btn ghost" on:click=move |_| discard.set(None)>
                                                "Cancelar"
                                            </button>
                                            <button class="btn danger solid" on:click=move |_| confirm_discard()>
                                                {format!("Descartar {n} {}", if n == 1 { "archivo" } else { "archivos" })}
                                            </button>
                                        }
                                            .into_any()
                                    })
                                >
                                    <div class="callout danger">
                                        " Los cambios sin commit de estos archivos se perderán y no se pueden recuperar."
                                    </div>
                                    <ul class="summary-list mono" style="font-size: 12px">
                                        {shown}
                                        {more}
                                    </ul>
                                    <CommandPreview>"git checkout -- <archivos>\ngit clean -f -- <archivos nuevos>"</CommandPreview>
                                </Dialog>
                            }
                        })
                }}
            </div>
        </Show>
    }
}
