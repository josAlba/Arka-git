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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Code(String),
    Strong(String),
    Emphasis(String),
    Link { text: String, url: String },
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

/// Fragmentos inline: texto, código, negrita, énfasis y enlaces http(s).
pub fn parse_inline(input: &str) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut i = 0;

    fn flush(text: &mut String, out: &mut Vec<Inline>) {
        if !text.is_empty() {
            out.push(Inline::Text(std::mem::take(text)));
        }
    }

    while i < input.len() {
        let rest = &input[i..];

        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            flush(&mut text, &mut out);
            out.push(Inline::Code(after[..end].to_string()));
            i += 1 + end + 1;
            continue;
        }
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && end > 0
        {
            flush(&mut text, &mut out);
            out.push(Inline::Strong(after[..end].to_string()));
            i += 2 + end + 2;
            continue;
        }
        if let Some(after) = rest.strip_prefix('*')
            && let Some(end) = after.find('*')
            && end > 0
        {
            flush(&mut text, &mut out);
            out.push(Inline::Emphasis(after[..end].to_string()));
            i += 1 + end + 1;
            continue;
        }
        if let Some(after) = rest.strip_prefix('[')
            && let Some(label_end) = after.find("](")
            && let Some(url_end) = after[label_end + 2..].find(')')
        {
            let label = &after[..label_end];
            let url = &after[label_end + 2..label_end + 2 + url_end];
            if (url.starts_with("https://") || url.starts_with("http://"))
                && !url.chars().any(char::is_whitespace)
            {
                flush(&mut text, &mut out);
                out.push(Inline::Link {
                    text: label.to_string(),
                    url: url.to_string(),
                });
                i += 1 + label_end + 2 + url_end + 1;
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
