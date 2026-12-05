//! Servicios puros para las reglas de identidad (F-20.3).

/// `git@github.com:ana/lib.git` / `https://github.com/ana/lib` → `github.com/ana/lib`
pub fn normalize_remote(url: &str) -> String {
    let mut s = url.trim();
    // Esquema (`https://`, `git+ssh://`…).
    if let Some(i) = s.find("://")
        && i > 0
        && s[..i]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '+')
    {
        s = &s[i + 3..];
    }
    // Usuario (`git@`).
    if let Some(i) = s.find(['@', '/'])
        && i > 0
        && s[i..].starts_with('@')
    {
        s = &s[i + 1..];
    }
    // Sintaxis SCP `host:ruta` → `host/ruta` (pero no `host:puerto`).
    let mut out = s.to_string();
    if let Some(i) = s.find(['/', ':']) {
        let after = &s[i + 1..];
        if i > 0 && s[i..].starts_with(':') && !after.starts_with(|c: char| c.is_ascii_digit()) {
            out = format!("{}/{}", &s[..i], after);
        }
    }
    let without_git = out.strip_suffix(".git").unwrap_or(&out);
    without_git.trim_end_matches('/').to_string()
}

/// `~/work/**` → `<home>/work/**` (sin tocar rutas absolutas ni remotos).
/// Sin `home` la regla se queda literal: `arka-core` no consulta el entorno.
pub fn expand_home(pattern: &str, home: Option<&str>) -> String {
    let Some(home) = home.map(str::trim).filter(|h| !h.is_empty()) else {
        return pattern.to_string();
    };
    let home = home.trim_end_matches(['/', '\\']);
    if pattern == "~" {
        home.to_string()
    } else if let Some(rest) = pattern.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else if let Some(rest) = pattern.strip_prefix("~\\") {
        format!("{home}\\{rest}")
    } else {
        pattern.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Literal(char),
    /// `*`: cualquier cosa dentro de un segmento.
    Star,
    /// `**`: cualquier cosa, incluidos separadores.
    DoubleStar,
}

fn tokenize(pattern: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        tokens.push(match c {
            '*' if chars.peek() == Some(&'*') => {
                chars.next();
                Token::DoubleStar
            }
            '*' => Token::Star,
            other => Token::Literal(other),
        });
    }
    tokens
}

fn matches(tokens: &[Token], value: &[char]) -> bool {
    match tokens.split_first() {
        None => value.is_empty(),
        Some((Token::Literal(c), rest)) => value.first() == Some(c) && matches(rest, &value[1..]),
        Some((Token::Star, rest)) => {
            let segment_end = value.iter().position(|c| *c == '/').unwrap_or(value.len());
            (0..=segment_end).any(|i| matches(rest, &value[i..]))
        }
        Some((Token::DoubleStar, rest)) => {
            let line_end = value
                .iter()
                .position(|c| matches!(c, '\n' | '\r'))
                .unwrap_or(value.len());
            (0..=line_end).any(|i| matches(rest, &value[i..]))
        }
    }
}

/// Glob con `*` (sin cruzar `/`) y `**` (cualquier cosa). El resto de caracteres es literal.
/// `dir/**` también coincide con la propia carpeta `dir`.
pub fn glob_match(pattern: &str, value: &str) -> bool {
    let tokens = tokenize(pattern);
    let chars: Vec<char> = value.chars().collect();
    if matches(&tokens, &chars) {
        return true;
    }
    let mut with_slash = chars;
    with_slash.push('/');
    matches(&tokens, &with_slash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_20_3_normaliza_remotos_de_cualquier_forma() {
        assert_eq!(
            normalize_remote("git@github.com:ana/lib.git"),
            "github.com/ana/lib"
        );
        assert_eq!(
            normalize_remote(" https://github.com/ana/lib/ "),
            "github.com/ana/lib"
        );
        assert_eq!(
            normalize_remote("https://user@gitlab.com/g/p.git"),
            "gitlab.com/g/p"
        );
        assert_eq!(
            normalize_remote("ssh://git@host.com:2222/g/p.git"),
            "host.com:2222/g/p"
        );
        assert_eq!(
            normalize_remote("git+ssh://git@host.com/g/p"),
            "host.com/g/p"
        );
    }

    #[test]
    fn f_20_3_glob_con_una_y_dos_estrellas() {
        assert!(glob_match("/Users/ana/work/**", "/Users/ana/work/a/b"));
        assert!(
            glob_match("/Users/ana/work/**", "/Users/ana/work"),
            "la carpeta raíz también coincide"
        );
        assert!(!glob_match("/Users/ana/work/**", "/Users/ana/workshop"));
        assert!(glob_match("github.com/ana/*", "github.com/ana/lib"));
        assert!(!glob_match("github.com/ana/*", "github.com/ana/lib/x"));
        assert!(!glob_match("github.com/ana/*", "github.com/anabel/lib"));
        assert!(
            glob_match("a.b+c(d)", "a.b+c(d)"),
            "los metacaracteres son literales"
        );
        assert!(!glob_match("a.b", "axb"));
        assert!(glob_match("**/cliente/*", "x/y/cliente/api"));
    }

    #[test]
    fn f_20_3_expande_el_home_en_las_reglas_de_ruta() {
        assert_eq!(
            expand_home("~/work/**", Some("/Users/ana")),
            "/Users/ana/work/**"
        );
        assert_eq!(expand_home("~", Some("/Users/ana/")), "/Users/ana");
        assert_eq!(
            expand_home("~/work/**", None),
            "~/work/**",
            "sin home la regla queda literal"
        );
        assert_eq!(
            expand_home("/abs/**", Some("/Users/ana")),
            "/abs/**",
            "las rutas absolutas no cambian"
        );
        assert_eq!(
            expand_home("github.com/ana/*", Some("/Users/ana")),
            "github.com/ana/*",
            "los remotos nunca se expanden"
        );
    }
}
