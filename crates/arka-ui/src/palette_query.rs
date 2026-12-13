//! #363: chips de filtro de la paleta (`author:`, `path:`, `branch:`, `hash:`, `msg:`).
//!
//! Un prefijo conocido seguido de un valor y de un espacio se convierte en chip; lo demás es texto
//! libre. Con chips, la paleta busca commits en el historial con el filtro equivalente y ofrece
//! «Mostrar solo estos en el grafo».

use arka_contract::HistoryFilterDto;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipKind {
    Author,
    Path,
    Branch,
    Hash,
    Message,
}

impl ChipKind {
    pub const ALL: [ChipKind; 5] = [
        ChipKind::Author,
        ChipKind::Path,
        ChipKind::Branch,
        ChipKind::Hash,
        ChipKind::Message,
    ];

    pub const fn prefix(self) -> &'static str {
        match self {
            ChipKind::Author => "author",
            ChipKind::Path => "path",
            ChipKind::Branch => "branch",
            ChipKind::Hash => "hash",
            ChipKind::Message => "msg",
        }
    }

    /// Icono del chip (nombres de `icon_set`).
    pub const fn icon(self) -> &'static str {
        match self {
            ChipKind::Author => "user",
            ChipKind::Path => "file",
            ChipKind::Branch => "branch",
            ChipKind::Hash => "commit",
            ChipKind::Message => "search",
        }
    }

    /// Alias en español (la interfaz admite ambos idiomas).
    const fn alias(self) -> &'static str {
        match self {
            ChipKind::Author => "autor",
            ChipKind::Path => "ruta",
            ChipKind::Branch => "rama",
            ChipKind::Hash => "hash",
            ChipKind::Message => "mensaje",
        }
    }

    fn from_prefix(prefix: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| {
            k.prefix().eq_ignore_ascii_case(prefix) || k.alias().eq_ignore_ascii_case(prefix)
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub kind: ChipKind,
    pub value: String,
}

impl Chip {
    /// Texto del chip: «author: mei».
    pub fn label(&self) -> String {
        format!("{}: {}", self.kind.prefix(), self.value)
    }
}

fn as_chip(token: &str) -> Option<Chip> {
    let (prefix, value) = token.split_once(':')?;
    let kind = ChipKind::from_prefix(prefix)?;
    (!value.is_empty()).then(|| Chip {
        kind,
        value: value.to_string(),
    })
}

/// Separa los chips ya cerrados (seguidos de espacio) del texto que se sigue escribiendo.
pub fn absorb_chips(input: &str) -> (Vec<Chip>, String) {
    let tokens: Vec<&str> = input.split_whitespace().collect();
    let closed = input.ends_with(char::is_whitespace);
    let mut chips = Vec::new();
    let mut kept = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        let is_closed = closed || i + 1 < tokens.len();
        match as_chip(token).filter(|_| is_closed) {
            Some(chip) => chips.push(chip),
            None => kept.push(*token),
        }
    }
    if chips.is_empty() {
        return (chips, input.to_string());
    }
    let mut rest = kept.join(" ");
    if closed && !rest.is_empty() {
        rest.push(' ');
    }
    (chips, rest)
}

/// Todos los chips del conjunto: los ya absorbidos y los del texto, aunque el último siga abierto.
pub fn all_chips(chips: &[Chip], text: &str) -> (Vec<Chip>, String) {
    let mut all = chips.to_vec();
    let mut kept = Vec::new();
    for token in text.split_whitespace() {
        match as_chip(token) {
            Some(chip) => all.push(chip),
            None => kept.push(token),
        }
    }
    (all, kept.join(" "))
}

/// Filtro del historial equivalente; `None` si no hay chips (la paleta sigue siendo de comandos).
pub fn history_filter(chips: &[Chip], text: &str) -> Option<HistoryFilterDto> {
    if chips.is_empty() {
        return None;
    }
    let mut filter = HistoryFilterDto::default();
    let mut words: Vec<&str> = Vec::new();
    for chip in chips {
        let value = Some(chip.value.clone());
        match chip.kind {
            ChipKind::Author => filter.author = value,
            ChipKind::Path => filter.path = value,
            ChipKind::Hash => filter.hash = value,
            ChipKind::Branch => filter.branches = vec![chip.value.clone()],
            ChipKind::Message => words.push(&chip.value),
        }
    }
    words.extend(text.split_whitespace());
    filter.text = (!words.is_empty()).then(|| words.join(" "));
    Some(filter)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chip(kind: ChipKind, value: &str) -> Chip {
        Chip {
            kind,
            value: value.into(),
        }
    }

    #[test]
    fn i363_closed_prefix_becomes_chip_and_rest_stays() {
        let (chips, rest) = absorb_chips("author:mei search");
        assert_eq!(chips, vec![chip(ChipKind::Author, "mei")]);
        assert_eq!(chips[0].label(), "author: mei");
        assert_eq!(rest, "search");
    }

    #[test]
    fn i363_open_token_is_not_absorbed_yet() {
        assert_eq!(absorb_chips("author:me"), (vec![], "author:me".into()));
        assert_eq!(absorb_chips("author: x"), (vec![], "author: x".into()));
        assert_eq!(
            absorb_chips("todo: arreglar "),
            (vec![], "todo: arreglar ".into())
        );
    }

    #[test]
    fn i363_several_chips_any_case_and_order_kept() {
        let (chips, rest) = absorb_chips("fix PATH:src/ui.rs  msg:paleta ");
        assert_eq!(
            chips,
            vec![
                chip(ChipKind::Path, "src/ui.rs"),
                chip(ChipKind::Message, "paleta")
            ]
        );
        assert_eq!(rest, "fix ");
    }

    #[test]
    fn i363_spanish_aliases() {
        let (chips, rest) = absorb_chips("autor:mei rama:develop ruta:src mensaje:fix x");
        assert_eq!(
            chips,
            vec![
                chip(ChipKind::Author, "mei"),
                chip(ChipKind::Branch, "develop"),
                chip(ChipKind::Path, "src"),
                chip(ChipKind::Message, "fix"),
            ]
        );
        assert_eq!(rest, "x");
    }

    #[test]
    fn i363_all_chips_includes_the_open_one() {
        let (chips, rest) = all_chips(&[chip(ChipKind::Author, "mei")], "search hash:abc12");
        assert_eq!(
            chips,
            vec![chip(ChipKind::Author, "mei"), chip(ChipKind::Hash, "abc12")]
        );
        assert_eq!(rest, "search");
    }

    #[test]
    fn i363_filter_maps_each_chip() {
        assert_eq!(history_filter(&[], "search"), None);
        let f = history_filter(
            &[
                chip(ChipKind::Author, "mei"),
                chip(ChipKind::Path, "src"),
                chip(ChipKind::Branch, "develop"),
                chip(ChipKind::Hash, "abc"),
            ],
            "  search  ",
        )
        .expect("filtro");
        assert_eq!(f.author.as_deref(), Some("mei"));
        assert_eq!(f.path.as_deref(), Some("src"));
        assert_eq!(f.branches, vec!["develop".to_string()]);
        assert_eq!(f.hash.as_deref(), Some("abc"));
        assert_eq!(f.text.as_deref(), Some("search"));
    }

    #[test]
    fn i363_message_chip_and_free_text_join() {
        let f = history_filter(&[chip(ChipKind::Message, "paleta")], "fix").expect("filtro");
        assert_eq!(f.text.as_deref(), Some("paleta fix"));
        let f = history_filter(&[chip(ChipKind::Author, "mei")], "  ").expect("filtro");
        assert_eq!(f.text, None);
    }
}
