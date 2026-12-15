//! #384: buscador de la barra lateral (ramas locales y remotas, tags, stashes y worktrees).
//!
//! Lógica pura: normaliza (sin mayúsculas ni acentos), decide si un nombre coincide y devuelve
//! los tramos que hay que resaltar. La coincidencia es parcial sobre el nombre completo:
//! `feature/commit-search` aparece con `commit` (subcadena) y con `feat/com` (cada trozo de la
//! búsqueda separado por `/` está, en orden, en un segmento distinto del nombre).

use std::ops::Range;

/// Carácter en minúsculas y sin acento (una letra → una letra, así los índices se conservan).
fn fold(c: char) -> char {
    let lower = c.to_lowercase().next().unwrap_or(c);
    match lower {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

/// Texto normalizado, carácter a carácter.
pub fn normalize(text: &str) -> Vec<char> {
    text.chars().map(fold).collect()
}

/// Posición (en caracteres) de `needle` en `hay` a partir de `from`.
fn find_chars(hay: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    (from..=hay.len() - needle.len()).find(|&i| hay[i..i + needle.len()] == *needle)
}

/// Tramos (en índices de carácter de `name`) que coinciden con `query`, o `None` si no
/// coincide. Una búsqueda vacía coincide con todo y no resalta nada.
pub fn match_ranges(name: &str, query: &str) -> Option<Vec<Range<usize>>> {
    let query = query.trim();
    if query.is_empty() {
        return Some(Vec::new());
    }
    let hay = normalize(name);
    let needle = normalize(query);
    if let Some(at) = find_chars(&hay, &needle, 0) {
        let whole = at..at + needle.len();
        return Some(vec![whole]);
    }
    // `feat/com`: cada trozo, en orden, dentro de un segmento distinto del nombre.
    if !query.contains('/') {
        return None;
    }
    let mut segments = Vec::new();
    let mut start = 0;
    for (i, c) in hay.iter().enumerate() {
        if *c == '/' {
            segments.push(start..i);
            start = i + 1;
        }
    }
    segments.push(start..hay.len());
    let mut ranges = Vec::new();
    let mut seg = 0;
    for piece in needle.split(|c| *c == '/').filter(|p| !p.is_empty()) {
        let found = (seg..segments.len()).find_map(|s| {
            let r = &segments[s];
            find_chars(&hay[r.clone()], piece, 0).map(|at| (s, r.start + at))
        });
        let (s, at) = found?;
        ranges.push(at..at + piece.len());
        seg = s + 1;
    }
    Some(ranges)
}

/// Si `name` coincide con `query`.
pub fn matches(name: &str, query: &str) -> bool {
    match_ranges(name, query).is_some()
}

/// Trozos de `label` para pintar, con `true` en los que se resaltan.
///
/// `label` es el final de `full` (en el árbol, `claude/a` se muestra como `a`): los tramos de
/// `full` se desplazan y se recortan a lo que se ve.
pub fn highlight(full: &str, label: &str, query: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = label.chars().collect();
    let offset = full.chars().count().saturating_sub(chars.len());
    let ranges = match_ranges(full, query).unwrap_or_default();
    let marked: Vec<bool> = (0..chars.len())
        .map(|i| ranges.iter().any(|r| r.contains(&(i + offset))))
        .collect();
    let mut out: Vec<(String, bool)> = Vec::new();
    for (c, m) in chars.into_iter().zip(marked) {
        match out.last_mut() {
            Some((text, last)) if *last == m => text.push(c),
            _ => out.push((c.to_string(), m)),
        }
    }
    out
}

/// Índice del resultado destino con `↑`/`↓` (circulando); sin foco, el primero o el último.
pub fn result_key_target(key: &str, current: Option<usize>, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match key {
        "ArrowDown" => Some(current.map_or(0, |c| (c + 1) % len)),
        "ArrowUp" => Some(current.map_or(len - 1, |c| (c + len - 1) % len)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(r: Range<usize>) -> Option<Vec<Range<usize>>> {
        Some(vec![r])
    }

    #[test]
    fn i384_coincidencia_parcial_sin_mayusculas() {
        assert_eq!(match_ranges("feature/commit-search", "COMMIT"), one(8..14));
        assert!(matches("feature/commit-search", "search"));
        assert!(!matches("feature/commit-search", "merge"));
    }

    #[test]
    fn i384_ignora_los_acentos_en_los_dos_lados() {
        assert!(matches("fix/canción", "cancion"));
        assert!(matches("fix/cancion", "CANCIÓN"));
        assert_eq!(match_ranges("Árbol", "arb"), one(0..3));
    }

    #[test]
    fn i384_trozos_por_segmento_como_feat_com() {
        assert_eq!(
            match_ranges("feature/commit-search", "feat/com"),
            Some(vec![0..4, 8..11])
        );
        // En orden: `com/feat` no coincide.
        assert!(!matches("feature/commit-search", "com/feat"));
        // Cada trozo en un segmento distinto.
        assert!(!matches("feature/x", "fea/tur"));
    }

    #[test]
    fn i384_busqueda_vacia_coincide_con_todo_sin_resaltar() {
        assert_eq!(match_ranges("main", "  "), Some(Vec::new()));
    }

    #[test]
    fn i384_resalta_la_parte_visible_de_una_rama_en_carpeta() {
        // En el árbol, `claude/commit-x` se ve como `commit-x`.
        assert_eq!(
            highlight("claude/commit-x", "commit-x", "commit"),
            vec![("commit".to_string(), true), ("-x".to_string(), false)]
        );
        // Lo que coincide en la carpeta no se ve en la fila.
        assert_eq!(
            highlight("claude/x", "x", "claude"),
            vec![("x".to_string(), false)]
        );
        assert_eq!(
            highlight("main", "main", ""),
            vec![("main".to_string(), false)]
        );
    }

    #[test]
    fn i384_flechas_recorren_los_resultados() {
        assert_eq!(result_key_target("ArrowDown", None, 3), Some(0));
        assert_eq!(result_key_target("ArrowDown", Some(2), 3), Some(0));
        assert_eq!(result_key_target("ArrowUp", None, 3), Some(2));
        assert_eq!(result_key_target("ArrowUp", Some(0), 3), Some(2));
        assert_eq!(result_key_target("Enter", Some(0), 3), None);
        assert_eq!(result_key_target("ArrowDown", None, 0), None);
    }
}
