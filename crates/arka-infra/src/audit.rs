//! Registro en memoria de comandos ejecutados (F-15).
//!
//! `AuditLog` implementa el puerto `AuditTrail` del núcleo y se comparte entre `GitRunner` y
//! `GhCli`. Guarda un búfer circular acotado, sanea la salida y redacta credenciales antes de
//! almacenar nada.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use arka_core::audit::application::ports::AuditTrail;
use arka_core::audit::domain::{AuditEntry, AuditFilter, CommandAuditEvent};
use arka_core::shared::Clock;

use crate::git::CommandRecord;
use crate::store::SystemClock;

/// Entradas que conserva el búfer por defecto.
pub const DEFAULT_AUDIT_CAPACITY: usize = 500;
/// Caracteres de salida que se muestran en el panel.
pub const MAX_AUDIT_OUTPUT: usize = 2_000;
/// Caracteres del resumen de una línea.
pub const MAX_AUDIT_SUMMARY: usize = 160;

struct State {
    next_id: u64,
    entries: VecDeque<AuditEntry>,
}

/// Búfer circular, barato de compartir y seguro entre hilos.
pub struct AuditLog {
    capacity: usize,
    clock: Arc<dyn Clock>,
    state: Mutex<State>,
}

impl Default for AuditLog {
    fn default() -> Self {
        Self::new(DEFAULT_AUDIT_CAPACITY)
    }
}

impl AuditLog {
    pub fn new(capacity: usize) -> Self {
        Self::with_clock(capacity, Arc::new(SystemClock))
    }

    pub fn with_clock(capacity: usize, clock: Arc<dyn Clock>) -> Self {
        Self {
            capacity: capacity.max(1),
            clock,
            state: Mutex::new(State {
                next_id: 1,
                entries: VecDeque::new(),
            }),
        }
    }

    /// Devuelve el callback que espera `GitRunner`/`GhCli`.
    pub fn hook(self: &Arc<Self>) -> crate::git::CommandAudit {
        let log = Arc::clone(self);
        Arc::new(move |record: &CommandRecord| log.record(record.into()))
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    fn push(&self, event: CommandAuditEvent) {
        let event = sanitize_git_config(event);
        let (output, output_truncated) = render_output(&event);
        let summary = summarize(&output);
        let entry = AuditEntry {
            id: 0,
            at: self.clock.now(),
            origin: event.origin,
            command: redact(&event.command),
            args: redact_args(&event.args),
            cwd: event.cwd.map(|cwd| redact_key_paths(&cwd)),
            code: event.code,
            duration: event.duration,
            summary,
            output,
            output_truncated,
        };
        let mut state = self.lock();
        let mut entry = entry;
        entry.id = state.next_id;
        state.next_id = state.next_id.saturating_add(1);
        state.entries.push_back(entry);
        while state.entries.len() > self.capacity {
            state.entries.pop_front();
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl From<&CommandRecord> for CommandAuditEvent {
    fn from(record: &CommandRecord) -> Self {
        Self {
            origin: record.origin,
            command: record.command.clone(),
            args: record.args.clone(),
            cwd: record.cwd.clone(),
            code: record.code,
            duration: record.duration,
            stdout: record.stdout.clone(),
            stderr: record.stderr.clone(),
        }
    }
}

impl AuditTrail for AuditLog {
    fn record(&self, event: CommandAuditEvent) {
        self.push(event);
    }

    fn list(&self, filter: &AuditFilter) -> Vec<AuditEntry> {
        self.lock()
            .entries
            .iter()
            .rev()
            .filter(|entry| filter.matches(entry))
            .cloned()
            .collect()
    }

    fn clear(&self) {
        self.lock().entries.clear();
    }
}

/// Lo que se examina de una salida para auditarla: margen de sobra sobre [`MAX_AUDIT_OUTPUT`] para
/// que un secreto (hasta una clave privada) no quede partido por el recorte y sin reconocer.
const MAX_AUDIT_EXCERPT: usize = 4 * MAX_AUDIT_OUTPUT;
const TRUNCATED: &str = "\n… (salida truncada)";

/// Extracto de la salida de un proceso que basta para auditarlo: se recorta *antes* de copiarla,
/// por el último espacio para no dejar una palabra (quizá un secreto) a medias.
pub fn audit_excerpt(text: &str) -> String {
    let Some((end, _)) = text.char_indices().nth(MAX_AUDIT_EXCERPT) else {
        return text.to_string();
    };
    let cut = &text[..end];
    match cut.rfind(char::is_whitespace) {
        Some(space) if space > end / 2 => cut[..space].to_string(),
        _ => cut.to_string(),
    }
}

/// Construye la salida que se guarda: sin binarios ni controles y con stderr primero en errores.
/// Se redacta sobre el extracto y solo después se recorta a [`MAX_AUDIT_OUTPUT`].
fn render_output(event: &CommandAuditEvent) -> (String, bool) {
    let (first, second) = if event.code != 0 && !event.stderr.trim().is_empty() {
        (event.stderr.as_str(), event.stdout.as_str())
    } else {
        (event.stdout.as_str(), event.stderr.as_str())
    };
    let mut raw = String::new();
    for text in [first, second] {
        if text.trim().is_empty() {
            continue;
        }
        if !raw.is_empty() && !raw.ends_with('\n') {
            raw.push('\n');
        }
        append_plain(&mut raw, &audit_excerpt(text));
    }
    let long = raw.trim().chars().count() > MAX_AUDIT_OUTPUT;
    let (mut output, cut) = truncate(redact(&raw).trim(), MAX_AUDIT_OUTPUT, TRUNCATED);
    if long && !cut {
        output.push_str(TRUNCATED);
    }
    (output, long || cut)
}

fn summarize(output: &str) -> String {
    let line = output
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim();
    truncate(line, MAX_AUDIT_SUMMARY, "…").0
}

/// Copia el texto legible (sin NUL ni controles).
fn append_plain(destination: &mut String, source: &str) {
    for c in source.chars() {
        match c {
            '\n' | '\t' => destination.push(c),
            '\r' => {
                if !destination.ends_with('\n') {
                    destination.push('\n');
                }
            }
            c if c.is_control() => {}
            c => destination.push(c),
        }
    }
}

fn truncate(text: &str, max: usize, suffix: &str) -> (String, bool) {
    if text.chars().count() <= max {
        return (text.to_string(), false);
    }
    let mut out: String = text.chars().take(max).collect();
    out.push_str(suffix);
    (out, true)
}

/// F-39.7: `git config` puede llevar secretos en el valor que escribe o en lo que lista. Se
/// redacta el valor de una clave sensible y nunca se guarda la salida de una lectura.
fn sanitize_git_config(mut event: CommandAuditEvent) -> CommandAuditEvent {
    use arka_core::settings::domain::git_config::is_sensitive;
    const READS: &[&str] = &["--list", "-l", "--get", "--get-all", "--get-regexp"];
    if event.command != "git" || event.args.first().map(String::as_str) != Some("config") {
        return event;
    }
    if event.args.iter().any(|a| READS.contains(&a.as_str())) {
        event.stdout.clear();
    }
    let positional: Vec<usize> = (1..event.args.len())
        .filter(|&i| !event.args[i].starts_with('-'))
        .collect();
    if let [key, value, ..] = positional[..]
        && is_sensitive(&event.args[key], &event.args[value])
    {
        event.args[value] = "[REDACTED]".into();
    }
    event
}

/// Quita secretos de un texto que va a guardarse en el registro.
pub fn redact(text: &str) -> String {
    let text = redact_private_keys(text);
    let text = redact_urls(&text);
    let text = redact_tokens(&text);
    let text = redact_headers(&text);
    let text = redact_assignments(&text);
    redact_key_paths(&text)
}

fn redact_args(args: &[String]) -> Vec<String> {
    const SECRET_FLAGS: &[&str] = &[
        "--token",
        "--password",
        "--api-key",
        "--apikey",
        "--client-secret",
        "--auth-token",
        "--secret",
    ];
    let mut out = Vec::with_capacity(args.len());
    let mut hide_next = false;
    for arg in args {
        if hide_next {
            out.push("[REDACTED]".into());
            hide_next = false;
            continue;
        }
        let lower = arg.to_ascii_lowercase();
        if SECRET_FLAGS.contains(&lower.as_str()) {
            out.push(arg.clone());
            hide_next = true;
        } else {
            out.push(redact(arg));
        }
    }
    out
}

const TOKEN_PREFIXES: &[&str] = &[
    "github_pat_",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "sk-or-",
    "sk-ant-",
    "sk-",
    "xoxb-",
    "xoxp-",
    "xapp-",
    "glpat-",
    "npm_",
    "AKIA",
    "ASIA",
];

fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')
}

fn redact_tokens(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let mut candidate: Option<(usize, usize)> = None;
        for prefix in TOKEN_PREFIXES {
            let mut from = 0;
            while let Some(pos) = rest[from..].find(prefix) {
                let at = from + pos;
                let boundary = rest[..at]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_ascii_alphanumeric());
                if boundary {
                    if candidate.is_none_or(|(best, _)| at < best) {
                        candidate = Some((at, prefix.len()));
                    }
                    break;
                }
                from = at + prefix.len();
            }
        }
        let Some((start, prefix_len)) = candidate else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push_str("[REDACTED]");
        let token_start = start + prefix_len;
        let mut end = token_start;
        for (offset, c) in rest[token_start..].char_indices() {
            if is_token_char(c) {
                end = token_start + offset + c.len_utf8();
            } else {
                break;
            }
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn redact_urls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while let Some(pos) = text[index..].find("://") {
        let scheme_end = index + pos + 3;
        out.push_str(&text[index..scheme_end]);
        let authority_end = text[scheme_end..]
            .find(|c: char| {
                c == '/'
                    || c == '?'
                    || c == '#'
                    || c.is_whitespace()
                    || matches!(c, '"' | '\'' | ')' | ']')
            })
            .map_or(text.len(), |n| scheme_end + n);
        let authority = &text[scheme_end..authority_end];
        if let Some(at) = authority.rfind('@') {
            out.push_str("***");
            out.push_str(&authority[at..]);
        } else {
            out.push_str(authority);
        }
        index = authority_end;
    }
    out.push_str(&text[index..]);
    out
}

fn redact_headers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let (content, newline) = line
            .strip_suffix('\n')
            .map_or((line, ""), |content| (content, "\n"));
        let lower = content.to_ascii_lowercase();
        if let Some(colon) = content.find(':') {
            let name = content[..colon].trim().to_ascii_lowercase();
            if matches!(
                name.as_str(),
                "authorization" | "proxy-authorization" | "cookie" | "set-cookie"
            ) {
                out.push_str(content[..colon].trim_end());
                out.push_str(": [REDACTED]");
                out.push_str(newline);
                continue;
            }
        }
        if lower.trim_start().starts_with("bearer ") || lower.trim_start().starts_with("token ") {
            out.push_str("[REDACTED]");
            out.push_str(newline);
            continue;
        }
        out.push_str(line);
    }
    out
}

fn redact_assignments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < text.len() {
        let ch = text[index..].chars().next().expect("char límite");
        if ch != '=' && ch != ':' {
            out.push(ch);
            index += ch.len_utf8();
            continue;
        }
        let key_start = text[..index]
            .char_indices()
            .rev()
            .take_while(|(_, c)| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '"' | '\''))
            .last()
            .map_or(index, |(at, _)| at);
        let key = &text[key_start..index];
        if !is_sensitive_key(key) {
            out.push(ch);
            index += ch.len_utf8();
            continue;
        }
        index += ch.len_utf8();
        let spaces_start = index;
        while index < text.len() {
            let next = text[index..].chars().next().expect("char límite");
            if next.is_whitespace() {
                index += next.len_utf8();
            } else {
                break;
            }
        }
        out.push(ch);
        if text[index..].starts_with("[REDACTED]") {
            out.push_str(&text[spaces_start..index]);
            continue;
        }
        if index >= text.len() {
            continue;
        }
        let quote = text[index..]
            .chars()
            .next()
            .filter(|c| matches!(c, '"' | '\''));
        if let Some(quote) = quote {
            index += quote.len_utf8();
            while index < text.len() {
                let next = text[index..].chars().next().expect("char límite");
                index += next.len_utf8();
                if next == quote {
                    break;
                }
            }
        } else {
            while index < text.len() {
                let next = text[index..].chars().next().expect("char límite");
                if is_value_end(next) {
                    break;
                }
                index += next.len_utf8();
            }
        }
        if let Some(quote) = quote {
            out.push(quote);
        }
        out.push_str("[REDACTED]");
        if let Some(quote) = quote {
            out.push(quote);
        }
    }
    out
}

fn is_sensitive_key(key: &str) -> bool {
    let key = key.trim_matches(['-', '"', '\'']).to_ascii_lowercase();
    [
        "token",
        "secret",
        "password",
        "passwd",
        "api_key",
        "apikey",
        "private_key",
        "credential",
        "authorization",
    ]
    .iter()
    .any(|needle| key.contains(needle))
        || key == "auth"
}

fn is_value_end(c: char) -> bool {
    c.is_whitespace() || matches!(c, '&' | '"' | '\'' | ';' | ',' | ')' | ']' | '}')
}

fn redact_key_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    loop {
        let marker = [".ssh/", ".gnupg/"]
            .into_iter()
            .filter_map(|marker| rest.find(marker).map(|at| (at, marker)))
            .min_by_key(|(at, _)| *at);
        let Some((start, marker)) = marker else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push_str(marker);
        out.push_str("[REDACTED]");
        let after = start + marker.len();
        let mut end = after;
        for (offset, c) in rest[after..].char_indices() {
            if c.is_whitespace() || matches!(c, '"' | '\'' | ':' | ';' | ',' | ')' | ']' | '}') {
                break;
            }
            end = after + offset + c.len_utf8();
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn redact_private_keys(text: &str) -> String {
    const HEADER: &str = "PRIVATE KEY-----";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(begin) = rest.find("-----BEGIN") {
        let Some(header) = rest[begin..].find(HEADER) else {
            break;
        };
        out.push_str(&rest[..begin]);
        out.push_str("[REDACTED PRIVATE KEY]");
        // Sin cierre, todo lo que sigue es de la clave.
        let body = &rest[begin + header + HEADER.len()..];
        rest = body.find("-----END").map_or("", |end| {
            let footer = &body[end + "-----END".len()..];
            footer.find("-----").map_or("", |n| &footer[n + 5..])
        });
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use arka_core::audit::domain::AuditOrigin;
    use arka_core::shared::FixedClock;

    use super::*;

    fn event(
        origin: AuditOrigin,
        args: &[&str],
        code: i32,
        stdout: &str,
        stderr: &str,
    ) -> CommandAuditEvent {
        CommandAuditEvent {
            origin,
            command: origin.as_str().into(),
            args: args.iter().map(|a| (*a).into()).collect(),
            cwd: Some("/repos/arka".into()),
            code,
            duration: Duration::from_millis(42),
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
    }

    /// Cortar antes de redactar parte el secreto y deja de reconocerse.
    #[test]
    fn f_15_un_secreto_en_el_borde_del_recorte_se_redacta() {
        let secrets = [
            ("https://ana:cl4ve-l4rga@git.x/r.git", "cl4ve"),
            (
                "-----BEGIN RSA PRIVATE KEY-----\nMIIabcdef\nMIIghijkl\n-----END RSA PRIVATE KEY-----",
                "MII",
            ),
        ];
        for (secret, leak) in secrets {
            for limit in [MAX_AUDIT_SUMMARY, MAX_AUDIT_OUTPUT] {
                for back in 1..secret.len() {
                    let text = format!("{} {secret} fin", "x".repeat(limit - back));
                    let log = Arc::new(AuditLog::new(1));
                    log.record(event(
                        AuditOrigin::Git,
                        &["push"],
                        1,
                        "",
                        &audit_excerpt(&text),
                    ));
                    let entry = &log.list(&AuditFilter::default())[0];
                    assert!(
                        !entry.output.contains(leak),
                        "{limit}-{back}: {}",
                        entry.output
                    );
                    assert!(
                        !entry.summary.contains(leak),
                        "{limit}-{back}: {}",
                        entry.summary
                    );
                    assert!(entry.output.chars().count() <= MAX_AUDIT_OUTPUT + 30);
                }
            }
        }
    }

    #[test]
    fn f_15_redacta_todas_las_claves_privadas() {
        let pem = "-----BEGIN PRIVATE KEY-----\nMIIuno\n-----END PRIVATE KEY-----\n";
        let out = redact(&format!("a\n{pem}b\n{pem}c"));
        assert!(!out.contains("MII"), "{out}");
        assert!(out.contains("b\n") && out.ends_with('c'), "{out}");
    }

    #[test]
    fn f_15_el_buffer_circular_conserva_solo_las_ultimas_entradas() {
        let log = AuditLog::with_clock(3, Arc::new(FixedClock::at("2026-12-05T10:00:00Z")));
        for i in 0..5 {
            log.record(event(AuditOrigin::Git, &[&i.to_string()], 0, "ok", ""));
        }
        let list = log.list(&AuditFilter::default());
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].args, ["4"]);
        assert_eq!(list[1].args, ["3"]);
        assert_eq!(list[2].args, ["2"]);
        assert_eq!(list[0].id, 5);
        assert_eq!(list[0].at.to_rfc3339(), "2026-12-05T10:00:00+00:00");
    }

    #[test]
    fn f_39_git_config_no_deja_secretos_en_la_auditoria() {
        let log = AuditLog::new(10);
        log.record(event(
            AuditOrigin::Git,
            &["config", "--global", "gitlab.token", "mi-valor-secreto"],
            0,
            "",
            "",
        ));
        log.record(event(
            AuditOrigin::Git,
            &["config", "--global", "--list", "--show-origin", "-z"],
            0,
            "file:/h/.gitconfig\0smtp.password\nclave-en-claro\0",
            "",
        ));
        log.record(event(
            AuditOrigin::Git,
            &["config", "--local", "pull.rebase", "true"],
            0,
            "",
            "",
        ));
        let list = log.list(&AuditFilter::default());
        assert_eq!(list[0].args, ["config", "--local", "pull.rebase", "true"]);
        assert!(!list[1].output.contains("clave-en-claro"));
        assert_eq!(list[2].args[3], "[REDACTED]");
    }

    #[test]
    fn f_15_redacta_urls_tokens_cabeceras_y_variables_sensibles() {
        assert_eq!(
            redact("fatal: https://user:s3cr3t@github.com/o/r.git no responde"),
            "fatal: https://***@github.com/o/r.git no responde"
        );
        let header = redact("Authorization: Bearer ghp_abcdef123456\nAccept: application/json");
        assert!(header.contains("Authorization: [REDACTED]"), "{header}");
        assert!(!header.contains("ghp_abcdef123456"));
        assert!(header.contains("Accept: application/json"));

        let query = redact("https://api.github.com/x?access_token=ghp_abc123&page=2");
        assert!(!query.contains("ghp_abc123"), "{query}");
        assert!(query.contains("page=2"), "{query}");

        let env = redact("OPENAI_API_KEY=sk-or-v1-abcdef\nOTRA=visible");
        assert!(!env.contains("sk-or-v1-abcdef"), "{env}");
        assert!(env.contains("OPENAI_API_KEY=[REDACTED]"), "{env}");
        assert!(env.contains("OTRA=visible"), "{env}");

        let json = redact(r#"{"token":"abc123-secreto","login":"ana"}"#);
        assert!(!json.contains("abc123-secreto"), "{json}");
        assert!(json.contains(r#""token":"[REDACTED]""#), "{json}");
        assert!(json.contains(r#""login":"ana""#), "{json}");

        let key = redact("git -i /home/ana/.ssh/id_ed25519 status");
        assert!(!key.contains("id_ed25519"), "{key}");
        assert!(key.contains(".ssh/[REDACTED]"), "{key}");
    }

    #[test]
    fn f_15_redacta_argumentos_y_bloques_de_clave_privada() {
        let log = AuditLog::new(10);
        log.record(event(
            AuditOrigin::Git,
            &[
                "push",
                "--token",
                "ghp_muysecreto",
                "https://x:y@host/r.git",
            ],
            0,
            "ok",
            "",
        ));
        let entry = &log.list(&AuditFilter::default())[0];
        assert_eq!(entry.args[1], "--token");
        assert_eq!(entry.args[2], "[REDACTED]");
        assert_eq!(entry.args[3], "https://***@host/r.git");

        let pem =
            redact("-----BEGIN RSA PRIVATE KEY-----\nMIIEow\n-----END RSA PRIVATE KEY-----\nfin");
        assert!(!pem.contains("MIIEow"), "{pem}");
        assert!(pem.contains("[REDACTED PRIVATE KEY]"), "{pem}");
        assert!(pem.ends_with("fin"), "{pem}");
    }

    #[test]
    fn f_15_la_salida_se_resume_limpia_y_se_trunca() {
        let large = format!("primera línea\0\x01\n{}", "x".repeat(5_000));
        let log = AuditLog::new(10);
        log.record(event(AuditOrigin::Git, &["log"], 0, &large, ""));
        let entry = &log.list(&AuditFilter::default())[0];
        assert_eq!(entry.summary, "primera línea");
        assert!(!entry.output.contains('\0'));
        assert!(!entry.output.contains('\x01'));
        assert!(entry.output_truncated);
        assert!(entry.output.ends_with("… (salida truncada)"));
    }

    #[test]
    fn f_15_en_errores_prioriza_stderr_y_registra_codigo() {
        let stdout = "mucho texto\n".repeat(400);
        let log = AuditLog::new(10);
        log.record(event(
            AuditOrigin::Git,
            &["push"],
            1,
            &stdout,
            "fatal: updates were rejected",
        ));
        let entry = &log.list(&AuditFilter::default())[0];
        assert_eq!(entry.code, 1);
        assert_eq!(entry.summary, "fatal: updates were rejected");
        assert!(entry.output.starts_with("fatal: updates were rejected"));
    }

    #[test]
    fn f_15_limpiar_no_reinicia_los_ids_y_filtra_por_origen_y_repo() {
        let log = AuditLog::new(10);
        log.record(event(AuditOrigin::Git, &["status"], 0, "ok", ""));
        let mut gh = event(AuditOrigin::Gh, &["pr", "list"], 0, "42", "");
        gh.cwd = Some("/repos/arka/worktrees/x".into());
        log.record(gh);

        let only_gh = log.list(&AuditFilter {
            origin: Some(AuditOrigin::Gh),
            ..Default::default()
        });
        assert_eq!(only_gh.len(), 1);
        assert_eq!(only_gh[0].origin, AuditOrigin::Gh);

        let repo = log.list(&AuditFilter {
            repo: Some("/repos/arka".into()),
            ..Default::default()
        });
        assert_eq!(repo.len(), 2, "incluye worktrees bajo el repo");

        let latest_id = repo[0].id;
        log.clear();
        assert!(log.list(&AuditFilter::default()).is_empty());
        log.record(event(AuditOrigin::Git, &["fetch"], 0, "ok", ""));
        assert_eq!(log.list(&AuditFilter::default())[0].id, latest_id + 1);
    }

    #[test]
    fn audit_p5_el_extracto_acota_la_salida_sin_cambiar_la_entrada() {
        let huge = "línea con texto\n".repeat(50_000);
        let excerpt = audit_excerpt(&huge);
        assert!(excerpt.chars().count() <= MAX_AUDIT_EXCERPT);
        assert!(huge.starts_with(&excerpt));
        assert_eq!(audit_excerpt("corto"), "corto");

        let full = AuditLog::with_clock(10, Arc::new(FixedClock::at("2026-11-29T10:00:00Z")));
        let cut = AuditLog::with_clock(10, Arc::new(FixedClock::at("2026-11-29T10:00:00Z")));
        full.record(event(AuditOrigin::Git, &["log"], 1, &huge, &huge));
        cut.record(event(AuditOrigin::Git, &["log"], 1, &excerpt, &excerpt));
        let (full, cut) = (
            &full.list(&AuditFilter::default())[0],
            &cut.list(&AuditFilter::default())[0],
        );
        assert!(cut.output_truncated);
        assert_eq!((&full.output, &full.summary), (&cut.output, &cut.summary));
    }

    #[test]
    fn f_15_el_hook_adapta_un_command_record() {
        let log = Arc::new(AuditLog::new(10));
        let hook = log.hook();
        hook(&CommandRecord {
            origin: AuditOrigin::Git,
            command: "git".into(),
            args: vec!["--version".into()],
            cwd: Some("/repos/arka".into()),
            code: 0,
            duration: Duration::from_millis(7),
            stdout: "git version 2.50.0".into(),
            stderr: String::new(),
        });
        let entry = &log.list(&AuditFilter::default())[0];
        assert_eq!(entry.origin, AuditOrigin::Git);
        assert_eq!(entry.summary, "git version 2.50.0");
        assert_eq!(entry.duration, Duration::from_millis(7));
    }
}
