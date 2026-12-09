//! F-53: registro central de atajos y resolución de eventos de teclado (lógica pura).
//!
//! La UI lee el mismo registro para ejecutar atajos y para pintar la ayuda, de modo que
//! no existan dos listas que se puedan desincronizar.

use crate::i18n::ts;

/// Plataforma usada para mostrar los atajos con sus símbolos nativos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Mac,
    Other,
}

impl Platform {
    /// `navigator.platform` / `EnvironmentDto.platform` con nombres como `MacIntel`.
    pub fn from_platform(platform: &str) -> Self {
        if platform.to_ascii_lowercase().contains("mac") {
            Self::Mac
        } else {
            Self::Other
        }
    }
}

/// Acciones que el registro puede disparar. Las mismas variantes identifican el comando
/// equivalente en la paleta (F-53).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    Palette,
    Help,
    Terminal,
    Assistant,
    Commit,
    ViewHistory,
    ViewChanges,
    ViewActivity,
    ViewGitHub,
    ViewHealth,
    Settings,
    /// F-02.5 (#173): grafo inmersivo (solo actúa con el Historial visible).
    GraphFocus,
    /// F-42.3: salir de verdad (con confirmación si hay operaciones en curso).
    Quit,
}

impl ShortcutAction {
    /// Solo la propia paleta puede abrirse aunque el foco esté en un campo de texto.
    pub fn allowed_while_typing(self) -> bool {
        // F-42.3: salir funciona también con el foco en un campo, como en cualquier app.
        matches!(self, Self::Palette | Self::Quit)
    }
}

pub struct ShortcutSpec {
    pub action: ShortcutAction,
    /// Sintaxis canónica: `Mod+K`, `Mod+Shift+Enter`, `Ctrl+,`…
    pub chord: &'static str,
    /// Clave i18n de la etiqueta visible en la ayuda.
    pub label_key: &'static str,
    /// Clave i18n del grupo de la ayuda.
    pub group_key: &'static str,
}

/// Fuente de verdad única de los atajos globales.
pub const REGISTRY: &[ShortcutSpec] = &[
    ShortcutSpec {
        action: ShortcutAction::Palette,
        chord: "Mod+K",
        label_key: "shortcuts.palette",
        group_key: "shortcuts.group_general",
    },
    ShortcutSpec {
        action: ShortcutAction::Help,
        chord: "Mod+/",
        label_key: "shortcuts.help",
        group_key: "shortcuts.group_general",
    },
    ShortcutSpec {
        action: ShortcutAction::Settings,
        chord: "Mod+,",
        label_key: "shortcuts.settings",
        group_key: "shortcuts.group_general",
    },
    ShortcutSpec {
        action: ShortcutAction::Quit,
        chord: "Mod+Q",
        label_key: "shortcuts.quit",
        group_key: "shortcuts.group_general",
    },
    ShortcutSpec {
        action: ShortcutAction::Terminal,
        chord: "Mod+J",
        label_key: "shortcuts.terminal",
        group_key: "shortcuts.group_navigation",
    },
    ShortcutSpec {
        action: ShortcutAction::Assistant,
        chord: "Mod+I",
        label_key: "shortcuts.assistant",
        group_key: "shortcuts.group_navigation",
    },
    ShortcutSpec {
        action: ShortcutAction::Commit,
        chord: "Mod+Enter",
        label_key: "shortcuts.commit",
        group_key: "shortcuts.group_navigation",
    },
    ShortcutSpec {
        action: ShortcutAction::ViewHistory,
        chord: "Mod+1",
        label_key: "shortcuts.view_history",
        group_key: "shortcuts.group_views",
    },
    ShortcutSpec {
        action: ShortcutAction::ViewChanges,
        chord: "Mod+2",
        label_key: "shortcuts.view_changes",
        group_key: "shortcuts.group_views",
    },
    ShortcutSpec {
        action: ShortcutAction::ViewActivity,
        chord: "Mod+3",
        label_key: "shortcuts.view_activity",
        group_key: "shortcuts.group_views",
    },
    ShortcutSpec {
        action: ShortcutAction::ViewGitHub,
        chord: "Mod+4",
        label_key: "shortcuts.view_github",
        group_key: "shortcuts.group_views",
    },
    ShortcutSpec {
        action: ShortcutAction::ViewHealth,
        chord: "Mod+5",
        label_key: "shortcuts.view_health",
        group_key: "shortcuts.group_views",
    },
    ShortcutSpec {
        action: ShortcutAction::GraphFocus,
        chord: "G",
        label_key: "shortcuts.graph_focus",
        group_key: "shortcuts.group_views",
    },
];

/// Combinación de teclas ya interpretada.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Chord {
    pub key: String,
    /// `Mod` = Ctrl en Windows/Linux y Cmd en macOS (acepta cualquiera de los dos).
    pub mod_key: bool,
    pub ctrl: bool,
    pub meta: bool,
    pub alt: bool,
    pub shift: bool,
}

/// Datos mínimos de un `KeyboardEvent` para poder probar la resolución sin DOM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyEventInfo {
    pub key: String,
    pub ctrl: bool,
    pub meta: bool,
    pub alt: bool,
    pub shift: bool,
}

/// Interpreta `Mod+K`, `Ctrl+Shift+Enter`, `Mod+,`…
pub fn parse_chord(input: &str) -> Result<Chord, String> {
    let mut chord = Chord::default();
    let mut key: Option<String> = None;
    for part in input.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "mod" => chord.mod_key = true,
            "ctrl" | "control" => chord.ctrl = true,
            "cmd" | "command" | "meta" | "super" => chord.meta = true,
            "alt" | "option" | "opt" => chord.alt = true,
            "shift" => chord.shift = true,
            _ => {
                if key.is_some() {
                    return Err(format!("tecla duplicada en «{input}»"));
                }
                key = Some(normalize_key(part));
            }
        }
    }
    if chord.mod_key && (chord.ctrl || chord.meta) {
        return Err(format!("«Mod» no se combina con Ctrl/Cmd en «{input}»"));
    }
    chord.key = key.ok_or_else(|| format!("falta la tecla final en «{input}»"))?;
    Ok(chord)
}

fn normalize_key(part: &str) -> String {
    let mut chars = part.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return c.to_lowercase().to_string();
    }
    match part.to_ascii_lowercase().as_str() {
        "enter" | "return" => "Enter".into(),
        "escape" | "esc" => "Escape".into(),
        "space" | "spacebar" => " ".into(),
        "tab" => "Tab".into(),
        "backspace" => "Backspace".into(),
        "delete" | "del" => "Delete".into(),
        "up" | "arrowup" => "ArrowUp".into(),
        "down" | "arrowdown" => "ArrowDown".into(),
        "left" | "arrowleft" => "ArrowLeft".into(),
        "right" | "arrowright" => "ArrowRight".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        _ => part.to_string(),
    }
}

impl Chord {
    pub fn matches(&self, event: &KeyEventInfo) -> bool {
        let modifier = if self.mod_key {
            event.ctrl || event.meta
        } else {
            event.ctrl == self.ctrl && event.meta == self.meta
        };
        modifier
            && event.alt == self.alt
            && event.shift == self.shift
            && event.key.eq_ignore_ascii_case(&self.key)
    }
}

/// Devuelve la acción registrada que corresponde al evento.
///
/// Mientras el foco está en un campo de texto solo se permite la propia paleta.
pub fn resolve(event: &KeyEventInfo, typing: bool) -> Option<ShortcutAction> {
    REGISTRY.iter().find_map(|spec| {
        if typing && !spec.action.allowed_while_typing() {
            return None;
        }
        let chord = parse_chord(spec.chord).ok()?;
        chord.matches(event).then_some(spec.action)
    })
}

/// Etiqueta legible de un atajo, con símbolos nativos en macOS.
pub fn display_chord(chord: &Chord, platform: Platform) -> String {
    let mac = platform == Platform::Mac;
    let mut parts = Vec::new();
    if chord.ctrl {
        parts.push(if mac { "⌃" } else { "Ctrl" }.to_string());
    }
    if chord.meta {
        parts.push(if mac { "⌘" } else { "Meta" }.to_string());
    }
    if chord.mod_key {
        parts.push(if mac { "⌘" } else { "Ctrl" }.to_string());
    }
    if chord.alt {
        parts.push(if mac { "⌥" } else { "Alt" }.to_string());
    }
    if chord.shift {
        parts.push(if mac { "⇧" } else { "Shift" }.to_string());
    }
    parts.push(display_key(&chord.key));
    if mac { parts.concat() } else { parts.join("+") }
}

fn display_key(key: &str) -> String {
    match key {
        " " => "Espacio".into(),
        "ArrowUp" => "↑".into(),
        "ArrowDown" => "↓".into(),
        "ArrowLeft" => "←".into(),
        "ArrowRight" => "→".into(),
        other => other.to_string(),
    }
}

pub fn display_shortcut(action: ShortcutAction, platform: Platform) -> Option<String> {
    let spec = REGISTRY.iter().find(|s| s.action == action)?;
    let chord = parse_chord(spec.chord).ok()?;
    Some(display_chord(&chord, platform))
}

/// Un evento originado en un input/textarea/select/contenteditable no debe disparar atajos
/// globales (salvo la paleta, que se filtra en `resolve`).
pub fn is_typing_target(tag_name: &str, contenteditable: bool) -> bool {
    contenteditable
        || matches!(
            tag_name.to_ascii_uppercase().as_str(),
            "INPUT" | "TEXTAREA" | "SELECT"
        )
}

#[derive(Clone, PartialEq, Eq)]
pub struct HelpItem {
    pub keys: String,
    pub label: &'static str,
}

#[derive(Clone, PartialEq, Eq)]
pub struct HelpGroup {
    pub title: &'static str,
    pub items: Vec<HelpItem>,
}

/// Agrupa el registro para el diálogo «Atajos de teclado».
pub fn help_groups(platform: Platform) -> Vec<HelpGroup> {
    let mut groups: Vec<HelpGroup> = Vec::new();
    for spec in REGISTRY {
        let keys = parse_chord(spec.chord)
            .map(|chord| display_chord(&chord, platform))
            .unwrap_or_else(|_| spec.chord.to_string());
        let group_title = ts(spec.group_key);
        let label = ts(spec.label_key);
        if let Some(group) = groups.iter_mut().find(|g| g.title == group_title) {
            group.items.push(HelpItem { keys, label });
        } else {
            groups.push(HelpGroup {
                title: group_title,
                items: vec![HelpItem { keys, label }],
            });
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(key: &str, ctrl: bool, meta: bool) -> KeyEventInfo {
        KeyEventInfo {
            key: key.into(),
            ctrl,
            meta,
            alt: false,
            shift: false,
        }
    }

    #[test]
    fn f_53_parsea_mod_k() {
        let chord = parse_chord("Mod+K").expect("válido");
        assert_eq!(chord.key, "k");
        assert!(chord.mod_key);
        assert!(!chord.shift);
    }

    #[test]
    fn f_53_parsea_ctrl_shift_enter() {
        let chord = parse_chord("Ctrl+Shift+Enter").expect("válido");
        assert_eq!(chord.key, "Enter");
        assert!(chord.ctrl);
        assert!(chord.shift);
        assert!(!chord.mod_key);
    }

    #[test]
    fn f_53_rechaza_mod_mezclado_con_ctrl() {
        assert!(parse_chord("Mod+Ctrl+K").is_err());
        assert!(parse_chord("Mod+").is_err());
    }

    #[test]
    fn f_53_mod_acepta_ctrl_o_cmd() {
        let chord = parse_chord("Mod+K").expect("válido");
        assert!(chord.matches(&event("k", true, false)));
        assert!(chord.matches(&event("K", false, true)));
        assert!(!chord.matches(&event("k", false, false)));
    }

    #[test]
    fn f_53_ctrl_explicito_no_acepta_cmd() {
        let chord = parse_chord("Ctrl+J").expect("válido");
        assert!(chord.matches(&event("j", true, false)));
        assert!(!chord.matches(&event("j", false, true)));
    }

    #[test]
    fn f_53_resuelve_atajos_del_registro() {
        assert_eq!(
            resolve(&event("k", true, false), false),
            Some(ShortcutAction::Palette)
        );
        assert_eq!(
            resolve(&event("j", false, true), false),
            Some(ShortcutAction::Terminal)
        );
        assert_eq!(
            resolve(&event("Enter", true, false), false),
            Some(ShortcutAction::Commit)
        );
        assert_eq!(
            resolve(&event("1", true, false), false),
            Some(ShortcutAction::ViewHistory)
        );
        assert_eq!(
            resolve(&event("5", true, false), false),
            Some(ShortcutAction::ViewHealth)
        );
    }

    #[test]
    fn f_02_5_g_abre_el_grafo_inmersivo_sin_modificadores() {
        assert_eq!(
            resolve(&event("g", false, false), false),
            Some(ShortcutAction::GraphFocus)
        );
        assert_eq!(resolve(&event("g", false, false), true), None);
        assert_eq!(resolve(&event("g", true, false), false), None);
    }

    #[test]
    fn f_53_mientras_se_escribe_solo_funciona_la_paleta() {
        assert_eq!(
            resolve(&event("k", true, false), true),
            Some(ShortcutAction::Palette)
        );
        assert_eq!(resolve(&event("j", true, false), true), None);
        assert_eq!(resolve(&event("Enter", true, false), true), None);
    }

    #[test]
    fn f_53_detecta_campos_de_texto() {
        assert!(is_typing_target("INPUT", false));
        assert!(is_typing_target("textarea", false));
        assert!(is_typing_target("DIV", true));
        assert!(!is_typing_target("BUTTON", false));
        assert!(!is_typing_target("DIV", false));
    }

    #[test]
    fn f_53_muestra_simbolos_nativos_en_mac() {
        let chord = parse_chord("Mod+Shift+K").expect("válido");
        assert_eq!(display_chord(&chord, Platform::Mac), "⌘⇧k");
        assert_eq!(display_chord(&chord, Platform::Other), "Ctrl+Shift+k");
    }

    #[test]
    fn f_53_la_ayuda_agrupa_sin_duplicar_secciones() {
        let groups = help_groups(Platform::Other);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].title, "General");
        assert!(groups.iter().all(|g| !g.items.is_empty()));
        let titles: Vec<_> = groups.iter().map(|g| g.title).collect();
        let mut dedup = titles.clone();
        dedup.dedup();
        assert_eq!(titles, dedup);
    }

    #[test]
    fn f_42_6_mod_q_sale_tambien_escribiendo_y_sale_en_la_ayuda() {
        assert_eq!(
            resolve(&event("q", true, false), false),
            Some(ShortcutAction::Quit)
        );
        assert_eq!(
            resolve(&event("q", false, true), true),
            Some(ShortcutAction::Quit),
            "Cmd+Q con el foco en un campo"
        );
        assert_eq!(resolve(&event("q", false, false), false), None);
        assert_eq!(
            display_shortcut(ShortcutAction::Quit, Platform::Mac).as_deref(),
            Some("⌘q")
        );
        let general = &help_groups(Platform::Other)[0];
        assert!(general.items.iter().any(|item| item.keys == "Ctrl+q"));
    }

    #[test]
    fn f_53_plataforma_por_nombre() {
        assert_eq!(Platform::from_platform("MacIntel"), Platform::Mac);
        assert_eq!(
            Platform::from_platform("x86_64-pc-linux-gnu"),
            Platform::Other
        );
    }
}
