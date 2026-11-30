use arka_contract::{InitRepository, LicenseKind, PickDirectory, ValidateBranchName};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Toggle, Wizard};
use crate::format::{folder_name_ok, join_target};
use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

const TEMPLATES: [&str; 7] = ["Node", "Python", "Java", "Go", "Rust", "PHP", "DotNet"];

fn license_label(l: LicenseKind) -> &'static str {
    match l {
        LicenseKind::Mit => "MIT",
        LicenseKind::Apache2 => "Apache-2.0",
        LicenseKind::Gpl3 => "GPL-3.0",
    }
}

fn license_from(s: &str) -> Option<LicenseKind> {
    match s {
        "MIT" => Some(LicenseKind::Mit),
        "Apache-2.0" => Some(LicenseKind::Apache2),
        "GPL-3.0" => Some(LicenseKind::Gpl3),
        _ => None,
    }
}

/// F-01.2 Inicializar repositorio: Ubicación → Opciones → Resumen.
#[component]
pub fn InitWizard(
    #[prop(optional)] initial_dir: Option<String>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let parent = RwSignal::new(initial_dir.unwrap_or_default());
    let name = RwSignal::new(String::new());
    let branch = RwSignal::new("main".to_string());
    let branch_error = RwSignal::new(None::<String>);
    let gitignore = RwSignal::new(Some("Node".to_string()));
    let license = RwSignal::new(Some(LicenseKind::Mit));
    let readme = RwSignal::new(true);
    let busy = RwSignal::new(false);

    // Validación en vivo con la regla del dominio (query `vc.validateBranchName`).
    Effect::new(move |_| {
        let name = branch.get();
        spawn(async move {
            if let Ok(v) = call(ValidateBranchName { name }).await {
                branch_error.try_set(if v.valid { None } else { v.error });
            }
        });
    });

    let name_error = Signal::derive(move || {
        let n = name.get();
        (!n.is_empty() && !folder_name_ok(&n))
            .then(|| "El nombre no puede contener / \\ : * ? \" < > |".to_string())
    });
    let target = Signal::derive(move || join_target(&parent.get(), &name.get()));
    let valid = Signal::derive(move || match step.get() {
        0 => !parent.get().is_empty() && !name.get().is_empty() && name_error.get().is_none(),
        1 => branch_error.get().is_none(),
        _ => true,
    });

    let create = move || {
        busy.set(true);
        let msg = InitRepository {
            parent_dir: parent.get_untracked(),
            name: name.get_untracked(),
            initial_branch: branch.get_untracked(),
            gitignore_template: gitignore.get_untracked(),
            license: license.get_untracked(),
            with_readme: readme.get_untracked(),
            author_name: None,
        };
        spawn(async move {
            match call(msg).await {
                Ok(r) => {
                    store.success("Repositorio creado", Some(r.path.clone()));
                    store.open_repo(&r.path);
                    on_close.run(());
                }
                Err(e) => store.report(&e, "No se pudo crear el repositorio"),
            }
            busy.try_set(false);
        });
    };

    let pick = move |_| {
        spawn(async move {
            if let Ok(Some(dir)) = call(PickDirectory {
                title: Some("Carpeta donde crear el repositorio".into()),
            })
            .await
            {
                parent.set(dir);
            }
        });
    };

    let body = move || {
        match step.get() {
        0 => view! {
            <Field label="¿Dónde quieres crearlo?" help=|| "Se creará una carpeta nueva dentro de esta ubicación.">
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
            <Field
                label="Nombre del proyecto"
                error=name_error
                ok=Signal::derive(move || { let t = target.get(); (!t.is_empty()).then(|| format!("Se creará {t}")) })
            >
                <input
                    class=move || if name_error.get().is_some() { "input invalid" } else { "input" }
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                    placeholder="mi-proyecto"
                    autofocus
                />
            </Field>
        }
        .into_any(),
        1 => view! {
            <Field label="Rama inicial" error=branch_error help=|| "La mayoría de proyectos usan main.">
                <input
                    class=move || if branch_error.get().is_some() { "input invalid" } else { "input" }
                    prop:value=move || branch.get()
                    on:input=move |e| branch.set(event_target_value(&e))
                />
            </Field>
            <Field label=".gitignore" help=|| "Evita subir archivos generados o secretos.">
                <select
                    class="select"
                    on:change=move |e| {
                        let v = event_target_value(&e);
                        gitignore.set((!v.is_empty()).then_some(v));
                    }
                >
                    <option value="" prop:selected=move || gitignore.get().is_none()>
                        "Ninguno"
                    </option>
                    {TEMPLATES
                        .iter()
                        .map(|t| {
                            view! {
                                <option value=*t prop:selected=move || gitignore.get().as_deref() == Some(*t)>
                                    {*t}
                                </option>
                            }
                        })
                        .collect_view()}
                </select>
            </Field>
            <Field label="Licencia">
                <select class="select" on:change=move |e| license.set(license_from(&event_target_value(&e)))>
                    <option value="" prop:selected=move || license.get().is_none()>
                        "Ninguna"
                    </option>
                    {[LicenseKind::Mit, LicenseKind::Apache2, LicenseKind::Gpl3]
                        .into_iter()
                        .map(|l| {
                            view! {
                                <option value=license_label(l) prop:selected=move || license.get() == Some(l)>
                                    {license_label(l)}
                                </option>
                            }
                        })
                        .collect_view()}
                </select>
            </Field>
            <Toggle checked=readme on_change=move |v| readme.set(v) label="Crear README.md" />
        }
        .into_any(),
        _ => {
            let b = branch.get();
            let gi = gitignore.get();
            let lic = license.get();
            let rd = readme.get();
            let any = rd || gi.is_some() || lic.is_some();
            let cmd = format!(
                "git init -b {b} \"{}\"{}",
                target.get(),
                if any { "\ngit add … && git commit -m \"chore: initial commit\"" } else { "" }
            );
            view! {
                <Callout kind="info" icon="📦">
                    "Se va a crear "
                    <strong>{target.get()}</strong>
                </Callout>
                <ul class="summary-list">
                    <li>"Repositorio git con rama " <strong>{b}</strong></li>
                    {rd.then(|| view! { <li>"README.md"</li> })}
                    {gi.map(|g| view! { <li>".gitignore (" {g} ")"</li> })}
                    {lic.map(|l| view! { <li>"Licencia " {license_label(l)}</li> })}
                    {any.then(|| view! { <li>"Commit inicial «chore: initial commit»"</li> })}
                </ul>
                <CommandPreview>{cmd}</CommandPreview>
            }
            .into_any()
        }
    }
    };

    view! {
        <Wizard
            title="Crear un repositorio nuevo"
            steps=vec!["Ubicación", "Opciones", "Resumen"]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| {
                if step.get_untracked() < 2 {
                    step.update(|s| *s += 1);
                } else {
                    create();
                }
            }
            next_disabled=Signal::derive(move || !valid.get())
            next_label=Signal::derive(move || (step.get() == 2).then(|| "Crear repositorio".to_string()))
            busy=busy
        >
            {body}
        </Wizard>
    }
}
