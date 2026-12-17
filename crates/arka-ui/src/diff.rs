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

/// Diff de líneas entre dos textos, para mostrar una propuesta de IA sobre el resultado (F-07.3).
/// Usa LCS; si el texto es enorme cae a «todo borrado + todo añadido» para no bloquear la UI.
pub fn diff_lines(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    if a.is_empty() && b.is_empty() {
        return Vec::new();
    }
    if a.len().saturating_mul(b.len()) > 4_000_000 {
        let mut out = Vec::with_capacity(a.len() + b.len());
        for (i, line) in a.iter().enumerate() {
            out.push(DiffLine::new(
                DiffKind::Del,
                *line,
                Some(i as u32 + 1),
                None,
            ));
        }
        for (i, line) in b.iter().enumerate() {
            out.push(DiffLine::new(
                DiffKind::Add,
                *line,
                None,
                Some(i as u32 + 1),
            ));
        }
        return out;
    }
    // LCS por sufijos: `dp[i][j]` = longitud de la subsecuencia común de a[i..] y b[j..].
    let mut dp = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(DiffLine::new(
                DiffKind::Ctx,
                a[i],
                Some(i as u32 + 1),
                Some(j as u32 + 1),
            ));
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine::new(DiffKind::Del, a[i], Some(i as u32 + 1), None));
            i += 1;
        } else {
            out.push(DiffLine::new(DiffKind::Add, b[j], None, Some(j as u32 + 1)));
            j += 1;
        }
    }
    while i < a.len() {
        out.push(DiffLine::new(DiffKind::Del, a[i], Some(i as u32 + 1), None));
        i += 1;
    }
    while j < b.len() {
        out.push(DiffLine::new(DiffKind::Add, b[j], None, Some(j as u32 + 1)));
        j += 1;
    }
    out
}

/// Audit-P2: filas de diff que se pintan de golpe; el resto espera a «Mostrar todo».
pub const DIFF_RENDER_LIMIT: usize = 3_000;

/// Audit-P2: `(filas que se pintan, filas ocultas)` de un diff de `total` filas.
pub fn render_cut(total: usize, show_all: bool) -> (usize, usize) {
    if show_all || total <= DIFF_RENDER_LIMIT {
        (total, 0)
    } else {
        (DIFF_RENDER_LIMIT, total - DIFF_RENDER_LIMIT)
    }
}

/// #365: fila de la vista dividida (antiguo a la izquierda, nuevo a la derecha).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SplitRow {
    /// Cabecera de hunk o metadatos: ocupa las dos columnas.
    Full(DiffLine),
    /// Par de líneas; un lado vacío es una línea que solo existe en el otro.
    Pair {
        left: Option<DiffLine>,
        right: Option<DiffLine>,
    },
}

/// #365: reparte un diff unificado en dos columnas. Las borradas y añadidas consecutivas se
/// emparejan en orden; el contexto aparece a los dos lados.
pub fn split_rows(lines: &[DiffLine]) -> Vec<SplitRow> {
    let mut rows = Vec::with_capacity(lines.len());
    let (mut dels, mut adds): (Vec<DiffLine>, Vec<DiffLine>) = (Vec::new(), Vec::new());
    let flush = |rows: &mut Vec<SplitRow>, dels: &mut Vec<DiffLine>, adds: &mut Vec<DiffLine>| {
        let n = dels.len().max(adds.len());
        let mut dels = dels.drain(..);
        let mut adds = adds.drain(..);
        for _ in 0..n {
            rows.push(SplitRow::Pair {
                left: dels.next(),
                right: adds.next(),
            });
        }
    };
    for line in lines {
        match line.kind {
            DiffKind::Del => {
                // Una borrada después de añadidas abre un bloque nuevo.
                if !adds.is_empty() {
                    flush(&mut rows, &mut dels, &mut adds);
                }
                dels.push(line.clone());
            }
            DiffKind::Add => adds.push(line.clone()),
            DiffKind::Ctx => {
                flush(&mut rows, &mut dels, &mut adds);
                rows.push(SplitRow::Pair {
                    left: Some(line.clone()),
                    right: Some(line.clone()),
                });
            }
            DiffKind::Hunk | DiffKind::Meta => {
                flush(&mut rows, &mut dels, &mut adds);
                rows.push(SplitRow::Full(line.clone()));
            }
        }
    }
    flush(&mut rows, &mut dels, &mut adds);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_p2_un_diff_enorme_se_corta_hasta_mostrar_todo() {
        assert_eq!(render_cut(10, false), (10, 0));
        assert_eq!(render_cut(DIFF_RENDER_LIMIT, false), (DIFF_RENDER_LIMIT, 0));
        assert_eq!(
            render_cut(DIFF_RENDER_LIMIT + 500, false),
            (DIFF_RENDER_LIMIT, 500)
        );
        assert_eq!(
            render_cut(DIFF_RENDER_LIMIT + 500, true),
            (DIFF_RENDER_LIMIT + 500, 0)
        );
    }

    fn ln(kind: DiffKind, text: &str, old_no: Option<u32>, new_no: Option<u32>) -> DiffLine {
        DiffLine::new(kind, text, old_no, new_no)
    }

    #[test]
    fn i365_split_pairs_deletions_with_additions_in_order() {
        let lines = vec![
            ln(DiffKind::Hunk, "@@ -1,3 +1,3 @@", None, None),
            ln(DiffKind::Ctx, "a", Some(1), Some(1)),
            ln(DiffKind::Del, "b", Some(2), None),
            ln(DiffKind::Del, "c", Some(3), None),
            ln(DiffKind::Add, "B", None, Some(2)),
            ln(DiffKind::Ctx, "d", Some(4), Some(3)),
        ];
        let rows = split_rows(&lines);
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0], SplitRow::Full(lines[0].clone()));
        assert_eq!(
            rows[1],
            SplitRow::Pair {
                left: Some(lines[1].clone()),
                right: Some(lines[1].clone())
            }
        );
        assert_eq!(
            rows[2],
            SplitRow::Pair {
                left: Some(lines[2].clone()),
                right: Some(lines[4].clone())
            }
        );
        assert_eq!(
            rows[3],
            SplitRow::Pair {
                left: Some(lines[3].clone()),
                right: None
            }
        );
        assert_eq!(
            rows[4],
            SplitRow::Pair {
                left: Some(lines[5].clone()),
                right: Some(lines[5].clone())
            }
        );
    }

    #[test]
    fn i365_split_keeps_lone_additions_on_the_right() {
        let lines = vec![
            ln(DiffKind::Add, "x", None, Some(1)),
            ln(DiffKind::Add, "y", None, Some(2)),
        ];
        let rows = split_rows(&lines);
        assert_eq!(
            rows,
            vec![
                SplitRow::Pair {
                    left: None,
                    right: Some(lines[0].clone())
                },
                SplitRow::Pair {
                    left: None,
                    right: Some(lines[1].clone())
                },
            ]
        );
    }

    #[test]
    fn i365_split_of_meta_lines_spans_both_columns() {
        let lines = vec![ln(DiffKind::Meta, "diff --git a/x b/x", None, None)];
        assert_eq!(split_rows(&lines), vec![SplitRow::Full(lines[0].clone())]);
    }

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

    #[test]
    fn f_07_3_diff_lines_marca_cambios_y_contexto() {
        let d = diff_lines("uno\ndos\ntres\n", "uno\nDOS\ntres\ncuatro\n");
        assert_eq!(
            d.iter()
                .map(|l| (l.kind, l.text.as_str()))
                .collect::<Vec<_>>(),
            [
                (DiffKind::Ctx, "uno"),
                (DiffKind::Del, "dos"),
                (DiffKind::Add, "DOS"),
                (DiffKind::Ctx, "tres"),
                (DiffKind::Add, "cuatro"),
            ]
        );
        assert_eq!(d[1].old_no, Some(2));
        assert_eq!(d[2].new_no, Some(2));
        assert_eq!(d[4].new_no, Some(4));
    }

    #[test]
    fn f_07_3_diff_lines_sin_cambios_y_vacio() {
        assert!(diff_lines("", "").is_empty());
        assert!(
            diff_lines("a\nb\n", "a\nb\n")
                .iter()
                .all(|l| l.kind == DiffKind::Ctx)
        );
        let only_del = diff_lines("a\n", "");
        assert_eq!((only_del.len(), only_del[0].kind), (1, DiffKind::Del));
        let only_add = diff_lines("", "a\n");
        assert_eq!((only_add.len(), only_add[0].kind), (1, DiffKind::Add));
    }
}
