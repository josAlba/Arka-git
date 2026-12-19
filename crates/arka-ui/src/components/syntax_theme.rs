//! F-33.9 (#394): selector de tema de sintaxis con vista previa y acceso rapido.

use arka_contract::{SettingsPatch, SyntaxTheme, UpdateSettings};
use leptos::prelude::*;

use crate::components::syntax_code::code_view;
use crate::i18n::t;
use crate::ipc::call;
use crate::store::Store;
use crate::syntax::{Language, resolved_code_theme};
use crate::util::{apply_syntax_theme, spawn};

pub const SYNTAX_THEMES: [SyntaxTheme; 5] = [
    SyntaxTheme::Follow,
    SyntaxTheme::GithubLight,
    SyntaxTheme::GithubDark,
    SyntaxTheme::Monokai,
    SyntaxTheme::OneDark,
];

pub fn theme_key(theme: SyntaxTheme) -> &'static str {
    match theme {
        SyntaxTheme::Follow => "follow",
        SyntaxTheme::GithubLight => "github-light",
        SyntaxTheme::GithubDark => "github-dark",
        SyntaxTheme::Monokai => "monokai",
        SyntaxTheme::OneDark => "one-dark",
    }
}

pub fn theme_from_key(key: &str) -> SyntaxTheme {
    match key {
        "github-light" => SyntaxTheme::GithubLight,
        "github-dark" => SyntaxTheme::GithubDark,
        "monokai" => SyntaxTheme::Monokai,
        "one-dark" => SyntaxTheme::OneDark,
        _ => SyntaxTheme::Follow,
    }
}

fn theme_label(theme: SyntaxTheme) -> String {
    match theme {
        SyntaxTheme::Follow => t("syntax.theme_follow"),
        SyntaxTheme::GithubLight => t("syntax.theme_github_light"),
        SyntaxTheme::GithubDark => t("syntax.theme_github_dark"),
        SyntaxTheme::Monokai => t("syntax.theme_monokai"),
        SyntaxTheme::OneDark => t("syntax.theme_one_dark"),
    }
}

/// Guarda el tema elegido y lo aplica al instante (compartido por Ajustes y acceso rapido).
pub fn set_syntax_theme(store: Store, theme: SyntaxTheme) {
    if store.syntax_theme.get_untracked() == theme {
        return;
    }
    store.syntax_theme.set(theme);
    apply_syntax_theme(&theme);
    spawn(async move {
        let result = call(UpdateSettings {
            patch: SettingsPatch {
                syntax_theme: Some(theme),
                ..Default::default()
            },
        })
        .await;
        if let Err(e) = result {
            store.report(&e, &t("common.error"));
        }
    });
}

/// Selector reutilizable. El modo compacto se usa en el acceso rapido del visor de diff.
#[component]
pub fn SyntaxThemeSelect(#[prop(optional)] compact: bool) -> impl IntoView {
    let store = Store::get();
    let class = if compact {
        "select syntax-theme-select compact"
    } else {
        "select syntax-theme-select"
    };
    view! {
        <select
            class=class
            prop:value=move || theme_key(store.syntax_theme.get())
            aria-label=move || t("syntax.theme_select")
            on:change=move |e| {
                let theme = theme_from_key(&event_target_value(&e));
                set_syntax_theme(store, theme);
            }
        >
            {SYNTAX_THEMES
                .into_iter()
                .map(|theme| {
                    view! {
                        <option value=theme_key(theme) selected=move || store.syntax_theme.get() == theme>
                            {theme_label(theme)}
                        </option>
                    }
                })
                .collect_view()}
        </select>
    }
}

const SAMPLE: &str = "pub fn total(items: &[i32]) -> i32 {\n    // Suma los importes\n    let limite = 42;\n    items.iter().sum::<i32>() + limite\n}";

/// Vista previa del tema (fija su propio data-code-theme, sin depender del global).
#[component]
pub fn SyntaxPreview(#[prop(into)] theme: Signal<SyntaxTheme>) -> impl IntoView {
    view! {
        <pre
            class="syntax-preview"
            data-code-theme=move || resolved_code_theme(theme.get(), crate::util::app_is_dark())
        >
            <code>{code_view(Language::Rust, SAMPLE)}</code>
        </pre>
    }
}
