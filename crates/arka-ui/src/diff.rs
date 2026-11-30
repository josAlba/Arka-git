//! Parser de diffs unificados (port de `lib/diff.ts`). Lógica pura, sin DOM.

/// Clase de línea de un diff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffKind {
    Add,
    Del,
    Ctx,
    Hunk,
    Meta,
}

impl DiffKind {
    /// Clase CSS (`.diff .ln.<clase>`).
    pub fn class(self) -> &'static str {
        match self {
            DiffKind::Add => "add",
            DiffKind::Del => "del",
            DiffKind::Ctx => "ctx",
            DiffKind::Hunk => "hunk",
            DiffKind::Meta => "meta",
        }
    }

    /// Prefijo visual que precede al texto.
    pub fn prefix(self) -> &'static str {
        match self {
            DiffKind::Add => "+ ",
            DiffKind::Del => "- ",
            DiffKind::Ctx => "  ",
            DiffKind::Hunk | DiffKind::Meta => "",
        }
    }
}

/// Línea de diff con numeración vieja/nueva.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffKind,
    pub text: String,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
}

impl DiffLine {
    fn new(
        kind: DiffKind,
        text: impl Into<String>,
        old_no: Option<u32>,
        new_no: Option<u32>,
    ) -> Self {
        Self {
            kind,
            text: text.into(),
            old_no,
            new_no,
        }
    }
}

/// Lee `@@ -a[,b] +c[,d] @@` y devuelve `(a, c)`.
fn parse_hunk_header(raw: &str) -> Option<(u32, u32)> {
    let rest = raw.strip_prefix("@@ -")?;
    let (old, rest) = take_range(rest)?;
    let rest = rest.strip_prefix(" +")?;
    let (new, rest) = take_range(rest)?;
    rest.starts_with(" @@").then_some((old, new))
}

/// Consume `\d+(,\d+)?` y devuelve el primer número y el resto.
fn take_range(s: &str) -> Option<(u32, &str)> {
    let digits = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    if digits == 0 {
        return None;
    }
    let start = s[..digits].parse().ok()?;
    let mut rest = &s[digits..];
    if let Some(after) = rest.strip_prefix(',') {
        let n = after
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(after.len());
        if n == 0 {
            return None;
        }
        rest = &after[n..];
    }
    Some((start, rest))
}

/// Quita el primer carácter (el marcador `+`, `-` o espacio).
fn tail(raw: &str) -> &str {
    raw.char_indices().nth(1).map_or("", |(i, _)| &raw[i..])
}

/// Convierte un diff unificado en líneas con numeración vieja/nueva.
pub fn parse_unified_diff(diff: &str) -> Vec<DiffLine> {
    let mut lines: Vec<DiffLine> = Vec::new();
    let mut old_no = 0u32;
    let mut new_no = 0u32;
    let mut in_hunk = false;
    for raw in diff.split('\n') {
        if let Some((o, n)) = parse_hunk_header(raw) {
            old_no = o;
            new_no = n;
            in_hunk = true;
            lines.push(DiffLine::new(DiffKind::Hunk, raw, None, None));
        } else if !in_hunk || raw.starts_with("diff --git") {
            in_hunk = false;
            if !raw.is_empty() {
                lines.push(DiffLine::new(DiffKind::Meta, raw, None, None));
            }
        } else if raw.starts_with('+') {
            lines.push(DiffLine::new(DiffKind::Add, tail(raw), None, Some(new_no)));
            new_no += 1;
        } else if raw.starts_with('-') {
            lines.push(DiffLine::new(DiffKind::Del, tail(raw), Some(old_no), None));
            old_no += 1;
        } else if raw.starts_with('\\') {
            lines.push(DiffLine::new(DiffKind::Meta, raw, None, None));
        } else if !raw.is_empty() || !lines.is_empty() {
            lines.push(DiffLine::new(
                DiffKind::Ctx,
                tail(raw),
                Some(old_no),
                Some(new_no),
            ));
            old_no += 1;
            new_no += 1;
        }
    }
    while lines
        .last()
        .is_some_and(|l| l.kind == DiffKind::Ctx && l.text.is_empty())
    {
        lines.pop();
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numera_lineas_anadidas_borradas_y_de_contexto() {
        let d = [
            "diff --git a/x b/x",
            "--- a/x",
            "+++ b/x",
            "@@ -10,3 +10,3 @@ fn",
            " a",
            "-b",
            "+c",
            " d",
            "",
        ]
        .join("\n");
        assert_eq!(
            parse_unified_diff(&d),
            vec![
                DiffLine::new(DiffKind::Meta, "diff --git a/x b/x", None, None),
                DiffLine::new(DiffKind::Meta, "--- a/x", None, None),
                DiffLine::new(DiffKind::Meta, "+++ b/x", None, None),
                DiffLine::new(DiffKind::Hunk, "@@ -10,3 +10,3 @@ fn", None, None),
                DiffLine::new(DiffKind::Ctx, "a", Some(10), Some(10)),
                DiffLine::new(DiffKind::Del, "b", Some(11), None),
                DiffLine::new(DiffKind::Add, "c", None, Some(11)),
                DiffLine::new(DiffKind::Ctx, "d", Some(12), Some(12)),
            ]
        );
    }

    #[test]
    fn diff_vacio() {
        assert!(parse_unified_diff("").is_empty());
    }

    #[test]
    fn cabecera_sin_longitud_y_varios_ficheros() {
        let d = "@@ -1 +1 @@\n-x\n+y\ndiff --git a/z b/z\n@@ -0,0 +1,2 @@\n+uno\n+dos\n\\ No newline at end of file\n";
        let l = parse_unified_diff(d);
        assert_eq!(l[1], DiffLine::new(DiffKind::Del, "x", Some(1), None));
        assert_eq!(l[2], DiffLine::new(DiffKind::Add, "y", None, Some(1)));
        assert_eq!(l[3].kind, DiffKind::Meta);
        assert_eq!(l[5], DiffLine::new(DiffKind::Add, "uno", None, Some(1)));
        assert_eq!(l[6], DiffLine::new(DiffKind::Add, "dos", None, Some(2)));
        assert_eq!(l[7].kind, DiffKind::Meta);
        assert_eq!(l.len(), 8);
    }

    #[test]
    fn cabeceras_mal_formadas_no_abren_hunk() {
        assert_eq!(parse_hunk_header("@@ -a,1 +1 @@"), None);
        assert_eq!(parse_hunk_header("@@ -1, +1 @@"), None);
        assert_eq!(parse_hunk_header("@@ -3,4 +5,6 @@ ctx"), Some((3, 5)));
    }

    #[test]
    fn respeta_caracteres_multibyte() {
        let l = parse_unified_diff("@@ -1 +1 @@\n+ñandú\n ¿qué?");
        assert_eq!(l[1].text, "ñandú");
        assert_eq!(l[2].text, "¿qué?");
    }
}
