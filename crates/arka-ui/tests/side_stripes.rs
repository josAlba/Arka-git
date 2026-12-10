//! #285: «suelo de oficio» — sin franjas laterales de color sobre cajas redondeadas.
//!
//! Una franja (`border-left: 3px solid …`, `border-left-color` o `box-shadow: inset 3px 0 0 …`) sobre una
//! caja con las esquinas izquierdas redondeadas se ve como un parche: el borde se curva y la franja no.
//! El estado se marca con el borde completo o con un tinte (`color-mix`). Las cajas con la esquina
//! izquierda recta (citas, `border-radius: 0 r r 0`) pueden seguir usando la franja.

use std::collections::BTreeSet;

const CSS: &str = include_str!("../styles.css");

/// Clases que pueden llevar franja aunque sean redondeadas en otro contexto (justificadas).
const WHITELIST: &[&str] = &[];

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

/// Reglas hoja `(selector, cuerpo)`; las de `@media` se aplanan.
fn rules(css: &str) -> Vec<(String, String)> {
    let css = strip_comments(css);
    let mut out = Vec::new();
    let mut start = 0;
    let mut open: Option<(usize, usize)> = None;
    for (i, c) in css.char_indices() {
        match c {
            '{' => {
                open = Some((start, i));
                start = i + 1;
            }
            '}' => {
                if let Some((sel_start, brace)) = open.take() {
                    out.push((
                        css[sel_start..brace].trim().to_string(),
                        css[brace + 1..i].to_string(),
                    ));
                }
                start = i + 1;
            }
            ';' if open.is_none() => start = i + 1,
            _ => {}
        }
    }
    out
}

fn declarations(body: &str) -> impl Iterator<Item = (String, String)> + '_ {
    body.split(';').filter_map(|d| {
        let (prop, value) = d.split_once(':')?;
        Some((prop.trim().to_string(), value.trim().to_string()))
    })
}

fn px(token: &str) -> Option<f64> {
    token.strip_suffix("px")?.parse().ok()
}

/// ¿La declaración dibuja una franja lateral de 2 px o más?
fn is_stripe(prop: &str, value: &str) -> bool {
    match prop {
        "border-left" | "border-inline-start" => {
            let mut parts = value.split_whitespace();
            parts.next().and_then(px).is_some_and(|w| w >= 2.0) && value.contains("solid")
        }
        "border-left-color" | "border-inline-start-color" => true,
        "box-shadow" => value.split(',').any(|shadow| {
            let parts: Vec<&str> = shadow.split_whitespace().collect();
            parts.first() == Some(&"inset")
                && parts.get(1).and_then(|t| px(t)).is_some_and(|x| x >= 2.0)
                && parts
                    .get(2)
                    .and_then(|t| px(t).or((*t == "0").then_some(0.0)))
                    == Some(0.0)
                && parts
                    .get(3)
                    .and_then(|t| px(t).or((*t == "0").then_some(0.0)))
                    == Some(0.0)
        }),
        _ => false,
    }
}

/// ¿El radio redondea alguna esquina izquierda? (`0 8px 8px 0` deja el lado izquierdo recto).
fn rounds_left(value: &str) -> bool {
    let values: Vec<&str> = value
        .split('/')
        .next()
        .unwrap_or("")
        .split_whitespace()
        .collect();
    let zero = |t: &&str| *t == "0" || px(t) == Some(0.0);
    match values.as_slice() {
        [] => false,
        [all] => !zero(all),
        [a, _] => !zero(a),
        [a, _, c] => !zero(a) || !zero(c),
        [a, _, _, d, ..] => !zero(a) || !zero(d),
    }
}

/// Clase principal del último compuesto de cada selector (`.a .b.c:hover` → `b`).
fn key_classes(selector: &str) -> Vec<String> {
    selector
        .split(',')
        .filter_map(|sel| {
            let last = sel
                .split([' ', '>', '+', '~'])
                .rfind(|s| !s.trim().is_empty())?;
            let class = last.split('.').nth(1)?;
            let end = class.find([':', '[', '.']).unwrap_or(class.len());
            Some(class[..end].to_string())
        })
        .collect()
}

fn violations(css: &str) -> Vec<String> {
    let rules = rules(css);
    let rounded: BTreeSet<String> = rules
        .iter()
        .filter(|(_, body)| {
            declarations(body).any(|(p, v)| p == "border-radius" && rounds_left(&v))
        })
        .flat_map(|(sel, _)| key_classes(sel))
        .collect();
    rules
        .iter()
        .filter(|(_, body)| declarations(body).any(|(p, v)| is_stripe(&p, &v)))
        .filter(|(_, body)| {
            // Si la propia regla deja recta la esquina izquierda, la franja es legítima.
            !declarations(body).any(|(p, v)| p == "border-radius" && !rounds_left(&v))
        })
        .filter(|(sel, _)| {
            key_classes(sel)
                .iter()
                .any(|c| rounded.contains(c) && !WHITELIST.contains(&c.as_str()))
        })
        .map(|(sel, _)| sel.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

#[test]
fn issue_285_detector_flags_stripes_on_rounded_boxes() {
    let css = ".card { border-radius: 8px; }
        .card.active { border-left: 3px solid var(--accent); }
        .pill { border-radius: 999px; box-shadow: inset 2px 0 0 var(--accent); }
        .quote { border-left: 3px solid var(--accent); border-radius: 0 8px 8px 0; }
        .row { border-left: 3px solid var(--accent); }
        .box { border-radius: 8px; border-left: 1px solid var(--border); }
        @media (max-width: 600px) { .card.sev { border-left-color: red; } }";
    assert_eq!(violations(css), vec![".card.active", ".pill", ".card.sev"]);
}

#[test]
fn issue_285_no_side_stripes_on_rounded_boxes() {
    let found = violations(CSS);
    assert!(
        found.is_empty(),
        "franjas laterales sobre cajas redondeadas (usa borde completo o tinte con color-mix): {found:#?}"
    );
}
