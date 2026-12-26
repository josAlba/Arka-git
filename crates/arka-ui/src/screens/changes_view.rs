use std::collections::{HashMap, HashSet};

use arka_contract::{
    AiSettings, AiSettingsDto, ApplyDiffSelection, ApplyProfile, ConflictConfidenceDto,
    ConflictFileDto, ConflictFileSuggestionDto, ConflictSuggestionDto, CurrentIdentity,
    CurrentIdentityDto, DiffApplyModeDto, DiffLineKindDto, Discard, FileChangeDto, FileDiffDto,
    FileState, HunkSelectionDto, IdentityProfileDto, IdentityScope, IgnoreKindDto, IgnoreTargetDto,
    ListProfiles, ResolveAllConflicts, SigningFormat, Stage, StatusDto, SubmoduleChangeDto,
    Unstage, VcConflictFile, VcFileDiff, VcLfsStatus,
};
use leptos::prelude::*;

use super::submodules::change_label;
use super::wizards::ignore::{IgnoreChoice, IgnoreWizard};
use super::wizards::rules_editor::RulesEditor;
use crate::a11y;
use crate::binary_diff::working_sides;
use crate::commit_review::{ReviewKey, ReviewTab, pending_selection};
use crate::components::blob_viewer::BlobSides;
use crate::components::commit_form::CommitForm;
use crate::components::commit_review_modal::{ReviewButton, ReviewHead, use_review_keys};
use crate::components::conflict_editor::ConflictEditor;
use crate::components::diff_selection::{SelectableDiff, line_class, line_prefix};
use crate::components::external_tool::ExternalToolButton;
use crate::components::file_history::BlamePanel;
use crate::components::model_switcher::ModelSwitcher;
use crate::components::ui::{Avatar, Callout, CommandPreview, Dialog, Empty, StatusIcon};
use crate::entity_status::{IdentityChip, identity_chip};
use crate::file_list::{FILE_PAGE, next_row, shown_files};
use crate::format::{IdentityWarning, identity_warning};
use crate::format::{file_extension, has_folder};
use crate::i18n::{t, tf, tp};
use crate::icons::Icon;
use crate::ipc::call;
use crate::load_gate::LoadGate;
use crate::shown_file::ShownFile;
use crate::store::{Active, FileHistoryTarget, RepoView, Store};
use crate::util::{spawn, use_async};

/// Archivo seleccionado: (ruta, preparado).
type Sel = Option<(String, bool)>;

/// Vista del panel derecho para el archivo seleccionado (F-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FilePanel {
    Diff,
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

fn confidence_text(c: ConflictConfidenceDto) -> String {
    match c {
        ConflictConfidenceDto::High => t("conflict.confidence_high"),
        ConflictConfidenceDto::Medium => t("conflict.confidence_medium"),
        ConflictConfidenceDto::Low => t("conflict.confidence_low"),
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
    #[prop(into)] title: Signal<String>,
    #[prop(into)] files: Signal<Vec<FileChangeDto>>,
    staged: bool,
    sel: RwSignal<Sel>,
    #[prop(into)] on_action: Callback<Vec<String>>,
    #[prop(into)] action_label: Signal<String>,
    /// Clave i18n de la acción sobre un solo archivo (con `{file}`).
    row_action: &'static str,
    #[prop(optional, into)] on_discard: Option<Callback<Vec<String>>>,
    /// F-26.1: entradas que son submódulos, para mostrarlas como tales.
    #[prop(into)]
    submodules: Signal<Vec<SubmoduleChangeDto>>,
    /// F-27: menú contextual (ruta, x, y) para ignorar el archivo.
    #[prop(optional, into)]
    on_context: Option<Callback<(String, f64, f64)>>,
    /// F-26.7: la insignia de un submódulo enlaza a la pestaña Submódulos.
    #[prop(optional, into)]
    on_submodule: Option<Callback<String>>,
    /// F-26.12 (#206): rutas gestionadas por Git LFS (insignia «LFS»).
    #[prop(optional, into)]
    lfs_paths: Signal<HashSet<String>>,
) -> impl IntoView {
    let all = move || files.with(|f| f.iter().map(|f| f.path.clone()).collect::<Vec<_>>());
    // Con miles de archivos solo se pinta un tramo; las acciones «todo» siguen afectando a todos.
    let limit = RwSignal::new(FILE_PAGE);
    let shown = Memo::new(move |_| {
        files.with(|f| {
            let selected = sel.with(|s| {
                s.as_ref()
                    .filter(|(_, side)| *side == staged)
                    .and_then(|(path, _)| f.iter().position(|f| f.path == *path))
            });
            shown_files(f.len(), limit.get(), selected)
        })
    });
    let list_ref = NodeRef::<leptos::html::Div>::new();
    // NFR-5: las flechas, Inicio y Fin pasan de un archivo a otro (y lo eligen, como un clic).
    let on_row_key = move |e: web_sys::KeyboardEvent| {
        use wasm_bindgen::JsCast;
        let Some(list) = list_ref.get_untracked() else {
            return;
        };
        let Ok(nodes) = list.query_selector_all(".file-open") else {
            return;
        };
        let rows: Vec<web_sys::HtmlElement> = (0..nodes.length())
            .filter_map(|i| nodes.item(i)?.dyn_into().ok())
            .collect();
        let focused = crate::a11y::active_element();
        let Some(current) = rows.iter().position(|row| Some(row) == focused.as_ref()) else {
            return;
        };
        if let Some(target) = next_row(&e.key(), current, rows.len()) {
            e.prevent_default();
            let _ = rows[target].focus();
            rows[target].click();
        }
    };
    view! {
        <div class="list-header">
            <span>{move || title.get()} " " <span class="badge">{move || files.with(Vec::len)}</span></span>
            <Show when=move || !files.with(Vec::is_empty)>
                <span class="row" style="gap: 4px">
                    {on_discard
                        .map(|d| {
                            view! {
                                <button
                                    class="btn ghost sm"
                                    title=move || t("changes.discard_all")
                                    aria-label=move || t("changes.discard_all")
                                    on:click=move |_| d.run(all())
                                >
                                    <span class="icon">
                                        <Icon name="trash" />
                                    </span>
                                </button>
                            }
                        })}
                    <button class="btn sm" on:click=move |_| on_action.run(all())>
                        {move || action_label.get()}
                    </button>
                </span>
            </Show>
        </div>
        <div class="list file-list" node_ref=list_ref>
            <Show when=move || files.with(Vec::is_empty)>
                <div class="muted text-sm" style="padding: 10px">
                    {if staged { t("changes.nothing_staged") } else { t("changes.no_unstaged") }}
                </div>
            </Show>
            <For
                each=move || {
                    let (count, _) = shown.get();
                    files.with(|f| f.iter().take(count).cloned().collect::<Vec<_>>())
                }
                key=|f| (f.path.clone(), file_state_str(f.index), file_state_str(f.worktree))
                children=move |f| {
                    let st = file_state_str(if staged { f.index } else { f.worktree });
                    let (p1, p2, p3, p4) = (f.path.clone(), f.path.clone(), f.path.clone(), f.path.clone());
                    let (p5, p6) = (f.path.clone(), f.path.clone());
                    let submodule = submodules
                        .with_untracked(|s| s.iter().find(|c| c.path == f.path).cloned());
                    let is_submodule = submodule.is_some();
                    let lfs_path = f.path.clone();
                    let p_current = f.path.clone();
                    let (p_action, p_discard) = (f.path.clone(), f.path.clone());
                    let action = move || tf(row_action, &[("file", p_action.clone())]);
                    let action_title = action.clone();
                    view! {
                        <div
                            class=move || {
                                let selected = sel.with(|s| s.as_ref().is_some_and(|(p, s)| *p == p1 && *s == staged));
                                match (selected, is_submodule) {
                                    (true, true) => "file-row selected submodule",
                                    (true, false) => "file-row selected",
                                    (false, true) => "file-row submodule",
                                    (false, false) => "file-row ",
                                }
                            }
                            on:click=move |_| sel.set(Some((p2.clone(), staged)))
                            on:contextmenu=move |e: web_sys::MouseEvent| {
                                if let Some(menu) = on_context {
                                    e.prevent_default();
                                    menu.run((p5.clone(), f64::from(e.client_x()), f64::from(e.client_y())));
                                }
                            }
                        >
                            <StatusIcon status=st />
                            // Botón de verdad: se alcanza con Tab y se elige con Intro o Espacio (el clic
                            // sube hasta la fila).
                            <button
                                type="button"
                                class="file-open grow ellipsis mono text-sm"
                                title=f.path.clone()
                                aria-current=move || {
                                    sel.with(|s| s.as_ref().is_some_and(|(p, s)| *p == p_current && *s == staged))
                                        .then_some("true")
                                }
                                on:keydown=on_row_key
                            >
                                {f.path.clone()}
                            </button>
                            {move || lfs_paths.with(|l| l.contains(&lfs_path)).then(|| view! {
                                <span class="badge lfs-badge" title=move || t("lfs.badge_hint")>{move || t("lfs.badge")}</span>
                            })}
                            {submodule
                                .map(|c| {
                                    let link = c.path.clone();
                                    match on_submodule {
                                        Some(open) => view! {
                                            <button
                                                class="badge submodule-badge submodule-link"
                                                type="button"
                                                title=change_label(&c)
                                                aria-label=move || t("submodules.view_link")
                                                on:click=move |e: web_sys::MouseEvent| {
                                                    e.stop_propagation();
                                                    open.run(link.clone());
                                                }
                                            >
                                                <Icon name="package" />
                                                {move || format!(" {}", t("submodules.badge"))}
                                            </button>
                                        }
                                        .into_any(),
                                        None => view! {
                                            <span class="badge submodule-badge" title=change_label(&c)>
                                                <Icon name="package" />
                                                {move || format!(" {}", t("submodules.badge"))}
                                            </span>
                                        }
                                        .into_any(),
                                    }
                                })}
                            {on_context
                                .map(|menu| {
                                    view! {
                                        <button
                                            class="btn ghost sm ignore-menu-btn"
                                            title=move || t("ignore.menu")
                                            aria-label=move || t("ignore.menu")
                                            aria-haspopup="menu"
                                            on:click=move |e: web_sys::MouseEvent| {
                                                e.stop_propagation();
                                                menu.run((p6.clone(), f64::from(e.client_x()), f64::from(e.client_y())));
                                            }
                                        >
                                            <span class="icon">
                                                <Icon name="eye-off" />
                                            </span>
                                        </button>
                                    }
                                })}
                            {on_discard
                                .map(|d| {
                                    view! {
                                        <button
                                            class="btn ghost sm"
                                            title=move || t("changes.discard_file")
                                            aria-label=move || {
                                                tf("changes.discard_file_aria", &[("file", p_discard.clone())])
                                            }
                                            on:click=move |e| {
                                                e.stop_propagation();
                                                d.run(vec![p3.clone()]);
                                            }
                                        >
                                            <span class="icon">
                                                <Icon name="trash" />
                                            </span>
                                        </button>
                                    }
                                })}
                            <button
                                class="btn ghost sm"
                                title=action_title
                                aria-label=action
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
            {move || {
                let (_, hidden) = shown.get();
                (hidden > 0)
                    .then(|| {
                        view! {
                            <button
                                type="button"
                                class="btn ghost sm file-list-more"
                                on:click=move |_| limit.update(|n| *n += FILE_PAGE)
                            >
                                {tf("changes.show_more", &[("n", hidden.to_string())])}
                            </button>
                        }
                    })
            }}
        </div>
    }
}

#[component]
pub(crate) fn IdentityChip(repo: String) -> impl IntoView {
    let store = Store::get();
    let current = RwSignal::new(None::<CurrentIdentityDto>);
    let profiles = RwSignal::new(Vec::<IdentityProfileDto>::new());
    let active_profile_id = RwSignal::new(None::<String>);
    let tick = store.identity_tick(&repo);
    let repo = StoredValue::new(repo);
    let load = move || {
        let Some(repo) = repo.try_get_value() else {
            return;
        };
        spawn(async move {
            if let Ok(c) = call(CurrentIdentity { repo }).await {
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
                    store.success(t("changes.profile_applied_repo"), None);
                    store.touch_identity(&repo);
                    load();
                }
                Err(e) => store.report(&e, &t("common.error")),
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
                        let chip = identity_chip(scope, is_active);
                        let (state_label, state_title) = match chip {
                            IdentityChip::Local => (t("changes.identity_local"), None),
                            IdentityChip::Global => (t("changes.identity_global"), None),
                            IdentityChip::ActiveGlobal => (
                                t("settings.profile_active_global"),
                                Some(t("settings.profile_active_global_hint")),
                            ),
                            IdentityChip::None => (t("changes.identity_none"), None),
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
                                    <span class=format!("identity-state {}", chip.class()) title=state_title>
                                        {state_label}
                                    </span>
                                    {signing
                                        .map(|f| {
                                            let format = if f == Some(SigningFormat::Gpg) { "GPG" } else { "SSH" };
                                            view! {
                                                <span class="signature-chip" title=move || t("settings.profile_sign_hint")>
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
                                    <strong>{move || t("changes.identity_no_title")}</strong>
                                </div>
                                <span class="muted">
                                    {move || t("changes.identity_no_hint")}
                                </span>
                            </div>
                        }
                            .into_any()
                    }
                }}
                <select
                    class="select identity-select"
                    on:change=move |e| apply(event_target_value(&e))
                    aria-label=move || t("changes.identity_profile_aria")
                    title=move || t("changes.identity_profile_hint")
                >
                    <option
                        value=""
                        disabled
                        prop:selected=move || current.with(|c| c.as_ref().and_then(|c| c.profile_id.as_ref()).is_none())
                    >
                        {move || t("changes.identity_choose")}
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
                    <option value="__manage">{move || t("changes.identity_manage")}</option>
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
                                let label_aria = s.label.clone();
                                let label_use = s.label.clone();
                                view! {
                                    <button
                                        class="btn sm"
                                        on:click=move |_| apply(id.clone())
                                        aria-label=move || tf("changes.identity_apply_aria", &[("name", label_aria.clone())])
                                    >
                                        {move || tf("changes.identity_use", &[("name", label_use.clone())])}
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
                                        {move || t("changes.identity_configure")}
                                    </button>
                                }
                                    .into_any()
                            }
                        };
                        Some(view! {
                            <div class="callout warn identity-warning" role="status">
                                <span class="identity-warning-icon"><Icon name="warn" /></span>
                                <div class="grow">
                                    <strong>{move || t("changes.identity_no_warning")}</strong>
                                    <div class="muted">
                                        {move || t("changes.identity_no_warning_hint")}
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
                        let label_use = label.clone();
                        Some(view! {
                            <div class="callout warn identity-warning" role="status">
                                <span class="identity-warning-icon"><Icon name="warn" /></span>
                                <div class="grow">
                                    <strong>{tf("changes.identity_will_commit", &[("email", email.clone())])}</strong>
                                    <div class="muted">
                                        {tf("changes.identity_rule_suggests", &[("name", label.clone())])}
                                    </div>
                                </div>
                                <button
                                    class="btn sm"
                                    on:click=move |_| apply(id.clone())
                                    aria-label=move || tf("changes.identity_apply_aria", &[("name", label.clone())])
                                >
                                    {move || tf("changes.identity_use", &[("name", label_use.clone())])}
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
    /// Dentro del modal de revisión: lo cierra al saltar a otra vista.
    #[prop(optional, into)]
    on_leave: Option<Callback<()>>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo.clone());
    let sel = RwSignal::new(None::<(String, bool)>);
    // F-04: revisión a pantalla completa. Se amplía este mismo DOM: no se pierde el mensaje a
    // medio escribir ni la selección de líneas.
    let expanded = RwSignal::new(false);
    let leave = move || {
        expanded.set(false);
        if let Some(on_leave) = on_leave {
            on_leave.run(());
        }
    };
    let review_ref = NodeRef::<leptos::html::Div>::new();
    let review_title = a11y::unique_id("changes-review-title");
    use_review_keys(
        review_ref,
        expanded.into(),
        Signal::derive(|| ReviewTab::Pending),
        Callback::new(move |key| {
            if key == ReviewKey::Close {
                expanded.set(false);
            }
        }),
    );
    // En la revisión siempre hay un archivo abierto mientras quede alguno pendiente.
    Effect::new(move |_| {
        if on_leave.is_none() && !expanded.get() {
            return;
        }
        let current = sel.get();
        let next = status.with(|s| match s {
            Some(s) => pending_selection(s, current.as_ref()),
            None => current.clone(),
        });
        if next != current {
            sel.set(next);
        }
    });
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
    let discard = RwSignal::new(None::<Vec<String>>);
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

    // F-11: al cambiar de archivo se vuelve al diff; el blame no se queda «pegado».
    Effect::new(move |_| {
        sel.track();
        file_panel.set(FilePanel::Diff);
    });

    // A8 (#412): un refresco del estado no vacía la selección de hunks del archivo abierto; solo
    // si se elige otro archivo o, al recargarlo, su huella cambió.
    let diff_shown = StoredValue::new(None::<ShownFile>);
    let clear_diff = move || {
        file_diff.set(None);
        diff_error.set(None);
        selection.set(HashSet::new());
        diff_shown.set_value(None);
    };
    Effect::new(move |_| {
        status.track();
        reload_diff.track();
        let Some((p, staged)) = sel.get() else {
            clear_diff();
            return;
        };
        if is_conflicted(&p) {
            clear_diff();
            return;
        }
        if !ShownFile::is_target(diff_shown.get_value().as_ref(), &p, staged) {
            clear_diff();
        }
        let id = diff_seq.with_value(|n| n + 1);
        diff_seq.set_value(id);
        spawn(async move {
            let r = call(VcFileDiff {
                repo: path.get_value(),
                path: p.clone(),
                staged,
            })
            .await;
            if diff_seq.try_with_value(|n| *n) != Some(id) {
                return;
            }
            let Some(shown) = diff_shown.try_get_value() else {
                return;
            };
            match r {
                Ok(d) => {
                    let reloaded = ShownFile::new(p, staged, d.fingerprint.clone());
                    if ShownFile::keeps_state(shown.as_ref(), &reloaded) {
                        return;
                    }
                    selection.try_set(HashSet::new());
                    diff_error.try_set(None);
                    diff_shown.set_value(Some(reloaded));
                    file_diff.try_set(Some(d));
                }
                Err(e) => {
                    file_diff.try_set(None);
                    selection.try_set(HashSet::new());
                    diff_shown.set_value(None);
                    diff_error.try_set(Some(e.message));
                }
            }
        });
    });

    // F-07: al seleccionar un archivo en conflicto se carga su editor de bloques.
    // A8 (#412): las resoluciones sin guardar se conservan mientras el archivo y su huella no
    // cambien (el `ConflictFileDto` no se vuelve a escribir y el editor no se recrea).
    let conflict_gate = StoredValue::new(LoadGate::<String>::default());
    let clear_conflict = move || {
        conflict_gate.update_value(LoadGate::cancel);
        conflict_file.set(None);
        conflict_error.set(None);
    };
    Effect::new(move |_| {
        status.track();
        reload_conflict.track();
        let Some((p, _)) = sel.get() else {
            clear_conflict();
            return;
        };
        if !is_conflicted(&p) {
            clear_conflict();
            return;
        }
        let shown = conflict_file.with_untracked(|f| {
            f.as_ref()
                .map(|f| ShownFile::new(f.path.clone(), false, f.fingerprint.clone()))
        });
        if !ShownFile::is_target(shown.as_ref(), &p, false) {
            clear_conflict();
        }
        let Some(ticket) = conflict_gate.try_update_value(|g| g.begin(p.clone())) else {
            return;
        };
        let repo = path.get_value();
        spawn(async move {
            let result = call(VcConflictFile {
                repo,
                path: p.clone(),
            })
            .await;
            // Se eligió otro archivo mientras tanto: su editor no puede mostrar este.
            if conflict_gate.try_with_value(|g| g.accepts(ticket.id)) != Some(true) {
                return;
            }
            match result {
                Ok(file) => {
                    let reloaded = ShownFile::new(p, false, file.fingerprint.clone());
                    let Some(current) = conflict_file.try_with_untracked(|f| {
                        f.as_ref()
                            .map(|f| ShownFile::new(f.path.clone(), false, f.fingerprint.clone()))
                    }) else {
                        return;
                    };
                    if ShownFile::keeps_state(current.as_ref(), &reloaded) {
                        return;
                    }
                    conflict_error.try_set(None);
                    conflict_file.try_set(Some(file));
                }
                Err(e) => {
                    conflict_file.try_set(None);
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
                Ok(()) => {
                    on_changed.try_run(());
                }
                Err(e) => store.report(&e, &t("common.error")),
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
                Err(e) => store.report(&e, &t("changes.resolve_ai_failed")),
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
                DiffApplyModeDto::Stage => {
                    (t("changes.stash_applied"), t("changes.stash_applied_hint"))
                }
                DiffApplyModeDto::Unstage => {
                    (t("changes.unstaged_done"), t("changes.worktree_unchanged"))
                }
                DiffApplyModeDto::Discard => {
                    (t("changes.discard_done"), t("changes.reverted_selection"))
                }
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
                    store.success(title, Some(detail));
                    selection.try_set(HashSet::new());
                    on_changed.try_run(());
                }
                Err(e) => store.report(&e, &t("changes.apply_selection_failed")),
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
                        t("changes.discard_done"),
                        Some(t("changes.reverted_selection")),
                    );
                    pending_discard.try_set(None);
                    selection.try_set(HashSet::new());
                    on_changed.try_run(());
                }
                Err(e) => store.report(&e, &t("changes.discard_failed")),
            }
            diff_busy.try_set(false);
        });
    };

    let conflicts = move || status.with(|s| s.as_ref().map_or(0, |s| s.conflicted.len()));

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
                    store.success(t("changes.discard_done"), None);
                    discard.try_set(None);
                    sel.try_set(None);
                    on_changed.try_run(());
                }
                Err(e) => store.report(&e, &t("changes.discard_failed")),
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
    // F-27: menú «Ignorar…» y su wizard.
    let ignore_menu = RwSignal::new(None::<(String, f64, f64)>);
    let ignore_wizard = RwSignal::new(None::<(String, IgnoreChoice)>);
    // F-27.3: editor de .gitignore / .gitattributes.
    let rules_editor = RwSignal::new(false);
    let pick_ignore = move |path: String, kind: IgnoreKindDto, target: IgnoreTargetDto| {
        ignore_menu.set(None);
        ignore_wizard.set(Some((path, IgnoreChoice { kind, target })));
    };
    // F-26.7: el cambio de puntero de un submódulo enlaza a su pestaña.
    let base_tab = StoredValue::new(request_repo.clone());
    let open_submodules = Callback::new(move |_path: String| {
        store.set_view(&base_tab.get_value(), RepoView::Submodules);
    });
    let submodules = Signal::derive(move || {
        status.with(|s| s.as_ref().map(|s| s.submodules.clone()).unwrap_or_default())
    });
    // F-26.12 (#206): rutas de Git LFS para la insignia (una consulta al abrir Cambios).
    let lfs = use_async(move || {
        call(VcLfsStatus {
            repo: path.get_value(),
        })
    });
    let lfs_paths = Signal::derive(move || {
        lfs.data.with(|l| {
            l.as_ref()
                .map(|l| {
                    l.files
                        .iter()
                        .map(|f| f.path.clone())
                        .collect::<HashSet<_>>()
                })
                .unwrap_or_default()
        })
    });
    // F-07.2: `Memo`, no cierres. El editor de conflictos guarda dentro las resoluciones sin
    // guardar; si el panel dependiera del estado entero, cada refresco lo recrearía vacío.
    let conflict_selected =
        Memo::new(move |_| sel.with(|s| s.as_ref().is_some_and(|(p, _)| is_conflicted(p))));
    let conflict_loaded = Memo::new(move |_| conflict_file.with(Option::is_some));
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
        leave();
        store.select_commit(&repo, Some(hash));
        store.set_view(&base_tab.get_value(), RepoView::Graph);
    });
    // F-11 (#372): el historial del archivo se abre en el área central.
    let open_history = Callback::new(move |()| {
        let Some((file, _)) = sel.get_untracked() else {
            return;
        };
        leave();
        store.open_file_history(
            &base_tab.get_value(),
            FileHistoryTarget {
                repo: path.get_value(),
                path: file,
            },
        );
    });
    let close_file_panel = Callback::new(move |()| file_panel.set(FilePanel::Diff));

    view! {
        <Show when=has_status fallback=|| view! { <Empty title=move || t("changes.loading") /> }>
            <div class=move || if expanded.get() { "commit-review-overlay" } else { "changes-inline" }>
            <div
                class=move || if expanded.get() { "commit-review-modal" } else { "changes-inline" }
                role=move || expanded.get().then_some("dialog")
                aria-modal=move || expanded.get().then_some("true")
                aria-labelledby={
                    let id = review_title.clone();
                    move || expanded.get().then(|| id.clone())
                }
                tabindex="-1"
                node_ref=review_ref
            >
            {
                let id = review_title.clone();
                move || {
                    expanded.get().then(|| view! {
                        <ReviewHead
                            title=Signal::derive(|| t("commit_review.title_pending"))
                            id=id.clone()
                            on_close=move |()| expanded.set(false)
                        />
                    })
                }
            }
            <div class="changes">
                <div class="lists">
                    {move || {
                        (conflicts() > 0 && ai_available())
                            .then(|| {
                                view! {
                                    <div class="conflict-ai-bar">
                                        <div class="grow">
                                            <strong>{move || tp("changes.conflict_bar_one", "changes.conflict_bar_many", conflicts())}</strong>
                                            <div class="muted">
                                                {move || t("changes.conflicts_hint")}
                                            </div>
                                        </div>
                                        <ModelSwitcher
                                            compact=true
                                            disabled=Signal::derive(move || resolve_all_running.get())
                                        />
                                        <button
                                            class="btn ai sm"
                                            on:click=move |_| resolve_all()
                                            disabled=move || resolve_all_running.get()
                                            aria-label=move || t("changes.resolve_all_ai")
                                            title=move || t("changes.resolve_all_ai_hint")
                                        >
                                            <Show when=move || resolve_all_running.get()>
                                                <span class="spinner"></span>
                                            </Show>
                                            <span class="icon"><Icon name="sparkle" /></span>
                                            {move || format!(" {}", t("changes.resolve_all_ai_button"))}
                                        </button>
                                    </div>
                                }
                            })
                    }}
                    <Show when=move || { conflicts() > 0 }>
                        <FileList
                            title=move || t("changes.conflict")
                            files=conflicted
                            staged=false
                            sel=sel
                            on_action=open_conflict
                            action_label=move || t("changes.open_all")
                            row_action="changes.open_file"
                            submodules=submodules
                    />
                    </Show>
                    <div class="changes-tools">
                        <button
                            type="button"
                            class="btn ghost sm rules-edit-btn"
                            title=move || t("rules.edit_hint")
                            on:click=move |_| rules_editor.set(true)
                        >
                            <span class="icon"><Icon name="eye-off" /></span>
                            {move || format!(" {}", t("rules.edit"))}
                        </button>
                    </div>
                    <FileList
                        title=move || t("changes.unstaged")
                        files=unstaged
                        staged=false
                        sel=sel
                        on_action=move |p| act(true, p)
                        action_label=move || t("changes.stage_all")
                        row_action="changes.stage_file"
                        on_discard=move |p| discard.set(Some(p))
                        on_context=move |m| ignore_menu.set(Some(m))
                        submodules=submodules
                        on_submodule=open_submodules
                        lfs_paths=lfs_paths
                    />
                    <FileList
                        title=move || t("changes.staged")
                        files=staged
                        staged=true
                        sel=sel
                        on_action=move |p| act(false, p)
                        action_label=move || t("changes.unstage_all")
                        row_action="changes.unstage_file"
                        submodules=submodules
                        on_submodule=open_submodules
                        lfs_paths=lfs_paths
                    />
                    <CommitForm
                        repo=path.get_value()
                        tab=request_repo.clone()
                        status=status
                        on_committed=Callback::new(move |()| {
                            sel.try_set(None);
                            on_changed.run(());
                        })
                    />
                </div>
                <div class="diff-pane">
                    {move || {
                        sel.get()
                            .map(|(p, staged)| {
                                // F-39.6: diff (o conflicto) en la herramienta externa.
                                let conflicted = is_conflicted(&p);
                                let tool_path = p.clone();
                                view! {
                                    <div class="list-header">
                                        <span class="mono ellipsis">{p}</span>
                                        <span class="row" style="gap: 4px">
                                            {move || {
                                                (on_leave.is_none() && !expanded.get())
                                                    .then(|| view! { <ReviewButton on_open=move |()| expanded.set(true) /> })
                                            }}
                                            <ExternalToolButton
                                                repo=path.get_value()
                                                path=tool_path
                                                staged=staged
                                                conflict=conflicted
                                            />
                                            <button
                                                class="btn ghost sm changes-file-history"
                                                type="button"
                                                aria-label=move || t("file_history.title")
                                                title=move || t("changes.file_history_hint")
                                                on:click=move |_| open_history.run(())
                                            >
                                                <span class="icon"><Icon name="history" /></span>
                                                {move || t("repo.history")}
                                            </button>
                                            <button
                                                class=move || if file_panel.get() == FilePanel::Blame {
                                                    "btn primary sm"
                                                } else {
                                                    "btn ghost sm"
                                                }
                                                aria-label=move || t("changes.blame")
                                                aria-pressed=move || file_panel.get() == FilePanel::Blame
                                                title=move || t("changes.blame_hint")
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
                                                                    if staged { t("changes.diff_prepared") } else { t("changes.diff_unprepared") },
                                                                )
                                                            })
                                                            .unwrap_or_else(|| {
                                                                if staged { t("changes.diff_prepared") } else { t("changes.diff_unprepared") }
                                                            })
                                                    })
                                            }}
                                        </span>
                                    </div>
                                }
                            })
                    }}
                    {move || {
                        (file_panel.get() == FilePanel::Diff && !conflict_selected.get())
                            .then(|| {
                                view! {
                                    <div class="diff-actions" role="toolbar" aria-label=move || t("changes.diff_actions")>
                        <span class="muted selection-count" aria-live="polite">
                            {move || {
                                let n = selected_count();
                                if n == 0 {
                                    t("changes.no_selection")
                                } else {
                                    let state = if n == 1 { t("changes.selected_one") } else { t("changes.selected_many") };
                                    format!("{n} {state}")
                                }
                            }}
                        </span>
                        <button
                            class="btn ghost sm"
                            on:click=move |_| select_all()
                            disabled=move || file_diff.with(Option::is_none)
                            aria-label=move || t("changes.select_all_hint")
                            title=move || t("changes.select_all_hint")
                        >
                            {move || t("changes.select_all")}
                        </button>
                        <button
                            class="btn ghost sm"
                            on:click=move |_| clear_selection()
                            disabled=move || selected_count() == 0
                            aria-label=move || t("changes.clear_selection")
                            title=move || t("changes.clear_selection")
                        >
                            {move || t("changes.clear")}
                        </button>
                        <div class="grow"></div>
                        {move || {
                            if is_staged() {
                                view! {
                                    <button
                                        class="btn sm"
                                        disabled=move || selected_count() == 0 || diff_busy.get()
                                        on:click=move |_| apply_selection(DiffApplyModeDto::Unstage)
                                        aria-label=move || t("changes.unstage_selection")
                                        title=move || t("changes.unstage_selection")
                                    >
                                        <Show when=move || diff_busy.get()>
                                            <span class="spinner"></span>
                                        </Show>
                                        <span class="icon"><Icon name="arrow-down" /></span>
                                        {move || format!(" {}", t("changes.unstage_selection_button"))}
                                    </button>
                                }
                                    .into_any()
                            } else {
                                view! {
                                    <button
                                        class="btn danger sm"
                                        disabled=move || selected_count() == 0 || diff_busy.get()
                                        on:click=move |_| request_discard()
                                        aria-label=move || t("changes.discard_selection")
                                        title=move || t("changes.discard_selection")
                                    >
                                        <span class="icon"><Icon name="swap" /></span>
                                        {move || format!(" {}", t("changes.discard_selection_button"))}
                                    </button>
                                    <button
                                        class="btn primary sm"
                                        disabled=move || selected_count() == 0 || diff_busy.get()
                                        on:click=move |_| apply_selection(DiffApplyModeDto::Stage)
                                        aria-label=move || t("changes.stage_selection")
                                        title=move || t("changes.stage_selection")
                                    >
                                        <Show when=move || diff_busy.get()>
                                            <span class="spinner"></span>
                                        </Show>
                                        <span class="icon"><Icon name="check" /></span>
                                        {move || format!(" {}", t("changes.stage_selection_button"))}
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
                        if conflict_selected.get() {
                            if let Some(error) = conflict_error.get() {
                                return view! {
                                    <div class="callout danger diff-error" role="alert">
                                        <div class="grow">
                                            <strong>{move || t("changes.load_conflict_failed")}</strong>
                                            <div class="muted">{error}</div>
                                        </div>
                                        <button
                                            class="btn sm"
                                            on:click=move |_| reload_conflict.update(|n| *n += 1)
                                        >
                                            {move || t("changes.reload")}
                                        </button>
                                    </div>
                                }
                                    .into_any();
                            }
                            if !conflict_loaded.get() {
                                return view! { <Empty title=move || t("changes.loading_conflict") /> }.into_any();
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
                                        <strong>{move || t("changes.load_diff_failed")}</strong>
                                        <div class="muted">{error}</div>
                                    </div>
                                    <button
                                        class="btn sm"
                                        on:click=move |_| reload_diff.update(|n| *n += 1)
                                        aria-label=move || t("changes.reload_diff")
                                    >
                                        {move || t("changes.reload")}
                                    </button>
                                </div>
                            }
                                .into_any()
                        } else if sel.with(Option::is_some) && file_diff.with(Option::is_none) {
                            view! { <Empty title=move || t("changes.loading_diff") /> }.into_any()
                        } else {
                            view! {
                                <SelectableDiff
                                    diff=Signal::derive(move || file_diff.get())
                                    selection=selection
                                    blobs=Signal::derive(move || {
                                        sel.with(|s| s.as_ref().map(|(_, staged)| working_sides(*staged)))
                                            .map(|(old, new)| BlobSides { repo: path.get_value(), old, new })
                                    })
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
                                                        <span class=confidence_css(c)>{move || confidence_text(c)}</span>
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
                                                            {move || t("changes.ai_review")}
                                                        </button>
                                                    }
                                                })}
                                        </li>
                                    }
                                })
                                .collect_view();
                            view! {
                                <Dialog
                                    title=move || t("changes.resolve_all_ai_button")
                                    on_close=move |()| resolve_all_results.set(None)
                                    footer=Box::new(move || {
                                        view! {
                                            <button class="btn ghost" on:click=move |_| resolve_all_results.set(None)>
                                                {move || t("common.close")}
                                            </button>
                                        }
                                            .into_any()
                                    })
                                >
                                    <Callout kind="info">
                                        {tf(
                                            "changes.ai_pending",
                                            &[
                                                ("pending", pending.to_string()),
                                                ("total", total.to_string()),
                                            ],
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
                                    title=move || t("changes.discard_selection_title")
                                    on_close=move |()| pending_discard.set(None)
                                    footer=Box::new(move || {
                                        view! {
                                            <button class="btn ghost" on:click=move |_| pending_discard.set(None)>
                                                {move || t("common.cancel")}
                                            </button>
                                            <button class="btn danger solid" on:click=move |_| confirm_discard_lines()>
                                                {tp("changes.discard_lines_one", "changes.discard_lines_many", n)}
                                            </button>
                                        }
                                            .into_any()
                                    })
                                >
                                    <div class="callout danger">
                                        {move || t("changes.discard_selection_warning")}
                                    </div>
                                    <div
                                        class="diff discard-preview"
                                        role="region"
                                        aria-label=move || t("changes.discard_preview")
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
                            let more = (n > 12).then(|| view! { <li>{tf("changes.more", &[("n", (n - 12).to_string())])}</li> });
                            view! {
                                <Dialog
                                    title=move || t("changes.discard_title")
                                    on_close=move |()| discard.set(None)
                                    footer=Box::new(move || {
                                        view! {
                                            <button class="btn ghost" on:click=move |_| discard.set(None)>
                                                {move || t("common.cancel")}
                                            </button>
                                            <button class="btn danger solid" on:click=move |_| confirm_discard_paths()>
                                                {tp("changes.discard_files_one", "changes.discard_files_many", n)}
                                            </button>
                                        }
                                            .into_any()
                                    })
                                >
                                    <div class="callout danger">
                                        {move || t("changes.discard_warning")}
                                    </div>
                                    <ul class="summary-list mono text-sm">
                                        {shown}
                                        {more}
                                    </ul>
                                    <CommandPreview>"git checkout -- <archivos>\ngit clean -f -- <archivos nuevos>"</CommandPreview>
                                </Dialog>
                            }
                        })
                }}
                {move || {
                    ignore_menu
                        .get()
                        .map(|(file, x, y)| {
                            let ext = file_extension(&file).map(str::to_string);
                            let folder = has_folder(&file);
                            let (f1, f2, f3, f4) = (file.clone(), file.clone(), file.clone(), file.clone());
                            view! {
                                <div class="ctx-backdrop" on:click=move |_| ignore_menu.set(None)></div>
                                <div
                                    class="ctx-menu ignore-menu"
                                    style=format!("left: {x}px; top: {y}px")
                                    role="menu"
                                    aria-label=move || tf("ignore.menu_aria", &[("path", file.clone())])
                                >
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| pick_ignore(f1.clone(), IgnoreKindDto::File, IgnoreTargetDto::Gitignore)
                                    >
                                        {move || t("ignore.menu_file")}
                                    </button>
                                    {ext
                                        .map(|ext| {
                                            view! {
                                                <button
                                                    class="ctx-item"
                                                    role="menuitem"
                                                    on:click=move |_| pick_ignore(f2.clone(), IgnoreKindDto::Extension, IgnoreTargetDto::Gitignore)
                                                >
                                                    {tf("ignore.menu_extension", &[("ext", ext)])}
                                                </button>
                                            }
                                        })}
                                    {folder
                                        .then(|| {
                                            view! {
                                                <button
                                                    class="ctx-item"
                                                    role="menuitem"
                                                    on:click=move |_| pick_ignore(f3.clone(), IgnoreKindDto::Folder, IgnoreTargetDto::Gitignore)
                                                >
                                                    {move || t("ignore.menu_folder")}
                                                </button>
                                            }
                                        })}
                                    <button
                                        class="ctx-item"
                                        role="menuitem"
                                        on:click=move |_| pick_ignore(f4.clone(), IgnoreKindDto::File, IgnoreTargetDto::Exclude)
                                    >
                                        {move || t("ignore.menu_exclude")}
                                    </button>
                                </div>
                            }
                        })
                }}
                {move || {
                    ignore_wizard
                        .get()
                        .map(|(file, choice)| {
                            view! {
                                <IgnoreWizard
                                    repo=path.get_value()
                                    path=file
                                    choice=choice
                                    on_close=move |()| ignore_wizard.set(None)
                                    on_done=move |()| on_changed.run(())
                                />
                            }
                        })
                }}
                <Show when=move || rules_editor.get()>
                    <RulesEditor
                        repo=path.get_value()
                        on_close=move |()| rules_editor.set(false)
                        on_changed=move |()| on_changed.run(())
                    />
                </Show>
            </div>
            </div>
            </div>
        </Show>
    }
}
