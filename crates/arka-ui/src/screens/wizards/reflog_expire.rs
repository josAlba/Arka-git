//! F-25.5: limpieza del reflog (`git reflog expire`) desde Ajustes avanzados, con resumen y
//! confirmación escrita (el nombre de la carpeta del repositorio).

use arka_contract::ExpireReflog;
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Wizard};
use crate::format::{basename, reflog_expire_command};
use crate::i18n::{t, tf, ts};
use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

#[component]
pub fn ReflogExpireWizard(
    repo: String,
    days: u32,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let step = RwSignal::new(0usize);
    let typed = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let name = StoredValue::new(basename(repo.trim_end_matches(['/', '\\'])).to_string());
    let repo = StoredValue::new(repo);
    let confirmed = move || typed.get().trim() == name.get_value();

    let execute = move || {
        busy.set(true);
        let msg = ExpireReflog {
            repo: repo.get_value(),
            days,
            confirm: typed.get_untracked().trim().to_string(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("reflog.expire_done"), None);
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("reflog.expire_failed")),
            }
            busy.try_set(false);
        });
    };

    view! {
        <Wizard
            title=Signal::derive(|| t("reflog.expire_title"))
            steps=vec![ts("wizard.step_summary"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| if step.get_untracked() == 0 { step.set(1) } else { execute() }
            next_disabled=Signal::derive(move || step.get() == 1 && !confirmed())
            next_danger=Signal::derive(move || step.get() == 1)
            next_label=Signal::derive(move || (step.get() == 1).then(|| t("reflog.expire_confirm")))
            busy=Signal::derive(move || busy.get())
        >
            <div class="reflog-expire">
                <Show
                    when=move || step.get() == 0
                    fallback=move || {
                        view! {
                            <Callout kind="danger">
                                {move || tf("reflog.expire_type", &[("name", name.get_value())])}
                            </Callout>
                            <input
                                class="input reflog-expire-input"
                                aria-label=move || t("reflog.expire_type_label")
                                prop:value=move || typed.get()
                                on:input=move |e| typed.set(event_target_value(&e))
                            />
                        }
                    }
                >
                    <p>{move || tf("reflog.expire_repo", &[("repo", repo.get_value())])}</p>
                    <p class="muted">
                        {move || {
                            if days == 0 {
                                t("reflog.expire_all")
                            } else {
                                tf("reflog.expire_older", &[("days", days.to_string())])
                            }
                        }}
                    </p>
                    <CommandPreview>{reflog_expire_command(days)}</CommandPreview>
                    <Callout kind="warn">{move || t("reflog.expire_warning")}</Callout>
                </Show>
            </div>
        </Wizard>
    }
}
