//! F-13.6/F-01.4: «Mis repos» — lista de repositorios de GitHub y clonado con el wizard.

use arka_contract::{GhOwners, GhRepositories, GhStatus, OpenExternal, RemoteRepositoryDto};
use leptos::prelude::*;

use super::github::GhStatusCard;
use super::wizards::clone::CloneWizard;
use crate::components::ui::{Avatar, Callout, Empty};
use crate::i18n::{t, tf, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::util::{Async, format_date, relative_time, spawn, use_async};

fn open_url(url: String) {
    if url.is_empty() {
        return;
    }
    spawn(async move {
        let _ = call(OpenExternal { url }).await;
    });
}

fn visibility(repo: &RemoteRepositoryDto) -> &'static str {
    if repo.is_private {
        ts("github_repos.private")
    } else {
        ts("github_repos.public")
    }
}

fn matches(repo: &RemoteRepositoryDto, needle: &str) -> bool {
    needle.is_empty()
        || repo.name_with_owner.to_lowercase().contains(needle)
        || repo
            .description
            .as_deref()
            .unwrap_or_default()
            .to_lowercase()
            .contains(needle)
        || repo
            .language
            .as_deref()
            .unwrap_or_default()
            .to_lowercase()
            .contains(needle)
}

/// F-13.6 / #159: buscador, selector de propietario y lista de repositorios de GitHub.
///
/// Se reutiliza en «Mis repos» (acción Clonar) y en el wizard de remotos (acción Elegir).
#[component]
pub(crate) fn GitHubRepoPicker(
    search: RwSignal<String>,
    owner: RwSignal<Option<String>>,
    #[prop(into)] me: Signal<String>,
    owners: Async<Vec<String>>,
    repos: Async<Vec<RemoteRepositoryDto>>,
    #[prop(into)] on_pick: Callback<RemoteRepositoryDto>,
    #[prop(into)] pick_label: Signal<String>,
    #[prop(into)] pick_aria: Callback<String, String>,
    #[prop(into)] search_aria: Signal<String>,
    #[prop(into)] search_placeholder: Signal<String>,
    #[prop(into)] on_reload: Callback<()>,
    #[prop(optional)] action_icon: Option<&'static str>,
    #[prop(optional)] on_open: Option<Callback<RemoteRepositoryDto>>,
) -> impl IntoView {
    let search_ref = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if let Some(input) = search_ref.get() {
            let _ = input.focus();
        }
    });

    let orgs = move || {
        let me = me.get();
        owners
            .data
            .with(|o| o.clone().unwrap_or_default())
            .into_iter()
            .filter(|login| !login.eq_ignore_ascii_case(&me))
            .collect::<Vec<_>>()
    };
    let filtered = move || {
        let needle = search.get().trim().to_lowercase();
        repos
            .data
            .with(|r| r.clone().unwrap_or_default())
            .into_iter()
            .filter(|repo| matches(repo, &needle))
            .collect::<Vec<_>>()
    };
    let has_search = move || !search.get().trim().is_empty();
    let pick_first = move || {
        if let Some(repo) = filtered().into_iter().next() {
            on_pick.run(repo);
        }
    };

    view! {
        <div class="project-filters">
            <label class="project-search">
                <span class="icon"><Icon name="search" /></span>
                <input
                    node_ref=search_ref
                    class="input"
                    aria-label=move || search_aria.get()
                    placeholder=move || search_placeholder.get()
                    prop:value=move || search.get()
                    on:input=move |e| search.set(event_target_value(&e))
                    on:keydown=move |e| {
                        if e.key() == "Enter" {
                            e.prevent_default();
                            pick_first();
                        }
                    }
                />
                <Show when=has_search>
                    <button
                        class="icon-btn"
                        aria-label=move || t("github_repos.clear_search")
                        on:click=move |_| search.set(String::new())
                    >
                        <Icon name="close" />
                    </button>
                </Show>
            </label>
            <select
                class="select gh-owner-select"
                aria-label=move || t("github_repos.owner_aria")
                on:change=move |e| {
                    let value = event_target_value(&e);
                    owner.set((!value.is_empty()).then_some(value));
                }
            >
                <option value="" prop:selected=move || owner.get().is_none()>
                    {move || t("github_repos.me")}
                </option>
                {move || {
                    orgs()
                        .into_iter()
                        .map(|login| {
                            let selected = owner.get().as_deref() == Some(login.as_str());
                            view! {
                                <option value=login.clone() prop:selected=selected>
                                    {login.clone()}
                                </option>
                            }
                        })
                        .collect_view()
                }}
            </select>
            <span class="result-count muted">
                {move || {
                    let n = filtered().len();
                    tf("github_repos.count_one", &[("n", n.to_string())])
                }}
            </span>
            <button
                class="btn ghost sm"
                title=move || t("github_repos.reload_hint")
                aria-label=move || t("github_repos.refresh_aria")
                disabled=move || repos.loading.get()
                on:click=move |_| on_reload.run(())
            >
                <Icon name="refresh" /> " " {move || t("common.refresh")}
            </button>
        </div>

        {move || {
            if let Some(error) = repos.error.get() {
                return view! {
                    <Callout kind="danger">
                        <div class="row">
                            <span class="grow">{error.message}</span>
                            <button class="btn ghost sm" on:click=move |_| on_reload.run(())>
                                {move || t("common.retry")}
                            </button>
                        </div>
                    </Callout>
                }
                    .into_any();
            }
            if repos.loading.get() && repos.data.with(Option::is_none) {
                return view! {
                    <div class="empty" role="status" aria-live="polite">
                        <span class="spinner"></span>
                        <strong>{move || t("github_repos.loading")}</strong>
                    </div>
                }
                    .into_any();
            }
            let list = filtered();
            if list.is_empty() {
                return view! {
                    <Empty
                        icon="cloud"
                        title=if has_search() {
                            t("github_repos.no_match")
                        } else {
                            t("github_repos.empty")
                        }
                    >
                        {if has_search() {
                            view! {
                                <button class="btn ghost sm" on:click=move |_| search.set(String::new())>
                                    {move || t("github_repos.clear_search")}
                                </button>
                            }
                                .into_any()
                        } else {
                            view! {
                                <span>{move || t("github_repos.empty_hint")}</span>
                            }
                                .into_any()
                        }}
                    </Empty>
                }
                    .into_any();
            }
            view! {
                <div class="remote-repos">
                    {list
                        .into_iter()
                        .map(|repo| {
                            let pick = repo.clone();
                            let open = repo.clone();
                            let pick_aria_name = repo.name_with_owner.clone();
                            let pick_title = repo.name_with_owner.clone();
                            let full_aria = repo.name_with_owner.clone();
                            let full = repo.name_with_owner.clone();
                            let owner_name = repo.owner.clone();
                            let updated = format_date(&repo.updated_at);
                            let language = repo.language.clone();
                            let description = repo
                                .description
                                .clone()
                                .filter(|d| !d.trim().is_empty())
                                .unwrap_or_else(|| t("github_repos.no_description"));
                            view! {
                                <article class="remote-repo" aria-label=move || tf("github_repos.repo_aria", &[("name", full_aria.clone())])>
                                    <Avatar name=owner_name size=30 />
                                    <div class="grow remote-repo-main">
                                        <div class="row remote-repo-title">
                                            <strong class="ellipsis">{repo.name.clone()}</strong>
                                            <span class="badge">
                                                <Icon name=if repo.is_private { "lock" } else { "cloud" } />
                                                " " {visibility(&repo)}
                                            </span>
                                            {language
                                                .map(|language| {
                                                    view! {
                                                        <span class="badge language" title=move || t("github_repos.language")>
                                                            <span class="language-dot"></span>
                                                            {language}
                                                        </span>
                                                    }
                                                })}
                                        </div>
                                        <div class="muted ellipsis remote-repo-desc" title=description.clone()>
                                            {description.clone()}
                                        </div>
                                        <div class="row remote-repo-meta">
                                            <span class="muted mono ellipsis">{full.clone()}</span>
                                            <span class="muted" title=updated.clone()>
                                                {relative_time(&repo.updated_at)}
                                            </span>
                                        </div>
                                    </div>
                                    <div class="remote-repo-actions">
                                        <button
                                            class="btn sm primary"
                                            title=move || pick_title.clone()
                                            aria-label=move || pick_aria.run(pick_aria_name.clone())
                                            on:click=move |_| on_pick.run(pick.clone())
                                        >
                                            {action_icon.map(|icon| view! { <Icon name=icon /> " " })}
                                            {move || pick_label.get()}
                                        </button>
                                        {on_open.map(|on_open| {
                                            view! {
                                                <button
                                                    class="icon-btn"
                                                    title=move || t("github_repos.open_github")
                                                    aria-label=move || t("github_repos.open_github")
                                                    on:click=move |_| on_open.run(open.clone())
                                                >
                                                    <Icon name="external" />
                                                </button>
                                            }
                                        })}
                                    </div>
                                </article>
                            }
                        })
                        .collect_view()}
                </div>
            }
                .into_any()
        }}
    }
}

/// F-13.6: pestaña «Mis repos» de Proyectos.
#[component]
pub(crate) fn GitHubRepos(#[prop(into)] on_changed: Callback<()>) -> impl IntoView {
    let owner = RwSignal::new(None::<String>);
    let search = RwSignal::new(String::new());
    let tick = RwSignal::new(0u32);
    let clone_url = RwSignal::new(None::<String>);

    let status = use_async(|| call(GhStatus));
    let owners = use_async(|| call(GhOwners));
    let repos = use_async(move || {
        tick.track();
        call(GhRepositories {
            owner: owner.get(),
            limit: Some(100),
        })
    });

    let ready = move || {
        status
            .data
            .with(|s| s.as_ref().is_some_and(|s| s.installed && s.authenticated))
    };
    let retry = Callback::new(move |()| {
        status.reload();
        owners.reload();
        repos.reload();
    });
    let reload = Callback::new(move |()| {
        tick.update(|t| *t += 1);
        owners.reload();
    });
    let me = move || {
        status
            .data
            .with(|s| s.as_ref().and_then(|s| s.user.clone()))
            .unwrap_or_default()
    };
    let pick = Callback::new(move |repo: RemoteRepositoryDto| {
        clone_url.set(Some(repo.clone_url));
    });
    let open = Callback::new(move |repo: RemoteRepositoryDto| open_url(repo.url));
    let pick_aria = Callback::new(|name: String| tf("github_repos.clone_aria", &[("name", name)]));

    view! {
        <section class="gh-repos" aria-label=move || t("github_repos.aria")>
            <Show when=move || !ready()>
                <GhStatusCard
                    status=Signal::derive(move || status.data.get())
                    error=Signal::derive(move || status.error.get().map(|e| e.message))
                    on_retry=retry
                />
            </Show>

            <Show when=ready>
                <GitHubRepoPicker
                    search=search
                    owner=owner
                    me=Signal::derive(me)
                    owners=owners
                    repos=repos
                    on_pick=pick
                    pick_label=Signal::derive(|| t("github_repos.clone"))
                    pick_aria=pick_aria
                    search_aria=Signal::derive(|| t("github_repos.search_aria"))
                    search_placeholder=Signal::derive(|| t("github_repos.search_placeholder"))
                    on_reload=reload
                    action_icon="download"
                    on_open=open
                />
            </Show>

            {move || {
                clone_url
                    .get()
                    .map(|url| {
                        view! {
                            <CloneWizard
                                initial_url=url
                                on_close=move |()| {
                                    clone_url.set(None);
                                    on_changed.run(());
                                }
                            />
                        }
                    })
            }}
        </section>
    }
}
