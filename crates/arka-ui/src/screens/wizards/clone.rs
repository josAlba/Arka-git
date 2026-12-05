use arka_contract::{CloneRepository, PickDirectory, UrlValidationDto, ValidateCloneUrl};
use leptos::prelude::*;

use crate::components::ui::{CommandPreview, Field, Wizard};
use crate::format::progress_percent;
use crate::i18n::{t, ts};
use crate::ipc::{Cancel, call, stream};
use crate::store::Store;
use crate::util::spawn;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Idle,
    Running,
    Done,
    Error,
}

/// F-01.4 Clonar: Origen → Destino → Progreso.
#[component]
pub fn CloneWizard(
    #[prop(optional)] initial_dir: Option<String>,
    /// F-13.6: URL precargada desde «Mis repos».
    #[prop(optional)]
    initial_url: Option<String>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let url = RwSignal::new(initial_url.unwrap_or_default());
    let url_state = RwSignal::new(UrlValidationDto {
        valid: false,
        error: None,
        suggested_name: None,
    });
    let parent = RwSignal::new(initial_dir.unwrap_or_default());
    let dir = RwSignal::new(String::new());
    let branch = RwSignal::new(String::new());
    let shallow = RwSignal::new(false);
    let log = RwSignal::new(Vec::<String>::new());
    let percent = RwSignal::new(0u32);
    let status = RwSignal::new(Status::Idle);
    let error = RwSignal::new(None::<String>);
    let cancel = StoredValue::new(None::<Cancel>);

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
            if let Ok(v) = call(ValidateCloneUrl { url: u }).await {
                if v.valid
                    && let Some(name) = &v.suggested_name
                    && dir.get_untracked().is_empty()
                {
                    dir.set(name.clone());
                }
                url_state.try_set(v);
            }
        });
    });

    let start = move || {
        step.set(2);
        status.set(Status::Running);
        log.set(Vec::new());
        let msg = CloneRepository {
            url: url.get_untracked(),
            parent_dir: parent.get_untracked(),
            directory_name: dir.get_untracked(),
            branch: Some(branch.get_untracked()).filter(|b| !b.is_empty()),
            depth: shallow.get_untracked().then_some(1),
        };
        let (fut, c) = stream(msg, move |line| {
            if let Some(p) = progress_percent(&line) {
                percent.try_set(p);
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
                    store.success("Repositorio clonado", Some(r.path.clone()));
                    store.open_repo(&r.path);
                    on_close.run(());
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

    let pick = move |_| {
        spawn(async move {
            if let Ok(Some(d)) = call(PickDirectory {
                title: Some("Carpeta destino".into()),
            })
            .await
            {
                parent.set(d);
            }
        });
    };

    let cmd = move || {
        let b = branch.get();
        let u = url.get();
        format!(
            "git clone{}{} {} \"{}/{}\"",
            if b.is_empty() {
                String::new()
            } else {
                format!(" --branch {b}")
            },
            if shallow.get() { " --depth 1" } else { "" },
            if u.is_empty() { "<url>".to_string() } else { u },
            parent.get(),
            dir.get()
        )
    };

    let url_error = Signal::derive(move || {
        let st = url_state.get();
        (!url.get().is_empty() && !st.valid)
            .then(|| st.error.unwrap_or_else(|| "URL no válida".into()))
    });

    let body = move || {
        match step.get() {
        0 => view! {
            <Field
                label="URL del repositorio"
                error=url_error
                ok=Signal::derive(move || url_state.get().valid.then(|| "URL válida".to_string()))
                help=|| "HTTPS (https://github.com/usuario/repo.git) o SSH (git@github.com:usuario/repo.git)"
            >
                <input
                    class=move || if url_error.get().is_some() { "input mono invalid" } else { "input mono" }
                    prop:value=move || url.get()
                    on:input=move |e| url.set(event_target_value(&e).trim().to_string())
                    placeholder="https://github.com/usuario/repo.git"
                    autofocus
                />
            </Field>
        }
        .into_any(),
        1 => view! {
            <Field label="Carpeta donde guardarlo">
                <div class="row">
                    <input
                        class="input"
                        prop:value=move || parent.get()
                        on:input=move |e| parent.set(event_target_value(&e))
                        placeholder="/Users/tu/proyectos"
                    />
                    <button class="btn" on:click=pick>
                        "Elegir…"
                    </button>
                </div>
            </Field>
            <Field label="Nombre de la carpeta">
                <input class="input" prop:value=move || dir.get() on:input=move |e| dir.set(event_target_value(&e)) />
            </Field>
            <details>
                <summary class="muted" style="cursor: pointer">
                    "Opciones avanzadas"
                </summary>
                <div class="col" style="margin-top: 10px">
                    <Field label="Rama concreta (opcional)">
                        <input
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
                        " Clonado superficial (solo el último commit, más rápido)"
                    </label>
                </div>
            </details>
            <CommandPreview>{cmd}</CommandPreview>
        }
        .into_any(),
        _ => view! {
            <div class="bar" aria-label="Progreso">
                <div style=move || format!("width: {}%", percent.get())></div>
            </div>
            <div class="progress-log">
                {move || log.get().into_iter().map(|l| view! { <div>{l}</div> }).collect_view()}
            </div>
            <Show when=move || status.get() == Status::Running>
                <button class="btn danger" on:click=move |_| do_cancel()>
                    "Cancelar clonado"
                </button>
            </Show>
            <Show when=move || status.get() == Status::Error>
                <div class="callout danger">" " {move || error.get().unwrap_or_default()}</div>
            </Show>
        }
        .into_any(),
    }
    };

    view! {
        <Wizard
            title=move || t("wizard.clone_title")
            steps=vec![ts("wizard.step_origin"), ts("wizard.step_destination"), ts("wizard.step_progress")]
            step=step
            on_close=move |()| {
                if status.get_untracked() == Status::Running {
                    do_cancel();
                }
                on_close.run(());
            }
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| match step.get_untracked() {
                0 => step.set(1),
                1 => start(),
                _ => on_close.run(()),
            }
            next_disabled=Signal::derive(move || match step.get() {
                0 => !url_state.get().valid,
                1 => parent.get().is_empty() || dir.get().is_empty(),
                _ => status.get() != Status::Error,
            })
            next_label=Signal::derive(move || match step.get() {
                1 => Some(t("wizard.clone_button")),
                2 => Some(t("common.close")),
                _ => None,
            })
            busy=Signal::derive(move || status.get() == Status::Running)
            hide_footer=Signal::derive(move || step.get() == 2 && status.get() == Status::Running)
        >
            {body}
        </Wizard>
    }
}
