//! Reglas de maquetación de `styles.css` que se pueden comprobar sin navegador.
//!
//! - #391: el botón ✦ del resumen del commit centra su icono (y el spinner de parar).
//! - #373: en Ajustes el contenedor con scroll ocupa todo el ancho; el límite de lectura
//!   va en un contenedor interior, para que la barra de scroll quede en el borde de la ventana.

use std::fs;

/// `styles.css` sin comentarios (pueden llevar `;` o `{`).
fn css() -> String {
    let raw = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/styles.css"))
        .expect("styles.css legible");
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw.as_str();
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start..]
            .find("*/")
            .map_or("", |end| &rest[start + end + 2..]);
    }
    out.push_str(rest);
    out
}

/// Cuerpos de todas las reglas cuyo selector (lista separada por comas) incluye `selector` tal cual.
fn rule_bodies(css: &str, selector: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = css;
    while let Some(open) = rest.find('{') {
        let head = &rest[..open];
        let head = head.rsplit(['}', ';']).next().unwrap_or(head);
        let Some(close) = rest[open..].find('}') else {
            break;
        };
        let body = &rest[open + 1..open + close];
        if head.split(',').any(|s| s.trim() == selector) {
            out.push(body.to_string());
        }
        rest = &rest[open + close + 1..];
    }
    out
}

fn has_decl(bodies: &[String], decl: &str) -> bool {
    bodies.iter().any(|b| {
        b.split(';')
            .any(|d| d.split_whitespace().collect::<Vec<_>>().join(" ") == decl)
    })
}

#[test]
fn el_boton_ia_del_resumen_centra_su_icono() {
    let css = css();
    let bodies = rule_bodies(&css, ".btn.commit-card-ai");
    assert!(!bodies.is_empty(), "falta la regla .btn.commit-card-ai");
    assert!(
        has_decl(&bodies, "justify-content: center"),
        ".btn.commit-card-ai debe centrar su contenido (#391)"
    );
}

#[test]
fn el_panel_de_ajustes_no_limita_el_contenedor_con_scroll() {
    let css = css();
    let pane = rule_bodies(&css, ".settings .pane");
    assert!(
        has_decl(&pane, "overflow: auto"),
        "el panel de Ajustes hace scroll"
    );
    assert!(
        !pane.iter().any(|b| b.contains("max-width")),
        "el contenedor con scroll no puede limitar su ancho (#373)"
    );
    let inner = rule_bodies(&css, ".settings-content");
    assert!(
        inner.iter().any(|b| b.contains("max-width")),
        "el contenido de Ajustes mantiene un ancho máximo legible"
    );
}

#[test]
fn el_contenido_de_ajustes_va_dentro_de_settings_content() {
    let src = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/screens/settings.rs"
    ))
    .expect("settings.rs legible");
    let pane = src.find("<div class=\"pane\">").expect("panel de Ajustes");
    let inner = src[pane..].find("<div class=\"settings-content\">");
    assert!(
        inner.is_some_and(|i| i < 200),
        "el panel envuelve su contenido en .settings-content"
    );
}

#[test]
fn el_fondo_del_chat_no_intercepta_clics_y_se_empaqueta_sin_red() {
    let rules = rule_bodies(&css(), ".assistant-main::before");
    assert!(has_decl(&rules, "pointer-events: none"));
    let asset = "assistant-pattern.svg";
    assert!(rules.iter().any(|rule| rule.contains(asset)));
    assert!(include_str!("../index.html").contains(&format!("href=\"assets/{asset}\"")));
    assert!(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(asset)
            .is_file()
    );
}

#[test]
fn nueva_conversacion_no_compite_con_enviar() {
    let css = css();
    for selector in [
        ".assistant-sidebar-head .assistant-sidebar-new",
        ".assistant-tabs .assistant-new",
    ] {
        let rules = rule_bodies(&css, selector);
        assert!(has_decl(&rules, "background: transparent"), "{selector}");
    }
}

#[test]
fn las_filas_de_navegacion_comparten_la_seleccion() {
    let css = css();
    for selector in [
        ".fh-row.selected",
        ".home-nav-item.current",
        ".settings nav .side-item.current",
        ".assistant-sidebar .assistant-history-item.active",
        ".branch-row.selected",
    ] {
        assert!(
            has_decl(
                &rule_bodies(&css, selector),
                "background: var(--nav-selected)"
            ),
            "{selector}"
        );
    }
}

#[test]
fn las_acciones_de_varios_commits_crecen_con_el_aviso() {
    let rules = rule_bodies(&css(), ".multi-actions .btn");
    assert!(has_decl(&rules, "height: auto"));
    assert!(has_decl(&rules, "white-space: normal"));
}

#[test]
fn los_hooks_se_adaptan_al_ancho_de_la_vista() {
    let css = css();
    assert!(has_decl(&rule_bodies(&css, ".hooks-view"), "flex: 1"));
    assert!(has_decl(
        &rule_bodies(&css, ".hooks-view"),
        "container: hooks / inline-size"
    ));
    assert!(has_decl(
        &rule_bodies(&css, ".hooks-empty"),
        "display: grid"
    ));
}

#[test]
fn search_lists_only_scroll_vertically_and_group_focus() {
    let css = css();
    for list in [".cmdk-list", ".clone-repos"] {
        assert!(has_decl(&rule_bodies(&css, list), "overflow-x: hidden"));
    }
    for field in [
        ".cmdk-search .cmdk-input:focus-visible",
        ".clone-search input:focus-visible",
    ] {
        assert!(has_decl(&rule_bodies(&css, field), "outline: none"));
    }
}

#[test]
fn memory_scrollport_keeps_card_corners() {
    let rules = rule_bodies(&css(), ".memory-aside");
    assert!(has_decl(&rules, "border-radius: var(--radius-lg)"));
}

#[test]
fn branch_search_wrapper_is_transparent() {
    assert!(has_decl(
        &rule_bodies(&css(), ".sidebar-search"),
        "background: transparent"
    ));
}

#[test]
fn worktree_menu_keeps_actions_in_view() {
    let css = css();
    assert!(has_decl(
        &rule_bodies(&css, ".worktabs-list"),
        "overflow-y: auto"
    ));
    assert!(has_decl(
        &rule_bodies(&css, ".worktabs-actions"),
        "flex: none"
    ));
    assert!(css.contains("@keyframes worktree-open"));
}

#[test]
fn commit_fields_share_the_card_focus_ring() {
    let css = css();
    for field in [".commit-card-summary", ".commit-card-body"] {
        let selector = format!(".commit-card {field}:focus-visible");
        assert!(has_decl(&rule_bodies(&css, &selector), "outline: none"));
    }
    assert!(has_decl(
        &rule_bodies(&css, ".commit-form .commit-card:focus-within"),
        "border-color: var(--accent)"
    ));
}

/// Con el asistente abierto el detalle se superpone al historial: si fuera translúcido,
/// los commits de debajo se leerían a través del panel.
#[test]
fn glass_keeps_the_detail_drawer_opaque() {
    let css = css();
    let base = rule_bodies(&css, ".detail-panel > .detail:not(.multi-panel)");
    assert!(has_decl(&base, "background: var(--bg-0)"));
    assert!(
        rule_bodies(
            &css,
            "html[data-glass='true'] .detail-panel > .detail:not(.multi-panel)"
        )
        .is_empty(),
        "el cristal del detalle no debe alcanzar al cajón superpuesto"
    );
    let flat = css.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains(
            "@media (min-width: 761px) { html[data-glass='true'] \
             .graph-layout:not(.detail-drawer) > .detail-panel > .detail:not(.multi-panel) {"
        ),
        "el cristal del detalle solo se aplica acoplado y por encima de 760 px"
    );
}

/// Al desplazar en horizontal, el fondo de añadido/borrado llega hasta la línea más larga.
#[test]
fn diff_line_backgrounds_span_the_longest_line() {
    let css = css();
    let rows = rule_bodies(&css, ".diff:not(.diff-split):not(.discard-preview)");
    for decl in [
        "display: grid",
        "grid-template-columns: minmax(max-content, 1fr)",
        "align-content: start",
    ] {
        assert!(has_decl(&rows, decl), "falta «{decl}» en el diff unificado");
    }
    // Los hilos de Revisión no ensanchan el diff: miden lo que el área visible.
    let thread = rule_bodies(&css, ".review-diff-lines > .review-thread");
    assert!(has_decl(
        &thread,
        "width: calc(100cqi - var(--thread-indent) - var(--space-3))"
    ));
    assert!(has_decl(&thread, "position: sticky"));
}

#[test]
fn file_stage_position_stays_on_one_line() {
    let rules = rule_bodies(&css(), ".file-stage-pos");
    assert!(has_decl(&rules, "flex: none"));
    assert!(has_decl(&rules, "white-space: nowrap"));
}

#[test]
fn a_long_error_message_wraps_inside_its_card() {
    let css = css();
    assert!(has_decl(
        &rule_bodies(&css, ".error-state"),
        "grid-template-columns: minmax(0, 1fr)"
    ));
    for selector in [".error-state-cause", ".error-state-action"] {
        assert!(
            has_decl(&rule_bodies(&css, selector), "overflow-wrap: anywhere"),
            "{selector} debe partir las cadenas largas"
        );
    }
}
