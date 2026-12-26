//! #362: «Push tras commit».
//!
//! No pasa por la pantalla del repositorio: con hooks lentos, al terminar el commit puede haber otro
//! worktree u otra pestaña a la vista, y el push es de la rama en la que se hizo el commit.

use arka_contract::{ErrorDto, Push, VcBranches, VcStatus};
use leptos::prelude::*;

use crate::i18n::{t, tf};
use crate::ipc::{call, stream};
use crate::store::{RepoCommand, Store, ToastKind};
use crate::sync_rules::{
    NETWORK_POLL_MS, SyncDecision, SyncRequest, SyncState, decide_sync, keeps_waiting,
};
use crate::util::{sleep, spawn};

/// Publica la rama de `repo` (un worktree de la pestaña `tab`) con las reglas de «Publicar».
pub fn push_committed(store: Store, tab: String, repo: String) {
    spawn(async move {
        // Un fetch automático en curso no descarta el push: se espera a que termine.
        let mut waited = 0;
        while !store.begin_network(&tab) {
            if !keeps_waiting(waited) {
                store.toast(
                    ToastKind::Error,
                    t("repo.push_after_skipped"),
                    Some(t("repo.network_busy_hint")),
                );
                return;
            }
            sleep(NETWORK_POLL_MS).await;
            waited += NETWORK_POLL_MS;
        }
        let result = push(&repo).await;
        store.end_network(&tab);
        match result {
            Ok(SyncDecision::Blocked(block)) => {
                store.toast(ToastKind::Info, block.title(), Some(block.hint()));
            }
            Ok(_) => {
                store.success(tf("repo.op_done", &[("op", t("repo.push"))]), None);
                store.refresh(&tab);
                store.refresh(&repo);
            }
            Err(e) => {
                let title = tf("notify.remote_failed", &[("op", t("repo.push"))]);
                let rejected = matches!(
                    e.code.as_str(),
                    "git.push-rejected" | "git.not-fast-forward"
                );
                let offer_force = rejected && store.is_showing(&tab, &repo);
                let retry = {
                    let (tab, repo) = (tab.clone(), repo.clone());
                    Callback::new(move |()| push_committed(store, tab.clone(), repo.clone()))
                };
                store.report_retry(&e, &title, Some(retry));
                crate::notify::notify(store, title, e.message.clone());
                store.refresh(&tab);
                if offer_force {
                    store.send_repo_command(&tab, RepoCommand::ForcePush);
                }
            }
        }
    });
}

async fn push(repo: &str) -> Result<SyncDecision, ErrorDto> {
    let status = call(VcStatus {
        repo: repo.to_string(),
    })
    .await?;
    let branches = call(VcBranches {
        repo: repo.to_string(),
    })
    .await?;
    let decision = decide_sync(
        SyncRequest::Push,
        SyncState {
            has_remote: !branches.remotes.is_empty(),
            on_branch: status.branch.is_some(),
            has_upstream: status.upstream.is_some(),
        },
    );
    if !matches!(decision, SyncDecision::Blocked(_)) {
        let push = Push {
            repo: repo.to_string(),
            set_upstream: decision == SyncDecision::Publish,
        };
        stream(push, |_| {}).0.await?;
    }
    Ok(decision)
}
