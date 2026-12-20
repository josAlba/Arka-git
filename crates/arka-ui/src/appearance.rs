//! Preferencias locales compartidas por la ventana principal y el asistente.
use crate::{
    components::ui::Toggle,
    i18n::t,
    icons::Icon,
    store::{load_pref, save_pref},
};
use leptos::prelude::*;
use wasm_bindgen::{JsCast, closure::Closure};

thread_local! {
    static CURRENT: std::cell::Cell<Appearance> = std::cell::Cell::new(Appearance::default());
}
const KEY: &str = "arka.appearance";
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Appearance {
    glass: bool,
    opacity: u8,
    typing: bool,
    style: u8,
    intensity: u8,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            glass: false,
            opacity: 72,
            typing: true,
            style: 1,
            intensity: 1,
        }
    }
}

impl Appearance {
    fn read() -> Self {
        let mut value: Self = load_pref(KEY)
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        value.opacity = value.opacity.clamp(30, 100);
        value.intensity = value.intensity.min(2);
        value.style = value.style.min(2);
        value
    }
    fn apply(self) {
        CURRENT.set(self);
        if let Some(root) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = root.set_attribute("data-glass", if self.glass { "true" } else { "false" });
            if let Some(el) = root.dyn_ref::<web_sys::HtmlElement>() {
                let _ = el
                    .style()
                    .set_property("--glass-opacity", &format!("{}%", self.opacity));
            }
        }
    }
}

pub fn install() {
    Appearance::read().apply();
    // Un único listener durante la vida de la ventana.
    if let Some(w) = web_sys::window() {
        let handler = Closure::<dyn Fn()>::new(|| Appearance::read().apply());
        if w.add_event_listener_with_callback("storage", handler.as_ref().unchecked_ref())
            .is_ok()
        {
            handler.forget();
        }
    }
}

#[component]
pub fn VisualSettings() -> impl IntoView {
    let prefs = RwSignal::new(Appearance::read());
    Effect::new(move |_| {
        let p = prefs.get();
        p.apply();
        if let Ok(value) = serde_json::to_string(&p) {
            save_pref(KEY, &value);
        }
    });
    let group = move |style: bool, title: fn() -> String, names: [fn() -> String; 3]| {
        view! {
            <div class="visual-choice">
                <strong>{title}</strong>
                <div class="segmented" role="group" aria-label=title>
                {names.into_iter().zip(0u8..).map(|(name,i)|view!{
                    <button type="button" class="segmented-option" disabled=move ||!prefs.get().typing
                        aria-pressed=move || {let p=prefs.get(); ((if style {p.style}else{p.intensity})==i).to_string()}
                        on:click=move |_|prefs.update(|p|if style {p.style=i}else{p.intensity=i})>
                        {name}
                    </button>
                }).collect_view()}
                </div>
            </div>
        }
    };
    view! {
        <div class="visual-settings">
            <div class="glass-options">
                <Toggle label=move || t("visual.glass") checked=move ||prefs.get().glass on_change=move |v|prefs.update(|p|p.glass=v) />
                <label>{move || t("visual.opacity")}
                    <input type="range" min="30" max="100" step="1" disabled=move ||!prefs.get().glass
                        prop:value=move ||prefs.get().opacity.to_string()
                        on:input=move |e|if let Ok(v)=event_target_value(&e).parse(){prefs.update(|p|p.opacity=v)}/>
                    <output>{move ||format!("{}%",prefs.get().opacity)}</output>
                </label>
            </div>
            <Toggle label=move || t("visual.typing") checked=move ||prefs.get().typing on_change=move |v|prefs.update(|p|p.typing=v) />
            <p class="muted settings-help">{move ||t("visual.help")}</p>
            <div class="visual-groups">
                {group(true,||t("visual.style"),[||"Git".to_owned(),||t("visual.developer"),||t("visual.pixel")])}
                {group(false,||t("visual.intensity"),[||t("visual.low"),||t("visual.medium"),||t("visual.high")])}
            </div>
        </div>
    }
}

#[derive(Clone, Copy)]
pub struct Sparks {
    particles: RwSignal<Vec<(u32, u8)>>,
    next: StoredValue<u32>,
}
impl Sparks {
    pub fn new() -> Self {
        Self {
            particles: RwSignal::new(vec![]),
            next: StoredValue::new(0),
        }
    }
    pub fn emit(self) {
        let p = CURRENT.get();
        if !p.typing
            || window()
                .match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
                .is_some_and(|m| m.matches())
        {
            return;
        }
        let start = self.next.get_value();
        let end = start + 1 + u32::from(p.intensity);
        self.next.set_value(end);
        self.particles.update(|v| {
            v.extend((start..end).map(|id| (id, p.style)));
            v.retain(|(id, _)| end - id <= 24);
        });
        set_timeout(
            move || {
                self.particles
                    .try_update(|v| v.retain(|(id, _)| *id >= end));
            },
            std::time::Duration::from_millis(850),
        );
    }
    pub fn layer(self) -> impl IntoView {
        view! {
            <div class="typing-layer" aria-hidden="true">
                <For each=move ||self.particles.get() key=|(id,_)|*id children=move |(id,style)|{
                    let symbol = if style == 2 {
                        let glyphs = ["</>", "{}", ">_", "++", "=>", "[]"];
                        glyphs[id as usize % glyphs.len()].into_any()
                    } else {
                        let names = crate::assistant_state::typing_icons(style);
                        view! { <Icon name=names[id as usize % names.len()] /> }.into_any()
                    };
                    let offset=format!("left:{}%;--drift:{}px;--lift:-{}px",9+(id*47)%82, (id*23%45) as i32-22, 38+id*17%44);
                    view!{ <span class=format!("typing-spark style-{style} tint-{}",id%3) style=offset>
                        {symbol}
                    </span> }
                }/>
            </div>
        }
    }
}
