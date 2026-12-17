//! F-26.11 (#229): wizard «Configurar LFS» (`git lfs install --local` y patrones `track`/`untrack`).
//!
//! La validación de los patrones y los comandos vienen de `vc.lfs.trackPreview`; el wizard solo
//! recoge la intención. No hace commit ni migra archivos ya confirmados.

use arka_contract::{ConfigureLfs, LfsTrackPreviewDto, VcLfsTrackPreview};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Field, Toggle, Wizard};
use crate::i18n::{t, ts};
use crate::icons::Icon;
use crate::ipc::call;
use crate::store::Store;
use crate::util::spawn;

/// Patrones habituales que se ofrecen con un clic.
const PRESETS: [&str; 8] = [
    "*.psd", "*.png", "*.jpg", "*.mp4", "*.zip", "*.pdf", "*.bin", "*.wav",
];

#[component]
pub fn ConfigureLfsWizard(
    repo: String,
    /// Proponer `git lfs install --local` (repositorio que aún no usa LFS).
    install: bool,
    /// Patrones que ya se proponen añadir (p. ej. desde el detector de archivos grandes).
    #[prop(optional)]
    track: Vec<String>,
    /// Patrones que se proponen dejar de gestionar.
    #[prop(optional)]
    untrack: Vec<String>,
    /// Sugerencias del detector de archivos grandes.
    #[prop(optional)]
    suggestions: Vec<String>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let repo = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let install = RwSignal::new(install);
    let track = RwSignal::new(track);
    let untrack = RwSignal::new(untrack);
    let input = RwSignal::new(String::new());
    let preview = RwSignal::new(None::<LfsTrackPreviewDto>);
    let error = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let suggestions = StoredValue::new(suggestions);

    let add = move |p: String| {
        let p = p.trim().to_string();
        if !p.is_empty() {
            track.update(|l| {
                if !l.contains(&p) {
                    l.push(p);
                }
            });
        }
    };
    let review = move || {
        busy.set(true);
        error.set(None);
        let msg = VcLfsTrackPreview {
            repo: repo.get_value(),
            install: install.get_untracked(),
            track: track.get_untracked(),
            untrack: untrack.get_untracked(),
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
            busy.try_set(false);
        });
    };
    let execute = move || {
        busy.set(true);
        let msg = ConfigureLfs {
            repo: repo.get_value(),
            install: install.get_untracked(),
            track: track.get_untracked(),
            untrack: untrack.get_untracked(),
        };
        spawn(async move {
            match call(msg).await {
                Ok(()) => {
                    store.success(t("lfs.configured"), Some(t("lfs.configured_hint")));
                    on_done.try_run(());
                    on_close.try_run(());
                }
                Err(e) => store.report(&e, &t("lfs.configure_failed")),
            }
            busy.try_set(false);
        });
    };

    let chips = move |list: RwSignal<Vec<String>>, class: &'static str| {
        move || {
            list.get()
                .into_iter()
                .map(|p| {
                    let remove = p.clone();
                    let label = format!("{} {p}", t("lfs.remove_pattern"));
                    view! {
                        <span class=format!("lfs-chip {class}")>
                            <code>{p.clone()}</code>
                            <button
                                class="btn ghost sm"
                                aria-label=label.clone()
                                title=label
                                on:click=move |_| list.update(|l| l.retain(|x| x != &remove))
                            >
                                <Icon name="close" />
                            </button>
                        </span>
                    }
                })
                .collect_view()
        }
    };

    let first = move || {
        view! {
            <Toggle
                checked=Signal::derive(move || install.get())
                on_change=Callback::new(move |v| install.set(v))
                label=Signal::derive(move || t("lfs.install_local"))
            />
            <p class="muted">{move || t("lfs.install_local_hint")}</p>
            <Field label=move || t("lfs.pattern")>
                <div class="row">
                    <input
                        class="input mono grow"
                        placeholder="*.psd"
                        aria-label=move || t("lfs.pattern")
                        prop:value=move || input.get()
                        on:input=move |e| input.set(event_target_value(&e))
                        on:keydown=move |e| {
                            if e.key() == "Enter" {
                                e.prevent_default();
                                add(input.get_untracked());
                                input.set(String::new());
                            }
                        }
                    />
                    <button
                        class="btn"
                        on:click=move |_| {
                            add(input.get_untracked());
                            input.set(String::new());
                        }
                    >
                        <Icon name="plus" />
                        {move || format!(" {}", t("lfs.add_pattern"))}
                    </button>
                </div>
            </Field>
            <div class="lfs-presets" role="group" aria-label=move || t("lfs.presets")>
                <span class="muted">{move || t("lfs.presets")}</span>
                {suggestions
                    .get_value()
                    .into_iter()
                    .chain(PRESETS.iter().map(|p| p.to_string()))
                    .fold(Vec::<String>::new(), |mut acc, p| {
                        if !acc.contains(&p) {
                            acc.push(p);
                        }
                        acc
                    })
                    .into_iter()
                    .map(|p| {
                        let value = p.clone();
                        view! {
                            <button class="pill lfs-preset" on:click=move |_| add(value.clone())>
                                <code>{p}</code>
                            </button>
                        }
                    })
                    .collect_view()}
            </div>
            <div class="lfs-chips" aria-live="polite">
                <Show when=move || !track.get().is_empty()>
                    <span class="muted">{move || t("lfs.to_track")}</span>
                </Show>
                {chips(track, "track")}
            </div>
            <Show when=move || !untrack.get().is_empty()>
                <div class="lfs-chips">
                    <span class="muted">{move || t("lfs.to_untrack")}</span>
                    {chips(untrack, "untrack")}
                </div>
            </Show>
            {move || error.get().map(|e| view! { <Callout kind="danger">{e}</Callout> })}
        }
        .into_any()
    };

    let second = move || {
        let p = preview.get().unwrap_or_default();
        let installed = p.lfs_installed;
        view! {
            {(!installed).then(|| view! {
                <Callout kind="danger">
                    <strong>{move || t("lfs.missing_title")}</strong>
                    " "
                    {move || t("lfs.configure_missing")}
                </Callout>
            })}
            {(!p.already.is_empty()).then(|| {
                let list = p.already.join(", ");
                view! { <Callout kind="info">{move || t("lfs.already")} " " <code>{list.clone()}</code></Callout> }
            })}
            {p.commands.into_iter().map(|c| view! { <CommandPreview>{c}</CommandPreview> }).collect_view()}
            <Callout kind="warn">{move || t("lfs.no_migrate")}</Callout>
            <div class="muted">{move || t("lfs.no_commit")}</div>
        }
        .into_any()
    };

    let can_run = move || {
        preview
            .get()
            .is_some_and(|p| p.lfs_installed && !p.commands.is_empty())
    };

    view! {
        <Wizard
            title=move || t("lfs.configure_title")
            steps=vec![ts("lfs.step_patterns"), ts("wizard.step_confirm")]
            step=step
            on_close=on_close
            on_back=move |()| step.set(0)
            on_next=move |()| {
                if step.get_untracked() == 0 {
                    review();
                } else {
                    execute();
                }
            }
            next_disabled=Signal::derive(move || {
                if step.get() == 0 {
                    !install.get() && track.get().is_empty() && untrack.get().is_empty()
                } else {
                    !can_run()
                }
            })
            next_label=Signal::derive(move || {
                Some(if step.get() == 0 { t("common.review") } else { t("lfs.configure_confirm") })
            })
            busy=Signal::derive(move || busy.get())
        >
            {move || if step.get() == 0 { first() } else { second() }}
        </Wizard>
    }
}
