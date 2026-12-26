use std::time::Duration;

use arka_contract::{
    CloneRepository, ForgeAccountDto, ForgeAccounts, ForgeRepositories, GhRepositories, GhStatus,
    PickDirectory, RemoteRepositoryDto, UrlValidationDto, ValidateCloneUrl,
};
use leptos::prelude::*;

use crate::a11y::unique_id;
use crate::components::ui::{Callout, CommandPreview, Field, Wizard};
use crate::forges::{
    ClonePhase, CloneSource, account_label, clone_progress, default_source, gh_prefers_ssh,
    https_clone_url, kind_label,
};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::{Cancel, call, stream};
use crate::screens::integrations::ForgeLogo;
use crate::screens::wizards::clone_sparse::{
    CloneModeSummary, CloneSparseOptions, CloneSparseState,
};
use crate::store::Store;
use crate::util::{relative_time, spawn, use_async};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Idle,
    Running,
    Done,
    Error,
}

const STEP_SOURCE: usize = 0;
const STEP_REPO: usize = 1;
const STEP_DEST: usize = 2;
const STEP_PROGRESS: usize = 3;

pub(crate) fn phase_label(phase: ClonePhase) -> String {
    match phase {
        ClonePhase::Connecting => t("clone.phase_connecting"),
        ClonePhase::Counting => t("clone.phase_counting"),
        ClonePhase::Compressing => t("clone.phase_compressing"),
        ClonePhase::Receiving => t("clone.phase_receiving"),
        ClonePhase::Resolving => t("clone.phase_resolving"),
        ClonePhase::Checkout => t("clone.phase_checkout"),
    }
}

/// F-01.4 / F-23.3 Clonar por pasos: Cuenta → Repositorio → Destino → Progreso.
#[component]
pub fn CloneWizard(
    #[prop(optional)] initial_dir: Option<String>,
    /// F-13.6: URL precargada desde «Mis repos» (salta directamente al destino).
    #[prop(optional)]
    initial_url: Option<String>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let has_initial = initial_url.is_some();
    let step = RwSignal::new(if has_initial { STEP_DEST } else { STEP_SOURCE });
    let url = RwSignal::new(initial_url.unwrap_or_default());
    let url_state = RwSignal::new(UrlValidationDto {
        valid: false,
        error: None,
        suggested_name: None,
    });
    const LAST_PARENT: &str = "arka.clone.parent";
    let parent = RwSignal::new(
        initial_dir
            .filter(|p| !p.is_empty())
            .or_else(|| crate::store::load_pref(LAST_PARENT))
            .unwrap_or_default(),
    );
    let dir = RwSignal::new(String::new());
    let branch = RwSignal::new(String::new());
    let shallow = RwSignal::new(false);
    // F-40.1: clonado parcial y sparse checkout.
    let sparse = CloneSparseState::default();
    // F-26.15 (#206): «Descargar objetos LFS» (desactivado ⇒ solo punteros).
    let lfs_objects = RwSignal::new(true);
    let log = RwSignal::new(Vec::<String>::new());
    let percent = RwSignal::new(0u32);
    let phase = RwSignal::new(None::<ClonePhase>);
    let status = RwSignal::new(Status::Idle);
    let error = RwSignal::new(None::<String>);
    let cancel = StoredValue::new(None::<Cancel>);
    let url_id = StoredValue::new(unique_id("clone-url"));
    let parent_id = StoredValue::new(unique_id("clone-parent"));
    let dir_id = StoredValue::new(unique_id("clone-dir"));
    let branch_id = StoredValue::new(unique_id("clone-branch"));

    // Paso 1: origen.
    let gh = use_async(|| call(GhStatus));
    let accounts = use_async(|| call(ForgeAccounts));
    let source = RwSignal::new(has_initial.then_some(CloneSource::Manual));
    let gh_ready = move || gh.data.get().is_some_and(|s| s.authenticated);
    let gh_user = move || gh.data.get().and_then(|s| s.user).unwrap_or_default();
    Effect::new(move |_| {
        if source.get_untracked().is_some() {
            return;
        }
        let gh_done = gh.data.get().is_some() || gh.error.get().is_some();
        let acc_done = accounts.data.get().is_some() || accounts.error.get().is_some();
        if gh_done && acc_done {
            let list = accounts.data.get_untracked().unwrap_or_default();
            source.set(Some(default_source(false, gh_ready(), &list)));
        }
    });
    let account_of = move |id: &str| -> Option<ForgeAccountDto> {
        accounts.data.with(|l| {
            l.as_ref()
                .and_then(|l| l.iter().find(|a| a.id == id).cloned())
        })
    };

    // Paso 2: búsqueda (con espera de 300 ms entre pulsaciones).
    let query = RwSignal::new(String::new());
    let debounced = RwSignal::new(String::new());
    Effect::new(move |_| {
        let q = query.get();
        set_timeout(
            move || {
                if query.try_get_untracked().as_ref() == Some(&q) {
                    debounced.try_set(q);
                }
            },
            Duration::from_millis(300),
        );
    });
    let selected = RwSignal::new(None::<RemoteRepositoryDto>);
    let use_ssh = RwSignal::new(true);
    let searching = RwSignal::new(false);
    let results = use_async(move || {
        let src = source.get();
        let q = debounced.get();
        searching.set(true);
        async move {
            let r = match src {
                Some(CloneSource::Gh) => {
                    let mut all = call(GhRepositories {
                        owner: None,
                        limit: Some(200),
                    })
                    .await?;
                    let needle = q.trim().to_lowercase();
                    if !needle.is_empty() {
                        all.retain(|r| {
                            r.name_with_owner.to_lowercase().contains(&needle)
                                || r.description
                                    .as_deref()
                                    .unwrap_or_default()
                                    .to_lowercase()
                                    .contains(&needle)
                        });
                    }
                    Ok(all)
                }
                Some(CloneSource::Account(account_id)) => {
                    call(ForgeRepositories {
                        account_id,
                        query: q,
                    })
                    .await
                }
                _ => Ok(Vec::new()),
            };
            searching.try_set(false);
            r
        }
    });

    // El protocolo de `gh` depende de si hay cuenta de github.com con token.
    Effect::new(move |_| {
        if let Some(list) = accounts.data.get() {
            use_ssh.set(gh_prefers_ssh(&list));
        }
    });
    Effect::new(move |_| {
        let Some(repo) = selected.get() else {
            return;
        };
        let is_gh = source.get_untracked() == Some(CloneSource::Gh);
        let u = if is_gh && !use_ssh.get() {
            https_clone_url(&repo.url)
        } else {
            repo.clone_url.clone()
        };
        url.set(u);
    });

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
                    && dir.try_with_untracked(String::is_empty) == Some(true)
                {
                    dir.set(name.clone());
                }
                url_state.try_set(v);
            }
        });
    });

    let pick_repo = move |repo: RemoteRepositoryDto| {
        dir.set(repo.name.clone());
        selected.set(Some(repo));
        step.set(STEP_DEST);
    };

    let start = move || {
        crate::store::save_pref(LAST_PARENT, &parent.get_untracked());
        step.set(STEP_PROGRESS);
        status.set(Status::Running);
        error.set(None);
        percent.set(0);
        phase.set(None);
        log.set(Vec::new());
        let msg = CloneRepository {
            url: url.get_untracked(),
            parent_dir: parent.get_untracked(),
            directory_name: dir.get_untracked(),
            branch: Some(branch.get_untracked()).filter(|b| !b.is_empty()),
            depth: shallow.get_untracked().then_some(1),
            filter: sparse.filter.get_untracked(),
            sparse: sparse.sparse_paths(),
            skip_lfs: !lfs_objects.get_untracked(),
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
                    store.success(t("wizard.clone_done"), Some(r.path.clone()));
                    crate::notify::notify(store, t("wizard.clone_done"), r.path.clone());
                    store.open_repo(&r.path);
                    on_close.try_run(());
                }
                Err(e) => {
                    status.try_set(Status::Error);
                    crate::notify::notify(store, t("notify.clone_failed"), e.message.clone());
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
                title: Some(t("wizard.clone_pick")),
            })
            .await
            {
                crate::store::save_pref(LAST_PARENT, &d);
                parent.set(d);
            }
        });
    };

    let cmd = move || {
        let b = branch.get();
        let u = url.get();
        let (sparse_args, sparse_set) = sparse.command_suffix();
        format!(
            "{}git clone{}{}{} {} \"{}/{}\"{}",
            if lfs_objects.get() {
                ""
            } else {
                "GIT_LFS_SKIP_SMUDGE=1 "
            },
            if b.is_empty() {
                String::new()
            } else {
                format!(" --branch {b}")
            },
            if shallow.get() { " --depth 1" } else { "" },
            sparse_args,
            if u.is_empty() { "<url>".to_string() } else { u },
            parent.get(),
            dir.get(),
            sparse_set
        )
    };

    let url_error = Signal::derive(move || {
        let st = url_state.get();
        (!url.get().is_empty() && !st.valid)
            .then(|| st.error.unwrap_or_else(|| t("wizard.clone_url_invalid")))
    });

    let choose = move |s: CloneSource| {
        if source.get_untracked().as_ref() != Some(&s) {
            selected.set(None);
            query.set(String::new());
            debounced.set(String::new());
            if s != CloneSource::Manual {
                url.set(String::new());
            }
            dir.set(String::new());
        }
        source.set(Some(s));
    };

    let source_step = move || {
        let current = source.get();
        let gh_opt = {
            let ready = gh_ready();
            let active = current == Some(CloneSource::Gh);
            let hint = if ready {
                tf("clone.gh_as", &[("user", gh_user())])
            } else {
                t("clone.gh_unavailable")
            };
            view! {
                <button
                    class=if active { "clone-source current" } else { "clone-source" }
                    role="radio"
                    aria-checked=active.to_string()
                    disabled=!ready
                    on:click=move |_| choose(CloneSource::Gh)
                >
                    <span class="clone-source-icon"><Icon name="terminal" /></span>
                    <span class="grow">
                        <strong>"GitHub CLI (gh)"</strong>
                        <span class="muted">{hint}</span>
                    </span>
                </button>
            }
        };
        let accs = accounts
            .data
            .get()
            .unwrap_or_default()
            .into_iter()
            .map(|a| {
                let src = CloneSource::Account(a.id.clone());
                let active = current.as_ref() == Some(&src);
                let src2 = src.clone();
                view! {
                    <button
                        class=if active { "clone-source current" } else { "clone-source" }
                        role="radio"
                        aria-checked=active.to_string()
                        on:click=move |_| choose(src2.clone())
                    >
                        <ForgeLogo kind=a.kind />
                        <span class="grow">
                            <strong>{kind_label(a.kind)}</strong>
                            <span class="muted">{account_label(&a)}</span>
                        </span>
                    </button>
                }
            })
            .collect_view();
        let manual_active = current == Some(CloneSource::Manual);
        view! {
            <div class="clone-sources" role="radiogroup" aria-label=move || t("clone.source_aria")>
                {gh_opt}
                {accs}
                <button
                    class=if manual_active { "clone-source current" } else { "clone-source" }
                    role="radio"
                    aria-checked=manual_active.to_string()
                    on:click=move |_| choose(CloneSource::Manual)
                >
                    <span class="clone-source-icon"><Icon name="pencil" /></span>
                    <span class="grow">
                        <strong>{move || t("clone.manual")}</strong>
                        <span class="muted">{move || t("clone.manual_hint")}</span>
                    </span>
                </button>
            </div>
            <button
                class="btn ghost clone-manage"
                on:click=move |_| {
                    store.open_settings("integrations");
                    on_close.run(());
                }
            >
                <Icon name="plug" />
                {move || format!(" {}", t("clone.manage_accounts"))}
            </button>
        }
    };

    let repo_list = move || {
        if let Some(e) = results.error.get() {
            return view! { <Callout kind="danger">{e.message}</Callout> }.into_any();
        }
        let Some(list) = results.data.get() else {
            return view! { <div class="clone-repo-empty"><span class="spinner"></span></div> }
                .into_any();
        };
        if list.is_empty() {
            return view! { <p class="muted clone-repo-empty">{move || t("clone.no_results")}</p> }
                .into_any();
        }
        list.into_iter()
            .map(|repo| {
                let r = StoredValue::new(repo.clone());
                let is_sel = selected
                    .get_untracked()
                    .is_some_and(|s| s.clone_url == repo.clone_url);
                view! {
                    <button
                        class=if is_sel { "clone-repo current" } else { "clone-repo" }
                        on:click=move |_| pick_repo(r.get_value())
                    >
                        <span class="grow">
                            <strong>{repo.name_with_owner.clone()}</strong>
                            {repo.description.clone().map(|d| view! { <span class="muted">{d}</span> })}
                        </span>
                        <span class="clone-repo-meta">
                            {repo.language.clone().map(|l| view! { <span class="badge">{l}</span> })}
                            <span class="badge">
                                {if repo.is_private { t("github_repos.private") } else { t("github_repos.public") }}
                            </span>
                            {(!repo.updated_at.is_empty()).then(|| view! {
                                <span class="muted">{relative_time(&repo.updated_at)}</span>
                            })}
                        </span>
                    </button>
                }
            })
            .collect_view()
            .into_any()
    };

    let repo_step = move || {
        if source.get() == Some(CloneSource::Manual) {
            return view! {
                <Field
                    label=move || t("wizard.clone_url")
                    error=url_error
                    ok=Signal::derive(move || url_state.get().valid.then(|| t("wizard.clone_url_valid")))
                    help=move || t("wizard.clone_url_help")
                    html_for=url_id.get_value()
                >
                    <input
                        id=url_id.get_value()
                        class=move || if url_error.get().is_some() { "input mono invalid" } else { "input mono" }
                        prop:value=move || url.get()
                        on:input=move |e| url.set(event_target_value(&e).trim().to_string())
                        placeholder="https://github.com/usuario/repo.git"
                        autofocus
                    />
                </Field>
            }
            .into_any();
        }
        let placeholder = move || match source.get() {
            Some(CloneSource::Account(id)) => tf(
                "clone.search_in",
                &[(
                    "forge",
                    account_of(&id)
                        .map(|a| kind_label(a.kind))
                        .unwrap_or_default()
                        .into(),
                )],
            ),
            _ => tf("clone.search_in", &[("forge", "GitHub".into())]),
        };
        view! {
            <label class="project-search clone-search">
                <span class="icon"><Icon name="search" /></span>
                <input
                    class="input"
                    aria-label=move || t("clone.search_aria")
                    placeholder=placeholder
                    prop:value=move || query.get()
                    on:input=move |e| query.set(event_target_value(&e))
                    autofocus
                />
                <Show when=move || searching.get()>
                    <span class="spinner"></span>
                </Show>
            </label>
            <p class="muted clone-search-hint">{move || t("clone.search_hint")}</p>
            <div class="clone-repos">{repo_list}</div>
        }
        .into_any()
    };

    let dest_step = move || {
        view! {
            {move || selected.get().map(|r| view! {
                <div class="clone-picked">
                    <Icon name="folder" />
                    <strong class="grow">{r.name_with_owner}</strong>
                    <span class="muted mono">{move || url.get()}</span>
                </div>
            })}
            <Field label=move || t("wizard.clone_folder") html_for=parent_id.get_value()>
                <div class="row">
                    <input
                        id=parent_id.get_value()
                        class="input"
                        prop:value=move || parent.get()
                        on:input=move |e| parent.set(event_target_value(&e))
                        placeholder=move || t("wizard.clone_folder_placeholder")
                    />
                    <button class="btn" on:click=pick>
                        {move || t("wizard.choose")}
                    </button>
                </div>
            </Field>
            <Field label=move || t("wizard.clone_name") html_for=dir_id.get_value()>
                <input id=dir_id.get_value() class="input" prop:value=move || dir.get() on:input=move |e| dir.set(event_target_value(&e)) />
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
                    // F-26.15 (#206): clonar sin descargar los objetos de Git LFS.
                    <label class="toggle clone-lfs">
                        <input
                            type="checkbox"
                            prop:checked=move || lfs_objects.get()
                            on:change=move |e| lfs_objects.set(event_target_checked(&e))
                        />
                        " " {move || t("clone.lfs_objects")}
                    </label>
                    <Show when=move || !lfs_objects.get()>
                        <p class="muted clone-lfs-hint">{move || t("clone.lfs_objects_off")}</p>
                    </Show>
                    <Show when=move || source.get() == Some(CloneSource::Gh) && selected.get().is_some()>
                        <label class="toggle">
                            <input
                                type="checkbox"
                                prop:checked=move || use_ssh.get()
                                on:change=move |e| use_ssh.set(event_target_checked(&e))
                            />
                            " " {move || t("clone.use_ssh")}
                        </label>
                    </Show>
                    <CloneSparseOptions state=sparse />
                </div>
            </details>
            <CloneModeSummary state=sparse />
            <CommandPreview>{cmd}</CommandPreview>
        }
    };

    let progress_step = move || {
        view! {
            <div class="clone-progress" aria-live="polite">
                <div class="row">
                    <strong class="grow">
                        {move || match status.get() {
                            Status::Error => t("clone.failed"),
                            Status::Done => t("wizard.clone_done"),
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
        STEP_SOURCE => source_step().into_any(),
        STEP_REPO => repo_step().into_any(),
        STEP_DEST => dest_step().into_any(),
        _ => progress_step().into_any(),
    };

    view! {
        <Wizard
            title=move || t("wizard.clone_title")
            steps=vec![
                ts("clone.step_account"),
                ts("clone.step_repository"),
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
                STEP_SOURCE => step.set(STEP_REPO),
                STEP_REPO => step.set(STEP_DEST),
                STEP_DEST => start(),
                _ => start(),
            }
            next_disabled=Signal::derive(move || match step.get() {
                STEP_SOURCE => source.get().is_none(),
                STEP_REPO => !url_state.get().valid,
                STEP_DEST => !url_state.get().valid || parent.get().is_empty() || dir.get().is_empty(),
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
}
