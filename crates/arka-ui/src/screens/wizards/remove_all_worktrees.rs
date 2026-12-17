//! F-16.8: wizard «Borrar todos los worktrees» del panel Salud (resumen → confirmación escrita).

use arka_contract::{RemoveAllWorktrees, VcWorktrees};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Toggle, Wizard};
use crate::i18n::{t, tf, ts};
use crate::ipc::{call, stream};
use crate::store::Store;
use crate::terminal;
use crate::util::{spawn, use_async};
use crate::worktree_cleanup::{
    SkipReason, active_was_removed, confirm_name, needs_force, secondary, skip_reason,
};

/// `repo` es siempre el repositorio base (worktree principal), aunque haya otro worktree activo:
/// las terminales se guardan con esa clave y el principal nunca se borra.
#[component]
pub fn RemoveAllWorktreesWizard(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let force = RwSignal::new(false);
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let finished = RwSignal::new(false);
    let log = RwSignal::new(Vec::<String>::new());
    let error = RwSignal::new(None::<String>);

    let list = use_async(move || {
        call(VcWorktrees {
            repo: path.get_value(),
        })
    });
    let items = Signal::derive(move || {
        list.data
            .with(|l| l.as_deref().map(secondary).unwrap_or_default())
    });
    let to_remove = move || {
        let f = force.get();
        items.with(|ws| ws.iter().filter(|w| skip_reason(w, f).is_none()).count())
    };
    let any_needs_force = move || items.with(|ws| ws.iter().any(needs_force));
    let name = move || confirm_name(&path.get_value());

    let run = move || {
        busy.set(true);
        log.set(Vec::new());
        error.set(None);
        let repo = path.get_value();
        let f = force.get_untracked();
        let targets: Vec<String> = items
            .get_untracked()
            .into_iter()
            .filter(|w| skip_reason(w, f).is_none())
            .map(|w| w.path)
            .collect();
        spawn(async move {
            // F-18.6: cerrar antes sus terminales; un shell abierto bloquea el borrado en Windows.
            // Solo las de `targets` (filtrados con `skip_reason`): los omitidos conservan las suyas.
            for wt in &targets {
                terminal::close_worktree(store, &repo, wt).await;
            }
            let msg = RemoveAllWorktrees {
                repo: repo.clone(),
                paths: targets.clone(),
                force: f,
            };
            let (fut, _cancel) = stream(msg, move |line| {
                log.try_update(|l| l.push(line));
            });
            let result = fut.await;
            // Si el worktree activo se ha borrado, se vuelve al principal (como en F-16.3).
            let active = store.repo(&repo).worktree.try_get_untracked().flatten();
            let gone = match call(VcWorktrees { repo: repo.clone() }).await {
                Ok(remaining) => active_was_removed(active.as_deref(), &remaining),
                Err(_) => result.is_ok() && active.as_ref().is_some_and(|a| targets.contains(a)),
            };
            if gone {
                store.set_worktree(&repo, None);
            }
            match result {
                Ok(()) => {
                    store.success(t("health.remove_all_done"), None);
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => {
                    error.try_set(Some(e.message.clone()));
                    store.report(&e, &t("health.remove_all_failed"));
                    on_done.try_run(());
                    finished.try_set(true);
                }
            }
            busy.try_set(false);
        });
    };

    let next = Callback::new(move |()| {
        if finished.get_untracked() {
            on_close.run(());
        } else if step.get_untracked() == 0 {
            typed.set(String::new());
            step.set(1);
        } else {
            run();
        }
    });
    let next_disabled = Signal::derive(move || {
        if finished.get() {
            return false;
        }
        if step.get() == 0 {
            list.data.with(Option::is_none) || to_remove() == 0
        } else {
            typed.get().trim() != name()
        }
    });
    let next_label = Signal::derive(move || {
        if finished.get() {
            t("common.close")
        } else if step.get() == 0 {
            t("common.next")
        } else {
            tf(
                "health.remove_all_button",
                &[("n", to_remove().to_string())],
            )
        }
    });

    let summary = move || {
        if let Some(e) = list.error.get() {
            return view! { <Callout kind="danger">{e.message}</Callout> }.into_any();
        }
        if list.data.with(Option::is_none) {
            return view! {
                <div class="muted row"><span class="spinner"></span></div>
            }
            .into_any();
        }
        let f = force.get();
        view! {
            <p>{move || t("health.remove_all_hint")}</p>
            <ul class="summary-list remove-all-list" aria-label=move || t("health.remove_all_title")>
                {items
                    .get()
                    .into_iter()
                    .map(|w| {
                        let reason = skip_reason(&w, f);
                        let branch = w.branch.clone().unwrap_or_else(|| w.head.chars().take(7).collect());
                        let dirty = w.dirty_count;
                        view! {
                            <li class=if reason.is_some() { "muted" } else { "" }>
                                <span class="mono ellipsis">{w.path.clone()}</span>
                                " · "
                                <strong class="mono">{branch}</strong>
                                {(dirty > 0).then(|| view! { <span class="badge">{format!("● {dirty}")}</span> })}
                                {reason.map(|r| view! { <span class="badge">{skip_label(r)}</span> })}
                            </li>
                        }
                    })
                    .collect_view()}
            </ul>
            {(to_remove() == 0).then(|| view! {
                <Callout kind="warn">{move || t("health.remove_all_nothing")}</Callout>
            })}
            {any_needs_force().then(|| view! {
                <Toggle
                    checked=force
                    on_change=move |v| force.set(v)
                    label=move || t("health.remove_all_force")
                />
            })}
            <Callout kind="info">{move || t("health.remove_all_branches_kept")}</Callout>
            <CommandPreview>
                {move || {
                    let flag = if force.get() { " --force" } else { "" };
                    let f = force.get();
                    items.with(|ws| {
                        ws.iter()
                            .filter(|w| skip_reason(w, f).is_none())
                            .map(|w| format!("git worktree remove{flag} {}", w.path))
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                }}
            </CommandPreview>
        }
        .into_any()
    };

    let confirm = move || {
        view! {
            <Callout kind="danger">
                {move || tf("health.remove_all_warning", &[("n", to_remove().to_string())])}
                {move || force.get().then(|| format!(" {}", t("health.remove_all_force_warning")))}
            </Callout>
            <Field label=move || tf("worktrees.delete_confirm", &[("name", name())])>
                <input
                    class="input mono"
                    prop:value=move || typed.get()
                    on:input=move |e| typed.set(event_target_value(&e))
                    disabled=move || busy.get() || finished.get()
                    autofocus
                />
            </Field>
            <Show when=move || !log.get().is_empty()>
                <div class="progress-log" role="status" aria-live="polite">
                    {move || log.get().into_iter().map(|l| view! { <div>{l}</div> }).collect_view()}
                </div>
            </Show>
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
        }
    };

    view! {
        <Wizard
            title=Signal::derive(move || t("health.remove_all_title"))
            steps=vec![ts("health.remove_all_step_summary"), ts("health.remove_all_step_confirm")]
            step=step
            on_close=on_close
            on_next=next
            on_back=Callback::new(move |()| {
                if !finished.get_untracked() {
                    step.set(0);
                }
            })
            next_label=next_label
            next_disabled=next_disabled
            next_danger=Signal::derive(move || step.get() == 1 && !finished.get())
            busy=busy
        >
            {move || if step.get() == 0 { summary().into_any() } else { confirm().into_any() }}
        </Wizard>
    }
}

fn skip_label(reason: SkipReason) -> String {
    match reason {
        SkipReason::Locked => t("health.remove_all_skip_locked"),
        SkipReason::Offline => t("health.remove_all_skip_offline"),
        SkipReason::Dirty => t("health.remove_all_skip_dirty"),
        SkipReason::StatusUnknown => t("health.remove_all_skip_status_unknown"),
    }
}
