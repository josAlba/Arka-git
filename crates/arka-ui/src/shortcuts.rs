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
    /// `navigator.platform`, `navigator.userAgent` o `EnvironmentDto.platform`
    /// (`MacIntel`, `Macintosh`, `darwin`, `macos`, `iPad`…). #280: todo lo de Apple usa ⌘.
    pub fn from_platform(platform: &str) -> Self {
        let name = platform.to_ascii_lowercase();
        if ["mac", "darwin", "iphone", "ipad"]
            .iter()
            .any(|apple| name.contains(apple))
        {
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
    /// #280: fetch del repositorio activo.
    Fetch,
    /// #280: pull del repositorio activo.
    Pull,
    /// #280: push del repositorio activo.
    Push,
    /// #361: «Añadir repositorio» (abrir, clonar, crear…).
    AddRepository,
    /// #384: enfocar el buscador de la barra lateral.
    SidebarSearch,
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
        action: ShortcutAction::AddRepository,
        chord: "Mod+T",
        label_key: "shortcuts.add_repository",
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
    // #280: Mod+Shift+F/L/P no chocan con nada (Mod+F es la búsqueda del grafo inmersivo,
    // que ignora Shift; Ctrl+Shift+U se evita porque IBus lo reserva en Linux).
    ShortcutSpec {
        action: ShortcutAction::Fetch,
        chord: "Mod+Shift+F",
        label_key: "shortcuts.fetch",
        group_key: "shortcuts.group_repository",
    },
    ShortcutSpec {
        action: ShortcutAction::Pull,
        chord: "Mod+Shift+L",
        label_key: "shortcuts.pull",
        group_key: "shortcuts.group_repository",
    },
    ShortcutSpec {
        action: ShortcutAction::Push,
        chord: "Mod+Shift+P",
        label_key: "shortcuts.push",
        group_key: "shortcuts.group_repository",
    },
    // #384: Mod+Shift+B (de «barra»); Mod+Shift+F ya es Traer y Mod+F, la búsqueda del grafo.
    ShortcutSpec {
        action: ShortcutAction::SidebarSearch,
        chord: "Mod+Shift+B",
        label_key: "shortcuts.sidebar_search",
        group_key: "shortcuts.group_navigation",
    },
    ShortcutSpec {
        action: ShortcutAction::GraphFocus,
        chord: "G",
        label_key: "shortcuts.graph_focus",
        group_key: "shortcuts.group_graph",
    },
];

/// #280: teclas que solo actúan con el foco en el grafo (no son atajos globales, así que no
/// pasan por `resolve`), para que la ayuda las documente junto a `G`.
pub struct ContextKeys {
    /// Alternativas equivalentes, en sintaxis canónica.
    pub chords: &'static [&'static str],
    pub label_key: &'static str,
}

pub const GRAPH_KEYS: &[ContextKeys] = &[
    ContextKeys {
        chords: &["Up", "Down"],
        label_key: "shortcuts.graph_move",
    },
    ContextKeys {
        chords: &["Home", "End"],
        label_key: "shortcuts.graph_ends",
    },
    ContextKeys {
        chords: &["Enter", "Space"],
        label_key: "shortcuts.graph_open",
    },
    ContextKeys {
        chords: &["Left", "Right"],
        label_key: "shortcuts.graph_parents",
    },
    ContextKeys {
        chords: &["Tab", "Shift+Tab"],
        label_key: "shortcuts.graph_lines",
    },
    ContextKeys {
        chords: &["Plus", "Minus"],
        label_key: "shortcuts.graph_zoom",
    },
    ContextKeys {
        chords: &["0"],
        label_key: "shortcuts.graph_fit",
    },
    ContextKeys {
        chords: &["F"],
        label_key: "shortcuts.graph_fullscreen",
    },
    ContextKeys {
        chords: &["Mod+F"],
        label_key: "shortcuts.graph_search",
    },
    ContextKeys {
        chords: &["Esc"],
        label_key: "shortcuts.graph_close",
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
        "plus" => "+".into(),
        "minus" => "-".into(),
        _ => part.to_string(),
    }
}

impl Chord {
    /// En muchos teclados los símbolos se escriben con Shift (`/` es Shift+7 en español y alemán):
    /// si el atajo es un símbolo sin Shift, llevarlo pulsado solo dice cómo se escribió la tecla.
    fn shift_is_layout(&self) -> bool {
        let mut chars = self.key.chars();
        !self.shift
            && matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_alphanumeric() && c != ' ')
    }

    pub fn matches(&self, event: &KeyEventInfo) -> bool {
        let modifier = if self.mod_key {
            event.ctrl || event.meta
        } else {
            event.ctrl == self.ctrl && event.meta == self.meta
        };
        modifier
            && event.alt == self.alt
            && (event.shift == self.shift || (event.shift && self.shift_is_layout()))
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

/// Etiqueta legible de un atajo, con símbolos nativos en macOS: `⌘⇧K` frente a `Ctrl+Shift+K`.
/// #280: las letras siempre en mayúscula y las teclas con nombre escritas igual en todas partes.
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
    parts.push(display_key(&chord.key, platform));
    if mac { parts.concat() } else { parts.join("+") }
}

/// #280: versión para lectores de pantalla, con los nombres de las teclas en vez de símbolos
/// (`Cmd+Shift+K`); fuera de macOS coincide con `display_chord`.
pub fn spoken_chord(chord: &Chord, platform: Platform) -> String {
    if platform != Platform::Mac {
        return display_chord(chord, platform);
    }
    let mut parts: Vec<String> = Vec::new();
    if chord.ctrl {
        parts.push("Control".into());
    }
    if chord.meta || chord.mod_key {
        parts.push("Cmd".into());
    }
    if chord.alt {
        parts.push("Option".into());
    }
    if chord.shift {
        parts.push("Shift".into());
    }
    parts.push(match chord.key.as_str() {
        "Enter" => "Return".into(),
        _ => display_key(&chord.key, Platform::Other),
    });
    parts.join("+")
}

fn display_key(key: &str, platform: Platform) -> String {
    match key {
        " " => ts("shortcuts.key_space").to_string(),
        "ArrowUp" => "↑".into(),
        "ArrowDown" => "↓".into(),
        "ArrowLeft" => "←".into(),
        "ArrowRight" => "→".into(),
        "Escape" => "Esc".into(),
        "Enter" if platform == Platform::Mac => "↩".into(),
        "Tab" if platform == Platform::Mac => "⇥".into(),
        other if other.chars().count() == 1 => other.to_uppercase(),
        other => other.to_string(),
    }
}

/// #280: etiqueta de una combinación en sintaxis canónica (`Mod+Shift+F`, `Esc`, `Plus`…).
/// Si no se puede interpretar se devuelve tal cual, para no perder información en la ayuda.
pub fn display_canonical(chord: &str, platform: Platform) -> String {
    parse_chord(chord)
        .map(|parsed| display_chord(&parsed, platform))
        .unwrap_or_else(|_| chord.to_string())
}

/// #280: como `display_canonical`, pero para `aria-label`.
pub fn spoken_canonical(chord: &str, platform: Platform) -> String {
    parse_chord(chord)
        .map(|parsed| spoken_chord(&parsed, platform))
        .unwrap_or_else(|_| chord.to_string())
}

/// #280: sintaxis canónica del atajo de una acción (para pintarlo con `Kbd`).
pub fn chord_for(action: ShortcutAction) -> Option<&'static str> {
    REGISTRY
        .iter()
        .find(|spec| spec.action == action)
        .map(|spec| spec.chord)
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
    /// Alternativas en sintaxis canónica (se pintan con `Kbd`).
    pub chords: Vec<&'static str>,
    /// Las mismas, ya escritas para la plataforma.
    pub keys: Vec<String>,
    pub label: &'static str,
}

#[derive(Clone, PartialEq, Eq)]
pub struct HelpGroup {
    pub title: &'static str,
    pub items: Vec<HelpItem>,
}

fn help_item(chords: &[&'static str], label_key: &'static str, platform: Platform) -> HelpItem {
    HelpItem {
        chords: chords.to_vec(),
        keys: chords
            .iter()
            .map(|chord| display_canonical(chord, platform))
            .collect(),
        label: ts(label_key),
    }
}

fn push_item(groups: &mut Vec<HelpGroup>, title: &'static str, item: HelpItem) {
    if let Some(group) = groups.iter_mut().find(|g| g.title == title) {
        group.items.push(item);
    } else {
        groups.push(HelpGroup {
            title,
            items: vec![item],
        });
    }
}

/// Agrupa el registro para el diálogo «Atajos de teclado». #280: la sección «Grafo» añade
/// las teclas que solo funcionan con el foco en el grafo.
pub fn help_groups(platform: Platform) -> Vec<HelpGroup> {
    let mut groups: Vec<HelpGroup> = Vec::new();
    for spec in REGISTRY {
        let item = help_item(&[spec.chord], spec.label_key, platform);
        push_item(&mut groups, ts(spec.group_key), item);
    }
    for keys in GRAPH_KEYS {
        let item = help_item(keys.chords, keys.label_key, platform);
        push_item(&mut groups, ts("shortcuts.group_graph"), item);
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i361_mod_t_opens_add_repository() {
        assert_eq!(chord_for(ShortcutAction::AddRepository), Some("Mod+T"));
        assert_eq!(
            resolve(&event("t", true, false), false),
            Some(ShortcutAction::AddRepository)
        );
        assert_eq!(
            resolve(&event("t", true, false), true),
            None,
            "no interrumpe la escritura"
        );
    }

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
    fn f_53_la_ayuda_se_abre_en_teclados_donde_la_barra_lleva_shift() {
        // Español y alemán: Ctrl+Shift+7 llega como `/` con Shift.
        let shifted = KeyEventInfo {
            shift: true,
            ..event("/", true, false)
        };
        assert_eq!(resolve(&shifted, false), Some(ShortcutAction::Help));
        assert_eq!(
            resolve(&event("/", true, false), false),
            Some(ShortcutAction::Help)
        );
    }

    #[test]
    fn f_53_shift_sigue_distinguiendo_letras_y_numeros() {
        for key in ["k", "j", "1", "Enter"] {
            let shifted = KeyEventInfo {
                shift: true,
                ..event(key, true, false)
            };
            assert_eq!(resolve(&shifted, false), None, "{key}");
        }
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
        assert_eq!(display_chord(&chord, Platform::Mac), "⌘⇧K");
        assert_eq!(display_chord(&chord, Platform::Other), "Ctrl+Shift+K");
    }

    #[test]
    fn f_53_la_ayuda_agrupa_sin_duplicar_secciones() {
        let groups = help_groups(Platform::Other);
        assert_eq!(groups.len(), 5);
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
            Some("⌘Q")
        );
        let general = &help_groups(Platform::Other)[0];
        assert!(general.items.iter().any(|item| item.keys == ["Ctrl+Q"]));
    }

    #[test]
    fn f_53_plataforma_por_nombre() {
        assert_eq!(Platform::from_platform("MacIntel"), Platform::Mac);
        assert_eq!(
            Platform::from_platform("x86_64-pc-linux-gnu"),
            Platform::Other
        );
    }

    fn shifted(key: &str, ctrl: bool, meta: bool) -> KeyEventInfo {
        KeyEventInfo {
            shift: true,
            ..event(key, ctrl, meta)
        }
    }

    #[test]
    fn issue_280_detecta_el_so_por_user_agent() {
        let mac = "MacIntel Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5) AppleWebKit/605.1.15";
        assert_eq!(Platform::from_platform(mac), Platform::Mac);
        assert_eq!(Platform::from_platform("darwin"), Platform::Mac);
        assert_eq!(Platform::from_platform("iPad"), Platform::Mac);
        let windows = "Win32 Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36";
        assert_eq!(Platform::from_platform(windows), Platform::Other);
        let linux = "Linux x86_64 Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36";
        assert_eq!(Platform::from_platform(linux), Platform::Other);
        assert_eq!(Platform::from_platform(""), Platform::Other);
    }

    #[test]
    fn issue_280_fetch_pull_y_push_tienen_atajo() {
        assert_eq!(
            resolve(&shifted("F", true, false), false),
            Some(ShortcutAction::Fetch)
        );
        assert_eq!(
            resolve(&shifted("L", false, true), false),
            Some(ShortcutAction::Pull)
        );
        assert_eq!(
            resolve(&shifted("P", true, false), false),
            Some(ShortcutAction::Push)
        );
        // No se disparan escribiendo ni sin Shift (Mod+F es la búsqueda del grafo).
        assert_eq!(resolve(&shifted("P", true, false), true), None);
        assert_eq!(resolve(&event("f", true, false), false), None);
        assert_eq!(
            display_shortcut(ShortcutAction::Fetch, Platform::Mac).as_deref(),
            Some("⌘⇧F")
        );
        assert_eq!(
            display_shortcut(ShortcutAction::Push, Platform::Other).as_deref(),
            Some("Ctrl+Shift+P")
        );
    }

    #[test]
    fn issue_280_el_registro_no_tiene_combinaciones_repetidas() {
        let chords: Vec<Chord> = REGISTRY
            .iter()
            .map(|spec| parse_chord(spec.chord).expect("válido"))
            .collect();
        for (i, a) in chords.iter().enumerate() {
            for b in &chords[i + 1..] {
                assert_ne!(a, b, "atajo repetido en el registro");
            }
        }
        // Ni pisan las teclas del grafo.
        for keys in GRAPH_KEYS {
            for chord in keys.chords {
                let parsed = parse_chord(chord).expect("tecla del grafo válida");
                assert!(
                    !chords.contains(&parsed),
                    "{chord} choca con un atajo global"
                );
            }
        }
    }

    #[test]
    fn issue_280_escritura_consistente_de_las_teclas() {
        for (chord, mac, other) in [
            ("Mod+K", "⌘K", "Ctrl+K"),
            ("Mod+Enter", "⌘↩", "Ctrl+Enter"),
            ("Esc", "Esc", "Esc"),
            ("Shift+Tab", "⇧⇥", "Shift+Tab"),
            ("Plus", "+", "+"),
            ("Up", "↑", "↑"),
            ("Space", "Espacio", "Espacio"),
            ("g", "G", "G"),
        ] {
            assert_eq!(display_canonical(chord, Platform::Mac), mac, "{chord}");
            assert_eq!(display_canonical(chord, Platform::Other), other, "{chord}");
        }
        assert_eq!(
            spoken_canonical("Mod+Shift+K", Platform::Mac),
            "Cmd+Shift+K"
        );
        assert_eq!(spoken_canonical("Mod+Enter", Platform::Mac), "Cmd+Return");
        assert_eq!(
            spoken_canonical("Mod+Shift+K", Platform::Other),
            "Ctrl+Shift+K"
        );
        assert_eq!(chord_for(ShortcutAction::Palette), Some("Mod+K"));
    }

    #[test]
    fn issue_280_la_ayuda_incluye_la_seccion_grafo() {
        let groups = help_groups(Platform::Other);
        let graph = groups
            .iter()
            .find(|g| g.title == "Grafo")
            .expect("sección Grafo");
        assert!(graph.items.iter().any(|item| item.keys == ["G"]));
        assert!(graph.items.iter().any(|item| item.keys == ["↑", "↓"]));
        assert!(graph.items.iter().any(|item| item.keys == ["Ctrl+F"]));
        let repo = groups
            .iter()
            .find(|g| g.title == "Repositorio")
            .expect("sección Repositorio");
        assert_eq!(repo.items.len(), 3);
        assert!(
            groups
                .iter()
                .flat_map(|g| &g.items)
                .all(|item| item.keys.len() == item.chords.len())
        );
    }
}
