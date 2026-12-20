//! F-33.9 (#394): pintado seguro de tokens como nodos de texto (nunca HTML interpretado).

use leptos::prelude::*;

use crate::syntax::{Language, Token, TokenKind, highlight_allowed, tokenize_text};

/// Pinta los tokens de una linea/contenido como nodos de texto de Leptos.
pub fn tokens_view(tokens: &[Token]) -> AnyView {
    tokens
        .iter()
        .map(|t| {
            if t.kind == TokenKind::Plain {
                t.text.clone().into_any()
            } else {
                view! { <span class=format!("tok {}", t.kind.class())>{t.text.clone()}</span> }
                    .into_any()
            }
        })
        .collect_view()
        .into_any()
}

/// Texto de un bloque de codigo con resaltado (o texto plano si es enorme o no tiene lenguaje).
pub fn code_view(lang: Language, text: &str) -> AnyView {
    if lang == Language::PlainText || !highlight_allowed(text.split('\n').count()) {
        return text.to_string().into_any();
    }
    let lines = tokenize_text(lang, text);
    let mut nodes: Vec<AnyView> = Vec::with_capacity(lines.len() * 2);
    for (i, line) in lines.iter().enumerate() {
        if i > 0 {
            nodes.push("\n".to_string().into_any());
        }
        nodes.push(tokens_view(line));
    }
    nodes.into_iter().collect_view().into_any()
}
