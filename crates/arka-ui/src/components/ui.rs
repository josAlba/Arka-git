//! Componentes base (Dialog, Wizard, Field, Callout, Avatar, Toasts, ErrorState…).

use leptos::ev;
use leptos::prelude::*;
use wasm_bindgen::JsCast;

use arka_contract::ErrorDto;

use crate::a11y;
use crate::dialog_kind::DialogKind;
use crate::format::{hash_color, initials, lane_color};
use crate::git_errors::{explain_git_error, technical_detail};
use crate::gravatar::gravatar_url;
use crate::i18n::t;
use crate::icons::Icon;
use crate::store::{Store, ToastKind};

#[component]
pub fn Dialog(
    #[prop(into)] title: Signal<String>,
    #[prop(into)] on_close: Callback<()>,
    children: Children,
    #[prop(optional)] subtitle: Option<Children>,
    #[prop(optional)] footer: Option<Children>,
    #[prop(optional)] width: Option<u32>,
    /// #363: variante (info, confirmación o peligro).
    #[prop(optional)]
    kind: DialogKind,
    /// #363: icono de la cabecera (por defecto, el de la variante).
    #[prop(optional)]
    icon: Option<&'static str>,
) -> impl IntoView {
    let dialog_ref = NodeRef::<leptos::html::Div>::new();
    let title_id = a11y::unique_id("dialog-title");
    let head_icon = icon.or(kind.icon());
    // La × solo si no hay pie: con pie ya existe «Cerrar»/«Cancelar» y serían dos controles iguales.
    let corner_close = footer.is_none();
    let previous = a11y::active_element();
    let modal = a11y::open_modal();
    let handle = window_event_listener(ev::keydown, move |e| {
        let container = dialog_ref
            .get_untracked()
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok());
        a11y::dialog_keydown(modal, &e, container, &|| on_close.run(()));
    });
    Effect::new(move |_| {
        if let Some(el) = dialog_ref
            .get()
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        {
            // #363: en un diálogo destructivo el foco empieza en «Cancelar».
            let preferred = kind
                .initial_focus()
                .and_then(|selector| el.query_selector(selector).ok().flatten())
                .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok());
            match preferred {
                Some(target) => {
                    let _ = target.focus();
                }
                None => a11y::focus_initial(&el),
            }
        }
    });
    on_cleanup(move || {
        handle.remove();
        a11y::close_modal(modal);
        a11y::restore_focus(previous.clone());
    });
    let style = width.map(|w| format!("width: min({w}px, 92vw)"));
    view! {
        <div
            class="overlay"
            on:mousedown=move |e| {
                if e.target().is_some() && e.target() == e.current_target() {
                    on_close.run(());
                }
            }
        >
            <div
                class=kind.class()
                role="dialog"
                aria-modal="true"
                aria-labelledby=title_id.clone()
                tabindex="-1"
                node_ref=dialog_ref
                style=style
            >
                <header class:with-icon=head_icon.is_some()>
                    {head_icon
                        .map(|name| {
                            view! {
                                <span class="dialog-head-icon" aria-hidden="true">
                                    <Icon name=name />
                                </span>
                            }
                        })}
                    <div class="dialog-head-text">
                        <h2 id=title_id.clone()>{move || title.get()}</h2>
                        {subtitle.map(|s| s())}
                    </div>
                </header>
                <div class="body">{children()}</div>
                {footer.map(|f| view! { <footer>{f()}</footer> })}
                // Al final del DOM para no robar el foco inicial; se ve en la esquina.
                {corner_close
                    .then(|| {
                        view! {
                            <button
                                class="dialog-x"
                                type="button"
                                aria-label=move || t("common.close")
                                on:click=move |_| on_close.run(())
                            >
                                <Icon name="close" />
                            </button>
                        }
                    })}
            </div>
        </div>
    }
}

/// Patrón Wizard (docs/sdd/05): un paso = una decisión, «Atrás» siempre disponible, resumen final.
#[component]
pub fn Wizard(
    #[prop(into)] title: Signal<String>,
    steps: Vec<&'static str>,
    #[prop(into)] step: Signal<usize>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] on_next: Callback<()>,
    #[prop(optional, into)] on_back: Option<Callback<()>>,
    #[prop(optional, into)] next_label: MaybeProp<String>,
    #[prop(optional, into)] next_disabled: Signal<bool>,
    #[prop(optional, into)] next_danger: Signal<bool>,
    #[prop(optional, into)] busy: Signal<bool>,
    #[prop(optional, into)] hide_footer: Signal<bool>,
    /// #400: mientras `busy`, cierra la ventana sin interrumpir la operación (no la cancela).
    #[prop(optional, into)]
    on_background: Option<Callback<()>>,
    children: Children,
) -> impl IntoView {
    let total = steps.len();
    let close = Callback::new(move |()| {
        if !busy.get_untracked() {
            on_close.run(());
        }
    });
    let steps_view = view! {
        <div class="steps" aria-label=move || t("ui.progress")>
            {steps
                .into_iter()
                .enumerate()
                .map(|(i, s)| {
                    view! {
                        <div class=move || {
                            let cur = step.get();
                            format!(
                                "step {}",
                                if i == cur {
                                    "active"
                                } else if i < cur {
                                    "done"
                                } else {
                                    ""
                                },
                            )
                        }>
                            <span class="num">
                                {move || if i < step.get() {
                                    view! { <Icon name="check" /> }.into_any()
                                } else {
                                    (i + 1).to_string().into_any()
                                }}
                            </span>
                            {s}
                        </div>
                    }
                })
                .collect_view()}
        </div>
    };
    let footer = move || {
        (!hide_footer.get()).then(|| {
            view! {
                <button class="btn ghost" on:click=move |_| on_close.run(()) disabled=move || busy.get()>
                    {move || t("common.cancel")}
                </button>
                {on_background.map(|run| {
                    view! {
                        <Show when=move || busy.get()>
                            <button
                                class="btn wizard-background-btn"
                                title=move || t("worktrees.removal_background_hint")
                                on:click=move |_| run.run(())
                            >
                                {move || t("worktrees.removal_background")}
                            </button>
                        </Show>
                    }
                })}
                <div class="grow"></div>
                <Show when=move || { step.get() > 0 }>
                    <button
                        class="btn"
                        on:click=move |_| {
                            if let Some(b) = on_back {
                                b.run(());
                            }
                        }
                        disabled=move || busy.get()
                    >
                        <Icon name="chevron-left" />
                        {move || t("common.back")}
                    </button>
                </Show>
                <button
                    class=move || if next_danger.get() { "btn danger solid" } else { "btn primary" }
                    on:click=move |_| on_next.run(())
                    disabled=move || next_disabled.get() || busy.get()
                >
                    <Show when=move || busy.get()>
                        <span class="spinner"></span>
                    </Show>
                    {move || {
                        next_label
                            .get()
                            .unwrap_or_else(|| {
                                if step.get() + 1 == total { t("common.confirm") } else { t("common.next") }
                            })
                    }}
                </button>
            }
        })
    };
    view! {
        <WizardShell title=title on_close=close steps=steps_view footer=footer danger=next_danger>
            {children()}
        </WizardShell>
    }
}

/// Diálogo cuyo pie es reactivo (lo usa `Wizard`, que puede ocultarlo).
#[component]
fn WizardShell<S, F, FV>(
    #[prop(into)] title: Signal<String>,
    #[prop(into)] on_close: Callback<()>,
    steps: S,
    footer: F,
    /// #363: acento de peligro cuando el paso confirma una acción destructiva.
    #[prop(optional, into)]
    danger: Signal<bool>,
    children: Children,
) -> impl IntoView
where
    S: IntoView + 'static,
    F: Fn() -> Option<FV> + Send + Sync + 'static,
    FV: IntoView + 'static,
{
    let dialog_ref = NodeRef::<leptos::html::Div>::new();
    let title_id = a11y::unique_id("wizard-title");
    let previous = a11y::active_element();
    let modal = a11y::open_modal();
    let handle = window_event_listener(ev::keydown, move |e| {
        let container = dialog_ref
            .get_untracked()
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok());
        a11y::dialog_keydown(modal, &e, container, &|| on_close.run(()));
    });
    Effect::new(move |_| {
        if let Some(el) = dialog_ref
            .get()
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        {
            a11y::focus_initial(&el);
        }
    });
    on_cleanup(move || {
        handle.remove();
        a11y::close_modal(modal);
        a11y::restore_focus(previous.clone());
    });
    view! {
        <div
            class="overlay"
            on:mousedown=move |e| {
                if e.target().is_some() && e.target() == e.current_target() {
                    on_close.run(());
                }
            }
        >
            <div
                class="dialog wizard-dialog"
                class:dialog-danger=move || danger.get()
                role="dialog"
                aria-modal="true"
                aria-labelledby=title_id.clone()
                tabindex="-1"
                node_ref=dialog_ref
            >
                <header>
                    <h2 id=title_id.clone()>{move || title.get()}</h2>
                    {steps}
                </header>
                <div class="body">{children()}</div>
                {move || footer().map(|f| view! { <footer>{f}</footer> })}
            </div>
        </div>
    }
}

#[component]
pub fn Field(
    #[prop(into)] label: Signal<String>,
    #[prop(optional, into)] help: Option<ViewFn>,
    #[prop(optional, into)] error: MaybeProp<String>,
    #[prop(optional, into)] ok: MaybeProp<String>,
    #[prop(optional, into)] html_for: Option<String>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="field">
            <label for=html_for>{move || label.get()}</label>
            {children()}
            {move || {
                if let Some(e) = error.get().filter(|e| !e.is_empty()) {
                    view! { <span class="error" role="alert">" " {e}</span> }.into_any()
                } else if let Some(o) = ok.get().filter(|o| !o.is_empty()) {
                    view! { <span class="ok" role="status">" " {o}</span> }.into_any()
                } else if let Some(h) = help.clone() {
                    view! { <span class="help">{h.run()}</span> }.into_any()
                } else {
                    ().into_any()
                }
            }}
        </div>
    }
}

/// Regla 6 (#412): confirmación de una acción destructiva con un resumen de lo que se pierde y,
/// si aplica, el comando que se ejecutará. El foco empieza en «Cancelar».
#[component]
pub fn ConfirmDanger(
    #[prop(into)] title: Signal<String>,
    /// Resumen de lo que se pierde.
    #[prop(into)]
    warning: Signal<String>,
    #[prop(into)] confirm_label: Signal<String>,
    /// Comando de git que se ejecutará (se muestra en un `CommandPreview`).
    #[prop(optional, into)]
    command: Option<String>,
    #[prop(optional, into)] busy: Signal<bool>,
    #[prop(into)] on_cancel: Callback<()>,
    #[prop(into)] on_confirm: Callback<()>,
    /// Detalle extra (lista de archivos, nombre…).
    #[prop(optional)]
    children: Option<Children>,
) -> impl IntoView {
    view! {
        <Dialog
            title=title
            on_close=move |()| {
                if !busy.get_untracked() {
                    on_cancel.run(());
                }
            }
            kind=DialogKind::Danger
            footer=Box::new(move || {
                view! {
                    <button
                        class="btn ghost dialog-cancel"
                        disabled=move || busy.get()
                        on:click=move |_| on_cancel.run(())
                    >
                        {move || t("common.cancel")}
                    </button>
                    <button
                        class="btn danger solid confirm-danger"
                        disabled=move || busy.get()
                        on:click=move |_| on_confirm.run(())
                    >
                        {move || confirm_label.get()}
                    </button>
                }
                    .into_any()
            })
        >
            <div class="callout danger">{move || warning.get()}</div>
            {children.map(|c| c())}
            {command.map(|c| view! { <CommandPreview>{c}</CommandPreview> })}
        </Dialog>
    }
}

#[component]
pub fn CommandPreview(children: Children) -> impl IntoView {
    view! { <div class="cmd-preview">{children()}</div> }
}

#[component]
pub fn Callout(#[prop(optional)] kind: Option<&'static str>, children: Children) -> impl IntoView {
    let kind = kind.unwrap_or("info");
    view! {
        <div class=format!("callout {kind}")>
            <div>{children()}</div>
        </div>
    }
}

#[component]
pub fn Avatar(
    #[prop(into)] name: String,
    #[prop(optional, into)] email: Option<String>,
    #[prop(optional)] size: Option<u32>,
    /// Color explícito del perfil (F-20); si falta, se deriva del email/nombre.
    #[prop(optional, into)]
    color: MaybeProp<u8>,
) -> impl IntoView {
    let size = size.unwrap_or(20);
    let email = email.filter(|e| !e.is_empty());
    let title = match &email {
        Some(e) => format!("{name} <{e}>"),
        None => name.clone(),
    };
    let bg = color
        .get()
        .map(|c| lane_color(i64::from(c)))
        .unwrap_or_else(|| hash_color(email.as_deref().unwrap_or(&name)));
    let style = format!(
        "background: {bg}; width: {size}px; height: {size}px; font-size: {}px",
        f64::from(size) * 0.45
    );
    // #90: la imagen solo se pide si el usuario activó Gravatar y el email es válido. Las
    // iniciales siguen debajo: si el servicio responde 404 o falla, se quitan sin parpadeo.
    let gravatar_enabled = Store::get().gravatar_enabled;
    let email_for_src = email.clone();
    let src = Signal::derive(move || {
        if gravatar_enabled.get() {
            email_for_src.as_deref().and_then(|e| gravatar_url(e, size))
        } else {
            None
        }
    });
    let failed = RwSignal::new(false);
    Effect::new(move |_| {
        src.get();
        failed.set(false);
    });
    view! {
        <span class="avatar" title=title style=style aria-hidden="true">
            {initials(&name)}
            {move || {
                src.get()
                    .filter(|_| !failed.get())
                    .map(|url| {
                        view! {
                            <img
                                class="avatar-img"
                                src=url
                                alt=""
                                loading="lazy"
                                decoding="async"
                                referrerpolicy="no-referrer"
                                on:error=move |_| failed.set(true)
                            />
                        }
                    })
            }}
        </span>
    }
}

fn status_label(status: &str) -> &str {
    match status {
        "added" => "A",
        "untracked" => "+",
        "modified" => "M",
        "typechange" => "T",
        "deleted" => "D",
        "renamed" => "R",
        "copied" => "C",
        "conflicted" => "!",
        other => other,
    }
}

#[component]
pub fn StatusIcon(#[prop(into)] status: String) -> impl IntoView {
    let label = status_label(&status).to_string();
    view! {
        <span class=format!("st {status}") title=status.clone()>
            {label}
        </span>
    }
}

/// Estado vacío con ilustración. Si se indica un icono, se dibuja un SVG
/// consistente con el resto de la UI (nunca un emoji).
#[component]
pub fn Empty(
    #[prop(into)] title: Signal<String>,
    #[prop(optional)] icon: Option<&'static str>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    view! {
        <div class="empty">
            {icon.map(|name| {
                view! { <div class="empty-icon"><Icon name=name /></div> }
            })}
            <strong>{move || title.get()}</strong>
            {children.map(|c| c())}
        </div>
    }
}

/// #268: avisos flotantes. Los errores van en una región `role="alert"` (asertiva) y se
/// quedan hasta cerrarlos; el resto, en una región `role="status"` educada. Todos tienen
/// un botón de cerrar accesible con teclado.
#[component]
pub fn Toasts() -> impl IntoView {
    let store = Store::get();
    let toast = move |item: crate::store::Toast| {
        let id = item.id;
        let action = item.action.map(|a| {
            let label = a.label.clone();
            view! {
                <button
                    class="btn sm toast-action"
                    type="button"
                    on:click=move |_| {
                        store.open_repo_view(&a.repo, a.view);
                        store.dismiss(id);
                    }
                >
                    {label}
                </button>
            }
        });
        view! {
            <div class=format!("toast {}", item.kind.class())>
                <div class="toast-body">
                    <strong>{item.title}</strong>
                    {item.message.map(|m| view! { <span class="muted">{m}</span> })}
                    {action}
                </div>
                <button
                    class="btn ghost icon-only sm toast-close"
                    type="button"
                    aria-label=move || t("toast.dismiss")
                    title=move || t("toast.dismiss")
                    on:click=move |_| store.dismiss(id)
                >
                    <Icon name="close" />
                </button>
            </div>
        }
    };
    let errors = move || {
        store
            .toasts
            .get()
            .into_iter()
            .filter(|item| item.kind == ToastKind::Error)
            .collect::<Vec<_>>()
    };
    let notices = move || {
        store
            .toasts
            .get()
            .into_iter()
            .filter(|item| item.kind != ToastKind::Error)
            .collect::<Vec<_>>()
    };
    view! {
        <div class="toasts">
            <div class="toast-region" role="alert" aria-live="assertive">
                <For each=errors key=|item| item.id children=toast />
            </div>
            <div class="toast-region" role="status" aria-live="polite">
                <For each=notices key=|item| item.id children=toast />
            </div>
        </div>
    }
}

/// #268: estado de error de una vista o tarjeta. Explica qué ha pasado, por qué y qué
/// hacer (ver [`crate::git_errors::explain_git_error`]), ofrece «Reintentar» y guarda el
/// mensaje original de git en un plegable «Detalle técnico».
#[component]
pub fn ErrorState(
    /// Qué no se ha podido hacer («No se pudo cargar el historial»).
    #[prop(into)]
    title: Signal<String>,
    error: ErrorDto,
    #[prop(into)] on_retry: Callback<()>,
    /// Variante compacta para tarjetas: sin icono grande.
    #[prop(optional)]
    compact: bool,
) -> impl IntoView {
    let detail = technical_detail(&error.code, &error.message);
    let explanation = Memo::new(move |_| explain_git_error(&error.code, &error.message));
    view! {
        <div class="error-state" class:compact=compact role="alert">
            {(!compact)
                .then(|| view! { <div class="error-state-icon" aria-hidden="true"><Icon name="warn" /></div> })}
            <strong class="error-state-title">{move || title.get()}</strong>
            <p class="error-state-cause">
                <strong>{move || explanation.with(|e| e.title.clone())}</strong>
                " "
                {move || explanation.with(|e| e.cause.clone())}
            </p>
            <p class="error-state-action muted">{move || explanation.with(|e| e.action.clone())}</p>
            <button class="btn sm error-state-retry" type="button" on:click=move |_| on_retry.run(())>
                <Icon name="refresh" />
                {move || t("common.retry")}
            </button>
            <details class="error-state-detail">
                <summary>{move || t("errors.details")}</summary>
                <pre class="mono">{detail}</pre>
            </details>
        </div>
    }
}

#[component]
pub fn Toggle(
    #[prop(into)] checked: Signal<bool>,
    #[prop(into)] on_change: Callback<bool>,
    #[prop(into)] label: Signal<String>,
) -> impl IntoView {
    // #286: interruptor (`role="switch"`) en lugar de la casilla nativa; sigue siendo un
    // `<input type="checkbox">` para conservar el teclado (Espacio) y el `label` asociado.
    view! {
        <label class="toggle">
            <input
                type="checkbox"
                role="switch"
                class="toggle-switch"
                prop:checked=move || checked.get()
                on:change=move |e| on_change.run(event_target_checked(&e))
            />
            <span class="toggle-label">{move || label.get()}</span>
        </label>
    }
}

/// #173: separador arrastrable de un panel lateral (ratón, flechas, Inicio/Fin y doble
/// clic para el ancho por defecto). Solo pinta el asa; el padre guarda el ancho.
#[component]
pub fn Splitter(
    spec: crate::panels::PanelSpec,
    #[prop(into)] value: Signal<u32>,
    #[prop(into)] label: Signal<String>,
    #[prop(into)] on_change: Callback<u32>,
    /// Clase extra para colocar el asa (`sidebar-splitter`, `detail-splitter`).
    class: &'static str,
) -> impl IntoView {
    let drag = RwSignal::new(None::<(f64, u32)>);
    let element = |e: &web_sys::PointerEvent| {
        e.current_target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
    };
    view! {
        <div
            class=move || format!("splitter {class}{}", if drag.get().is_some() { " dragging" } else { "" })
            role="separator"
            tabindex="0"
            aria-orientation="vertical"
            aria-valuemin=spec.min.to_string()
            aria-valuemax=spec.max.to_string()
            aria-valuenow=move || value.get().to_string()
            aria-label=move || label.get()
            title=move || label.get()
            on:pointerdown=move |e: web_sys::PointerEvent| {
                if e.button() != 0 {
                    return;
                }
                e.prevent_default();
                if let Some(el) = element(&e) {
                    let _ = el.set_pointer_capture(e.pointer_id());
                }
                drag.set(Some((f64::from(e.client_x()), value.get_untracked())));
            }
            on:pointermove=move |e: web_sys::PointerEvent| {
                if let Some((x0, w0)) = drag.get_untracked() {
                    on_change.run(spec.dragged(w0, f64::from(e.client_x()) - x0));
                }
            }
            on:pointerup=move |e: web_sys::PointerEvent| {
                if let Some(el) = element(&e) {
                    let _ = el.release_pointer_capture(e.pointer_id());
                }
                drag.set(None);
            }
            on:pointercancel=move |_| drag.set(None)
            on:dblclick=move |_| on_change.run(spec.default)
            on:keydown=move |e: web_sys::KeyboardEvent| {
                let current = value.get_untracked();
                let next = match e.key().as_str() {
                    "ArrowLeft" => spec.stepped(current, spec.invert),
                    "ArrowRight" => spec.stepped(current, !spec.invert),
                    "Home" => spec.min,
                    "End" => spec.max,
                    _ => return,
                };
                e.prevent_default();
                on_change.run(next);
            }
        ></div>
    }
}

/// #276: cabecera común de las vistas de un repositorio (docs/sdd/05).
///
/// Título, descripción de una línea, un chip de estado opcional y las acciones (`children`).
/// Regla: como mucho una acción principal (`btn primary`) y un solo «Actualizar» por vista.
#[component]
pub fn ViewHeader(
    #[prop(into)] title: Signal<String>,
    #[prop(optional, into)] description: MaybeProp<String>,
    /// Icono del título (tile con el color de acento).
    #[prop(optional)]
    icon: Option<&'static str>,
    /// Clase extra para los selectores propios de la vista (`health-head`, `deps-head`…).
    #[prop(optional)]
    class: Option<&'static str>,
    #[prop(optional, into)] title_id: Option<String>,
    /// Chip de estado (`.health-pill`), uno por entidad.
    #[prop(optional, into)]
    status: Option<ViewFn>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let class = match class {
        Some(extra) => format!("view-header {extra}"),
        None => "view-header".to_string(),
    };
    view! {
        <header class=class>
            <div class="view-header-title">
                {icon.map(|name| {
                    view! {
                        <span class="view-header-icon" aria-hidden="true">
                            <Icon name=name />
                        </span>
                    }
                })}
                <div class="view-header-text">
                    <h2 id=title_id>{move || title.get()}</h2>
                    {move || {
                        description
                            .get()
                            .filter(|d| !d.is_empty())
                            .map(|d| view! { <p class="view-header-desc muted">{d}</p> })
                    }}
                </div>
            </div>
            <div class="view-header-side">
                // Reactivo: el chip cambia cuando llegan los datos de la vista.
                {status.map(|s| view! { <div class="view-header-status">{move || s.run()}</div> })}
                {children.map(|c| view! { <div class="view-header-actions">{c()}</div> })}
            </div>
        </header>
    }
}

/// Botón «X» de la cabecera de un panel lateral (detalle del Historial, panel WIP).
#[component]
pub fn PanelClose(
    #[prop(into)] label: Signal<String>,
    #[prop(into)] on_close: Callback<()>,
) -> impl IntoView {
    view! {
        <button
            class="btn ghost sm panel-close"
            type="button"
            aria-label=move || label.get()
            title=move || label.get()
            on:click=move |_| on_close.run(())
        >
            <span class="icon" aria-hidden="true"><Icon name="close" /></span>
        </button>
    }
}
