//! F-53: diálogo «Atajos de teclado» alimentado por el registro central de `shortcuts`.

use leptos::prelude::*;

use crate::components::ui::Dialog;
use crate::i18n::t;
use crate::shortcuts::{self, Platform};
use crate::store::Store;

fn detect_platform() -> Platform {
    let name = web_sys::window()
        .map(|window| {
            let navigator = window.navigator();
            let platform = navigator.platform().unwrap_or_default();
            let agent = navigator.user_agent().unwrap_or_default();
            format!("{platform} {agent}")
        })
        .unwrap_or_default();
    Platform::from_platform(&name)
}

#[component]
pub fn ShortcutHelp() -> impl IntoView {
    let store = Store::get();
    let open = store.shortcuts_open;
    let platform = detect_platform();
    let groups = move || shortcuts::help_groups(platform);
    let on_close = Callback::new(move |()| store.shortcuts_open.set(false));

    view! {
        {move || {
            open.get()
                .then(|| {
                    view! {
                        <Dialog
                            title=move || t("shortcuts.title")
                            on_close=on_close
                            width=560
                            footer=Box::new(move || {
                                view! {
                                    <button class="btn primary" on:click=move |_| on_close.run(())>
                                        {move || t("common.close")}
                                    </button>
                                }
                                    .into_any()
                            })
                        >
                            <p class="muted shortcut-note">
                                {move || t("shortcuts.note")}
                                <kbd>"Ctrl/Cmd+K"</kbd>
                                {move || t("shortcuts.note_suffix")}
                            </p>
                            <div class="shortcut-groups">
                                {groups()
                                    .into_iter()
                                    .map(|group| {
                                        view! {
                                            <section class="shortcut-group">
                                                <h3>{group.title}</h3>
                                                {group
                                                    .items
                                                    .into_iter()
                                                    .map(|item| {
                                                        view! {
                                                            <div class="shortcut-row">
                                                                <span>{item.label}</span>
                                                                <kbd>{item.keys}</kbd>
                                                            </div>
                                                        }
                                                    })
                                                    .collect_view()}
                                            </section>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                            <p class="muted shortcut-note">
                                {move || t("shortcuts.hint")}
                            </p>
                        </Dialog>
                    }
                })
        }}
    }
}
