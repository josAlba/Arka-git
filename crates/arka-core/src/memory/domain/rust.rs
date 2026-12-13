//! F-21.1: extractor Rust sin dependencias externas de AST.
//!
//! Heurística determinista sobre el texto: símbolos por declaración, aristas de llamada/uso e
//! implementaciones. Todo hecho dudoso se marca `INFERRED` o `AMBIGUOUS`, nunca se inventa.

use std::collections::{BTreeMap, HashMap};

use super::types::{Confidence, Edge, EdgeKind, Node, NodeKind};

/// Referencia pendiente de resolver contra el resto del índice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolRef {
    pub from: String,
    pub label: String,
    pub kind: EdgeKind,
    pub confidence: Confidence,
}

/// Resultado de extraer un archivo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedFile {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub refs: Vec<SymbolRef>,
    pub tests: Vec<String>,
}

fn token_estimate(text: &str) -> u32 {
    (text.len() / 4).max(1) as u32
}

/// Módulo lógico a partir de la ruta relativa (`crates/arka-core/src/memory/x.rs` → `memory`).
pub fn module_for_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let parts: Vec<&str> = normalized.split('/').collect();
    if let Some(src) = parts.iter().position(|p| *p == "src") {
        let after: Vec<&str> = parts[src + 1..].to_vec();
        if after.len() > 1 {
            return after[..after.len() - 1].join("/");
        }
    }
    if parts.len() > 1 {
        return parts[parts.len() - 2].to_string();
    }
    "root".into()
}

/// Identificador estable dentro de una revisión.
pub fn symbol_id(kind: &NodeKind, path: &str, line: u32, label: &str) -> String {
    format!("{}:{}:{}:{}", kind.as_str(), path, line, label)
}

fn clean_type(rest: &str) -> String {
    let mut out = String::new();
    for ch in rest.trim().chars() {
        if ch.is_alphanumeric() || ch == '_' || ch == ':' {
            out.push(ch);
        } else {
            break;
        }
    }
    out.trim_matches(':').to_string()
}

fn is_test_attr(line: &str) -> bool {
    let t = line.trim();
    (t.starts_with("#[") && t.contains("test")) || t.starts_with("#[tokio::test")
}

fn is_attr(line: &str) -> bool {
    let t = line.trim();
    t.starts_with("#[") || t.starts_with("#![")
}

/// Extrae símbolos y referencias de un archivo Rust.
pub fn parse_rust(path: &str, source: &str, rev: &str) -> ParsedFile {
    let module = module_for_path(path);
    let mut out = ParsedFile::default();
    let module_id = symbol_id(&NodeKind::Module, path, 1, &module);
    out.nodes.push(Node {
        id: module_id.clone(),
        kind: NodeKind::Module,
        label: module.clone(),
        path: path.into(),
        start_line: 1,
        end_line: source.lines().count().max(1) as u32,
        rev: rev.into(),
        module: module.clone(),
        confidence: Confidence::Extracted,
        token_estimate: token_estimate(source),
        attrs: BTreeMap::new(),
    });

    let mut depth = 0i32;
    let mut impl_type: Option<String> = None;
    let mut impl_depth = 0i32;
    let mut current_fn: Option<(String, i32)> = None;
    let mut pending_test = false;
    let mut in_block_comment = false;

    for (idx, raw) in source.lines().enumerate() {
        let line_no = idx as u32 + 1;
        let line = raw.trim();
        if in_block_comment {
            if line.contains("*/") {
                in_block_comment = false;
            }
            continue;
        }
        if line.starts_with("/*") && !line.contains("*/") {
            in_block_comment = true;
            continue;
        }
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if is_attr(line) {
            if is_test_attr(line) {
                pending_test = true;
            }
            continue;
        }

        let before = depth;
        let opens = raw.matches('{').count() as i32;
        let closes = raw.matches('}').count() as i32;
        depth += opens - closes;

        if let Some(rest) = line.strip_prefix("impl") {
            let rest = rest.trim();
            let (trait_name, type_name) = match rest.split_once(" for ") {
                Some((tr, ty)) => (Some(clean_type(tr)), clean_type(ty)),
                None => (None, clean_type(rest)),
            };
            if !type_name.is_empty() {
                impl_type = Some(type_name.clone());
                impl_depth = depth;
                if let Some(tr) = trait_name.filter(|t| !t.is_empty()) {
                    let id = symbol_id(&NodeKind::Trait, &format!("{path}#impl"), line_no, &tr);
                    out.nodes.push(Node {
                        id: id.clone(),
                        kind: NodeKind::Trait,
                        label: tr.clone(),
                        path: path.into(),
                        start_line: line_no,
                        end_line: line_no,
                        rev: rev.into(),
                        module: module.clone(),
                        confidence: Confidence::Inferred,
                        token_estimate: 1,
                        attrs: BTreeMap::from([("inline".into(), "true".into())]),
                    });
                    out.refs.push(SymbolRef {
                        from: module_id.clone(),
                        label: type_name.clone(),
                        kind: EdgeKind::Implements,
                        confidence: Confidence::Inferred,
                    });
                }
            }
            continue;
        }

        let mut declaration: Option<(NodeKind, String, &str)> = None;
        let mut rest = line;
        for prefix in [
            "pub(crate) ",
            "pub(super) ",
            "pub ",
            "async ",
            "const ",
            "unsafe ",
            "extern ",
            "default ",
        ] {
            while rest.starts_with(prefix) {
                rest = rest[prefix.len()..].trim_start();
            }
        }
        if let Some(r) = rest.strip_prefix("fn ") {
            let name = clean_type(r);
            if !name.is_empty() {
                let is_test =
                    pending_test || path.contains("/tests/") || path.ends_with("_test.rs");
                let kind = if is_test {
                    NodeKind::Test
                } else if impl_type.is_some() {
                    NodeKind::Method
                } else {
                    NodeKind::Function
                };
                let label = match (&impl_type, kind.clone()) {
                    (Some(t), NodeKind::Method) => format!("{t}::{name}"),
                    _ => name.clone(),
                };
                declaration = Some((kind, label.clone(), "fn"));
            }
        } else if let Some(r) = rest.strip_prefix("struct ") {
            let name = clean_type(r);
            if !name.is_empty() {
                declaration = Some((NodeKind::Struct, name, "struct"));
            }
        } else if let Some(r) = rest.strip_prefix("enum ") {
            let name = clean_type(r);
            if !name.is_empty() {
                declaration = Some((NodeKind::Enum, name, "enum"));
            }
        } else if let Some(r) = rest.strip_prefix("trait ") {
            let name = clean_type(r);
            if !name.is_empty() {
                declaration = Some((NodeKind::Trait, name, "trait"));
            }
        } else if let Some(r) = rest.strip_prefix("type ") {
            let name = clean_type(r);
            if !name.is_empty() && rest.contains('=') {
                declaration = Some((NodeKind::TypeAlias, name, "type"));
            }
        } else if let Some(r) = rest
            .strip_prefix("const ")
            .or_else(|| rest.strip_prefix("static "))
        {
            let name = clean_type(r);
            if !name.is_empty() {
                declaration = Some((NodeKind::Const, name, "const"));
            }
        } else if let Some(r) = rest.strip_prefix("mod ") {
            let name = clean_type(r);
            if !name.is_empty() {
                declaration = Some((NodeKind::Module, name, "mod"));
            }
        } else if let Some(pos) = rest.find("macro_rules!") {
            let name = clean_type(&rest[pos + "macro_rules!".len()..]);
            if !name.is_empty() {
                declaration = Some((NodeKind::Macro, name, "macro"));
            }
        }

        if let Some((kind, label, _)) = declaration {
            let is_test = kind.is_test();
            let id = symbol_id(&kind, path, line_no, &label);
            let end = line_no;
            let mut attrs = BTreeMap::new();
            if let Some(t) = &impl_type {
                attrs.insert("impl".into(), t.clone());
            }
            if is_test {
                attrs.insert("test".into(), "true".into());
            }
            let node = Node {
                id: id.clone(),
                kind: kind.clone(),
                label: label.clone(),
                path: path.into(),
                start_line: line_no,
                end_line: end,
                rev: rev.into(),
                module: module.clone(),
                confidence: Confidence::Extracted,
                token_estimate: 8,
                attrs,
            };
            out.nodes.push(node);
            if matches!(kind, NodeKind::Function | NodeKind::Method | NodeKind::Test) {
                current_fn = Some((id.clone(), depth));
            } else {
                current_fn = None;
            }
            if is_test {
                out.tests.push(id.clone());
            }
            pending_test = false;
            // Cuerpo en la misma línea: sus llamadas también cuentan.
            if let Some(body) = line.split_once('{').map(|(_, b)| b)
                && matches!(kind, NodeKind::Function | NodeKind::Method | NodeKind::Test)
            {
                for label in call_labels(body) {
                    out.refs.push(SymbolRef {
                        from: id.clone(),
                        label,
                        kind: EdgeKind::Calls,
                        confidence: Confidence::Inferred,
                    });
                }
            }
            continue;
        }

        // `use` fuera de funciones: aristas de uso desde el módulo.
        if line.starts_with("use ") {
            for label in use_labels(line) {
                out.refs.push(SymbolRef {
                    from: module_id.clone(),
                    label,
                    kind: EdgeKind::Uses,
                    confidence: Confidence::Inferred,
                });
            }
        }

        if let Some((from, start_depth)) = &current_fn {
            // El cierre de la función termina la captura de llamadas.
            if depth < *start_depth
                || (depth == *start_depth && closes > 0 && line.starts_with('}'))
            {
                current_fn = None;
            } else {
                for label in call_labels(line) {
                    out.refs.push(SymbolRef {
                        from: from.clone(),
                        label,
                        kind: EdgeKind::Calls,
                        confidence: Confidence::Inferred,
                    });
                }
            }
        }

        if impl_type.is_some() && depth < impl_depth {
            impl_type = None;
        }
        if before > depth && current_fn.is_none() {
            // sin estado pendiente
        }
    }

    out
}

/// Etiquetas plausibles de una línea `use`.
fn use_labels(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let body = line
        .trim_start_matches("use ")
        .trim_start_matches("pub ")
        .trim_end_matches(';');
    for seg in body.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        if seg.len() > 2 && !matches!(seg, "crate" | "self" | "super" | "std" | "core" | "alloc") {
            out.push(seg.to_string());
        }
    }
    out
}

/// Identificadores invocados en una línea, excluyendo palabras clave y macros de atributos.
fn call_labels(line: &str) -> Vec<String> {
    const SKIP: &[&str] = &[
        "if",
        "while",
        "for",
        "match",
        "loop",
        "return",
        "Some",
        "None",
        "Ok",
        "Err",
        "vec",
        "println",
        "print",
        "format",
        "write",
        "writeln",
        "assert",
        "assert_eq",
        "assert_ne",
        "debug_assert",
        "debug_assert_eq",
        "panic",
        "unwrap",
        "expect",
        "clone",
        "into",
        "from",
        "new",
        "default",
        "len",
        "is_empty",
        "iter",
        "map",
        "filter",
        "collect",
        "push",
        "get",
        "insert",
        "remove",
        "contains",
        "to_string",
        "as_str",
        "as_ref",
        "then",
        "and_then",
        "await",
        "move",
        "async",
        "fn",
        "let",
        "mut",
        "impl",
        "dyn",
        "where",
        "as",
        "in",
        "ref",
        "Self",
        "self",
        "super",
        "crate",
        "test",
        "cfg",
        "derive",
        "allow",
        "warn",
        "deny",
        "tokio",
        "serde",
        "Clone",
        "Debug",
        "Default",
        "PartialEq",
        "Eq",
        "Serialize",
        "Deserialize",
    ];
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'_' || bytes[i].is_ascii_alphabetic() {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i] == b'_' || bytes[i].is_ascii_alphanumeric()) {
                i += 1;
            }
            let word = &line[start..i];
            let mut j = i;
            while j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            let invoked = j < bytes.len() && (bytes[j] == b'(' || bytes[j] == b'!');
            if invoked && word.len() > 2 && !SKIP.contains(&word) && !word.starts_with("r#") {
                out.push(word.to_string());
            }
        } else {
            i += 1;
        }
    }
    out
}

/// Extrae encabezados de Markdown como nodos de documentación (M29).
pub fn parse_markdown(path: &str, source: &str, rev: &str) -> ParsedFile {
    let module = module_for_path(path);
    let mut out = ParsedFile::default();
    let module_id = symbol_id(&NodeKind::Doc, path, 1, &module);
    out.nodes.push(Node {
        id: module_id.clone(),
        kind: NodeKind::Doc,
        label: module.clone(),
        path: path.into(),
        start_line: 1,
        end_line: source.lines().count().max(1) as u32,
        rev: rev.into(),
        module: module.clone(),
        confidence: Confidence::Extracted,
        token_estimate: token_estimate(source),
        attrs: BTreeMap::from([("format".into(), "markdown".into())]),
    });
    let mut current: Option<(String, u32)> = None;
    for (idx, line) in source.lines().enumerate() {
        let line_no = idx as u32 + 1;
        if let Some(title) = line.strip_prefix('#') {
            let title = title.trim_start_matches('#').trim();
            if !title.is_empty() {
                if let Some((id, start)) = current.take()
                    && let Some(node) = out.nodes.iter_mut().find(|n| n.id == id)
                {
                    node.end_line = line_no.saturating_sub(1).max(start);
                }
                let id = symbol_id(&NodeKind::Doc, path, line_no, title);
                out.nodes.push(Node {
                    id: id.clone(),
                    kind: NodeKind::Doc,
                    label: title.to_string(),
                    path: path.into(),
                    start_line: line_no,
                    end_line: line_no,
                    rev: rev.into(),
                    module: module.clone(),
                    confidence: Confidence::Extracted,
                    token_estimate: 8,
                    attrs: BTreeMap::new(),
                });
                out.refs.push(SymbolRef {
                    from: module_id.clone(),
                    label: title.to_string(),
                    kind: EdgeKind::Documents,
                    confidence: Confidence::Inferred,
                });
                current = Some((id, line_no));
            }
        }
    }
    out
}

/// Resuelve referencias contra los nodos del snapshot completo.
pub fn resolve_refs(nodes: &[Node], refs: &[SymbolRef]) -> (Vec<Edge>, Vec<super::types::Gap>) {
    let mut by_label: BTreeMap<&str, Vec<&Node>> = BTreeMap::new();
    // Ruta de cada nodo por id, una sola vez: buscarla por candidato era O(R·C·N).
    let mut path_of: HashMap<&str, &str> = HashMap::with_capacity(nodes.len());
    for node in nodes.iter() {
        by_label.entry(node.label.as_str()).or_default().push(node);
        path_of
            .entry(node.id.as_str())
            .or_insert(node.path.as_str());
    }
    let mut edges = Vec::new();
    let mut gaps = Vec::new();
    for r in refs {
        let Some(candidates) = by_label.get(r.label.as_str()) else {
            continue;
        };
        let from_path = path_of.get(r.from.as_str()).copied().unwrap_or_default();
        let target = candidates
            .iter()
            .find(|n| n.path == from_path)
            .or_else(|| candidates.first());
        match (candidates.len(), target) {
            (0, _) => {}
            (1, Some(t)) => edges.push(Edge {
                src: r.from.clone(),
                dst: t.id.clone(),
                kind: r.kind.clone(),
                confidence: r.confidence,
                weight: 1,
            }),
            (_, Some(t)) => {
                edges.push(Edge {
                    src: r.from.clone(),
                    dst: t.id.clone(),
                    kind: r.kind.clone(),
                    confidence: Confidence::Ambiguous,
                    weight: 1,
                });
                gaps.push(super::types::Gap {
                    node: r.from.clone(),
                    fact: format!(
                        "resolución ambigua de `{}` ({} candidatos)",
                        r.label,
                        candidates.len()
                    ),
                });
            }
            _ => {}
        }
    }
    (edges, gaps)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = r#"
use crate::shared::Bus;

pub struct Foo { x: i32 }

impl Foo {
    pub fn bar(&self) -> i32 { self.baz() }
    fn baz(&self) -> i32 { 1 }
}

pub fn helper() -> Foo { Foo { x: 1 } }

#[cfg(test)]
mod tests {
    #[test]
    fn comprueba_helper() {
        let _ = helper();
    }
}
"#;

    #[test]
    fn f_21_1_extrae_simbolos_y_llamadas() {
        let parsed = parse_rust("src/lib.rs", SRC, "r1");
        let labels: Vec<&str> = parsed.nodes.iter().map(|n| n.label.as_str()).collect();
        assert!(labels.contains(&"Foo"));
        assert!(labels.contains(&"Foo::bar"));
        assert!(labels.contains(&"Foo::baz"));
        assert!(labels.contains(&"helper"));
        assert!(labels.iter().any(|l| l.contains("comprueba_helper")));
        assert!(parsed.refs.iter().any(|r| r.label == "baz"));
        assert!(parsed.refs.iter().any(|r| r.label == "helper"));
    }

    #[test]
    fn f_21_1_resuelve_consumidores_y_marca_ambiguos() {
        let mut parsed = parse_rust("src/a.rs", "pub fn dup() {}\n", "r1");
        let mut other = parse_rust("src/b.rs", "pub fn dup() {}\n", "r1");
        let mut nodes = parsed.nodes.clone();
        nodes.append(&mut other.nodes);
        let refs = vec![SymbolRef {
            from: symbol_id(&NodeKind::Module, "src/a.rs", 1, "a"),
            label: "dup".into(),
            kind: EdgeKind::Calls,
            confidence: Confidence::Inferred,
        }];
        let (edges, gaps) = resolve_refs(&nodes, &refs);
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].confidence, Confidence::Ambiguous);
        assert_eq!(gaps.len(), 1);
        parsed.refs.clear();
    }

    #[test]
    fn f_21_1_resolver_prefiere_el_candidato_del_mismo_archivo() {
        let mut nodes = parse_rust("src/a.rs", "pub fn dup() {}\n", "r1").nodes;
        nodes.extend(parse_rust("src/b.rs", "pub fn dup() {}\n", "r1").nodes);
        let from = nodes
            .iter()
            .find(|n| n.path == "src/b.rs" && n.kind == NodeKind::Module)
            .map(|n| n.id.clone())
            .unwrap();
        let target = nodes
            .iter()
            .find(|n| n.path == "src/b.rs" && n.label == "dup")
            .map(|n| n.id.clone())
            .unwrap();
        let refs = vec![SymbolRef {
            from,
            label: "dup".into(),
            kind: EdgeKind::Calls,
            confidence: Confidence::Inferred,
        }];
        let (edges, _) = resolve_refs(&nodes, &refs);
        assert_eq!(edges[0].dst, target);
    }

    /// Medido con `arka-bench` sobre rust-lang/rust: con un recorrido lineal de los nodos por
    /// cada candidato, la indexación completa no terminaba en más de 12 min.
    #[test]
    fn f_21_1_resolver_escala_con_muchos_candidatos_por_nombre() {
        let nodes: Vec<Node> = (0..10_000)
            .map(|i| Node {
                id: format!("n{i}"),
                label: format!("f{}", i % 100),
                path: format!("src/m{}.rs", i % 500),
                ..Node::default()
            })
            .collect();
        let refs: Vec<SymbolRef> = (0..20_000)
            .map(|i| SymbolRef {
                from: format!("n{}", (i * 7) % 10_000),
                label: format!("f{}", i % 100),
                kind: EdgeKind::Calls,
                confidence: Confidence::Inferred,
            })
            .collect();
        let started = std::time::Instant::now();
        let (edges, _) = resolve_refs(&nodes, &refs);
        let elapsed = started.elapsed();
        assert_eq!(edges.len(), 20_000);
        assert!(
            elapsed < std::time::Duration::from_millis(1_500),
            "resolve_refs lento: {elapsed:?}"
        );
    }

    #[test]
    fn f_21_29_indexa_encabezados_markdown() {
        let doc = parse_markdown("docs/adr/0009.md", "# Contexto\n## Decisión\n", "r1");
        assert!(doc.nodes.iter().any(|n| n.label == "Contexto"));
        assert!(doc.nodes.iter().any(|n| n.label == "Decisión"));
        assert!(doc.refs.iter().any(|r| r.kind == EdgeKind::Documents));
    }
}
