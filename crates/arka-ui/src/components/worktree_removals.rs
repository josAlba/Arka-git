//! #400 (F-16.3): borrados de worktree que siguen aunque se cierre el wizard.
//!
//! La tarea vive en el `Store` (no en el wizard), así que «En segundo plano» solo oculta la
//! ventana: git no se interrumpe. El footer muestra un chip por borrado con la fase, el
//! cronómetro y una barra indeterminada; al pulsarlo se reabre la vista de fases. La lógica pura
//! (registro, cronómetro, textos y estados) está en `crate::worktree_removal`.

use std::time::Duration;

use arka_contract::RemoveWorktree;
use leptos::prelude::*;

use crate::components::ui::{Callout, Dialog};
use crate::i18n::{t, tf};
use crate::ipc::stream;
use crate::store::Store;
use crate::terminal;
use crate::util::spawn;
use crate::worktree_removal::{DONE_LINGER_MS, clock_label, elapsed_label, show_slow_hint};

fn now_ms() -> f64 {
    js_sys::Date::now()
}

/// Lanza el borrado y devuelve su id; `None` si esa carpeta ya se está borrando.
///
/// Al terminar refresca la lista de worktrees y, si el borrado ya estaba en segundo plano,
/// avisa y deja el chip en «completado» unos segundos (o en error hasta que se cierre).
pub fn start_removal(store: Store, msg: RemoveWorktree, name: String) -> Option<u64> {
    let repo = msg.repo.clone();
    let path = msg.path.clone();
    let id = store
        .worktree_removals
        .try_update(|r| r.start(&repo, &path, &name, now_ms()))
        .flatten()?;
    store.removal_now.set(now_ms());
    spawn(async move {
        // F-18.6: espera a que el backend mate los PTY; si no, Windows puede negar el borrado
        // de la carpeta del worktree porque un shell sigue usándola.
        terminal::close_worktree(store, &repo, &path).await;
        let (fut, _cancel) = stream(msg, move |chunk| {
            store
                .worktree_removals
                .try_update(|r| r.set_phase(id, &chunk));
        });
        let result = fut.await.map_err(|e| e.message);
        let ok = result.is_ok();
        store
            .worktree_removals
            .try_update(|r| r.finish(id, result, now_ms()));
        store.removal_now.try_set(now_ms());
        if ok {
            // La lista se actualiza aunque la pantalla de worktrees no esté abierta.
            let active = store.repo(&repo).worktree;
            if active.try_get_untracked().flatten().as_deref() == Some(path.as_str()) {
                store.set_worktree(&repo, None);
            }
            store.refresh(&repo);
        }
        let background = store
            .worktree_removals
            .try_with_untracked(|r| r.get(id).is_some_and(|x| x.background))
            .unwrap_or(false);
        if background && ok {
            store.success(t("worktrees.deleted"), Some(path.clone()));
            set_timeout(
                move || {
                    store.worktree_removals.try_update(|r| r.dismiss(id));
                },
                Duration::from_millis(DONE_LINGER_MS),
            );
        }
    });
    Some(id)
}

/// Fase actual y tiempo transcurrido de un borrado: la misma vista en el wizard y al reabrirlo
/// desde el footer, así que ambos coinciden.
#[component]
pub fn RemovalProgress(id: u64) -> impl IntoView {
    let store = Store::get();
    let entry = move || store.worktree_removals.with(|r| r.get(id).cloned());
    let secs = move || {
        let now = store.removal_now.get();
        entry().map_or(0, |r| r.elapsed_secs(now))
    };
    move || {
        entry().map(|r| {
            let key = r.status_key();
            let running = r.is_running();
            let error = r.error().map(str::to_string);
            let slow = show_slow_hint(running.then_some(r.phase), secs());
            view! {
                <div
                    class=format!("worktree-delete-progress {}", r.state_class())
                    role="status"
                    aria-live="polite"
                >
                    {running.then(|| view! { <span class="spinner"></span> })}
                    <span>{move || t(key)}</span>
                    <span class="muted mono">{move || elapsed_label(secs())}</span>
                </div>
                {slow.then(|| view! { <Callout kind="info">{move || t("worktrees.phase_slow")}</Callout> })}
                {error.map(|msg| view! { <Callout kind="danger"><span class="mono">{msg}</span></Callout> })}
            }
        })
    }
}

/// Chips del footer: uno por borrado en segundo plano (apilados si hay varios).
#[component]
pub fn WorktreeRemovalChips() -> impl IntoView {
    let store = Store::get();
    // Un único reloj para wizard y footer; solo provoca renders mientras algo está en curso.
    let ticker = set_interval_with_handle(
        move || {
            if store.worktree_removals.with_untracked(|r| r.any_running()) {
                store.removal_now.set(now_ms());
            }
        },
        Duration::from_secs(1),
    )
    .ok();
    on_cleanup(move || {
        if let Some(h) = ticker {
            h.clear();
        }
    });
    let ids = move || {
        store.worktree_removals.with(|r| {
            r.in_background()
                .into_iter()
                .map(|x| x.id)
                .collect::<Vec<_>>()
        })
    };
    view! {
        <For each=ids key=|id| *id let:id>
            {
                let entry = move || store.worktree_removals.with(|r| r.get(id).cloned());
                let state = move || entry().map_or("done", |r| r.state_class());
                let key = move || entry().map_or("worktrees.removal_done", |r| r.status_key());
                let label = move || {
                    entry()
                        .map(|r| {
                            if r.is_running() {
                                tf("worktrees.removal_chip", &[("name", r.name)])
                            } else {
                                r.name
                            }
                        })
                        .unwrap_or_default()
                };
                let phase = move || {
                    if state() == "failed" {
                        t("worktrees.removal_detail")
                    } else {
                        t(key())
                    }
                };
                let secs = move || {
                    let now = store.removal_now.get();
                    entry().map_or(0, |r| r.elapsed_secs(now))
                };
                view! {
                    <button
                        class=move || format!("statusbar-removal {}", state())
                        title=move || format!("{} · {}", label(), t(key()))
                        on:click=move |_| store.removal_detail.set(Some(id))
                    >
                        <span class="statusbar-removal-icon" aria-hidden="true"></span>
                        <span class="statusbar-removal-name">{label}</span>
                        <span class="statusbar-removal-phase">{phase}</span>
                        <span class="mono statusbar-removal-clock">{move || clock_label(secs())}</span>
                        <span class="statusbar-removal-bar" aria-hidden="true"></span>
                    </button>
                }
            }
        </For>
    }
}

/// Vista de fases reabierta desde el chip del footer.
#[component]
pub fn WorktreeRemovalDetail() -> impl IntoView {
    let store = Store::get();
    move || {
        let id = store.removal_detail.get()?;
        let entry = store
            .worktree_removals
            .with_untracked(|r| r.get(id).cloned());
        let Some(entry) = entry else {
            store.removal_detail.set(None);
            return None;
        };
        let title = tf(
            "worktrees.delete_title_full",
            &[("name", entry.name.clone())],
        );
        let path = entry.path.clone();
        let close = Callback::new(move |()| {
            store.removal_detail.set(None);
            // Un borrado terminado se da por visto al cerrar su detalle.
            let finished = store
                .worktree_removals
                .with_untracked(|r| r.get(id).is_some_and(|x| !x.is_running()));
            if finished {
                store.worktree_removals.update(|r| r.dismiss(id));
            }
        });
        let running = move || {
            store
                .worktree_removals
                .with(|r| r.get(id).is_some_and(|x| x.is_running()))
        };
        Some(view! {
            <Dialog
                title=Signal::derive(move || title.clone())
                on_close=close
                width=520
                footer=Box::new(move || {
                    view! {
                        <div class="grow"></div>
                        <button class="btn" on:click=move |_| close.run(())>
                            {move || if running() { t("worktrees.removal_background") } else { t("common.close") }}
                        </button>
                    }
                    .into_any()
                })
            >
                <p class="muted mono">{path}</p>
                <RemovalProgress id=id />
            </Dialog>
        })
    }
}
