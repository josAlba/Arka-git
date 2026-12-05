//! F-06: wizard de merge (origen → destino → estrategia → previsualización → ejecutar).

use arka_contract::{
    BranchesDto, Merge, MergePreviewDto, MergeStrategyDto, VcBranches, VcMergePreview,
};
use leptos::prelude::*;

use crate::components::ui::{Callout, CommandPreview, Wizard};
use crate::i18n::{t, ts};
use crate::ipc::call;
use crate::store::{Store, ToastKind};
use crate::util::{spawn, use_async};

fn strategy_label(s: MergeStrategyDto) -> &'static str {
    match s {
        MergeStrategyDto::FfOnly => "Solo avance rápido (--ff-only)",
        MergeStrategyDto::NoFf => "Crear commit de merge (--no-ff)",
        MergeStrategyDto::Squash => "Aplanar en un commit (--squash)",
    }
}

fn strategy_flag(s: MergeStrategyDto) -> &'static str {
    match s {
        MergeStrategyDto::FfOnly => "--ff-only",
        MergeStrategyDto::NoFf => "--no-ff",
        MergeStrategyDto::Squash => "--squash",
    }
}

fn strategy_help(s: MergeStrategyDto) -> &'static str {
    match s {
        MergeStrategyDto::FfOnly => {
            "Si la rama destino no puede avanzar en línea recta, git rechaza el merge. Historial lineal."
        }
        MergeStrategyDto::NoFf => {
            "Crea siempre un commit de merge, aunque el avance rápido sea posible."
        }
        MergeStrategyDto::Squash => {
            "Junta los commits del origen en un único cambio sin commit; revisa y confirma tú."
        }
    }
}

fn branch_options(branches: Option<BranchesDto>, include_remote: bool) -> Vec<(String, String)> {
    let Some(b) = branches else {
        return Vec::new();
    };
    let mut out: Vec<(String, String)> = b
        .local
        .into_iter()
        .map(|x| (x.short_name.clone(), x.short_name))
        .collect();
    if include_remote {
        out.extend(
            b.remote
                .into_iter()
                .map(|x| (x.short_name.clone(), format!("{} (remoto)", x.short_name))),
        );
        out.extend(
            b.tags
                .into_iter()
                .map(|x| (x.name.clone(), format!("{} (tag)", x.name))),
        );
    }
    out
}

#[component]
pub fn MergeWizard(
    repo: String,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_done: Callback<()>,
) -> impl IntoView {
    let store = Store::get();
    let path = StoredValue::new(repo);
    let step = RwSignal::new(0usize);
    let source = RwSignal::new(String::new());
    let target = RwSignal::new(String::new());
    let strategy = RwSignal::new(MergeStrategyDto::NoFf);
    let preview = RwSignal::new(None::<MergePreviewDto>);
    let preview_error = RwSignal::new(None::<String>);
    let loading = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let executed = RwSignal::new(false);

    let branches = use_async(move || {
        call(VcBranches {
            repo: path.get_value(),
        })
    });
    Effect::new(move |_| {
        let Some(data) = branches.data.get() else {
            return;
        };
        if target.with_untracked(String::is_empty)
            && let Some(current) = data.local.iter().find(|b| b.is_current)
        {
            target.set(current.short_name.clone());
        }
        if source.with_untracked(String::is_empty)
            && let Some(other) = data
                .local
                .iter()
                .find(|b| !b.is_current)
                .or_else(|| data.remote.first())
        {
            source.set(other.short_name.clone());
        }
    });

    let load_preview = move || {
        let s = source.get_untracked();
        let t = target.get_untracked();
        if s.is_empty() || t.is_empty() || s == t {
            return;
        }
        loading.set(true);
        preview.set(None);
        preview_error.set(None);
        let repo = path.get_value();
        spawn(async move {
            match call(VcMergePreview {
                repo,
                source: s,
                target: t,
            })
            .await
            {
                Ok(p) => {
                    preview.try_set(Some(p));
                }
                Err(e) => {
                    preview_error.try_set(Some(e.message));
                }
            }
            loading.try_set(false);
        });
    };

    let execute = move || {
        busy.set(true);
        let repo = path.get_value();
        let s = source.get_untracked();
        let t = target.get_untracked();
        let strategy = strategy.get_untracked();
        spawn(async move {
            match call(Merge {
                repo,
                source: s.clone(),
                target: t.clone(),
                strategy,
            })
            .await
            {
                Ok(out) => {
                    if out.in_progress {
                        store.toast(
                            ToastKind::Error,
                            format!("Merge de {s} con conflictos"),
                            Some(out.message),
                        );
                    } else {
                        store.success(format!("{s} → {t}"), Some(out.message));
                    }
                    executed.try_set(true);
                    on_done.run(());
                    on_close.run(());
                }
                Err(e) => store.report(&e, "No se pudo hacer el merge"),
            }
            busy.try_set(false);
        });
    };

    let same = move || {
        let s = source.get();
        !s.is_empty() && s == target.get()
    };
    let can_preview = move || !source.get().is_empty() && !target.get().is_empty() && !same();
    let can_execute = move || {
        can_preview()
            && !loading.get()
            && preview_error.get().is_none()
            && preview.get().is_some()
            && !preview.with(|p| p.as_ref().is_some_and(|p| p.already_up_to_date))
            && !executed.get()
    };

    let command = move || {
        let s = source.get();
        let t = target.get();
        let s = if s.is_empty() { "<origen>".into() } else { s };
        let t = if t.is_empty() { "<destino>".into() } else { t };
        format!(
            "git switch {t} && git merge {} {s}",
            strategy_flag(strategy.get())
        )
    };

    let branches_signal = Signal::derive(move || branches.data.get());
    let body = move || {
        if step.get() == 0 {
            view! {
                <div class="integration-pick">
                    <label class="field">
                        <span>"Rama de origen"</span>
                        <select
                            class="input"
                            aria-label="Rama de origen"
                            on:change=move |e| source.set(event_target_value(&e))
                        >
                            <option value="" prop:selected=move || source.get().is_empty()>
                                "Elige una rama…"
                            </option>
                            {move || {
                                branch_options(branches_signal.get(), true)
                                    .into_iter()
                                    .map(|(value, label)| {
                                        let selected = source.get() == value;
                                        view! {
                                            <option value=value prop:selected=selected>
                                                {label}
                                            </option>
                                        }
                                    })
                                    .collect_view()
                            }}
                        </select>
                    </label>
                    <div class="integration-arrow" aria-hidden="true">"→"</div>
                    <label class="field">
                        <span>"Rama de destino"</span>
                        <select
                            class="input"
                            aria-label="Rama de destino"
                            on:change=move |e| target.set(event_target_value(&e))
                        >
                            <option value="" prop:selected=move || target.get().is_empty()>
                                "Elige una rama…"
                            </option>
                            {move || {
                                branch_options(branches_signal.get(), false)
                                    .into_iter()
                                    .map(|(value, label)| {
                                        let selected = target.get() == value;
                                        view! {
                                            <option value=value prop:selected=selected>
                                                {label}
                                            </option>
                                        }
                                    })
                                    .collect_view()
                            }}
                        </select>
                    </label>
                </div>
                {(same()).then(|| view! {
                    <Callout kind="warn">
                        "El origen y el destino deben ser ramas distintas."
                    </Callout>
                })}
                <Callout kind="info">
                    "Si el destino no es la rama actual, Arka comprueba que no tengas cambios sin commit antes de cambiar."
                </Callout>
            }
            .into_any()
        } else if step.get() == 1 {
            view! {
                <div class="choice-list" role="radiogroup" aria-label="Estrategia de merge">
                    {[MergeStrategyDto::FfOnly, MergeStrategyDto::NoFf, MergeStrategyDto::Squash]
                        .into_iter()
                        .map(|s| {
                            let checked = move || strategy.get() == s;
                            view! {
                                <button
                                    type="button"
                                    class=move || if checked() { "choice selected" } else { "choice" }
                                    role="radio"
                                    aria-checked=move || if checked() { "true" } else { "false" }
                                    on:click=move |_| strategy.set(s)
                                >
                                    <span class="choice-head">
                                        <span class="choice-dot" />
                                        {strategy_label(s)}
                                    </span>
                                    <span class="muted">{strategy_help(s)}</span>
                                </button>
                            }
                        })
                        .collect_view()}
                </div>
                <CommandPreview>{command}</CommandPreview>
            }
            .into_any()
        } else {
            view! {
                <div class="row" style="align-items: baseline; gap: 8px">
                    <strong>{move || source.get()}</strong>
                    <span class="muted">"→"</span>
                    <strong>{move || target.get()}</strong>
                    <span class="badge">{strategy_label(strategy.get())}</span>
                </div>
                <CommandPreview>{command}</CommandPreview>
                {move || {
                    if loading.get() {
                        return view! {
                            <div class="row muted"><span class="spinner"></span>"Calculando la previsualización…"</div>
                        }
                            .into_any();
                    }
                    if let Some(e) = preview_error.get() {
                        return view! { <Callout kind="danger">{e}</Callout> }.into_any();
                    }
                    let Some(p) = preview.get() else { return ().into_any() };
                    if p.already_up_to_date {
                        return view! {
                            <Callout kind="info">
                                "El destino ya contiene todos los commits del origen: no hay nada que integrar."
                            </Callout>
                        }
                            .into_any();
                    }
                    let commits = if p.commits.is_empty() {
                        view! {
                            <p class="muted">
                                "No hay commits nuevos que integrar: el destino ya contiene el origen."
                            </p>
                        }
                            .into_any()
                    } else {
                        let total = p.commits.len();
                        view! {
                            <div class="preview-block">
                                <div class="preview-title">
                                    "Commits que entran " <span class="badge">{total}</span>
                                </div>
                                <ul class="commit-list">
                                    {p.commits
                                        .iter()
                                        .take(200)
                                        .map(|c| {
                                            view! {
                                                <li>
                                                    <span class="mono muted">{c.short_hash.clone()}</span>
                                                    <span class="grow ellipsis">{c.summary.clone()}</span>
                                                    <span class="muted">{c.author_name.clone()}</span>
                                                </li>
                                            }
                                        })
                                        .collect_view()}
                                </ul>
                            </div>
                        }
                        .into_any()
                    };
                    let conflicts = if p.conflicted_files.is_empty() {
                        ().into_any()
                    } else {
                        view! {
                            <Callout kind="warn">
                                <strong>"Conflictos previstos en " {p.conflicted_files.len()} " archivo(s)"</strong>
                                <ul class="conflict-list">
                                    {p.conflicted_files
                                        .iter()
                                        .map(|f| view! { <li class="mono">{f.clone()}</li> })
                                        .collect_view()}
                                </ul>
                                "Puedes continuar: el merge quedará en curso para resolverlos."
                            </Callout>
                        }
                        .into_any()
                    };
                    let ff = if p.fast_forward {
                        view! {
                            <Callout kind="info">
                                "Avance rápido posible: el destino puede avanzar sin commit de merge."
                            </Callout>
                        }
                            .into_any()
                    } else {
                        ().into_any()
                    };
                    view! { <div class="col">{commits}{ff}{conflicts}</div> }.into_any()
                }}
            }
            .into_any()
        }
    };

    view! {
        <Wizard
            title=move || t("wizard.merge_title")
            steps=vec![ts("wizard.step_branches"), ts("wizard.step_strategy"), ts("wizard.step_preview")]
            step=step
            on_close=on_close
            on_back=move |()| step.update(|s| *s = s.saturating_sub(1))
            on_next=move |()| {
                match step.get_untracked() {
                    0 => step.set(1),
                    1 => {
                        step.set(2);
                        load_preview();
                    }
                    _ => execute(),
                }
            }
            next_disabled=Signal::derive(move || match step.get() {
                0 => !can_preview(),
                1 => !can_preview(),
                _ => !can_execute(),
            })
            next_label=Signal::derive(move || {
                Some(
                    match step.get() {
                        0 => "Siguiente →".to_string(),
                        1 => "Previsualizar".to_string(),
                        _ => "Hacer merge".to_string(),
                    },
                )
            })
            busy=Signal::derive(move || busy.get())
        >
            {body}
        </Wizard>
    }
}
