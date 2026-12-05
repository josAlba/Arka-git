use std::collections::{HashMap, HashSet};
use std::time::Duration;

use arka_contract::{
    AiSettings, AiSettingsDto, ApplyDiffSelection, ApplyProfile, Commit, ConflictConfidenceDto,
    ConflictFileDto, ConflictFileSuggestionDto, ConflictSuggestionDto, CurrentIdentity,
    CurrentIdentityDto, DiffApplyModeDto, DiffLineKindDto, Discard, FileChangeDto, FileDiffDto,
    FileState, GenerateCommitMessage, HunkSelectionDto, IdentityProfileDto, IdentityScope,
    ListProfiles, ResolveAllConflicts, SigningFormat, Stage, StatusDto, Unstage, VcConflictFile,
    VcFileDiff,
};
use leptos::html::Input;
use leptos::prelude::*;

use crate::components::conflict_editor::ConflictEditor;
use crate::components::diff_selection::{SelectableDiff, line_class, line_prefix};
use crate::components::file_history::{BlamePanel, FileHistoryPanel};
use crate::components::ui::{Avatar, Callout, CommandPreview, Dialog, Empty, StatusIcon, Toggle};
use crate::format::{IdentityWarning, identity_warning};
use crate::icons::Icon;
use crate::ipc::{Cancel, call, stream};
use crate::store::{Active, RepoView, Store};
use crate::util::spawn;

/// Archivo seleccionado: (ruta, preparado).
type Sel = Option<(String, bool)>;

/// Vista del panel derecho para el archivo seleccionado (F-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FilePanel {
    Diff,
    History,
    Blame,
}

/// Descarte de líneas pendiente de confirmación (F-04.3).
#[derive(Clone)]
struct PendingDiscard {
    fingerprint: String,
    selections: Vec<HunkSelectionDto>,
    preview: Vec<(DiffLineKindDto, String)>,
}

fn selected_hunks(file: &FileDiffDto, selection: &HashSet<(u32, u32)>) -> Vec<HunkSelectionDto> {
    file.hunks
        .iter()
        .filter_map(|hunk| {
            let lines: Vec<u32> = hunk
                .lines
                .iter()
                .filter(|line| {
                    line.kind != DiffLineKindDto::Context
                        && selection.contains(&(hunk.index, line.index))
                })
                .map(|line| line.index)
                .collect();
            (!lines.is_empty()).then_some(HunkSelectionDto {
                hunk: hunk.index,
                lines,
            })
        })
        .collect()
}

fn selected_preview(
    file: &FileDiffDto,
    selection: &HashSet<(u32, u32)>,
) -> Vec<(DiffLineKindDto, String)> {
    file.hunks
        .iter()
        .flat_map(|hunk| {
            hunk.lines
                .iter()
                .filter(|line| {
                    line.kind != DiffLineKindDto::Context
                        && selection.contains(&(hunk.index, line.index))
                })
                .map(|line| (line.kind, line.text.clone()))
        })
        .collect()
}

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

fn confidence_text(c: ConflictConfidenceDto) -> &'static str {
    match c {
        ConflictConfidenceDto::High => "Confianza alta",
        ConflictConfidenceDto::Medium => "Confianza media",
        ConflictConfidenceDto::Low => "Confianza baja",
    }
}

fn confidence_css(c: ConflictConfidenceDto) -> &'static str {
    match c {
        ConflictConfidenceDto::High => "confidence high",
        ConflictConfidenceDto::Medium => "confidence medium",
        ConflictConfidenceDto::Low => "confidence low",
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
    let active_profile_id = RwSignal::new(None::<String>);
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
                active_profile_id.try_set(p.active_profile_id);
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
                        let is_active = profile
                            .as_ref()
                            .is_some_and(|p| {
                                active_profile_id.with(|a| a.as_deref() == Some(p.id.as_str()))
                            });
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
                                    {is_active
                                        .then(|| {
                                            view! {
                                                <span class="identity-state global" title="Perfil activo para git global">
                                                    "Activo (global)"
                                                </span>
                                            }
                                        })}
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
                                let is_active = active_profile_id
                                    .with(|a| a.as_deref() == Some(p.id.as_str()));
                                let suffix = if is_active { " · global" } else { "" };
                                view! {
                                    <option value=p.id.clone() prop:selected=selected>
                                        {format!("{} — {}{}", p.label, p.email, suffix)}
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
    /// Ruta de la pestaña base: la petición de foco de la paleta se publica con esta clave.
    #[prop(into)]
    request_repo: String,
    #[prop(into)] status: Signal<Option<StatusDto>>,
    #[prop(into)] on_changed: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo.clone());
    let sel = RwSignal::new(None::<(String, bool)>);
    // #94: la fila WIP del Historial puede pedir abrir un archivo concreto aquí.
    let changes_focus = store.changes_focus(&repo);
    Effect::new(move |_| {
        if let Some((file, staged)) = changes_focus.get() {
            changes_focus.set(None);
            sel.set(Some((file, staged)));
        }
    });
    let file_panel = RwSignal::new(FilePanel::Diff);
    let file_diff = RwSignal::new(None::<FileDiffDto>);
    let diff_error = RwSignal::new(None::<String>);
    let selection = RwSignal::new(HashSet::<(u32, u32)>::new());
    let diff_busy = RwSignal::new(false);
    let pending_discard = RwSignal::new(None::<PendingDiscard>);
    let summary = RwSignal::new(String::new());
    let body = RwSignal::new(String::new());
    let summary_ref = NodeRef::<Input>::new();
    let amend = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let ai_running = RwSignal::new(false);
    let ai_raw = RwSignal::new(String::new());
    let discard = RwSignal::new(None::<Vec<String>>);
    let cancel_ai = StoredValue::new(None::<Cancel>);
    let diff_seq = StoredValue::new(0u64);
    let reload_diff = RwSignal::new(0u32);
    // F-07: archivo en conflicto, propuestas de IA y «resolver todo».
    let conflict_file = RwSignal::new(None::<ConflictFileDto>);
    let conflict_error = RwSignal::new(None::<String>);
    let reload_conflict = RwSignal::new(0u32);
    let ai_settings = RwSignal::new(None::<AiSettingsDto>);
    let pending_ai = RwSignal::new(HashMap::<String, ConflictSuggestionDto>::new());
    let resolve_all_running = RwSignal::new(false);
    let resolve_all_results = RwSignal::new(None::<Vec<ConflictFileSuggestionDto>>);

    let is_conflicted = move |path: &str| {
        status.with(|s| {
            s.as_ref()
                .is_some_and(|s| s.conflicted.iter().any(|f| f.path == path))
        })
    };

    // F-12.9: una respuesta del asistente puede proponer el mensaje de commit.
    let commit_draft = store.commit_draft(&path.get_value());
    Effect::new(move |_| {
        if let Some(draft) = commit_draft.get() {
            summary.set(draft.summary);
            body.set(draft.body);
            commit_draft.set(None);
        }
    });

    // F-53: «Crear commit» desde la paleta enfoca el resumen sin inventar un mensaje.
    let commit_tick = store.commit_focus_tick(&request_repo);
    Effect::new(move |_| {
        if commit_tick.get() > 0 {
            commit_tick.set(0);
            set_timeout(
                move || {
                    if let Some(input) = summary_ref.get_untracked() {
                        let _ = input.focus();
                    }
                },
                Duration::from_millis(0),
            );
        }
    });

    // F-11: al cambiar de archivo se vuelve al diff; el historial/blame no se queda «pegado».
    Effect::new(move |_| {
        sel.track();
        file_panel.set(FilePanel::Diff);
    });

    Effect::new(move |_| {
        status.track();
        reload_diff.track();
        let Some((p, staged)) = sel.get() else {
            file_diff.set(None);
            diff_error.set(None);
            selection.set(HashSet::new());
            return;
        };
        if is_conflicted(&p) {
            file_diff.set(None);
            diff_error.set(None);
            selection.set(HashSet::new());
            return;
        }
        file_diff.set(None);
        diff_error.set(None);
        selection.set(HashSet::new());
        let id = diff_seq.with_value(|n| n + 1);
        diff_seq.set_value(id);
        spawn(async move {
            let r = call(VcFileDiff {
                repo: path.get_value(),
                path: p,
                staged,
            })
            .await;
            if diff_seq.try_with_value(|n| *n) == Some(id) {
                match r {
                    Ok(d) => {
                        file_diff.try_set(Some(d));
                    }
                    Err(e) => {
                        diff_error.try_set(Some(e.message));
                    }
                }
            }
        });
    });

    // F-07: al seleccionar un archivo en conflicto se carga su editor de bloques.
    Effect::new(move |_| {
        status.track();
        reload_conflict.track();
        let Some((p, _)) = sel.get() else {
            conflict_file.set(None);
            conflict_error.set(None);
            return;
        };
        if !is_conflicted(&p) {
            conflict_file.set(None);
            conflict_error.set(None);
            return;
        }
        conflict_file.set(None);
        conflict_error.set(None);
        let repo = path.get_value();
        spawn(async move {
            match call(VcConflictFile { repo, path: p }).await {
                Ok(file) => {
                    conflict_file.try_set(Some(file));
                }
                Err(e) => {
                    conflict_error.try_set(Some(e.message));
                }
            }
        });
    });

    // F-07.3: saber si hay proveedor de IA sin exponer claves.
    spawn(async move {
        if let Ok(settings) = call(AiSettings).await {
            ai_settings.try_set(Some(settings));
        }
    });
    let ai_available = move || {
        ai_settings.with(|s| {
            s.as_ref()
                .is_some_and(|s| s.providers.iter().any(|p| p.configured))
        })
    };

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

    let resolve_all = move || {
        resolve_all_running.set(true);
        let repo = path.get_value();
        spawn(async move {
            match call(ResolveAllConflicts { repo }).await {
                Ok(results) => {
                    resolve_all_results.try_set(Some(results));
                }
                Err(e) if e.code == "ai.not-configured" => store.set_ai_wizard(true),
                Err(e) => store.report(&e, "La IA no pudo resolver los conflictos"),
            }
            resolve_all_running.try_set(false);
        });
    };

    let selected_count = move || selection.with(HashSet::len);
    let is_staged = move || sel.with(|s| s.as_ref().is_some_and(|(_, staged)| *staged));
    let select_all = move || {
        if let Some(file) = file_diff.get_untracked() {
            let mut set = HashSet::new();
            for hunk in &file.hunks {
                for line in &hunk.lines {
                    if line.kind != DiffLineKindDto::Context {
                        set.insert((hunk.index, line.index));
                    }
                }
            }
            selection.set(set);
        }
    };
    let clear_selection = move || selection.set(HashSet::new());

    let apply_selection = move |mode: DiffApplyModeDto| {
        let Some(file) = file_diff.get_untracked() else {
            return;
        };
        let hunks = selected_hunks(&file, &selection.get_untracked());
        if hunks.is_empty() {
            return;
        }
        let Some((file_path, _)) = sel.get_untracked() else {
            return;
        };
        let repo = path.get_value();
        let fingerprint = file.fingerprint.clone();
        diff_busy.set(true);
        spawn(async move {
            let (title, detail) = match mode {
                DiffApplyModeDto::Stage => ("Cambios preparados", "Líneas añadidas al índice"),
                DiffApplyModeDto::Unstage => (
                    "Cambios quitados de staged",
                    "El árbol de trabajo no se ha modificado",
                ),
                DiffApplyModeDto::Discard => (
                    "Cambios descartados",
                    "Se han revertido las líneas seleccionadas",
                ),
            };
            match call(ApplyDiffSelection {
                repo,
                path: file_path,
                fingerprint,
                mode,
                hunks,
            })
            .await
            {
                Ok(()) => {
                    store.success(title, Some(detail.to_string()));
                    selection.try_set(HashSet::new());
                    on_changed.run(());
                }
                Err(e) => store.report(&e, "No se pudo aplicar la selección"),
            }
            diff_busy.try_set(false);
        });
    };

    let request_discard = move || {
        let Some(file) = file_diff.get_untracked() else {
            return;
        };
        let selected = selection.get_untracked();
        let selections = selected_hunks(&file, &selected);
        if selections.is_empty() {
            return;
        }
        pending_discard.set(Some(PendingDiscard {
            fingerprint: file.fingerprint.clone(),
            selections,
            preview: selected_preview(&file, &selected),
        }));
    };

    let confirm_discard_lines = move || {
        let Some(pending) = pending_discard.get_untracked() else {
            return;
        };
        let Some((file_path, _)) = sel.get_untracked() else {
            return;
        };
        let repo = path.get_value();
        diff_busy.set(true);
        spawn(async move {
            match call(ApplyDiffSelection {
                repo,
                path: file_path,
                fingerprint: pending.fingerprint,
                mode: DiffApplyModeDto::Discard,
                hunks: pending.selections,
            })
            .await
            {
                Ok(()) => {
                    store.success(
                        "Cambios descartados",
                        Some("Se han revertido las líneas seleccionadas".into()),
                    );
                    pending_discard.try_set(None);
                    selection.try_set(HashSet::new());
                    on_changed.run(());
                }
                Err(e) => store.report(&e, "No se pudieron descartar los cambios"),
            }
            diff_busy.try_set(false);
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

    let confirm_discard_paths = move || {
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
    let conflict_selected = move || sel.with(|s| s.as_ref().is_some_and(|(p, _)| is_conflicted(p)));
    let selected_path =
        move || sel.with(|s| s.as_ref().map(|(p, _)| p.clone()).unwrap_or_default());
    let open_conflict = move |p: Vec<String>| {
        if let Some(path) = p.first() {
            sel.set(Some((path.clone(), false)));
        }
    };
    // F-11: abre el commit existente del grafo con su detalle ya montado.
    let open_commit = Callback::new(move |hash: String| {
        let repo = path.get_value();
        store.select_commit(&repo, Some(hash));
        store.set_view(&repo, RepoView::Graph);
    });
    let close_file_panel = Callback::new(move |()| file_panel.set(FilePanel::Diff));

    view! {
        <Show when=has_status fallback=|| view! { <Empty title="Cargando cambios…" /> }>
            <div class="changes">
                <div class="lists">
                    {move || {
                        (conflicts() > 0 && ai_available())
                            .then(|| {
                                view! {
                                    <div class="conflict-ai-bar">
                                        <div class="grow">
                                            <strong>{format!("{} archivo(s) en conflicto", conflicts())}</strong>
                                            <div class="muted">
                                                "Puedes resolverlos a mano o pedir propuestas a la IA."
                                            </div>
                                        </div>
                                        <button
                                            class="btn ai sm"
                                            on:click=move |_| resolve_all()
                                            disabled=move || resolve_all_running.get()
                                            aria-label="Resolver todos los conflictos con IA"
                                            title="Propone una resolución por archivo; nada se aplica ni se marca como resuelto"
                                        >
                                            <Show when=move || resolve_all_running.get()>
                                                <span class="spinner"></span>
                                            </Show>
                                            <span class="icon"><Icon name="sparkle" /></span>
                                            " Resolver todo con IA"
                                        </button>
                                    </div>
                                }
                            })
                    }}
                    <Show when=move || { conflicts() > 0 }>
                        <FileList
                            title="En conflicto"
                            files=conflicted
                            staged=false
                            sel=sel
                            on_action=open_conflict
                            action_label="Abrir"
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
                                node_ref=summary_ref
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
                            on:keydown=move |e| {
                                if e.key() == "Enter" && (e.meta_key() || e.ctrl_key()) && can_commit() {
                                    e.prevent_default();
                                    commit();
                                }
                            }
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
                <div class="diff-pane">
                    {move || {
                        sel.get()
                            .map(|(p, staged)| {
                                view! {
                                    <div class="list-header">
                                        <span class="mono ellipsis">{p}</span>
                                        <span class="row" style="gap: 4px">
                                            <button
                                                class=move || if file_panel.get() == FilePanel::History {
                                                    "btn primary sm"
                                                } else {
                                                    "btn ghost sm"
                                                }
                                                aria-label="Ver el historial de este archivo"
                                                aria-pressed=move || file_panel.get() == FilePanel::History
                                                title="Commits que tocaron este archivo (git log --follow)"
                                                on:click=move |_| file_panel.set(FilePanel::History)
                                            >
                                                "Historial"
                                            </button>
                                            <button
                                                class=move || if file_panel.get() == FilePanel::Blame {
                                                    "btn primary sm"
                                                } else {
                                                    "btn ghost sm"
                                                }
                                                aria-label="Ver el blame de este archivo"
                                                aria-pressed=move || file_panel.get() == FilePanel::Blame
                                                title="Autor y fecha de cada línea (git blame)"
                                                on:click=move |_| file_panel.set(FilePanel::Blame)
                                            >
                                                "Blame"
                                            </button>
                                        </span>
                                        <span class="muted">
                                            {move || {
                                                file_diff
                                                    .with(|d| {
                                                        d.as_ref()
                                                            .map(|d| {
                                                                format!(
                                                                    "+{} −{} · {}",
                                                                    d.added,
                                                                    d.removed,
                                                                    if staged { "preparado" } else { "sin preparar" },
                                                                )
                                                            })
                                                            .unwrap_or_else(|| {
                                                                if staged { "preparado".into() } else { "sin preparar".into() }
                                                            })
                                                    })
                                            }}
                                        </span>
                                    </div>
                                }
                            })
                    }}
                    {move || {
                        (file_panel.get() == FilePanel::Diff && !conflict_selected())
                            .then(|| {
                                view! {
                                    <div class="diff-actions" role="toolbar" aria-label="Acciones del diff">
                        <span class="muted selection-count" aria-live="polite">
                            {move || {
                                let n = selected_count();
                                if n == 0 {
                                    "Ninguna línea seleccionada".to_string()
                                } else {
                                    format!("{n} {}", if n == 1 { "línea seleccionada" } else { "líneas seleccionadas" })
                                }
                            }}
                        </span>
                        <button
                            class="btn ghost sm"
                            on:click=move |_| select_all()
                            disabled=move || file_diff.with(Option::is_none)
                            aria-label="Seleccionar todas las líneas cambiadas"
                            title="Seleccionar todas las líneas cambiadas"
                        >
                            "Seleccionar todo"
                        </button>
                        <button
                            class="btn ghost sm"
                            on:click=move |_| clear_selection()
                            disabled=move || selected_count() == 0
                            aria-label="Limpiar la selección"
                            title="Limpiar la selección"
                        >
                            "Limpiar"
                        </button>
                        <div class="grow"></div>
                        {move || {
                            if is_staged() {
                                view! {
                                    <button
                                        class="btn sm"
                                        disabled=move || selected_count() == 0 || diff_busy.get()
                                        on:click=move |_| apply_selection(DiffApplyModeDto::Unstage)
                                        aria-label="Quitar de staged las líneas seleccionadas"
                                        title="Quitar de staged las líneas seleccionadas"
                                    >
                                        <Show when=move || diff_busy.get()>
                                            <span class="spinner"></span>
                                        </Show>
                                        <span class="icon"><Icon name="arrow-down" /></span>
                                        " Quitar selección"
                                    </button>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <button
                                        class="btn danger sm"
                                        disabled=move || selected_count() == 0 || diff_busy.get()
                                        on:click=move |_| request_discard()
                                        aria-label="Descartar las líneas seleccionadas del árbol de trabajo"
                                        title="Descartar las líneas seleccionadas del árbol de trabajo"
                                    >
                                        <span class="icon"><Icon name="swap" /></span>
                                        " Descartar selección"
                                    </button>
                                    <button
                                        class="btn primary sm"
                                        disabled=move || selected_count() == 0 || diff_busy.get()
                                        on:click=move |_| apply_selection(DiffApplyModeDto::Stage)
                                        aria-label="Preparar las líneas seleccionadas"
                                        title="Preparar las líneas seleccionadas"
                                    >
                                        <Show when=move || diff_busy.get()>
                                            <span class="spinner"></span>
                                        </Show>
                                        <span class="icon"><Icon name="check" /></span>
                                        " Preparar selección"
                                    </button>
                                }
                                    .into_any()
                            }
                        }}
                    </div>
                                }
                            })
                    }}
                    {move || {
                        if file_panel.get() == FilePanel::History {
                            return view! {
                                <FileHistoryPanel
                                    repo=path.get_value()
                                    file=Signal::derive(selected_path)
                                    on_close=close_file_panel
                                    on_open_commit=open_commit
                                />
                            }
                                .into_any();
                        }
                        if file_panel.get() == FilePanel::Blame {
                            return view! {
                                <BlamePanel
                                    repo=path.get_value()
                                    file=Signal::derive(selected_path)
                                    on_close=close_file_panel
                                    on_open_commit=open_commit
                                />
                            }
                                .into_any();
                        }
                        if conflict_selected() {
                            if let Some(error) = conflict_error.get() {
                                return view! {
                                    <div class="callout danger diff-error" role="alert">
                                        <div class="grow">
                                            <strong>"No se pudo cargar el conflicto"</strong>
                                            <div class="muted">{error}</div>
                                        </div>
                                        <button
                                            class="btn sm"
                                            on:click=move |_| reload_conflict.update(|n| *n += 1)
                                        >
                                            "Recargar"
                                        </button>
                                    </div>
                                }
                                    .into_any();
                            }
                            if conflict_file.with(Option::is_none) {
                                return view! { <Empty title="Cargando conflicto…" /> }.into_any();
                            }
                            return view! {
                                <ConflictEditor
                                    repo=path.get_value()
                                    file=Signal::derive(move || conflict_file.get())
                                    ai_available=Signal::derive(ai_available)
                                    pending_ai=Signal::derive(move || {
                                        let p = selected_path();
                                        pending_ai.with(|m| m.get(&p).cloned())
                                    })
                                    on_clear_pending=move |()| {
                                        let p = selected_path();
                                        pending_ai.update(|m| {
                                            m.remove(&p);
                                        });
                                    }
                                    on_changed=move |()| {
                                        on_changed.run(());
                                        reload_conflict.update(|n| *n += 1);
                                    }
                                />
                            }
                                .into_any();
                        }
                        if let Some(error) = diff_error.get() {
                            view! {
                                <div class="callout danger diff-error" role="alert">
                                    <div class="grow">
                                        <strong>"No se pudo cargar el diff"</strong>
                                        <div class="muted">{error}</div>
                                    </div>
                                    <button
                                        class="btn sm"
                                        on:click=move |_| reload_diff.update(|n| *n += 1)
                                        aria-label="Volver a cargar el diff"
                                    >
                                        "Recargar"
                                    </button>
                                </div>
                            }
                                .into_any()
                        } else if sel.with(Option::is_some) && file_diff.with(Option::is_none) {
                            view! { <Empty title="Cargando diff…" /> }.into_any()
                        } else {
                            view! {
                                <SelectableDiff
                                    diff=Signal::derive(move || file_diff.get())
                                    selection=selection
                                />
                            }
                                .into_any()
                        }
                    }}
                </div>
                {move || {
                    resolve_all_results
                        .get()
                        .map(|results| {
                            let total = results.len();
                            let pending = results
                                .iter()
                                .filter(|r| r.suggestion.is_some())
                                .count();
                            let rows = results
                                .iter()
                                .map(|r| {
                                    let path = r.path.clone();
                                    let suggestion = r.suggestion.clone();
                                    let error = r.error.clone();
                                    let confidence = r.confidence;
                                    view! {
                                        <li class="conflict-review-row">
                                            <span class="mono grow ellipsis" title=path.clone()>{path.clone()}</span>
                                            {match error {
                                                Some(error) => view! {
                                                    <span class="muted" style="color: var(--danger)">{error}</span>
                                                }
                                                    .into_any(),
                                                None => {
                                                    let c = confidence.unwrap_or(ConflictConfidenceDto::Low);
                                                    view! {
                                                        <span class=confidence_css(c)>{confidence_text(c)}</span>
                                                    }
                                                        .into_any()
                                                }
                                            }}
                                            {suggestion
                                                .map(|suggestion| {
                                                    let path_for_select = path.clone();
                                                    view! {
                                                        <button
                                                            class="btn sm"
                                                            on:click=move |_| {
                                                                pending_ai.update(|m| {
                                                                    m.insert(path_for_select.clone(), suggestion.clone());
                                                                });
                                                                sel.set(Some((path_for_select.clone(), false)));
                                                                resolve_all_results.set(None);
                                                            }
                                                        >
                                                            "Revisar propuesta"
                                                        </button>
                                                    }
                                                })}
                                        </li>
                                    }
                                })
                                .collect_view();
                            view! {
                                <Dialog
                                    title="Resolver todo con IA"
                                    on_close=move |()| resolve_all_results.set(None)
                                    footer=Box::new(move || {
                                        view! {
                                            <button class="btn ghost" on:click=move |_| resolve_all_results.set(None)>
                                                "Cerrar"
                                            </button>
                                        }
                                            .into_any()
                                    })
                                >
                                    <Callout kind="info">
                                        {format!(
                                            "{pending} de {total} archivo(s) tienen propuesta pendiente. Nada se aplica ni se marca como resuelto hasta que revises cada archivo.",
                                        )}
                                    </Callout>
                                    <ul class="summary-list conflict-review-list">
                                        {rows}
                                    </ul>
                                </Dialog>
                            }
                        })
                }}
                {move || {
                    pending_discard
                        .get()
                        .map(|pending| {
                            let n = pending.preview.len();
                            let rows = pending
                                .preview
                                .iter()
                                .map(|(kind, text)| {
                                    view! {
                                        <div class=format!("ln {}", line_class(*kind))>
                                            <span>{format!("{}{}", line_prefix(*kind), text)}</span>
                                        </div>
                                    }
                                })
                                .collect_view();
                            view! {
                                <Dialog
                                    title="¿Descartar las líneas seleccionadas?"
                                    on_close=move |()| pending_discard.set(None)
                                    footer=Box::new(move || {
                                        view! {
                                            <button class="btn ghost" on:click=move |_| pending_discard.set(None)>
                                                "Cancelar"
                                            </button>
                                            <button class="btn danger solid" on:click=move |_| confirm_discard_lines()>
                                                {format!("Descartar {n} {}", if n == 1 { "línea" } else { "líneas" })}
                                            </button>
                                        }
                                            .into_any()
                                    })
                                >
                                    <div class="callout danger">
                                        "Estas líneas del árbol de trabajo se perderán y no se pueden recuperar. Lo que ya está preparado no se toca."
                                    </div>
                                    <div
                                        class="diff discard-preview"
                                        role="region"
                                        aria-label="Previsualización del diff que se perderá"
                                    >
                                        {rows}
                                    </div>
                                    <CommandPreview>"git apply --reverse <parche parcial>"</CommandPreview>
                                </Dialog>
                            }
                        })
                }}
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
                                            <button class="btn danger solid" on:click=move |_| confirm_discard_paths()>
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
