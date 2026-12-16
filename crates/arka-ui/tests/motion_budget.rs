//! #284: el movimiento de `styles.css` cumple el presupuesto de `docs/sdd/05-ux-ui.md`.
//!
//! - Microinteracciones ≤ 150 ms (`--dur-1`). Las superficies (paneles, modales, tarjetas) y las barras de
//!   progreso pueden usar `--dur-2` (200 ms), pero nunca un literal mayor de 150 ms.
//! - Los bucles infinitos solo se permiten en indicadores de carga o de estado (lista blanca).
//! - Sin easings con rebote: los `cubic-bezier` tienen sus cuatro valores en `[0, 1]`.

const CSS: &str = include_str!("../styles.css");

/// Presupuesto para literales de duración (microinteracciones).
const BUDGET_MS: f64 = 150.0;

/// Animaciones en bucle permitidas: indicadores de carga (spinners, shimmers, skeletons) y de estado vivo.
const LOOP_WHITELIST: &[&str] = &[
    "reduced-pulse",
    "logo-pulse",
    "loading-slide",
    "spin",
    "health-spin",
    "health-shimmer",
    "health-pulse",
    "card-shimmer",
    "gh-shimmer",
    "assistant-blink",
    "assistant-spin",
    "assistant-pulse",
    "assistant-write",
    "assistant-shimmer",
    "file-shimmer",
    "mg-shimmer",
    "gf-pulse",
    "dash-pulse",
    "dash-shimmer",
    "dash-skeleton",
    "clone-shimmer",
    "improve-orb",
    // #400: borrado de worktree en curso (chip de la barra de estado).
    "removal-pulse",
    "removal-slide",
];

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

/// Declaraciones `(propiedad, valor)` del CSS, sin comentarios.
fn declarations(css: &str) -> Vec<(String, String)> {
    strip_comments(css)
        .split(['{', '}', ';'])
        .filter_map(|chunk| {
            let (prop, value) = chunk.split_once(':')?;
            let prop = prop.trim();
            // Descarta selectores con pseudoclases (`a:hover`) y similares.
            if prop.is_empty() || prop.contains(|c: char| c.is_whitespace() || c == ',' || c == '.')
            {
                return None;
            }
            Some((
                prop.to_string(),
                value.trim().replace("!important", "").trim().to_string(),
            ))
        })
        .collect()
}

/// Separa por comas de primer nivel (fuera de paréntesis).
fn split_top_level(value: &str) -> Vec<&str> {
    let (mut depth, mut start, mut parts) = (0usize, 0usize, Vec::new());
    for (i, c) in value.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&value[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&value[start..]);
    parts
}

/// Milisegundos de un literal de tiempo (`120ms`, `0.2s`).
fn literal_ms(token: &str) -> Option<f64> {
    if let Some(n) = token.strip_suffix("ms") {
        return n.parse().ok();
    }
    token
        .strip_suffix('s')?
        .parse::<f64>()
        .ok()
        .map(|s| s * 1000.0)
}

/// Un valor de tiempo de una lista de tokens: literal o token de duración.
fn is_time(token: &str) -> bool {
    literal_ms(token).is_some() || token.starts_with("var(--dur-") || token == "var(--transition)"
}

/// Duración (primer valor de tiempo) de un elemento de `animation`/`transition`, si es un literal.
fn shorthand_duration(item: &str) -> Option<(String, f64)> {
    let first = item.split_whitespace().find(|t| is_time(t))?;
    literal_ms(first).map(|ms| (first.to_string(), ms))
}

fn violations(css: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (prop, value) in declarations(css) {
        match prop.as_str() {
            "animation" | "transition" => {
                for item in split_top_level(&value) {
                    let item = item.trim();
                    if prop == "animation" && item.split_whitespace().any(|t| t == "infinite") {
                        let whitelisted =
                            item.split_whitespace().any(|t| LOOP_WHITELIST.contains(&t));
                        if !whitelisted {
                            out.push(format!(
                                "bucle infinito fuera de la lista blanca: `{prop}: {item}`"
                            ));
                        }
                        continue;
                    }
                    if let Some((lit, ms)) = shorthand_duration(item)
                        && ms > BUDGET_MS
                    {
                        out.push(format!("`{prop}: {item}` dura {lit} (> {BUDGET_MS} ms)"));
                    }
                }
            }
            "animation-duration" | "transition-duration" => {
                for token in value.split([',', ' ']) {
                    if let Some(ms) = literal_ms(token.trim())
                        && ms > BUDGET_MS
                    {
                        out.push(format!("`{prop}: {value}` supera {BUDGET_MS} ms"));
                    }
                }
            }
            "animation-iteration-count" if value.contains("infinite") => {
                out.push(format!(
                    "`{prop}: {value}` crea un bucle fuera de la lista blanca"
                ));
            }
            _ => {}
        }
    }
    out
}

fn bezier_violations(css: &str) -> Vec<String> {
    strip_comments(css)
        .split("cubic-bezier(")
        .skip(1)
        .filter_map(|rest| {
            let args = &rest[..rest.find(')')?];
            let values: Vec<f64> = args
                .split(',')
                .filter_map(|v| v.trim().parse().ok())
                .collect();
            let bounces = values.len() != 4 || values.iter().any(|v| !(0.0..=1.0).contains(v));
            bounces.then(|| format!("cubic-bezier({args}) tiene valores fuera de [0, 1] (rebote)"))
        })
        .collect()
}

fn token_ms(css: &str, name: &str) -> Option<f64> {
    declarations(css)
        .into_iter()
        .find(|(p, _)| p == name)
        .and_then(|(_, v)| literal_ms(&v))
}

#[test]
fn issue_284_motion_tokens_exist_within_budget() {
    assert_eq!(token_ms(CSS, "--dur-1"), Some(120.0));
    assert_eq!(token_ms(CSS, "--dur-2"), Some(200.0));
    let ease = declarations(CSS)
        .into_iter()
        .find(|(p, _)| p == "--ease-out");
    assert!(ease.is_some(), "falta el token --ease-out");
}

#[test]
fn issue_284_durations_stay_within_spec_budget() {
    let found = violations(CSS);
    assert!(
        found.is_empty(),
        "duraciones fuera del presupuesto:\n{}",
        found.join("\n")
    );
}

#[test]
fn issue_284_no_bouncy_cubic_bezier() {
    let found = bezier_violations(CSS);
    assert!(
        found.is_empty(),
        "easings con rebote:\n{}",
        found.join("\n")
    );
}

#[test]
fn issue_284_loop_whitelist_has_no_stale_entries() {
    for name in LOOP_WHITELIST {
        assert!(
            CSS.contains(&format!("@keyframes {name} {{")),
            "`{name}` está en la lista blanca pero no existe su @keyframes"
        );
    }
}

#[test]
fn issue_284_spinners_pulse_instead_of_freezing_with_reduced_motion() {
    // En Windows el checkout puede traer CRLF: se normaliza antes de buscar el cierre del bloque.
    let css = strip_comments(&CSS.replace("\r\n", "\n"));
    let block_start = css
        .find("@media (prefers-reduced-motion: reduce)")
        .expect("bloque global");
    let block = &css[block_start..block_start + css[block_start..].find("\n}\n").expect("cierre")];
    for selector in [
        ":root .spinner",
        ":root .loading-logo",
        ":root .health-refresh-icon.spin .icon",
    ] {
        assert!(
            block.contains(selector),
            "falta `{selector}` en el bloque global de reduced motion"
        );
    }
    assert!(
        block.contains("animation: reduced-pulse"),
        "los spinners deben pulsar en opacidad"
    );
}

#[test]
fn issue_284_checker_rejects_what_the_spec_forbids() {
    let bad = ".a { animation: pop 0.45s ease both; }\n\
               .b { transition: width 1.2s ease; }\n\
               .c { animation: float 6s ease-in-out infinite; }\n\
               .d { animation-duration: 300ms; }";
    assert_eq!(violations(bad).len(), 4, "{:?}", violations(bad));
    assert_eq!(
        bezier_violations(".e { transition: all 1s cubic-bezier(0.34, 1.56, 0.64, 1); }").len(),
        1
    );

    let good = ".a { animation: pop var(--dur-2) var(--ease-out) both 300ms; }\n\
                .b { transition: background var(--transition), opacity 120ms; }\n\
                .c { animation: spin 0.7s linear infinite; }";
    assert!(violations(good).is_empty(), "{:?}", violations(good));
    assert!(bezier_violations("--ease-out: cubic-bezier(0.22, 1, 0.36, 1);").is_empty());
}
