use arka_contract::{
    GhCreateRepository, GhOwners, GhStatus, InitRepository, LicenseKind, OpenExternal,
    PickDirectory, ValidateBranchName,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Toggle, Wizard};
use crate::format::{folder_name_ok, join_target};
use crate::i18n::{t, tf, ts};
use crate::ipc::call;
use crate::store::Store;
use crate::util::{spawn, use_async};

const TEMPLATES: [&str; 7] = ["Node", "Python", "Java", "Go", "Rust", "PHP", "DotNet"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    Local,
    GitHub,
}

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

/// Reglas de GitHub replicadas para avisar antes de enviar (el dominio vuelve a validar).
fn repository_name_ok(name: &str) -> bool {
    let len = name.chars().count();
    (1..=100).contains(&len)
        && !name.starts_with(['.', '-'])
        && !name.ends_with('.')
        && !name.contains("..")
        && !name.to_ascii_lowercase().ends_with(".git")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn repository_owner_ok(owner: &str) -> bool {
    owner.is_empty()
        || ((1..=39).contains(&owner.chars().count())
            && !owner.starts_with('-')
            && !owner.ends_with('-')
            && !owner.contains("--")
            && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
}

fn quote(value: &str) -> String {
    value.replace('"', "\\\"")
}

/// F-01.2/F-01.3 Crear repositorio: Destino → Datos → Opciones → Resumen.
#[component]
pub fn InitWizard(
    #[prop(optional)] initial_dir: Option<String>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let target = RwSignal::new(None::<Target>);

    // Local (F-01.2).
    let parent = RwSignal::new(initial_dir.unwrap_or_default());
    let name = RwSignal::new(String::new());
    let branch = RwSignal::new("main".to_string());
    let branch_error = RwSignal::new(None::<String>);
    let gitignore = RwSignal::new(Some("Node".to_string()));
    let license = RwSignal::new(Some(LicenseKind::Mit));
    let readme = RwSignal::new(true);

    // GitHub (F-01.3).
    let owner = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let private = RwSignal::new(true);
    let with_readme = RwSignal::new(true);
    let local_source = RwSignal::new(None::<String>);

    let busy = RwSignal::new(false);

    let status = use_async(move || async move {
        if target.get() == Some(Target::GitHub) {
            call(GhStatus).await
        } else {
            Ok(Default::default())
        }
    });
    let owners = use_async(move || async move {
        if target.get() == Some(Target::GitHub) {
            call(GhOwners).await
        } else {
            Ok(Vec::new())
        }
    });

    // El owner por defecto es el usuario autenticado; el campo admite organizaciones.
    Effect::new(move |_| {
        if !owner.get_untracked().is_empty() {
            return;
        }
        if let Some(user) = status
            .data
            .with(|s| s.as_ref().and_then(|s| s.user.clone()))
        {
            owner.set(user);
        }
    });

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
        (!n.is_empty() && !folder_name_ok(&n)).then(|| t("wizard.init_name_invalid"))
    });
    let repo_name_error = Signal::derive(move || {
        let n = name.get();
        (!n.is_empty() && !repository_name_ok(&n)).then(|| t("wizard.init_repo_name_invalid"))
    });
    let owner_error = Signal::derive(move || {
        let o = owner.get();
        (!repository_owner_ok(&o)).then(|| t("wizard.init_owner_invalid"))
    });
    let description_error = Signal::derive(move || {
        (description.get().chars().count() > 350).then(|| t("wizard.init_description_too_long"))
    });
    let target_name = Signal::derive(move || join_target(&parent.get(), &name.get()));
    let github_ready = move || {
        status
            .data
            .with(|s| s.as_ref().is_some_and(|s| s.installed && s.authenticated))
    };

    let valid = Signal::derive(move || match (target.get(), step.get()) {
        (None, _) => false,
        (Some(Target::Local), 0) => true,
        (Some(Target::Local), 1) => {
            !parent.get().is_empty() && !name.get().is_empty() && name_error.get().is_none()
        }
        (Some(Target::Local), 2) => branch_error.get().is_none(),
        (Some(Target::Local), _) => true,
        (Some(Target::GitHub), 1) => {
            !name.get().is_empty() && repo_name_error.get().is_none() && owner_error.get().is_none()
        }
        (Some(Target::GitHub), 2) => description_error.get().is_none(),
        (Some(Target::GitHub), _) => true,
    });

    let create_local = move || {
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
                    store.success(t("wizard.init_created"), Some(r.path.clone()));
                    store.open_repo(&r.path);
                    on_close.run(());
                }
                Err(e) => store.report(&e, &t("wizard.init_create_failed")),
            }
            busy.try_set(false);
        });
    };

    let create_github = move || {
        busy.set(true);
        let source = local_source.get_untracked();
        let msg = GhCreateRepository {
            owner: owner.get_untracked().trim().to_string(),
            name: name.get_untracked().trim().to_string(),
            description: description.get_untracked().trim().to_string(),
            private: private.get_untracked(),
            with_readme: source.is_none() && with_readme.get_untracked(),
            local_path: source.clone(),
            push: source.is_some(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(created) => {
                    let detail = if created.pushed {
                        tf(
                            "wizard.init_published",
                            &[("name", created.full_name.clone())],
                        )
                    } else {
                        created.full_name.clone()
                    };
                    store.success(t("wizard.init_created_github"), Some(detail));
                    if !created.url.is_empty() {
                        let _ = call(OpenExternal {
                            url: created.url.clone(),
                        })
                        .await;
                    }
                    on_close.run(());
                }
                Err(e) => store.report(&e, &t("wizard.init_create_github_failed")),
            }
            busy.try_set(false);
        });
    };

    let pick = move |_| {
        spawn(async move {
            if let Ok(Some(dir)) = call(PickDirectory {
                title: Some(t("wizard.init_pick_parent")),
            })
            .await
            {
                parent.set(dir);
            }
        });
    };

    let pick_source = move |_| {
        spawn(async move {
            if let Ok(Some(dir)) = call(PickDirectory {
                title: Some(t("wizard.init_pick_source")),
            })
            .await
            {
                local_source.set(Some(dir));
            }
        });
    };

    let command = move || match (target.get(), step.get()) {
        (Some(Target::Local), _) => {
            let b = branch.get();
            let gi = gitignore.get();
            let lic = license.get();
            let rd = readme.get();
            let any = rd || gi.is_some() || lic.is_some();
            format!(
                "git init -b {b} \"{}\"{}",
                target_name.get(),
                if any {
                    "\ngit add … && git commit -m \"chore: initial commit\""
                } else {
                    ""
                }
            )
        }
        (Some(Target::GitHub), _) => {
            let owner = owner.get();
            let full = if owner.trim().is_empty() {
                name.get()
            } else {
                format!("{}/{}", owner.trim(), name.get())
            };
            let mut command = format!(
                "gh repo create {} --{}",
                if full.trim().is_empty() {
                    "<owner>/<nombre>"
                } else {
                    full.as_str()
                },
                if private.get() { "private" } else { "public" }
            );
            if !description.get().trim().is_empty() {
                command.push_str(&format!(
                    " --description \"{}\"",
                    quote(description.get().trim())
                ));
            }
            match local_source.get() {
                Some(path) => command.push_str(&format!(
                    "\ngit -C \"{path}\" remote add origin <url>\ngit -C \"{path}\" push -u origin HEAD"
                )),
                None if with_readme.get() => command.push_str(" --add-readme"),
                None => {}
            }
            command
        }
        _ => String::new(),
    };

    let body = move || {
        match (target.get(), step.get()) {
            (_, 0) => view! {
                <p class="muted">{move || t("wizard.init_choose_where")}</p>
                <div class="col">
                    <label class=move || if target.get() == Some(Target::Local) { "choice selected" } else { "choice" }>
                        <input
                            type="radio"
                            name="init-target"
                            prop:checked=move || target.get() == Some(Target::Local)
                            on:change=move |_| target.set(Some(Target::Local))
                        />
                        <span class="gh-guide-icon"><crate::icons::Icon name="folder" /></span>
                        <div class="grow">
                            <strong>{move || t("wizard.init_local")}</strong>
                            <div class="muted">
                                {move || t("wizard.init_local_hint")}
                            </div>
                        </div>
                    </label>
                    <label class=move || if target.get() == Some(Target::GitHub) { "choice selected" } else { "choice" }>
                        <input
                            type="radio"
                            name="init-target"
                            prop:checked=move || target.get() == Some(Target::GitHub)
                            on:change=move |_| target.set(Some(Target::GitHub))
                        />
                        <span class="gh-guide-icon"><crate::icons::Icon name="cloud" /></span>
                        <div class="grow">
                            <strong>{move || t("wizard.init_github")}</strong>
                            <div class="muted">
                                {move || t("wizard.init_github_hint")}
                            </div>
                        </div>
                    </label>
                </div>
                {move || {
                    (target.get() == Some(Target::GitHub)
                        && !status.loading.get()
                        && !github_ready()
                        && status.data.with(Option::is_some))
                        .then(|| {
                            view! {
                                <Callout kind="warn">
                                    {status
                                        .data
                                        .with(|s| {
                                            s.as_ref()
                                                .and_then(|s| s.detail.clone())
                                                .unwrap_or_else(|| t("wizard.init_gh_check"))
                                        })}
                                </Callout>
                            }
                        })
                }}
            }
                .into_any(),
            (Some(Target::Local), 1) => view! {
                <Field label=move || t("wizard.init_parent") help=move || t("wizard.init_parent_help")>
                    <div class="row">
                        <input
                            class="input"
                            prop:value=move || parent.get()
                            on:input=move |e| parent.set(event_target_value(&e))
                            placeholder=move || t("wizard.init_parent_placeholder")
                        />
                        <button class="btn" on:click=pick>
                            {move || t("wizard.choose")}
                        </button>
                    </div>
                </Field>
                <Field
                    label=move || t("wizard.init_project_name")
                    error=name_error
                    ok=Signal::derive(move || { let path = target_name.get(); (!path.is_empty()).then(|| tf("wizard.init_will_create", &[("path", path)])) })
                >
                    <input
                        class=move || if name_error.get().is_some() { "input invalid" } else { "input" }
                        prop:value=move || name.get()
                        on:input=move |e| name.set(event_target_value(&e))
                        placeholder=move || t("wizard.init_project_placeholder")
                        autofocus
                    />
                </Field>
            }
                .into_any(),
            (Some(Target::Local), 2) => view! {
                <Field label=move || t("wizard.init_branch") error=branch_error help=move || t("wizard.init_branch_help")>
                    <input
                        class=move || if branch_error.get().is_some() { "input invalid" } else { "input" }
                        prop:value=move || branch.get()
                        on:input=move |e| branch.set(event_target_value(&e))
                    />
                </Field>
                <Field label=".gitignore" help=move || t("wizard.init_gitignore_help")>
                    <select
                        class="select"
                        on:change=move |e| {
                            let v = event_target_value(&e);
                            gitignore.set((!v.is_empty()).then_some(v));
                        }
                    >
                        <option value="" prop:selected=move || gitignore.get().is_none()>
                            {move || t("wizard.init_none")}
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
                <Field label=move || t("wizard.init_license")>
                    <select class="select" on:change=move |e| license.set(license_from(&event_target_value(&e)))>
                        <option value="" prop:selected=move || license.get().is_none()>
                            {move || t("wizard.init_none_fem")}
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
                <Toggle checked=readme on_change=move |v| readme.set(v) label=move || t("wizard.init_readme") />
            }
                .into_any(),
            (Some(Target::GitHub), 1) => view! {
                <Field
                    label=move || t("wizard.init_owner")
                    error=owner_error
                    help=move || t("wizard.init_owner_help")
                >
                    <input
                        class=move || if owner_error.get().is_some() { "input invalid" } else { "input" }
                        prop:value=move || owner.get()
                        on:input=move |e| owner.set(event_target_value(&e))
                        list="gh-owner-options"
                        placeholder=move || t("wizard.init_owner_placeholder")
                        autofocus
                    />
                    <datalist id="gh-owner-options">
                        {move || owners.data.with(|o| o.clone().unwrap_or_default())
                            .into_iter()
                            .map(|login| view! { <option value=login.clone()>{login.clone()}</option> })
                            .collect_view()}
                    </datalist>
                </Field>
                <Field label=move || t("wizard.init_repo_name") error=repo_name_error>
                    <input
                        class=move || if repo_name_error.get().is_some() { "input invalid" } else { "input" }
                        prop:value=move || name.get()
                        on:input=move |e| name.set(event_target_value(&e))
                        placeholder=move || t("wizard.init_project_placeholder")
                    />
                </Field>
                <Field label=move || t("wizard.init_visibility")>
                    <div class="col">
                        <label class=move || if private.get() { "choice selected" } else { "choice" }>
                            <input
                                type="radio"
                                name="gh-visibility"
                                prop:checked=move || private.get()
                                on:change=move |_| private.set(true)
                            />
                            <div class="grow">
                                <strong>{move || t("wizard.init_private")}</strong>
                                <div class="muted">{move || t("wizard.init_private_hint")}</div>
                            </div>
                        </label>
                        <label class=move || if !private.get() { "choice selected" } else { "choice" }>
                            <input
                                type="radio"
                                name="gh-visibility"
                                prop:checked=move || !private.get()
                                on:change=move |_| private.set(false)
                            />
                            <div class="grow">
                                <strong>{move || t("wizard.init_public")}</strong>
                                <div class="muted">{move || t("wizard.init_public_hint")}</div>
                            </div>
                        </label>
                    </div>
                </Field>
            }
                .into_any(),
            (Some(Target::GitHub), 2) => view! {
                <Field label=move || t("wizard.init_description") error=description_error help=move || t("wizard.init_description_help")>
                    <textarea
                        class="textarea"
                        rows="3"
                        prop:value=move || description.get()
                        on:input=move |e| description.set(event_target_value(&e))
                        placeholder=move || t("wizard.init_description_placeholder")
                    ></textarea>
                </Field>
                <Field
                    label=move || t("wizard.init_local_source")
                    help=move || t("wizard.init_local_source_help")
                >
                    <div class="row">
                        <button class="btn" on:click=pick_source>
                            <span class="icon"><crate::icons::Icon name="folder" /></span>
                            {move || t("wizard.init_pick_folder")}
                        </button>
                        {move || local_source.get().map(|path| {
                            view! {
                                <span class="badge mono ellipsis" title=path.clone()>{path.clone()}</span>
                                <button
                                    class="icon-btn"
                                    aria-label=move || t("wizard.init_remove_source")
                                    title=move || t("wizard.init_remove_source_hint")
                                    on:click=move |_| local_source.set(None)
                                >
                                    <crate::icons::Icon name="close" />
                                </button>
                            }
                        })}
                    </div>
                </Field>
                <Show when=move || local_source.get().is_none()>
                    <Toggle
                        checked=with_readme
                        on_change=move |v| with_readme.set(v)
                        label=move || t("wizard.init_readme_empty")
                    />
                    <p class="muted" style="margin: 0; font-size: 12px">
                        {move || t("wizard.init_readme_hint")}
                    </p>
                </Show>
                {move || {
                    (!status.loading.get())
                        .then(|| {
                            status
                                .data
                                .with(|s| {
                                    s.as_ref()
                                        .filter(|s| !(s.installed && s.authenticated))
                                        .map(|s| {
                                            s.detail
                                                .clone()
                                                .unwrap_or_else(|| t("wizard.init_gh_not_ready"))
                                        })
                                })
                                .map(|detail| view! { <Callout kind="warn">{detail}</Callout> })
                        })
                        .flatten()
                }}
            }
                .into_any(),
            (Some(Target::GitHub), _) => {
                let source = local_source.get();
                view! {
                    <div class="summary">
                        <div class="summary-row">
                            <span class="muted">{move || t("wizard.init_summary_repo")}</span>
                            <strong class="mono">
                                {move || {
                                    let owner = owner.get();
                                    if owner.trim().is_empty() {
                                        name.get()
                                    } else {
                                        format!("{}/{}", owner.trim(), name.get())
                                    }
                                }}
                            </strong>
                        </div>
                        <div class="summary-row">
                            <span class="muted">{move || t("wizard.init_summary_visibility")}</span>
                            <strong>{move || if private.get() { t("wizard.init_private") } else { t("wizard.init_public") }}</strong>
                        </div>
                        <div class="summary-row">
                            <span class="muted">{move || t("wizard.init_summary_content")}</span>
                            <strong>
                                {match source.clone() {
                                    Some(path) => tf("wizard.init_publish", &[("path", path)]),
                                    None => t("wizard.init_empty_repo"),
                                }}
                            </strong>
                        </div>
                        {(!description.get().trim().is_empty())
                            .then(|| {
                                let d = description.get();
                                view! {
                                    <div class="summary-row">
                                        <span class="muted">{move || t("wizard.init_summary_description")}</span>
                                        <strong>{d}</strong>
                                    </div>
                                }
                            })}
                        {source.is_none().then(|| {
                            view! {
                                <div class="summary-row">
                                    <span class="muted">{move || t("wizard.init_summary_readme")}</span>
                                    <strong>{if with_readme.get() { t("wizard.init_yes") } else { t("wizard.init_no") }}</strong>
                                </div>
                            }
                        })}
                        {(!status.loading.get() && !github_ready()).then(|| {
                            view! {
                                <Callout kind="warn">
                                    {move || t("wizard.init_gh_review")}
                                </Callout>
                            }
                        })}
                        <CommandPreview>{command}</CommandPreview>
                    </div>
                }
                    .into_any()
            }
            (Some(Target::Local), _) => {
                let b = branch.get();
                let gi = gitignore.get();
                let lic = license.get();
                let rd = readme.get();
                let any = rd || gi.is_some() || lic.is_some();
                view! {
                    <Callout kind="info">
                        {move || t("wizard.init_will_create_label")}
                        <strong>{target_name.get()}</strong>
                    </Callout>
                    <ul class="summary-list">
                        <li>{move || t("wizard.init_git_repo_branch")} <strong>{b}</strong></li>
                        {rd.then(|| view! { <li>"README.md"</li> })}
                        {gi.map(|g| view! { <li>".gitignore (" {g} ")"</li> })}
                        {lic.map(|l| view! { <li>{move || t("wizard.init_license_item")} {license_label(l)}</li> })}
                        {any.then(|| view! { <li>{move || t("wizard.init_initial_commit")}</li> })}
                    </ul>
                    <CommandPreview>{command}</CommandPreview>
                }
                    .into_any()
            }
            (None, _) => ().into_any(),
        }
    };

    view! {
        <Wizard
            title=move || t("wizard.init_title")
            steps=vec![ts("wizard.step_destination"), ts("wizard.step_data"), ts("wizard.step_options"), ts("wizard.step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| {
                if step.get_untracked() < 3 {
                    if valid.get_untracked() {
                        step.update(|s| *s += 1);
                    }
                } else if target.get_untracked() == Some(Target::GitHub) {
                    create_github();
                } else {
                    create_local();
                }
            }
            next_disabled=Signal::derive(move || !valid.get())
            next_label=Signal::derive(move || {
                (step.get() == 3).then(|| match target.get() {
                    Some(Target::GitHub) => t("wizard.init_create_github"),
                    _ => t("wizard.init_create_repo"),
                })
            })
            busy=busy
        >
            {body}
        </Wizard>
    }
}
