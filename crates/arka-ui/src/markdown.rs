//! Render de Markdown "simple" para cuerpos de issue/PR.
//!
//! Devuelve bloques y fragmentos de texto; nunca interpreta HTML. Las vistas de Leptos crean
//! nodos de texto con el resultado, así que `<script>` o `<img onerror=…>` quedan visibles como
//! texto y no se ejecutan.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph(String),
    Code {
        language: Option<String>,
        text: String,
    },
    List(Vec<String>),
    Quote(String),
    /// #392: tabla GFM (`| a | b |` + fila `|---|:--:|`). Las celdas son Markdown inline.
    Table {
        header: Vec<String>,
        align: Vec<Align>,
        rows: Vec<Vec<String>>,
    },
    /// #392: separador horizontal (`---`, `***`, `___`).
    Rule,
}

/// Alineación de una columna de tabla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Code(String),
    Strong(String),
    Emphasis(String),
    Link {
        text: String,
        url: String,
    },
    /// #392: `<br>` (el único HTML que se respeta, como salto de línea).
    Break,
}

/// Separador horizontal: tres o más `-`, `*` o `_` (con espacios opcionales).
fn is_rule(line: &str) -> bool {
    let t: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3
        && ['-', '*', '_']
            .into_iter()
            .any(|m| t.chars().all(|c| c == m))
}

/// Celdas de una fila de tabla (`| a | b |` o `a | b`), sin las barras de los extremos.
fn table_cells(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            // `\|` es una barra literal dentro de la celda.
            '\\' if chars.peek() == Some(&'|') => {
                cell.push('|');
                chars.next();
            }
            '|' => cells.push(std::mem::take(&mut cell).trim().to_string()),
            _ => cell.push(c),
        }
    }
    cells.push(cell.trim().to_string());
    cells
}

/// Fila separadora de la cabecera (`|---|:--:|`), con la alineación de cada columna.
fn table_align(line: &str) -> Option<Vec<Align>> {
    if !line.contains('-') || !line.contains('|') {
        return None;
    }
    table_cells(line)
        .iter()
        .map(|cell| {
            let left = cell.starts_with(':');
            let right = cell.ends_with(':');
            let dashes = cell.trim_matches(':');
            (!dashes.is_empty() && dashes.chars().all(|c| c == '-')).then_some(
                match (left, right) {
                    (true, true) => Align::Center,
                    (true, false) => Align::Left,
                    (false, true) => Align::Right,
                    (false, false) => Align::None,
                },
            )
        })
        .collect()
}

/// Si en `lines[i]` empieza una tabla: cabecera con `|` y fila separadora con las mismas columnas.
fn table_start(lines: &[&str], i: usize) -> Option<(Vec<String>, Vec<Align>)> {
    let head = lines.get(i)?;
    if !head.contains('|') {
        return None;
    }
    let header = table_cells(head);
    let align = table_align(lines.get(i + 1)?)?;
    (header.len() == align.len()).then_some((header, align))
}

fn is_block_start(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("```")
        || t.starts_with("- ")
        || t.starts_with("* ")
        || t.starts_with("+ ")
        || t == ">"
        || t.starts_with("> ")
        || heading(t).is_some()
        || is_rule(t)
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let level = line.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &line[level..];
    rest.strip_prefix(' ')
        .map(|text| (level as u8, text.trim_end()))
}

/// Bloques de Markdown: encabezados, párrafos, listas, citas y bloques de código.
pub fn parse_blocks(input: &str) -> Vec<Block> {
    let normalized = input.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_start();
        if t.is_empty() {
            i += 1;
            continue;
        }

        if let Some(info) = t.strip_prefix("```") {
            let language = info
                .split_whitespace()
                .next()
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim_start().starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push(Block::Code {
                language,
                text: code.join("\n"),
            });
            continue;
        }

        if let Some((header, align)) = table_start(&lines, i) {
            let width = header.len();
            i += 2;
            let mut rows = Vec::new();
            // Como en GFM, la tabla sigue hasta una línea en blanco u otro bloque (una fila
            // sin `|` también es una fila).
            while i < lines.len()
                && !lines[i].trim().is_empty()
                && (lines[i].contains('|') || !is_block_start(lines[i]))
            {
                let mut row = table_cells(lines[i]);
                row.resize(width, String::new());
                rows.push(row);
                i += 1;
            }
            blocks.push(Block::Table {
                header,
                align,
                rows,
            });
            continue;
        }

        if is_rule(t) {
            blocks.push(Block::Rule);
            i += 1;
            continue;
        }

        if let Some((level, text)) = heading(t) {
            blocks.push(Block::Heading {
                level,
                text: text.to_string(),
            });
            i += 1;
            continue;
        }

        if let Some(marker) = ["- ", "* ", "+ "].into_iter().find(|m| t.starts_with(m)) {
            let mut items = Vec::new();
            while i < lines.len() {
                let item = lines[i].trim_start();
                let Some(text) = item.strip_prefix(marker) else {
                    break;
                };
                items.push(text.trim_end().to_string());
                i += 1;
            }
            blocks.push(Block::List(items));
            continue;
        }

        if t == ">" || t.starts_with("> ") {
            let mut quoted = Vec::new();
            while i < lines.len() {
                let item = lines[i].trim_start();
                if item == ">" {
                    quoted.push(String::new());
                } else if let Some(text) = item.strip_prefix("> ") {
                    quoted.push(text.trim_end().to_string());
                } else {
                    break;
                }
                i += 1;
            }
            blocks.push(Block::Quote(quoted.join("\n")));
            continue;
        }

        let mut paragraph = Vec::new();
        let start = i;
        while i < lines.len() {
            let current = lines[i];
            if current.trim().is_empty() || (i != start && is_block_start(current)) {
                break;
            }
            paragraph.push(current.trim_end());
            i += 1;
        }
        if paragraph.is_empty() {
            // Salvaguarda ante una línea que solo parecía el inicio de un bloque.
            paragraph.push(line.trim_end());
            i += 1;
        }
        blocks.push(Block::Paragraph(paragraph.join("\n")));
    }

    blocks
}

/// Longitud de un `<br>`, `<br/>` o `<br />` (sin distinguir mayúsculas) al principio de `rest`.
fn line_break_len(rest: &str) -> Option<usize> {
    let head = rest.get(..3)?;
    if !head.eq_ignore_ascii_case("<br") {
        return None;
    }
    let after = &rest[3..];
    let trimmed = after.trim_start_matches(' ');
    let skipped = after.len() - trimmed.len();
    if trimmed.starts_with("/>") {
        Some(3 + skipped + 2)
    } else if trimmed.starts_with('>') {
        Some(3 + skipped + 1)
    } else {
        None
    }
}

/// Busca la siguiente aparición de un delimitador recordando la última encontrada: si no hay
/// ninguna entre `from` y `found`, sirve para cualquier búsqueda posterior que empiece antes de
/// `found`. Así un delimitador sin cerrar no se busca hasta el final por cada carácter y el
/// análisis inline es lineal.
struct NextMatch {
    needle: &'static str,
    from: usize,
    found: Option<Option<usize>>,
}

impl NextMatch {
    fn new(needle: &'static str) -> Self {
        Self {
            needle,
            from: 0,
            found: None,
        }
    }

    /// Posición absoluta de la primera aparición en `input[start..]`.
    fn find(&mut self, input: &str, start: usize) -> Option<usize> {
        if let Some(found) = self.found
            && start >= self.from
            && found.is_none_or(|at| at >= start)
        {
            return found;
        }
        let found = input[start..].find(self.needle).map(|at| start + at);
        self.from = start;
        self.found = Some(found);
        found
    }
}

/// Fragmentos inline: texto, código, negrita, énfasis y enlaces http(s).
pub fn parse_inline(input: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut i = 0;
    let mut tick = NextMatch::new("`");
    let mut strong = NextMatch::new("**");
    let mut star = NextMatch::new("*");
    let mut label_end = NextMatch::new("](");
    let mut paren = NextMatch::new(")");

    fn flush(text: &mut String, out: &mut Vec<Inline>) {
        if !text.is_empty() {
            out.push(Inline::Text(std::mem::take(text)));
        }
    }

    while i < input.len() {
        let rest = &input[i..];

        if let Some(len) = line_break_len(rest) {
            flush(&mut text, &mut out);
            out.push(Inline::Break);
            i += len;
            continue;
        }

        if rest.starts_with('`')
            && let Some(end) = tick.find(input, i + 1)
        {
            flush(&mut text, &mut out);
            out.push(Inline::Code(input[i + 1..end].to_string()));
            i = end + 1;
            continue;
        }
        if rest.starts_with("**")
            && let Some(end) = strong.find(input, i + 2)
            && end > i + 2
        {
            flush(&mut text, &mut out);
            out.push(Inline::Strong(input[i + 2..end].to_string()));
            i = end + 2;
            continue;
        }
        if rest.starts_with('*')
            && let Some(end) = star.find(input, i + 1)
            && end > i + 1
        {
            flush(&mut text, &mut out);
            out.push(Inline::Emphasis(input[i + 1..end].to_string()));
            i = end + 1;
            continue;
        }
        if rest.starts_with('[')
            && let Some(label) = label_end.find(input, i + 1)
            && let Some(url_end) = paren.find(input, label + 2)
        {
            let url = &input[label + 2..url_end];
            if (url.starts_with("https://") || url.starts_with("http://"))
                && !url.chars().any(char::is_whitespace)
            {
                flush(&mut text, &mut out);
                out.push(Inline::Link {
                    text: input[i + 1..label].to_string(),
                    url: url.to_string(),
                });
                i = url_end + 1;
                continue;
            }
        }

        let ch = rest.chars().next().unwrap_or_default();
        text.push(ch);
        i += ch.len_utf8();
    }
    flush(&mut text, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_p10_el_parser_inline_es_lineal_sin_cierres() {
        let n = 40_000;
        let inputs = [
            "*".repeat(n),
            format!("`{}", "a".repeat(n)),
            "**a".repeat(n),
            "[".repeat(n),
            "[](".repeat(n),
            format!("{}](https://x", "[a".repeat(n)),
        ];
        let started = std::time::Instant::now();
        for input in &inputs {
            assert!(!parse_inline(input).is_empty());
        }
        assert!(
            started.elapsed() < std::time::Duration::from_millis(1000),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn audit_p10_mismo_resultado_con_cierres_lejanos() {
        assert_eq!(
            parse_inline("`a` y `b` [x](https://a.b) *c* **d** [y](ftp://z) `"),
            vec![
                Inline::Code("a".into()),
                Inline::Text(" y ".into()),
                Inline::Code("b".into()),
                Inline::Text(" ".into()),
                Inline::Link {
                    text: "x".into(),
                    url: "https://a.b".into()
                },
                Inline::Text(" ".into()),
                Inline::Emphasis("c".into()),
                Inline::Text(" ".into()),
                Inline::Strong("d".into()),
                Inline::Text(" [y](ftp://z) `".into()),
            ]
        );
    }

    #[test]
    fn i392_tablas_con_alineacion_y_celdas_inline() {
        let md = "Antes\n\n| Sección | Color |\n|:---|---:|\n| **Bugs** | rojo |\n| Ideas | `azul` |\n\nDespués";
        let blocks = parse_blocks(md);
        assert_eq!(blocks[0], Block::Paragraph("Antes".into()));
        assert_eq!(
            blocks[1],
            Block::Table {
                header: vec!["Sección".into(), "Color".into()],
                align: vec![Align::Left, Align::Right],
                rows: vec![
                    vec!["**Bugs**".into(), "rojo".into()],
                    vec!["Ideas".into(), "`azul`".into()],
                ],
            }
        );
        assert_eq!(blocks[2], Block::Paragraph("Después".into()));
    }

    #[test]
    fn i392_tabla_con_filas_cortas_o_largas_se_ajusta_a_la_cabecera() {
        let blocks = parse_blocks("a | b\n--- | ---\nuno\n1 | 2 | 3");
        let Block::Table { rows, .. } = &blocks[0] else {
            panic!("{blocks:?}");
        };
        assert_eq!(rows[0], vec!["uno".to_string(), String::new()]);
        assert_eq!(rows[1], vec!["1".to_string(), "2".to_string()]);
    }

    #[test]
    fn i392_sin_fila_separadora_no_es_tabla() {
        assert_eq!(
            parse_blocks("a | b\nc | d"),
            vec![Block::Paragraph("a | b\nc | d".into())]
        );
    }

    #[test]
    fn i392_separadores_horizontales() {
        assert_eq!(
            parse_blocks("uno\n\n---\n\ndos\n***\n___"),
            vec![
                Block::Paragraph("uno".into()),
                Block::Rule,
                Block::Paragraph("dos".into()),
                Block::Rule,
                Block::Rule,
            ]
        );
    }

    #[test]
    fn i392_br_es_un_salto_de_linea_y_el_resto_del_html_sigue_siendo_texto() {
        assert_eq!(
            parse_inline("uno<br>dos<br/>tres<BR />cuatro"),
            vec![
                Inline::Text("uno".into()),
                Inline::Break,
                Inline::Text("dos".into()),
                Inline::Break,
                Inline::Text("tres".into()),
                Inline::Break,
                Inline::Text("cuatro".into()),
            ]
        );
        assert_eq!(
            parse_inline("<b>x</b>"),
            vec![Inline::Text("<b>x</b>".into())]
        );
    }

    #[test]
    fn f_13_5_renderiza_bloques_sin_interpretar_html() {
        let md = "# Título\n\nTexto con <script>alert(1)</script>\nsegunda línea\n\n- uno\n- dos\n\n> cita\n> más\n\n```sh\ncargo test\n```";
        let blocks = parse_blocks(md);
        assert_eq!(
            blocks[0],
            Block::Heading {
                level: 1,
                text: "Título".into()
            }
        );
        assert_eq!(
            blocks[1],
            Block::Paragraph("Texto con <script>alert(1)</script>\nsegunda línea".into())
        );
        assert_eq!(blocks[2], Block::List(vec!["uno".into(), "dos".into()]));
        assert_eq!(blocks[3], Block::Quote("cita\nmás".into()));
        assert_eq!(
            blocks[4],
            Block::Code {
                language: Some("sh".into()),
                text: "cargo test".into()
            }
        );
    }

    #[test]
    fn f_13_5_el_markdown_inline_es_seguro_y_reconoce_lo_basico() {
        assert_eq!(
            parse_inline("Hola **mundo** y `código`"),
            vec![
                Inline::Text("Hola ".into()),
                Inline::Strong("mundo".into()),
                Inline::Text(" y ".into()),
                Inline::Code("código".into()),
            ]
        );
        assert_eq!(
            parse_inline("ver [issue](https://github.com/o/r/issues/7)"),
            vec![
                Inline::Text("ver ".into()),
                Inline::Link {
                    text: "issue".into(),
                    url: "https://github.com/o/r/issues/7".into(),
                },
            ]
        );
        assert_eq!(
            parse_inline("<img src=x onerror=alert(1)>"),
            vec![Inline::Text("<img src=x onerror=alert(1)>".into())]
        );
        assert_eq!(parse_blocks(""), Vec::new());
    }
}
