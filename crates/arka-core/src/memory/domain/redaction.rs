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
/// PEM multilínea completo; si falta el `END` (extracto truncado) se redacta hasta el final.
static PRIVATE_KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----(?:[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----|[\s\S]*)",
    )
    .expect("regex de clave privada")
});
static GENERIC_SECRET: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"(?i)\b(?:api[_-]?key|access[_-]?token|secret|password|passwd|client[_-]?secret)\b\s*[:=]\s*["']?([^\s"',}]{6,})"#,
    )
});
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
        let file = lower.rsplit('/').next().unwrap_or(&lower);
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
        if file == ".env" || file.starts_with(".env.") || file.ends_with(".env") {
            return true;
        }
        if file.ends_with(".pem")
            || file.ends_with(".key")
            || file.ends_with(".p12")
            || file.ends_with(".pfx")
            || file.ends_with(".keystore")
            || file == "id_rsa"
            || file == "id_ed25519"
            || file == "id_ecdsa"
            || file.ends_with(".kdbx")
        {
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

    /// F-21.30: redacta secretos y PII de un texto ya leído antes de persistirlo o servirlo.
    pub fn scrub(&self, text: &str) -> Redaction {
        if text.is_empty() {
            return Redaction {
                text: String::new(),
                replacements: 0,
            };
        }
        let mut out = String::with_capacity(text.len());
        // Las claves privadas PEM ocupan varias líneas: se redactan sobre el texto completo antes
        // del pase línea a línea.
        let mut replacements = PRIVATE_KEY.find_iter(text).count();
        let text = PRIVATE_KEY.replace_all(text, "[redacted private key]");
        // Se procesa línea a línea para no perder los saltos y mantener las citas estables.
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
            ] {
                if regex.is_match(&current) {
                    replacements += regex.find_iter(&current).count();
                    current = regex.replace_all(&current, marker).into_owned();
                }
            }
            if GENERIC_SECRET.is_match(&current) {
                replacements += GENERIC_SECRET.find_iter(&current).count();
                current = GENERIC_SECRET.replace_all(&current, "${0}").into_owned();
                // El grupo capturado es el valor: se sustituye solo el valor.
                current = GENERIC_SECRET
                    .replace_all(&current, |caps: &regex::Captures<'_>| {
                        let whole = caps.get(0).map(|m| m.as_str()).unwrap_or_default();
                        match caps.get(1) {
                            Some(v) => whole.replace(v.as_str(), REDACTED),
                            None => whole.to_string(),
                        }
                    })
                    .into_owned();
            }
            if EMAIL.is_match(&current) {
                replacements += EMAIL.find_iter(&current).count();
                current = EMAIL.replace_all(&current, "[redacted email]").into_owned();
            }
            if IPV4.is_match(&current) {
                replacements += IPV4.find_iter(&current).count();
                current = IPV4.replace_all(&current, "[redacted ip]").into_owned();
            }
            if !self.home_dir.trim().is_empty() {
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
        assert!(!p.is_denied_path("src/main.rs"));
        assert!(!p.is_denied_path("docs/adr/0009-contexto.md"));
    }

    #[test]
    fn f_21_30_redacta_tokens_emails_ips_y_home() {
        let p = policy();
        let raw = "AWS AKIAIOSFODNN7EXAMPLE\nemail ana@empresa.com\nip 10.0.0.42\nruta /Users/ana/proyecto\nJWT eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abcdefghijk";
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
    fn f_21_30_redacta_asignaciones_de_secretos() {
        let r = policy().scrub("api_key = \"supersecreto123\"\npassword: hunter2");
        assert!(!r.text.contains("supersecreto123"));
        assert!(!r.text.contains("hunter2"));
        assert!(r.text.contains(REDACTED));
    }

    #[test]
    fn f_21_30_redacta_una_clave_privada_pem_multilinea() {
        let raw = "antes\n-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQ\nAAAAMwAAAAtzc2gtZWQyNTUxOQAAACD4Yp\n-----END OPENSSH PRIVATE KEY-----\ndespués";
        let r = policy().scrub(raw);
        assert_eq!(r.text, "antes\n[redacted private key]\ndespués");
        assert!(r.replacements >= 1);
    }

    #[test]
    fn f_21_30_redacta_una_clave_privada_rsa_y_mantiene_el_resto_de_lineas() {
        let raw = "-----BEGIN RSA PRIVATE KEY-----\nMIIEpAIBAAKCAQEA0Z3VS5JJcds3xfn\n-----END RSA PRIVATE KEY-----\napi_key = \"supersecreto123\"\nlinea normal";
        let r = policy().scrub(raw);
        assert!(!r.text.contains("MIIEpAIBAAKCAQEA0Z3VS5JJcds3xfn"));
        assert!(!r.text.contains("supersecreto123"));
        assert!(r.text.starts_with("[redacted private key]\n"));
        assert!(r.text.ends_with("\nlinea normal"));
    }

    #[test]
    fn f_21_30_redacta_una_clave_privada_sin_cierre_hasta_el_final() {
        let raw = "+-----BEGIN EC PRIVATE KEY-----\n+MHcCAQEEIIrYSSNQFaA2Hwf1duRSxKtLYX5CB04fSeQ6tF1aY\n+AwEHoUQDQgAE";
        let r = policy().scrub(raw);
        assert_eq!(r.text, "+[redacted private key]");
        assert_eq!(r.replacements, 1);
    }
}
