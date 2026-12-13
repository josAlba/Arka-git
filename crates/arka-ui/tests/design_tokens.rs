//! #273 y #274: el sistema de diseño de `styles.css` se apoya en tokens.
//!
//! - #273: la tipografía usa la escala `--font-*` (mínimo `--font-xs`, 11 px) y los pares clave de texto/fondo
//!   cumplen WCAG AA (4,5:1) en los temas claro y oscuro.
//! - #274: un solo sistema de color. Sin paleta paralela `--dash-*`, sin texto con degradado, `--brand` solo en el
//!   logo y `.btn.ai` en color sólido.

const CSS: &str = include_str!("../styles.css");

/// `font-size` en px que se permiten fuera de la escala. Vacía: todo usa tokens.
const FONT_PX_WHITELIST: &[&str] = &[];

/// Contraste mínimo WCAG AA para texto normal.
const AA: f64 = 4.5;

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// Reglas planas `(selector, cuerpo)`. Las reglas dentro de `@media` aparecen con su selector propio.
fn rules(css: &str) -> Vec<(String, String)> {
    let css = strip_comments(css);
    let mut out = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (i, c) in css.char_indices() {
        match c {
            '{' => {
                stack.push(i);
            }
            '}' => {
                if let Some(open) = stack.pop() {
                    let body = &css[open + 1..i];
                    if !body.contains('{') {
                        let head_start = css[..open].rfind(['{', '}', ';']).map_or(0, |p| p + 1);
                        out.push((css[head_start..open].trim().to_string(), body.to_string()));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Declaraciones `(propiedad, valor)` de un cuerpo de regla.
fn declarations(body: &str) -> Vec<(String, String)> {
    body.split(';')
        .filter_map(|d| {
            let (p, v) = d.split_once(':')?;
            Some((p.trim().to_string(), v.trim().to_string()))
        })
        .collect()
}

fn font_size_violations(css: &str) -> Vec<String> {
    rules(css)
        .into_iter()
        .flat_map(|(selector, body)| {
            declarations(&body)
                .into_iter()
                .filter(|(p, v)| p == "font-size" && v.contains("px"))
                .filter(|(_, v)| !FONT_PX_WHITELIST.contains(&v.as_str()))
                .map(move |(_, v)| format!("{selector} {{ font-size: {v} }}"))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Bloques de tokens de primer nivel con exactamente este selector.
fn token_blocks(css: &str, selector: &str) -> Vec<String> {
    rules(css)
        .into_iter()
        .filter(|(s, _)| s == selector)
        .map(|(_, b)| b)
        .collect()
}

fn tokens(css: &str, light: bool) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let mut blocks = token_blocks(css, ":root");
    if light {
        blocks.extend(token_blocks(css, ":root[data-theme='light']"));
    }
    for block in blocks {
        for (p, v) in declarations(&block) {
            if p.starts_with("--") {
                map.insert(p, v);
            }
        }
    }
    map
}

fn hex(value: &str) -> Option<[f64; 3]> {
    let h = value.trim().strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(f64::from);
    Some([c(0)?, c(2)?, c(4)?])
}

fn luminance([r, g, b]: [f64; 3]) -> f64 {
    let ch = |c: f64| {
        let c = c / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
}

fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Pares clave texto/fondo del sistema de diseño.
fn key_pairs() -> Vec<(&'static str, &'static str)> {
    let mut pairs = Vec::new();
    for fg in ["--fg-0", "--fg-1", "--fg-2"] {
        for bg in ["--bg-0", "--bg-1", "--bg-2", "--bg-3"] {
            pairs.push((fg, bg));
        }
    }
    for fg in ["--accent", "--accent-2", "--ok", "--warn", "--danger"] {
        for bg in ["--bg-0", "--bg-1", "--bg-2"] {
            pairs.push((fg, bg));
        }
    }
    for bg in ["--accent", "--accent-2", "--ok", "--warn"] {
        pairs.push(("--on-accent", bg));
    }
    pairs.push(("--on-danger", "--danger"));
    pairs
}

fn contrast_failures(css: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (theme, light) in [("oscuro", false), ("claro", true)] {
        let map = tokens(css, light);
        for (fg, bg) in key_pairs() {
            let color = |name: &str| map.get(name).and_then(|v| hex(v));
            match (color(fg), color(bg)) {
                (Some(a), Some(b)) => {
                    let ratio = contrast(a, b);
                    if ratio < AA {
                        out.push(format!("{theme}: {fg} sobre {bg} = {ratio:.2}:1"));
                    }
                }
                _ => out.push(format!("{theme}: {fg} o {bg} no es un color #rrggbb")),
            }
        }
    }
    out
}

#[test]
fn issue_273_font_sizes_use_the_token_scale() {
    let found = font_size_violations(CSS);
    assert!(
        found.is_empty(),
        "font-size en px fuera de la escala (--font-*):\n{}",
        found.join("\n")
    );
}

#[test]
fn issue_273_font_scale_starts_at_11px() {
    let map = tokens(CSS, false);
    assert_eq!(map.get("--font-xs").map(String::as_str), Some("11px"));
    for (name, value) in map.iter().filter(|(n, _)| n.starts_with("--font-")) {
        let px: f64 = value
            .strip_suffix("px")
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("{name} debe ser un tamaño en px"));
        assert!(px >= 11.0, "{name} = {value} está por debajo del mínimo");
    }
}

#[test]
fn issue_273_checker_rejects_loose_px_font_sizes() {
    let bad = ".a { font-size: 10px; }\n@media (max-width: 1px) { .b { font-size: 12px; } }";
    assert_eq!(font_size_violations(bad).len(), 2);
    let good = ".a { font-size: var(--font-xs); }\n.b { font-size: 0.9em; }";
    assert!(font_size_violations(good).is_empty());
}

#[test]
fn issue_273_key_text_pairs_reach_aa_in_both_themes() {
    let found = contrast_failures(CSS);
    assert!(
        found.is_empty(),
        "pares de tokens sin contraste AA:\n{}",
        found.join("\n")
    );
}

#[test]
fn issue_273_contrast_math_matches_wcag() {
    let black = hex("#000000").unwrap();
    let white = hex("#ffffff").unwrap();
    assert!((contrast(black, white) - 21.0).abs() < 1e-9);
    // El gris de los placeholders del navegador sobre blanco: 4,6:1.
    let gray = hex("#757575").unwrap();
    assert!((contrast(gray, white) - 4.6).abs() < 0.05);
}

#[test]
fn issue_273_themes_have_a_single_token_block_each() {
    assert_eq!(token_blocks(CSS, ":root").len(), 1, "un solo bloque :root");
    assert_eq!(
        token_blocks(CSS, ":root[data-theme='light']").len(),
        1,
        "un solo bloque :root[data-theme='light']"
    );
}

#[test]
fn issue_273_placeholders_use_fg_2() {
    let ok = rules(CSS)
        .into_iter()
        .any(|(s, b)| s == "::placeholder" && b.contains("color: var(--fg-2)"));
    assert!(ok, "falta `::placeholder {{ color: var(--fg-2) }}`");
}

#[test]
fn issue_274_no_parallel_dashboard_palette() {
    let css = strip_comments(CSS);
    assert!(
        !css.contains("--dash-"),
        "Inicio no debe tener paleta propia (--dash-*)"
    );
}

#[test]
fn issue_274_no_gradient_text() {
    let css = strip_comments(CSS);
    assert!(
        !css.contains("background-clip: text"),
        "texto con degradado: usa un color sólido"
    );
}

#[test]
fn issue_274_brand_only_for_the_logo() {
    let offenders: Vec<String> = rules(CSS)
        .into_iter()
        .filter(|(s, b)| b.contains("var(--brand)") && !s.contains("logo"))
        .map(|(s, _)| s)
        .collect();
    assert!(
        offenders.is_empty(),
        "--brand fuera del logo: {offenders:?}"
    );
}

#[test]
fn issue_274_ai_button_is_solid() {
    let body = rules(CSS)
        .into_iter()
        .find(|(s, _)| s == ".btn.ai")
        .map(|(_, b)| b)
        .expect(".btn.ai");
    assert!(!body.contains("gradient"), ".btn.ai sin degradado");
    assert!(body.contains("var(--accent-2)"), ".btn.ai usa --accent-2");
}

#[test]
fn issue_275_branch_column_wins_over_the_sparkline() {
    let body = rules(CSS)
        .into_iter()
        .find(|(s, _)| s.contains(".home-repo-row") && s.contains(".dash-table-head"))
        .map(|(_, b)| b)
        .expect("rejilla de la tabla de Inicio");
    assert!(body.contains("minmax(120px,"), "rama con minmax(120px, …)");
    assert!(body.contains(" 64px "), "sparkline de 64 px");
}

/// Revisión final: en oscuro `--fg-1` (secundario) y `--fg-2` (apagado) deben distinguirse.
#[test]
fn final_review_fg_1_and_fg_2_are_distinct_in_both_themes() {
    for light in [false, true] {
        let map = tokens(CSS, light);
        let a = hex(&map["--fg-1"]).expect("--fg-1");
        let b = hex(&map["--fg-2"]).expect("--fg-2");
        let ratio = contrast(a, b);
        assert!(
            ratio >= 1.25,
            "--fg-1 y --fg-2 casi iguales (claro = {light}): {ratio:.2}:1"
        );
    }
}

/// Revisión final: un primario deshabilitado en claro usa superficie neutra y `--fg-2` opaco.
#[test]
fn final_review_light_disabled_primary_is_legible() {
    let body = rules(CSS)
        .into_iter()
        .find(|(s, _)| s == ":root[data-theme='light'] .btn.primary:disabled")
        .map(|(_, b)| b)
        .expect("regla del primario deshabilitado en claro");
    let decl = declarations(&body);
    let has = |p: &str, v: &str| decl.iter().any(|(dp, dv)| dp == p && dv == v);
    assert!(has("background", "var(--bg-3)"), "fondo --bg-3");
    assert!(has("color", "var(--fg-2)"), "texto --fg-2");
    assert!(has("opacity", "1"), "sin opacidad reducida");
}

const INLINE_FONT_PX_WHITELIST: &[&str] = &[];

/// `font-size: Npx` literales en los estilos en línea de un fuente Rust.
fn inline_font_px(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (n, line) in source.lines().enumerate() {
        let mut rest = line;
        while let Some(pos) = rest.find("font-size:") {
            let after = rest[pos + "font-size:".len()..].trim_start();
            let digits = after
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .count();
            if digits > 0 && after[digits..].starts_with("px") {
                out.push(format!("{}: {}", n + 1, line.trim()));
            }
            rest = &rest[pos + 1..];
        }
    }
    out
}

fn rust_sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("leer src") {
        let path = entry.expect("entrada").path();
        if path.is_dir() {
            rust_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn c14_inline_font_sizes_use_the_token_scale() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_sources(&src, &mut files);
    let mut found = Vec::new();
    for file in files {
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if INLINE_FONT_PX_WHITELIST.contains(&name) {
            continue;
        }
        let text = std::fs::read_to_string(&file).expect("leer fuente");
        for v in inline_font_px(&text) {
            found.push(format!("{}:{v}", file.display()));
        }
    }
    assert!(
        found.is_empty(),
        "font-size en px en estilos en línea: usa una clase con tokens --font-*:\n{}",
        found.join("\n")
    );
}

#[test]
fn c14_inline_checker_rejects_px_and_allows_tokens() {
    let bad = r#"<span style="font-size: 12px">a</span> <p style="margin: 0;font-size:11.5px">"#;
    assert_eq!(inline_font_px(bad).len(), 2);
    let good = r#"<span style="font-size: var(--font-xs)"> format!("font-size: {}px", n)"#;
    assert!(inline_font_px(good).is_empty());
}

/// #374 (F-02): las líneas del grafo (`--lane-0` … `--lane-7`) alcanzan 3:1 (WCAG 1.4.11,
/// elementos gráficos) sobre los fondos donde se pintan, en los dos temas.
#[test]
fn i374_graph_lines_reach_3_to_1_in_both_themes() {
    let mut failures = Vec::new();
    for light in [false, true] {
        let map = tokens(CSS, light);
        for lane in 0..8 {
            let name = format!("--lane-{lane}");
            let line = hex(&map[&name]).unwrap_or_else(|| panic!("{name}"));
            for bg in ["--bg-0", "--bg-1", "--bg-2"] {
                let ratio = contrast(line, hex(&map[bg]).expect(bg));
                if ratio < 3.0 {
                    failures.push(format!("claro = {light}: {name} sobre {bg} = {ratio:.2}:1"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// #374: los trazos del grafo usan extremos y uniones redondeados.
#[test]
fn i374_graph_edges_use_round_caps_and_joins() {
    let source = include_str!("../src/components/commit_graph.rs");
    for attr in ["stroke-linecap=\"round\"", "stroke-linejoin=\"round\""] {
        assert!(
            source.matches(attr).count() >= 2,
            "faltan aristas con {attr}"
        );
    }
}
