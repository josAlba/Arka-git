//! F-08: wizards de gestión de remotos (añadir, editar y borrar).

use arka_contract::{
    AddRemote, GhOwners, GhRepositories, GhStatus, RemoteDto, RemoteRepositoryDto,
    RemoteValidationDto, RemoveRemote, RenameRemote, SetRemoteUrl, ValidateRemote,
};
use leptos::prelude::*;

use crate::components::ui::{Avatar, Callout, CommandPreview, Field, Wizard};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::remote_helpers::{default_remote_name, find_duplicate};
use crate::screens::github_repos::GitHubRepoPicker;
use crate::store::{RepoView, Store};
use crate::util::{spawn, use_async};

fn remote_validation(
    name: RwSignal<String>,
    url: RwSignal<String>,
    push: RwSignal<String>,
) -> (RwSignal<RemoteValidationDto>, RwSignal<Option<String>>) {
    let validation = RwSignal::new(RemoteValidationDto::default());
    let push_error = RwSignal::new(None::<String>);
    Effect::new(move |_| {
        let n = name.get();
        let u = url.get();
        let p = push.get();
        if n.trim().is_empty() || u.trim().is_empty() {
            validation.set(RemoteValidationDto::default());
            push_error.set(None);
            return;
        }
        spawn(async move {
            if let Ok(v) = call(ValidateRemote {
                name: n.clone(),
                url: u.clone(),
            })
            .await
            {
                validation.try_set(v);
            }
            let p = p.trim().to_string();
            if p.is_empty() || p == u.trim() {
                push_error.try_set(None);
            } else if let Ok(v) = call(ValidateRemote {
                name: "origin".into(),
                url: p,
            })
            .await
            {
                push_error.try_set(v.url_error);
            }
        });
    });
    (validation, push_error)
}

fn command_add(name: &str, url: &str, push: &str) -> String {
    let mut out = format!("git remote add {name} {url}");
    let push = push.trim();
    if !push.is_empty() && push != url.trim() {
        out.push_str(&format!("\ngit remote set-url --push {name} {push}"));
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceMode {
    Manual,
    GitHub,
}

/// Añadir un remoto: nombre + URL(s) → resumen con comando equivalente.
#[component]
pub fn RemoteAddWizard(
    repo: String,
    #[prop(into)] remotes: Signal<Vec<RemoteDto>>,
    #[prop(into)] on_edit: Callback<RemoteDto>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let name = RwSignal::new(String::new());
    let url = RwSignal::new(String::new());
    let push = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let mode = RwSignal::new(SourceMode::Manual);
    let picker_open = RwSignal::new(false);
    let picker_search = RwSignal::new(String::new());
    let picker_owner = RwSignal::new(None::<String>);
    let selected_repo = RwSignal::new(None::<RemoteRepositoryDto>);
    let (validation, push_error) = remote_validation(name, url, push);

    let gh_status = use_async(|| call(GhStatus));
    let gh_ready = move || {
        gh_status
            .data
            .get()
            .is_some_and(|status| status.installed && status.authenticated)
    };
    let gh_loading = move || gh_status.data.get().is_none() && gh_status.error.get().is_none();
    let gh_me = move || {
        gh_status
            .data
            .with(|status| status.as_ref().and_then(|s| s.user.clone()))
            .unwrap_or_default()
    };
    let gh_owners = use_async(move || {
        let ready = gh_ready();
        async move {
            if !ready {
                return Ok(Vec::<String>::new());
            }
            call(GhOwners).await
        }
    });
    let repos_tick = RwSignal::new(0u32);
    let gh_repos = use_async(move || {
        let ready = gh_ready();
        repos_tick.track();
        let owner = picker_owner.get();
        async move {
            if !ready {
                return Ok(Vec::<RemoteRepositoryDto>::new());
            }
            call(GhRepositories {
                owner,
                limit: Some(100),
            })
            .await
        }
    });
    let gh_reload = Callback::new(move |()| {
        repos_tick.update(|tick| *tick += 1);
        gh_owners.reload();
    });

    let duplicate = Signal::derive(move || {
        let value = url.get();
        find_duplicate(&remotes.get(), &value).cloned()
    });
    let name_duplicate = Signal::derive(move || {
        let wanted = name.get().trim().to_string();
        if wanted.is_empty() {
            return None;
        }
        remotes
            .get()
            .into_iter()
            .find(|remote| remote.name.eq_ignore_ascii_case(&wanted))
            .map(|remote| remote.name)
    });

    let pick_repo = Callback::new(move |repo: RemoteRepositoryDto| {
        let existing = remotes.get_untracked();
        name.set(default_remote_name(&existing, &repo.name));
        url.set(repo.clone_url.clone());
        push.set(repo.clone_url.clone());
        selected_repo.set(Some(repo));
        picker_open.set(false);
    });
    let pick_aria = Callback::new(|name: String| tf("wizard.remote_pick_aria", &[("name", name)]));

    let go_github = move |_| {
        store.set_view(&path.get_value(), RepoView::GitHub);
        on_close.run(());
    };

    let command = move || command_add(&name.get(), &url.get(), &push.get());
    let can_next = move || {
        step.get() == 1
            || (validation.get().valid
                && push_error.get().is_none()
                && !name.get().trim().is_empty()
                && !url.get().trim().is_empty()
                && duplicate.get().is_none()
                && name_duplicate.get().is_none())
    };

    let execute = move || {
        if duplicate.get_untracked().is_some() || name_duplicate.get_untracked().is_some() {
            return;
        }
        busy.set(true);
        let repo = path.get_value();
        let n = name.get_untracked().trim().to_string();
        let u = url.get_untracked().trim().to_string();
        let p = push.get_untracked().trim().to_string();
        spawn(async move {
            match call(AddRemote {
                repo,
                name: n.clone(),
                url: u,
                push_url: (!p.is_empty()).then_some(p),
            })
            .await
            {
                Ok(()) => {
                    store.success(tf("wizard.remote_added", &[("name", n.clone())]), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("wizard.remote_add_failed")),
            }
            busy.try_set(false);
        });
    };

    let gh_notice = move || {
        if gh_loading() {
            return view! {
                <div class="remote-gh-notice" role="status" aria-live="polite">
                    <span class="spinner"></span>
                    <span class="grow">{move || t("wizard.remote_gh_loading")}</span>
                </div>
            }
            .into_any();
        }
        let message = if let Some(error) = gh_status.error.get() {
            format!("{} {}", t("wizard.remote_gh_unavailable"), error.message)
        } else {
            match gh_status.data.get() {
                Some(status) if !status.installed => t("wizard.remote_gh_missing"),
                Some(status) if !status.authenticated => t("wizard.remote_gh_no_session"),
                _ => t("wizard.remote_gh_unavailable"),
            }
        };
        view! {
            <Callout kind="warn">
                <div class="remote-gh-notice">
                    <span class="grow">{message}</span>
                    <button class="btn ghost sm" on:click=move |_| gh_status.reload()>
                        <Icon name="refresh" /> " " {move || t("common.retry")}
                    </button>
                    <button class="btn ghost sm" on:click=go_github>
                        <Icon name="external" /> " " {move || t("wizard.remote_gh_open")}
                    </button>
                </div>
            </Callout>
        }
        .into_any()
    };

    let first = move || {
        view! {
            <Show when=gh_ready fallback=gh_notice>
                <div class="remote-source" role="group" aria-label=move || t("wizard.remote_source_aria")>
                    <button
                        class=move || if mode.get() == SourceMode::Manual { "remote-source-btn active" } else { "remote-source-btn" }
                        aria-pressed=move || (mode.get() == SourceMode::Manual).to_string()
                        on:click=move |_| {
                            mode.set(SourceMode::Manual);
                            picker_open.set(false);
                        }
                    >
                        {move || t("wizard.remote_mode_manual")}
                    </button>
                    <button
                        class=move || if mode.get() == SourceMode::GitHub { "remote-source-btn active" } else { "remote-source-btn" }
                        aria-pressed=move || (mode.get() == SourceMode::GitHub).to_string()
                        on:click=move |_| {
                            mode.set(SourceMode::GitHub);
                            picker_open.set(true);
                        }
                    >
                        <Icon name="cloud" /> " " {move || t("wizard.remote_mode_github")}
                    </button>
                </div>
            </Show>

            {move || {
                (mode.get() == SourceMode::GitHub && picker_open.get())
                    .then(|| {
                        view! {
                            <div class="remote-picker">
                                <div class="remote-picker-head">
                                    <strong>{move || t("wizard.remote_pick_title")}</strong>
                                    <button
                                        class="btn ghost sm"
                                        on:click=move |_| picker_open.set(false)
                                    >
                                        {move || t("common.close")}
                                    </button>
                                </div>
                                <GitHubRepoPicker
                                    search=picker_search
                                    owner=picker_owner
                                    me=Signal::derive(gh_me)
                                    owners=gh_owners
                                    repos=gh_repos
                                    on_pick=pick_repo
                                    pick_label=Signal::derive(|| t("wizard.remote_pick_action"))
                                    pick_aria=pick_aria
                                    search_aria=Signal::derive(|| t("wizard.remote_pick_search_aria"))
                                    search_placeholder=Signal::derive(|| t("wizard.remote_pick_search_placeholder"))
                                    on_reload=gh_reload
                                    action_icon="check"
                                />
                            </div>
                        }
                    })
            }}

            {move || {
                if mode.get() != SourceMode::GitHub {
                    return ().into_any();
                }
                selected_repo
                    .get()
                    .map(|repo| {
                        let full = repo.name_with_owner.clone();
                        let clone_url = repo.clone_url.clone();
                        let visibility = if repo.is_private {
                            t("github_repos.private")
                        } else {
                            t("github_repos.public")
                        };
                        view! {
                            <div class="remote-picked" role="status" aria-live="polite">
                                <Avatar name=repo.owner.clone() size=28 />
                                <div class="grow remote-picked-main">
                                    <div class="row remote-repo-title">
                                        <strong>{full}</strong>
                                        <span class="badge">
                                            <Icon name=if repo.is_private { "lock" } else { "cloud" } />
                                            " " {visibility}
                                        </span>
                                    </div>
                                    <span class="muted mono ellipsis">{clone_url}</span>
                                </div>
                                <button
                                    class="btn ghost sm"
                                    aria-label=move || t("wizard.remote_pick_another_aria")
                                    on:click=move |_| picker_open.set(true)
                                >
                                    {move || t("wizard.remote_pick_another")}
                                </button>
                            </div>
                        }
                    })
                    .into_any()
            }}

            <Field
                label=move || t("wizard.remote_name")
                help=move || t("wizard.remote_name_help")
                error=Signal::derive(move || {
                    validation
                        .get()
                        .name_error
                        .or_else(|| {
                            name_duplicate
                                .get()
                                .map(|name| tf("wizard.remote_duplicate_name", &[("name", name)]))
                        })
                })
            >
                <input
                    class="input mono"
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                    placeholder="origin"
                    autofocus
                    aria-label=move || t("wizard.remote_name")
                />
            </Field>
            <Field
                label=move || t("wizard.remote_fetch_url")
                help=move || t("wizard.remote_fetch_help")
                error=Signal::derive(move || validation.get().url_error)
            >
                <input
                    class="input mono"
                    prop:value=move || url.get()
                    on:input=move |e| url.set(event_target_value(&e))
                    placeholder="https://github.com/usuario/repo.git"
                    aria-label=move || t("wizard.remote_fetch_url")
                />
            </Field>
            <Field
                label=move || t("wizard.remote_push_url")
                help=move || t("wizard.remote_push_help")
                error=push_error
            >
                <input
                    class="input mono"
                    prop:value=move || push.get()
                    on:input=move |e| push.set(event_target_value(&e))
                    placeholder="git@github.com:usuario/repo.git"
                    aria-label=move || t("wizard.remote_push_url")
                />
            </Field>

            {move || {
                duplicate
                    .get()
                    .map(|remote| {
                        let name = remote.name.clone();
                        view! {
                            <Callout kind="danger">
                                <div class="remote-gh-notice">
                                    <div class="grow">
                                        <strong>
                                            {tf("wizard.remote_duplicate_url", &[("name", name.clone())])}
                                        </strong>
                                        <div class="muted">
                                            {move || t("wizard.remote_duplicate_url_hint")}
                                        </div>
                                    </div>
                                    <button
                                        class="btn ghost sm"
                                        on:click=move |_| {
                                            on_edit.run(remote.clone());
                                            on_close.run(());
                                        }
                                    >
                                        <Icon name="pencil" /> " " {move || t("wizard.remote_edit_duplicate")}
                                    </button>
                                </div>
                            </Callout>
                        }
                    })
            }}

            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    let second = move || {
        view! {
            <ul class="summary-list">
                <li>{move || t("wizard.remote_summary_name")} <span class="mono">{move || name.get()}</span></li>
                <li>{move || t("wizard.remote_summary_fetch")} <span class="mono">{move || url.get()}</span></li>
                <li>
                    {move || t("wizard.remote_summary_push")}
                    <span class="mono">
                        {move || {
                            let p = push.get();
                            if p.trim().is_empty() { url.get() } else { p }
                        }}
                    </span>
                </li>
                {move || {
                    selected_repo
                        .get()
                        .filter(|_| mode.get() == SourceMode::GitHub)
                        .map(|repo| {
                            view! {
                                <li>
                                    {move || t("wizard.remote_summary_github")}
                                    <span class="mono">{repo.name_with_owner}</span>
                                </li>
                            }
                        })
                }}
            </ul>
            <Callout kind="info">
                {move || t("wizard.remote_save_hint")}
            </Callout>
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    view! {
        <Wizard
            title=move || t("wizard.remote_title")
            steps=vec![ts("wizard.step_data"), ts("wizard.step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    step.set(1);
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || !can_next())
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("wizard.review") } else { t("wizard.remote_title") })
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || if step.get() == 0 { first() } else { second() }}
        </Wizard>
    }
}

/// Editar nombre y URLs de un remoto existente.
#[component]
pub fn RemoteEditWizard(
    repo: String,
    remote: RemoteDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let original = StoredValue::new(remote);
    let step = RwSignal::new(0usize);
    let name = RwSignal::new(original.get_value().name.clone());
    let url = RwSignal::new(original.get_value().fetch_url.clone());
    let push = RwSignal::new(original.get_value().push_url.clone());
    let busy = RwSignal::new(false);
    let (validation, push_error) = remote_validation(name, url, push);

    let changed = move || {
        let o = original.get_value();
        name.get().trim() != o.name
            || url.get().trim() != o.fetch_url
            || push.get().trim() != o.push_url
    };
    let command = move || {
        let o = original.get_value();
        let mut lines = Vec::new();
        if name.get().trim() != o.name {
            lines.push(format!(
                "git remote rename {} {}",
                o.name,
                name.get().trim()
            ));
        }
        if url.get().trim() != o.fetch_url || push.get().trim() != o.push_url {
            lines.push(format!(
                "git remote set-url {} {}",
                name.get().trim(),
                url.get().trim()
            ));
            let p = push.get().trim().to_string();
            if p.is_empty() || p != url.get().trim() {
                let target = if p.is_empty() {
                    url.get().trim().to_string()
                } else {
                    p
                };
                lines.push(format!(
                    "git remote set-url --push {} {}",
                    name.get().trim(),
                    target
                ));
            }
        }
        if lines.is_empty() {
            "git remote -v".into()
        } else {
            lines.join("\n")
        }
    };
    let can_next = move || {
        step.get() == 1
            || (validation.get().valid
                && push_error.get().is_none()
                && changed()
                && !name.get().trim().is_empty()
                && !url.get().trim().is_empty())
    };

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let o = original.get_value();
        let n = name.get_untracked().trim().to_string();
        let u = url.get_untracked().trim().to_string();
        let p = push.get_untracked().trim().to_string();
        spawn(async move {
            let renamed = n != o.name;
            if renamed
                && let Err(e) = call(RenameRemote {
                    repo: repo.clone(),
                    from: o.name.clone(),
                    to: n.clone(),
                })
                .await
            {
                store.report(&e, &t("wizard.remote_rename_failed"));
                busy.try_set(false);
                return;
            }
            if (u != o.fetch_url || p != o.push_url)
                && let Err(e) = call(SetRemoteUrl {
                    repo,
                    name: n.clone(),
                    fetch_url: u,
                    push_url: (!p.is_empty()).then_some(p),
                })
                .await
            {
                store.report(&e, &t("wizard.remote_url_failed"));
                busy.try_set(false);
                return;
            }
            store.success(tf("wizard.remote_updated", &[("name", n.clone())]), None);
            on_done.try_run(());
            on_close.try_run(());
            busy.try_set(false);
        });
    };

    let first = move || {
        view! {
            <Field
                label=move || t("wizard.remote_name")
                error=Signal::derive(move || validation.get().name_error)
            >
                <input
                    class="input mono"
                    prop:value=move || name.get()
                    on:input=move |e| name.set(event_target_value(&e))
                    aria-label=move || t("wizard.remote_name")
                />
            </Field>
            <Field
                label=move || t("wizard.remote_fetch_url")
                error=Signal::derive(move || validation.get().url_error)
            >
                <input
                    class="input mono"
                    prop:value=move || url.get()
                    on:input=move |e| url.set(event_target_value(&e))
                    aria-label=move || t("wizard.remote_fetch_url")
                />
            </Field>
            <Field
                label=move || t("wizard.remote_edit_push")
                help=move || t("wizard.remote_edit_push_help")
                error=push_error
            >
                <input
                    class="input mono"
                    prop:value=move || push.get()
                    on:input=move |e| push.set(event_target_value(&e))
                    aria-label=move || t("wizard.remote_push_url")
                />
            </Field>
            {move || (!changed()).then(|| view! {
                <Callout kind="info">{move || t("wizard.remote_nothing_changed")}</Callout>
            })}
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    let second = move || {
        view! {
            <ul class="summary-list">
                <li>{move || t("wizard.remote_summary_name")} <span class="mono">{move || name.get()}</span></li>
                <li>{move || t("wizard.remote_summary_fetch")} <span class="mono">{move || url.get()}</span></li>
                <li>{move || t("wizard.remote_summary_push")} <span class="mono">{move || push.get()}</span></li>
            </ul>
            <Callout kind="info">
                {move || t("wizard.remote_rename_hint")}
            </Callout>
            <CommandPreview>{command}</CommandPreview>
        }
        .into_any()
    };

    view! {
        <Wizard
            title=move || tf("wizard.remote_edit_title", &[("name", original.get_value().name)])
            steps=vec![ts("wizard.step_data"), ts("wizard.step_summary")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    step.set(1);
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || !can_next())
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("wizard.review") } else { t("wizard.remote_save_changes") })
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || if step.get() == 0 { first() } else { second() }}
        </Wizard>
    }
}

/// Borrar un remoto: aviso de qué desaparece y confirmación escribiendo su nombre.
#[component]
pub fn RemoteDeleteWizard(
    repo: String,
    remote: RemoteDto,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let remote = StoredValue::new(remote);
    let step = RwSignal::new(0usize);
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);

    let name = move || remote.get_value().name.clone();
    let confirm_ok = move || typed.get().trim() == name();
    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let n = name();
        spawn(async move {
            match call(RemoveRemote {
                repo,
                name: n.clone(),
            })
            .await
            {
                Ok(()) => {
                    store.success(tf("wizard.remote_deleted", &[("name", n.clone())]), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("wizard.remote_delete_failed")),
            }
            busy.try_set(false);
        });
    };

    let first = move || {
        view! {
            <ul class="summary-list">
                <li>{move || t("wizard.remote_summary_remote")} <strong>{name()}</strong></li>
                <li>{move || t("wizard.remote_summary_fetch")} <span class="mono">{remote.get_value().fetch_url}</span></li>
                <li>{move || t("wizard.remote_summary_push")} <span class="mono">{remote.get_value().push_url}</span></li>
            </ul>
            <Callout kind="danger">
                <strong>{move || t("wizard.remote_delete_config")}</strong>
                {move || t("wizard.remote_delete_config_hint")}
            </Callout>
            <CommandPreview>{format!("git remote remove {}", name())}</CommandPreview>
        }
        .into_any()
    };

    let second = move || {
        view! {
            <Callout kind="danger">
                {move || t("wizard.remote_delete_undo")}
            </Callout>
            <CommandPreview>{format!("git remote remove {}", name())}</CommandPreview>
            <Field label=move || tf("wizard.remote_delete_confirm", &[("name", name())])>
                <input
                    class="input mono"
                    prop:value=move || typed.get()
                    on:input=move |e| typed.set(event_target_value(&e))
                    autofocus
                    aria-label=move || t("wizard.remote_delete_confirm_aria")
                />
            </Field>
        }
        .into_any()
    };

    view! {
        <Wizard
            title=move || tf("wizard.remote_delete_title", &[("name", name())])
            steps=vec![ts("wizard.step_review"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    step.set(1);
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || step.get() == 1 && !confirm_ok())
            next_danger=Signal::derive(move || step.get() == 1)
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("wizard.review") } else { t("wizard.remote_delete_action") })
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || if step.get() == 0 { first() } else { second() }}
        </Wizard>
    }
}
