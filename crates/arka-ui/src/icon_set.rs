//! Tabla de iconos (Lucide, ISC): nombre → SVG en línea. Vive fuera de `icons.rs` para probarla en nativo.

/// Iconos disponibles, en `crates/arka-ui/src/icons/`.
pub const ICONS: &[(&str, &str)] = &[
    ("folder", include_str!("icons/folder.svg")),
    ("download", include_str!("icons/download.svg")),
    ("sparkle", include_str!("icons/sparkle.svg")),
    ("play", include_str!("icons/play.svg")),
    ("pause", include_str!("icons/pause.svg")),
    ("rotate-ccw", include_str!("icons/rotate-ccw.svg")),
    ("star", include_str!("icons/star.svg")),
    ("card", include_str!("icons/card.svg")),
    ("menu", include_str!("icons/menu.svg")),
    ("computer", include_str!("icons/computer.svg")),
    ("cloud", include_str!("icons/cloud.svg")),
    ("gear", include_str!("icons/gear.svg")),
    ("key", include_str!("icons/key.svg")),
    ("list", include_str!("icons/list.svg")),
    ("file", include_str!("icons/file.svg")),
    ("target", include_str!("icons/target.svg")),
    ("user", include_str!("icons/user.svg")),
    ("rocket", include_str!("icons/rocket.svg")),
    ("swap", include_str!("icons/swap.svg")),
    ("note", include_str!("icons/note.svg")),
    ("chart", include_str!("icons/chart.svg")),
    ("health", include_str!("icons/health.svg")),
    ("branch", include_str!("icons/branch.svg")),
    ("check", include_str!("icons/check.svg")),
    ("close", include_str!("icons/close.svg")),
    ("refresh", include_str!("icons/refresh.svg")),
    ("arrow-up", include_str!("icons/arrow-up.svg")),
    ("arrow-down", include_str!("icons/arrow-down.svg")),
    ("bell", include_str!("icons/bell.svg")),
    ("chevron-down", include_str!("icons/chevron-down.svg")),
    ("chevron-left", include_str!("icons/chevron-left.svg")),
    ("chevron-right", include_str!("icons/chevron-right.svg")),
    ("lock", include_str!("icons/lock.svg")),
    ("stash", include_str!("icons/stash.svg")),
    ("pop", include_str!("icons/pop.svg")),
    ("tag", include_str!("icons/tag.svg")),
    ("eye", include_str!("icons/eye.svg")),
    ("filter", include_str!("icons/filter.svg")),
    ("warn", include_str!("icons/warn.svg")),
    ("server", include_str!("icons/server.svg")),
    ("search", include_str!("icons/search.svg")),
    ("plus", include_str!("icons/plus.svg")),
    ("pencil", include_str!("icons/pencil.svg")),
    ("layers", include_str!("icons/layers.svg")),
    ("lightbulb", include_str!("icons/lightbulb.svg")),
    ("shield-check", include_str!("icons/shield-check.svg")),
    ("shield-alert", include_str!("icons/shield-alert.svg")),
    ("shield-x", include_str!("icons/shield-x.svg")),
    ("clock", include_str!("icons/clock.svg")),
    ("memory", include_str!("icons/memory.svg")),
    ("brain-circuit", include_str!("icons/brain-circuit.svg")),
    ("pull-request", include_str!("icons/pull-request.svg")),
    ("external", include_str!("icons/external.svg")),
    ("expand", include_str!("icons/expand.svg")),
    ("fullscreen", include_str!("icons/fullscreen.svg")),
    ("fullscreen-exit", include_str!("icons/fullscreen-exit.svg")),
    ("minus", include_str!("icons/minus.svg")),
    ("fit", include_str!("icons/fit.svg")),
    ("copy", include_str!("icons/copy.svg")),
    ("panel-left", include_str!("icons/panel-left.svg")),
    ("terminal", include_str!("icons/terminal.svg")),
    ("panel-right", include_str!("icons/panel-right.svg")),
    ("home", include_str!("icons/home.svg")),
    ("issue", include_str!("icons/issue.svg")),
    ("more", include_str!("icons/more.svg")),
    ("plug", include_str!("icons/plug.svg")),
    ("bug", include_str!("icons/bug.svg")),
    ("commit", include_str!("icons/commit.svg")),
    ("undo", include_str!("icons/undo.svg")),
    ("webhook", include_str!("icons/webhook.svg")),
    ("trash", include_str!("icons/trash.svg")),
    ("history", include_str!("icons/history.svg")),
    ("package", include_str!("icons/package.svg")),
    ("eye-off", include_str!("icons/eye-off.svg")),
    ("map", include_str!("icons/map.svg")),
    ("file-text", include_str!("icons/file-text.svg")),
    ("send", include_str!("icons/send.svg")),
    ("paperclip", include_str!("icons/paperclip.svg")),
    ("fetch", include_str!("icons/fetch.svg")),
    ("pull", include_str!("icons/pull.svg")),
    ("push", include_str!("icons/push.svg")),
    ("branch-plus", include_str!("icons/branch-plus.svg")),
    ("merge", include_str!("icons/merge.svg")),
    ("stash-save", include_str!("icons/stash-save.svg")),
    ("stash-pop", include_str!("icons/stash-pop.svg")),
];

/// SVG de un icono por nombre.
pub fn svg(name: &str) -> Option<&'static str> {
    ICONS.iter().find(|(n, _)| *n == name).map(|(_, svg)| *svg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn names_are_unique() {
        let names: HashSet<_> = ICONS.iter().map(|(n, _)| n).collect();
        assert_eq!(names.len(), ICONS.len());
    }

    #[test]
    fn every_icon_is_a_stroke_svg_that_inherits_its_color() {
        for (name, svg) in ICONS {
            assert!(svg.contains("viewBox=\"0 0 24 24\""), "{name}");
            assert!(svg.contains("stroke=\"currentColor\""), "{name}");
        }
    }

    /// #360: iconos específicos de git para las acciones de la barra.
    #[test]
    fn i360_toolbar_actions_have_git_specific_icons() {
        for (name, lucide) in [
            ("fetch", "lucide-cloud-download"),
            ("pull", "lucide-arrow-down-to-line"),
            ("push", "lucide-arrow-up-from-line"),
            ("branch-plus", "lucide-git-branch-plus"),
            ("merge", "lucide-git-merge"),
            ("stash-save", "lucide-archive-arrow-down"),
            ("stash-pop", "lucide-archive-arrow-up"),
        ] {
            let svg = svg(name).unwrap_or_else(|| panic!("falta el icono {name}"));
            assert!(svg.contains(lucide), "{name} debería ser {lucide}");
        }
    }

    #[test]
    fn unknown_names_are_none() {
        assert_eq!(svg("no-existe"), None);
    }
}
