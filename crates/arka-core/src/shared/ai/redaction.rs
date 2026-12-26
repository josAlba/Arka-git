//! F-21.30: deny-list y redacción de secretos/PII en los dos límites (indexar y servir).
//!
//! Mejor un falso positivo que una fuga. Este módulo es puro y determinista.

use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

fn re(pattern: &str) -> Regex {
    RegexBuilder::new(pattern)
        .case_insensitive(true)
        .build()
        .expect("regex de redacción válida")
}

static AWS_KEY: LazyLock<Regex> = LazyLock::new(|| re(r"\b(AKIA|ASIA)[0-9A-Z]{16}\b"));
static GITHUB_TOKEN: LazyLock<Regex> = LazyLock::new(|| re(r"\bgh[pousr]_[A-Za-z0-9]{20,}\b"));
static SLACK_TOKEN: LazyLock<Regex> = LazyLock::new(|| re(r"\bxox[baprs]-[A-Za-z0-9-]{10,}\b"));
static STRIPE_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{10,}\b"));
static JWT: LazyLock<Regex> =
    LazyLock::new(|| re(r"\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b"));
static PRIVATE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----")
        .expect("regex de clave privada")
});
static GITHUB_PAT: LazyLock<Regex> = LazyLock::new(|| re(r"\bgithub_pat_[A-Za-z0-9_]{20,}"));
static GITLAB_TOKEN: LazyLock<Regex> = LazyLock::new(|| re(r"\bglpat-[A-Za-z0-9_-]{16,}"));
static ATLASSIAN_TOKEN: LazyLock<Regex> = LazyLock::new(|| re(r"\bATATT[A-Za-z0-9_=-]{20,}"));
/// Claves `sk-…` de Anthropic, OpenAI y OpenRouter (con guiones solo tras un prefijo conocido, para
/// no confundirlas con clases CSS).
static AI_KEY: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\bsk-(?:(?:ant|proj|or|svcacct|admin)-[A-Za-z0-9_-]{16,}|[A-Za-z0-9]{20,})")
});
/// `esquema://usuario:clave@host`: se tapa la clave.
static URL_PASSWORD: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\b([a-z][a-z0-9+.-]*://[^\s/:@"']*:)([^\s/@"']+)@"#));
static AUTHORIZATION: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(\bauthorization["']?\s*[:=]\s*["']?(?:bearer|basic|token)\s+)([A-Za-z0-9._~+/=-]{8,})"#)
});

/// Nombre que designa un secreto, con prefijo (`DB_PASSWORD`, `db.password`) y sufijo de entorno.
const SECRET_NAME: &str = r"\b[\w.-]*?(?:password|passwd|passphrase|secret|token|(?:api|access|secret|private)[_-]?key)(?:[_-](?:base|prod|production|dev|staging|test|live|old|new|\d+))?\d*";
/// `clave: valor`, `clave = valor`, `"clave": valor`, `'clave' => valor`… hasta donde empieza el valor.
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r#"({SECRET_NAME})(?:\\?["'])?\??(\s*(?::=|=>|=|:)\s*)"#
    ))
});
/// `clave: Tipo = "valor"`.
static TYPED_ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"({SECRET_NAME})\??(\s*:\s*[&'\w<>\[\]|: ]{{1,60}}?=\s*)"
    ))
});
/// Identificador o ruta de código: `get_secret`, `self.token`, `std::env`.
static CODE_PATH: LazyLock<Regex> =
    LazyLock::new(|| re(r"^[a-z_]\w*(?:(?:\?\.|\.|::)[a-z_]\w*)*[?!]?$"));
/// Tipos que aparecen como «valor» en declaraciones (`token: String`).
const TYPE_NAMES: [&str; 7] = [
    "String",
    "string",
    "number",
    "boolean",
    "unknown",
    "undefined",
    "Option",
];
/// Longitud mínima de un valor para considerarlo un secreto.
const MIN_SECRET_CHARS: usize = 6;
static EMAIL: LazyLock<Regex> = LazyLock::new(|| re(r"\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}\b"));
static IPV4: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)\b"));

/// Marcador estable (los tests y `doctor` lo verifican).
pub const REDACTED: &str = "[redacted]";

/// Resultado de una redacción.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Redaction {
    pub text: String,
    pub replacements: usize,
}

impl Redaction {
    pub fn is_clean(&self) -> bool {
        self.replacements == 0
    }
}

/// Referencia a un secreto (`${VAR}`, `{{ var }}`, `<tu-clave>`) o marcador ya redactado.
fn is_placeholder(value: &str) -> bool {
    let variable = value.strip_prefix('$').is_some_and(|name| {
        !name.is_empty()
            && name
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    });
    variable
        || ["${", "$(", "{", "<", "[redacted"]
            .iter()
            .any(|p| value.starts_with(p))
}

/// ¿El valor sin comillas es código (tipo, variable, llamada) y no un secreto literal?
///
/// Ante la duda, `false`: mejor un falso positivo que una fuga.
fn is_code(name: &str, separator: &str, value: &str, rest: &str) -> bool {
    // `==`, `::`, `=>`…: no era una asignación.
    if value.starts_with(['=', ':', '>']) || is_placeholder(value) {
        return true;
    }
    let value = value.trim_start_matches(['&', '*', '$']);
    if !CODE_PATH.is_match(value) {
        return false;
    }
    // `DB_PASSWORD=valor` de un `.env` o del shell: siempre es un literal.
    if separator == "=" && !name.chars().any(|c| c.is_ascii_lowercase()) {
        return false;
    }
    if rest.starts_with(['(', '[', '{', '<']) {
        return true;
    }
    let head = value.split(['.', ':', '?']).next().unwrap_or(value);
    if head.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    if head.len() < value.len() {
        return true;
    }
    if rest
        .trim_start()
        .starts_with([',', ';', ')', '}', '|', '=', '?'])
    {
        return true;
    }
    if separator.contains(':') {
        let camel_case = value
            .as_bytes()
            .windows(2)
            .any(|w| w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase());
        TYPE_NAMES.contains(&value) || camel_case
    } else {
        value.contains('_')
    }
}

/// Rango (relativo a `text`) del literal secreto con el que empieza `text`, si lo es.
fn secret_value(name: &str, separator: &str, text: &str) -> Option<std::ops::Range<usize>> {
    let escaped = text.starts_with('\\');
    let quoted = text.strip_prefix('\\').unwrap_or(text);
    let (start, end) = match quoted.chars().next() {
        Some(quote @ ('"' | '\'' | '`')) => {
            let start = usize::from(escaped) + 1;
            let close = if escaped {
                format!("\\{quote}")
            } else {
                quote.to_string()
            };
            let len = text[start..].find(&close).unwrap_or(text.len() - start);
            if is_placeholder(&text[start..start + len]) {
                return None;
            }
            (start, start + len)
        }
        _ => {
            let end = text
                .find(|c: char| c.is_whitespace() || "\"'`,;(){}[]<>".contains(c))
                .unwrap_or(text.len());
            if is_code(name, separator, &text[..end], &text[end..]) {
                return None;
            }
            (0, end)
        }
    };
    (text[start..end].chars().count() >= MIN_SECRET_CHARS).then_some(start..end)
}

/// Sustituye por [`REDACTED`] los literales asignados a un nombre de secreto.
fn scrub_assignments(regex: &Regex, line: &str) -> (String, usize) {
    let mut out = String::with_capacity(line.len());
    let (mut copied, mut at, mut count) = (0, 0, 0);
    while let Some(caps) = regex.captures_at(line, at) {
        let (Some(whole), Some(name), Some(separator)) = (caps.get(0), caps.get(1), caps.get(2))
        else {
            break;
        };
        at = whole.end();
        if let Some(value) = secret_value(name.as_str(), separator.as_str(), &line[at..]) {
            out.push_str(&line[copied..at + value.start]);
            out.push_str(REDACTED);
            copied = at + value.end;
            at = copied;
            count += 1;
        }
    }
    out.push_str(&line[copied..]);
    (out, count)
}

/// Política de secretos aplicada antes de leer y antes de servir.
#[derive(Debug, Clone, Default)]
pub struct SecretsPolicy {
    pub home_dir: String,
}

impl SecretsPolicy {
    pub fn new(home_dir: impl Into<String>) -> Self {
        Self {
            home_dir: home_dir.into(),
        }
    }

    /// F-21.30: rutas que nunca se leen (deny-list antes de indexar).
    pub fn is_denied_path(&self, path: &str) -> bool {
        let p = path.replace('\\', "/");
        let lower = p.to_ascii_lowercase();
        if lower.contains("/.ssh/")
            || lower.starts_with(".ssh/")
            || lower.contains("/.aws/")
            || lower.starts_with(".aws/")
            || lower.ends_with(".aws/credentials")
            || lower.contains("gh/hosts.yml")
            || lower.contains(".config/gh")
            || lower.contains("/.gnupg/")
        {
            return true;
        }
        if self.is_secret_file(path) {
            return true;
        }
        if lower.contains("credentials")
            || lower.contains("secret")
            || lower.contains("token")
            || lower.contains("password")
            || lower.contains("passwd")
        {
            return true;
        }
        false
    }

    /// Archivo de secretos por su nombre: `.env`, claves, almacenes y configuración que los nombra
    /// (`secrets.yml`). Es la parte de la deny-list que se aplica también a lo que el usuario elige
    /// enviar: el resto (cualquier ruta que diga `token` o `password`) dejaría fuera código normal
    /// como `token.rs`.
    pub fn is_secret_file(&self, path: &str) -> bool {
        const EXTENSIONS: [&str; 6] = ["pem", "key", "p12", "pfx", "keystore", "kdbx"];
        const SSH_KEYS: [&str; 3] = ["id_rsa", "id_ed25519", "id_ecdsa"];
        const WORDS: [&str; 5] = ["credentials", "secret", "token", "password", "passwd"];
        const CONFIG: [&str; 9] = [
            "yml",
            "yaml",
            "json",
            "toml",
            "ini",
            "conf",
            "cfg",
            "properties",
            "txt",
        ];
        let lower = path.replace('\\', "/").to_ascii_lowercase();
        let env_segment = lower
            .split('/')
            .any(|s| s == ".env" || s.starts_with(".env."));
        let file = lower.rsplit('/').next().unwrap_or(&lower);
        let extension = file.rsplit_once('.').map(|(_, e)| e);
        env_segment
            || extension.is_some_and(|e| e == "env" || EXTENSIONS.contains(&e))
            || lower
                .split('/')
                .any(|s| SSH_KEYS.iter().any(|k| s.starts_with(k)))
            || file == ".npmrc"
            || (extension.is_none_or(|e| CONFIG.contains(&e))
                && WORDS.iter().any(|w| file.contains(w)))
    }

    /// F-21.30: redacta secretos y PII de un texto ya leído antes de persistirlo o servirlo.
    pub fn scrub(&self, text: &str) -> Redaction {
        self.redact(text, true)
    }

    /// Solo credenciales, sin tocar emails, IP ni rutas: para lo que el usuario elige enviar, donde
    /// esos datos pueden ser justo lo que pregunta.
    pub fn scrub_secrets(&self, text: &str) -> Redaction {
        self.redact(text, false)
    }

    fn redact(&self, text: &str, pii: bool) -> Redaction {
        if text.is_empty() {
            return Redaction {
                text: String::new(),
                replacements: 0,
            };
        }
        let mut replacements = 0usize;
        // El PEM puede abarcar varias líneas; el resto de patrones se aplica por línea.
        let text = PRIVATE_KEY.replace_all(text, |_: &regex::Captures<'_>| {
            replacements += 1;
            "[redacted private key]"
        });
        let mut out = String::with_capacity(text.len());
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                out.push('\n');
            }
            let mut current = line.to_string();
            for (regex, marker) in [
                (&*AWS_KEY, "[redacted aws key]"),
                (&*GITHUB_TOKEN, "[redacted github token]"),
                (&*SLACK_TOKEN, "[redacted slack token]"),
                (&*STRIPE_TOKEN, "[redacted stripe key]"),
                (&*JWT, "[redacted jwt]"),
                (&*GITHUB_PAT, "[redacted github token]"),
                (&*GITLAB_TOKEN, "[redacted gitlab token]"),
                (&*ATLASSIAN_TOKEN, "[redacted atlassian token]"),
                (&*AI_KEY, "[redacted ai key]"),
            ] {
                if regex.is_match(&current) {
                    replacements += regex.find_iter(&current).count();
                    current = regex.replace_all(&current, marker).into_owned();
                }
            }
            for (regex, tail) in [(&*URL_PASSWORD, "@"), (&*AUTHORIZATION, "")] {
                current = regex
                    .replace_all(&current, |caps: &regex::Captures<'_>| {
                        if is_placeholder(&caps[2]) {
                            return caps[0].to_string();
                        }
                        replacements += 1;
                        format!("{}{REDACTED}{tail}", &caps[1])
                    })
                    .into_owned();
            }
            for regex in [&*TYPED_ASSIGNMENT, &*ASSIGNMENT] {
                let (text, count) = scrub_assignments(regex, &current);
                replacements += count;
                current = text;
            }
            if pii && EMAIL.is_match(&current) {
                replacements += EMAIL.find_iter(&current).count();
                current = EMAIL.replace_all(&current, "[redacted email]").into_owned();
            }
            if pii && IPV4.is_match(&current) {
                replacements += IPV4.find_iter(&current).count();
                current = IPV4.replace_all(&current, "[redacted ip]").into_owned();
            }
            if pii && !self.home_dir.trim().is_empty() {
                let home = self.home_dir.trim_end_matches('/');
                if !home.is_empty() && current.contains(home) {
                    replacements += current.matches(home).count();
                    current = current.replace(home, "$HOME");
                }
            }
            out.push_str(&current);
        }
        Redaction {
            text: out,
            replacements,
        }
    }

    pub fn has_secret(&self, text: &str) -> bool {
        !self.scrub(text).is_clean()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> SecretsPolicy {
        SecretsPolicy::new("/Users/ana")
    }

    #[test]
    fn f_21_30_deny_list_de_archivos_sensibles() {
        let p = policy();
        for path in [
            ".env",
            ".env.local",
            "config/.env.production",
            "cert/id.pem",
            "keys/server.key",
            "/Users/ana/.ssh/id_rsa",
            "/Users/ana/.aws/credentials",
            "/Users/ana/.config/gh/hosts.yml",
            "deploy/credentials.json",
            "credentials",
        ] {
            assert!(p.is_denied_path(path), "debería excluir {path}");
        }
        for path in [
            "config/.env.local",
            ".npmrc",
            ".ssh/id_ed25519.bak",
            "config/secrets.yml",
            "credentials",
            "certs/server.PEM",
        ] {
            assert!(p.is_secret_file(path) && p.is_denied_path(path), "{path}");
        }
        for path in [
            "src/token.rs",
            "styles/tokens.css",
            "docs/password.md",
            "src/env.ts",
        ] {
            assert!(!p.is_secret_file(path), "{path}");
        }
        assert!(!p.is_denied_path("src/main.rs"));
        assert!(!p.is_denied_path("docs/adr/0009-contexto.md"));
    }

    #[test]
    fn f_21_30_redacta_tokens_emails_ips_y_home() {
        let p = policy();
        let raw = "AWS AKIAIOSFODNN7EXAMPLE\nemail ana@empresa.com\nip 10.0.0.42\nruta /Users/ana/proyecto\nJWT eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abcdefghijk\n---BEGIN RSA PRIVATE KEY---\nabc\n---END RSA PRIVATE KEY---";
        let r = p.scrub(raw);
        assert!(!r.text.contains("AKIAIOSFODNN7EXAMPLE"));
        assert!(!r.text.contains("ana@empresa.com"));
        assert!(!r.text.contains("10.0.0.42"));
        assert!(!r.text.contains("/Users/ana"));
        assert!(!r.text.contains("eyJhbGciOiJIUzI1NiJ9"));
        assert!(r.text.contains("$HOME"));
        assert!(r.replacements >= 5);
        assert!(!p.has_secret("código normal con foo()"));
    }

    #[test]
    fn f_21_30_redacta_el_bloque_pem_completo() {
        // PKCS#8 Ed25519 de prueba con semilla de 32 ceros.
        let text = concat!(
            "antes\n-----BEGIN PRIVATE KEY-----\n",
            "MC4CAQAwBQYDK2VwBCIEIAAAAAAAAAAA\n",
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n",
            "-----END PRIVATE KEY-----\ndespués"
        );
        let r = policy().scrub(text);
        assert_eq!(r.text, "antes\n[redacted private key]\ndespués");
        assert_eq!(r.replacements, 1);
        assert!(policy().scrub(&r.text).is_clean());
    }

    #[test]
    fn f_21_30_redacta_asignaciones_de_secretos() {
        let r = policy().scrub("api_key = \"supersecreto123\"\npassword: hunter2");
        assert!(!r.text.contains("supersecreto123"));
        assert!(!r.text.contains("hunter2"));
        assert!(r.text.contains(REDACTED));
    }

    /// Formatos reales con su valor secreto: ninguno puede sobrevivir a la redacción.
    #[test]
    fn f_21_30_redacta_los_formatos_habituales_de_credenciales() {
        let cases = [
            ("password=hunter2222", "hunter2222"),
            ("password: hunter2", "hunter2"),
            ("DB_PASSWORD=hunter2222", "hunter2222"),
            ("+DB_PASSWORD=solopalabras", "solopalabras"),
            ("R12 + DB_PASSWORD=con_guiones_bajos", "con_guiones_bajos"),
            ("export API_KEY='abc123def'", "abc123def"),
            (
                "AWS_SECRET_ACCESS_KEY=wJalrXUtnFEMI/K7MDENG+bPxRfiCY",
                "wJalrXUtnFEMI/K7MDENG+bPxRfiCY",
            ),
            (
                "OPENAI_API_KEY=sk-proj-abcdefghijklmnop1234",
                "abcdefghijklmnop1234",
            ),
            ("SECRET_KEY_BASE=0a1b2c3d4e5f", "0a1b2c3d4e5f"),
            ("DB_PASSWORD_PROD=hunter2222", "hunter2222"),
            (r#"{"password": "hunter2222"}"#, "hunter2222"),
            (r#"{\"password\": \"hunter2222\"}"#, "hunter2222"),
            (
                r#""clientSecret": "una frase con espacios""#,
                "frase con espacios",
            ),
            (r#"'db-password' => 'hunter2222',"#, "hunter2222"),
            (r#"let api_key = "abcdefghij";"#, "abcdefghij"),
            (r#"const DB_PASSWORD: &str = "hunter2222";"#, "hunter2222"),
            (r#"const apiKey: string = 'abcdefghij';"#, "abcdefghij"),
            ("password := \"hunter2222\"", "hunter2222"),
            ("auth_token: 0123456789abcdef", "0123456789abcdef"),
            ("db.password = hunter2222", "hunter2222"),
            (
                "https://api.x.dev/?access_token=abc123def456",
                "abc123def456",
            ),
            (
                "github_pat_11ABCDEFG0123456789_abcdefghijkl",
                "0123456789_abcdefghijkl",
            ),
            (
                "usa glpat-abcdefghij1234567890 aquí",
                "abcdefghij1234567890",
            ),
            (
                "clave sk-ant-api03-abcdefghijklmnop_1234",
                "abcdefghijklmnop_1234",
            ),
            (
                "ATATT3xFfGF0abcdefghijklmnopqrstuv=1234",
                "abcdefghijklmnopqrstuv",
            ),
            ("postgres://user:hunter2222@db/x", "hunter2222"),
            ("https://ana:tok3n-largo@github.com/a/b.git", "tok3n-largo"),
            ("Authorization: Basic dXNlcjpjbGF2ZQ==", "dXNlcjpjbGF2ZQ=="),
            (
                "-H 'Authorization: Bearer abcdef0123456789'",
                "abcdef0123456789",
            ),
        ];
        for (text, secret) in cases {
            let r = policy().scrub(text);
            assert!(
                !r.text.contains(secret),
                "sin redactar: {text} → {}",
                r.text
            );
            assert!(r.replacements >= 1, "{text}");
            // Redactar dos veces no cambia nada: se indexa y se sirve con la misma política.
            assert_eq!(policy().scrub(&r.text).text, r.text, "{text}");
        }
    }

    #[test]
    fn f_12_7_scrub_secrets_solo_quita_credenciales() {
        let r = policy()
            .scrub_secrets("ana@empresa.com 10.0.0.42 /Users/ana/x\nDB_PASSWORD=hunter2222");
        assert_eq!(
            r.text,
            "ana@empresa.com 10.0.0.42 /Users/ana/x\nDB_PASSWORD=[redacted]"
        );
    }

    /// Código corriente que habla de secretos sin contenerlos: no se toca.
    #[test]
    fn f_21_30_no_redacta_codigo_normal_que_nombra_secretos() {
        for text in [
            "    token: String,",
            "    pub password: Option<String>,",
            "password: string",
            "  password: string;",
            "  apiKey?: string | undefined;",
            "secret: SecretString",
            "fn login(user: &str, password: &str) -> bool {",
            "def login(user, password: str, token=None):",
            "let secret = get_secret();",
            "secret = get_secret()",
            "secret = self.vault.read(\"db\")",
            "let password = prompt_password(\"Clave\")?;",
            "password = other_password",
            "login(user, password=new_password)",
            "token: self.token.clone(),",
            "token: token.to_string(),",
            "Login { user, password: password }",
            "const apiKey = process.env.API_KEY;",
            "api_key = os.environ[\"API_KEY\"]",
            "PASSWORD=${DB_PASSWORD}",
            "PASSWORD=$DB_PASSWORD",
            "password: {{ vault_password }}",
            "password: ${{ secrets.DB_PASSWORD }}",
            "password: \"<tu-clave>\"",
            "if token == expected_token {",
            "use password::hash;",
            "max_tokens: 4096,",
            "let tokens = tokenize(pattern);",
            "secretary = \"Marta García\"",
            "format!(\"https://{user}:{token}@{host}\")",
            "git clone ssh://git@servidor/repo.git",
            "http://localhost:8080/ruta",
            "class=\"sk-loading-spinner\"",
            "task-abcdefghijklmnopqrstuvwxyz",
        ] {
            assert_eq!(policy().scrub(text).text, text);
        }
    }
}
