//! F-26.4–F-26.6: wizards de submódulos (añadir, quitar y actualizar al remoto).
//!
//! Ninguno hace commit: el cambio queda preparado en el superproyecto para revisarlo en Cambios.

use arka_contract::{
    AddSubmodule, RemoveSubmodule, SubmoduleAddPreviewDto, SubmoduleRemotePreviewDto,
    SubmoduleRemovePreviewDto, UpdateSubmoduleRemote, VcSubmoduleAddPreview,
    VcSubmoduleRemotePreview, VcSubmoduleRemovePreview,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Toggle, Wizard};
use crate::format::default_submodule_path;
use crate::i18n::{t, tf, ts};
use crate::ipc::{call, stream};
use crate::store::Store;
use crate::util::{spawn, use_async};

/// F-26.4: añadir un submódulo (`git submodule add`) con el destino validado.
#[component]
pub fn AddSubmoduleWizard(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let url = RwSignal::new(String::new());
    let path = RwSignal::new(String::new());
    let path_touched = RwSignal::new(false);
    let branch = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let progress = RwSignal::new(String::new());
    let preview = RwSignal::new(None::<SubmoduleAddPreviewDto>);
    let error = RwSignal::new(None::<String>);

    // La ruta se propone a partir de la URL hasta que el usuario la toca.
    Effect::new(move |_| {
        let u = url.get();
        if !path_touched.get_untracked() {
            path.set(default_submodule_path(&u));
        }
    });

    let review = move || {
        error.set(None);
        let msg = VcSubmoduleAddPreview {
            repo: repo.get_value(),
            url: url.get_untracked(),
            path: path.get_untracked(),
            branch: Some(branch.get_untracked()).filter(|b| !b.trim().is_empty()),
        };
        spawn(async move {
            match call(msg).await {
                Ok(p) => {
                    preview.try_set(Some(p));
                    step.try_set(1);
                }
                Err(e) => {
                    error.try_set(Some(e.message));
                }
            }
        });
    };

    let execute = move || {
        let Some(p) = preview.get_untracked() else {
            return;
        };
        busy.set(true);
        progress.set(String::new());
        let msg = AddSubmodule {
            repo: repo.get_value(),
            url: p.url.clone(),
            path: p.path.clone(),
            branch: p.branch.clone(),
        };
        spawn(async move {
            let (fut, _cancel) = stream(msg, move |line| {
                progress.try_set(line);
            });
            match fut.await {
                Ok(()) => {
                    store.success(tf("submodules.added", &[("path", p.path.clone())]), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("submodules.add_failed")),
            }
            busy.try_set(false);
        });
    };

    let can_review = move || !url.get().trim().is_empty() && !path.get().trim().is_empty();
    let exists = move || preview.with(|p| p.as_ref().is_some_and(|p| p.exists));

    view! {
        <Wizard
            title=Signal::derive(|| t("submodules.add_title"))
            steps=vec![ts("wizard.step_data"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| if step.get_untracked() == 0 { review() } else { execute() }
            next_disabled=Signal::derive(move || {
                if step.get() == 0 { !can_review() } else { exists() }
            })
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("common.review") } else { t("submodules.add_confirm") })
            })
            busy=Signal::derive(move || busy.get())
        >
            <Show
                when=move || step.get() == 0
                fallback=move || {
                    let p = preview.get().unwrap_or_default();
                    view! {
                        <div class="submodule-wizard">
                            <p>{tf("submodules.add_summary", &[("path", p.path.clone()), ("url", p.url.clone())])}</p>
                            <CommandPreview>{p.command.clone()}</CommandPreview>
                            {if p.exists {
                                view! { <Callout kind="danger">{move || t("submodules.add_exists")}</Callout> }.into_any()
                            } else {
                                view! { <Callout kind="info">{move || t("submodules.add_no_commit")}</Callout> }.into_any()
                            }}
                            <Show when=move || busy.get() && !progress.get().is_empty()>
                                <div class="muted mono submodules-progress" role="status">{move || progress.get()}</div>
                            </Show>
                        </div>
                    }
                }
            >
                <div class="submodule-wizard">
                    <Field label=move || t("submodules.add_url")>
                        <input
                            class="input mono"
                            aria-label=move || t("submodules.add_url")
                            placeholder="https://github.com/org/lib.git"
                            prop:value=move || url.get()
                            on:input=move |e| url.set(event_target_value(&e))
                        />
                    </Field>
                    <Field label=move || t("submodules.add_path") help=move || t("submodules.add_path_help")>
                        <input
                            class="input mono"
                            aria-label=move || t("submodules.add_path")
                            prop:value=move || path.get()
                            on:input=move |e| {
                                path_touched.set(true);
                                path.set(event_target_value(&e));
                            }
                        />
                    </Field>
                    <Field label=move || t("submodules.add_branch") help=move || t("submodules.add_branch_help")>
                        <input
                            class="input mono"
                            aria-label=move || t("submodules.add_branch")
                            prop:value=move || branch.get()
                            on:input=move |e| branch.set(event_target_value(&e))
                        />
                    </Field>
                    {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
                </div>
            </Show>
        </Wizard>
    }
}

/// F-26.5: quitar un submódulo con resumen de comandos y confirmación escrita (su ruta).
#[component]
pub fn RemoveSubmoduleWizard(
    repo: String,
    path: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let path = StoredValue::new(path);
    let step = RwSignal::new(0usize);
    let keep_files = RwSignal::new(false);
    let keep_gitmodules = RwSignal::new(false);
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let preview = use_async(move || {
        call(VcSubmoduleRemovePreview {
            repo: repo.get_value(),
            path: path.get_value(),
            keep_files: keep_files.get(),
            keep_gitmodules: keep_gitmodules.get(),
        })
    });
    let confirmed = move || typed.get().trim() == path.get_value();

    let execute = move || {
        busy.set(true);
        let msg = RemoveSubmodule {
            repo: repo.get_value(),
            path: path.get_value(),
            keep_files: keep_files.get_untracked(),
            keep_gitmodules: keep_gitmodules.get_untracked(),
            confirm: typed.get_untracked().trim().to_string(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(
                        tf(
                            "submodules.removed",
                            &[("path", path.try_get_value().unwrap_or_default())],
                        ),
                        None,
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("submodules.remove_failed")),
            }
            busy.try_set(false);
        });
    };

    let commands = move || {
        preview.data.with(|p: &Option<SubmoduleRemovePreviewDto>| {
            p.as_ref()
                .map(|p| p.commands.join("\n"))
                .unwrap_or_default()
        })
    };

    view! {
        <Wizard
            title=Signal::derive(|| t("submodules.remove_title"))
            steps=vec![ts("wizard.step_options"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| if step.get_untracked() == 0 { step.set(1) } else { execute() }
            next_disabled=Signal::derive(move || {
                if step.get() == 0 { preview.data.with(Option::is_none) } else { !confirmed() }
            })
            next_danger=Signal::derive(move || step.get() == 1)
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("common.review") } else { t("submodules.remove_confirm") })
            })
            busy=Signal::derive(move || busy.get())
        >
            <div class="submodule-wizard">
                <p class="mono">{path.get_value()}</p>
                <Show
                    when=move || step.get() == 0
                    fallback=move || {
                        view! {
                            <CommandPreview>{commands}</CommandPreview>
                            <Callout kind="danger">
                                {move || tf("submodules.remove_type", &[("path", path.get_value())])}
                            </Callout>
                            <input
                                class="input mono submodule-remove-input"
                                aria-label=move || t("submodules.remove_type_label")
                                prop:value=move || typed.get()
                                on:input=move |e| typed.set(event_target_value(&e))
                            />
                        }
                    }
                >
                    <Toggle
                        checked=keep_files
                        on_change=move |v| keep_files.set(v)
                        label=move || t("submodules.remove_keep_files")
                    />
                    <p class="muted submodule-hint">
                        {move || {
                            if keep_files.get() {
                                t("submodules.remove_keep_files_on")
                            } else {
                                t("submodules.remove_keep_files_off")
                            }
                        }}
                    </p>
                    <Toggle
                        checked=keep_gitmodules
                        on_change=move |v| keep_gitmodules.set(v)
                        label=move || t("submodules.remove_keep_gitmodules")
                    />
                    <p class="muted submodule-hint">{move || t("submodules.remove_no_commit")}</p>
                    {move || preview.error.get().map(|e| view! { <Callout kind="danger">{e.message}</Callout> })}
                    <CommandPreview>{commands}</CommandPreview>
                </Show>
            </div>
        </Wizard>
    }
}

/// F-26.6: actualizar el commit fijado al HEAD de la rama remota, con vista previa del rango.
#[component]
pub fn SubmoduleRemoteWizard(
    repo: String,
    path: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let path = StoredValue::new(path);
    let busy = RwSignal::new(false);
    let progress = RwSignal::new(String::new());
    let preview = use_async(move || {
        call(VcSubmoduleRemotePreview {
            repo: repo.get_value(),
            path: path.get_value(),
        })
    });
    let nothing = move || {
        preview.data.with(|p: &Option<SubmoduleRemotePreviewDto>| {
            p.as_ref().is_none_or(|p| p.commits.is_empty())
        })
    };

    let execute = move || {
        busy.set(true);
        progress.set(String::new());
        let msg = UpdateSubmoduleRemote {
            repo: repo.get_value(),
            path: path.get_value(),
        };
        spawn(async move {
            let (fut, _cancel) = stream(msg, move |line| {
                progress.try_set(line);
            });
            match fut.await {
                Ok(()) => {
                    store.success(
                        tf(
                            "submodules.remote_done",
                            &[("path", path.try_get_value().unwrap_or_default())],
                        ),
                        None,
                    );
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("submodules.remote_failed")),
            }
            busy.try_set(false);
        });
    };

    let body = move || {
        let error = preview
            .error
            .get()
            .map(|e| view! { <Callout kind="danger">{e.message}</Callout> });
        let content = preview.data.get().map(|p| {
            let short = |h: &Option<String>| {
                h.as_deref()
                    .map(|h| h.chars().take(7).collect::<String>())
                    .unwrap_or_else(|| "—".into())
            };
            let range = tf(
                "submodules.remote_range",
                &[
                    ("from", short(&p.from)),
                    ("to", short(&p.to)),
                    ("upstream", p.upstream.clone()),
                ],
            );
            let count = p.commits.len();
            view! {
                <p>{range}</p>
                <p class="muted submodule-hint">{move || t("submodules.remote_hint")}</p>
                {if count == 0 {
                    view! { <Callout kind="info">{move || t("submodules.remote_up_to_date")}</Callout> }.into_any()
                } else {
                    view! {
                        <ul class="submodule-range" aria-label=move || t("submodules.remote_commits")>
                            {p.commits
                                .iter()
                                .map(|c| {
                                    view! {
                                        <li>
                                            <span class="mono reflog-hash">{c.short_hash.clone()}</span>
                                            " "
                                            <span class="ellipsis">{c.summary.clone()}</span>
                                        </li>
                                    }
                                })
                                .collect_view()}
                        </ul>
                    }
                        .into_any()
                }}
                {p.more.then(|| view! { <p class="muted">{move || t("submodules.remote_more")}</p> })}
                <CommandPreview>{p.command.clone()}</CommandPreview>
                <Callout kind="info">{move || t("submodules.add_no_commit")}</Callout>
            }
        });
        view! {
            {error}
            {content}
            <Show when=move || busy.get() && !progress.get().is_empty()>
                <div class="muted mono submodules-progress" role="status">{move || progress.get()}</div>
            </Show>
        }
    };

    view! {
        <Wizard
            title=Signal::derive(move || tf("submodules.remote_title", &[("path", path.get_value())]))
            steps=vec![ts("wizard.step_preview")]
            step=Signal::derive(|| 0usize)
            on_close=on_close
            on_next=move |()| execute()
            next_disabled=Signal::derive(move || nothing() || busy.get())
            next_label=Signal::derive(move || Some(t("submodules.remote_confirm")))
            busy=Signal::derive(move || busy.get())
        >
            <div class="submodule-wizard">{body}</div>
        </Wizard>
    }
}
