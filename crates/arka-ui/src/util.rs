//! Utilidades de la interfaz: queries reactivas y ayudas que necesitan el navegador.

use std::future::Future;

use arka_contract::{ErrorDto, Language, SyntaxTheme, Theme};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::format;
use crate::load_gate::LoadGate;

/// Resultado reactivo de una query (equivalente al hook `useAsync`).
pub struct Async<T: Send + Sync + 'static> {
    pub data: RwSignal<Option<T>>,
    pub error: RwSignal<Option<ErrorDto>>,
    pub loading: RwSignal<bool>,
    trigger: RwSignal<u32>,
}

impl<T: Send + Sync + 'static> Clone for Async<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: Send + Sync + 'static> Copy for Async<T> {}

impl<T: Send + Sync + 'static> Async<T> {
    /// Repite la query.
    pub fn reload(&self) {
        self.trigger.try_update(|n| *n += 1);
    }
}

/// Ejecuta `fetch` y lo repite cuando cambian las señales que lee de forma síncrona
/// (antes de devolver el futuro) o al llamar a `reload`. Descarta respuestas obsoletas.
pub fn use_async<T, F, Fut>(fetch: F) -> Async<T>
where
    T: Send + Sync + 'static,
    F: Fn() -> Fut + 'static,
    Fut: Future<Output = Result<T, ErrorDto>> + 'static,
{
    use_async_keyed(|| (), move |()| fetch())
}

/// Como [`use_async`], pero el dato pertenece a la clave que devuelve `key` (repositorio, archivo…).
/// Si la clave cambia, el dato anterior se vacía en vez de seguir a la vista mientras llega (o si no
/// llega) el nuevo: una acción sobre él iría al sitio equivocado. Con la misma clave se conserva.
pub fn use_async_keyed<K, T, F, Fut>(key: impl Fn() -> K + 'static, fetch: F) -> Async<T>
where
    K: Clone + PartialEq + Send + Sync + 'static,
    T: Send + Sync + 'static,
    F: Fn(K) -> Fut + 'static,
    Fut: Future<Output = Result<T, ErrorDto>> + 'static,
{
    let a = Async {
        data: RwSignal::new(None),
        error: RwSignal::new(None),
        loading: RwSignal::new(true),
        trigger: RwSignal::new(0),
    };
    let gate = StoredValue::new(LoadGate::<K>::default());
    Effect::new(move |_| {
        a.trigger.track();
        let current = key();
        let Some(ticket) = gate.try_update_value(|g| g.begin(current.clone())) else {
            return;
        };
        if ticket.clear {
            a.data.set(None);
            a.error.set(None);
        }
        let fut = fetch(current);
        a.loading.set(true);
        spawn_local(async move {
            let result = fut.await;
            if gate.try_with_value(|g| g.accepts(ticket.id)) != Some(true) {
                return;
            }
            match result {
                Ok(d) => {
                    a.data.try_set(Some(d));
                    a.error.try_set(None);
                }
                Err(e) => {
                    a.error.try_set(Some(e));
                }
            }
            a.loading.try_set(false);
        });
    });
    a
}

/// Lanza una tarea asíncrona sin resultado.
pub fn spawn(fut: impl Future<Output = ()> + 'static) {
    spawn_local(fut);
}

/// Espera sin bloquear la interfaz.
pub async fn sleep(ms: u32) {
    let (done, wait) = futures::channel::oneshot::channel::<()>();
    set_timeout(
        move || {
            let _ = done.send(());
        },
        std::time::Duration::from_millis(u64::from(ms)),
    );
    let _ = wait.await;
}

/// Tiempo relativo en español (`hace 3 días`).
pub fn relative_time(iso: &str) -> String {
    let then = js_sys::Date::parse(iso);
    if then.is_nan() {
        return iso.to_string();
    }
    format::relative_from_diff((then - js_sys::Date::now()) / 1000.0)
}

/// F-25.7: antigüedad en días de una fecha ISO (`NaN` si no se puede leer).
pub fn age_days(iso: &str) -> f64 {
    (js_sys::Date::now() - js_sys::Date::parse(iso)) / 86_400_000.0
}

/// `05 mar 2024, 14:30` en hora local.
pub fn format_date(iso: &str) -> String {
    let d = js_sys::Date::new(&iso.into());
    if d.get_time().is_nan() {
        return iso.to_string();
    }
    format::format_date_parts(
        d.get_full_year() as i32,
        d.get_month() + 1,
        d.get_date(),
        d.get_hours(),
        d.get_minutes(),
    )
}

/// Fecha completa en el formato del idioma de la app (para `title`).
pub fn locale_string(iso: &str) -> String {
    let d = js_sys::Date::new(&iso.into());
    let locale = match crate::i18n::language().get_untracked() {
        Language::En => "en",
        Language::Es => "es",
    };
    String::from(d.to_locale_string(locale, &wasm_bindgen::JsValue::UNDEFINED))
}

fn root() -> Option<web_sys::Element> {
    web_sys::window()?.document()?.document_element()
}

/// Fija `data-theme` en `<html>` (resolviendo «según el sistema»).
pub fn apply_theme(theme: &Theme) {
    let value = match theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
        Theme::System => {
            let light = web_sys::window()
                .and_then(|w| {
                    w.match_media("(prefers-color-scheme: light)")
                        .ok()
                        .flatten()
                })
                .is_some_and(|m| m.matches());
            if light { "light" } else { "dark" }
        }
    };
    if let Some(r) = root() {
        let _ = r.set_attribute("data-theme", value);
    }
}

/// F-33.9 (#394): ¿el tema de la app resuelto es oscuro?
pub fn app_is_dark() -> bool {
    match root()
        .and_then(|r| r.get_attribute("data-theme"))
        .as_deref()
    {
        Some("light") => false,
        Some("dark") => true,
        _ => web_sys::window()
            .and_then(|w| w.match_media("(prefers-color-scheme: dark)").ok().flatten())
            .is_none_or(|m| m.matches()),
    }
}

/// F-33.9 (#394): fija `data-code-theme` en `<html>` resolviendo «seguir el tema de la app».
pub fn apply_syntax_theme(theme: &SyntaxTheme) {
    let value = crate::syntax::resolved_code_theme(*theme, app_is_dark());
    if let Some(r) = root() {
        let _ = r.set_attribute("data-code-theme", value);
    }
}

/// Fija `data-platform` en `<html>`.
pub fn apply_platform(platform: &str) {
    if let Some(r) = root() {
        let _ = r.set_attribute("data-platform", platform);
    }
}

/// Copia texto al portapapeles.
pub fn copy_to_clipboard(text: &str) {
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().clipboard().write_text(text);
    }
}
