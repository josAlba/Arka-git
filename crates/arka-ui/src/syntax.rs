//! F-33.9 (#394): detección de lenguaje, tokenizador de sintaxis y resolución de tema.
//! Lógica pura (se prueba en nativo); el pintado de tokens vive en `components/syntax_code.rs`.

use arka_contract::SyntaxTheme;

use crate::diff::{DiffKind, DiffLine};

/// Lenguajes de la primera tanda de F-33.9. Cualquier otro cae a `PlainText`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    Rust,
    TypeScript,
    JavaScript,
    Python,
    Go,
    Java,
    Kotlin,
    CSharp,
    C,
    Cpp,
    Php,
    Swift,
    Sql,
    Shell,
    Html,
    Css,
    Json,
    Yaml,
    Toml,
    Markdown,
    Dockerfile,
    PlainText,
}

impl Language {
    /// Identificador corto para atributos/clases de vista previa.
    pub fn id(self) -> &'static str {
        match self {
            Self::Rust => "rust",
            Self::TypeScript => "typescript",
            Self::JavaScript => "javascript",
            Self::Python => "python",
            Self::Go => "go",
            Self::Java => "java",
            Self::Kotlin => "kotlin",
            Self::CSharp => "csharp",
            Self::C => "c",
            Self::Cpp => "cpp",
            Self::Php => "php",
            Self::Swift => "swift",
            Self::Sql => "sql",
            Self::Shell => "shell",
            Self::Html => "html",
            Self::Css => "css",
            Self::Json => "json",
            Self::Yaml => "yaml",
            Self::Toml => "toml",
            Self::Markdown => "markdown",
            Self::Dockerfile => "dockerfile",
            Self::PlainText => "plaintext",
        }
    }

    /// Nombre legible del lenguaje (sin traducir; es un dato técnico).
    pub fn label(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::TypeScript => "TypeScript",
            Self::JavaScript => "JavaScript",
            Self::Python => "Python",
            Self::Go => "Go",
            Self::Java => "Java",
            Self::Kotlin => "Kotlin",
            Self::CSharp => "C#",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Php => "PHP",
            Self::Swift => "Swift",
            Self::Sql => "SQL",
            Self::Shell => "Shell",
            Self::Html => "HTML",
            Self::Css => "CSS",
            Self::Json => "JSON",
            Self::Yaml => "YAML",
            Self::Toml => "TOML",
            Self::Markdown => "Markdown",
            Self::Dockerfile => "Dockerfile",
            Self::PlainText => "Plain text",
        }
    }

    /// Lenguaje de un bloque de código Markdown (```lenguaje).
    pub fn from_fence(name: &str) -> Self {
        let name = name.trim().to_ascii_lowercase();
        match name.as_str() {
            "rust" | "rs" => Self::Rust,
            "ts" | "tsx" | "typescript" => Self::TypeScript,
            "js" | "jsx" | "javascript" => Self::JavaScript,
            "py" | "python" | "python3" => Self::Python,
            "go" | "golang" => Self::Go,
            "java" => Self::Java,
            "kt" | "kts" | "kotlin" => Self::Kotlin,
            "cs" | "csharp" | "c#" => Self::CSharp,
            "c" => Self::C,
            "cpp" | "c++" | "cc" | "cxx" => Self::Cpp,
            "php" => Self::Php,
            "swift" => Self::Swift,
            "sql" => Self::Sql,
            "sh" | "bash" | "zsh" | "shell" | "console" | "fish" => Self::Shell,
            "html" | "htm" | "xhtml" => Self::Html,
            "css" | "scss" | "sass" | "less" => Self::Css,
            "json" | "jsonc" => Self::Json,
            "yaml" | "yml" => Self::Yaml,
            "toml" => Self::Toml,
            "md" | "markdown" | "mdx" => Self::Markdown,
            "dockerfile" | "docker" => Self::Dockerfile,
            _ => Self::PlainText,
        }
    }
}

/// Clase semántica de un token; cada una tiene su variable CSS `--syn-*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    Type,
    Function,
    Method,
    Variable,
    Parameter,
    Property,
    Constant,
    String,
    Number,
    Comment,
    Operator,
    Annotation,
    Macro,
}

impl TokenKind {
    /// Clase CSS del token (`tok <clase>`, p. ej. `tok keyword`).
    pub fn class(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Keyword => "keyword",
            Self::Type => "type",
            Self::Function => "function",
            Self::Method => "method",
            Self::Variable => "variable",
            Self::Parameter => "parameter",
            Self::Property => "property",
            Self::Constant => "constant",
            Self::String => "string",
            Self::Number => "number",
            Self::Comment => "comment",
            Self::Operator => "operator",
            Self::Annotation => "annotation",
            Self::Macro => "macro",
        }
    }
}

/// Trozo de código con su clase semántica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub text: String,
}

impl Token {
    fn new(kind: TokenKind, text: impl Into<String>) -> Self {
        Self {
            kind,
            text: text.into(),
        }
    }
}

/// Estado que sobrevive entre líneas de un mismo archivo/diff.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LexState {
    block_close: Option<&'static str>,
    block_open: Option<&'static str>,
    block_depth: usize,
    string_close: Option<&'static str>,
}

/// Límite de líneas de un diff que se resaltan; por encima se muestra texto plano con aviso.
pub const MAX_HIGHLIGHT_LINES: usize = 1_500;

/// ¿Se resalta un diff de `line_count` líneas?
pub fn highlight_allowed(line_count: usize) -> bool {
    line_count <= MAX_HIGHLIGHT_LINES
}

/// Resuelve el tema de sintaxis a su identificador CSS (`data-code-theme`).
pub fn resolved_code_theme(choice: SyntaxTheme, app_dark: bool) -> &'static str {
    match choice {
        SyntaxTheme::Follow => {
            if app_dark {
                "github-dark"
            } else {
                "github-light"
            }
        }
        SyntaxTheme::GithubLight => "github-light",
        SyntaxTheme::GithubDark => "github-dark",
        SyntaxTheme::Monokai => "monokai",
        SyntaxTheme::OneDark => "one-dark",
    }
}

/// Detecta el lenguaje por extensión o nombre de archivo.
pub fn detect_language(path: &str) -> Language {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    if name == "dockerfile" || name.starts_with("dockerfile.") {
        return Language::Dockerfile;
    }
    let ext = name.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
    match ext {
        "rs" => Language::Rust,
        "ts" | "tsx" | "mts" | "cts" => Language::TypeScript,
        "js" | "jsx" | "mjs" | "cjs" => Language::JavaScript,
        "py" | "pyw" => Language::Python,
        "go" => Language::Go,
        "java" => Language::Java,
        "kt" | "kts" => Language::Kotlin,
        "cs" => Language::CSharp,
        "c" | "h" => Language::C,
        "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Language::Cpp,
        "php" => Language::Php,
        "swift" => Language::Swift,
        "sql" => Language::Sql,
        "sh" | "bash" | "zsh" | "ksh" | "fish" => Language::Shell,
        "html" | "htm" | "xhtml" => Language::Html,
        "css" | "scss" | "sass" | "less" => Language::Css,
        "json" | "jsonc" => Language::Json,
        "yaml" | "yml" => Language::Yaml,
        "toml" => Language::Toml,
        "md" | "markdown" | "mdx" => Language::Markdown,
        _ => Language::PlainText,
    }
}

/// Detecta el lenguaje de un diff por sus cabeceras (`+++ b/…` o `diff --git a/… b/…`).
pub fn diff_language(diff: &str) -> Language {
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ")
            && let Some(path) = rest.split_whitespace().last()
        {
            let path = path.trim_start_matches("b/");
            let lang = detect_language(path);
            if lang != Language::PlainText {
                return lang;
            }
        }
        if let Some(rest) = line.strip_prefix("+++ ") {
            let path = rest.split('\t').next().unwrap_or(rest).trim();
            let path = path.trim_start_matches("b/");
            if !path.is_empty() && path != "/dev/null" {
                let lang = detect_language(path);
                if lang != Language::PlainText {
                    return lang;
                }
            }
        }
    }
    Language::PlainText
}

const QUOTES_BOTH: &[char] = &['"', '\''];
const Q_NONE: &[char] = &[];
const QUOTES_DOUBLE: &[char] = &['"'];

struct Spec {
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str, bool)>,
    multiline_strings: &'static [(&'static str, &'static str)],
    quotes: &'static [char],
    keywords: &'static [&'static str],
    types: &'static [&'static str],
    constants: &'static [&'static str],
    annotations_at: bool,
    case_insensitive_keywords: bool,
    backslash_escapes: bool,
}

const K_NONE: &[&str] = &[];

const KW_RUST: &[&str] = &[
    "as",
    "async",
    "await",
    "break",
    "const",
    "continue",
    "crate",
    "dyn",
    "else",
    "enum",
    "extern",
    "fn",
    "for",
    "if",
    "impl",
    "in",
    "let",
    "loop",
    "match",
    "mod",
    "move",
    "mut",
    "pub",
    "ref",
    "return",
    "self",
    "Self",
    "static",
    "struct",
    "super",
    "trait",
    "type",
    "unsafe",
    "use",
    "where",
    "while",
    "yield",
    "macro_rules",
    "union",
];
const TY_RUST: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32",
    "f64", "bool", "char", "str", "String", "Vec", "Option", "Result", "Box", "Arc", "Rc",
    "HashMap", "HashSet", "BTreeMap", "BTreeSet", "Cow", "Path", "PathBuf",
];
const CO_RUST: &[&str] = &["true", "false", "None", "Some", "Ok", "Err"];

const KW_JS: &[&str] = &[
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "finally",
    "for",
    "from",
    "function",
    "get",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "namespace",
    "new",
    "of",
    "private",
    "protected",
    "public",
    "readonly",
    "return",
    "set",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "try",
    "type",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "abstract",
    "declare",
    "constructor",
];
const TY_JS: &[&str] = &[
    "any", "unknown", "never", "string", "number", "boolean", "bigint", "symbol", "object",
    "Array", "Promise", "Record", "Map", "Set", "Date", "RegExp", "Error", "Function", "Object",
    "String", "Number", "Boolean",
];
const CO_JS: &[&str] = &["true", "false", "null", "undefined", "NaN", "Infinity"];

const KW_PY: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield", "match",
    "case",
];
const TY_PY: &[&str] = &[
    "int",
    "float",
    "str",
    "bool",
    "list",
    "dict",
    "set",
    "tuple",
    "bytes",
    "object",
    "complex",
    "range",
    "frozenset",
    "type",
    "List",
    "Dict",
    "Set",
    "Tuple",
    "Optional",
    "Any",
    "Union",
];
const CO_PY: &[&str] = &["True", "False", "None"];

const KW_GO: &[&str] = &[
    "break",
    "default",
    "func",
    "interface",
    "select",
    "case",
    "defer",
    "go",
    "map",
    "struct",
    "chan",
    "else",
    "goto",
    "package",
    "switch",
    "const",
    "fallthrough",
    "if",
    "range",
    "type",
    "continue",
    "for",
    "import",
    "return",
    "var",
];
const TY_GO: &[&str] = &[
    "bool",
    "byte",
    "complex64",
    "complex128",
    "error",
    "float32",
    "float64",
    "int",
    "int8",
    "int16",
    "int32",
    "int64",
    "rune",
    "string",
    "uint",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "uintptr",
    "any",
];
const CO_GO: &[&str] = &["true", "false", "nil", "iota"];

const KW_JAVA: &[&str] = &[
    "abstract",
    "assert",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "else",
    "enum",
    "extends",
    "final",
    "finally",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "interface",
    "native",
    "new",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "try",
    "volatile",
    "while",
    "var",
    "record",
    "sealed",
    "permits",
    "yield",
];
const TY_JAVA: &[&str] = &[
    "boolean",
    "byte",
    "char",
    "double",
    "float",
    "int",
    "long",
    "short",
    "void",
    "String",
    "Object",
    "Integer",
    "Long",
    "Double",
    "Float",
    "Boolean",
    "Character",
    "Byte",
    "Short",
    "List",
    "Map",
    "Set",
    "Optional",
    "Stream",
];
const CO_JAVA: &[&str] = &["true", "false", "null"];

const KW_KOTLIN: &[&str] = &[
    "as",
    "break",
    "class",
    "continue",
    "do",
    "else",
    "for",
    "fun",
    "if",
    "in",
    "interface",
    "is",
    "object",
    "package",
    "return",
    "super",
    "this",
    "throw",
    "try",
    "typealias",
    "val",
    "var",
    "when",
    "while",
    "by",
    "catch",
    "constructor",
    "delegate",
    "dynamic",
    "field",
    "file",
    "finally",
    "get",
    "import",
    "init",
    "param",
    "property",
    "receiver",
    "set",
    "setparam",
    "where",
    "actual",
    "abstract",
    "annotation",
    "companion",
    "const",
    "crossinline",
    "data",
    "enum",
    "expect",
    "external",
    "final",
    "infix",
    "inline",
    "inner",
    "internal",
    "lateinit",
    "noinline",
    "open",
    "operator",
    "out",
    "override",
    "private",
    "protected",
    "public",
    "reified",
    "sealed",
    "suspend",
    "tailrec",
    "vararg",
];
const TY_KOTLIN: &[&str] = &[
    "Int", "Long", "Short", "Byte", "Float", "Double", "Boolean", "Char", "String", "Unit", "Any",
    "Nothing", "List", "Map", "Set", "Array",
];
const CO_KOTLIN: &[&str] = &["true", "false", "null"];

const KW_CSHARP: &[&str] = &[
    "abstract",
    "as",
    "base",
    "break",
    "case",
    "catch",
    "checked",
    "class",
    "const",
    "continue",
    "default",
    "delegate",
    "do",
    "else",
    "enum",
    "event",
    "explicit",
    "extern",
    "finally",
    "fixed",
    "for",
    "foreach",
    "goto",
    "if",
    "implicit",
    "in",
    "interface",
    "internal",
    "is",
    "lock",
    "namespace",
    "new",
    "operator",
    "out",
    "override",
    "params",
    "private",
    "protected",
    "public",
    "readonly",
    "ref",
    "return",
    "sealed",
    "sizeof",
    "stackalloc",
    "static",
    "struct",
    "switch",
    "this",
    "throw",
    "try",
    "typeof",
    "unchecked",
    "unsafe",
    "using",
    "virtual",
    "volatile",
    "while",
    "async",
    "await",
    "var",
    "record",
    "init",
    "required",
];
const TY_CSHARP: &[&str] = &[
    "bool",
    "byte",
    "char",
    "decimal",
    "double",
    "float",
    "int",
    "long",
    "object",
    "sbyte",
    "short",
    "string",
    "uint",
    "ulong",
    "ushort",
    "void",
    "dynamic",
    "Task",
    "List",
    "Dictionary",
    "IEnumerable",
];
const CO_CSHARP: &[&str] = &["true", "false", "null"];

const KW_C: &[&str] = &[
    "auto", "break", "case", "const", "continue", "default", "do", "else", "enum", "extern", "for",
    "goto", "if", "inline", "register", "restrict", "return", "sizeof", "static", "struct",
    "switch", "typedef", "union", "volatile", "while",
];
const TY_C: &[&str] = &[
    "char", "double", "float", "int", "long", "short", "signed", "unsigned", "void", "bool",
    "size_t", "ssize_t", "uint8_t", "uint16_t", "uint32_t", "uint64_t", "int8_t", "int16_t",
    "int32_t", "int64_t", "FILE",
];
const KW_CPP: &[&str] = &[
    "alignas",
    "alignof",
    "and",
    "and_eq",
    "asm",
    "bitand",
    "bitor",
    "break",
    "case",
    "catch",
    "class",
    "compl",
    "concept",
    "const",
    "consteval",
    "constexpr",
    "constinit",
    "const_cast",
    "continue",
    "co_await",
    "co_return",
    "co_yield",
    "decltype",
    "default",
    "delete",
    "do",
    "dynamic_cast",
    "else",
    "enum",
    "explicit",
    "export",
    "extern",
    "for",
    "friend",
    "goto",
    "if",
    "inline",
    "mutable",
    "namespace",
    "new",
    "noexcept",
    "not",
    "not_eq",
    "operator",
    "or",
    "or_eq",
    "private",
    "protected",
    "public",
    "reinterpret_cast",
    "requires",
    "return",
    "sizeof",
    "static",
    "static_assert",
    "static_cast",
    "struct",
    "switch",
    "template",
    "this",
    "thread_local",
    "throw",
    "try",
    "typedef",
    "typeid",
    "typename",
    "union",
    "using",
    "virtual",
    "volatile",
    "while",
    "xor",
    "xor_eq",
];
const TY_CPP: &[&str] = &[
    "bool",
    "char",
    "char8_t",
    "char16_t",
    "char32_t",
    "double",
    "float",
    "int",
    "long",
    "short",
    "signed",
    "unsigned",
    "void",
    "size_t",
    "string",
    "vector",
    "map",
    "set",
    "unique_ptr",
    "shared_ptr",
    "auto",
];
const CO_CPP: &[&str] = &["true", "false", "nullptr"];

const KW_PHP: &[&str] = &[
    "abstract",
    "and",
    "array",
    "as",
    "break",
    "callable",
    "case",
    "catch",
    "class",
    "clone",
    "const",
    "continue",
    "declare",
    "default",
    "die",
    "do",
    "echo",
    "else",
    "elseif",
    "empty",
    "enddeclare",
    "endfor",
    "endforeach",
    "endif",
    "endswitch",
    "endwhile",
    "eval",
    "exit",
    "extends",
    "final",
    "finally",
    "fn",
    "for",
    "foreach",
    "function",
    "global",
    "goto",
    "if",
    "implements",
    "include",
    "include_once",
    "instanceof",
    "insteadof",
    "interface",
    "isset",
    "list",
    "match",
    "namespace",
    "new",
    "or",
    "print",
    "private",
    "protected",
    "public",
    "readonly",
    "require",
    "require_once",
    "return",
    "static",
    "switch",
    "throw",
    "trait",
    "try",
    "unset",
    "use",
    "var",
    "while",
    "xor",
    "yield",
];
const TY_PHP: &[&str] = &[
    "int", "float", "string", "bool", "array", "object", "callable", "iterable", "void", "mixed",
    "never", "self", "parent",
];
const CO_PHP: &[&str] = &["true", "false", "null"];

const KW_SWIFT: &[&str] = &[
    "associatedtype",
    "class",
    "deinit",
    "enum",
    "extension",
    "fileprivate",
    "func",
    "import",
    "init",
    "inout",
    "internal",
    "let",
    "open",
    "operator",
    "private",
    "precedencegroup",
    "protocol",
    "public",
    "rethrows",
    "static",
    "struct",
    "subscript",
    "typealias",
    "var",
    "break",
    "case",
    "catch",
    "continue",
    "default",
    "defer",
    "do",
    "else",
    "fallthrough",
    "for",
    "guard",
    "if",
    "in",
    "repeat",
    "return",
    "throw",
    "switch",
    "where",
    "while",
    "as",
    "is",
    "super",
    "self",
    "Self",
    "throws",
    "try",
];
const TY_SWIFT: &[&str] = &[
    "Int",
    "UInt",
    "Int8",
    "Int16",
    "Int32",
    "Int64",
    "Float",
    "Double",
    "Bool",
    "String",
    "Character",
    "Array",
    "Dictionary",
    "Set",
    "Optional",
    "Any",
    "Void",
    "URL",
    "Date",
    "Data",
];
const CO_SWIFT: &[&str] = &["true", "false", "nil"];

const KW_SQL: &[&str] = &[
    "select",
    "from",
    "where",
    "insert",
    "into",
    "values",
    "update",
    "set",
    "delete",
    "create",
    "table",
    "alter",
    "drop",
    "index",
    "view",
    "join",
    "left",
    "right",
    "inner",
    "outer",
    "on",
    "group",
    "by",
    "order",
    "having",
    "limit",
    "offset",
    "as",
    "and",
    "or",
    "not",
    "is",
    "in",
    "like",
    "between",
    "exists",
    "distinct",
    "union",
    "all",
    "case",
    "when",
    "then",
    "else",
    "end",
    "primary",
    "key",
    "foreign",
    "references",
    "constraint",
    "default",
    "unique",
    "check",
    "with",
    "returning",
    "asc",
    "desc",
];
const TY_SQL: &[&str] = &[
    "integer",
    "int",
    "bigint",
    "smallint",
    "varchar",
    "char",
    "text",
    "boolean",
    "date",
    "timestamp",
    "decimal",
    "numeric",
    "real",
    "float",
    "double",
    "serial",
    "uuid",
    "json",
    "jsonb",
];
const CO_SQL: &[&str] = &["null", "true", "false"];

const KW_SHELL: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
    "function", "in", "select", "time", "coproc", "return", "exit", "export", "local", "readonly",
    "declare", "typeset", "unset", "shift", "source", "alias", "unalias", "set", "eval", "exec",
    "trap", "break", "continue",
];
const CO_SHELL: &[&str] = &["true", "false"];

const KW_DOCKER: &[&str] = &[
    "from",
    "run",
    "cmd",
    "label",
    "maintainer",
    "expose",
    "env",
    "add",
    "copy",
    "entrypoint",
    "volume",
    "user",
    "workdir",
    "arg",
    "onbuild",
    "stopsignal",
    "healthcheck",
    "shell",
    "as",
];
const KW_YAML: &[&str] = &["true", "false", "null", "yes", "no", "on", "off"];
const KW_CSS: &[&str] = &["important", "inherit", "initial", "unset", "auto", "none"];

fn spec(lang: Language) -> Spec {
    match lang {
        Language::Rust => Spec {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/", true)),
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: KW_RUST,
            types: TY_RUST,
            constants: CO_RUST,
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::TypeScript | Language::JavaScript => Spec {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/", false)),
            multiline_strings: &[("`", "`")],
            quotes: QUOTES_BOTH,
            keywords: KW_JS,
            types: TY_JS,
            constants: CO_JS,
            annotations_at: lang == Language::TypeScript,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Python => Spec {
            line_comments: &["#"],
            block_comment: None,
            multiline_strings: &[("\"\"\"", "\"\"\""), ("'''", "'''")],
            quotes: QUOTES_BOTH,
            keywords: KW_PY,
            types: TY_PY,
            constants: CO_PY,
            annotations_at: true,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Go => Spec {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/", false)),
            multiline_strings: &[("`", "`")],
            quotes: QUOTES_BOTH,
            keywords: KW_GO,
            types: TY_GO,
            constants: CO_GO,
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Java => Spec {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/", false)),
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: KW_JAVA,
            types: TY_JAVA,
            constants: CO_JAVA,
            annotations_at: true,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Kotlin => Spec {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/", true)),
            multiline_strings: &[("\"\"\"", "\"\"\"")],
            quotes: QUOTES_BOTH,
            keywords: KW_KOTLIN,
            types: TY_KOTLIN,
            constants: CO_KOTLIN,
            annotations_at: true,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::CSharp => Spec {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/", false)),
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: KW_CSHARP,
            types: TY_CSHARP,
            constants: CO_CSHARP,
            annotations_at: true,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::C => Spec {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/", false)),
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: KW_C,
            types: TY_C,
            constants: &["true", "false", "NULL"],
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Cpp => Spec {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/", false)),
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: KW_CPP,
            types: TY_CPP,
            constants: CO_CPP,
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Php => Spec {
            line_comments: &["//", "#"],
            block_comment: Some(("/*", "*/", false)),
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: KW_PHP,
            types: TY_PHP,
            constants: CO_PHP,
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Swift => Spec {
            line_comments: &["//"],
            block_comment: Some(("/*", "*/", true)),
            multiline_strings: &[("\"\"\"", "\"\"\"")],
            quotes: QUOTES_DOUBLE,
            keywords: KW_SWIFT,
            types: TY_SWIFT,
            constants: CO_SWIFT,
            annotations_at: true,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Sql => Spec {
            line_comments: &["--"],
            block_comment: Some(("/*", "*/", false)),
            multiline_strings: &[("'", "'")],
            quotes: QUOTES_BOTH,
            keywords: KW_SQL,
            types: TY_SQL,
            constants: CO_SQL,
            annotations_at: false,
            case_insensitive_keywords: true,
            backslash_escapes: false,
        },
        Language::Shell => Spec {
            line_comments: &["#"],
            block_comment: None,
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: KW_SHELL,
            types: K_NONE,
            constants: CO_SHELL,
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Html => Spec {
            line_comments: &[],
            block_comment: Some(("<!--", "-->", false)),
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: K_NONE,
            types: K_NONE,
            constants: K_NONE,
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: false,
        },
        Language::Css => Spec {
            line_comments: &[],
            block_comment: Some(("/*", "*/", false)),
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: KW_CSS,
            types: K_NONE,
            constants: K_NONE,
            annotations_at: true,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Json => Spec {
            line_comments: &[],
            block_comment: None,
            multiline_strings: &[],
            quotes: QUOTES_DOUBLE,
            keywords: K_NONE,
            types: K_NONE,
            constants: KW_YAML,
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Yaml | Language::Toml => Spec {
            line_comments: &["#"],
            block_comment: None,
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: K_NONE,
            types: K_NONE,
            constants: KW_YAML,
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: true,
        },
        Language::Markdown => Spec {
            line_comments: &[],
            block_comment: None,
            multiline_strings: &[],
            quotes: Q_NONE,
            keywords: K_NONE,
            types: K_NONE,
            constants: K_NONE,
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: false,
        },
        Language::Dockerfile => Spec {
            line_comments: &["#"],
            block_comment: None,
            multiline_strings: &[],
            quotes: QUOTES_BOTH,
            keywords: KW_DOCKER,
            types: K_NONE,
            constants: &["true", "false"],
            annotations_at: false,
            case_insensitive_keywords: true,
            backslash_escapes: true,
        },
        Language::PlainText => Spec {
            line_comments: &[],
            block_comment: None,
            multiline_strings: &[],
            quotes: Q_NONE,
            keywords: K_NONE,
            types: K_NONE,
            constants: K_NONE,
            annotations_at: false,
            case_insensitive_keywords: false,
            backslash_escapes: false,
        },
    }
}

fn push_token(tokens: &mut Vec<Token>, kind: TokenKind, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = tokens.last_mut()
        && last.kind == kind
        && kind == TokenKind::Plain
    {
        last.text.push_str(text);
        return;
    }
    tokens.push(Token::new(kind, text));
}

fn push_comment_piece(tokens: &mut Vec<Token>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = tokens.last_mut()
        && last.kind == TokenKind::Comment
    {
        last.text.push_str(text);
        return;
    }
    tokens.push(Token::new(TokenKind::Comment, text));
}

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_ident_continue(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn next_non_space(line: &str, mut i: usize) -> Option<char> {
    while i < line.len() {
        let c = line[i..].chars().next()?;
        if !c.is_whitespace() {
            return Some(c);
        }
        i += c.len_utf8();
    }
    None
}

fn scan_string_end(line: &str, start: usize, quote: char, escapes: bool) -> usize {
    let mut i = start + quote.len_utf8();
    while i < line.len() {
        let c = line[i..].chars().next().unwrap();
        if escapes && c == '\\' {
            i += c.len_utf8();
            if i < line.len() {
                let n = line[i..].chars().next().unwrap();
                i += n.len_utf8();
            }
            continue;
        }
        i += c.len_utf8();
        if c == quote {
            break;
        }
    }
    i
}

fn scan_number_end(line: &str, start: usize) -> usize {
    let bytes = line.as_bytes();
    let mut i = start;
    if bytes.get(i) == Some(&b'0')
        && matches!(
            bytes.get(i + 1),
            Some(b'x' | b'X' | b'b' | b'B' | b'o' | b'O')
        )
    {
        i += 2;
        while i < line.len() {
            let c = line[i..].chars().next().unwrap();
            if c.is_ascii_alphanumeric() || c == '_' {
                i += c.len_utf8();
            } else {
                break;
            }
        }
        return i;
    }
    while i < line.len() {
        let c = line[i..].chars().next().unwrap();
        if c.is_ascii_digit() || c == '_' {
            i += c.len_utf8();
        } else {
            break;
        }
    }
    if i < line.len() && line.as_bytes()[i] == b'.' {
        let next = line.as_bytes().get(i + 1).copied();
        if next.is_some_and(|b| b.is_ascii_digit()) {
            i += 1;
            while i < line.len() {
                let c = line[i..].chars().next().unwrap();
                if c.is_ascii_digit() || c == '_' {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
        }
    }
    if i < line.len() {
        let c = line[i..].chars().next().unwrap();
        if c == 'e' || c == 'E' {
            let mut j = i + 1;
            if let Some(sign) = line.as_bytes().get(j).copied()
                && (sign == b'+' || sign == b'-')
            {
                j += 1;
            }
            if line.as_bytes().get(j).is_some_and(u8::is_ascii_digit) {
                i = j;
                while i < line.len() {
                    let c = line[i..].chars().next().unwrap();
                    if c.is_ascii_digit() || c == '_' {
                        i += c.len_utf8();
                    } else {
                        break;
                    }
                }
            }
        }
    }
    while i < line.len() {
        let c = line[i..].chars().next().unwrap();
        if c.is_ascii_alphanumeric() || c == '_' {
            i += c.len_utf8();
        } else {
            break;
        }
    }
    i
}

fn consume_block_comment(
    line: &str,
    mut start: usize,
    state: &mut LexState,
    tokens: &mut Vec<Token>,
) -> usize {
    let Some(close) = state.block_close else {
        return start;
    };
    let open = state.block_open;
    loop {
        let rest = &line[start..];
        let close_pos = rest.find(close);
        if let Some(open_marker) = open
            && state.block_depth > 0
            && let Some(open_pos) = rest.find(open_marker)
            && close_pos.is_none_or(|c| open_pos < c)
        {
            let end = start + open_pos + open_marker.len();
            push_comment_piece(tokens, &line[start..end]);
            state.block_depth += 1;
            start = end;
            continue;
        }
        match close_pos {
            Some(pos) => {
                let end = start + pos + close.len();
                push_comment_piece(tokens, &line[start..end]);
                state.block_depth = state.block_depth.saturating_sub(1);
                if state.block_depth == 0 {
                    state.block_close = None;
                    state.block_open = None;
                }
                return end;
            }
            None => {
                push_comment_piece(tokens, rest);
                return line.len();
            }
        }
    }
}

fn mid_block_close(line: &str, spec: &Spec) -> Option<usize> {
    let (_, close, _) = spec.block_comment?;
    let close_pos = line.find(close)?;
    let open_pos = spec
        .block_comment
        .and_then(|(open, _, _)| line.find(open))
        .filter(|pos| *pos < close_pos);
    if open_pos.is_some() {
        return None;
    }
    let prefix = &line[..close_pos];
    if prefix.contains(['"', '\'', '`']) || prefix.contains("//") {
        return None;
    }
    Some(close_pos + close.len())
}

fn mid_string_close(line: &str, spec: &Spec) -> Option<usize> {
    for (_, close) in spec.multiline_strings {
        let Some(pos) = line.find(close) else {
            continue;
        };
        let rest = &line[pos + close.len()..];
        if rest.contains(close) {
            continue;
        }
        let prefix = &line[..pos];
        let trimmed = prefix.trim();
        if trimmed.is_empty() {
            continue;
        }
        if prefix.contains(['=', '(', '[', '{', ':', ',']) {
            continue;
        }
        if !trimmed.chars().all(|c| is_ident_continue(c) || c == ' ') {
            continue;
        }
        return Some(pos + close.len());
    }
    None
}

fn keyword_matches(spec: &Spec, word: &str) -> bool {
    if spec.case_insensitive_keywords {
        let lower = word.to_ascii_lowercase();
        spec.keywords.iter().any(|k| *k == lower)
    } else {
        spec.keywords.contains(&word)
    }
}

fn type_matches(spec: &Spec, word: &str) -> bool {
    if spec.case_insensitive_keywords {
        let lower = word.to_ascii_lowercase();
        spec.types.iter().any(|k| *k == lower)
    } else {
        spec.types.contains(&word)
    }
}

fn constant_matches(spec: &Spec, word: &str) -> bool {
    if spec.case_insensitive_keywords {
        let lower = word.to_ascii_lowercase();
        spec.constants.iter().any(|k| *k == lower)
    } else {
        spec.constants.contains(&word)
    }
}

fn is_all_caps(word: &str) -> bool {
    let mut has_letter = false;
    for c in word.chars() {
        if c.is_alphabetic() {
            has_letter = true;
            if !c.is_uppercase() {
                return false;
            }
        } else if !(c.is_ascii_digit() || c == '_') {
            return false;
        }
    }
    has_letter && word.chars().filter(|c| c.is_alphabetic()).count() >= 2
}

fn looks_like_type(word: &str) -> bool {
    word.chars().next().is_some_and(|c| c.is_uppercase()) && !is_all_caps(word)
}

fn tokenize_markdown_line(line: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') {
        let spaces = line.len() - trimmed.len();
        if spaces > 0 {
            push_token(&mut tokens, TokenKind::Plain, &line[..spaces]);
        }
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        push_token(&mut tokens, TokenKind::Keyword, &trimmed[..hashes]);
        let rest = &trimmed[hashes..];
        push_token(&mut tokens, TokenKind::Plain, rest);
        return tokens;
    }
    if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ") {
        let spaces = line.len() - trimmed.len();
        if spaces > 0 {
            push_token(&mut tokens, TokenKind::Plain, &line[..spaces]);
        }
        push_token(&mut tokens, TokenKind::Operator, &trimmed[..1]);
        push_token(&mut tokens, TokenKind::Plain, &trimmed[1..]);
        return tokens;
    }
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
        {
            let end = i + 1 + end + 1;
            push_token(&mut tokens, TokenKind::String, &line[i..end]);
            i = end;
            continue;
        }
        let c = rest.chars().next().unwrap();
        push_token(&mut tokens, TokenKind::Plain, &line[i..i + c.len_utf8()]);
        i += c.len_utf8();
    }
    tokens
}

fn tokenize_html_line(line: &str, state: &mut LexState) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut i = 0;
    if let Some(close) = state.block_close {
        if let Some(pos) = line.find(close) {
            let end = pos + close.len();
            push_comment_piece(&mut tokens, &line[..end]);
            state.block_close = None;
            i = end;
        } else {
            push_comment_piece(&mut tokens, line);
            return tokens;
        }
    }
    if i == 0
        && state.block_close.is_none()
        && let Some(pos) = line.find("-->")
    {
        let open_before = line[..pos].find("<!--").is_some();
        let prefix = &line[..pos];
        if !open_before && !prefix.contains(['"', '\'']) {
            let end = pos + 3;
            push_comment_piece(&mut tokens, &line[..end]);
            i = end;
        }
    }
    while i < line.len() {
        let rest = &line[i..];
        if rest.starts_with("<!--") {
            if let Some(pos) = rest.find("-->") {
                let end = i + pos + 3;
                push_comment_piece(&mut tokens, &line[i..end]);
                i = end;
            } else {
                push_comment_piece(&mut tokens, rest);
                state.block_close = Some("-->");
                return tokens;
            }
            continue;
        }
        if rest.starts_with('<') {
            push_token(&mut tokens, TokenKind::Operator, "<");
            i += 1;
            if line[i..].starts_with('/') || line[i..].starts_with('!') {
                let c = line[i..].chars().next().unwrap();
                push_token(&mut tokens, TokenKind::Operator, &line[i..i + c.len_utf8()]);
                i += c.len_utf8();
            }
            let name_start = i;
            while i < line.len() {
                let c = line[i..].chars().next().unwrap();
                if c.is_alphanumeric() || c == '-' || c == '_' || c == ':' {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            if i > name_start {
                push_token(&mut tokens, TokenKind::Keyword, &line[name_start..i]);
            }
            while i < line.len() {
                let c = line[i..].chars().next().unwrap();
                if c == '>' {
                    push_token(&mut tokens, TokenKind::Operator, ">");
                    i += 1;
                    break;
                }
                if c.is_whitespace() {
                    let start = i;
                    while i < line.len() {
                        let c = line[i..].chars().next().unwrap();
                        if c.is_whitespace() {
                            i += c.len_utf8();
                        } else {
                            break;
                        }
                    }
                    push_token(&mut tokens, TokenKind::Plain, &line[start..i]);
                    continue;
                }
                if c == '/' || c == '=' {
                    push_token(&mut tokens, TokenKind::Operator, &line[i..i + c.len_utf8()]);
                    i += c.len_utf8();
                    continue;
                }
                if c == '"' || c == '\'' {
                    let end = scan_string_end(line, i, c, false);
                    push_token(&mut tokens, TokenKind::String, &line[i..end]);
                    i = end;
                    continue;
                }
                if is_ident_start(c) || c == '-' || c == ':' || c == '@' {
                    let start = i;
                    i += c.len_utf8();
                    while i < line.len() {
                        let c = line[i..].chars().next().unwrap();
                        if c.is_alphanumeric() || c == '-' || c == '_' || c == ':' {
                            i += c.len_utf8();
                        } else {
                            break;
                        }
                    }
                    push_token(&mut tokens, TokenKind::Property, &line[start..i]);
                    continue;
                }
                let start = i;
                i += c.len_utf8();
                while i < line.len() {
                    let next = line[i..].chars().next().unwrap();
                    if next.is_whitespace() || next == '>' || next == '<' {
                        break;
                    }
                    i += next.len_utf8();
                }
                push_token(&mut tokens, TokenKind::Plain, &line[start..i]);
            }
            continue;
        }
        let start = i;
        while i < line.len() {
            let rest = &line[i..];
            if rest.starts_with('<') || rest.starts_with("<!--") {
                break;
            }
            let c = rest.chars().next().unwrap();
            i += c.len_utf8();
        }
        push_token(&mut tokens, TokenKind::Plain, &line[start..i]);
    }
    tokens
}

/// Tokeniza una línea conservando/actualizando el estado multilínea.
pub fn tokenize_line(lang: Language, line: &str, state: &mut LexState) -> Vec<Token> {
    if lang == Language::Html {
        return tokenize_html_line(line, state);
    }
    if lang == Language::Markdown {
        return tokenize_markdown_line(line);
    }
    if lang == Language::PlainText {
        return if line.is_empty() {
            Vec::new()
        } else {
            vec![Token::new(TokenKind::Plain, line)]
        };
    }
    let spec = spec(lang);
    let mut tokens = Vec::new();
    let mut i = 0;

    if state.block_close.is_some() {
        i = consume_block_comment(line, 0, state, &mut tokens);
        if state.block_close.is_some() {
            return tokens;
        }
    }
    if let Some(close) = state.string_close {
        if let Some(pos) = line[i..].find(close) {
            let end = i + pos + close.len();
            push_token(&mut tokens, TokenKind::String, &line[i..end]);
            state.string_close = None;
            i = end;
        } else {
            push_token(&mut tokens, TokenKind::String, &line[i..]);
            return tokens;
        }
    }
    if i == 0 && state.block_close.is_none() && state.string_close.is_none() {
        if let Some(end) = mid_block_close(line, &spec) {
            push_comment_piece(&mut tokens, &line[..end]);
            i = end;
        } else if let Some(end) = mid_string_close(line, &spec) {
            push_token(&mut tokens, TokenKind::String, &line[..end]);
            i = end;
        }
    }

    let mut prev_kind = TokenKind::Plain;
    let mut prev_text = String::new();
    let mut pending_annotation = false;
    let mut expect_fn_name = false;
    let mut await_params = false;
    let mut paren_depth: usize = 0;
    let mut param_depth: Option<usize> = None;

    while i < line.len() {
        let rest = &line[i..];
        let ch = rest.chars().next().unwrap();

        if ch.is_whitespace() {
            let start = i;
            while i < line.len() {
                let c = line[i..].chars().next().unwrap();
                if c.is_whitespace() {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            push_token(&mut tokens, TokenKind::Plain, &line[start..i]);
            continue;
        }

        if let Some(marker) = spec.line_comments.iter().find(|m| rest.starts_with(**m)) {
            let _ = marker;
            push_token(&mut tokens, TokenKind::Comment, rest);
            break;
        }

        if let Some((open, close, nested)) = spec.block_comment
            && rest.starts_with(open)
        {
            push_comment_piece(&mut tokens, open);
            state.block_close = Some(close);
            state.block_open = if nested { Some(open) } else { None };
            state.block_depth = 1;
            let after_open = i + open.len();
            i = consume_block_comment(line, after_open, state, &mut tokens);
            prev_kind = TokenKind::Comment;
            prev_text.clear();
            if state.block_close.is_some() {
                break;
            }
            continue;
        }

        if let Some((open, close)) = spec
            .multiline_strings
            .iter()
            .find(|(o, _)| rest.starts_with(o))
        {
            let after = i + open.len();
            let end = line[after..]
                .find(close)
                .map(|pos| after + pos + close.len());
            let token_end = end.unwrap_or(line.len());
            let text = &line[i..token_end];
            push_token(&mut tokens, TokenKind::String, text);
            prev_kind = TokenKind::String;
            prev_text = text.to_string();
            i = token_end;
            if end.is_none() {
                state.string_close = Some(close);
                break;
            }
            continue;
        }

        if lang == Language::Rust && ch == '\'' {
            let close = line[i + 1..].find('\'').map(|p| i + 1 + p);
            let is_char = close.is_some_and(|end| {
                line[i + 1..end].chars().count() <= 3
                    && !line[i + 1..end].contains(char::is_whitespace)
            });
            if is_char {
                let end = close.map(|p| p + 1).unwrap_or(line.len());
                push_token(&mut tokens, TokenKind::String, &line[i..end]);
                i = end;
                prev_kind = TokenKind::String;
                continue;
            }
        }

        if spec.quotes.contains(&ch) {
            let end = scan_string_end(line, i, ch, spec.backslash_escapes);
            let text = &line[i..end];
            let mut kind = TokenKind::String;
            if matches!(lang, Language::Json | Language::Yaml | Language::Toml)
                && next_non_space(line, end).is_some_and(|c| c == ':' || c == '=')
            {
                kind = TokenKind::Property;
            }
            push_token(&mut tokens, kind, text);
            prev_kind = kind;
            prev_text = text.to_string();
            i = end;
            continue;
        }

        if ch.is_ascii_digit()
            || (ch == '.'
                && rest
                    .get(1..2)
                    .is_some_and(|d| d.chars().all(|c| c.is_ascii_digit())))
        {
            let end = scan_number_end(line, i);
            if end > i {
                let text = &line[i..end];
                push_token(&mut tokens, TokenKind::Number, text);
                prev_kind = TokenKind::Number;
                prev_text = text.to_string();
                i = end;
                continue;
            }
        }
        if lang == Language::Css
            && ch == '#'
            && rest.chars().nth(1).is_some_and(|c| c.is_ascii_hexdigit())
        {
            let mut end = i + 1;
            while end < line.len() {
                let c = line[end..].chars().next().unwrap();
                if c.is_ascii_hexdigit() {
                    end += c.len_utf8();
                } else {
                    break;
                }
            }
            push_token(&mut tokens, TokenKind::Number, &line[i..end]);
            prev_kind = TokenKind::Number;
            i = end;
            continue;
        }

        if (lang == Language::Rust || lang == Language::TypeScript)
            && ch == '#'
            && (rest.starts_with("#[") || rest.starts_with("#!["))
        {
            let marker_len = if rest.starts_with("#![") { 3 } else { 2 };
            push_token(&mut tokens, TokenKind::Operator, &line[i..i + marker_len]);
            i += marker_len;
            pending_annotation = true;
            prev_kind = TokenKind::Operator;
            prev_text = line[i - marker_len..i].to_string();
            continue;
        }

        if ch == '@' && spec.annotations_at {
            push_token(&mut tokens, TokenKind::Operator, "@");
            i += ch.len_utf8();
            pending_annotation = true;
            prev_kind = TokenKind::Operator;
            prev_text = "@".to_string();
            continue;
        }

        let dollar_var = matches!(lang, Language::Shell | Language::Php) && ch == '$';
        if is_ident_start(ch) || dollar_var {
            let start = i;
            i += ch.len_utf8();
            while i < line.len() {
                let c = line[i..].chars().next().unwrap();
                if is_ident_continue(c) || (lang == Language::Css && c == '-') {
                    i += c.len_utf8();
                } else {
                    break;
                }
            }
            if dollar_var && i == start + 1 {
                push_token(&mut tokens, TokenKind::Operator, "$");
                prev_kind = TokenKind::Operator;
                prev_text = "$".to_string();
                continue;
            }
            let word = &line[start..i];
            let next_char = line[i..].chars().next();
            let mut kind = TokenKind::Variable;
            if keyword_matches(&spec, word) {
                kind = TokenKind::Keyword;
                if matches!(word, "fn" | "def" | "func" | "function" | "fun") {
                    expect_fn_name = true;
                }
            } else if constant_matches(&spec, word) || is_all_caps(word) {
                kind = TokenKind::Constant;
            } else if type_matches(&spec, word) || looks_like_type(word) {
                kind = TokenKind::Type;
            } else if pending_annotation {
                kind = TokenKind::Annotation;
            } else if lang == Language::Rust && next_char == Some('!') {
                let end = i + 1;
                push_token(&mut tokens, TokenKind::Macro, &line[start..end]);
                prev_kind = TokenKind::Macro;
                prev_text = line[start..end].to_string();
                i = end;
                expect_fn_name = false;
                pending_annotation = false;
                continue;
            } else if expect_fn_name {
                kind = TokenKind::Function;
                expect_fn_name = false;
                await_params = true;
            } else if next_char == Some('(') {
                kind = if prev_text == "." || prev_text == "->" || prev_text == "::" {
                    TokenKind::Method
                } else {
                    TokenKind::Function
                };
            } else if prev_text == "." || prev_text == "->" || prev_text == "::" {
                kind = TokenKind::Property;
            } else if param_depth.is_some_and(|d| paren_depth == d) {
                kind = TokenKind::Parameter;
            } else if let Some(next) = next_non_space(line, i)
                && ((matches!(lang, Language::Json | Language::Yaml | Language::Toml)
                    && (next == ':' || next == '='))
                    || (lang == Language::Css && next == ':'))
            {
                kind = TokenKind::Property;
            }
            pending_annotation = false;
            push_token(&mut tokens, kind, word);
            prev_kind = kind;
            prev_text = word.to_string();
            continue;
        }
        pending_annotation = false;
        let _ = prev_kind;

        if ch == '(' || ch == '[' || ch == '{' {
            if ch == '(' {
                paren_depth += 1;
                if await_params {
                    param_depth = Some(paren_depth);
                    await_params = false;
                }
            }
            push_token(
                &mut tokens,
                TokenKind::Plain,
                rest.split_at(ch.len_utf8()).0,
            );
            i += ch.len_utf8();
            continue;
        }
        if ch == ')' || ch == ']' || ch == '}' {
            if ch == ')' {
                paren_depth = paren_depth.saturating_sub(1);
                if param_depth.is_some_and(|d| paren_depth < d) {
                    param_depth = None;
                }
            }
            push_token(&mut tokens, TokenKind::Plain, &rest[..ch.len_utf8()]);
            i += ch.len_utf8();
            continue;
        }

        const OPERATORS: &[&str] = &[
            "...", "::", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "?.", "+=", "-=",
            "*=", "/=", "%=", "&=", "|=", "^=", "++", "--", "<<", ">>", "**",
        ];
        if let Some(op) = OPERATORS.iter().find(|op| rest.starts_with(**op)) {
            push_token(&mut tokens, TokenKind::Operator, op);
            i += op.len();
            prev_kind = TokenKind::Operator;
            prev_text = (*op).to_string();
            continue;
        }
        if ".+-*/%=!<>&|^~?".contains(ch) {
            push_token(&mut tokens, TokenKind::Operator, &rest[..ch.len_utf8()]);
            i += ch.len_utf8();
            prev_kind = TokenKind::Operator;
            prev_text = ch.to_string();
            continue;
        }
        push_token(&mut tokens, TokenKind::Plain, &rest[..ch.len_utf8()]);
        i += ch.len_utf8();
    }
    tokens
}

/// Tokeniza un texto completo línea a línea (sin los `\n`).
pub fn tokenize_text(lang: Language, text: &str) -> Vec<Vec<Token>> {
    let mut state = LexState::default();
    text.split('\n')
        .map(|line| tokenize_line(lang, line, &mut state))
        .collect()
}

/// Tokeniza las líneas de contenido de un diff (las de metadatos/hunk quedan vacías).
pub fn highlight_diff(lang: Language, lines: &[DiffLine]) -> Vec<Vec<Token>> {
    let mut state = LexState::default();
    lines
        .iter()
        .map(|line| match line.kind {
            DiffKind::Meta | DiffKind::Hunk => Vec::new(),
            _ => tokenize_line(lang, &line.text, &mut state),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parse_unified_diff;

    fn has(tokens: &[Token], kind: TokenKind, text: &str) -> bool {
        tokens.iter().any(|t| t.kind == kind && t.text == text)
    }

    fn first_non_plain(tokens: &[Token]) -> Option<(TokenKind, &str)> {
        tokens
            .iter()
            .find(|t| !t.text.trim().is_empty())
            .map(|t| (t.kind, t.text.as_str()))
    }

    #[test]
    fn f_33_9_detecta_lenguajes_por_extension_y_nombre() {
        let cases = [
            ("src/main.rs", Language::Rust),
            ("src/app.ts", Language::TypeScript),
            ("src/app.js", Language::JavaScript),
            ("scripts/run.py", Language::Python),
            ("cmd/main.go", Language::Go),
            ("src/Main.java", Language::Java),
            ("src/Main.kt", Language::Kotlin),
            ("src/Program.cs", Language::CSharp),
            ("src/main.c", Language::C),
            ("src/main.cpp", Language::Cpp),
            ("public/index.php", Language::Php),
            ("Sources/App.swift", Language::Swift),
            ("migrations/001.sql", Language::Sql),
            ("scripts/deploy.sh", Language::Shell),
            ("web/index.html", Language::Html),
            ("web/styles.CSS", Language::Css),
            ("package.json", Language::Json),
            ("config.yml", Language::Yaml),
            ("Cargo.toml", Language::Toml),
            ("README.md", Language::Markdown),
            ("Dockerfile", Language::Dockerfile),
            ("dockerfile", Language::Dockerfile),
            ("docs/notas.txt", Language::PlainText),
            ("sin_extension", Language::PlainText),
        ];
        for (path, expected) in cases {
            assert_eq!(detect_language(path), expected, "{path}");
        }
    }

    #[test]
    fn f_33_9_detecta_alias_de_bloque_markdown() {
        let cases = [
            ("rust", Language::Rust),
            ("rs", Language::Rust),
            ("ts", Language::TypeScript),
            ("typescript", Language::TypeScript),
            ("js", Language::JavaScript),
            ("javascript", Language::JavaScript),
            ("jsx", Language::JavaScript),
            ("tsx", Language::TypeScript),
            ("py", Language::Python),
            ("python", Language::Python),
            ("go", Language::Go),
            ("java", Language::Java),
            ("kt", Language::Kotlin),
            ("kotlin", Language::Kotlin),
            ("cs", Language::CSharp),
            ("csharp", Language::CSharp),
            ("c", Language::C),
            ("cpp", Language::Cpp),
            ("c++", Language::Cpp),
            ("php", Language::Php),
            ("swift", Language::Swift),
            ("sql", Language::Sql),
            ("sh", Language::Shell),
            ("bash", Language::Shell),
            ("shell", Language::Shell),
            ("html", Language::Html),
            ("css", Language::Css),
            ("json", Language::Json),
            ("yaml", Language::Yaml),
            ("yml", Language::Yaml),
            ("toml", Language::Toml),
            ("md", Language::Markdown),
            ("markdown", Language::Markdown),
            ("dockerfile", Language::Dockerfile),
            ("docker", Language::Dockerfile),
            ("desconocido", Language::PlainText),
            ("", Language::PlainText),
        ];
        for (name, expected) in cases {
            assert_eq!(Language::from_fence(name), expected, "{name}");
        }
    }

    #[test]
    fn f_33_9_diff_language_lee_cabeceras() {
        let d = "diff --git a/crates/arka-ui/src/lib.rs b/crates/arka-ui/src/lib.rs\n--- a/x\n+++ b/x\n";
        assert_eq!(diff_language(d), Language::Rust);
        let d = "--- a/foo\n+++ b/scripts/build.py\n@@ -1 +1 @@\n+x = 1\n";
        assert_eq!(diff_language(d), Language::Python);
        let d = "@@ -1 +1 @@\n-x\n+y\n";
        assert_eq!(diff_language(d), Language::PlainText);
    }

    #[test]
    fn f_33_9_tokens_rust_distingue_clases() {
        let lines = tokenize_text(
            Language::Rust,
            "pub fn add(a: i32, b: i32) -> i32 {\n    let mut total = MAX_SIZE + 1; // suma\n    println!(\"total={}\", total);\n    value.push(total);\n}",
        );
        let sig = &lines[0];
        assert!(has(sig, TokenKind::Keyword, "pub"));
        assert!(has(sig, TokenKind::Keyword, "fn"));
        assert!(has(sig, TokenKind::Function, "add"));
        assert!(has(sig, TokenKind::Parameter, "a"));
        assert!(has(sig, TokenKind::Parameter, "b"));
        assert!(has(sig, TokenKind::Type, "i32"));
        assert!(has(sig, TokenKind::Operator, "->"));

        let body = &lines[1];
        assert!(has(body, TokenKind::Keyword, "let"));
        assert!(has(body, TokenKind::Keyword, "mut"));
        assert!(has(body, TokenKind::Variable, "total"));
        assert!(has(body, TokenKind::Constant, "MAX_SIZE"));
        assert!(has(body, TokenKind::Number, "1"));
        assert!(has(body, TokenKind::Operator, "="));
        assert!(has(body, TokenKind::Comment, "// suma"));

        let call = &lines[2];
        assert!(has(call, TokenKind::Macro, "println!"));
        assert!(has(call, TokenKind::String, "\"total={}\""));
        assert!(has(call, TokenKind::Variable, "total"));

        let method = &lines[3];
        assert!(has(method, TokenKind::Variable, "value"));
        assert!(has(method, TokenKind::Method, "push"));
    }

    #[test]
    fn f_33_9_tokens_python_decorador_y_triple_string_multilinea() {
        let mut state = LexState::default();
        let dec = tokenize_line(Language::Python, "@staticmethod", &mut state);
        assert!(has(&dec, TokenKind::Annotation, "staticmethod"));

        let def = tokenize_line(Language::Python, "def greet(name: str) -> str:", &mut state);
        assert!(has(&def, TokenKind::Keyword, "def"));
        assert!(has(&def, TokenKind::Function, "greet"));
        assert!(has(&def, TokenKind::Parameter, "name"));
        assert!(has(&def, TokenKind::Type, "str"));

        let open = tokenize_line(Language::Python, "\"\"\"hola", &mut state);
        assert!(has(&open, TokenKind::String, "\"\"\"hola"));
        let middle = tokenize_line(Language::Python, "mundo", &mut state);
        assert!(has(&middle, TokenKind::String, "mundo"));
        let close = tokenize_line(Language::Python, "fin\"\"\" + 2", &mut state);
        assert_eq!(
            first_non_plain(&close),
            Some((TokenKind::String, "fin\"\"\""))
        );
        assert!(has(&close, TokenKind::Operator, "+"));
        assert!(has(&close, TokenKind::Number, "2"));
    }

    #[test]
    fn f_33_9_comentario_bloque_multilinea_y_hunk_a_mitad() {
        let mut state = LexState::default();
        let open = tokenize_line(Language::C, "int x = 1; /* inicio", &mut state);
        assert!(has(&open, TokenKind::Type, "int"));
        assert!(has(&open, TokenKind::Variable, "x"));
        assert!(has(&open, TokenKind::Number, "1"));
        assert!(has(&open, TokenKind::Comment, "/* inicio"));

        let middle = tokenize_line(Language::C, "sigue comentario", &mut state);
        assert_eq!(
            first_non_plain(&middle),
            Some((TokenKind::Comment, "sigue comentario"))
        );

        let close = tokenize_line(Language::C, "fin */ int y = 2;", &mut state);
        assert_eq!(
            first_non_plain(&close),
            Some((TokenKind::Comment, "fin */"))
        );
        assert!(has(&close, TokenKind::Type, "int"));
        assert!(has(&close, TokenKind::Variable, "y"));
        assert!(has(&close, TokenKind::Number, "2"));

        // Un hunk que arranca a mitad de bloque: heurística de mejor esfuerzo.
        let mut fresh = LexState::default();
        let mid = tokenize_line(Language::C, "resto */ int z = 3;", &mut fresh);
        assert_eq!(
            first_non_plain(&mid),
            Some((TokenKind::Comment, "resto */"))
        );
        assert!(has(&mid, TokenKind::Type, "int"));
        assert!(has(&mid, TokenKind::Variable, "z"));
        assert!(has(&mid, TokenKind::Number, "3"));
    }

    #[test]
    fn f_33_9_tokens_js_metodo_propiedad_y_plantilla_multilinea() {
        let mut state = LexState::default();
        let line = tokenize_line(
            Language::JavaScript,
            "const API_URL = \"https://x\"; obj.fetchData(42).status",
            &mut state,
        );
        assert!(has(&line, TokenKind::Keyword, "const"));
        assert!(has(&line, TokenKind::Constant, "API_URL"));
        assert!(has(&line, TokenKind::String, "\"https://x\""));
        assert!(has(&line, TokenKind::Variable, "obj"));
        assert!(has(&line, TokenKind::Method, "fetchData"));
        assert!(has(&line, TokenKind::Number, "42"));
        assert!(has(&line, TokenKind::Property, "status"));

        let open = tokenize_line(Language::JavaScript, "const msg = `hola", &mut state);
        assert!(has(&open, TokenKind::Variable, "msg"));
        assert!(has(&open, TokenKind::String, "`hola"));
        let middle = tokenize_line(Language::JavaScript, "mundo", &mut state);
        assert_eq!(first_non_plain(&middle), Some((TokenKind::String, "mundo")));
        let close = tokenize_line(Language::JavaScript, "fin` + 1", &mut state);
        assert_eq!(first_non_plain(&close), Some((TokenKind::String, "fin`")));
        assert!(has(&close, TokenKind::Operator, "+"));
        assert!(has(&close, TokenKind::Number, "1"));
    }

    #[test]
    fn f_33_9_tokens_html_css_json_yaml_toml_y_dockerfile() {
        let mut state = LexState::default();
        let open = tokenize_line(Language::Html, "<!-- nota", &mut state);
        assert_eq!(
            first_non_plain(&open),
            Some((TokenKind::Comment, "<!-- nota"))
        );
        let close = tokenize_line(Language::Html, "fin --><div class=\"x\">", &mut state);
        assert_eq!(
            first_non_plain(&close),
            Some((TokenKind::Comment, "fin -->"))
        );
        assert!(has(&close, TokenKind::Keyword, "div"));
        assert!(has(&close, TokenKind::Property, "class"));
        assert!(has(&close, TokenKind::String, "\"x\""));

        let mut css_state = LexState::default();
        let css = tokenize_line(Language::Css, "color: #fff; /* c", &mut css_state);
        assert!(has(&css, TokenKind::Property, "color"));
        assert!(has(&css, TokenKind::Number, "#fff"));
        assert!(has(&css, TokenKind::Comment, "/* c"));
        let css_close = tokenize_line(Language::Css, "fin */ background: red;", &mut css_state);
        assert_eq!(
            first_non_plain(&css_close),
            Some((TokenKind::Comment, "fin */"))
        );
        assert!(has(&css_close, TokenKind::Property, "background"));

        let mut json_state = LexState::default();
        let json = tokenize_line(
            Language::Json,
            "{\"clave\": 42, \"ok\": true}",
            &mut json_state,
        );
        assert!(has(&json, TokenKind::Property, "\"clave\""));
        assert!(has(&json, TokenKind::Property, "\"ok\""));
        assert!(has(&json, TokenKind::Number, "42"));
        assert!(has(&json, TokenKind::Constant, "true"));

        let mut yaml_state = LexState::default();
        let yaml = tokenize_line(Language::Yaml, "name: \"arka\"", &mut yaml_state);
        assert!(has(&yaml, TokenKind::Property, "name"));
        assert!(has(&yaml, TokenKind::String, "\"arka\""));

        let mut toml_state = LexState::default();
        let toml = tokenize_line(Language::Toml, "name = \"arka\"", &mut toml_state);
        assert!(has(&toml, TokenKind::Property, "name"));
        assert!(has(&toml, TokenKind::String, "\"arka\""));

        let mut docker_state = LexState::default();
        let docker = tokenize_line(
            Language::Dockerfile,
            "FROM rust:1 AS build",
            &mut docker_state,
        );
        assert!(has(&docker, TokenKind::Keyword, "FROM"));
        assert!(has(&docker, TokenKind::Keyword, "AS"));
        assert!(has(&docker, TokenKind::Number, "1"));
    }

    #[test]
    fn f_33_9_limite_y_resolucion_de_tema() {
        assert!(highlight_allowed(MAX_HIGHLIGHT_LINES));
        assert!(!highlight_allowed(MAX_HIGHLIGHT_LINES + 1));
        assert_eq!(
            resolved_code_theme(SyntaxTheme::Follow, true),
            "github-dark"
        );
        assert_eq!(
            resolved_code_theme(SyntaxTheme::Follow, false),
            "github-light"
        );
        assert_eq!(
            resolved_code_theme(SyntaxTheme::GithubLight, true),
            "github-light"
        );
        assert_eq!(
            resolved_code_theme(SyntaxTheme::GithubDark, false),
            "github-dark"
        );
        assert_eq!(resolved_code_theme(SyntaxTheme::Monokai, true), "monokai");
        assert_eq!(resolved_code_theme(SyntaxTheme::OneDark, false), "one-dark");
    }

    #[test]
    fn f_33_9_highlight_diff_respeta_estado_entre_hunks_y_salta_meta() {
        let d = "diff --git a/x.c b/x.c\n--- a/x.c\n+++ b/x.c\n@@ -10,2 +10,2 @@\n-inicio /* comentario\n+sigue\n@@ -20,2 +20,2 @@\n-fin */ int x = 1;\n+int y = 2;\n";
        let lines = parse_unified_diff(d);
        let highlighted = highlight_diff(diff_language(d), &lines);
        assert_eq!(highlighted.len(), lines.len());
        assert!(highlighted[0].is_empty());
        assert!(highlighted[3].is_empty());
        assert!(has(&highlighted[4], TokenKind::Comment, "/* comentario"));
        assert_eq!(
            first_non_plain(&highlighted[5]),
            Some((TokenKind::Comment, "sigue"))
        );
        assert_eq!(
            first_non_plain(&highlighted[7]),
            Some((TokenKind::Comment, "fin */"))
        );
        assert_eq!(
            first_non_plain(&highlighted[8]),
            Some((TokenKind::Type, "int"))
        );
        assert_eq!(lines[8].kind, DiffKind::Add);
    }

    #[test]
    fn f_33_9_el_codigo_queda_como_texto_y_no_como_html() {
        let mut state = LexState::default();
        let tokens = tokenize_line(
            Language::JavaScript,
            "const x = \"<script>alert(1)</script>\";",
            &mut state,
        );
        assert!(
            tokens
                .iter()
                .any(|t| t.kind == TokenKind::String && t.text == "\"<script>alert(1)</script>\"")
        );
        let html = tokenize_line(Language::Html, "<img src=x onerror=alert(1)>", &mut state);
        assert!(html.iter().any(|t| t.text == "<"));
        assert!(html.iter().any(|t| t.text == "img"));
    }
}
