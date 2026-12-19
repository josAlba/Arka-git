//! #360: color semántico de cada acción.
//!
//! Una acción tiene el mismo tono en la barra del repositorio, la paleta de comandos y los menús.
//! El tono se pinta como un degradado suave sobre el trazo del icono (no sobre el texto ni el fondo).
//! Cada tono tiene dos colores (`--tone-<clave>-from` y `--tone-<clave>-to`) en el tema oscuro y en
//! el claro, definidos en `styles.css`; `ToneDefs` (en `icons.rs`) declara los degradados SVG.

use crate::commands::CommandId;

/// Familia de color de una acción.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Traer del remoto sin integrar.
    Fetch,
    /// Actualizar la rama desde el remoto.
    Pull,
    /// Publicar en el remoto.
    Push,
    /// Ramas.
    Branch,
    /// Guardar y recuperar el stash.
    Stash,
    /// Merge, rebase, reset y parches.
    Integrate,
    /// Deshacer y reflog.
    Undo,
    /// Commits.
    Commit,
    /// Tags.
    Tag,
    /// Worktrees.
    Worktree,
    /// Asistente y acciones con IA.
    Ai,
    /// Acciones destructivas.
    Danger,
}

impl Tone {
    /// Todos los tonos, en el orden en que se documentan en `docs/sdd/05-ux-ui.md`.
    pub const ALL: [Tone; 12] = [
        Tone::Fetch,
        Tone::Pull,
        Tone::Push,
        Tone::Branch,
        Tone::Stash,
        Tone::Integrate,
        Tone::Undo,
        Tone::Commit,
        Tone::Tag,
        Tone::Worktree,
        Tone::Ai,
        Tone::Danger,
    ];

    /// Clave corta usada en las variables CSS (`--tone-<clave>-from`).
    pub const fn key(self) -> &'static str {
        match self {
            Tone::Fetch => "fetch",
            Tone::Pull => "pull",
            Tone::Push => "push",
            Tone::Branch => "branch",
            Tone::Stash => "stash",
            Tone::Integrate => "integrate",
            Tone::Undo => "undo",
            Tone::Commit => "commit",
            Tone::Tag => "tag",
            Tone::Worktree => "worktree",
            Tone::Ai => "ai",
            Tone::Danger => "danger",
        }
    }

    /// Clase del icono (`icon tone tone-<clave>`).
    pub const fn class(self) -> &'static str {
        match self {
            Tone::Fetch => "icon tone tone-fetch",
            Tone::Pull => "icon tone tone-pull",
            Tone::Push => "icon tone tone-push",
            Tone::Branch => "icon tone tone-branch",
            Tone::Stash => "icon tone tone-stash",
            Tone::Integrate => "icon tone tone-integrate",
            Tone::Undo => "icon tone tone-undo",
            Tone::Commit => "icon tone tone-commit",
            Tone::Tag => "icon tone tone-tag",
            Tone::Worktree => "icon tone tone-worktree",
            Tone::Ai => "icon tone tone-ai",
            Tone::Danger => "icon tone tone-danger",
        }
    }

    /// Id del `<linearGradient>` que pinta el trazo.
    pub const fn gradient_id(self) -> &'static str {
        match self {
            Tone::Fetch => "tone-grad-fetch",
            Tone::Pull => "tone-grad-pull",
            Tone::Push => "tone-grad-push",
            Tone::Branch => "tone-grad-branch",
            Tone::Stash => "tone-grad-stash",
            Tone::Integrate => "tone-grad-integrate",
            Tone::Undo => "tone-grad-undo",
            Tone::Commit => "tone-grad-commit",
            Tone::Tag => "tone-grad-tag",
            Tone::Worktree => "tone-grad-worktree",
            Tone::Ai => "tone-grad-ai",
            Tone::Danger => "tone-grad-danger",
        }
    }
}

/// Tono de un comando de la paleta. Las vistas, paneles y ajustes no llevan color.
pub const fn tone_for_command(id: CommandId) -> Option<Tone> {
    match id {
        CommandId::Fetch => Some(Tone::Fetch),
        CommandId::Pull => Some(Tone::Pull),
        CommandId::Push => Some(Tone::Push),
        CommandId::NewBranch | CommandId::RevealBranch => Some(Tone::Branch),
        CommandId::Stash | CommandId::StashPop => Some(Tone::Stash),
        CommandId::CompareRefs => Some(Tone::Integrate),
        CommandId::Undo | CommandId::ViewReflog => Some(Tone::Undo),
        CommandId::Commit | CommandId::RevealCommit => Some(Tone::Commit),
        CommandId::NewTag => Some(Tone::Tag),
        CommandId::NewWorktree => Some(Tone::Worktree),
        CommandId::ToggleAssistant => Some(Tone::Ai),
        CommandId::Shortcuts
        | CommandId::Settings
        | CommandId::ToggleTheme
        | CommandId::Projects
        | CommandId::OpenRepo
        | CommandId::CloseRepo
        | CommandId::ViewHistory
        | CommandId::GraphFocus
        | CommandId::ViewChanges
        | CommandId::ViewActivity
        | CommandId::ViewGitHub
        | CommandId::ViewHealth
        | CommandId::ToggleTerminal
        | CommandId::ToggleAudit
        | CommandId::Optimize
        | CommandId::OpenFile
        | CommandId::FileHistory
        | CommandId::AddRepository
        | CommandId::IgnoreRules => None,
        CommandId::ShowInGraph => Some(Tone::Fetch),
    }
}

/// Color `#rrggbb` → luminancia relativa (WCAG 2.x).
fn luminance(hex: &str) -> Option<f64> {
    let hex = hex.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let channel = |i: usize| -> Option<f64> {
        let v = f64::from(u8::from_str_radix(&hex[i..i + 2], 16).ok()?) / 255.0;
        Some(if v <= 0.039_28 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        })
    };
    Some(0.2126 * channel(0)? + 0.7152 * channel(2)? + 0.0722 * channel(4)?)
}

/// Relación de contraste WCAG entre dos colores `#rrggbb`.
pub fn contrast(a: &str, b: &str) -> Option<f64> {
    let (la, lb) = (luminance(a)?, luminance(b)?);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    Some((hi + 0.05) / (lo + 0.05))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// `styles.css` con saltos de línea `\n` (en Windows git lo saca con CRLF por `text=auto`).
    fn css() -> &'static str {
        static CSS: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        CSS.get_or_init(|| include_str!("../styles.css").replace("\r\n", "\n"))
    }

    /// Cuerpo del primer bloque que empieza exactamente por `selector {`.
    fn block(selector: &str) -> &'static str {
        let css = css();
        let start = css
            .find(&format!("{selector} {{\n"))
            .unwrap_or_else(|| panic!("no está el bloque {selector}"));
        let body = &css[start..];
        &body[..body.find("\n}").expect("bloque sin cerrar")]
    }

    fn var<'a>(body: &'a str, name: &str) -> &'a str {
        let needle = format!("{name}: ");
        let at = body.find(&needle).unwrap_or_else(|| panic!("falta {name}"));
        let rest = &body[at + needle.len()..];
        rest[..rest.find(';').expect("declaración sin ;")].trim()
    }

    #[test]
    fn i360_keys_classes_and_gradients_are_unique_and_consistent() {
        let keys: HashSet<_> = Tone::ALL.iter().map(|t| t.key()).collect();
        assert_eq!(keys.len(), Tone::ALL.len());
        for tone in Tone::ALL {
            assert_eq!(tone.class(), format!("icon tone tone-{}", tone.key()));
            assert_eq!(tone.gradient_id(), format!("tone-grad-{}", tone.key()));
        }
    }

    #[test]
    fn i360_sync_actions_have_their_own_tone() {
        assert_eq!(tone_for_command(CommandId::Fetch), Some(Tone::Fetch));
        assert_eq!(tone_for_command(CommandId::Pull), Some(Tone::Pull));
        assert_eq!(tone_for_command(CommandId::Push), Some(Tone::Push));
    }

    #[test]
    fn i360_the_same_family_shares_a_tone() {
        assert_eq!(
            tone_for_command(CommandId::Stash),
            tone_for_command(CommandId::StashPop)
        );
        assert_eq!(
            tone_for_command(CommandId::NewBranch),
            tone_for_command(CommandId::RevealBranch)
        );
        assert_eq!(
            tone_for_command(CommandId::Undo),
            tone_for_command(CommandId::ViewReflog)
        );
    }

    #[test]
    fn i360_views_and_settings_stay_neutral() {
        for id in [
            CommandId::Settings,
            CommandId::ViewHistory,
            CommandId::ToggleTerminal,
            CommandId::Projects,
        ] {
            assert_eq!(tone_for_command(id), None, "{id:?}");
        }
    }

    #[test]
    fn i360_contrast_follows_wcag() {
        assert!((contrast("#000000", "#ffffff").unwrap() - 21.0).abs() < 1e-9);
        assert!((contrast("#777777", "#777777").unwrap() - 1.0).abs() < 1e-9);
        assert_eq!(contrast("red", "#ffffff"), None);
    }

    /// Los iconos son componentes gráficos: WCAG 1.4.11 pide ≥ 3:1 con el fondo en ambos temas,
    /// tanto en reposo (`--bg-1`) como al pasar el ratón (`--bg-3`).
    #[test]
    fn i360_every_tone_meets_3_to_1_in_dark_and_light_themes() {
        for selector in [":root", ":root[data-theme='light']"] {
            let body = block(selector);
            for bg in ["--bg-1", "--bg-3"] {
                let bg_hex = var(body, bg);
                for tone in Tone::ALL {
                    for end in ["from", "to"] {
                        let name = format!("--tone-{}-{end}", tone.key());
                        let fg = var(body, &name);
                        let ratio = contrast(fg, bg_hex)
                            .unwrap_or_else(|| panic!("{name} no es #rrggbb: {fg}"));
                        assert!(
                            ratio >= 3.0,
                            "{selector} {name} {fg} sobre {bg} {bg_hex}: {ratio:.2}:1"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn i360_every_tone_has_its_icon_rule() {
        for tone in Tone::ALL {
            let rule = format!(".icon.tone-{} svg", tone.key());
            assert!(css().contains(&rule), "falta la regla {rule}");
            assert!(
                css().contains(&format!("url(#{})", tone.gradient_id())),
                "falta url(#{})",
                tone.gradient_id()
            );
        }
    }
}
