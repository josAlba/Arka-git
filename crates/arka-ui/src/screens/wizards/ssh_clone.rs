//! F-24.4: clonar en una máquina remota por pasos (Origen → Destino → Progreso).

use arka_contract::{SshCloneRepository, SshConnectionDto, UrlValidationDto, ValidateCloneUrl};
use leptos::prelude::*;

use crate::a11y::unique_id;
use crate::components::remote_explorer::RemoteExplorer;
use crate::components::ui::{CommandPreview, Field, Wizard};
use crate::forges::{ClonePhase, clone_progress};
use crate::i18n::{t, ts};
use crate::icons::Icon;
use crate::ipc::{Cancel, stream};
use crate::screens::wizards::clone::phase_label;
use crate::ssh::remote_clone_preview;
use crate::store::Store;
use crate::util::spawn;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Idle,
    Running,
    Done,
    Error,
}

const STEP_URL: usize = 0;
const STEP_DEST: usize = 1;
const STEP_PROGRESS: usize = 2;

#[component]
pub fn SshCloneWizard(
    connections: Vec<SshConnectionDto>,
    #[prop(optional)] initial_connection: Option<String>,
    #[prop(into)] on_close: Callback<()>,
    /// Ruta remota del repositorio clonado.
    #[prop(into)]
    on_done: Callback<(String, String)>,
) -> impl IntoView {
    let store = Store::get();
    let connections = StoredValue::new(connections);
    let step = RwSignal::new(STEP_URL);
    let url = RwSignal::new(String::new());
    let url_state = RwSignal::new(UrlValidationDto {
        valid: false,
        error: None,
        suggested_name: None,
    });
    let connection = RwSignal::new(
        initial_connection
            .or_else(|| connections.with_value(|c| c.first().map(|c| c.id.clone())))
            .unwrap_or_default(),
    );
    let parent = RwSignal::new("~".to_string());
    let dir = RwSignal::new(String::new());
    let branch = RwSignal::new(String::new());
    let shallow = RwSignal::new(false);
    let exploring = RwSignal::new(false);
    let log = RwSignal::new(Vec::<String>::new());
    let percent = RwSignal::new(0u32);
    let phase = RwSignal::new(None::<ClonePhase>);
    let status = RwSignal::new(Status::Idle);
    let error = RwSignal::new(None::<String>);
    let cancel = StoredValue::new(None::<Cancel>);
    let url_id = StoredValue::new(unique_id("ssh-clone-url"));
    let conn_id = StoredValue::new(unique_id("ssh-clone-conn"));
    let parent_id = StoredValue::new(unique_id("ssh-clone-parent"));
    let dir_id = StoredValue::new(unique_id("ssh-clone-dir"));
    let branch_id = StoredValue::new(unique_id("ssh-clone-branch"));

    Effect::new(move |_| {
        let u = url.get();
        if u.is_empty() {
            url_state.set(UrlValidationDto {
                valid: false,
                error: None,
                suggested_name: None,
            });
            return;
        }
        spawn(async move {
            if let Ok(v) = crate::ipc::call(ValidateCloneUrl { url: u }).await {
                if v.valid
                    && let Some(name) = &v.suggested_name
                {
                    dir.try_set(name.clone());
                }
                url_state.try_set(v);
            }
        });
    });

    let start = move || {
        step.set(STEP_PROGRESS);
        status.set(Status::Running);
        error.set(None);
        percent.set(0);
        phase.set(None);
        log.set(Vec::new());
        let connection_id = connection.get_untracked();
        let msg = SshCloneRepository {
            connection_id: connection_id.clone(),
            url: url.get_untracked(),
            parent_dir: parent.get_untracked(),
            directory_name: dir.get_untracked(),
            branch: Some(branch.get_untracked()).filter(|b| !b.trim().is_empty()),
            depth: shallow.get_untracked().then_some(1),
        };
        let (fut, c) = stream(msg, move |line| {
            for part in line.split('\r').filter(|p| !p.trim().is_empty()) {
                if let Some((ph, p)) = clone_progress(part) {
                    phase.try_set(Some(ph));
                    percent.try_update(|cur| *cur = (*cur).max(p));
                }
            }
            log.try_update(|l| {
                l.push(line);
                if l.len() > 201 {
                    l.drain(..l.len() - 201);
                }
            });
        });
        cancel.set_value(Some(c));
        spawn(async move {
            match fut.await {
                Ok(r) => {
                    status.try_set(Status::Done);
                    percent.try_set(100);
                    store.success(t("ssh.clone_done"), Some(r.path.clone()));
                    on_done.try_run((connection_id, r.path));
                    on_close.try_run(());
                }
                Err(e) => {
                    status.try_set(Status::Error);
                    error.try_set(Some(e.message));
                }
            }
        });
    };
    let do_cancel = move || {
        if let Some(c) = cancel.get_value() {
            c.cancel();
        }
    };

    let url_error = Signal::derive(move || {
        let st = url_state.get();
        (!url.get().is_empty() && !st.valid)
            .then(|| st.error.unwrap_or_else(|| t("wizard.clone_url_invalid")))
    });

    let url_step = move || {
        view! {
            <Field
                label=move || t("wizard.clone_url")
                error=url_error
                ok=Signal::derive(move || url_state.get().valid.then(|| t("wizard.clone_url_valid")))
                help=move || t("ssh.clone_url_help")
                html_for=url_id.get_value()
            >
                <input
                    id=url_id.get_value()
                    class=move || if url_error.get().is_some() { "input mono invalid" } else { "input mono" }
                    prop:value=move || url.get()
                    on:input=move |e| url.set(event_target_value(&e).trim().to_string())
                    placeholder="git@github.com:usuario/repo.git"
                    autofocus
                />
            </Field>
        }
    };

    let dest_step = move || {
        let options = connections.get_value();
        view! {
            <Field label=move || t("ssh.connection") html_for=conn_id.get_value()>
                <select
                    id=conn_id.get_value()
                    class="input"
                    on:change=move |e| connection.set(event_target_value(&e))
                >
                    {options
                        .into_iter()
                        .map(|c| {
                            let selected = c.id == connection.get_untracked();
                            view! {
                                <option value=c.id.clone() selected=selected>
                                    {format!("{} · {}", c.name, c.label)}
                                </option>
                            }
                        })
                        .collect_view()}
                </select>
            </Field>
            <Field label=move || t("ssh.clone_folder") html_for=parent_id.get_value()>
                <div class="row">
                    <input
                        id=parent_id.get_value()
                        class="input mono"
                        prop:value=move || parent.get()
                        on:input=move |e| parent.set(event_target_value(&e))
                        placeholder="~/src"
                        spellcheck="false"
                    />
                    <button class="btn ssh-browse" on:click=move |_| exploring.set(true)>
                        <Icon name="folder" />
                        {move || format!(" {}", t("ssh.browse"))}
                    </button>
                </div>
            </Field>
            <Field label=move || t("wizard.clone_name") html_for=dir_id.get_value()>
                <input
                    id=dir_id.get_value()
                    class="input"
                    prop:value=move || dir.get()
                    on:input=move |e| dir.set(event_target_value(&e))
                />
            </Field>
            <details>
                <summary class="muted" style="cursor: pointer">
                    {move || t("wizard.advanced")}
                </summary>
                <div class="col" style="margin-top: 10px">
                    <Field label=move || t("wizard.clone_branch") html_for=branch_id.get_value()>
                        <input
                            id=branch_id.get_value()
                            class="input"
                            prop:value=move || branch.get()
                            on:input=move |e| branch.set(event_target_value(&e))
                            placeholder="main"
                        />
                    </Field>
                    <label class="toggle">
                        <input
                            type="checkbox"
                            prop:checked=move || shallow.get()
                            on:change=move |e| shallow.set(event_target_checked(&e))
                        />
                        " " {move || t("wizard.clone_shallow")}
                    </label>
                </div>
            </details>
            <CommandPreview>
                {move || remote_clone_preview(&url.get(), &parent.get(), &dir.get(), &branch.get(), shallow.get())}
            </CommandPreview>
        }
    };

    let progress_step = move || {
        view! {
            <div class="clone-progress" aria-live="polite">
                <div class="row">
                    <strong class="grow">
                        {move || match status.get() {
                            Status::Error => t("clone.failed"),
                            Status::Done => t("ssh.clone_done"),
                            _ => phase.get().map(phase_label).unwrap_or_else(|| t("clone.phase_connecting")),
                        }}
                    </strong>
                    <span class="mono">{move || format!("{}%", percent.get())}</span>
                </div>
                <div
                    class=move || if status.get() == Status::Error { "bar clone-bar error" } else { "bar clone-bar" }
                    role="progressbar"
                    aria-label=move || t("ui.progress")
                    aria-valuemin="0"
                    aria-valuemax="100"
                    aria-valuenow=move || percent.get().to_string()
                >
                    <div style=move || format!("width: {}%", percent.get())></div>
                </div>
            </div>
            <div class="progress-log">
                {move || log.get().into_iter().map(|l| view! { <div>{l}</div> }).collect_view()}
            </div>
            <Show when=move || status.get() == Status::Running>
                <button class="btn danger clone-cancel" on:click=move |_| do_cancel()>
                    {move || t("wizard.clone_cancel")}
                </button>
            </Show>
            <Show when=move || status.get() == Status::Error>
                <div class="callout danger">" " {move || error.get().unwrap_or_default()}</div>
            </Show>
        }
    };

    let body = move || match step.get() {
        STEP_URL => url_step().into_any(),
        STEP_DEST => dest_step().into_any(),
        _ => progress_step().into_any(),
    };

    // El explorador sustituye al wizard mientras está abierto (un solo diálogo y un solo Escape).
    move || {
        if exploring.get() {
            return view! {
                <RemoteExplorer
                    connection_id=connection.get_untracked()
                    initial=parent.get_untracked()
                    on_close=move |()| exploring.set(false)
                    on_pick=move |p: String| parent.set(p)
                />
            }
            .into_any();
        }
        view! {
                <Wizard
                    title=move || t("ssh.clone_title")
                    steps=vec![
                        ts("ssh.step_source"),
                        ts("wizard.step_destination"),
                        ts("wizard.step_progress"),
                    ]
                    step=step
                    on_close=move |()| {
                        if status.get_untracked() == Status::Running {
                            do_cancel();
                        }
                        on_close.run(());
                    }
                    on_back=move |()| {
                        if status.get_untracked() == Status::Error {
                            status.set(Status::Idle);
                        }
                        step.update(|s| *s = s.saturating_sub(1));
                    }
                    on_next=move |()| match step.get_untracked() {
                        STEP_URL => step.set(STEP_DEST),
                        _ => start(),
                    }
                    next_disabled=Signal::derive(move || match step.get() {
                        STEP_URL => !url_state.get().valid,
                        STEP_DEST => {
                            !url_state.get().valid
                                || connection.get().is_empty()
                                || parent.get().trim().is_empty()
                                || dir.get().trim().is_empty()
                        }
                        _ => status.get() != Status::Error,
                    })
                    next_label=Signal::derive(move || match step.get() {
                        STEP_DEST => Some(t("wizard.clone_button")),
                        STEP_PROGRESS => Some(t("clone.retry")),
                        _ => None,
                    })
                    busy=Signal::derive(move || status.get() == Status::Running)
                    hide_footer=Signal::derive(move || step.get() == STEP_PROGRESS && status.get() == Status::Running)
                >
                    {body}
                </Wizard>
            }
            .into_any()
    }
}
